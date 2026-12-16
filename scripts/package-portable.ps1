<#
.SYNOPSIS
Assembles a portable Moonshine folder from this checkout's release builds.

.DESCRIPTION
Copies moonshine-runtime.exe (with its .pdb, so a CPU profile can still be
read after the build output moves on), Moonshine.exe and this build's
replacement shaders, plus the downloaded runtimes (Agility SDK, DLSS, SDL3)
from -Runtimes. An existing launcher-config.json in the folder is kept, with
its runtime path pointed at the new moonshine-runtime.exe, so saves, settings
and the shader cache carry over.

.PARAMETER Runtimes
The folder holding D3D12, dlss and the other downloaded runtimes.

.PARAMETER Out
The portable folder to create or refresh.
#>
param(
    [string]$Runtimes = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'runtimes'),
    [string]$Out = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'portable')
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot

$runtime = Join-Path $repo 'target\x86_64-pc-windows-msvc\release\moonshine-runtime.exe'
$shaders = Join-Path $repo 'target\shader-replace'
foreach ($path in $runtime, $shaders, (Join-Path $Runtimes 'D3D12')) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Missing '$path'. Build first, or pass -Runtimes." }
}
function Get-BuildId([string]$path) {
    [regex]::Match([IO.File]::ReadAllText($path, [Text.Encoding]::ASCII), 'MOONSHINE-BUILD-ID:([^;]+);').Groups[1].Value
}
$id = Get-BuildId $runtime
# build-release.ps1 builds the app into target\launcher; a plain cargo build in src-tauri into its own target.
# Take the one built with this runtime, so the pair always comes from the same build.
$app = @((Join-Path $repo 'target\launcher\release\larp-launcher.exe'),
    (Join-Path $repo 'launcher\src-tauri\target\release\larp-launcher.exe')) |
    Where-Object { (Test-Path -LiteralPath $_) -and (Get-BuildId $_) -eq $id } | Select-Object -First 1
if (-not $app) { throw "No Moonshine.exe from build $id. Build the runtime and the app together." }
$running = Get-Process -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($Out, [StringComparison]::OrdinalIgnoreCase) }
if ($running) { throw "Moonshine in '$Out' is running. Close it first." }

New-Item -ItemType Directory -Force -Path $Out | Out-Null
Copy-Item -LiteralPath $runtime -Destination (Join-Path $Out 'moonshine-runtime.exe') -Force
# Cargo names the symbols after the crate's binary with an underscore.
Copy-Item -LiteralPath (Join-Path (Split-Path $runtime) 'moonshine_runtime.pdb') -Destination (Join-Path $Out 'moonshine-runtime.pdb') -Force
Copy-Item -LiteralPath $app -Destination (Join-Path $Out 'Moonshine.exe') -Force
Copy-Item -LiteralPath (Join-Path $repo 'scripts\bench.ps1') -Destination $Out -Force
Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination $Out -Force

$target = Join-Path $Out 'shader-replace'
if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target -Recurse -Force }
Copy-Item -LiteralPath $shaders -Destination $target -Recurse

foreach ($name in 'D3D12', 'dlss', 'dlss-nr-compat', 'streamline', 'mfg', 'fsr', 'xess', 'licenses') {
    $from = Join-Path $Runtimes $name
    if (Test-Path -LiteralPath $from -PathType Container) {
        $to = Join-Path $Out $name
        if (Test-Path -LiteralPath $to) { Remove-Item -LiteralPath $to -Recurse -Force }
        Copy-Item -LiteralPath $from -Destination $to -Recurse
    }
}
foreach ($name in 'SDL3.dll', 'sdl3-license.txt') {
    $from = Join-Path $Runtimes $name
    if (Test-Path -LiteralPath $from -PathType Leaf) { Copy-Item -LiteralPath $from -Destination $Out -Force }
}

# Files an older build left behind.
foreach ($name in 'vodka.exe', 'vodka.pdb', 'vodka-launcher.exe', 'larp.exe', 'larp.pdb', 'larp-launcher.exe', '.vodka-install.lock') {
    $old = Join-Path $Out $name
    if (Test-Path -LiteralPath $old -PathType Leaf) { Remove-Item -LiteralPath $old -Force }
}

$config = Join-Path $Out 'launcher-config.json'
if (Test-Path -LiteralPath $config) {
    $json = Get-Content -Raw -LiteralPath $config | ConvertFrom-Json
    $json.paths.larpExe = Join-Path $Out 'moonshine-runtime.exe'
    $json.paths.shaderReplace = ''
    # No BOM: the app's JSON reader takes plain UTF-8.
    [IO.File]::WriteAllText($config, ($json | ConvertTo-Json -Depth 32), (New-Object Text.UTF8Encoding $false))
}

Write-Host "Moonshine build $id in $Out"
