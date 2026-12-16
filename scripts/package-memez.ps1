<#
.SYNOPSIS
Assembles the private build as a portable folder beside an existing VODKA install.

.DESCRIPTION
Takes vodka.exe (with its vodka.pdb, so a CPU profile from this build can be
named after the build output has moved on) and the launcher from this
checkout's release builds, and the
downloaded runtimes (Agility SDK, DLSS, SDL3) and replacement shaders from the
existing install, which is left untouched. The folder gets its own
launcher-config.json (portable mode) that points at the new vodka.exe but keeps
the install's data and cache folders, so saves and the shader cache are shared.

.PARAMETER Install
The existing VODKA folder to take runtimes and shaders from.

.PARAMETER Out
The portable folder to create or refresh.
#>
param(
    [string]$Install = (Join-Path $env:LOCALAPPDATA 'VODKA'),
    [string]$Out = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'MemeZ-native120'),
    [string]$Config = (Join-Path $env:APPDATA 'app.skuza.vodka\launcher-config.json')
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot

$runtime = Join-Path $repo 'target\x86_64-pc-windows-msvc\release\vodka.exe'
$launcher = Join-Path $repo 'launcher\src-tauri\target\release\larp-launcher.exe'
foreach ($path in $runtime, $launcher, (Join-Path $Install 'shader-replace')) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Missing '$path'. Build first, or pass -Install." }
}
if (Get-Process -Name vodka, vodka-launcher -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($Out, 'OrdinalIgnoreCase') }) {
    throw "The private build in '$Out' is running. Close it first."
}

New-Item -ItemType Directory -Force -Path $Out | Out-Null
Copy-Item -LiteralPath $runtime -Destination (Join-Path $Out 'vodka.exe') -Force
Copy-Item -LiteralPath ([IO.Path]::ChangeExtension($runtime, 'pdb')) -Destination (Join-Path $Out 'vodka.pdb') -Force
Copy-Item -LiteralPath $launcher -Destination (Join-Path $Out 'vodka-launcher.exe') -Force
Copy-Item -LiteralPath (Join-Path $repo 'scripts\bench.ps1') -Destination $Out -Force

# Same commit's shaders and the runtimes the launcher already verified.
foreach ($name in 'shader-replace', 'D3D12', 'dlss', 'dlss-nr-compat', 'streamline', 'mfg', 'fsr', 'xess', 'licenses') {
    $from = Join-Path $Install $name
    if (Test-Path -LiteralPath $from -PathType Container) {
        $to = Join-Path $Out $name
        if (Test-Path -LiteralPath $to) { Remove-Item -LiteralPath $to -Recurse -Force }
        Copy-Item -LiteralPath $from -Destination $to -Recurse
    }
}
foreach ($name in 'SDL3.dll', 'sdl3-license.txt', 'LICENSE') {
    $from = Join-Path $Install $name
    if (Test-Path -LiteralPath $from -PathType Leaf) { Copy-Item -LiteralPath $from -Destination $Out -Force }
}

$outConfig = Join-Path $Out 'launcher-config.json'
if (-not (Test-Path -LiteralPath $outConfig)) {
    if (-not (Test-Path -LiteralPath $Config)) { throw "No launcher configuration at '$Config' to start from." }
    $json = Get-Content -Raw -LiteralPath $Config | ConvertFrom-Json
    $json.paths.larpExe = Join-Path $Out 'vodka.exe'
    $json.paths.shaderReplace = ''
    # No BOM: the launcher's JSON reader takes plain UTF-8.
    [IO.File]::WriteAllText($outConfig, ($json | ConvertTo-Json -Depth 32), (New-Object Text.UTF8Encoding $false))
}

$id = [regex]::Match([IO.File]::ReadAllText($runtime, [Text.Encoding]::ASCII), 'VODKA-BUILD-ID:([^;]+);').Groups[1].Value
Write-Host "Private build $id in $Out"
