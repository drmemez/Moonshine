<#
Records test sessions for reading afterwards. While moonshine-runtime.exe runs it keeps
the game's frame log, the graphics card's sensors and the CPU and memory
once a second; at any time it notes every change to the game's settings.ini
and the launcher's config, with the time and the old and new values. It
reads only: nothing on the PC is changed and nothing is sent anywhere.

It can start before Moonshine is installed: -Package names the folder the
setup file installs to, and the settings and log are found once they exist.

Stops after -Hours, on Ctrl+C, or when a file named "stop" appears in the
output folder.
#>
param(
    [string]$Package = (Join-Path $env:LOCALAPPDATA 'Moonshine'),
    [string]$Out,
    [double]$Hours = 6
)
$ErrorActionPreference = 'Stop'

$Package = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Package)
if (-not $Out) {
    $Out = Join-Path $PSScriptRoot ('..\..\recordings\' + (Get-Date -Format 'yyyy-MM-dd_HHmm'))
}
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
New-Item -ItemType Directory -Force -Path (Join-Path $Out 'snapshots') | Out-Null
$benchDir = Join-Path $Package 'benchmarks'

# A portable copy keeps its config and logs beside the app, an installed one in
# the roaming folder. First start writes the config, and can move the data folder.
function Update-Paths {
    $base = Join-Path $env:APPDATA 'com.memez.moonshine'
    foreach ($marker in 'launcher-config.json', 'moonshine-portable.txt') {
        if (Test-Path -LiteralPath (Join-Path $Package $marker)) { $base = $Package }
    }
    $script:configPath = Join-Path $base 'launcher-config.json'
    $script:logPath = Join-Path $base 'logs\moonshine.log'
    $cacheDir = Join-Path $base 'cache'
    $dataDir = Join-Path $base 'data'
    try {
        $config = [IO.File]::ReadAllText($configPath) | ConvertFrom-Json
        if ($config.paths.cacheDir) { $cacheDir = $config.paths.cacheDir }
        if ($config.paths.dataDir) { $dataDir = $config.paths.dataDir }
    } catch { }
    $script:settingsPath = Join-Path $dataDir '7952987A\settings.ini'
    $script:framesPath = Join-Path $cacheDir 'session-frames.csv'
    $script:gpuJsonPath = Join-Path $cacheDir 'session-gpu.json'
}
Update-Paths

# NVIDIA cards are read through the driver's own library once a second, in
# this process: nvidia-smi buffers its file and loses the tail when stopped.
$nvml = $false
try {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class RecorderNvml {
    [StructLayout(LayoutKind.Sequential)] struct Utilization { public uint Gpu; public uint Memory; }
    [StructLayout(LayoutKind.Sequential)] struct Memory { public ulong Total; public ulong Free; public ulong Used; }
    [DllImport("nvml.dll")] static extern int nvmlInit_v2();
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetHandleByIndex_v2(uint index, out IntPtr device);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetName(IntPtr device, byte[] name, uint length);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetTemperature(IntPtr device, int sensor, out uint value);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetPowerUsage(IntPtr device, out uint milliwatts);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetEnforcedPowerLimit(IntPtr device, out uint milliwatts);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetClockInfo(IntPtr device, int type, out uint mhz);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetUtilizationRates(IntPtr device, out Utilization value);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetMemoryInfo(IntPtr device, out Memory value);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetFanSpeed(IntPtr device, out uint percent);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetPerformanceState(IntPtr device, out int state);
    [DllImport("nvml.dll")] static extern int nvmlDeviceGetCurrentClocksThrottleReasons(IntPtr device, out ulong reasons);
    static IntPtr device;
    public const string Header = "time,temp_c,power_w,power_limit_w,core_mhz,mem_mhz,gpu_busy_pct,mem_busy_pct,vram_used_mb,fan_pct,pstate,clock_limit_reasons";
    public static string Name;
    public static bool Open() {
        try {
            if (nvmlInit_v2() != 0 || nvmlDeviceGetHandleByIndex_v2(0, out device) != 0) return false;
            byte[] name = new byte[96];
            if (nvmlDeviceGetName(device, name, 96) == 0) Name = System.Text.Encoding.ASCII.GetString(name).TrimEnd('\0');
            return true;
        } catch { return false; }
    }
    static string Cell(int result, string value) { return result == 0 ? value : ""; }
    public static string Line(string time) {
        uint temp, power, limit, core, mem, fan; int state; ulong reasons; Utilization use; Memory vram;
        return string.Join(",", new string[] {
            time,
            Cell(nvmlDeviceGetTemperature(device, 0, out temp), temp.ToString()),
            Cell(nvmlDeviceGetPowerUsage(device, out power), (power / 1000.0).ToString("0.0", System.Globalization.CultureInfo.InvariantCulture)),
            Cell(nvmlDeviceGetEnforcedPowerLimit(device, out limit), (limit / 1000.0).ToString("0", System.Globalization.CultureInfo.InvariantCulture)),
            Cell(nvmlDeviceGetClockInfo(device, 0, out core), core.ToString()),
            Cell(nvmlDeviceGetClockInfo(device, 2, out mem), mem.ToString()),
            Cell(nvmlDeviceGetUtilizationRates(device, out use), use.Gpu.ToString()),
            Cell(nvmlDeviceGetUtilizationRates(device, out use), use.Memory.ToString()),
            Cell(nvmlDeviceGetMemoryInfo(device, out vram), (vram.Used >> 20).ToString()),
            Cell(nvmlDeviceGetFanSpeed(device, out fan), fan.ToString()),
            Cell(nvmlDeviceGetPerformanceState(device, out state), "P" + state),
            Cell(nvmlDeviceGetCurrentClocksThrottleReasons(device, out reasons), "0x" + reasons.ToString("x"))
        });
    }
}
'@
    $nvml = [RecorderNvml]::Open()
} catch { $nvml = $false }

function Get-Stamp { Get-Date -Format 'yyyy-MM-dd HH:mm:ss.fff' }

function Add-Line([string]$path, [string]$line) {
    [IO.File]::AppendAllText($path, $line + "`r`n")
}

function ConvertTo-Cell([string]$text) {
    '"' + ($text -replace '"', '""') + '"'
}

$eventsPath = Join-Path $Out 'events.csv'
$changesPath = Join-Path $Out 'changes.csv'
Add-Line $eventsPath 'time,event,detail'
Add-Line $changesPath 'time,file,key,old,new'

function Write-Event([string]$what, [string]$detail) {
    Add-Line $eventsPath ((Get-Stamp) + ',' + $what + ',' + (ConvertTo-Cell $detail))
}

function Read-Ini([string]$path) {
    $values = @{}
    if (-not (Test-Path -LiteralPath $path)) { return $values }
    $section = ''
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        $text = $line.Trim()
        if ($text -match '^\[(.+)\]$') { $section = $Matches[1] + '.'; continue }
        if ($text -match '^([^;#=][^=]*)=(.*)$') { $values[$section + $Matches[1].Trim()] = $Matches[2].Trim() }
    }
    $values
}

function Add-Flat($node, [string]$prefix, [hashtable]$values) {
    if ($node -is [System.Management.Automation.PSCustomObject]) {
        foreach ($property in $node.PSObject.Properties) { Add-Flat $property.Value ($prefix + $property.Name + '.') $values }
    } elseif ($node -is [array]) {
        $values[$prefix.TrimEnd('.')] = (@($node) | ForEach-Object { "$_" }) -join ';'
    } else {
        $values[$prefix.TrimEnd('.')] = "$node"
    }
}

function Read-Json([string]$path) {
    $values = @{}
    if (-not (Test-Path -LiteralPath $path)) { return $values }
    try { $root = [IO.File]::ReadAllText($path) | ConvertFrom-Json } catch { return $values }
    Add-Flat $root '' $values
    $values
}

# A file is read again only when its write time moves; a half-written file
# that does not parse is tried again on the next pass.
$watched = @(
    @{ Name = 'settings.ini'; Path = $settingsPath; Kind = 'ini'; Stamp = $null; Values = @{} },
    @{ Name = 'launcher-config.json'; Path = $configPath; Kind = 'json'; Stamp = $null; Values = @{} }
)

function Update-Watched([bool]$first) {
    $watched[0].Path = $settingsPath
    $watched[1].Path = $configPath
    foreach ($file in $watched) {
        if (-not (Test-Path -LiteralPath $file.Path)) { continue }
        $stamp = (Get-Item -LiteralPath $file.Path).LastWriteTimeUtc
        if ($stamp -eq $file.Stamp) { continue }
        try {
            if ($file.Kind -eq 'ini') { $values = Read-Ini $file.Path } else { $values = Read-Json $file.Path }
        } catch { continue }
        if ($file.Kind -eq 'json' -and $values.Count -eq 0) { continue }
        $file.Stamp = $stamp
        $copy = Join-Path $Out ('snapshots\' + (Get-Date -Format 'HHmmss.fff') + '-' + $file.Name)
        Copy-Item -LiteralPath $file.Path -Destination $copy
        if (-not $first) {
            $keys = @($file.Values.Keys) + @($values.Keys) | Sort-Object -Unique
            foreach ($key in $keys) {
                $old = "$($file.Values[$key])"
                $new = "$($values[$key])"
                if ($old -ne $new) {
                    Add-Line $changesPath ((Get-Stamp) + ',' + $file.Name + ',' + (ConvertTo-Cell $key) + ',' + (ConvertTo-Cell $old) + ',' + (ConvertTo-Cell $new))
                }
            }
        }
        $file.Values = $values
    }
}

$session = 0
$current = $null

function Start-Recording {
    $script:session++
    $dir = Join-Path $Out ('session-{0:D2}' -f $script:session)
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $command = ''
    try { $command = (Get-CimInstance Win32_Process -Filter "Name='moonshine-runtime.exe'" | Select-Object -First 1).CommandLine } catch { }
    $kind = 'play'
    if (-not $command) { $kind = 'closed before it could be read' }
    elseif ($command -match 'prepare-shaders') { $kind = 'shader preparation' }
    $logStart = 0
    if (Test-Path -LiteralPath $logPath) { $logStart = (Get-Item -LiteralPath $logPath).Length }
    $children = @()
    if ($nvml) { Add-Line (Join-Path $dir 'gpu.csv') ([RecorderNvml]::Header) }
    $counters = @(
        '\Processor Information(*)\% Processor Utility',
        '\Process(moonshine-runtime)\% Processor Time',
        '\Process(moonshine-runtime)\Private Bytes',
        '\Process(moonshine-runtime)\Working Set',
        '\Process(moonshine-runtime)\IO Read Bytes/sec',
        '\Memory\Available MBytes'
    ) | ForEach-Object { '"' + $_ + '"' }
    $children += Start-Process -FilePath 'typeperf' -WindowStyle Hidden -PassThru -ArgumentList (
        $counters + @('-si', '1', '-y', '-o', ('"' + (Join-Path $dir 'cpu.csv') + '"')))
    $script:current = @{ Dir = $dir; Kind = $kind; Started = Get-Date; LogStart = $logStart; Children = $children; Command = $command; Gpu = (Join-Path $dir 'gpu.csv') }
    Write-Event 'game started' ("session $script:session, $kind")
}

function Stop-Recording {
    $run = $script:current
    if (-not $run) { return }
    foreach ($child in $run.Children) {
        if ($child -and -not $child.HasExited) { Stop-Process -Id $child.Id -Force -ErrorAction SilentlyContinue }
    }
    $ended = Get-Date
    # The game flushes its frame log as it closes.
    Start-Sleep -Seconds 2
    $framesLast = $null
    if ((Test-Path -LiteralPath $framesPath) -and (Get-Item -LiteralPath $framesPath).LastWriteTime -ge $run.Started) {
        Copy-Item -LiteralPath $framesPath -Destination (Join-Path $run.Dir 'frames.csv')
        $framesLast = (Get-Item -LiteralPath $framesPath).LastWriteTime
    }
    if ((Test-Path -LiteralPath $gpuJsonPath) -and (Get-Item -LiteralPath $gpuJsonPath).LastWriteTime -ge $run.Started) {
        Copy-Item -LiteralPath $gpuJsonPath -Destination (Join-Path $run.Dir 'session-gpu.json')
    }
    if (Test-Path -LiteralPath $logPath) {
        $stream = [IO.File]::Open($logPath, 'Open', 'Read', 'ReadWrite')
        try {
            $start = [Math]::Min($run.LogStart, $stream.Length)
            [void]$stream.Seek($start, 'Begin')
            $part = [IO.File]::Create((Join-Path $run.Dir 'moonshine.log'))
            try { $stream.CopyTo($part) } finally { $part.Dispose() }
        } finally { $stream.Dispose() }
    }
    if (Test-Path -LiteralPath $settingsPath) { Copy-Item -LiteralPath $settingsPath -Destination (Join-Path $run.Dir 'settings-at-end.ini') }
    $dumps = @()
    foreach ($folder in @((Join-Path $env:LOCALAPPDATA 'CrashDumps'), (Join-Path $Package 'logs'))) {
        if (Test-Path -LiteralPath $folder) {
            $dumps += Get-ChildItem -LiteralPath $folder -Filter '*.dmp' | Where-Object { $_.LastWriteTime -ge $run.Started } | ForEach-Object { $_.FullName }
        }
    }
    $bench = $null
    if (Test-Path -LiteralPath $benchDir) {
        $bench = Get-ChildItem -LiteralPath $benchDir -Directory | Where-Object { $_.LastWriteTime -ge $run.Started } |
            Sort-Object LastWriteTime | Select-Object -Last 1 | ForEach-Object { $_.FullName }
    }
    $meta = [ordered]@{
        session = $script:session
        kind = $run.Kind
        command = $run.Command
        started = $run.Started.ToString('o')
        ended = $ended.ToString('o')
        framesLastWrite = if ($framesLast) { $framesLast.ToString('o') } else { $null }
        benchmarkRun = $bench
        crashDumps = $dumps
    }
    [IO.File]::WriteAllText((Join-Path $run.Dir 'session.json'), ($meta | ConvertTo-Json))
    $detail = "session $script:session, " + [int]($ended - $run.Started).TotalSeconds + ' s'
    if ($dumps.Count) { $detail += ', crash dump: ' + ($dumps -join '; ') }
    Write-Event 'game closed' $detail
    $script:current = $null
}

$deadline = (Get-Date).AddHours($Hours)
Write-Event 'recording started' "package $Package; settings $settingsPath; frames $framesPath"
$plan = ''
try { $plan = (powercfg /getactivescheme) -join ' ' } catch { }
$card = 'no NVIDIA readings'
if ($nvml) { $card = [RecorderNvml]::Name }
Write-Event 'system' ("power plan: $plan; graphics readings: $card")
Update-Watched $true
Write-Host "Recording to $Out. Start the game whenever you like; create a file named stop there to end."
try {
    while ((Get-Date) -lt $deadline -and -not (Test-Path -LiteralPath (Join-Path $Out 'stop'))) {
        $running = Get-Process -Name moonshine-runtime -ErrorAction SilentlyContinue
        if ($running -and -not $current) { Start-Recording }
        elseif (-not $running -and $current) { Stop-Recording }
        if (-not $current) { Update-Paths }
        Update-Watched $false
        if ($current -and $nvml) { Add-Line $current.Gpu ([RecorderNvml]::Line((Get-Stamp))) }
        Start-Sleep -Milliseconds 1000
    }
} finally {
    Stop-Recording
    Write-Event 'recording stopped' ''
}
