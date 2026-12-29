# Build the runtime archive first. rustc reports the exact import libraries for this toolchain.
param([switch]$Debug, [switch]$Probe)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../../..").Path
$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
$target = Join-Path $root 'dist/managed-check/target'
$profile = if ($Debug) { 'debug' } else { 'release' }
$bin = Join-Path $target $profile
$options = @('--manifest-path', $manifest, '--target-dir', $target, '--locked', '-j', '2')
if (!$Debug) { $options += '--release' }
$old = $env:MIKASA_NATIVE_LIBS
try {
    $output = & cargo rustc @options --lib -- --print=native-static-libs 2>&1
    if ($LASTEXITCODE) { throw ($output -join [Environment]::NewLine) }
    $line = $output | ForEach-Object { "$_" } | Where-Object { $_ -match '^note: native-static-libs:' } | Select-Object -Last 1
    if (!$line) { throw 'rustc did not report native runtime libraries' }
    $env:MIKASA_NATIVE_LIBS = ($line -replace '^note: native-static-libs:\s*', '').Trim()
    if ($env:MIKASA_NATIVE_LIBS -match 'windows\.0\.52\.0\.lib') {
        $metadata = cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --locked --manifest-path $manifest | ConvertFrom-Json -AsHashtable
        if ($LASTEXITCODE) { throw 'Failed to locate Windows SDK bindings' }
        $windows = $metadata.packages | Where-Object { $_.name -eq 'windows_x86_64_msvc' -and $_.version -like '0.52.*' } | Select-Object -First 1
        $lib = Join-Path (Split-Path $windows.manifest_path) 'lib/windows.0.52.0.lib'
        Copy-Item -LiteralPath $lib -Destination $bin
    }
    & cargo build @options --bin moonfall-link
    if ($LASTEXITCODE) { throw 'Native linker build failed' }
    $compiler = Join-Path $bin 'moonfall-link.exe'
    if ($Probe) {
        & "$PSScriptRoot/test.ps1" -Compiler $compiler
        & "$PSScriptRoot/probe.ps1" -Compiler $compiler -Gui
    }
    $compiler
} finally {
    $env:MIKASA_NATIVE_LIBS = $old
}
