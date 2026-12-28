//! Decode a built-in widget spec or a restricted Rhai program. Provider URLs are fixed.
use crate::{
    draw::wide,
    model::{Kind::*, Spec, ALL},
};
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::Networking::WinHttp::*;

const INSTRUCTIONS: &str = r##"Return only a single JSON object for a Dunes widget. Allowed fields:
{"kind":"timer","title":"Focus","text":"","minutes":25,"color":"#FFAB35"}
For a custom live dashboard use kind note. In note text only, use up to five lines separated by |, 16 characters per rendered line. Use placeholders {time}, {date}, {weekday}, {battery}, {ram} (percent used), {days:YYYY-MM-DD} (integer days to target).
For a running dog driven by CPU use {"kind":"cpu_dog","title":"Scout","motion":"sweep"}. Do not substitute a note for an animation. More kinds: cpu, disk (text is drive letter), uptime, countdown (text YYYY-MM-DD), counter (text step), breathe (text seconds per breath phase), water (text goal), picture, pairs, lights, dice, wind (text is a city), sun (text is a city), forecast (text is a city), moon, flip, orbit, aurora, aquarium, lava, network, year, music, news (text is a topic or empty). Optional theme auto/light/dark, motion tick/sweep/still, style 0/1/2, size 0/1/2, twelve and seconds booleans. Other kinds: clock, digital, world, calendar, timer, stopwatch, progress, reminders, note, quote, battery or memory. Title must be short, no more than 36 characters. Text is one line, up to 200 characters. For reminders use | between up to four short tasks. For world put the fixed UTC offset in minutes as a string in text. For timer set integer minutes (1 to 599). Optional color is #RRGGBB, a light background for note or quote, dark background for digital or world, accent elsewhere. No code, markdown, URLs or extra fields. User request:
"##;
pub fn instructions(prompt: &str) -> String {
    format!("{}\n{}\nOnly if the user explicitly requests a built-in template use these rules instead: {}\n{}\nFor any original design or behavior, return a complete Rhai script instead of a template.",crate::studio::GUIDE,crate::studio::EXAMPLE,INSTRUCTIONS,prompt)
}
fn decode(s: &str) -> Result<Spec, String> {
    let raw = s.trim();
    if raw.contains("```rhai")
        || raw.starts_with("// Dunes:")
        || raw.starts_with("bg(")
        || raw.starts_with("fade(")
    {
        let src = raw
            .split_once("```rhai")
            .map_or(raw, |(_, after)| {
                after.split("```").next().unwrap_or_default()
            })
            .trim();
        let mut spec = Spec::template(Custom);
        spec.script = src.replace("\r\n", "\n");
        spec.title = src
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("// Dunes:"))
            .map(str::trim)
            .unwrap_or("My widget")
            .chars()
            .take(36)
            .collect();
        return spec.validate();
    }
    let s = s
        .trim()
        .trim_start_matches("```json")
        .trim_matches('`')
        .trim();
    let mut spec: Spec = serde_json::from_str(s).map_err(|_| {
        "Expected a Rhai script beginning with // Dunes: or a widget JSON object.".to_string()
    })?;
    if spec.kind == Note && wants_pup(&format!("{} {}", spec.title, spec.text)) {
        let title = spec.title;
        spec = Spec::template(CpuDog);
        spec.title = title;
    }
    if spec.kind.sample() || spec.kind == Photos {
        return Err("This type is available in the gallery only.".into());
    }
    spec.validate()
}
fn wants_pup(s: &str) -> bool {
    let s = s.to_lowercase();
    ["dog", "puppy", "pup", "pupster", "🐕", "🐶"]
        .iter()
        .any(|w| s.contains(w))
        && ["cpu", "processor", "running", "runs"]
            .iter()
            .any(|w| s.contains(w))
}
// v0.1 treated pasted JSON as a "note: ..." command and discarded the
// first key. Only repair that exact damaged shape for CPU dog requests.
pub fn recover_pup(spec: &Spec) -> Option<Spec> {
    if spec.kind != Note || !spec.text.starts_with("\"note\",") || !wants_pup(&spec.text) {
        return None;
    }
    let candidate = decode(&format!("{{\"kind\":{}", spec.text)).ok()?;
    (candidate.kind == CpuDog).then_some(candidate)
}
fn local(prompt: &str) -> Result<Spec, String> {
    if prompt.contains("```rhai")
        || prompt.trim_start().starts_with("// Dunes:")
        || prompt.trim_start().starts_with("bg(")
        || prompt.trim_start().starts_with("fade(")
        || prompt.trim_start().starts_with('{')
        || prompt.trim_start().starts_with("```")
    {
        return decode(prompt);
    }
    let lower = prompt.to_lowercase();
    let named = (ALL.into_iter())
        .filter(|k| crate::more::mine(*k))
        .find(|k| lower.contains(&k.name().to_lowercase()));
    let kind = if let Some(k) = named {
        k
    } else if wants_pup(prompt) {
        CpuDog
    } else if lower.contains("cpu") {
        Cpu
    } else if lower.contains("picture") || lower.contains("slide puzzle") {
        Picture
    } else if lower.starts_with("note:") {
        Note
    } else if lower.contains("timer") || lower.contains("focus") {
        Timer
    } else if lower.contains("remind") || lower.contains("checklist") {
        Reminders
    } else if lower.contains("digital") {
        Digital
    } else if lower.contains("world") {
        World
    } else if lower.contains("progress") {
        Progress
    } else if lower.contains("note") {
        Note
    } else if let Some(k) = ALL
        .into_iter()
        .find(|k| !k.sample() && *k != Photos && lower.contains(&k.name().to_lowercase()))
    {
        k
    } else {
        return Err(
            "For a new behavior, choose an API or copy the instructions into your AI chat, then paste its script here."
                .into(),
        );
    };
    let mut s = Spec::template(kind);
    if lower.contains("sweep") {
        s.motion = crate::model::Motion::Sweep;
    }
    s.twelve = lower.contains("12 hour") || lower.contains("12-hour");
    s.seconds = lower.contains("seconds");
    if lower.contains("dark") {
        s.theme = crate::model::Theme::Dark
    }
    if kind == Timer {
        if let Some(n) = lower
            .split(|c: char| !c.is_ascii_digit())
            .find(|a| !a.is_empty())
        {
            s.minutes = n.parse().unwrap_or(0)
        }
    }
    if let Some((_, text)) = prompt.split_once(':') {
        s.text = text.trim().to_owned();
    }
    if let Some(word) = prompt.split_whitespace().find(|x| x.starts_with('#')) {
        s.color = word.into();
    }
    s.validate()
}
fn request(provider: usize, input: &str) -> (&'static str, String, Value) {
    let prompt = instructions(input);
    match provider {
        2 => (
            "api.openai.com",
            "/v1/responses".into(),
            json!({"model":"gpt-5-mini","store":false,"input":prompt,"reasoning":{"effort":"minimal"}}),
        ),
        3 => (
            "api.anthropic.com",
            "/v1/messages".into(),
            json!({"model":"claude-haiku-5-5","max_tokens":4096,"messages":[{"role":"user","content":prompt}]}),
        ),
        _ => (
            "generativelanguage.googleapis.com",
            "/v1beta/models/gemini-3.5-flash-lite:generateContent".into(),
            json!({"contents":[{"parts":[{"text":prompt}]}]}),
        ),
    }
}
fn response(provider: usize, data: &Value) -> Result<Spec, String> {
    let text = match provider {
        2 => data["output"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["type"] == "message")
            .and_then(|x| x["content"][0]["text"].as_str()),
        3 => data["content"][0]["text"].as_str(),
        _ => data["candidates"][0]["content"]["parts"][0]["text"].as_str(),
    };
    decode(text.ok_or("No widget in the provider response. Try a shorter prompt.")?)
}
pub fn generate(provider: usize, input: &str, key: &str) -> Result<Spec, String> {
    if input.trim().is_empty() {
        return Err("Enter a prompt or paste a widget first.".into());
    }
    if provider == 0 {
        return local(input);
    }
    if provider == 1 {
        return decode(input);
    }
    let key = key.trim();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Enter an API key for this provider.".into());
    }
    let (host, path, body) = request(provider, input);
    let auth = match provider {
        2 => format!("Authorization: Bearer {key}"),
        3 => format!("anthropic-version: 2023-06-01\r\nx-api-key: {key}"),
        _ => format!("x-goog-api-key: {key}"),
    };
    let data = http(host, &path, &auth, &body.to_string())?;
    response(provider, &data)
}
pub struct Handle(pub *mut c_void);
impl Handle {
    pub fn check(p: *mut c_void) -> Result<Self, String> {
        if p.is_null() {
            Err("Could not open an HTTPS connection.".into())
        } else {
            Ok(Self(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
/// The one WinHTTP session of the app. Windows keeps a handle for every session that ever
/// looked for a proxy, so a new one for each request would leak for as long as Dunes runs.
pub fn session() -> *mut c_void {
    static ONE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *ONE.get_or_init(|| unsafe {
        WinHttpOpen(
            wide("Dunes").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ) as usize
    }) as *mut c_void
}
/// No redirects, no cookies and no Windows sign-in for a request.
pub unsafe fn strict(req: &Handle, more: u32) -> bool {
    let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
    let off = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION | more;
    [
        (WINHTTP_OPTION_REDIRECT_POLICY, never),
        (WINHTTP_OPTION_DISABLE_FEATURE, off),
    ]
    .iter()
    .all(|(what, v)| WinHttpSetOption(req.0, *what, (v as *const u32).cast(), 4) != 0)
}
/// What a server answers, up to `most` bytes and for at most `secs` seconds in all.
pub unsafe fn receive(req: &Handle, secs: u64, most: usize) -> Option<Vec<u8>> {
    let begun = std::time::Instant::now();
    let mut bytes = vec![];
    let mut buf = [0u8; 8192];
    loop {
        // Reading waits until the buffer is full. Asking first returns with the first bytes,
        // so a server that drips them cannot hold on to the request.
        let mut n = 0;
        if WinHttpQueryDataAvailable(req.0, &mut n) == 0 || begun.elapsed().as_secs() > secs {
            return None;
        }
        if n == 0 {
            return Some(bytes);
        }
        if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), n.min(8192), &mut n) == 0 {
            return None;
        }
        bytes.extend_from_slice(&buf[..n as usize]);
        if bytes.len() > most {
            return None;
        }
    }
}
pub fn http(host: &str, path: &str, auth: &str, body: &str) -> Result<Value, String> {
    let bytes = ask(host, path, auth, body, 1 << 20)?;
    serde_json::from_slice(&bytes).map_err(|_| "Invalid provider response.".into())
}
/// A public file of at most `most` bytes.
pub fn fetch(host: &str, path: &str, most: usize) -> Result<Vec<u8>, String> {
    ask(host, path, "", "", most)
}
fn ask(host: &str, path: &str, auth: &str, body: &str, most: usize) -> Result<Vec<u8>, String> {
    unsafe {
        let conn = Handle::check(WinHttpConnect(session(), wide(host).as_ptr(), 443, 0))?;
        let req = Handle::check(WinHttpOpenRequest(
            conn.0,
            wide(if body.is_empty() { "GET" } else { "POST" }).as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetTimeouts(req.0, 8000, 8000, 15000, 60000);
        let headers = if body.is_empty() {
            wide(auth)
        } else {
            wide(&format!("Content-Type: application/json\r\n{auth}\r\n"))
        };
        let n = body.len() as u32;
        if !strict(&req, 0)
            || WinHttpSendRequest(
                req.0,
                headers.as_ptr(),
                u32::MAX,
                body.as_ptr().cast(),
                n,
                n,
                0,
            ) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err("Network request failed. Check connectivity and try again.".into());
        }
        let mut status = 0u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ) == 0
            || status != 200
        {
            return Err(format!(
                "Provider returned HTTP {status}. Check your API key, model access and quota."
            ));
        }
        receive(&req, 90, most).ok_or("Could not read provider response.".into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands() {
        assert_eq!(local("Make a 45 minute timer").unwrap().minutes, 45);
        assert_eq!(local("dog runs at CPU speed").unwrap().kind, CpuDog);
        assert_eq!(
            decode(r#"{"kind":"note","title":"CPU","text":"running dog"}"#)
                .unwrap()
                .kind,
            CpuDog
        );
        assert!(local("0 minute timer").is_err());
        assert_eq!(local("note: Test").unwrap().text, "Test");
    }
    #[test]
    fn repair_old_note() {
        let mut note = Spec::template(Note);
        note.text = r#""note","title":"Running Pup","text":"🐕|Speed unavailable"}"#.into();
        assert_eq!(recover_pup(&note).unwrap().kind, CpuDog);
        assert_eq!(
            local(r#"{"kind":"digital","title":"Night","twelve":true}"#)
                .unwrap()
                .kind,
            Digital
        );
        assert!(local(r#"{"kind":"note","title":"Hello","command":true}"#).is_err());
    }
    #[test]
    fn reject_extra_fields() {
        assert!(decode(r#"{"kind":"note","title":"OK","command":"run"}"#).is_err());
        assert!(decode(r#"{"kind":"photos","title":"OK"}"#).is_err());
    }
    #[test]
    fn responses() {
        let s = r#"{"kind":"clock","title":"Now"}"#;
        for (i, v) in [
            json!({"output":[{"type":"reasoning"},{"type":"message","content":[{"text":s}]}]}),
            json!({"content":[{"text":s}]}),
            json!({"candidates":[{"content":{"parts":[{"text":s}]}}]}),
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(response(i + 2, v).unwrap().kind, Clock)
        }
    }
}
