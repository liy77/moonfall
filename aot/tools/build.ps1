# Packages the AOT native MoonFall in dist\aot-app: the x64 executable compiled by
# mui-managed (mikasa-managed with MocidaUI linked in) and the interface files.
param([switch]$Debug, [switch]$SkipRenderer, [switch]$Console)
$ErrorActionPreference = "Stop"
$aot = Split-Path $PSScriptRoot -Parent
$root = Split-Path $aot -Parent
$out = Join-Path $root "dist\aot-app"
$profileName = if ($Debug) { "debug" } else { "release" }
$mocida = (Resolve-Path (Join-Path $root "..\mocida")).Path
$host_ = Join-Path $mocida "mocida-rs\mui-managed"
$compiler = if ($env:MUI_MANAGED) { $env:MUI_MANAGED } else { Join-Path $host_ "target\$profileName\mui-managed.exe" }

if (-not $SkipRenderer -and -not $env:MUI_MANAGED) {
    $native = Join-Path $mocida "build\desktop\Release-3d-webview"
    $lib = Join-Path $native "sdk\lib"
    # Keep the installed C archive in step with the Mocida sources.
    $built = Join-Path $native "src\native\Release\mocida_native.lib"
    if ((Test-Path -LiteralPath (Join-Path $native "CMakeCache.txt")) -and (Get-Command cmake -ErrorAction SilentlyContinue)) {
        cmake --build $native --config Release --target mocida_native
        if ($LASTEXITCODE -ne 0) { throw "mocida_native build failed" }
        $installed = Join-Path $lib "mocida_native.lib"
        if ((Test-Path -LiteralPath $built) -and (!(Test-Path -LiteralPath $installed) -or (Get-FileHash -LiteralPath $built).Hash -ne (Get-FileHash -LiteralPath $installed).Hash)) {
            Copy-Item -LiteralPath $built -Destination $installed -Force
        }
    }
    $env:MOCIDA_INCLUDE_DIR = Join-Path $mocida "mocida\src\headers"
    $env:MOCIDA_LIB_DIR = $lib
    $env:MOCIDA_NATIVE_SCENE3D_LIB_DIR = $lib
    $env:MOCIDA_NATIVE_WEBVIEW = "1"
    $env:MOCIDA_LIB_NAME = "mocida_native"
    $env:MOCIDA_STATIC = "1"
    $env:MOCIDA_WEBVIEW2_NUGET_DIR = Join-Path $HOME "Documents\mocida.webview2"
    $manifestPath = Join-Path $host_ "Cargo.toml"
    if ($Debug) { cargo build --manifest-path $manifestPath } else { cargo build --release --manifest-path $manifestPath }
    if ($LASTEXITCODE -ne 0) { throw "mui-managed build failed" }
}
if (!(Test-Path -LiteralPath $compiler -PathType Leaf)) { throw "$compiler is missing" }
# Parakeet needs IR 10. The Windows inbox runtime can be limited to IR 9.
$runtime = $env:MOONFALL_ONNX_RUNTIME
if (!$runtime) { $runtime = Join-Path $env:LOCALAPPDATA "MoonFall/models/nemotron-3.5-streaming-160ms/onnxruntime.dll" }
$pin = [regex]::Match((Get-Content -Raw -LiteralPath "$aot/src/ort.mika"), 'DIGEST: string = "([a-f0-9]{64})"').Groups[1].Value
if (!$pin -or !(Test-Path -LiteralPath $runtime -PathType Leaf) -or (Get-FileHash -LiteralPath $runtime -Algorithm SHA256).Hash -ne $pin) {
    throw "Set MOONFALL_ONNX_RUNTIME to the pinned x64 onnxruntime.dll (SHA-256 $pin)"
}
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item -LiteralPath $runtime -Destination (Join-Path $out "onnxruntime.dll") -Force
$exe = Join-Path $out "MoonFall.exe"
$mode = if ($Console) { "build" } else { "build-gui" }
& $compiler $mode (Join-Path $aot "src\main.mika") $exe
if ($LASTEXITCODE -ne 0) { throw "AOT build failed" }
foreach ($old in "mui_host.dll", "moonfall_native.dll") { Remove-Item -LiteralPath (Join-Path $out $old) -ErrorAction SilentlyContinue }
Copy-Item (Join-Path $aot "src\gecko.js") $out -Force
Copy-Item (Join-Path $root "app\moonfall.ico") $out -Force

$manifest = @'
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
</assembly>
'@
[IO.File]::WriteAllText("$exe.manifest", $manifest)

$ui = Join-Path $out "ui"
if (Test-Path $ui) { Remove-Item $ui -Recurse -Force }
Copy-Item (Join-Path $root "ui") $ui -Recurse
Get-ChildItem $ui -Filter "tmp-*.mui" | Remove-Item

Get-Item $exe | Select-Object FullName, Length
