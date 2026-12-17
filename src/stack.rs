//! Stacks: widgets that share one spot. The wheel turns them, and only the one on top is
//! painted, so a stack costs no more than a single widget.
use crate::{draw::*, link, model::*, native::*, widgets, App, Slide};
use chrono::Local;
use windows_sys::Win32::Foundation::*;

/// The most widgets one stack holds.
pub const MOST: usize = 10;
/// How long a turn takes.
pub const TURN: f32 = 380.;

impl Layout {
    /// Everything in the same stack, in order. A widget on its own is its only member.
    pub fn mates(&self, i: usize) -> Vec<usize> {
        match self.tiles.get(i) {
            Some(t) if t.stack != 0 => (0..self.tiles.len())
                .filter(|j| self.tiles[*j].stack == t.stack)
                .collect(),
            _ => vec![i],
        }
    }
    /// Make every stack sound again after widgets came, went or changed.
    pub fn tidy(&mut self) {
        let mut seen = vec![];
        for i in 0..self.tiles.len() {
            let id = self.tiles[i].stack;
            if id == 0 || seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let all = self.mates(i);
            let top = all.iter().copied().find(|j| !self.tiles[*j].under);
            let top = top.unwrap_or(i);
            let (shape, panel, size) = {
                let t = &self.tiles[top];
                (t.spec.shape(), t.panel, t.spec.size)
            };
            for (n, j) in all.into_iter().enumerate() {
                let t = &mut self.tiles[j];
                if t.spec.shape() != shape || t.panel != panel || n >= MOST && j != top {
                    // It no longer fits and finds a place of its own.
                    t.stack = 0;
                    t.pos = None;
                } else {
                    t.spec.size = size;
                    t.under = j != top;
                }
            }
        }
        for i in 0..self.tiles.len() {
            let all = self.mates(i);
            let t = &mut self.tiles[i];
            if all.len() == 1 {
                t.stack = 0;
                t.under = false;
            }
            let at = all.iter().position(|j| *j == i).unwrap_or(0);
            t.deck = (at as u8, all.len() as u8);
        }
    }
    /// One widget for each spot. A stack keeps its place whichever of its widgets shows.
    pub fn shown(&self) -> Vec<usize> {
        let mut out = vec![];
        for (i, t) in self.tiles.iter().enumerate() {
            if t.stack == 0 {
                out.push(i);
            } else if self.tiles[..i].iter().all(|o| o.stack != t.stack) {
                let all = self.mates(i);
                out.push(all.into_iter().find(|j| !self.tiles[*j].under).unwrap_or(i));
            }
        }
        out
    }
    pub fn fits(&self, a: usize, b: usize) -> bool {
        let (Some(x), Some(y)) = (self.tiles.get(a), self.tiles.get(b)) else {
            return false;
        };
        a != b
            && x.spec.shape() == y.spec.shape()
            && (x.stack == 0 || x.stack != y.stack)
            && self.mates(a).len() + self.mates(b).len() <= MOST
    }
    /// Put `a`, with all that is stacked on it, on top of `b`.
    pub fn stack(&mut self, a: usize, b: usize) -> bool {
        if !self.fits(a, b) {
            return false;
        }
        let id = match self.tiles[b].stack {
            0 => self.tiles.iter().map(|t| t.stack).max().unwrap_or(0) + 1,
            id => id,
        };
        let (pos, panel, size) = {
            let t = &self.tiles[b];
            (t.pos, t.panel, t.spec.size)
        };
        for j in self.mates(b) {
            self.tiles[j].stack = id;
            self.tiles[j].under = true;
        }
        for j in self.mates(a) {
            let t = &mut self.tiles[j];
            t.stack = id;
            t.under = j != a;
            (t.pos, t.panel, t.spec.size) = (pos, panel, size);
        }
        self.tidy();
        true
    }
    /// Bring `to` to the top.
    pub fn bring(&mut self, to: usize) -> bool {
        let all = self.mates(to);
        let Some(top) = all.iter().copied().find(|j| !self.tiles[*j].under) else {
            return false;
        };
        if top == to {
            return false;
        }
        let pos = self.tiles[top].pos;
        self.tiles[top].under = true;
        self.tiles[to].under = false;
        self.tiles[to].pos = pos;
        true
    }
    /// Take one widget out, or with `all` every one.
    pub fn unstack(&mut self, i: usize, all: bool) {
        let mates = self.mates(i);
        for j in if all { mates } else { vec![i] } {
            let t = &mut self.tiles[j];
            // Whatever was on top stays where it is.
            if !all || t.under {
                t.pos = None;
            }
            t.stack = 0;
            t.under = false;
        }
        self.tidy();
    }
    pub fn keep_together(&mut self, i: usize) {
        let pos = self.tiles[i].pos;
        for j in self.mates(i) {
            self.tiles[j].pos = pos;
        }
    }
}
/// The little column of dots beside the cards of a stack, brighter while it turns.
pub fn dots(c: &Canvas, t: &Tile, w: f32, age: f32) {
    let (at, n) = (t.deck.0 as f32, t.deck.1 as usize);
    if n < 2 {
        return;
    }
    let fresh = if t.roll != 0. {
        1. - smooth(500., widgets::SETTLE as f32, age)
    } else {
        0.
    };
    let gap = 8.;
    // Tall cards have their scroll bar at this edge, so the dots sit beside the head.
    let mid = if crate::social::scrolls(t) { 34. } else { 90. };
    let top = (mid - (n - 1) as f32 * gap / 2.).max(14.);
    let x = w - 7.5;
    let a = 0.5 + 0.5 * fresh;
    let len = (n - 1) as f32 * gap + 9.;
    c.rect(
        x - 4.5,
        top - 4.5,
        9.,
        len,
        4.5,
        fade(0xff000000, 0.14 + 0.16 * fresh),
    );
    for i in 0..n {
        c.dot(x, top + i as f32 * gap, 1.7, fade(0xfffffffe, 0.5 * a));
    }
    // The bright dot glides to its new place.
    let k = if t.roll != 0. {
        ease_out(age / TURN)
    } else {
        1.
    };
    let mut from = at - t.roll.signum();
    if from < 0. || from > (n - 1) as f32 {
        from = at;
    }
    let y = top + (from + (at - from) * k) * gap;
    c.dot(x, y, 2.6, fade(0xfffffffe, 0.75 + 0.25 * fresh));
}
impl App {
    /// The wheel over a widget. Touchpads send many small steps, which add up to one turn.
    pub(crate) unsafe fn spin(&mut self, i: usize, delta: i32) {
        let ms = crate::clock_ms();
        if self.layout.tiles[i].deck.1 < 2 || self.drag.is_some() {
            return;
        }
        if ms - self.wheeled.0 > 400 || (self.wheeled.1 > 0) != (delta > 0) {
            self.wheeled.1 = 0;
        }
        self.wheeled.0 = ms;
        self.wheeled.1 += delta;
        if self.wheeled.1.abs() < 120 || ms - self.wheeled.2 < 170 {
            self.wheeled.1 = self.wheeled.1.clamp(-120, 120);
            return;
        }
        let down = self.wheeled.1 < 0;
        self.wheeled = (ms, 0, ms);
        let all = self.layout.mates(i);
        let at = all.iter().position(|j| *j == i).unwrap_or(0);
        let n = all.len();
        let to = if down { at + 1 } else { at + n - 1 } % n;
        self.turn(all[to], if down { 1. } else { -1. });
    }
    /// Slide another widget of the stack into view.
    pub(crate) unsafe fn turn(&mut self, to: usize, way: f32) {
        let all = self.layout.mates(to);
        let Some(i) = all.into_iter().find(|j| !self.layout.tiles[*j].under) else {
            return;
        };
        if i == to {
            return;
        }
        if self.popup.is_some() {
            self.close_popup(true);
        }
        let now = Local::now();
        let t = &mut self.layout.tiles[i];
        let scale = if self.windows[i].is_null() {
            self.scale
        } else {
            self.scale * t.spec.scale()
        };
        Self::prime(t);
        t.was = Snap::default();
        let old = std::rc::Rc::new(widgets::card(t, scale, &now));
        self.layout.bring(to);
        let t = &mut self.layout.tiles[to];
        t.was = Snap(Some(old));
        t.roll = way;
        t.transition = now.timestamp_millis();
        t.born = 0;
        self.windows.swap(i, to);
        self.visible.swap(i, to);
        self.keys[i] = None;
        self.keys[to] = None;
        if let Some(mut s) = self.glass.sprites.remove(&i) {
            s.card = None;
            self.glass.sprites.insert(to, s);
        }
        if self.phover == Some(crate::gallery::Action::Use(i)) {
            self.phover = Some(crate::gallery::Action::Use(to));
        }
        self.persist();
        self.tick();
        self.frame_pane();
    }
    /// The widget that the dragged one would stack with if it were dropped now.
    pub(crate) unsafe fn aim(&self, index: usize) -> Option<usize> {
        let a = rect(self.windows[index]);
        let area = |r: &RECT| (r.right - r.left).max(0) as i64 * (r.bottom - r.top).max(0) as i64;
        (0..self.windows.len())
            .filter(|i| !self.windows[*i].is_null() && self.layout.fits(index, *i))
            .map(|i| {
                let b = rect(self.windows[i]);
                let both = RECT {
                    left: a.left.max(b.left),
                    top: a.top.max(b.top),
                    right: a.right.min(b.right),
                    bottom: a.bottom.min(b.bottom),
                };
                let shared = if both.right > both.left {
                    area(&both)
                } else {
                    0
                };
                (i, shared * 100 / area(&a).min(area(&b)).max(1))
            })
            .filter(|(_, part)| *part > 45)
            .max_by_key(|(_, part)| *part)
            .map(|(i, _)| i)
    }
    /// A stack shows what matters by itself: a meeting that starts in five minutes or a
    /// timer that just ended.
    pub(crate) unsafe fn suggest(&mut self, now: i64, rang: Option<usize>) {
        let start = link::soon(now, 300);
        if start.is_none() && rang.is_none() || self.drag.is_some() || self.popup.is_some() {
            return;
        }
        let want = if let Some(i) = rang {
            Some(i)
        } else if start > Some(self.nudged) {
            self.nudged = start.unwrap();
            let mut all = self.layout.tiles.iter();
            all.position(|t| t.under && t.kind() == Kind::Meeting)
        } else {
            None
        };
        let Some(i) = want.filter(|i| self.layout.tiles[*i].under) else {
            return;
        };
        let top = self.layout.mates(i);
        let top = top.into_iter().find(|j| !self.layout.tiles[*j].under);
        if top.is_some_and(|j| self.visible[j] || self.slide == Slide::Open) {
            self.turn(i, 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;
    fn layout(kinds: &[Kind]) -> Layout {
        let mut l = Layout::default();
        for (i, k) in kinds.iter().enumerate() {
            let mut t = Tile::new(Spec::template(*k), false);
            t.pos = Some((i as i32 * 200, 0));
            l.tiles.push(t);
        }
        l
    }
    #[test]
    fn stacking_turning_and_taking_out() {
        let mut l = layout(&[Clock, Moon, Weather, Battery]);
        assert!(!l.stack(0, 2), "a wide card does not fit on a small one");
        let tall = layout(&[Mail, Weather, Agenda]);
        assert!(!tall.fits(0, 1) && tall.fits(0, 2));
        assert!(l.stack(1, 0) && l.stack(3, 0));
        assert_eq!(l.mates(0), [0, 1, 3]);
        assert_eq!(l.shown(), [3, 2]);
        assert_eq!(l.tiles[3].pos, Some((0, 0)));
        assert_eq!(l.tiles[1].deck, (1, 3));
        assert!(l.bring(1) && !l.bring(1));
        assert_eq!(l.shown(), [1, 2]);
        // A restart keeps the stack.
        let text = serde_json::to_string(&l).unwrap();
        let mut l: Layout = serde_json::from_str(&text).unwrap();
        l.tidy();
        assert_eq!((l.shown(), l.tiles[1].deck.1), (vec![1, 2], 3));
        // Removing the one on top shows the next, and a pair that loses one is no stack.
        l.tiles.remove(1);
        l.tidy();
        assert_eq!(l.shown().len(), 2);
        l.unstack(0, false);
        assert_eq!(l.shown().len(), 3);
        assert!(l.tiles.iter().all(|t| t.stack == 0 && !t.under));
    }
    #[test]
    fn stacks_join_and_stay_small() {
        let mut l = layout(&[Clock; 14]);
        for i in 1..9 {
            assert!(l.stack(i, 0));
        }
        assert!(l.stack(10, 9) && l.stack(11, 9));
        assert!(!l.stack(9, 0), "twelve are too many");
        assert!(l.stack(12, 0) && !l.stack(13, 0));
        assert_eq!(l.shown().len(), 3);
        l.unstack(0, true);
        assert_eq!(l.shown().len(), 12);
        // Two marked as on top, as a damaged file might say.
        l.tiles[0].stack = 7;
        l.tiles[1].stack = 7;
        l.tidy();
        assert!(l.tiles[0].under != l.tiles[1].under);
    }
}
