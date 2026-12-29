# Check the integrated, packaged GUI separately from the standalone signal tests.
param([string]$Package = "$PSScriptRoot/../dist/aot-preview/direct")
$ErrorActionPreference = "Stop"
$packagePath = (Resolve-Path -LiteralPath $Package).Path
$hidden = $env:MOCIDA_WINDOW_HIDDEN
$app = $null
try {
    $env:MOCIDA_WINDOW_HIDDEN = '1'
    $app = Start-Process -FilePath "$packagePath/MoonFall.exe" -WorkingDirectory $packagePath -WindowStyle Hidden -PassThru
    $limit = [DateTime]::UtcNow.AddSeconds(60)
    do {
        Start-Sleep -Milliseconds 500
        if ($app.HasExited) { throw "MoonFall exited with code $($app.ExitCode)" }
        $children = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)"
        if ($children.Name -contains 'mikasa.exe') { throw "Application started the compiler" }
        $jobs = $children | Where-Object Name -eq 'mikasa-rt.exe'
        $pending = @('appearance') | Where-Object {
            -not ($jobs.CommandLine -match "runtime[/\\]$($_)\.mkp")
        }
        if (!$pending -and $children.Name -contains 'providers.exe' -and $children.Name -contains 'luna.exe') {
            Write-Host "Native window started all three resident AOT jobs"
            return
        }
    } while ([DateTime]::UtcNow -lt $limit)
    throw "Missing native jobs: $pending"
} finally {
    if ($app -and !$app.HasExited) { Stop-Process -Id $app.Id }
    $env:MOCIDA_WINDOW_HIDDEN = $hidden
}
