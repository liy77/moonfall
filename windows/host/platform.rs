//! Cross-platform OS helpers shared across Windows, macOS, and Linux.

use std::path::PathBuf;
use std::process::Command;

/// Prevents a console window from flashing on Windows; no-op on macOS and Linux.
pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Persistent app data directory:
/// - Windows: `%LOCALAPPDATA%\Versailles`
/// - macOS:   `~/Library/Application Support/Versailles`
/// - Linux:   `$XDG_DATA_HOME/versailles` or `~/.local/share/versailles`
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Versailles")
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Library")
            .join("Application Support")
            .join("Versailles")
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            PathBuf::from(xdg).join("versailles")
        } else {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".local")
                .join("share")
                .join("versailles")
        }
    }
}

/// Opens a URL or file with the OS default handler.
pub fn open_default(target: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        crate::fastpath::launch(target)
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(target).status().is_ok_and(|s| s.success())
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(target).status().is_ok_and(|s| s.success())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_is_non_empty() {
        let dir = data_dir();
        assert!(!dir.as_os_str().is_empty());
    }
}
