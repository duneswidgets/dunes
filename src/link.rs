//! What connected accounts bring to the desktop: mail, events and chats. One thread asks for
//! it, only while a widget that needs it is in view. Everything stays in memory.
use crate::account::{self, Service};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, prelude::BASE64_STANDARD, Engine};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicI64, AtomicPtr, AtomicU8, AtomicUsize, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Mail {
    pub service: Service,
    pub id: String,
    thread: String,
    /// The `Message-ID` header, so a reply lands in the same conversation.
    refers: String,
    pub who: String,
    pub address: String,
    pub subject: String,
    pub at: i64,
    pub unread: bool,
    /// The message on the web, at Microsoft.
    web: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub service: Service,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub place: String,
    /// A checked address of the video call.
    pub join: Option<String>,
    /// The event on the web. Empty when the provider gave none.
    pub web: String,
    /// The color of its calendar, or zero.
    pub color: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub text: String,
    pub mine: bool,
    pub unread: bool,
    pub at: i64,
    /// The chat on the web.
    web: String,
    /// The other person in a chat of two, who can be called.
    pub address: String,
}
#[derive(Default, Clone, PartialEq)]
pub struct Data {
    pub mail: Vec<Mail>,
    pub unread: i64,
    pub events: Vec<Event>,
    pub chats: Vec<Chat>,
    /// The last thing that went wrong, for mail, events and chats.
    pub trouble: [String; 3],
    /// Which of the three was asked for at least once.
    pub known: u8,
    /// Which of the three go on further than what is here.
    pub more: u8,
    /// How far each of them reaches, as asked for in `REACH`.
    reached: [i64; 3],
    /// Mail that is older than what the other mailbox has shown so far.
    spare: Vec<Mail>,
    each: Vec<(Service, i64)>,
}
pub const MAIL: u8 = 1;
pub const EVENTS: u8 = 2;
pub const CHATS: u8 = 4;
static DATA: Mutex<Option<Arc<Data>>> = Mutex::new(None);
/// How much to fetch: mails of each mailbox, days of the calendars and chats. Scrolling to
/// the end of a list asks for more.
const FIRST: [i64; 3] = [30, 30, 25];
const FURTHER: [i64; 3] = [40, 90, 25];
const LAST: [i64; 3] = [500, 365, 200];
static REACH: [AtomicI64; 3] = [
    AtomicI64::new(FIRST[0]),
    AtomicI64::new(FIRST[1]),
    AtomicI64::new(FIRST[2]),
];
/// Someone scrolls near the end of a list.
pub fn further(part: u8) {
    let i = part.trailing_zeros() as usize;
    let d = data();
    let reach = REACH[i].load(Relaxed);
    if d.more & part != 0 && d.reached[i] == reach && reach < LAST[i] {
        REACH[i].store((reach + FURTHER[i]).min(LAST[i]), Relaxed);
        hurry(part);
    }
}
/// Whether a list ends only because Dunes asks for no more than this.
pub fn full(d: &Data, part: u8) -> bool {
    let i = part.trailing_zeros() as usize;
    d.reached[i] >= LAST[i]
}
/// The list is back at its top, so the small amount is enough again.
pub fn rewind(part: u8) {
    let i = part.trailing_zeros() as usize;
    REACH[i].store(FIRST[i], Relaxed);
}
static STAMP: AtomicI64 = AtomicI64::new(0);
static WANTED: [AtomicI64; 3] = [const { AtomicI64::new(0) }; 3];
/// Whether the thread runs. It ends under this lock, so nobody counts on it meanwhile.
static ALIVE: Mutex<bool> = Mutex::new(false);
/// Parts to fetch right away, whatever their pace.
static NOW: AtomicU8 = AtomicU8::new(0);
static BELL: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());
/// The window that hears about news.
pub static HOME: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

pub fn stamp() -> i64 {
    STAMP.load(Relaxed)
}
/// Tell the window that something changed.
pub fn ring() {
    STAMP.fetch_add(1, Relaxed);
    let h = HOME.load(Relaxed);
    if !h.is_null() {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                h,
                crate::native::LINKED,
                0,
                0,
            );
        }
    }
}
pub fn data() -> Arc<Data> {
    let d = DATA.lock().unwrap_or_else(|e| e.into_inner());
    d.clone().unwrap_or_default()
}
/// Counts the accounts that were forgotten. What was on its way for them is dropped.
static EPOCH: AtomicI64 = AtomicI64::new(0);
/// Change the data, unless an account was disconnected since `epoch`.
fn settle(epoch: i64, f: impl FnOnce(&mut Data)) {
    change(|d| {
        if EPOCH.load(Relaxed) == epoch {
            f(d);
        }
    });
}
fn change(f: impl FnOnce(&mut Data)) {
    let mut d = DATA.lock().unwrap_or_else(|e| e.into_inner());
    f(Arc::make_mut(d.get_or_insert_default()));
}
/// Seconds between two looks at mail, calendar and chats.
const PACE: [i64; 3] = [60, 240, 30];
/// How long a part stays wanted. Widgets ask again every half minute.
const FRESH: i64 = 75_000;
/// Keep these parts current while a widget shows them.
pub fn want(ms: i64, parts: u8) {
    if parts == 0 || !account::any() {
        return;
    }
    let mut new = false;
    for (i, w) in WANTED.iter().enumerate() {
        if parts >> i & 1 == 1 {
            new |= ms - w.swap(ms, Relaxed) > FRESH;
        }
    }
    let mut alive = ALIVE.lock().unwrap_or_else(|e| e.into_inner());
    if !*alive {
        *alive = true;
        std::thread::spawn(work);
    } else if new {
        BELL.1.notify_all();
    }
}
/// An event that starts within `span` seconds.
pub fn soon(now: i64, span: i64) -> Option<i64> {
    let d = DATA.lock().unwrap_or_else(|e| e.into_inner());
    let all = d.as_ref()?.events.iter().filter(|e| !e.all_day);
    all.map(|e| e.start)
        .filter(|s| (0..=span).contains(&(s - now)))
        .min()
}
/// Whether a start is less than a minute away.
pub fn close(now: i64) -> bool {
    soon(now, 61).is_some()
}
/// Forget everything that came from an account.
pub fn forget(s: Service) {
    change(|d| {
        EPOCH.fetch_add(1, Relaxed);
        d.mail.retain(|m| m.service != s);
        d.spare.retain(|m| m.service != s);
        d.events.retain(|e| e.service != s);
        d.each.retain(|e| e.0 != s);
        d.unread = d.each.iter().map(|e| e.1).sum();
        if s == Service::Teams {
            d.chats.clear();
        }
        d.trouble = Default::default();
    });
    ring();
}
/// Ask again at once, for example right after signing in.
pub fn hurry(parts: u8) {
    NOW.fetch_or(parts, Relaxed);
    BELL.1.notify_all();
}
fn work() {
    let mut last = [0i64; 3];
    let mut fails = [0u32; 3];
    loop {
        let ms = Local::now().timestamp_millis();
        let live = |i: usize| ms - WANTED[i].load(Relaxed) < FRESH;
        if !(0..3).any(live) || !account::any() {
            let mut alive = ALIVE.lock().unwrap_or_else(|e| e.into_inner());
            let ms = Local::now().timestamp_millis();
            if !account::any() || WANTED.iter().all(|w| ms - w.load(Relaxed) >= FRESH) {
                *alive = false;
                [MAIL, EVENTS, CHATS].into_iter().for_each(rewind);
                return;
            }
            continue;
        }
        let rush = NOW.swap(0, Relaxed);
        for i in (0..3).filter(|i| live(*i)) {
            let part = 1u8 << i;
            if rush & part != 0 || ms - last[i] > (PACE[i] * 1000) << fails[i] {
                last[i] = ms;
                // A service that is down or busy is asked less and less often.
                fails[i] = if look(part) { 0 } else { (fails[i] + 1).min(4) };
            }
        }
        let quiet = BELL.0.lock().unwrap_or_else(|e| e.into_inner());
        let _ = BELL.1.wait_timeout(quiet, Duration::from_secs(10));
    }
}
/// Fetch one part from every account that allows it. False when something went wrong.
pub fn look(part: u8) -> bool {
    let epoch = EPOCH.load(Relaxed);
    let before = data();
    let at = part.trailing_zeros() as usize;
    let reach = REACH[at].load(Relaxed);
    let mut more = false;
    let mut trouble = String::new();
    let mut take = |r: Result<(), String>| {
        if let Err(e) = r {
            trouble = e;
        }
    };
    match part {
        MAIL => {
            let (mut mail, mut count) = (vec![], vec![]);
            let mut floor = i64::MIN;
            for (s, may) in [
                (Service::Google, "gmail.metadata"),
                (Service::Microsoft, "Mail.ReadBasic"),
            ] {
                if !account::may(s, may) {
                    continue;
                }
                let old = data();
                match if s == Service::Google {
                    let known: Vec<_> = old.mail.iter().chain(&old.spare).collect();
                    gmail(&known, reach)
                } else {
                    outlook(reach)
                } {
                    Ok((m, n, rest)) => {
                        // Below this, the mailbox has mail that is not here yet.
                        let last = m.iter().map(|m| m.at).min();
                        if let Some(last) = last.filter(|_| rest) {
                            floor = floor.max(last);
                            more = true;
                        }
                        mail.extend(m);
                        count.push((s, n));
                    }
                    Err(e) => {
                        // Keep what is there while the network is away.
                        let all = old.mail.iter().chain(&old.spare);
                        mail.extend(all.filter(|m| m.service == s).cloned());
                        count.extend(old.each.iter().filter(|c| c.0 == s));
                        more |= old.more & MAIL != 0;
                        take(Err(e));
                    }
                }
            }
            mail.sort_by_key(|m| -m.at);
            let spare = mail.split_off(mail.partition_point(|m| m.at >= floor));
            settle(epoch, |d| {
                (d.mail, d.spare) = (mail, spare);
                d.unread = count.iter().map(|c| c.1).sum();
                d.each = count;
            });
        }
        EVENTS => {
            let mut events = vec![];
            for (s, may) in [
                (Service::Google, "calendar.events.readonly"),
                (Service::Microsoft, "Calendars.Read"),
            ] {
                if !account::may(s, may) {
                    continue;
                }
                let now = Utc::now();
                let found = if s == Service::Google {
                    google_events(now, reach)
                } else {
                    outlook_events(now, reach)
                };
                match found {
                    Ok(e) => events.extend(e),
                    Err(e) => {
                        let old = data();
                        events.extend(old.events.iter().filter(|e| e.service == s).cloned());
                        take(Err(e));
                    }
                }
            }
            more = reach < LAST[at];
            settle(epoch, |d| d.events = tidy(events));
        }
        _ => {
            if account::may(Service::Teams, "Chat.Read") {
                match teams(reach) {
                    Ok((chats, rest)) => {
                        more = rest;
                        settle(epoch, |d| d.chats = chats);
                    }
                    Err(e) => {
                        more = before.more & CHATS != 0;
                        take(Err(e));
                    }
                }
            } else {
                change(|d| d.chats.clear());
            }
        }
    }
    let fine = trouble.is_empty();
    settle(epoch, |d| {
        d.trouble[at] = trouble;
        d.known |= part;
        d.more = d.more & !part | if more && reach < LAST[at] { part } else { 0 };
        if fine {
            d.reached[at] = reach;
        }
    });
    if EPOCH.load(Relaxed) != epoch {
        hurry(part);
    }
    // Nobody paints anything when all is as it was.
    if data() != before {
        ring();
    }
    fine
}
/// Sort events, and show a meeting once that sits in both calendars.
fn tidy(mut all: Vec<Event>) -> Vec<Event> {
    all.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    all.dedup_by(|b, a| {
        let twin = a.start == b.start && a.title == b.title;
        if twin && a.join.is_none() {
            a.join = b.join.take();
        }
        twin
    });
    all.truncate(1500);
    all
}
/// Text from outside, cut to a size that a card can show.
pub fn clean(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'))
        .take(300)
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn text(v: &Value) -> String {
    clean(v.as_str().unwrap_or(""))
}
fn strip(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                out.push(' ');
            }
            c if !inside => out.push(c),
            _ => (),
        }
    }
    let plain = [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(out, |s, (a, b)| s.replace(a, b));
    clean(&plain)
}
/// Places that a click may open. Invitations come from strangers, so everything else,
/// like a file or another program's address, is refused.
const CALLS: [&str; 7] = [
    "meet.google.com",
    "teams.microsoft.com",
    "teams.live.com",
    "teams.cloud.microsoft",
    "zoom.us",
    "webex.com",
    "whereby.com",
];
pub fn safe(link: &str) -> Option<String> {
    trusted(link, &CALLS)
}
/// A web address on one of these servers or below them, and nothing that could be more.
fn trusted(link: &str, hosts: &[&str]) -> Option<String> {
    let rest = link.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let fine = link.len() < 2000
        && link
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'<' | b'>' | b'\\' | b'`'));
    let known = hosts
        .iter()
        .any(|c| host == *c || host.strip_suffix(c).is_some_and(|h| h.ends_with('.')));
    (fine && known).then(|| link.to_string())
}
const GOOGLE: [&str; 2] = ["www.google.com", "calendar.google.com"];
/// The page of an event, at its own provider only.
fn page(link: &Value, hosts: &[&str]) -> String {
    trusted(link.as_str().unwrap_or(""), hosts).unwrap_or_default()
}
/// Where the next part of a long answer is, as a path at Microsoft.
fn onward(v: &Value) -> Option<String> {
    let link = v["@odata.nextLink"].as_str()?;
    let path = link.strip_prefix("https://graph.microsoft.com")?;
    let fine = path.len() < 8000 && path.bytes().all(|b| b.is_ascii_graphic());
    (fine && path.starts_with("/v1.0/me/")).then(|| path.to_string())
}
/// Do something for each, a few at a time, and keep the order.
fn each<T: Sync, R: Send>(all: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..all.len().min(5) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(v) = all.get(i) else { break };
                let r = f(v);
                done.lock().unwrap_or_else(|e| e.into_inner()).push((i, r));
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}
/// The first call address in free text, such as a location field.
fn hidden(text: &str) -> Option<String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | ',' | ';'))
        .find_map(safe)
}

/// Mail, the number of unread ones and whether there is more.
type Letters = Result<(Vec<Mail>, i64, bool), String>;
const GMAIL: &str = "gmail.googleapis.com";
const GRAPH: &str = "graph.microsoft.com";
fn gmail(old: &[&Mail], reach: i64) -> Letters {
    let s = Service::Google;
    let get = |path: String| account::call(s, GMAIL, &path, None);
    let base = "/gmail/v1/users/me";
    let ids = |v: &Value| -> Vec<String> {
        let all = v["messages"].as_array().into_iter().flatten();
        all.filter_map(|m| Some(m["id"].as_str()?.to_string()))
            .collect()
    };
    let list = get(format!(
        "{base}/messages?labelIds=INBOX&maxResults={reach}&fields=messages(id),nextPageToken"
    ))?;
    let box_ = get(format!("{base}/labels/INBOX?fields=messagesUnread"))?;
    let count = box_["messagesUnread"].as_i64().unwrap_or(0);
    // One question tells which are unread, however long the list is.
    let unread = if count > 0 {
        ids(&get(format!(
            "{base}/messages?labelIds=INBOX&labelIds=UNREAD&maxResults={reach}&fields=messages(id)"
        ))?)
    } else {
        vec![]
    };
    let found = each(&ids(&list), |id| {
        if let Some(m) = old.iter().find(|m| m.service == s && m.id == *id) {
            let unread = unread.contains(id);
            return Ok(Mail {
                unread,
                ..(*m).clone()
            });
        }
        let path = format!("{base}/messages/{}?format=metadata&metadataHeaders=From&metadataHeaders=Reply-To&metadataHeaders=Subject&metadataHeaders=Message-ID&fields=id,threadId,internalDate,payload/headers", account::escape(id));
        let v = get(path)?;
        let none = vec![];
        let heads = v["payload"]["headers"].as_array().unwrap_or(&none);
        let head = |name: &str| {
            heads
                .iter()
                .find(|h| {
                    h["name"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
                .map(|h| text(&h["value"]))
                .unwrap_or_default()
        };
        let (who, from) = person(&head("From"));
        let (_, back) = person(&head("Reply-To"));
        Ok(Mail {
            service: s,
            id: id.into(),
            thread: text(&v["threadId"]),
            refers: head("Message-ID"),
            who,
            address: if back.is_empty() { from } else { back },
            subject: subject(head("Subject")),
            at: v["internalDate"]
                .as_str()
                .and_then(|d| d.parse::<i64>().ok())
                .unwrap_or(0)
                / 1000,
            unread: unread.contains(id),
            web: String::new(),
        })
    });
    // A mail that went away meanwhile does not spoil the others. The rest comes next time.
    let trouble = found
        .iter()
        .find_map(|m: &Result<Mail, String>| m.clone().err());
    let mails: Vec<_> = found.into_iter().flatten().collect();
    match trouble {
        Some(e) if mails.is_empty() => Err(e),
        _ => Ok((mails, count, list["nextPageToken"].is_string())),
    }
}
fn subject(s: String) -> String {
    if s.is_empty() {
        "(no subject)".into()
    } else {
        s
    }
}
/// `Name <address>` in its two parts.
fn person(from: &str) -> (String, String) {
    let (name, address) = match from.rsplit_once('<') {
        Some((n, a)) => (n.trim(), a.trim_end_matches('>').trim()),
        None => ("", from.trim()),
    };
    let address = if mailable(address) { address } else { "" };
    let name = name.trim_matches(['"', ' ', '\'']);
    let name = if name.is_empty() {
        address.split('@').next().unwrap_or("")
    } else {
        name
    };
    (name.into(), address.into())
}
fn mailable(a: &str) -> bool {
    let odd = |b: u8| !b.is_ascii_graphic() || b",;:<>()[]\\\"".contains(&b);
    a.len() < 255
        && a.split('@').count() == 2
        && !a.bytes().any(odd)
        && a.split('@').all(|p| !p.is_empty())
}
const WEB: [&str; 4] = [
    "outlook.live.com",
    "outlook.office.com",
    "outlook.office365.com",
    "outlook.cloud.microsoft",
];
fn outlook(reach: i64) -> Letters {
    let get = |path: &str| account::call(Service::Microsoft, GRAPH, path, None);
    let v = get(&format!("/v1.0/me/mailFolders/inbox/messages?$top={reach}&$orderby=receivedDateTime%20desc&$select=id,subject,from,receivedDateTime,isRead,webLink"))?;
    let n = get("/v1.0/me/mailFolders/inbox?$select=unreadItemCount")?;
    let list = v["value"].as_array().cloned().unwrap_or_default();
    let out = list
        .iter()
        .map(|m| {
            let from = &m["from"]["emailAddress"];
            Mail {
                service: Service::Microsoft,
                id: m["id"].as_str().unwrap_or("").into(),
                thread: String::new(),
                refers: String::new(),
                who: text(&from["name"]),
                address: Some(text(&from["address"]))
                    .filter(|a| mailable(a))
                    .unwrap_or_default(),
                subject: subject(text(&m["subject"])),
                at: moment(&m["receivedDateTime"]),
                unread: m["isRead"] == false,
                web: trusted(m["webLink"].as_str().unwrap_or(""), &WEB).unwrap_or_default(),
            }
        })
        .collect();
    let count = n["unreadItemCount"].as_i64().unwrap_or(0);
    Ok((out, count, onward(&v).is_some()))
}
/// Unix seconds of an RFC 3339 time, or of one that is UTC without saying so.
fn moment(v: &Value) -> i64 {
    let s = v.as_str().unwrap_or("");
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.timestamp())
        .or_else(|_| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
                .map(|d| d.and_utc().timestamp())
        })
        .unwrap_or(0)
}
/// Midnight of a date where the person is.
fn midnight(s: &str) -> i64 {
    s.get(..10)
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .and_then(|d| {
            Local
                .from_local_datetime(&d.and_hms_opt(0, 0, 0)?)
                .earliest()
        })
        .map_or(0, |d| d.timestamp())
}
/// From now, which a running meeting still touches, until some days ahead.
fn ahead(now: DateTime<Utc>, days: i64) -> (String, String) {
    let f = |d: DateTime<Utc>| account::escape(&d.format("%Y-%m-%dT%H:%M:%SZ").to_string());
    (f(now), f(now + chrono::Duration::days(days)))
}
/// A color such as `#9fe1e7`, or zero.
fn color(v: &Value) -> u32 {
    let hex = v.as_str().and_then(|s| s.strip_prefix('#'));
    let hex = hex.filter(|h| h.len() == 6 && h.is_ascii());
    hex.and_then(|h| u32::from_str_radix(h, 16).ok())
        .map_or(0, |c| c | 0xff000000)
}
/// The calendars that are ticked in Google Calendar. A sign-in from before Dunes asked for
/// the list gives the main one.
fn google_calendars() -> Result<Vec<(String, u32)>, String> {
    let main = vec![("primary".to_string(), 0)];
    if !account::may(Service::Google, "calendar.calendarlist.readonly") {
        return Ok(main);
    }
    let path = "/calendar/v3/users/me/calendarList?maxResults=100&fields=items(id,primary,selected,backgroundColor)";
    let v = account::call(Service::Google, "www.googleapis.com", path, None)?;
    let all: Vec<_> = (v["items"].as_array().into_iter().flatten())
        .filter(|c| c["primary"] == true || c["selected"] == true)
        .filter_map(|c| {
            let id = if c["primary"] == true {
                "primary"
            } else {
                c["id"].as_str().filter(|s| s.len() < 300)?
            };
            Some((id.to_string(), color(&c["backgroundColor"])))
        })
        .take(20)
        .collect();
    Ok(if all.is_empty() { main } else { all })
}
/// Events of several calendars. One that may no longer be read is left out.
fn gathered(all: Vec<Result<Vec<Event>, String>>) -> Result<Vec<Event>, String> {
    let mut out = vec![];
    let mut first = None;
    let n = all.len();
    let mut gone = 0;
    for r in all {
        match r {
            Ok(e) => out.extend(e),
            Err(e) if e.ends_with("404") || e.ends_with("did not allow this") => {
                gone += 1;
                first.get_or_insert(e);
            }
            Err(e) => return Err(e),
        }
    }
    match first {
        Some(e) if gone == n => Err(e),
        _ => Ok(out),
    }
}
fn google_events(now: DateTime<Utc>, days: i64) -> Result<Vec<Event>, String> {
    let (a, b) = ahead(now, days);
    gathered(each(&google_calendars()?, |(id, color)| {
        let id = account::escape(id);
        let base = format!("/calendar/v3/calendars/{id}/events?timeMin={a}&timeMax={b}&singleEvents=true&orderBy=startTime&maxResults=250&fields=nextPageToken,items(status,summary,location,hangoutLink,htmlLink,start,end,conferenceData/entryPoints(entryPointType,uri),attendees(self,responseStatus))");
        let (mut out, mut token) = (vec![], String::new());
        for _ in 0..6 {
            let path = if token.is_empty() {
                base.clone()
            } else {
                format!("{base}&pageToken={}", account::escape(&token))
            };
            let v = account::call(Service::Google, "www.googleapis.com", &path, None)?;
            out.extend(google_page(&v, *color));
            match v["nextPageToken"].as_str() {
                Some(t) if !t.is_empty() && t.len() < 2000 => token = t.into(),
                _ => break,
            }
        }
        Ok(out)
    }))
}
fn google_page(v: &Value, color: u32) -> Vec<Event> {
    (v["items"].as_array().into_iter().flatten())
        .filter(|e| {
            let said_no = e["attendees"].as_array().is_some_and(|a| {
                a.iter()
                    .any(|p| p["self"] == true && p["responseStatus"] == "declined")
            });
            e["status"] != "cancelled" && !said_no
        })
        .map(|e| {
            let all_day = e["start"]["date"].is_string();
            let at = |v: &Value| match v["date"].as_str() {
                Some(d) => midnight(d),
                None => moment(&v["dateTime"]),
            };
            let place = text(&e["location"]);
            let video = e["conferenceData"]["entryPoints"].as_array();
            let video = video.and_then(|p| {
                let v = p.iter().find(|p| p["entryPointType"] == "video")?;
                safe(v["uri"].as_str()?)
            });
            let web = page(&e["htmlLink"], &GOOGLE);
            event(
                Service::Google,
                text(&e["summary"]),
                (at(&e["start"]), at(&e["end"])),
                all_day,
                e["hangoutLink"].as_str().and_then(safe).or(video),
                place,
                (web, color),
            )
        })
        .collect()
}
fn event(
    service: Service,
    title: String,
    (start, end): (i64, i64),
    all_day: bool,
    join: Option<String>,
    place: String,
    (web, color): (String, u32),
) -> Event {
    let join = join.or_else(|| hidden(&place));
    Event {
        service,
        title: if title.is_empty() {
            "Busy".into()
        } else {
            title
        },
        start,
        end: end.max(start),
        all_day,
        // An address says nothing that the Join button does not.
        place: if place.contains("://") {
            String::new()
        } else {
            place
        },
        join,
        web,
        color,
    }
}
fn outlook_events(now: DateTime<Utc>, days: i64) -> Result<Vec<Event>, String> {
    let get = |path: &str| account::call(Service::Microsoft, GRAPH, path, None);
    let (a, b) = ahead(now, days);
    let all = get("/v1.0/me/calendars?$top=20&$select=id,hexColor")?;
    let mut all: Vec<_> = (all["value"].as_array().into_iter().flatten())
        .filter_map(|c| {
            let id = c["id"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() < 600)?;
            let base = format!("/v1.0/me/calendars/{}/calendarView", account::escape(id));
            Some((base, color(&c["hexColor"])))
        })
        .collect();
    if all.is_empty() {
        all.push(("/v1.0/me/calendarView".into(), 0));
    }
    gathered(each(&all, |(base, color)| {
        let mut path = format!("{base}?startDateTime={a}&endDateTime={b}&$top=200&$orderby=start/dateTime&$select=subject,start,end,isAllDay,isCancelled,onlineMeeting,location,responseStatus,webLink");
        let mut out = vec![];
        for _ in 0..6 {
            let v = get(&path)?;
            out.extend(outlook_page(&v, *color));
            match onward(&v) {
                Some(p) => path = p,
                None => break,
            }
        }
        Ok(out)
    }))
}
fn outlook_page(v: &Value, color: u32) -> Vec<Event> {
    (v["value"].as_array().into_iter().flatten())
        .filter(|e| e["isCancelled"] != true && e["responseStatus"]["response"] != "declined")
        .map(|e| {
            let all_day = e["isAllDay"] == true;
            let at = |v: &Value| {
                if all_day {
                    midnight(v["dateTime"].as_str().unwrap_or(""))
                } else {
                    moment(&v["dateTime"])
                }
            };
            event(
                Service::Microsoft,
                text(&e["subject"]),
                (at(&e["start"]), at(&e["end"])),
                all_day,
                e["onlineMeeting"]["joinUrl"].as_str().and_then(safe),
                text(&e["location"]["displayName"]),
                (page(&e["webLink"], &WEB), color),
            )
        })
        .collect()
}
const TEAMS: [&str; 3] = [
    "teams.microsoft.com",
    "teams.live.com",
    "teams.cloud.microsoft",
];
/// Chats with the newest first, and whether there are more.
fn teams(reach: i64) -> Result<(Vec<Chat>, bool), String> {
    let me = account::who(Service::Teams).map_or(String::new(), |w| w.0);
    let id = account::me(Service::Teams);
    let mut path = "/v1.0/me/chats?$expand=members,lastMessagePreview&$orderby=lastMessagePreview/createdDateTime%20desc&$top=25".to_string();
    let mut out: Vec<Chat> = vec![];
    let mut more = false;
    for _ in 0..(reach + 24) / 25 {
        let v = account::call(Service::Teams, GRAPH, &path, None)?;
        let list = v["value"].as_array().into_iter().flatten();
        for c in list.filter_map(|c| chat(c, &me, &id)) {
            // A message that arrives between two pages moves its chat.
            if out.iter().all(|o| o.id != c.id) {
                out.push(c);
            }
        }
        more = false;
        let Some(next) = onward(&v) else { break };
        (path, more) = (next, true);
    }
    out.sort_by_key(|c| -c.at);
    Ok((out, more))
}
fn chat(c: &Value, me: &str, id: &str) -> Option<Chat> {
    let last = &c["lastMessagePreview"];
    let others: Vec<_> = c["members"]
        .as_array()?
        .iter()
        .filter(|m| {
            // Someone's mail address can differ from the one they sign in with.
            let same = !id.is_empty() && m["userId"] == id;
            !same && !text(&m["email"]).eq_ignore_ascii_case(me)
        })
        .collect();
    let names: Vec<_> = others.iter().map(|m| text(&m["displayName"])).collect();
    let topic = text(&c["topic"]);
    let who = &last["from"]["user"];
    let mine = match others.as_slice() {
        _ if !id.is_empty() => who["id"] == id,
        [one] => who["id"].is_string() && who["id"] != one["userId"],
        _ => false,
    };
    let body = strip(last["body"]["content"].as_str().unwrap_or(""));
    let address = match others.as_slice() {
        [one] if c["chatType"] == "oneOnOne" => text(&one["email"]),
        _ => String::new(),
    };
    let at = moment(&last["createdDateTime"]);
    let read = moment(&c["viewpoint"]["lastMessageReadDateTime"]);
    let title = if topic.is_empty() {
        clean(&names.join(", "))
    } else {
        topic
    };
    Some(Chat {
        id: c["id"].as_str()?.into(),
        title: if title.is_empty() {
            "Chat".into()
        } else {
            title
        },
        text: match at {
            0 => "No messages yet".into(),
            _ if body.is_empty() => "Sent something to look at in Teams".into(),
            _ => body,
        },
        mine,
        unread: !mine && read > 0 && at > read,
        at,
        web: page(&c["webUrl"], &TEAMS),
        address: if mailable(&address) {
            address
        } else {
            String::new()
        },
    })
}

/// Who a message goes to.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Mail(Mail),
    Chat(Chat),
    /// A name and a phone number. WhatsApp itself sends it.
    Phone(String, String),
}
impl Target {
    pub fn name(&self) -> &str {
        match self {
            Target::Mail(m) => &m.who,
            Target::Chat(c) => &c.title,
            Target::Phone(n, _) => n,
        }
    }
    /// What tells two drafts apart.
    pub fn key(&self) -> &str {
        match self {
            Target::Mail(m) => &m.id,
            Target::Chat(c) => &c.id,
            Target::Phone(_, n) => n,
        }
    }
    /// The message itself in the browser, where it can be read and answered.
    pub fn web(&self) -> String {
        match self {
            Target::Mail(m) if m.service == Service::Google => {
                // Someone may be signed in to several Google accounts.
                let who = account::who(Service::Google).map_or(String::new(), |w| w.0);
                let (who, id) = (account::escape(&who), account::escape(&m.thread));
                format!("https://mail.google.com/mail/u/?authuser={who}#inbox/{id}")
            }
            Target::Mail(m) if !m.web.is_empty() => m.web.clone(),
            Target::Mail(_) => "https://outlook.live.com/mail/".into(),
            Target::Chat(c) if !c.web.is_empty() => c.web.clone(),
            Target::Chat(c) => {
                format!(
                    "https://teams.microsoft.com/l/chat/{}/0",
                    account::escape(&c.id)
                )
            }
            Target::Phone(..) => "whatsapp:".into(),
        }
    }
    /// Where a click on the second button leads.
    pub fn aside(&self) -> Option<(&'static str, String)> {
        match self {
            Target::Mail(m) if m.service == Service::Google => Some(("Open in Gmail", self.web())),
            Target::Mail(_) => Some(("Open Outlook", self.web())),
            Target::Chat(c) if !c.address.is_empty() => Some((
                "Call",
                format!(
                    "https://teams.microsoft.com/l/call/0/0?users={}",
                    account::escape(&c.address)
                ),
            )),
            Target::Chat(_) => Some(("Open in Teams", self.web())),
            Target::Phone(_, n) => {
                Some(("Open chat to call", format!("whatsapp://send?phone={n}")))
            }
        }
    }
}
/// Send a message that the person wrote and confirmed. A phone message comes back as an
/// address for WhatsApp, which asks once more before it sends.
pub fn send(to: &Target, words: &str) -> Result<Option<String>, String> {
    let words = words.trim();
    if words.is_empty() {
        return Err("Write something first".into());
    }
    match to {
        Target::Phone(_, n) => {
            let address = format!("whatsapp://send?phone={n}&text={}", account::escape(words));
            // Windows does not open longer addresses.
            if address.len() > 2000 {
                return Err("Too long for WhatsApp".into());
            }
            return Ok(Some(address));
        }
        Target::Mail(m) if m.service == Service::Google => {
            let raw = letter(m, words)?;
            let body = json!({"raw": URL_SAFE_NO_PAD.encode(raw), "threadId": m.thread});
            let path = "/gmail/v1/users/me/messages/send";
            account::call(Service::Google, GMAIL, path, Some(&body))?;
            hurry(MAIL);
        }
        Target::Mail(m) => {
            let path = format!("/v1.0/me/messages/{}/reply", account::escape(&m.id));
            let body = json!({ "comment": words });
            account::call(Service::Microsoft, GRAPH, &path, Some(&body))?;
            hurry(MAIL);
        }
        Target::Chat(c) => {
            let path = format!("/v1.0/chats/{}/messages", account::escape(&c.id));
            let body = json!({"body": {"contentType": "text", "content": words}});
            account::call(Service::Teams, GRAPH, &path, Some(&body))?;
            hurry(CHATS);
        }
    }
    Ok(None)
}
/// A reply as mail servers want it. Nothing from outside can add a header line.
fn letter(m: &Mail, words: &str) -> Result<String, String> {
    if !mailable(&m.address) {
        return Err("This sender has no address to reply to".into());
    }
    let subject = if m.subject.to_lowercase().starts_with("re:") {
        m.subject.clone()
    } else {
        format!("Re: {}", m.subject)
    };
    let refers = &m.refers;
    let safe = refers.starts_with('<')
        && refers.ends_with('>')
        && refers.bytes().all(|b| b.is_ascii_graphic());
    let thread = if safe {
        format!("In-Reply-To: {refers}\r\nReferences: {refers}\r\n")
    } else {
        String::new()
    };
    let body = BASE64_STANDARD.encode(words.replace("\r\n", "\n").replace('\n', "\r\n"));
    let lines: Vec<_> = body
        .as_bytes()
        .chunks(76)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    Ok(format!(
        "To: {}\r\nSubject: {}\r\n{thread}MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n",
        m.address,
        word(&clean(&subject)),
        lines.join("\r\n")
    ))
}
/// Header text. Anything beyond plain ASCII is wrapped in encoded words.
fn word(s: &str) -> String {
    if s.is_ascii() {
        return s.into();
    }
    let mut parts = vec![String::new()];
    for c in s.chars() {
        if parts.last().unwrap().len() + c.len_utf8() > 42 {
            parts.push(String::new());
        }
        parts.last_mut().unwrap().push(c);
    }
    let wrap = |p: &String| format!("=?utf-8?B?{}?=", BASE64_STANDARD.encode(p));
    parts.iter().map(wrap).collect::<Vec<_>>().join("\r\n ")
}
/// People for WhatsApp from text like `Asha +91 98765 43210, Ben +44 7700 900123`.
pub fn people(text: &str) -> Vec<(String, String)> {
    text.split(',')
        .filter_map(|p| {
            let p = p.trim();
            // The number is what stands at the end. Digits in a name, as in "Mum2", stay there:
            // one digit too many would be somebody else's phone.
            let part = |c: char| c.is_ascii_digit() || " ()-./\u{a0}".contains(c);
            let at = p.rfind('+').unwrap_or_else(|| {
                let run = p.trim_end_matches(part).len();
                let glued = p[..run].ends_with(char::is_alphanumeric);
                match p[run..].find(|c: char| !c.is_ascii_digit()) {
                    Some(n) if glued => run + n,
                    _ => run,
                }
            });
            let number = p[at..].replace("(0)", "");
            let digits: String = number.chars().filter(char::is_ascii_digit).collect();
            let digits = digits.strip_prefix("00").unwrap_or(&digits).to_string();
            let name = clean(p[..at].trim_end_matches(|c: char| " (:-".contains(c)));
            (!name.is_empty() && (7..=15).contains(&digits.len())).then_some((name, digits))
        })
        .take(5)
        .collect()
}
/// The event that matters next: one that runs, or the next that starts.
pub fn next(events: &[Event], now: i64) -> Option<&Event> {
    events
        .iter()
        .filter(|e| !e.all_day && e.end > now)
        .min_by_key(|e| {
            if e.start <= now {
                e.end - now
            } else {
                e.start - now
            }
        })
}
/// Made-up entries for the gallery and the pictures.
pub fn sample(now: i64) -> Data {
    let mail = |service, who: &str, subject: &str, ago, unread| Mail {
        service,
        id: who.into(),
        thread: String::new(),
        refers: String::new(),
        who: who.into(),
        address: "sam@example.com".into(),
        subject: subject.into(),
        at: now - ago,
        unread,
        web: String::new(),
    };
    let event = |service, title: &str, start, long, join: bool| Event {
        service,
        title: title.into(),
        start: now + start,
        end: now + start + long,
        all_day: false,
        place: String::new(),
        join: join.then(|| "https://meet.google.com/abc-defg-hij".into()),
        web: String::new(),
        color: 0,
    };
    let chat = |title: &str, text: &str, ago, mine| Chat {
        id: title.into(),
        title: title.into(),
        text: text.into(),
        mine,
        unread: ago < 1000,
        at: now - ago,
        web: String::new(),
        address: "sam@example.com".into(),
    };
    use Service::*;
    Data {
        mail: vec![
            mail(Google, "Maya Chen", "Photos from the weekend", 240, true),
            mail(Microsoft, "Jonas Weber", "Re: Budget for March", 2900, true),
            mail(
                Google,
                "Studio Nord",
                "Your order is on its way",
                9400,
                false,
            ),
            mail(Google, "Priya Nair", "Lunch at two?", 15000, false),
            mail(
                Microsoft,
                "City Library",
                "Two books are ready for you",
                90000,
                false,
            ),
            mail(
                Google,
                "Leo Martins",
                "Re: Tickets for the concert",
                97000,
                true,
            ),
            mail(
                Microsoft,
                "Hanna Berg",
                "Notes from the kickoff",
                110000,
                false,
            ),
            mail(Google, "Rail Europe", "Your seats to Lisbon", 180000, false),
            mail(
                Microsoft,
                "Omar Haddad",
                "Contract, final version",
                270000,
                false,
            ),
        ],
        unread: 4,
        events: vec![
            event(Google, "Design review", 12 * 60, 2700, true),
            event(Microsoft, "Lunch with Priya", 2 * 3600, 3600, false),
            event(Microsoft, "Quarterly planning", 4 * 3600, 5400, true),
            event(Google, "Yoga", 86400, 3600, false),
            event(Microsoft, "Interview with Sofia", 86400 + 9000, 2700, true),
            event(Google, "Dentist", 2 * 86400, 1800, false),
            event(Google, "Team demo", 3 * 86400, 3600, true),
        ],
        chats: vec![
            chat("Elena Rossi", "Can you look at the new mockups?", 90, false),
            chat("Launch team", "Friday works for everyone", 1500, false),
            chat("Tom Baker", "Thanks, that helped a lot", 7000, true),
            chat(
                "Design crew",
                "The new icons are in the folder",
                16000,
                false,
            ),
            chat("Nadia Karim", "See you at the station", 92000, true),
            chat("Support rota", "I can take Thursday", 100000, false),
            chat("Victor Lund", "Sounds good to me", 190000, false),
            chat("Book club", "Chapter four was the best one", 280000, false),
        ],
        trouble: Default::default(),
        known: 7,
        ..Default::default()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::account::tests::{pretend, ALONE, ASKED};
    use crate::model::{Kind, Tile};
    pub fn fill(d: Data) {
        change(|old| *old = d);
    }
    /// Lists as long as someone with a busy life has them.
    pub fn busy(now: i64, n: usize) -> Data {
        let mut d = sample(now);
        let (mail, events, chats) = (d.mail.clone(), d.events.clone(), d.chats.clone());
        for i in d.mail.len()..n {
            let mut m = mail[i % mail.len()].clone();
            (m.id, m.at) = (format!("m{i}"), now - i as i64 * 9000);
            d.mail.push(m);
        }
        for i in d.events.len()..n {
            let mut e = events[i % events.len()].clone();
            (e.start, e.end) = (now + i as i64 * 20000, now + i as i64 * 20000 + 3600);
            (e.all_day, e.color) = (i % 9 == 0, 0xff33b679);
            d.events.push(e);
        }
        for i in d.chats.len()..n {
            let mut c = chats[i % chats.len()].clone();
            (c.id, c.at) = (format!("c{i}"), now - i as i64 * 9000);
            d.chats.push(c);
        }
        d
    }
    /// How often the stand-in still says that the mail is unread.
    static UNREAD: AtomicI64 = AtomicI64::new(0);
    /// What the stand-in for Google and Microsoft knows.
    pub fn answer(path: &str) -> Option<(u16, String)> {
        let soon = |m: i64| (Utc::now() + chrono::Duration::minutes(m)).to_rfc3339();
        let bare = |m: i64| {
            let d = Utc::now() + chrono::Duration::minutes(m);
            d.format("%Y-%m-%dT%H:%M:%S.0000000").to_string()
        };
        let v = if path.contains("labelIds=UNREAD") {
            let left = UNREAD.fetch_sub(1, Relaxed) > 0;
            json!({"messages": if left { json!([{"id": "m1"}]) } else { Value::Null }})
        } else if path.contains("/messages?labelIds") {
            json!({"messages": [{"id": "m1"}]})
        } else if path.contains("/labels/INBOX") {
            json!({"messagesUnread": 3})
        } else if path.contains("/messages/m1?format=metadata") {
            json!({"id": "m1", "threadId": "t1", "labelIds": ["INBOX", "UNREAD"], "internalDate": "1700000000000",
                "payload": {"headers": [{"name": "From", "value": "\"Ana\" <ana@example.com>"}, {"name": "subject", "value": "Grüße\r\nBcc: x@evil.example"},
                {"name": "Message-ID", "value": "<1@example.com>"}]}})
        } else if path.contains("/mailFolders/inbox/messages") {
            json!({"value": [{"id": "o/1=", "subject": null, "from": {"emailAddress": {"name": "Ben", "address": "ben@example.com"}}, "receivedDateTime": "2026-01-02T03:04:05Z", "isRead": true}]})
        } else if path.contains("/mailFolders/inbox?") {
            json!({"unreadItemCount": 2})
        } else if path.contains("/calendars/primary/events") {
            json!({"items": [
                {"summary": "Standup", "start": {"dateTime": soon(10)}, "end": {"dateTime": soon(25)}, "hangoutLink": "https://meet.google.com/abc"},
                {"summary": "Trap", "start": {"dateTime": soon(30)}, "end": {"dateTime": soon(40)}, "hangoutLink": "file:///c:/windows/system32/calc.exe", "location": "https://evil.example/zoom.us"},
                {"summary": "No", "start": {"dateTime": soon(5)}, "end": {"dateTime": soon(6)}, "attendees": [{"self": true, "responseStatus": "declined"}]},
                {"summary": "Holiday", "start": {"date": "2026-12-25"}, "end": {"date": "2026-12-26"}}]})
        } else if path.contains("/calendarList") {
            json!({"items": [{"id": "sam@example.com", "primary": true, "backgroundColor": "#9fe1e7"},
                {"id": "club@group.calendar.google.com", "selected": true, "backgroundColor": "#33b679"}, {"id": "hidden@x"}]})
        } else if path.contains("/calendars/club%40group.calendar.google.com/events") {
            let start = json!({"dateTime": soon(300)});
            let end = json!({"dateTime": soon(360)});
            if path.contains("pageToken=two") {
                json!({"items": [{"summary": "Chess finals", "start": start, "end": end, "htmlLink": "https://evil.example/"}]})
            } else {
                json!({"nextPageToken": "two", "items": [{"summary": "Chess", "start": start, "end": end, "htmlLink": "https://www.google.com/calendar/event?eid=abc"}]})
            }
        } else if path.contains("/me/calendars?") {
            json!({"value": [{"id": "A/1=", "hexColor": ""}]})
        } else if path.contains("/me/calendars/A%2F1%3D/calendarView") {
            json!({"value": [{"subject": "Plan", "isAllDay": false, "isCancelled": false, "start": {"dateTime": bare(60)}, "end": {"dateTime": bare(90)},
                "location": {"displayName": "Zoom https://us02web.zoom.us/j/1?pwd=2"}}]})
        } else if path.contains("/me/chats") {
            json!({"value": [{"id": "19:a@thread.v2", "chatType": "oneOnOne", "topic": null, "members": [
                {"email": "sam@example.com", "displayName": "Sam", "userId": "u1"}, {"email": "eva@example.com", "displayName": "Eva", "userId": "u2"}],
                "viewpoint": {"lastMessageReadDateTime": "2026-01-01T03:04:05Z"}, "webUrl": "https://teams.microsoft.com/l/chat/19%3Aa/0?tenantId=t",
                "lastMessagePreview": {"createdDateTime": "2026-01-02T03:04:05Z", "body": {"content": "<p>Hi &amp; <b>bye</b></p>"}, "from": {"user": {"id": "u2"}}}}]})
        } else {
            return None;
        };
        Some((200, v.to_string()))
    }
    #[test]
    fn accounts_fill_the_cards() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        for s in account::SERVICES {
            pretend(s, "keepsake");
        }
        UNREAD.store(1, Relaxed);
        look(MAIL);
        assert!(data().mail.iter().any(|m| m.id == "m1" && m.unread));
        for part in [EVENTS, CHATS, MAIL] {
            look(part);
        }
        let d = data();
        assert_eq!(
            (d.trouble.concat().as_str(), d.unread, d.mail.len()),
            ("", 5, 2)
        );
        let m = d.mail.iter().find(|m| m.id == "m1").unwrap();
        assert_eq!(
            (m.who.as_str(), m.address.as_str()),
            ("Ana", "ana@example.com")
        );
        // Read meanwhile, and the sender's line break is gone.
        assert!(!m.unread && !m.subject.contains(['\r', '\n']));
        let titles: Vec<_> = d.events.iter().map(|e| e.title.as_str()).collect();
        assert!(titles.contains(&"Standup") && !titles.contains(&"No"));
        let of = |t: &str| d.events.iter().find(|e| e.title == t).unwrap();
        assert_eq!(of("Trap").join, None);
        assert!(of("Plan").join.as_ref().unwrap().contains("zoom.us/j/1"));
        assert!(of("Holiday").all_day);
        // Every calendar that is ticked, page by page, and links only to the provider.
        assert_eq!(
            of("Chess").web,
            "https://www.google.com/calendar/event?eid=abc"
        );
        assert_eq!((of("Chess").color, of("Plan").color), (0xff33b679, 0));
        assert_eq!(of("Chess finals").web, "");
        assert!(d.chats[0].unread);
        let chat = Target::Chat(d.chats[0].clone()).web();
        assert_eq!(
            chat,
            "https://teams.microsoft.com/l/chat/19%3Aa/0?tenantId=t"
        );
        assert_eq!(
            Target::Mail(m.clone()).web(),
            "https://mail.google.com/mail/u/?authuser=sam%40example.com#inbox/t1"
        );
        assert_eq!(
            (d.chats[0].title.as_str(), d.chats[0].text.as_str()),
            ("Eva", "Hi & bye")
        );
        assert!(!d.chats[0].mine);
        // Replies go out once, to the right place.
        ASKED.lock().unwrap().clear();
        for t in [Target::Mail(m.clone()), Target::Chat(d.chats[0].clone())] {
            assert_eq!(send(&t, "On my way\nSam"), Ok(None));
        }
        assert!(send(&Target::Chat(d.chats[0].clone()), "  ").is_err());
        let mut asked = ASKED.lock().unwrap().clone();
        asked.retain(|a| !a.contains("/revoke"));
        assert_eq!(asked.len(), 2);
        assert!(asked[1].contains("/chats/19%3Aa%40thread.v2/messages"));
        let raw: Value = serde_json::from_str(asked[0].split("\r\n\r\n").nth(1).unwrap()).unwrap();
        let raw = URL_SAFE_NO_PAD
            .decode(raw["raw"].as_str().unwrap())
            .unwrap();
        let raw = String::from_utf8(raw).unwrap();
        assert!(raw.starts_with("To: ana@example.com\r\nSubject: =?utf-8?B?"));
        assert!(raw.contains("In-Reply-To: <1@example.com>"));
        assert!(!raw.to_lowercase().contains("\nbcc"));
        for s in account::SERVICES {
            account::disconnect(s);
        }
        for part in [MAIL, EVENTS, CHATS] {
            look(part);
        }
        let d = data();
        assert!(d.mail.is_empty() && d.events.is_empty() && d.chats.is_empty());
        change(|d| *d = Data::default());
    }
    /// Whatever a server sends, the cards keep working and replies stay one clean message.
    #[test]
    fn nonsense_from_servers_is_harmless() {
        use crate::account::tests::TWIST;
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let token = crate::draw::startup();
        for seed in 1..400 {
            for s in account::SERVICES {
                pretend(s, "keepsake");
            }
            account::call(Service::Google, "www.googleapis.com", "/warm", None).unwrap();
            TWIST.store(seed, Relaxed);
            for part in [MAIL, EVENTS, CHATS] {
                look(part);
            }
            TWIST.store(0, Relaxed);
            let d = data();
            for m in &d.mail {
                assert!(m.who.len() < 2000 && m.subject.len() < 2000);
                assert!(
                    !m.address.contains([' ', ',', '<', '\r', '\n']),
                    "{}",
                    m.address
                );
            }
            for e in &d.events {
                assert!(e.join.as_ref().is_none_or(|j| safe(j).is_some()));
            }
            for k in [Kind::Mail, Kind::Agenda, Kind::Meeting, Kind::Chats] {
                let t = Tile::new(crate::model::Spec::template(k), false);
                crate::widgets::card(&t, 1., &Local::now());
                for y in [40., 80., 130., 170.] {
                    crate::social::click(&t, 150., y, Utc::now().timestamp());
                }
            }
        }
        for s in account::SERVICES {
            account::disconnect(s);
        }
        change(|d| *d = Data::default());
        crate::widgets::relax();
        unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
    }
    /// An answer that arrives after "Disconnect" must not bring the mail back.
    #[test]
    fn late_answers_are_dropped() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        pretend(Service::Google, "keepsake");
        assert!(look(MAIL) && look(EVENTS) && !data().mail.is_empty());
        let epoch = EPOCH.load(Relaxed);
        let (mail, events) = (data().mail.clone(), data().events.clone());
        account::disconnect(Service::Google);
        forget(Service::Google);
        settle(epoch, |d| (d.mail, d.events) = (mail, events));
        assert!(data().mail.is_empty() && data().events.is_empty());
        change(|d| *d = Data::default());
    }
    /// Scrolling asks for more once, until there is no more.
    #[test]
    fn lists_grow_on_demand() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        rewind(MAIL);
        let reach = || REACH[0].load(Relaxed);
        change(|d| {
            *d = Data::default();
            (d.more, d.reached[0]) = (MAIL, FIRST[0]);
        });
        further(MAIL);
        further(MAIL);
        assert_eq!(reach(), FIRST[0] + FURTHER[0], "once per answer");
        for _ in 0..40 {
            change(|d| d.reached[0] = reach());
            further(MAIL);
        }
        assert_eq!(reach(), LAST[0]);
        rewind(MAIL);
        change(|d| *d = Data::default());
        further(MAIL);
        assert_eq!(reach(), FIRST[0], "nothing more to get");
        assert_eq!(
            each(&[3, 1, 2, 9, 8, 7, 5], |v| v * 2),
            [6, 2, 4, 18, 16, 14, 10]
        );
        let next = |s: &str| onward(&json!({"@odata.nextLink": s}));
        let good = "https://graph.microsoft.com/v1.0/me/chats?$skiptoken=a";
        assert_eq!(next(good).unwrap(), "/v1.0/me/chats?$skiptoken=a");
        for bad in [
            "https://graph.microsoft.com.evil.example/v1.0/me/chats",
            "https://evil.example/v1.0/me/",
            "https://graph.microsoft.com/v1.0/me/a b",
            "https://graph.microsoft.com/v1.0/users",
        ] {
            assert_eq!(next(bad), None);
        }
        assert_eq!(color(&json!("#é1234")), 0);
        NOW.store(0, Relaxed);
    }
    #[test]
    fn only_call_addresses_open() {
        assert!(trusted("https://outlook.office365.com/owa/?ItemID=a%2B", &WEB).is_some());
        assert!(trusted("https://outlook.live.com.evil.example/", &WEB).is_none());
        assert!(safe("https://meet.google.com/abc-defg-hij").is_some());
        assert!(safe("https://us02web.zoom.us/j/123?pwd=a").is_some());
        for bad in [
            "http://meet.google.com/abc",
            "https://meet.google.com.evil.example/",
            "https://evilzoom.us/",
            "https://meet.google.com@evil.example/",
            "https://meet.google.com/a b",
            "https://meet.google.com/\" calc",
            "ms-settings:privacy",
            "file:///c:/x.exe",
            r"\\server\share",
        ] {
            assert_eq!(safe(bad), None, "{bad}");
        }
    }
    #[test]
    fn people_have_names_and_numbers() {
        let p = people("Asha +91 98765 43210, Ben (44) 7700-900123, 12, Nobody");
        assert_eq!(p[0], ("Asha".into(), "919876543210".into()));
        assert_eq!(p.len(), 2);
        assert_eq!(p[1], ("Ben".into(), "447700900123".into()));
        for (text, name, number) in [
            ("Mum2 +91 98765 43210", "Mum2", "919876543210"),
            ("Mum2 919876543210", "Mum2", "919876543210"),
            ("Flat 4B 919876543210", "Flat 4B", "919876543210"),
            ("Asha: 0091 98765-43210", "Asha", "919876543210"),
            ("Ben +44 (0)7700 900123", "Ben", "447700900123"),
            ("Zoë 🎉 (44) 7700900123", "Zoë 🎉", "447700900123"),
        ] {
            assert_eq!(people(text), [(name.into(), number.into())], "{text}");
        }
        for bad in [
            "",
            ",,,",
            "+",
            "919876543210",
            "A 12",
            "A +1234567890123456",
            "é",
        ] {
            assert!(people(bad).is_empty(), "{bad}");
        }
        assert_eq!(person("x@y.z"), ("x".into(), "x@y.z".into()));
        assert_eq!(person("A <a@b, c@d>").1, "");
    }
    #[test]
    fn the_next_event_wins() {
        let d = sample(1000);
        assert_eq!(next(&d.events, 1000).unwrap().title, "Design review");
        assert_eq!(
            next(&d.events, 1000 + 4000).unwrap().title,
            "Lunch with Priya"
        );
        assert!(next(&d.events, 999999).is_none());
    }
}
