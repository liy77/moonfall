//! Continuous microphone capture with pause-based Portuguese transcription.
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc};
pub static SPEAKING: AtomicBool = AtomicBool::new(false);
pub static USER_SPEAKING: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
pub fn microphones() -> Result<Vec<String>,String> {
    use std::os::windows::process::CommandExt;
    let output=std::process::Command::new("ffmpeg.exe").creation_flags(0x08000000)
        .args(["-hide_banner","-list_devices","true","-f","dshow","-i","dummy"])
        .output().map_err(|e|format!("FFmpeg indisponível: {e}"))?;
    let listing=String::from_utf8_lossy(&output.stderr);
    let devices:Vec<String>=listing.lines().filter(|l|l.contains("(audio)")).filter_map(|l| {
        let a=l.find('"')?+1; let b=l[a..].find('"')?+a; Some(l[a..b].to_string())
    }).collect();
    if devices.is_empty() { Err("Nenhum microfone encontrado".into()) } else { Ok(devices) }
}
#[cfg(not(windows))]
pub fn microphones() -> Result<Vec<String>,String> { Err("Microfone indisponível".into()) }
pub enum Text { Partial(String), Final(String), Interrupted, Listening }
pub struct Session {
    pub events: mpsc::Receiver<Result<Text, String>>,
    stop: Arc<AtomicBool>,
}
impl Session {
    pub fn stop(&self) { self.stop.store(true, Ordering::SeqCst); }
}
impl Drop for Session { fn drop(&mut self) { self.stop(); } }

#[cfg(windows)]
struct LocalWhisper { child: std::process::Child, port: u16 }
#[cfg(windows)]
impl LocalWhisper {
    fn start(exe: &std::path::Path, model: &std::path::Path) -> Result<Self,String> {
        use std::os::windows::process::CommandExt;
        use std::process::{Command,Stdio};
        let listener=std::net::TcpListener::bind(("127.0.0.1",0)).map_err(|e| e.to_string())?;
        let port=listener.local_addr().map_err(|e| e.to_string())?.port();
        drop(listener);
        let child=Command::new(exe).creation_flags(0x08000000).arg("-m").arg(model)
            .args(["--host","127.0.0.1","--port",&port.to_string(),"-l","pt","-t","4","-bs","1","-nf"])
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("Falha ao iniciar voz: {e}"))?;
        let mut server=Self { child,port };
        for _ in 0..300 {
            if std::net::TcpStream::connect(("127.0.0.1",port)).is_ok() { return Ok(server); }
            if server.child.try_wait().map_err(|e| e.to_string())?.is_some() { return Err("O modelo de voz não iniciou".into()); }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        Err("O modelo de voz demorou para iniciar".into())
    }
    fn transcribe(&self, wav: &[u8], partial: bool) -> Result<String,String> {
        use std::io::{Read,Write};
        let boundary="moonfall-audio-boundary";
        let prefix=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"voice.wav\"\r\nContent-Type: audio/wav\r\n\r\n");
        // Whisper uses one encoder position per 20 ms. A short audio context
        // avoids computing 30 seconds of padding for a live preview.
        let audio_ctx = if partial { ((wav.len().saturating_sub(44) / 640) + 80).clamp(192, 1500) } else { 0 };
        let suffix=format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\njson\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"audio_ctx\"\r\n\r\n{audio_ctx}\r\n--{boundary}--\r\n");
        let length=prefix.len()+wav.len()+suffix.len();
        let mut stream=std::net::TcpStream::connect(("127.0.0.1",self.port)).map_err(|e| e.to_string())?;
        stream.set_read_timeout(Some(std::time::Duration::from_secs(90))).map_err(|e| e.to_string())?;
        write!(stream,"POST /inference HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {length}\r\n\r\n").map_err(|e| e.to_string())?;
        stream.write_all(prefix.as_bytes()).and_then(|_|stream.write_all(wav)).and_then(|_|stream.write_all(suffix.as_bytes())).map_err(|e| e.to_string())?;
        let mut response=Vec::new(); stream.read_to_end(&mut response).map_err(|e| e.to_string())?;
        let split=response.windows(4).position(|w|w==b"\r\n\r\n").ok_or("Resposta inválida do modelo de voz")?;
        if !response.starts_with(b"HTTP/1.1 200") { return Err("Falha no modelo de voz".into()); }
        let doc:serde_json::Value=serde_json::from_slice(&response[split+4..]).map_err(|e| e.to_string())?;
        Ok(doc["text"].as_str().unwrap_or("").trim().to_string())
    }
}
#[cfg(windows)]
impl Drop for LocalWhisper { fn drop(&mut self) { let _=self.child.kill(); let _=self.child.wait(); } }

#[cfg(all(test, windows))]
mod tests {
    #[test]
    #[ignore = "requires installed local voice model and MOONFALL_TEST_VOICE_WAV"]
    fn local_server_transcribes_portuguese() {
        let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let dir=root.join(".local/voice");
        let server=super::LocalWhisper::start(&dir.join("bin/Release/whisper-server.exe"),&dir.join("ggml-tiny.bin")).unwrap();
        let wav=std::fs::read(std::env::var_os("MOONFALL_TEST_VOICE_WAV").unwrap()).unwrap();
        let text=server.transcribe(&wav, false).unwrap();
        assert!(text.to_lowercase().contains("olá"),"recognized: {text}");
    }

    #[test]
    #[ignore = "requires local speech fixtures and the Windows voice runtime"]
    fn continuous_capture_delivers_two_turns_without_stopping() {
        use super::*;
        use std::time::{Duration, Instant};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let fixture = std::env::var_os("MOONFALL_TEST_CONVERSATION_WAV").unwrap().into();
        let session = start_capture(root.to_path_buf(), Some("Microphone (DRELANMIC)".into()), Some(fixture));
        let deadline = Instant::now() + Duration::from_secs(80);
        let mut partial = false;
        let mut finals = 0;
        while finals < 2 {
            match session.events.recv_timeout(deadline.saturating_duration_since(Instant::now())).unwrap().unwrap() {
                Text::Partial(text) => { eprintln!("partial: {text}"); partial = true; }
                Text::Final(text) => { eprintln!("final: {text}"); finals += 1; }
                _ => {}
            }
        }
        assert!(partial, "no transcript arrived during speech");
    }
}

#[cfg(windows)]
pub fn start(root: std::path::PathBuf, selected: Option<String>) -> Session {
    start_capture(root, selected, None)
}

#[cfg(windows)]
fn start_capture(root: std::path::PathBuf, selected: Option<String>, fixture: Option<std::path::PathBuf>) -> Session {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::io::Read;
    const HIDDEN: u32 = 0x08000000;
    let (tx, events) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = stop.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let dir = root.join(".local").join("voice");
            let whisper = dir.join("bin/Release/whisper-server.exe");
            let tiny=dir.join("ggml-tiny.bin");
            let base=dir.join("ggml-base.bin");
            let prefer_tiny=std::env::var("MOONFALL_STT_MODEL").ok().as_deref()==Some("tiny");
            let model = if prefer_tiny || !base.is_file() { tiny } else { base };
            if !whisper.is_file() || !model.is_file() { return Err("Whisper local ausente; execute scripts/setup-voice.ps1".into()); }
            let device = selected.filter(|s| !s.trim().is_empty())
                .or_else(|| std::env::var("MOONFALL_MIC_DEVICE").ok().filter(|s| !s.trim().is_empty()))
                .map(Ok).unwrap_or_else(||microphones().map(|v|v[0].clone()))?;
            let mut capture = Command::new("ffmpeg.exe");
            capture.creation_flags(HIDDEN).args(["-hide_banner","-loglevel","error","-nostdin"]);
            if let Some(path) = fixture {
                capture.args(["-re", "-i"]).arg(path);
            } else {
                capture.args(["-f", "dshow", "-audio_buffer_size", "50", "-i"]).arg(format!("audio={device}"));
            }
            let mut child = capture
                .args(["-ar","16000","-ac","1","-f","s16le","pipe:1"])
                .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("Falha ao iniciar microfone: {e}"))?;
            let mut input = child.stdout.take().ok_or("Microfone sem saída")?;
            // Capture must never wait for inference: when the recognizer is
            // busy, keep recording and discard superseded partial snapshots.
            let (segments, pending) = mpsc::channel::<(Vec<u8>, u64, bool)>();
            let partial_busy = Arc::new(AtomicBool::new(false));
            let worker_busy = partial_busy.clone();
            let generation = Arc::new(std::sync::atomic::AtomicU64::new(0));
            let worker_generation = generation.clone();
            let tx_worker = tx.clone();
            std::thread::spawn(move || {
                let server=match LocalWhisper::start(&whisper,&model) {
                    Ok(server)=>server,
                    Err(e)=>{ let _=tx_worker.send(Err(e)); return; }
                };
                let _ = tx_worker.send(Ok(Text::Listening));
                for (pcm, sequence, partial) in pending {
                    if partial && sequence != worker_generation.load(Ordering::SeqCst) {
                        worker_busy.store(false,Ordering::SeqCst);
                        continue;
                    }
                    let mut wav=Vec::with_capacity(44+pcm.len());
                    wav.extend_from_slice(b"RIFF"); wav.extend_from_slice(&(36u32+pcm.len() as u32).to_le_bytes()); wav.extend_from_slice(b"WAVEfmt ");
                    wav.extend_from_slice(&16u32.to_le_bytes()); wav.extend_from_slice(&1u16.to_le_bytes()); wav.extend_from_slice(&1u16.to_le_bytes());
                    wav.extend_from_slice(&16000u32.to_le_bytes()); wav.extend_from_slice(&32000u32.to_le_bytes()); wav.extend_from_slice(&2u16.to_le_bytes()); wav.extend_from_slice(&16u16.to_le_bytes());
                    wav.extend_from_slice(b"data"); wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes()); wav.extend_from_slice(&pcm);
                    let result=server.transcribe(&wav, partial);
                    if partial { worker_busy.store(false,Ordering::SeqCst); }
                    match result {
                        Ok(text) => {
                            if !text.is_empty() && !text.starts_with('[') && !text.starts_with('(') {
                                if partial {
                                    if sequence == worker_generation.load(Ordering::SeqCst) { let _=tx_worker.send(Ok(Text::Partial(text))); }
                                } else { let _=tx_worker.send(Ok(Text::Final(text))); }
                            } else if !partial { let _ = tx_worker.send(Ok(Text::Interrupted)); }
                        }
                        Err(e) => { let _=tx_worker.send(Err(format!("Falha ao iniciar Whisper: {e}"))); break; }
                    }
                }
            });
            let mut utterance=Vec::new();
            let mut silence=0usize;
            let mut active=false;
            let mut block=[0u8;3200];
            let mut next_partial=25600;
            let mut noise_floor=110.0f64;
            let mut voiced_frames=0usize;
            let mut preroll=std::collections::VecDeque::<Vec<u8>>::with_capacity(2);
            let trace = std::env::var_os("MOONFALL_VOICE_TRACE").is_some();
            while !cancel.load(Ordering::SeqCst) {
                if input.read_exact(&mut block).is_err() { break; }
                // Avoid transcribing the assistant's own loudspeaker output.
                if SPEAKING.load(Ordering::SeqCst) {
                    if active { generation.fetch_add(1,Ordering::SeqCst); let _=tx.send(Ok(Text::Interrupted)); }
                    USER_SPEAKING.store(false, Ordering::Release);
                    utterance.clear(); preroll.clear(); active=false; silence=0; voiced_frames=0; next_partial=25600;
                    continue;
                }
                let energy=block.chunks_exact(2).map(|s| i16::from_le_bytes([s[0],s[1]]).unsigned_abs() as f64).sum::<f64>() / 1600.0;
                let threshold=(noise_floor * if active { 1.8 } else { 2.8 }).max(if active { 150.0 } else { 240.0 });
                if energy > threshold {
                    if !active {
                        for frame in preroll.drain(..) { utterance.extend_from_slice(&frame); }
                        if trace { eprintln!("voice: speech started"); }
                    }
                    active=true; silence=0;
                    voiced_frames+=1;
                    USER_SPEAKING.store(true, Ordering::Release);
                } else if active {
                    silence+=1;
                } else {
                    noise_floor = noise_floor * 0.9 + energy * 0.1;
                    if preroll.len() == 2 { preroll.pop_front(); }
                    preroll.push_back(block.to_vec());
                }
                if active { utterance.extend_from_slice(&block); }
                if active && voiced_frames >= 3 && silence == 0 && utterance.len() >= next_partial {
                    if !partial_busy.swap(true,Ordering::SeqCst) {
                        if segments.send((utterance.clone(),generation.load(Ordering::SeqCst),true)).is_err() {
                            partial_busy.store(false,Ordering::SeqCst);
                            return Err("Transcrição indisponível".into());
                        }
                    }
                    next_partial=utterance.len()+32000;
                }
                if active && (silence >= 7 || utterance.len() >= 32000*30) {
                    let sequence=generation.fetch_add(1,Ordering::SeqCst);
                    if voiced_frames >= 3 {
                        if segments.send((std::mem::take(&mut utterance),sequence,false)).is_err() { let _=tx.send(Err("Transcrição indisponível".into())); break; }
                        if trace { eprintln!("voice: turn submitted automatically"); }
                    }
                    USER_SPEAKING.store(false, Ordering::Release);
                    utterance.clear(); active=false; silence=0; voiced_frames=0; next_partial=25600;
                }
            }
            let sequence=generation.fetch_add(1,Ordering::SeqCst);
            if voiced_frames >= 3 { let _=segments.send((utterance,sequence,false)); }
            let _=child.kill(); let _=child.wait();
            Ok(())
        })();
        USER_SPEAKING.store(false, Ordering::Release);
        if let Err(e)=result { let _=tx.send(Err(e)); }
    });
    Session { events, stop }
}
#[cfg(not(windows))]
pub fn start(_root: std::path::PathBuf, _selected: Option<String>) -> Session {
    let (tx, events)=mpsc::channel(); let _=tx.send(Err("Reconhecimento de voz indisponível nesta plataforma".into()));
    Session { events, stop: Arc::new(AtomicBool::new(false)) }
}
