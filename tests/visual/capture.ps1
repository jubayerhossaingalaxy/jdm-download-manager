# JDM visual regression capture (CI, Windows runner only; runs JDM only, never IDM).
# Launches JDM.exe, waits, screenshots the desktop, closes JDM.
param([string]$Exe = "target\release\JDM.exe", [string]$Out = "jdm-main.png")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$proc = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 4
if ($proc.HasExited) { throw "JDM exited early with code $($proc.ExitCode)" }
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)
$gfx = [System.Drawing.Graphics]::FromImage($bmp)
$gfx.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$gfx.Dispose(); $bmp.Dispose()
Stop-Process -Id $proc.Id -Force
Write-Host "screenshot saved: $Out"
