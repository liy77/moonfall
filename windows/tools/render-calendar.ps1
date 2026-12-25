# Renders the welcome calendar's "19" (Segoe UI 144, tracking -9 like MareScenes.swift) to
# ui/assets/calendar-19.png at 2x. As an image it is layered in document order, so the clock
# drawn after it covers it; native text is always painted above shapes.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName PresentationCore, PresentationFramework, WindowsBase
$root = Split-Path $PSScriptRoot -Parent
$scale = 2
$w = 160; $h = 200
$brush = New-Object Windows.Media.SolidColorBrush ([Windows.Media.Color]::FromRgb(0x14, 0x1b, 0x23))
$face = New-Object Windows.Media.Typeface "Segoe UI"
$dv = New-Object Windows.Media.DrawingVisual
$dc = $dv.RenderOpen()
$dc.PushTransform((New-Object Windows.Media.ScaleTransform $scale, $scale))
foreach ($glyph in @(@("1", 0), @("9", 66))) {
    $ft = New-Object Windows.Media.FormattedText $glyph[0], ([Globalization.CultureInfo]::InvariantCulture), ([Windows.FlowDirection]::LeftToRight), $face, 144, $brush, 1.0
    $dc.DrawText($ft, (New-Object Windows.Point $glyph[1], 0))
}
$dc.Pop(); $dc.Close()
$bmp = New-Object Windows.Media.Imaging.RenderTargetBitmap ($w * $scale), ($h * $scale), 96, 96, ([Windows.Media.PixelFormats]::Pbgra32)
$bmp.Render($dv)
$enc = New-Object Windows.Media.Imaging.PngBitmapEncoder
$enc.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bmp))
$out = Join-Path $root "ui\assets\calendar-19.png"
$fs = [IO.File]::Create($out); $enc.Save($fs); $fs.Close()
$out
