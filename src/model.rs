use chrono::{DateTime, Local, Timelike};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
use Kind::*;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Clock,
    Weather,
    Calendar,
    Timer,
    Photos,
    Stocks,
    Reminders,
    Battery,
    Digital,
    Note,
    Messages,
    Memory,
    Stopwatch,
    Progress,
    World,
    Quote,
    CpuDog,
    Cpu,
    Disk,
    Uptime,
    Countdown,
    Counter,
    Breathe,
    Water,
    Picture,
    Pairs,
    Lights,
    Dice,
    Custom,
    Community,
    Wind,
    Sun,
    Moon,
    Forecast,
    Flip,
    Orbit,
    Aurora,
    Aquarium,
    Lava,
    Network,
    Year,
    Music,
    News,
    Sketch,
    Mail,
    Agenda,
    Meeting,
    Chats,
    Whatsapp,
    Words,
    Cities,
    Dayring,
    Rings,
    Coffee,
    Spend,
    Invoice,
    Bills,
    Habits,
    Focus,
    Bigdays,
    Exchange,
    Flight,
    Radar,
    Station,
    Github,
    Repo,
    Youtube,
    Videos,
    Linkedin,
}
pub const ALL: [Kind; 68] = [
    Weather, Clock, Coffee, Flight, Moon, Battery, Music, Spend, Github, News, Agenda, Meeting,
    Flip, Aquarium, Dayring, Youtube, Words, Habits, Radar, Forecast, Sun, Invoice, Focus, Station,
    Calendar, Cities, Bigdays, Rings, Videos, Bills, Aurora, Orbit, Wind, World, Digital, Timer,
    Reminders, Stocks, Exchange, Photos, Linkedin, Repo, Lava, CpuDog, Breathe, Water, Cpu, Memory,
    Network, Disk, Uptime, Year, Progress, Countdown, Stopwatch, Note, Sketch, Mail, Whatsapp,
    Chats, Messages, Quote, Counter, Picture, Pairs, Lights, Dice, Custom,
];
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Clock => "Clock",
            Weather => "Weather",
            Calendar => "Calendar",
            Timer => "Timer",
            Photos => "Photos",
            Stocks => "Stocks",
            Reminders => "Reminders",
            Battery => "Battery",
            Digital => "Digital clock",
            Note => "Notes",
            Messages => "Messages",
            Memory => "Memory",
            Stopwatch => "Stopwatch",
            Progress => "Day progress",
            World => "World clock",
            Quote => "Quote",
            CpuDog => "CPU pup",
            Cpu => "CPU load",
            Disk => "Storage",
            Uptime => "Uptime",
            Countdown => "Countdown",
            Counter => "Tally",
            Breathe => "Breathe",
            Water => "Hydration",
            Picture => "Picture slide",
            Pairs => "Match pairs",
            Lights => "Light grid",
            Dice => "Dice",
            Custom => "Custom studio",
            Community => "Installed widget",
            Wind => "Wind",
            Sun => "Sun path",
            Moon => "Moon",
            Forecast => "Next hours",
            Flip => "Flip clock",
            Orbit => "Orbit clock",
            Aurora => "Aurora",
            Aquarium => "Aquarium",
            Lava => "Lava lamp",
            Network => "Network",
            Year => "Year",
            Music => "Now playing",
            News => "News",
            Sketch => "Sketchpad",
            Mail => "Inbox",
            Agenda => "Agenda",
            Meeting => "Next meeting",
            Chats => "Teams chats",
            Whatsapp => "WhatsApp",
            Words => "Word clock",
            Cities => "World cities",
            Dayring => "Day dial",
            Rings => "PC rings",
            Coffee => "Coffee tracker",
            Spend => "Spending",
            Invoice => "Invoice maker",
            Bills => "Bills",
            Habits => "Habits",
            Focus => "Focus rounds",
            Bigdays => "Big days",
            Exchange => "Currency",
            Flight => "Flight tracker",
            Radar => "Planes overhead",
            Station => "Space station",
            Github => "GitHub",
            Repo => "Project stars",
            Youtube => "YouTube",
            Videos => "Latest videos",
            Linkedin => "LinkedIn",
        }
    }
    /// Scenery that moves by itself. Balanced and fluid frame rates are offered.
    pub fn ambient(self) -> bool {
        matches!(
            self,
            Weather
                | Wind
                | Sun
                | Moon
                | Forecast
                | Aurora
                | Aquarium
                | Lava
                | Orbit
                | Battery
                | Water
                | Digital
                | World
                | Photos
                | Music
                | Uptime
                | Stocks
                | Coffee
                | Flight
                | Radar
                | Station
        )
    }
    /// Scenery with enough movement that a slow frame rate would show.
    fn lively(self) -> bool {
        !matches!(
            self,
            Sun | Moon
                | Orbit
                | Battery
                | Digital
                | World
                | Photos
                | Uptime
                | Coffee
                | Flight
                | Station
        )
    }
    /// Widgets that read the forecast of a city.
    pub fn outdoors(self) -> bool {
        matches!(self, Weather | Wind | Sun | Forecast)
    }
    pub fn group(self) -> usize {
        match self {
            Clock | Digital | World | Timer | Progress | Stopwatch | Countdown | Flip | Orbit
            | Year | Words | Cities | Dayring | Focus | Bigdays => 1,
            Weather | Wind | Sun | Moon | Forecast => 2,
            Reminders | Note | Calendar | Counter | Custom | Stocks | News | Spend | Invoice
            | Bills | Habits | Exchange => 3,
            Photos | Sketch | Quote | Breathe | Water | Music | Aurora | Aquarium | Lava
            | Coffee => 4,
            Battery | Memory | Cpu | CpuDog | Disk | Uptime | Network | Rings => 5,
            Picture | Pairs | Lights | Dice => 6,
            Community => 7,
            Mail | Agenda | Meeting | Chats | Whatsapp | Messages => 8,
            Flight | Radar | Station | Github | Repo | Youtube | Videos | Linkedin => 9,
        }
    }
    /// How many columns the card covers as it comes. `Spec::span` knows the chosen shape.
    pub fn span(self) -> usize {
        if matches!(
            self,
            Weather
                | Stocks
                | Messages
                | World
                | Forecast
                | Flip
                | Music
                | News
                | Mail
                | Agenda
                | Chats
                | Whatsapp
                | Cities
                | Spend
                | Invoice
                | Flight
                | Github
                | Station
                | Videos
        ) {
            2
        } else {
            1
        }
    }
    /// How many rows of the grid a card covers as it comes.
    pub fn rows(self) -> usize {
        1 + matches!(self, Mail | Agenda | Chats) as usize
    }
    pub fn sample(self) -> bool {
        matches!(self, Messages)
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub minutes: u32,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub motion: Motion,
    #[serde(default)]
    pub style: u8,
    #[serde(default)]
    pub size: u8,
    #[serde(default)]
    pub twelve: bool,
    #[serde(default)]
    pub seconds: bool,
    /// Which game a puzzle plays.
    #[serde(default, skip_serializing_if = "plain")]
    pub mode: u8,
    /// Square or rectangle, where that is not how the widget comes.
    #[serde(default, skip_serializing_if = "Form::plain")]
    pub form: Form,
    /// The world the card lives in, where that is not its own.
    #[serde(default, skip_serializing_if = "Realm::plain")]
    pub world: Realm,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub script: String,
}
/// A look that any widget can take on. See `worlds`.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Realm {
    /// The way the widget was drawn first.
    #[default]
    Own,
    Dusk,
    Print,
    Metro,
}
impl Realm {
    pub const ALL: [Realm; 4] = [Realm::Own, Realm::Dusk, Realm::Print, Realm::Metro];
    pub const NAMES: [&'static str; 4] = ["Original", "Dusk", "Print", "Metro"];
    fn plain(&self) -> bool {
        *self == Realm::Own
    }
    /// Milliseconds between two frames. Scenery behind a list needs fewer than a whole scene.
    pub fn beat(self, scene: bool) -> u32 {
        match (self, scene) {
            (Realm::Own, _) => u32::MAX,
            (Realm::Dusk, true) => 66,
            (Realm::Dusk, _) => 100,
            // Paper is moved by hand and lights switch, so both step on purpose.
            (Realm::Print, true) => 125,
            (Realm::Print, _) => 166,
            (Realm::Metro, true) => 80,
            (Realm::Metro, _) => 125,
        }
    }
}
fn alone(v: &u32) -> bool {
    *v == 0
}
fn plain(v: &u8) -> bool {
    *v == 0
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}
/// Every widget comes as a square and as a rectangle that has room for more.
#[derive(Clone, Copy, Default, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// The shape the widget was drawn for first.
    #[default]
    Auto,
    Square,
    Rectangle,
}
impl Form {
    fn plain(&self) -> bool {
        *self == Form::Auto
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    #[default]
    Tick,
    Sweep,
    Still,
}
impl Spec {
    pub fn span(&self) -> usize {
        match self.form {
            Form::Auto => self.kind.span(),
            Form::Square => 1,
            Form::Rectangle => 2,
        }
    }
    pub fn rows(&self) -> usize {
        if self.form == Form::Auto {
            self.kind.rows()
        } else {
            1
        }
    }
    /// Size of the card before scaling.
    pub fn wide(&self) -> f32 {
        self.span() as f32 * 200. - 20.
    }
    pub fn high(&self) -> f32 {
        self.rows() as f32 * 200. - 20.
    }
    /// Only cards of one shape can share a spot.
    pub fn shape(&self) -> (usize, usize) {
        (self.span(), self.rows())
    }
    /// The same widget in another shape.
    pub fn shaped(mut self, form: Form) -> Self {
        self.form = Form::Auto;
        let natural = match self.shape() {
            (1, 1) => Form::Square,
            (2, 1) => Form::Rectangle,
            _ => Form::Auto,
        };
        if form != natural {
            self.form = form;
        }
        self
    }
    pub fn scale(&self) -> f32 {
        match self.size {
            1 => 0.8,
            2 => 1.25,
            3 => 1.5,
            4 => 1.75,
            5 => 2.,
            6 => 2.25,
            _ => 1.,
        }
    }
    /// Dusk and Metro are places at night. Paper is light unless asked otherwise.
    pub fn dark(&self, global: bool) -> bool {
        match self.world {
            Realm::Dusk | Realm::Metro => return true,
            Realm::Print => return self.theme == Theme::Dark,
            Realm::Own => (),
        }
        match self.theme {
            Theme::Auto => global,
            Theme::Dark => true,
            Theme::Light => false,
        }
    }
    pub fn template(kind: Kind) -> Self {
        let (title, text) = match kind {
            Reminders => ("Today", "Water plants|Read 10 pages|Evening walk"),
            Note => ("Ideas", "Collect moments, not things."),
            Quote => ("Daily quote", ""),
            Timer => ("Focus", ""),
            Progress => ("Day progress", ""),
            World => ("UTC", "0"),
            CpuDog => ("Scout", ""),
            Custom => ("Aurora", ""),
            Community => ("Installed widget", ""),
            Stocks => ("Watchlist", "^NSEI, ^BSESN, AAPL, ^GSPC"),
            Water => ("Water", "8"),
            Counter => ("Tally", "1"),
            Countdown => ("New year", "2030-01-01"),
            Disk => ("Storage", "C"),
            Breathe => ("Breathe", "5"),
            Aquarium => ("Reef", ""),
            Cities => ("World cities", "New York, London, Delhi, Tokyo"),
            Coffee => ("Caffeine", "400"),
            Spend => ("Spending", "2000"),
            Invoice => ("Invoice", ""),
            Habits => ("Habits", "Move, Read, Water"),
            Focus => ("Focus", "5"),
            Exchange => ("Currency", "USD EUR"),
            _ => (kind.name(), ""),
        };
        Self {
            kind,
            title: title.into(),
            text: text.into(),
            minutes: 25,
            color: String::new(),
            theme: Theme::Auto,
            motion: if matches!(kind, CpuDog | Breathe | Custom | Lava) {
                Motion::Sweep
            } else {
                Motion::Tick
            },
            style: 0,
            mode: 0,
            form: Form::Auto,
            world: Realm::Own,
            size: 0,
            twelve: false,
            seconds: false,
            script: if kind == Custom {
                crate::studio::EXAMPLE.into()
            } else {
                String::new()
            },
        }
    }
    pub fn accent(&self, fallback: u32) -> u32 {
        let hex = self.color.trim_start_matches('#');
        if hex.len() == 6 {
            if let Ok(v) = u32::from_str_radix(hex, 16) {
                return v | 0xff000000;
            }
        }
        fallback
    }
    pub fn validate(mut self) -> Result<Self, String> {
        if self.title.trim().is_empty()
            || self.title.chars().count() > 36
            || self.text.chars().count()
                > if matches!(self.kind, Reminders | Bills | Bigdays) {
                    700
                } else {
                    200
                }
            || self
                .title
                .chars()
                .chain(self.text.chars())
                .any(char::is_control)
        {
            return Err("Use a title of 1–36 characters and up to 200 characters of text.".into());
        }
        if !self.color.is_empty()
            && (self.color.len() != 7
                || !self.color.starts_with('#')
                || !self.color[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("Use a color like #EF6648.".into());
        }
        if matches!(self.kind, Timer | Focus) && !(1..=599).contains(&self.minutes) {
            return Err("Choose 1–599 minutes.".into());
        }
        if self.kind == World && !matches!(self.text.parse::<i32>(), Ok(-720..=840)) {
            return Err("Enter a UTC offset in minutes from -720 to 840.".into());
        }
        if self.style as usize >= crate::custom::styles(&self).len().max(3)
            || self.size > 6
            || self.mode > 2
        {
            return Err("Invalid style or size (0 to 6).".into());
        }
        match self.kind {
            Countdown if chrono::NaiveDate::parse_from_str(&self.text, "%Y-%m-%d").is_err() => {
                return Err("Enter a date as YYYY-MM-DD.".into())
            }
            Counter | Water | Breathe if !matches!(self.text.parse::<u16>(), Ok(1..=999)) => {
                return Err("Enter a number from 1 to 999.".into())
            }
            Disk if self.text.len() != 1 || !self.text.as_bytes()[0].is_ascii_alphabetic() => {
                return Err("Choose a drive letter, e.g. C.".into())
            }
            _ => (),
        }
        if self.kind == Community && !crate::community::valid_key(&self.text) {
            return Err("Invalid gallery reference".into());
        }
        if self.kind == Custom {
            crate::studio::validate(&self)?;
        }
        if self.kind == Stocks {
            self.text = crate::market::normalize(&self.text)?;
        }
        if crate::more::mine(self.kind) {
            self.text = crate::more::check(self.kind, &self.text)?;
        }
        if self.kind == Reminders {
            self.text = self
                .text
                .split('|')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(crate::todo::MOST)
                .collect::<Vec<_>>()
                .join("|");
        }
        Ok(self)
    }
}

/// How far a list is scrolled, where it glides to and when the wheel last moved it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Reel {
    pub at: f32,
    pub goal: f32,
    pub ms: i64,
    pub used: i64,
}
/// A finished card kept for a moment. Only the pointer is cloned.
#[derive(Clone, Default)]
pub struct Snap(pub Option<std::rc::Rc<crate::draw::Canvas>>);
impl std::fmt::Debug for Snap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Snap({})", self.0.is_some())
    }
}

/// One thing a widget remembers: when, how much and what.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Entry {
    pub at: i64,
    pub n: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub s: String,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Tile {
    pub spec: Spec,
    pub panel: bool,
    pub pos: Option<(i32, i32)>,
    pub file: String,
    pub checks: u16,
    pub anchor: Option<i64>,
    pub paused: i64,
    #[serde(default)]
    pub page: u8,
    #[serde(default)]
    pub count: i64,
    #[serde(default)]
    pub board: crate::games::Board,
    #[serde(skip)]
    pub forecast: crate::weather::Report,
    #[serde(skip)]
    pub load: f32,
    #[serde(skip)]
    pub phase: f32,
    #[serde(skip)]
    pub transition: i64,
    #[serde(default)]
    pub slots: std::cell::Cell<[f64; 32]>,
    #[serde(skip)]
    pub quote: crate::market::Quote,
    #[serde(skip)]
    pub quotes: std::collections::HashMap<String, crate::market::Quote>,
    /// The card as it looked before the last click, for a soft change.
    #[serde(skip)]
    pub was: Snap,
    /// When each finished task was ticked off.
    #[serde(skip)]
    pub leave: [i64; crate::todo::MOST],
    #[serde(skip)]
    pub reef: std::cell::RefCell<crate::reef::Reef>,
    /// When the widget appeared, for its entrance. Zero skips it.
    #[serde(skip)]
    pub born: i64,
    /// The value shown before the last click, so levels can glide to the new one.
    #[serde(skip)]
    pub from: f32,
    /// Widgets with the same number share one spot. Zero stands alone.
    #[serde(default, skip_serializing_if = "alone")]
    pub stack: u32,
    /// Another widget of the stack is on top.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub under: bool,
    /// Place in the stack and how many there are.
    #[serde(skip)]
    pub deck: (u8, u8),
    /// The way the stack last turned. Zero when the card changed by itself.
    #[serde(skip)]
    pub roll: f32,
    /// Held over another widget that it would stack with.
    #[serde(skip)]
    pub lit: bool,
    #[serde(skip)]
    pub reel: Reel,
    /// Cups, expenses, habits and other records of the newer widgets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<Entry>,
}
impl Tile {
    pub fn new(spec: Spec, panel: bool) -> Self {
        let paused = if spec.kind == Timer {
            spec.minutes as i64 * 60
        } else {
            0
        };
        Tile {
            spec,
            panel,
            pos: None,
            file: String::new(),
            checks: 0,
            anchor: None,
            paused,
            page: 0,
            count: 0,
            board: Default::default(),
            forecast: Default::default(),
            load: 0.,
            phase: 0.,
            transition: 0,
            slots: Default::default(),
            quote: Default::default(),
            quotes: Default::default(),
            was: Snap::default(),
            leave: Default::default(),
            reef: Default::default(),
            born: 0,
            from: 0.,
            stack: 0,
            under: false,
            deck: (0, 1),
            roll: 0.,
            lit: false,
            reel: Reel::default(),
            log: vec![],
        }
    }
    pub fn kind(&self) -> Kind {
        self.spec.kind
    }
    /// The rectangle of a widget that was drawn as a square.
    pub fn roomy(&self) -> bool {
        self.spec.span() == 2 && self.kind().span() == 1
    }
    pub fn seconds(&self, now: i64) -> i64 {
        match (self.anchor, self.kind()) {
            (Some(end), Timer) => end.saturating_sub(now).max(0),
            (Some(start), Stopwatch) => now.saturating_sub(start).max(0),
            _ => self.paused,
        }
    }
    pub fn reset(&mut self) {
        self.anchor = None;
        self.paused = if self.kind() == Timer {
            self.spec.minutes as i64 * 60
        } else {
            0
        };
    }
    pub fn toggle(&mut self, now: i64) {
        if self.kind() == Timer && self.seconds(now) == 0 {
            self.reset();
        }
        if self.anchor.is_some() {
            self.paused = self.seconds(now);
            self.anchor = None;
        } else {
            self.anchor = Some(if self.kind() == Timer {
                now.saturating_add(self.paused)
            } else {
                now.saturating_sub(self.paused)
            })
        }
    }
    // An unchanged key means no surface creation, data read or redraw.
    pub fn key(&self, now: &DateTime<Local>) -> i64 {
        let step = self.interval(now);
        if step < 1000 {
            return now.timestamp_millis() / step as i64;
        }
        match self.kind() {
            Clock if self.spec.motion == Motion::Still => now.timestamp() / 60,
            Digital | World | Clock if step == 1000 => now.timestamp(),
            Stopwatch | Timer => self.seconds(now.timestamp()),
            Cpu | CpuDog | Network | Custom | Community | Clock | Uptime => now.timestamp(),
            Memory => now.timestamp() / 2,
            Battery => now.timestamp() / 10,
            Picture | Pairs | Lights | Dice | Counter | Reminders | Sketch => 0,
            Quote => crate::daily::stamp(),
            Messages => crate::inbox::stamp() * 2880 + now.timestamp() / 60 % 1440,
            Mail | Agenda | Chats | Whatsapp | Calendar => {
                crate::link::stamp() * 2880 + now.timestamp() / 60 % 1440
            }
            Meeting => crate::link::stamp() * 172800 + now.timestamp() % 86400,
            Music => crate::media::stamp(),
            News => crate::news::stamp() * 2880 + now.timestamp() / 60 % 1440,
            Focus if self.anchor.is_some() => now.timestamp(),
            Rings => now.timestamp() / 2,
            k if crate::online::mine(k) => {
                crate::link::stamp() * 2880 + now.timestamp() / 60 % 1440
            }
            _ => now.timestamp() / 60 + now.offset().local_minus_utc() as i64,
        }
    }
    /// Milliseconds until the next useful frame.
    pub fn interval(&self, now: &DateTime<Local>) -> u32 {
        let own = self.pace(now);
        if self.spec.motion == Motion::Still {
            own
        } else {
            own.min(self.spec.world.beat(crate::scenes::known(self.kind())))
        }
    }
    fn pace(&self, now: &DateTime<Local>) -> u32 {
        let still = self.spec.motion == Motion::Still;
        let smooth = self.spec.motion == Motion::Sweep;
        let minute = (60 - now.second()) * 1000;
        match self.kind() {
            Music if still || !crate::media::playing() => 1000,
            Digital | World if still => {
                if self.spec.seconds {
                    1000
                } else {
                    minute
                }
            }
            Battery if still => 10000,
            k if k.ambient() && !still => {
                // Lava is too slow for anyone to see the difference.
                if smooth && self.kind() != Lava {
                    16
                } else if self.kind().lively() {
                    33
                } else {
                    50
                }
            }
            Clock => match self.spec.motion {
                Motion::Sweep => 33,
                Motion::Tick => 1000,
                Motion::Still => minute,
            },
            Flip if now.second() == 0 && !still => 16,
            Custom | Community => match self.spec.motion {
                Motion::Still => 60000,
                Motion::Tick => 1000,
                Motion::Sweep => 33,
            },
            CpuDog | Breathe if self.page == 1 => u32::MAX,
            CpuDog | Breathe if !still => {
                if smooth {
                    16
                } else {
                    33
                }
            }
            Timer | Stopwatch if self.anchor.is_some() => {
                if still {
                    1000
                } else {
                    33
                }
            }
            Timer | Stopwatch => u32::MAX,
            Cpu | CpuDog | Network => 1000,
            Uptime => 10000,
            Memory | Rings => 2000,
            Messages => 2000,
            Focus if self.anchor.is_some() => 1000,
            // The last minute counts down in seconds.
            Meeting if crate::link::close(now.timestamp()) => 1000,
            Picture | Pairs | Lights | Dice | Counter | Reminders | Sketch => u32::MAX,
            Note if !self.spec.text.contains('{') => u32::MAX,
            _ => minute,
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
pub struct Layout {
    pub tiles: Vec<Tile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub installed: Vec<Spec>,
    #[serde(default)]
    pub dark: bool,
    /// Where the taskbar button sits: 0 off, 1 left edge, 2 beside the clock.
    #[serde(default)]
    pub button: u8,
    /// Leave desktop widgets out of the glass pane.
    #[serde(default)]
    pub pane_only: bool,
    /// The user does not want Dunes to start with Windows.
    #[serde(default)]
    pub manual: bool,
    /// Mail, calendar and chats already have room for their taller cards.
    #[serde(default)]
    pub tall: bool,
}
impl Layout {
    fn path() -> PathBuf {
        let mut p = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
        p.push("Dunes");
        p.push("layout.json");
        p
    }
    pub fn load() -> Result<Self, String> {
        let data = match fs::read(Self::path()) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
        };
        let (layout, whole) = Self::read(&data);
        if !whole {
            // Dunes starts with what it could read. The original waits beside it.
            let _ = fs::write(Self::path().with_file_name("layout-damaged.json"), &data);
        }
        Ok(layout)
    }
    /// Everything usable in a saved layout, and whether that was all of it.
    fn read(data: &[u8]) -> (Self, bool) {
        let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(data) else {
            return (Self::default(), false);
        };
        if !v.is_object() {
            return (Self::default(), false);
        }
        let mut part = |k: &str| match v.get_mut(k).map(serde_json::Value::take) {
            Some(serde_json::Value::Array(a)) => a,
            _ => vec![],
        };
        let (tiles, installed) = (part("tiles"), part("installed"));
        let mut whole = true;
        v["tiles"] = serde_json::json!([]);
        v["installed"] = serde_json::json!([]);
        let mut layout: Self = serde_json::from_value(v).unwrap_or_else(|_| {
            whole = false;
            Self::default()
        });
        for s in installed {
            let s = serde_json::from_value::<Spec>(s).ok();
            let s = s.and_then(|s| s.validate().ok());
            layout.installed.extend(s.filter(|s| s.kind == Community));
        }
        for t in tiles {
            let t = serde_json::from_value::<Tile>(t).ok().and_then(|mut t| {
                if let Some(pup) = crate::creator::recover_pup(&t.spec) {
                    t.spec = pup;
                }
                t.spec = t.spec.validate().ok()?;
                // Times and places far outside anything real would only break sums later.
                let far = 1i64 << 42;
                t.anchor = t.anchor.filter(|a| (0..far).contains(a));
                t.paused = t.paused.clamp(-far, far);
                t.count = t.count.clamp(-far, far);
                t.log.retain(|e| e.at.abs() < far && e.n.abs() < 1e15);
                let over = t.log.len().saturating_sub(crate::more::MOST);
                t.log.drain(..over);
                t.pos = t.pos.filter(|p| p.0.abs() < 1 << 20 && p.1.abs() < 1 << 20);
                Some(t)
            });
            whole &= t.is_some();
            layout.tiles.extend(t);
        }
        (layout, whole)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("tmp");
        for t in &self.tiles {
            // JSON has no word for a number that is not one.
            t.slots
                .set(t.slots.get().map(|v| if v.is_finite() { v } else { 0. }));
        }
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_layouts_open() {
        let mut l = Layout {
            dark: true,
            ..Default::default()
        };
        for k in [Clock, Moon, Timer] {
            l.tiles.push(Tile::new(Spec::template(k), false));
        }
        let good = serde_json::to_vec(&l).unwrap();
        let (back, whole) = Layout::read(&good);
        assert!(whole && back.dark && back.tiles.len() == 3);
        let mut v: serde_json::Value = serde_json::from_slice(&good).unwrap();
        v["tiles"][0]["spec"]["kind"] = "nonsense".into();
        v["tiles"][1]["pos"] = serde_json::json!([i32::MAX, i32::MIN]);
        v["tiles"][2]["anchor"] = i64::MIN.into();
        let (back, whole) = Layout::read(&serde_json::to_vec(&v).unwrap());
        assert!(!whole && back.dark && back.tiles.len() == 2);
        assert_eq!((back.tiles[0].pos, back.tiles[1].anchor), (None, None));
        for n in 0..good.len() {
            let (back, whole) = Layout::read(&good[..n]);
            assert!(!whole && back.tiles.is_empty());
        }
        for odd in [
            "null",
            "[]",
            "7",
            "{}",
            r#"{"tiles":{"a":1}}"#,
            r#"{"tiles":[null,1]}"#,
        ] {
            assert!(Layout::read(odd.as_bytes()).0.tiles.is_empty(), "{odd}");
        }
    }
    #[test]
    fn hidden_timer_survives_restart() {
        let mut t = Tile::new(Spec::template(Timer), false);
        t.toggle(20);
        let t: Tile = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        assert_eq!(t.seconds(120), 1400);
        assert_eq!(t.seconds(1600), 0);
    }
    #[test]
    fn stopwatch_pauses() {
        let mut t = Tile::new(Spec::template(Stopwatch), true);
        t.toggle(10);
        t.toggle(20);
        t.toggle(50);
        assert_eq!(t.seconds(52), 12);
    }
}
