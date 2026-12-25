param(
    [Parameter(Mandatory)][string]$Title,
    [Parameter(Mandatory)][string]$Out,
    [string]$Process = "mui-native"
)
# Captures the largest visible top-level window of a process with this title, for visual comparisons.
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Win {
    public delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr p);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int s);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static List<IntPtr> Find(uint[] pids, string title) {
        var found = new List<IntPtr>();
        EnumWindows((h, p) => {
            uint pid; GetWindowThreadProcessId(h, out pid);
            var s = new StringBuilder(256); GetWindowText(h, s, 256);
            if (IsWindowVisible(h) && Array.IndexOf(pids, pid) >= 0 && s.ToString() == title) found.Add(h);
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@
$pids = [uint32[]](Get-Process $Process -ErrorAction SilentlyContinue | ForEach-Object Id)
if (-not $pids) { throw "process not running: $Process" }
$best = $null; $area = 0
foreach ($h in [Win]::Find($pids, $Title)) {
    $r = New-Object Win+RECT
    [void][Win]::DwmGetWindowAttribute($h, 9, [ref]$r, [Runtime.InteropServices.Marshal]::SizeOf($r))
    $a = ($r.Right - $r.Left) * ($r.Bottom - $r.Top)
    if ($a -gt $area) { $area = $a; $best = @{ h = $h; r = $r } }
}
if (-not $best) { throw "window not found: $Title" }
# PW_RENDERFULLCONTENT reads Direct3D content even when another window covers this one.
$r = New-Object Win+RECT
[void][Win]::GetWindowRect($best.h, [ref]$r)
$w = $r.Right - $r.Left; $hgt = $r.Bottom - $r.Top
$bmp = New-Object Drawing.Bitmap $w, $hgt
$g = [Drawing.Graphics]::FromImage($bmp)
$dc = $g.GetHdc()
[void][Win]::PrintWindow($best.h, $dc, 2)
$g.ReleaseHdc($dc)
$bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
"$Out ${w}x$hgt"
