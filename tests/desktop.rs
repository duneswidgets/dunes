//! Opt-in GUI smoke test, for a logged-in Windows desktop with Dunes closed.
use serde_json::Value;
use std::{
    fs,
    mem::size_of,
    os::windows::io::AsRawHandle,
    process::{Child, Command},
    ptr::{null, null_mut},
    thread::sleep,
    time::Duration,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{ProcessStatus::*, Threading::*},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

struct Instance(Child);
impl Drop for Instance {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn wait(ms: u64) {
    sleep(Duration::from_millis(ms))
}
unsafe fn find(class: *const u16) -> HWND {
    FindWindowW(class, null())
}
unsafe fn post(h: HWND, m: u32, l: isize) {
    assert_ne!(PostMessageW(h, m, 0, l), 0);
}
unsafe fn cpu(h: HANDLE) -> u64 {
    let (mut a, mut b, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    assert_ne!(GetProcessTimes(h, &mut a, &mut b, &mut k, &mut u), 0);
    [k, u]
        .iter()
        .map(|t| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64)
        .sum()
}
unsafe fn measure(app: &Instance, stage: &str) {
    let h = app.0.as_raw_handle();
    let start = cpu(h);
    wait(6000);
    let used = cpu(h) - start;
    let mut info = PROCESS_MEMORY_COUNTERS_EX::default();
    let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    assert_ne!(
        K32GetProcessMemoryInfo(h, (&mut info as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), n),
        0
    );
    println!(
        "{stage}: {:.1} ms CPU in 6s, {:.2} MiB working set, {:.2} MiB private commit",
        used as f64 / 10000.,
        info.WorkingSetSize as f64 / 1048576.,
        info.PrivateUsage as f64 / 1048576.
    );
}
#[test]
#[ignore = "opens Dunes in an interactive Windows session"]
fn desktop() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = w!("Dunes.Gallery.01");
        assert!(
            find(class).is_null(),
            "Close Dunes before running this test"
        );
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("smoke-{}", std::process::id()));
        let layout = dir.join("Dunes/layout.json");
        assert!(!layout.exists());
        let app = Instance(
            Command::new(env!("CARGO_BIN_EXE_dunes"))
                .env("LOCALAPPDATA", &dir)
                .spawn()
                .unwrap(),
        );
        for _ in 0..50 {
            if !find(class).is_null() {
                break;
            }
            wait(100)
        }
        wait(500);
        let h = find(class);
        assert!(!h.is_null() && IsWindowVisible(h) != 0);
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        assert_eq!(pid, app.0.id());
        // The test posts its own input. Keep its interactive controls away from
        // real pointer events while a developer uses the same workstation.
        if std::env::var_os("DUNES_SMOKE_OFFSCREEN").is_some() {
            let left = GetSystemMetrics(SM_XVIRTUALSCREEN) - 3000;
            SetWindowPos(h, HWND_BOTTOM, left, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            println!("Off-screen smoke run. Timings are diagnostic only.");
        }
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let click = |x: i32, y: i32| {
            let xy = ((y * r.bottom / 760) << 16) + (x * r.right / 1240);
            post(h, WM_LBUTTONDOWN, xy as _);
            post(h, WM_LBUTTONUP, xy as _);
            wait(350);
        };
        let read = || serde_json::from_slice::<Value>(&fs::read(&layout).unwrap()).unwrap();
        click(726, 400);
        assert_eq!(read()["tiles"][0]["spec"]["kind"], "clock");
        let root = find(w!("Progman"));
        let mut view = FindWindowExW(root, null_mut(), w!("SHELLDLL_DefView"), null());
        if view.is_null() {
            let mut worker = null_mut();
            loop {
                worker = FindWindowExW(null_mut(), worker, w!("WorkerW"), null());
                if worker.is_null() {
                    break;
                }
                view = FindWindowExW(worker, null_mut(), w!("SHELLDLL_DefView"), null());
                if !view.is_null() {
                    break;
                }
            }
        }
        assert!(!view.is_null());
        let clock = FindWindowExW(view, null_mut(), w!("Dunes.Tile.01"), null());
        assert!(
            !clock.is_null(),
            "expected clock attached to desktop icon host"
        );
        assert_eq!(GetParent(clock), view);
        assert_ne!(GetWindowLongW(clock, GWL_STYLE) as u32 & WS_CHILD, 0);
        assert_ne!(IsWindowVisible(clock), 0);
        post(clock, WM_LBUTTONDOWN, 0x00500050);
        post(clock, WM_LBUTTONUP, 0x00500050);
        wait(400);
        assert_eq!(read()["tiles"][0]["spec"]["style"], 1);
        click(1112, 40);
        assert_eq!(read()["dark"], true);
        click(112, 713);
        let field = FindWindowExW(h, null_mut(), w!("Edit"), null());
        assert!(!field.is_null());
        assert_ne!(
            SendMessageW(field, WM_SETTEXT, 0, w!("15 minute timer") as isize),
            0
        );
        click(659, 533);
        click(655, 173);
        click(737, 309);
        click(997, 567);
        let timer = FindWindowExW(view, null_mut(), w!("Dunes.Tile.01"), null());
        let mut bounds = RECT::default();
        GetWindowRect(timer, &mut bounds);
        println!(
            "Timer at 225%: {}×{}",
            bounds.right - bounds.left,
            bounds.bottom - bounds.top
        );
        let expected = (405. * r.right as f32 / 1240.).round() as i32;
        assert!((bounds.right - bounds.left - expected).abs() <= 1);
        assert_eq!(read()["tiles"][1]["spec"]["size"], 6);
        assert_eq!(read()["tiles"][1]["spec"]["minutes"], 15);
        // Time widgets, sent to the glass pane.
        click(95, 308);
        click(1012, 40);
        click(726, 428);
        assert_eq!(read()["tiles"][2]["panel"], true);
        assert_eq!(read()["tiles"][2]["spec"]["kind"], "timer");
        click(84, 102);
        click(1131, 239);
        let panel = find(w!("Dunes.Panel.01"));
        assert_ne!(IsWindowVisible(panel), 0);
        let mut pr = RECT::default();
        GetClientRect(panel, &mut pr);
        let s = r.right as f32 / 1240.;
        assert!(pr.right as f32 >= 400. * s);
        let point = (((180. * s) as i32) << 16) + (114. * s) as i32;
        post(panel, WM_LBUTTONDOWN, point as _);
        post(panel, WM_LBUTTONUP, point as _);
        wait(400);
        assert!(read()["tiles"][2]["anchor"].is_number());
        post(panel, WM_CLOSE, 0);
        wait(300);
        click(1004, 40);
        click(930, 40);
        click(112, 713);
        let field = FindWindowExW(h, null_mut(), w!("Edit"), null());
        let code="// Dunes: Orbit test\r\nif clicked { put(0, read(0)+1); } bg(\"#151530\"); dot(90+40*cos(t),90,12,accent);";
        let data: Vec<u16> = code.encode_utf16().chain([0]).collect();
        assert_ne!(
            SendMessageW(field, WM_SETTEXT, 0, data.as_ptr() as isize),
            0
        );
        click(659, 533);
        click(997, 567);
        assert_eq!(read()["tiles"][3]["spec"]["kind"], "custom");
        let custom = FindWindowExW(view, null_mut(), w!("Dunes.Tile.01"), null());
        post(h, WM_CLOSE, 0);
        wait(250);
        post(custom, WM_LBUTTONDOWN, 0x00200030);
        post(custom, WM_LBUTTONUP, 0x00200030);
        wait(400);
        assert_eq!(read()["tiles"][3]["slots"][0], 1.0);
        wait(500);
        assert_eq!(IsWindowVisible(h), 0);
        measure(&app, "gallery and pane closed, pane timer running");
        drop(app);
        let tiles=[("clock","sweep"),("cpu_dog","sweep"),("memory","tick"),("calendar","tick"),("battery","tick"),("digital","tick")].iter().map(|(kind,motion)|serde_json::json!({"spec":{"kind":kind,"title":kind,"motion":motion},"panel":true,"pos":null,"file":"","checks":0,"anchor":null,"paused":0})).collect::<Vec<_>>();
        fs::write(
            &layout,
            serde_json::to_vec(&serde_json::json!({"tiles":tiles})).unwrap(),
        )
        .unwrap();
        let bench = Instance(
            Command::new(env!("CARGO_BIN_EXE_dunes"))
                .arg("--tray")
                .env("LOCALAPPDATA", &dir)
                .spawn()
                .unwrap(),
        );
        wait(650);
        let h = find(class);
        let panel = find(w!("Dunes.Panel.01"));
        assert!(!panel.is_null());
        measure(&bench, "six widgets, pane closed");
        post(h, WM_APP + 1, WM_LBUTTONUP as isize);
        wait(650);
        assert_ne!(IsWindowVisible(panel), 0);
        measure(
            &bench,
            "six widgets, pane open with smooth clock and CPU pup",
        );
        assert_ne!(IsWindowVisible(panel), 0, "pane closed during benchmark");
        post(panel, WM_CLOSE, 0);
        wait(200);
        drop(bench);
        fs::remove_file(layout).unwrap();
    }
}
