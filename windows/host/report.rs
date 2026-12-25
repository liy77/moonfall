//! Redacted local failure report (parity with macOS FailureReporting/).
//! Never includes speech, screen text, keystrokes, passwords, cards, CPF, or API keys.

use crate::safety;

/// Produces a strictly redacted diagnostic summary safe to share when reporting a bug.
pub fn redact_line(line: &str) -> String {
    let mut s = safety::redact(line);
    // Strip Windows/Unix user home directory names from paths.
    for prefix in [r"C:\Users\", "/Users/", "/home/"] {
        let mut search_from = 0;
        while let Some(rel) = s[search_from..].find(prefix) {
            let idx = search_from + rel;
            let after = idx + prefix.len();
            let rest = &s[after..];
            let sep = rest.find(['\\', '/']).unwrap_or(rest.len());
            if sep == 0 {
                search_from = after;
                continue;
            }
            s.replace_range(after..after + sep, "<user>");
            search_from = after + "<user>".len();
        }
    }
    s
}

/// Builds a compact, redacted failure report containing only OS, version, and redacted error lines.
pub fn build_report(error_lines: &[&str]) -> String {
    let mut out = String::new();
    out.push_str(&format!("Versailles {}\n", crate::updates::CURRENT_VERSION));
    out.push_str(&format!("OS: {} ({})\n", std::env::consts::OS, std::env::consts::ARCH));
    out.push_str("Notes:\n");
    for line in error_lines.iter().take(20) {
        let clean = redact_line(line);
        if !clean.trim().is_empty() {
            out.push_str("- ");
            out.push_str(clean.trim());
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_paths_and_secrets() {
        let line = r"failed at C:\Users\alice\AppData\Local\Versailles with key sk-1234567890abcdef123456";
        let clean = redact_line(line);
        assert!(!clean.contains("alice"));
        assert!(!clean.contains("sk-1234567890abcdef123456"));
        assert!(clean.contains(r"C:\Users\<user>\"));
    }

    #[test]
    fn builds_compact_report() {
        let rep = build_report(&["composition failed on /Users/bob/app"]);
        assert!(rep.contains("Versailles "));
        assert!(rep.contains("/Users/<user>/app"));
        assert!(!rep.contains("bob"));
    }
}
