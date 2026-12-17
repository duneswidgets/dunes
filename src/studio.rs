//! Widgets supply drawing instructions, never a native handle. Compilation and
//! evaluation have separate size and work limits. No module loader or OS bindings.
use crate::{
    draw::*,
    model::{Spec, Tile},
};
use chrono::{DateTime, Local, Timelike};
use rhai::{Dynamic, Engine, Scope, AST};
use std::{cell::RefCell, collections::HashMap};
use windows_sys::Win32::System::{Power::*, SystemInformation::*};

pub const EXAMPLE: &str = r##"// Dunes: Aurora
if clicked { put(0, (read(0) + 1.0) % 3.0); }
let speed = 0.7 + read(0);
fade("#131936", "#403570");
for i in 0..18 {
  let a = i.to_float() * 0.349 + t * speed;
  let d = 46.0 + 10.0 * sin(3.0 * a + t);
  dot(90.0 + cos(a) * d, 83.0 + sin(a) * d, 2 + i % 4, accent);
}
dot(90,83,24,"#36305C");
label("×" + (1 + read(0).to_int()),90,83,19,"#FFFFFF");
label("Tap to change pace",90,154,12,"#DED8FF");"##;
pub const GUIDE: &str = r##"Design a complete custom animated Dunes widget from scratch. Return ONLY a fenced rhai script starting with // Dunes: Short title. No JSON required. Do not turn the request into a note or choose a preset. Use Rhai (Rust-like embedded language), no imports, web, eval, external files, print or system commands. Your script is rerun per frame. Use let, if/else, for i in 0..10, math, arrays and functions. Use .to_float() to convert integers before sin/cos (radians), .to_int() for integers. Avoid recursion. Use double quoted strings. No implicit globals, no Rust syntax like as f32. You must draw even when clicked is false.
Canvas 180 high and width wide, where width is 180 as a square and 380 as a rectangle, so place things relative to width and show more when there is room. x increases right, y down. Top corners rounded. Draw back to front. Colors are strings "#RRGGBB" or "#AARRGGBB". Only these drawing calls exist:
bg(color); fade(topColor,bottomColor); dot(x,y,radius,color); rect(x,y,width,height,cornerRadius,color); line(x1,y1,x2,y2,thickness,color); arc(centerX,centerY,radius,startDegrees,sweepDegrees,thickness,color); label(string,centerX,centerY,fontSize,color);
Read-only inputs: width (float, 180 or 380), t (float seconds, animate using this), cpu and ram (float usage 0..100), battery (integer percent or -1), hour, minute, second (integers local), dark (boolean), accent (color), title (string), clicked (boolean true on a click only), x and y (float click coordinates), taps (integer). Persistent numeric slots read(index) returns float, put(index, number) changes it, indexes 0..31, initially zero. Use if clicked { ... } for input. State can evolve across frames. 30 fps, 256 drawing calls, 16K script bytes, 20000 operations per frame maximum. Fit everything in bounds. Example:
"##;

#[derive(Default)]
struct Frame {
    ops: Vec<Op>,
    slots: [f64; 32],
    overflow: bool,
}
enum Op {
    Bg(String),
    Fade(String, String),
    Dot(f32, f32, f32, String),
    Rect(f32, f32, f32, f32, f32, String),
    Line(f32, f32, f32, f32, f32, String),
    Arc(f32, f32, f32, f32, f32, f32, String),
    Label(String, f32, f32, f32, String),
}
thread_local! {
 static FRAME:RefCell<Frame>=RefCell::new(Frame::default());
 static ENGINE:Engine=engine();
 static PROGRAMS:RefCell<HashMap<String,AST>>=RefCell::new(HashMap::new());
}
fn push(op: Op) {
    FRAME.with_borrow_mut(|f| {
        if f.ops.len() < 256 {
            f.ops.push(op)
        } else {
            f.overflow = true
        }
    });
}
fn num(v: Dynamic) -> f64 {
    let x = v
        .as_float()
        .unwrap_or_else(|_| v.as_int().unwrap_or(0) as f64);
    if x.is_finite() {
        x.clamp(-1e12, 1e12)
    } else {
        0.
    }
}
fn n(v: Dynamic) -> f32 {
    num(v).clamp(-1024., 1024.) as f32
}
fn engine() -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(20000)
        .set_max_call_levels(8)
        .set_max_expr_depths(32, 16)
        .set_max_variables(96)
        .set_max_string_size(2048)
        .set_max_array_size(256)
        .set_max_map_size(48);
    for word in ["eval", "print", "debug", "import", "export"] {
        e.disable_symbol(word);
    }
    e.register_fn("read", |i: i64| {
        FRAME.with_borrow(|f| f.slots.get(i as usize).copied().unwrap_or(0.))
    })
    .register_fn("put", |i: i64, v: Dynamic| {
        FRAME.with_borrow_mut(|f| {
            if let Some(slot) = f.slots.get_mut(i as usize) {
                *slot = num(v)
            }
        })
    })
    .register_fn("bg", |c: String| push(Op::Bg(c)))
    .register_fn("fade", |a: String, b: String| push(Op::Fade(a, b)))
    .register_fn("dot", |x: Dynamic, y: Dynamic, r: Dynamic, c: String| {
        push(Op::Dot(n(x), n(y), n(r), c))
    })
    .register_fn(
        "rect",
        |x: Dynamic, y: Dynamic, w: Dynamic, h: Dynamic, r: Dynamic, c: String| {
            push(Op::Rect(n(x), n(y), n(w), n(h), n(r), c))
        },
    )
    .register_fn(
        "line",
        |x: Dynamic, y: Dynamic, a: Dynamic, b: Dynamic, w: Dynamic, c: String| {
            push(Op::Line(n(x), n(y), n(a), n(b), n(w), c))
        },
    )
    .register_fn(
        "arc",
        |x: Dynamic,
         y: Dynamic,
         r: Dynamic,
         start: Dynamic,
         sweep: Dynamic,
         w: Dynamic,
         c: String| push(Op::Arc(n(x), n(y), n(r), n(start), n(sweep), n(w), c)),
    )
    .register_fn(
        "label",
        |s: Dynamic, x: Dynamic, y: Dynamic, sz: Dynamic, c: String| {
            push(Op::Label(
                s.to_string().chars().take(100).collect(),
                n(x),
                n(y),
                n(sz),
                c,
            ))
        },
    );
    e
}
/// Whether a script asks how wide it is, and so fills a rectangle by itself.
pub fn roams(s: &Spec) -> bool {
    s.script.contains("width")
}
fn color(s: &str) -> u32 {
    let h = s.trim_start_matches('#');
    match (h.len(), u32::from_str_radix(h, 16)) {
        (6, Ok(v)) => v | 0xff000000,
        (8, Ok(v)) => v,
        _ => WHITE,
    }
}
fn frame(tile: &Tile, now: &DateTime<Local>, click: Option<(f32, f32)>) -> Result<Frame, String> {
    let spec = &tile.spec;
    let code = &spec.script;
    if code.is_empty() || code.len() > 16384 {
        return Err("Script needs 1–16384 bytes.".into());
    }
    let (mut m, mut b) = (
        MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        },
        SYSTEM_POWER_STATUS::default(),
    );
    unsafe {
        GlobalMemoryStatusEx(&mut m);
        GetSystemPowerStatus(&mut b);
    }
    let mut sc = Scope::new();
    let (x, y) = click.unwrap_or_default();
    let seconds = if spec.motion == crate::model::Motion::Still {
        0.
    } else {
        now.timestamp_millis() as f64 / 1000.
    };
    sc.push_constant("t", seconds)
        .push_constant("hour", now.hour() as i64)
        .push_constant("minute", now.minute() as i64)
        .push_constant("second", now.second() as i64)
        .push_constant("width", room(tile) as f64)
        .push_constant("cpu", tile.load as f64)
        .push_constant("ram", m.dwMemoryLoad as f64)
        .push_constant(
            "battery",
            if b.BatteryLifePercent > 100 {
                -1i64
            } else {
                b.BatteryLifePercent as i64
            },
        )
        .push_constant("dark", spec.dark(NIGHT.get()))
        .push_constant("title", spec.title.clone())
        .push_constant(
            "accent",
            format!("#{:06X}", spec.accent(0xff70e0d5) & 0xffffff),
        )
        .push_constant("taps", tile.count)
        .push_constant("clicked", click.is_some())
        .push_constant("x", x as f64)
        .push_constant("y", y as f64);
    FRAME.set(Frame {
        slots: tile.slots.get(),
        ..Default::default()
    });
    ENGINE.with(|engine| {
        PROGRAMS.with_borrow_mut(|cache| -> Result<(), String> {
            if !cache.contains_key(code) {
                let ast = engine.compile(code).map_err(|e| format!("Syntax: {e}"))?;
                if cache.len() >= 12 {
                    cache.clear();
                }
                cache.insert(code.clone(), ast);
            }
            engine
                .run_ast_with_scope(&mut sc, &cache[code])
                .map_err(|e| format!("Script: {e}"))
        })
    })?;
    let f = FRAME.take();
    if f.overflow {
        return Err("Too many shapes. Draw at most 256 per frame.".into());
    }
    if f.ops.is_empty() {
        return Err("Nothing drawn. Add a bg, dot, rect, line, label or arc.".into());
    }
    Ok(f)
}
pub fn validate(s: &Spec) -> Result<(), String> {
    let t = Tile::new(s.clone(), false);
    frame(&t, &Local::now(), None)?;
    frame(&t, &Local::now(), Some((90., 90.)))?;
    Ok(())
}
pub fn click(tile: &mut Tile, x: f32, y: f32) {
    tile.count = tile.count.saturating_add(1);
    if let Ok(f) = frame(tile, &Local::now(), Some((x, y))) {
        tile.slots.set(f.slots)
    }
}
fn room(t: &Tile) -> f32 {
    if roams(&t.spec) {
        t.spec.wide()
    } else {
        180.
    }
}
pub fn paint(c: &mut Canvas, tile: &Tile, time: &DateTime<Local>) {
    let wide = room(tile);
    let st = c.save(0., 0., 1.);
    c.clip_box(0., 0., wide, 180.);
    c.rect(0., 0., wide, 180., 0., 0xff23263c);
    match frame(tile, time, None) {
        Err(e) => {
            c.center("Script error", 90., 55., 156., 17., 2, WHITE);
            c.center(&e, 90., 94., 152., 12., 0, WHITE);
            c.center("Right-click to edit", 90., 141., 155., 13., 1, ORANGE);
        }
        Ok(f) => {
            tile.slots.set(f.slots);
            for op in f.ops {
                match op {
                    Op::Bg(a) => c.rect(0., 0., wide, 180., 0., color(&a)),
                    Op::Fade(a, b) => c.grad(wide, 180., 0., color(&a), color(&b)),
                    Op::Dot(x, y, r, a) => c.dot(x, y, r.clamp(0., 360.), color(&a)),
                    Op::Rect(x, y, w, h, r, a) => {
                        c.rect(x, y, w.max(0.1), h.max(0.1), r.max(0.), color(&a))
                    }
                    Op::Line(x, y, a, b, w, v) => c.line(x, y, a, b, w.clamp(0.25, 80.), color(&v)),
                    Op::Arc(x, y, r, start, sweep, w, a) => c.arc(
                        x,
                        y,
                        r.clamp(0.1, 360.),
                        start,
                        sweep.clamp(-360., 360.),
                        w.clamp(0.25, 80.),
                        color(&a),
                    ),
                    Op::Label(text, x, y, sz, a) => {
                        c.center(&text, x, y, 180., sz.clamp(6., 90.), 1, color(&a))
                    }
                }
            }
        }
    }
    c.restore(st);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_animation_and_input() {
        let mut s = Spec::template(crate::model::Kind::Custom);
        validate(&s).unwrap();
        s.script = "if clicked { put(1,x+y); } dot(read(1), t%180.0, 8, accent);".into();
        let mut t = Tile::new(s, false);
        click(&mut t, 5., 17.);
        assert_eq!(t.slots.get()[1], 22.);
        let t: Tile = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        assert_eq!(t.slots.get()[1], 22.);
    }
    #[test]
    fn original_examples_work() {
        let mut s = Spec::template(crate::model::Kind::Custom);
        s.script = include_str!("../examples/meteor.rhai").into();
        validate(&s).unwrap();
        s.script = include_str!("../examples/score.rhai").into();
        validate(&s).unwrap();
        let mut tile = Tile::new(s, false);
        for _ in 0..12 {
            click(&mut tile, 45., 75.);
        }
        assert_eq!(tile.slots.get()[0], 11.);
        assert_eq!(tile.slots.get()[2], 1.);
        click(&mut tile, 45., 151.);
        assert_eq!(tile.slots.get()[0], 0.);
    }
    #[test]
    fn rejects_runaway_or_external_code() {
        for src in [
            "while true {}",
            "eval(\"1+1\")",
            "import \"x\" as x;",
            "read_file(\"file\")",
            "for i in 0..333 {bg(accent);}",
        ] {
            let mut s = Spec::template(crate::model::Kind::Custom);
            s.script = src.into();
            assert!(validate(&s).is_err());
        }
    }
}
