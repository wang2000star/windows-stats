using LibreHardwareMonitor.Hardware;

// The client owns the chart. LibreHardwareMonitor otherwise keeps a rolling
// day of readings for every sensor updated by the CPU, even unused ones.
internal sealed class CpuReadings : IDisposable
{
    private readonly IHardware cpu;
    private ISensor? package;

    public CpuReadings(IHardware cpu)
    {
        this.cpu = cpu;
        foreach (var sensor in cpu.Sensors) Added(sensor);
        // Some CPU sensors only become active on a later Update().
        cpu.SensorAdded += Added;
        cpu.SensorRemoved += Removed;
    }

    private void Added(ISensor sensor)
    {
        sensor.ValuesTimeWindow = TimeSpan.Zero;
        if (package == null && sensor.SensorType == SensorType.Temperature &&
            sensor.Name.Contains("Package", StringComparison.OrdinalIgnoreCase))
            package = sensor;
    }

    private void Removed(ISensor sensor)
    {
        if (ReferenceEquals(package, sensor)) package = null;
    }

    public float? Read()
    {
        cpu.Update();
        return package?.Value;
    }

    public void Dispose()
    {
        cpu.SensorAdded -= Added;
        cpu.SensorRemoved -= Removed;
    }
}
