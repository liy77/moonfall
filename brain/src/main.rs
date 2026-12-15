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
use capture::capture_hint;
use host::{host_listen, host_poll, host_reply, host_sleep_ms};
use planner::plan_with_cursor;
use safety::{gate, mode_valid};

fn field(obj: &str, key: &str) -> String {
    let needle = format!("\"{key}\"");
    let Some(i) = obj.find(&needle) else {
        return String::new();
    };
    let rest = obj[i + needle.len()..].trim_start();
    let Some(rest) = rest.strip_prefix(':') else {
        return String::new();
    };
    let rest = rest.trim_start();
    if let Some(body) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = body.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
                continue;
            }
            if ch == '"' {
                break;
            }
            out.push(ch);
        }
        return out;
    }
    if rest.starts_with("true") {
        return "true".into();
    }
    if rest.starts_with("false") {
        return "false".into();
    }
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    rest[..end].trim().to_string()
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

fn num_field(obj: &str, key: &str) -> f64 {
    field(obj, key).parse().unwrap_or(0.0)
}

fn extract_commands_array(plan: &str) -> String {
    let Some(ci) = plan.find("\"commands\"") else {
        return "[]".into();
    };
    let rest = &plan[ci + 10..];
    let Some(colon) = rest.find(':') else {
        return "[]".into();
    };
    let rest = rest[colon + 1..].trim_start();
    if !rest.starts_with('[') {
        return "[]".into();
    }
    let mut depth = 0i32;
    for (k, ch) in rest.chars().enumerate() {
        if ch == '[' {
            depth += 1;
        }
        if ch == ']' {
            depth -= 1;
            if depth == 0 {
                return rest[..=k].to_string();
            }
        }
    }
    "[]".into()
}

fn send_commands(session: &str, cmds_json: &str, mode: &str) {
    let parts: Vec<&str> = cmds_json.split("\"verb\"").collect();
    let mut preview = String::from("[");
    let mut results = String::from("[");
    let mut pfirst = true;
    let mut rfirst = true;

    for part in parts.iter().skip(1) {
        let mut chunk = format!("{{\"verb\"{part}");
        if let Some(deeper) = chunk.find("\"mutating\"") {
            if let Some(rel) = chunk[deeper..].find('}') {
                chunk = chunk[..deeper + rel + 1].to_string();
            }
        }
        let decision = gate(&chunk, mode);
        let action = field(&decision, "action");
        let verb = field(&chunk, "verb");

        if action == "deny" {
            host_reply(&envelope(
                "error",
                session,
                &format!("{{\"message\":\"{}\"}}", field(&decision, "reason")),
            ));
            continue;
        }

        if action == "preview" || mode == "dry-run" {
            if !pfirst {
                preview.push(',');
            }
            pfirst = false;
            preview.push_str(&chunk);
            if matches!(verb.as_str(), "click" | "move" | "point" | "double") {
                let ink = format!(
                    "{{\"kind\":\"point\",\"x\":{},\"y\":{},\"label\":\"{}\"}}",
                    field(&chunk, "x"),
                    field(&chunk, "y"),
                    field(&chunk, "label")
                );
                host_reply(&envelope("ink.draw", session, &ink));
            } else if verb == "circle" {
                let ink = format!(
                    "{{\"kind\":\"circle\",\"x\":{},\"y\":{},\"r\":{}}}",
                    field(&chunk, "x"),
                    field(&chunk, "y"),
                    field(&chunk, "r")
                );
                host_reply(&envelope("ink.draw", session, &ink));
            } else if verb == "highlight" {
                let ink = format!(
                    "{{\"kind\":\"highlight\",\"x\":{},\"y\":{},\"w\":{},\"h\":{}}}",
                    field(&chunk, "x"),
                    field(&chunk, "y"),
                    field(&chunk, "w"),
                    field(&chunk, "h")
                );
                host_reply(&envelope("ink.draw", session, &ink));
            }
            continue;
        }

        if action == "confirm" {
            host_reply(&envelope(
                "confirm.request",
                session,
                &format!(
                    "{{\"command\":{chunk},\"reason\":\"{}\"}}",
                    field(&decision, "reason")
                ),
            ));
            continue;
        }

        if mode == "guide" {
            if matches!(
                verb.as_str(),
                "point" | "circle" | "highlight" | "arrow" | "clear"
            ) {
                host_reply(&envelope("ink.draw", session, &chunk));
            } else if verb == "say" {
                host_reply(&envelope(
                    "say",
                    session,
                    &format!("{{\"text\":\"{}\"}}", field(&chunk, "text")),
                ));
            }
            if !rfirst {
                results.push(',');
            }
            rfirst = false;
            results.push_str(&chunk);
            continue;
        }

        let mut status = "ok";
        match verb.as_str() {
            "move" => {
                act_move(num_field(&chunk, "x"), num_field(&chunk, "y"));
            }
            "click" | "double" => {
                let mut btn = field(&chunk, "button");
                if btn.is_empty() {
                    btn = "left".into();
                }
                act_click(num_field(&chunk, "x"), num_field(&chunk, "y"), &btn);
                if verb == "double" {
                    act_click(num_field(&chunk, "x"), num_field(&chunk, "y"), &btn);
                }
            }
            "type" => {
                act_type(&field(&chunk, "text"));
            }
            "press" | "hold" => {
                act_press(&field(&chunk, "key"));
            }
            "scroll" => {
                act_scroll(num_field(&chunk, "dx"), num_field(&chunk, "dy"));
            }
            "open" => {
                act_open(&field(&chunk, "text"));
            }
            "wait" => {
                let ms = field(&chunk, "ms").parse::<i64>().unwrap_or(0);
                act_wait(ms);
            }
            "say" => {
                host_reply(&envelope(
                    "say",
                    session,
                    &format!("{{\"text\":\"{}\"}}", field(&chunk, "text")),
                ));
            }
            _ => status = "skipped",
        }
        if !rfirst {
            results.push(',');
        }
        rfirst = false;
        results.push_str(&format!(
            "{{\"command\":{chunk},\"status\":\"{status}\"}}"
        ));
    }

    preview.push(']');
    results.push(']');
    host_reply(&envelope(
        "computer.commands",
        session,
        &format!("{{\"preview\":{preview},\"results\":{results},\"mode\":\"{mode}\"}}"),
    ));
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
        let cwd = moonfall_config_dir().to_string_lossy().into_owned();
        let hint = capture_hint();
        let plan = plan_with_cursor(&vendor, model, mode, &text, &hint, &cwd);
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
        model = "auto-smart".into();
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
