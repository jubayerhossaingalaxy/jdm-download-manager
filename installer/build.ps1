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
    4. Check WinDivert vendor staging (installer\vendor\windivert\):
       warn + continue without the driver by default, or fail loudly with
       -RequireWinDivert. Driver binaries are never downloaded/committed.
    5. SHA-256 hash the result into dist\JDM-Setup.exe.sha256 and print
       version + size + hash (installer filename is stable across versions).
  The build is unsigned; SmartScreen will warn (More info -> Run anyway).
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File installer\build.ps1
.EXAMPLE
  pwsh installer/build.ps1 -Version 0.5.1 -UseZigbuild
.EXAMPLE
  pwsh installer/build.ps1 -SkipBuild   # dist\ already staged (CI artifact)
#>
[CmdletBinding()]
param(
    [string]$Version = "0.5.1",
    [switch]$SkipBuild,
    [switch]$UseZigbuild,
    [string]$Target = "",          # default: native, or x86_64-pc-windows-gnu with -UseZigbuild
    [switch]$BuildExtension,
    [switch]$RequireWinDivert,     # release builds: fail if vendor driver absent
    [string]$IsccPath = "",
    [string]$OutputDir = ""        # default: <repo>\dist
)

$ErrorActionPreference = "Stop"
if (Get-Variable PSNativeCommandUseErrorActionPreference -ErrorAction SilentlyContinue) {
    $PSNativeCommandUseErrorActionPreference = $true
}

if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must be three-part (e.g. 0.5.1), got: $Version"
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

# ---------------------------------------------------------------- WinDivert
# Vendor files are staged by a human from the official signed release into
# installer\vendor\windivert\<arch>\ (see that folder's README.md for the
# exact layout); this script never downloads or commits driver binaries.
# A set counts only with BOTH WinDivert.dll and the signed .sys; .cat/.inf
# are optional include-if-provided files. Absent/partial = warning and the
# installer ships without the driver (extension + clipboard still work),
# unless -RequireWinDivert turns it into a loud failure for releases.
$vendorDir = Join-Path $repoRoot "installer\vendor\windivert"
$winDivertSets = @(
    @{ Arch = "x64";   Sys = "WinDivert64.sys";    Optional = @("WinDivert64.cat", "windivert64.inf") },
    @{ Arch = "arm64"; Sys = "WinDivertARM64.sys"; Optional = @("WinDivertARM64.cat", "windivertarm64.inf") }
)
$completeSets = @()
foreach ($set in $winDivertSets) {
    $dll = Join-Path $vendorDir "$($set.Arch)\WinDivert.dll"
    $sys = Join-Path $vendorDir "$($set.Arch)\$($set.Sys)"
    $hasDll = Test-Path -LiteralPath $dll
    $hasSys = Test-Path -LiteralPath $sys
    if ($hasDll -and $hasSys) {
        $completeSets += $set.Arch
        Write-Host "WinDivert $($set.Arch): staged (WinDivert.dll + $($set.Sys))"
        foreach ($opt in $set.Optional) {
            $optPath = Join-Path $vendorDir "$($set.Arch)\$opt"
            if (Test-Path -LiteralPath $optPath) { Write-Host "WinDivert $($set.Arch): optional $opt staged, will be included" }
        }
    } elseif ($hasDll -or $hasSys) {
        Write-Warning "WinDivert $($set.Arch) set is partial (need both WinDivert.dll and $($set.Sys)): $($set.Arch) driver will be skipped"
    }
}
$licenseStaged = @("LICENSE", "LICENSE.txt", "WinDivert-license.txt") |
    Where-Object { Test-Path -LiteralPath (Join-Path $vendorDir $_) } |
    Select-Object -First 1
if ($completeSets.Count -eq 0) {
    $msg = "WinDivert vendor files not staged in installer\vendor\windivert\: installer will ship WITHOUT the network-monitor driver (extension + clipboard capture still work). Stage the official signed release per installer\vendor\windivert\README.md"
    if ($RequireWinDivert) { throw "$msg [-RequireWinDivert]" }
    Write-Warning $msg
} elseif (-not $licenseStaged) {
    $msg = "WinDivert driver staged but no LICENSE file in installer\vendor\windivert\: stage the upstream license (installed as WinDivert-license.txt)"
    if ($RequireWinDivert) { throw "$msg [-RequireWinDivert]" }
    Write-Warning $msg
} elseif ($RequireWinDivert -and ($completeSets -notcontains "x64")) {
    throw "WinDivert x64 set missing: this is the x64 installer, so -RequireWinDivert needs installer\vendor\windivert\x64\WinDivert.dll + WinDivert64.sys"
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
