#![windows_subsystem = "windows"]
#![allow(clippy::too_many_arguments)]
mod about;
mod account;
mod atlas;
mod calendar;
mod community;
mod connect;
mod creator;
mod custom;
mod daily;
mod draw;
mod extras;
mod faces;
mod fill;
mod gallery;
mod games;
mod glass;
mod inbox;
mod ledger;
mod link;
mod live;
mod market;
mod media;
mod model;
mod more;
mod native;
mod news;
mod online;
mod orbit;
mod panel;
mod popup;
mod reef;
mod scenes;
mod setup;
#[cfg(test)]
mod shots;
mod sketch;
mod sky;
mod social;
mod stack;
mod stage;
mod startup;
mod studio;
mod taskbar;
mod ticks;
mod todo;
mod vitals;
mod weather;
mod widgets;
mod wizard;
mod worlds;

use crate::{
    draw::*,
    gallery::{Action::*, *},
    model::*,
    native::*,
    stage::*,
};
use chrono::Local;
use std::{
    collections::HashMap,
    ptr::{null, null_mut},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus::GdiplusShutdown},
    System::{Power::*, RemoteDesktop::*, SystemServices::GUID_CONSOLE_DISPLAY_STATE},
    UI::{
        Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*,
    },
};

struct Drag {
    index: usize,
    start: POINT,
    origin: RECT,
    moved: bool,
}
/// The glass pane slides up from the taskbar and back.
#[derive(Clone, Copy, PartialEq)]
enum Slide {
    Closed,
    Opening(i64),
    Open,
    Closing(i64),
}
struct App {
    home: HWND,
    panel: HWND,
    icon: HICON,
    font: HFONT,
    scale: f32,
    layout: Layout,
    page: Page,
    windows: Vec<HWND>,
    keys: Vec<Option<i64>>,
    visible: Vec<bool>,
    next_check: i64,
    /// Running on battery, so scenery slows down.
    saver: bool,
    /// Nobody touched the PC for a while.
    away: bool,
    /// Nothing is on screen and the caches are empty.
    resting: bool,
    /// When live prices were last looked at.
    pulse: i64,
    market: Option<(String, mpsc::Receiver<Result<market::Quote, String>>)>,
    weather: Option<(String, mpsc::Receiver<Result<weather::Report, String>>)>,
    reports: HashMap<String, weather::Report>,
    fields: Vec<HWND>,
    hits: Hits,
    phits: Hits,
    hover: Option<Action>,
    phover: Option<Action>,
    /// One sample of every built-in widget, kept alive for the gallery.
    previews: Vec<Tile>,
    stage: Stage,
    glass: Stage,
    slide: Slide,
    /// What the pane covers, and the same seen through frosted glass.
    behind: Option<glass::Behind>,
    frosted: Option<Canvas>,
    closed_at: i64,
    rest: RECT,
    toast: i64,
    button: taskbar::Button,
    drag: Option<Drag>,
    locked: bool,
    off: bool,
    has_tray: bool,
    /// The last save failed.
    unsaved: bool,
    job: Option<mpsc::Receiver<Result<Spec, String>>>,
    popup: Option<popup::Popup>,
    /// Unfinished messages, in memory only, and the one being sent.
    drafts: HashMap<String, String>,
    outbox: Option<(String, mpsc::Receiver<Result<(), String>>)>,
    /// The wheel over a stack: last moved, how far, last turn.
    wheeled: (i64, i32, i64),
    /// The address that a click opened last, and when.
    opened: (String, i64),
    /// The start of the last event that a stack brought up.
    nudged: i64,
    /// When something is next due: 1 desktop, 2 saving, 3 gallery, 4 glass pane.
    due: [Option<Instant>; 5],
    /// Milliseconds between two frames of this display.
    beat: u32,
}
/// A gallery card with something in it to look at.
fn sample(k: Kind) -> Tile {
    let mut t = Tile::new(Spec::template(k), false);
    match k {
        Kind::Water => {
            t.anchor = Some(Local::now().date_naive().to_epoch_days() as i64);
            t.count = 5;
            t.from = 5.;
        }
        Kind::Counter => {
            t.count = 12;
            t.from = 12.;
        }
        Kind::Reminders => t.checks = 1,
        Kind::Sketch
        | Kind::News
        | Kind::Mail
        | Kind::Agenda
        | Kind::Calendar
        | Kind::Meeting
        | Kind::Chats
        | Kind::Whatsapp => t.file = "sample".into(),
        k if more::mine(k) => more::sample(&mut t, &Local::now()),
        _ => (),
    }
    t
}
/// The next look of a widget that comes in several.
fn cycle(t: &mut Tile) {
    t.spec.style = (t.spec.style + 1) % custom::styles(&t.spec).len().max(1) as u8;
}
fn clock_ms() -> i64 {
    Local::now().timestamp_millis()
}
unsafe fn run() {
    let exe = std::env::current_exe().unwrap_or_default();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Some(job) = setup::asked(&exe.to_string_lossy(), &args) {
        let code = setup::run(job, args.iter().any(|a| a == "--quiet"));
        std::process::exit(code);
    }
    let existing = FindWindowW(wide(MAIN).as_ptr(), null());
    let quiet = std::env::args().any(|a| a == "--tray");
    if !existing.is_null() {
        if !quiet {
            PostMessageW(existing, OPEN, 0, 0);
        }
        return;
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let layout = match Layout::load() {
        Ok(l) => l,
        Err(err) => {
            message(null_mut(),&format!("Dunes could not read %LOCALAPPDATA%\\Dunes\\layout.json. Your file has been preserved.\n\n{err}"));
            return;
        }
    };
    NIGHT.set(layout.dark);
    let token = startup();
    let icon = logo();
    register(icon);
    let a = work(cursor());
    let (w, h) = (a.right - a.left, a.bottom - a.top);
    let scale = (GetDpiForSystem() as f32 / 96.)
        .min((w - 20) as f32 / WIDTH as f32)
        .min((h - 20) as f32 / HEIGHT as f32)
        .max(0.5);
    let (cw, ch) = (px(WIDTH as _, scale), px(HEIGHT as _, scale));
    let home = window(
        MAIN,
        POINT {
            x: a.left + (w - cw) / 2,
            y: a.top + (h - ch) / 2,
        },
        cw,
        ch,
    );
    let panel = window(PANEL, POINT::default(), 100, 100);
    let font = CreateFontW(
        -px(17., scale),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide("Segoe UI").as_ptr(),
    );
    let hooks = hooks(home);
    WTSRegisterSessionNotification(home, NOTIFY_FOR_THIS_SESSION);
    let notify = RegisterPowerSettingNotification(home, &GUID_CONSOLE_DISPLAY_STATE, 0);
    let mut app = App {
        home,
        panel,
        font,
        icon,
        scale,
        layout,
        page: Page::default(),
        windows: vec![],
        keys: vec![],
        visible: vec![],
        next_check: 0,
        saver: false,
        away: false,
        resting: false,
        pulse: 0,
        market: None,
        weather: None,
        reports: HashMap::new(),
        fields: vec![],
        hits: vec![],
        phits: vec![],
        hover: None,
        phover: None,
        previews: ALL.iter().map(|k| sample(*k)).collect(),
        stage: Stage::default(),
        glass: Stage::default(),
        slide: Slide::Closed,
        behind: None,
        frosted: None,
        closed_at: 0,
        rest: RECT::default(),
        toast: 0,
        button: Default::default(),
        drag: None,
        locked: false,
        off: false,
        has_tray: tray(home, icon, NIM_ADD),
        unsaved: false,
        job: None,
        popup: None,
        drafts: HashMap::new(),
        outbox: None,
        wheeled: (0, 0, 0),
        opened: Default::default(),
        nudged: 0,
        due: [None; 5],
        beat: refresh_time(),
    };
    link::HOME.store(home, std::sync::atomic::Ordering::Relaxed);
    for t in &mut app.layout.tiles {
        t.born = clock_ms();
    }
    app.rebuild();
    startup::sync(!app.layout.manual);
    if !quiet {
        app.open();
    }
    app.tick();
    app.dock();
    let mut m = MSG::default();
    let alarm = Alarm::new();
    'run: loop {
        // Frames and input take turns, so neither can hold up the other.
        for _ in 0..24 {
            if PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) == 0 {
                break;
            }
            if m.message == WM_QUIT {
                break 'run;
            }
            if !app.handle(&m) {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        app.run_due();
        alarm.wait(app.due.iter().flatten().min().copied());
    }
    if app.due[2].is_some() {
        app.save();
    }
    for hook in hooks {
        UnhookWinEvent(hook);
    }
    UnregisterPowerSettingNotification(notify);
    WTSUnRegisterSessionNotification(home);
    tray(home, icon, NIM_DELETE);
    app.button.remove();
    for h in app.windows {
        if !h.is_null() {
            DestroyWindow(h);
        }
    }
    DestroyWindow(panel);
    DestroyWindow(home);
    DestroyIcon(icon);
    DeleteObject(font);
    app.stage.rest();
    app.glass.rest();
    app.behind = None;
    app.frosted = None;
    widgets::relax();
    GdiplusShutdown(token);
}
fn main() {
    unsafe {
        run();
    }
}

impl App {
    /// Run whatever is due by now.
    unsafe fn run_due(&mut self) {
        let now = Instant::now();
        for i in 1..5 {
            if self.due[i].is_some_and(|t| t <= now) {
                self.due[i] = None;
                match i {
                    1 => self.tick(),
                    2 => self.save(),
                    3 => self.frame_home(),
                    _ => self.frame_pane(),
                }
            }
        }
    }
    /// Save soon. A burst of clicks becomes one write, and none of them waits for the disk.
    unsafe fn persist(&mut self) {
        self.due[2] = Some(Instant::now() + Duration::from_millis(300));
    }
    unsafe fn save(&mut self) {
        let Err(err) = self.layout.save() else {
            self.unsaved = false;
            return;
        };
        // Tell it once, then keep trying quietly. The disk may be full only for a while.
        self.due[2] = Some(Instant::now() + Duration::from_secs(30));
        if !self.unsaved {
            self.unsaved = true;
            message(
                self.home,
                &format!("Could not save this layout. Dunes keeps trying.\n{err}"),
            );
        }
    }
    unsafe fn rebuild(&mut self) {
        self.close_popup(true);
        self.drag = None;
        for h in self.windows.drain(..) {
            if !h.is_null() {
                DestroyWindow(h);
            }
        }
        self.layout.tidy();
        self.keys = vec![None; self.layout.tiles.len()];
        self.visible = vec![false; self.keys.len()];
        self.next_check = 0;
        self.glass.sprites.clear();
        self.glass.base = None;
        self.share_reports();
        let s = self.scale;
        let area = work(POINT::default());
        let grown = !self.layout.tall;
        if grown {
            self.layout.tall = true;
            self.make_room();
        }
        let mut taken = vec![];
        for t in &self.layout.tiles {
            if let (false, Some((x, y))) = (t.panel || t.under, t.pos) {
                let (w, h) = size(t, s * t.spec.scale());
                taken.push((x, y, w, h))
            }
        }
        for t in &mut self.layout.tiles {
            if t.panel || t.under {
                self.windows.push(null_mut());
                continue;
            }
            let (w, h) = size(t, s * t.spec.scale());
            let p = if let Some((x, y)) = t.pos {
                let pt = POINT { x, y };
                fit(pt, w, h, work(pt))
            } else {
                let mut point = POINT {
                    x: area.right - w - 20,
                    y: area.top + 18,
                };
                'outer: for col in 0..24 {
                    for row in 0..16 {
                        let x = area.right - w - px(20. + col as f32 * 200., s);
                        let y = area.top + px(18. + row as f32 * 200., s);
                        if x < area.left || y + h > area.bottom {
                            break;
                        }
                        if !taken.iter().any(|&(a, b, u, v)| {
                            x < a.saturating_add(u)
                                && x + w > a
                                && y < b.saturating_add(v)
                                && y + h > b
                        }) {
                            point = POINT { x, y };
                            break 'outer;
                        }
                    }
                }
                fit(point, w, h, area)
            };
            taken.push((p.x, p.y, w, h));
            t.pos = Some((p.x, p.y));
            let h = window(DESK, p, w, h);
            place(h, p);
            self.windows.push(h);
        }
        for i in self.layout.shown() {
            self.layout.keep_together(i);
        }
        if grown {
            self.persist();
        }
        self.frame_pane();
        self.tick();
    }
    /// Mail, calendar and chats became taller. Those that would now cover another widget
    /// look for a new place.
    unsafe fn make_room(&mut self) {
        let spot = |t: &Tile| {
            let (x, y) = t.pos.filter(|_| !t.panel && !t.under)?;
            let (w, h) = size(t, self.scale * t.spec.scale());
            let p = fit(POINT { x, y }, w, h, work(POINT { x, y }));
            Some((p.x, p.y, w, h))
        };
        let tall = |t: &Tile| t.spec.rows() > 1;
        let mut kept: Vec<_> = (self.layout.tiles.iter())
            .filter(|t| !tall(t))
            .filter_map(spot)
            .collect();
        let mut lost = vec![];
        for (i, t) in self
            .layout
            .tiles
            .iter()
            .enumerate()
            .filter(|(_, t)| tall(t))
        {
            let Some(a) = spot(t) else { continue };
            let hit = |b: &(i32, i32, i32, i32)| {
                a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
            };
            if kept.iter().any(hit) {
                lost.push(i);
            } else {
                kept.push(a);
            }
        }
        for i in lost {
            for j in self.layout.mates(i) {
                self.layout.tiles[j].pos = None;
            }
        }
    }
    /// A widget with another shape leaves its stack, and looks for a new place when it
    /// would now cover something.
    fn reshaped(&mut self, i: usize, old: (usize, usize)) {
        if self.layout.tiles[i].spec.shape() == old {
            return;
        }
        if self.layout.tiles[i].stack != 0 {
            self.layout.unstack(i, false);
        }
        let spot = |t: &Tile| {
            let (x, y) = t.pos.filter(|_| !t.panel && !t.under)?;
            let (w, h) = size(t, self.scale * t.spec.scale());
            Some((x, y, w, h))
        };
        let Some(a) = spot(&self.layout.tiles[i]) else {
            return;
        };
        let covers = self.layout.tiles.iter().enumerate().any(|(j, t)| {
            j != i
                && spot(t).is_some_and(|b| {
                    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
                })
        });
        if covers {
            self.layout.tiles[i].pos = None;
        }
    }
    unsafe fn changed(&mut self) {
        // Nobody follows messages any more, so nothing of them stays in memory.
        let follows =
            |t: &Tile| matches!(t.kind(), Kind::Messages | Kind::Whatsapp) && t.count == 1;
        if !self.layout.tiles.iter().any(follows) {
            inbox::forget(true);
        }
        self.rebuild();
        self.persist();
        self.stage.sprites.clear();
        self.draw_home();
    }
    unsafe fn open(&mut self) {
        self.close_pane();
        if IsWindowVisible(self.home) == 0 || IsIconic(self.home) != 0 {
            self.stage.enter(clock_ms());
        }
        ShowWindow(self.home, SW_RESTORE);
        SetForegroundWindow(self.home);
        self.draw_home();
        self.tick();
    }
    /// Say something at the bottom of the gallery.
    fn say(&mut self, text: impl Into<String>) {
        self.page.status = text.into();
        self.toast = clock_ms();
    }
    /// Keep the taskbar button in place and its highlight current.
    unsafe fn dock(&mut self) {
        let open = !matches!(self.slide, Slide::Closed | Slide::Closing(_));
        self.button.sync(self.layout.button, open);
        if self.layout.button == 0 {
            KillTimer(self.home, 5);
        } else {
            SetTimer(self.home, 5, 2000, None);
        }
    }
    unsafe fn toggle_pane(&mut self) {
        // The click that closed the pane must not open it again.
        if clock_ms() - self.closed_at < 250 {
            return;
        }
        match self.slide {
            Slide::Closed | Slide::Closing(_) => self.open_pane(),
            _ => self.close_pane(),
        }
    }
    fn room(&self) -> (f32, f32) {
        let a = self.rest;
        (
            (a.right - a.left) as f32 / self.scale - 24.,
            (a.bottom - a.top) as f32 / self.scale - 24.,
        )
    }
    unsafe fn open_pane(&mut self) {
        let ms = clock_ms();
        let p = cursor();
        self.rest = above_bar(p);
        let g = gallery::pane(&self.layout, self.room());
        let (w, h) = (px(g.w, self.scale), px(g.h, self.scale));
        let a = self.rest;
        // Rise above whatever was clicked, kept on screen.
        let x = (p.x - w / 2).clamp(a.left + 12, (a.right - w - 12).max(a.left + 12));
        let y = a.bottom - h - 12;
        self.rest = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        self.glass.enter(ms + 60);
        self.slide = Slide::Opening(ms);
        self.phover = None;
        // The sample reaches below the pane, where it starts its slide.
        ShowWindow(self.panel, SW_HIDE);
        windows_sys::Win32::Graphics::Dwm::DwmFlush();
        let m = above_bar(p);
        self.behind = taskbar::transparency().then(|| {
            glass::Behind::look(RECT {
                bottom: m.bottom + px(70., self.scale),
                ..m
            })
        });
        self.frosted = None;
        SetWindowPos(
            self.panel,
            HWND_TOPMOST,
            x,
            y + 46,
            w,
            h,
            SWP_HIDEWINDOW | SWP_NOACTIVATE,
        );
        self.next_check = 0;
        self.tick();
        self.frame_pane();
        ShowWindow(self.panel, SW_SHOW);
        SetForegroundWindow(self.panel);
        self.frame_pane();
        self.dock();
    }
    unsafe fn close_pane(&mut self) {
        if matches!(self.slide, Slide::Opening(_) | Slide::Open) {
            self.slide = Slide::Closing(clock_ms());
            self.closed_at = clock_ms();
            self.frame_pane();
            self.dock();
        }
    }
    unsafe fn pane_visible(&self) -> bool {
        self.slide != Slide::Closed
    }
    /// Ready a tile for painting with current machine readings.
    fn prime(t: &mut Tile) {
        social::glide(t, clock_ms());
        if matches!(t.kind(), Kind::CpuDog | Kind::Custom | Kind::Community) {
            vitals::get(|v| {
                t.load = v.cpu;
                if t.page == 0 && t.spec.motion != Motion::Still {
                    t.phase = (v.stride % 1000.) as f32;
                }
            });
        }
    }
    /// Paint a card if its content changed. Returns the delay until its next frame.
    fn refresh(
        sprite: &mut Sprite,
        t: &mut Tile,
        scale: f32,
        now: &chrono::DateTime<Local>,
        slowest: u32,
        hold: bool,
    ) -> (bool, u32) {
        let ms = now.timestamp_millis();
        let settling = widgets::settling(t, ms);
        let every = if settling {
            16
        } else {
            let i = t.interval(now);
            if i < 1000 {
                i.max(slowest)
            } else {
                i
            }
        };
        let key = if settling {
            -ms
        } else if every < 1000 {
            ms / every as i64
        } else {
            t.key(now)
        };
        let fresh = sprite.card.as_ref().is_none_or(|(k, _)| *k != key && !hold);
        if fresh {
            Self::prime(t);
            sprite.card = Some((key, widgets::card(t, scale, now)));
        }
        (fresh, every)
    }
    unsafe fn draw_home(&mut self) {
        self.stage.base = None;
        self.frame_home();
    }
    /// Compose one frame of the gallery and schedule the next.
    unsafe fn frame_home(&mut self) {
        let begun = Instant::now();
        self.due[3] = None;
        if IsWindowVisible(self.home) == 0 || IsIconic(self.home) != 0 || self.locked || self.off {
            return;
        }
        let now = Local::now();
        let ms = now.timestamp_millis();
        let s = self.scale;
        let front = GetForegroundWindow() == self.home;
        vitals::sample(ms);
        let (w, h) = (px(WIDTH as _, s), px(HEIGHT as _, s));
        let mut out = self
            .stage
            .out
            .take()
            .unwrap_or_else(|| Canvas::new(w, h, s));
        if self.stage.base.is_none() {
            let mut base = Canvas::new(w, h, s);
            self.hits = gallery::chrome(&mut base, &self.page, &self.layout, self.hover);
            self.stage.base = Some(base);
        }
        out.copy_from(self.stage.base.as_ref().unwrap());
        self.hits.retain(|(r, a)| {
            !(r[1] >= 0. && r[0] >= gallery::LEFT && r[2] < 0.)
                && !matches!(
                    a,
                    Add(_) | Installed(_) | Manage(_) | Taskbar(_) | Link(..) | Coffee | Source
                )
                && (*a != TogglePanel)
        });
        let mut wait = u32::MAX;
        if let Some(e) = &mut self.page.editor {
            let (cx, cy, zoom) = gallery::preview_spot(e);
            let t = &mut e.preview;
            Self::prime(t);
            let card = widgets::card(t, s * zoom, &now);
            out.over(
                &card,
                px(cx + gallery::SHEET.0, s) - card.width / 2,
                px(cy + gallery::SHEET.1, s) - card.height / 2,
                1.,
            );
            let settling = ms - t.transition < widgets::SETTLE;
            wait = if settling {
                16
            } else {
                t.interval(&now).max(40)
            };
        } else if self.page.tab == ABOUT {
            let age = ms - self.stage.entered;
            wait = about::paint(&mut out, &mut self.hits, self.hover, ms, age);
            wait = self.paint_toast(&out, ms).min(wait);
        } else if self.page.tab == ACCOUNTS {
            let mut all = self.layout.tiles.iter();
            let on = all.any(|t| t.kind() == Kind::Whatsapp && t.count == 1);
            connect::LISTEN.store(on, std::sync::atomic::Ordering::Relaxed);
            let every = connect::paint(&mut out, &mut self.hits, self.hover, ms);
            wait = every.max(if self.saver { 33 } else { 12 });
            wait = self.paint_toast(&out, ms).min(wait);
        } else {
            let slots = gallery::list(&self.page, &self.layout);
            let view = HEIGHT as f32 - gallery::TOP;
            let dt = self
                .stage
                .advance(ms, gallery::extent(&slots, &self.page) - view);
            let moving = self.stage.moving(ms, slots.len());
            if moving {
                wait = 12;
            }
            let top = gallery::TOP - self.stage.scroll;
            SaveDC(out.dc);
            IntersectClipRect(out.dc, 0, px(gallery::TOP - 6., s), w, h);
            let mut order = 0;
            if gallery::banner(&self.page) && top + gallery::HERO > gallery::TOP - 10. {
                let (o, dy) = self.stage.entrance(ms, order);
                order += 1;
                let key = ms / 33;
                let sprite = self.stage.sprites.entry(gallery::BANNER).or_default();
                if sprite.card.as_ref().is_none_or(|(k, _)| *k != key) {
                    let c = gallery::hero(self.page.tab, &self.layout, &now, s);
                    sprite.card = Some((key, c));
                }
                sprite.draw(&out, gallery::LEFT, top + dy + 2., s, o);
                for ([x, y, w, h], a) in gallery::hero_hits() {
                    self.hits.push(([x + gallery::LEFT, y + top + 2., w, h], a));
                }
                wait = wait.min(33);
            }
            for slot in &slots {
                let (x, y) = (gallery::LEFT + slot.x, top + slot.y + 4.);
                if y > HEIGHT as f32 + 24. || y + slot.height + 70. < gallery::TOP {
                    self.stage.sprites.remove(&slot.id);
                    continue;
                }
                let (o, dy) = self.stage.entrance(ms, order);
                order += 1;
                let a = gallery::action(&self.page, slot.id);
                let hot = self.hover == Some(a);
                let mut spare;
                let t = if self.page.tab != 0 {
                    &mut self.layout.tiles[slot.id]
                } else if slot.id < ALL.len() {
                    &mut self.previews[slot.id]
                } else {
                    spare = Tile::new(self.layout.installed[slot.id - ALL.len()].clone(), false);
                    &mut spare
                };
                let sprite = self.stage.sprites.entry(slot.id).or_default();
                if sprite.hover(hot, dt) {
                    wait = wait.min(12);
                }
                let look = hot as u64 | (NIGHT.get() as u64) << 1;
                if sprite.under.as_ref().is_none_or(|(k, _)| *k != look) {
                    let label = if self.page.tab == 0 && t.kind() != Kind::Community {
                        t.kind().name()
                    } else {
                        &t.spec.title
                    };
                    sprite.under = Some((
                        look,
                        gallery::under(
                            (slot.width, slot.height),
                            label,
                            self.page.tab == 0,
                            hot,
                            s,
                        ),
                    ));
                }
                // The card under the pointer is fluid. The others keep a calmer pace.
                let slowest = match (self.saver, hot) {
                    (true, _) => 50,
                    (_, true) => 16,
                    _ => 33,
                };
                let (_, every) =
                    Self::refresh(sprite, t, s, &now, slowest, moving && !hot && o > 0.);
                wait = wait.min(every);
                sprite.draw(&out, x, y + dy, s, o);
                let (y0, y1) = (y.max(gallery::TOP), y + slot.height + 40.);
                if y1 > y0 {
                    self.hits.push(([x, y0, slot.width, y1 - y0], a));
                }
            }
            RestoreDC(out.dc, -1);
            // A slim thumb shows how much more there is.
            let all = gallery::extent(&slots, &self.page);
            if all > view {
                let len = view * view / all;
                let y = gallery::TOP + (view - len - 12.) * self.stage.scroll / (all - view);
                out.rect(
                    1229.,
                    y,
                    4.,
                    len,
                    2.,
                    if NIGHT.get() { 0x38ffffff } else { 0x30101a38 },
                );
            }
            wait = wait.min(self.paint_toast(&out, ms));
        }
        blit(self.home, &out, 0, 0);
        self.stage.out = Some(out);
        if front && wait != u32::MAX {
            self.due[3] = Some(begun + Duration::from_millis(wait.max(self.beat) as u64));
        } else if wait < 40 {
            self.due[3] = Some(begun + Duration::from_millis(self.beat as u64));
        }
    }
    /// The message at the bottom, while there is one.
    fn paint_toast(&self, out: &Canvas, ms: i64) -> u32 {
        let age = ms - self.toast;
        if self.page.status.is_empty() || age >= 3600 {
            return u32::MAX;
        }
        let s = self.scale;
        let t = age as f32;
        let k = ease_out(t / 320.) * (1. - smooth(3300., 3600., t));
        let c = gallery::toast(&self.page.status, s);
        let x = px(gallery::LEFT + 490., s) - c.width / 2;
        out.over(&c, x, px(HEIGHT as f32 - 84. + 26. * (1. - k), s), k);
        if (320..3250).contains(&age) {
            80
        } else {
            12
        }
    }
    /// Compose one frame of the glass pane and schedule the next.
    unsafe fn frame_pane(&mut self) {
        let begun = Instant::now();
        self.due[4] = None;
        let now = Local::now();
        let ms = now.timestamp_millis();
        let s = self.scale;
        let shift = match self.slide {
            Slide::Closed => return,
            Slide::Opening(at) => {
                let t = (ms - at) as f32 / 300.;
                if t >= 1. {
                    self.slide = Slide::Open;
                }
                46. * (1. - ease_out(t))
            }
            Slide::Open => 0.,
            Slide::Closing(at) => {
                let t = (ms - at) as f32 / 130.;
                if t >= 1. {
                    self.slide = Slide::Closed;
                    ShowWindow(self.panel, SW_HIDE);
                    self.glass.rest();
                    self.behind = None;
                    self.frosted = None;
                    self.tick();
                    return;
                }
                60. * t * t
            }
        };
        let r = self.rest;
        SetWindowPos(
            self.panel,
            HWND_TOPMOST,
            r.left,
            r.top + px(shift, s),
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let sliding = self.slide != Slide::Open;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        vitals::sample(ms);
        let room = (w as f32 / s, h as f32 / s);
        let g = gallery::pane(&self.layout, room);
        let out = self
            .glass
            .out
            .take()
            .unwrap_or_else(|| Canvas::new(w, h, s));
        let fresh = self.glass.base.is_none();
        if fresh {
            let mut base = Canvas::new(w, h, s);
            let full = gallery::Pane {
                w: room.0,
                h: room.1,
                ..gallery::pane(&self.layout, room)
            };
            self.phits = gallery::sheet(&mut base, &self.layout, &full, &now, self.phover);
            self.glass.base = Some(base);
        }
        self.phits.retain(|(_, a)| !matches!(a, Use(_)));
        let view = room.1 - gallery::HEAD;
        let dt = self.glass.advance(ms, g.extent - view);
        let moving = self.glass.moving(ms, g.slots.len());
        let mut dirty = fresh || moving || sliding;
        let mut wait = if moving || sliding { 10 } else { u32::MAX };
        let mut scene = vec![];
        for (n, slot) in g.slots.iter().enumerate() {
            let (x, y) = (
                gallery::PAD + slot.x,
                gallery::HEAD + slot.y - self.glass.scroll,
            );
            if y > room.1 + 20. || y + slot.height + 20. < gallery::HEAD {
                self.glass.sprites.remove(&slot.id);
                continue;
            }
            let hot = self.phover == Some(Use(slot.id));
            let sprite = self.glass.sprites.entry(slot.id).or_default();
            if sprite.hover(hot, dt) {
                wait = wait.min(12);
                dirty = true;
            }
            if sprite.under.is_none() {
                sprite.under = Some((0, stage::shadow(slot.width, slot.height, 0., s, 1.5)));
            }
            let t = &mut self.layout.tiles[slot.id];
            let (changed, every) =
                Self::refresh(sprite, t, s, &now, if self.saver { 50 } else { 16 }, false);
            dirty |= changed;
            wait = wait.min(every);
            let (o, dy) = self.glass.entrance(ms, n);
            scene.push((slot.id, x, y + dy, o));
            let y0 = y.max(gallery::HEAD);
            self.phits.push((
                [x, y0, slot.width, (y + slot.height - y0).max(0.)],
                Use(slot.id),
            ));
        }
        if dirty {
            let frosted = self.frosted.get_or_insert_with(|| {
                let strip = RECT {
                    bottom: r.bottom + px(64., s),
                    ..r
                };
                match &self.behind {
                    Some(b) => b.frost(strip, s, NIGHT.get()),
                    None => {
                        let c = Canvas::new(w, h + px(64., s), s);
                        let col = if NIGHT.get() { 0xff1c202c } else { 0xffeaeef5 };
                        c.rect(-2., -2., w as f32 + 4., h as f32 + 99., 0., col);
                        c
                    }
                }
            });
            // The blur belongs to the screen, so it stays put while the pane slides.
            out.over(frosted, 0, -px(shift, s), 1.);
            out.over(self.glass.base.as_ref().unwrap(), 0, 0, 1.);
            SaveDC(out.dc);
            IntersectClipRect(out.dc, 0, px(gallery::HEAD - 10., s), w, h);
            for (id, x, y, o) in scene {
                self.glass.sprites[&id].draw(&out, x, y, s, o);
            }
            RestoreDC(out.dc, -1);
            if g.extent > view {
                let len = view * view / g.extent;
                let k = self.glass.scroll / (g.extent - view);
                let y = gallery::HEAD + (view - len - 12.) * k;
                let col = if NIGHT.get() { 0x50ffffff } else { 0x40101a38 };
                out.rect(room.0 - 10., y, 4., len, 2., col);
            }
            blit(self.panel, &out, 0, 0);
        }
        self.glass.out = Some(out);
        if wait != u32::MAX && !self.locked && !self.off {
            self.due[4] = Some(begun + Duration::from_millis(wait.max(self.beat) as u64));
        }
    }
    /// The city that widgets without one of their own fall back to.
    fn city(&self) -> Option<String> {
        self.layout
            .tiles
            .iter()
            .filter(|t| t.kind().outdoors())
            .min_by_key(|t| t.kind() != Kind::Weather)
            .filter(|t| !t.spec.text.is_empty())
            .or_else(|| {
                self.layout
                    .tiles
                    .iter()
                    .find(|t| t.kind().outdoors() && !t.spec.text.is_empty())
            })
            .map(|t| t.spec.text.clone())
    }
    /// Hand the latest forecasts to every widget that watches the same city.
    fn share_reports(&mut self) {
        let main = self.city();
        let editor = self.page.editor.as_mut().map(|e| &mut e.preview);
        for t in self
            .layout
            .tiles
            .iter_mut()
            .chain(&mut self.previews)
            .chain(editor)
            .filter(|t| t.kind().outdoors())
        {
            let city = if t.spec.text.is_empty() {
                main.as_ref()
            } else {
                Some(&t.spec.text)
            };
            t.forecast = city
                .and_then(|c| self.reports.get(c))
                .cloned()
                .unwrap_or_default();
        }
        if let Some(r) = main.and_then(|c| self.reports.get(&c)) {
            let here = Local::now().offset().local_minus_utc() as i64;
            if !r.city.is_empty() && r.offset == here {
                sky::SUN.set((r.rise, r.set));
            }
        }
    }
    // UI timers only sample visible data. A running countdown always schedules its end
    // even if the tile is currently off-screen or the panel is closed.
    unsafe fn tick(&mut self) {
        let begun = Instant::now();
        let now = Local::now();
        let ms = now.timestamp_millis();
        let check = ms >= self.next_check;
        if check {
            self.next_check = ms + 750;
            let mut b = SYSTEM_POWER_STATUS::default();
            self.saver = GetSystemPowerStatus(&mut b) != 0 && b.ACLineStatus == 0;
            self.away = idle() > 300_000;
            // Right after sign-in the taskbar may not be ready for an icon yet.
            if !self.has_tray {
                self.has_tray = tray(self.home, self.icon, NIM_ADD);
            }
        }
        let mut delay = if self.has_tray { u32::MAX } else { 2000 };
        let mut refresh = None;
        let mut ticker = None;
        let mut changed = false;
        let mut rang = None;
        let active = !self.locked && !self.off;
        let pane_open = active && self.pane_visible();
        let gallery = active && IsWindowVisible(self.home) != 0 && IsIconic(self.home) == 0;
        let main = self.city();
        let mut caches = pane_open || gallery;
        let due = |reports: &HashMap<String, weather::Report>, city: &str| {
            reports
                .get(city)
                .is_none_or(|r| now.timestamp() - r.updated > 900)
        };
        // Once a second, live prices come in and the stream learns what is on screen.
        let pulse = active && ms - self.pulse >= 950;
        let mut follow = vec![];
        let news = if pulse { ticks::news() } else { vec![] };
        let mut moved = false;
        for (i, t) in self.layout.tiles.iter_mut().enumerate() {
            if t.was.0.is_some() {
                if ms - t.transition > 400 {
                    t.was = Snap::default();
                } else {
                    delay = delay.min(450);
                }
            }
            if t.kind() == Kind::Reminders && t.checks != 0 {
                changed |= todo::sweep(t, ms);
                delay = delay.min(90);
            }
            if ledger::ended(t, now.timestamp()) {
                changed = true;
                rang = Some(i);
                self.keys[i] = None;
                windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
            }
            if let (Kind::Focus, Some(end)) = (t.kind(), t.anchor) {
                let left = end.saturating_sub(now.timestamp());
                delay = delay.min((left.clamp(0, 3600) * 1000) as u32);
            }
            if let (Kind::Timer, Some(end)) = (t.kind(), t.anchor) {
                if end <= now.timestamp() {
                    t.anchor = None;
                    t.paused = 0;
                    changed = true;
                    rang = Some(i);
                    windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
                } else {
                    delay =
                        delay.min((end.saturating_sub(now.timestamp()).min(3600) * 1000) as u32);
                }
            }
            if !active {
                continue;
            }
            if t.under {
                // A hidden meeting still has to know when it matters.
                if t.kind() == Kind::Meeting && !self.resting {
                    link::want(ms, link::EVENTS);
                    delay = delay.min(30000);
                }
                continue;
            }
            let h = self.windows[i];
            let shown = pane_open && (t.panel || !self.layout.pane_only);
            if !t.panel {
                if check {
                    if IsIconic(h) != 0 {
                        ShowWindow(h, SW_SHOWNOACTIVATE);
                    }
                    self.visible[i] = exposed(h);
                }
                if !self.visible[i] {
                    delay = delay.min(4000);
                }
            }
            let seen = !t.panel && self.visible[i];
            if !seen && !shown {
                continue;
            }
            caches = true;
            if t.kind() == Kind::Music {
                media::want(ms);
            }
            if t.kind() == Kind::Messages && t.count == 1 {
                inbox::want(ms, true);
            }
            if t.kind() == Kind::Whatsapp && t.count == 1 {
                inbox::want(ms, false);
                delay = delay.min(6000);
            }
            let parts = social::needs(t);
            if parts != 0 {
                link::want(ms, parts);
                delay = delay.min(30000);
            }
            if t.kind() == Kind::News {
                news::want(t, now.timestamp());
                delay = delay.min(30000);
            }
            if online::mine(t.kind()) {
                online::want(t, now.timestamp());
                changed |= online::remember(t, &now);
                delay = delay.min(15000);
            }
            if t.kind() == Kind::Quote && daily::automatic(t) {
                daily::want(&now);
            }
            if t.kind() == Kind::Stocks {
                let secs = now.timestamp();
                if pulse {
                    for tick in &news {
                        if let Some(q) = t.quotes.get_mut(&tick.symbol) {
                            moved |= q.hear(tick, ms);
                        }
                        if t.quote.hear(tick, ms) {
                            self.keys[i] = None;
                        }
                    }
                    follow.extend(
                        t.quotes
                            .iter()
                            .filter(|(_, q)| q.trades(secs))
                            .map(|(s, _)| s.clone()),
                    );
                }
                if t.quote.begin(secs) {
                    t.transition = ms;
                    self.keys[i] = None;
                }
                delay = delay.min(t.quote.pause(secs));
                if self.market.is_none() && ticker.is_none() {
                    ticker = market::wanted(t, secs);
                }
            }
            if t.kind().outdoors() {
                delay = delay.min(60000);
                let city = if t.spec.text.is_empty() {
                    main.as_deref()
                } else {
                    Some(t.spec.text.as_str())
                };
                if let Some(c) = city {
                    if self.weather.is_none() && refresh.is_none() && due(&self.reports, c) {
                        refresh = Some(c.to_string());
                    }
                }
            }
            if !seen {
                continue;
            }
            if matches!(
                t.kind(),
                Kind::CpuDog
                    | Kind::Cpu
                    | Kind::Memory
                    | Kind::Rings
                    | Kind::Battery
                    | Kind::Network
                    | Kind::Custom
                    | Kind::Community
            ) {
                vitals::sample(ms);
            }
            let still = t.spec.motion == Motion::Still;
            let birth = ms - t.born;
            let born = !still && (0..420).contains(&birth);
            let settling = widgets::settling(t, ms);
            let mut interval = if born || settling {
                16
            } else {
                t.interval(&now)
            };
            if self.saver && interval < 1000 && !settling && !born {
                interval = interval.max(50);
            }
            // One picture a second is plenty while nobody is there. Any input wakes it.
            if self.away && interval < 1000 && !settling && !born {
                interval = 999;
            }
            let key = if born || settling {
                -ms
            } else if interval < 1000 {
                ms / interval as i64
            } else {
                t.key(&now)
            };
            if self.keys[i] != Some(key) {
                Self::prime(t);
                let o = if born {
                    ease_out(birth as f32 / 400.)
                } else {
                    1.
                };
                draw_tile(h, t, self.scale * t.spec.scale(), &now, o);
                self.keys[i] = Some(key);
            }
            if interval != u32::MAX {
                let step = if interval < 1000 {
                    interval - (ms % interval as i64) as u32
                } else {
                    interval - now.timestamp_subsec_millis()
                };
                delay = delay.min(step.max(12));
            }
        }
        if gallery {
            if GetForegroundWindow() == self.home && self.page.editor.is_none() {
                media::want(ms);
                delay = delay.min(2000);
            }
            if let Some(c) = &main {
                if self.weather.is_none() && refresh.is_none() && due(&self.reports, c) {
                    refresh = Some(c.clone());
                }
            }
        }
        if !caches && !self.resting {
            widgets::relax();
            trim();
        }
        self.resting = !caches;
        if active && self.market.is_none() && ticker.is_none() && GetForegroundWindow() == self.home
        {
            if let Some(e) = self
                .page
                .editor
                .as_ref()
                .filter(|e| e.form && e.spec.kind == Kind::Stocks)
            {
                let id = market::symbol(&e.preview);
                delay = delay.min(30000);
                if e.preview.quote.due(id, now.timestamp()) {
                    ticker = Some(id.to_owned());
                }
            }
        }
        if gallery {
            if let Some(e) = (self.page.editor.as_mut()).filter(|e| e.form) {
                if e.preview.kind() == Kind::News {
                    news::want(&mut e.preview, now.timestamp());
                    delay = delay.min(30000);
                }
            }
        }
        if pulse {
            self.pulse = ms;
            ticks::follow(follow);
            if moved {
                self.draw_popup();
            }
        }
        if let Some(id) = ticker {
            let (tx, rx) = mpsc::channel();
            self.market = Some((id.clone(), rx));
            let home = self.home as usize;
            std::thread::spawn(move || {
                if tx.send(market::fetch(&id)).is_ok() {
                    PostMessageW(home as HWND, WM_APP + 11, 0, 0);
                }
            });
        }
        if let Some(city) = refresh {
            let (tx, rx) = mpsc::channel();
            self.weather = Some((city.clone(), rx));
            let home = self.home as usize;
            std::thread::spawn(move || {
                if tx.send(weather::fetch(&city)).is_ok() {
                    PostMessageW(home as HWND, WEATHER_READY, 0, 0);
                }
            });
        }
        if changed {
            self.persist();
            if pane_open {
                self.frame_pane();
            }
            if gallery && self.page.editor.is_none() {
                self.frame_home();
            }
        }
        self.due[1] = None;
        if active {
            self.suggest(now.timestamp(), rang);
            if let Some(next) = self.due[1].take() {
                // The stack just turned and knows when its next frame is due.
                delay = delay.min(next.saturating_duration_since(begun).as_millis() as u32);
            }
        }
        if delay != u32::MAX {
            self.due[1] = Some(begun + Duration::from_millis(delay.max(4) as u64 + 1));
        }
    }
    unsafe fn clear(&mut self) {
        for field in self.fields.drain(..) {
            DestroyWindow(field);
        }
        self.job = None;
        self.page.editor = None;
        self.page.status.clear();
        self.hover = None;
    }
    unsafe fn form(&mut self, prompt: &str) {
        for field in self.fields.drain(..) {
            DestroyWindow(field);
        }
        let e = self.page.editor.as_ref().unwrap();
        let spec = &e.spec;
        let h = self.home;
        let f = self.font;
        let s = self.scale;
        if e.form {
            if e.look {
                return self.draw_home();
            }
            self.fields
                .push(edit(h, f, s, 259., false, false, &spec.title));
            if custom::field_label(spec).is_some() {
                let second = match spec.kind {
                    Kind::Timer => spec.minutes.to_string(),
                    Kind::Focus => format!("{} / {}", spec.minutes, spec.text),
                    Kind::Custom => spec.script.replace('\n', "\r\n"),
                    _ => spec.text.clone(),
                };
                self.fields.push(edit(
                    h,
                    f,
                    s,
                    343.,
                    spec.kind == Kind::Custom,
                    false,
                    &second,
                ));
            }
            self.fields
                .push(edit(h, f, s, 501., false, false, &spec.color));
        } else {
            self.fields.push(edit(h, f, s, 298., true, false, prompt));
            if e.provider >= 2 {
                self.fields.push(edit(h, f, s, 468., false, true, ""));
            }
        }
        if e.form && matches!(spec.kind, Kind::Weather | Kind::Stocks | Kind::News) {
            SetFocus(self.fields[1]);
        } else {
            SetFocus(self.fields[0]);
        }
        self.draw_home();
        self.tick();
    }
    unsafe fn editor(&mut self, index: Option<usize>) {
        self.clear();
        let spec = index
            .map(|i| self.layout.tiles[i].spec.clone())
            .unwrap_or_else(|| Spec::template(Kind::Custom));
        let mut draft = index
            .map(|i| self.layout.tiles[i].clone())
            .unwrap_or_else(|| Tile::new(spec.clone(), false));
        draft.was = Snap::default();
        draft.transition = 0;
        self.page.editor = Some(Editor {
            panel: index.map_or(self.page.panel, |i| self.layout.tiles[i].panel),
            preview: draft,
            look: false,
            scale: self.scale,
            index,
            spec,
            form: index.is_some(),
            busy: false,
            provider: 0,
        });
        self.open();
        self.share_reports();
        self.form("");
    }
    unsafe fn read_form(&mut self) -> Result<Spec, String> {
        let mut spec = self.page.editor.as_ref().unwrap().spec.clone();
        if self.fields.is_empty() {
            return spec.validate();
        }
        spec.title = value(self.fields[0]);
        spec.color = value(*self.fields.last().unwrap());
        if self.fields.len() == 3 {
            let v = value(self.fields[1]);
            match spec.kind {
                Kind::Timer => spec.minutes = v.parse().unwrap_or(0),
                Kind::Focus => {
                    let (work, rest) = v.split_once('/').unwrap_or((&v, "5"));
                    spec.minutes = work.trim().parse().unwrap_or(0);
                    spec.text = rest.trim().into();
                }
                Kind::Custom => spec.script = v.replace("\r\n", "\n"),
                _ => spec.text = v,
            }
        }
        spec.validate()
    }
    unsafe fn preview(&mut self, res: Result<Spec, String>) {
        let Some(e) = self.page.editor.as_mut() else {
            return;
        };
        e.busy = false;
        match res {
            Ok(s) => {
                if s.kind != e.spec.kind
                    || s.text != e.spec.text
                    || s.script != e.spec.script
                    || s.minutes != e.spec.minutes
                    || !e.form
                {
                    e.preview = Tile::new(s.clone(), false)
                } else {
                    e.preview.spec = s.clone();
                }
                e.spec = s;
                e.form = true;
                self.share_reports();
                self.page.status = "Review your widget before saving.".into();
                self.form("");
            }
            Err(err) => {
                self.page.status = err;
                self.draw_home();
            }
        }
    }
    unsafe fn generate(&mut self) {
        let Some(e) = self.page.editor.as_ref() else {
            return;
        };
        if e.busy {
            return;
        }
        if e.form {
            let result = self.read_form();
            self.preview(result);
            return;
        }
        let provider = e.provider;
        let prompt = value(self.fields[0]);
        if provider < 2 {
            self.preview(creator::generate(provider, &prompt, ""));
            return;
        }
        let key = value(self.fields[1]);
        SetWindowTextW(self.fields[1], wide("").as_ptr());
        let home = self.home as usize;
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.page.editor.as_mut().unwrap().busy = true;
        self.page.status = "Waiting for the provider…".into();
        std::thread::spawn(move || {
            let result = creator::generate(provider, &prompt, &key);
            if tx.send(result).is_ok() {
                PostMessageW(home as HWND, ANSWER, 0, 0);
            }
        });
        self.draw_home()
    }
    unsafe fn save_form(&mut self) {
        let s = match self.read_form() {
            Ok(s) => s,
            Err(err) => {
                self.page.status = err;
                self.draw_home();
                return;
            }
        };
        let index = self.page.editor.as_ref().unwrap().index;
        self.clear();
        if let Some(i) = index {
            let t = &mut self.layout.tiles[i];
            let old = t.spec.shape();
            if t.kind() != s.kind
                || t.spec.minutes != s.minutes
                || t.spec.text != s.text
                || t.spec.script != s.script
            {
                let mut new = Tile::new(s, t.panel);
                new.pos = t.pos;
                (new.stack, new.under, new.count) = (t.stack, t.under, 0);
                if new.kind() == Kind::Whatsapp {
                    new.count = t.count;
                }
                // Records stay when only the words around them change.
                let same = !online::mine(new.kind()) || new.spec.text == t.spec.text;
                if new.kind() == t.kind() && more::mine(new.kind()) && same {
                    (new.log, new.count) = (std::mem::take(&mut t.log), t.count);
                }
                *t = new
            } else {
                t.spec = s
            }
            self.reshaped(i, old);
            let size = self.layout.tiles[i].spec.size;
            for j in self.layout.mates(i) {
                self.layout.tiles[j].spec.size = size;
            }
            self.say("Changes saved");
            self.changed();
            if !self.windows[i].is_null() {
                let r = rect(self.windows[i]);
                place(
                    self.windows[i],
                    POINT {
                        x: r.left,
                        y: r.top,
                    },
                );
            }
        } else {
            self.add(s)
        }
    }
    /// A widget in the shape and the world that are chosen in the gallery.
    fn dressed(&self, s: Spec) -> Spec {
        let mut s = s.shaped(self.page.form);
        s.world = self.page.world;
        s
    }
    unsafe fn add(&mut self, s: Spec) {
        let name = s.kind.name();
        let mut tile = Tile::new(s, self.page.panel);
        if tile.kind() == Kind::Photos {
            if let Some(file) = choose_photo(self.home) {
                tile.file = file;
            }
        }
        tile.born = clock_ms();
        self.say(format!(
            "{name} added to your {}",
            if tile.panel { "glass pane" } else { "desktop" }
        ));
        if matches!(
            tile.kind(),
            Kind::Picture | Kind::Lights | Kind::Pairs | Kind::Dice
        ) {
            tile.board
                .restart(tile.spec.kind, Local::now().timestamp_millis() as u32);
        }
        self.layout.tiles.push(tile);
        self.rebuild();
        self.persist();
        self.stage.base = None;
        self.frame_home();
    }
    unsafe fn interact(&mut self, i: usize, x: f32, y: f32) {
        let t = &mut self.layout.tiles[i];
        let near = |p: (f32, f32), r: f32| (x - p.0).hypot(y - p.1) < r;
        match t.kind() {
            Kind::Stocks if near(market::plus_at(t), 22.) => return self.ask_symbol(i),
            Kind::Reminders if near(todo::plus(t), 20.) => return self.ask_task(i),
            Kind::Sketch => return self.ask_drawing(i),
            Kind::News => {
                if let Some(address) = news::address(t, x, y) {
                    // A double click opens the article once.
                    let ms = clock_ms();
                    if ms - t.transition > 500 {
                        t.transition = ms;
                        launch(&address);
                    }
                    return;
                }
            }
            Kind::Messages => {
                if let Some(address) = inbox::click(t) {
                    launch(address);
                }
            }
            Kind::Mail | Kind::Agenda | Kind::Meeting | Kind::Chats | Kind::Whatsapp => {
                match social::click(t, x, y, Local::now().timestamp()) {
                    social::Go::Nothing => (),
                    social::Go::Open(address) => {
                        // A double click opens it once.
                        let ms = clock_ms();
                        if self.opened.0 != address || ms - self.opened.1 > 700 {
                            launch(&address);
                        }
                        self.opened = (address, ms);
                    }
                    social::Go::Write(to) => self.ask_words(i, to),
                    social::Go::Accounts => {
                        self.action(Tab(ACCOUNTS));
                        self.open();
                    }
                    social::Go::Listen => {
                        t.count = 1;
                        if let Some(address) = inbox::listen() {
                            launch(address);
                        }
                        self.persist();
                        self.keys[i] = None;
                        self.tick();
                        self.frame_pane();
                    }
                }
                return;
            }
            k if more::mine(k) => match more::press(t, x, y, &Local::now()) {
                more::Press::Nothing => (),
                more::Press::Ask(what) => return self.ask_line(i, what),
                more::Press::Print => return self.print_invoice(i),
                more::Press::Open(address) => {
                    // A double click opens it once.
                    let ms = clock_ms();
                    if self.opened.0 != address || ms - self.opened.1 > 700 {
                        launch(&address);
                    }
                    self.opened = (address, ms);
                    return;
                }
            },
            _ => (),
        }
        let now = Local::now();
        let scale = if self.windows[i].is_null() {
            self.scale
        } else {
            self.scale * t.spec.scale()
        };
        if t.kind() == Kind::Calendar {
            calendar::settle(t, now.timestamp_millis());
        }
        if widgets::melts(t.kind()) && t.spec.motion != Motion::Still {
            Self::prime(t);
            t.was = Snap(Some(std::rc::Rc::new(widgets::card(t, scale, &now))));
        }
        t.transition = now.timestamp_millis();
        t.roll = 0.;
        Self::activate(t, x, y);
        self.persist();
        self.next_check = 0;
        self.keys[i] = None;
        self.tick();
        self.frame_pane();
    }
    /// Write the invoice to the documents of this account and show it there.
    unsafe fn print_invoice(&mut self, i: usize) {
        let t = &mut self.layout.tiles[i];
        let name = format!("Invoice {:04}", t.count.clamp(0, 9998) + 1);
        let made = ledger::pdf(t, &Local::now()).and_then(|data| save_document(&name, &data));
        match made {
            Ok(path) => {
                t.page = 1;
                t.transition = clock_ms();
                self.persist();
                self.next_check = 0;
                self.keys[i] = None;
                self.tick();
                self.frame_pane();
                reveal(&path);
            }
            Err(e) => message(self.home, &format!("The invoice was not saved.\n{e}")),
        }
    }
    /// Where a card sits on the glass pane.
    fn pane_spot(&self, i: usize) -> Option<(f32, f32)> {
        let a = self.rest;
        let room = (
            (a.right - a.left) as f32 / self.scale,
            (a.bottom - a.top) as f32 / self.scale,
        );
        let g = gallery::pane(&self.layout, room);
        let slot = g.slots.iter().find(|s| s.id == i)?;
        Some((
            gallery::PAD + slot.x,
            gallery::HEAD + slot.y - self.glass.scroll,
        ))
    }
    pub(crate) fn activate(t: &mut Tile, x: f32, y: f32) {
        if panel::click(t, x, y, &Local::now()) {
            return;
        }
        match t.kind() {
            Kind::Weather => t.page = (t.page + 1) % weather::faces(t),
            Kind::Custom => studio::click(t, x, y),
            Kind::Community | Kind::Aquarium => {
                t.count = t.count.saturating_add(1);
                let mut v = t.slots.get();
                v[0] = x.into();
                v[1] = y.into();
                t.slots.set(v);
            }
            Kind::Stocks => {
                let n = t.spec.text.split(", ").count().max(1);
                // The left edge goes back.
                let to = t.page as usize
                    + if (1.0..t.spec.wide() * 0.18).contains(&x) {
                        n - 1
                    } else {
                        1
                    };
                if !t.quote.symbol.is_empty() {
                    t.quotes.insert(t.quote.symbol.clone(), t.quote.clone());
                }
                market::turn(t, to);
            }
            Kind::News => news::click(t, x, y),
            Kind::Calendar => calendar::click(t, x, y, &Local::now()),
            Kind::Orbit => orbit::click(t, x, y, &Local::now()),
            Kind::Flip => cycle(t),
            Kind::Clock => t.spec.style = (t.spec.style + 1) % 3,
            Kind::Digital | Kind::World | Kind::Sun | Kind::Forecast => {
                t.spec.twelve = !t.spec.twelve
            }
            Kind::Moon => t.count = (t.count + 1) % 30,
            Kind::Aurora => t.count = (t.count + 1) % 3,
            Kind::Lava => {
                // A custom color gives way to the palettes.
                t.spec.color.clear();
                cycle(t)
            }
            Kind::Music => media::click(x, t.spec.span() == 1),
            Kind::Disk | Kind::Uptime | Kind::CpuDog | Kind::Breathe => t.page ^= 1,
            Kind::Water | Kind::Counter => {
                let n = t.spec.text.parse::<i64>().unwrap_or(1);
                let mut step = n;
                if t.kind() == Kind::Water {
                    let day = Local::now().date_naive().to_epoch_days() as i64;
                    if t.anchor != Some(day) {
                        t.anchor = Some(day);
                        t.count = 0;
                    }
                    step = 1;
                }
                t.from = t.count as f32;
                t.count = t
                    .count
                    .saturating_add(if x < 90. { -step } else { step })
                    .clamp(0, 999999);
            }
            Kind::Picture | Kind::Pairs | Kind::Dice | Kind::Lights => {
                t.board.mode(t.spec.kind, t.spec.mode);
                if t.kind() == Kind::Picture && games::next(x, y) && t.file.is_empty() {
                    // A new game comes with a new picture.
                    t.spec.style = (t.spec.style + 1) % (custom::styles(&t.spec).len() as u8 - 1);
                }
                t.board
                    .click(t.spec.kind, x, y, Local::now().timestamp_millis() as u32)
            }
            Kind::Timer | Kind::Stopwatch => t.toggle(Local::now().timestamp()),
            Kind::Reminders => todo::click(t, x, y, clock_ms()),
            k if more::mine(k) => more::tap(t, x, y, &Local::now()),
            k if widgets::two_faced(k) && !t.roomy() => t.page ^= 1,
            _ => (),
        }
    }
    unsafe fn manage(&mut self, i: usize, owner: HWND) {
        let tile = &self.layout.tiles[i];
        let mut items = vec![];
        items.push((
            1,
            if tile.kind().outdoors() {
                "Set location…"
            } else if tile.kind() == Kind::Stocks {
                "Edit watchlist…"
            } else if tile.kind() == Kind::News {
                "Choose topic…"
            } else if tile.kind() == Kind::Reminders {
                "Edit list…"
            } else if tile.kind() == Kind::Whatsapp {
                "Edit favorites…"
            } else {
                "Edit widget"
            },
        ));
        let (shapes, now) = custom::shapes(&tile.spec);
        let turns = [
            "Change to a square",
            "Change to a rectangle",
            "Change to the large card",
        ];
        for i in (0..shapes.len()).filter(|i| *i != now) {
            items.push((10 + i, turns[i]));
        }
        items.push((7, "Appearance and size…"));
        if matches!(
            tile.kind(),
            Kind::Timer
                | Kind::Stopwatch
                | Kind::Counter
                | Kind::Water
                | Kind::Moon
                | Kind::Picture
                | Kind::Lights
                | Kind::Pairs
        ) {
            items.push((2, "Reset"));
        }
        if matches!(tile.kind(), Kind::Photos | Kind::Picture) {
            items.push((3, "Choose photo…"));
        }
        if tile.stack != 0 {
            items.push((8, "Take out of stack"));
            items.push((9, "Unstack all"));
        }
        for j in self.layout.shown() {
            let t = &self.layout.tiles[j];
            if t.panel == tile.panel && self.layout.fits(i, j) && items.len() < 60 {
                items.push((STACK + j, t.spec.title.as_str()));
            }
        }
        items.extend([
            (
                4,
                if tile.panel {
                    "Move to desktop"
                } else {
                    "Move to glass pane"
                },
            ),
            (5, "Remove widget"),
            (0, ""),
            (6, "Open gallery"),
        ]);
        match menu(owner, &items) {
            1 => {
                self.editor(Some(i));
                return;
            }
            2 => {
                let t = &mut self.layout.tiles[i];
                t.reset();
                t.count = 0;
                t.from = 0.;
                t.board
                    .restart(t.spec.kind, Local::now().timestamp_millis() as u32);
            }
            7 => {
                self.editor(Some(i));
                self.action(Inspector(true));
                return;
            }
            3 => {
                if let Some(f) = choose_photo(owner) {
                    let t = &mut self.layout.tiles[i];
                    t.file = f;
                    if t.kind() == Kind::Picture {
                        t.spec.style = custom::styles(&t.spec).len() as u8 - 1;
                    }
                } else {
                    return;
                }
            }
            4 => {
                let panel = !tile.panel;
                for j in self.layout.mates(i) {
                    self.layout.tiles[j].panel = panel;
                }
            }
            id @ 10..=12 => {
                let old = self.layout.tiles[i].spec.shape();
                let t = &mut self.layout.tiles[i];
                custom::choose(&mut t.spec, 9, id - 10);
                t.page = 0;
                self.reshaped(i, old);
            }
            8 => self.layout.unstack(i, false),
            9 => self.layout.unstack(i, true),
            j if j >= STACK => {
                self.layout.stack(i, j - STACK);
            }
            5 => {
                self.layout.tiles.remove(i);
            }
            6 => {
                self.action(Tab(0));
                self.open();
                return;
            }
            _ => return,
        }
        self.changed()
    }
}
impl App {
    unsafe fn action(&mut self, a: Action) {
        match a {
            Close => {
                self.hide();
                return;
            }
            Minimize => {
                ShowWindow(self.home, SW_MINIMIZE);
                return;
            }
            Open => {
                self.action(Tab(0));
                self.open();
                return;
            }
            TogglePanel => {
                self.toggle_pane();
                return;
            }
            Taskbar(mode) => {
                self.layout.button = mode;
                self.persist();
                self.dock();
                self.say(match mode {
                    0 => "Taskbar button removed",
                    _ if self.button.hwnd.is_null() => "Windows did not offer a taskbar to use",
                    _ => "Dunes is in your taskbar. Click it any time.",
                });
                self.stage.sprites.remove(&gallery::BANNER);
                self.frame_home();
                return;
            }
            Startup => {
                self.layout.manual = !self.layout.manual;
                self.persist();
                let on = !self.layout.manual;
                let done = startup::sync(on);
                self.say(match (on, done) {
                    (true, true) => "Dunes will be on your desktop when you sign in",
                    (false, true) => "Dunes will no longer start with Windows",
                    _ => "Windows did not accept the change",
                });
            }
            Link(i, deed) => {
                self.account(i as usize, deed);
                return;
            }
            Coffee | Source => {
                let page = if a == Coffee {
                    about::COFFEE
                } else {
                    about::SOURCE
                };
                if !launch(page) {
                    self.say("Could not open your browser");
                    self.frame_home();
                }
                return;
            }
            PaneFilter => {
                self.layout.pane_only = !self.layout.pane_only;
                self.persist();
                self.reopen_pane();
                return;
            }
            Tab(i) => {
                self.clear();
                self.page.tab = i;
                self.page.group = 0;
                self.stage.enter(clock_ms());
                if i == 1 || i == 2 {
                    self.page.panel = i == 2
                }
            }
            Group(i) => {
                self.clear();
                self.page.tab = 0;
                self.page.group = i;
                self.stage.enter(clock_ms());
                self.page.status.clear();
            }
            Shape(form) => {
                self.page.form = form;
                for t in &mut self.previews {
                    t.spec = t.spec.clone().shaped(form);
                }
                self.stage.enter(clock_ms());
                self.page.status.clear();
            }
            Wear(realm) => {
                if self.page.tab == 0 {
                    self.page.world = realm;
                    for t in &mut self.previews {
                        t.spec.world = realm;
                    }
                    self.stage.sprites.clear();
                    self.stage.enter(clock_ms());
                    self.page.status.clear();
                } else {
                    let panel = self.page.tab == 2;
                    for t in self.layout.tiles.iter_mut().filter(|t| t.panel == panel) {
                        t.spec.world = realm;
                    }
                    self.changed();
                    let name = Realm::NAMES[realm as usize];
                    self.say(format!("Every widget here now wears {name}"));
                    return;
                }
            }
            Target(panel) => {
                self.page.panel = panel;
                if let Some(e) = &mut self.page.editor {
                    e.panel = self.page.panel;
                }
                self.page.status.clear();
            }
            Import => {
                let Some(path) = choose_file(self.home, "Dunes widgets\0*.dunes\0\0") else {
                    return;
                };
                if MessageBoxW(self.home,wide("This widget contains JavaScript. Import only files from creators you trust. Dunes provides drawing, time, clicks and CPU usage.\n\nInstall in your gallery?").as_ptr(),wide("Import Dunes widget").as_ptr(),MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2)!=IDYES {return;}
                match community::install(&path) {
                    Ok(spec) => {
                        let i = self
                            .layout
                            .installed
                            .iter()
                            .position(|s| s.text == spec.text)
                            .unwrap_or(self.layout.installed.len());
                        if i == self.layout.installed.len() {
                            self.layout.installed.push(spec);
                            self.persist();
                        }
                        self.page.tab = 0;
                        self.page.group = 7;
                        self.stage.enter(clock_ms());
                        self.say("Installed. Click the widget to add it.");
                    }
                    Err(e) => message(self.home, &e),
                }
            }
            Installed(i) => {
                self.add(self.dressed(self.layout.installed[i].clone()));
                return;
            }
            Add(kind) => {
                self.add(self.dressed(Spec::template(kind)));
                return;
            }
            Manage(i) => {
                self.manage(i, self.home);
                return;
            }
            ThemeToggle => {
                self.layout.dark = !self.layout.dark;
                NIGHT.set(self.layout.dark);
                self.frosted = None;
                self.changed();
                for field in &self.fields {
                    InvalidateRect(*field, null(), 1);
                }
                return;
            }
            Inspector(look) => {
                let result = self.read_form();
                if let Ok(spec) = result {
                    self.page.editor.as_mut().unwrap().look = look;
                    self.preview(Ok(spec));
                    return;
                } else {
                    self.preview(result);
                    return;
                }
            }
            Choice(group, idx) => {
                let e = self.page.editor.as_mut().unwrap();
                if group == 7 {
                    custom::choose(&mut e.spec, 2, idx * 2)
                } else {
                    custom::choose(&mut e.spec, group, idx)
                }
                e.preview.spec = e.spec.clone();
                self.page.status = if e.panel && group == 1 {
                    "The size applies when you move this widget to the desktop."
                } else {
                    "Preview updated. Save to apply your changes."
                }
                .into();
                self.form("");
                return;
            }
            TryScript => {}
            Example => {
                self.preview(Ok(Spec::template(Kind::Custom)));
                return;
            }
            Export => {
                if self.fields.len() == 3 && copy(self.home, &value(self.fields[1])) {
                    self.page.status = "Script copied".into();
                }
            }
            Use(i) => {
                self.interact(i, 0., 0.);
                return;
            }
            New => {
                self.editor(None);
                return;
            }
            Back => {
                self.clear();
                self.stage.enter(clock_ms());
            }
            Provider(id) => {
                let e = self.page.editor.as_mut().unwrap();
                if e.busy || e.provider == id {
                    return;
                }
                e.provider = id;
                self.page.status.clear();
                self.form(&value(self.fields[0]));
                return;
            }
            Copy => {
                let prompt = creator::instructions(&value(self.fields[0]));
                self.page.status=if copy(self.home,&prompt){"Copied. Send this to your AI chat, choose Paste AI, then replace your prompt with its reply."}else{"Clipboard unavailable."}.into();
            }
            Generate => {
                self.generate();
                return;
            }
            Save => {
                self.save_form();
                return;
            }
        }
        self.hover = None;
        self.draw_home()
    }
    /// Buttons of the accounts page.
    unsafe fn account(&mut self, i: usize, deed: connect::Deed) {
        use connect::Deed::*;
        let service = connect::service(i);
        let phone = |key: &str| key.bytes().all(|b| b.is_ascii_digit());
        match (deed, service) {
            (Connect, Some(s)) => {
                account::connect(
                    s,
                    |address| launch(address),
                    move || {
                        // Nothing of whoever was signed in before stays on the cards.
                        if matches!(account::step(), account::Step::Idle) {
                            link::forget(s);
                        }
                        link::hurry(link::MAIL | link::EVENTS | link::CHATS);
                        link::ring();
                    },
                );
            }
            (Connect, None) => {
                let all = &mut self.layout.tiles;
                let mut on = false;
                for t in all.iter_mut().filter(|t| t.kind() == Kind::Whatsapp) {
                    t.count = 1;
                    on = true;
                }
                if !on {
                    let mut t = Tile::new(Spec::template(Kind::Whatsapp), false);
                    t.count = 1;
                    t.born = clock_ms();
                    all.push(t);
                    self.say("WhatsApp is on your desktop now");
                }
                if let Some(address) = inbox::listen() {
                    launch(address);
                }
                self.changed();
            }
            (Leave, None) => {
                for t in &mut self.layout.tiles {
                    if t.kind() == Kind::Whatsapp {
                        t.count = 0;
                    }
                }
                inbox::forget(false);
                self.drafts.retain(|k, _| !phone(k));
                self.say("Dunes no longer reads WhatsApp messages");
                self.changed();
            }
            (Cancel, _) => account::cancel(),
            (Leave, Some(s)) => {
                account::disconnect(s);
                link::forget(s);
                self.drafts.retain(|k, _| phone(k));
                self.say(format!("{} is disconnected and forgotten here", s.name()));
            }
            (Console, _) => {
                launch(if i == 0 {
                    "https://console.cloud.google.com/auth/clients"
                } else {
                    "https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade"
                });
            }
            (Take, Some(s)) => {
                let res = if s == account::Service::Google {
                    let Some(file) = choose_file(self.home, "Google client\0*.json\0\0") else {
                        return;
                    };
                    account::register_file(&file)
                } else {
                    account::register(s, &paste(self.home).unwrap_or_default(), "")
                };
                self.say(match res {
                    Ok(()) => "Saved and encrypted. Now connect.".into(),
                    Err(e) => e,
                });
            }
            (Widgets, _) | (Take, None) => {
                self.action(Group(8));
                return;
            }
        }
        self.frame_home();
        self.tick();
    }
    unsafe fn hide(&mut self) {
        if !self.has_tray {
            PostQuitMessage(0);
            return;
        }
        self.clear();
        ShowWindow(self.home, SW_HIDE);
        self.stage.rest();
        self.tick();
        trim();
    }
    unsafe fn reopen_pane(&mut self) {
        if !self.pane_visible() {
            return;
        }
        // Keep the bottom edge and center while the size follows the content.
        let old = self.rest;
        let mid = POINT {
            x: (old.left + old.right) / 2,
            y: old.bottom - 4,
        };
        self.rest = above_bar(mid);
        let a = self.rest;
        let g = gallery::pane(&self.layout, self.room());
        let (w, h) = (px(g.w, self.scale), px(g.h, self.scale));
        let x = (mid.x - w / 2).clamp(a.left + 12, (a.right - w - 12).max(a.left + 12));
        self.rest = RECT {
            left: x,
            top: old.bottom - h,
            right: x + w,
            bottom: old.bottom,
        };
        self.glass.enter(clock_ms());
        self.glass.out = None;
        self.frosted = None;
        SetWindowPos(
            self.panel,
            HWND_TOPMOST,
            x,
            self.rest.top,
            w,
            h,
            SWP_NOACTIVATE,
        );
        self.tick();
        self.frame_pane();
    }
    /// A stack under the pointer on the glass pane.
    /// The wheel over a long list moves it. In a stack, its head turns the stack instead.
    /// Returns false when the wheel means something else.
    unsafe fn wind(&mut self, i: usize, delta: i32, y: f32, alone: bool) -> bool {
        let t = &mut self.layout.tiles[i];
        if self.drag.is_some() || t.deck.1 > 1 && y < social::HEAD {
            return false;
        }
        if t.kind() == Kind::Calendar {
            // In a stack and on the pane the wheel has another meaning.
            if !alone || t.deck.1 > 1 {
                return false;
            }
            if calendar::wheel(t, delta) {
                self.keys[i] = None;
                self.tick();
            }
            return true;
        }
        let ms = clock_ms();
        let recent = ms - t.reel.used < 500;
        let Some(moved) = social::wheel(t, delta as f32, ms) else {
            return false;
        };
        if moved {
            self.keys[i] = None;
            self.tick();
            self.frame_pane();
        }
        // At its end a list on the pane hands the wheel on, but not in the same stroke.
        moved || alone || recent || self.layout.tiles[i].deck.1 > 1
    }
    unsafe fn reel_below(&mut self, m: &MSG) -> bool {
        let Some(Use(i)) = self.phover else {
            return false;
        };
        let Some((_, top)) = self.pane_spot(i) else {
            return false;
        };
        let y = (cursor().y - rect(m.hwnd).top) as f32 / self.scale - top;
        self.wind(i, (m.wParam >> 16) as i16 as i32, y, false)
    }
    fn stack_below(&self) -> Option<usize> {
        match self.phover {
            Some(Use(i)) if self.layout.tiles.get(i)?.deck.1 > 1 => Some(i),
            _ => None,
        }
    }
    unsafe fn taskbar_mouse(&mut self, m: &MSG) -> bool {
        let b = &mut self.button;
        match m.message {
            WM_MOUSEMOVE => {
                if b.hot {
                    return true;
                }
                b.hot = true;
                let mut e = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: b.hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut e);
            }
            windows_sys::Win32::UI::Controls::WM_MOUSELEAVE => {
                b.hot = false;
                b.down = false;
            }
            WM_LBUTTONDOWN => b.down = true,
            WM_LBUTTONUP => {
                b.down = false;
                self.toggle_pane();
            }
            WM_RBUTTONUP => {
                let home = self.home;
                self.tray_menu(home);
            }
            _ => return false,
        }
        self.dock();
        true
    }
    unsafe fn tray_menu(&mut self, owner: HWND) {
        let on = self.layout.button;
        match menu(
            owner,
            &[
                (1, "Open gallery"),
                (2, "Open glass pane"),
                (0, ""),
                (
                    4,
                    if on == 1 {
                        "✓  Taskbar button on the left"
                    } else {
                        "Taskbar button on the left"
                    },
                ),
                (
                    5,
                    if on == 2 {
                        "✓  Taskbar button beside the clock"
                    } else {
                        "Taskbar button beside the clock"
                    },
                ),
                (6, "No taskbar button"),
                (0, ""),
                (
                    7,
                    if self.layout.manual {
                        "Start with Windows"
                    } else {
                        "✓  Start with Windows"
                    },
                ),
                (8, "Buy me a coffee"),
                (0, ""),
                (3, "Quit Dunes"),
            ],
        ) {
            1 => self.open(),
            2 => self.open_pane(),
            3 => PostQuitMessage(0),
            4 => self.action(Taskbar(1)),
            5 => self.action(Taskbar(2)),
            6 => self.action(Taskbar(0)),
            7 => self.action(Startup),
            8 => self.action(Coffee),
            _ => (),
        }
    }
    unsafe fn handle(&mut self, m: &MSG) -> bool {
        let h = m.hwnd;
        if !self.button.hwnd.is_null() && h == self.button.hwnd && self.taskbar_mouse(m) {
            return true;
        }
        if self.popup_message(m) {
            return true;
        }
        let panel = h == self.panel;
        let home = h == self.home;
        let (x, y) = (
            (m.lParam as i16) as f32 / self.scale,
            ((m.lParam >> 16) as i16) as f32 / self.scale,
        );
        let hits = if panel { &self.phits } else { &self.hits };
        match m.message {
            WM_PAINT if home || panel => {
                ValidateRect(h, null());
                if home {
                    self.frame_home()
                } else {
                    self.glass.base = None;
                    self.frame_pane()
                }
            }
            WM_TIMER if home && m.wParam == 5 => self.dock(),
            LOCK => {
                match m.wParam as u32 {
                    WTS_SESSION_LOCK => self.locked = true,
                    WTS_SESSION_UNLOCK => self.locked = false,
                    _ => (),
                }
                self.tick();
                self.frame_home();
                self.frame_pane();
            }
            DISPLAY => {
                self.off = m.wParam == 0;
                self.tick();
                self.frame_home();
                self.frame_pane();
            }
            id if id == WM_APP + 11 => {
                if let Some((id, rx)) = self.market.take() {
                    if let Ok(res) = rx.try_recv() {
                        for (i, t) in self.layout.tiles.iter_mut().enumerate() {
                            if t.kind() != Kind::Stocks {
                                continue;
                            }
                            let stamp = Local::now().timestamp();
                            let q = t.quotes.entry(id.clone()).or_default();
                            match &res {
                                Ok(new) => q.renew(new.clone()),
                                Err(_) => q.fail(&id, stamp),
                            }
                            // Prices of symbols that left the list are not needed again.
                            let list = &t.spec.text;
                            t.quotes
                                .retain(|s, _| *s == id || list.split(", ").any(|l| l == s));
                            if market::symbol(t) == id {
                                if t.quote.symbol != id && res.is_ok() {
                                    // Let the line flow in with its first prices.
                                    t.transition = clock_ms();
                                }
                                match &res {
                                    Ok(q) => t.quote.renew(q.clone()),
                                    Err(_) => t.quote.fail(&id, stamp),
                                }
                                self.keys[i] = None;
                            }
                        }
                        if let Some(e) = self.page.editor.as_mut().filter(|e| {
                            e.spec.kind == Kind::Stocks && market::symbol(&e.preview) == id
                        }) {
                            match &res {
                                Ok(q) => e.preview.quote.renew(q.clone()),
                                Err(_) => e.preview.quote.fail(&id, Local::now().timestamp()),
                            }
                            self.draw_home();
                        }
                        // An open watchlist shows the new price.
                        self.draw_popup();
                        if self.page.tab != 0 && self.page.editor.is_none() {
                            self.draw_home();
                        }
                    }
                }
                self.tick()
            }
            WEATHER_READY => {
                if let Some((city, rx)) = self.weather.take() {
                    if let Ok(res) = rx.try_recv() {
                        let r = self.reports.entry(city).or_default();
                        match res {
                            Ok(new) => *r = new,
                            Err(msg) => {
                                r.status = if msg.starts_with("City") {
                                    msg
                                } else {
                                    "Offline  ·  trying again soon".into()
                                };
                                r.updated = Local::now().timestamp() - 840;
                            }
                        }
                        let used: Vec<_> = (self.layout.tiles.iter())
                            .chain(self.page.editor.as_ref().map(|e| &e.preview))
                            .map(|t| t.spec.text.clone())
                            .collect();
                        self.reports.retain(|c, _| used.contains(c));
                        self.share_reports();
                        for (key, t) in self.keys.iter_mut().zip(&self.layout.tiles) {
                            if t.kind().outdoors() {
                                *key = None;
                            }
                        }
                        self.stage.base = None;
                        self.frame_home();
                    }
                }
                self.tick()
            }
            LINKED => {
                // News from an account. What shows it melts over to the new state.
                for (i, t) in self.layout.tiles.iter_mut().enumerate() {
                    let ours = social::needs(t) != 0
                        || matches!(t.kind(), Kind::Whatsapp | Kind::News)
                        || online::mine(t.kind());
                    if !ours || t.under {
                        continue;
                    }
                    self.keys[i] = None;
                    if let Some(s) = self.glass.sprites.get_mut(&i) {
                        s.card = None;
                    }
                }
                self.tick();
                self.frame_pane();
                if (self.page.editor.as_ref()).is_some_and(|e| e.preview.kind() == Kind::News) {
                    self.stage.base = None;
                }
                self.frame_home();
            }
            WROTE => self.wrote(),
            RECHECK => {
                self.next_check = 0;
                self.tick();
                self.frame_home();
            }
            REPOSITION => {
                self.dock();
                self.rebuild();
                self.draw_home();
            }
            RELOAD => {
                self.has_tray = tray(self.home, self.icon, NIM_ADD);
                self.dock();
                self.rebuild();
            }
            OPEN => self.open(),
            ANSWER => {
                if let Some(result) = self.job.as_ref().and_then(|r| r.try_recv().ok()) {
                    self.job = None;
                    self.preview(result);
                }
            }
            HIDE => {
                if home {
                    self.hide()
                } else if panel {
                    self.close_pane();
                }
            }
            TRAY => match m.lParam as u32 {
                WM_LBUTTONUP => self.toggle_pane(),
                WM_RBUTTONUP => self.tray_menu(self.home),
                _ => (),
            },
            WM_KEYDOWN
                if m.wParam == 0x41
                    && GetKeyState(VK_CONTROL as i32) < 0
                    && self.fields.contains(&h) =>
            {
                SendMessageW(h, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
            }
            WM_KEYDOWN if m.wParam == VK_ESCAPE as usize => {
                if panel {
                    self.close_pane();
                } else if self.page.editor.is_some() {
                    self.action(Back)
                } else {
                    self.hide()
                }
            }
            WM_KEYDOWN if m.wParam == VK_TAB as usize && !self.fields.is_empty() => {
                let i = self.fields.iter().position(|f| *f == h).unwrap_or(0);
                for step in 1..=self.fields.len() {
                    let f = self.fields[(i + step) % self.fields.len()];
                    if IsWindowEnabled(f) != 0 {
                        SetFocus(f);
                        break;
                    }
                }
            }
            WM_KEYDOWN
                if m.wParam == VK_RETURN as usize
                    && self
                        .page
                        .editor
                        .as_ref()
                        .is_some_and(|e| e.form && e.spec.kind != Kind::Custom) =>
            {
                self.generate()
            }
            WM_MOUSEWHEEL if home && self.page.editor.is_none() => {
                self.stage.goal -= (m.wParam >> 16) as i16 as f32 * 1.1;
                self.frame_home();
            }
            WM_MOUSEWHEEL if !home && !panel && self.windows.contains(&h) => {
                let i = self.windows.iter().position(|w| *w == h).unwrap();
                let delta = (m.wParam >> 16) as i16 as i32;
                let s = self.scale * self.layout.tiles[i].spec.scale();
                let y = (cursor().y - rect(h).top) as f32 / s;
                if !self.wind(i, delta, y, true) {
                    self.spin(i, delta);
                }
            }
            WM_MOUSEWHEEL if panel => {
                if !self.reel_below(m) {
                    if let Some(i) = self.stack_below() {
                        self.spin(i, (m.wParam >> 16) as i16 as i32);
                        return true;
                    }
                    self.glass.goal -= (m.wParam >> 16) as i16 as f32 * 1.1;
                    self.frame_pane();
                }
            }
            WM_KEYDOWN
                if (home && self.page.editor.is_none() || panel)
                    && matches!(
                        m.wParam as u16,
                        VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END
                    ) =>
            {
                let stage = if home {
                    &mut self.stage
                } else {
                    &mut self.glass
                };
                stage.goal += match m.wParam as u16 {
                    VK_UP => -120.,
                    VK_DOWN => 120.,
                    VK_PRIOR => -476.,
                    VK_NEXT => 476.,
                    VK_HOME => -1e6,
                    _ => 1e6,
                };
                if home {
                    self.frame_home()
                } else {
                    self.frame_pane()
                }
            }
            WM_MOUSEMOVE if home || panel => {
                let a = hit(hits, x, y);
                if a.is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
                if home && self.hover != a {
                    let cards = |a: Option<Action>| {
                        matches!(
                            a,
                            None | Some(
                                Add(_)
                                    | Installed(_)
                                    | Manage(_)
                                    | Taskbar(_)
                                    | Link(..)
                                    | Coffee
                                    | Source
                            )
                        )
                    };
                    // Cards lift by themselves. Only the fixed controls need a new base.
                    if !cards(a) || !cards(self.hover) {
                        self.stage.base = None;
                    }
                    self.hover = a;
                    self.frame_home();
                }
                if panel && self.phover != a {
                    let fixed = |a: Option<Action>| matches!(a, Some(Open | PaneFilter));
                    if fixed(a) || fixed(self.phover) {
                        self.glass.base = None;
                    }
                    self.phover = a;
                    self.frame_pane();
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if home || panel => {
                if let Some(a) = hit(hits, x, y) {
                    if a == TryScript {
                        let [left, top, w, _] = hits.iter().find(|(_, v)| *v == a).unwrap().0;
                        let w = w / self.page.editor.as_ref().unwrap().spec.span() as f32;
                        let e = self.page.editor.as_mut().unwrap();
                        if e.spec.kind == Kind::Stocks {
                            Self::activate(&mut e.preview, 0., 0.);
                            self.tick();
                        } else if e.spec.kind == Kind::News {
                            news::turn(&mut e.preview, true);
                            self.tick();
                        } else {
                            studio::click(
                                &mut e.preview,
                                (x - left) * 180. / w,
                                (y - top) * 180. / w,
                            );
                        }
                        self.draw_home();
                    } else if let Use(i) = a {
                        let [left, top, ..] =
                            hits.iter().find(|(_, action)| *action == a).unwrap().0;
                        let top = self.pane_spot(i).filter(|_| panel).map_or(top, |p| p.1);
                        self.interact(i, x - left, y - top);
                    } else {
                        self.action(a)
                    }
                } else if home && (y < 96. || x < 212.) {
                    ReleaseCapture();
                    SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
            }
            WM_RBUTTONUP if panel || home => match hit(hits, x, y) {
                Some(Manage(i) | Use(i)) => self.manage(i, h),
                Some(Installed(i)) => {
                    self.editor(None);
                    self.preview(Ok(self.dressed(self.layout.installed[i].clone())))
                }
                Some(Add(kind)) => {
                    self.editor(None);
                    self.preview(Ok(self.dressed(Spec::template(kind))))
                }
                _ => (),
            },
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if !home && !panel => {
                let Some(index) = self.windows.iter().position(|w| *w == h) else {
                    return false;
                };
                SetCapture(h);
                self.drag = Some(Drag {
                    index,
                    start: cursor(),
                    origin: rect(h),
                    moved: false,
                });
            }
            WM_MOUSEMOVE if self.drag.is_some() => {
                let d = self.drag.as_mut().unwrap();
                if m.wParam & 1 == 0 {
                    let index = d.index;
                    ReleaseCapture();
                    self.drag = None;
                    self.layout.tiles[index].lit = false;
                    self.keys[index] = None;
                    return true;
                }
                let p = cursor();
                let (dx, dy) = (p.x - d.start.x, p.y - d.start.y);
                if d.moved || dx.abs() + dy.abs() > 4 {
                    d.moved = true;
                    let r = d.origin;
                    let pos = fit(
                        POINT {
                            x: r.left + dx,
                            y: r.top + dy,
                        },
                        r.right - r.left,
                        r.bottom - r.top,
                        work(p),
                    );
                    let index = d.index;
                    place(self.windows[index], pos);
                    let lit = self.aim(index).is_some();
                    if self.layout.tiles[index].lit != lit {
                        self.layout.tiles[index].lit = lit;
                        self.keys[index] = None;
                        self.tick();
                    }
                }
            }
            WM_LBUTTONUP if self.drag.is_some() => {
                let d = self.drag.take().unwrap();
                ReleaseCapture();
                let aim = if d.moved { self.aim(d.index) } else { None };
                self.layout.tiles[d.index].lit = false;
                if let Some(on) = aim {
                    self.layout.stack(d.index, on);
                    self.changed();
                } else if d.moved {
                    let r = rect(self.windows[d.index]);
                    self.layout.tiles[d.index].pos = Some((r.left, r.top));
                    self.layout.keep_together(d.index);
                    self.persist();
                    self.tick();
                } else {
                    let zoom = self.layout.tiles[d.index].spec.scale();
                    self.interact(d.index, x / zoom, y / zoom);
                }
            }
            WM_RBUTTONUP => {
                if let Some(i) = self.windows.iter().position(|w| *w == h) {
                    self.manage(i, h)
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        true
    }
}
