param([string]$Astra = "astra")

$ErrorActionPreference = "Stop"
$source = Join-Path $PSScriptRoot "astra_mascot_frame.mika"
$exe = Join-Path ([System.IO.Path]::GetTempPath()) ("moonfall-mascot-" + [guid]::NewGuid().ToString() + ".exe")
try {
    & $Astra native $source -o $exe
    if ($LASTEXITCODE -ne 0) { throw "Astra native compilation failed ($LASTEXITCODE)" }
    $result = & $exe
    if ($LASTEXITCODE -ne 0 -or $result -ne "astra-mascot-frame: ok") {
        throw "Mascot frame test failed: $result (exit $LASTEXITCODE)"
    }
    Write-Output $result
} finally {
    if (Test-Path $exe) { Remove-Item $exe }
}
