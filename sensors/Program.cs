using LibreHardwareMonitor.Hardware;
using System.Globalization;
using System.IO.Pipes;

using System.Security.Principal;

if (args is ["--register"] or ["--remove"] or ["--request" or "--request-v3", _])
    return SensorTask.Execute(args);

// The scheduled action always starts with --read. Accept only a pipe GUID.
if (args is not ["--read", var token] || !Guid.TryParseExact(token, "N", out var id))
    return 1;

using var pipe = new NamedPipeClientStream(
    ".", $"hwmon-{id:N}", PipeDirection.Out, PipeOptions.Asynchronous,
    TokenImpersonationLevel.Anonymous);
using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(10));
var computer = new Computer { IsCpuEnabled = true };
try
{
    await pipe.ConnectAsync(timeout.Token);
    using var writer = new StreamWriter(pipe) { AutoFlush = true };
    computer.Open();
    var cpu = computer.Hardware.FirstOrDefault(hw => hw.HardwareType == HardwareType.Cpu);
    if (cpu is null)
        return 2;

    // Prefer the Ryzen control/die sensor. Never substitute GPU or board sensors.
    string[] names = ["Core (Tctl/Tdie)", "Core (Tdie)", "CPU Package", "Core (Tctl)", "Core Max"];
    using var fans = LaptopSensors.OpenFans();
    using var timer = new PeriodicTimer(TimeSpan.FromSeconds(1));
    do
    {
        cpu.Update();
        var sensors = cpu.Sensors;
        float? value = null;
        foreach (var name in names)
        {
            var sensor = sensors.FirstOrDefault(s => s.SensorType == SensorType.Temperature && s.Name == name);
            if (sensor?.Value is > 0 and <= 125)
            {
                value = sensor.Value;
                break;
            }
        }
        var package = sensors.FirstOrDefault(s =>
            s.SensorType == SensorType.Power && s.Name is "Package" or "CPU Package");
        var watts = package?.Value;
        var power = watts is >= 0 && float.IsFinite(watts.Value)
            ? watts.Value.ToString("F1", CultureInfo.InvariantCulture) : "--";
        var temperature = value?.ToString("F1", CultureInfo.InvariantCulture) ?? "--";
        var battery = LaptopSensors.BatteryMilliwatts();
        var cpuFan = LaptopSensors.FanStatus(fans, 0x00110013);
        var gpuFan = LaptopSensors.FanStatus(fans, 0x00110014);
        await writer.WriteLineAsync(FormattableString.Invariant(
            $"{temperature}\t{power}\t{battery}\t{cpuFan}\t{gpuFan}"));
    } while (await timer.WaitForNextTickAsync());
    return 0;
}
catch (IOException)
{
    // Rust closed its read end, including when the user presses Ctrl+C.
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
finally
{
    computer.Close();
}
