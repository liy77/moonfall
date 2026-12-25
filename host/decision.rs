//! The Decisão group at work: finding on the screen picture the thing the planner described
//! (`click "the red Subscribe button"`). Jev models answer a `box` question with the place in the
//! picture; the others (Gemini Decisions, decision models without boxes) answer a `choice` among
//! the controls read from the window. Requests go through curl.exe with the key on stdin.

use crate::capture::Picture;
use crate::llm::config_string;
use crate::providers;
use std::io::Write;
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_CHOICES: usize = 40;

#[derive(Clone, Debug)]
pub enum Wire {
    /// `POST <base>/systemone` (Jev, OpenCode, QuebraGalho).
    SystemOne { url: String, opencode: bool },
    /// `POST v1beta/decisions` (Google Gemini Decisions).
    Gemini,
}

#[derive(Clone, Debug)]
pub struct Decider {
    pub label: &'static str,
    pub host: &'static str,
    pub model: String,
    pub wire: Wire,
}

impl Decider {
    /// Only Jev models draw boxes; the others pick among the listed controls.
    pub fn boxes(&self) -> bool {
        matches!(self.wire, Wire::SystemOne { .. }) && self.model.trim().to_ascii_lowercase().starts_with("jev")
    }
}

#[derive(Debug, PartialEq)]
pub enum Found {
    /// A box in picture fractions: left, top, right, bottom.
    Box(f64, f64, f64, f64),
    /// The index of a control of the snapshot.
    Element(usize),
    Nothing,
}

fn session_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        format!("versailles-{:x}-{:x}", nanos, std::process::id())
    })
}

fn questions(boxes: bool, candidates: &[(usize, String)]) -> serde_json::Value {
    use serde_json::json;
    if boxes {
        json!({
            "found": { "type": "noul", "instructions": "Is the thing described in `target` visible in the screen image `screen`? 1 means clearly visible." },
            "where": { "type": "box", "instructions": "Draw the smallest box around the thing described in `target` in the screen image `screen`: the part a person would click." },
        })
    } else {
        let mut criteria = serde_json::Map::new();
        for (i, label) in candidates.iter().take(MAX_CHOICES) {
            criteria.insert(format!("e{}", i + 1), json!(label));
        }
        criteria.insert("none".into(), json!("None of the options matches"));
        json!({
            "pick": { "type": "choice", "instructions": "Which control of the screen image is the thing described in `target`?", "criteria": criteria },
        })
    }
}

struct Built {
    url: String,
    headers: Vec<String>,
    body: serde_json::Value,
}

fn build(d: &Decider, key: &str, picture: &Picture, what: &str, candidates: &[(usize, String)]) -> Built {
    use serde_json::json;
    let questions = questions(d.boxes(), candidates);
    match &d.wire {
        Wire::SystemOne { url, opencode } => {
            let mut headers = vec![format!("Authorization: Bearer {key}"), "TypeSafe-Danger-Zone-Images: true".into()];
            if *opencode {
                headers.push(format!("x-opencode-session: {}", session_id()));
            }
            Built {
                url: url.clone(),
                headers,
                body: json!({
                    "model": d.model,
                    // With an image asset, state maps each evidence key to its value or asset key.
                    "state": { "screen": "screen", "target": what },
                    "questions": questions,
                    "assets": { "screen": { "type": "image", "format": "jpeg", "data_base64": picture.base64 } },
                }),
            }
        }
        Wire::Gemini => Built {
            url: "https://generativelanguage.googleapis.com/v1beta/decisions".into(),
            headers: vec![format!("x-goog-api-key: {key}")],
            body: json!({
                "model": d.model,
                "input": [
                    { "type": "text", "text": format!("target: {what}\nscreen: the attached screen image") },
                    { "type": "image", "data": picture.base64, "mime_type": "image/jpeg" },
                ],
                "questions": questions,
            }),
        },
    }
}

fn number(v: &serde_json::Value) -> Option<f64> {
    v.as_f64().or_else(|| v.get("value").and_then(|x| x.as_f64())).or_else(|| v.get("score").and_then(|x| x.as_f64()))
}

fn read_answers(body: &serde_json::Value, boxes: bool) -> Result<Found, String> {
    let answers = body.get("answers").ok_or("resposta sem answers")?;
    if boxes {
        if number(&answers["found"]).is_some_and(|p| p < 0.5) {
            return Ok(Found::Nothing);
        }
        let w = &answers["where"];
        let b = w.get("box").unwrap_or(w);
        let get = |k: &str| b[k].as_f64().filter(|v| (0.0..=1.0).contains(v));
        let (Some(l), Some(t), Some(r), Some(bt)) = (get("left"), get("top"), get("right"), get("bottom")) else {
            return Err("caixa inválida".into());
        };
        if r < l || bt < t {
            return Err("caixa invertida".into());
        }
        return Ok(Found::Box(l, t, r, bt));
    }
    let pick = &answers["pick"];
    let key = pick.as_str().or_else(|| pick.get("choice").and_then(|c| c.as_str())).or_else(|| pick.get("value").and_then(|c| c.as_str())).unwrap_or("none");
    let confidence = pick.get("confidence").and_then(|c| c.as_f64()).unwrap_or(1.0);
    match key.strip_prefix('e').and_then(|n| n.parse::<usize>().ok()) {
        Some(n) if n > 0 && confidence >= 0.4 => Ok(Found::Element(n - 1)),
        _ => Ok(Found::Nothing),
    }
}

/// Finds `what` on the picture. `candidates` are the snapshot's usable controls, by index, with
/// a short label each (used by providers without boxes).
pub fn locate(d: &Decider, picture: &Picture, what: &str, candidates: &[(usize, String)]) -> Result<Found, String> {
    let Some(key) = providers::cred_read(d.host).map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()) else {
        return Err(format!("Falta a chave de {}.", d.label));
    };
    if !d.boxes() && candidates.is_empty() {
        return Ok(Found::Nothing);
    }
    let built = build(d, &key, picture, what, candidates);
    let mut config = format!("url = {}\n", config_string(&built.url));
    for h in &built.headers {
        config += &format!("header = {}\n", config_string(h));
    }
    config += "header = \"Content-Type: application/json\"\n";
    config += &format!("data-binary = {}\n", config_string(&built.body.to_string()));
    let mut command = Command::new("curl.exe");
    command
        .args(["-sS", "--max-time", "25", "--connect-timeout", "8", "-w", "\n%{http_code}", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::platform::no_window(&mut command);
    let mut child = command.spawn().map_err(|_| "curl.exe não encontrado neste PC.".to_owned())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child.wait_with_output().map_err(|_| format!("Sem resposta de {}.", d.label))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_ref()));
    match code.trim() {
        "200" => {}
        "401" | "403" => return Err(format!("{} recusou a chave.", d.label)),
        "402" => return Err(format!("{} está sem créditos nesta conta.", d.label)),
        "000" | "" => return Err(format!("Sem resposta de {}.", d.label)),
        other => return Err(format!("{} respondeu HTTP {other}.", d.label)),
    }
    let json: serde_json::Value = serde_json::from_str(body).map_err(|_| format!("Resposta inesperada de {}.", d.label))?;
    read_answers(&json, d.boxes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic() -> Picture {
        Picture { base64: "QUJD".into(), width: 100, height: 50, origin: (0, 0), scale: 1.0 }
    }

    #[test]
    fn jev_asks_for_a_box_with_the_image_asset() {
        let d = Decider { label: "Jev", host: "jev.dev", model: "jev-1.16.0".into(), wire: Wire::SystemOne { url: "https://api.typesafe.ai/v1/systemone".into(), opencode: false } };
        assert!(d.boxes());
        let b = build(&d, "k", &pic(), "botão vermelho", &[]);
        assert_eq!(b.body["state"]["screen"], "screen");
        assert_eq!(b.body["assets"]["screen"]["data_base64"], "QUJD");
        assert_eq!(b.body["questions"]["where"]["type"], "box");
        assert!(b.headers.iter().any(|h| h == "TypeSafe-Danger-Zone-Images: true"));
        let found = read_answers(&serde_json::json!({ "answers": { "found": 0.9, "where": { "left": 0.1, "top": 0.2, "right": 0.3, "bottom": 0.4 } } }), true).unwrap();
        assert_eq!(found, Found::Box(0.1, 0.2, 0.3, 0.4));
        assert_eq!(read_answers(&serde_json::json!({ "answers": { "found": 0.1, "where": {} } }), true).unwrap(), Found::Nothing);
    }

    #[test]
    fn others_choose_among_controls() {
        let d = Decider { label: "Gemini", host: "generativelanguage.googleapis.com", model: "gemini-decision-2".into(), wire: Wire::Gemini };
        assert!(!d.boxes());
        let b = build(&d, "k", &pic(), "o sino", &[(4, "button \"Notificações\"".into())]);
        assert_eq!(b.body["questions"]["pick"]["criteria"]["e5"], "button \"Notificações\"");
        assert_eq!(b.body["input"][1]["mime_type"], "image/jpeg");
        let found = read_answers(&serde_json::json!({ "answers": { "pick": { "choice": "e5", "confidence": 0.8 } } }), false).unwrap();
        assert_eq!(found, Found::Element(4));
        assert_eq!(read_answers(&serde_json::json!({ "answers": { "pick": "none" } }), false).unwrap(), Found::Nothing);
    }
}
