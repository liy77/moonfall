//! Compile-time modular assembly for MoonFall's MocidaUI interface.
//!
//! `ui/versailles.mui` holds the app shell, signals, and window chrome, while
//! each screen and settings tab lives in its own `.mui` file under `ui/screens/`
//! and `ui/tabs/`. `source()` expands every `// @include "..."` directive so the
//! renderer receives a single validated MocidaUI document.

const SHELL: &str = include_str!("../ui/versailles.mui");

const PARTS: &[(&str, &str)] = &[
    ("screens/onboarding_sidebar.mui", include_str!("../ui/screens/onboarding_sidebar.mui")),
    ("screens/settings_sidebar.mui", include_str!("../ui/screens/settings_sidebar.mui")),
    ("screens/onboarding.mui", include_str!("../ui/screens/onboarding.mui")),
    ("screens/pill.mui", include_str!("../ui/screens/pill.mui")),
    ("tabs/tab_00_general.mui", include_str!("../ui/tabs/tab_00_general.mui")),
    ("tabs/tab_01_voice.mui", include_str!("../ui/tabs/tab_01_voice.mui")),
    ("tabs/tab_02_shortcut.mui", include_str!("../ui/tabs/tab_02_shortcut.mui")),
    ("tabs/tab_03_appearance.mui", include_str!("../ui/tabs/tab_03_appearance.mui")),
    ("tabs/tab_04_providers.mui", include_str!("../ui/tabs/tab_04_providers.mui")),
    ("tabs/tab_05_models.mui", include_str!("../ui/tabs/tab_05_models.mui")),
    ("tabs/tab_06_downloads.mui", include_str!("../ui/tabs/tab_06_downloads.mui")),
    ("tabs/tab_07_connections.mui", include_str!("../ui/tabs/tab_07_connections.mui")),
    ("tabs/tab_08_mcp.mui", include_str!("../ui/tabs/tab_08_mcp.mui")),
    ("tabs/tab_09_skills.mui", include_str!("../ui/tabs/tab_09_skills.mui")),
    ("tabs/tab_10_memory.mui", include_str!("../ui/tabs/tab_10_memory.mui")),
    ("tabs/tab_11_safeguards.mui", include_str!("../ui/tabs/tab_11_safeguards.mui")),
    ("tabs/tab_12_privacy.mui", include_str!("../ui/tabs/tab_12_privacy.mui")),
    ("tabs/tab_13_history.mui", include_str!("../ui/tabs/tab_13_history.mui")),
    ("tabs/tab_14_mascot.mui", include_str!("../ui/tabs/tab_14_mascot.mui")),
];

pub fn source() -> String {
    let mut out = SHELL.to_owned();
    for (path, content) in PARTS {
        let marker = format!("// @include \"{path}\"");
        out = out.replace(&marker, content.trim_end_matches('\n'));
    }
    out
}
