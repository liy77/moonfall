# Renders monochrome provider marks (Simple Icons, CC0) to white PNGs in ui/assets/providers.
param([int]$Size = 64, [switch]$QuebraGalhoOnly)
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

# Official favicon from https://www.quebragalho.dev/icon.png (not Simple Icons).
# Convert the green channel to coverage, removing the dark background and halo.
$source = [Windows.Media.Imaging.BitmapImage]::new([uri](Join-Path $PSScriptRoot 'quebragalho-source.png'))
$src = [Windows.Media.Imaging.FormatConvertedBitmap]::new($source, [Windows.Media.PixelFormats]::Bgra32, $null, 0)
$stride = $src.PixelWidth * 4
$pixels = [byte[]]::new($stride * $src.PixelHeight)
$src.CopyPixels($pixels, $stride, 0)
for ($i=0; $i -lt $pixels.Length; $i+=4) {
    $alpha = [Math]::Max(0.0, [Math]::Min(1.0, ($pixels[$i+1] - 35) / 205.0))
    $pixels[$i+3] = [byte]($pixels[$i+3] * $alpha)
    $pixels[$i] = $pixels[$i+1] = $pixels[$i+2] = 255
}
$mark = [Windows.Media.Imaging.BitmapSource]::Create($src.PixelWidth,$src.PixelHeight,96,96,$src.Format,$null,$pixels,$stride)
$dv = [Windows.Media.DrawingVisual]::new()
[Windows.Media.RenderOptions]::SetBitmapScalingMode($dv, 'HighQuality')
$dc = $dv.RenderOpen()
$dc.DrawImage($mark, [Windows.Rect]::new(0,0,$Size,$Size))
$dc.Close()
Save-Visual $dv (Join-Path $out 'quebragalho.png')
if ($QuebraGalhoOnly) { return }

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
$monograms = @{ jev = "J" }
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
