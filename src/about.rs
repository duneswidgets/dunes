//! The page about Dunes: who makes it, how to say thanks, and which version this is.
use crate::{
    draw::*,
    gallery::{Action, Hits, HEIGHT, LEFT, TOP},
    model::ALL,
    widgets::wrap,
};

/// Where people can say thanks.
pub const COFFEE: &str = "https://buymeacoffee.com/haaardikkk";
/// The public home of the source. Its button shows once there is an address.
pub const SOURCE: &str = "https://github.com/duneswidgets/dunes";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const W: f32 = 980.;
const H: f32 = 372.;

/// One frame of the page. Returns the milliseconds until the next.
pub fn paint(c: &mut Canvas, hits: &mut Hits, hover: Option<Action>, ms: i64, age: i64) -> u32 {
    let come = |n: f32| ease_out((age as f32 - n * 70.) / 480.);
    let (x, y) = (LEFT, TOP + 4.);
    let k = come(0.);
    let secs = (ms % 3_600_000) as f32 / 1000.;
    c.shadow(x, y + 6., W, H, 30., 20., 0.22);
    // On a sheet of its own, whose corners come out smooth.
    let z = c.zoom();
    let (ox, oy) = c.origin();
    let side = |v: f32| (v * z).round() as i32;
    let mut s = Canvas::new(side(W), side(H), z);
    s.dark = false;
    evening(&mut s, secs);
    mug(&mut s, 742., 196. + 14. * (1. - k), secs);
    let white = 0xffffffff;
    s.label("BUILT BY ONE PERSON", 44., 62., 400., 12.5, 1, 0xffffe2c4);
    let dx = -16. * (1. - k);
    s.cast(
        "Made with care,",
        42. + dx,
        104.,
        500.,
        38.,
        1,
        fade(white, k),
        0,
    );
    s.cast(
        "kept free for everyone.",
        42. + dx,
        150.,
        520.,
        38.,
        1,
        fade(white, k),
        0,
    );
    let text = "Dunes has no ads, no tracking and no company behind it. If it makes your \
                desktop a nicer place, a coffee helps to keep it growing.";
    for (i, l) in wrap(&mut s, text, 470., 15., 0).iter().enumerate() {
        s.cast(l, 44., 199. + 22. * i as f32, 500., 15., 0, 0xf0ffffff, 0);
    }
    let hot = hover == Some(Action::Coffee);
    let lift = if hot { 2. } else { 0. };
    s.shadow(44., 272. - lift, 204., 44., 22., 12., 0.3);
    let sun = [
        (0., 0xffffdd00),
        (1., if hot { 0xffffe95c } else { 0xffffd000 }),
    ];
    s.blend(44., 268. - lift, 204., 44., 22., 20., &sun);
    s.icon("\u{EC32}", 73., 290. - lift, 17., 0xff1d1a12);
    s.label(
        "Buy me a coffee",
        94.,
        289. - lift,
        150.,
        15.,
        1,
        0xff1d1a12,
    );
    s.label(
        "buymeacoffee.com/haaardikkk",
        266.,
        290.,
        260.,
        13.,
        0,
        0xd8ffffff,
    );
    s.round_off(W, H, 30.);
    c.over(
        &s,
        (ox + x * z).round() as i32,
        (oy + y * z).round() as i32,
        1.,
    );
    hits.push(([x + 44., y + 262., 204., 56.], Action::Coffee));

    let night = NIGHT.get();
    let (ink, sub) = if night {
        (0xfff3f5fb, 0xffa4adc0)
    } else {
        (0xff1a1e28, 0xff5f6776)
    };
    let source = if SOURCE.is_empty() {
        "MIT licensed. The complete source code comes with the download."
    } else {
        "MIT licensed. Read it, change it, and send your ideas."
    };
    let all = [
        ("\u{E943}", 0xff5b7cfa, "Open source", source),
        (
            "\u{E72E}",
            0xff22a974,
            "Yours alone",
            "Layouts, notes and sign-ins stay on this PC. Nothing is collected.",
        ),
        (
            "\u{E734}",
            0xfff2645c,
            "Light on your PC",
            "One small program without a browser inside. Hidden widgets rest.",
        ),
    ];
    let top = y + H + 22.;
    let high = HEIGHT as f32 - top - 76.;
    for (i, (icon, col, title, text)) in all.into_iter().enumerate() {
        let k = come(1. + i as f32);
        let w = (W - 40.) / 3.;
        let (x, y) = (LEFT + i as f32 * (w + 20.), top + 22. * (1. - k));
        c.shadow(x, y + 4., w, high, 26., 14., 0.12 * k);
        c.rect(
            x,
            y,
            w,
            high,
            26.,
            fade(if night { 0xff1d212d } else { 0xfffdfdff }, k),
        );
        c.rect(x + 22., y + 22., 42., 42., 14., fade(col, 0.15 * k));
        c.icon(icon, x + 43., y + 43., 18., fade(col, k));
        c.label(title, x + 22., y + 90., w - 40., 17., 1, fade(ink, k));
        for (n, l) in wrap(c, text, w - 46., 13.5, 0).iter().enumerate() {
            c.label(
                l,
                x + 22.,
                y + 115. + 19. * n as f32,
                w - 36.,
                13.5,
                0,
                fade(sub, k),
            );
        }
        if i == 0 && !SOURCE.is_empty() {
            c.text("GitHub", x + 22., y + 43., w - 44., 13.5, 1, col, 2);
            hits.push(([x, y, w, high], Action::Source));
        }
    }
    let line = format!(
        "Dunes {VERSION}  ·  {} widgets, each as a square and a rectangle",
        ALL.len()
    );
    c.label(&line, LEFT + 2., HEIGHT as f32 - 40., 700., 13., 0, sub);
    if age < 900 {
        12
    } else {
        33
    }
}
/// Dunes after sunset, with a few stars coming out.
fn evening(c: &mut Canvas, secs: f32) {
    let sky = [
        (0., 0xff2c2757),
        (0.42, 0xff8d4a78),
        (0.72, 0xffee7d5e),
        (1., 0xffffb873),
    ];
    c.blend(0., 0., W, H, 0., 90., &sky);
    for i in 0..34 {
        let h = |k: u32| {
            (((i * 7 + k) as f32 * 12.9898).sin() * 43758.547)
                .fract()
                .abs()
        };
        let v = 0.35 + 0.35 * (secs * (0.7 + h(3)) + h(4) * 6.).sin();
        c.dot(
            W * h(0),
            130. * h(1),
            0.5 + h(2),
            fade(0xffffffff, v.max(0.)),
        );
    }
    c.glow(742., 236., 260., 0x70ffd9a0);
    for (base, high, f, a, b) in [
        (232., 18., 0.0082, 0xffc8646a, 0xff9c4668),
        (268., 22., 0.0061, 0xffa54a66, 0xff6f3059),
        (306., 14., 0.0094, 0xff713059, 0xff3d1c45),
    ] {
        let mut p = vec![(-4., H + 4.)];
        for i in 0..=62 {
            let x = -4. + i as f32 * 16.;
            p.push((x, base - high * (x * f + base * 0.02).sin()));
        }
        p.push((W + 8., H + 4.));
        c.poly_grad(&p, base - high, H, a, b);
    }
}
/// A warm mug whose steam never rises twice the same way.
fn mug(c: &mut Canvas, x: f32, y: f32, secs: f32) {
    c.ellipse(x, y + 84., 108., 13., 0x48000000);
    for n in 0..3 {
        let side = (n as f32 - 1.) * 26.;
        let line: Vec<_> = (0..=26)
            .map(|i| {
                let k = i as f32 / 26.;
                let sway = (k * 6. - secs * 1.5 + n as f32 * 2.1).sin() * (3. + 13. * k);
                (x + side + sway, y - 62. - 92. * k)
            })
            .collect();
        for (i, s) in line.windows(2).enumerate() {
            let k = i as f32 / 26.;
            let a = (k * 6.).min(1.) * (1. - k).powf(1.4) * 0.5;
            c.line(
                s[0].0,
                s[0].1,
                s[1].0,
                s[1].1,
                5. + 9. * k,
                fade(0xffffffff, a * 0.5),
            );
        }
    }
    // The handle, the body and the coffee.
    c.arc(x + 72., y + 8., 31., -100., 205., 13., 0xffe9e2ee);
    let mut body = vec![];
    for i in 0..=24 {
        let a = std::f32::consts::PI * i as f32 / 24.;
        let k = a.sin().max(0.).powf(0.45);
        let cos = a.cos();
        body.push((
            x + 78. * cos.signum() * cos.abs().powf(0.35),
            y + 20. + 62. * k,
        ));
    }
    body.push((x - 78., y - 48.));
    body.push((x + 78., y - 48.));
    c.poly_grad(&body, y - 48., y + 84., 0xffffffff, 0xffd9cfe2);
    c.ellipse(x, y - 48., 78., 15., 0xfff3eef6);
    c.ellipse(x, y - 46., 70., 11.5, 0xff5d3324);
    c.ellipse(x - 8., y - 47.5, 44., 5.5, 0x50d99a66);
    crate::gallery::mark(c, x - 29., y - 14., 58.);
}
