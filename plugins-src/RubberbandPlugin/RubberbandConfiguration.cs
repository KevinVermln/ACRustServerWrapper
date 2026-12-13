using AssettoServer.Server.Configuration;
using FluentValidation;
using YamlDotNet.Serialization;

namespace RubberbandPlugin;

public enum RubberbandMode
{
    Nearest,
    GroupAverage
}

public enum AiDifficulty
{
    Easy,
    Medium,
    Hard,
    Expert,
    Impossible,
    Custom
}

public enum YieldSide
{
    /// <summary>To the inside of the next corner, so the faster player keeps the outside (ideal line)</summary>
    Optimal,
    Left,
    Right,
    /// <summary>Away from the player's current line</summary>
    AwayFromPlayer
}

public class CarPerformance
{
    [YamlMember(Description = "Car folder name, e.g. ks_mazda_mx5_cup")]
    public string Model { get; set; } = "";
    public float PowerHp { get; set; }
    public float WeightKg { get; set; }
    [YamlMember(Description = "0 = estimate from power/weight")]
    public float TopSpeedKph { get; set; }
    [YamlMember(Description = "1.0 = road tyres, ~1.15 = semi-slicks/race car, ~1.3 = slicks/downforce")]
    public float GripFactor { get; set; } = 1.0f;
    [YamlMember(Description = "Set by the wrapper, informational: Race, Street, Drift or Vintage")]
    public string Category { get; set; } = "";
    [YamlMember(Description = "Character of drivers in this car: added to the aggression centre (-0.5..0.5)")]
    public float AggressionOffset { get; set; }
    [YamlMember(Description = "Character of drivers in this car: added to the caution centre (-0.5..0.5)")]
    public float CautionOffset { get; set; }
    [YamlMember(Description = "Character of drivers in this car: pace offset in percent (-10..10)")]
    public float SkillOffsetPercent { get; set; }
}

public class RubberbandConfiguration : IValidateConfiguration<RubberbandConfigurationValidator>
{
    [YamlMember(Description = "Turn rubberbanding on or off without removing the plugin")]
    public bool Enabled { get; set; } = true;

    [YamlMember(Description = "Easy, Medium, Hard, Expert, Impossible or Custom. Presets override the Custom* values and boost/slowdown/blend")]
    public AiDifficulty Difficulty { get; set; } = AiDifficulty.Medium;

    [YamlMember(Description = "Nearest = follow the closest player. GroupAverage = follow the average position and speed of all players in range")]
    public RubberbandMode Mode { get; set; } = RubberbandMode.Nearest;

    [YamlMember(Description = "How much car differences count. 0 = ignore cars, 1 = realistic (faster car is faster)")]
    public float CarPerformanceWeight { get; set; } = 1.0f;

    [YamlMember(Description = "Overall strength multiplier for the boost/slowdown. 0 = off, 1 = normal, 2 = double")]
    public float Strength { get; set; } = 1.0f;

    [YamlMember(Description = "Custom only: AI pace in percent of the player's pace in an equal car")]
    public float CustomSkillPercent { get; set; } = 96;

    [YamlMember(Description = "Custom only: maximum speed increase in percent for AI that is behind the player(s)")]
    public float MaxBoostPercent { get; set; } = 20;

    [YamlMember(Description = "Custom only: maximum speed decrease in percent for AI that is ahead of the player(s)")]
    public float MaxSlowdownPercent { get; set; } = 25;

    [YamlMember(Description = "Custom only: how much the player's speed is used as reference speed. 0 = normal AI speed, 1 = fully match player speed")]
    public float PlayerSpeedBlend { get; set; } = 0.6f;

    [YamlMember(Description = "Custom only: multiplier on AI cornering speed factor")]
    public float CustomCorneringMultiplier { get; set; } = 1.0f;

    [YamlMember(Description = "Custom only: multiplier on AI acceleration")]
    public float CustomAccelerationMultiplier { get; set; } = 1.0f;

    [YamlMember(Description = "Custom only: multiplier on AI braking")]
    public float CustomBrakingMultiplier { get; set; } = 1.0f;

    [YamlMember(Description = "Adjust AI acceleration, braking and cornering per car (power/weight, grip) and difficulty")]
    public bool AdjustCarPhysics { get; set; } = true;

    [YamlMember(Description = "No boost/slowdown while the player is within this distance (meters, along the driving direction)")]
    public float DeadzoneMeters { get; set; } = 15;

    [YamlMember(Description = "Distance (meters) at which the full boost/slowdown is reached")]
    public float FullEffectDistanceMeters { get; set; } = 250;

    [YamlMember(Description = "Players further away than this (meters) are ignored. AI without a player in range drives at its normal speed")]
    public float MaxRangeMeters { get; set; } = 600;

    [YamlMember(Description = "Only blend towards player speed when the player is faster than the AI's normal speed")]
    public bool OnlyBlendUpwards { get; set; } = true;

    [YamlMember(Description = "Ignore players driving in the opposite direction of the AI car")]
    public bool IgnoreOncomingPlayers { get; set; } = true;

    [YamlMember(Description = "Lower limit for the adjusted AI cruise speed (km/h)")]
    public float MinSpeedKph { get; set; } = 30;

    [YamlMember(Description = "Upper limit for the adjusted AI cruise speed (km/h). The AI car's own top speed also applies")]
    public float MaxSpeedKph { get; set; } = 300;

    [YamlMember(Description = "Maximum change of the cruise speed per second (km/h). Prevents sudden jumps")]
    public float MaxChangeKphPerSecond { get; set; } = 25;

    [YamlMember(Description = "Update interval in milliseconds")]
    public int UpdateIntervalMs { get; set; } = 50;

    [YamlMember(Description = "Brake in time for corners with a correct braking curve. AssettoServer 0.0.54 brakes too late and carries almost full speed into corners")]
    public bool RealisticCornerBraking { get; set; } = true;

    [YamlMember(Description = "Part of the corner braking deceleration that is used for planning (0.3-1). Lower = brakes earlier")]
    public float CornerBrakeSafety { get; set; } = 0.85f;

    [YamlMember(Description = "Use the track's Kunos AI hints (data/ai_hints.ini, converted by the wrapper to rubberband_hints.txt): slower corners in HINT sections, no lane changes towards the dangerous side in DANGER zones")]
    public bool UseTrackHints { get; set; } = true;

    [YamlMember(Description = "Lane changes slide over gradually instead of jumping, and the car turns into the new lane")]
    public bool SmoothLaneChanges { get; set; } = true;

    [YamlMember(Description = "Duration of one lane change up to 100 km/h (seconds, one lane at a time). Defaults follow AssettoCorsaRealisticTrackday")]
    public float LaneChangeSeconds { get; set; } = 3.2f;

    [YamlMember(Description = "Duration of one lane change between 100 and 200 km/h (seconds)")]
    public float LaneChangeSeconds100 { get; set; } = 4f;

    [YamlMember(Description = "Duration of one lane change between 200 and 300 km/h (seconds)")]
    public float LaneChangeSeconds200 { get; set; } = 12.8f;

    [YamlMember(Description = "Duration of one lane change above 300 km/h (seconds)")]
    public float LaneChangeSeconds300 { get; set; } = 32f;

    [YamlMember(Description = "Free lateral position: AI can drive beside its lane (aside for a blue flag, away from a car beside it), smoothly and inside the track edges (rubberband_track.txt from the wrapper)")]
    public bool FreeLateral { get; set; } = true;

    [YamlMember(Description = "How far the AI moves aside for a faster player with the free lateral position (meters)")]
    public float YieldOffsetMeters { get; set; } = 2f;

    [YamlMember(Description = "Minimum distance from the center of the car to the track edge for the free lateral position (meters)")]
    public float LateralEdgeMarginMeters { get; set; } = 1.4f;

    [YamlMember(Description = "AI extend (experimental feature set, off = the normal plugin): track space obstacles and passing with a sideways move, anti rear-end rule, following distance, spawning at player speed, a state model, overtaking rules, mistakes with recovery, driver types, skill based rubberband and a debug overlay. Needs FreeLateral for the sideways moves")]
    public bool AiExtend { get; set; } = false;

    [YamlMember(Description = "AI extend: a car more than this far beside us (meters, sideways in the lane) is not an obstacle")]
    public float ObstacleSideClearanceMeters { get; set; } = 2.2f;

    [YamlMember(Description = "AI extend: brake at once to the speed of a car ahead in our line when closing faster than RearEndClosingKph within RearEndDistanceMeters")]
    public bool AntiRearEnd { get; set; } = true;

    [YamlMember(Description = "AI extend: closing speed (km/h) that triggers the anti rear-end rule")]
    public float RearEndClosingKph { get; set; } = 15f;

    [YamlMember(Description = "AI extend: distance (meters, bumper to bumper) within which the anti rear-end rule acts")]
    public float RearEndDistanceMeters { get; set; } = 20f;

    [YamlMember(Description = "AI extend: following distance behind a car in our line (seconds, shorter for aggressive drivers)")]
    public float FollowSeconds { get; set; } = 0.5f;

    [YamlMember(Description = "AI extend: a freshly spawned AI drives at 95-100% of the nearest player's speed for SpawnMatchSeconds")]
    public bool SpawnAtPlayerSpeed { get; set; } = true;

    [YamlMember(Description = "AI extend: how long a spawned AI matches the player's speed (seconds)")]
    public float SpawnMatchSeconds { get; set; } = 6f;

    [YamlMember(Description = "AI extend: no rubberband slowdown for an AI ahead of a player within this distance (meters, 0 = off)")]
    public float NoSlowdownMeters { get; set; } = 150f;

    [YamlMember(Description = "AI extend: an AI ahead of a player within 300 m never drives slower than the player's speed minus this (km/h) on a straight")]
    public float MaxApproachKph { get; set; } = 20f;

    [YamlMember(Description = "AI extend: only finish a pass on the inside with overlap (nose at least level with the other car's mirror before turn-in), else back off")]
    public bool RequireOverlap { get; set; } = true;

    [YamlMember(Description = "AI extend: extra speed while passing beside a car (percent)")]
    public float SideAttackBoostPercent { get; set; } = 5f;

    [YamlMember(Description = "AI extend: players also count as obstacles in track space (along and beside the lane) while passing")]
    public bool PlayersInTrackSpace { get; set; } = true;

    [YamlMember(Description = "AI extend: no sideways moves or defending once the braking zone has started, and leave a car width when moving back")]
    public bool NoMoveUnderBraking { get; set; } = true;

    [YamlMember(Description = "AI extend: line discipline (0-100). 100 = stay on the ideal line and only move aside to pass, defend or avoid, then back quickly; 0 = the normal preferred lane behaviour")]
    public float LineDisciplinePercent { get; set; } = 100f;

    [YamlMember(Description = "AI extend: after a braking mistake the AI runs wide (inside the track edges) and exits the corner slower, then returns to the line")]
    public bool MistakeRecovery { get; set; } = true;

    [YamlMember(Description = "AI extend: driver types at spawn (late braker, smooth, careful, aggressive) as fixed combinations of braking point, corner margin, aggression and mistake chance")]
    public bool DriverTypes { get; set; } = true;

    [YamlMember(Description = "AI extend: rubberband through skill: first corner speed and braking (a few percent), only then top speed; full effect at 150 m")]
    public bool SkillRubberband { get; set; } = true;

    [YamlMember(Description = "AI extend: how visible the skill rubberband is, 0 = subtle (3%) to 1 = strong (5%) on corners and braking")]
    public float RubberbandVisibility { get; set; } = 0.5f;

    [YamlMember(Description = "AI extend: Lua debug overlay for CSP clients, shows the state of every AI car above it (needs EnableClientMessages)")]
    public bool DebugOverlay { get; set; } = false;

    [YamlMember(Description = "AI extend: race director, the AI agrees who attacks and who defends (one attacker per car, a limit per group, only the attacked car defends)")]
    public bool DirectorEnabled { get; set; } = true;

    [YamlMember(Description = "AI extend: how many AI in one group may attack at the same time")]
    public int DirectorMaxAttackersPerGroup { get; set; } = 1;

    [YamlMember(Description = "AI extend: cars within this gap (seconds) drive as a group")]
    public float DirectorGroupGapSeconds { get; set; } = 1.5f;

    [YamlMember(Description = "AI extend: how many AI may push behind the same player at once, the rest follows calmly")]
    public int DirectorPressureCars { get; set; } = 2;

    [YamlMember(Description = "AI extend: how strongly an AI group without a player close by stays together (percent speed for a straggler, the same less for the head)")]
    public float DirectorCohesionPercent { get; set; } = 2f;

    [YamlMember(Description = "AI extend: learn per track where overtaking works (bins of 10 m, decided per corner), stored in rubberband_learned with PersistLearning")]
    public bool LearnOvertakeSpots { get; set; } = true;

    [YamlMember(Description = "AI extend: how much the learned overtake spots weigh in the attack decision (percent)")]
    public float OvertakeSpotInfluencePercent { get; set; } = 50f;

    [YamlMember(Description = "AI extend: how often the AI still tries a spot that scored badly (percent)")]
    public float OvertakeExplorePercent { get; set; } = 15f;

    [YamlMember(Description = "AI extend: write every pass and failed attack to the server log right away")]
    public bool DirectorEventLog { get; set; } = false;

    [YamlMember(Description = "AI uses its turn signals while changing lanes (needs SmoothLaneChanges)")]
    public bool Indicators { get; set; } = true;

    [YamlMember(Description = "Keep AI cars apart where lanes run close together (narrow track, converging lines): the car behind drops back instead of driving into the other")]
    public bool AiSeparation { get; set; } = true;

    [YamlMember(Description = "Minimum distance between the centers of two AI cars side by side (meters)")]
    public float AiSideGapMeters { get; set; } = 2.4f;

    [YamlMember(Description = "Learn the speed players reach on each part of the track (while on track) and never let the AI go faster there than that, times the difficulty")]
    public bool LearnFromPlayers { get; set; } = true;

    [YamlMember(Description = "Extra room on top of the learned player speed (percent)")]
    public float LearnedSpeedHeadroomPercent { get; set; } = 3;

    [YamlMember(Description = "Only learn when the player is within this distance of an AI line (meters): on track, not cutting")]
    public float LearnMaxDistanceMeters { get; set; } = 3;

    [YamlMember(Description = "Where players (scaled to the AI car's grip) take a corner faster than the AI's physics allow, the AI may follow them (raises AiCorneringSpeedFactor per slot just for that corner)")]
    public bool LearnedCornerBoost { get; set; } = true;

    [YamlMember(Description = "Maximum corner speed above the AI's own physics through the learned corner boost (percent)")]
    public float LearnedCornerBoostMaxPercent { get; set; } = 20;

    [YamlMember(Description = "Save what the AI learned per track and car in rubberband_learned/ next to the server, and load it at the next start")]
    public bool PersistLearning { get; set; } = true;

    [YamlMember(Description = "Watch for players next to and diagonally in front of the AI (wider than AssettoServer's own ~14 degree cone) and brake for them")]
    public bool PlayerAwareness { get; set; } = true;

    [YamlMember(Description = "Half width of the awareness zone left/right of the AI car (meters)")]
    public float AwarenessWidthMeters { get; set; } = 3.5f;

    [YamlMember(Description = "How far ahead the awareness zone looks, in seconds of closing speed (plus braking distance)")]
    public float AwarenessLookaheadSeconds { get; set; } = 1.5f;

    [YamlMember(Description = "EXPERIMENTAL: AI blocked behind a slower AI jumps to a free adjacent lane (needs extra lanes)")]
    public bool SmartOvertaking { get; set; } = false;

    [YamlMember(Description = "Smart overtaking also attacks players (only when the AI is clearly faster and the other lane is free)")]
    public bool OvertakePlayers { get; set; } = true;

    [YamlMember(Description = "Hard and above: with a faster car right behind, the AI moves once to the inside before the corner (no zigzag, never into the attacker)")]
    public bool Defending { get; set; } = true;

    [YamlMember(Description = "Defending against players, 0..100 %: 0 = never, 50 = now and then, 100 = every corner, early and firmly to the inside")]
    public float DefendPlayersPercent { get; set; } = 60;

    [YamlMember(Description = "Defending against other AI cars, 0..100 %: chance per corner. Lower than against players keeps the AI racing each other without constant weaving")]
    public float DefendAiPercent { get; set; } = 25;

    [YamlMember(Description = "Yellow flag: a car standing on track ahead means no overtaking or lane changes within 350 m, and lifting within 150 m")]
    public bool YellowFlags { get; set; } = true;

    [YamlMember(Description = "Minimum seconds between two lane changes of the same AI car")]
    public float OvertakeCooldownSeconds { get; set; } = 6;

    [YamlMember(Description = "Free space needed around the target lane position (meters)")]
    public float OvertakeClearanceMeters { get; set; } = 18;

    [YamlMember(Description = "EXPERIMENTAL: extra speed when close behind another car on a straight")]
    public bool Slipstream { get; set; } = false;

    [YamlMember(Description = "Slipstream speed bonus in percent")]
    public float SlipstreamBoostPercent { get; set; } = 6;

    [YamlMember(Description = "Slipstream works up to this distance behind the car ahead (meters)")]
    public float SlipstreamDistanceMeters { get; set; } = 30;

    [YamlMember(Description = "EXPERIMENTAL: AI occasionally makes a mistake (brake or traction, see below) and loses time. Chance depends on difficulty and the driver's caution")]
    public bool Mistakes { get; set; } = false;

    [YamlMember(Description = "Multiplier on the mistake chance of the difficulty (1 = normal)")]
    public float MistakeFrequency { get; set; } = 1;

    [YamlMember(Description = "Brake mistakes: missed braking point just before a corner (sharp speed drop). Needs Mistakes")]
    public bool BrakeMistakes { get; set; } = true;

    [YamlMember(Description = "Traction mistakes: wheelspin when accelerating out of a corner (slower acceleration for a moment). Needs Mistakes")]
    public bool TractionMistakes { get; set; } = true;

    [YamlMember(Description = "Spline points with a radius below this count as a corner for mistakes and slipstream (meters)")]
    public float CornerRadiusMeters { get; set; } = 90;

    [YamlMember(Description = "Personality spread per AI driver (skill, aggression, caution) around the difficulty. 0 = all drivers equal, 1 = large differences")]
    public float PersonalitySpread { get; set; } = 0.3f;

    [YamlMember(Description = "Multiplier on the aggression of the difficulty. Aggressive drivers brake less for players, hold back later and overtake more often. 0 = very calm, 1 = normal, 2 = very aggressive")]
    public float AggressionMultiplier { get; set; } = 1;

    [YamlMember(Description = "Sharpness on top of every difficulty level, -50..100 %. Raises pace, catch-up boost, corner speed, braking and aggression; fewer mistakes. 0 = the level as is")]
    public float IntensityPercent { get; set; } = 0;

    [YamlMember(Description = "Chase: an AI car that a player has just overtaken pushes to stay with him (more boost, later braking, faster corners, eager attacks) to put pressure on and force a mistake")]
    public bool ChasePlayers { get; set; } = true;

    [YamlMember(Description = "Chase: how long the AI keeps pushing after being passed, extended while it stays within ChaseGapMeters")]
    public float ChaseSeconds { get; set; } = 30;

    [YamlMember(Description = "Chase: extra catch-up boost in percent on top of the difficulty")]
    public float ChaseBoostPercent { get; set; } = 20;

    [YamlMember(Description = "Chase: extra corner speed in percent while chasing")]
    public float ChaseCornerPercent { get; set; } = 6;

    [YamlMember(Description = "Chase: give up when the player is further ahead than this")]
    public float ChaseGapMeters { get; set; } = 150;

    [YamlMember(Description = "Blue flag: AI with a faster player close behind slows down and, with extra lanes, moves to a free adjacent lane")]
    public bool Yielding { get; set; } = false;

    [YamlMember(Description = "Yield to players up to this distance behind the AI car (meters)")]
    public float YieldDistanceMeters { get; set; } = 50;

    [YamlMember(Description = "Only yield when the player is at least this much faster than the AI (km/h). 0 = always yield to faster players behind")]
    public float YieldSpeedDifferenceKph { get; set; } = 0;

    [YamlMember(Description = "Slow down by this much during the whole yield (percent of its target speed, before aggression). 0 = only the close-range limit below")]
    public float YieldSlowdownPercent { get; set; } = 0;

    [YamlMember(Description = "When the player is this close (meters), the AI lifts: never faster than YieldCloseSpeedFactor x the player's speed. 0 = off")]
    public float YieldCloseMeters { get; set; } = 10;

    [YamlMember(Description = "Speed limit at close range as a factor of the player's speed")]
    public float YieldCloseSpeedFactor { get; set; } = 0.7f;

    [YamlMember(Description = "The close-range limit never goes below this speed (km/h)")]
    public float YieldMinSpeedKph { get; set; } = 60;

    [YamlMember(Description = "Keep yielding until the player is this far past the AI's nose (meters)")]
    public float YieldClearAheadMeters { get; set; } = 10;

    [YamlMember(Description = "While yielding, move to a free adjacent lane away from the player (needs extra lanes)")]
    public bool YieldLaneChange { get; set; } = true;

    [YamlMember(Description = "Which way the AI moves over for a faster player: Optimal (inside of the next corner, you keep the ideal line), Left, Right or AwayFromPlayer")]
    public YieldSide YieldSide { get; set; } = YieldSide.Optimal;

    [YamlMember(Description = "With YieldSide Optimal: the first corner within this distance decides the side (meters). No corner = away from the player")]
    public float YieldCornerLookaheadMeters { get; set; } = 500;

    [YamlMember(Description = "EXPERIMENTAL: every AI driver gets a preferred lane (base line or one of the extra lanes) and returns to it when free (needs extra lanes)")]
    public bool PreferredLanes { get; set; } = false;

    [YamlMember(Description = "Wait this long after a lane change before returning to the preferred lane (seconds)")]
    public float ReturnToLaneSeconds { get; set; } = 8;

    [YamlMember(Description = "Set by the wrapper, informational: spawn distance in front of players (meters)")]
    public float SpawnDistanceMeters { get; set; } = 0;

    [YamlMember(Description = "Set by the wrapper, informational: number of generated extra lanes")]
    public int ExtraLanes { get; set; } = 0;

    [YamlMember(Description = "Set by the wrapper, informational: distance between lanes (meters)")]
    public float LaneSpacingMeters { get; set; } = 3;

    [YamlMember(Description = "Write a summary line to the log every N seconds. 0 = off")]
    public int LogIntervalSeconds { get; set; } = 10;

    [YamlMember(Description = "Names for the AI cars, given out in entry list order (repeated when there are more cars). Empty = AssettoServer's '<NamePrefix> <SessionId>'")]
    public List<string> AiNames { get; set; } = new();

    [YamlMember(Description = "Performance data per car model. Filled in by the wrapper from ui_car.json; unknown cars count as average")]
    public List<CarPerformance> Cars { get; set; } = new();
}

public class RubberbandConfigurationValidator : AbstractValidator<RubberbandConfiguration>
{
    public RubberbandConfigurationValidator()
    {
        RuleFor(c => c.Strength).InclusiveBetween(0, 5);
        RuleFor(c => c.CarPerformanceWeight).InclusiveBetween(0, 2);
        RuleFor(c => c.CustomSkillPercent).InclusiveBetween(50, 200);
        RuleFor(c => c.MaxBoostPercent).InclusiveBetween(0, 200);
        RuleFor(c => c.MaxSlowdownPercent).InclusiveBetween(0, 90);
        RuleFor(c => c.PlayerSpeedBlend).InclusiveBetween(0, 1);
        RuleFor(c => c.CustomCorneringMultiplier).InclusiveBetween(0.5f, 2);
        RuleFor(c => c.CustomAccelerationMultiplier).InclusiveBetween(0.3f, 3);
        RuleFor(c => c.CustomBrakingMultiplier).InclusiveBetween(0.3f, 3);
        RuleFor(c => c.DeadzoneMeters).GreaterThanOrEqualTo(0);
        RuleFor(c => c.FullEffectDistanceMeters).GreaterThan(c => c.DeadzoneMeters);
        RuleFor(c => c.MaxRangeMeters).GreaterThan(0);
        RuleFor(c => c.MinSpeedKph).GreaterThanOrEqualTo(0);
        RuleFor(c => c.MaxSpeedKph).GreaterThan(c => c.MinSpeedKph);
        RuleFor(c => c.MaxChangeKphPerSecond).GreaterThan(0);
        RuleFor(c => c.UpdateIntervalMs).InclusiveBetween(20, 1000);
        RuleFor(c => c.LogIntervalSeconds).GreaterThanOrEqualTo(0);
        RuleFor(c => c.AwarenessWidthMeters).InclusiveBetween(1, 10);
        RuleFor(c => c.AwarenessLookaheadSeconds).InclusiveBetween(0, 5);
        RuleFor(c => c.OvertakeCooldownSeconds).GreaterThanOrEqualTo(1);
        RuleFor(c => c.OvertakeClearanceMeters).InclusiveBetween(5, 100);
        RuleFor(c => c.SlipstreamBoostPercent).InclusiveBetween(0, 30);
        RuleFor(c => c.SlipstreamDistanceMeters).InclusiveBetween(5, 100);
        RuleFor(c => c.MistakeFrequency).InclusiveBetween(0, 10);
        RuleFor(c => c.CornerRadiusMeters).InclusiveBetween(20, 300);
        RuleFor(c => c.PersonalitySpread).InclusiveBetween(0, 1);
        RuleFor(c => c.AggressionMultiplier).InclusiveBetween(0, 2);
        RuleFor(c => c.IntensityPercent).InclusiveBetween(-50, 100);
        RuleFor(c => c.DefendPlayersPercent).InclusiveBetween(0, 100);
        RuleFor(c => c.DefendAiPercent).InclusiveBetween(0, 100);
        RuleFor(c => c.ChaseSeconds).InclusiveBetween(5, 120);
        RuleFor(c => c.ChaseBoostPercent).InclusiveBetween(0, 50);
        RuleFor(c => c.ChaseCornerPercent).InclusiveBetween(0, 15);
        RuleFor(c => c.ChaseGapMeters).InclusiveBetween(30, 400);
        RuleFor(c => c.YieldDistanceMeters).InclusiveBetween(10, 300);
        RuleFor(c => c.YieldSpeedDifferenceKph).InclusiveBetween(0, 50);
        RuleFor(c => c.YieldSlowdownPercent).InclusiveBetween(0, 60);
        RuleFor(c => c.ReturnToLaneSeconds).InclusiveBetween(2, 60);
        RuleFor(c => c.LaneChangeSeconds).InclusiveBetween(0.5f, 60);
        RuleFor(c => c.LaneChangeSeconds100).InclusiveBetween(0.5f, 60);
        RuleFor(c => c.LaneChangeSeconds200).InclusiveBetween(0.5f, 60);
        RuleFor(c => c.LaneChangeSeconds300).InclusiveBetween(0.5f, 60);
        RuleFor(c => c.YieldCloseMeters).InclusiveBetween(0, 100);
        RuleFor(c => c.YieldCloseSpeedFactor).InclusiveBetween(0.3f, 1);
        RuleFor(c => c.YieldMinSpeedKph).InclusiveBetween(0, 200);
        RuleFor(c => c.YieldClearAheadMeters).InclusiveBetween(0, 50);
        RuleFor(c => c.AiSideGapMeters).InclusiveBetween(1.5f, 4);
        RuleFor(c => c.ObstacleSideClearanceMeters).InclusiveBetween(1.8f, 4);
        RuleFor(c => c.RearEndClosingKph).InclusiveBetween(5, 60);
        RuleFor(c => c.RearEndDistanceMeters).InclusiveBetween(5, 60);
        RuleFor(c => c.FollowSeconds).InclusiveBetween(0.3f, 1);
        RuleFor(c => c.SpawnMatchSeconds).InclusiveBetween(0, 20);
        RuleFor(c => c.NoSlowdownMeters).InclusiveBetween(0, 300);
        RuleFor(c => c.MaxApproachKph).InclusiveBetween(5, 60);
        RuleFor(c => c.SideAttackBoostPercent).InclusiveBetween(0, 15);
        RuleFor(c => c.LineDisciplinePercent).InclusiveBetween(0, 100);
        RuleFor(c => c.RubberbandVisibility).InclusiveBetween(0, 1);
        RuleFor(c => c.DirectorMaxAttackersPerGroup).InclusiveBetween(1, 3);
        RuleFor(c => c.DirectorGroupGapSeconds).InclusiveBetween(0.5f, 3);
        RuleFor(c => c.DirectorPressureCars).InclusiveBetween(0, 5);
        RuleFor(c => c.DirectorCohesionPercent).InclusiveBetween(0, 5);
        RuleFor(c => c.OvertakeSpotInfluencePercent).InclusiveBetween(0, 100);
        RuleFor(c => c.OvertakeExplorePercent).InclusiveBetween(0, 50);
        RuleFor(c => c.CornerBrakeSafety).InclusiveBetween(0.3f, 1);
        RuleFor(c => c.LearnedCornerBoostMaxPercent).InclusiveBetween(0, 50);
        RuleForEach(c => c.Cars).ChildRules(car =>
        {
            car.RuleFor(x => x.Model).NotEmpty();
            car.RuleFor(x => x.PowerHp).GreaterThanOrEqualTo(0);
            car.RuleFor(x => x.WeightKg).GreaterThanOrEqualTo(0);
            car.RuleFor(x => x.GripFactor).InclusiveBetween(0.5f, 2f);
            car.RuleFor(x => x.AggressionOffset).InclusiveBetween(-0.5f, 0.5f);
            car.RuleFor(x => x.CautionOffset).InclusiveBetween(-0.5f, 0.5f);
            car.RuleFor(x => x.SkillOffsetPercent).InclusiveBetween(-10f, 10f);
        });
    }
}
