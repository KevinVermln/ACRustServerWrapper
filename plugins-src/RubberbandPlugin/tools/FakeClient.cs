// Test-only: minimal Assetto Corsa client that connects to a local AssettoServer and drives along the AI spline,
// so AI traffic spawns and RubberbandPlugin has a player to react to. Not part of the plugin.
//
// Usage: dotnet FakeClient.dll <bundleDir> <serverDir> <port> <car> <phases>
//   phases: "kmh:seconds,kmh:seconds,..."  e.g. "130:60,40:60"
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Numerics;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using AssettoServer.Server.Ai.Splines;

static class FakeClient
{
    [StructLayout(LayoutKind.Sequential, Pack = 1)]
    struct PosUpdate
    {
        public byte PakSequenceId;
        public uint LastRemoteTimestamp;
        public Vector3 Position, Rotation, Velocity;
        public byte T0, T1, T2, T3, SteerAngle, WheelAngle;
        public ushort EngineRpm;
        public byte Gear;
        public uint StatusFlag;
        public short PerformanceDelta;
        public byte Gas;
        public float NormalizedPosition;
    }

    static string Dir = "";
    static float Lateral;
    static float StartFraction;
    static int ClientNo = 1;

    static int Main(string[] args)
    {
        var bundle = args[0];
        Dir = args[1];
        int port = int.Parse(args[2]);
        string car = args[3];
        var phases = args[4].Split(',').Select(p => p.Split(':')).Select(p => (kmh: float.Parse(p[0]), sec: float.Parse(p[1]))).ToList();
        // optional: lateral offset from the spline in meters (positive = right), e.g. driving the inside line
        Lateral = args.Length > 5 ? float.Parse(args[5], System.Globalization.CultureInfo.InvariantCulture) : 0;
        // optional: start position as fraction of the lap (0..1) and client number (own GUID and name)
        StartFraction = args.Length > 6 ? float.Parse(args[6], System.Globalization.CultureInfo.InvariantCulture) : 0;
        ClientNo = args.Length > 7 ? int.Parse(args[7]) : 1;

        AppDomain.CurrentDomain.AssemblyResolve += (s, e) =>
        {
            var p = Path.Combine(bundle, new AssemblyName(e.Name).Name + ".dll");
            return File.Exists(p) ? Assembly.LoadFrom(p) : null;
        };

        return Run(port, car, phases);
    }

    static int Run(int port, string car, List<(float kmh, float sec)> phases)
    {
        // ---- load spline path
        var aic = Directory.GetFiles(Path.Combine(Dir, "cache"), "*.aic1").First();
        var spline = new AiSpline(aic);
        var path = new List<Vector3>();
        {
            var pts = spline.Points;
            int id = 0;
            var seen = new HashSet<int>();
            while (id >= 0 && seen.Add(id) && path.Count < 100000)
            {
                path.Add(pts[id].Position);
                id = pts[id].NextId;
            }
        }
        Console.WriteLine($"spline path points: {path.Count}");

        // ---- TCP handshake
        var tcp = new TcpClient();
        tcp.Connect(IPAddress.Loopback, port);
        var ns = tcp.GetStream();
        var hs = new MemoryStream();
        var bw = new BinaryWriter(hs);
        bw.Write((byte)0x3D);
        bw.Write((ushort)202);
        WriteUtf8(bw, $"765611900000000{40 + ClientNo:D2}");
        WriteUtf32(bw, ClientNo == 1 ? "RubberbandTester" : $"RubberbandTester{ClientNo}");
        WriteUtf8(bw, "");
        WriteUtf8(bw, "NLD");
        WriteUtf8(bw, car);
        WriteUtf8(bw, "");
        SendTcp(ns, hs.ToArray());

        var resp = ReadTcp(ns);
        Console.WriteLine($"handshake response id=0x{resp[0]:X2} len={resp.Length}");
        if (resp[0] != 0x3E) { Console.WriteLine(Encoding.UTF8.GetString(resp)); return 2; }

        // ---- checksums (same order as ChecksumManager)
        var files = new List<string> { "system/data/surfaces.ini" };
        var track = ReadIni(Path.Combine(Dir, "cfg", "server_cfg.ini"), "TRACK");
        var layout = ReadIni(Path.Combine(Dir, "cfg", "server_cfg.ini"), "CONFIG_TRACK");
        if (string.IsNullOrEmpty(layout))
        {
            files.Add($"content/tracks/{track}/data/surfaces.ini");
            files.Add($"content/tracks/{track}/models.ini");
        }
        else
        {
            // with a layout the server checksums the layout's surfaces and models file
            files.Add($"content/tracks/{track}/{layout}/data/surfaces.ini");
            files.Add($"content/tracks/{track}/models_{layout}.ini");
        }
        foreach (var f in Directory.GetFiles(Path.Combine(Dir, "content", "tracks", track)))
        {
            var n = Path.GetFileName(f);
            if (n == "surfaces.ini" || n.EndsWith(".kn5")) files.Add($"content/tracks/{track}/{n}");
        }
        files.Add($"content/cars/{car}/collider.kn5");
        files.Add($"content/cars/{car}/data.acd");
        var cs = new MemoryStream();
        cs.WriteByte(0x44);
        foreach (var f in files)
        {
            var full = Path.Combine(Dir, f);
            if (!File.Exists(full)) continue;
            cs.Write(MD5.HashData(File.ReadAllBytes(full)));
        }
        SendTcp(ns, cs.ToArray());

        // drain TCP in background
        var drain = new Thread(() => { try { var b = new byte[65536]; while (ns.Read(b, 0, b.Length) > 0) { } } catch { } }) { IsBackground = true };
        drain.Start();

        // ---- UDP associate (brute-force session id, only our connected car matches)
        var udp = new UdpClient(0);
        udp.Connect(IPAddress.Loopback, port);
        for (int i = 0; i < 64; i++) udp.Send(new byte[] { 0x4E, (byte)i }, 2);
        Thread.Sleep(500);

        // answer pings (server sends 0xF9 PingUpdate with its time, expects 0xF8 PingPong echo)
        var pinger = new Thread(() =>
        {
            try
            {
                var any = new IPEndPoint(IPAddress.Any, 0);
                while (true)
                {
                    var d = udp.Receive(ref any);
                    if (d.Length >= 5 && d[0] == 0xF9)
                    {
                        var r = new byte[9];
                        r[0] = 0xF8;
                        Array.Copy(d, 1, r, 1, 4);
                        BitConverter.GetBytes((int)Environment.TickCount64).CopyTo(r, 5);
                        udp.Send(r, r.Length);
                    }
                }
            }
            catch { }
        }) { IsBackground = true };
        pinger.Start();

        // ---- drive
        float s = 0; // distance along path
        int seg = 5 + (int)(Math.Clamp(StartFraction, 0f, 1f) * path.Count);
        Console.WriteLine($"client {ClientNo}: start at {StartFraction:P0} of the lap (segment {seg % path.Count})");
        byte seq = 0;
        var start = Environment.TickCount64;
        float steer = 0;
        foreach (var (kmh, sec) in phases)
        {
            Console.WriteLine($"phase: {kmh} km/h for {sec}s");
            float v = kmh / 3.6f;
            var phaseEnd = Environment.TickCount64 + (long)(sec * 1000);
            while (Environment.TickCount64 < phaseEnd)
            {
                float dt = 1 / 18f;
                s += v * dt;
                // advance segment
                while (true)
                {
                    float len = Vector3.Distance(path[seg % path.Count], path[(seg + 1) % path.Count]);
                    if (s < len) break;
                    s -= len; seg++;
                }
                var a = path[seg % path.Count];
                var b = path[(seg + 1) % path.Count];
                var dir = Vector3.Normalize(b - a);
                var pos = a + dir * s + Vector3.Normalize(new Vector3(dir.Z, 0, -dir.X)) * Lateral;
                steer = steer > 127 ? 126 : 128;
                var pu = new PosUpdate
                {
                    PakSequenceId = seq++,
                    LastRemoteTimestamp = (uint)(Environment.TickCount64 - start),
                    Position = pos + new Vector3(0, 0.5f, 0),
                    Rotation = new Vector3(MathF.Atan2(dir.Z, dir.X) - MathF.PI / 2, 0, 0),
                    Velocity = dir * v,
                    T0 = 100, T1 = 100, T2 = 100, T3 = 100,
                    SteerAngle = (byte)steer,
                    WheelAngle = 127,
                    EngineRpm = 4000,
                    Gear = 4,
                    StatusFlag = 0,
                    Gas = 200,
                };
                var buf = new byte[1 + Marshal.SizeOf<PosUpdate>()];
                buf[0] = 0x46;
                MemoryMarshal.Write(buf.AsSpan(1), in pu);
                udp.Send(buf, buf.Length);
                Thread.Sleep(55);
            }
        }

        SendTcp(ns, new byte[] { 0x43 });
        Thread.Sleep(300);
        tcp.Close();
        Console.WriteLine("done");
        return 0;
    }

    static string ReadIni(string file, string key) =>
        File.ReadAllLines(file).FirstOrDefault(l => l.StartsWith(key + "="))?.Substring(key.Length + 1).Trim() ?? "";

    static void WriteUtf8(BinaryWriter w, string s) { var b = Encoding.UTF8.GetBytes(s); w.Write((byte)b.Length); w.Write(b); }
    static void WriteUtf32(BinaryWriter w, string s) { var b = Encoding.UTF32.GetBytes(s); w.Write((byte)s.Length); w.Write(b); }

    static void SendTcp(NetworkStream ns, byte[] payload)
    {
        var frame = new byte[payload.Length + 2];
        BitConverter.GetBytes((ushort)payload.Length).CopyTo(frame, 0);
        payload.CopyTo(frame, 2);
        ns.Write(frame);
    }

    static byte[] ReadTcp(NetworkStream ns)
    {
        var hdr = new byte[2];
        ns.ReadExactly(hdr);
        var len = BitConverter.ToUInt16(hdr);
        var b = new byte[len];
        ns.ReadExactly(b);
        return b;
    }
}
