//! Drawings made in Dunes. Strokes are kept as lines, so a card stays sharp at any size.
use crate::{draw::*, live, model::Tile};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, path::PathBuf};

pub const PAPERS: [u32; 6] = [
    0xfffffdf7, 0xff1d2130, 0xffffe9a8, 0xffcfe6ff, 0xffffd5dc, 0xff17463c,
];
pub const INKS: [u32; 9] = [
    0xff20242f, 0xffffffff, 0xffef4b4b, 0xffff9232, 0xfff7c531, 0xff35b978, 0xff3d8bf2, 0xff8e5cf0,
    0xffee6cad,
];
const FULL: usize = 60_000;
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Stroke {
    /// Zero erases back to the paper.
    pub ink: u32,
    pub width: f32,
    /// Tenths of a logical pixel on the 180 pixel high card.
    pub pts: Vec<(i16, i16)>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Sketch {
    pub paper: u8,
    pub strokes: Vec<Stroke>,
}
impl Sketch {
    pub fn paper(&self) -> u32 {
        PAPERS[self.paper as usize % PAPERS.len()]
    }
    pub fn room(&self) -> bool {
        self.strokes.iter().map(|s| s.pts.len()).sum::<usize>() < FULL
    }
    /// Paint at the canvas origin, `k` times the size of a card.
    pub fn draw(&self, c: &Canvas, k: f32) {
        c.rect(-1., -1., c.card * k + 2., 180. * k + 2., 0., self.paper());
        for s in &self.strokes {
            self.line(c, s, k);
        }
    }
    pub fn line(&self, c: &Canvas, s: &Stroke, k: f32) {
        let ink = if s.ink == 0 { self.paper() } else { s.ink };
        let w = s.width * k;
        let p: Vec<_> = s
            .pts
            .iter()
            .map(|p| (p.0 as f32 / 10. * k, p.1 as f32 / 10. * k))
            .collect();
        match p.len() {
            0 => (),
            1 => c.dot(p[0].0, p[0].1, w / 2., ink),
            2 => c.line(p[0].0, p[0].1, p[1].0, p[1].1, w, ink),
            _ => {
                // Curves through the midpoints, which hides the mouse's steps.
                let mut out = vec![p[0]];
                for i in 1..p.len() - 1 {
                    let a = *out.last().unwrap();
                    let b = p[i];
                    let d = ((p[i].0 + p[i + 1].0) / 2., (p[i].1 + p[i + 1].1) / 2.);
                    for j in 1..=4 {
                        let t = j as f32 / 4.;
                        let u = 1. - t;
                        out.push((
                            u * u * a.0 + 2. * u * t * b.0 + t * t * d.0,
                            u * u * a.1 + 2. * u * t * b.1 + t * t * d.1,
                        ));
                    }
                }
                out.push(*p.last().unwrap());
                c.stroke(&out, w, ink, true);
            }
        }
    }
}
fn path(id: &str) -> Option<PathBuf> {
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join("Dunes/Sketches")
            .join(format!("{id}.json"))
    })
}
pub fn load(id: &str) -> Sketch {
    if id == "sample" {
        return sample();
    }
    path(id)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
pub fn save(id: &str, s: &Sketch) -> Result<(), String> {
    let p = path(id).ok_or("Bad sketch name")?;
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(s).map_err(|e| e.to_string())?)
        .and_then(|_| std::fs::rename(tmp, p))
        .map_err(|e| e.to_string())?;
    CACHE.with_borrow_mut(|c| c.retain(|(i, _)| i != id));
    Ok(())
}
thread_local! { static CACHE: RefCell<Vec<(String, Sketch)>> = const { RefCell::new(Vec::new()) }; }
pub fn paint(c: &mut Canvas, t: &Tile) {
    if t.file.is_empty() {
        c.rect(-1., -1., c.card + 2., 182., 0., PAPERS[0]);
        let st = c.save((c.card - 180.) / 2., 0., 1.);
        let wave: Vec<_> = (0..=30)
            .map(|i| {
                let k = i as f32 / 30.;
                (46. + 88. * k, 84. - 14. * (k * 11.).sin() * (1. - k * 0.6))
            })
            .collect();
        c.stroke(&wave, 4., t.spec.accent(0xffff9232), true);
        c.center("Click to draw", 90., 124., 160., 14., 1, 0xff4b4f5c);
        c.restore(st);
        return;
    }
    CACHE.with_borrow_mut(|cache| {
        if !cache.iter().any(|(id, _)| *id == t.file) {
            cache.truncate(7);
            cache.insert(0, (t.file.clone(), load(&t.file)));
        }
        let (_, s) = cache.iter().find(|(id, _)| *id == t.file).unwrap();
        c.rect(-1., -1., c.card + 2., 182., 0., s.paper());
        let side = if t.file == "sample" {
            c.card - 180.
        } else {
            0.
        };
        let st = c.save(side / 2., 0., 1.);
        for l in &s.strokes {
            s.line(c, l, 1.);
        }
        c.restore(st);
    });
}
/// A small scene for the gallery.
fn sample() -> Sketch {
    let curve = |ink, width, pts: &[(f32, f32)]| Stroke {
        ink,
        width,
        pts: live::spline(pts, 8)
            .into_iter()
            .map(|(x, y)| ((x * 10.) as i16, (y * 10.) as i16))
            .collect(),
    };
    let ring = |x: f32, y: f32, r: f32, ink, width| {
        let p: Vec<_> = (0..=14)
            .map(|i| {
                let a = i as f32 / 14. * std::f32::consts::TAU;
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        curve(ink, width, &p)
    };
    let mut strokes = vec![ring(128., 48., 15., INKS[3], 5.)];
    for i in 0..8 {
        let a = i as f32 * 0.785;
        let (x, y) = (a.cos(), a.sin());
        let at = |r: f32| (128. + x * r, 48. + y * r);
        strokes.push(curve(INKS[3], 3.5, &[at(23.), at(30.)]));
    }
    strokes.push(curve(
        INKS[6],
        5.,
        &[
            (10., 138.),
            (40., 112.),
            (66., 130.),
            (96., 100.),
            (126., 126.),
            (172., 108.),
        ],
    ));
    strokes.push(curve(
        INKS[5],
        5.,
        &[
            (10., 158.),
            (52., 146.),
            (90., 156.),
            (130., 146.),
            (172., 154.),
        ],
    ));
    strokes.push(curve(
        INKS[0],
        3.,
        &[(30., 46.), (38., 39.), (45., 47.), (53., 39.), (61., 46.)],
    ));
    strokes.push(curve(
        INKS[0],
        3.,
        &[(60., 68.), (66., 63.), (71., 69.), (77., 63.), (83., 68.)],
    ));
    Sketch { paper: 0, strokes }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_never_leave_the_folder() {
        assert!(path("../layout").is_none());
        assert!(path("").is_none());
        assert!(path("1765").is_some());
        let s = sample();
        let copy: Sketch = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(copy, s);
    }
}
