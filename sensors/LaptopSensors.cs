using System.Management;

internal static class LaptopSensors
{
    private static bool Unavailable(Exception ex) => ex is ManagementException or
        System.Runtime.InteropServices.COMException or UnauthorizedAccessException or InvalidOperationException;

    internal static ManagementObject? OpenFans()
    {
        try
        {
            using var query = new ManagementObjectSearcher(@"root\wmi",
                "SELECT * FROM AsusAtkWmi_WMNB");
            using var devices = query.Get();
            foreach (ManagementObject device in devices)
                return device;
        }
        catch (Exception e) when (Unavailable(e)) { }
        return null;
    }

    internal static uint? FanStatus(ManagementObject? device, uint id)
    {
        if (device is null) return null;
        try
        {
            using var input = device.GetMethodParameters("DSTS");
            input["Device_ID"] = id;
            using var output = device.InvokeMethod("DSTS", input, null);
            return output?["device_status"] as uint?;
        }
        catch (Exception e) when (Unavailable(e)) { return null; }
    }

    internal static long? BatteryMilliwatts()
    {
        try
        {
            using var query = new ManagementObjectSearcher(@"root\wmi",
                "SELECT Active, Charging, Discharging, ChargeRate, DischargeRate FROM BatteryStatus");
            using var batteries = query.Get();
            long? total = null;
            foreach (ManagementObject b in batteries)
            using (b)
            {
                if (b["Active"] is false) continue;
                if (b["Charging"] is not bool charging || b["Discharging"] is not bool discharging)
                    return null;
                long rate = 0;
                if (charging || discharging)
                {
                    if (b[charging ? "ChargeRate" : "DischargeRate"] is not uint mw || mw == uint.MaxValue)
                        return null;
                    rate = charging ? (long)mw : -(long)mw;
                }
                total = (total ?? 0) + rate;
            }
            return total;
        }
        catch (Exception e) when (Unavailable(e)) { return null; }
    }
}
