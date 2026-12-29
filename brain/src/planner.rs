//! Cursor planner + instant commands.

use crate::auth::rpc;
use crate::commands::{parse_all, parse_line};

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
    let mut body = format!("{}\n\nUser request:\n{}\n", system_prompt(mode), user_text);
    if !screen_hint.is_empty() {
        body.push_str(&format!("\nScreen context:\n{screen_hint}\n"));
    }
    body
}

fn jquote(s: &str) -> String { serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()) }

pub fn plan_instant(user_text: &str) -> String {
    let t = user_text.trim().to_lowercase();
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()).collect();
    let microphone_test = !words.is_empty() && words.iter().any(|w| matches!(*w,"alô"|"alo"|"olá"|"ola"|"oi"|"teste"))
        && words.iter().all(|w| matches!(*w,"alô"|"alo"|"olá"|"ola"|"oi"|"teste"|"zero"|"um"|"dois"|"três"|"tres"|"quatro"|"cinco"|"seis"|"sete"|"oito"|"nove") || w.chars().all(|c|c.is_ascii_digit()));
    let line = if microphone_test {
        "say \"Estou ouvindo você.\"".to_string()
    } else if t == "scroll down" || t == "scroll" {
        "scroll 640 400 0 -400".to_string()
    } else if t == "scroll up" {
        "scroll 640 400 0 400".to_string()
    } else if t.starts_with("click ") {
        let words: Vec<&str> = t.split_whitespace().collect();
        if words.len() != 3 || words[1].parse::<i32>().is_err() || words[2].parse::<i32>().is_err() { return String::new(); }
        format!("click {} {}", words[1], words[2])
    } else if t.starts_with("type ") {
        format!("type \"{}\"", user_text.trim()[5..].trim())
    } else if t.starts_with("press ") {
        format!("press {}", user_text.trim()[6..].trim())
    } else if t.starts_with("open ") {
        format!("open \"{}\"", user_text.trim()[5..].trim())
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
    let instant = plan_instant(user_text);
    if !instant.is_empty() {
        return instant;
    }
    let hint = if screen_hint.is_empty() {
        "Screen capture unavailable; do not guess coordinates.".to_string()
    } else if let Some((w, h)) = crate::capture::jpeg_dimensions(screen_hint) {
        format!("The attached screenshot is {w} pixels wide by {h} pixels high. The top-left of the screenshot is (0, 0). Return absolute screen pixels in this original image, not coordinates relative to a window, resized image, or a 0–1000 scale. If the target is unclear, do not guess.")
    } else {
        "A screenshot is attached, but its dimensions are unknown; do not guess coordinates.".to_string()
    };
    let prompt = build_prompt(mode, user_text, &hint);
    let reply = rpc(
        vendor_dir,
        &[
            "plan",
            "--model",
            model,
            "--cwd",
            cwd,
            "--prompt",
            &prompt,
            "--image",
            screen_hint,
        ],
    );
    // The SDK may print diagnostic lines before its final JSON object.
    let response = reply.lines().rev().find_map(|line| serde_json::from_str::<serde_json::Value>(line).ok());
    let status = response.as_ref().and_then(|v| v.get("status")).and_then(|v| v.as_str()).unwrap_or("unknown");
    let text = response.as_ref().and_then(|v| v.get("text")).and_then(|v| v.as_str()).filter(|s| !s.is_empty())
        .or_else(|| response.as_ref().and_then(|v| v.get("result")).and_then(|v| v.as_str())).unwrap_or("");
    let commands = commands_from_response(text);
    serde_json::json!({"source":"cursor", "model":model, "status":status, "raw":text, "commands":commands}).to_string()
}

fn commands_from_response(text: &str) -> serde_json::Value {
    let parsed = parse_all(text);
    let commands: serde_json::Value = serde_json::from_str(&parsed).unwrap_or_else(|_| serde_json::json!([]));
    if commands.as_array().is_some_and(|v| v.is_empty()) && !text.trim().is_empty() {
        return serde_json::json!([{ "verb":"say", "args":{"text":text.trim()}, "raw":text.trim(), "index":0, "mutating":false }]);
    }
    commands

}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn microphone_check_is_instant_without_matching_other_requests() {
        assert!(plan_instant("Alô, alô, teste 123").contains("Estou ouvindo"));
        assert!(plan_instant("Alô, teste um dois três").contains("Estou ouvindo"));
        assert!(plan_instant("Alô, abra o navegador").is_empty());
    }
    #[test]
    fn ambiguous_click_does_not_guess_coordinates() {
        assert!(plan_instant("click no botão").is_empty());
    }
    #[test]
    fn explicit_coordinates_are_allowed_without_guessing() {
        assert!(plan_instant("click 120 240").contains("\"x\":120"));
    }
    #[test]
    fn plain_model_answer_is_visible_without_inventing_actions() {
        let commands = commands_from_response("MoonFall");
        assert_eq!(commands[0]["verb"], "say");
        assert_eq!(commands[0]["args"]["text"], "MoonFall");
    }
}
