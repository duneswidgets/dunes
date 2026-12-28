//! Widgets that follow something public: a flight, the sky above a city, the space station,
//! GitHub, YouTube and exchange rates. Each source is asked only while its widget is on
//! screen, and only for what the widget is about. None of them needs an account; live
//! subscriber counts need the person's own YouTube key, which stays encrypted on this PC.
use crate::{
    atlas::{self, Map, Spot},
    creator::{fetch, http},
    draw::*,
    model::{Kind, Kind::*, Motion, Tile},
    more::{self, ago, badge, begin, ground, grouped, short, title, Ask, Press},
    sky, weather,
};
use chrono::{DateTime, Duration, Local, NaiveDate, Utc};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::HashMap,
    f32::consts::PI,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
};

pub fn mine(k: Kind) -> bool {
    matches!(
        k,
        Exchange | Flight | Radar | Station | Github | Repo | Youtube | Videos | Linkedin
    )
}
// --- What is known -----------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
struct Port {
    code: String,
    city: String,
    at: Spot,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Craft {
    name: String,
    model: String,
    at: Spot,
    feet: f32,
    knots: f32,
    track: f32,
    ground: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Clip {
    id: String,
    title: String,
    views: f64,
    when: i64,
    picture: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq)]
enum Info {
    Flight {
        code: String,
        airline: String,
        ends: Option<(Port, Port)>,
        live: Option<Craft>,
        seen: i64,
    },
    Radar {
        city: String,
        at: Spot,
        planes: Vec<Craft>,
        seen: i64,
    },
    Station {
        track: Vec<(i64, Spot)>,
        high: f32,
        fast: f32,
    },
    Person {
        name: String,
        followers: f64,
        repos: f64,
        /// Days since 1970 with a level from 0 to 4.
        days: Vec<(i64, u8)>,
        total: f64,
        today: u32,
    },
    Repo {
        name: String,
        stars: f64,
        forks: f64,
        issues: f64,
        language: String,
        pushed: i64,
    },
    Channel {
        name: String,
        id: String,
        /// Subscribers, all views and videos. Only with a key.
        stats: Option<(f64, f64, f64)>,
        clips: Vec<Clip>,
    },
    Rate {
        now: f64,
        past: Vec<(i64, f64)>,
    },
}
#[derive(Default)]
struct Slot {
    info: Option<Arc<Info>>,
    error: String,
    /// When it was last asked, answered and looked at.
    tried: i64,
    asked: i64,
    busy: bool,
}
static KNOWN: Mutex<Option<HashMap<String, Slot>>> = Mutex::new(None);
fn with<T>(f: impl FnOnce(&mut HashMap<String, Slot>) -> T) -> T {
    let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    f(k.get_or_insert_default())
}
fn key(t: &Tile) -> Option<String> {
    let text = t.spec.text.trim();
    let name = match t.kind() {
        Station => return Some("station".into()),
        Linkedin => return None,
        Youtube | Videos => "youtube",
        Exchange => "rate",
        Flight => "flight",
        Radar => "radar",
        Github => "github",
        _ => "repo",
    };
    (!text.is_empty()).then(|| format!("{name} {text}"))
}
/// Seconds between two looks, slower where the source changes slowly or is small.
fn pace(k: Kind) -> i64 {
    match k {
        Flight => 40,
        Radar => 20,
        Station => 480,
        Exchange => 7200,
        Youtube | Videos => 900,
        _ => 1800,
    }
}
/// Keep what a widget shows current. Call while it is on screen.
pub fn want(t: &Tile, now: i64) {
    if t.file == "sample" {
        return;
    }
    let Some(key) = key(t) else { return };
    let pace = pace(t.kind());
    let go = with(|all| {
        // Only two at a time, and nothing that no widget has shown for an hour.
        all.retain(|_, s| s.busy || now - s.asked < 3600);
        let full = all.values().filter(|s| s.busy).count() >= 2;
        let s = all.entry(key.clone()).or_default();
        s.asked = now;
        let wait = match (&s.info, s.error.is_empty()) {
            (_, true) => pace,
            (None, _) if s.error.starts_with("No ") => 900,
            _ => pace.max(60),
        };
        let go = !full && !s.busy && now - s.tried >= wait;
        if go {
            s.busy = true;
            s.tried = now;
        }
        go
    });
    if !go {
        return;
    }
    let text = t.spec.text.trim().to_string();
    let kind = t.kind();
    std::thread::spawn(move || {
        let old = with(|all| all.get(&key).and_then(|s| s.info.clone()));
        let found = look(kind, &text, old.as_deref());
        with(|all| {
            let s = all.entry(key).or_default();
            s.busy = false;
            match found {
                Ok(v) => {
                    s.info = Some(Arc::new(v));
                    s.error.clear();
                }
                Err(e) => s.error = e,
            }
        });
        crate::link::ring();
    });
}
/// Look again right away, after something about the source has changed.
fn hurry(t: &Tile) {
    if let Some(k) = key(t) {
        with(|all| {
            if let Some(s) = all.get_mut(&k) {
                s.tried = 0;
            }
        });
    }
}
fn known(t: &Tile, now: &DateTime<Local>) -> (Option<Arc<Info>>, String) {
    if t.file == "sample" {
        return (example(t.kind(), now).map(Arc::new), String::new());
    }
    let Some(k) = key(t) else {
        return (None, String::new());
    };
    with(|all| {
        all.get(&k)
            .map_or((None, String::new()), |s| (s.info.clone(), s.error.clone()))
    })
}
/// Remember one figure a day, so growth can be shown. `true` when the day is new.
pub fn remember(t: &mut Tile, now: &DateTime<Local>) -> bool {
    if t.file == "sample" || !matches!(t.kind(), Youtube | Repo) {
        return false;
    }
    let v = match known(t, now).0.as_deref() {
        Some(Info::Channel {
            stats: Some((n, ..)),
            ..
        }) => *n,
        Some(Info::Repo { stars, .. }) => *stars,
        _ => return false,
    };
    keep(t, v, now)
}
fn keep(t: &mut Tile, v: f64, now: &DateTime<Local>) -> bool {
    let day = now.date_naive().to_epoch_days() as i64;
    match t.log.last_mut() {
        Some(e) if e.at == day => {
            e.n = v;
            false
        }
        _ => {
            more::note(t, day, v, "");
            true
        }
    }
}
// --- Asking -------------------------------------------------------------------------------

fn get(host: &str, path: &str, missing: &str) -> Result<Value, String> {
    http(host, path, "", "").map_err(|e| plain(&e, missing))
}
fn plain(e: &str, missing: &str) -> String {
    if e.contains("HTTP 404") || e.contains("HTTP 400") {
        missing.into()
    } else if e.contains("HTTP 403") || e.contains("HTTP 429") {
        "The source asks for a short break".into()
    } else {
        "No connection right now".into()
    }
}
fn word(v: &Value) -> String {
    let s: String = v
        .as_str()
        .unwrap_or("")
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(120)
        .collect();
    s.trim().to_string()
}
fn real(v: &Value) -> f64 {
    let n = v.as_f64().or_else(|| v.as_str()?.parse().ok());
    n.filter(|n| n.is_finite()).unwrap_or(0.)
}
fn spot(lat: &Value, lon: &Value) -> Option<Spot> {
    let (a, b) = (lat.as_f64()? as f32, lon.as_f64()? as f32);
    ((-90.0..=90.).contains(&a) && (-180.0..=180.).contains(&b)).then_some((a, b))
}
fn moment(v: &str) -> i64 {
    DateTime::parse_from_rfc3339(v).map_or(0, |d| d.timestamp())
}
fn look(k: Kind, text: &str, old: Option<&Info>) -> Result<Info, String> {
    match k {
        Flight => flight_info(text, old),
        Radar => radar_info(text, old),
        Station => station_info(),
        Github => person_info(text),
        Repo => repo_info(text),
        Exchange => rate_info(text),
        _ => channel_info(text, old),
    }
}
fn craft(v: &Value) -> Option<Craft> {
    let at = spot(&v["lat"], &v["lon"])?;
    Some(Craft {
        name: word(&v["flight"]),
        model: word(&v["t"]),
        at,
        feet: real(&v["alt_baro"]) as f32,
        knots: real(&v["gs"]) as f32,
        track: real(if v["track"].is_null() {
            &v["true_heading"]
        } else {
            &v["track"]
        }) as f32,
        ground: v["alt_baro"] == "ground",
    })
}
fn flight_info(text: &str, old: Option<&Info>) -> Result<Info, String> {
    let now = Utc::now().timestamp();
    let (mut code, mut airline, mut ends) = (text.to_string(), String::new(), None);
    // The route stays the same, so only the plane is asked for again.
    if let Some(Info::Flight {
        code: c,
        airline: a,
        ends: Some(e),
        ..
    }) = old
    {
        (code, airline, ends) = (c.clone(), a.clone(), Some(e.clone()));
    } else {
        let path = format!("/v0/callsign/{}", weather::encode(text));
        match get("api.adsbdb.com", &path, "No such flight") {
            Ok(v) => {
                let r = &v["response"]["flightroute"];
                let port = |k: &str| {
                    let p = &r[k];
                    Some(Port {
                        code: word(&p["iata_code"]),
                        city: word(&p["municipality"]),
                        at: spot(&p["latitude"], &p["longitude"])?,
                    })
                };
                airline = word(&r["airline"]["name"]);
                ends = port("origin").zip(port("destination"));
                let icao = word(&r["callsign_icao"]);
                if !icao.is_empty() {
                    code = icao;
                }
            }
            Err(e) if e.starts_with("No such") => (),
            Err(e) => return Err(e),
        }
    }
    let path = format!("/v2/callsign/{}", weather::encode(&code));
    let live = get("api.adsb.lol", &path, "No such flight");
    let live = match (live, &ends) {
        (Ok(v), _) => v["ac"].as_array().and_then(|a| a.iter().find_map(craft)),
        // The route alone is still worth showing.
        (Err(_), Some(_)) => None,
        (Err(e), None) => return Err(e),
    };
    if live.is_none() && ends.is_none() {
        return Err("No such flight in the air".into());
    }
    Ok(Info::Flight {
        code,
        airline,
        ends,
        live,
        seen: now,
    })
}
const REACH: f32 = 75.;
fn radar_info(text: &str, old: Option<&Info>) -> Result<Info, String> {
    let (city, at) = if let Some(Info::Radar { city, at, .. }) = old {
        (city.clone(), *at)
    } else {
        let name = text.split(',').next().unwrap_or(text).trim();
        let path = format!(
            "/v1/search?name={}&count=1&language=en",
            weather::encode(name)
        );
        let v = get("geocoding-api.open-meteo.com", &path, "No such city")?;
        let p = &v["results"][0];
        let at = spot(&p["latitude"], &p["longitude"]).ok_or("No such city")?;
        (word(&p["name"]), at)
    };
    let miles = (REACH / 1.852).round();
    let path = format!("/v2/point/{:.3}/{:.3}/{miles}", at.0, at.1);
    let v = get("api.adsb.lol", &path, "No planes")?;
    let mut planes: Vec<_> = v["ac"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(craft)
        .filter(|p| !p.ground && p.feet > 300.)
        .collect();
    planes.sort_by(|a, b| atlas::far(at, a.at).total_cmp(&atlas::far(at, b.at)));
    planes.truncate(60);
    Ok(Info::Radar {
        city,
        at,
        planes,
        seen: Utc::now().timestamp(),
    })
}
fn station_info() -> Result<Info, String> {
    let now = Utc::now().timestamp();
    let times: Vec<_> = (0..10).map(|i| (now - 600 + i * 300).to_string()).collect();
    let path = format!(
        "/v1/satellites/25544/positions?units=kilometers&timestamps={}",
        times.join(",")
    );
    let v = get("api.wheretheiss.at", &path, "No connection right now")?;
    let all = v.as_array().ok_or("No connection right now")?;
    let track: Vec<_> = all
        .iter()
        .filter_map(|p| {
            Some((
                p["timestamp"].as_i64()?,
                spot(&p["latitude"], &p["longitude"])?,
            ))
        })
        .collect();
    if track.len() < 3 || !track.windows(2).all(|w| w[0].0 < w[1].0) {
        return Err("No connection right now".into());
    }
    Ok(Info::Station {
        track,
        high: real(&all[2]["altitude"]) as f32,
        fast: real(&all[2]["velocity"]) as f32,
    })
}
/// The value of an attribute in a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = tag.split_once(name)?;
    rest.split_once('"').map(|(v, _)| v)
}
/// Days, the total of the year, and what was done on the last day.
fn contributions(page: &str) -> (Vec<(i64, u8)>, f64, u32) {
    let mut days = vec![];
    let mut last = (0, "");
    for tag in page.split("<td").skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let day = attribute(tag, "data-date=\"")
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        let level = attribute(tag, "data-level=\"").and_then(|l| l.parse::<u8>().ok());
        if let (Some(d), Some(l)) = (day, level) {
            let d = d.to_epoch_days() as i64;
            days.push((d, l.min(4)));
            if d > last.0 {
                last = (d, attribute(tag, " id=\"").unwrap_or(""));
            }
        }
    }
    days.sort_unstable();
    days.dedup_by_key(|d| d.0);
    let number = |s: &str| {
        let digits: String = s
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ',')
            .filter(|c| *c != ',')
            .collect();
        digits.parse::<f64>().unwrap_or(0.)
    };
    let total = page
        .split_once("js-contribution-activity-description")
        .and_then(|(_, r)| r.split_once('>'))
        .map_or(0., |(_, r)| number(r));
    let today = page
        .split_once(&format!("for=\"{}\"", last.1))
        .filter(|_| !last.1.is_empty())
        .and_then(|(_, r)| r.split_once('>'))
        .map_or(0., |(_, r)| number(r));
    (days, total, today as u32)
}
fn person_info(text: &str) -> Result<Info, String> {
    const MISSING: &str = "No such GitHub user";
    let name = weather::encode(text);
    let v = get("api.github.com", &format!("/users/{name}"), MISSING)?;
    let page = fetch(
        "github.com",
        &format!("/users/{name}/contributions"),
        3 << 20,
    )
    .map_err(|e| plain(&e, MISSING))?;
    let (days, total, today) = contributions(&String::from_utf8_lossy(&page));
    let shown = word(&v["name"]);
    Ok(Info::Person {
        name: if shown.is_empty() {
            word(&v["login"])
        } else {
            shown
        },
        followers: real(&v["followers"]),
        repos: real(&v["public_repos"]),
        days,
        total,
        today,
    })
}
fn repo_info(text: &str) -> Result<Info, String> {
    let v = get(
        "api.github.com",
        &format!("/repos/{text}"),
        "No such project",
    )?;
    Ok(Info::Repo {
        name: word(&v["name"]),
        stars: real(&v["stargazers_count"]),
        forks: real(&v["forks_count"]),
        issues: real(&v["open_issues_count"]),
        language: word(&v["language"]),
        pushed: moment(v["pushed_at"].as_str().unwrap_or("")),
    })
}
fn rate_info(text: &str) -> Result<Info, String> {
    let (a, b) = text.split_once(' ').ok_or("No such currency")?;
    let from = (Utc::now() - Duration::days(45)).format("%Y-%m-%d");
    let path = format!("/v1/{from}..?base={a}&symbols={b}");
    let v = get("api.frankfurter.dev", &path, "No such currency")?;
    let mut past: Vec<_> = v["rates"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(d, r)| {
            let d = NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
            Some((d.to_epoch_days() as i64, r[b].as_f64().filter(|r| *r > 0.)?))
        })
        .collect();
    past.sort_by_key(|p| p.0);
    let now = past.last().ok_or("No such currency")?.1;
    Ok(Info::Rate { now, past })
}
fn valid_id(s: &str) -> bool {
    s.len() == 24
        && s.starts_with("UC")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
/// XML and HTML hide a few letters behind names.
fn unhide(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}
fn inside<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = s.split_once(open)?;
    rest.split_once(close).map(|(v, _)| v)
}
fn feed(text: &str) -> Option<(String, Vec<Clip>)> {
    let clean = |s: &str| {
        let s: String = unhide(s)
            .chars()
            .filter(|c| !c.is_control())
            .take(140)
            .collect();
        s.trim().to_string()
    };
    let name = clean(inside(text, "<title>", "</title>")?);
    let clips = text
        .split("<entry>")
        .skip(1)
        .take(3)
        .filter_map(|e| {
            let id = inside(e, "<yt:videoId>", "</yt:videoId>")?;
            let fine = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
            (id.len() == 11 && id.bytes().all(fine)).then_some(())?;
            Some(Clip {
                id: id.into(),
                title: clean(inside(e, "<title>", "</title>")?),
                views: attribute(e, "<media:statistics views=\"")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.),
                when: moment(inside(e, "<published>", "</published>").unwrap_or("")),
                picture: vec![],
            })
        })
        .collect();
    Some((name, clips))
}
fn channel_info(text: &str, old: Option<&Info>) -> Result<Info, String> {
    const MISSING: &str = "No such channel";
    let id = if valid_id(text) {
        text.to_string()
    } else if let Some(Info::Channel { id, .. }) = old {
        id.clone()
    } else {
        // The page of a channel names the address of its feed. It is read once.
        let handle = weather::encode(text.trim_start_matches('@'));
        let page = fetch("www.youtube.com", &format!("/@{handle}"), 4 << 20)
            .map_err(|e| plain(&e, MISSING))?;
        let page = String::from_utf8_lossy(&page);
        let id: String = page
            .split_once("feeds/videos.xml?channel_id=")
            .map(|(_, r)| r.chars().take(24).collect())
            .unwrap_or_default();
        if !valid_id(&id) {
            return Err(MISSING.into());
        }
        id
    };
    let path = format!("/feeds/videos.xml?channel_id={id}");
    let xml = fetch("www.youtube.com", &path, 2 << 20).map_err(|e| plain(&e, MISSING))?;
    let (mut name, mut clips) = feed(&String::from_utf8_lossy(&xml)).ok_or(MISSING)?;
    for c in &mut clips {
        let before = match old {
            Some(Info::Channel { clips, .. }) => clips.iter().find(|o| o.id == c.id),
            _ => None,
        };
        c.picture = match before.filter(|o| !o.picture.is_empty()) {
            Some(o) => o.picture.clone(),
            None => fetch(
                "i.ytimg.com",
                &format!("/vi/{}/mqdefault.jpg", c.id),
                1 << 19,
            )
            .unwrap_or_default(),
        };
    }
    let mut stats = None;
    if let Some(k) = secret() {
        let path = format!("/youtube/v3/channels?part=snippet,statistics&id={id}");
        let head = format!("x-goog-api-key: {k}");
        let v = http("www.googleapis.com", &path, &head, "").map_err(|e| {
            if e.contains("HTTP 400") || e.contains("HTTP 403") {
                "YouTube refused this key".into()
            } else {
                plain(&e, MISSING)
            }
        })?;
        let s = &v["items"][0];
        if !s["statistics"]["subscriberCount"].is_null() {
            let n = |k: &str| real(&s["statistics"][k]);
            stats = Some((n("subscriberCount"), n("viewCount"), n("videoCount")));
        }
        let full = word(&s["snippet"]["title"]);
        if !full.is_empty() {
            name = full;
        }
    }
    Ok(Info::Channel {
        name,
        id,
        stats,
        clips,
    })
}
// --- The YouTube key ------------------------------------------------------------------------

fn key_file() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Dunes/youtube.key")
}
fn secret() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let open = crate::account::unseal(&std::fs::read(key_file()).ok()?)?;
    String::from_utf8(open).ok()
}
fn has_key() -> bool {
    !cfg!(test) && key_file().is_file()
}
fn keep_key(k: &str) -> Result<(), String> {
    if !(20..=80).contains(&k.len())
        || !k
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("This does not look like a YouTube key".into());
    }
    if cfg!(test) {
        return Ok(());
    }
    let sealed = crate::account::seal(k.as_bytes()).ok_or("Windows could not encrypt the key")?;
    let file = key_file();
    std::fs::create_dir_all(file.parent().unwrap())
        .and_then(|_| std::fs::write(&file, sealed))
        .map_err(|e| e.to_string())
}
// --- Setting up -------------------------------------------------------------------------------

const MONEY: [&str; 30] = [
    "AUD", "BRL", "CAD", "CHF", "CNY", "CZK", "DKK", "EUR", "GBP", "HKD", "HUF", "IDR", "ILS",
    "INR", "ISK", "JPY", "KRW", "MXN", "MYR", "NOK", "NZD", "PHP", "PLN", "RON", "SEK", "SGD",
    "THB", "TRY", "USD", "ZAR",
];
/// The short form of what was typed, or of a link that was pasted.
pub fn tidy(k: Kind, text: &str) -> Result<String, String> {
    let text = text.trim().trim_end_matches('/');
    if text.is_empty() {
        return if k == Exchange {
            Err("Write two currencies, for example USD EUR.".into())
        } else {
            Ok(String::new())
        };
    }
    let bare = text
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.");
    let after = |host: &str| bare.strip_prefix(host).unwrap_or(bare);
    let plain = |s: &str, more: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || more.contains(c))
    };
    match k {
        Flight => {
            let s: String = text
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .collect();
            if plain(&s, "") && (3..=8).contains(&s.len()) && s.bytes().any(|b| b.is_ascii_digit())
            {
                Ok(s.to_uppercase())
            } else {
                Err("Write a flight number like LH400.".into())
            }
        }
        Github => {
            let s = after("github.com/").trim_start_matches('@');
            let s = s.split(['/', '?']).next().unwrap_or("");
            if plain(s, "-") && s.len() <= 39 {
                Ok(s.into())
            } else {
                Err("Write a GitHub user name.".into())
            }
        }
        Repo => {
            let mut p = after("github.com/").split(['/', '?', '#']);
            let (a, b) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
            let b = b.trim_end_matches(".git");
            let dots = b.chars().all(|c| c == '.');
            if plain(a, "-") && plain(b, "-_.") && !dots && a.len() <= 39 && b.len() <= 100 {
                Ok(format!("{a}/{b}"))
            } else {
                Err("Write a project as owner/name.".into())
            }
        }
        Youtube | Videos => {
            let s = after("youtube.com/").trim_start_matches("channel/");
            let s = s.split(['/', '?']).next().unwrap_or("");
            if valid_id(s) {
                return Ok(s.into());
            }
            let s = s.trim_start_matches('@');
            let fine = |c: char| c.is_alphanumeric() || "-_.·".contains(c);
            if !s.is_empty() && s.chars().count() <= 40 && s.chars().all(fine) {
                Ok(format!("@{s}"))
            } else {
                Err("Write a channel as @name, or paste its link.".into())
            }
        }
        Linkedin => {
            let s = after("linkedin.com/");
            let s = s.split('?').next().unwrap_or("");
            let (place, name) = s.split_once('/').unwrap_or(("in", s));
            let name = name.split('/').next().unwrap_or("").trim_start_matches('@');
            let fine = |c: char| c.is_alphanumeric() || "-_%".contains(c);
            let named = !name.is_empty() && name.chars().count() <= 100;
            if named && name.chars().all(fine) && ["in", "company", "school"].contains(&place) {
                Ok(format!("{place}/{name}"))
            } else {
                Err("Paste the link of your LinkedIn profile or page.".into())
            }
        }
        Exchange => {
            let all: Vec<String> = text
                .split(|c: char| !c.is_ascii_alphabetic())
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("to"))
                .map(str::to_uppercase)
                .collect();
            match &all[..] {
                [a, b] if a != b => {
                    for s in [a, b] {
                        if !MONEY.contains(&s.as_str()) {
                            return Err(format!("There are no rates for {s}."));
                        }
                    }
                    Ok(format!("{a} {b}"))
                }
                _ => Err("Write two currencies, for example USD EUR.".into()),
            }
        }
        _ => Ok(text.into()),
    }
}
pub fn ask(t: &Tile, what: u8) -> Ask {
    let (title, line, cue, icon, tint) = match (t.kind(), what) {
        (Flight, _) => (
            "Follow a flight",
            "The number on your ticket is enough.",
            "LH400",
            "\u{E709}",
            FLY,
        ),
        (Radar, _) => (
            "Planes above a city",
            "Dunes shows who flies within 75 km.",
            "City",
            "\u{E774}",
            SCOPE,
        ),
        (Github, _) => (
            "Your GitHub name",
            "Public activity only. No sign-in, no token.",
            "octocat",
            "\u{E943}",
            CODE,
        ),
        (Repo, _) => (
            "Follow a project",
            "Paste its GitHub link, or write owner/name.",
            "owner/name",
            "\u{E734}",
            STAR,
        ),
        (Youtube, 1) => (
            "Your YouTube key",
            "Free from Google Cloud. Encrypted on this PC only.",
            "YouTube Data API key",
            "\u{E72E}",
            TUBE,
        ),
        (Youtube | Videos, _) => (
            "Your channel",
            "Write @name, or paste the link of the channel.",
            "@name",
            "\u{E714}",
            TUBE,
        ),
        (Linkedin, 1) => (
            "Your followers today",
            "LinkedIn lets no app read this, so you type it.",
            "1250",
            "\u{E77B}",
            LINK,
        ),
        (Linkedin, _) => (
            "Your LinkedIn page",
            "Paste the link of your profile or company.",
            "linkedin.com/in/name",
            "\u{E77B}",
            LINK,
        ),
        (_, 1) => (
            "How much?",
            "The amount to convert.",
            "100",
            "\u{E8AB}",
            RATE,
        ),
        _ => (
            "Two currencies",
            "From the first into the second.",
            "USD EUR",
            "\u{E8AB}",
            RATE,
        ),
    };
    Ask {
        what,
        title,
        line: line.into(),
        cue,
        icon,
        tint,
        text: String::new(),
        again: false,
        hidden: t.kind() == Youtube && what == 1,
        note: String::new(),
    }
}
pub fn answer(t: &mut Tile, what: u8, words: &str) -> Result<(), String> {
    match (t.kind(), what) {
        (Youtube, 1) => {
            keep_key(words)?;
            hurry(t);
        }
        (Linkedin, 1) => {
            let n: String = words.chars().filter(char::is_ascii_digit).collect();
            let n = n.parse::<f64>().map_err(|_| "Write a number")?;
            keep(t, n.min(1e10), &Local::now());
        }
        (Exchange, 1) => {
            let s = words.replace(',', "");
            let v = s.trim().parse::<f64>().ok();
            let v = v
                .filter(|v| (0.01..=1e9).contains(v))
                .ok_or("Write an amount")?;
            let mut slots = t.slots.get();
            slots[0] = v;
            t.slots.set(slots);
        }
        _ => {
            let text = tidy(t.kind(), words)?;
            if t.spec.text != text {
                t.log.clear();
            }
            t.spec.text = text;
        }
    }
    Ok(())
}
pub fn press(t: &Tile, x: f32, y: f32) -> Press {
    let text = t.spec.text.as_str();
    if text.is_empty() && t.kind() != Station {
        return Press::Ask(0);
    }
    let wide = t.spec.span() == 2;
    match t.kind() {
        Exchange if y < 46. && x > t.spec.wide() - 46. => Press::Nothing,
        Exchange => Press::Ask(1),
        Linkedin if t.log.is_empty() || y > 42. && !(wide && x > 190.) => Press::Ask(1),
        Linkedin => Press::Open(format!("https://www.linkedin.com/{text}/")),
        Github => Press::Open(format!("https://github.com/{text}")),
        Repo => Press::Open(format!("https://github.com/{text}/stargazers")),
        Station => Press::Open("https://www.nasa.gov/spot-the-station/".into()),
        Flight => Press::Open(format!("https://www.flightradar24.com/{text}")),
        Radar => Press::Nothing,
        Youtube | Videos => {
            let (info, _) = known(t, &Local::now());
            let Some(Info::Channel {
                id, clips, stats, ..
            }) = info.as_deref()
            else {
                return Press::Nothing;
            };
            if t.file != "sample"
                && t.kind() == Youtube
                && stats.is_none()
                && !has_key()
                && y > 134.
                && x < 180.
            {
                return Press::Ask(1);
            }
            let at = match (t.kind(), wide) {
                (Videos, true) => clips.get(((y - 40.) / 46.).max(0.) as usize),
                (Videos, false) => clips.first(),
                (_, true) if x > 186. => clips.first(),
                _ => None,
            };
            Press::Open(match at {
                Some(c) => format!("https://www.youtube.com/watch?v={}", c.id),
                None => format!("https://www.youtube.com/channel/{id}"),
            })
        }
        _ => Press::Nothing,
    }
}
pub fn tap(t: &mut Tile, x: f32, y: f32) {
    if t.kind() == Exchange && y < 46. && x > t.spec.wide() - 46. {
        if let Some((a, b)) = t.spec.text.clone().split_once(' ') {
            t.spec.text = format!("{b} {a}");
        }
    }
}
pub fn sample(t: &mut Tile, now: &DateTime<Local>) {
    t.spec.text = match t.kind() {
        Exchange => "USD EUR",
        Flight => "AF006",
        Radar => "Lisbon",
        Github => "octocat",
        Repo => "duneswidgets/dunes",
        Youtube | Videos => "@duneswidgets",
        Linkedin => "in/anna",
        _ => "",
    }
    .into();
    if matches!(t.kind(), Linkedin | Youtube | Repo) {
        let day = now.date_naive().to_epoch_days() as i64;
        t.log.clear();
        for i in 0..14 {
            let v = 1180. + i as f64 * 9. + 6. * (i as f64 * 1.7).sin();
            let v = if t.kind() == Youtube { v * 10.4 } else { v };
            more::note(t, day - (13 - i) * 3, v.round(), "");
        }
    }
}
/// What the samples in the gallery show. None of it is real.
fn example(k: Kind, now: &DateTime<Local>) -> Option<Info> {
    let ts = now.timestamp();
    let day = now.date_naive().to_epoch_days() as i64;
    let port = |code: &str, city: &str, at| Port {
        code: code.into(),
        city: city.into(),
        at,
    };
    let clip = |id: &str, title: &str, views, back: i64| Clip {
        id: id.into(),
        title: title.into(),
        views,
        when: ts - back * 86400,
        picture: vec![],
    };
    Some(match k {
        Flight => {
            let (a, b) = ((49.01, 2.55), (40.64, -73.78));
            Info::Flight {
                code: "AFR006".into(),
                airline: "Air France".into(),
                ends: Some((port("CDG", "Paris", a), port("JFK", "New York", b))),
                live: Some(Craft {
                    at: atlas::between(a, b, 0.62),
                    feet: 38000.,
                    knots: 470.,
                    track: 262.,
                    model: "B77W".into(),
                    ..Default::default()
                }),
                seen: ts,
            }
        }
        Radar => Info::Radar {
            city: "Lisbon".into(),
            at: (38.72, -9.14),
            planes: (0..11u32)
                .map(|i| {
                    let q = sky::hash(i * 5 + 3) * 2. * PI;
                    let r = 0.09 + 0.5 * sky::hash(i * 5 + 4);
                    Craft {
                        name: ["TAP1021", "EZY84KD", "RYR7PL", "DLH1172", "IBE31"][i as usize % 5]
                            .into(),
                        model: ["A20N", "B738", "A320", "A321", "E190"][i as usize % 5].into(),
                        at: (38.72 + r * q.cos(), -9.14 + 1.28 * r * q.sin()),
                        feet: 4000. + 34000. * sky::hash(i * 5 + 5),
                        knots: 380.,
                        track: 360. * sky::hash(i * 5 + 6),
                        ground: false,
                    }
                })
                .collect(),
            seen: ts,
        },
        Station => Info::Station {
            track: (0..10)
                .map(|i| {
                    // One round takes 93 minutes, tilted by 51.6 degrees.
                    let q = (i as f32 * 5. - 24.) / 92.9 * 2. * PI;
                    let tilt = 51.6f32.to_radians();
                    let lat = (tilt.sin() * q.sin()).asin().to_degrees();
                    let lon = (tilt.cos() * q.sin()).atan2(q.cos()).to_degrees();
                    let lon = lon - i as f32 * 1.27 + 10.;
                    (
                        ts - 600 + i as i64 * 300,
                        (lat, (lon + 180.).rem_euclid(360.) - 180.),
                    )
                })
                .collect(),
            high: 418.,
            fast: 27580.,
        },
        Github => Info::Person {
            name: "Mona Octocat".into(),
            followers: 1284.,
            repos: 42.,
            days: (0..371)
                .map(|i| {
                    let h = sky::hash(i as u32 * 3 + 11);
                    let wave = 0.72 + 0.28 * (i as f32 / 23.).sin();
                    let v = (h * 6.4 * wave - 0.6).clamp(0., 4.) as u8;
                    (day - 370 + i, if i > 362 { v.max(1) } else { v })
                })
                .collect(),
            total: 1847.,
            today: 7,
        },
        Repo => Info::Repo {
            name: "dunes".into(),
            stars: 1303.,
            forks: 86.,
            issues: 12.,
            language: "Rust".into(),
            pushed: ts - 7600,
        },
        Youtube | Videos => Info::Channel {
            name: "Dunes Studio".into(),
            id: "UC_example".into(),
            stats: Some((13_482., 1_920_440., 96.)),
            clips: vec![
                clip("sample-aaaa", "A desk that feels alive", 48_210., 2),
                clip("sample-bbbb", "Building a weather widget", 23_904., 9),
                clip("sample-cccc", "Ten tiny things on my desktop", 81_377., 16),
            ],
        },
        Exchange => {
            let past: Vec<_> = (0..32)
                .map(|i| {
                    let x = i as f64;
                    (day - 45 + i, 0.916 + 0.007 * (x / 5.).sin() + 0.00045 * x)
                })
                .collect();
            Info::Rate {
                now: past.last()?.1,
                past,
            }
        }
        _ => return None,
    })
}
// --- Painting ------------------------------------------------------------------------------------

const FLY: u32 = 0xff3f7bff;
const SCOPE: u32 = 0xff17b890;
const CODE: u32 = 0xff2da44e;
const STAR: u32 = 0xfff0a020;
const TUBE: u32 = 0xfff0323c;
const LINK: u32 = 0xff0a66c2;
const RATE: u32 = 0xff1f9d8b;

pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let k = t.kind();
    let (icon, tint, name, line, button) = match k {
        Flight => (
            "\u{E709}",
            FLY,
            "Flight tracker",
            "Live, by flight number",
            "Choose a flight",
        ),
        Radar => (
            "\u{E774}",
            SCOPE,
            "Planes overhead",
            "Live above any city",
            "Choose a city",
        ),
        Github => (
            "\u{E943}",
            CODE,
            "GitHub",
            "Your year in green",
            "Add your name",
        ),
        Repo => (
            "\u{E734}",
            STAR,
            "Project stars",
            "Stars, forks and issues",
            "Choose a project",
        ),
        Youtube => (
            "\u{E714}",
            TUBE,
            "YouTube",
            "Subscribers and views",
            "Add a channel",
        ),
        Videos => (
            "\u{E714}",
            TUBE,
            "Latest videos",
            "From any channel",
            "Add a channel",
        ),
        Linkedin => (
            "\u{E77B}",
            LINK,
            "LinkedIn",
            "Watch your followers grow",
            "Add your page",
        ),
        Station => ("\u{E774}", FLY, "Space station", "", ""),
        _ => (
            "\u{E8AB}",
            RATE,
            "Currency",
            "Rates of the central banks",
            "Choose two",
        ),
    };
    let tint = t.spec.accent(tint);
    if t.spec.text.is_empty() && k != Station {
        let ink = ground(c, 180., tint, dark);
        return begin(c, icon, tint, name, line, button, ink);
    }
    if k == Linkedin {
        return linkedin(c, t, now, tint);
    }
    let (info, error) = known(t, now);
    let Some(info) = info else {
        let ink = ground(c, 180., tint, dark);
        let mid = c.card / 2.;
        c.glow(mid, 62., 66., fade(tint, 0.3));
        badge(c, mid - 21., 40., 42., icon, tint);
        let what = if k == Station { name } else { &t.spec.text };
        c.center(what, mid, 104., c.card - 24., 15., 1, ink.ink);
        let line = if error.is_empty() {
            "Looking…"
        } else {
            &error
        };
        c.center(line, mid, 126., c.card - 20., 12.5, 0, ink.soft);
        return;
    };
    match &*info {
        Info::Flight {
            code,
            airline,
            ends,
            live,
            seen,
        } => flight(
            c,
            t,
            now,
            (code, airline),
            ends.as_ref(),
            live.as_ref(),
            *seen,
            tint,
        ),
        Info::Radar {
            city,
            at,
            planes,
            seen,
        } => radar(c, t, now, city, *at, planes, *seen, tint),
        Info::Station { track, high, fast } => station(c, t, now, track, *high, *fast),
        Info::Person { .. } => person(c, t, now, &info, tint, dark),
        Info::Repo { .. } => repo(c, t, now, &info, tint, dark),
        Info::Channel { .. } if k == Videos => videos(c, t, now, &info, tint, dark),
        Info::Channel { .. } => channel(c, t, now, &info, tint, dark),
        Info::Rate { now: rate, past } => exchange(c, t, *rate, past, tint, dark),
    }
}
fn seconds(t: &Tile, now: &DateTime<Local>) -> f32 {
    if t.spec.motion == Motion::Still {
        1.4
    } else {
        (now.timestamp_millis() % 600_000) as f32 / 1000.
    }
}
fn span(minutes: f32) -> String {
    let m = minutes.max(1.) as i64;
    if m < 60 {
        format!("{m} min")
    } else {
        format!("{} h {:02}", m / 60, m % 60)
    }
}
#[allow(clippy::too_many_arguments)]
fn flight(
    c: &mut Canvas,
    t: &Tile,
    now: &DateTime<Local>,
    (code, airline): (&str, &str),
    ends: Option<&(Port, Port)>,
    live: Option<&Craft>,
    seen: i64,
    tint: u32,
) {
    let w = c.card;
    let wide = t.spec.span() == 2;
    let deep = mix(tint, 0xff060b24, 0.86);
    c.blend(
        0.,
        0.,
        w,
        180.,
        0.,
        70.,
        &[(0., mix(tint, deep, 0.62)), (1., deep)],
    );
    c.glow(w * 0.7, 20., 170., fade(tint, 0.3));
    let secs = seconds(t, now);
    // The plane moves on between two answers.
    let here = live.map(|p| {
        let km = p.knots * 1.852 * ((now.timestamp() - seen).clamp(0, 120) as f32) / 3600.;
        match ends {
            Some((_, b)) if !p.ground => {
                let far = atlas::far(p.at, b.at).max(1.);
                atlas::between(p.at, b.at, (km / far).min(1.))
            }
            _ => p.at,
        }
    });
    let area = if wide {
        [44., 50., w - 88., 62.]
    } else {
        [24., 52., 132., 44.]
    };
    let mut part = None;
    if let Some((a, b)) = ends {
        let path = atlas::path(a.at, b.at, 40);
        let map = Map::around(&path, area);
        map.land(c, (w, 180.), 0x24ffffff);
        atlas::trace(c, &map, &path, 1.8, 0x5cffffff);
        if let Some(p) = here {
            let (x, y) = (atlas::far(a.at, p), atlas::far(p, b.at));
            part = Some((x / (x + y).max(1.), y));
            let gone = atlas::path(a.at, p, 24);
            atlas::trace(c, &map, &gone, 2.6, 0xffffffff);
        }
        for p in [a, b] {
            let (x, y) = map.place(p.at);
            c.dot(x, y, 4.6, 0xffffffff);
            c.dot(x, y, 2.6, tint);
        }
        if let Some(p) = here {
            let (x, y) = map.place(p);
            let pulse = (secs * 0.5).fract();
            c.dot(
                x,
                y,
                9. + 13. * pulse,
                fade(0xffffffff, 0.26 * (1. - pulse)),
            );
            // The nose follows the drawn line, not the compass.
            let ahead = map.place(atlas::between(p, b.at, 0.06));
            let turn = (ahead.0 - x).atan2(y - ahead.1).to_degrees();
            c.dot(x, y, 10., fade(deep, 0.55));
            atlas::plane(c, x, y, 21., turn, 0xffffffff);
        }
    } else if let (Some(p), Some(l)) = (here, live) {
        let map = Map {
            mid: (w / 2., 82.),
            at: p,
            k: 3.4,
        };
        map.land(c, (w, 180.), 0x28ffffff);
        atlas::plane(c, w / 2., 82., 30., l.track, 0xffffffff);
    }
    let shown = if t.spec.text.is_empty() {
        code
    } else {
        &t.spec.text
    };
    badge(c, 14., 13., 24., "\u{E709}", tint);
    c.cast(
        shown,
        45.,
        if wide { 19. } else { 25. },
        80.,
        14.,
        1,
        WHITE,
        0,
    );
    if wide {
        c.cast(airline, 45., 34., 160., 11., 0, 0xc8ffffff, 0);
    }
    let status = match (live, part) {
        (Some(p), _) if p.ground => "On the ground".to_string(),
        (Some(p), Some((_, left))) if p.knots > 60. => {
            format!("{} left", span(left / (p.knots * 1.852) * 60. + 8.))
        }
        (Some(_), _) => "In the air".into(),
        _ => "Not in the air now".into(),
    };
    let on = live.is_some_and(|p| !p.ground);
    if wide {
        let sw = c.measure(&status, 12., 1) + 30.;
        c.rect(w - 14. - sw, 13., sw, 25., 12.5, 0x2effffff);
        c.dot(
            w - sw - 1.,
            25.5,
            3.6,
            if on { 0xff5df2a0 } else { 0xffffc766 },
        );
        c.label(&status, w - sw + 7., 25., sw, 12., 1, 0xffffffff);
    }
    let Some((a, b)) = ends else {
        let line = live.map_or(String::new(), |p| {
            format!(
                "{} m   ·   {:.0} km/h",
                grouped(p.feet as f64 * 0.3048, 0, false),
                p.knots * 1.852
            )
        });
        c.cast(&status, 16., 140., w - 32., 14., 1, WHITE, 0);
        c.cast(&line, 16., 159., w - 32., 12., 0, 0xd0ffffff, 0);
        return;
    };
    // The names stand on the side where the map shows them, and the line runs that way.
    let west = (b.at.1 - a.at.1 + 540.).rem_euclid(360.) < 180.;
    let part = part.map(|p| p.0);
    let (a, b) = if west { (b, a) } else { (a, b) };
    if !wide {
        c.cast(&a.code, 14., 124., 70., 23., 1, WHITE, 0);
        c.cast(&b.code, w - 84., 124., 71., 23., 1, WHITE, 2);
        progress(c, 16., 144., w - 32., part, west);
        c.cast(&status, 14., 162., w - 28., 12., 1, 0xf0ffffff, 1);
        return;
    }
    c.cast(&a.code, 15., 137., 70., 25., 1, WHITE, 0);
    c.cast(&a.city, 16., 160., 90., 11.5, 0, 0xd0ffffff, 0);
    c.cast(&b.code, w - 85., 137., 71., 25., 1, WHITE, 2);
    c.cast(&b.city, w - 106., 160., 91., 11.5, 0, 0xd0ffffff, 2);
    progress(c, 88., 138., w - 176., part, west);
    let line = match live {
        Some(p) if !p.ground => format!(
            "{} m   ·   {:.0} km/h   ·   {}",
            grouped(p.feet as f64 * 0.3048, 0, false),
            p.knots * 1.852,
            p.model
        ),
        _ => format!("{} km", grouped(atlas::far(a.at, b.at) as f64, 0, false)),
    };
    c.cast(&line, 100., 160., w - 200., 11.5, 0, 0xd0ffffff, 1);
}
fn progress(c: &Canvas, x: f32, y: f32, w: f32, part: Option<f32>, west: bool) {
    c.rect(x, y - 2., w, 4., 2., 0x38ffffff);
    if let Some(p) = part {
        let p = p.clamp(0., 1.);
        let long = (w * p).max(4.);
        let (from, at) = if west {
            (x + w - long, x + w - w * p)
        } else {
            (x, x + w * p)
        };
        c.rect(from, y - 2., long, 4., 2., 0xffffffff);
        atlas::plane(c, at, y, 17., if west { 270. } else { 90. }, 0xffffffff);
    }
}
#[allow(clippy::too_many_arguments)]
fn radar(
    c: &mut Canvas,
    t: &Tile,
    now: &DateTime<Local>,
    city: &str,
    at: Spot,
    planes: &[Craft],
    seen: i64,
    tint: u32,
) {
    let deep = mix(tint, 0xff04110f, 0.88);
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        70.,
        &[(0., mix(tint, deep, 0.75)), (1., deep)],
    );
    let (x, y, r) = (90., 92., 74.);
    c.glow(x, y, 105., fade(tint, 0.34));
    for i in 1..=3 {
        c.arc(x, y, r * i as f32 / 3., 0., 360., 0.9, fade(tint, 0.42));
    }
    c.line(x - r, y, x + r, y, 0.7, fade(tint, 0.26));
    c.line(x, y - r, x, y + r, 0.7, fade(tint, 0.26));
    let turn = seconds(t, now) * 60. % 360.;
    let still = t.spec.motion == Motion::Still;
    if !still {
        for i in 0..22 {
            // A fan that fades behind the beam.
            let a = 0.3 * (1. - i as f32 / 22.).powi(2);
            let q = |d: f32| {
                let q = (turn - 90. - d).to_radians();
                (x + q.cos() * r, y + q.sin() * r)
            };
            let d = i as f32 * 3.2;
            c.poly(&[(x, y), q(d), q(d + 3.3)], fade(tint, a));
        }
    }
    c.dot(x, y, 3., 0xffffffff);
    let gone = (now.timestamp_millis() as f32 / 1000. - seen as f32).clamp(0., 45.);
    let gone = if still { gone.floor() } else { gone };
    let east = at.0.to_radians().cos().max(0.05);
    for p in planes.iter().rev() {
        let km = p.knots * 1.852 * gone / 3600.;
        let (s, k) = p.track.to_radians().sin_cos();
        let u = (p.at.1 - at.1) * 111.3 * east + km * s;
        let v = (p.at.0 - at.0) * 111.3 + km * k;
        if u.hypot(v) > REACH {
            continue;
        }
        let (px, py) = (x + u / REACH * r, y - v / REACH * r);
        // The beam lights them up as it passes.
        let q = u.atan2(v).to_degrees().rem_euclid(360.);
        let since = (turn - q).rem_euclid(360.) / 360.;
        let glow = if still { 0.7 } else { 1. - 0.5 * since };
        if !still && since < 0.12 {
            c.glow(px, py, 13., fade(tint, 1. - since / 0.12));
        }
        let col = if p.feet < 10_000. {
            0xffffd27a
        } else {
            0xffffffff
        };
        atlas::plane(c, px, py, 11.5, p.track, fade(col, glow));
    }
    if t.spec.span() == 1 {
        c.cast(city, 12., 18., 118., 13., 1, WHITE, 0);
        c.cast(&planes.len().to_string(), 118., 19., 50., 17., 1, WHITE, 2);
        return;
    }
    c.label(city, 188., 26., 110., 16., 1, 0xffffffff);
    let n = planes.len();
    let line = if n == 1 {
        "1 plane".into()
    } else {
        format!("{n} planes")
    };
    c.text(
        &line,
        268.,
        26.,
        96.,
        12.5,
        1,
        mix(tint, 0xffffffff, 0.55),
        2,
    );
    if n == 0 {
        c.label(
            "Quiet sky within 75 km",
            188.,
            58.,
            170.,
            12.5,
            0,
            0xb8ffffff,
        );
    }
    for (i, p) in planes.iter().take(4).enumerate() {
        let y = 58. + i as f32 * 30.;
        c.line(188., y - 15., 364., y - 15., 0.8, 0x1cffffff);
        atlas::plane(c, 197., y, 14., p.track, 0xffffffff);
        let name = if p.name.is_empty() {
            "Private"
        } else {
            &p.name
        };
        c.label(name, 212., y - 6.5, 90., 12.5, 1, 0xffffffff);
        c.label(&p.model, 212., y + 7.5, 60., 11., 0, 0xa8ffffff);
        let high = (p.feet as f64 * 0.03048).round() * 10.;
        let high = format!("{} m", grouped(high, 0, false));
        c.text(&high, 284., y - 6.5, 80., 12., 1, 0xffffffff, 2);
        let far = atlas::far(at, p.at);
        c.text(
            &format!("{far:.0} km away"),
            274.,
            y + 7.5,
            90.,
            11.,
            0,
            0xa8ffffff,
            2,
        );
    }
}
fn station(
    c: &mut Canvas,
    t: &Tile,
    now: &DateTime<Local>,
    track: &[(i64, Spot)],
    high: f32,
    fast: f32,
) {
    let w = c.card;
    let wide = t.spec.span() == 2;
    c.blend(
        0.,
        0.,
        w,
        180.,
        0.,
        80.,
        &[(0., 0xff2a5fae), (1., 0xff123063)],
    );
    let ms = now.timestamp_millis() as f64 / 1000.;
    let on = track
        .windows(2)
        .find(|p| (p[0].0 as f64..p[1].0 as f64).contains(&ms));
    let spot = on.map(|p| {
        let u = (ms - p[0].0 as f64) / (p[1].0 - p[0].0).max(1) as f64;
        atlas::between(p[0].1, p[1].1, u as f32)
    });
    // All of the world on a rectangle. A square follows the station.
    let k = if wide { w / 360. } else { 1.5 };
    let map = Map {
        mid: (w / 2., if wide { 96. } else { 84. }),
        at: match spot {
            Some(p) if !wide => ((p.0 * 0.6).round(), (p.1 / 2.).round() * 2.),
            _ => (12., 0.),
        },
        k,
    };
    map.land(c, (w, 180.), 0x8cd6ecff);
    atlas::night(c, &map, (w, 180.), now.timestamp() / 300 * 300, 0xb0040922);
    c.blend(
        0.,
        0.,
        w,
        52.,
        0.,
        90.,
        &[(0., 0xb0081a3c), (1., 0x00081a3c)],
    );
    let mut line = vec![];
    for p in track.windows(2) {
        line.extend(atlas::path(p[0].1, p[1].1, 8));
    }
    atlas::trace(c, &map, &line, 1.8, 0x90ffdf8a);
    if let Some(p) = spot {
        let (x, y) = map.place(p);
        let pulse = (seconds(t, now) * 0.45).fract();
        c.glow(x, y, 26., 0x90ffe9a8);
        c.arc(
            x,
            y,
            8. + 12. * pulse,
            0.,
            360.,
            1.4,
            fade(0xffffe9a8, 0.8 * (1. - pulse)),
        );
        // Two wings of solar panels and the body between them.
        for side in [-1., 1.] {
            for i in 0..2 {
                let px = x + side * (6.5 + i as f32 * 4.6);
                c.rect(px - 1.9, y - 5.5, 3.8, 11., 0.8, 0xffffd675);
            }
        }
        c.line(x - 12., y, x + 12., y, 1.3, 0xffffffff);
        c.rect(x - 3.2, y - 2.3, 6.4, 4.6, 1.8, 0xffffffff);
    }
    c.cast("Space station", 15., 21., 150., 14., 1, WHITE, 0);
    let place = spot.map_or("Waiting for its position".into(), |(a, b)| {
        let (ns, ew) = (
            if a < 0. { 'S' } else { 'N' },
            if b < 0. { 'W' } else { 'E' },
        );
        format!("{:.1}° {ns}   {:.1}° {ew}", a.abs(), b.abs())
    });
    if wide {
        c.cast(&place, w - 175., 21., 160., 13., 1, WHITE, 2);
        let line = format!("{high:.0} km up");
        c.cast(&line, 15., 161., 120., 12.5, 1, WHITE, 0);
        let line = format!("{} km/h", grouped(fast as f64, 0, false));
        c.cast(&line, w - 135., 161., 120., 12.5, 1, WHITE, 2);
    } else {
        c.cast(&place, 15., 145., 150., 13., 1, WHITE, 0);
        c.cast(
            &format!("{high:.0} km above the ground"),
            15.,
            163.,
            150.,
            11.5,
            0,
            0xd8ffffff,
            0,
        );
    }
}
fn streak(days: &[(i64, u8)]) -> usize {
    // A day without work yet does not end it.
    let skip = days.last().is_some_and(|d| d.1 == 0) as usize;
    days.iter().rev().skip(skip).take_while(|d| d.1 > 0).count()
}
fn person(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, info: &Info, tint: u32, dark: bool) {
    let Info::Person {
        name,
        followers,
        repos,
        days,
        total,
        today,
    } = info
    else {
        return;
    };
    let k = ground(c, 180., tint, dark);
    let wide = t.spec.span() == 2;
    title(c, "\u{E943}", tint, name, if wide { 180. } else { 118. }, k);
    // Weeks from left to right, Sunday on top, the current week last.
    let (cols, cell, x0, y0) = if wide {
        (26, 13.1, 16., 50.)
    } else {
        (11, 13.7, 15., 47.)
    };
    let last = now.date_naive().to_epoch_days() as i64;
    // The first of January 1970 was a Thursday.
    let row = |d: i64| (d + 4).rem_euclid(7);
    let begin = last - row(last) - 7 * (cols - 1);
    let levels: HashMap<i64, u8> = days.iter().copied().collect();
    let none = if dark { 0x18ffffff } else { 0x12101830 };
    let high = if wide { 12.3 } else { 11.4 };
    for d in begin..=last {
        let (col, r) = ((d - begin) / 7, row(d));
        let (x, y) = (x0 + col as f32 * cell, y0 + r as f32 * high);
        let l = levels.get(&d).copied().unwrap_or(0);
        let shade = match l {
            0 => none,
            l => {
                let far = if dark { 0xff10331f } else { 0xffc4efcf };
                mix(
                    far,
                    mix(tint, 0xff0b5a2a, if dark { 0. } else { 0.25 }),
                    0.12 + 0.22 * l as f32,
                )
            }
        };
        c.rect(x, y, cell - 2.6, high - 2.4, 2.8, shade);
        if d == last {
            let (w, h) = (cell - 2.6, high - 2.4);
            c.rect(x - 1.5, y - 1.5, w + 3., h + 3., 4., fade(k.ink, 0.75));
            c.rect(
                x,
                y,
                w,
                h,
                2.8,
                if l == 0 {
                    if dark {
                        0xff2b303c
                    } else {
                        0xffe6e8ee
                    }
                } else {
                    shade
                },
            );
        }
    }
    let run = streak(days);
    let flame = |c: &mut Canvas, x: f32, y: f32| {
        c.icon(
            "\u{ECAD}",
            x,
            y,
            13.,
            if run > 0 { 0xffff8a3c } else { k.soft },
        );
    };
    if !wide {
        flame(c, 22., 148.);
        let line = if run == 1 {
            "1 day".into()
        } else {
            format!("{run} days")
        };
        c.label(&line, 32., 148., 90., 13., 1, k.ink);
        c.text(&format!("{today} today"), 90., 148., 76., 12.5, 1, tint, 2);
        c.label(
            &format!("{} this year", grouped(*total, 0, false)),
            15.,
            165.,
            150.,
            11.5,
            0,
            k.soft,
        );
        return;
    }
    flame(c, 246., 26.);
    let line = if run == 1 {
        "1 day".into()
    } else {
        format!("{run} days in a row")
    };
    c.label(&line, 256., 25.5, 110., 12.5, 1, k.ink);
    let facts = [
        (grouped(*total, 0, false), "this year"),
        (today.to_string(), "today"),
        (short(*followers), "followers"),
        (short(*repos), "projects"),
    ];
    for (i, (v, name)) in facts.iter().enumerate() {
        let x = 17. + i as f32 * 88.;
        c.label(v, x, 151., 84., 16., 1, if i == 1 { tint } else { k.ink });
        c.label(name, x + 0.5, 167., 84., 11., 0, k.soft);
    }
}
/// The next round number to look forward to.
fn goal(v: f64) -> f64 {
    let mut step = 10.;
    loop {
        for k in [1., 2.5, 5.] {
            if v < step * k {
                return step * k;
            }
        }
        step *= 10.;
        if step > 1e12 {
            return v.max(1.);
        }
    }
}
/// The figures of past days as a soft line.
fn trend(c: &Canvas, log: &[crate::model::Entry], [x, y, w, h]: [f32; 4], col: u32) {
    if log.len() < 2 {
        return;
    }
    let log = &log[log.len().saturating_sub(60)..];
    let (a, b) = (log[0].at as f64, log[log.len() - 1].at as f64);
    let lo = log.iter().map(|e| e.n).fold(f64::MAX, f64::min);
    let hi = log.iter().map(|e| e.n).fold(f64::MIN, f64::max);
    let gap = (hi - lo).max(1.);
    let pts: Vec<_> = log
        .iter()
        .map(|e| {
            let u = (e.at as f64 - a) / (b - a).max(1.);
            (x + w * u as f32, y + h - h * ((e.n - lo) / gap) as f32)
        })
        .collect();
    area(c, &pts, y, y + h + 8., col);
}
fn area(c: &Canvas, pts: &[(f32, f32)], top: f32, base: f32, col: u32) {
    let curve = crate::live::spline(pts, 6);
    let mut fill = vec![(pts[0].0, base)];
    fill.extend(&curve);
    fill.push((pts[pts.len() - 1].0, base));
    c.poly_grad(&fill, top, base, fade(col, 0.4), fade(col, 0.));
    c.stroke(&curve, 2.3, col, false);
    let (x, y) = pts[pts.len() - 1];
    c.dot(x, y, 6.5, fade(col, 0.3));
    c.dot(x, y, 3.8, col);
}
/// What a figure gained in about the last month.
fn gained(log: &[crate::model::Entry]) -> Option<(f64, i64)> {
    let last = log.last()?;
    let first = log.iter().find(|e| last.at - e.at <= 31)?;
    (last.at > first.at).then_some((last.n - first.n, last.at - first.at))
}
fn gain(log: &[crate::model::Entry]) -> Option<String> {
    let (n, days) = gained(log)?;
    let sign = if n < 0. { "" } else { "+" };
    Some(format!("{sign}{} in {days} days", grouped(n, 0, false)))
}
fn star(x: f32, y: f32, r: f32) -> Vec<(f32, f32)> {
    (0..10)
        .map(|i| {
            let q = i as f32 * PI / 5.;
            let r = if i % 2 == 0 { r } else { r * 0.5 };
            (x + r * q.sin(), y - r * q.cos())
        })
        .collect()
}
fn repo(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, info: &Info, tint: u32, dark: bool) {
    let Info::Repo {
        name,
        stars,
        forks,
        issues,
        language,
        pushed,
    } = info
    else {
        return;
    };
    let k = ground(c, 180., tint, dark);
    title(c, "\u{E734}", tint, name, 118., k);
    // A star in a ring that closes at the next round number.
    let next = goal(*stars);
    let part = (stars / next) as f32;
    let (x, y) = (142., 78.);
    c.arc(x, y, 21., 0., 360., 4.6, fade(tint, 0.2));
    c.sweep(
        x,
        y,
        21.,
        -90.,
        (360. * part).max(4.),
        4.6,
        mix(tint, 0xffffe08a, 0.5),
        tint,
    );
    c.glow(x, y, 24., fade(tint, 0.4));
    c.poly(&star(x, y + 0.6, 10.5), tint);
    let v = grouped(*stars, 0, false);
    let size = if v.len() > 6 { 24. } else { 32. };
    c.label(&v, 14., 72., 108., size, 1, k.ink);
    let gain = gain(&t.log).unwrap_or(format!("{} to go", grouped(next - stars, 0, false)));
    c.label(&gain, 16., 96., 104., 12., 1, 0xff22a565);
    let facts = [(short(*forks), "Forks"), (short(*issues), "Open")];
    for (i, (v, name)) in facts.iter().enumerate() {
        let x = 14. + i as f32 * 79.;
        c.rect(x, 116., 73., 48., 13., k.chip);
        c.center(v, x + 36.5, 133., 70., 15.5, 1, k.ink);
        c.center(name, x + 36.5, 150., 70., 11., 0, k.soft);
    }
    if t.spec.span() == 1 {
        return;
    }
    c.label("Stars", 196., 26., 90., 13., 1, k.ink);
    let line = format!("next: {}", grouped(next, 0, false));
    c.text(&line, 264., 26., 100., 12., 0, k.soft, 2);
    if t.log.len() > 1 {
        trend(c, &t.log, [198., 46., 158., 56.], tint);
    } else {
        c.label("The line grows day by day", 196., 74., 170., 12., 0, k.soft);
    }
    let ago = ago(now.timestamp() - pushed);
    let facts = [
        ("Language", language.as_str()),
        ("Last change", ago.as_str()),
    ];
    for (i, (a, b)) in facts.iter().enumerate() {
        let y = 131. + i as f32 * 23.;
        c.label(a, 196., y, 80., 12., 0, k.soft);
        c.text(b, 270., y, 94., 12.5, 1, k.ink, 2);
    }
}
thread_local! {
    static PICTURES: RefCell<Vec<(String, Rc<Canvas>)>> = const { RefCell::new(vec![]) };
}
/// The preview picture of a video with round corners, unpacked once.
fn preview(c: &Canvas, clip: &Clip, [x, y, w, h]: [f32; 4], r: f32) {
    if clip.picture.is_empty() {
        let n = clip.id.bytes().last().unwrap_or(0) as usize % 3;
        let (a, b) = [
            (0xffff9a5c, 0xffb0337a),
            (0xff4fb8ff, 0xff3a3fc4),
            (0xff5fe0b0, 0xff12707e),
        ][n];
        c.blend(x, y, w, h, r, 80., &[(0., a), (1., b)]);
        // A sun over two dunes, so a sample looks like a picture.
        let s = h / 100.;
        c.dot(x + w * 0.7, y + h * 0.36, 11. * s, 0xd0fff3d0);
        for (i, (rise, dark)) in [(0.60, 0.2), (0.76, 0.42)].iter().enumerate() {
            let hill = |u: f32| y + h * (rise + 0.09 * (u * 5. + i as f32 * 2.4 + n as f32).sin());
            let mut p: Vec<_> = (0..=24)
                .map(|j| (x + w * j as f32 / 24., hill(j as f32 / 24.)))
                .collect();
            // Round corners stay free.
            let base = y + h;
            p.extend([
                (x + w, base - r),
                (x + w - r * 0.3, base - r * 0.3),
                (x + w - r, base),
            ]);
            p.extend([(x + r, base), (x + r * 0.3, base - r * 0.3), (x, base - r)]);
            c.poly(&p, fade(mix(b, 0xff140a28, 0.5), 0.5 + dark));
        }
        return;
    }
    let id = format!("{} {w} {r} {}", clip.id, clip.picture.len());
    let kept = PICTURES.with_borrow(|p| p.iter().find(|p| p.0 == id).map(|p| p.1.clone()));
    let art = kept.or_else(|| {
        let k = 2.5;
        let art = Canvas::cut(&clip.picture, (w * k) as i32, (h * k) as i32)?;
        art.round_off((w * k).floor(), (h * k).floor(), r * k);
        let art = Rc::new(art);
        PICTURES.with_borrow_mut(|p| {
            p.truncate(11);
            p.insert(0, (id, art.clone()));
        });
        Some(art)
    });
    if let Some(art) = art {
        c.image(&art, x, y, w, h);
    }
}
pub fn relax() {
    PICTURES.with_borrow_mut(Vec::clear);
}
fn play(c: &Canvas, x: f32, y: f32, r: f32) {
    c.dot(x, y, r, 0xb0101018);
    let s = r * 0.42;
    c.poly(
        &[
            (x - s * 0.75, y - s),
            (x + s * 1.1, y),
            (x - s * 0.75, y + s),
        ],
        0xffffffff,
    );
}
/// Two lines at most. The second one ends in dots when there is more.
fn two(c: &mut Canvas, s: &str, w: f32, size: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut words = s.split_whitespace().peekable();
    while let Some(word) = words.peek() {
        let last = lines.len() - 1;
        let next = format!("{} {word}", lines[last]).trim().to_string();
        if lines[last].is_empty() || c.measure(&next, size, 1) < w {
            lines[last] = next;
            words.next();
        } else if last == 0 {
            lines.push(String::new());
        } else {
            break;
        }
    }
    let rest: Vec<_> = words.collect();
    if !rest.is_empty() {
        if let Some(l) = lines.last_mut() {
            *l = format!("{l} {}", rest.join(" "));
        }
    }
    lines
}
fn channel(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, info: &Info, tint: u32, dark: bool) {
    let Info::Channel {
        name, stats, clips, ..
    } = info
    else {
        return;
    };
    let k = ground(c, 180., tint, dark);
    let wide = t.spec.span() == 2;
    title(c, "\u{E768}", tint, name, 118., k);
    let recent: f64 = clips.iter().map(|c| c.views).sum();
    if let Some((subs, views, _)) = stats {
        let v = if *subs < 1e6 {
            grouped(*subs, 0, false)
        } else {
            short(*subs)
        };
        let size = if v.len() > 6 { 29. } else { 34. };
        c.label(&v, 14., 71., 156., size, 1, k.ink);
        c.label("subscribers", 16., 96., 80., 12., 0, k.soft);
        if let Some(g) = gained(&t.log) {
            let sign = if g.0 < 0. { "" } else { "+" };
            c.text(
                &format!("{sign}{}", short(g.0)),
                100.,
                96.,
                64.,
                12.5,
                1,
                0xff22a565,
                2,
            );
        }
        if t.log.len() > 1 {
            trend(c, &t.log, [18., 116., 140., 34.], tint);
        } else {
            c.label(
                &format!("{} views in all", short(*views)),
                16.,
                140.,
                150.,
                12.5,
                1,
                k.ink,
            );
        }
    } else {
        c.label(&short(recent), 14., 71., 156., 34., 1, k.ink);
        c.label("views on the last videos", 16., 96., 156., 12., 0, k.soft);
        if has_key() {
            c.label(
                "This channel hides its count",
                16.,
                146.,
                156.,
                11.5,
                0,
                k.soft,
            );
        } else {
            c.blend(
                14.,
                134.,
                152.,
                32.,
                16.,
                60.,
                &[(0., mix(tint, 0xffffffff, 0.16)), (1., tint)],
            );
            c.center("Show subscribers", 90., 149.5, 150., 12.5, 1, 0xffffffff);
        }
    }
    let Some(clip) = clips.first().filter(|_| wide) else {
        return;
    };
    let (x, w) = (194., 172.);
    preview(c, clip, [x, 14., w, 97.], 13.);
    play(c, x + w / 2., 62., 15.);
    let lines = two(c, &clip.title, w - 6., 12.5);
    for (i, l) in lines.iter().enumerate() {
        c.label(l, x + 1., 124. + i as f32 * 15.5, w, 12.5, 1, k.ink);
    }
    let line = format!(
        "{} views   ·   {}",
        short(clip.views),
        ago(now.timestamp() - clip.when)
    );
    c.label(
        &line,
        x + 1.,
        126. + lines.len() as f32 * 15.5,
        w,
        11.5,
        0,
        k.soft,
    );
}
fn videos(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, info: &Info, tint: u32, dark: bool) {
    let Info::Channel { name, clips, .. } = info else {
        return;
    };
    let line = |v: &Clip| {
        format!(
            "{} views   ·   {}",
            short(v.views),
            ago(now.timestamp() - v.when)
        )
    };
    if t.spec.span() == 1 {
        let Some(v) = clips.first() else {
            let k = ground(c, 180., tint, dark);
            return begin(
                c,
                "\u{E714}",
                tint,
                name,
                "No videos yet",
                "Open the channel",
                k,
            );
        };
        // The picture fills the card and darkens toward the words.
        preview(c, v, [-70., 0., 320., 180.], 0.);
        c.blend(
            0.,
            60.,
            180.,
            120.,
            0.,
            90.,
            &[(0., 0), (0.55, 0xa8080a14), (1., 0xe8080a14)],
        );
        play(c, 90., 62., 19.);
        badge(c, 13., 13., 22., "\u{E768}", tint);
        let lines = two(c, &v.title, 150., 13.5);
        let y = 158. - lines.len() as f32 * 17.;
        for (i, l) in lines.iter().enumerate() {
            c.cast(l, 14., y + i as f32 * 17., 154., 13.5, 1, WHITE, 0);
        }
        c.cast(&line(v), 14., 161., 154., 11.5, 0, 0xd8ffffff, 0);
        return;
    }
    let k = ground(c, 180., tint, dark);
    badge(c, 14., 11., 21., "\u{E768}", tint);
    c.label(name, 43., 21., 260., 13.5, 1, k.ink);
    if clips.is_empty() {
        c.center("No videos yet", 190., 100., 300., 13.5, 0, k.soft);
    }
    for (i, v) in clips.iter().take(3).enumerate() {
        let y = 40. + i as f32 * 45.5;
        preview(c, v, [14., y, 70., 39.4], 8.);
        play(c, 49., y + 19.7, 8.5);
        c.label(&v.title, 95., y + 12., 272., 13., 1, k.ink);
        c.label(&line(v), 95., y + 28.5, 272., 11.5, 0, k.soft);
    }
}
fn linkedin(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, tint: u32) {
    let w = c.card;
    let stops = [
        (0., mix(tint, 0xff6cc4ff, 0.34)),
        (1., mix(tint, 0xff04264f, 0.42)),
    ];
    c.blend(0., 0., w, 180., 0., 60., &stops);
    c.glow(w - 20., 0., 140., 0x38ffffff);
    c.rect(14., 13., 26., 26., 7., 0xffffffff);
    c.center("in", 27., 25., 26., 17., 1, tint);
    let name = t.spec.text.split('/').nth(1).unwrap_or("LinkedIn");
    c.label(name, 48., 25.5, 92., 13.5, 1, 0xffffffff);
    c.icon("\u{E8A7}", w - 25., 26., 12.5, 0xe0ffffff);
    let Some(last) = t.log.last() else {
        c.label("Your followers", 16., 80., 150., 18., 1, 0xffffffff);
        c.label(
            "Type the number once in a",
            16.,
            104.,
            160.,
            12.,
            0,
            0xd8ffffff,
        );
        c.label(
            "while and watch it grow.",
            16.,
            120.,
            160.,
            12.,
            0,
            0xd8ffffff,
        );
        c.rect(14., 136., 152., 31., 15.5, 0xffffffff);
        c.center("Add the number", 90., 151., 150., 12.5, 1, tint);
        return;
    };
    let v = grouped(last.n, 0, false);
    c.label(
        &v,
        14.,
        71.,
        156.,
        if v.len() > 7 { 27. } else { 34. },
        1,
        0xffffffff,
    );
    c.label("followers", 16., 95., 70., 12., 0, 0xd8ffffff);
    let wide = t.spec.span() == 2;
    if let Some(g) = gain(&t.log) {
        let col = 0xffb8ffd9;
        if wide {
            c.text(&g, 250., 26., 90., 11.5, 1, col, 2);
        } else {
            c.text(
                g.split(' ').next().unwrap_or(""),
                90.,
                95.,
                76.,
                12.5,
                1,
                col,
                2,
            );
        }
    }
    let area = if wide {
        [196., 58., 164., 70.]
    } else {
        [18., 114., 142., 34.]
    };
    if t.log.len() > 1 {
        trend(c, &t.log, area, 0xffffffff);
    }
    let old = now.date_naive().to_epoch_days() as i64 - last.at;
    let line = match old {
        0 => "Updated today   ·   tap to change".into(),
        1 => "Updated yesterday   ·   tap to change".into(),
        n => format!("{n} days old   ·   tap to update"),
    };
    if wide {
        c.label(&line, 196., 160., 172., 11., 0, 0xc8ffffff);
        let next = goal(last.n);
        let part = (last.n / next).clamp(0., 1.) as f32;
        c.label(
            &format!("{} to {}", grouped(next - last.n, 0, false), short(next)),
            16.,
            131.,
            150.,
            12.,
            1,
            0xffffffff,
        );
        c.rect(16., 145., 146., 7., 3.5, 0x38ffffff);
        c.rect(16., 145., (146. * part).max(7.), 7., 3.5, 0xffffffff);
    }
}
fn exchange(c: &mut Canvas, t: &Tile, rate: f64, past: &[(i64, f64)], tint: u32, dark: bool) {
    let (from, to) = t.spec.text.split_once(' ').unwrap_or(("USD", "EUR"));
    let k = ground(c, 180., tint, dark);
    let amount = t.slots.get()[0];
    let amount = if amount > 0. { amount } else { 1. };
    badge(c, 14., 14., 24., "\u{E8AB}", tint);
    c.label(&format!("{from} to {to}"), 45., 25.5, 90., 14., 1, k.ink);
    let (bx, by) = (c.card - 26., 26.);
    c.dot(bx, by, 12.5, k.chip);
    c.icon("\u{E895}", bx, by, 11.5, k.ink);
    let places = |v: f64| {
        if v >= 1000. {
            0
        } else if v >= 10. {
            2
        } else {
            4
        }
    };
    let indian = |s: &str| s == "INR";
    let out = amount * rate;
    let v = grouped(out, places(out), indian(to));
    c.label(
        &v,
        14.,
        72.,
        156.,
        if v.len() > 8 { 25. } else { 32. },
        1,
        k.ink,
    );
    let a = grouped(
        amount,
        if amount.fract() > 0. { 2 } else { 0 },
        indian(from),
    );
    c.label(
        &format!("{to} for {a} {from}"),
        16.,
        96.,
        155.,
        12.,
        0,
        k.soft,
    );
    let first = past.first().map_or(rate, |p| p.1);
    let change = (rate / first - 1.) * 100.;
    let col = if change < 0. { 0xffe5484d } else { 0xff1f9d61 };
    let wide = t.spec.span() == 2;
    let [x, y, w, h] = if wide {
        [200., 52., 156., 76.]
    } else {
        [18., 117., 142., 38.]
    };
    if past.len() > 2 {
        let lo = past.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        let hi = past.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let gap = (hi - lo).max(rate * 1e-6);
        let days = (past[past.len() - 1].0 - past[0].0).max(1) as f32;
        let pts: Vec<_> = past
            .iter()
            .map(|p| {
                let u = (p.0 - past[0].0) as f32 / days;
                (x + w * u, y + h - h * ((p.1 - lo) / gap) as f32)
            })
            .collect();
        area(c, &pts, y, y + h + 12., tint);
        if wide {
            for (i, (name, v)) in [("Low", lo), ("High", hi)].iter().enumerate() {
                let x = 198. + i as f32 * 86.;
                c.label(name, x, 160., 34., 11.5, 0, k.soft);
                c.label(
                    &format!("{:.*}", places(*v), v),
                    x + 30.,
                    160.,
                    58.,
                    12.,
                    1,
                    k.ink,
                );
            }
        }
    }
    let line = format!("{}{change:.1}%", if change < 0. { "" } else { "+" });
    if wide {
        c.label("Six weeks", 198., 26., 80., 12.5, 0, k.soft);
        c.text(&line, 262., 26., 76., 13., 1, col, 2);
        for (i, n) in [10., 100., 1000.].iter().enumerate() {
            let y = 122. + i as f32 * 18.;
            c.label(
                &format!("{} {from}", grouped(*n, 0, false)),
                16.,
                y,
                76.,
                11.5,
                0,
                k.soft,
            );
            let v = n * rate;
            c.text(
                &grouped(v, if v >= 1000. { 0 } else { 2 }, indian(to)),
                86.,
                y,
                80.,
                12.,
                1,
                k.ink,
                2,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_links_are_tidied() {
        let ok = |k, a: &str, b: &str| assert_eq!(tidy(k, a).as_deref(), Ok(b), "{a}");
        ok(Flight, " ai 101 ", "AI101");
        ok(Github, "https://github.com/torvalds?tab=x", "torvalds");
        ok(Repo, "https://github.com/a-b/c.d.git", "a-b/c.d");
        ok(Youtube, "https://www.youtube.com/@Google/videos", "@Google");
        ok(
            Videos,
            "youtube.com/channel/UC_x5XG1OV2P6uZZ5FSM9Ttw",
            "UC_x5XG1OV2P6uZZ5FSM9Ttw",
        );
        ok(Linkedin, "https://www.linkedin.com/in/anna-b/", "in/anna-b");
        ok(Linkedin, "anna-b", "in/anna-b");
        ok(Exchange, "usd to inr", "USD INR");
        for (k, bad) in [
            (Flight, "../x1"),
            (Github, "a b"),
            (Github, "../.."),
            (Repo, "a/.."),
            (Repo, "alone"),
            (Youtube, "@a/../b c%"),
            (Linkedin, "feed/x"),
            (Exchange, "USD USD"),
            (Exchange, "USD XYZ"),
        ] {
            let r = tidy(k, bad);
            assert!(r.is_err() || r == Ok("@a".into()), "{bad}: {r:?}");
        }
    }
    #[test]
    fn a_year_is_read() {
        let page = r#"<h2 id="js-contribution-activity-description" class="x">
          4,072 contributions</h2><td data-date="2026-01-02" id="c-1" data-level="3"></td>
          <td data-date="2026-01-01" id="c-0" data-level="9"></td><td>x</td>
          <tool-tip id="t" for="c-1" x>12 contributions on</tool-tip>"#;
        let (days, total, today) = contributions(page);
        assert_eq!((days.len(), total, today), (2, 4072., 12));
        assert_eq!((days[0].1, days[1].1, streak(&days)), (4, 3, 2));
        for n in 0..page.len() {
            if page.is_char_boundary(n) {
                contributions(&page[..n]);
            }
        }
        assert_eq!(contributions("").0.len(), 0);
    }
    #[test]
    fn a_feed_is_read() {
        let x = r#"<feed><title>A &amp; B</title><entry><yt:videoId>2wvRG12xP1c</yt:videoId>
          <title>Hi &lt;3</title><published>2026-12-23T20:00:01+00:00</published>
          <media:statistics views="137402"/></entry><entry><yt:videoId>../../etc/x</yt:videoId>
          <title>Bad</title></entry></feed>"#;
        let (name, clips) = feed(x).unwrap();
        assert_eq!((name.as_str(), clips.len()), ("A & B", 1));
        assert_eq!(
            (clips[0].title.as_str(), clips[0].views),
            ("Hi <3", 137402.)
        );
        for n in 0..x.len() {
            feed(&x[..n]);
        }
    }
    #[test]
    fn goals_are_round() {
        assert_eq!((goal(0.), goal(10.), goal(1303.)), (10., 25., 2500.));
        assert_eq!(goal(999_999.), 1_000_000.);
    }
    /// Asks every source once. `cargo test sources_answer -- --ignored --nocapture`
    #[test]
    #[ignore = "uses the network"]
    fn sources_answer() {
        let all = [
            (Flight, "BA117"),
            (Radar, "London"),
            (Station, ""),
            (Github, "torvalds"),
            (Repo, "rust-lang/rust"),
            (Youtube, "@GoogleDevelopers"),
            (Exchange, "USD INR"),
        ];
        std::thread::scope(|s| {
            let jobs = all.map(|(k, text)| (k, s.spawn(move || look(k, text, None))));
            for (k, j) in jobs {
                let text = format!(
                    "{:?}",
                    j.join().unwrap().map(|mut i| {
                        if let Info::Channel { clips, .. } = &mut i {
                            for c in clips {
                                assert!(c.picture.len() > 1000);
                                c.picture.clear();
                            }
                        }
                        i
                    })
                );
                println!("{k:?}: {}", text.chars().take(420).collect::<String>());
                assert!(text.starts_with("Ok"), "{k:?}");
            }
        });
        assert!(look(Github, "no-such-user-dunes-0", None).is_err());
    }
}
