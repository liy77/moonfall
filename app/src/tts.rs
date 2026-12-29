//! Local Portuguese neural synthesis, with a Windows SAPI fallback.
#[cfg(windows)]
static QUEUE: std::sync::OnceLock<std::sync::mpsc::Sender<String>> = std::sync::OnceLock::new();
#[cfg(windows)]
fn sender() -> &'static std::sync::mpsc::Sender<String> {
    use std::sync::mpsc;
    QUEUE.get_or_init(|| {
        let (tx,rx)=mpsc::channel::<String>();
        let root=crate::repo_root();
        std::thread::spawn(move || {
            use std::io::{BufRead,BufReader,Write};
            use std::os::windows::process::CommandExt;
            use std::process::{Command,Stdio};
            use std::sync::atomic::Ordering;
            const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [System.Text.UTF8Encoding]::new()
$text = [Console]::In.ReadToEnd()
Add-Type -AssemblyName System.Speech
$s = [System.Speech.Synthesis.SpeechSynthesizer]::new()
try {
  if ($env:MOONFALL_TTS_VOICE) { $s.SelectVoice($env:MOONFALL_TTS_VOICE) }
  else { $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::NotSet, [System.Speech.Synthesis.VoiceAge]::NotSet, 0, [System.Globalization.CultureInfo]::GetCultureInfo('pt-BR')) }
  $s.Speak($text)
} finally { $s.Dispose() }
"#;
            let piper=root.join(".local/voice/piper-env/Scripts/python.exe");
            let model=root.join(".local/voice/piper/pt_BR-faber-medium.onnx");
            let script=root.join("vendor/piper_worker.py");
            let mut worker = if piper.is_file() && model.is_file() && script.is_file() && std::env::var_os("MOONFALL_TTS_VOICE").is_none() {
                Command::new(&piper).creation_flags(0x08000000).arg("-u").arg(script).arg(&model)
                    .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()
                    .and_then(|mut child| {
                        let mut output=BufReader::new(child.stdout.take()?);
                        let mut line=String::new();
                        if output.read_line(&mut line).ok()? == 0 || !line.contains("\"ready\"") { let _=child.kill(); let _=child.wait(); return None; }
                        Some((child,output))
                    })
            } else { None };
            let begin_playback = || {
                while crate::voice::USER_SPEAKING.load(Ordering::Acquire) {
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
                crate::voice::SPEAKING.store(true, Ordering::Release);
            };
            for text in rx {
                let result=(|| -> std::io::Result<()> {
                    if let Some((child,output))=worker.as_mut() {
                        let path=std::env::temp_dir().join(format!("moonfall-tts-{}-{}.wav",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
                        let generated=(|| -> std::io::Result<()> {
                            let input=child.stdin.as_mut().ok_or_else(||std::io::Error::other("Piper indisponível"))?;
                            let request=serde_json::json!({"text":text,"path":path}).to_string();
                            writeln!(input,"{request}")?; input.flush()?;
                            let mut line=String::new();
                            if output.read_line(&mut line)? == 0 || !line.contains("\"ok\"") { return Err(std::io::Error::other("Piper não gerou áudio")); }
                            begin_playback();
                            let status=Command::new("powershell.exe").creation_flags(0x08000000)
                                .args(["-NoProfile","-NonInteractive","-Command","$p = [System.Media.SoundPlayer]::new($env:MOONFALL_PIPER_WAV); $p.PlaySync(); $p.Dispose()"])
                                .env("MOONFALL_PIPER_WAV",&path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
                            if !status.success() { return Err(std::io::Error::other("Falha ao reproduzir voz")); }
                            Ok(())
                        })();
                        let _=std::fs::remove_file(&path);
                        if generated.is_ok() { return Ok(()); }
                    }
                    begin_playback();
                    let mut child=Command::new("powershell.exe").creation_flags(0x08000000)
                        .args(["-NoProfile","-NonInteractive","-Command",SCRIPT])
                        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
                    if let Some(mut input)=child.stdin.take() { input.write_all(text.as_bytes())?; }
                    let status=child.wait()?;
                    if !status.success() { return Err(std::io::Error::other("síntese de voz falhou")); }
                    Ok(())
                })();
                if let Err(e)=result { eprintln!("MoonFall: voz de resposta indisponível: {e}"); }
                crate::voice::SPEAKING.store(false,Ordering::SeqCst);
            }
        });
        tx
    })
}
#[cfg(windows)]
pub fn prepare() { let _=sender(); }
#[cfg(not(windows))]
pub fn prepare() {}
#[cfg(windows)]
pub fn speak(text: &str) {
    let tx=sender();
    if !text.trim().is_empty() { let _=tx.send(text.to_string()); }
}
#[cfg(not(windows))]
pub fn speak(_text: &str) {}
