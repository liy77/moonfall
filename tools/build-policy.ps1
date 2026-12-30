# Translates the ordinary Mikasa of policy/src into policy/dist/rust, which the Precise host depends on.
param([string]$Mikasa = 'mikasa')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
& $Mikasa build --backend rust (Join-Path $root 'policy') | Out-Null
if ($LASTEXITCODE) { throw 'Mikasa policy build failed' }
