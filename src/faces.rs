//! More ways to tell the time, and the rings of the PC. Each clock answers its own question:
//! what time it is in words, elsewhere, or how far the day has come.
use crate::{
    draw::*,
    model::{Kind, Kind::*, Tile},
    more::{ground, Ink},
    sky::{self, Sky},
    vitals,
};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Timelike, Utc, Weekday};
use std::f32::consts::PI;

pub fn mine(k: Kind) -> bool {
    matches!(k, Words | Cities | Dayring | Rings)
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    match t.kind() {
        Words => words(c, t, now),
        Cities => world(c, t, now, dark),
        Dayring => dayring(c, t, now),
        _ => rings(c, t, dark),
    }
}
pub fn tap(t: &mut Tile) {
    match t.kind() {
        Words => t.spec.style = (t.spec.style + 1) % 4,
        Cities | Dayring => t.spec.twelve = !t.spec.twelve,
        _ => (),
    }
}
// --- Time in words -------------------------------------------------------------------

const GRID: [&str; 10] = [
    "ITLISASAMPM",
    "ACQUARTERDC",
    "TWENTYFIVEX",
    "HALFSTENFTO",
    "PASTERUNINE",
    "ONESIXTHREE",
    "FOURFIVETWO",
    "EIGHTELEVEN",
    "SEVENTWELVE",
    "TENSEOCLOCK",
];
/// Row, first letter and length of the words that are lit.
fn lit(h: u32, m: u32) -> Vec<(usize, usize, usize)> {
    const HOURS: [(usize, usize, usize); 12] = [
        (8, 5, 6),
        (5, 0, 3),
        (6, 8, 3),
        (5, 6, 5),
        (6, 0, 4),
        (6, 4, 4),
        (5, 3, 3),
        (8, 0, 5),
        (7, 0, 5),
        (4, 7, 4),
        (9, 0, 3),
        (7, 5, 6),
    ];
    let (to, past) = ((3, 9, 2), (4, 0, 4));
    let (five, ten, quarter) = ((2, 6, 4), (3, 5, 3), (1, 2, 7));
    let (twenty, half) = ((2, 0, 6), (3, 0, 4));
    let step = m / 5;
    let mut v = vec![(0, 0, 2), (0, 3, 2)];
    match step {
        1 | 11 => v.push(five),
        2 | 10 => v.push(ten),
        3 | 9 => v.extend([(1, 0, 1), quarter]),
        4 | 8 => v.push(twenty),
        5 | 7 => v.extend([twenty, five]),
        6 => v.push(half),
        _ => v.push((9, 5, 6)),
    }
    match step {
        1..=6 => v.push(past),
        7..=11 => v.push(to),
        _ => (),
    }
    let h = h + (step > 6) as u32;
    v.push(HOURS[(h % 12) as usize]);
    v
}
fn words(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let w = c.card;
    let (a, b, dim, on) = match t.spec.style {
        1 => (0xfffdfaf3, 0xfff0e8d8, 0x2a5a4630, 0xff3a2a1c),
        2 => (0xffff8a5c, 0xffd93a6a, 0x38ffffff, 0xffffffff),
        3 => (0xff1b8f8a, 0xff0c3f63, 0x34ffffff, 0xffe9fff6),
        _ => (0xff262b45, 0xff0d1020, 0x26c8d4ff, 0xffffffff),
    };
    let on = t.spec.accent(on);
    c.blend(0., 0., w, 180., 0., 60., &[(0., a), (1., b)]);
    if t.spec.style != 1 {
        c.glow(w * 0.24, 6., 130., 0x24ffffff);
    }
    let lit = lit(now.hour(), now.minute());
    // On a rectangle the words keep their shape and the date stands beside them.
    let (dx, dy) = (146. / 11., 14.6);
    for (row, line) in GRID.iter().enumerate() {
        for (col, letter) in line.chars().enumerate() {
            let glows = lit
                .iter()
                .any(|(r, x, n)| *r == row && (*x..x + n).contains(&col));
            let (x, y) = (17. + dx * (col as f32 + 0.5), 20. + dy * row as f32);
            if glows && t.spec.style != 1 {
                c.glow(x, y, 13., fade(on, 0.17));
            }
            let (style, col) = if glows { (1, on) } else { (0, dim) };
            c.center(&letter.to_string(), x, y, 20., 13., style, col);
        }
    }
    // Four dots for the minutes between two phrases.
    for i in 0..4 {
        let x = 90. + (i as f32 - 1.5) * 13.;
        let full = now.minute() % 5 > i;
        c.dot(x, 167., 2.2, if full { on } else { dim });
    }
    if t.spec.span() == 2 {
        let soft = fade(on, 0.62);
        c.rect(190., 30., 1.2, 120., 0.6, dim);
        c.label(&now.format("%-d").to_string(), 208., 74., 156., 74., 1, on);
        c.label(&now.format("%A").to_string(), 212., 124., 156., 17., 1, on);
        c.label(
            &now.format("%B %Y").to_string(),
            212.,
            145.,
            156.,
            13.,
            0,
            soft,
        );
    }
}
// --- Cities --------------------------------------------------------------------------

/// When the clocks change.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rule {
    Never,
    Europe,
    America,
    Australia,
    Zealand,
}
use Rule::*;
const PLACES: [(&str, i32, Rule); 68] = [
    ("Honolulu", -600, Never),
    ("Anchorage", -540, America),
    ("Los Angeles", -480, America),
    ("San Francisco", -480, America),
    ("Seattle", -480, America),
    ("Vancouver", -480, America),
    ("Phoenix", -420, Never),
    ("Denver", -420, America),
    ("Chicago", -360, America),
    ("Dallas", -360, America),
    ("Houston", -360, America),
    ("Mexico City", -360, Never),
    ("New York", -300, America),
    ("Boston", -300, America),
    ("Washington", -300, America),
    ("Miami", -300, America),
    ("Toronto", -300, America),
    ("Montreal", -300, America),
    ("Bogota", -300, Never),
    ("Lima", -300, Never),
    ("Halifax", -240, America),
    ("Sao Paulo", -180, Never),
    ("Rio de Janeiro", -180, Never),
    ("Buenos Aires", -180, Never),
    ("Reykjavik", 0, Never),
    ("London", 0, Europe),
    ("Dublin", 0, Europe),
    ("Lisbon", 0, Europe),
    ("Lagos", 60, Never),
    ("Paris", 60, Europe),
    ("Madrid", 60, Europe),
    ("Barcelona", 60, Europe),
    ("Berlin", 60, Europe),
    ("Munich", 60, Europe),
    ("Amsterdam", 60, Europe),
    ("Brussels", 60, Europe),
    ("Zurich", 60, Europe),
    ("Rome", 60, Europe),
    ("Vienna", 60, Europe),
    ("Prague", 60, Europe),
    ("Warsaw", 60, Europe),
    ("Stockholm", 60, Europe),
    ("Oslo", 60, Europe),
    ("Copenhagen", 60, Europe),
    ("Helsinki", 120, Europe),
    ("Athens", 120, Europe),
    ("Kyiv", 120, Europe),
    ("Johannesburg", 120, Never),
    ("Istanbul", 180, Never),
    ("Moscow", 180, Never),
    ("Nairobi", 180, Never),
    ("Riyadh", 180, Never),
    ("Dubai", 240, Never),
    ("Karachi", 300, Never),
    ("Delhi", 330, Never),
    ("Mumbai", 330, Never),
    ("Bengaluru", 330, Never),
    ("Kolkata", 330, Never),
    ("Kathmandu", 345, Never),
    ("Dhaka", 360, Never),
    ("Bangkok", 420, Never),
    ("Jakarta", 420, Never),
    ("Singapore", 480, Never),
    ("Hong Kong", 480, Never),
    ("Shanghai", 480, Never),
    ("Tokyo", 540, Never),
    ("Sydney", 600, Australia),
    ("Auckland", 720, Zealand),
];
/// The `n`th Sunday of a month, or the last for zero, as days since 1970.
fn sunday(year: i32, month: u32, n: u8) -> i64 {
    let day = if n == 0 {
        let next = if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        };
        let first = NaiveDate::from_ymd_opt(next.0, next.1, 1).unwrap_or_default();
        let last = first - Duration::days(1);
        last - Duration::days(last.weekday().num_days_from_sunday() as i64)
    } else {
        NaiveDate::from_weekday_of_month_opt(year, month, Weekday::Sun, n).unwrap_or_default()
    };
    day.to_epoch_days() as i64
}
/// Minutes east of Greenwich at this moment, summer time included.
fn offset(base: i32, rule: Rule, ts: i64) -> i32 {
    let year = DateTime::<Utc>::from_timestamp(ts, 0).map_or(2026, |d| d.year());
    // A moment given in the standard time of the place.
    let at = |day: i64, minute: i64| day * 86400 + (minute - base as i64) * 60;
    let summer = match rule {
        Never => false,
        Europe => {
            let hour = |day: i64| day * 86400 + 3600;
            (hour(sunday(year, 3, 0))..hour(sunday(year, 10, 0))).contains(&ts)
        }
        America => {
            // Two in the morning of summer time is one in standard time.
            (at(sunday(year, 3, 2), 120)..at(sunday(year, 11, 1), 60)).contains(&ts)
        }
        Australia => !(at(sunday(year, 4, 1), 120)..at(sunday(year, 10, 1), 120)).contains(&ts),
        Zealand => !(at(sunday(year, 4, 1), 120)..at(sunday(year, 9, 0), 120)).contains(&ts),
    };
    base + 60 * summer as i32
}
pub type Place = (&'static str, i32, Rule);
pub fn cities(text: &str) -> Result<Vec<Place>, String> {
    let mut v = vec![];
    for name in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let known = PLACES.iter().find(|p| p.0.eq_ignore_ascii_case(name));
        let known = known.ok_or(format!(
            "Dunes does not know {name}. Try a large city nearby."
        ))?;
        v.push(*known);
    }
    if v.is_empty() || v.len() > 4 {
        return Err("Choose one to four cities, separated by commas.".into());
    }
    Ok(v)
}
fn dial(c: &Canvas, x: f32, y: f32, r: f32, minute: i32, night: bool, accent: u32) {
    let (a, b, ink) = if night {
        (0xff39436b, 0xff131830, 0xffffffff)
    } else {
        (0xffffffff, 0xffe4ecfa, 0xff1b2030)
    };
    c.dot(x, y + 2., r + 0.6, 0x26101a38);
    c.blend(x - r, y - r, r * 2., r * 2., r, 70., &[(0., a), (1., b)]);
    for i in 0..12 {
        let q = i as f32 * PI / 6.;
        let (s, k) = (q.sin(), -q.cos());
        let from = if i % 3 == 0 { 0.76 } else { 0.84 };
        let col = fade(ink, if i % 3 == 0 { 0.75 } else { 0.32 });
        c.line(
            x + s * r * from,
            y + k * r * from,
            x + s * r * 0.9,
            y + k * r * 0.9,
            1.2,
            col,
        );
    }
    let hand = |turn: f32, len: f32, w: f32, col: u32| {
        let q = turn * 2. * PI;
        c.line(x, y, x + q.sin() * r * len, y - q.cos() * r * len, w, col);
    };
    hand(minute as f32 / 720., 0.48, 2.7, ink);
    hand((minute % 60) as f32 / 60., 0.7, 1.9, ink);
    c.dot(x, y, 2.6, accent);
}
fn when(t: &Tile, m: i32) -> String {
    if t.spec.twelve {
        let half = if m < 720 { "am" } else { "pm" };
        format!("{}:{:02} {half}", (m / 60 + 11) % 12 + 1, m % 60)
    } else {
        format!("{:02}:{:02}", m / 60, m % 60)
    }
}
fn world(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let tint = t.spec.accent(0xffff8a3c);
    let k = ground(c, 180., mix(tint, 0xff5b7cff, 0.7), dark);
    let all = cities(&t.spec.text).unwrap_or_default();
    let here = now.offset().local_minus_utc() / 60;
    let ts = now.timestamp();
    let n = all.len().max(1);
    let local = now.date_naive();
    let read = |p: &Place| {
        let off = offset(p.1, p.2, ts);
        let secs = ts + off as i64 * 60;
        let day = secs.div_euclid(86400) - local.to_epoch_days() as i64;
        let m = (secs.rem_euclid(86400) / 60) as i32;
        let day = match day {
            0 => "Today",
            d if d > 0 => "Tomorrow",
            _ => "Yesterday",
        };
        let gap = off - here;
        let far = match (gap / 60, gap.abs() % 60) {
            (0, 0) => "same time".into(),
            (h, 0) => format!("{h:+} h"),
            (_, r) => format!(
                "{}{}:{r:02} h",
                if gap < 0 { '-' } else { '+' },
                gap.abs() / 60
            ),
        };
        (m, day, far, !(360..1110).contains(&m))
    };
    if t.spec.span() == 2 {
        let gap = (c.card - 20.) / n as f32;
        for (i, p) in all.iter().enumerate() {
            let x = 10. + gap * (i as f32 + 0.5);
            let (m, day, far, night) = read(p);
            c.center(p.0, x, 22., gap - 4., 13.5, 1, k.ink);
            dial(c, x, 74., 35., m, night, tint);
            c.center(&when(t, m), x, 126., gap - 4., 17., 1, k.ink);
            c.center(day, x, 145., gap - 4., 11.5, 0, k.soft);
            c.center(&far, x, 160., gap - 4., 11.5, 0, k.soft);
        }
        return;
    }
    let gap = 156. / n as f32;
    for (i, p) in all.iter().enumerate() {
        let y = 12. + gap * (i as f32 + 0.5);
        let (m, day, far, night) = read(p);
        if i > 0 {
            c.line(16., y - gap / 2., 164., y - gap / 2., 0.8, k.line);
        }
        dial(c, 30., y, 13.5, m, night, tint);
        c.label(p.0, 51., y - 7., 66., 13., 1, k.ink);
        let line = if day == "Today" { &far } else { day };
        c.label(line, 51., y + 8., 66., 11., 0, k.soft);
        c.text(&when(t, m), 98., y, 69., 14., 1, k.ink, 2);
    }
}
// --- The whole day on one dial --------------------------------------------------------

fn dayring(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let mut s = Sky::local(now);
    s.secs = 0.;
    let [top, mid, low] = s.colors();
    let deep = 0xff0b1030;
    let stops = [
        (0., mix(top, deep, 0.25)),
        (0.6, mix(mid, deep, 0.2)),
        (1., mix(low, deep, 0.25)),
    ];
    c.blend(0., 0., c.card, 180., 0., 80., &stops);
    if s.night {
        sky::stars(c, c.card, 180., 0.6, 0.);
    }
    let (x, y, r) = (90., 90., 66.);
    let minute = now.hour() as f32 * 60. + now.minute() as f32;
    let turn = |m: f32| m / 4. + 90.;
    // Midnight is at the bottom, noon at the top.
    c.arc(x, y, r, 0., 360., 13., 0x40060a24);
    c.sweep(
        x,
        y,
        r,
        turn(375.),
        (1110. - 375.) / 4.,
        13.,
        0xffffb45e,
        0xffff7f6e,
    );
    for h in 0..24 {
        let q = turn(h as f32 * 60.).to_radians();
        let far = if h % 6 == 0 { 53. } else { 55. };
        let col = if h % 6 == 0 { 0xd0ffffff } else { 0x60ffffff };
        c.line(
            x + q.cos() * far,
            y + q.sin() * far,
            x + q.cos() * 57.,
            y + q.sin() * 57.,
            1.3,
            col,
        );
    }
    let accent = t.spec.accent(0xffffffff);
    let q = turn(minute).to_radians();
    let (px, py) = (x + q.cos() * r, y + q.sin() * r);
    c.line(x + q.cos() * 36., y + q.sin() * 36., px, py, 2.2, accent);
    c.glow(px, py, 24., 0xa0fff0c8);
    if s.night {
        sky::moon(c, px, py, 9.5, sky::moon_phase(now.timestamp()), 1.);
    } else {
        c.dot(px, py, 10., 0xffffffff);
        c.dot(px, py, 7.6, 0xffffc23c);
    }
    let twelve = t.spec.twelve;
    let time = now
        .format(if twelve { "%-I:%M" } else { "%H:%M" })
        .to_string();
    c.cast(&time, 45., 84., 90., 27., 1, WHITE, 1);
    let left = 1440. - minute;
    c.cast(
        &format!("{:.0} h left", (left / 60.).floor()),
        45.,
        107.,
        90.,
        11.5,
        0,
        0xe0ffffff,
        1,
    );
    if t.spec.span() == 1 {
        return;
    }
    c.cast(
        &now.format("%A").to_string(),
        188.,
        46.,
        176.,
        24.,
        1,
        WHITE,
        0,
    );
    c.cast(
        &now.format("%-d %B %Y").to_string(),
        188.,
        70.,
        176.,
        13.,
        0,
        0xe6ffffff,
        0,
    );
    let day = now.ordinal() as f32;
    let year = if now.date_naive().leap_year() {
        366.
    } else {
        365.
    };
    let rows = [
        ("Day", minute / 1440.),
        (
            "Week",
            (now.weekday().num_days_from_monday() as f32 + minute / 1440.) / 7.,
        ),
        ("Year", day / year),
    ];
    for (i, (name, part)) in rows.iter().enumerate() {
        let y = 98. + i as f32 * 25.;
        c.cast(name, 188., y, 60., 12., 1, WHITE, 0);
        c.cast(
            &format!("{:.0}%", part * 100.),
            300.,
            y,
            62.,
            12.,
            1,
            0xe6ffffff,
            2,
        );
        c.rect(188., y + 9., 174., 5., 2.5, 0x3cffffff);
        c.rect(188., y + 9., (174. * part).max(5.), 5., 2.5, WHITE);
    }
}
// --- The PC as rings -------------------------------------------------------------------

fn rings(c: &mut Canvas, t: &Tile, dark: bool) {
    let k: Ink = if dark {
        ground(c, 180., 0xff6d7cff, true)
    } else {
        ground(c, 180., 0xff8d7cff, false)
    };
    let (free, total) = crate::panel::storage();
    let used = if total > 0 {
        1. - free as f32 / total as f32
    } else {
        0.
    };
    let (cpu, ram, battery) = vitals::get(|v| (v.cpu, v.ram, v.battery));
    let mut all = vec![
        ("Processor", cpu / 100., 0xffff4f6d, 0xffff9a62),
        ("Memory", ram / 100., 0xff8a5cff, 0xffd08bff),
        ("Storage", used, 0xff18b6a4, 0xff86f0b4),
    ];
    if let Some(b) = battery {
        all.push(("Battery", b / 100., 0xff2f8bff, 0xff7fd4ff));
    }
    let wide = t.spec.span() == 2;
    let (y, first) = (90., 70.);
    for (i, (_, part, a, b)) in all.iter().enumerate() {
        let r = first - i as f32 * 16.;
        let part = part.clamp(0., 1.);
        c.arc(
            90.,
            y,
            r,
            0.,
            360.,
            12.,
            fade(*a, if dark { 0.2 } else { 0.15 }),
        );
        let sweep = 360. * part;
        c.sweep(90., y, r, -90., sweep.max(1.), 12., *a, *b);
        let end = |deg: f32| {
            let q = (deg - 90.).to_radians();
            (90. + q.cos() * r, y + q.sin() * r)
        };
        let (sx, sy) = end(0.);
        c.dot(sx, sy, 6., *a);
        let (ex, ey) = end(sweep);
        c.dot(ex, ey, 6., *b);
        c.dot(ex, ey, 2.2, 0xffffffff);
    }
    if !wide {
        return;
    }
    let gap = 148. / all.len() as f32;
    for (i, (name, part, a, _)) in all.iter().enumerate() {
        let y = 16. + gap * (i as f32 + 0.5);
        c.rect(188., y - 13., 4., 26., 2., *a);
        c.label(name, 202., y, 100., 13.5, 1, k.soft);
        c.text(
            &format!("{:.0}%", part * 100.),
            268.,
            y,
            95.,
            21.,
            1,
            k.ink,
            2,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    #[test]
    fn the_clock_speaks_english() {
        let say = |h, m| {
            let v = lit(h, m);
            v.iter()
                .map(|(r, x, n)| &GRID[*r][*x..x + n])
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(say(12, 0), "IT IS OCLOCK TWELVE");
        assert_eq!(say(17, 15), "IT IS A QUARTER PAST FIVE");
        assert_eq!(say(17, 36), "IT IS TWENTY FIVE TO SIX");
        assert_eq!(say(23, 58), "IT IS FIVE TO TWELVE");
        assert_eq!(say(8, 30), "IT IS HALF PAST EIGHT");
        let hours: Vec<_> = (1..=12).map(|h| say(h, 0)).collect();
        for (h, name) in [
            "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE", "TEN",
            "ELEVEN", "TWELVE",
        ]
        .iter()
        .enumerate()
        {
            assert!(hours[h].ends_with(name), "{}", hours[h]);
        }
        assert!(GRID.iter().all(|l| l.len() == 11));
    }
    #[test]
    fn summer_time() {
        let at = |y, m, d, h, min| {
            Utc.with_ymd_and_hms(y, m, d, h, min, 0)
                .unwrap()
                .timestamp()
        };
        assert_eq!(offset(0, Europe, at(2026, 3, 29, 0, 59)), 0);
        assert_eq!(offset(0, Europe, at(2026, 3, 29, 1, 0)), 60);
        assert_eq!(offset(60, Europe, at(2026, 10, 25, 1, 0)), 60);
        assert_eq!(offset(-300, America, at(2026, 3, 8, 6, 59)), -300);
        assert_eq!(offset(-300, America, at(2026, 3, 8, 7, 0)), -240);
        assert_eq!(offset(-300, America, at(2026, 11, 1, 5, 59)), -240);
        assert_eq!(offset(-300, America, at(2026, 11, 1, 6, 0)), -300);
        assert_eq!(offset(600, Australia, at(2026, 1, 5, 0, 0)), 660);
        assert_eq!(offset(600, Australia, at(2026, 7, 5, 0, 0)), 600);
        assert_eq!(offset(720, Zealand, at(2026, 12, 5, 0, 0)), 780);
        assert_eq!(offset(330, Never, at(2026, 7, 5, 0, 0)), 330);
    }
    #[test]
    fn only_known_cities() {
        assert_eq!(cities("tokyo, New York").unwrap().len(), 2);
        assert!(cities("Atlantis").is_err() && cities(" , ").is_err());
    }
}
