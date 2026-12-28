//! Cards for mail, calendars, meetings and chats, and what a click on them does.
use crate::{
    account::{self, Service},
    draw::*,
    inbox,
    link::{self, Data, Target},
    model::{Kind, Tile},
};
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};
use std::sync::Arc;
use Kind::*;

/// What a click asks the app to do.
#[derive(Debug, PartialEq)]
pub enum Go {
    Nothing,
    Open(String),
    Write(Target),
    /// Show the page with the accounts.
    Accounts,
    /// Ask Windows for access to notifications.
    Listen,
}
fn sample(t: &Tile) -> bool {
    t.file == "sample"
}
fn data(t: &Tile, now: i64) -> Arc<Data> {
    if sample(t) {
        Arc::new(link::sample(now))
    } else {
        link::data()
    }
}
fn linked(t: &Tile) -> bool {
    use Service::*;
    sample(t)
        || match t.kind() {
            Mail => {
                account::may(Google, "gmail.metadata") || account::may(Microsoft, "Mail.ReadBasic")
            }
            Chats => account::may(Teams, "Chat.Read"),
            _ => {
                account::may(Google, "calendar.events.readonly")
                    || account::may(Microsoft, "Calendars.Read")
            }
        }
}
/// What a widget needs from the accounts while it is in view.
pub fn needs(t: &Tile) -> u8 {
    needs_of(t.kind())
}
fn needs_of(k: Kind) -> u8 {
    match k {
        Mail => link::MAIL,
        Agenda | Meeting | Calendar => link::EVENTS,
        Chats => link::CHATS,
        _ => 0,
    }
}
fn notes(t: &Tile, now: i64) -> Vec<inbox::Note> {
    if sample(t) {
        inbox::samples(now)
    } else if t.count == 1 {
        inbox::whatsapp()
    } else {
        vec![]
    }
}
fn people(t: &Tile) -> Vec<(String, String)> {
    if sample(t) {
        link::people("Asha 919000000001, Ben 449000000002, Mum 919000000003")
    } else {
        link::people(&t.spec.text)
    }
}

/// An event as a calendar shows it.
pub struct Plan {
    pub title: String,
    pub color: u32,
    pub all_day: bool,
    pub start: DateTime<Local>,
}
/// The first and last day of everything in the connected calendars.
pub fn plans(t: &Tile, now: i64) -> Vec<(NaiveDate, NaiveDate, Plan)> {
    if !linked(t) {
        return vec![];
    }
    let d = data(t, now);
    (d.events.iter())
        .map(|e| {
            let (start, end) = (clock(e.start), clock((e.end - 1).max(e.start)));
            let color = if e.color == 0 {
                tint(e.service)
            } else {
                e.color
            };
            let plan = Plan {
                title: e.title.clone(),
                color,
                all_day: e.all_day,
                start,
            };
            (start.date_naive(), end.date_naive(), plan)
        })
        .collect()
}

/// The part of a tall card that stays while its list moves below.
pub const HEAD: f32 = 60.;
/// Cards with a list that scrolls.
pub fn scrolls(t: &Tile) -> bool {
    matches!(t.kind(), Mail | Agenda | Chats) && t.spec.span() == 2
}
const DAY: f32 = 30.;
const LINE: f32 = 48.;
/// A list left alone goes back to its top after this many milliseconds.
const REST: i64 = 180_000;
enum Entry {
    Day(String),
    Mail(usize),
    Chat(usize),
    Event(usize),
    /// What comes after the last line.
    End(&'static str),
}
struct Line {
    y: f32,
    high: f32,
    what: Entry,
}
fn day_name(at: i64, now: i64) -> String {
    let (d, today) = (clock(at), clock(now));
    match d.num_days_from_ce() - today.num_days_from_ce() {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        -6..=6 => d.format("%A").to_string(),
        _ if d.year() == today.year() => d.format("%A, %-d %B").to_string(),
        _ => d.format("%-d %B %Y").to_string(),
    }
}
/// Everything in the list of a tall card, from top to bottom, and how high it is.
fn lines(k: Kind, d: &Data, now: i64) -> (Vec<Line>, f32) {
    let mut out: Vec<Line> = vec![];
    let mut y = 0.;
    let mut last = i32::MIN;
    let mut put = |day: Option<i64>, high: f32, what: Entry| {
        if let Some(at) = day {
            let n = clock(at).num_days_from_ce();
            if n != last {
                last = n;
                let what = Entry::Day(day_name(at, now));
                out.push(Line { y, high: DAY, what });
                y += DAY;
            }
        }
        out.push(Line { y, high, what });
        y += high;
    };
    let (part, end) = match k {
        Mail => {
            for (i, m) in d.mail.iter().enumerate() {
                put(Some(m.at), LINE, Entry::Mail(i));
            }
            (link::MAIL, "Older mail is in your mailbox")
        }
        Chats => {
            for (i, c) in d.chats.iter().enumerate() {
                put(Some(c.at).filter(|at| *at > 0), LINE, Entry::Chat(i));
            }
            (link::CHATS, "Older chats are in Teams")
        }
        _ => {
            for i in upcoming(d, now) {
                let at = d.events[i].start.max(now);
                put(Some(at), LINE, Entry::Event(i));
            }
            (link::EVENTS, "That is the year ahead")
        }
    };
    if !nothing(d, k) {
        let text = if d.more & part != 0 {
            "Loading more…"
        } else if link::full(d, part) {
            end
        } else {
            "That is everything"
        };
        put(None, 40., Entry::End(text));
    }
    (out, y + 8.)
}
fn nothing(d: &Data, k: Kind) -> bool {
    match k {
        Mail => d.mail.is_empty(),
        Chats => d.chats.is_empty(),
        _ => d.events.is_empty(),
    }
}
/// Move the list of a tall card. `None` when it has nothing to move, otherwise whether it did.
pub fn wheel(t: &mut Tile, delta: f32, ms: i64) -> Option<bool> {
    let room = room(t, ms / 1000)?;
    let goal = (t.reel.goal - delta * 0.8).clamp(0., room);
    let moved = (goal - t.reel.goal).abs() > 0.5;
    if moved {
        if t.reel.at == t.reel.goal {
            t.reel.ms = ms;
        }
        (t.reel.goal, t.reel.used) = (goal, ms);
    }
    Some(moved)
}
/// How far the list can move.
fn room(t: &Tile, now: i64) -> Option<f32> {
    if !scrolls(t) || !linked(t) {
        return None;
    }
    let high = lines(t.kind(), &data(t, now), now).1;
    Some((high - (t.spec.high() - HEAD)).max(0.)).filter(|r| *r > 0.)
}
/// Bring the list closer to where it should be, and fetch more before its end is in view.
pub fn glide(t: &mut Tile, ms: i64) {
    if !scrolls(t) {
        return;
    }
    let room = room(t, ms / 1000).unwrap_or(0.);
    let r = &mut t.reel;
    if r.goal > 0. && !(0..REST).contains(&(ms - r.used)) {
        r.goal = 0.;
        link::rewind(needs_of(t.spec.kind));
    }
    r.goal = r.goal.min(room);
    let dt = (ms - r.ms).clamp(1, 60) as f32 / 1000.;
    r.ms = ms;
    let gap = r.goal - r.at;
    r.at += gap * (1. - (-dt * 16.).exp());
    if gap.abs() < 0.5 || t.spec.motion == crate::model::Motion::Still {
        r.at = r.goal;
    }
    // At rest near the top, a full screen of reserve is enough.
    if r.goal + 500. > room && t.file != "sample" && linked(t) {
        link::further(needs(t));
    }
}

const LIST: f32 = 62.;
const STEP: f32 = 42.;
fn line_at(y: f32) -> Option<usize> {
    (y > LIST - 22.).then(|| ((y - LIST + 21.) / STEP) as usize)
}
const FACES: f32 = 152.;
fn face(i: usize, n: usize) -> f32 {
    38. + i as f32 * (344. / n.max(4) as f32)
}
pub fn click(t: &Tile, x: f32, y: f32, now: i64) -> Go {
    if t.spec.span() == 1 && t.kind() != Meeting {
        return small_click(t, y, now);
    }
    if t.kind() == Whatsapp {
        let all = people(t);
        if !all.is_empty() && y > FACES - 24. {
            let n = all.len();
            let i = (0..n).find(|i| (x - face(*i, n)).abs() < 34.);
            if let Some(i) = i {
                let (name, number) = all[i].clone();
                return Go::Write(Target::Phone(name, number));
            }
            return Go::Nothing;
        }
        if !inbox::open() || t.count == 0 {
            return Go::Listen;
        }
        // A chat with one of the favorites can be answered from here.
        let notes = notes(t, now);
        let from = line_at(y).and_then(|i| notes.get(i));
        let known = from.and_then(|n| all.iter().find(|p| p.0.eq_ignore_ascii_case(&n.who)));
        return match known {
            Some((name, number)) => Go::Write(Target::Phone(name.clone(), number.clone())),
            None => Go::Open("whatsapp:".into()),
        };
    }
    if !linked(t) {
        return Go::Accounts;
    }
    let d = data(t, now);
    if scrolls(t) {
        return list_click(t, &d, x, y, now);
    }
    if t.kind() == Meeting && x > 180. {
        let i = ((y - SOON) / 44.).floor();
        let e = ahead(&d, now).get(i.max(0.) as usize).copied();
        return Go::Open(match e.filter(|_| i >= 0.) {
            Some(e) => page(e),
            None => calendar(home()).into(),
        });
    }
    match link::next(&d.events, now) {
        Some(e) if y > 126. => match &e.join {
            Some(j) => Go::Open(j.clone()),
            None => Go::Open(page(e)),
        },
        Some(e) => Go::Open(page(e)),
        None if y > 126. && home() == Service::Google => {
            Go::Open("https://meet.google.com/new".into())
        }
        None => Go::Open(calendar(home()).into()),
    }
}
const SOON: f32 = 42.;
/// What follows the next meeting.
fn ahead(d: &Data, now: i64) -> Vec<&link::Event> {
    let next = link::next(&d.events, now);
    (upcoming(d, now).into_iter())
        .map(|i| &d.events[i])
        .filter(|e| !next.is_some_and(|n| std::ptr::eq(n, *e)))
        .take(3)
        .collect()
}
/// The right half of the meeting card: what comes after.
pub fn later(c: &mut Canvas, t: &Tile, time: &DateTime<Local>) {
    use crate::panel::{LEFT, RIGHT};
    let w = RIGHT - LEFT;
    let now = time.timestamp();
    let soft = 0xd0ffffff;
    c.label("After that", LEFT, 26., w, 14., 1, 0xffffffff);
    let d = data(t, now);
    let all = if linked(t) { ahead(&d, now) } else { vec![] };
    if all.is_empty() {
        let text = if linked(t) {
            "Nothing else is planned."
        } else {
            "Your next events show up here."
        };
        for (i, l) in crate::widgets::wrap(c, text, w, 12.5, 0).iter().enumerate() {
            c.label(l, LEFT, 52. + 16. * i as f32, w, 12.5, 0, soft);
        }
        return;
    }
    for (i, e) in all.into_iter().enumerate() {
        let y = SOON + 18. + i as f32 * 44.;
        c.rect(LEFT - 8., y - 18., w + 16., 39., 12., 0x1effffff);
        c.rect(LEFT, y - 11., 3., 25., 1.5, 0xffffffff);
        c.label(&e.title, LEFT + 11., y - 6., w - 13., 12.5, 1, 0xffffffff);
        let at = clock(e.start);
        let day = day_name(e.start.max(now), now);
        let line = if e.all_day {
            format!("{day}  ·  all day")
        } else {
            format!("{day}  ·  {}", at.format("%H:%M"))
        };
        c.label(&line, LEFT + 11., y + 10., w - 13., 11.5, 0, soft);
    }
}
/// One line of a square card: who, what about, when, and whether it is new.
pub type Brief = (String, String, String, bool);
/// Where the lines of a square begin, and how far they are apart.
const TOP: f32 = 50.;
const GAP: f32 = 40.;
/// A square with a badge, a number and the latest three lines.
pub fn brief(
    c: &mut Canvas,
    icon: &str,
    title: &str,
    count: &str,
    col: u32,
    lines: &[Brief],
    cols: [u32; 4],
) {
    let [_, _, ink, soft] = cols;
    c.blend(
        14.,
        12.,
        30.,
        30.,
        10.,
        70.,
        &[(0., mix(col, 0xffffffff, 0.3)), (1., col)],
    );
    if icon.len() < 3 {
        c.center(icon, 29., 26.5, 30., 15., 1, 0xffffffff);
    } else {
        c.icon(icon, 29., 27., 14., 0xffffffff);
    }
    let w = c.measure(count, 15., 1).min(60.);
    c.label(title, 53., 27., 106. - w, 14., 1, ink);
    c.text(count, 100., 27., 66., 15., 1, col, 2);
    for (i, (who, text, at, new)) in lines.iter().take(3).enumerate() {
        let y = TOP + 13. + i as f32 * GAP;
        if i > 0 {
            c.line(16., y - 13., 164., y - 13., 0.8, fade(ink, 0.08));
        }
        let room = c.measure(at, 11., 0);
        let x = if *new { 24. } else { 16. };
        if *new {
            c.dot(18.5, y, 2.8, col);
        }
        c.label(who, x, y - 0.5, 162. - room - x, 12.5, 1, ink);
        c.text(at, 100., y - 0.5, 65., 11., 0, soft, 2);
        c.label(text, 16., y + 15., 152., 11.5, 0, soft);
    }
    if lines.is_empty() {
        c.icon("\u{E73E}", 90., 92., 24., fade(soft, 0.8));
        c.center("All caught up", 90., 124., 160., 14., 1, ink);
    }
}
/// A square that still needs something before it can show anything.
pub fn ask(
    c: &mut Canvas,
    icon: &str,
    hues: [u32; 2],
    [head, line, act]: [&str; 3],
    cols: [u32; 4],
) {
    let [_, _, ink, soft] = cols;
    c.glow(44., 44., 80., fade(hues[0], 0.26));
    let light = mix(hues[0], 0xffffffff, 0.25);
    c.blend(16., 16., 46., 46., 15., 60., &[(0., light), (1., hues[1])]);
    c.icon(icon, 39., 39., 21., 0xffffffff);
    c.label(head, 16., 86., 154., 15.5, 1, ink);
    c.label(line, 16., 106., 154., 12., 0, soft);
    c.rect(16., 130., 148., 34., 17., hues[0]);
    c.center(act, 90., 146.5, 140., 13., 1, 0xffffffff);
}
fn hm(at: i64) -> String {
    clock(at).format("%H:%M").to_string()
}
fn small(c: &mut Canvas, t: &Tile, now: i64, cols: [u32; 4]) {
    let title = &t.spec.title;
    if t.kind() == Whatsapp {
        let col = t.spec.accent(0xff1fa855);
        if !(sample(t) || t.count == 1 && inbox::open()) {
            let text = if t.count == 0 {
                ["WhatsApp", "Messages as they come", "Connect"]
            } else {
                [
                    "One switch missing",
                    "Let Dunes read alerts",
                    "Open Settings",
                ]
            };
            return ask(c, "\u{E717}", [col, 0xff128c5a], text, cols);
        }
        let all: Vec<Brief> = (notes(t, now).into_iter())
            .map(|n| (n.who, n.text, ago(n.at, now), false))
            .collect();
        return brief(c, "\u{E717}", title, "", col, &all, cols);
    }
    let (icon, col, part) = match t.kind() {
        Mail => ("\u{E715}", 0xffe5533d, link::MAIL),
        Chats => ("\u{E8BD}", 0xff6a6fe0, link::CHATS),
        _ => ("\u{E787}", 0xff3d7df5, link::EVENTS),
    };
    let col = t.spec.accent(col);
    if !linked(t) {
        let (head, line) = match t.kind() {
            Mail => ("Your inbox", "Gmail and Outlook"),
            Chats => ("Teams chats", "From work or school"),
            _ => ("What is ahead", "Google and Outlook"),
        };
        let hues = [col, mix(col, 0xff101430, 0.25)];
        return ask(c, icon, hues, [head, line, "Connect"], cols);
    }
    let d = data(t, now);
    if d.known & part == 0 && nothing(&d, t.kind()) {
        let line = status(&d, part, "");
        return ask(c, icon, [col, col], [title, &line, "Open"], cols);
    }
    let number = |n: i64| if n > 0 { n.to_string() } else { String::new() };
    match t.kind() {
        Mail => {
            let all: Vec<Brief> = (d.mail.iter().take(3))
                .map(|m| (m.who.clone(), m.subject.clone(), ago(m.at, now), m.unread))
                .collect();
            brief(c, icon, title, &number(d.unread), col, &all, cols);
        }
        Chats => {
            let all: Vec<Brief> = (d.chats.iter().take(3))
                .map(|m| {
                    let at = if m.at > 0 {
                        ago(m.at, now)
                    } else {
                        String::new()
                    };
                    (m.title.clone(), m.text.clone(), at, m.unread)
                })
                .collect();
            let new = d.chats.iter().filter(|c| c.unread).count() as i64;
            brief(c, icon, title, &number(new), col, &all, cols);
        }
        _ => {
            let all = upcoming(&d, now);
            let today = clock(now).date_naive();
            let left = all
                .iter()
                .filter(|i| clock(d.events[**i].start).date_naive() <= today);
            let left = number(left.count() as i64);
            let all: Vec<Brief> = (all.into_iter().take(3).map(|i| &d.events[i]))
                .map(|e| {
                    let when = if e.all_day {
                        "All day".into()
                    } else {
                        hm(e.start)
                    };
                    (
                        e.title.clone(),
                        day_name(e.start.max(now), now),
                        when,
                        false,
                    )
                })
                .collect();
            let day = clock(now).day().to_string();
            brief(
                c,
                &day,
                &clock(now).format("%A").to_string(),
                &left,
                col,
                &all,
                cols,
            );
        }
    }
}
fn small_click(t: &Tile, y: f32, now: i64) -> Go {
    let line = (y > TOP).then(|| ((y - TOP) / GAP) as usize);
    if t.kind() == Whatsapp {
        if !sample(t) && !(t.count == 1 && inbox::open()) {
            return Go::Listen;
        }
        let notes = notes(t, now);
        let from = line.and_then(|i| notes.get(i));
        let all = people(t);
        let known = from.and_then(|n| all.iter().find(|p| p.0.eq_ignore_ascii_case(&n.who)));
        return match known {
            Some((name, number)) => Go::Write(Target::Phone(name.clone(), number.clone())),
            None => Go::Open("whatsapp:".into()),
        };
    }
    if !linked(t) {
        return Go::Accounts;
    }
    let d = data(t, now);
    let found = match (t.kind(), line) {
        (Mail, Some(i)) => d.mail.get(i).map(|m| Target::Mail(m.clone()).web()),
        (Chats, Some(i)) => d.chats.get(i).map(|m| Target::Chat(m.clone()).web()),
        (Agenda, Some(i)) => upcoming(&d, now).get(i).map(|i| page(&d.events[*i])),
        _ => None,
    };
    Go::Open(found.unwrap_or_else(|| front(t.kind()).into()))
}
/// The place where everything of this kind is.
fn front(k: Kind) -> &'static str {
    match k {
        Mail if account::may(Service::Google, "gmail.metadata") => "https://mail.google.com/",
        Mail => "https://outlook.live.com/mail/",
        Chats => "https://teams.microsoft.com/",
        _ => calendar(home()),
    }
}
/// A line opens in the browser. The arrow at its end answers from here.
fn list_click(t: &Tile, d: &Data, x: f32, y: f32, now: i64) -> Go {
    let inbox = front(t.kind());
    if y < HEAD {
        return Go::Open(inbox.into());
    }
    let at = y - HEAD + t.reel.at;
    let all = lines(t.kind(), d, now).0;
    let Some(l) = all.iter().find(|l| at >= l.y && at < l.y + l.high) else {
        return Go::Nothing;
    };
    let answer = x > REPLY - 17. && at > l.y + l.high * 0.4;
    let open = |to: Target| {
        if answer {
            Go::Write(to)
        } else {
            Go::Open(to.web())
        }
    };
    match l.what {
        Entry::Mail(i) => open(Target::Mail(d.mail[i].clone())),
        Entry::Chat(i) => open(Target::Chat(d.chats[i].clone())),
        Entry::Event(i) => match &d.events[i].join {
            Some(j) if x > 292. => Go::Open(j.clone()),
            _ => Go::Open(page(&d.events[i])),
        },
        Entry::End(_) => Go::Open(inbox.into()),
        Entry::Day(_) => Go::Nothing,
    }
}
/// The event itself, or at least its calendar.
fn page(e: &link::Event) -> String {
    if e.web.is_empty() {
        calendar(e.service).into()
    } else {
        e.web.clone()
    }
}
fn home() -> Service {
    if account::may(Service::Microsoft, "Calendars.Read")
        && !account::may(Service::Google, "calendar.events.readonly")
    {
        Service::Microsoft
    } else {
        Service::Google
    }
}
fn calendar(s: Service) -> &'static str {
    if s == Service::Google {
        "https://calendar.google.com/"
    } else {
        "https://outlook.live.com/calendar/"
    }
}
/// What is still ahead, day by day, with whole days first as in a calendar.
fn upcoming(d: &Data, now: i64) -> Vec<usize> {
    let mut all: Vec<_> = (0..d.events.len())
        .filter(|i| d.events[*i].end > now)
        .collect();
    let day = |at: i64| clock(at).num_days_from_ce();
    all.sort_by_key(|i| {
        let e = &d.events[*i];
        (day(e.start.max(now)), !e.all_day, e.start)
    });
    all
}
fn clock(at: i64) -> DateTime<Local> {
    Local.timestamp_opt(at, 0).earliest().unwrap_or_default()
}

fn colors(dark: bool) -> [u32; 4] {
    if dark {
        [0xff2b2f3c, 0xff1f222c, 0xfff3f5fb, 0xffa3acbe]
    } else {
        [0xffffffff, 0xfff5f7fc, 0xff1c2029, 0xff6b7380]
    }
}
pub fn hue(who: &str) -> u32 {
    let all = [
        0xff5f86f0u32,
        0xffe0558a,
        0xff1fa489,
        0xffe9803a,
        0xff8b63e6,
    ];
    all[who.bytes().map(usize::from).sum::<usize>() % 5]
}
pub fn avatar(c: &mut Canvas, who: &str, x: f32, y: f32, r: f32) {
    let col = hue(who);
    let light = mix(col, 0xffffffff, 0.35);
    c.blend(
        x - r,
        y - r,
        r * 2.,
        r * 2.,
        r,
        60.,
        &[(0., light), (1., col)],
    );
    let first = who.chars().find(|c| c.is_alphanumeric()).unwrap_or('#');
    let first = first.to_uppercase().to_string();
    c.center(&first, x, y - 0.5, r * 2., r * 0.95, 1, 0xffffffff);
}
fn ago(at: i64, now: i64) -> String {
    match now - at {
        ..60 => "now".into(),
        s @ ..3600 => format!("{}m", s / 60),
        s @ ..86400 => format!("{}h", s / 3600),
        s @ ..604800 => format!("{}d", s / 86400),
        _ => clock(at).format("%-d %b").to_string(),
    }
}
struct Row<'a> {
    who: &'a str,
    text: &'a str,
    at: i64,
    strong: bool,
    /// A call, and whether nobody answered it.
    call: Option<bool>,
    /// Whether it can be answered from here.
    reply: bool,
}
/// Where the arrow to answer sits.
const REPLY: f32 = 350.;
fn row(c: &mut Canvas, y: f32, r: Row, now: i64, [_, _, ink, soft]: [u32; 4]) {
    avatar(c, r.who, 34., y, 16.);
    let weight = r.strong as u8;
    c.label(r.who, 63., y - 8.5, 224., 14., 1, ink);
    let (mut x, mut col) = (63., if r.strong { ink } else { soft });
    if let Some(missed) = r.call {
        col = if missed { 0xffe0485c } else { 0xff22a06b };
        c.icon("\u{E717}", 69., y + 9., 11.5, col);
        x = 81.;
    }
    let end = if r.reply { REPLY - 14. } else { 358. };
    c.label(r.text, x, y + 8.5, end - x, 13., weight, col);
    if r.at > 0 {
        c.text(&ago(r.at, now), 290., y - 8.5, 72., 11.5, 0, soft, 2);
    }
    if r.reply {
        c.icon("\u{E97A}", REPLY, y + 8.5, 12., fade(soft, 0.75));
    }
    if r.strong {
        c.dot(10., y, 3.6, 0xff3d7df5);
    }
}
fn pill(c: &mut Canvas, text: &str, right: f32, y: f32, col: u32) {
    let w = c.measure(text, 11.5, 1) + 18.;
    c.rect(right - w, y - 10.5, w, 21., 10.5, fade(col, 0.16));
    c.center(text, right - w / 2., y - 0.5, w, 11.5, 1, col);
}
/// A card that explains itself while nothing is connected.
fn invite(
    c: &mut Canvas,
    icon: &str,
    hues: [u32; 2],
    [head, one, two, button]: [&str; 4],
    cols: [u32; 4],
) {
    let [_, _, ink, soft] = cols;
    c.glow(312., 88., 92., fade(hues[0], 0.3));
    for (x, y, r, a) in [
        (274., 46., 5., 0.5),
        (350., 132., 7., 0.4),
        (356., 52., 4., 0.7),
    ] {
        c.dot(x, y, r, fade(hues[1], a));
    }
    let light = mix(hues[0], 0xffffffff, 0.25);
    c.shadow(278., 60., 68., 68., 22., 12., 0.25);
    c.blend(278., 54., 68., 68., 22., 60., &[(0., light), (1., hues[1])]);
    c.icon(icon, 312., 88., 30., 0xffffffff);
    c.label(head, 22., 42., 240., 21., 1, ink);
    c.label(one, 22., 69., 240., 13.5, 0, soft);
    c.label(two, 22., 87., 240., 13.5, 0, soft);
    let w = c.measure(button, 13.5, 1) + 34.;
    c.rect(22., 118., w, 34., 17., hues[0]);
    c.center(button, 22. + w / 2., 134.5, w, 13.5, 1, 0xffffffff);
}
/// The list of a tall card between its head and its lower edge.
fn list(c: &mut Canvas, t: &Tile, d: &Data, now: i64, cols: [u32; 4], col: u32) {
    let [back, _, ink, soft] = cols;
    let (all, high) = lines(t.kind(), d, now);
    let tall = t.spec.high();
    let view = tall - HEAD;
    let at = t.reel.at.clamp(0., (high - view).max(0.));
    let st = c.save(0., 0., 1.);
    c.clip_box(0., HEAD, 380., view);
    for l in &all {
        let y = HEAD + l.y - at;
        if y > tall || y + l.high < HEAD {
            continue;
        }
        let mid = y + l.high / 2.;
        match &l.what {
            Entry::Day(name) => {
                c.label(name, 20., y + 18., 300., 12., 1, mix(soft, col, 0.45));
            }
            Entry::End(text) => c.center(text, 190., mid, 300., 12., 0, soft),
            Entry::Mail(i) => {
                let m = &d.mail[*i];
                let r = Row {
                    who: &m.who,
                    text: &m.subject,
                    at: m.at,
                    strong: m.unread,
                    call: None,
                    reply: true,
                };
                row(c, mid, r, now, cols);
            }
            Entry::Chat(i) => {
                let m = &d.chats[*i];
                let own = format!("You: {}", m.text);
                let r = Row {
                    who: &m.title,
                    text: if m.mine { &own } else { &m.text },
                    at: m.at,
                    strong: m.unread,
                    call: None,
                    reply: true,
                };
                row(c, mid, r, now, cols);
            }
            Entry::Event(i) => event(c, &d.events[*i], mid, now, [ink, soft, col]),
        }
    }
    // Lines fade out under the head instead of being cut.
    if at > 0. {
        let k = (at / 12.).min(1.);
        let edge = [(0., fade(back, k)), (1., fade(back, 0.))];
        c.blend(0., HEAD, 380., 14., 0., 90., &edge);
    }
    c.restore(st);
    if high > view {
        let room = view - 34.;
        let len = (room * view / high).max(26.);
        let y = HEAD + 4. + (room - len) * at / (high - view);
        c.rect(371., y, 3., len, 1.5, fade(soft, 0.45));
    }
}
fn header(c: &mut Canvas, y: f32, title: &str, icon: &str, col: u32, ink: u32) {
    c.icon(icon, 29., y + 0.5, 16., col);
    c.label(title, 46., y, 180., 18., 1, ink);
}
fn quiet(
    c: &mut Canvas,
    mid: f32,
    icon: &str,
    head: &str,
    line: &str,
    [_, _, ink, soft]: [u32; 4],
) {
    c.icon(icon, 190., mid - 12., 26., fade(soft, 0.8));
    c.center(head, 190., mid + 22., 340., 15., 1, ink);
    c.center(line, 190., mid + 43., 340., 12.5, 0, soft);
}
pub fn paint(c: &mut Canvas, t: &Tile, time: &DateTime<Local>, dark: bool) {
    let cols = colors(dark);
    let now = time.timestamp();
    let high = t.spec.high();
    c.blend(
        0.,
        0.,
        c.card,
        high,
        0.,
        90.,
        &[(0., cols[0]), (1., cols[1])],
    );
    let tint = t.spec.accent(match t.kind() {
        Mail => 0xffe8503a,
        Agenda => 0xff3f7cf4,
        Chats => 0xff6264d8,
        _ => 0xff25b866,
    });
    crate::more::glaze(c, high, tint, if dark { 0.2 } else { 0.15 });
    if high > 180. && !linked(t) {
        // The invitation is made for a small card and sits in the middle of a tall one.
        let st = c.save(0., 100., 1.);
        welcome(c, t, cols);
        return c.restore(st);
    }
    if c.card <= 180. && t.kind() != Meeting {
        return small(c, t, now, cols);
    }
    if high <= 180. && !linked(t) && matches!(t.kind(), Mail | Agenda | Chats) {
        return welcome(c, t, cols);
    }
    match t.kind() {
        Meeting => meeting(c, t, time),
        Agenda => agenda(c, t, time, cols),
        Mail => mail(c, t, now, cols),
        Chats => chats(c, t, now, cols),
        _ => whatsapp(c, t, now, cols),
    }
}
/// The line under a list when an account has a problem.
fn status(d: &Data, part: u8, empty: &'static str) -> String {
    if d.known & part == 0 {
        "Looking…".into()
    } else if d.trouble[part.trailing_zeros() as usize].is_empty() {
        empty.into()
    } else {
        d.trouble[part.trailing_zeros() as usize].clone()
    }
}
fn welcome(c: &mut Canvas, t: &Tile, cols: [u32; 4]) {
    let (icon, hues, text) = match t.kind() {
        Mail => (
            "\u{E715}",
            [0xffe5533d, 0xffc73a62],
            [
                "Your inbox, quietly",
                "Who wrote and what about, from",
                "Gmail and Outlook.",
                "Connect",
            ],
        ),
        Chats => (
            "\u{E8BD}",
            [0xff6a6fe0, 0xff4b4fb8],
            [
                "Teams, at a glance",
                "All chats from your work",
                "or school account.",
                "Connect",
            ],
        ),
        _ => (
            "\u{E787}",
            [0xff3d7df5, 0xff2a56c8],
            [
                "See what is ahead",
                "Google and Outlook calendars",
                "in one calm list.",
                "Connect",
            ],
        ),
    };
    invite(c, icon, [t.spec.accent(hues[0]), hues[1]], text, cols);
}
fn mail(c: &mut Canvas, t: &Tile, now: i64, cols: [u32; 4]) {
    let col = t.spec.accent(0xffe5533d);
    let d = data(t, now);
    header(c, 30., &t.spec.title, "\u{E715}", col, cols[2]);
    if d.unread > 0 {
        pill(c, &format!("{} unread", d.unread), 360., 30., col);
    }
    if d.mail.is_empty() {
        let line = status(&d, link::MAIL, "New mail lands here by itself.");
        return quiet(
            c,
            60. + t.spec.high() * 0.32,
            "\u{E715}",
            "Nothing in your inbox",
            &line,
            cols,
        );
    }
    list(c, t, &d, now, cols, col);
}
fn chats(c: &mut Canvas, t: &Tile, now: i64, cols: [u32; 4]) {
    let col = t.spec.accent(0xff6a6fe0);
    let d = data(t, now);
    header(c, 30., &t.spec.title, "\u{E8BD}", col, cols[2]);
    let new = d.chats.iter().filter(|c| c.unread).count();
    if new > 0 {
        pill(c, &format!("{new} new"), 360., 30., col);
    }
    if d.chats.is_empty() {
        let line = status(&d, link::CHATS, "New chats land here by themselves.");
        return quiet(
            c,
            60. + t.spec.high() * 0.32,
            "\u{E8BD}",
            "No chats yet",
            &line,
            cols,
        );
    }
    list(c, t, &d, now, cols, col);
}
fn whatsapp(c: &mut Canvas, t: &Tile, now: i64, cols: [u32; 4]) {
    let col = t.spec.accent(0xff1fa855);
    let all = people(t);
    let notes = notes(t, now);
    let live = sample(t) || t.count == 1 && inbox::open();
    if !live && all.is_empty() {
        let text = if t.count == 0 {
            [
                "WhatsApp nearby",
                "Messages and calls as they come in,",
                "favorites one click away.",
                "Connect",
            ]
        } else {
            [
                "One switch is missing",
                "Windows must let Dunes read",
                "notifications. Turn it on once.",
                "Open Settings",
            ]
        };
        return invite(c, "\u{E717}", [col, 0xff128c5a], text, cols);
    }
    header(c, 24., &t.spec.title, "\u{E717}", col, cols[2]);
    if live {
        pill(c, "Live", 362., 26., col);
    } else {
        pill(c, "Turn on messages", 362., 26., col);
    }
    let room = if all.is_empty() { 3 } else { 1 };
    if notes.is_empty() {
        if all.is_empty() {
            let line = "Messages and calls show up while WhatsApp runs.";
            return quiet(c, 90., "\u{E8BD}", "All caught up", line, cols);
        }
        let line = if live {
            "All caught up"
        } else {
            "Pick a favorite to write to"
        };
        c.label(line, 20., 70., 340., 15., 1, cols[2]);
        c.label(
            "Nothing is sent before you press Send in WhatsApp.",
            20.,
            92.,
            340.,
            12.5,
            0,
            cols[3],
        );
    }
    for (i, n) in notes.iter().take(room).enumerate() {
        let r = Row {
            who: &n.who,
            text: &n.text,
            at: n.at,
            strong: false,
            call: n.call(),
            reply: false,
        };
        row(c, LIST + i as f32 * STEP, r, now, cols);
    }
    if !all.is_empty() {
        c.rect(12., FACES - 42., 356., 60., 20., fade(col, 0.1));
        for (i, (name, _)) in all.iter().enumerate() {
            let x = face(i, all.len());
            avatar(c, name, x, FACES - 19., 14.);
            let first = name.split(' ').next().unwrap_or(name);
            c.center(first, x, FACES + 5.5, 52., 11.5, 1, cols[2]);
        }
    }
}
fn hours(e: &link::Event, now: i64) -> String {
    let (a, b) = (clock(e.start), clock(e.end));
    let days = (e.end - e.start + 43_200) / 86_400;
    let hm = |d: &DateTime<Local>| d.format("%H:%M").to_string();
    if e.all_day {
        return if days > 1 {
            format!("{days} days")
        } else {
            "All day".into()
        };
    }
    if e.start <= now {
        return format!("Now, until {}", hm(&b));
    }
    format!("{}\u{2009}–\u{2009}{}", hm(&a), hm(&b))
}
fn tint(s: Service) -> u32 {
    if s == Service::Google {
        0xff3d7df5
    } else {
        0xff8a5cf0
    }
}
/// The date on a small leaf, what is left of today, and then everything ahead.
fn agenda(c: &mut Canvas, t: &Tile, time: &DateTime<Local>, cols: [u32; 4]) {
    let col = t.spec.accent(0xff3d7df5);
    let now = time.timestamp();
    let [_, _, ink, soft] = cols;
    let light = mix(col, 0xffffffff, 0.28);
    c.blend(16., 12., 42., 42., 13., 80., &[(0., light), (1., col)]);
    c.center(&time.day().to_string(), 37., 32.5, 40., 21., 1, 0xffffffff);
    c.label(&time.format("%A").to_string(), 70., 24., 180., 17., 1, ink);
    let d = data(t, now);
    let today = (d.events.iter())
        .filter(|e| e.end > now && clock(e.start).date_naive() <= time.date_naive())
        .count();
    let left = match today {
        0 => "Nothing more today".into(),
        n => format!("{n} left today"),
    };
    c.label(&left, 70., 43.5, 180., 12.5, 0, soft);
    c.text(
        &time.format("%B").to_string(),
        250.,
        24.,
        110.,
        13.,
        1,
        col,
        2,
    );
    if upcoming(&d, now).is_empty() {
        let line = status(&d, link::EVENTS, "Your calendars are clear.");
        return quiet(
            c,
            60. + t.spec.high() * 0.32,
            "\u{E73E}",
            "Nothing ahead",
            &line,
            cols,
        );
    }
    list(c, t, &d, now, cols, col);
}
fn event(c: &mut Canvas, e: &link::Event, y: f32, now: i64, [ink, soft, col]: [u32; 3]) {
    let shade = if e.color == 0 {
        tint(e.service)
    } else {
        e.color
    };
    let on = e.start <= now && !e.all_day;
    if on {
        c.rect(12., y - 23., 352., 46., 14., fade(shade, 0.14));
    }
    c.rect(20., y - 15., 3.6, 30., 1.8, shade);
    let join = e.join.is_some();
    let room = if join { 252. } else { 324. };
    c.label(&e.title, 33., y - 8.5, room, 14., 1, ink);
    let mut line = hours(e, now);
    if !e.place.is_empty() {
        line += &format!("  ·  {}", e.place);
    }
    let strong = if on { mix(shade, ink, 0.35) } else { soft };
    c.label(&line, 33., y + 9., room, 12.5, on as u8, strong);
    if join {
        let (back, text) = if e.start - now < 600 {
            (0xff1fa26a, 0xffffffff)
        } else {
            (fade(col, 0.15), col)
        };
        c.rect(300., y - 14., 58., 28., 14., back);
        c.center("Join", 329., y - 0.5, 56., 13., 1, text);
    }
}
/// The sky of this card warms up as the meeting comes closer, and turns green once it runs.
fn meeting(c: &mut Canvas, t: &Tile, time: &DateTime<Local>) {
    const FULL: [(f32, u32); 2] = [(0., 0xff5b6fd8), (1., 0xff3a3f93)];
    let now = time.timestamp();
    let d = data(t, now);
    let linked = linked(t);
    let next = link::next(&d.events, now).filter(|_| linked);
    let left = next.map_or(i64::MAX, |e| e.start - now);
    let near = 1. - smooth(120., 1800., left.clamp(0, 99999) as f32);
    let (top, low) = if left <= 0 {
        (0xff2fb27c, 0xff116a5c)
    } else {
        (
            mix(FULL[0].1, 0xffff9a5a, near),
            mix(FULL[1].1, 0xffc8406a, near),
        )
    };
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        70.,
        &[(0., t.spec.accent(top)), (1., low)],
    );
    c.glow(150., 22., 90., 0x40ffffff);
    c.icon("\u{E714}", 28., 29., 15., 0xffffffff);
    let button = |c: &mut Canvas, text: &str, strong: bool| {
        let (back, ink) = if strong {
            (0xffffffff, low)
        } else {
            (0x30ffffff, 0xffffffff)
        };
        c.rect(16., 132., 148., 34., 17., back);
        c.center(text, 90., 148.5, 140., 13.5, 1, ink);
    };
    let Some(e) = next else {
        let (head, line, act) = if !linked {
            ("Never late", "Join with one click", "Connect")
        } else if d.known & link::EVENTS == 0 {
            ("Looking…", "Reading your calendar", "Open calendar")
        } else if home() == Service::Google {
            ("All clear", "No meetings ahead", "Start a Meet")
        } else {
            ("All clear", "No meetings ahead", "Open calendar")
        };
        c.label(head, 18., 74., 150., 22., 1, 0xffffffff);
        c.label(line, 18., 100., 150., 13., 0, 0xe0ffffff);
        return button(c, act, !linked);
    };
    // A ring that closes during the last hour.
    let k = 1. - left.clamp(0, 3600) as f32 / 3600.;
    c.arc(151., 29., 11., 0., 360., 3., 0x40ffffff);
    if k > 0. {
        c.arc(151., 29., 11., -90., 360. * k, 3., 0xffffffff);
    }
    let (big, small) = match left {
        ..=0 => (
            "Now".into(),
            format!("until {}", clock(e.end).format("%H:%M")),
        ),
        s @ 1..60 => (s.to_string(), "sec".into()),
        s @ ..3600 => ((s / 60).to_string(), "min".into()),
        _ => {
            let a = clock(e.start);
            let days = a.num_days_from_ce() - time.num_days_from_ce();
            let day = match days {
                0 => "today".into(),
                1 => "tomorrow".into(),
                _ => a.format("%a").to_string(),
            };
            (a.format("%H:%M").to_string(), day)
        }
    };
    let w = c.measure(&big, 34., 1);
    c.label(&big, 17., 72., 150., 34., 1, 0xffffffff);
    c.label(&small, 23. + w, 78., 140. - w, 13., 1, 0xe0ffffff);
    c.label(&e.title, 18., 106., 148., 14., 1, 0xffffffff);
    if e.join.is_some() {
        button(c, "Join", left < 600);
    } else {
        button(c, "Open calendar", false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Spec;
    /// The middle of the line that holds this, as the card shows it.
    fn find(t: &Tile, now: i64, name: &str) -> f32 {
        let d = data(t, now);
        let all = lines(t.kind(), &d, now).0;
        let l = all.iter().find(|l| match l.what {
            Entry::Mail(i) => d.mail[i].who == name,
            Entry::Chat(i) => d.chats[i].title == name,
            Entry::Event(i) => d.events[i].title == name,
            _ => false,
        });
        let l = l.unwrap_or_else(|| panic!("{name}"));
        HEAD + l.y + l.high / 2. - t.reel.at
    }
    #[test]
    fn clicks_lead_somewhere() {
        let _one = account::tests::ALONE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let now = 1_800_000_000;
        let mut t = Tile::new(Spec::template(Mail), false);
        t.file = "sample".into();
        let open = |t: &Tile, x: f32, y: f32, part: &str| match click(t, x, y, now) {
            Go::Open(a) => assert!(a.starts_with("https://") && a.contains(part), "{a}"),
            other => panic!("{part}: {other:?}"),
        };
        // A message opens on the web. Only the arrow answers from here.
        let y = find(&t, now, "Maya Chen");
        open(&t, 100., y, "mail.google.com");
        open(&t, REPLY, y - 14., "mail.google.com");
        assert!(
            matches!(click(&t, REPLY, y + 9., now), Go::Write(Target::Mail(m)) if m.who == "Maya Chen")
        );
        open(&t, 100., find(&t, now, "Jonas Weber"), "outlook");
        open(&t, 100., 20., "outlook");
        // The same spot means another message once the list has moved.
        assert_eq!(wheel(&mut t, -120., now * 1000), Some(true));
        for i in 0..200 {
            glide(&mut t, now * 1000 + i * 16);
        }
        assert_eq!(t.reel.at, 96.);
        let y = find(&t, now, "Leo Martins");
        assert!(
            matches!(click(&t, REPLY, y + 9., now), Go::Write(Target::Mail(m)) if m.who == "Leo Martins")
        );
        while wheel(&mut t, -600., now * 1000) == Some(true) {}
        let all = lines(Mail, &data(&t, now), now).1;
        assert_eq!(t.reel.goal, all - (t.spec.high() - HEAD));
        glide(&mut t, now * 1000 + REST);
        assert_eq!(t.reel.goal, 0., "back at the top after a while");
        t.reel = Default::default();
        t.spec.kind = Meeting;
        let Go::Open(a) = click(&t, 90., 150., now) else {
            panic!()
        };
        assert!(a.starts_with("https://meet.google.com/"));
        assert_eq!(wheel(&mut t, -120., 0), None);
        t.spec.kind = Agenda;
        let y = find(&t, now, "Design review");
        open(&t, 330., y, "meet");
        open(&t, 200., y, "calendar");
        t.spec.kind = Whatsapp;
        assert!(
            matches!(click(&t, face(1, 3), 140., now), Go::Write(Target::Phone(n, _)) if n == "Ben")
        );
        t.spec.kind = Chats;
        open(
            &t,
            100.,
            find(&t, now, "Launch team"),
            "teams.microsoft.com",
        );
    }
    /// Long lists stay in order, fit the card at every position and cost little.
    #[test]
    fn long_lists() {
        let now = 1_800_000_000;
        let d = link::tests::busy(now, 400);
        for k in [Mail, Agenda, Chats] {
            let (all, high) = lines(k, &d, now);
            let mut y = 0.;
            for l in &all {
                assert_eq!(l.y, y);
                y += l.high;
            }
            assert_eq!(high, y + 8.);
            let n = (all.iter())
                .filter(|l| !matches!(l.what, Entry::Day(_) | Entry::End(_)))
                .count();
            assert_eq!(n, 400, "{k:?}");
        }
        let heads: Vec<_> = (lines(Agenda, &d, now).0.iter())
            .filter_map(|l| match &l.what {
                Entry::Day(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(heads[..2], ["Today", "Tomorrow"]);
        let once: std::collections::HashSet<_> = heads.iter().collect();
        assert_eq!(once.len(), heads.len(), "every day has one head");
    }
    #[test]
    fn a_fresh_card_asks_to_connect() {
        let _one = account::tests::ALONE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for k in [Mail, Agenda, Meeting, Chats] {
            let t = Tile::new(Spec::template(k), false);
            assert_eq!(click(&t, 90., 140., 0), Go::Accounts);
            assert_eq!(wheel(&mut t.clone(), -120., 0), None);
        }
        let t = Tile::new(Spec::template(Whatsapp), false);
        assert_eq!(click(&t, 90., 140., 0), Go::Listen);
    }
}
