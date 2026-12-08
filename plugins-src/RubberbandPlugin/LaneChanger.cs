using System.Numerics;
using System.Reflection;
using AssettoServer.Server.Ai;
using AssettoServer.Server.Ai.Splines;

namespace RubberbandPlugin;

/// <summary>
/// EXPERIMENTAL: moves an AiState to an adjacent lane (SplinePoint.LeftId/RightId) without respawning it.
/// Uses private members of AssettoServer 0.0.54's AiState:
/// - CurrentSplinePointId private setter (also updates AiSpline.SlowestAiStates Enter/Leave)
/// - _currentVecLength / _currentVecProgress, _junctionEvaluator.Clear(), CalculateTangents()
/// Must run on the server update thread (ACServer.Update), the same thread that calls AiState.Update().
/// Visually the car slides sideways by one lane width within one or two position updates.
/// </summary>
public sealed class LaneChanger
{
    private readonly Action<AiState, int>? _setPointId;
    private readonly FieldInfo? _vecLength;
    private readonly FieldInfo? _vecProgress;
    private readonly FieldInfo? _junctionEvaluator;
    private readonly MethodInfo? _junctionClear;
    private readonly MethodInfo? _calculateTangents;
    private readonly FieldInfo? _splineField;

    public bool Supported { get; }
    public string? MissingMember { get; }

    public LaneChanger()
    {
        const BindingFlags inst = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
        var t = typeof(AiState);
        var setter = t.GetProperty(nameof(AiState.CurrentSplinePointId), inst)?.GetSetMethod(true);
        if (setter != null) _setPointId = setter.CreateDelegate<Action<AiState, int>>();
        _vecLength = t.GetField("_currentVecLength", inst);
        _vecProgress = t.GetField("_currentVecProgress", inst);
        _junctionEvaluator = t.GetField("_junctionEvaluator", inst);
        _junctionClear = _junctionEvaluator?.FieldType.GetMethod("Clear", inst, Type.EmptyTypes);
        _calculateTangents = t.GetMethod("CalculateTangents", inst, Type.EmptyTypes);
        _splineField = t.GetField("_spline", inst);

        MissingMember = _setPointId == null ? "CurrentSplinePointId setter"
            : _vecLength == null ? "_currentVecLength"
            : _vecProgress == null ? "_currentVecProgress"
            : _junctionClear == null ? "_junctionEvaluator.Clear"
            : _calculateTangents == null ? "CalculateTangents"
            : _splineField == null ? "_spline"
            : null;
        Supported = MissingMember == null;
    }

    public AiSpline? SplineOf(AiState ai) => _splineField?.GetValue(ai) as AiSpline;

    /// <summary>Adjacent lane point ids in the same driving direction.</summary>
    public static void Neighbours(AiSpline spline, int pointId, List<int> result)
    {
        result.Clear();
        var points = spline.Points;
        if (pointId < 0 || pointId >= points.Length) return;
        var p = points[pointId];
        var ops = spline.Operations;
        if (p.LeftId >= 0 && ops.IsSameDirection(pointId, p.LeftId)) result.Add(p.LeftId);
        if (p.RightId >= 0 && ops.IsSameDirection(pointId, p.RightId)) result.Add(p.RightId);
    }

    public static Vector3 PositionOf(AiSpline spline, int pointId) => spline.Points[pointId].Position;

    /// <summary>Moves the AI to <paramref name="targetPointId"/>, keeping its progress along the segment.</summary>
    public bool TryMove(AiState ai, int targetPointId)
    {
        if (!Supported || !ai.Initialized) return false;
        var spline = SplineOf(ai);
        if (spline == null) return false;
        var points = spline.Points;
        if (targetPointId < 0 || targetPointId >= points.Length) return false;
        int next = points[targetPointId].NextId;
        if (next < 0 || points[next].NextId < 0) return false;

        float progress = (float)_vecProgress!.GetValue(ai)!;
        float length = Vector3.Distance(points[targetPointId].Position, points[next].Position);
        if (length < 0.01f) return false;

        _junctionClear!.Invoke(_junctionEvaluator!.GetValue(ai), null);
        _setPointId!(ai, targetPointId);
        _vecLength!.SetValue(ai, length);
        _vecProgress.SetValue(ai, Math.Min(progress, length * 0.99f));
        _calculateTangents!.Invoke(ai, null);
        return true;
    }
}
