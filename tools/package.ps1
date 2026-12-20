$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $outputRoot=New-Item -ItemType Directory -Force -Path target\packaging
    $stage=New-Item -ItemType Directory -Path ("target\build-statfin-" + [guid]::NewGuid().ToString('N'))
    $out=New-Item -ItemType Directory -Path "$stage\target\packaging"
    $manifest=cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    $version=($manifest.packages | Where-Object name -eq 'hardware-monitor').version
    if (!$version) {throw 'Missing StatFin version'}
    $iscc=Join-Path $outputRoot.FullName 'inno\ISCC.exe'
    if (!(Test-Path $iscc)) {$iscc=(Get-Command ISCC.exe -CommandType Application).Source}
    $lock=(Resolve-Path packaging/win-x64.lock.json).Path
    dotnet publish sensors/CpuTemperature.csproj -c Release -r win-x64 --self-contained true "-p:NuGetLockFilePath=$lock" -p:RestoreLockedMode=true -p:DebugType=None -p:DebugSymbols=false -o "$out\sensors"
    # Ship notices from the exact runtime pack used for this self-contained build.
    $runtime=(Get-Content "$out\sensors\CpuTemperature.runtimeconfig.json" -Raw | ConvertFrom-Json).runtimeOptions.includedFrameworks |
        Where-Object name -eq 'Microsoft.NETCore.App'
    $packages=(Get-Content sensors\obj\project.assets.json -Raw | ConvertFrom-Json -AsHashtable).packageFolders.Keys
    $runtimeDir=$packages | ForEach-Object { Join-Path $_ "microsoft.netcore.app.runtime.win-x64\$($runtime.version)" } |
        Where-Object {Test-Path -LiteralPath "$_\LICENSE.TXT"} | Select-Object -First 1
    if (!$runtimeDir) {throw 'Cannot locate .NET runtime notices'}
    Copy-Item "$runtimeDir\LICENSE.TXT" "$out\sensors\dotnet-LICENSE.txt"
    Copy-Item "$runtimeDir\THIRD-PARTY-NOTICES.TXT" "$out\sensors\dotnet-THIRD-PARTY-NOTICES.txt"
    $hidVersion=(Get-Content $lock -Raw | ConvertFrom-Json -AsHashtable).dependencies['net10.0-windows7.0'].HidSharp.resolved
    $hidLicense=$packages | ForEach-Object { Join-Path $_ "hidsharp\$hidVersion\LICENSE.txt" } |
        Where-Object {Test-Path -LiteralPath $_} | Select-Object -First 1
    if (!$hidLicense) {throw 'Cannot locate HidSharp license'}
    Copy-Item $hidLicense "$out\sensors\HidSharp-LICENSE.txt"
    Copy-Item packaging -Destination $stage.FullName -Recurse
    Copy-Item LICENSE,PRIVACY.md,THIRD-PARTY-NOTICES.md -Destination $stage.FullName
    Copy-Item packaging\wallpapers "$out\wallpapers" -Recurse -Force
    cargo build --locked --release --bin overlay
    Copy-Item target/release/overlay.exe "$out\StatFin.exe"
    & $iscc /Q "$stage\packaging\sensors.iss"
    & $iscc /Q "$stage\packaging\setup.iss"

    # Only application-owned files are candidates for signing.
    $files=@('StatFin.exe','sensors\CpuTemperature.exe','sensors\CpuTemperature.dll',
             'StatFin-Sensors.exe','StatFin-Setup-x64.exe')
    $hashes=foreach ($relative in $files) {
        $file=Get-Item (Join-Path $out.FullName $relative)
        $info=$file.VersionInfo
        if ($info.ProductName.Trim() -cne 'StatFin' -or $info.ProductVersion.Trim() -cne $version) {
            throw "Unexpected metadata on $relative ($($info.ProductName) $($info.ProductVersion))"
        }
        $hash=(Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($relative.Replace('\','/'))"
    }
    foreach ($relative in $files) {
        $dest=Join-Path $outputRoot.FullName $relative
        New-Item -ItemType Directory -Force -Path (Split-Path $dest -Parent) | Out-Null
        Copy-Item -LiteralPath (Join-Path $out.FullName $relative) -Destination $dest -Force
    }
    $hashes | Set-Content -Encoding ascii "$outputRoot\SHA256SUMS"
    Write-Output "StatFin $version unsigned build verified at $outputRoot"
} finally {Pop-Location}
