param([string]$OutDir = "$env:TEMP\versailles-preview")
# Renders every onboarding page and settings tab of windows/ui/versailles.mui to PNG, one window at a time.
$ui = Join-Path $PSScriptRoot "..\ui" | Resolve-Path
$exe = Join-Path $PSScriptRoot "..\bin\mui-native.exe" | Resolve-Path
$source = Get-Content -Raw -Encoding UTF8 (Join-Path $ui "versailles.mui")
New-Item -ItemType Directory $OutDir -Force | Out-Null
$shots = @()
0..6 | ForEach-Object { $shots += @{ name = "onboarding-$_"; screen = 0; page = $_; tab = 0 } }
0..8 | ForEach-Object { $shots += @{ name = "settings-$_"; screen = 1; page = 0; tab = $_ } }
foreach ($s in $shots) {
    $variant = $source.Replace("mut screen = signal(0)", "mut screen = signal($($s.screen))").
        Replace("mut page = signal(0)", "mut page = signal($($s.page))").
        Replace("mut tab = signal(0)", "mut tab = signal($($s.tab))")
    $file = Join-Path $ui "_preview.mui"
    [IO.File]::WriteAllText($file, $variant, (New-Object Text.UTF8Encoding $false))
    $p = Start-Process -FilePath $exe -ArgumentList "_preview.mui" -WorkingDirectory $ui -PassThru
    Start-Sleep -Milliseconds 2500
    & (Join-Path $PSScriptRoot "capture-window.ps1") -Title "Versailles" -Out (Join-Path $OutDir "$($s.name).png")
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300
}
Remove-Item (Join-Path $ui "_preview.mui") -ErrorAction SilentlyContinue
