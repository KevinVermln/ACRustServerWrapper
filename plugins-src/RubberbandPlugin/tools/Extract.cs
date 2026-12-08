using System;
using System.IO;
using System.IO.Compression;
using System.Linq;

static class Extract
{
    static readonly byte[] Sig = {0x8b,0x12,0x02,0xb9,0x6a,0x61,0x20,0x38,0x72,0x7b,0x93,0x02,0x14,0xd7,0xa0,0x32,0x13,0xf5,0xb9,0xe6,0xef,0xae,0x33,0x18,0xee,0x3b,0x2d,0xce,0x24,0xb3,0x6a,0xae};

    static int Main(string[] args)
    {
        var exe = args[0]; var outDir = args[1];
        var filter = args.Length > 2 ? args[2] : null;
        var data = File.ReadAllBytes(exe);
        int pos = -1;
        for (int i = 0; i < data.Length - Sig.Length; i++)
        {
            if (data[i] != Sig[0]) continue;
            bool ok = true;
            for (int j = 1; j < Sig.Length; j++) if (data[i + j] != Sig[j]) { ok = false; break; }
            if (ok) { pos = i; break; }
        }
        if (pos < 0) { Console.WriteLine("no bundle signature"); return 1; }
        long headerOffset = BitConverter.ToInt64(data, pos - 8);
        using var br = new BinaryReader(new MemoryStream(data));
        br.BaseStream.Position = headerOffset;
        uint major = br.ReadUInt32(); uint minor = br.ReadUInt32(); int count = br.ReadInt32();
        string id = br.ReadString();
        Console.WriteLine($"bundle v{major}.{minor} files={count} id={id}");
        if (major >= 2) { br.ReadInt64(); br.ReadInt64(); br.ReadInt64(); br.ReadInt64(); br.ReadUInt64(); }
        Directory.CreateDirectory(outDir);
        for (int i = 0; i < count; i++)
        {
            long off = br.ReadInt64(); long size = br.ReadInt64();
            long csize = major >= 6 ? br.ReadInt64() : 0;
            byte type = br.ReadByte(); string path = br.ReadString();
            if (filter != null && !path.Contains(filter, StringComparison.OrdinalIgnoreCase)) continue;
            byte[] content;
            if (csize != 0)
            {
                using var ds = new DeflateStream(new MemoryStream(data, (int)off, (int)csize), CompressionMode.Decompress);
                using var ms = new MemoryStream(); ds.CopyTo(ms); content = ms.ToArray();
            }
            else { content = new byte[size]; Array.Copy(data, off, content, 0, size); }
            var dest = Path.Combine(outDir, path);
            Directory.CreateDirectory(Path.GetDirectoryName(dest)!);
            File.WriteAllBytes(dest, content);
            Console.WriteLine($"{path} {content.Length}");
        }
        return 0;
    }
}
