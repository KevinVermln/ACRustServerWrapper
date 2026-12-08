namespace RubberbandPlugin;

/// <summary>Resolved settings for one difficulty level. Keep in sync with assetto_gui_wrapper/src/rubberband.rs.</summary>
public sealed record DifficultyProfile(
    string Name,
    float Skill,             // AI pace relative to the player in an equal car
    float BoostPercent,      // AI behind the player
    float SlowdownPercent,   // AI ahead of the player
    float PlayerSpeedBlend,  // how much the AI follows the player's speed
    float Cornering,         // multiplier on AiCorneringSpeedFactor
    float Acceleration,      // multiplier on AiAcceleration
    float Braking,           // multiplier on AiDeceleration
    float MistakesPerMinute, // mistake rate per AI car (when Mistakes is on); per corner: rate / 10 per mistake type
    float Aggression,        // personality centre 0..1 (before AggressionMultiplier)
    float Caution)           // personality centre 0..1
{
    public static DifficultyProfile From(RubberbandConfiguration c) => Sharpen(c.Difficulty switch
    {
        //                         skill  boost slow  blend corner accel brake mistakes aggr  caution
        AiDifficulty.Easy =>       new("Easy",       0.92f, 15, 35, 0.45f, 0.96f, 0.95f, 0.95f, 1.00f, 0.38f, 0.70f),
        AiDifficulty.Medium =>     new("Medium",     1.00f, 25, 20, 0.65f, 1.04f, 1.06f, 1.06f, 0.45f, 0.55f, 0.55f),
        AiDifficulty.Hard =>       new("Hard",       1.05f, 40, 10, 0.80f, 1.09f, 1.15f, 1.15f, 0.25f, 0.70f, 0.45f),
        AiDifficulty.Expert =>     new("Expert",     1.09f, 50,  5, 0.90f, 1.14f, 1.25f, 1.25f, 0.12f, 0.78f, 0.38f),
        AiDifficulty.Impossible => new("Impossible", 1.20f, 70,  0, 1.00f, 1.28f, 1.45f, 1.45f, 0.00f, 0.90f, 0.28f),
        _ => new("Custom", c.CustomSkillPercent / 100f, c.MaxBoostPercent, c.MaxSlowdownPercent, c.PlayerSpeedBlend,
            c.CustomCorneringMultiplier, c.CustomAccelerationMultiplier, c.CustomBrakingMultiplier, 0.50f, 0.50f, 0.50f)
    }, c.IntensityPercent / 100f);

    /// <summary>
    /// Sharpness on top of any level (s = -0.5..1): faster, more catch-up, later braking, more aggressive, fewer mistakes.
    /// s = 1 is roughly one level up. Keep in sync with assetto_gui_wrapper/src/rubberband.rs.
    /// </summary>
    private static DifficultyProfile Sharpen(DifficultyProfile p, float s)
    {
        s = Math.Clamp(s, -0.5f, 1f);
        if (s == 0) return p;
        return p with
        {
            Name = $"{p.Name} {s * 100:+0;-0}%",
            Skill = p.Skill * (1 + 0.05f * s),
            BoostPercent = MathF.Max(0, p.BoostPercent + 15 * s),
            SlowdownPercent = MathF.Max(0, p.SlowdownPercent * (1 - 0.5f * s)),
            Cornering = p.Cornering * (1 + 0.05f * s),
            Acceleration = p.Acceleration * (1 + 0.10f * s),
            Braking = p.Braking * (1 + 0.10f * s),
            MistakesPerMinute = MathF.Max(0, p.MistakesPerMinute * (1 - 0.6f * s)),
            Aggression = Math.Clamp(p.Aggression + 0.15f * s, 0f, 1f),
            Caution = Math.Clamp(p.Caution - 0.08f * s, 0f, 1f),
        };
    }
}

/// <summary>
/// Character of one AI driver, rolled at every (re)spawn. 0.5 aggression/caution = neutral (no change).
/// </summary>
public readonly record struct Personality(float Skill, float Aggression, float Caution)
{
    public static Personality Neutral => new(1, 0.5f, 0.5f);

    /// <param name="car">Character of the car model (category default or per-model override from the wrapper), may be null.</param>
    public static Personality Roll(Random rnd, DifficultyProfile p, float spread, float aggressionMultiplier, CarPerformance? car = null)
    {
        // triangular distribution in [-1, 1]: most drivers near the centre, a few outliers
        float Tri() => rnd.NextSingle() + rnd.NextSingle() - 1f;
        float aggr = car?.AggressionOffset ?? 0, caution = car?.CautionOffset ?? 0, skill = (car?.SkillOffsetPercent ?? 0) / 100f;
        return new Personality(
            (1f + skill) * (1f + spread * 0.06f * Tri()),
            Math.Clamp((p.Aggression + aggr) * aggressionMultiplier + spread * 0.35f * Tri(), 0f, 1f),
            Math.Clamp(p.Caution + caution + spread * 0.35f * Tri(), 0f, 1f));
    }

    /// <summary>1 at neutral aggression, towards 0.7 (aggressive) or 1.3 (calm). Used for slowdown and cooldowns.</summary>
    public float Calmness => 1.3f - 0.6f * Aggression;

    /// <summary>1 at neutral caution, 0.8 (reckless) .. 1.2 (careful). Used for awareness width/lookahead.</summary>
    public float Awareness => 0.8f + 0.4f * Caution;

    /// <summary>Mistake chance multiplier: careful and skilled drivers make fewer mistakes.</summary>
    public float MistakeFactor => (1.5f - Caution) * Math.Clamp(2f - Skill, 0.7f, 1.3f);
}

/// <summary>Performance numbers of one car model, derived from power, weight and grip.</summary>
public sealed class CarStats
{
    /// <summary>Reference car (~MX5 Cup: 160 hp / 908 kg) reaches ~200 km/h.</summary>
    private const float RefPowerToWeight = 0.176f;
    private const float RefTopSpeedKph = 200f;

    public float PowerToWeight { get; }   // hp per kg
    public float Grip { get; }
    public float TopSpeedMs { get; }
    public bool Known { get; }

    public CarStats(float powerToWeight, float grip, float topSpeedKph, bool known)
    {
        PowerToWeight = Math.Clamp(powerToWeight, 0.03f, 1.5f);
        Grip = Math.Clamp(grip, 0.5f, 2f);
        // Top speed is drag limited: v ~ (P/m)^(1/3). Use the spec value when given.
        float est = RefTopSpeedKph * MathF.Pow(PowerToWeight / RefPowerToWeight, 1f / 3f);
        TopSpeedMs = (topSpeedKph > 0 ? topSpeedKph : est) / 3.6f;
        Known = known;
    }

    public static CarStats FromConfig(CarPerformance p)
    {
        bool known = p.PowerHp > 0 && p.WeightKg > 0;
        float pw = known ? p.PowerHp / p.WeightKg : RefPowerToWeight;
        return new CarStats(pw, p.GripFactor <= 0 ? 1f : p.GripFactor, p.TopSpeedKph, known);
    }

    /// <summary>
    /// Pace ratio of car a versus car b. Straight-line pace scales roughly with the cube root of
    /// power-to-weight, corner speed with the square root of grip.
    /// </summary>
    public static float PaceRatio(CarStats a, CarStats b, float weight)
    {
        float r = MathF.Pow(a.PowerToWeight / b.PowerToWeight, 1f / 3f) * MathF.Sqrt(a.Grip / b.Grip);
        r = MathF.Pow(r, weight);
        return Math.Clamp(r, 0.6f, 1.7f);
    }
}
