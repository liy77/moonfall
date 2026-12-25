param([string]$Mikasa = "C:\Users\hcsbr\Projects\mikasa-moonfall\target\release\mikasa.exe")

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ("moonfall-precise-" + [guid]::NewGuid().ToString())
$previousData = $env:MOONFALL_TEST_DATA
try {
    New-Item -ItemType Directory -Path (Join-Path $temp "src") | Out-Null
    Copy-Item (Join-Path $PSScriptRoot "precise_mascot\main.mika") (Join-Path $temp "src\main.mika")
    Copy-Item (Join-Path $root "host\prefs.mika") (Join-Path $temp "src\prefs.mika")
    Copy-Item (Join-Path $root "host\mascot_frame.mika") (Join-Path $temp "src\mascot_frame.mika")
    $properties = @'
name = "moonfall_mascot_typecheck"
version = "0.1.0"
edition = 2021
syntax = "precise"
sources = ["src"]
main = "src/main.mika"
offline = true

$dependencies
    serde_json = "1"
'@
    [IO.File]::WriteAllText((Join-Path $temp "properties.kson"), $properties, [Text.UTF8Encoding]::new($false))
    & $Mikasa build --backend rust --debug $temp
    if ($LASTEXITCODE -ne 0) { throw "Precise host type-check failed ($LASTEXITCODE)" }
    $env:MOONFALL_TEST_DATA = Join-Path $temp "data"
    & (Join-Path $temp "dist\moonfall_mascot_typecheck.exe")
    if ($LASTEXITCODE -ne 0) { throw "Precise host integration test failed ($LASTEXITCODE)" }
    Write-Output "precise-mascot-host: ok"
} finally {
    $env:MOONFALL_TEST_DATA = $previousData
    if (Test-Path $temp) { Remove-Item -Recurse -Force $temp }
}
