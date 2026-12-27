$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path $PSScriptRoot -Parent
$dir = Join-Path $root 'ui\assets\luna'
function Brush($color) { [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($color)) }
$ink = Brush '#18192f'
$shade = Brush '#abb4d8'
$face = Brush '#eef1ff'
$cheek = Brush '#ffb8ca'
$edge = Brush '#a2abdf'
$white = [Drawing.Brushes]::White
$pen = [Drawing.Pen]::new($ink, 5)
$pen.StartCap = $pen.EndCap = [Drawing.Drawing2D.LineCap]::Round
try {
    # Per mood: the 32 frames of the loop, then 25 still ones looking around (moods 1 to 5; the
    # calm face has its own set). A gaze moves the whole eye, 4 px across and 3 px down a step.
    foreach ($mood in 0..5) {
        $last = if ($mood) { 56 } else { 31 }
        foreach ($index in 0..$last) {
            $cell = $index - 32
            $frame = if ($cell -lt 0) { $index } else { 0 }
            $phase = $frame / 32.0
            $wave = [Math]::Sin(2 * [Math]::PI * $phase)
            $blink = [Math]::Max(0, 1 - [Math]::Abs($frame - 25) / 2.5)
            $eyeHeight = @(26, 34, 26, 24, 20, 25)[$mood] * (1 - 0.88 * $blink)
            $dx = @(5, 2, 4, 7, 2, 2)[$mood] * $wave
            $dy = @(0, -2, -8, 0, 0, -3)[$mood]
            $name = 'motion-{0:D3}.png' -f ($mood * 32 + $frame)
            if ($cell -ge 0) {
                $dx += ($cell % 5 - 2) * 4 / 1.34
                $dy += ([Math]::Floor($cell / 5) - 2) * 3 / 1.34
                $name = 'gaze-m{0}-{1:D2}.png' -f $mood, $cell
            }
            $bmp = [Drawing.Bitmap]::new(192, 192, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
            $g = [Drawing.Graphics]::FromImage($bmp)
            $g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
            $g.TranslateTransform(96, 96 + 2.5 * $wave)
            $g.RotateTransform(7 * $wave)
            $g.ScaleTransform(1.34, 1.34)
            $g.TranslateTransform(-64, -64)
            $g.FillEllipse($ink, 4, 4, 120, 120)
            $g.FillEllipse($edge, 7, 7, 114, 114)
            $g.FillEllipse($face, 11, 10, 100, 99)
            $g.FillEllipse($shade, 25, 28, 15, 14)
            $g.FillEllipse($shade, 43, 20, 7, 7)
            $g.FillEllipse($shade, 85, 90, 12, 11)
            $g.FillEllipse($shade, 98, 82, 6, 6)
            $g.FillEllipse($cheek, 22, 73, 16, 7)
            $g.FillEllipse($cheek, 90, 73, 16, 7)
            foreach ($x in 44, 84) {
                $g.FillEllipse($ink, [single]($x + $dx - 8), [single](60 + $dy - $eyeHeight / 2), 16, [single]$eyeHeight)
                if ($eyeHeight -gt 10) {
                    $g.FillEllipse($white, [single]($x + $dx - 5), [single](63 + $dy - $eyeHeight / 2), 6, 6)
                }
            }
            if ($mood -eq 2 -or $mood -eq 5) {
                $g.FillEllipse($ink, 59, 75, 10, 11)
                $g.DrawLine($pen, 74, 30, 88, 26)
            } else {
                $g.DrawArc($pen, 56, 70, 16, 13, 15, 150)
            }
            $bmp.Save((Join-Path $dir $name), [Drawing.Imaging.ImageFormat]::Png)
            $g.Dispose()
            $bmp.Dispose()
        }
    }
} finally {
    $pen.Dispose()
    foreach ($brush in $ink,$shade,$face,$cheek,$edge) { $brush.Dispose() }
}
