param([Parameter(Mandatory)][string]$Compiler)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot/../../..").Path
$token = [guid]::NewGuid().ToString("N")
$dir = Join-Path $root "dist/native-link/$token"
New-Item -ItemType Directory -Path $dir | Out-Null
$exe = Join-Path $dir 'button.exe'
& $Compiler build "$root/aot/tests/native-button.mika" $exe
if ($LASTEXITCODE) { throw "Button probe compilation failed" }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -ReferencedAssemblies System.Windows.Forms,System.ComponentModel.Primitives,System.Windows.Forms.Primitives,System.ComponentModel.TypeConverter -TypeDefinition @"
public class MoonFallProbeForm : System.Windows.Forms.Form {
    protected override bool ShowWithoutActivation { get { return true; } }
    public int Calls;
}
"@
$form = [MoonFallProbeForm]::new()
$form.ShowInTaskbar = $false
$form.Text = "MoonFall probe $token"
$form.Width = 460
$form.Height = 100
$button = [Windows.Forms.Button]::new()
$button.Text = "Probe $token"
$button.Dock = "Fill"
$button.Add_Click({ $form.Calls++ })
$form.Controls.Add($button)
try {
    $form.Show()
    [Windows.Forms.Application]::DoEvents()
    $info = [Diagnostics.ProcessStartInfo]::new($exe, "$($form.Handle.ToInt64()) $PID $token")
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $child = [Diagnostics.Process]::Start($info)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (!$child.HasExited -or $form.Calls -eq 0) {
        [Windows.Forms.Application]::DoEvents()
        if ($child.HasExited -and $child.ExitCode -ne 0) { break }
        if ($clock.Elapsed.TotalSeconds -gt 15) { throw "UIA probe timed out" }
        Start-Sleep -Milliseconds 10
    }
    if ($child.ExitCode -ne 0 -or $form.Calls -ne 1) { throw "Probe failed $($child.StandardError.ReadToEnd()) $($child.StandardOutput.ReadToEnd())" }
    "ok  one UIA invocation on owned form"
} finally {
    if ($child) {
        if (!$child.HasExited) { $child.Kill() }
        $child.Dispose()
    }
    $form.Dispose()
}
