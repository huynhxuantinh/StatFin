using LibreHardwareMonitor.Hardware;
using System.Globalization;
using System.IO.Pipes;

using System.Security.Principal;

if (args is ["--register"] or ["--remove"] or ["--request-v6", _])
    return SensorTask.Execute(args);

// The scheduled action always starts with --read. Accept only a pipe GUID.
if (args is not ["--read", var token] || !Guid.TryParseExact(token, "N", out var id))
    return 1;

using var pipe = new NamedPipeClientStream(
    ".", $"hwmon-{id:N}", PipeDirection.InOut, PipeOptions.Asynchronous,
    TokenImpersonationLevel.Anonymous);
using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(10));
// Two little-endian bytes per sample, using the overlay field positions.
const int Temp = 1 << 1, Power = 1 << 3, Battery = 1 << 9, CpuFan = 1 << 10, GpuFan = 1 << 11;
using var devices = new HardwareSensors();
var computer = devices.Computer;
IHardware? cpu = null;

try
{
    await pipe.ConnectAsync(timeout.Token);
    using var writer = new StreamWriter(pipe) { AutoFlush = true };
    byte[] request = new byte[2];
    string[] names = ["Core (Tctl/Tdie)", "Core (Tdie)", "CPU Package", "Core (Tctl)", "Core Max"];
    while (true)
    {
        await pipe.ReadExactlyAsync(request);
        int fields = System.Buffers.Binary.BinaryPrimitives.ReadUInt16LittleEndian(request);
        if ((fields & (Temp | Power | Battery | CpuFan | GpuFan | HardwareSensors.GpuMask | HardwareSensors.SecondaryMask)) == 0) return 0;
        string temperature = "--", power = "--";
        var extra = devices.Sample(fields);

        if ((fields & (Temp | Power)) != 0)
        {
            if (cpu is null)
            {
                computer.IsCpuEnabled = true;
                cpu = computer.Hardware.FirstOrDefault(hw => hw.HardwareType == HardwareType.Cpu);
            }
            cpu?.Update();
            if (cpu is not null)
            {
                var sensors = cpu.Sensors;
                if ((fields & Temp) != 0)
                {
                    foreach (var name in names)
                    {
                        var sensor = sensors.FirstOrDefault(s => s.SensorType == SensorType.Temperature && s.Name == name);
                        if (sensor?.Value is > 0 and <= 125)
                        {
                            temperature = sensor.Value.Value.ToString("F1", CultureInfo.InvariantCulture);
                            break;
                        }
                    }
                }
                if ((fields & Power) != 0)
                {
                    var watts = sensors.FirstOrDefault(s =>
                        s.SensorType == SensorType.Power && s.Name is "Package" or "CPU Package")?.Value;
                    if (watts is >= 0 && float.IsFinite(watts.Value))
                        power = watts.Value.ToString("F1", CultureInfo.InvariantCulture);
                }
            }
        }
        else if (computer.IsCpuEnabled && !computer.IsGpuEnabled)
        {
            computer.IsCpuEnabled = false;
            cpu = null;
        }
        var battery = (fields & Battery) != 0 ? LaptopSensors.BatteryMilliwatts() : null;
        await writer.WriteLineAsync(FormattableString.Invariant(
            $"{temperature}\t{power}\t{battery}\t{extra}"));
    }
}
catch (IOException)
{
    // Rust closed the pipe, including when the user presses Ctrl+C.
    return 0;
}
catch (OperationCanceledException)
{
    return 3;
}
catch (Exception ex)
{
    Console.Error.WriteLine(ex.Message);
    return 4;
}
