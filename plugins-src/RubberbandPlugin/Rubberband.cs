using System.Collections.Concurrent;
using System.IO;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using AssettoServer.Server;
using AssettoServer.Server.Ai;
using AssettoServer.Server.Ai.Splines;
using AssettoServer.Server.Plugin;
using AssettoServer.Shared.Network.Packets.Outgoing;
using AssettoServer.Shared.Services;
using Microsoft.Extensions.Hosting;
using Serilog;

namespace RubberbandPlugin;

/// <summary>
/// Adjusts AI cars to the players around them, with a difficulty level and realistic car differences.
///
/// Speed: AssettoServer's AiState.DetectObstacles() uses InitialMaxSpeed as the base target speed every tick,
/// so changing InitialMaxSpeed changes how fast the AI drives. Corner limits, obstacle braking and player
/// avoidance still run on top of it. InitialMaxSpeed has a private setter, so we use reflection.
///
/// Physics: EntryCar.AiAcceleration / AiDeceleration / AiCorneringSpeedFactor are public and apply to all AI
/// cars of that entry slot. They are scaled by the AI car's power-to-weight and grip and by the difficulty.
///
/// Per driver: a personality (skill, aggression, caution) rolled at every spawn, brake/traction mistakes,
/// yielding to faster players (blue flag) and a preferred lane. Everything is a speed effect or a lane change:
/// AssettoServer AI follows a spline without physics.
/// </summary>
public partial class Rubberband : CriticalBackgroundService, IAssettoServerAutostart
{
    private enum LaneChangeKind { Overtake, Yield, Return, Defend }

    private sealed class Track
    {
        public float BaseSpeed;
        public float Applied;   // rubberband speed (ramped), without the corner braking curve
        public float Written;   // value last written to InitialMaxSpeed (Applied, capped by corner braking)
        public byte SpawnCounter;
        public Personality P = Personality.Neutral;
        public int PreferredLane = -1;  // index from the left, -1 = not chosen yet
        public long LastLaneChange;
        // brake mistake
        public long MistakeUntil;
        public float MistakeSpeed;
        public int LastCornerEntry = -1;
        // traction mistake
        public bool InCorner;
        public long TractionStart, TractionUntil;
        public float TractionStartSpeed, TractionAccel;
        // yielding
        public long YieldUntil;
        // racecraft (Racecraft.cs)
        public bool Yellow;
        public float Pressure;          // EMA of how much faster the AI could go than the car ahead (m/s)
        public long PressureAt;
        public long OvertakeCooldownUntil;
        public long AttackUntil;        // late braking window after starting an overtake
        public int DefendCorner = -1;   // corner entry already defended (one move per corner)
        // free lateral position (Lateral.cs), meters along Right(); written on the timer thread
        public float LateralTarget;
        public float YieldOffset;
        // defending without a lane on the inside: sideways move (along Right()) until DefendUntil
        public float DefendOffset;
        public long DefendUntil;
        // AI extend (AiExtend.cs): current lateral offset (server thread), passing with a sideways move (timer thread)
        public float LateralNow;
        public AiState? LastIgnored;
        public float AttackOffset;
        public AiState? AttackTarget;
        public byte AttackTargetSpawn;
        public long AttackGiveUpAt, AttackSideUntil;
        public bool Bypassing;          // last tick: AssettoServer's obstacle check skipped (clear beside)
        public bool OverlapChecked;
        // AI extend layers (AiExtendLayers.cs); multipliers stay 1 with AiExtend off
        public DriveState State;
        public DriverType Type;
        public float BrakeMul = 1f, MistakeMul = 1f, CornerMul = 1f;
        public long SpawnAt;
        public float SpawnMatchSpeed = -1;
        public float AheadGap = float.MaxValue;
        public bool BrakeZone;
        public float SkillFactor;
        public float WideOffset;
        public long WideUntil;
        public bool SlowExitPending;
        public long LastDefend;
        // AI extend race director (Director.cs) and overtake spots (OvertakeSpots.cs), timer thread
        public float OrderS = float.NaN;
        public int Group = -1, GroupSize;
        public bool GroupHead, GroupHasPlayer, UnderAttack;
        public float GapAheadSec = float.PositiveInfinity, GapBehindSec = float.PositiveInfinity;
        public EntryCar? CalmFor;
        public object? ClaimTarget;
        public byte ClaimTargetSpawn;
        public long ClaimUntil, ClaimAt;
        public float ClaimSide;
        public int ClaimBin = -1;
        public int SpotZone = -1;
        public bool SpotAllowed = true;
        // chase after being overtaken by a player (Racecraft.cs)
        public EntryCar? NearPlayer;
        public float NearSigned;
        public EntryCar? ChasePlayer;
        public long ChaseUntil;
        // telemetry: nearest player last tick (distance, + = AI ahead of him)
        public float LastPlayerDist;
        public float LastPlayerSigned;
    }

    private sealed class SlotPhysics
    {
        public float OrigAccel, OrigDecel, OrigCorner;
        public float AppliedAccel, AppliedDecel, AppliedCorner;
        /// <summary>AppliedCorner x Boost, the value actually written (learned corner boost, see Racecraft.cs).</summary>
        public float WrittenCorner;
        public float Boost = 1f;
    }

    private readonly RubberbandConfiguration _cfg;
    private readonly DifficultyProfile _profile;
    private readonly EntryCarManager _entryCarManager;
    private readonly ACServerConfiguration _serverConfiguration;
    private readonly Lazy<ACServer> _server;
    private readonly SessionManager _sessionManager;
    private readonly ConditionalWeakTable<AiState, Track> _tracks = new();
    private readonly Dictionary<EntryCar, SlotPhysics> _physics = new();
    private readonly Dictionary<string, CarStats> _cars = new(StringComparer.OrdinalIgnoreCase);
    private readonly CarStats _averageCar;
    private readonly List<AiState> _initialized = new();
    private readonly List<AiState> _uninitialized = new();
    private readonly List<AiState> _allAi = new();
    private readonly List<EntryCar> _players = new();
    private readonly List<int> _neighbours = new();
    private readonly Action<AiState, float>? _setInitialMaxSpeed;
    private readonly LaneChanger _laneChanger = new();
    private readonly ConcurrentQueue<(AiState Ai, byte SpawnCounter, int TargetPoint, LaneChangeKind Kind)> _laneChanges = new();
    private readonly Random _random = new();
    /// <summary>With extra lanes a car one lane over can pass safely, so the zone is kept narrower than the lane spacing.</summary>
    private readonly float _maxAwarenessWidth;
    private bool _splineChecked;

    // Learned player speed per spline point, all cars and per player car model. Timer thread only.
    private AiSpline? _learnSpline;
    private LearnedTable? _learned;
    private readonly Dictionary<string, LearnedTable> _learnedByModel = new(StringComparer.OrdinalIgnoreCase);
    private bool _learnDirty;
    private long _lastLearnSave;
    private readonly Dictionary<EntryCar, (int Point, float Speed)> _lastPlayerPoint = new();
    private int _statLearnedPoints;

    // stats for the periodic log line
    private int _statAdjusted, _statSamples, _statBoosted, _statSlowed;
    private int _statAwareness, _statSlipstream, _statBrakeMistakes, _statTractionMistakes, _statYielding, _statYieldStarts;
    private int _statCornerBrake, _statSeparation, _statCornerBoost, _statYellow;
    private int _statPersonalities, _statPersonalitySamples;
    private double _statSumSkill, _statSumAggression, _statSumCaution;
    private readonly int[] _statLaneChanges = new int[4];
    private int _statSideDefend;
    private int _statLaneChangeFailed, _statLaneChangePostponed;
    private float _statMinFactor = float.MaxValue, _statMaxFactor = float.MinValue;
    private double _statSumDelta, _statSumPace;

    public Rubberband(RubberbandConfiguration cfg,
        EntryCarManager entryCarManager,
        ACServerConfiguration serverConfiguration,
        Lazy<ACServer> server,
        SessionManager sessionManager,
        CSPServerScriptProvider scriptProvider,
        IHostApplicationLifetime applicationLifetime) : base(applicationLifetime)
    {
        _sessionManager = sessionManager;
        _cfg = cfg;
        _profile = DifficultyProfile.From(cfg);
        _entryCarManager = entryCarManager;
        _serverConfiguration = serverConfiguration;
        _server = server;
        _maxAwarenessWidth = cfg.ExtraLanes > 0 ? cfg.LaneSpacingMeters * 0.85f : 10f;

        foreach (var car in cfg.Cars.Where(c => !string.IsNullOrWhiteSpace(c.Model)))
        {
            _cars[car.Model.Trim()] = CarStats.FromConfig(car);
            _carCharacter[car.Model.Trim()] = car;
        }

        var known = _cars.Values.Where(c => c.Known).ToList();
        _averageCar = known.Count > 0
            ? new CarStats(known.Average(c => c.PowerToWeight), known.Average(c => c.Grip), 0, false)
            : new CarStats(0.2f, 1f, 0, false);

        var setter = typeof(AiState)
            .GetProperty(nameof(AiState.InitialMaxSpeed), BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)
            ?.GetSetMethod(true);
        if (setter != null)
            _setInitialMaxSpeed = setter.CreateDelegate<Action<AiState, float>>();

        // AI extend debug overlay: client scripts must be registered before the server starts
        RegisterOverlay(scriptProvider);
        ApplyAiNames(log: false);
    }

    /// <summary>
    /// Own AI names instead of "&lt;NamePrefix&gt; &lt;SessionId&gt;", in entry list order. Set in the constructor
    /// and again at start, in case the server fills in its own names in between; both before clients connect.
    /// </summary>
    private void ApplyAiNames(bool log)
    {
        var names = _cfg.AiNames.Select(n => n.Trim()).Where(n => n.Length > 0).ToList();
        if (names.Count == 0) return;
        // AiName has a non-public setter in 0.0.54.
        var setName = typeof(EntryCar).GetProperty(nameof(EntryCar.AiName), BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)?.GetSetMethod(true);
        if (setName == null)
        {
            if (log) Log.Warning("RubberbandPlugin AI names: cannot set EntryCar.AiName in this AssettoServer version");
            return;
        }
        int i = 0;
        foreach (var car in _entryCarManager.EntryCars.Where(c => c.AiMode != AiMode.None))
            setName.Invoke(car, new object[] { names[i++ % names.Count] });
        if (log) Log.Information("RubberbandPlugin AI names: {Count} names for {Cars} AI cars", names.Count, i);
    }

    /// <summary>Per-model character offsets (from the wrapper's global AI character), case-insensitive.</summary>
    private readonly Dictionary<string, CarPerformance> _carCharacter = new(StringComparer.OrdinalIgnoreCase);

    private CarStats StatsFor(string model) => _cars.TryGetValue(model, out var s) && s.Known ? s : _averageCar;

    private bool LanesUsable => _laneChanger.Supported;

    protected override async Task ExecuteAsync(CancellationToken stoppingToken)
    {
        ApplyAiNames(log: true);
        if (_setInitialMaxSpeed == null)
        {
            Log.Error("RubberbandPlugin: AiState.InitialMaxSpeed setter not found, this AssettoServer version is not supported");
            return;
        }

        if (!_serverConfiguration.Extra.EnableAi)
        {
            Log.Warning("RubberbandPlugin: EnableAi is false, plugin does nothing");
            return;
        }

        Log.Information("RubberbandPlugin version {Version}", PluginVersion.Value);
        Log.Information(
            "RubberbandPlugin started: Difficulty={Difficulty} (skill {Skill:P0}, boost +{Boost}%, slowdown -{Slow}%, blend {Blend}) Mode={Mode} CarWeight={CarWeight} Physics={Physics}",
            _profile.Name, _profile.Skill, _profile.BoostPercent, _profile.SlowdownPercent, _profile.PlayerSpeedBlend,
            _cfg.Mode, _cfg.CarPerformanceWeight, _cfg.AdjustCarPhysics);
        Log.Information(
            "RubberbandPlugin extras: PlayerAwareness={Aware} ({Width} m, {Look} s) SmartOvertaking={Overtake} Slipstream={Slip} Mistakes={Mistakes} (brake={Brake} traction={Traction}, {Rate:F3}/corner) ExtraLanes={Lanes} SpawnDistance={Spawn} m",
            _cfg.PlayerAwareness, _cfg.AwarenessWidthMeters, _cfg.AwarenessLookaheadSeconds, _cfg.SmartOvertaking, _cfg.Slipstream,
            _cfg.Mistakes, _cfg.BrakeMistakes, _cfg.TractionMistakes, CornerMistakeChance(Personality.Neutral), _cfg.ExtraLanes, _cfg.SpawnDistanceMeters);
        Log.Information(
            "RubberbandPlugin drivers: PersonalitySpread={Spread} Aggression={Aggr:F2}x{Mult} Caution={Caution:F2} Yielding={Yield} ({YieldDist} m, +{YieldDiff} km/h, -{YieldPct}%, close {Close} m x{CloseF} min {CloseMin} km/h, clear {Clear} m, laneChange={YieldLane} side={Side}) PreferredLanes={Pref} (return after {Ret} s) LaneChange={Lc0}/{Lc1}/{Lc2}/{Lc3} s Indicators={Ind}",
            _cfg.PersonalitySpread, _profile.Aggression, _cfg.AggressionMultiplier, _profile.Caution, _cfg.Yielding, _cfg.YieldDistanceMeters,
            _cfg.YieldSpeedDifferenceKph, _cfg.YieldSlowdownPercent, _cfg.YieldCloseMeters, _cfg.YieldCloseSpeedFactor, _cfg.YieldMinSpeedKph,
            _cfg.YieldClearAheadMeters, _cfg.YieldLaneChange, _cfg.YieldSide, _cfg.PreferredLanes, _cfg.ReturnToLaneSeconds,
            _cfg.LaneChangeSeconds, _cfg.LaneChangeSeconds100, _cfg.LaneChangeSeconds200, _cfg.LaneChangeSeconds300, _cfg.Indicators);
        Log.Information(
            "RubberbandPlugin pressure: Intensity={Intensity}% Chase={Chase} ({ChaseSec} s, +{ChaseBoost}% boost, +{ChaseCorner}% corners, gives up at {ChaseGap} m)",
            _cfg.IntensityPercent, _cfg.ChasePlayers, _cfg.ChaseSeconds, _cfg.ChaseBoostPercent, _cfg.ChaseCornerPercent, _cfg.ChaseGapMeters);
        if ((_cfg.SmartOvertaking || _cfg.PreferredLanes || (_cfg.Yielding && _cfg.YieldLaneChange)) && !_laneChanger.Supported)
            Log.Warning("RubberbandPlugin: lane changes disabled, AiState member {Member} not found in this AssettoServer version", _laneChanger.MissingMember);

        var models = _entryCarManager.EntryCars.Select(c => c.Model).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
        foreach (var m in models)
        {
            var s = StatsFor(m);
            var ch = _carCharacter.GetValueOrDefault(m);
            Log.Information("RubberbandPlugin car {Model}: {Pw:F3} hp/kg, grip {Grip:F2}, top {Top:F0} km/h{Unknown}, character {Category} aggression {Aggr:+0.00;-0.00} caution {Caution:+0.00;-0.00} pace {Skill:+0.0;-0.0}%",
                m, s.PowerToWeight, s.Grip, s.TopSpeedMs * 3.6f, _cars.ContainsKey(m) && _cars[m].Known ? "" : " (no data, using average)",
                string.IsNullOrEmpty(ch?.Category) ? "-" : ch!.Category, ch?.AggressionOffset ?? 0, ch?.CautionOffset ?? 0, ch?.SkillOffsetPercent ?? 0);
        }

        StartAiExtend();
        _server.Value.Update += OnServerUpdate;

        long lastTicks = Environment.TickCount64;
        long lastLog = lastTicks;
        using var timer = new PeriodicTimer(TimeSpan.FromMilliseconds(_cfg.UpdateIntervalMs));
        try
        {
            while (await timer.WaitForNextTickAsync(stoppingToken))
            {
                long now = Environment.TickCount64;
                float dt = Math.Clamp((now - lastTicks) / 1000.0f, 0.001f, 1.0f);
                lastTicks = now;

                try
                {
                    if (_cfg.Enabled)
                        Tick(dt, now);
                }
                catch (Exception ex)
                {
                    Log.Error(ex, "RubberbandPlugin: error during update");
                }

                if (_cfg.LogIntervalSeconds > 0 && now - lastLog >= _cfg.LogIntervalSeconds * 1000L)
                {
                    lastLog = now;
                    WriteStats();
                }
            }
        }
        catch (OperationCanceledException) { }
        finally
        {
            _server.Value.Update -= OnServerUpdate;
            RestoreAll();
            if (_cfg.PersistLearning && _learnDirty)
                SaveLearned(Environment.TickCount64);
            if (_cfg.PersistLearning && _spotDirty)
                SaveSpots(Environment.TickCount64);
        }
    }

    /// <summary>Runs on the server main loop, the same thread as AiState.Update(): safe place for lane changes.</summary>
    private void OnServerUpdate(object? sender, EventArgs args)
    {
        long now = Environment.TickCount64;
        // AiUpdater subscribed earlier and has already moved the AI this tick; position packets are built after
        // the Update event, so offsets applied here go out in this tick.
        ApplyLateral(now);

        while (_laneChanges.TryDequeue(out var change))
        {
            try
            {
                if (change.Ai.Initialized && LateralBusy(change.Ai))
                {
                    // still sliding sideways: not a failure, the planner tries again after its pause
                    Interlocked.Increment(ref _statLaneChangePostponed);
                    continue;
                }
                if (change.Ai.Initialized && change.Ai.SpawnCounter == change.SpawnCounter && TryChangeLane(change.Ai, change.TargetPoint, now))
                    Interlocked.Increment(ref _statLaneChanges[(int)change.Kind]);
                else
                    Interlocked.Increment(ref _statLaneChangeFailed);
            }
            catch (Exception ex)
            {
                Interlocked.Increment(ref _statLaneChangeFailed);
                Log.Debug(ex, "RubberbandPlugin: lane change failed");
            }
        }
    }

    // ---------- smooth lane changes ----------

    private static Vector3 HorizontalRight(Vector3 velocity)
    {
        var r = new Vector3(velocity.Z, 0, -velocity.X);
        float len = r.Length();
        return len > 1e-4f ? r / len : Vector3.Zero;
    }

    /// <summary>
    /// Moves the AI one lane over. Refused when the target is not exactly one lane away (lanes squeezed by track
    /// limits can make the "neighbour" two lanes over) or a change is still running. With SmoothLaneChanges the
    /// car keeps its visual position and slides over in LaneChangeSeconds.
    /// </summary>
    private bool TryChangeLane(AiState ai, int targetPoint, long now)
    {
        var spline = _laneChanger.SplineOf(ai);
        if (spline == null || targetPoint < 0 || targetPoint >= spline.Points.Length) return false;

        var before = ai.Status.Position;
        var right = HorizontalRight(ai.Status.Velocity);
        var pts = spline.Points;
        int next = pts[targetPoint].NextId;
        float lateral = 0;
        if (right != Vector3.Zero && next >= 0)
        {
            // where the AI will be on the target lane (same progress along the segment)
            float len = MathF.Max(0.01f, Vector3.Distance(pts[targetPoint].Position, pts[next].Position));
            float t = Math.Clamp(ai.CurrentSplinePointId >= 0 && ai.CurrentSplinePointId < pts.Length
                ? Vector3.Distance(pts[ai.CurrentSplinePointId].Position, before) / len : 0, 0, 1);
            var onTarget = Vector3.Lerp(pts[targetPoint].Position, pts[next].Position, t);
            lateral = Vector3.Dot(before - onTarget, right);
            float lane = MathF.Max(2f, _cfg.LaneSpacingMeters);
            // compare the lanes themselves, without the current free lateral offset (blue flag, side by side)
            float laneDelta = lateral - CurrentLateralOffset(ai);
            if (MathF.Abs(laneDelta) > lane * 1.5f) return false; // more than one lane
        }

        if (!_laneChanger.TryMove(ai, targetPoint)) return false;

        // Keep the visual position: the old lane becomes a lateral offset that slides to the target (Lateral.cs).
        if (_cfg.SmoothLaneChanges && MathF.Abs(lateral) > 0.3f)
            StartLateralFrom(ai, lateral, now);
        return true;
    }

    /// <summary>
    /// Duration of one lane change by speed band, slower sideways at high speed
    /// (bands as in AssettoCorsaRealisticTrackday: up to 100, 100-200, 200-300, above 300 km/h).
    /// </summary>
    private float LaneChangeDurationMs(float speedMs)
    {
        float kph = speedMs * 3.6f;
        float s = kph <= 100 ? _cfg.LaneChangeSeconds
            : kph <= 200 ? _cfg.LaneChangeSeconds100
            : kph <= 300 ? _cfg.LaneChangeSeconds200
            : _cfg.LaneChangeSeconds300;
        return Math.Clamp(s, 0.5f, 60f) * 1000f;
    }

    // ---------- learning from players ----------

    /// <summary>
    /// Remembers the highest speed players reach at each spline point while on track (close to one of the AI
    /// lines), on all lanes at that spot. Skipped points between two samples are filled by interpolation.
    /// </summary>
    private void LearnFromPlayers(long now)
    {
        if (_allAi.Count == 0) return;
        if (_learnSpline == null)
        {
            _learnSpline = _laneChanger.SplineOf(_allAi[0]);
            if (_learnSpline == null) return;
            _learned = new LearnedTable(_learnSpline.Points.Length);
            if (_cfg.PersistLearning) LoadLearned(_learnSpline);
            _lastLearnSave = now;
        }
        var spline = _learnSpline;
        var pts = spline.Points;
        float maxDistSq = _cfg.LearnMaxDistanceMeters * _cfg.LearnMaxDistanceMeters;

        foreach (var player in _players)
        {
            var (id, distSq) = spline.WorldToSpline(player.Status.Position);
            float speed = player.Status.Velocity.Length();
            if (id < 0 || distSq > maxDistSq || speed < 3f || speed > MaxLearnSpeed)
            {
                _lastPlayerPoint.Remove(player);
                continue;
            }
            var own = ModelTable(player.Model, pts.Length);

            // fill the points skipped since the last sample (same lane, max 15 points)
            if (_lastPlayerPoint.TryGetValue(player, out var last) && last.Point != id)
            {
                int walk = last.Point, steps = 0;
                while (steps < 15 && walk >= 0 && walk != id) { walk = pts[walk].NextId; steps++; }
                if (walk == id)
                {
                    int p = pts[last.Point].NextId;
                    for (int i = 1; i < steps && p >= 0; i++, p = pts[p].NextId)
                        Learn(pts, p, last.Speed + (speed - last.Speed) * i / steps, own);
                }
            }
            Learn(pts, id, speed, own);
            _lastPlayerPoint[player] = (id, speed);
        }
        foreach (var gone in _lastPlayerPoint.Keys.Where(k => !_players.Contains(k)).ToList())
            _lastPlayerPoint.Remove(gone);

        if (_cfg.PersistLearning && _learnDirty && now - _lastLearnSave > LearnSaveIntervalMs)
            SaveLearned(now);
    }

    private const float MaxLearnSpeed = 120f; // m/s, anything faster is a teleport or glitch
    private const long LearnSaveIntervalMs = 60_000;

    /// <summary>Learned speed per spline point (m/s, 0 = no data) and how many points have data.</summary>
    private sealed class LearnedTable
    {
        public readonly float[] Speed;
        public int Filled;
        public LearnedTable(int n) => Speed = new float[n];

        public bool Set(int i, float speed)
        {
            if (speed <= Speed[i]) return false;
            if (Speed[i] == 0) Filled++;
            Speed[i] = speed;
            return true;
        }
    }

    private LearnedTable ModelTable(string model, int n)
    {
        if (!_learnedByModel.TryGetValue(model, out var t))
            _learnedByModel[model] = t = new LearnedTable(n);
        return t;
    }

    private void Learn(ReadOnlySpan<SplinePoint> pts, int id, float speed, LearnedTable own)
    {
        // same spot on every lane
        Set(id);
        for (int l = pts[id].LeftId, n = 0; l >= 0 && n < 8; l = pts[l].LeftId, n++) Set(l);
        for (int r = pts[id].RightId, n = 0; r >= 0 && n < 8; r = pts[r].RightId, n++) Set(r);

        void Set(int i)
        {
            int before = _learned!.Filled;
            bool changed = _learned.Set(i, speed);
            changed |= own.Set(i, speed);
            if (_learned.Filled > before) _statLearnedPoints++;
            if (changed) _learnDirty = true;
        }
    }

    /// <summary>
    /// The table the AI uses: learned with its own car model when that covers at least half of the track
    /// (best match for its performance), otherwise everything players drove here.
    /// </summary>
    private float[]? LearnedFor(AiState ai)
    {
        if (_learned == null) return null;
        if (_learnedByModel.TryGetValue(ai.EntryCar.Model, out var own) && own.Filled * 2 >= own.Speed.Length)
            return own.Speed;
        return _learned.Speed;
    }

    // ---------- persistent learning: rubberband_learned/<track>[-layout]/<model>.rbl ----------

    private const int LearnFileMagic = 0x314C4252; // "RBL1"
    private const string AllModelsFile = "_all";

    private string LearnDirectory()
    {
        var server = _serverConfiguration.Server;
        string track = (server.Track ?? "track").Replace('\\', '/');
        track = track[(track.LastIndexOf('/') + 1)..];
        string name = string.IsNullOrWhiteSpace(server.TrackConfig) ? track : $"{track}-{server.TrackConfig}";
        foreach (var c in Path.GetInvalidFileNameChars()) name = name.Replace(c, '_');
        return Path.Combine(Environment.CurrentDirectory, "rubberband_learned", name);
    }

    private static void WriteLearned(string path, AiSpline spline, LearnedTable table)
    {
        var pts = spline.Points;
        string tmp = path + ".tmp";
        using (var w = new BinaryWriter(File.Create(tmp)))
        {
            w.Write(LearnFileMagic);
            w.Write(table.Filled);
            for (int i = 0; i < table.Speed.Length && i < pts.Length; i++)
            {
                if (table.Speed[i] <= 0) continue;
                var p = pts[i].Position;
                w.Write(p.X); w.Write(p.Y); w.Write(p.Z);
                w.Write(table.Speed[i]);
            }
        }
        File.Move(tmp, path, true);
    }

    private static string SafeFileName(string model)
    {
        foreach (var c in Path.GetInvalidFileNameChars()) model = model.Replace(c, '_');
        return model;
    }

    /// <summary>
    /// Stored as world positions with a speed, so the profile survives regenerated lanes: on load every
    /// position is mapped to the nearest point of the current spline (and from there to all lanes).
    /// </summary>
    private void LoadLearned(AiSpline spline)
    {
        try
        {
            string dir = LearnDirectory();
            if (!Directory.Exists(dir)) return;
            var pts = spline.Points;
            var parts = new List<string>();
            foreach (var file in Directory.GetFiles(dir, "*.rbl"))
            {
                string model = Path.GetFileNameWithoutExtension(file);
                bool all = model == AllModelsFile;
                int loaded = 0;
                using var reader = new BinaryReader(File.OpenRead(file));
                if (reader.ReadInt32() != LearnFileMagic) continue;
                int count = reader.ReadInt32();
                var own = all ? null : ModelTable(model, pts.Length);
                for (int i = 0; i < count; i++)
                {
                    var pos = new Vector3(reader.ReadSingle(), reader.ReadSingle(), reader.ReadSingle());
                    float speed = reader.ReadSingle();
                    if (speed <= 0 || speed > MaxLearnSpeed) continue;
                    var (id, distSq) = spline.WorldToSpline(pos);
                    if (id < 0 || distSq > 25f) continue; // track changed here
                    if (own != null) { own.Set(id, speed); _learned!.Set(id, speed); }
                    else _learned!.Set(id, speed);
                    loaded++;
                }
                parts.Add($"{model} ({loaded})");
            }
            _learnDirty = false;
            if (parts.Count > 0)
                Log.Information("RubberbandPlugin learned profile loaded from {Dir}: {Parts}, track coverage {Filled}/{Total} points",
                    dir, string.Join(", ", parts), _learned!.Filled, pts.Length);
        }
        catch (Exception ex)
        {
            Log.Warning(ex, "RubberbandPlugin: could not load learned profile");
        }
    }

    private void SaveLearned(long now)
    {
        _lastLearnSave = now;
        if (_learnSpline == null || _learned == null) return;
        try
        {
            string dir = LearnDirectory();
            Directory.CreateDirectory(dir);
            WriteLearned(Path.Combine(dir, AllModelsFile + ".rbl"), _learnSpline, _learned);
            foreach (var (model, table) in _learnedByModel)
                WriteLearned(Path.Combine(dir, SafeFileName(model) + ".rbl"), _learnSpline, table);
            _learnDirty = false;
        }
        catch (Exception ex)
        {
            Log.Warning(ex, "RubberbandPlugin: could not save learned profile");
        }
    }

    /// <summary>Chance per corner and per mistake type.</summary>
    private float CornerMistakeChance(Personality p) =>
        _cfg.Mistakes ? Math.Clamp(_profile.MistakesPerMinute * _cfg.MistakeFrequency / 10f * p.MistakeFactor, 0f, 0.9f) : 0f;

    private void Tick(float dt, long now)
    {
        _players.Clear();
        foreach (var car in _entryCarManager.EntryCars)
        {
            if (!car.AiControlled && car.Client != null && car.Client.HasSentFirstUpdate)
                _players.Add(car);
        }

        // all active AI cars (for slipstream and lane clearance)
        _allAi.Clear();
        foreach (var aiCar in _entryCarManager.EntryCars)
        {
            if (!aiCar.AiControlled) continue;
            _initialized.Clear();
            _uninitialized.Clear();
            aiCar.GetInitializedStates(_initialized, _uninitialized);
            _allAi.AddRange(_initialized);
        }

        if (!_splineChecked && _allAi.Count > 0)
        {
            _splineChecked = true;
            LogSplineInfo(_allAi[0]);
            var hintSpline = _laneChanger.SplineOf(_allAi[0]);
            if (_cfg.UseTrackHints && hintSpline != null) LoadTrackHints(hintSpline);
            if (_cfg.FreeLateral) LoadTrackRoom();
        }

        CountAiAroundPlayers();
        TelemetryPlayers();
        if (Ext) UpdateDirector(now);
        if (Ext) SendOverlay(now);
        if (_cfg.LearnFromPlayers)
            LearnFromPlayers(now);
        UpdateIncidents(_allAi.Count > 0 ? _laneChanger.SplineOf(_allAi[0]) : null);

        float maxStep = _cfg.MaxChangeKphPerSecond / 3.6f * dt;
        float rangeSq = _cfg.MaxRangeMeters * _cfg.MaxRangeMeters;
        float minSpeed = _cfg.MinSpeedKph / 3.6f;
        float maxSpeed = _cfg.MaxSpeedKph / 3.6f;

        foreach (var aiCar in _entryCarManager.EntryCars)
        {
            if (!aiCar.AiControlled) continue;

            var aiStats = StatsFor(aiCar.Model);
            ApplyPhysics(aiCar, aiStats); // also keeps the learned corner boost (see Racecraft.cs)
            float slotBoost = float.MaxValue;

            float carTop = MathF.Min(maxSpeed, aiStats.TopSpeedMs);

            foreach (var ai in _allAi)
            {
                if (ai.EntryCar != aiCar) continue;

                bool created = false;
                var track = _tracks.GetValue(ai, s =>
                {
                    created = true;
                    return new Track { BaseSpeed = s.InitialMaxSpeed, Applied = s.InitialMaxSpeed, Written = s.InitialMaxSpeed, SpawnCounter = s.SpawnCounter };
                });

                // New AI or respawn: new driver with his own personality.
                if (created || track.SpawnCounter != ai.SpawnCounter)
                {
                    TelemetrySpawn(ai, track, respawn: !created);
                    track.SpawnCounter = ai.SpawnCounter;
                    track.BaseSpeed = track.Applied = track.Written = ai.InitialMaxSpeed;
                    track.P = Personality.Roll(_random, _profile, _cfg.PersonalitySpread, _cfg.AggressionMultiplier,
                        _carCharacter.GetValueOrDefault(aiCar.Model));
                    track.PreferredLane = -1;
                    track.LastLaneChange = now;
                    track.MistakeUntil = track.TractionUntil = track.YieldUntil = 0;
                    track.LastCornerEntry = -1;
                    track.InCorner = false;
                    track.LastIgnored = null;
                    EndSideAttack(track);
                    track.ClaimTarget = null; // director: a new driver has no running attack
                    track.SpotZone = -1;
                    if (Ext) OnSpawnExtend(ai, track, now);
                    _statPersonalities++;
                }
                else if (MathF.Abs(ai.InitialMaxSpeed - track.Written) > 0.01f)
                {
                    // someone else changed the speed: take the new value as base
                    track.BaseSpeed = track.Applied = track.Written = ai.InitialMaxSpeed;
                }

                TelemetryTrack(ai, track);
                var p = track.P;
                _statSumSkill += p.Skill;
                _statSumAggression += p.Aggression;
                _statSumCaution += p.Caution;
                _statPersonalitySamples++;

                var vel = ai.Status.Velocity;
                bool moving = vel.LengthSquared() > 0.01f;
                var forward = moving ? Vector3.Normalize(vel) : Vector3.Zero;
                var spline = _laneChanger.SplineOf(ai);
                int pointId = ai.CurrentSplinePointId;
                bool onSpline = spline != null && pointId >= 0 && pointId < spline.Points.Length;
                float currentRadius = onSpline ? spline!.Points[pointId].Radius : 1000f;

                float target = track.BaseSpeed;
                bool inRange = false;
                track.SkillFactor = 0;
                if (_players.Count > 0 && moving && TryComputeTarget(ai, forward, aiStats, p, track.BaseSpeed, rangeSq, out float computed, out float factor, out float pace, out float skill))
                {
                    inRange = true;
                    if (Ext)
                    {
                        track.SkillFactor = skill;
                        if (skill != 0) { _statSkillSum += skill; _statSkillSamples++; }
                    }
                    float lo = Math.Min(minSpeed, track.BaseSpeed);
                    target = Math.Clamp(computed, lo, Math.Max(carTop, lo));
                    _statAdjusted++;
                    _statSumPace += pace;
                    _statMinFactor = Math.Min(_statMinFactor, factor);
                    _statMaxFactor = Math.Max(_statMaxFactor, factor);
                }

                // Chase: just passed by a player -> push to stay with him and keep the pressure on.
                if (moving && UpdateChase(ai, track, forward, now, out float chaseTarget))
                    target = MathF.Max(target, MathF.Min(chaseTarget, carTop * 1.03f));

                // Slipstream: bonus on a straight close behind another car.
                if (_cfg.Slipstream && moving && inRange && currentRadius >= 250 && IsInSlipstream(ai, forward))
                {
                    target = MathF.Min(target * (1 + _cfg.SlipstreamBoostPercent / 100f), carTop * 1.03f);
                    _statSlipstream++;
                }

                // Blue flag: a faster player close behind -> back off and, if possible, move aside.
                EntryCar? yieldTo = null;
                if (_cfg.Yielding && moving && FindYieldPlayer(ai, forward, out var yp))
                {
                    yieldTo = yp;
                    if (now >= track.YieldUntil) _statYieldStarts++;
                    track.YieldUntil = now + 1500;
                }
                bool yielding = _cfg.Yielding && now < track.YieldUntil;
                if (yielding)
                {
                    float pct = Math.Clamp(_cfg.YieldSlowdownPercent * p.Calmness, 0, 80) / 100f;
                    target = MathF.Min(target, track.BaseSpeed) * (1 - pct);
                    _statYielding++;
                }

                // Hard caps that are applied immediately (no rate limit downwards).
                float hardCap = float.MaxValue;

                // Blue flag at close range: lift to a share of the player's speed (with a floor), never accelerate.
                if (yielding && yieldTo != null && _cfg.YieldCloseMeters > 0)
                {
                    var d = yieldTo.Status.Position - ai.Status.Position;
                    if (d.LengthSquared() < _cfg.YieldCloseMeters * _cfg.YieldCloseMeters)
                    {
                        float playerFwd = MathF.Max(0, Vector3.Dot(yieldTo.Status.Velocity, forward));
                        float c = MathF.Max(MathF.Min(ai.CurrentSpeed, playerFwd * _cfg.YieldCloseSpeedFactor), _cfg.YieldMinSpeedKph / 3.6f);
                        hardCap = MathF.Min(hardCap, MathF.Min(c, ai.CurrentSpeed));
                    }
                }

                if (onSpline && moving)
                    UpdateMistakes(ai, track, spline!, pointId, currentRadius, inRange, now);
                if (now < track.MistakeUntil)
                    hardCap = MathF.Min(hardCap, track.MistakeSpeed);
                if (now < track.TractionUntil)
                    hardCap = MathF.Min(hardCap, track.TractionStartSpeed + (now - track.TractionStart) / 1000f * track.TractionAccel);

                // Player awareness: brake for players beside or diagonally in front.
                if (_cfg.PlayerAwareness && moving && AwarenessCap(ai, forward, p, out float cap))
                {
                    hardCap = MathF.Min(hardCap, cap);
                    _statAwareness++;
                }

                // Two AI side by side on lanes that run together: the car behind backs off.
                float sepPush = 0;
                if (_cfg.AiSeparation && moving && onSpline && SeparationCap(ai, forward, spline!, out float sepCap, out sepPush))
                {
                    hardCap = MathF.Min(hardCap, sepCap);
                    _statSeparation++;
                }

                // Yellow flag: a car (almost) standing on track ahead. No racing moves; lift when close.
                track.Yellow = false;
                if (_cfg.YellowFlags && moving && onSpline && YellowAhead(ai, spline!, pointId, out float yellowDist))
                {
                    track.Yellow = true;
                    _statYellow++;
                    if (yellowDist < YellowSlowRange) hardCap = MathF.Min(hardCap, MathF.Max(15f, 0.9f * track.Applied));
                }

                // AI extend: race director (calm behind a busy player, group cohesion), then the operational rules
                // (anti rear-end, following distance, spawn speed, approach) so their caps win
                if (Ext && moving)
                    DirectorSpeedRules(ai, track, forward, ref target);
                if (Ext && moving)
                    ExtendSpeedRules(ai, track, forward, currentRadius, carTop, inRange, now, ref target, ref hardCap);

                // Free lateral position: aside for a blue flag, away from a car beside us, inside the track edges.
                float lateralTarget = 0;
                if (_cfg.FreeLateral && moving && onSpline)
                {
                    if (!yielding) track.YieldOffset = 0;
                    else if (yieldTo != null && _cfg.YieldLaneChange) track.YieldOffset = YieldLateral(ai, spline!, pointId, forward, yieldTo);
                    float defend = !yielding && now < track.DefendUntil ? track.DefendOffset : 0;
                    // AI extend: passing beside the car ahead (replaces defend/push while it runs)
                    float attack = yielding ? 0 : UpdateSideAttack(ai, track, spline!, pointId, forward, now, ref hardCap);
                    float wide = Ext && now < track.WideUntil ? track.WideOffset : 0; // AI extend: running wide after a mistake
                    lateralTarget = attack != 0
                        ? ClampToRoom(spline!.Points[pointId].Position, attack)
                        : ClampToRoom(spline!.Points[pointId].Position, track.YieldOffset + defend + sepPush + wide);
                    // AI extend: no direction change in the braking zone (except moving away from a car beside us, or a mistake)
                    if (InBrakeZone(track) && sepPush == 0 && wide == 0 && MathF.Abs(lateralTarget - track.LateralTarget) > 0.05f)
                    {
                        lateralTarget = track.LateralTarget;
                        _statBrakeZoneHolds++;
                    }
                }
                else if (track.AttackSideUntil != 0) EndSideAttack(track);
                SetLateralTarget(ai, track, lateralTarget);
                if (Ext) UpdateDriveState(ai, track, yielding, now);

                float next = track.Applied + Math.Clamp(target - track.Applied, -maxStep, maxStep);
                if (hardCap < next) next = MathF.Max(hardCap, 0.5f);
                track.Applied = next;

                // Corner braking curve on top (not stored in Applied, so the AI accelerates out of
                // the corner with its own AiAcceleration instead of the rubberband ramp).
                float output = next;
                track.BrakeZone = false;
                if (_cfg.RealisticCornerBraking && moving && onSpline)
                {
                    float cornerCap = CornerBrakeCap(ai, spline!, pointId, track, now, out float boostNeeded);
                    slotBoost = MathF.Min(slotBoost, boostNeeded);
                    if (cornerCap < output)
                    {
                        output = MathF.Max(cornerCap, 0.5f);
                        _statCornerBrake++;
                    }
                    if (Ext) track.BrakeZone = cornerCap < ai.CurrentSpeed - 0.5f;
                }
                else if (Ext && moving && onSpline)
                {
                    // braking zone for the AI extend rules, without changing the speed
                    track.BrakeZone = CornerBrakeCap(ai, spline!, pointId, track, now, out _) < ai.CurrentSpeed - 0.5f;
                }
                if (MathF.Abs(output - track.Written) > 0.0001f)
                {
                    _setInitialMaxSpeed!(ai, output);
                    track.Written = output;
                }

                // AI extend: passing beside a car, obstacles checked in track space (AiExtend.cs)
                if (track.AttackSideUntil != 0 && moving && onSpline)
                    ApplyObstacleBypass(ai, track, spline!, pointId, forward, output, now);

                if (LanesUsable && moving && onSpline)
                    PlanLaneChange(ai, track, spline!, pointId, forward, currentRadius, hardCap, yieldTo, yielding, now);

                float deltaKph = (track.Applied - track.BaseSpeed) * 3.6f;
                if (deltaKph > 1) _statBoosted++;
                else if (deltaKph < -1) _statSlowed++;
                _statSumDelta += deltaKph;
                _statSamples++;
            }

            // Learned corner boost for this slot: the smallest need of its AI cars (none = no boost).
            if (_physics.TryGetValue(aiCar, out var slot))
            {
                float b = slotBoost == float.MaxValue ? 1f : slotBoost;
                if (MathF.Abs(b - slot.Boost) > 0.005f)
                {
                    slot.Boost = b;
                    WriteCorner(aiCar, slot);
                }
                if (b > 1.01f) _statCornerBoost++;
            }
        }
    }

    // ---------- mistakes ----------

    private void UpdateMistakes(AiState ai, Track track, AiSpline spline, int pointId, float currentRadius, bool inRange, long now)
    {
        float corner = _cfg.CornerRadiusMeters;
        float chance = CornerMistakeChance(track.P);
        if (Ext) chance = MathF.Min(0.9f, chance * track.MistakeMul); // AI extend: driver type
        bool busy = now < track.MistakeUntil || now < track.TractionUntil;

        if (currentRadius < corner)
        {
            track.InCorner = true;
        }
        else
        {
            // Traction: accelerating out of a corner.
            if (track.InCorner && currentRadius > corner * 1.5f)
            {
                track.InCorner = false;
                if (_cfg.TractionMistakes && inRange && !busy && ai.CurrentSpeed > 8 && _random.NextSingle() < chance)
                {
                    track.TractionStart = now;
                    track.TractionUntil = now + _random.Next(1500, 2800);
                    track.TractionStartSpeed = ai.CurrentSpeed * 0.93f;
                    track.TractionAccel = MathF.Max(0.5f, ai.EntryCar.AiAcceleration) * (0.25f + _random.NextSingle() * 0.25f);
                    _statTractionMistakes++;
                    busy = true;
                }
            }

            // Brake: corner entry coming up, roll once per corner.
            float window = Math.Clamp(ai.CurrentSpeed * 1.5f, 25f, 90f);
            int entry = NextCornerEntry(spline, pointId, window, corner);
            if (entry >= 0 && entry != track.LastCornerEntry)
            {
                track.LastCornerEntry = entry;
                // Only where the AI really has to brake: a gentle bend is no place for a braking mistake.
                float vCorner = CornerSpeed(ai, spline, entry, 60f);
                if (_cfg.BrakeMistakes && inRange && !busy && ai.CurrentSpeed > 15 && vCorner < ai.CurrentSpeed * 0.85f
                    && _random.NextSingle() < chance)
                {
                    // braked too early / too much: a bit below the corner speed, never a sudden halving
                    track.MistakeUntil = now + _random.Next(900, 1600);
                    track.MistakeSpeed = MathF.Min(vCorner * (0.78f + _random.NextSingle() * 0.12f), ai.CurrentSpeed * 0.9f);
                    _statBrakeMistakes++;
                    StartRecovery(ai, track, spline, pointId); // AI extend only
                }
            }
        }
    }

    /// <summary>
    /// Highest speed from which the AI can still slow down to every corner ahead: v = sqrt(vCorner² + 2·a·d).
    /// AssettoServer 0.0.54 computes the corner braking distance from (v - vCorner)² instead of
    /// v² - vCorner², so it starts braking far too late and carries almost its full speed into corners.
    /// Uses the same corner speed (g · AiCorneringSpeedFactor · radius) and the deceleration AssettoServer
    /// actually brakes with for corners (AiDeceleration · AiCorneringBrakeForceFactor), with a safety margin.
    /// </summary>
    /// <remarks>
    /// Learned corner boost: where players (scaled to this car's grip) are faster than the AI's physics corner
    /// speed, the AI may follow them up to LearnedCornerBoostMaxPercent. <paramref name="boostNeeded"/> is the
    /// factor AssettoServer's own AiCorneringSpeedFactor must be raised by for that (applied per slot).
    /// While attacking (overtake started) the AI brakes later: a larger share of its deceleration.
    /// </remarks>
    private float CornerBrakeCap(AiState ai, AiSpline spline, int pointId, Track track, long now, out float boostNeeded)
    {
        boostNeeded = 1f;
        var personality = track.P;
        // Learned player speed (if any) limits each point too: never faster than the best player there,
        // times the difficulty and driver skill. AssettoServer's own corner limit still applies on top.
        var learned = _cfg.LearnFromPlayers && ReferenceEquals(spline, _learnSpline) ? LearnedFor(ai) : null;
        float learnedFactor = _profile.Skill * personality.Skill * (1 + _cfg.LearnedSpeedHeadroomPercent / 100f);
        var hints = _cfg.UseTrackHints && ReferenceEquals(spline, _hintSpline) ? _hintSpeed : null;
        const float g = 9.80665f;
        var car = ai.EntryCar;
        float factor = MathF.Max(0.05f, BaseCornerFactor(car));
        float brakeShare = Math.Clamp(_cfg.CornerBrakeSafety, 0.3f, 1f);
        bool chasing = Chasing(track, now);
        if (now < track.AttackUntil || chasing) brakeShare = MathF.Min(1f, brakeShare * (1.06f + 0.05f * personality.Aggression));
        // chasing: a bit more corner speed (also passed on to AssettoServer's own corner limit via boostNeeded)
        float chaseMul = chasing ? 1f + Math.Clamp(_cfg.ChaseCornerPercent, 0f, 15f) / 100f : 1f;
        if (Ext)
        {
            // AI extend: driver type (braking point, corner margin) and skill rubberband (corner speed and braking first)
            brakeShare = MathF.Min(1f, brakeShare * track.BrakeMul * (1 + track.SkillFactor));
            chaseMul *= track.CornerMul * (1 + track.SkillFactor);
        }
        float chaseMulSq = chaseMul * chaseMul;
        learnedFactor *= chaseMul;
        float decel = MathF.Max(0.5f, car.AiDeceleration * MathF.Max(0.1f, car.AiCorneringBrakeForceFactor)) * brakeShare;
        bool boost = _cfg.LearnFromPlayers && _cfg.LearnedCornerBoost && learned != null;
        float maxMul = MathF.Pow(1f + Math.Clamp(_cfg.LearnedCornerBoostMaxPercent, 0f, 50f) / 100f, 2f);
        float aiGrip = StatsFor(car.Model).Grip;
        float v = MathF.Max(ai.CurrentSpeed, MinLookaheadSpeed);
        // far enough to brake from the current speed to a standstill, plus margin
        float lookahead = MathF.Min(v * v / (2 * decel) + 30f, 600f);

        var pts = spline.Points;
        float cap = float.MaxValue;
        float dist = 0;
        int id = pointId;
        for (int i = 0; i < 2000; i++)
        {
            float physSq = g * factor * MathF.Max(1f, pts[id].Radius);
            if (hints != null && hints[id] < 1f) physSq *= hints[id] * hints[id];
            float vCornerSq = physSq * chaseMulSq;
            if (chaseMulSq > 1f && dist < BoostWindowMeters) boostNeeded = MathF.Max(boostNeeded, chaseMulSq);
            if (learned != null && learned[id] > 0)
            {
                float l = learned[id] * learnedFactor;
                vCornerSq = MathF.Min(vCornerSq, l * l);
            }
            if (boost)
            {
                float raise = LearnedRaise(id, aiGrip) * learnedFactor;
                float raiseSq = MathF.Min(raise * raise, physSq * maxMul);
                if (raiseSq > vCornerSq)
                {
                    vCornerSq = raiseSq;
                    if (dist < BoostWindowMeters) boostNeeded = MathF.Max(boostNeeded, raiseSq / physSq);
                }
            }
            cap = MathF.Min(cap, MathF.Sqrt(vCornerSq + 2 * decel * dist));
            int next = pts[id].NextId;
            if (next < 0) break;
            dist += Vector3.Distance(pts[id].Position, pts[next].Position);
            if (dist > lookahead) break;
            id = next;
        }
        return cap;
    }

    private const float MinLookaheadSpeed = 10f;

    // ---------- track hints (data/ai_hints.ini via the wrapper) ----------

    private const byte DangerLeft = 1, DangerRight = 2;
    private AiSpline? _hintSpline;
    private float[]? _hintSpeed;  // corner speed factor per point, 1 = no hint
    private byte[]? _danger;      // DangerLeft / DangerRight (real sides) per point
    private int _statDangerBlocked;

    /// <summary>
    /// Reads rubberband_hints.txt (written by the wrapper at every start): per line
    /// "speed;x;y;z;length;value" or "danger;x;y;z;length;left;right", start in world coordinates.
    /// The section runs from the nearest spline point over length meters and covers all lanes there.
    /// </summary>
    private void LoadTrackHints(AiSpline spline)
    {
        string path = Path.Combine(Environment.CurrentDirectory, "rubberband_hints.txt");
        if (!File.Exists(path)) return;
        try
        {
            var pts = spline.Points;
            var speed = new float[pts.Length];
            Array.Fill(speed, 1f);
            var danger = new byte[pts.Length];
            int speedHints = 0, dangerHints = 0, marked = 0;
            var inv = System.Globalization.CultureInfo.InvariantCulture;
            foreach (var raw in File.ReadAllLines(path))
            {
                var line = raw.Trim();
                if (line.Length == 0 || line.StartsWith('#')) continue;
                var f = line.Split(';');
                if (f.Length < 6) continue;
                var v = new float[f.Length - 1];
                bool ok = true;
                for (int i = 1; i < f.Length; i++) ok &= float.TryParse(f[i], System.Globalization.NumberStyles.Float, inv, out v[i - 1]);
                if (!ok) continue;
                var (start, distSq) = spline.WorldToSpline(new Vector3(v[0], v[1], v[2]));
                if (start < 0 || distSq > 100f) continue;
                float length = v[3];
                bool isSpeed = f[0] == "speed";
                if (!isSpeed && f[0] != "danger") continue;
                byte flags = 0;
                if (!isSpeed && v.Length >= 6)
                {
                    if (v[4] > 0) flags |= DangerLeft;
                    if (v[5] > 0) flags |= DangerRight;
                    if (flags == 0) continue;
                }
                float value = isSpeed ? Math.Clamp(v[4], 0.3f, 1f) : 1f;

                int id = start;
                float dist = 0;
                for (int i = 0; i < 20000 && id >= 0; i++)
                {
                    Mark(id);
                    for (int l = pts[id].LeftId, n = 0; l >= 0 && n < 8; l = pts[l].LeftId, n++) Mark(l);
                    for (int r = pts[id].RightId, n = 0; r >= 0 && n < 8; r = pts[r].RightId, n++) Mark(r);
                    int next = pts[id].NextId;
                    if (next < 0) break;
                    dist += Vector3.Distance(pts[id].Position, pts[next].Position);
                    if (dist > length) break;
                    id = next;
                }
                if (isSpeed) speedHints++; else dangerHints++;

                void Mark(int p)
                {
                    if (isSpeed) speed[p] = MathF.Min(speed[p], value);
                    else danger[p] |= flags;
                    marked++;
                }
            }
            _hintSpline = spline;
            _hintSpeed = speed;
            _danger = danger;
            Log.Information("RubberbandPlugin track hints: {Speed} speed section(s), {Danger} danger zone(s), {Marked} spline points marked",
                speedHints, dangerHints, marked);
        }
        catch (Exception ex)
        {
            Log.Warning(ex, "RubberbandPlugin: could not read track hints");
        }
    }

    /// <summary>
    /// True when the lane change would move towards a dangerous side of a DANGER zone that the AI is in
    /// or reaches before the change is finished.
    /// </summary>
    private bool DangerBlocks(AiState ai, int targetPoint)
    {
        if (!_cfg.UseTrackHints || _danger == null) return false;
        var spline = _laneChanger.SplineOf(ai);
        if (!ReferenceEquals(spline, _hintSpline) || spline == null) return false;
        var pts = spline.Points;
        int id = ai.CurrentSplinePointId;
        if (id < 0 || id >= pts.Length || targetPoint < 0 || targetPoint >= pts.Length) return false;
        var vel = ai.Status.Velocity;
        if (vel.LengthSquared() < 0.01f) return false;
        var forward = Vector3.Normalize(vel);
        float side = Vector3.Dot(pts[targetPoint].Position - pts[id].Position, RealRight(forward));
        byte flag = side > 0 ? DangerRight : DangerLeft;

        float range = MathF.Min(ai.CurrentSpeed * LaneChangeDurationMs(ai.CurrentSpeed) / 1000f + 30f, 400f);
        float dist = 0;
        for (int i = 0; i < 2000 && id >= 0; i++)
        {
            if ((_danger[id] & flag) != 0) return true;
            int next = pts[id].NextId;
            if (next < 0) break;
            dist += Vector3.Distance(pts[id].Position, pts[next].Position);
            if (dist > range) break;
            id = next;
        }
        return false;
    }

    /// <summary>AssettoServer's corner speed (g · AiCorneringSpeedFactor · radius) for the tightest point within <paramref name="distance"/> m.</summary>
    private float CornerSpeed(AiState ai, AiSpline spline, int from, float distance)
    {
        var pts = spline.Points;
        float minRadius = pts[from].Radius, dist = 0;
        int id = from;
        for (int i = 0; i < 500; i++)
        {
            int next = pts[id].NextId;
            if (next < 0) break;
            dist += Vector3.Distance(pts[id].Position, pts[next].Position);
            if (dist > distance) break;
            minRadius = MathF.Min(minRadius, pts[next].Radius);
            id = next;
        }
        return MathF.Sqrt(9.80665f * MathF.Max(0.05f, BaseCornerFactor(ai.EntryCar)) * MathF.Max(1f, minRadius));
    }

    // ---------- AI separation ----------

    /// <summary>
    /// AssettoServer only sees AI ahead on the same lane. Where lanes run close together (squeezed by track limits
    /// or converging after a corner) two AI side by side would drive into each other. The car behind (or the
    /// fixed loser of a tie when exactly alongside) drops back: when the lanes are already too close, or will be
    /// within the next 1.5 s.
    /// </summary>
    private bool SeparationCap(AiState ai, Vector3 forward, AiSpline spline, out float cap, out float push)
    {
        cap = float.MaxValue;
        push = 0;
        var right = Right(forward);
        var pos = ai.Status.Position;
        float v = ai.CurrentSpeed;
        float gap = Math.Clamp(_cfg.AiSideGapMeters, 1.5f, 4f);
        // AI extend: a car beyond the obstacle side clearance can be passed, so it is not "the same line"
        bool extend = _aiExtendActive;
        float sameLine = extend ? MathF.Min(gap, SideClearance) : gap;
        float myTarget = extend && _tracks.TryGetValue(ai, out var myTrack) ? myTrack.LateralTarget : 0;
        float myPre = ai.EntryCar.VehicleLengthPreMeters > 0 ? ai.EntryCar.VehicleLengthPreMeters : 2.5f;
        float ahead = MathF.Max(15f, v * 1.5f);
        bool haveMine = PointAhead(spline, ai.CurrentSplinePointId, ahead, out var myAhead, out var myDir);
        bool found = false;

        foreach (var other in _allAi)
        {
            if (other == ai) continue;
            var d = other.Status.Position - pos;
            if (MathF.Abs(d.Y) > 3f || d.LengthSquared() > 60f * 60f) continue;
            float otherFwd = Vector3.Dot(other.Status.Velocity, forward);
            if (otherFwd < 1f) continue; // oncoming or standing: AssettoServer's own detection
            float along = Vector3.Dot(d, forward);
            bool behind = along > 0.5f || (along > -0.5f && GivesWay(ai, other));
            if (!behind) continue;

            float side = MathF.Abs(Vector3.Dot(d, right));
            float otherPost = other.EntryCar.VehicleLengthPostMeters > 0 ? other.EntryCar.VehicleLengthPostMeters : 2.5f;
            float len = myPre + otherPost;
            float c;
            if (side < sameLine)
            {
                // effectively the same line: keep a following gap
                if (along > len + 2f + v * 0.6f) continue;
                c = along < len + 2f ? otherFwd - 2f : otherFwd;
                // overlapping beside each other: also move away sideways (free lateral position)
                if (along < len)
                {
                    float s = Vector3.Dot(d, right) > 0 ? -1f : 1f; // other on our Right() side -> move the other way
                    float need = s * (gap - side + 0.3f);
                    if (MathF.Abs(need) > MathF.Abs(push)) push = need;
                }
            }
            else if (side < gap * 1.8f && along < len + 2f && haveMine
                     && PointAhead(spline, other.CurrentSplinePointId, ahead, out var otherAhead, out _))
            {
                // side by side now, but the lines come together ahead
                float futureSigned = Vector3.Dot(otherAhead - myAhead, Right(myDir));
                // AI extend: include where both cars are heading sideways (lateral targets, along Right())
                if (extend)
                    futureSigned += (_tracks.TryGetValue(other, out var ot) ? ot.LateralTarget : 0) - myTarget;
                float futureSide = MathF.Abs(futureSigned);
                if (futureSide >= (extend ? sameLine : gap)) continue;
                c = otherFwd - 1.5f;
            }
            else continue;

            if (c < cap) cap = c;
            found = true;
        }
        return found;
    }

    /// <summary>Fixed tie-break for two cars exactly alongside, so exactly one of them backs off.</summary>
    private static bool GivesWay(AiState ai, AiState other)
    {
        if (ai.EntryCar.SessionId != other.EntryCar.SessionId) return ai.EntryCar.SessionId > other.EntryCar.SessionId;
        return RuntimeHelpers.GetHashCode(ai) > RuntimeHelpers.GetHashCode(other);
    }

    /// <summary>Position and direction on the AI's own lane <paramref name="distance"/> m ahead of point <paramref name="id"/>.</summary>
    private static bool PointAhead(AiSpline spline, int id, float distance, out Vector3 pos, out Vector3 dir)
    {
        pos = dir = Vector3.Zero;
        var pts = spline.Points;
        if (id < 0 || id >= pts.Length) return false;
        float dist = 0;
        for (int i = 0; i < 500; i++)
        {
            int next = pts[id].NextId;
            if (next < 0) return false;
            var seg = pts[next].Position - pts[id].Position;
            dist += seg.Length();
            if (dist >= distance)
            {
                pos = pts[next].Position;
                dir = seg.LengthSquared() > 1e-6f ? Vector3.Normalize(seg) : Vector3.UnitZ;
                return true;
            }
            id = next;
        }
        return false;
    }

    /// <summary>First point within <paramref name="distance"/> meters ahead with a radius below <paramref name="corner"/>.</summary>
    private static int NextCornerEntry(AiSpline spline, int pointId, float distance, float corner)
    {
        var pts = spline.Points;
        float dist = 0;
        int id = pointId;
        for (int i = 0; i < 500; i++)
        {
            int next = pts[id].NextId;
            if (next < 0) return -1;
            dist += Vector3.Distance(pts[id].Position, pts[next].Position);
            if (dist > distance) return -1;
            if (pts[next].Radius < corner) return next;
            id = next;
        }
        return -1;
    }

    private void LogSplineInfo(AiState ai)
    {
        var spline = _laneChanger.SplineOf(ai);
        if (spline == null) return;
        var pts = spline.Points;
        int corner = 0, lanes = 0;
        for (int i = 0; i < pts.Length; i++)
        {
            if (pts[i].Radius < _cfg.CornerRadiusMeters) corner++;
            if (pts[i].LeftId >= 0 || pts[i].RightId >= 0) lanes++;
        }
        Log.Information("RubberbandPlugin spline: {Points} points, {Corner} in corners (radius < {Radius} m), {Lanes} with an adjacent lane",
            pts.Length, corner, _cfg.CornerRadiusMeters, lanes);
    }

    // ---------- yielding ----------

    /// <summary>A faster player behind the AI (up to alongside), on the same stretch of road.</summary>
    private bool FindYieldPlayer(AiState ai, Vector3 forward, out EntryCar? player)
    {
        player = null;
        var right = Right(forward);
        float preLength = ai.EntryCar.VehicleLengthPreMeters > 0 ? ai.EntryCar.VehicleLengthPreMeters : 2.5f;
        float minDiff = _cfg.YieldSpeedDifferenceKph / 3.6f;
        float best = float.MaxValue;
        foreach (var pl in _players)
        {
            var d = pl.Status.Position - ai.Status.Position;
            if (MathF.Abs(d.Y) > 3f) continue;
            float along = Vector3.Dot(d, forward);
            // keep yielding until the player is YieldClearAheadMeters past our nose
            if (along > preLength + _cfg.YieldClearAheadMeters || along < -_cfg.YieldDistanceMeters) continue;
            if (MathF.Abs(Vector3.Dot(d, right)) > 10f) continue;
            float playerFwd = Vector3.Dot(pl.Status.Velocity, forward);
            if (playerFwd <= 1f) continue; // oncoming or standing
            bool alongside = along > -preLength * 2;
            if (!alongside && playerFwd - ai.CurrentSpeed < minDiff) continue;
            float dist = MathF.Abs(along);
            if (dist < best)
            {
                best = dist;
                player = pl;
            }
        }
        return player != null;
    }

    // ---------- lane changes: overtaking, yielding, preferred lane ----------

    private void PlanLaneChange(AiState ai, Track track, AiSpline spline, int pointId, Vector3 forward, float currentRadius,
        float hardCap, EntryCar? yieldTo, bool yielding, long now)
    {
        // passing beside a car (AI extend): no lane changes until it is done, the offset is relative to this lane
        if (track.AttackSideUntil != 0) return;
        long sinceLast = now - track.LastLaneChange;
        // One lane at a time: the previous change (incl. the slide) must be finished, plus a short pause.
        if (sinceLast < LaneChangeDurationMs(ai.CurrentSpeed) * 1.3f + 1500f) return;

        // Blue flag: move away from the player's line.
        if (yielding)
        {
            if (yieldTo != null && _cfg.YieldLaneChange && sinceLast > 2500 && TryPickYieldLane(ai, spline, pointId, forward, yieldTo, out int yieldPoint))
                Enqueue(ai, track, yieldPoint, LaneChangeKind.Yield, now);
            return; // never overtake or return while yielding
        }

        // Yellow flag: no racing moves (overtaking, defending, changing lanes) until the incident is passed.
        if (track.Yellow) return;
        bool mistake = now < track.MistakeUntil || now < track.TractionUntil;
        // AI extend: the state orders the rules; no moves while recovering or in the braking zone
        if (Ext && (track.State == DriveState.Recovering || InBrakeZone(track))) return;

        // Overtaking (AI and players): attack when close enough and clearly faster, inside of the next corner.
        if (_cfg.SmartOvertaking && !mistake && sinceLast > _cfg.OvertakeCooldownSeconds * 1000 * track.P.Calmness
            && TryPlanOvertake(ai, track, spline, pointId, forward, now, out int overtakePoint))
        {
            Enqueue(ai, track, overtakePoint, LaneChangeKind.Overtake, now);
            return;
        }

        // Defending: one move to the inside before the corner when a faster car is right behind.
        if (_cfg.Defending && !mistake && !(Ext && track.State == DriveState.Attacking)
            && TryPlanDefend(ai, track, spline, pointId, forward, now, out int defendPoint))
        {
            Enqueue(ai, track, defendPoint, LaneChangeKind.Defend, now);
            track.LastDefend = now;
            return;
        }

        float obstacle = ai.ClosestAiObstacleDistance; // -1 = no AI ahead
        // AI extend line discipline: back to the ideal line (not a random preferred lane), sooner the higher it is
        float discipline = LineDiscipline;
        bool toIdeal = discipline >= 0.5f;
        float returnMs = _cfg.ReturnToLaneSeconds * 1000 * (1 - 0.75f * discipline);
        // Preferred lane: go back when the road ahead is clear, not in a corner, not right after an attack.
        if ((_cfg.PreferredLanes || toIdeal) && hardCap == float.MaxValue && sinceLast > returnMs && now > track.AttackUntil
            && (obstacle < 0 || obstacle > 50) && currentRadius >= _cfg.CornerRadiusMeters)
        {
            int index = LaneIndex(spline, pointId, out int count);
            if (count < 2) return;
            int preferred;
            if (toIdeal && (preferred = IdealLaneIndex(spline, pointId)) >= 0)
            {
                preferred = Math.Min(preferred, count - 1);
            }
            else
            {
                if (!_cfg.PreferredLanes) return;
                if (track.PreferredLane < 0) track.PreferredLane = _random.Next(count);
                preferred = Math.Min(track.PreferredLane, count - 1);
            }
            if (index == preferred) return;
            var pt = spline.Points[pointId];
            int cand = index > preferred ? pt.LeftId : pt.RightId;
            if (cand >= 0 && spline.Operations.IsSameDirection(pointId, cand) && LaneFree(ai, spline, cand, forward, null))
            {
                Enqueue(ai, track, cand, LaneChangeKind.Return, now);
                if (toIdeal) _statIdealReturns++;
            }
        }
    }

    private void Enqueue(AiState ai, Track track, int targetPoint, LaneChangeKind kind, long now)
    {
        if (DangerBlocks(ai, targetPoint))
        {
            _statDangerBlocked++;
            return;
        }
        track.LastLaneChange = now;
        _laneChanges.Enqueue((ai, ai.SpawnCounter, targetPoint, kind));
    }

    /// <summary>Index of the lane counted from the left, and the number of lanes in this direction.</summary>
    private static int LaneIndex(AiSpline spline, int pointId, out int count)
    {
        var pts = spline.Points;
        var ops = spline.Operations;
        int left = 0, id = pointId;
        while (left < 8)
        {
            int l = pts[id].LeftId;
            if (l < 0 || !ops.IsSameDirection(id, l)) break;
            id = l;
            left++;
        }
        int right = 0;
        id = pointId;
        while (right < 8)
        {
            int r = pts[id].RightId;
            if (r < 0 || !ops.IsSameDirection(id, r)) break;
            id = r;
            right++;
        }
        count = left + right + 1;
        return left;
    }

    private bool TryPickLane(AiState ai, AiSpline spline, int pointId, Vector3 forward, Track track, out int targetPoint)
    {
        targetPoint = -1;
        LaneChanger.Neighbours(spline, pointId, _neighbours);
        if (_neighbours.Count == 0) return false;

        // With a preferred lane, try the neighbour in that direction first.
        if (_cfg.PreferredLanes && track.PreferredLane >= 0 && _neighbours.Count == 2)
        {
            int index = LaneIndex(spline, pointId, out _);
            if (track.PreferredLane > index) (_neighbours[0], _neighbours[1]) = (_neighbours[1], _neighbours[0]); // right first
        }

        foreach (var cand in _neighbours)
        {
            if (LaneFree(ai, spline, cand, forward, null))
            {
                targetPoint = cand;
                return true;
            }
        }
        return false;
    }

    /// <summary>
    /// Neighbour lane to move over to for a faster player. YieldSide Optimal: towards the inside of the next corner,
    /// so the player keeps the outside for the ideal line; Left / Right: fixed; otherwise (or no corner ahead):
    /// the lane that increases the distance to the player. One lane at a time, never onto the player's line.
    /// </summary>
    private bool TryPickYieldLane(AiState ai, AiSpline spline, int pointId, Vector3 forward, EntryCar player, out int targetPoint)
    {
        targetPoint = -1;
        LaneChanger.Neighbours(spline, pointId, _neighbours);
        if (_neighbours.Count == 0) return false;

        float side = _cfg.YieldSide switch
        {
            YieldSide.Left => -1,
            YieldSide.Right => 1,
            YieldSide.Optimal => NextCornerSide(spline, pointId, forward),
            _ => 0,
        };
        if (side != 0)
        {
            var realRight = RealRight(forward);
            var here = LaneChanger.PositionOf(spline, pointId);
            float best = float.MaxValue;
            foreach (var cand in _neighbours)
            {
                float lat = Vector3.Dot(LaneChanger.PositionOf(spline, cand) - here, realRight) * side;
                if (lat > 0.8f && lat < best && LaneFree(ai, spline, cand, forward, player))
                {
                    best = lat;
                    targetPoint = cand;
                }
            }
            // Already on the outermost lane of that side (or blocked): only slow down, never cross to the other side.
            return targetPoint >= 0;
        }

        var right = Right(forward);
        float current = MathF.Abs(Vector3.Dot(player.Status.Position - ai.Status.Position, right));
        float bestGap = current + 0.5f;
        foreach (var cand in _neighbours)
        {
            var c = LaneChanger.PositionOf(spline, cand);
            float gap = MathF.Abs(Vector3.Dot(player.Status.Position - c, right));
            if (gap > bestGap && LaneFree(ai, spline, cand, forward, player))
            {
                bestGap = gap;
                targetPoint = cand;
            }
        }
        return targetPoint >= 0;
    }

    /// <summary>
    /// Free = no AI near the target position, no player on the target line ahead or just behind it, and no player
    /// right next to it (the AI may never box in a player). <paramref name="yieldPlayer"/> may be close behind,
    /// as long as he is not on the target line.
    /// </summary>
    private bool LaneFree(AiState ai, AiSpline spline, int cand, Vector3 forward, EntryCar? yieldPlayer)
    {
        float clear = _cfg.OvertakeClearanceMeters;
        float lane = MathF.Max(2f, _cfg.LaneSpacingMeters);
        var c = LaneChanger.PositionOf(spline, cand);
        var ahead = c + forward * (clear * 0.6f);
        var right = Right(forward);

        foreach (var other in _allAi)
        {
            if (other == ai) continue;
            var p = other.Status.Position;
            if (Vector3.Distance(p, c) < clear || Vector3.Distance(p, ahead) < clear * 0.7f) return false;
        }
        foreach (var pl in _players)
        {
            var d = pl.Status.Position - c;
            float along = Vector3.Dot(d, forward);
            float side = MathF.Abs(Vector3.Dot(d, right));
            if (side < lane * 0.8f && along > -25 && along < clear * 1.5f) return false; // player on that line
            if (pl != yieldPlayer && d.Length() < clear) return false;                    // would end up next to him
        }
        return true;
    }

    /// <summary>
    /// Real right as seen from the driver's seat. AC's world is right-handed with Y up, so right = forward × up
    /// = (-Z, 0, X): the opposite of <see cref="Right"/>, which is fine for distances but mirrored for sides
    /// (same finding as the Kunos sideLeft/sideRight fields in the wrapper's ai_lanes.rs).
    /// </summary>
    private static Vector3 RealRight(Vector3 forward) => -Right(forward);

    /// <summary>
    /// +1 when the first corner within YieldCornerLookaheadMeters turns right, -1 when it turns left,
    /// 0 when there is no corner. Direction from the heading at the corner entry vs ~20 m past the apex.
    /// </summary>
    private float NextCornerSide(AiSpline spline, int pointId, Vector3 forward, float? lookahead = null)
    {
        var pts = spline.Points;
        float limit = Math.Clamp(lookahead ?? _cfg.YieldCornerLookaheadMeters, 50f, 2000f);
        float corner = _cfg.CornerRadiusMeters;
        float dist = 0, minR = float.MaxValue;
        int id = pointId, entry = -1, apex = -1;
        for (int i = 0; i < 4000; i++)
        {
            int next = pts[id].NextId;
            if (next < 0) break;
            dist += Vector3.Distance(pts[id].Position, pts[next].Position);
            if (dist > limit && entry < 0) break;
            if (pts[next].Radius < corner)
            {
                if (entry < 0) entry = id;
                if (pts[next].Radius < minR) { minR = pts[next].Radius; apex = next; }
            }
            else if (entry >= 0) break; // end of the first corner
            id = next;
        }
        if (entry < 0 || apex < 0) return 0;

        var entryDir = Direction(spline, entry, forward);
        int after = apex;
        float d = 0;
        for (int i = 0; i < 200 && d < 20f; i++)
        {
            int next = pts[after].NextId;
            if (next < 0) break;
            d += Vector3.Distance(pts[after].Position, pts[next].Position);
            after = next;
        }
        var exitDir = Direction(spline, after, entryDir);
        float turn = Vector3.Dot(exitDir, RealRight(entryDir));
        if (MathF.Abs(turn) < 0.03f) return 0;
        return turn > 0 ? 1 : -1;
    }

    private static Vector3 Direction(AiSpline spline, int id, Vector3 fallback)
    {
        var pts = spline.Points;
        int next = pts[id].NextId;
        if (next < 0) return fallback;
        var d = pts[next].Position - pts[id].Position;
        d.Y = 0;
        return d.LengthSquared() > 1e-6f ? Vector3.Normalize(d) : fallback;
    }

    private static Vector3 Right(Vector3 forward)
    {
        var right = new Vector3(forward.Z, 0, -forward.X);
        return right.LengthSquared() < 0.0001f ? Vector3.UnitX : Vector3.Normalize(right);
    }

    // ---------- awareness / slipstream ----------

    /// <summary>
    /// AssettoServer only sees players in a ~14 degree cone straight ahead. This covers the rest:
    /// - a player ahead in the AI's path (also a bit off-centre, as in a bend): the AI brakes smoothly, with a
    ///   comfortable deceleration, so it reaches the player's speed a few meters behind him instead of hitting him;
    /// - racing (Yielding off): a player beside or diagonally behind is a rival; the AI keeps its line and speed;
    /// - trackday (Yielding on): a faster player beside or just behind who is still in the way makes the AI lift
    ///   gently (on top of moving aside), never a sudden brake.
    /// Careful drivers look further ahead.
    /// </summary>
    private bool AwarenessCap(AiState ai, Vector3 forward, Personality personality, out float cap)
    {
        cap = float.MaxValue;
        if (forward.LengthSquared() < 0.0001f) return false;
        var right = Right(forward);

        float width = MathF.Min(_cfg.AwarenessWidthMeters * personality.Awareness, _maxAwarenessWidth);
        float lookaheadSeconds = _cfg.AwarenessLookaheadSeconds * personality.Awareness;
        float aiSpeed = ai.CurrentSpeed;
        float front = ai.EntryCar.VehicleLengthPreMeters > 0 ? ai.EntryCar.VehicleLengthPreMeters : 2.5f;
        float rear = ai.EntryCar.VehicleLengthPostMeters > 0 ? ai.EntryCar.VehicleLengthPostMeters : 2.5f;
        float comfort = Math.Clamp(ai.EntryCar.AiDeceleration * 0.6f, 2f, 6f); // m/s²
        float dt = _cfg.UpdateIntervalMs / 1000f;
        bool found = false;

        foreach (var player in _players)
        {
            var delta = player.Status.Position - ai.Status.Position;
            if (MathF.Abs(delta.Y) > 3f) continue; // bridges / other level
            float along = Vector3.Dot(delta, forward);
            float side = MathF.Abs(Vector3.Dot(delta, right));
            float playerFwd = MathF.Max(0, Vector3.Dot(player.Status.Velocity, forward));

            // Player ahead in our path. The path widens a little with distance (a player ahead in a bend), up to the set width.
            float pathHalfWidth = MathF.Min(width, 2.3f + 0.04f * MathF.Max(0, along));
            if (along > front && side < pathHalfWidth)
            {
                float closing = aiSpeed - playerFwd;
                if (closing <= 0) continue;
                float gap = along - front - 2.5f; // to his rear bumper, roughly
                float lookahead = 6 + closing * lookaheadSeconds + closing * closing / (2 * comfort);
                if (gap > lookahead) continue;
                // Highest speed from which a comfortable deceleration still ends at his speed, 4 m behind him.
                // Relative to him (he keeps driving), so at the edge of the lookahead the cap is never below our speed.
                float c = playerFwd + MathF.Sqrt(2 * comfort * MathF.Max(0, gap - 4f));
                if (c < cap) cap = c;
                found = true;
                continue;
            }

            // Racing: a player beside or behind is a rival, no braking for him.
            if (!_cfg.Yielding) continue;
            // Trackday: overlapping lengthwise, still in the way sideways, and faster.
            if (along < -rear - 2.5f || along > front) continue;
            if (side > MathF.Min(width, pathHalfWidth + 0.5f)) continue;
            if (playerFwd < aiSpeed - 0.5f) continue;
            float lift = MathF.Max(0.5f, aiSpeed - 1.5f * dt); // about 1.5 m/s² off the gas while he is beside
            if (lift < cap) cap = lift;
            found = true;
        }
        return found;
    }

    private bool IsInSlipstream(AiState ai, Vector3 forward)
    {
        var pos = ai.Status.Position;
        foreach (var other in _allAi)
        {
            if (other == ai) continue;
            if (Behind(pos, forward, other.Status.Position)) return true;
        }
        foreach (var p in _players)
        {
            if (Behind(pos, forward, p.Status.Position)) return true;
        }
        return false;
    }

    private bool Behind(Vector3 pos, Vector3 forward, Vector3 other)
    {
        var d = other - pos;
        float along = Vector3.Dot(d, forward);
        if (along < 4 || along > _cfg.SlipstreamDistanceMeters) return false;
        var lateral = d - forward * along;
        return lateral.LengthSquared() < 1.8f * 1.8f;
    }

    // ---------- physics per slot ----------

    /// <summary>
    /// Scales acceleration, braking and cornering of one AI entry slot. Relative to the average car of the
    /// server, so an average car keeps the values from extra_cfg.yml at Medium difficulty.
    /// </summary>
    private void ApplyPhysics(EntryCar car, CarStats stats)
    {
        if (!_physics.TryGetValue(car, out var p))
        {
            p = new SlotPhysics();
            Capture(car, p);
            _physics[car] = p;
        }
        else if (MathF.Abs(car.AiAcceleration - p.AppliedAccel) > 0.001f
                 || MathF.Abs(car.AiDeceleration - p.AppliedDecel) > 0.001f
                 || MathF.Abs(car.AiCorneringSpeedFactor - p.WrittenCorner) > 0.001f)
        {
            // Config reload or another plugin changed the values: take them as new originals.
            Capture(car, p);
        }

        float pwRatio = stats.PowerToWeight / _averageCar.PowerToWeight;
        float gripRatio = stats.Grip / _averageCar.Grip;
        float w = _cfg.CarPerformanceWeight;

        float accel = p.OrigAccel * _profile.Acceleration * MathF.Pow(Math.Clamp(pwRatio, 0.3f, 3f), 0.5f * w);
        float decel = p.OrigDecel * _profile.Braking * MathF.Pow(gripRatio, w);
        float corner = p.OrigCorner * _profile.Cornering * MathF.Pow(gripRatio, 0.5f * w);

        if (!_cfg.AdjustCarPhysics)
        {
            accel = p.OrigAccel;
            decel = p.OrigDecel;
            corner = p.OrigCorner;
        }
        if (MathF.Abs(accel - p.AppliedAccel) > 0.001f) car.AiAcceleration = p.AppliedAccel = accel;
        if (MathF.Abs(decel - p.AppliedDecel) > 0.001f) car.AiDeceleration = p.AppliedDecel = decel;
        p.AppliedCorner = corner;
        WriteCorner(car, p);
    }

    private static void WriteCorner(EntryCar car, SlotPhysics p)
    {
        float written = p.AppliedCorner * p.Boost;
        if (MathF.Abs(written - p.WrittenCorner) > 0.001f) car.AiCorneringSpeedFactor = p.WrittenCorner = written;
    }

    private static void Capture(EntryCar car, SlotPhysics p)
    {
        p.OrigAccel = p.AppliedAccel = car.AiAcceleration;
        p.OrigDecel = p.AppliedDecel = car.AiDeceleration;
        p.OrigCorner = p.AppliedCorner = p.WrittenCorner = car.AiCorneringSpeedFactor;
        p.Boost = 1f;
    }

    // ---------- rubberband ----------

    /// <summary>
    /// Signed distance along the AI's driving direction: positive = player is ahead of the AI (AI must catch up),
    /// negative = player is behind the AI (AI should wait).
    /// </summary>
    private bool TryComputeTarget(AiState ai, Vector3 forward, CarStats aiStats, Personality personality, float baseSpeed, float rangeSq,
        out float target, out float factor, out float pace, out float skill)
    {
        target = baseSpeed;
        factor = 0;
        pace = 1;
        skill = 0;

        var aiPos = ai.Status.Position;
        float sumSigned = 0, sumSpeed = 0, sumRatio = 0;
        int count = 0;
        float nearestSq = float.MaxValue, nearestSigned = 0, nearestSpeed = 0, nearestRatio = 1;

        foreach (var player in _players)
        {
            var delta = player.Status.Position - aiPos;
            float distSq = delta.LengthSquared();
            if (distSq > rangeSq) continue;

            var pVel = player.Status.Velocity;
            if (_cfg.IgnoreOncomingPlayers && pVel.LengthSquared() > 4f && Vector3.Dot(pVel, forward) < 0) continue;

            float signed = Vector3.Dot(delta, forward);
            float speed = MathF.Max(0, Vector3.Dot(pVel, forward));
            float ratio = CarStats.PaceRatio(aiStats, StatsFor(player.Model), _cfg.CarPerformanceWeight);

            sumSigned += signed;
            sumSpeed += speed;
            sumRatio += ratio;
            count++;

            if (distSq < nearestSq)
            {
                nearestSq = distSq;
                nearestSigned = signed;
                nearestSpeed = speed;
                nearestRatio = ratio;
            }
        }

        if (count == 0) return false;

        float refSigned, refSpeed, carRatio;
        if (_cfg.Mode == RubberbandMode.GroupAverage)
        {
            refSigned = sumSigned / count;
            refSpeed = sumSpeed / count;
            carRatio = sumRatio / count;
        }
        else
        {
            refSigned = nearestSigned;
            refSpeed = nearestSpeed;
            carRatio = nearestRatio;
        }

        // reference speed: AI base speed, blended towards player speed
        float reference = baseSpeed;
        if (!_cfg.OnlyBlendUpwards || refSpeed > baseSpeed)
            reference = baseSpeed + (refSpeed - baseSpeed) * _profile.PlayerSpeedBlend;

        // difficulty (driver skill incl. personality) and car difference
        pace = _profile.Skill * personality.Skill * carRatio;

        float abs = MathF.Abs(refSigned);
        bool skillMode = _cfg.AiExtend && _cfg.SkillRubberband;
        if (abs > _cfg.DeadzoneMeters)
        {
            float t = skillMode
                // AI extend: full effect at 150 m at the latest, no growth beyond (like Pure)
                ? Math.Clamp((MathF.Min(abs, 150f) - _cfg.DeadzoneMeters) / MathF.Max(1f, MathF.Min(_cfg.FullEffectDistanceMeters, 150f) - _cfg.DeadzoneMeters), 0, 1)
                : Math.Clamp((abs - _cfg.DeadzoneMeters) / (_cfg.FullEffectDistanceMeters - _cfg.DeadzoneMeters), 0, 1);
            // aggressive drivers hold back less when they are ahead
            float pct = refSigned > 0 ? _profile.BoostPercent : -_profile.SlowdownPercent * personality.Calmness;
            factor = Math.Clamp(t * pct / 100f * _cfg.Strength, -0.95f, 5f);
        }

        // AI extend: no slowdown for an AI just ahead of a player (no waiting in front of him)
        if (_cfg.AiExtend && factor < 0 && refSigned < 0 && -refSigned < _cfg.NoSlowdownMeters)
        {
            factor = 0;
            _statNoSlowdown++;
        }

        float topFactor = factor;
        if (skillMode && factor != 0)
        {
            // corner speed and braking first (a few percent), only the rest on top speed
            float maxSkill = 0.03f + 0.02f * Math.Clamp(_cfg.RubberbandVisibility, 0f, 1f);
            skill = Math.Clamp(factor, -maxSkill, maxSkill);
            topFactor = factor - skill;
        }

        target = reference * pace * (1 + topFactor);
        return true;
    }

    private void WriteStats()
    {
        if (_statSamples == 0)
        {
            Log.Information("RubberbandPlugin: no active AI cars");
        }
        else
        {
            Log.Information(
                "RubberbandPlugin [{Difficulty}]: players={Players} samples={Samples} inRange={Adjusted} faster={Boosted} slower={Slowed} avgDelta={AvgDelta:F1} km/h avgPace={Pace:F2} factorRange=[{Min:F2}..{Max:F2}] awareness={Aware} slipstream={Slip} cornerBrake={CornerBrake} cornerBoost={Boost} separation={Separation} yellow={Yellow} learnedPoints={Learned}",
                _profile.Name, _players.Count, _statSamples, _statAdjusted, _statBoosted, _statSlowed, _statSumDelta / _statSamples,
                _statAdjusted > 0 ? _statSumPace / _statAdjusted : 0,
                _statAdjusted > 0 ? _statMinFactor : 0, _statAdjusted > 0 ? _statMaxFactor : 0,
                _statAwareness, _statSlipstream, _statCornerBrake, _statCornerBoost, _statSeparation, _statYellow, _statLearnedPoints);
            Log.Information(
                "RubberbandPlugin drivers: newPersonalities={New} avgSkill={Skill:F3} avgAggression={Aggr:F2} avgCaution={Caution:F2} brakeMistakes={Brake} tractionMistakes={Traction} yieldStarts={YieldStarts} yieldSamples={Yield} laneChanges overtake={Overtake} yield={YieldLane} returnToLane={Return} defend={Defend} defendSide={DefendSide} failed={Failed} postponed={Postponed} dangerBlocked={Danger}",
                _statPersonalities,
                _statPersonalitySamples > 0 ? _statSumSkill / _statPersonalitySamples : 0,
                _statPersonalitySamples > 0 ? _statSumAggression / _statPersonalitySamples : 0,
                _statPersonalitySamples > 0 ? _statSumCaution / _statPersonalitySamples : 0,
                _statBrakeMistakes, _statTractionMistakes, _statYieldStarts, _statYielding,
                Volatile.Read(ref _statLaneChanges[0]), Volatile.Read(ref _statLaneChanges[1]), Volatile.Read(ref _statLaneChanges[2]), Volatile.Read(ref _statLaneChanges[3]),
                Volatile.Read(ref _statSideDefend), Volatile.Read(ref _statLaneChangeFailed), Volatile.Read(ref _statLaneChangePostponed), _statDangerBlocked);
        }
        _statDangerBlocked = 0;

        _statBoosted = _statSlowed = _statAdjusted = _statSamples = 0;
        _statAwareness = _statSlipstream = _statBrakeMistakes = _statTractionMistakes = _statYielding = _statYieldStarts = 0;
        _statCornerBrake = _statSeparation = _statCornerBoost = _statYellow = 0;
        _statPersonalities = _statPersonalitySamples = 0;
        _statSumSkill = _statSumAggression = _statSumCaution = 0;
        for (int i = 0; i < _statLaneChanges.Length; i++) Interlocked.Exchange(ref _statLaneChanges[i], 0);
        Interlocked.Exchange(ref _statLaneChangeFailed, 0);
        Interlocked.Exchange(ref _statSideDefend, 0);
        WriteAiExtendStats();
        WriteAiExtendLayerStats();
        WriteDirectorStats();
        WriteAroundStats();
        WriteTelemetry();
        Interlocked.Exchange(ref _statLaneChangePostponed, 0);
        _statSumDelta = _statSumPace = 0;
        _statMinFactor = float.MaxValue;
        _statMaxFactor = float.MinValue;
    }

    private void RestoreAll()
    {
        if (_setInitialMaxSpeed == null) return;
        foreach (var (ai, track) in _tracks)
        {
            if (track.SpawnCounter == ai.SpawnCounter && MathF.Abs(ai.InitialMaxSpeed - track.Written) < 0.01f)
                _setInitialMaxSpeed(ai, track.BaseSpeed);
        }

        foreach (var (car, p) in _physics)
        {
            if (MathF.Abs(car.AiAcceleration - p.AppliedAccel) < 0.001f) car.AiAcceleration = p.OrigAccel;
            if (MathF.Abs(car.AiDeceleration - p.AppliedDecel) < 0.001f) car.AiDeceleration = p.OrigDecel;
            if (MathF.Abs(car.AiCorneringSpeedFactor - p.WrittenCorner) < 0.001f) car.AiCorneringSpeedFactor = p.OrigCorner;
        }
    }
}
