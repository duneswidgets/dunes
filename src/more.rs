//! What the newer widgets share: their colors, their first look before they are set up, and
//! who answers a click. The widgets themselves live in `faces`, `ledger` and `online`.
use crate::{
    draw::*,
    faces, ledger,
    model::{Entry, Kind, Kind::*, Tile},
    online,
};
use chrono::{DateTime, Local};

/// Widgets that paint both of their shapes themselves.
pub fn mine(k: Kind) -> bool {
    faces::mine(k) || ledger::mine(k) || online::mine(k)
}
/// The words and surfaces of a card.
#[derive(Clone, Copy)]
pub struct Ink {
    pub ink: u32,
    pub soft: u32,
    pub line: u32,
    pub chip: u32,
}
pub const LIGHT: Ink = Ink {
    ink: 0xff1a1e29,
    soft: 0xff737b8c,
    line: 0x14101830,
    chip: 0x0e101830,
};
pub const NIGHT_INK: Ink = Ink {
    ink: 0xfff5f7fc,
    soft: 0xffa0a9bd,
    line: 0x1cffffff,
    chip: 0x16ffffff,
};
/// Over a picture or a strong color.
pub const VIVID: Ink = Ink {
    ink: 0xffffffff,
    soft: 0xc8ffffff,
    line: 0x30ffffff,
    chip: 0x26ffffff,
};
/// A calm surface with a breath of the widget's own color in two corners.
pub fn ground(c: &Canvas, h: f32, tint: u32, dark: bool) -> Ink {
    let (a, b, glow) = if dark {
        (
            mix(0xff272b38, tint, 0.10),
            mix(0xff171a23, tint, 0.05),
            0.2,
        )
    } else {
        (0xffffffff, mix(0xfff4f5fa, tint, 0.09), 0.17)
    };
    c.blend(0., 0., c.card, h, 0., 70., &[(0., a), (1., b)]);
    glaze(c, h, tint, glow);
    if dark {
        NIGHT_INK
    } else {
        LIGHT
    }
}
/// A small colored tile with a symbol, then the name of the widget.
pub fn title(c: &mut Canvas, icon: &str, tint: u32, name: &str, room: f32, k: Ink) {
    badge(c, 14., 14., 24., icon, tint);
    c.label(name, 45., 25.5, room, 14., 1, k.ink);
}
pub fn badge(c: &mut Canvas, x: f32, y: f32, s: f32, icon: &str, tint: u32) {
    let light = mix(tint, 0xffffffff, 0.28);
    c.blend(x, y, s, s, s * 0.32, 60., &[(0., light), (1., tint)]);
    c.icon(icon, x + s / 2., y + s / 2. + 0.3, s * 0.54, 0xffffffff);
}
/// The round button that adds something.
pub fn plus(c: &Canvas, x: f32, y: f32, tint: u32) {
    c.dot(x, y + 1.6, 12.6, fade(tint, 0.28));
    c.dot(x, y, 12.5, tint);
    c.line(x - 5., y, x + 5., y, 1.9, 0xffffffff);
    c.line(x, y - 5., x, y + 5., 1.9, 0xffffffff);
}
/// The card before it knows what to show: one line and one clear button.
pub fn begin(c: &mut Canvas, icon: &str, tint: u32, name: &str, line: &str, button: &str, k: Ink) {
    let mid = c.card / 2.;
    c.glow(mid, 52., 66., fade(tint, 0.34));
    badge(c, mid - 21., 27., 42., icon, tint);
    c.center(name, mid, 88., c.card - 24., 15., 1, k.ink);
    c.center(line, mid, 108., c.card - 18., 12., 0, k.soft);
    let w = (c.measure(button, 13., 1) + 34.).min(c.card - 24.);
    let light = mix(tint, 0xffffffff, 0.16);
    c.blend(
        mid - w / 2.,
        128.,
        w,
        32.,
        16.,
        60.,
        &[(0., light), (1., tint)],
    );
    c.center(button, mid, 143.5, w, 13., 1, 0xffffffff);
}
/// 1234567 as "1,234,567", or "12,34,567" the Indian way.
pub fn grouped(v: f64, places: usize, indian: bool) -> String {
    let v = if v.is_finite() { v } else { 0. };
    let text = format!("{:.places$}", v.abs());
    let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    if v < 0. && text.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push('\u{2212}');
    }
    for (i, ch) in whole.chars().enumerate() {
        let left = whole.len() - i;
        let split = if indian && left > 3 {
            (left - 3) % 2 == 0
        } else {
            left % 3 == 0
        };
        if i > 0 && split {
            out.push(',');
        }
        out.push(ch);
    }
    if !rest.is_empty() {
        out.push('.');
        out.push_str(rest);
    }
    out
}
/// 12.4K, 3.1M. Small numbers stay whole.
pub fn short(v: f64) -> String {
    let (n, unit) = match v.abs() {
        a if a >= 999_500_000. => (v / 1e9, "B"),
        a if a >= 999_500. => (v / 1e6, "M"),
        a if a >= 9_999.5 => (v / 1e3, "K"),
        _ => return grouped(v, 0, false),
    };
    if n.abs() < 99.95 {
        format!("{n:.1}{unit}")
    } else {
        format!("{n:.0}{unit}")
    }
}
/// How long ago, in a word or two.
pub fn ago(secs: i64) -> String {
    match secs.max(0) {
        s if s < 90 => "just now".into(),
        s if s < 5400 => format!("{} min ago", (s + 30) / 60),
        s if s < 129_600 => format!("{} h ago", (s + 1800) / 3600),
        s if s < 86400 * 45 => format!("{} days ago", (s + 43200) / 86400),
        s if s < 86400 * 540 => format!("{} months ago", s / 2_629_800),
        s => format!("{} years ago", (s + 15_000_000) / 31_557_600),
    }
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    match t.kind() {
        k if faces::mine(k) => faces::paint(c, t, now, dark),
        k if ledger::mine(k) => ledger::paint(c, t, now, dark),
        _ => online::paint(c, t, now, dark),
    }
}
/// What a click asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    Nothing,
    /// Open the small window for a line of text. The number says which.
    Ask(u8),
    /// A web page.
    Open(String),
    /// Write the invoice to a file.
    Print,
}
pub fn press(t: &Tile, x: f32, y: f32, now: &DateTime<Local>) -> Press {
    match t.kind() {
        k if ledger::mine(k) => ledger::press(t, x, y, now),
        k if online::mine(k) => online::press(t, x, y),
        _ => Press::Nothing,
    }
}
/// Change what the tile itself holds.
pub fn tap(t: &mut Tile, x: f32, y: f32, now: &DateTime<Local>) {
    match t.kind() {
        k if faces::mine(k) => faces::tap(t),
        k if ledger::mine(k) => ledger::tap(t, x, y, now),
        _ => online::tap(t, x, y),
    }
}
/// What the small window says.
pub struct Ask {
    pub what: u8,
    pub title: &'static str,
    pub line: String,
    pub cue: &'static str,
    pub icon: &'static str,
    pub tint: u32,
    /// What the field starts with.
    pub text: String,
    /// The window stays for another entry.
    pub again: bool,
    pub hidden: bool,
    pub note: String,
}
pub fn ask(t: &Tile, what: u8) -> Ask {
    if ledger::mine(t.kind()) {
        ledger::ask(t, what)
    } else {
        online::ask(t, what)
    }
}
/// Take what was typed. An error keeps the window open and says why.
pub fn answer(t: &mut Tile, what: u8, words: &str, now: &DateTime<Local>) -> Result<(), String> {
    let words: String = words
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let words = words.trim();
    if words.is_empty() {
        return Err("Write something first".into());
    }
    let before = t.clone();
    if ledger::mine(t.kind()) {
        ledger::answer(t, what, words, now)?;
    } else {
        online::answer(t, what, words)?;
    }
    // Nothing that could not be saved may stay.
    if let Err(e) = t.spec.clone().validate() {
        *t = before;
        return Err(e);
    }
    Ok(())
}
pub const MOST: usize = 600;
/// Add to what a widget remembers. The oldest entries make room.
pub fn note(t: &mut Tile, at: i64, n: f64, s: &str) {
    if t.log.len() >= MOST {
        t.log.drain(..=t.log.len() - MOST);
    }
    t.log.push(Entry {
        at,
        n: if n.is_finite() { n } else { 0. },
        s: s.chars().take(60).collect(),
    });
}
/// Something to look at in the gallery.
pub fn sample(t: &mut Tile, now: &DateTime<Local>) {
    let k = t.kind();
    if mine(k) {
        t.file = "sample".into();
    }
    if ledger::mine(k) {
        ledger::sample(t, now);
    } else if online::mine(k) {
        online::sample(t, now);
    }
}
/// A breath of color in two corners, so a white card is not a blank one.
pub fn glaze(c: &Canvas, h: f32, tint: u32, glow: f32) {
    c.glow(c.card - 12., -6., 130., fade(tint, glow));
    c.glow(6., h + 14., 100., fade(tint, glow * 0.6));
}
/// The text of a widget in the form it is kept in, or what is wrong with it.
pub fn check(k: Kind, text: &str) -> Result<String, String> {
    match k {
        Cities => faces::cities(text).map(|_| text.into()),
        k if ledger::mine(k) => ledger::check(k, text).map(|_| text.into()),
        k if online::mine(k) => online::tidy(k, text),
        _ => Ok(text.into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_read_well() {
        assert_eq!(grouped(1234567., 0, false), "1,234,567");
        assert_eq!(grouped(1234567.5, 2, true), "12,34,567.50");
        assert_eq!(grouped(-0.001, 2, false), "0.00");
        assert_eq!(short(9999.), "9,999");
        assert_eq!(short(12440.), "12.4K");
        assert_eq!(short(999_700.), "1.0M");
        assert_eq!(ago(30), "just now");
        assert_eq!(ago(7200), "2 h ago");
    }
}
