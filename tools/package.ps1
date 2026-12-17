$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $out=New-Item -ItemType Directory -Force -Path target\packaging
    $iscc=Join-Path $out.FullName 'inno\ISCC.exe'
    if (!(Test-Path $iscc)) {$iscc=(Get-Command ISCC.exe -CommandType Application).Source}
    $lock=(Resolve-Path packaging/win-x64.lock.json).Path
    dotnet publish sensors/CpuTemperature.csproj -c Release -r win-x64 --self-contained true "-p:NuGetLockFilePath=$lock" -p:RestoreLockedMode=true -p:DebugType=None -p:DebugSymbols=false -o "$out\sensors"
    & "$PSScriptRoot\wordmark.ps1"
    Copy-Item packaging\wallpapers "$out\wallpapers" -Recurse -Force
    cargo build --locked --release --bin overlay
    Copy-Item target/release/overlay.exe "$out\StatFin.exe"
    & $iscc /Qp packaging\sensors.iss
    & $iscc /Qp packaging\setup.iss
} finally {Pop-Location}
