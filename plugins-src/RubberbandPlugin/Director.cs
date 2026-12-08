using System.Numerics;
using AssettoServer.Server;
using AssettoServer.Server.Ai;
using AssettoServer.Server.Ai.Splines;
using Serilog;

namespace RubberbandPlugin;

/// <summary>
/// AI extend: race director. Every tick one sorted race order of all cars (AI and players) by track position in
/// meters along the base lane (the leftmost lane in this direction), with the car ahead and behind, gaps and groups.
///
/// - Overtakes: two neighbours swapping places (both within 30 m, with 2 m hysteresis) is a pass, for AI, players and
///   lane changes alike.
/// - Attack claims: one attacker per target, at most DirectorMaxAttackersPerGroup attackers per group. Released on a
///   pass, give-up, timeout or respawn.
/// - Defending: only the car that is really attacked (a claim on it, or a player within 1 s behind).
/// - Pressure: at most DirectorPressureCars AI pushing behind the same player; the rest follows calmly.
/// - Cohesion: in an AI group without a player close by, a straggler gets up to +DirectorCohesionPercent and the head
///   up to the same less.
/// Everything runs on the timer thread.
/// </summary>
public partial class Rubberband
{
    private struct OrderEntry
    {
        public AiState? Ai;
        public EntryCar? Player;
        public Track? Track;
        public float S, Speed;
        public Vector3 Pos, Fwd;
        public int Id;
        public byte Spawn;
        public object Key => (object?)Ai ?? Player!;
    }

    private sealed class PairState { public sbyte Sign; public int SpawnKey; public long Seen; }

    private bool DirectorOn => Ext && _cfg.DirectorEnabled;
    private float GroupGap => Math.Clamp(_cfg.DirectorGroupGapSeconds, 0.5f, 3f);

    // base lane track position per spline point (NaN = not on the main loop)
    private AiSpline? _dirSpline;
    private float[]? _sOf;
    private float _lapLength;

    private readonly List<OrderEntry> _order = new();
    private readonly Dictionary<object, int> _entityIds = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<long, PairState> _pairs = new();
    private readonly List<long> _pairsStale = new();
    private readonly Dictionary<EntryCar, List<(float Dist, AiState Ai, Track Track)>> _behindPlayer = new();
    private int _dirGroups, _dirGroupSamples, _dirGroupSum;
    private long _dirLastCleanup;

    // stats, reset per log period (and totals)
    private int _statClaims, _statClaimsDeniedTarget, _statClaimsDeniedGroup, _statClaimsDeniedSpot, _statDefendsDenied;
    private int _statPressureCapped, _statCohesion, _statSwaps, _statSwapsClaimed, _statSwapsPlayer, _statClaimsFailed;
    private int _totSwaps, _totSwapsClaimed, _totClaims;

    /// <summary>Signed distance from a to b along the track (+ = b ahead), wrapped around the lap.</summary>
    private float TrackDelta(float a, float b)
    {
        float d = b - a;
        if (_lapLength > 0)
        {
            if (d > _lapLength / 2) d -= _lapLength;
            else if (d < -_lapLength / 2) d += _lapLength;
        }
        return d;
    }

    // ---------- base lane positions ----------

    private void InitDirector(AiSpline spline)
    {
        _dirSpline = spline;
        var pts = spline.Points;
        var ops = spline.Operations;
        int n = pts.Length;
        var baseOf = new int[n];
        var isBase = new bool[n];
        for (int i = 0; i < n; i++)
        {
            int id = i;
            for (int k = 0; k < 8; k++)
            {
                int l = pts[id].LeftId;
                if (l < 0 || !ops.IsSameDirection(id, l)) break;
                id = l;
            }
            baseOf[i] = id;
            isBase[id] = true;
        }

        // chains along NextId over base points; open chains first (start without predecessor), then loops
        var hasPred = new bool[n];
        for (int i = 0; i < n; i++)
        {
            int nx = pts[i].NextId;
            if (isBase[i] && nx >= 0 && nx < n) hasPred[nx] = true;
        }
        var sBase = new float[n];
        var comp = new int[n];
        Array.Fill(comp, -1);
        var compLen = new List<float>();
        var compClosed = new List<bool>();
        var compStart = new List<int>();
        for (int pass = 0; pass < 2; pass++)
        {
            for (int start = 0; start < n; start++)
            {
                if (!isBase[start] || comp[start] >= 0 || (pass == 0 && hasPred[start])) continue;
                int c = compLen.Count;
                float s = 0;
                int id = start;
                bool closed = false;
                for (int guard = 0; guard < n; guard++)
                {
                    comp[id] = c;
                    sBase[id] = s;
                    int nx = pts[id].NextId;
                    if (nx < 0 || nx >= n) break;
                    s += Vector3.Distance(pts[id].Position, pts[nx].Position);
                    if (nx == start) { closed = true; break; }
                    if (comp[nx] >= 0) break;
                    id = nx;
                }
                compLen.Add(s);
                compClosed.Add(closed);
                compStart.Add(start);
            }
        }
        if (compLen.Count == 0) { _sOf = null; return; }
        int main = 0;
        for (int c = 1; c < compLen.Count; c++) if (compLen[c] > compLen[main]) main = c;
        _lapLength = compClosed[main] ? compLen[main] : 0;

        // every point (all lanes, separate lane chains, pit lane) gets s from the nearest point of the main base lane,
        // projected on its direction: lanes are not always linked with LeftId, and linked points need not line up
        _mainLine.Clear();
        _mainGrid.Clear();
        for (int id = compStart[main], guard = 0; guard < n; guard++)
        {
            int nx = pts[id].NextId;
            var dir = nx >= 0 && nx < n ? pts[nx].Position - pts[id].Position : Vector3.Zero;
            float segLen = dir.Length();
            int idx = _mainLine.Count;
            _mainLine.Add((pts[id].Position, segLen > 1e-4f ? dir / segLen : Vector3.Zero, sBase[id], segLen));
            long key = MainKey((int)MathF.Floor(pts[id].Position.X / MainCell), (int)MathF.Floor(pts[id].Position.Z / MainCell));
            if (!_mainGrid.TryGetValue(key, out var list)) _mainGrid[key] = list = new List<int>();
            list.Add(idx);
            if (nx < 0 || nx >= n || nx == compStart[main] || comp[nx] != main) break;
            id = nx;
        }
        _sOf = new float[n];
        for (int i = 0; i < n; i++) _sOf[i] = SOfPosition(pts[i].Position);

        InitOvertakeSpots(spline, baseOf, comp, main, sBase, compStart[main], compLen[main]);
        Log.Information("RubberbandPlugin director: race order on base lane, {Len:F0} m ({Kind}), {Comps} chain(s)",
            compLen[main], compClosed[main] ? "closed lap" : "open", compLen.Count);
    }

    private const float MainCell = 20f;
    private readonly List<(Vector3 Pos, Vector3 Dir, float S, float Len)> _mainLine = new();
    private readonly Dictionary<long, List<int>> _mainGrid = new();
    private static long MainKey(int cx, int cz) => ((long)cx << 32) ^ (uint)cz;

    /// <summary>Track position (meters along the main base lane) of a world position, NaN when more than 20 m from it.</summary>
    private float SOfPosition(Vector3 pos)
    {
        int cx = (int)MathF.Floor(pos.X / MainCell), cz = (int)MathF.Floor(pos.Z / MainCell);
        float bestSq = 20f * 20f;
        int best = -1;
        for (int dx = -1; dx <= 1; dx++)
        for (int dz = -1; dz <= 1; dz++)
        {
            if (!_mainGrid.TryGetValue(MainKey(cx + dx, cz + dz), out var list)) continue;
            foreach (int i in list)
            {
                var d = pos - _mainLine[i].Pos;
                if (MathF.Abs(d.Y) > 5f) continue; // bridges and crossings
                float sq = d.X * d.X + d.Z * d.Z;
                if (sq < bestSq) { bestSq = sq; best = i; }
            }
        }
        if (best < 0) return float.NaN;
        var m = _mainLine[best];
        float along = Math.Clamp(Vector3.Dot(pos - m.Pos, m.Dir), -m.Len, m.Len);
        float s = m.S + along;
        if (_lapLength > 0) s = ((s % _lapLength) + _lapLength) % _lapLength;
        return s;
    }

    private int EntityId(object key)
    {
        if (!_entityIds.TryGetValue(key, out int id)) _entityIds[key] = id = _entityIds.Count + 1;
        return id;
    }

    // ---------- every tick ----------

    private void UpdateDirector(long now)
    {
        if (_dirSpline == null && _allAi.Count > 0)
        {
            var sp = _laneChanger.SplineOf(_allAi[0]);
            if (sp != null) InitDirector(sp);
        }
        if (_sOf == null || _dirSpline == null) return;

        _order.Clear();
        foreach (var ai in _allAi)
        {
            if (!_tracks.TryGetValue(ai, out var tr)) continue;
            tr.UnderAttack = false;
            tr.CalmFor = null;
            tr.Group = -1;
            tr.OrderS = float.NaN;
            float s = SOfPosition(ai.Status.Position);
            if (float.IsNaN(s)) continue;
            tr.OrderS = s;
            var vel = ai.Status.Velocity;
            _order.Add(new OrderEntry
            {
                Ai = ai, Track = tr, S = s, Speed = vel.Length(), Pos = ai.Status.Position,
                Fwd = vel.LengthSquared() > 0.25f ? Vector3.Normalize(vel) : Vector3.Zero, Id = EntityId(ai), Spawn = ai.SpawnCounter,
            });
        }
        foreach (var pl in _players)
        {
            float ps = SOfPosition(pl.Status.Position);
            if (float.IsNaN(ps)) continue;
            var vel = pl.Status.Velocity;
            _order.Add(new OrderEntry
            {
                Player = pl, S = ps, Speed = vel.Length(), Pos = pl.Status.Position,
                Fwd = vel.LengthSquared() > 0.25f ? Vector3.Normalize(vel) : Vector3.Zero, Id = EntityId(pl),
            });
        }
        int count = _order.Count;
        if (count == 0) return;
        _order.Sort((a, b) => a.S.CompareTo(b.S));

        DetectSwaps(now);
        BuildGroups();
        UpdateClaims(now);
        UpdatePressure();
        UpdateOvertakeSpots(now);
    }

    /// <summary>Gap in seconds from entry i to the car ahead of it in the circular order (+inf if alone).</summary>
    private float GapAheadSeconds(int i, out int ahead)
    {
        int count = _order.Count;
        ahead = -1;
        if (count < 2) return float.PositiveInfinity;
        int j = (i + 1) % count;
        if (j == 0 && _lapLength <= 0) return float.PositiveInfinity; // open track: nobody ahead of the leader
        float ds = TrackDelta(_order[i].S, _order[j].S);
        if (ds < 0) ds += _lapLength;
        ahead = j;
        return ds / MathF.Max(5f, _order[i].Speed);
    }

    private void BuildGroups()
    {
        int count = _order.Count;
        float g = GroupGap;
        // start after the largest gap so a group is never split at the lap line
        int start = 0;
        float largest = -1;
        for (int i = 0; i < count; i++)
        {
            int prev = (i - 1 + count) % count;
            float gap = GapAheadSeconds(prev, out _);
            if (gap > largest) { largest = gap; start = i; }
        }
        int group = -1;
        var groupHasPlayer = new List<bool>();
        var groupSize = new List<int>();
        for (int k = 0; k < count; k++)
        {
            int i = (start + k) % count;
            int prev = (i - 1 + count) % count;
            if (k == 0 || GapAheadSeconds(prev, out _) > g)
            {
                group++;
                groupHasPlayer.Add(false);
                groupSize.Add(0);
            }
            var e = _order[i];
            groupSize[group]++;
            if (e.Player != null) groupHasPlayer[group] = true;
            if (e.Track != null) e.Track.Group = group;
        }
        _dirGroups = group + 1;
        _dirGroupSum += _dirGroups;
        _dirGroupSamples++;

        // per AI: gaps, head of group, player close behind the group (cohesion off), player right behind (may defend)
        for (int k = 0; k < count; k++)
        {
            int i = (start + k) % count;
            var e = _order[i];
            if (e.Track == null) continue;
            var t = e.Track;
            float ahead = GapAheadSeconds(i, out int ai);
            int prev = (i - 1 + count) % count;
            float behind = prev != i ? GapAheadSeconds(prev, out _) : float.PositiveInfinity;
            t.GapAheadSec = ahead;
            t.GapBehindSec = behind;
            t.GroupHead = ai < 0 || _order[ai].Track?.Group != t.Group || ahead > g;
            t.GroupSize = groupSize[t.Group];
            t.GroupHasPlayer = groupHasPlayer[t.Group];
            if (prev != i && _order[prev].Player != null)
            {
                if (behind <= 1f) t.UnderAttack = true;
                if (behind <= 2f) t.GroupHasPlayer = true; // player right behind: no cohesion for this car
            }
        }
        // a player right behind the tail of a group: no cohesion for the whole group
        for (int k = 0; k < count; k++)
        {
            int i = (start + k) % count;
            var e = _order[i];
            if (e.Player == null) continue;
            float gap = GapAheadSeconds(i, out int ah);
            if (ah < 0 || gap > 2f || _order[ah].Track == null) continue;
            int grp = _order[ah].Track!.Group;
            foreach (var o in _order) if (o.Track != null && o.Track.Group == grp) o.Track.GroupHasPlayer = true;
        }
    }

    // ---------- overtakes from the race order ----------

    private void DetectSwaps(long now)
    {
        int count = _order.Count;
        for (int i = 0; i < count; i++)
        {
            var a = _order[i];
            for (int k = 1; k < count; k++)
            {
                int j = (i + k) % count;
                var b = _order[j];
                float ds = TrackDelta(a.S, b.S);
                if (MathF.Abs(ds) > 40f) break;
                if (a.Player != null && b.Player != null) continue;
                var d = b.Pos - a.Pos;
                if (MathF.Abs(d.Y) > 4f || d.LengthSquared() > 30f * 30f) continue;
                // pair key: lower id first, sign + = higher id ahead
                bool aLow = a.Id < b.Id;
                long key = aLow ? ((long)a.Id << 32) | (uint)b.Id : ((long)b.Id << 32) | (uint)a.Id;
                int spawnKey = aLow ? (a.Spawn << 8) | b.Spawn : (b.Spawn << 8) | a.Spawn;
                float signed = aLow ? ds : -ds;
                if (!_pairs.TryGetValue(key, out var st)) _pairs[key] = st = new PairState { SpawnKey = spawnKey };
                if (st.SpawnKey != spawnKey || now - st.Seen > 1000) { st.Sign = 0; st.SpawnKey = spawnKey; }
                st.Seen = now;
                if (MathF.Abs(signed) < 2f) continue; // side by side: no decision yet
                sbyte sign = (sbyte)(signed > 0 ? 1 : -1);
                if (st.Sign != 0 && sign != st.Sign)
                {
                    // the car now ahead passed the other one
                    bool bAhead = ds > 0;
                    OnSwap(bAhead ? b : a, bAhead ? a : b, now);
                }
                st.Sign = sign;
            }
        }
        if (now - _dirLastCleanup > 5000)
        {
            _dirLastCleanup = now;
            _pairsStale.Clear();
            foreach (var (k, st) in _pairs) if (now - st.Seen > 5000) _pairsStale.Add(k);
            foreach (var k in _pairsStale) _pairs.Remove(k);
        }
    }

    private void OnSwap(OrderEntry passer, OrderEntry passed, long now)
    {
        _statSwaps++;
        _totSwaps++;
        var fwd = passed.Fwd != Vector3.Zero ? passed.Fwd : passer.Fwd;
        float realSide = Vector3.Dot(passer.Pos - passed.Pos, RealRight(fwd)) >= 0 ? 1 : -1;
        int bin = SpotBin(passer.S);
        string result;
        if (passer.Player != null)
        {
            _statSwapsPlayer++;
            SpotRecord(bin, realSide, attempt: true, success: true);
            result = "player";
        }
        else if (passer.Track != null && passer.Track.ClaimTarget != null && ReferenceEquals(passer.Track.ClaimTarget, passed.Key))
        {
            _statSwapsClaimed++;
            _totSwapsClaimed++;
            var t = passer.Track;
            SpotRecord(t.ClaimBin, t.ClaimSide, attempt: false, success: true);
            if (_cfg.DirectorEventLog)
                Log.Information("RubberbandPlugin director event: pass {Passer} -> {Passed} zone={Zone} side={Side} bins {Start}->{End} after {Sec:F1} s",
                    Name(passer), Name(passed), SpotZone(t.ClaimBin), t.ClaimSide > 0 ? "R" : "L", t.ClaimBin, bin, (now - t.ClaimAt) / 1000f);
            t.ClaimTarget = null;
            t.ClaimUntil = 0;
            return;
        }
        else result = "unclaimed";
        if (_cfg.DirectorEventLog)
            Log.Information("RubberbandPlugin director event: pass {Passer} -> {Passed} zone={Zone} side={Side} bin={Bin} ({Result})",
                Name(passer), Name(passed), SpotZone(bin), realSide > 0 ? "R" : "L", bin, result);
    }

    private static string Name(OrderEntry e) =>
        e.Player != null ? (e.Player.Client?.Name ?? $"player {e.Player.SessionId}") : $"ai {e.Ai!.EntryCar.SessionId}";

    // ---------- attack claims ----------

    /// <summary>
    /// Asked before an attack starts: false when another AI already attacks this target, the group has enough
    /// attackers, the target player already has enough AI pushing, or the learned overtake spots say this is a bad
    /// zone (unless aggressive, or exploring). Without the director (or AI extend) always true.
    /// </summary>
    private bool DirectorMayAttack(AiState ai, Track track, object target, long now)
    {
        if (!Ext) return true;
        if (DirectorOn)
        {
            if (target is EntryCar pl && ReferenceEquals(track.CalmFor, pl)) { _statClaimsDeniedTarget++; return false; }
            int maxGroup = Math.Clamp(_cfg.DirectorMaxAttackersPerGroup, 1, 3);
            int inGroup = 0;
            foreach (var other in _allAi)
            {
                if (other == ai || !_tracks.TryGetValue(other, out var ot) || ot.ClaimTarget == null || now >= ot.ClaimUntil) continue;
                if (ReferenceEquals(ot.ClaimTarget, target)) { _statClaimsDeniedTarget++; return false; }
                if (track.Group >= 0 && ot.Group == track.Group) inGroup++;
            }
            if (inGroup >= maxGroup) { _statClaimsDeniedGroup++; return false; }
        }
        if (!SpotAllows(track)) { _statClaimsDeniedSpot++; return false; }
        return true;
    }

    /// <summary>The attack starts: claim the target until <paramref name="until"/> and count an attempt at this spot.</summary>
    private void DirectorClaim(AiState ai, Track track, object target, float realSide, long until, long now)
    {
        if (!Ext) return;
        if (track.ClaimTarget != null && !ReferenceEquals(track.ClaimTarget, target)) ReleaseClaim(track, now, "replaced");
        track.ClaimTarget = target;
        track.ClaimTargetSpawn = target is AiState t ? t.SpawnCounter : (byte)0;
        track.ClaimUntil = until;
        track.ClaimAt = now;
        track.ClaimSide = realSide >= 0 ? 1 : -1;
        track.ClaimBin = float.IsNaN(track.OrderS) ? -1 : SpotBin(track.OrderS);
        SpotRecord(track.ClaimBin, track.ClaimSide, attempt: true, success: false);
        _statClaims++;
        _totClaims++;
    }

    private void ReleaseClaim(Track track, long now, string why)
    {
        if (track.ClaimTarget == null) return;
        _statClaimsFailed++;
        if (_cfg.DirectorEventLog)
            Log.Information("RubberbandPlugin director event: attack failed ({Why}) zone={Zone} side={Side} bin={Bin} after {Sec:F1} s",
                why, SpotZone(track.ClaimBin), track.ClaimSide > 0 ? "R" : "L", track.ClaimBin, (now - track.ClaimAt) / 1000f);
        track.ClaimTarget = null;
        track.ClaimUntil = 0;
    }

    private void UpdateClaims(long now)
    {
        foreach (var e in _order)
        {
            var t = e.Track;
            if (t == null || t.ClaimTarget == null) continue;
            var target = t.ClaimTarget;
            bool stale = target is AiState ta ? !ta.Initialized || ta.SpawnCounter != t.ClaimTargetSpawn : target is EntryCar pc && !_players.Contains(pc);
            if (stale) { ReleaseClaim(t, now, "target gone"); continue; }
            // still on it (within 15 m behind, a lane pass that takes longer): keep the claim, up to 20 s
            if (now >= t.ClaimUntil && t.AttackSideUntil == 0 && now - t.ClaimAt < 20_000)
            {
                float ts = float.NaN;
                foreach (var o in _order) if (ReferenceEquals(o.Key, target)) { ts = o.S; break; }
                float ds = float.IsNaN(ts) ? float.NaN : TrackDelta(e.S, ts);
                if (ds > -2f && ds < 15f) t.ClaimUntil = now + 1000;
            }
            if (now >= t.ClaimUntil) { ReleaseClaim(t, now, t.ClaimUntil == 0 ? "side attack ended" : "timeout"); continue; }
            if (target is AiState tai && _tracks.TryGetValue(tai, out var tt)) tt.UnderAttack = true;
        }
    }

    // ---------- pressure on players ----------

    private void UpdatePressure()
    {
        foreach (var list in _behindPlayer.Values) list.Clear();
        if (!DirectorOn) return;
        int max = Math.Clamp(_cfg.DirectorPressureCars, 0, 5);
        foreach (var p in _order)
        {
            if (p.Player == null) continue;
            if (!_behindPlayer.TryGetValue(p.Player, out var list)) _behindPlayer[p.Player] = list = new();
            foreach (var e in _order)
            {
                if (e.Track == null) continue;
                float behind = TrackDelta(e.S, p.S);
                if (behind <= 0 || behind > 80f || MathF.Abs(e.Pos.Y - p.Pos.Y) > 4f) continue;
                var t = e.Track;
                bool pushing = t.State is DriveState.Pressuring or DriveState.Attacking || ReferenceEquals(t.ChasePlayer, p.Player)
                    || ReferenceEquals(t.ClaimTarget, p.Player);
                if (pushing) list.Add((ReferenceEquals(t.ClaimTarget, p.Player) ? -1 : behind, e.Ai!, t));
            }
            if (list.Count <= max) continue;
            list.Sort((a, b) => a.Dist.CompareTo(b.Dist));
            for (int i = max; i < list.Count; i++)
            {
                list[i].Track.CalmFor = p.Player;
                _statPressureCapped++;
            }
        }
    }

    // ---------- speed rules (before ExtendSpeedRules, so its following distance and anti rear-end rule win) ----------

    private void DirectorSpeedRules(AiState ai, Track track, Vector3 forward, ref float target)
    {
        if (!DirectorOn) return;
        // calm behind a player that already has enough AI pushing: no closing in
        if (track.CalmFor != null)
        {
            var d = track.CalmFor.Status.Position - ai.Status.Position;
            if (Vector3.Dot(d, forward) < 60f)
            {
                float ps = MathF.Max(0, Vector3.Dot(track.CalmFor.Status.Velocity, forward));
                target = MathF.Min(target, MathF.Max(3f, ps - 0.5f));
            }
        }
        // group cohesion, only without a player in or right behind the group
        float c = Math.Clamp(_cfg.DirectorCohesionPercent, 0f, 5f) / 100f;
        if (c <= 0 || track.Group < 0 || track.GroupSize < 2 || track.GroupHasPlayer) return;
        float g = GroupGap;
        if (!track.GroupHead && track.GapAheadSec > 0.5f * g)
        {
            target *= 1 + c * Math.Clamp(track.GapAheadSec / g, 0f, 1f);
            _statCohesion++;
        }
        else if (track.GroupHead && track.GapBehindSec > 0.5f * g && track.GapBehindSec <= g)
        {
            target *= 1 - c * Math.Clamp(track.GapBehindSec / g, 0f, 1f);
            _statCohesion++;
        }
    }

    /// <summary>Defend gate: only the car that is really attacked may defend.</summary>
    private bool DirectorMayDefend(Track track)
    {
        if (!DirectorOn || track.UnderAttack) return true;
        _statDefendsDenied++;
        return false;
    }

    private void WriteDirectorStats()
    {
        if (!Ext) return;
        Log.Information(
            "RubberbandPlugin director: enabled={On} groups={Groups:F1} attackClaims={Claims} claimsDenied={Denied} (target={DT} group={DG} spot={DS}) claimsFailed={Failed} defendsDenied={DefDenied} pressureCapped={Capped} cohesion={Coh} swaps={Swaps} claimedPasses={Claimed} playerPasses={PlPasses} | total swaps={TSwaps} claims={TClaims} claimedPasses={TClaimed} | {Spots}",
            DirectorOn, _dirGroupSamples > 0 ? (float)_dirGroupSum / _dirGroupSamples : 0, _statClaims,
            _statClaimsDeniedTarget + _statClaimsDeniedGroup + _statClaimsDeniedSpot, _statClaimsDeniedTarget, _statClaimsDeniedGroup, _statClaimsDeniedSpot,
            _statClaimsFailed, _statDefendsDenied, _statPressureCapped, _statCohesion, _statSwaps, _statSwapsClaimed, _statSwapsPlayer,
            _totSwaps, _totClaims, _totSwapsClaimed, SpotStatsText());
        _statClaims = _statClaimsDeniedTarget = _statClaimsDeniedGroup = _statClaimsDeniedSpot = _statDefendsDenied = 0;
        _statPressureCapped = _statCohesion = _statSwaps = _statSwapsClaimed = _statSwapsPlayer = _statClaimsFailed = 0;
        _dirGroupSum = _dirGroupSamples = 0;
        ResetSpotStats();
    }
}
