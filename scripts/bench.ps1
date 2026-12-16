#requires -Version 5.1

<#
.SYNOPSIS
Records a benchmark run: every frame's time plus CPU, GPU, memory, power and temperature samples.
.DESCRIPTION
Starts the launcher with a per-frame log (LARP_FRAME_LOG) and samples the system once a second while
moonshine-runtime.exe runs. It also records the game's input actions per mode (LARP_CONTROL_DUMP) in controls\. When the game exits it writes summary.md and summary.json beside the raw files in
benchmarks\<time>-<label>. Press Play in the launcher, play the route, then close the game normally.

Only frames while the game clock runs (not paused, not in menus or the front end) count toward the
summary when the build can tell. Real frames only: this build never generates frames.
.PARAMETER Label
A short name for the run, such as "city-drive-120".
.PARAMETER Launcher
The launcher to start. Defaults to Moonshine.exe beside this script, or one folder up (a release
keeps this script in scripts\).
.PARAMETER Summarize
Only rebuild the summary of an existing run folder.
.PARAMETER CpuProfile
Also samples where the game's threads and the layer's frame threads spend their CPU time
(LARP_PROFILE), into profile.csv; scripts\profile-report.py names it. Each sample stops a thread
for a few microseconds, so keep profiling runs apart from benchmark runs.
.PARAMETER CardTimes
Also times the graphics card's work by kind (LARP_CARD_TIMES): once a second the game log gets a
line of where the card's time went and how long it sat idle between submissions. The timestamps
cost a little card time, so keep these runs apart from benchmark runs too.
.EXAMPLE
.\bench.ps1 -Label city-drive-120
.EXAMPLE
.\bench.ps1 -Label city-profile -CpuProfile
.EXAMPLE
.\bench.ps1 -Label city-card -CardTimes
.EXAMPLE
.\bench.ps1 -Summarize .\benchmarks\20261216-101500-city-drive-120
#>
[CmdletBinding()]
param(
    [string]$Label = 'run',
    [string]$Launcher,
    [string]$OutDir,
    [string]$Summarize,
    [switch]$CpuProfile,
    [switch]$CardTimes
)

$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $Launcher) {
    $Launcher = Join-Path $here 'Moonshine.exe'
    $up = Join-Path (Split-Path -Parent $here) 'Moonshine.exe'
    if (-not (Test-Path -LiteralPath $Launcher) -and (Test-Path -LiteralPath $up)) { $Launcher = $up }
}
if (-not $OutDir) { $OutDir = Join-Path (Split-Path -Parent $Launcher) 'benchmarks' }
$invariant = [Globalization.CultureInfo]::InvariantCulture

function Get-Percentile([double[]]$sorted, [double]$q) {
    if ($sorted.Count -eq 0) { return [double]::NaN }
    $i = [Math]::Min($sorted.Count - 1, [Math]::Max(0, [int][Math]::Ceiling($q * $sorted.Count) - 1))
    return $sorted[$i]
}

function Get-Real([double[]]$values) {
    return [double[]]@($values | Where-Object { -not [double]::IsNaN($_) })
}

function Get-Mean([double[]]$values) {
    $values = Get-Real $values
    if ($values.Count -eq 0) { return [double]::NaN }
    return ($values | Measure-Object -Average).Average
}

function Get-Max([double[]]$values) {
    $values = Get-Real $values
    if ($values.Count -eq 0) { return [double]::NaN }
    return ($values | Measure-Object -Maximum).Maximum
}

function Get-Min([double[]]$values) {
    $values = Get-Real $values
    if ($values.Count -eq 0) { return [double]::NaN }
    return ($values | Measure-Object -Minimum).Minimum
}

function Format-Number($value, [int]$digits = 1) {
    if ($null -eq $value -or [double]::IsNaN([double]$value)) { return 'n/a' }
    return ([double]$value).ToString("F$digits", $invariant)
}

function Read-Number([string]$text) {
    $value = 0.0
    if ([double]::TryParse($text.Trim(), [Globalization.NumberStyles]::Float, $invariant, [ref]$value)) { return $value }
    return [double]::NaN
}

# CPU time per counted frame by who owns the thread, from the totals frames.csv carries once a
# second. A span between two such rows is used only if every frame in it counts. The layer's
# submissions on game threads are wall time, so the game's share is a lower bound and the
# layer's an upper one.
function Get-CpuSplit($rows, [bool]$knowsPlay) {
    $at = @(for ($i = 0; $i -lt $rows.Count; $i++) { if ($rows[$i].cpu_ms) { $i } })
    if ($at.Count -lt 2) { return $null }
    $cpu = 0.0; $cycles = 0.0; $title = 0.0; $layer = 0.0; $submit = 0.0; $frames = 0; $frameMs = 0.0
    for ($k = 1; $k -lt $at.Count; $k++) {
        $a = $rows[$at[$k - 1]]; $b = $rows[$at[$k]]
        $span = @($rows[($at[$k - 1] + 1)..$at[$k]])
        if ($knowsPlay -and @($span | Where-Object { $_.in_play -ne '1' }).Count -gt 0) { continue }
        $cpu += (Read-Number $b.cpu_ms) - (Read-Number $a.cpu_ms)
        $cycles += (Read-Number $b.cycles) - (Read-Number $a.cycles)
        $title += (Read-Number $b.title_cycles) - (Read-Number $a.title_cycles)
        $layer += (Read-Number $b.layer_cycles) - (Read-Number $a.layer_cycles)
        $submit += (Read-Number $b.submit_on_title_ms) - (Read-Number $a.submit_on_title_ms)
        $frames += $span.Count
        $frameMs += ($span | ForEach-Object { Read-Number $_.frame_ms } | Measure-Object -Sum).Sum
    }
    if ($frames -eq 0 -or -not ($cycles -gt 0)) { return $null }
    $process = $cpu / $frames
    $titleMs = $process * $title / $cycles
    $layerMs = $process * $layer / $cycles
    $submitMs = $submit / $frames
    $ours = $layerMs + $submitMs
    [ordered]@{
        frames = $frames
        process_ms = $process
        game_ms = [Math]::Max(0.0, $titleMs - $submitMs)
        layer_frame_threads_ms = $layerMs
        layer_submit_on_game_threads_ms = $submitMs
        layer_ms = $ours
        layer_pct_of_frame_time = 100 * $ours / ($frameMs / $frames)
        layer_pct_of_process_cpu = 100 * $ours / $process
        other_ms = [Math]::Max(0.0, $process - $titleMs - $layerMs)
    }
}

function Get-FrameStats([string]$run) {
    $rows = Import-Csv -LiteralPath (Join-Path $run 'frames.csv')
    if ($rows.Count -eq 0) { throw "No frames in $run\frames.csv." }
    $knowsPlay = @($rows | Where-Object { $_.in_play -ne '' }).Count -gt 0
    $used = if ($knowsPlay) { @($rows | Where-Object { $_.in_play -eq '1' }) } else { $rows }
    $scope = if ($knowsPlay) { 'frames while the game clock ran and the game had the focus' } else { 'all frames (this build cannot tell menus from play)' }
    if ($used.Count -eq 0) { throw 'No frames while the game clock ran.' }

    $ms = [double[]]($used | ForEach-Object { Read-Number $_.frame_ms })
    $sorted = [double[]]($ms | Sort-Object)
    $mean = Get-Mean $ms
    $variance = ($ms | ForEach-Object { ($_ - $mean) * ($_ - $mean) } | Measure-Object -Average).Average
    $steps = for ($i = 1; $i -lt $ms.Count; $i++) { [Math]::Abs($ms[$i] - $ms[$i - 1]) }
    $slowest = [double[]]($ms | Sort-Object -Descending)
    $onePct = [Math]::Max(1, [int][Math]::Floor($ms.Count / 100))
    $tenthPct = [Math]::Max(1, [int][Math]::Floor($ms.Count / 1000))

    # The frame limiter waiting at least half a millisecond means the cap, not the hardware, set the pace.
    $capped = @($used | Where-Object { (Read-Number $_.frame_wait_ms) -ge 0.5 -or (Read-Number $_.reflex_ms) -ge 0.5 }).Count
    $psoFrames = @($used | Where-Object { (Read-Number $_.pso_wait_ms) -gt 0 }).Count

    [ordered]@{
        scope = $scope
        frames = $ms.Count
        seconds = [Math]::Round(($ms | Measure-Object -Sum).Sum / 1000, 1)
        avg_fps = 1000 / $mean
        p1_low_fps = 1000 / (Get-Percentile $sorted 0.99)
        p01_low_fps = 1000 / (Get-Percentile $sorted 0.999)
        avg_of_slowest_1pct_fps = 1000 / (Get-Mean ($slowest | Select-Object -First $onePct))
        avg_of_slowest_01pct_fps = 1000 / (Get-Mean ($slowest | Select-Object -First $tenthPct))
        frame_ms_median = Get-Percentile $sorted 0.5
        frame_ms_p99 = Get-Percentile $sorted 0.99
        frame_ms_max = $sorted[-1]
        frame_ms_stddev = [Math]::Sqrt($variance)
        frame_to_frame_change_ms_avg = Get-Mean ([double[]]$steps)
        frames_over_2x_median = @($ms | Where-Object { $_ -gt 2 * (Get-Percentile $sorted 0.5) }).Count
        prep_ms_median = Get-Percentile ([double[]]($used | ForEach-Object { Read-Number $_.prep_ms } | Sort-Object)) 0.5
        draws_median = Get-Percentile ([double[]]($used | ForEach-Object { Read-Number $_.draws } | Sort-Object)) 0.5
        cap_limited_share = $capped / $used.Count
        frames_waiting_on_pipelines = $psoFrames
        cpu_split = Get-CpuSplit @($rows) $knowsPlay
    }
}

function Get-GpuStats([string]$run) {
    $path = Join-Path $run 'gpu.csv'
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    $lines = Get-Content -LiteralPath $path | Where-Object { $_ -and $_ -notmatch '^timestamp' }
    if (-not $lines) { return $null }
    $cols = $lines | ForEach-Object { , ($_ -split ',') }
    $col = { param($i) [double[]]($cols | ForEach-Object { Read-Number (($_[$i]) -replace '[^0-9.]', '') } | Where-Object { -not [double]::IsNaN($_) }) }
    $util = & $col 1; $watts = & $col 2; $temp = & $col 3; $clock = & $col 4; $used = & $col 5; $total = & $col 6; $fan = & $col 7
    # Older runs have no throttle columns. "Active" means the card cut its clocks for heat that second.
    $known = @($cols | Where-Object { $_.Count -ge 10 })
    $hot = @($known | Where-Object { $_[8].Trim() -eq 'Active' -or $_[9].Trim() -eq 'Active' }).Count
    [ordered]@{
        gpu_util_avg = Get-Mean $util
        gpu_util_share_95 = if ($util.Count) { @($util | Where-Object { $_ -ge 95 }).Count / $util.Count } else { [double]::NaN }
        gpu_watts_avg = Get-Mean $watts
        gpu_watts_max = Get-Max $watts
        gpu_temp_c_max = Get-Max $temp
        gpu_clock_mhz_avg = Get-Mean $clock
        vram_mib_max = Get-Max $used
        vram_mib_total = if ($total.Count) { $total[0] } else { [double]::NaN }
        fan_pct_avg = Get-Mean $fan
        thermal_samples = $known.Count
        thermal_slowdown_seconds = $hot
    }
}

function Get-CpuStats([string]$run) {
    $path = Join-Path $run 'cpu.csv'
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    $rows = @(Import-Csv -LiteralPath $path)
    if ($rows.Count -lt 2) { return $null }
    $names = $rows[0].PSObject.Properties.Name
    $total = $names | Where-Object { $_ -match 'Processor\(_Total\)' } | Select-Object -First 1
    $cores = @($names | Where-Object { $_ -match 'Processor\(\d+\)' })
    $avail = $names | Where-Object { $_ -match 'Available MBytes' } | Select-Object -First 1
    $busiest = foreach ($row in $rows) {
        Get-Max ([double[]]($cores | ForEach-Object { Read-Number $row.$_ }))
    }
    [ordered]@{
        cpu_total_pct_avg = Get-Mean ([double[]]($rows | ForEach-Object { Read-Number $_.$total }))
        cpu_busiest_thread_pct_avg = Get-Mean ([double[]]$busiest)
        logical_processors = $cores.Count
        ram_available_mib_min = Get-Min ([double[]]($rows | ForEach-Object { Read-Number $_.$avail }))
    }
}

function Get-ProcessStats([string]$run) {
    $path = Join-Path $run 'process.csv'
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    $rows = @(Import-Csv -LiteralPath $path)
    if ($rows.Count -eq 0) { return $null }
    [ordered]@{
        game_private_mib_max = Get-Max ([double[]]($rows | ForEach-Object { Read-Number $_.private_mib }))
        game_working_set_mib_max = Get-Max ([double[]]($rows | ForEach-Object { Read-Number $_.working_set_mib }))
        game_threads_max = Get-Max ([double[]]($rows | ForEach-Object { Read-Number $_.threads }))
        game_handles_first = Read-Number $rows[0].handles
        game_handles_last = Read-Number $rows[-1].handles
    }
}

# Windows counts each process's video memory on every GPU vendor; one column per adapter.
function Get-VramStats([string]$run) {
    $path = Join-Path $run 'vram.csv'
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    $rows = @(Get-Content -LiteralPath $path | Select-Object -Skip 1 | ForEach-Object { , @($_ -split '","' | ForEach-Object { $_.Trim('"') }) })
    $sums = foreach ($row in $rows) {
        $values = [double[]]($row | Select-Object -Skip 1 | ForEach-Object { Read-Number $_ } | Where-Object { -not [double]::IsNaN($_) })
        if ($values.Count) { ($values | Measure-Object -Sum).Sum / 1MB }
    }
    if (-not $sums) { return $null }
    [ordered]@{ game_vram_mib_max = Get-Max ([double[]]$sums); game_vram_mib_avg = Get-Mean ([double[]]$sums) }
}

# What the guard for caps above 60 did, from the game's log lines.
function Get-GuardNote([string]$run) {
    $path = Join-Path $run 'game.log'
    if (-not (Test-Path -LiteralPath $path)) { return 'not known (no game log)' }
    $ahead = @(Select-String -LiteralPath $path -SimpleMatch 'the engine clock ran ahead of the wall clock').Count
    $held = Select-String -LiteralPath $path -SimpleMatch 'held at 60 until the cap changes' | Select-Object -First 1
    $off = Select-String -LiteralPath $path -SimpleMatch 'LARP_HIGH_RATE_GUARD=0' -Quiet
    if ($held) { return "held the cap at 60 (log: $($held.Line.Substring(0, [Math]::Min(27, $held.Line.Length))))" }
    if ($off) { return "off for this run; the game clock ran ahead in $ahead one-second windows" }
    if ($ahead -gt 0) { return "never held the cap; the game clock ran ahead in $ahead one-second windows" }
    return 'never held the cap'
}

function Write-Summary([string]$run) {
    $frames = Get-FrameStats $run
    $gpu = Get-GpuStats $run
    $cpu = Get-CpuStats $run
    $proc = Get-ProcessStats $run
    $vram = Get-VramStats $run
    $guard = Get-GuardNote $run

    # Which part of the PC set the pace: the cap, the GPU (busy 95% or more of the time), or else the CPU side.
    $bound = if ($frames.cap_limited_share -ge 0.5) { 'cap (the frame limiter waited on most frames)' }
        elseif ($gpu -and $gpu.gpu_util_share_95 -ge 0.5) { 'GPU (busy 95% or more in most samples)' }
        elseif ($gpu) { 'CPU or the translation layer (GPU under 95% busy in most samples)' }
        else { 'unknown (no GPU samples)' }
    $perWatt = if ($gpu -and $gpu.gpu_watts_avg -gt 0) { $frames.avg_fps / $gpu.gpu_watts_avg } else { [double]::NaN }

    $summary = [ordered]@{
        run = Split-Path -Leaf $run
        frames = $frames
        gpu = $gpu
        cpu = $cpu
        process = $proc
        video_memory = $vram
        limited_by = $bound
        guard_above_60 = $guard
        fps_per_gpu_watt = $perWatt
    }
    $summary | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $run 'summary.json') -Encoding UTF8

    $f = $frames
    $lines = @(
        "# Benchmark $($summary.run)",
        '',
        "Counted: $($f.scope), $($f.frames) frames over $($f.seconds) s.",
        '',
        '| Measure | Value |',
        '|---|---|',
        "| Average FPS | $(Format-Number $f.avg_fps) |",
        "| 1% low (99th percentile frame) | $(Format-Number $f.p1_low_fps) FPS |",
        "| 0.1% low (99.9th percentile frame) | $(Format-Number $f.p01_low_fps) FPS |",
        "| Average of slowest 1% / 0.1% | $(Format-Number $f.avg_of_slowest_1pct_fps) / $(Format-Number $f.avg_of_slowest_01pct_fps) FPS |",
        "| Frame time median / p99 / max | $(Format-Number $f.frame_ms_median 2) / $(Format-Number $f.frame_ms_p99 2) / $(Format-Number $f.frame_ms_max 2) ms |",
        "| Frame time standard deviation | $(Format-Number $f.frame_ms_stddev 2) ms |",
        "| Average change frame to frame | $(Format-Number $f.frame_to_frame_change_ms_avg 2) ms |",
        "| Frames over twice the median | $($f.frames_over_2x_median) |",
        "| Frames waiting on pipelines | $($f.frames_waiting_on_pipelines) |",
        "| Translation prep per frame (median) | $(Format-Number $f.prep_ms_median 2) ms |",
        "| Draws per frame (median) | $(Format-Number $f.draws_median 0) |",
        "| Limited by | $bound |",
        "| Guard for caps above 60 | $guard |"
    )
    if ($f.cpu_split) {
        $c = $f.cpu_split
        $lines += @(
            "| CPU per frame: whole process | $(Format-Number $c.process_ms 2) ms |",
            "| CPU per frame: game threads | $(Format-Number $c.game_ms 2) ms (at least) |",
            "| CPU per frame: this layer | $(Format-Number $c.layer_ms 2) ms at most ($(Format-Number $c.layer_frame_threads_ms 2) on its frame threads, $(Format-Number $c.layer_submit_on_game_threads_ms 2) on game threads): $(Format-Number $c.layer_pct_of_frame_time 1)% of frame time, $(Format-Number $c.layer_pct_of_process_cpu 1)% of the process's CPU |",
            "| CPU per frame: everything else | $(Format-Number $c.other_ms 2) ms (pipeline builds, audio decoding, the driver's and Windows' threads) |"
        )
    }
    if ($gpu) {
        $lines += @(
            "| GPU busy (average) | $(Format-Number $gpu.gpu_util_avg 0)% |",
            "| GPU power average / max | $(Format-Number $gpu.gpu_watts_avg 0) / $(Format-Number $gpu.gpu_watts_max 0) W |",
            "| GPU temperature max | $(Format-Number $gpu.gpu_temp_c_max 0) C |",
            "| GPU clock average | $(Format-Number $gpu.gpu_clock_mhz_avg 0) MHz |",
            "| GPU fan average | $(Format-Number $gpu.fan_pct_avg 0)% |",
            "| GPU thermal slowdown | $(if ($gpu.thermal_samples -eq 0) { 'n/a' } elseif ($gpu.thermal_slowdown_seconds -eq 0) { 'none' } else { "$($gpu.thermal_slowdown_seconds) of $($gpu.thermal_samples) seconds" }) |",
            "| VRAM max | $(Format-Number $gpu.vram_mib_max 0) of $(Format-Number $gpu.vram_mib_total 0) MiB |",
            "| FPS per GPU watt | $(Format-Number $perWatt 3) |"
        )
    }
    if ($cpu) {
        $lines += @(
            "| CPU total (average) | $(Format-Number $cpu.cpu_total_pct_avg 0)% of $($cpu.logical_processors) threads |",
            "| Busiest CPU thread (average) | $(Format-Number $cpu.cpu_busiest_thread_pct_avg 0)% |",
            "| Free RAM (lowest) | $(Format-Number $cpu.ram_available_mib_min 0) MiB |"
        )
    }
    if ($proc) {
        $lines += @(
            "| Game memory (private, max) | $(Format-Number $proc.game_private_mib_max 0) MiB |",
            "| Game handles first / last | $(Format-Number $proc.game_handles_first 0) / $(Format-Number $proc.game_handles_last 0) |"
        )
    }
    if ($vram) {
        $lines += "| Game video memory (dedicated, max) | $(Format-Number $vram.game_vram_mib_max 0) MiB |"
    }
    if ($proc -or $vram) {
        $lines += @(
            '',
            '## For a PortWatch Lab report',
            '',
            "Average FPS $(Format-Number $f.avg_fps), video memory $(if ($vram) { "$(Format-Number ($vram.game_vram_mib_max / 1024) 1) GiB" } else { 'not recorded' }), RAM $(if ($proc) { "$(Format-Number ($proc.game_working_set_mib_max / 1024) 1) GiB" } else { 'not recorded' }) (the game's peak use).",
            "The Lab counts runs at 1440p upscaled to 4K with DLSS or FSR on Quality, ray tracing on and no frame generation: Settings > Upscaling > Apply Lab settings. Attach this folder's frames.csv as the frame-time log."
        )
    }
    if ($gpu -and $gpu.thermal_slowdown_seconds -gt 0) {
        $lines += @('', "Warning: the GPU cut its clocks for heat in $($gpu.thermal_slowdown_seconds) second$(if ($gpu.thermal_slowdown_seconds -ne 1) { 's' }) of this run, so these numbers are below what it gives when cool. The Quiet goal or a lower cap keeps it cooler.")
    }
    if (Test-Path -LiteralPath (Join-Path $run 'profile.csv')) {
        $lines += @('', 'This run also sampled CPU time (profile.csv), which slows the sampled threads a little: compare its frame times with other profiling runs only.')
    }
    $lines += @(
        '',
        'Not recorded: CPU temperature and CPU power (Windows does not expose them without a sensor tool).',
        "'1% low' here is the 99th-percentile frame time; the F9 overlay's figure is the average of the slowest 1%, also listed above."
    )
    $lines | Set-Content -LiteralPath (Join-Path $run 'summary.md') -Encoding UTF8
    $lines | Write-Host
}

if ($Summarize) {
    Write-Summary (Resolve-Path -LiteralPath $Summarize).Path
    return
}

if (-not (Test-Path -LiteralPath $Launcher)) { throw "No launcher at $Launcher." }
if (Get-Process -Name moonshine-runtime -ErrorAction SilentlyContinue) { throw 'The game is already running. Close it first.' }
# A launcher already open would take this start over without the variables below.
if (Get-Process -Name moonshine -ErrorAction SilentlyContinue) { throw 'A launcher is open. Close it first.' }

$safe = ($Label -replace '[^A-Za-z0-9._-]', '-')
$run = Join-Path $OutDir ("{0}-{1}" -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $safe)
New-Item -ItemType Directory -Path $run -Force | Out-Null
$frameLog = Join-Path $run 'frames.csv'

# A portable copy keeps its logs beside Moonshine.exe; an installed one in AppData.
$launcherDir = Split-Path -Parent $Launcher
$portable = (Test-Path -LiteralPath (Join-Path $launcherDir 'launcher-config.json')) -or
    (Test-Path -LiteralPath (Join-Path $launcherDir 'moonshine-portable.txt'))
$logBase = if ($portable) { $launcherDir } else { Join-Path $env:APPDATA 'com.memez.moonshine' }
$launcherLog = Join-Path $logBase 'logs\moonshine.log'
$logStart = if (Test-Path -LiteralPath $launcherLog) { (Get-Item -LiteralPath $launcherLog).Length } else { 0 }

$env:LARP_FRAME_LOG = $frameLog
$env:LARP_CONTROL_DUMP = Join-Path $run 'controls'
if ($CpuProfile) { $env:LARP_PROFILE = Join-Path $run 'profile.csv' }
if ($CardTimes) { $env:LARP_CARD_TIMES = '1' }
try {
    Start-Process -FilePath $Launcher -WorkingDirectory (Split-Path -Parent $Launcher) | Out-Null
} finally {
    Remove-Item Env:LARP_FRAME_LOG, Env:LARP_CONTROL_DUMP, Env:LARP_PROFILE, Env:LARP_CARD_TIMES -ErrorAction SilentlyContinue
}

Write-Host "Recording to $run"
Write-Host 'Press Play in the launcher. Close the game normally when the route is done.'

# The launcher also starts moonshine-runtime.exe to prepare shaders; follow only the one that runs the game.
$game = $null
$deadline = (Get-Date).AddMinutes(15)
while (-not $game) {
    if ((Get-Date) -gt $deadline) { throw 'The game did not start within 15 minutes.' }
    Start-Sleep -Seconds 1
    $play = Get-CimInstance Win32_Process -Filter "Name = 'moonshine-runtime.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -match '\srun\s' } | Select-Object -First 1
    if ($play) { $game = Get-Process -Id $play.ProcessId -ErrorAction SilentlyContinue }
}
Write-Host "Game started (process $($game.Id)). Sampling once a second."

$samplers = @()
# Processor(*) includes the _Total instance.
$counters = @('\Processor(*)\% Processor Time', '\Memory\Available MBytes')
$samplers += Start-Process -FilePath typeperf -ArgumentList (@($counters | ForEach-Object { "`"$_`"" }) + @('-si', '1', '-f', 'CSV', '-o', "`"$(Join-Path $run 'cpu.csv')`"", '-y')) -WindowStyle Hidden -PassThru
$vramCounter = "\GPU Process Memory(pid_$($game.Id)_*)\Dedicated Usage"
$samplers += Start-Process -FilePath typeperf -ArgumentList @("`"$vramCounter`"", '-si', '1', '-f', 'CSV', '-o', "`"$(Join-Path $run 'vram.csv')`"", '-y') -WindowStyle Hidden -PassThru
# nvidia-smi's own logging buffers and loses its file when stopped, so it is queried once a sample.
$smi = Get-Command nvidia-smi -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
$gpuLog = Join-Path $run 'gpu.csv'
# The throttle_reasons names work on old drivers too; newer ones accept them beside clocks_event_reasons.
$query = 'timestamp,utilization.gpu,power.draw,temperature.gpu,clocks.gr,memory.used,memory.total,fan.speed,clocks_throttle_reasons.sw_thermal_slowdown,clocks_throttle_reasons.hw_thermal_slowdown'
if ($smi) {
    $query | Set-Content -LiteralPath $gpuLog -Encoding ASCII
} else {
    Write-Host 'No nvidia-smi: GPU load, power and temperature are not recorded on this PC.'
}

$processLog = Join-Path $run 'process.csv'
'time,private_mib,working_set_mib,threads,handles' | Set-Content -LiteralPath $processLog -Encoding ASCII
try {
    while (-not $game.HasExited) {
        $game.Refresh()
        $line = '{0},{1:F0},{2:F0},{3},{4}' -f (Get-Date -Format 'HH:mm:ss'), ($game.PrivateMemorySize64 / 1MB), ($game.WorkingSet64 / 1MB), $game.Threads.Count, $game.HandleCount
        Add-Content -LiteralPath $processLog -Value $line -Encoding ASCII
        if ($smi) {
            $sample = & $smi.Source "--query-gpu=$query" '--format=csv,noheader,nounits' 2>$null | Select-Object -First 1
            if ($sample) { Add-Content -LiteralPath $gpuLog -Value $sample -Encoding ASCII }
        }
        Start-Sleep -Seconds 1
    }
} finally {
    foreach ($p in $samplers) {
        if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    }
}

if (Test-Path -LiteralPath $launcherLog) {
    $stream = [IO.File]::Open($launcherLog, 'Open', 'Read', 'ReadWrite')
    try {
        $start = if ($stream.Length -ge $logStart) { $logStart } else { 0 }
        $stream.Seek($start, 'Begin') | Out-Null
        $out = [IO.File]::Create((Join-Path $run 'game.log'))
        try { $stream.CopyTo($out) } finally { $out.Dispose() }
    } finally { $stream.Dispose() }
}

Write-Summary $run
Write-Host ''
Write-Host "Send back the folder $run"
