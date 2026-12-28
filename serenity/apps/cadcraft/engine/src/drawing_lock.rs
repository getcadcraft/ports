//! drawing-lock.js (CadCraft 0.17.0, 1.0 ORS.27): "this drawing is open somewhere else, by ...". The lock file's format, how a lock is
//! judged, and a keeper that takes, refreshes and gives back locks through the file calls it is handed ([`LockFiles`]).
//!
//! The lock is a small file of our own beside the drawing: `Plan.dwg` → `Plan.dwg.cclock` (the whole file name, so Plan.dwg and
//! Plan.dxf never share one), JSON `{ format: "cadcraft-drawing-lock", v: 1, file, who, computer, id, session, app, version, since,
//! seen }`. It is advisory: nothing stops a program from writing the drawing. Judging a lock ([`judge_lock`]): none (no file, or one
//! marked released) · mine (this copy of the app wrote it) · other (someone else's, refreshed within `stale_ms`) · stale (someone
//! else's, not refreshed for longer) · unreadable (a file that is not one of ours).
//!
//! Times are ms since 1970 and travel in the file as ISO text (`Date.prototype.toISOString`); [`parse_iso`] reads the ISO forms
//! `Date.parse` takes (`YYYY`, `YYYY-MM`, `YYYY-MM-DD`, with `THH:mm[:ss[.fff]]` and `Z` or `+HH:mm`); a time with no offset counts as UTC
//! here (the JS counts it on the machine's clock) and the other date spellings `Date.parse` guesses at read as no date.
//! The JS keeper is asynchronous; here each file call returns at once, so [`DrawingLocks`] answers at once.
#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use cc_cad::js;
use serde_json::Value;

pub const LOCK_FORMAT: &str = "cadcraft-drawing-lock";
pub const LOCK_EXT: &str = ".cclock";
/// `LOCK_DEFAULTS`: how often a held lock is stamped, and how long before someone else's counts as stale (ms).
pub const REFRESH_MS: f64 = 60_000.0;
pub const STALE_MS: f64 = 300_000.0;

/// `baseName(p)`: the part after the last `/` or `\`.
pub fn base_name(p: &str) -> String {
    p.rsplit(['\\', '/']).next().unwrap_or("").to_string()
}
/// `lockPathFor(path)`: `…/Plan.dwg` → `…/Plan.dwg.cclock`.
pub fn lock_path_for(path: &str) -> String {
    format!("{path}{LOCK_EXT}")
}
/// `drawingPathOf(lockPath)`: `…/Plan.dwg.cclock` → `…/Plan.dwg`, or None when it is not a lock file's name.
pub fn drawing_path_of(lock_path: &str) -> Option<String> {
    let n = lock_path.len();
    if n > LOCK_EXT.len() && lock_path.get(n - LOCK_EXT.len()..).is_some_and(|e| e.eq_ignore_ascii_case(LOCK_EXT)) {
        lock_path.get(..n - LOCK_EXT.len()).map(String::from)
    } else {
        None
    }
}
/// `isLockName(name)`
pub fn is_lock_name(name: &str) -> bool {
    name.len() >= LOCK_EXT.len() && name.get(name.len() - LOCK_EXT.len()..).is_some_and(|e| e.eq_ignore_ascii_case(LOCK_EXT))
}
/// `lockable(name)`: drawings only (`.dwg`, `.dxf`).
pub fn lockable(name: &str) -> bool {
    let n = name.len();
    n >= 4 && name.get(n - 4..).is_some_and(|e| e.eq_ignore_ascii_case(".dwg") || e.eq_ignore_ascii_case(".dxf"))
}
/// `locksIn(names)`: the lock files among a folder's file names → (lock, the drawing it belongs to).
pub fn locks_in(names: &[String]) -> Vec<(String, Option<String>)> {
    names.iter().filter(|n| is_lock_name(n)).map(|n| (n.clone(), drawing_path_of(n))).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// ISO dates

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
/// `Date.parse(s)` for ISO text: ms since 1970, or None for anything else.
pub fn parse_iso(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = 0usize;
    let digits = |i: &mut usize, n: usize| -> Option<i64> {
        let part = b.get(*i..*i + n)?;
        if !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        *i += n;
        std::str::from_utf8(part).ok()?.parse().ok()
    };
    let sign = match b.first() {
        Some(b'+') => {
            i = 1;
            Some(1)
        }
        Some(b'-') => {
            i = 1;
            Some(-1)
        }
        _ => None,
    };
    let year = match sign {
        Some(sg) => {
            let y = digits(&mut i, 6)?;
            if sg < 0 && y == 0 {
                return None; // -000000 is not a date
            }
            sg * y
        }
        None => digits(&mut i, 4)?,
    };
    let (mut month, mut day) = (1, 1);
    if b.get(i) == Some(&b'-') {
        i += 1;
        month = digits(&mut i, 2)?;
        if b.get(i) == Some(&b'-') {
            i += 1;
            day = digits(&mut i, 2)?;
        }
    }
    // V8 takes any day 1..31 whatever the month (2026-02-30 is 2 March)
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (mut h, mut mi, mut sec, mut ms) = (0i64, 0i64, 0i64, 0i64);
    let mut offset_min = 0i64;
    if b.get(i) == Some(&b'T') {
        i += 1;
        h = digits(&mut i, 2)?;
        if b.get(i) != Some(&b':') {
            return None;
        }
        i += 1;
        mi = digits(&mut i, 2)?;
        if b.get(i) == Some(&b':') {
            i += 1;
            sec = digits(&mut i, 2)?;
            if b.get(i) == Some(&b'.') {
                i += 1;
                let start = i;
                while b.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
                if i == start {
                    return None;
                }
                let mut f = std::str::from_utf8(b.get(start..i)?).ok()?.to_string();
                f.truncate(3);
                while f.len() < 3 {
                    f.push('0');
                }
                ms = f.parse().ok()?;
            }
        }
        match b.get(i) {
            Some(b'Z') => i += 1,
            Some(c @ (b'+' | b'-')) => {
                let sg = if *c == b'-' { -1 } else { 1 };
                i += 1;
                let oh = digits(&mut i, 2)?;
                // V8 also takes +HHmm
                if b.get(i) == Some(&b':') {
                    i += 1;
                }
                let om = digits(&mut i, 2)?;
                if oh > 23 || om > 59 {
                    return None;
                }
                offset_min = sg * (oh * 60 + om);
            }
            _ => {}
        }
        if h > 24 || mi > 59 || sec > 59 || (h == 24 && (mi != 0 || sec != 0 || ms != 0)) {
            return None;
        }
    }
    if i != b.len() {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let t = ((days * 24 + h) * 60 + mi - offset_min) * 60 + sec;
    let t = t as f64 * 1000.0 + ms as f64;
    if t.abs() > 8.64e15 { None } else { Some(t) }
}

/// `new Date(ms).toISOString()`; None where the JS throws (not a time).
pub fn iso(ms: f64) -> Option<String> {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return None;
    }
    let t = ms.trunc() as i64;
    let days = t.div_euclid(86_400_000);
    let rem = t.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let year = if (0..=9999).contains(&y) { format!("{y:04}") } else { format!("{}{:06}", if y < 0 { '-' } else { '+' }, y.abs()) };
    Some(format!("{year}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000))
}

// ---------------------------------------------------------------------------------------------------------------
// The lock

/// Who this copy of the app is (`me`): any field may be empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Me {
    pub id: String,
    pub session: String,
    pub who: String,
    pub computer: String,
    pub app: String,
    pub version: String,
}

/// A lock file's content.
#[derive(Clone, Debug, PartialEq)]
pub struct Lock {
    pub v: f64,
    pub file: String,
    pub who: String,
    pub computer: Option<String>,
    pub id: String,
    pub session: Option<String>,
    pub app: Option<String>,
    pub version: Option<String>,
    /// ISO time it was opened
    pub since: String,
    /// ISO time of the last refresh
    pub seen: String,
    /// present on a lock that was read, or given back
    pub released: Option<bool>,
}
impl Lock {
    /// The lock as the JS object (keys in the JS order).
    pub fn to_value(&self) -> Value {
        let s = |x: &Option<String>| x.as_ref().map_or(Value::Null, |v| Value::String(v.clone()));
        let mut o = serde_json::Map::new();
        o.insert("format".into(), LOCK_FORMAT.into());
        o.insert("v".into(), cc_cad::entity::num(self.v));
        o.insert("file".into(), self.file.clone().into());
        o.insert("who".into(), self.who.clone().into());
        o.insert("computer".into(), s(&self.computer));
        o.insert("id".into(), self.id.clone().into());
        o.insert("session".into(), s(&self.session));
        o.insert("app".into(), s(&self.app));
        o.insert("version".into(), s(&self.version));
        o.insert("since".into(), self.since.clone().into());
        o.insert("seen".into(), self.seen.clone().into());
        if let Some(r) = self.released {
            o.insert("released".into(), r.into());
        }
        Value::Object(o)
    }
}

/// `clip(s, n)`: control characters as spaces, trimmed, cut to n UTF-16 units.
fn clip(s: &str, n: usize) -> String {
    let t: String = s.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }).collect();
    js::slice16(js::trim(&t), n)
}
fn nz(s: String) -> Option<String> {
    if s.is_empty() { None } else { Some(s) }
}

/// `makeLock(path, me, now, since)`: the lock this copy of the app writes for `path` at `now` (ms); `since` keeps the first opening time
/// across refreshes. None where `now` is not a time.
pub fn make_lock(path: &str, me: &Me, now: f64, since: Option<&str>) -> Option<Lock> {
    let seen = iso(now)?;
    Some(Lock {
        v: 1.0,
        file: base_name(path),
        who: clip(&me.who, 120),
        computer: nz(clip(&me.computer, 120)),
        id: clip(&me.id, 80),
        session: nz(clip(&me.session, 80)),
        app: Some(nz(clip(&me.app, 60)).unwrap_or_else(|| "CadCraft".into())),
        version: nz(clip(&me.version, 30)),
        since: match since {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => seen.clone(),
        },
        seen,
        released: None,
    })
}

/// `encodeLock(lock)`: `JSON.stringify(lock, null, 1) + "\n"`.
pub fn encode_lock(lock: &Lock) -> String {
    let v = lock.to_value();
    let mut out = String::from("{\n");
    if let Value::Object(o) = &v {
        let n = o.len();
        for (i, (k, x)) in o.iter().enumerate() {
            out.push_str(&format!(
                " {}: {}{}\n",
                serde_json::to_string(k).unwrap_or_default(),
                js::json_stringify(x),
                if i + 1 < n { "," } else { "" }
            ));
        }
    }
    out.push_str("}\n");
    out
}

/// A lock file's content: text or bytes.
#[derive(Clone, Debug, PartialEq)]
pub enum LockData {
    Text(String),
    Bytes(Vec<u8>),
}

fn field(o: &serde_json::Map<String, Value>, k: &str) -> String {
    match o.get(k) {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::to_js_string(v),
    }
}

/// `parseLock(data)`: a lock file's text (or bytes) → the lock, or None when it is not one of ours. Never fails.
pub fn parse_lock(data: Option<&LockData>) -> Option<Lock> {
    let text = match data? {
        LockData::Text(t) => t.clone(),
        LockData::Bytes(b) => String::from_utf8_lossy(b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b)).into_owned(),
    };
    if text.encode_utf16().count() > 20000 {
        return None;
    }
    let o: Value = serde_json::from_str(&text).ok()?;
    let o = o.as_object()?;
    if o.get("format") != Some(&Value::String(LOCK_FORMAT.into())) {
        return None;
    }
    let id = o.get("id").and_then(Value::as_str).filter(|s| !s.is_empty())?;
    let time = |k: &str| -> Option<f64> { o.get(k).and_then(|v| parse_iso(&js::to_js_string(v))) };
    let seen = time("seen")?;
    let since = time("since").unwrap_or(seen);
    let v = o.get("v").map_or(f64::NAN, js::to_number);
    Some(Lock {
        v: if v.is_nan() || v == 0.0 { 1.0 } else { v },
        file: clip(&field(o, "file"), 260),
        who: clip(&field(o, "who"), 120),
        computer: nz(clip(&field(o, "computer"), 120)),
        id: clip(id, 80),
        session: nz(clip(&field(o, "session"), 80)),
        app: nz(clip(&field(o, "app"), 60)),
        version: nz(clip(&field(o, "version"), 30)),
        since: iso(since)?,
        seen: iso(seen)?,
        released: Some(o.get("released") == Some(&Value::Bool(true))),
    })
}

/// What a lock file means to `me` now (`judgeLock`).
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    /// none | mine | other | stale | unreadable
    pub state: &'static str,
    pub who: String,
    pub computer: Option<String>,
    pub since: Option<f64>,
    pub seen: Option<f64>,
    pub age_ms: Option<f64>,
    pub lock: Option<Lock>,
}
impl Judged {
    fn blank(state: &'static str) -> Judged {
        Judged { state, who: String::new(), computer: None, since: None, seen: None, age_ms: None, lock: None }
    }
}

/// `judgeLock(data, { me, now, staleMs })`. `data` = the file's text/bytes, or None when there is no file.
pub fn judge_lock(data: Option<&LockData>, me: &Me, now: f64, stale_ms: f64) -> Judged {
    let empty = match data {
        None => true,
        Some(LockData::Bytes(b)) => b.is_empty(),
        Some(LockData::Text(t)) => js::trim(t).is_empty(),
    };
    if empty {
        return Judged::blank("none");
    }
    let Some(lock) = parse_lock(data) else { return Judged::blank("unreadable") };
    let (seen, since) = (parse_iso(&lock.seen).unwrap_or(f64::NAN), parse_iso(&lock.since).unwrap_or(f64::NAN));
    let released = lock.released == Some(true);
    let mine = !me.id.is_empty() && lock.id == me.id;
    let state = if released {
        "none"
    } else if mine {
        "mine"
    } else if now - seen > stale_ms {
        "stale"
    } else {
        "other"
    };
    Judged {
        state,
        who: lock.who.clone(),
        computer: lock.computer.clone(),
        since: Some(since),
        seen: Some(seen),
        age_ms: Some(js::max(0.0, now - seen)),
        lock: Some(lock),
    }
}

/// The file calls the keeper makes. A call that fails answers `Err(why)`; `create` and `remove` are optional.
pub trait LockFiles {
    fn read(&mut self, path: &str) -> Result<Option<LockData>, String>;
    fn write(&mut self, path: &str, text: &str) -> Result<(), String>;
    /// `Some(Ok(true))` when this call made the file (taken first, so two openers cannot both win); None = no such call.
    fn create(&mut self, path: &str, text: &str) -> Option<Result<bool, String>> {
        let _ = (path, text);
        None
    }
    /// `Some(Ok(()))` when the file is gone; None = no such call (a lock is then given back by writing it with `released`).
    fn remove(&mut self, path: &str) -> Option<Result<(), String>> {
        let _ = path;
        None
    }
}

/// What `look`, `take`, `beforeSave` and `refresh` answer.
#[derive(Clone, Debug, PartialEq)]
pub struct LockAnswer {
    pub ok: bool,
    /// none | mine | other | stale | unreadable | unreachable
    pub state: String,
    /// `take`: the state the lock had
    pub replaced: Option<String>,
    /// unreachable: what the file call said
    pub why: Option<String>,
    pub who: String,
    pub computer: Option<String>,
    pub since: Option<f64>,
    pub seen: Option<f64>,
    pub age_ms: Option<f64>,
    pub lock: Option<Lock>,
}
impl LockAnswer {
    fn from_judged(ok: bool, j: &Judged) -> LockAnswer {
        LockAnswer {
            ok,
            state: j.state.into(),
            replaced: None,
            why: None,
            who: j.who.clone(),
            computer: j.computer.clone(),
            since: j.since,
            seen: j.seen,
            age_ms: j.age_ms,
            lock: j.lock.clone(),
        }
    }
    fn unreachable(why: &str) -> LockAnswer {
        LockAnswer {
            ok: false,
            state: "unreachable".into(),
            replaced: None,
            why: Some(why.to_string()),
            who: String::new(),
            computer: None,
            since: None,
            seen: None,
            age_ms: None,
            lock: None,
        }
    }
    /// The answer as the JS object.
    pub fn to_value(&self) -> Value {
        use cc_cad::entity::num;
        let n = |x: Option<f64>| x.map_or(Value::Null, num);
        let mut o = serde_json::Map::new();
        o.insert("ok".into(), self.ok.into());
        o.insert("state".into(), self.state.clone().into());
        if let Some(r) = &self.replaced {
            o.insert("replaced".into(), r.clone().into());
        }
        if let Some(w) = &self.why {
            o.insert("why".into(), w.clone().into());
        }
        o.insert("who".into(), self.who.clone().into());
        o.insert("computer".into(), self.computer.clone().map_or(Value::Null, Value::String));
        o.insert("since".into(), n(self.since));
        o.insert("seen".into(), n(self.seen));
        o.insert("ageMs".into(), n(self.age_ms));
        o.insert("lock".into(), self.lock.as_ref().map_or(Value::Null, Lock::to_value));
        Value::Object(o)
    }
}

/// The keeper of this window's locks.
pub struct DrawingLocks<I: LockFiles> {
    pub io: I,
    pub me: Me,
    stale_ms: f64,
    /// drawing path → the ISO time the lock was first taken
    mine: Vec<(String, String)>,
}

impl<I: LockFiles> DrawingLocks<I> {
    pub fn new(io: I, me: Me, stale_ms: f64) -> Self {
        DrawingLocks { io, me, stale_ms, mine: Vec::new() }
    }
    pub fn holds(&self, path: &str) -> bool {
        self.mine.iter().any(|(p, _)| p == path)
    }
    pub fn held(&self) -> Vec<String> {
        self.mine.iter().map(|(p, _)| p.clone()).collect()
    }
    fn keep(&mut self, path: &str, since: &str) {
        match self.mine.iter_mut().find(|(p, _)| p == path) {
            Some(slot) => slot.1 = since.to_string(),
            None => self.mine.push((path.to_string(), since.to_string())),
        }
    }
    fn since_of(&self, path: &str) -> Option<String> {
        self.mine.iter().find(|(p, _)| p == path).map(|(_, s)| s.clone())
    }
    /// `judge(data)` at `now`.
    pub fn judge(&self, data: Option<&LockData>, now: f64) -> Judged {
        judge_lock(data, &self.me, now, self.stale_ms)
    }

    /// Whose is it? Reads only.
    pub fn look(&mut self, path: &str, now: f64) -> LockAnswer {
        match self.io.read(&lock_path_for(path)) {
            Err(e) => LockAnswer::unreachable(&e),
            Ok(data) => LockAnswer::from_judged(true, &self.judge(data.as_ref(), now)),
        }
    }

    /// Make the lock ours. Someone else's fresh lock is left alone (ok false, state other) unless `force`; a stale or unreadable one is
    /// replaced.
    pub fn take(&mut self, path: &str, force: bool, now: f64) -> LockAnswer {
        let lp = lock_path_for(path);
        let keep_since = self.since_of(path);
        let mut had = match self.io.read(&lp) {
            Ok(d) => self.judge(d.as_ref(), now),
            Err(e) => return LockAnswer::unreachable(&e),
        };
        if had.state == "none" && had.lock.is_none() {
            let Some(lock) = make_lock(path, &self.me, now, keep_since.as_deref()) else {
                return LockAnswer::unreachable("Invalid time value");
            };
            match self.io.create(&lp, &encode_lock(&lock)) {
                Some(Err(e)) => return LockAnswer::unreachable(&e),
                Some(Ok(true)) => {
                    self.keep(path, &lock.since);
                    return LockAnswer {
                        ok: true,
                        state: "mine".into(),
                        replaced: Some("none".into()),
                        why: None,
                        who: String::new(),
                        computer: None,
                        since: None,
                        seen: None,
                        age_ms: None,
                        lock: Some(lock),
                    };
                }
                Some(Ok(false)) => {
                    // someone made it between our look and our try
                    had = match self.io.read(&lp) {
                        Ok(d) => self.judge(d.as_ref(), now),
                        Err(e) => return LockAnswer::unreachable(&e),
                    };
                }
                None => {}
            }
        }
        if had.state == "other" && !force {
            return LockAnswer::from_judged(false, &had);
        }
        let since = if had.state == "mine" {
            keep_since.clone().or_else(|| had.lock.as_ref().map(|l| l.since.clone()))
        } else {
            keep_since.clone()
        };
        let Some(lock) = make_lock(path, &self.me, now, since.as_deref()) else { return LockAnswer::unreachable("Invalid time value") };
        if let Err(e) = self.io.write(&lp, &encode_lock(&lock)) {
            return LockAnswer::unreachable(&e);
        }
        self.keep(path, &lock.since);
        LockAnswer {
            ok: true,
            state: "mine".into(),
            replaced: Some(had.state.into()),
            why: None,
            who: had.who,
            computer: had.computer,
            since: had.since,
            seen: had.seen,
            age_ms: had.age_ms,
            lock: Some(lock),
        }
    }

    /// Before saving over `path`: ok when nobody else holds it, else whose it is.
    pub fn before_save(&mut self, path: &str, now: f64) -> LockAnswer {
        let mut r = self.look(path, now);
        r.ok = !(r.state == "other" || r.state == "stale");
        r
    }

    /// Stamp every held lock as seen now. A lock someone else took over meanwhile is not written over: it is reported (with its path).
    pub fn refresh(&mut self, now: f64) -> Vec<(String, LockAnswer)> {
        let mut lost = Vec::new();
        for (path, since) in self.mine.clone() {
            let lp = lock_path_for(&path);
            let had = match self.io.read(&lp) {
                Ok(d) => self.judge(d.as_ref(), now),
                Err(e) => {
                    lost.push((path, LockAnswer::unreachable(&e)));
                    continue;
                }
            };
            if had.state == "other" {
                self.mine.retain(|(p, _)| *p != path);
                lost.push((path, LockAnswer { ok: true, ..LockAnswer::from_judged(true, &had) }));
                continue;
            }
            let written = match make_lock(&path, &self.me, now, Some(&since)) {
                Some(l) => self.io.write(&lp, &encode_lock(&l)),
                None => Err("Invalid time value".into()),
            };
            if let Err(e) = written {
                lost.push((path, LockAnswer::unreachable(&e)));
            }
        }
        lost
    }

    /// Give a lock back, if it is still ours: true when the file was removed (or marked released).
    pub fn release(&mut self, path: &str, now: f64) -> bool {
        if !self.holds(path) {
            return false;
        }
        self.mine.retain(|(p, _)| p != path);
        let lp = lock_path_for(path);
        let Ok(data) = self.io.read(&lp) else { return false };
        let had = self.judge(data.as_ref(), now);
        if had.state != "mine" {
            return false; // gone, or someone else's now: not ours to remove
        }
        if let Some(Ok(())) = self.io.remove(&lp) {
            return true;
        }
        let Some(mut lock) = had.lock else { return false };
        let Some(seen) = iso(now) else { return false };
        lock.seen = seen;
        lock.released = Some(true);
        self.io.write(&lp, &encode_lock(&lock)).is_ok()
    }

    /// Give back every lock held.
    pub fn release_all(&mut self, now: f64) {
        for p in self.held() {
            self.release(&p, now);
        }
    }

    /// The window is closing (ORS.27): every file call goes out with no read first, only for paths this window holds.
    pub fn release_all_now(&mut self, now: f64) {
        for p in self.held() {
            self.mine.retain(|(q, _)| *q != p);
            let lp = lock_path_for(&p);
            // a remove that fails is given back through `release`, which finds the lock no longer held and does nothing
            if let Some(Err(_)) = self.io.remove(&lp) {
                self.release(&p, now);
            }
        }
    }

    /// Give back the locks of drawings that are no longer open (`open` = the paths that are) → the paths released.
    pub fn sweep(&mut self, open: &[String], now: f64) -> Vec<String> {
        let gone: Vec<String> = self.held().into_iter().filter(|p| !open.contains(p)).collect();
        for p in &gone {
            self.release(p, now);
        }
        gone
    }
}
