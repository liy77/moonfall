# Packages the AOT native MoonFall in dist\aot-app: the x64 executable compiled by
# mikasa-managed, the in-process MocidaUI renderer and the interface files.
param([switch]$Debug, [switch]$SkipRenderer, [switch]$Console, [switch]$NativeLink)
$ErrorActionPreference = "Stop"
$aot = Split-Path $PSScriptRoot -Parent
$root = Split-Path $aot -Parent
$out = Join-Path $root "dist\aot-app"
$mikasa = if ($env:MIKASA_MANAGED_ROOT) { $env:MIKASA_MANAGED_ROOT } else { Join-Path $root "..\mikasa" }
$profileName = if ($Debug) { "debug" } else { "release" }
$compiler = if ($env:MIKASA_MANAGED) { $env:MIKASA_MANAGED } else { Join-Path $mikasa "target\$profileName\mikasa-managed.exe" }

if ($NativeLink) {
    $out = Join-Path $root ("dist/aot-native/" + [guid]::NewGuid().ToString("N"))
    $compiler = Join-Path $root "dist/managed-check/target/$profileName/moonfall-link.exe"
    & "$PSScriptRoot/native-link/build.ps1" -Debug:$Debug
    if (!(Test-Path -LiteralPath $compiler -PathType Leaf)) { throw "Native linker is missing" }
} elseif (-not $env:MIKASA_MANAGED) {
    Push-Location $mikasa
    try {
        if ($Debug) { cargo build -p mikasa-managed } else { cargo build --release -p mikasa-managed }
        if ($LASTEXITCODE -ne 0) { throw "mikasa-managed build failed" }
    } finally { Pop-Location }
}

$target = Join-Path $root "dist\rust\target"
if (-not $SkipRenderer) {
    $mocida = (Resolve-Path (Join-Path $root "..\mocida")).Path
    $lib = Join-Path $mocida "build\desktop\Release-3d-webview\sdk\lib"
    $env:MOCIDA_INCLUDE_DIR = Join-Path $mocida "mocida\src\headers"
    $env:MOCIDA_LIB_DIR = $lib
    $env:MOCIDA_NATIVE_SCENE3D_LIB_DIR = $lib
    $env:MOCIDA_NATIVE_WEBVIEW = "1"
    $env:MOCIDA_LIB_NAME = "mocida_native"
    $env:MOCIDA_STATIC = "1"
    $env:MOCIDA_WEBVIEW2_NUGET_DIR = Join-Path $HOME "Documents\mocida.webview2"
    $env:CARGO_TARGET_DIR = $target
    Push-Location (Join-Path $aot "renderer")
    try {
        cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "renderer build failed" }
        cargo build --release --manifest-path (Join-Path $aot "native\Cargo.toml")
        if ($LASTEXITCODE -ne 0) { throw "native build failed" }
    } finally {
        Pop-Location
        Remove-Item Env:CARGO_TARGET_DIR
    }
}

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
Copy-Item (Join-Path $target "release\mui_host.dll") $out -Force
Copy-Item (Join-Path $target "release\moonfall_native.dll") $out -Force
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
