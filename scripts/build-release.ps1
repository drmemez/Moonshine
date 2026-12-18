<#
.SYNOPSIS
Builds and packages the portable Windows x64 release (moonshine-runtime.exe and Moonshine.exe).
.DESCRIPTION
Both programs are built from the current checkout with a fresh build ID (commit + time) that is
compiled into them (apps/larp/build.rs, launcher/src-tauri/build.rs). Before and after zipping,
the script checks that both executables carry that ID, so an executable left over from an
earlier build or another target folder can never be packaged (v0.4.14 shipped a stale
moonshine-runtime.exe that way). It also refuses a checkout with uncommitted changes and versions that
disagree between the launcher manifests and CHANGELOG.md.
.PARAMETER TargetDir
Cargo output directory. Defaults to CARGO_TARGET_DIR, then the checkout's target directory.
The launcher is built into <TargetDir>\launcher.
.PARAMETER SkipBuild
Packages existing builds. Both must carry a build ID of the current commit, from the same run
of this script.
.PARAMETER SkipInstaller
Builds only portable packages and removes any previous installer from dist.
.PARAMETER WithLinux
Also package moonshine-linux-x86_64.tar.gz for Wine or Proton using Python 3.10+ on PATH.
Omitting this switch removes any previous Linux archive from dist.
.PARAMETER LinuxLauncher
Path to the native x86-64 Tauri launcher from a trusted Linux build of this commit.
.PARAMETER LinuxLauncherSha256
SHA-256 supplied by that build, verified before and after packing.
.PARAMETER BuildId
Shared <commit12>-<yyyyMMddHHmmss> identity. Required for a fresh -WithLinux build.
With -SkipBuild the staged Windows executables provide the identity.
.PARAMETER AllowDirty
Packages a checkout with uncommitted changes, including untracked files (test builds only).
.EXAMPLE
.\scripts\build-release.ps1 -TargetDir F:\DevCaches\moonshine-fat
#>
[CmdletBinding()]
param(
    [string]$TargetDir = $env:CARGO_TARGET_DIR,
    [switch]$SkipBuild,
    [switch]$SkipInstaller,
    [switch]$WithLinux,
    [string]$LinuxLauncher,
    [string]$LinuxLauncherSha256,
    [string]$BuildId,
    [switch]$AllowDirty,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'
if ($Help) {
    Get-Help $PSCommandPath -Detailed
    return
}

# PowerShell 7 binds a $null argument to an empty string, so SetEnvironmentVariable
# would leave a variable set to "" instead of removing it. Cargo rejects an empty
# CARGO_PROFILE_RELEASE_CODEGEN_UNITS, so remove the variable explicitly.
function Set-ProcessEnvironmentVariable([string]$Name, $Value) {
    if ($null -eq $Value) {
        Remove-Item -LiteralPath "Env:$Name" -ErrorAction SilentlyContinue
    } else {
        [Environment]::SetEnvironmentVariable($Name, [string]$Value, 'Process')
    }
}

function Find-Dxc {
    if ($env:DXC) {
        $command = Get-Command -Name $env:DXC -CommandType Application -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if (-not $command) { throw "DXC points to '$env:DXC', which could not be found." }
        return $command.Source
    }

    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    foreach ($root in @($kits, 'C:\VulkanSDK')) {
        $relativeDxc = if ($root -eq $kits) { 'x64\dxc.exe' } else { 'Bin\dxc.exe' }
        $versions = Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue |
            Where-Object Name -Match '^\d+\.\d+(\.\d+){0,2}$' |
            Sort-Object { [version]$_.Name } -Descending
        foreach ($version in $versions) {
            $candidate = Join-Path $version.FullName $relativeDxc
            if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
        }
    }

    $command = Get-Command -Name dxc.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($command) { return $command.Source }
    throw 'DXC could not be found. Install the Windows or Vulkan SDK, or set DXC to dxc.exe.'
}

function Find-Makensis {
    if ($env:MAKENSIS) {
        $command = Get-Command -Name $env:MAKENSIS -CommandType Application -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if (-not $command) { throw "MAKENSIS points to '$env:MAKENSIS', which could not be found." }
        return $command.Source
    }
    $command = Get-Command -Name makensis.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($command) { return $command.Source }
    foreach ($candidate in @(
        (Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'),
        (Join-Path $env:ProgramFiles 'NSIS\makensis.exe')
    )) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) { return $candidate }
    }
    throw 'NSIS makensis.exe could not be found. Install NSIS, set MAKENSIS, or pass -SkipInstaller.'
}

# The build IDs (`MOONSHINE-BUILD-ID:<commit12>-<yyyyMMddHHmmss>;`) found in an executable's bytes.
function Get-BuildIds([byte[]]$Bytes) {
    $text = [Text.Encoding]::GetEncoding(28591).GetString($Bytes)
    @([regex]::Matches($text, 'MOONSHINE-BUILD-ID:([0-9a-f]{12}-\d{14});') | ForEach-Object { $_.Groups[1].Value } |
        Select-Object -Unique)
}

# Throws unless the executable carries exactly the expected build ID.
function Assert-BuildId([string]$Name, [byte[]]$Bytes, [string]$Expected) {
    $ids = @(Get-BuildIds $Bytes)
    if ($ids.Count -ne 1 -or $ids[0] -ne $Expected) {
        $found = if ($ids.Count) { $ids -join ', ' } else { 'none (a build made outside this script)' }
        throw "$Name has build ID $found, expected $Expected. Refusing to package a stale or foreign build."
    }
}

# Read only the launcher's [package] or [[package]] table, never a dependency's version.
function Get-LauncherVersion([string]$Path) {
    $packages = @((Get-Content -LiteralPath $Path -Raw) -csplit '(?m)^(?=\[)' |
        Where-Object { $_ -cmatch '^(?:\[package\]|\[\[package\]\])\s' -and $_ -cmatch '(?m)^name\s*=\s*"larp-launcher"\s*$' })
    if ($packages.Count -ne 1 -or $packages[0] -cnotmatch '(?m)^version\s*=\s*"([^"]+)"\s*$') {
        throw "Expected one larp-launcher package with a version in '$Path'."
    }
    $Matches[1]
}

# Runs a native command in a folder with extra environment variables, restoring them after.
function Invoke-Build([string]$Dir, [hashtable]$Env, [scriptblock]$Command) {
    $previous = @{}
    Push-Location -LiteralPath $Dir
    try {
        foreach ($name in $Env.Keys) {
            $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
            Set-ProcessEnvironmentVariable $name $Env[$name]
        }
        # Windows PowerShell turns redirected cargo and pnpm progress on
        # stderr into error records. Judge the native command by its exit code.
        $ErrorActionPreference = 'Continue'
        & $Command
        if ($LASTEXITCODE -ne 0) { throw "Build step in '$Dir' failed with exit code $LASTEXITCODE." }
    } finally {
        Pop-Location
        foreach ($name in $previous.Keys) {
            Set-ProcessEnvironmentVariable $name $previous[$name]
        }
    }
}

$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
if (-not $TargetDir) { $TargetDir = Join-Path $repo 'target' }
$TargetDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($TargetDir)
$launcherTargetDir = Join-Path $TargetDir 'launcher'
$targetTriple = 'x86_64-pc-windows-msvc'
$launcherDir = Join-Path $repo 'launcher'

# The commit being released, and a clean checkout so the build matches it.
$commit = (& git -C $repo rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0 -or $commit -notmatch '^[0-9a-f]{40}$') { throw 'Could not read the checkout commit.' }
if (-not $AllowDirty) {
    $status = & git -C $repo status --porcelain=v1 --untracked-files=all
    if ($LASTEXITCODE -ne 0) { throw 'Could not check the checkout for uncommitted changes.' }
    # Only the seven untracked local icon drafts are exempt. Tracked changes still count.
    $dirty = $status | Where-Object { $_ -cnotmatch '^\?\? launcher/src-tauri/icons/icon-[1-7]\.png$' }
    if ($dirty) {
        throw "The checkout has uncommitted changes:`n$($dirty -join "`n")`nCommit them or pass -AllowDirty."
    }
}

# One version everywhere: the launcher reads its own to offer updates.
# Supports stable X.Y.Z and SemVer prereleases X.Y.Z-beta.N / X.Y.Z-rc.N (where
# CHANGELOG.md may already carry the base X.Y.Z section header).
$version = Get-LauncherVersion (Join-Path $launcherDir 'src-tauri\Cargo.toml')
$baseVersion = ($version -split '-', 2)[0]
$changelogVersion = ([regex]::Match((Get-Content -Raw -LiteralPath (Join-Path $repo 'CHANGELOG.md')), '(?m)^## \[?(\d[^\]\s]*)')).Groups[1].Value
$versions = [ordered]@{
    'launcher/src-tauri/Cargo.toml' = $version
    'launcher/src-tauri/Cargo.lock' = Get-LauncherVersion (Join-Path $launcherDir 'src-tauri\Cargo.lock')
    'launcher/src-tauri/tauri.conf.json' = (Get-Content -Raw -LiteralPath (Join-Path $launcherDir 'src-tauri\tauri.conf.json') | ConvertFrom-Json).version
    'launcher/package.json' = (Get-Content -Raw -LiteralPath (Join-Path $launcherDir 'package.json') | ConvertFrom-Json).version
}
$mismatches = @($versions.Values | Where-Object { $_ -isnot [string] -or $_ -cne $version })
$changelogOk = ($changelogVersion -ceq $version) -or ($version -cmatch '-(?:beta|rc)\.\d+$' -and $changelogVersion -ceq $baseVersion)
if ($version -cnotmatch '^\d+\.\d+\.\d+(?:-(?:beta|rc)\.\d+)?$' -or $mismatches.Count -or -not $changelogOk) {
    $versions['CHANGELOG.md'] = $changelogVersion
    throw "Versions disagree: $(($versions.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ', ')."
}

# Resolve the installer tool before the long build: a missing NSIS should fail now,
# not after the fat-LTO link and shader pass (the pnpm check below does the same).
$makensis = if (-not $SkipInstaller) { Find-Makensis } else { $null }

# Microsoft's redistributable copies, which the setup file carries for PCs without them.
function Find-VCRuntime {
    $folder = $env:VCRUNTIME_DIR
    if (-not $folder) {
        $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
        if (Test-Path -LiteralPath $vswhere) {
            $folder = & $vswhere -all -products * -sort -property installationPath |
                ForEach-Object { Get-ChildItem -Path (Join-Path $_ 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT') -Directory -ErrorAction SilentlyContinue } |
                Sort-Object { [version]$_.Parent.Parent.Name } -Descending |
                Select-Object -First 1 -ExpandProperty FullName
        }
    }
    foreach ($name in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        if (-not $folder -or -not (Test-Path -LiteralPath (Join-Path $folder $name) -PathType Leaf)) {
            throw "The Visual C++ redistributable files were not found. Add them in the Visual Studio Installer, set VCRUNTIME_DIR, or pass -SkipInstaller."
        }
        if ((Get-AuthenticodeSignature -LiteralPath (Join-Path $folder $name)).Status -ne 'Valid') {
            throw "'$name' in '$folder' has no valid signature."
        }
    }
    $folder
}
$vcRuntime = if ($makensis) { Find-VCRuntime } else { $null }
if ($BuildId -and $BuildId -cnotmatch ('^' + $commit.Substring(0, 12) + '-[0-9]{14}$')) {
    throw 'BuildId must match the current commit and a 14-digit UTC timestamp.'
}
# The save editor ships a private Python copied from this one.
$python = Get-Command python -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $python) { throw 'Packaging requires Python 3.10+ on PATH.' }
& $python.Source -B -c 'import sys; sys.exit(sys.version_info < (3, 10))'
if ($LASTEXITCODE -ne 0) { throw 'Packaging requires Python 3.10+ on PATH.' }
$editorStager = Join-Path $repo 'scripts\stage-python.py'

if ($WithLinux) {
    if (-not $LinuxLauncher -or $LinuxLauncherSha256 -notmatch '^[a-f0-9]{64}$') {
        throw 'Pass -LinuxLauncher and -LinuxLauncherSha256 from the trusted native build.'
    }
    if (-not $SkipBuild -and -not $BuildId) { throw 'Pass the matching Linux -BuildId.' }
    $LinuxLauncher = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($LinuxLauncher)
    if (-not (Test-Path -LiteralPath $LinuxLauncher -PathType Leaf)) {
        throw "Missing Linux Tauri launcher '$LinuxLauncher'. Build it with bash linux/build-native.sh."
    }
    $nativeFile = Get-Item -LiteralPath $LinuxLauncher -Force
    if ($nativeFile.PSIsContainer -or ($nativeFile.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Linux launcher must be a regular file.'
    }
    if ((Get-FileHash -LiteralPath $LinuxLauncher -Algorithm SHA256).Hash -ne $LinuxLauncherSha256) {
        throw 'Linux launcher SHA-256 mismatch.'
    }
    $linuxPackager = Join-Path $repo 'linux\package.py'
    if (-not (Test-Path -LiteralPath $linuxPackager -PathType Leaf)) {
        throw "Missing Linux packaging input '$linuxPackager'."
    }
}

$exe = Join-Path $TargetDir "$targetTriple\release\moonshine-runtime.exe"
$launcherExe = Join-Path $launcherTargetDir 'release\larp-launcher.exe'

if ($SkipBuild) {
    foreach ($path in @($exe, $launcherExe)) {
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            throw "Release executable missing at '$path'. Run the script without -SkipBuild first."
        }
    }
    $ids = @(Get-BuildIds ([IO.File]::ReadAllBytes($exe)))
    if ($ids.Count -ne 1 -or -not $ids[0].StartsWith($commit.Substring(0, 12) + '-')) {
        throw "'$exe' was not built by this script from commit $($commit.Substring(0, 12)). Run without -SkipBuild."
    }
    if ($BuildId -and $BuildId -cne $ids[0]) { throw 'BuildId differs from the staged Windows build.' }
    $buildId = $ids[0]
} else {
    if (-not $BuildId) {
        $buildId = $commit.Substring(0, 12) + '-' + (Get-Date).ToUniversalTime().ToString('yyyyMMddHHmmss')
    }
    $dxc = Find-Dxc
    & $dxc -help | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "DXC failed to start at '$dxc'." }

    # pnpm builds the launcher's web UI: check for it (or corepack's) before the long fat-LTO
    # build rather than failing after it (#128).
    $pnpm = @(if (Get-Command pnpm -ErrorAction SilentlyContinue) {
        'pnpm'
    } elseif (Get-Command corepack -ErrorAction SilentlyContinue) {
        'corepack', 'pnpm'
    } else {
        throw "pnpm not found on PATH, and corepack is unavailable. Install pnpm or run 'corepack enable' before building a release."
    })
    $pnpmArgs = @($pnpm | Select-Object -Skip 1)
    # (judged by the exit code alone, as Invoke-Build does: corepack's pnpm writes a download
    # notice to stderr on first use)
    $preference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $pnpm[0] @pnpmArgs --version | Out-Null
    } finally {
        $ErrorActionPreference = $preference
    }
    if ($LASTEXITCODE -ne 0) { throw "pnpm failed to start ('$($pnpm -join ' ') --version')." }

    # Fail on dependency or UI errors before spending minutes linking the runtime.
    Invoke-Build $launcherDir @{ COREPACK_ENABLE_AUTO_PIN = '0' } { & $pnpm[0] @pnpmArgs install --frozen-lockfile }
    Invoke-Build $launcherDir @{ COREPACK_ENABLE_AUTO_PIN = '0' } { & $pnpm[0] @pnpmArgs run build }

    # moonshine-runtime.exe: fat LTO and one codegen unit, as the published builds are.
    Invoke-Build $repo @{
        DXC = $dxc
        RUSTFLAGS = '-C target-cpu=x86-64-v3'
        CARGO_ENCODED_RUSTFLAGS = $null
        CARGO_TARGET_DIR = $TargetDir
        CARGO_PROFILE_RELEASE_LTO = 'fat'
        CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
        MOONSHINE_BUILD_ID = $buildId
    } { cargo build --release --locked -p larp --target $targetTriple }

    # Embed the web UI built above.
    Invoke-Build (Join-Path $launcherDir 'src-tauri') @{
        RUSTFLAGS = $null
        CARGO_ENCODED_RUSTFLAGS = $null
        CARGO_TARGET_DIR = $launcherTargetDir
        MOONSHINE_BUILD_ID = $buildId
    } { cargo build --release --locked }
}

Assert-BuildId 'moonshine-runtime.exe' ([IO.File]::ReadAllBytes($exe)) $buildId
Assert-BuildId 'Moonshine.exe' ([IO.File]::ReadAllBytes($launcherExe)) $buildId

# build.rs writes shader output below the checkout, independent of CARGO_TARGET_DIR.
$shaderSource = Join-Path $repo 'shaders\replace'
$shaderOutput = Join-Path $repo 'target\shader-replace'
# Exclude shaders listed in RETIRED (crates/larp-gpu/src/retired_shaders.rs) so clean installs
# do not ship retired replacements or log "is retired" lines on boot (#227).
$shaderReplaceRs = Get-Content -Raw -LiteralPath (Join-Path $repo 'crates\larp-gpu\src\retired_shaders.rs')
# Fail closed if the Rust format changes, even if some entries still look valid.
$retiredBlocks = [regex]::Matches(($shaderReplaceRs -replace '(?m)//.*$', ''),
    '(?ms)^[ \t]*const RETIRED:\s*&\[&str\]\s*=\s*&\[(.*?)\];')
if ($retiredBlocks.Count -ne 1) { throw 'Expected one RETIRED shader list in retired_shaders.rs.' }
$retiredBlock = $retiredBlocks[0].Groups[1].Value.Trim() -replace ',$', ''
$retiredShaders = foreach ($entry in $retiredBlock.Split(',')) {
    if ($entry.Trim() -cnotmatch '^"([0-9a-f]{16}\.(?:compute|pixel|vertex|mesh))"$') {
        throw "Invalid or empty RETIRED shader entry in retired_shaders.rs: '$entry'."
    }
    $Matches[1]
}
$latestInclude = Get-ChildItem -LiteralPath (Join-Path $repo 'shaders') -File -Recurse |
    Where-Object Extension -In '.hlsli', '.h' |
    Sort-Object LastWriteTimeUtc -Descending |
    Select-Object -First 1
$sources = @(Get-ChildItem -LiteralPath $shaderSource -File |
    Where-Object Extension -In '.hlsl', '.views', '.interface', '.cbvs', '.srvs', '.tsrvs', '.tuavs' |
    Where-Object {
        $stem = [IO.Path]::GetFileNameWithoutExtension($_.Name).ToLowerInvariant()
        $retiredShaders -notcontains $stem
    })
if (-not ($sources | Where-Object Extension -EQ '.hlsl')) { throw 'No replacement shader sources found.' }

function Get-ShaderOutput([IO.FileInfo]$source, [string]$name) {
    $path = Join-Path $shaderOutput $name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing shader output '$path'." }
    $output = Get-Item -LiteralPath $path
    if ($source.Extension -eq '.hlsl') {
        if ($output.Length -lt 32 -or $output.LastWriteTimeUtc -lt $source.LastWriteTimeUtc -or
            ($latestInclude -and $output.LastWriteTimeUtc -lt $latestInclude.LastWriteTimeUtc)) {
            throw "Shader output '$path' is incomplete or stale. Rebuild before packaging."
        }
    } elseif ((Get-FileHash -LiteralPath $path).Hash -ne (Get-FileHash -LiteralPath $source.FullName).Hash) {
        throw "Shader metadata '$path' differs from its source. Rebuild before packaging."
    }
    $output
}

# Only this compute shader has an unoptimized Blackwell variant. Keep the
# relative paths explicit so an old or unrelated output cannot enter the ZIP.
$shadowName = '191ecaed66eea3b1.compute.dxil'
$shaderFiles = [ordered]@{}
foreach ($source in $sources) {
    $name = if ($source.Extension -eq '.hlsl') {
        [IO.Path]::ChangeExtension($source.Name, '.dxil')
    } else {
        $source.Name
    }
    $shaderFiles[$name] = Get-ShaderOutput $source $name
    if ($name -eq $shadowName) {
        $odName = "nvidia-od/$shadowName"
        $od = Get-ShaderOutput $source $odName
        if ((Get-FileHash -LiteralPath $od.FullName).Hash -eq (Get-FileHash -LiteralPath $shaderFiles[$name].FullName).Hash) {
            throw "Blackwell shader '$odName' is identical to the optimized shader. Rebuild before packaging."
        }
        $shaderFiles[$odName] = $od
    }
}

# The launcher's PC check compares the installed folder against this fingerprint, so a stale one flags every
# correct install as damaged.
$sha = [Security.Cryptography.SHA256]::Create()
$pack = New-Object IO.MemoryStream
$ordered = [string[]]$shaderFiles.Keys
[Array]::Sort($ordered, [StringComparer]::Ordinal)
foreach ($name in $ordered) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($name)
    $pack.Write($bytes, 0, $bytes.Length)
    $pack.WriteByte(0)
    $digest = $sha.ComputeHash([IO.File]::ReadAllBytes($shaderFiles[$name].FullName))
    $pack.Write($digest, 0, $digest.Length)
}
$packHash = -join ($sha.ComputeHash($pack.ToArray()) | ForEach-Object { $_.ToString('x2') })
$pcsetup = Get-Content -Raw -LiteralPath (Join-Path $repo 'launcher\src-tauri\src\pcsetup.rs')
if ($pcsetup -notmatch [regex]::Escape("const SHADER_PACK_SHA256: &str = `"$packHash`";")) {
    throw "SHADER_PACK_SHA256 in launcher/src-tauri/src/pcsetup.rs is stale: set it to $packHash and rebuild."
}

$package = 'moonshine-win64'
$zipName = "$package.zip"
$setupName = 'Moonshine-Setup.exe'
$linuxName = 'moonshine-linux-x86_64.tar.gz'
$dist = Join-Path $repo 'dist'
$release = Join-Path $dist $package
$stage = Join-Path $dist ('.release-' + [guid]::NewGuid().ToString('N') + '.part')
$payload = Join-Path $stage $package
$backup = Join-Path $stage 'previous'

$rootFiles = @('moonshine-runtime.exe', 'Moonshine.exe', 'LICENSE', 'README.md', 'CHANGELOG.md')
$subfolders = @{
    'linux' = '^((setup|run|common)\.sh|README\.md)$'
    'scripts' = '^(get-runtimes|bench)\.ps1$'
    'licenses' = '^(D3D12MA-(LICENSE|NOTICES)|VI-Ultrawide-CREDITS|Save-Garage-(NOTICE|CREDITS))\.txt$'
    'shader-replace' = '^[0-9a-f]{16}\.(compute|pixel|vertex|mesh)\.(dxil|views|interface|cbvs|srvs|tsrvs|tuavs)$'
}
$copies = [ordered]@{
    'linux/run.sh' = 'linux\run.sh'
    'linux/setup.sh' = 'linux\setup.sh'
    'linux/common.sh' = 'linux\common.sh'
    'linux/README.md' = 'linux\README.md'
    'LICENSE' = 'LICENSE'
    'README.md' = 'README.md'
    'CHANGELOG.md' = 'CHANGELOG.md'
    'scripts/get-runtimes.ps1' = 'scripts\get-runtimes.ps1'
    'scripts/bench.ps1' = 'scripts\bench.ps1'
    'licenses/D3D12MA-LICENSE.txt' = 'crates\larp-gpu\d3d12ma\LICENSE.txt'
    'licenses/D3D12MA-NOTICES.txt' = 'crates\larp-gpu\d3d12ma\NOTICES.txt'
    'licenses/VI-Ultrawide-CREDITS.txt' = 'crates\larp-ultrawide\CREDITS.txt'
    'licenses/Save-Garage-NOTICE.txt' = 'third_party\save-garage\NOTICE'
    'licenses/Save-Garage-CREDITS.txt' = 'third_party\save-garage\CREDITS.md'
}

$editorStage = Join-Path $dist ('.save-editor-' + [guid]::NewGuid().ToString('N'))
$editorFiles = @(& $python.Source -B $editorStager $repo $editorStage)
if ($LASTEXITCODE -ne 0 -or $editorFiles.Count -lt 100) { throw 'Staging the save editor failed.' }
$editorSet = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
foreach ($name in $editorFiles) { [void]$editorSet.Add($name) }

try {
# A release folder where someone installed runtimes or copied personal data is in use.
if (Test-Path -LiteralPath $release) {
    $existing = Get-Item -LiteralPath $release -Force
    if (-not $existing.PSIsContainer -or $existing.FullName -ne $release -or
        ($existing.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a normal release folder at '$release'."
    }
    foreach ($item in Get-ChildItem -LiteralPath $release -Force) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Move '$($item.FullName)' out of the release folder before rebuilding."
        }
        if ($item.PSIsContainer -and $item.Name -eq 'save-editor') {
            foreach ($file in Get-ChildItem -LiteralPath $item.FullName -Recurse -Force) {
                if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) {
                    throw "Move '$($file.FullName)' out of the release folder before rebuilding."
                }
                if ($file.PSIsContainer) { continue }
                $rel = $file.FullName.Substring($item.FullName.Length + 1).Replace('\', '/')
                if (-not $editorSet.Contains($rel)) {
                    throw "Move '$($file.FullName)' out of the release folder before rebuilding."
                }
            }
        } elseif ($item.PSIsContainer -and $subfolders.ContainsKey($item.Name)) {
            foreach ($file in Get-ChildItem -LiteralPath $item.FullName -Force) {
                if ($item.Name -eq 'shader-replace' -and $file.PSIsContainer -and $file.Name -eq 'nvidia-od' -and
                    -not ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                    foreach ($od in Get-ChildItem -LiteralPath $file.FullName -Force) {
                        if ($od.PSIsContainer -or ($od.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                            $od.Name -ne $shadowName) {
                            throw "Move '$($od.FullName)' out of the release folder before rebuilding."
                        }
                    }
                    continue
                }
                if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                    $file.Name -notmatch $subfolders[$item.Name]) {
                    throw "Move '$($file.FullName)' out of the release folder before rebuilding."
                }
            }
        } elseif ($item.PSIsContainer -or $item.Name -notin $rootFiles) {
            throw "Move '$($item.FullName)' out of the release folder before rebuilding."
        }
    }
}
} catch {
    if (Test-Path -LiteralPath $editorStage) { Remove-Item -LiteralPath $editorStage -Recurse -Force }
    throw
}

try {
    New-Item -ItemType Directory -Path $payload -Force | Out-Null
    foreach ($folder in $subfolders.Keys) {
        New-Item -ItemType Directory -Path (Join-Path $payload $folder) | Out-Null
    }
    Copy-Item -LiteralPath $exe -Destination (Join-Path $payload 'moonshine-runtime.exe')
    Copy-Item -LiteralPath $launcherExe -Destination (Join-Path $payload 'Moonshine.exe')
    foreach ($name in $copies.Keys) {
        Copy-Item -LiteralPath (Join-Path $repo $copies[$name]) -Destination (Join-Path $payload $name)
    }
    if ($shaderFiles.Contains("nvidia-od/$shadowName")) {
        New-Item -ItemType Directory -Path (Join-Path $payload 'shader-replace\nvidia-od') | Out-Null
    }
    [IO.Directory]::Move($editorStage, (Join-Path $payload 'save-editor'))
    foreach ($name in $shaderFiles.Keys) {
        Copy-Item -LiteralPath $shaderFiles[$name].FullName -Destination (Join-Path $payload "shader-replace/$name")
    }

    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = Join-Path $stage $zipName
    $entryNames = @('moonshine-runtime.exe', 'Moonshine.exe') + @($copies.Keys) +
        @($shaderFiles.Keys | ForEach-Object { "shader-replace/$_" }) +
        @($editorFiles | ForEach-Object { "save-editor/$_" })
    $archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($entryName in $entryNames) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, (Join-Path $payload $entryName), $entryName, [IO.Compression.CompressionLevel]::Optimal)
        }
    } finally {
        $archive.Dispose()
    }

    # Check what was zipped, not only what was built: every file present, both programs this build.
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $entries = @{}
        foreach ($entry in $archive.Entries) { $entries[$entry.FullName] = $entry }
        $missing = @($entryNames | Where-Object { -not $entries.ContainsKey($_) })
        if ($missing) { throw "The zip is missing: $($missing -join ', ')." }
        foreach ($name in @('moonshine-runtime.exe', 'Moonshine.exe')) {
            $memory = New-Object IO.MemoryStream
            $stream = $entries[$name].Open()
            try { $stream.CopyTo($memory) } finally { $stream.Dispose() }
            Assert-BuildId "zipped $name" $memory.ToArray() $buildId
        }
    } finally {
        $archive.Dispose()
    }

    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
    $sumLines = New-Object System.Collections.Generic.List[string]
    $sumLines.Add("$hash  $zipName")

    $setup = $null
    if ($makensis) {
        $nsi = Join-Path $PSScriptRoot 'moonshine-setup.nsi'
        $icon = Join-Path $launcherDir 'src-tauri\icons\icon.ico'
        $setup = Join-Path $stage $setupName
        # Derive the uninstaller from the ZIP allowlist. User scripts and
        # custom replacements can share the same directories.
        $uninstallFiles = Join-Path $stage 'uninstall-files.nsh'
        $deletes = foreach ($entryName in $entryNames) {
            if ($entryName -notmatch '^[a-zA-Z0-9_./-]+$' -or $entryName.Contains('..')) {
                throw "Unexpected package name: $entryName"
            }
            'Delete "$INSTDIR\' + $entryName.Replace('/', '\') + '"'
        }
        if ($shaderFiles.Contains("nvidia-od/$shadowName")) {
            $deletes += 'RMDir "$INSTDIR\shader-replace\nvidia-od"'
        }
        $editorDirs = @($editorFiles | ForEach-Object {
            $parts = $_.Split('/')
            for ($i = $parts.Count - 1; $i -ge 1; $i--) { 'save-editor/' + ($parts[0..($i - 1)] -join '/') }
        }) + @('save-editor') | Sort-Object -Unique | Sort-Object { $_.Length } -Descending
        foreach ($dir in $editorDirs) { $deletes += 'RMDir "$INSTDIR\' + $dir.Replace('/', '\') + '"' }
        Set-Content -LiteralPath $uninstallFiles -Value $deletes -Encoding ascii
        Invoke-Build $repo @{} {
            & $makensis /V2 "/DVERSION=$version" "/DPAYLOAD=$payload" "/DICON=$icon" "/DVCRUNTIME=$vcRuntime" "/DOUTFILE=$setup" "/DUNINSTALL_FILES=$uninstallFiles" $nsi
        }
        if (-not (Test-Path -LiteralPath $setup -PathType Leaf) -or (Get-Item -LiteralPath $setup).Length -lt 1MB) {
            throw "NSIS installer '$setup' is missing or unexpectedly small."
        }
        $setupHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $setup).Hash.ToLowerInvariant()
        $sumLines.Add("$setupHash  $setupName")
    }

    if ($WithLinux) {
        $linuxArchive = Join-Path $stage $linuxName
        Invoke-Build $repo @{} {
            & $python.Source -B $linuxPackager $payload $linuxArchive --native $LinuxLauncher --sha256 $LinuxLauncherSha256 --commit $commit --version $version --build-id $buildId
        }
        if (-not (Test-Path -LiteralPath $linuxArchive -PathType Leaf) -or (Get-Item -LiteralPath $linuxArchive).Length -eq 0) {
            throw "Linux archive '$linuxArchive' is missing or empty."
        }
        $linuxHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $linuxArchive).Hash.ToLowerInvariant()
        $sumLines.Add("$linuxHash  $linuxName")
    }
    $sums = Join-Path $stage 'SHA256SUMS.txt'
    Set-Content -LiteralPath $sums -Value $sumLines -Encoding ascii

    if (Test-Path -LiteralPath $release) { [IO.Directory]::Move($release, $backup) }
    try {
        # A locked old installer must stop a portable-only release before the new
        # folder or zip appears. File.Delete is a no-op when no installer exists.
        if ($SkipInstaller) { [IO.File]::Delete((Join-Path $dist $setupName)) }
        if (-not $WithLinux) { [IO.File]::Delete((Join-Path $dist $linuxName)) }
        [IO.Directory]::Move($payload, $release)
    } catch {
        if (Test-Path -LiteralPath $backup) { [IO.Directory]::Move($backup, $release) }
        throw
    }
    Move-Item -LiteralPath $zip -Destination (Join-Path $dist $zipName) -Force
    if ($setup) {
        Move-Item -LiteralPath $setup -Destination (Join-Path $dist $setupName) -Force
    }
    if ($WithLinux) {
        Move-Item -LiteralPath $linuxArchive -Destination (Join-Path $dist $linuxName) -Force
    }
    Move-Item -LiteralPath $sums -Destination (Join-Path $dist 'SHA256SUMS.txt') -Force
} finally {
    if (Test-Path -LiteralPath $editorStage) { Remove-Item -LiteralPath $editorStage -Recurse -Force }
    $preserveBackup = (Test-Path -LiteralPath $backup) -and -not (Test-Path -LiteralPath $release)
    if ($preserveBackup) {
        Write-Warning "The previous release folder is still at '$backup'."
    } elseif (Test-Path -LiteralPath $stage -PathType Container) {
        $resolvedStage = (Resolve-Path -LiteralPath $stage).ProviderPath
        if ($resolvedStage -eq $stage -and $resolvedStage.StartsWith("$dist\", [StringComparison]::OrdinalIgnoreCase)) {
            Remove-Item -LiteralPath $resolvedStage -Recurse -Force
        }
    }
}

$installerNote = if ($makensis) { ", $(Join-Path $dist $setupName)" } else { '' }
$linuxNote = if ($WithLinux) { ", $(Join-Path $dist $linuxName)" } else { '' }
Write-Host "Wrote $(Join-Path $dist $zipName)$installerNote$linuxNote and SHA256SUMS.txt: v$version, build $buildId ($($shaderFiles.Count) shader files)."
