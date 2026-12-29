//! Freefall-compatible command grammar.

pub fn is_mutating(verb: &str) -> bool {
    matches!(
        verb,
        "click" | "double" | "drag" | "type" | "press" | "hold" | "scroll" | "open"
    )
}

pub fn is_guide_ok(verb: &str) -> bool {
    matches!(
        verb,
        "say"
            | "done"
            | "note"
            | "task"
            | "wait"
            | "inspect"
            | "point"
            | "circle"
            | "arrow"
            | "highlight"
            | "clear"
            | "move"
    )
}

pub fn is_instant(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    t.starts_with("scroll")
        || t.starts_with("click")
        || t.starts_with("type ")
        || t.starts_with("press ")
        || t.starts_with("open ")
        || t == "again"
        || t.starts_with("zoom ")
        || t.starts_with("next tab")
}

fn normalize_verb(raw: &str) -> String {
    let v = raw.to_lowercase();
    match v.as_str() {
        "doubleclick" | "double_click" | "dblclick" => "double".into(),
        "rightclick" | "right_click" => "click".into(),
        "mouse_move" | "hover" => "move".into(),
        "key" | "hotkey" | "keypress" => "press".into(),
        "sleep" => "wait".into(),
        "finish" => "done".into(),
        "write" => "type".into(),
        other => other.into(),
    }
}

fn known_verb(verb: &str) -> bool {
    matches!(
        verb,
        "move"
            | "click"
            | "double"
            | "drag"
            | "scroll"
            | "type"
            | "press"
            | "hold"
            | "release"
            | "wait"
            | "inspect"
            | "say"
            | "done"
            | "task"
            | "note"
            | "point"
            | "focus"
            | "open"
            | "ink"
            | "circle"
            | "arrow"
            | "highlight"
            | "clear"
    )
}

fn clean_line(line: &str) -> String {
    let mut s = line.trim().to_string();
    if s.starts_with("```") {
        return String::new();
    }
    if let Some(rest) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")) {
        s = rest.trim().to_string();
    }
    s
}

fn extract_quoted(s: &str) -> String {
    if let Some(i) = s.find('"') {
        let rest = &s[i + 1..];
        if let Some(j) = rest.find('"') {
            return rest[..j].to_string();
        }
        return rest.to_string();
    }
    if let Some(i) = s.find('\'') {
        let rest = &s[i + 1..];
        if let Some(j) = rest.find('\'') {
            return rest[..j].to_string();
        }
        return rest.to_string();
    }
    String::new()
}

fn jstr(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

pub fn parse_line(line: &str, index: i32) -> String {
    let raw = clean_line(line);
    if raw.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.is_empty() {
        return String::new();
    }
    let verb = normalize_verb(parts[0]);
    if !known_verb(&verb) {
        return String::new();
    }

    let mut args = String::from("{");
    if matches!(verb.as_str(), "click" | "double" | "move" | "point") && parts.len() >= 3 {
        args.push_str(&format!(
            "\"x\":{},\"y\":{}",
            parts[1].replace(',', ""),
            parts[2].replace(',', "")
        ));
        if verb == "click" && parts.len() >= 4 {
            args.push_str(&format!(",\"button\":{}", jstr(parts[3])));
        }
        if verb == "point" {
            let label = extract_quoted(&raw);
            if !label.is_empty() {
                args.push_str(&format!(",\"label\":{}", jstr(&label)));
            }
        }
    } else if verb == "scroll" && parts.len() >= 5 {
        args.push_str(&format!(
            "\"x\":{},\"y\":{},\"dx\":{},\"dy\":{}",
            parts[1].replace(',', ""),
            parts[2].replace(',', ""),
            parts[3].replace(',', ""),
            parts[4].replace(',', "")
        ));
    } else if verb == "drag" && parts.len() >= 5 {
        args.push_str(&format!(
            "\"x1\":{},\"y1\":{},\"x2\":{},\"y2\":{}",
            parts[1].replace(',', ""),
            parts[2].replace(',', ""),
            parts[3].replace(',', ""),
            parts[4].replace(',', "")
        ));
    } else if matches!(verb.as_str(), "type" | "say" | "done" | "note" | "open") {
        let mut text = extract_quoted(&raw);
        if text.is_empty() && parts.len() > 1 {
            text = parts[1..].join(" ");
        }
        args.push_str(&format!("\"text\":{}", jstr(&text)));
    } else if matches!(verb.as_str(), "press" | "hold" | "release") && parts.len() > 1 {
        args.push_str(&format!("\"key\":{}", jstr(&parts[1..].join("+"))));
    } else if verb == "wait" && parts.len() > 1 {
        args.push_str(&format!("\"ms\":{}", parts[1]));
    } else if verb == "circle" && parts.len() >= 4 {
        args.push_str(&format!(
            "\"x\":{},\"y\":{},\"r\":{}",
            parts[1], parts[2], parts[3]
        ));
    } else if verb == "highlight" && parts.len() >= 5 {
        args.push_str(&format!(
            "\"x\":{},\"y\":{},\"w\":{},\"h\":{}",
            parts[1], parts[2], parts[3], parts[4]
        ));
    } else if verb == "arrow" && parts.len() >= 5 {
        args.push_str(&format!(
            "\"x1\":{},\"y1\":{},\"x2\":{},\"y2\":{}",
            parts[1], parts[2], parts[3], parts[4]
        ));
    }
    args.push('}');

    format!(
        "{{\"verb\":{},\"args\":{},\"raw\":{},\"index\":{},\"mutating\":{}}}",
        jstr(&verb),
        args,
        jstr(&raw),
        index,
        if is_mutating(&verb) { "true" } else { "false" }
    )
}

pub fn parse_all(text: &str) -> String {
    let mut out = String::from("[");
    let mut idx = 0;
    let mut first = true;
    for line in text.lines() {
        let cmd = parse_line(line, idx);
        if !cmd.is_empty() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&cmd);
            idx += 1;
        }
    }
    out.push(']');
    out
}
