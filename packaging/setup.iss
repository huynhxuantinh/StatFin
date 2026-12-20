[Setup]
AppId=HardwareMonitor.Rust.Local
AppName=StatFin
AppVersion=0.7.1
VersionInfoProductName=StatFin
VersionInfoVersion=0.7.1.0
VersionInfoTextVersion=0.7.1
VersionInfoProductTextVersion=0.7.1
InfoBeforeFile=install-info.txt
DefaultDirName={code:DefaultFolder}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\StatFin.exe
SetupIconFile=StatFin.ico
OutputDir=..\target\packaging
OutputBaseFilename=StatFin-Setup-x64
Compression=lzma2/fast
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
CloseApplications=yes

[Tasks]
Name: "desktop"; Description: "Create a desktop shortcut"
Name: "autostart"; Description: "Show the overlay when I sign in to Windows"

[Files]
Source: "..\LICENSE"; DestDir: "{app}\licenses"; DestName: "StatFin-MIT.txt"; Flags: ignoreversion
Source: "..\PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.md"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "fonts\*-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\target\packaging\StatFin.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\packaging\StatFin-Sensors.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\packaging\wallpapers\*"; DestDir: "{app}\wallpapers"; Flags: recursesubdirs ignoreversion

[InstallDelete]
Type: files; Name: "{userprograms}\Hardware Monitor.lnk"; Check: LegacyInstall
Type: files; Name: "{userdesktop}\Hardware Monitor.lnk"; Check: LegacyInstall
Type: files; Name: "{userstartup}\Hardware Monitor.lnk"; Check: LegacyInstall
Type: files; Name: "{app}\HardwareMonitor-Sensors.exe"; Check: LegacyInstall
Type: files; Name: "{app}\HardwareMonitor.exe"; Check: LegacyInstall

[Icons]
Name: "{userprograms}\StatFin"; Filename: "{app}\StatFin.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\StatFin"; Filename: "{app}\StatFin.exe"; WorkingDir: "{app}"; Tasks: desktop
Name: "{userstartup}\StatFin"; Filename: "{app}\StatFin.exe"; Parameters: "--startup"; WorkingDir: "{app}"; Tasks: autostart

[Run]
Filename: "{app}\StatFin.exe"; Description: "Open StatFin"; Flags: postinstall nowait skipifsilent

[Code]
function LegacyInstall: Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\HardwareMonitor.exe')) and
            RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\HardwareMonitor.Rust.Local_is1');
end;

function DefaultFolder(Param: String): String;
begin
  if DirExists('D:\Rust') then Result := 'D:\Rust\apps\StatFin'
  else Result := ExpandConstant('{localappdata}\Programs\StatFin');
end;
