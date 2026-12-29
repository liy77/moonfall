param(
    [string]$Compiler = $env:MIKASA_MANAGED_EXE,
    [string[]]$Modules = @("mascot_frame", "policy", "storage")
)
$ErrorActionPreference = "Stop"
if (!$Compiler) { throw "Supply -Compiler with a Windows x64 mikasa-managed executable" }
$Compiler = (Resolve-Path -LiteralPath $Compiler).Path
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$out = Join-Path $root ("dist/managed-tests/" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $out -Force | Out-Null
foreach ($name in $Modules) {
    if ($name -notmatch '^[a-zA-Z_][a-zA-Z0-9_]*$') { throw "Invalid module $name" }
    $source = Join-Path $root "aot/src/$name.mika"
    $count = @(Select-String -LiteralPath $source -Pattern '^\s*test\s+"').Count
    if (!$count) { throw "Expected tests in $source" }
    $exe = Join-Path $out "$name.exe"
    & $Compiler build-tests $source $exe
    if ($LASTEXITCODE) { throw "Failed to compile $name" }
    $lines = & $exe
    if ($LASTEXITCODE -or $lines -notcontains "$count tests passed") {
        throw "$name failed or skipped tests. $lines"
    }
    $lines
}

# These programs run in separate processes because a contract violation terminates the runtime.
$cases = @(
    @{ Name = "exit_code"; Source = 'func int main() { return 37 }'; Status = 37 },
    @{ Name = "requires"; Source = "func int f(x: int) requires { x > 0 } { return x }`nfunc int main() { return f(0) }"; Status = 101 },
    @{ Name = "ensures"; Source = "func int main() ensures { result > 0 } { return 0 }"; Status = 101 }
)
foreach ($case in $cases) {
    $src = Join-Path $out ($case.Name + ".mika")
    $exe = Join-Path $out ($case.Name + ".exe")
    [IO.File]::WriteAllText($src, $case.Source)
    & $Compiler build $src $exe
    if ($LASTEXITCODE) { throw "Failed to compile $src" }
    $log = & $exe 2>&1
    if ($LASTEXITCODE -ne $case.Status -or ($case.Status -eq 101 -and "$log" -notmatch "contract failed")) {
        throw "Unexpected result for $src ($LASTEXITCODE) $log"
    }
    "ok  " + $case.Name
}
