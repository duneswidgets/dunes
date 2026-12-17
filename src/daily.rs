//! One quote a day from zenquotes.io, kept on disk until the next day. Offline days
//! use a small built-in shelf.
use crate::{creator::http, model::Tile};
use chrono::{DateTime, Datelike, Local};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
        Mutex,
    },
};
const SHELF: [(&str, &str); 12] = [
    (
        "The soul becomes dyed with the color of its thoughts.",
        "Marcus Aurelius",
    ),
    (
        "We suffer more often in imagination than in reality.",
        "Seneca",
    ),
    ("No man ever steps in the same river twice.", "Heraclitus"),
    (
        "A journey of a thousand miles begins with a single step.",
        "Lao Tzu",
    ),
    ("Well begun is half done.", "Aristotle"),
    (
        "It is not because things are difficult that we do not dare.",
        "Seneca",
    ),
    (
        "Adopt the pace of nature. Her secret is patience.",
        "Ralph Waldo Emerson",
    ),
    ("The earth has music for those who listen.", "Proverb"),
    ("Simplify, simplify.", "Henry David Thoreau"),
    (
        "First say to yourself what you would be, and then do what you have to do.",
        "Epictetus",
    ),
    ("Forever is composed of nows.", "Emily Dickinson"),
    (
        "Not all who wander are lost, but a map is still a kindness.",
        "Dunes",
    ),
];
/// The starter text of earlier versions, which now follows the day too.
const OLD: &str = "The soul becomes dyed with the color of its thoughts.";
static TODAY: Mutex<Option<(i64, String, String)>> = Mutex::new(None);
static STAMP: AtomicI64 = AtomicI64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
static TRIED: AtomicI64 = AtomicI64::new(0);

fn day(now: &DateTime<Local>) -> i64 {
    now.num_days_from_ce() as i64
}
/// Changes when a new quote arrives or the day turns.
pub fn stamp() -> i64 {
    STAMP.load(Relaxed) + day(&Local::now()) * 8
}
fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Dunes/quote.json")
}
pub fn automatic(t: &Tile) -> bool {
    t.spec.text.is_empty() || t.spec.text == OLD
}
pub fn pick(t: &Tile, now: &DateTime<Local>) -> (String, String) {
    if !automatic(t) {
        return (t.spec.text.clone(), t.spec.title.clone());
    }
    if let Some((d, q, a)) = TODAY.lock().ok().and_then(|q| q.clone()) {
        if d == day(now) {
            return (q, a);
        }
    }
    let (q, a) = SHELF[day(now).rem_euclid(SHELF.len() as i64) as usize];
    (q.into(), a.into())
}
/// Make sure today's quote is on its way. Call while a daily quote is on screen.
pub fn want(now: &DateTime<Local>) {
    let today = day(now);
    if TODAY
        .lock()
        .is_ok_and(|q| q.as_ref().is_some_and(|q| q.0 == today))
        || now.timestamp() - TRIED.load(Relaxed) < 1800
        || BUSY.swap(true, Relaxed)
    {
        return;
    }
    TRIED.store(now.timestamp(), Relaxed);
    std::thread::spawn(move || {
        let saved = std::fs::read(file())
            .ok()
            .and_then(|b| serde_json::from_slice::<(i64, String, String)>(&b).ok())
            .filter(|q| q.0 == today);
        let next = saved.or_else(|| {
            let v = http("zenquotes.io", "/api/today", "", "").ok()?;
            let text = |k: &str| {
                v[0][k]
                    .as_str()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty() && s.len() < 400)
            };
            let q = (today, text("q")?, text("a")?);
            let _ = std::fs::create_dir_all(file().parent().unwrap());
            let _ = std::fs::write(file(), serde_json::to_vec(&q).ok()?);
            Some(q)
        });
        if next.is_some() {
            if let Ok(mut q) = TODAY.lock() {
                *q = next;
            }
            STAMP.fetch_add(1, Relaxed);
        }
        BUSY.store(false, Relaxed);
    });
}
#[cfg(test)]
#[test]
#[ignore = "asks zenquotes.io"]
fn live_quote() {
    let v = http("zenquotes.io", "/api/today", "", "").unwrap();
    assert!(v[0]["q"].as_str().is_some_and(|q| q.len() > 5) && v[0]["a"].is_string());
}
