using System.Numerics;
using AssettoServer.Network.ClientMessages;
using AssettoServer.Server;
using AssettoServer.Server.Ai;
using Serilog;

namespace RubberbandPlugin;

/// <summary>
/// AI extend debug overlay: per AI car its state, driver type and target lateral offset, sent to CSP clients as a
/// Lua online event and drawn above the car by a client script registered with CSPServerScriptProvider (as
/// AssettoServer's own ai_debug.lua does). Needs EnableClientMessages in extra_cfg.yml.
/// </summary>
[OnlineEvent(Key = "rbExtendDebug")]
public class ExtendDebugPacket : OnlineEvent<ExtendDebugPacket>
{
    public const int Length = 20;

    [OnlineEventField(Size = Length)] public byte[] SessionIds = new byte[Length];
    [OnlineEventField(Size = Length)] public byte[] States = new byte[Length];
    [OnlineEventField(Size = Length)] public byte[] Types = new byte[Length];
    /// <summary>Target lateral offset in decimeters to the real right, +128.</summary>
    [OnlineEventField(Size = Length)] public byte[] Lateral = new byte[Length];
}

public partial class Rubberband
{
    private bool _overlayActive;
    private long _lastOverlaySend;
    private readonly Dictionary<EntryCar, (AiState Ai, float DistSq)> _overlayPick = new();

    private const string OverlayScript = """
        local packetLen = 20
        local stateNames = { [0] = "Rijden", "Volgen", "Druk zetten", "Aanvallen", "Verdedigen", "Opzij", "Herstellen" }
        local typeNames = { [0] = "", "late remmer", "soepel", "voorzichtig", "agressief" }
        local carsBySessionId = {}
        local info = {}

        for i = 0, sim.carsCount - 1 do
            local c = ac.getCar(i)
            if c then carsBySessionId[c.sessionID] = c end
        end

        ac.OnlineEvent({
            ac.StructItem.key("rbExtendDebug"),
            Lateral = ac.StructItem.array(ac.StructItem.byte(), packetLen),
            SessionIds = ac.StructItem.array(ac.StructItem.byte(), packetLen),
            States = ac.StructItem.array(ac.StructItem.byte(), packetLen),
            Types = ac.StructItem.array(ac.StructItem.byte(), packetLen),
        }, function (sender, message)
            for i = 0, packetLen - 1 do
                local sid = message.SessionIds[i]
                if sid ~= 255 then
                    info[sid] = { state = message.States[i], type = message.Types[i], lat = (message.Lateral[i] - 128) / 10, at = os.clock() }
                end
            end
        end)

        function script.draw3D()
            local now = os.clock()
            for sid, d in pairs(info) do
                local car = carsBySessionId[sid]
                if car and now - d.at < 2 and car.position:closerToThan(ac.getCameraPosition(), 250) then
                    local text = (stateNames[d.state] or "?")
                    if typeNames[d.type] and typeNames[d.type] ~= "" then text = text .. "\n" .. typeNames[d.type] end
                    if math.abs(d.lat) >= 0.2 then text = text .. string.format("\nzij %+.1f m", d.lat) end
                    render.debugText(car.position + vec3(0, 2.2, 0), text, rgbm.colors.white, 1.4, render.FontAlign.Center)
                end
            end
        end
        """;

    private void RegisterOverlay(CSPServerScriptProvider scripts)
    {
        if (!_cfg.AiExtend || !_cfg.DebugOverlay) return;
        try
        {
            scripts.AddScript(OverlayScript, "rubberband_extend_debug.lua");
            _overlayActive = true;
            Log.Information("RubberbandPlugin AI extend: debug overlay script registered{Warn}",
                _serverConfiguration.Extra.EnableClientMessages ? "" : " (EnableClientMessages is false: clients get the script but no data)");
        }
        catch (Exception ex)
        {
            Log.Warning(ex, "RubberbandPlugin AI extend: could not register the debug overlay script");
        }
    }

    /// <summary>Every 250 ms: per client, the state of the AI car closest to him in each AI slot (the one he sees).</summary>
    private void SendOverlay(long now)
    {
        if (!_overlayActive || !_serverConfiguration.Extra.EnableClientMessages || now - _lastOverlaySend < 250) return;
        _lastOverlaySend = now;
        foreach (var pl in _players)
        {
            var client = pl.Client;
            if (client == null) continue;
            _overlayPick.Clear();
            foreach (var ai in _allAi)
            {
                float sq = Vector3.DistanceSquared(ai.Status.Position, pl.Status.Position);
                if (!_overlayPick.TryGetValue(ai.EntryCar, out var cur) || sq < cur.DistSq) _overlayPick[ai.EntryCar] = (ai, sq);
            }
            var packet = NewOverlayPacket();
            int n = 0;
            foreach (var (car, pick) in _overlayPick)
            {
                if (!_tracks.TryGetValue(pick.Ai, out var t)) continue;
                packet.SessionIds[n] = car.SessionId;
                packet.States[n] = (byte)t.State;
                packet.Types[n] = (byte)t.Type;
                packet.Lateral[n] = (byte)Math.Clamp(128 + MathF.Round(-t.LateralTarget * 10), 0, 254); // real right +
                if (++n == ExtendDebugPacket.Length)
                {
                    client.SendPacket(packet);
                    packet = NewOverlayPacket();
                    n = 0;
                }
            }
            if (n > 0) client.SendPacket(packet);
        }
    }

    private static ExtendDebugPacket NewOverlayPacket()
    {
        var p = new ExtendDebugPacket();
        Array.Fill(p.SessionIds, (byte)255);
        return p;
    }
}
