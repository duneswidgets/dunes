use crate::{draw::*, model::*, sky, stage, widgets::*};
use chrono::{DateTime, Local, Timelike};

pub const WIDTH: i32 = 1240;
pub const HEIGHT: i32 = 760;
/// Top of the scrolling area, and left edge of the grid.
pub const TOP: f32 = 96.;
pub const LEFT: f32 = 236.;
const GRID: f32 = 980.;
const ROW: f32 = 238.;
pub const HERO: f32 = 184.;
/// Sprite id of the banner. Widgets use their index.
pub const BANNER: usize = usize::MAX;
/// The editor is laid out on its own sheet, moved beside the sidebar.
pub const SHEET: (f32, f32) = (200., -12.);
const GROUPS: [(&str, &str); 10] = [
    ("All widgets", "\u{E71D}"),
    ("Time", "\u{E823}"),
    ("Sky and weather", "\u{E706}"),
    ("Productivity", "\u{E8FD}"),
    ("Calm and play", "\u{EB51}"),
    ("System", "\u{E950}"),
    ("Games", "\u{E7FC}"),
    ("Installed", "\u{E896}"),
    ("People and meetings", "\u{E716}"),
    ("Web and travel", "\u{E774}"),
];
/// The order in the sidebar.
const ORDER: [usize; 10] = [0, 9, 8, 1, 3, 2, 4, 5, 6, 7];
const TABS: [(&str, &str); 5] = [
    ("Gallery", "\u{E8A9}"),
    ("On the desktop", "\u{E7F4}"),
    ("Glass pane", "\u{E90E}"),
    ("Accounts", "\u{E71B}"),
    ("Thanks and about", "\u{EB51}"),
];
/// The tab with the accounts. It shows no widgets.
pub const ACCOUNTS: usize = 3;
pub const ABOUT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Tab(usize),
    Group(usize),
    New,
    Close,
    Minimize,
    Target(bool),
    /// The shape of new widgets.
    Shape(Form),
    /// The world of new widgets, or of everything on the desktop or in the pane.
    Wear(Realm),
    Add(Kind),
    Import,
    Installed(usize),
    Manage(usize),
    Use(usize),
    Open,
    Back,
    Provider(usize),
    Generate,
    Save,
    Copy,
    Choice(usize, usize),
    Inspector(bool),
    TryScript,
    Example,
    Export,
    TogglePanel,
    ThemeToggle,
    Taskbar(u8),
    PaneFilter,
    Startup,
    /// Open the page to say thanks, or the one with the source.
    Coffee,
    Source,
    /// One of the accounts, and what to do with it.
    Link(u8, crate::connect::Deed),
}
use Action::*;
pub type Hits = Vec<([f32; 4], Action)>;
pub fn hit(hits: &Hits, x: f32, y: f32) -> Option<Action> {
    hits.iter()
        .find(|([a, b, w, h], _)| x >= *a && y >= *b && x < *a + *w && y < *b + *h)
        .map(|p| p.1)
}
#[derive(Default)]
pub struct Page {
    pub tab: usize,
    pub group: usize,
    pub panel: bool,
    /// The shape that new widgets get.
    pub form: Form,
    /// The world they live in.
    pub world: Realm,
    pub status: String,
    pub editor: Option<Editor>,
}
pub struct Editor {
    pub preview: Tile,
    pub look: bool,
    pub panel: bool,
    pub scale: f32,
    pub index: Option<usize>,
    pub spec: Spec,
    pub provider: usize,
    pub busy: bool,
    pub form: bool,
}
#[derive(Debug, Clone)]
pub struct Slot {
    pub id: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
/// Fill rows from the left. A single card may slip into an earlier gap.
pub fn pack(
    items: impl Iterator<Item = (usize, (usize, usize))>,
    cols: usize,
    row: f32,
) -> Vec<Slot> {
    let mut used: Vec<Vec<bool>> = vec![];
    let mut out = vec![];
    for (id, (span, rows)) in items {
        let span = span.min(cols);
        let free = |x: usize, y: usize| {
            (y..y + rows).all(|y| used.get(y).is_none_or(|r| !r[x..x + span].contains(&true)))
        };
        let spot = (0..=used.len())
            .flat_map(|y| (0..=cols - span).map(move |x| (x, y)))
            .find(|(x, y)| free(*x, *y));
        let (x, y) = spot.unwrap_or((0, used.len()));
        used.resize(used.len().max(y + rows), vec![false; cols]);
        for r in &mut used[y..y + rows] {
            r[x..x + span].fill(true);
        }
        out.push(Slot {
            id,
            x: x as f32 * STEP,
            y: y as f32 * row,
            width: span as f32 * STEP - 20.,
            height: rows as f32 * 200. - 20.,
        });
    }
    out
}
/// Cards on the current page. Installed packages follow the built-in kinds.
pub fn list(p: &Page, l: &Layout) -> Vec<Slot> {
    let mut v = if p.tab >= ACCOUNTS {
        vec![]
    } else if p.tab != 0 {
        pack(
            l.tiles
                .iter()
                .enumerate()
                .filter(|(_, t)| t.panel == (p.tab == 2))
                .map(|(i, t)| (i, t.spec.shape())),
            5,
            ROW,
        )
    } else {
        pack(
            ALL.iter()
                .copied()
                .enumerate()
                .filter(|(_, k)| p.group == 0 || k.group() == p.group)
                .map(|(i, k)| (i, Spec::template(k).shaped(p.form).shape()))
                .chain(
                    l.installed
                        .iter()
                        .enumerate()
                        .filter(|_| matches!(p.group, 0 | 7))
                        .map(|(i, s)| (ALL.len() + i, s.clone().shaped(p.form).shape())),
                ),
            5,
            ROW,
        )
    };
    if banner(p) {
        for s in &mut v {
            s.y += HERO + 26.;
        }
    }
    v
}
pub fn banner(p: &Page) -> bool {
    p.tab == 2 || p.tab == 0 && p.group == 0
}
/// Height of everything that scrolls.
pub fn extent(slots: &[Slot], p: &Page) -> f32 {
    slots
        .iter()
        .map(|s| s.y + s.height + ROW - 180.)
        .fold(if banner(p) { HERO + 20. } else { 0. }, f32::max)
        + 26.
}
pub fn action(p: &Page, id: usize) -> Action {
    if p.tab != 0 {
        Manage(id)
    } else if id < ALL.len() {
        Add(ALL[id])
    } else {
        Installed(id - ALL.len())
    }
}
pub fn mark(c: &Canvas, x: f32, y: f32, size: f32) {
    let state = c.save(x, y, size / 36.);
    c.blend(
        0.,
        0.,
        36.,
        36.,
        11.,
        70.,
        &[(0., 0xffffb25a), (0.55, 0xffff7a4e), (1., 0xffe8466a)],
    );
    let s = c.save(0., 0., 1.);
    c.glow(22., 11.5, 12., 0x90fff3c0);
    c.dot(22., 11.5, 4.9, 0xfffffbe0);
    c.clip(36., 36., 11.);
    for (offset, a, b) in [(0., 0xffffdcb2, 0xffffb98a), (6.4, 0xfffffaf0, 0xffffe3c6)] {
        let mut p = vec![(0., 37.)];
        for i in 0..=36 {
            let v = i as f32;
            p.push((v, 21. + offset + 4. * (v / 6. + offset * 0.27).sin()));
        }
        p.push((36., 37.));
        c.poly_grad(&p, 17. + offset, 37., a, b);
    }
    c.restore(s);
    c.restore(state);
}
pub struct Look {
    pub ink: u32,
    pub sub: u32,
    pub faint: u32,
    pub soft: u32,
    pub line: u32,
}
pub fn look() -> Look {
    if NIGHT.get() {
        Look {
            ink: 0xfff3f5fb,
            sub: 0xffa4adc0,
            faint: 0xff6c7488,
            soft: 0x16ffffff,
            line: 0x16ffffff,
        }
    } else {
        Look {
            ink: 0xff1a1e28,
            sub: 0xff5f6776,
            faint: 0xff969dab,
            soft: 0x0d101a38,
            line: 0x12101a38,
        }
    }
}
const FLAME: [(f32, u32); 2] = [(0., 0xffff9a56), (1., 0xfff0506a)];
fn button(
    c: &mut Canvas,
    hits: &mut Hits,
    a: Action,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    strong: bool,
) {
    if strong {
        c.glow(x + w / 2., y + 24., w * 0.62, 0x30f0606a);
        c.blend(x, y, w, 36., 18., 20., &FLAME);
        c.center(label, x + w / 2., y + 17.5, w - 10., 14., 1, 0xfffffffe);
    } else {
        let l = look();
        c.rect(x, y, w, 36., 18., l.soft);
        c.center(label, x + w / 2., y + 17.5, w - 10., 14., 1, l.ink);
    }
    hits.push(([x, y, w, 36.], a));
}
/// A row of choices in one rounded track, with the active one raised.
fn segments(
    c: &mut Canvas,
    hits: &mut Hits,
    x: f32,
    y: f32,
    widths: &[f32],
    items: &[(&str, Action)],
    active: usize,
    on_glass: bool,
) {
    let l = look();
    let total: f32 = widths.iter().sum();
    let (track, thumb, ink, sub) = if on_glass {
        (0x2cffffff, 0xf2ffffff, 0xff1a1e28, 0xe8ffffff)
    } else {
        (
            l.soft,
            if NIGHT.get() { 0xff3b4152 } else { 0xffffffff },
            l.ink,
            l.sub,
        )
    };
    c.rect(x, y, total + 6., 36., 18., track);
    let mut at = x + 3.;
    for (i, ((label, a), w)) in items.iter().zip(widths).enumerate() {
        if i == active {
            if !on_glass {
                c.rect(at, y + 4., *w, 30., 15., 0x14000000);
            }
            c.rect(at, y + 3., *w, 30., 15., thumb);
        }
        c.center(
            label,
            at + w / 2.,
            y + 17.5,
            w - 6.,
            13.,
            1,
            if i == active { ink } else { sub },
        );
        hits.push(([at, y, *w, 36.], *a));
        at += w;
    }
}
/// A small round window into a world, 18 wide.
pub fn swatch(c: &Canvas, x: f32, y: f32, realm: Realm) {
    let (a, b, dot) = match realm {
        Realm::Own => (0xffff9a56, 0xfff0506a, 0xfffff0d0),
        Realm::Dusk => (0xff2b3a6b, 0xffffb070, 0xffffe2a6),
        Realm::Print => (0xfffff3da, 0xff1b7566, 0xffcf3f26),
        Realm::Metro => (0xff142a32, 0xff030a0e, 0xff5df0d8),
    };
    let split = [(0., a), (0.62, a), (0.63, b), (1., b)];
    c.blend(x, y, 18., 18., 9., 90., &split);
    c.dot(x + 9., y + 8.5, 3.4, dot);
}
/// The four worlds, each with a small window into it.
fn worlds(
    c: &mut Canvas,
    h: &mut Hits,
    x: f32,
    y: f32,
    on: Option<Realm>,
    go: fn(usize) -> Action,
) {
    let l = look();
    let night = NIGHT.get();
    for (i, realm) in Realm::ALL.into_iter().enumerate() {
        let x = x + i as f32 * 92.;
        let here = on == Some(realm);
        c.rect(x, y, 88., 28., 14., if here { l.ink } else { l.soft });
        let ink = match (here, night) {
            (false, _) => l.sub,
            (_, true) => 0xff14161e,
            _ => 0xffffffff,
        };
        swatch(c, x + 5., y + 5., realm);
        c.label(Realm::NAMES[i], x + 28., y + 13.5, 58., 12.5, 1, ink);
        h.push(([x, y, 90., 30.], go(i)));
    }
}
/// The world that all of these widgets share.
fn shared<'a>(mut all: impl Iterator<Item = &'a Tile>) -> Option<Realm> {
    let first = all.next()?.spec.world;
    all.all(|t| t.spec.world == first).then_some(first)
}
/// Everything that does not scroll: background, sidebar, title and window buttons.
pub fn chrome(c: &mut Canvas, p: &Page, l: &Layout, hover: Option<Action>) -> Hits {
    let mut hits = Hits::new();
    let k = look();
    let night = NIGHT.get();
    let (w, h) = (WIDTH as f32, HEIGHT as f32);
    let (a, b) = if night {
        (0xff161925, 0xff0d0f17)
    } else {
        (0xfff8f9fd, 0xffe9ecf5)
    };
    c.blend(-2., -2., w + 4., h + 4., 0., 70., &[(0., a), (1., b)]);
    // The room takes a hint of color from the sky outside.
    let [top, mid, low] = sky::Sky::local(&Local::now()).colors();
    let k2 = if night { 0.2 } else { 0.17 };
    c.glow(w * 0.92, -40., 470., fade(mix(mid, low, 0.5), k2));
    c.glow(w * 0.4, h + 120., 520., fade(top, k2 * 0.8));
    c.glow(0., h * 0.25, 360., fade(low, k2 * 0.7));
    // Sidebar
    c.rect(
        12.,
        12.,
        200.,
        h - 24.,
        24.,
        if night { 0x14ffffff } else { 0x9effffff },
    );
    let st = c.save(12., 12., 1.);
    c.rim(
        200.,
        h - 24.,
        24.,
        if night { 0x26ffffff } else { 0xd0ffffff },
        if night { 0x0cffffff } else { 0x40ffffff },
    );
    c.restore(st);
    mark(c, 28., 28., 34.);
    c.label("Dunes", 73., 45., 120., 21., 1, k.ink);
    for (i, (label, icon)) in TABS.into_iter().enumerate() {
        let y = 74. + i as f32 * 35.;
        let a = Tab(i);
        let on = p.tab == i && p.editor.is_none();
        if on || hover == Some(a) {
            c.rect(
                22.,
                y,
                180.,
                33.,
                12.,
                if on && !night { 0xffffffff } else { k.soft },
            );
        }
        if on {
            c.blend(22., y + 8.5, 3.5, 16., 1.7, 90., &FLAME);
        }
        c.icon(
            icon,
            43.,
            y + 16.5,
            15.,
            if on { 0xfff2645c } else { k.sub },
        );
        c.label(
            label,
            62.,
            y + 16.,
            134.,
            14.,
            1,
            if on { k.ink } else { k.sub },
        );
        if i == 1 || i == 2 {
            let n = l.tiles.iter().filter(|t| t.panel == (i == 2)).count();
            if n > 0 {
                c.text(&n.to_string(), 160., y + 16., 30., 12.5, 1, k.faint, 2);
            }
        }
        hits.push(([22., y, 180., 35.], a));
    }
    c.line(30., 256., 194., 256., 1., k.line);
    c.label("Discover", 32., 274., 120., 12., 1, k.faint);
    for (n, i) in ORDER.into_iter().enumerate() {
        let (label, icon) = GROUPS[i];
        let y = 285. + n as f32 * 31.;
        let a = Group(i);
        let on = p.tab == 0 && p.group == i && p.editor.is_none();
        if on || hover == Some(a) {
            c.rect(22., y, 180., 30., 11., k.soft);
        }
        let col = if on { k.ink } else { k.sub };
        c.icon(
            icon,
            43.,
            y + 15.,
            14.,
            if on { 0xfff2645c } else { k.faint },
        );
        c.label(
            label,
            62.,
            y + 14.5,
            130.,
            13.5,
            if on { 1 } else { 0 },
            col,
        );
        hits.push(([22., y, 180., 30.5], a));
    }
    let on = !l.manual;
    c.label("Start with Windows", 32., 619., 126., 12.5, 0, k.faint);
    c.rect(
        158.,
        609.,
        36.,
        20.,
        10.,
        if on { 0xfff2645c } else { k.line },
    );
    c.dot(if on { 184. } else { 168. }, 618.6, 7., 0xfffffffe);
    hits.push(([22., 602., 180., 34.], Startup));
    let hot = hover == Some(Import);
    c.rect(26., 648., 172., 36., 18., if hot { k.line } else { k.soft });
    c.icon("\u{E8B5}", 60., 666., 14., k.ink);
    c.label("Import file", 78., 665.5, 110., 13.5, 1, k.ink);
    hits.push(([26., 648., 172., 36.], Import));
    c.glow(
        112.,
        718.,
        96.,
        if hover == Some(New) {
            0x58f0606a
        } else {
            0x30f0606a
        },
    );
    c.blend(26., 694., 172., 38., 19., 20., &FLAME);
    c.icon("\u{E710}", 58., 713., 14., 0xfffffffe);
    c.label("Create widget", 76., 712.5, 120., 14., 1, 0xfffffffe);
    hits.push(([26., 694., 172., 38.], New));
    // Window buttons
    for (x, a, icon) in [
        (
            1112.,
            ThemeToggle,
            if night { "\u{E706}" } else { "\u{E708}" },
        ),
        (1156., Minimize, "\u{E921}"),
        (1200., Close, "\u{E8BB}"),
    ] {
        if hover == Some(a) {
            c.dot(x, 40., 17., if a == Close { 0xffe5484d } else { k.line });
        }
        let col = if hover == Some(a) && a == Close {
            0xffffffff
        } else {
            k.ink
        };
        c.icon(icon, x, 40., if a == ThemeToggle { 16. } else { 11. }, col);
        hits.push(([x - 20., 18., 40., 44.], a));
    }
    if let Some(e) = &p.editor {
        let st = c.save(SHEET.0, SHEET.1, 1.);
        let mut inner = Hits::new();
        editor(c, p, e, &mut inner);
        c.restore(st);
        hits.extend(
            inner
                .into_iter()
                .map(|([x, y, w, h], a)| ([x + SHEET.0, y + SHEET.1, w, h], a)),
        );
        return hits;
    }
    let title = match p.tab {
        0 => GROUPS[p.group].0,
        1 => "On the desktop",
        ACCOUNTS => "Accounts",
        ABOUT => "Thanks and about",
        _ => "Glass pane",
    };
    let count = list(p, l).len();
    c.label(title, LEFT, 42., 460., 29., 1, k.ink);
    c.label(
        &match p.tab {
            0 => format!("{count} widgets  ·  click to add, right-click to customize"),
            1 => "Drop one onto another to stack them, then scroll over it to switch.".into(),
            ABOUT => "Free, open source, and made by one person.".into(),
            ACCOUNTS => {
                "Sign-ins are encrypted on this PC and go to nobody but the provider.".into()
            }
            _ => "Widgets here open over whatever you are doing.".into(),
        },
        LEFT + 1.,
        71.,
        560.,
        13.,
        0,
        k.sub,
    );
    if p.tab == 0 {
        let on = match p.form {
            Form::Auto => 0,
            Form::Square => 1,
            Form::Rectangle => 2,
        };
        segments(
            c,
            &mut hits,
            544.,
            22.,
            &[64., 78., 94.],
            &[
                ("Mixed", Shape(Form::Auto)),
                ("Squares", Shape(Form::Square)),
                ("Rectangles", Shape(Form::Rectangle)),
            ],
            on,
            false,
        );
        c.text("Add to", 780., 39.5, 78., 13., 0, k.sub, 2);
        segments(
            c,
            &mut hits,
            868.,
            22.,
            &[90., 104.],
            &[("Desktop", Target(false)), ("Glass pane", Target(true))],
            p.panel as usize,
            false,
        );
    }
    if p.tab < ACCOUNTS && (p.tab == 0 || count > 0) {
        let on = match p.tab {
            0 => Some(p.world),
            t => shared(l.tiles.iter().filter(|x| x.panel == (t == 2))),
        };
        worlds(c, &mut hits, 702., 63., on, |i| Wear(Realm::ALL[i]));
    }
    if count == 0 && p.tab < ACCOUNTS {
        let y = if banner(p) { 420. } else { 330. };
        let (a, b, go, label) = match p.tab {
            0 => (
                "No installed widgets yet",
                "Import a .dunes file from the marketplace.",
                Import,
                "Import file",
            ),
            1 => (
                "Your desktop is clear",
                "Pick a widget in the gallery to place it here.",
                Tab(0),
                "Browse gallery",
            ),
            _ => (
                "Nothing pinned to the pane yet",
                "Choose Glass pane next to Add to in the gallery.",
                Tab(0),
                "Browse gallery",
            ),
        };
        let x = LEFT + GRID / 2.;
        c.center(a, x, y, 600., 24., 1, k.ink);
        c.center(b, x, y + 34., 600., 14., 0, k.sub);
        button(c, &mut hits, go, x - 80., y + 62., 160., label, true);
    }
    hits
}
/// Shadow and caption for a gallery card.
pub fn under((w, high): (f32, f32), label: &str, plus: bool, hot: bool, s: f32) -> Canvas {
    let k = look();
    let mut c = stage::shadow(w, high, 46., s, if NIGHT.get() { 1.7 } else { 1. });
    let m = stage::MARGIN;
    let y = m + high + 23.;
    c.label(label, m + 4., y, w - 44., 14.5, 1, k.ink);
    let x = m + w - 16.;
    if hot {
        c.blend(x - 13., y - 13., 26., 26., 13., 20., &FLAME);
    } else {
        c.dot(x, y, 13., if NIGHT.get() { 0xff2b303d } else { 0xffffffff });
    }
    c.icon(
        if plus { "\u{E710}" } else { "\u{E712}" },
        x,
        y,
        12.,
        if hot { 0xffffffff } else { k.ink },
    );
    c
}
fn greeting(now: &DateTime<Local>) -> &'static str {
    match now.hour() {
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=21 => "Good evening",
        _ => "Good night",
    }
}
/// The banner: a landscape at this very hour, with the taskbar switch on glass.
pub fn hero(tab: usize, l: &Layout, now: &DateTime<Local>, s: f32) -> Canvas {
    let mut c = Canvas::new((GRID * s).round() as i32, (HERO * s).round() as i32, s);
    c.dark = false;
    let mut hits = Hits::new();
    let scene = sky::Sky::local(now);
    sky::dunes(&c, GRID, HERO, &scene, true);
    c.blend(
        0.,
        0.,
        GRID,
        HERO,
        0.,
        0.,
        &[(0., 0x5a0a1030), (0.5, 0x000a1030), (1., 0x300a1030)],
    );
    let (rise, set) = sky::SUN.get();
    let minute = now.num_seconds_from_midnight() as f32 / 60.;
    let (name, at) = if minute < rise || minute > set {
        ("sunrise", rise)
    } else {
        ("sunset", set)
    };
    c.cast(
        if tab == 0 {
            greeting(now)
        } else {
            "Your frosted glass pane"
        },
        28.,
        58.,
        480.,
        36.,
        1,
        0xffffffff,
        0,
    );
    c.cast(
        &if tab == 0 {
            format!(
                "{}  ·  {name} at {:02}:{:02}",
                now.format("%A, %B %-d"),
                at as i32 / 60,
                at as i32 % 60
            )
        } else {
            "One click on the taskbar, and everything you pinned is there.".into()
        },
        30.,
        92.,
        480.,
        14.,
        0,
        0xf4ffffff,
        0,
    );
    // Glass card: a translucent sheet with a lit rim.
    let (x, y, w, h) = (640., 24., 316., 136.);
    c.rect(x, y, w, h, 22., 0x5c101634);
    let st = c.save(x, y, 1.);
    c.rim(w, h, 22., 0x88ffffff, 0x24ffffff);
    c.restore(st);
    c.label(
        "Dunes in your taskbar",
        x + 20.,
        y + 27.,
        220.,
        15.,
        1,
        0xfffffffe,
    );
    c.label(
        "A button that opens the glass pane",
        x + 20.,
        y + 48.,
        280.,
        12.5,
        0,
        0xd0ffffff,
    );
    segments(
        &mut c,
        &mut hits,
        x + 17.,
        y + 64.,
        &[62., 78., 136.],
        &[
            ("Off", Taskbar(0)),
            ("Left", Taskbar(1)),
            ("Beside the clock", Taskbar(2)),
        ],
        l.button.min(2) as usize,
        true,
    );
    c.label(
        if l.button == 0 {
            "Off. The tray icon still works."
        } else {
            "On. Look at your taskbar."
        },
        x + 20.,
        y + 117.,
        190.,
        11.5,
        0,
        0xb8ffffff,
    );
    let _ = hits;
    c.text("Open pane", x + 190., y + 117., 92., 12.5, 1, 0xffffffff, 2);
    c.icon("\u{E76C}", x + 293., y + 117.5, 9., 0xffffffff);
    c.round_off(GRID, HERO, 28.);
    c.rim(GRID, HERO, 28., 0x80ffffff, 0x1cffffff);
    c
}
/// Click targets on the banner, relative to its corner. Matches `hero`.
pub fn hero_hits() -> Hits {
    vec![
        ([660., 88., 62., 36.], Taskbar(0)),
        ([722., 88., 78., 36.], Taskbar(1)),
        ([800., 88., 136., 36.], Taskbar(2)),
        ([840., 126., 110., 30.], TogglePanel),
    ]
}
/// A short message that slides in at the bottom of the gallery.
pub fn toast(text: &str, s: f32) -> Canvas {
    let mut probe = Canvas::new(4, 4, s);
    let w = probe.measure(text, 13.5, 1).min(640.) + 64.;
    let m = 16.;
    let mut c = Canvas::new(((w + m * 2.) * s) as i32, ((40. + m * 2.) * s) as i32, s);
    c.shadow(m, m + 4., w, 40., 20., 12., 0.3);
    c.rect(
        m,
        m,
        w,
        40.,
        20.,
        if NIGHT.get() { 0xfff3f5fb } else { 0xf21a1e28 },
    );
    let ink = if NIGHT.get() { 0xff1a1e28 } else { 0xffffffff };
    c.dot(m + 23., m + 20., 8., 0xff3ccf7e);
    c.icon("\u{E73E}", m + 23., m + 20., 9., 0xffffffff);
    c.label(text, m + 40., m + 19.5, w - 50., 13.5, 1, ink);
    c
}
// ---------------------------------------------------------------- Glass pane
pub const HEAD: f32 = 84.;
pub const PAD: f32 = 24.;
pub struct Pane {
    pub w: f32,
    pub h: f32,
    pub slots: Vec<Slot>,
    /// Height of the scrolling part.
    pub extent: f32,
}
/// Choose a width for the number of widgets, within the logical space given.
pub fn pane(l: &Layout, room: (f32, f32)) -> Pane {
    let ids: Vec<(usize, (usize, usize))> = [true, false]
        .into_iter()
        .flat_map(|pinned| {
            l.shown()
                .into_iter()
                .map(|i| (i, &l.tiles[i]))
                .filter(move |(_, t)| t.panel == pinned && (pinned || !l.pane_only))
                .map(|(i, t)| (i, t.spec.shape()))
        })
        .collect();
    let units: usize = ids.iter().map(|(_, (w, h))| w * h).sum();
    let fit = (((room.0 - PAD * 2. + 20.) / STEP) as usize).max(2);
    let cols = match units {
        0..=6 => 2,
        7..=12 => 3,
        _ => 4,
    }
    .min(fit);
    let slots = pack(ids.into_iter(), cols, STEP);
    let extent = slots
        .iter()
        .map(|s| s.y + s.height + 20.)
        .fold(0., f32::max)
        + 6.;
    let h = (HEAD + extent.max(220.)).min(room.1).min(860.);
    Pane {
        w: cols as f32 * STEP - 20. + PAD * 2.,
        h,
        slots,
        extent,
    }
}
/// The sheet of glass. Alpha here lets the blurred desktop behind shine through.
pub fn sheet(
    c: &mut Canvas,
    l: &Layout,
    p: &Pane,
    now: &DateTime<Local>,
    hover: Option<Action>,
) -> Hits {
    let mut hits = Hits::new();
    let night = NIGHT.get();
    let (w, h) = (p.w, p.h);
    c.wipe();
    let [_, mid, low] = sky::Sky::local(now).colors();
    c.glow(
        w * 0.85,
        0.,
        w * 0.75,
        fade(mix(mid, low, 0.5), if night { 0.16 } else { 0.2 }),
    );
    c.glow(0., h, w * 0.7, fade(mid, if night { 0.1 } else { 0.14 }));
    // Light crosses the sheet at an angle and catches its rim.
    c.blend(
        0.,
        0.,
        w,
        h,
        0.,
        62.,
        &[
            (0., if night { 0x1effffff } else { 0x46ffffff }),
            (0.3, 0x04ffffff),
            (0.46, if night { 0x10ffffff } else { 0x26ffffff }),
            (0.5, 0x00ffffff),
            (1., if night { 0x0affffff } else { 0x18ffffff }),
        ],
    );
    c.rim(
        w,
        h,
        8.,
        if night { 0x66ffffff } else { 0xe6ffffff },
        if night { 0x1cffffff } else { 0x66ffffff },
    );
    let k = look();
    let ink = k.ink;
    let sub = if night { 0xffd0d7e6 } else { 0xff343c4d };
    c.label(greeting(now), PAD + 2., 35., 300., 25., 1, ink);
    c.label(
        &now.format("%A, %B %-d").to_string(),
        PAD + 3.,
        60.,
        300.,
        13.,
        0,
        sub,
    );
    let chip = if night { 0x24ffffff } else { 0x8cffffff };
    let strong = if night { 0x40ffffff } else { 0xd8ffffff };
    let x = w - PAD - 18.;
    for (i, (icon, act)) in [("\u{E710}", Open), ("\u{E8A9}", Tab(0))]
        .into_iter()
        .enumerate()
    {
        if i == 1 {
            break;
        }
        c.dot(x, 42., 18., if hover == Some(act) { strong } else { chip });
        c.icon(icon, x, 42., 13., ink);
        hits.push(([x - 18., 24., 36., 36.], act));
    }
    let label = if l.pane_only {
        "Pinned only"
    } else {
        "All widgets"
    };
    let cw = 126.;
    let cx = x - 28. - cw;
    c.rect(
        cx,
        24.,
        cw,
        36.,
        18.,
        if hover == Some(PaneFilter) {
            strong
        } else {
            chip
        },
    );
    c.icon(
        if l.pane_only { "\u{E718}" } else { "\u{E71D}" },
        cx + 21.,
        42.,
        13.,
        ink,
    );
    c.label(label, cx + 36., 41.5, cw - 40., 12.5, 1, ink);
    hits.push(([cx, 24., cw, 36.], PaneFilter));
    if p.slots.is_empty() {
        c.center("A quiet pane", w / 2., h / 2. + 4., w - 40., 22., 1, ink);
        c.center(
            "Press + to choose your first widget",
            w / 2.,
            h / 2. + 34.,
            w - 40.,
            13.5,
            0,
            sub,
        );
    }
    hits
}
fn shadow(c: &Canvas, x: f32, y: f32, w: f32, h: f32, r: f32) {
    for i in 0..7 {
        let d = i as f32;
        c.rect(
            x - d,
            y + 2. - d * 0.55,
            w + d * 2.,
            h + d * 1.5,
            r + d,
            0x04162841,
        );
    }
}
/// Where the live preview sits on the editor sheet: center and scale.
pub fn preview_spot(e: &Editor) -> (f32, f32, f32) {
    let s = if e.form {
        crate::custom::preview_scale(&e.spec)
    } else {
        1.14
    };
    (811., 346., s)
}
fn editor(c: &mut Canvas, p: &Page, e: &Editor, h: &mut Hits) {
    use crate::custom::*;
    let s = &e.spec;
    let caption = if e.form {
        format!(
            "{} {}",
            if e.index.is_some() { "Edit" } else { "Create" },
            s.kind.name().to_lowercase()
        )
    } else {
        "Create a widget".into()
    };
    c.label(&caption, 36., 112., 713., 28., 1, INK);
    button(c, h, Back, 911., 92., 105., "Cancel", false);
    shadow(c, 36., 152., 558., 486., 26.);
    c.rect(36., 152., 558., 486., 26., WHITE);
    if e.form {
        c.rect(61., 168., 510., 38., 16., 0xffebecf0);
        for (i, name) in ["Details", "Appearance"].into_iter().enumerate() {
            let x = 64. + 252. * i as f32;
            if e.look == (i == 1) {
                c.rect(x, 171., 252., 32., 14., WHITE);
            }
            c.center(
                name,
                x + 126.,
                186.,
                235.,
                14.,
                1,
                if e.look == (i == 1) { INK } else { SUB },
            );
            h.push(([x, 168., 252., 38.], Inspector(i == 1)));
        }
        if e.look {
            appearance(c, h, s, e.panel)
        } else {
            let field = |c: &mut Canvas, y: f32, height: f32, label: &str| {
                c.label(label, 64., y - 17., 506., 14., 1, SUB);
                c.rect(62., y, 508., height, 12., 0xffebecf0);
            };
            field(c, 249., 42., "Name");
            if let Some(label) = field_label(s) {
                field(
                    c,
                    333.,
                    if s.kind == Kind::Custom { 122. } else { 42. },
                    label,
                );
                if s.kind == Kind::Stocks {
                    c.label(
                        "Try NIFTY, SENSEX, RELIANCE.NS, AAPL or ^GSPC.",
                        64.,
                        398.,
                        500.,
                        13.,
                        0,
                        SUB,
                    );
                    c.label(
                        "Tap the widget to switch symbols. Quotes may be delayed.",
                        64.,
                        421.,
                        500.,
                        13.,
                        0,
                        SUB,
                    );
                } else if s.kind == Kind::News {
                    c.label(
                        "For example cricket, technology or the name of your city.",
                        64.,
                        398.,
                        500.,
                        13.,
                        0,
                        SUB,
                    );
                } else if s.kind.outdoors() {
                    c.label(
                        "The sky, sun, clouds and wind follow this city live.",
                        64.,
                        398.,
                        500.,
                        13.,
                        0,
                        SUB,
                    );
                }
            } else {
                c.label(
                    "Use Appearance to change the size, colors and motion.",
                    64.,
                    348.,
                    505.,
                    15.,
                    0,
                    SUB,
                );
            }
            field(
                c,
                491.,
                42.,
                "Custom color   ·   #RRGGBB, or leave empty for the default",
            );
            button(c, h, Generate, 64., 551., 166., "Update preview", false);
            if s.kind == Kind::Custom {
                button(c, h, Export, 246., 551., 143., "Copy script", false);
            }
        }
    } else {
        c.label("Create with", 63., 183., 340., 19., 1, INK);
        chips_provider(c, h, e.provider);
        c.label(
            match e.provider {
                0 => "Enter a command or paste a script from your AI chat",
                1 => "Paste the Rhai script or JSON reply from your AI chat",
                _ => "Describe the design and what should happen when you click",
            },
            64.,
            271.,
            506.,
            14.,
            1,
            SUB,
        );
        c.rect(62., 288., 508., 130., 13., 0xffebecf0);
        if e.provider >= 2 {
            c.label(
                "API key   ·   This request only",
                64.,
                441.,
                502.,
                14.,
                1,
                SUB,
            );
            c.rect(62., 458., 508., 42., 12., 0xffebecf0);
        } else {
            c.label(
                "For a new widget, copy the instructions into your AI chat,",
                64.,
                452.,
                503.,
                14.,
                0,
                SUB,
            );
            c.label(
                "then replace your prompt with the reply.",
                64.,
                474.,
                503.,
                14.,
                0,
                SUB,
            );
            button(c, h, Copy, 63., 529., 186., "Copy AI instructions", false);
        }
        button(
            c,
            h,
            Generate,
            378.,
            529.,
            187.,
            if e.busy {
                "Generating…"
            } else {
                "Build preview"
            },
            true,
        );
    }
    let (cx, cy, sc) = preview_spot(e);
    let (w, high) = if e.form {
        (s.wide(), s.high())
    } else {
        (180., 180.)
    };
    let (w, high) = (w * sc, high * sc);
    let x = cx - w / 2.;
    let y = cy - high / 2.;
    if e.form {
        worlds(c, h, cx - 182., 160., Some(s.world), |i| Choice(10, i));
    } else {
        c.center("Example  ·  Aurora", cx, 176., 365., 15., 1, SUB);
    }
    // The card itself is composed above this sheet on every frame.
    shadow(c, x, y, w, high, R * sc);
    if e.form {
        let scale = e.scale * s.scale();
        let dim = if e.panel {
            "Fixed size in the glass pane".into()
        } else {
            format!(
                "{}%   ·   {} × {} px on desktop",
                (s.scale() * 100.).round() as i32,
                (s.wide() * scale).round() as i32,
                (s.high() * scale).round() as i32
            )
        };
        c.center(&dim, cx, 497., 390., 13., 1, SUB);
        if e.index.is_none() {
            segments(
                c,
                h,
                711.,
                512.,
                &[90., 104.],
                &[("Desktop", Target(false)), ("Glass pane", Target(true))],
                p.panel as usize,
                false,
            );
        }
        if matches!(s.kind, Kind::Custom | Kind::Stocks | Kind::News) {
            h.push(([x, y, w, 180. * sc], TryScript))
        }
        button(
            c,
            h,
            Save,
            707.,
            560.,
            208.,
            if e.index.is_some() {
                "Save changes"
            } else {
                "Add widget"
            },
            true,
        );
    } else {
        c.center(
            "Design your own animation or behavior.",
            cx,
            492.,
            398.,
            15.,
            1,
            SUB,
        );
        button(
            c,
            h,
            Example,
            697.,
            531.,
            228.,
            "Start with this script",
            false,
        );
    }
    c.label(&p.status, 40., 640., 970., 14., 1, INK);
}
fn chips_provider(c: &mut Canvas, h: &mut Hits, provider: usize) {
    for (i, label) in ["Offline", "Paste AI", "OpenAI", "Claude", "Gemini"]
        .into_iter()
        .enumerate()
    {
        let x = 62. + i as f32 * 103.;
        let on = i == provider;
        c.rect(x, 206., 96., 36., 15., if on { INK } else { 0xffebecf0 });
        c.center(
            label,
            x + 48.,
            223.,
            93.,
            14.,
            1,
            if on { WHITE } else { SUB },
        );
        h.push(([x, 206., 96., 36.], Provider(i)));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packing() {
        let v = list(&Page::default(), &Layout::default());
        assert_eq!(v.len(), ALL.len());
        assert!(v.iter().all(|s| s.x + s.width <= GRID));
        for (i, a) in v.iter().enumerate() {
            for b in &v[i + 1..] {
                assert!(a.y != b.y || a.x + a.width <= b.x || b.x + b.width <= a.x);
            }
        }
    }
    #[test]
    fn pane_fits_small_screens() {
        let mut l = Layout::default();
        for k in ALL {
            l.tiles.push(Tile::new(Spec::template(k), true));
        }
        let p = pane(&l, (700., 600.));
        assert!(p.w <= 700. && p.h <= 600. && p.extent > p.h);
        assert!(p
            .slots
            .iter()
            .all(|s| s.x + s.width <= p.w - PAD * 2. + 0.1));
        l.pane_only = true;
        l.tiles.iter_mut().for_each(|t| t.panel = false);
        assert!(pane(&l, (1500., 900.)).slots.is_empty());
    }
}
