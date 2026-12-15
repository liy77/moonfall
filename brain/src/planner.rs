//! Cursor planner + instant commands.

use crate::auth::rpc;
use crate::commands::{is_instant, parse_all, parse_line};

fn system_prompt(mode: &str) -> String {
    format!(
        "You are MoonFall, a screen agent planner (Freefall-compatible).\n\
Mode: {mode}.\n\
Reply with ONLY executable lines, one command per line. No markdown fences.\n\
Commands: move X Y | click X Y [left|right] | double X Y | drag X1 Y1 X2 Y2 |\n\
scroll X Y DX DY | type \"text\" | press KEY[+KEY] | wait MS | open \"App\" |\n\
point X Y \"label\" | circle X Y R | highlight X Y W H | arrow X1 Y1 X2 Y2 |\n\
say \"spoken\" | done \"summary\" | note \"...\" | clear\n\
Coordinates are screenshot pixels. Prefer short plans. End with done \"...\".\n\
In guide mode never click/type/press/open — only point/ink/say/done.\n\
In dry-run the client previews only; still emit the same command lines."
    )
}

fn build_prompt(mode: &str, user_text: &str, screen_hint: &str) -> String {
    let mut body = format!(
        "{}\n\nUser request:\n{}\n",
        system_prompt(mode),
        user_text
    );
    if !screen_hint.is_empty() {
        body.push_str(&format!("\nScreen context:\n{screen_hint}\n"));
    }
    body
}

fn jquote(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

fn extract_json_field(doc: &str, key: &str) -> String {
    let needle = format!("\"{key}\"");
    let Some(i) = doc.find(&needle) else {
        return String::new();
    };
    let rest = doc[i + needle.len()..].trim_start();
    let Some(rest) = rest.strip_prefix(':') else {
        return String::new();
    };
    let rest = rest.trim_start();
    let Some(body) = rest.strip_prefix('"') else {
        return String::new();
    };
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(n) = chars.next() {
                out.push('\\');
                out.push(n);
            }
            continue;
        }
        if ch == '"' {
            break;
        }
        out.push(ch);
    }
    out.replace("\\n", "\n").replace("\\\"", "\"")
}

pub fn plan_instant(user_text: &str) -> String {
    let t = user_text.trim().to_lowercase();
    let line = if t == "scroll down" || t == "scroll" {
        "scroll 640 400 0 -400".to_string()
    } else if t == "scroll up" {
        "scroll 640 400 0 400".to_string()
    } else if t.starts_with("type ") {
        format!("type \"{}\"", user_text.trim()[5..].trim())
    } else if t.starts_with("press ") {
        format!("press {}", user_text.trim()[6..].trim())
    } else if t.starts_with("open ") {
        format!("open \"{}\"", user_text.trim()[5..].trim())
    } else if t.starts_with("click") {
        "click 640 360".to_string()
    } else {
        return String::new();
    };
    let cmd = parse_line(&line, 0);
    if cmd.is_empty() {
        return String::new();
    }
    format!(
        "{{\"source\":\"instant\",\"commands\":[{cmd}],\"raw\":{}}}",
        jquote(&line)
    )
}

pub fn plan_with_cursor(
    vendor_dir: &str,
    model: &str,
    mode: &str,
    user_text: &str,
    screen_hint: &str,
    cwd: &str,
) -> String {
    if is_instant(user_text) {
        let instant = plan_instant(user_text);
        if !instant.is_empty() {
            return instant;
        }
    }
    let prompt = build_prompt(mode, user_text, screen_hint);
    let escaped = prompt.replace('\\', "\\\\").replace('"', "\\\"");
    let args = format!("plan --model {model} --cwd \"{cwd}\" --prompt \"{escaped}\"");
    let reply = rpc(vendor_dir, &args);
    let mut text = extract_json_field(&reply, "text");
    if text.is_empty() {
        text = extract_json_field(&reply, "result");
    }
    let commands = parse_all(&text);
    let mut status = extract_json_field(&reply, "status");
    if status.is_empty() {
        status = "unknown".into();
    }
    format!(
        "{{\"source\":\"cursor\",\"model\":\"{model}\",\"status\":\"{status}\",\"raw\":{},\"commands\":{commands}}}",
        jquote(&text)
    )
}
