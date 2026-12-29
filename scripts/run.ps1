# Start MoonFall on Windows with matching Mocida headers and library.
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$MocidaRoot = Join-Path (Split-Path -Parent $Root) "mocida\mocida"
$MocidaInclude = Join-Path $MocidaRoot "src\headers"
$MocidaLib = Join-Path $MocidaRoot "build\win32\release-shared"
if (!(Test-Path (Join-Path $MocidaLib "mocida.lib")) -or !(Test-Path $MocidaInclude)) {
    throw "Mocida compativel nao encontrado em $MocidaLib. Compile a biblioteca compartilhada do repositorio Mocida adjacente."
}
$env:MOCIDA_INCLUDE_DIR = $MocidaInclude
$env:MOCIDA_LIB_DIR = $MocidaLib
$env:MOCIDA_STATIC = "0"
Set-Location $Root
Write-Host "-> vendor deps (Cursor SDK)"
Push-Location vendor
try { npm install --silent; if ($LASTEXITCODE -ne 0) { throw "npm install falhou" } } finally { Pop-Location }
Write-Host "-> brain binary"
Push-Location brain
try { $env:CARGO_TARGET_DIR = Join-Path (Get-Location) "target"; cargo build --release; if ($LASTEXITCODE -ne 0) { throw "build do brain falhou" } } finally { Pop-Location }
Write-Host "-> MoonFall"
$env:CARGO_TARGET_DIR = Join-Path $Root "app\target"
$ReleaseDir = Join-Path $env:CARGO_TARGET_DIR "release"
New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null
Copy-Item -LiteralPath (Join-Path $MocidaLib "mocida.dll") -Destination $ReleaseDir -Force
cargo run --release --manifest-path (Join-Path $Root "app\Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "build ou execucao do MoonFall falhou" }
