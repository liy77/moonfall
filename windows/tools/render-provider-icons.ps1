# Renders monochrome provider marks (Simple Icons, CC0) to white PNGs in ui/assets/providers.
param([int]$Size = 64)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName PresentationCore, PresentationFramework, WindowsBase
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root "ui\assets\providers"
New-Item -ItemType Directory -Force $out | Out-Null

function Save-Visual($visual, $path) {
    $bmp = New-Object Windows.Media.Imaging.RenderTargetBitmap $Size, $Size, 96, 96, ([Windows.Media.PixelFormats]::Pbgra32)
    $bmp.Render($visual)
    $enc = New-Object Windows.Media.Imaging.PngBitmapEncoder
    $enc.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bmp))
    $fs = [IO.File]::Create($path); $enc.Save($fs); $fs.Close()
}

$marks = @{ grok = "cursor"; openai = "openai"; claude = "claude"; anthropic = "anthropic"; gemini = "googlegemini"; opencode = "opencode" }
foreach ($name in $marks.Keys) {
    $svg = curl.exe -s "https://cdn.jsdelivr.net/npm/simple-icons@latest/icons/$($marks[$name]).svg"
    if ($svg -notmatch ' d="([^"]+)"') { throw "no path for $name" }
    $geo = [Windows.Media.Geometry]::Parse($Matches[1])
    $dv = New-Object Windows.Media.DrawingVisual
    $dc = $dv.RenderOpen()
    $scale = $Size / 24.0
    $dc.PushTransform((New-Object Windows.Media.ScaleTransform $scale, $scale))
    $dc.DrawGeometry([Windows.Media.Brushes]::White, $null, $geo)
    $dc.Pop(); $dc.Close()
    Save-Visual $dv (Join-Path $out "$name.png")
    "$name ok"
}

# Providers without a public mark get a monogram in the same weight.
$monograms = @{ jev = "J"; quebragalho = "Q" }
foreach ($name in $monograms.Keys) {
    $dv = New-Object Windows.Media.DrawingVisual
    $dc = $dv.RenderOpen()
    $pen = New-Object Windows.Media.Pen ([Windows.Media.Brushes]::White), ($Size * 0.08)
    $c = New-Object Windows.Point ($Size / 2), ($Size / 2)
    $dc.DrawEllipse($null, $pen, $c, $Size * 0.44, $Size * 0.44)
    $tf = New-Object Windows.Media.Typeface "Segoe UI Semibold"
    $ft = New-Object Windows.Media.FormattedText $monograms[$name], ([Globalization.CultureInfo]::InvariantCulture), ([Windows.FlowDirection]::LeftToRight), $tf, ($Size * 0.5), ([Windows.Media.Brushes]::White), 1.0
    $dc.DrawText($ft, (New-Object Windows.Point (($Size - $ft.Width) / 2), (($Size - $ft.Height) / 2)))
    $dc.Close()
    Save-Visual $dv (Join-Path $out "$name.png")
    "$name ok"
}
