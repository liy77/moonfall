param(
    [Parameter(Mandatory)][string]$Compiler
)
$ErrorActionPreference = 'Stop'
$Compiler = (Resolve-Path -LiteralPath $Compiler).Path
$root = (Resolve-Path "$PSScriptRoot/../../..").Path
& "$PSScriptRoot/../test-managed.ps1" -Compiler $Compiler

# The linked executable must still work with no module file beside it.
$dir = Join-Path $root ("dist/native-link/" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $dir | Out-Null
$src = Join-Path $dir 'probe.mika'
$exe = Join-Path $dir 'probe.exe'
[IO.File]::WriteAllText($src, "func int main() { return 43 }")
& $Compiler build $src $exe
if ($LASTEXITCODE) { throw 'Native linking failed' }
Remove-Item -LiteralPath $src
& $exe
if ($LASTEXITCODE -ne 43) { throw "Unexpected native status $LASTEXITCODE" }

$bytes = [IO.File]::ReadAllBytes($exe)
$pe = [BitConverter]::ToInt32($bytes, 60)
if ([BitConverter]::ToUInt32($bytes, $pe) -ne 17744 -or
    [BitConverter]::ToUInt16($bytes, $pe + 4) -ne 34404) { throw 'Expected a PE x64 executable' }
if ([Text.Encoding]::ASCII.GetString($bytes, $bytes.Length - 8, 8) -eq 'MKMNGD01') {
    throw 'Found the legacy appended compiler image'
}
$first = $pe + 24 + [BitConverter]::ToUInt16($bytes, $pe + 20)
$sections = [BitConverter]::ToUInt16($bytes, $pe + 6)
$foundCode = $false
$foundMetadata = $false
for ($i = 0; $i -lt $sections; $i++) {
    $s = $first + 40 * $i
    $flags = [BitConverter]::ToUInt32($bytes, $s + 36)
    $executable = ($flags -band 0x20000000) -ne 0
    $writable = ($flags -band 2147483648) -ne 0
    if ($writable -and $executable) { throw 'Writable executable section' }
    $start = [BitConverter]::ToInt32($bytes, $s + 20)
    $size = [BitConverter]::ToInt32($bytes, $s + 16)
    $data = [Text.Encoding]::Latin1.GetString($bytes, $start, $size)
    # Tagged integer 43 = 87. Check the immediate load in the generated x64 code.
    if ($executable -and $data.Contains([Text.Encoding]::Latin1.GetString([byte[]](184,87,0,0,0)))) {
        $foundCode = $true
    }
    if (!$writable -and !$executable -and $data.Contains('"funcs":[[') -and $data.Contains('"main"')) {
        $foundMetadata = $true
    }
}
if (!$foundCode -or !$foundMetadata) { throw "Missing code or metadata in linked sections" }
"ok  standalone x64 image ($($bytes.Length) bytes)"
