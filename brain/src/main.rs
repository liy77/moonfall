//! MoonFall brain — Freefall-inspired session on 127.0.0.1:8766

mod act;
mod auth;
mod capture;
mod commands;
mod host;
mod planner;
mod safety;

use act::{act_click, act_move, act_open, act_press, act_scroll, act_type, act_wait};
use auth::{is_logged_in, load_prefs, moonfall_config_dir};
use capture::capture_jpeg_path;
use host::{host_listen, host_poll, host_reply, host_sleep_ms};
use planner::{plan_instant, plan_with_cursor};
use safety::{gate, mode_valid};

fn field(obj: &str, key: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(obj) else { return String::new(); };
    let found = value.get(key)
        .or_else(|| value.get("data").and_then(|v| v.get(key)))
        .or_else(|| value.get("args").and_then(|v| v.get(key)));
    match found {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn envelope(type_name: &str, session: &str, data_json: &str) -> String {
    format!(
        "{{\"type\":\"{type_name}\",\"id\":\"e1\",\"session\":\"{session}\",\"ts\":0,\"data\":{data_json}}}"
    )
}

fn vendor_dir() -> String {
    if std::path::Path::new("vendor").is_dir() {
        return "vendor".into();
    }
    if std::path::Path::new("../vendor").is_dir() {
        return "../vendor".into();
    }
    "../vendor".into()
}

fn extract_commands_array(plan: &str) -> String {
    serde_json::from_str::<serde_json::Value>(plan).ok()
        .and_then(|v| v.get("commands").cloned())
        .filter(|v| v.is_array()).unwrap_or_else(|| serde_json::json!([])).to_string()
}

fn send_commands(session: &str, cmds_json: &str, mode: &str) {
    let commands: Vec<serde_json::Value> = serde_json::from_str(cmds_json).unwrap_or_default();
    let mut preview = Vec::new();
    let mut results = Vec::new();
    for command in commands {
        let verb = command.get("verb").and_then(|v| v.as_str()).unwrap_or("");
        let args = command.get("args").cloned().unwrap_or_else(|| serde_json::json!({}));
        let get_str = |name: &str| args.get(name).and_then(|v| v.as_str()).unwrap_or("");
        let get_num = |name: &str| args.get(name).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let decision = gate(&command.to_string(), mode);
        let action = field(&decision, "action");
        if action == "deny" {
            host_reply(&envelope("error", session, &serde_json::json!({"message":field(&decision,"reason")}).to_string()));
            continue;
        }
        if action == "preview" || mode == "dry-run" {
            preview.push(command.clone());
            let ink = match verb {
                "click" | "move" | "point" | "double" => Some(serde_json::json!({"kind":"point","x":get_num("x"),"y":get_num("y"),"label":get_str("label")})),
                "circle" => Some(serde_json::json!({"kind":"circle","x":get_num("x"),"y":get_num("y"),"r":get_num("r")})),
                "highlight" => Some(serde_json::json!({"kind":"highlight","x":get_num("x"),"y":get_num("y"),"w":get_num("w"),"h":get_num("h")})),
                _ => None,
            };
            if let Some(ink) = ink { host_reply(&envelope("ink.draw",session,&ink.to_string())); }
            continue;
        }
        if action == "confirm" {
            host_reply(&envelope("confirm.request",session,&serde_json::json!({"command":command,"reason":field(&decision,"reason")}).to_string()));
            continue;
        }
        if mode == "guide" {
            if matches!(verb,"point"|"circle"|"highlight"|"arrow"|"clear") { host_reply(&envelope("ink.draw",session,&command.to_string())); }
            else if verb == "say" { host_reply(&envelope("say",session,&serde_json::json!({"text":get_str("text")}).to_string())); }
            results.push(command.clone());
            continue;
        }
        let outcome = match verb {
            "move" => Some(act_move(get_num("x"),get_num("y"))),
            "click" | "double" => {
                let button = if get_str("button").is_empty() {"left"} else {get_str("button")};
                let first=act_click(get_num("x"),get_num("y"),button);
                Some(if verb=="double" && first {act_click(get_num("x"),get_num("y"),button)} else {first})
            },
            "type" => Some(act_type(get_str("text"))),
            "press" | "hold" => Some(act_press(get_str("key"))),
            "scroll" => Some(act_scroll(get_num("dx"),get_num("dy"))),
            "open" => Some(act_open(get_str("text"))),
            "wait" => Some(act_wait(args.get("ms").and_then(|v| v.as_i64()).unwrap_or(0))),
            "say" => {host_reply(&envelope("say",session,&serde_json::json!({"text":get_str("text")}).to_string()));Some(true)},
            _ => None,
        };
        let status=match outcome {Some(true)=>"ok",Some(false)=>"failed",None=>"skipped"};
        results.push(serde_json::json!({"command":command,"status":status}));
    }
    host_reply(&envelope("computer.commands",session,&serde_json::json!({"preview":preview,"results":results,"mode":mode}).to_string()));
}

fn handle_message(msg: &str, mode: &mut String, model: &mut String, session: &mut String) {
    let ty = field(msg, "type");

    if ty == "session.create" {
        *session = format!(
            "s_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        let m = field(msg, "mode");
        if mode_valid(&m) {
            *mode = m;
        }
        let md = field(msg, "model");
        if !md.is_empty() {
            *model = md;
        }
        let logged = if is_logged_in() { "true" } else { "false" };
        host_reply(&envelope(
            "session.created",
            session,
            &format!(
                "{{\"mode\":\"{mode}\",\"model\":\"{model}\",\"logged_in\":{logged},\"modes\":[\"dry-run\",\"guide\",\"drive\",\"background\"]}}"
            ),
        ));
        return;
    }

    if ty == "client.state" {
        let m = field(msg, "mode");
        if mode_valid(&m) {
            *mode = m;
        }
        let md = field(msg, "model");
        if !md.is_empty() {
            *model = md;
        }
        return;
    }

    if ty == "input.text.append" {
        let text = field(msg, "text");
        if text.is_empty() {
            return;
        }
        let vendor = vendor_dir();
        let config_dir = moonfall_config_dir();
        let _ = std::fs::create_dir_all(&config_dir);
        let cwd = config_dir.to_string_lossy().into_owned();
        let frame = if plan_instant(&text).is_empty() { capture_jpeg_path() } else { String::new() };
        let plan = plan_with_cursor(&vendor, model, mode, &text, &frame, &cwd);
        if !frame.is_empty() {
            let _ = std::fs::remove_file(&frame);
        }
        if field(&plan, "source") == "cursor" && field(&plan, "status") == "unknown" {
            host_reply(&envelope("error", session, r#"{"message":"Planejador indisponível. Verifique o login Cursor e o log do brain."}"#));
            return;
        }
        let cmds = extract_commands_array(&plan);
        host_reply(&envelope(
            "computer.label.updated",
            session,
            &format!(
                "{{\"label\":\"{}\",\"source\":\"{}\"}}",
                text.replace('"', "\\\""),
                field(&plan, "source")
            ),
        ));
        send_commands(session, &cmds, mode);
        return;
    }

    if ty == "ping" {
        host_reply(&envelope("pong", session, "{}"));
    }
}

fn main() {
    let mut port: i64 = 8766;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() >= 2 && args[0] == "--port" {
        port = args[1].parse().unwrap_or(8766);
    }

    println!("MoonFall brain listening on 127.0.0.1:{port}");
    if !host_listen(port) {
        eprintln!("failed to bind port {port}");
        std::process::exit(1);
    }

    let prefs = load_prefs();
    let mut mode = field(&prefs, "mode");
    if mode.is_empty() {
        mode = "dry-run".into();
    }
    let mut model = field(&prefs, "model");
    if model.is_empty() {
        model = "default".into();
    }
    let mut session = String::from("s_local");

    if is_logged_in() {
        println!("Cursor auth: logged in");
    } else {
        println!("Cursor auth: not logged in — use MoonFall UI → Entrar com Cursor");
    }

    loop {
        let msg = host_poll();
        if !msg.is_empty() {
            handle_message(&msg, &mut mode, &mut model, &mut session);
        } else {
            host_sleep_ms(40);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_field_decodes_escaped_text() {
        let message = serde_json::json!({"type":"input.text.append", "data":{"text":"Olá\n\"teste\""}}).to_string();
        assert_eq!(field(&message, "text"), "Olá\n\"teste\"");
    }
    #[test]
    fn command_array_accepts_unicode() {
        let plan = r#"{"commands":[{"verb":"say","args":{"text":"olá"}}]}"#;
        let actual: serde_json::Value = serde_json::from_str(&extract_commands_array(plan)).unwrap();
        assert_eq!(actual[0]["args"]["text"], "olá");
    }
}
