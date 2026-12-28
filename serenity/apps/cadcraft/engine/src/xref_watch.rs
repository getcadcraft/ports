//! xref-watch.js (CadCraft 0.17.0, 0.14 MW.584): has a linked drawing's file changed since it was loaded, and who has it open. It only
//! reads: a lock beside a linked file is looked at, never taken, refreshed or removed.
//!
//! [`XrefWatch`]: `track` a file as loaded (its size and time), `check` all of them (the host's [`XrefHost::stat_of`] asks the file),
//! `fresh` (the changed ones the person was not told about yet, so the note comes once per change), `later` (quiet until the file changes
//! again), `rebase` (the new copy is loaded), `lock_of` (who has it open). The JS is asynchronous; here each file call answers at once.

use cc_cad::js;

use crate::drawing_lock::{DrawingLocks, LockData, LockFiles, Me, STALE_MS};
use crate::foreign_lock::{dwl_path_for, dwl2_path_for, foreign_lockable, judge_foreign};

/// A file's modification time (ms) and size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stat {
    pub mtime: f64,
    pub size: f64,
}

/// `sigOf(st)`: `"<mtime rounded>:<size>"`, or None for no file.
pub fn sig_of(st: Option<&Stat>) -> Option<String> {
    st.map(|s| format!("{}:{}", js::num_to_string(js::round(s.mtime)), js::num_to_string(s.size)))
}

/// How often a host looks (`WATCH_MS`).
pub const WATCH_MS: f64 = 30_000.0;

/// What the host does for the watch.
pub trait XrefHost {
    /// `statOf(rec)`: the file's stat, None when the file is gone, Err when it cannot be asked.
    fn stat_of(&mut self, rec: &Rec) -> Result<Option<Stat>, String>;
    /// `lockIo.read(path)`: the file's text or bytes, None when there is none; Err when it cannot be read.
    fn read(&mut self, path: &str) -> Result<Option<LockData>, String>;
    /// Does this host see locks at all (`lockIo` given)?
    fn can_read(&self) -> bool {
        true
    }
}

/// One tracked file.
#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub name: String,
    /// the signature as loaded
    pub base: Option<String>,
    /// the host's way to ask the file (a handle) or its path: neither = "cannot check"
    pub handle: Option<String>,
    pub path: Option<String>,
    /// the drawing path a lock sits beside
    pub lock_path: Option<String>,
    pub later: Option<String>,
    pub told: Option<String>,
    pub last: Option<String>,
}

/// One answer of `check`.
#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    pub name: String,
    /// same | changed | gone | cannot | error | quiet
    pub state: &'static str,
    pub st: Option<Stat>,
}

/// What `lock_of` answers: none | mine | other | stale | foreign | unreadable | unknown.
#[derive(Clone, Debug, PartialEq)]
pub struct LockOf {
    pub state: &'static str,
    pub who: String,
    pub computer: Option<String>,
    pub since: Option<f64>,
}

/// Reads only: the lock calls the keeper is given can read and nothing else.
struct ReadOnly<'a, H: XrefHost>(&'a mut H);
impl<H: XrefHost> LockFiles for ReadOnly<'_, H> {
    fn read(&mut self, path: &str) -> Result<Option<LockData>, String> {
        self.0.read(path)
    }
    fn write(&mut self, _path: &str, _text: &str) -> Result<(), String> {
        Err("read only".into())
    }
}

pub struct XrefWatch<H: XrefHost> {
    pub host: H,
    me: Me,
    /// minutes the machine's clock is from UTC, for the AutoCAD pair of lock files
    offset_min: i32,
    recs: Vec<Rec>,
}

fn truthy(s: &Option<String>) -> bool {
    s.as_ref().is_some_and(|v| !v.is_empty())
}

impl<H: XrefHost> XrefWatch<H> {
    pub fn new(host: H, me: Me, offset_min: i32) -> Self {
        XrefWatch { host, me, offset_min, recs: Vec::new() }
    }
    pub fn has(&self, name: &str) -> bool {
        self.recs.iter().any(|r| r.name == name)
    }
    pub fn names(&self) -> Vec<String> {
        self.recs.iter().map(|r| r.name.clone()).collect()
    }
    fn rec(&mut self, name: &str) -> Option<&mut Rec> {
        self.recs.iter_mut().find(|r| r.name == name)
    }
    pub fn can_check(&self, name: &str) -> bool {
        self.recs.iter().find(|r| r.name == name).is_some_and(|r| truthy(&r.handle) || truthy(&r.path))
    }
    /// `track(name, { base, handle, path, lockPath })`: remember the file as loaded; no handle and no path = "cannot check".
    pub fn track(&mut self, name: &str, base: Option<&Stat>, handle: Option<&str>, path: Option<&str>, lock_path: Option<&str>) {
        let lock = lock_path.filter(|s| !s.is_empty()).or(path).map(String::from);
        let r = Rec {
            name: name.into(),
            base: sig_of(base),
            handle: handle.map(String::from),
            path: path.map(String::from),
            lock_path: lock,
            later: None,
            told: None,
            last: None,
        };
        match self.rec(name) {
            Some(slot) => *slot = r,
            None => self.recs.push(r),
        }
    }
    pub fn untrack(&mut self, name: &str) {
        self.recs.retain(|r| r.name != name);
    }
    /// `rebase(name, st)`: the new copy is loaded: forget Changed and Later.
    pub fn rebase(&mut self, name: &str, st: Option<&Stat>) {
        if let Some(r) = self.rec(name) {
            r.base = sig_of(st);
            r.later = None;
            r.told = None;
        }
    }
    /// `later(name, st)`: quiet until the file changes again.
    pub fn later(&mut self, name: &str, st: Option<&Stat>) {
        if let Some(r) = self.rec(name) {
            r.later = if truthy(&r.last) { r.last.clone() } else { sig_of(st) };
        }
    }
    /// `check()`: every tracked file against what it was when loaded.
    pub fn check(&mut self) -> Vec<Checked> {
        let mut out = Vec::new();
        for i in 0..self.recs.len() {
            let Some(r) = self.recs.get(i).cloned() else { continue };
            if !truthy(&r.handle) && !truthy(&r.path) {
                out.push(Checked { name: r.name, state: "cannot", st: None });
                continue;
            }
            let st = match self.host.stat_of(&r) {
                Ok(s) => s,
                Err(_) => {
                    out.push(Checked { name: r.name, state: "error", st: None });
                    continue;
                }
            };
            let Some(slot) = self.recs.get_mut(i) else { continue };
            let Some(st) = st else {
                slot.last = None;
                out.push(Checked { name: r.name, state: "gone", st: None });
                continue;
            };
            slot.last = sig_of(Some(&st));
            if slot.last == slot.base {
                slot.later = None;
                slot.told = None;
                out.push(Checked { name: r.name, state: "same", st: Some(st) });
                continue;
            }
            let quiet = slot.later.is_some() && slot.later == slot.last;
            out.push(Checked { name: r.name, state: if quiet { "quiet" } else { "changed" }, st: Some(st) });
        }
        out
    }
    /// `fresh(results)`: changed files the person has not been told about yet (the note comes once per change).
    pub fn fresh(&mut self, results: &[Checked]) -> Vec<String> {
        let mut out = Vec::new();
        for x in results {
            if x.state != "changed" {
                continue;
            }
            if let Some(r) = self.rec(&x.name)
                && r.told != r.last
            {
                r.told = r.last.clone();
                out.push(x.name.clone());
            }
        }
        out
    }
    /// `lockOf(name)`: who has the file open, as far as the lock files beside it say.
    pub fn lock_of(&mut self, name: &str, now: f64) -> LockOf {
        let none = LockOf { state: "unknown", who: String::new(), computer: None, since: None };
        let Some(r) = self.recs.iter().find(|r| r.name == name).cloned() else { return none };
        let Some(lp) = r.lock_path.filter(|s| !s.is_empty()) else { return none };
        if !self.host.can_read() {
            return none;
        }
        let mine = DrawingLocks::new(ReadOnly(&mut self.host), self.me.clone(), STALE_MS).look(&lp, now);
        if mine.state == "unreachable" {
            return none;
        }
        if matches!(mine.state.as_str(), "mine" | "other" | "stale") {
            let state = match mine.state.as_str() {
                "mine" => "mine",
                "other" => "other",
                _ => "stale",
            };
            return LockOf { state, who: mine.who, computer: mine.computer, since: mine.since };
        }
        if foreign_lockable(&lp) {
            let bytes = |d: Option<LockData>| -> Option<Vec<u8>> {
                d.map(|d| match d {
                    LockData::Text(t) => t.into_bytes(),
                    LockData::Bytes(b) => b,
                })
            };
            let a = self.host.read(&dwl_path_for(&lp));
            let b = self.host.read(&dwl2_path_for(&lp));
            if let (Ok(a), Ok(b)) = (a, b) {
                let (a, b) = (bytes(a), bytes(b));
                let f = judge_foreign(a.as_deref(), b.as_deref(), self.offset_min);
                if f.state == "other" {
                    return LockOf { state: "foreign", who: f.who, computer: f.computer, since: f.since.map(|s| s as f64) };
                }
            }
        }
        LockOf { state: if mine.state == "unreadable" { "unreadable" } else { "none" }, who: String::new(), computer: None, since: None }
    }
}
