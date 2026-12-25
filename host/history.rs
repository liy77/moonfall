//! The sites this PC's browsers already know, from their own history, so a short name that is
//! no installed app ("abre o X") opens the site the person visits. Port of
//! Sources/MoonFallMac/System/BrowserHistorySites.swift.
//!
//! - Read only, local only: each history database is opened read-only and immutable (nothing is
//!   ever written to it), and only the address and the visit count are read. Nothing leaves the
//!   PC and nothing is logged.
//! - Histories are found by shape: a Chromium-family `History` file in a profile folder
//!   (`Default`, `Profile N`) and a Firefox-family `places.sqlite` under `Profiles`.
//! - Off by choice: with the switch off no history file is opened and the index in memory is
//!   dropped. Nothing is read before the setup is finished.
//! - The index is built in the background when the app opens and refreshed at most every ten
//!   minutes; a lookup waits only for the very first build, and briefly.

use mui_runtime::native::SignalBridge;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

#[cfg_attr(target_os = "windows", link(name = "winsqlite3"))]
#[cfg_attr(not(target_os = "windows"), link(name = "sqlite3"))]
extern "C" {
    fn sqlite3_open_v2(filename: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(db: *mut c_void) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, len: c_int, stmt: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_bind_int(stmt: *mut c_void, index: c_int, value: c_int) -> c_int;
    fn sqlite3_step(stmt: *mut c_void) -> c_int;
    fn sqlite3_column_text(stmt: *mut c_void, col: c_int) -> *const c_char;
    fn sqlite3_column_int64(stmt: *mut c_void, col: c_int) -> i64;
    fn sqlite3_finalize(stmt: *mut c_void) -> c_int;
}

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_OPEN_READONLY: c_int = 0x1;
const SQLITE_OPEN_URI: c_int = 0x40;

const REFRESH: Duration = Duration::from_secs(600);
const ROWS_PER_HISTORY: c_int = 20_000;
const OFF_FILE: &str = "browser-history-off";

#[derive(Clone)]
struct Site {
    host: String,
    secure: bool,
    visits: i64,
}

#[derive(Default)]
struct State {
    sites: HashMap<String, Site>,
    built_at: Option<Instant>,
    building: bool,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
static ALLOWED: AtomicBool = AtomicBool::new(false);

fn off_marker() -> PathBuf {
    crate::tray::data_dir().join(OFF_FILE)
}

/// The person's choice, kept across launches (on unless they switched it off).
fn chosen() -> bool {
    !off_marker().is_file()
}

fn allowed() -> bool {
    if ALLOWED.load(Ordering::SeqCst) && crate::tray::onboarded() {
        return true;
    }
    if let Ok(mut s) = STATE.lock() {
        s.sites.clear();
        s.built_at = None;
    }
    false
}

/// The name people say for a host: the label before its public suffix ("x.com" → "x",
/// "www.mercadolivre.com.br" → "mercadolivre"). Only a site's own host, with at most "www." or
/// "m." before it.
fn key_for_host(host: &str) -> Option<String> {
    let mut labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) || labels.last()?.parse::<u64>().is_ok() {
        return None;
    }
    if labels.len() >= 3 && matches!(labels[0], "www" | "m") {
        labels.remove(0);
    }
    let last = labels[labels.len() - 1];
    let suffix = if labels.len() >= 3 && last.len() == 2 && labels[labels.len() - 2].len() <= 3 { 2 } else { 1 };
    if labels.len() != suffix + 1 {
        return None;
    }
    let name = labels[0];
    name.chars().all(|c| c.is_alphanumeric() || c == '-').then(|| name.replace('-', ""))
}

fn spoken_key(name: &str) -> Option<String> {
    let key: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    (!key.is_empty()).then_some(key)
}

fn build_index(entries: &[(String, i64)]) -> HashMap<String, Site> {
    let mut hosts: HashMap<String, Site> = HashMap::new();
    for (url, visits) in entries {
        let Some((scheme, rest)) = url.split_once("://") else { continue };
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            continue;
        }
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host = authority.rsplit('@').next().unwrap_or("").split(':').next().unwrap_or("").to_lowercase();
        if key_for_host(&host).is_none() {
            continue;
        }
        let site = hosts.entry(host.clone()).or_insert(Site { host, secure: false, visits: 0 });
        site.visits += (*visits).max(1);
        site.secure |= scheme == "https";
    }
    let mut sites: HashMap<String, Site> = HashMap::new();
    for site in hosts.into_values() {
        let Some(key) = key_for_host(&site.host) else { continue };
        if sites.get(&key).is_some_and(|known| known.visits >= site.visits) {
            continue;
        }
        sites.insert(key, site);
    }
    sites
}

/// Chromium profiles under %LOCALAPPDATA% and %APPDATA% (vendor\[product\][User Data\]profile)
/// and Firefox-family profiles (…\Profiles\<profile>\places.sqlite).
fn locate() -> Vec<PathBuf> {
    fn dirs(path: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(path).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
    }
    fn profile(p: &Path) -> bool {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        name == "Default" || name.starts_with("Profile ") || name.ends_with(" Stable")
    }
    let mut found = Vec::new();
    let profiles_in = |dir: &Path, found: &mut Vec<PathBuf>| {
        for p in dirs(dir) {
            if profile(&p) && p.join("History").is_file() {
                found.push(p.join("History"));
            }
        }
    };
    // Only the shapes browsers use, never a deep walk: vendor\[product\]User Data\<profile>,
    // vendor\<profile> (Opera) and vendor\[product\]Profiles\<profile> (Firefox family).
    for root in ["LOCALAPPDATA", "APPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from) {
        for vendor in dirs(&root) {
            let name = vendor.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if matches!(name.as_str(), "packages" | "temp" | "versailles" | "moonfall" | "crashdumps") {
                continue;
            }
            let places = |dir: &Path, found: &mut Vec<PathBuf>| {
                for p in dirs(&dir.join("Profiles")) {
                    if p.join("places.sqlite").is_file() {
                        found.push(p.join("places.sqlite"));
                    }
                }
            };
            profiles_in(&vendor.join("User Data"), &mut found);
            places(&vendor, &mut found);
            for product in dirs(&vendor) {
                // Opera keeps its profile right under the vendor ("Opera Stable"); other apps that
                // embed a browser use a bare "Default" there, which is not the person's browsing.
                let stable = product.file_name().is_some_and(|n| n.to_string_lossy().ends_with(" Stable"));
                if stable && product.join("History").is_file() {
                    found.push(product.join("History"));
                }
                profiles_in(&product.join("User Data"), &mut found);
                places(&product, &mut found);
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

const QUERIES: [&str; 2] = [
    "SELECT url, visit_count FROM urls WHERE visit_count > 0 ORDER BY visit_count DESC LIMIT ?",
    "SELECT url, visit_count FROM moz_places WHERE visit_count > 0 ORDER BY visit_count DESC LIMIT ?",
];

fn read_db(file: &Path) -> Option<Vec<(String, i64)>> {
    let path = file.to_string_lossy().replace('\\', "/").replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    // `immutable`: no lock is taken and no journal is read, so the running browser is never disturbed.
    let uri = CString::new(format!("file:///{path}?immutable=1")).ok()?;
    let mut db = std::ptr::null_mut();
    unsafe {
        if sqlite3_open_v2(uri.as_ptr(), &mut db, SQLITE_OPEN_READONLY | SQLITE_OPEN_URI, std::ptr::null()) != SQLITE_OK {
            sqlite3_close_v2(db);
            return None;
        }
        let mut result = None;
        for query in QUERIES {
            let sql = CString::new(query).ok()?;
            let mut stmt = std::ptr::null_mut();
            if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) != SQLITE_OK {
                sqlite3_finalize(stmt);
                continue;
            }
            sqlite3_bind_int(stmt, 1, ROWS_PER_HISTORY);
            let mut rows = Vec::new();
            while sqlite3_step(stmt) == SQLITE_ROW {
                let text = sqlite3_column_text(stmt, 0);
                if text.is_null() {
                    continue;
                }
                rows.push((CStr::from_ptr(text).to_string_lossy().into_owned(), sqlite3_column_int64(stmt, 1)));
            }
            sqlite3_finalize(stmt);
            result = Some(rows);
            break;
        }
        sqlite3_close_v2(db);
        result
    }
}

/// Reads one history; when the browser holds the file so it cannot be opened, a private copy
/// in the temp folder is read and deleted at once.
fn visits(file: &Path) -> Vec<(String, i64)> {
    if let Some(rows) = read_db(file) {
        if !rows.is_empty() {
            return rows;
        }
    }
    let copy = std::env::temp_dir().join(format!("moonfall-h-{}.db", std::process::id()));
    let rows = std::fs::copy(file, &copy).ok().and_then(|_| read_db(&copy)).unwrap_or_default();
    let _ = std::fs::remove_file(&copy);
    rows
}

fn rebuild() {
    let mut entries = Vec::new();
    if allowed() {
        for file in locate() {
            if !ALLOWED.load(Ordering::SeqCst) {
                break;
            }
            entries.extend(visits(&file));
        }
    }
    let sites = if allowed() { build_index(&entries) } else { HashMap::new() };
    if let Ok(mut s) = STATE.lock() {
        s.built_at = (!sites.is_empty() || ALLOWED.load(Ordering::SeqCst)).then(Instant::now);
        s.sites = sites;
        s.building = false;
    }
}

/// Starts a rebuild in the background when the index is missing or older than ten minutes.
pub fn refresh_if_stale() {
    if !allowed() {
        return;
    }
    let start = STATE.lock().is_ok_and(|mut s| {
        if s.building || s.built_at.is_some_and(|t| t.elapsed() < REFRESH) {
            return false;
        }
        s.building = true;
        true
    });
    if start {
        let _ = std::thread::Builder::new().name("moonfall-history".into()).spawn(rebuild);
    }
}

/// The home page of the site the histories know by `name` ("x", "mercado livre"), or None.
/// Only the very first build is waited for, 600 ms at most.
pub fn site(name: &str) -> Option<String> {
    if !allowed() {
        return None;
    }
    let key = spoken_key(name)?;
    let end = Instant::now() + Duration::from_millis(600);
    loop {
        let (found, first_pending) = match STATE.lock() {
            Ok(s) => (s.sites.get(&key).cloned(), s.building && s.built_at.is_none()),
            Err(_) => return None,
        };
        if let Some(site) = found {
            return Some(format!("{}://{}", if site.secure { "https" } else { "http" }, site.host));
        }
        if !first_pending || Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Bridges the "Usar o histórico do navegador" switch.
#[derive(Default)]
pub struct HistoryHost {
    initialized: bool,
    shown: i32,
}

impl HistoryHost {
    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            let on = chosen();
            ALLOWED.store(on, Ordering::SeqCst);
            self.shown = i32::from(on);
            b.set_i32("browserHistory", self.shown);
            refresh_if_stale();
            return;
        }
        let value = b.get_i32("browserHistory");
        if value == self.shown {
            return;
        }
        self.shown = value;
        let on = value == 1;
        ALLOWED.store(on, Ordering::SeqCst);
        let marker = off_marker();
        if on {
            let _ = std::fs::remove_file(&marker);
            refresh_if_stale();
        } else {
            if let Some(dir) = marker.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&marker, b"1");
            allowed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoken_names_map_to_hosts() {
        assert_eq!(key_for_host("x.com").as_deref(), Some("x"));
        assert_eq!(key_for_host("www.mercadolivre.com.br").as_deref(), Some("mercadolivre"));
        assert_eq!(key_for_host("m.youtube.com").as_deref(), Some("youtube"));
        assert_eq!(key_for_host("mail.google.com"), None);
        assert_eq!(key_for_host("192.168.0.1"), None);
        let index = build_index(&[
            ("https://www.mercadolivre.com.br/ofertas".into(), 9),
            ("http://mercadolivre.com.br/".into(), 2),
            ("https://x.com/home".into(), 40),
            ("javascript:alert(1)".into(), 99),
        ]);
        assert_eq!(index.get("mercadolivre").map(|s| s.host.as_str()), Some("www.mercadolivre.com.br"));
        assert_eq!(spoken_key("Mercado Livre").as_deref(), Some("mercadolivre"));
        assert!(index.get("x").is_some_and(|s| s.secure));
    }

    /// Reads this PC's histories and prints only counts.
    #[test]
    #[ignore]
    fn reads_local_histories() {
        let t = Instant::now();
        let files = locate();
        println!("locate {:?}", t.elapsed());
        let mut rows = Vec::new();
        for f in &files {
            let t = Instant::now();
            let direct = read_db(f).map(|r| r.len());
            let d1 = t.elapsed();
            let v = visits(f);
            println!("file direct={direct:?} in {d1:?}, visits={} in {:?}", v.len(), t.elapsed() - d1);
            rows.extend(v);
        }
        let sites = build_index(&rows);
        println!("histories={} rows={} sites={}", files.len(), rows.len(), sites.len());
        assert!(!files.is_empty());
    }
}
