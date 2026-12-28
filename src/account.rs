//! Signing in to Google and Microsoft, and keeping the result safe.
//!
//! - The sign-in page opens in the person's own browser. Dunes never sees a password.
//! - Authorization code flow with PKCE (S256), a random `state`, and a listener that only
//!   this PC can reach, on a random port, for one answer and at most five minutes.
//! - Tokens are encrypted by Windows for this user (DPAPI) before they touch the disk and
//!   go to nobody but the provider that issued them, over TLS, without following redirects.
//! - Each service asks for the narrowest permission that does the job.
use crate::{
    creator::{receive, session, strict, Handle},
    draw::wide,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream},
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Mutex,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::LocalFree, Networking::WinHttp::*, Security::Cryptography::*,
};

/// Text that is wiped from memory when it is no longer needed.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Secret(String);
impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }
    pub fn show(&self) -> &str {
        &self.0
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        // SAFETY: zeroes are valid UTF-8, and nobody else can hold the buffer here.
        for b in unsafe { self.0.as_bytes_mut() } {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
    }
}
/// Never print a secret, not even by accident.
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    Google,
    Microsoft,
    /// Teams chats need a work or school account and their own consent.
    Teams,
}
use Service::*;
pub const SERVICES: [Service; 3] = [Google, Microsoft, Teams];
impl Service {
    pub fn name(self) -> &'static str {
        match self {
            Google => "Google",
            Microsoft => "Outlook",
            Teams => "Teams",
        }
    }
    fn sign_in(self) -> (&'static str, &'static str) {
        match self {
            Google => ("accounts.google.com", "/o/oauth2/v2/auth"),
            Microsoft => ("login.microsoftonline.com", "/common/oauth2/v2.0/authorize"),
            Teams => (
                "login.microsoftonline.com",
                "/organizations/oauth2/v2.0/authorize",
            ),
        }
    }
    fn token(self) -> (&'static str, &'static str) {
        match self {
            Google => ("oauth2.googleapis.com", "/token"),
            Microsoft => ("login.microsoftonline.com", "/common/oauth2/v2.0/token"),
            Teams => (
                "login.microsoftonline.com",
                "/organizations/oauth2/v2.0/token",
            ),
        }
    }
    /// The only servers that ever receive this service's token.
    fn hosts(self) -> &'static [&'static str] {
        match self {
            Google => &["gmail.googleapis.com", "www.googleapis.com"],
            Microsoft | Teams => &["graph.microsoft.com"],
        }
    }
    /// Mail headers but never bodies, calendars without write access, and sending. The list
    /// of calendars is optional: without it, only the main one shows.
    fn scopes(self) -> &'static str {
        match self {
            Google => "openid email https://www.googleapis.com/auth/gmail.metadata https://www.googleapis.com/auth/gmail.send https://www.googleapis.com/auth/calendar.events.readonly https://www.googleapis.com/auth/calendar.calendarlist.readonly",
            Microsoft => "openid email offline_access https://graph.microsoft.com/User.Read https://graph.microsoft.com/Mail.ReadBasic https://graph.microsoft.com/Mail.Send https://graph.microsoft.com/Calendars.Read",
            Teams => "openid email offline_access https://graph.microsoft.com/User.Read https://graph.microsoft.com/Chat.Read https://graph.microsoft.com/ChatMessage.Send",
        }
    }
    /// Teams shares the app registration of Microsoft.
    fn app(self) -> Service {
        if self == Teams {
            Microsoft
        } else {
            self
        }
    }
}

/// The registration that tells a provider which app is asking.
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
struct Registration {
    id: String,
    /// Google gives desktop apps one too. It is not confidential, but still kept encrypted.
    #[serde(default)]
    secret: Secret,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
struct Account {
    service: Service,
    who: String,
    /// The person's ID at Microsoft, which tells their own messages apart.
    #[serde(default)]
    me: String,
    refresh: Secret,
    #[serde(skip)]
    access: Secret,
    /// Unix seconds.
    #[serde(skip)]
    until: i64,
    /// What was allowed. People can untick single permissions.
    #[serde(default)]
    scope: String,
    /// The provider no longer accepts the sign-in.
    #[serde(default)]
    lapsed: bool,
}
impl Account {
    fn may(&self, part: &str) -> bool {
        self.scope.split_whitespace().any(|s| {
            let s = s.rsplit('/').next().unwrap_or(s);
            s.eq_ignore_ascii_case(part)
        })
    }
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
struct Vault {
    #[serde(default)]
    google: Registration,
    #[serde(default)]
    microsoft: Registration,
    #[serde(default)]
    accounts: Vec<Account>,
}
impl Vault {
    fn app(&mut self, s: Service) -> &mut Registration {
        if s.app() == Google {
            &mut self.google
        } else {
            &mut self.microsoft
        }
    }
}
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Step {
    #[default]
    Idle,
    /// The browser is open.
    Waiting(Service),
    Failed(Service, String),
}
struct State {
    vault: Option<Vault>,
    step: Step,
}
static STATE: Mutex<State> = Mutex::new(State {
    vault: None,
    step: Step::Idle,
});
/// Counts sign-in attempts. A newer one ends those before it.
static TURN: AtomicU64 = AtomicU64::new(0);

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
fn file() -> PathBuf {
    let mut p = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    p.push("Dunes");
    p.push("accounts.dat");
    p
}
fn with<T>(f: impl FnOnce(&mut Vault, &mut Step) -> T) -> T {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if s.vault.is_none() {
        s.vault = Some(read().unwrap_or_default());
    }
    let State { vault, step } = &mut *s;
    f(vault.as_mut().unwrap(), step)
}
fn read() -> Option<Vault> {
    // Tests never open the real file.
    if cfg!(test) {
        return None;
    }
    let open = protect(&std::fs::read(file()).ok()?, true)?;
    let v = serde_json::from_slice(&open).ok();
    wipe(open);
    v
}
fn wipe(mut b: Vec<u8>) {
    for v in &mut b {
        unsafe { std::ptr::write_volatile(v, 0) };
    }
}
fn keep(v: &Vault) -> Result<(), String> {
    let plain = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    let sealed = protect(&plain, false);
    wipe(plain);
    let sealed = sealed.ok_or("Windows could not encrypt the sign-in")?;
    if cfg!(test) {
        return Ok(());
    }
    let path = file();
    let tmp = path.with_extension("tmp");
    std::fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| std::fs::write(&tmp, sealed))
        .and_then(|_| std::fs::rename(&tmp, &path))
        .map_err(|e| e.to_string())
}
/// Encrypt a key that someone typed in, or read it back. Only this Windows user can.
pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
    protect(data, false)
}
pub fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    protect(data, true)
}
/// Ties the file to this purpose, besides this Windows user.
const SALT: &[u8] = b"Dunes accounts 1";
/// Encrypt for this Windows user, or open what was encrypted that way.
fn protect(data: &[u8], open: bool) -> Option<Vec<u8>> {
    let blob = |b: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: b.len() as u32,
        pbData: b.as_ptr().cast_mut(),
    };
    let (from, salt) = (blob(data), blob(SALT));
    let mut to = blob(&[]);
    to.pbData = null_mut();
    unsafe {
        let quiet = CRYPTPROTECT_UI_FORBIDDEN;
        let ok = if open {
            CryptUnprotectData(&from, null_mut(), &salt, null(), null(), quiet, &mut to)
        } else {
            CryptProtectData(&from, null(), &salt, null(), null(), quiet, &mut to)
        };
        if ok == 0 || to.pbData.is_null() {
            return None;
        }
        let part = std::slice::from_raw_parts_mut(to.pbData, to.cbData as usize);
        let out = part.to_vec();
        for b in part {
            std::ptr::write_volatile(b, 0);
        }
        LocalFree(to.pbData.cast());
        Some(out)
    }
}

pub fn step() -> Step {
    with(|_, s| s.clone())
}
/// Who is signed in, and whether the sign-in lapsed.
pub fn who(s: Service) -> Option<(String, bool)> {
    with(|v, _| {
        let a = v.accounts.iter().find(|a| a.service == s)?;
        Some((a.who.clone(), a.lapsed))
    })
}
/// The ID of who is signed in, where the provider gave one.
pub fn me(s: Service) -> String {
    with(|v, _| {
        let a = v.accounts.iter().find(|a| a.service == s);
        a.map(|a| a.me.clone()).unwrap_or_default()
    })
}
/// Whether anyone is signed in at all.
pub fn any() -> bool {
    with(|v, _| v.accounts.iter().any(|a| !a.lapsed))
}
/// Whether a service may be asked for something. `part` is the last word of a permission.
pub fn may(s: Service, part: &str) -> bool {
    with(|v, _| {
        let mut all = v.accounts.iter();
        all.any(|a| a.service == s && !a.lapsed && a.may(part))
    })
}
/// A build can bring app IDs along, so that nobody who uses it needs their own.
fn registered(v: &mut Vault, s: Service) -> Registration {
    let mine = v.app(s).clone();
    if !mine.id.is_empty() {
        return mine;
    }
    let (id, secret) = if s.app() == Google {
        (
            option_env!("DUNES_GOOGLE_ID"),
            option_env!("DUNES_GOOGLE_SECRET"),
        )
    } else {
        (option_env!("DUNES_MICROSOFT_ID"), None)
    };
    Registration {
        id: id.unwrap_or("").into(),
        secret: Secret::new(secret.unwrap_or("")),
    }
}
/// Whether the app registration for this service is in place.
pub fn ready(s: Service) -> bool {
    with(|v, _| !registered(v, s).id.is_empty())
}
/// Take the registration from the file that Google offers for download.
pub fn register_file(path: &str) -> Result<(), String> {
    let odd = "This is not the file of a Google client";
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > 65536 {
        return Err(odd.into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| odd)?;
    wipe(bytes);
    if v["web"].is_object() {
        return Err("That client is for websites. Create one of type Desktop app".into());
    }
    let v = &v["installed"];
    let id = v["client_id"].as_str().ok_or(odd)?;
    register(Google, id, v["client_secret"].as_str().unwrap_or(""))
}
/// Store an app registration. Only plausible values pass, so a slip of the clipboard does not.
pub fn register(s: Service, id: &str, secret: &str) -> Result<(), String> {
    let (id, secret) = (id.trim(), secret.trim());
    let clean = |v: &str| v.len() < 200 && v.bytes().all(|b| b.is_ascii_graphic());
    let google = s.app() == Google;
    if google && (!clean(id) || !id.ends_with(".apps.googleusercontent.com")) {
        return Err("A Google client ID ends in .apps.googleusercontent.com".into());
    }
    if !google && (!clean(id) || !id.split('-').map(str::len).eq([8, 4, 4, 4, 12])) {
        return Err("A Microsoft client ID looks like 1234abcd-12ab-34cd-…".into());
    }
    if google && (secret.is_empty() || !clean(secret)) {
        return Err("Google also needs the client secret of the desktop app".into());
    }
    with(|v, step| {
        if registered(v, s).id != id {
            // A sign-in belongs to the app that asked for it and cannot move to another.
            for a in &mut v.accounts {
                a.lapsed |= a.service.app() == s.app();
            }
        }
        *v.app(s) = Registration {
            id: id.into(),
            secret: Secret::new(if google { secret } else { "" }),
        };
        *step = Step::Idle;
        keep(v)
    })
}
fn random(n: usize) -> Result<String, String> {
    let mut b = vec![0u8; n];
    let how = BCRYPT_USE_SYSTEM_PREFERRED_RNG;
    if unsafe { BCryptGenRandom(null_mut(), b.as_mut_ptr(), n as u32, how) } != 0 {
        return Err("Windows has no random numbers right now".into());
    }
    Ok(URL_SAFE_NO_PAD.encode(b))
}
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
    }
    out
}
fn unescape(s: &str) -> Option<String> {
    let mut out = vec![];
    let mut b = s.bytes();
    while let Some(v) = b.next() {
        out.push(match v {
            b'%' => {
                let digit = |v: Option<u8>| (v? as char).to_digit(16);
                (digit(b.next())? * 16 + digit(b.next())?) as u8
            }
            b'+' => b' ',
            v => v,
        });
    }
    String::from_utf8(out).ok()
}
fn form(parts: &[(&str, &str)]) -> Secret {
    let mut out = String::new();
    for (k, v) in parts {
        let gap = if out.is_empty() { "" } else { "&" };
        out += &format!("{gap}{k}={}", escape(v));
    }
    Secret::new(out)
}
/// Compare without telling, through timing, how much was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |n, (a, b)| n | (a ^ b)) == 0
}

/// One sign-in, from the address for the browser to the code it brings back.
struct Attempt {
    service: Service,
    id: String,
    doors: Vec<TcpListener>,
    back: String,
    state: String,
    verifier: Secret,
}
impl Attempt {
    fn new(service: Service, id: String) -> Result<Self, String> {
        let shut = |_| "Windows refused a local port for the sign-in".to_string();
        let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(shut)?;
        let port = door.local_addr().map_err(shut)?.port();
        let mut doors = vec![door];
        // Microsoft wants the name localhost, which browsers may look up as IPv6 first.
        let back = if service == Google {
            format!("http://127.0.0.1:{port}")
        } else {
            doors.extend(TcpListener::bind((Ipv6Addr::LOCALHOST, port)));
            format!("http://localhost:{port}")
        };
        for d in &doors {
            d.set_nonblocking(true).map_err(shut)?;
        }
        Ok(Self {
            service,
            id,
            doors,
            back,
            state: random(24)?,
            verifier: Secret::new(random(48)?),
        })
    }
    fn address(&self) -> String {
        let (host, path) = self.service.sign_in();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.show()));
        let mut parts = vec![
            ("client_id", self.id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", &self.back),
            ("scope", self.service.scopes()),
            ("state", &self.state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ];
        if self.service == Google {
            parts.extend([("access_type", "offline"), ("prompt", "consent")]);
        } else {
            parts.push(("prompt", "select_account"));
        }
        format!("https://{host}{path}?{}", form(&parts).show())
    }
    /// Wait for the browser to come back. Anything without the right `state` is turned away.
    fn code(&self, limit: Duration, live: impl Fn() -> bool) -> Result<Secret, String> {
        let begun = Instant::now();
        while begun.elapsed() < limit {
            if !live() {
                return Err("Cancelled".into());
            }
            for door in &self.doors {
                let Ok((mut s, from)) = door.accept() else {
                    continue;
                };
                if !from.ip().is_loopback() {
                    continue;
                }
                let answer = self.hear(&mut s);
                let text = match &answer {
                    Some(a) => page(self.service, a.is_ok()),
                    None => {
                        "HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                            .into()
                    }
                };
                let _ = s.write_all(text.as_bytes());
                let _ = s.shutdown(std::net::Shutdown::Write);
                if let Some(answer) = answer {
                    return answer;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err("Nobody signed in for five minutes".into())
    }
    fn hear(&self, s: &mut TcpStream) -> Option<Result<Secret, String>> {
        s.set_nonblocking(false).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        s.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
        let begun = Instant::now();
        let mut head = vec![];
        let mut buf = [0u8; 2048];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = s.read(&mut buf).ok().filter(|n| *n > 0)?;
            head.extend(&buf[..n]);
            if head.len() > 16384 || begun.elapsed().as_secs() > 4 {
                return None;
            }
        }
        let text = Secret::new(String::from_utf8(head).ok()?);
        let mut lines = text.show().split("\r\n");
        let target = lines.next()?.strip_prefix("GET /?")?.split(' ').next()?;
        // A web page elsewhere could point its own name at this PC. The name gives it away.
        let host = lines.find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("host").then(|| v.trim())
        })?;
        if format!("http://{host}") != self.back {
            return None;
        }
        let get = |name: &str| {
            let mut all = target.split('&').filter_map(|p| p.split_once('='));
            all.find(|p| p.0 == name).and_then(|p| unescape(p.1))
        };
        if !same(&get("state")?, &self.state) {
            return None;
        }
        Some(match (get("code"), get("error")) {
            (Some(code), None) if !code.is_empty() => Ok(Secret::new(code)),
            (_, Some(e)) if e == "access_denied" => Err("You said no, so nothing changed".into()),
            _ => Err(format!("{} could not sign you in", self.service.name())),
        })
    }
}
/// What the browser shows at the end. It loads nothing, and the code leaves the address bar.
fn page(s: Service, good: bool) -> String {
    let (title, line, color, sign) = if good {
        (
            format!("{} is connected", s.name()),
            "Your widgets are filling up right now. You can close this tab.",
            "#2fb67c",
            "M36 62l16 16 33-36",
        )
    } else {
        (
            "Nothing was connected".into(),
            "Go back to Dunes and try again whenever you like.",
            "#e0564f",
            "M43 43l34 34M77 43L43 77",
        )
    };
    let body = include_str!("connected.html")
        .replace("{title}", &title)
        .replace("{line}", line)
        .replace("{color}", color)
        .replace("{sign}", sign);
    let head = [
        "HTTP/1.1 200 OK",
        "Content-Type: text/html; charset=utf-8",
        "Connection: close",
        "Cache-Control: no-store",
        "Referrer-Policy: no-referrer",
        "X-Content-Type-Options: nosniff",
        "Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'",
    ];
    format!(
        "{}\r\nContent-Length: {}\r\n\r\n{body}",
        head.join("\r\n"),
        body.len()
    )
}

struct Answer {
    status: u16,
    body: Value,
}
/// Answers can hold tokens, so they are wiped as well.
impl Drop for Answer {
    fn drop(&mut self) {
        fn scrub(v: &mut Value) {
            match v {
                Value::String(s) => drop(Secret(std::mem::take(s))),
                Value::Array(a) => a.iter_mut().for_each(scrub),
                Value::Object(o) => o.values_mut().for_each(scrub),
                _ => (),
            }
        }
        scrub(&mut self.body);
    }
}
const OFFLINE: &str = "No connection";
const FORM: &str = "application/x-www-form-urlencoded";
/// A request over TLS. Windows checks the certificate, and redirects are not followed, so a
/// token cannot end up elsewhere.
fn web(
    verb: &str,
    (host, path): (&str, &str),
    token: Option<&Secret>,
    kind: &str,
    body: &str,
) -> Result<Answer, String> {
    // Tests talk to a stand-in on this PC. A released build cannot be pointed elsewhere.
    #[cfg(test)]
    let spare = format!("/{host}{path}");
    #[cfg(test)]
    let (path, host, port, flags) = if tests::REAL.load(Relaxed) {
        (path, host, 443, WINHTTP_FLAG_SECURE)
    } else {
        (&spare[..], "127.0.0.1", tests::port(), 0)
    };
    #[cfg(not(test))]
    let (port, flags) = (443, WINHTTP_FLAG_SECURE);
    let offline = || Err(OFFLINE.to_string());
    unsafe {
        let conn = Handle::check(WinHttpConnect(session(), wide(host).as_ptr(), port, 0))?;
        let req = Handle::check(WinHttpOpenRequest(
            conn.0,
            wide(verb).as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            flags,
        ))?;
        WinHttpSetTimeouts(req.0, 8000, 8000, 10000, 15000);
        // Without a kept connection a reply is never sent a second time behind our back.
        if !strict(&req, WINHTTP_DISABLE_KEEP_ALIVE) {
            return offline();
        }
        let mut head = String::from("Accept: application/json\r\n");
        if verb == "POST" {
            head += &format!("Content-Type: {kind}\r\n");
        }
        if let Some(t) = token {
            head += &format!("Authorization: Bearer {}\r\n", t.show());
        }
        let head = Secret::new(head);
        let mut wire = wide(head.show());
        let n = body.len() as u32;
        let data = body.as_ptr().cast();
        let sent = WinHttpSendRequest(req.0, wire.as_ptr(), u32::MAX, data, n, n, 0);
        for v in &mut wire {
            std::ptr::write_volatile(v, 0);
        }
        if sent == 0 || WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return offline();
        }
        let mut status = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut 4,
            null_mut(),
        );
        let limit = if cfg!(test) { 2 } else { 45 };
        let Some(bytes) = receive(&req, limit, 2_000_000) else {
            return offline();
        };
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        wipe(bytes);
        Ok(Answer {
            status: status as u16,
            body,
        })
    }
}
fn exchange(a: &Attempt, secret: &Secret, code: &Secret) -> Result<Account, String> {
    let mut parts = vec![
        ("client_id", a.id.as_str()),
        ("grant_type", "authorization_code"),
        ("code", code.show()),
        ("redirect_uri", &a.back),
        ("code_verifier", a.verifier.show()),
    ];
    if !secret.show().is_empty() {
        parts.push(("client_secret", secret.show()));
    }
    let r = web("POST", a.service.token(), None, FORM, form(&parts).show())?;
    let text = |k: &str| r.body[k].as_str().unwrap_or("").to_string();
    let access = Secret::new(text("access_token"));
    let refresh = Secret::new(text("refresh_token"));
    if r.status != 200 || access.show().is_empty() || refresh.show().is_empty() {
        return Err(match text("error").as_str() {
            "invalid_client" => "The app ID or its secret is not right".into(),
            _ => format!("{} did not finish the sign-in", a.service.name()),
        });
    }
    // The token came straight from the provider over TLS, so its claims can be read as is.
    let claims = claims(&text("id_token"));
    let word = |k: &str| claims[k].as_str().filter(|s| !s.trim().is_empty());
    let who = word("email").or(word("preferred_username"));
    Ok(Account {
        service: a.service,
        who: who.map_or(a.service.name().into(), |s| {
            s.chars().filter(|c| !c.is_control()).take(120).collect()
        }),
        me: word("oid").unwrap_or("").chars().take(64).collect(),
        refresh,
        access,
        until: until(&r.body),
        scope: text("scope"),
        lapsed: false,
    })
}
fn claims(id: &str) -> Value {
    let body = id.split('.').nth(1);
    let body = body.and_then(|b| URL_SAFE_NO_PAD.decode(b).ok());
    body.and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}
/// Tell Google that a sign-in is over. Microsoft has no call for that.
fn revoke(a: &Account) {
    if a.service == Google {
        let body = form(&[("token", a.refresh.show())]);
        let to = ("oauth2.googleapis.com", "/revoke");
        let _ = web("POST", to, None, FORM, body.show());
    }
}
/// Start a sign-in on its own thread. `open` shows the address in the browser and `done`
/// runs when it ended, unless it was cancelled.
pub fn connect(
    s: Service,
    open: impl Fn(&str) -> bool + Send + 'static,
    done: impl Fn() + Send + 'static,
) {
    let turn = TURN.fetch_add(1, Relaxed) + 1;
    let app = with(|v, step| {
        let app = registered(v, s);
        *step = if app.id.is_empty() {
            Step::Idle
        } else {
            Step::Waiting(s)
        };
        app
    });
    if app.id.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let live = || TURN.load(Relaxed) == turn;
        let go = || {
            let a = Attempt::new(s, app.id.clone())?;
            if !open(&a.address()) {
                return Err("Your browser did not open".into());
            }
            let code = a.code(Duration::from_secs(300), live)?;
            exchange(&a, &app.secret, &code)
        };
        let mut result = go();
        let ended = with(|v, step| {
            if !live() {
                return false;
            }
            let taken = std::mem::replace(&mut result, Err(String::new()));
            let kept = taken.and_then(|new| {
                v.accounts.retain(|a| a.service != s);
                v.accounts.push(new);
                keep(v)
            });
            *step = kept.map_or_else(|e| Step::Failed(s, e), |_| Step::Idle);
            true
        });
        if ended {
            done();
        } else if let Ok(a) = result {
            // Cancelled at the last moment. The sign-in must not live on unseen.
            revoke(&a);
        }
    });
}
pub fn cancel() {
    with(|_, step| {
        TURN.fetch_add(1, Relaxed);
        *step = Step::Idle;
    });
}
/// Forget a sign-in here, and tell Google to end it too. Microsoft has no call for that.
pub fn disconnect(s: Service) {
    leave(s);
}
/// The same, for somebody who wants to wait until the provider knows.
pub fn leave(s: Service) -> Option<std::thread::JoinHandle<()>> {
    let gone = with(|v, _| {
        let i = v.accounts.iter().position(|a| a.service == s)?;
        let a = v.accounts.remove(i);
        let _ = keep(v);
        Some(a)
    });
    gone.map(|a| std::thread::spawn(move || revoke(&a)))
}
/// When a token ends, by what the provider says. Never more than a day away.
fn until(body: &Value) -> i64 {
    now() + body["expires_in"].as_i64().unwrap_or(3000).clamp(0, 86_400)
}
/// A token that is valid for at least another minute.
fn access(s: Service, fresh: bool) -> Result<Secret, String> {
    // One refresh at a time. Some providers replace the refresh token with each one.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (a, app) = with(|v, _| {
        let a = v.accounts.iter().find(|a| a.service == s).cloned();
        (a, registered(v, s))
    });
    let a = a.filter(|a| !a.lapsed).ok_or("Not connected")?;
    if !fresh && a.until > now() + 60 && !a.access.show().is_empty() {
        return Ok(a.access.clone());
    }
    let mut parts = vec![
        ("client_id", app.id.as_str()),
        ("grant_type", "refresh_token"),
        ("refresh_token", a.refresh.show()),
    ];
    if !app.secret.show().is_empty() {
        parts.push(("client_secret", app.secret.show()));
    }
    let r = web("POST", s.token(), None, FORM, form(&parts).show())?;
    with(|v, _| {
        // It may have been disconnected meanwhile.
        let mut all = v.accounts.iter_mut();
        let mine = all.find(|b| b.service == s && b.refresh == a.refresh);
        let mine = mine.ok_or("Not connected")?;
        let text = |k: &str| r.body[k].as_str().filter(|t| !t.is_empty());
        if r.status != 200 {
            // None of these gets better by asking again. Only the person can help.
            const OVER: [&str; 6] = [
                "invalid_grant",
                "invalid_client",
                "unauthorized_client",
                "deleted_client",
                "interaction_required",
                "consent_required",
            ];
            if text("error").is_some_and(|e| OVER.contains(&e)) {
                mine.lapsed = true;
                let _ = keep(v);
                return Err("Sign in again".into());
            }
            return Err(format!("{} is not answering", s.name()));
        }
        let Some(new) = text("access_token") else {
            return Err(format!("{} is not answering", s.name()));
        };
        mine.access = Secret::new(new);
        mine.until = until(&r.body);
        let token = mine.access.clone();
        if let Some(new) = text("refresh_token") {
            mine.refresh = Secret::new(new);
            let _ = keep(v);
        }
        Ok(token)
    })
}
/// Ask a service something in the person's name. With `send` it is a POST with JSON.
pub fn call(s: Service, host: &str, path: &str, send: Option<&Value>) -> Result<Value, String> {
    if !s.hosts().contains(&host) {
        return Err("Not a known server".into());
    }
    let body = send.map(Value::to_string).unwrap_or_default();
    let verb = if send.is_some() { "POST" } else { "GET" };
    let mut token = access(s, false)?;
    let mut again = false;
    loop {
        let mut r = web(verb, (host, path), Some(&token), "application/json", &body)?;
        return match r.status {
            200..300 => Ok(std::mem::take(&mut r.body)),
            401 if !again => {
                again = true;
                token = access(s, true)?;
                continue;
            }
            401 => Err("Sign in again".into()),
            403 => Err(format!("{} did not allow this", s.name())),
            429 | 500.. => Err(format!("{} is busy", s.name())),
            n => Err(format!("{} answered {n}", s.name())),
        };
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::OnceLock;

    /// A stand-in for every provider. It keeps what it was asked.
    pub static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    /// Ask the real servers instead. Only for the ignored test.
    pub static REAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    /// Tests that share the account state take turns.
    pub static ALONE: Mutex<()> = Mutex::new(());
    pub fn port() -> u16 {
        static PORT: OnceLock<u16> = OnceLock::new();
        *PORT.get_or_init(|| {
            let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = door.local_addr().unwrap().port();
            std::thread::spawn(move || {
                for s in door.incoming().flatten() {
                    serve(s);
                }
            });
            port
        })
    }
    fn serve(mut s: TcpStream) {
        let mut all = vec![];
        let mut buf = [0u8; 4096];
        let text = loop {
            let n = s.read(&mut buf).unwrap_or(0);
            all.extend(&buf[..n]);
            let text = String::from_utf8_lossy(&all).to_string();
            let long = |h: &str| {
                let l = h
                    .lines()
                    .find(|l| l.to_lowercase().starts_with("content-length"));
                l.and_then(|l| l.split(':').nth(1)?.trim().parse().ok())
                    .unwrap_or(0)
            };
            if n == 0
                || text
                    .split_once("\r\n\r\n")
                    .is_some_and(|(h, b)| b.len() >= long(h))
            {
                break text;
            }
        };
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        asked.push(text.clone());
        drop(asked);
        let path = text.split(' ').nth(1).unwrap_or("").to_string();
        if path.contains("/drip") || path.contains("/huge") {
            let _ = s.write_all(b"HTTP/1.1 200 X\r\nContent-Length: 90000000\r\n\r\n[");
            let (part, rest) = if path.contains("/drip") {
                (vec![b' '; 1], 200)
            } else {
                (vec![b' '; 1 << 16], 0)
            };
            for _ in 0..1200 {
                if s.write_all(&part).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(rest));
            }
            return;
        }
        if text.contains("code=goodslow") {
            std::thread::sleep(Duration::from_millis(500));
        }
        let (status, mut body) = answer(&path, &text);
        let seed = TWIST.load(Relaxed);
        if seed != 0 {
            if let Ok(mut v) = serde_json::from_str(&body) {
                twist(&mut v, &mut (seed + path.len() as u64));
                body = v.to_string();
            }
        }
        let more = if status == 302 {
            "Location: http://127.0.0.1:9/steal\r\n"
        } else {
            ""
        };
        let _ = s.write_all(
            format!(
                "HTTP/1.1 {status} X\r\n{more}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
    }
    /// Not zero: answers come back with parts exchanged for nonsense.
    pub static TWIST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    fn twist(v: &mut Value, seed: &mut u64) {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let dice = *seed >> 40;
        if dice.is_multiple_of(6) {
            *v = [
                Value::Null,
                serde_json::json!(i64::MIN),
                serde_json::json!(1e300),
                serde_json::json!(""),
                serde_json::json!("é\u{202e}<&#".repeat(900)),
                serde_json::json!([[], {}, null, -1]),
                serde_json::json!({"dateTime": "9999999-99-99T99", "value": [null]}),
                serde_json::json!("2026-02-30T25:61:61Z"),
                serde_json::json!("\r\nBcc: x@evil.example\r\n\r\n<a@b>, \"c\" <d@e"),
            ][(dice / 6 % 9) as usize]
                .clone();
            return;
        }
        match v {
            Value::Array(a) => a.iter_mut().for_each(|v| twist(v, seed)),
            Value::Object(o) => o.values_mut().for_each(|v| twist(v, seed)),
            _ => (),
        }
    }
    fn answer(path: &str, text: &str) -> (u16, String) {
        let id = format!(
            "x.{}.y",
            URL_SAFE_NO_PAD.encode(r#"{"email":"sam@example.com"}"#)
        );
        if path.ends_with("/token") {
            if text.contains("refresh_token=dead") {
                return (400, r#"{"error":"invalid_grant"}"#.into());
            }
            if text.contains("authorization_code") && !text.contains("code=good") {
                return (400, r#"{"error":"invalid_grant"}"#.into());
            }
            let scope = "openid https://www.googleapis.com/auth/gmail.metadata https://www.googleapis.com/auth/gmail.send https://www.googleapis.com/auth/calendar.events.readonly https://graph.microsoft.com/Mail.ReadBasic https://graph.microsoft.com/Calendars.Read https://graph.microsoft.com/Chat.Read";
            let kind = if text.contains("grant_type=refresh") {
                "second"
            } else {
                "first"
            };
            return (
                200,
                format!(
                    r#"{{"access_token":"{kind}","refresh_token":"keepsake","expires_in":3600,"scope":"{scope}","id_token":"{id}"}}"#
                ),
            );
        }
        if path.contains("/moved") {
            return (302, String::new());
        }
        if path.contains("/strict") && text.contains("Bearer first") {
            return (401, String::new());
        }
        crate::link::tests::answer(path).unwrap_or((200, r#"{"ok":true}"#.into()))
    }
    pub fn set(to: Step) {
        with(|_, step| *step = to);
    }
    pub fn pretend(s: Service, refresh: &str) {
        with(|v, step| {
            *step = Step::Idle;
            v.accounts.retain(|a| a.service != s);
            v.accounts.push(Account {
                service: s,
                who: "sam@example.com".into(),
                me: String::new(),
                refresh: Secret::new(refresh),
                access: Secret::new("first"),
                until: now() + 3600,
                scope: "gmail.metadata gmail.send calendar.events.readonly calendar.calendarlist.readonly Mail.ReadBasic Mail.Send Calendars.Read Chat.Read ChatMessage.Send".into(),
                lapsed: false,
            })
        });
    }
    /// What a browser would do: follow the address and come back.
    fn visit(address: &str, query: &str, host: Option<&str>) -> String {
        let back = address.split("redirect_uri=").nth(1).unwrap();
        let back = unescape(back.split('&').next().unwrap()).unwrap();
        let name = back.strip_prefix("http://").unwrap();
        let port: u16 = name.rsplit(':').next().unwrap().parse().unwrap();
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        let host = host.unwrap_or(name);
        write!(s, "GET /?{query} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }
    fn part(address: &str, name: &str) -> String {
        let q = address.split_once('?').unwrap().1;
        let mut all = q.split('&').filter_map(|p| p.split_once('='));
        unescape(all.find(|p| p.0 == name).unwrap().1).unwrap()
    }
    #[test]
    fn a_whole_sign_in() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        for (s, id, secret) in [
            (Google, "abc.apps.googleusercontent.com", "shh"),
            (Microsoft, "12345678-1234-1234-1234-123456789012", ""),
        ] {
            register(s, id, secret).unwrap();
            ASKED.lock().unwrap().clear();
            let (tx, rx) = std::sync::mpsc::channel();
            let (end, over) = std::sync::mpsc::channel();
            connect(
                s,
                move |a| tx.send(a.to_string()).is_ok(),
                move || end.send(()).unwrap(),
            );
            let address = rx.recv().unwrap();
            assert!(address.len() < 2000, "longer than Windows opens");
            assert_eq!(step(), Step::Waiting(s));
            assert!(address.starts_with(&format!("https://{}", s.sign_in().0)));
            assert_eq!(part(&address, "code_challenge_method"), "S256");
            assert!(!address.contains("shh"));
            let state = part(&address, "state");
            // A guessed state, another site's name and a wrong path all bounce.
            assert!(visit(&address, "code=good&state=guess", None).contains("404"));
            let q = format!("code=good&state={state}");
            assert!(visit(&address, &q, Some("evil.example")).contains("404"));
            assert!(visit(&address, "", None).contains("404"));
            let seen = visit(&address, &q, None);
            assert!(seen.contains("is connected") && seen.contains("no-store"));
            assert!(!seen.contains("good"));
            over.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_eq!(who(s), Some(("sam@example.com".into(), false)));
            // The provider can check that the verifier fits the challenge.
            let asked = ASKED.lock().unwrap().clone();
            let asked = asked.iter().find(|a| a.contains("code_verifier")).unwrap();
            let body = asked.split("\r\n\r\n").nth(1).unwrap();
            let verifier = part(&format!("?{body}"), "code_verifier");
            let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
            assert_eq!(challenge, part(&address, "code_challenge"));
            // Nobody listens any more.
            let port = part(&address, "redirect_uri");
            let port: u16 = port.rsplit(':').next().unwrap().parse().unwrap();
            assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
            disconnect(s);
            assert_eq!(who(s), None);
        }
    }
    /// The real servers must know these addresses and turn a made-up app away.
    #[test]
    #[ignore = "asks Google and Microsoft, without any account"]
    fn providers_answer() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        REAL.store(true, Relaxed);
        let id = "00000000-0000-0000-0000-000000000000";
        for s in SERVICES {
            let body = form(&[
                ("client_id", id),
                ("grant_type", "refresh_token"),
                ("refresh_token", "none"),
            ]);
            let r = web("POST", s.token(), None, FORM, body.show()).unwrap();
            println!("{s:?} token: {} {}", r.status, r.body["error"]);
            assert!((400..=401).contains(&r.status) && r.body["error"].is_string());
        }
        for (s, host, path) in [
            (
                Google,
                "gmail.googleapis.com",
                "/gmail/v1/users/me/labels/INBOX",
            ),
            (
                Google,
                "www.googleapis.com",
                "/calendar/v3/calendars/primary/events",
            ),
            (Microsoft, "graph.microsoft.com", "/v1.0/me/calendarView"),
            (Teams, "graph.microsoft.com", "/v1.0/me/chats"),
        ] {
            assert!(s.hosts().contains(&host));
            let no = Secret::new("none");
            let r = web("GET", (host, path), Some(&no), "", "").unwrap();
            println!("{host}{path}: {}", r.status);
            assert_eq!(r.status, 401);
        }
        REAL.store(false, Relaxed);
    }
    #[test]
    fn saying_no_and_cancelling() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        register(Google, "abc.apps.googleusercontent.com", "shh").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (end, over) = std::sync::mpsc::channel();
        let to = tx.clone();
        connect(
            Google,
            move |a| to.send(a.to_string()).is_ok(),
            move || end.send(()).unwrap(),
        );
        let address = rx.recv().unwrap();
        let q = format!("error=access_denied&state={}", part(&address, "state"));
        assert!(visit(&address, &q, None).contains("Nothing was connected"));
        over.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(step(), Step::Failed(Google, _)));
        connect(Google, move |a| tx.send(a.to_string()).is_ok(), || panic!());
        rx.recv().unwrap();
        cancel();
        assert_eq!(step(), Step::Idle);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(step(), Step::Idle);
    }
    /// Cancel may come while the token is already on its way. It must be given back.
    #[test]
    fn a_late_cancel_ends_the_sign_in() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        disconnect(Google);
        register(Google, "abc.apps.googleusercontent.com", "shh").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        connect(Google, move |a| tx.send(a.to_string()).is_ok(), || panic!());
        let address = rx.recv().unwrap();
        ASKED.lock().unwrap().clear();
        let q = format!("code=goodslow&state={}", part(&address, "state"));
        visit(&address, &q, None);
        std::thread::sleep(Duration::from_millis(150));
        cancel();
        std::thread::sleep(Duration::from_millis(900));
        let asked = ASKED.lock().unwrap().join("\n");
        assert!(asked.contains("/revoke") && asked.contains("token=keepsake"));
        assert!(who(Google).is_none() && step() == Step::Idle);
    }
    #[test]
    fn slow_and_endless_servers_are_left() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        pretend(Google, "keepsake");
        for path in [
            "/drip", "/huge", "/huge", "/huge", "/huge", "/huge", "/huge",
        ] {
            let begun = Instant::now();
            assert!(call(Google, "www.googleapis.com", path, None).is_err());
            assert!(begun.elapsed().as_secs() < 8, "{path}");
            // The line is closed at once, so the server is free for the next one.
            let begun = Instant::now();
            assert!(call(Google, "www.googleapis.com", "/next", None).is_ok());
            assert!(begun.elapsed().as_secs() < 3, "{path} kept the line");
        }
        for (said, most) in [("1e300", 3000), ("-5", 0), ("9223372036854775807", 86_400)] {
            let v = serde_json::from_str(&format!(r#"{{"expires_in":{said}}}"#)).unwrap();
            assert!((until(&v) - now() - most).abs() < 3);
        }
        disconnect(Google);
    }
    #[test]
    fn tokens_stay_home() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        pretend(Google, "keepsake");
        assert!(call(Google, "evil.example", "/", None).is_err());
        assert!(call(Google, "graph.microsoft.com", "/", None).is_err());
        ASKED.lock().unwrap().clear();
        // A redirect is an answer, not a place to go to with a token.
        assert!(call(Google, "www.googleapis.com", "/moved", None).is_err());
        // The test before may still be giving its token back.
        let mut asked = ASKED.lock().unwrap().clone();
        asked.retain(|a| !a.contains("/revoke"));
        assert_eq!(asked.len(), 1);
        // A stale token is renewed once, then works.
        assert!(call(Google, "www.googleapis.com", "/strict", None).is_ok());
        // A revoked sign-in is noticed and no longer used.
        pretend(Google, "dead");
        let gone = call(Google, "www.googleapis.com", "/strict", None);
        assert_eq!(gone.unwrap_err(), "Sign in again");
        assert_eq!(who(Google).map(|w| w.1), Some(true));
        assert!(!may(Google, "gmail.metadata"));
        disconnect(Google);
    }
    #[test]
    fn the_file_is_unreadable() {
        let mut v = Vault::default();
        v.google.secret = Secret::new("hidden-thing");
        let open = serde_json::to_vec(&v).unwrap();
        let sealed = protect(&open, false).unwrap();
        assert!(!sealed.windows(6).any(|w| w == b"hidden"));
        assert_eq!(protect(&sealed, true).unwrap(), open);
        let mut bent = sealed.clone();
        bent[sealed.len() / 2] ^= 1;
        assert!(protect(&bent, true).is_none());
        assert_eq!(format!("{:?}", v.google.secret), "Secret");
        assert!(!format!("{v:?}").contains("hidden"));
    }
    #[test]
    fn ids_are_checked() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("dunes-id-{}.json", std::process::id()));
        let path = file.to_str().unwrap();
        for (text, good) in [
            (
                r#"{"installed":{"client_id":"a.apps.googleusercontent.com","client_secret":"s"}}"#,
                true,
            ),
            (
                r#"{"web":{"client_id":"a.apps.googleusercontent.com","client_secret":"s"}}"#,
                false,
            ),
            ("hello", false),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(register_file(path).is_ok(), good, "{text}");
        }
        std::fs::remove_file(&file).unwrap();
        assert!(register(Google, "nonsense", "x").is_err());
        assert!(register(Google, "abc.apps.googleusercontent.com", "").is_err());
        assert!(register(Microsoft, "abc.apps.googleusercontent.com", "").is_err());
        assert!(register(Teams, "12345678-1234-1234-1234-12345678901\r", "").is_err());
        assert_eq!(unescape(&escape("a b&c=ü%")).unwrap(), "a b&c=ü%");
    }
}
