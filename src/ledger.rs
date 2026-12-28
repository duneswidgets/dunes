//! Widgets that keep small records on this PC: caffeine, spending, invoices, bills, habits,
//! focus sessions and days to remember. Nothing here goes online.
use crate::{
    draw::*,
    model::{Kind, Kind::*, Motion, Tile},
    more::{self, begin, ground, grouped, plus, title, Ask, Ink, Press, VIVID},
};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike};
use std::f32::consts::PI;

pub fn mine(k: Kind) -> bool {
    matches!(
        k,
        Coffee | Spend | Invoice | Bills | Habits | Focus | Bigdays
    )
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    match t.kind() {
        Coffee => coffee(c, t, now),
        Spend => spend(c, t, now, dark),
        Invoice => invoice(c, t, now, dark),
        Bills => bills(c, t, now, dark),
        Habits => habits(c, t, now, dark),
        Focus => focus(c, t, now),
        _ => bigdays(c, t, now, dark),
    }
}
pub fn press(t: &Tile, x: f32, y: f32, now: &DateTime<Local>) -> Press {
    let near = (x - t.spec.wide() + 26.).hypot(y - 26.) < 22.;
    let empty = t.spec.text.trim().is_empty();
    match t.kind() {
        Spend if near || !spent_any(t, now) => Press::Ask(0),
        Bills | Bigdays if near || empty => Press::Ask(0),
        Habits if near => Press::Ask(0),
        Invoice => match invoice_spot(t, x, y) {
            Spot::Client => Press::Ask(1),
            Spot::Add => Press::Ask(0),
            Spot::Save if items(t).next().is_none() => Press::Ask(0),
            Spot::Save if t.page == 0 => Press::Print,
            _ => Press::Nothing,
        },
        _ => Press::Nothing,
    }
}
pub fn tap(t: &mut Tile, x: f32, y: f32, now: &DateTime<Local>) {
    match t.kind() {
        Coffee => sip(t, x, y, now),
        Habits => tick_habit(t, x, y, now),
        Focus => press_focus(t, x, y, now.timestamp()),
        Invoice if t.page == 1 && invoice_spot(t, x, y) == Spot::Save => {
            // The last one is on the disk, so the next one can begin.
            t.log.clear();
            t.page = 0;
            t.count += 1;
        }
        _ => (),
    }
}
pub fn ask(t: &Tile, what: u8) -> Ask {
    let ask = |title, line: &str, cue, icon, tint| Ask {
        what,
        title,
        line: line.into(),
        cue,
        icon,
        tint,
        text: String::new(),
        again: true,
        hidden: false,
        note: String::new(),
    };
    match (t.kind(), what) {
        (Spend, _) => ask(
            "What did you spend?",
            "A name and an amount. A minus takes one back.",
            "Lunch 12.50",
            "\u{E8C7}",
            SPENT,
        ),
        (Bills, _) => ask(
            "Add a bill",
            "Name, amount and the day of the month it is due.",
            "Music 9.99 14",
            "\u{E825}",
            BILL,
        ),
        (Bigdays, _) => ask(
            "Add a day",
            "A name and a date. Without a year it returns every year.",
            "Anna 12 May",
            "\u{E787}",
            DAY,
        ),
        (Habits, _) => Ask {
            text: t.spec.text.clone(),
            again: false,
            ..ask(
                "Your habits",
                "Up to four short names, separated by commas.",
                "Move, Read, Water",
                "\u{E73E}",
                HABIT,
            )
        },
        (Invoice, 1) => Ask {
            text: client(t).unwrap_or_default().into(),
            again: false,
            ..ask(
                "Bill to",
                "The name of your customer.",
                "Customer",
                "\u{E77B}",
                PAPER,
            )
        },
        _ => ask(
            "Add to the invoice",
            "What it was, how many, and the price of one.",
            "Logo design 2 x 150",
            "\u{E8A5}",
            PAPER,
        ),
    }
}
pub fn answer(t: &mut Tile, what: u8, words: &str, now: &DateTime<Local>) -> Result<(), String> {
    match (t.kind(), what) {
        (Spend, _) => {
            let (name, amount) = entry(words)?;
            more::note(t, now.timestamp(), amount, &name);
            Ok(())
        }
        (Invoice, 1) => {
            t.log.retain(|e| e.at >= 0);
            more::note(t, -1, 0., words);
            t.page = 0;
            Ok(())
        }
        (Invoice, _) => {
            if items(t).count() >= ITEMS {
                return Err(format!("An invoice holds {ITEMS} lines."));
            }
            let (name, many, price) = item(words)?;
            more::note(t, (many * 1000.) as i64, price, &name);
            t.page = 0;
            Ok(())
        }
        (Bills, _) => {
            bill(words)?;
            append(t, words)
        }
        (Bigdays, _) => {
            big(words)?;
            append(t, words)
        }
        (Habits, _) => {
            check(Habits, words)?;
            t.spec.text = words.into();
            Ok(())
        }
        _ => Ok(()),
    }
}
fn append(t: &mut Tile, words: &str) -> Result<(), String> {
    let words = words.trim_matches([',', ' ']);
    let all = if t.spec.text.trim().is_empty() {
        words.to_string()
    } else {
        format!("{}, {words}", t.spec.text)
    };
    check(t.kind(), &all)?;
    t.spec.text = all;
    Ok(())
}
pub fn check(k: Kind, text: &str) -> Result<(), String> {
    let each = |f: &dyn Fn(&str) -> Result<(), String>, most: usize| {
        let all: Vec<_> = parts(text).collect();
        if all.len() > most {
            return Err(format!("There is room for {most}."));
        }
        all.into_iter().try_for_each(f)
    };
    match k {
        Bills => each(&|s| bill(s).map(|_| ()), 16),
        Bigdays => each(&|s| big(s).map(|_| ()), 24),
        Habits => {
            let n = parts(text).count();
            if (1..=4).contains(&n) {
                Ok(())
            } else {
                Err("Name one to four habits, separated by commas.".into())
            }
        }
        Focus => match text.trim().parse::<u32>() {
            Ok(1..=60) => Ok(()),
            _ => Err("A break lasts 1 to 60 minutes.".into()),
        },
        Coffee => match text.trim().parse::<u32>() {
            Ok(50..=1000) => Ok(()),
            _ => Err("Choose a daily limit from 50 to 1000 mg.".into()),
        },
        Spend => match purse(text) {
            (_, v) if v > 0. => Ok(()),
            _ => Err("Enter what a month may cost, for example $ 2000.".into()),
        },
        _ => Ok(()),
    }
}
fn parts(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').map(str::trim).filter(|s| !s.is_empty())
}
// --- Money -----------------------------------------------------------------------------

const SPENT: u32 = 0xff12a67c;
const BILL: u32 = 0xff6a62f0;
const PAPER: u32 = 0xff3478f6;
const DAY: u32 = 0xfff0527d;
const HABIT: u32 = 0xff2fae5e;
/// The currency sign of this Windows account.
fn sign() -> String {
    if cfg!(test) {
        return "$".into();
    }
    static ONE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ONE.get_or_init(|| {
        use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SCURRENCY};
        let mut b = [0u16; 16];
        let n = unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_SCURRENCY, b.as_mut_ptr(), 16) };
        String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
    })
    .clone()
}
/// "₹ 30000" as a sign and a number.
fn purse(text: &str) -> (String, f64) {
    let digits: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mark: String = text
        .chars()
        .filter(|c| !c.is_ascii_digit() && !".,-+ ".contains(*c))
        .take(4)
        .collect();
    let v = digits.trim_matches('.').parse::<f64>().unwrap_or(0.);
    (
        if mark.is_empty() { sign() } else { mark },
        if v.is_finite() { v.min(1e12) } else { 0. },
    )
}
fn cash(mark: &str, v: f64) -> String {
    let places = if v.fract().abs() < 0.005 || v.abs() >= 1e5 {
        0
    } else {
        2
    };
    let text = grouped(v.abs(), places, mark.contains('₹'));
    let minus = if v < -0.004 { "\u{2212}" } else { "" };
    let gap = if mark.chars().all(char::is_alphabetic) && !mark.is_empty() {
        " "
    } else {
        ""
    };
    format!("{minus}{mark}{gap}{text}")
}
/// A plain number, with or without a currency sign and separators.
fn number(s: &str) -> Option<f64> {
    let minus = s.starts_with(['-', '\u{2212}']);
    let s: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != '.')
        .filter(|c| *c != ',')
        .collect();
    let v = s.parse::<f64>().ok()?;
    (v.is_finite() && v <= 1e9).then_some(if minus { -v } else { v })
}
/// "Lunch 12.50", or the amount first.
fn entry(words: &str) -> Result<(String, f64), String> {
    let all: Vec<&str> = words.split_whitespace().collect();
    let at = all.iter().rposition(|w| number(w).is_some());
    let at = at.ok_or("Add an amount, for example Lunch 12.50")?;
    let v = number(all[at]).unwrap_or(0.);
    if v == 0. {
        return Err("The amount is zero".into());
    }
    let rest: Vec<_> = all
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != at)
        .map(|(_, w)| *w)
        .collect();
    let name = rest.join(" ");
    Ok((
        if name.is_empty() {
            "Other".into()
        } else {
            name
        },
        v,
    ))
}
const SORTS: [(&str, u32, &[&str]); 6] = [
    (
        "Food",
        0xffff9f43,
        &[
            "lunch",
            "dinner",
            "breakfast",
            "food",
            "grocer",
            "coffee",
            "tea",
            "snack",
            "pizza",
            "restaurant",
            "milk",
            "fruit",
            "burger",
            "bakery",
            "swiggy",
            "zomato",
            "market",
        ],
    ),
    (
        "Travel",
        0xff3d8bff,
        &[
            "taxi", "uber", "ola", "cab", "bus", "train", "metro", "fuel", "petrol", "gas",
            "flight", "parking", "ticket", "hotel", "diesel", "auto", "car",
        ],
    ),
    (
        "Home",
        0xff18b6a4,
        &[
            "rent",
            "power",
            "electric",
            "water",
            "internet",
            "wifi",
            "phone",
            "repair",
            "clean",
            "furniture",
            "insurance",
            "recharge",
            "bill",
        ],
    ),
    (
        "Fun",
        0xffec5f9b,
        &[
            "movie", "cinema", "game", "netflix", "music", "spotify", "party", "concert", "bar",
            "book", "trip", "drinks",
        ],
    ),
    (
        "Shopping",
        0xff9a6bff,
        &[
            "clothes",
            "shoes",
            "amazon",
            "gift",
            "shirt",
            "flipkart",
            "shop",
            "phone case",
            "toys",
            "dress",
        ],
    ),
    ("Other", 0xff98a2b6, &[]),
];
fn sort(name: &str) -> usize {
    let name = name.to_lowercase();
    // A long word may appear inside another, a short one has to stand alone.
    let has = |w: &&str| {
        if w.len() > 4 {
            name.contains(*w)
        } else {
            name.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w)
        }
    };
    SORTS
        .iter()
        .position(|s| s.0.to_lowercase() == name || s.2.iter().any(has))
        .unwrap_or(5)
}
fn day_of(ts: i64) -> NaiveDate {
    Local
        .timestamp_opt(ts, 0)
        .earliest()
        .map_or(NaiveDate::default(), |d| d.date_naive())
}
fn this_month<'a>(
    t: &'a Tile,
    now: &DateTime<Local>,
) -> impl DoubleEndedIterator<Item = (NaiveDate, &'a crate::model::Entry)> {
    let (y, m) = (now.year(), now.month());
    t.log
        .iter()
        .map(|e| (day_of(e.at), e))
        .filter(move |(d, _)| (d.year(), d.month()) == (y, m))
}
fn spent_any(t: &Tile, now: &DateTime<Local>) -> bool {
    this_month(t, now).next().is_some()
}
fn spend(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let tint = t.spec.accent(SPENT);
    let k = ground(c, 180., tint, dark);
    if !spent_any(t, now) {
        let (mark, v) = purse(&t.spec.text);
        let line = format!("{} for {}", cash(&mark, v), now.format("%B"));
        return begin(
            c,
            "\u{E8C7}",
            tint,
            &t.spec.title,
            &line,
            "Add an expense",
            k,
        );
    }
    title(c, "\u{E8C7}", tint, &now.format("%B").to_string(), 90., k);
    plus(c, c.card - 26., 26., tint);
    let (mark, budget) = purse(&t.spec.text);
    let mut sums = [0f64; 6];
    for (_, e) in this_month(t, now) {
        sums[sort(&e.s)] += e.n;
    }
    let total: f64 = sums.iter().sum();
    let big = cash(&mark, total);
    let size = if big.chars().count() > 9 { 23. } else { 28. };
    c.label(&big, 15., 62., 158., size, 1, k.ink);
    let left = budget - total;
    let (line, col) = if left >= 0. {
        (format!("{} left", cash(&mark, left)), k.soft)
    } else {
        (format!("{} over budget", cash(&mark, -left)), 0xffe5484d)
    };
    c.label(&line, 16., 84., 155., 12.5, 0, col);
    // One bar for the month: each sort takes its part, the rest is still free.
    let whole = budget.max(total).max(1.);
    c.rect(16., 98., 148., 11., 5.5, k.line);
    let st = c.save(16., 98., 1.);
    c.clip_box(0., 0., (148. * total / whole).clamp(0., 148.) as f32, 11.);
    let mut x = 0.;
    for (i, v) in sums.iter().enumerate() {
        let w = (148. * v.max(0.) / whole) as f32;
        if w > 0. {
            c.rect(x, 0., w, 11., 0., SORTS[i].1);
            x += w;
        }
    }
    c.restore(st);
    // Round ends, whatever color they have.
    let mut order: Vec<usize> = (0..6).filter(|i| sums[*i] > 0.).collect();
    order.sort_by(|a, b| sums[*b].total_cmp(&sums[*a]));
    for (n, i) in order.iter().take(3).enumerate() {
        let y = 125. + n as f32 * 17.;
        c.dot(20., y, 4., SORTS[*i].1);
        c.label(SORTS[*i].0, 30., y, 66., 12., 0, k.soft);
        c.text(&cash(&mark, sums[*i]), 84., y, 81., 12., 1, k.ink, 2);
    }
    if t.spec.span() == 1 {
        return;
    }
    // The last two weeks, then what was added most recently.
    let today = now.date_naive();
    let mut days = [0f64; 14];
    for e in &t.log {
        let back = (today - day_of(e.at)).num_days();
        if (0..14).contains(&back) {
            days[13 - back as usize] += e.n.max(0.);
        }
    }
    let most = days.iter().cloned().fold(1., f64::max);
    for (i, v) in days.iter().enumerate() {
        let x = 196. + i as f32 * 9.6;
        let h = (44. * v / most) as f32;
        let on = i == 13;
        c.rect(x, 71. - 44., 6.4, 44., 3.2, k.chip);
        if *v > 0. {
            let col = if on { tint } else { fade(tint, 0.55) };
            c.rect(x, 71. - h.max(5.), 6.4, h.max(5.), 3.2, col);
        }
    }
    c.label("Two weeks", 196., 84., 120., 11., 0, k.soft);
    for (n, (d, e)) in this_month(t, now).rev().take(4).enumerate() {
        let y = 105. + n as f32 * 18.5;
        c.dot(200., y, 3.6, SORTS[sort(&e.s)].1);
        let when = if d == today {
            "Today".into()
        } else {
            d.format("%-d %b").to_string()
        };
        c.label(&e.s, 210., y, 62., 12., 1, k.ink);
        c.text(&when, 262., y, 40., 11., 0, k.soft, 2);
        c.text(&cash(&mark, e.n), 300., y, 64., 12., 1, k.ink, 2);
    }
}
// --- Bills that come back ----------------------------------------------------------------

struct Bill {
    name: String,
    mark: String,
    price: f64,
    day: u32,
}
fn bill(s: &str) -> Result<Bill, String> {
    let bad = || format!("Write \u{201c}{s}\u{201d} as name, amount and day, like Music 9.99 14");
    let all: Vec<&str> = s.split_whitespace().collect();
    if all.len() < 3 {
        return Err(bad());
    }
    let (day, price) = (all[all.len() - 1], all[all.len() - 2]);
    let day = day.trim_end_matches(['.', 't', 'h', 's', 'n', 'd', 'r']);
    let day = day.parse::<u32>().ok().filter(|d| (1..=31).contains(d));
    let v = number(price).filter(|v| *v > 0.);
    let (Some(day), Some(v)) = (day, v) else {
        return Err(bad());
    };
    Ok(Bill {
        name: all[..all.len() - 2].join(" "),
        mark: purse(price).0,
        price: v,
        day,
    })
}
/// The next time a day of the month comes, today included.
fn due(day: u32, today: NaiveDate) -> NaiveDate {
    let on = |first: NaiveDate| {
        let next = first + chrono::Months::new(1);
        let last = (next - Duration::days(1)).day();
        first + Duration::days(day.min(last) as i64 - 1)
    };
    let first = today.with_day(1).unwrap_or(today);
    let here = on(first);
    if here >= today {
        here
    } else {
        on(first + chrono::Months::new(1))
    }
}
const HUES: [u32; 6] = [
    0xffe8505b, 0xff3d8bff, 0xff18a999, 0xfff59e2e, 0xff9a62f5, 0xffe0589f,
];
fn hue(name: &str) -> u32 {
    let n = name.bytes().fold(7u32, |h, b| {
        h.wrapping_mul(31)
            .wrapping_add(b.to_ascii_lowercase() as u32)
    });
    HUES[(n % 6) as usize]
}
fn initial(name: &str) -> String {
    let first = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('•');
    first.to_uppercase().to_string()
}
fn away(days: i64) -> String {
    match days {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        n => format!("in {n} days"),
    }
}
fn bills(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let tint = t.spec.accent(BILL);
    let k = ground(c, 180., tint, dark);
    let mut all: Vec<Bill> = parts(&t.spec.text).filter_map(|s| bill(s).ok()).collect();
    if all.is_empty() {
        let line = "Rent, streaming, phone";
        return begin(c, "\u{E825}", tint, &t.spec.title, line, "Add a bill", k);
    }
    let today = now.date_naive();
    all.sort_by_key(|b| due(b.day, today));
    let total: f64 = all.iter().map(|b| b.price).sum();
    let mark = all[0].mark.clone();
    title(c, "\u{E825}", tint, &t.spec.title, 92., k);
    plus(c, c.card - 26., 26., tint);
    let wide = t.spec.span() == 2;
    let row = |c: &mut Canvas, b: &Bill, x: f32, y: f32, w: f32| {
        let left = (due(b.day, today) - today).num_days();
        badge_letter(c, x, y - 12., 24., &b.name);
        c.label(&b.name, x + 32., y - 7., w - 86., 12.5, 1, k.ink);
        let col = if left < 3 { 0xffe5633a } else { k.soft };
        c.label(&away(left), x + 32., y + 7.5, w - 86., 11., 0, col);
        c.text(
            &cash(&b.mark, b.price),
            x + w - 62.,
            y,
            63.,
            12.5,
            1,
            k.ink,
            2,
        );
    };
    if !wide {
        for (i, b) in all.iter().take(3).enumerate() {
            row(c, b, 14., 60. + i as f32 * 34., 152.);
        }
        let line = format!("{} a month", cash(&mark, total));
        return c.center(&line, 90., 162., 150., 12., 1, k.soft);
    }
    // The month as a line of days, with a coin where money leaves.
    c.label(&cash(&mark, total), 16., 66., 160., 26., 1, k.ink);
    let year = cash(&mark, total * 12.);
    c.label(
        &format!("a month   ·   {year} a year"),
        17.,
        89.,
        165.,
        11.5,
        0,
        k.soft,
    );
    for i in 0..28 {
        let d = today + Duration::days(i);
        let (x, y) = (22. + (i % 7) as f32 * 22.4, 111. + (i / 7) as f32 * 17.);
        let owes = all.iter().find(|b| due(b.day, today) == d);
        match owes {
            Some(b) => {
                c.dot(x, y, 7.6, hue(&b.name));
                c.center(&d.day().to_string(), x, y - 0.2, 20., 9., 1, 0xffffffff);
            }
            None => c.center(&d.day().to_string(), x, y, 20., 10., 0, k.soft),
        }
        if i == 0 {
            c.arc(x, y, 9., 0., 360., 1.2, tint);
        }
    }
    for (i, b) in all.iter().take(4).enumerate() {
        row(c, b, 194., 58. + i as f32 * 33., 170.);
    }
}
fn badge_letter(c: &mut Canvas, x: f32, y: f32, s: f32, name: &str) {
    let col = hue(name);
    let light = mix(col, 0xffffffff, 0.3);
    c.blend(x, y, s, s, s * 0.32, 60., &[(0., light), (1., col)]);
    c.center(
        &initial(name),
        x + s / 2.,
        y + s / 2.,
        s,
        s * 0.52,
        1,
        0xffffffff,
    );
}
// --- Invoices ----------------------------------------------------------------------------

const ITEMS: usize = 12;
#[derive(PartialEq, Clone, Copy, Debug)]
enum Spot {
    Client,
    Add,
    Save,
    None,
}
fn items(t: &Tile) -> impl Iterator<Item = &crate::model::Entry> {
    t.log.iter().filter(|e| e.at >= 0)
}
fn client(t: &Tile) -> Option<&str> {
    t.log.iter().find(|e| e.at < 0).map(|e| e.s.as_str())
}
fn invoice_spot(t: &Tile, x: f32, y: f32) -> Spot {
    if t.spec.span() == 1 {
        if y > 134. {
            return if x < 62. { Spot::Add } else { Spot::Save };
        }
        return if y > 38. && y < 78. {
            Spot::Client
        } else {
            Spot::None
        };
    }
    if x < 142. {
        if y > 134. {
            return if x < 58. { Spot::Add } else { Spot::Save };
        }
        if y > 38. && y < 84. {
            return Spot::Client;
        }
    }
    Spot::None
}
/// "Logo design 2 x 150", "Logo design 150" or "Hosting 3 20".
fn item(words: &str) -> Result<(String, f64, f64), String> {
    let plain = words.replace(['×', '*'], " x ");
    let mut all: Vec<&str> = plain.split_whitespace().collect();
    let bad = "Write it like Logo design 2 x 150";
    let price = all.pop().and_then(number).ok_or(bad)?;
    let mut many = 1.;
    if all.last().is_some_and(|w| w.eq_ignore_ascii_case("x")) {
        all.pop();
        many = all.pop().and_then(number).ok_or(bad)?;
    } else if all.len() > 1 {
        if let Some(n) = all.last().and_then(|w| w.parse::<f64>().ok()) {
            many = n;
            all.pop();
        }
    }
    if all.is_empty() || !(0.001..=100_000.).contains(&many) || price == 0. {
        return Err(bad.into());
    }
    Ok((all.join(" "), many, price))
}
struct Paper {
    from: String,
    mark: String,
    tax: f64,
    net: f64,
}
impl Paper {
    fn of(t: &Tile) -> Self {
        let mut p = t.spec.text.split('|').map(str::trim);
        let from = p.next().unwrap_or("").to_string();
        let mark = p.next().filter(|s| !s.is_empty()).map(str::to_string);
        let tax = p
            .next()
            .and_then(|s| s.trim_end_matches('%').trim().parse::<f64>().ok())
            .filter(|v| (0.0..=100.).contains(v))
            .unwrap_or(0.);
        Self {
            from: if from.is_empty() {
                "Your business".into()
            } else {
                from
            },
            mark: mark.unwrap_or_else(sign).chars().take(4).collect(),
            tax,
            net: items(t).map(|e| e.at as f64 / 1000. * e.n).sum(),
        }
    }
    fn total(&self) -> f64 {
        self.net * (1. + self.tax / 100.)
    }
}
fn invoice(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let tint = t.spec.accent(PAPER);
    let k = ground(c, 180., tint, dark);
    let p = Paper::of(t);
    let n = items(t).count();
    let no = format!("No. {:04}", t.count.clamp(0, 9998) + 1);
    let who = client(t).unwrap_or("Choose a customer");
    let wide = t.spec.span() == 2;
    let room = if wide { 128. } else { 150. };
    title(c, "\u{E8A5}", tint, &no, 100., k);
    c.label("Bill to", 16., 51., room, 11., 0, k.soft);
    let col = if client(t).is_some() { k.ink } else { tint };
    c.label(who, 16., 67., room, 14.5, 1, col);
    let total = cash(&p.mark, p.total());
    let size = if total.chars().count() > 9 { 20. } else { 27. };
    c.label(&total, 15., 99., room + 6., size, 1, k.ink);
    let line = match n {
        0 => "Nothing on it yet".into(),
        1 => "1 item".into(),
        n => format!("{n} items"),
    };
    c.label(&line, 16., 120., room, 11.5, 0, k.soft);
    // Add a line, then save the paper or begin a new one.
    c.rect(14., 138., 36., 29., 14.5, k.chip);
    c.line(26., 152.5, 38., 152.5, 1.9, k.ink);
    c.line(32., 146.5, 32., 158.5, 1.9, k.ink);
    let (bx, bw) = (56., if wide { 80. } else { 110. });
    let label = match (n, t.page) {
        (0, _) => "Add item",
        (_, 0) => "Save PDF",
        _ => "New",
    };
    let (a, b) = if t.page == 1 && n > 0 {
        (0xff3cc487, 0xff16a066)
    } else {
        (mix(tint, 0xffffffff, 0.16), tint)
    };
    c.blend(bx, 138., bw, 29., 14.5, 60., &[(0., a), (1., b)]);
    c.center(label, bx + bw / 2., 152., bw, 12.5, 1, 0xffffffff);
    if !wide {
        return;
    }
    // The sheet itself, lying on the card and leaving it at the bottom.
    let (x, w) = (152., 212.);
    c.shadow(x, 14., w, 190., 8., 14., if dark { 0.5 } else { 0.2 });
    let (sheet, ink, soft) = if dark {
        (0xfff3f5fa, 0xff1c2230, 0xff7b8496)
    } else {
        (0xffffffff, 0xff1c2230, 0xff7b8496)
    };
    c.rect(x, 14., w, 190., 8., sheet);
    c.rect(x, 14., w, 5., 0., tint);
    c.label(&p.from, x + 12., 34., 120., 12., 1, ink);
    let date = now.format("%-d %b %Y").to_string();
    c.text(&date, x + 110., 34., 91., 10.5, 0, soft, 2);
    c.line(x + 12., 47., x + w - 12., 47., 0.8, 0x1a101830);
    let all: Vec<_> = items(t).collect();
    let room = if p.tax > 0. { 4 } else { 5 };
    let shown = if n > room { room - 1 } else { n };
    for (i, e) in all[n - shown..].iter().enumerate() {
        let y = 60. + i as f32 * 18.;
        let many = e.at as f64 / 1000.;
        let name = if many == 1. {
            e.s.clone()
        } else {
            format!("{} × {many}", e.s)
        };
        c.label(&name, x + 12., y, 122., 11.5, 0, ink);
        c.text(
            &cash(&p.mark, many * e.n),
            x + 122.,
            y,
            79.,
            11.5,
            1,
            ink,
            2,
        );
    }
    if n > shown {
        let y = 60. + shown as f32 * 18.;
        c.label(
            &format!("and {} more", n - shown),
            x + 12.,
            y,
            120.,
            11.,
            0,
            soft,
        );
    }
    if n == 0 {
        for i in 0..4 {
            let y = 57. + i as f32 * 18.;
            c.rect(x + 12., y, 96. - i as f32 * 11., 6., 3., 0x12101830);
            c.rect(x + w - 46., y, 34., 6., 3., 0x12101830);
        }
    }
    c.line(x + 12., 142., x + w - 12., 142., 0.8, 0x1a101830);
    if p.tax > 0. {
        let y = 132.;
        c.label(&format!("Tax {}%", p.tax), x + 12., y, 90., 11., 0, soft);
        c.text(
            &cash(&p.mark, p.total() - p.net),
            x + 112.,
            y,
            89.,
            11.,
            0,
            soft,
            2,
        );
    }
    c.label("Total", x + 12., 157., 80., 13., 1, ink);
    c.text(&total, x + 82., 157., 119., 15., 1, tint, 2);
}
/// The letters a PDF knows without bringing a font along.
fn letters(s: &str) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    for ch in s.chars() {
        match ch {
            '₹' => out.extend(b"Rs. "),
            '€' => out.push(0x80),
            '–' | '\u{2212}' => out.push(b'-'),
            '’' | '‘' => out.push(b'\''),
            '“' | '”' => out.push(b'"'),
            '(' | ')' | '\\' => out.extend([b'\\', ch as u8]),
            ' '..='~' => out.push(ch as u8),
            '\u{a1}'..='\u{ff}' => out.push(ch as u32 as u8),
            _ => {
                return Err(format!(
                    "The PDF knows Latin letters only, and “{s}” has others."
                ))
            }
        }
    }
    Ok(out)
}
/// Widths of the Helvetica letters from space to ~, in thousandths.
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
/// The invoice as one A4 page.
pub fn pdf(t: &Tile, now: &DateTime<Local>) -> Result<Vec<u8>, String> {
    let p = Paper::of(t);
    let mut page: Vec<u8> = vec![];
    let mut write = |x: f32, y: f32, size: f32, bold: bool, gray: f32, right: bool, s: &str| {
        let text = letters(s)?;
        let wide: u32 = text
            .iter()
            .filter(|b| **b != b'\\')
            .map(|b| {
                WIDTHS
                    .get((*b as usize).wrapping_sub(32))
                    .copied()
                    .unwrap_or(556) as u32
            })
            .sum();
        let x = if right {
            x - wide as f32 * size / 1000.
        } else {
            x
        };
        let font = if bold { "F2" } else { "F1" };
        page.extend(
            format!("BT {gray} g /{font} {size} Tf {x:.2} {:.2} Td (", 842. - y).into_bytes(),
        );
        page.extend(text);
        page.extend(b") Tj ET\n");
        Ok::<(), String>(())
    };
    let no = format!("{:04}", t.count.clamp(0, 9998) + 1);
    write(56., 84., 30., true, 0.1, false, "Invoice")?;
    write(539., 74., 11., true, 0.1, true, &format!("No. {no}"))?;
    let date = now.format("%-d %B %Y").to_string();
    write(539., 90., 10., false, 0.45, true, &date)?;
    for (x, name, who) in [
        (56., "From", p.from.as_str()),
        (300., "Bill to", client(t).unwrap_or("-")),
    ] {
        write(x, 140., 9., false, 0.5, false, name)?;
        write(x, 156., 13., true, 0.1, false, who)?;
    }
    for (x, name, right) in [
        (56., "Description", false),
        (360., "Quantity", true),
        (450., "Price", true),
        (539., "Amount", true),
    ] {
        write(x, 214., 9., false, 0.5, right, name)?;
    }
    let mut y = 242.;
    for e in items(t) {
        let many = e.at as f64 / 1000.;
        let name: String = e.s.chars().take(46).collect();
        write(56., y, 11., false, 0.1, false, &name)?;
        write(360., y, 11., false, 0.1, true, &many.to_string())?;
        write(450., y, 11., false, 0.1, true, &cash(&p.mark, e.n))?;
        write(539., y, 11., false, 0.1, true, &cash(&p.mark, many * e.n))?;
        y += 26.;
    }
    let end = y - 6.;
    y += 18.;
    if p.tax > 0. {
        write(450., y, 10., false, 0.45, true, "Subtotal")?;
        write(539., y, 10., false, 0.45, true, &cash(&p.mark, p.net))?;
        y += 18.;
        write(450., y, 10., false, 0.45, true, &format!("Tax {}%", p.tax))?;
        let tax = cash(&p.mark, p.total() - p.net);
        write(539., y, 10., false, 0.45, true, &tax)?;
        y += 26.;
    }
    write(430., y, 13., true, 0.1, true, "Total")?;
    write(539., y, 15., true, 0.1, true, &cash(&p.mark, p.total()))?;
    let mut art = b"0.2 0.47 0.96 rg 0 834 595 8 re f 0.85 G 0.8 w\n".to_vec();
    for y in [224., end] {
        art.extend(format!("56 {:.1} m 539 {:.1} l S\n", 842. - y, 842. - y).into_bytes());
    }
    art.extend(page);
    let font = |name: &str| {
        format!("<</Type/Font/Subtype/Type1/BaseFont/{name}/Encoding/WinAnsiEncoding>>")
            .into_bytes()
    };
    let mut stream = format!("<</Length {}>>stream\n", art.len()).into_bytes();
    stream.extend(art);
    stream.extend(b"\nendstream");
    let parts = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R/F2 6 0 R>>>>>>".to_vec(),
        stream,
        font("Helvetica"),
        font("Helvetica-Bold"),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut at = vec![];
    for (i, part) in parts.iter().enumerate() {
        at.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        out.extend(part);
        out.extend(b"\nendobj\n");
    }
    let start = out.len();
    out.extend(b"xref\n0 7\n0000000000 65535 f \n");
    for a in at {
        out.extend(format!("{a:010} 00000 n \n").into_bytes());
    }
    out.extend(format!("trailer<</Size 7/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n").into_bytes());
    Ok(out)
}
// --- Habits --------------------------------------------------------------------------------

fn days_shown(t: &Tile) -> i64 {
    if t.spec.span() == 2 {
        14
    } else {
        7
    }
}
/// Left edge of the days, their pitch, and the first row with its pitch.
fn habit_grid(t: &Tile) -> (f32, f32, f32, f32) {
    let n = parts(&t.spec.text).take(4).count().max(1) as f32;
    let (x, dx) = if t.spec.span() == 2 {
        (92., 16.6)
    } else {
        (62., 15.4)
    };
    (x, dx, 58., 112. / n)
}
fn done(t: &Tile, day: i64, i: usize) -> bool {
    t.log.iter().any(|e| e.at == day && e.n == i as f64)
}
fn tick_habit(t: &mut Tile, x: f32, y: f32, now: &DateTime<Local>) {
    let (left, dx, top, dy) = habit_grid(t);
    let n = parts(&t.spec.text).take(4).count();
    let row = ((y - top) / dy).floor();
    if row < 0. || row as usize >= n {
        return;
    }
    let shown = days_shown(t);
    // A tap on the name counts for today.
    let col = if x < left {
        shown - 1
    } else {
        ((x - left) / dx).floor() as i64
    };
    if col >= shown {
        return;
    }
    let day = now.date_naive().to_epoch_days() as i64 - (shown - 1 - col);
    let i = row as usize;
    if done(t, day, i) {
        t.log.retain(|e| !(e.at == day && e.n == i as f64));
    } else {
        more::note(t, day, i as f64, "");
    }
}
fn streak(t: &Tile, today: i64, i: usize) -> i64 {
    // Today still counts as open.
    let mut day = if done(t, today, i) { today } else { today - 1 };
    let mut n = 0;
    while done(t, day, i) && n < 999 {
        n += 1;
        day -= 1;
    }
    n
}
fn habits(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let tint = t.spec.accent(HABIT);
    let k = ground(c, 180., tint, dark);
    title(c, "\u{E73E}", tint, &t.spec.title, 92., k);
    let (ex, ey) = (c.card - 26., 26.);
    c.dot(ex, ey, 12.5, k.chip);
    c.icon("\u{E70F}", ex, ey, 11.5, k.soft);
    let names: Vec<&str> = parts(&t.spec.text).take(4).collect();
    let (left, dx, top, dy) = habit_grid(t);
    let shown = days_shown(t);
    let today = now.date_naive().to_epoch_days() as i64;
    let wide = t.spec.span() == 2;
    for i in 0..shown {
        let d = now.date_naive() - Duration::days(shown - 1 - i);
        let x = left + (i as f32 + 0.5) * dx;
        let on = i == shown - 1;
        let name = &d.format("%a").to_string()[..1];
        let col = if on { tint } else { k.soft };
        c.center(name, x, 50., 16., 10.5, on as u8, col);
    }
    for (i, name) in names.iter().enumerate() {
        let y = top + dy * (i as f32 + 0.5);
        let col = if names.len() == 1 {
            tint
        } else {
            [tint, 0xff3d8bff, 0xffff9f3d, 0xff9a62f5][i]
        };
        let size = if wide { 13.5 } else { 11.5 };
        c.label(name, 15., y, left - 17., size, 1, k.ink);
        let mut before = None;
        for d in 0..shown {
            let x = left + (d as f32 + 0.5) * dx;
            let yes = done(t, today - (shown - 1 - d), i);
            if yes {
                // Days in a row hold hands.
                if let Some(px) = before {
                    c.line(px, y, x, y, 4., fade(col, 0.4));
                }
            }
            before = yes.then_some(x);
        }
        for d in 0..shown {
            let x = left + (d as f32 + 0.5) * dx;
            if done(t, today - (shown - 1 - d), i) {
                c.dot(x, y, 6.1, col);
                c.stroke(
                    &[(x - 2.5, y + 0.2), (x - 0.6, y + 2.1), (x + 2.8, y - 2.)],
                    1.4,
                    0xffffffff,
                    false,
                );
            } else if d == shown - 1 {
                c.arc(x, y, 5.4, 0., 360., 1.5, col);
            } else {
                c.dot(x, y, 5.4, fade(k.ink, 0.08));
            }
        }
        if wide {
            let n = streak(t, today, i);
            c.icon(
                "\u{ECAD}",
                337.,
                y,
                12.5,
                if n > 0 { 0xffff8a3c } else { fade(k.soft, 0.4) },
            );
            c.label(
                &n.to_string(),
                346.,
                y,
                26.,
                13.,
                1,
                if n > 0 { k.ink } else { k.soft },
            );
        }
    }
}
// --- Focus -----------------------------------------------------------------------------------

const ROUND: i64 = 4;
fn lasts(t: &Tile) -> i64 {
    if t.page == 1 {
        let rest = t.spec.text.trim().parse::<i64>().unwrap_or(5).clamp(1, 60);
        // The fourth break is a long one.
        rest * 60 * if t.count % ROUND == 0 { 3 } else { 1 }
    } else {
        t.spec.minutes.clamp(1, 599) as i64 * 60
    }
}
fn left(t: &Tile, now: i64) -> i64 {
    match t.anchor {
        Some(end) => end.saturating_sub(now).clamp(0, lasts(t)),
        None if t.paused > 0 => t.paused.min(lasts(t)),
        None => lasts(t),
    }
}
fn press_focus(t: &mut Tile, x: f32, y: f32, now: i64) {
    if (x - 150.).hypot(y - 154.) < 22. {
        // Skip to the other half without counting it.
        t.page = 1 - t.page.min(1);
        t.anchor = None;
        t.paused = 0;
        return;
    }
    if t.anchor.is_some() {
        t.paused = left(t, now).max(1);
        t.anchor = None;
    } else {
        t.anchor = Some(now + left(t, now));
        t.paused = 0;
    }
}
/// The time is up. A break begins by itself, work waits for a tap.
pub fn ended(t: &mut Tile, now: i64) -> bool {
    if t.kind() != Focus || t.anchor.is_none_or(|end| end > now) {
        return false;
    }
    let end = t.anchor.unwrap_or(now);
    t.anchor = None;
    t.paused = 0;
    if t.page == 0 {
        t.count += 1;
        let minutes = t.spec.minutes as f64;
        more::note(t, end, minutes, "");
        t.page = 1;
        if now - end < 60 {
            t.anchor = Some(now + lasts(t));
        }
    } else {
        t.page = 0;
    }
    true
}
fn focus(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let work = t.page == 0;
    let (a, b) = if work {
        let tint = t.spec.accent(0xffef4a4a);
        (mix(tint, 0xffffa05a, 0.45), mix(tint, 0xff7a1040, 0.35))
    } else {
        (0xff37c9a5, 0xff0f6d8c)
    };
    c.blend(0., 0., c.card, 180., 0., 60., &[(0., a), (1., b)]);
    c.glow(30., 0., 150., 0x34ffffff);
    let secs = left(t, now.timestamp());
    let part = 1. - secs as f32 / lasts(t).max(1) as f32;
    let (x, y, r) = (90., 82., 55.);
    c.arc(x, y, r, 0., 360., 8., 0x30ffffff);
    c.arc(x, y, r, -90., 360. * part.max(0.003), 8., 0xffffffff);
    let q = (360. * part - 90.).to_radians();
    c.dot(x + q.cos() * r, y + q.sin() * r, 6.5, 0xffffffff);
    let name = match (work, t.anchor.is_some()) {
        (true, true) => "Focus",
        (true, false) => "Tap to focus",
        (_, true) => "Break",
        _ => "Tap to rest",
    };
    c.center(
        &format!("{:02}:{:02}", secs / 60, secs % 60),
        x,
        y - 4.,
        100.,
        28.,
        1,
        0xffffffff,
    );
    c.center(name, x, y + 20., 96., 11.5, 0, 0xdcffffff);
    for i in 0..ROUND {
        let gone = t.count % ROUND;
        let gone = if !work && gone == 0 { ROUND } else { gone };
        let x = 26. + i as f32 * 14.;
        let on = i < gone;
        c.dot(x, 156., 4.4, if on { 0xffffffff } else { 0x44ffffff });
    }
    c.dot(150., 154., 13., 0x2cffffff);
    c.icon("\u{E893}", 150.5, 154., 11., 0xffffffff);
    if t.spec.span() == 1 {
        return;
    }
    let today = now.date_naive();
    let mut days = [0f64; 7];
    for e in &t.log {
        let back = (today - day_of(e.at)).num_days();
        if (0..7).contains(&back) {
            days[6 - back as usize] += e.n;
        }
    }
    let m = days[6] as i64;
    c.label("Today", 196., 26., 120., 12.5, 0, 0xdcffffff);
    let text = if m >= 60 {
        format!("{} h {:02} min", m / 60, m % 60)
    } else {
        format!("{m} min")
    };
    c.label(&text, 195., 50., 170., 25., 1, 0xffffffff);
    let most = days.iter().cloned().fold(60., f64::max);
    for (i, v) in days.iter().enumerate() {
        let x = 200. + i as f32 * 23.6;
        let h = (72. * v / most) as f32;
        c.rect(x, 76., 13., 72., 6.5, 0x24ffffff);
        if *v > 0. {
            c.rect(
                x,
                148. - h.max(13.),
                13.,
                h.max(13.),
                6.5,
                if i == 6 { 0xffffffff } else { 0xa0ffffff },
            );
        }
        let d = today - Duration::days(6 - i as i64);
        let name = &d.format("%a").to_string()[..1];
        c.center(name, x + 6.5, 161., 20., 11., (i == 6) as u8, 0xe0ffffff);
    }
}
// --- Days to remember ------------------------------------------------------------------------

struct Big {
    name: String,
    year: Option<i32>,
    month: u32,
    day: u32,
}
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
fn month(s: &str) -> Option<u32> {
    let s = s.to_lowercase();
    if s.len() < 3 {
        return None;
    }
    MONTHS
        .iter()
        .position(|m| s.starts_with(m))
        .map(|i| i as u32 + 1)
}
fn big(s: &str) -> Result<Big, String> {
    let bad = format!("Write \u{201c}{s}\u{201d} as a name and a date, like Anna 12 May");
    let mut all: Vec<&str> = s.split_whitespace().collect();
    let year = |s: &str| s.parse::<i32>().ok().filter(|y| (1900..=2199).contains(y));
    let mut out = Big {
        name: String::new(),
        year: None,
        month: 0,
        day: 0,
    };
    let last = *all.last().ok_or(bad.clone())?;
    if last.contains('-') && last.starts_with(|c: char| c.is_ascii_digit()) {
        let n: Vec<_> = last.split('-').collect();
        let rest = if n.len() == 3 {
            out.year = Some(year(n[0]).ok_or(bad.clone())?);
            &n[1..]
        } else {
            &n[..]
        };
        if rest.len() != 2 {
            return Err(bad);
        }
        out.month = rest[0].parse().map_err(|_| bad.clone())?;
        out.day = rest[1].parse().map_err(|_| bad.clone())?;
        all.pop();
    } else {
        if all.len() > 3 {
            if let Some(y) = year(last) {
                out.year = Some(y);
                all.pop();
            }
        }
        let (b, a) = (all.pop().unwrap_or(""), all.pop().unwrap_or(""));
        let (d, m) = match (month(a), month(b)) {
            (_, Some(m)) => (a, m),
            (Some(m), _) => (b, m),
            _ => return Err(bad),
        };
        let digits: String = d.chars().take_while(char::is_ascii_digit).collect();
        out.month = m;
        out.day = digits.parse().map_err(|_| bad.clone())?;
    }
    out.name = all.join(" ");
    let fits = NaiveDate::from_ymd_opt(out.year.unwrap_or(2028), out.month, out.day).is_some();
    if out.name.is_empty() || !fits {
        return Err(bad);
    }
    Ok(out)
}
/// Every date still to come, the nearest first.
fn ahead(text: &str, today: NaiveDate) -> Vec<(String, NaiveDate)> {
    let on = |y: i32, b: &Big| {
        NaiveDate::from_ymd_opt(y, b.month, b.day)
            // The 29th of February in other years.
            .or_else(|| NaiveDate::from_ymd_opt(y, b.month, 28))
            .unwrap_or(today)
    };
    let mut v: Vec<_> = parts(text)
        .filter_map(|s| big(s).ok())
        .filter_map(|b| {
            let d = match b.year {
                Some(y) => on(y, &b),
                None if on(today.year(), &b) >= today => on(today.year(), &b),
                None => on(today.year() + 1, &b),
            };
            (d >= today).then_some((b.name, d))
        })
        .collect();
    v.sort_by_key(|(_, d)| *d);
    v
}
fn bigdays(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let tint = t.spec.accent(DAY);
    let today = now.date_naive();
    let all = ahead(&t.spec.text, today);
    let Some((name, first)) = all.first() else {
        let k = ground(c, 180., tint, dark);
        let line = "Birthdays, trips, holidays";
        return begin(c, "\u{E787}", tint, &t.spec.title, line, "Add a day", k);
    };
    let wide = t.spec.span() == 2;
    let k = ground(c, 180., tint, dark);
    // The next one gets a stage of its own.
    let (w, h) = if wide { (178., 180.) } else { (180., 112.) };
    let light = mix(tint, 0xffffb070, 0.6);
    c.blend(0., 0., w, h, 0., 60., &[(0., light), (1., tint)]);
    let bits = [0xffffe27a, 0xffffffff, 0xff8fe3ff, 0xffb9ffb0, 0xffffc1e3];
    let secs = if t.spec.motion == Motion::Still {
        0.
    } else {
        now.minute() as f32
    };
    for i in 0..22u32 {
        let (x, y) = (
            crate::sky::hash(i * 7 + 1) * w,
            crate::sky::hash(i * 7 + 2) * h,
        );
        let q = (crate::sky::hash(i * 7 + 3) * 360. + secs * 6.).to_radians();
        let (s, k) = (q.sin() * 3.4, q.cos() * 3.4);
        let col = fade(bits[i as usize % 5], 0.5);
        c.line(x - s, y - k, x + s, y + k, 2.4, col);
    }
    let days = (*first - today).num_days();
    let big = if days == 0 {
        "Today".into()
    } else {
        days.to_string()
    };
    let base = if wide { 24. } else { 0. };
    c.cast(
        &big,
        16.,
        base + 38.,
        150.,
        if days == 0 { 36. } else { 44. },
        1,
        WHITE,
        0,
    );
    let line = match days {
        0 => first.format("%-d %B").to_string(),
        1 => format!("day to {}", first.format("%-d %b")),
        _ => format!("days to {}", first.format("%-d %b")),
    };
    c.cast(&line, 17., base + 69., 146., 12.5, 0, 0xf0ffffff, 0);
    c.cast(name, 17., base + 91., 146., 16., 1, WHITE, 0);
    let (px, py) = (c.card - 26., 26.);
    if wide {
        plus(c, px, py, tint);
        c.label(&t.spec.title, 196., 26., 130., 14., 1, k.ink);
    } else {
        c.dot(px, py, 12.5, 0x3cffffff);
        c.line(px - 5., py, px + 5., py, 1.9, 0xffffffff);
        c.line(px, py - 5., px, py + 5., 1.9, 0xffffffff);
    }
    let (x, room, y0, gap, most) = if wide {
        (196., 168., 59., 28., 4)
    } else {
        (16., 149., 130., 28., 2)
    };
    if all.len() == 1 {
        c.label("Press + for the next one", x, y0 + 8., room, 12., 0, k.soft);
    }
    for (i, (name, d)) in all.iter().skip(1).take(most).enumerate() {
        let y = y0 + i as f32 * gap;
        c.rect(x, y - 9., 3.5, 18., 1.7, hue(name));
        c.label(name, x + 11., y, room - 82., 12.5, 1, k.ink);
        let n = (*d - today).num_days();
        let line = if n < 100 {
            away(n)
        } else {
            d.format("%-d %b").to_string()
        };
        c.text(&line, x + room - 72., y, 72., 11.5, 0, k.soft, 2);
    }
}
// --- Caffeine ----------------------------------------------------------------------------------

const DRINKS: [(&str, f64); 4] = [
    ("Espresso", 63.),
    ("Coffee", 95.),
    ("Tea", 47.),
    ("Cola", 34.),
];
/// Half of it is gone after about five hours.
const HALF: f64 = 18_000.;
/// Below this most people sleep well.
const QUIET: f64 = 50.;
fn level(t: &Tile, ts: i64) -> f64 {
    t.log
        .iter()
        .filter(|e| e.at <= ts && ts - e.at < 172_800)
        .map(|e| e.n * 0.5f64.powf((ts - e.at) as f64 / HALF))
        // An empty sum is minus zero, and would read that way.
        .fold(0., |a, b| a + b)
}
fn drinks(t: &Tile) -> usize {
    if t.spec.span() == 2 {
        4
    } else {
        3
    }
}
fn chip_width(t: &Tile) -> f32 {
    let n = drinks(t) as f32;
    let room = if n > 3. { 356. } else { 156. };
    (room - 6. * (n - 1.)) / n
}
/// The last cup can be taken back for ten minutes.
fn fresh(t: &Tile, ts: i64) -> bool {
    t.log
        .last()
        .is_some_and(|e| (0..600).contains(&(ts - e.at)))
}
fn sip(t: &mut Tile, x: f32, y: f32, now: &DateTime<Local>) {
    let ts = now.timestamp();
    if y > 134. {
        let i = ((x - 12.) / (chip_width(t) + 6.)).floor().max(0.) as usize;
        if let Some((name, mg)) = DRINKS.get(i).filter(|_| i < drinks(t)) {
            t.from = level(t, ts) as f32;
            more::note(t, ts, *mg, name);
        }
    } else if y < 44. && x > t.spec.wide() - 46. && fresh(t, ts) {
        t.from = level(t, ts) as f32;
        t.log.pop();
    }
}
fn coffee(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let ts = now.timestamp();
    let w = c.card;
    let tint = t.spec.accent(0xffc98a52);
    c.blend(
        0.,
        0.,
        w,
        180.,
        0.,
        70.,
        &[(0., 0xff5a3826), (0.55, 0xff3c2318), (1., 0xff22120c)],
    );
    c.glow(w * 0.75, 40., 130., fade(tint, 0.3));
    let k: Ink = VIVID;
    let limit = t.spec.text.trim().parse::<f64>().unwrap_or(400.);
    let mg = level(t, ts);
    let since = crate::live::since(t, now, 700.);
    let shown = t.from as f64 + (mg - t.from as f64) * since as f64;
    let shown = if since >= 1. { mg } else { shown };
    title(c, "\u{EC32}", tint, &t.spec.title, 92., k);
    c.label(&format!("{shown:.0}"), 15., 67., 100., 38., 1, 0xffffffff);
    let nw = c.measure(&format!("{shown:.0}"), 38., 1);
    c.label("mg", 13. + nw, 75., 40., 14., 1, 0xc8ffffff);
    c.label("active now", 17., 95., 100., 12., 0, 0xc8ffffff);
    let midnight = ts - now.num_seconds_from_midnight() as i64;
    let today: f64 = (t.log.iter().filter(|e| e.at >= midnight)).fold(0., |a, e| a + e.n);
    let line = if today > limit {
        "Over your limit".into()
    } else if mg > QUIET {
        // When the level will have come down.
        let secs = (mg / QUIET).log2() * HALF;
        let at = *now + Duration::seconds(secs as i64);
        let f = if t.spec.twelve { "%-I:%M %p" } else { "%H:%M" };
        format!("Calm by {}", at.format(f))
    } else {
        "Sleep is safe".into()
    };
    let col = if today > limit {
        0xffffa38a
    } else {
        0xffffe0bd
    };
    c.label(&line, 17., 116., 112., 12., 1, col);
    // The mug, as full as the day.
    let (cx, cy) = (134., 88.);
    let secs = if t.spec.motion == Motion::Still {
        1.3
    } else {
        (now.timestamp_millis() % 60_000) as f32 / 1000.
    };
    if mg > 5. {
        for i in 0..3 {
            let x0 = cx - 9. + i as f32 * 9.;
            // Whole turns in a minute, so the steam never jumps.
            let pts: Vec<_> = (0..12)
                .map(|j| {
                    let v = j as f32 / 11.;
                    let q = v * 5.5 - secs * 2. * PI / 4. + i as f32 * 2.;
                    (x0 + q.sin() * 3.6 * v, cy - 24. - v * 24.)
                })
                .collect();
            for (j, p) in pts.windows(2).enumerate() {
                let v = j as f32 / 11.;
                let a = 0.4 * (v * PI).sin();
                c.line(p[0].0, p[0].1, p[1].0, p[1].1, 2.6, fade(0xffffffff, a));
            }
        }
    }
    c.ellipse(cx, cy + 27., 27., 4.5, 0x50000000);
    c.arc(cx + 21., cy + 2., 9., -80., 160., 4.6, 0xffe9dccd);
    let cup = |c: &Canvas, y0: f32, y1: f32, col: u32| {
        let at = |v: f32| 21. - 5. * ((v + 20.) / 46.).powi(3);
        let mut p: Vec<_> = (0..=8)
            .map(|i| {
                let v = y0 + (y1 - y0) * i as f32 / 8.;
                (cx - at(v), cy + v)
            })
            .collect();
        let back: Vec<_> = p.iter().rev().map(|(x, y)| (2. * cx - x, *y)).collect();
        p.extend(back);
        c.poly(&p, col);
    };
    cup(c, -20., 26., 0xfffbf3ea);
    let part = (today / limit).clamp(0., 1.) as f32;
    if part > 0. {
        cup(c, 23. - 36. * part, 23., mix(tint, 0xff6b3d1f, 0.45));
    }
    c.ellipse(cx, cy - 20., 21., 4.6, 0xffe6d8c8);
    c.ellipse(
        cx,
        cy - 19.6,
        18.,
        3.4,
        if today > 0. { 0xff5b3219 } else { 0xffd4c4b2 },
    );
    if fresh(t, ts) {
        c.dot(w - 26., 26., 12.5, 0x2cffffff);
        c.icon("\u{E7A7}", w - 26., 26., 11.5, 0xffffffff);
    }
    let cw = chip_width(t);
    for (i, (name, mg)) in DRINKS.iter().take(drinks(t)).enumerate() {
        let x = 12. + i as f32 * (cw + 6.);
        c.rect(x, 136., cw, 34., 12., 0x24ffffff);
        c.center(name, x + cw / 2., 147., cw, 10.8, 1, 0xffffffff);
        c.center(
            &format!("+{mg}"),
            x + cw / 2.,
            160.,
            cw,
            10.5,
            0,
            0xc0ffffff,
        );
    }
    if t.spec.span() == 1 {
        return;
    }
    // The curve of the day, from four hours ago to twelve ahead.
    let (x0, x1, y0, y1) = (196., 358., 46., 108.);
    let span = 16. * 3600.;
    let from = ts - 4 * 3600;
    let pts: Vec<(f32, f64)> = (0..=48)
        .map(|i| {
            let u = i as f32 / 48.;
            (x0 + (x1 - x0) * u, level(t, from + (span * u) as i64))
        })
        .collect();
    let most = pts.iter().map(|p| p.1).fold(160., f64::max) * 1.12;
    let high = |v: f64| y1 - (y1 - y0) * (v / most) as f32;
    let line: Vec<_> = pts.iter().map(|p| (p.0, high(p.1))).collect();
    let mut area = vec![(x0, y1)];
    area.extend(&line);
    area.push((x1, y1));
    c.poly_grad(&area, y0, y1, fade(tint, 0.65), fade(tint, 0.05));
    let calm = high(QUIET);
    for i in 0..18 {
        let x = x0 + i as f32 * 9.;
        c.line(x, calm, x + 4.5, calm, 1., 0x60ffffff);
    }
    c.stroke(&line, 2.4, mix(tint, 0xffffffff, 0.35), false);
    let nx = x0 + (x1 - x0) * 0.25;
    c.line(nx, y0 - 4., nx, y1, 1., 0x50ffffff);
    c.dot(nx, high(mg), 4.6, 0xffffffff);
    c.label("Today", 196., 26., 60., 12.5, 0, 0xc8ffffff);
    let room = if fresh(t, ts) { 100. } else { 128. };
    c.text(
        &format!("{today:.0} of {limit:.0} mg"),
        230.,
        26.,
        room,
        12.5,
        1,
        0xffffffff,
        2,
    );
    for h in [0, 5, 10] {
        let at = *now + Duration::hours(h);
        let f = if t.spec.twelve { "%-I %p" } else { "%H:%M" };
        let name = if h == 0 {
            "Now".to_string()
        } else {
            at.format(f).to_string()
        };
        let x = x0 + (x1 - x0) * (h + 4) as f32 / 16.;
        c.center(&name, x, 119., 44., 10.5, 0, 0xc0ffffff);
    }
}
/// Something to look at in the gallery.
pub fn sample(t: &mut Tile, now: &DateTime<Local>) {
    t.log.clear();
    let ts = now.timestamp();
    let day = now.date_naive().to_epoch_days() as i64;
    match t.kind() {
        Coffee => {
            let midnight = ts - now.num_seconds_from_midnight() as i64;
            for (hours, i) in [(8.2, 1), (13.4, 0), (15.6, 2)] {
                let at = midnight + (hours * 3600.) as i64;
                if at < ts {
                    more::note(t, at, DRINKS[i].1, DRINKS[i].0);
                }
            }
        }
        Spend => {
            t.spec.text = "$ 1800".into();
            for (back, name, v) in [
                (12, "Rent share", 420.),
                (11, "Groceries", 64.2),
                (9, "Train", 38.),
                (8, "Shoes", 89.),
                (6, "Cinema", 24.),
                (5, "Groceries", 71.5),
                (3, "Fuel", 46.),
                (2, "Concert", 58.),
                (1, "Dinner", 42.8),
                (0, "Lunch", 13.5),
            ] {
                more::note(t, ts - back * 86400 - 60, v, name);
            }
        }
        Invoice => {
            t.spec.text = "Studio North | $ | 10".into();
            t.count = 23;
            more::note(t, -1, 0., "Harbor Coffee");
            more::note(t, 1000, 640., "Logo design");
            more::note(t, 3000, 85., "Photo session");
            more::note(t, 1000, 120., "Menu layout");
        }
        Bills => {
            let d = |n| (now.date_naive() + Duration::days(n)).day();
            t.spec.text = format!(
                "Rent 900 {}, Music 9.99 {}, Phone 25 {}, Cloud 2.99 {}, Gym 32 {}",
                d(12),
                d(2),
                d(6),
                d(9),
                d(17)
            );
        }
        Habits => {
            let marks = [
                0b11_0111_1011_1110_u32,
                0b01_1101_1110_1111,
                0b10_1111_1101_1010,
            ];
            for (i, m) in marks.iter().enumerate() {
                for back in 0..14 {
                    if m >> back & 1 == 1 {
                        more::note(t, day - back, i as f64, "");
                    }
                }
            }
        }
        Focus => {
            t.count = 2;
            t.anchor = Some(ts + 1012);
            for (back, n) in [(6, 3), (5, 5), (4, 2), (3, 4), (2, 6), (1, 4), (0, 2)] {
                for _ in 0..n {
                    more::note(t, ts - back * 86400 - 60, 25., "");
                }
            }
        }
        _ => {
            let d = |n| (now.date_naive() + Duration::days(n)).format("%m-%d");
            t.spec.text = format!(
                "Anna's birthday {}, Lisbon trip {}, Anniversary {}, New Year 01-01, Exam {}",
                d(12),
                d(34),
                d(61),
                d(23)
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Spec;
    fn at(h: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 10, 14, h, 0, 0).unwrap()
    }
    #[test]
    fn money_is_read() {
        assert_eq!(entry("Lunch 12.50").unwrap(), ("Lunch".into(), 12.5));
        assert_eq!(entry("₹250 taxi home").unwrap(), ("taxi home".into(), 250.));
        assert_eq!(entry("Shoes -1,200").unwrap().1, -1200.);
        assert!(entry("Lunch").is_err() && entry("Lunch 0").is_err());
        assert_eq!(purse("₹ 30000"), ("₹".into(), 30000.));
        assert_eq!(cash("₹", 123456.), "₹1,23,456");
        assert_eq!(cash("$", 12.5), "$12.50");
        assert_eq!(cash("CHF", 9.), "CHF 9");
        assert_eq!(SORTS[sort("Dinner with Ben")].0, "Food");
        assert_eq!(SORTS[sort("bus")].0, "Travel");
        // A scarf is not a car.
        assert_eq!(SORTS[sort("scarf")].0, "Other");
    }
    #[test]
    fn bills_and_days() {
        let b = bill("Cloud storage $2.99 31").unwrap();
        assert_eq!(
            (b.name.as_str(), b.price, b.day),
            ("Cloud storage", 2.99, 31)
        );
        assert!(bill("Rent 900").is_err() && bill("Rent 900 40").is_err());
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(due(31, d(2026, 2, 10)), d(2026, 2, 28));
        assert_eq!(due(3, d(2026, 12, 10)), d(2027, 1, 3));
        assert_eq!(due(10, d(2026, 12, 10)), d(2026, 12, 10));
        let all = ahead(
            "Anna 12 May, Trip 2027-03-04, Old 2020-01-01, Leap 02-29, Ben July 1st",
            d(2026, 6, 1),
        );
        let names: Vec<_> = all.iter().map(|a| a.0.as_str()).collect();
        assert_eq!(names, ["Ben", "Leap", "Trip", "Anna"]);
        assert_eq!(all[1].1, d(2027, 2, 28));
        for odd in [
            "",
            "x",
            "Anna",
            "Anna 31 Feb",
            "a é-é",
            "12 May",
            "x 1-2-3-4",
        ] {
            assert!(big(odd).is_err(), "{odd}");
        }
    }
    #[test]
    fn invoices_add_up() {
        assert_eq!(
            item("Logo design 2 x 150").unwrap(),
            ("Logo design".into(), 2., 150.)
        );
        assert_eq!(item("Hosting 20").unwrap(), ("Hosting".into(), 1., 20.));
        assert_eq!(item("Hours 1.5×$80").unwrap(), ("Hours".into(), 1.5, 80.));
        assert!(item("x 5").is_err() || item("x 5").unwrap().0 == "x");
        assert!(item("150").is_err());
        let mut t = Tile::new(Spec::template(Invoice), false);
        let now = at(9);
        t.spec.text = "Me | € | 20".into();
        answer(&mut t, 1, "Café (North)", &now).unwrap();
        answer(&mut t, 0, "Work 3 x 100", &now).unwrap();
        assert_eq!(Paper::of(&t).total(), 360.);
        let file = pdf(&t, &now).unwrap();
        let text = String::from_utf8_lossy(&file);
        assert!(text.starts_with("%PDF") && text.contains("\\(North\\)"));
        // Every entry of the table points at its object.
        let at = text.find("xref\n0 7").unwrap();
        assert!(at > 0);
        let raw = |n: usize| &file[n..n + 7];
        for (i, l) in String::from_utf8_lossy(&file)
            .lines()
            .rev()
            .skip(4)
            .take(6)
            .enumerate()
        {
            let n: usize = l[..10].parse().unwrap();
            assert_eq!(raw(n), format!("{} 0 obj", 6 - i).as_bytes());
        }
        answer(&mut t, 1, "東京", &now).unwrap();
        assert!(pdf(&t, &now).is_err());
        let _ = std::fs::create_dir_all("target/shots");
        sample(&mut t, &now);
        std::fs::write("target/shots/invoice.pdf", pdf(&t, &now).unwrap()).unwrap();
    }
    #[test]
    fn caffeine_fades() {
        let mut t = Tile::new(Spec::template(Coffee), false);
        let now = at(9);
        sip(&mut t, 90., 150., &now);
        assert_eq!(level(&t, now.timestamp()), 95.);
        assert!((level(&t, now.timestamp() + 18_000) - 47.5).abs() < 0.01);
        sip(&mut t, 160., 26., &now);
        assert!(t.log.is_empty());
    }
    #[test]
    fn focus_takes_turns() {
        let mut t = Tile::new(Spec::template(Focus), false);
        press_focus(&mut t, 90., 80., 1000);
        assert_eq!(t.anchor, Some(1000 + 1500));
        press_focus(&mut t, 90., 80., 1100);
        assert_eq!((t.anchor, left(&t, 5000)), (None, 1400));
        press_focus(&mut t, 90., 80., 5000);
        assert!(!ended(&mut t, 6399) && ended(&mut t, 6400));
        assert_eq!((t.page, t.count, t.anchor), (1, 1, Some(6400 + 300)));
        assert!(ended(&mut t, 6700));
        assert_eq!((t.page, t.anchor), (0, None));
        // Asleep through the end: it counts, but no break runs on its own.
        press_focus(&mut t, 90., 80., 7000);
        assert!(ended(&mut t, 90_000));
        assert_eq!((t.count, t.anchor), (2, None));
    }
    #[test]
    fn habits_toggle() {
        let mut t = Tile::new(Spec::template(Habits), false);
        let now = at(9);
        let day = now.date_naive().to_epoch_days() as i64;
        tick_habit(&mut t, 20., 60., &now);
        assert!(done(&t, day, 0) && streak(&t, day, 0) == 1);
        tick_habit(&mut t, 165., 60., &now);
        assert!(!done(&t, day, 0));
    }
}
