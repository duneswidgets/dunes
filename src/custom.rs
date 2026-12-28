//! Editor controls delegate actions through the same hit-test list as the gallery.
// Both the gallery and the widgets have a coffee. Here it is the widget.
use crate::model::Kind::Coffee;
use crate::{
    draw::*,
    gallery::{Action::*, *},
    model::{Form, Kind::*, Motion, Realm, Spec, Theme},
};

pub const PALETTE: [&str; 8] = [
    "", "#F26549", "#EC6CA3", "#A682FA", "#528CFA", "#31B693", "#E5AE38", "#374865",
];
pub const SIZES: [u8; 7] = [1, 0, 2, 3, 4, 5, 6];
const FORMS: [Form; 3] = [Form::Square, Form::Rectangle, Form::Auto];
/// The shapes a widget comes in, and the one it has.
pub fn shapes(s: &Spec) -> (&'static [&'static str], usize) {
    let large = s.kind.rows() > 1;
    let names: &[&str] = if large {
        &["Square", "Rectangle", "Large"]
    } else {
        &["Square", "Rectangle"]
    };
    (names, s.span() + s.rows() - 2)
}
pub fn styles(s: &Spec) -> &'static [&'static str] {
    match s.kind {
        Clock => &["Classic", "Minimal", "Roman"],
        Digital | World => &["Live sky", "Sunset", "Lagoon"],
        Lava => &[
            "Ember", "Lagoon", "Orchid", "Lime", "Rose", "Gold", "Ice", "Mono",
        ],
        Flip => &[
            "Classic", "Ember", "Lagoon", "Orchid", "Rose", "Forest", "Sky",
        ],
        Music => &["Vinyl", "Cassette", "Aura", "Spectrum"],
        Picture => &[
            "Dunes", "Alps", "Aurora", "Reef", "Saturn", "City", "Wind", "Photo",
        ],
        CpuDog => &["Ginger", "Cocoa", "Honey"],
        Weather | Wind | Forecast => &["°C   ·   km/h", "°F   ·   mph"],
        Cpu | Uptime | Disk | Counter | Breathe | Water | Countdown | Lights | Dice | Pairs => {
            &["Original", "Amber", "Lilac"]
        }
        Words => &["Night", "Paper", "Ember", "Lagoon"],
        _ => &[],
    }
}
pub fn field_label(s: &Spec) -> Option<&'static str> {
    match s.kind {
        Timer => Some("Duration in minutes"),
        Reminders => Some("Tasks   ·   Separate up to twelve with |"),
        World => Some("UTC offset in minutes"),
        Note => Some("Text   ·   Use | for a new line, {time} or {date} for live values"),
        Wind | Sun | Forecast => Some("City   ·   Leave empty to share your weather city"),
        Weather => Some("City or city, region   ·   Open-Meteo"),
        Countdown => Some("Event date   ·   YYYY-MM-DD"),
        Disk => Some("Drive letter"),
        Counter => Some("Count by"),
        Water => Some("Daily goal in glasses"),
        Breathe => Some("Seconds per phase"),
        Quote => Some("Quotation   ·   Leave empty for a new one every day"),
        News => Some("Topic   ·   Leave empty for the news of your country"),
        Stocks => Some("Watchlist   ·   Separate stocks and indexes with commas"),
        Whatsapp => Some("Favorites   ·   For example Asha +91 98765 43210, Ben +44 …"),
        Custom => Some("Rhai script   ·   Runs inside Dunes"),
        Cities => Some("One to four large cities, separated by commas"),
        Coffee => Some("Daily limit in mg   ·   400 is the usual advice for adults"),
        Spend => Some("Budget of a month   ·   For example $ 2000"),
        Invoice => Some("Your name | currency | tax   ·   For example Studio North | $ | 10"),
        Bills => Some("Name, amount and day of the month   ·   Music 9.99 14, Rent 900 1"),
        Habits => Some("One to four habits, separated by commas"),
        Focus => Some("Minutes of work / break   ·   Every fourth break is three times as long"),
        Bigdays => Some("Name and date   ·   Anna 12 May, Trip 2027-03-04"),
        Exchange => Some("Two currencies   ·   For example USD EUR"),
        Flight => Some("Flight number   ·   For example LH400"),
        Radar => Some("City   ·   Planes within 75 km"),
        Github => Some("GitHub user name   ·   Public activity only"),
        Repo => Some("GitHub project   ·   owner/name or its link"),
        Youtube | Videos => Some("Channel   ·   @name or its link"),
        Linkedin => Some("Link of your LinkedIn profile or page"),
        _ => None,
    }
}
pub fn choose(s: &mut Spec, group: usize, i: usize) {
    match group {
        0 => s.theme = [Theme::Auto, Theme::Light, Theme::Dark][i],
        1 => s.size = SIZES[i],
        2 => s.motion = [Motion::Tick, Motion::Sweep, Motion::Still][i],
        3 => s.style = i as u8,
        4 => s.color = PALETTE[i].into(),
        5 => s.twelve = i == 1,
        6 => s.seconds = i == 1,
        8 => s.mode = i as u8,
        9 => *s = s.clone().shaped(FORMS[i]),
        10 => s.world = Realm::ALL[i],
        _ => (),
    }
}
fn chips(c: &mut Canvas, h: &mut Hits, y: f32, group: usize, names: &[&str], selected: usize) {
    chips_in(c, h, (63., 512.), y, group, names, selected)
}
fn chips_in(
    c: &mut Canvas,
    h: &mut Hits,
    (left, room): (f32, f32),
    y: f32,
    group: usize,
    names: &[&str],
    selected: usize,
) {
    let w = room / names.len() as f32;
    for (i, name) in names.iter().enumerate() {
        let x = left + i as f32 * w;
        let on = i == selected;
        c.rect(x, y, w - 6., 32., 12., if on { INK } else { 0xffebecf0 });
        c.center(
            name,
            x + (w - 6.) / 2.,
            y + 15.,
            w - 11.,
            13.,
            1,
            if on { WHITE } else { SUB },
        );
        h.push(([x, y, w - 6., 32.], Choice(group, i)));
    }
}
pub fn appearance(c: &mut Canvas, h: &mut Hits, s: &Spec, panel: bool) {
    let label = |c: &mut Canvas, y: f32, v: &str| c.label(v, 64., y, 505., 13., 1, SUB);
    label(c, 222., "Theme");
    let themes = ["Match app", "Light", "Dark"];
    chips_in(c, h, (63., 246.), 238., 0, &themes, s.theme as usize);
    c.label("Shape", 322., 222., 200., 13., 1, SUB);
    let (names, on) = shapes(s);
    chips_in(c, h, (321., 254.), 238., 9, names, on);
    label(
        c,
        291.,
        if panel {
            "Desktop size   ·   Pane cards keep a fixed grid"
        } else {
            "Desktop size"
        },
    );
    chips(
        c,
        h,
        307.,
        1,
        &["80%", "100%", "125%", "150%", "175%", "200%", "225%"],
        SIZES.iter().position(|x| *x == s.size).unwrap_or(1),
    );
    label(c, 360., "Accent");
    for (i, v) in PALETTE.iter().enumerate() {
        let x = 80. + i as f32 * 43.;
        let selected = v.eq_ignore_ascii_case(&s.color);
        if selected {
            c.arc(x, 391., 17., 0., 360., 1.6, INK);
        }
        if i == 0 {
            c.dot(x, 391., 13., 0xffe6e8ed);
            c.line(x - 7., 398., x + 7., 384., 2., ORANGE);
        } else {
            c.dot(
                x,
                391.,
                13.,
                u32::from_str_radix(&v[1..], 16).unwrap() | 0xff000000,
            );
        }
        h.push(([x - 18., 373., 36., 36.], Choice(4, i)));
    }
    c.label("Custom hex in Details", 421., 390., 157., 12., 0, SUB);
    if !styles(s).is_empty() {
        label(
            c,
            428.,
            if s.kind == Clock {
                "Face"
            } else if matches!(s.kind, Weather | Wind | Forecast) {
                "Units"
            } else {
                match s.kind {
                    Music => "Player",
                    Picture => "Picture",
                    _ => "Palette",
                }
            },
        );
        chips(c, h, 444., 3, styles(s), s.style as usize);
    }
    if s.kind == Picture {
        label(c, 575., "Game");
        let games = ["Slide 3 × 3", "Slide 4 × 4", "Swap pieces"];
        chips(c, h, 587., 8, &games, s.mode as usize);
    }
    if matches!(
        s.kind,
        Sun | Flip | Forecast | Orbit | Meeting | Cities | Dayring | Coffee
    ) || s.span() == 2 && matches!(s.kind, Aurora | Photos | Aquarium | Lava | Wind | Moon)
    {
        let y = if styles(s).is_empty() { 430. } else { 503. };
        label(c, y + 72., "Time format");
        chips(
            c,
            h,
            y + 84.,
            5,
            &["24 hours", "12 hours"],
            s.twelve as usize,
        );
    }
    if matches!(s.kind, Digital | World) {
        label(c, 499., "Time format");
        chips(c, h, 514., 5, &["24 hours", "12 hours"], s.twelve as usize);
        chips(
            c,
            h,
            554.,
            6,
            &["Hours and minutes", "Include seconds"],
            s.seconds as usize,
        );
    } else {
        let (motion, idx): (&[&str], usize) = match s.kind {
            Clock => (&["Tick", "Smooth sweep", "No seconds"], s.motion as usize),
            CpuDog | Breathe => (&["Eco", "Smooth", "Still"], s.motion as usize),
            k if k.ambient() => (&["Balanced", "Fluid", "Still"], s.motion as usize),
            Custom | Community => (&["1 fps", "30 fps", "Still"], s.motion as usize),
            _ => (
                &["Smooth", "Still"],
                if s.motion == Motion::Still { 2 } else { 0 },
            ),
        };
        let y = if styles(s).is_empty() { 430. } else { 503. };
        label(c, y, "Motion");
        if motion.len() == 2 {
            chips(c, h, y + 16., 7, motion, idx / 2)
        } else {
            chips(c, h, y + 16., 2, motion, idx)
        }
    }
}
pub fn preview_scale(s: &Spec) -> f32 {
    if s.rows() == 2 {
        0.6 + 0.16 * (s.scale() - 0.8) / 1.45
    } else if s.span() == 2 {
        0.71 + 0.29 * (s.scale() - 0.8) / 1.45
    } else {
        0.82 + 0.62 * (s.scale() - 0.8) / 1.45
    }
}
