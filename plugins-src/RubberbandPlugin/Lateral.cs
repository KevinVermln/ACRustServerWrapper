using System.Collections.Concurrent;
using System.Linq;
using System.Globalization;
using System.IO;
using System.Numerics;
using AssettoServer.Server;
using AssettoServer.Server.Ai;
using AssettoServer.Server.Ai.Splines;
using AssettoServer.Shared.Network.Packets.Outgoing;
using Serilog;

namespace RubberbandPlugin;

/// <summary>
/// Free lateral position: every AI car can drive beside its spline lane. The offset moves smoothly towards a
/// target with a limited sideways speed and acceleration (as in BotDriver: maxLat ≈ min(3.5, 0.5 + 0.06·v) m/s),
/// slower at high speed (LaneChangeSeconds bands). Uses:
/// - lane changes: the old lane becomes an offset that slides to 0 (the car keeps its visual position)
/// - blue flag: move part of the way aside, also without extra lanes
/// - side by side: the car behind moves away from a car that is too close beside it
/// Targets are kept inside the track edges (rubberband_track.txt from the wrapper; without it max ±1 m).
/// The offset is visual: AssettoServer keeps driving the spline, players collide with what they see.
/// Offsets are in meters along <see cref="Right"/> (which is the real left; see RealRight).
/// </summary>
public partial class Rubberband
{
    private sealed class LateralState
    {
        public byte SpawnCounter;
        public float Offset;   // current, along Right()
        public float Speed;    // m/s along Right()
        public long Last;
    }

    // server thread only
    private readonly Dictionary<AiState, LateralState> _lateral = new();
    private readonly List<AiState> _lateralKeys = new();
    // written on the timer thread: AI cars with a non-zero target
    private readonly ConcurrentDictionary<AiState, byte> _lateralWanted = new();

    private const float NoRoomDataLimit = 1f;

    // ---------- track edges ----------

    private Vector3[]? _roomPos;
    private Vector3[]? _roomRight;   // real right per base point
    private float[]? _roomLeft, _roomRightDist;
    /// <summary>Cross slope per base point: height change per meter to the real right (from the road normal).</summary>
    private float[]? _roomSlope;
    private readonly Dictionary<long, List<int>> _roomGrid = new();
    private const float RoomCell = 20f;

    private static long CellKey(float x, float z) => ((long)MathF.Floor(x / RoomCell) << 32) ^ (uint)(int)MathF.Floor(z / RoomCell);

    /// <summary>rubberband_track.txt: "x;y;z;left;right" per point of the base line, room to the real left/right edge.</summary>
    private void LoadTrackRoom()
    {
        string path = Path.Combine(Environment.CurrentDirectory, "rubberband_track.txt");
        if (!File.Exists(path)) return;
        try
        {
            var pos = new List<Vector3>();
            var left = new List<float>();
            var right = new List<float>();
            var slope = new List<float>();
            foreach (var raw in File.ReadLines(path))
            {
                if (raw.Length == 0 || raw[0] == '#') continue;
                var f = raw.Split(';');
                if (f.Length < 5) continue;
                var v = new float[5];
                bool ok = true;
                for (int i = 0; i < 5; i++) ok &= float.TryParse(f[i], NumberStyles.Float, CultureInfo.InvariantCulture, out v[i]);
                if (!ok) continue;
                pos.Add(new Vector3(v[0], v[1], v[2]));
                left.Add(v[3]);
                right.Add(v[4]);
                // optional 6th column (newer wrapper): cross slope; older files: flat
                slope.Add(f.Length >= 6 && float.TryParse(f[5], NumberStyles.Float, CultureInfo.InvariantCulture, out float s)
                    ? Math.Clamp(s, -0.6f, 0.6f) : 0f);
            }
            if (pos.Count < 10) return;
            int n = pos.Count;
            var dirRight = new Vector3[n];
            for (int i = 0; i < n; i++)
            {
                var d = pos[Math.Min(i + 1, n - 1)] - pos[Math.Max(i - 1, 0)];
                d.Y = 0;
                if (d.LengthSquared() < 1e-6f) d = Vector3.UnitZ;
                dirRight[i] = RealRight(Vector3.Normalize(d));
                long key = CellKey(pos[i].X, pos[i].Z);
                if (!_roomGrid.TryGetValue(key, out var list)) _roomGrid[key] = list = new List<int>();
                list.Add(i);
            }
            _roomPos = pos.ToArray();
            _roomRight = dirRight;
            _roomLeft = left.ToArray();
            _roomRightDist = right.ToArray();
            _roomSlope = slope.ToArray();
            int sloped = slope.Count(s => MathF.Abs(s) > 0.001f);
            Log.Information("RubberbandPlugin track edges: {Points} points, median width {Width:F1} m, cross slope {Slope}",
                n, left.Zip(right, (a, b) => a + b).OrderBy(x => x).ElementAt(n / 2),
                sloped > 0 ? $"median {slope.Select(MathF.Abs).OrderBy(x => x).ElementAt(n / 2) * 100:F1} %, max {slope.Max(MathF.Abs) * 100:F0} %" : "none (flat)");
        }
        catch (Exception ex)
        {
            Log.Warning(ex, "RubberbandPlugin: could not read track edges");
        }
    }

    /// <summary>Room from <paramref name="pos"/> to the real left and right track edge.</summary>
    private bool RoomAt(Vector3 pos, out float left, out float right) => RoomAt(pos, out left, out right, out _);

    private bool RoomAt(Vector3 pos, out float left, out float right, out float slope)
    {
        left = right = slope = 0;
        if (_roomPos == null) return false;
        int best = -1;
        float bestSq = 30f * 30f;
        int cx = (int)MathF.Floor(pos.X / RoomCell), cz = (int)MathF.Floor(pos.Z / RoomCell);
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
        float lat = Vector3.Dot(pos - _roomPos[best], _roomRight![best]);
        right = _roomRightDist![best] - lat;
        left = _roomLeft![best] + lat;
        slope = _roomSlope![best];
        return true;
    }

    /// <summary>Clamps an offset (along Right()) so the car stays LateralEdgeMarginMeters inside the edges.</summary>
    private float ClampToRoom(Vector3 lanePos, float offset)
    {
        float real = -offset; // positive = real right
        if (RoomAt(lanePos, out float left, out float right))
        {
            float margin = Math.Clamp(_cfg.LateralEdgeMarginMeters, 0.8f, 3f);
            real = Math.Clamp(real, -MathF.Max(0, left - margin), MathF.Max(0, right - margin));
        }
        else
        {
            real = Math.Clamp(real, -NoRoomDataLimit, NoRoomDataLimit);
        }
        return -real;
    }

    // ---------- targets (timer thread) ----------

    /// <summary>
    /// Blue flag without (or on top of) a lane change: YieldOffsetMeters to the chosen side. Never towards the
    /// side the player is already coming on: then away from the player.
    /// </summary>
    private float YieldLateral(AiState ai, AiSpline spline, int pointId, Vector3 forward, EntryCar player)
    {
        var realRight = RealRight(forward);
        float playerSide = Vector3.Dot(player.Status.Position - ai.Status.Position, realRight);
        float side = _cfg.YieldSide switch
        {
            YieldSide.Left => -1,
            YieldSide.Right => 1,
            YieldSide.Optimal => NextCornerSide(spline, pointId, forward),
            _ => 0,
        };
        if (side == 0 || (MathF.Abs(playerSide) > 0.7f && MathF.Sign(playerSide) == MathF.Sign(side)))
            side = playerSide >= 0 ? -1 : 1;
        return -side * Math.Clamp(_cfg.YieldOffsetMeters, 0f, 4f); // along Right()
    }

    private void SetLateralTarget(AiState ai, Track track, float target)
    {
        track.LateralTarget = target;
        if (MathF.Abs(target) > 0.01f) _lateralWanted[ai] = 0;
    }

    // ---------- movement (server thread) ----------

    private void StartLateralFrom(AiState ai, float offset, long now)
    {
        if (!_lateral.TryGetValue(ai, out var s))
            _lateral[ai] = s = new LateralState { SpawnCounter = ai.SpawnCounter, Last = now };
        s.Offset = offset;
        // keep the sideways speed of a running movement, the car is where it was
    }

    private float CurrentLateralOffset(AiState ai) => _lateral.TryGetValue(ai, out var s) ? s.Offset : 0f;

    private bool LateralBusy(AiState ai)
    {
        if (!_lateral.TryGetValue(ai, out var s)) return false;
        float target = _tracks.TryGetValue(ai, out var t) ? t.LateralTarget : 0;
        return MathF.Abs(s.Offset - target) > 0.3f;
    }

    private void ApplyLateral(long now)
    {
        foreach (var ai in _lateralWanted.Keys)
        {
            if (!_lateral.ContainsKey(ai))
                _lateral[ai] = new LateralState { SpawnCounter = ai.SpawnCounter, Last = now };
            _lateralWanted.TryRemove(ai, out _);
        }
        if (_lateral.Count == 0) return;
        _lateralKeys.Clear();
        _lateralKeys.AddRange(_lateral.Keys);
        float lane = MathF.Max(2f, _cfg.LaneSpacingMeters);
        foreach (var ai in _lateralKeys)
        {
            var s = _lateral[ai];
            _tracks.TryGetValue(ai, out var track);
            if (!ai.Initialized || ai.SpawnCounter != s.SpawnCounter)
            {
                if (track != null) track.LateralNow = 0;
                _lateral.Remove(ai);
                continue;
            }
            float target = track != null ? track.LateralTarget : 0;
            float dt = Math.Clamp((now - s.Last) / 1000f, 0f, 0.2f);
            s.Last = now;

            float v = ai.CurrentSpeed;
            float maxLat = MathF.Min(lane / (LaneChangeDurationMs(v) / 1000f) * 1.6f, MathF.Min(3.5f, 0.5f + 0.06f * v));
            maxLat = MathF.Max(0.3f, maxLat);
            float latAcc = Math.Clamp(maxLat * 1.2f, 0.5f, 5f);
            float err = target - s.Offset;
            float wanted = MathF.Sign(err) * MathF.Min(maxLat, MathF.Sqrt(2 * latAcc * MathF.Abs(err)));
            s.Speed += Math.Clamp(wanted - s.Speed, -latAcc * dt, latAcc * dt);
            s.Offset += s.Speed * dt;
            if (MathF.Abs(target - s.Offset) < 0.02f && MathF.Abs(s.Speed) < 0.05f)
            {
                s.Offset = target;
                s.Speed = 0;
                if (target == 0)
                {
                    if (track != null) track.LateralNow = 0;
                    _lateral.Remove(ai);
                    continue;
                }
            }
            if (track != null) track.LateralNow = s.Offset; // read by the AI extend obstacle patch

            var status = ai.Status;
            var vel = status.Velocity;
            var right = HorizontalRight(vel);
            if (right == Vector3.Zero) continue;
            var lanePos = status.Position;
            status.Position += right * s.Offset;
            // Follow the road surface sideways: banked or cambered track is not flat (Karussell, crowned straights).
            // Right() is the real left, so the move to the real right is -Offset.
            if (RoomAt(lanePos, out _, out _, out float slope) && slope != 0)
                status.Position += new Vector3(0, slope * -s.Offset, 0);
            var newVel = vel + right * s.Speed;
            status.Velocity = newVel;
            var rot = status.Rotation;
            rot.X = MathF.Atan2(newVel.Z, newVel.X) - MathF.PI / 2;  // same yaw convention as AiState.Update
            status.Rotation = rot;

            // Turn signal while moving sideways. Right() is the real left, so a positive speed is a move to the left.
            if (_cfg.Indicators && MathF.Abs(s.Speed) > 0.15f)
            {
                var flags = status.StatusFlag & ~(CarStatusFlags.IndicateLeft | CarStatusFlags.IndicateRight);
                status.StatusFlag = flags | (s.Speed > 0 ? CarStatusFlags.IndicateLeft : CarStatusFlags.IndicateRight);
            }
        }
    }
}
