use crate::{
    draw::*,
    live,
    model::{Kind::*, Motion, Realm, Spec, Tile},
    sky::{self, Sky},
    vitals,
};
use chrono::{DateTime, Duration, Local, Timelike};
use std::{cell::RefCell, f32::consts::TAU};
use windows_sys::Win32::System::{Power::*, SystemInformation::*};
pub const STEP: f32 = 200.;
pub const R: f32 = 30.;
/// How long a click keeps a widget moving.
pub const SETTLE: i64 = 900;

type Faces = Vec<((i32, i32, u8, bool), Vec<u8>)>;
thread_local! {
    static FACES: RefCell<Faces> = const { RefCell::new(Vec::new()) };
    static PHOTOS: RefCell<Vec<(String, Option<Canvas>)>> = const { RefCell::new(Vec::new()) };
}
/// Let go of cached dials and photos when nothing shows them.
pub fn relax() {
    FACES.with_borrow_mut(Vec::clear);
    PHOTOS.with_borrow_mut(Vec::clear);
    crate::games::relax();
    crate::media::relax();
    crate::news::relax();
    crate::online::relax();
    crate::orbit::relax();
    crate::worlds::relax();
    crate::draw::relax();
}
fn polar(turn: f32, r: f32) -> (f32, f32) {
    let angle = turn * TAU;
    (90. + r * angle.sin(), 90. - r * angle.cos())
}
fn hand(c: &Canvas, turn: f32, start: f32, end: f32, width: f32, color: u32, dy: f32) {
    let (x, y) = polar(turn, start);
    let (a, b) = polar(turn, end);
    c.line(x, y + dy, a, b + dy, width, color)
}
fn dial(c: &mut Canvas, style: u8, dark: bool) {
    let (bg, face, ink, tick) = if dark {
        (
            [0xff343743, 0xff16181f],
            [0xff262933, 0xff171921],
            0xfff4f6fc,
            0xff6f7685,
        )
    } else {
        (
            [0xfffdfdfe, 0xffdcdfe6],
            [0xffffffff, 0xfff3f4f8],
            0xff1b1f29,
            0xff9aa0ac,
        )
    };
    c.blend(0., 0., c.card, 180., 0., 90., &[(0., bg[0]), (1., bg[1])]);
    for i in 0..6 {
        c.dot(90., 92. + i as f32 * 0.5, 80. + i as f32, 0x0a000000);
    }
    c.blend(
        9.,
        9.,
        162.,
        162.,
        81.,
        90.,
        &[(0., face[0]), (1., face[1])],
    );
    c.arc(
        90.,
        90.,
        80.4,
        0.,
        360.,
        1.2,
        if dark { 0x30ffffff } else { 0x14000000 },
    );
    for n in 0..60 {
        let turn = n as f32 / 60.;
        let major = n % 5 == 0;
        if style == 1 {
            if major {
                let long = n % 15 == 0;
                hand(
                    c,
                    turn,
                    if long { 62. } else { 68. },
                    74.,
                    if long { 3.2 } else { 2. },
                    ink,
                    0.,
                );
            }
            continue;
        }
        hand(
            c,
            turn,
            if major { 70.5 } else { 73. },
            76.,
            if major { 2. } else { 0.9 },
            if major { ink } else { tick },
            0.,
        );
        if major && (style == 0 || n % 15 == 0) {
            let (x, y) = polar(turn, 58.);
            let s = if style == 2 {
                ["XII", "III", "VI", "IX"][n / 15].to_owned()
            } else if n == 0 {
                "12".into()
            } else {
                (n / 5).to_string()
            };
            c.center(
                &s,
                x,
                y - 0.5,
                32.,
                17.5,
                if style == 2 { 5 } else { 1 },
                ink,
            );
        }
    }
}
fn clock(c: &mut Canvas, t: &DateTime<Local>, s: &Spec, dark: bool) {
    // Dials are cached because smooth hands repaint them 25 times per second.
    let n = (c.width * c.height * 4) as usize;
    let key = (c.width, c.height, s.style, dark);
    let whole = c.origin() == (0., 0.) && c.width as f32 > c.card * c.zoom() - 2.;
    let hit = whole
        && FACES.with_borrow(|f| {
            f.iter().find(|(k, _)| *k == key).is_some_and(|(_, px)| {
                c.flush();
                unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), c.bits, n) };
                true
            })
        });
    if !hit {
        dial(c, s.style, dark);
        if whole {
            c.flush();
            let px = unsafe { std::slice::from_raw_parts(c.bits, n) }.to_vec();
            FACES.with_borrow_mut(|f| {
                f.truncate(7);
                f.insert(0, (key, px));
            });
        }
    }
    let accent = s.accent(ORANGE);
    let ink = if dark { 0xfff4f6fc } else { 0xff1b1f29 };
    let seconds = t.second() as f32
        + if s.motion == Motion::Sweep {
            t.timestamp_subsec_millis() as f32 / 1000.
        } else {
            0.
        };
    let minute = (t.minute() as f32 + t.second() as f32 / 60.) / 60.;
    let hour = (t.hour() as f32 % 12. + minute) / 12.;
    if s.style != 2 {
        // The date moves above the center when a hand would cover it.
        let free = |at: f32| {
            [hour, minute].iter().all(|v| {
                let d = (v - at).abs();
                d.min(1. - d) > 0.1
            })
        };
        let low = free(0.5) || !free(0.);
        let drop = if s.style == 1 { 38. } else { 29. };
        c.center(
            &t.format("%a %-d").to_string().to_uppercase(),
            90.,
            if low { 90. + drop } else { 90. - drop },
            60.,
            9.5,
            1,
            accent,
        );
    }
    for (dy, pass) in [(2.2, true), (0., false)] {
        let shade = |col: u32| if pass { 0x22000000 } else { col };
        hand(c, hour, 0., 12., 2.6, shade(ink), dy);
        hand(c, hour, 12., 39., 6.4, shade(ink), dy);
        hand(c, minute, 0., 12., 2.6, shade(ink), dy);
        hand(c, minute, 12., 65., 4.8, shade(ink), dy);
        if s.motion != Motion::Still {
            hand(c, seconds / 60., -17., 72., 1.6, shade(accent), dy);
        }
    }
    c.dot(90., 90., 4.6, accent);
    c.dot(90., 90., 1.7, if dark { 0xff1b1f29 } else { 0xffffffff });
}
fn ring(c: &mut Canvas, t: &Tile, time: &DateTime<Local>) {
    let timer = t.kind() == Timer;
    let sec = t.seconds(time.timestamp());
    let ms = time.timestamp_millis();
    let exact = match (t.anchor, timer) {
        (Some(end), true) => end.saturating_mul(1000).saturating_sub(ms).max(0) as f32 / 1000.,
        (Some(start), _) => {
            (ms.saturating_sub(start.saturating_mul(1000)).max(0) % 60000) as f32 / 1000.
        }
        _ => sec as f32,
    };
    let p = if timer {
        (exact / (t.spec.minutes as f32 * 60.)).clamp(0., 1.)
    } else {
        (exact % 60.) / 60.
    };
    let running = t.anchor.is_some();
    let mut color = t.spec.accent(if timer { 0xffffac31 } else { 0xff8f9bff });
    if timer && running && sec <= 10 {
        color = mix(color, 0xffff4d5e, 0.5 + 0.5 * (exact * TAU).cos());
    }
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        90.,
        &[(0., 0xff2b2b33), (1., 0xff131318)],
    );
    let breath = if running {
        0.75 + 0.25 * (sky::secs(time) * 2.2).sin() as f32
    } else {
        0.55
    };
    c.glow(90., 90., 92., fade(color, 0.24 * breath));
    for i in 0..60 {
        let a = i as f32 / 60.;
        let on = a < p;
        hand(
            c,
            a,
            58.,
            if i % 5 == 0 { 63. } else { 61. },
            1.1,
            if on { fade(color, 0.85) } else { 0x24ffffff },
            0.,
        );
    }
    c.arc(90., 90., 73., 0., 360., 7., 0x1cffffff);
    if p > 0.002 {
        c.sweep(
            90.,
            90.,
            73.,
            -90.,
            p * 360.,
            7.,
            mix(color, 0xffff5b7f, 0.38),
            color,
        );
        let (x, y) = polar(p, 73.);
        c.glow(x, y, 15., fade(color, 0.9));
        c.dot(x, y, 5.6, 0xffffffff);
    }
    let label = if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec % 3600 / 60, sec % 60)
    } else {
        format!("{:02}:{:02}", sec / 60, sec % 60)
    };
    c.center(&t.spec.title, 90., 55., 96., 13., 1, color);
    c.center(
        &label,
        90.,
        85.,
        116.,
        if label.len() > 5 { 25. } else { 35. },
        1,
        WHITE,
    );
    c.dot(90., 122., 15., color);
    c.glow(90., 116., 16., 0x40ffffff);
    if running {
        for x in [84.7, 91.3] {
            c.rect(x, 115.5, 4., 13., 1.5, 0xff1a1a20)
        }
    } else {
        c.poly(&[(86., 115.), (86., 129.), (97.5, 122.)], 0xff1a1a20)
    }
}
fn progress(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let s = Sky::local(now);
    let (rise, set) = sky::SUN.get();
    sky::backdrop(c, c.card, 180., &s);
    c.rect(0., 0., c.card, 180., 0., 0x66080c20);
    let p = now.num_seconds_from_midnight() as f32 / 86400.;
    // The arc is the day itself: every slice wears the sky of its hour.
    let turn = |k: f32| (180. + 180. * k) * TAU / 360.;
    for i in 0..60 {
        let k = i as f32 / 60.;
        let col = Sky::at(k * 1440., rise, set).colors();
        let col = mix(mix(col[1], col[2], 0.4), 0xffffffff, 0.12);
        c.arc(
            90.,
            106.,
            64.,
            180. + k * 180.,
            3.1,
            13.,
            if k <= p { col } else { fade(col, 0.28) },
        );
    }
    let (x, y) = (90. + 64. * turn(p).cos(), 106. + 64. * turn(p).sin());
    c.glow(x, y, 26., if s.night { 0xb0c8d6ff } else { 0xc0ffd98a });
    if s.night {
        sky::moon(c, x, y, 8.5, s.phase.clamp(0.25, 0.75), 1.);
    } else {
        c.dot(x, y, 8.5, 0xfffff3cf);
    }
    c.cast(
        &format!("{:.0}%", p * 100.),
        20.,
        94.,
        140.,
        38.,
        1,
        WHITE,
        1,
    );
    c.cast(&t.spec.title, 20., 124., 140., 13., 1, 0xd8ffffff, 1);
    let n = 1440 - now.num_seconds_from_midnight() / 60;
    c.cast(
        &format!("{}h {:02}m left today", n / 60, n % 60),
        10.,
        154.,
        160.,
        12.5,
        0,
        0xe8ffffff,
        1,
    );
}
fn live_text(input: &str, time: &DateTime<Local>) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some((before, tail)) = rest.split_once('{') {
        out.push_str(before);
        let Some((key, after)) = tail.split_once('}') else {
            out.push('{');
            out.push_str(tail);
            return out;
        };
        let replacement = match key {
            "time" => time.format("%H:%M").to_string(),
            "date" => time.format("%b %-d").to_string(),
            "weekday" => time.format("%A").to_string(),
            "ram" => unsafe {
                let mut m = MEMORYSTATUSEX {
                    dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as _,
                    ..Default::default()
                };
                if GlobalMemoryStatusEx(&mut m) != 0 {
                    format!("{}%", m.dwMemoryLoad)
                } else {
                    "—".into()
                }
            },
            "battery" => unsafe {
                let mut b = SYSTEM_POWER_STATUS::default();
                if GetSystemPowerStatus(&mut b) != 0 && b.BatteryLifePercent <= 100 {
                    format!("{}%", b.BatteryLifePercent)
                } else {
                    "AC".into()
                }
            },
            _ => key
                .strip_prefix("days:")
                .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                .map(|d| (d - time.date_naive()).num_days().to_string())
                .unwrap_or_else(|| format!("{{{key}}}")),
        };
        out.push_str(&replacement);
        rest = after;
    }
    out.push_str(rest);
    out
}
/// Break text into lines that really fit. `|` forces a new line.
pub fn wrap(c: &mut Canvas, s: &str, width: f32, size: f32, style: u8) -> Vec<String> {
    let mut out = vec![];
    for part in s.split('|') {
        let mut line = String::new();
        for word in part.split_whitespace() {
            let next = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && c.measure(&next, size, style) > width {
                out.push(std::mem::replace(&mut line, word.to_owned()));
            } else {
                line = next;
            }
        }
        out.push(line);
    }
    out
}
/// Pick the largest size at which the text fits its box, then draw it.
fn paragraph(
    c: &mut Canvas,
    s: &str,
    y: f32,
    height: f32,
    size: f32,
    gap: f32,
    style: u8,
    color: u32,
) {
    let mut size = size;
    let room = c.card - 34.;
    let mut lines = wrap(c, s, room, size, style);
    while lines.len() as f32 * size * gap > height && size > 9.5 {
        size -= 1.;
        lines = wrap(c, s, room, size, style);
    }
    let max = (height / (size * gap)).ceil().max(1.) as usize;
    for (i, line) in lines.iter().take(max).enumerate() {
        c.label(
            line,
            17.,
            y + size * gap * (i as f32 + 0.5),
            room + 4.,
            size,
            style,
            color,
        );
    }
}
fn photo(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let secs = live::beat(t, now);
    let side = if c.card > 180. { 900 } else { 520 };
    let missing = !t.file.is_empty()
        && PHOTOS.with_borrow_mut(|cache| {
            let fits = |i: &Option<Canvas>| i.as_ref().is_none_or(|i| i.width >= side);
            if !cache.iter().any(|(f, i)| *f == t.file && fits(i)) {
                cache.retain(|(f, _)| *f != t.file);
                cache.truncate(5);
                let img = Canvas::from_file(&t.file, side);
                cache.insert(0, (t.file.clone(), img));
            }
            let (_, img) = cache.iter().find(|(f, _)| *f == t.file).unwrap();
            let Some(img) = img else {
                return true;
            };
            // A slow drift across the picture, like a held camera.
            let z = 1.1 + 0.05 * (secs * 0.09).sin() as f32;
            let w = c.card * z;
            let (room, low) = (w - c.card, w - 180.);
            c.image(
                img,
                -room * (0.5 + 0.45 * (secs * 0.07).sin() as f32),
                -low * 0.5 - room * 0.45 * (secs * 0.053).cos() as f32,
                w,
                w,
            );
            false
        });
    if t.file.is_empty() || missing {
        let mut s = Sky::local(now);
        s.secs = secs;
        sky::dunes(c, c.card, 180., &s, true);
    }
    if missing {
        c.cast("Photo unavailable", 8., 150., 164., 14., 1, WHITE, 1);
    }
}
/// The closing card art for the slide puzzle, at one fixed golden hour.
pub fn sunset(c: &Canvas) {
    let mut s = Sky::at(1080., 360., 1110.);
    s.cloud = 0.1;
    s.secs = 60.;
    sky::dunes(c, 180., 180., &s, true);
}
fn battery(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let secs = live::beat(t, now);
    let s = secs as f32;
    let (level, plugged, charging, left) =
        vitals::get(|v| (v.battery, v.plugged, v.charging, v.left));
    let p = level.unwrap_or(100.);
    let tone = t.spec.accent(if charging || plugged {
        0xff2fd07a
    } else if p <= 20. {
        0xffff5a52
    } else if p <= 45. {
        0xffffb02e
    } else {
        0xff3ccf7e
    });
    let (top, base, ink) = if dark {
        (
            mix(0xff171c22, tone, 0.1),
            mix(0xff0b0e12, tone, 0.06),
            0xfff6fbf8,
        )
    } else {
        (
            mix(0xffffffff, tone, 0.08),
            mix(0xffffffff, tone, 0.24),
            mix(0xff10171d, tone, 0.12),
        )
    };
    c.blend(0., 0., c.card, 180., 0., 90., &[(0., top), (1., base)]);
    let calm = if t.spec.motion == Motion::Still {
        0.
    } else {
        1.
    };
    let swell = if charging { 5.5 } else { 3.6 } * (0.35 + 0.65 * calm);
    let y = 180. - 180. * (p / 100.) * 0.94;
    c.glow(90., y, 120., fade(tone, if dark { 0.3 } else { 0.22 }));
    for (k, a, speed, phase) in [
        (0.036, 0.34, 0.9, 1.7),
        (0.029, 0.5, -0.65, 4.),
        (0.04, 0.96, 1.25, 0.),
    ] {
        let mut w = vec![(-2., 184.)];
        for i in 0..=(c.card / 4.) as i32 + 1 {
            let x = i as f32 * 4.;
            let lift = (x * k + s * speed + phase).sin() * swell
                + (x * k * 2.3 - s * speed * 1.4).sin() * swell * 0.3;
            w.push((x, y + lift - if a < 0.9 { 4. } else { 0. }));
        }
        w.push((c.card + 4., 184.));
        c.poly_grad(
            &w,
            y - 8.,
            182.,
            fade(mix(tone, 0xffffffff, if dark { 0.12 } else { 0.22 }), a),
            fade(
                mix(tone, if dark { 0xff04251c } else { 0xff0f8f6a }, 0.5),
                a,
            ),
        );
    }
    // Bubbles climb while it charges, and only a few drift otherwise.
    let many = (c.card / 180.) as u32;
    for i in 0..if charging { 16 } else { 5 } * many {
        let q = sky::hash(i + 500);
        let rise =
            (s * (0.12 + 0.16 * q) * if charging { 1.9 } else { 0.8 } + sky::hash(i + 540)).fract();
        let by = 184. - rise * (190. - y);
        let x = 14. + (c.card - 28.) * sky::hash(i + 580) + (s * 1.7 + i as f32).sin() * 3.;
        let r = (1.3 + 2.6 * q) * (1. - 0.3 * rise);
        if by > y + 6. {
            c.dot(x, by, r, 0x46ffffff);
            c.dot(x - r * 0.3, by - r * 0.35, r * 0.3, 0xa0ffffff);
        }
    }
    c.label(&t.spec.title, 17., 26., 110., 14.5, 1, fade(ink, 0.86));
    // A drawn battery, with a bolt that pulses on power.
    c.arc(0., 0., 0.1, 0., 1., 0.1, 0);
    let frame = fade(ink, 0.75);
    for (a, b, x2, y2) in [
        (137., 19., 157., 19.),
        (137., 32., 157., 32.),
        (135., 21., 135., 30.),
        (159., 21., 159., 30.),
    ] {
        c.line(a, b, x2, y2, 1.6, frame);
    }
    c.line(162.5, 23.5, 162.5, 27.5, 2., frame);
    if plugged {
        let k = 0.7 + 0.3 * (s * 3.2).sin() * calm;
        c.poly(
            &[
                (149., 15.),
                (141.5, 27.),
                (147., 27.),
                (145., 36.),
                (153., 23.5),
                (147.6, 23.5),
            ],
            fade(if dark { 0xfffff2a8 } else { 0xfff0a400 }, k),
        );
    } else {
        c.rect(138., 22., (18. * p / 100.).max(1.5), 7., 1.5, ink);
    }
    let text = level.map_or("AC".into(), |v| format!("{v:.0}"));
    let size = 62.;
    let w = c.measure(&text, size, 1);
    c.label(&text, 15., 88., 150., size, 1, ink);
    if level.is_some() {
        c.label("%", 21. + w, 99., 40., 25., 1, fade(ink, 0.75));
    }
    let status = if level.is_none() {
        "Mains power".to_string()
    } else if charging {
        "Charging".into()
    } else if plugged {
        "Plugged in".into()
    } else if let Some(n) = left {
        format!("{}h {:02}m left", n / 3600, n % 3600 / 60)
    } else {
        "On battery".into()
    };
    c.label(&status, 18., 152., 150., 14., 1, ink);
}
fn memory(c: &mut Canvas, t: &Tile, dark: bool) {
    let (p, used, total) = vitals::get(|v| (v.ram, v.ram_used, v.ram_total));
    let color = t.spec.accent(0xff4b7bff);
    let hot = mix(color, 0xffb05cff, 0.75);
    let (top, base, ink, soft) = if dark {
        (0xff262c3f, 0xff131724, 0xfff4f6ff, 0xffa5b0cf)
    } else {
        (0xfffafbff, 0xffdde6ff, 0xff182038, 0xff5c6a92)
    };
    c.blend(0., 0., c.card, 180., 0., 90., &[(0., top), (1., base)]);
    c.glow(90., 84., 88., fade(color, 0.2));
    // Forty blades, lit up to the current load.
    for i in 0..41 {
        let k = i as f32 / 40.;
        let a = (-128. + 256. * k) / 360.;
        let on = k * 100. <= p;
        let (x, y) = polar(a, 50.);
        let (u, v) = polar(a, if on { 63. } else { 60. });
        c.line(
            x,
            y - 2.,
            u,
            v - 2.,
            3.,
            if on {
                mix(color, hot, k)
            } else {
                fade(ink, 0.13)
            },
        );
    }
    let text = format!("{p:.0}");
    let w = c.measure(&text, 40., 1);
    c.label(&text, 90. - (w + 15.) / 2., 85., 100., 40., 1, ink);
    c.label("%", 90. + (w - 15.) / 2. + 3., 92., 20., 16., 1, soft);
    c.center(&t.spec.title, 90., 120., 76., 12.5, 1, soft);
    c.center(
        &format!("{used:.1} of {total:.0} GB"),
        90.,
        156.,
        160.,
        13.5,
        1,
        ink,
    );
}
fn note(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let paper = t.spec.accent(if dark { 0xff6b5a2c } else { 0xffffe78a });
    let bright = (paper >> 16 & 255) * 3 + (paper >> 8 & 255) * 6 + (paper & 255) > 1400;
    let ink = if bright { 0xff3a3018 } else { 0xfffff7e0 };
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        75.,
        &[
            (0., mix(paper, 0xffffffff, if dark { 0.06 } else { 0.35 })),
            (1., paper),
        ],
    );
    for i in 0..6 {
        let y = 66. + i as f32 * 20.5;
        c.line(16., y, c.card - 16., y, 0.8, fade(ink, 0.1));
    }
    c.label(&t.spec.title, 17., 28., c.card - 44., 19., 1, ink);
    paragraph(
        c,
        &live_text(&t.spec.text, now),
        46.,
        112.,
        if c.card > 180. { 17. } else { 14.5 },
        1.42,
        7,
        ink,
    );
    // A corner that lifts off the page.
    let st = c.save(c.card - 180., 0., 1.);
    let back = mix(paper, 0xff000000, 0.16);
    c.glow(158., 158., 30., 0x2a000000);
    c.poly(
        &[(180., 148.), (148., 180.), (182., 182.)],
        mix(paper, 0xff000000, 0.3),
    );
    c.poly_grad(
        &[(180., 148.), (148., 180.), (153., 156.)],
        148.,
        180.,
        mix(paper, 0xffffffff, 0.45),
        back,
    );
    c.restore(st);
}
fn quote(c: &mut Canvas, t: &Tile, time: &DateTime<Local>, dark: bool) {
    let (text, who) = crate::daily::pick(t, time);
    let base = t.spec.accent(if dark { 0xff4a3a72 } else { 0xffd9cffc });
    let bright = (base >> 16 & 255) * 3 + (base >> 8 & 255) * 6 + (base & 255) > 1400;
    let ink = if bright { 0xff2a2145 } else { 0xfff7f2ff };
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        50.,
        &[
            (0., mix(base, 0xffffffff, if dark { 0.1 } else { 0.5 })),
            (0.6, base),
            (1., mix(base, 0xfff59bb0, 0.4)),
        ],
    );
    c.label("“", 11., 62., 80., 96., 5, fade(ink, 0.16));
    let size = if c.card > 180. { 24. } else { 16.5 };
    paragraph(c, &text, 38., 98., size, 1.32, 5, ink);
    c.line(17., 154., 31., 154., 1.6, fade(ink, 0.5));
    c.label(&who, 38., 153.5, c.card - 52., 12., 1, fade(ink, 0.75));
}
fn zone(c: &mut Canvas, t: &Tile, w: f32, name: &str, d: chrono::NaiveDateTime, s: Sky) {
    let spec = &t.spec;
    if spec.style == 0 && spec.color.is_empty() {
        sky::heavens(c, w, 180., 138., &s);
        // Low hills keep the horizon calm behind the date.
        for (y, a, f, depth) in [(146., 6., 0.026, 0.45), (157., 5., 0.034, 0.12)] {
            let mut p = vec![(-2., 182.)];
            let mut x = -2.;
            while x < w + 6. {
                p.push((x, y - a * (x * f + depth * 9.).sin()));
                x += 5.;
            }
            p.push((w + 6., 182.));
            c.poly_grad(
                &p,
                y - 8.,
                182.,
                sky::land(&s, depth + 0.12),
                sky::land(&s, depth),
            );
        }
    } else {
        let a = spec.accent([0xff4953a0, 0xffd9684f, 0xff12907f][spec.style as usize]);
        let b = [0xff211a3d, 0xff5b2450, 0xff0b2f52][spec.style as usize];
        c.blend(
            0.,
            0.,
            w,
            180.,
            0.,
            70.,
            &[(0., mix(a, 0xffffffff, 0.1)), (0.5, a), (1., b)],
        );
        let t = s.secs as f32;
        c.glow(w * 0.75 + 12. * (t * 0.4).sin(), 40., 90., 0x30ffffff);
        c.glow(w * 0.2, 160. + 10. * (t * 0.3).cos(), 90., fade(a, 0.6));
    }
    if t.kind() == Digital {
        return stacked(c, t, name, d);
    }
    // A rectangle has its details on the right.
    let x = if t.roomy() { 15. } else { w / 2. - 80. };
    c.cast(name, x, 33., 160., 14.5, 1, 0xf2ffffff, 1);
    let format = match (spec.twelve, spec.seconds) {
        (true, true) => "%-I:%M:%S",
        (true, false) => "%-I:%M",
        (false, true) => "%H:%M:%S",
        _ => "%H:%M",
    };
    c.cast(
        &d.format(format).to_string(),
        x - 6.,
        84.,
        172.,
        if spec.seconds { 37. } else { 55. },
        if spec.seconds { 1 } else { 0 },
        WHITE,
        1,
    );
    let detail = if spec.twelve {
        d.format("%a, %b %-d  ·  %p")
    } else {
        d.format("%a, %b %-d")
    };
    c.cast(&detail.to_string(), x, 151., 160., 14., 1, WHITE, 1);
}
/// Hours over minutes in large figures. The seconds run around the edge of the card.
fn stacked(c: &mut Canvas, t: &Tile, name: &str, d: chrono::NaiveDateTime) {
    let s = &t.spec;
    let (w, h) = (c.card, 180.);
    c.blend(
        0.,
        0.,
        180.,
        h,
        0.,
        0.,
        &[(0., 0x30081630), (1., 0x00081630)],
    );
    let hour = d.format(if s.twelve { "%-I" } else { "%H" }).to_string();
    c.cast(&hour, 13., 63., 116., 74., 1, WHITE, 0);
    let minute = d.format("%M").to_string();
    c.cast(&minute, 13., 124., 116., 74., 1, 0xc4ffffff, 0);
    // The sun may stand right behind the date.
    c.glow(150., 52., 52., 0x9c0a2450);
    let day = d.format("%a").to_string().to_uppercase();
    c.cast(&day, 116., 41., 48., 12.5, 1, 0xf0ffffff, 2);
    c.cast(
        &d.format("%-d").to_string(),
        104.,
        62.,
        61.,
        27.,
        1,
        WHITE,
        2,
    );
    let low = match (s.seconds, s.twelve) {
        (true, _) => d.format("%S").to_string(),
        (false, true) => d.format("%p").to_string(),
        _ => String::new(),
    };
    if low.is_empty() {
        // Only a name someone chose is worth the space.
        if name != Digital.name() {
            c.cast(name, 104., 145., 61., 11.5, 1, 0xd0ffffff, 2);
        }
    } else {
        c.cast(&low, 104., 142., 61., 21., 1, WHITE, 2);
    }
    if s.motion == Motion::Still && !s.seconds {
        return;
    }
    // Walk around the card from the middle of its upper edge.
    let (inset, r) = (5.5, R - 5.5);
    let (a, b) = (w - 2. * inset, h - 2. * inset);
    let quarter = r * std::f32::consts::FRAC_PI_2;
    let runs = [
        a / 2. - r,
        quarter,
        b - 2. * r,
        quarter,
        a - 2. * r,
        quarter,
        b - 2. * r,
        quarter,
        a / 2. - r,
    ];
    let all: f32 = runs.iter().sum();
    let place = |mut u: f32| {
        let (l, t, r2, b2) = (inset, inset, inset + a, inset + b);
        for (i, len) in runs.iter().enumerate() {
            if u > *len && i < 8 {
                u -= len;
                continue;
            }
            let turn = |x: f32, y: f32, from: f32| {
                let g = from + u / r;
                (x + r * g.cos(), y + r * g.sin())
            };
            use std::f32::consts::{FRAC_PI_2, PI};
            return match i {
                0 => (w / 2. + u, t),
                1 => turn(r2 - r, t + r, -FRAC_PI_2),
                2 => (r2, t + r + u),
                3 => turn(r2 - r, b2 - r, 0.),
                4 => (r2 - r - u, b2),
                5 => turn(l + r, b2 - r, FRAC_PI_2),
                6 => (l, b2 - r - u),
                7 => turn(l + r, t + r, PI),
                _ => (l + r + u, t),
            };
        }
        (w / 2., t)
    };
    let part = (d.second() as f32 + d.nanosecond().min(999_999_999) as f32 / 1e9) / 60.;
    let end = all * part;
    let steps = (end / 4.).ceil().max(1.) as usize;
    let path: Vec<_> = (0..=steps)
        .map(|i| place(end * i as f32 / steps as f32))
        .collect();
    c.stroke(&path, 2.6, 0xb8ffffff, false);
    let (x, y) = path[steps];
    c.glow(x, y, 12., 0xc0fff0c0);
    c.dot(x, y, 3.6, WHITE);
}
fn digital(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let mut s = Sky::local(now);
    s.secs = live::beat(t, now);
    if t.kind() == Digital {
        return zone(c, t, c.card, &t.spec.title, now.naive_local(), s);
    }
    let off: i64 = t.spec.text.parse().unwrap_or(0);
    let there = now.naive_utc() + Duration::minutes(off);
    let (rise, set) = sky::SUN.get();
    let mut far = Sky::at(there.num_seconds_from_midnight() as f32 / 60., rise, set);
    far.secs = s.secs + 700.;
    if t.spec.span() == 1 {
        // How far ahead or behind that place is.
        let m = off - now.offset().local_minus_utc() as i64 / 60;
        let name = match (m.signum(), m.abs() / 60, m.abs() % 60) {
            (0, ..) => t.spec.title.clone(),
            (w, h, 0) => format!("{}  {}{h}h", t.spec.title, if w > 0 { '+' } else { '−' }),
            (w, h, m) => {
                format!(
                    "{}  {}{h}h {m:02}",
                    t.spec.title,
                    if w > 0 { '+' } else { '−' }
                )
            }
        };
        return zone(c, t, 180., &name, there, far);
    }
    let st = c.save(0., 0., 1.);
    c.clip_box(0., 0., 190., 180.);
    zone(c, t, 190., "Local", now.naive_local(), s);
    c.restore(st);
    let st = c.save(190., 0., 1.);
    c.clip_box(0., 0., 190., 180.);
    zone(c, t, 190., &t.spec.title, there, far);
    c.restore(st);
    c.blend(
        189.4,
        0.,
        1.2,
        180.,
        0.,
        90.,
        &[(0., 0x00ffffff), (0.5, 0x90ffffff), (1., 0x00ffffff)],
    );
}
/// Widgets whose click turns the card over.
pub fn two_faced(k: crate::model::Kind) -> bool {
    matches!(
        k,
        Note | Quote | Memory | Battery | Progress | Photos | Countdown | Cpu
    )
}
fn back(c: &mut Canvas, t: &Tile, time: &DateTime<Local>, w: f32) {
    let s = &t.spec;
    let (icon, label, value, detail, tint) = match t.kind() {
        Battery => vitals::get(|v| {
            (
                "\u{E945}",
                "Power source".into(),
                if v.plugged { "Mains" } else { "Battery" }.into(),
                match v.left {
                    Some(n) if !v.plugged => {
                        format!("About {}h {:02}m left", n / 3600, n % 3600 / 60)
                    }
                    _ if v.charging => "Charging".into(),
                    _ => "Not charging".into(),
                },
                0xff2aa56a,
            )
        }),
        Memory => vitals::get(|v| {
            (
                "\u{E950}",
                "Memory in use".into(),
                format!("{:.1} GB", v.ram_used),
                format!("{:.1} GB free", v.ram_total - v.ram_used),
                0xff4b66e0,
            )
        }),
        Cpu => (
            "\u{E950}",
            "Headroom".into(),
            format!("{:.0}%", 100. - vitals::get(|v| v.cpu)),
            "of the processor is free".into(),
            0xff2b9c8a,
        ),
        Progress => {
            let n = 86400 - time.num_seconds_from_midnight();
            (
                "\u{E823}",
                "Time left".into(),
                format!("{}h {}m", n / 3600, n % 3600 / 60),
                "until midnight".into(),
                0xff6a62d8,
            )
        }
        Countdown => (
            "\u{E787}",
            "Event date".into(),
            s.text.clone(),
            s.title.clone(),
            0xffc04a7a,
        ),
        Photos => (
            "\u{E91B}",
            "Photo".into(),
            if t.file.is_empty() { "Dunes" } else { "Local" }.into(),
            std::path::Path::new(&t.file)
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("Live landscape")
                .into(),
            0xffa85a66,
        ),
        k => {
            let (text, title) = if k == Quote {
                crate::daily::pick(t, time)
            } else {
                (s.text.clone(), s.title.clone())
            };
            (
                "\u{E70B}",
                title,
                text.split_whitespace().count().to_string(),
                if k == Quote && crate::daily::automatic(t) {
                    "words   ·   New daily"
                } else {
                    "words   ·   Tap to return"
                }
                .into(),
                0xff8a6fd0,
            )
        }
    };
    let tint = s.accent(tint);
    c.blend(
        0.,
        0.,
        w,
        180.,
        0.,
        60.,
        &[
            (0., mix(tint, 0xff1a1d2e, 0.35)),
            (1., mix(tint, 0xff0b0d18, 0.82)),
        ],
    );
    c.glow(w * 0.8, 20., 110., fade(mix(tint, 0xffffffff, 0.3), 0.35));
    c.dot(w / 2., 38., 16., 0x26ffffff);
    c.icon(icon, w / 2., 38., 15., 0xffffffff);
    c.center(&label, w / 2., 69., w - 24., 13.5, 1, 0xd8ffffff);
    c.center(
        &value,
        w / 2.,
        100.,
        w - 20.,
        if value.len() > 8 { 25. } else { 33. },
        1,
        WHITE,
    );
    c.center(&detail, w / 2., 139., w - 22., 12.5, 0, 0xd0ffffff);
}
pub fn paint(c: &mut Canvas, t: &Tile, time: &DateTime<Local>) {
    let s = &t.spec;
    let k = t.kind();
    let old = c.dark;
    let dark = s.dark(NIGHT.get());
    let (w, high) = (s.wide(), s.high());
    let lent = std::mem::replace(&mut c.card, w);
    // Explicit colors below. Only community scripts still read this.
    c.dark = false;
    let st = c.save(0., 0., 1.);
    c.clip_box(0., 0., w, high);
    let world = s.world;
    c.realm = world;
    if world != Realm::Own {
        c.air.set(Some(crate::worlds::air(t, time)));
    }
    let own = world != Realm::Own && crate::scenes::paint(c, t, time);
    if own {
        // This one has a scene of its own.
    } else if t.page == 1 && two_faced(k) && !t.roomy() {
        back(c, t, time, w);
    } else {
        if t.roomy() && matches!(k, Custom | Community) {
            let back = [(0., 0xff2b2f3c), (1., 0xff1a1d27)];
            c.blend(0., 0., w, 180., 0., 90., &back);
        }
        match k {
            Clock => clock(c, time, s, dark),
            Weather => crate::weather::paint(c, t, time),
            Calendar => crate::calendar::paint(c, t, time, dark),
            Timer | Stopwatch => ring(c, t, time),
            Progress => progress(c, t, time),
            Stocks => crate::market::paint(c, t, time),
            Custom => crate::studio::paint(c, t, time),
            Community => {
                c.dark = dark;
                crate::community::paint(c, t, time);
                c.dark = false;
            }
            Photos => photo(c, t, time),
            Reminders => crate::todo::paint(c, t, time, dark),
            Battery => battery(c, t, time, dark),
            Memory => memory(c, t, dark),
            Note => note(c, t, time, dark),
            Quote => quote(c, t, time, dark),
            News => crate::news::paint(c, t, time),
            Messages => crate::inbox::paint(c, t, time, dark),
            Mail | Agenda | Meeting | Chats | Whatsapp => crate::social::paint(c, t, time, dark),
            Digital | World => digital(c, t, time),
            Wind | Sun | Moon | Forecast | Flip | Orbit | Aurora | Aquarium | Lava | Network
            | Year | Music => live::paint(c, t, time),
            Sketch => crate::sketch::paint(c, t),
            k if crate::more::mine(k) => crate::more::paint(c, t, time, dark),
            _ => crate::extras::paint(c, t, time),
        }
        let whole = crate::more::mine(k) || k == Custom && crate::studio::roams(s);
        if t.roomy() && !whole {
            crate::panel::paint(c, t, time, dark);
        }
    }
    c.air.set(None);
    c.realm = Realm::Own;
    if world != Realm::Own && !own {
        crate::worlds::develop(c, world, crate::worlds::chosen(s));
    }
    c.round_off(w, high, R);
    c.rim(
        w,
        high,
        R,
        if dark { 0x46ffffff } else { 0x70ffffff },
        if dark { 0x14ffffff } else { 0x18ffffff },
    );
    c.restore(st);
    c.dark = old;
    c.card = lent;
}
/// Cards that change face on a click melt into the new one. The rest move by themselves.
pub fn melts(k: crate::model::Kind) -> bool {
    !matches!(
        k,
        Reminders
            | Music
            | Aquarium
            | Water
            | Counter
            | Timer
            | Stopwatch
            | Picture
            | Dice
            | Custom
            | Community
            | Sketch
    )
}
const MELT: f32 = 280.;
/// Whether a tile still needs every frame after a click.
pub fn settling(t: &Tile, ms: i64) -> bool {
    if t.spec.motion == Motion::Still {
        return false;
    }
    (0..SETTLE).contains(&(ms - t.transition))
        || t.reel.at != t.reel.goal
        || t.kind() == Reminders && t.leave.iter().any(|v| *v > 0)
        || t.kind() == Orbit && crate::orbit::arriving(t, ms)
}
/// One finished card on its own surface.
pub fn card(t: &Tile, scale: f32, time: &DateTime<Local>) -> Canvas {
    let w = (t.spec.wide() * scale).round() as i32;
    let high = t.spec.high();
    let h = (high * scale).round() as i32;
    let mut c = Canvas::new(w, h, scale);
    paint(&mut c, t, time);
    let age = (time.timestamp_millis() - t.transition).clamp(0, 99999) as f32;
    let k = age / MELT;
    if t.roll != 0. {
        if let Some(old) = (t.was.0.as_ref()).filter(|o| {
            age < crate::stack::TURN
                && o.width == w
                && o.height == h
                && t.spec.motion != Motion::Still
        }) {
            // The old card leaves one way while the new one follows it.
            let e = ease_out(age / crate::stack::TURN);
            let way = t.roll.signum() * (h as f32 + 10. * scale);
            let both = Canvas::new(w, h, scale);
            both.over(old, 0, (-way * e).round() as i32, 1.);
            both.over(&c, 0, (way * (1. - e)).round() as i32, 1.);
            both.round_off(w as f32 / scale, high, R);
            c = both;
        }
        crate::stack::dots(&c, t, w as f32 / scale, age);
        return c;
    }
    if let Some(old) = t.was.0.as_ref().filter(|o| {
        (0.0..1.).contains(&k) && o.width == w && o.height == h && t.spec.motion != Motion::Still
    }) {
        c.over(old, 0, 0, 1. - smooth(0., 1., k));
    }
    let wide = w as f32 / scale;
    crate::stack::dots(&c, t, wide, age);
    if t.lit {
        c.dark = false;
        c.rect(0., 0., wide, high, R, 0x66101634);
        let y = high / 2.;
        c.rim(wide, high, R, 0xffffffff, 0xb0ffffff);
        c.rect(wide / 2. - 62., y - 18., 124., 36., 18., 0xffffffff);
        c.icon("\u{E81E}", wide / 2. - 38., y, 15., 0xff1a1e28);
        c.center(
            "Drop to stack",
            wide / 2. + 14.,
            y - 0.5,
            92.,
            13.,
            1,
            0xff1a1e28,
        );
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_fields_are_limited_to_supported_values() {
        let now = Local::now();
        let tomorrow = now.date_naive().succ_opt().unwrap();
        assert_eq!(
            live_text(&format!("{{time}} | {{days:{tomorrow}}} | {{other}}"), &now),
            format!("{} | 1 | {{other}}", now.format("%H:%M"))
        );
    }
}
