//! Widgets that are small living places: wind, sun, moon, water, light and time.
use crate::{
    draw::*,
    model::{Kind::*, Motion, Tile},
    sky::{self, hash, Sky},
    vitals, weather,
};
use chrono::{DateTime, Datelike, Duration, Local, Timelike};
use std::f32::consts::{PI, TAU};

/// Motion time for a tile. Still widgets hold one flattering pose.
pub fn beat(t: &Tile, now: &DateTime<Local>) -> f64 {
    if t.spec.motion == Motion::Still {
        1234.
    } else {
        sky::secs(now)
    }
}
/// 0 to 1 since the last click, for values that glide into place.
pub fn since(t: &Tile, now: &DateTime<Local>, ms: f32) -> f32 {
    if t.spec.motion == Motion::Still {
        return 1.;
    }
    ease_out((now.timestamp_millis() - t.transition) as f32 / ms)
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    match t.kind() {
        Wind => wind(c, t, now),
        Sun => sun(c, t, now),
        Moon => moon(c, t, now),
        Forecast => forecast(c, t, now),
        Flip => flip(c, t, now),
        Orbit => crate::orbit::paint(c, t, now),
        Aurora => aurora(c, t, now),
        Aquarium => crate::reef::paint(c, t, now),
        Lava => lava(c, t, now),
        Network => network(c, t),
        Year => year(c, t, now),
        Music if t.spec.span() == 1 => crate::media::small(
            c,
            (!t.spec.color.is_empty()).then(|| t.spec.accent(0)),
            beat(t, now),
            now.timestamp_millis(),
        ),
        Music => crate::media::paint(
            c,
            t.spec.style,
            (!t.spec.color.is_empty()).then(|| t.spec.accent(0)),
            beat(t, now),
            now.timestamp_millis(),
        ),
        _ => (),
    }
}
#[allow(clippy::too_many_arguments)]
fn turbine(c: &Canvas, x: f32, base: f32, h: f32, turn: f32, col: u32, shade: u32, haze: f32) {
    let top = base - h;
    // Fast blades leave a pale disc.
    c.dot(x, top, h * 0.58, fade(col, 0.06 * haze.clamp(0., 1.)));
    c.poly(
        &[
            (x - h * 0.022, top),
            (x + h * 0.022, top),
            (x + h * 0.045, base),
            (x - h * 0.045, base),
        ],
        shade,
    );
    for i in 0..3 {
        let st = c.spin(x, top, turn + i as f32 * 120.);
        c.poly(
            &[
                (0., 0.),
                (h * 0.05, -h * 0.12),
                (h * 0.022, -h * 0.56),
                (0., -h * 0.6),
                (-h * 0.014, -h * 0.12),
            ],
            col,
        );
        c.restore(st);
    }
    c.dot(x, top, h * 0.045, shade);
}
/// Turns per minute in a wind of `kmh`. Below about 9 km/h the blades only creep, as on a
/// real turbine, and from there every bit of wind makes them faster.
pub fn turning(kmh: f32) -> f32 {
    0.4 + 2.6 * smooth(2., 10., kmh) + 0.75 * (kmh - 8.).max(0.)
}
/// Rolling hills with turbines that turn at the pace of the wind.
pub fn farm(c: &Canvas, w: f32, s: &sky::Sky, far: &[(f32, f32, f32)], near: (f32, f32, f32)) {
    sky::heavens(c, w, 180., 132., s);
    // Air comes from the side the forecast says. North is away, so west is on the left.
    let from_east = (20.0..160.).contains(&s.dir);
    let flow = if from_east { -s.secs } else { s.secs };
    weather::streams(c, w, 34., 118., s.wind, flow, 0xffffffff);
    let hill = |y: f32, a: f32, o: f32| {
        let mut p = vec![(-2., 182.)];
        for i in 0..=(w / 4.) as i32 + 1 {
            let x = i as f32 * 4.;
            p.push((x, y - a * (x * 0.021 + o).sin()));
        }
        p.push((w + 4., 182.));
        p
    };
    c.poly_grad(
        &hill(138., 9., 0.4),
        125.,
        180.,
        sky::land(s, 0.5),
        sky::land(s, 0.3),
    );
    let white = mix(mix(0xff8f9cc9, 0xffffffff, s.light()), 0xffffdcc2, s.gold());
    let dim = mix(white, sky::land(s, 0.4), 0.3);
    // Nearly still in calm air, a blur in a storm. Gusts speed them up for a moment.
    let wind = s.wind as f64;
    let pace = turning(s.wind) as f64 * 6.;
    let way = if from_east { -1. } else { 1. };
    let spin = |k: f64, o: f64| {
        let gust = wind.min(60.) * 2. * (s.secs * 0.5 + o).sin();
        ((way * (s.secs * pace * k + gust) + o * 50.).rem_euclid(360.)) as f32
    };
    let haze = (wind as f32 - 30.) / 60.;
    for (i, (x, y, h)) in far.iter().enumerate() {
        let turn = spin(52. / *h as f64, i as f64 * 0.8);
        turbine(c, *x, *y, *h, turn, dim, mix(dim, 0xff25335c, 0.25), haze);
    }
    c.poly_grad(
        &hill(149., 8., 2.6),
        138.,
        182.,
        sky::land(s, 0.2),
        sky::land(s, 0.04),
    );
    let (x, y, h) = near;
    turbine(
        c,
        x,
        y,
        h,
        spin(0.72, 0.3),
        white,
        mix(white, 0xff25335c, 0.3),
        haze,
    );
    sky::falling(c, w, 180., s);
}
fn wind(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let f = &t.forecast;
    let ready = !f.city.is_empty();
    let s = weather::sky(t, now);
    let far = [
        (38., 134., 44.),
        (92., 138., 58.),
        (250., 133., 52.),
        (322., 139., 60.),
    ];
    let n = if c.card > 180. { 4 } else { 2 };
    farm(c, c.card, &s, &far[..n], (145., 152., 84.));
    let (v, unit) = weather::speed(t, if ready { f.wind } else { s.wind as f64 });
    c.cast(&v, 16., 37., 110., 38., 1, WHITE, 0);
    let w = c.measure(&v, 38., 1);
    c.cast(unit, 21. + w, 44., 60., 13., 1, 0xe0ffffff, 0);
    c.cast(
        &if ready {
            format!(
                "{}  ·  gusts {}",
                weather::compass(f.dir),
                weather::speed(t, f.gust).0
            )
        } else {
            "Right-click to set city".into()
        },
        16.,
        163.,
        150.,
        12.5,
        1,
        WHITE,
        0,
    );
}
fn hm(m: f32, twelve: bool) -> String {
    let m = m as i32 % 1440;
    if twelve {
        format!("{}:{:02}", (m / 60 + 11) % 12 + 1, m % 60)
    } else {
        format!("{:02}:{:02}", m / 60, m % 60)
    }
}
fn sun(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let f = &t.forecast;
    let s = weather::sky(t, now);
    let (rise, set, minute) = if f.city.is_empty() {
        let (a, b) = sky::SUN.get();
        (a, b, now.num_seconds_from_midnight() as f32 / 60.)
    } else {
        (
            f.rise,
            f.set,
            (now.timestamp() + f.offset).rem_euclid(86400) as f32 / 60.,
        )
    };
    let wide = c.card;
    sky::backdrop(c, wide, 180., &s);
    let hor = 112.;
    sky::stars(c, wide, hor, 1. - smooth(-0.3, -0.03, s.h), s.secs);
    // One full day as a wave, with daylight above the horizon.
    let day = set - rise;
    let path = |m: f32| {
        let d = (m - rise) / day;
        let y = if (0.0..=1.).contains(&d) {
            -62. * (d * PI).sin()
        } else {
            let n = (m - set).rem_euclid(1440.) / (1440. - day);
            24. * (n * PI).sin()
        };
        (8. + (wide - 16.) * m / 1440., hor + y)
    };
    let (x, y) = path(minute);
    if !s.night {
        c.glow(x, y, 70., fade(mix(0xfffff0c0, 0xffff8a4c, s.gold()), 0.6));
    }
    let water = mix(0xff081130, 0xff1d6aa5, s.light());
    c.blend(
        0.,
        hor,
        wide,
        68.,
        0.,
        90.,
        &[
            (0., fade(mix(water, s.colors()[2], 0.35), 0.93)),
            (1., fade(water, 0.97)),
        ],
    );
    let tm = s.secs as f32;
    for i in 0..15 {
        let k = i as f32 / 15.;
        let half = (4. + 15. * k) * (0.7 + 0.3 * (tm * 1.9 + i as f32 * 1.7).sin());
        let dx = (tm * 1.2 + i as f32 * 0.9).sin() * 3.;
        let col = mix(0xffffe9a8, 0xffff9a5c, s.gold());
        let on = if s.night { 0.16 } else { 0.62 };
        c.rect(
            x + dx - half,
            hor + 3. + k * 34.,
            half * 2.,
            1.5,
            0.75,
            fade(col, on * (1. - k)),
        );
    }
    let pts: Vec<_> = (0..=96).map(|i| path(i as f32 * 15.)).collect();
    c.stroke(&pts, 1.6, 0x48ffffff, true);
    let gone: Vec<_> = (0..=96)
        .map(|i| i as f32 * 15.)
        .filter(|m| *m < minute)
        .map(path)
        .chain([(x, y)])
        .collect();
    c.stroke(&gone, 2.4, fade(t.spec.accent(0xffffe08a), 0.95), true);
    c.line(0., hor, wide, hor, 0.8, 0x60ffffff);
    if s.night {
        sky::moon(c, x, y, 7.5, s.phase.clamp(0.2, 0.8), 1.);
    } else {
        sky::sun(c, x, y, 8.5, &Sky { cloud: 0., ..s });
    }
    let (name, wait) = if minute < rise {
        ("Sunrise", rise - minute)
    } else if minute < set {
        ("Sunset", set - minute)
    } else {
        ("Sunrise", rise + 1440. - minute)
    };
    c.cast(
        &format!("{name} in {}h {:02}m", wait as i32 / 60, wait as i32 % 60),
        16.,
        22.,
        150.,
        13.,
        1,
        WHITE,
        0,
    );
    c.cast("\u{E70E}", 14., 158., 14., 9., 3, 0xd0ffffff, 0);
    c.cast(&hm(rise, t.spec.twelve), 27., 157., 60., 13., 1, WHITE, 0);
    c.cast("\u{E70D}", wide - 25., 158., 14., 9., 3, 0xd0ffffff, 0);
    c.cast(
        &hm(set, t.spec.twelve),
        wide - 88.,
        157.,
        59.,
        13.,
        1,
        WHITE,
        2,
    );
}
fn moon(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let secs = beat(t, now);
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        70.,
        &[(0., 0xff070a1e), (0.6, 0xff141a42), (1., 0xff2b2a63)],
    );
    c.glow(c.card - 30., 150., 110., 0x405b3f9c);
    sky::stars(c, c.card, 124., 0.95, secs);
    // Tap to look a day further along the cycle.
    let ahead = t.count.rem_euclid(30);
    let day = now.timestamp() + ahead * 86400;
    let phase = sky::moon_phase(day);
    let before = sky::moon_phase(day - 86400);
    let k = if ahead > 0 { since(t, now, 600.) } else { 1. };
    let step = (phase - before).rem_euclid(1.);
    let shown = (before + step * k).rem_euclid(1.);
    let bob = (secs * 0.5).sin() as f32 * 1.2;
    sky::moon(c, 90., 73. + bob, 43., shown, 1.);
    let lit = 50. * (1. - (shown * TAU).cos());
    c.center(sky::phase_name(phase), 90., 137., 170., 15., 1, WHITE);
    let full = ((0.5 - phase).rem_euclid(1.) * 29.53).round() as i32;
    let detail = if ahead > 0 {
        format!(
            "{}  ·  {lit:.0}% lit",
            (*now + Duration::days(ahead)).format("%a, %b %-d")
        )
    } else if full == 0 {
        format!("{lit:.0}% lit")
    } else {
        format!("{lit:.0}% lit  ·  full in {full}d")
    };
    c.center(&detail, 90., 157., 170., 12., 0, 0xffb9c4ee);
}
/// The square forecast: the next hours as a short list with bars for warm and cold.
fn hourly(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let f = &t.forecast;
    let s = weather::sky(t, now);
    sky::backdrop(c, 180., 180., &s);
    sky::stars(c, 180., 150., (1. - s.light()) * (1. - s.cloud), s.secs);
    sky::clouds(c, 180., 150., &s, false);
    c.rect(0., 0., 180., 180., 0., 0x48081430);
    if f.hours.len() < 4 {
        c.cast("Next hours", 16., 27., 150., 15., 1, WHITE, 0);
        let set = !t.spec.text.is_empty();
        let (a, b) = if set {
            ("Looking", "outside…")
        } else {
            ("Right-click to", "set your city")
        };
        c.cast(a, 16., 130., 150., 14., 1, WHITE, 0);
        return c.cast(b, 16., 149., 150., 14., 1, WHITE, 0);
    }
    c.cast(&f.city, 16., 23., 150., 13.5, 1, WHITE, 0);
    let all: Vec<_> = f.hours.iter().step_by(2).take(6).collect();
    let lo = all.iter().map(|h| h.temp).fold(f64::MAX, f64::min);
    let hi = all.iter().map(|h| h.temp).fold(f64::MIN, f64::max);
    let accent = t.spec.accent(0xffffd27a);
    for (i, h) in all.iter().enumerate() {
        let y = 47. + i as f32 * 22.4;
        let m = (h.at + f.offset).rem_euclid(86400) as f32 / 60.;
        let label = if i == 0 {
            "Now".into()
        } else {
            weather::clock(t, h.at)
        };
        c.cast(&label, 16., y, 42., 11.5, 1, 0xe8ffffff, 0);
        weather::symbol(c, 66., y, 15., h.code, m < f.rise || m > f.set);
        let k = ((h.temp - lo) / (hi - lo).max(1.)) as f32;
        c.rect(84., y - 2., 46., 4., 2., 0x38ffffff);
        c.rect(
            84.,
            y - 2.,
            8. + 38. * k,
            4.,
            2.,
            mix(0xff8fc7ff, accent, k),
        );
        c.cast(
            &weather::degrees(t, h.temp),
            126.,
            y,
            40.,
            12.5,
            1,
            WHITE,
            2,
        );
    }
}
fn forecast(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    if t.spec.span() == 1 {
        return hourly(c, t, now);
    }
    let f = &t.forecast;
    let s = weather::sky(t, now);
    // No sun here. It would shine through the numbers.
    sky::backdrop(c, 380., 180., &s);
    let dark = (1. - s.light()) * (1. - s.cloud);
    sky::stars(c, 380., 150., dark, s.secs);
    sky::clouds(c, 380., 150., &s, false);
    sky::falling(c, 380., 180., &s);
    c.rect(0., 0., 380., 180., 0., 0x38081430);
    if f.hours.len() < 4 {
        c.cast("Next hours", 20., 27., 200., 16., 1, WHITE, 0);
        // A quiet placeholder curve until a city is known.
        let pts: Vec<_> = (0..=12)
            .map(|i| {
                let x = i as f32 * 32.;
                (x, 104. - 20. * (x * 0.017 + (s.secs * 0.35) as f32).sin())
            })
            .collect();
        c.stroke(&pts, 2.4, 0x80ffffff, true);
        c.cast(
            if t.spec.text.is_empty() {
                "Right-click to set your city"
            } else {
                "Looking outside…"
            },
            20.,
            152.,
            300.,
            14.,
            1,
            WHITE,
            0,
        );
        return;
    }
    c.cast(&f.city, 20., 22., 220., 14., 1, WHITE, 0);
    c.cast(
        &format!(
            "H {}   L {}",
            weather::degrees(t, f.high),
            weather::degrees(t, f.low)
        ),
        220.,
        22.,
        140.,
        12.5,
        0,
        0xe8ffffff,
        2,
    );
    let hours = &f.hours[..f.hours.len().min(9)];
    let lo = hours.iter().map(|h| h.temp).fold(f64::MAX, f64::min);
    let hi = hours.iter().map(|h| h.temp).fold(f64::MIN, f64::max);
    let gap = (hi - lo).max(2.);
    let at = |i: usize| {
        (
            26. + i as f32 * 328. / (hours.len() - 1) as f32,
            128. - 34. * ((hours[i].temp - lo) / gap) as f32,
        )
    };
    let pts: Vec<_> = (0..hours.len()).map(at).collect();
    let accent = t.spec.accent(0xffffd27a);
    let curve = spline(&pts, 8);
    let mut area = vec![(pts[0].0, 152.)];
    area.extend(&curve);
    area.push((pts[pts.len() - 1].0, 152.));
    c.poly_grad(&area, 88., 152., fade(accent, 0.5), fade(accent, 0.));
    c.stroke(&curve, 2.4, accent, false);
    for (i, h) in hours.iter().enumerate() {
        let (x, y) = pts[i];
        let m = (h.at + f.offset).rem_euclid(86400) as f32 / 60.;
        weather::symbol(c, x, 53., 20., h.code, m < f.rise || m > f.set);
        c.cast(
            &weather::degrees(t, h.temp),
            x - 20.,
            y - 13.,
            42.,
            13.,
            1,
            WHITE,
            1,
        );
        if i == 0 {
            let p = (s.secs * 0.6).fract() as f32;
            c.dot(x, y, 4. + 7. * p, fade(accent, 0.5 * (1. - p)));
        }
        c.dot(x, y, if i == 0 { 4. } else { 2.6 }, 0xffffffff);
        if h.rain >= 20. {
            let k = h.rain as f32 / 100.;
            c.rect(x - 3., 154. - 12. * k, 6., 12. * k, 2., 0xa06cc0ff);
        }
        let label = if i == 0 {
            "Now".into()
        } else {
            weather::clock(t, h.at)
        };
        c.cast(&label, x - 22., 165., 44., 11.5, 1, 0xe0ffffff, 1);
    }
}
/// Catmull-Rom through the points, so fills and strokes share one outline.
pub fn spline(p: &[(f32, f32)], steps: usize) -> Vec<(f32, f32)> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let mut out = vec![p[0]];
    for i in 0..p.len() - 1 {
        let a = p[i.saturating_sub(1)];
        let (b, d) = (p[i], p[i + 1]);
        let e = p[(i + 2).min(p.len() - 1)];
        for j in 1..=steps {
            let t = j as f32 / steps as f32;
            let y = 0.5
                * (2. * b.1
                    + (d.1 - a.1) * t
                    + (2. * a.1 - 5. * b.1 + 4. * d.1 - e.1) * t * t
                    + (3. * b.1 - a.1 - 3. * d.1 + e.1) * t * t * t);
            out.push((b.0 + (d.0 - b.0) * t, y));
        }
    }
    out
}
/// The light a color reflects back at the viewer.
fn white_hint(c: u32) -> u32 {
    mix(c, 0xffffffff, 0.7)
}
fn flip(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let light = t.spec.theme == crate::model::Theme::Light;
    // Background, card, ink and the color of the glow.
    let look = |a: u32, b: u32, ink: u32, glow: u32| {
        if light {
            let white = 0xffffffff;
            (
                [mix(a, white, 0.72), mix(b, white, 0.5)],
                [white, mix(a, white, 0.86)],
                mix(b, 0xff10121a, 0.55),
                glow,
            )
        } else {
            (
                [mix(a, b, 0.25), mix(b, 0xff05060c, 0.45)],
                [mix(a, white_hint(a), 0.16), mix(a, b, 0.6)],
                ink,
                glow,
            )
        }
    };
    let (bg, card, ink, glow) = match t.spec.style % 7 {
        1 => look(0xffe2603c, 0xff7a1f3d, 0xfffff1e2, 0xffffb35c),
        2 => look(0xff1797a6, 0xff0d3a63, 0xffeafdff, 0xff6ff0e0),
        3 => look(0xff8a58e0, 0xff35206f, 0xfffbf3ff, 0xffff9df0),
        4 => look(0xffe5688f, 0xff7c2450, 0xfffff3f6, 0xffffc7a0),
        5 => look(0xff3f8f5f, 0xff123c33, 0xfff3ffe9, 0xffd8f27a),
        6 => {
            // Dawn, noon, dusk and night, in step with the real sky.
            let [top, mid, low] = Sky::local(now).colors();
            look(
                mix(mid, top, 0.4),
                mix(top, 0xff10163a, 0.45),
                0xfffffaf2,
                low,
            )
        }
        _ if light => (
            [0xffe8eaf1, 0xffc9cedb],
            [0xffffffff, 0xffeceff5],
            0xff20242f,
            0xffff9a5c,
        ),
        _ => (
            [0xff23252f, 0xff0e0f15],
            [0xff3a3d4a, 0xff22242e],
            0xfff4f5fa,
            0xffff9a5c,
        ),
    };
    let small = t.spec.span() == 1;
    c.blend(0., 0., c.card, 180., 0., 90., &[(0., bg[0]), (1., bg[1])]);
    let glow = t.spec.accent(glow);
    c.glow(
        c.card / 2.,
        10.,
        190.,
        fade(glow, if t.spec.style == 0 { 0.14 } else { 0.3 }),
    );
    let digits = |d: DateTime<Local>| {
        let h = if t.spec.twelve {
            (d.hour() + 11) % 12 + 1
        } else {
            d.hour()
        };
        [h / 10, h % 10, d.minute() / 10, d.minute() % 10]
    };
    let fresh = digits(*now);
    let old = digits(*now - Duration::minutes(1));
    let age = now.second() as f32 + now.timestamp_subsec_millis() as f32 / 1000.;
    for i in 0..4 {
        // The square has the hours above the minutes.
        let (x, y, w, h) = if small {
            let (col, row) = ((i % 2) as f32, (i / 2) as f32);
            (17. + col * 75., 13. + row * 79., 71., 75.)
        } else {
            let gap = if i > 1 { 20. } else { 0. };
            (24. + i as f32 * 80. + gap, 26., 72., 106.)
        };
        let mid = y + h / 2.;
        // Digits fall one after another, from the right.
        let p = if t.spec.motion == Motion::Still || fresh[i] == old[i] {
            1.
        } else {
            smooth(0., 1., (age - (3 - i) as f32 * 0.09) / 0.55)
        };
        let half = |c: &mut Canvas, n: u32, top: bool, dim: f32| {
            let st = c.save(0., 0., 1.);
            c.clip_box(x, if top { y } else { mid }, w, h / 2.);
            c.blend(
                x,
                y,
                w,
                h,
                13.,
                90.,
                &[
                    (0., card[0]),
                    (0.5, mix(card[0], card[1], 0.5)),
                    (0.501, card[0]),
                    (1., card[1]),
                ],
            );
            c.center(
                &n.to_string(),
                x + w / 2. + 0.5,
                y + h / 2. + if small { 9. } else { 13. },
                w,
                if small { 69. } else { 96. },
                6,
                ink,
            );
            if dim > 0. {
                c.rect(x, y, w, h, 13., fade(0xff000000, dim));
            }
            c.restore(st);
        };
        c.rect(x - 1., y + 4., w + 2., h + 1., 14., 0x38000000);
        half(c, fresh[i], true, 0.);
        half(c, if p < 1. { old[i] } else { fresh[i] }, false, 0.);
        if p < 0.5 {
            let st = c.squash(mid, (p * PI).cos());
            half(c, old[i], true, p * 0.8);
            c.restore(st);
        } else if p < 1. {
            let st = c.squash(mid, -(p * PI).cos());
            half(c, fresh[i], false, (1. - p) * 0.8);
            c.restore(st);
        }
        c.rect(x, mid - 0.8, w, 1.6, 0., fade(bg[1], 0.9));
        c.rect(x - 2., mid - 6., 4., 12., 2., bg[1]);
        c.rect(x + w - 2., mid - 6., 4., 12., 2., bg[1]);
    }
    if small {
        return;
    }
    c.dot(190., 65., 4., glow);
    c.dot(190., 93., 4., glow);
    let soft = fade(ink, 0.72);
    c.label(&now.format("%A").to_string(), 25., 157., 150., 14., 1, soft);
    c.text(
        &if t.spec.twelve {
            now.format("%B %-d   ·   %p").to_string()
        } else {
            now.format("%B %-d").to_string()
        },
        200.,
        157.,
        156.,
        14.,
        1,
        soft,
        2,
    );
}
fn aurora(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let secs = beat(t, now);
    let s = secs as f32;
    let wide = c.card;
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        90.,
        &[
            (0., 0xff040819),
            (0.55, 0xff0c1d3d),
            (0.8, 0xff15405a),
            (1., 0xff0b1c33),
        ],
    );
    sky::stars(c, wide, 120., 1., secs);
    let hue = t.count.rem_euclid(3) as usize;
    let (low, high) = [
        (0xff5dffb0, 0xffa35cff),
        (0xff62e6ff, 0xfff05cc8),
        (0xffffd36a, 0xffff5a7e),
    ][hue];
    let low = t.spec.accent(low);
    // Curtains are computed once per column, then shaded per pixel.
    let columns: Vec<[(f32, f32); 3]> = (0..=wide as usize * 2 + 2)
        .map(|i| {
            let u = i as f32 / 2.;
            std::array::from_fn(|k| {
                let q = k as f32;
                let y = 74.
                    + 13. * q
                    + 15. * (u * 0.024 + s * 0.23 + q * 2.1).sin()
                    + 7. * (u * 0.061 - s * 0.37 + q).sin();
                let ray = 0.62
                    + 0.22 * (u * 0.42 + 3. * (u * 0.05 + s * 0.4).sin() + q * 4.).sin()
                    + 0.16 * (u * 0.93 - s * 0.9 + q).sin();
                let drift = 0.5 + 0.5 * (u * 0.019 - s * 0.16 + q * 1.8).sin();
                (y, ray * (0.35 + 0.65 * drift))
            })
        })
        .collect();
    // How light fades above and below a curtain, every quarter of a unit.
    let fall: [(f32, f32); 1024] = std::array::from_fn(|i| {
        let d = i as f32 / 4. - 64.;
        let light = if d > 0. {
            (-d / 30.).exp()
        } else {
            (d / 3.6).exp()
        };
        (light, (d / 62.).clamp(0., 1.))
    });
    let tones: [u32; 65] = std::array::from_fn(|i| mix(low, high, i as f32 / 64. * 1.5));
    let tone = |v: f32, col: &[(f32, f32); 3], strong: f32| {
        let (mut sum, mut up) = (0., 0.);
        for (y, k) in col {
            let at = ((y - v + 64.) * 4.) as i32;
            if at < 0 {
                continue;
            }
            let (light, high) = fall[at.min(1023) as usize];
            sum += light * k;
            up += light * k * high;
        }
        if sum < 0.004 {
            return 0;
        }
        let i = (up / sum * 64.) as usize;
        fade(tones[i.min(64)], sum.min(1.) * strong)
    };
    // Curtains change slowly sideways, so neighbors share a color.
    let last = std::cell::Cell::new((usize::MAX, 0., 0));
    let end = columns.len() - 2;
    c.shade(0., 0., wide, 138., |u, v| {
        let i = (u / 1.5) as usize;
        let (at, row, col) = last.get();
        if at == i && row == v {
            return col;
        }
        let col = tone(v, &columns[(i * 3 + 1).min(end)], 0.86);
        last.set((i, v, col));
        col
    });
    let ridge = |y: f32, a: f32, o: f32, flip: f32| {
        let mut p = vec![(-2., 137.)];
        for i in 0..=(wide / 3.) as i32 + 1 {
            let x = i as f32 * 3.;
            let h = a
                * ((x * 0.05 + o).sin()
                    + 0.5 * (x * 0.13 + o * 2.).sin()
                    + 0.25 * (x * 0.41).sin());
            p.push((x, 137. + (y - h - 137.) * flip));
        }
        p.push((wide + 4., 137.));
        p
    };
    c.poly(&ridge(117., 8., 0.6, 1.), 0xff0e2440);
    c.poly(&ridge(127., 5., 2.9, 1.), 0xff061225);
    // The lake mirrors the light, with ripples.
    c.blend(
        0.,
        137.,
        wide,
        43.,
        0.,
        90.,
        &[(0., 0xff143650), (1., 0xff061021)],
    );
    let ripples: [f32; 173] = std::array::from_fn(|i| {
        let v = 137. + i as f32 / 4.;
        (v * 1.7 + s * 2.1).sin() * 1.6 + (v * 0.6 - s * 1.3).sin() * 1.4
    });
    c.shade(0., 137., wide, 43., |u, v| {
        let ripple = ripples[(((v - 137.) * 4.) as usize).min(172)];
        let col = &columns[(((u + ripple).clamp(0., wide) * 2.) as usize).min(end)];
        let dim = 0.5 * (1. - (v - 137.) / 60.);
        tone(137. - (v - 137.) * 1.7, col, dim)
    });
    c.poly(&ridge(127., 5., 2.9, -0.55), 0x90061225);
    c.line(0., 137.3, wide, 137.3, 0.8, 0x30bfe9ff);
}
fn lava(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let s = beat(t, now) as f32;
    let (hot, deep, night) = [
        (0xffffb347, 0xffff3d68, 0xff2a0d3d),
        (0xff6ff7e0, 0xff2f6bff, 0xff0a1440),
        (0xffffa5f5, 0xff7a3dff, 0xff180b3c),
        (0xfff2ff7a, 0xff2fbf5b, 0xff06281f),
        (0xffffc2cf, 0xffff3f7f, 0xff33091f),
        (0xfffff0a8, 0xffe8912a, 0xff2b1606),
        (0xfff4fdff, 0xff58b7f0, 0xff0b2340),
        (0xfffafafa, 0xff8b91a3, 0xff14161d),
    ][t.spec.style as usize % 8];
    // One custom color carries the whole lamp.
    let (hot, deep, night) = if t.spec.color.is_empty() {
        (hot, deep, night)
    } else {
        let a = t.spec.accent(deep);
        (mix(a, 0xffffffff, 0.6), a, mix(a, 0xff05060f, 0.84))
    };
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        90.,
        &[
            (0., mix(night, 0xff000000, 0.35)),
            (1., mix(night, deep, 0.34)),
        ],
    );
    let wide = c.card;
    c.glow(wide / 2., 190., wide / 1.2, fade(deep, 0.5));
    let many = if wide > 180. { 15 } else { 8 };
    let blob = |i: usize| {
        let q = i as f32;
        let speed = 0.16 + 0.11 * hash(i as u32 + 3);
        let r = 15. + 15. * hash(i as u32 + 17);
        let y = 90. + 82. * (s * speed + q * 2.4).sin();
        // In a wide lamp every other blob keeps to its own half.
        let mid = if wide > 180. {
            92. + 196. * (i % 2) as f32
        } else {
            90.
        };
        let x = mid + 48. * (s * speed * 0.61 + q * 1.7).sin() + 10. * (q * 5.).cos();
        (x, y, r * r)
    };
    let blobs: Vec<(f32, f32, f32)> = (0..many).map(blob).collect();
    // The field is smooth, so a coarse grid carries it and pixels blend between its corners.
    const H: usize = 61;
    let n = (wide / 3.) as usize + 2;
    let field: Vec<[f32; 3]> = (0..n * H)
        .map(|i| {
            let (u, v) = ((i % n) as f32 * 3., (i / n) as f32 * 3.);
            // Pools of wax rest at both ends.
            let mut f = 300. / ((184. - v).max(1.)).powi(2) + 130. / (v + 6.).powi(2);
            let (mut gx, mut gy) = (0., 0.);
            for (x, y, r) in &blobs {
                let (dx, dy) = (u - x, v - y);
                let d = dx * dx + dy * dy + 1.;
                let k = r / d;
                f += k;
                gx -= k * dx / d;
                gy -= k * dy / d;
            }
            [f, gx, gy]
        })
        .collect();
    let bases: [u32; 91] =
        std::array::from_fn(|i| mix(hot, deep, (i as f32 / 90. * 0.85 + 0.1).clamp(0., 1.)));
    let line = std::cell::RefCell::new((-1., vec![[0f32; 3]; n]));
    let last = n as f32 - 1.01;
    c.shade(0., 0., wide, 180., |u, v| {
        let mut line = line.borrow_mut();
        if line.0 != v {
            let g = (v / 3.).clamp(0., 59.99);
            let (at, q) = (g as usize * n, g.fract());
            line.0 = v;
            for (i, to) in line.1.iter_mut().enumerate() {
                let (a, b) = (&field[at + i], &field[at + n + i]);
                *to = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * q);
            }
        }
        let g = (u / 3.).clamp(0., last);
        let (a, b) = (&line.1[g as usize], &line.1[g as usize + 1]);
        let p = g.fract();
        let part = |k: usize| a[k] + (b[k] - a[k]) * p;
        let f = part(0);
        let k = smooth(0.94, 1.04, f);
        if k <= 0. {
            let halo = smooth(0.35, 0.96, f);
            return fade(deep, halo * 0.34);
        }
        if f >= 1.9 {
            return bases[(v / 2.) as usize];
        }
        let (gx, gy) = (part(1), part(2));
        let n = (gx * gx + gy * gy).sqrt().max(1e-5);
        let edge = 1. - smooth(1., 1.9, f);
        let light = (gx * 0.45 + gy * 0.89) / n * edge;
        let base = bases[(v / 2.) as usize];
        let lit = if light > 0. {
            mix(base, 0xffffffff, light * 0.42)
        } else {
            mix(base, night, -light * 0.5)
        };
        fade(lit, k)
    });
}
/// A filled trace of recent samples. `up` of -1 hangs it below the base line.
pub fn trace(
    c: &Canvas,
    log: &std::collections::VecDeque<f32>,
    top: f32,
    x: f32,
    w: f32,
    base: f32,
    h: f32,
    up: f32,
    col: u32,
) {
    let n = log.len();
    if n < 2 {
        c.line(x, base, x + w, base, 1.4, fade(col, 0.6));
        return;
    }
    let step = w / (vitals::SPAN - 1) as f32;
    let pts: Vec<_> = log
        .iter()
        .enumerate()
        .map(|(i, v)| {
            (
                x + w - (n - 1 - i) as f32 * step,
                base - up * h * (v / top).clamp(0., 1.),
            )
        })
        .collect();
    let mut area = vec![(pts[0].0, base)];
    area.extend(&pts);
    area.push((x + w, base));
    let (a, b) = if up > 0. {
        (base - h, base)
    } else {
        (base, base + h)
    };
    let (p, q) = if up > 0. { (0.55, 0.03) } else { (0.03, 0.55) };
    c.poly_grad(&area, a, b, fade(col, p), fade(col, q));
    c.stroke(&pts, 1.9, col, false);
    let (u, v) = pts[n - 1];
    c.glow(u, v, 10., fade(col, 0.8));
    c.dot(u, v, 2.6, 0xffffffff);
}
fn network(c: &mut Canvas, t: &Tile) {
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        60.,
        &[(0., 0xff0f1b33), (1., 0xff0a0f1f)],
    );
    c.glow(150., 60., 100., 0x2a3ad0ff);
    let down = t.spec.accent(0xff45d7ff);
    let up = 0xffff7ac0;
    vitals::get(|v| {
        for (x, col, icon, value) in [(16., down, "\u{E74B}", v.down), (98., up, "\u{E74A}", v.up)]
        {
            let (n, unit) = vitals::rate(value);
            c.label(icon, x, 25., 14., 11., 3, col);
            c.label(unit, x + 15., 24., 60., 11., 1, 0xffa9b8d8);
            c.label(&n, x - 1., 49., 76., 25., 1, WHITE);
        }
        let top = v
            .down_log
            .iter()
            .chain(&v.up_log)
            .fold(48. * 1024., |a: f32, b| a.max(*b))
            * 1.12;
        for y in [78., 101., 147.] {
            c.line(14., y, c.card - 14., y, 0.7, 0x12ffffff);
        }
        trace(c, &v.down_log, top, 14., c.card - 28., 124., 46., 1., down);
        trace(c, &v.up_log, top, 14., c.card - 28., 126., 36., -1., up);
    });
}
fn year(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let accent = t.spec.accent(0xffff8a5c);
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        70.,
        &[(0., 0xff23223a), (1., 0xff100f1c)],
    );
    c.glow(20., 10., 120., fade(accent, 0.22));
    let today = now.ordinal0();
    let n = chrono::NaiveDate::from_ymd_opt(now.year(), 12, 31).map_or(365, |d| d.ordinal());
    let p = (today as f32 + now.num_seconds_from_midnight() as f32 / 86400.) / n as f32;
    c.label(&now.year().to_string(), 16., 27., 80., 22., 1, WHITE);
    c.text(
        &format!("{:.0}%", p * 100.),
        100.,
        27.,
        64.,
        17.,
        1,
        accent,
        2,
    );
    for i in 0..n {
        let x = 19.5 + (i % 21) as f32 * 7.05;
        let y = 52. + (i / 21) as f32 * 5.95;
        if i < today {
            c.dot(x, y, 1.9, mix(accent, 0xffffd58a, i as f32 / n as f32));
        } else if i == today {
            c.glow(x, y, 11., fade(0xffffffff, 0.8));
            c.dot(x, y, 2.9, 0xffffffff);
        } else {
            c.dot(x, y, 1.5, 0x30ffffff);
        }
    }
    let rest = n - 1 - today;
    c.label(
        &if rest == 0 {
            "Last day of the year".into()
        } else {
            format!("{rest} days to go")
        },
        16.,
        165.,
        150.,
        12.,
        1,
        0xffb9b7d0,
    );
}
