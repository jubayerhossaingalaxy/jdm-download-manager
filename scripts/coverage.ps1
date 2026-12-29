<#
.SYNOPSIS
  JDM coverage (Windows/CI). Mirror of scripts/coverage.sh.
.DESCRIPTION
  Primary path: cargo-llvm-cov (cargo install cargo-llvm-cov --locked,
  needs the llvm-tools-preview rustup component). Writes coverage\summary.txt
  and coverage\lcov.info and prints the real TOTAL line -- never an invented %.
  Fallback: -C instrument-coverage + llvm-profdata/llvm-cov from the rustup
  sysroot; if those tools are missing too, exits 3 with install instructions
  (instrumented tests still run first, so test failures surface).
.EXAMPLE
  pwsh scripts/coverage.ps1
.EXAMPLE
  pwsh scripts/coverage.ps1 -Packages jdm-core,jdm-engine -FailUnder 80
#>
[CmdletBinding()]
param(
    [string[]]$Packages = @("jdm-core", "jdm-engine", "jdm-store"),
    [string]$OutputDir = "coverage",
    [double]$FailUnder = 0   # 0 = report only, no gate
)

$ErrorActionPreference = "Stop"
if (Get-Variable PSNativeCommandUseErrorActionPreference -ErrorAction SilentlyContinue) {
    $PSNativeCommandUseErrorActionPreference = $true
}
$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "cargo not found on PATH; install Rust (https://rustup.rs)"
    }
    New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
    $pkgArgs = @()
    foreach ($p in $Packages) { $pkgArgs += @("-p", $p) }
    Write-Host "==> coverage packages: $($Packages -join ' ')"
    Write-Host "==> output dir: $OutputDir"

    # cargo-llvm-cov needs llvm-tools-preview; without it it PROMPTS on
    # stdin and hangs CI. Check the sysroot first, install via rustup.
    $sysrootEarly = (& rustc --print sysroot).Trim()
    $hostEarly = ((& rustc -vV | Where-Object { $_ -match '^host:' }) -replace '^host:\s*', '')
    $llvmCovExe = Join-Path $sysrootEarly "lib\rustlib\$hostEarly\bin\llvm-cov.exe"
    if (-not (Test-Path $llvmCovExe) -and (Get-Command rustup -ErrorAction SilentlyContinue)) {
        Write-Host "==> llvm-tools-preview missing; rustup component add llvm-tools-preview"
        & rustup component add llvm-tools-preview
    }
    $hasLlvmCov = $false
    try {
        & cargo llvm-cov --version *> $null
        $hasLlvmCov = ($LASTEXITCODE -eq 0) -and (Test-Path $llvmCovExe)
    } catch { $hasLlvmCov = $false }

    if ($hasLlvmCov) {
        Write-Host "==> using cargo-llvm-cov"
        & cargo llvm-cov --no-report @pkgArgs
        if ($LASTEXITCODE -ne 0) { throw "cargo llvm-cov test run failed ($LASTEXITCODE)" }
        $summary = & cargo llvm-cov report --summary-only
        if ($LASTEXITCODE -ne 0) { throw "cargo llvm-cov report failed ($LASTEXITCODE)" }
        $summary | Tee-Object -FilePath (Join-Path $OutputDir "summary.txt")
        & cargo llvm-cov report --lcov --output-path (Join-Path $OutputDir "lcov.info")
        if ($LASTEXITCODE -ne 0) { throw "cargo llvm-cov lcov export failed ($LASTEXITCODE)" }
        Write-Host "==> lcov: $OutputDir\lcov.info"
        $total = $summary | Where-Object { $_ -match '^TOTAL' } | Select-Object -First 1
        if ($total) {
            Write-Host "==> $total"
            # TOTAL columns: TOTAL regions missed cover% functions missed
            # exec% lines missed cover% branches missed cover% -> line
            # coverage is field 10 (index 9); last field is branch cover.
            $linePct = [double](($total -split '\s+')[9].TrimEnd('%'))
            Write-Host "==> line coverage: $linePct% ($($Packages -join ' '))"
            if ($FailUnder -gt 0 -and $linePct -lt $FailUnder) {
                throw "FAIL: line coverage $linePct% < $FailUnder%"
            }
        }
        return
    }

    Write-Warning "cargo-llvm-cov not found; falling back to -C instrument-coverage"
    $sysroot = (& rustc --print sysroot).Trim()
    $hostLine = (& rustc -vV | Where-Object { $_ -match '^host:' }) -replace '^host:\s*', ''
    $llvmBin = Join-Path $sysroot "lib\rustlib\$hostLine\bin"
    $profdata = Join-Path $llvmBin "llvm-profdata.exe"
    $llvmCov = Join-Path $llvmBin "llvm-cov.exe"

    $env:RUSTFLAGS = "$env:RUSTFLAGS -C instrument-coverage".Trim()
    $env:LLVM_PROFILE_FILE = Join-Path (Resolve-Path $OutputDir) "jdm-%p-%m.profraw"
    Remove-Item (Join-Path $OutputDir "*.profraw") -ErrorAction SilentlyContinue
    & cargo test @pkgArgs
    if ($LASTEXITCODE -ne 0) { throw "instrumented cargo test failed ($LASTEXITCODE)" }

    $profraws = @(Get-ChildItem (Join-Path $OutputDir "*.profraw") -ErrorAction SilentlyContinue)
    if ($profraws.Count -eq 0) { throw "instrumented tests produced no .profraw files" }
    if (-not (Test-Path $profdata) -or -not (Test-Path $llvmCov)) {
        Write-Host "llvm-profdata/llvm-cov not in $llvmBin. Install one of:"
        Write-Host "  rustup component add llvm-tools-preview"
        Write-Host "  cargo install cargo-llvm-cov --locked   (preferred)"
        Write-Host "Raw profiles kept in $OutputDir ($($profraws.Count) files)."
        exit 3
    }

    $merged = Join-Path $OutputDir "coverage.profdata"
    & $profdata merge -sparse @($profraws.FullName) -o $merged
    if ($LASTEXITCODE -ne 0) { throw "llvm-profdata merge failed ($LASTEXITCODE)" }
    $objects = @()
    Get-ChildItem "target\debug\deps\*.exe" -ErrorAction SilentlyContinue |
        ForEach-Object { $objects += @("-object", $_.FullName) }
    if ($objects.Count -eq 0) { throw "no test binaries found under target\debug\deps" }
    & $llvmCov report @objects "-instr-profile=$merged" `
        "-ignore-filename-regex=(\.cargo|rustc)/" |
        Tee-Object -FilePath (Join-Path $OutputDir "summary.txt")
    & $llvmCov export @objects "-instr-profile=$merged" -format=lcov `
        "-ignore-filename-regex=(\.cargo|rustc)/" |
        Set-Content (Join-Path $OutputDir "lcov.info")
    Write-Host "==> lcov: $OutputDir\lcov.info"
}
finally {
    Pop-Location
}
