//! Public intraday chart feed and symbol search. Never interpolate missing quotes
//! or fabricate prices.
use crate::{
    creator::http,
    draw::*,
    live,
    model::{Motion, Tile},
    sky,
};
use chrono::{DateTime, Local};
use serde_json::Value;

pub const MOST: usize = 12;
/// Where the add button sits on the card.
/// Where symbols are added.
pub fn plus_at(t: &Tile) -> (f32, f32) {
    if t.spec.span() == 1 {
        (157., 24.)
    } else {
        (352., 28.)
    }
}

pub fn normalize(src: &str) -> Result<String, String> {
    let mut list = vec![];
    for name in src
        .split([',', ';', '|'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let upper = name.to_ascii_uppercase();
        let id = match upper.as_str() {
            "NIFTY" | "NIFTY 50" | "NIFTY50" => "^NSEI",
            "SENSEX" => "^BSESN",
            "BANKNIFTY" | "BANK NIFTY" => "^NSEBANK",
            "S&P 500" | "SP500" => "^GSPC",
            "NASDAQ" => "^IXIC",
            "DOW JONES" => "^DJI",
            "BITCOIN" => "BTC-USD",
            x => x,
        };
        if !valid(id) {
            return Err("Enter ticker symbols or index aliases separated by commas.".into());
        }
        if !list.iter().any(|x| x == id) {
            list.push(id.to_owned());
        }
    }
    if list.len() > MOST {
        return Err("Use up to 12 symbols per watchlist.".into());
    }
    Ok(if list.is_empty() {
        "^NSEI, ^BSESN, AAPL, ^GSPC".into()
    } else {
        list.join(", ")
    })
}
pub fn valid(id: &str) -> bool {
    (1..=24).contains(&id.len())
        && id
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || b".-^=&_".contains(&v))
}
pub fn symbol(t: &Tile) -> &str {
    let mut it = t.spec.text.split(", ");
    let n = it.clone().count().max(1);
    it.nth(t.page as usize % n).unwrap_or("AAPL")
}
/// Show another symbol, with the quote it had last time.
pub fn turn(t: &mut Tile, page: usize) {
    let n = t.spec.text.split(", ").count().max(1);
    t.page = (page % n) as u8;
    let id = symbol(t).to_string();
    if t.quote.symbol != id {
        t.quote = t.quotes.get(&id).cloned().unwrap_or_default();
    }
}
/// Add a symbol to the watchlist and show it, or take it off.
pub fn toggle(t: &mut Tile, id: &str) -> Result<bool, String> {
    let id = id.to_ascii_uppercase();
    if !valid(&id) {
        return Err("This symbol is not supported.".into());
    }
    let mut list: Vec<_> = t.spec.text.split(", ").map(str::to_string).collect();
    if let Some(i) = list.iter().position(|x| *x == id) {
        if list.len() == 1 {
            return Err("Keep at least one symbol.".into());
        }
        list.remove(i);
        let at = t.page as usize;
        t.spec.text = list.join(", ");
        turn(t, if at > i { at - 1 } else { at });
        return Ok(false);
    }
    let text = format!("{}, {id}", t.spec.text);
    if list.len() >= MOST || text.len() > 200 {
        return Err("This watchlist is full. Remove a symbol first.".into());
    }
    t.spec.text = text;
    turn(t, list.len());
    Ok(true)
}
/// The symbol to read next. The one on show comes first, then the rest quietly.
pub fn wanted(t: &Tile, now: i64) -> Option<String> {
    let id = symbol(t);
    if t.quote.due(id, now) {
        return Some(id.into());
    }
    t.spec
        .text
        .split(", ")
        .find(|s| *s != id && t.quotes.get(*s).is_none_or(|q| now - q.updated > 900))
        .map(str::to_string)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub symbol: String,
    pub name: String,
    pub place: String,
    pub sort: String,
}
impl Hit {
    pub fn plain(symbol: &str) -> Self {
        Self {
            symbol: symbol.into(),
            name: symbol.trim_start_matches('^').into(),
            place: String::new(),
            sort: "Stock".into(),
        }
    }
}
/// What a new search offers before anything is typed.
pub fn popular() -> Vec<Hit> {
    [
        ("^NSEI", "NIFTY 50", "NSE", "Index"),
        ("^BSESN", "BSE SENSEX", "BSE", "Index"),
        ("^GSPC", "S&P 500", "US", "Index"),
        ("BTC-USD", "Bitcoin", "USD", "Crypto"),
        ("ETH-USD", "Ethereum", "USD", "Crypto"),
        ("NVDA", "NVIDIA", "NASDAQ", "Stock"),
        ("RELIANCE.NS", "Reliance Industries", "NSE", "Stock"),
        ("GC=F", "Gold", "COMEX", "Future"),
    ]
    .iter()
    .map(|(a, b, c, d)| Hit {
        symbol: a.to_string(),
        name: b.to_string(),
        place: c.to_string(),
        sort: d.to_string(),
    })
    .collect()
}
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
pub fn search(query: &str) -> Result<Vec<Hit>, String> {
    let v = http(
        "query1.finance.yahoo.com",
        &format!(
            "/v1/finance/search?q={}&quotesCount=10&newsCount=0",
            encode(query.trim())
        ),
        "",
        "",
    )?;
    Ok(hits(&v))
}
fn hits(v: &Value) -> Vec<Hit> {
    v["quotes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|q| {
            let symbol = q["symbol"].as_str()?.to_string();
            let text = |k: &str| tidy(q[k].as_str().unwrap_or(""), 80);
            let name = [text("longname"), text("shortname"), symbol.clone()]
                .into_iter()
                .find(|s| !s.is_empty())?;
            valid(&symbol).then(|| Hit {
                symbol,
                name,
                place: text("exchDisp"),
                sort: sort(q["quoteType"].as_str().unwrap_or("")).into(),
            })
        })
        .take(10)
        .collect()
}
fn sort(kind: &str) -> &'static str {
    match kind {
        "INDEX" => "Index",
        "CRYPTOCURRENCY" => "Crypto",
        "CURRENCY" => "Currency",
        "FUTURE" => "Future",
        "ETF" => "ETF",
        "MUTUALFUND" => "Fund",
        _ => "Stock",
    }
}
/// One calm color per kind of asset.
pub fn tint(sort: &str) -> u32 {
    match sort {
        "Index" => 0xff7d8bff,
        "Crypto" => 0xffffa63d,
        "Currency" => 0xff39b8c9,
        "Future" => 0xffd9b44a,
        "ETF" | "Fund" => 0xffb07cff,
        _ => 0xff3fa7f5,
    }
}
#[derive(Clone, Debug, Default)]
pub struct Quote {
    pub symbol: String,
    pub updated: i64,
    pub error: bool,
    pub price: f64,
    pub percent: Option<f64>,
    /// Minute prices of one session, as seconds and value.
    points: Vec<(i64, f64)>,
    /// The close before this session.
    prior: Option<f64>,
    low: f64,
    high: f64,
    /// When the stream last spoke, the price it replaced, and when (ms), for the glide.
    heard: i64,
    from: f64,
    moved: i64,
    pub unit: String,
    name: String,
    pub sort: String,
    stamp: i64,
    start: i64,
    end: i64,
}
impl Quote {
    pub fn hit(&self) -> Hit {
        if self.name.is_empty() {
            return Hit::plain(&self.symbol);
        }
        Hit {
            symbol: self.symbol.clone(),
            name: self.name.clone(),
            place: self.unit.clone(),
            sort: self.sort.clone(),
        }
    }
    fn open(&self, now: i64) -> bool {
        self.start <= now && now < self.end
    }
    pub fn due(&self, id: &str, now: i64) -> bool {
        if self.symbol != id {
            return true;
        }
        // Around the hour at which this market opened last, look for the new session.
        let bell = (now - self.start + 60).rem_euclid(86400) < 360;
        let retry = if self.error {
            180
        } else if self.open(now) {
            // The stream brings prices. The chart only fills gaps then.
            if now - self.heard < 60 {
                300
            } else {
                20
            }
        } else if self.open(self.updated) || bell || self.late(now) {
            20
        } else {
            900
        };
        now - self.updated >= retry || self.updated > now + 5
    }
    /// Worth a place in the live stream: trading now, or about to.
    pub fn trades(&self, now: i64) -> bool {
        self.start - 90 <= now && now < self.end + 30 || self.late(now)
    }
    /// Some exchanges send prices 15 minutes late, so their day ends later here.
    fn late(&self, now: i64) -> bool {
        (self.end..self.end + 1200).contains(&now) && self.stamp < self.end - 60
    }
    /// Milliseconds until the next moment this quote changes by itself.
    pub fn pause(&self, now: i64) -> u32 {
        if self.trades(now) {
            1000
        } else if self.start > now {
            (self.start - now).min(30) as u32 * 1000
        } else {
            30000
        }
    }
    /// The opening bell clears yesterday's line. True when it just rang.
    pub fn begin(&mut self, now: i64) -> bool {
        let old = self.open(now) && self.stamp < self.start && !self.points.is_empty();
        if old {
            self.points.clear();
            self.percent = None;
            self.prior = Some(self.price);
            self.low = self.price;
            self.high = self.price;
            self.updated = 0;
        }
        old
    }
    /// A live price. Older ones and those outside the session change nothing.
    pub fn hear(&mut self, t: &crate::ticks::Tick, ms: i64) -> bool {
        let now = ms / 1000;
        if t.symbol != self.symbol || t.time < self.stamp || t.time > now + 120 {
            return false;
        }
        if !self.open(t.time) {
            return false;
        }
        self.begin(now);
        self.heard = now;
        self.error = false;
        self.stamp = t.time;
        if t.price == self.price && !self.points.is_empty() {
            return false;
        }
        if self.points.is_empty() {
            self.low = t.price;
            self.high = t.price;
        }
        self.from = self.price;
        self.moved = ms;
        self.price = t.price;
        self.percent = self.prior.map(|p| 100. * (t.price - p) / p).or(t.percent);
        self.low = self.low.min(t.price);
        self.high = self.high.max(t.price);
        // The very first point is the opening price and stays.
        let n = self.points.len();
        match self.points.last_mut() {
            Some(p) if n > 1 && p.0 / 60 == t.time / 60 => *p = (t.time, t.price),
            _ if n < LONGEST => self.points.push((t.time, t.price)),
            _ => (),
        }
        true
    }
    /// Take a fresh chart, without going back in time when the stream was ahead.
    pub fn renew(&mut self, mut new: Self) {
        if self.symbol == new.symbol && self.stamp > new.stamp {
            if self.start > new.start {
                self.updated = new.updated;
                return;
            }
            if self.start == new.start && self.stamp >= self.start {
                let last = new.points.last().map_or(0, |p| p.0 / 60);
                new.points
                    .extend(self.points.iter().filter(|p| p.0 / 60 > last));
                new.points.truncate(LONGEST);
                new.price = self.price;
                new.stamp = self.stamp;
                new.low = new.low.min(self.price);
                new.high = new.high.max(self.price);
                new.percent = new
                    .prior
                    .map(|p| 100. * (new.price - p) / p)
                    .or(self.percent);
            }
        }
        if self.symbol == new.symbol {
            new.heard = self.heard;
            (new.from, new.moved) = (self.from, self.moved);
        }
        *self = new;
    }
    /// The hours the chart spans. Before the bell that is the session before.
    fn span(&self) -> (i64, i64) {
        let long = (self.end - self.start).max(3600);
        match self.points.first() {
            Some(p) if p.0 < self.start => {
                // Whole days back keep the opening hour, also over a weekend.
                let days = (self.start - p.0 + 86399) / 86400;
                let a = self.start - days * 86400;
                (a.min(p.0), a + long)
            }
            _ => (self.start, self.start + long),
        }
    }
    pub fn fail(&mut self, id: &str, now: i64) {
        if self.symbol != id {
            *self = Self::default();
        }
        self.symbol = id.into();
        self.error = true;
        self.updated = now;
    }
    #[cfg(test)]
    pub fn sample(id: &str, name: &str, unit: &str, price: f64, percent: f64, now: i64) -> Self {
        let from = price / (1. + percent / 100.);
        let points = (0..180)
            .map(|i| {
                let k = i as f64 / 179.;
                let calm = (k * (1. - k) * 4.).sqrt();
                let v = from
                    + (price - from) * k
                    + price * 0.004 * calm * ((k * 17.).sin() + 0.6 * (k * 41. + 1.).sin());
                (now - 10740 + i * 60, v)
            })
            .collect::<Vec<_>>();
        let low = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let high = points.iter().map(|p| p.1).fold(0., f64::max);
        Self {
            symbol: id.into(),
            updated: now,
            error: false,
            price,
            percent: Some(percent),
            points,
            prior: Some(from),
            low,
            high,
            heard: now,
            from: price,
            moved: 0,
            unit: unit.into(),
            name: name.into(),
            sort: if id.starts_with('^') {
                "Index"
            } else {
                "Stock"
            }
            .into(),
            stamp: now,
            start: now - 10740,
            end: now + 11760,
        }
    }
    /// The same quote some minutes after the bell, or just before the first price.
    #[cfg(test)]
    pub fn early(mut self, minutes: usize, closed: bool) -> Self {
        let now = self.stamp;
        if closed {
            self.start = now + 4000 - 86400;
            self.end = self.start + 22500;
            let n = self.points.len() as i64;
            for (i, p) in self.points.iter_mut().enumerate() {
                p.0 = self.start + i as i64 * 22500 / n;
            }
            self.stamp = self.end;
            return self;
        }
        self.start = now - minutes as i64 * 60;
        self.end = self.start + 22500;
        let n = self.points.len() - minutes.min(self.points.len());
        self.points.drain(..n);
        for (i, p) in self.points.iter_mut().enumerate() {
            p.0 = self.start + i as i64 * 60;
        }
        if minutes == 0 {
            self.stamp = self.start - 60000;
            self.percent = None;
            self.prior = Some(self.price);
        }
        self
    }
}
/// Minutes kept per symbol: a whole day of trading around the clock.
const LONGEST: usize = 1500;
/// Prices a market could show. Anything else is a broken reply.
pub fn sane(v: f64) -> bool {
    v.is_finite() && v > 1e-9 && v < 1e12
}
/// Text from the network: one line, no control characters, no endless names.
fn tidy(s: &str, most: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(most)
        .collect::<String>()
        .trim()
        .into()
}
pub fn fetch(id: &str) -> Result<Quote, String> {
    let v = http(
        "query1.finance.yahoo.com",
        &format!("/v8/finance/chart/{}?range=1d&interval=1m", encode(id)),
        "",
        "",
    )?;
    parse(id, &v).ok_or_else(|| "Quote unavailable".into())
}
fn parse(id: &str, data: &Value) -> Option<Quote> {
    let result = &data["chart"]["result"][0];
    let m = &result["meta"];
    let period = &m["currentTradingPeriod"]["regular"];
    let price = m["regularMarketPrice"].as_f64().filter(|v| sane(*v))?;
    let now = Local::now().timestamp();
    let near = |t: &i64| (1..now + 7 * 86400).contains(t);
    let stamp = m["regularMarketTime"].as_i64().filter(near)?;
    let (start, end) = match (period["start"].as_i64(), period["end"].as_i64()) {
        (Some(a), Some(b)) if near(&a) && (60..=172800).contains(&b.saturating_sub(a)) => (a, b),
        _ => (0, 0),
    };
    let mut prior = m["previousClose"]
        .as_f64()
        .or_else(|| m["chartPreviousClose"].as_f64())
        .filter(|v| sane(*v));
    let quote = &result["indicators"]["quote"][0];
    let empty = vec![];
    let times = result["timestamp"].as_array().unwrap_or(&empty);
    let mut points: Vec<(i64, f64)> = vec![];
    for (t, v) in times
        .iter()
        .zip(quote["close"].as_array().unwrap_or(&empty))
        .take(LONGEST - 2)
    {
        if let (Some(t), Some(v)) = (t.as_i64().filter(near), v.as_f64().filter(|v| sane(*v))) {
            // The line starts with the first trade, not a minute later.
            let first = points
                .is_empty()
                .then(|| quote["open"][0].as_f64())
                .flatten();
            if let Some(o) = first.filter(|v| sane(*v)) {
                points.push((t, o));
                points.push((t + 59, v));
            } else if points.last().is_none_or(|p| p.0 < t) {
                points.push((t, v));
            }
        }
    }
    let begun = start <= now && now < end;
    if begun {
        points.retain(|p| p.0 >= start);
    }
    if !begun || stamp >= start {
        match points.last_mut() {
            Some(p) if p.0 / 60 >= stamp / 60 => p.1 = price,
            _ => points.push((stamp, price)),
        }
    } else {
        // Trading has begun and this feed has nothing yet. Yesterday's close is the baseline.
        points.clear();
        prior = Some(price);
    }
    let percent = if begun && stamp < start {
        None
    } else {
        prior.map(|p| 100. * (price - p) / p)
    };
    let edge = |key: &str, pick: fn(f64, f64) -> f64| {
        let v = points.iter().map(|p| p.1).fold(price, pick);
        match m[key].as_f64().filter(|v| sane(*v)) {
            Some(d) if !begun || stamp >= start => pick(v, d),
            _ => v,
        }
    };
    let low = edge("regularMarketDayLow", f64::min);
    let high = edge("regularMarketDayHigh", f64::max);
    Some(Quote {
        symbol: id.to_string(),
        updated: Local::now().timestamp(),
        error: false,
        price,
        percent,
        points,
        prior,
        low,
        high,
        heard: 0,
        from: price,
        moved: 0,
        name: ["longName", "shortName", "fullExchangeName"]
            .iter()
            .map(|k| tidy(m[*k].as_str().unwrap_or(""), 60))
            .find(|s| !s.is_empty())
            .unwrap_or_else(|| id.into()),
        sort: sort(m["instrumentType"].as_str().unwrap_or("")).into(),
        unit: tidy(m["currency"].as_str().unwrap_or(""), 8),
        stamp,
        start,
        end,
    })
}
/// Digits grouped the way the currency's readers expect.
pub fn money(v: f64, unit: &str, sort: &str) -> String {
    let places = if v.abs() < 1. {
        5
    } else if v.abs() < 10. && sort != "Stock" {
        4
    } else {
        2
    };
    let text = format!("{:.places$}", v.abs());
    let (whole, rest) = text.split_once('.').unwrap_or((&text, "00"));
    let mut out = String::new();
    for (i, ch) in whole.chars().enumerate() {
        let left = whole.len() - i;
        let split = if unit == "INR" {
            left == 3 || left > 3 && (left - 3) % 2 == 0
        } else {
            left % 3 == 0
        };
        if i > 0 && split {
            out.push(',');
        }
        out.push(ch);
    }
    let mark = match unit {
        _ if sort == "Index" => "",
        "USD" => "$",
        "INR" => "₹",
        "EUR" => "€",
        "GBP" => "£",
        "JPY" | "CNY" => "¥",
        "KRW" => "₩",
        _ => "",
    };
    format!("{}{mark}{out}.{rest}", if v < 0. { "-" } else { "" })
}
fn plus(c: &mut Canvas, t: &Tile) {
    let (x, y) = plus_at(t);
    c.dot(
        x,
        y,
        if t.spec.span() == 1 { 11.5 } else { 14. },
        0x2effffff,
    );
    c.line(x - 5.5, y, x + 5.5, y, 1.8, WHITE);
    c.line(x, y - 5.5, x, y + 5.5, 1.8, WHITE);
}
/// The square: one symbol at a time, with its day as a line.
fn small(c: &mut Canvas, t: &Tile, time: &DateTime<Local>) {
    let q = &t.quote;
    let id = symbol(t);
    let ready = q.symbol == id && q.price > 0.;
    let change = if ready { q.percent.unwrap_or(0.) } else { 0. };
    let color = if change >= 0. {
        t.spec.accent(0xff3fe0ae)
    } else {
        0xffff6f86
    };
    let back = [
        (0., mix(0xff141b2e, color, 0.14)),
        (0.55, 0xff0d1322),
        (1., mix(0xff090d18, color, 0.16)),
    ];
    c.blend(0., 0., 180., 180., 0., 62., &back);
    c.glow(140., 20., 110., fade(color, 0.24));
    plus(c, t);
    let n = t.spec.text.split(", ").count().max(1);
    let x0 = 90. - (n as f32 - 1.) * 4.;
    for i in 0..n {
        let on = i == t.page as usize % n;
        let col = if on { WHITE } else { 0x50ffffff };
        c.dot(x0 + i as f32 * 8., 170., 1.8, col);
    }
    if !ready {
        c.label(id.trim_start_matches('^'), 16., 25., 124., 14.5, 1, WHITE);
        let failed = q.error && q.symbol == id;
        let text = if failed {
            "Unavailable"
        } else {
            "One moment…"
        };
        return c.label(text, 16., 66., 150., 18., 1, 0xe0ffffff);
    }
    c.label(&q.name, 16., 25., 124., 14.5, 1, WHITE);
    let now = time.timestamp();
    let state = if q.error {
        "Offline"
    } else if !q.open(now) {
        "Closed"
    } else if now - q.stamp < 120 {
        "Live"
    } else {
        "Delayed"
    };
    c.label(
        &format!("{}  ·  {state}", q.sort),
        16.,
        42.,
        124.,
        11.,
        0,
        0xffb4bfd6,
    );
    let price = money(q.price, &q.unit, &q.sort);
    let mut size = 25.;
    while size > 15. && c.measure(&price, size, 1) > 150. {
        size -= 1.;
    }
    c.label(&price, 16., 69., 156., size, 1, WHITE);
    let text = if q.percent.is_none() {
        "–".into()
    } else {
        format!(
            "{} {:.2}%",
            if change >= 0. { "▲" } else { "▼" },
            change.abs()
        )
    };
    c.label(&text, 16., 90., 150., 13., 1, color);
    let (lo, hi) = (q.low, q.high.max(q.low + q.price.abs() * 1e-6 + 1e-9));
    let (from, till) = q.span();
    let point = |(at, v): (i64, f64)| {
        let k = ((at - from) as f32 / (till - from).max(1) as f32).clamp(0., 1.);
        (
            12. + 156. * k,
            154. - 44. * ((v - lo) / (hi - lo)).clamp(0., 1.) as f32,
        )
    };
    let step = (q.points.len() / 40).max(1);
    let mut line: Vec<_> = q.points.iter().step_by(step).map(|p| point(*p)).collect();
    if let Some(last) = q.points.last() {
        line.push(point((last.0.max(q.stamp), q.price)));
    }
    if line.len() < 2 {
        return;
    }
    let (ex, ey) = *line.last().unwrap();
    let mut area = vec![(line[0].0, 162.)];
    area.extend(&line);
    area.push((ex, 162.));
    c.poly_grad(&area, 108., 162., fade(color, 0.34), fade(color, 0.));
    c.stroke(&line, 2., color, true);
    c.glow(ex, ey, 11., fade(color, 0.7));
    c.dot(ex, ey, 2.8, WHITE);
}
pub fn paint(c: &mut Canvas, t: &Tile, time: &DateTime<Local>) {
    if t.spec.span() == 1 {
        return small(c, t, time);
    }
    let q = &t.quote;
    let id = symbol(t);
    let ready = q.symbol == id && q.price > 0.;
    let change = if ready { q.percent.unwrap_or(0.) } else { 0. };
    let still = t.spec.motion == Motion::Still;
    let s = live::beat(t, time) as f32;
    let up = change >= 0.;
    let color = if up {
        t.spec.accent(0xff3fe0ae)
    } else {
        0xffff6f86
    };
    // A bigger day moves the whole card more.
    let mood = (change.abs() / 2.5).min(1.) as f32;
    c.blend(
        0.,
        0.,
        380.,
        180.,
        0.,
        62.,
        &[
            (0., mix(0xff141b2e, color, 0.1 + 0.06 * mood)),
            (0.55, 0xff0d1322),
            (1., mix(0xff090d18, color, 0.16)),
        ],
    );
    c.glow(
        300. + 34. * (s * 0.17).sin(),
        30. + 16. * (s * 0.23).cos(),
        170.,
        fade(color, 0.2 + 0.12 * mood),
    );
    c.glow(
        60. + 30. * (s * 0.13).cos(),
        176.,
        130.,
        fade(mix(color, 0xff4d6bff, 0.6), 0.22),
    );
    let n = t.spec.text.split(", ").count().max(1);
    let dots = |c: &Canvas| {
        // One bead per symbol, green or red with its day.
        let x0 = 362. - (n as f32 - 1.) * 10.;
        for (i, s) in t.spec.text.split(", ").enumerate() {
            let x = x0 + i as f32 * 10.;
            let p = if s == q.symbol {
                q.percent
            } else {
                t.quotes.get(s).and_then(|q| q.percent)
            };
            let col = match p {
                Some(v) if v < 0. => 0xffff6f86,
                Some(_) => 0xff3fe0ae,
                None => 0x60ffffff,
            };
            if i == t.page as usize % n {
                c.dot(x, 166., 5., fade(col, 0.35));
                c.dot(x, 166., 3., col);
            } else {
                c.dot(x, 166., 2.2, fade(col, 0.75));
            }
        }
    };
    if !ready {
        let failed = q.error && q.symbol == id;
        c.label(id, 20., 30., 260., 18., 1, WHITE);
        let mut pts = vec![];
        for i in 0..=38 {
            let x = i as f32 * 10.;
            pts.push((
                x,
                112. + 9. * (x * 0.03 + s * 1.3).sin() + 5. * (x * 0.07 - s).sin(),
            ));
        }
        c.stroke(&pts, 2., 0x50ffffff, true);
        c.label(
            if failed {
                "Quote unavailable"
            } else {
                "Reading the market…"
            },
            20.,
            60.,
            300.,
            20.,
            1,
            0xe8ffffff,
        );
        if failed {
            c.label(
                "Check your connection or pick another symbol",
                20.,
                84.,
                320.,
                13.,
                0,
                0xffb9c3d8,
            );
        }
        dots(c);
        plus(c, t);
        return;
    }
    let now = time.timestamp();
    let open = q.open(now);
    let (lo, hi) = (q.low, q.high);
    // The whole session is the width of the card, so the line starts at the left with the
    // opening bell and reaches the right edge at the close.
    let (from, till) = q.span();
    let (x0, x1) = if open { (9., 368.) } else { (-4., 348.) };
    let across = |t: i64| x0 + (x1 - x0) * ((t - from) as f32 / (till - from) as f32).clamp(0., 1.);
    // The close before belongs in the picture unless the day has left it far behind.
    let base = q
        .prior
        .filter(|p| (lo - p).max(p - hi).max(0.) <= (hi - lo).max(q.price * 2e-4) * 1.2);
    let (bot, top) = (
        base.map_or(lo, |p| p.min(lo)),
        base.map_or(hi, |p| p.max(hi)),
    );
    let level = |v: f64| {
        if top > bot {
            143. - 46. * ((v - bot) / (top - bot)) as f32
        } else {
            120.
        }
    };
    // A new price glides into place. The number itself is always exact.
    let glide = if still || q.from <= 0. {
        1.
    } else {
        smooth(0., 700., (time.timestamp_millis() - q.moved) as f32)
    };
    let shown = q.from + (q.price - q.from) * glide as f64;
    // Average the day into gentle steps. The first and the last point stay exact.
    let tip = across(q.points.last().map_or(from, |p| p.0.max(q.stamp)));
    let n_pts = q.points.len();
    let steps = n_pts.min(((tip / 348. * 56.) as usize).max(7));
    let mut marks: Vec<(f32, f32)> = (0..steps)
        .map(|i| {
            let a = i * n_pts / steps;
            let b = ((i + 1) * n_pts / steps).max(a + 1);
            let part = &q.points[a..b];
            if i == 0 {
                (across(part[0].0), level(part[0].1))
            } else if i + 1 == steps {
                (tip, level(shown))
            } else {
                let mean = part.iter().map(|p| p.1).sum::<f64>() / (b - a) as f64;
                (across(part[part.len() / 2].0), level(mean))
            }
        })
        .collect();
    if marks.is_empty() {
        marks.push((x0, level(q.price)));
    }
    if marks.len() == 1 {
        marks.insert(0, (marks[0].0 - 1., marks[0].1));
    }
    let curve = live::spline(&marks, 6);
    let (ex, ey) = *curve.last().unwrap();
    if let Some(p) = base {
        let y = level(p);
        for i in 0..44 {
            let x = 4. + i as f32 * 8.6;
            c.line(x, y, x + 3.4, y, 1., 0x3affffff);
        }
    }
    if open && ex < 300. {
        if let Some(d) = DateTime::from_timestamp(q.end, 0) {
            let d = d.with_timezone(&Local).format("%H:%M").to_string();
            let w = c.measure(&d, 10., 0);
            let y = base.map_or(120., level);
            c.label(
                &d,
                370. - w,
                if y > 116. { y - 9. } else { y + 9. },
                w + 6.,
                10.,
                0,
                0x90ffffff,
            );
        }
    }
    // The line flows in from the left when a symbol comes up.
    let k = live::since(t, time, 850.);
    let st = c.save(0., 0., 1.);
    c.clip_box(0., 0., (380. * k).max(1.), 180.);
    let edge = if open { ex } else { 384. };
    // The day as landscape: water under the line, drifting in layers.
    for i in 0..3 {
        let q = i as f32;
        let mut sea: Vec<_> = curve
            .iter()
            .step_by(if curve.len() > 40 { 3 } else { 1 })
            .chain([&(ex, ey), &(edge, ey)])
            .map(|(x, y)| {
                let swell = (x * 0.026 + s * (0.5 + 0.2 * q) + q * 2.).sin() * (2.5 + q);
                (*x, y + 5. + q * 12. + swell)
            })
            .collect();
        let top = sea.iter().map(|p| p.1).fold(180., f32::min);
        sea.push((edge, 184.));
        sea.insert(0, (curve[0].0, 184.));
        c.poly_grad(
            &sea,
            top,
            182.,
            fade(mix(color, 0xff6b86ff, 0.16 * q), 0.26 - 0.05 * q),
            fade(color, 0.03),
        );
    }
    c.stroke(&curve, 6., fade(color, 0.16), true);
    c.stroke(&curve, 2.3, mix(color, 0xffffffff, 0.12), true);
    // Motes lift off a rising line and fall from a falling one.
    if !still {
        for i in 0..14 {
            let h = sky::hash(i + 700);
            let p = (s * (0.07 + 0.08 * h) + sky::hash(i + 730)).fract();
            let at = curve[(sky::hash(i + 760) * (curve.len() - 1) as f32) as usize];
            let y = at.1 + if up { -p * 46. } else { p * 40. };
            c.dot(
                at.0 + (s * 0.8 + i as f32).sin() * 5.,
                y,
                0.8 + 1.1 * h,
                fade(color, 0.7 * (1. - p) * smooth(0., 0.15, p)),
            );
        }
    }
    c.restore(st);
    let lit = smooth(0.85, 1., k);
    c.glow(ex, ey, 18., fade(color, 0.75 * lit));
    if open && !q.error && !still && now - q.stamp < 120 {
        let p = (s * 0.7).fract();
        c.dot(ex, ey, 3. + 11. * p, fade(color, 0.45 * (1. - p) * lit));
    }
    c.dot(ex, ey, 3.6 * lit, WHITE);
    // Badge, name and where it trades.
    let badge = t.spec.accent(tint(&q.sort));
    c.blend(
        18.,
        14.,
        32.,
        32.,
        10.,
        60.,
        &[(0., mix(badge, 0xffffffff, 0.3)), (1., badge)],
    );
    let letter = q.name.chars().find(|c| c.is_alphanumeric()).unwrap_or('•');
    c.center(
        &letter.to_uppercase().to_string(),
        34.,
        29.,
        30.,
        17.,
        1,
        WHITE,
    );
    c.label(&q.name, 59., 22.5, 250., 14.5, 1, WHITE);
    let plain = id.trim_start_matches('^');
    let clock = |t: i64| {
        DateTime::from_timestamp(t, 0)
            .map(|d| d.with_timezone(&Local))
            .unwrap_or(*time)
            .format("%H:%M")
    };
    let state = if q.error {
        "Offline".into()
    } else if open && q.stamp < q.start {
        "Waiting for the first price".into()
    } else if open && now - q.stamp < 120 {
        "Live".into()
    } else if open {
        // A quiet stock, or a feed that is behind. Either way, say how old it is.
        format!("As of {}", clock(q.stamp))
    } else if (0..3600).contains(&(q.start - now)) {
        format!("Opens {}", clock(q.start))
    } else {
        let d = DateTime::from_timestamp(q.stamp, 0)
            .map(|d| d.with_timezone(&Local))
            .unwrap_or(*time);
        if d.date_naive() == time.date_naive() {
            format!("Closed {}", d.format("%H:%M"))
        } else {
            format!("Closed {}", d.format("%a"))
        }
    };
    c.label(
        &format!("{plain}  ·  {}  ·  {state}", q.sort),
        59.,
        40.,
        250.,
        11.5,
        0,
        0xffb4bfd6,
    );
    let price = money(q.price, &q.unit, &q.sort);
    // A moment of color says which way it just went.
    let flash = if still || q.moved == 0 || !open {
        0.
    } else {
        0.75 * (1. - smooth(250., 1000., (time.timestamp_millis() - q.moved) as f32))
    };
    let way = if q.price >= q.from {
        0xff3fe0ae
    } else {
        0xffff6f86
    };
    c.label(&price, 18., 73., 236., 33., 1, mix(WHITE, way, flash));
    let w = c.measure(&price, 33., 1).min(230.);
    let text = if q.percent.is_none() {
        "–".into()
    } else {
        format!("{} {:.2}%", if up { "▲" } else { "▼" }, change.abs())
    };
    let pw = c.measure(&text, 13., 1) + 18.;
    let color = if q.percent.is_none() {
        0xffb4bfd6
    } else {
        color
    };
    c.rect(w + 32., 62., pw, 23., 11.5, fade(color, 0.2));
    c.center(&text, w + 32. + pw / 2., 73., pw, 13., 1, color);
    // Today's range, with a marker at the current price.
    if hi > lo {
        c.rect(18., 164.5, 92., 3., 1.5, 0x30ffffff);
        let at = ((q.price - lo) / (hi - lo)) as f32;
        c.dot(18. + 92. * at, 166., 4., WHITE);
        c.label(
            &format!("{} – {}", money(lo, "", &q.sort), money(hi, "", &q.sort)),
            120.,
            165.5,
            150.,
            11.,
            0,
            0xd8ffffff,
        );
    }
    dots(c);
    plus(c, t);
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Spec};
    #[test]
    fn symbols() {
        assert_eq!(
            normalize("Nifty 50, aapl, Sensex, AAPL").unwrap(),
            "^NSEI, AAPL, ^BSESN"
        );
        assert_eq!(normalize("DOW, M&M.NS").unwrap(), "DOW, M&M.NS");
        assert!(normalize("a/b").is_err());
    }
    #[test]
    fn watchlist_grows_and_shrinks() {
        let mut t = Tile::new(Spec::template(Kind::Stocks), false);
        assert_eq!(toggle(&mut t, "btc-usd"), Ok(true));
        assert_eq!(symbol(&t), "BTC-USD");
        assert_eq!(toggle(&mut t, "^NSEI"), Ok(false));
        assert_eq!(symbol(&t), "BTC-USD");
        for i in 0..MOST - 4 {
            toggle(&mut t, &format!("A{i}")).unwrap();
        }
        assert!(toggle(&mut t, "FULL").is_err());
        assert!(t.spec.clone().validate().is_ok());
    }
    #[test]
    fn prices_read_naturally() {
        assert_eq!(money(1234567.5, "INR", "Stock"), "₹12,34,567.50");
        assert_eq!(money(1234567.5, "USD", "Crypto"), "$1,234,567.50");
        assert_eq!(money(24871.1, "INR", "Index"), "24,871.10");
        assert_eq!(money(0.081234, "USD", "Crypto"), "$0.08123");
    }
    /// A reply as Yahoo sends it, for a session that started `ago` seconds ago.
    fn reply(now: i64, ago: i64, last: i64, close: &[Option<f64>]) -> Value {
        let start = now - ago;
        let times: Vec<i64> = (0..close.len() as i64).map(|i| start + i * 60).collect();
        serde_json::json!({"chart":{"result":[{"meta":{"regularMarketPrice":19.0,"regularMarketTime":last,
            "previousClose":20,"currentTradingPeriod":{"regular":{"start":start,"end":start+22500}}},
            "timestamp":times,"indicators":{"quote":[{"open":[21.0],"close":close}]}}]}})
    }
    fn tick(price: f64, time: i64) -> crate::ticks::Tick {
        crate::ticks::Tick {
            symbol: "ABC".into(),
            price,
            percent: None,
            time,
        }
    }
    #[test]
    fn hours_and_missing_prices() {
        let now = Local::now().timestamp();
        let v = reply(now, 180, now, &[Some(20.), None, Some(18.)]);
        let q = parse("ABC", &v).unwrap();
        assert!(q.open(now) && !q.open(q.end));
        assert_eq!(q.percent, Some(-5.));
        let values: Vec<f64> = q.points.iter().map(|p| p.1).collect();
        assert_eq!(values, [21., 20., 18., 19.]);
        assert_eq!(q.points[0].0, q.start, "the line starts at the bell");
        assert_eq!(q.span(), (q.start, q.end));
    }
    #[test]
    fn the_bell_starts_a_new_line() {
        let now = Local::now().timestamp();
        // Fetched before trading: yesterday's session, today's hours.
        let mut v = reply(now, -5, now - 64000, &[]);
        v["chart"]["result"][0]["timestamp"] = serde_json::json!([now - 86000, now - 64000]);
        v["chart"]["result"][0]["indicators"]["quote"][0]["close"] = serde_json::json!([22., 19.]);
        let mut q = parse("ABC", &v).unwrap();
        assert!(q.points.len() >= 2 && q.span().1 < now);
        assert!(!q.begin(now + 4) && q.trades(now));
        assert!(q.begin(now + 5) && !q.begin(now + 6));
        assert!(q.points.is_empty() && q.percent.is_none() && q.due("ABC", now + 6));
        assert_eq!(q.span(), (q.start, q.end));
        // The first trades draw it, seen from yesterday's close.
        assert!(q.hear(&tick(19.19, now + 7), (now + 7) * 1000));
        assert!((q.percent.unwrap() - 1.).abs() < 1e-9);
        assert!(!q.hear(&tick(5., now + 6), (now + 8) * 1000), "older");
        assert!(!q.hear(&tick(5., now + 900), (now + 8) * 1000), "future");
        assert!(q.hear(&tick(19.3, now + 8), (now + 8) * 1000));
        assert_eq!(q.price, 19.3);
        // A feed that has nothing yet says so instead of drawing yesterday.
        let q = parse("ABC", &reply(now, 60, now - 64000, &[])).unwrap();
        assert!(q.points.is_empty() && q.percent.is_none() && q.prior == Some(19.));
    }
    #[test]
    fn a_late_chart_never_turns_back_time() {
        let now = Local::now().timestamp();
        let chart = reply(now, 600, now - 30, &[Some(20.), Some(19.)]);
        let mut q = parse("ABC", &chart).unwrap();
        assert!(q.hear(&tick(25., now), now * 1000));
        q.renew(parse("ABC", &chart).unwrap());
        assert_eq!((q.price, q.stamp, q.high), (25., now, 25.));
        assert_eq!(q.percent, Some(25.));
        assert!(q.points.windows(2).all(|w| w[0].0 <= w[1].0));
        // Ticks for a whole day stay within bounds.
        let end = q.end;
        assert!(q.late(end + 600) && q.pause(end + 600) == 1000);
        assert!(!q.late(end + 1300) && q.pause(end + 1300) == 30000);
        q.end = q.start + 86400 * 2;
        for i in 0..3000 {
            q.hear(
                &tick(25. + (i % 2) as f64, now + i * 60),
                (now + i * 60) * 1000,
            );
        }
        assert!(q.points.len() <= LONGEST);
    }
    #[test]
    fn broken_replies_are_harmless() {
        let now = Local::now().timestamp();
        for (key, v) in [
            ("regularMarketPrice", serde_json::json!(1e300)),
            ("regularMarketPrice", serde_json::json!(-4)),
            ("regularMarketTime", serde_json::json!(i64::MAX)),
            ("regularMarketTime", serde_json::json!("x")),
        ] {
            let mut r = reply(now, 60, now, &[Some(1.)]);
            r["chart"]["result"][0]["meta"][key] = v;
            assert!(parse("ABC", &r).is_none(), "{key}");
        }
        let mut r = reply(now, 60, now, &vec![Some(1e200); 9000]);
        let m = &mut r["chart"]["result"][0]["meta"];
        m["longName"] = "A\n\u{202e}B".repeat(9000).into();
        m["previousClose"] = serde_json::json!(0);
        m["currentTradingPeriod"]["regular"] =
            serde_json::json!({"start": i64::MIN, "end": i64::MAX});
        let q = parse("ABC", &r).unwrap();
        assert!(q.name.starts_with("AB") && q.name.len() <= 60 && q.percent.is_none());
        assert!(q.points.len() < LONGEST && !q.open(now));
        assert!(parse("ABC", &Value::Null).is_none());
    }
    #[test]
    #[ignore = "live public stock and index requests"]
    fn live() {
        for (word, id) in [
            ("reliance industries", "RELIANCE.NS"),
            ("bitcoin", "BTC-USD"),
            ("nikkei 225", "^N225"),
            ("toyota", "TM"),
            ("infosys", "INFY.NS"),
            ("gold futures", "MGC=F"),
        ] {
            let found = search(word).unwrap();
            println!(
                "{word}: {:?}",
                found.iter().map(|h| &h.symbol).collect::<Vec<_>>()
            );
            assert!(found.iter().any(|h| h.symbol == id), "{word}");
            let q = fetch(id).unwrap();
            println!(
                "  {} {} {:?}",
                q.name,
                money(q.price, &q.unit, &q.sort),
                q.percent
            );
            assert!(q.price > 0.);
        }
    }
}
