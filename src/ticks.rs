//! Live prices over one encrypted WebSocket, open only while a widget on screen
//! follows a market that trades. Everything that arrives is treated as untrusted.
use crate::{
    creator::{session, strict, Handle},
    draw::wide,
    market::valid,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    ptr::{null, null_mut},
    sync::Mutex,
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

const HOST: &str = "streamer.finance.yahoo.com";
/// Symbols followed at most, and the longest message worth reading.
const MOST: usize = 48;
const LONGEST: usize = 32 * 1024;
/// Without a word from the window for this long, the connection closes.
const PATIENCE: Duration = Duration::from_secs(6);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tick {
    pub symbol: String,
    pub price: f64,
    pub percent: Option<f64>,
    /// Seconds since 1970, from the exchange.
    pub time: i64,
}
struct Feed {
    want: Vec<String>,
    until: Option<Instant>,
    alive: bool,
    /// The newest price per symbol that the window has not seen.
    news: Vec<Tick>,
}
static FEED: Mutex<Feed> = Mutex::new(Feed {
    want: vec![],
    until: None,
    alive: false,
    news: vec![],
});
fn feed() -> std::sync::MutexGuard<'static, Feed> {
    FEED.lock().unwrap_or_else(|e| e.into_inner())
}
/// What came in since the last call.
pub fn news() -> Vec<Tick> {
    std::mem::take(&mut feed().news)
}
/// Keep following these symbols for a few more seconds.
pub fn follow(mut ids: Vec<String>) {
    ids.retain(|s| valid(s));
    ids.sort();
    ids.dedup();
    ids.truncate(MOST);
    let mut f = feed();
    if ids.is_empty() {
        f.until = None;
        return;
    }
    f.want = ids;
    f.until = Some(Instant::now() + PATIENCE);
    if !f.alive {
        f.alive = std::thread::Builder::new()
            .name("ticks".into())
            .stack_size(256 * 1024)
            .spawn(work)
            .is_ok();
    }
}
/// What to follow now. Nothing ends the thread, decided under the same lock that starts it.
fn wanted(end: bool) -> Option<Vec<String>> {
    let mut f = feed();
    if f.until.is_some_and(|t| t > Instant::now()) {
        return Some(f.want.clone());
    }
    if end {
        f.alive = false;
        f.want = vec![];
        f.news = vec![];
    }
    None
}
fn work() {
    let mut pause = 1;
    while let Some(ids) = wanted(true) {
        let t = Instant::now();
        let _ = listen(ids);
        // A connection that held for a while starts over quickly, others wait longer each time.
        pause = if t.elapsed().as_secs() > 20 {
            1
        } else {
            (pause * 2).min(60)
        };
        for _ in 0..pause {
            if wanted(false).is_none() {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}
fn say(ws: &Handle, verb: &str, ids: &[String]) -> Result<(), ()> {
    if ids.is_empty() {
        return Ok(());
    }
    let text = serde_json::json!({ verb: ids }).to_string();
    let r = unsafe {
        WinHttpWebSocketSend(
            ws.0,
            WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE,
            text.as_ptr().cast(),
            text.len() as u32,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(())
    }
}
fn dial() -> Result<(Handle, Handle), ()> {
    unsafe {
        let open = |p| Handle::check(p).map_err(|_| ());
        let conn = open(WinHttpConnect(session(), wide(HOST).as_ptr(), 443, 0))?;
        let req = open(WinHttpOpenRequest(
            conn.0,
            wide("GET").as_ptr(),
            wide("/?version=2").as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetTimeouts(req.0, 8000, 8000, 8000, 20000);
        if !strict(&req, 0)
            || WinHttpSetOption(req.0, WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, null(), 0) == 0
            || WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err(());
        }
        // Fails unless the server really switched protocols.
        let ws = open(WinHttpWebSocketCompleteUpgrade(req.0, 0))?;
        Ok((ws, conn))
    }
}
fn listen(mut ids: Vec<String>) -> Result<(), ()> {
    let (ws, _conn) = dial()?;
    say(&ws, "subscribe", &ids)?;
    let mut buf = vec![0u8; 8192];
    let mut text: Vec<u8> = vec![];
    loop {
        let (mut n, mut kind) = (0, 0);
        // Quiet for 20 seconds also ends here. The next round dials again if still wanted.
        let r = unsafe {
            WinHttpWebSocketReceive(
                ws.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut n,
                &mut kind,
            )
        };
        if r != 0 || kind == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE {
            return Err(());
        }
        text.extend_from_slice(&buf[..(n as usize).min(buf.len())]);
        if text.len() > LONGEST {
            return Err(());
        }
        if kind == WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE
            || kind == WINHTTP_WEB_SOCKET_BINARY_FRAGMENT_BUFFER_TYPE
        {
            continue;
        }
        if let Some(t) = read(&text).filter(|t| ids.contains(&t.symbol)) {
            let mut f = feed();
            let room = f.news.len() < MOST;
            match f.news.iter_mut().find(|o| o.symbol == t.symbol) {
                Some(o) if o.time <= t.time => *o = t,
                Some(_) => (),
                None if room => f.news.push(t),
                None => (),
            }
        }
        text.clear();
        let Some(now) = wanted(false) else {
            unsafe {
                WinHttpWebSocketClose(ws.0, 1000, null(), 0);
            }
            return Ok(());
        };
        if now != ids {
            let only = |a: &[String], b: &[String]| -> Vec<String> {
                a.iter().filter(|s| !b.contains(s)).cloned().collect()
            };
            say(&ws, "unsubscribe", &only(&ids, &now))?;
            say(&ws, "subscribe", &only(&now, &ids))?;
            ids = now;
        }
    }
}
/// One message: JSON around a Base64 protobuf. Anything odd is dropped.
fn read(text: &[u8]) -> Option<Tick> {
    let v: serde_json::Value = serde_json::from_slice(text).ok()?;
    if v["type"] != "pricing" {
        return None;
    }
    unpack(&STANDARD.decode(v["message"].as_str()?).ok()?)
}
fn unpack(mut b: &[u8]) -> Option<Tick> {
    fn number(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for i in 0..10 {
            let (&x, rest) = b.split_first()?;
            *b = rest;
            v |= ((x & 127) as u64) << (7 * i);
            if x < 128 {
                return Some(v);
            }
        }
        None
    }
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        if n > b.len() {
            return None;
        }
        let (a, rest) = b.split_at(n);
        *b = rest;
        Some(a)
    }
    let mut t = Tick::default();
    let mut hours = 1;
    while !b.is_empty() {
        let tag = number(&mut b)?;
        match (tag >> 3, tag & 7) {
            (1, 2) => {
                let n = number(&mut b)?;
                let s = std::str::from_utf8(take(&mut b, usize::try_from(n).ok()?)?).ok()?;
                t.symbol = valid(s).then(|| s.to_string())?;
            }
            (f @ (2 | 8), 5) => {
                let x = f32::from_le_bytes(take(&mut b, 4)?.try_into().ok()?);
                // The shortest decimal that gives this value: 25830.05, not 25830.05078.
                let x = x.to_string().parse::<f64>().ok()?;
                if f == 2 {
                    t.price = x;
                } else {
                    t.percent = Some(x).filter(|v| v.abs() < 1e5);
                }
            }
            // Zigzag milliseconds.
            (3, 0) => {
                let v = number(&mut b)?;
                t.time = ((v >> 1) as i64 ^ -((v & 1) as i64)) / 1000;
            }
            (7, 0) => hours = number(&mut b)?,
            (_, 0) => {
                number(&mut b)?;
            }
            (_, 1) => {
                take(&mut b, 8)?;
            }
            (_, 2) => {
                let n = number(&mut b)?;
                take(&mut b, usize::try_from(n).ok()?)?;
            }
            (_, 5) => {
                take(&mut b, 4)?;
            }
            _ => return None,
        }
    }
    // Only regular trading. Early and late trades have their own, thinner prices.
    (hours == 1 && !t.symbol.is_empty() && crate::market::sane(t.price) && t.time > 0).then_some(t)
}
#[cfg(test)]
pub mod tests {
    use super::*;
    fn message(id: &str, price: f32, ms: i64, hours: u8) -> Vec<u8> {
        let mut b = vec![10, id.len() as u8];
        b.extend(id.bytes());
        b.push(0x15);
        b.extend(price.to_le_bytes());
        b.push(0x18);
        let mut z = (ms << 1 ^ ms >> 63) as u64;
        while z > 127 {
            b.push(z as u8 | 128);
            z >>= 7;
        }
        b.push(z as u8);
        b.extend([0x38, hours, 0x45]);
        b.extend((-0.27f32).to_le_bytes());
        b
    }
    #[test]
    fn reads_a_price() {
        let b = message("^NSEI", 25830.05, 1797392991000, 1);
        let text = format!(
            r#"{{"type":"pricing","message":"{}"}}"#,
            STANDARD.encode(&b)
        );
        let t = read(text.as_bytes()).unwrap();
        assert_eq!(
            (t.symbol.as_str(), t.price, t.percent, t.time),
            ("^NSEI", 25830.05, Some(-0.27), 1797392991)
        );
        assert!(unpack(&message("AAPL", 200., 1, 0)).is_none(), "early");
        for bad in [f32::NAN, f32::INFINITY, 0., 3e30] {
            assert!(unpack(&message("AAPL", bad, 5000, 1)).is_none());
        }
        assert!(unpack(&message("A/../B", 5., 5000, 1)).is_none());
    }
    #[test]
    fn broken_messages_never_panic() {
        let good = message("RELIANCE.NS", 1269., 1797392992000, 1);
        for n in 0..good.len() {
            let _ = unpack(&good[..n]);
        }
        let mut seed = 7u64;
        for _ in 0..200_000 {
            let mut b = good.clone();
            for _ in 0..3 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let i = (seed >> 33) as usize % b.len();
                b[i] = (seed >> 20) as u8;
            }
            let _ = unpack(&b);
        }
        for text in [
            "",
            "{}",
            "[]",
            r#"{"type":"pricing","message":"%%"}"#,
            "\u{0}",
        ] {
            assert!(read(text.as_bytes()).is_none());
        }
        let _ = unpack(&[0xff; 64]);
        let _ = unpack(&[10, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 1]);
    }
    #[test]
    #[ignore = "opens the live public price stream"]
    fn live_stream() {
        let ids = || vec!["BTC-USD".to_string(), "^NSEI".into(), "ETH-USD".into()];
        let mut count = 0;
        for i in 0..20 {
            follow(ids());
            for t in news() {
                count += 1;
                println!("{i:2}s {} {} {:?}", t.symbol, t.price, t.percent);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        assert!(count > 3);
        // Nobody asks any more, so the thread and its connection go away.
        std::thread::sleep(PATIENCE + Duration::from_secs(22));
        let f = feed();
        assert!(!f.alive && f.news.is_empty());
    }
}
