//! Small, short-lived, premultiplied BGRA surfaces. GDI+ borrows the DIB until Drop.
use crate::fill::{self, Area, Px};
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::{null, null_mut},
};
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};

pub const INK: u32 = 0xff1c2029;
pub const SUB: u32 = 0xff626973;
pub const WHITE: u32 = 0xffffffff;
pub const ORANGE: u32 = 0xffff633d;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn startup() -> usize {
    unsafe {
        let mut token = 0;
        let opt = GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..Default::default()
        };
        assert_eq!(GdiplusStartup(&mut token, &opt, null_mut()), 0);
        token
    }
}
/// Linear blend of two ARGB colors.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let f = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t + 0.5) as u32) << s
    };
    f(0) | f(8) | f(16) | f(24)
}
/// Scale a color's opacity.
pub fn fade(c: u32, a: f32) -> u32 {
    ((((c >> 24) as f32 * a.clamp(0., 1.)) as u32) << 24) | (c & 0xffffff)
}
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Decelerating curve used by every entrance.
pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(4)
}
thread_local! {pub static NIGHT:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
thread_local! {
    static FONTS: RefCell<HashMap<(u8, u32), *mut GpFont>> = RefCell::new(HashMap::new());
}
/// Fonts are slow to look up, so every surface shares them.
fn font(size: f32, style: u8) -> *mut GpFont {
    FONTS.with_borrow_mut(|all| unsafe {
        if all.len() > 200 {
            for (_, f) in all.drain() {
                GdipDeleteFont(f);
            }
        }
        *all.entry((style, size.to_bits())).or_insert_with(|| {
            let mut family = null_mut();
            let mut font = null_mut();
            // Optical sizes of the Windows 11 typeface, then the classic one.
            let big = size >= 19.;
            let names = match (style, big) {
                (1, true) => ["Segoe UI Variable Display Semib", "Segoe UI Semibold"],
                (1, _) => ["Segoe UI Variable Text Semibold", "Segoe UI Semibold"],
                (3, _) => ["Segoe Fluent Icons", "Segoe MDL2 Assets"],
                (4, _) => ["Segoe UI Variable Display Light", "Segoe UI Light"],
                (5 | 10, _) => ["Georgia", "Times New Roman"],
                (6, _) => ["Bahnschrift SemiBold", "Segoe UI Semibold"],
                (8, _) => ["Bahnschrift", "Segoe UI"],
                (9, _) => ["Bahnschrift Light", "Segoe UI Light"],
                (7, _) => ["Segoe Print", "Segoe UI"],
                (_, true) => ["Segoe UI Variable Display", "Segoe UI"],
                _ => ["Segoe UI Variable Text", "Segoe UI"],
            };
            if names.iter().all(|name| {
                GdipCreateFontFamilyFromName(wide(name).as_ptr(), null_mut(), &mut family) != 0
            }) {
                GdipGetGenericFontFamilySansSerif(&mut family);
            }
            GdipCreateFont(
                family,
                size,
                if style == 2 || style == 10 { 1 } else { 0 },
                UnitPixel,
                &mut font,
            );
            GdipDeleteFontFamily(family);
            font
        })
    })
}
/// The Windows objects behind a canvas.
struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    g: *mut GpGraphics,
    image: *mut GpBitmap,
    size: (i32, i32),
    bits: *mut u8,
    format: *mut GpStringFormat,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteStringFormat(self.format);
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.image.cast());
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
impl Surface {
    fn new(width: i32, height: i32) -> Self {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: 40,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bmp.is_null());
            let old = SelectObject(dc, bmp);
            let mut image = null_mut();
            // PixelFormat32bppPARGB
            assert_eq!(
                GdipCreateBitmapFromScan0(
                    width,
                    height,
                    width * 4,
                    0xe200b,
                    bits.cast(),
                    &mut image
                ),
                0
            );
            let mut g = null_mut();
            assert_eq!(GdipGetImageGraphicsContext(image.cast(), &mut g), 0);
            GdipSetPageUnit(g, UnitPixel);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            let mut format = null_mut();
            // A copy of its own. The generic one is shared by the whole process.
            let mut shared = null_mut();
            GdipStringFormatGetGenericTypographic(&mut shared);
            GdipCloneStringFormat(shared, &mut format);
            assert!(!format.is_null());
            GdipSetStringFormatFlags(format, StringFormatFlagsNoWrap);
            GdipSetStringFormatLineAlign(format, StringAlignmentCenter);
            GdipSetStringFormatTrimming(format, StringTrimmingEllipsisCharacter);
            Self {
                dc,
                bmp,
                old,
                g,
                image,
                size: (width, height),
                bits: bits.cast(),
                format,
            }
        }
    }
}
type Words = (String, [u32; 5], u8, i32);
struct Caption {
    key: Words,
    px: Vec<Px>,
    size: (i32, i32),
    at: (i32, i32),
    color: u32,
    shaded: bool,
}
type Rim = ([i32; 3], [u32; 2], Vec<(u32, Px)>);
thread_local! {
    /// A few finished surfaces, so a moving card does not ask Windows for memory.
    static POOL: RefCell<Vec<Surface>> = const { RefCell::new(Vec::new()) };
    /// Captions with their shade, most recent first.
    static CAPTIONS: RefCell<Vec<Caption>> = const { RefCell::new(Vec::new()) };
    static RIMS: RefCell<Vec<Rim>> = const { RefCell::new(Vec::new()) };
}
/// A picture worth keeping between frames, such as the moon or a mountain range.
struct Kept {
    key: Vec<u32>,
    size: (i32, i32),
    at: (i32, i32),
    px: Vec<Px>,
}
/// All kept pictures together stay below this many pixels, about 6 MB.
const KEEP: usize = 1_500_000;
thread_local! {
    static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
    /// Layers that were painted once lately. Only a second time makes one worth keeping.
    static LATELY: RefCell<std::collections::VecDeque<Vec<u32>>> = const { RefCell::new(std::collections::VecDeque::new()) };
}
/// Show a kept picture. False when there is none for this key.
fn show(to: &mut Area, key: &[u32], x: i32, y: i32) -> bool {
    KEPT.with_borrow_mut(|all| {
        let Some(i) = all.iter().position(|e| e.key == key) else {
            return false;
        };
        // What is in use stays near the front.
        all[..=i].rotate_right(1);
        let e = &all[0];
        fill::stamp(to, &e.px, e.size, x + e.at.0, y + e.at.1);
        true
    })
}
fn keep(e: Kept) {
    KEPT.with_borrow_mut(|all| {
        all.insert(0, e);
        let mut sum = 0;
        let fits = |e: &&Kept| {
            sum += e.px.len();
            sum <= KEEP
        };
        let n = all.iter().take_while(fits).count();
        all.truncate(n.clamp(1, 96));
    });
}
/// The part of a picture that has ink: left, top, right and bottom.
fn inked(px: &[Px], w: i32, h: i32) -> [i32; 4] {
    let [mut l, mut t, mut r, mut b] = [w, h, 0, 0];
    for y in 0..h {
        for x in 0..w {
            if px[(y * w + x) as usize][3] != 0 {
                (l, r) = (l.min(x), r.max(x + 1));
                (t, b) = (t.min(y), y + 1);
            }
        }
    }
    [l, t, r.max(l), b.max(t)]
}
fn cut(px: &[Px], w: i32, [l, t, r, b]: [i32; 4]) -> Vec<Px> {
    let rows = (t..b).flat_map(|y| &px[(y * w + l) as usize..(y * w + r) as usize]);
    rows.copied().collect()
}
/// Let go of spare surfaces and captions when nothing is on screen.
pub fn relax() {
    POOL.take();
    CAPTIONS.take();
    RIMS.take();
    KEPT.take();
    LATELY.take();
}
/// Keep only the part of a caption that has ink.
fn trim(px: &[Px], w: i32, h: i32, key: Words, color: u32, shaded: bool) -> Caption {
    let part = inked(px, w, h);
    let [l, t, r, b] = part;
    Caption {
        key,
        px: cut(px, w, part),
        size: (r - l, b - t),
        at: (l, t),
        color,
        shaded,
    }
}
pub struct Canvas {
    pub dark: bool,
    /// Width of the card being painted, so its background reaches both edges.
    pub card: f32,
    /// The lettering of a world.
    pub realm: crate::model::Realm,
    /// What stirs behind the words. Painted once, after the first fill of the whole card.
    pub air: std::cell::Cell<Option<crate::worlds::Air>>,
    pub dc: HDC,
    g: *mut GpGraphics,
    image: *mut GpBitmap,
    pub width: i32,
    pub height: i32,
    pub bits: *mut u8,
    surface: Option<Surface>,
    /// Current origin and scale, with the GDI+ states below it.
    tf: RefCell<Vec<(u32, [f32; 3])>>,
    /// How many of those states turn, squash or clip to a curve, so only GDI+ can follow.
    odd: RefCell<Vec<u32>>,
    format: *mut GpStringFormat,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        let Some(s) = self.surface.take() else { return };
        if s.size.0 * s.size.1 > 300_000 {
            return;
        }
        // The thread may be ending, and then the surface simply goes.
        let _ = POOL.try_with(|p| {
            if let Result::Ok(mut p) = p.try_borrow_mut() {
                p.insert(0, s);
                p.truncate(6);
            }
        });
    }
}
impl Canvas {
    pub fn new(width: i32, height: i32, scale: f32) -> Self {
        let spare = POOL.with_borrow_mut(|p| {
            let i = p.iter().position(|s| s.size == (width, height))?;
            Some(p.remove(i))
        });
        let s = spare.unwrap_or_else(|| Surface::new(width, height));
        unsafe {
            GdiFlush();
            std::ptr::write_bytes(s.bits, 0, (width * height * 4) as usize);
            GdipResetClip(s.g);
            GdipResetWorldTransform(s.g);
            GdipSetInterpolationMode(s.g, InterpolationModeDefault);
            GdipScaleWorldTransform(s.g, scale, scale, MatrixOrderPrepend);
        }
        Self {
            dark: NIGHT.get(),
            card: 180.,
            realm: Default::default(),
            air: Default::default(),
            dc: s.dc,
            g: s.g,
            image: s.image,
            width,
            height,
            bits: s.bits,
            tf: RefCell::new(vec![(u32::MAX, [0., 0., scale])]),
            odd: RefCell::new(vec![]),
            format: s.format,
            surface: Some(s),
        }
    }
    /// The visible pixels for the fast fills, unless something turned or curved is active.
    fn area(&self) -> Option<Area<'_>> {
        if !self.odd.borrow().is_empty() {
            return None;
        }
        self.flush();
        let [ox, oy, s] = self.tf.borrow().last().unwrap().1;
        let mut v = RectF::default();
        unsafe {
            GdipGetVisibleClipBounds(self.g, &mut v);
        }
        Some(Area {
            px: unsafe {
                std::slice::from_raw_parts_mut(
                    self.bits.cast::<Px>(),
                    (self.width * self.height) as usize,
                )
            },
            stride: self.width as usize,
            clip: [
                ((ox + v.X * s).round() as i32).max(0),
                ((oy + v.Y * s).round() as i32).max(0),
                ((ox + (v.X + v.Width) * s).round() as i32).min(self.width),
                ((oy + (v.Y + v.Height) * s).round() as i32).min(self.height),
            ],
            at: [ox, oy, s],
        })
    }
    /// Whatever the active state does from here on, only GDI+ can follow it.
    fn bend(&self) {
        let id = self.tf.borrow().last().unwrap().0;
        self.odd.borrow_mut().push(id);
    }
    fn tone(&self, col: u32) -> u32 {
        if !self.dark {
            return col;
        }
        match col {
            INK => 0xfff3f5fb,
            SUB => 0xffb7c0d1,
            WHITE => 0xff2b303c,
            0xfffbfbfc | 0xfff4f5f7 => 0xff1d2029,
            0xffedeff3 => 0xff11141c,
            0xffebecf0 | 0xffe6e8ed => 0xff363b47,
            0xffdce0e6 | 0xffe4e6eb | 0xffececf2 => 0xff434855,
            0xfffefefe => 0xff40434e,
            0xffe4e4e6 => 0xff101217,
            0xff7855df => 0xffc1adff,
            0xffe9ffeb => 0xff213c36,
            0xffb9edc7 => 0xff142726,
            0xff24864e => 0xff6be998,
            0xffeef3ff => 0xff253859,
            0xffb5d6ff => 0xff16243b,
            0xff385acf => 0xff88bafa,
            0xffffeb97 => 0xff524529,
            0xffe3dcfb => 0xff45375f,
            0xff9599a0 => 0xffb4bdce,
            _ => col,
        }
    }
    /// The letters of a world in place of the usual ones, about as wide.
    fn face(&self, size: f32, style: u8) -> (f32, u8) {
        use crate::model::Realm;
        match (self.realm, style) {
            // Thin serifs break up in small print.
            (Realm::Print, 0) if size < 15. => (size, 0),
            (Realm::Print, 1 | 2) if size < 14. => (size, style),
            (Realm::Print, 0 | 4 | 6) => (size * 0.96, 5),
            (Realm::Print, 1 | 2) if size >= 17. => (size * 0.98, 5),
            (Realm::Print, 1 | 2) => (size * 0.9, 10),
            (Realm::Metro, 0) => (size, 8),
            (Realm::Metro, 1 | 2) => (size, 6),
            (Realm::Metro, 4) => (size, 9),
            _ => (size, style),
        }
    }
    /// Let the world in once the card has its ground.
    fn stir(&self, x: f32, y: f32, w: f32, h: f32, base: u32) {
        let Some(a) = self.air.get() else { return };
        if x > 0.5 || y > 0.5 || x + w < self.card - 0.5 || y + h < a.high - 0.5 || base >> 24 < 200
        {
            return;
        }
        self.air.set(None);
        if !a.quiet {
            crate::worlds::breathe(self, a, base);
        }
    }
    pub fn origin(&self) -> (f32, f32) {
        let [x, y, _] = self.tf.borrow().last().unwrap().1;
        (x, y)
    }
    /// Device pixels per logical pixel right now.
    pub fn zoom(&self) -> f32 {
        self.tf.borrow().last().unwrap().1[2]
    }
    pub fn flush(&self) {
        unsafe {
            GdipFlush(self.g, FlushIntentionSync);
        }
    }
    pub fn save(&self, x: f32, y: f32, scale: f32) -> u32 {
        unsafe {
            let mut state = 0;
            GdipSaveGraphics(self.g, &mut state);
            GdipTranslateWorldTransform(self.g, x, y, 0);
            GdipScaleWorldTransform(self.g, scale, scale, 0);
            let mut tf = self.tf.borrow_mut();
            let [a, b, s] = tf.last().unwrap().1;
            tf.push((state, [a + x * s, b + y * s, s * scale]));
            state
        }
    }
    pub fn restore(&self, state: u32) {
        unsafe {
            GdipRestoreGraphics(self.g, state);
            let mut tf = self.tf.borrow_mut();
            if let Some(i) = tf.iter().rposition(|t| t.0 == state) {
                tf.truncate(i.max(1));
            }
            let live = |id: &u32| tf.iter().any(|t| t.0 == *id);
            self.odd.borrow_mut().retain(live);
        }
    }
    fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
        unsafe {
            let mut p = null_mut();
            GdipCreatePath(0, &mut p);
            let d = (2. * r).min(w).min(h);
            if d <= 0. {
                GdipAddPathRectangle(p, x, y, w, h);
            } else {
                for (a, b, t) in [
                    (x, y, 180.),
                    (x + w - d, y, 270.),
                    (x + w - d, y + h - d, 0.),
                    (x, y + h - d, 90.),
                ] {
                    GdipAddPathArc(p, a, b, d, d, t, 90.);
                }
                GdipClosePathFigure(p);
            }
            p
        }
    }
    pub fn clip(&self, w: f32, h: f32, r: f32) {
        self.bend();
        unsafe {
            let p = Self::rounded(0., 0., w, h, r);
            GdipSetClipPath(self.g, p, CombineModeIntersect);
            GdipDeletePath(p);
        }
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        self.fill_rect(x, y, w, h, r, c);
        self.stir(x, y, w, h, c);
    }
    fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        if let Some(mut a) = self.area() {
            let c = self.tone(c);
            let r = r.min(w / 2.).min(h / 2.);
            if r <= 0. {
                return a.block([x, y, w, h], c);
            }
            if w <= 0. || h <= 0. {
                return;
            }
            let n = ((r * self.zoom()).sqrt() * 2.).ceil().clamp(3., 24.) as i32;
            let mut p = Vec::with_capacity(4 * n as usize + 4);
            let corners = [
                (x + r, y + r, 180.),
                (x + w - r, y + r, 270.),
                (x + w - r, y + h - r, 0.),
                (x + r, y + h - r, 90.),
            ];
            for (cx, cy, from) in corners {
                for i in 0..=n {
                    let t = (from + 90. * i as f32 / n as f32).to_radians();
                    p.push((cx + r * t.cos(), cy + r * t.sin()));
                }
            }
            return a.outline(&[&p], 0., 1., c, c);
        }
        unsafe {
            let p = Self::rounded(x, y, w, h, r);
            let mut b = null_mut();
            GdipCreateSolidFill(self.tone(c), &mut b);
            GdipFillPath(self.g, b.cast(), p);
            GdipDeleteBrush(b.cast());
            GdipDeletePath(p);
        }
    }
    pub fn grad(&self, w: f32, h: f32, r: f32, top: u32, bottom: u32) {
        self.fill_grad(w, h, r, top, bottom);
        self.stir(0., 0., w, h, mix(top, bottom, 0.5));
    }
    fn fill_grad(&self, w: f32, h: f32, r: f32, top: u32, bottom: u32) {
        unsafe {
            let p = Self::rounded(0., 0., w, h, r);
            let mut b = null_mut();
            GdipCreateLineBrushFromRect(
                &RectF {
                    X: 0.,
                    Y: -1.,
                    Width: w,
                    Height: h + 2.,
                },
                self.tone(top),
                self.tone(bottom),
                LinearGradientModeVertical,
                WrapModeTileFlipXY,
                &mut b,
            );
            GdipFillPath(self.g, b.cast(), p);
            GdipDeleteBrush(b.cast());
            GdipDeletePath(p);
        }
    }
    /// A gradient through any number of stops, along `angle` degrees (90 is down).
    pub fn blend(&self, x: f32, y: f32, w: f32, h: f32, r: f32, angle: f32, stops: &[(f32, u32)]) {
        self.fill_blend(x, y, w, h, r, angle, stops);
        self.stir(x, y, w, h, mix(stops[0].1, stops[stops.len() - 1].1, 0.5));
    }
    fn fill_blend(&self, x: f32, y: f32, w: f32, h: f32, r: f32, angle: f32, stops: &[(f32, u32)]) {
        if r <= 0. {
            let fill = |c: &Canvas| {
                if let Some(mut a) = c.area() {
                    a.gradient([x, y, w, h], angle, stops);
                }
            };
            if self.area().is_some() {
                if angle == 90. {
                    return fill(self);
                }
                let mut key: Vec<_> = [x, y, w, h, angle].map(f32::to_bits).into();
                key.extend(stops.iter().flat_map(|s| [s.0.to_bits(), s.1]));
                return self.layer(&key, fill);
            }
        }
        unsafe {
            let p = Self::rounded(x, y, w, h, r);
            let b = Self::ramp(x, y, w, h, angle, stops);
            GdipFillPath(self.g, b.cast(), p);
            GdipDeleteBrush(b.cast());
            GdipDeletePath(p);
        }
    }
    fn ramp(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        angle: f32,
        stops: &[(f32, u32)],
    ) -> *mut GpLineGradient {
        unsafe {
            let mut b = null_mut();
            GdipCreateLineBrushFromRectWithAngle(
                &RectF {
                    X: x - 0.5,
                    Y: y - 0.5,
                    Width: w + 1.,
                    Height: h + 1.,
                },
                stops[0].1,
                stops[stops.len() - 1].1,
                angle,
                1,
                WrapModeTileFlipXY,
                &mut b,
            );
            let colors: Vec<u32> = stops.iter().map(|s| s.1).collect();
            let at: Vec<f32> = stops.iter().map(|s| s.0).collect();
            GdipSetLinePresetBlend(b, colors.as_ptr(), at.as_ptr(), stops.len() as i32);
            b
        }
    }
    /// A hairline that catches light at the top, like the rim of a glass card.
    pub fn rim(&self, w: f32, h: f32, r: f32, top: u32, bottom: u32) {
        let [ox, oy, s] = self.tf.borrow().last().unwrap().1;
        let size = [self.width, self.height, (s * 1000.) as i32];
        let whole = ox == 0. && oy == 0. && (w * s - self.width as f32).abs() < 1.5;
        if !whole || !self.odd.borrow().is_empty() {
            return self.draw_rim(w, h, r, top, bottom);
        }
        self.flush();
        RIMS.with_borrow_mut(|all| {
            let key = (size, [top, bottom]);
            if !all.iter().any(|e| (e.0, e.1) == key) {
                let c = Canvas::new(self.width, self.height, s);
                c.draw_rim(w, h, r, top, bottom);
                c.flush();
                let n = (self.width * self.height) as usize;
                let px = unsafe { std::slice::from_raw_parts(c.bits.cast::<Px>(), n) };
                let ink = px.iter().enumerate().filter(|p| p.1[3] != 0);
                all.truncate(7);
                all.insert(
                    0,
                    (
                        size,
                        [top, bottom],
                        ink.map(|(i, p)| (i as u32, *p)).collect(),
                    ),
                );
            }
            let e = all.iter().find(|e| (e.0, e.1) == key).unwrap();
            for (i, p) in &e.2 {
                let d = unsafe { &mut *self.bits.cast::<Px>().add(*i as usize) };
                fill::lay_px(d, *p);
            }
        });
    }
    fn draw_rim(&self, w: f32, h: f32, r: f32, top: u32, bottom: u32) {
        unsafe {
            let p = Self::rounded(0.6, 0.6, w - 1.2, h - 1.2, r - 0.6);
            let b = Self::ramp(
                0.,
                0.,
                w,
                h,
                90.,
                &[(0., top), (0.45, bottom), (1., bottom)],
            );
            let mut pen = null_mut();
            GdipCreatePen2(b.cast(), 1.2, UnitPixel, &mut pen);
            GdipDrawPath(self.g, pen, p);
            GdipDeletePen(pen);
            GdipDeleteBrush(b.cast());
            GdipDeletePath(p);
        }
    }
    /// Fill a polygon with a vertical gradient.
    pub fn poly_grad(&self, pts: &[(f32, f32)], y0: f32, y1: f32, top: u32, bottom: u32) {
        if let Some(mut a) = self.area() {
            return a.outline(&[pts], y0, y1, top, bottom);
        }
        unsafe {
            let pts: Vec<_> = pts.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
            let b = Self::ramp(
                0.,
                y0,
                400.,
                (y1 - y0).max(1.),
                90.,
                &[(0., top), (1., bottom)],
            );
            GdipFillPolygon(
                self.g,
                b.cast(),
                pts.as_ptr(),
                pts.len() as i32,
                FillModeWinding,
            );
            GdipDeleteBrush(b.cast());
        }
    }
    /// Stroke through points, as one path with round joins.
    pub fn stroke(&self, pts: &[(f32, f32)], width: f32, c: u32, smooth: bool) {
        if pts.len() < 2 {
            return;
        }
        if let Some(mut a) = self.area() {
            let done = if smooth && pts.len() > 2 {
                a.trail(&fill::curve(pts, self.zoom()), width, c)
            } else {
                a.trail(pts, width, c)
            };
            if done {
                return;
            }
        }
        unsafe {
            let pts: Vec<_> = pts.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
            let p = Self::pen(c, width);
            GdipSetPenLineJoin(p, LineJoinRound);
            if smooth {
                GdipDrawCurve2(self.g, p, pts.as_ptr(), pts.len() as i32, 0.5);
            } else {
                GdipDrawLines(self.g, p, pts.as_ptr(), pts.len() as i32);
            }
            GdipDeletePen(p);
        }
    }
    pub fn ellipse(&self, x: f32, y: f32, rx: f32, ry: f32, c: u32) {
        unsafe {
            let mut b = null_mut();
            GdipCreateSolidFill(c, &mut b);
            GdipFillEllipse(self.g, b.cast(), x - rx, y - ry, rx * 2., ry * 2.);
            GdipDeleteBrush(b.cast());
        }
    }
    /// Rotate around a point until `restore`. Do not call `shade` or `glow` inside.
    pub fn spin(&self, x: f32, y: f32, degrees: f32) -> u32 {
        let st = self.save(x, y, 1.);
        self.bend();
        unsafe {
            GdipRotateWorldTransform(self.g, degrees, 0);
        }
        st
    }
    /// Squash vertically around a horizontal axis until `restore`.
    pub fn squash(&self, y: f32, k: f32) -> u32 {
        let st = self.save(0., y, 1.);
        self.bend();
        unsafe {
            GdipScaleWorldTransform(self.g, 1., k.max(0.001), 0);
            GdipTranslateWorldTransform(self.g, 0., -y, 0);
        }
        st
    }
    pub fn clip_box(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            GdipSetClipRect(self.g, x, y, w, h, CombineModeIntersect);
        }
    }
    /// A ring that changes color along its sweep.
    pub fn sweep(
        &self,
        x: f32,
        y: f32,
        r: f32,
        start: f32,
        sweep: f32,
        width: f32,
        a: u32,
        b: u32,
    ) {
        let n = (sweep.abs() / 5.).ceil().max(1.);
        let step = sweep / n;
        for i in 0..n as i32 {
            let k = i as f32 / (n - 1.).max(1.);
            self.arc(x, y, r, start + i as f32 * step, step, width, mix(a, b, k));
        }
    }
    /// Run a tiny pixel shader over a logical rectangle, painting only where the
    /// surface already has coverage. It returns a straight ARGB color per pixel.
    pub fn shade(&self, x: f32, y: f32, w: f32, h: f32, f: impl Fn(f32, f32) -> u32) {
        self.flush();
        let [ox, oy, s] = self.tf.borrow().last().unwrap().1;
        let x0 = ((ox + x * s).floor() as i32).clamp(0, self.width);
        let x1 = ((ox + (x + w) * s).ceil() as i32).clamp(0, self.width);
        let y0 = ((oy + y * s).floor() as i32).clamp(0, self.height);
        let y1 = ((oy + (y + h) * s).ceil() as i32).clamp(0, self.height);
        // Honor rectangular clips, which GDI+ reports in logical units.
        let mut view = RectF::default();
        unsafe {
            GdipGetVisibleClipBounds(self.g, &mut view);
        }
        let x0 = x0.max((ox + view.X * s).round() as i32);
        let x1 = x1.min((ox + (view.X + view.Width) * s).round() as i32);
        let y0 = y0.max((oy + view.Y * s).round() as i32);
        let y1 = y1.min((oy + (view.Y + view.Height) * s).round() as i32);
        if x1 <= x0 {
            return;
        }
        for py in y0..y1 {
            let row = unsafe {
                std::slice::from_raw_parts_mut(
                    self.bits.add(((py * self.width + x0) * 4) as usize),
                    ((x1 - x0) * 4) as usize,
                )
            };
            let v = (py as f32 + 0.5 - oy) / s;
            for (i, d) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                if d[3] == 0 {
                    continue;
                }
                let c = f(((x0 + i as i32) as f32 + 0.5 - ox) / s, v);
                let a = c >> 24;
                if a == 0 {
                    continue;
                }
                let cover = d[3] as u32;
                for (j, ch) in d[..3].iter_mut().enumerate() {
                    let col = ((c >> (8 * j)) & 255) * cover / 255;
                    *ch = ((col * a + *ch as u32 * (255 - a) + 127) / 255) as u8;
                }
            }
        }
    }
    /// Like `shade`, for a picture that changes rarely. It is painted again only when `key`
    /// differs, and moves in quarters of a pixel.
    pub fn keep(&self, key: &[f32], [x, y, w, h]: [f32; 4], f: impl Fn(f32, f32) -> u32) {
        let Some(mut area) = self.area() else {
            return self.shade(x, y, w, h, f);
        };
        let [ox, oy, s] = area.at;
        let (left, top) = (ox + x * s, oy + y * s);
        let part = |v: f32| (v.rem_euclid(1.) * 4.).floor() / 4.;
        let (fx, fy) = (part(left), part(top));
        let size = ((w * s).ceil() as i32 + 1, (h * s).ceil() as i32 + 1);
        let id: Vec<u32> = key
            .iter()
            .chain(&[fx, fy, s, w])
            .map(|v| v.to_bits())
            .collect();
        let (left, top) = (left.floor() as i32, top.floor() as i32);
        if show(&mut area, &id, left, top) {
            return;
        }
        let px = (0..size.0 * size.1)
            .map(|i| {
                let u = ((i % size.0) as f32 + 0.5 - fx) / s;
                let v = ((i / size.0) as f32 + 0.5 - fy) / s;
                fill::pixel(f(x + u, y + v))
            })
            .collect();
        keep(Kept {
            key: id.clone(),
            size,
            at: (0, 0),
            px,
        });
        show(&mut area, &id, left, top);
    }
    /// Paint something that looks the same for many frames. From the second time on it is
    /// copied. `key` must hold everything the picture depends on. No `glow` or `shade` inside,
    /// since they only tint what is below.
    pub fn layer(&self, key: &[u32], paint: impl Fn(&Canvas)) {
        let Some(mut area) = self.area() else {
            return paint(self);
        };
        let [ox, oy, s] = area.at;
        let place = [ox, oy, s].map(f32::to_bits);
        let size = [self.width as u32, self.height as u32, self.dark as u32];
        let id = [&place[..], &size, key].concat();
        if show(&mut area, &id, 0, 0) {
            return;
        }
        let again = LATELY.with_borrow_mut(|all| {
            let found = all.contains(&id);
            if !found {
                all.push_front(id.clone());
                all.truncate(96);
            }
            found
        });
        if !again {
            return paint(self);
        }
        let mut c = Canvas::new(self.width, self.height, 1.);
        c.dark = self.dark;
        let st = c.save(ox, oy, s);
        paint(&c);
        c.restore(st);
        c.flush();
        let (w, h) = (self.width, self.height);
        let px = unsafe { std::slice::from_raw_parts(c.bits.cast::<Px>(), (w * h) as usize) };
        let part = inked(px, w, h);
        let [l, t, r, b] = part;
        keep(Kept {
            key: id.clone(),
            size: (r - l, b - t),
            at: (l, t),
            px: cut(px, w, part),
        });
        show(&mut area, &id, 0, 0);
    }
    /// A picture from disk, within reason.
    pub fn from_file(path: &str, side: i32) -> Option<Canvas> {
        let m = std::fs::metadata(path).ok()?;
        if !m.is_file() || m.len() > 64 << 20 {
            return None;
        }
        Self::from_image(&std::fs::read(path).ok()?, side)
    }
    /// Decode an image and keep its centered square at `side` pixels.
    pub fn from_image(data: &[u8], side: i32) -> Option<Canvas> {
        Self::cut(data, side, side)
    }
    /// Decode an image and keep the largest centered part with the shape of `wide` by `high`.
    pub fn cut(data: &[u8], wide: i32, high: i32) -> Option<Canvas> {
        if data.is_empty() {
            return None;
        }
        unsafe {
            let stream =
                windows_sys::Win32::UI::Shell::SHCreateMemStream(data.as_ptr(), data.len() as u32);
            if stream.is_null() {
                return None;
            }
            let mut img = null_mut();
            let ok = GdipCreateBitmapFromStream(stream, &mut img) == 0;
            let (mut w, mut h) = (0u32, 0u32);
            if ok {
                GdipGetImageWidth(img.cast(), &mut w);
                GdipGetImageHeight(img.cast(), &mut h);
            }
            // A small file can claim a size that would fill the memory once unpacked.
            let fits = (1..=120_000_000).contains(&(w as u64 * h as u64));
            let c = fits.then(|| {
                let c = Canvas::new(wide, high, 1.);
                let k = (w as f32 / wide as f32).min(h as f32 / high as f32);
                let (a, b) = (wide as f32 * k, high as f32 * k);
                GdipSetInterpolationMode(c.g, InterpolationModeHighQualityBicubic);
                GdipDrawImageRectRect(
                    c.g,
                    img.cast(),
                    0.,
                    0.,
                    wide as f32,
                    high as f32,
                    (w as f32 - a) / 2.,
                    (h as f32 - b) / 2.,
                    a,
                    b,
                    UnitPixel,
                    null(),
                    0,
                    null_mut(),
                );
                c.flush();
                c
            });
            if ok {
                GdipDisposeImage(img.cast());
            }
            // IUnknown::Release is the third entry of every COM vtable.
            let vtable = *(stream as *mut *const usize);
            let release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
                std::mem::transmute(*vtable.add(2));
            release(stream);
            c
        }
    }
    /// The overall color, lifted a little so it can tint a card.
    pub fn average(&self) -> u32 {
        self.flush();
        let px = unsafe {
            std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize)
        };
        let mut sum = [0f32; 3];
        let mut total = 0.;
        for p in px.as_chunks::<4>().0.iter().step_by(7) {
            let (lo, hi) = (
                p[0].min(p[1]).min(p[2]) as f32,
                p[0].max(p[1]).max(p[2]) as f32,
            );
            let w = 8. + (hi - lo);
            for i in 0..3 {
                sum[i] += p[2 - i] as f32 * w;
            }
            total += w;
        }
        let rgb = sum.map(|v| v / total.max(1.));
        let k = (135. / rgb.iter().fold(1f32, |a, b| a.max(*b))).clamp(0.7, 2.4);
        rgb.iter()
            .fold(0xff, |a, v| (a << 8) | (v * k).min(255.) as u32)
    }
    /// Draw another surface into logical units, following any rotation.
    pub fn image(&self, src: &Canvas, x: f32, y: f32, w: f32, h: f32) {
        src.flush();
        unsafe {
            GdipSetInterpolationMode(self.g, InterpolationModeHighQualityBilinear);
            GdipDrawImageRect(self.g, src.image.cast(), x, y, w, h);
        }
    }
    /// A blurred rounded shape, written straight into an empty surface.
    pub fn shadow(&self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, strength: f32) {
        self.flush();
        let [ox, oy, s] = self.tf.borrow().last().unwrap().1;
        let (cx, cy) = (x + w / 2., y + h / 2.);
        // Nothing falls farther than the blur, so the rest of the surface is left alone.
        let span = |o: f32, from: f32, long: f32, end: i32| {
            let a = (o + (from - blur) * s).floor() as i32 - 1;
            let b = (o + (from + long + blur) * s).ceil() as i32 + 1;
            a.clamp(0, end)..b.clamp(0, end)
        };
        for py in span(oy, y, h, self.height) {
            let v = ((py as f32 + 0.5 - oy) / s - cy).abs() - (h / 2. - r);
            for px in span(ox, x, w, self.width) {
                let u = ((px as f32 + 0.5 - ox) / s - cx).abs() - (w / 2. - r);
                let d = u.max(v).min(0.) + (u.max(0.).powi(2) + v.max(0.).powi(2)).sqrt() - r;
                let k = smooth(blur, -blur, d) * strength;
                if k < 0.004 {
                    continue;
                }
                unsafe {
                    let p = self.bits.add(((py * self.width + px) * 4) as usize);
                    let a = (k * 255.) as u32;
                    for (i, col) in [40u32, 22, 12, 255].into_iter().enumerate() {
                        let old = *p.add(i) as u32;
                        *p.add(i) = ((col * a + old * (255 - a)) / 255) as u8;
                    }
                }
            }
        }
    }
    /// Trim to a rounded card with smooth corners. Clip paths in GDI+ are jagged.
    pub fn round_off(&self, w: f32, h: f32, r: f32) {
        self.flush();
        let [ox, oy, s] = self.tf.borrow().last().unwrap().1;
        let (cx, cy) = (w / 2., h / 2.);
        for y in 0..self.height {
            let v = ((y as f32 + 0.5 - oy) / s - cy).abs() - (cy - r);
            // Returns false once the pixel is fully inside the card.
            let trim = |x: i32| {
                let u = ((x as f32 + 0.5 - ox) / s - cx).abs() - (cx - r);
                let d = if u > 0. && v > 0. {
                    (u * u + v * v).sqrt() - r
                } else {
                    u.max(v) - r
                };
                let k = 0.5 - d * s;
                if k >= 1. {
                    return false;
                }
                let k = (k.max(0.) * 256.) as u32;
                unsafe {
                    let p = self.bits.add(((y * self.width + x) * 4) as usize);
                    for i in 0..4 {
                        *p.add(i) = ((*p.add(i) as u32 * k) >> 8) as u8;
                    }
                }
                true
            };
            let half = self.width / 2;
            let _ = (0..half).all(trim);
            let _ = (half..self.width).rev().all(trim);
        }
    }
    /// Soft light. The falloff is smooth at the center and at the edge.
    pub fn glow(&self, x: f32, y: f32, r: f32, c: u32) {
        let a = (c >> 24) as f32;
        let rgb = c & 0xffffff;
        if a < 1. || r <= 0. {
            return;
        }
        if let Some(mut a) = self.area() {
            return a.glow(x, y, r, c);
        }
        let k = 1. / (r * r);
        self.shade(x - r, y - r, r * 2., r * 2., |u, v| {
            let d = ((u - x) * (u - x) + (v - y) * (v - y)) * k;
            if d >= 1. {
                return 0;
            }
            let f = 1. - d;
            (((a * f * f) as u32) << 24) | rgb
        });
    }
    /// Alpha blend another surface at device pixels, with a constant opacity.
    pub fn over(&self, src: &Canvas, x: i32, y: i32, opacity: f32) {
        self.flush();
        src.flush();
        unsafe {
            AlphaBlend(
                self.dc,
                x,
                y,
                src.width,
                src.height,
                src.dc,
                0,
                0,
                src.width,
                src.height,
                BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: (opacity.clamp(0., 1.) * 255.) as u8,
                    AlphaFormat: AC_SRC_ALPHA as _,
                },
            );
        }
    }
    /// Copy part of a surface, given in its own pixels, into logical units.
    pub fn region(&self, src: &Canvas, from: [f32; 4], x: f32, y: f32, w: f32, h: f32) {
        src.flush();
        let [a, b, u, v] = from;
        unsafe {
            GdipDrawImageRectRect(
                self.g,
                src.image.cast(),
                x,
                y,
                w,
                h,
                a,
                b,
                u,
                v,
                UnitPixel,
                null(),
                0,
                null_mut(),
            );
        }
    }
    pub fn copy_from(&self, src: &Canvas) {
        self.flush();
        src.flush();
        unsafe {
            std::ptr::copy_nonoverlapping(
                src.bits,
                self.bits,
                (self.width * self.height.min(src.height) * 4) as usize,
            );
        }
    }
    pub fn wipe(&self) {
        self.flush();
        unsafe {
            std::ptr::write_bytes(self.bits, 0, (self.width * self.height * 4) as usize);
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: u32) {
        if let Some(mut a) = self.area() {
            return a.dot(x, y, r, self.tone(c));
        }
        unsafe {
            let mut b = null_mut();
            GdipCreateSolidFill(self.tone(c), &mut b);
            GdipFillEllipse(self.g, b.cast(), x - r, y - r, r * 2., r * 2.);
            GdipDeleteBrush(b.cast());
        }
    }
    fn pen(c: u32, width: f32) -> *mut GpPen {
        unsafe {
            let mut p = null_mut();
            GdipCreatePen1(c, width, UnitPixel, &mut p);
            GdipSetPenStartCap(p, LineCapRound);
            GdipSetPenEndCap(p, LineCapRound);
            p
        }
    }
    pub fn arc(&self, x: f32, y: f32, r: f32, start: f32, sweep: f32, width: f32, c: u32) {
        if let Some(mut a) = self.area() {
            // Steps of about three pixels look round.
            let long = sweep.abs().to_radians() * r * self.zoom();
            let n = (long / 3.).ceil().clamp(4., 400.) as i32;
            let pts: Vec<_> = (0..=n)
                .map(|i| {
                    let t = (start + sweep * i as f32 / n as f32).to_radians();
                    (x + r * t.cos(), y + r * t.sin())
                })
                .collect();
            if a.trail(&pts, width, self.tone(c)) {
                return;
            }
        }
        unsafe {
            let p = Self::pen(self.tone(c), width);
            GdipDrawArc(self.g, p, x - r, y - r, r * 2., r * 2., start, sweep);
            GdipDeletePen(p);
        }
    }
    pub fn line(&self, x: f32, y: f32, x2: f32, y2: f32, width: f32, c: u32) {
        if let Some(mut a) = self.area() {
            if a.trail(&[(x, y), (x2, y2)], width, self.tone(c)) {
                return;
            }
        }
        unsafe {
            let p = Self::pen(self.tone(c), width);
            GdipDrawLine(self.g, p, x, y, x2, y2);
            GdipDeletePen(p);
        }
    }
    pub fn poly(&self, pts: &[(f32, f32)], c: u32) {
        if let Some(mut a) = self.area() {
            let c = self.tone(c);
            return a.outline(&[pts], 0., 1., c, c);
        }
        unsafe {
            let pts: Vec<_> = pts.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
            let mut b = null_mut();
            GdipCreateSolidFill(self.tone(c), &mut b);
            GdipFillPolygon(
                self.g,
                b.cast(),
                pts.as_ptr(),
                pts.len() as i32,
                FillModeWinding,
            );
            GdipDeleteBrush(b.cast());
        }
    }
    pub fn text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        style: u8,
        c: u32,
        align: i32,
    ) {
        self.caption(s, x, y, w, size, style, c, align, false);
    }
    fn write(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, style: u8, c: u32, align: i32) {
        unsafe {
            if s.is_empty() {
                return;
            }
            let font = font(size, style);
            let mut b = null_mut();
            GdipCreateSolidFill(self.tone(c), &mut b);
            GdipSetStringFormatAlign(self.format, align);
            // Grid fitting keeps captions crisp. Headlines look better unhinted.
            GdipSetTextRenderingHint(
                self.g,
                if size * self.tf.borrow().last().unwrap().1[2] < 17. {
                    TextRenderingHintAntiAliasGridFit
                } else {
                    TextRenderingHintAntiAlias
                },
            );
            let area = RectF {
                X: x,
                Y: y - size,
                Width: w,
                Height: size * 2.,
            };
            let chars = wide(s);
            GdipDrawString(
                self.g,
                chars.as_ptr(),
                chars.len() as i32 - 1,
                font,
                &area,
                self.format,
                b.cast(),
            );
            GdipDeleteBrush(b.cast());
        }
    }
    /// Width of a single line, measured the way `text` lays it out.
    pub fn measure(&mut self, s: &str, size: f32, style: u8) -> f32 {
        let (size, style) = self.face(size, style);
        let font = font(size, style);
        let chars = wide(s);
        let area = RectF {
            X: 0.,
            Y: 0.,
            Width: 4000.,
            Height: size * 3.,
        };
        let mut out = area;
        unsafe {
            GdipSetStringFormatAlign(self.format, 0);
            GdipMeasureString(
                self.g,
                chars.as_ptr(),
                chars.len() as i32 - 1,
                font,
                &area,
                self.format,
                &mut out,
                null_mut(),
                null_mut(),
            );
        }
        out.Width
    }
    /// Text with a soft shade beneath it, for captions over scenery.
    pub fn cast(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, style: u8, c: u32, al: i32) {
        self.caption(s, x, y, w, size, style, c, al, true);
    }
    /// Words are painted once and kept, because most of them stay the same between frames.
    fn caption(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        style: u8,
        col: u32,
        al: i32,
        shaded: bool,
    ) {
        let (size, style) = self.face(size, style);
        let shade = |c: &mut Canvas, x: f32, y: f32| {
            let a = (col >> 24) as f32 / 255.;
            let soft = [(2., 0.10), (1.2, 0.15), (0.6, 0.18)];
            for (d, k) in soft.into_iter().filter(|_| shaded) {
                c.write(s, x, y + d, w, size, style, fade(0xff0a1430, k * a), al);
            }
            c.write(s, x, y, w, size, style, col, al);
        };
        let [ox, oy, z] = self.tf.borrow().last().unwrap().1;
        // Room above and below for tall letters and the shade.
        let (left, top) = (ox + (x - 4.) * z, oy + (y - size - 2.) * z);
        let (bw, bh) = (((w + 8.) * z) as i32 + 2, ((size * 2. + 8.) * z) as i32 + 2);
        // Round sizes let surfaces be used again for other words.
        let (bw, bh) = ((bw + 63) & !63, (bh + 15) & !15);
        if s.is_empty() || bw * bh > 160_000 {
            return shade(self, x, y);
        }
        let Some(mut area) = self.area() else {
            return shade(self, x, y);
        };
        let (fx, fy) = (left.rem_euclid(1.), top.rem_euclid(1.));
        let tone = self.tone(col);
        let bits = [w, size, z, fx, fy].map(f32::to_bits);
        let same = |k: &Words| k.1 == bits && k.2 == style && k.3 == al && k.0 == s;
        CAPTIONS.with_borrow_mut(|all| {
            let found = all
                .iter()
                .position(|e| e.color == tone && e.shaded == shaded && same(&e.key));
            let i = found.unwrap_or_else(|| {
                let mut c = Canvas::new(bw, bh, z);
                c.dark = self.dark;
                // Move by whole pixels only, so letters snap to the grid as they would in place.
                let home = c.save((ox - left.floor()) / z, (oy - top.floor()) / z, 1.);
                shade(&mut c, x, y);
                c.restore(home);
                c.flush();
                let px =
                    unsafe { std::slice::from_raw_parts(c.bits.cast::<Px>(), (bw * bh) as usize) };
                all.truncate(119);
                all.insert(
                    0,
                    trim(px, bw, bh, (s.into(), bits, style, al), tone, shaded),
                );
                0
            });
            // Keep what is in use near the front.
            let i = if i > 40 {
                let e = all.remove(i);
                all.insert(0, e);
                0
            } else {
                i
            };
            let e = &all[i];
            let (x, y) = (left.floor() as i32 + e.at.0, top.floor() as i32 + e.at.1);
            fill::stamp(&mut area, &e.px, e.size, x, y);
        });
    }
    pub fn label(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, style: u8, c: u32) {
        self.text(s, x, y, w, size, style, c, 0)
    }
    pub fn center(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, style: u8, c: u32) {
        self.text(s, x - w / 2., y, w, size, style, c, 1)
    }
    pub fn icon(&mut self, s: &str, x: f32, y: f32, size: f32, c: u32) {
        self.center(s, x, y, size * 1.7, size, 3, c)
    }
    pub fn artwork(&self, side: i32, pixels: &mut [u8]) {
        if !(1..=1024).contains(&side) || pixels.len() != (4 * side * side) as usize {
            return;
        }
        unsafe {
            let mut img = null_mut();
            if GdipCreateBitmapFromScan0(
                side,
                side,
                side * 4,
                0xe200b,
                pixels.as_mut_ptr(),
                &mut img,
            ) == 0
            {
                GdipDrawImageRect(self.g, img.cast(), 0., 0., 180., 180.);
                GdipDisposeImage(img.cast());
            }
        }
    }
    /// The picture as it is in memory, for a film.
    #[cfg(test)]
    pub fn raw(&self) -> &[u8] {
        self.flush();
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize) }
    }
    #[cfg(test)]
    pub fn png(&self, path: &str) {
        self.flush();
        let mut pixels = unsafe {
            std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize)
        }
        .to_vec();
        for p in pixels.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            let a = p[3] as u16;
            if a != 0 && a != 255 {
                for channel in &mut p[..3] {
                    *channel = ((*channel as u16 * 255) / a).min(255) as u8;
                }
            }
        }
        let mut encoder = png::Encoder::new(
            std::fs::File::create(path).unwrap(),
            self.width as _,
            self.height as _,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
}
