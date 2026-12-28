//! Messages from the phone. Windows' Phone Link turns them into notifications, and Dunes
//! reads those after the person connects the widget and Windows grants access. Texts stay
//! in memory. They are never written to disk or sent anywhere.
use crate::{draw::*, model::Tile};
use chrono::{DateTime, Local};
use std::sync::{
    atomic::{AtomicI64, AtomicU8, Ordering::Relaxed},
    Mutex,
};
use windows::UI::Notifications::{
    Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access},
    NotificationKinds,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    id: u32,
    /// Unix seconds.
    pub at: i64,
    app: String,
    pub who: String,
    pub text: String,
}
impl Note {
    /// A call, and whether it was missed.
    pub fn call(&self) -> Option<bool> {
        // Only the words of WhatsApp itself, such as "2 missed voice calls". A message that
        // talks about a call is not one.
        let t = self.text.to_lowercase();
        let t = t.trim_matches(|c: char| !c.is_alphanumeric());
        let words: Vec<_> = t.split_whitespace().collect();
        let known = |w: &&str| {
            let all = [
                "missed", "incoming", "ongoing", "voice", "video", "group", "call", "calls",
            ];
            all.contains(w) || w.parse::<u32>().is_ok()
        };
        let call = words.len() > 1 && matches!(words.last(), Some(&"call" | &"calls"));
        (call && words.iter().all(known)).then(|| words.contains(&"missed"))
    }
}
const APPS: [&str; 12] = [
    "phone link",
    "whatsapp",
    "telegram",
    "signal",
    "messenger",
    "instagram",
    "discord",
    "slack",
    "teams",
    "viber",
    "skype",
    "wechat",
];
static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());
static STAMP: AtomicI64 = AtomicI64::new(0);
static WANTED: AtomicI64 = AtomicI64::new(0);
/// Until when every chat app is wanted, not only WhatsApp.
static WIDE: AtomicI64 = AtomicI64::new(0);
/// Changes when messages are forgotten, so a look that was under way brings none back.
static EPOCH: AtomicI64 = AtomicI64::new(0);
/// Whether the thread runs. It ends under this lock, so nobody counts on it meanwhile.
static ALIVE: Mutex<bool> = Mutex::new(false);
/// 0 unknown, 1 allowed, 2 refused.
static STATE: AtomicU8 = AtomicU8::new(0);

pub fn stamp() -> i64 {
    STAMP.load(Relaxed)
}
fn status() -> u8 {
    match UserNotificationListener::Current().and_then(|l| l.GetAccessStatus()) {
        Ok(Access::Allowed) => 1,
        Ok(Access::Denied) | Err(_) => 2,
        _ => 0,
    }
}
fn settle(v: u8) {
    if STATE.swap(v, Relaxed) != v {
        STAMP.fetch_add(1, Relaxed);
        crate::link::ring();
    }
}
/// Whether Windows lets Dunes listen.
pub fn open() -> bool {
    if STATE.load(Relaxed) == 0 {
        settle(status());
    }
    STATE.load(Relaxed) == 1
}
/// What a click on a button that asks for access should open, if Windows cannot ask itself.
pub fn listen() -> Option<&'static str> {
    request();
    (STATE.load(Relaxed) == 2).then_some("ms-settings:privacy-notifications")
}
/// Messages and calls of WhatsApp, newest first.
pub fn whatsapp() -> Vec<Note> {
    let notes = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    let all = notes.iter();
    all.filter(|n| whats(&n.app, "")).cloned().collect()
}
/// Drop what was read, once nothing follows messages any more, or those of WhatsApp.
pub fn forget(all: bool) {
    let mut notes = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    EPOCH.fetch_add(1, Relaxed);
    if notes.is_empty() {
        return;
    }
    notes.retain(|n| !all && !whats(&n.app, ""));
    STAMP.fetch_add(1, Relaxed);
}
/// Made-up messages for the gallery.
pub fn samples(now: i64) -> Vec<Note> {
    let note = |id, ago, who: &str, text: &str| Note {
        id,
        at: now - ago,
        app: "WhatsApp".into(),
        who: who.into(),
        text: text.into(),
    };
    vec![
        note(1, 70, "Asha", "See you at seven? I booked a table"),
        note(2, 1300, "Ben", "Missed voice call"),
    ]
}
/// Ask Windows for permission. It shows its own question where one is needed.
fn request() {
    if let Ok(l) = UserNotificationListener::Current() {
        let _ = l.RequestAccessAsync();
    }
    settle(status());
}
/// Follow new messages while a connected widget is on screen. Without `all` only those of
/// WhatsApp are read. The other apps are nobody's business then.
pub fn want(ms: i64, all: bool) {
    WANTED.store(ms, Relaxed);
    if all {
        WIDE.store(ms, Relaxed);
    }
    let mut alive = ALIVE.lock().unwrap_or_else(|e| e.into_inner());
    if !*alive {
        *alive = true;
        std::thread::spawn(work);
    }
}
fn work() {
    let fresh = |at: &AtomicI64| Local::now().timestamp_millis() - at.load(Relaxed) < 8000;
    loop {
        if !fresh(&WANTED) {
            let mut alive = ALIVE.lock().unwrap_or_else(|e| e.into_inner());
            if !fresh(&WANTED) {
                *alive = false;
                return;
            }
        }
        let state = status();
        settle(state);
        if state == 1 {
            let epoch = EPOCH.load(Relaxed);
            if let Ok(found) = read(if fresh(&WIDE) { carries } else { whats }) {
                merge(found, epoch);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(2500));
    }
}
fn whats(app: &str, _: &str) -> bool {
    app.to_lowercase().contains("whatsapp")
}
fn read(wanted: fn(&str, &str) -> bool) -> windows::core::Result<Vec<Note>> {
    let list = UserNotificationListener::Current()?
        .GetNotificationsAsync(NotificationKinds::Toast)?
        .join()?;
    let mut out = vec![];
    for n in list {
        let note = || -> windows::core::Result<Option<Note>> {
            let info = n.AppInfo()?;
            let app = info.DisplayInfo()?.DisplayName()?.to_string_lossy();
            let id = info
                .AppUserModelId()
                .map(|v| v.to_string_lossy())
                .unwrap_or_default();
            if !wanted(&app, &id) {
                return Ok(None);
            }
            let mut lines = vec![];
            for b in n.Notification()?.Visual()?.Bindings()? {
                for t in b.GetTextElements()? {
                    let t = crate::link::clean(&t.Text()?.to_string_lossy());
                    if !t.is_empty() && lines.len() < 6 {
                        lines.push(t);
                    }
                }
            }
            if lines.len() < 2 {
                return Ok(None);
            }
            let who = lines.remove(0);
            Ok(Some(Note {
                id: n.Id()?,
                at: n.CreationTime()?.UniversalTime / 10_000_000 - 11_644_473_600,
                app,
                who,
                text: lines.join("  "),
            }))
        };
        out.extend(note().ok().flatten());
    }
    Ok(out)
}
fn carries(app: &str, id: &str) -> bool {
    let app = app.to_lowercase();
    id.contains("YourPhone") || APPS.iter().any(|a| app.contains(a))
}
/// Newest first. A message stays on the card after Windows clears its notification.
fn merge(found: Vec<Note>, epoch: i64) {
    let mut notes = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    if EPOCH.load(Relaxed) != epoch {
        return;
    }
    let before = notes.clone();
    for n in found {
        if let Some(old) = notes.iter_mut().find(|o| o.id == n.id && o.app == n.app) {
            *old = n;
        } else {
            notes.push(n);
        }
    }
    notes.sort_by_key(|n| -n.at);
    notes.truncate(20);
    if *notes != before {
        STAMP.fetch_add(1, Relaxed);
        crate::link::ring();
    }
}
/// What a click should open. The first one connects.
pub fn click(t: &mut Tile) -> Option<&'static str> {
    if t.count == 0 {
        t.count = 1;
        request();
        return None;
    }
    match STATE.load(Relaxed) {
        1 => Some("ms-phone:"),
        2 => Some("ms-settings:privacy-notifications"),
        _ => {
            request();
            None
        }
    }
}
fn ago(at: i64, now: i64) -> String {
    match now - at {
        ..60 => "now".into(),
        s @ ..3600 => format!("{}m", s / 60),
        s @ ..86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}
fn phone(c: &mut Canvas, x: f32, y: f32, color: u32, secs: f64) {
    c.glow(x, y, 74., fade(color, 0.28));
    let st = c.save(x - 27., y - 50., 1.);
    c.rect(0., 3., 54., 100., 13., 0x22000000);
    c.blend(
        0.,
        0.,
        54.,
        100.,
        13.,
        70.,
        &[(0., 0xff3a4156), (1., 0xff171b27)],
    );
    c.blend(
        3.,
        3.,
        48.,
        94.,
        10.5,
        65.,
        &[(0., mix(color, 0xffffffff, 0.45)), (1., color)],
    );
    c.rect(20., 7., 14., 3.6, 1.8, 0xff171b27);
    // Two bubbles arrive in turn.
    let t = (secs * 0.35).fract() as f32;
    for (i, (x, y, w, col)) in [(8., 34., 30., 0xf2ffffff), (16., 55., 30., 0xff2fd07a)]
        .into_iter()
        .enumerate()
    {
        let k = ease_out((t - 0.1 - i as f32 * 0.22) / 0.16) * (1. - smooth(0.9, 1., t));
        c.rect(x, y + 8. * (1. - k), w, 15., 7., fade(col, k));
    }
    c.restore(st);
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let (top, base, ink, soft) = if dark {
        (0xff2b2f3c, 0xff1f222c, 0xfff3f5fb, 0xffa3acbe)
    } else {
        (0xffffffff, 0xfff5f7fc, 0xff1c2029, 0xff6b7380)
    };
    c.blend(0., 0., c.card, 180., 0., 90., &[(0., top), (1., base)]);
    let color = t.spec.accent(0xff4f7df3);
    crate::more::glaze(c, 180., color, if dark { 0.2 } else { 0.15 });
    let state = STATE.load(Relaxed);
    let notes = if t.count == 1 && state == 1 {
        NOTES.lock().map(|n| n.clone()).unwrap_or_default()
    } else {
        vec![]
    };
    if t.spec.span() == 1 {
        let cols = [top, base, ink, soft];
        let hues = [color, mix(color, 0xff101430, 0.25)];
        if t.count == 1 && state == 1 {
            let at = now.timestamp();
            let all: Vec<_> = (notes.into_iter())
                .map(|n| (n.who, n.text, ago(n.at, at), false))
                .collect();
            return crate::social::brief(c, "\u{E8BD}", &t.spec.title, "", color, &all, cols);
        }
        let text = match (t.count, state) {
            (0, _) => ["Your phone", "Texts from Phone Link", "Connect"],
            (_, 2) => ["Windows said no", "Allow notifications", "Open Settings"],
            _ => ["Waiting", "Choose Yes in Windows", "Ask again"],
        };
        return crate::social::ask(c, "\u{E8BD}", hues, text, cols);
    }
    if notes.is_empty() {
        let (head, one, two, button) = match (t.count, state) {
            (0, _) => (
                "Connect your phone",
                "Texts and chats from Phone Link",
                "show up here as they arrive.",
                "Connect",
            ),
            (_, 2) => (
                "Windows said no",
                "Let desktop apps read notifications",
                "in Settings, then come back.",
                "Open Settings",
            ),
            (_, 1) => (
                "All caught up",
                "New messages land here while your",
                "phone is linked in Phone Link.",
                "Open Phone Link",
            ),
            _ => (
                "Waiting for Windows",
                "Choose Yes when Windows asks if Dunes",
                "may read your notifications.",
                "Ask again",
            ),
        };
        phone(c, 318., 92., color, 0.5 / 0.35);
        c.label(head, 22., 42., 240., 21., 1, ink);
        c.label(one, 22., 69., 250., 13.5, 0, soft);
        c.label(two, 22., 87., 250., 13.5, 0, soft);
        let w = c.measure(button, 13.5, 1) + 34.;
        c.rect(22., 118., w, 34., 17., color);
        c.center(button, 22. + w / 2., 134.5, w, 13.5, 1, 0xffffffff);
        return;
    }
    c.label(&t.spec.title, 18., 26., 200., 18., 1, ink);
    c.dot(296., 26.5, 3.4, 0xff2fc776);
    c.text("Phone Link", 300., 26., 62., 11.5, 1, soft, 2);
    for (i, n) in notes.iter().take(3).enumerate() {
        let y = 62. + i as f32 * 42.;
        let hue = [
            0xff5f86f0u32,
            0xffe0558a,
            0xff1fa489,
            0xfff08a3c,
            0xff8b63e6,
        ][n.who.bytes().map(usize::from).sum::<usize>() % 5];
        let hue = t.spec.accent(hue);
        c.blend(
            18.,
            y - 16.,
            32.,
            32.,
            16.,
            60.,
            &[(0., mix(hue, 0xffffffff, 0.35)), (1., hue)],
        );
        let first = n.who.chars().find(|c| c.is_alphanumeric()).unwrap_or('#');
        c.center(
            &first.to_uppercase().to_string(),
            34.,
            y - 0.5,
            30.,
            15.,
            1,
            0xffffffff,
        );
        c.label(&n.who, 63., y - 8.5, 190., 14., 1, ink);
        c.label(&n.text, 63., y + 8.5, 296., 13., 0, soft);
        let via = if n.app.to_lowercase().contains("phone") {
            String::new()
        } else {
            format!("{}  ·  ", n.app)
        };
        let when = format!("{via}{}", ago(n.at, now.timestamp()));
        c.text(&when, 250., y - 8.5, 112., 11.5, 0, soft, 2);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    static ALONE: Mutex<()> = Mutex::new(());
    /// What was on its way when somebody disconnected stays out.
    #[test]
    fn forgotten_messages_stay_gone() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        forget(true);
        let epoch = EPOCH.load(Relaxed);
        let mut all = samples(1000);
        all[1].app = "Signal".into();
        merge(all.clone(), epoch);
        merge(all.clone(), epoch);
        assert_eq!(NOTES.lock().unwrap().len(), 2);
        assert_eq!(whatsapp().len(), 1);
        forget(false);
        merge(all, epoch);
        assert!(whatsapp().is_empty());
        assert_eq!(NOTES.lock().unwrap().len(), 1);
        forget(true);
        assert!(NOTES.lock().unwrap().is_empty());
    }
    #[test]
    fn keeps_the_newest_messages() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        forget(true);
        let n = |id, at| Note {
            id,
            at,
            app: "Phone Link".into(),
            who: "Asha".into(),
            text: "Hello".into(),
        };
        merge(
            (0..30).map(|i| n(i, i as i64)).collect(),
            EPOCH.load(Relaxed),
        );
        merge(vec![n(29, 29)], EPOCH.load(Relaxed));
        let notes = NOTES.lock().unwrap();
        assert_eq!((notes.len(), notes[0].id), (20, 29));
        drop(notes);
        let call = |t: &str| {
            Note {
                text: t.into(),
                ..samples(0).remove(0)
            }
            .call()
        };
        assert_eq!(call("Missed video call"), Some(true));
        assert_eq!(call("Incoming voice call"), Some(false));
        assert_eq!(call("📞 Incoming voice call"), Some(false));
        assert_eq!(call("2 missed voice calls"), Some(true));
        for words in [
            "Shall we call it a day?",
            "Let's do a video call",
            "call",
            "I missed your call",
        ] {
            assert_eq!(call(words), None, "{words}");
        }
        assert!(carries("Phone Link", ""));
        assert!(carries("Anything", "Microsoft.YourPhone_8wekyb3d8bbwe!App"));
        assert!(!carries("Calendar", "x"));
        assert_eq!(ago(0, 3700), "1h");
        NOTES.lock().unwrap().clear();
    }
    /// Reports only whether Windows would let Dunes listen. It reads no notification.
    #[test]
    #[ignore = "asks this Windows session"]
    fn access() {
        println!("access state {}", status());
    }
    /// Expects a notification titled "Dunes check" from PowerShell. Prints nothing else.
    #[test]
    #[ignore = "reads Windows notifications"]
    fn reads_a_real_notification() {
        let found = read(|_, id| id.contains("PowerShell")).unwrap();
        let mine = found.iter().find(|n| n.who == "Dunes check").unwrap();
        assert_eq!(mine.text, "Hello from the phone card");
        assert!((Local::now().timestamp() - mine.at).abs() < 120);
        println!("read back: {} / {}", mine.who, mine.text);
    }
}
