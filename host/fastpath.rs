//! FastPath for the command pill: "abre <app>" opens an app without any provider, like the
//! macOS FastPath. Requests that need the planner are not handled here yet.
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(hwnd: isize, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
}

#[cfg(target_os = "windows")]
#[link(name = "shlwapi")]
extern "system" {
    fn AssocQueryStringW(flags: u32, kind: u32, assoc: *const u16, extra: *const u16, out: *mut u16, len: *mut u32) -> i32;
}

pub enum Outcome {
    Opened(String),
    NotFound(String),
    Refused(&'static str),
    /// Done by itself, with what to show (and read aloud).
    Done(String),
    Unsupported,
}

const SW_SHOWNORMAL: i32 = 1;

/// Never loosened: requests about secrets are refused before anything runs.
fn touches_secrets(text: &str) -> bool {
    const WORDS: [&str; 12] = [
        "senha", "password", "cartão", "cartao", "credit card", "cvv", "cpf", "conta bancária",
        "conta bancaria", "agência", "pix", "token",
    ];
    WORDS.iter().any(|w| text.contains(w))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(target_os = "windows")]
pub(crate) fn launch(target: &str) -> bool {
    let (op, file) = (wide("open"), wide(target));
    unsafe { ShellExecuteW(0, op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) > 32 }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn launch(target: &str) -> bool {
    crate::platform::open_default(target)
}

/// What Windows answers for a protocol's "open" verb: 2 is the program, 4 its display name.
#[cfg(target_os = "windows")]
pub(crate) fn protocol_handler(protocol: &str, kind: u32) -> Option<String> {
    const ASSOCF_IS_PROTOCOL: u32 = 0x1000;
    let assoc = wide(protocol);
    let verb = wide("open");
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let hr = unsafe { AssocQueryStringW(ASSOCF_IS_PROTOCOL, kind, assoc.as_ptr(), verb.as_ptr(), buf.as_mut_ptr(), &mut len) };
    if hr != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_owned();
    (!s.is_empty()).then_some(s)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn protocol_handler(_protocol: &str, _kind: u32) -> Option<String> {
    None
}

/// Every way people say "the browser"; it always means the default one, never a guess.
const BROWSER: [&str; 12] = [
    "navegador", "navegador padrão", "navegador padrao", "navegador de internet", "navegador web", "browser",
    "web browser", "default browser", "internet", "o navegador", "browser padrão", "navegador da internet",
];

/// The browser Windows opens http links with, by its name and program.
fn default_browser() -> Option<(String, String)> {
    let exe = protocol_handler("http", 2)?;
    let name = protocol_handler("http", 4).unwrap_or_else(|| {
        Path::new(&exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Navegador".into())
    });
    Some((name, exe))
}

/// Words a person says before an app that are not part of its name ("meu navegador").
const POSSESSIVES: [&str; 12] = ["o meu ", "a minha ", "meu ", "minha ", "seu ", "sua ", "my ", "your ", "the ", "o ", "a ", "teu "];

/// Short words speech recognition often leaves at the end ("abre o navegador aí").
const TRAILING_NOISE: [&str; 14] = ["ai", "aí", "ta", "tá", "né", "ne", "ok", "já", "ja", "agora", "aqui", "logo", "now", "pls"];

fn without_possessive(name: &str) -> &str {
    let mut name = name.trim();
    loop {
        match POSSESSIVES.iter().find_map(|p| name.strip_prefix(p)) {
            Some(rest) => name = rest.trim_start(),
            None => return name,
        }
    }
}

/// The program to start for a name, with what to show: the default browser, a Windows app, or
/// a Start menu shortcut. `None` when nothing matches.
fn resolve(name: &str) -> Option<(String, String)> {
    if BROWSER.contains(&name) {
        if let Some(found) = default_browser() {
            return Some(found);
        }
        return Some(("Microsoft Edge".into(), "microsoft-edge:".into()));
    }
    if let Some((display, target)) = builtin(name) {
        return Some((display.into(), target.into()));
    }
    find_installed(name).map(|(display, path)| (display, path.to_string_lossy().into_owned()))
}

/// Resolves a spoken app name: without possessives, and again without a trailing filler word.
fn resolve_spoken(name: &str) -> Option<(String, String)> {
    let name = without_possessive(name);
    if name.is_empty() {
        return None;
    }
    if let Some(found) = resolve(name) {
        return Some(found);
    }
    let (head, last) = name.rsplit_once(' ')?;
    if TRAILING_NOISE.contains(&last) || last.chars().count() <= 1 {
        return resolve(without_possessive(head));
    }
    None
}

/// Windows' own apps, by the names people say in pt-BR and English.
fn builtin(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "calculadora" | "calculator" | "calc" => ("Calculadora", "calc.exe"),
        "bloco de notas" | "notepad" | "notas" => ("Bloco de Notas", "notepad.exe"),
        "paint" => ("Paint", "mspaint.exe"),
        "explorador de arquivos" | "explorador" | "arquivos" | "file explorer" | "explorer" => {
            ("Explorador de Arquivos", "explorer.exe")
        }
        "configurações" | "configuracoes" | "configurações do windows" | "settings" => {
            ("Configurações", "ms-settings:")
        }
        "terminal" | "prompt de comando" => ("Terminal", "wt.exe"),
        "edge" | "microsoft edge" => ("Microsoft Edge", "microsoft-edge:"),
        "gerenciador de tarefas" | "task manager" => ("Gerenciador de Tarefas", "taskmgr.exe"),
        _ => return None,
    })
}

fn start_menu_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(p) = std::env::var_os("ProgramData") {
        dirs.push(PathBuf::from(p).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(p) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(p).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    dirs
}

fn shortcuts(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                shortcuts(&path, depth - 1, out);
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            out.push(path);
        }
    }
}

/// Best Start menu match: same name, then a name that starts with it, then one with it as whole
/// words ("code" finds "Visual Studio Code", "dia" never finds "Windows Media Player").
fn find_installed(name: &str) -> Option<(String, PathBuf)> {
    let mut all = Vec::new();
    for dir in start_menu_dirs() {
        shortcuts(&dir, 3, &mut all);
    }
    let stem = |p: &PathBuf| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // Shortcuts nobody means by a short name: these open only when asked for by their own words.
    const ONLY_BY_NAME: [&str; 9] =
        ["media player", "command prompt for vs", "native tools", "cross tools", "readme", "documentation", "website", "manual", "release notes"];
    let skip = |lower: &str| {
        lower.contains("uninstall")
            || lower.contains("desinstalar")
            || ONLY_BY_NAME.iter().any(|w| lower.contains(w) && !name.contains(w))
    };
    let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let wanted = words(name);
    if wanted.chars().count() < 2 {
        return None;
    }
    for rank in 0..3 {
        for p in &all {
            let display = stem(p);
            let lower = display.to_lowercase();
            if skip(&lower) {
                continue;
            }
            let spoken = words(&lower);
            let hit = match rank {
                0 => lower == name || spoken == wanted,
                1 => wanted.chars().count() >= 3 && (spoken.starts_with(&format!("{wanted} ")) || spoken == wanted),
                _ => wanted.chars().count() >= 4 && format!(" {spoken} ").contains(&format!(" {wanted} ")),
            };
            if hit {
                return Some((display, p.clone()));
            }
        }
    }
    None
}

fn app_name(text: &str) -> Option<String> {
    let mut t = text.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    for polite in ["por favor", "de favor", "de favore", "please"] {
        if let Some(s) = t.strip_suffix(polite) {
            t = s.trim_end_matches([' ', ',']).to_owned();
        }
        if let Some(s) = t.strip_prefix(polite) {
            t = s.trim_start_matches([' ', ',']).to_owned();
        }
    }
    let t = t.replace(',', "");
    let rest = ["abre pra mim ", "abra pra mim ", "abre ", "abrir ", "abra ", "inicia ", "iniciar ", "open ", "launch ", "start "]
        .iter()
        .find_map(|p| t.strip_prefix(p))?;
    let rest = ["o ", "a ", "os ", "as ", "the ", "app ", "o app ", "aplicativo "]
        .iter()
        .find_map(|p| rest.strip_prefix(p))
        .unwrap_or(rest)
        .trim();
    (!rest.is_empty()).then(|| rest.to_owned())
}

/// The site in "<site> no meu navegador" / "<site> in my browser" (the name is already lowercase),
/// or None when the request names no site or names the browser itself.
fn site_in_browser(name: &str) -> Option<&str> {
    // Speech recognition writes "no", "do", "na"... interchangeably here ("o X do meu navegador").
    const PREPOSITIONS: [&str; 13] =
        [" no ", " do ", " na ", " da ", " em ", " pelo ", " pela ", " com o ", " com ", " in ", " on ", " with ", " using "];
    PREPOSITIONS.iter().find_map(|p| {
        let at = name.rfind(p)?;
        let (site, rest) = (name[..at].trim(), &name[at + p.len()..]);
        let ok = BROWSER.contains(&without_possessive(rest)) && !site.is_empty() && !BROWSER.contains(&site);
        ok.then_some(site)
    })
}

/// Extracts the app name from a "fecha <app>" / "close <app>" request.
fn close_app_name(lower: &str) -> Option<String> {
    let t = lower.trim().trim_end_matches(['.', '!', '?']).trim();
    const VERBS: [&str; 9] = [
        "fecha ", "feche ", "fechar ", "encerra ", "encerre ", "encerrar ", "close ", "quit ", "exit ",
    ];
    let rest = VERBS.iter().find_map(|v| t.strip_prefix(v))?.trim();
    // "fecha essa aba" / "close tab" belongs to the planner, not app closing.
    if ["aba", "tab", "janela", "window", "isso", "this"].iter().any(|w| rest == *w || rest.ends_with(&format!(" {w}"))) {
        return None;
    }
    let mut name = without_possessive(rest).trim().to_owned();
    while let Some(last) = name.split_whitespace().last() {
        if TRAILING_NOISE.contains(&last) {
            name = name[..name.len() - last.len()].trim_end().to_owned();
        } else {
            break;
        }
    }
    (!name.is_empty() && name.split_whitespace().count() <= 4).then_some(name)
}

/// Gracefully asks an app to close (never force-killing unsaved work).
fn close_target(display: &str, target: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        let exe = Path::new(target).file_name().and_then(|s| s.to_str()).unwrap_or(target);
        if !exe.to_ascii_lowercase().ends_with(".exe") {
            return false;
        }
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        use std::os::windows::process::CommandExt;
        std::process::Command::new("taskkill")
            .args(["/IM", exe])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!("tell application \"{}\" to quit", display.replace('"', ""));
        std::process::Command::new("osascript").args(["-e", &script]).status().is_ok_and(|s| s.success())
    }
    #[cfg(target_os = "linux")]
    {
        let _ = display;
        let bin = Path::new(target).file_name().and_then(|s| s.to_str()).unwrap_or(target);
        std::process::Command::new("pkill").args(["-TERM", "-x", bin]).status().is_ok_and(|s| s.success())
    }
}

pub fn open_url(url: &str) -> bool {
    launch(url)
}

/// Opens an app by the name a person or the planner says; returns its display name.
pub fn open_app(name: &str) -> Option<String> {
    let name = name.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    let (display, target) = resolve_spoken(&name)?;
    if launch(&target) {
        crate::tray::set_app_icon(&target);
        Some(display)
    } else {
        None
    }
}

/// Only a plain "abre X" for an app that exists is handled here; anything else (more steps,
/// a site, an app it can't find) goes to the planner, like the macOS FastPath.
pub fn run(text: &str) -> Outcome {
    let lower = text.to_lowercase();
    if touches_secrets(&lower) {
        return Outcome::Refused("Senhas, cartões e CPF eu não toco.");
    }
    if let Some(done) = actions::run(text) {
        return done;
    }
    if let Some(name) = close_app_name(&lower) {
        if let Some((display, target)) = resolve_spoken(&name) {
            return if close_target(&display, &target) {
                Outcome::Done(format!("{} {display}.", crate::i18n::tr("Fechei")))
            } else {
                Outcome::NotFound(display)
            };
        }
    }
    let Some(name) = app_name(&lower) else {
        return Outcome::Unsupported;
    };
    // "abre o X no meu navegador": a site, in the default browser. Handled here, never by the planner.
    if let Some(site) = site_in_browser(&name) {
        if let Some(url) = crate::history::site(without_possessive(site)) {
            if open_url(&url) {
                let host = url.split("://").nth(1).unwrap_or(&url).trim_start_matches("www.").to_owned();
                return Outcome::Opened(host);
            }
        }
        return Outcome::NotFound(site.to_owned());
    }
    let compound = [" e ", " and ", " então ", " depois ", " no ", " na ", " com ", " para ", " pra "]
        .iter()
        .any(|w| format!(" {name} ").contains(w));
    if compound || name.split_whitespace().count() > 4 {
        return Outcome::Unsupported;
    }
    if let Some((display, target)) = resolve_spoken(&name) {
        if launch(&target) {
            crate::tray::set_app_icon(&target);
            return Outcome::Opened(display);
        }
        return Outcome::NotFound(display);
    }
    // A name that is no app: the site this PC's browsers visit by that name, as on macOS.
    if let Some(url) = crate::history::site(without_possessive(&name)) {
        if open_url(&url) {
            let host = url.split("://").nth(1).unwrap_or(&url).trim_start_matches("www.").to_owned();
            return Outcome::Opened(host);
        }
    }
    Outcome::Unsupported
}

/// Specialized actions that need no provider and send no keys: the system's media controls,
/// the speakers' volume, a search on a known site, the time and the date, and pages of
/// Configurações. Anything with more to it goes to the planner.
mod actions {
    use super::{launch, Outcome};
    use crate::i18n::tr;

    #[derive(Debug, PartialEq, Clone, Copy)]
    pub(super) enum Media {
        Play,
        Pause,
        Next,
        Previous,
    }

    #[derive(Debug, PartialEq, Clone, Copy)]
    pub(super) enum Volume {
        Up,
        Down,
        Mute,
        Unmute,
        Set(u32),
    }

    #[derive(Debug, PartialEq)]
    pub(super) enum Action {
        Media(Media),
        Volume(Volume),
        Search { site: &'static str, url: String },
        Time,
        Date,
        Settings(&'static str, &'static str),
        Reply(&'static str),
        Lock,
        Screenshot,
        Calculate(f64),
    }

    /// The request without courtesy, final punctuation, accents or capitals.
    fn plain(text: &str) -> String {
        let mut t = crate::safety::fold(text).trim().trim_end_matches(['.', '!', '?']).replace(',', " ");
        for polite in ["por favor", "please", "pra mim", "para mim", "for me"] {
            t = t.replace(polite, " ");
        }
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Words that only point at what plays ("a música", "the song").
    const MEDIA_NOUNS: [&str; 16] =
        ["a", "o", "essa", "esse", "isso", "musica", "video", "faixa", "cancao", "som", "the", "this", "song", "music", "track", "it"];

    fn media(words: &[&str]) -> Option<Media> {
        let (verb, rest) = words.split_first()?;
        let mut rest: Vec<&str> = rest.to_vec();
        // "volta a tocar", "continua tocando".
        if let Some(i) = rest.iter().position(|w| ["tocar", "tocando", "playing"].contains(w)) {
            if matches!(*verb, "volta" | "continua" | "keep" | "start") {
                rest.remove(i);
                return rest.iter().all(|w| MEDIA_NOUNS.contains(w)).then_some(Media::Play);
            }
        }
        if !rest.iter().all(|w| MEDIA_NOUNS.contains(w)) {
            return None;
        }
        let has_noun = rest.iter().any(|w| ["musica", "video", "faixa", "song", "track", "music"].contains(w));
        match *verb {
            "pausa" | "pausar" | "pause" => Some(Media::Pause),
            "para" | "parar" | "stop" if has_noun => Some(Media::Pause),
            "despausa" | "despausar" | "continua" | "retoma" | "resume" | "unpause" | "play" => Some(Media::Play),
            "toca" | "tocar" if rest.is_empty() || has_noun && rest.len() <= 2 => Some(Media::Play),
            "proxima" | "proximo" | "pula" | "pular" | "avanca" | "next" | "skip" => Some(Media::Next),
            "anterior" | "previous" => Some(Media::Previous),
            "volta" | "voltar" if has_noun => Some(Media::Previous),
            _ => None,
        }
    }

    fn number(word: &str) -> Option<u32> {
        let w = word.trim_end_matches('%');
        if let Ok(n) = w.parse::<u32>() {
            return (n <= 100).then_some(n);
        }
        const NAMES: [(&str, u32); 14] = [
            ("zero", 0), ("dez", 10), ("vinte", 20), ("trinta", 30), ("quarenta", 40), ("cinquenta", 50), ("sessenta", 60), ("setenta", 70),
            ("oitenta", 80), ("noventa", 90), ("cem", 100), ("ten", 10), ("fifty", 50), ("hundred", 100),
        ];
        NAMES.iter().find(|(n, _)| *n == w).map(|(_, v)| *v)
    }

    fn volume(words: &[&str]) -> Option<Volume> {
        let joined = words.join(" ");
        if ["muta", "mutar", "mute", "silencia", "silenciar"].contains(&joined.as_str())
            || ["tira o som", "desliga o som", "mute the sound", "muta o som", "silencia o som", "mute the volume"].contains(&joined.as_str())
        {
            return Some(Volume::Mute);
        }
        if ["desmuta", "desmutar", "unmute", "ativa o som", "liga o som", "volta o som", "unmute the sound"].contains(&joined.as_str()) {
            return Some(Volume::Unmute);
        }
        if !words.iter().any(|w| *w == "volume" || *w == "som") {
            return None;
        }
        if words.len() > 7 {
            return None;
        }
        if let Some(n) = words.iter().rev().find_map(|w| number(w)) {
            return Some(Volume::Set(n));
        }
        let first = words[0];
        if ["aumenta", "aumentar", "sobe", "subir", "mais", "turn"].contains(&first) && !joined.contains("down") {
            return Some(Volume::Up);
        }
        if ["abaixa", "abaixar", "diminui", "diminuir", "baixa", "baixar", "menos", "lower"].contains(&first) {
            return Some(Volume::Down);
        }
        match joined.as_str() {
            "volume up" | "volume mais alto" | "turn up the volume" | "turn the volume up" => Some(Volume::Up),
            "volume down" | "volume mais baixo" | "turn down the volume" | "turn the volume down" => Some(Volume::Down),
            _ => None,
        }
    }

    /// Sites a search may be asked on, and the address that searches them.
    const SITES: [(&str, &str, &str); 12] = [
        ("youtube", "YouTube", "https://www.youtube.com/results?search_query="),
        ("google", "Google", "https://www.google.com/search?q="),
        ("wikipedia", "Wikipédia", "https://pt.wikipedia.org/w/index.php?search="),
        ("amazon", "Amazon", "https://www.amazon.com.br/s?k="),
        ("mercado livre", "Mercado Livre", "https://lista.mercadolivre.com.br/"),
        ("github", "GitHub", "https://github.com/search?q="),
        ("google maps", "Google Maps", "https://www.google.com/maps/search/"),
        ("maps", "Google Maps", "https://www.google.com/maps/search/"),
        ("mapa", "Google Maps", "https://www.google.com/maps/search/"),
        ("spotify", "Spotify", "https://open.spotify.com/search/"),
        ("bing", "Bing", "https://www.bing.com/search?q="),
        ("google imagens", "Google Imagens", "https://www.google.com/search?tbm=isch&q="),
    ];

    fn encode(query: &str) -> String {
        let mut out = String::new();
        for b in query.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    }

    fn search(text: &str) -> Option<Action> {
        // The query keeps its accents: only capitals and courtesy go.
        let mut t = text.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
        for polite in ["por favor", "please", "pra mim", "para mim"] {
            t = t.replace(polite, " ");
        }
        let t = t.replace(',', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        const VERBS: [&str; 14] = [
            "pesquisa por ", "pesquisa ", "pesquise ", "pesquisar ", "procura por ", "procura ", "procure ", "busca ", "busque ", "buscar ",
            "search for ", "search ", "look up ", "google ",
        ];
        let rest = VERBS.iter().find_map(|v| t.strip_prefix(v))?;
        // "pesquisa voos e compra o mais barato" has more steps: the planner's.
        let more = [" e ", " and ", " depois ", " then "].iter().any(|joint| {
            rest.split(joint).skip(1).any(|part| {
                part.split_whitespace().next().is_some_and(|w| crate::wake::called::imperatives().contains(&crate::safety::fold(w)))
            })
        });
        if more {
            return None;
        }
        let english = crate::i18n::current() > 1;
        for (key, label, base) in SITES.iter().rev() {
            for joint in [" no ", " na ", " on ", " in ", " em "] {
                let tail = format!("{joint}{key}");
                if let Some(query) = rest.strip_suffix(tail.as_str()) {
                    let query = query.trim();
                    if query.is_empty() {
                        return None;
                    }
                    let base = if *key == "wikipedia" && english { "https://en.wikipedia.org/w/index.php?search=" } else { base };
                    return Some(Action::Search { site: label, url: format!("{base}{}", encode(query)) });
                }
            }
        }
        // Without a site, the web: but "procura o arquivo X" is about this PC, for the planner.
        let pc_words = ["arquivo", "pasta", "file", "folder", "documento", "e-mail", "email", "na tela", "aqui"];
        if pc_words.iter().any(|w| rest.contains(w)) || rest.split_whitespace().count() > 10 {
            return None;
        }
        Some(Action::Search { site: "Google", url: format!("https://www.google.com/search?q={}", encode(rest.trim())) })
    }

    /// Configurações pages people ask for by name.
    const PAGES: [(&[&str], &str, &str); 16] = [
        (&["wifi", "wi-fi", "rede", "redes", "network", "internet"], "ms-settings:network-wifi", "Wi-Fi"),
        (&["bluetooth"], "ms-settings:bluetooth", "Bluetooth"),
        (&["som", "audio", "sound", "alto-falante", "fone"], "ms-settings:sound", "Som"),
        (&["tela", "monitor", "display", "brilho", "resolucao", "brightness"], "ms-settings:display", "Tela"),
        (&["bateria", "energia", "battery", "power"], "ms-settings:batterysaver", "Bateria"),
        (&["notificacoes", "notificacao", "notifications"], "ms-settings:notifications", "Notificações"),
        (&["atualizacao", "atualizacoes", "update", "updates"], "ms-settings:windowsupdate", "Windows Update"),
        (&["microfone", "microphone"], "ms-settings:privacy-microphone", "Microfone"),
        (&["privacidade", "privacy"], "ms-settings:privacy", "Privacidade"),
        (&["papel", "fundo", "wallpaper", "background"], "ms-settings:personalization-background", "Plano de fundo"),
        (&["mouse"], "ms-settings:mousetouchpad", "Mouse"),
        (&["teclado", "keyboard"], "ms-settings:typing", "Teclado"),
        (&["idioma", "language"], "ms-settings:regionlanguage", "Idioma"),
        (&["data", "hora", "relogio", "time", "date"], "ms-settings:dateandtime", "Data e hora"),
        (&["aplicativos", "apps", "programas"], "ms-settings:appsfeatures", "Aplicativos"),
        (&["armazenamento", "disco", "storage"], "ms-settings:storagesense", "Armazenamento"),
    ];

    fn settings(words: &[&str]) -> Option<Action> {
        let asks = words.iter().any(|w| w.starts_with("configurac") || *w == "ajustes" || *w == "settings");
        let opens = matches!(words.first(), Some(&("abre" | "abra" | "abrir" | "open" | "mostra" | "show" | "vai" | "go")))
            || words.first().is_some_and(|w| w.starts_with("configurac") || *w == "settings");
        if !asks || !opens || words.len() > 7 {
            return None;
        }
        PAGES.iter().find(|(keys, _, _)| words.iter().any(|w| keys.contains(w))).map(|(_, uri, label)| Action::Settings(uri, label))
    }

    /// Greetings and thanks: answered here, without a round trip to a model.
    fn small_talk(joined: &str) -> Option<&'static str> {
        const HELLO: &[&str] =
            &["oi", "ola", "oie", "oi versailles", "ola versailles", "oi moonfall", "ola moonfall", "e ai", "bom dia", "boa tarde", "boa noite", "hello", "hi", "hey", "hi there", "good morning"];
        const THANKS: &[&str] = &[
            "obrigado", "obrigada", "muito obrigado", "muito obrigada", "brigado", "brigada", "valeu", "obrigado versailles", "obrigada versailles",
            "obrigado moonfall", "obrigada moonfall", "valeu moonfall", "thanks", "thank you", "thanks a lot", "thank you so much",
        ];
        if HELLO.contains(&joined) {
            Some("Oi! Em que posso ajudar?")
        } else if THANKS.contains(&joined) {
            Some("De nada!")
        } else {
            None
        }
    }

    fn lock(words: &[&str]) -> bool {
        let verb = matches!(words.first(), Some(&("bloqueia" | "bloqueie" | "bloquear" | "trava" | "trave" | "travar" | "lock")));
        let thing = words.iter().any(|w| ["computador", "pc", "tela", "notebook", "windows", "computer", "screen"].contains(w));
        verb && thing && words.len() <= 4
    }

    fn screenshot(joined: &str) -> bool {
        const ASKS: &[&str] = &[
            "tira um print", "tire um print", "tira print", "tirar um print", "faz um print", "faca um print", "print da tela", "tira um print da tela",
            "tire um print da tela", "captura de tela", "faz uma captura de tela", "faca uma captura de tela", "captura a tela", "capture a tela",
            "take a screenshot", "screenshot", "take a screen shot",
        ];
        ASKS.contains(&joined)
    }

    /// "quanto é 12 vezes 8": two numbers and one operation, nothing else.
    fn calculate(words: &[&str]) -> Option<f64> {
        const LEADS: &[&[&str]] = &[&["quanto", "e"], &["quanto", "da"], &["quanto", "que", "e"], &["calcula"], &["calcule"], &["what", "is"], &["whats"], &["how", "much", "is"]];
        let rest = LEADS.iter().find_map(|lead| words.strip_prefix(*lead))?;
        let value = |w: &str| w.parse::<f64>().ok().filter(|v| v.is_finite()).or_else(|| number(w).map(f64::from));
        let (a, op, b) = match rest {
            [a, op, b] => (value(a)?, *op, value(b)?),
            [a, "dividido", "por", b] | [a, "divided", "by", b] => (value(a)?, "/", value(b)?),
            [a, "multiplicado", "por", b] | [a, "multiplied", "by", b] => (value(a)?, "x", value(b)?),
            _ => return None,
        };
        let result = match op {
            "mais" | "+" | "plus" => a + b,
            "menos" | "-" | "minus" => a - b,
            "vezes" | "x" | "*" | "times" => a * b,
            "/" | "sobre" | "over" if b != 0.0 => a / b,
            _ => return None,
        };
        Some(result)
    }

    fn number_text(v: f64) -> String {
        let mut s = format!("{:.4}", v);
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        if s == "-0" {
            s = "0".into();
        }
        if crate::i18n::current() <= 1 { s.replace('.', ",") } else { s }
    }

    #[cfg(target_os = "windows")]
    #[link(name = "user32")]
    extern "system" {
        fn LockWorkStation() -> i32;
    }

    #[cfg(not(target_os = "windows"))]
    unsafe fn LockWorkStation() -> i32 {
        0
    }

    pub(super) fn parse(text: &str) -> Option<Action> {
        let plain = plain(text);
        let words: Vec<&str> = plain.split_whitespace().collect();
        if words.is_empty() {
            return None;
        }
        let joined = words.join(" ");
        if ["que horas sao", "que hora e", "que horas e", "horas", "what time is it", "whats the time", "what's the time", "me diz as horas"]
            .contains(&joined.as_str())
        {
            return Some(Action::Time);
        }
        if ["que dia e hoje", "qual a data de hoje", "qual e a data de hoje", "que dia e", "what day is it", "what day is today", "whats the date", "what's the date", "what's the date today"]
            .contains(&joined.as_str())
        {
            return Some(Action::Date);
        }
        if let Some(reply) = small_talk(&joined) {
            return Some(Action::Reply(reply));
        }
        if lock(&words) {
            return Some(Action::Lock);
        }
        if screenshot(&joined) {
            return Some(Action::Screenshot);
        }
        if let Some(v) = calculate(&words) {
            return Some(Action::Calculate(v));
        }
        if let Some(m) = media(&words) {
            return Some(Action::Media(m));
        }
        if let Some(v) = volume(&words) {
            return Some(Action::Volume(v));
        }
        settings(&words).or_else(|| search(text))
    }

    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[cfg(target_os = "windows")]
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }

    #[cfg(target_os = "windows")]
    fn now() -> SystemTime {
        let mut t = SystemTime::default();
        unsafe { GetLocalTime(&mut t) };
        t
    }

    #[cfg(not(target_os = "windows"))]
    fn now() -> SystemTime {
        let out = std::process::Command::new("date")
            .arg("+%Y %m %w %d %H %M %S")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let p: Vec<u16> = out.split_whitespace().filter_map(|s| s.parse().ok()).collect();
        if p.len() >= 7 {
            SystemTime { year: p[0], month: p[1], day_of_week: p[2], day: p[3], hour: p[4], minute: p[5], second: p[6], milliseconds: 0 }
        } else {
            SystemTime::default()
        }
    }

    fn date_text(t: &SystemTime) -> String {
        if crate::i18n::current() <= 1 {
            const DAYS: [&str; 7] = ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"];
            const MONTHS: [&str; 12] =
                ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
            format!("Hoje é {}, {} de {} de {}.", DAYS[t.day_of_week as usize % 7], t.day, MONTHS[(t.month as usize + 11) % 12], t.year)
        } else {
            const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
            const MONTHS: [&str; 12] =
                ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
            format!("Today is {}, {} {}, {}.", DAYS[t.day_of_week as usize % 7], MONTHS[(t.month as usize + 11) % 12], t.day, t.year)
        }
    }

    /// Runs `f` on a thread of its own with COM in the multithreaded apartment: the media and
    /// audio APIs block, and the UI thread's apartment must not be borrowed for them.
    #[cfg(target_os = "windows")]
    fn on_com_thread<T: Send + 'static>(f: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
        std::thread::spawn(move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            f()
        })
        .join()
        .ok()
        .flatten()
    }

    /// The app playing now, through the system's media controls (what the media keys reach).
    #[cfg(target_os = "windows")]
    fn control_media(what: Media) -> Option<bool> {
        on_com_thread(move || {
            use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
            let manager = Manager::RequestAsync().ok()?.join().ok()?;
            let session = manager.GetCurrentSession().ok()?;
            let done = match what {
                Media::Play => session.TryPlayAsync(),
                Media::Pause => session.TryPauseAsync(),
                Media::Next => session.TrySkipNextAsync(),
                Media::Previous => session.TrySkipPreviousAsync(),
            };
            done.ok()?.join().ok()
        })
    }

    #[cfg(not(target_os = "windows"))]
    fn control_media(_what: Media) -> Option<bool> {
        None
    }

    /// The default speakers' volume; returns the new level in percent and whether muted.
    #[cfg(target_os = "windows")]
    fn control_volume(what: Volume) -> Option<(u32, bool)> {
        on_com_thread(move || unsafe {
            use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
            use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
            use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let v: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            let level = v.GetMasterVolumeLevelScalar().ok()?;
            let target = match what {
                Volume::Up => Some((level + 0.1).min(1.0)),
                Volume::Down => Some((level - 0.1).max(0.0)),
                Volume::Set(n) => Some(n as f32 / 100.0),
                Volume::Mute | Volume::Unmute => None,
            };
            if let Some(t) = target {
                v.SetMasterVolumeLevelScalar(t, std::ptr::null()).ok()?;
                v.SetMute(false, std::ptr::null()).ok()?;
            }
            if matches!(what, Volume::Mute | Volume::Unmute) {
                v.SetMute(what == Volume::Mute, std::ptr::null()).ok()?;
            }
            let level = v.GetMasterVolumeLevelScalar().ok()?;
            let muted = v.GetMute().ok()?.as_bool();
            Some(((level * 100.0).round() as u32, muted))
        })
    }

    #[cfg(not(target_os = "windows"))]
    fn control_volume(_what: Volume) -> Option<(u32, bool)> {
        None
    }

    pub(super) fn run(text: &str) -> Option<Outcome> {
        Some(match parse(text)? {
            Action::Time => {
                let t = now();
                Outcome::Done(format!("{} {:02}:{:02}.", tr("Agora são"), t.hour, t.minute))
            }
            Action::Date => Outcome::Done(date_text(&now())),
            Action::Media(what) => match control_media(what) {
                Some(true) => Outcome::Done(tr(match what {
                    Media::Play => "Tocando.",
                    Media::Pause => "Pausado.",
                    Media::Next => "Próxima faixa.",
                    Media::Previous => "Faixa anterior.",
                })),
                Some(false) => Outcome::Done(tr("O app que está tocando não aceitou esse comando.")),
                None => Outcome::Done(tr("Nada está tocando agora.")),
            },
            Action::Volume(what) => match control_volume(what) {
                Some((_, true)) => Outcome::Done(tr("Som mudo.")),
                Some((level, false)) => Outcome::Done(format!("{} {level}%.", tr("Volume em"))),
                None => Outcome::Done(tr("Não achei a saída de som deste PC.")),
            },
            Action::Search { site, url } => {
                if launch(&url) {
                    Outcome::Done(format!("{} {site}…", tr("Pesquisando no")))
                } else {
                    Outcome::NotFound(site.to_owned())
                }
            }
            Action::Settings(uri, label) => {
                if launch(uri) {
                    Outcome::Opened(format!("{} › {}", tr("Configurações"), tr(label)))
                } else {
                    Outcome::NotFound(tr("Configurações"))
                }
            }
            Action::Reply(text) => Outcome::Done(tr(text)),
            Action::Lock => {
                if unsafe { LockWorkStation() } != 0 {
                    Outcome::Done(tr("Tela bloqueada."))
                } else {
                    Outcome::Refused("Não consegui bloquear a tela.")
                }
            }
            Action::Screenshot => {
                if launch("ms-screenclip:") {
                    Outcome::Opened(tr("Captura de tela"))
                } else {
                    Outcome::NotFound(tr("Captura de tela"))
                }
            }
            Action::Calculate(v) => Outcome::Done(format!("{} {}.", tr("Dá"), number_text(v))),
        })
    }
}

#[cfg(test)]
mod action_tests {
    use super::actions::{parse, Action, Media, Volume};

    #[test]
    fn named_close_parsing() {
        assert_eq!(super::close_app_name("fecha o bloco de notas"), Some("bloco de notas".into()));
        assert_eq!(super::close_app_name("close chrome"), Some("chrome".into()));
        assert_eq!(super::close_app_name("fecha essa aba"), None);
        assert_eq!(super::close_app_name("close this window"), None);
    }

    #[test]
    fn media_and_volume() {
        assert_eq!(parse("Pausa a música."), Some(Action::Media(Media::Pause)));
        assert_eq!(parse("próxima música"), Some(Action::Media(Media::Next)));
        assert_eq!(parse("volta a tocar"), Some(Action::Media(Media::Play)));
        assert_eq!(parse("Next song"), Some(Action::Media(Media::Next)));
        assert_eq!(parse("toca Adele no Spotify"), None);
        assert_eq!(parse("aumenta o volume"), Some(Action::Volume(Volume::Up)));
        assert_eq!(parse("coloca o volume em 30"), Some(Action::Volume(Volume::Set(30))));
        assert_eq!(parse("volume cinquenta por cento"), Some(Action::Volume(Volume::Set(50))));
        assert_eq!(parse("tira o som"), Some(Action::Volume(Volume::Mute)));
        assert_eq!(parse("para"), None);
    }

    #[test]
    fn searches_times_and_pages() {
        match parse("Pesquisa receita de pão de queijo no YouTube") {
            Some(Action::Search { site, url }) => {
                assert_eq!(site, "YouTube");
                assert!(url.ends_with("receita+de+p%C3%A3o+de+queijo"), "{url}");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(parse("procura previsão do tempo"), Some(Action::Search { site: "Google", .. })));
        assert_eq!(parse("procura o arquivo do contrato"), None);
        assert_eq!(parse("pesquisa voos para Paris e compra o mais barato"), None);
        assert_eq!(parse("Que horas são?"), Some(Action::Time));
        assert_eq!(parse("que dia é hoje"), Some(Action::Date));
        assert_eq!(parse("abre as configurações de bluetooth"), Some(Action::Settings("ms-settings:bluetooth", "Bluetooth")));
        assert_eq!(parse("abre o bluetooth"), None);
    }

    #[test]
    fn quick_answers() {
        assert_eq!(parse("Oi!"), Some(Action::Reply("Oi! Em que posso ajudar?")));
        assert_eq!(parse("Obrigado, MoonFall."), Some(Action::Reply("De nada!")));
        assert_eq!(parse("oi, abre o spotify"), None);
        assert_eq!(parse("bloqueia o computador"), Some(Action::Lock));
        assert_eq!(parse("trava a tela"), Some(Action::Lock));
        assert_eq!(parse("bloqueia o contato do João no WhatsApp"), None);
        assert_eq!(parse("Tira um print da tela"), Some(Action::Screenshot));
        assert_eq!(parse("Quanto é 12 vezes 8?"), Some(Action::Calculate(96.0)));
        assert_eq!(parse("quanto é 10 dividido por 4"), Some(Action::Calculate(2.5)));
        assert_eq!(parse("quanto é cinquenta mais 20"), Some(Action::Calculate(70.0)));
        assert_eq!(parse("what is 7 minus 9"), Some(Action::Calculate(-2.0)));
        assert_eq!(parse("quanto é 5 dividido por 0"), None);
        assert_eq!(parse("quanto é o dólar hoje"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::{app_name, resolve_spoken, site_in_browser, without_possessive, BROWSER};

    #[test]
    fn site_in_my_browser_is_a_site_not_an_app() {
        assert_eq!(app_name("Abra o X no meu navegador de favore.").as_deref(), Some("x no meu navegador"));
        assert_eq!(site_in_browser("x no meu navegador"), Some("x"));
        assert_eq!(site_in_browser("youtube no navegador"), Some("youtube"));
        assert_eq!(app_name("Abre o X do meu navegador, por favor.").as_deref(), Some("x do meu navegador"));
        assert_eq!(site_in_browser("x do meu navegador"), Some("x"));
        assert_eq!(site_in_browser("x na internet"), Some("x"));
        assert_eq!(site_in_browser("x in my browser"), Some("x"));
        assert_eq!(site_in_browser("navegador"), None);
        assert_eq!(site_in_browser("meu navegador"), None);
        assert_eq!(site_in_browser("bloco de notas"), None);
    }

    #[test]
    fn my_browser_is_the_default_browser() {
        assert_eq!(app_name("Abra meu navegador.").as_deref(), Some("meu navegador"));
        assert_eq!(without_possessive("meu navegador"), "navegador");
        assert_eq!(without_possessive("o meu navegador"), "navegador");
        assert!(BROWSER.contains(&without_possessive("my browser")));
        // Whatever Windows has for http, never Media Player or another guess.
        for spoken in ["meu navegador", "o navegador aí", "minha internet", "browser tá"] {
            let (name, target) = resolve_spoken(spoken).unwrap_or_else(|| panic!("{spoken}"));
            assert!(!name.to_lowercase().contains("media player") && !target.to_lowercase().contains("wmplayer"), "{spoken}: {name} {target}");
        }
        // Pieces of other words never pick Media Player or a developer prompt.
        for spoken in ["dia", "windows", "player", "ows", "x", "x no", "media"] {
            if let Some((name, _)) = resolve_spoken(spoken) {
                let name = name.to_lowercase();
                assert!(!name.contains("media player") && !name.contains("command prompt"), "{spoken}: {name}");
            }
        }
    }

    #[test]
    fn spoken_requests() {
        assert_eq!(app_name("Abre a calculadora, por favor.").as_deref(), Some("calculadora"));
        assert_eq!(app_name("Por favor, abre o Paint").as_deref(), Some("paint"));
        assert_eq!(app_name("abre pra mim o bloco de notas").as_deref(), Some("bloco de notas"));
        assert_eq!(app_name("Open Spotify, please.").as_deref(), Some("spotify"));
        assert_eq!(app_name("que horas são?"), None);
    }
}
