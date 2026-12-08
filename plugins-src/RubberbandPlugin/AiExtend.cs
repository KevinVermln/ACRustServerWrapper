using System.Numerics;
using System.Reflection;
using AssettoServer.Server;
using AssettoServer.Server.Ai;
using AssettoServer.Server.Ai.Splines;
using Serilog;

namespace RubberbandPlugin;

/// <summary>
/// AI extend (experimental): obstacles in track space, so an AI can pass another AI with only a sideways move.
///
/// AssettoServer 0.0.54 AiState.DetectObstacles() (own 100 ms timer) takes the closest AI ahead from SplineLookahead(),
/// which walks the AI's own lane and picks AiSpline.SlowestAiStates[point]. A car on the same lane is always an
/// obstacle, also when our free lateral position (Lateral.cs) puts it beside the lane: the attacker brakes to the
/// speed of the car ahead (or to 0 inside 8-12 m).
///
/// Patching SplineLookahead with Harmony is not possible here: AssettoServer.exe is a single-file app with the JIT built
/// into the exe, and Harmony (MonoMod) needs a separate clrjit.dll to hook. So the plugin does the obstacle check in
/// track space itself, only for an AI that is passing beside another car (side attack, Racecraft.cs):
/// - s along the lane: the same spline walk over SlowestAiStates as AssettoServer, same range
/// - d beside it: both cars are on the same lane, so d is the difference of their lateral offsets (along Right()),
///   now and planned (lateral targets)
/// When every car in range is clear beside us (|d| > ObstacleSideClearanceMeters), AssettoServer's obstacle check is
/// skipped for this AI (private AiState._ignoreObstaclesUntil, a few ticks ahead, renewed every tick) and the speed it
/// drives (private setter MaxSpeed) is set by the plugin: its normal target, the corner braking curve and a player
/// check like AssettoServer's (closest player in the 14 degree cone ahead). As soon as a car in range is not clear,
/// the plugin stops renewing and AssettoServer's own detection takes over again.
/// Members not found (other AssettoServer version): warning, AI keeps AssettoServer's detection.
/// </summary>
public partial class Rubberband
{
    private volatile bool _aiExtendActive;
    private FieldInfo? _ignoreObstaclesUntil;
    private Action<AiState, float>? _setMaxSpeed;

    // telemetry (timer thread, reset per log period)
    private int _statObstacleIgnored, _statObstacleIgnoredCars, _statBypassBlocked;
    private int _statSideAttacks, _statSidePasses, _statSideGiveUps, _statSideNoRoom;
    private long _totObstacleIgnored, _totObstacleIgnoredCars, _totSideAttacks, _totSidePasses, _totSideGiveUps;

    private float SideClearance => Math.Clamp(_cfg.ObstacleSideClearanceMeters, 1.8f, 4f);

    private void StartAiExtend()
    {
        if (!_cfg.AiExtend)
        {
            Log.Information("RubberbandPlugin AI extend: off");
            return;
        }
        InitAiExtendLayers();
        if (!_cfg.FreeLateral)
        {
            Log.Warning("RubberbandPlugin AI extend: passing with a sideways move needs FreeLateral, not active (other AI extend layers are)");
            return;
        }
        const BindingFlags inst = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
        var t = typeof(AiState);
        _ignoreObstaclesUntil = t.GetField("_ignoreObstaclesUntil", inst);
        var maxSpeed = t.GetProperty(nameof(AiState.MaxSpeed), inst)?.GetSetMethod(true);
        string? missing = _ignoreObstaclesUntil == null || _ignoreObstaclesUntil.FieldType != typeof(long) ? "AiState._ignoreObstaclesUntil (long)"
            : maxSpeed == null ? "AiState.MaxSpeed setter"
            : t.GetMethod("SplineLookahead", inst) == null ? "AiState.SplineLookahead"
            : null;
        if (missing != null)
        {
            Log.Warning("RubberbandPlugin AI extend: {Member} not found in this AssettoServer version, AI keeps AssettoServer's own obstacle detection", missing);
            return;
        }
        _setMaxSpeed = maxSpeed!.CreateDelegate<Action<AiState, float>>();
        _aiExtendActive = true;
        Log.Information("RubberbandPlugin AI extend: active (track space obstacles for passing beside a car, side clearance {Clearance:F1} m)", SideClearance);
    }

    /// <summary>
    /// Track space side check for two AI cars on the same lane: lateral offsets (along Right()) differ by more than the
    /// clearance, now and in the targets they are moving to.
    /// </summary>
    private bool SideClear(AiState self, AiState other)
    {
        float aNow = 0, aTarget = 0, bNow = 0, bTarget = 0;
        if (_tracks.TryGetValue(self, out var a) && a.SpawnCounter == self.SpawnCounter) { aNow = a.LateralNow; aTarget = a.LateralTarget; }
        if (_tracks.TryGetValue(other, out var b) && b.SpawnCounter == other.SpawnCounter) { bNow = b.LateralNow; bTarget = b.LateralTarget; }
        float c = SideClearance;
        return MathF.Abs(aNow - bNow) > c && MathF.Abs(aTarget - bTarget) > c;
    }

    /// <summary>
    /// AssettoServer's lookahead in track space: walks the lane over SlowestAiStates in the same range (braking distance
    /// x2 + 20 m). True when an AI in range is not clear beside us (an obstacle), or the spline is unknown.
    /// </summary>
    private bool ObstacleInTrackSpace(AiState self, AiSpline spline, out int ignoredCars, out AiState? firstIgnored, out AiState? obstacle)
    {
        ignoredCars = 0;
        firstIgnored = null;
        obstacle = null;
        var pts = spline.Points;
        int id = self.CurrentSplinePointId;
        if (id < 0 || id >= pts.Length) return true;
        float decel = MathF.Max(0.5f, self.EntryCar.AiDeceleration);
        float range = self.CurrentSpeed * self.CurrentSpeed / (2 * decel) * 2 + 20;
        float walked = 0;
        AiState? last = null;
        for (int i = 0; i < 5000 && walked < range; i++)
        {
            walked += pts[id].Length;
            id = pts[id].NextId;
            if (id < 0 || id >= pts.Length) break;
            var s = spline.SlowestAiStates[id];
            if (s == null || s == self || s == last) continue;
            last = s;
            if (!SideClear(self, s)) { obstacle = s; return true; }
            ignoredCars++;
            firstIgnored ??= s;
        }
        return false;
    }

    /// <summary>
    /// Runs on the timer thread after the speed is written, for an AI with a side attack. Skips AssettoServer's obstacle
    /// check while everything ahead is clear beside us, and drives at <paramref name="output"/> capped by corners and players.
    /// </summary>
    private void ApplyObstacleBypass(AiState ai, Track track, AiSpline spline, int pointId, Vector3 forward, float output, long now)
    {
        if (!_aiExtendActive || track.AttackSideUntil == 0 || track.AttackTarget == null) return;
        bool blocked = ObstacleInTrackSpace(ai, spline, out int ignored, out var first, out var obstacle);
        // nothing clear beside us ahead (still sliding out, or the closest car is in the way): AssettoServer's own
        // detection (the renewal stops, the window runs out within a few ticks)
        track.Bypassing = false;
        if (ignored == 0 || (blocked && obstacle == null)) return;
        track.Bypassing = true;

        float cap = output;
        if (obstacle != null)
        {
            // a car further on is in the way: brake for that one like AssettoServer does, not for the clear one before it
            _statBypassBlocked++;
            cap = MathF.Min(cap, AiObstacleCap(ai, obstacle));
        }
        if (!_cfg.RealisticCornerBraking)
            cap = MathF.Min(cap, CornerBrakeCap(ai, spline, pointId, track, now, out _));
        cap = MathF.Min(cap, _cfg.PlayersInTrackSpace ? PlayerTrackSpaceCap(ai, track, spline, forward) : PlayerConeCap(ai, forward));
        cap = MathF.Max(0f, cap);

        long until = _sessionManager.ServerTimeMilliseconds + Math.Max(250, _cfg.UpdateIntervalMs * 3);
        // MaxSpeed first: the ignore branch drives at MaxSpeed; set again after the window in case a normal pass ran in between
        _setMaxSpeed!(ai, cap);
        if ((long)_ignoreObstaclesUntil!.GetValue(ai)! < until)
            _ignoreObstaclesUntil.SetValue(ai, until);
        _setMaxSpeed(ai, cap);

        _statObstacleIgnored++;
        if (!ReferenceEquals(track.LastIgnored, first))
        {
            track.LastIgnored = first;
            _statObstacleIgnoredCars++;
        }
    }

    /// <summary>AssettoServer's reaction to an AI obstacle: stop inside 12 m, else its speed when closing within braking distance x2 + 20 m.</summary>
    private static float AiObstacleCap(AiState ai, AiState other)
    {
        float dist = MathF.Max(0, Vector3.Distance(ai.Status.Position, other.Status.Position)
                                  - ai.EntryCar.VehicleLengthPreMeters - other.EntryCar.VehicleLengthPostMeters);
        if (dist < 12f) return 0f;
        float theirs = MathF.Min(other.CurrentSpeed, other.TargetSpeed);
        float v = ai.CurrentSpeed;
        float decel = MathF.Max(0.5f, ai.EntryCar.AiDeceleration);
        float dv = MathF.Max(0, v - theirs);
        if ((theirs < v || other.CurrentSpeed == 0) && dist < dv * dv / (2 * decel) * 2 + 20) return MathF.Max(10 / 3.6f, theirs);
        return float.MaxValue;
    }

    /// <summary>
    /// Players in track space: s along our lane and d beside it, relative to where we drive (lane + our offset).
    /// A player ahead within the clearance sideways is an obstacle (AssettoServer's reaction: stop inside 10 m, else his
    /// speed when closing within braking distance x2 + 20 m).
    /// </summary>
    private float PlayerTrackSpaceCap(AiState ai, Track track, AiSpline spline, Vector3 forward)
    {
        var pts = spline.Points;
        int id = ai.CurrentSplinePointId;
        if (id < 0 || id >= pts.Length) return PlayerConeCap(ai, forward);
        var lanePos = pts[id].Position;
        var right = Right(forward);
        float v = ai.CurrentSpeed;
        float decel = MathF.Max(0.5f, ai.EntryCar.AiDeceleration);
        float c = SideClearance;
        float cap = float.MaxValue;
        foreach (var pl in _players)
        {
            var d = pl.Status.Position - lanePos;
            if (MathF.Abs(d.Y) > 3f) continue;
            float s = Vector3.Dot(d, forward);
            float side = Vector3.Dot(d, right) - track.LateralNow;
            if (s <= 0 || MathF.Abs(side) > c) continue;
            float dist = MathF.Max(0, s - (ai.EntryCar.VehicleLengthPreMeters > 0 ? ai.EntryCar.VehicleLengthPreMeters : 2.5f) - 2.5f);
            if (dist < 10f) return 0f;
            float ps = MathF.Max(0, Vector3.Dot(pl.Status.Velocity, forward));
            float dv = MathF.Max(0, v - ps);
            if (ps < v && dist < dv * dv / (2 * decel) * 2 + 20) cap = MathF.Min(cap, MathF.Max(10 / 3.6f, ps));
        }
        return cap;
    }

    /// <summary>
    /// The player check AssettoServer skips while the obstacle check is bypassed: closest player in the 166-194 degree
    /// cone (straight ahead), stop inside 10 m, else his speed when closing within braking distance x2 + 20 m.
    /// </summary>
    private float PlayerConeCap(AiState ai, Vector3 forward)
    {
        EntryCar? closest = null;
        float best = float.MaxValue;
        foreach (var pl in _players)
        {
            float sq = Vector3.DistanceSquared(pl.Status.Position, ai.Status.Position);
            if (sq < best && ai.GetAngleToCar(pl.Status) is > 166 and < 194)
            {
                best = sq;
                closest = pl;
            }
        }
        if (closest == null) return float.MaxValue;
        float dist = MathF.Sqrt(best);
        if (dist < 10f) return 0f;
        float ps = MathF.Max(0, Vector3.Dot(closest.Status.Velocity, forward));
        float v = ai.CurrentSpeed;
        float decel = MathF.Max(0.5f, ai.EntryCar.AiDeceleration);
        float dv = MathF.Max(0, v - ps);
        if (ps < v && dist < dv * dv / (2 * decel) * 2 + 20) return MathF.Max(10 / 3.6f, ps);
        return float.MaxValue;
    }

    // ---------- passing with a sideways move (timer thread) ----------

    /// <summary>
    /// No free lane for an overtake: move beside the car ahead (inside of the next corner first, else the side with room)
    /// far enough to be clear of it in track space. Needs room inside the track edges here and 60 m ahead.
    /// </summary>
    private bool TrySideAttack(AiState ai, Track track, AiSpline spline, int pointId, Vector3 forward, AiState target,
        float gap, float closing, float corner, bool cornerClose, float aggr, long now)
    {
        if (!_tracks.TryGetValue(target, out var tt) || tt.SpawnCounter != target.SpawnCounter) return false;
        float otherOffset = tt.LateralTarget;
        float c = SideClearance;
        float need = c + 0.5f;
        var here = spline.Points[pointId].Position;
        bool haveAhead = PointAhead(spline, pointId, 60f, out var ahead, out _);

        // real side: +1 right, -1 left; learned overtake spots pick the side once there is data
        float first = corner;
        float learned = SpotPreferredSide(track);
        if (learned != 0) first = learned;
        if (first == 0)
            first = RoomAt(here, out float roomL, out float roomR) && roomL > roomR ? -1 : 1;
        foreach (float side in new[] { first, -first })
        {
            if (cornerClose && corner != 0 && side != corner && aggr < 0.65f) continue; // outside only on a straight
            float desired = otherOffset - side * need; // along Right() (= real left)
            float clamped = ClampToRoom(here, desired);
            if (haveAhead)
            {
                float a2 = ClampToRoom(ahead, desired);
                if (MathF.Abs(a2 - otherOffset) < MathF.Abs(clamped - otherOffset)) clamped = a2;
            }
            if (MathF.Abs(clamped - otherOffset) < c + 0.2f) continue;
            if (!SideFree(ai, forward, side)) continue;

            float v = MathF.Max(5f, ai.CurrentSpeed);
            float slide = MathF.Abs(clamped - track.LateralNow) / MathF.Max(0.8f, MathF.Min(3.5f, 0.5f + 0.06f * v));
            float lenSum = CarLength(ai) + CarLength(target);
            float pass = (gap + lenSum + PassedMargin) / MathF.Max(1.5f, closing);
            track.AttackOffset = clamped;
            track.AttackTarget = target;
            track.AttackTargetSpawn = target.SpawnCounter;
            track.AttackGiveUpAt = now + (long)((slide + Math.Clamp(pass, 8f, 30f)) * 1000);
            track.OverlapChecked = false;
            track.AttackSideUntil = now + 40_000;
            DirectorClaim(ai, track, target, side, track.AttackSideUntil, now);
            _statSideAttacks++;
            return true;
        }
        _statSideNoRoom++;
        return false;
    }

    /// <summary>Gap behind the passed car before going back to the line: AssettoServer brakes hard inside 8-12 m.</summary>
    private const float PassedMargin = 12f;

    private static float CarLength(AiState ai)
    {
        float pre = ai.EntryCar.VehicleLengthPreMeters > 0 ? ai.EntryCar.VehicleLengthPreMeters : 2.5f;
        float post = ai.EntryCar.VehicleLengthPostMeters > 0 ? ai.EntryCar.VehicleLengthPostMeters : 2.5f;
        return (pre + post) / 2;
    }

    /// <summary>
    /// Runs every tick for an AI with a side attack: returns the sideways offset to add, and a speed cap when the attack
    /// is given up while still alongside (drop back behind first, then return to the line).
    /// </summary>
    private float UpdateSideAttack(AiState ai, Track track, AiSpline spline, int pointId, Vector3 forward, long now, ref float hardCap)
    {
        if (track.AttackSideUntil == 0) return 0;
        var target = track.AttackTarget;
        if (now >= track.AttackSideUntil || target == null || !target.Initialized || target.SpawnCounter != track.AttackTargetSpawn
            || !_aiExtendActive)
        {
            EndSideAttack(track);
            return 0;
        }
        float along = Vector3.Dot(target.Status.Position - ai.Status.Position, forward);
        float lenSum = CarLength(ai) + CarLength(target);
        // overlap rule before turn-in (inside passes only)
        if (now < track.AttackGiveUpAt) CheckOverlap(ai, track, spline, pointId, forward, target, along, now);
        // back to the line once its bumper is far enough behind (AssettoServer brakes hard inside 8-12 m);
        // a bit sooner when we pull away, the gap grows during the move back
        float closing = ai.CurrentSpeed - MathF.Max(0, Vector3.Dot(target.Status.Velocity, forward));
        float margin = PassedMargin - Math.Clamp(closing, 0f, 4f);
        if (along < -(lenSum + margin))
        {
            if (!ReturnFree(ai, track, forward))
            {
                _statReturnHeld++;
                return track.AttackOffset; // leave a car width: wait until the side is free
            }
            _statSidePasses++;
            EndSideAttack(track);
            return 0;
        }
        if (now >= track.AttackGiveUpAt)
        {
            if (along > lenSum + PassedMargin - 1f)
            {
                _statSideGiveUps++;
                EndSideAttack(track);
                return 0;
            }
            // still beside or ahead of it: let it go first
            float theirs = MathF.Max(0, Vector3.Dot(target.Status.Velocity, forward));
            hardCap = MathF.Min(hardCap, MathF.Max(3f, theirs - 2f));
        }
        return track.AttackOffset;
    }

    private static void EndSideAttack(Track track)
    {
        track.Bypassing = false;
        track.AttackSideUntil = 0;
        track.AttackTarget = null;
        track.AttackOffset = 0;
        // director: a side attack's claim ends with it (a pass found in the race order released it already)
        if (track.ClaimTarget != null) track.ClaimUntil = 0;
    }

    private void WriteAiExtendStats()
    {
        if (!_cfg.AiExtend) return;
        _totObstacleIgnored += _statObstacleIgnored;
        _totObstacleIgnoredCars += _statObstacleIgnoredCars;
        _totSideAttacks += _statSideAttacks;
        _totSidePasses += _statSidePasses;
        _totSideGiveUps += _statSideGiveUps;
        Log.Information(
            "RubberbandPlugin aiExtend: active={Active} ignoredObstacleTicks={Ignored} ignoredObstacleCars={Cars} bypassBlocked={Blocked} sideOvertakes={Attacks} sidePasses={Passes} sideGiveUps={GiveUps} sideNoRoom={NoRoom} | total ignoredTicks={TIgnored} ignoredCars={TCars} sideOvertakes={TAttacks} sidePasses={TPasses} sideGiveUps={TGiveUps}",
            _aiExtendActive, _statObstacleIgnored, _statObstacleIgnoredCars, _statBypassBlocked, _statSideAttacks, _statSidePasses, _statSideGiveUps, _statSideNoRoom,
            _totObstacleIgnored, _totObstacleIgnoredCars, _totSideAttacks, _totSidePasses, _totSideGiveUps);
        _statObstacleIgnored = _statObstacleIgnoredCars = _statBypassBlocked = 0;
        _statSideAttacks = _statSidePasses = _statSideGiveUps = _statSideNoRoom = 0;
    }
}
