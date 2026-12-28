param(
    [string]$Astra = $env:ASTRA_BIN,
    [string]$SignalHost = $env:MUI_SIGNAL_HOST_BIN,
    [int]$TimeoutSeconds = 0,
    [string]$Mikasa = $env:MIKASA
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$entry = Join-Path $root "native\moonfall_host.mika"

$projects = Join-Path $root "..\Projects"
if (!$Astra -and !$Mikasa) {
    $local = Join-Path $projects "mikasa\target\release\mikasa.exe"
    $Mikasa = if (Test-Path -LiteralPath $local) { $local } else { "mikasa" }
}
if (!$SignalHost) { $SignalHost = Join-Path $projects "mocida\build\desktop\Release-3d-webview\sdk\bin\mui-signal-host.exe" }
$previousHost = $env:MUI_SIGNAL_HOST_BIN
if (-not (Test-Path $SignalHost)) { throw "mui-signal-host.exe not found at $SignalHost" }

$env:MUI_SIGNAL_HOST_BIN = $SignalHost
Push-Location $root
try {
    $timeout = if ($TimeoutSeconds -gt 0) { @("--timeout-seconds", $TimeoutSeconds) }
    if ($Astra) {
        & $Astra native-services @timeout $entry
    } else {
        & $Mikasa run --backend native --services @timeout $entry
    }
    exit $LASTEXITCODE
} finally {
    Pop-Location
    $env:MUI_SIGNAL_HOST_BIN = $previousHost
}
