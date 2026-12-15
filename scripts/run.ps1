# Start MoonFall UI (owns brain as a separate process + tray) — Windows
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Write-Host "-> vendor deps (Cursor SDK)"
Push-Location vendor
npm install --silent
Pop-Location

Write-Host "-> brain binary"
Push-Location brain
$env:CARGO_TARGET_DIR = Join-Path (Get-Location) "target"
cargo build --release -q
Pop-Location

Write-Host "-> UI (tray + brain supervisor on :8766)"
$env:CARGO_TARGET_DIR = Join-Path $Root "app\target"
cargo run --release --manifest-path (Join-Path $Root "app\Cargo.toml")
