param([Parameter(Mandatory)][string]$Compiler,[switch]$Gui)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../../..").Path
$dir = Join-Path $root ("dist/native-link/" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $dir | Out-Null
$exe = Join-Path $dir "MoonFall.exe"
$mode = if ($Gui) { "build-gui" } else { "build" }
& $Compiler $mode (Join-Path $root 'aot/src/main.mika') $exe
if ($LASTEXITCODE) { throw "Failed to build MoonFall" }
Copy-Item -LiteralPath "$root/dist/rust/target/release/mui_host.dll","$root/dist/rust/target/release/moonfall_native.dll","$root/aot/src/gecko.js","$root/app/moonfall.ico" -Destination $dir
Copy-Item -LiteralPath "$root/ui" -Destination $dir -Recurse
$start = [Diagnostics.ProcessStartInfo]::new()
$start.FileName = $exe
$start.WorkingDirectory = $dir
$start.Arguments = "--hidden --ticks 5"
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$start.Environment['LOCALAPPDATA'] = Join-Path $dir 'user'
$start.Environment['APPDATA'] = Join-Path $dir 'user'
function Invoke-HiddenProbe([Diagnostics.ProcessStartInfo]$info, [string]$expected) {
    $child = [Diagnostics.Process]::Start($info)
    try {
        $stdout = $child.StandardOutput.ReadToEndAsync()
        $stderr = $child.StandardError.ReadToEndAsync()
        if (!$child.WaitForExit(90000)) {
            $child.Kill()
            throw "Timeout waiting for $expected"
        }
        if ($child.ExitCode -ne 0 -or $stdout.Result -notmatch "(?m)^$expected\s*$") {
            throw "Probe exited $($child.ExitCode) $($stdout.Result) $($stderr.Result)"
        }
    } finally {
        $child.Dispose()
    }
}
Invoke-HiddenProbe $start 'ticks 5'
"ok  $mode MoonFall, 5 UI ticks, $((Get-Item $exe).Length) bytes"

$signals = Join-Path $dir 'signals.exe'
& $Compiler build (Join-Path $root 'aot/tests/native-signals.mika') $signals
if ($LASTEXITCODE) { throw 'Failed to compile signal tests' }
$start.FileName = $signals
$document = (Resolve-Path "$dir/user/MoonFall/app/moonfall.mui").Path
$start.Arguments = '"' + $document + '"'
Invoke-HiddenProbe $start 'signals ok'
'ok  Picture fields and live window signals'

# Confirm the packaged entry point consumes argv[0] and streams multiple packets
# over redirected handles. No provider, microphone or desktop action is invoked.
$start.FileName = $exe
$start.Arguments = "--mcp --hidden --ticks 1"
$start.RedirectStandardInput = $true
$child = [Diagnostics.Process]::Start($start)
try {
    $output = $child.StandardOutput.ReadToEndAsync()
    $errors = $child.StandardError.ReadToEndAsync()
    $child.StandardInput.WriteLine('{"jsonrpc":"2.0","id":1,"method":"initialize"}')
    $child.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
    $child.StandardInput.WriteLine('{"jsonrpc":"2.0","id":2,"method":"tools/list"}')
    $child.StandardInput.Close()
    if (!$child.WaitForExit(30000)) { $child.Kill(); throw "MCP timeout" }
    if ($child.ExitCode -ne 0) { throw "MCP exit $($child.ExitCode) $($errors.Result)" }
    $lines = @($output.Result -split "`n" | Where-Object { $_.Trim() })
    if ($lines.Count -ne 2) { throw "Expected two MCP packets, got $($lines.Count) $($errors.Result)" }
    $first = $lines[0] | ConvertFrom-Json
    $last = $lines[1] | ConvertFrom-Json
    if ($first.id -ne 1 -or !$first.result.protocolVersion -or $last.id -ne 2 -or $last.result.tools.Count -ne 7) { throw "Unexpected MCP results" }
    "ok  MCP initialization, notification and tool list"
} finally {
    $child.Dispose()
}
