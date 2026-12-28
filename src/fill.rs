//! The few fills that cost the most, done by hand. GDI+ spends most of a frame on
//! gradients and soft light, so these write straight into the surface instead.
//! Pixels are premultiplied BGRA.
use std::{arch::x86_64::*, cell::RefCell};

pub type Px = [u8; 4];
/// A plain part of a surface, with the transform that leads there.
pub struct Area<'a> {
    pub px: &'a mut [Px],
    pub stride: usize,
    /// Left, top, right and bottom of the visible pixels.
    pub clip: [i32; 4],
    /// Device position of the logical origin, and the scale.
    pub at: [f32; 3],
}
/// Source color, premultiplied, ready to lie over a pixel.
#[derive(Clone, Copy, PartialEq)]
struct Ink([u32; 4], u32);
fn ink(c: u32, cover: f32) -> Ink {
    let a = (c >> 24) as f32 / 255. * cover.clamp(0., 1.);
    let part = |s: u32| (((c >> s) & 255) as f32 * a + 0.5) as u32;
    let alpha = (a * 255. + 0.5) as u32;
    Ink([part(0), part(8), part(16), alpha], 255 - alpha)
}
#[inline(always)]
fn lay(p: &mut Px, k: Ink) {
    for (d, s) in p.iter_mut().zip(k.0) {
        let v = *d as u32 * k.1 + 128;
        *d = (s + ((v + (v >> 8)) >> 8)).min(255) as u8;
    }
}
/// One premultiplied pixel over another.
pub fn lay_px(p: &mut Px, s: Px) {
    lay(p, Ink(s.map(u32::from), 255 - s[3] as u32));
}
fn lay_run(row: &mut [Px], k: Ink) {
    match k.1 {
        0 => row.fill(k.0.map(|v| v as u8)),
        255 => (),
        _ => {
            let rest = row.len() / 4 * 4;
            // SAFETY: SSE2 is part of every x86-64 processor, and `as_chunks` bounds the access.
            unsafe { veil(&mut row[..rest], k) };
            row[rest..].iter_mut().for_each(|p| lay(p, k));
        }
    }
}
unsafe fn veil(row: &mut [Px], k: Ink) {
    let zero = _mm_setzero_si128();
    let add = _mm_set1_epi32(i32::from_le_bytes(k.0.map(|v| v as u8)));
    let keep = _mm_set1_epi16(k.1 as i16);
    let round = _mm_set1_epi16(128);
    let part = |d| {
        let v = _mm_add_epi16(_mm_mullo_epi16(d, keep), round);
        _mm_srli_epi16(_mm_add_epi16(v, _mm_srli_epi16(v, 8)), 8)
    };
    for four in row.as_chunks_mut::<4>().0 {
        let at = four.as_mut_ptr().cast::<__m128i>();
        let d = _mm_loadu_si128(at);
        let lo = part(_mm_unpacklo_epi8(d, zero));
        let hi = part(_mm_unpackhi_epi8(d, zero));
        _mm_storeu_si128(at, _mm_adds_epu8(_mm_packus_epi16(lo, hi), add));
    }
}
/// Lay four premultiplied pixels over four others.
#[inline(always)]
fn lay_four(to: &mut [Px; 4], from: &[Px; 4]) {
    // SAFETY: SSE2 is part of every x86-64 processor, and both sides are 16 bytes.
    unsafe {
        let zero = _mm_setzero_si128();
        let solid = _mm_set1_epi32(0xff000000u32 as i32);
        let at = to.as_mut_ptr().cast::<__m128i>();
        let s = _mm_loadu_si128(from.as_ptr().cast());
        let a = _mm_and_si128(s, solid);
        if _mm_movemask_epi8(_mm_cmpeq_epi32(a, solid)) == 0xffff {
            return _mm_storeu_si128(at, s);
        }
        if _mm_movemask_epi8(_mm_cmpeq_epi32(a, zero)) == 0xffff {
            return;
        }
        let d = _mm_loadu_si128(at);
        let full = _mm_set1_epi16(255);
        let round = _mm_set1_epi16(128);
        let part = |d: __m128i, s: __m128i| {
            let a = _mm_shufflehi_epi16(_mm_shufflelo_epi16(s, 0xff), 0xff);
            let v = _mm_add_epi16(_mm_mullo_epi16(d, _mm_sub_epi16(full, a)), round);
            _mm_srli_epi16(_mm_add_epi16(v, _mm_srli_epi16(v, 8)), 8)
        };
        let lo = part(_mm_unpacklo_epi8(d, zero), _mm_unpacklo_epi8(s, zero));
        let hi = part(_mm_unpackhi_epi8(d, zero), _mm_unpackhi_epi8(s, zero));
        _mm_storeu_si128(at, _mm_adds_epu8(_mm_packus_epi16(lo, hi), s));
    }
}
/// Color at `t` between stops, as GDI+ blends them.
pub fn along(stops: &[(f32, u32)], t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let i = stops
        .iter()
        .position(|s| s.0 >= t)
        .unwrap_or(stops.len() - 1);
    if i == 0 {
        return stops[0].1;
    }
    let ((a, x), (b, y)) = (stops[i - 1], stops[i]);
    crate::draw::mix(x, y, if b > a { (t - a) / (b - a) } else { 1. })
}
impl Area<'_> {
    /// A rectangle with a gradient along `angle` degrees.
    pub fn gradient(&mut self, [x, y, w, h]: [f32; 4], angle: f32, stops: &[(f32, u32)]) {
        let [ox, oy, s] = self.at;
        let [l, t, r, b] = self.clip;
        let (fx0, fx1) = (ox + x * s, ox + (x + w) * s);
        let (fy0, fy1) = (oy + y * s, oy + (y + h) * s);
        let (x0, x1) = ((fx0.round() as i32).max(l), (fx1.round() as i32).min(r));
        let (y0, y1) = ((fy0.floor() as i32).max(t), (fy1.ceil() as i32).min(b));
        if x1 <= x0 {
            return;
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        let level = angle == 90.;
        // The angle follows the shape of the rectangle, as GDI+ scales it.
        let (cos, sin) = (cos / (w + 1.), sin / (h + 1.));
        let long = ((w + 1.) * cos).abs() + ((h + 1.) * sin).abs();
        let table: Vec<Px> = if level {
            vec![]
        } else {
            (0..512)
                .map(|i| pixel(along(stops, i as f32 / 511.)))
                .collect()
        };
        for py in y0..y1 {
            let row = py as usize * self.stride;
            let row = &mut self.px[row + x0 as usize..row + x1 as usize];
            let cover = ((py + 1) as f32).min(fy1) - (py as f32).max(fy0);
            let v = (py as f32 + 0.5 - oy) / s;
            if level {
                lay_run(
                    row,
                    ink(along(stops, (v - y + 0.5) / (h + 1.)), cover.min(1.)),
                );
                continue;
            }
            let start = (x0 as f32 + 0.5 - ox) / s - (x + w / 2.);
            let base = ((start * cos + (v - y - h / 2.) * sin) / long + 0.5) * 511.;
            let step = cos / s / long * 511.;
            // Fixed point, a step to the right at a time.
            let (mut f, step) = (((base + 0.5) * 65536.) as i32, (step * 65536.) as i32);
            let mut next = || {
                let k = table[(f >> 16).clamp(0, 511) as usize];
                f += step;
                k
            };
            let (fours, rest) = row.as_chunks_mut::<4>();
            for four in fours {
                lay_four(four, &[next(), next(), next(), next()]);
            }
            for p in rest {
                lay_px(p, next());
            }
        }
    }
    /// A rectangle in one color, with soft edges.
    pub fn block(&mut self, [x, y, w, h]: [f32; 4], c: u32) {
        let [ox, oy, s] = self.at;
        let [l, t, r, b] = self.clip;
        let (fx0, fx1) = (ox + x * s + 0.5, ox + (x + w) * s + 0.5);
        let (fy0, fy1) = (oy + y * s + 0.5, oy + (y + h) * s + 0.5);
        let (x0, x1) = ((fx0.floor() as i32).max(l), (fx1.ceil() as i32).min(r));
        for py in (fy0.floor() as i32).max(t)..(fy1.ceil() as i32).min(b) {
            let up = (((py + 1) as f32).min(fy1) - (py as f32).max(fy0)).clamp(0., 1.);
            let row = &mut self.px[py as usize * self.stride..];
            let (mut a, mut b) = (x0, x1);
            if a < b && (a as f32) < fx0 {
                let k = ((a + 1) as f32).min(fx1) - fx0;
                lay_run(&mut row[a as usize..][..1], ink(c, up * k));
                a += 1;
            }
            if a < b && b as f32 > fx1 {
                lay_run(
                    &mut row[b as usize - 1..][..1],
                    ink(c, up * (fx1 - (b - 1) as f32)),
                );
                b -= 1;
            }
            if a < b {
                lay_run(&mut row[a as usize..b as usize], ink(c, up));
            }
        }
    }
    /// A small filled circle.
    pub fn dot(&mut self, x: f32, y: f32, radius: f32, c: u32) {
        let [ox, oy, s] = self.at;
        let [l, t, r, b] = self.clip;
        let (cx, cy, rd) = (ox + x * s, oy + y * s, radius * s);
        // Specks smaller than a pixel keep the weight of their true area.
        let weight = if rd < 0.5 {
            (3. * rd * rd / (rd + 0.5).powi(3)).min(1.)
        } else {
            1.
        };
        let c = crate::draw::fade(c, weight);
        let out = rd + 0.5;
        let solid = ink(c, 1.);
        for py in ((cy - out).floor() as i32).max(t)..((cy + out).ceil() as i32 + 1).min(b) {
            let dy = py as f32 - cy;
            let half = out * out - dy * dy;
            if half <= 0. {
                continue;
            }
            let half = half.sqrt();
            let x0 = ((cx - half).ceil() as i32).max(l);
            let x1 = ((cx + half).floor() as i32 + 1).min(r);
            if x0 >= x1 {
                continue;
            }
            let row = &mut self.px[py as usize * self.stride..];
            // The middle of the row is fully covered, only its ends are soft.
            let full = (rd - 0.5).max(0.).powi(2) - dy * dy;
            let full = if rd > 0.5 && full > 0. {
                full.sqrt()
            } else {
                -1.
            };
            let a = ((cx - full).ceil() as i32).clamp(x0, x1);
            let b = ((cx + full).floor() as i32 + 1).clamp(a, x1);
            lay_run(&mut row[a as usize..b as usize], solid);
            for px in (x0..a).chain(b..x1) {
                let dx = px as f32 - cx;
                let cover = out - (dx * dx + dy * dy).sqrt();
                lay(&mut row[px as usize], ink(c, cover));
            }
        }
    }
    /// Fill outlines with a vertical gradient from `y0` to `y1`, which mirrors beyond.
    /// They are painted as one shape, so all must run the same way around.
    pub fn outline(&mut self, all: &[&[(f32, f32)]], y0: f32, y1: f32, top: u32, bottom: u32) {
        /// Cover changes, and which sixty-fourth of each row has any. Both stay zeroed.
        type Sums = (Vec<f32>, Vec<u64>);
        thread_local! { static SUMS: RefCell<Sums> = const { RefCell::new((Vec::new(), Vec::new())) }; }
        let [ox, oy, s] = self.at;
        let [l, t, r, b] = self.clip;
        // GDI+ measures from the middle of a pixel. Matching it keeps shapes together.
        let dev = |p: &(f32, f32)| (ox + p.0 * s + 0.5, oy + p.1 * s + 0.5);
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in all.iter().flat_map(|p| p.iter()) {
            let (x, y) = dev(p);
            lo = [lo[0].min(x), lo[1].min(y)];
            hi = [hi[0].max(x), hi[1].max(y)];
        }
        let (t, b) = (t.max(lo[1].floor() as i32), b.min(hi[1].ceil() as i32));
        let (l, r) = (l.max(lo[0].floor() as i32), r.min(hi[0].ceil() as i32 + 1));
        if t >= b || l >= r {
            return;
        }
        let (w, h) = ((r - l) as usize, (b - t) as usize);
        let line = w + 2;
        let shift = (line as f32 / 64.).log2().ceil().max(0.) as u32;
        let span = (y1 - y0).max(1.) + 1.;
        SUMS.with_borrow_mut(|(sums, marks)| {
            if sums.len() < line * h {
                sums.resize(line * h, 0.);
            }
            if marks.len() < h {
                marks.resize(h, 0);
            }
            for pts in all {
                for (i, p) in pts.iter().enumerate() {
                    let (a, b) = (dev(p), dev(&pts[(i + 1) % pts.len()]));
                    let to = [
                        a.0 - l as f32,
                        a.1 - t as f32,
                        b.0 - l as f32,
                        b.1 - t as f32,
                    ];
                    edge(sums, marks, shift, line, h, to);
                }
            }
            for (j, sum) in sums.chunks_exact_mut(line).take(h).enumerate() {
                let mark = std::mem::take(&mut marks[j]);
                if mark == 0 {
                    continue;
                }
                let y = t as usize + j;
                let col = if top == bottom {
                    top
                } else {
                    let v = (y as f32 + 0.5 - oy) / s;
                    let k = ((v - y0 + 0.5) / span).rem_euclid(2.);
                    crate::draw::mix(top, bottom, if k > 1. { 2. - k } else { k })
                };
                let row = &mut self.px[y * self.stride + l as usize..][..w];
                let (mut i, mut acc) = (0, 0.);
                while i < w {
                    // Between two edges the cover stays the same. Skip to the next one.
                    let mut end = i;
                    while end < w && sum[end] == 0. {
                        let block = end >> shift;
                        if mark >> block & 1 == 0 {
                            let next = mark >> block;
                            end = match next {
                                0 => w,
                                _ => (block + next.trailing_zeros() as usize) << shift,
                            };
                        } else {
                            end += 1;
                        }
                    }
                    let end = end.min(w);
                    let cover = f32::min(f32::abs(acc), 1.);
                    if end > i && cover > 0.004 {
                        lay_run(
                            &mut row[i..end],
                            ink(col, if cover > 0.996 { 1. } else { cover }),
                        );
                    }
                    if end < w {
                        acc += sum[end];
                        let cover = f32::min(f32::abs(acc), 1.);
                        if cover > 0.004 {
                            lay(&mut row[end], ink(col, cover));
                        }
                    }
                    i = end + 1;
                }
                let mut left = mark;
                while left != 0 {
                    let k = left.trailing_zeros() as usize;
                    left &= left - 1;
                    sum[k << shift..((k + 1) << shift).min(line)].fill(0.);
                }
            }
        });
    }
    /// A line through points with round ends, `width` pixels of the screen wide. False when a corner is too sharp for this.
    pub fn trail(&mut self, pts: &[(f32, f32)], width: f32, c: u32) -> bool {
        // Pens measure in pixels of the screen, and thin ones are one pixel wide.
        let width = if width <= 1.5 { 1. } else { width };
        let half = width / self.at[2] / 2.;
        let mut p: Vec<(f32, f32)> = Vec::with_capacity(pts.len());
        for q in pts {
            let far = |o: &(f32, f32)| (o.0 - q.0).powi(2) + (o.1 - q.1).powi(2) > 1e-4;
            if p.last().is_none_or(far) {
                p.push(*q);
            }
        }
        if p.len() < 2 {
            return false;
        }
        let dir = |a: (f32, f32), b: (f32, f32)| {
            let (x, y) = (b.0 - a.0, b.1 - a.1);
            let n = (x * x + y * y).sqrt();
            (x / n, y / n)
        };
        let n = p.len();
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        for i in 0..n {
            let a = dir(p[i.max(1) - 1], p[i.max(1)]);
            let b = dir(p[i.min(n - 2)], p[i.min(n - 2) + 1]);
            let k = 1. + a.0 * b.0 + a.1 * b.1;
            if k < 1.4 {
                return false;
            }
            // The point where both sides of the bend meet.
            let (nx, ny) = (-(a.1 + b.1) / k * half, (a.0 + b.0) / k * half);
            left.push((p[i].0 + nx, p[i].1 + ny));
            right.push((p[i].0 - nx, p[i].1 - ny));
        }
        let end = |at: (f32, f32), d: (f32, f32)| -> [(f32, f32); 7] {
            std::array::from_fn(|i| {
                let (s, c) = (std::f32::consts::PI * i as f32 / 6.).sin_cos();
                let (u, v) = (c * half, s * half);
                (at.0 - d.1 * u + d.0 * v, at.1 + d.0 * u + d.1 * v)
            })
        };
        let last = end(p[n - 1], dir(p[n - 2], p[n - 1]));
        let first = end(p[0], dir(p[1], p[0]));
        let quads: Vec<[(f32, f32); 4]> = (1..n)
            .map(|i| [left[i - 1], left[i], right[i], right[i - 1]])
            .collect();
        let mut all: Vec<&[(f32, f32)]> = quads.iter().map(|q| &q[..]).collect();
        all.push(&last);
        all.push(&first);
        self.outline(&all, 0., 1., c, c);
        true
    }
    /// Soft round light. It only tints what is already painted.
    pub fn glow(&mut self, x: f32, y: f32, radius: f32, c: u32) {
        let [ox, oy, s] = self.at;
        let [l, t, r, b] = self.clip;
        let (cx, cy, rd) = (ox + x * s - 0.5, oy + y * s - 0.5, radius * s);
        let a = (c >> 24) as f32 * 256. / 255.;
        let k = 1. / (rd * rd);
        let y0 = ((cy - rd).ceil() as i32).max(t);
        let y1 = ((cy + rd).floor() as i32 + 1).min(b);
        for py in y0..y1 {
            let dy = py as f32 - cy;
            let half = (rd * rd - dy * dy).max(0.).sqrt();
            let x0 = ((cx - half).ceil() as i32).max(l);
            let x1 = ((cx + half).floor() as i32 + 1).min(r);
            if x0 >= x1 {
                continue;
            }
            let at = py as usize * self.stride;
            let row = &mut self.px[at + x0 as usize..at + x1 as usize];
            let base = 1. - dy * dy * k;
            let rest = row.len() / 4 * 4;
            // SAFETY: SSE2 is part of every x86-64 processor, and each step stays in `row`.
            unsafe { soft(&mut row[..rest], x0 as f32 - cx, base, k, a, c) };
            for (i, p) in row[rest..].iter_mut().enumerate() {
                let dx = x0 as f32 - cx + (rest + i) as f32;
                let f = (base - dx * dx * k).max(0.);
                tint(p, c, (a * f * f + 0.5) as u32);
            }
        }
    }
}
/// Mix a color into a painted pixel without changing its cover. `a` runs to 256.
#[inline(always)]
pub fn tint(p: &mut Px, c: u32, a: u32) {
    let cover = p[3] as u32;
    for (i, d) in p[..3].iter_mut().enumerate() {
        let col = ((c >> (8 * i)) & 255) * cover / 255;
        *d = ((*d as u32 * (256 - a) + col * a + 128) >> 8) as u8;
    }
}
/// `glow` for four pixels at a time.
unsafe fn soft(row: &mut [Px], start: f32, base: f32, k: f32, a: f32, c: u32) {
    let zero = _mm_setzero_si128();
    let solid = _mm_set1_epi32(0xff000000u32 as i32);
    let col = _mm_unpacklo_epi8(_mm_set1_epi32((c | 0xff000000) as i32), zero);
    let full = _mm_set1_epi16(256);
    let round = _mm_set1_epi16(128);
    let mut dx = _mm_add_ps(_mm_set1_ps(start), _mm_setr_ps(0., 1., 2., 3.));
    for four in row.as_chunks_mut::<4>().0 {
        let f = _mm_sub_ps(
            _mm_set1_ps(base),
            _mm_mul_ps(_mm_mul_ps(dx, dx), _mm_set1_ps(k)),
        );
        let f = _mm_max_ps(f, _mm_setzero_ps());
        let v = _mm_cvtps_epi32(_mm_mul_ps(_mm_mul_ps(f, f), _mm_set1_ps(a)));
        dx = _mm_add_ps(dx, _mm_set1_ps(4.));
        let at = four.as_mut_ptr().cast::<__m128i>();
        let d = _mm_loadu_si128(at);
        if _mm_movemask_epi8(_mm_cmpeq_epi32(_mm_and_si128(d, solid), solid)) != 0xffff {
            let mut each = [0i32; 4];
            _mm_storeu_si128(each.as_mut_ptr().cast(), v);
            for (p, a) in four.iter_mut().zip(each) {
                tint(p, c, a as u32);
            }
            continue;
        }
        let v = _mm_or_si128(v, _mm_slli_epi32(v, 16));
        let part = |d: __m128i, a: __m128i| {
            let keep = _mm_mullo_epi16(d, _mm_sub_epi16(full, a));
            let add = _mm_mullo_epi16(col, a);
            _mm_srli_epi16(_mm_add_epi16(_mm_add_epi16(keep, add), round), 8)
        };
        let lo = part(_mm_unpacklo_epi8(d, zero), _mm_unpacklo_epi32(v, v));
        let hi = part(_mm_unpackhi_epi8(d, zero), _mm_unpackhi_epi32(v, v));
        _mm_storeu_si128(at, _mm_packus_epi16(lo, hi));
    }
}
/// Add one edge to a table of cover changes. Summed along a row they give the cover.
fn edge(
    sums: &mut [f32],
    marks: &mut [u64],
    shift: u32,
    line: usize,
    h: usize,
    [x0, y0, x1, y1]: [f32; 4],
) {
    // A point that is not a number has no place on the card.
    if y0 == y1 || !(x0 + y0 + x1 + y1).is_finite() {
        return;
    }
    let (dir, x0, y0, x1, y1) = if y0 < y1 {
        (1., x0, y0, x1, y1)
    } else {
        (-1., x1, y1, x0, y0)
    };
    let slope = (x1 - x0) / (y1 - y0);
    let right = (line - 2) as f32;
    let mut x = if y0 < 0. { x0 - y0 * slope } else { x0 };
    for y in y0.max(0.) as usize..h.min(y1.ceil().max(0.) as usize) {
        let dy = ((y + 1) as f32).min(y1) - (y as f32).max(y0);
        let next = x + slope * dy;
        let d = dy * dir;
        // Beyond either side only the height of the edge matters.
        let (a, b) = if x < next { (x, next) } else { (next, x) };
        let (a, b) = (a.clamp(0., right), b.clamp(0., right));
        x = next;
        let row = &mut sums[y * line..][..line];
        let (first, last) = (a.floor(), b.ceil());
        let i = first as usize;
        let n = (last as usize).max(i + 1);
        for block in i >> shift..=n >> shift {
            marks[y] |= 1 << block;
        }
        if last <= first + 1. {
            let mid = 0.5 * (a + b) - first;
            row[i] += d - d * mid;
            row[i + 1] += d * mid;
            continue;
        }
        let per = 1. / (b - a);
        let af = a - first;
        let begin = 0.5 * per * (1. - af) * (1. - af);
        let bf = b - last + 1.;
        let end = 0.5 * per * bf * bf;
        row[i] += d * begin;
        if n == i + 2 {
            row[i + 1] += d * (1. - begin - end);
        } else {
            let second = per * (1.5 - af);
            row[i + 1] += d * (second - begin);
            for v in &mut row[i + 2..n - 1] {
                *v += d * per;
            }
            let most = second + (n - i - 3) as f32 * per;
            row[n - 1] += d * (1. - most - end);
        }
        row[n] += d * end;
    }
}
/// Lay a premultiplied picture over an area at whole pixels.
pub fn stamp(to: &mut Area, src: &[Px], (w, h): (i32, i32), x: i32, y: i32) {
    let [l, t, r, b] = to.clip;
    let (x0, x1) = (x.max(l), (x + w).min(r));
    if x0 >= x1 {
        return;
    }
    for py in y.max(t)..(y + h).min(b) {
        let from = &src[((py - y) * w + x0 - x) as usize..][..(x1 - x0) as usize];
        let row = &mut to.px[py as usize * to.stride + x0 as usize..][..(x1 - x0) as usize];
        let (to, rest) = row.as_chunks_mut::<4>();
        let (from, end) = from.as_chunks::<4>();
        for (d, s) in to.iter_mut().zip(from) {
            lay_four(d, s);
        }
        for (d, s) in rest.iter_mut().zip(end) {
            lay_px(d, *s);
        }
    }
}

/// A straight color as a premultiplied pixel.
pub fn pixel(c: u32) -> Px {
    ink(c, 1.).0.map(|v| v as u8)
}
/// The points of a smooth curve through `p`, bent the way GDI+ does with a tension of 0.5.
pub fn curve(p: &[(f32, f32)], scale: f32) -> Vec<(f32, f32)> {
    let mut out = vec![p[0]];
    for i in 1..p.len() {
        let (a, b) = (p[i - 1], p[i]);
        let before = p[i.max(2) - 2];
        let after = p[(i + 1).min(p.len() - 1)];
        let pull = 0.5 / 3.;
        let u = (a.0 + (b.0 - before.0) * pull, a.1 + (b.1 - before.1) * pull);
        let v = (b.0 - (after.0 - a.0) * pull, b.1 - (after.1 - a.1) * pull);
        let long = ((b.0 - a.0).abs() + (b.1 - a.1).abs()) * scale;
        let n = (long / 3.).ceil().clamp(1., 24.) as i32;
        for j in 1..=n {
            let t = j as f32 / n as f32;
            let q = 1. - t;
            let (e, f, g, h) = (q * q * q, 3. * q * q * t, 3. * q * t * t, t * t * t);
            out.push((
                e * a.0 + f * u.0 + g * v.0 + h * b.0,
                e * a.1 + f * u.1 + g * v.1 + h * b.1,
            ));
        }
    }
    out
}
