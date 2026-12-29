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
