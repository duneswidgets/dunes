//! The aquarium. Fish keep their own position and speed, so they can notice food, swim
//! over, eat it and go back to what they were doing.
use crate::{
    draw::*,
    live::beat,
    model::Tile,
    sky::{hash, Sky},
};
use chrono::{DateTime, Local};

/// Center of the food tin, from the right edge.
pub const BOX: (f32, f32) = (24., 25.);
const FISH: usize = 13;
/// How many fish live in a tank this wide.
pub fn shoal(w: f32) -> usize {
    if w > 180. {
        FISH
    } else {
        7
    }
}
const FLOOR: f32 = 154.;
#[derive(Clone, Copy, Debug, Default)]
struct Fish {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    face: f32,
    beat: f32,
    gulp: f32,
}
#[derive(Clone, Debug)]
pub struct Reef {
    fish: [Fish; FISH],
    /// Position, sway phase and size of each pellet.
    food: Vec<(f32, f32, f32, f32)>,
    /// Pellets still falling toward the water: delay and where they go in.
    pour: Vec<(f32, f32, f32)>,
    /// Seconds since the tin was last tipped.
    shake: f32,
    seen: i64,
    last: f64,
}
impl Default for Reef {
    fn default() -> Self {
        Self {
            fish: Default::default(),
            food: vec![],
            pour: vec![],
            shake: 9.,
            seen: -1,
            last: 0.,
        }
    }
}
fn girth(i: usize) -> f32 {
    0.62 + 0.5 * hash(i as u32 + 21)
}
/// Where a fish likes to be when nothing is going on.
fn home(i: usize, s: f32, w: f32) -> (f32, f32) {
    let q = i as f32;
    let a = s * (0.16 + 0.09 * hash(i as u32 + 11)) + q * 1.9;
    (
        w / 2. + (w / 2. - 16.) * a.sin(),
        40. + 14. * (q % 7.) + 8. * (a * 2.3 + q).cos(),
    )
}
pub fn from_box(x: f32, y: f32, w: f32) -> bool {
    (x - w + BOX.0).abs() < 19. && (y - BOX.1).abs() < 22.
}
impl Reef {
    fn step(&mut self, secs: f64, t: &Tile) {
        // The clock starts over every hour. Fish that were away longer find a new place.
        let w = t.spec.wide();
        let away = (secs - self.last).rem_euclid(3600.);
        if self.last == 0. || away > 30. {
            for (i, f) in self.fish.iter_mut().enumerate() {
                let (a, b) = (home(i, secs as f32, w), home(i, secs as f32 - 0.1, w));
                *f = Fish {
                    x: a.0,
                    y: a.1,
                    vx: (a.0 - b.0) * 10.,
                    vy: (a.1 - b.1) * 10.,
                    face: if a.0 >= b.0 { 1. } else { -1. },
                    beat: i as f32,
                    gulp: 0.,
                };
            }
            self.last = secs;
        }
        if self.seen < 0 {
            self.seen = t.count;
        }
        // Every click counts, also several between two frames. Food only ever adds up.
        for n in (self.seen.min(t.count)..t.count).rev().take(8) {
            let [x, y, ..] = t.slots.get();
            let (x, y) = (x as f32, y as f32);
            if self.food.len() + self.pour.len() > 500 {
                break;
            }
            let n = (n + 1) as u32 * 37;
            if from_box(x, y, w) {
                // A tin that is already tipped stays there and pours on.
                let k = tilt(self.shake);
                self.shake = if k < 0.01 {
                    0.
                } else {
                    (0..22)
                        .map(|i| i as f32 / 100.)
                        .find(|s| tilt(*s) >= k)
                        .unwrap_or(0.22)
                };
                let start = 0.28 - self.shake;
                for i in 0..16 {
                    let at = start + i as f32 * 0.042;
                    let x = w - BOX.0 - 14. - 26. * hash(n + i);
                    self.pour.push((at, x, BOX.1 + 6.));
                }
            } else {
                // A pinch right where the water was clicked.
                for i in 0..7 {
                    let h = hash(n + i) - 0.5;
                    self.pour.push((i as f32 * 0.03, x + 22. * h, y));
                }
            }
        }
        self.seen = t.count;
        let gap = if away < 30. { away.min(0.4) as f32 } else { 0. };
        self.last = secs;
        let n = (gap / 0.02).ceil().max(1.) as i32;
        for _ in 0..n {
            self.tick(gap / n as f32, secs as f32, w);
        }
    }
    fn tick(&mut self, dt: f32, s: f32, w: f32) {
        let many = shoal(w);
        self.shake += dt;
        let food = &mut self.food;
        self.pour.retain_mut(|(wait, x, y)| {
            *wait -= dt;
            if *wait <= 0. {
                let h = hash((*x * 91.) as u32);
                food.push((*x, *y, h * 6., 1.5 + 0.7 * h));
            }
            *wait > 0.
        });
        for (x, y, o, _) in food.iter_mut() {
            // Flakes sink slowly and come to rest on the sand.
            if *y < FLOOR {
                *y = (*y + (9. + 1.1 * *o) * dt).min(FLOOR);
                *x = (*x + (s * 1.9 + *o).sin() * 4. * dt).clamp(6., w - 6.);
            }
        }
        for (i, f) in self.fish.iter_mut().enumerate().take(many) {
            let goal = food
                .iter()
                .enumerate()
                .map(|(j, p)| (j, (p.0 - f.x).hypot(p.1 - f.y)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let (to, top, grip) = match goal {
                Some((j, d)) => {
                    let mouth = 7. * girth(i) * f.face;
                    let p = food[j];
                    // One bite at a time.
                    let close = (p.0 - f.x - mouth).hypot(p.1 - f.y) < 4.5 || d < 4.;
                    if close && f.gulp < 0.25 {
                        food.remove(j);
                        f.gulp = 1.;
                    }
                    // Aim with the mouth, not the belly.
                    let pace = 22. + 13. * hash(i as u32 + 51);
                    ((p.0 - mouth * 0.8, p.1), pace * (1. - 0.6 * f.gulp), 3.)
                }
                None => (home(i, s + 0.8, w), 24., 1.5),
            };
            let (dx, dy) = (to.0 - f.x, to.1 - f.y);
            let d = dx.hypot(dy).max(0.01);
            let v = (d * 2.2).min(top);
            f.vx += (dx / d * v - f.vx) * grip * dt;
            f.vy += (dy / d * v * 0.9 - f.vy) * grip * dt;
            f.x = (f.x + f.vx * dt).clamp(8., w - 8.);
            f.y = (f.y + f.vy * dt).clamp(12., FLOOR);
            if f.vx.abs() > 2.5 {
                f.face += (f.vx.signum() - f.face) * (7. * dt).min(1.);
            }
            f.beat += dt * (5. + 0.22 * f.vx.hypot(f.vy));
            f.gulp = (f.gulp - dt * 1.1).max(0.);
        }
        // Neighbors keep a little room, so a feeding crowd stays readable.
        for i in 0..many {
            for j in 0..i {
                let (a, b) = (self.fish[i], self.fish[j]);
                let (dx, dy) = (a.x - b.x, a.y - b.y);
                let d = dx.hypot(dy).max(0.1);
                if d < 13. {
                    let push = (13. - d) / d * 2.4 * dt;
                    self.fish[i].x = (a.x + dx * push).clamp(8., w - 8.);
                    self.fish[i].y = (a.y + dy * push).clamp(12., FLOOR);
                    self.fish[j].x = (b.x - dx * push).clamp(8., w - 8.);
                    self.fish[j].y = (b.y - dy * push).clamp(12., FLOOR);
                }
            }
        }
    }
}
fn fish(c: &Canvas, x: f32, y: f32, s: f32, face: f32, wag: f32, col: u32, fin: u32) {
    let st = c.save(x, y, s);
    let f = |p: &[(f32, f32)]| p.iter().map(|&(a, b)| (a * face, b)).collect::<Vec<_>>();
    c.poly(
        &f(&[
            (-8., 0.),
            (-16., -6. + wag),
            (-13.5, wag * 0.6),
            (-16., 6. + wag),
        ]),
        fin,
    );
    c.poly(&f(&[(-3., -5.), (3., -10.), (5., -4.)]), fin);
    c.ellipse(0., 0., 5. + 5.5 * face.abs(), 6.2, col);
    c.ellipse(2. * face, 2.6, 7., 3., fade(0xffffffff, 0.28));
    c.poly(
        &f(&[(-2.5, -5.6), (0.8, -6.), (-0.4, 6.), (-3.6, 5.4)]),
        fade(0xffffffff, 0.75),
    );
    c.poly(&f(&[(1., 1.), (-3.5, 4.5 + wag * 0.4), (-2., 0.5)]), fin);
    c.dot(6. * face, -1.4, 1.9, 0xffffffff);
    c.dot(6.5 * face, -1.4, 1.05, 0xff10182b);
    c.restore(st);
}
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let secs = beat(t, now);
    let s = secs as f32;
    let l = 0.25 + 0.75 * Sky::local(now).light();
    let deep = t.spec.accent(0xff0b5fa8);
    c.blend(
        0.,
        0.,
        c.card,
        180.,
        0.,
        90.,
        &[
            (0., mix(0xff0b2a52, mix(deep, 0xff59d8ee, 0.62), l)),
            (0.5, mix(0xff07193a, mix(deep, 0xff1d93cf, 0.4), l)),
            (1., mix(0xff040b20, mix(deep, 0xff03264f, 0.6), l)),
        ],
    );
    let wide = c.card;
    let twice = (wide / 180.) as usize;
    for i in 0..5 * twice {
        let q = i as f32;
        let x = 18. + q * 38. + (s * 0.22 + q * 1.7).sin() * 12.;
        let w = 9. + 5. * (s * 0.35 + q).sin();
        c.poly_grad(
            &[
                (x, -2.),
                (x + w, -2.),
                (x + w * 2.4 - 32., 150.),
                (x - w - 32., 150.),
            ],
            0.,
            150.,
            fade(0xffe4fbff, 0.17 * l),
            0x00e4fbff,
        );
    }
    let mut sand = vec![(-2., 182.)];
    for i in 0..=(wide / 4.) as i32 + 1 {
        let x = i as f32 * 4.;
        sand.push((x, 157. - 5. * (x * 0.033 + 0.8).sin()));
    }
    sand.push((wide + 4., 182.));
    let weed = |c: &Canvas, x: f32, h: f32, col: u32, o: f32| {
        let p: Vec<_> = (0..=7)
            .map(|j| {
                let k = j as f32 / 7.;
                (
                    x + (s * 0.9 + k * 2.4 + o).sin() * 8. * k * k + (o * 3.).sin() * 5. * k,
                    164. - h * k,
                )
            })
            .collect();
        for w in 0..3 {
            c.stroke(&p[..8 - w * 2], 2.2 + w as f32 * 1.4, col, true);
        }
    };
    weed(c, 24., 66., mix(0xff0c3a3f, 0xff2d9c74, l), 0.);
    weed(c, 37., 44., mix(0xff0e3340, 0xff4fbd7d, l), 1.4);
    weed(c, 150., 74., mix(0xff0c3a3f, 0xff2c8f80, l), 2.2);
    weed(c, 163., 48., mix(0xff3a1740, 0xffc25b9a, l), 3.6);
    if twice > 1 {
        weed(c, 214., 52., mix(0xff0e3340, 0xff4fbd7d, l), 5.);
        weed(c, 336., 70., mix(0xff0c3a3f, 0xff2d9c74, l), 0.7);
        weed(c, 356., 92., mix(0xff0c3a3f, 0xff2c8f80, l), 2.9);
        weed(c, 232., 34., mix(0xff3a1740, 0xffc25b9a, l), 1.1);
    }
    c.poly_grad(
        &sand,
        150.,
        182.,
        mix(0xff25304f, 0xffe8cf9a, l),
        mix(0xff141c36, 0xffb48f5e, l),
    );
    for (x, y, r, col) in [
        (112., 160., 9., 0xff6c7f96),
        (124., 163., 6., 0xff52647c),
        (66., 166., 5., 0xffd87c6a),
        (262., 163., 8., 0xff6c7f96),
        (274., 166., 5., 0xffd87c6a),
    ] {
        c.dot(x, y, r, mix(0xff1a2440, col, l));
    }
    let mut reef = t.reef.borrow_mut();
    reef.step(secs, t);
    for (x, y, _, r) in &reef.food {
        c.dot(*x, *y, *r, mix(0xff5c3a22, 0xffe08a3c, 0.3 + 0.7 * l));
        c.dot(x - 0.4, y - 0.5, r * 0.4, 0x90ffe2b0);
    }
    for (i, f) in reef.fish.iter().enumerate().take(shoal(wide)) {
        let (col, fin) = [
            (0xffff8a3d, 0xffe8612c),
            (0xffffd34f, 0xfff2a531),
            (0xff6fe0ff, 0xff35a5e8),
            (0xffff6f91, 0xffd9436e),
            (0xffb79bff, 0xff8463e0),
        ][i % 5];
        fish(
            c,
            f.x,
            f.y,
            girth(i) * (1. + 0.16 * f.gulp),
            f.face,
            f.beat.sin() * 2.6,
            mix(0xff1b2a52, col, 0.35 + 0.65 * l),
            mix(0xff16224a, fin, 0.35 + 0.65 * l),
        );
    }
    for i in 0..13 * twice as u32 {
        let q = hash(i + 80);
        let rise = (s * (0.1 + 0.1 * q) + hash(i + 95)).fract();
        let x = 12. + (wide - 22.) * hash(i + 120) + (s * 1.6 + i as f32).sin() * 3.;
        let y = 158. - rise * 168.;
        let r = 1.2 + 2.3 * q;
        c.arc(x, y, r, 0., 360., 0.8, 0x78e8fbff);
        c.dot(x - r * 0.35, y - r * 0.35, r * 0.25, 0xb0ffffff);
    }
    feeder(c, reef.shake, t.spec.accent(0xffff8a3d));
}
/// How far the tin is tipped, from 0 to 1, some time after a click.
fn tilt(shake: f32) -> f32 {
    smooth(0., 0.22, shake) * (1. - smooth(0.95, 1.3, shake))
}
/// The tin of flakes. It tips over the water when it is clicked.
fn feeder(c: &Canvas, shake: f32, color: u32) {
    let k = tilt(shake);
    let rattle = if k > 0.9 {
        (shake * 46.).sin() * 7.
    } else {
        0.
    };
    let st = c.spin(c.card - BOX.0, BOX.1 - 4. * k, -128. * k + rattle);
    let (w, h) = (20., 24.);
    c.rect(-w / 2., -h / 2. + 1.5, w, h, 5., 0x40000a20);
    c.blend(
        -w / 2.,
        -h / 2.,
        w,
        h,
        5.,
        20.,
        &[
            (0., mix(color, 0xffffffff, 0.3)),
            (0.5, color),
            (1., mix(color, 0xff5a1a10, 0.35)),
        ],
    );
    c.rect(-w / 2. - 1., -h / 2. - 3., w + 2., 6., 2.5, 0xfffff4e2);
    c.ellipse(-1., 3., 5.2, 3.1, 0xfffff4e2);
    c.poly(&[(3., 3.), (7.4, -0.4), (7.4, 6.4)], 0xfffff4e2);
    c.dot(-3.4, 2.2, 0.9, 0xff3a2430);
    c.restore(st);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Spec};
    #[test]
    fn more_clicks_mean_more_food() {
        let mut t = Tile::new(Spec::template(Kind::Aquarium), false);
        let mut r = Reef::default();
        r.step(100., &t);
        let mut v = t.slots.get();
        (v[0], v[1]) = (180. - BOX.0 as f64, BOX.1 as f64);
        t.slots.set(v);
        let (mut had, mut was, mut done) = (0, 0., 0.);
        for i in 1..4000 {
            let s = i as f64 * 0.033;
            // Five quick clicks, two of them within one frame.
            t.count = [0, 1, 2, 3, 5][(i / 6).min(4)];
            let before = r.food.len() + r.pour.len();
            r.step(100. + s, &t);
            had += (r.food.len() + r.pour.len()).saturating_sub(before);
            let k = tilt(r.shake);
            assert!(k > was - 0.45, "the tin jumped from {was} to {k}");
            if (12..48).contains(&i) {
                assert!(k > 0.9, "the tin stays tipped while it is clicked");
            }
            was = k;
            if done == 0. && s > 2. && r.food.is_empty() && r.pour.is_empty() {
                done = s;
            }
        }
        println!("{had} pellets from five clicks, all eaten after {done:.1}s");
        assert!(had >= 78 && done > 0.);
        // An hour rolls over without moving anyone.
        r.step(3599.99, &t);
        let spot = r.fish[0].x;
        r.step(0.02, &t);
        assert!((r.fish[0].x - spot).abs() < 2.);
    }
    #[test]
    fn every_pellet_gets_eaten() {
        let mut t = Tile::new(Spec::template(Kind::Aquarium), false);
        let mut r = Reef::default();
        r.step(100., &t);
        t.count = 1;
        let mut v = t.slots.get();
        (v[0], v[1]) = (180. - BOX.0 as f64, BOX.1 as f64);
        t.slots.set(v);
        let mut most = 0;
        let mut done = 0.;
        for i in 1..900 {
            let s = i as f64 * 0.033;
            r.step(100. + s, &t);
            most = most.max(r.food.len());
            if done == 0. && s > 2. && r.food.is_empty() && r.pour.is_empty() {
                done = s;
            }
            assert!(r.fish[..shoal(180.)]
                .iter()
                .all(|f| (0.0..180.).contains(&f.x)));
        }
        println!("most pellets at once {most}, all eaten after {done:.1}s");
        assert!(most >= 6);
        assert!((2.0..20.).contains(&done));
    }
}
