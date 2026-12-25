//! The agent turn, as on macOS: read the window in front and take its picture, ask the first
//! ready Texto provider for canonical action lines (the next one takes over if it fails before
//! answering), pass each through the SafetyGate and run it, then look again until the request
//! is done (up to 12 steps and 90 seconds). Points on the picture and things the planner
//! describes become screen points before the gate sees them. Runs on its own thread only while
//! a turn is active; an idle app has no thread, timer or polling here.

use crate::capture::{self, Picture};
use crate::decision::{self, Decider, Found};
use crate::journal::{self, Kind};
use crate::planner::{self, Line, Sight, Snapshot, Target};
use crate::safety::{self, Verdict};
use crate::{border, connections, cursor, fastpath, i18n, llm, notes, prefs, roster, speech, tray, uia};
use mui_runtime::native::SignalBridge;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A turn is running: the pill stays open while the agent works in other windows.
pub static BUSY: AtomicBool = AtomicBool::new(false);
static REQUEST: Mutex<Option<String>> = Mutex::new(None);

const CONFIRM_SECONDS: u64 = 15;
const MAX_ROUNDS: usize = 6;

/// Hands a typed or spoken request to the agent (from the pill).
pub fn submit(text: String) {
    if let Ok(mut slot) = REQUEST.lock() {
        *slot = Some(text);
    }
}

static HEARD: Mutex<Option<crate::wake::called::Spoken>> = Mutex::new(None);

/// What the person said while a turn runs (from the listener's thread).
pub fn heard_during_turn(spoken: crate::wake::called::Spoken) {
    if let Ok(mut slot) = HEARD.lock() {
        *slot = Some(spoken);
    }
}

enum Outcome {
    Done,
    Answer(String),
    Ask(String),
    Message(String),
    Cancelled,
}

#[derive(Default)]
struct State {
    title: String,
    detail: String,
    /// 1 working, 2 waiting for a confirmation.
    phase: i32,
    decision: Option<bool>,
    outcome: Option<Outcome>,
    /// The emoji the planner chose for this turn (index into `planner::REACTIONS`, 1-based).
    reaction: u8,
}

struct Worker {
    state: Arc<Mutex<State>>,
    cancel: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub struct AgentHost {
    worker: Option<Worker>,
    /// What the pill shows; None after the pill was changed elsewhere, so every field is sent.
    shown: Option<(String, String, i32)>,
    current: String,
    /// The request and the question the agent asked about it, waiting for the person's reply.
    asked: Option<(String, String)>,
    /// Said aloud while the turn ran: the turn stops and the request runs again with it.
    correction: Option<String>,
}

fn short(text: &str, max: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= max {
        text
    } else {
        text.chars().take(max - 1).collect::<String>() + "…"
    }
}

impl AgentHost {
    fn show(&mut self, b: &mut SignalBridge<'_>, title: &str, detail: &str, phase: i32) {
        let shown = self.shown.take();
        if shown.as_ref().map_or(true, |s| s.0 != title) {
            b.set("pillTitle", i18n::tr(title));
        }
        // Only the safety gate's summary is the app's own text; other details are the
        // person's request or the model's words and stay as written.
        if shown.as_ref().map_or(true, |s| s.1 != detail) {
            b.set("pillDetail", if phase == 2 { i18n::tr(detail) } else { detail.to_owned() });
        }
        if shown.as_ref().map_or(true, |s| s.2 != phase) {
            b.set_i32("pillAgent", phase);
        }
        self.shown = Some((title.to_owned(), detail.to_owned(), phase));
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if let Some(text) = REQUEST.lock().ok().and_then(|mut s| s.take()) {
            self.start(b, text.clone(), &text);
        }
        if b.get_i32("pillAgentReset") == 1 {
            crate::tray::clear_app_icon();
            b.set_i32("pillAgentReset", 0);
            if b.get_i32("pillAgent") != 4 {
                self.asked = None;
            }
            self.shown = None;
            self.react(b, 0);
            b.set_i32("pillAgent", 0);
            b.set("pillTitle", i18n::tr(if self.asked.is_some() { "Sua resposta" } else { "Digite seu pedido" }));
        }
        let Some(worker) = &self.worker else {
            if let Ok(mut slot) = HEARD.lock() {
                *slot = None;
            }
            return;
        };
        if b.get_i32("pillStop") == 1 {
            b.set_i32("pillStop", 0);
            worker.cancel.store(true, Ordering::SeqCst);
        }
        if !tray::pill_open() {
            worker.cancel.store(true, Ordering::SeqCst);
        }
        if let Some(spoken) = HEARD.lock().ok().and_then(|mut s| s.take()) {
            worker.cancel.store(true, Ordering::SeqCst);
            if let crate::wake::called::Spoken::Correct(text) = spoken {
                b.set("pillText", text.as_str());
                self.correction = Some(text);
            }
        }
        let Some(worker) = &self.worker else { return };
        let decision = b.get_i32("pillDecision");
        if decision != 0 {
            b.set_i32("pillDecision", 0);
            if let Ok(mut s) = worker.state.lock() {
                s.decision = Some(decision == 1);
            }
        }
        let (title, detail, phase, outcome, reaction) = match worker.state.lock() {
            Ok(mut s) => (s.title.clone(), s.detail.clone(), s.phase, s.outcome.take(), s.reaction),
            Err(_) => (String::new(), String::new(), 1, Some(Outcome::Message("O agente parou de responder.".into())), 0),
        };
        if reaction != 0 {
            self.react(b, reaction);
        }
        let Some(outcome) = outcome else {
            // The safety gate asking for permission is read aloud once, like a reply.
            if phase == 2 && self.shown.as_ref().is_none_or(|s| s.2 != 2) {
                speech::speak(&format!("{} {}", i18n::tr(&title), i18n::tr(&detail)));
            }
            match self.correction.clone() {
                Some(text) => self.show(b, "Corrigindo…", &short(&text, 80), 1),
                None => self.show(b, &title, &detail, phase),
            }
            b.keep_animating();
            return;
        };
        if let Some(mut w) = self.worker.take() {
            if let Some(h) = w.handle.take() {
                let _ = h.join();
            }
        }
        if let Some(text) = self.correction.take() {
            journal::record(&self.current, Kind::Cancelled, "");
            BUSY.store(false, Ordering::SeqCst);
            tray::agent_finished();
            self.shown = None;
            self.asked = None;
            let request = format!("{}\n(Correção dita enquanto você agia: {text})", self.current);
            self.start(b, request, &text);
            return;
        }
        BUSY.store(false, Ordering::SeqCst);
        tray::agent_finished();
        self.shown = None;
        // Without an emoji from the planner, a finished request gets a check and a failed one a
        // sheepish face; answers and questions keep the bar plain.
        if reaction == 0 && prefs::reactions() {
            match outcome {
                Outcome::Done => self.react(b, 8),
                Outcome::Message(_) => self.react(b, 11),
                _ => {}
            }
        }
        let request = self.current.clone();
        match outcome {
            Outcome::Done => {
                journal::record(&request, Kind::Done, "");
                let done = i18n::tr("Pronto.");
                self.show(b, &done, &done, 3);
                speech::speak(&done);
            }
            Outcome::Answer(text) => {
                journal::record(&request, Kind::Answer, &text);
                self.show(b, "Resposta", &short(&text, 220), 3);
                speech::speak(&text);
            }
            Outcome::Ask(question) => {
                journal::record(&request, Kind::Asked, &question);
                self.show(b, "Preciso saber", &short(&question, 220), 4);
                speech::speak(&question);
                self.asked = Some((self.current.clone(), question));
            }
            Outcome::Message(text) => {
                let text = i18n::tr(&text);
                journal::record(&request, Kind::Failed, &text);
                self.show(b, "Não deu", &short(&text, 220), 3);
                speech::speak(&text);
            }
            Outcome::Cancelled => {
                journal::record(&request, Kind::Cancelled, "");
                self.show(b, "Cancelado.", "", 0);
            }
        }
    }

    fn react(&mut self, b: &mut SignalBridge<'_>, reaction: u8) {
        let reaction = i32::from(if prefs::reactions() { reaction } else { 0 });
        if b.get_i32("pillReact") != reaction {
            b.set_i32("pillReact", reaction);
        }
    }

    /// `shown` is what the pill shows of the request (the correction alone when one restarts it).
    fn start(&mut self, b: &mut SignalBridge<'_>, text: String, shown: &str) {
        if self.worker.is_some() {
            return;
        }
        speech::stop();
        let chain = roster::text_chain();
        if chain.is_empty() {
            self.shown = None;
            self.show(
                b,
                "Nenhum provedor pronto",
                &i18n::tr("Para eu agir na tela, ative um provedor em Ajustes › Provedores › Texto: Grok com a chave da xAI, ChatGPT, Claude, Gemini, Anthropic ou OpenAI."),
                3,
            );
            return;
        }
        // A reply to a question continues the same request.
        let request = match self.asked.take() {
            Some((original, question)) => format!("{original}\n(Você perguntou: {question} — resposta: {text})"),
            None => text.clone(),
        };
        self.current = request.clone();
        let state = Arc::new(Mutex::new(State { title: "Pensando…".into(), detail: short(shown, 80), phase: 1, ..Default::default() }));
        let cancel = Arc::new(AtomicBool::new(false));
        BUSY.store(true, Ordering::SeqCst);
        tray::agent_started();
        let target = tray::previous_window();
        let pill = tray::pill_window();
        let handle = {
            let (state, cancel) = (state.clone(), cancel.clone());
            std::thread::Builder::new()
                .name("moonfall-agent".into())
                .spawn(move || {
                    let outcome = run(request, target, &state, &cancel, chain, pill);
                    if let Ok(mut s) = state.lock() {
                        s.outcome = Some(outcome);
                    }
                })
                .ok()
        };
        if handle.is_none() {
            BUSY.store(false, Ordering::SeqCst);
            tray::agent_finished();
            self.show(b, "Não deu", &i18n::tr("Não consegui iniciar o agente."), 3);
            return;
        }
        // No spoken "certo, já vou" before every request: the pill shows "Pensando…" and the answer is spoken.
        b.set("pillText", "");
        self.shown = None;
        self.react(b, 0);
        self.show(b, "Pensando…", &short(shown, 80), 1);
        self.worker = Some(Worker { state, cancel, handle });
        b.keep_animating();
    }
}

// --- The turn (worker thread) ---

/// Where an action lands once its target is resolved.
#[derive(Clone, Copy, Debug)]
enum Spot {
    Element(usize),
    Focused,
    Screen(i32, i32),
}

struct Turn<'a> {
    request: String,
    state: &'a Arc<Mutex<State>>,
    cancel: &'a Arc<AtomicBool>,
    observer: &'a uia::Observer,
    pill: isize,
    own: u32,
    hwnd: isize,
    live: Option<uia::Live>,
    /// This round's screen picture, and what the model was shown of it.
    picture: Option<Picture>,
    sight: Sight,
    decider: Option<Decider>,
    /// Plan lines read this round (a provider that failed after any line keeps the turn).
    lines: usize,
    history: Vec<String>,
    /// What the MCP tools run in this request returned, for the next round.
    tool_results: Vec<String>,
    steps: usize,
    deadline: Instant,
    marked: HashSet<String>,
    guards: safety::Guards,
    /// The model wrote a note for the next step.
    noted: bool,
    tainted: bool,
    round_actions: usize,
    invalid: usize,
    end_round: bool,
    outcome: Option<Outcome>,
}

fn set_status(state: &Arc<Mutex<State>>, title: &str) {
    if let Ok(mut s) = state.lock() {
        s.title = title.to_owned();
    }
}

fn empty_snapshot(app: &str) -> Snapshot {
    Snapshot { app: app.to_owned(), window: String::new(), elements: Vec::new(), truncated: false }
}

impl Turn<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst) || uia::escape_pressed()
    }

    fn snapshot(&self) -> Snapshot {
        self.live.as_ref().map(|l| l.snapshot.clone()).unwrap_or_else(|| empty_snapshot("desktop"))
    }

    fn page_key(&self) -> String {
        let s = self.live.as_ref().map(|l| (&l.snapshot.app, &l.snapshot.window));
        s.map(|(a, w)| format!("{a}\u{1}{w}")).unwrap_or_default()
    }

    fn gate_target(&self, index: usize) -> Option<safety::Target> {
        let live = self.live.as_ref()?;
        let e = live.snapshot.elements.get(index)?;
        Some(safety::Target {
            role: e.role.clone(),
            name: e.name.clone(),
            is_password: e.password,
            own_ui: uia::window_process(live.hwnd) == self.own,
            offscreen: e.offscreen,
            resolved: true,
        })
    }

    /// What the gate sees at a resolved spot. A screen point is the control under it; nothing
    /// readable there leaves None, and the gate asks before clicking blind.
    fn resolve(&self, spot: Spot) -> Option<safety::Target> {
        match spot {
            Spot::Element(i) => self.gate_target(i),
            Spot::Focused => self.snapshot().focused().and_then(|i| self.gate_target(i)),
            Spot::Screen(x, y) => {
                let under = self.observer.element_at(x, y)?;
                Some(safety::Target {
                    role: under.role,
                    name: under.name,
                    is_password: under.password,
                    own_ui: under.process == self.own,
                    offscreen: false,
                    resolved: true,
                })
            }
        }
    }

    /// Turns a planner target into a place: a picture pixel into a screen point, a description
    /// into what the Decisão provider found.
    fn spot(&mut self, target: &Target) -> Result<Spot, String> {
        match target {
            Target::Element(i) => Ok(Spot::Element(*i)),
            Target::Focused => Ok(Spot::Focused),
            Target::Point(x, y) => {
                let p = self.picture.as_ref().ok_or("sem imagem da tela")?;
                p.to_screen(*x, *y).map(|(sx, sy)| Spot::Screen(sx, sy)).ok_or_else(|| "ponto fora da tela".to_owned())
            }
            Target::Described(what) => {
                let (Some(p), Some(d)) = (self.picture.as_ref(), self.decider.as_ref()) else {
                    return Err("sem imagem da tela".into());
                };
                set_status(self.state, "Procurando na tela…");
                let candidates: Vec<(usize, String)> = self
                    .live
                    .as_ref()
                    .map(|l| {
                        l.snapshot
                            .elements
                            .iter()
                            .enumerate()
                            .filter(|(_, e)| e.enabled && !e.offscreen && !e.password && !e.name.trim().is_empty() && !e.actions.is_empty())
                            .map(|(i, e)| (i, format!("{} \"{}\"", e.role, short(&safety::redact(&e.name), 60))))
                            .take(40)
                            .collect()
                    })
                    .unwrap_or_default();
                match decision::locate(d, p, what, &candidates)? {
                    Found::Box(l, t, r, b) => p.box_center(l, t, r, b).map(|(x, y)| Spot::Screen(x, y)).ok_or_else(|| "ponto fora da tela".to_owned()),
                    Found::Element(i) if self.live.as_ref().is_some_and(|l| i < l.snapshot.elements.len()) => Ok(Spot::Element(i)),
                    _ => Err(format!("Não achei “{}” na tela.", short(what, 40))),
                }
            }
        }
    }

    fn context(&self) -> safety::Context {
        let snapshot = self.snapshot();
        safety::Context {
            app: snapshot.app.clone(),
            window_title: snapshot.window.clone(),
            request: self.request.clone(),
            page_marked: self.marked.contains(&self.page_key()),
            tainted: self.tainted,
            focused: snapshot.focused().and_then(|i| self.gate_target(i)),
        }
    }

    /// Asks the person in the pill; silence for 15 seconds is a no.
    fn confirm(&self, summary: &str) -> bool {
        let spoken = crate::approval::Answer::listen(summary);
        if let Ok(mut s) = self.state.lock() {
            s.phase = 2;
            s.title = if spoken.is_some() { "Posso continuar? Diga sim ou não." } else { "Posso continuar?" }.into();
            s.detail = summary.to_owned();
            s.decision = None;
        }
        // A spoken answer starts after the question is read aloud, so it gets that time too.
        let seconds = if spoken.is_some() { CONFIRM_SECONDS + 10 } else { CONFIRM_SECONDS };
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut answer = false;
        while Instant::now() < end && !self.cancel.load(Ordering::SeqCst) {
            if let Some(d) = self.state.lock().ok().and_then(|s| s.decision) {
                answer = d;
                break;
            }
            if let Some(d) = spoken.as_ref().and_then(crate::approval::Answer::answer) {
                answer = d;
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        drop(spoken);
        if let Ok(mut s) = self.state.lock() {
            s.phase = 1;
            s.detail.clear();
            s.decision = None;
        }
        answer
    }

    fn observe(&mut self) {
        set_status(self.state, "Lendo a tela…");
        self.picture = None;
        if self.hwnd == 0 || !uia::is_window(self.hwnd) {
            self.live = None;
            // No window in front: the picture is the desktop.
            self.picture = capture::window(uia::desktop(), &[]);
            return;
        }
        self.live = self.observer.observe(self.hwnd).ok();
        let mut masks = Vec::new();
        if let Some(live) = &self.live {
            let texts: Vec<(&str, bool)> = live.texts.iter().map(|(t, h)| (t.as_str(), *h)).collect();
            if safety::injection_score(&texts) >= 0.5 {
                self.marked.insert(self.page_key());
            }
            masks = live.snapshot.elements.iter().filter(|e| e.password).map(|e| e.rect).collect();
        }
        self.picture = capture::window(self.hwnd, &masks);
    }

    fn describe(&self, line: &Line) -> String {
        let name = |t: &Target| match t {
            Target::Element(i) => self
                .live
                .as_ref()
                .and_then(|l| l.snapshot.elements.get(*i))
                .filter(|e| !e.password && !e.name.trim().is_empty())
                .map(|e| format!(" em “{}”", short(&safety::redact(&e.name), 22)))
                .unwrap_or_default(),
            Target::Described(what) => format!(" em “{}”", short(&safety::redact(what), 22)),
            _ => String::new(),
        };
        match line {
            Line::Click { target, .. } => format!("Clicando{}…", name(target)),
            Line::Scroll { .. } => "Rolando…".into(),
            Line::Move { .. } => "Apontando…".into(),
            Line::Drag { .. } => "Arrastando…".into(),
            Line::Type { .. } | Line::SetValue { .. } => "Digitando…".into(),
            Line::Press(combo) => format!("Teclando {combo}…"),
            Line::Open(app) => format!("Abrindo {}…", short(app, 24)),
            Line::OpenUrl(_) => "Abrindo o site…".into(),
            Line::Wait(_) => "Aguardando…".into(),
            _ => "Pensando…".into(),
        }
    }

    /// The screen point of a resolved spot.
    fn screen_point(&self, spot: Spot) -> Option<(i32, i32)> {
        match spot {
            Spot::Screen(x, y) => Some((x, y)),
            Spot::Element(i) => self.live.as_ref()?.screen_point(&Target::Element(i)),
            Spot::Focused => self.live.as_ref()?.screen_point(&Target::Focused),
        }
    }

    fn execute(&self, line: &Line, spots: (Option<Spot>, Option<Spot>)) -> Result<(), String> {
        let hwnd = self.hwnd;
        let pill = self.pill;
        let in_front = |hwnd: isize| {
            if hwnd != 0 {
                uia::activate(hwnd);
            }
        };
        let live = self.live.as_ref();
        let need_live = || live.ok_or_else(|| "não há janela para agir".to_owned());
        let element_target = |spot: Spot| match spot {
            Spot::Element(i) => Some(Target::Element(i)),
            Spot::Focused => Some(Target::Focused),
            Spot::Screen(..) => None,
        };
        match line {
            Line::Click { button, count, .. } => {
                let spot = spots.0.ok_or("sem alvo")?;
                in_front(hwnd);
                match element_target(spot) {
                    Some(target) => {
                        let live = need_live()?;
                        if let Target::Element(i) = target {
                            if !live.still_there(i) {
                                return Err("o elemento sumiu da tela".into());
                            }
                        }
                        live.click(&target, button, *count, pill)
                    }
                    None => {
                        let (x, y) = self.screen_point(spot).ok_or("sem alvo")?;
                        uia::click_at(x, y, button, *count, pill)
                    }
                }
            }
            Line::Scroll { dx, dy, .. } => {
                let spot = spots.0.ok_or("sem alvo")?;
                match (element_target(spot), live) {
                    (Some(target), Some(live)) => live.scroll(&target, *dx, *dy, pill),
                    _ => uia::scroll_at(self.screen_point(spot), *dx, *dy, pill),
                }
            }
            Line::Move { .. } => {
                let (x, y) = spots.0.and_then(|s| self.screen_point(s)).ok_or("o ponto não está visível")?;
                in_front(hwnd);
                uia::move_to(x, y, pill)
            }
            Line::Drag { .. } => {
                let from = spots.0.and_then(|s| self.screen_point(s)).ok_or("o ponto não está visível")?;
                let to = spots.1.and_then(|s| self.screen_point(s)).ok_or("o ponto não está visível")?;
                in_front(hwnd);
                uia::drag(from, to, pill)
            }
            Line::Type { text, .. } => {
                in_front(hwnd);
                match spots.0 {
                    Some(spot) => match element_target(spot) {
                        Some(t) => need_live()?.focus(&t, pill)?,
                        None => {
                            let (x, y) = self.screen_point(spot).ok_or("sem alvo")?;
                            uia::click_at(x, y, "left", 1, pill)?;
                            std::thread::sleep(Duration::from_millis(120));
                        }
                    },
                    None => {
                        if let Some(live) = live {
                            live.point_to(&Target::Focused);
                        }
                    }
                }
                uia::type_text(text)
            }
            Line::SetValue { element, text } => need_live()?.set_value(*element, text),
            Line::Press(combo) => {
                in_front(hwnd);
                uia::press(combo)
            }
            Line::Open(app) => fastpath::open_app(app).map(|_| ()).ok_or_else(|| "não achei esse app".to_owned()),
            Line::OpenUrl(url) => {
                let lower = url.to_ascii_lowercase();
                if !(lower.starts_with("https://") || lower.starts_with("http://")) {
                    return Err("endereço inválido".into());
                }
                if fastpath::open_url(url) { Ok(()) } else { Err("não consegui abrir o navegador".into()) }
            }
            Line::Wait(ms) => {
                uia::settle(*ms, || self.cancelled());
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// What any message that leaves the PC must pass: no secret, no text from a page that tries
    /// to give orders, the step limit, and a yes from the person for the exact words.
    fn outgoing(&mut self, texts: &[&str], question: &str, snapshot: &Snapshot) -> bool {
        if texts.iter().any(|t| safety::has_card_or_id(t) || safety::has_secret(t)) {
            self.outcome = Some(Outcome::Message(safety::CARD_OR_ID.into()));
            return false;
        }
        if self.marked.contains(&self.page_key()) || (self.tainted && texts.iter().any(|t| planner::text_from_screen(t, snapshot))) {
            self.outcome = Some(Outcome::Message("Esta página tem texto tentando dar ordens. Por segurança, não envio mensagens a partir dela.".into()));
            return false;
        }
        if self.steps >= planner::MAX_STEPS {
            self.outcome = Some(Outcome::Message(format!("Fiz {} passos e parei, como no Mac. Peça de novo para continuar.", planner::MAX_STEPS)));
            return false;
        }
        if !self.confirm(question) {
            self.outcome = Some(if self.cancel.load(Ordering::SeqCst) { Outcome::Cancelled } else { Outcome::Message("Tudo bem, não enviei.".into()) });
            return false;
        }
        true
    }

    /// An e-mail from the connected account, after the person confirms recipient and words.
    fn email(&mut self, to: &str, subject: &str, text: &str, snapshot: &Snapshot) -> bool {
        let Some(from) = connections::email_from() else {
            self.outcome = Some(Outcome::Message("O e-mail não está conectado. Conecte em Ajustes › Conexões.".into()));
            return false;
        };
        let address = if to == "me" { from } else { to.to_owned() };
        // An address the person never said, read off a page that gives orders, is not trusted.
        if self.tainted && !self.request.to_lowercase().contains(&address.to_lowercase()) && planner::text_from_screen(&address, snapshot) {
            self.outcome = Some(Outcome::Message("Esta página tem texto tentando dar ordens. Por segurança, não envio mensagens a partir dela.".into()));
            return false;
        }
        let question = format!("Enviar e-mail para {address}, assunto “{}”: “{}”", short(subject, 80), short(text, 140));
        if !self.outgoing(&[subject, text], &question, snapshot) {
            return false;
        }
        set_status(self.state, "Enviando o e-mail…");
        let result = connections::send_email(&address, subject, text);
        self.history.push(format!("email ({} chars){}", text.chars().count(), if result.is_err() { " (failed)" } else { "" }));
        self.steps += 1;
        self.round_actions += 1;
        match result {
            Ok(()) => {
                cursor::note(&i18n::tr("E-mail enviado"));
                true
            }
            Err(message) => {
                self.outcome = Some(Outcome::Message(message));
                false
            }
        }
    }

    /// Opens WhatsApp on a saved contact with the message typed; the person presses send there.
    fn whatsapp(&mut self, name: &str, text: &str, snapshot: &Snapshot) -> bool {
        let Some(contact) = connections::find_contact(name) else {
            self.outcome = Some(Outcome::Message(format!("Não achei “{}” nos contatos do WhatsApp. Salve em Ajustes › Conexões.", short(name, 40))));
            return false;
        };
        let question = format!("Abrir o WhatsApp de {} com: “{}”", contact.name, short(text, 140));
        if !self.outgoing(&[text], &question, snapshot) {
            return false;
        }
        let result = connections::open_whatsapp(&contact, text);
        self.history.push(format!("whatsapp ({} chars){}", text.chars().count(), if result.is_err() { " (failed)" } else { "" }));
        self.steps += 1;
        self.round_actions += 1;
        match result {
            Ok(()) => {
                self.outcome = Some(Outcome::Message(format!("Abri a conversa com {} e a mensagem está pronta. Confira e aperte enviar.", contact.name)));
                false
            }
            Err(message) => {
                self.outcome = Some(Outcome::Message(message));
                false
            }
        }
    }

    /// A message to Slack, Discord or Teams: never a secret, never from a page that tries to give
    /// orders, and always shown to the person for a yes before it leaves.
    fn post(&mut self, service: &str, text: &str, snapshot: &Snapshot) -> bool {
        let Some(service) = connections::Service::from_id(service).filter(|s| connections::connected().contains(s)) else {
            self.outcome = Some(Outcome::Message("Esse serviço não está conectado. Conecte em Ajustes › Conexões.".into()));
            return false;
        };
        if !self.outgoing(&[text], &format!("Enviar no {}: “{}”", service.name(), short(text, 140)), snapshot) {
            return false;
        }
        set_status(self.state, &format!("Enviando no {}…", service.name()));
        let result = connections::post(service, text);
        self.history.push(format!("post {} ({} chars){}", service.id(), text.chars().count(), if result.is_err() { " (failed)" } else { "" }));
        self.steps += 1;
        self.round_actions += 1;
        match result {
            Ok(()) => {
                cursor::note(&format!("{} {}", i18n::tr("Enviado no"), service.name()));
                true
            }
            Err(message) => {
                self.outcome = Some(Outcome::Message(message));
                false
            }
        }
    }

    /// A tool of a connected MCP server: the same rules as a message (no secret, nothing from a
    /// page that gives orders), a yes from the person for any tool that may change something
    /// or when the server asks for it, then the result goes back to the planner next round.
    fn use_tool(&mut self, server: &str, tool: &str, args: serde_json::Value, snapshot: &Snapshot) -> bool {
        let found = crate::mcp::available().into_iter().find(|(s, t)| s.id == server && t.name == tool);
        let Some((server, tool)) = found else {
            self.outcome = Some(Outcome::Message("Essa ferramenta MCP não está ligada. Confira em Ajustes › MCP.".into()));
            return false;
        };
        let text = args.to_string();
        if safety::has_card_or_id(&text) || safety::has_secret(&text) {
            self.outcome = Some(Outcome::Message(safety::CARD_OR_ID.into()));
            return false;
        }
        if self.marked.contains(&self.page_key()) || (self.tainted && planner::text_from_screen(&text, snapshot)) {
            self.outcome = Some(Outcome::Message("Esta página tem texto tentando dar ordens. Por segurança, não uso ferramentas a partir dela.".into()));
            return false;
        }
        if self.steps >= planner::MAX_STEPS {
            self.outcome = Some(Outcome::Message(format!("Fiz {} passos e parei, como no Mac. Peça de novo para continuar.", planner::MAX_STEPS)));
            return false;
        }
        if server.confirm || !tool.read_only {
            let shown = if text == "{}" { String::new() } else { format!(": {}", short(&safety::redact(&text), 120)) };
            if !self.confirm(&format!("Usar {} do {}{shown}", tool.name, server.name)) {
                self.outcome = Some(if self.cancel.load(Ordering::SeqCst) { Outcome::Cancelled } else { Outcome::Message("Tudo bem, não usei a ferramenta.".into()) });
                return false;
            }
        }
        set_status(self.state, &format!("Usando {}…", tool.name));
        let result = crate::mcp::call(&server, &tool.name, args);
        self.history.push(format!("mcp {}.{}{}", server.id, tool.name, if result.is_err() { " (failed)" } else { "" }));
        if result.as_ref().is_ok_and(|out| safety::injection_score(&[(out.as_str(), false)]) >= 0.5) {
            self.outcome = Some(Outcome::Message("O resultado da ferramenta tinha texto tentando dar ordens. Por segurança, parei aqui.".into()));
            return false;
        }
        self.tool_results.push(match &result {
            Ok(out) => format!("{}.{} returned:\n{out}", server.id, tool.name),
            Err(e) => format!("{}.{} failed: {e}", server.id, tool.name),
        });
        self.steps += 1;
        self.round_actions += 1;
        // The planner reads the result in the next round.
        self.end_round = true;
        false
    }

    /// Handles one closed plan line; returns false to stop reading the stream.
    fn handle(&mut self, raw: &str) -> bool {
        if self.cancelled() {
            self.outcome = Some(Outcome::Cancelled);
            return false;
        }
        let snapshot = self.snapshot();
        if !raw.trim().is_empty() {
            self.lines += 1;
        }
        let line = match planner::parse_line(raw, &snapshot, &self.sight) {
            Ok(Some(line)) => line,
            Ok(None) => return true,
            Err(e) => {
                self.invalid += 1;
                if e.contains("unknown element") || self.invalid >= 3 {
                    self.end_round = true;
                    return false;
                }
                return true;
            }
        };
        match line {
            Line::Done => {
                self.outcome = Some(Outcome::Done);
                return false;
            }
            Line::Answer(text) => {
                self.outcome = Some(if safety::has_card_or_id(&text) || safety::has_secret(&text) {
                    Outcome::Message(safety::CARD_OR_ID.into())
                } else {
                    Outcome::Answer(text)
                });
                return false;
            }
            Line::Ask(q) => {
                self.outcome = Some(Outcome::Ask(q));
                return false;
            }
            Line::Cannot(reason) => {
                self.outcome = Some(Outcome::Message(reason));
                return false;
            }
            Line::Note(text) => {
                // Screen text can reach the model, so a note is shown only when it carries no
                // number that looks like a card, an ID or a secret.
                if !safety::has_card_or_id(&text) && !safety::has_secret(&text) {
                    self.noted = true;
                    cursor::note(&short(&safety::redact(&text), 90));
                }
                return true;
            }
            Line::React(reaction) => {
                if let Ok(mut s) = self.state.lock() {
                    s.reaction = reaction;
                }
                return true;
            }
            Line::Remember(fact) => {
                if prefs::memory_auto() && notes::remember_from_request(&fact, &self.request) {
                    cursor::note(&i18n::tr("Anotei na Memória."));
                }
                return true;
            }
            Line::Post { service, text } => return self.post(&service, &text, &snapshot),
            Line::Email { to, subject, text } => return self.email(&to, &subject, &text, &snapshot),
            Line::WhatsApp { contact, text } => return self.whatsapp(&contact, &text, &snapshot),
            Line::Mcp { server, tool, args } => return self.use_tool(&server, &tool, args, &snapshot),
            _ => {}
        }
        if self.steps >= planner::MAX_STEPS {
            self.outcome = Some(Outcome::Message(format!("Fiz {} passos e parei, como no Mac. Peça de novo para continuar.", planner::MAX_STEPS)));
            return false;
        }
        if Instant::now() >= self.deadline {
            self.outcome = Some(Outcome::Message("Passei de 90 segundos neste pedido e parei.".into()));
            return false;
        }

        // SafetyGate: every action, every time, before it runs.
        let mut ctx = self.context();
        let typed_from_screen = match &line {
            Line::Type { text, .. } | Line::SetValue { text, .. } => planner::text_from_screen(text, &snapshot),
            _ => false,
        };
        if typed_from_screen {
            self.tainted = true;
            ctx.tainted = true;
        }
        // Points and descriptions become places on the screen before the gate looks at them.
        let (first, second) = match &line {
            Line::Click { target, .. } | Line::Scroll { target, .. } | Line::Move { target } => (Some(target), None),
            Line::Type { target: Some(t), .. } => (Some(t), None),
            Line::Drag { from, to } => (Some(from), Some(to)),
            _ => (None, None),
        };
        let mut spots = (None, None);
        for (slot, target) in [(0, first), (1, second)] {
            let Some(target) = target else { continue };
            match self.spot(target) {
                Ok(spot) => {
                    if slot == 0 {
                        spots.0 = Some(spot);
                    } else {
                        spots.1 = Some(spot);
                    }
                }
                Err(message) => {
                    self.history.push(format!("{} (failed: not found)", line.redacted(&snapshot)));
                    self.invalid += 1;
                    if matches!(target, Target::Described(_)) && self.invalid < 3 {
                        // The next round sees the screen again and can try another way.
                        cursor::note(&short(&message, 90));
                    }
                    self.end_round = true;
                    return false;
                }
            }
        }
        let target = match &line {
            Line::SetValue { element, .. } => self.gate_target(*element),
            _ => spots.0.and_then(|s| self.resolve(s)),
        };
        let fallback = safety::Target { resolved: false, ..Default::default() };
        let step = match &line {
            Line::Click { button, .. } => safety::Step::Click { target: target.as_ref(), button },
            Line::Drag { .. } => safety::Step::Click { target: target.as_ref(), button: "left" },
            Line::Type { text, .. } => safety::Step::Type { text, target: target.as_ref() },
            Line::SetValue { text, .. } => safety::Step::SetValue { text, target: target.as_ref().unwrap_or(&fallback) },
            Line::Press(combo) => safety::Step::Press { combo },
            Line::Scroll { .. } | Line::Move { .. } => safety::Step::Scroll,
            Line::Open(app) => safety::Step::Open { app },
            Line::OpenUrl(url) => safety::Step::OpenUrl { url },
            _ => safety::Step::Wait,
        };
        // The person's safeguards come after the gate and can only make the step stricter.
        let mut verdict = safety::guard(safety::evaluate(&step, &ctx), &step, &ctx, &self.guards);
        // A drag is checked where it ends too: dropping on a bin or a send target counts.
        if let Line::Drag { .. } = &line {
            let end = spots.1.and_then(|s| self.resolve(s));
            let drop = safety::Step::Click { target: end.as_ref(), button: "left" };
            let other = safety::guard(safety::evaluate(&drop, &ctx), &drop, &ctx, &self.guards);
            verdict = match (verdict, other) {
                (Verdict::Block(m), _) | (_, Verdict::Block(m)) => Verdict::Block(m),
                (Verdict::Confirm(s), _) | (_, Verdict::Confirm(s)) => Verdict::Confirm(s),
                _ => Verdict::Allow,
            };
        }
        self.after_gate(verdict, line, spots, &snapshot)
    }

    /// Runs a step the gate let through (asking the person first when it said so).
    fn after_gate(&mut self, verdict: Verdict, line: Line, spots: (Option<Spot>, Option<Spot>), snapshot: &Snapshot) -> bool {
        match verdict {
            Verdict::Allow => {}
            Verdict::Block(message) => {
                self.outcome = Some(Outcome::Message(message.into()));
                return false;
            }
            Verdict::Confirm(summary) => {
                if !self.confirm(&summary) {
                    self.outcome = Some(if self.cancel.load(Ordering::SeqCst) {
                        Outcome::Cancelled
                    } else {
                        Outcome::Message("Tudo bem, não fiz isso.".into())
                    });
                    return false;
                }
            }
        }

        let status = self.describe(&line);
        if !std::mem::take(&mut self.noted) && matches!(line, Line::Click { .. } | Line::Drag { .. } | Line::Open(_) | Line::OpenUrl(_)) {
            cursor::note(&i18n::tr(&status));
        }
        set_status(self.state, &status);
        let result = self.execute(&line, spots);
        let mut entry = line.redacted(snapshot);
        if result.is_err() {
            entry += " (failed)";
        }
        self.history.push(entry);
        self.steps += 1;
        self.round_actions += 1;
        let settle = match line {
            Line::Open(_) | Line::OpenUrl(_) => 1200,
            Line::Wait(_) => 0,
            _ => 350,
        };
        if !uia::settle(settle, || self.cancelled()) {
            self.outcome = Some(Outcome::Cancelled);
            return false;
        }
        // The action moved to another window (a dialog, an app it opened): look again there.
        let front = uia::root(uia::foreground());
        if front != 0 && front != self.hwnd && uia::window_process(front) != self.own {
            self.hwnd = front;
            self.end_round = true;
            return false;
        }
        if result.is_err() {
            self.end_round = true;
            return false;
        }
        true
    }
}


/// Reads the plan as it streams and hands each closed line to the turn.
fn feed(turn: &mut Turn<'_>, buffer: &mut String, piece: &str) -> bool {
    buffer.push_str(piece);
    let mut from = 0;
    while let Some(pos) = buffer[from..].find('\n').map(|p| p + from) {
        if !planner::quotes_closed(&buffer[..pos]) {
            from = pos + 1;
            continue;
        }
        let line: String = buffer.drain(..=pos).collect();
        from = 0;
        if !turn.handle(line.trim_end_matches(['\r', '\n'])) {
            return false;
        }
    }
    true
}

fn run(request: String, target: isize, state: &Arc<Mutex<State>>, cancel: &Arc<AtomicBool>, chain: Vec<(llm::Kind, &'static str)>, pill: isize) -> Outcome {
    uia::init_thread();
    let observer = match uia::Observer::new() {
        Ok(o) => o,
        Err(_) => return Outcome::Message("Não consegui ler a tela (UI Automation indisponível).".into()),
    };
    let _pointer = cursor::Session::start();
    let _border = prefs::screen_border().then(border::Session::start);
    let decider = roster::decider();
    let extras = planner::Extras {
        reactions: prefs::reactions(),
        remember: prefs::memory_auto(),
        connections: connections::connected().into_iter().map(|s| s.id()).collect(),
        email: connections::email_from().is_some(),
        whatsapp: connections::contacts().into_iter().map(|c| c.name).collect(),
        locator: decider.is_some(),
        mcp_tools: crate::mcp::prompt_list(),
    };
    let (facts, skills) = notes::for_prompt();
    let saved_notes = planner::Notes { facts, skills };
    let own = uia::own_process();
    let hwnd = if target != 0 && uia::is_window(target) && uia::window_process(target) != own { uia::root(target) } else { 0 };
    if hwnd != 0 {
        uia::activate(hwnd);
    }
    let mut turn = Turn {
        request,
        state,
        cancel,
        observer: &observer,
        pill,
        own,
        hwnd,
        live: None,
        picture: None,
        sight: Sight::default(),
        decider,
        lines: 0,
        history: Vec::new(),
        tool_results: Vec::new(),
        steps: 0,
        deadline: Instant::now() + Duration::from_secs(planner::TURN_SECONDS),
        marked: HashSet::new(),
        guards: crate::safeguards::load(),
        noted: false,
        tainted: false,
        round_actions: 0,
        invalid: 0,
        end_round: false,
        outcome: None,
    };
    let system = planner::system_prompt(&extras);
    // The provider that answered last keeps the turn; a failure before any line moves on.
    let mut current = 0usize;
    for round in 0..MAX_ROUNDS {
        if turn.cancelled() {
            return Outcome::Cancelled;
        }
        if Instant::now() >= turn.deadline {
            return Outcome::Message("Passei de 90 segundos neste pedido e parei.".into());
        }
        turn.observe();
        set_status(state, "Pensando…");
        let snapshot = turn.snapshot();
        let stay_home = planner::picture_can_stay_home(&turn.request, &snapshot);
        let mut first_failure: Option<String> = None;
        let result = loop {
            let (kind, name) = chain[current];
            let (model, mut effort) = crate::models::choice(name);
            // After the first round the planner mostly checks what its actions did: little to think.
            if round > 0 && matches!(effort.as_str(), "medium" | "high" | "xhigh") {
                effort = "low".into();
            }
            let picture = turn.picture.as_ref().filter(|_| !stay_home && llm::sees_images(kind, &model)).cloned();
            turn.sight = Sight { picture: picture.as_ref().map(|p| (p.width, p.height)), locator: turn.decider.is_some() };
            let prompt = planner::user_prompt(&turn.request, &snapshot, &turn.history, round > 0, &saved_notes, turn.sight.picture) + &planner::tools_block(&turn.tool_results);
            turn.round_actions = 0;
            turn.invalid = 0;
            turn.end_round = false;
            turn.lines = 0;
            let mut buffer = String::new();
            let result = {
                let mut on_text = |piece: &str| feed(&mut turn, &mut buffer, piece);
                llm::stream(kind, &model, &effort, &system, &prompt, picture.as_ref(), cancel, &mut on_text)
            };
            if turn.outcome.is_none() && !turn.end_round && !buffer.trim().is_empty() {
                let rest = std::mem::take(&mut buffer);
                turn.handle(rest.trim());
            }
            match result {
                Err(f) if !cancel.load(Ordering::SeqCst) && turn.lines == 0 && turn.outcome.is_none() => {
                    if f.image_refused() {
                        continue;
                    }
                    first_failure.get_or_insert_with(|| f.message.clone());
                    if current + 1 < chain.len() {
                        current += 1;
                        set_status(state, &format!("{} falhou; usando {}…", kind.label(), chain[current].0.label()));
                        continue;
                    }
                    current = 0;
                    break Err(first_failure.unwrap_or(f.message));
                }
                Err(f) => break Err(f.message),
                Ok(()) => break Ok(()),
            }
        };
        if let Some(outcome) = turn.outcome.take() {
            return outcome;
        }
        if cancel.load(Ordering::SeqCst) {
            return Outcome::Cancelled;
        }
        if let Err(message) = result {
            return Outcome::Message(message);
        }
        if turn.round_actions == 0 && !turn.end_round {
            return if round == 0 {
                Outcome::Message("Não entendi o que fazer aqui. Tente dizer de outro jeito.".into())
            } else {
                Outcome::Done
            };
        }
    }
    Outcome::Done
}