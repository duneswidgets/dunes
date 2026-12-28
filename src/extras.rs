use crate::{
    draw::*,
    live,
    model::{Kind::*, Motion, Tile},
    sky::{self, hash, Sky},
    vitals,
};
use chrono::{DateTime, Local, NaiveDate};
use std::f32::consts::TAU;
use windows_sys::Win32::{
    Storage::FileSystem::GetDiskFreeSpaceExW, System::SystemInformation::GetTickCount64,
};

fn pup(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let body = t
        .spec
        .accent([0xffbc5a2a, 0xff68514c, 0xffe39935][t.spec.style as usize]);
    let white = 0xfffff4dc;
    let shade = mix(body, 0xff2a1428, 0.45);
    let nose = 0xff302530;
    let p = t.phase * TAU;
    let y = 90. - 4. * (p * 2.).cos();
    let mut s = Sky::local(now);
    s.secs = t.phase as f64 * 3. + 40.;
    s.cloud = 0.25;
    let l = s.light();
    let g = s.gold();
    sky::heavens(c, c.card, 180., 118., &s);
    // Three layers of meadow pass at their own pace.
    for (count, gap, speed, r, y, col) in [
        (
            (c.card / 48.) as usize + 4,
            48.,
            24.,
            34.,
            136.,
            mix(mix(0xff26335f, 0xffa8d3b0, l), 0xffb5808c, g * 0.7),
        ),
        (
            (c.card / 51.) as usize + 4,
            51.,
            102.,
            27.,
            140.,
            mix(mix(0xff1d2b50, 0xff7fbf8e, l), 0xff8a5a78, g * 0.7),
        ),
    ] {
        let span = gap * (count - 2) as f32;
        for i in 0..count {
            let x = (i as f32 * gap - t.phase * speed).rem_euclid(span + gap) - gap;
            c.dot(x, y, r + (i % 2) as f32 * 6., col);
        }
    }
    let grass = mix(mix(0xff182340, 0xff5fa573, l), 0xff5d3f60, g * 0.7);
    c.blend(
        0.,
        119.,
        c.card,
        61.,
        0.,
        90.,
        &[
            (0., mix(grass, 0xffffffff, 0.08)),
            (1., mix(grass, 0xff000820, 0.28)),
        ],
    );
    let blades = (c.card / 45.) as i32 + 2;
    for i in 0..blades {
        let x = (i as f32 * 45. - t.phase * 180.).rem_euclid(blades as f32 * 45.) - 40.;
        let yy = 131. + (i % 3) as f32 * 7.;
        c.line(
            x,
            yy,
            x + 14.,
            yy,
            2.2,
            fade(mix(0xff9fb4ff, 0xffe9ffd8, l), 0.38),
        );
    }
    c.ellipse(91., 125., 44., 4.5, 0x38101c2e);
    if t.load > 35. && t.page == 0 {
        for i in 0..5 {
            let f = (t.phase * 2.2 + i as f32 / 5.).fract();
            c.glow(
                52. - f * 44.,
                121. - f * 12.,
                4. + 9. * f,
                fade(0xffffffff, 0.4 * (1. - f)),
            );
        }
    }
    // Two offset leg pairs, articulated knees and paws, bobbing body and wagging tail.
    for front in [false, true] {
        let color = if front { body } else { shade };
        for (i, x) in [65., 106.].into_iter().enumerate() {
            let a = p + if front { 0. } else { TAU / 2. } + i as f32 * TAU / 2.;
            let knee = x + 10. * a.sin() + if i == 0 { 4. } else { -4. };
            let foot = x + 21. * a.sin();
            let fy = 120. - 11. * a.cos().max(0.);
            c.line(x, y, knee, y + 16., 11., color);
            c.line(knee, y + 16., foot, fy - 3., 8., color);
            c.line(
                foot,
                fy - 2.,
                foot + 6.,
                fy - 2.,
                7.,
                if front { white } else { shade },
            );
        }
        if !front {
            c.line(60., y - 3., 40., y - 12., 13., body);
            c.line(40., y - 12., 34., y - 22. + p.sin() * 7., 12., white);
            c.line(66., y, 105., y - 1., 36., body);
            c.line(68., y - 11., 102., y - 12., 9., mix(body, 0xffffffff, 0.14));
            c.line(84., y + 9., 105., y + 7., 15., white);
        }
    }
    c.line(105., y, 114., y - 15., 17., white);
    c.line(102., y - 12., 116., y - 6., 6., 0xff1f9aa3);
    c.dot(109., y - 4., 3.4, 0xffffd45e);
    c.dot(119., y - 20., 22., body);
    let flop = (p * 2.).sin() * 2.;
    c.poly(
        &[(101., y - 31.), (100. - flop, y - 54.), (119., y - 36.)],
        body,
    );
    c.poly(
        &[
            (119., y - 36.),
            (132. - flop, y - 51. + p.sin() * 3.),
            (137., y - 27.),
        ],
        body,
    );
    c.poly(
        &[(105., y - 35.), (103.5 - flop, y - 47.), (113., y - 37.)],
        0xffffaf98,
    );
    c.line(122., y - 12., 140., y - 14., 18., white);
    // It blinks now and then.
    if (t.phase * 0.31).fract() > 0.95 {
        c.line(126., y - 24., 132., y - 24., 1.8, nose);
    } else {
        c.dot(129., y - 24., 3.8, nose);
        c.dot(130.2, y - 25.3, 1.2, 0xffffffff);
    }
    c.dot(147., y - 18., 4.5, nose);
    c.dot(145.8, y - 19.6, 1.1, 0x90ffffff);
    c.line(138., y - 6., 137., y - 2. + p.sin() * 2., 5., 0xffff7071);
    c.arc(134., y - 13., 6., 34., 100., 1.7, nose);
    c.cast(&t.spec.title, 16., 23., 88., 15., 1, WHITE, 0);
    c.cast(
        &format!("{:.0}% CPU", t.load),
        92.,
        23.,
        72.,
        12.,
        1,
        WHITE,
        2,
    );
    c.cast(
        if t.page == 1 {
            "Resting  ·  tap to run"
        } else if t.load < 15. {
            "Strolling"
        } else if t.load < 45. {
            "Trotting"
        } else if t.load < 75. {
            "Running"
        } else {
            "Full sprint"
        },
        10.,
        160.,
        160.,
        13.,
        1,
        WHITE,
        1,
    );
}
fn breathe(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let s = &t.spec;
    let accent = s.accent([0xff6fe3c4, 0xffffbc70, 0xffbb92ff][s.style as usize]);
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        80.,
        &[
            (0., mix(accent, 0xff0d2038, 0.72)),
            (1., mix(accent, 0xff070d1d, 0.9)),
        ],
    );
    let period = s.text.parse::<f32>().unwrap_or(5.) * 2.;
    let p = (now.timestamp_millis() % (period as i64 * 1000).max(1)) as f32 / (period * 1000.);
    let rest = t.page == 1 || s.motion == Motion::Still;
    let k = if rest {
        0.45
    } else {
        0.5 - 0.5 * (p * TAU).cos()
    };
    let (x, y) = (90., 84.);
    c.glow(x, y, 50. + 44. * k, fade(accent, 0.2 + 0.34 * k));
    // Eight petals open as you breathe in and fold as you breathe out.
    for i in 0..8 {
        let a = i as f32 / 8. * TAU + k * 1.25 - 0.4;
        let d = 6. + 23. * k;
        let r = 15. + 13. * k;
        let col = mix(accent, mix(accent, 0xff4aa7ff, 0.7), (i % 4) as f32 / 3.);
        c.dot(x + a.sin() * d, y - a.cos() * d, r, fade(col, 0.3));
    }
    c.glow(x, y, 15. + 15. * k, 0x70ffffff);
    c.cast(
        if t.page == 1 {
            "Paused"
        } else if rest || p < 0.5 {
            "Inhale"
        } else {
            "Exhale"
        },
        x - 60.,
        y,
        120.,
        15.,
        1,
        WHITE,
        1,
    );
    c.arc(x, y, 64., 0., 360., 1.4, 0x1affffff);
    if !rest {
        c.sweep(x, y, 64., -90., 360. * p, 1.8, fade(accent, 0.1), accent);
    }
    c.center(
        &format!("{}  ·  {} s", s.title, s.text),
        90.,
        163.,
        160.,
        12.,
        1,
        fade(0xffffffff, 0.75),
    );
}
/// A tumbler of water. Returns the half width of the glass at a height.
fn water(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, goal: i64, v: i64) {
    let s = &t.spec;
    let accent = s.accent([0xff4fc3ff, 0xffffbc70, 0xffbb92ff][s.style as usize]);
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        75.,
        &[
            (0., mix(accent, 0xff123a6b, 0.68)),
            (1., mix(accent, 0xff081a3a, 0.88)),
        ],
    );
    let m = live::beat(t, now) as f32;
    let k = live::since(t, now, 900.);
    let shown = t.from + (v as f32 - t.from) * k;
    let full = (shown / goal as f32).clamp(0., 1.);
    c.glow(90., 80., 84., fade(accent, 0.2 + 0.25 * full));
    let (top, bottom) = (34., 126.);
    let slosh = (1. - k) * 5. * (m * 9.).sin();
    let line = bottom - 4. - (bottom - top - 16.) * full;
    let waves: [f32; 161] = std::array::from_fn(|i| {
        let u = 50. + i as f32 / 2.;
        line + (u * 0.14 + m * 2.1).sin() * 1.7
            + (u * 0.08 - m * 1.4).sin() * 1.3
            + slosh * (u - 90.) / 34.
    });
    c.shade(50., top - 4., 80., bottom - top + 8., |u, y| {
        let q = (y - top) / (bottom - top);
        if !(0.0..=1.).contains(&q) {
            return 0;
        }
        let mut half = 34. - 8. * q;
        // Round the foot of the glass.
        if q > 0.9 {
            half -= 9. * ((q - 0.9) / 0.1).powi(2);
        }
        let d = half - (u - 90.).abs();
        if d <= 0. {
            return 0;
        }
        let edge = d.min(1.);
        let wave = waves[(((u - 50.) * 2.) as usize).min(160)];
        let wet = if full > 0.004 {
            (y - wave + 0.5).clamp(0., 1.)
        } else {
            0.
        };
        let deep = mix(
            mix(accent, 0xffffffff, 0.35),
            mix(accent, 0xff1255c9, 0.6),
            (y - line) / 90.,
        );
        let rim = (1. - (d - 0.4) / 2.6).clamp(0., 1.);
        let shine = smooth(5., 0., (u - 66. - q * 5.).abs()) * 0.34;
        let base = mix(0x22ffffff, deep, wet * 0.94);
        fade(mix(base, 0xe6ffffff, (rim * 0.62).max(shine)), edge)
    });
    if full > 0.1 {
        for i in 0..5 {
            let q = hash(i + 700);
            let f = (m * (0.16 + 0.12 * q) + q).fract();
            let y = bottom - 9. - f * (bottom - line - 12.);
            c.dot(
                72. + 36. * hash(i + 720) + (m + i as f32).sin(),
                y,
                1. + 1.4 * q,
                0x80ffffff,
            );
        }
    }
    c.label(&s.title, 16., 25., 100., 14.5, 1, WHITE);
    if v >= goal {
        c.text("\u{E73E}", 140., 25., 24., 14., 3, 0xffa9ffcf, 2);
    }
    for (x, icon) in [(27., "\u{E738}"), (153., "\u{E710}")] {
        c.dot(x, 146., 15.5, 0x2cffffff);
        c.arc(x, 146., 15.2, 0., 360., 1., 0x38ffffff);
        c.icon(icon, x, 146., 13., 0xffffffff);
    }
    c.center(&format!("{v} of {goal}"), 90., 145., 92., 17., 1, WHITE);
    c.center("glasses", 90., 162., 92., 11., 0, 0xb8ffffff);
}
/// Size and free space of a drive, unless it is not there.
pub fn room(letter: &str) -> Option<(u64, u64)> {
    if cfg!(test) {
        return Some((512 << 30, 171 << 30));
    }
    let (mut total, mut free) = (0u64, 0u64);
    let path = wide(&format!("{letter}:\\"));
    let ok =
        unsafe { GetDiskFreeSpaceExW(path.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
    (ok != 0 && total > 0).then(|| (total, free.min(total)))
}
/// The last round number a counter has passed and the next one: 10, 50, 100, 500...
pub fn marks(n: i64) -> (i64, i64) {
    let (mut last, mut next) = (0, 10);
    while next <= n && next < 1_000_000 {
        last = next;
        next *= if next.to_string().starts_with('5') {
            2
        } else {
            5
        };
    }
    (last, next)
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let s = &t.spec;
    let k = t.kind();
    let tint = |base: u32| s.accent([base, 0xffffbc70, 0xffbb92ff][s.style as usize % 3]);
    match k {
        CpuDog => pup(c, t, now),
        Breathe => breathe(c, t, now),
        Picture | Pairs | Lights | Dice => crate::games::paint(c, t),
        Counter | Water => {
            let goal = s.text.parse::<i64>().unwrap_or(1).max(1);
            if k == Water {
                let today = t.anchor == Some(now.date_naive().to_epoch_days() as i64);
                return water(c, t, now, goal, if today { t.count } else { 0 });
            }
            let accent = tint(0xffff9d76);
            c.blend(
                0.,
                0.,
                c.card,
                180.,
                0.,
                70.,
                &[
                    (0., mix(accent, 0xff4a2440, 0.6)),
                    (1., mix(accent, 0xff1a1026, 0.88)),
                ],
            );
            c.glow(90., 76., 80., fade(accent, 0.28));
            let room = if goal > 1 { 92. } else { 148. };
            c.label(&s.title, 16., 25., room, 14.5, 1, WHITE);
            // The old number rolls out of the way of the new one.
            let p = live::since(t, now, 420.);
            let up = if t.count as f32 >= t.from { 1. } else { -1. };
            // A ring fills up to the next round number.
            let small = (0..1000).contains(&t.count);
            if small {
                let (last, next) = marks(t.count);
                let at = t.from + (t.count as f32 - t.from) * p;
                let part = ((at - last as f32) / (next - last) as f32).clamp(0., 1.);
                let light = mix(accent, 0xffffffff, 0.45);
                c.arc(90., 72., 41., 0., 360., 6., 0x1cffffff);
                if part > 0. {
                    c.sweep(90., 72., 41., -90., 360. * part, 6., light, accent);
                    let a = (part * 360. - 90.).to_radians();
                    let (x, y) = (90. + 41. * a.cos(), 72. + 41. * a.sin());
                    c.glow(x, y, 13., fade(accent, 0.8));
                    c.dot(x, y, 4., WHITE);
                }
            }
            let size = match t.count.abs() {
                0..=99 => 42.,
                100..=999 => 32.,
                1000..=9999 => 54.,
                10_000..=9_999_999 => 36.,
                _ => 26.,
            };
            let mid = if small { 71. } else { 77. };
            let st = c.save(0., 0., 1.);
            c.clip_box(8., mid - 33., 164., 66.);
            if p < 1. && t.from != t.count as f32 {
                c.center(
                    &format!("{:.0}", t.from),
                    90.,
                    mid - up * 46. * p,
                    164.,
                    size,
                    1,
                    fade(0xffffffff, 1. - p),
                );
                c.center(
                    &t.count.to_string(),
                    90.,
                    mid + up * 46. * (1. - p),
                    164.,
                    size,
                    1,
                    fade(0xffffffff, p),
                );
            } else {
                c.center(&t.count.to_string(), 90., mid, 164., size, 1, WHITE);
            }
            c.restore(st);
            for (x, icon) in [(45., "\u{E738}"), (135., "\u{E710}")] {
                c.rect(
                    x - 34.,
                    124.,
                    68.,
                    38.,
                    19.,
                    if x > 90. { accent } else { 0x2affffff },
                );
                c.icon(
                    icon,
                    x,
                    143.,
                    15.,
                    if x > 90. { 0xff2a1420 } else { 0xffffffff },
                );
            }
            if goal > 1 {
                c.text(
                    &format!("by {goal}"),
                    110.,
                    25.,
                    54.,
                    12.,
                    1,
                    fade(0xffffffff, 0.7),
                    2,
                );
            }
        }
        Cpu => {
            let accent = tint(0xff4fe3b4);
            c.blend(
                0.,
                0.,
                c.card,
                180.,
                0.,
                60.,
                &[(0., mix(accent, 0xff132238, 0.82)), (1., 0xff0a1019)],
            );
            vitals::get(|v| {
                let heat = mix(accent, 0xffff5d6c, smooth(55., 95., v.cpu));
                c.glow(140., 40., 90., fade(heat, 0.26));
                c.label(&s.title, 16., 25., 120., 14.5, 1, fade(0xffffffff, 0.85));
                let text = format!("{:.0}", v.cpu);
                c.label(&text, 14., 66., 130., 50., 1, WHITE);
                let w = c.measure(&text, 50., 1);
                c.label("%", 19. + w, 75., 30., 20., 1, heat);
                for i in 0..4 {
                    let y = 108. + i as f32 * 15.;
                    c.line(14., y, 166., y, 0.7, 0x12ffffff);
                }
                live::trace(c, &v.cpu_log, 100., 14., 152., 158., 54., 1., heat);
            });
        }
        Disk => {
            let accent = tint(0xff5ea2ff);
            c.blend(
                0.,
                0.,
                c.card,
                180.,
                0.,
                70.,
                &[(0., 0xff262c42), (1., 0xff10131f)],
            );
            let found = room(&s.text);
            let ok = found.is_some();
            let (total, free) = found.unwrap_or_default();
            let used = if ok {
                1. - free as f32 / total as f32
            } else {
                0.
            };
            let hue = mix(accent, 0xffff5d6c, smooth(0.8, 0.97, used));
            c.glow(90., 90., 88., fade(hue, 0.18));
            c.arc(90., 88., 58., 0., 360., 13., 0x18ffffff);
            c.sweep(
                90.,
                88.,
                58.,
                -90.,
                360. * used.max(0.01),
                13.,
                mix(hue, 0xffb05cff, 0.6),
                hue,
            );
            let gb = |v: u64| {
                let g = v as f64 / 1073741824.;
                if g >= 1000. {
                    format!("{:.2} TB", g / 1024.)
                } else {
                    format!("{g:.0} GB")
                }
            };
            let show_free = t.page.is_multiple_of(2);
            c.center(
                &if !ok {
                    "—".into()
                } else if show_free {
                    gb(free)
                } else {
                    gb(total - free)
                },
                90.,
                82.,
                96.,
                22.,
                1,
                WHITE,
            );
            c.center(
                if !ok {
                    "unavailable"
                } else if show_free {
                    "free"
                } else {
                    "used"
                },
                90.,
                103.,
                90.,
                12.5,
                1,
                fade(0xffffffff, 0.65),
            );
            c.label(
                &format!("{}:", s.text.to_uppercase()),
                16.,
                163.,
                40.,
                13.,
                1,
                hue,
            );
            c.text(
                &format!("{:.0}% full", used * 100.),
                94.,
                163.,
                70.,
                12.,
                0,
                0xb8ffffff,
                2,
            );
        }
        Uptime => {
            let accent = tint(0xff7ad7ff);
            let m = live::beat(t, now);
            c.blend(
                0.,
                0.,
                c.card,
                180.,
                0.,
                90.,
                &[(0., 0xff060919), (1., 0xff131c45)],
            );
            sky::stars(c, c.card, 150., 0.9, m);
            // A satellite rounds the planet about once a minute.
            let a = (m * 0.1) as f32 - 0.6;
            let (x, y) = (90. + 92. * a.sin(), 212. - 104. * a.cos());
            if y < 150. {
                c.line(x - 7., y, x + 7., y, 3.4, 0xff7f9be8);
                c.rect(x - 2.6, y - 2.6, 5.2, 5.2, 1.2, 0xfff3f6ff);
                let blink = if (m * 1.4).fract() < 0.25 { 1. } else { 0. };
                c.glow(x, y - 3., 8., fade(0xffff6a6a, blink));
            }
            c.glow(90., 218., 112., fade(accent, 0.6));
            c.dot(90., 222., 82., mix(accent, 0xff0b2c66, 0.62));
            c.glow(90., 150., 60., fade(accent, 0.34));
            let n = unsafe { GetTickCount64() } / 60000;
            let (value, sub) = if t.page.is_multiple_of(2) {
                if n >= 1440 {
                    (format!("{}d {}h", n / 1440, n % 1440 / 60), "since restart")
                } else {
                    (format!("{}h {:02}m", n / 60, n % 60), "since restart")
                }
            } else {
                (format!("{:.1}", n as f64 / 1440.), "days online")
            };
            c.label(&s.title, 16., 25., 140., 14.5, 1, fade(0xffffffff, 0.85));
            c.cast(
                &value,
                8.,
                74.,
                164.,
                if value.len() > 6 { 32. } else { 42. },
                1,
                WHITE,
                1,
            );
            c.cast(sub, 10., 102., 160., 13., 1, accent, 1);
        }
        _ => {
            let accent = tint(0xffff7fa8);
            let d = NaiveDate::parse_from_str(&s.text, "%Y-%m-%d").unwrap_or(now.date_naive());
            let days = (d - now.date_naive()).num_days();
            c.blend(
                0.,
                0.,
                c.card,
                180.,
                0.,
                55.,
                &[
                    (0., mix(accent, 0xff5b2a86, 0.35)),
                    (0.55, mix(accent, 0xff4a1f6d, 0.72)),
                    (1., 0xff1b1238),
                ],
            );
            // Confetti hangs in the air, denser as the day comes closer.
            let n = (16 + (30 - days.clamp(0, 30)) as u32) * (c.card / 180.) as u32;
            for i in 0..n {
                let (x, y) = (c.card * hash(i + 800), 180. * hash(i + 840));
                let col = [0xffffd86b, 0xffffffff, accent, 0xff8fe3ff][i as usize % 4];
                let st = c.spin(x, y, 360. * hash(i + 880));
                c.rect(
                    -2.,
                    -1.,
                    3. + 2. * hash(i + 900),
                    2.,
                    0.8,
                    fade(col, 0.2 + 0.4 * hash(i + 920)),
                );
                c.restore(st);
            }
            c.cast(&s.title, 16., 27., 148., 15., 1, WHITE, 0);
            let value = days.abs().to_string();
            c.cast(
                &value,
                14.,
                86.,
                160.,
                match value.len() {
                    ..=4 => 64.,
                    5 => 50.,
                    6 => 42.,
                    _ => 36.,
                },
                1,
                WHITE,
                0,
            );
            c.cast(
                if days < 0 {
                    "days since"
                } else if days == 0 {
                    "It is today!"
                } else if days == 1 {
                    "day to go"
                } else {
                    "days to go"
                },
                17.,
                128.,
                150.,
                15.,
                1,
                WHITE,
                0,
            );
            c.cast(
                &d.format("%A, %-d %b %Y").to_string(),
                17.,
                156.,
                152.,
                12.,
                0,
                0xd8ffffff,
                0,
            );
        }
    }
}
