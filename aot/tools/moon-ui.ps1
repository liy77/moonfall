# Captures MoonFall and clicks inside it without moving the desktop cursor.
param(
  [ValidateSet("capture", "click", "page", "type", "key")]
  [string]$Action = "capture",
  [int]$X = 0,
  [int]$Y = 0,
  [string]$Text = "",
  [int]$Key = 0,
  [long]$Target = 0,
  [string]$Out = "$env:TEMP\moonfall-capture.png"
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
if (-not ("MoonUi" -as [type])) {
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class MoonUi {
  public delegate bool Each(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumWindows(Each cb, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr h, Each cb, IntPtr p);
  [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern IntPtr ChildWindowFromPointEx(IntPtr h, POINT p, uint flags);
  [DllImport("user32.dll")] public static extern bool MapWindowPoints(IntPtr from, IntPtr to, ref POINT p, uint count);
  [DllImport("user32.dll")] public static extern IntPtr GetFocus();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  public struct RECT { public int L, T, R, B; }
  public struct POINT { public int X, Y; }
  public static IntPtr Find(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      int p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) {
        var c = new StringBuilder(64); GetClassNameW(h, c, 64);
        if (c.ToString().StartsWith("Mocida")) { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static string Page(IntPtr parent) {
    string found = "none";
    EnumChildWindows(parent, (h, l) => {
      var c = new StringBuilder(64); GetClassNameW(h, c, 64);
      if (c.ToString() == "MozillaWindowClass" && IsWindowVisible(h)) {
        RECT r; GetWindowRect(h, out r);
        found = r.L + "," + r.T + "-" + r.R + "," + r.B;
        return false;
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static string ClickScreen(IntPtr root, int x, int y) {
    var screen = new POINT { X = x, Y = y };
    var local = screen;
    ScreenToClient(root, ref local);
    IntPtr hit = ChildWindowFromPointEx(root, local, 1);
    if (hit == IntPtr.Zero) hit = root;
    var child = local;
    MapWindowPoints(root, hit, ref child, 1);
    IntPtr packed = (IntPtr)((child.Y << 16) | (child.X & 0xffff));
    SendMessage(hit, 0x0200, IntPtr.Zero, packed);
    SendMessage(hit, 0x0201, (IntPtr)1, packed);
    SendMessage(hit, 0x0202, IntPtr.Zero, packed);
    var name = new StringBuilder(64); GetClassNameW(hit, name, 64);
    return "hit=" + hit + " class=" + name + " client=" + child.X + "," + child.Y;
  }
  public static string TypeText(IntPtr root, string text) {
    IntPtr hit = root;
    if (hit == IntPtr.Zero) hit = GetFocus();
    foreach (char ch in text) SendMessage(hit, 0x0102, (IntPtr)ch, IntPtr.Zero);
    var name = new StringBuilder(64); GetClassNameW(hit, name, 64);
    return "focus=" + hit + " class=" + name;
  }
  public static string SendKey(IntPtr root, int key) {
    IntPtr hit = root;
    if (hit == IntPtr.Zero) hit = GetFocus();
    SendMessage(hit, 0x0100, (IntPtr)key, IntPtr.Zero);
    SendMessage(hit, 0x0101, (IntPtr)key, IntPtr.Zero);
    return "key=" + key + " focus=" + hit;
  }
}
"@
}
$proc = Get-Process MoonFall -ErrorAction Stop
$hwnd = [MoonUi]::Find($proc.Id)
if ($hwnd -eq [IntPtr]::Zero) { throw "MoonFall window not found" }
$rect = New-Object MoonUi+RECT
[void][MoonUi]::GetWindowRect($hwnd, [ref]$rect)
if ($Action -eq "page") {
  "hwnd=$hwnd rect=$($rect.L),$($rect.T)-$($rect.R),$($rect.B) page=$([MoonUi]::Page($hwnd))"
  exit 0
}
if ($Action -eq "click") {
  $detail = [MoonUi]::ClickScreen($hwnd, $X, $Y)
  "clicked $X,$Y $detail"
  exit 0
}
if ($Action -eq "type") {
  $dest = if ($Target -ne 0) { [IntPtr]$Target } else { $hwnd }
  [MoonUi]::TypeText($dest, $Text)
  exit 0
}
if ($Action -eq "key") {
  $dest = if ($Target -ne 0) { [IntPtr]$Target } else { $hwnd }
  [MoonUi]::SendKey($dest, $Key)
  exit 0
}
$w = [Math]::Max($rect.R - $rect.L, 1)
$h = [Math]::Max($rect.B - $rect.T, 1)
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$dc = $g.GetHdc()
$ok = [MoonUi]::PrintWindow($hwnd, $dc, 2)
$g.ReleaseHdc($dc)
$g.Dispose()
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
"capture ok=$ok hwnd=$hwnd rect=$($rect.L),$($rect.T)-$($rect.R),$($rect.B) out=$Out"
