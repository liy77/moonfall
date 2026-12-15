//! Safety gate by mode.

use crate::commands::is_guide_ok;

pub fn mode_valid(mode: &str) -> bool {
    matches!(mode, "dry-run" | "guide" | "drive" | "background")
}

fn json_get(obj: &str, key: &str) -> String {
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
        if let Some(j) = body.find('"') {
            return body[..j].to_string();
        }
        return body.to_string();
    }
    if rest.starts_with("true") {
        return "true".into();
    }
    if rest.starts_with("false") {
        return "false".into();
    }
    let end = rest
        .find([',', '}'])
        .unwrap_or(rest.len());
    rest[..end].trim().to_string()
}

pub fn gate(cmd_json: &str, mode: &str) -> String {
    let verb = json_get(cmd_json, "verb");
    let mutating = json_get(cmd_json, "mutating");

    if mode == "dry-run" {
        if mutating == "true"
            || matches!(
                verb.as_str(),
                "move" | "point" | "circle" | "highlight" | "arrow"
            )
        {
            return "{\"action\":\"preview\",\"reason\":\"dry-run shows overlay only\"}".into();
        }
        if matches!(verb.as_str(), "say" | "done" | "note" | "wait") {
            return "{\"action\":\"allow\",\"reason\":\"safe\"}".into();
        }
        return "{\"action\":\"preview\",\"reason\":\"dry-run\"}".into();
    }

    if mode == "guide" {
        if is_guide_ok(&verb) {
            return "{\"action\":\"allow\",\"reason\":\"guide\"}".into();
        }
        return "{\"action\":\"deny\",\"reason\":\"guide never acts\"}".into();
    }

    if mode == "drive" || mode == "background" {
        let text = json_get(cmd_json, "text");
        if matches!(verb.as_str(), "open" | "type")
            && (text.contains("sudo ") || text.contains("rm -rf") || text.contains("format "))
        {
            return "{\"action\":\"confirm\",\"reason\":\"potentially destructive\"}".into();
        }
        return "{\"action\":\"allow\",\"reason\":\"drive\"}".into();
    }

    "{\"action\":\"deny\",\"reason\":\"unknown mode\"}".into()
}
