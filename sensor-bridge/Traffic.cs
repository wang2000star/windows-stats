using System.Buffers.Binary;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

// Fixed-size, one-way, little-endian frames. The client can only subscribe.
// No endpoint, executable name or packet payload crosses the pipe.
internal sealed class Traffic
{
    const int MaxPids = 64, Header = 24, Row = 20;
    readonly Dictionary<uint, (ulong Down, ulong Up)> counts = new();
    bool overflow;

    [DllImport("kernel32.dll")]
    static extern bool GetNamedPipeClientProcessId(SafePipeHandle h, out uint pid);
    [DllImport("kernel32.dll")]
    static extern bool ProcessIdToSessionId(uint pid, out uint session);

    internal static async Task Serve(NamedPipeServerStream cpu, CancellationToken stop)
    {
        if (!GetNamedPipeClientProcessId(cpu.SafePipeHandle, out uint client) ||
            !ProcessIdToSessionId(client, out uint session)) return;
        while (!stop.IsCancellationRequested)
        {
            try
            {
                await using var output = ThermalService.CreatePipe("PulseRust.Net.v1");
                await output.WaitForConnectionAsync(stop);
                if (!GetNamedPipeClientProcessId(output.SafePipeHandle, out uint pid) || pid != client)
                {
                    await Task.Delay(250, stop);
                    continue;
                }
                var traffic = new Traffic();
                using var trace = new NetworkTrace(traffic);
                if (!trace.Start()) { await Task.Delay(2000, stop); continue; }
                using var deadline = CancellationTokenSource.CreateLinkedTokenSource(stop);
                var frame = new byte[Header + MaxPids * Row];
                long previous = Environment.TickCount64;
                while (!stop.IsCancellationRequested && trace.Running)
                {
                    await Task.Delay(1000, stop);
                    var now = Environment.TickCount64;
                    if (now - previous > 5000 || !trace.Running) break;
                    traffic.Encode(frame, session, now, (uint)(now - previous), trace.Lost());
                    previous = now;
                    deadline.CancelAfter(2000);
                    await output.WriteAsync(frame, deadline.Token);
                    deadline.CancelAfter(Timeout.Infinite);
                }
            }
            catch (OperationCanceledException) when (stop.IsCancellationRequested) { return; }
            catch (IOException) { } // Panel closed. Dispose the ETW session before listening again.
            catch (Exception) { if (!stop.IsCancellationRequested) await Task.Delay(1500, stop); }
        }
    }

    internal void Record(ushort id, ReadOnlySpan<byte> data)
    {
        // Microsoft-Windows-Kernel-Network, event version 0. Ignore retransmit,
        // connection tracking, copy, failure, and unknown events.
        if (id is not (10 or 11 or 26 or 27 or 42 or 43 or 58 or 59)) return;
        int width = (id & 16) != 0 ? 16 : 4;
        if (data.Length < 8 + 2 * width || Local(data.Slice(8, width)) ||
            Local(data.Slice(8 + width, width))) return;
        uint pid = BinaryPrimitives.ReadUInt32LittleEndian(data);
        uint bytes = BinaryPrimitives.ReadUInt32LittleEndian(data[4..]);
        if (pid == 0 || bytes == 0) return;
        lock (counts)
        {
            if (!counts.TryGetValue(pid, out var t) && counts.Count >= 2048)
            { overflow = true; return; }
            if ((id & 1) == 0) t.Up += bytes; else t.Down += bytes;
            counts[pid] = t;
        }
    }

    static bool Local(ReadOnlySpan<byte> ip) => ip.Length == 4 ? ip[0] == 127 :
        (ip[..15].IndexOfAnyExcept((byte)0) < 0 && ip[15] == 1) ||
        (ip[..10].IndexOfAnyExcept((byte)0) < 0 && ip[10] == 255 && ip[11] == 255 && ip[12] == 127);

    void Encode(byte[] packet, uint session, long now, uint elapsed, bool lost)
    {
        KeyValuePair<uint, (ulong Down, ulong Up)>[] rows;
        lock (counts)
        {
            rows = counts.ToArray();
            counts.Clear();
            lost |= overflow;
            overflow = false;
        }
        Array.Sort(rows, (a,b) => (b.Value.Up + b.Value.Down).CompareTo(a.Value.Up + a.Value.Down));
        Array.Clear(packet);
        "PN01"u8.CopyTo(packet);
        BinaryPrimitives.WriteInt64LittleEndian(packet.AsSpan(4), now);
        BinaryPrimitives.WriteUInt32LittleEndian(packet.AsSpan(12), elapsed);
        int n = 0;
        foreach (var (pid, value) in rows)
        {
            if (!ProcessIdToSessionId(pid, out uint owner) || owner != session) continue;
            if (n == MaxPids) { lost = true; break; }
            var row = packet.AsSpan(Header + Row * n++, Row);
            BinaryPrimitives.WriteUInt32LittleEndian(row, pid);
            BinaryPrimitives.WriteUInt64LittleEndian(row[4..], value.Down);
            BinaryPrimitives.WriteUInt64LittleEndian(row[12..], value.Up);
        }
        BinaryPrimitives.WriteInt32LittleEndian(packet.AsSpan(16), n);
        packet[20] = lost ? (byte)1 : (byte)0;
    }

    internal static int SelfTest()
    {
        var t = new Traffic();
        var data = new byte[40];
        uint pid = (uint)Environment.ProcessId;
        if (!ProcessIdToSessionId(pid, out uint session)) return 1;
        BitConverter.TryWriteBytes(data, pid);
        data[4] = 100;
        foreach (ushort id in new ushort[] {10,11,26,27,42,43,58,59,14,18}) t.Record(id, data);
        data[8] = 127; t.Record(10,data);
        data[8] = 0; data[23] = 1; t.Record(27,data);
        t.Record(10, data.AsSpan(0,4));
        var packet = new byte[Header + Row * MaxPids];
        t.Encode(packet,session,5000,1000,false);
        if (packet[16] != 1 || BitConverter.ToUInt64(packet,28) != 400 ||
            BitConverter.ToUInt64(packet,36) != 400) return 2;
        t.Encode(packet,session,6000,1000,true);
        return packet[16] == 0 && packet[20] == 1 && packet[28] == 0 ? 0 : 3;
    }
}
