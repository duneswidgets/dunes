//! The calendar. Arrows and the wheel walk through the months, the title opens the months of
//! a year and then the years, and a click on a day picks it. Left alone, it returns to today.
use crate::{
    draw::*,
    live,
    model::{Theme, Tile},
    panel::{self, LEFT, RIGHT},
    sky, social,
};
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, TimeZone};

const RED: u32 = 0xffff3b30;
/// After this many milliseconds without a click it shows today again.
const REST: i64 = 300_000;
/// Years a click can reach.
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2199;
const X: f32 = 23.;
const DX: f32 = 22.3;
const TOP: f32 = 68.;
const BACK: f32 = 110.;
const NEXT: f32 = 129.;
const HOME: f32 = 147.;
const HEAD: f32 = 25.;
/// The days of a month, the months of a year, or twelve years.
const MONTHS: u8 = 1;
const ALL: u8 = 2;

struct View {
    face: u8,
    first: NaiveDate,
    pick: NaiveDate,
}
/// The button for dark or white.
fn lamp(t: &Tile) -> f32 {
    t.spec.wide() - 16.
}
fn view(t: &Tile, now: &DateTime<Local>) -> View {
    let today = now.date_naive();
    let first = today.with_day(1).unwrap_or(today);
    if !(0..REST).contains(&(now.timestamp_millis() - t.transition)) {
        return View {
            face: 0,
            first,
            pick: today,
        };
    }
    let pick = t
        .anchor
        .and_then(|d| NaiveDate::from_num_days_from_ce_opt(d as i32));
    View {
        face: t.page.min(ALL),
        first: moved(first, t.count),
        pick: pick.unwrap_or(today),
    }
}
/// `n` months away from `d`, without leaving the years on offer.
fn moved(d: NaiveDate, n: i64) -> NaiveDate {
    let at = d.year() as i64 * 12 + d.month0() as i64 + n.clamp(-6000, 6000);
    let at = at.clamp(*YEARS.start() as i64 * 12, *YEARS.end() as i64 * 12 + 11);
    NaiveDate::from_ymd_opt((at / 12) as i32, (at % 12) as u32 + 1, 1).unwrap_or(d)
}
fn apart(a: NaiveDate, b: NaiveDate) -> i64 {
    (a.year() - b.year()) as i64 * 12 + a.month0() as i64 - b.month0() as i64
}
/// The first day of the week as Windows has it, counted from Sunday.
fn monday() -> u32 {
    use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK};
    thread_local! { static DAY: std::cell::OnceCell<u32> = const { std::cell::OnceCell::new() }; }
    DAY.with(|d| {
        *d.get_or_init(|| {
            let mut s = [0u16; 4];
            let n = unsafe {
                GetLocaleInfoEx(std::ptr::null(), LOCALE_IFIRSTDAYOFWEEK, s.as_mut_ptr(), 4)
            };
            let v = (s[0] as u32).wrapping_sub('0' as u32);
            if n > 0 && v < 7 {
                (v + 1) % 7
            } else {
                0
            }
        })
    })
}
/// The day in the upper left corner, how many weeks show and how far apart they are.
fn grid(first: NaiveDate) -> (NaiveDate, u32, f32) {
    let lead = (first.weekday().num_days_from_sunday() + 7 - monday()) % 7;
    let days = (first + Months::new(1) - first).num_days() as u32;
    let weeks = (lead + days).div_ceil(7);
    let gap = match weeks {
        6 => 18.4,
        5 => 21.8,
        _ => 26.,
    };
    (first - Days::new(lead as u64), weeks, gap)
}
fn decade(y: i32) -> i32 {
    y - y.rem_euclid(12)
}
/// Where one of twelve months or years sits.
fn cell(i: usize) -> (f32, f32) {
    (36. + (i % 3) as f32 * 54., 63. + (i / 3) as f32 * 31.)
}
fn turn(t: &mut Tile, by: i64, now: &DateTime<Local>) {
    let v = view(t, now);
    let step = [1, 12, 144][v.face as usize];
    let first = now.date_naive().with_day(1).unwrap_or_default();
    (t.page, t.count) = (v.face, apart(moved(v.first, by * step), first));
}
/// Forget where it was when nobody touched it for a while.
pub fn settle(t: &mut Tile, ms: i64) {
    if !(0..REST).contains(&(ms - t.transition)) {
        (t.page, t.count, t.anchor, t.from) = (0, 0, None, 0.);
    }
}
/// The wheel walks through time too, one step for each notch.
pub fn wheel(t: &mut Tile, delta: i32) -> bool {
    let now = Local::now();
    settle(t, now.timestamp_millis());
    t.from += delta as f32;
    let steps = (t.from / 120.).trunc();
    if steps == 0. {
        return false;
    }
    t.from -= steps * 120.;
    turn(t, -steps as i64, &now);
    t.transition = now.timestamp_millis();
    t.was = Default::default();
    true
}
pub fn click(t: &mut Tile, x: f32, y: f32, now: &DateTime<Local>) {
    let v = view(t, now);
    let today = now.date_naive();
    let first = today.with_day(1).unwrap_or(today);
    if y < 42. {
        let near = |at: f32| (x - at).abs() < 10.;
        if (x - lamp(t)).abs() < 13. {
            let dark = t.spec.dark(NIGHT.get());
            t.spec.theme = if dark { Theme::Light } else { Theme::Dark };
        } else if near(BACK) {
            turn(t, -1, now);
        } else if near(NEXT) {
            turn(t, 1, now);
        } else if near(HOME) {
            (t.page, t.count, t.anchor) = (0, 0, None);
        } else if x < BACK - 10. {
            t.page = (v.face + 1).min(ALL);
        }
        return;
    }
    if x > 180. {
        return;
    }
    if v.face > 0 {
        let (col, row) = (((x - 9.) / 54.).floor(), ((y - 47.5) / 31.).floor());
        if !(0.0..3.).contains(&col) || !(0.0..4.).contains(&row) {
            return;
        }
        let i = (row * 3. + col) as i32;
        let to = if v.face == ALL {
            NaiveDate::from_ymd_opt(decade(v.first.year()) + i, v.first.month(), 1)
        } else {
            NaiveDate::from_ymd_opt(v.first.year(), i as u32 + 1, 1)
        };
        if let Some(to) = to.filter(|d| YEARS.contains(&d.year())) {
            t.count = apart(to, first);
            t.page = v.face - 1;
        }
        return;
    }
    let (start, weeks, gap) = grid(v.first);
    let col = ((x - X + DX / 2.) / DX).floor();
    let row = ((y - TOP + gap / 2.) / gap).floor();
    if (0.0..7.).contains(&col) && (0.0..weeks as f32).contains(&row) {
        let d = start + Days::new((row * 7. + col) as u64);
        t.anchor = Some(d.num_days_from_ce() as i64);
        t.count = apart(d, first);
    }
}
struct Look {
    ink: u32,
    soft: u32,
    faint: u32,
    red: u32,
    edge: u32,
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let red = t.spec.accent(RED);
    let (top, low, k) = if dark {
        let k = Look {
            ink: 0xfff5f6fa,
            soft: 0xff8e93a1,
            faint: 0xff4a4e5b,
            red,
            edge: 0x18ffffff,
        };
        (0xff24262d, 0xff15161b, k)
    } else {
        let k = Look {
            ink: 0xff17191f,
            soft: 0xff8d93a0,
            faint: 0xffc9cdd6,
            red,
            edge: 0x14101a38,
        };
        (0xffffffff, 0xfff6f7fa, k)
    };
    c.blend(0., 0., c.card, 180., 0., 90., &[(0., top), (1., low)]);
    crate::more::glaze(c, 180., red, if dark { 0.16 } else { 0.11 });
    let v = view(t, now);
    let today = now.date_naive();
    let away = v.first != today.with_day(1).unwrap_or(today) || v.pick != today || v.face > 0;
    title(c, &v, &k);
    for (x, icon) in [(BACK, "\u{E76B}"), (NEXT, "\u{E76C}")] {
        c.icon(icon, x, HEAD, 9.5, k.soft);
    }
    if away {
        // The way back wears today's number.
        c.dot(HOME, HEAD, 7.8, k.red);
        let n = today.day().to_string();
        c.center(&n, HOME, HEAD - 0.5, 18., 8.5, 1, 0xffffffff);
    }
    let icon = if dark { "\u{E706}" } else { "\u{E708}" };
    c.icon(
        icon,
        lamp(t),
        HEAD,
        12.5,
        if dark { 0xffffd27a } else { k.soft },
    );
    match v.face {
        0 => days(c, t, &v, today, now, &k),
        MONTHS => {
            for i in 0..12 {
                let d = NaiveDate::from_ymd_opt(2000, i as u32 + 1, 1).unwrap_or(today);
                let here = v.first.year() == today.year() && i == today.month0() as usize;
                twelfth(
                    c,
                    i,
                    &d.format("%b").to_string(),
                    here,
                    i == v.first.month0() as usize,
                    &k,
                );
            }
        }
        _ => {
            let from = decade(v.first.year());
            for i in 0..12 {
                let y = from + i as i32;
                if YEARS.contains(&y) {
                    twelfth(
                        c,
                        i,
                        &y.to_string(),
                        y == today.year(),
                        y == v.first.year(),
                        &k,
                    );
                }
            }
        }
    }
    if c.card > 180. {
        c.line(184., 18., 184., 162., 0.8, k.edge);
        agenda(c, t, &v, now, &k);
    }
}
fn title(c: &mut Canvas, v: &View, k: &Look) {
    let room = BACK - 26.;
    let year = v.first.year().to_string();
    let (strong, light) = match v.face {
        0 => {
            let full = v.first.format("%B").to_string();
            let long = c.measure(&full, 15.5, 1) + c.measure(&year, 12., 0) + 5.;
            let name = if long > room { &full[..3] } else { &full };
            (name.to_string(), year)
        }
        MONTHS => (year, String::new()),
        _ => {
            let from = decade(v.first.year());
            (format!("{from} – {}", from + 11), String::new())
        }
    };
    let size = if v.face == ALL { 13.5 } else { 15.5 };
    c.label(&strong, 14., HEAD, room + 4., size, 1, k.ink);
    if !light.is_empty() {
        let w = c.measure(&strong, size, 1);
        c.label(&light, 19. + w, HEAD + 1.2, 40., 12., 0, k.soft);
    }
}
fn twelfth(c: &mut Canvas, i: usize, text: &str, here: bool, on: bool, k: &Look) {
    let (x, y) = cell(i);
    if here {
        c.rect(x - 22., y - 12., 44., 24., 12., k.red);
    } else if on {
        c.rect(x - 22., y - 12., 44., 24., 12., fade(k.ink, 0.1));
    }
    let col = if here { 0xffffffff } else { k.ink };
    c.center(text, x, y - 0.5, 48., 12.5, 1, col);
}
fn days(c: &mut Canvas, t: &Tile, v: &View, today: NaiveDate, now: &DateTime<Local>, k: &Look) {
    for i in 0..7 {
        let n = (i + monday()) % 7;
        let name = ["S", "M", "T", "W", "T", "F", "S"][n as usize];
        c.center(name, X + i as f32 * DX, 48., 21., 9.5, 1, k.soft);
    }
    let (start, weeks, gap) = grid(v.first);
    let last = start + Days::new(weeks as u64 * 7);
    let plans = social::plans(t, now.timestamp());
    let busy = |d: NaiveDate| plans.iter().any(|e| e.0 <= d && d <= e.1);
    let fresh = live::since(t, now, 320.);
    let r = (gap / 2.).min(10.4);
    for n in 0..(last - start).num_days() {
        let d = start + Days::new(n as u64);
        let (x, y) = (X + (n % 7) as f32 * DX, TOP + (n / 7) as f32 * gap);
        let inside = d.month() == v.first.month();
        let here = d == today;
        if here {
            c.glow(x, y + 1.5, r * 1.6, fade(k.red, 0.35));
            c.dot(x, y, r, k.red);
        }
        if d == v.pick && !here {
            // The picked day opens like a drop on water.
            c.dot(x, y, r * (0.6 + 0.4 * fresh), fade(k.ink, 0.12));
            c.arc(x, y, r - 0.6, 0., 360., 1.3, fade(k.ink, 0.75));
        }
        let end = matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun);
        let col = if here {
            0xffffffff
        } else if !inside {
            k.faint
        } else if end {
            k.soft
        } else {
            k.ink
        };
        c.center(&d.day().to_string(), x, y - 0.5, 22., 12., 1, col);
        if busy(d) {
            let col = if here { 0xd0ffffff } else { fade(k.red, 0.85) };
            c.dot(x, y + r - 2.6, 1.2, col);
        }
    }
}
/// The right half: the picked day and what is in it.
fn agenda(c: &mut Canvas, t: &Tile, v: &View, now: &DateTime<Local>, k: &Look) {
    let (d, today) = (v.pick, now.date_naive());
    let w = RIGHT - LEFT;
    c.label(
        &d.format("%A").to_string(),
        LEFT,
        HEAD,
        130.,
        13.5,
        1,
        k.red,
    );
    let n = d.day().to_string();
    c.label(&n, LEFT - 2., 61., 80., 43., 1, k.ink);
    let x = LEFT + c.measure(&n, 43., 1) + 8.;
    let month = d.format("%B %Y").to_string();
    c.label(&month, x, 54., RIGHT + 6. - x, 12.5, 1, k.ink);
    let gap = (d - today).num_days();
    let far = match gap {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        2.. => format!("In {gap} days"),
        _ => format!("{} days ago", -gap),
    };
    c.label(&far, x, 71., RIGHT + 6. - x, 12., 0, k.soft);
    let plans = social::plans(t, now.timestamp());
    let all: Vec<_> = plans.iter().filter(|e| e.0 <= d && d <= e.1).collect();
    if !all.is_empty() {
        for (i, (_, _, e)) in all.iter().take(3).enumerate() {
            let y = 101. + i as f32 * 27.;
            c.rect(LEFT - 4., y - 11.5, w + 8., 23., 8., fade(e.color, 0.13));
            c.rect(LEFT + 1., y - 6., 2.8, 12., 1.4, e.color);
            let when = if e.all_day || e.start.date_naive() != d {
                "All day".into()
            } else {
                e.start.format("%H:%M").to_string()
            };
            let room = c.measure(&when, 11., 0);
            c.label(&e.title, LEFT + 10., y - 0.5, w - room - 12., 12., 1, k.ink);
            c.text(&when, LEFT, y - 0.5, w - 2., 11., 0, k.soft, 2);
        }
        if all.len() > 3 {
            let more = format!("+{}", all.len() - 3);
            c.text(&more, LEFT, HEAD + 0.5, w - 22., 11., 1, k.soft, 2);
        }
        return;
    }
    let noon = d
        .and_hms_opt(12, 0, 0)
        .and_then(|n| Local.from_local_datetime(&n).earliest());
    let phase = sky::moon_phase(noon.map_or(now.timestamp(), |n| n.timestamp()));
    let all = [
        ("Week", d.format("%V").to_string()),
        ("Day of the year", d.ordinal().to_string()),
        ("Moon", sky::phase_name(phase).to_string()),
    ];
    panel::rows(
        c,
        panel::Ink {
            ink: k.ink,
            soft: k.soft,
            cast: false,
        },
        103.,
        25.,
        &all,
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Form, Kind, Spec};
    #[test]
    fn walks_through_time() {
        let now = Local.with_ymd_and_hms(2026, 12, 17, 12, 0, 0).unwrap();
        for form in [Form::Square, Form::Rectangle] {
            let mut t = Tile::new(Spec::template(Kind::Calendar).shaped(form), false);
            t.transition = now.timestamp_millis();
            click(&mut t, NEXT, HEAD, &now);
            assert_eq!(
                view(&t, &now).first,
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
            );
            // A day in the second week, then the months and the years.
            let (start, _, gap) = grid(view(&t, &now).first);
            click(&mut t, X + DX * 2., TOP + gap, &now);
            assert_eq!(view(&t, &now).pick, start + Days::new(9));
            click(&mut t, 30., HEAD, &now);
            click(&mut t, 30., HEAD, &now);
            assert_eq!(view(&t, &now).face, ALL);
            let (x, y) = cell(3);
            click(&mut t, x, y, &now);
            assert_eq!(
                (view(&t, &now).face, view(&t, &now).first.year()),
                (MONTHS, 2019)
            );
            let (x, y) = cell(1);
            click(&mut t, x, y, &now);
            assert_eq!(
                view(&t, &now).first,
                NaiveDate::from_ymd_opt(2019, 2, 1).unwrap()
            );
            // The edges of what it offers hold, and the red button leads home.
            for _ in 0..3000 {
                click(&mut t, BACK, HEAD, &now);
            }
            assert_eq!(view(&t, &now).first.year(), 1900);
            click(&mut t, HOME, HEAD, &now);
            assert_eq!(view(&t, &now).pick, now.date_naive());
            let dark = t.spec.dark(false);
            let at = lamp(&t);
            click(&mut t, at, HEAD, &now);
            assert_ne!(t.spec.dark(false), dark);
            let late = now + chrono::Duration::milliseconds(REST + 1);
            click(&mut t, NEXT, HEAD, &now);
            assert_eq!(
                view(&t, &late).first,
                NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
            );
        }
    }
}
