//! The to-do card. A finished task is ticked, struck through, then leaves.
use crate::{draw::*, model::*};
use chrono::{DateTime, Local, Timelike};

pub const MOST: usize = 12;
/// Tasks in one column. A rectangle has two.
const DOWN: usize = 4;
const NEXT: f32 = 186.;
fn rows(t: &Tile) -> usize {
    DOWN * t.spec.span()
}
/// The button for a new task.
pub fn plus(t: &Tile) -> (f32, f32) {
    (t.spec.wide() - 26., 27.)
}
const TOP: f32 = 44.;
const ROW: f32 = 30.5;
/// Milliseconds from the click until the task is gone, and until then it can be undone.
const FADE: f32 = 800.;
const FOLD: f32 = 1100.;
const GONE: i64 = 1450;

pub fn list(t: &Tile) -> Vec<&str> {
    t.spec.text.split('|').filter(|s| !s.is_empty()).collect()
}
/// The first task on show, and how many are.
fn window(t: &Tile) -> (usize, usize) {
    let n = list(t).len();
    let rows = rows(t);
    if n <= rows {
        return (0, n);
    }
    let first = (t.page as usize).min(n - 1) / (rows - 1) * (rows - 1);
    (first, (n - first).min(rows - 1))
}
/// Where a new task would be written.
pub fn slot(t: &Tile) -> (f32, f32) {
    let i = window(t).1.min(rows(t) - 1);
    (
        12. + NEXT * (i / DOWN) as f32,
        TOP + ROW * (i % DOWN) as f32,
    )
}
pub fn add(t: &mut Tile, text: &str) -> Result<(), String> {
    let text: String = text
        .chars()
        .map(|c| if c == '|' || c.is_control() { ' ' } else { c })
        .take(60)
        .collect();
    let text = text.trim();
    if text.is_empty() {
        return Ok(());
    }
    let n = list(t).len();
    if n >= MOST {
        return Err("Finish something first. This list is full.".into());
    }
    let all = list(t).into_iter().chain([text]).collect::<Vec<_>>();
    t.spec.text = all.join("|");
    t.checks &= !(1 << n);
    t.leave[n] = 0;
    t.page = if n >= rows(t) { n as u8 } else { 0 };
    Ok(())
}
pub fn click(t: &mut Tile, x: f32, y: f32, ms: i64) {
    let (first, shown) = window(t);
    let n = list(t).len();
    let row = ((y - TOP) / ROW).floor();
    if !(0.0..DOWN as f32).contains(&row) {
        return;
    }
    let rows = rows(t);
    let side = rows > DOWN && x >= NEXT;
    let row = row as usize + DOWN * side as usize;
    if n > rows && row == rows - 1 {
        let next = first + rows - 1;
        t.page = if next >= n { 0 } else { next as u8 };
    } else if row < shown {
        let i = first + row;
        if t.leave[i] == 0 {
            t.checks |= 1 << i;
            t.leave[i] = ms;
        } else if ((ms - t.leave[i]) as f32) < FADE {
            t.checks &= !(1 << i);
            t.leave[i] = 0;
        }
    }
}
/// Remove tasks that have finished leaving. `true` when the list changed.
pub fn sweep(t: &mut Tile, ms: i64) -> bool {
    let n = list(t).len();
    let mut keep = vec![];
    let mut checks = 0;
    let mut leave = [0; MOST];
    for i in 0..n.min(MOST) {
        let on = t.checks & (1 << i) != 0;
        if on && t.leave[i] == 0 {
            // Ticked in an earlier session.
            t.leave[i] = ms;
        }
        if on && ms - t.leave[i] >= GONE {
            continue;
        }
        if on {
            checks |= 1 << keep.len();
        }
        leave[keep.len()] = t.leave[i];
        keep.push(list(t)[i].to_string());
    }
    let changed = keep.len() != n;
    if changed {
        t.spec.text = keep.join("|");
        t.checks = checks;
        t.page = (t.page as usize).min(keep.len().saturating_sub(1)) as u8;
    }
    if changed {
        t.leave = leave;
    }
    changed
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>, dark: bool) {
    let s = &t.spec;
    let ms = now.timestamp_millis();
    let color = s.accent(if dark { 0xffb7a1ff } else { 0xff7350e6 });
    let (top, base, ink, soft, rule) = if dark {
        (0xff2b2f3c, 0xff1f222c, 0xfff3f5fb, 0xff8c95a8, 0x18ffffff)
    } else {
        (0xffffffff, 0xfff7f6fc, 0xff1c2029, 0xff9aa1ad, 0x12000020)
    };
    c.blend(0., 0., c.card, 180., 0., 90., &[(0., top), (1., base)]);
    crate::more::glaze(c, 180., color, if dark { 0.2 } else { 0.15 });
    let list = list(t);
    let left = (0..list.len()).filter(|i| t.checks & (1 << i) == 0).count();
    let room = c.card - 88.;
    c.label(&s.title, 16., 27., room, 19., 1, color);
    if left > 0 {
        let w = c.measure(&s.title, 19., 1).min(room - 2.);
        c.label(&left.to_string(), 23. + w, 28., 26., 13., 1, soft);
    }
    let (x, y) = plus(t);
    c.dot(x, y, 12.5, color);
    let on = if dark { 0xff1f222c } else { 0xffffffff };
    c.line(x - 5., y, x + 5., y, 1.9, on);
    c.line(x, y - 5., x, y + 5., 1.9, on);
    if list.is_empty() {
        let st = c.save((c.card - 180.) / 2., 0., 1.);
        let k = (ms - t.transition) as f32 / 500.;
        let r = 19. * ease_out(k);
        c.dot(90., 92., r, fade(color, 0.16));
        c.stroke(&[(81.5, 92.5), (87.5, 98.5), (99., 86.)], 2.8, color, true);
        c.center("All done", 90., 128., 160., 15., 1, ink);
        c.center("Press + to add a task", 90., 147., 160., 12., 0, soft);
        return c.restore(st);
    }
    let (first, shown) = window(t);
    let rows = rows(t);
    let mut y = TOP;
    let mut st = c.save(0., 0., 1.);
    if shown.max(1) > DOWN {
        c.line(188., TOP + 8., 188., 162., 0.8, rule);
    } else if rows > DOWN {
        // The free half of a rectangle holds the date and what is left of it.
        let (x, w) = (200., 164.);
        let light = mix(color, 0xffffffff, 0.24);
        let deep = mix(color, 0xff1b1040, 0.3);
        c.shadow(x, 52., w, 112., 20., 12., 0.16);
        c.blend(x, 52., w, 112., 20., 60., &[(0., light), (1., deep)]);
        let part = now.num_seconds_from_midnight() as f32 / 86400.;
        c.arc(x + 124., 92., 21., 0., 360., 5., 0x34ffffff);
        c.arc(x + 124., 92., 21., -90., 360. * part, 5., 0xffffffff);
        c.label(
            &now.format("%A").to_string(),
            x + 16.,
            71.,
            90.,
            12.5,
            1,
            0xe0ffffff,
        );
        c.label(
            &now.format("%-d").to_string(),
            x + 14.,
            102.,
            80.,
            42.,
            1,
            0xffffffff,
        );
        let hours = 24 - now.hour();
        let text = match left {
            0 => "Nothing left to do".into(),
            n => format!("{n} to do in {hours} h"),
        };
        c.label(&text, x + 16., 145., w - 30., 12.5, 1, 0xffffffff);
    }
    for (i, line) in list.iter().enumerate().skip(first).take(shown) {
        if i == first + DOWN {
            c.restore(st);
            st = c.save(NEXT, 0., 1.);
            y = TOP;
        }
        let done = t.checks & (1 << i) != 0;
        let age = if !done {
            -1.
        } else if t.leave[i] == 0 {
            400.
        } else {
            (ms - t.leave[i]) as f32
        };
        let out = smooth(FADE, FOLD, age);
        let high = ROW * (1. - smooth(FOLD - 130., GONE as f32, age));
        let o = 1. - out;
        let mid = y + ROW / 2.;
        let shift = 14. * out * out;
        let fill = ease_out(age / 240.);
        if o > 0. {
            c.arc(
                26. + shift,
                mid,
                8.2,
                0.,
                360.,
                1.6,
                fade(if done { color } else { fade(ink, 0.25) }, o),
            );
            if done {
                c.dot(26. + shift, mid, 8.6 * fill, fade(color, o));
                // The tick is drawn, not stamped.
                let k = smooth(60., 300., age);
                let (a, b, d) = ((22.2, mid + 0.4), (24.9, mid + 3.1), (30., mid - 2.9));
                let go = |p: (f32, f32), q: (f32, f32), k: f32| {
                    (p.0 + (q.0 - p.0) * k, p.1 + (q.1 - p.1) * k)
                };
                let mut pts = vec![a, go(a, b, (k * 2.5).min(1.))];
                if k > 0.4 {
                    pts.push(go(b, d, (k - 0.4) / 0.6));
                }
                for p in &mut pts {
                    p.0 += shift;
                }
                if k > 0. {
                    c.stroke(&pts, 1.9, fade(on, o), false);
                }
            }
            let cut = smooth(140., 560., age);
            c.label(
                line,
                43. + shift,
                mid - 0.5,
                126.,
                13.5,
                0,
                fade(mix(ink, soft, cut), o),
            );
            if cut > 0. {
                let w = c.measure(line, 13.5, 0).min(124.);
                c.line(
                    43. + shift,
                    mid + 0.5,
                    43. + shift + w * cut,
                    mid + 0.5,
                    1.3,
                    fade(color, o),
                );
            }
        }
        y += high;
        if i + 1 < first + shown && i + 1 != first + DOWN || list.len() > rows {
            c.line(43., y - 0.2, 166., y - 0.2, 0.8, rule);
        }
    }
    if list.len() > rows {
        let rest = list.len() - shown;
        c.label(
            &format!("{rest} more"),
            43.,
            y + ROW / 2. - 0.5,
            100.,
            12.5,
            1,
            color,
        );
        c.icon("\u{E76C}", 158., y + ROW / 2., 9., color);
    }
    c.restore(st);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finished_tasks_leave() {
        let mut t = Tile::new(Spec::template(Kind::Reminders), false);
        add(&mut t, " Call | home ").unwrap();
        assert_eq!(list(&t).len(), 4);
        assert_eq!(list(&t)[3], "Call   home");
        click(&mut t, 50., TOP + 1., 1000);
        assert!(!sweep(&mut t, 1200));
        assert_eq!(t.checks, 1);
        // A second click before it leaves takes it back.
        click(&mut t, 50., TOP + 1., 1300);
        assert_eq!(t.checks, 0);
        click(&mut t, 50., TOP + 1., 2000);
        click(&mut t, 50., TOP + ROW * 2. + 1., 2600);
        assert!(sweep(&mut t, 2000 + GONE));
        assert_eq!(list(&t)[0], "Read 10 pages");
        assert_eq!((t.checks, t.leave[1]), (2, 2600));
        assert!(sweep(&mut t, 2600 + GONE));
        assert_eq!(t.spec.text, "Read 10 pages|Call   home");
        for i in 0..MOST - 2 {
            add(&mut t, &format!("task {i}")).unwrap();
        }
        assert!(add(&mut t, "one too many").is_err());
        assert!(t.spec.clone().validate().is_ok());
    }
}
