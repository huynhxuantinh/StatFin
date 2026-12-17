using System.Security.Principal;

internal static class SensorTask
{
    internal static int Execute(string[] args)
    {
        try
        {
            using var user = WindowsIdentity.GetCurrent();
            string sid = user.User!.Value;
            string name = "Hardware Monitor - CPU " + sid;
            dynamic service = Activator.CreateInstance(Type.GetTypeFromProgID("Schedule.Service", true)!)!;
            service.Connect();
            dynamic root = service.GetFolder(@"\");
            if (args[0] is "--request" or "--request-v3")
            {
                if (!Guid.TryParseExact(args[1], "N", out var id))
                    return 1;
                dynamic task = root.GetTask(name);
                if (!task.Enabled) return 8;
                task.Run(id.ToString("N"));
                return 0;
            }

            if (!new WindowsPrincipal(user).IsInRole(WindowsBuiltInRole.Administrator))
                return 5;
            if (args[0] == "--remove")
            {
                root.DeleteTask(name, 0);
                return 0;
            }

            // Never register a privileged action pointing to the per-user app.
            string directory = Path.Combine(Environment.GetFolderPath(
                Environment.SpecialFolder.ProgramFiles), "Hardware Monitor Sensors");
            string exe = Path.Combine(directory, "CpuTemperature.exe");
            if (!string.Equals(Environment.ProcessPath, exe, StringComparison.OrdinalIgnoreCase))
                return 5;

            dynamic definition = service.NewTask(0);
            definition.RegistrationInfo.Description =
                "Read CPU temperature and package power while Hardware Monitor is open.";
            definition.Principal.UserId = sid;
            definition.Principal.LogonType = 3; // interactive token
            definition.Principal.RunLevel = 1; // highest available
            definition.Settings.AllowDemandStart = true;
            definition.Settings.DisallowStartIfOnBatteries = false;
            definition.Settings.StopIfGoingOnBatteries = false;
            definition.Settings.ExecutionTimeLimit = "PT0S";
            definition.Settings.MultipleInstances = 0; // allow quick restarts
            dynamic action = definition.Actions.Create(0);
            action.Path = exe;
            action.WorkingDirectory = directory;
            action.Arguments = "--read $(Arg0)";
            // The non-elevated app can query and run but not edit the action.
            string acl = $"D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGX;;;{sid})";
            root.RegisterTaskDefinition(name, definition, 6, sid, null, 3, acl);
            return 0;
        }
        catch (Exception e) when (e.HResult == unchecked((int)0x80070002))
        {
            return 7; // no task for this account
        }
        catch (Exception e)
        {
            Console.Error.WriteLine(e.Message);
            return 9;
        }
    }
}
