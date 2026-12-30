<#
.SYNOPSIS
  JDM visual-regression capture (Windows only; runs JDM only, never IDM).
.DESCRIPTION
  Launches JDM.exe, waits for its main window (polls EnumWindows for a
  visible top-level window owned by the launched PID instead of a blind
  sleep), restores/foregrounds it, screenshots that window rectangle via
  Win32 PrintWindow(PW_RENDERFULLCONTENT) with a CopyFromScreen fallback,
  saves a PNG, verifies the file, then closes only the process it launched
  (graceful CloseMainWindow first, force-kill as last resort).
  Backward compatible: -Exe and -Out keep their Phase-2 meaning/defaults.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File tests\visual\capture.ps1 `
      -Exe dist\JDM.exe -Out jdm-main.png
#>
[CmdletBinding()]
param(
    [string]$Exe = "target\release\JDM.exe",
    [string]$Out = "jdm-main.png",
    [int]$TimeoutSec = 30,     # max wait for the main window to appear
    [int]$SettleSec = 2,       # extra wait after window appears (first paint)
    [string]$WindowTitleLike = "*",  # optional title filter, e.g. "*Jubayer*"
    [string[]]$AppArgs = @()   # extra arguments passed to JDM.exe
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $Exe)) {
    throw "JDM executable not found: $Exe (build it first, e.g. installer\build.ps1)"
}
$exePath = (Resolve-Path -LiteralPath $Exe).Path
$outPath = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Out))
$outDir = Split-Path -Parent $outPath
if ($outDir -and -not (Test-Path -LiteralPath $outDir)) {
    New-Item -ItemType Directory -Path $outDir -Force | Out-Null
}

Add-Type -AssemblyName System.Drawing

if (-not ("JdmCapture.Win32" -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

namespace JdmCapture {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    public static class Win32 {
        [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr p);
        [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
        [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
        [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern int GetWindowText(IntPtr h, StringBuilder s, int max);
        [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
        [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
        [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
        [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    }
}
'@
}
# Physical pixels, not scaled ones, so CI shots are comparable at 100% DPI.
[void][JdmCapture.Win32]::SetProcessDPIAware()

function Find-MainWindow([int]$ProcessId, [string]$TitleLike) {
    # Largest visible top-level window of the process (main window, not a
    # tooltip/tray helper). Returns @{ Handle; Title; Rect } or $null.
    $script:found = $null
    $script:foundArea = 0
    $cb = [JdmCapture.EnumWindowsProc]{
        param($hWnd, $lParam)
        $pidOfWindow = [uint32]0
        [void][JdmCapture.Win32]::GetWindowThreadProcessId($hWnd, [ref]$pidOfWindow)
        if ($pidOfWindow -ne $ProcessId) { return $true }
        if (-not [JdmCapture.Win32]::IsWindowVisible($hWnd)) { return $true }
        $rect = New-Object JdmCapture.RECT
        if (-not [JdmCapture.Win32]::GetWindowRect($hWnd, [ref]$rect)) { return $true }
        $w = $rect.Right - $rect.Left; $h = $rect.Bottom - $rect.Top
        if ($w -lt 200 -or $h -lt 120) { return $true }  # skip helpers/popups
        $sb = New-Object Text.StringBuilder 512
        [void][JdmCapture.Win32]::GetWindowText($hWnd, $sb, $sb.Capacity)
        $title = $sb.ToString()
        if ($title -notlike $TitleLike) { return $true }
        if (($w * $h) -gt $script:foundArea) {
            $script:foundArea = $w * $h
            $script:found = @{ Handle = $hWnd; Title = $title; Rect = $rect }
        }
        return $true
    }
    [void][JdmCapture.Win32]::EnumWindows($cb, [IntPtr]::Zero)
    return $script:found
}

$proc = $null
try {
    Write-Host "launching: $exePath"
    $startParams = @{ FilePath = $exePath; PassThru = $true }
    if ($AppArgs.Count -gt 0) { $startParams.ArgumentList = $AppArgs }
    $proc = Start-Process @startParams

    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    $window = $null
    while ((Get-Date) -lt $deadline) {
        if ($proc.HasExited) {
            throw "JDM exited early with code $($proc.ExitCode) before showing a window"
        }
        $window = Find-MainWindow -ProcessId $proc.Id -TitleLike "*"  # main first; dialog filter applied after settle
        if ($window) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $window) {
        throw "no visible main window for JDM (pid $($proc.Id)) within ${TimeoutSec}s"
    }
    Write-Host "main window: '$($window.Title)' hwnd=$($window.Handle)"

    [void][JdmCapture.Win32]::ShowWindow($window.Handle, 9)  # SW_RESTORE
    [void][JdmCapture.Win32]::SetForegroundWindow($window.Handle)
    Start-Sleep -Seconds $SettleSec

    # A test dialog (JDM_TEST_DIALOG) opens after the main window; re-find
    # so the title filter can select the dialog instead of the main window.
    $again = Find-MainWindow -ProcessId $proc.Id -TitleLike $WindowTitleLike
    if ($again) { $window = $again; Write-Host "capture window: '$($window.Title)'" }

    # Re-read the rect after restore/foreground; it may have moved/resized.
    $rect = New-Object JdmCapture.RECT
    if (-not [JdmCapture.Win32]::GetWindowRect($window.Handle, [ref]$rect)) {
        throw "GetWindowRect failed for JDM main window"
    }
    $width = $rect.Right - $rect.Left
    $height = $rect.Bottom - $rect.Top
    if ($width -le 0 -or $height -le 0) { throw "bad window size ${width}x${height}" }

    $bmp = New-Object Drawing.Bitmap($width, $height)
    try {
        $gfx = [Drawing.Graphics]::FromImage($bmp)
        try {
            $hdc = $gfx.GetHdc()
            try {
                # PW_RENDERFULLCONTENT (2): capture Direct2D/composited content.
                $printed = [JdmCapture.Win32]::PrintWindow($window.Handle, $hdc, 2)
            } finally { $gfx.ReleaseHdc($hdc) }
            if (-not $printed) {
                Write-Host "PrintWindow failed; falling back to CopyFromScreen"
                $gfx.CopyFromScreen($rect.Left, $rect.Top, 0, 0,
                                    (New-Object Drawing.Size($width, $height)))
            }
        } finally { $gfx.Dispose() }
        $bmp.Save($outPath, [Drawing.Imaging.ImageFormat]::Png)
    } finally { $bmp.Dispose() }

    $file = Get-Item -LiteralPath $outPath
    if ($file.Length -le 0) { throw "screenshot file is empty: $outPath" }
    Write-Host "screenshot saved: $outPath (${width}x${height}, $($file.Length) bytes)"
}
finally {
    if ($proc -and -not $proc.HasExited) {
        try { [void]$proc.CloseMainWindow() } catch { }
        if (-not $proc.WaitForExit(5000)) {
            Write-Host "JDM did not close gracefully; stopping pid $($proc.Id)"
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        }
    }
}
