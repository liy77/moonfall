# Uses a generated Windows speech sample only. Does not open the microphone.
param(
    [string]$Compiler = $env:MIKASA_MANAGED,
    [string]$Native = $env:MOONFALL_NATIVE_LIB
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../..").Path
if (!$Compiler) { $Compiler = "$root/../Projects/mikasa-aot/target/release/mikasa-managed.exe" }
if (!$Native) { $Native = "$root/dist/rust/target/release/moonfall_native.dll" }
$oldNative = $env:MOONFALL_NATIVE_LIB
$oldSample = $env:MOONFALL_TEST_SPEECH
$folder = Join-Path $root 'dist/managed-check'
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$wav = Join-Path $folder ("speech-" + [guid]::NewGuid().ToString('N') + ".wav")
try {
    $env:MOONFALL_NATIVE_LIB = (Resolve-Path -LiteralPath $Native).Path
    $env:MOONFALL_TEST_SPEECH = $wav
    $speaker = New-Object -ComObject SAPI.SpVoice
    $voices = $speaker.GetVoices("Language=409")
    if (!$voices.Count) { throw "English (US) SAPI voice required" }
    $speaker.Voice = $voices.Item(0)
    $stream = New-Object -ComObject SAPI.SpFileStream
    $stream.Format.Type = 18 # 16 kHz, mono, signed 16-bit
    $stream.Open($wav, 3, $false)
    try {
        $speaker.AudioOutputStream = $stream
        [void]$speaker.Speak('Please open the window and look at the beautiful garden outside. Please open the window.')
    } finally { $stream.Close() }
    foreach ($suite in 'nemotron-stream', 'nemotron-voice') {
        & $Compiler test "$root/aot/tests/$suite.mika"
        if ($LASTEXITCODE) { throw "$suite failed" }
    }
} finally {
    $env:MOONFALL_NATIVE_LIB = $oldNative
    $env:MOONFALL_TEST_SPEECH = $oldSample
    if (Test-Path -LiteralPath $wav) { Remove-Item -LiteralPath $wav }
}
