//! App update check (parity with macOS Updates/AppVersionNumber.swift & UpdateFeed.swift).
//! Checks GitHub's latest release on demand using curl; sends no telemetry or personal data.

use std::process::Command;

pub const CURRENT_VERSION: &str = "0.2.0";
const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/graseeel/Versailles/releases/latest";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_start_matches(['v', 'V']);
        let core = s.split(['-', '+']).next()?;
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next().unwrap_or("0").parse().ok()?;
        let patch = parts.next().unwrap_or("0").parse().ok()?;
        Some(Self { major, minor, patch })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    pub url: String,
}

pub fn parse_release_json(body: &str) -> Option<Release> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let tag = json["tag_name"].as_str()?.trim().to_owned();
    let version = Version::parse(&tag)?;
    let url = json["html_url"]
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .unwrap_or("https://github.com/graseeel/Versailles/releases")
        .to_owned();
    Some(Release { version, tag, url })
}

pub fn is_newer(candidate: Version) -> bool {
    Version::parse(CURRENT_VERSION).is_some_and(|cur| candidate > cur)
}

/// Checks GitHub for a newer release. Returns `Ok(Some(release))` when an update is available,
/// `Ok(None)` when already up to date.
pub fn check_latest() -> Result<Option<Release>, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsSL",
        "--max-time",
        "10",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "User-Agent: Versailles",
        LATEST_RELEASE_URL,
    ]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|_| "Não consegui verificar atualizações agora.".to_owned())?;
    if !out.status.success() {
        return Err("Não consegui verificar atualizações agora.".to_owned());
    }
    let body = String::from_utf8_lossy(&out.stdout);
    let Some(rel) = parse_release_json(&body) else {
        return Ok(None);
    };
    Ok(is_newer(rel.version).then_some(rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_parsing_and_ordering() {
        assert_eq!(Version::parse("v1.2.3"), Some(Version { major: 1, minor: 2, patch: 3 }));
        assert_eq!(Version::parse("0.2.0-beta.1"), Some(Version { major: 0, minor: 2, patch: 0 }));
        assert!(Version::parse("0.3.0").unwrap() > Version::parse("0.2.9").unwrap());
        assert!(is_newer(Version { major: 0, minor: 3, patch: 0 }));
        assert!(!is_newer(Version { major: 0, minor: 2, patch: 0 }));
    }

    #[test]
    fn release_json_parsing() {
        let json = r#"{"tag_name":"v0.4.1","html_url":"https://github.com/graseeel/Versailles/releases/tag/v0.4.1"}"#;
        let rel = parse_release_json(json).expect("release");
        assert_eq!(rel.version, Version { major: 0, minor: 4, patch: 1 });
        assert_eq!(rel.tag, "v0.4.1");
        assert!(rel.url.starts_with("https://github.com/"));
    }
}
