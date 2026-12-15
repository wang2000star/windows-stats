using System.Reflection;
using LibreHardwareMonitor.Hardware;

// Construct the library's real sensor without opening hardware or a driver.
// Reflection stays in this test executable, never in the Native AOT service.
var type = typeof(ISensor).Assembly.GetType("LibreHardwareMonitor.Hardware.Sensor", true)!;
var settings = new Settings();
var cpu = new TestCpu(settings);
(ISensor sensor, Action<float?> set) Create(string name, int index, SensorType kind)
{
    var sensor = (ISensor)Activator.CreateInstance(type,
        BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic, null,
        new object[] { name, index, kind, cpu, settings }, null)!;
    var setter = type.GetProperty("Value")!.GetSetMethod(true)!;
    return (sensor, setter.CreateDelegate<Action<float?>>(sensor));
}

var (load, setLoad) = Create("Load", 0, SensorType.Load);
cpu.Add(load);
for (int i = 0; i < 40; i++) setLoad(i);
if (!load.Values.Any()) throw new Exception("Expected history in the unmodified sensor");
var (package, setTemp) = Create("CPU Package", 1, SensorType.Temperature);
using (var readings = new CpuReadings(cpu))
{
    if (readings.Read() != null) throw new Exception("No package sensor yet");
    cpu.Add(package);
    for (int i = 0; i < 86400; i++)
    {
        setLoad(i % 100);
        float value = 30 + i % 50;
        setTemp(value);
        if (readings.Read() != value) throw new Exception("Stale temperature");
    }
    if (load.Values.Any() || package.Values.Any()) throw new Exception("Unused history retained");
    cpu.Remove(package);
    if (readings.Read() != null) throw new Exception("Stale sensor after removal");
    var (replacement, setReplacement) = Create("Package", 2, SensorType.Temperature);
    cpu.Add(replacement);
    setReplacement(57);
    if (readings.Read() != 57) throw new Exception("Replacement sensor not found");
}
var (later, _) = Create("Clock", 3, SensorType.Clock);
cpu.Add(later);
if (later.ValuesTimeWindow == TimeSpan.Zero) throw new Exception("Handler still attached");
Console.WriteLine("86,400 sensor updates passed, zero retained samples.");

sealed class TestCpu(ISettings settings) : Hardware("Test", new Identifier("test"), settings)
{
    public override HardwareType HardwareType => HardwareType.Cpu;
    public override void Update() { }
    public void Add(ISensor sensor) => ActivateSensor(sensor);
    public void Remove(ISensor sensor) => DeactivateSensor(sensor);
}

sealed class Settings : ISettings
{
    public bool Contains(string key) => false;
    public void SetValue(string key, string value) { }
    public string GetValue(string key, string fallback) => fallback;
    public void Remove(string key) { }
}
