//! Installing and removing. `Dunes-Setup.exe` is Dunes itself under another name: it copies
//! itself into the programs of this user, asks how everything should look, and adds the
//! shortcuts. Nothing here needs an administrator.
use crate::{
    about, account,
    draw::*,
    model::{Form, Kind, Layout, Realm, Spec, Tile},
    native::*,
    startup, wizard,
};
use std::{
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Registry::*, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};

/// The folder, the shortcuts and the entry in Settings carry this name.
const NAME: &str = "Dunes";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// What to do instead of showing widgets, if anything.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job {
    Install,
    Remove,
}
pub fn asked(exe: &str, args: &[String]) -> Option<Job> {
    let has = |a: &str| args.iter().any(|x| x == a);
    let name = Path::new(exe).file_stem()?.to_string_lossy().to_lowercase();
    if has("--uninstall") {
        Some(Job::Remove)
    } else if has("--setup") || name.contains("setup") {
        Some(Job::Install)
    } else {
        None
    }
}

/// What can be chosen before installing.
#[derive(Clone, Debug)]
pub struct Wish {
    pub dark: bool,
    /// The look of everything on the desktop. None leaves widgets that are there as they are.
    pub world: Option<Realm>,
    pub form: Form,
    pub picks: Vec<Kind>,
    pub city: String,
    pub menu: bool,
    pub desk: bool,
    pub login: bool,
    pub taskbar: bool,
}
impl Default for Wish {
    fn default() -> Self {
        Self {
            dark: false,
            world: None,
            form: Form::Auto,
            picks: vec![Kind::Weather, Kind::Clock, Kind::Calendar],
            city: String::new(),
            menu: true,
            desk: true,
            login: true,
            taskbar: false,
        }
    }
}
/// Somebody who comes from an older version keeps everything as it is.
pub fn keep(w: &mut Wish, l: &Layout) {
    if l.tiles.is_empty() {
        return;
    }
    w.picks.clear();
    w.dark = l.dark;
    w.login = !l.manual;
    w.taskbar = l.button != 0;
}

fn local() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}
pub fn home() -> Option<PathBuf> {
    Some(local()?.join("Programs").join(NAME))
}
pub fn program() -> Option<PathBuf> {
    Some(home()?.join("Dunes.exe"))
}
/// The shortcuts in the Start menu and on the desktop, wherever Windows keeps these.
fn links() -> [Option<PathBuf>; 2] {
    [&FOLDERID_Programs, &FOLDERID_Desktop].map(|id| unsafe {
        let mut p = null_mut();
        let ok = SHGetKnownFolderPath(id, 0, null_mut(), &mut p) == 0 && !p.is_null();
        let folder = ok.then(|| {
            let n = (0..1024).take_while(|i| *p.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        });
        windows_sys::Win32::System::Com::CoTaskMemFree(p.cast());
        Some(PathBuf::from(folder?).join(format!("{NAME}.lnk")))
    })
}
fn shortcut(at: &Path, to: &Path) -> Result<(), String> {
    use windows::{
        core::{Interface, HSTRING},
        Win32::{
            System::Com::{
                CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED,
            },
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    let make = || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(to))?;
        if let Some(folder) = to.parent() {
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
        }
        link.SetDescription(&HSTRING::from("Live widgets for your desktop"))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    };
    make().map_err(|e: windows::core::Error| format!("A shortcut could not be made: {e}"))
}
/// Ask a running Dunes to save and quit, and wait until it did.
unsafe fn quit() -> Result<(), String> {
    let h = FindWindowW(wide(MAIN).as_ptr(), null());
    if h.is_null() {
        return Ok(());
    }
    let mut id = 0;
    GetWindowThreadProcessId(h, &mut id);
    let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
    PostMessageW(h, WM_QUIT, 0, 0);
    let ended = if process.is_null() {
        std::thread::sleep(Duration::from_millis(1500));
        FindWindowW(wide(MAIN).as_ptr(), null()).is_null()
    } else {
        let r = WaitForSingleObject(process, 10_000);
        CloseHandle(process);
        r == WAIT_OBJECT_0
    };
    if ended {
        Ok(())
    } else {
        Err("Dunes is still running. Quit it from its icon near the clock, then try again.".into())
    }
}
unsafe fn put(key: &str, name: &str, value: &str) -> bool {
    let v = wide(value);
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        wide(key).as_ptr(),
        wide(name).as_ptr(),
        REG_SZ,
        v.as_ptr().cast(),
        (v.len() * 2) as u32,
    ) == 0
}
/// The entry under Installed apps in Windows Settings.
unsafe fn list(exe: &Path, size: usize) -> bool {
    let key = format!(r"{UNINSTALL}\{NAME}");
    let path = exe.to_string_lossy();
    let folder = exe.parent().unwrap_or(exe).to_string_lossy();
    let mut ok = true;
    for (name, value) in [
        ("DisplayName", NAME.into()),
        ("DisplayIcon", format!("{path},0")),
        ("DisplayVersion", about::VERSION.into()),
        ("Publisher", "Dunes, an open source project".into()),
        ("InstallLocation", folder.into_owned()),
        ("UninstallString", format!("\"{path}\" --uninstall")),
        (
            "QuietUninstallString",
            format!("\"{path}\" --uninstall --quiet"),
        ),
        ("URLInfoAbout", about::SOURCE.to_string()),
    ] {
        ok &= value.is_empty() || put(&key, name, &value);
    }
    for (name, value) in [
        ("NoModify", 1u32),
        ("NoRepair", 1),
        ("EstimatedSize", (size / 1024) as u32),
    ] {
        ok &= RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(&key).as_ptr(),
            wide(name).as_ptr(),
            REG_DWORD,
            (&value as *const u32).cast(),
            4,
        ) == 0;
    }
    ok
}
/// Put everything in place. An older version is replaced and its widgets stay.
pub fn install(w: &Wish) -> Result<(), String> {
    let (Some(folder), Some(exe)) = (home(), program()) else {
        return Err("Windows does not say where programs of this user belong.".into());
    };
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    unsafe { quit()? };
    let fail = |e: std::io::Error| format!("Could not write to {}. {e}", folder.display());
    std::fs::create_dir_all(&folder).map_err(fail)?;
    let data = std::fs::read(&me).map_err(|e| e.to_string())?;
    if !same(&me, &exe) {
        // Complete before it replaces the old one, so a full disk breaks nothing.
        let new = folder.join("Dunes.new");
        std::fs::write(&new, &data).map_err(fail)?;
        std::fs::rename(&new, &exe).map_err(fail)?;
    }
    let notes = [
        ("LICENSE.txt", include_str!("../LICENSE")),
        (
            "QuickJS-LICENSE.txt",
            include_str!("../assets/QuickJS-LICENSE.txt"),
        ),
        (
            "rquickjs-LICENSE.txt",
            include_str!("../assets/rquickjs-LICENSE.txt"),
        ),
    ];
    for (name, text) in notes {
        std::fs::write(folder.join(name), text).map_err(fail)?;
    }
    for (link, on) in links().into_iter().zip([w.menu, w.desk]) {
        let Some(at) = link else { continue };
        if on {
            shortcut(&at, &exe)?;
        } else {
            let _ = std::fs::remove_file(at);
        }
    }
    unsafe {
        if !list(&exe, data.len()) {
            return Err("Windows did not accept the entry under Installed apps.".into());
        }
        startup::set(&exe.to_string_lossy(), w.login);
    }
    let mut l = Layout::load()?;
    apply(&mut l, w);
    l.save()
        .map_err(|e| format!("Your choices could not be saved. {e}"))
}
/// Bring the choices into the layout that Dunes opens with.
fn apply(l: &mut Layout, w: &Wish) {
    l.dark = w.dark;
    l.manual = !w.login;
    l.button = match (w.taskbar, l.button) {
        (true, 0) => 1,
        (true, b) => b,
        _ => 0,
    };
    if l.tiles.is_empty() {
        l.tall = true;
    }
    // Widgets of an older version only change when somebody chose a style here.
    if let Some(world) = w.world {
        for t in &mut l.tiles {
            t.spec.world = world;
        }
    }
    let world = w.world.or(worn(l)).unwrap_or_default();
    for k in &w.picks {
        let mut t = Tile::new(Spec::template(*k).shaped(w.form), false);
        t.spec.world = world;
        if *k == Kind::Weather && !w.city.trim().is_empty() {
            t.spec.text = w.city.trim().into();
        }
        if let Ok(spec) = t.spec.clone().validate() {
            t.spec = spec;
            l.tiles.push(t);
        }
    }
}
/// The style that all widgets share, if they do.
pub fn worn(l: &Layout) -> Option<Realm> {
    let first = l.tiles.first()?.spec.world;
    (l.tiles.iter().all(|t| t.spec.world == first)).then_some(first)
}
fn same(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}
/// Take everything away again. With `all` also what Dunes saved for this person.
pub fn remove(all: bool) -> Result<(), String> {
    unsafe { quit()? };
    if all {
        for leaving in account::SERVICES.into_iter().filter_map(account::leave) {
            let _ = leaving.join();
        }
    }
    for at in links().into_iter().flatten() {
        let _ = std::fs::remove_file(at);
    }
    let Some(folder) = home() else {
        return Err("Windows does not say where programs of this user belong.".into());
    };
    unsafe {
        startup::set("", false);
        let key = format!(r"{UNINSTALL}\{NAME}");
        RegDeleteTreeW(HKEY_CURRENT_USER, wide(&key).as_ptr());
    }
    let exe = folder.join("Dunes.exe");
    for name in [
        "LICENSE.txt",
        "QuickJS-LICENSE.txt",
        "rquickjs-LICENSE.txt",
        "Dunes.new",
    ] {
        let _ = std::fs::remove_file(folder.join(name));
    }
    if std::fs::remove_file(&exe).is_err() && exe.exists() {
        // Windows keeps a running program, but lets it move. Its cleanup takes it from there.
        let id = std::process::id();
        let aside = std::env::temp_dir().join(format!("{NAME}-removed-{id}.exe"));
        std::fs::rename(&exe, aside)
            .map_err(|e| format!("{} could not be removed. {e}", exe.display()))?;
    }
    // Only when it is empty. Files of somebody else stay.
    let _ = std::fs::remove_dir(&folder);
    if all {
        if let Some(data) = local().map(|p| p.join(NAME)).filter(|p| p.exists()) {
            std::fs::remove_dir_all(&data)
                .map_err(|e| format!("{} could not be emptied. {e}", data.display()))?;
        }
    }
    Ok(())
}
/// Runs the installer or the removal. Returns the exit code.
pub unsafe fn run(job: Job, quiet: bool) -> i32 {
    if !quiet {
        wizard::run(job);
        return 0;
    }
    let done = match job {
        Job::Install => {
            let running = !FindWindowW(wide(MAIN).as_ptr(), null()).is_null();
            let mut w = Wish::default();
            if let Ok(l) = Layout::load() {
                keep(&mut w, &l);
            }
            let done = install(&w);
            if let (true, Ok(()), Some(exe)) = (running, &done, program()) {
                // Back to where it was before the update.
                let _ = std::process::Command::new(exe).arg("--tray").spawn();
            }
            done
        }
        Job::Remove => remove(false),
    };
    done.is_err() as i32
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_its_job() {
        let arg = |a: &str| [a.to_string()];
        assert_eq!(asked(r"C:\x\Dunes-Setup.exe", &[]), Some(Job::Install));
        assert_eq!(asked(r"C:\x\Dunes-Setup (1).exe", &[]), Some(Job::Install));
        assert_eq!(asked(r"C:\Setups\Dunes.exe", &[]), None);
        assert_eq!(asked(r"C:\x\Dunes.exe", &arg("--tray")), None);
        let off = asked(r"C:\x\Dunes.exe", &arg("--uninstall"));
        assert_eq!(off, Some(Job::Remove));
    }
    /// What Windows shows in the properties of the file.
    #[test]
    fn the_file_knows_its_version() {
        let v = env!("CARGO_PKG_VERSION");
        let rc = include_str!("../assets/dunes.rc");
        assert_eq!(rc.matches(&format!("\"{v}\"")).count(), 2);
        assert_eq!(rc.matches(&format!("{},0", v.replace('.', ","))).count(), 2);
        let manifest = include_str!("../assets/dunes.manifest");
        assert!(manifest.contains(&format!("version=\"{v}.0\"")));
    }
    #[test]
    fn choices_reach_the_layout() {
        let mut l = Layout::default();
        let w = Wish {
            dark: true,
            form: Form::Square,
            city: " Lisbon ".into(),
            login: false,
            taskbar: true,
            ..Default::default()
        };
        apply(&mut l, &w);
        assert!(l.dark && l.manual && l.button == 1);
        assert_eq!(l.tiles.len(), 3);
        assert_eq!(l.tiles[0].spec.text, "Lisbon");
        assert!(l.tiles.iter().all(|t| t.spec.shape() == (1, 1)));
        // An update keeps what is there and adds nothing by itself.
        let mut again = Wish::default();
        keep(&mut again, &l);
        apply(&mut l, &again);
        assert!(l.dark && l.manual && l.button == 1 && l.tiles.len() == 3);
    }
    #[test]
    fn a_style_reaches_every_widget() {
        let mut l = Layout::default();
        let w = Wish {
            world: Some(Realm::Dusk),
            ..Default::default()
        };
        apply(&mut l, &w);
        assert!(l.tiles.len() == 3 && worn(&l) == Some(Realm::Dusk));
        // An update without a choice leaves a mixed desktop alone.
        l.tiles[1].spec.world = Realm::Print;
        let mut again = Wish::default();
        keep(&mut again, &l);
        apply(&mut l, &again);
        let all: Vec<_> = l.tiles.iter().map(|t| t.spec.world).collect();
        assert_eq!(all, [Realm::Dusk, Realm::Print, Realm::Dusk]);
        assert_eq!(worn(&l), None);
        // New widgets join the style that is there, and a choice dresses all of them.
        again.picks = vec![Kind::Moon];
        l.tiles[1].spec.world = Realm::Dusk;
        apply(&mut l, &again);
        assert!(l.tiles.len() == 4 && worn(&l) == Some(Realm::Dusk));
        again.picks.clear();
        again.world = Some(Realm::Own);
        apply(&mut l, &again);
        assert_eq!(worn(&l), Some(Realm::Own));
    }
}
