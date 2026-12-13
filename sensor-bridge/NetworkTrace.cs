using System.Runtime.InteropServices;

// Win64 evntrace.h / evntcons.h ABI. The Native AOT service targets win-x64 only.
// Consume the manifest provider in memory, without modifying other traces or sockets.
internal sealed unsafe class NetworkTrace(Traffic sink) : IDisposable
{
    static readonly Guid Provider = new("7dd42a49-5329-4832-8dfd-43d979153a88");
    static string Name => ThermalService.Store ? "PulseRust.Store.Network.v1" : "PulseRust.Network.v1";
    const uint Realtime = 0x100;
    const uint NoPerCpuBuffers = 0x10000000;
    const uint RecordMode = 0x10000000;
    const ulong Invalid = ulong.MaxValue;
    ulong session;
    ulong reader = Invalid;
    GCHandle context;
    Task<uint>? pump;
    uint losses;

    [StructLayout(LayoutKind.Explicit, Size=120 + 2 * 128)]
    struct Properties
    {
        [FieldOffset(0)] public uint Size;
        [FieldOffset(40)] public uint Clock;
        [FieldOffset(44)] public uint Flags;
        [FieldOffset(48)] public uint BufferKB;
        [FieldOffset(52)] public uint Minimum;
        [FieldOffset(56)] public uint Maximum;
        [FieldOffset(64)] public uint Mode;
        [FieldOffset(68)] public uint FlushSeconds;
        [FieldOffset(88)] public uint EventsLost;
        [FieldOffset(100)] public uint BuffersLost;
        [FieldOffset(116)] public uint NameOffset;
    }
    [StructLayout(LayoutKind.Explicit, Size=448)]
    struct Log
    {
        [FieldOffset(8)] public char* LoggerName;
        [FieldOffset(28)] public uint Mode;
        [FieldOffset(424)] public delegate* unmanaged<Record*,void> Callback;
        [FieldOffset(440)] public nint Context;
    }
    [StructLayout(LayoutKind.Explicit, Size=112)]
    struct Record
    {
        [FieldOffset(24)] public Guid ProviderId;
        [FieldOffset(40)] public ushort Id;
        [FieldOffset(42)] public byte Version;
        [FieldOffset(86)] public ushort Length;
        [FieldOffset(96)] public byte* Data;
        [FieldOffset(104)] public nint Context;
    }

    [DllImport("advapi32.dll", ExactSpelling=true)]
    static extern uint StartTraceW(out ulong h, char* name, Properties* properties);
    [DllImport("advapi32.dll", ExactSpelling=true)]
    static extern uint EnableTraceEx2(ulong h, Guid* provider, uint code, byte level,
        ulong any, ulong all, uint timeout, nint parameters);
    [DllImport("advapi32.dll", ExactSpelling=true)]
    static extern ulong OpenTraceW(Log* log);
    [DllImport("advapi32.dll")]
    static extern uint ProcessTrace(ulong* h, uint count, nint start, nint end);
    [DllImport("advapi32.dll")]
    static extern uint CloseTrace(ulong h);
    [DllImport("advapi32.dll", ExactSpelling=true)]
    static extern uint ControlTraceW(ulong h, char* name, Properties* p, uint command);

    [UnmanagedCallersOnly]
    static void OnRecord(Record* e)
    {
        if (e == null || e->ProviderId != Provider || e->Version != 0 ||
            e->Data == null || e->Context == 0) return;
        try
        {
            var target = (Traffic?)GCHandle.FromIntPtr(e->Context).Target;
            target?.Record(e->Id, new ReadOnlySpan<byte>(e->Data, e->Length));
        }
        catch { /* Never allow managed exceptions out of a native callback. */ }
    }

    static Properties Settings() => new()
    {
        Size=(uint)sizeof(Properties), Clock=1, Flags=0x20000, NameOffset=120,
        Mode=Realtime | NoPerCpuBuffers, FlushSeconds=1, BufferKB=64, Minimum=4, Maximum=16
    };

    public bool Start()
    {
        if (IntPtr.Size != 8) return false;
        var p = Settings();
        fixed (char* name = Name)
        {
            // Never attach to or take over an existing named session.
            if (StartTraceW(out ulong handle, name, &p) != 0) return false;
            session = handle;
            var id = Provider;
            if (EnableTraceEx2(session, &id, 1, 5, 0, 0, 1500, 0) != 0) return false;
            context = GCHandle.Alloc(sink);
            var log = new Log { LoggerName=name, Mode=Realtime | RecordMode,
                Callback=&OnRecord, Context=GCHandle.ToIntPtr(context) };
            reader = OpenTraceW(&log);
            if (reader == Invalid) return false;
        }
        pump = Task.Factory.StartNew(() => {
            ulong handle = reader;
            return ProcessTrace(&handle, 1, 0, 0);
        }, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
        return true;
    }

    public bool Running => pump is { IsCompleted:false };
    public bool Lost()
    {
        var p = Settings();
        if (ControlTraceW(session, null, &p, 0) != 0) return true;
        var total = p.EventsLost + p.BuffersLost;
        bool changed = total != losses;
        losses = total;
        return changed;
    }
    public void Dispose()
    {
        if (session != 0)
        {
            var p = Settings();
            ControlTraceW(session, null, &p, 1);
            session = 0;
        }
        if (reader != Invalid) CloseTrace(reader);
        try { pump?.GetAwaiter().GetResult(); }
        finally { if (context.IsAllocated) context.Free(); }
    }
}
