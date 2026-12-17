//! The Solar System as it is right now. Positions come from JPL's approximate Keplerian
//! elements (valid 1800 to 2050), planet spins and tilts from published values.
use crate::{
    draw::*,
    live::beat,
    model::{Motion, Tile},
    sky::{self, hash},
};
use chrono::{DateTime, Local, Utc};
use std::{cell::RefCell, f64::consts::TAU};

/// a, e, i, mean longitude, longitude of perihelion, ascending node, with change per century.
const ELEMENTS: [([f64; 6], [f64; 6]); 8] = [
    (
        [
            0.38709927,
            0.20563593,
            7.00497902,
            252.2503235,
            77.45779628,
            48.33076593,
        ],
        [
            0.00000037,
            0.00001906,
            -0.00594749,
            149472.67411175,
            0.16047689,
            -0.12534081,
        ],
    ),
    (
        [
            0.72333566,
            0.00677672,
            3.39467605,
            181.9790995,
            131.60246718,
            76.67984255,
        ],
        [
            0.0000039,
            -0.00004107,
            -0.0007889,
            58517.81538729,
            0.00268329,
            -0.27769418,
        ],
    ),
    (
        [
            1.00000261,
            0.01671123,
            -0.00001531,
            100.46457166,
            102.93768193,
            0.,
        ],
        [
            0.00000562,
            -0.00004392,
            -0.01294668,
            35999.37244981,
            0.32327364,
            0.,
        ],
    ),
    (
        [
            1.52371034,
            0.0933941,
            1.84969142,
            -4.55343205,
            -23.94362959,
            49.55953891,
        ],
        [
            0.00001847,
            0.00007882,
            -0.00813131,
            19140.30268499,
            0.44441088,
            -0.29257343,
        ],
    ),
    (
        [
            5.202887,
            0.04838624,
            1.30439695,
            34.39644051,
            14.72847983,
            100.47390909,
        ],
        [
            -0.00011607,
            -0.00013253,
            -0.00183714,
            3034.74612775,
            0.21252668,
            0.20469106,
        ],
    ),
    (
        [
            9.53667594,
            0.05386179,
            2.48599187,
            49.95424423,
            92.59887831,
            113.66242448,
        ],
        [
            -0.0012506,
            -0.00050991,
            0.00193609,
            1222.49362201,
            -0.41897216,
            -0.28867794,
        ],
    ),
    (
        [
            19.18916464,
            0.04725744,
            0.77263783,
            313.23810451,
            170.9542763,
            74.01692503,
        ],
        [
            -0.00196176,
            -0.00004397,
            -0.00242939,
            428.48202785,
            0.40805281,
            0.04240589,
        ],
    ),
    (
        [
            30.06992276,
            0.00859048,
            1.77004347,
            -55.12002969,
            44.96476227,
            131.78422574,
        ],
        [
            0.00026291,
            0.00005105,
            0.00035372,
            218.45945325,
            -0.32241464,
            -0.00508664,
        ],
    ),
];
struct Body {
    name: &'static str,
    col: u32,
    /// Size on the map, and the ring it travels on.
    dot: f32,
    ring: f32,
    /// Sidereal day in hours, negative for a backward spin.
    day: f64,
    tilt: f32,
    year: &'static str,
}
const fn body(
    name: &'static str,
    col: u32,
    dot: f32,
    ring: f32,
    day: f64,
    tilt: f32,
    year: &'static str,
) -> Body {
    Body {
        name,
        col,
        dot,
        ring,
        day,
        tilt,
        year,
    }
}
const BODIES: [Body; 9] = [
    body("Mercury", 0xffb9a796, 2.2, 19., 1407.6, 0., "88 days"),
    body("Venus", 0xfff0cf8e, 3.1, 26.5, -5832.5, 2.6, "225 days"),
    body("Earth", 0xff4f9bf2, 3.5, 34.5, 23.934, 23.4, "365 days"),
    body("Mars", 0xffe2703f, 2.9, 43., 24.623, 25.2, "687 days"),
    body("Jupiter", 0xffdcb48a, 7.2, 53., 9.925, 3.1, "11.9 years"),
    body("Saturn", 0xffe9d39a, 5.5, 64., 10.656, 26.7, "29.4 years"),
    body("Uranus", 0xff9fe3e6, 4.4, 74., -17.24, 82.2, "84 years"),
    body("Neptune", 0xff4c74f2, 4.3, 83., 16.11, 28.3, "165 years"),
    body("Sun", 0xffffb938, 9., 0., 609.1, 7.2, ""),
];
const SUN: usize = 8;
const EARTH: usize = 2;
/// Planet spins are too slow to see, so a close-up runs them this much faster.
const HURRY: f64 = 600.;
const KM: f64 = 149_597_870.7;

/// Heliocentric ecliptic position in astronomical units. `days` counts from J2000.
pub fn place(i: usize, days: f64) -> [f64; 3] {
    let v = elements(i, days);
    let m = (v[3] - v[4]).to_radians().rem_euclid(TAU);
    spot(&v, m)
}
fn elements(i: usize, days: f64) -> [f64; 6] {
    let (base, rate) = ELEMENTS[i];
    std::array::from_fn(|k| base[k] + rate[k] * days / 36525.)
}
fn spot(v: &[f64; 6], m: f64) -> [f64; 3] {
    let [a, e, inc, _, peri, node] = *v;
    let mut x = m;
    for _ in 0..7 {
        x -= (x - e * x.sin() - m) / (1. - e * x.cos());
    }
    let (p, q) = (a * (x.cos() - e), a * (1. - e * e).sqrt() * x.sin());
    let (w, n, inc) = (
        (peri - node).to_radians(),
        node.to_radians(),
        inc.to_radians(),
    );
    let (u, r) = (p * w.cos() - q * w.sin(), p * w.sin() + q * w.cos());
    [
        u * n.cos() - r * inc.cos() * n.sin(),
        u * n.sin() + r * inc.cos() * n.cos(),
        r * inc.sin(),
    ]
}
pub fn days(now: &DateTime<Local>) -> f64 {
    // J2000 is noon on 1 January 2000. The minute of terrestrial time does not show here.
    now.with_timezone(&Utc).timestamp_millis() as f64 / 86_400_000. - 10957.5
}
/// From ecliptic coordinates to the card. Seen from the north, planets go anticlockwise.
/// Directions are true. Distances are spread out evenly, so every orbit is a clean circle
/// around the Sun.
fn map(i: usize, p: [f64; 3]) -> (f32, f32) {
    let k = BODIES[i].ring as f64 / p[0].hypot(p[1]);
    (90. + (p[0] * k) as f32, 90. - (p[1] * k) as f32)
}
const ARRIVE: i64 = 2600;
/// The last year rolls up to today when the widget appears.
pub fn arriving(t: &Tile, ms: i64) -> bool {
    t.page == 0 && (0..ARRIVE).contains(&(ms - t.born))
}
pub fn click(t: &mut Tile, x: f32, y: f32, now: &DateTime<Local>) {
    if t.page != 0 {
        t.page = 0;
        return;
    }
    let d = days(now);
    let near = (0..8)
        .map(|i| {
            let (a, b) = map(i, place(i, d));
            (i, (a - x).hypot(b - y) - BODIES[i].dot)
        })
        .chain([(SUN, (x - 90.).hypot(y - 90.) - 7.)])
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|v| v.1 < 11.);
    if let Some((i, _)) = near {
        t.page = i as u8 + 1;
    }
}
/// Deep black with a faint band of the Milky Way.
fn night(c: &Canvas, secs: f64) {
    c.rect(-1., -1., c.card + 2., 182., 0., 0xff030409);
    if c.card > 180. {
        for i in 0..110 {
            let h = |k: u32| hash(i * 5 + k + 9100);
            let (x, y, big) = (180. + 200. * h(0), 180. * h(1), h(3).powi(7));
            c.dot(x, y, 0.28 + 0.62 * big, fade(0xfff6f4ff, 0.1 + 0.3 * h(2)));
        }
    }
    for (x, y, r, col) in [
        (150., 22., 46., 0x1c5a6aa8),
        (126., 50., 34., 0x12806a5c),
        (34., 150., 48., 0x1c4a5aa4),
        (62., 128., 32., 0x10705a78),
    ] {
        c.glow(x, y, r, col);
    }
    for i in 0..190 {
        let h = |k: u32| hash(i * 5 + k + 7000);
        // Most of the dust lies along the band, the rest anywhere.
        let (x, y) = if i % 3 == 0 {
            let along = h(0);
            let off = (h(1) + h(2) - 1.) * 34.;
            (
                176. - 170. * along + off * 0.7,
                6. + 166. * along + off * 0.7,
            )
        } else {
            (h(0) * 180., h(1) * 180.)
        };
        // Leave the time and the captions clear.
        if y < 24. && !(62.0..118.).contains(&x) || y > 130. && x > 168. {
            continue;
        }
        let big = h(3).powi(7);
        let blink = 0.8 + 0.2 * ((secs * (0.5 + h(4) as f64)) as f32 + i as f32).sin();
        let col = if h(4) > 0.75 { 0xffbdd0ff } else { 0xfff6f4ff };
        c.dot(
            x,
            y,
            0.28 + 0.62 * big,
            fade(col, (0.16 + 0.5 * h(2) * h(2) + 0.6 * big).min(1.) * blink),
        );
    }
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let secs = beat(t, now);
    night(c, secs);
    if t.page > 0 {
        return close(c, t, (t.page as usize - 1).min(SUN), now, secs);
    }
    let ms = now.timestamp_millis();
    let today = days(now);
    let d = if t.spec.motion != Motion::Still && arriving(t, ms) {
        let k = (ms - t.born) as f64 / ARRIVE as f64;
        today - 365.25 * (1. - k).powi(3)
    } else {
        today
    };
    let sun = t.spec.accent(0xffff9d2e);
    for b in &BODIES[..8] {
        c.arc(90., 90., b.ring, 0., 360., 0.7, 0x4ce6e8f2);
    }
    let still = t.spec.motion == Motion::Still;
    let spin = if still { 50. } else { secs };
    let pulse = 1. + 0.03 * (spin * 1.3).sin() as f32;
    c.glow(90., 90., 34. * pulse, fade(sun, 0.42));
    c.glow(90., 90., 17.5 * pulse, fade(sun, 0.95));
    sphere(c, SUN, 90., 90., 10.5, spin, None);
    for (i, b) in BODIES[..8].iter().enumerate() {
        let (x, y) = map(i, place(i, d));
        if i == 5 {
            ring(c, x, y, b.dot, 0.34, false, LEAN);
        }
        // Day is on the side that faces the Sun.
        let (dx, dy) = ((90. - x) / b.ring, (90. - y) / b.ring);
        sphere(c, i, x, y, b.dot, spin, Some([dx * 0.62, -dy * 0.62, 0.72]));
        if i == 5 {
            ring(c, x, y, b.dot, 0.34, true, LEAN);
        }
        if i == EARTH {
            // The Moon at its true angle from the Sun.
            let phase = sky::moon_phase((946_728_000. + d * 86400.) as i64);
            let a = (90. - y).atan2(x - 90.) + std::f32::consts::PI + phase * std::f32::consts::TAU;
            c.dot(x + 6.1 * a.cos(), y - 6.1 * a.sin(), 1.05, 0xffc9cad2);
        }
    }
    let time = if t.spec.twelve {
        now.format("%-I:%M").to_string()
    } else {
        now.format("%H:%M").to_string()
    };
    c.label(&time, 13., 14.5, 60., 12.5, 1, WHITE);
    let shown = *now - chrono::Duration::seconds(((today - d) * 86400.) as i64);
    c.text(
        &shown.format("%b %-d").to_string(),
        107.,
        14.5,
        60.,
        11.,
        1,
        0xffa9aec4,
        2,
    );
}
/// From the Earth or the Sun, in astronomical units.
fn gap(i: usize, from: usize, d: f64) -> f64 {
    let at = |i: usize| if i == SUN { [0.; 3] } else { place(i, d) };
    let (a, b) = (at(i), at(from));
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}
fn reach(au: f64) -> String {
    let far = au * KM / 1e6;
    if far >= 1000. {
        format!("{:.2} bn km", far / 1000.)
    } else {
        format!("{far:.0} M km")
    }
}
/// How long light takes for a distance.
fn light(au: f64) -> String {
    let s = (au * KM / 299_792.458) as i64;
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, s % 3600 / 60)
    } else {
        format!("{}m {:02}s", s / 60, s % 60)
    }
}
/// The body in each line of the list on a rectangle. The Earth is where you are.
pub fn listed(row: usize) -> usize {
    [0, 1, 3, 4, 5, 6, 7][row.min(6)]
}
/// Kilometers across, gravity in m/s² and the usual temperature in °C.
const FACTS: [(u32, f32, i32); 9] = [
    (4879, 3.7, 167),
    (12104, 8.9, 464),
    (12756, 9.8, 15),
    (6792, 3.7, -65),
    (142_984, 23.1, -110),
    (120_536, 9., -140),
    (51118, 8.7, -195),
    (49528, 11., -200),
    (1_392_700, 274., 5500),
];
/// The right half of a rectangle: how far everything is, or one body in numbers.
pub fn panel(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    use crate::panel::{LEFT, RIGHT};
    let (w, soft) = (RIGHT - LEFT, 0xffa9aec4);
    let d = days(now);
    if t.page == 0 {
        c.label("From the Earth", LEFT, 20., w, 12.5, 1, WHITE);
        c.text("Light takes", LEFT, 20., w, 11., 0, soft, 2);
        for row in 0..7 {
            let i = listed(row);
            let y = 46. + row as f32 * 18.;
            let au = gap(i, EARTH, d);
            c.dot(LEFT + 4., y, 3.6, BODIES[i].col);
            c.label(BODIES[i].name, LEFT + 14., y - 0.5, 62., 12., 1, WHITE);
            c.text(&reach(au), LEFT + 50., y - 0.5, 69., 11., 0, soft, 2);
            c.text(&light(au), LEFT + 90., y - 0.5, w - 90., 11., 1, WHITE, 2);
        }
        return;
    }
    let i = (t.page as usize - 1).min(SUN);
    let (across, pull, warm) = FACTS[i];
    let mut digits = across.to_string();
    for n in [3, 7] {
        if digits.len() > n {
            digits.insert(digits.len() - n, ',');
        }
    }
    let sun = if i == SUN {
        ("Light reaches us in", light(gap(i, EARTH, d)))
    } else {
        ("From the Sun", reach(gap(i, SUN, d)))
    };
    let all = [
        ("Across", format!("{digits} km")),
        ("Gravity", format!("{pull} m/s²")),
        ("Temperature", format!("{warm} °C").replace('-', "−")),
        sun,
    ];
    let k = crate::panel::Ink {
        ink: WHITE,
        soft,
        cast: false,
    };
    crate::panel::rows(c, k, 42., 32., &all);
}
/// Saturn alone, as a picture.
pub fn portrait(c: &Canvas) {
    night(c, 50.);
    c.glow(90., 90., 110., fade(BODIES[5].col, 0.2));
    ring(c, 90., 90., 42., 0.32, false, LEAN);
    sphere(c, 5, 90., 90., 42., 50., None);
    ring(c, 90., 90., 42., 0.32, true, LEAN);
}
/// How far Saturn's rings lean, in radians.
const LEAN: f32 = 0.5;
/// Saturn's rings, the half behind the planet or the half in front.
fn ring(c: &Canvas, x: f32, y: f32, r: f32, squash: f32, front: bool, lean: f32) {
    let w = r * 2.35;
    let (sin, cos) = lean.sin_cos();
    let high = w * squash.max(sin.abs()) + 1. + w * squash * cos.min(sin.abs());
    c.shade(x - w, y - high, w * 2., high * 2., |u, v| {
        let (u, v) = ((u - x) / r, (v - y) / r);
        let (u, v) = (u * cos + v * sin, v * cos - u * sin);
        if (v > 0.) != front {
            return 0;
        }
        let q = u.hypot(v / squash);
        let edge = 1.2 / r.max(1.);
        let cover = smooth(1.24, 1.24 + edge, q) * (1. - smooth(2.27 - edge, 2.27, q));
        // Cassini's gap and the fainter inner ring.
        let gap = 1. - 0.85 * smooth(1.95, 1.97, q) * (1. - smooth(2.02, 2.04, q));
        let body = if q < 1.53 { 0.42 } else { 0.9 };
        let grain = 0.85 + 0.15 * (q * 46.).sin();
        fade(
            mix(0xffb79f77, 0xfff6e7c4, grain),
            cover * gap * body * grain,
        )
    });
}
fn noise(p: [f32; 3]) -> f32 {
    let f = p.map(f32::floor);
    let t = [0, 1, 2].map(|i| {
        let k = p[i] - f[i];
        k * k * (3. - 2. * k)
    });
    let at = |a: i32, b: i32, d: i32| {
        let n = (f[0] as i32 + a)
            .wrapping_mul(374761393)
            .wrapping_add((f[1] as i32 + b).wrapping_mul(668265263))
            .wrapping_add((f[2] as i32 + d).wrapping_mul(1274126177));
        hash(n as u32)
    };
    let mut v = 0.;
    for i in 0..8 {
        let (a, b, d) = (i & 1, i >> 1 & 1, i >> 2 & 1);
        let w = |k: i32, t: f32| if k == 1 { t } else { 1. - t };
        v += at(a, b, d) * w(a, t[0]) * w(b, t[1]) * w(d, t[2]);
    }
    v
}
fn cloudy(p: [f32; 3], zoom: f32) -> f32 {
    let mut v = 0.;
    let (mut k, mut z) = (0.5, zoom);
    for i in 0..5 {
        v += k * noise(p.map(|x| x * z + i as f32 * 7.3));
        k *= 0.5;
        z *= 2.1;
    }
    v
}
/// Coastlines in degrees, simplified by hand. Longitude, latitude.
#[rustfmt::skip]
const LAND: [&[(i16, i16)]; 14] = [
    // North and Central America
    &[
        (-168, 66), (-156, 71), (-128, 70), (-110, 68), (-95, 72), (-82, 70), (-80, 63), (-94, 59),
        (-92, 56), (-82, 55), (-79, 51), (-77, 56), (-78, 62), (-70, 61), (-64, 58), (-56, 52),
        (-66, 50), (-60, 46), (-70, 43), (-74, 40), (-76, 35), (-81, 31), (-80, 25), (-84, 30),
        (-90, 29), (-97, 27), (-97, 21), (-91, 18), (-87, 21), (-88, 16), (-83, 15), (-83, 10),
        (-78, 8), (-82, 7), (-87, 12), (-95, 16), (-105, 20), (-112, 29), (-114, 31), (-110, 23),
        (-117, 33), (-124, 40), (-124, 48), (-133, 56), (-145, 60), (-153, 58), (-164, 54),
        (-158, 59), (-166, 62),
    ],
    // South America
    &[
        (-78, 8), (-72, 12), (-62, 10), (-51, 4), (-44, -2), (-35, -7), (-39, -15), (-41, -22),
        (-48, -27), (-54, -34), (-58, -38), (-65, -42), (-66, -48), (-69, -53), (-74, -51),
        (-74, -42), (-71, -30), (-70, -18), (-76, -14), (-81, -5), (-80, 1),
    ],
    // Africa
    &[
        (-6, 36), (10, 37), (11, 33), (20, 31), (32, 31), (37, 21), (43, 12), (51, 12), (42, -2),
        (40, -11), (35, -20), (32, -28), (26, -34), (18, -34), (14, -22), (12, -14), (13, -5),
        (9, 1), (8, 4), (-4, 5), (-9, 5), (-17, 14), (-16, 22), (-10, 30),
    ],
    // Eurasia
    &[
        (-9, 43), (-1, 44), (-4, 48), (2, 51), (8, 54), (10, 57), (12, 54), (21, 55), (24, 59),
        (30, 60), (22, 60), (22, 63), (25, 66), (18, 61), (16, 56), (12, 56), (5, 59), (6, 62),
        (14, 68), (25, 71), (40, 67), (45, 68), (60, 69), (70, 73), (80, 72), (100, 77), (113, 74),
        (140, 73), (160, 70), (180, 69), (178, 64), (164, 60), (162, 55), (156, 51), (156, 58),
        (142, 59), (136, 54), (141, 52), (135, 43), (129, 41), (129, 35), (126, 35), (125, 39),
        (118, 39), (122, 37), (120, 34), (122, 30), (117, 23), (108, 21), (109, 13), (105, 9),
        (100, 13), (103, 2), (98, 8), (98, 16), (94, 17), (90, 22), (80, 15), (78, 8), (73, 17),
        (70, 22), (62, 25), (57, 27), (50, 30), (56, 25), (59, 22), (52, 16), (44, 13), (39, 21),
        (35, 28), (35, 36), (27, 37), (27, 41), (41, 41), (38, 47), (30, 46), (28, 42), (23, 40),
        (23, 37), (19, 42), (13, 45), (18, 40), (16, 38), (9, 44), (3, 43), (0, 38), (-6, 36),
        (-9, 38),
    ],
    // Australia
    &[
        (114, -22), (122, -18), (130, -12), (136, -12), (140, -17), (142, -11), (146, -19),
        (153, -26), (150, -37), (140, -38), (131, -32), (124, -33), (115, -34),
    ],
    // Greenland
    &[
        (-73, 78), (-55, 82), (-30, 83), (-18, 78), (-22, 70), (-40, 65), (-44, 60), (-52, 65),
        (-54, 72),
    ],
    // Madagascar, Great Britain, Iceland
    &[(44, -16), (50, -15), (47, -25), (44, -24)],
    &[(-5, 50), (1, 51), (0, 54), (-2, 58), (-6, 57), (-3, 54)],
    &[(-24, 65), (-15, 66), (-14, 64), (-20, 63)],
    // Japan
    &[(130, 32), (136, 34), (141, 36), (142, 40), (145, 44), (141, 45), (139, 38), (132, 35)],
    // Sumatra and Java, Borneo, New Guinea
    &[(95, 5), (104, -2), (106, -6), (114, -8), (106, -8), (101, -3)],
    &[(109, 1), (117, 7), (118, 1), (115, -4), (110, -3)],
    &[(131, -1), (141, -3), (150, -10), (142, -9), (138, -8)],
    // New Zealand
    &[(173, -35), (178, -38), (174, -41), (170, -46), (167, -45), (172, -41)],
];
fn land(lon: f32, lat: f32) -> bool {
    if lat < -70. {
        return true;
    }
    LAND.iter().any(|p| {
        let mut inside = false;
        let mut j = p.len() - 1;
        for i in 0..p.len() {
            let (a, b) = (p[i].0 as f32, p[i].1 as f32);
            let (u, v) = (p[j].0 as f32, p[j].1 as f32);
            if (b > lat) != (v > lat) && lon < (u - a) * (lat - b) / (v - b) + a {
                inside = !inside;
            }
            j = i;
        }
        inside
    })
}
const LARGE: (usize, usize) = (360, 180);
/// On the map a planet is a few pixels wide.
const SMALL: (usize, usize) = (144, 72);
/// One flat color map per body, painted once.
fn texture(i: usize, size: (usize, usize)) -> Vec<u32> {
    let (mw, mh) = size;
    let mut out = Vec::with_capacity(mw * mh);
    for y in 0..mh {
        let lat = 90. - (y as f32 + 0.5) / mh as f32 * 180.;
        let v = lat.to_radians();
        for x in 0..mw {
            let lon = (x as f32 + 0.5) / mw as f32 * 360. - 180.;
            let u = lon.to_radians();
            let p = [v.cos() * u.sin(), v.sin(), v.cos() * u.cos()];
            let n = cloudy(p.map(|a| a + 3.), 3.2);
            let fine = cloudy(p.map(|a| a + 9.), 9.);
            let spot = |a: f32, b: f32, w: f32, h: f32| {
                let dx = (lon - a + 540.).rem_euclid(360.) - 180.;
                (1. - (dx / w).hypot((lat - b) / h)).max(0.)
            };
            out.push(match i {
                0 => {
                    let rays = smooth(0.62, 0.8, fine);
                    mix(mix(0xff5d5450, 0xffb7a799, n * 1.1), 0xffe9dfd2, rays * 0.6)
                }
                1 => {
                    let w = cloudy([p[0] * 0.8, lat * 0.035 + n * 0.9, p[2] * 0.8], 2.4);
                    mix(0xffcf9a54, 0xfffcf0cb, smooth(0.25, 0.7, w))
                }
                2 => {
                    let wob = (fine - 0.48) * 9.;
                    let base = if land(lon + wob, lat + wob * 0.6) {
                        let dry = smooth(0., 1., 1. - ((lat.abs() - 23.) / 13.).abs());
                        let cold = smooth(52., 70., lat.abs());
                        let green = mix(0xff2f6b34, 0xff6d8f45, n);
                        mix(mix(green, 0xffcdb07a, dry * 0.85), 0xfff0f4f7, cold)
                    } else {
                        mix(0xff0b2f6b, 0xff1f67b0, n)
                    };
                    let ice = smooth(74., 82., lat.abs() + (fine - 0.5) * 12.);
                    let cloud = smooth(0.52, 0.72, cloudy(p.map(|a| a - 5.), 3.8));
                    mix(mix(base, 0xfff4f8fb, ice), 0xffffffff, cloud * 0.82)
                }
                3 => {
                    let dark = smooth(0.5, 0.62, n);
                    let rough = (fine - 0.5) * 8.;
                    let cap = smooth(78., 84., lat + rough) + smooth(80., 86., rough - lat);
                    let col = mix(mix(0xffe08a50, 0xffc25f35, fine), 0xff7b3b28, dark * 0.75);
                    mix(col, 0xfffaf3ee, cap.min(1.))
                }
                4 => {
                    let l = lat + (fine - 0.5) * 7.;
                    let band = (l * 0.21).sin() * 0.5 + (l * 0.47 + 1.).sin() * 0.3;
                    let col = mix(0xffa8704a, 0xfff3e2c6, smooth(-0.55, 0.55, band));
                    let red = smooth(0., 0.55, spot(-60., -22., 17., 9.));
                    mix(col, 0xffc2502f, red * 0.9)
                }
                5 => {
                    let l = lat + (fine - 0.5) * 4.;
                    let band = (l * 0.16).sin() * 0.5 + (l * 0.4).sin() * 0.25;
                    mix(0xffc9a766, 0xfff8e9bd, smooth(-0.6, 0.6, band))
                }
                6 => mix(
                    0xff86d3da,
                    0xffc9f2f1,
                    smooth(-60., 80., lat) * 0.7 + fine * 0.2,
                ),
                7 => {
                    let l = lat + (fine - 0.5) * 12.;
                    let col = mix(0xff2349c4, 0xff5f92ff, smooth(-0.8, 0.8, (l * 0.14).sin()));
                    let wisp = smooth(0.62, 0.75, cloudy([p[0], p[1] * 4., p[2]], 3.));
                    let dark = smooth(0., 0.6, spot(40., -20., 22., 10.));
                    mix(mix(col, 0xff17307f, dark * 0.8), 0xffffffff, wisp * 0.55)
                }
                _ => {
                    let hot = smooth(0.3, 0.68, cloudy(p, 8.));
                    let spots = smooth(0.66, 0.74, n);
                    mix(mix(0xfff07a12, 0xffffe07a, hot), 0xff7a2c05, spots * 0.7)
                }
            });
        }
    }
    out
}
type Map = Option<(usize, Vec<u32>)>;
thread_local! {
    static MAP: RefCell<Map> = const { RefCell::new(None) };
    static MINI: RefCell<Vec<Vec<u32>>> = const { RefCell::new(Vec::new()) };
}
/// Release the planet map.
pub fn relax() {
    MAP.with_borrow_mut(|m| *m = None);
    MINI.with_borrow_mut(|m| *m = Vec::new());
}
/// A turning globe. `sun` is the direction of its light, or the close-up's own light.
fn sphere(c: &Canvas, i: usize, x: f32, y: f32, r: f32, secs: f64, sun: Option<[f32; 3]>) {
    if r > 20. {
        MAP.with_borrow_mut(|m| {
            if m.as_ref().is_none_or(|m| m.0 != i) {
                *m = Some((i, texture(i, LARGE)));
            }
            globe(c, i, [x, y, r], secs, sun, &m.as_ref().unwrap().1, LARGE);
        });
    } else {
        MINI.with_borrow_mut(|m| {
            if m.is_empty() {
                *m = (0..9).map(|i| texture(i, SMALL)).collect();
            }
            globe(c, i, [x, y, r], secs, sun, &m[i], SMALL);
        });
    }
}
fn globe(
    c: &Canvas,
    i: usize,
    [x, y, r]: [f32; 3],
    secs: f64,
    sun: Option<[f32; 3]>,
    map: &[u32],
    (mw, mh): (usize, usize),
) {
    let b = &BODIES[i];
    let turn = (secs * HURRY / (b.day * 3600.)).rem_euclid(1.) as f32;
    let (sin, cos) = b.tilt.to_radians().sin_cos();
    let [lx, ly, lz] = sun.unwrap_or([-0.62, 0.36, 0.7]);
    c.shade(x - r - 1., y - r - 1., r * 2. + 2., r * 2. + 2., |u, v| {
        let (u, v) = ((u - x) / r, (y - v) / r);
        let q = u * u + v * v;
        let cover = ((1. - q.sqrt()) * r + 0.5).clamp(0., 1.);
        if cover <= 0. {
            return 0;
        }
        let z = (1. - q.min(1.)).sqrt();
        // Lean the axis, then read the map under this point.
        let (a, d) = (u * cos - v * sin, u * sin + v * cos);
        let lat = d.clamp(-1., 1.).asin();
        let lon = a.atan2(z) / std::f32::consts::TAU - turn;
        let fx = lon.rem_euclid(1.) * mw as f32;
        let fy = (0.5 - lat / std::f32::consts::PI) * mh as f32;
        let at = |x: usize, y: usize| map[y.min(mh - 1) * mw + x % mw];
        let (px, py) = (fx as usize, (fy - 0.5).max(0.));
        let line = |y| mix(at(px, y), at(px + 1, y), fx.fract());
        let col = mix(line(py as usize), line(py as usize + 1), py.fract());
        if i == SUN {
            let limb = mix(col, 0xffd9480a, (1. - z).powi(2) * 0.85);
            return fade(limb, cover);
        }
        let light = lx * u + ly * v + lz * z;
        let lit = smooth(-0.08, 0.75, light);
        let mut out = mix(mix(col, 0xff03040c, 0.94), mix(col, 0xffffffff, 0.05), lit);
        let air = [0., 0.5, 0.75, 0.2, 0., 0., 0.5, 0.55][i];
        if air > 0. {
            let rim = (1. - z).powi(3) * smooth(-0.2, 0.6, light);
            out = mix(out, mix(b.col, 0xffcfe6ff, 0.6), rim * air);
        }
        fade(out, cover)
    });
}
fn length(hours: f64) -> String {
    let h = hours.abs();
    if h >= 72. {
        format!("{:.0} days", h / 24.)
    } else {
        let m = (h * 60.).round() as i64;
        format!("{}h {:02}m", m / 60, m % 60)
    }
}
fn close(c: &mut Canvas, t: &Tile, i: usize, now: &DateTime<Local>, secs: f64) {
    let b = &BODIES[i];
    let secs = if t.spec.motion == Motion::Still {
        50.
    } else {
        secs
    };
    let (x, y, r) = (90., 70., if i == 5 { 31. } else { 46. });
    let halo = if i == SUN { 0.8 } else { 0.28 };
    c.glow(x, y, r * 1.75, fade(b.col, halo));
    if i == 5 {
        ring(c, x, y, r, 0.3, false, 0.);
    }
    sphere(c, i, x, y, r, secs, None);
    if i == 5 {
        ring(c, x, y, r, 0.3, true, 0.);
    }
    c.center(b.name, 90., 134., 160., 17., 1, WHITE);
    let d = days(now);
    let (one, two) = if i == EARTH {
        (
            "You are here".to_string(),
            format!("Day 24h  ·  Year {}", b.year),
        )
    } else {
        let au = gap(i, EARTH, d);
        let (far, light) = (reach(au), light(au));
        let spin = length(b.day);
        (
            format!("{far}  ·  light {light}"),
            if i == SUN {
                format!("Turns in {spin}")
            } else {
                format!("Day {spin}  ·  Year {}", b.year)
            },
        )
    };
    c.center(&one, 90., 151., 172., 11.5, 0, 0xffb9c4ee);
    c.center(&two, 90., 165., 172., 11.5, 0, 0xffb9c4ee);
}
#[cfg(test)]
mod tests {
    use super::*;
    /// NASA JPL Horizons, heliocentric ecliptic J2000 in AU, 2026-12-15 00:00 TDB.
    const HORIZONS: [[f64; 3]; 8] = [
        [-0.2843005950, -0.3547472674, -0.0029165222],
        [-0.2906124605, 0.6568024910, 0.0257946007],
        [0.1261608571, 0.9762279703, -0.0000620390],
        [-0.8378635645, 1.4032129827, 0.0499502389],
        [-3.9035432987, 3.6294118131, 0.0722601652],
        [9.1483704693, 2.1747310547, -0.4020369936],
        [8.6651034468, 17.3881348616, -0.0477737165],
        [29.8238078759, 1.6164760110, -0.7205740872],
    ];
    #[test]
    fn planets_stand_where_nasa_says() {
        let d = 2461389.5 - 2451545.;
        for (i, nasa) in HORIZONS.iter().enumerate() {
            let p = place(i, d);
            let off = (p[1].atan2(p[0]) - nasa[1].atan2(nasa[0])).to_degrees();
            let far = (p[0].hypot(p[1]) / nasa[0].hypot(nasa[1]) - 1.) * 100.;
            println!(
                "{:8} angle off {off:+.3}°, distance off {far:+.3}%",
                BODIES[i].name
            );
            assert!(off.abs() < 0.2 && far.abs() < 0.5, "{}", BODIES[i].name);
        }
    }
    #[test]
    fn orbits_are_circles_around_the_middle() {
        for (i, b) in BODIES[..8].iter().enumerate() {
            for day in (0..60000).step_by(997) {
                let (x, y) = map(i, place(i, day as f64));
                assert!(((x - 90.).hypot(y - 90.) - b.ring).abs() < 0.01);
            }
        }
    }
    #[test]
    fn taps_find_planets() {
        use crate::model::{Kind, Spec};
        let now = Local::now();
        let mut t = Tile::new(Spec::template(Kind::Orbit), false);
        let (x, y) = map(4, place(4, days(&now)));
        click(&mut t, x, y, &now);
        assert_eq!(t.page, 5);
        click(&mut t, 0., 0., &now);
        assert_eq!(t.page, 0);
        click(&mut t, 90., 90., &now);
        assert_eq!(t.page, 9);
    }
    #[test]
    fn cities_are_on_land() {
        for (lon, lat) in [
            (77., 28.),
            (-100., 40.),
            (20., 0.),
            (135., -25.),
            (-60., -10.),
            (2., 48.),
        ] {
            assert!(land(lon, lat), "{lon} {lat}");
        }
        for (lon, lat) in [(-150., 0.), (-30., 30.), (75., -20.), (5., 40.)] {
            assert!(!land(lon, lat), "{lon} {lat}");
        }
    }
}
