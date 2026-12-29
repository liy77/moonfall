# Native UI glyphs in 24-unit coordinates, exported at 3x for high-DPI screens.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore, WindowsBase
$dir = Join-Path $PSScriptRoot '..\ui\assets\ui'
$glyphs = @{
    sync = 'M 3 10 A 9 9 0 0 1 18.5 6 L 21 9 M 21 3.6 V 9 H 15.6 M 21 14 A 9 9 0 0 1 5.5 18 L 3 15 M 3 20.4 V 15 H 8.4'
    target = 'M 14.4 3.3 A 9 9 0 1 0 20.7 9.6 M 11.8 7.2 A 5 5 0 1 0 16.8 12.2 M 11.8 12.2 L 17.4 6.6 V 4 L 20.6 0.9 V 3.4 H 23.1 L 20 6.6 H 17.4'
    pause = 'M 12 2.2 A 9.8 9.8 0 1 1 11.99 2.2 Z M 9.9 8.6 V 15.4 M 14.1 8.6 V 15.4'
    resume = 'M 12 2.2 A 9.8 9.8 0 1 1 11.99 2.2 Z M 10 8.2 L 15.8 12 10 15.8 Z'
    reload = 'M 19.5 12 A 7.5 7.5 0 1 1 17.2 6.6 L 19.8 9.2 M 20 4.5 V 9.4 H 15.1'
    globe = 'M 12 3 A 9 9 0 1 1 11.99 3 Z M 3.4 12 H 20.6 M 12 3 C 7.6 7.6 7.6 16.4 12 21 C 16.4 16.4 16.4 7.6 12 3'
    more = 'M 4 12 H 4.1 M 12 12 H 12.1 M 20 12 H 20.1'
}
foreach ($key in $glyphs.Keys) {
    $visual = [Windows.Media.DrawingVisual]::new()
    $canvas = $visual.RenderOpen()
    $canvas.PushTransform([Windows.Media.ScaleTransform]::new(3,3))
    $brush = [Windows.Media.SolidColorBrush]::new([Windows.Media.Color]::FromRgb(203,214,235))
    $pen = [Windows.Media.Pen]::new($brush, $(if ($key -eq 'more') {3.4} else {1.9}))
    $pen.LineJoin = $pen.StartLineCap = $pen.EndLineCap = 'Round'
    $canvas.DrawGeometry($null, $pen, [Windows.Media.Geometry]::Parse($glyphs[$key]))
    $canvas.Pop()
    $canvas.Close()
    $bitmap = [Windows.Media.Imaging.RenderTargetBitmap]::new(72,72,96,96,[Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($visual)
    $encoder = [Windows.Media.Imaging.PngBitmapEncoder]::new()
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $file = [IO.File]::Create((Join-Path $dir "chat_$key.png"))
    try { $encoder.Save($file) } finally { $file.Dispose() }
}
