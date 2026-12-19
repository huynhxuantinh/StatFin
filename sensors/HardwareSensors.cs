using LibreHardwareMonitor.Hardware;
using Microsoft.Win32;
using System.Management;

internal sealed class HardwareSensors : IDisposable
{
    const int Usage = 1 << 4, Temp = 1 << 5, Power = 1 << 6, Vram = 1 << 8;
    const int CpuFan = 1 << 10, GpuFan = 1 << 11;
    internal const int GpuMask = Usage | Temp | Power | Vram;
    internal Computer Computer { get; } = new();
    readonly bool asus;
    ManagementObject? atk;
    bool attemptedAtk;
    IHardware[]? adapters;
    internal const int SecondaryMask = 0xf000;

    internal HardwareSensors()
    {
        var manufacturer = Registry.GetValue(@"HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\BIOS",
            "SystemManufacturer", "") as string;
        asus = manufacturer?.Contains("ASUS", StringComparison.OrdinalIgnoreCase) == true;
        Computer.Open();
    }

    static int? AsusRpm(uint? raw)
    {
        if (raw is not uint status || (status & 0x10000) == 0) return null;
        int speed = (int)(status & 0xffff);
        return speed <= 200 ? speed * 100 : null;
    }

    static float? Find(ISensor[] sensors, SensorType type, params string[] names)
    {
        foreach (string name in names)
            if (sensors.FirstOrDefault(s => s.SensorType == type && s.Name == name)?.Value
                is float n && float.IsFinite(n) && n >= 0) return n;
        return null;
    }

    static int? Rpm(ISensor sensor) =>
        sensor.Value is float n && n is >= 0 and <= 30000 ? (int)Math.Round(n) : null;

    static IEnumerable<IHardware> Tree(IHardware root)
    {
        yield return root;
        foreach (var child in root.SubHardware)
            foreach (var part in Tree(child)) yield return part;
    }

    // Only attribute a fan to the CPU/GPU when its label identifies that device.
    // A lone unnamed motherboard fan is shown under the generic "Fan" label.
    (int? Cpu, int? Gpu, int? Other) BoardFans()
    {
        int? cpu = null, graphics = null, other = null;
        foreach (var hw in Computer.Hardware.Where(h => h.HardwareType == HardwareType.Motherboard).SelectMany(Tree))
        {
            hw.Update();
            foreach (var sensor in hw.Sensors.Where(s => s.SensorType == SensorType.Fan))
            {
                if (sensor.Name.Contains("CPU", StringComparison.OrdinalIgnoreCase)) cpu ??= Rpm(sensor);
                else if (sensor.Name.Contains("GPU", StringComparison.OrdinalIgnoreCase)) graphics ??= Rpm(sensor);
                else if (!sensor.Name.Contains("pump", StringComparison.OrdinalIgnoreCase)) other ??= Rpm(sensor);
            }
        }
        return (cpu, graphics, other);
    }

    IHardware[] DetectAdapters()
    {
        var found = Computer.Hardware.Where(h =>
            h.HardwareType is HardwareType.GpuAmd or HardwareType.GpuIntel or HardwareType.GpuNvidia).ToArray();
        foreach (var device in found)
        {
            try { device.Update(); }
            catch (Exception e) { Console.Error.WriteLine(e.Message); }
        }
        // Keep NVIDIA's first device aligned with the Rust NVML reader.
        return found.OrderByDescending(h => h.HardwareType == HardwareType.GpuNvidia)
            .ThenByDescending(h => h.HardwareType == HardwareType.GpuNvidia ? 0 :
                Find(h.Sensors, SensorType.SmallData, "GPU Memory Total", "D3D Dedicated Memory Total") ?? 0)
            .Take(2).ToArray();
    }

    const string Empty = "\t\t\t\t";
    static string ReadAdapter(IHardware? device, int fields)
    {
        if (device is null || (fields & GpuMask) == 0) return Empty;
        try
        {
            device.Update();
            var sensors = device.Sensors;
            float? usage = null, temp = null, power = null, used = null, total = null;
            if ((fields & Usage) != 0)
                usage = Find(sensors, SensorType.Load, "GPU Core", "GPU Total", "GPU Render/Compute")
                    ?? sensors.Where(s => s.SensorType == SensorType.Load &&
                        s.Name.StartsWith("D3D ") && s.Value is >= 0 and <= 100).Max(s => s.Value);
            if ((fields & Temp) != 0)
                temp = Find(sensors, SensorType.Temperature, "GPU Core", "GPU");
            if ((fields & Power) != 0)
                power = Find(sensors, SensorType.Power, "GPU Board Power", "GPU Package", "GPU PPT", "GPU Power", "GPU Core");
            if ((fields & Vram) != 0)
            {
                foreach (string prefix in new[] {"GPU Memory", "D3D Dedicated Memory"})
                {
                    used = Find(sensors, SensorType.SmallData, prefix + " Used");
                    total = Find(sensors, SensorType.SmallData, prefix + " Total");
                    if (total > 0 && used <= total) break;
                    used = total = null;
                }
            }
            return FormattableString.Invariant($"{usage}\t{temp}\t{power}\t{used}\t{total}");
        }
        catch (Exception e) { Console.Error.WriteLine(e.Message); return Empty; }
    }

    static string Name(IHardware? device) =>
        device?.Name.Replace('\t',' ').Replace('\r',' ').Replace('\n',' ') ?? "";

    internal string Sample(int fields)
    {
        bool cpuFan = (fields & CpuFan) != 0, gpuFan = (fields & GpuFan) != 0;
        // Bits 12..15 carry usage, temperature, power and VRAM for adapter two.
        int secondFields = ((fields >> 8) & (Usage | Temp | Power)) | ((fields >> 7) & Vram);
        bool wantGpu = ((fields | secondFields) & GpuMask) != 0;
        int? cpuRpm = null, gpuRpm = null, other = null;
        string first = Empty, second = Empty;
        IHardware? a = null, b = null;
        if (asus && (cpuFan || gpuFan))
        {
            if (!attemptedAtk) { atk = LaptopSensors.OpenFans(); attemptedAtk = true; }
            if (cpuFan) cpuRpm = AsusRpm(LaptopSensors.FanStatus(atk, 0x00110013));
            if (gpuFan) gpuRpm = AsusRpm(LaptopSensors.FanStatus(atk, 0x00110014));
        }
        else if (attemptedAtk)
        {
            atk?.Dispose();
            atk = null;
            attemptedAtk = false;
        }
        try
        {
            bool board = (cpuFan && cpuRpm is null) || (gpuFan && gpuRpm is null);
            if (Computer.IsMotherboardEnabled != board) Computer.IsMotherboardEnabled = board;
            if (board)
            {
                var fans = BoardFans();
                if (cpuFan) cpuRpm ??= fans.Cpu;
                if (gpuFan) gpuRpm ??= fans.Gpu;
                if (fans.Cpu is null && fans.Gpu is null) other = fans.Other;
            }
        }
        catch (Exception e) { Console.Error.WriteLine(e.Message); }
        try
        {
            bool graphics = wantGpu || (gpuFan && gpuRpm is null);
            if (Computer.IsGpuEnabled != graphics)
            {
                adapters = null;
                // Intel integrated graphics can use the CPU group for package sensors.
                if (graphics) Computer.IsCpuEnabled = true;
                Computer.IsGpuEnabled = graphics;
            }
            if (graphics)
            {
                adapters ??= DetectAdapters();
                a = adapters.ElementAtOrDefault(0);
                b = adapters.ElementAtOrDefault(1);
                first = ReadAdapter(a, fields);
                second = ReadAdapter(b, secondFields);
                if (gpuFan && gpuRpm is null && a is not null)
                {
                    if ((fields & GpuMask) == 0) a.Update();
                    gpuRpm = a.Sensors.Where(s => s.SensorType == SensorType.Fan)
                        .Select(Rpm).FirstOrDefault(n => n.HasValue);
                }
            }
        }
        catch (Exception e) { Console.Error.WriteLine(e.Message); }
        if (cpuFan && cpuRpm is null && gpuRpm is null) cpuRpm = other;
        return FormattableString.Invariant($"rpm:{cpuRpm}\trpm:{gpuRpm}\t{first}\t{second}\t{Name(a)}\t{Name(b)}");
    }

    public void Dispose()
    {
        atk?.Dispose();
        Computer.Close();
    }
}
