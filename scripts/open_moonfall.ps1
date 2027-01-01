# Builds the AOT MoonFall when its sources changed and opens it: pwsh scripts\open_moonfall.ps1
param([switch]$Rebuild)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
# The Mikasa compiler with MocidaUI linked in (cargo build --release --target-dir target/llvm in mui-managed).
$compiler = Join-Path $root "..\mocida\mocida-rs\mui-managed\target\llvm\release\mui-managed.exe"
# Not dist\aot-app: its own copy of ui\ would win over the sources.
$out = Join-Path $root "dist\dev"
$exe = Join-Path $out "MoonFall.exe"
New-Item -ItemType Directory -Force $out | Out-Null
$newest = (Get-ChildItem (Join-Path $root "aot\src") -File | Sort-Object LastWriteTime | Select-Object -Last 1).LastWriteTime
if ($Rebuild -or -not (Test-Path $exe) -or (Get-Item $exe).LastWriteTime -lt $newest) {
    if (-not (Test-Path $compiler)) { throw "Compiler not found: $compiler" }
    Push-Location $root
    try {
        & $compiler build-gui aot\src\main.mika $exe
        if ($LASTEXITCODE -ne 0) { throw "MoonFall did not compile." }
    } finally { Pop-Location }
}
foreach ($file in "onnxruntime.dll", "gecko.js", "moonfall.ico", "MoonFall.exe.manifest") {
    $from = Join-Path $root "dist\aot-app\$file"
    if (Test-Path $from) { Copy-Item -Force $from $out }
}
Start-Process $exe -WorkingDirectory $root
