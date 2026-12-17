# Run from PowerShell 7 on Windows 11 with NVIDIA drivers, after cargo build --release.
param(
    [ValidateRange(5,3600)][int]$Seconds = 60,
    [string]$Csv = (Join-Path $PSScriptRoot '..\target\measurements.csv'),
    [ValidateRange(20,1000)][int]$GpuPollMs = 100,
    [switch]$NoCpuTemp
)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path (Join-Path $PSScriptRoot '..\target\release\hardware-monitor.exe')).Path
$counters = [Collections.Generic.List[Diagnostics.PerformanceCounter]]::new()
function New-MetricCounter([string]$category, [string]$counter, [string]$instance='') {
    $metric = [Diagnostics.PerformanceCounter]::new($category,$counter,$instance)
    $counters.Add($metric)
    [void]$metric.NextSample()
    return $metric
}
function New-AppCounters([Diagnostics.Process]$process) {
    $instance = "$($process.ProcessName):$($process.Id)"
    return @{
        Cpu = New-MetricCounter 'Process V2' '% Processor Time' $instance
        Ws = New-MetricCounter 'Process V2' 'Working Set' $instance
        PrivateWs = New-MetricCounter 'Process V2' 'Working Set - Private' $instance
    }
}
function Read-AppCounters($metrics) {
    if (!$metrics) { return @{Ticks=0L; Ws=0; PrivateWs=0} }
    return @{
        Ticks = $metrics.Cpu.NextSample().RawValue
        Ws = $metrics.Ws.NextSample().RawValue / 1MB
        PrivateWs = $metrics.PrivateWs.NextSample().RawValue / 1MB
    }
}
function Start-MeasurementProcess([string]$path, [string]$arguments) {
    $info = [Diagnostics.ProcessStartInfo]::new($path,$arguments)
    $info.StandardOutputEncoding = [Text.Encoding]::UTF8
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    return [Diagnostics.Process]::Start($info)
}
function Read-Frame([Diagnostics.Process]$process) {
    foreach ($label in 'CPU','GPU','RAM','VRAM') {
        $pending = $process.StandardOutput.ReadLineAsync()
        if (!$pending.Wait(5000) -or $pending.Result -notmatch "^$label\s") {throw "Missing line $label"}
        $pending.Result
    }
}
$os = Get-CimInstance Win32_OperatingSystem
$usableBytes = $os.TotalVisibleMemorySize * 1KB
$installedGiB = (Get-CimInstance Win32_PhysicalMemory | Measure-Object -Property Capacity -Sum).Sum / 1GB
$logical = (Get-CimInstance Win32_ComputerSystem).NumberOfLogicalProcessors
$mhz = Get-ItemPropertyValue -LiteralPath 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0' -Name '~MHz'
$oldHelpers = @(Get-Process CpuTemperature -ErrorAction SilentlyContinue | ForEach-Object Id)
$rows = [Collections.Generic.List[object]]::new()
$clock = [Diagnostics.Stopwatch]::StartNew()
try {
    $idle = New-MetricCounter 'Processor' '% Idle Time' '_Total'
    $usage = New-MetricCounter 'Processor' '% Processor Time' '_Total'
    $perf = New-MetricCounter 'Processor Information' '% Processor Performance' '_Total'
    $available = New-MetricCounter 'Memory' 'Available Bytes'
    $smiPath = (Get-Command nvidia-smi.exe -CommandType Application).Source
    $opts = if ($NoCpuTemp) {'--no-cpu-temp'} else {''}
    $app = Start-MeasurementProcess $exe $opts
    $appStats = New-AppCounters $app
    $helperStats = $null
    for ($i=0; $i -lt 30; $i++) {
        $frame = Read-Frame $app
        if ($NoCpuTemp) {break}
        if ($frame[0] -match '\d+°C') {
            $helpers = @(Get-Process CpuTemperature -ErrorAction SilentlyContinue | Where-Object {$_.Id -notin $oldHelpers})
            if ($helpers.Count -ne 1) {throw 'Could not identify a unique CpuTemperature process'}
            $helperStats = New-AppCounters $helpers[0]
            break
        }
    }
    if (!$NoCpuTemp -and !$helperStats) {throw 'CPU sensor unavailable. Check UAC and PawnIO.'}
    $smi = Start-MeasurementProcess $smiPath "-i 0 --query-gpu=timestamp,utilization.gpu,temperature.gpu,power.draw,memory.used,memory.total --format=csv,noheader,nounits -lms $GpuPollMs"
    $stream = $smi.StandardOutput.ReadToEndAsync()
    # Discard warm-up frames, then prime all interval counters.
    for ($i=0;$i -lt 4;$i++) {
        $null = Read-Frame $app
        $prevTime = $clock.Elapsed.TotalSeconds
        $null = $idle.NextValue()
        $null = $usage.NextValue()
        $null = $perf.NextValue()
        $prevApp = Read-AppCounters $appStats
        $prevHelper = Read-AppCounters $helperStats
    }
    for ($i=1;$i -le $Seconds;$i++) {
        $frame = Read-Frame $app
        $now = $clock.Elapsed.TotalSeconds
        $stamp = [DateTime]::Now
        $busyRef = 100 - $idle.NextValue()
        $cpuRef = $usage.NextValue()
        $ghzRef = $mhz * $perf.NextValue() / 100000
        $ramRef = ($usableBytes - $available.NextSample().RawValue) / 1GB
        $main = Read-AppCounters $appStats
        $helper = Read-AppCounters $helperStats
        $dt = $now - $prevTime
        $denominator = $dt * $logical * 100000
        $mainPct = ($main.Ticks - $prevApp.Ticks) / $denominator
        $helperPct = ($helper.Ticks - $prevHelper.Ticks) / $denominator
        if ($frame[0] -notmatch '^CPU\s+(\d+)%\s+(\d+|--)°C\s+([\d.]+) GHz\s+([\d.]+|--) W$') {throw $frame[0]}
        $cpuPct = [int]$Matches[1]
        $temp = $Matches[2]
        $ghz = [double]$Matches[3]
        $cpuWatts = $Matches[4]
        if ($frame[1] -notmatch '^GPU\s+(\d+)%\s+(\d+)°C\s+([\d.]+) W$') {throw $frame[1]}
        $gpuPct = [int]$Matches[1]
        $gpuTemp = [int]$Matches[2]
        $gpuWatts = [double]$Matches[3]
        if ($frame[2] -notmatch '^RAM\s+([\d.]+) / ([\d.]+) GB$') {throw $frame[2]}
        $ram = [double]$Matches[1]
        $ramTotal = [double]$Matches[2]
        if ($frame[3] -notmatch '^VRAM\s+([\d.]+) / ([\d.]+) GB$') {throw $frame[3]}
        $rows.Add([pscustomobject][ordered]@{
            Time=$stamp.ToString('yyyy-MM-ddTHH:mm:ss.fff'); IntervalMs=[math]::Round(1000*$dt,3)
            CpuPct=$cpuPct; WindowsCpuPct=[math]::Round($cpuRef,3); CpuC=$temp; WindowsBusyPct=[math]::Round($busyRef,3)
            CpuWatts=$cpuWatts; GHz=$ghz; WindowsGHz=[math]::Round($ghzRef,4)
            RamGiB=$ram; WindowsRamGiB=[math]::Round($ramRef,4); RamTotalGiB=$ramTotal; InstalledGiB=$installedGiB
            GpuPct=$gpuPct; GpuC=$gpuTemp; Watts=$gpuWatts; VramGiB=[double]$Matches[1]; VramTotalGiB=[double]$Matches[2]
            RustCpuPct=[math]::Round($mainPct,5); HelperCpuPct=[math]::Round($helperPct,5)
            TotalCpuPct=[math]::Round($mainPct+$helperPct,5)
            RustWsMiB=$main.Ws; HelperWsMiB=$helper.Ws; TotalWsMiB=$main.Ws+$helper.Ws
            RustPrivateWsMiB=$main.PrivateWs; HelperPrivateWsMiB=$helper.PrivateWs; TotalPrivateWsMiB=$main.PrivateWs+$helper.PrivateWs
        })
        $prevTime=$now
        $prevApp=$main
        $prevHelper=$helper
        if ($i % 10 -eq 0) {Write-Host "$i/$Seconds  $frame"}
    }
    Start-Sleep -Milliseconds 250
} finally {
    foreach ($proc in $app,$smi) {
        if (!$proc) {continue}
        if (!$proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
        $proc.Dispose()
    }
    foreach ($counter in $counters) { $counter.Dispose() }
}
$gpuRows = @(foreach ($line in $stream.Result.Split([char]10)) {
    $fields = $line.Trim() -split ',\s*'
    if ($fields.Length -ne 6) {continue}
    [pscustomobject]@{
        Time = [DateTime]::ParseExact($fields[0],'yyyy/MM/dd HH:mm:ss.fff',[cultureinfo]::InvariantCulture)
        SmiGpuPct = [double]$fields[1]; SmiGpuC = [double]$fields[2]; SmiWatts = [double]$fields[3]
        SmiVramMiB = [double]$fields[4]; SmiTotalMiB = [double]$fields[5]
    }
})
if (!$gpuRows.Count) { throw 'No nvidia-smi samples' }
$j=0
foreach ($row in $rows) {
    $when=[datetime]::Parse($row.Time,[cultureinfo]::InvariantCulture)
    while ($j+1 -lt $gpuRows.Count -and [math]::Abs(($gpuRows[$j+1].Time-$when).TotalMilliseconds) -lt [math]::Abs(($gpuRows[$j].Time-$when).TotalMilliseconds)) { $j++ }
    $ref=$gpuRows[$j]
    $row | Add-Member NoteProperty SmiOffsetMs ($ref.Time-$when).TotalMilliseconds
    foreach ($key in 'SmiGpuPct','SmiGpuC','SmiWatts','SmiVramMiB','SmiTotalMiB') {
        $row | Add-Member NoteProperty $key $ref.$key
    }
}
$rows | Export-Csv -LiteralPath $Csv -Encoding utf8
foreach ($name in 'IntervalMs','TotalCpuPct','TotalWsMiB','TotalPrivateWsMiB') {
    $rows | Measure-Object $name -Minimum -Average -Maximum | Select-Object Property,Minimum,Average,Maximum
}
