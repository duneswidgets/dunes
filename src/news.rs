//! Headlines with a picture, one at a time. Microsoft's Bing News feed needs no key.
//! The BBC feed steps in when Bing has nothing for the country.
use crate::{creator, draw::*, link, model::Tile, widgets};
use chrono::{DateTime, Local};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Mutex,
    },
};

const BING: &str = "www.bing.com";
const BBC: &str = "feeds.bbci.co.uk";
const MOST: usize = 10;
/// Seconds between two looks at a topic.
const FRESH: i64 = 900;
/// Pictures kept as they came, and pictures kept unpacked.
const PICTURES: usize = 24;
const UNPACKED: usize = 4;
const SIDE: i32 = 264;

#[derive(Clone, Debug, PartialEq)]
pub struct Story {
    pub title: String,
    pub source: String,
    pub link: String,
    /// Host and path of the picture. The path is empty without one.
    pub image: (&'static str, String),
    pub when: i64,
    pub bing: bool,
}
#[derive(Default)]
struct Feed {
    stories: Vec<Rc<Story>>,
    /// When the stories came, when Dunes last asked and how often in vain.
    at: i64,
    tried: i64,
    fails: u32,
    used: i64,
}
enum Haul {
    Feed(String, Option<Vec<Story>>),
    Picture(String, Vec<u8>),
}
struct Art {
    id: String,
    square: Option<Canvas>,
    tint: u32,
}
#[derive(Default)]
struct Desk {
    feeds: HashMap<String, Feed>,
    /// Newest last. An empty one could not be loaded.
    pictures: Vec<(String, Vec<u8>)>,
    art: Vec<Rc<Art>>,
    stamp: i64,
}
// What the cards show changes only on the window thread, so a click always opens
// the story that was visible.
thread_local! { static DESK: RefCell<Desk> = RefCell::default(); }
static LANDED: Mutex<Vec<Haul>> = Mutex::new(vec![]);
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn stamp() -> i64 {
    DESK.with_borrow(|d| d.stamp)
}
/// Release the unpacked pictures.
pub fn relax() {
    DESK.with_borrow_mut(|d| d.art.clear());
}

/// The topic of a widget. Empty stands for the news of the country.
fn topic(text: &str) -> String {
    let s: String = link::clean(text).chars().take(80).collect();
    let s = s.trim().to_lowercase();
    // Bing answers such words with a web page instead of a feed.
    if matches!(
        s.as_str(),
        "news" | "top news" | "latest news" | "headlines" | "top stories" | "top" | "latest"
    ) {
        return String::new();
    }
    s
}
impl Desk {
    fn land(&mut self, now: i64) {
        let hauls = std::mem::take(&mut *LANDED.lock().unwrap_or_else(|e| e.into_inner()));
        for haul in hauls {
            self.stamp += 1;
            match haul {
                Haul::Picture(id, data) => {
                    self.pictures.retain(|(i, _)| *i != id);
                    if self.pictures.len() >= PICTURES {
                        self.pictures.remove(0);
                    }
                    self.pictures.push((id, data));
                }
                Haul::Feed(topic, got) => {
                    let f = self.feeds.entry(topic).or_default();
                    match got {
                        Some(stories) => {
                            f.stories = stories.into_iter().map(Rc::new).collect();
                            (f.at, f.fails) = (now, 0);
                            // A picture that did not load gets another chance.
                            self.pictures.retain(|(_, p)| !p.is_empty());
                        }
                        None => f.fails = (f.fails + 1).min(5),
                    }
                }
            }
        }
    }
}
fn due(f: &Feed, now: i64) -> bool {
    let wait = match f.fails {
        0 => FRESH,
        n => (30i64 << n).min(FRESH),
    };
    !(0..wait).contains(&(now - f.tried))
}
/// Keep the news of a visible widget fresh. Loads one thing at a time.
pub fn want(t: &mut Tile, now: i64) {
    let topic = topic(&t.spec.text);
    let job = DESK.with_borrow_mut(|d| {
        d.land(now);
        // Topics nobody shows any more.
        d.feeds
            .retain(|k, f| *k == topic || (0..3600).contains(&(now - f.used)));
        let f = d.feeds.entry(topic.clone()).or_default();
        f.used = now;
        if t.count != f.at && f.at != 0 {
            // Fresh headlines start with the first.
            (t.count, t.page) = (f.at, 0);
        }
        if BUSY.load(SeqCst) {
            return None;
        }
        if due(f, now) {
            f.tried = now;
            return Some(Err(topic));
        }
        // The visible picture first, then the one behind the next arrow.
        (0..2).find_map(|i| {
            let s = f
                .stories
                .get((t.page as usize + i) % f.stories.len().max(1))?;
            let missing = !s.image.1.is_empty() && !d.pictures.iter().any(|(k, _)| *k == s.image.1);
            missing.then(|| Ok(s.image.clone()))
        })
    });
    let Some(job) = job else { return };
    BUSY.store(true, SeqCst);
    std::thread::spawn(move || {
        let haul = match job {
            Err(topic) => {
                let got = gather(&topic, now);
                Haul::Feed(topic, got)
            }
            Ok((host, path)) => {
                let data = creator::fetch(host, &path, 400 << 10).unwrap_or_default();
                Haul::Picture(path, if picture(&data) { data } else { vec![] })
            }
        };
        LANDED.lock().unwrap_or_else(|e| e.into_inner()).push(haul);
        BUSY.store(false, SeqCst);
        link::ring();
    });
}
/// Windows can read more formats than a news picture ever needs.
fn picture(b: &[u8]) -> bool {
    b.starts_with(&[0xff, 0xd8, 0xff]) || b.starts_with(b"\x89PNG\r\n\x1a\n")
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
/// The name of the country chosen in Windows and the matching market, such as en-IN.
fn home() -> (String, String) {
    use windows_sys::Win32::Globalization::*;
    let text = |b: &[u16], n: i32| {
        String::from_utf16_lossy(&b[..(n.max(1) as usize - 1).min(b.len())]).to_string()
    };
    let (mut code, mut name, mut lang) = ([0u16; 16], [0u16; 128], [0u16; 85]);
    let (code, name, lang) = unsafe {
        let n = GetUserDefaultGeoName(code.as_mut_ptr(), 16);
        let m = GetGeoInfoEx(code.as_ptr(), GEO_FRIENDLYNAME, name.as_mut_ptr(), 128);
        let l = GetUserDefaultLocaleName(lang.as_mut_ptr(), 85);
        (text(&code, n), text(&name, m), text(&lang, l))
    };
    let lang = lang.split('-').next().unwrap_or("").to_lowercase();
    let plain = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic());
    let market = if plain(&lang) && plain(&code) {
        format!("{lang}-{code}")
    } else {
        "en-US".into()
    };
    let name = if name.trim().is_empty() {
        "world".into()
    } else {
        name
    };
    (name, market)
}
/// `None` when nothing could be reached, so older headlines stay.
fn gather(topic: &str, now: i64) -> Option<Vec<Story>> {
    let (country, market) = home();
    let subject = if topic.is_empty() { &country } else { topic };
    let mut found: Vec<Story> = vec![];
    let mut reached = false;
    // The past day, then the past week, then any time for a rare topic.
    for span in ["&qft=interval%3d%227%22", "&qft=interval%3d%228%22", ""] {
        let path = format!(
            "/news/search?q={}&format=rss&mkt={market}&count=20{span}",
            encode(subject)
        );
        let Ok(data) = creator::fetch(BING, &path, 1 << 20) else {
            break;
        };
        reached = true;
        for s in read(&String::from_utf8_lossy(&data), true, now) {
            if !found.iter().any(|f| f.title == s.title) {
                found.push(s);
            }
        }
        if found.len() >= 4 {
            break;
        }
    }
    if found.is_empty() && topic.is_empty() {
        if let Ok(data) = creator::fetch(BBC, "/news/rss.xml", 1 << 20) {
            reached = true;
            found = read(&String::from_utf8_lossy(&data), false, now);
        }
    }
    // Stories with a picture come first.
    found.sort_by_key(|s| s.image.1.is_empty());
    found.truncate(MOST);
    reached.then_some(found)
}

/// Text between `<name …>` and `</name>`.
fn field<'a>(s: &'a str, name: &str) -> &'a str {
    let open = format!("<{name}");
    let mut rest = s;
    while let Some(i) = rest.find(&open) {
        rest = &rest[i + open.len()..];
        if !rest.starts_with(['>', ' ']) {
            continue;
        }
        let Some((_, body)) = rest.split_once('>') else {
            break;
        };
        return body.split_once(&format!("</{name}>")).map_or("", |v| v.0);
    }
    ""
}
/// Plain text of a field, with its entities resolved once.
fn plain(s: &str) -> String {
    let s = s.trim();
    if let Some(v) = s.strip_prefix("<![CDATA[") {
        return v.strip_suffix("]]>").unwrap_or(v).to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let end = rest.bytes().take(10).position(|b| b == b';');
        let c = end.and_then(|e| match &rest[..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => {
                let n = n.strip_prefix('#')?;
                match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok(),
                    None => n.parse().ok(),
                }
                .and_then(char::from_u32)
            }
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}
fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'%' {
            let hex = |c: &u8| (*c as char).to_digit(16);
            out.push((hex(b.get(i + 1)?)? * 16 + hex(b.get(i + 2)?)?) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
/// Only a plain, encrypted web address may reach the browser.
fn web(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    s.len() < 2000
        && host.contains('.')
        && !host.starts_with('.')
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        && !s
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || "\"'<>\\^`{|}".contains(c))
}
/// The address of the article itself rather than the counter in front of it.
fn article(link: &str, bing: bool) -> Option<String> {
    if bing {
        let real = link
            .split(['?', '&'])
            .find_map(|p| p.strip_prefix("url="))
            .and_then(decode)
            .filter(|s| web(s));
        if real.is_some() {
            return real;
        }
        let rest = link.split_once("://")?.1;
        let safe = format!("https://{rest}");
        return (rest.starts_with("www.bing.com/news/") && web(&safe)).then_some(safe);
    }
    web(link).then(|| link.to_string())
}
/// Pictures come only from the two services themselves.
fn thumb(item: &str, bing: bool) -> (&'static str, String) {
    let safe = |s: &str| {
        !s.is_empty()
            && s.len() < 300
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
    };
    if bing {
        let url = plain(field(item, "News:Image"));
        let id = url.split(['?', '&']).find_map(|p| p.strip_prefix("id="));
        if let Some(id) = id.filter(|s| safe(s)) {
            let path = format!("/th?id={id}&pid=News&w={SIDE}&h={SIDE}&c=14");
            return (BING, path);
        }
    } else if let Some((_, tag)) = item.split_once("<media:thumbnail ") {
        let url = tag
            .split('>')
            .next()
            .and_then(|t| t.split_once("url=\""))
            .and_then(|(_, u)| u.split('"').next())
            .and_then(|u| u.strip_prefix("https://ichef.bbci.co.uk/"));
        if let Some(path) = url.filter(|s| safe(s)) {
            let path = path.replacen("standard/240/", "standard/480/", 1);
            return ("ichef.bbci.co.uk", format!("/{path}"));
        }
    }
    (BING, String::new())
}
/// Headlines of a feed. Anything odd is left out.
fn read(xml: &str, bing: bool, now: i64) -> Vec<Story> {
    let mut out: Vec<Story> = vec![];
    for item in xml.split("<item>").skip(1).take(60) {
        let item = item.split("</item>").next().unwrap_or("");
        let title = link::clean(&plain(field(item, "title")));
        let Some(link) = article(plain(field(item, "link")).trim(), bing) else {
            continue;
        };
        if title.is_empty() || out.iter().any(|s| s.title == title) {
            continue;
        }
        let source = link::clean(&plain(field(item, "News:Source")));
        let source = match source.trim_end_matches(" on MSN") {
            "" if bing => "Bing News",
            "" => "BBC News",
            s => s,
        };
        let when = DateTime::parse_from_rfc2822(plain(field(item, "pubDate")).trim())
            .map_or(0, |d| d.timestamp().min(now));
        out.push(Story {
            title,
            source: source.into(),
            link,
            image: thumb(item, bing),
            when,
            bing,
        });
    }
    out
}

/// The visible story, how many there are, and 0 for loaded, 1 for loading, 2 for offline.
fn current(t: &Tile) -> (Option<Rc<Story>>, usize, u8) {
    let topic = topic(&t.spec.text);
    DESK.with_borrow(|d| match d.feeds.get(&topic) {
        Some(f) => {
            let n = f.stories.len();
            let s = f.stories.get(t.page as usize % n.max(1)).cloned();
            let state = match (f.at, f.fails) {
                (0, 0) => 1,
                (0, _) => 2,
                _ => 0,
            };
            (s, n, state)
        }
        None => (None, 0, 1),
    })
}
const BACK: (f32, f32) = (314., 137.);
const NEXT: (f32, f32) = (348., 137.);
/// The square only goes forward.
const ON: (f32, f32) = (156., 25.);
/// The arrow under the pointer, if there is more than one story.
fn arrow(t: &Tile, n: usize, x: f32, y: f32) -> Option<bool> {
    let near = |p: (f32, f32)| n > 1 && (x - p.0).abs() < 17. && (y - p.1).abs() < 20.;
    if t.spec.span() == 1 {
        return near(ON).then_some(true);
    }
    if near(NEXT) {
        Some(true)
    } else {
        near(BACK).then_some(false)
    }
}
/// The article behind a click anywhere but on the arrows.
pub fn address(t: &Tile, x: f32, y: f32) -> Option<String> {
    let (story, n, _) = current(t);
    story
        .filter(|_| arrow(t, n, x, y).is_none())
        .map(|s| s.link.clone())
}
pub fn click(t: &mut Tile, x: f32, y: f32) {
    if let Some(ahead) = arrow(t, current(t).1, x, y) {
        turn(t, ahead);
    }
}
pub fn turn(t: &mut Tile, ahead: bool) {
    let n = current(t).1.max(1);
    t.page = ((t.page as usize % n + if ahead { 1 } else { n - 1 }) % n) as u8;
}
fn age(when: i64, now: i64) -> String {
    match now - when {
        _ if when == 0 => String::new(),
        ..60 => "Just now".into(),
        s @ ..3600 => format!("{} min ago", s / 60),
        s @ ..86400 => format!("{} h ago", s / 3600),
        s @ ..172800 => format!("{} day ago", s / 86400),
        s => format!("{} days ago", s / 86400),
    }
}
const DUSK: u32 = 0xff4d6fa8;
fn art(id: &str) -> Option<Rc<Art>> {
    DESK.with_borrow_mut(|d| {
        if let Some(a) = d.art.iter().find(|a| a.id == id) {
            return Some(a.clone());
        }
        let (_, data) = d.pictures.iter().find(|(i, _)| i == id)?;
        let square = Canvas::from_image(data, SIDE);
        let tint = square.as_ref().map_or(DUSK, Canvas::average);
        if let Some(c) = &square {
            let s = SIDE as f32;
            c.round_off(s, s, s * 15. / 112.);
        }
        if d.art.len() >= UNPACKED {
            d.art.remove(0);
        }
        d.art.push(Rc::new(Art {
            id: id.into(),
            square,
            tint,
        }));
        d.art.last().cloned()
    })
}
/// The square: the picture behind one headline.
fn small(
    c: &mut Canvas,
    story: Option<Rc<Story>>,
    art: Option<Rc<Art>>,
    n: usize,
    state: u8,
    now: i64,
    sample: bool,
) {
    let tint = art.as_ref().map_or(DUSK, |a| a.tint);
    let base = [(0., tint), (1., mix(tint, 0xff0b0a14, 0.7))];
    c.blend(0., 0., 180., 180., 0., 70., &base);
    if let Some(img) = art.as_ref().and_then(|a| a.square.as_ref()) {
        // Large enough to push its round corners off the card.
        c.image(img, -14., -14., 208., 208.);
    } else if sample {
        let st = c.save(-57., -70., 1.82);
        scene(c);
        c.restore(st);
    }
    let dim = [
        (0., 0x70090812),
        (0.3, 0x20090812),
        (0.55, 0xa0090812),
        (1., 0xe8090812),
    ];
    c.blend(0., 0., 180., 180., 0., 90., &dim);
    let Some(s) = story else {
        let text = match state {
            0 => "No headlines",
            1 => "Getting the headlines",
            _ => "No connection",
        };
        return c.label(text, 16., 150., 156., 14., 1, WHITE);
    };
    c.cast(&s.source, 16., 24., 118., 12., 1, WHITE, 0);
    let when = age(s.when, now);
    if !when.is_empty() {
        c.cast(&when, 16., 40., 118., 11., 0, 0xe0ffffff, 0);
    }
    let mut lines = widgets::wrap(c, &s.title, 150., 13.5, 1);
    if lines.len() > 4 {
        let rest = lines.split_off(3).join(" ");
        lines.push(rest);
    }
    let top = 165. - 17. * (lines.len() as f32 - 1.);
    for (i, l) in lines.iter().enumerate() {
        c.label(l, 16., top + 17. * i as f32 - 2., 154., 13.5, 1, WHITE);
    }
    if n > 1 {
        c.dot(ON.0, ON.1, 12., 0x50101020);
        c.icon("\u{E76C}", ON.0, ON.1, 10., WHITE);
    }
}
/// A harbor at dawn for the gallery, where nothing is loaded.
fn scene(c: &mut Canvas) {
    let (x, y, s) = (22., 34., 112.);
    let sky = [(0., 0xff6fb1f2), (0.6, 0xffffc79a), (1., 0xffff9a76)];
    c.blend(x, y, s, s, 15., 90., &sky);
    c.glow(x + 76., y + 42., 34., 0xa0fff4cf);
    c.dot(x + 76., y + 42., 10., 0xfffff6d8);
    let hills = [
        (0., 78.),
        (30., 46.),
        (52., 70.),
        (72., 56.),
        (112., 84.),
        (112., 98.),
        (0., 98.),
    ];
    c.poly(&hills.map(|(u, v)| (x + u, y + v)), 0xff5b6ea8);
    c.rect(x, y + 80., s, 32., 15., 0xff2d4a78);
    c.rect(x, y + 80., s, 14., 0., 0xff2d4a78);
    for (i, w) in [(0., 30.), (1., 20.), (2., 11.)] {
        c.rect(x + 76. - w / 2., y + 86. + i * 7., w, 2., 1., 0x90ffe2b8);
    }
}
pub fn paint(c: &mut Canvas, t: &Tile, time: &DateTime<Local>) {
    let now = time.timestamp();
    let sample = t.file == "sample";
    let (story, n, state) = if sample {
        let s = Story {
            title: "First light over the bay as the old harbor opens to visitors again".into(),
            source: "Morning Post".into(),
            link: String::new(),
            image: (BING, String::new()),
            when: now - 12 * 60,
            bing: true,
        };
        (Some(Rc::new(s)), MOST, 0)
    } else {
        current(t)
    };
    let art = story
        .as_ref()
        .filter(|s| !s.image.1.is_empty())
        .and_then(|s| art(&s.image.1));
    let tint = art.as_ref().map_or(DUSK, |a| a.tint);
    let base = t.spec.accent(tint);
    if t.spec.span() == 1 {
        return small(c, story, art, n, state, now, sample);
    }
    let wash = [
        (0., mix(base, 0xff14121f, 0.35)),
        (1., mix(base, 0xff0b0a14, 0.78)),
    ];
    c.blend(0., 0., 380., 180., 0., 25., &wash);
    for (i, (x, y)) in [(250., 20.), (340., 110.), (170., 150.)].iter().enumerate() {
        let col = mix(base, 0xffffffff, 0.25 * i as f32);
        c.glow(*x, *y, 95., fade(col, 0.3));
    }
    // Pale pictures must not swallow the white text.
    c.rect(0., 0., 380., 180., 0., 0x30090812);
    c.glow(78., 98., 88., 0x58000000);
    if let Some(img) = art.as_ref().and_then(|a| a.square.as_ref()) {
        c.image(img, 22., 34., 112., 112.);
    } else if sample {
        scene(c);
    } else {
        let sheet = [(0., 0xff7fb4ff), (0.5, 0xff5a78d8), (1., 0xff3d3b8c)];
        c.blend(22., 34., 112., 112., 15., 60., &sheet);
        c.center("\u{E8A1}", 78., 90., 70., 40., 3, 0xe0ffffff);
    }
    let Some(s) = story else {
        let wanted = link::clean(&t.spec.text);
        let (title, more) = match state {
            0 if wanted.is_empty() => ("No headlines".into(), "Looks again by itself"),
            0 => (
                format!("Nothing about {wanted}"),
                "Right-click to choose another topic",
            ),
            1 => ("Getting the headlines".into(), "One moment"),
            _ => ("No connection".into(), "Tries again by itself"),
        };
        c.label(&title, 152., 80., 212., 17., 1, WHITE);
        c.label(more, 152., 103., 216., 12.5, 0, 0xc8ffffff);
        return;
    };
    // Long headlines get smaller letters before they are cut.
    let (mut size, mut lines) = (17., vec![]);
    for (px, most) in [(17., 3), (15.5, 4), (14., 4)] {
        (size, lines) = (px, widgets::wrap(c, &s.title, 206., px, 1));
        if lines.len() <= most {
            break;
        }
    }
    if lines.len() > 4 {
        let rest = lines.split_off(3).join(" ");
        lines.push(rest);
    }
    for (i, l) in lines.iter().enumerate() {
        let y = 43. + size * 1.28 * i as f32;
        c.label(l, 152., y, 212., size, 1, WHITE);
    }
    c.label(&s.source, 152., 129., 142., 12.5, 1, 0xe0ffffff);
    let via = match (age(s.when, now), s.bing && s.source != "Bing News") {
        (a, true) if a.is_empty() => "Bing".into(),
        (a, true) => format!("{a}   ·   Bing"),
        (a, false) => a,
    };
    c.label(&via, 152., 145., 142., 11.5, 0, 0xb4ffffff);
    if n > 1 {
        for (p, icon) in [(BACK, "\u{E76B}"), (NEXT, "\u{E76C}")] {
            c.dot(p.0, p.1, 14., 0x24ffffff);
            c.icon(icon, p.0, p.1, 11., 0xf0ffffff);
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::{Kind, Spec};

    pub fn fill(topic: &str, stories: Vec<Story>, at: i64) {
        DESK.with_borrow_mut(|d| {
            let f = Feed {
                stories: stories.into_iter().map(Rc::new).collect(),
                at,
                tried: at,
                fails: 0,
                used: at,
            };
            d.feeds.insert(topic.into(), f);
            d.stamp += 1;
        });
    }
    pub fn picture_for(s: &Story, data: Vec<u8>) {
        DESK.with_borrow_mut(|d| {
            d.pictures.retain(|(i, _)| *i != s.image.1);
            d.pictures.push((s.image.1.clone(), data));
        });
    }
    pub fn story(i: usize, title: &str) -> Story {
        Story {
            title: title.into(),
            source: "The Very Long Named International Evening Chronicle".into(),
            link: format!("https://example.com/{i}"),
            image: (BING, format!("/th?id={i}")),
            when: 0,
            bing: true,
        }
    }
    /// Real headlines and their first pictures, for a look at the card.
    pub fn gathered(topic: &str, now: i64, pictures: usize) -> Vec<Story> {
        let got = gather(topic, now).expect("reached");
        for s in got.iter().take(pictures) {
            let data = creator::fetch(s.image.0, &s.image.1, 400 << 10).unwrap_or_default();
            picture_for(s, data);
        }
        got
    }
    fn tile(text: &str) -> Tile {
        let mut s = Spec::template(Kind::News);
        s.text = text.into();
        Tile::new(s, false)
    }
    const ITEM: &str = r#"<rss><channel><title>x</title><item><title>L&amp;T &#8220;wins&#x201D; R&D &bogus; deal</title><link>http://www.bing.com/news/apiclick.aspx?ref=FexRss&amp;url=https%3a%2f%2fwww.example.com%2fa%3fb%3d1&amp;c=1</link><pubDate>Wed, 16 Dec 2026 06:22:00 GMT</pubDate><News:Source>Daily on MSN</News:Source><News:Image>http://www.bing.com/th?id=ONUT.ir8-x_9&amp;pid=News</News:Image><News:ImageSize>w={0}</News:ImageSize></item></channel></rss>"#;

    #[test]
    fn bing() {
        let got = read(ITEM, true, 2_000_000_000);
        assert_eq!(got.len(), 1);
        let s = &got[0];
        assert_eq!(s.title, "L&T “wins” R&D &bogus; deal");
        assert_eq!(s.link, "https://www.example.com/a?b=1");
        assert_eq!(s.source, "Daily");
        assert_eq!(s.when, 1_797_402_120);
        assert_eq!(s.image.0, BING);
        assert_eq!(s.image.1, "/th?id=ONUT.ir8-x_9&pid=News&w=264&h=264&c=14");
        // A clock that runs behind never shows news from the future.
        assert_eq!(read(ITEM, true, 5)[0].when, 5);
    }
    #[test]
    fn bbc() {
        let xml = r#"<item> <title><![CDATA[A & B]]></title> <link>https://www.bbc.co.uk/news/articles/c1?at_medium=RSS&amp;at=rss</link><pubDate>odd</pubDate><media:thumbnail width="240" height="135" url="https://ichef.bbci.co.uk/ace/standard/240/cps/a-b_c.jpg"/></item>"#;
        let s = &read(xml, false, 9)[0];
        assert_eq!((s.title.as_str(), s.when), ("A & B", 0));
        assert_eq!(s.source, "BBC News");
        assert!(s.link.ends_with("at_medium=RSS&at=rss"));
        assert_eq!(s.image.0, "ichef.bbci.co.uk");
        assert_eq!(s.image.1, "/ace/standard/480/cps/a-b_c.jpg");
    }
    /// Feeds that are cut, scrambled or made to mislead never stop Dunes.
    #[test]
    fn hostile() {
        for i in 0..ITEM.len() {
            if ITEM.is_char_boundary(i) {
                read(&ITEM[..i], true, 0);
                read(&ITEM[i..], false, 0);
            }
        }
        let mut seed = 7u64;
        for _ in 0..4000 {
            let mut b = ITEM.as_bytes().to_vec();
            for _ in 0..6 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let n = b.len();
                b[(seed >> 33) as usize % n] = (seed >> 20) as u8;
            }
            let s = String::from_utf8_lossy(&b);
            for s in read(&s, true, 0).iter().chain(&read(&s, false, 0)) {
                assert!(web(&s.link), "{}", s.link);
            }
        }
        for bad in [
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "ms-settings:privacy",
            "http://example.com/a",
            "https://user@example.com/a",
            "https://example.com\" --load",
            "https://example.com/a b",
            "https://localhost/a",
            "https://",
            "https://example.com/\u{202e}\n",
        ] {
            assert!(!web(bad), "{bad}");
            let link = format!("http://www.bing.com/news/apiclick.aspx?url={}", encode(bad));
            let safe = article(&link, true).unwrap();
            assert!(safe.starts_with("https://www.bing.com/news/"), "{safe}");
            assert_eq!(article(bad, true), None);
        }
        for id in ["../../x?y", "a%0d%0aHost:", "a b", "", "é"] {
            let item = format!("<News:Image>http://www.bing.com/th?id={id}</News:Image>");
            let path = thumb(&item, true).1;
            assert!(!path.contains(['%', ' ', 'é', ':']), "{path}");
        }
        let far = r#"<media:thumbnail url="https://evil.example/ichef.bbci.co.uk/a.jpg"/>"#;
        assert_eq!(thumb(far, false).1, "");
        assert!(!picture(b"\xd7\xcd\xc6\x9a") && !picture(b"GIF89a") && !picture(b""));
        for s in ["%", "%f", "%zz", "%ff", "%é"] {
            assert_eq!(decode(s), None);
        }
    }
    #[test]
    fn clicks() {
        let mut t = tile("Cricket ");
        assert_eq!(address(&t, 80., 90.), None);
        fill("cricket", (0..3).map(|i| story(i, "x")).collect(), 5);
        let open = |t: &Tile, x, y| address(t, x, y).unwrap();
        assert_eq!(open(&t, 80., 90.), "https://example.com/0");
        assert_eq!(address(&t, NEXT.0, NEXT.1), None);
        click(&mut t, NEXT.0, NEXT.1);
        assert_eq!(open(&t, 200., 50.), "https://example.com/1");
        for _ in 0..2 {
            click(&mut t, BACK.0, BACK.1);
        }
        assert_eq!(t.page, 2);
        t.page = 255;
        open(&t, 80., 90.);
        // A single story has no arrows.
        fill("cricket", vec![story(7, "x")], 6);
        assert_eq!(open(&t, NEXT.0, NEXT.1), "https://example.com/7");
    }
    #[test]
    fn pauses() {
        let f = |tried, fails| Feed {
            tried,
            fails,
            ..Default::default()
        };
        assert!(due(&f(0, 0), 1_800_000_000));
        assert!(!due(&f(1000, 0), 1000 + FRESH - 1) && due(&f(1000, 0), 1000 + FRESH));
        assert!(!due(&f(1000, 1), 1059) && due(&f(1000, 1), 1060));
        assert!(!due(&f(1000, 5), 1899) && due(&f(1000, 5), 1900));
        // The clock was set back.
        assert!(due(&f(1000, 0), 900));
        assert_eq!(topic(" Top  News "), "");
        assert_eq!(encode("भा a&b"), "%E0%A4%AD%E0%A4%BE%20a%26b");
        let (name, market) = home();
        assert!(!name.is_empty() && market.len() == 5, "{name} {market}");
    }
    #[test]
    #[ignore = "uses the network"]
    fn live() {
        let _token = startup();
        let now = Local::now().timestamp();
        for topic in ["", "technology", "cricket", "भारत", "zzqxjkwv"] {
            let got = gather(topic, now).expect("reached");
            let pics = got.iter().filter(|s| !s.image.1.is_empty()).count();
            println!("{topic:?}: {} stories, {pics} pictures", got.len());
            if topic == "zzqxjkwv" {
                continue;
            }
            assert!(got.len() >= 5 && pics >= 3);
            let s = &got[0];
            let data = creator::fetch(s.image.0, &s.image.1, 400 << 10).unwrap();
            assert!(picture(&data) && Canvas::from_image(&data, SIDE).is_some());
        }
        let data = creator::fetch(BBC, "/news/rss.xml", 1 << 20).unwrap();
        let got = read(&String::from_utf8_lossy(&data), false, now);
        let data = creator::fetch(got[0].image.0, &got[0].image.1, 400 << 10).unwrap();
        assert!(got.len() > 5 && picture(&data));
    }
}
