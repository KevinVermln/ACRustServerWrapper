using System.Numerics;
using System.Reflection;
using AssettoServer.Server;
using AssettoServer.Server.Ai;
using AssettoServer.Server.Ai.Splines;
using Serilog;

namespace RubberbandPlugin;

/// <summary>What an AI driver is doing right now (AI extend state model).</summary>
public enum DriveState : byte { Driving, Following, Pressuring, Attacking, Defending, Yielding, Recovering }

/// <summary>Driver type rolled at spawn (AI extend): a fixed combination of existing parameters.</summary>
public enum DriverType : byte { None, LateBraker, Smooth, Careful, Aggressive }

/// <summary>
/// AI extend layers on top of the normal plugin. Everything here only runs when AiExtend is on; with AiExtend off
/// the multipliers stay 1 and no rule is applied, so the plugin behaves exactly as without these layers.
///
/// 1. Operational: anti rear-end rule, following distance in seconds, spawning at player speed, no slowdown for an AI
///    just ahead of a player and a floor on the approach speed on straights.
/// 2. Tactical: one state per AI (Driving, Following, Pressuring, Attacking, Defending, Yielding, Recovering) that
///    orders the existing rules; overlap rule for passes on the inside; boost while passing beside a car; no sideways
///    moves in the braking zone; line discipline (back to the ideal line).
/// 3. Mistakes with recovery (run wide, slow exit) and driver types.
/// 5. Rubberband through skill: corner speed and braking first, top speed only for the rest; full effect at 150 m.
/// (4. Debug overlay: AiExtendOverlay.cs.)
/// </summary>
public partial class Rubberband
{
    private bool Ext => _cfg.AiExtend;
    private Action<AiState, float>? _setCurrentSpeed;

    // telemetry, timer thread, reset per log period
    private readonly int[] _statStates = new int[7];
    private readonly int[] _statDriverTypes = new int[5];
    private int _statRearEnd, _statFollow, _statSpawnMatched, _statNoSlowdown, _statApproachFloor;
    private int _statOverlapOk, _statOverlapAbort, _statOutsideAttack, _statReturnHeld, _statRecoveries, _statBrakeZoneHolds;
    private int _statIdealReturns, _statSkillSamples;
    private double _statSpawnDiffSum, _statSkillSum;

    private void InitAiExtendLayers()
    {
        var setter = typeof(AiState).GetProperty(nameof(AiState.CurrentSpeed), BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)?.GetSetMethod(true);
        if (setter != null) _setCurrentSpeed = setter.CreateDelegate<Action<AiState, float>>();
        Log.Information(
            "RubberbandPlugin AI extend layers: antiRearEnd={Rear} ({Closing} km/h, {Dist} m) follow={Follow} s spawnAtPlayerSpeed={Spawn} ({SpawnSec} s{NoSetter}) noSlowdown={NoSlow} m maxApproach={Approach} km/h overlap={Overlap} sideBoost={Boost}% playersInTrackSpace={Players} noMoveUnderBraking={Brake} lineDiscipline={Line}% mistakeRecovery={Recovery} driverTypes={Types} skillRubberband={Skill} (visibility {Vis}) overlay={Overlay}",
            _cfg.AntiRearEnd, _cfg.RearEndClosingKph, _cfg.RearEndDistanceMeters, _cfg.FollowSeconds, _cfg.SpawnAtPlayerSpeed, _cfg.SpawnMatchSeconds,
            _setCurrentSpeed == null ? ", CurrentSpeed setter missing" : "", _cfg.NoSlowdownMeters, _cfg.MaxApproachKph, _cfg.RequireOverlap,
            _cfg.SideAttackBoostPercent, _cfg.PlayersInTrackSpace, _cfg.NoMoveUnderBraking, _cfg.LineDisciplinePercent, _cfg.MistakeRecovery,
            _cfg.DriverTypes, _cfg.SkillRubberband, _cfg.RubberbandVisibility, _cfg.DebugOverlay);
    }

    // ---------- spawn: driver type, speed match ----------

    private void OnSpawnExtend(AiState ai, Track track, long now)
    {
        track.SpawnAt = now;
        track.SpawnMatchSpeed = -1;
        track.SkillFactor = 0;
        track.WideUntil = 0;
        track.SlowExitPending = false;
        track.OverlapChecked = false;
        track.State = DriveState.Driving;
        track.Type = DriverType.None;
        track.BrakeMul = track.MistakeMul = track.CornerMul = 1f;
        if (!_cfg.DriverTypes) return;

        var type = (DriverType)(1 + _random.Next(4));
        var p = track.P;
        float da = 0, dc = 0;
        switch (type)
        {
            case DriverType.LateBraker: track.BrakeMul = 1.06f; track.MistakeMul = 1.3f; da = 0.1f; break;
            case DriverType.Smooth: track.BrakeMul = 0.98f; track.MistakeMul = 0.6f; da = -0.1f; dc = 0.1f; break;
            case DriverType.Careful: track.BrakeMul = 0.94f; track.MistakeMul = 0.8f; track.CornerMul = 0.97f; da = -0.2f; dc = 0.3f; break;
            case DriverType.Aggressive: track.BrakeMul = 1.03f; track.MistakeMul = 1.2f; da = 0.3f; dc = -0.15f; break;
        }
        track.P = new Personality(p.Skill, Math.Clamp(p.Aggression + da, 0f, 1f), Math.Clamp(p.Caution + dc, 0f, 1f));
        track.Type = type;
        _statDriverTypes[(int)type]++;
    }

    // ---------- operational rules (timer thread, per AI per tick) ----------

    /// <summary>Closest car (AI or player) ahead in our line: within 1.6 m sideways, bumper gap and its speed along our direction.</summary>
    private bool CarAheadInLine(AiState ai, Vector3 forward, float maxGap, out float gap, out float theirSpeed)
    {
        gap = float.MaxValue;
        theirSpeed = 0;
        var pos = ai.Status.Position;
        var right = Right(forward);
        float pre = ai.EntryCar.VehicleLengthPreMeters > 0 ? ai.EntryCar.VehicleLengthPreMeters : 2.5f;
        float best = float.MaxValue, bestSpeed = 0;
        foreach (var other in _allAi)
            if (other != ai) Check(other.Status.Position, other.Status.Velocity, other.EntryCar.VehicleLengthPostMeters);
        foreach (var pl in _players)
            Check(pl.Status.Position, pl.Status.Velocity, 2.5f);
        gap = best;
        theirSpeed = bestSpeed;
        return best < float.MaxValue;

        void Check(Vector3 p, Vector3 vel, float post)
        {
            var d = p - pos;
            if (MathF.Abs(d.Y) > 3f) return;
            float along = Vector3.Dot(d, forward);
            if (along <= 0) return;
            if (MathF.Abs(Vector3.Dot(d, right)) > 1.6f) return;
            float g = MathF.Max(0, along - pre - (post > 0 ? post : 2.5f));
            if (g > maxGap || g >= best) return;
            best = g;
            bestSpeed = MathF.Max(0, Vector3.Dot(vel, forward));
        }
    }

    /// <summary>
    /// Speed rules of the operational layer. <paramref name="target"/> is ramped, <paramref name="hardCap"/> acts at once.
    /// </summary>
    private void ExtendSpeedRules(AiState ai, Track track, Vector3 forward, float currentRadius, float carTop, bool inRange, long now,
        ref float target, ref float hardCap)
    {
        float v = ai.CurrentSpeed;
        bool attacking = now < track.AttackUntil || track.AttackSideUntil != 0;

        // spawning at player speed: 95-100% of the nearest player driving the same way, for SpawnMatchSeconds
        if (_cfg.SpawnAtPlayerSpeed && now - track.SpawnAt < _cfg.SpawnMatchSeconds * 1000)
        {
            if (track.SpawnMatchSpeed < 0)
            {
                track.SpawnMatchSpeed = 0;
                EntryCar? nearest = null;
                float bestSq = 500f * 500f;
                foreach (var pl in _players)
                {
                    if (Vector3.Dot(pl.Status.Velocity, forward) < 3f) continue;
                    float sq = Vector3.DistanceSquared(pl.Status.Position, ai.Status.Position);
                    if (sq < bestSq) { bestSq = sq; nearest = pl; }
                }
                if (nearest != null)
                {
                    float ps = Vector3.Dot(nearest.Status.Velocity, forward);
                    track.SpawnMatchSpeed = MathF.Min(ps * (0.95f + 0.05f * _random.NextSingle()), carTop);
                    _statSpawnMatched++;
                    _statSpawnDiffSum += (v - track.SpawnMatchSpeed) * 3.6f;
                    // start at that speed (AssettoServer spawns at a random speed around its own max speed)
                    if (_setCurrentSpeed != null && track.SpawnMatchSpeed > 3f) _setCurrentSpeed(ai, track.SpawnMatchSpeed);
                    track.Applied = track.SpawnMatchSpeed;
                }
            }
            if (track.SpawnMatchSpeed > 0) target = track.SpawnMatchSpeed;
        }

        // a car ahead in our line: anti rear-end rule and following distance
        float maxGap = MathF.Max(_cfg.RearEndDistanceMeters, MathF.Max(40f, v * 1.5f));
        track.AheadGap = float.MaxValue;
        if (CarAheadInLine(ai, forward, maxGap, out float gap, out float theirs))
        {
            track.AheadGap = gap;
            if (_cfg.AntiRearEnd && gap < _cfg.RearEndDistanceMeters && v - theirs > _cfg.RearEndClosingKph / 3.6f)
            {
                hardCap = MathF.Min(hardCap, theirs);
                _statRearEnd++;
            }
            if (!attacking && !Chasing(track, now))
            {
                float t = Math.Clamp(_cfg.FollowSeconds * (1.2f - 0.4f * track.P.Aggression), 0.3f, 1f);
                float desired = MathF.Max(3f, t * v);
                if (gap < desired)
                {
                    float c = MathF.Max(MathF.Max(0, theirs - 4f), theirs - (desired - gap) * 0.5f);
                    if (c < target) { target = c; _statFollow++; }
                }
            }
        }

        // AI ahead of a player: no waiting close in front of him, and not much slower on a straight
        if (inRange && _players.Count > 0)
        {
            EntryCar? behind = null;
            float bestDist = 300f;
            foreach (var pl in _players)
            {
                var d = pl.Status.Position - ai.Status.Position;
                float along = -Vector3.Dot(d, forward);
                if (along <= 0 || along > bestDist || Vector3.Dot(pl.Status.Velocity, forward) < 3f) continue;
                bestDist = along;
                behind = pl;
            }
            if (behind != null && currentRadius >= _cfg.CornerRadiusMeters && !(now < track.YieldUntil))
            {
                float floor = MathF.Min(Vector3.Dot(behind.Status.Velocity, forward) - _cfg.MaxApproachKph / 3.6f, carTop);
                if (floor > target) { target = floor; _statApproachFloor++; }
            }
        }

        // passing beside a car: a bit of extra speed once clear of it
        if (track.AttackSideUntil != 0 && track.Bypassing)
            target = MathF.Min(target * (1 + Math.Clamp(_cfg.SideAttackBoostPercent, 0f, 15f) / 100f), carTop * 1.05f);

        // mistake recovery: after the braking mistake, a slow exit
        if (track.SlowExitPending && now >= track.MistakeUntil)
        {
            track.SlowExitPending = false;
            track.TractionStart = now;
            track.TractionUntil = now + _random.Next(1500, 2500);
            track.TractionStartSpeed = v * 0.97f;
            track.TractionAccel = MathF.Max(0.5f, ai.EntryCar.AiAcceleration) * (0.4f + _random.NextSingle() * 0.2f);
            _statRecoveries++;
        }
    }

    /// <summary>Called when a braking mistake starts: run wide to the outside of the corner (inside the track edges).</summary>
    private void StartRecovery(AiState ai, Track track, AiSpline spline, int pointId)
    {
        if (!Ext || !_cfg.MistakeRecovery) return;
        var fwd = Direction(spline, pointId, Vector3.UnitZ);
        float corner = NextCornerSide(spline, pointId, fwd, 150f); // real side of the corner
        track.SlowExitPending = true;
        if (corner == 0 || !_cfg.FreeLateral) return;
        // outside = real -corner; offsets are along Right() (= real left), so +corner
        track.WideOffset = corner * (1.0f + _random.NextSingle());
        track.WideUntil = track.MistakeUntil + 3000;
    }

    // ---------- state model ----------

    private void UpdateDriveState(AiState ai, Track track, bool yielding, long now)
    {
        DriveState s;
        float v = MathF.Max(5f, ai.CurrentSpeed);
        if (yielding) s = DriveState.Yielding;
        else if (now < track.MistakeUntil || now < track.TractionUntil || now < track.WideUntil) s = DriveState.Recovering;
        else if (track.AttackSideUntil != 0 || now < track.AttackUntil) s = DriveState.Attacking;
        else if (now < track.DefendUntil || now - track.LastDefend < 4000) s = DriveState.Defending;
        else if (track.AheadGap < MathF.Max(15f, v * 0.6f) && track.Pressure > 0.3f) s = DriveState.Pressuring;
        else if (track.AheadGap < MathF.Max(40f, v * 1.5f)) s = DriveState.Following;
        else s = DriveState.Driving;
        track.State = s;
        _statStates[(int)s]++;
    }

    // ---------- tactical helpers ----------

    /// <summary>Overlap rule for a side attack on the inside: decided once, just before turn-in.</summary>
    private void CheckOverlap(AiState ai, Track track, AiSpline spline, int pointId, Vector3 forward, AiState target, float along, long now)
    {
        if (!_cfg.RequireOverlap || track.OverlapChecked) return;
        float v = MathF.Max(5f, ai.CurrentSpeed);
        float turnIn = MathF.Max(30f, v * 1.2f);
        if (NextCornerEntry(spline, pointId, turnIn, _cfg.CornerRadiusMeters) < 0) return;
        track.OverlapChecked = true;
        float corner = NextCornerSide(spline, pointId, forward, turnIn + 60f);
        float otherOffset = _tracks.TryGetValue(target, out var tt) ? tt.LateralNow : 0;
        float attackReal = MathF.Sign(otherOffset - track.AttackOffset); // real side we are on, relative to the other car
        if (corner == 0 || attackReal != corner)
        {
            _statOutsideAttack++;
            return;
        }
        float preA = ai.EntryCar.VehicleLengthPreMeters > 0 ? ai.EntryCar.VehicleLengthPreMeters : 2.5f;
        float preT = target.EntryCar.VehicleLengthPreMeters > 0 ? target.EntryCar.VehicleLengthPreMeters : 2.5f;
        float lenT = preT + (target.EntryCar.VehicleLengthPostMeters > 0 ? target.EntryCar.VehicleLengthPostMeters : 2.5f);
        float noseGap = along + preT - preA; // how far its nose is ahead of ours
        if (noseGap <= lenT * 0.5f)
        {
            _statOverlapOk++;
        }
        else
        {
            _statOverlapAbort++;
            track.AttackGiveUpAt = now; // back off behind it, then return to the line
        }
    }

    /// <summary>A car width free on the side we move back to (no car beside us there).</summary>
    private bool ReturnFree(AiState ai, Track track, Vector3 forward)
    {
        if (!_cfg.NoMoveUnderBraking) return true;
        float realSide = MathF.Sign(track.AttackOffset); // moving back = towards real side sign(offset)
        return realSide == 0 || SideFree(ai, forward, realSide);
    }

    /// <summary>Braking zone: the corner braking curve is below the current speed (no direction changes while braking).</summary>
    private bool InBrakeZone(Track track) => Ext && _cfg.NoMoveUnderBraking && track.BrakeZone;

    private float LineDiscipline => Ext ? Math.Clamp(_cfg.LineDisciplinePercent, 0f, 100f) / 100f : 0f;

    /// <summary>Lane (index from the left) closest to the base line from rubberband_track.txt; -1 without track data.</summary>
    private int IdealLaneIndex(AiSpline spline, int pointId)
    {
        if (_roomPos == null) return -1;
        var pts = spline.Points;
        var ops = spline.Operations;
        int id = pointId;
        for (int n = 0; n < 8; n++)
        {
            int l = pts[id].LeftId;
            if (l < 0 || !ops.IsSameDirection(id, l)) break;
            id = l;
        }
        int best = -1, index = 0;
        float bestLat = float.MaxValue;
        for (int n = 0; n < 9 && id >= 0; n++, index++)
        {
            if (BaseLineDistance(pts[id].Position, out float lat) && lat < bestLat) { bestLat = lat; best = index; }
            int r = pts[id].RightId;
            if (r < 0 || !ops.IsSameDirection(id, r)) break;
            id = r;
        }
        return best;
    }

    private bool BaseLineDistance(Vector3 pos, out float lat)
    {
        lat = float.MaxValue;
        if (_roomPos == null) return false;
        int cx = (int)MathF.Floor(pos.X / RoomCell), cz = (int)MathF.Floor(pos.Z / RoomCell);
        float bestSq = 30f * 30f;
        int best = -1;
        for (int dx = -1; dx <= 1; dx++)
        for (int dz = -1; dz <= 1; dz++)
        {
            long key = ((long)(cx + dx) << 32) ^ (uint)(cz + dz);
            if (!_roomGrid.TryGetValue(key, out var list)) continue;
            foreach (int i in list)
            {
                var d = _roomPos[i] - pos;
                if (MathF.Abs(d.Y) > 5f) continue;
                float sq = d.X * d.X + d.Z * d.Z;
                if (sq < bestSq) { bestSq = sq; best = i; }
            }
        }
        if (best < 0) return false;
        lat = MathF.Abs(Vector3.Dot(pos - _roomPos[best], _roomRight![best]));
        return true;
    }

    // ---------- telemetry ----------

    private void WriteAiExtendLayerStats()
    {
        if (!Ext) return;
        int states = _statStates.Sum();
        string Pct(int i) => states > 0 ? (100.0 * _statStates[i] / states).ToString("F0") : "0";
        Log.Information(
            "RubberbandPlugin aiExtend states: driving={D}% following={F}% pressuring={P}% attacking={A}% defending={Def}% yielding={Y}% recovering={R}% | " +
            "rearEnd={Rear} follow={Follow} spawnMatched={Spawn} spawnSpeedDiff={SpawnDiff} km/h approachFloor={Floor} noSlowdown={NoSlow} | " +
            "overlap ok={Ok} aborted={Abort} outside={Outside} returnHeld={Held} brakeZoneHolds={BzHolds} idealReturns={Ideal} | " +
            "recoveries={Rec} types late={Late} smooth={Smooth} careful={Careful} aggressive={Aggr} | skill avg={Skill:F3} ({SkillN})",
            Pct(0), Pct(1), Pct(2), Pct(3), Pct(4), Pct(5), Pct(6),
            _statRearEnd, _statFollow, _statSpawnMatched, _statSpawnMatched > 0 ? (_statSpawnDiffSum / _statSpawnMatched).ToString("F1") : "-",
            _statApproachFloor, _statNoSlowdown,
            _statOverlapOk, _statOverlapAbort, _statOutsideAttack, _statReturnHeld, _statBrakeZoneHolds, _statIdealReturns,
            _statRecoveries, _statDriverTypes[1], _statDriverTypes[2], _statDriverTypes[3], _statDriverTypes[4],
            _statSkillSamples > 0 ? _statSkillSum / _statSkillSamples : 0, _statSkillSamples);
        Array.Clear(_statStates);
        Array.Clear(_statDriverTypes);
        _statRearEnd = _statFollow = _statSpawnMatched = _statNoSlowdown = _statApproachFloor = 0;
        _statOverlapOk = _statOverlapAbort = _statOutsideAttack = _statReturnHeld = _statRecoveries = _statBrakeZoneHolds = 0;
        _statIdealReturns = _statSkillSamples = 0;
        _statSpawnDiffSum = _statSkillSum = 0;
    }
}
