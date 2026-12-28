//! Scenes that were drawn for one widget each, in every world. What moves here means
//! something: lit windows are memory in use, a skyline is the last minute of the processor,
//! a candle is the time that is left.
use crate::{
    draw::*,
    model::{Kind::*, Motion, Realm, Tile},
    sky::{self, hash, Sky},
    vitals, weather, widgets,
    worlds::{self, columns, crest, dots, gull, inks, lamps, town, Inks},
};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, Timelike};
use std::f32::consts::{PI, TAU};

struct Set {
    k: Inks,
    /// How far the scenery reaches. The subject stays within the first 180.
    w: f32,
    t: f32,
    sky: Sky,
}
impl Set {
    fn is(&self, r: Realm) -> bool {
        self.k.realm == r
    }
}
/// The widgets with a scene of their own.
pub fn known(kind: crate::model::Kind) -> bool {
    matches!(
        kind,
        Clock
            | Digital
            | World
            | Progress
            | Timer
            | Stopwatch
            | Countdown
            | Weather
            | Cpu
            | Memory
            | Network
            | Disk
            | Uptime
    )
}
/// False when the widget has no scene of its own and takes on the colors of the world instead.
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) -> bool {
    let kind = t.kind();
    let turned = t.page == 1 && widgets::two_faced(kind) && !t.roomy();
    let elsewhere = kind == Weather && (t.page != 0 || t.forecast.city.is_empty());
    if !known(kind) || turned || elsewhere {
        return false;
    }
    c.air.set(None);
    let mut sky = if kind == Weather {
        weather::sky(t, now)
    } else {
        Sky::local(now)
    };
    let secs = crate::live::beat(t, now);
    sky.secs = secs;
    let step = match t.spec.world {
        Realm::Print => 8.,
        Realm::Metro => 12.5,
        _ => 1000.,
    };
    let s = Set {
        k: tone(t, &sky),
        w: c.card,
        t: ((secs * step).floor() / step) as f32,
        sky,
    };
    match kind {
        Clock => clock(c, t, now, &s),
        Digital => digital(c, t, now, &s),
        World => world(c, t, now, &s),
        Progress => progress(c, t, now, &s),
        Timer | Stopwatch => timer(c, t, now, &s),
        Countdown => countdown(c, t, now, &s),
        Weather => outside(c, t, &s),
        Cpu => cpu(c, t, &s),
        Memory => memory(c, t, &s),
        Network => network(c, &s),
        Disk => disk(c, t, &s),
        _ => uptime(c, t, &s),
    }
    if t.roomy() {
        stub(c, &s);
        crate::panel::paint(c, t, now, true);
        worlds::develop_from(c, 188., t.spec.world, worlds::chosen(&t.spec));
    }
    true
}
/// A tall landscape with nothing written on it. It stands on the lower edge, under a long sky.
pub fn poster(c: &Canvas, w: f32, h: f32, realm: Realm, mut sky: Sky, secs: f64) {
    let z = 2.1;
    sky.secs = secs;
    sky.cloud = sky.cloud.max(0.2);
    let step = match realm {
        Realm::Print => 8.,
        Realm::Metro => 12.5,
        _ => 1000.,
    };
    let s = Set {
        k: inks(realm, sky.h < -0.12, None),
        w: w / z,
        t: ((secs * step).floor() / step) as f32,
        sky,
    };
    let above = h - 180. * z;
    let top = zenith(&s);
    let far = mix(top, s.k.deep, if realm == Realm::Print { 0. } else { 0.35 });
    c.rect(0., 0., w, above + 2., 0., top);
    c.blend(0., 0., w, above + 1., 0., 90., &[(0., far), (1., top)]);
    if realm == Realm::Dusk {
        sky::stars(c, w, above, 1. - s.sky.light(), secs);
    }
    let st = c.save(0., above, z);
    vista(c, &s, 112.);
    c.restore(st);
}
/// The color at the top of the sky.
fn zenith(s: &Set) -> u32 {
    let (l, g) = (s.sky.light(), s.sky.gold());
    match s.k.realm {
        Realm::Print => mix(s.k.ground[0], 0xfff7a65c, 0.55 * g),
        Realm::Metro => 0xff071319,
        _ => mix(mix(0xff0d1738, 0xff3b6f9f, l), 0xff2b3a6b, g * 0.6),
    }
}
/// Paper turns dark when it gets dark outside, unless a theme was chosen.
fn tone(t: &Tile, sky: &Sky) -> Inks {
    use crate::model::Theme;
    let dark = match t.spec.theme {
        Theme::Auto => sky.h < -0.12,
        Theme::Light => false,
        Theme::Dark => true,
    };
    inks(t.spec.world, dark, worlds::chosen(&t.spec))
}
/// The part of a rectangle that is torn off, or a darker pane over the scenery.
fn stub(c: &Canvas, s: &Set) {
    if s.is(Realm::Print) {
        c.rect(186., 0., 200., 180., 0., 0x18000000);
        c.blend(
            188.,
            0.,
            194.,
            180.,
            0.,
            90.,
            &[(0., 0xff1f5753), (1., 0xff123c3d)],
        );
        for i in 0..19 {
            c.dot(188., 4.5 + i as f32 * 9.5, 2.2, 0xff1d5450);
        }
    } else {
        let deep = s.k.deep;
        c.blend(
            180.,
            0.,
            16.,
            180.,
            0.,
            0.,
            &[(0., deep & 0xffffff), (1., fade(deep, 0.66))],
        );
        c.rect(196., 0., 190., 180., 0., fade(deep, 0.66));
    }
}
fn say(
    c: &mut Canvas,
    s: &Set,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    size: f32,
    st: u8,
    col: u32,
    al: i32,
) {
    if s.is(Realm::Print) {
        c.text(text, x, y, w, size, st, col, al)
    } else {
        c.cast(text, x, y, w, size, st, col, al)
    }
}
fn title(c: &mut Canvas, s: &Set, text: &str) {
    say(c, s, text, 16., 25., 148., 14.5, 1, s.k.ink, 0);
}

// ---- scenery -------------------------------------------------------------------------------

/// Turn what stands above `base` into a reflection that ripples. `keep` is how clear it is.
fn mirror(c: &Canvas, w: f32, base: f32, h: f32, t: f32, water: u32, keep: f32) {
    c.flush();
    let (ox, oy) = c.origin();
    let z = c.zoom();
    let row = |y: f32| (oy + y * z).round() as i32;
    let (b, end) = (row(base).max(1), row(h).min(c.height));
    let left = (ox.round() as i32).clamp(0, c.width);
    let right = ((ox + w * z).round() as i32).clamp(left, c.width);
    let px = unsafe {
        std::slice::from_raw_parts_mut(c.bits.cast::<[u8; 4]>(), (c.width * c.height) as usize)
    };
    let ink = [water & 255, water >> 8 & 255, water >> 16 & 255];
    for y in b..end {
        let d = (y - b) as f32 / z;
        let wave = (d * 1.35 - t * 2.6).sin() * 0.6 + (d * 0.52 + t * 1.5).sin();
        let shift = (wave * (0.35 + d * 0.055) * z).round() as i32;
        let from = b - 1 - ((d * 1.12 + 0.5 * (d * 0.9 - t * 1.9).sin()).max(0.) * z) as i32;
        let from = from.max(0);
        // Farther down more of the water itself is seen, and crests catch the light.
        let crest = (wave - 1.05).max(0.) * 0.5;
        let k = ((keep * (1. - d * 0.011)).clamp(0., 1.) * 256.) as u32;
        let glint = (crest * 60.) as u32;
        for x in left..right {
            let sx = (x + shift).clamp(left, right - 1);
            let p = px[(from * c.width + sx) as usize];
            let to = &mut px[(y * c.width + x) as usize];
            for j in 0..3 {
                to[j] = (((p[j] as u32 * k + ink[j] * (256 - k)) >> 8) + glint).min(255) as u8;
            }
            to[3] = 255;
        }
    }
}
fn falling(c: &Canvas, s: &Set, h: f32) {
    let (rain, snow) = (s.sky.rain, s.sky.snow);
    let t = s.t;
    if rain > 0. {
        let n = (s.w * 0.2 * rain) as u32;
        let col = fade(
            if s.is(Realm::Print) {
                s.k.ink
            } else {
                0xffdcecff
            },
            0.4,
        );
        for i in 0..n {
            let q = hash(i * 3 + 900);
            let y = (t * (190. + 120. * q) + q * 700.).rem_euclid(h + 30.) - 20.;
            let x = hash(i * 3 + 901) * (s.w + 50.) - y * 0.2;
            if s.is(Realm::Metro) {
                let (x, y) = ((x / 4.).floor() * 4., (y / 5.).floor() * 5.);
                c.rect(x, y, 1.2, 7., 0., fade(s.k.cool, 0.5));
            } else {
                c.line(x, y, x - 2.4, y + 11., 0.9, col);
            }
        }
    }
    for i in 0..(s.w * 0.22 * snow) as u32 {
        let q = hash(i * 3 + 1900);
        let y = (t * (16. + 16. * q) + q * 700.).rem_euclid(h + 10.) - 5.;
        let x = hash(i * 3 + 1901) * s.w + 7. * (t * 0.8 + q * 20.).sin();
        c.dot(x, y, 0.9 + 1.2 * q, 0xe0ffffff);
    }
}
/// Rounded clouds. Paper ones are cut out, the others are bars of light.
fn clouds(c: &Canvas, s: &Set, high: f32) {
    let n = (s.sky.cloud * s.w / 34.).ceil() as u32;
    for i in 0..n {
        let q = hash(i * 5 + 70);
        let way = s.w + 120.;
        let x = (s.t * (1.6 + 0.05 * s.sky.wind) * (0.5 + q) + hash(i * 5 + 71) * way)
            .rem_euclid(way)
            - 70.;
        let y = high * (0.1 + 0.75 * hash(i * 5 + 72));
        let z = 0.7 + 0.6 * q;
        match s.k.realm {
            Realm::Print => {
                let col = mix(
                    s.k.ground[0],
                    s.k.cool,
                    if s.sky.cloud > 0.7 { 0.42 } else { 0.16 },
                );
                for (d, col) in [(1.6, 0x20000000), (0., col)] {
                    c.rect(x, y + d, 54. * z, 11. * z, 5.5 * z, col);
                    c.rect(x + 12. * z, y - 6. * z + d, 28. * z, 14. * z, 7. * z, col);
                }
            }
            Realm::Metro => {
                for j in 0..3 {
                    let f = j as f32;
                    let wide = (52. - 13. * f) * z;
                    c.rect(x + 6. * f, y - f * 5., wide, 2.2, 1., fade(s.k.cool, 0.2));
                }
            }
            _ => {
                for j in 0..4 {
                    let f = j as f32;
                    let col = mix(0xff5a6c9c, 0xffffe6d4, s.sky.light().max(s.sky.gold()));
                    let a = 0.12 + 0.1 * s.sky.cloud;
                    c.glow(
                        x + 17. * f * z,
                        y - 3. * (f * 2.).sin(),
                        24. * z,
                        fade(col, a),
                    );
                }
            }
        }
    }
}
/// The sky of a world with its sun or moon. Returns where that stands.
fn heavens(c: &Canvas, s: &Set, hor: f32, at: Option<(f32, f32)>) -> (f32, f32) {
    let k = &s.k;
    let (l, g) = (s.sky.light(), s.sky.gold());
    let free = if s.w > 200. {
        (s.w * 0.58, s.w * 0.32)
    } else {
        (s.w * 0.6, s.w * 0.22)
    };
    let up = (s.sky.p * PI).sin().max(0.);
    let (x, y) = at.unwrap_or((
        free.0 + free.1 * s.sky.p,
        hor + 10. - up.powf(0.7) * (hor - 24.),
    ));
    let veil = 1. - 0.75 * smooth(0.5, 1., s.sky.cloud);
    match k.realm {
        Realm::Print => {
            let top = zenith(s);
            let low = mix(k.ground[1], 0xfff58a4b, 0.6 * g);
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., top), (hor / 180., low), (1., low)],
            );
            let col = if s.sky.night { 0xfff7dfb0 } else { k.warm };
            for i in 0..24 {
                let a = i as f32 * TAU / 24. + s.t * 0.05;
                let r = 36. + 4. * (s.t * 1.4 + i as f32 * 2.4).sin();
                let (p, q) = (a.cos(), a.sin());
                c.line(
                    x + p * 30.,
                    y + q * 30.,
                    x + p * r,
                    y + q * r,
                    1.4,
                    fade(col, 0.75 * veil),
                );
            }
            c.dot(x + 1.2, y + 1.8, 25.5, 0x26000000);
            c.dot(x, y, 25., mix(low, col, veil));
            if s.sky.night {
                c.dot(x + 10., y - 5., 21., mix(top, low, y / 180.));
            }
        }
        Realm::Metro => {
            let glow = mix(0xff0d2a30, 0xff1d5a5c, 0.4 + 0.6 * l);
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., zenith(s)), (hor / 180., glow), (1., 0xff050d12)],
            );
            let col = if s.sky.night { 0xffd8fff6 } else { k.warm };
            let r = 27.;
            c.glow(x, y, 74., fade(col, 0.4 * veil));
            // A sun of switched rows, wider gaps toward the bottom.
            let mut v = -r;
            while v < r {
                let gap = 0.5 + 2.2 * smooth(-0.2, 1., v / r);
                let half = (r * r - v * v).sqrt();
                let half = (half / 3.).floor() * 3.;
                let on = 1. - 0.25 * ((v * 0.35 - s.t * 2.).sin().max(0.));
                c.rect(
                    x - half,
                    y + v,
                    half * 2.,
                    4. - gap,
                    0.,
                    fade(col, on * (0.35 + 0.65 * veil)),
                );
                v += 4.;
            }
            for i in 0..(s.w / 9.) as u32 {
                let q = hash(i + 300);
                let on = (s.t * 0.7 + q * 9.).fract() < 0.7;
                let (u, v) = (
                    (hash(i + 340) * s.w / 6.).floor() * 6.,
                    (q * hor * 0.7 / 6.).floor() * 6.,
                );
                c.rect(
                    u,
                    v,
                    1.4,
                    1.4,
                    0.,
                    fade(0xffffffff, if on { 0.5 * (1. - 0.6 * l) } else { 0.1 }),
                );
            }
        }
        _ => {
            let top = zenith(s);
            let mid = mix(mix(0xff243a68, 0xffa3bdd0, l), 0xffb27a86, g * 0.8);
            let low = mix(mix(0xff46507e, 0xffffd9ae, l), 0xffffb070, g);
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[
                    (0., top),
                    (hor / 180. * 0.62, mid),
                    (hor / 180., low),
                    (1., low),
                ],
            );
            sky::stars(c, s.w, hor * 0.8, (1. - l) * veil, s.sky.secs);
            let col = if s.sky.night { 0xfff3ecd8 } else { 0xffffe2a6 };
            c.glow(x, y, 84., fade(col, 0.42 * veil));
            c.glow(x, y, 34., fade(col, 0.55 * veil));
            if s.sky.night {
                sky::moon(c, x, y, 12., s.sky.phase.clamp(0.2, 0.8), veil);
            } else {
                c.dot(x, y, 12.5, fade(col, 0.3 + 0.7 * veil));
            }
        }
    }
    (x, y)
}
/// Somebody walks home along the dune, under a red umbrella when it rains.
fn walker(c: &Canvas, x: f32, y: f32, z: f32, t: f32, ink: u32, red: u32, wet: bool) {
    let st = c.save(x, y + 0.5 * (t * 6.).sin().abs(), z);
    for i in 0..2 {
        let a = (t * 6. + i as f32 * PI).sin() * 3.;
        c.line(0., -9., a, 0., 2., ink);
    }
    c.poly(&[(-3.4, -8.), (3.4, -8.), (1.8, -19.), (-1.8, -19.)], ink);
    c.dot(0.4, -21.4, 2.6, ink);
    if wet {
        c.line(3., -16., 4., -31., 0.9, ink);
        let mut p = vec![];
        for i in 0..=12 {
            let a = PI + PI * i as f32 / 12.;
            p.push((4. + 12. * a.cos(), -27. + 8. * a.sin()));
        }
        for i in 0..4 {
            p.push((13. - i as f32 * 6., -25.6));
            p.push((10. - i as f32 * 6., -27.));
        }
        c.poly(&p, red);
    } else {
        // Or a kite on a long string.
        let (kx, ky) = (22. + 3. * (t * 0.9).sin(), -44. + 3. * (t * 1.3).cos());
        c.stroke(
            &[(2., -15.), (12., -24.), (kx, ky + 7.)],
            0.6,
            fade(ink, 0.7),
            true,
        );
        c.poly(
            &[(kx, ky - 7.), (kx + 5., ky), (kx, ky + 8.), (kx - 5., ky)],
            red,
        );
        let tail = |i: f32| (kx - 2. * i + 2. * (t * 4. + i).sin(), ky + 8. + 3.4 * i);
        c.stroke(&[tail(0.), tail(1.), tail(2.), tail(3.)], 0.9, red, true);
    }
    c.restore(st);
}
/// Layers of cut paper from far to near, each with the shade it throws on the one behind.
fn cuts(c: &Canvas, s: &Set, hor: f32, layers: usize) {
    let (k, w) = (s.k, s.w);
    let night = s.sky.h < -0.12;
    c.layer(
        &[
            0xe1,
            w as u32,
            hor as u32,
            layers as u32,
            k.cool,
            k.deep,
            night as u32,
        ],
        |c| {
            for i in 0..layers {
                let f = i as f32 / (layers - 1).max(1) as f32;
                let base = hor + f * (180. - hor) * 0.62;
                let p = crest(w, 180., base, 7. - 1.5 * f, 40 + i as u32 * 7);
                for (d, a) in [(3.4, 0x0c000000), (2., 0x12000000), (0.9, 0x18000000)] {
                    let up: Vec<_> = p.iter().map(|q| (q.0, q.1 - d)).collect();
                    c.poly(&up, a);
                }
                let far = mix(k.ground[1], k.cool, if night { 0.3 } else { 0.42 });
                let col = mix(far, k.deep, f.powf(0.8));
                c.poly_grad(&p, base - 8., base + 40., mix(col, 0xffffffff, 0.07), col);
                if i == 0 {
                    town(c, w, base + 4., 0.72, 5, mix(far, k.deep, 0.22));
                }
            }
        },
    );
    lamps(
        c,
        w,
        hor + 4.,
        0.72,
        5,
        s.t,
        if night { 0xffffc26a } else { 0xfffff0d2 },
        0.,
    );
}
/// Towers of a city made of light.
fn skyline(c: &Canvas, s: &Set, base: f32, high: f32) {
    let k = s.k;
    for (layer, z, col) in [(0u32, 1., mix(k.deep, k.cool, 0.2)), (1, 0.66, k.deep)] {
        let mut x = -4.;
        let mut i = layer * 60;
        while x < s.w {
            let wide = 12. + 4. * (hash(i + 500) * 4.).floor();
            let tall = high * z * (0.35 + 0.65 * hash(i + 520));
            let tall = (tall / 4.).floor() * 4.;
            c.rect(x, base - tall, wide - 1., tall + 1., 0., col);
            if hash(i + 540) > 0.7 {
                c.rect(x + wide / 2., base - tall - 8., 1.2, 8., 0., col);
                if (s.t + hash(i)).fract() < 0.5 {
                    c.dot(x + wide / 2. + 0.6, base - tall - 8., 1.3, 0xffff6a4a);
                }
            }
            let (nx, ny) = ((wide / 4.) as i32 - 1, (tall / 5.) as i32);
            for v in 0..ny {
                for u in 0..nx {
                    let q = hash((i * 97 + v as u32 * 13 + u as u32) + 2000);
                    if (s.t / 23. + q * 5.).fract() > 0.3 {
                        continue;
                    }
                    let hue = if q > 0.62 { k.cool } else { k.warm };
                    c.rect(
                        x + 2. + u as f32 * 4.,
                        base - tall + 3. + v as f32 * 5.,
                        1.7,
                        2.,
                        0.,
                        fade(hue, if layer == 0 { 0.4 } else { 0.85 }),
                    );
                }
            }
            x += wide;
            i += 1;
        }
    }
}
/// A whole landscape with its horizon at `hor`, and the water in front of it.
fn vista(c: &Canvas, s: &Set, hor: f32) {
    vista_under(c, s, hor, None)
}
/// The same, with the sun where it leaves the words alone.
fn vista_under(c: &Canvas, s: &Set, hor: f32, sun: Option<(f32, f32)>) {
    let k = s.k;
    heavens(c, s, hor, sun);
    clouds(c, s, hor * 0.6);
    match k.realm {
        Realm::Print => {
            cuts(c, s, hor - 6., 3);
            let way = s.w + 60.;
            let x = (s.t * 5. + 60.).rem_euclid(way) - 30.;
            let y = hor + 14. - 4. * (x * 0.02).sin();
            walker(c, x, y, 0.85, s.t, k.deep, 0xffd8452a, s.sky.rain > 0.);
            let near = crest(s.w, 180., hor + 26., 6., 61);
            let up: Vec<_> = near.iter().map(|q| (q.0, q.1 - 2.)).collect();
            c.poly(&up, 0x20000000);
            c.poly(&near, k.deep);
            for i in 0..3 {
                let f = i as f32;
                let x = (s.t * 10. + 30.).rem_euclid(s.w + 90.) - 40. - 14. * f;
                gull(
                    c,
                    x,
                    hor * 0.36 + 6. * (f - 1.).abs(),
                    0.8,
                    (s.t * 7. + f).sin(),
                    k.ink,
                );
            }
        }
        Realm::Metro => {
            skyline(c, s, hor, hor * 0.5);
            c.rect(0., hor - 2., s.w, 2.4, 0., mix(k.deep, k.cool, 0.35));
            worlds::train(c, s.w, hor - 8., s.t * 0.8, k.warm, 0);
            mirror(c, s.w, hor, 180., s.t, 0xff050f14, 0.5);
        }
        _ => {
            let haze = mix(0xff16264a, 0xff6f86a4, s.sky.light() * 0.6);
            let l = s.sky.light();
            c.layer(&[0xe2, s.w as u32, hor as u32, haze, k.deep], |c| {
                town(c, s.w, hor, 1.35, 21, haze);
                town(c, s.w, hor, 1., 3, k.deep);
            });
            lamps(
                c,
                s.w,
                hor,
                1.35,
                21,
                s.t,
                fade(0xffffb060, 0.5 * (1. - 0.5 * l)),
                0.,
            );
            lamps(c, s.w, hor, 1., 3, s.t + 9., 0xffffb865, 0.);
            let x = (s.t * 3.4 + 40.).rem_euclid(s.w + 70.) - 35.;
            boat(c, s, x, hor, 1.);
            mirror(
                c,
                s.w,
                hor,
                180.,
                s.t,
                mix(0xff101d3e, 0xff3c5f86, l * 0.6),
                0.72,
            );
        }
    }
    falling(c, s, 180.);
}
/// A sailing boat with a lantern, standing on the water line.
fn boat(c: &Canvas, s: &Set, x: f32, y: f32, z: f32) {
    let t = s.t;
    let st = c.save(x, y + 0.6 * (t * 1.4).sin(), z);
    let k = s.k;
    let (hull, sail) = match k.realm {
        Realm::Print => (k.warm, 0xfffff4dc),
        Realm::Metro => (k.warm, k.cool),
        _ => (0xff0a1022, 0xffe9dcc6),
    };
    let lean = 1.4 * (t * 1.1).sin();
    c.poly(&[(-15., -5.), (16., -5.), (10., 1.), (-10., 1.)], hull);
    c.line(0., -5., lean, -34., 1.2, hull);
    c.poly(
        &[(1.5 + lean, -33.), (15. + lean * 0.4, -8.), (1.5, -8.)],
        sail,
    );
    c.poly(
        &[(-1.5 + lean, -29.), (-10. + lean * 0.4, -8.), (-1.5, -8.)],
        mix(sail, hull, 0.25),
    );
    c.glow(-13., -9., 13., 0x90ffb060);
    c.dot(-13., -9., 1.7, 0xffffd694);
    c.restore(st);
}

// ---- time ----------------------------------------------------------------------------------

fn hm(d: &NaiveDateTime, twelve: bool) -> String {
    d.format(if twelve { "%-I:%M" } else { "%H:%M" })
        .to_string()
}
fn part_of_day(h: u32) -> &'static str {
    match h {
        5..=11 => "MORNING",
        12..=16 => "AFTERNOON",
        17..=20 => "EVENING",
        _ => "NIGHT",
    }
}
fn spaced(s: &str) -> String {
    let v: Vec<String> = s.chars().map(String::from).collect();
    v.join(" ")
}
/// The housing of a dot board.
fn housing(c: &Canvas, x: f32, y: f32, w: f32, h: f32) {
    c.rect(x, y, w, h, 9., 0xff02070a);
    let st = c.save(x, y, 1.);
    c.rim(w, h, 9., 0x30a8fff0, 0x10ffffff);
    c.restore(st);
}
fn clock(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, s: &Set) {
    let k = s.k;
    let still = t.spec.motion == Motion::Still;
    let ms = now.timestamp_subsec_millis() as f32 / 1000.;
    let sec = now.second() as f32
        + if t.spec.motion == Motion::Sweep {
            ms
        } else {
            0.
        };
    let text = hm(&now.naive_local(), t.spec.twelve);
    match k.realm {
        Realm::Print => {
            vista_under(
                c,
                s,
                124.,
                Some((
                    30. + 120. * s.sky.p,
                    122. - 16. * (s.sky.p * PI).sin().max(0.),
                )),
            );
            let night = s.sky.h < -0.12;
            c.center(
                &spaced(part_of_day(now.hour())),
                90.,
                25.,
                160.,
                10.5,
                1,
                if night { k.warm } else { 0xffb23620 },
            );
            c.center(&text, 90., 64., 170., 57., 1, k.ink);
        }
        Realm::Metro => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            worlds::breathe(c, worlds::air(t, now), 0xff000000);
            c.label("LOCAL", 16., 25., 80., 12., 1, k.cool);
            c.text(
                &now.format("%a %-d").to_string().to_uppercase(),
                94.,
                25.,
                70.,
                12.,
                1,
                k.soft,
                2,
            );
            housing(c, 9., 42., 162., 66.);
            let n = columns(&text) as f32;
            let gap = 6.5f32.min(150. / n);
            // The new minute arrives dot by dot.
            let fresh = if still { 1. } else { (sec + ms).min(1.) };
            dots(
                c,
                &text,
                90. - (n - 1.) * gap / 2.,
                75. - 3. * gap,
                gap,
                k.warm,
                0x24ffc070,
                fresh,
            );
            for i in 0..60 {
                let x = 14. + i as f32 * 2.58;
                let on = !still && i as f32 <= sec;
                let tall = if i % 5 == 0 { 11. } else { 6.5 };
                c.rect(
                    x,
                    138. - tall,
                    1.4,
                    tall,
                    0.4,
                    if on { k.cool } else { k.faint },
                );
            }
            c.label("00", 13., 150., 30., 9.5, 0, k.soft);
            c.text("60", 136., 150., 31., 9.5, 0, k.soft, 2);
        }
        _ => {
            vista(c, s, 134.);
            c.rect(0., 0., s.w, 180., 0., 0x3c081028);
            c.glow(90., 90., 100., 0x30081028);
            let at = |turn: f32, r: f32| {
                let a = turn * TAU;
                (90. + r * a.sin(), 90. - r * a.cos())
            };
            for i in 0..60 {
                let (big, u) = (i % 5 == 0, i as f32 / 60.);
                let (x, y) = at(u, 78.);
                c.dot(
                    x,
                    y,
                    if big { 1.9 } else { 0.85 },
                    if big { 0xffffffff } else { 0x8cffffff },
                );
            }
            for (n, u) in [("12", 0.), ("3", 0.25), ("6", 0.5), ("9", 0.75)] {
                let (x, y) = at(u, 63.);
                c.center(n, x, y, 30., 15., 1, 0xf0ffffff);
            }
            let (h, m) = (now.hour() as f32, now.minute() as f32 + sec / 60.);
            for (u, long, wide) in [((h + m / 60.) / 12., 40., 5.6), (m / 60., 62., 3.8)] {
                let (a, b) = (at(u, 9.), at(u, long));
                c.line(a.0, a.1 + 2., b.0, b.1 + 2., wide, 0x50040818);
                c.line(a.0, a.1, b.0, b.1, wide, k.ink);
            }
            if !still {
                // A firefly counts the seconds.
                for i in 0..12 {
                    let (x, y) = at((sec - i as f32 * 0.42) / 60., 78.);
                    c.dot(
                        x,
                        y,
                        2.6 - i as f32 * 0.17,
                        fade(k.warm, 0.8 - i as f32 * 0.065),
                    );
                }
                let (x, y) = at(sec / 60., 78.);
                c.glow(x, y, 17., fade(k.warm, 0.9));
                c.dot(x, y, 2.7, 0xfffff3d8);
            }
            c.dot(90., 90., 5.4, k.warm);
            c.dot(90., 90., 2., 0xff1a2440);
        }
    }
}
fn digital(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, s: &Set) {
    let k = s.k;
    let d = now.naive_local();
    let text = hm(&d, t.spec.twelve);
    let day = d.format("%A, %-d %B").to_string();
    match k.realm {
        Realm::Print => {
            heavens(c, s, 128., Some((128. + 6. * (s.t * 0.2).sin(), 58.)));
            clouds(c, s, 40.);
            // Figures cut from a stack of colored sheets that sways a little.
            let sway = 0.9 + 0.35 * (s.t * 0.7).sin();
            let sheets = [
                k.deep, 0xff1b7566, 0xff8fbfa4, 0xfff58a4b, 0xffcf3f26, 0xfffff4dc,
            ];
            for (i, col) in sheets.iter().enumerate() {
                let f = (5 - i) as f32;
                c.center(
                    &text,
                    90. + f * 1.5 * sway,
                    72. + f * 1.9,
                    178.,
                    63.,
                    1,
                    *col,
                );
            }
            cuts(c, s, 134., 2);
            let x = (s.t * 6. + 20.).rem_euclid(s.w + 60.) - 30.;
            walker(
                c,
                x,
                152. - 3. * (x * 0.03).sin(),
                0.72,
                s.t,
                k.deep,
                0xffd8452a,
                s.sky.rain > 0.,
            );
            let near = crest(s.w, 180., 154., 3., 61);
            c.poly(&near, k.deep);
            c.center(&day, 90., 167., 170., 12., 1, 0xfffff0d2);
        }
        Realm::Metro => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            worlds::breathe(c, worlds::air(t, now), 0xff000000);
            housing(c, 12., 12., 98., 146.);
            let (h, m) = text.split_once(':').unwrap_or((&text, ""));
            let ms = now.timestamp_subsec_millis() as f32 / 1000.;
            let fresh = (now.second() as f32 + ms).min(1.);
            let h = format!("{h:0>2}");
            dots(c, &h, 26., 25., 7., k.warm, 0x20ffc070, 1.);
            dots(c, m, 26., 97., 7., k.cool, 0x2060ffe0, fresh);
            for i in 0..30 {
                let on = i * 2 <= now.second();
                let y = 154. - i as f32 * 4.75;
                c.rect(
                    118.,
                    y,
                    if i % 5 == 0 { 10. } else { 6. },
                    2.6,
                    0.8,
                    if on { k.warm } else { k.faint },
                );
            }
            let caps = |f: &str| d.format(f).to_string().to_uppercase();
            c.label(&caps("%a"), 136., 24., 44., 15., 1, k.cool);
            c.label(&caps("%-d"), 136., 47., 44., 25., 1, k.ink);
            c.label(&caps("%b"), 136., 68., 44., 12., 1, k.soft);
            if t.spec.twelve {
                c.label(&caps("%p"), 136., 148., 44., 13., 1, k.warm);
            }
        }
        _ => {
            // The time stands in the harbor and the water repeats it.
            let base = 103.;
            heavens(
                c,
                s,
                base,
                Some((
                    24. + 132. * s.sky.p,
                    base - 8. - 14. * (s.sky.p * PI).sin().max(0.),
                )),
            );
            clouds(c, s, 50.);
            let l = s.sky.light();
            let haze = mix(0xff1c2d54, 0xff7d93ac, l * 0.7);
            c.layer(&[0xe3, s.w as u32, haze], |c| {
                town(c, s.w, base, 0.95, 33, haze)
            });
            lamps(c, s.w, base, 0.95, 33, s.t, 0xffffb865, 0.);
            c.center(&text, 90., 72.5, 178., 66., 1, 0xfffffaf0);
            mirror(
                c,
                s.w,
                base,
                180.,
                s.t,
                mix(0xff0e1a3a, 0xff32557c, l * 0.6),
                0.8,
            );
            c.rect(0., base - 0.6, s.w, 1.1, 0., 0x66ffe6c4);
            boat(
                c,
                s,
                (s.t * 4.).rem_euclid(s.w + 60.) - 30.,
                base + 21.,
                0.62,
            );
            c.cast(&t.spec.title, 10., 23., 160., 13., 1, 0xf0ffffff, 1);
            c.cast(&day, 6., 161., 168., 13., 1, 0xffffffff, 1);
        }
    }
}
fn world(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, s: &Set) {
    let off: i64 = t.spec.text.parse().unwrap_or(0);
    let there = now.naive_utc() + Duration::minutes(off);
    let (rise, set) = sky::SUN.get();
    let mut far = Sky::at(there.num_seconds_from_midnight() as f32 / 60., rise, set);
    far.secs = s.sky.secs + 700.;
    let both = t.spec.span() == 2;
    let ahead = off - now.offset().local_minus_utc() as i64 / 60;
    let gap = match ahead {
        0 => "same time as here".into(),
        m => {
            let (h, r) = (m.abs() / 60, m.abs() % 60);
            let part = if r == 0 {
                String::new()
            } else {
                format!(" {r:02}")
            };
            format!("{h} h{part} {}", if m > 0 { "ahead" } else { "behind" })
        }
    };
    let here = (
        "Local".to_string(),
        now.naive_local(),
        s.sky,
        now.format("%a, %-d %b").to_string(),
    );
    let there = (t.spec.title.clone(), there, far, gap);
    let w = if both { 190. } else { 180. };
    for (i, (name, d, sky, line)) in [here, there].into_iter().enumerate() {
        if i == 0 && !both {
            continue;
        }
        let x = if both { i as f32 * 190. } else { 0. };
        let st = c.save(x, 0., 1.);
        c.clip_box(0., 0., w, 180.);
        let s = Set {
            k: tone(t, &sky),
            w,
            t: s.t + i as f32 * 31.,
            sky,
        };
        let up = (s.sky.p * PI).sin().max(0.);
        vista_under(
            c,
            &s,
            128.,
            Some((w * (0.2 + 0.6 * s.sky.p), 124. - 18. * up)),
        );
        let ink = if s.is(Realm::Print) {
            s.k.ink
        } else {
            0xffffffff
        };
        say(c, &s, &name, 10., 25., w - 20., 14.5, 1, ink, 1);
        say(
            c,
            &s,
            &hm(&d, t.spec.twelve),
            4.,
            63.,
            w - 8.,
            50.,
            1,
            ink,
            1,
        );
        let light = if s.is(Realm::Print) {
            0xfffff0d2
        } else {
            0xffffffff
        };
        c.cast(&line, 6., 164., w - 12., 12.5, 1, light, 1);
        c.restore(st);
    }
    if both {
        c.rect(189.4, 0., 1.2, 180., 0., 0x60ffffff);
    }
}
fn progress(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, s: &Set) {
    let k = s.k;
    let p = now.num_seconds_from_midnight() as f32 / 86400.;
    let n = 1440 - now.num_seconds_from_midnight() / 60;
    let left = format!("{}h {:02}m left today", n / 60, n % 60);
    let value = format!("{:.0}%", p * 100.);
    match k.realm {
        Realm::Print => {
            // The sun climbs over the day like on an old poster.
            let at = |u: f32| (14. + 152. * u, 122. - 88. * (u * PI).sin());
            heavens(c, s, 124., Some(at(p)));
            for i in 0..=24 {
                let (x, y) = at(i as f32 / 24.);
                let on = i as f32 / 24. <= p;
                c.dot(
                    x,
                    y,
                    if i % 6 == 0 { 2.4 } else { 1.3 },
                    if on { k.ink } else { fade(k.ink, 0.3) },
                );
            }
            c.center(&value, 90., 98., 100., 32., 1, k.ink);
            cuts(c, s, 124., 3);
            walker(
                c,
                20. + 140. * p,
                147.,
                0.85,
                s.t,
                k.deep,
                0xffd8452a,
                s.sky.rain > 0.,
            );
            let near = crest(s.w, 180., 150., 3., 61);
            c.poly(&near, k.deep);
            c.center(&left, 90., 166., 168., 12., 1, 0xfffff0d2);
        }
        Realm::Metro => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            worlds::breathe(c, worlds::air(t, now), 0xff000000);
            // One line, a station every three hours, and the train where the day is.
            let stops = [
                (18., 112.),
                (42., 112.),
                (60., 94.),
                (84., 94.),
                (102., 112.),
                (126., 112.),
                (144., 94.),
                (162., 94.),
                (162., 70.),
            ];
            let at = |u: f32| {
                let v = (u * 8.).clamp(0., 7.999);
                let (i, f) = (v as usize, v.fract());
                let (a, b) = (stops[i], stops[i + 1]);
                (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
            };
            c.stroke(&stops, 5., 0xff1d3b42, false);
            let mut done: Vec<_> = stops[..(p * 8.) as usize + 1].to_vec();
            done.push(at(p));
            c.stroke(&done, 5., k.cool, false);
            for (i, q) in stops.iter().enumerate() {
                let on = i as f32 / 8. <= p;
                c.dot(q.0, q.1, 5.2, if on { k.cool } else { 0xff35565d });
                c.dot(q.0, q.1, 2.9, 0xff071319);
                if i % 2 == 0 && i < 8 {
                    c.center(
                        &format!("{:02}", i * 3),
                        q.0,
                        q.1 + 15.,
                        24.,
                        10.,
                        0,
                        k.soft,
                    );
                }
            }
            let (x, y) = at(p);
            let beat = (s.t * 0.9).fract();
            c.arc(
                x,
                y,
                7. + 13. * beat,
                0.,
                360.,
                1.6,
                fade(k.warm, 1. - beat),
            );
            c.glow(x, y, 22., fade(k.warm, 0.7));
            c.dot(x, y, 6., k.warm);
            c.dot(x, y, 2.4, 0xff2a1606);
            dots(c, &value, 18., 24., 5., k.warm, 0x18ffc070, 1.);
            c.label(&t.spec.title, 17., 73., 126., 12., 1, k.ink);
            c.label(&left, 17., 151., 150., 12.5, 1, k.soft);
        }
        _ => {
            // From one shore to the other, and it takes the whole day.
            let base = 116.;
            heavens(
                c,
                s,
                base,
                Some((
                    34. + 112. * p,
                    base - 4. - 14. * (s.sky.p * PI).sin().max(0.),
                )),
            );
            let l = s.sky.light();
            c.rect(0., 0., s.w, 180., 0., 0x24081028);
            let shore = |c: &Canvas, x: f32, on: bool| {
                c.poly(
                    &[
                        (x - 24., base),
                        (x - 13., base - 8.),
                        (x + 13., base - 8.),
                        (x + 24., base),
                    ],
                    k.deep,
                );
                c.poly(
                    &[
                        (x - 4., base - 7.),
                        (x + 4., base - 7.),
                        (x + 2.6, base - 33.),
                        (x - 2.6, base - 33.),
                    ],
                    0xffe9dcc6,
                );
                c.rect(x - 3.6, base - 24., 7.2, 5., 0., 0xffb5583e);
                c.rect(x - 3.4, base - 38., 6.8, 5., 1., k.deep);
                if on {
                    let a = 0.7 + 0.3 * (s.t * 1.6 + x).sin();
                    c.glow(x, base - 35.5, 26., fade(0xffffc070, a));
                    c.dot(x, base - 35.5, 2.2, 0xfffff0d0);
                }
            };
            shore(c, 12., p < 0.5);
            shore(c, 168., p >= 0.5);
            boat(c, s, 34. + 112. * p, base, 0.86);
            c.cast(&value, 20., 54., 140., 40., 1, 0xffffffff, 1);
            c.cast(&t.spec.title, 20., 24., 140., 13., 1, 0xe8ffffff, 1);
            mirror(
                c,
                s.w,
                base,
                180.,
                s.t,
                mix(0xff0e1a3a, 0xff32557c, l * 0.6),
                0.72,
            );
            for i in 0..14 {
                let u = 34. + 112. * p * i as f32 / 14.;
                c.rect(
                    u,
                    base + 3. + (s.t * 2. + i as f32).sin(),
                    4.,
                    0.9,
                    0.,
                    0x80ffe6c4,
                );
            }
            c.cast(&left, 6., 157., 168., 12.5, 1, 0xffffffff, 1);
        }
    }
}
fn timer(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, s: &Set) {
    let k = s.k;
    let down = t.kind() == Timer;
    let sec = t.seconds(now.timestamp());
    let ms = now.timestamp_millis();
    let exact = match (t.anchor, down) {
        (Some(end), true) => (end.saturating_mul(1000).saturating_sub(ms)).max(0) as f32 / 1000.,
        (Some(start), _) => {
            (ms.saturating_sub(start.saturating_mul(1000)).max(0) % 60000) as f32 / 1000.
        }
        _ => (sec % 86400) as f32,
    };
    let p = if down {
        (exact / (t.spec.minutes.max(1) as f32 * 60.)).clamp(0., 1.)
    } else {
        (exact % 60.) / 60.
    };
    let running = t.anchor.is_some() && !(down && sec == 0);
    let label = if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec % 3600 / 60, sec % 60)
    } else {
        format!("{:02}:{:02}", sec / 60, sec % 60)
    };
    let word = match (running, down && sec == 0) {
        (_, true) => "Done. Click to start over",
        (true, _) => "Click to pause",
        _ => "Click to start",
    };
    let size = if label.len() > 5 { 27. } else { 39. };
    match k.realm {
        Realm::Metro => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            worlds::breathe(c, worlds::air(t, now), 0xff000000);
            c.dot(90., 90., 74., 0xb402070a);
            let hot = down && running && sec <= 10;
            let main = if hot {
                0xffff5a3c
            } else if down {
                k.warm
            } else {
                k.cool
            };
            for i in 0..60 {
                let u = i as f32 / 60.;
                let a = u * TAU;
                let on = u < p;
                let r = if i % 5 == 0 { 3.1 } else { 2.2 };
                let (x, y) = (90. + 73. * a.sin(), 90. - 73. * a.cos());
                if on {
                    c.glow(x, y, 7., fade(main, 0.35));
                }
                c.dot(x, y, r, if on { main } else { k.faint });
            }
            if running {
                // A light chases around the ring once a second.
                for i in 0..6 {
                    let a = ((exact.fract() - i as f32 * 0.016) * if down { -TAU } else { TAU })
                        .rem_euclid(TAU);
                    c.dot(
                        90. + 62. * a.sin(),
                        90. - 62. * a.cos(),
                        1.8,
                        fade(k.ink, 0.8 - 0.13 * i as f32),
                    );
                }
            }
            let n = columns(&label) as f32;
            let gap = (108. / n).min(4.4);
            let blink = running || (s.t * 1.2).fract() < 0.6;
            dots(
                c,
                &label,
                90. - (n - 1.) * gap / 2.,
                86. - 3. * gap,
                gap,
                if blink { main } else { fade(main, 0.35) },
                0x16ffffff,
                1.,
            );
            c.center(&t.spec.title, 90., 54., 96., 12.5, 1, k.ink);
            c.center(
                if down && sec == 0 {
                    "DONE"
                } else if running {
                    "RUNNING"
                } else {
                    "PAUSED"
                },
                90.,
                122.,
                90.,
                11.,
                1,
                k.soft,
            );
        }
        Realm::Print if down => {
            heavens(c, s, 140., Some((52., 124.)));
            cuts(c, s, 136., 2);
            hourglass(c, s, 144., 90., p, running);
            c.label(&t.spec.title, 16., 25., 90., 14., 1, k.ink);
            c.label(&label, 14., 68., 100., size * 0.88, 1, k.ink);
            c.label(word, 16., 164., 160., 12., 1, 0xfffff0d2);
        }
        Realm::Print => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            // Sixty rays, and every second turns one red.
            for i in 0..60 {
                let u = i as f32 / 60.;
                let a = u * TAU
                    + if running {
                        0.012 * (s.t * 5.).sin()
                    } else {
                        0.
                    };
                let on = u < p;
                let r = if on { 80. } else { 72. };
                let (x, y) = (a.sin(), -a.cos());
                let (nx, ny) = (-y * 2.7, x * 2.7);
                let col = if on { k.warm } else { fade(k.ink, 0.2) };
                c.poly(
                    &[
                        (90. + x * 52., 90. + y * 52.),
                        (90. + x * r + nx, 90. + y * r + ny),
                        (90. + x * r - nx, 90. + y * r - ny),
                    ],
                    col,
                );
            }
            c.dot(91., 92.4, 53., 0x24000000);
            c.dot(90., 90., 52., k.deep);
            c.arc(90., 90., 47., 0., 360., 0.9, 0x60fff0d2);
            c.center(&t.spec.title, 90., 63., 78., 12., 1, 0xffffb27a);
            c.center(
                &label,
                90.,
                90.,
                100.,
                if size > 30. { 33. } else { 23. },
                1,
                0xfffff0d2,
            );
            c.center(
                if running { "running" } else { "paused" },
                90.,
                115.,
                80.,
                11.5,
                0,
                0xffb9ccb2,
            );
        }
        _ if down => {
            // The candle is as long as the time that is left.
            vista(c, s, 132.);
            c.rect(0., 0., s.w, 180., 0., 0x5a070d22);
            c.rect(0., 148., s.w, 40., 0., 0xff1b1426);
            c.rect(0., 148., s.w, 1.4, 0., 0x70ffb678);
            let x = 136.;
            let top = 146. - 14. - 74. * p;
            let lit = running || sec > 0 && t.anchor.is_none() && p < 1.;
            let warm = if running { 1. } else { 0.45 };
            if lit {
                let q = 0.88 + 0.12 * (s.t * 9.).sin() * (s.t * 5.3).cos();
                c.glow(x, top - 12., 88. * q, fade(0xffffa850, 0.55 * warm));
            }
            c.poly(
                &[
                    (x - 24., 146.),
                    (x + 24., 146.),
                    (x + 17., 152.),
                    (x - 17., 152.),
                ],
                0xffb58a5a,
            );
            c.blend(
                x - 13.,
                top,
                26.,
                147. - top,
                3.,
                0.,
                &[(0., 0xffd9b98e), (0.35, 0xfffff0d4), (1., 0xffc79f78)],
            );
            c.ellipse(x, top + 0.6, 12.6, 3.2, 0xffffe7b8);
            for i in 0..3 {
                let q = hash(i + 7);
                let long = (8. + 20. * q) * (1.2 - p);
                c.rect(
                    x - 11. + 9. * i as f32,
                    top + 1.,
                    4.,
                    long.min(144. - top),
                    2.,
                    0xffffeccb,
                );
            }
            c.line(x, top, x, top - 5., 1.3, 0xff2a1a1a);
            if lit {
                let sway = 1.6 * (s.t * 3.1).sin() + 0.8 * (s.t * 7.7).sin();
                let tall = 19. + 2. * (s.t * 8.3).sin();
                for (z, col) in [(1., 0xffff9a3c), (0.66, 0xffffd070), (0.36, 0xfffffbe6)] {
                    let q = tall * z;
                    let mut out = vec![];
                    for i in 0..=16 {
                        let v = i as f32 / 16.;
                        let r = 5. * z * (v * PI).sin().max(0.).powf(0.8) * (1. - 0.45 * v);
                        out.push((x + r + sway * v * v, top - 3. - q * v));
                    }
                    for i in (0..=16).rev() {
                        let v = i as f32 / 16.;
                        let r = 5. * z * (v * PI).sin().max(0.).powf(0.8) * (1. - 0.45 * v);
                        out.push((x - r + sway * v * v, top - 3. - q * v));
                    }
                    c.poly(&out, col);
                }
            } else {
                // Only smoke is left.
                for i in 0..9 {
                    let v = ((s.t * 0.3 + i as f32 / 9.).fract(), i as f32);
                    let u = x + 5. * (v.0 * 7. + s.t).sin() * v.0;
                    c.dot(
                        u,
                        top - 6. - 50. * v.0,
                        1.4 + 4. * v.0,
                        fade(0xffffffff, 0.2 * (1. - v.0)),
                    );
                }
            }
            c.cast(&t.spec.title, 16., 25., 100., 14., 1, k.warm, 0);
            c.cast(&label, 14., 66., 112., size, 1, 0xffffffff, 0);
            c.cast(word, 16., 165., 160., 12., 0, 0xe0ffffff, 0);
        }
        _ => {
            // One turn of the beam is one minute.
            let dim = Set {
                k,
                w: s.w,
                t: s.t,
                sky: Sky {
                    cloud: 0.1,
                    rain: 0.,
                    snow: 0.,
                    ..Sky::at(1290., 375., 1110.)
                },
            };
            heavens(c, &dim, 128., Some((-80., 40.)));
            lighthouse(
                c,
                s,
                146.,
                128.,
                84.,
                p * TAU,
                if running { 1. } else { 0.4 },
            );
            mirror(c, s.w, 128., 180., s.t, 0xff0e1a3a, 0.7);
            c.cast(&t.spec.title, 16., 25., 100., 14., 1, k.warm, 0);
            c.cast(&label, 14., 66., 112., size, 1, 0xffffffff, 0);
            c.cast(word, 16., 162., 160., 12., 0, 0xe0ffffff, 0);
        }
    }
}
/// Sand that really runs through. `p` is how much is still above.
fn hourglass(c: &Canvas, s: &Set, x: f32, y: f32, p: f32, runs: bool) {
    let k = s.k;
    let (half, wide) = (46., 23.);
    // Half the width of the glass at a height from -1 to 1.
    let r = |v: f32| {
        2. + (wide - 4.) * (v.abs() * 1.15).min(1.).powf(0.62) * (1. - 0.12 * v.abs().powi(6))
    };
    let shape = |from: f32, to: f32, inset: f32| {
        let mut all = vec![];
        for i in 0..=20 {
            let v = from + (to - from) * i as f32 / 20.;
            all.push((x + (r(v) - inset).max(0.8), y + v * half));
        }
        for i in (0..=20).rev() {
            let v = from + (to - from) * i as f32 / 20.;
            all.push((x - (r(v) - inset).max(0.8), y + v * half));
        }
        all
    };
    let back: Vec<_> = shape(-1., 1., 0.)
        .iter()
        .map(|q| (q.0 + 2., q.1 + 3.))
        .collect();
    c.poly(&back, 0x26000000);
    c.poly(&shape(-1., 1., 0.), 0xfffdf6e2);
    let sand = 0xffe8743a;
    if p > 0.005 {
        c.poly(&shape(-0.92 * p.sqrt(), 0., 3.), sand);
    }
    let fill = (1. - p).max(0.004).sqrt();
    let top = 1. - 0.86 * fill;
    c.poly(&shape(top.min(0.985), 0.985, 3.), sand);
    if p < 1. {
        // The heap has a tip under the stream.
        let q = r(top) * 0.7;
        c.poly(
            &[
                (x - q, y + top * half + 1.),
                (x, y + top * half - 6. * fill.min(1.)),
                (x + q, y + top * half + 1.),
            ],
            sand,
        );
    }
    if runs && p > 0. {
        c.line(x, y - 2., x, y + top * half - 2., 1.6, sand);
        for i in 0..5 {
            let q = (s.t * 1.7 + hash(i + 3)).fract();
            c.dot(
                x + (hash(i + 9) - 0.5) * 12. * q,
                y + top * half - 5. * (q * PI).sin(),
                0.9,
                sand,
            );
        }
    }
    for d in [-1., 1.] {
        c.rect(
            x - wide - 4.,
            y + d * (half + 4.) - 4.,
            wide * 2. + 8.,
            8.,
            3.,
            k.deep,
        );
        c.line(
            x + d * (wide + 0.5),
            y - half,
            x + d * (wide + 0.5),
            y + half,
            2.6,
            k.deep,
        );
    }
}
/// A tower with a turning light. `turn` at zero shines away from us.
fn lighthouse(c: &Canvas, s: &Set, x: f32, base: f32, tall: f32, turn: f32, power: f32) {
    let k = s.k;
    let top = base - tall;
    let paper = s.is(Realm::Print);
    let glow = if paper { 0xffffd98c } else { 0xffffe0a0 };
    for side in [0., PI] {
        let a = turn + side;
        let (dx, near) = (a.sin(), -a.cos());
        let long = 230. * dx;
        let open = 9. + 15. * (1. - dx.abs());
        let a = power * (0.2 + 0.25 * near.max(0.)) * if side == 0. { 1. } else { 0.45 };
        // It thins out on its way.
        for z in [1., 0.5] {
            for j in 0..7 {
                let (u, v) = (j as f32 / 7., (j + 1) as f32 / 7.);
                let h = |q: f32| 1.2 + open * z * q;
                let col = fade(glow, a * 0.9 * (1. - u).powf(1.4));
                c.poly(
                    &[
                        (x + long * u, top - h(u)),
                        (x + long * v, top - h(v)),
                        (x + long * v, top + h(v)),
                        (x + long * u, top + h(u)),
                    ],
                    col,
                );
            }
        }
        if near > 0.9 && side == 0. {
            c.glow(
                x,
                top,
                60. * (near - 0.9) * 10.,
                fade(0xffffffff, power * 0.8),
            );
        }
    }
    let rock = [
        (x - 32., base + 1.),
        (x - 20., base - 9.),
        (x - 4., base - 13.),
        (x + 15., base - 10.),
        (x + 31., base + 1.),
    ];
    c.poly(&rock, k.deep);
    let r = |y: f32| 4.6 + 5.2 * (y - top) / tall;
    let (white, red) = match k.realm {
        Realm::Metro => (0xff2a4a52, k.cool),
        Realm::Print => (0xfffff4dc, 0xffcf3f26),
        _ => (0xffe9dcc6, 0xffb5583e),
    };
    for i in 0..6 {
        let (a, b) = (
            top + 8. + i as f32 * (tall - 18.) / 6.,
            top + 8. + (i + 1) as f32 * (tall - 18.) / 6.,
        );
        c.poly(
            &[
                (x - r(a), a),
                (x + r(a), a),
                (x + r(b), b + 0.4),
                (x - r(b), b + 0.4),
            ],
            if i % 2 == 0 { white } else { red },
        );
    }
    c.rect(x - 8., top + 5.6, 16., 2.6, 1., k.deep);
    c.rect(
        x - 4.4,
        top - 5.,
        8.8,
        11.,
        1.,
        mix(k.deep, glow, 0.3 + 0.7 * power),
    );
    c.poly(
        &[(x - 6.6, top - 5.), (x, top - 12.), (x + 6.6, top - 5.)],
        if paper { red } else { k.deep },
    );
    c.glow(x, top, 24., fade(glow, power));
    c.dot(x, top, 2.6, 0xffffffff);
}
fn countdown(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, s: &Set) {
    let k = s.k;
    let d = NaiveDate::parse_from_str(&t.spec.text, "%Y-%m-%d").unwrap_or(now.date_naive());
    let days = (d - now.date_naive()).num_days();
    let value = days.abs().to_string();
    let word = match days {
        0 => "It is today",
        1 => "day to go",
        d if d < 0 => "days since",
        _ => "days to go",
    };
    let size = match value.len() {
        ..=2 => 74.,
        3 => 64.,
        4 => 54.,
        5 => 43.,
        _ => 32.,
    };
    let date = d.format("%a, %-d %b %Y").to_string();
    match k.realm {
        Realm::Print => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                60.,
                &[(0., 0xffd8472c), (1., 0xffa52a1b)],
            );
            for i in 0..9 {
                let q = hash(i + 60);
                let y = (s.t * (9. + 8. * q) + q * 400.).rem_euclid(210.) - 15.;
                let x = hash(i + 90) * s.w + 10. * (s.t * 0.8 + q * 9.).sin();
                let st = c.spin(x, y, 40. * (s.t * 1.1 + q * 20.).sin());
                c.rect(-4.5, -5., 9., 10., 1., fade(0xfffff0d2, 0.34));
                c.rect(-4.5, -5., 9., 2.6, 1., fade(0xff143e40, 0.4));
                c.restore(st);
            }
            // The pad, with the sheets of the days that follow.
            for i in (0..4).rev() {
                let f = i as f32 * 2.2;
                c.rect(
                    21. + f * 0.4,
                    20. + f,
                    138. - f * 0.8,
                    144.,
                    7.,
                    mix(0xfffff4dc, 0xffb08a5c, i as f32 * 0.16),
                );
            }
            let lift = 5. + 4. * (s.t * 1.2).sin();
            c.poly(
                &[(159., 146. - lift), (159., 164.), (141. - lift, 164.)],
                0xffe2c79a,
            );
            c.poly(
                &[
                    (159., 146. - lift),
                    (141. - lift, 164.),
                    (145. - lift, 149. - lift),
                ],
                0xfffff9ea,
            );
            c.rect(21., 20., 138., 32., 7., 0xff143e40);
            c.rect(21., 40., 138., 12., 0., 0xff143e40);
            for i in 0..14 {
                c.dot(27.5 + i as f32 * 9.6, 52., 1.8, 0xffb03020);
            }
            for x in [52., 128.] {
                c.rect(x - 2.4, 12., 4.8, 16., 2.4, 0xfff3d9a8);
            }
            c.center(&t.spec.title, 90., 38., 128., 14., 1, 0xfffff0d2);
            c.center(&value, 90., 92., 134., size * 0.94, 1, 0xffc23a22);
            c.center(word, 90., 128., 120., 13., 1, 0xff143e40);
            c.center(&date, 84., 148., 104., 11.5, 0, 0xff5f7568);
        }
        Realm::Metro => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            worlds::breathe(c, worlds::air(t, now), 0xff000000);
            c.label("DEPARTS", 16., 23., 80., 10.5, 1, k.soft);
            c.label(&t.spec.title, 16., 41., 148., 17., 1, k.ink);
            housing(c, 10., 57., 160., 66.);
            let n = columns(&value) as f32;
            let gap = (146. / n).min(7.4);
            dots(
                c,
                &value,
                90. - (n - 1.) * gap / 2.,
                90. - 3. * gap,
                gap,
                k.warm,
                0x20ffc070,
                1.,
            );
            c.label(
                if days == 0 { "Boarding now" } else { word },
                16.,
                137.,
                110.,
                13.,
                1,
                k.cool,
            );
            if (s.t * 0.8).fract() < 0.6 || days != 0 {
                c.dot(160., 137., 3.4, if days == 0 { k.warm } else { k.cool });
            }
            c.label(&date, 16., 155., 150., 12., 0, k.soft);
        }
        _ => {
            // Lanterns rise over the bay. The closer the day, the more there are.
            let dusk = Set {
                k,
                w: s.w,
                t: s.t,
                sky: Sky {
                    secs: s.sky.secs,
                    cloud: 0.1,
                    ..Sky::at(1140., 375., 1110.)
                },
            };
            let base = 146.;
            heavens(c, &dusk, base, Some((-60., 100.)));
            c.layer(&[0xe4, s.w as u32], |c| {
                town(c, s.w, base, 0.8, 12, 0xff0c1430)
            });
            lamps(c, s.w, base, 0.8, 12, s.t, 0xffffb865, 0.);
            let n = ((44. - 0.25 * days.unsigned_abs().min(120) as f32) * s.w / 180.) as u32;
            for i in 0..n {
                let q = hash(i * 3 + 40);
                let z = 0.35 + 0.95 * q * q;
                let y = 150. - (s.t * (3. + 5. * z) + hash(i * 3 + 41) * 400.).rem_euclid(190.);
                let x = hash(i * 3 + 42) * s.w + 6. * (s.t * 0.4 + q * 30.).sin();
                let a = smooth(150., 128., y) * (0.55 + 0.45 * q);
                let on = 0.85 + 0.15 * (s.t * 4. + q * 60.).sin();
                c.glow(x, y, 17. * z, fade(0xffff9c48, 0.75 * a * on));
                c.poly(
                    &[
                        (x - 4.4 * z, y - 6. * z),
                        (x + 4.4 * z, y - 6. * z),
                        (x + 3.2 * z, y + 5. * z),
                        (x - 3.2 * z, y + 5. * z),
                    ],
                    fade(mix(0xffff9a4a, 0xffffe3a4, on), a),
                );
            }
            mirror(c, s.w, base, 180., s.t, 0xff101d3e, 0.75);
            c.cast(&t.spec.title, 10., 25., 160., 15., 1, 0xffffffff, 1);
            c.cast(&value, 4., 78., 172., size, 1, 0xffffffff, 1);
            c.cast(word, 10., 121., 160., 14.5, 1, 0xffffffff, 1);
            c.cast(&date, 10., 164., 160., 12., 1, 0xf0ffffff, 1);
        }
    }
}

// ---- weather -------------------------------------------------------------------------------

fn outside(c: &mut Canvas, t: &Tile, s: &Set) {
    let f = &t.forecast;
    let small = t.spec.span() == 1;
    let k = s.k;
    vista(c, s, if small { 122. } else { 128. });
    let ink = if s.is(Realm::Print) {
        k.ink
    } else {
        0xffffffff
    };
    if !small && !s.is(Realm::Print) {
        c.blend(
            0.,
            0.,
            190.,
            180.,
            0.,
            0.,
            &[(0., 0x66081028), (1., 0x00081028)],
        );
    }
    let x = if small { 16. } else { 20. };
    say(
        c,
        s,
        &f.city,
        x,
        25.,
        if small { 150. } else { 200. },
        15.5,
        1,
        ink,
        0,
    );
    let temp = weather::degrees(t, f.temp);
    say(
        c,
        s,
        &temp,
        x - 2.,
        66.,
        160.,
        if small { 52. } else { 60. },
        4,
        ink,
        0,
    );
    let light = if s.is(Realm::Print) {
        0xfffff0d2
    } else {
        0xffffffff
    };
    c.cast(
        weather::describe(f.code),
        x,
        if small { 143. } else { 139. },
        180.,
        15.,
        1,
        light,
        0,
    );
    let (hi, lo) = (weather::degrees(t, f.high), weather::degrees(t, f.low));
    let line = if small {
        format!("H {hi}   L {lo}")
    } else {
        format!(
            "H {hi}   L {lo}   ·   Feels {}",
            weather::degrees(t, f.feels)
        )
    };
    c.cast(&line, x, 162., 230., 12.5, 0, light, 0);
    if !small {
        for i in 0..5 {
            c.dot(
                316. + i as f32 * 11.,
                162.,
                if i == 0 { 3.2 } else { 2.4 },
                if i == 0 { k.warm } else { 0x80ffffff },
            );
        }
    }
}

// ---- the machine ---------------------------------------------------------------------------

fn figure(c: &mut Canvas, s: &Set, value: &str, unit: &str, col: u32) {
    say(c, s, value, 14., 62., 130., 46., 1, s.k.ink, 0);
    let w = c.measure(value, 46., 1);
    say(c, s, unit, 18. + w, 70., 60., 18., 1, col, 0);
}
fn cpu(c: &mut Canvas, t: &Tile, s: &Set) {
    let k = s.k;
    let (now, log) = vitals::get(|v| (v.cpu, v.cpu_log.iter().copied().collect::<Vec<_>>()));
    let hot = smooth(60., 95., now);
    // The last minute, newest on the right.
    let past = |i: usize, n: usize| {
        let at = (log.len() as i64) - (n - i) as i64 * log.len().max(1) as i64 / n as i64;
        (log.get(at.max(0) as usize).copied().unwrap_or(0.) / 100.).clamp(0.02, 1.)
    };
    match k.realm {
        Realm::Print => {
            heavens(c, s, 150., Some((134., 56.)));
            // Three ranges of the same minute, the nearest one is the truth.
            for (j, (lag, col)) in [
                (8usize, mix(k.ground[1], k.cool, 0.4)),
                (4, mix(k.cool, k.deep, 0.15)),
                (0, k.deep),
            ]
            .into_iter()
            .enumerate()
            {
                let n = 13;
                let mut p = vec![(-4., 184.)];
                for i in 0..n {
                    let v = past(i + 8 - lag, n + 8);
                    let x = i as f32 * 180. / (n - 1) as f32;
                    p.push((x, 164. - 12. * (2 - j) as f32 - 62. * v));
                }
                p.push((s.w + 4., p.last().unwrap().1));
                p.push((s.w + 4., 184.));
                for (d, a) in [(3., 0x10000000), (1.4, 0x1c000000)] {
                    let up: Vec<_> = p.iter().map(|q| (q.0, q.1 - d)).collect();
                    c.poly(&up, a);
                }
                c.poly(&p, col);
            }
            let y = 164. - 62. * past(19, 21);
            c.line(165., y + 2., 165., y - 15., 1., k.ink);
            let f = 2. * (s.t * 5.).sin();
            c.poly(
                &[(165., y - 15.), (153., y - 12. + f), (165., y - 8.)],
                k.warm,
            );
        }
        Realm::Metro => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            let (n, rows) = (19, 12);
            for i in 0..n {
                let v = past(i, n);
                let top = (v * rows as f32).round() as i32;
                let peak = (past(i.saturating_sub(1), n).max(v) * rows as f32).round() as i32;
                for j in 0..rows {
                    let (x, y) = (14. + i as f32 * 8.1, 162. - j as f32 * 6.1);
                    let flick = i == n - 1 && j == top - 1 && (s.t * 5.).fract() < 0.5;
                    let col = if j < top && !flick {
                        mix(
                            k.cool,
                            if hot > 0.5 { 0xffff5a3c } else { k.warm },
                            smooth(4., 11., j as f32),
                        )
                    } else if j == peak {
                        k.ink
                    } else {
                        k.faint
                    };
                    c.rect(x, y, 6.4, 4.1, 1., col);
                }
            }
        }
        _ => {
            // Every tower is a few seconds of work. Lights are on where work is done.
            let base = 156.;
            heavens(c, s, base, Some((140., 44.)));
            c.rect(0., 0., s.w, 180., 0., 0x30081028);
            let n = 15;
            for i in 0..n {
                let v = past(i, n);
                let (x, tall) = (2. + i as f32 * 12., 12. + 82. * v);
                c.poly_grad(
                    &[
                        (x, base),
                        (x, base - tall),
                        (x + 11.4, base - tall),
                        (x + 11.4, base),
                    ],
                    base - tall,
                    base,
                    0xff1d2c50,
                    k.deep,
                );
                for a in 0..(tall / 6.) as u32 {
                    for b in 0..3 {
                        let q = hash(i as u32 * 91 + a * 7 + b);
                        if (s.t / 17. + q * 3.).fract() < 0.25 + 0.6 * v {
                            c.rect(
                                x + 1.8 + b as f32 * 3.,
                                base - tall + 3. + a as f32 * 6.,
                                1.8,
                                2.8,
                                0.,
                                mix(0xffffb865, 0xffff6a4a, hot * q),
                            );
                        }
                    }
                }
                if i == n - 1 {
                    c.line(x + 5.7, base - tall, x + 5.7, base - tall - 9., 1., k.deep);
                    let on = 0.5 + 0.5 * (s.t * 3.).sin();
                    c.glow(x + 5.7, base - tall - 9., 11., fade(0xffff6a4a, on));
                    c.dot(x + 5.7, base - tall - 9., 1.6, 0xffffb0a0);
                }
            }
            mirror(c, s.w, base, 180., s.t, 0xff101d3e, 0.7);
        }
    }
    title(c, s, &t.spec.title);
    figure(
        c,
        s,
        &format!("{now:.0}"),
        "%",
        if s.is(Realm::Print) {
            k.warm
        } else {
            mix(k.warm, 0xffff6a4a, hot)
        },
    );
}
fn memory(c: &mut Canvas, t: &Tile, s: &Set) {
    let k = s.k;
    let (part, used, total) = vitals::get(|v| (v.ram, v.ram_used, v.ram_total));
    let (cols, rows) = (14u32, 7u32);
    let count = (part / 100. * (cols * rows) as f32).round() as u32;
    let (x0, y0, dx, dy) = (17., 98., 10.6, 10.4);
    match k.realm {
        Realm::Print => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            c.dot(150., 36., 46., fade(k.warm, 0.14));
        }
        Realm::Metro => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            housing(c, 9., 90., 162., 81.);
        }
        _ => {
            heavens(c, s, 150., Some((146., 42.)));
            c.rect(0., 0., s.w, 180., 0., 0x34081028);
            // One house, and every lit window is about a hundredth of the memory.
            c.rect(9., 91., 162., 92., 2., 0xff0f1936);
            c.rect(5., 87., 170., 5., 1., 0xff182650);
            c.rect(132., 76., 12., 12., 0., 0xff0f1936);
            for i in 0..5 {
                let q = (s.t * 0.22 + i as f32 / 5.).fract();
                c.dot(
                    138. + 9. * q + 3. * (q * 6. + s.t * 0.5).sin(),
                    74. - 34. * q,
                    2. + 5. * q,
                    fade(0xffe8dcd0, 0.24 * (1. - q)),
                );
            }
        }
    }
    // Rooms fill in an order of their own, so the light looks lived in.
    let mut order: Vec<u32> = (0..cols * rows).collect();
    order.sort_by_key(|i| (hash(i * 17 + 3) * 1e6) as u32);
    for (n, i) in order.into_iter().enumerate() {
        let (x, y) = (x0 + (i % cols) as f32 * dx, y0 + (i / cols) as f32 * dy);
        let q = hash(i + 77);
        let edge = n as u32 + 1 == count;
        let on = (n as u32) < count && !(edge && (s.t * 0.9).fract() < 0.4);
        match k.realm {
            Realm::Print => {
                let r = if on {
                    4.1 + 0.5 * (s.t * 1.7 + q * 20.).sin()
                } else {
                    1.7
                };
                let col = if !on {
                    fade(k.ink, 0.25)
                } else if q > 0.72 {
                    k.warm
                } else {
                    k.cool
                };
                if on {
                    c.dot(x + 4.8, y + 6., r, 0x20000000);
                }
                c.dot(x + 4., y + 4.6, r, col);
            }
            Realm::Metro => {
                let hue = if q > 0.8 { k.warm } else { k.cool };
                let v = 0.72 + 0.28 * (s.t * (1. + 3. * q) + q * 40.).sin();
                c.rect(x, y, 8.4, 8., 1.6, if on { fade(hue, v) } else { k.faint });
            }
            _ => {
                let v = 0.8 + 0.2 * (s.t * (1. + 2. * q) + q * 40.).sin();
                if on {
                    c.rect(x - 1., y - 1., 8.6, 10., 1., fade(0xffff9c48, 0.2));
                }
                let col = if on {
                    mix(0xffff9f4e, 0xffffdc98, q * v)
                } else {
                    0xff1c2a52
                };
                c.rect(x, y, 6.6, 8., 0.8, col);
                if on && q > 0.55 {
                    // Curtains, and now and then somebody at the window.
                    c.rect(x, y, 1.7, 8., 0., 0x60702c20);
                    let seen = (s.t / 13. + q * 11.).fract();
                    if seen < 0.2 && q > 0.8 {
                        let u = x + 1. + 22. * seen;
                        c.dot(u, y + 3.6, 1.2, 0xff40201c);
                        c.rect(u - 1.3, y + 4.6, 2.6, 3.4, 0.6, 0xff40201c);
                    }
                }
            }
        }
    }
    title(c, s, "Memory");
    figure(c, s, &format!("{part:.0}"), "%", k.warm);
    if !t.roomy() && total > 0. {
        let line = format!("{used:.1} of {total:.0} GB");
        say(
            c,
            s,
            &line,
            90.,
            25.,
            75.,
            11.5,
            0,
            if s.is(Realm::Print) {
                k.soft
            } else {
                0xd8ffffff
            },
            2,
        );
    }
}
/// 3.2 MB/s in as few letters as possible.
fn rate(v: f64) -> (String, &'static str) {
    match v {
        v if v >= 1e9 => (format!("{:.1}", v / 1e9), "GB/s"),
        v if v >= 1e7 => (format!("{:.0}", v / 1e6), "MB/s"),
        v if v >= 1e6 => (format!("{:.1}", v / 1e6), "MB/s"),
        v => (format!("{:.0}", v.max(0.) / 1e3), "KB/s"),
    }
}
fn network(c: &mut Canvas, s: &Set) {
    let k = s.k;
    let (down, up) = vitals::get(|v| (v.down, v.up));
    // From a trickle to a flood in eight steps.
    let many = |v: f64| ((v.max(1.).log10() - 2.5) * 1.7).clamp(0., 8.) as u32;
    let paths = [(84., 1., down, k.cool), (138., -1., up, k.warm)];
    match k.realm {
        Realm::Print => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
            let calm = Set {
                k,
                w: s.w,
                t: s.t,
                sky: Sky {
                    cloud: 0.35,
                    ..s.sky
                },
            };
            clouds(c, &calm, 170.);
        }
        Realm::Metro => {
            c.blend(
                0.,
                0.,
                s.w,
                180.,
                0.,
                90.,
                &[(0., k.ground[0]), (1., k.ground[1])],
            );
        }
        _ => {
            heavens(c, s, 62., Some((90., 200.)));
            mirror(c, s.w, 62., 180., s.t, 0xff132347, 0.35);
        }
    }
    for (y, way, v, col) in paths {
        let n = (many(v) as f32 * s.w / 180.) as u32;
        let span = s.w + 60.;
        if s.is(Realm::Metro) {
            c.rect(0., y + 9., s.w, 1.2, 0., fade(col, 0.4));
            for i in 0..(s.w / 12.) as i32 {
                c.rect(i as f32 * 12. + 2., y + 11.4, 5., 1.2, 0., fade(col, 0.2));
            }
        }
        for i in 0..n {
            let q = hash(i * 9 + y as u32);
            let at = (s.t * 26. + i as f32 * span / n as f32).rem_euclid(span) - 30.;
            let x = if way > 0. { at } else { s.w - at };
            let bob = 5. * (at * 0.045 + q * 6.).sin();
            match k.realm {
                Realm::Metro => {
                    c.glow(x + way * 11., y + 3., 17., fade(col, 0.6));
                    c.rect(x - 10., y - 2., 20., 9.4, 2.4, col);
                    for j in 0..3 {
                        c.rect(x - 7.6 + j as f32 * 5.4, y, 4., 3.8, 0.8, 0xff04141a);
                    }
                }
                Realm::Print => {
                    // Paper planes, folded by hand.
                    let y = y + bob;
                    let p = |a: f32, b: f32| (x + way * a, y + b);
                    c.stroke(
                        &[p(-13., 2.), p(-22., 4.), p(-31., 2.)],
                        0.9,
                        fade(k.ink, 0.3),
                        true,
                    );
                    c.poly(&[p(12., -1.), p(-9., -9.), p(-4., 0.)], col);
                    c.poly(
                        &[p(12., -1.), p(-4., 0.), p(-6., 7.)],
                        mix(col, 0xff000000, 0.3),
                    );
                    c.poly(
                        &[p(12., -1.), p(-4., 0.), p(-10., 3.)],
                        mix(col, 0xffffffff, 0.35),
                    );
                }
                _ => {
                    // Lantern boats: the more there is to carry, the more of them set out.
                    let y = y + bob * 0.3;
                    c.glow(x, y - 3., 21., fade(col, 0.7));
                    c.poly(
                        &[
                            (x - 9., y),
                            (x + 9., y),
                            (x + 5.5, y + 4.),
                            (x - 5.5, y + 4.),
                        ],
                        k.deep,
                    );
                    c.rect(x - 3.6, y - 8., 7.2, 8., 2., mix(col, 0xffffffff, 0.45));
                    for j in 0..3 {
                        let f = j as f32;
                        c.rect(
                            x - 4. + (s.t * 3. + f).sin(),
                            y + 6. + f * 3.4,
                            8. - f * 2.,
                            1.,
                            0.,
                            fade(col, 0.5 - 0.13 * f),
                        );
                    }
                }
            }
        }
    }
    for (x, v, icon, col) in [
        (16., down, "\u{E896}", k.cool),
        (98., up, "\u{E898}", k.warm),
    ] {
        let (value, unit) = rate(v);
        let ink = if s.is(Realm::Print) {
            k.ink
        } else {
            0xffffffff
        };
        c.icon(icon, x + 6., 24.5, 12., col);
        say(
            c,
            s,
            unit,
            x + 17.,
            24.,
            60.,
            12.,
            1,
            if s.is(Realm::Print) {
                k.soft
            } else {
                0xe0ffffff
            },
            0,
        );
        say(c, s, &value, x - 1., 48., 80., 25., 1, ink, 0);
    }
    if down < 500. && up < 500. {
        say(c, s, "All quiet", 16., 162., 148., 12.5, 1, k.soft, 0);
    }
}
fn disk(c: &mut Canvas, t: &Tile, s: &Set) {
    let k = s.k;
    let room = crate::extras::room(&t.spec.text);
    let used = room.map_or(0., |(all, free)| 1. - free as f32 / all as f32);
    let paper = s.is(Realm::Print);
    let base = 140.;
    if s.is(Realm::Metro) {
        c.blend(
            0.,
            0.,
            s.w,
            180.,
            0.,
            90.,
            &[(0., k.ground[0]), (1., k.ground[1])],
        );
        skyline(c, s, 126., 34.);
        c.rect(0., 126., s.w, 60., 0., 0xff071218);
    } else {
        heavens(c, s, base, Some((58., 112.)));
        clouds(c, s, 60.);
    }
    let sway = if s.is(Realm::Metro) {
        0.
    } else {
        1.2 * (s.t * 1.1).sin()
    };
    // Thirty containers. The loaded ones are the part of the drive in use.
    let (cols, rows) = (10u32, 3u32);
    let full = (used * (cols * rows) as f32).round() as u32;
    let deck = base - 13. + sway;
    for i in 0..cols * rows {
        let (u, v) = (i % cols, i / cols);
        let (x, y) = (24. + u as f32 * 11.6, deck - 9.6 - v as f32 * 9.8);
        if i < full {
            let col = match (hash(i + 40) * 4.) as u32 {
                0 => k.warm,
                1 => mix(k.cool, k.deep, 0.35),
                2 => mix(k.warm, k.deep, 0.4),
                _ => {
                    if paper {
                        0xfff3c27c
                    } else {
                        k.cool
                    }
                }
            };
            c.rect(x, y, 10.8, 9., 1., col);
            for j in 0..3 {
                c.line(
                    x + 2.7 + j as f32 * 2.7,
                    y + 2.,
                    x + 2.7 + j as f32 * 2.7,
                    y + 7.,
                    0.7,
                    0x38000000,
                );
            }
        } else {
            c.rect(
                x + 4.8,
                y + 4.,
                1.6,
                1.6,
                0.8,
                if paper { fade(k.ink, 0.4) } else { 0x66ffffff },
            );
        }
    }
    if s.is(Realm::Metro) {
        // A freight train that waits for the signal.
        for i in 0..3 {
            let x = 22. + i as f32 * 41.;
            c.rect(x, deck, 38., 4.6, 1.4, k.cool);
            for d in [8., 30.] {
                c.dot(x + d, deck + 7., 3.4, 0xff24454c);
                c.dot(x + d, deck + 7., 1.2, k.cool);
            }
        }
        c.rect(146., deck - 20., 25., 24.6, 4., k.warm);
        c.rect(158., deck - 16., 9., 8., 1.4, 0xff1a0f04);
        c.dot(152., deck + 7., 3.4, 0xff24454c);
        c.dot(165., deck + 7., 3.4, 0xff24454c);
        c.glow(174., deck - 1., 24., fade(k.warm, 0.7));
        c.rect(0., deck + 10.6, s.w, 1.4, 0., fade(k.cool, 0.5));
    } else {
        let hull = if paper { 0xffb23620 } else { 0xff0b1126 };
        c.poly(
            &[
                (10., deck),
                (172., deck),
                (163., base + 5.),
                (22., base + 5.),
            ],
            hull,
        );
        c.rect(
            12.,
            deck + 2.6,
            157.,
            1.8,
            0.,
            if paper { 0xfffff0d2 } else { k.warm },
        );
        c.rect(
            144.,
            deck - 27.,
            17.,
            27.,
            1.4,
            if paper { 0xfffff4dc } else { 0xffe9dcc6 },
        );
        for j in 0..2 {
            c.rect(
                147.,
                deck - 23. + 8. * j as f32,
                11.,
                3.6,
                0.8,
                if paper { k.deep } else { 0xffffb865 },
            );
        }
        c.rect(
            149.,
            deck - 38.,
            6.,
            11.,
            0.6,
            if paper { k.warm } else { 0xffb5583e },
        );
        for i in 0..6 {
            let q = (s.t * 0.16 + i as f32 / 6.).fract();
            c.dot(
                152. - 40. * q,
                deck - 40. - 16. * q,
                2. + 6. * q,
                fade(if paper { k.deep } else { 0xffffffff }, 0.22 * (1. - q)),
            );
        }
        if paper {
            for (j, col) in [k.cool, k.deep].into_iter().enumerate() {
                let f = j as f32;
                let mut p = vec![(-4., 184.)];
                let mut x = -4.;
                while x < s.w + 10. {
                    p.push((
                        x,
                        base + 1. + f * 12. + 2.6 * (x * 0.16 + s.t * (1.2 - 2. * f) + f).sin(),
                    ));
                    x += 5.;
                }
                p.push((s.w + 10., 184.));
                let up: Vec<_> = p.iter().map(|q| (q.0, q.1 - 1.6)).collect();
                c.poly(&up, 0x20000000);
                c.poly(&p, col);
            }
        } else {
            mirror(c, s.w, base, 180., s.t, 0xff132347, 0.66);
        }
    }
    let gb = |v: u64| {
        let g = v as f64 / 1073741824.;
        if g >= 1000. {
            (format!("{:.2}", g / 1024.), "TB")
        } else {
            (format!("{g:.0}"), "GB")
        }
    };
    title(c, s, &format!("Drive {}", t.spec.text.to_uppercase()));
    let light = if paper { 0xfffff0d2 } else { 0xffffffff };
    match room {
        Some((all, free)) => {
            let (v, what) = if t.page.is_multiple_of(2) {
                (free, "free")
            } else {
                (all - free, "used")
            };
            let (value, unit) = gb(v);
            say(c, s, &value, 14., 57., 130., 38., 1, k.ink, 0);
            let w = c.measure(&value, 38., 1);
            say(
                c,
                s,
                &format!("{unit} {what}"),
                18. + w,
                63.,
                100.,
                14.,
                1,
                if paper { k.warm } else { 0xe8ffffff },
                0,
            );
            c.cast(
                &format!("{:.0}% full", used * 100.),
                16.,
                164.,
                100.,
                12.5,
                1,
                light,
                0,
            );
        }
        None => {
            say(c, s, "Not connected", 15., 56., 150., 18., 1, k.ink, 0);
        }
    }
}
fn uptime(c: &mut Canvas, t: &Tile, s: &Set) {
    let k = s.k;
    let n = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } / 60000;
    let (value, sub) = if !t.page.is_multiple_of(2) {
        (format!("{:.1}", n as f64 / 1440.), "days online")
    } else if n >= 1440 {
        (
            format!("{}d {}h", n / 1440, n % 1440 / 60),
            "without a break",
        )
    } else {
        (format!("{}h {:02}m", n / 60, n % 60), "without a break")
    };
    // The keeper of the light has not slept since the last restart.
    let base = 142.;
    let turn = s.t * 0.55;
    if s.is(Realm::Metro) {
        heavens(c, s, base, Some((-90., 60.)));
        skyline(c, s, base, 38.);
    } else {
        heavens(c, s, base, Some((-90., 60.)));
        clouds(c, s, 60.);
    }
    lighthouse(c, s, 150., base, 84., turn, 1.);
    if s.is(Realm::Print) {
        for j in 0..2 {
            let f = j as f32;
            let mut p = vec![(-4., 184.)];
            let mut x = -4.;
            while x < s.w + 10. {
                p.push((
                    x,
                    base + f * 13. + 2.6 * (x * 0.16 + s.t * (1.2 - 2. * f) + f).sin(),
                ));
                x += 5.;
            }
            p.push((s.w + 10., 184.));
            let up: Vec<_> = p.iter().map(|q| (q.0, q.1 - 1.6)).collect();
            c.poly(&up, 0x20000000);
            c.poly(&p, if j == 0 { k.cool } else { k.deep });
        }
    } else {
        mirror(c, s.w, base, 180., s.t, 0xff0e1a3a, 0.7);
    }
    title(c, s, &t.spec.title);
    let size = if value.len() > 6 { 26. } else { 31. };
    say(c, s, &value, 15., 62., 124., size, 1, k.ink, 0);
    say(
        c,
        s,
        sub,
        16.,
        88.,
        110.,
        12.5,
        1,
        if s.is(Realm::Print) { k.soft } else { k.warm },
        0,
    );
}
