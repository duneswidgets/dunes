//! Paints every screen to `target/shots` for a visual check. Run with
//! `cargo test shots`.
use crate::{draw::*, gallery::*, model::*, stage, vitals, weather, widgets};
use chrono::{DateTime, Datelike, Local, TimeZone};

#[path = "film.rs"]
mod film;

fn at(h: u32, m: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 10, 14, h, m, 23).unwrap()
}
fn report(now: &DateTime<Local>, code: u64, wind: f64) -> weather::Report {
    weather::Report {
        updated: now.timestamp(),
        city: "Lisbon".into(),
        temp: 21.4,
        feels: 20.,
        wind,
        humidity: 62.,
        aqi: Some(42.),
        code,
        offset: now.offset().local_minus_utc() as i64,
        rise: 372.,
        set: 1098.,
        cloud: if code < 2 { 12. } else { 60. },
        dir: 290.,
        gust: wind * 1.6,
        high: 24.,
        low: 14.,
        hours: (0..30)
            .map(|i| weather::Hour {
                at: now.timestamp() / 3600 * 3600 + i * 3600,
                temp: 19. + 5. * (i as f64 / 4.).cos(),
                code: [0, 1, 2, 3, 61, 80][(i as usize / 2) % 6],
                rain: (i * 7 % 60) as f64,
            })
            .collect(),
        ..Default::default()
    }
}
fn tile(k: Kind, now: &DateTime<Local>) -> Tile {
    let mut t = crate::sample(k);
    if k.outdoors() {
        t.forecast = report(now, 1, 22.);
    }
    t.load = 46.;
    if k == Kind::Stocks {
        let ts = now.timestamp();
        t.quote = crate::market::Quote::sample("^NSEI", "NIFTY 50", "INR", 26184.35, 0.84, ts);
        t.quotes.insert(
            "AAPL".into(),
            crate::market::Quote::sample("AAPL", "Apple Inc.", "USD", 278.4, -1.2, ts),
        );
    }
    match k {
        Kind::Water => t.anchor = Some(now.date_naive().to_epoch_days() as i64),
        Kind::Timer => t.anchor = Some(now.timestamp() + 830),
        Kind::Stopwatch => t.anchor = Some(now.timestamp() - 95),
        k if crate::more::mine(k) => crate::more::sample(&mut t, now),
        _ => (),
    }
    t
}
fn sheet(name: &str, cols: usize, s: f32, tiles: &[(Tile, DateTime<Local>)]) {
    let kinds = tiles
        .iter()
        .enumerate()
        .map(|(i, (t, _))| (i, t.spec.shape()));
    let slots = pack(kinds, cols, 200.);
    let h = slots.iter().map(|s| s.y + s.height + 20.);
    let h = (h.fold(0., f32::max) / 200.).round() as usize;
    let mut c = Canvas::new(
        ((cols * 200 + 20) as f32 * s) as i32,
        ((h * 200 + 20) as f32 * s) as i32,
        s,
    );
    let (w, high) = (cols as f32 * 200. + 20., h as f32 * 200. + 20.);
    c.rect(
        0.,
        0.,
        w,
        high,
        0.,
        if NIGHT.get() { 0xff141824 } else { 0xffdfe6f0 },
    );
    for (i, (t, now)) in tiles.iter().enumerate() {
        let k = widgets::card(t, s, now);
        c.over(
            &k,
            ((slots[i].x + 20.) * s) as i32,
            ((slots[i].y + 20.) * s) as i32,
            1.,
        );
    }
    let _ = &mut c;
    c.png(&format!("target/shots/{name}.png"));
}
fn compose(name: &str, page: &Page, l: &Layout, now: &DateTime<Local>) {
    let s = 1.;
    let mut c = Canvas::new(WIDTH, HEIGHT, s);
    chrome(&mut c, page, l, None);
    if let Some(e) = &page.editor {
        let (cx, cy, zoom) = preview_spot(e);
        let card = widgets::card(&e.preview, zoom, now);
        c.over(
            &card,
            (cx + SHEET.0) as i32 - card.width / 2,
            (cy + SHEET.1) as i32 - card.height / 2,
            1.,
        );
    } else {
        if banner(page) {
            c.over(&hero(page.tab, l, now, s), LEFT as i32, TOP as i32 + 2, 1.);
        }
        for (n, slot) in list(page, l).iter().enumerate() {
            let t = if page.tab == 0 && slot.id < ALL.len() {
                let mut t = tile(ALL[slot.id], now);
                t.spec.world = page.world;
                t
            } else if page.tab == 0 {
                Tile::new(l.installed[slot.id - ALL.len()].clone(), false)
            } else {
                let mut t = tile(l.tiles[slot.id].kind(), now);
                t.panel = l.tiles[slot.id].panel;
                t
            };
            let hot = n == 2;
            let label = if t.kind() == Kind::Community {
                t.spec.title.as_str()
            } else {
                t.kind().name()
            };
            let sprite = stage::Sprite {
                under: Some((
                    0,
                    under((slot.width, slot.height), label, page.tab == 0, hot, s),
                )),
                card: Some((0, widgets::card(&t, s, now))),
                lift: hot as u8 as f32,
            };
            sprite.draw(&c, LEFT + slot.x, TOP + slot.y + 4., s, 1.);
        }
        if !page.status.is_empty() {
            let t = toast(&page.status, s);
            c.over(&t, (LEFT + 490.) as i32 - t.width / 2, HEIGHT - 84, 1.);
        }
    }
    c.png(&format!("target/shots/{name}.png"));
}
#[test]
fn shots() {
    let token = startup();
    std::fs::create_dir_all("target/shots").unwrap();
    let mut v = vitals::Vitals::default();
    v.cpu = 46.;
    v.ram = 61.;
    v.ram_used = 9.7;
    v.ram_total = 15.8;
    v.battery = Some(68.);
    v.left = Some(11000);
    v.down = 3.2e6;
    v.up = 2.4e5;
    for i in 0..vitals::SPAN {
        let x = i as f32;
        v.cpu_log
            .push_back(40. + 22. * (x / 5.).sin() + 12. * (x / 2.3).cos());
        v.ram_log.push_back(58. + 4. * (x / 9.).sin());
        v.down_log.push_back(2e6 + 1.6e6 * (x / 6.).sin());
        v.up_log.push_back(2e5 + 1.6e5 * (x / 4.).cos());
    }
    vitals::set(v);
    {
        let now = at(17, 52);
        for (name, night) in [("light", false), ("dark", true)] {
            NIGHT.set(night);
            let now = if night { at(21, 40) } else { now };
            let all: Vec<_> = ALL.iter().map(|k| (tile(*k, &now), now)).collect();
            for (i, part) in all.chunks(14).enumerate() {
                sheet(&format!("all-{name}-{i}"), 6, 1.25, part);
            }
            let mut l = Layout::default();
            compose(&format!("gallery-{name}"), &Page::default(), &l, &now);
            compose(
                &format!("group-{name}"),
                &Page {
                    group: 2,
                    status: "Moon added to your desktop".into(),
                    ..Default::default()
                },
                &l,
                &now,
            );
            compose(
                &format!("people-{name}"),
                &Page {
                    group: 8,
                    ..Default::default()
                },
                &l,
                &now,
            );
            compose(
                &format!("empty-{name}"),
                &Page {
                    tab: 1,
                    ..Default::default()
                },
                &l,
                &now,
            );
            for k in [
                Kind::Weather,
                Kind::Clock,
                Kind::Moon,
                Kind::Music,
                Kind::Battery,
                Kind::Aquarium,
                Kind::Reminders,
                Kind::Mail,
                Kind::Agenda,
            ] {
                l.tiles.push(tile(k, &now));
            }
            compose(
                &format!("mine-{name}"),
                &Page {
                    tab: 1,
                    ..Default::default()
                },
                &l,
                &now,
            );
            for (n, (k, look)) in [
                (Kind::Clock, true),
                (Kind::Weather, false),
                (Kind::Lava, true),
                (Kind::Forecast, true),
                (Kind::Mail, false),
            ]
            .into_iter()
            .enumerate()
            {
                let t = tile(k, &now);
                let e = Editor {
                    preview: t.clone(),
                    look,
                    panel: false,
                    scale: 1.,
                    index: None,
                    spec: t.spec,
                    provider: 0,
                    busy: false,
                    form: true,
                };
                compose(
                    &format!("editor-{name}-{n}"),
                    &Page {
                        editor: Some(e),
                        ..Default::default()
                    },
                    &l,
                    &now,
                );
            }
            for world in &Realm::ALL[1..] {
                let page = Page {
                    world: *world,
                    ..Default::default()
                };
                let w = Realm::NAMES[*world as usize].to_lowercase();
                compose(&format!("gallery-{w}-{name}"), &page, &l, &now);
            }
            let p = pane(&l, (1500., 800.));
            let mut c = Canvas::new((p.w * 1.25) as i32, (p.h * 1.25) as i32, 1.25);
            crate::gallery::sheet(&mut c, &l, &p, &now, None);
            for slot in &p.slots {
                let t = &l.tiles[slot.id];
                let sprite = stage::Sprite {
                    under: Some((0, stage::shadow(slot.width, slot.height, 0., 1.25, 1.5))),
                    card: Some((0, widgets::card(t, 1.25, &now))),
                    lift: 0.,
                };
                sprite.draw(&c, PAD + slot.x, HEAD + slot.y, 1.25, 1.);
            }
            // A desk with a picture, a bright window and some text behind the pane.
            let at = windows_sys::Win32::Foundation::RECT {
                right: c.width,
                bottom: c.height,
                ..Default::default()
            };
            let (dw, dh) = (p.w * 1.25, p.h * 1.25);
            let desk = Canvas::new(c.width / 4, c.height / 4, 0.25);
            let mut dusk = crate::sky::Sky::local(&now);
            dusk.secs = 90.;
            crate::sky::dunes(&desk, dw, dh, &dusk, false);
            desk.rect(dw * 0.3, dh * 0.42, dw * 0.9, dh * 0.4, 0., 0xfff4f5f8);
            desk.rect(dw * 0.3, dh * 0.42, dw * 0.9, 46., 0., 0xff2f6fe0);
            for i in 0..9 {
                let w = 200. + 37. * (i * 5 % 7) as f32;
                desk.rect(dw * 0.35, dh * 0.5 + i as f32 * 34., w, 12., 0., 0xff30343c);
            }
            desk.dot(dw * 0.12, dh * 0.3, 70., 0xffe0366a);
            let back = crate::glass::Behind::of(desk, at).frost(at, 1.25, night);
            back.over(&c, 0, 0, 1.);
            back.png(&format!("target/shots/pane-{name}.png"));
        }
        NIGHT.set(false);
        let mut sky = vec![];
        for (h, m) in [
            (5, 50),
            (6, 20),
            (12, 0),
            (17, 30),
            (18, 10),
            (18, 45),
            (23, 0),
        ] {
            let now = at(h, m);
            let mut w = tile(Kind::Weather, &now);
            w.forecast = report(&now, 1, 14.);
            sky.push((w, now));
            sky.push((tile(Kind::Digital, &now), now));
            sky.push((tile(Kind::Wind, &now), now));
            sky.push((tile(Kind::Sun, &now), now));
            sky.push((tile(Kind::Battery, &now), now));
        }
        sheet("times", 6, 1., &sky);
        let mut mood = vec![];
        for (code, wind) in [(0, 4.), (3, 30.), (45, 5.), (61, 25.), (75, 20.), (95, 60.)] {
            for h in [13, 22] {
                let now = at(h, 10);
                let mut w = tile(Kind::Weather, &now);
                w.forecast = report(&now, code, wind);
                mood.push((w, now));
            }
            let mut w = tile(Kind::Wind, &now);
            w.forecast = report(&now, code, wind);
            mood.push((w, now));
        }
        sheet("moods", 5, 1., &mood);
        let mut pages = vec![];
        for page in 0..5 {
            let mut t = tile(Kind::Weather, &now);
            t.page = page;
            pages.push((t, now));
        }
        for k in ALL.into_iter().filter(|k| widgets::two_faced(*k)) {
            let mut t = tile(k, &now);
            t.page = 1;
            pages.push((t, now));
        }
        for k in ALL {
            for style in 1..=crate::custom::styles(&Spec::template(k))
                .len()
                .saturating_sub(1)
            {
                let mut t = tile(k, &now);
                t.spec.style = style as u8;
                pages.push((t, now));
            }
        }
        sheet("pages", 8, 1., &pages);
        let mut fresh = vec![];
        for (i, id) in ["^NSEI", "AAPL", "BTC-USD"].into_iter().enumerate() {
            let mut t = tile(Kind::Stocks, &now);
            t.spec.text = "^NSEI, AAPL, BTC-USD, ^GSPC".into();
            t.page = i as u8;
            t.quote = match i {
                0 => t.quote,
                1 => t.quotes["AAPL"].clone(),
                _ => crate::market::Quote::default(),
            };
            assert_eq!(crate::market::symbol(&t), id);
            fresh.push((t, now));
        }
        for (minutes, closed) in [(0, false), (2, false), (25, false), (95, false), (0, true)] {
            let mut t = tile(Kind::Stocks, &now);
            t.quote = t.quote.early(minutes, closed);
            fresh.push((t, now));
        }
        for (k, age) in [(0, 200), (0, 480), (0, 950), (0, 1300)] {
            let mut t = tile(Kind::Reminders, &now);
            t.checks = 1;
            t.leave[k] = now.timestamp_millis() - age;
            fresh.push((t, now));
        }
        let mut t = tile(Kind::Reminders, &now);
        t.spec.text = "Call home|Buy milk|Stretch|Pay rent|Read|Ship Dunes".into();
        t.checks = 0;
        fresh.push((t.clone(), now));
        t.spec.text.clear();
        fresh.push((t, now));
        for count in [0, 1] {
            let mut t = tile(Kind::Messages, &now);
            t.count = count;
            fresh.push((t, now));
        }
        fresh.push((tile(Kind::Sketch, &now), now));
        fresh.push((Tile::new(Spec::template(Kind::Sketch), false), now));
        for page in 0..10 {
            let mut t = tile(Kind::Orbit, &now);
            t.page = page;
            fresh.push((t, now));
        }
        sheet("fresh", 8, 1.25, &fresh);
        // The fish a few seconds after the tin tips.
        let mut fed = vec![];
        let mut t = tile(Kind::Aquarium, &now);
        widgets::card(&t, 1., &now);
        t.count = 1;
        let mut v = t.slots.get();
        (v[0], v[1]) = (156., 25.);
        t.slots.set(v);
        for i in 1..=180 {
            let at = now + chrono::Duration::milliseconds(i * 40);
            let card = widgets::card(&t, 1.5, &at);
            if [12, 24, 60, 100, 170].contains(&i) {
                fed.push(card);
            }
        }
        let strip = Canvas::new(270 * 5 + 40, 270, 1.);
        for (i, card) in fed.iter().enumerate() {
            strip.over(card, i as i32 * 280, 0, 1.);
        }
        strip.png("target/shots/fed.png");
        widgets::card(&tile(Kind::Orbit, &now), 4., &now).png("target/shots/orbit.png");
        let t = tile(Kind::Stocks, &now);
        let mut c = Canvas::new(534, 723, 1.5);
        c.dark = false;
        crate::popup::paint_find(&mut c, &crate::popup::blank(), &t, false);
        c.png("target/shots/find.png");
        let mut pad = crate::popup::Pad::new(crate::sketch::load("sample"), 180.);
        let mut c = Canvas::new(636, 798, 1.5);
        c.dark = false;
        crate::popup::paint_pad(&mut c, &mut pad, false);
        c.png("target/shots/pad.png");
        let mut close = vec![];
        for (h, wind, wet) in [(13, 4., 35.), (18, 26., 62.), (22, 80., 96.)] {
            for page in [3, 4] {
                let now = at(h, 5);
                let mut t = tile(Kind::Weather, &now);
                t.forecast = report(&now, 1, wind);
                t.forecast.humidity = wet;
                t.page = page;
                close.push((t, now));
            }
        }
        sheet("close", 4, 1.6, &close);
        social(&now);
    }
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
/// Kept layers, captions and dials must look like freshly painted ones.
#[test]
fn repeated_frames_look_the_same() {
    let token = startup();
    for now in [at(17, 52), at(13, 5), at(23, 40)] {
        for (k, world) in ALL.into_iter().flat_map(|k| Realm::ALL.map(|w| (k, w))) {
            let mut t = tile(k, &now);
            t.spec.world = world;
            let read = || {
                let c = widgets::card(&t, 1.25, &now);
                c.flush();
                let n = (c.width * c.height * 4) as usize;
                unsafe { std::slice::from_raw_parts(c.bits, n) }.to_vec()
            };
            widgets::relax();
            let first = read();
            read();
            let later = read();
            let off = first.iter().zip(&later).map(|(a, b)| a.abs_diff(*b)).max();
            // Laying one blended copy instead of several layers rounds a little differently.
            assert!(
                off < Some(14),
                "{} in {world:?} differs by {off:?}",
                k.name()
            );
        }
    }
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
/// The newer widgets in both shapes, before and after they are set up.
/// `cargo test --release fresh`
#[test]
fn fresh() {
    let token = startup();
    std::fs::create_dir_all("target/shots").unwrap();
    let mut v = vitals::Vitals::default();
    (v.cpu, v.ram, v.battery) = (46., 61., Some(82.));
    vitals::set(v);
    for (name, night) in [("light", false), ("dark", true)] {
        NIGHT.set(night);
        let now = if night { at(21, 40) } else { at(16, 52) };
        let mine: Vec<_> = ALL.into_iter().filter(|k| crate::more::mine(*k)).collect();
        for (i, part) in mine.chunks(10).enumerate() {
            let mut all = vec![];
            for form in [Form::Square, Form::Rectangle] {
                for k in part {
                    let mut t = tile(*k, &now);
                    t.spec = t.spec.shaped(form);
                    all.push((t, now));
                }
            }
            sheet(&format!("new-{name}-{i}"), 6, 1.6, &all);
        }
        let mut all = vec![];
        for form in [Form::Square, Form::Rectangle] {
            for k in &mine {
                let t = Tile::new(Spec::template(*k).shaped(form), false);
                all.push((t, now));
            }
        }
        sheet(&format!("blank-{name}"), 10, 1., &all);
        for (i, k) in [Kind::Spend, Kind::Flight].into_iter().enumerate() {
            let mut a = crate::more::ask(&tile(k, &now), 0);
            if i == 1 {
                a.note = "Write a flight number like LH400.".into();
            }
            let mut c = Canvas::new(672, 352, 2.);
            crate::popup::paint_line(&mut c, &a, night);
            c.png(&format!("target/shots/ask-{name}-{i}.png"));
        }
    }
    NIGHT.set(false);
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
/// A made-up PC at work, so no picture tells about a real one.
fn busy() -> vitals::Vitals {
    let mut v = vitals::Vitals::default();
    (v.cpu, v.ram, v.battery) = (46., 61., Some(82.));
    (v.ram_used, v.ram_total, v.down, v.up) = (9.8, 16., 3.4e6, 4.2e5);
    let wave =
        |i: usize, a: f32, b: f32| 0.5 + 0.3 * (i as f32 * a).sin() + 0.2 * (i as f32 * b).cos();
    v.cpu_log = (0..vitals::SPAN)
        .map(|i| 90. * wave(i, 0.31, 0.83))
        .collect();
    v.ram_log = (0..vitals::SPAN)
        .map(|i| 55. + 9. * wave(i, 0.11, 0.3))
        .collect();
    v.down_log = (0..vitals::SPAN)
        .map(|i| 4e6 * wave(i, 0.2, 0.55))
        .collect();
    v.up_log = (0..vitals::SPAN)
        .map(|i| 2e6 * wave(i, 0.35, 0.7))
        .collect();
    v
}
/// The first 48 widgets in both shapes.
#[test]
fn classics() {
    let token = startup();
    std::fs::create_dir_all("target/shots").unwrap();
    vitals::set(busy());
    for (name, night) in [("light", false), ("dark", true)] {
        NIGHT.set(night);
        let now = if night { at(21, 40) } else { at(16, 52) };
        let old: Vec<_> = ALL.into_iter().filter(|k| !crate::more::mine(*k)).collect();
        for (i, part) in old.chunks(12).enumerate() {
            let mut all = vec![];
            for form in [Form::Square, Form::Rectangle] {
                for k in part {
                    let mut t = tile(*k, &now);
                    t.spec = t.spec.shaped(form);
                    all.push((t, now));
                }
            }
            sheet(&format!("old-{name}-{i}"), 6, 1.6, &all);
        }
    }
    NIGHT.set(false);
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
/// Every widget in one world. `cargo test in_world`
fn world_sheets(world: Realm, name: &str) {
    let _token = startup();
    std::fs::create_dir_all("target/shots").unwrap();
    vitals::set(busy());
    let now = at(18, 26);
    for (form, shape, cols, each) in [(Form::Square, "s", 7, 35), (Form::Rectangle, "r", 8, 24)] {
        for (i, part) in ALL.chunks(each).enumerate() {
            let all: Vec<_> = part
                .iter()
                .map(|k| {
                    let mut t = tile(*k, &now);
                    t.spec = t.spec.shaped(form);
                    t.spec.world = world;
                    (t, now)
                })
                .collect();
            sheet(&format!("world-{name}-{shape}{i}"), cols, 1.15, &all);
        }
    }
    // The scenes that were drawn for one widget each, large, by day and by night.
    let own = [
        Kind::Clock,
        Kind::Digital,
        Kind::World,
        Kind::Progress,
        Kind::Timer,
        Kind::Stopwatch,
        Kind::Countdown,
        Kind::Weather,
        Kind::Cpu,
        Kind::Memory,
        Kind::Network,
        Kind::Disk,
        Kind::Uptime,
    ];
    for (when, now) in [
        ("day", at(13, 5)),
        ("dusk", at(18, 26)),
        ("night", at(23, 40)),
    ] {
        let mut all = vec![];
        for form in [Form::Square, Form::Rectangle] {
            for k in own {
                if form == Form::Rectangle && when != "dusk" {
                    continue;
                }
                let mut t = tile(k, &now);
                t.spec = t.spec.shaped(form);
                t.spec.world = world;
                t.forecast.code = if when == "dusk" { 63 } else { 2 };
                all.push((t, now));
            }
        }
        sheet(
            &format!("scene-{name}-{when}"),
            if when == "dusk" { 7 } else { 5 },
            1.35,
            &all,
        );
    }
    widgets::relax();
}
/// The picture of the styles in the README.
#[test]
fn styles() {
    let _token = startup();
    std::fs::create_dir_all("target/shots").unwrap();
    vitals::set(busy());
    let now = at(18, 12);
    let mut all = vec![];
    for world in &Realm::ALL[1..] {
        for k in [Kind::Weather, Kind::Timer, Kind::Digital, Kind::Disk] {
            let mut t = tile(k, &now);
            t.spec = t.spec.shaped(Form::Rectangle);
            t.spec.world = *world;
            all.push((t, now));
        }
    }
    sheet("styles", 4, 1.25, &all);
    widgets::relax();
}
#[test]
fn in_world_dusk() {
    world_sheets(Realm::Dusk, "dusk")
}
#[test]
fn in_world_print() {
    world_sheets(Realm::Print, "print")
}
#[test]
fn in_world_metro() {
    world_sheets(Realm::Metro, "metro")
}
/// Cost of one frame of each moving card. `cargo test --release pace -- --ignored --nocapture`
#[test]
#[ignore = "prints timings"]
fn pace() {
    let token = startup();
    let now = at(17, 52);
    let which: usize = std::env::var("DUNES_WORLD").map_or(0, |v| v.parse().unwrap());
    let mut total = 0.;
    for k in ALL {
        let mut t = tile(k, &now);
        t.spec.world = Realm::ALL[which];
        widgets::card(&t, 1.25, &now);
        let start = std::time::Instant::now();
        for i in 0..20 {
            widgets::card(&t, 1.25, &(now + chrono::Duration::milliseconds(i * 33)));
        }
        let ms = start.elapsed().as_secs_f64() * 50.;
        let load = ms / t.interval(&now) as f64 * 100.;
        total += load;
        println!("{:16} {ms:6.2} ms  {load:5.1}% of a core", k.name());
    }
    println!("all visible at once: {total:.0}% of a core");
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
/// Handles and private memory must level off, however long a widget runs.
/// `cargo test --release soak -- --ignored --nocapture`, or a part of it in each of several
/// processes with `DUNES_PART=0/6` to `DUNES_PART=5/6`.
#[test]
#[ignore = "takes a minute"]
fn soak() {
    use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let used = || unsafe {
        let me = GetCurrentProcess();
        let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        GetProcessMemoryInfo(me, (&raw mut m).cast(), size);
        (GetGuiResources(me, GR_GDIOBJECTS), m.PrivateUsage / 1024)
    };
    let _token = startup();
    let now = at(17, 52);
    let mut grown = vec![];
    let both = ALL.iter().flat_map(|k| {
        let natural = Spec::template(*k).shape() == (1, 1);
        let other = if natural {
            Form::Rectangle
        } else {
            Form::Square
        };
        [(*k, Form::Auto), (*k, other)]
    });
    let part = std::env::var("DUNES_PART").unwrap_or("0/1".into());
    let (one, all) = part.split_once('/').unwrap();
    let (one, all): (usize, usize) = (one.parse().unwrap(), all.parse().unwrap());
    for (k, form) in both.skip(one).step_by(all) {
        let mut t = tile(k, &now);
        t.spec = t.spec.clone().shaped(form);
        let mut go = |from: i64, n: i64| {
            for i in from..from + n {
                t.spec.world = Realm::ALL[(i / 100 % 4) as usize];
                // Days pass, pages turn and sizes change, so every cache has to let go.
                t.page = (i / 50 % 9) as u8;
                let scale = [1.25, 1., 1.5, 0.8][(i / 400) as usize % 4];
                let then = now + chrono::Duration::milliseconds(i * 400_033);
                widgets::card(&t, scale, &then);
            }
            used()
        };
        // Caches fill and empty, so compare the peaks of two long stretches.
        let mut peak = |from: i64| {
            let all: Vec<_> = (0..4).map(|i| go(from + i * 800, 800)).collect();
            let most = |f: fn(&(u32, usize)) -> usize| all.iter().map(f).max().unwrap();
            (most(|v| v.0 as usize), most(|v| v.1))
        };
        peak(0);
        let mut last = peak(3200);
        let mut steps = vec![];
        // The heap takes memory in big steps. Only a widget that never levels off leaks.
        for i in 2..10 {
            let new = peak(i * 3200);
            steps.push((new.1 as i64 - last.1 as i64, new.0 > last.0));
            last = new;
            if steps.last() < Some(&(200, false)) {
                break;
            }
        }
        println!("{:16} {form:?} {} handles, KB {steps:?}", k.name(), last.0);
        if steps.len() == 8 {
            grown.push(k.name());
        }
    }
    widgets::relax();
    let end = used();
    println!("after resting: {} handles, {} KB", end.0, end.1);
    assert!(grown.is_empty(), "still growing: {grown:?}");
}
#[test]
#[ignore = "prints how long each card takes to paint"]
fn paint_times() {
    let _token = startup();
    let now = Local::now();
    let mut all = vec![];
    for k in ALL {
        let t = tile(k, &now);
        let mut ms = [0.; 3];
        for v in &mut ms {
            let s = std::time::Instant::now();
            widgets::card(&t, 1.25, &now);
            *v = s.elapsed().as_secs_f64() * 1000.;
        }
        all.push((k.name(), ms));
    }
    all.sort_by(|a, b| b.1[0].total_cmp(&a.1[0]));
    let sum = |i: usize| all.iter().map(|a| a.1[i]).sum::<f64>();
    println!("all {:.0} ms first, {:.0} ms after", sum(0), sum(2));
    for (n, ms) in &all[..12] {
        println!("{n:18} {:6.1} {:6.1} {:6.1}", ms[0], ms[1], ms[2]);
    }
    let mut t = tile(Kind::Weather, &now);
    for page in 0..5 {
        t.page = page;
        let s = std::time::Instant::now();
        widgets::card(&t, 1.25, &now);
        println!("weather {page} {:.1}", s.elapsed().as_secs_f64() * 1000.);
    }
    let mut t = tile(Kind::Orbit, &now);
    for page in 1..10 {
        t.page = page;
        let go = || {
            let s = std::time::Instant::now();
            widgets::card(&t, 1.25, &now);
            s.elapsed().as_secs_f64() * 1000.
        };
        println!("orbit {page} {:.1} {:.1}", go(), go());
    }
}
/// Pictures for the website, painted by the app itself.
#[test]
#[ignore = "writes target/site"]
fn site() {
    let _token = startup();
    let dir = "target/site";
    std::fs::create_dir_all(dir).unwrap();
    for i in 0..48 {
        let mut s = crate::sky::Sky::at(i as f32 * 30., 378., 1098.);
        s.cloud = 0.3;
        s.secs = 90. + i as f64 * 4.;
        let mut c = Canvas::new(1920, 720, 4.);
        c.dark = false;
        crate::sky::alpine(&c, 480., 180., &s);
        c.png(&format!("{dir}/day-{i:02}.png"));
    }
    let now = at(10, 9);
    vitals::set(busy());
    let save = |name: &str, t: &Tile, now: &DateTime<Local>| {
        widgets::card(t, 1., now);
        widgets::card(t, 4., now).png(&format!("{dir}/{name}.png"));
    };
    for k in ALL {
        let mut t = tile(k, &now);
        save(&format!("{k:?}").to_lowercase(), &t, &now);
        const GROWING: [Kind; 12] = [
            Kind::Agenda,
            Kind::Mail,
            Kind::Chats,
            Kind::Aurora,
            Kind::Calendar,
            Kind::Orbit,
            Kind::Weather,
            Kind::Moon,
            Kind::Music,
            Kind::Clock,
            Kind::Aquarium,
            Kind::Timer,
        ];
        if GROWING.contains(&k) {
            for (form, name) in [(Form::Square, "sq"), (Form::Rectangle, "re")] {
                let mut t = tile(k, &now);
                t.spec = t.spec.clone().shaped(form);
                save(&format!("{k:?}-{name}").to_lowercase(), &t, &now);
            }
        }
        if t.file == "sample" && k != Kind::Sketch {
            let off = Tile::new(Spec::template(k).shaped(Form::Rectangle), false);
            save(&format!("{k:?}-off").to_lowercase(), &off, &now);
        }
        if k == Kind::Orbit {
            t.page = 6;
            save("saturn", &t, &now);
        }
        if k == Kind::Weather {
            for (page, name) in [(3, "wind-page"), (4, "humidity-page")] {
                t.page = page;
                save(name, &t, &at(17, 52));
            }
        }
        if k == Kind::Music {
            for style in 1..4 {
                t.spec.style = style;
                save(&format!("music-{style}"), &t, &now);
            }
        }
        if matches!(k, Kind::Flip | Kind::Lava) {
            for style in 1..6 {
                t.spec.style = style;
                save(&format!("{k:?}-{style}").to_lowercase(), &t, &now);
            }
        }
    }
    crate::wizard::shots(dir, 1.6);
    widgets::relax();
}

/// The picture of the account cards in the README.
#[test]
fn account_cards() {
    let token = startup();
    let now = at(17, 52);
    let all = [
        Kind::Agenda,
        Kind::Mail,
        Kind::Chats,
        Kind::Whatsapp,
        Kind::Meeting,
    ]
    .map(|k| (tile(k, &now), now));
    sheet("account-cards", 6, 1.25, &all);
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
/// Accounts, messages and stacks.
fn social(now: &DateTime<Local>) {
    use crate::{account, connect, link, popup};
    use account::{Service, Step};
    let _one = account::tests::ALONE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ms = now.timestamp_millis();
    let kinds = [
        Kind::Agenda,
        Kind::Meeting,
        Kind::Mail,
        Kind::Chats,
        Kind::Whatsapp,
    ];
    for (name, night) in [("light", false), ("dark", true)] {
        NIGHT.set(night);
        let mut all = vec![];
        for k in kinds {
            all.push((tile(k, now), *now));
            all.push((Tile::new(Spec::template(k), false), *now));
        }
        for ahead in [700, 721] {
            all.push((
                tile(Kind::Meeting, now),
                *now + chrono::Duration::seconds(ahead),
            ));
        }
        // Full lists, at the top and on the way down.
        crate::link::tests::fill(crate::link::tests::busy(now.timestamp(), 120));
        for s in account::SERVICES {
            account::tests::pretend(s, "keepsake");
        }
        for (k, at) in [
            (Kind::Mail, 0.),
            (Kind::Mail, 1234.),
            (Kind::Agenda, 700.),
            (Kind::Chats, 99999.),
        ] {
            let mut t = Tile::new(Spec::template(k), false);
            (t.reel.at, t.reel.goal) = (at, at);
            all.push((t, *now));
        }
        // A stack at rest, while it turns and while one is held above another.
        for age in [5000, 60, 140, 260] {
            let mut t = tile(Kind::Agenda, now);
            t.deck = (1, 4);
            t.roll = 1.;
            t.transition = ms - age;
            let old = tile(Kind::Weather, now);
            t.was = Snap(Some(std::rc::Rc::new(widgets::card(&old, 1.25, now))));
            all.push((t, *now));
        }
        let mut t = tile(Kind::Weather, now);
        t.lit = true;
        all.push((t, *now));
        sheet(&format!("social-{name}"), 6, 1.25, &all);
        let d = link::sample(now.timestamp());
        for (n, (to, note)) in [
            (link::Target::Mail(d.mail[0].clone()), ""),
            (link::Target::Chat(d.chats[0].clone()), "No connection"),
            (
                link::Target::Phone("Asha".into(), "919000000001".into()),
                "",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let mut c = Canvas::new(600, 432, 1.5);
            c.dark = false;
            let mut w = popup::Write::new(to);
            w.note = note.into();
            popup::paint_write(&mut c, &w, night);
            c.png(&format!("target/shots/write-{name}-{n}.png"));
        }
        let page = Page {
            tab: ABOUT,
            ..Default::default()
        };
        let mut c = Canvas::new(WIDTH, HEIGHT, 1.);
        let mut hits = chrome(&mut c, &page, &Layout::default(), None);
        crate::about::paint(&mut c, &mut hits, Some(Action::Coffee), 754_000, 5000);
        c.png(&format!("target/shots/about-{name}.png"));
        if !night {
            crate::wizard::shots("target/shots", 1.);
        }
        let page = Page {
            tab: ACCOUNTS,
            ..Default::default()
        };
        let l = Layout::default();
        // The same page through a sign-in: before, waiting, the moment it stands, and later.
        for (n, (state, age)) in [
            (0, 9000),
            (1, 9000),
            (2, 300),
            (2, 800),
            (2, 9000),
            (3, 9000),
        ]
        .into_iter()
        .enumerate()
        {
            for s in account::SERVICES {
                account::disconnect(s);
            }
            if state > 0 {
                account::register(Service::Google, "a.apps.googleusercontent.com", "x").unwrap();
                account::register(Service::Teams, "12345678-1234-1234-1234-123456789012", "")
                    .unwrap();
            }
            match state {
                1 => account::tests::set(Step::Waiting(Service::Google)),
                2 => account::tests::pretend(Service::Google, "x"),
                3 => {
                    account::tests::pretend(Service::Google, "x");
                    account::tests::pretend(Service::Teams, "x");
                    let why = "You said no, so nothing changed".into();
                    account::tests::set(Step::Failed(Service::Microsoft, why));
                }
                _ => (),
            }
            connect::LISTEN.store(state == 3, std::sync::atomic::Ordering::Relaxed);
            let mut c = Canvas::new(WIDTH, HEIGHT, 1.);
            let mut hits = chrome(&mut c, &page, &l, None);
            let mut spare = Canvas::new(WIDTH, HEIGHT, 1.);
            connect::paint(&mut spare, &mut hits, None, ms - age);
            connect::paint(&mut c, &mut hits, None, ms);
            c.png(&format!("target/shots/accounts-{name}-{n}.png"));
            account::tests::set(Step::Idle);
        }
        for s in account::SERVICES {
            account::disconnect(s);
        }
    }
    NIGHT.set(false);
}
/// Requests must give back every handle and all memory, also when they fail.
/// `cargo test --release requests_leak -- --ignored --nocapture`
#[test]
#[ignore = "shows live headlines"]
fn headlines() {
    use crate::news;
    let _token = startup();
    let now = Local::now();
    let ts = now.timestamp();
    let mut all = vec![];
    for topic in ["", "cricket", "technology"] {
        let got = news::tests::gathered(topic, ts, 4);
        news::tests::fill(topic, got, ts);
        for page in 0..4 {
            let mut t = Tile::new(Spec::template(Kind::News), false);
            (t.spec.text, t.page) = (topic.into(), page);
            all.push((t, now));
        }
    }
    let mut music = crate::sample(Kind::Music);
    music.spec.style = 0;
    all.push((music, now));
    all.push((crate::sample(Kind::News), now));
    sheet("headlines", 4, 1.5, &all);
}
#[test]
#[ignore = "asks the live public services"]
fn requests_leak_nothing() {
    use crate::{account, creator, link, market, weather};
    use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let used = || unsafe {
        let me = GetCurrentProcess();
        let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        GetProcessMemoryInfo(me, (&raw mut m).cast(), size);
        let mut n = 0;
        GetProcessHandleCount(me, &mut n);
        (n as i64, m.PrivateUsage as i64 / 1024)
    };
    let _one = account::tests::ALONE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let run = |name: &str, n: usize, f: &dyn Fn()| {
        (0..n).for_each(|_| f());
        let mut last = used();
        let mut steps = vec![];
        // Windows fills its own pools at first. A leak grows every single time.
        for _ in 0..12 {
            (0..n).for_each(|_| f());
            let new = used();
            steps.push((new.0 - last.0, new.1 - last.1));
            last = new;
            if steps.last().is_some_and(|s| s.0 < 3 && s.1 < 50) {
                break;
            }
        }
        println!("{name:22} {n} more each: handles, KB {steps:?}");
        assert!(steps.len() < 12, "{name} leaks");
    };
    run("weather, 3 requests", 6, &|| {
        assert!(weather::fetch("Lisbon").is_ok())
    });
    run(
        "stock chart",
        12,
        &|| assert!(market::fetch("AAPL").is_ok()),
    );
    run("stock search", 8, &|| {
        assert!(market::search("nifty").is_ok())
    });
    run("news feed and picture", 4, &|| {
        let now = Local::now().timestamp();
        crate::news::tests::gathered("cricket", now, 2);
    });
    run("server that is missing", 40, &|| {
        assert!(creator::http("no-such-host.invalid", "/", "", "").is_err())
    });
    run("answer that is no JSON", 8, &|| {
        assert!(creator::http("example.com", "/", "", "").is_err())
    });
    for s in account::SERVICES {
        account::tests::pretend(s, "keepsake");
    }
    run("accounts, all parts", 60, &|| {
        for part in [link::MAIL, link::EVENTS, link::CHATS] {
            assert!(link::look(part));
        }
        account::tests::ASKED.lock().unwrap().clear();
    });
    for s in account::SERVICES {
        account::disconnect(s);
        link::forget(s);
    }
}
/// Names, numbers and weather far longer and larger than usual, for a look at what overflows.
#[test]
fn long_names_and_large_numbers() {
    use crate::{account, link, market::Quote, news};
    let _one = account::tests::ALONE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let token = startup();
    let now = at(23, 59);
    let ts = now.timestamp();
    const LONG: &str = "Wöchentliche Planungsrunde Wwwwwww";
    let mut all = vec![];
    for k in ALL {
        let mut t = tile(k, &now);
        t.spec.title = LONG.into();
        if k.outdoors() {
            t.forecast = report(&now, 95, 188.);
            (t.forecast.temp, t.forecast.feels) = (-31.6, -44.);
            (t.forecast.high, t.forecast.low) = (-22., -38.);
            t.forecast.city = "Llanfairpwllgwyngyllgogerychwyrndrobwll, Wales".into();
            for h in &mut t.forecast.hours {
                h.temp -= 50.;
            }
        }
        match k {
            Kind::Stocks => {
                let name = "The Extraordinarily Long Holding Company of India Limited";
                let id = "RELIANCEINFRA.NS";
                t.spec.text = id.into();
                t.quote = Quote::sample(id, name, "INR", 1234567.89, -123.45, ts);
            }
            Kind::Reminders => {
                t.spec.text =
                    ["Call the insurance company about the claim from last winter"; 7].join("|")
            }
            Kind::Note | Kind::Quote => t.spec.text = LONG.repeat(5),
            Kind::Counter => (t.count, t.spec.text) = (999_999, "999".into()),
            Kind::Countdown => t.spec.text = "2999-12-31".into(),
            Kind::Stopwatch => t.anchor = Some(ts - 360_000 * 9),
            Kind::Timer => {
                t.spec.minutes = 599;
                t.anchor = Some(ts + 599 * 60);
            }
            Kind::Water => (t.count, t.spec.text) = (888, "999".into()),
            Kind::Cpu | Kind::CpuDog | Kind::Memory => t.load = 100.,
            Kind::Whatsapp => {
                let all =
                    (0..9).map(|i| format!("Maximiliane Wittgenstein {i}x +4917600000{i:02}"));
                t.spec.text = all.collect::<Vec<_>>().join(", ");
            }
            _ => (),
        }
        t.file = t.file.replace("sample", "");
        all.push((t, now));
    }
    for s in account::SERVICES {
        account::tests::pretend(s, "keepsake");
    }
    let mut d = link::sample(ts);
    d.unread = 123_456;
    for m in &mut d.mail {
        (m.who, m.subject) = (LONG.repeat(2), LONG.repeat(4));
    }
    for e in &mut d.events {
        e.title = LONG.repeat(3);
    }
    for c in &mut d.chats {
        (c.title, c.text) = (LONG.repeat(2), LONG.repeat(4));
    }
    link::tests::fill(d);
    // Headlines: cut off, without a picture, in other scripts, missing and offline.
    let titles = [
        &LONG.repeat(9)[..],
        "Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichenverkäuferin gewinnt",
        "दिल्ली में भारी बारिश के बाद कई इलाकों में पानी भर गया, यातायात पर असर",
        "Short one",
    ];
    for (i, title) in titles.iter().enumerate() {
        news::tests::fill(&format!("t{i}"), vec![news::tests::story(i, title); 3], ts);
        let mut t = Tile::new(Spec::template(Kind::News), false);
        t.spec.text = format!("t{i}");
        all.push((t, now));
    }
    news::tests::fill(&LONG.repeat(2).to_lowercase(), vec![], ts);
    let mut t = Tile::new(Spec::template(Kind::News), false);
    t.spec.text = LONG.repeat(2);
    all.push((t, now));
    for (i, part) in all.chunks(18).enumerate() {
        sheet(&format!("long-{i}"), 6, 1.25, part);
    }
    for s in account::SERVICES {
        account::disconnect(s);
    }
    link::tests::fill(link::Data::default());
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
/// Every widget as a square and as a rectangle.
#[test]
fn shapes() {
    let token = startup();
    let now = at(10, 8);
    for (night, look) in [(false, "light"), (true, "dark")] {
        NIGHT.set(night);
        for (form, name) in [(Form::Square, "squares"), (Form::Rectangle, "rectangles")] {
            let make = |k: Kind, bare: bool| {
                let mut t = if bare {
                    Tile::new(Spec::template(k), false)
                } else {
                    tile(k, &now)
                };
                t.spec = t.spec.clone().shaped(form);
                assert_eq!(t.spec.shape(), (1 + (form == Form::Rectangle) as usize, 1));
                (t, now)
            };
            let all: Vec<_> = ALL.iter().map(|k| make(*k, false)).collect();
            for (i, part) in all.chunks(16).enumerate() {
                let cols = if form == Form::Square { 4 } else { 6 };
                sheet(&format!("{name}-{look}-{i}"), cols, 1.5, part);
            }
            if night {
                continue;
            }
            // Fresh ones without an account, a city or anything loaded.
            let bare: Vec<_> = ALL
                .iter()
                .filter(|k| {
                    k.outdoors()
                        || matches!(
                            k,
                            Kind::Mail
                                | Kind::Agenda
                                | Kind::Chats
                                | Kind::Meeting
                                | Kind::Messages
                                | Kind::Whatsapp
                                | Kind::News
                                | Kind::Stocks
                                | Kind::Calendar
                        )
                })
                .map(|k| make(*k, true))
                .collect();
            sheet(&format!("{name}-bare"), 6, 1.5, &bare);
            let mut faces = vec![];
            for page in 1..5 {
                for k in [Kind::Weather, Kind::Orbit, Kind::Calendar] {
                    let (mut t, now) = make(k, false);
                    t.page = page;
                    t.transition = now.timestamp_millis() - 2000;
                    if k == Kind::Calendar {
                        t.page %= 3;
                        t.count = page as i64 * 2 - 3;
                        t.anchor = now
                            .date_naive()
                            .num_days_from_ce()
                            .checked_add(9)
                            .map(i64::from);
                    }
                    faces.push((t, now));
                }
            }
            sheet(&format!("{name}-faces"), 6, 1.5, &faces);
        }
    }
    NIGHT.set(false);
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
/// Clicks all over every widget, in both shapes, and paints what comes of them.
/// Every small window takes any words, and what comes of them can be painted and kept.
#[test]
fn any_words_are_fine() {
    let token = startup();
    let now = Local::now();
    let words = [
        "",
        "x",
        "Lunch 13.50",
        "Rent 900 1",
        "-5",
        "1e308",
        "99999999999999999999999",
        "NaN 1",
        "Anna 12 May",
        "Trip 2027-02-30",
        "Trip 9999-12-31",
        "0",
        "31 31 31",
        "€ 12,5",
        "ünïcödé 😀😀 7",
        "a/b",
        "LH400",
        "@name",
        "https://github.com/a/b/c?d",
        "USD EUR",
        "((((",
        "% % %",
        "Studio | $ | 10",
    ];
    for k in ALL.into_iter().filter(|k| crate::more::mine(*k)) {
        for full in [false, true] {
            let mut t = if full {
                tile(k, &now)
            } else {
                Tile::new(Spec::template(k), false)
            };
            for what in 0..4 {
                // The key of YouTube would be written for this account.
                let a = crate::more::ask(&t, what);
                if a.hidden {
                    continue;
                }
                for w in words {
                    for w in [w.to_string(), w.repeat(40)] {
                        let _ = crate::more::answer(&mut t, what, &w, &now);
                        for world in Realm::ALL {
                            t.spec.world = world;
                            widgets::card(&t, 1., &now);
                        }
                        let spec = t.spec.clone().validate();
                        assert!(spec.is_ok(), "{} after {w:?}: {spec:?}", k.name());
                    }
                }
            }
            for x in (0..380).step_by(19) {
                for y in (0..180).step_by(12) {
                    crate::more::press(&t, x as f32, y as f32, &now);
                }
            }
            if k == Kind::Invoice {
                // Letters that the paper has no font for are refused, never dropped.
                let made = crate::ledger::pdf(&t, &now);
                assert!(made.is_err() || made.is_ok_and(|p| p.starts_with(b"%PDF")));
            }
            let kept = serde_json::to_string(&t).unwrap();
            assert_eq!(serde_json::from_str::<Tile>(&kept).unwrap().log, t.log);
        }
    }
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
#[test]
fn clicks_anywhere_are_fine() {
    let token = startup();
    let now = Local::now();
    let mut seed = 7u32;
    let mut roll = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    for form in [Form::Auto, Form::Square, Form::Rectangle] {
        // A click on the music card would reach the player of this PC.
        for k in ALL.into_iter().filter(|k| *k != Kind::Music) {
            let mut t = tile(k, &now);
            t.spec = t.spec.clone().shaped(form);
            let (w, h) = (t.spec.wide() as u32, t.spec.high() as u32);
            for i in 0..160 {
                t.spec.world = Realm::ALL[i / 8 % 4];
                t.transition = now.timestamp_millis();
                crate::App::activate(&mut t, roll(w) as f32, roll(h) as f32);
                if i % 8 == 0 {
                    widgets::card(&t, 1., &now);
                }
                if k == Kind::Calendar {
                    crate::calendar::wheel(&mut t, [-120, 120, 360][roll(3) as usize]);
                }
            }
            let spec = t.spec.clone().validate();
            assert!(spec.is_ok(), "{} as {form:?}: {spec:?}", k.name());
        }
    }
    widgets::relax();
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}

/// Every scene at odd hours, in odd states and with nothing known at all.
#[test]
fn scenes_stand_anything() {
    let _token = startup();
    for world in Realm::ALL {
        for form in [Form::Square, Form::Rectangle] {
            for k in ALL {
                for (h, m) in [(0, 0), (5, 59), (12, 0), (19, 7), (23, 59)] {
                    let now = at(h, m);
                    let mut t = tile(k, &now);
                    t.spec = t.spec.clone().shaped(form);
                    t.spec.world = world;
                    t.spec.twelve = h % 2 == 1;
                    if h == 0 {
                        t = Tile::new(t.spec, false);
                    }
                    for (anchor, text) in [
                        (None, None),
                        (Some(now.timestamp()), Some("")),
                        (Some(now.timestamp() + 5), Some("2026-10-14")),
                        (Some(i64::MAX), Some("9999-12-31")),
                        (Some(i64::MIN), Some("0001-01-01")),
                        (Some(now.timestamp() - 400_000), Some("-720")),
                    ] {
                        if matches!(k, Kind::Timer | Kind::Stopwatch) {
                            t.anchor = anchor;
                        }
                        if let (Kind::World | Kind::Countdown | Kind::Disk, Some(v)) = (k, text) {
                            t.spec.text = v.into();
                        }
                        widgets::card(&t, 1., &now);
                    }
                }
            }
        }
    }
    widgets::relax();
}
/// Every widget in every style, and strips that a slider can run through, for the website.
#[test]
#[ignore = "writes target/looks"]
fn looks() {
    let _token = startup();
    let now = at(18, 12);
    let which = std::env::var("DUNES_WORLD").map(|v| v.parse::<usize>().unwrap());
    let worlds: Vec<_> = match which {
        Ok(i) => vec![Realm::ALL[i]],
        _ => Realm::ALL.to_vec(),
    };
    for world in worlds {
        let dir = format!(
            "target/looks/{}",
            Realm::NAMES[world as usize].to_lowercase()
        );
        std::fs::create_dir_all(&dir).unwrap();
        vitals::set(busy());
        for k in ALL {
            for (form, end) in [(Form::Square, "sq"), (Form::Rectangle, "re")] {
                let mut t = tile(k, &now);
                t.spec = t.spec.clone().shaped(form);
                t.spec.world = world;
                widgets::card(&t, 1., &now);
                let name = format!("{k:?}").to_lowercase();
                widgets::card(&t, 3., &now).png(&format!("{dir}/{name}-{end}.png"));
            }
        }
        let strip = |name: &str, n: i32, make: &dyn Fn(i32) -> (Tile, DateTime<Local>)| {
            let side = 432;
            let c = Canvas::new(side * n, side, 1.);
            for i in 0..n {
                let (mut t, then) = make(i);
                t.spec = t.spec.clone().shaped(Form::Square);
                t.spec.world = world;
                c.over(&widgets::card(&t, 2.4, &then), side * i, 0, 1.);
            }
            c.png(&format!("{dir}/strip-{name}.png"));
        };
        strip("timer", 26, &|i| {
            let mut t = tile(Kind::Timer, &now);
            t.anchor = Some(now.timestamp() + (25 - i as i64) * 60);
            (t, now)
        });
        strip("weather", 24, &|i| {
            let then = at(i as u32, 0);
            let mut t = tile(Kind::Weather, &then);
            let warm = ((i as f32 - 9.) / 24. * std::f32::consts::TAU).sin();
            t.forecast.temp = (19. + 5. * warm) as _;
            (t, then)
        });
        strip("memory", 21, &|i| {
            let mut v = busy();
            v.ram = i as f32 * 5.;
            v.ram_used = 0.16 * v.ram as f64;
            vitals::set(v);
            (tile(Kind::Memory, &now), now)
        });
    }
    widgets::relax();
}
