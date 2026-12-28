# Optional Windows x64 runtime. No Python installation or change to PATH.
$ErrorActionPreference = 'Stop'
if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw 'Windows x64 required' }
$dir = Join-Path $env:LOCALAPPDATA 'MoonFall\models\nemotron-3.5-streaming-160ms'
$source = 'https://huggingface.co/csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-160ms-int8-2026-06-11/resolve/b3a4dbde84fba1a13cb4270e6730b525ac6a2db6'
$wheel = 'https://files.pythonhosted.org/packages/17/1c/c257f40d17c228c627961f7d65fbb2aa4397c7393cb6779b99eeb32f9947/sherpa_onnx_core-2.0.4-py3-none-win_amd64.whl'
$hashes = @{
    'tokens.txt' = '729cc103155bafa785f9cd45746cd41cabe97eab7182fc04d594129587958f8a'
    'decoder.int8.onnx' = '19f9c98fc6d0a2c33a65a43b36fdb2e914c26c0aa9764be3aebc502a1e982fb0'
    'joiner.int8.onnx' = '4101c7c679a0bc30483794b27a059e34e79232aa2068d78d51231a22c8b0d7ce'
    'encoder.int8.onnx' = 'e1b39e5e16bef578a54ed2fba5f031438e000cc36c3ea2ca49d55699d5baebd4'
}
New-Item -ItemType Directory -Force -Path $dir | Out-Null
function Get-MoonFallComponent($url, $path, $digest) {
    if ((Test-Path -LiteralPath $path) -and (Get-FileHash -LiteralPath $path).Hash -eq $digest) { return }
    $part = "$path.part"
    curl.exe --retry 3 --fail --location --proto '=https' --proto-redir '=https' $url -o $part
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $part).Hash -ne $digest) { throw "Download or hash failure for $path" }
    Move-Item -LiteralPath $part -Destination $path -Force
}
foreach ($file in $hashes.Keys) {
    Get-MoonFallComponent "$source/$file" "$dir\$file" $hashes[$file]
}
$archive = Join-Path $dir 'sherpa-2.0.4.zip'
Get-MoonFallComponent $wheel $archive 'c4ae7a06bedc35b52f1278c2dbddd5d33758ae0573a11357bcf87577c8502574'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($archive)
try {
    foreach ($name in 'sherpa-onnx-c-api.dll','onnxruntime.dll') {
        $entry = $zip.Entries | Where-Object Name -eq $name | Select-Object -First 1
        if (!$entry) { throw "Missing $name" }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, "$dir\$name.part", $true)
        Move-Item -LiteralPath "$dir\$name.part" -Destination "$dir\$name" -Force
    }
} finally { $zip.Dispose() }
Remove-Item -LiteralPath $archive
Write-Output 'Restart MoonFall and select Nemotron 3.5 in Voice settings. Keep Parakeet installed for stop commands.'
