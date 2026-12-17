//! The page with the accounts. It follows a sign-in live, from the first click to the green
//! check, without anyone pressing a refresh button.
use crate::{
    account::{self, Service, Step},
    draw::*,
    gallery::{mark, Action, Hits, LEFT, TOP},
    inbox,
};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Connect,
    Cancel,
    Leave,
    /// The page of the provider where the app ID is made.
    Console,
    /// Take the ID from a file or the clipboard.
    Take,
    Widgets,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Look {
    Setup,
    Ready,
    Waiting,
    Linked,
    Lapsed,
}
const W: f32 = 480.;
const H: f32 = 306.;
const BAND: f32 = 128.;
pub const CARDS: usize = 4;
/// Whether a WhatsApp widget was told to follow messages.
pub static LISTEN: AtomicBool = AtomicBool::new(false);
struct Card {
    name: &'static str,
    parts: &'static str,
    icons: &'static [(&'static str, [u32; 2])],
    sky: [u32; 2],
}
const MAIL: &str = "\u{E715}";
const DAYS: &str = "\u{E787}";
const VIDEO: &str = "\u{E714}";
const CHAT: &str = "\u{E8BD}";
const PHONE: &str = "\u{E717}";
static ALL: [Card; CARDS] = [
    Card {
        name: "Google",
        parts: "Gmail, Calendar and Meet",
        icons: &[
            (MAIL, [0xffff7b62, 0xffd93a3a]),
            (DAYS, [0xff6ea2ff, 0xff2f66dc]),
            (VIDEO, [0xff4fd08a, 0xff128f55]),
        ],
        sky: [0xffffd9b8, 0xffbcd3ff],
    },
    Card {
        name: "Outlook",
        parts: "Mail, calendar and online meetings",
        icons: &[
            (MAIL, [0xff4aa8f5, 0xff1260bd]),
            (DAYS, [0xff5ac3e8, 0xff1a7fae]),
        ],
        sky: [0xffbfe6fb, 0xffb9c4f6],
    },
    Card {
        name: "Microsoft Teams",
        parts: "Chats and calls, for work or school accounts",
        icons: &[
            (CHAT, [0xff8e90f5, 0xff5054bd]),
            (PHONE, [0xffa98af2, 0xff6a48c4]),
        ],
        sky: [0xffd3cdfb, 0xfff3cbe4],
    },
    Card {
        name: "WhatsApp",
        parts: "Messages, calls and your favorites",
        icons: &[
            (CHAT, [0xff4bd67f, 0xff119b51]),
            (PHONE, [0xff35c3a0, 0xff0c806c]),
        ],
        sky: [0xffc4f2d0, 0xffc5e9f5],
    },
];
pub fn service(i: usize) -> Option<Service> {
    account::SERVICES.get(i).copied()
}
fn look(i: usize) -> (Look, String) {
    let Some(s) = service(i) else {
        let on = LISTEN.load(Relaxed) && inbox::open();
        return match on {
            true => (Look::Linked, "Reads along on this PC only".into()),
            false => (Look::Ready, String::new()),
        };
    };
    match account::step() {
        Step::Waiting(w) if w == s => return (Look::Waiting, String::new()),
        Step::Failed(w, why) if w == s => {
            let known = account::who(s).is_some_and(|w| !w.1);
            return (if known { Look::Linked } else { Look::Ready }, why);
        }
        _ => (),
    }
    match account::who(s) {
        Some((who, false)) => (Look::Linked, who),
        Some((who, true)) => (Look::Lapsed, who),
        None if account::ready(s) => (Look::Ready, String::new()),
        None => (Look::Setup, String::new()),
    }
}
thread_local! {
    /// What each card showed last, and since when.
    static SEEN: RefCell<[(Option<Look>, i64); CARDS]> = const { RefCell::new([(None, 0); CARDS]) };
}
fn since(i: usize, look: Look, ms: i64) -> f32 {
    SEEN.with_borrow_mut(|s| {
        if s[i].0 != Some(look) {
            // What was there when the page opened does not need an entrance.
            let at = if s[i].0.is_some() { ms } else { 0 };
            s[i] = (Some(look), at);
        }
        (ms - s[i].1).min(60_000) as f32
    })
}
fn badge(c: &mut Canvas, (icon, [a, b]): (&str, [u32; 2]), x: f32, y: f32, r: f32) {
    c.shadow(x - r, y - r + 3., r * 2., r * 2., r * 0.62, 8., 0.28);
    c.blend(
        x - r,
        y - r,
        r * 2.,
        r * 2.,
        r * 0.62,
        60.,
        &[(0., a), (1., b)],
    );
    c.icon(icon, x, y, r * 0.86, 0xfffffffe);
}
fn button(
    c: &mut Canvas,
    hits: &mut Hits,
    hover: Option<Action>,
    a: Action,
    [x, y]: [f32; 2],
    label: &str,
    back: Option<[u32; 2]>,
) -> f32 {
    let w = c.measure(label, 13.5, 1) + 36.;
    let hot = hover == Some(a);
    let night = NIGHT.get();
    let ink = match back {
        Some([p, q]) => {
            if hot {
                c.glow(x + w / 2., y + 22., w * 0.6, fade(q, 0.4));
            }
            c.blend(x, y, w, 36., 18., 30., &[(0., p), (1., q)]);
            0xfffffffe
        }
        None => {
            let alpha = if hot { 0.14 } else { 0.07 };
            let col = if night { 0xffffffff } else { 0xff101a38 };
            c.rect(x, y, w, 36., 18., fade(col, alpha));
            if night {
                0xfff3f5fb
            } else {
                0xff1a1e28
            }
        }
    };
    c.center(label, x + w / 2., y + 17.5, w, 13.5, 1, ink);
    hits.push(([x, y, w, 36.], a));
    x + w + 10.
}
/// The first badge of a service, with its name and what it brings.
pub fn emblem(c: &mut Canvas, i: usize, x: f32, y: f32) -> (&'static str, &'static str) {
    badge(c, ALL[i].icons[0], x, y, 22.);
    (ALL[i].name, ALL[i].parts)
}
/// Paint the page. Returns the milliseconds until it wants its next frame.
pub fn paint(c: &mut Canvas, hits: &mut Hits, hover: Option<Action>, ms: i64) -> u32 {
    let mut wait = 1000;
    for i in 0..CARDS {
        let x = LEFT + (i % 2) as f32 * (W + 20.);
        let y = TOP + 4. + (i / 2) as f32 * (H + 20.);
        let (l, note) = look(i);
        let age = since(i, l, ms);
        card(c, hits, hover, i, [x, y], l, &note, age, ms);
        if l == Look::Waiting || age < 1400. {
            wait = 16;
        } else if l == Look::Linked {
            wait = wait.min(50);
        }
    }
    wait
}
fn card(
    c: &mut Canvas,
    hits: &mut Hits,
    hover: Option<Action>,
    i: usize,
    [x, y]: [f32; 2],
    l: Look,
    note: &str,
    age: f32,
    ms: i64,
) {
    let night = NIGHT.get();
    let k = &ALL[i];
    let (ink, sub) = if night {
        (0xfff3f5fb, 0xffa4adc0)
    } else {
        (0xff1a1e28, 0xff5f6776)
    };
    c.shadow(x, y + 5., W, H, 28., 16., if night { 0.4 } else { 0.14 });
    c.rect(x, y, W, H, 28., if night { 0xff1d212d } else { 0xfffdfdff });
    // The scene: Dunes on the left, the service on the right, and the way between them.
    let (bx, by, bw) = (x + 8., y + 8., W - 16.);
    let deep = |v: u32| if night { mix(v, 0xff151a2a, 0.72) } else { v };
    c.blend(
        bx,
        by,
        bw,
        BAND,
        21.,
        20.,
        &[(0., deep(k.sky[0])), (1., deep(k.sky[1]))],
    );
    let cy = by + BAND / 2.;
    let n = k.icons.len() as f32;
    let (from, to) = (bx + 62., bx + bw - 42. - (n - 1.) * 50. - 10.);
    let done = if l == Look::Linked {
        ease_out(age / 700.)
    } else {
        0.
    };
    let way = if night { 0xffffffff } else { 0xff25305a };
    let reach = |k: f32| from + 34. + (to - from - 64.) * k;
    for s in 0..24 {
        let v = s as f32 / 23.;
        let sway = (v * std::f32::consts::PI).sin() * -12.;
        c.dot(reach(v), cy + sway, 1.5, fade(way, 0.22));
        if done > 0. && v <= done {
            c.dot(reach(v), cy + sway, 2.1, 0xff27b373);
        }
    }
    let secs = ms as f32 % 600_000. / 1000.;
    if l == Look::Waiting {
        // Sparks travel there and back while the browser is open.
        for s in 0..3 {
            let v = (secs * 0.45 + s as f32 / 3.).fract();
            let v = if s == 1 { 1. - v } else { v };
            let sway = (v * std::f32::consts::PI).sin() * -12.;
            let col = k.icons[s % k.icons.len()].1[1];
            c.glow(reach(v), cy + sway, 13., fade(col, 0.6));
            c.dot(reach(v), cy + sway, 3.6, 0xffffffff);
        }
        for r in 0..2 {
            let v = (secs * 0.6 + r as f32 * 0.5).fract();
            c.arc(
                from,
                cy,
                26. + 20. * v,
                0.,
                360.,
                1.6,
                fade(way, 0.35 * (1. - v)),
            );
        }
    } else if l == Look::Linked && service(i).is_some() || l == Look::Linked && i == 3 {
        // A slow pulse: data flows on its own.
        let v = (secs * 0.22).fract();
        let sway = (v * std::f32::consts::PI).sin() * -12.;
        c.dot(
            reach(1. - v),
            cy + sway,
            3.,
            fade(0xff27b373, (v * 9.).min((1. - v) * 9.).min(1.)),
        );
    }
    c.shadow(from - 24., cy - 21., 48., 48., 15., 8., 0.25);
    mark(c, from - 24., cy - 24., 48.);
    for (j, b) in k.icons.iter().enumerate() {
        let lift = if l == Look::Waiting {
            (secs * 2.6 + j as f32 * 0.9).sin() * 3.
        } else {
            0.
        };
        // They hop once when the connection stands.
        let t = (age - j as f32 * 90.) / 420.;
        let hop = if l == Look::Linked && (0.0..1.).contains(&t) {
            (t * std::f32::consts::PI).sin() * 10.
        } else {
            0.
        };
        badge(c, *b, to + 12. + j as f32 * 50., cy + lift - hop, 20.);
    }
    if l == Look::Linked {
        let s = ease_out((age - 420.) / 320.);
        let (mx, my) = (reach(0.5), cy - 12.);
        if (420.0..1300.).contains(&age) {
            let t = (age - 420.) / 880.;
            for p in 0..10 {
                let a = p as f32 * 0.628;
                let r = 16. + 34. * ease_out(t);
                let col = k.icons[p % k.icons.len()].1[p % 2];
                c.dot(mx + a.cos() * r, my + a.sin() * r, 3. * (1. - t), col);
            }
        }
        c.dot(mx, my, 15. * s, 0xff27b373);
        if s > 0.5 {
            c.icon("\u{E73E}", mx, my, 14. * s, 0xfffffffe);
        }
    }
    // Words and buttons.
    let (tx, ty) = (x + 28., y + BAND + 36.);
    c.label(k.name, tx, ty, 300., 20., 1, ink);
    let act = |d: Deed| Action::Link(i as u8, d);
    let strong = Some(k.icons[0].1);
    let at = [tx - 2., y + H - 54.];
    let lines = |c: &mut Canvas, all: [&str; 3]| {
        for (n, t) in all.into_iter().enumerate() {
            c.label(t, tx, ty + 25. + n as f32 * 19., W - 54., 13., 0, sub);
        }
    };
    let alarm = |c: &mut Canvas, why: &str| {
        c.label(why, tx, ty + 63., W - 54., 13., 1, 0xffd9483b);
    };
    let pill = |c: &mut Canvas, text: &str, col: u32| {
        let w = c.measure(text, 12., 1) + 30.;
        let right = x + W - 24.;
        c.rect(right - w, ty - 12., w, 24., 12., fade(col, 0.14));
        c.dot(right - w + 12., ty, 3.4, col);
        c.label(text, right - w + 20., ty - 0.5, w, 12., 1, col);
    };
    match l {
        Look::Setup => {
            let steps = if i == 0 {
                [
                    "Once only: make a free ID that belongs to you.",
                    "1.  In Google Cloud, create a client of type Desktop app.",
                    "2.  Download its file and choose it here.",
                ]
            } else {
                [
                    "Once only: make a free ID that belongs to you.",
                    "1.  In Entra, register an app with the address http://localhost.",
                    "2.  Copy its Application (client) ID and paste it here.",
                ]
            };
            lines(c, steps);
            pill(c, "Not set up", 0xffb0762a);
            let (open, take) = if i == 0 {
                ("Open Google Cloud", "Choose file…")
            } else {
                ("Open Microsoft Entra", "Paste ID")
            };
            let next = button(c, hits, hover, act(Deed::Console), at, open, None);
            button(c, hits, hover, act(Deed::Take), [next, at[1]], take, strong);
        }
        Look::Ready if i == 3 => {
            lines(
                c,
                [
                    k.parts,
                    "Uses the WhatsApp on this PC. Dunes sends nothing to a server,",
                    "and you press Send in WhatsApp yourself.",
                ],
            );
            let next = button(
                c,
                hits,
                hover,
                act(Deed::Connect),
                at,
                "Turn on messages",
                strong,
            );
            button(
                c,
                hits,
                hover,
                act(Deed::Widgets),
                [next, at[1]],
                "Add widget",
                None,
            );
        }
        Look::Ready => {
            let second = match i {
                2 => "Reads your chats and sends what you write.",
                _ => "Reads who wrote and the subject, never the text of a mail.",
            };
            let third = if note.is_empty() {
                "You sign in on their page. Dunes never sees a password."
            } else {
                ""
            };
            lines(c, [k.parts, second, third]);
            if !note.is_empty() {
                alarm(c, note);
            }
            let label = format!("Connect {}", if i == 2 { "Teams" } else { k.name });
            let next = button(c, hits, hover, act(Deed::Connect), at, &label, strong);
            button(
                c,
                hits,
                hover,
                act(Deed::Take),
                [next, at[1]],
                "Change ID",
                None,
            );
        }
        Look::Waiting => {
            lines(
                c,
                [
                    "Finish signing in in your browser.",
                    "This card notices by itself when you are done.",
                    "",
                ],
            );
            pill(c, "Waiting for you", 0xffd08a1f);
            button(c, hits, hover, act(Deed::Cancel), at, "Cancel", None);
        }
        Look::Linked => {
            lines(
                c,
                [
                    note,
                    k.parts,
                    "New things appear on your widgets by themselves.",
                ],
            );
            pill(c, "Live", 0xff22a06b);
            let next = button(
                c,
                hits,
                hover,
                act(Deed::Widgets),
                at,
                "Add widgets",
                strong,
            );
            let leave = if i == 3 { "Turn off" } else { "Disconnect" };
            button(c, hits, hover, act(Deed::Leave), [next, at[1]], leave, None);
        }
        Look::Lapsed => {
            lines(
                c,
                [note, "The sign-in ran out. Sign in again to go on.", ""],
            );
            pill(c, "Asleep", 0xffd9483b);
            let next = button(
                c,
                hits,
                hover,
                act(Deed::Connect),
                at,
                "Sign in again",
                strong,
            );
            button(
                c,
                hits,
                hover,
                act(Deed::Leave),
                [next, at[1]],
                "Disconnect",
                None,
            );
        }
    }
}
