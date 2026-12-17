//! The living sky. Time of day, weather and wind drive one scene that the weather,
//! clocks, gallery and ambient widgets share. Everything is drawn, nothing is loaded.
use crate::draw::*;
use chrono::{DateTime, Local, Timelike};
use std::{
    cell::Cell,
    f32::consts::{PI, TAU},
};

thread_local! {
    /// Local sunrise and sunset in minutes after midnight, refined by live weather.
    pub static SUN: Cell<(f32, f32)> = const { Cell::new((375., 1110.)) };
}
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    /// Height of the sun, 1 at noon, 0 on the horizon, -1 at midnight.
    pub h: f32,
    /// Progress through the current day or night, 0 to 1.
    pub p: f32,
    pub night: bool,
    pub morning: bool,
    pub cloud: f32,
    pub rain: f32,
    pub snow: f32,
    pub fog: f32,
    pub storm: bool,
    /// km/h
    pub wind: f32,
    pub phase: f32,
    pub secs: f64,
    /// Where the wind comes from, in degrees.
    pub dir: f32,
}
#[cfg(test)]
thread_local! {
    /// Films race through a day while clouds and birds keep their own pace.
    pub static PACE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}
/// Seconds for motion. Wraps at an hour so single precision stays smooth.
pub fn secs(now: &DateTime<Local>) -> f64 {
    #[cfg(test)]
    if let Some(s) = PACE.get() {
        return s;
    }
    now.timestamp_millis().rem_euclid(3_600_000) as f64 / 1000.
}
pub fn moon_phase(ts: i64) -> f32 {
    (((ts - 947_182_440) as f64 / 86400. / 29.530588853).rem_euclid(1.)) as f32
}
pub fn phase_name(p: f32) -> &'static str {
    match (p * 8. + 0.5) as i32 % 8 {
        0 => "New moon",
        1 => "Waxing crescent",
        2 => "First quarter",
        3 => "Waxing gibbous",
        4 => "Full moon",
        5 => "Waning gibbous",
        6 => "Last quarter",
        _ => "Waning crescent",
    }
}
pub fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E3779B1) ^ 0x5bd1e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EBCA77);
    x ^= x >> 13;
    (x & 0xffffff) as f32 / 16777216.
}
impl Sky {
    pub fn at(minute: f32, rise: f32, set: f32) -> Self {
        let length = (set - rise).clamp(60., 1380.);
        let day = (minute - rise) / length;
        let (night, p) = if (0.0..1.).contains(&day) {
            (false, day)
        } else {
            (true, (minute - set).rem_euclid(1440.) / (1440. - length))
        };
        let s = (p * PI).sin();
        Self {
            dir: 270.,
            h: if night { -s } else { s },
            p,
            night,
            morning: (p < 0.5) != night,
            cloud: 0.18,
            rain: 0.,
            snow: 0.,
            fog: 0.,
            storm: false,
            wind: 8.,
            phase: moon_phase(Local::now().timestamp()),
            secs: 0.,
        }
    }
    pub fn local(now: &DateTime<Local>) -> Self {
        let (rise, set) = SUN.get();
        let mut s = Self::at(now.num_seconds_from_midnight() as f32 / 60., rise, set);
        s.secs = secs(now);
        s
    }
    /// WMO weather code to falling, drifting and flashing things.
    pub fn weather(mut self, code: u64, cloud: f32, wind: f32) -> Self {
        self.wind = wind.clamp(0., 120.);
        self.cloud = cloud.clamp(0., 1.);
        match code {
            45 | 48 => self.fog = 1.,
            51..=57 => self.rain = 0.35,
            61 | 80 => self.rain = 0.5,
            63 | 66 | 81 => self.rain = 0.75,
            65 | 67 | 82 => self.rain = 1.,
            71 | 85 | 77 => self.snow = 0.5,
            73 => self.snow = 0.75,
            75 | 86 => self.snow = 1.,
            95..=99 => {
                self.rain = 1.;
                self.storm = true;
            }
            _ => (),
        }
        if self.rain > 0. || self.snow > 0. {
            self.cloud = self.cloud.max(0.88);
        } else if code == 3 {
            self.cloud = self.cloud.max(0.75);
        }
        self
    }
    /// 0 in deep night, 1 in daylight.
    pub fn light(&self) -> f32 {
        smooth(-0.22, 0.34, self.h)
    }
    /// Peaks when the sun touches the horizon.
    pub fn gold(&self) -> f32 {
        smooth(-0.2, 0.0, self.h) * (1. - smooth(0.08, 0.36, self.h)) * (1. - 0.7 * self.cloud)
    }
    pub fn colors(&self) -> [u32; 3] {
        const KEYS: [(f32, [u32; 3]); 7] = [
            (-0.5, [0xff060a20, 0xff101a40, 0xff21305f]),
            (-0.24, [0xff0c1335, 0xff252c62, 0xff4c4384]),
            (-0.09, [0xff1f2b60, 0xff74508c, 0xffe07c6c]),
            (0.02, [0xff3b5194, 0xffc5748a, 0xffffab66]),
            (0.17, [0xff4c83c8, 0xffbcaab6, 0xffffd49c]),
            (0.4, [0xff2b7ad4, 0xff72b3ee, 0xffcde8fb]),
            (1., [0xff1c69cb, 0xff55a2ea, 0xffb8dcf8]),
        ];
        let mut out = KEYS[6].1;
        if self.h <= KEYS[0].0 {
            out = KEYS[0].1;
        }
        for w in KEYS.windows(2) {
            if (w[0].0..w[1].0).contains(&self.h) {
                let t = (self.h - w[0].0) / (w[1].0 - w[0].0);
                out = std::array::from_fn(|i| mix(w[0].1[i], w[1].1[i], t));
            }
        }
        if self.morning {
            // Dawn is rosier and cooler than dusk.
            let k = self.gold();
            out[1] = mix(out[1], 0xffe9a9c4, 0.45 * k);
            out[2] = mix(out[2], 0xffffcfa8, 0.4 * k);
        }
        let l = self.light();
        let grey = [
            mix(0xff10141f, 0xff64788f, l),
            mix(0xff1a2130, 0xff8fa1b3, l),
            mix(0xff2a3245, 0xffb9c6d1, l),
        ];
        let k = smooth(0.35, 1., self.cloud) * 0.82;
        std::array::from_fn(|i| mix(out[i], grey[i], k))
    }
    /// Where the sun or moon stands inside a box with the horizon at `hor`.
    pub fn orb(&self, w: f32, hor: f32) -> (f32, f32) {
        let s = (self.p * PI).sin().max(0.);
        let x = if w < 200. {
            // Small cards carry a centered caption, so noon stands to its right.
            0.1 + 0.78 * self.p.max(0.001).powf(0.2)
        } else if w < 500. {
            // Over the saddle between the ridges, where it can be seen setting.
            0.42 + 0.14 * self.p
        } else {
            0.36 + 0.24 * self.p
        };
        (w * x, hor + 13. - s.powf(0.8) * (hor - 16.))
    }
}
pub fn backdrop(c: &Canvas, w: f32, h: f32, sky: &Sky) {
    let [a, b, d] = sky.colors();
    c.blend(
        0.,
        0.,
        w,
        h,
        0.,
        90.,
        &[(0., a), (0.42, b), (0.74, d), (1., d)],
    );
}
pub fn stars(c: &Canvas, w: f32, h: f32, amount: f32, secs: f64) {
    if amount < 0.03 {
        return;
    }
    let n = (w * h / 720.) as u32;
    for i in 0..n {
        let (x, y) = (hash(i * 3) * w, hash(i * 3 + 1).powf(1.3) * h);
        let twinkle = 0.55 + 0.45 * ((secs * (0.6 + hash(i) as f64 * 1.7)) as f32 + i as f32).sin();
        let big = hash(i * 3 + 2);
        c.dot(
            x,
            y,
            0.45 + big.powi(4) * 0.95,
            fade(0xfff2f5ff, amount * twinkle * (0.35 + 0.65 * big)),
        );
        if i % 23 == 4 {
            c.glow(x, y, 4.5, fade(0xffbcd0ff, amount * twinkle * 0.7));
        }
    }
    // One shooting star now and then.
    let beat = (secs / 11.) as u32;
    let f = ((secs / 11.).fract() * 11.) as f32;
    if f < 0.9 && hash(beat) > 0.35 {
        let (x, y) = (
            w * (0.25 + 0.6 * hash(beat + 9)),
            h * 0.08 + h * 0.25 * hash(beat + 5),
        );
        let k = (f / 0.9 * PI).sin() * amount;
        let d = f * 95.;
        for i in 0..7 {
            let q = i as f32 * 4.;
            c.line(
                x - d + q,
                y + (d - q) * 0.42,
                x - d + q + 4.,
                y + (d - q - 4.) * 0.42,
                1.3 - i as f32 * 0.13,
                fade(0xffffffff, k * (1. - i as f32 / 7.)),
            );
        }
    }
}
/// A shaded moon. `phase` runs from new (0) through full (0.5) and back.
pub fn moon(c: &Canvas, x: f32, y: f32, r: f32, phase: f32, opacity: f32) {
    let lit = 0.5 - 0.5 * (phase * TAU).cos();
    c.glow(
        x,
        y,
        r * 3.1,
        fade(0x66b9caff, opacity * (0.25 + 0.75 * lit)),
    );
    c.glow(x, y, r * 1.7, fade(0x70dfe7ff, opacity * lit));
    let edge = (phase * TAU).cos();
    let soft = 1.4 / r;
    const CRATERS: [(f32, f32, f32, f32); 8] = [
        (-0.32, -0.28, 0.3, 0.17),
        (0.22, -0.42, 0.2, 0.12),
        (0.3, 0.1, 0.27, 0.13),
        (-0.22, 0.3, 0.24, 0.15),
        (0.02, 0.62, 0.15, 0.12),
        (-0.62, 0.12, 0.14, 0.11),
        (0.58, -0.14, 0.11, 0.1),
        (0.46, 0.5, 0.12, 0.1),
    ];
    // Its face changes over hours, so a step of a thousandth is plenty.
    let phase = (phase * 1000.).round() / 1000.;
    let opacity = (opacity * 100.).round() / 100.;
    let around = [x - r - 1., y - r - 1., r * 2. + 2., r * 2. + 2.];
    c.keep(&[r, phase, opacity], around, |u, v| {
        let (u, v) = ((u - x) / r, (v - y) / r);
        let d = (u * u + v * v).sqrt();
        let cover = ((1. - d) / soft + 0.5).clamp(0., 1.);
        if cover <= 0. {
            return 0;
        }
        let width = (1. - v * v).max(0.0001).sqrt();
        let t = if phase < 0.5 {
            u / width - edge
        } else {
            -u / width - edge
        };
        let day = smooth(-0.09, 0.16 + soft, t);
        let mut tone = 1. - 0.16 * d * d;
        for (a, b, q, k) in CRATERS {
            let e = ((u - a).powi(2) + (v - b).powi(2)).sqrt() / q;
            if e < 1. {
                tone -= k * smooth(1., 0.45, e);
            }
        }
        let bright = mix(0xff6d7695, 0xfffffaf0, tone.clamp(0., 1.));
        fade(
            mix(0xff1a2344, bright, day),
            cover * opacity * (0.35 + 0.65 * day),
        )
    });
}
pub fn sun(c: &Canvas, x: f32, y: f32, r: f32, sky: &Sky) {
    let v = 1. - smooth(0.45, 0.86, sky.cloud);
    let low = 1. - smooth(0.02, 0.42, sky.h);
    let halo = mix(0xfffff0c0, 0xffff8a4c, low);
    c.glow(
        x,
        y,
        r * (5.2 + 2.6 * low),
        fade(halo, v * (0.34 + 0.3 * low)),
    );
    c.glow(x, y, r * 2.5, fade(halo, v * 0.62));
    let pulse = 1. + 0.02 * (sky.secs * 1.1).sin() as f32;
    c.dot(x, y, r * pulse, fade(mix(0xfffff6d2, 0xffffc27a, low), v));
    c.glow(x, y, r * 0.95, fade(0xffffffff, v * 0.55));
}
fn puff(c: &Canvas, x: f32, y: f32, s: f32, col: u32, a: f32) {
    for (dx, dy, r, k) in [
        (-25., 4., 15., 0.75),
        (-9., -3., 19., 0.95),
        (8., -6., 21., 1.),
        (25., 3., 16., 0.8),
        (3., 6., 22., 0.8),
    ] {
        c.glow(x + dx * s, y + dy * s, r * s, fade(col, a * k));
    }
}
pub fn clouds(c: &Canvas, w: f32, hor: f32, sky: &Sky, near: bool) {
    let l = sky.light();
    let mut col = mix(0xff333e6b, 0xffffffff, l);
    col = mix(col, 0xffffb08e, sky.gold() * 0.85);
    col = mix(
        col,
        mix(0xff232a3c, 0xff7c8a9b, l),
        sky.rain.max(sky.snow * 0.3) * 0.75,
    );
    let n = (1.5 + sky.cloud * 7. * (w / 380.).max(0.6)) as i32;
    let span = w + 170.;
    let speed = 1.2 + sky.wind as f64 * 0.22;
    for i in 0..n {
        if (i % 2 == 0) != near {
            continue;
        }
        let k = i as u32 + 40;
        let depth = 0.6 + 0.6 * hash(k);
        let x = ((hash(k + 7) as f64 * span as f64 + sky.secs * speed * depth as f64)
            .rem_euclid(span as f64)) as f32
            - 85.;
        let y = hor * (0.12 + 0.5 * hash(k + 3));
        let a = (0.3 + 0.55 * sky.cloud) * (0.5 + 0.5 * depth);
        puff(c, x, y, depth * (0.8 + 0.55 * sky.cloud), col, a);
    }
}
pub fn falling(c: &Canvas, w: f32, h: f32, sky: &Sky) {
    let t = sky.secs as f32;
    if sky.rain > 0. {
        let n = (w / 380. * 70. * sky.rain) as u32;
        let lean = (sky.wind * 0.012).min(0.7);
        for i in 0..n {
            let speed = 190. + 90. * hash(i);
            let y = (hash(i + 31) * 220. + t * speed).rem_euclid(h + 30.) - 20.;
            let x = (hash(i + 71) * (w + 60.) + y * lean + t * sky.wind * 0.5).rem_euclid(w + 40.)
                - 20.;
            let len = 7. + 6. * hash(i + 5);
            c.line(
                x,
                y,
                x + len * lean,
                y + len,
                0.9,
                fade(0xffe2efff, 0.32 + 0.42 * hash(i + 2)),
            );
        }
    }
    if sky.snow > 0. {
        let n = (w / 380. * 80. * sky.snow) as u32;
        for i in 0..n {
            let speed = 14. + 20. * hash(i);
            let y = (hash(i + 31) * 220. + t * speed).rem_euclid(h + 10.) - 5.;
            let sway = (t * (0.5 + hash(i + 3)) + i as f32).sin() * 6.;
            let x = (hash(i + 71) * (w + 20.) + sway + t * sky.wind * 0.6).rem_euclid(w + 10.) - 5.;
            c.dot(
                x,
                y,
                0.8 + 1.5 * hash(i + 9),
                fade(0xfffdfdff, 0.45 + 0.5 * hash(i + 2)),
            );
        }
    }
    if sky.fog > 0. {
        let col = mix(0xff59627c, 0xfff0f4f8, sky.light());
        for i in 0..6 {
            let k = i as f32;
            let x = w * (0.1 + 0.17 * k) + (t * 0.11 + k * 1.9).sin() * 46.;
            c.glow(
                x,
                h * (0.5 + 0.08 * (i % 4) as f32),
                88.,
                fade(col, 0.62 * sky.fog),
            );
        }
    }
    if sky.storm {
        let beat = (sky.secs / 3.7) as u32;
        let f = ((sky.secs / 3.7).fract() * 3.7) as f32;
        if hash(beat) > 0.35 && f < 0.5 {
            let k = (1. - f / 0.5) * if f > 0.1 && f < 0.16 { 0.2 } else { 1. };
            c.rect(0., 0., w, h, 0., fade(0xffdfe6ff, 0.35 * k));
            let mut p = vec![(w * (0.42 + 0.4 * hash(beat + 2)), 6.)];
            for i in 0..8 {
                let (x, y) = p[i];
                p.push((x + 22. * (hash(beat * 9 + i as u32) - 0.5), y + h * 0.085));
            }
            c.stroke(&p, 5., fade(0xffa9bcff, 0.35 * k), false);
            c.stroke(&p, 1.7, fade(0xffffffff, k), false);
        }
    }
}
fn ridge(points: &[(f32, f32)], w: f32, rough: f32) -> Vec<(f32, f32)> {
    let k = w / 380.;
    let mut pts = vec![(-2., 190.)];
    let mut seed = 77u32;
    for p in points.windows(2) {
        let ((x, y), (a, b)) = (p[0], p[1]);
        for i in (x as i32..a as i32).step_by(2) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let f = i as f32;
            let noise =
                ((seed >> 24) as f32 / 255. - 0.5 + (f * 0.66).sin() * 0.62 + (f * 0.23).sin())
                    * rough;
            pts.push((f * k, y + (f - x) / (a - x) * (b - y) + noise));
        }
    }
    let end = points.last().unwrap();
    pts.push((w + 2., end.1));
    pts.push((w + 2., 190.));
    pts
}
/// Aerial perspective: near land keeps its own color, far land takes the horizon's.
pub fn land(sky: &Sky, depth: f32) -> u32 {
    let l = sky.light();
    let near = mix(mix(0xff060a1b, 0xff163f52, l), 0xff2c1c3f, sky.gold() * 0.8);
    let [_, b, d] = sky.colors();
    let far = mix(mix(b, d, 0.45), mix(0xff1b2650, 0xff5f8dc4, l), 0.5);
    mix(near, far, depth)
}
pub fn peaks(c: &Canvas, w: f32, sky: &Sky) {
    let k = w / 380.;
    let t = sky.secs as f32;
    // The range only changes color, and that slowly.
    let cap = mix(
        mix(0xff5d6c9e, 0xfff2f8ff, sky.light()),
        0xffffb49b,
        sky.gold() * 0.8,
    );
    let tones = [0.92, 1.1, 0.55, 0.86, 0.34, 0.5].map(|d| land(sky, d));
    let [a, b, d, e, f, g] = tones;
    c.layer(&[1, w.to_bits(), cap, a, b, d, e, f, g], |c| {
        let far = ridge(
            &[
                (0., 123.),
                (85., 94.),
                (145., 117.),
                (196., 85.),
                (208., 90.),
                (263., 53.),
                (305., 91.),
                (337., 68.),
                (380., 84.),
            ],
            w,
            1.4,
        );
        c.poly_grad(&far, 50., 150., a, b);
        let mid = ridge(
            &[
                (0., 125.),
                (105., 122.),
                (155., 108.),
                (190., 118.),
                (231., 92.),
                (247., 95.),
                (282., 67.),
                (291., 73.),
                (300., 70.),
                (340., 108.),
                (380., 89.),
            ],
            w,
            1.3,
        );
        c.poly_grad(&mid, 62., 160., d, e);
        let snow: Vec<_> = [
            (193., 117.),
            (231., 92.),
            (247., 95.5),
            (282., 67.5),
            (291., 73.5),
            (300., 70.5),
            (332., 101.),
            (309., 88.),
            (300., 81.),
            (300., 94.),
            (288., 82.),
            (288., 92.),
            (281., 80.),
            (260., 110.),
            (264., 94.),
            (238., 107.),
            (240., 99.),
            (224., 108.),
            (228., 98.),
        ]
        .iter()
        .map(|&(x, y)| (x * k, y))
        .collect();
        c.poly(&snow, fade(cap, 0.9));
        let hill = ridge(
            &[
                (0., 105.),
                (64., 113.),
                (114., 118.),
                (170., 139.),
                (231., 124.),
                (276., 131.),
                (320., 110.),
                (380., 98.),
            ],
            w,
            0.8,
        );
        c.poly_grad(&hill, 98., 165., f, g);
    });
    // Mist pools in the valley and burns off as the sun climbs.
    let mist = mix(0xff7c88b8, 0xffffffff, sky.light());
    for i in 0..3 {
        let x = w * (0.3 + 0.2 * i as f32) + (t * 0.1 + i as f32 * 2.).sin() * 12.;
        c.glow(x, 141., 52., fade(mist, 0.16 + 0.16 * sky.gold()));
    }
    let (a, b) = (land(sky, 0.16), land(sky, 0.24));
    c.layer(&[2, w.to_bits(), a, b], |c| {
        let front = ridge(
            &[
                (0., 113.),
                (85., 128.),
                (179., 154.),
                (270., 139.),
                (309., 124.),
                (380., 111.),
            ],
            w,
            0.9,
        );
        c.poly_grad(&front, 110., 170., a, b);
    });
    cabin(c, 243. * k, 144., sky);
    // One silhouette for the forest. Treetops lean and tremble with the wind.
    let gust = (sky.wind / 26.).min(1.7);
    let mut p = vec![(-6., 190.)];
    let n = (w / 5.4) as i32 + 2;
    for i in 0..n {
        let x = i as f32 * 5.4 - 2.;
        let y = 168. - (x / k - 190.).abs() * 0.2;
        let h = 8. + (i * 37 % 23) as f32 * 0.95;
        let q = i as f32;
        let sway =
            gust * (0.7 + (t * 1.5 + q * 0.31).sin() + 0.4 * (t * 3.7 + q * 1.3).sin()) * h * 0.055;
        for (u, v, s) in [
            (-0.42, 0.5, 0.1),
            (-0.17, 0.12, 0.3),
            (-0.31, 0.14, 0.3),
            (-0.11, -0.24, 0.6),
            (-0.21, -0.22, 0.6),
            (0., -0.8, 1.4),
            (0.21, -0.22, 0.6),
            (0.11, -0.24, 0.6),
            (0.31, 0.14, 0.3),
            (0.17, 0.12, 0.3),
            (0.42, 0.5, 0.1),
        ] {
            p.push((x + u * h + s * sway, y + v * h));
        }
    }
    p.push((w + 6., 190.));
    c.poly_grad(&p, 120., 180., land(sky, 0.07), land(sky, 0.));
}
fn cabin(c: &Canvas, x: f32, y: f32, sky: &Sky) {
    let dark = 1. - smooth(-0.02, 0.22, sky.h);
    let wall = mix(0xff6b4436, 0xff171426, 1. - sky.light());
    let roof = mix(0xff3b2a35, 0xff0c0d1d, 1. - sky.light());
    c.rect(x + 8., y - 13., 3., 6., 0., roof);
    let t = sky.secs as f32;
    for i in 0..6 {
        let f = (t * 0.16 + i as f32 / 6.).fract();
        c.glow(
            x + 9.5 + f * (4. + sky.wind * 1.1) + (t + i as f32).sin() * f * 2.,
            y - 14. - f * 24. / (1. + sky.wind * 0.03),
            2.5 + f * 6.,
            fade(mix(0xff9aa4c8, 0xffffffff, sky.light()), 0.5 * (1. - f)),
        );
    }
    c.rect(x, y - 6., 14., 9., 0., wall);
    c.poly(
        &[(x - 2.5, y - 5.5), (x + 7., y - 12.5), (x + 16.5, y - 5.5)],
        roof,
    );
    if dark > 0.02 {
        let flicker = 0.92 + 0.08 * (t * 5.3).sin();
        c.glow(x + 7., y - 1., 17., fade(0xffffb54d, 0.75 * dark * flicker));
    }
    let pane = mix(0xff9fc4d8, 0xffffd27a, dark);
    c.rect(x + 2.6, y - 3.6, 3.2, 3.6, 0.4, pane);
    c.rect(x + 8.4, y - 3.6, 3.2, 3.6, 0.4, pane);
}
pub fn birds(c: &Canvas, w: f32, hor: f32, sky: &Sky) {
    if sky.h < 0.02 || sky.rain > 0. || sky.snow > 0. || sky.fog > 0. {
        return;
    }
    let t = sky.secs as f32;
    let x0 = (t * (7. + sky.wind * 0.2)).rem_euclid(w + 240.) - 60.;
    let ink = fade(mix(0xff1c2740, 0xff2a1830, sky.gold()), 0.75);
    for (i, (dx, dy, r)) in [
        (0., 0., 4.6),
        (-13., 6., 3.8),
        (-12., -7., 3.6),
        (-26., 11., 3.2),
    ]
    .into_iter()
    .enumerate()
    {
        let flap = (t * 6.5 + i as f32 * 1.3).sin();
        let (x, y) = (x0 + dx, hor * 0.42 + dy + (t * 0.8 + i as f32).sin() * 2.);
        c.stroke(
            &[
                (x - r, y - 1.4 * flap),
                (x - r * 0.45, y - 1.6 - flap * 0.8),
                (x, y),
                (x + r * 0.45, y - 1.6 - flap * 0.8),
                (x + r, y - 1.4 * flap),
            ],
            1.1,
            ink,
            true,
        );
    }
}
/// Sky, sun or moon, and far clouds, without any land.
pub fn heavens(c: &Canvas, w: f32, h: f32, hor: f32, sky: &Sky) {
    backdrop(c, w, h, sky);
    stars(
        c,
        w,
        hor,
        (1. - smooth(-0.3, -0.03, sky.h)) * (1. - 0.85 * smooth(0.3, 0.9, sky.cloud)),
        sky.secs,
    );
    let (x, y) = sky.orb(w, hor);
    if sky.night {
        let v = smooth(0., 0.1, sky.p) * (1. - smooth(0.9, 1., sky.p));
        moon(
            c,
            x,
            y,
            13.,
            sky.phase,
            v * (1. - smooth(0.5, 0.86, sky.cloud)),
        );
        // Afterglow lingers where the sun went down, or is about to rise.
        let k = smooth(-0.3, 0., sky.h) * (1. - 0.7 * sky.cloud);
        let gp = sky.p.min(1. - sky.p);
        let gone = Sky {
            p: if sky.p < 0.5 { 1. } else { 0. },
            ..*sky
        };
        c.glow(
            gone.orb(w, hor).0,
            hor + 12. + gp * 60.,
            130.,
            fade(0xffff8a55, 0.75 * k),
        );
    } else {
        sun(c, x, y, 15., sky);
    }
    clouds(c, w, hor, sky, false);
}
pub fn alpine(c: &Canvas, w: f32, h: f32, sky: &Sky) {
    heavens(c, w, h, 94., sky);
    birds(c, w, 118., sky);
    peaks(c, w, sky);
    clouds(c, w, 90., sky, true);
    falling(c, w, h, sky);
}
fn camel(c: &Canvas, x: f32, y: f32, s: f32, t: f32, ink: u32) {
    let st = c.save(x, y, s);
    for (i, lx) in [-5.2, -3.6, 3.6, 5.].into_iter().enumerate() {
        let a = (t * 2.6 + i as f32 * 1.7).sin();
        c.stroke(
            &[(lx, -8.), (lx + a * 0.9, -4.), (lx + a * 2.2, 0.)],
            1.25,
            ink,
            false,
        );
    }
    c.ellipse(0., -10., 7., 3.6, ink);
    c.ellipse(-0.5, -13.4, 3.6, 3.4, ink);
    c.stroke(&[(5.5, -10.), (9.4, -10.4), (10.4, -16.)], 2.1, ink, true);
    c.ellipse(11.8, -16.6, 2.5, 1.3, ink);
    c.line(-6.8, -11., -8.2, -6.6, 0.8, ink);
    c.restore(st);
}
/// Rolling sand that takes its color from the hour.
pub fn desert(c: &Canvas, w: f32, h: f32, sky: &Sky, caravan: bool) {
    let t = sky.secs as f32;
    let l = sky.light();
    let g = sky.gold();
    let rows: [(f32, f32, f32, f32, [u32; 3]); 4] = [
        (0.56, 0.05, 0.021, 0.4, [0xff343263, 0xffcf6f68, 0xffecc48d]),
        (
            0.64,
            0.085,
            0.0135,
            3.,
            [0xff28285a, 0xffa8484f, 0xffe2ac6d],
        ),
        (0.73, 0.1, 0.0165, 1., [0xff1a1c45, 0xff6a3353, 0xffcf8f52]),
        (0.87, 0.1, 0.012, -1.4, [0xff0d1030, 0xff2f2347, 0xffb07243]),
    ];
    for (i, (base, amp, freq, offset, [n, s, d])) in rows.into_iter().enumerate() {
        let f = |x: f32| {
            let v = (x * freq + offset).sin();
            h * (base - amp * v.abs().powf(1.4) * v.signum())
        };
        let col = mix(mix(n, d, l), s, g * 0.9);
        let mut p = vec![(-2., h + 2.)];
        let mut x = -2.;
        while x <= w + 4. {
            p.push((x, f(x)));
            x += 5.;
        }
        p.push((w + 4., h + 2.));
        if caravan && i == 1 {
            let ink = mix(mix(0xff0e0f2a, 0xff6b4430, l), 0xff42202f, g);
            for j in 0..4 {
                let x = (t * 2.4 + 80. - j as f32 * 25.).rem_euclid(w + 120.) - 50.;
                camel(c, x, f(x) + 0.6, 0.78, t + j as f32 * 0.8, ink);
            }
        }
        c.poly_grad(
            &p,
            h * (base - amp),
            h * (base + 0.3),
            mix(col, 0xffffe2b0, 0.22 * (l + g).min(1.)),
            col,
        );
        // Grains skate over the crest when it is windy.
        for j in 0..(sky.wind * 0.5).min(16.) as u32 {
            let q = hash(j + i as u32 * 50);
            let x = (q * w + t * (14. + sky.wind) * (0.5 + q)).rem_euclid(w);
            let y = f(x) - 1.5 - 5. * hash(j + 90) * (1. + (t * 2. + q * 9.).sin());
            c.line(
                x,
                y,
                x + 5. + 5. * q,
                y - 0.5,
                0.7,
                fade(mix(col, 0xffffffff, 0.45), 0.5),
            );
        }
    }
}
pub fn dunes(c: &Canvas, w: f32, h: f32, sky: &Sky, caravan: bool) {
    let hor = h * 0.6;
    heavens(c, w, h, hor, sky);
    birds(c, w, hor, sky);
    desert(c, w, h, sky, caravan);
    clouds(c, w, hor * 0.8, sky, true);
    falling(c, w, h, sky);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sun_follows_the_clock() {
        let noon = Sky::at(720., 360., 1080.);
        assert!(!noon.night && (noon.h - 1.).abs() < 0.01);
        let dusk = Sky::at(1079., 360., 1080.);
        assert!(!dusk.night && dusk.h < 0.02 && !dusk.morning && dusk.gold() > 0.5);
        let late = Sky::at(0., 360., 1080.);
        assert!(late.night && late.h < -0.99);
        let dawn = Sky::at(350., 360., 1080.);
        assert!(dawn.night && dawn.morning && dawn.p > 0.9);
        assert!(dusk.orb(380., 118.).0 > noon.orb(380., 118.).0);
    }
    #[test]
    fn known_full_moon() {
        // 2026-12-24 01:28 UTC
        assert!((moon_phase(1_798_075_680) - 0.5).abs() < 0.03);
    }
}
