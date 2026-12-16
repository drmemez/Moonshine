#requires -Version 5.1

<#
.SYNOPSIS
Measures the launcher against the UI budget in memez/DESIGN.md: start time, idle CPU, GPU and memory.
.DESCRIPTION
Starts the launcher, waits for its window and for its start-up work to finish, then measures the
launcher and its WebView2 processes while shown, and again while minimized, which is how the
launcher sits while the game runs. Closes the launcher at the end.

Memory is the private working set, the figure Task Manager's Memory column shows. Commit and the
full working set (which counts DLL pages shared between WebView2's processes once per process) are
reported beside it. GPU figures come from Windows' English performance counter names and are left
empty where those are unavailable.
.PARAMETER Launcher
The launcher to measure. Defaults to vodka-launcher.exe beside this script.
.PARAMETER Seconds
How long each of the two measurements runs. Default 10.
.EXAMPLE
.\launcher-budget.ps1 -Launcher ..\..\MemeZ-native120\vodka-launcher.exe
#>
[CmdletBinding()]
param(
    [string]$Launcher,
    [ValidateRange(2, 120)][int]$Seconds = 10
)

$ErrorActionPreference = 'Stop'
if (-not $Launcher) { $Launcher = Join-Path $PSScriptRoot 'vodka-launcher.exe' }
if (-not (Test-Path -LiteralPath $Launcher -PathType Leaf)) { throw "No launcher at $Launcher. Pass -Launcher." }
$Launcher = (Resolve-Path -LiteralPath $Launcher).Path
$name = [IO.Path]::GetFileNameWithoutExtension($Launcher)
# A second instance only hands over to the first and exits.
if (Get-Process -Name $name -ErrorAction SilentlyContinue) { throw "$name is already running. Close it first." }

Add-Type -Namespace LauncherBudget -Name Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr hWnd, int nCmdShow);
'@

function Get-TreeIds([int]$Root) {
    $all = @(Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId)
    $ids = [System.Collections.Generic.List[int]]::new()
    $ids.Add($Root)
    for ($i = 0; $i -lt $ids.Count; $i++) {
        foreach ($p in $all) {
            if ($p.ParentProcessId -eq $ids[$i] -and -not $ids.Contains([int]$p.ProcessId)) { $ids.Add([int]$p.ProcessId) }
        }
    }
    , $ids.ToArray()
}

function Get-CpuMs([int[]]$Ids) {
    $sum = 0.0
    foreach ($id in $Ids) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($p) { $sum += $p.TotalProcessorTime.TotalMilliseconds }
    }
    $sum
}

function Get-PidOf([string]$Instance) {
    if ($Instance -match '^pid_(\d+)_') { [int]$Matches[1] } else { -1 }
}

function Measure-Tree([int]$Root) {
    $ids = Get-TreeIds $Root
    $cpuStart = Get-CpuMs $ids
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $gpuSets = @(Get-Counter '\GPU Engine(*)\Utilization Percentage' -SampleInterval 1 -MaxSamples $Seconds -ErrorAction SilentlyContinue)
    if ($gpuSets.Count -eq 0) { Start-Sleep -Seconds $Seconds }
    $elapsed = $clock.Elapsed.TotalMilliseconds
    $cpuEnd = Get-CpuMs $ids

    # Busiest engine type, summed over the tree's processes and averaged over the samples.
    $engines = @{}
    foreach ($set in $gpuSets) {
        foreach ($s in $set.CounterSamples) {
            if ($ids -contains (Get-PidOf $s.InstanceName) -and $s.InstanceName -match '_engtype_(.+)$') {
                $engines[$Matches[1]] = [double]$engines[$Matches[1]] + $s.CookedValue
            }
        }
    }
    $gpuPct = $null
    $gpuEngine = $null
    if ($gpuSets.Count -gt 0) {
        $gpuPct = 0.0
        foreach ($k in $engines.Keys) {
            $avg = $engines[$k] / $gpuSets.Count
            if ($avg -gt $gpuPct) { $gpuPct = $avg; $gpuEngine = $k }
        }
    }
    $vram = $null
    $vramSet = Get-Counter '\GPU Process Memory(*)\Dedicated Usage' -ErrorAction SilentlyContinue
    if ($vramSet) {
        $vram = 0.0
        foreach ($s in $vramSet.CounterSamples) { if ($ids -contains (Get-PidOf $s.InstanceName)) { $vram += $s.CookedValue } }
    }

    $procs = @($ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
    $perf = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains [int]$_.IDProcess })
    [ordered]@{
        processes = $procs.Count
        memory_mb = [Math]::Round(($perf | Measure-Object -Property WorkingSetPrivate -Sum).Sum / 1MB, 1)
        commit_mb = [Math]::Round(($procs | Measure-Object -Property PrivateMemorySize64 -Sum).Sum / 1MB, 1)
        working_set_mb = [Math]::Round(($procs | Measure-Object -Property WorkingSet64 -Sum).Sum / 1MB, 1)
        video_memory_mb = if ($null -ne $vram) { [Math]::Round($vram / 1MB, 1) } else { $null }
        cpu_pct_of_one_thread = [Math]::Round(100.0 * ($cpuEnd - $cpuStart) / $elapsed, 2)
        cpu_pct_of_machine = [Math]::Round(100.0 * ($cpuEnd - $cpuStart) / ($elapsed * [Environment]::ProcessorCount), 3)
        gpu_pct = if ($null -ne $gpuPct) { [Math]::Round($gpuPct, 2) } else { $null }
        gpu_engine = $gpuEngine
    }
}

$clock = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath $Launcher -WorkingDirectory (Split-Path $Launcher) -PassThru
try {
    $window = $null
    while ($clock.Elapsed.TotalSeconds -lt 20) {
        $process.Refresh()
        if ($process.MainWindowHandle -ne [IntPtr]::Zero) { $window = $clock.Elapsed.TotalMilliseconds; break }
        Start-Sleep -Milliseconds 10
    }
    if ($null -eq $window) { throw 'The launcher showed no window within 20 seconds.' }

    # Start-up is over once the tree uses less than 2% of one thread for half a second.
    $settled = $null
    $last = -1.0
    while ($clock.Elapsed.TotalSeconds -lt 20) {
        $now = Get-CpuMs (Get-TreeIds $process.Id)
        if ($last -ge 0 -and ($now - $last) -lt 10) { $settled = $clock.Elapsed.TotalMilliseconds - 500; break }
        $last = $now
        Start-Sleep -Milliseconds 500
    }

    $shown = Measure-Tree $process.Id
    $process.Refresh()
    [LauncherBudget.Win32]::ShowWindow($process.MainWindowHandle, 6) | Out-Null
    Start-Sleep -Seconds 5
    $minimized = Measure-Tree $process.Id

    [ordered]@{
        launcher = $Launcher
        measured = (Get-Date).ToString('yyyy-MM-dd HH:mm')
        window_ms = [Math]::Round($window)
        startup_done_ms = if ($null -ne $settled) { [Math]::Round($settled) } else { $null }
        shown = $shown
        minimized = $minimized
    } | ConvertTo-Json -Depth 3
} finally {
    $tree = Get-TreeIds $process.Id
    $process.CloseMainWindow() | Out-Null
    if (-not $process.WaitForExit(8000)) {
        $tree | Sort-Object -Descending | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }
        Write-Warning 'The launcher did not close within 8 seconds and was stopped.'
    }
}
