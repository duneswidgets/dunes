//! Three worlds any widget can live in. Dusk is lamplight over still water, Print is cut paper
//! and four inks, Metro is a board of small lights. A world grades every color of a card into
//! its own inks, changes the lettering and lets something happen behind the words.
//! The widgets that deserve a scene of their own get one in `scenes`.
use crate::{
    draw::*,
    model::{Kind::*, Motion, Realm, Tile},
    sky::hash,
};
use chrono::{DateTime, Local};
use std::{cell::RefCell, f32::consts::TAU};

/// The inks of a world, for scenes that paint with them directly.
#[derive(Clone, Copy)]
pub struct Inks {
    pub realm: Realm,
    /// Top and bottom of the card.
    pub ground: [u32; 2],
    pub ink: u32,
    pub soft: u32,
    pub warm: u32,
    pub cool: u32,
    /// Quiet surfaces such as an empty track.
    pub faint: u32,
    /// The darkest shape of a landscape.
    pub deep: u32,
}
pub fn inks(realm: Realm, dark: bool, accent: Option<u32>) -> Inks {
    let mut k = match (realm, dark) {
        (Realm::Print, false) => Inks {
            realm,
            ground: [0xfffff3da, 0xfff6dfb6],
            ink: 0xff143e40,
            soft: 0xff5f7568,
            warm: 0xffcf3f26,
            cool: 0xff1b7566,
            faint: 0x2a143e40,
            deep: 0xff143e40,
        },
        (Realm::Print, true) => Inks {
            realm,
            ground: [0xff1b5450, 0xff103739],
            ink: 0xfffff0d2,
            soft: 0xffb9ccb2,
            warm: 0xfff56a42,
            cool: 0xff8cc7ab,
            faint: 0x30fff0d2,
            deep: 0xff0a2628,
        },
        (Realm::Metro, _) => Inks {
            realm,
            ground: [0xff142a32, 0xff060f15],
            ink: 0xfff4fffc,
            soft: 0xff93adb1,
            warm: 0xffffad4a,
            cool: 0xff5df0d8,
            faint: 0x26b8fff2,
            deep: 0xff030a0e,
        },
        _ => Inks {
            realm,
            ground: [0xff3d6184, 0xff101c3a],
            ink: 0xfffff6ea,
            soft: 0xffb4c6dc,
            warm: 0xffffb678,
            cool: 0xff8fdcf7,
            faint: 0x2cdcecff,
            deep: 0xff0a1229,
        },
    };
    if let Some(a) = accent {
        k.warm = a;
    }
    k
}

type Ramp = [[u16; 3]; 256];
struct Grade {
    key: (Realm, u32),
    plain: Ramp,
    cool: Ramp,
    warm: Ramp,
}
thread_local! {
    static GRADES: RefCell<Vec<Box<Grade>>> = const { RefCell::new(Vec::new()) };
}
pub fn relax() {
    GRADES.take();
}
fn ramp(stops: &[(f32, u32)]) -> Ramp {
    std::array::from_fn(|i| {
        let c = crate::fill::along(stops, i as f32 / 255.);
        [
            (c & 255) as u16,
            (c >> 8 & 255) as u16,
            (c >> 16 & 255) as u16,
        ]
    })
}
fn light(c: u32) -> f32 {
    ((c >> 16 & 255) * 77 + (c >> 8 & 255) * 150 + (c & 255) * 29) as f32 / 65280.
}
fn grade(realm: Realm, accent: Option<u32>) -> Box<Grade> {
    let (plain, cool, mut warm): (Vec<_>, Vec<_>, Vec<_>) = match realm {
        Realm::Print => (
            vec![
                (0., 0xff0f3336),
                (0.2, 0xff1b484a),
                (0.5, 0xff6f8677),
                (0.8, 0xffe3d3ae),
                (0.93, 0xfff8e6c2),
                (1., 0xfffff4dc),
            ],
            vec![
                (0., 0xff0d3034),
                (0.3, 0xff14605a),
                (0.5, 0xff1f8070),
                (0.75, 0xff8fbfa4),
                (1., 0xfff3f0d4),
            ],
            vec![
                (0., 0xff3a1414),
                (0.3, 0xff9c2a1c),
                (0.5, 0xffd8452a),
                (0.7, 0xfff58a4b),
                (0.86, 0xfffbc88a),
                (1., 0xfffff2d6),
            ],
        ),
        Realm::Metro => (
            vec![
                (0., 0xff050c12),
                (0.15, 0xff10232b),
                (0.35, 0xff35505a),
                (0.65, 0xffa5bcc0),
                (1., 0xfff4fffc),
            ],
            vec![
                (0., 0xff04141a),
                (0.3, 0xff0f6b66),
                (0.55, 0xff2fc9b0),
                (0.75, 0xff69f3dc),
                (1., 0xffe6fffa),
            ],
            vec![
                (0., 0xff1a0d05),
                (0.3, 0xff7d4310),
                (0.55, 0xfff08a24),
                (0.72, 0xffffad4a),
                (1., 0xfffff0d0),
            ],
        ),
        _ => (
            vec![
                (0., 0xff0b1430),
                (0.15, 0xff1a2d50),
                (0.35, 0xff43607f),
                (0.65, 0xffa9bdd2),
                (1., 0xfffff6ea),
            ],
            vec![
                (0., 0xff0a1430),
                (0.25, 0xff1d4270),
                (0.5, 0xff3f8fbe),
                (0.75, 0xff8adcf7),
                (1., 0xffeafaff),
            ],
            vec![
                (0., 0xff1c1230),
                (0.25, 0xff5b3350),
                (0.5, 0xffd97a56),
                (0.72, 0xffffb678),
                (1., 0xfffff0d8),
            ],
        ),
    };
    if let Some(a) = accent {
        let l = light(a).clamp(0.15, 0.85);
        warm = vec![
            (0., mix(a, 0xff05070f, 0.86)),
            (l, a),
            (1., mix(a, 0xffffffff, 0.88)),
        ];
    }
    Box::new(Grade {
        key: (realm, accent.unwrap_or(0)),
        plain: ramp(&plain),
        cool: ramp(&cool),
        warm: ramp(&warm),
    })
}
/// Turn every pixel of a finished card into the inks of a world. Light stays light and dark
/// stays dark, so whatever could be read before can be read after.
pub fn develop(c: &Canvas, realm: Realm, accent: Option<u32>) {
    develop_from(c, 0., realm, accent)
}
/// Only what lies to the right of `x`.
pub fn develop_from(c: &Canvas, x: f32, realm: Realm, accent: Option<u32>) {
    c.flush();
    let from = ((x * c.zoom()) as usize).min(c.width as usize);
    GRADES.with_borrow_mut(|all| {
        let key = (realm, accent.unwrap_or(0));
        let i = all.iter().position(|g| g.key == key).unwrap_or_else(|| {
            all.truncate(5);
            all.insert(0, grade(realm, accent));
            0
        });
        let g = &all[i];
        let n = (c.width * c.height * 4) as usize;
        let px = unsafe { std::slice::from_raw_parts_mut(c.bits, n) };
        let mut last = ([0u8; 4], [0u8; 4]);
        let rows = px
            .as_chunks_mut::<4>()
            .0
            .chunks_mut(c.width.max(1) as usize);
        for p in rows.flat_map(|r| &mut r[from..]) {
            if p[3] == 0 {
                continue;
            }
            // Neighbors are often the same.
            if *p == last.0 {
                *p = last.1;
                continue;
            }
            let was = *p;
            let [b, gr, r] = [p[0] as i32, p[1] as i32, p[2] as i32];
            let l = ((r * 77 + gr * 150 + b * 29) >> 8) as usize & 255;
            let chroma = r.max(gr).max(b) - r.min(gr).min(b);
            let strong = ((chroma - 14) * 5).clamp(0, 256) as u32;
            let hot = ((r - b) * 4 + (r - gr) * 2 + 96).clamp(0, 256) as u32;
            for j in 0..3 {
                let hue = (g.cool[l][j] as u32 * (256 - hot) + g.warm[l][j] as u32 * hot) >> 8;
                let v = (g.plain[l][j] as u32 * (256 - strong) + hue * strong) >> 8;
                p[j] = (v * was[3] as u32 / 255) as u8;
            }
            last = (was, *p);
        }
    });
}

/// What moves behind the words of a card.
#[derive(Clone, Copy, Debug)]
pub struct Air {
    pub realm: Realm,
    pub seed: u32,
    pub secs: f32,
    pub high: f32,
    /// Behind a picture there is nothing to add.
    pub quiet: bool,
}
/// The color somebody picked for this widget, if any.
pub fn chosen(s: &crate::model::Spec) -> Option<u32> {
    (!s.color.is_empty())
        .then(|| s.accent(0))
        .filter(|c| *c != 0)
}
pub fn air(t: &Tile, now: &DateTime<Local>) -> Air {
    let k = t.kind();
    let still = t.spec.motion == Motion::Still;
    Air {
        realm: t.spec.world,
        // Neighbors should not look out of the same window.
        seed: k as u32 * 97 + 13,
        secs: if still {
            60.
        } else {
            crate::sky::secs(now) as f32
        } + k as u32 as f32 * 5.3,
        high: t.spec.high(),
        quiet: matches!(
            k,
            Weather | Wind | Sun | Moon | Forecast | Aurora | Aquarium | Lava | Photos | Orbit
        ),
    }
}
/// Painted right after the first fill of a card, before `develop`.
pub fn breathe(c: &Canvas, a: Air, base: u32) {
    let (w, h, t) = (c.card, a.high, a.secs);
    match a.realm {
        Realm::Dusk => harbor(c, w, h, a.seed, t, light(base) > 0.5),
        Realm::Print => paper(c, w, h, a.seed, t, light(base) > 0.5),
        Realm::Metro => board(c, w, h, a.seed, t),
        Realm::Own => (),
    }
}
/// A low town between dunes: roofs, domes and a tower, from the left edge to the right.
pub fn town(c: &Canvas, w: f32, base: f32, s: f32, seed: u32, ink: u32) {
    let mut x = -8. * hash(seed);
    let mut i = seed;
    while x < w {
        let q = hash(i * 7 + 1);
        let wide = (13. + 13. * hash(i * 7 + 2)) * s;
        let high = (9. + 17. * q) * s;
        // Walls touch, or the sky would shine through as a hairline.
        c.rect(x, base - high, wide + 0.6, high + 1., 0., ink);
        c.rect(
            x - 1.,
            base - high * 0.8,
            wide + 3. * s + 1.,
            high * 0.8 + 1.,
            0.,
            ink,
        );
        match (hash(i * 7 + 3) * 5.) as u32 {
            0 => {
                c.dot(x + wide / 2., base - high, wide * 0.36, ink);
                c.line(
                    x + wide / 2.,
                    base - high - wide * 0.36,
                    x + wide / 2.,
                    base - high - wide * 0.36 - 4. * s,
                    1. * s,
                    ink,
                );
            }
            1 => {
                let (m, r) = (x + wide * 0.5, 3.4 * s);
                c.rect(m - r, base - high - 17. * s, r * 2., 18. * s, 0., ink);
                c.rect(
                    m - r - 1.4 * s,
                    base - high - 14. * s,
                    r * 2. + 2.8 * s,
                    2. * s,
                    0.,
                    ink,
                );
                c.poly(
                    &[
                        (m - r, base - high - 17. * s),
                        (m, base - high - 25. * s),
                        (m + r, base - high - 17. * s),
                    ],
                    ink,
                );
            }
            2 => {
                for j in 0..3 {
                    let u = wide / 5.;
                    c.rect(
                        x + u * 2. * j as f32,
                        base - high - 2.6 * s,
                        u,
                        3.4 * s,
                        0.,
                        ink,
                    );
                }
            }
            _ => (),
        }
        x += wide + 1.5 * s * hash(i * 7 + 4);
        i += 1;
    }
}
/// Lamps in the windows of `town`. They follow the same steps, so they sit inside the walls.
pub fn lamps(c: &Canvas, w: f32, base: f32, s: f32, seed: u32, t: f32, col: u32, water: f32) {
    let mut x = -8. * hash(seed);
    let mut i = seed;
    while x < w {
        let q = hash(i * 7 + 1);
        let wide = (13. + 13. * hash(i * 7 + 2)) * s;
        let high = (9. + 17. * q) * s;
        for j in 0..3 {
            let r = hash(i * 31 + j);
            // Somebody goes to bed, somebody else comes home.
            let on = (t / 41. + r * 7.).fract() < 0.46;
            if !on {
                continue;
            }
            let wx = x + wide * (0.22 + 0.28 * j as f32);
            let wy = base - high + (3.4 + 5. * hash(i * 31 + j + 9)) * s;
            if wy > base - 3. * s {
                continue;
            }
            let flick = 0.8 + 0.2 * (t * (2. + 3. * r) + r * 40.).sin();
            c.rect(wx, wy, 1.9 * s, 2.7 * s, 0., fade(col, flick));
            if water > 0. {
                let sway = (t * 1.7 + r * 30.).sin() * 0.9;
                for n in 0..3 {
                    let y = base + 2.5 + n as f32 * water / 3.4;
                    c.rect(
                        wx - 0.6 + sway * (n as f32 - 1.),
                        y,
                        3.1 * s,
                        0.9,
                        0.,
                        fade(col, 0.34 * flick * (1. - n as f32 * 0.27)),
                    );
                }
            }
        }
        x += wide + 1.5 * s * hash(i * 7 + 4);
        i += 1;
    }
}
fn harbor(c: &Canvas, w: f32, h: f32, seed: u32, t: f32, bright: bool) {
    let base = h - 9.;
    let (ink, water) = if bright {
        (0x24204060, 0x18204060)
    } else {
        (0x8c0a1024, 0x5a0a1024)
    };
    c.glow(w * 0.72, h + 6., 120., 0x4cff9a58);
    c.glow(w * 0.1, -10., 110., 0x3066b4ea);
    c.layer(&[0xd0, w as u32, h as u32, seed, ink], |c| {
        town(c, w, base, 0.62, seed, ink);
        c.rect(0., base, w, h - base, 0., water);
    });
    if !bright {
        for i in 0..(w / 15.) as u32 {
            let q = hash(seed + i * 5);
            let k = 0.5 + 0.5 * (t * (0.6 + 1.6 * q) + q * 50.).sin();
            c.dot(
                hash(seed + i * 5 + 1) * w,
                hash(seed + i * 5 + 2) * h * 0.5,
                0.45 + 0.5 * q,
                fade(0xffffffff, 0.1 + 0.42 * k * q),
            );
        }
        // A falling star now and then.
        let p = (t + seed as f32 * 3.7).rem_euclid(27.);
        if p < 0.8 {
            let k = p / 0.8;
            let (x, y) = (w * 0.85 - 110. * k, 8. + 38. * k);
            let col = fade(0xffffffff, 0.8 * (k * std::f32::consts::PI).sin());
            c.line(x, y, x + 19., y - 6.6, 1.1, col);
        }
    }
    let lamp = if bright { 0x80e8823c } else { 0x86ffb060 };
    lamps(c, w, base, 0.62, seed, t, lamp, h - base);
    // A small boat with its own light.
    let way = w + 60.;
    let x = (t * 3.1 + hash(seed + 77) * way).rem_euclid(way) - 30.;
    let y = base + 6.5 + 0.5 * (t * 1.3).sin();
    let hull = if bright { 0x70204060 } else { 0xf0080d1e };
    c.poly(
        &[
            (x - 9., y - 2.),
            (x + 9., y - 2.),
            (x + 6., y + 1.8),
            (x - 6., y + 1.8),
        ],
        hull,
    );
    c.line(x - 1., y - 2., x - 1., y - 11., 0.9, hull);
    c.poly(&[(x, y - 11.), (x + 6.4, y - 3.4), (x, y - 3.4)], hull);
    c.dot(x - 6., y - 3.6, 1.2, lamp);
    c.glow(x - 6., y - 3.6, 9., fade(lamp, 0.5));
}
/// A gull in two strokes.
pub fn gull(c: &Canvas, x: f32, y: f32, s: f32, flap: f32, ink: u32) {
    let up = 2.6 * flap;
    for d in [-1., 1.] {
        c.stroke(
            &[
                (x, y),
                (x + 3.4 * s * d, y - (1.6 + up) * s),
                (x + 7.4 * s * d, y - up * 0.3 * s),
            ],
            1.25 * s,
            ink,
            true,
        );
    }
}
/// The crest of a dune that was cut with scissors.
pub fn crest(w: f32, h: f32, base: f32, amp: f32, seed: u32) -> Vec<(f32, f32)> {
    let (a, b) = (hash(seed) * TAU, hash(seed + 1) * TAU);
    let mut p = vec![(-2., h + 2.)];
    let mut x = -2.;
    while x < w + 9. {
        let v = (x * 0.021 + a).sin() * 0.7 + (x * 0.047 + b).sin() * 0.3;
        p.push((x, base - amp * v));
        x += 8.;
    }
    p.push((w + 9., h + 2.));
    p
}
fn paper(c: &Canvas, w: f32, h: f32, seed: u32, t: f32, bright: bool) {
    // Cut-outs move in small steps, like a film made by hand.
    let t = (t * 6.).floor() / 6.;
    let (a, b, stroke, sun) = if bright {
        (0x30d8b070, 0x40cf9a58, 0x2a1b484a, 0x3ce0502c)
    } else {
        (0x1cfff0d0, 0x26fff0d0, 0x26fff0d0, 0x30ffb070)
    };
    // The sun rises somewhere else on every card, and never behind a button.
    let (sx, sy) = match seed % 4 {
        0 => (w * 0.62, h - 14.),
        1 => (w * 0.3, h - 8.),
        2 => (w + 4., h * 0.62),
        _ => (w * 0.85, h - 20.),
    };
    c.dot(sx, sy, 27., sun);
    for i in 0..18 {
        let r = (i as f32 * 20. + t * 3.).to_radians();
        let (p, q) = (r.cos(), r.sin());
        let long = 36. + 3.5 * (t * 1.6 + i as f32 * 2.1).sin();
        c.line(
            sx + p * 31.,
            sy + q * 31.,
            sx + p * long,
            sy + q * long,
            1.3,
            sun,
        );
    }
    c.layer(&[0xd1, w as u32, h as u32, seed, bright as u32], |c| {
        for (i, (base, amp, col)) in [(h - 21., 8., a), (h - 9., 6., b)].into_iter().enumerate() {
            let p = crest(w, h, base, amp, seed + i as u32 * 9);
            let low: Vec<_> = p.iter().map(|q| (q.0, q.1 - 1.4)).collect();
            c.poly(&low, 0x0c000000);
            c.poly(&p, col);
        }
        // The tooth of the paper.
        for i in 0..(w * h / 260.) as u32 {
            let q = hash(seed + i * 3 + 400);
            c.dot(
                hash(seed + i * 3 + 401) * w,
                hash(seed + i * 3 + 402) * h,
                0.35 + 0.4 * q,
                if q > 0.5 { 0x16402810 } else { 0x30ffffff },
            );
        }
    });
    for i in 0..(w / 13.) as u32 {
        let q = hash(seed + i * 11);
        let fall = (t * (74. + 40. * q) + q * 900.).rem_euclid(h + 40.) - 20.;
        let x = hash(seed + i * 11 + 1) * (w + 60.) - fall * 0.3;
        c.line(x, fall, x - 3.3, fall + 11., 1., stroke);
    }
    let way = w + 90.;
    let x = (t * 9. + hash(seed + 5) * way).rem_euclid(way) - 45.;
    for i in 0..3 {
        let f = i as f32;
        gull(
            c,
            x - f * 15.,
            11. + h * 0.5 * hash(seed + 6) + 5. * (f - 1.).abs() + 2. * (t * 0.9 + f).sin(),
            0.72,
            (t * 7. + f * 1.9).sin(),
            fade(stroke, 1.).max(stroke) & 0xffffff | 0x60000000,
        );
    }
}
fn board(c: &Canvas, w: f32, h: f32, seed: u32, t: f32) {
    // Lights switch, they do not glide.
    let t = (t * 8.).floor() / 8.;
    let gap = 9.;
    let (cols, rows) = ((w / gap) as i32, (h / gap) as i32);
    c.layer(&[0xd2, w as u32, h as u32], |c| {
        for y in 0..rows {
            for x in 0..cols {
                c.dot(
                    (x as f32 + 0.5) * gap,
                    (y as f32 + 0.5) * gap,
                    0.95,
                    0x1690e8dc,
                );
            }
        }
    });
    // A wave of light runs across the board.
    let head = (t * 11. + seed as f32).rem_euclid(cols as f32 + 26.) - 8.;
    for y in 0..rows - 2 {
        let edge = head + 3.2 * (y as f32 * 0.5 + t * 0.8).sin();
        for back in 0..6 {
            let x = (edge - back as f32).floor();
            if x < 0. || x >= cols as f32 || hash((x as i32 * 57 + y * 131) as u32 + seed) < 0.45 {
                continue;
            }
            let a = 0.36 * (1. - back as f32 / 6.);
            c.dot(
                (x + 0.5) * gap,
                (y as f32 + 0.5) * gap,
                1.15,
                fade(0xff58ecd4, a),
            );
        }
    }
    let st = c.save(0., h - 5.5, 0.62);
    train(
        c,
        w / 0.62,
        0.,
        t + seed as f32 * 1.3,
        0xffffa840,
        0x5058ecd4,
    );
    c.restore(st);
}
/// The last train of the evening on its line.
pub fn train(c: &Canvas, w: f32, y: f32, t: f32, lit: u32, rail: u32) {
    c.rect(0., y + 5.4, w, 1., 0., rail);
    let way = w + 260.;
    let x = (t * 46.).rem_euclid(way) - 100.;
    if x > w + 4. {
        return;
    }
    for i in 0..3 {
        let l = x + i as f32 * 30.;
        c.rect(l, y - 5., 28.5, 9.4, 2.4, lit);
        for j in 0..5 {
            c.rect(l + 2.6 + j as f32 * 5., y - 3., 3.5, 3.8, 0.8, 0xff221405);
        }
    }
    c.dot(x + 90., y + 1.4, 1.3, 0xffffffff);
    c.glow(x + 95., y + 1.4, 26., fade(lit, 0.55));
}
/// Digits of a dot board, five wide and seven high.
const GLYPHS: [(char, [u8; 7]); 13] = [
    ('0', [14, 17, 17, 17, 17, 17, 14]),
    ('1', [4, 12, 4, 4, 4, 4, 14]),
    ('2', [14, 17, 1, 6, 8, 16, 31]),
    ('3', [30, 1, 1, 14, 1, 1, 30]),
    ('4', [2, 6, 10, 18, 31, 2, 2]),
    ('5', [31, 16, 30, 1, 1, 17, 14]),
    ('6', [14, 16, 30, 17, 17, 17, 14]),
    ('7', [31, 1, 2, 4, 4, 8, 8]),
    ('8', [14, 17, 17, 14, 17, 17, 14]),
    ('9', [14, 17, 17, 17, 15, 1, 14]),
    (':', [0, 1, 1, 0, 1, 1, 0]),
    ('%', [25, 25, 2, 4, 8, 19, 19]),
    ('.', [0, 0, 0, 0, 0, 1, 1]),
];
fn wide_of(ch: char) -> usize {
    match ch {
        ':' | '.' | ' ' => 1,
        _ => 5,
    }
}
/// How many columns of dots a text needs.
pub fn columns(s: &str) -> usize {
    s.chars()
        .map(|c| wide_of(c) + 1)
        .sum::<usize>()
        .saturating_sub(1)
}
/// Write with dots. `fresh` from 0 to 1 lets a new number arrive dot by dot.
pub fn dots(c: &Canvas, s: &str, x: f32, y: f32, gap: f32, on: u32, off: u32, fresh: f32) {
    let r = gap * 0.4;
    let mut at = 0;
    for (n, ch) in s.chars().enumerate() {
        let wide = wide_of(ch);
        let rows = GLYPHS.iter().find(|g| g.0 == ch).map_or([0; 7], |g| g.1);
        for (j, row) in rows.iter().enumerate() {
            for i in 0..wide {
                let (px, py) = (x + (at + i) as f32 * gap, y + j as f32 * gap);
                let lit = row >> (wide - 1 - i) & 1 == 1;
                if lit && hash((n * 71 + j * 13 + i) as u32) <= fresh {
                    c.glow(px, py, gap * 1.5, fade(on, 0.42));
                    c.dot(px, py, r, on);
                    c.dot(
                        px - r * 0.2,
                        py - r * 0.25,
                        r * 0.42,
                        fade(0xffffffff, 0.45),
                    );
                } else if off >> 24 != 0 {
                    c.dot(px, py, r * 0.82, off);
                }
            }
        }
        at += wide + 1;
    }
}
