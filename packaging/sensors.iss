[Setup]
AppId=HardwareMonitor.Rust.Sensors
AppName=StatFin Sensors
AppVersion=0.7.1
VersionInfoProductName=StatFin
VersionInfoVersion=0.7.1.0
VersionInfoTextVersion=0.7.1
VersionInfoProductTextVersion=0.7.1
InfoBeforeFile=install-info.txt
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CreateAppDir=no
UninstallFilesDir={commonpf64}\Hardware Monitor Sensors\Uninstall
UninstallDisplayIcon={commonpf64}\Hardware Monitor Sensors\CpuTemperature.exe
SetupIconFile=StatFin.ico
OutputDir=..\target\packaging
OutputBaseFilename=StatFin-Sensors
Compression=lzma2/fast
SolidCompression=yes
DisableProgramGroupPage=yes

[Files]
Source: "..\target\packaging\sensors\*"; DestDir: "{commonpf64}\Hardware Monitor Sensors"; Flags: recursesubdirs ignoreversion

[UninstallRun]
Filename: "{commonpf64}\Hardware Monitor Sensors\CpuTemperature.exe"; Parameters: "--remove"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveSensorTask"

[Code]
procedure CurStepChanged(Step: TSetupStep);
var
  ResultCode: Integer;
begin
  if Step = ssPostInstall then
    if not Exec(ExpandConstant('{commonpf64}\Hardware Monitor Sensors\CpuTemperature.exe'),
        '--register', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) or (ResultCode <> 0) then
      RaiseException('Windows could not register the CPU sensor task (' + IntToStr(ResultCode) + ').');
end;
