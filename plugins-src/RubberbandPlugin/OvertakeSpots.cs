using System.IO;
using System.Numerics;
using AssettoServer.Server.Ai.Splines;
using Serilog;

namespace RubberbandPlugin;

/// <summary>
/// AI extend: learning overtake spots per track.
///
/// - Stored in bins of 10 m along the base lane, per real side (left/right): attempts and successes.
/// - Decided per overtake zone: the straight plus braking zone before a corner, up to its apex (corners from the spline
///   radius, corners less than 30 m apart merged). Bins in the last 120 m before the corner entry weigh double.
/// - Attempt: an attack claim, in the bin where it starts. Success: a pass found in the race order, counted in the bin
///   where the attack started. Players' passes count as attempt + success (they show where it works).
/// - Score per zone and side: (successes + 1) / (attempts + 2), neutral with little data.
/// - Use: a bad zone (score below 0.5) is skipped with a chance up to OvertakeSpotInfluencePercent (not by aggressive
///   drivers; OvertakeExplorePercent still tries), a good zone attacks from further back, and a side attack takes the
///   side with the best score once there are 5 attempts.
/// - File: rubberband_learned/&lt;track&gt;[-layout]/_overtakes.rbo (magic RBO1, world position + counters per bin),
///   mapped back with WorldToSpline on load, old counts weigh 0.98 per server start. Only with PersistLearning.
/// </summary>
public partial class Rubberband
{
    private const int SpotFileMagic = 0x314F4252; // "RBO1"
    private const float SpotBinMeters = 10f;
    private const string SpotFile = "_overtakes.rbo";

    private bool SpotsOn => Ext && _cfg.LearnOvertakeSpots;

    private int _spotBins;
    private Vector3[]? _spotPos;
    private float[]? _spotWeight;
    private int[]? _spotZoneOf;
    private (int First, int Last)[]? _spotZones; // bin range per zone (may wrap around the lap)
    private float[]? _spotAtt, _spotOk;           // [bin * 2 + side], side 0 = real left, 1 = real right
    private bool _spotDirty;
    private long _spotLastSave;
    private int _statExplore, _statSpotSkips;

    private void InitOvertakeSpots(AiSpline spline, int[] baseOf, int[] comp, int main, float[] sBase, int start, float len)
    {
        var pts = spline.Points;
        _spotBins = Math.Max(1, (int)MathF.Ceiling(len / SpotBinMeters));
        _spotPos = new Vector3[_spotBins];
        _spotWeight = new float[_spotBins];
        _spotZoneOf = new int[_spotBins];
        _spotAtt = new float[_spotBins * 2];
        _spotOk = new float[_spotBins * 2];

        // base lane in order of s
        var line = new List<int>();
        for (int id = start, guard = 0; guard < pts.Length; guard++)
        {
            line.Add(id);
            int nx = pts[id].NextId;
            if (nx < 0 || nx == start || comp[nx] != main) break;
            id = nx;
        }
        int bin = 0;
        foreach (int id in line)
            while (bin < _spotBins && sBase[id] >= bin * SpotBinMeters) _spotPos[bin++] = pts[id].Position;
        for (; bin < _spotBins; bin++) _spotPos[bin] = pts[line[^1]].Position;

        // corners on the base lane: (entry s, apex s), merged when less than 30 m apart
        float cornerR = _cfg.CornerRadiusMeters;
        var corners = new List<(float Entry, float Apex, float ApexR, float Exit)>();
        bool inCorner = false;
        foreach (int id in line)
        {
            float r = pts[id].Radius, s = sBase[id];
            if (r < cornerR)
            {
                if (!inCorner)
                {
                    if (corners.Count > 0 && s - corners[^1].Exit < 30f)
                    {
                        var c = corners[^1];
                        corners[^1] = (c.Entry, c.Apex, c.ApexR, s);
                    }
                    else corners.Add((s, s, r, s));
                    inCorner = true;
                }
                var last = corners[^1];
                corners[^1] = (last.Entry, r < last.ApexR ? s : last.Apex, MathF.Min(r, last.ApexR), s);
            }
            else inCorner = false;
        }
        // a corner running over the lap line: merge the last into the first
        if (_lapLength > 0 && corners.Count > 1 && corners[0].Entry < 1f && len - corners[^1].Exit < 30f)
        {
            var f = corners[0];
            var l = corners[^1];
            corners[0] = (l.Entry - len, f.ApexR <= l.ApexR ? f.Apex : l.Apex - len, MathF.Min(f.ApexR, l.ApexR), f.Exit);
            corners.RemoveAt(corners.Count - 1);
        }

        if (corners.Count == 0)
        {
            _spotZones = new[] { (0, _spotBins - 1) };
            Array.Fill(_spotWeight, 1f);
        }
        else
        {
            _spotZones = new (int, int)[corners.Count];
            for (int z = 0; z < corners.Count; z++)
            {
                float prevApex = z > 0 ? corners[z - 1].Apex : corners[^1].Apex - (_lapLength > 0 ? len : len + 1e6f);
                int first = BinOf(prevApex + SpotBinMeters / 2), last = BinOf(corners[z].Apex);
                _spotZones[z] = (first, last);
                for (int k = 0, b = first; k < _spotBins; k++, b = (b + 1) % _spotBins)
                {
                    float center = (b + 0.5f) * SpotBinMeters;
                    float toEntry = Wrap(corners[z].Entry - center);
                    _spotZoneOf[b] = z;
                    _spotWeight[b] = toEntry <= 120f ? 2f : 1f;
                    if (b == last) break;
                }
            }
        }
        if (_cfg.PersistLearning) LoadSpots(spline);
        Log.Information("RubberbandPlugin overtake spots: {Bins} bins of {Size} m, {Zones} zones, learning={Learn}",
            _spotBins, SpotBinMeters, _spotZones.Length, SpotsOn);

        int BinOf(float s) => Math.Clamp((int)MathF.Floor(Wrap(s) / SpotBinMeters), 0, _spotBins - 1);
        float Wrap(float s) => _lapLength > 0 ? ((s % len) + len) % len : s;
    }

    private int SpotBin(float s)
    {
        if (_spotBins == 0 || float.IsNaN(s)) return -1;
        if (_lapLength > 0) s = ((s % _lapLength) + _lapLength) % _lapLength;
        return Math.Clamp((int)MathF.Floor(s / SpotBinMeters), 0, _spotBins - 1);
    }

    private int SpotZone(int bin) => _spotZoneOf != null && bin >= 0 && bin < _spotBins ? _spotZoneOf[bin] : -1;

    private void SpotRecord(int bin, float realSide, bool attempt, bool success)
    {
        if (!SpotsOn || _spotAtt == null || bin < 0 || bin >= _spotBins) return;
        int i = bin * 2 + (realSide > 0 ? 1 : 0);
        if (attempt) _spotAtt[i] += 1;
        if (success) _spotOk![i] = MathF.Min(_spotOk[i] + 1, _spotAtt[i]);
        _spotDirty = true;
    }

    /// <summary>Weighted score of a zone for one side (0 left, 1 right) or both (-1), and the weighted attempts.</summary>
    private float ZoneScore(int zone, int side, out float attempts)
    {
        attempts = 0;
        if (_spotZones == null || zone < 0 || zone >= _spotZones.Length) return 0.5f;
        var (first, last) = _spotZones[zone];
        float ok = 0;
        for (int k = 0, b = first; k < _spotBins; k++, b = (b + 1) % _spotBins)
        {
            float w = _spotWeight![b];
            if (side != 1) { attempts += w * _spotAtt![b * 2]; ok += w * _spotOk![b * 2]; }
            if (side != 0) { attempts += w * _spotAtt![b * 2 + 1]; ok += w * _spotOk![b * 2 + 1]; }
            if (b == last) break;
        }
        return (ok + 1) / (attempts + 2);
    }

    /// <summary>Attack decision in this zone, rolled once per zone and driver (so the random parts are not rerolled every tick).</summary>
    private bool SpotAllows(Track track)
    {
        if (!SpotsOn || _spotZones == null) return true;
        int zone = SpotZone(SpotBin(track.OrderS));
        if (zone < 0) return true;
        if (zone == track.SpotZone) return track.SpotAllowed;
        track.SpotZone = zone;
        track.SpotAllowed = true;
        float score = ZoneScore(zone, -1, out float attempts);
        if (attempts < 3 || score >= 0.5f) return true;
        if (track.Type == DriverType.Aggressive || track.P.Aggression > 0.8f) return true;
        float influence = Math.Clamp(_cfg.OvertakeSpotInfluencePercent, 0f, 100f) / 100f;
        float skip = influence * (0.5f - score) / 0.5f;
        if (_random.NextSingle() >= skip) return true;
        if (_random.NextSingle() < Math.Clamp(_cfg.OvertakeExplorePercent, 0f, 50f) / 100f)
        {
            _statExplore++;
            return true;
        }
        _statSpotSkips++;
        track.SpotAllowed = false;
        return false;
    }

    /// <summary>Attack range factor: a good zone (score above 0.5, at least 3 attempts) attacks from up to 50% further back.</summary>
    private float SpotRangeMul(Track track)
    {
        if (!SpotsOn || _spotZones == null) return 1f;
        float score = ZoneScore(SpotZone(SpotBin(track.OrderS)), -1, out float attempts);
        if (attempts < 3 || score <= 0.5f) return 1f;
        float influence = Math.Clamp(_cfg.OvertakeSpotInfluencePercent, 0f, 100f) / 100f;
        return 1f + influence * (score - 0.5f);
    }

    /// <summary>Real side (+1 right, -1 left) with the best score in this zone, 0 with fewer than 5 attempts.</summary>
    private float SpotPreferredSide(Track track)
    {
        if (!SpotsOn || _spotZones == null) return 0;
        int zone = SpotZone(SpotBin(track.OrderS));
        float left = ZoneScore(zone, 0, out float nl), right = ZoneScore(zone, 1, out float nr);
        if (nl + nr < 5 || MathF.Abs(left - right) < 0.05f) return 0;
        return right > left ? 1 : -1;
    }

    private void UpdateOvertakeSpots(long now)
    {
        if (_spotDirty && _cfg.PersistLearning && now - _spotLastSave > LearnSaveIntervalMs) SaveSpots(now);
    }

    // ---------- file ----------

    private void SaveSpots(long now)
    {
        _spotLastSave = now;
        if (_spotAtt == null || _spotPos == null || !_spotDirty) return;
        try
        {
            string dir = LearnDirectory();
            Directory.CreateDirectory(dir);
            string path = Path.Combine(dir, SpotFile), tmp = path + ".tmp";
            int count = 0;
            for (int b = 0; b < _spotBins; b++) if (_spotAtt[b * 2] + _spotAtt[b * 2 + 1] > 0.01f) count++;
            using (var w = new BinaryWriter(File.Create(tmp)))
            {
                w.Write(SpotFileMagic);
                w.Write(count);
                for (int b = 0; b < _spotBins; b++)
                {
                    if (_spotAtt[b * 2] + _spotAtt[b * 2 + 1] <= 0.01f) continue;
                    var p = _spotPos[b];
                    w.Write(p.X); w.Write(p.Y); w.Write(p.Z);
                    w.Write(_spotAtt[b * 2]); w.Write(_spotOk![b * 2]);
                    w.Write(_spotAtt[b * 2 + 1]); w.Write(_spotOk[b * 2 + 1]);
                }
            }
            File.Move(tmp, path, true);
            _spotDirty = false;
        }
        catch (Exception ex)
        {
            Log.Warning(ex, "RubberbandPlugin: could not save overtake spots");
        }
    }

    private void LoadSpots(AiSpline spline)
    {
        try
        {
            string path = Path.Combine(LearnDirectory(), SpotFile);
            if (!File.Exists(path) || _sOf == null) return;
            using var r = new BinaryReader(File.OpenRead(path));
            if (r.ReadInt32() != SpotFileMagic) return;
            int count = r.ReadInt32(), loaded = 0;
            const float decay = 0.98f;
            for (int i = 0; i < count; i++)
            {
                var pos = new Vector3(r.ReadSingle(), r.ReadSingle(), r.ReadSingle());
                float al = r.ReadSingle(), ol = r.ReadSingle(), ar = r.ReadSingle(), okR = r.ReadSingle();
                int b = SpotBin(SOfPosition(pos)); // -1 = track changed here
                if (b < 0) continue;
                _spotAtt![b * 2] += al * decay; _spotOk![b * 2] += MathF.Min(ol, al) * decay;
                _spotAtt[b * 2 + 1] += ar * decay; _spotOk[b * 2 + 1] += MathF.Min(okR, ar) * decay;
                loaded++;
            }
            Log.Information("RubberbandPlugin overtake spots loaded from {Path}: {Loaded}/{Count} bins", path, loaded, count);
        }
        catch (Exception ex)
        {
            Log.Warning(ex, "RubberbandPlugin: could not load overtake spots");
        }
    }

    // ---------- stats ----------

    private string SpotStatsText()
    {
        if (_spotAtt == null || _spotZones == null) return "spots none";
        int bins = 0;
        float att = 0, ok = 0;
        for (int b = 0; b < _spotBins; b++)
        {
            float a = _spotAtt[b * 2] + _spotAtt[b * 2 + 1];
            if (a > 0.01f) bins++;
            att += a;
            ok += _spotOk![b * 2] + _spotOk[b * 2 + 1];
        }
        float sum = 0;
        int scored = 0;
        for (int z = 0; z < _spotZones.Length; z++)
        {
            float s = ZoneScore(z, -1, out float n);
            if (n >= 3) { sum += s; scored++; }
        }
        return $"spots learning={SpotsOn} zones={_spotZones.Length} bins={bins} attempts={att:F0} learned={ok:F0} scoredZones={scored} avgScore={(scored > 0 ? sum / scored : 0.5f):F2} explore={_statExplore} skips={_statSpotSkips}";
    }

    private void ResetSpotStats() => _statExplore = _statSpotSkips = 0;
}
