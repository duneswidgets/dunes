//! What Windows reports as the current media session. Read on a worker that only
//! lives while a Now playing widget is on screen. Nothing leaves the computer.
use crate::draw::*;
use chrono::Local;
use std::{
    cell::RefCell,
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
        Condvar, Mutex,
    },
    time::Duration,
};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
};

#[derive(Clone, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Seconds, as of `at` in Unix milliseconds.
    pub position: f64,
    pub length: f64,
    pub at: i64,
    cover: Vec<u8>,
}
impl Track {
    pub fn now(&self, ms: i64) -> f64 {
        let extra = if self.playing {
            (ms - self.at).max(0) as f64 / 1000.
        } else {
            0.
        };
        (self.position + extra).clamp(0., self.length.max(0.))
    }
}
static TRACK: Mutex<Option<Track>> = Mutex::new(None);
static ORDERS: Mutex<VecDeque<u8>> = Mutex::new(VecDeque::new());
static BELL: Condvar = Condvar::new();
static STAMP: AtomicI64 = AtomicI64::new(0);
static WANTED: AtomicI64 = AtomicI64::new(0);
/// Whether the thread runs. It ends under this lock, so nobody counts on it meanwhile.
static ALIVE: Mutex<bool> = Mutex::new(false);
static PLAYING: AtomicBool = AtomicBool::new(false);

/// Changes whenever the track, its state or its artwork does.
pub fn stamp() -> i64 {
    STAMP.load(Relaxed)
}
pub fn playing() -> bool {
    PLAYING.load(Relaxed)
}
pub fn track() -> Option<Track> {
    TRACK.lock().ok()?.clone()
}
/// A made-up track for pictures and films.
#[cfg(test)]
pub fn pretend(title: &str, artist: &str, cover: Vec<u8>, at: i64) {
    let track = Track {
        title: title.into(),
        artist: artist.into(),
        playing: true,
        position: 74.,
        length: 226.,
        at,
        cover,
    };
    *TRACK.lock().unwrap() = Some(track);
    PLAYING.store(true, Relaxed);
    STAMP.fetch_add(1, Relaxed);
}
/// When the made-up track began, as the clock of a film runs on its own.
#[cfg(test)]
pub fn retime(at: i64) {
    if let Some(t) = TRACK.lock().unwrap().as_mut() {
        t.at = at;
    }
}
/// Keep the reader running. Call while the widget is visible.
pub fn want(ms: i64) {
    WANTED.store(ms, Relaxed);
    let mut alive = ALIVE.lock().unwrap_or_else(|e| e.into_inner());
    if !*alive {
        *alive = true;
        std::thread::spawn(|| loop {
            let fine = watch();
            let mut alive = ALIVE.lock().unwrap_or_else(|e| e.into_inner());
            if !fine || !wanted() {
                *alive = false;
                return;
            }
        });
    }
}
/// 0 toggles playback, 1 skips ahead, 2 goes back.
pub fn order(id: u8) {
    if let Ok(mut q) = ORDERS.lock() {
        q.push_back(id);
        BELL.notify_all();
    }
}
fn wanted() -> bool {
    Local::now().timestamp_millis() - WANTED.load(Relaxed) < 6000
}
/// False when Windows cannot tell what is playing.
fn watch() -> bool {
    let Ok(manager) = Manager::RequestAsync().and_then(|f| f.join()) else {
        return false;
    };
    let mut last = String::new();
    let mut tries = 0;
    while wanted() {
        let orders: Vec<u8> = ORDERS
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();
        let session = manager.GetCurrentSession().ok();
        if let Some(s) = &session {
            for o in &orders {
                let _ = match o {
                    1 => s.TrySkipNextAsync(),
                    2 => s.TrySkipPreviousAsync(),
                    _ => s.TryTogglePlayPauseAsync(),
                }
                .and_then(|f| f.join());
            }
        }
        let next = session.and_then(|s| {
            let info = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
            let text = |v: windows::core::Result<windows::core::HSTRING>| {
                v.map(|s| s.to_string_lossy()).unwrap_or_default()
            };
            let mut t = Track {
                title: text(info.Title()),
                artist: text(info.Artist()),
                playing: s
                    .GetPlaybackInfo()
                    .and_then(|p| p.PlaybackStatus())
                    .is_ok_and(|p| p == Status::Playing),
                at: Local::now().timestamp_millis(),
                ..Default::default()
            };
            if t.title.is_empty() {
                return None;
            }
            if let Ok(line) = s.GetTimelineProperties() {
                let span = |v: windows::core::Result<windows::Foundation::TimeSpan>| {
                    v.map_or(0., |v| v.Duration as f64 / 1e7)
                };
                t.position = span(line.Position());
                t.length = span(line.EndTime());
                if let Ok(when) = line.LastUpdatedTime() {
                    // FILETIME ticks to Unix milliseconds.
                    let ms = when.UniversalTime / 10_000 - 11_644_473_600_000;
                    if ms > 0 && t.at - ms < 86_400_000 {
                        t.at = ms.min(t.at);
                    }
                }
            }
            let id = format!("{}\n{}", t.title, t.artist);
            let before = track();
            if id != last {
                last = id;
                tries = 0;
            } else if let Some(b) = &before {
                t.cover = b.cover.clone();
            }
            // Players often publish the artwork a moment after the title.
            if t.cover.is_empty() && tries < 4 {
                tries += 1;
                t.cover = (|| {
                    let stream = info.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
                    let size = stream.Size().ok()?.min(8 << 20) as u32;
                    let reader = DataReader::CreateDataReader(&stream).ok()?;
                    let got = reader.LoadAsync(size).ok()?.join().ok()?;
                    let mut data = vec![0; got as usize];
                    reader.ReadBytes(&mut data).ok()?;
                    Some(data)
                })()
                .unwrap_or_default();
            }
            Some(t)
        });
        let before = track();
        let same = match (&before, &next) {
            (Some(a), Some(b)) => {
                a.title == b.title
                    && a.artist == b.artist
                    && a.playing == b.playing
                    && a.cover.len() == b.cover.len()
                    && (a.now(b.at) - b.position).abs() < 1.5
            }
            (None, None) => true,
            _ => false,
        };
        if !same {
            PLAYING.store(next.as_ref().is_some_and(|t| t.playing), Relaxed);
            if let Ok(mut t) = TRACK.lock() {
                *t = next;
            }
            STAMP.fetch_add(1, Relaxed);
        }
        if let Ok(q) = ORDERS.lock() {
            if q.is_empty() {
                let wait = if orders.is_empty() { 1000 } else { 180 };
                let _ = BELL.wait_timeout(q, Duration::from_millis(wait));
            }
        }
    }
    true
}
struct Art {
    stamp: i64,
    square: Option<Canvas>,
    label: Option<Canvas>,
    tint: u32,
}
thread_local! { static ART: RefCell<Option<Art>> = const { RefCell::new(None) }; }
/// Release the decoded cover.
pub fn relax() {
    ART.with_borrow_mut(|a| *a = None);
}
const DUSK: u32 = 0xff8a5a86;
fn art<R>(track: &Option<Track>, f: impl FnOnce(&Art) -> R) -> R {
    ART.with_borrow_mut(|slot| {
        let id = stamp();
        if slot.as_ref().is_none_or(|a| a.stamp != id) {
            let cover = track.as_ref().map(|t| t.cover.as_slice()).unwrap_or(&[]);
            let square = Canvas::from_image(cover, 232);
            let label = Canvas::from_image(cover, 172);
            let tint = square.as_ref().map_or(DUSK, Canvas::average);
            if let Some(c) = &square {
                c.round_off(232., 232., 30.);
            }
            if let Some(c) = &label {
                c.round_off(172., 172., 86.);
            }
            *slot = Some(Art {
                stamp: id,
                square,
                label,
                tint,
            });
        }
        f(slot.as_ref().unwrap())
    })
}
fn stamp_time(v: f64) -> String {
    format!("{}:{:02}", v as i64 / 60, v as i64 % 60)
}
fn sleeve(c: &mut Canvas, a: &Art, x: f32, y: f32, side: f32) {
    if let Some(img) = &a.square {
        c.image(img, x, y, side, side);
        return;
    }
    c.blend(
        x,
        y,
        side,
        side,
        side * 0.13,
        60.,
        &[(0., 0xffffa266), (0.5, 0xffe4617a), (1., 0xff5d3b8c)],
    );
    let m = side / 2.;
    c.center("\u{E8D6}", x + m, y + m, side, side * 0.36, 3, 0xe0ffffff);
}
fn vinyl(c: &mut Canvas, a: &Art, t: f64) {
    // The record slides out of its sleeve and spins while music plays.
    let (x, y) = (134., 90.);
    c.glow(x + 2., y + 8., 72., 0x70000000);
    c.dot(x, y, 56., 0xff101014);
    for r in [52., 47.5, 43., 38.5, 34., 29.5] {
        c.arc(x, y, r, 0., 360., 0.7, 0x22ffffff);
    }
    let turn = (t * 200.) as f32 % 360.;
    for k in [0., 180.] {
        c.arc(x, y, 43., -62. + k, 24., 17., 0x12ffffff);
        c.arc(x, y, 43., -56. + k, 12., 17., 0x16ffffff);
    }
    let st = c.spin(x, y, turn);
    if let Some(img) = &a.label {
        c.image(img, -22., -22., 44., 44.);
    } else {
        c.dot(0., 0., 22., 0xffff8a5c);
        c.arc(0., 0., 14., 20., 130., 2., 0x90fff1d8);
    }
    c.restore(st);
    c.dot(x, y, 3., 0xff101014);
    c.glow(78., 98., 88., 0x58000000);
    if let Some(img) = &a.square {
        c.image(img, 22., 34., 112., 112.);
    } else {
        c.blend(
            22.,
            34.,
            112.,
            112.,
            15.,
            60.,
            &[(0., 0xffffa266), (0.5, 0xffe4617a), (1., 0xff5d3b8c)],
        );
        c.center("\u{E8D6}", 78., 90., 70., 40., 3, 0xe0ffffff);
    }
}
/// A tape whose reels wind from one side to the other as the song plays.
fn cassette(c: &mut Canvas, a: &Art, base: u32, track: &Option<Track>, t: f64, ms: i64) {
    let (x, y, w, h) = (18., 38., 172., 108.);
    let done = track
        .as_ref()
        .filter(|t| t.length > 1.)
        .map_or(0.35, |t| (t.now(ms) / t.length) as f32);
    c.rect(x + 1., y + 6., w, h, 11., 0x48000000);
    c.blend(
        x,
        y,
        w,
        h,
        10.,
        75.,
        &[
            (0., mix(base, 0xffffffff, 0.5)),
            (0.5, mix(base, 0xffffffff, 0.22)),
            (1., mix(base, 0xff10101c, 0.25)),
        ],
    );
    for (u, v) in [(7., 7.), (w - 7., 7.), (7., h - 7.), (w - 7., h - 7.)] {
        c.dot(x + u, y + v, 2.3, 0x70101020);
        c.line(
            x + u - 1.2,
            y + v - 1.2,
            x + u + 1.2,
            y + v + 1.2,
            0.8,
            0x90ffffff,
        );
    }
    // The label carries the cover's colors and the song's name.
    c.rect(x + 13., y + 12., w - 26., 66., 6., 0xfff8f1e4);
    c.rect(
        x + 13.,
        y + 59.,
        w - 26.,
        6.,
        0.,
        mix(a.tint, 0xfff08a4a, 0.35),
    );
    c.rect(
        x + 13.,
        y + 67.,
        w - 26.,
        4.,
        0.,
        mix(a.tint, 0xff3a5fae, 0.5),
    );
    c.line(x + 22., y + 27., x + w - 22., y + 27., 0.7, 0x40203050);
    let name = track.as_ref().map_or("Side A", |t| t.title.as_str());
    c.label(name, x + 22., y + 20., w - 44., 10.5, 1, 0xff3a3550);
    let (wx, wy, ww, wh) = (x + 34., y + 32., w - 68., 25.);
    c.rect(wx, wy, ww, wh, 12.5, 0xff1d1b29);
    for (i, k) in [1. - done, done].into_iter().enumerate() {
        let cx = wx + 17. + i as f32 * (ww - 34.);
        let cy = wy + wh / 2.;
        let st = c.save(0., 0., 1.);
        c.clip_box(wx + 2., wy + 1.5, ww - 4., wh - 3.);
        c.dot(cx, cy, 11. + 15. * k.max(0.).sqrt(), 0xff4c3327);
        c.restore(st);
        c.dot(cx, cy, 9., 0xfff5efe4);
        c.dot(cx, cy, 5.6, 0xff1d1b29);
        // A full reel turns slower than an empty one.
        let turn = (t * -(230. - 110. * k as f64)) as f32 % 360.;
        let st = c.spin(cx, cy, turn);
        for j in 0..6 {
            let (p, q) = (j as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
            c.line(p * 4., q * 4., p * 8., q * 8., 1.9, 0xfff5efe4);
        }
        c.restore(st);
    }
    c.poly(
        &[
            (x + 38., y + h),
            (x + 45., y + h - 19.),
            (x + w - 45., y + h - 19.),
            (x + w - 38., y + h),
        ],
        0x38101020,
    );
    for u in [56., w / 2., w - 56.] {
        c.dot(x + u, y + h - 8., 2.6, 0x80101020);
    }
}
/// The cover floats in its own light.
fn aura(c: &mut Canvas, a: &Art, base: u32, s: f32, live: bool) {
    if let Some(img) = &a.label {
        // The smallest copy, stretched until only its colors are left.
        for (k, o) in [(0., 1.), (9., 0.5), (-9., 0.34)] {
            let wide = Canvas::new(12, 12, 1.);
            wide.image(img, -0.5, -0.5 + k * 0.1, 13., 13.);
            let st = c.save(0., 0., 1.);
            c.image(&wide, -80. + k, -130. + k, 540., 440.);
            c.restore(st);
            if o < 0.4 {
                break;
            }
        }
        c.rect(-1., -1., 382., 182., 0., 0x66101018);
    }
    for i in 0..4 {
        let q = i as f32;
        let x = 96. + 70. * (s * 0.4 + q * 1.6).sin();
        let y = 90. + 46. * (s * 0.5 + q * 2.3).cos();
        let col = mix(
            base,
            [0xffff8fb0, 0xff7fb4ff, 0xffffd18a, 0xffb48cff][i],
            0.5,
        );
        c.glow(x, y, 92., fade(col, 0.42));
    }
    let beat = if live { (s * 2.2).sin() * 1.4 } else { 0. };
    for i in 0..3 {
        let p = ((s * 0.22) + i as f32 / 3.).fract();
        if live {
            let r = 66. + 46. * p;
            c.arc(
                96.,
                88.,
                r,
                0.,
                360.,
                1.2,
                fade(0xffffffff, 0.28 * (1. - p)),
            );
        }
    }
    let side = 112. + beat;
    c.shadow(
        96. - side / 2.,
        88. - side / 2. + 6.,
        side,
        side,
        15.,
        22.,
        0.5,
    );
    sleeve(c, a, 96. - side / 2., 88. - side / 2., side);
}
/// Colored bars dance around the cover while music plays.
fn spectrum(c: &mut Canvas, a: &Art, base: u32, s: f32, live: bool) {
    let (x, y) = (98., 90.);
    c.glow(x, y, 92., fade(base, 0.5));
    let n = 56;
    for i in 0..n {
        let k = i as f32 / n as f32;
        let turn = k * std::f32::consts::TAU;
        let mirror = (k * 2. - 1.).abs();
        let v = if live {
            let low = (s * 5.1 + mirror * 3.).sin().abs() * (1. - mirror);
            let mid = (s * 7.7 + mirror * 11.).sin().abs() * 0.7;
            let high = (s * 11.3 + i as f32 * 1.9).sin().abs() * 0.5 * mirror;
            (low + mid + high) / 1.5
        } else {
            0.16 + 0.08 * (s * 1.3 + k * 12.).sin()
        };
        let (p, q) = turn.sin_cos();
        let (r0, r1) = (49., 52. + 24. * v);
        let col = mix(
            mix(base, 0xffffffff, 0.45),
            [0xffff7aa8, 0xff7fb4ff][i % 2],
            mirror * 0.8,
        );
        c.line(x + p * r0, y - q * r0, x + p * r1, y - q * r1, 2.8, col);
    }
    if let Some(img) = &a.label {
        let st = c.spin(x, y, (s * if live { 14. } else { 0. }) % 360.);
        c.image(img, -43., -43., 86., 86.);
        c.restore(st);
    } else {
        c.blend(
            x - 43.,
            y - 43.,
            86.,
            86.,
            43.,
            60.,
            &[(0., 0xffffa266), (0.5, 0xffe4617a), (1., 0xff5d3b8c)],
        );
        c.center("\u{E8D6}", x, y, 70., 30., 3, 0xe0ffffff);
    }
}
/// The square: the cover, what plays, and three buttons.
pub fn small(c: &mut Canvas, accent: Option<u32>, secs: f64, ms: i64) {
    let track = track();
    let live = track.as_ref().is_some_and(|t| t.playing);
    art(&track, |a| {
        let base = accent.unwrap_or(a.tint);
        let wash = [
            (0., mix(base, 0xff14121f, 0.3)),
            (1., mix(base, 0xff0b0a14, 0.78)),
        ];
        c.blend(0., 0., 180., 180., 0., 60., &wash);
        c.glow(140., 30., 100., fade(mix(base, 0xffffffff, 0.25), 0.3));
        c.shadow(16., 19., 72., 72., 10., 12., 0.4);
        sleeve(c, a, 16., 16., 72.);
    });
    // Bars beside the cover dance while something plays.
    for i in 0..7 {
        let q = i as f32;
        let v = if live {
            let s = secs as f32;
            8. + 40. * ((s * (3.1 + q * 0.37) + q * 1.9).sin() * (s * 1.7 + q).cos()).abs()
        } else {
            6.
        };
        let x = 106. + q * 8.8;
        c.rect(
            x,
            78. - v,
            4.6,
            v,
            2.3,
            if live { 0xc0ffffff } else { 0x50ffffff },
        );
    }
    let (title, artist) = match &track {
        Some(t) => (t.title.as_str(), t.artist.as_str()),
        None => ("Nothing playing", "Start music in any app"),
    };
    c.label(title, 16., 105., 156., 14., 1, WHITE);
    c.label(artist, 16., 122., 156., 11.5, 0, 0xc8ffffff);
    if let Some(t) = track.as_ref().filter(|t| t.length > 1.) {
        let k = (t.now(ms) / t.length).clamp(0., 1.) as f32;
        c.rect(106., 86., 57.5, 3., 1.5, 0x38ffffff);
        c.rect(106., 86., (57.5 * k).max(3.), 3., 1.5, WHITE);
    }
    c.icon("\u{E892}", 48., 151., 15., 0xe0ffffff);
    c.icon("\u{E893}", 132., 151., 15., 0xe0ffffff);
    c.dot(90., 151., 17., WHITE);
    let (icon, x) = if live {
        ("\u{F8AE}", 90.)
    } else {
        ("\u{F5B0}", 91.)
    };
    c.center(icon, x, 151., 34., 14.5, 3, 0xff1b1830);
}
pub fn paint(c: &mut Canvas, style: u8, accent: Option<u32>, secs: f64, ms: i64) {
    let track = track();
    let live = track.as_ref().is_some_and(|t| t.playing);
    let t = if live { secs } else { 0. };
    art(&track, |a| {
        let base = accent.unwrap_or(a.tint);
        c.blend(
            0.,
            0.,
            380.,
            180.,
            0.,
            25.,
            &[
                (0., mix(base, 0xff14121f, 0.35)),
                (1., mix(base, 0xff0b0a14, 0.78)),
            ],
        );
        for i in 0..3 {
            let q = i as f32 * 2.1;
            let x = 250. + 110. * ((t * 0.23) as f32 + q).sin();
            let y = 70. + 60. * ((t * 0.31) as f32 + q * 1.7).cos();
            c.glow(x, y, 95., fade(mix(base, 0xffffffff, 0.25 * i as f32), 0.3));
        }
        match style % 4 {
            1 => cassette(c, a, base, &track, t, ms),
            2 => aura(c, a, base, secs as f32, live),
            3 => spectrum(c, a, base, secs as f32, live),
            _ => vinyl(c, a, t),
        }
    });
    let (title, artist) = match &track {
        Some(t) => (t.title.as_str(), t.artist.as_str()),
        None => ("Nothing playing", "Start music in any app"),
    };
    c.label(title, 210., 46., 162., 17., 1, WHITE);
    c.label(artist, 210., 68., 160., 13., 0, 0xc8ffffff);
    if let Some(t) = track.as_ref().filter(|t| t.length > 1.) {
        let at = t.now(ms);
        let k = (at / t.length) as f32;
        c.rect(210., 92., 150., 4., 2., 0x38ffffff);
        c.rect(210., 92., (150. * k).max(4.), 4., 2., WHITE);
        c.dot(210. + 150. * k, 94., 4., WHITE);
        c.label(&stamp_time(at), 210., 107., 60., 10.5, 0, 0xb0ffffff);
        c.text(
            &stamp_time(t.length),
            300.,
            107.,
            60.,
            10.5,
            0,
            0xb0ffffff,
            2,
        );
    } else {
        // Idle bars breathe softly where the progress would be.
        for i in 0..25 {
            let q = i as f32;
            let v = 3.
                + 9. * ((secs * 2.1) as f32 + q * 0.55).sin().abs()
                    * (0.4 + 0.6 * (q * 0.9).sin().abs());
            c.rect(210. + q * 6., 96. - v / 2., 3., v, 1.5, 0x60ffffff);
        }
    }
    c.icon("\u{E892}", 240., 136., 17., 0xe0ffffff);
    c.icon("\u{E893}", 330., 136., 17., 0xe0ffffff);
    c.dot(285., 136., 20., WHITE);
    c.center(
        if live { "\u{F8AE}" } else { "\u{F5B0}" },
        if live { 285. } else { 286. },
        136.,
        40.,
        17.,
        3,
        0xff1b1830,
    );
}
/// Transport buttons, with the rest of the card toggling playback.
pub fn click(x: f32, small: bool) {
    let (back, next) = if small {
        (0.0..68., 112.)
    } else {
        (208.0..262., 308.)
    };
    order(if back.contains(&x) {
        2
    } else if x >= next {
        1
    } else {
        0
    });
}
