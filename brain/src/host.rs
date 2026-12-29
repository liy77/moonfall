//! MoonFall brain host — loopback WebSocket-ish JSON session over TCP.
//! Speaks Freefall-inspired envelopes as newline-delimited JSON on a plain
//! TCP socket (clients may use WS upgrade; we also accept raw NDJSON lines
//! after a minimal HTTP/WS handshake or a plain TCP connect with "MOONFALL\n").
//!
//! API for Mikasa:
//!   host_listen(port) -> bool
//!   host_poll() -> String          // next client JSON envelope, or ""
//!   host_reply(json) -> bool       // send envelope to active client
//!   host_has_client() -> bool
//!   host_sleep_ms(ms)

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

struct State {
    inbox: VecDeque<String>,
    client: Option<TcpStream>,
    websocket: bool,
    listening: bool,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static STOP: AtomicBool = AtomicBool::new(false);

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| {
        Mutex::new(State {
            inbox: VecDeque::new(),
            client: None,
            websocket: false,
            listening: false,
        })
    })
}

fn push_inbox(msg: String) {
    if let Ok(mut s) = state().lock() {
        s.inbox.push_back(msg);
    }
}

fn handle_client(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let mut upgraded = false;

    // Peek first bytes — either WS handshake, "MOONFALL\n", or raw JSON.
    loop {
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if !upgraded {
                    let as_str = String::from_utf8_lossy(&buf);
                    if as_str.starts_with("GET ") && as_str.contains("Upgrade: websocket") {
                        if let Some(key_line) = as_str
                            .lines()
                            .find(|l| l.to_lowercase().starts_with("sec-websocket-key:"))
                        {
                            let key = key_line.split(':').nth(1).unwrap_or("").trim();
                            let accept = ws_accept(key);
                            let resp = format!(
                                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                                accept
                            );
                            let _ = stream.write_all(resp.as_bytes());
                            upgraded = true;
                            buf.clear();
                            if let Ok(mut s) = state().lock() {
                                if let Ok(clone) = stream.try_clone() {
                                    s.client = Some(clone);
                                    s.websocket = true;
                                }
                            }
                            continue;
                        }
                    } else if as_str.starts_with("MOONFALL") {
                        upgraded = true;
                        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                            buf.drain(..=pos);
                        } else {
                            buf.clear();
                        }
                        if let Ok(mut s) = state().lock() {
                            if let Ok(clone) = stream.try_clone() {
                                s.client = Some(clone);
                                s.websocket = false;
                            }
                        }
                        if !buf.is_empty() {
                            drain_messages(&mut buf, false);
                        }
                        continue;
                    } else if as_str.trim_start().starts_with('{') {
                        upgraded = true;
                        if let Ok(mut s) = state().lock() {
                            if let Ok(clone) = stream.try_clone() {
                                s.client = Some(clone);
                                s.websocket = false;
                            }
                        }
                        // fall through to parse
                    } else if buf.len() > 2048 {
                        break;
                    } else {
                        continue;
                    }
                }

                // Parse text frames (WS) or NDJSON.
                if upgraded {
                    drain_messages(&mut buf, true);
                }
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => break,
        }
    }

    if let Ok(mut s) = state().lock() {
        s.client = None;
    }
}

fn drain_messages(buf: &mut Vec<u8>, _ws: bool) {
    // Prefer NDJSON for simplicity; also accept WS text frames (opcode 0x1).
    while !buf.is_empty() {
        // WS frame?
        if buf[0] & 0x0f == 0x1 && buf.len() >= 2 {
            let masked = (buf[1] & 0x80) != 0;
            let mut len = (buf[1] & 0x7f) as usize;
            let mut off = 2usize;
            if len == 126 && buf.len() >= 4 {
                len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
                off = 4;
            }
            let mask_len = if masked { 4 } else { 0 };
            if buf.len() < off + mask_len + len {
                return;
            }
            let mut payload = buf[off + mask_len..off + mask_len + len].to_vec();
            if masked {
                let mask = &buf[off..off + 4];
                for i in 0..payload.len() {
                    payload[i] ^= mask[i % 4];
                }
            }
            *buf = buf[off + mask_len + len..].to_vec();
            if let Ok(s) = String::from_utf8(payload) {
                for line in s.lines() {
                    let t = line.trim();
                    if t.starts_with('{') {
                        push_inbox(t.to_string());
                    }
                }
            }
            continue;
        }

        // NDJSON
        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let line = buf[..pos].to_vec();
            *buf = buf[pos + 1..].to_vec();
            if let Ok(s) = String::from_utf8(line) {
                let t = s.trim();
                if t.starts_with('{') {
                    push_inbox(t.to_string());
                }
            }
            continue;
        }
        return;
    }
}

fn ws_accept(key: &str) -> String {
    // RFC6455 magic — compact SHA1 + base64, no extra crates.
    let joined = format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", key.trim());
    let digest = sha1_bytes(joined.as_bytes());
    b64(&digest)
}

fn sha1_bytes(data: &[u8]) -> [u8; 20] {
    // Compact SHA-1
    fn rotl(x: u32, n: u32) -> u32 {
        x.rotate_left(n)
    }
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = rotl(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for i in 0..80 {
            let (f, k) = if i < 20 {
                ((b & c) | ((!b) & d), 0x5A827999)
            } else if i < 40 {
                (b ^ c ^ d, 0x6ED9EBA1)
            } else if i < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1BBCDC)
            } else {
                (b ^ c ^ d, 0xCA62C1D6)
            };
            let temp = rotl(a, 5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = rotl(b, 30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }
    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i] as u32;
        let b1 = if i + 1 < bytes.len() {
            bytes[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < bytes.len() {
            bytes[i + 2] as u32
        } else {
            0
        };
        let v = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((v >> 18) & 63) as usize] as char);
        out.push(T[((v >> 12) & 63) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(T[((v >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < bytes.len() {
            out.push(T[(v & 63) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

pub fn host_listen(port: i64) -> bool {
    let addr = format!("127.0.0.1:{}", port);
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(_) => return false,
    };
    let _ = listener.set_nonblocking(true);
    if let Ok(mut s) = state().lock() {
        s.listening = true;
    }
    STOP.store(false, Ordering::Relaxed);
    thread::spawn(move || {
        while !STOP.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    thread::spawn(move || handle_client(stream));
                }
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(_) => break,
            }
        }
    });
    true
}

pub fn host_poll() -> String {
    if let Ok(mut s) = state().lock() {
        return s.inbox.pop_front().unwrap_or_default();
    }
    String::new()
}

pub fn host_reply(json: &str) -> bool {
    if let Ok(mut s) = state().lock() {
        let websocket = s.websocket;
        if let Some(ref mut client) = s.client {
            let payload = json.as_bytes();
            let mut frame = Vec::new();
            if websocket {
                frame.push(0x81);
                if payload.len() < 126 {
                    frame.push(payload.len() as u8);
                } else if payload.len() <= u16::MAX as usize {
                    frame.push(126);
                    frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
                } else {
                    frame.push(127);
                    frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
                }
                frame.extend_from_slice(payload);
            } else {
                frame.extend_from_slice(payload);
                frame.push(b'\n');
            }
            if client
                .write_all(&frame)
                .and_then(|_| client.flush())
                .is_err()
            {
                return false;
            }
            return true;
        }
    }
    false
}

pub fn host_has_client() -> bool {
    state().lock().map(|s| s.client.is_some()).unwrap_or(false)
}

pub fn host_sleep_ms(ms: i64) {
    thread::sleep(Duration::from_millis(ms.max(0) as u64));
}

pub fn host_stop() {
    STOP.store(true, Ordering::Relaxed);
}
