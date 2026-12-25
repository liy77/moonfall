//! Ajustes › Conexões: Slack, Discord and Microsoft Teams through incoming webhooks, e-mail
//! through SMTP with an app password, and WhatsApp through its own app with the message ready.
//! Webhook addresses and the SMTP login are secrets: they live in the Windows Credential
//! Manager, only their start and length are ever shown, and they reach curl.exe through its
//! config on stdin, never the command line. The agent sends only after the person confirms the
//! exact message in the pill; WhatsApp even then waits for the person to press send.

use crate::llm::config_string;
use crate::providers::{cred_delete, cred_read, cred_write};
use mui_runtime::native::SignalBridge;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MESSAGE_MAX: usize = 1_800;
const SUBJECT_MAX: usize = 140;
const EMAIL_CREDENTIAL: &str = "email-smtp";
pub const CONTACTS_MAX: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Service {
    Slack,
    Discord,
    Teams,
}

impl Service {
    pub const ALL: [Service; 3] = [Service::Slack, Service::Discord, Service::Teams];

    pub fn id(self) -> &'static str {
        match self {
            Service::Slack => "slack",
            Service::Discord => "discord",
            Service::Teams => "teams",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Service::Slack => "Slack",
            Service::Discord => "Discord",
            Service::Teams => "Microsoft Teams",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id.to_ascii_lowercase())
    }

    fn credential(self) -> &'static str {
        match self {
            Service::Slack => "slack-webhook",
            Service::Discord => "discord-webhook",
            Service::Teams => "teams-webhook",
        }
    }

    fn signal(self, suffix: &str) -> String {
        format!("{}{suffix}", self.id())
    }

    fn valid(self, url: &str) -> bool {
        if !url.chars().all(|c| c.is_ascii_graphic()) || url.len() >= 900 {
            return false;
        }
        match self {
            Service::Slack => url.starts_with("https://hooks.slack.com/services/") || url.starts_with("https://hooks.slack.com/workflows/"),
            Service::Discord => ["https://discord.com/api/webhooks/", "https://discordapp.com/api/webhooks/", "https://ptb.discord.com/api/webhooks/", "https://canary.discord.com/api/webhooks/"]
                .iter()
                .any(|p| url.starts_with(p)),
            // Teams Workflows (Power Automate) and the older Office 365 connectors.
            Service::Teams => {
                let Some(rest) = url.strip_prefix("https://") else { return false };
                let host = rest.split(['/', '?', '#']).next().unwrap_or("");
                let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
                let path = &rest[rest.find('/').unwrap_or(rest.len())..];
                (host.ends_with(".logic.azure.com") && path.contains("/workflows/"))
                    || (host.ends_with(".api.powerplatform.com") && path.contains("/workflows/"))
                    || (host.ends_with(".webhook.office.com") && path.starts_with("/webhookb2/"))
            }
        }
    }

    fn help(self) -> &'static str {
        match self {
            Service::Slack => "Esse não parece um webhook do Slack (começa com https://hooks.slack.com/).",
            Service::Discord => "Esse não parece um webhook do Discord (começa com https://discord.com/api/webhooks/).",
            Service::Teams => "Esse não parece um webhook do Teams (um fluxo do Workflows em logic.azure.com ou powerplatform.com).",
        }
    }
}

fn url(service: Service) -> Option<String> {
    cred_read(service.credential()).map(|u| u.trim().to_owned()).filter(|u| service.valid(u))
}

/// The webhook services with a saved address, for the planner.
pub fn connected() -> Vec<Service> {
    Service::ALL.into_iter().filter(|s| url(*s).is_some()).collect()
}

/// "Conectado (hooks.slack.com/servi…, 81 caracteres)": the start and the length only.
fn status(service: Service) -> String {
    match url(service) {
        Some(u) => {
            let start: String = u.trim_start_matches("https://").chars().take(18).collect();
            format!("Conectado ({start}…, {} caracteres)", u.len())
        }
        None => "Não conectado".into(),
    }
}

fn body(service: Service, text: &str) -> String {
    let text: String = text.chars().take(MESSAGE_MAX).collect();
    match service {
        // Slack reads <!channel> and <@id> as mentions: the person's text stays plain.
        Service::Slack => serde_json::json!({ "text": text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }),
        // Discord: no @everyone, role or user pings from a message the agent writes.
        Service::Discord => serde_json::json!({ "content": text, "allowed_mentions": { "parse": [] } }),
        // Teams Workflows post an Adaptive Card; a TextBlock has no mentions.
        Service::Teams => serde_json::json!({
            "type": "message",
            "attachments": [{
                "contentType": "application/vnd.microsoft.card.adaptive",
                "contentUrl": null,
                "content": {
                    "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
                    "type": "AdaptiveCard",
                    "version": "1.4",
                    "body": [{ "type": "TextBlock", "text": text, "wrap": true }]
                }
            }]
        }),
    }
    .to_string()
}

fn curl() -> Command {
    let mut command = Command::new("curl.exe");
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    crate::platform::no_window(&mut command);
    command
}

/// Runs curl with `config` on stdin; its stdout and exit code.
fn run_curl(mut command: Command, config: &str, name: &str) -> Result<(String, i32), String> {
    let mut child = command.spawn().map_err(|_| "curl.exe não encontrado neste PC.".to_owned())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let output = child.wait_with_output().map_err(|_| format!("Não consegui falar com o {name}."))?;
    Ok((String::from_utf8_lossy(&output.stdout).trim().to_owned(), output.status.code().unwrap_or(-1)))
}

/// Sends `text` to the service's channel. Errors never carry the address.
pub fn post(service: Service, text: &str) -> Result<(), String> {
    let Some(address) = url(service) else {
        return Err(format!("O {} não está conectado. Conecte em Ajustes › Conexões.", service.name()));
    };
    let config = format!(
        "url = {}\nheader = \"Content-Type: application/json\"\ndata-binary = {}\n",
        config_string(&address),
        config_string(&body(service, text)),
    );
    let mut command = curl();
    command.args(["-sS", "--max-time", "15", "--connect-timeout", "8", "-o", "NUL", "-w", "%{http_code}", "-K", "-"]);
    let (out, _) = run_curl(command, &config, service.name())?;
    let code: u16 = out.parse().unwrap_or(0);
    match code {
        200..=299 => Ok(()),
        0 => Err(format!("Sem resposta do {}. Verifique sua internet.", service.name())),
        401 | 403 | 404 | 410 => Err(format!("O {} recusou o webhook. Gere outro e conecte de novo.", service.name())),
        429 => Err(format!("O {} pediu para esperar um pouco antes de enviar de novo.", service.name())),
        c => Err(format!("O {} respondeu HTTP {c}.", service.name())),
    }
}

// ------------------------------------------------------------------------------------ E-mail

/// The SMTP login, kept whole in the Credential Manager.
#[derive(Clone, Debug, PartialEq)]
struct Mail {
    server: String,
    from: String,
    password: String,
}

/// A plain address: no display name, no spaces, nothing that could add a header.
pub fn valid_address(address: &str) -> bool {
    let Some((user, domain)) = address.split_once('@') else { return false };
    address.len() <= 254
        && !user.is_empty()
        && user.chars().all(|c| c.is_ascii_alphanumeric() || "._%+-'".contains(c))
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// "smtp.gmail.com" or "smtp.office365.com:587" → the curl URL: implicit TLS on 465, STARTTLS
/// (required) on any other port.
fn smtp_url(server: &str) -> Option<String> {
    let server = server.trim().trim_start_matches("smtps://").trim_start_matches("smtp://").trim_end_matches('/');
    let (host, port) = match server.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok()?),
        None => (server, 465),
    };
    let host_ok = host.len() >= 3 && host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if !host_ok || port == 0 {
        return None;
    }
    Some(if port == 465 { format!("smtps://{host}:{port}") } else { format!("smtp://{host}:{port}") })
}

fn mail() -> Option<Mail> {
    let saved: serde_json::Value = serde_json::from_str(&cred_read(EMAIL_CREDENTIAL)?).ok()?;
    let field = |k: &str| saved.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let mail = Mail { server: field("server"), from: field("from"), password: field("password") };
    (smtp_url(&mail.server).is_some() && valid_address(&mail.from) && !mail.password.is_empty()).then_some(mail)
}

/// The sender address when e-mail is connected, for the planner ("me").
pub fn email_from() -> Option<String> {
    mail().map(|m| m.from)
}

fn email_status() -> String {
    match mail() {
        Some(m) => format!("Conectado como {} ({})", m.from, m.server),
        None => "Não conectado".into(),
    }
}

fn base64_lines(bytes: &[u8]) -> String {
    let encoded = crate::capture::base64(bytes);
    let mut out = String::with_capacity(encoded.len() + encoded.len() / 76 * 2);
    for (i, c) in encoded.chars().enumerate() {
        if i > 0 && i % 76 == 0 {
            out.push_str("\r\n");
        }
        out.push(c);
    }
    out
}

/// The message as UTF-8 text in base64, with the subject as an encoded word: nothing the agent
/// writes can become a header.
fn message(from: &str, to: &str, subject: &str, text: &str) -> String {
    let subject: String = subject.chars().filter(|c| !c.is_control()).take(SUBJECT_MAX).collect();
    let text: String = text.chars().take(MESSAGE_MAX * 4).collect::<String>().replace("\r\n", "\n").replace('\n', "\r\n");
    format!(
        "From: <{from}>\r\nTo: <{to}>\r\nSubject: =?UTF-8?B?{}?=\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\nX-Mailer: Versailles\r\n\r\n{}\r\n",
        crate::capture::base64(subject.as_bytes()),
        base64_lines(text.as_bytes()),
    )
}

/// Sends an e-mail from the connected account. Errors never carry the password.
pub fn send_email(to: &str, subject: &str, text: &str) -> Result<(), String> {
    let Some(mail) = mail() else {
        return Err("O e-mail não está conectado. Conecte em Ajustes › Conexões.".into());
    };
    let to = if to.eq_ignore_ascii_case("me") { mail.from.clone() } else { to.trim().to_owned() };
    if !valid_address(&to) {
        return Err("Esse endereço de e-mail não parece válido.".into());
    }
    let url = smtp_url(&mail.server).ok_or("O servidor SMTP salvo não é válido.")?;
    // curl reads its config, with the login, from stdin, so the message goes in a file of its own
    // that is removed right after.
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let path = std::env::temp_dir().join(format!("versailles-mail-{}-{nanos}.eml", std::process::id()));
    std::fs::write(&path, message(&mail.from, &to, subject, text)).map_err(|_| "Não consegui preparar o e-mail.".to_owned())?;
    let config = format!(
        "url = {}\nmail-from = {}\nmail-rcpt = {}\nuser = {}\nupload-file = {}\nssl-reqd\n",
        config_string(&url),
        config_string(&mail.from),
        config_string(&to),
        config_string(&format!("{}:{}", mail.from, mail.password)),
        config_string(&path.to_string_lossy()),
    );
    let mut command = curl();
    command.args(["-sS", "--max-time", "30", "--connect-timeout", "10", "-K", "-"]);
    let result = run_curl(command, &config, "servidor de e-mail");
    let _ = std::fs::remove_file(&path);
    let (_, code) = result?;
    match code {
        0 => Ok(()),
        67 => Err("O servidor recusou o login. Use uma senha de app, não a senha normal da conta.".into()),
        6 | 7 => Err("Não encontrei o servidor SMTP. Confira o endereço e a porta.".into()),
        28 => Err("O servidor de e-mail não respondeu a tempo.".into()),
        35 | 60 | 64 => Err("A conexão segura com o servidor falhou. Tente a porta 465 ou 587.".into()),
        55 | 26 => Err("O servidor recusou a mensagem.".into()),
        c => Err(format!("O envio do e-mail falhou (curl {c}).")),
    }
}

// ----------------------------------------------------------------------------------- WhatsApp

#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    pub name: String,
    /// Digits with the country code, as WhatsApp wants them.
    pub phone: String,
}

fn contacts_path() -> std::path::PathBuf {
    crate::tray::data_dir().join("whatsapp.json")
}

pub fn contacts() -> Vec<Contact> {
    let Ok(text) = std::fs::read_to_string(contacts_path()) else { return Vec::new() };
    let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    list.iter()
        .filter_map(|c| {
            let name = c.get("name")?.as_str()?.trim().to_owned();
            let phone = phone_digits(c.get("phone")?.as_str()?)?;
            (!name.is_empty()).then_some(Contact { name, phone })
        })
        .take(CONTACTS_MAX)
        .collect()
}

fn save_contacts(list: &[Contact]) -> bool {
    let value: Vec<_> = list.iter().map(|c| serde_json::json!({ "name": c.name, "phone": c.phone })).collect();
    let _ = std::fs::create_dir_all(crate::tray::data_dir());
    std::fs::write(contacts_path(), serde_json::Value::Array(value).to_string()).is_ok()
}

/// "+55 (11) 98765-4321" → "5511987654321"; WhatsApp numbers have 8 to 15 digits.
pub fn phone_digits(raw: &str) -> Option<String> {
    if raw.chars().any(|c| !(c.is_ascii_digit() || " +-().".contains(c))) {
        return None;
    }
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    (8..=15).contains(&digits.len()).then_some(digits)
}

/// The saved contact a name means: same name, then the only one that starts with it.
pub fn find_contact(name: &str) -> Option<Contact> {
    let wanted = crate::safety::fold(name.trim());
    let list = contacts();
    if let Some(c) = list.iter().find(|c| crate::safety::fold(&c.name) == wanted) {
        return Some(c.clone());
    }
    let starts: Vec<_> = list.iter().filter(|c| crate::safety::fold(&c.name).starts_with(&wanted)).collect();
    (starts.len() == 1 && !wanted.is_empty()).then(|| starts[0].clone())
}

fn percent(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The WhatsApp app when installed, otherwise WhatsApp Web through wa.me.
fn whatsapp_installed() -> bool {
    crate::fastpath::protocol_handler("whatsapp", 2).is_some()
}

/// Opens the chat with the message typed in; the person reviews it and presses send.
pub fn open_whatsapp(contact: &Contact, text: &str) -> Result<(), String> {
    let text: String = text.chars().take(MESSAGE_MAX).collect();
    let link = if whatsapp_installed() {
        format!("whatsapp://send?phone={}&text={}", contact.phone, percent(&text))
    } else {
        format!("https://wa.me/{}?text={}", contact.phone, percent(&text))
    };
    if crate::fastpath::launch(&link) {
        Ok(())
    } else {
        Err("Não consegui abrir o WhatsApp neste PC.".into())
    }
}

/// "+55 11 9••••-4321": enough to recognize, not the whole number.
fn masked(phone: &str) -> String {
    let n = phone.len();
    let tail = &phone[n.saturating_sub(4)..];
    let head = &phone[..n.min(4).min(n.saturating_sub(4))];
    format!("+{head} •••• {tail}")
}

// ----------------------------------------------------------------------------------------- UI

type Slot = Arc<Mutex<Option<Result<(), String>>>>;

#[derive(Default)]
pub struct ConnectionsHost {
    initialized: bool,
    tests: [Option<Slot>; 3],
    email_test: Option<Slot>,
}

fn take(slot: &Option<Slot>) -> Option<Result<(), String>> {
    slot.as_ref().and_then(|s| s.lock().ok().and_then(|mut g| g.take()))
}

fn spawn(job: impl FnOnce() -> Result<(), String> + Send + 'static) -> Slot {
    let slot: Slot = Arc::new(Mutex::new(None));
    let out = slot.clone();
    std::thread::spawn(move || {
        let result = job();
        if let Ok(mut g) = out.lock() {
            *g = Some(result);
        }
    });
    slot
}

impl ConnectionsHost {
    fn show(b: &mut SignalBridge<'_>, service: Service) {
        b.set_i32(&service.signal("On"), i32::from(url(service).is_some()));
        b.set(&service.signal("Status"), status(service));
    }

    fn show_email(b: &mut SignalBridge<'_>) {
        let saved = mail();
        b.set_i32("emailOn", i32::from(saved.is_some()));
        b.set("emailStatus", email_status());
        if let Some(m) = saved {
            b.set("emailServer", m.server);
            b.set("emailFrom", m.from);
        }
    }

    fn show_whatsapp(b: &mut SignalBridge<'_>) {
        let list = contacts();
        b.set_i32("waCount", list.len() as i32);
        b.set_i32("waOn", i32::from(!list.is_empty()));
        for i in 0..CONTACTS_MAX {
            let (name, phone) = list.get(i).map(|c| (c.name.clone(), masked(&c.phone))).unwrap_or_default();
            b.set(&format!("waN{}", i + 1), name);
            b.set(&format!("waP{}", i + 1), phone);
        }
        let status = match list.len() {
            0 => "Nenhum contato".to_owned(),
            1 => "1 contato".to_owned(),
            n => format!("{n} contatos"),
        };
        b.set("waStatus", status);
        b.set(
            "waApp",
            if whatsapp_installed() {
                "Abre no app do WhatsApp deste PC, com a mensagem pronta. Você confere e aperta enviar."
            } else {
                "O app do WhatsApp não está instalado: abre o WhatsApp Web (wa.me) no navegador, com a mensagem pronta."
            },
        );
    }

    pub fn tick(&mut self, b: &mut SignalBridge<'_>) {
        if !self.initialized {
            self.initialized = true;
            for s in Service::ALL {
                Self::show(b, s);
                b.set(&s.signal("Note"), "");
            }
            Self::show_email(b);
            Self::show_whatsapp(b);
            b.set("emailNote", "");
            b.set("waNote", "");
        }
        for (i, service) in Service::ALL.into_iter().enumerate() {
            let action_signal = service.signal("Action");
            let action = b.get_i32(&action_signal);
            if action != 0 {
                b.set_i32(&action_signal, 0);
                let note_signal = service.signal("Note");
                match action {
                    1 => {
                        let typed = b.get(&service.signal("Url")).unwrap_or_default().trim().to_owned();
                        b.set(&service.signal("Url"), "");
                        if !service.valid(&typed) {
                            b.set(&note_signal, service.help());
                        } else if cred_write(service.credential(), &typed) {
                            b.set(&note_signal, "Conectado. Use “Enviar teste” para conferir.");
                        } else {
                            b.set(&note_signal, "Não foi possível salvar no Gerenciador de Credenciais.");
                        }
                    }
                    2 if self.tests[i].is_none() => {
                        if url(service).is_none() {
                            b.set(&note_signal, "Cole o webhook e clique em Conectar primeiro.");
                        } else {
                            b.set(&note_signal, "Enviando teste…");
                            let message = crate::i18n::tr("Versailles conectado. Este é um teste.");
                            self.tests[i] = Some(spawn(move || post(service, &message)));
                        }
                    }
                    3 => {
                        cred_delete(service.credential());
                        b.set(&note_signal, "Desconectado. O webhook foi apagado deste PC.");
                    }
                    _ => {}
                }
                Self::show(b, service);
            }
            if self.tests[i].is_some() {
                match take(&self.tests[i]) {
                    Some(result) => {
                        self.tests[i] = None;
                        let note = match result {
                            Ok(()) => format!("Teste enviado ao {}.", service.name()),
                            Err(e) => e,
                        };
                        b.set(&service.signal("Note"), note);
                    }
                    None => b.keep_animating(),
                }
            }
        }
        self.tick_email(b);
        self.tick_whatsapp(b);
    }

    fn tick_email(&mut self, b: &mut SignalBridge<'_>) {
        let action = b.get_i32("emailAction");
        if action != 0 {
            b.set_i32("emailAction", 0);
            match action {
                1 => {
                    let server = b.get("emailServer").unwrap_or_default().trim().to_owned();
                    let from = b.get("emailFrom").unwrap_or_default().trim().to_owned();
                    let typed = b.get("emailPass").unwrap_or_default();
                    // Gmail shows app passwords in groups of four letters.
                    let password: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
                    let password = if password.is_empty() { mail().map(|m| m.password).unwrap_or_default() } else { password };
                    b.set("emailPass", "");
                    let note = if smtp_url(&server).is_none() {
                        "Servidor SMTP inválido. Exemplo: smtp.gmail.com ou smtp.office365.com:587."
                    } else if !valid_address(&from) {
                        "Esse endereço de e-mail não parece válido."
                    } else if password.is_empty() {
                        "Cole a senha de app da sua conta."
                    } else {
                        let saved = serde_json::json!({ "server": server, "from": from, "password": password }).to_string();
                        if cred_write(EMAIL_CREDENTIAL, &saved) {
                            "Conectado. Use “Enviar teste” para mandar um e-mail para você mesmo."
                        } else {
                            "Não foi possível salvar no Gerenciador de Credenciais."
                        }
                    };
                    b.set("emailNote", note);
                }
                2 if self.email_test.is_none() => {
                    if mail().is_none() {
                        b.set("emailNote", "Preencha os campos e clique em Conectar primeiro.");
                    } else {
                        b.set("emailNote", "Enviando teste…");
                        let subject = crate::i18n::tr("Versailles conectado");
                        let text = crate::i18n::tr("Versailles conectado. Este é um teste.");
                        self.email_test = Some(spawn(move || send_email("me", &subject, &text)));
                    }
                }
                3 => {
                    cred_delete(EMAIL_CREDENTIAL);
                    b.set("emailNote", "Desconectado. O login foi apagado deste PC.");
                }
                _ => {}
            }
            Self::show_email(b);
        }
        if self.email_test.is_some() {
            match take(&self.email_test) {
                Some(result) => {
                    self.email_test = None;
                    let note = match result {
                        Ok(()) => "Teste enviado. Confira sua caixa de entrada.".to_owned(),
                        Err(e) => e,
                    };
                    b.set("emailNote", note);
                }
                None => b.keep_animating(),
            }
        }
    }

    fn tick_whatsapp(&mut self, b: &mut SignalBridge<'_>) {
        let action = b.get_i32("waAction");
        if action == 0 {
            return;
        }
        b.set_i32("waAction", 0);
        let mut list = contacts();
        let note = match action {
            1 => {
                let name = b.get("waName").unwrap_or_default().trim().to_owned();
                let phone = b.get("waPhone").unwrap_or_default();
                match phone_digits(&phone) {
                    _ if name.is_empty() => "Escreva o nome do contato.".to_owned(),
                    None => "Número inválido. Use o código do país, como +55 11 98765-4321.".to_owned(),
                    _ if list.len() >= CONTACTS_MAX => format!("Cabem até {CONTACTS_MAX} contatos. Remova um primeiro."),
                    Some(digits) => {
                        list.retain(|c| crate::safety::fold(&c.name) != crate::safety::fold(&name));
                        list.push(Contact { name: name.chars().take(40).collect(), phone: digits });
                        b.set("waName", "");
                        b.set("waPhone", "");
                        if save_contacts(&list) { "Contato salvo.".to_owned() } else { "Não consegui salvar o contato.".to_owned() }
                    }
                }
            }
            n @ 11..=16 => {
                let index = (n - 11) as usize;
                if index < list.len() {
                    list.remove(index);
                    save_contacts(&list);
                }
                "Contato removido.".to_owned()
            }
            _ => String::new(),
        };
        b.set("waNote", note);
        Self::show_whatsapp(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_webhooks_and_plain_text() {
        assert!(Service::Slack.valid("https://hooks.slack.com/services/T000/B000/XXXX"));
        assert!(!Service::Slack.valid("https://evil.example/hooks.slack.com/services/x"));
        assert!(Service::Discord.valid("https://discord.com/api/webhooks/1/abc"));
        assert!(!Service::Discord.valid("http://discord.com/api/webhooks/1/abc"));
        assert!(!Service::Discord.valid("https://discord.com/api/webhooks/1/a b"));
        let slack = body(Service::Slack, "oi <!channel> & tchau");
        assert!(slack.contains("&lt;!channel&gt;") && slack.contains("&amp;"), "{slack}");
        let discord = body(Service::Discord, "@everyone oi");
        assert!(discord.contains("\"parse\":[]"), "{discord}");
        assert_eq!(Service::from_id("Slack"), Some(Service::Slack));
    }

    #[test]
    fn teams_workflows_and_adaptive_card() {
        assert!(Service::Teams.valid("https://prod-12.westus.logic.azure.com:443/workflows/abc/triggers/manual/paths/invoke?api-version=2016-06-01&sig=x"));
        assert!(Service::Teams.valid("https://default1.environment.api.powerplatform.com:443/powerautomate/automations/direct/workflows/abc/triggers/manual/paths/invoke?sig=x"));
        assert!(Service::Teams.valid("https://contoso.webhook.office.com/webhookb2/abc/IncomingWebhook/def"));
        assert!(!Service::Teams.valid("https://logic.azure.com.evil.example/workflows/x"));
        assert!(!Service::Teams.valid("https://evil.example/?x=.logic.azure.com/workflows/"));
        let card: serde_json::Value = serde_json::from_str(&body(Service::Teams, "Reunião às 15h")).unwrap();
        assert_eq!(card["attachments"][0]["content"]["body"][0]["text"], "Reunião às 15h");
        assert_eq!(card["attachments"][0]["contentType"], "application/vnd.microsoft.card.adaptive");
    }

    #[test]
    fn email_addresses_servers_and_headers() {
        assert!(valid_address("ana.souza+work@gmail.com"));
        assert!(!valid_address("Ana <ana@x.com>"));
        assert!(!valid_address("ana@x.com\r\nBcc: y@z.com"));
        assert!(!valid_address("ana@localhost"));
        assert_eq!(smtp_url("smtp.gmail.com").as_deref(), Some("smtps://smtp.gmail.com:465"));
        assert_eq!(smtp_url("smtp.office365.com:587").as_deref(), Some("smtp://smtp.office365.com:587"));
        assert_eq!(smtp_url("smtp.gmail.com; rm"), None);
        let m = message("a@x.com", "b@y.com", "Oi\r\nBcc: c@z.com", "Olá,\nmundo");
        let headers = m.split("\r\n\r\n").next().unwrap();
        assert!(!headers.contains("Bcc"), "{headers}");
        assert!(headers.contains("Subject: =?UTF-8?B?"));
        assert!(m.contains(&crate::capture::base64("Olá,\r\nmundo".as_bytes())));
    }

    #[test]
    fn whatsapp_numbers_and_links() {
        assert_eq!(phone_digits("+55 (11) 98765-4321").as_deref(), Some("5511987654321"));
        assert_eq!(phone_digits("1234"), None);
        assert_eq!(phone_digits("+55 11 9876a"), None);
        assert_eq!(percent("Oi, tudo bem? 15h&"), "Oi%2C%20tudo%20bem%3F%2015h%26");
        assert_eq!(masked("5511987654321"), "+5511 •••• 4321");
    }
}
