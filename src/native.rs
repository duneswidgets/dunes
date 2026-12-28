//! Win32 boundaries. Synchronous callbacks never borrow App. Send work to the UI loop.
use crate::{draw::*, gallery, model::Tile, taskbar, widgets};
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    sync::atomic::{AtomicPtr, AtomicU32, Ordering::Relaxed},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::Threading::{
        CreateWaitableTimerExW, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
        TIMER_ALL_ACCESS,
    },
    System::{DataExchange::*, LibraryLoader::*, Memory::*, Power::*},
    UI::{
        Accessibility::*,
        Controls::{Dialogs::*, EM_SETLIMITTEXT},
        Shell::*,
        WindowsAndMessaging::*,
    },
};
pub const TRAY: u32 = WM_APP + 1;
pub const RECHECK: u32 = WM_APP + 2;
pub const HIDE: u32 = WM_APP + 3;
pub const OPEN: u32 = WM_APP + 4;
pub const RELOAD: u32 = WM_APP + 5;
pub const ANSWER: u32 = WM_APP + 6;
pub const DISPLAY: u32 = WM_APP + 7;
pub const LOCK: u32 = WM_APP + 8;
pub const REPOSITION: u32 = WM_APP + 9;
pub const WEATHER_READY: u32 = WM_APP + 10;
pub const MAIN: &str = "Dunes.Gallery.01";
pub const DESK: &str = "Dunes.Tile.01";
pub const PANEL: &str = "Dunes.Panel.01";
pub const BUTTON: &str = "Dunes.Button.01";
pub const POPUP: &str = "Dunes.Popup.01";
pub const SETUP: &str = "Dunes.Setup.01";
/// Text changed in the popup's field, and search results are ready.
pub const TYPED: u32 = WM_APP + 12;
pub const FOUND: u32 = WM_APP + 13;
/// An account or what it brought changed, and a message was sent or not.
pub const LINKED: u32 = WM_APP + 14;
pub const WROTE: u32 = WM_APP + 15;
/// The open popup and the colors of its text field.
pub static ASKING: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
pub static PAPER: AtomicU32 = AtomicU32::new(0);
pub static INKED: AtomicU32 = AtomicU32::new(0);
static HOME: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static RESTART: AtomicU32 = AtomicU32::new(0);
pub fn px(x: f32, s: f32) -> i32 {
    (x * s).round() as i32
}
pub unsafe fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    r
}
pub unsafe fn cursor() -> POINT {
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    p
}
pub unsafe fn work(p: POINT) -> RECT {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m);
    m.rcWork
}
pub fn fit(p: POINT, w: i32, h: i32, area: RECT) -> POINT {
    POINT {
        x: p.x.clamp(area.left, (area.right - w).max(area.left)),
        y: p.y.clamp(area.top, (area.bottom - h).max(area.top)),
    }
}
pub unsafe fn message(h: HWND, text: &str) {
    MessageBoxW(
        h,
        wide(text).as_ptr(),
        wide("Dunes").as_ptr(),
        MB_ICONWARNING,
    );
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let home = HOME.load(Relaxed);
    match m {
        WM_MOUSEACTIVATE if GetWindowLongW(h, GWL_STYLE) as u32 & WS_CHILD != 0 => {
            return MA_NOACTIVATE as isize
        }
        WM_CLOSE => {
            PostMessageW(h, HIDE, 0, 0);
            return 0;
        }
        WM_CTLCOLOREDIT => {
            let dc = w as HDC;
            let (fg, bg) = if h == ASKING.load(Relaxed) {
                (INKED.load(Relaxed), PAPER.load(Relaxed))
            } else if NIGHT.get() {
                (0x00fbf5f3, 0x00473b36)
            } else {
                (0x0029201c, 0x00f0eceb)
            };
            SetTextColor(dc, fg);
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_COMMAND if h == ASKING.load(Relaxed) && (w >> 16) as u32 == EN_CHANGE => {
            PostMessageW(home, TYPED, 0, 0);
        }
        WM_ERASEBKGND => return 1,
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE if h == home => {
            PostMessageW(home, REPOSITION, 0, 0);
        }
        WM_WTSSESSION_CHANGE => {
            PostMessageW(h, LOCK, w, 0);
        }
        WM_POWERBROADCAST if w == PBT_POWERSETTINGCHANGE as usize && l != 0 => {
            let p = &*(l as *const POWERBROADCAST_SETTING);
            PostMessageW(h, DISPLAY, p.Data[0] as usize, 0);
        }
        WM_ACTIVATE if h == home => {
            PostMessageW(h, RECHECK, 0, 0);
        }
        // A popup of the pane takes the focus without closing the pane.
        WM_ACTIVATE if w & 65535 == 0 && l != 0 && l as HWND == ASKING.load(Relaxed) => (),
        WM_ACTIVATE if w & 65535 == 0 && h != home && !home.is_null() => {
            PostMessageW(h, HIDE, 0, 0);
        }
        WM_TIMECHANGE | WM_POWERBROADCAST if h == home => {
            PostMessageW(h, RECHECK, 0, 0);
        }
        _ if m != 0 && m == RESTART.load(Relaxed) && h == home => {
            PostMessageW(h, RELOAD, 0, 0);
        }
        _ => (),
    }
    DefWindowProcW(h, m, w, l)
}
unsafe extern "system" fn event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    PostMessageW(HOME.load(Relaxed), RECHECK, 0, 0);
}
pub unsafe fn hooks(home: HWND) -> Vec<HWINEVENTHOOK> {
    HOME.store(home, Relaxed);
    RESTART.store(
        RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        Relaxed,
    );
    [
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_MINIMIZEEND,
        EVENT_SYSTEM_MOVESIZEEND,
        EVENT_SYSTEM_DESKTOPSWITCH,
    ]
    .into_iter()
    .map(|id| {
        SetWinEventHook(
            id,
            id,
            null_mut(),
            Some(event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    })
    .collect()
}
pub unsafe fn logo() -> HICON {
    let c = Canvas::new(64, 64, 1.);
    gallery::mark(&c, 0., 0., 64.);
    c.flush();
    let mask = CreateBitmap(64, 64, 1, 1, [0u8; 512].as_ptr().cast());
    let color = CreateBitmap(64, 64, 1, 32, c.bits.cast());
    let icon = CreateIconIndirect(&ICONINFO {
        fIcon: 1,
        hbmMask: mask,
        hbmColor: color,
        ..Default::default()
    });
    DeleteObject(mask);
    DeleteObject(color);
    icon
}
pub unsafe fn register(icon: HICON) {
    for name in [MAIN, DESK, PANEL, BUTTON, POPUP, SETUP] {
        let class = wide(name);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            hIcon: icon,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
}
// Attach above the icon list within Explorer's desktop. Never reparent or
// modify an Explorer window. On a replacement shell use a bottom popup.
pub unsafe fn desktop_view() -> HWND {
    for class in ["Progman", "WorkerW"] {
        let mut top = null_mut();
        loop {
            top = FindWindowExW(null_mut(), top, wide(class).as_ptr(), null());
            if top.is_null() {
                break;
            }
            let view = FindWindowExW(top, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
            if !view.is_null()
                && IsWindowVisible(view) != 0
                && !FindWindowExW(view, null_mut(), wide("SysListView32").as_ptr(), null())
                    .is_null()
            {
                return view;
            }
        }
    }
    null_mut()
}
pub unsafe fn place(h: HWND, mut p: POINT) {
    let parent = GetParent(h);
    if !parent.is_null() {
        ScreenToClient(parent, &mut p);
    }
    SetWindowPos(
        h,
        if parent.is_null() {
            HWND_BOTTOM
        } else {
            HWND_TOP
        },
        p.x,
        p.y,
        0,
        0,
        SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
}
pub unsafe fn window(name: &str, p: POINT, w: i32, h: i32) -> HWND {
    let (ex, style) = match name {
        MAIN | SETUP => (
            WS_EX_APPWINDOW,
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN,
        ),
        PANEL => (WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP),
        POPUP => (WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP | WS_CLIPCHILDREN),
        _ => (
            WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            WS_POPUP,
        ),
    };
    if name == DESK {
        let parent = desktop_view();
        if !parent.is_null() {
            let mut pt = p;
            ScreenToClient(parent, &mut pt);
            let child = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_NOPARENTNOTIFY,
                wide(DESK).as_ptr(),
                wide("Dunes").as_ptr(),
                WS_CHILD,
                pt.x,
                pt.y,
                w,
                h,
                parent,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if !child.is_null() {
                return child;
            }
        }
    }
    let hwnd = CreateWindowExW(
        ex,
        wide(name).as_ptr(),
        wide("Dunes").as_ptr(),
        style,
        p.x,
        p.y,
        w,
        h,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    assert!(!hwnd.is_null());
    if name != DESK {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            (&DWMWCP_ROUND as *const i32).cast(),
            4,
        );
    }
    hwnd
}
pub unsafe fn tray(window: HWND, icon: HICON, op: u32) -> bool {
    let mut n = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as _,
        hWnd: window,
        hIcon: icon,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        ..Default::default()
    };
    let tip = wide("Dunes • Left click for panel, right click for menu");
    n.szTip[..tip.len()].copy_from_slice(&tip);
    // Windows also asks for the icon after a change of scale, when it is still there.
    Shell_NotifyIconW(op, &n) != 0 || op == NIM_ADD && Shell_NotifyIconW(NIM_MODIFY, &n) != 0
}
/// How long nobody touched the mouse or keyboard, in milliseconds.
pub unsafe fn idle() -> u32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut v = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if GetLastInputInfo(&mut v) == 0 {
        return 0;
    }
    let now = windows_sys::Win32::System::SystemInformation::GetTickCount();
    now.wrapping_sub(v.dwTime)
}
/// Return memory that was freed, but that the heaps still hold, to Windows.
pub unsafe fn trim() {
    use windows_sys::Win32::System::{
        Memory::*, SystemServices::HEAP_OPTIMIZE_RESOURCES_INFORMATION,
    };
    let how = HEAP_OPTIMIZE_RESOURCES_INFORMATION {
        Version: 1,
        Flags: 0,
    };
    let size = size_of_val(&how);
    HeapSetInformation(
        null_mut(),
        HeapOptimizeResources,
        (&raw const how).cast(),
        size,
    );
}
pub unsafe fn blit(h: HWND, c: &Canvas, x: i32, y: i32) {
    c.flush();
    let dc = GetDC(h);
    BitBlt(dc, x, y, c.width, c.height, c.dc, 0, 0, SRCCOPY);
    ReleaseDC(h, dc);
}
pub unsafe fn draw_tile(
    h: HWND,
    t: &Tile,
    scale: f32,
    now: &chrono::DateTime<chrono::Local>,
    opacity: f32,
) {
    let c = widgets::card(t, scale, now);
    taskbar::present(h, &c, (opacity.clamp(0., 1.) * 255.) as u8);
}
/// The work area, minus the strip an auto-hidden taskbar slides into.
pub unsafe fn above_bar(p: POINT) -> RECT {
    let mut a = work(p);
    let mut m = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let bar = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
    if !bar.is_null() && GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m) != 0
    {
        let b = rect(bar);
        let high = b.bottom - b.top;
        if b.right - b.left > high && b.top > (m.rcMonitor.top + m.rcMonitor.bottom) / 2 {
            a.bottom = a.bottom.min(m.rcMonitor.bottom - high);
        }
    }
    a
}
pub fn size(t: &Tile, s: f32) -> (i32, i32) {
    (px(t.spec.wide(), s), px(t.spec.high(), s))
}

// Subtract the visible rectangles of higher windows, including multiple tiled apps.
// Skip the shell, non-rectangular transparent overlays and other virtual desktops.
pub unsafe fn exposed(h: HWND) -> bool {
    if IsWindowVisible(h) == 0 || IsIconic(h) != 0 || cloaked(h) {
        return false;
    }
    let r = rect(h);
    let remaining = CreateRectRgn(r.left, r.top, r.right, r.bottom);
    let cover = CreateRectRgn(0, 0, 0, 0);
    let mut above = GetAncestor(h, GA_ROOT);
    let mut visible = true;
    for _ in 0..1024 {
        above = GetWindow(above, GW_HWNDPREV);
        if above.is_null() {
            break;
        }
        if IsWindowVisible(above) == 0
            || IsIconic(above) != 0
            || GetWindowLongW(above, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0
        {
            continue;
        }
        let mut a = rect(above);
        if a.left >= r.right
            || a.top >= r.bottom
            || a.right <= r.left
            || a.bottom <= r.top
            || cloaked(above)
        {
            continue;
        }
        let mut name = [0; 64];
        let len = GetClassNameW(above, name.as_mut_ptr(), 64);
        let name = String::from_utf16_lossy(&name[..len as usize]);
        if matches!(
            name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            continue;
        }
        DwmGetWindowAttribute(
            above,
            DWMWA_EXTENDED_FRAME_BOUNDS as _,
            (&mut a as *mut RECT).cast(),
            size_of::<RECT>() as _,
        );
        SetRectRgn(cover, a.left, a.top, a.right, a.bottom);
        if CombineRgn(remaining, remaining, cover, RGN_DIFF) == NULLREGION {
            visible = false;
            break;
        }
    }
    DeleteObject(cover);
    DeleteObject(remaining);
    visible
}
unsafe fn cloaked(h: HWND) -> bool {
    let mut value = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, (&mut value as *mut u32).cast(), 4);
    value != 0
}
pub const STACK: usize = 100;
pub unsafe fn menu(owner: HWND, items: &[(usize, &str)]) -> usize {
    let m = CreatePopupMenu();
    let mut sub: HMENU = null_mut();
    for &(id, text) in items {
        // Choices of widgets to stack with open on the side.
        if id >= STACK {
            if sub.is_null() {
                sub = CreatePopupMenu();
                AppendMenuW(m, MF_POPUP, sub as usize, wide("Stack with").as_ptr());
            }
            AppendMenuW(sub, MF_STRING, id, wide(text).as_ptr());
            continue;
        }
        AppendMenuW(
            m,
            if id == 0 { MF_SEPARATOR } else { MF_STRING },
            id,
            wide(text).as_ptr(),
        );
    }
    let p = cursor();
    SetForegroundWindow(owner);
    let result = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        owner,
        null(),
    );
    DestroyMenu(m);
    PostMessageW(owner, WM_NULL, 0, 0);
    result as usize
}
/// Open a web page, Settings, Phone Link or WhatsApp. Never a file, a program or a share.
pub unsafe fn launch(address: &str) -> bool {
    opens(address)
        && ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(address).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
}
fn opens(address: &str) -> bool {
    ["https://", "ms-settings:", "ms-phone:", "whatsapp:"]
        .iter()
        .any(|s| address.starts_with(s))
        && address.len() < 2080
        && !address.chars().any(|c| c.is_control() || c == '"')
}
#[cfg(test)]
#[test]
fn only_known_addresses_open() {
    for good in [
        "https://example.com/",
        "ms-phone:",
        "whatsapp://send?phone=1",
    ] {
        assert!(opens(good));
    }
    for bad in [
        r"C:\\x.exe",
        r"\\\\host\\x",
        "file:///c:/x",
        "http://a",
        "calc",
        "",
        "https://a\" b",
    ] {
        assert!(!opens(bad), "{bad}");
    }
}
/// Write a PDF into "Dunes invoices" in the documents of this account. A file that is there
/// already stays as it is.
pub fn save_document(name: &str, data: &[u8]) -> Result<std::path::PathBuf, String> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath};
    let folder = unsafe {
        let mut p = null_mut();
        let ok = SHGetKnownFolderPath(&FOLDERID_Documents, 0, null_mut(), &mut p) == 0;
        let folder = (ok && !p.is_null()).then(|| {
            let n = (0..1024).take_while(|i| *p.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        });
        windows_sys::Win32::System::Com::CoTaskMemFree(p.cast());
        folder.ok_or("Windows did not name your documents folder.")?
    };
    let folder = std::path::PathBuf::from(folder).join("Dunes invoices");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    for n in 1..1000 {
        let file = if n == 1 {
            format!("{name}.pdf")
        } else {
            format!("{name} ({n}).pdf")
        };
        let path = folder.join(file);
        match std::fs::File::create_new(&path) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, data).map_err(|e| e.to_string())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Too many files with this name.".into())
}
/// Show a file that Dunes has just written in its folder.
pub unsafe fn reveal(path: &std::path::Path) {
    let Some(folder) = path.parent().filter(|f| f.is_dir()) else {
        return;
    };
    ShellExecuteW(
        null_mut(),
        wide("open").as_ptr(),
        wide(&folder.to_string_lossy()).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    );
}
pub unsafe fn choose_photo(h: HWND) -> Option<String> {
    choose_file(h, "Pictures\0*.jpg;*.jpeg;*.png;*.bmp\0\0")
}
pub unsafe fn choose_file(h: HWND, filter: &str) -> Option<String> {
    let mut file = [0; 32768];
    let filter = wide(filter);
    let mut picker = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as _,
        hwndOwner: h,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as _,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    if GetOpenFileNameW(&mut picker) == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(
        &file[..file.iter().position(|c| *c == 0)?],
    ))
}
/// Text from the clipboard, read only when someone presses a paste button.
pub unsafe fn paste(h: HWND) -> Option<String> {
    if OpenClipboard(h) == 0 {
        return None;
    }
    let block = GetClipboardData(13);
    let mut out = None;
    if !block.is_null() {
        let src = GlobalLock(block) as *const u16;
        if !src.is_null() {
            let most = (GlobalSize(block) / 2).min(4096);
            let text = std::slice::from_raw_parts(src, most);
            let n = text.iter().position(|c| *c == 0).unwrap_or(most);
            out = Some(String::from_utf16_lossy(&text[..n]));
            GlobalUnlock(block);
        }
    }
    CloseClipboard();
    out
}
pub unsafe fn copy(h: HWND, text: &str) -> bool {
    let text = wide(text);
    if OpenClipboard(h) == 0 {
        return false;
    }
    let block = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
    let mut ok = false;
    if !block.is_null() {
        let dst = GlobalLock(block) as *mut u16;
        if !dst.is_null() {
            std::ptr::copy_nonoverlapping(text.as_ptr(), dst, text.len());
            GlobalUnlock(block);
            EmptyClipboard();
            ok = !SetClipboardData(13, block).is_null();
        }
        if !ok {
            GlobalFree(block);
        }
    }
    CloseClipboard();
    ok
}
pub unsafe fn edit(
    h: HWND,
    font: HFONT,
    s: f32,
    y: f32,
    lines: bool,
    secret: bool,
    value: &str,
) -> HWND {
    let style = if lines {
        ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | WS_VSCROLL as i32
    } else {
        ES_AUTOHSCROLL | if secret { ES_PASSWORD } else { 0 }
    };
    let field = CreateWindowExW(
        0,
        wide("EDIT").as_ptr(),
        wide(value).as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | style as u32,
        px(74. + gallery::SHEET.0, s),
        px(y + gallery::SHEET.1, s),
        px(482., s),
        px(if lines { 100. } else { 24. }, s),
        h,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    SendMessageW(field, WM_SETFONT, font as _, 1);
    SendMessageW(field, EM_SETLIMITTEXT, if lines { 24576 } else { 512 }, 0);
    field
}
pub unsafe fn value(h: HWND) -> String {
    let mut buf = vec![0; 24577];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), 24577);
    String::from_utf16_lossy(&buf[..n as usize])
}

/// Milliseconds between two frames of the main display.
pub unsafe fn refresh_time() -> u32 {
    let dc = GetDC(null_mut());
    let hz = GetDeviceCaps(dc, VREFRESH as i32).clamp(30, 144) as u32;
    ReleaseDC(null_mut(), dc);
    1000 / hz
}
/// Sleeps until a message arrives or a moment comes. Window timers are 16 ms coarse and
/// come last in the queue, which shows as stutter.
pub struct Alarm(HANDLE);
impl Alarm {
    pub unsafe fn new() -> Self {
        // Plain timers are the fallback on systems without precise ones.
        let make = |flags| CreateWaitableTimerExW(null(), null(), flags, TIMER_ALL_ACCESS);
        let precise = make(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION);
        Self(if precise.is_null() { make(0) } else { precise })
    }
    pub unsafe fn wait(&self, until: Option<std::time::Instant>) {
        let mut n = 0;
        if let Some(t) = until {
            let left = t.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return;
            }
            let ticks = -((left.as_nanos() / 100).max(1) as i64);
            SetWaitableTimer(self.0, &ticks, 0, None, null(), 0);
            n = 1;
        }
        MsgWaitForMultipleObjectsEx(n, &self.0, u32::MAX, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}
