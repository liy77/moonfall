# Compile the native MUI package and all Mikasa jobs with the direct AOT backend.
param([string]$Mikasa = $env:MIKASA, [int]$Tab = 0, [switch]$Onboarding)
$ErrorActionPreference = "Stop"
if ($Tab -lt 0 -or $Tab -gt 15) { throw "Expected a tab in 0..15" }
$root = Split-Path $PSScriptRoot -Parent
$projects = Join-Path $root "..\Projects"
if (!$Mikasa) {
    $local = Join-Path $projects "mikasa\target\release\mikasa.exe"
    $Mikasa = if (Test-Path -LiteralPath $local) { (Resolve-Path -LiteralPath $local).Path } else { "mikasa" }
}
$stage = Join-Path $root "dist\aot-preview\src"
$out = Join-Path $root "dist\aot-preview\direct"
[void][IO.Directory]::CreateDirectory($stage)
$ui = Join-Path $root "ui"
[void][IO.Directory]::CreateDirectory($out)
function Write-MoonFallSource([string]$name, [string]$text) {
    $dest = Join-Path $stage $name
    if (!(Test-Path -LiteralPath $dest) -or [IO.File]::ReadAllText($dest) -cne $text) {
        [IO.File]::WriteAllText($dest, $text, [Text.UTF8Encoding]::new($false))
    }
}
$source = [IO.File]::ReadAllText((Join-Path $ui "moonfall.mui"))
# Expand the shell first, then the shared components inside the screens.
foreach ($pass in 1..2) {
    $source = [regex]::Replace($source, '// @include "([a-z0-9_/]+\.mui)"', {
        param($match)
        [IO.File]::ReadAllText((Join-Path $ui $match.Groups[1].Value)).TrimEnd()
    })
}
if ($source.Contains("// @include")) { throw "Unresolved MUI source" }
if (!$Onboarding) { $source = $source.Replace('mut screen = signal(0)', 'mut screen = signal(1)') }
$source = $source.Replace('mut tab = signal(0)', "mut tab = signal($Tab)")
# The native package includes the four WAV examples independently of model installation.
$source = $source.Replace('if kokoroReady == 1 {', 'if nativeSamples == 1 {')
$source = $source.Replace('mut kokoroReady = signal(0)', 'mut kokoroReady = signal(0)' + [char]10 + '  mut nativeSamples = signal(1)')
$source = $source.Replace('mut speakReplies = signal(0)', 'mut speakReplies = signal(1)').Replace('mut ttsBackend = signal(0)', 'mut ttsBackend = signal(1)')
$source = [regex]::Replace($source, '(?m)^\s*Button\("Remover",[^\n]+kokoroAction = 3 [^\n]+$', '')
Write-MoonFallSource moonfall.mika $source
foreach ($file in Get-ChildItem "$root\native" -File) {
    if ($file.Name -notin "engine.mika", "moonfall_host.mika", "harness_check.mika" -and $file.Extension -in ".mika", ".sidecar") { Write-MoonFallSource $file.Name ([IO.File]::ReadAllText($file.FullName)) }
}
Write-MoonFallSource mascot_frame.mika ([IO.File]::ReadAllText("$root\host\mascot_frame.mika"))
$assets = "$ui\assets"
foreach ($file in [IO.Directory]::EnumerateFiles($assets, "*", [IO.SearchOption]::AllDirectories)) {
    $dest = [IO.Path]::Combine("$out\assets", $file.Substring($assets.Length + 1))
    if (![IO.File]::Exists($dest) -or [IO.File]::GetLastWriteTimeUtc($file) -ne [IO.File]::GetLastWriteTimeUtc($dest)) {
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
        [IO.File]::Copy($file, $dest, $true)
    }
}
Copy-Item -LiteralPath "$root\app\moonfall.ico" -Destination "$stage\app.ico" -Force
$previousHost = $env:MUI_NATIVE_BIN
Push-Location $stage
try {
    if (!$previousHost) {
        $hostPath = Join-Path $projects "mocida\build\desktop\Release-3d-webview\sdk\bin\mui-native.exe"
        $env:MUI_NATIVE_BIN = (Resolve-Path -LiteralPath $hostPath).Path
    }
    & $Mikasa build --backend native moonfall.mika -o "$out\MoonFall.exe"
    if ($LASTEXITCODE) { throw "Mikasa native failed ($LASTEXITCODE)" }
} finally {
    $env:MUI_NATIVE_BIN = $previousHost
    Pop-Location
}
