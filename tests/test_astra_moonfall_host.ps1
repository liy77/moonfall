param(
    [string]$Astra = $env:ASTRA,
    [string]$SignalHost = $env:MUI_SIGNAL_HOST_BIN,
    [string]$Mikasa
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
# Prefer the matching project toolchain. An older PATH installation may
# predate SignalText in the native UI kit.
if (!$Astra -and !$Mikasa) {
    $local = Join-Path $root "..\Projects\mikasa\target\release\mikasa.exe"
    $Mikasa = if (Test-Path -LiteralPath $local) { $local } else { "mikasa" }
}
if (!$SignalHost) {
    $local = Join-Path $root "..\Projects\mocida\build\desktop\Release-3d-webview\sdk\bin\mui-signal-host.exe"
    if (Test-Path -LiteralPath $local) { $SignalHost = $local }
}
$oldSignalHost = $env:MUI_SIGNAL_HOST_BIN
$hostMika = Join-Path $root "native\moonfall_host.mika"
$tmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("moonfall-aot-host-" + [guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $tmpDir | Out-Null

$fixtureRs = Join-Path $tmpDir "signal_host.rs"
$fixtureExe = Join-Path $tmpDir "signal_host.exe"

@'
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

fn main() {
    let mut args = std::env::args_os().skip(1);
    assert_eq!(args.next().unwrap(), "--signal-bridge-v1");
    let _source = std::fs::read_to_string(args.next().unwrap()).unwrap();
    let mut out = io::stdout().lock();
    writeln!(out, "__MIKASA_SIGNAL_READY__:1:win32").unwrap();
    out.flush().unwrap();
    let mut state = BTreeMap::from([(1, 0), (2, 0), (3, 0), (4, 0)]);
    let mut sstate = BTreeMap::from([(5, "50726f6e7461".to_string())]);
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let parts: Vec<_> = line.split_ascii_whitespace().collect();
        if parts.len() < 3 { continue; }
        let seq: i64 = parts[1].parse().unwrap();
        let id: i32 = parts[2].parse().unwrap();
        if parts[0] == "GETS" || parts[0] == "SETS" {
            let (status, hex) = match (parts[0], sstate.get_mut(&id)) {
                ("GETS", Some(v)) => (0, v.clone()),
                ("SETS", Some(v)) => {
                    let new = parts.get(3).copied().unwrap_or("").to_string();
                    *v = new.clone();
                    (0, new)
                }
                _ => (-2, String::new()),
            };
            writeln!(out, "__MIKASA_SIGNAL_SREPLY__:1:{seq}:{status}:{hex}").unwrap();
            out.flush().unwrap();
            continue;
        }
        let (status, value) = match (parts[0], state.get_mut(&id)) {
            ("GET", Some(v)) => (0, *v),
            ("SET", Some(v)) => {
                let new: i32 = parts[3].parse().unwrap();
                *v = new;
                (0, *v)
            }
            _ => (-2, 0),
        };
        writeln!(out, "__MIKASA_SIGNAL_REPLY__:1:{seq}:{status}:{value}").unwrap();
        out.flush().unwrap();
    }
}
'@ | Set-Content -Path $fixtureRs -Encoding UTF8

try {
    if ($SignalHost) {
        if (!(Test-Path -LiteralPath $SignalHost -PathType Leaf)) { throw "Missing native signal host: $SignalHost" }
        $env:MUI_SIGNAL_HOST_BIN = $SignalHost
        $hostKind = "mocida-native"
    } else {
        & rustc --edition=2021 $fixtureRs -o $fixtureExe
        if ($LASTEXITCODE -ne 0) { throw "rustc failed ($LASTEXITCODE)" }
        $env:MUI_SIGNAL_HOST_BIN = $fixtureExe
        $hostKind = "fixture"
    }

    Push-Location $root
    try {
        $output = if ($Mikasa) {
            & $Mikasa run --backend native --services --timeout-seconds 20 $hostMika
        } else {
            & $Astra native-services --timeout-seconds 20 $hostMika
        }
        $code = $LASTEXITCODE
    } finally {
        Pop-Location
    }

    if ($code -ne 0) { throw "native signal test failed ($code): $output" }
    $lines = @($output)
    $expected = @("local\MoonFall\app", "true", "true", "true", "true", "true", "true", "219", "Ouvindo...")
    if (($lines -join "`n") -ne ($expected -join "`n")) {
        throw "Unexpected output:`nGot: $($lines -join ' | ')`nExpected: $($expected -join ' | ')"
    }
    Write-Output "astra-moonfall-host: ok (frame=219, host=$hostKind)"
} finally {
    $env:MUI_SIGNAL_HOST_BIN = $oldSignalHost
    if (Test-Path $tmpDir) { Remove-Item -Recurse -Force $tmpDir }
}
