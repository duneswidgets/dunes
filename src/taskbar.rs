//! An optional button inside the Windows taskbar. It is a child window of the bar,
//! so it follows auto-hide and full-screen apps. No Explorer window is modified.
use crate::{draw::*, gallery, native::*, sky::Sky};
use chrono::Local;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Registry::*},
    UI::WindowsAndMessaging::*,
};

unsafe fn setting(name: &str, missing: u32) -> u32 {
    let (mut v, mut n) = (0u32, 4u32);
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
    let r = RegGetValueW(
        HKEY_CURRENT_USER,
        key.as_ptr(),
        wide(name).as_ptr(),
        RRF_RT_REG_DWORD,
        null_mut(),
        (&raw mut v).cast(),
        &mut n,
    );
    if r == 0 {
        v
    } else {
        missing
    }
}
pub struct Button {
    pub hwnd: HWND,
    pub hot: bool,
    pub down: bool,
    at: RECT,
    face: (bool, bool, bool, i64),
}
impl Default for Button {
    fn default() -> Self {
        Self {
            hwnd: null_mut(),
            hot: false,
            down: false,
            at: RECT::default(),
            face: (false, false, false, -1),
        }
    }
}
/// Where the button belongs, relative to the bar. None without a usable taskbar.
unsafe fn spot(bar: HWND, mode: u8) -> Option<(RECT, f32)> {
    let r = rect(bar);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if h < 20 || w < h * 4 {
        return None;
    }
    let s = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(bar) as f32 / 96.;
    let side = px(44., s);
    let centered = setting("TaskbarAl", 1) == 1;
    let x = if mode == 1 && centered {
        // Microsoft's own Widgets button uses this corner when it is on.
        if setting("TaskbarDa", 0) == 1 {
            px(172., s)
        } else {
            px(8., s)
        }
    } else {
        let tray = FindWindowExW(bar, null_mut(), wide("TrayNotifyWnd").as_ptr(), null());
        let edge = if tray.is_null() {
            w - px(260., s)
        } else {
            rect(tray).left - r.left
        };
        edge - side - px(4., s)
    };
    Some((
        RECT {
            left: x,
            top: 0,
            right: x + side,
            bottom: h,
        },
        s,
    ))
}
impl Button {
    /// Create, move or remove the button so it matches `mode`, then repaint if needed.
    pub unsafe fn sync(&mut self, mode: u8, open: bool) {
        let bar = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
        if mode == 0 || bar.is_null() {
            self.remove();
            return;
        }
        if !self.hwnd.is_null() && (IsWindow(self.hwnd) == 0 || GetParent(self.hwnd) != bar) {
            self.remove();
        }
        let Some((r, s)) = spot(bar, mode) else {
            self.remove();
            return;
        };
        if self.hwnd.is_null() {
            self.hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_NOPARENTNOTIFY,
                wide(BUTTON).as_ptr(),
                wide("Dunes widgets").as_ptr(),
                WS_CHILD,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                bar,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if self.hwnd.is_null() {
                return;
            }
            self.face.3 = -1;
        }
        let a = self.at;
        let moved = (a.left, a.top, a.right, a.bottom) != (r.left, r.top, r.right, r.bottom);
        let buried = !GetWindow(self.hwnd, GW_HWNDPREV).is_null();
        if moved || buried || IsWindowVisible(self.hwnd) == 0 {
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            self.at = r;
        }
        let face = (self.hot, self.down, open, Local::now().timestamp() / 60);
        if face != self.face || moved {
            self.face = face;
            self.paint(open, r.right - r.left, r.bottom - r.top, s);
        }
    }
    unsafe fn paint(&self, open: bool, w: i32, h: i32, s: f32) {
        let c = Canvas::new(w, h, s);
        let (lw, lh) = (w as f32 / s, h as f32 / s);
        // An almost invisible plate keeps every pixel clickable.
        c.rect(0., 0., lw, lh, 0., 0x02ffffff);
        let light = personal("SystemUsesLightTheme", false);
        let k = if self.down {
            0.1
        } else if self.hot {
            0.17
        } else if open {
            0.12
        } else {
            0.
        };
        let k = if light { k * 3.6 } else { k };
        if k > 0. {
            c.rect(2., lh / 2. - 20., lw - 4., 40., 6., fade(0xffffffff, k));
        }
        let size = if self.down { 24. } else { 27. };
        icon(&c, lw / 2. - size / 2., lh / 2. - size / 2. - 0.5, size);
        if open {
            c.rect(lw / 2. - 8., lh / 2. + 16.5, 16., 3., 1.5, 0xffff8a5c);
        }
        present(self.hwnd, &c, 255);
    }
    pub unsafe fn remove(&mut self) {
        if !self.hwnd.is_null() && IsWindow(self.hwnd) != 0 {
            DestroyWindow(self.hwnd);
        }
        *self = Self::default();
    }
}
/// People who turn off transparency effects get a solid pane.
pub unsafe fn transparency() -> bool {
    personal("EnableTransparency", true)
}
unsafe fn personal(name: &str, missing: bool) -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let r = RegGetValueW(
        HKEY_CURRENT_USER,
        key.as_ptr(),
        wide(name).as_ptr(),
        RRF_RT_REG_DWORD,
        null_mut(),
        (&raw mut v).cast(),
        &mut n,
    );
    if r == 0 {
        v == 1
    } else {
        missing
    }
}
/// The Dunes mark, wearing the sky of the current hour.
pub fn icon(c: &Canvas, x: f32, y: f32, size: f32) {
    let sky = Sky::local(&Local::now());
    if !sky.night {
        return gallery::mark(c, x, y, size);
    }
    let st = c.save(x, y, size / 36.);
    let [a, b, _] = sky.colors();
    c.blend(
        0.,
        0.,
        36.,
        36.,
        11.,
        80.,
        &[
            (0., mix(a, 0xff3b4fa8, 0.45)),
            (1., mix(b, 0xff8a6be0, 0.6)),
        ],
    );
    c.glow(23., 11., 13., 0x80dfe6ff);
    c.dot(23., 11., 4.8, 0xfff6f4ff);
    c.dot(9., 8., 1.1, 0xe0ffffff);
    c.dot(14., 14., 0.9, 0xa0ffffff);
    c.clip(36., 36., 11.);
    for (o, top, low) in [(0., 0xffb9a4f2, 0xff7f6ccb), (6.4, 0xffece4ff, 0xffb7a6ea)] {
        let mut p = vec![(0., 37.)];
        for i in 0..=36 {
            let v = i as f32;
            p.push((v, 21. + o + 4. * (v / 6. + o * 0.27).sin()));
        }
        p.push((36., 37.));
        c.poly_grad(&p, 17. + o, 37., top, low);
    }
    c.restore(st);
}
pub unsafe fn present(h: HWND, c: &Canvas, opacity: u8) {
    c.flush();
    UpdateLayeredWindow(
        h,
        null_mut(),
        null(),
        &SIZE {
            cx: c.width,
            cy: c.height,
        },
        c.dc,
        &POINT::default(),
        0,
        &BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: AC_SRC_ALPHA as _,
        },
        ULW_ALPHA,
    );
}
