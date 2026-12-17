//! Marketplace packages are data, never paths or native plugins. No host JS bindings.
use crate::{draw::*, model::*};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{DateTime, Local, Timelike};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const LIMIT: u64 = 1_500_000;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    version: u8,
    name: String,
    art: String,
    script: String,
    fps: u8,
}
struct Widget {
    side: i32,
    pixels: Vec<u8>,
    script: String,
    /// Frames in a row that failed. A busy PC can spoil one.
    bad: u8,
}
pub fn valid_key(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit())
}
fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Dunes/Gallery")
}
fn read(path: &Path) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > LIMIT {
        return Err("File too large. Use a PNG up to 1 MiB.".into());
    }
    Ok(data)
}
fn decode(data: &[u8]) -> Result<(Spec, Widget), String> {
    let p: Package = serde_json::from_slice(data).map_err(|_| "Invalid .dunes file")?;
    if p.version != 1 || p.script.len() > 16384 || p.script.trim().is_empty() {
        return Err("Unsupported format or script length.".into());
    }
    let mut spec = Spec::template(Kind::Community);
    spec.text = format!("{:x}", Sha256::digest(data));
    spec.title = p.name;
    spec.motion = match p.fps {
        0 => Motion::Still,
        1 => Motion::Tick,
        15 => Motion::Sweep,
        _ => return Err("Unsupported frame rate".into()),
    };
    let spec = spec.validate()?;
    let bytes = STANDARD.decode(p.art).map_err(|_| "Bad image encoding")?;
    let bad = "Use a square, non-animated PNG, up to 1024 pixels and 1 MiB.";
    if bytes.len() > 1048576 {
        return Err(bad.into());
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits { bytes: 16 << 20 });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|_| bad)?;
    let side = reader.info().width;
    if side != reader.info().height
        || !(1..=1024).contains(&side)
        || reader.info().animation_control.is_some()
    {
        return Err(bad.into());
    }
    let mut raw = vec![0; reader.output_buffer_size().ok_or(bad)?];
    let info = reader.next_frame(&mut raw).map_err(|_| bad)?;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for sample in raw[..info.buffer_size()].chunks_exact(info.color_type.samples()) {
        let (r, g, b, a) = match *sample {
            [r, g, b, a] => (r, g, b, a),
            [r, g, b] => (r, g, b, 255),
            [v, a] => (v, v, v, a),
            [v] => (v, v, v, 255),
            _ => return Err(bad.into()),
        };
        let mul = |v: u8| ((v as u16 * a as u16 + 127) / 255) as u8;
        pixels.extend([mul(b), mul(g), mul(r), a]);
    }
    Ok((
        spec,
        Widget {
            side: side as i32,
            pixels,
            script: p.script,
            bad: 0,
        },
    ))
}
pub fn install(file: &str) -> Result<Spec, String> {
    let data = read(Path::new(file))?;
    let (spec, w) = decode(&data)?;
    let t = Tile::new(spec.clone(), false);
    (0..3)
        .find_map(|_| frame(&w.script, &t, &Local::now(), false).ok())
        .ok_or("Couldn't run draw(w). Check the JavaScript, drawing commands and limits.")?;
    let dir = folder();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(&spec.text), data).map_err(|e| e.to_string())?;
    CACHE.with_borrow_mut(|c| c.retain(|(id, _)| id != &spec.text));
    Ok(spec)
}

enum Op {
    Text(String, f32, f32, f32, u32),
    Dot(f32, f32, f32, u32),
    Line(f32, f32, f32, f32, f32, u32),
    Rect(f32, f32, f32, f32, f32, u32),
}
fn command(row: &Value) -> Option<Op> {
    let a = row.as_array()?;
    let color = a.last()?.as_str()?.strip_prefix('#')?;
    if color.len() != 6 || !color.bytes().all(|x| x.is_ascii_hexdigit()) {
        return None;
    }
    let col = 0xff000000 | u32::from_str_radix(color, 16).ok()?;
    let n = |i: usize| {
        a.get(i)?
            .as_f64()
            .filter(|f| f.abs() <= 720.)
            .map(|x| x as f32)
    };
    Some(match (a.first()?.as_str()?, a.len()) {
        ("text", 6) => Op::Text(
            a[1].as_str()?
                .chars()
                .filter(|x| !x.is_control())
                .take(80)
                .collect(),
            n(2)?,
            n(3)?,
            n(4)?.clamp(5., 90.),
            col,
        ),
        ("dot", 5) => Op::Dot(n(1)?, n(2)?, n(3)?.max(0.), col),
        ("line", 7) => Op::Line(n(1)?, n(2)?, n(3)?, n(4)?, n(5)?.clamp(0.1, 100.), col),
        ("rect", 7) => {
            let (w, h) = (n(3)?.max(0.1), n(4)?.max(0.1));
            Op::Rect(n(1)?, n(2)?, w, h, n(5)?.clamp(0., w.min(h) / 2.), col)
        }
        _ => return None,
    })
}
fn frame(script: &str, t: &Tile, now: &DateTime<Local>, dark: bool) -> Result<Vec<Op>, ()> {
    // A clean realm per frame prevents callbacks, promises and globals carrying over.
    let rt = rquickjs::Runtime::new().map_err(|_| ())?;
    rt.set_memory_limit(8 << 20);
    rt.set_max_stack_size(256 << 10);
    let start = Instant::now();
    rt.set_interrupt_handler(Some(Box::new(move || {
        start.elapsed() > Duration::from_millis(16)
    })));
    let ctx = rquickjs::Context::full(&rt).map_err(|_| ())?;
    let slots = t.slots.get();
    let input = json!({"hour":now.hour(),"minute":now.minute(),"second":now.second(),"t":now.timestamp_millis() as f64/1000.,"cpu":t.load,"taps":t.count,"x":slots[0],"y":slots[1],"dark":dark,"accent":format!("#{:06x}", t.spec.accent(ORANGE)&0xffffff),"title":t.spec.title});
    let code = format!("'use strict';\n{script}\n;JSON.stringify(draw({input}));");
    let raw = ctx
        .with(|ctx| ctx.eval::<String, _>(code))
        .map_err(|_| ())?;
    if raw.len() > 16384 {
        return Err(());
    }
    let rows: Vec<Value> = serde_json::from_str(&raw).map_err(|_| ())?;
    if rows.len() > 128 {
        return Err(());
    }
    rows.iter().map(command).collect::<Option<_>>().ok_or(())
}

type Cache = Vec<(String, Option<Widget>)>;
thread_local! { static CACHE:RefCell<Cache>=const{RefCell::new(Vec::new())}; }
pub fn paint(c: &mut Canvas, t: &Tile, now: &DateTime<Local>) {
    let state = c.save(0., 0., 1.);
    c.clip_box(0., 0., 180., 180.);
    c.rect(0., 0., 180., 180., 0., 0xff1d2029);
    let key = &t.spec.text;
    let ok = CACHE.with_borrow_mut(|cache| {
        if !valid_key(key) {
            return None;
        }
        let entry = if let Some(i) = cache.iter().position(|(k, _)| k == key) {
            cache.remove(i)
        } else {
            let w = read(&folder().join(key))
                .ok()
                .and_then(|d| decode(&d).ok())
                .filter(|(s, _)| s.text == *key)
                .map(|(_, w)| w);
            (key.to_owned(), w)
        };
        cache.insert(0, entry);
        let mut total = 0;
        cache.retain(|(_, w)| {
            total += w.as_ref().map_or(0, |w| w.pixels.len());
            total <= 16 << 20
        });
        cache.truncate(32);
        let entry = &mut cache.first_mut()?.1;
        let w = entry.as_mut()?;
        let ops = frame(&w.script, t, now, c.dark);
        w.bad = if ops.is_ok() { 0 } else { w.bad + 1 };
        if w.bad > 5 {
            *entry = None;
            return None;
        }
        c.artwork(w.side, &mut w.pixels);
        for op in ops.into_iter().flatten() {
            match op {
                Op::Text(s, x, y, size, col) => c.center(&s, x, y, 360., size, 1, col),
                Op::Dot(x, y, r, col) => c.dot(x, y, r, col),
                Op::Line(x, y, a, b, width, col) => c.line(x, y, a, b, width, col),
                Op::Rect(x, y, a, b, r, col) => c.rect(x, y, a, b, r, col),
            }
        }
        Some(())
    });
    if ok.is_none() {
        c.rect(0., 0., 180., 180., 0., 0xff1c2029);
        c.center("Reimport widget", 90., 90., 175., 15., 1, WHITE);
    }
    c.restore(state);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_and_isolation() {
        let t = Tile::new(Spec::template(Kind::Community), false);
        let run = |s: &str| frame(s, &t, &Local::now(), false);
        assert!(run("function draw(w){while(true){}}").is_err());
        assert!(run("function draw(w){return Array(129).fill(['dot',0,0,1,'#ffffff'])}").is_err());
        assert!(run("function draw(w){return fetch('x')}").is_err());
        assert!(
            run("function draw(w){return [['text',String(w.hour),90,90,20,'#ffffff']]}").is_ok()
        );
        assert!(!valid_key("../file"));
    }
}
#[cfg(test)]
#[test]
fn render_packages() {
    use chrono::TimeZone;
    let Some(root) = std::env::var_os("DUNES_TEST_PACKAGES") else {
        return;
    };
    let token = startup();
    let now = Local.with_ymd_and_hms(2026, 9, 17, 10, 9, 37).unwrap();
    let render = |name: &str, t: &Tile| {
        let mut c = Canvas::new(540, 540, 3.);
        crate::widgets::paint(&mut c, t, &now);
        c.png(&format!("target/{name}.png"));
    };
    let mut layout = Layout::default();
    for name in [
        "ridge",
        "quarters",
        "tide",
        "fortune",
        "fireflies",
        "analog",
        "twilight",
        "pulse",
        "bloom",
    ] {
        let path = PathBuf::from(&root).join(format!("{name}.dunes"));
        let spec = install(path.to_str().unwrap()).unwrap();
        layout.installed.push(spec.clone());
        let mut t = Tile::new(spec, false);
        t.load = 48.;
        t.count = match name {
            "bloom" => 12,
            "fortune" => 2,
            _ => 0,
        };
        render(name, &t);
    }
    let page = crate::gallery::Page {
        group: 7,
        ..Default::default()
    };
    let slots = crate::gallery::list(&page, &layout);
    assert_eq!(
        slots
            .iter()
            .filter(|s| matches!(
                crate::gallery::action(&page, s.id),
                crate::gallery::Action::Installed(_)
            ))
            .count(),
        9
    );
    unsafe { windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(token) }
}
