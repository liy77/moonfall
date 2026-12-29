$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
$Voice = Join-Path $Root '.local\voice'
New-Item -ItemType Directory -Force -Path $Voice | Out-Null
if (-not (Get-Command ffmpeg.exe -ErrorAction SilentlyContinue)) { throw 'Instale FFmpeg e adicione ffmpeg.exe ao PATH.' }
$Zip = Join-Path $Voice 'whisper-bin-x64.zip'
$Exe = Join-Path $Voice 'bin\Release\whisper-server.exe'
$Model = Join-Path $Voice 'ggml-base.bin'
if (-not (Test-Path -LiteralPath $Exe)) {
    & curl.exe -L --fail --retry 2 -o $Zip 'https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip'
    if ($LASTEXITCODE -ne 0) { throw 'Falha ao baixar whisper.cpp.' }
    Expand-Archive -LiteralPath $Zip -DestinationPath (Join-Path $Voice 'bin') -Force
    Remove-Item -LiteralPath $Zip
}
if (-not (Test-Path -LiteralPath $Model)) {
    $Partial = "$Model.download"
    & curl.exe -L --fail --retry 2 -o $Partial 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin'
    if ($LASTEXITCODE -ne 0) { throw 'Falha ao baixar modelo de fala.' }
    Move-Item -LiteralPath $Partial -Destination $Model
}
$Piper = Join-Path $Voice 'piper'
$PiperPython = Join-Path $Voice 'piper-env\Scripts\python.exe'
$PiperModel = Join-Path $Piper 'pt_BR-faber-medium.onnx'
New-Item -ItemType Directory -Force -Path $Piper | Out-Null
if (-not (Test-Path -LiteralPath $PiperPython)) {
    & py -3 -m venv (Join-Path $Voice 'piper-env')
    if ($LASTEXITCODE -ne 0) { throw 'Instale Python 3 para usar a voz neural Piper.' }
}
& $PiperPython -m pip install --disable-pip-version-check 'piper-tts==1.9.2'
if ($LASTEXITCODE -ne 0) { throw 'Falha ao instalar Piper.' }
if (-not (Test-Path -LiteralPath $PiperModel)) {
    & curl.exe -L --fail --retry 2 -o "$PiperModel.download" 'https://huggingface.co/rhasspy/piper-voices/resolve/main/pt/pt_BR/faber/medium/pt_BR-faber-medium.onnx'
    if ($LASTEXITCODE -ne 0) { throw 'Falha ao baixar voz Piper.' }
    Move-Item -LiteralPath "$PiperModel.download" -Destination $PiperModel -Force
}
$PiperConfig = "$PiperModel.json"
if (-not (Test-Path -LiteralPath $PiperConfig)) {
    & curl.exe -L --fail --retry 2 -o $PiperConfig 'https://huggingface.co/rhasspy/piper-voices/resolve/main/pt/pt_BR/faber/medium/pt_BR-faber-medium.onnx.json'
    if ($LASTEXITCODE -ne 0) { throw 'Falha ao baixar configuração da voz Piper.' }
}
Write-Host 'Voz local em portugues preparada. Escolha o microfone em Configurações.'
