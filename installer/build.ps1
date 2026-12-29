<#
.SYNOPSIS
  Build JDM-Setup.exe (Inno Setup) -- CI-ready, one command.
.DESCRIPTION
  Steps, each failing loudly instead of producing a half installer:
    1. Build JDM.exe + jdm-msghost.exe with cargo (native Windows target by
       default; -UseZigbuild cross-builds x86_64-pc-windows-gnu instead).
       Skip with -SkipBuild when dist\ is already staged.
    2. Stage exes into dist\ (JDM.exe, JDMMsgHost.exe) where jdm.iss
       expects them. Optionally rebuild the browser extension (-BuildExtension).
    3. Find ISCC.exe (-IsccPath, $env:ISCC_PATH, PATH, standard Inno Setup 6
       install folders) and compile installer\jdm.iss with the version.
    4. SHA-256 hash the result into dist\JDM-Setup.exe.sha256 and print
       version + size + hash (installer filename is stable across versions).
  The build is unsigned; SmartScreen will warn (More info -> Run anyway).
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File installer\build.ps1
.EXAMPLE
  pwsh installer/build.ps1 -Version 0.3.0 -UseZigbuild
.EXAMPLE
  pwsh installer/build.ps1 -SkipBuild   # dist\ already staged (CI artifact)
#>
[CmdletBinding()]
param(
    [string]$Version = "0.3.0",
    [switch]$SkipBuild,
    [switch]$UseZigbuild,
    [string]$Target = "",          # default: native, or x86_64-pc-windows-gnu with -UseZigbuild
    [switch]$BuildExtension,
    [string]$IsccPath = "",
    [string]$OutputDir = ""        # default: <repo>\dist
)

$ErrorActionPreference = "Stop"
if (Get-Variable PSNativeCommandUseErrorActionPreference -ErrorAction SilentlyContinue) {
    $PSNativeCommandUseErrorActionPreference = $true
}

if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must be three-part (e.g. 0.3.0), got: $Version"
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$distDir = if ($OutputDir) { [IO.Path]::GetFullPath($OutputDir) } else { Join-Path $repoRoot "dist" }
New-Item -ItemType Directory -Path $distDir -Force | Out-Null

function Invoke-Checked([string]$What, [scriptblock]$Command) {
    Write-Host "==> $What"
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

# ---------------------------------------------------------------- build exes
if (-not $SkipBuild) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "cargo not found on PATH; install Rust (https://rustup.rs) or use -SkipBuild with staged dist\"
    }
    $cargoArgs = @("build", "--release", "-p", "jdm-app", "-p", "jdm-msghost")
    if ($UseZigbuild) {
        if (-not $Target) { $Target = "x86_64-pc-windows-gnu" }
        if (-not (Get-Command cargo-zigbuild -ErrorAction SilentlyContinue)) {
            throw "-UseZigbuild needs cargo-zigbuild (cargo install cargo-zigbuild) and zig on PATH"
        }
        $cargoArgs = @("zigbuild", "--release", "-p", "jdm-app", "-p", "jdm-msghost")
    }
    if ($Target) { $cargoArgs += @("--target", $Target) }
    Push-Location $repoRoot
    try { Invoke-Checked "cargo $($cargoArgs -join ' ')" { & cargo @cargoArgs } }
    finally { Pop-Location }

    $releaseDir = if ($Target) {
        Join-Path $repoRoot "target\$Target\release"
    } else {
        Join-Path $repoRoot "target\release"
    }
    foreach ($pair in @(@("JDM.exe", "JDM.exe"), @("jdm-msghost.exe", "JDMMsgHost.exe"))) {
        $src = Join-Path $releaseDir $pair[0]
        if (-not (Test-Path -LiteralPath $src)) { throw "built exe not found: $src" }
        Copy-Item -LiteralPath $src -Destination (Join-Path $distDir $pair[1]) -Force
        Write-Host "staged: dist\$($pair[1]) ($((Get-Item $src).Length) bytes)"
    }
} else {
    Write-Host "==> -SkipBuild: using already-staged dist\"
}

if (-not (Test-Path -LiteralPath (Join-Path $distDir "JDM.exe"))) {
    throw "dist\JDM.exe missing; build first (drop -SkipBuild) -- jdm.iss refuses to compile without it"
}
if (-not (Test-Path -LiteralPath (Join-Path $distDir "JDMMsgHost.exe"))) {
    Write-Warning "dist\JDMMsgHost.exe missing: installer will ship without the native-messaging host"
}

# ---------------------------------------------------------------- extension
if ($BuildExtension) {
    $packager = Join-Path $repoRoot "extension\package.mjs"
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
        throw "-BuildExtension needs node on PATH"
    }
    Invoke-Checked "node extension\package.mjs" { & node $packager }
}
foreach ($browser in @("chrome-edge", "firefox")) {
    $manifest = Join-Path $repoRoot "extension\dist\$browser\manifest.json"
    if (-not (Test-Path -LiteralPath $manifest)) {
        Write-Warning "extension\dist\$browser not built: installer will ship without $browser extension files (use -BuildExtension)"
    }
}

# ---------------------------------------------------------------- find ISCC
function Find-Iscc {
    if ($IsccPath) {
        if (Test-Path -LiteralPath $IsccPath) { return (Resolve-Path $IsccPath).Path }
        throw "-IsccPath given but not found: $IsccPath"
    }
    foreach ($envVar in @($env:ISCC_PATH, $env:INNO_SETUP_PATH)) {
        if ($envVar -and (Test-Path -LiteralPath $envVar)) { return (Resolve-Path $envVar).Path }
    }
    $onPath = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    $candidates = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 5\ISCC.exe"
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) { return $candidate }
    }
    return $null
}

$iscc = Find-Iscc
if (-not $iscc) {
    throw "ISCC.exe (Inno Setup 6) not found. Install it (winget install JRSoftware.InnoSetup, or https://jrsoftware.org/isdl.php) or pass -IsccPath / set ISCC_PATH."
}
Write-Host "ISCC: $iscc"

# ---------------------------------------------------------------- compile
$iss = Join-Path $PSScriptRoot "jdm.iss"
Invoke-Checked "ISCC jdm.iss (version $Version)" {
    & $iscc "/DMyAppVersion=$Version" "/O$distDir" $iss
}

$setup = Join-Path $distDir "JDM-Setup.exe"
if (-not (Test-Path -LiteralPath $setup)) { throw "ISCC succeeded but $setup was not produced" }

# ---------------------------------------------------------------- hash
$hash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
$hashFile = "$setup.sha256"
"$hash  JDM-Setup.exe" | Set-Content -LiteralPath $hashFile -Encoding ascii
$sizeMb = [math]::Round((Get-Item $setup).Length / 1MB, 2)
Write-Host ""
Write-Host "JDM-Setup.exe  version=$Version  size=${sizeMb} MB  (unsigned)"
Write-Host "SHA256: $hash"
Write-Host "hash file: $hashFile"
