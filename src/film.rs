//! Films and pictures for the README and for posts, painted by the app itself. Needs ffmpeg:
//! `cargo test --release film -- --ignored`. Everything lands in `target/film`.
use super::{report, tile};
use crate::{calendar, draw::*, gallery, media, model::*, sky, widgets, wizard, App};
use chrono::{DateTime, Duration, Local, TimeZone};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const DIR: &str = "target/film";
const FPS: i64 = 20;
const DUSK: [(f32, u32); 3] = [(0., 0xff3a2a63), (0.6, 0xffb5516a), (1., 0xfff09a5e)];

fn day(minute: f32) -> DateTime<Local> {
    let m = minute.clamp(0., 1439.) as u32;
    Local
        .with_ymd_and_hms(2026, 10, 14, m / 60, m % 60, 0)
        .unwrap()
}
/// Paint `secs` seconds of `w` by `h` at twice a sensible size and hand them to ffmpeg.
fn record(
    name: &str,
    (w, h): (f32, f32),
    s: f32,
    secs: f32,
    mut paint: impl FnMut(&mut Canvas, f32),
) {
    std::fs::create_dir_all(DIR).unwrap();
    // Video wants even sides.
    let (pw, ph) = ((w * s) as i32 / 2 * 2, (h * s) as i32 / 2 * 2);
    let mut to = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt"])
        .args(["bgra", "-s", &format!("{pw}x{ph}"), "-r", &FPS.to_string()])
        .args(["-i", "-", "-c:v", "libx264", "-crf", "14", "-preset"])
        .args(["medium", "-pix_fmt", "yuv420p", "-movflags", "+faststart"])
        .arg(format!("{DIR}/{name}.mp4"))
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg");
    let mut pipe = to.stdin.take().unwrap();
    for i in 0..(secs * FPS as f32) as i64 {
        let mut c = Canvas::new(pw, ph, s);
        c.dark = false;
        paint(&mut c, i as f32 / FPS as f32);
        pipe.write_all(c.raw()).unwrap();
    }
    drop(pipe);
    assert!(to.wait().unwrap().success());
}
fn put(c: &Canvas, card: &Canvas, x: f32, y: f32, opacity: f32) {
    let ((ox, oy), z) = (c.origin(), c.zoom());
    let at = |v: f32, o: f32| (o + v * z).round() as i32;
    c.over(card, at(x, ox), at(y, oy), opacity);
}
/// A card with its shadow, `k` times its size on the desktop.
fn place(c: &Canvas, t: &Tile, now: &DateTime<Local>, x: f32, y: f32, k: f32) {
    let (w, h) = (t.spec.wide() * k, t.spec.high() * k);
    c.shadow(x, y + 6. * k, w, h, 38. * k, 22. * k, 0.34);
    let card = widgets::card(t, c.zoom() * k, now);
    put(c, &card, x, y, 1.);
}
fn cover() {
    let c = Canvas::new(400, 400, 2.);
    c.blend(-1., -1., 202., 202., 0., 70., &DUSK);
    c.dot(138., 72., 24., 0xfffff0c8);
    let hill = |y: f32, a: f32| -> Vec<(f32, f32)> {
        let wave = |i: i32| y + a * (i as f32 * 0.35 + y).sin();
        let top = (0..=20).map(|i| (i as f32 * 10., wave(i)));
        top.chain([(200., 201.), (0., 201.)]).collect()
    };
    c.poly(&hill(128., 13.), 0xffd9785f);
    c.poly(&hill(156., 10.), 0xff8a3f5c);
    c.png("target/film/cover.png");
    let data = std::fs::read("target/film/cover.png").unwrap();
    let at = day(400.).timestamp_millis();
    media::pretend("Golden Hour", "The Dunes", data, at);
}
fn one(k: Kind, form: Form, now: &DateTime<Local>) -> Tile {
    let mut t = tile(k, now);
    t.spec = t.spec.clone().shaped(form);
    t
}
fn brand(c: &mut Canvas, x: f32, y: f32, k: f32) {
    gallery::mark(c, x, y, 46. * k);
    c.cast(
        "Dunes",
        x + 58. * k,
        y + 23. * k,
        300. * k,
        27. * k,
        1,
        WHITE,
        0,
    );
}
/// What stands where on the desktop: kind, rectangle, column and row.
type Desk = [(Kind, bool, u8, u8)];
const WIDE: [(Kind, bool, u8, u8); 6] = [
    (Kind::Weather, true, 0, 0),
    (Kind::Clock, false, 2, 0),
    (Kind::Orbit, true, 3, 0),
    (Kind::Calendar, false, 0, 1),
    (Kind::Aquarium, true, 1, 1),
    (Kind::Music, true, 3, 1),
];
const TALL: [(Kind, bool, u8, u8); 12] = [
    (Kind::Weather, true, 0, 0),
    (Kind::Clock, false, 2, 0),
    (Kind::Orbit, true, 3, 0),
    (Kind::Calendar, true, 0, 1),
    (Kind::Aquarium, true, 2, 1),
    (Kind::CpuDog, false, 4, 1),
    (Kind::Music, true, 0, 2),
    (Kind::Moon, false, 2, 2),
    (Kind::Flip, true, 3, 2),
    (Kind::Lava, false, 0, 3),
    (Kind::Forecast, true, 1, 3),
    (Kind::Meeting, true, 3, 3),
];
/// One frame of a desktop from morning to night.
fn desk(c: &mut Canvas, (w, h): (f32, f32), all: &Desk, top: f32, t: f32, minute: f32) {
    let now = day(minute) + Duration::milliseconds((t * 1000.) as i64);
    let secs = 120. + t as f64;
    sky::PACE.set(Some(secs));
    media::retime(now.timestamp_millis() - (t * 1000.) as i64);
    let mut s = sky::Sky::at(minute, 372., 1110.);
    (s.secs, s.cloud) = (secs, 0.25);
    c.clip_box(0., 0., w, h);
    sky::dunes(c, w, h, &s, true);
    let x = (w - 980.) / 2.;
    for (k, wide, col, row) in all {
        let form = [Form::Square, Form::Rectangle][*wide as usize];
        let mut t = one(*k, form, &now);
        if k.outdoors() {
            t.forecast = report(&now, 1, 22.);
        }
        place(
            c,
            &t,
            &now,
            x + *col as f32 * 200.,
            top + *row as f32 * 200.,
            1.,
        );
    }
    sky::PACE.set(None);
}
fn hour(t: f32) -> f32 {
    400. + 930. * smooth(0.3, 8.2, t)
}
fn title(c: &mut Canvas, w: f32, y: f32, text: &str, size: f32) {
    c.cast(text, 20., y, w - 40., size, 1, WHITE, 1);
}
fn arrow(c: &Canvas, x: f32, y: f32, press: f32) {
    if press > 0. {
        c.dot(
            x,
            y,
            8. + 22. * (1. - press),
            fade(0xffffffff, 0.45 * press),
        );
    }
    let k = 1.5;
    let shape = [(0., 0.), (0., 17.), (4., 13.4), (6.8, 19.6), (9.6, 18.4)];
    let rest = [(6.9, 12.4), (12.2, 12.2)];
    let all = shape.iter().chain(&rest);
    let pts: Vec<_> = all.map(|p| (x + p.0 * k, y + p.1 * k)).collect();
    let under: Vec<_> = pts.iter().map(|p| (p.0 + 1.5, p.1 + 2.5)).collect();
    c.poly(&under, 0x40000000);
    c.poly(&pts, 0xff16182a);
    let mut line = pts.clone();
    line.push(pts[0]);
    c.stroke(&line, 1.8, 0xfffefefe, false);
}
#[test]
#[ignore = "writes target/film and needs ffmpeg"]
fn film() {
    let token = startup();
    std::fs::create_dir_all(DIR).unwrap();
    cover();
    // A day on the desktop.
    let size = (1200., 600.);
    record("desktop", size, 1.6, 9., |c, t| {
        desk(c, size, &WIDE, 140., t, hour(t));
        brand(c, 110., 56., 1.);
        c.cast(
            "Widgets that live on your desktop",
            590.,
            79.,
            500.,
            19.,
            0,
            WHITE,
            2,
        );
    });
    let size = (1080., 1080.);
    record("desktop-square", size, 1., 9., |c, t| {
        desk(c, size, &TALL, 226., t, hour(t));
        brand(c, 50., 66., 1.5);
        c.cast("Free and open source", 530., 88., 500., 25., 1, WHITE, 2);
        c.cast("for Windows 11", 530., 122., 500., 22., 0, WHITE, 2);
    });
    // Square and rectangle.
    let show = [
        (Kind::Orbit, "Solar system"),
        (Kind::Calendar, "Calendar"),
        (Kind::Music, "Music"),
        (Kind::Moon, "Moon"),
        (Kind::Clock, "Clock"),
        (Kind::Weather, "Weather"),
    ];
    let size = (1200., 675.);
    let each = 2.4;
    record("shapes", size, 1.6, each * show.len() as f32, |c, t| {
        c.blend(-1., -1., size.0 + 2., size.1 + 2., 0., 70., &DUSK);
        c.glow(600., 360., 480., 0x40ffd9a8);
        let i = (t / each) as usize % show.len();
        let age = t - i as f32 * each;
        let now = day(608.) + Duration::milliseconds((t * 1000.) as i64);
        let k = smooth(0.55, 1.05, age) * (1. - smooth(each - 0.32, each, age));
        let show_at = smooth(0., 0.22, age) * (1. - smooth(each - 0.12, each, age));
        let z = 1.95;
        let (w, h) = ((180. + 200. * k) * z, 180. * z);
        let (x, y) = ((size.0 - w) / 2., 170.);
        let s = c.zoom();
        let sheet = Canvas::new((w * s) as i32, (h * s) as i32, s);
        let big = widgets::card(&one(show[i].0, Form::Rectangle, &now), s * z, &now);
        let small = widgets::card(&one(show[i].0, Form::Square, &now), s * z, &now);
        sheet.over(&big, 0, 0, 1.);
        sheet.over(&small, 0, 0, 1. - smooth(0., 0.45, k));
        sheet.round_off(w, h, 38. * z);
        c.shadow(x, y + 14., w, h, 38. * z, 34., 0.4 * show_at);
        put(c, &sheet, x, y, show_at);
        title(c, size.0, 84., "Give it room, and it tells you more", 37.);
        c.cast(
            show[i].1,
            100.,
            592.,
            1000.,
            24.,
            1,
            fade(WHITE, show_at),
            1,
        );
    });
    // The calendar, with somebody clicking.
    let z = 2.1;
    let mut t0 = one(Kind::Calendar, Form::Rectangle, &day(608.));
    // Seconds, then where on the card.
    let steps = [
        (1.2, 129., 25.),
        (1.9, 129., 25.),
        (3.0, 60., 25.),
        (4.0, 90., 63.),
        (5.1, 112., 112.),
        (6.4, 364., 25.),
        (7.8, 147., 25.),
    ];
    let mut done = 0;
    record("calendar", size, 1.6, 9.2, |c, t| {
        let now = day(608.) + Duration::milliseconds((t * 1000.) as i64);
        while done < steps.len() && t >= steps[done].0 {
            t0.transition = now.timestamp_millis();
            calendar::click(&mut t0, steps[done].1, steps[done].2, &now);
            t0.transition = now.timestamp_millis();
            done += 1;
        }
        let dark = t0.spec.dark(false);
        let sky: [(f32, u32); 2] = if dark {
            [(0., 0xff0d0f1a), (1., 0xff2a2450)]
        } else {
            [(0., 0xffe9edfb), (1., 0xffffdfc8)]
        };
        c.blend(-1., -1., size.0 + 2., size.1 + 2., 0., 60., &sky);
        let ink = if dark { WHITE } else { INK };
        c.center("A calendar worth looking at", 600., 80., 1100., 37., 1, ink);
        let (x, y) = ((size.0 - 380. * z) / 2., 158.);
        place(c, &t0, &now, x, y, z);
        let start = (0., 250., 150.);
        let i = steps.iter().position(|s| s.0 > t);
        let to = i.map_or(steps[steps.len() - 1], |i| steps[i]);
        let from = match i {
            Some(0) => start,
            Some(i) => steps[i - 1],
            None => to,
        };
        let k = smooth((to.0 - 0.75f32).max(from.0), to.0 - 0.1, t);
        let spot = |a: f32, b: f32| a + (b - a) * k;
        let last = steps
            .iter()
            .rev()
            .find(|s| s.0 <= t)
            .map_or(9., |s| t - s.0);
        arrow(
            c,
            x + spot(from.1, to.1) * z,
            y + spot(from.2, to.2) * z,
            (1. - last / 0.45).max(0.),
        );
    });
    // Dinner in the aquarium.
    let mut fish = one(Kind::Aquarium, Form::Rectangle, &day(608.));
    let mut fed = false;
    record("aquarium", size, 1.6, 7., |c, t| {
        let now = day(608.) + Duration::milliseconds((t * 1000.) as i64);
        c.blend(
            -1.,
            -1.,
            1202.,
            677.,
            0.,
            80.,
            &[(0., 0xff0b3a5c), (1., 0xff0a1c38)],
        );
        c.glow(600., 320., 560., 0x3040b8e8);
        let z = 2.3;
        let (x, y) = ((size.0 - 380. * z) / 2., 148.);
        if t > 1.3 && !fed {
            fed = true;
            App::activate(&mut fish, 357., 24.);
            fish.transition = now.timestamp_millis();
        }
        place(c, &fish, &now, x, y, z);
        title(c, size.0, 78., "Tap the tin. Everyone is hungry.", 37.);
        let k = smooth(0.4, 1.2, t);
        let (a, b) = (x + (250. + 107. * k) * z, y + (120. - 96. * k) * z);
        arrow(
            c,
            a,
            b,
            if fed {
                (1. - (t - 1.3) / 0.5).max(0.)
            } else {
                0.
            },
        );
    });
    // The installer.
    let size = (980., 620.);
    let mut reel = wizard::Reel::new(1.6);
    record(
        "installer",
        size,
        1.6,
        2.4 * wizard::Reel::PAGES as f32,
        |c, t| {
            let i = ((t / 2.4) as usize).min(wizard::Reel::PAGES - 1);
            let age = t - i as f32 * 2.4;
            let dark = i == 1 && age > 1.3;
            c.over(&reel.frame(i, (age * 1000.) as i64, dark), 0, 0, 1.);
        },
    );
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
fn still(name: &str, (w, h): (f32, f32), s: f32, paint: impl FnOnce(&mut Canvas)) {
    let mut c = Canvas::new((w * s).round() as i32, (h * s).round() as i32, s);
    c.dark = false;
    paint(&mut c);
    c.png(&format!("{DIR}/{name}.png"));
}
/// A wide picture with the landscape, the name and one line.
fn banner(name: &str, (w, h): (f32, f32), minute: f32, big: f32, x: f32, line: &str) {
    still(name, (w, h), 1., |c| {
        let mut s = sky::Sky::at(minute, 372., 1110.);
        (s.secs, s.cloud) = (130., 0.25);
        sky::dunes(c, w, h, &s, true);
        let y = h * 0.4;
        gallery::mark(c, x, y - big * 0.62, big * 1.24);
        c.cast("Dunes", x + big * 1.55, y, w, big, 1, WHITE, 0);
        c.cast(line, x, y + big * 1.2, w - x, big * 0.4, 0, WHITE, 0);
    });
}
/// Pictures for profiles, link previews and a carousel.
#[test]
#[ignore = "writes target/film"]
fn film_stills() {
    let token = startup();
    std::fs::create_dir_all(DIR).unwrap();
    cover();
    let line = "Live widgets for Windows 11. Free and open source.";
    // X shows the avatar over the lower left corner, LinkedIn as well.
    banner("banner-x", (1500., 500.), 1066., 72., 520., line);
    banner(
        "banner-linkedin-profile",
        (1584., 396.),
        1066.,
        64.,
        620.,
        line,
    );
    banner(
        "banner-linkedin-page",
        (1128., 191.),
        1066.,
        38.,
        400.,
        line,
    );
    still("avatar", (800., 800.), 1., |c| {
        c.blend(-1., -1., 802., 802., 0., 70., &DUSK);
        gallery::mark(c, 150., 150., 500.);
    });
    still("preview", (1280., 640.), 1., |c| {
        desk(c, (1280., 640.), &WIDE, 172., 3., 1040.);
        brand(c, 150., 72., 1.4);
        c.cast(
            "Free and open source, for Windows 11",
            630.,
            104.,
            500.,
            21.,
            1,
            WHITE,
            2,
        );
    });
    let now = day(1040.);
    let size = (1080., 1350.);
    let slide = |n: usize, head: [&str; 2], text: &str, art: &dyn Fn(&mut Canvas)| {
        still(&format!("slide-{n}"), size, 1., |c| {
            c.blend(-1., -1., 1082., 1352., 0., 75., &DUSK);
            c.glow(540., 800., 620., 0x30ffd9a8);
            brand(c, 72., 66., 1.1);
            c.cast(head[0], 70., 208., 940., 66., 1, WHITE, 0);
            c.cast(head[1], 70., 286., 940., 66., 1, WHITE, 0);
            for (i, l) in widgets::wrap(c, text, 920., 29., 0).iter().enumerate() {
                c.cast(l, 72., 372. + 42. * i as f32, 960., 29., 0, WHITE, 0);
            }
            art(c);
        });
    };
    let tile = |k: Kind, wide: bool| one(k, [Form::Square, Form::Rectangle][wide as usize], &now);
    still("slide-1", size, 1., |c| {
        desk(c, size, &TALL, 480., 3., 1066.);
        brand(c, 52., 66., 1.1);
        c.cast("Your desktop,", 50., 210., 980., 84., 1, WHITE, 0);
        c.cast("alive.", 50., 306., 980., 84., 1, WHITE, 0);
        c.cast(
            "48 free widgets for Windows 11",
            54.,
            396.,
            980.,
            31.,
            0,
            WHITE,
            0,
        );
    });
    let text =
        "Every widget comes as a square and as a rectangle. The bigger one adds the details.";
    slide(2, ["Two sizes.", "Two depths."], text, &|c| {
        place(c, &tile(Kind::Orbit, false), &now, 72., 520., 1.65);
        place(c, &tile(Kind::Moon, false), &now, 420., 520., 1.65);
        place(c, &tile(Kind::Orbit, true), &now, 72., 872., 2.2);
    });
    let text = "Click through months and years. Today always wears the red circle.";
    slide(3, ["A calendar you", "want to look at."], text, &|c| {
        let mut t = tile(Kind::Calendar, true);
        place(c, &t, &now, 93., 500., 2.35);
        t.spec.theme = Theme::Dark;
        (t.spec, t.file) = (t.spec.clone().shaped(Form::Square), "sample".into());
        place(c, &t, &now, 93., 965., 1.85);
        t.spec.theme = Theme::Light;
        place(c, &t, &now, 653., 965., 1.85);
    });
    let text = "Mail, meetings and Teams chats. You sign in with your own browser, and the keys stay encrypted on your PC.";
    slide(4, ["Your day,", "at a glance."], text, &|c| {
        place(c, &tile(Kind::Meeting, true), &now, 93., 520., 2.35);
        place(c, &tile(Kind::Mail, true), &now, 93., 970., 1.12);
        place(c, &tile(Kind::Chats, true), &now, 552., 970., 1.12);
    });
    let text = "Feed the fish. Watch the moon. Follow the planets, right where they are today.";
    slide(5, ["And a little", "joy."], text, &|c| {
        place(c, &tile(Kind::Aquarium, true), &now, 93., 500., 2.35);
        place(c, &tile(Kind::CpuDog, false), &now, 93., 962., 1.6);
        place(c, &tile(Kind::Lava, false), &now, 396., 962., 1.6);
        place(c, &tile(Kind::Breathe, false), &now, 699., 962., 1.6);
    });
    let text = "No ads, no tracking, MIT licensed. Built by one person. Link in the post.";
    slide(6, ["Free. Open source.", "Yours."], text, &|c| {
        let mut reel = wizard::Reel::new(0.955);
        let page = reel.frame(1, 5000, false);
        c.shadow(72., 560., 936., 592., 6., 40., 0.45);
        put(c, &page, 72., 550., 1.);
    });
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
