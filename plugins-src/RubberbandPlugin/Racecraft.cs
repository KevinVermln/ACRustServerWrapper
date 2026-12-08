using System.Numerics;
using AssettoServer.Server;
using AssettoServer.Server.Ai;
using AssettoServer.Server.Ai.Splines;
using Serilog;

namespace RubberbandPlugin;

/// <summary>
/// Racecraft on top of the rubberband: overtaking, defending, yellow flags and the learned corner boost.
/// Decision rules follow the BotDriver plugin of AssettoServer-AI-Race (ProfessorTee), translated from
/// free lateral offsets to AssettoServer's discrete lanes and target speeds:
/// attack range and needed advantage grow with aggression, the side is the inside of the next corner,
/// later braking while attacking, no racing moves under yellow, one defensive move per corner.
/// </summary>
public partial class Rubberband
{
    // ---------- learned corner boost ----------

    /// <summary>Only the first part of the lookahead decides the slot's AiCorneringSpeedFactor boost.</summary>
    private const float BoostWindowMeters = 250f;

    /// <summary>Corner factor without the learned boost (what our own braking curve plans with).</summary>
    private float BaseCornerFactor(EntryCar car) =>
        _physics.TryGetValue(car, out var p) ? p.AppliedCorner : car.AiCorneringSpeedFactor;

    /// <summary>
    /// Best speed players reached at this point, per car model scaled to the AI car's grip (corner speed ~ √grip).
    /// Only tables that cover at least a quarter of the track count (sparse data is too noisy to raise speed).
    /// </summary>
    private float LearnedRaise(int id, float aiGrip)
    {
        float best = 0;
        foreach (var (model, table) in _learnedByModel)
        {
            if (table.Filled * 4 < table.Speed.Length || id >= table.Speed.Length) continue;
            float s = table.Speed[id];
            if (s <= 0) continue;
            best = MathF.Max(best, s * MathF.Sqrt(aiGrip / StatsFor(model).Grip));
        }
        return best;
    }

    // ---------- yellow flag ----------

    private readonly HashSet<int> _incidentPoints = new();
    private const float IncidentSpeed = 4f;      // m/s: slower than this on track = incident
    private const float YellowRange = 350f;      // m ahead: no racing moves
    private const float YellowSlowRange = 150f;  // m ahead: lift

    /// <summary>Spline points (all lanes) where a car is (almost) standing on track. Rebuilt every tick.</summary>
    private void UpdateIncidents(AiSpline? spline)
    {
        _incidentPoints.Clear();
        if (!_cfg.YellowFlags || spline == null) return;
        var pts = spline.Points;
        foreach (var pl in _players)
        {
            if (pl.Status.Velocity.Length() >= IncidentSpeed) continue;
            var (id, distSq) = spline.WorldToSpline(pl.Status.Position);
            if (id >= 0 && distSq < 36f) MarkIncident(pts, id);
        }
        foreach (var ai in _allAi)
        {
            if (ai.CurrentSpeed >= IncidentSpeed) continue;
            int id = ai.CurrentSplinePointId;
            if (id >= 0 && id < pts.Length) MarkIncident(pts, id);
        }
    }

    private void MarkIncident(ReadOnlySpan<SplinePoint> pts, int id)
    {
        _incidentPoints.Add(id);
        for (int l = pts[id].LeftId, n = 0; l >= 0 && n < 8; l = pts[l].LeftId, n++) _incidentPoints.Add(l);
        for (int r = pts[id].RightId, n = 0; r >= 0 && n < 8; r = pts[r].RightId, n++) _incidentPoints.Add(r);
    }

    /// <summary>Distance to the first incident ahead on this AI's lane (or its neighbours), within YellowRange.</summary>
    private bool YellowAhead(AiState ai, AiSpline spline, int pointId, out float distance)
    {
        distance = 0;
        if (_incidentPoints.Count == 0) return false;
        var pts = spline.Points;
        int id = pts[pointId].NextId;
        float dist = 0;
        int prev = pointId;
        for (int i = 0; i < 2000 && id >= 0; i++)
        {
            dist += Vector3.Distance(pts[prev].Position, pts[id].Position);
            if (dist > YellowRange) return false;
            if (dist > 3f && _incidentPoints.Contains(id))
            {
                distance = dist;
                return true;
            }
            prev = id;
            id = pts[id].NextId;
        }
        return false;
    }

    // ---------- overtaking ----------

    /// <summary>Closest car ahead in this AI's lane (AI or player): gap, its speed along our direction.</summary>
    private bool FindCarAhead(AiState ai, Vector3 forward, float lookAhead, out float gap, out float theirSpeed, out EntryCar? player, out AiState? aheadAi)
    {
        float bestGap = float.MaxValue, bestSpeed = 0;
        EntryCar? bestPlayer = null;
        AiState? bestAi = null, checking = null;
        var right = Right(forward);
        var pos = ai.Status.Position;
        float pre = ai.EntryCar.VehicleLengthPreMeters > 0 ? ai.EntryCar.VehicleLengthPreMeters : 2.5f;
        foreach (var other in _allAi)
        {
            if (other == ai) continue;
            checking = other;
            Check(other.Status.Position, other.Status.Velocity, null, other.EntryCar.VehicleLengthPostMeters);
        }
        checking = null;
        if (_cfg.OvertakePlayers)
        {
            foreach (var pl in _players)
                Check(pl.Status.Position, pl.Status.Velocity, pl, 2.5f);
        }
        gap = bestGap;
        theirSpeed = bestSpeed;
        player = bestPlayer;
        aheadAi = bestAi;
        return bestGap < float.MaxValue;

        void Check(Vector3 p, Vector3 vel, EntryCar? pl, float post)
        {
            var d = p - pos;
            if (MathF.Abs(d.Y) > 3f) return;
            float along = Vector3.Dot(d, forward);
            if (along <= 0 || along > lookAhead) return;
            if (MathF.Abs(Vector3.Dot(d, right)) > 1.6f) return; // other lane
            float speed = Vector3.Dot(vel, forward);
            if (speed < 1f) return;                              // standing/oncoming: yellow flag, not an overtake
            float g = along - pre - (post > 0 ? post : 2.5f);
            if (g < bestGap)
            {
                bestGap = MathF.Max(0, g);
                bestSpeed = speed;
                bestPlayer = pl;
                bestAi = checking;
            }
        }
    }

    /// <summary>
    /// BotDriver-style attack decision. Attack range: 3 + v·(0.12 + 0.18·aggr) + 10·aggr (+ 2·closing behind a player),
    /// at least 1.5 + v·(0.10 + 0.20·(1 - aggr)) + 4. Needed advantage (EMA of desired minus their speed, 4 s):
    /// (1.2 - 0.9·aggr)·(1.4 - 0.9·aggr), or simply closing faster than 1 m/s. Side: the inside of the next corner
    /// within 250 m (aggressive drivers only take the inside), else the free lane with the smallest move.
    /// </summary>
    private bool TryPlanOvertake(AiState ai, Track track, AiSpline spline, int pointId, Vector3 forward, long now, out int targetPoint)
    {
        targetPoint = -1;
        float v = ai.CurrentSpeed;
        float aggr = track.P.Aggression;
        if (Chasing(track, now)) aggr = MathF.Min(1f, aggr + 0.25f); // under pressure to get back past
        float dtPressure = Math.Clamp((now - track.PressureAt) / 1000f, 0f, 1f);
        track.PressureAt = now;

        if (v < 5 || !FindCarAhead(ai, forward, MathF.Max(50f, 3f * v), out float gap, out float theirSpeed, out var player, out var aheadAi))
        {
            track.Pressure = MathF.Max(0, track.Pressure - dtPressure); // decays when nobody is ahead
            return false;
        }

        float closing = v - theirSpeed;
        float sample = Math.Clamp(track.Applied - theirSpeed, -4f, 4f);
        track.Pressure += (sample - track.Pressure) * Math.Clamp(dtPressure / 4f, 0f, 1f);

        if (now < track.OvertakeCooldownUntil || track.AttackSideUntil != 0) return false;
        float attackRange = 3 + v * (0.12f + 0.18f * aggr) + 10 * aggr;
        if (player != null) attackRange += MathF.Max(0, closing) * 2f;
        attackRange = MathF.Max(attackRange, 1.5f + v * (0.10f + 0.20f * (1 - aggr)) + 4);
        if (Ext) attackRange *= SpotRangeMul(track); // AI extend: a good overtake zone attacks from further back
        float needAdvantage = (1.2f - 0.9f * aggr) * (1.4f - 0.9f * aggr);
        if (gap > attackRange || !(track.Pressure > needAdvantage || closing > 1f)) return false;

        // AI extend race director: one attacker per target, a limit per group, learned overtake spots
        object? claimTarget = (object?)player ?? aheadAi;
        if (claimTarget != null && !DirectorMayAttack(ai, track, claimTarget, now))
        {
            track.OvertakeCooldownUntil = now + 1500;
            return false;
        }

        LaneChanger.Neighbours(spline, pointId, _neighbours);
        float corner = NextCornerSide(spline, pointId, forward, 250f);
        var realRight = RealRight(forward);
        var here = LaneChanger.PositionOf(spline, pointId);
        int inside = -1, any = -1;
        float smallest = float.MaxValue;
        foreach (var cand in _neighbours)
        {
            if (!LaneFree(ai, spline, cand, forward, player)) continue;
            float lat = Vector3.Dot(LaneChanger.PositionOf(spline, cand) - here, realRight);
            if (corner != 0 && MathF.Sign(lat) == MathF.Sign(corner)) inside = cand;
            if (MathF.Abs(lat) < smallest) { smallest = MathF.Abs(lat); any = cand; }
        }
        // No lane on the inside: aggressive drivers still go round the outside when the corner is not close yet
        // (on a straight there is time to complete the pass before braking).
        bool cornerClose = NextCornerSide(spline, pointId, forward, MathF.Max(80f, 2.5f * v)) != 0;
        targetPoint = inside >= 0 ? inside : (cornerClose && aggr < 0.65f ? -1 : any);
        if (targetPoint < 0)
        {
            // AI extend: no free lane, pass an AI beside it with a sideways move (the obstacle patch lets us by)
            if (_aiExtendActive && _cfg.FreeLateral && player == null && aheadAi != null && now >= track.DefendUntil
                && TrySideAttack(ai, track, spline, pointId, forward, aheadAi, gap, closing, corner, cornerClose, aggr, now))
            {
                track.AttackUntil = now + 4000;
                track.OvertakeCooldownUntil = now + (long)((3 + _random.NextSingle() * 3) * (1.6f - aggr) * 1000) + 3000;
                track.Pressure = 0;
            }
            return false;
        }

        // Late braking while the attack runs, then a cooldown before the next attempt.
        track.AttackUntil = now + (long)(LaneChangeDurationMs(v) + 4000);
        if (claimTarget != null)
            DirectorClaim(ai, track, claimTarget, Vector3.Dot(LaneChanger.PositionOf(spline, targetPoint) - here, realRight), track.AttackUntil + 3000, now);
        track.OvertakeCooldownUntil = now + (long)((3 + _random.NextSingle() * 3) * (1.6f - aggr) * 1000) + (long)LaneChangeDurationMs(v);
        track.Pressure = 0;
        return true;
    }

    // ---------- AI around each player (statistics) ----------

    private sealed class AroundStat { public long Sum300, Sum100, Ahead, Behind; public int N, Min = int.MaxValue, Max; }
    private readonly Dictionary<EntryCar, AroundStat> _around = new();

    /// <summary>How many AI cars each player has around him (within 300 m and 100 m, ahead/behind). Logged every 10 s.</summary>
    private void CountAiAroundPlayers()
    {
        foreach (var pl in _players)
        {
            if (!_around.TryGetValue(pl, out var st)) _around[pl] = st = new AroundStat();
            var pos = pl.Status.Position;
            var vel = pl.Status.Velocity;
            var fwd = vel.LengthSquared() > 1f ? Vector3.Normalize(vel) : Vector3.Zero;
            int n300 = 0, n100 = 0;
            foreach (var ai in _allAi)
            {
                var d = ai.Status.Position - pos;
                float sq = d.LengthSquared();
                if (sq > 300f * 300f) continue;
                n300++;
                if (sq < 100f * 100f) n100++;
                if (Vector3.Dot(d, fwd) >= 0) st.Ahead++; else st.Behind++;
            }
            st.Sum300 += n300;
            st.Sum100 += n100;
            st.N++;
            st.Min = Math.Min(st.Min, n300);
            st.Max = Math.Max(st.Max, n300);
        }
    }

    private void WriteAroundStats()
    {
        foreach (var (pl, st) in _around)
        {
            if (st.N == 0) continue;
            Log.Information("RubberbandPlugin around {Player}: ai300m avg={Avg:F1} min={Min} max={Max} ai100m avg={Avg100:F1} ahead={Ahead:F0}% chaseStarts={Chase} chasingSamples={Chasing}",
                pl.Client?.Name ?? $"car {pl.SessionId}", (float)st.Sum300 / st.N, st.Min, st.Max, (float)st.Sum100 / st.N,
                st.Ahead + st.Behind > 0 ? 100f * st.Ahead / (st.Ahead + st.Behind) : 0, _statChaseStarts, _statChasing);
        }
        _around.Clear();
        Interlocked.Exchange(ref _statChaseStarts, 0);
        _statChasing = 0;
    }

    // ---------- chasing ----------

    private int _statChaseStarts, _statChasing;
    private int _statDefendVsPlayer, _statDefendVsAi;

    private bool Chasing(Track track, long now) => _cfg.ChasePlayers && track.ChasePlayer != null && now < track.ChaseUntil;

    /// <summary>
    /// Starts a chase when the nearest player goes from behind to ahead of this AI (he just passed it), and keeps it
    /// going while the AI stays in touch. While chasing the AI aims a bit above the player's speed (more the bigger the
    /// gap), brakes later and corners faster (see CornerBrakeCap) and attacks more eagerly: it hangs on and keeps the
    /// pressure on, so the player has to stay clean. Ends when the gap grows beyond ChaseGapMeters, when the AI is back
    /// in front, or after ChaseSeconds without being close.
    /// </summary>
    private bool UpdateChase(AiState ai, Track track, Vector3 forward, long now, out float chaseTarget)
    {
        chaseTarget = 0;
        if (!_cfg.ChasePlayers) return false;
        var pos = ai.Status.Position;

        // passed? nearest player within 40 m went from behind to in front
        EntryCar? nearest = null;
        float bestSq = 40f * 40f, signed = 0;
        foreach (var pl in _players)
        {
            var d = pl.Status.Position - pos;
            if (MathF.Abs(d.Y) > 4f) continue;
            float sq = d.LengthSquared();
            if (sq < bestSq) { bestSq = sq; nearest = pl; signed = Vector3.Dot(d, forward); }
        }
        if (nearest != null && nearest == track.NearPlayer && track.NearSigned < -1f && signed > 1f
            && Vector3.Dot(nearest.Status.Velocity, forward) > 0)
        {
            if (!Chasing(track, now)) Interlocked.Increment(ref _statChaseStarts);
            track.ChasePlayer = nearest;
            track.ChaseUntil = now + (long)(Math.Clamp(_cfg.ChaseSeconds, 5f, 120f) * 1000);
        }
        track.NearPlayer = nearest;
        track.NearSigned = signed;

        if (!Chasing(track, now))
        {
            if (track.ChasePlayer != null && track.ChaseUntil > 0) _telChaseTimeout++; // ran out of time
            track.ChasePlayer = null;
            track.ChaseUntil = 0;
            return false;
        }
        var cp = track.ChasePlayer!;
        if (!_players.Contains(cp)) { track.ChaseUntil = 0; return false; }
        var dp = cp.Status.Position - pos;
        float along = Vector3.Dot(dp, forward);
        if (along > _cfg.ChaseGapMeters) { track.ChaseUntil = 0; _telChaseLost++; return false; }      // lost him
        if (along < -15f) { track.ChaseUntil = 0; _telChaseRepassed++; return false; }                  // back in front
        if (along < 80f) track.ChaseUntil = Math.Max(track.ChaseUntil, now + 8000); // still in touch: keep pushing
        _telChaseGapSum += along;
        _telChaseGapN++;

        float playerSpeed = MathF.Max(0, Vector3.Dot(cp.Status.Velocity, forward));
        float t = Math.Clamp((along - 10f) / 40f, 0f, 1f); // close: match his speed, further back: close the gap
        chaseTarget = playerSpeed * (1.02f + Math.Clamp(_cfg.ChaseBoostPercent, 0f, 50f) / 100f * t);
        _statChasing++;
        return true;
    }

    // ---------- defending ----------

    /// <summary>
    /// One move to the inside of the next corner (within 250 m) when a faster car is right behind in the same
    /// lane. Against players: DefendPlayersPercent sets how early (gap up to 2 + 10·aggr·p m), how often
    /// (chance p·(0.4 + 0.6·aggr) per corner) and how far (0.8 + 1.8·p m). Against AI: DefendAiPercent is the chance
    /// scale, smaller by default so the AI races each other without constant weaving. Never when the attacker is
    /// already on the inside (no chopping), never twice for the same corner (one move, like the sporting rules).
    /// </summary>
    private bool TryPlanDefend(AiState ai, Track track, AiSpline spline, int pointId, Vector3 forward, long now, out int targetPoint)
    {
        targetPoint = -1;
        float pPlayers = Math.Clamp(_cfg.DefendPlayersPercent, 0f, 100f) / 100f;
        float pAi = Math.Clamp(_cfg.DefendAiPercent, 0f, 100f) / 100f;
        if (pPlayers <= 0 && pAi <= 0) return false;
        float aggr = track.P.Aggression;
        var pos = ai.Status.Position;
        var right = Right(forward);
        float post = ai.EntryCar.VehicleLengthPostMeters > 0 ? ai.EntryCar.VehicleLengthPostMeters : 2.5f;

        // closest faster car right behind, roughly in our lane
        float bestGap = float.MaxValue;
        float gapPlayers = pPlayers > 0 ? 2 + 10 * aggr * pPlayers : -10;
        float gapAi = pAi > 0 ? 2 + 8 * aggr : -10;
        EntryCar? attackerPlayer = null;
        Vector3 attackerPos = default;
        bool found = false;
        void Check(Vector3 p, Vector3 vel, EntryCar? pl)
        {
            var d = p - pos;
            if (MathF.Abs(d.Y) > 3f) return;
            float along = -Vector3.Dot(d, forward) - post - 2.5f; // gap behind
            if (along < -1 || along > bestGap || along > (pl != null ? gapPlayers : gapAi)) return;
            if (MathF.Abs(Vector3.Dot(d, right)) > 2f) return;
            if (Vector3.Dot(vel, forward) < ai.CurrentSpeed + 1f && along > 3f) return; // not faster, not right on us
            bestGap = along;
            attackerPlayer = pl;
            attackerPos = p;
            found = true;
        }
        foreach (var pl in _players) Check(pl.Status.Position, pl.Status.Velocity, pl);
        foreach (var other in _allAi) if (other != ai) Check(other.Status.Position, other.Status.Velocity, null);
        if (!found) return false;

        int entry = NextCornerEntry(spline, pointId, 250f, _cfg.CornerRadiusMeters);
        if (entry < 0 || entry == track.DefendCorner) return false;
        float corner = NextCornerSide(spline, pointId, forward, 250f);
        if (corner == 0) return false;
        var realRight = RealRight(forward);
        if (Vector3.Dot(attackerPos - pos, realRight) * corner > 1f) return false; // attacker already inside

        track.DefendCorner = entry; // decided once per corner
        if (Ext && !DirectorMayDefend(track)) return false; // AI extend: only the car that is really attacked defends
        bool vsPlayer = attackerPlayer != null;
        float chance = vsPlayer ? pPlayers * (0.4f + 0.6f * aggr) : pAi * (0.3f + 0.6f * aggr);
        if (_random.NextSingle() > chance) return false;
        if (vsPlayer) Interlocked.Increment(ref _statDefendVsPlayer); else Interlocked.Increment(ref _statDefendVsAi);

        LaneChanger.Neighbours(spline, pointId, _neighbours);
        var here = LaneChanger.PositionOf(spline, pointId);
        foreach (var cand in _neighbours)
        {
            float lat = Vector3.Dot(LaneChanger.PositionOf(spline, cand) - here, realRight);
            if (MathF.Sign(lat) == MathF.Sign(corner) && LaneFree(ai, spline, cand, forward, attackerPlayer))
            {
                targetPoint = cand;
                return true;
            }
        }

        // No lane on the inside: close the door with a sideways move (free lateral position) until past the corner entry.
        if (_cfg.FreeLateral && SideFree(ai, forward, corner))
        {
            float dist = Vector3.Distance(here, LaneChanger.PositionOf(spline, entry));
            float v = MathF.Max(5f, ai.CurrentSpeed);
            // towards the inside, ClampToRoom keeps it on track; firmer against players with a high setting
            float move = vsPlayer ? 0.8f + 1.8f * pPlayers * (0.6f + 0.4f * aggr) : 1.0f + 1.0f * aggr;
            track.DefendOffset = -corner * move; // along Right() (= real left)
            track.DefendUntil = now + (long)((dist / v + 2.5f) * 1000);
            Interlocked.Increment(ref _statSideDefend);
        }
        return false;
    }

    /// <summary>No car (AI or player) beside us on the real side <paramref name="realSide"/> (+1 right, -1 left).</summary>
    private bool SideFree(AiState ai, Vector3 forward, float realSide)
    {
        var pos = ai.Status.Position;
        var realRight = RealRight(forward);
        bool Blocks(Vector3 p)
        {
            var d = p - pos;
            if (MathF.Abs(d.Y) > 3f) return false;
            float along = Vector3.Dot(d, forward);
            float lat = Vector3.Dot(d, realRight) * realSide;
            return MathF.Abs(along) < 7f && lat > 0.5f && lat < 4.5f;
        }
        foreach (var pl in _players) if (Blocks(pl.Status.Position)) return false;
        foreach (var other in _allAi) if (other != ai && Blocks(other.Status.Position)) return false;
        return true;
    }
}
