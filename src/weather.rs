//! No location permission. Only fetch the city explicitly configured on a weather tile.
use crate::{
    creator::http,
    draw::*,
    model::{Motion, Tile},
    sky::{self, Sky},
};
use chrono::{DateTime, Local};
use serde_json::Value;
#[derive(Clone, Default, Debug)]
pub struct Report {
    pub status: String,
    pub updated: i64,
    pub city: String,
    pub temp: f64,
    pub feels: f64,
    pub wind: f64,
    pub humidity: f64,
    pub aqi: Option<f64>,
    pub code: u64,
    /// Seconds east of UTC, so the scene follows the city's own clock.
    pub offset: i64,
    /// Minutes after local midnight.
    pub rise: f32,
    pub set: f32,
    pub cloud: f64,
    pub dir: f64,
    pub gust: f64,
    pub high: f64,
    pub low: f64,
    pub hours: Vec<Hour>,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Hour {
    pub at: i64,
    pub temp: f64,
    pub code: u64,
    pub rain: f64,
}
pub fn encode(s: &str) -> String {
    s.as_bytes()
        .iter()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (*b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
pub fn fetch(query: &str) -> Result<Report, String> {
    let (city, region) = query.split_once(',').unwrap_or((query, ""));
    let url = format!(
        "/v1/search?name={}&count=20&language=en",
        encode(city.trim())
    );
    let data = http("geocoding-api.open-meteo.com", &url, "", "")?;
    let place = data["results"]
        .as_array()
        .and_then(|a| {
            a.iter().find(|p| {
                let region = region.trim().to_lowercase();
                region.is_empty()
                    || ["admin1", "country", "country_code"]
                        .iter()
                        .any(|k| p[*k].as_str().is_some_and(|v| v.to_lowercase() == region))
            })
        })
        .ok_or("City not found. Right-click to choose another.")?;
    let coords = format!(
        "latitude={}&longitude={}",
        num(place, "latitude")?,
        num(place, "longitude")?
    );
    let data = http(
        "api.open-meteo.com",
        &format!("/v1/forecast?{coords}&current=temperature_2m,relative_humidity_2m,apparent_temperature,wind_speed_10m,wind_direction_10m,wind_gusts_10m,weather_code,cloud_cover&hourly=temperature_2m,weather_code,precipitation_probability&daily=sunrise,sunset,temperature_2m_max,temperature_2m_min&timezone=auto&timeformat=unixtime&forecast_days=2"),
        "",
        "",
    )?;
    let cur = &data["current"];
    let aqi = http(
        "air-quality-api.open-meteo.com",
        &format!("/v1/air-quality?{coords}&current=us_aqi"),
        "",
        "",
    )
    .ok()
    .and_then(|v| v["current"]["us_aqi"].as_f64());
    let offset = data["utc_offset_seconds"].as_i64().unwrap_or(0);
    let daily = &data["daily"];
    let minute = |k: &str, other: f32| {
        daily[k][0]
            .as_i64()
            .map_or(other, |v| (v + offset).rem_euclid(86400) as f32 / 60.)
    };
    let hourly = &data["hourly"];
    let now = Local::now().timestamp();
    let hours = hourly["time"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, at)| {
            Some(Hour {
                at: at.as_i64()?,
                temp: hourly["temperature_2m"][i].as_f64()?,
                code: hourly["weather_code"][i].as_u64().unwrap_or(0),
                rain: hourly["precipitation_probability"][i]
                    .as_f64()
                    .unwrap_or(0.),
            })
        })
        .filter(|h| h.at > now - 3600)
        .take(13)
        .collect();
    Ok(Report {
        offset,
        rise: minute("sunrise", 375.),
        set: minute("sunset", 1110.),
        cloud: cur["cloud_cover"].as_f64().unwrap_or(20.),
        dir: cur["wind_direction_10m"].as_f64().unwrap_or(0.),
        gust: cur["wind_gusts_10m"].as_f64().unwrap_or(0.),
        high: daily["temperature_2m_max"][0].as_f64().unwrap_or(0.),
        low: daily["temperature_2m_min"][0].as_f64().unwrap_or(0.),
        hours,
        city: format!(
            "{}, {}",
            place["name"].as_str().unwrap_or(city),
            place["country_code"].as_str().unwrap_or("")
        ),
        updated: Local::now().timestamp(),
        status: String::new(),
        temp: num(cur, "temperature_2m")?,
        wind: num(cur, "wind_speed_10m")?,
        feels: num(cur, "apparent_temperature")?,
        humidity: num(cur, "relative_humidity_2m")?,
        aqi,
        code: cur["weather_code"].as_u64().unwrap_or(999),
    })
}
fn num(v: &Value, k: &str) -> Result<f64, String> {
    v[k].as_f64().ok_or_else(|| "Data unavailable".into())
}
/// The sky above the tile's city, at that city's current time and weather.
pub fn sky(t: &Tile, now: &DateTime<Local>) -> Sky {
    let f = &t.forecast;
    let mut s = if f.city.is_empty() {
        Sky::local(now)
    } else {
        let minute = (now.timestamp() + f.offset).rem_euclid(86400) as f32 / 60.;
        Sky::at(minute, f.rise, f.set).weather(f.code, f.cloud as f32 / 100., f.wind as f32)
    };
    s.dir = f.dir as f32;
    s.secs = if t.spec.motion == Motion::Still {
        1234.
    } else {
        sky::secs(now)
    };
    s
}
pub fn describe(code: u64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 | 80..=82 => "Rain",
        71..=77 | 85 | 86 => "Snow",
        95..=99 => "Thunderstorms",
        _ => "Right now",
    }
}
/// A small drawn weather symbol, so day and night differ without an icon font.
pub fn symbol(c: &Canvas, x: f32, y: f32, s: f32, code: u64, night: bool) {
    let st = c.save(x, y, s / 24.);
    let cloudy = (2..500).contains(&code);
    if code <= 2 || (80..=82).contains(&code) {
        let (a, b, r) = if cloudy { (5., -5., 6.) } else { (0., 0., 7.5) };
        if night {
            c.glow(a, b, r * 2.2, 0x55c4d4ff);
            c.poly(
                &(0..=24)
                    .map(|i| {
                        let q = i as f32 / 12. * std::f32::consts::PI;
                        let k = if i <= 12 { 1. } else { 0.55 };
                        (a + r * q.sin() * k - 1.5, b - r * q.cos())
                    })
                    .collect::<Vec<_>>(),
                0xffe6ecff,
            );
        } else {
            c.glow(a, b, r * 2.4, 0x80ffd06a);
            c.dot(a, b, r, 0xffffd25e);
        }
    }
    if cloudy {
        let col = if matches!(code, 95..=99 | 65 | 67 | 82) {
            0xffb4c0d4
        } else {
            0xfff3f7ff
        };
        c.dot(-5., 2.5, 5.2, col);
        c.dot(1., -1., 6.6, col);
        c.dot(7., 3., 4.7, col);
        c.rect(-9.5, 1.5, 20., 6.2, 3.1, col);
        match code {
            51..=67 | 80..=82 | 95..=99 => {
                for i in 0..3 {
                    let q = i as f32 * 5.5 - 5.;
                    c.line(q + 1., 10.5, q - 0.8, 14., 1.7, 0xff7fc4ff);
                }
            }
            71..=77 | 85 | 86 => {
                for i in 0..3 {
                    c.dot(
                        i as f32 * 5.5 - 5.,
                        12. + (i % 2) as f32 * 2.,
                        1.4,
                        0xffffffff,
                    );
                }
            }
            45 | 48 => {
                c.line(-8., 11., 8., 11., 1.6, 0xffdde6f2);
                c.line(-5., 14.5, 10., 14.5, 1.6, 0xffdde6f2);
            }
            _ => (),
        }
        if code >= 95 {
            c.poly(
                &[
                    (2., 7.),
                    (-2., 13.),
                    (1., 13.),
                    (0., 18.),
                    (5., 11.),
                    (2., 11.),
                ],
                0xffffd35c,
            );
        }
    }
    c.restore(st);
}
pub fn clock(t: &Tile, at: i64) -> String {
    let h = (at + t.forecast.offset).rem_euclid(86400) / 3600;
    if t.spec.twelve {
        format!("{} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" })
    } else {
        format!("{h:02}")
    }
}
pub fn degrees(t: &Tile, v: f64) -> String {
    if t.spec.style == 1 {
        format!("{:.0}°", v * 1.8 + 32.)
    } else {
        format!("{v:.0}°")
    }
}
pub fn speed(t: &Tile, v: f64) -> (String, &'static str) {
    if t.spec.style == 1 {
        (format!("{:.0}", v / 1.609), "mph")
    } else {
        (format!("{v:.0}"), "km/h")
    }
}
pub fn compass(dir: f64) -> &'static str {
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][((dir / 45. + 0.5) as usize) % 8]
}
/// Drifting lines of air that bend and speed up with the wind.
pub fn streams(c: &Canvas, w: f32, y0: f32, y1: f32, wind: f32, secs: f64, col: u32) {
    let t = secs as f32;
    let n = 5 + (wind / 9.).min(8.) as i32;
    for i in 0..n {
        let q = sky::hash(i as u32 + 300);
        let y = y0 + (y1 - y0) * (i as f32 + 0.5) / n as f32;
        let len = 50. + 70. * q + wind;
        let span = w + len + 60.;
        let x = (q * span + t * (14. + wind * 3.4) * (0.7 + 0.6 * q)).rem_euclid(span) - len - 20.;
        let mut last = None;
        for j in 0..=10 {
            let k = j as f32 / 10.;
            let px = x + len * k;
            let p = (
                px,
                y + (px * 0.028 + i as f32 * 2. + t * 0.7).sin() * (3. + 3. * q),
            );
            if let Some((a, b)) = last {
                c.line(
                    a,
                    b,
                    p.0,
                    p.1,
                    1.5,
                    fade(col, (k * 3.1).sin().max(0.) * (0.35 + 0.5 * q)),
                );
            }
            last = Some(p);
        }
    }
}
/// How many beads the air leaves on the window. Dry air leaves almost none.
pub fn beads(humidity: f32) -> usize {
    (4. + 130. * (humidity / 100.).clamp(0., 1.).powf(2.2)) as usize
}
/// The view through a cold window. Damp air fogs the glass and gathers in drops, and each
/// drop is a small lens that shows the landscape upside down.
fn window(c: &Canvas, w: f32, humidity: f32, secs: f32) {
    c.flush();
    let s = c.zoom();
    let (wide, high) = (c.width as usize, c.height as usize);
    let view: Vec<u32> =
        unsafe { std::slice::from_raw_parts(c.bits as *const u32, wide * high) }.to_vec();
    let look = |x: f32, y: f32| {
        let x = ((x * s) as isize).clamp(2, wide as isize - 3) as usize;
        let y = ((y * s) as isize).clamp(2, high as isize - 3) as usize;
        view[y * wide + x] | 0xff000000
    };
    // A soft copy of the scene, as seen past the glass.
    let (gw, gh) = (wide / 6 + 1, high / 6 + 1);
    let mut soft = vec![[0f32; 3]; gw * gh];
    for (i, v) in soft.iter_mut().enumerate() {
        let (x, y) = (
            (i % gw * 6 + 3).min(wide - 1),
            (i / gw * 6 + 3).min(high - 1),
        );
        let p = view[y * wide + x];
        *v = [0, 8, 16].map(|k| (p >> k & 255) as f32);
    }
    for _ in 0..2 {
        let old = soft.clone();
        for y in 0..gh {
            for x in 0..gw {
                let mut sum = [0f32; 3];
                for (dx, dy) in [
                    (0, 0),
                    (0, 2),
                    (2, 0),
                    (2, 2),
                    (1, 1),
                    (1, 0),
                    (0, 1),
                    (2, 1),
                    (1, 2),
                ] {
                    let u = (x + dx).saturating_sub(1).min(gw - 1);
                    let v = (y + dy).saturating_sub(1).min(gh - 1);
                    for k in 0..3 {
                        sum[k] += old[v * gw + u][k] / 9.;
                    }
                }
                soft[y * gw + x] = sum;
            }
        }
    }
    let damp = smooth(30., 95., humidity);
    c.shade(0., 0., w, 180., |x, y| {
        let (u, v) = ((x * s / 6. - 0.5).max(0.), (y * s / 6. - 0.5).max(0.));
        let (a, b) = ((u as usize).min(gw - 2), (v as usize).min(gh - 2));
        let (p, q) = ((u - a as f32).min(1.), (v - b as f32).min(1.));
        let mut col = 0xff000000;
        let near = |i: usize, j: usize| soft[(b + j) * gw + a + i];
        for k in 0..3 {
            let at = |i: usize, j: usize| near(i, j)[k];
            let top = at(0, 0) * (1. - p) + at(1, 0) * p;
            let low = at(0, 1) * (1. - p) + at(1, 1) * p;
            let n = top * (1. - q) + low * q;
            // Fog lifts the darks first.
            col |= ((n + (205. - n) * 0.2 * damp) as u32) << (8 * k);
        }
        fade(col, 0.35 + 0.6 * damp)
    });
    let drop = |x: f32, y: f32, r: f32, seed: u32| {
        let (a, b) = (sky::hash(seed) * 6.3, sky::hash(seed + 1) * 6.3);
        // Surface tension keeps it round, gravity fills the bottom.
        let edge = move |dx: f32, dy: f32| {
            let t = dy.atan2(dx);
            let uneven = 0.045 * (2. * t + a).sin() + 0.03 * (3. * t + b).sin();
            let sag = if dy < 0. {
                -0.1 * (t.sin()).powi(2)
            } else {
                0.05 * t.sin()
            };
            r * (1. + uneven + sag)
        };
        if r > 3. {
            c.glow(x + r * 0.08, y + r * 0.3, r * 1.45, 0x46060c1c);
        }
        let m = r * 1.15 + 1.;
        c.shade(x - m, y - m, m * 2., m * 2., |u, v| {
            let (dx, dy) = (u - x, v - y);
            let e = edge(dx, dy);
            let q = dx.hypot(dy) / e;
            let cover = ((1. - q) * e * s + 0.5).clamp(0., 1.);
            if cover <= 0. {
                return 0;
            }
            // A dome bends light most near its rim.
            let bend = -(1.1 + 2.3 * q * q) * (26. / r.max(9.)).max(1.);
            let sx = x + dx * bend;
            let sy = 92. + dy * bend * 1.5;
            let blur = |d: f32| {
                let a = mix(look(sx - d, sy), look(sx + d, sy), 0.5);
                mix(a, mix(look(sx, sy - d), look(sx, sy + d), 0.5), 0.5)
            };
            let mut col = mix(blur(0.7), blur(1.7), 0.5);
            // Bright sky gathers low in the drop, the upper rim stays dark.
            let up = dy / e;
            col = mix(
                col,
                0xffffffff,
                (0.26 * smooth(-0.1, 0.95, up)) * (0.5 + 0.5 * q),
            );
            let rim = smooth(0.72, 1., q);
            col = mix(col, 0xff0a1226, rim * (0.5 - 0.34 * up));
            let crescent = smooth(0.8, 0.9, q) * (1. - smooth(0.92, 0.99, q));
            col = mix(col, 0xffffffff, crescent * smooth(0.35, 0.95, up) * 0.5);
            // The window's own light, small and crisp.
            let (hx, hy) = ((dx / e + 0.34) / 0.2, (dy / e + 0.46) / 0.13);
            let (tx, ty) = (hx * 0.9 + hy * 0.4, hy * 0.9 - hx * 0.4);
            let spark = 1. - smooth(0.7, 1.05, tx.hypot(ty));
            col = mix(col, 0xffffffff, spark * 0.92);
            fade(col, cover)
        });
    };
    let n = beads(humidity);
    for i in 0..n as u32 {
        let h = sky::hash(i * 3 + 2000);
        let r = 0.9 + 3.4 * h.powi(5) + 0.9 * h;
        let (x, y) = (
            w * sky::hash(i * 3 + 2001),
            8. + 168. * sky::hash(i * 3 + 2002),
        );
        // Leave the reading clear.
        if x < 168. && (16.0..126.).contains(&y) && r > 1.2 {
            continue;
        }
        drop(x, y, r, i + 40);
    }
    // Heavy drops let go now and then, and wipe a track on the way down.
    if humidity >= 58. {
        let p = (secs / 13.).fract();
        let lane = (secs / 13.).floor() as u32;
        let x = 204. + 50. * sky::hash(lane + 7);
        let fall = smooth(0.12, 0.9, p);
        let y = 26. + 190. * fall.powf(1.4);
        let wob = |v: f32| x + 2.6 * (v * 0.06 + lane as f32).sin();
        let gone = 1. - smooth(0.86, 1., p);
        c.shade(x - 8., 24., 16., (y - 24.).clamp(1., 156.), |u, v| {
            let d = (u - wob(v)).abs();
            let k = (1. - smooth(1.6, 3., d)) * smooth(24., 44., v) * gone;
            fade(look(u, v), k * 0.75)
        });
        drop(wob(y), y, 4.6 + 1.2 * smooth(0., 0.3, p), lane + 90);
    }
    let sway = 0.5 * (secs * 0.9).sin();
    let big = 17. + 13. * (humidity / 100.).clamp(0., 1.);
    drop(352., 52., big * 0.3, 11);
    drop(276., 112., big * 0.36, 17);
    drop(346., 126., big * 0.24, 23);
    drop(313., 84. + sway * 0.4, big + 0.15 * sway, 5);
}
fn glass(c: &Canvas, x: f32, y: f32, w: f32, h: f32) {
    c.rect(x, y, w, h, 12., 0x3a0c1832);
    let st = c.save(x, y, 1.);
    c.rim(w, h, 12., 0x50ffffff, 0x14ffffff);
    c.restore(st);
}
/// How many faces the card has.
pub fn faces(t: &Tile) -> u8 {
    if t.spec.span() == 1 {
        3
    } else {
        5
    }
}
/// The square: now, the next hours, and the details.
fn small(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let f = &t.forecast;
    let ready = !f.city.is_empty();
    let s = sky(t, now);
    sky::alpine(c, 180., 180., &s);
    c.blend(
        0.,
        0.,
        180.,
        180.,
        0.,
        90.,
        &[(0., 0x50071430), (0.6, 0x14071430), (1., 0x60071430)],
    );
    let soft = 0xe0ffffff;
    if !ready {
        let set = !t.spec.text.is_empty();
        let place = if set { &t.spec.text } else { "Weather" };
        c.cast(place, 16., 27., 150., 16., 1, WHITE, 0);
        let (a, b) = match (set, f.status.is_empty()) {
            (false, _) => ("Right-click to", "set your city"),
            (_, true) => ("Looking", "outside…"),
            _ if f.status.starts_with("City") => ("City", "not found"),
            _ => ("Waiting for", "the weather"),
        };
        c.cast(a, 16., 130., 150., 14., 1, WHITE, 0);
        c.cast(b, 16., 149., 150., 14., 1, WHITE, 0);
        return;
    }
    let night = |at: i64| {
        let m = (at + f.offset).rem_euclid(86400) as f32 / 60.;
        m < f.rise || m > f.set
    };
    c.cast(&f.city, 16., 25., 124., 14.5, 1, WHITE, 0);
    let page = t.page % 3;
    match page {
        1 => {
            glass(c, 10., 42., 160., 126.);
            let all = f.hours.iter().enumerate().step_by(2).take(5);
            for (row, (i, h)) in all.enumerate() {
                let y = 57. + row as f32 * 24.;
                let label = if i == 0 { "Now".into() } else { clock(t, h.at) };
                c.label(&label, 20., y, 50., 12., 1, soft);
                symbol(c, 92., y, 17., h.code, night(h.at));
                c.text(&degrees(t, h.temp), 110., y, 50., 13.5, 1, WHITE, 2);
            }
        }
        2 => {
            glass(c, 10., 42., 160., 126.);
            let (v, unit) = speed(t, f.wind);
            let all = [
                ("Feels like", degrees(t, f.feels)),
                ("Wind", format!("{v} {unit}")),
                ("Humidity", format!("{:.0}%", f.humidity)),
                (
                    "Air quality",
                    f.aqi.map_or("—".into(), |a| format!("{a:.0}")),
                ),
            ];
            for (i, (name, value)) in all.iter().enumerate() {
                let y = 61. + i as f32 * 29.;
                c.label(name, 20., y, 80., 12., 0, soft);
                c.text(value, 80., y, 80., 13., 1, WHITE, 2);
            }
        }
        _ => {
            c.cast(&degrees(t, f.temp), 13., 66., 150., 52., 0, WHITE, 0);
            c.cast(describe(f.code), 16., 138., 150., 14., 1, WHITE, 0);
            let line = format!("H {}   L {}", degrees(t, f.high), degrees(t, f.low));
            c.cast(&line, 16., 157., 150., 12.5, 0, soft, 0);
        }
    }
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    if t.spec.span() == 1 {
        return small(c, t, now);
    }
    let f = &t.forecast;
    let ready = !f.city.is_empty();
    let sky = sky(t, now);
    if ready && t.page % 5 == 3 {
        crate::live::farm(
            c,
            380.,
            &sky,
            &[(204., 133., 40.), (254., 131., 52.), (359., 140., 42.)],
            (311., 154., 92.),
        );
    } else {
        sky::alpine(c, 380., 180., &sky);
    }
    if ready && t.page % 5 == 4 {
        window(c, 380., f.humidity as f32, sky.secs as f32);
    }
    c.blend(
        0.,
        0.,
        380.,
        180.,
        0.,
        0.,
        &[(0., 0x4a071430), (0.55, 0x00071430), (1., 0x00071430)],
    );
    let white = WHITE;
    let soft = 0xd8ffffff;
    let place = if ready {
        &f.city
    } else if t.spec.text.is_empty() {
        "Choose location"
    } else {
        &t.spec.text
    };
    c.cast(place, 20., 25., 240., 16., 1, white, 0);
    if !ready {
        c.cast(
            if t.spec.text.is_empty() {
                "Right-click to set your city"
            } else if f.status.is_empty() {
                "Looking outside…"
            } else {
                if f.status.starts_with("City") {
                    "City not found"
                } else {
                    "Waiting for weather"
                }
            },
            20.,
            78.,
            300.,
            23.,
            1,
            white,
            0,
        );
        c.cast(
            if f.status.is_empty() {
                "The scene follows your local time"
            } else {
                &f.status
            },
            20.,
            108.,
            300.,
            13.,
            0,
            soft,
            0,
        );
        return;
    }
    let page = t.page % 5;
    let accent = t.spec.accent(0xffffd27a);
    match page {
        1 => {
            glass(c, 14., 44., 352., 98.);
            let hours = &f.hours[..f.hours.len().min(7)];
            for (i, h) in hours.iter().enumerate() {
                let x = 40. + i as f32 * 50.;
                let night = {
                    let m = (h.at + f.offset).rem_euclid(86400) as f32 / 60.;
                    m < f.rise || m > f.set
                };
                let label = if i == 0 { "Now".into() } else { clock(t, h.at) };
                c.center(
                    &label,
                    x,
                    59.,
                    48.,
                    12.,
                    1,
                    if i == 0 { white } else { soft },
                );
                symbol(c, x, 85., 24., h.code, night);
                c.center(&degrees(t, h.temp), x + 2., 122., 48., 15., 1, white);
            }
            c.cast("Next hours", 20., 160., 200., 12., 1, soft, 0);
        }
        2 => {
            let a = f.aqi.unwrap_or(0.) as f32;
            c.cast(
                &f.aqi.map_or("—".into(), |a| format!("{a:.0}")),
                18.,
                72.,
                200.,
                48.,
                1,
                white,
                0,
            );
            let name = match a as i32 {
                _ if f.aqi.is_none() => "Air quality unavailable",
                0..=50 => "Good air",
                51..=100 => "Moderate air",
                101..=150 => "Unhealthy for sensitive groups",
                151..=200 => "Unhealthy air",
                201..=300 => "Very unhealthy air",
                _ => "Hazardous air",
            };
            c.cast(name, 20., 108., 300., 15., 1, white, 0);
            let stops = [
                (0., 0xff55d68a),
                (0.2, 0xfff2d857),
                (0.4, 0xfff59c4b),
                (0.6, 0xffef5d5d),
                (0.8, 0xffa65bd0),
                (1., 0xff7c2f4d),
            ];
            c.rect(19., 129., 222., 8., 4., 0x40081226);
            c.blend(20., 130., 220., 6., 3., 0., &stops);
            let x = 20. + 220. * (a / 300.).clamp(0.01, 0.99);
            c.dot(x, 133., 6.5, 0xffffffff);
            c.dot(x, 133., 3.4, 0xff22314d);
            c.cast("US AQI", 20., 160., 200., 12., 1, soft, 0);
        }
        3 => {
            let (v, unit) = speed(t, f.wind);
            c.cast(&v, 18., 72., 150., 48., 1, white, 0);
            let w = c.measure(&v, 48., 1);
            c.cast(unit, 26. + w, 82., 60., 16., 1, soft, 0);
            c.cast(
                &format!(
                    "From the {}  ·  gusts {}",
                    compass(f.dir),
                    speed(t, f.gust).0
                ),
                20.,
                110.,
                240.,
                14.,
                1,
                white,
                0,
            );
            c.cast("Wind", 20., 160., 200., 12., 1, soft, 0);
        }
        4 => {
            c.cast(
                &format!("{:.0}%", f.humidity),
                18.,
                72.,
                200.,
                48.,
                1,
                white,
                0,
            );
            c.cast(
                match f.humidity as i32 {
                    ..=30 => "Dry air",
                    31..=60 => "Comfortable",
                    61..=80 => "Humid",
                    _ => "Very humid",
                },
                20.,
                110.,
                220.,
                15.,
                1,
                white,
                0,
            );
            c.cast("Humidity", 20., 160., 200., 12., 1, soft, 0);
        }
        _ => {
            c.cast(&degrees(t, f.temp), 17., 76., 220., 60., 4, white, 0);
            c.cast(describe(f.code), 20., 119., 220., 16., 1, white, 0);
            c.cast(
                &format!(
                    "H {}   L {}   ·   Feels {}",
                    degrees(t, f.high),
                    degrees(t, f.low),
                    degrees(t, f.feels)
                ),
                20.,
                140.,
                260.,
                13.,
                0,
                0xf0ffffff,
                0,
            );
            if !f.status.is_empty() {
                c.cast(&f.status, 20., 160., 260., 11., 0, soft, 0);
            }
        }
    }
    for i in 0..5 {
        let on = page == i;
        c.rect(
            307. + i as f32 * 11. - if on { 4. } else { 0. } + if i > page { 4. } else { 0. },
            158.,
            if on { 13. } else { 5. },
            5.,
            2.5,
            if on { accent | 0xff000000 } else { 0x80ffffff },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn city_encoding() {
        assert_eq!(encode("São Paulo"), "S%C3%A3o%20Paulo");
    }
    #[test]
    #[ignore = "queries Open-Meteo with a public test city"]
    fn live() {
        let f = fetch("Paris, FR").unwrap();
        assert!(f.city.contains("Paris"));
        assert!(f.aqi.is_some());
        assert!(f.rise < f.set && f.hours.len() > 6);
    }
}
