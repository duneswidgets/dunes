//! Small windows that belong to one widget: the box for a new task, the market search and
//! the drawing pad. They close when the pointer goes to work somewhere else.
use crate::{
    draw::*,
    link::{self, Target},
    market::{self, Hit},
    model::*,
    more,
    native::*,
    sketch::{self, Sketch, Stroke, INKS, PAPERS},
    social::avatar,
    todo, App, Slide,
};
use std::{
    ptr::{null, null_mut},
    sync::{atomic::Ordering::Relaxed, mpsc},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const ROW: f32 = 47.;
const HEAD: f32 = 34.;
/// Where the list starts, and how much of it shows.
const LIST: f32 = 110.;
const VIEW: f32 = 338.;
const FIND: (f32, f32) = (356., LIST + VIEW + 34.);
/// The pad, with its drawing area.
const PAD: (f32, f32) = (424., 532.);
/// The paper, in the shape of the card it is for.
fn sheet(wide: f32) -> [f32; 4] {
    let h = 392. * 180. / wide;
    [16., 16. + (392. - h) / 2., 392., h]
}
const BRUSHES: [f32; 3] = [1.8, 4., 9.];

type Found = (String, Result<Vec<Hit>, String>);
pub struct Find {
    pub hits: Vec<Hit>,
    pub query: String,
    pub note: String,
    pub pick: usize,
    pub scroll: f32,
    rx: Option<mpsc::Receiver<Found>>,
}
pub struct Pad {
    pub sketch: Sketch,
    /// Width of the card.
    pub wide: f32,
    pub ink: usize,
    pub brush: usize,
    pub rub: bool,
    pub down: bool,
    undone: Vec<Stroke>,
    art: Option<Canvas>,
}
impl Pad {
    pub fn new(sketch: Sketch, wide: f32) -> Self {
        Self {
            sketch,
            wide,
            ink: 0,
            brush: 1,
            rub: false,
            down: false,
            undone: vec![],
            art: None,
        }
    }
}
pub enum Job {
    Task,
    Find(Find),
    Pad(Box<Pad>),
    Write(Box<Write>),
    Line(more::Ask),
}
/// A message on its way to someone.
pub struct Write {
    pub to: Target,
    pub busy: bool,
    pub sent: bool,
    pub note: String,
}
impl Write {
    pub fn new(to: Target) -> Self {
        Self {
            to,
            busy: false,
            sent: false,
            note: String::new(),
        }
    }
}
const WRITE: (f32, f32) = (400., 288.);
/// The field of the message, and the buttons below it.
const WORDS: [f32; 4] = [18., 76., 364., 138.];
const SEND: [f32; 4] = [284., 232., 98., 38.];
const ASIDE: [f32; 4] = [18., 232., 160., 38.];
pub fn paint_write(c: &mut Canvas, m: &Write, dark: bool) {
    let [paper, chip, text, soft] = ink(dark);
    let (w, h) = WRITE;
    c.rect(-2., -2., w + 4., h + 4., 0., paper);
    let name = m.to.name();
    avatar(c, name, 40., 39., 20.);
    c.label(name, 72., 30., 270., 17., 1, text);
    let line = match &m.to {
        // The answer goes to this address, whatever name the sender chose.
        Target::Mail(v) if v.address.is_empty() => v.subject.clone(),
        Target::Mail(v) => format!("{}  ·  {}", v.address, v.subject),
        Target::Chat(v) if v.address.is_empty() => "Teams chat".into(),
        Target::Chat(v) => v.address.clone(),
        Target::Phone(_, n) => format!("WhatsApp  ·  +{n}"),
    };
    c.label(&line, 72., 50., 280., 12.5, 0, soft);
    c.dot(w - 32., 34., 15., chip);
    cross(c, w - 32., 34., 4.6, text);
    let [x, y, fw, fh] = WORDS;
    c.rect(x, y, fw, fh, 16., chip);
    let (col, label) = match &m.to {
        Target::Mail(_) => (0xffe5533d, "Send"),
        Target::Chat(_) => (0xff6a6fe0, "Send"),
        Target::Phone(..) => (0xff1fa855, "Continue"),
    };
    let [x, y, bw, bh] = SEND;
    let light = mix(col, 0xffffffff, 0.2);
    let shade = if m.busy { 0.5 } else { 1. };
    c.blend(
        x,
        y,
        bw,
        bh,
        19.,
        30.,
        &[(0., fade(light, shade)), (1., fade(col, shade))],
    );
    let label = match (m.sent, m.busy) {
        (true, _) => "Sent",
        (_, true) => "Sending…",
        _ => label,
    };
    c.center(
        label,
        x + bw / 2.,
        y + bh / 2. - 0.5,
        bw,
        14.,
        1,
        0xfffffffe,
    );
    let mut at = 20.;
    if let Some((label, _)) = m.to.aside() {
        let [x, y, bw, bh] = ASIDE;
        c.rect(x, y, bw, bh, 19., chip);
        let call = label.contains("all");
        c.icon(
            if call { "\u{E717}" } else { "\u{E8A7}" },
            x + 21.,
            y + 19.,
            13.5,
            text,
        );
        c.label(label, x + 36., y + 18.5, bw - 42., 13.5, 1, text);
        at = 190.;
    }
    if !m.note.is_empty() {
        c.label(&m.note, at, 251., SEND[0] - at - 8., 12., 1, 0xffd9483b);
    }
}
/// One line of text for a widget.
const LINE: (f32, f32) = (336., 176.);
const TYPE: [f32; 4] = [16., 76., 304., 42.];
const DONE: [f32; 4] = [220., 129., 100., 34.];
pub fn paint_line(c: &mut Canvas, a: &more::Ask, dark: bool) {
    let [paper, chip, text, soft] = ink(dark);
    let (w, h) = LINE;
    c.rect(-2., -2., w + 4., h + 4., 0., paper);
    more::badge(c, 16., 16., 40., a.icon, a.tint);
    c.label(a.title, 67., 27., w - 112., 16., 1, text);
    c.label(&a.line, 67., 47., w - 80., 11.5, 0, soft);
    c.dot(w - 27., 26., 13., chip);
    cross(c, w - 27., 26., 4., text);
    let [x, y, fw, fh] = TYPE;
    c.rect(x, y, fw, fh, 14., chip);
    let [x, y, bw, bh] = DONE;
    let light = mix(a.tint, 0xffffffff, 0.18);
    c.blend(x, y, bw, bh, 17., 40., &[(0., light), (1., a.tint)]);
    let label = if a.again { "Add" } else { "Save" };
    c.center(
        label,
        x + bw / 2.,
        y + bh / 2. - 0.5,
        bw,
        13.5,
        1,
        0xfffffffe,
    );
    let (line, col) = if a.note.is_empty() {
        ("Enter works too", soft)
    } else {
        (a.note.as_str(), 0xffe0533f)
    };
    c.label(line, 18., y + bh / 2., x - 26., 11.5, 0, col);
}
pub struct Popup {
    pub hwnd: HWND,
    field: HWND,
    font: HFONT,
    tile: usize,
    scale: f32,
    size: (f32, f32),
    dark: bool,
    job: Job,
}
fn ink(dark: bool) -> [u32; 4] {
    if dark {
        [0xff1d212c, 0xff2b303e, 0xfff2f5fc, 0xff98a3b8]
    } else {
        [0xfffbfcfe, 0xffeceff5, 0xff1b202b, 0xff6f7888]
    }
}
pub fn blank() -> Find {
    Find {
        hits: vec![],
        query: String::new(),
        note: String::new(),
        pick: 0,
        scroll: 0.,
        rx: None,
    }
}
enum Line {
    Head(&'static str, String),
    Row(Hit),
}
/// What the list shows, from top to bottom: the watchlist and ideas, or what was searched.
fn lines(f: &Find, t: &Tile) -> Vec<(f32, Line)> {
    let mut all = vec![];
    if f.query.is_empty() {
        let known = market::popular();
        let mine: Vec<_> = t.spec.text.split(", ").collect();
        let count = format!("{} of {}", mine.len(), market::MOST);
        all.push(Line::Head("Your watchlist", count));
        for s in &mine {
            let hit = known.iter().find(|h| h.symbol == *s).cloned();
            all.push(Line::Row(hit.unwrap_or_else(|| {
                t.quotes.get(*s).map_or_else(|| Hit::plain(s), |q| q.hit())
            })));
        }
        all.push(Line::Head("Popular", String::new()));
        let rest = known.into_iter().filter(|h| !mine.contains(&&*h.symbol));
        all.extend(rest.map(Line::Row));
    } else {
        all.extend(f.hits.iter().cloned().map(Line::Row));
    }
    let mut y = 0.;
    all.into_iter()
        .map(|l| {
            let at = y;
            y += if matches!(l, Line::Head(..)) {
                HEAD
            } else {
                ROW
            };
            (at, l)
        })
        .collect()
}
fn rows(f: &Find, t: &Tile) -> Vec<(f32, Hit)> {
    let all = lines(f, t).into_iter();
    all.filter_map(|(y, l)| match l {
        Line::Row(h) => Some((y, h)),
        _ => None,
    })
    .collect()
}
fn deepest(f: &Find, t: &Tile) -> f32 {
    (rows(f, t).last().map_or(0., |r| r.0 + ROW) - VIEW).max(0.)
}
fn listed(t: &Tile, id: &str) -> Option<usize> {
    t.spec.text.split(", ").position(|s| s == id)
}
fn cross(c: &Canvas, x: f32, y: f32, r: f32, col: u32) {
    c.line(x - r, y - r, x + r, y + r, 1.7, col);
    c.line(x - r, y + r, x + r, y - r, 1.7, col);
}
pub fn paint_find(c: &mut Canvas, f: &Find, t: &Tile, dark: bool) {
    let [paper, chip, text, soft] = ink(dark);
    let (w, h) = FIND;
    c.rect(-2., -2., w + 4., h + 4., 0., paper);
    c.label(
        "Stocks, indexes and crypto",
        20.,
        29.,
        w - 80.,
        16.,
        1,
        text,
    );
    c.dot(w - 32., 29., 15., chip);
    cross(c, w - 32., 29., 4.6, text);
    c.rect(14., 54., w - 28., 42., 14., chip);
    c.icon("\u{E721}", 34., 75.5, 15., soft);
    if !f.query.is_empty() {
        cross(c, w - 34., 75., 3.8, soft);
    }
    let all = lines(f, t);
    if all.is_empty() {
        let note = if f.rx.is_some() {
            "Searching every market…"
        } else {
            "Nothing found. Try a company, index or coin."
        };
        c.center(note, w / 2., 214., w - 40., 13.5, 0, soft);
    }
    let st = c.save(0., 0., 1.);
    c.clip_box(0., LIST, w, VIEW);
    let mut n = 0;
    for (y, line) in &all {
        let y = LIST + y - f.scroll;
        let hit = match line {
            Line::Head(title, count) => {
                c.label(title, 20., y + 18., 200., 12.5, 1, soft);
                c.text(count, w - 140., y + 18., 120., 12.5, 0, soft, 2);
                continue;
            }
            Line::Row(hit) => hit,
        };
        n += 1;
        if y + ROW < LIST || y > LIST + VIEW {
            continue;
        }
        let on = listed(t, &hit.symbol).is_some();
        if n - 1 == f.pick {
            c.rect(10., y, w - 20., ROW - 3., 13., chip);
        }
        let hue = market::tint(&hit.sort);
        c.blend(
            20.,
            y + 7.,
            30.,
            30.,
            10.,
            60.,
            &[(0., mix(hue, 0xffffffff, 0.3)), (1., hue)],
        );
        let letter = hit.name.chars().find(|c| c.is_alphanumeric());
        let letter = letter.unwrap_or('•').to_uppercase().to_string();
        c.center(&letter, 35., y + 21., 28., 15., 1, 0xffffffff);
        // What is on the list also shows its price.
        let quote = t.quotes.get(&hit.symbol).filter(|q| on && q.price > 0.);
        let room = w - if quote.is_some() { 212. } else { 122. };
        c.label(&hit.name, 60., y + 14.5, room, 14., 1, text);
        if on && !f.query.is_empty() {
            c.label("On your watchlist", 60., y + 31., room, 11.5, 1, 0xff22a06b);
        } else {
            let line = [hit.symbol.trim_start_matches('^'), &hit.place, &hit.sort];
            let line: Vec<_> = line.iter().filter(|s| !s.is_empty()).copied().collect();
            c.label(&line.join("  ·  "), 60., y + 31., room, 11.5, 0, soft);
        }
        if let Some(q) = quote {
            let price = market::money(q.price, &q.unit, &q.sort);
            c.text(&price, w - 154., y + 14.5, 98., 13., 1, text, 2);
            if let Some(p) = q.percent {
                let col = if p < 0. { 0xffe0485c } else { 0xff22a06b };
                let sign = if p < 0. { '\u{2212}' } else { '+' };
                let p = format!("{sign}{:.2}%", p.abs());
                c.text(&p, w - 154., y + 31., 98., 11.5, 1, col, 2);
            }
        }
        let (x, y) = (w - 33., y + 22.);
        if on {
            c.dot(x, y, 11.5, fade(0xffe0485c, 0.16));
            cross(c, x, y, 3.8, 0xffe0485c);
        } else {
            c.arc(x, y, 11., 0., 360., 1.3, fade(soft, 0.6));
            c.line(x - 4.5, y, x + 4.5, y, 1.6, text);
            c.line(x, y - 4.5, x, y + 4.5, 1.6, text);
        }
    }
    c.restore(st);
    let deep = deepest(f, t);
    if deep > 0. {
        let size = VIEW * VIEW / (VIEW + deep);
        let y = LIST + (VIEW - size) * f.scroll / deep;
        c.rect(w - 6., y, 3., size, 1.5, fade(soft, 0.5));
    }
    let note = if f.note.is_empty() {
        "+ adds   ·   \u{00d7} removes   ·   click a name to show it"
    } else {
        &f.note
    };
    c.center(note, w / 2., h - 16., w - 24., 11.5, 0, soft);
}
fn tools() -> Vec<([f32; 4], Tool)> {
    let mut v = vec![];
    for i in 0..INKS.len() {
        v.push(([16. + i as f32 * 33., 420., 33., 34.], Tool::Ink(i)));
    }
    for i in 0..3 {
        v.push(([312. + i as f32 * 33., 420., 33., 34.], Tool::Brush(i)));
    }
    for (i, t) in [Tool::Rub, Tool::Undo, Tool::Redo, Tool::Clear]
        .into_iter()
        .enumerate()
    {
        v.push(([16. + i as f32 * 44., 472., 40., 40.], t));
    }
    for i in 0..PAPERS.len() {
        v.push((
            [
                198. + (i % 3) as f32 * 26.,
                470. + (i / 3) as f32 * 23.,
                25.,
                23.,
            ],
            Tool::Paper(i as u8),
        ));
    }
    v.push(([296., 472., 112., 40.], Tool::Done));
    v
}
#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Ink(usize),
    Brush(usize),
    Paper(u8),
    Rub,
    Undo,
    Redo,
    Clear,
    Done,
}
pub fn paint_pad(c: &mut Canvas, p: &mut Pad, dark: bool) {
    let [paper, chip, text, soft] = ink(dark);
    let (w, h) = PAD;
    c.rect(-2., -2., w + 4., h + 4., 0., paper);
    let s = c.zoom();
    let [x, y, side, tall] = sheet(p.wide);
    let k = side / p.wide;
    if p.art.is_none() {
        let mut art = Canvas::new((side * s) as i32, (tall * s) as i32, s);
        art.card = p.wide;
        p.sketch.draw(&art, k);
        art.round_off(side, tall, 16.);
        p.art = Some(art);
    }
    let art = p.art.as_ref().unwrap();
    c.over(art, (x * s) as i32, (y * s) as i32, 1.);
    if p.down {
        if let Some(last) = p.sketch.strokes.last() {
            let st = c.save(x, y, 1.);
            c.clip(side, tall, 16.);
            p.sketch.line(c, last, k);
            c.restore(st);
        }
    } else if p.sketch.strokes.is_empty() {
        let faint = if matches!(p.sketch.paper, 1 | 5) {
            0x80ffffff
        } else {
            0x70303440
        };
        c.center("Draw anything", 212., 204., 300., 20., 1, faint);
    }
    for ([x, y, w, h], tool) in tools() {
        let (mx, my) = (x + w / 2., y + h / 2.);
        match tool {
            Tool::Ink(i) => {
                let on = i == p.ink && !p.rub;
                if on {
                    c.arc(mx, my, 14.5, 0., 360., 2., text);
                }
                c.dot(mx, my, if on { 10.5 } else { 11.5 }, INKS[i]);
                c.arc(mx, my, 11., 0., 360., 1., 0x30000000);
            }
            Tool::Brush(i) => {
                if i == p.brush {
                    c.dot(mx, my, 15., chip);
                }
                c.dot(mx, my, [2.2, 4.4, 8.][i], text);
            }
            Tool::Paper(i) => {
                let on = i == p.sketch.paper;
                c.rect(mx - 9., my - 8., 18., 16., 5., fade(soft, 0.55));
                c.rect(mx - 8., my - 7., 16., 14., 4., PAPERS[i as usize]);
                if on {
                    c.dot(mx, my, 2.6, 0xfff07c3c);
                }
            }
            Tool::Done => {
                c.rect(x, y, w, h, 14., 0xfff07c3c);
                c.center("Done", mx, my - 0.5, w, 15., 1, 0xffffffff);
            }
            _ => {
                let (icon, live) = match tool {
                    Tool::Rub => ("\u{E75C}", true),
                    Tool::Undo => ("\u{E7A7}", !p.sketch.strokes.is_empty()),
                    Tool::Redo => ("\u{E7A6}", !p.undone.is_empty()),
                    _ => ("\u{E74D}", !p.sketch.strokes.is_empty()),
                };
                let on = tool == Tool::Rub && p.rub;
                c.rect(x, y, w, h, 13., if on { text } else { chip });
                let col = if on {
                    paper
                } else if live {
                    text
                } else {
                    fade(soft, 0.5)
                };
                c.icon(icon, mx, my, 16., col);
            }
        }
    }
}
impl App {
    /// Where a widget's card is on the screen, with its scale.
    unsafe fn spot(&self, i: usize) -> Option<(POINT, f32)> {
        if !self.windows[i].is_null() {
            let r = rect(self.windows[i]);
            let p = POINT {
                x: r.left,
                y: r.top,
            };
            return Some((p, self.scale * self.layout.tiles[i].spec.scale()));
        }
        let (x, y) = self.pane_spot(i)?;
        let r = rect(self.panel);
        let p = POINT {
            x: r.left + px(x, self.scale),
            y: r.top + px(y, self.scale),
        };
        Some((p, self.scale))
    }
    unsafe fn raise(&mut self, i: usize, at: POINT, size: (f32, f32), scale: f32, job: Job) {
        self.close_popup(false);
        let (w, h) = (px(size.0, scale), px(size.1, scale));
        let p = if matches!(job, Job::Task) {
            at
        } else {
            fit(at, w, h, above_bar(at))
        };
        let hwnd = window(POPUP, p, w, h);
        let dark = self.layout.tiles[i].spec.dark(NIGHT.get());
        let mut field = null_mut();
        let mut font = null_mut();
        let spot = match &job {
            Job::Task => Some((8., size.1 / 2. - 9.5, size.0 - 16., 19., 13.5)),
            Job::Find(_) => Some((52., 64., size.0 - 104., 22., 16.)),
            Job::Pad(_) => None,
            Job::Write(_) => {
                let [x, y, w, h] = WORDS;
                Some((x + 14., y + 12., w - 28., h - 24., 15.))
            }
            Job::Line(_) => {
                let [x, y, w, _] = TYPE;
                Some((x + 14., y + 10., w - 28., 22., 16.))
            }
        };
        let letter = if let Job::Write(m) = &job {
            Some(self.drafts.get(m.to.key()).cloned().unwrap_or_default())
        } else {
            None
        };
        if let Some((x, y, w, h, size)) = spot {
            let [paper, chip, text, _] = ink(dark);
            let back = if matches!(job, Job::Task) {
                paper
            } else {
                chip
            };
            let bgr = |c: u32| (c & 255) << 16 | (c & 0xff00) | (c >> 16 & 255);
            PAPER.store(bgr(back), Relaxed);
            INKED.store(bgr(text), Relaxed);
            font = CreateFontW(
                -px(size, scale),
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
            field = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                wide(letter.as_deref().unwrap_or("")).as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | if letter.is_some() {
                        ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN
                    } else if matches!(&job, Job::Line(a) if a.hidden) {
                        ES_AUTOHSCROLL | ES_PASSWORD
                    } else {
                        ES_AUTOHSCROLL
                    } as u32,
                px(x, scale),
                px(y, scale),
                px(w, scale),
                px(h, scale),
                hwnd,
                null_mut(),
                windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
                null(),
            );
            SendMessageW(field, WM_SETFONT, font as _, 1);
            let most = match &job {
                Job::Write(_) => 3000,
                Job::Line(_) => 160,
                _ => 60,
            };
            SendMessageW(field, EM_SETLIMITTEXT, most, 0);
            let end = letter.map_or(0, |l| wide(&l).len() - 1);
            SendMessageW(field, EM_SETSEL, end, end as isize);
            let cue = match &job {
                Job::Task => "New task",
                Job::Line(a) => a.cue,
                _ => "Search stocks, indexes, crypto",
            };
            if let Job::Line(a) = &job {
                SetWindowTextW(field, wide(&a.text).as_ptr());
                SendMessageW(field, EM_SETSEL, 0, -1);
            }
            SendMessageW(field, EM_SETCUEBANNER, 1, wide(cue).as_ptr() as isize);
        }
        // Known before it takes the focus, so the pane behind it stays open.
        ASKING.store(hwnd, Relaxed);
        self.popup = Some(Popup {
            hwnd,
            field,
            font,
            tile: i,
            scale,
            size,
            dark,
            job,
        });
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(if field.is_null() { hwnd } else { field });
        self.draw_popup();
    }
    pub(crate) unsafe fn ask_task(&mut self, i: usize) {
        let Some((p, s)) = self.spot(i) else { return };
        let (x, y) = todo::slot(&self.layout.tiles[i]);
        let at = POINT {
            x: p.x + px(x, s),
            y: p.y + px(y + 1., s),
        };
        self.raise(i, at, (156., 28.5), s, Job::Task);
    }
    pub(crate) unsafe fn ask_symbol(&mut self, i: usize) {
        let Some((p, s)) = self.spot(i) else { return };
        // Beside the card, so the watchlist stays in view while it changes.
        let (cw, ch) = (px(self.layout.tiles[i].spec.wide(), s), px(180., s));
        let (w, h) = (px(FIND.0, self.scale), px(FIND.1, self.scale));
        let a = above_bar(p);
        let gap = px(10., s);
        let (mid, right) = (p.y + (ch - h) / 2, p.x + cw - w);
        let spots = [
            (right, p.y + ch + gap),
            (right, p.y - h - gap),
            (p.x + cw + gap, mid),
            (p.x - w - gap, mid),
        ];
        let free = |&(x, y): &(i32, i32)| {
            let (dx, dy) = (x.clamp(a.left, a.right - w), y.clamp(a.top, a.bottom - h));
            // Sliding along an edge is fine as long as the card stays uncovered.
            dx + w <= p.x || dx >= p.x + cw || dy + h <= p.y || dy >= p.y + ch
        };
        let (x, y) = spots.into_iter().find(free).unwrap_or(spots[0]);
        let at = POINT { x, y };
        self.raise(i, at, FIND, self.scale, Job::Find(blank()));
    }
    pub(crate) unsafe fn ask_drawing(&mut self, i: usize) {
        let Some((p, s)) = self.spot(i) else { return };
        let t = &mut self.layout.tiles[i];
        if t.file.is_empty() {
            t.file = crate::clock_ms().to_string();
        }
        let pad = Pad::new(sketch::load(&t.file), t.spec.wide());
        let at = POINT {
            x: p.x + px(t.spec.wide() / 2., s) - px(PAD.0 / 2., self.scale),
            y: p.y + px(90., s) - px(PAD.1 / 2., self.scale),
        };
        self.raise(i, at, PAD, self.scale, Job::Pad(Box::new(pad)));
    }
    /// Ask for one line of text, over the card it is for.
    pub(crate) unsafe fn ask_line(&mut self, i: usize, what: u8) {
        let Some((p, s)) = self.spot(i) else { return };
        let mid = px(self.layout.tiles[i].spec.wide() / 2., s);
        let at = POINT {
            x: p.x + mid - px(LINE.0 / 2., self.scale),
            y: p.y + px(8., s),
        };
        let job = Job::Line(more::ask(&self.layout.tiles[i], what));
        self.raise(i, at, LINE, self.scale, job);
    }
    unsafe fn take_line(&mut self) {
        let Some(p) = &mut self.popup else { return };
        let Job::Line(a) = &mut p.job else { return };
        let i = p.tile;
        let Some(t) = self.layout.tiles.get_mut(i) else {
            return;
        };
        match more::answer(t, a.what, &value(p.field), &chrono::Local::now()) {
            Ok(()) => {
                t.transition = crate::clock_ms();
                t.was = Snap::default();
                let again = a.again;
                a.note.clear();
                SetWindowTextW(p.field, wide("").as_ptr());
                self.show_change(i);
                if again {
                    self.draw_popup();
                } else {
                    self.close_popup(true);
                }
            }
            Err(e) => {
                a.note = e;
                self.draw_popup();
            }
        }
    }
    /// A small window to answer someone, beside the card it came from.
    pub(crate) unsafe fn ask_words(&mut self, i: usize, to: Target) {
        let Some((p, s)) = self.spot(i) else { return };
        let w = px(WRITE.0, self.scale);
        let mid = px(self.layout.tiles[i].spec.wide() / 2., s);
        let at = POINT {
            x: p.x + mid - w / 2,
            y: p.y + px(16., s),
        };
        let job = Job::Write(Box::new(Write::new(to)));
        self.raise(i, at, WRITE, self.scale, job);
    }
    /// Send what was written. This runs only when the person presses the button.
    unsafe fn send_words(&mut self) {
        let home = self.home as usize;
        let Some(p) = &mut self.popup else { return };
        let Job::Write(m) = &mut p.job else { return };
        if m.busy || m.sent {
            return;
        }
        let words = value(p.field).replace("\r\n", "\n");
        if words.trim().is_empty() {
            m.note = "Write something first".into();
            return self.draw_popup();
        }
        if self.outbox.is_some() {
            m.note = "One moment, the last one is leaving".into();
            return self.draw_popup();
        }
        let to = m.to.clone();
        if matches!(to, Target::Phone(..)) {
            // WhatsApp opens with the text filled in and sends when the person says so.
            let opened = link::send(&to, &words).and_then(|a| {
                let ok = a.is_some_and(|a| launch(&a));
                ok.then_some(()).ok_or("WhatsApp did not open".into())
            });
            match opened {
                Ok(()) => {
                    self.close_popup(false);
                    self.drafts.remove(to.key());
                }
                Err(e) => {
                    m.note = e;
                    self.draw_popup();
                }
            }
            return;
        }
        m.busy = true;
        m.note.clear();
        EnableWindow(p.field, 0);
        let (tx, rx) = mpsc::channel();
        self.outbox = Some((to.key().to_string(), rx));
        std::thread::spawn(move || {
            if tx.send(link::send(&to, &words).map(|_| ())).is_ok() {
                PostMessageW(home as HWND, WROTE, 0, 0);
            }
        });
        self.draw_popup();
    }
    pub(crate) unsafe fn wrote(&mut self) {
        let Some((key, rx)) = self.outbox.take() else {
            return;
        };
        let Ok(res) = rx.try_recv() else { return };
        if res.is_ok() {
            self.drafts.remove(&key);
        }
        let Some(p) = &mut self.popup else { return };
        let Job::Write(m) = &mut p.job else { return };
        if m.to.key() != key {
            return;
        }
        m.busy = false;
        match res {
            Ok(()) => {
                m.sent = true;
                SetWindowTextW(p.field, wide("").as_ptr());
                SetTimer(self.home, 7, 900, None);
            }
            Err(e) => {
                m.note = e;
                EnableWindow(p.field, 1);
                SetFocus(p.field);
            }
        }
        self.draw_popup();
    }
    /// Keep what was made and put the window away. `back` returns to the glass pane.
    pub(crate) unsafe fn close_popup(&mut self, back: bool) {
        let Some(p) = self.popup.take() else { return };
        KillTimer(self.home, 6);
        match &p.job {
            Job::Task => self.add_task(p.tile, &value(p.field)),
            Job::Pad(pad) => self.keep_drawing(p.tile, &pad.sketch),
            Job::Write(m) => {
                // An unfinished message waits in memory for the next click.
                KillTimer(self.home, 7);
                let words = value(p.field);
                if words.trim().is_empty() || m.sent {
                    self.drafts.remove(m.to.key());
                } else {
                    self.drafts.insert(m.to.key().into(), words);
                }
            }
            _ => (),
        }
        ASKING.store(null_mut(), Relaxed);
        if back && self.slide == Slide::Open {
            SetForegroundWindow(self.panel);
        }
        DestroyWindow(p.hwnd);
        if !p.font.is_null() {
            DeleteObject(p.font);
        }
        if self.slide == Slide::Open && !back && GetForegroundWindow() != self.panel {
            self.close_pane();
        }
    }
    unsafe fn show_change(&mut self, i: usize) {
        self.persist();
        self.keys[i] = None;
        self.next_check = 0;
        if let Some(s) = self.glass.sprites.get_mut(&i) {
            s.card = None;
        }
        self.tick();
        self.frame_pane();
        self.stage.sprites.remove(&i);
        self.frame_home();
    }
    unsafe fn add_task(&mut self, i: usize, text: &str) {
        let Some(t) = self.layout.tiles.get_mut(i) else {
            return;
        };
        if t.kind() != Kind::Reminders || text.trim().is_empty() {
            return;
        }
        if todo::add(t, text).is_err() {
            windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
        }
        self.show_change(i);
    }
    unsafe fn keep_drawing(&mut self, i: usize, s: &Sketch) {
        let Some(t) = self.layout.tiles.get_mut(i) else {
            return;
        };
        if t.kind() != Kind::Sketch {
            return;
        }
        if s.strokes.is_empty() && s.paper == 0 {
            t.file.clear();
        } else if let Err(e) = sketch::save(&t.file, s) {
            message(self.home, &format!("Could not save this drawing.\n{e}"));
        }
        self.show_change(i);
    }
    pub(crate) unsafe fn draw_popup(&mut self) {
        let Some(p) = &mut self.popup else { return };
        let Some(t) = self.layout.tiles.get(p.tile) else {
            return;
        };
        let s = p.scale;
        let mut c = Canvas::new(px(p.size.0, s), px(p.size.1, s), s);
        c.dark = false;
        match &mut p.job {
            Job::Task => {
                let [paper, ..] = ink(p.dark);
                let (w, h) = p.size;
                c.rect(-1., -1., w + 2., h + 2., 0., paper);
                let color = t.spec.accent(if p.dark { 0xffb7a1ff } else { 0xff7350e6 });
                c.rect(8., h - 4.5, w - 16., 1.8, 0.9, color);
            }
            Job::Find(f) => paint_find(&mut c, f, t, p.dark),
            Job::Pad(pad) => paint_pad(&mut c, pad, p.dark),
            Job::Write(m) => paint_write(&mut c, m, p.dark),
            Job::Line(a) => paint_line(&mut c, a, p.dark),
        }
        blit(p.hwnd, &c, 0, 0);
    }
    unsafe fn look_up(&mut self) {
        KillTimer(self.home, 6);
        let home = self.home as usize;
        let Some(p) = &mut self.popup else { return };
        let Job::Find(f) = &mut p.job else { return };
        if f.query.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        f.rx = Some(rx);
        let query = f.query.clone();
        std::thread::spawn(move || {
            let found = market::search(&query);
            if tx.send((query, found)).is_ok() {
                PostMessageW(home as HWND, FOUND, 0, 0);
            }
        });
        self.draw_popup();
    }
    /// Act on the chosen row. `remove` is the button at its end.
    unsafe fn pick_symbol(&mut self, remove: bool) {
        let Some(p) = &mut self.popup else { return };
        let Job::Find(f) = &mut p.job else { return };
        let Some(t) = self.layout.tiles.get_mut(p.tile) else {
            return;
        };
        let Some((_, hit)) = rows(f, t).get(f.pick).cloned() else {
            return;
        };
        let now = crate::clock_ms();
        f.note = match listed(t, &hit.symbol) {
            Some(at) if !remove => {
                market::turn(t, at);
                format!("Showing {}", hit.name)
            }
            _ => match market::toggle(t, &hit.symbol) {
                Ok(true) => format!("{} is on your watchlist", hit.name),
                Ok(false) => format!("{} removed", hit.name),
                Err(e) => e,
            },
        };
        t.transition = now;
        t.was = Snap::default();
        f.scroll = f.scroll.min(deepest(f, t));
        let i = p.tile;
        self.show_change(i);
        self.draw_popup();
    }
    unsafe fn use_tool(&mut self, tool: Tool) {
        let Some(p) = &mut self.popup else { return };
        let Job::Pad(pad) = &mut p.job else { return };
        match tool {
            Tool::Ink(i) => {
                pad.ink = i;
                pad.rub = false;
            }
            Tool::Brush(i) => pad.brush = i,
            Tool::Rub => pad.rub = !pad.rub,
            Tool::Paper(i) => {
                pad.sketch.paper = i;
                // Dark ink on dark paper would draw nothing you can see.
                if matches!(i, 1 | 5) && pad.ink == 0 {
                    pad.ink = 1;
                } else if !matches!(i, 1 | 5) && pad.ink == 1 {
                    pad.ink = 0;
                }
            }
            Tool::Undo => pad.undone.extend(pad.sketch.strokes.pop()),
            Tool::Redo => pad.sketch.strokes.extend(pad.undone.pop()),
            Tool::Clear => {
                // Undo brings a cleared drawing back one line at a time.
                pad.undone = pad.sketch.strokes.drain(..).rev().collect();
            }
            Tool::Done => return self.close_popup(true),
        }
        pad.art = None;
        self.draw_popup();
    }
    /// Messages for the open popup. `true` when it used one.
    pub(crate) unsafe fn popup_message(&mut self, m: &MSG) -> bool {
        let Some(p) = &mut self.popup else {
            return false;
        };
        let (own, typing) = (m.hwnd == p.hwnd, m.hwnd == p.field && !p.field.is_null());
        if m.hwnd == self.home {
            match m.message {
                WM_TIMER if m.wParam == 6 => self.look_up(),
                WM_TIMER if m.wParam == 7 => self.close_popup(true),
                TYPED => {
                    if let Job::Find(f) = &mut p.job {
                        f.query = value(p.field).trim().to_string();
                        f.note.clear();
                        f.pick = 0;
                        f.scroll = 0.;
                        if f.query.is_empty() {
                            f.hits.clear();
                        }
                        SetTimer(self.home, 6, 240, None);
                        self.draw_popup();
                    }
                }
                FOUND => {
                    if let Job::Find(f) = &mut p.job {
                        if let Some((q, res)) = f.rx.as_ref().and_then(|r| r.try_recv().ok()) {
                            f.rx = None;
                            if q == f.query {
                                match res {
                                    Ok(hits) => f.hits = hits,
                                    Err(_) => f.note = "No connection. Try again.".into(),
                                }
                                f.pick = 0;
                            }
                            self.draw_popup();
                        }
                    }
                }
                _ => return false,
            }
            return true;
        }
        if !own && !typing {
            return false;
        }
        let s = p.scale;
        let (x, y) = (
            (m.lParam as i16) as f32 / s,
            ((m.lParam >> 16) as i16) as f32 / s,
        );
        match m.message {
            WM_PAINT if own => {
                ValidateRect(p.hwnd, null());
                self.draw_popup();
            }
            HIDE if own => {
                // Windows also reports the moment before the popup takes the focus.
                if GetForegroundWindow() != p.hwnd {
                    self.close_popup(false);
                }
            }
            WM_KEYDOWN => match m.wParam as u16 {
                VK_ESCAPE => {
                    if typing && !matches!(p.job, Job::Write(_)) {
                        SetWindowTextW(p.field, wide("").as_ptr());
                    }
                    self.close_popup(true);
                }
                VK_RETURN => match &p.job {
                    Job::Task => {
                        let text = value(p.field);
                        let i = p.tile;
                        SetWindowTextW(p.field, wide("").as_ptr());
                        if text.trim().is_empty() {
                            return {
                                self.close_popup(true);
                                true
                            };
                        }
                        // Ready for the next one, a row further down.
                        self.add_task(i, &text);
                        self.ask_task(i);
                    }
                    Job::Find(_) => self.pick_symbol(false),
                    Job::Line(_) => self.take_line(),
                    Job::Pad(_) => self.close_popup(true),
                    Job::Write(_) => {
                        if GetKeyState(VK_CONTROL as i32) >= 0 {
                            return false;
                        }
                        self.send_words();
                    }
                },
                k @ (VK_UP | VK_DOWN) => {
                    if let (Job::Find(f), Some(t)) = (&mut p.job, self.layout.tiles.get(p.tile)) {
                        let all = rows(f, t);
                        f.pick = if k == VK_UP {
                            f.pick.saturating_sub(1)
                        } else {
                            (f.pick + 1).min(all.len().saturating_sub(1))
                        };
                        if let Some((y, _)) = all.get(f.pick) {
                            // The first row brings its heading along.
                            let top = if f.pick == 0 { 0. } else { *y };
                            f.scroll = f
                                .scroll
                                .clamp((y + ROW - VIEW).max(0.), top.max(y + ROW - VIEW));
                        }
                        self.draw_popup();
                    }
                }
                VK_Z if own && GetKeyState(VK_CONTROL as i32) < 0 => self.use_tool(Tool::Undo),
                VK_Y if own && GetKeyState(VK_CONTROL as i32) < 0 => self.use_tool(Tool::Redo),
                _ => return false,
            },
            WM_MOUSEWHEEL if matches!(p.job, Job::Write(_)) => return false,
            WM_MOUSEWHEEL => {
                if let (Job::Find(f), Some(t)) = (&mut p.job, self.layout.tiles.get(p.tile)) {
                    let step = ((m.wParam >> 16) as i16) as f32 / 120. * ROW * 1.5;
                    f.scroll = (f.scroll - step).clamp(0., deepest(f, t));
                    self.draw_popup();
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if own => match &mut p.job {
                Job::Write(m) => {
                    let on = |[a, b, w, h]: [f32; 4]| x >= a && y >= b && x < a + w && y < b + h;
                    if (x - WRITE.0 + 32.).hypot(y - 34.) < 22. {
                        self.close_popup(true);
                    } else if on(SEND) {
                        self.send_words();
                    } else if let Some((_, address)) = m.to.aside().filter(|_| on(ASIDE)) {
                        self.close_popup(false);
                        launch(&address);
                    } else {
                        SetFocus(p.field);
                    }
                }
                Job::Line(_) => {
                    let [a, b, w, h] = DONE;
                    if (x - LINE.0 + 27.).hypot(y - 26.) < 20. {
                        self.close_popup(true);
                    } else if x >= a && y >= b && x < a + w && y < b + h {
                        self.take_line();
                    } else {
                        SetFocus(p.field);
                    }
                }
                Job::Find(f) => {
                    if (x - FIND.0 + 32.).hypot(y - 29.) < 22. {
                        self.close_popup(true);
                        return true;
                    }
                    if (54.0..96.).contains(&y) && x > FIND.0 - 54. {
                        SetWindowTextW(p.field, wide("").as_ptr());
                    } else if (LIST..LIST + VIEW).contains(&y) {
                        let at = y - LIST + f.scroll;
                        let t = self.layout.tiles.get(p.tile);
                        let all = t.map_or(vec![], |t| rows(f, t));
                        if let Some(n) = all.iter().position(|r| at >= r.0 && at < r.0 + ROW) {
                            f.pick = n;
                            self.pick_symbol(x > FIND.0 - 56.);
                        }
                    }
                    if let Some(p) = &self.popup {
                        SetFocus(p.field);
                    }
                }
                Job::Pad(pad) => {
                    let tool = tools()
                        .into_iter()
                        .find(|([a, b, w, h], _)| x >= *a && y >= *b && x < a + w && y < b + h);
                    if let Some((_, tool)) = tool {
                        self.use_tool(tool);
                    } else if let (Some(at), true) =
                        (on_sheet(pad.wide, x, y, 0.), pad.sketch.room())
                    {
                        pad.undone.clear();
                        pad.sketch.strokes.push(Stroke {
                            ink: if pad.rub { 0 } else { INKS[pad.ink] },
                            width: BRUSHES[pad.brush] * if pad.rub { 2. } else { 1. },
                            pts: vec![at],
                        });
                        pad.down = true;
                        SetCapture(p.hwnd);
                        self.draw_popup();
                    }
                }
                _ => (),
            },
            WM_MOUSEMOVE if own => {
                if let Job::Pad(pad) = &mut p.job {
                    if pad.down {
                        let at = on_sheet(pad.wide, x, y, 80.);
                        let line = pad.sketch.strokes.last_mut().unwrap();
                        if let Some(at) = at {
                            let last = *line.pts.last().unwrap();
                            let gap = (at.0 - last.0).abs() + (at.1 - last.1).abs();
                            if gap > 5 && line.pts.len() < 8000 {
                                line.pts.push(at);
                            }
                        }
                        self.draw_popup();
                    }
                }
            }
            WM_LBUTTONUP if own => {
                if let Job::Pad(pad) = &mut p.job {
                    if pad.down {
                        pad.down = false;
                        pad.art = None;
                        ReleaseCapture();
                        self.draw_popup();
                    }
                }
            }
            _ => return false,
        }
        true
    }
}
/// A point on the paper in tenths of a card pixel.
fn on_sheet(wide: f32, x: f32, y: f32, slack: f32) -> Option<(i16, i16)> {
    let [a, b, w, h] = sheet(wide);
    let k = wide / w;
    let inside = x > a - slack && x < a + w + slack && y > b - slack && y < b + h + slack;
    let (x, y) = ((x - a) * k, (y - b) * k);
    inside.then_some(((x * 10.) as i16, (y * 10.) as i16))
}
