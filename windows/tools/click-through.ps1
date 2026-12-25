param(
    [string]$Mui = "ui\versailles.mui",
    # "x,y;x,y" pairs in client coordinates (DIPs at 100% scale)
    [string]$Clicks = "742,501",
    [string]$OutDir = "$env:TEMP\versailles-clicks"
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
Add-Type @"
using System; using System.Runtime.InteropServices;
public class ClickWin {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern void keybd_event(byte v, byte s, int f, int e);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(int f, int x, int y, int d, int e);
  public struct POINT { public int X, Y; }
}
"@
Get-Process mui-native -ErrorAction SilentlyContinue | Stop-Process -Force
New-Item -ItemType Directory -Force $OutDir | Out-Null
$err = Join-Path $OutDir "stderr.txt"
$p = Start-Process -FilePath "$root\bin\mui-native.exe" -ArgumentList $Mui -WorkingDirectory $root -RedirectStandardError $err -PassThru
Start-Sleep 3
$step = 0
foreach ($c in $Clicks.Split(";")) {
    $step++
    if ($p.HasExited) { "exited before click $step (code $($p.ExitCode))"; break }
    $h = (Get-Process -Id $p.Id).MainWindowHandle
    [ClickWin]::keybd_event(0x12, 0, 0, 0); [ClickWin]::keybd_event(0x12, 0, 2, 0)
    [ClickWin]::ShowWindow($h, 9) | Out-Null
    [ClickWin]::SetForegroundWindow($h) | Out-Null
    Start-Sleep -Milliseconds 250
    $xy = $c.Split(","); $pt = New-Object ClickWin+POINT; $pt.X = [int]$xy[0]; $pt.Y = [int]$xy[1]
    [ClickWin]::ClientToScreen($h, [ref]$pt) | Out-Null
    [ClickWin]::SetCursorPos($pt.X, $pt.Y) | Out-Null
    Start-Sleep -Milliseconds 150
    [ClickWin]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 70; [ClickWin]::mouse_event(4, 0, 0, 0, 0)
    Start-Sleep -Milliseconds 1200
    if ($p.HasExited) { "exited after click $step at $c (code $($p.ExitCode))"; break }
    & "$PSScriptRoot\capture-window.ps1" -Title Versailles -Out (Join-Path $OutDir "step-$step.png") | Out-Null
    "step $step ok ($c)"
}
Get-Content $err
