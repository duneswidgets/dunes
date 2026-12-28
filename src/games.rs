//! Original small puzzles. Slides and lights start from solved boards using legal moves.
use crate::{
    draw::*,
    model::{
        Kind::{self, *},
        Tile,
    },
};
use serde::{Deserialize, Serialize};
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    cells: [u8; 16],
    open: u16,
    flipped: u16,
    moves: u32,
    seed: u32,
    started: bool,
    peek: bool,
    /// 0 slides on 3 by 3, 1 on 4 by 4, 2 swaps any two pieces.
    mode: u8,
    #[serde(skip)]
    slide_from: Option<(usize, usize)>,
}
fn rand(seed: &mut u32) -> usize {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as usize
}
fn near(a: usize, b: usize, n: usize) -> bool {
    (a / n).abs_diff(b / n) + (a % n).abs_diff(b % n) == 1
}
impl Board {
    pub fn restart(&mut self, k: Kind, seed: u32) {
        *self = Self {
            started: true,
            seed,
            mode: self.mode,
            ..Default::default()
        };
        match k {
            Picture => {
                let n = self.pieces();
                for (i, cell) in self.cells.iter_mut().enumerate().take(n) {
                    *cell = i as u8
                }
                if self.mode == 2 {
                    for i in (1..n).rev() {
                        let j = rand(&mut self.seed) % (i + 1);
                        self.cells.swap(i, j);
                    }
                    if self.won(k) {
                        self.cells.swap(0, 4);
                    }
                    return;
                }
                for _ in 0..n * 40 {
                    let at = rand(&mut self.seed) % n;
                    self.slide(at);
                }
                if self.won(k) {
                    self.slide(n - 2);
                }
            }
            Pairs => {
                for (i, cell) in self.cells.iter_mut().enumerate().take(16) {
                    *cell = (i / 2) as u8
                }
                for i in (1..16).rev() {
                    let j = rand(&mut self.seed) % (i + 1);
                    self.cells.swap(i, j);
                }
            }
            Lights => {
                for _ in 0..11 {
                    let n = rand(&mut self.seed) % 16;
                    self.flip(n);
                }
                if self.won(k) {
                    self.flip(5);
                }
            }
            Dice => {
                // The second one only shows on a rectangle.
                for i in 0..2 {
                    self.cells[i] = 1 + (rand(&mut self.seed) % 6) as u8;
                }
            }
            _ => (),
        }
    }
    fn side(&self) -> usize {
        if self.mode == 1 {
            4
        } else {
            3
        }
    }
    fn pieces(&self) -> usize {
        self.side() * self.side()
    }
    /// Follow the game chosen in Appearance.
    pub fn mode(&mut self, k: Kind, mode: u8) {
        if k == Picture && self.mode != mode {
            self.mode = mode;
            self.started = false;
        }
    }
    fn flip(&mut self, n: usize) {
        for i in 0..16 {
            if i == n || near(i, n, 4) {
                self.open ^= 1 << i
            }
        }
    }
    fn slide(&mut self, at: usize) -> bool {
        let (side, n) = (self.side(), self.pieces());
        let blank = self.cells[..n].iter().position(|v| *v as usize == n - 1);
        if let Some(blank) = blank.filter(|b| near(at, *b, side)) {
            self.cells.swap(at, blank);
            return true;
        }
        false
    }
    fn won(&self, k: Kind) -> bool {
        match k {
            Picture => self.cells[..self.pieces()]
                .iter()
                .enumerate()
                .all(|(i, v)| *v as usize == i),
            Pairs => self.open == u16::MAX,
            Lights => self.open == 0,
            _ => false,
        }
    }
    pub fn click(&mut self, k: Kind, x: f32, y: f32, seed: u32) {
        self.slide_from = None;
        if k == Picture && y < 34. && (105.0..140.).contains(&x) {
            self.peek = !self.peek;
            return;
        }
        if self.peek {
            if x >= 140. && y < 34. {
                self.peek = false
            }
            return;
        }
        if y < 34. && x < 140. && k != Dice {
            return;
        }
        if !self.started || y < 34. || self.won(k) || k == Dice {
            self.restart(k, seed);
            return;
        }
        let dim = if k == Picture { self.side() } else { 4 };
        if !(24.0..156.).contains(&x) || !(34.0..166.).contains(&y) {
            return;
        }
        let n = ((y - 34.) * dim as f32 / 132.) as usize * dim
            + ((x - 24.) * dim as f32 / 132.) as usize;
        match k {
            Picture if self.mode == 2 => {
                let bit = 1u16 << n;
                if self.flipped == 0 || self.flipped == bit {
                    self.flipped ^= bit;
                    return;
                }
                let other = self.flipped.trailing_zeros() as usize;
                self.cells.swap(n, other);
                self.flipped = 0;
                self.slide_from = Some((n, other));
            }
            Picture => {
                let last = self.pieces() as u8 - 1;
                let blank = self.cells.iter().position(|v| *v == last).unwrap_or(n);
                if !self.slide(n) {
                    return;
                }
                self.slide_from = Some((n, blank));
            }
            Lights => self.flip(n),
            Pairs => {
                if self.flipped.count_ones() >= 2 {
                    self.flipped = 0;
                }
                let bit = 1u16 << n;
                if (self.open | self.flipped) & bit != 0 {
                    return;
                }
                if self.flipped != 0
                    && self.cells[self.flipped.trailing_zeros() as usize] == self.cells[n]
                {
                    self.open |= self.flipped | bit;
                    self.flipped = 0;
                } else {
                    self.flipped |= bit;
                }
            }
            _ => return,
        }
        self.moves = self.moves.saturating_add(1)
    }
}
/// The button that deals a new game.
pub fn next(x: f32, y: f32) -> bool {
    x >= 140. && y < 34.
}
type Art = Option<(u8, String, Canvas)>;
thread_local! { static ART: std::cell::RefCell<Art> = const { std::cell::RefCell::new(None) }; }
/// Release the painted picture.
pub fn relax() {
    ART.with_borrow_mut(|a| *a = None);
}
/// The picture behind the puzzle, painted once.
fn art(c: &Canvas, t: &Tile, f: impl FnOnce(&Canvas, &Canvas)) {
    let style = t.spec.style;
    ART.with_borrow_mut(|slot| {
        if slot
            .as_ref()
            .is_none_or(|(s, file, _)| *s != style || style == 7 && *file != t.file)
        {
            let photo = (style == 7 && !t.file.is_empty())
                .then(|| Canvas::from_file(&t.file, 330))
                .flatten();
            let img = photo.unwrap_or_else(|| scene(style));
            *slot = Some((style, t.file.clone(), img));
        }
        f(c, &slot.as_ref().unwrap().2)
    })
}
fn scene(style: u8) -> Canvas {
    use crate::{live, model::*, sky::Sky};
    use chrono::{Local, TimeZone};
    let mut img = Canvas::new(330, 330, 330. / 180.);
    let mut s = Sky::at(1065., 360., 1110.);
    s.cloud = 0.25;
    s.secs = 60.;
    let pose = |k: Kind| {
        let mut t = Tile::new(Spec::template(k), false);
        t.spec.motion = Motion::Still;
        t
    };
    let noon = Local
        .with_ymd_and_hms(2026, 6, 21, 12, 0, 0)
        .earliest()
        .unwrap_or_else(Local::now);
    match style {
        1 => {
            let st = img.save(-150., 0., 1.);
            crate::sky::alpine(&img, 380., 180., &s);
            img.restore(st);
        }
        2 => live::paint(&mut img, &pose(Aurora), &noon),
        3 => live::paint(&mut img, &pose(Aquarium), &noon),
        4 => crate::orbit::portrait(&img),
        5 => city(&img),
        6 => {
            s.wind = 18.;
            live::farm(
                &img,
                180.,
                &s,
                &[(36., 134., 46.), (84., 138., 60.)],
                (138., 156., 92.),
            )
        }
        _ => crate::widgets::sunset(&img),
    }
    img
}
/// A skyline across the water at night.
fn city(c: &Canvas) {
    use crate::sky::{self, hash};
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        90.,
        &[
            (0., 0xff0c1036),
            (0.45, 0xff3c2a6e),
            (0.68, 0xffe0717a),
            (1., 0xff1a1440),
        ],
    );
    sky::stars(c, 180., 90., 0.9, 40.);
    sky::moon(c, 138., 36., 13., 0.42, 1.);
    for layer in 0..2 {
        let far = layer == 0;
        let col = if far { 0xff4a3773 } else { 0xff171433 };
        let mut x = -4.;
        let mut i = 100 * layer + 500;
        while x < 184. {
            let w = 11. + 13. * hash(i);
            let h = if far {
                34. + 52. * hash(i + 40)
            } else {
                20. + 62. * hash(i + 40)
            };
            c.rect(x, 124. - h, w - 1., h + 2., 1., col);
            if hash(i + 70) > 0.66 {
                c.line(x + w / 2., 124. - h - 9., x + w / 2., 124. - h, 1., col);
                c.dot(x + w / 2., 124. - h - 9., 1.2, 0xffff6a6a);
            }
            if !far {
                for r in 0..((h - 6.) / 6.) as u32 {
                    for k in 0..((w - 4.) / 4.5) as u32 {
                        if hash(i * 97 + r * 13 + k * 7) > 0.48 {
                            let warm = if hash(r + k * 5 + i) > 0.3 {
                                0xffffd68a
                            } else {
                                0xff9ad4ff
                            };
                            c.rect(
                                x + 2.5 + k as f32 * 4.5,
                                124. - h + 5. + r as f32 * 6.,
                                2.2,
                                3.,
                                0.4,
                                warm,
                            );
                        }
                    }
                }
            }
            x += w;
            i += 1;
        }
    }
    c.blend(
        -1.,
        124.,
        182.,
        58.,
        0.,
        90.,
        &[(0., 0xff5a3a72), (1., 0xff100c2c)],
    );
    for i in 0..60 {
        let y = 127. + 48. * hash(i + 900);
        let w = 4. + 16. * hash(i + 930);
        let col = [0xffffd68a, 0xff9ad4ff, 0xffff9a8c][i as usize % 3];
        c.rect(
            180. * hash(i + 960) - w / 2.,
            y,
            w,
            1.1,
            0.5,
            fade(col, 0.4),
        );
    }
}
fn die(c: &mut Canvas, t: &Tile, face: u8, accent: u32, ms: i64) {
    let rolling = (0..420).contains(&ms) && t.spec.motion != crate::model::Motion::Still;
    let hop = if rolling {
        (ms as f32 / 420. * std::f32::consts::PI).sin()
    } else {
        0.
    };
    c.ellipse(90., 146., 44. - 14. * hop, 6. - 2. * hop, 0x50000000);
    let lean = if rolling {
        (1. - ms as f32 / 420.) * 190.
    } else {
        0.
    };
    let st = c.spin(90., 92. - 16. * hop, lean);
    let st2 = c.save(-90., -91., 1.);
    c.blend(
        41.,
        42.,
        98.,
        98.,
        24.,
        55.,
        &[
            (0., mix(accent, 0xffffffff, 0.86)),
            (0.55, mix(accent, 0xffffffff, 0.62)),
            (1., mix(accent, 0xffffffff, 0.22)),
        ],
    );
    // A second, softer face makes the edges look rounded.
    let (light, low) = (mix(accent, 0xffffffff, 0.95), mix(accent, 0xffffffff, 0.68));
    c.blend(47., 47., 86., 86., 26., 55., &[(0., light), (1., low)]);
    let n = if (0..188).contains(&ms) && t.spec.motion != crate::model::Motion::Still {
        1 + ((ms / 34) as u8 + face) % 6
    } else {
        face
    };
    for (i, x, y) in [
        (1, 90., 91.),
        (2, 63., 64.),
        (2, 117., 118.),
        (4, 117., 64.),
        (4, 63., 118.),
        (6, 63., 91.),
        (6, 117., 91.),
    ] {
        if (i == 1 && n % 2 == 1) || (i > 1 && n >= i) {
            c.dot(x, y + 1., 8.4, 0xc0ffffff);
            c.dot(x, y, 8., 0xff1f1d33);
            c.dot(x, y + 1.4, 6.2, mix(accent, 0xff2c2948, 0.72));
        }
    }
    c.restore(st2);
    c.restore(st);
}
/// The right half of a rectangle: the score, and what the finished game looks like.
pub fn panel(c: &mut Canvas, t: &Tile) {
    use crate::panel::{on, rows, LEFT, RIGHT};
    let k = t.kind();
    let mut b = t.board.clone();
    b.mode(k, t.spec.mode);
    if !b.started {
        b.restart(k, 24)
    }
    let w = RIGHT - LEFT;
    let ink = on(true);
    if k == Dice {
        let accent = t.spec.accent(0xfffc9966);
        let ms = chrono::Local::now().timestamp_millis() - t.transition;
        let st = c.save(170., 0., 1.);
        die(
            c,
            t,
            b.cells[1].clamp(1, 6),
            mix(accent, 0xff8fa8ff, 0.6),
            ms,
        );
        c.restore(st);
        let sum = b.cells[0] + b.cells[1].clamp(1, 6);
        c.center(&format!("Together {sum}"), 260., 158., 150., 12., 1, WHITE);
        return;
    }
    let won = b.won(k);
    let (name, done, all) = match k {
        Picture => {
            let n = b.pieces();
            let ok = (0..n).filter(|i| b.cells[*i] as usize == *i).count();
            ("In place", ok, n)
        }
        Pairs => ("Pairs found", b.open.count_ones() as usize / 2, 8),
        _ => ("Lights out", 16 - b.open.count_ones() as usize, 16),
    };
    let all_rows = [
        (name, format!("{done} of {all}")),
        ("Moves", b.moves.to_string()),
    ];
    if k == Picture {
        art(c, t, |c, img| c.image(img, LEFT + 34., 14., 92., 92.));
        rows(c, ink, 127., 26., &all_rows);
        return;
    }
    let title = if won { "Well done" } else { "How it works" };
    c.label(title, LEFT, 27., w, 15., 1, WHITE);
    let text = match (k, won) {
        (_, true) => "Tap the arrow for a new round.",
        (Pairs, _) => "Turn two cards. Equal pictures stay open.",
        _ => "A tap flips a light and its neighbors. Turn all of them off.",
    };
    for (i, l) in crate::widgets::wrap(c, text, w, 12.5, 0).iter().enumerate() {
        c.label(l, LEFT, 49. + i as f32 * 16., w, 12.5, 0, ink.soft);
    }
    rows(c, ink, 127., 26., &all_rows);
}
pub fn paint(c: &mut Canvas, t: &Tile) {
    let k = t.kind();
    let s = &t.spec;
    let mut b = t.board.clone();
    b.mode(k, s.mode);
    if !b.started {
        b.restart(k, 24)
    }
    let accent = s.accent(if k == Picture {
        [
            0xfffc9966, 0xff8fb8ff, 0xff70e3b4, 0xff5fd0f0, 0xffe9d39a, 0xffff8f9c, 0xffffc27a,
            0xffaeb1ff,
        ][s.style as usize % 8]
    } else {
        [0xfffc9966, 0xff70e3b4, 0xffaeb1ff][s.style as usize % 3]
    });
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        65.,
        &[(0., mix(accent, 0xff2b2e49, 0.82)), (1., 0xff121425)],
    );
    c.glow(90., 96., 100., fade(accent, 0.13));
    let won = b.won(k);
    let count;
    let ms = chrono::Local::now().timestamp_millis() - t.transition;
    let remaining = if s.motion == crate::model::Motion::Still {
        0.
    } else {
        (1. - (ms as f32 / 230.).clamp(0., 1.)).powi(3)
    };
    c.label(
        if b.peek {
            "Original"
        } else if won && k == Picture {
            "Solved!"
        } else if k == Picture && b.moves > 0 {
            count = format!("{} moves", b.moves);
            &count
        } else if k == Picture {
            crate::custom::styles(s)[s.style as usize % 8]
        } else if won {
            "Solved!"
        } else {
            &s.title
        },
        18.,
        18.,
        if k == Picture { 88. } else { 115. },
        13.,
        1,
        WHITE,
    );
    if k == Picture {
        c.dot(122., 18., 13., if b.peek { accent } else { 0x26ffffff });
        let eye = if b.peek { 0xff152237 } else { WHITE };
        c.arc(122., 21., 8.5, 211., 118., 1.5, eye);
        c.arc(122., 15., 8.5, 31., 118., 1.5, eye);
        c.dot(122., 18., 2.7, eye);
        if b.peek {
            art(c, t, |c, img| c.image(img, 24., 34., 132., 132.));
            c.icon("", 151., 19., 12., 0xffa6afc6);
            return;
        }
    }
    c.icon("", 151., 19., 14., accent);
    if k == Dice {
        die(c, t, b.cells[0], accent, ms);
        c.center("Tap to roll", 90., 158., 150., 12., 1, WHITE);
        return;
    }
    let dim = if k == Picture { b.side() } else { 4 };
    let blank = if b.mode == 2 { 99 } else { b.pieces() - 1 };
    let side = 132. / dim as f32;
    for i in 0..dim * dim {
        let x = 24. + (i % dim) as f32 * side;
        let y = 34. + (i / dim) as f32 * side;
        let id = b.cells[i] as usize;
        match k {
            Picture if id != blank || won => {
                let path = b.slide_from.and_then(|(from, to)| {
                    if to == i {
                        Some((from, to))
                    } else if from == i && b.mode == 2 {
                        Some((to, from))
                    } else {
                        None
                    }
                });
                let (dx, dy) = path.map_or((0., 0.), |(from, to)| {
                    let d = dim as i32;
                    (
                        (from as i32 % d - to as i32 % d) as f32 * side * remaining,
                        (from as i32 / d - to as i32 / d) as f32 * side * remaining,
                    )
                });
                let st = c.save(x + dx, y + dy, 1.);
                // A finished picture closes its seams.
                let gap = if won { 0. } else { 2. };
                c.clip(side - gap, side - gap, if won { 0. } else { 5. });
                art(c, t, |c, img| {
                    let k = img.width as f32 / dim as f32;
                    let (u, v) = ((id % dim) as f32 * k, (id / dim) as f32 * k);
                    c.region(img, [u, v, k, k], 0., 0., side, side);
                });
                if !won {
                    c.rim(side - 2., side - 2., 5., 0x80ffffff, 0x20ffffff);
                    if b.flipped & (1 << i) != 0 {
                        c.rect(0., 0., side, side, 0., 0x50ffffff);
                        c.rim(side - 2., side - 2., 5., accent, accent);
                    }
                    let r = if dim == 4 { 6. } else { 7.6 };
                    c.dot(r + 3., r + 3., r, 0x900f1423);
                    let size = if dim == 4 { 8.5 } else { 10. };
                    c.center(
                        &(id + 1).to_string(),
                        r + 3.,
                        r + 2.5,
                        16.,
                        size,
                        1,
                        0xffffffff,
                    );
                }
                c.restore(st);
            }
            Lights => {
                if b.open & (1 << i) != 0 {
                    c.glow(x + 15., y + 15., 30., fade(accent, 0.55));
                    let hot = mix(accent, 0xffffffff, 0.55);
                    c.blend(x, y, 30., 30., 9., 90., &[(0., hot), (1., accent)]);
                } else {
                    c.blend(
                        x,
                        y,
                        30.,
                        30.,
                        9.,
                        90.,
                        &[(0., 0xff3a3e57), (1., 0xff2a2d42)],
                    );
                }
            }
            Pairs => {
                let up = (b.open | b.flipped) & (1 << i) != 0;
                c.rect(x, y + 1.4, 30., 30., 8., 0x38000000);
                if up {
                    let col = [
                        accent, 0xff3aa8ff, 0xff35c98a, 0xfff0b429, 0xffb067f2, 0xfff2557f,
                        0xff22bcc6, 0xff6f7cf5,
                    ][id % 8];
                    let icon = [
                        "\u{E706}", "\u{E709}", "\u{E774}", "\u{E735}", "\u{E8D6}", "\u{EB52}",
                        "\u{E722}", "\u{E708}",
                    ][id % 8];
                    let low = mix(col, 0xffffffff, 0.78);
                    c.blend(x, y, 30., 30., 8., 90., &[(0., 0xffffffff), (1., low)]);
                    c.icon(icon, x + 15., y + 15., 16., mix(col, 0xff20103a, 0.12));
                } else {
                    // The back of a card is a small evening over the dunes.
                    let sky = mix(accent, 0xff33305e, 0.5);
                    let back = [(0., mix(accent, 0xff2a2c50, 0.8)), (1., sky)];
                    c.blend(x, y, 30., 30., 8., 90., &back);
                    c.dot(x + 20.5, y + 11., 3.4, mix(accent, 0xffffffff, 0.45));
                    let hill: Vec<_> = (0..=10)
                        .map(|j| {
                            let u = j as f32 * 3.;
                            (x + u, y + 20. + 2.6 * (u * 0.2 + 0.6).sin())
                        })
                        .chain([
                            (x + 30., y + 22.),
                            (x + 27.6, y + 27.6),
                            (x + 22., y + 30.),
                            (x + 8., y + 30.),
                            (x + 2.4, y + 27.6),
                            (x, y + 22.),
                        ])
                        .collect();
                    c.poly(&hill, mix(accent, 0xff241c44, 0.68));
                    let st = c.save(x, y, 1.);
                    c.rim(30., 30., 8., 0x40ffffff, 0x12ffffff);
                    c.restore(st);
                }
            }
            _ => (),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn peek_preserves_board() {
        let mut b = Board::default();
        b.restart(Picture, 333);
        let state = b.cells;
        b.click(Picture, 122., 19., 22);
        assert!(b.peek);
        b.click(Picture, 85., 85., 42);
        b.click(Picture, 122., 19., 45);
        assert!(!b.peek);
        assert_eq!(b.cells, state);
    }
    #[test]
    fn bigger_and_swapping_games() {
        for mode in [1, 2] {
            for seed in 1..48 {
                let mut b = Board::default();
                b.mode(Picture, mode);
                b.restart(Picture, seed);
                assert!(!b.won(Picture));
                let n = b.pieces();
                let mut v = b.cells[..n].to_vec();
                v.sort();
                assert!(v.iter().enumerate().all(|(i, v)| i == *v as usize));
            }
        }
        // Swapping solves in at most eight moves.
        let mut b = Board::default();
        b.mode(Picture, 2);
        b.restart(Picture, 5);
        let click = |b: &mut Board, n: usize| {
            let (x, y) = ((n % 3) as f32, (n / 3) as f32);
            b.click(Picture, 24. + x * 44. + 9., 34. + y * 44. + 9., 1)
        };
        for i in 0..9 {
            let at = b.cells.iter().position(|v| *v as usize == i).unwrap();
            if at != i {
                click(&mut b, at);
                click(&mut b, i);
            }
        }
        assert!(b.won(Picture) && b.moves <= 8);
    }
    #[test]
    fn legal_games() {
        for seed in 1..48 {
            let mut b = Board::default();
            b.restart(Picture, seed);
            assert!(!b.won(Picture));
            let mut v = b.cells[..9].to_vec();
            v.sort();
            assert_eq!(v, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
            b.restart(Pairs, seed);
            for i in 0..8 {
                assert_eq!(b.cells.iter().filter(|&&n| n == i).count(), 2);
            }
            b.restart(Lights, seed);
            let save = b.open;
            b.flip(0);
            b.flip(0);
            assert_eq!(b.open, save);
        }
    }
}
