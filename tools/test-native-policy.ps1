param([string]$Mikasa = $env:MIKASA)
$ErrorActionPreference = 'Stop'
if (!$Mikasa) { $Mikasa = 'mikasa' }
$exe = Join-Path ([IO.Path]::GetTempPath()) ("moonfall-policy-" + [guid]::NewGuid() + ".exe")
try {
    & $Mikasa build --backend native "$PSScriptRoot/../native/harness_check.mika" -o $exe
    if ($LASTEXITCODE) { throw 'Native policy build failed' }
    $actual = & $exe
    $expected = '20000 36000 4000 100 0 4000 4 14 8000 20000 3 0 0 2 3 16'
    if ($LASTEXITCODE -or ($actual -join ' ') -ne $expected) { throw "Unexpected native policy results $actual" }
    "Native policy passed ($($actual.Count) decisions)"
} finally {
    if (Test-Path -LiteralPath $exe) { Remove-Item -LiteralPath $exe }
}
