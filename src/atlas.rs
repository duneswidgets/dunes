//! A small map of the world made of dots, four degrees apart, and paths across it.
use crate::draw::*;
use std::f32::consts::PI;

/// Rows from 80° north to 56° south, columns from 178° west. Heights from Open-Meteo.
const LAND: [&str; 35] = [
    ".....................######..############.........##................#.....................",
    "...............##.#.#.#.......##########....................##......#####.......#.........",
    "..............#####.#...##.....########...................#...#...###########...##........",
    "#...############..#.####..###...#####............######.#.#####.##########################",
    ".....#####################.##...###....##.......##.###.###################################",
    "...#####..###########.....#...................####...###############################.#....",
    "............###########...####.................##.#############################.....##....",
    ".............##################...........#.#.###################################...#.....",
    "..............##############..##............####################################..........",
    "..............###############................##..###...########################.#.........",
    "..............############.................##.....#.#########################.............",
    "...............###########...................###......#####################....#..........",
    "................#########..................######.#...#####################...............",
    "................#####...#.................###############.#################...............",
    ".................####....................#############.####...############................",
    "...................##.#..................#############.####....####.####..................",
    "......................#..................##############.##.....##....###..................",
    ".......................#...#.............###############........#......#..................",
    ".........................#####............###############...................#.............",
    "..........................######...............##########............##..#................",
    ".........................########..............#########..............#.##................",
    ".........................##########.............#######....................#...##.........",
    ".........................###########............#######..................#.....###........",
    "..........................##########............#######.......................#.#.........",
    "..........................#########.............#######.#...................###.#.........",
    "...........................########.............######..#..................#######........",
    "...........................######................#####..#................##########.......",
    "...........................######................####.....................#########.......",
    "...........................#####..................##......................###.#####.......",
    "...........................####.................................................###.....#.",
    "...........................##.............................................................",
    "...........................##..........................................................#..",
    "..........................###.............................................................",
    "..........................##..............................................................",
    "..........................................................................................",
];
/// Latitude and longitude in degrees.
pub type Spot = (f32, f32);
/// A stretch of the world on a card.
#[derive(Clone, Copy)]
pub struct Map {
    /// Middle of the picture on the card, and what lies there.
    pub mid: (f32, f32),
    pub at: Spot,
    /// Units for one degree.
    pub k: f32,
}
/// The short way around, from -180 to 180.
fn turn(d: f32) -> f32 {
    (d + 180.).rem_euclid(360.) - 180.
}
impl Map {
    pub fn place(&self, (lat, lon): Spot) -> (f32, f32) {
        (
            self.mid.0 + turn(lon - self.at.1) * self.k,
            self.mid.1 - (lat - self.at.0) * self.k,
        )
    }
    /// A map that shows all of `path` inside a box.
    pub fn around(path: &[Spot], [x, y, w, h]: [f32; 4]) -> Self {
        let first = path.first().copied().unwrap_or((20., 0.));
        let (mut lo, mut hi) = ((first.0, 0f32), (first.0, 0f32));
        for p in path {
            let d = turn(p.1 - first.1);
            lo = (lo.0.min(p.0), lo.1.min(d));
            hi = (hi.0.max(p.0), hi.1.max(d));
        }
        let k = (w / (hi.1 - lo.1).max(1.)).min(h / (hi.0 - lo.0).max(1.));
        Self {
            mid: (x + w / 2., y + h / 2.),
            at: ((lo.0 + hi.0) / 2., first.1 + (lo.1 + hi.1) / 2.),
            k: k.clamp(0.8, 5.),
        }
    }
    /// The land as dots over a card of this size.
    pub fn land(&self, c: &Canvas, (w, h): (f32, f32), col: u32) {
        let key = [self.mid.0, self.mid.1, self.at.0, self.at.1, self.k, w, h];
        let mut id: Vec<u32> = key.iter().map(|v| v.to_bits()).collect();
        id.extend([col, 0x1a9d]);
        c.layer(&id, |c| {
            let r = 1.36 * self.k;
            for (i, row) in LAND.iter().enumerate() {
                for (j, _) in row.bytes().enumerate().filter(|(_, b)| *b == b'#') {
                    let spot = (80. - 4. * i as f32, -178. + 4. * j as f32);
                    let (x, y) = self.place(spot);
                    if x > -r && y > -r && x < w + r && y < h + r {
                        c.dot(x, y, r, col);
                    }
                }
            }
        });
    }
}
fn vector((lat, lon): Spot) -> [f32; 3] {
    let (a, b) = (lat.to_radians(), lon.to_radians());
    [a.cos() * b.cos(), a.cos() * b.sin(), a.sin()]
}
fn angle(a: Spot, b: Spot) -> f32 {
    let (p, q) = (vector(a), vector(b));
    let dot = p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let gap: f32 = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f32>().sqrt();
    // The arc cosine is blind to small angles.
    if dot > 0.99 {
        2. * (gap / 2.).min(1.).asin()
    } else {
        dot.clamp(-1., 1.).acos()
    }
}
/// Kilometers over the ground.
pub fn far(a: Spot, b: Spot) -> f32 {
    angle(a, b) * 6371.
}
/// A point on the shortest way from `a` to `b`.
pub fn between(a: Spot, b: Spot, u: f32) -> Spot {
    let (p, q) = (vector(a), vector(b));
    let all = angle(a, b);
    if !(0.0001..PI - 0.001).contains(&all) {
        return if u < 0.5 { a } else { b };
    }
    let (m, n) = (
        ((1. - u) * all).sin() / all.sin(),
        (u * all).sin() / all.sin(),
    );
    let v: [f32; 3] = std::array::from_fn(|i| p[i] * m + q[i] * n);
    let flat = v[0].hypot(v[1]);
    (v[2].atan2(flat).to_degrees(), v[1].atan2(v[0]).to_degrees())
}
pub fn path(a: Spot, b: Spot, n: usize) -> Vec<Spot> {
    (0..=n)
        .map(|i| between(a, b, i as f32 / n as f32))
        .collect()
}
/// A line over the map. It ends at the edge of the world and goes on at the other side.
pub fn trace(c: &Canvas, map: &Map, all: &[Spot], width: f32, col: u32) {
    let pts: Vec<_> = all.iter().map(|p| map.place(*p)).collect();
    let mut from = 0;
    for i in 1..=pts.len() {
        if i == pts.len() || (pts[i].0 - pts[i - 1].0).abs() > 180. * map.k {
            if i - from > 1 {
                c.stroke(&pts[from..i], width, col, false);
            }
            from = i;
        }
    }
}
/// A plane seen from above, flying toward `degrees`.
pub fn plane(c: &Canvas, x: f32, y: f32, size: f32, degrees: f32, col: u32) {
    const HALF: [(f32, f32); 10] = [
        (0., -10.),
        (1.5, -7.6),
        (1.5, -2.6),
        (9.6, 3.),
        (9.6, 5.),
        (1.5, 2.4),
        (1.1, 7.),
        (3.8, 9.),
        (3.8, 10.4),
        (0., 9.4),
    ];
    let k = size / 20.;
    let (s, q) = degrees.to_radians().sin_cos();
    let at = |(u, v): (f32, f32)| (x + (u * q - v * s) * k, y + (u * s + v * q) * k);
    let mut pts: Vec<_> = HALF.iter().map(|p| at(*p)).collect();
    pts.extend(HALF.iter().rev().map(|(u, v)| at((-u, *v))));
    c.poly(&pts, col);
}
/// Where the sun stands straight above, from the time alone.
pub fn sun(ts: i64) -> Spot {
    let days = ts as f64 / 86400. - 10957.5;
    let g = (357.529 + 0.985_600_28 * days).to_radians();
    let l = 280.459 + 0.985_647_36 * days;
    let long = (l + 1.915 * g.sin() + 0.02 * (2. * g).sin()).to_radians();
    let tilt = 23.439f64.to_radians();
    let lat = (tilt.sin() * long.sin()).asin();
    let ascension = (tilt.cos() * long.sin()).atan2(long.cos()).to_degrees();
    let sidereal = (18.697_374_558 + 24.065_709_824_419_08 * days).rem_euclid(24.) * 15.;
    (
        lat.to_degrees() as f32,
        turn((ascension - sidereal).rem_euclid(360.) as f32),
    )
}
/// The half of the world where it is night, with a soft edge.
pub fn night(c: &Canvas, map: &Map, (w, h): (f32, f32), ts: i64, col: u32) {
    let s = sun(ts);
    let v = vector(s);
    let key = [s.0, s.1, map.at.1, map.k, h, 7.25];
    let map = *map;
    c.keep(&key, [0., 0., w, h], move |x, y| {
        let lon = map.at.1 + (x - map.mid.0) / map.k;
        let lat = (map.at.0 - (y - map.mid.1) / map.k).clamp(-90., 90.);
        let p = vector((lat, lon));
        let up = p[0] * v[0] + p[1] * v[1] + p[2] * v[2];
        fade(col, smooth(0.08, -0.12, up))
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_world_is_round() {
        let (delhi, tokyo) = ((28.57, 77.1), (35.55, 139.78));
        assert!((far(delhi, tokyo) - 5850.).abs() < 60.);
        assert!(far(delhi, delhi) < 0.01);
        let mid = between(delhi, tokyo, 0.5);
        assert!((far(delhi, mid) - far(mid, tokyo)).abs() < 5.);
        // Across the date line the way stays short.
        let v = path((37.6, -122.4), (35.5, 139.8), 20);
        let m = Map::around(&v, [0., 0., 300., 100.]);
        assert!(v.iter().all(|p| (-1.0..301.).contains(&m.place(*p).0)));
    }
    #[test]
    fn the_sun_is_where_the_almanac_says() {
        // What wheretheiss.at reports for 28 December 2026, 04:26:32 UTC.
        let (lat, lon) = sun(1_798_431_992);
        assert!(
            (lat + 23.28).abs() < 0.1 && (lon - 113.71).abs() < 0.4,
            "{lat} {lon}"
        );
    }
}
