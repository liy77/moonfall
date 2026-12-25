param(
    [string]$Astra = $(if ($env:ASTRA_BIN) { $env:ASTRA_BIN } else { "C:\Users\hcsbr\Projects\mikasa-moonfall\target\debug\astra.exe" }),
    [string]$SignalHost = $(if ($env:MUI_SIGNAL_HOST_BIN) { $env:MUI_SIGNAL_HOST_BIN } else { "C:\Users\hcsbr\Documents\mocida\mocida-rs\target\native\mui-signal-host.exe" }),
    [int]$TimeoutSeconds = 0
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$entry = Join-Path $root "native\moonfall_host.mika"

if (-not (Test-Path $Astra)) { throw "astra.exe not found at $Astra" }
if (-not (Test-Path $SignalHost)) { throw "mui-signal-host.exe not found at $SignalHost" }

$env:MUI_SIGNAL_HOST_BIN = $SignalHost
Push-Location $root
try {
    if ($TimeoutSeconds -gt 0) {
        & $Astra native-services --timeout-seconds $TimeoutSeconds $entry
    } else {
        & $Astra native-services $entry
    }
    exit $LASTEXITCODE
} finally {
    Pop-Location
    Remove-Item Env:MUI_SIGNAL_HOST_BIN -ErrorAction SilentlyContinue
}
