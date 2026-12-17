//! The window of the installer. The dunes on its left move through one day while somebody
//! walks through the pages.
use crate::{
    about,
    account::{self, Service, Step},
    connect,
    draw::*,
    gallery,
    model::{Form, Kind, Layout, Tile},
    native::*,
    setup::{self, Job, Wish},
    sky, widgets,
};
use chrono::{DateTime, Local, TimeZone};
use std::{
    collections::HashMap,
    ptr::{null, null_mut},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::ValidateRect, GdiPlus::GdiplusShutdown},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const W: f32 = 980.;
const H: f32 = 620.;
/// Width of the picture on the left.
const ART: f32 = 330.;
const X: f32 = ART + 44.;
const ROOM: f32 = W - X - 44.;
const PAPER: u32 = 0xfffbfbfd;
const FLAME: u32 = 0xfff2645c;
const GREEN: u32 = 0xff22a974;
/// Widgets to start with.
const OFFER: [Kind; 10] = [
    Kind::Weather,
    Kind::Clock,
    Kind::Calendar,
    Kind::Aquarium,
    Kind::Music,
    Kind::Reminders,
    Kind::Orbit,
    Kind::News,
    Kind::Stocks,
    Kind::Moon,
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Welcome,
    Look,
    Place,
    Work,
    People,
    Done,
    Ask,
    Gone,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Go {
    Next,
    Back,
    Quick,
    Close,
    Open,
    Coffee,
    Dark(bool),
    Shape(Form),
    Pick(usize),
    City,
    Menu,
    Desk,
    Login,
    Bar,
    Join(usize),
    Stop,
    Wipe,
}
use Go::*;
struct Wizard {
    h: HWND,
    scale: f32,
    page: Page,
    /// When this page opened, and the hour of the scene before and after the turn.
    since: i64,
    hour: (f32, f32),
    wish: Wish,
    /// Widgets that are already there from an older version.
    old: usize,
    typing: bool,
    hover: Option<Go>,
    hits: Vec<([f32; 4], Go)>,
    work: Option<mpsc::Receiver<Result<(), String>>>,
    result: Option<Result<(), String>>,
    wipe: bool,
    cards: HashMap<usize, (i64, Canvas)>,
    previews: Vec<Tile>,
}
impl Page {
    /// Every page has its own time of day.
    fn hour(self) -> f32 {
        match self {
            Page::Welcome => 7.3,
            Page::Look => 9.2,
            Page::Place => 16.4,
            Page::Work => 17.6,
            Page::People => 18.4,
            Page::Done => 21.5,
            Page::Ask => 17.8,
            Page::Gone => 22.,
        }
    }
}
fn clock() -> i64 {
    Local::now().timestamp_millis()
}
fn at(hour: f32) -> DateTime<Local> {
    let s = (hour * 3600.) as u32;
    (Local::now().date_naive())
        .and_hms_opt(s / 3600, s % 3600 / 60, s % 60)
        .and_then(|t| Local.from_local_datetime(&t).earliest())
        .unwrap_or_else(Local::now)
}
pub unsafe fn run(job: Job) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let token = startup();
    let icon = logo();
    register(icon);
    let before = FindWindowW(wide(SETUP).as_ptr(), null());
    if !before.is_null() {
        SetForegroundWindow(before);
        return;
    }
    let a = work(cursor());
    let (w, h) = (a.right - a.left, a.bottom - a.top);
    let scale = (GetDpiForSystem() as f32 / 96.)
        .min((w - 20) as f32 / W)
        .min((h - 20) as f32 / H)
        .max(0.5);
    let (cw, ch) = (px(W, scale), px(H, scale));
    let p = POINT {
        x: a.left + (w - cw) / 2,
        y: a.top + (h - ch) / 2,
    };
    let hwnd = window(SETUP, p, cw, ch);
    let title = match job {
        Job::Install => "Dunes Setup",
        Job::Remove => "Remove Dunes",
    };
    SetWindowTextW(hwnd, wide(title).as_ptr());
    let mut w = Wizard::new(job, scale);
    w.h = hwnd;
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    let alarm = Alarm::new();
    let mut m = MSG::default();
    let mut due = Instant::now();
    'all: loop {
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if m.message == WM_QUIT || !w.handle(&m) {
                break 'all;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if Instant::now() >= due {
            let wait = w.frame();
            due = Instant::now() + Duration::from_millis(wait as u64);
        }
        alarm.wait(Some(due));
    }
    account::cancel();
    DestroyWindow(hwnd);
    DestroyIcon(icon);
    drop(w);
    widgets::relax();
    GdiplusShutdown(token);
}
impl Wizard {
    fn new(job: Job, scale: f32) -> Self {
        let mut wish = Wish::default();
        let mut old = 0;
        if let Ok(l) = Layout::load() {
            setup::keep(&mut wish, &l);
            old = l.tiles.len();
        }
        let page = match job {
            Job::Install => Page::Welcome,
            Job::Remove => Page::Ask,
        };
        Self {
            h: null_mut(),
            scale,
            page,
            since: clock(),
            hour: (page.hour() - 1.6, page.hour()),
            wish,
            old,
            typing: false,
            hover: None,
            hits: vec![],
            work: None,
            result: None,
            wipe: false,
            cards: HashMap::new(),
            previews: OFFER
                .iter()
                .map(|k| {
                    let mut t = crate::sample(*k);
                    t.spec = t.spec.shaped(Form::Square);
                    if k.outdoors() {
                        t.forecast = example();
                    }
                    t
                })
                .collect(),
        }
    }
    fn turn(&mut self, to: Page) {
        self.hour = (self.now_hour(), to.hour());
        self.page = to;
        self.since = clock();
        self.typing = false;
        self.hover = None;
    }
    fn now_hour(&self) -> f32 {
        let k = smooth(0., 1500., (clock() - self.since) as f32);
        self.hour.0 + (self.hour.1 - self.hour.0) * k
    }
    fn busy(&self) -> bool {
        self.page == Page::Work && self.result.is_none()
    }
    fn start(&mut self) {
        self.turn(Page::Work);
        self.result = None;
        let (tx, rx) = mpsc::channel();
        self.work = Some(rx);
        let wish = self.wish.clone();
        std::thread::spawn(move || {
            let _ = tx.send(setup::install(&wish));
        });
    }
    /// Returns false when the window should close.
    unsafe fn act(&mut self, go: Go) -> bool {
        match go {
            Next => match self.page {
                Page::Welcome => self.turn(Page::Look),
                Page::Look => self.turn(Page::Place),
                Page::Place | Page::Work => self.start(),
                Page::People => {
                    account::cancel();
                    self.turn(Page::Done)
                }
                Page::Ask => {
                    self.result = Some(setup::remove(self.wipe));
                    if self.result == Some(Ok(())) {
                        self.turn(Page::Gone)
                    }
                }
                Page::Done | Page::Gone => return false,
            },
            Back => match self.page {
                Page::Look => self.turn(Page::Welcome),
                Page::Place | Page::Work => self.turn(Page::Look),
                _ => (),
            },
            Quick => self.start(),
            // Files are being written. A moment later it can close.
            Close => return self.busy(),
            Open => {
                if let Some(exe) = setup::program() {
                    if std::process::Command::new(exe).spawn().is_ok() {
                        return false;
                    }
                }
            }
            Coffee => {
                launch(about::COFFEE);
            }
            Dark(on) => {
                self.wish.dark = on;
                self.cards.clear();
            }
            Shape(f) => self.wish.form = f,
            Pick(i) => {
                let k = OFFER[i];
                if let Some(at) = self.wish.picks.iter().position(|p| *p == k) {
                    self.wish.picks.remove(at);
                } else {
                    self.wish.picks.push(k);
                }
            }
            City => self.typing = true,
            Menu => self.wish.menu ^= true,
            Desk => self.wish.desk ^= true,
            Login => self.wish.login ^= true,
            Bar => self.wish.taskbar ^= true,
            Join(i) => {
                let s = account::SERVICES[i];
                if account::ready(s) {
                    account::connect(s, |a| unsafe { launch(a) }, || ());
                }
            }
            Stop => account::cancel(),
            Wipe => self.wipe ^= true,
        }
        true
    }
    unsafe fn handle(&mut self, m: &MSG) -> bool {
        if m.hwnd != self.h {
            return true;
        }
        let (x, y) = (
            (m.lParam as i16) as f32 / self.scale,
            ((m.lParam >> 16) as i16) as f32 / self.scale,
        );
        let under = |hits: &[([f32; 4], Go)]| {
            hits.iter()
                .rev()
                .find(|([a, b, w, h], _)| x >= *a && y >= *b && x < a + w && y < b + h)
                .map(|p| p.1)
        };
        let busy = self.busy();
        match m.message {
            WM_PAINT => {
                ValidateRect(self.h, null());
                self.frame();
            }
            WM_MOUSEMOVE => {
                self.hover = under(&self.hits);
                if self.hover.is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
            }
            WM_LBUTTONDOWN => {
                let go = under(&self.hits);
                self.typing = false;
                if let Some(go) = go {
                    return self.act(go);
                }
                if y < 64. || x < ART {
                    ReleaseCapture();
                    SendMessageW(self.h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
            }
            WM_CHAR if self.typing => match char::from_u32(m.wParam as u32) {
                Some('\u{8}') => {
                    self.wish.city.pop();
                }
                Some(c) if !c.is_control() && self.wish.city.chars().count() < 60 => {
                    self.wish.city.push(c)
                }
                _ => (),
            },
            WM_KEYDOWN if m.wParam == VK_RETURN as usize && !busy => {
                if self.typing {
                    self.typing = false;
                } else if self.page == Page::Done {
                    return self.act(Open);
                } else if self.page != Page::Ask {
                    return self.act(Next);
                }
            }
            WM_KEYDOWN if m.wParam == VK_ESCAPE as usize && !busy => return false,
            HIDE if !busy => return false,
            _ => (),
        }
        true
    }
    unsafe fn frame(&mut self) -> u32 {
        if let Some(Ok(r)) = self.work.as_ref().map(|w| w.try_recv()) {
            self.work = None;
            self.result = Some(r);
        }
        // Long enough to see what happens, even where the disk is quick.
        let seen = clock() - self.since > 2300;
        if self.page == Page::Work && self.result == Some(Ok(())) && seen {
            self.turn(Page::People);
        }
        if IsIconic(self.h) != 0 {
            return 500;
        }
        let mut c = Canvas::new(px(W, self.scale), px(H, self.scale), self.scale);
        self.paint(&mut c, clock());
        blit(self.h, &c, 0, 0);
        16
    }
    fn paint(&mut self, c: &mut Canvas, ms: i64) {
        self.hits.clear();
        let age = (ms - self.since) as f32;
        c.rect(-1., -1., W + 2., H + 2., 0., PAPER);
        c.glow(W, 0., 420., 0x20ff9a6a);
        c.glow(W * 0.6, H + 80., 380., 0x1a7d8bff);
        let k = ease_out(age / 420.);
        let st = c.save(18. * (1. - k), 0., 1.);
        match self.page {
            Page::Welcome => self.welcome(c),
            Page::Look => self.looks(c, ms),
            Page::Place => self.places(c),
            Page::Work => self.working(c, age),
            Page::People => self.people(c, ms),
            Page::Done => self.done(c),
            Page::Ask => self.sure(c),
            Page::Gone => self.gone(c),
        }
        c.restore(st);
        if k < 1. {
            c.rect(ART, 0., W - ART, H, 0., fade(PAPER, 1. - k));
        }
        self.scene(c, ms, age);
        let order = [
            Page::Welcome,
            Page::Look,
            Page::Place,
            Page::Work,
            Page::People,
            Page::Done,
        ];
        if let Some(now) = order.iter().position(|p| *p == self.page) {
            let mut x = X;
            for i in 0..order.len() {
                let w = if i == now { 22. } else { 6. };
                let col = if i <= now { FLAME } else { 0xffdcdfe8 };
                c.rect(x, 33., w, 6., 3., col);
                x += w + 6.;
            }
        }
        if self.hover == Some(Close) {
            c.dot(W - 34., 36., 16., 0x12101a38);
        }
        c.icon("\u{E8BB}", W - 34., 36., 10.5, INK);
        self.hits.push(([W - 56., 14., 44., 44.], Close));
    }
    /// The dunes on the left. Every page turns the clock further.
    fn scene(&self, c: &mut Canvas, ms: i64, age: f32) {
        let k = smooth(0., 1500., age);
        let mut s = sky::Sky::local(&at(self.hour.0 + (self.hour.1 - self.hour.0) * k));
        s.secs = ms.rem_euclid(3_600_000) as f64 / 1000.;
        let st = c.save(0., 0., 1.);
        c.clip_box(0., 0., ART, H);
        sky::dunes(c, ART, H, &s, true);
        let shade = [
            (0., 0x50101030),
            (0.35, 0x00101030),
            (0.66, 0x00101030),
            (1., 0x78101030),
        ];
        c.blend(0., 0., ART, H, 0., 90., &shade);
        gallery::mark(c, 32., 32., 44.);
        c.cast("Dunes", 88., 54., 200., 25., 1, WHITE, 0);
        let (a, b) = match self.page {
            Page::Welcome => ("Your desktop,", "alive."),
            Page::Look => ("Pick what", "you like."),
            Page::Place => ("Nearly", "there."),
            Page::Work => ("One", "moment."),
            Page::People => ("Your day,", "at a glance."),
            Page::Done => ("Enjoy", "the view."),
            Page::Ask => ("Leaving", "already?"),
            Page::Gone => ("Take", "care."),
        };
        let up = 14. * (1. - ease_out(age / 600.));
        c.cast(a, 32., 520. + up, 280., 33., 1, WHITE, 0);
        c.cast(b, 32., 560. + up, 280., 33., 1, WHITE, 0);
        c.restore(st);
    }
    fn head(&self, c: &mut Canvas, title: &str, line: &str) {
        c.label(title, X - 1., 92., ROOM, 32., 1, INK);
        for (i, l) in widgets::wrap(c, line, ROOM, 15., 0).iter().enumerate() {
            c.label(l, X, 128. + 21. * i as f32, ROOM + 10., 15., 0, SUB);
        }
    }
    fn button(&mut self, c: &mut Canvas, go: Go, x: f32, w: f32, label: &str, strong: bool) {
        self.button_at(c, go, (x, H - 78.), w, label, strong)
    }
    fn button_at(
        &mut self,
        c: &mut Canvas,
        go: Go,
        (x, y): (f32, f32),
        w: f32,
        label: &str,
        strong: bool,
    ) {
        let hot = self.hover == Some(go);
        let mid = x + w / 2.;
        if strong {
            let glow = if hot { 0x60f0606a } else { 0x38f0606a };
            c.glow(mid, y + 30., w * 0.6, glow);
            let flame = [(0., 0xffff9a56), (1., 0xfff0506a)];
            c.blend(x, y, w, 42., 21., 20., &flame);
            c.center(label, mid, y + 20.5, w - 10., 14.5, 1, 0xfffffffe);
        } else {
            let a = if hot { 0x1c101a38 } else { 0x0d101a38 };
            c.rect(x, y, w, 42., 21., a);
            c.center(label, mid, y + 20.5, w - 10., 14.5, 1, INK);
        }
        self.hits.push(([x, y, w, 42.], go));
    }
    fn welcome(&mut self, c: &mut Canvas) {
        let line = if self.old > 0 {
            "This brings your Dunes up to date. Your widgets, notes and sign-ins stay."
        } else {
            "Live widgets for your Windows desktop. Setting up takes less than a minute."
        };
        self.head(c, "Welcome to Dunes", line);
        let all = [
            (
                "\u{E8A9}",
                0xff5b7cfa,
                "48 widgets, two shapes each",
                "Small squares, or rectangles that tell you more",
            ),
            (
                "\u{E72E}",
                GREEN,
                "Everything stays on this PC",
                "No ads and no tracking",
            ),
            (
                "\u{E943}",
                0xff9a6bea,
                "Free and open source",
                "MIT licensed, built by one person",
            ),
        ];
        for (i, (icon, col, title, text)) in all.into_iter().enumerate() {
            let y = 204. + i as f32 * 78.;
            c.rect(X, y, 48., 48., 15., fade(col, 0.14));
            c.icon(icon, X + 24., y + 24., 19., col);
            c.label(title, X + 66., y + 14., 420., 16., 1, INK);
            c.label(text, X + 66., y + 35., 450., 13.5, 0, SUB);
        }
        let (next, quick) = if self.old > 0 {
            ("Change something", "Update now")
        } else {
            ("Make it yours", "Just install it")
        };
        self.button(c, Next, X, 168., next, true);
        self.button(c, Quick, X + 182., 150., quick, false);
    }
    fn segments(&mut self, c: &mut Canvas, x: f32, y: f32, w: f32, all: &[(&str, Go, bool)]) {
        c.rect(x, y, w * all.len() as f32 + 6., 36., 18., 0xffebecf1);
        for (i, (label, go, on)) in all.iter().enumerate() {
            let at = x + 3. + w * i as f32;
            if *on {
                c.rect(at, y + 4., w, 30., 15., 0x14000000);
                c.rect(at, y + 3., w, 30., 15., WHITE);
            }
            let col = if *on { INK } else { SUB };
            c.center(label, at + w / 2., y + 17.5, w, 13., 1, col);
            self.hits.push(([at, y, w, 36.], *go));
        }
    }
    fn looks(&mut self, c: &mut Canvas, ms: i64) {
        let line = if self.old > 0 {
            format!("Your {} widgets stay. Pick more to add.", self.old)
        } else {
            "Choose your first widgets. You can change all of this later.".into()
        };
        self.head(c, "Make it yours", &line);
        let dark = self.wish.dark;
        let theme = [("Light", Dark(false), !dark), ("Dark", Dark(true), dark)];
        self.segments(c, X, 152., 72., &theme);
        let f = self.wish.form;
        let shapes = [
            ("Mixed", Shape(Form::Auto), f == Form::Auto),
            ("Squares", Shape(Form::Square), f == Form::Square),
            ("Rectangles", Shape(Form::Rectangle), f == Form::Rectangle),
        ];
        self.segments(c, X + 170., 152., 92., &shapes);
        let side = 96.;
        let gap = (ROOM - side * 5.) / 4.;
        let now = Local::now();
        for (i, kind) in OFFER.into_iter().enumerate() {
            let x = X + (i % 5) as f32 * (side + gap);
            let mut y = 208. + (i / 5) as f32 * (side + 32.);
            let on = self.wish.picks.contains(&kind);
            let hot = self.hover == Some(Pick(i));
            self.hits.push(([x, y, side, side + 22.], Pick(i)));
            let col = if on { INK } else { SUB };
            c.center(
                kind.name(),
                x + side / 2.,
                y + side + 14.,
                110.,
                12.,
                1,
                col,
            );
            y -= if hot { 3. } else { 0. };
            c.shadow(x, y + 4., side, side, 19., 12., if on { 0.3 } else { 0.12 });
            if on {
                c.rect(x - 4., y - 4., side + 8., side + 8., 24., FLAME);
                c.rect(x - 1.8, y - 1.8, side + 3.6, side + 3.6, 21., PAPER);
            }
            NIGHT.set(dark);
            let t = &mut self.previews[i];
            let key = ms / t.interval(&now).clamp(33, 1000) as i64;
            let old = self.cards.get(&i).is_none_or(|c| c.0 != key);
            if old {
                let card = widgets::card(t, self.scale * side / 180., &now);
                self.cards.insert(i, (key, card));
            }
            NIGHT.set(false);
            let ((ox, oy), s) = (c.origin(), c.zoom());
            let at = |v: f32, o: f32| (o + v * s).round() as i32;
            let shown = if on || hot { 1. } else { 0.75 };
            c.over(&self.cards[&i].1, at(x, ox), at(y, oy), shown);
            if on {
                let (x, y) = (x + side - 5., y + 5.);
                c.dot(x, y, 11., WHITE);
                c.dot(x, y, 9.4, FLAME);
                c.icon("\u{E73E}", x, y, 9., 0xfffffffe);
            }
        }
        if self.wish.picks.contains(&Kind::Weather) {
            let y = 474.;
            if self.typing {
                c.rect(X - 2., y - 2., ROOM + 4., 44., 16., FLAME);
            }
            c.rect(X, y, ROOM, 40., 14., 0xffebecf1);
            c.icon("\u{E707}", X + 22., y + 20., 14., SUB);
            let city = self.wish.city.clone();
            if city.is_empty() && !self.typing {
                let hint = "Your city for the weather, for example Lisbon  ·  optional";
                c.label(hint, X + 42., y + 19.5, ROOM - 50., 14., 0, SUB);
            } else {
                c.label(&city, X + 42., y + 19.5, ROOM - 60., 14.5, 1, INK);
                if self.typing && ms / 530 % 2 == 0 {
                    let w = c.measure(&city, 14.5, 1).min(ROOM - 60.);
                    c.rect(X + 44. + w, y + 11., 1.5, 18., 0., INK);
                }
            }
            self.hits.push(([X, y, ROOM, 40.], City));
        }
        self.button(c, Next, X, 132., "Continue", true);
        self.button(c, Back, X + 146., 92., "Back", false);
    }
    fn toggle(
        &mut self,
        c: &mut Canvas,
        y: f32,
        icon: &str,
        words: [&str; 2],
        (go, on): (Go, bool),
    ) {
        let hot = self.hover == Some(go);
        c.rect(
            X,
            y,
            ROOM,
            62.,
            18.,
            if hot { 0xffeceef4 } else { 0xfff3f4f8 },
        );
        c.icon(icon, X + 30., y + 31., 18., if on { FLAME } else { SUB });
        c.label(words[0], X + 58., y + 21., 380., 15., 1, INK);
        c.label(words[1], X + 58., y + 41., 400., 12.5, 0, SUB);
        let x = X + ROOM - 62.;
        c.rect(
            x,
            y + 19.,
            44.,
            24.,
            12.,
            if on { FLAME } else { 0xffcfd3de },
        );
        c.dot(if on { x + 32. } else { x + 12. }, y + 30.6, 9., WHITE);
        self.hits.push(([X, y, ROOM, 62.], go));
    }
    fn places(&mut self, c: &mut Canvas) {
        self.head(c, "Where you find it", "Choose how you get to Dunes.");
        let w = self.wish.clone();
        let all = [
            (
                "\u{E8FC}",
                ["Start menu", "Find it by typing Dunes"],
                (Menu, w.menu),
            ),
            (
                "\u{E7F4}",
                ["Desktop icon", "Opens the gallery with all widgets"],
                (Desk, w.desk),
            ),
            (
                "\u{E7E8}",
                [
                    "Start with Windows",
                    "Your widgets are there when you sign in",
                ],
                (Login, w.login),
            ),
            (
                "\u{E90E}",
                [
                    "Taskbar button",
                    "One click opens your glass pane of widgets",
                ],
                (Bar, w.taskbar),
            ),
        ];
        for (i, (icon, words, go)) in all.into_iter().enumerate() {
            self.toggle(c, 160. + 72. * i as f32, icon, words, go);
        }
        let folder = setup::home();
        // Pictures show no name of a person.
        #[cfg(test)]
        let folder = folder.map(|_| r"C:\Users\You\AppData\Local\Programs\Dunes".to_string());
        #[cfg(not(test))]
        let folder = folder.map(|p| p.to_string_lossy().into_owned());
        if let Some(p) = folder {
            c.icon("\u{E8B7}", X + 9., 470., 13., SUB);
            c.label(&p, X + 26., 469.5, ROOM - 30., 12.5, 0, SUB);
        }
        let note = "Only for you, so Windows asks for no administrator.";
        c.label(note, X + 1., 492., ROOM, 12.5, 0, SUB);
        let go = if self.old > 0 { "Update" } else { "Install" };
        self.button(c, Next, X, 132., go, true);
        self.button(c, Back, X + 146., 92., "Back", false);
    }
    fn working(&mut self, c: &mut Canvas, age: f32) {
        if let Some(Err(why)) = self.result.clone() {
            self.head(c, "That did not work", &why);
            self.button(c, Next, X, 132., "Try again", true);
            self.button(c, Back, X + 146., 92., "Back", false);
            return;
        }
        let title = if self.old > 0 {
            "Updating Dunes"
        } else {
            "Installing Dunes"
        };
        self.head(c, title, "This only takes a moment.");
        let k = smooth(0., 2200., age);
        let k = if self.result.is_some() { k } else { k.min(0.9) };
        let (x, y) = (X + ROOM / 2., 318.);
        c.glow(x, y, 150., 0x30f2645c);
        c.arc(x, y, 72., 0., 360., 9., 0xffebecf1);
        c.arc(x, y, 72., -90., 359.9 * k, 9., FLAME);
        gallery::mark(c, x - 35., y - 35. + 3. * (age / 260.).sin(), 70.);
        let steps = [
            "Copying the program",
            "Adding the shortcuts",
            "Arranging your widgets",
        ];
        let text = steps[((k * 3.) as usize).min(2)];
        c.center(text, x, 424., 400., 14.5, 1, SUB);
    }
    fn people(&mut self, c: &mut Canvas, ms: i64) {
        let line = "Connect your accounts to see mail, meetings and chats on your widgets. \
                    You sign in with them in your own browser. Or skip this.";
        self.head(c, "Sign in, if you like", line);
        let step = account::step();
        let waiting = matches!(step, Step::Waiting(_));
        for (i, s) in account::SERVICES.into_iter().enumerate() {
            let y = 190. + i as f32 * 96.;
            c.shadow(X, y + 3., ROOM, 82., 22., 10., 0.1);
            c.rect(X, y, ROOM, 82., 22., WHITE);
            let (name, parts) = connect::emblem(c, i, X + 42., y + 41.);
            let who = account::who(s).filter(|w| !w.1).map(|w| w.0);
            let mine = matches!(step, Step::Waiting(w) if w == s);
            let ready = account::ready(s);
            let (text, col) = match (&who, &step) {
                (Some(w), _) => (w.clone(), GREEN),
                (_, Step::Waiting(w)) if *w == s => ("Waiting for your browser…".into(), FLAME),
                (_, Step::Failed(w, why)) if *w == s => (why.clone(), 0xffd8433f),
                _ if !ready => (later(s).into(), SUB),
                _ => (parts.to_string(), SUB),
            };
            c.label(name, X + 82., y + 30., 260., 16., 1, INK);
            c.label(&text, X + 82., y + 52., 330., 13., 0, col);
            let at = (X + ROOM - 130., y + 20.);
            if who.is_some() {
                c.dot(X + ROOM - 40., y + 41., 15., GREEN);
                c.icon("\u{E73E}", X + ROOM - 40., y + 41., 13., 0xfffffffe);
            } else if mine {
                let turn = ms as f32 * 0.36 % 360.;
                c.arc(at.0 - 20., y + 41., 9., turn, 260., 2.4, FLAME);
                self.button_at(c, Stop, at, 112., "Cancel", false);
            } else if ready && !waiting {
                self.button_at(c, Join(i), at, 112., "Sign in", false);
            }
        }
        let any = account::any();
        let go = if any { "Continue" } else { "Skip for now" };
        self.button(c, Next, X, 150., go, true);
        let note = "You can do this later under Accounts.";
        c.label(note, X + 168., H - 58., 340., 13., 0, SUB);
    }
    fn done(&mut self, c: &mut Canvas) {
        let line = if self.old > 0 {
            "The new version is in place, and your widgets are where you left them."
        } else {
            "Your widgets are waiting on the desktop. Right-click one to change it, or drag it \
             wherever you like."
        };
        self.head(c, "Dunes is ready", line);
        c.shadow(X, 208., ROOM, 190., 28., 14., 0.12);
        c.rect(X, 204., ROOM, 190., 28., WHITE);
        c.rect(X + 24., 228., 46., 46., 15., 0xfffff2c2);
        c.icon("\u{EC32}", X + 47., 251., 20., 0xff9a6a00);
        c.label("Built by one person", X + 86., 241., 400., 17., 1, INK);
        let free = "Free, without ads, for everyone.";
        c.label(free, X + 86., 263., 400., 13.5, 0, SUB);
        let ask = "If Dunes brightens your day, you can buy me a coffee.";
        c.label(ask, X + 25., 304., 490., 14., 0, SUB);
        let (x, y) = (X + 24., 330.);
        let hot = self.hover == Some(Coffee);
        let sun = [
            (0., 0xffffdd00),
            (1., if hot { 0xffffe95c } else { 0xffffd000 }),
        ];
        c.blend(x, y, 176., 42., 21., 20., &sun);
        c.center(
            "Buy me a coffee",
            x + 88.,
            y + 20.5,
            170.,
            14.5,
            1,
            0xff1d1a12,
        );
        self.hits.push(([x, y, 176., 42.], Coffee));
        self.button(c, Open, X, 150., "Open Dunes", true);
        self.button(c, Close, X + 164., 92., "Close", false);
    }
    fn sure(&mut self, c: &mut Canvas) {
        let line = match &self.result {
            Some(Err(why)) => why.clone(),
            _ => "This takes Dunes and its shortcuts off this PC. What you made can stay, in \
                  case you come back."
                .into(),
        };
        self.head(c, "Remove Dunes?", &line);
        let words = [
            "Also delete everything I made",
            "Widgets, notes, drawings and sign-ins. This cannot be undone.",
        ];
        self.toggle(c, 206., "\u{E74D}", words, (Wipe, self.wipe));
        self.button(c, Next, X, 150., "Remove", true);
        self.button(c, Close, X + 164., 112., "Keep it", false);
    }
    fn gone(&mut self, c: &mut Canvas) {
        let line = if self.wipe {
            "Your widgets, notes and sign-ins are deleted too. Thank you for trying it."
        } else {
            "Your widgets and notes are still saved, in case you come back. Thank you for \
             trying it."
        };
        self.head(c, "Dunes is gone", line);
        self.button(c, Close, X, 120., "Close", true);
    }
}
/// A build without its own app ID cannot sign in to this service yet.
fn later(s: Service) -> &'static str {
    match s {
        Service::Google => "Needs a key first. Dunes shows how, under Accounts.",
        _ => "Needs an app ID first. Dunes shows how, under Accounts.",
    }
}
/// A pleasant day for the pictures. No city is known yet.
fn example() -> crate::weather::Report {
    crate::weather::Report {
        city: "Lisbon".into(),
        temp: 21.,
        high: 24.,
        low: 14.,
        code: 1,
        cloud: 12.,
        rise: 372.,
        set: 1098.,
        offset: Local::now().offset().local_minus_utc() as i64,
        ..Default::default()
    }
}
/// Nothing is installed here. Each page is only painted.
#[cfg(test)]
pub fn shots(dir: &str, scale: f32) {
    for (n, (job, page)) in [
        (Job::Install, Page::Welcome),
        (Job::Install, Page::Look),
        (Job::Install, Page::Place),
        (Job::Install, Page::Work),
        (Job::Install, Page::People),
        (Job::Install, Page::Done),
        (Job::Remove, Page::Ask),
        (Job::Remove, Page::Gone),
    ]
    .into_iter()
    .enumerate()
    {
        let mut w = Wizard::new(job, scale);
        (w.wish, w.old) = (Wish::default(), 0);
        w.turn(page);
        w.since -= if page == Page::Work { 1300 } else { 5000 };
        let mut c = Canvas::new(px(W, scale), px(H, scale), scale);
        w.paint(&mut c, clock());
        c.png(&format!("{dir}/setup-{n}.png"));
    }
}
/// The installer as a film. Nothing is installed here either.
#[cfg(test)]
pub struct Reel(Wizard);
#[cfg(test)]
impl Reel {
    pub const PAGES: usize = 6;
    pub fn new(scale: f32) -> Self {
        let mut w = Wizard::new(Job::Install, scale);
        (w.wish, w.old) = (Wish::default(), 0);
        Self(w)
    }
    /// Page `i`, `age` milliseconds after it opened.
    pub fn frame(&mut self, i: usize, age: i64, dark: bool) -> Canvas {
        let all = [
            Page::Welcome,
            Page::Look,
            Page::Place,
            Page::Work,
            Page::People,
            Page::Done,
        ];
        let w = &mut self.0;
        let before = all[i.saturating_sub(1)].hour();
        (w.page, w.hour) = (all[i], (before, all[i].hour()));
        if w.wish.dark != dark {
            w.wish.dark = dark;
            w.cards.clear();
        }
        w.result = (age > 1700).then_some(Ok(()));
        let ms = clock();
        w.since = ms - age;
        let mut c = Canvas::new(px(W, w.scale), px(H, w.scale), w.scale);
        w.paint(&mut c, ms);
        c
    }
}
