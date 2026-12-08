using System.Numerics;
using AssettoServer.Server;
using AssettoServer.Server.Ai;
using Serilog;

namespace RubberbandPlugin;

/// <summary>
/// Extra measurements for tuning, logged every 10 s as "RubberbandPlugin telemetry ...":
/// - spawn: how far from the nearest player AI cars appear (ahead/behind) and their speed relative to him
/// - despawn: how far from the nearest player AI cars were when they disappeared or respawned
/// - approach: closing speed of a player on the nearest AI ahead at 50..150 m, and at the moment he gets within 50 m
/// - follow: time gap of the nearest AI behind a player (within 100 m)
/// - speed: average speed of players and of the AI within 300 m
/// - chase: average gap while chasing, how chases end (lost / passed back / time)
/// - defend: moves against players and against AI
/// Server thread only (Tick), except the chase counters which are written from the same thread.
/// </summary>
public partial class Rubberband
{
    private sealed class Stat
    {
        public double Sum; public int N; public float Min = float.MaxValue, Max = float.MinValue;
        public void Add(float v) { Sum += v; N++; if (v < Min) Min = v; if (v > Max) Max = v; }
        public string Text(string fmt = "F0") => N == 0 ? "-" : $"{(Sum / N).ToString(fmt)} [{Min.ToString(fmt)}..{Max.ToString(fmt)}] n={N}";
        public void Reset() { Sum = 0; N = 0; Min = float.MaxValue; Max = float.MinValue; }
    }

    private readonly Stat _telSpawnDist = new(), _telSpawnSpeedDiff = new(), _telDespawnDist = new();
    private readonly Stat _telClosing = new(), _telCatchClosing = new(), _telFollowGap = new();
    private readonly Stat _telPlayerSpeed = new(), _telAiSpeed = new();
    private int _telSpawnAhead, _telSpawnBehind, _telDespawnAhead, _telDespawnBehind, _telClosingFast;
    private int _telChaseLost, _telChaseRepassed, _telChaseTimeout;
    private double _telChaseGapSum;
    private int _telChaseGapN;

    // last nearest AI ahead per player, to detect "got within 50 m"
    private readonly Dictionary<EntryCar, (AiState? ai, float gap)> _telAhead = new();

    /// <summary>Nearest player to this AI: distance and signed distance along the player's direction (+ = AI ahead of him).</summary>
    private bool NearestPlayer(Vector3 pos, out EntryCar? player, out float dist, out float signed)
    {
        player = null; dist = float.MaxValue; signed = 0;
        foreach (var pl in _players)
        {
            var d = pos - pl.Status.Position;
            float sq = d.LengthSquared();
            if (sq >= dist * dist) continue;
            dist = MathF.Sqrt(sq);
            player = pl;
            var v = pl.Status.Velocity;
            signed = v.LengthSquared() > 1f ? Vector3.Dot(d, Vector3.Normalize(v)) : dist;
        }
        return player != null;
    }

    /// <summary>Called when an AI car (re)spawns: where relative to the player, and how fast compared to him.</summary>
    private void TelemetrySpawn(AiState ai, Track track, bool respawn)
    {
        if (respawn && track.LastPlayerDist > 0)
        {
            _telDespawnDist.Add(track.LastPlayerDist);
            if (track.LastPlayerSigned >= 0) _telDespawnAhead++; else _telDespawnBehind++;
        }
        if (!NearestPlayer(ai.Status.Position, out var pl, out float dist, out float signed)) return;
        _telSpawnDist.Add(dist);
        if (signed >= 0) _telSpawnAhead++; else _telSpawnBehind++;
        var fwd = pl!.Status.Velocity.LengthSquared() > 1f ? Vector3.Normalize(pl.Status.Velocity) : Vector3.Zero;
        if (fwd != Vector3.Zero)
            _telSpawnSpeedDiff.Add((Vector3.Dot(ai.Status.Velocity, fwd) - Vector3.Dot(pl.Status.Velocity, fwd)) * 3.6f);
    }

    /// <summary>Every tick per AI: remember where it is relative to the nearest player (for the despawn statistic).</summary>
    private void TelemetryTrack(AiState ai, Track track)
    {
        if (NearestPlayer(ai.Status.Position, out _, out float dist, out float signed))
        {
            track.LastPlayerDist = dist;
            track.LastPlayerSigned = signed;
        }
    }

    /// <summary>Every tick: per player the nearest AI ahead (closing speed) and behind (time gap), plus speeds.</summary>
    private void TelemetryPlayers()
    {
        foreach (var pl in _players)
        {
            var vel = pl.Status.Velocity;
            if (vel.LengthSquared() < 4f) continue; // standing in the pits or stopped
            var fwd = Vector3.Normalize(vel);
            float pSpeed = vel.Length();
            _telPlayerSpeed.Add(pSpeed * 3.6f);
            var pos = pl.Status.Position;

            AiState? ahead = null, behind = null;
            float aheadGap = float.MaxValue, behindGap = float.MaxValue, aheadSpeed = 0, behindSpeed = 0;
            foreach (var ai in _allAi)
            {
                var d = ai.Status.Position - pos;
                if (MathF.Abs(d.Y) > 5f) continue;
                float sq = d.LengthSquared();
                if (sq > 300f * 300f) continue;
                float aiFwd = Vector3.Dot(ai.Status.Velocity, fwd);
                if (aiFwd < 1f) continue; // other direction or standing
                _telAiSpeed.Add(aiFwd * 3.6f);
                float along = Vector3.Dot(d, fwd);
                float lateral = MathF.Sqrt(MathF.Max(0, sq - along * along));
                if (lateral > 8f) continue; // not on our part of the track (other side of a hairpin)
                if (along > 0 && along < aheadGap) { aheadGap = along; ahead = ai; aheadSpeed = aiFwd; }
                if (along < 0 && -along < behindGap) { behindGap = -along; behind = ai; behindSpeed = aiFwd; }
            }

            if (ahead != null)
            {
                float closingKph = (pSpeed - aheadSpeed) * 3.6f;
                if (aheadGap is >= 50f and <= 150f)
                {
                    _telClosing.Add(closingKph);
                    if (closingKph > 30f) _telClosingFast++;
                }
                if (_telAhead.TryGetValue(pl, out var prev) && prev.ai == ahead && prev.gap >= 50f && aheadGap < 50f)
                    _telCatchClosing.Add(closingKph);
                _telAhead[pl] = (ahead, aheadGap);
            }
            else
            {
                _telAhead.Remove(pl);
            }

            if (behind != null && behindGap < 100f && behindSpeed > 5f)
                _telFollowGap.Add(behindGap / behindSpeed);
        }
    }

    private void WriteTelemetry()
    {
        if (_telPlayerSpeed.N == 0 && _telSpawnDist.N == 0) return;
        Log.Information(
            "RubberbandPlugin telemetry: spawn dist={Spawn} m ahead={SpawnAhead} behind={SpawnBehind} speedVsPlayer={SpawnSpeed} km/h | " +
            "despawn dist={Despawn} m ahead={DespawnAhead} behind={DespawnBehind} | " +
            "approach closing@50-150m={Closing} km/h fast(>30)={Fast} closing@catch(50m)={Catch} km/h | " +
            "aiBehindGap={Follow} s | speed player={PSpeed} ai={ASpeed} km/h | " +
            "chase gap={ChaseGap} m ended lost={Lost} repassed={Repassed} timeout={Timeout} | defend vsPlayer={DefP} vsAi={DefA}",
            _telSpawnDist.Text(), _telSpawnAhead, _telSpawnBehind, _telSpawnSpeedDiff.Text(),
            _telDespawnDist.Text(), _telDespawnAhead, _telDespawnBehind,
            _telClosing.Text(), _telClosingFast, _telCatchClosing.Text(),
            _telFollowGap.Text("F2"), _telPlayerSpeed.Text(), _telAiSpeed.Text(),
            _telChaseGapN > 0 ? (_telChaseGapSum / _telChaseGapN).ToString("F0") : "-", _telChaseLost, _telChaseRepassed, _telChaseTimeout,
            Volatile.Read(ref _statDefendVsPlayer), Volatile.Read(ref _statDefendVsAi));

        foreach (var s in new[] { _telSpawnDist, _telSpawnSpeedDiff, _telDespawnDist, _telClosing, _telCatchClosing, _telFollowGap, _telPlayerSpeed, _telAiSpeed })
            s.Reset();
        _telSpawnAhead = _telSpawnBehind = _telDespawnAhead = _telDespawnBehind = _telClosingFast = 0;
        _telChaseLost = _telChaseRepassed = _telChaseTimeout = 0;
        _telChaseGapSum = 0;
        _telChaseGapN = 0;
        Interlocked.Exchange(ref _statDefendVsPlayer, 0);
        Interlocked.Exchange(ref _statDefendVsAi, 0);
    }
}
