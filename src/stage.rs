//! Cards live on a stage: a painted background with cached sprites above it.
//! Only a sprite whose content changed is repainted. Moving one costs a blend.
use crate::{draw::*, widgets};
use std::collections::HashMap;

/// Room around a card for its shadow, in logical units.
pub const MARGIN: f32 = 22.;
#[derive(Default)]
pub struct Sprite {
    pub under: Option<(u64, Canvas)>,
    pub card: Option<(i64, Canvas)>,
    pub lift: f32,
}
#[derive(Default)]
pub struct Stage {
    pub base: Option<Canvas>,
    pub out: Option<Canvas>,
    pub sprites: HashMap<usize, Sprite>,
    pub entered: i64,
    pub scroll: f32,
    pub goal: f32,
    pub last: i64,
}
impl Stage {
    /// Start over with an entrance, from the top.
    pub fn enter(&mut self, ms: i64) {
        self.sprites.clear();
        self.entered = ms;
        self.scroll = 0.;
        self.goal = 0.;
        self.base = None;
    }
    /// Release every surface while the window is hidden.
    pub fn rest(&mut self) {
        *self = Self::default();
    }
    /// Advance the scroll position. Returns seconds since the last frame.
    pub fn advance(&mut self, ms: i64, max: f32) -> f32 {
        let dt = ((ms - self.last).clamp(1, 60)) as f32 / 1000.;
        self.last = ms;
        self.goal = self.goal.clamp(0., max.max(0.));
        let gap = self.goal - self.scroll;
        if gap.abs() < 0.4 {
            self.scroll = self.goal;
        } else {
            self.scroll += gap * (1. - (-dt * 15.).exp());
        }
        dt
    }
    pub fn moving(&self, ms: i64, count: usize) -> bool {
        self.scroll != self.goal || ms - self.entered < 420 + 26 * count.min(16) as i64
    }
    /// Opacity and downward offset of the n-th card during the entrance.
    pub fn entrance(&self, ms: i64, n: usize) -> (f32, f32) {
        let t = (ms - self.entered - 26 * n.min(16) as i64) as f32 / 400.;
        let e = ease_out(t);
        (e, (1. - e) * 30.)
    }
}
impl Sprite {
    /// Ease the hover lift. Returns true while it is still changing.
    pub fn hover(&mut self, on: bool, dt: f32) -> bool {
        let goal = if on { 1. } else { 0. };
        let gap: f32 = goal - self.lift;
        if gap.abs() < 0.02 {
            let changed = self.lift != goal;
            self.lift = goal;
            return changed;
        }
        self.lift += gap * (1. - (-dt * 18.).exp());
        true
    }
    pub fn draw(&self, out: &Canvas, x: f32, y: f32, s: f32, opacity: f32) {
        let px = |v: f32| (v * s).round() as i32;
        if let Some((_, under)) = &self.under {
            out.over(under, px(x - MARGIN), px(y - MARGIN), opacity);
        }
        if let Some((_, card)) = &self.card {
            out.over(card, px(x), px(y - 5. * self.lift), opacity);
        }
    }
}
/// The soft shadow that grounds a card, with `extra` room beneath for a caption.
pub fn shadow(w: f32, high: f32, extra: f32, s: f32, strength: f32) -> Canvas {
    let c = Canvas::new(
        ((w + MARGIN * 2.) * s).round() as i32,
        ((high + extra + MARGIN * 2.) * s).round() as i32,
        s,
    );
    c.shadow(
        MARGIN,
        MARGIN + 6.,
        w,
        high,
        widgets::R,
        16.,
        0.2 * strength,
    );
    c.shadow(
        MARGIN,
        MARGIN + 1.5,
        w,
        high,
        widgets::R,
        4.,
        0.13 * strength,
    );
    c
}
