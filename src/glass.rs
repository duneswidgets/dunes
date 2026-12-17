//! Frosted glass made by hand. Windows' own blur turns into a flat color on many PCs, so
//! Dunes softens what is behind the pane itself. The picture stays in memory, is never
//! written anywhere, and is released when the pane closes.
use crate::{draw::*, sky::hash};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

/// The screen is sampled at a quarter of its size. Blur hides the difference.
const STEP: i32 = 4;
pub struct Behind {
    small: Canvas,
    at: RECT,
}
impl Behind {
    /// Look at part of the screen. Call this while the pane is hidden.
    pub unsafe fn look(at: RECT) -> Self {
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        let small = Canvas::new((w / STEP).max(1), (h / STEP).max(1), 1.);
        let screen = GetDC(std::ptr::null_mut());
        SetStretchBltMode(small.dc, HALFTONE);
        SetBrushOrgEx(small.dc, 0, 0, std::ptr::null_mut());
        StretchBlt(
            small.dc,
            0,
            0,
            small.width,
            small.height,
            screen,
            at.left,
            at.top,
            w,
            h,
            SRCCOPY,
        );
        ReleaseDC(std::ptr::null_mut(), screen);
        GdiFlush();
        Self::of(small, at)
    }
    /// Soften a picture that is already a quarter of its final size.
    pub fn of(small: Canvas, at: RECT) -> Self {
        small.flush();
        let (w, h) = (small.width as usize, small.height as usize);
        let px = unsafe { std::slice::from_raw_parts_mut(small.bits, w * h * 4) };
        // Three box passes come close to a Gaussian, about 11 logical pixels wide.
        for _ in 0..3 {
            for y in 0..h {
                smear(px, y * w * 4, 4, w, 3);
            }
            for x in 0..w {
                smear(px, x * 4, w * 4, h, 3);
            }
        }
        Self { small, at }
    }
    /// The pane's share of the softened screen at full size, tinted and lightly grained.
    /// `pane` may reach past the sampled part, whose edge then continues.
    pub fn frost(&self, pane: RECT, s: f32, night: bool) -> Canvas {
        let out = Canvas::new(pane.right - pane.left, pane.bottom - pane.top, s);
        let (w, h) = (self.small.width, self.small.height);
        let src = unsafe { std::slice::from_raw_parts(self.small.bits, (w * h * 4) as usize) };
        let get = |x: i32, y: i32, c: usize| {
            src[((y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) * 4) as usize + c] as f32
        };
        let (ox, oy) = (pane.left - self.at.left, pane.top - self.at.top);
        let spot = |v: i32| {
            let q = (v as f32 + 0.5) / STEP as f32 - 0.5;
            (q.floor() as i32, q - q.floor())
        };
        // Text has to stay readable, so a backdrop far from the theme gets more tint.
        let (mut sum, mut n) = (0., 0.);
        for y in (0..out.height).step_by(16) {
            for x in (0..out.width).step_by(16) {
                let (a, b) = ((x + ox) / STEP, (y + oy) / STEP);
                sum += get(a, b, 0) * 0.11 + get(a, b, 1) * 0.59 + get(a, b, 2) * 0.3;
                n += 255.;
            }
        }
        let bright = sum / n;
        let (tint, k) = if night {
            ([34., 23., 20.], 0.36 + 0.3 * bright)
        } else {
            ([255., 250., 247.], 0.64 - 0.28 * bright)
        };
        for y in 0..out.height {
            let (b, v) = spot(y + oy);
            let row = unsafe {
                std::slice::from_raw_parts_mut(
                    out.bits.add((y * out.width * 4) as usize),
                    (out.width * 4) as usize,
                )
            };
            for (x, d) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (a, u) = spot(x as i32 + ox);
                let mut c = [0f32; 3];
                for (i, c) in c.iter_mut().enumerate() {
                    let top = get(a, b, i) * (1. - u) + get(a + 1, b, i) * u;
                    let low = get(a, b + 1, i) * (1. - u) + get(a + 1, b + 1, i) * u;
                    *c = top * (1. - v) + low * v;
                }
                let grey = c[0] * 0.11 + c[1] * 0.59 + c[2] * 0.3;
                let grain = (hash((y * out.width) as u32 + x as u32) - 0.5) * 5.;
                for i in 0..3 {
                    // Glass gathers color, so saturation goes up before the tint.
                    let rich = grey + (c[i] - grey) * 1.45;
                    d[i] = (rich + (tint[i] - rich) * k + grain).clamp(0., 255.) as u8;
                }
                d[3] = 255;
            }
        }
        out
    }
}
/// One running-average pass over a line of BGRA pixels.
fn smear(px: &mut [u8], start: usize, step: usize, len: usize, r: usize) {
    let line: Vec<[u8; 3]> = (0..len)
        .map(|i| {
            let p = start + i * step;
            [px[p], px[p + 1], px[p + 2]]
        })
        .collect();
    let at = |i: isize| line[i.clamp(0, len as isize - 1) as usize];
    let r = r as isize;
    let mut sum = [0i32; 3];
    for i in -r..=r {
        for (s, v) in sum.iter_mut().zip(at(i)) {
            *s += v as i32;
        }
    }
    for i in 0..len as isize {
        let p = start + i as usize * step;
        for c in 0..3 {
            px[p + c] = (sum[c] / (2 * r as i32 + 1)) as u8;
            sum[c] += at(i + r + 1)[c] as i32 - at(i - r)[c] as i32;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blur_keeps_flat_color_and_spreads_edges() {
        let mut flat = vec![90u8; 20 * 4];
        smear(&mut flat, 0, 4, 20, 3);
        assert!(flat.iter().all(|v| *v == 90));
        let mut edge: Vec<u8> = (0..20)
            .flat_map(|i| [if i < 10 { 0 } else { 210 }; 4])
            .collect();
        smear(&mut edge, 0, 4, 20, 3);
        assert!(edge[0] == 0 && edge[19 * 4] == 210);
        assert!((60..150).contains(&edge[10 * 4 - 4]));
    }
}
