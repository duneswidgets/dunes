//! The right half of a rectangle. A widget that was drawn as a square keeps its picture on
//! the left, and here it says more.
use crate::{
    draw::*,
    live,
    model::{Kind::*, Motion, Tile},
    sky, vitals, weather,
};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Timelike};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
};

pub const LEFT: f32 = 198.;
pub const RIGHT: f32 = 362.;
const WIDE: f32 = RIGHT - LEFT;
/// Colors of the words, and whether they need a shadow to stand out from a picture.
#[derive(Clone, Copy)]
pub struct Ink {
    pub ink: u32,
    pub soft: u32,
    pub cast: bool,
}
const NIGHTLY: Ink = Ink {
    ink: WHITE,
    soft: 0xb4ffffff,
    cast: false,
};
const OVER: Ink = Ink {
    ink: WHITE,
    soft: 0xe0ffffff,
    cast: true,
};
pub fn on(dark: bool) -> Ink {
    if dark {
        Ink {
            ink: 0xfff4f6fc,
            soft: 0xff98a1b5,
            cast: false,
        }
    } else {
        Ink {
            ink: 0xff1b1f29,
            soft: 0xff737b8a,
            cast: false,
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn write(
    c: &mut Canvas,
    k: Ink,
    s: &str,
    x: f32,
    y: f32,
    w: f32,
    size: f32,
    bold: u8,
    col: u32,
    al: i32,
) {
    if k.cast {
        c.cast(s, x, y, w, size, bold, col, al)
    } else {
        c.text(s, x, y, w, size, bold, col, al)
    }
}
/// A heading with a short line of what it is about.
pub fn head(c: &mut Canvas, k: Ink, title: &str, line: &str) {
    write(c, k, title, LEFT, 27., WIDE, 17., 1, k.ink, 0);
    write(c, k, line, LEFT, 46., WIDE, 12., 0, k.soft, 0);
}
/// Names on the left, values on the right, with hairlines between.
pub fn rows(c: &mut Canvas, k: Ink, y: f32, gap: f32, all: &[(&str, String)]) {
    for (i, (name, value)) in all.iter().enumerate() {
        let y = y + i as f32 * gap;
        if i > 0 {
            c.line(
                LEFT,
                y - gap / 2.,
                RIGHT,
                y - gap / 2.,
                0.8,
                fade(k.ink, 0.1),
            );
        }
        let room = c.measure(value, 13., 1).min(WIDE);
        write(c, k, name, LEFT, y, WIDE - room - 4., 12.5, 0, k.soft, 0);
        write(c, k, value, LEFT, y, WIDE + 1., 13., 1, k.ink, 2);
    }
}
fn bar(c: &mut Canvas, k: Ink, y: f32, name: &str, part: f32, col: u32) {
    write(c, k, name, LEFT, y, WIDE, 12., 1, k.ink, 0);
    let value = format!("{:.0}%", part * 100.);
    write(c, k, &value, LEFT, y, WIDE + 1., 12., 1, k.soft, 2);
    c.rect(LEFT, y + 10., WIDE, 6., 3., fade(k.ink, 0.12));
    c.rect(LEFT, y + 10., (WIDE * part).clamp(6., WIDE), 6., 3., col);
}
/// A darker sheet of glass, so words can be read in front of any scene.
fn glass(c: &Canvas) {
    let (x, w) = (LEFT - 12., WIDE + 22.);
    c.rect(x, 12., w, 156., 20., 0x3a0a1430);
    let st = c.save(x, 12., 1.);
    c.rim(w, 156., 20., 0x50ffffff, 0x14ffffff);
    c.restore(st);
}
fn hm(t: &Tile, now: &DateTime<Local>) -> String {
    let f = if t.spec.twelve { "%-I:%M" } else { "%H:%M" };
    now.format(f).to_string()
}
pub fn minutes(t: &Tile, m: f32) -> String {
    let m = (m as i32).rem_euclid(1440);
    if t.spec.twelve {
        let half = if m < 720 { "am" } else { "pm" };
        format!("{}:{:02} {half}", (m / 60 + 11) % 12 + 1, m % 60)
    } else {
        format!("{:02}:{:02}", m / 60, m % 60)
    }
}
/// Time and date in the corner of a scene, with one line of its own.
fn corner(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, line: &str) {
    c.cast(&hm(t, now), 190., 112., 173., 42., 1, WHITE, 2);
    let day = now.format("%A, %-d %B").to_string();
    c.cast(&day, 170., 140., 192., 13., 1, WHITE, 2);
    c.cast(line, 170., 158., 192., 12., 0, 0xe0ffffff, 2);
}
fn gb(v: u64) -> String {
    let g = v as f64 / 1073741824.;
    if g >= 1000. {
        format!("{:.1} TB", g / 1024.)
    } else {
        format!("{g:.0} GB")
    }
}
/// Letter, size and free space of the drives in this PC.
fn drives() -> Vec<(char, u64, u64)> {
    if cfg!(test) {
        // Pictures of the tests never tell about a real PC.
        return vec![('C', 512 << 30, 171 << 30), ('D', 1024 << 30, 640 << 30)];
    }
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(i, _)| mask >> i & 1 == 1)
        .filter_map(|(_, l)| unsafe {
            let root = wide(&format!("{l}:\\"));
            if GetDriveTypeW(root.as_ptr()) != FIXED {
                return None;
            }
            let (mut total, mut free) = (0, 0);
            let none = std::ptr::null_mut();
            let ok = GetDiskFreeSpaceExW(root.as_ptr(), none, &mut total, &mut free) != 0;
            (ok && total > 0).then_some((l, total, free))
        })
        .collect()
}
/// Free and total bytes of the drive Windows is on.
pub fn storage() -> (u64, u64) {
    drives()
        .into_iter()
        .find(|d| d.0 == 'C')
        .map_or((0, 0), |d| (d.2, d.1))
}
const PRESETS: [u32; 4] = [5, 15, 25, 45];

fn chip(c: &mut Canvas, i: usize, n: usize, y: f32, text: &str, back: u32, ink: u32) {
    let w = (WIDE - 6. * (n - 1) as f32) / n as f32;
    let x = LEFT + i as f32 * (w + 6.);
    c.rect(x, y, w, 30., 15., back);
    c.center(text, x + w / 2., y + 14.5, w, 12.5, 1, ink);
}
/// Which of `n` chips in the row at `y` is under the pointer.
fn chip_at(n: usize, y: f32, (px, py): (f32, f32)) -> Option<usize> {
    let w = (WIDE + 6.) / n as f32;
    let i = ((px - LEFT) / w).floor();
    ((y - 4.0..y + 34.).contains(&py) && (0.0..n as f32).contains(&i)).then_some(i as usize)
}
fn clock(v: i64) -> String {
    if v >= 3600 {
        format!("{}:{:02}:{:02}", v / 3600, v % 3600 / 60, v % 60)
    } else {
        format!("{:02}:{:02}", v / 60, v % 60)
    }
}
/// Lap times live in the slots: how many there are, then the latest few.
const LAPS: usize = 4;
/// A click on the right half. `false` leaves it to the widget itself.
pub fn click(t: &mut Tile, x: f32, y: f32, now: &DateTime<Local>) -> bool {
    if !t.roomy() || x < 180. {
        return false;
    }
    let secs = now.timestamp();
    match t.kind() {
        // Scenes react wherever they are touched.
        Aquarium | Aurora | Lava | Photos | Sun | Wind | Custom | Reminders | Calendar
        | Digital => return t.kind() == Custom && !crate::studio::roams(&t.spec),
        Orbit => {
            if t.page == 0 {
                let row = ((y - 37.) / 18.).floor();
                if (0.0..7.).contains(&row) {
                    t.page = crate::orbit::listed(row as usize) as u8 + 1;
                }
            } else {
                t.page = 0;
            }
        }
        Timer => {
            if let Some(i) = chip_at(4, 124., (x, y)) {
                t.spec.minutes = PRESETS[i];
                t.reset();
            }
        }
        Stopwatch => match chip_at(2, 124., (x, y)) {
            Some(0) if t.anchor.is_some() => {
                let mut v = t.slots.get();
                v.copy_within(1..LAPS, 2);
                v[1] = t.seconds(secs) as f64;
                v[0] += 1.;
                t.slots.set(v);
            }
            Some(1) => {
                t.reset();
                t.slots.set([0.; 32]);
            }
            _ => (),
        },
        Counter => {
            if let Some(i) = chip_at(3, 124., (x, y)) {
                let step = t.spec.text.parse::<i64>().unwrap_or(1).max(1);
                t.from = t.count as f32;
                t.count = (t.count + step * [-10, 5, 10][i]).clamp(0, 999999);
            }
        }
        Breathe | CpuDog | Uptime | Disk | Moon | Clock => return false,
        _ => (),
    }
    true
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let s = &t.spec;
    let k = on(dark);
    let date = now.date_naive();
    let (rise, set) = sky::SUN.get();
    match t.kind() {
        Clock => {
            let accent = s.accent(ORANGE);
            let day = now.format("%A").to_string();
            c.label(&day, LEFT, 28., WIDE, 14., 1, accent);
            c.label(
                &now.format("%-d %B").to_string(),
                LEFT,
                52.,
                WIDE,
                22.,
                1,
                k.ink,
            );
            let week = now.format("Week %V").to_string();
            let all = [
                ("Sunrise", minutes(t, rise)),
                ("Sunset", minutes(t, set)),
                (&week, format!("Day {}", now.ordinal())),
            ];
            rows(c, k, 89., 29., &all);
        }
        Digital => {
            glass(c);
            let left = (1440 - now.num_seconds_from_midnight() as i32 / 60).max(0);
            head(
                c,
                OVER,
                &now.format("%A").to_string(),
                &now.format("%-d %B %Y").to_string(),
            );
            let all = [
                ("Sunrise", minutes(t, rise)),
                ("Sunset", minutes(t, set)),
                ("Week", now.format("%V").to_string()),
                ("Left today", format!("{}h {:02}m", left / 60, left % 60)),
            ];
            rows(c, OVER, 75., 25., &all);
        }
        Battery => vitals::get(|v| {
            let state = if v.battery.is_none() {
                "No battery"
            } else if v.charging {
                "Charging"
            } else if v.plugged {
                "Not charging"
            } else {
                "In use"
            };
            let left = v.left.filter(|_| !v.plugged);
            let all = [
                (
                    "Power",
                    if v.plugged || v.battery.is_none() {
                        "Mains"
                    } else {
                        "Battery"
                    }
                    .into(),
                ),
                ("State", state.to_string()),
                (
                    "Time left",
                    left.map_or("—".into(), |n| {
                        format!("{}h {:02}m", n / 3600, n % 3600 / 60)
                    }),
                ),
                (
                    "Until",
                    left.map_or("—".into(), |n| {
                        hm(t, &(*now + Duration::seconds(n as i64)))
                    }),
                ),
            ];
            // The level behind these words moves, so they get a calm sheet.
            let sheet = if dark { 0x66101820 } else { 0xa6ffffff };
            c.rect(LEFT - 12., 14., WIDE + 22., 152., 20., sheet);
            let k = Ink {
                soft: fade(k.ink, 0.66),
                ..k
            };
            rows(c, k, 39., 34., &all);
        }),
        Memory => vitals::get(|v| {
            let col = s.accent(0xff4b7bff);
            head(c, k, "Last minute", "How full the memory was");
            live::trace(c, &v.ram_log, 100., LEFT, WIDE, 106., 46., 1., col);
            let all = [
                (
                    "Free",
                    format!("{:.1} GB", (v.ram_total - v.ram_used).max(0.)),
                ),
                ("Processor", format!("{:.0}%", v.cpu)),
            ];
            rows(c, k, 130., 25., &all);
        }),
        Cpu => vitals::get(|v| {
            let peak = v.cpu_log.iter().fold(0f32, |a, b| a.max(*b));
            let mean = v.cpu_log.iter().sum::<f32>() / v.cpu_log.len().max(1) as f32;
            let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
            head(c, NIGHTLY, "Last minute", "What kept the PC busy");
            let all = [
                ("Highest", format!("{peak:.0}%")),
                ("Average", format!("{:.0}%", mean.max(0.))),
                ("Memory", format!("{:.0}%", v.ram)),
                ("Threads", cores.to_string()),
            ];
            rows(c, NIGHTLY, 77., 25., &all);
        }),
        CpuDog => {
            glass(c);
            vitals::get(|v| {
                head(c, OVER, "Processor", "Over the last minute");
                live::trace(c, &v.cpu_log, 100., LEFT, WIDE, 106., 44., 1., 0xfffff1c4);
                let all = [
                    ("Now", format!("{:.0}%", t.load)),
                    ("Memory", format!("{:.0}%", v.ram)),
                ];
                rows(c, OVER, 128., 24., &all);
            });
        }
        Disk => {
            let all = drives();
            head(
                c,
                NIGHTLY,
                "This PC",
                &match all.len() {
                    1 => "One drive".into(),
                    n => format!("{n} drives"),
                },
            );
            for (i, (l, total, free)) in all.iter().take(3).enumerate() {
                let y = 76. + i as f32 * 33.;
                let used = 1. - *free as f32 / *total as f32;
                let hue = mix(s.accent(0xff5ea2ff), 0xffff5d6c, smooth(0.8, 0.97, used));
                c.label(&format!("{l}:"), LEFT, y, 40., 12., 1, WHITE);
                let room = format!("{} free of {}", gb(*free), gb(*total));
                c.text(&room, LEFT + 20., y, WIDE - 19., 11.5, 0, NIGHTLY.soft, 2);
                c.rect(LEFT, y + 10., WIDE, 6., 3., 0x20ffffff);
                c.rect(LEFT, y + 10., (WIDE * used).max(6.), 6., 3., hue);
            }
        }
        Uptime => {
            let ms = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
            let from = *now - Duration::milliseconds(ms.min(1 << 50) as i64);
            let calm = if ms > 14 * 86_400_000 {
                "A restart would do it good"
            } else {
                "All is well up here"
            };
            head(c, NIGHTLY, "Since the last start", calm);
            let all = vitals::get(|v| {
                [
                    ("Started", from.format("%a %-d %b").to_string()),
                    ("At", hm(t, &from)),
                    ("Processor", format!("{:.0}%", v.cpu)),
                    ("Memory", format!("{:.0}%", v.ram)),
                ]
            });
            rows(c, NIGHTLY, 77., 25., &all);
        }
        Network => vitals::get(|v| {
            let peak = |l: &std::collections::VecDeque<f32>| {
                let (n, unit) = vitals::rate(l.iter().fold(0f32, |a, b| a.max(*b)) as f64);
                format!("{n} {unit}")
            };
            for (i, (name, value)) in [
                ("Peak down", peak(&v.down_log)),
                ("Peak up", peak(&v.up_log)),
            ]
            .into_iter()
            .enumerate()
            {
                let x = LEFT + 4. + i as f32 * 86.;
                c.label(name, x, 24., 80., 11., 1, 0xffa9b8d8);
                c.label(&value, x - 1., 45., 84., 14.5, 1, WHITE);
            }
        }),
        Year => {
            let accent = s.accent(0xffff8a5c);
            let first = date.with_day(1).unwrap_or(date);
            let next = first
                .checked_add_months(chrono::Months::new(1))
                .unwrap_or(date);
            let part = (now.day0() as f32 + now.num_seconds_from_midnight() as f32 / 86400.)
                / (next - first).num_days().max(1) as f32;
            head(
                c,
                NIGHTLY,
                &now.format("%A").to_string(),
                &now.format("%-d %B").to_string(),
            );
            bar(c, NIGHTLY, 73., &now.format("%B").to_string(), part, accent);
            let all = [
                ("Week", now.format("%V").to_string()),
                ("Quarter", (now.month0() / 3 + 1).to_string()),
                ("Day", now.ordinal().to_string()),
            ];
            rows(c, NIGHTLY, 109., 24., &all);
        }
        Progress => {
            glass(c);
            let day = now.num_seconds_from_midnight() as f32 / 86400.;
            let week = (now.weekday().num_days_from_monday() as f32 + day) / 7.;
            let first = date.with_day(1).unwrap_or(date);
            let next = first
                .checked_add_months(chrono::Months::new(1))
                .unwrap_or(date);
            let month = (now.day0() as f32 + day) / (next - first).num_days().max(1) as f32;
            let days = NaiveDate::from_ymd_opt(now.year(), 12, 31).map_or(365, |d| d.ordinal());
            let year = (now.ordinal0() as f32 + day) / days as f32;
            let col = s.accent(0xffffd98a);
            for (i, (name, v)) in [
                ("Today", day),
                ("This week", week),
                ("This month", month),
                ("This year", year),
            ]
            .into_iter()
            .enumerate()
            {
                bar(c, OVER, 33. + i as f32 * 35., name, v, col);
            }
        }
        Countdown => {
            let d = NaiveDate::parse_from_str(&s.text, "%Y-%m-%d").unwrap_or(date);
            let gone = d < date;
            let total = if gone {
                now.naive_local() - d.and_time(Default::default())
            } else {
                d.and_time(Default::default()) - now.naive_local()
            };
            let mins = total.num_minutes().max(0);
            let cells = [
                ((mins / 10080).to_string(), "weeks"),
                ((mins / 1440 % 7).to_string(), "days"),
                ((mins / 60 % 24).to_string(), "hours"),
                ((mins % 60).to_string(), "minutes"),
            ];
            for (i, (v, name)) in cells.iter().enumerate() {
                let (x, y) = (LEFT - 4. + (i % 2) as f32 * 86., 14. + (i / 2) as f32 * 78.);
                c.rect(x, y, 82., 74., 18., 0x26ffffff);
                c.center(v, x + 41., y + 31., 78., 28., 1, WHITE);
                c.center(name, x + 41., y + 57., 78., 11.5, 0, 0xd0ffffff);
            }
        }
        Timer => {
            let col = s.accent(0xffffac31);
            let left = t.seconds(now.timestamp());
            let run = t.anchor.is_some();
            let end = *now + Duration::seconds(left.min(40_000_000));
            head(
                c,
                NIGHTLY,
                if run {
                    "Running"
                } else if left == 0 {
                    "Time is up"
                } else {
                    "Ready"
                },
                &format!("{} minutes in all", s.minutes),
            );
            let all = [
                (if run { "Ends at" } else { "Would end at" }, hm(t, &end)),
                ("Gone", clock((s.minutes as i64 * 60 - left).max(0))),
            ];
            rows(c, NIGHTLY, 76., 26., &all);
            for (i, m) in PRESETS.into_iter().enumerate() {
                let on = m == s.minutes;
                let (back, ink) = if on {
                    (col, 0xff1a1a20)
                } else {
                    (0x22ffffff, WHITE)
                };
                chip(c, i, 4, 124., &m.to_string(), back, ink);
            }
        }
        Stopwatch => {
            let col = s.accent(0xff8f9bff);
            let v = t.slots.get();
            let n = v[0].clamp(0., 1e6) as usize;
            if n == 0 {
                head(c, NIGHTLY, "Laps", "Tap Lap while it runs");
            } else {
                head(c, NIGHTLY, "Laps", &format!("{n} so far"));
                let all: Vec<_> = (0..n.min(LAPS - 1))
                    .map(|i| {
                        (
                            format!("Lap {}", n - i),
                            clock(v[1 + i].clamp(0., 1e9) as i64),
                        )
                    })
                    .collect();
                let all: Vec<_> = all.iter().map(|(a, b)| (a.as_str(), b.clone())).collect();
                rows(c, NIGHTLY, 68., 19., &all);
            }
            let run = t.anchor.is_some();
            let (back, ink) = if run {
                (col, 0xff1a1a20)
            } else {
                (0x22ffffff, 0x90ffffff)
            };
            chip(c, 0, 2, 124., "Lap", back, ink);
            chip(c, 1, 2, 124., "Reset", 0x22ffffff, WHITE);
        }
        Water => {
            let goal = s.text.parse::<i64>().unwrap_or(8).max(1);
            let today = t.anchor == Some(date.to_epoch_days() as i64);
            let v = if today { t.count } else { 0 };
            let col = s.accent([0xff4fc3ff, 0xffffbc70, 0xffbb92ff][s.style as usize % 3]);
            head(
                c,
                NIGHTLY,
                &format!("{:.2} liters", v as f32 * 0.25),
                &match goal - v {
                    ..=0 => "Goal reached, well done".into(),
                    1 => "One glass to go".into(),
                    n => format!("{n} glasses to go"),
                },
            );
            // One drop for each glass, up to three rows of eight.
            let n = goal.min(24) as usize;
            let dy = if n > 16 { 27. } else { 32. };
            for i in 0..n {
                let x = LEFT + 10. + (i % 8) as f32 * 20.5;
                let y = 86. + (i / 8) as f32 * dy;
                let full = (i as i64) < v;
                let col = if full { col } else { 0x26ffffff };
                let p = [(x, y - 13.), (x + 5.6, y - 1.), (x - 5.6, y - 1.)];
                c.poly(&p, col);
                c.dot(x, y + 1., 6.4, col);
                if full {
                    c.dot(x - 2., y + 2., 1.6, 0x90ffffff);
                }
            }
            let part = (v as f32 / goal as f32).min(1.) * 100.;
            if n <= 8 {
                let light = mix(col, 0xffffffff, 0.4);
                c.rect(LEFT, 122., WIDE, 9., 4.5, 0x24ffffff);
                if v > 0 {
                    let w = (WIDE * part / 100.).max(9.);
                    c.blend(LEFT, 122., w, 9., 4.5, 0., &[(0., col), (1., light)]);
                }
            }
            c.label(
                &format!("{part:.0}% of today"),
                LEFT,
                157.,
                WIDE,
                12.,
                0,
                NIGHTLY.soft,
            );
        }
        Counter => {
            let step = s.text.parse::<i64>().unwrap_or(1).max(1);
            let mark = crate::extras::marks(t.count).1;
            head(c, NIGHTLY, "Counting", &format!("In steps of {step}"));
            let all = [
                ("Next mark", mark.to_string()),
                ("To go", (mark - t.count).max(0).to_string()),
            ];
            rows(c, NIGHTLY, 76., 26., &all);
            for (i, k) in [-10, 5, 10].into_iter().enumerate() {
                let n = k * step;
                let text = if n > 0 {
                    format!("+{n}")
                } else {
                    format!("−{}", -n)
                };
                chip(c, i, 3, 124., &text, 0x2affffff, WHITE);
            }
        }
        Breathe => {
            let one = s.text.parse::<f32>().unwrap_or(5.).max(1.);
            let period = one * 2.;
            let p =
                (now.timestamp_millis() % (period as i64 * 1000).max(1)) as f32 / (period * 1000.);
            let rest = t.page == 1 || s.motion == Motion::Still;
            head(c, NIGHTLY, "Slow and even", "Follow the flower");
            let col = s.accent([0xff6fe3c4, 0xffffbc70, 0xffbb92ff][s.style as usize % 3]);
            for (i, name) in ["Breathe in", "Breathe out"].into_iter().enumerate() {
                let y = 74. + i as f32 * 32.;
                let on = !rest && (p >= 0.5) == (i == 1);
                let part = if on { (p * 2.).fract() } else { 0. };
                c.label(
                    name,
                    LEFT,
                    y,
                    120.,
                    12.5,
                    1,
                    if on { WHITE } else { NIGHTLY.soft },
                );
                c.text(
                    &format!("{one:.0} s"),
                    LEFT,
                    y,
                    WIDE,
                    12.,
                    0,
                    NIGHTLY.soft,
                    2,
                );
                c.rect(LEFT, y + 11., WIDE, 5., 2.5, 0x20ffffff);
                if part > 0. {
                    c.rect(LEFT, y + 11., (WIDE * part).max(5.), 5., 2.5, col);
                }
            }
            let all = [("Breaths a minute", format!("{:.1}", 60. / period))];
            rows(c, NIGHTLY, 147., 24., &all);
        }
        Moon => moon(c, now),
        Sun => {
            let f = &t.forecast;
            let (a, b) = if f.city.is_empty() {
                (rise, set)
            } else {
                (f.rise, f.set)
            };
            let long = (b - a).max(0.) as i32;
            let city = if f.city.is_empty() {
                "Daylight"
            } else {
                f.city.as_str()
            };
            c.cast(city, 190., 22., 174., 13., 1, WHITE, 2);
            let long = format!("{}h {:02}m of light", long / 60, long % 60);
            c.cast(&long, 190., 40., 174., 12.5, 0, 0xe8ffffff, 2);
            let gold = format!("Golden hour from {}", minutes(t, b - 60.));
            c.cast(&gold, 110., 157., 160., 12., 0, 0xe8ffffff, 1);
        }
        Wind => {
            let f = &t.forecast;
            glass(c);
            if f.city.is_empty() {
                head(c, OVER, "Wind", "Right-click to set city");
                return;
            }
            // A compass whose needle points where the wind blows to.
            let (x, y, r) = (231., 63., 31.);
            c.arc(x, y, r, 0., 360., 1.4, 0x70ffffff);
            for (i, n) in ["N", "E", "S", "W"].into_iter().enumerate() {
                let (p, q) = (i as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
                c.center(
                    n,
                    x + p * (r - 8.),
                    y - q * (r - 8.) - 0.5,
                    14.,
                    9.,
                    1,
                    0xd0ffffff,
                );
            }
            let st = c.spin(x, y, f.dir as f32 + 180.);
            c.poly(
                &[(0., -17.), (6., 8.), (0., 4.), (-6., 8.)],
                s.accent(0xffffd27a),
            );
            c.restore(st);
            c.cast(&f.city, 272., 46., 92., 14., 1, WHITE, 0);
            let from = format!("From {}", weather::compass(f.dir));
            c.cast(&from, 272., 66., 92., 12., 0, OVER.soft, 0);
            let (v, unit) = weather::speed(t, f.gust);
            let all = [
                ("Gusts", format!("{v} {unit}")),
                ("Feels like", weather::degrees(t, f.feels)),
            ];
            rows(c, OVER, 118., 28., &all);
        }
        Aquarium => {
            corner(c, t, now, "");
        }
        Aurora => {
            let lit = 50. * (1. - (sky::moon_phase(now.timestamp()) * std::f32::consts::TAU).cos());
            corner(
                c,
                t,
                now,
                &format!("Dark until {}  ·  moon {lit:.0}%", minutes(t, rise)),
            );
        }
        Lava => corner(c, t, now, ""),
        Photos => {
            let name = std::path::Path::new(&t.file)
                .file_stem()
                .and_then(|f| f.to_str());
            c.blend(
                0.,
                60.,
                380.,
                120.,
                0.,
                90.,
                &[(0., 0x00000000), (1., 0x60000000)],
            );
            corner(c, t, now, name.unwrap_or("Dunes, right now"));
        }
        Orbit => crate::orbit::panel(c, t, now),
        Meeting => crate::social::later(c, t, now),
        Picture | Pairs | Lights | Dice => crate::games::panel(c, t),
        Custom | Community => {
            let k = on(true);
            head(c, k, &s.title, &now.format("%A").to_string());
            c.label(&hm(t, now), LEFT - 2., 89., WIDE, 44., 1, k.ink);
            let all = [
                ("Date", now.format("%-d %B").to_string()),
                ("Processor", format!("{:.0}%", vitals::get(|v| v.cpu))),
            ];
            rows(c, k, 130., 25., &all);
        }
        _ => (),
    }
}
/// The nights ahead, and when the moon is full and new again.
fn moon(c: &mut Canvas, now: &DateTime<Local>) {
    c.label("The nights ahead", LEFT, 27., WIDE, 15., 1, WHITE);
    for i in 0..6 {
        let d = *now + Duration::days(i + 1);
        let x = LEFT + 12. + i as f32 * 28.2;
        sky::moon(c, x, 58., 10., sky::moon_phase(d.timestamp()), 1.);
        let name = d.format("%a").to_string();
        c.center(&name[..2], x, 81., 28., 11., 1, 0xffb9c4ee);
    }
    let phase = sky::moon_phase(now.timestamp());
    let when = |goal: f32| {
        let days = (goal - phase).rem_euclid(1.) * 29.530588;
        let d = *now + Duration::minutes((days * 1440.) as i64);
        d.format("%a %-d %b").to_string()
    };
    let age = format!("{:.1} days", phase * 29.530588);
    let all = [
        ("Full moon", when(0.5)),
        ("New moon", when(0.)),
        ("Age", age),
    ];
    rows(c, NIGHTLY, 109., 25., &all);
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Form, Spec};
    #[test]
    fn right_halves_answer_clicks() {
        let now = Local::now();
        let wide = |k| Tile::new(Spec::template(k).shaped(Form::Rectangle), false);
        let mut t = wide(Timer);
        assert!(t.roomy() && click(&mut t, LEFT + 5., 130., &now));
        assert_eq!((t.spec.minutes, t.paused), (5, 300));
        assert!(!click(&mut t, 90., 90., &now));
        let mut t = wide(Stopwatch);
        t.anchor = Some(now.timestamp() - 70);
        for _ in 0..6 {
            click(&mut t, LEFT + 5., 130., &now);
        }
        assert_eq!((t.slots.get()[0], t.slots.get()[1]), (6., 70.));
        click(&mut t, RIGHT - 5., 130., &now);
        assert!(t.anchor.is_none() && t.slots.get()[0] == 0.);
        let mut t = wide(Counter);
        click(&mut t, RIGHT - 5., 130., &now);
        assert_eq!(t.count, 10);
        let mut t = Tile::new(Spec::template(Timer), false);
        assert!(!click(&mut t, 200., 130., &now));
    }
}
