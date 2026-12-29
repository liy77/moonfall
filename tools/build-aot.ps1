# Full host, with the native plans folded into the executable.
param([string]$Mikasa = $env:MIKASA, [switch]$SkipIcon, [switch]$Release)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
if (!$Mikasa -and (Test-Path "$root/.toolchain/mikasa.exe")) { $Mikasa = "$root/.toolchain/mikasa.exe" }
if (!$Mikasa -and (Test-Path "$root/../Projects/mikasa/target/release/mikasa.exe")) { $Mikasa = "$root/../Projects/mikasa/target/release/mikasa.exe" }
& "$PSScriptRoot/test-native-policy.ps1" -Mikasa $Mikasa
& "$PSScriptRoot\build-app.ps1" -Mikasa $Mikasa -SkipIcon:$SkipIcon -Release:$Release
if ($env:CFORGE_CHECK -eq '1') { return }
$out = Join-Path $root "dist\aot"
[void][IO.Directory]::CreateDirectory($out)
Copy-Item -LiteralPath "$root\dist\MoonFall.exe" -Destination "$out\MoonFall.exe" -Force
