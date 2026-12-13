using System.IO.Pipes;
using System.Security.AccessControl;
using System.Security.Principal;
using System.ServiceProcess;
using LibreHardwareMonitor.Hardware;

if (args is ["--test-network"]) return Traffic.SelfTest();
if (args is ["--probe"]) return await ThermalService.Sample(null, CancellationToken.None);
if (Environment.UserInteractive || args is not (["--service"] or ["--store-service"])) return 6;
ThermalService.Store = args[0] == "--store-service";
using var service = new ThermalService();
ServiceBase.Run(service);
return 0;

sealed class ThermalService : ServiceBase
{
    internal static bool Store { get; set; }
    private readonly CancellationTokenSource shutdown = new();
    private Task? worker;
    public ThermalService()
    {
        ServiceName = Store ? "PulseRustStoreSensors" : "PulseRustThermal";
        AutoLog = false;
        CanStop = true;
    }

    protected override void OnStart(string[] args)
    {
        worker = Task.Run(async () =>
        {
            try
            {
                await using var pipe = CreatePipe();
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(shutdown.Token);
                timeout.CancelAfter(TimeSpan.FromSeconds(15));
                await pipe.WaitForConnectionAsync(timeout.Token);
                using var active = CancellationTokenSource.CreateLinkedTokenSource(shutdown.Token);
                var network = Traffic.Serve(pipe, active.Token);
                try { await Sample(pipe, shutdown.Token); }
                finally { active.Cancel(); await network; }
            }
            catch (OperationCanceledException) { }
            catch (IOException) { } // Closing the GUI releases the only reader.
            catch (Exception) { ExitCode = 1064; }
            finally
            {
                // Stop outside the worker so OnStop can wait for hardware cleanup.
                if (!shutdown.IsCancellationRequested) _ = Task.Run(Stop);
            }
        });
    }

    protected override void OnStop()
    {
        shutdown.Cancel();
        worker?.Wait(TimeSpan.FromSeconds(5));
    }

    internal static NamedPipeServerStream CreatePipe(string name = "PulseRust.Cpu.v2")
    {
        // Only local interactive readers. This service never reads commands or paths.
        var acl = new PipeSecurity();
        acl.SetAccessRuleProtection(true, false);
        acl.AddAccessRule(new PipeAccessRule(new SecurityIdentifier(WellKnownSidType.NetworkSid, null),
            PipeAccessRights.FullControl, AccessControlType.Deny));
        acl.AddAccessRule(new PipeAccessRule(new SecurityIdentifier(WellKnownSidType.LocalSystemSid, null),
            PipeAccessRights.FullControl, AccessControlType.Allow));
        acl.AddAccessRule(new PipeAccessRule(new SecurityIdentifier(WellKnownSidType.InteractiveSid, null),
            PipeAccessRights.Read | PipeAccessRights.Synchronize, AccessControlType.Allow));
        return NamedPipeServerStreamAcl.Create(Store ? "Store." + name : name, PipeDirection.Out, 1,
            PipeTransmissionMode.Byte, PipeOptions.Asynchronous | PipeOptions.FirstPipeInstance,
            0, 4096, acl);
    }

    public static async Task<int> Sample(Stream? output, CancellationToken cancel)
    {
        var computer = new Computer { IsCpuEnabled = true };
        try
        {
            computer.Open();
            var cpu = computer.Hardware.FirstOrDefault(h => h.HardwareType == HardwareType.Cpu);
            if (cpu == null && output == null) return 2;
            ISensor? package = null;
            var bytes = new byte[sizeof(long)];
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancel);
            int misses = 0;
            while (!cancel.IsCancellationRequested)
            {
                cpu?.Update();
                package ??= cpu?.Sensors.FirstOrDefault(s => s.SensorType == SensorType.Temperature &&
                    s.Name.Contains("Package", StringComparison.OrdinalIgnoreCase));
                var temp = package?.Value;
                long word = 0;
                if (temp is > 0 and < 130)
                {
                    if (output == null) return 0;
                    word = (Environment.TickCount64 << 16) | (ushort)Math.Round(temp.Value * 10);
                    misses = 0;
                }
                else { package = null; misses++; }
                if (output != null)
                {
                    BitConverter.TryWriteBytes(bytes, word);
                    timeout.CancelAfter(TimeSpan.FromSeconds(4));
                    await output.WriteAsync(bytes, timeout.Token);
                    timeout.CancelAfter(Timeout.Infinite);
                }
                if (output == null && misses >= 5) return 3;
                await Task.Delay(1000, cancel);
            }
            return 0;
        }
        finally { computer.Close(); }
    }
}
