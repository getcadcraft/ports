//! shapes-shelf-extra.js (0.15 MW.837 and later) — the parts of the Shapes shelf's browser store the 0.14 port
//! ([`crate::shapesextra`]) does not have: Recently used (what was placed last, newest first), the tabs a person
//! hides, and the Delete of My shapes that also takes the shape off Recently used.
//!
//! The JS keeps a module-level map from a storage to the list "while the store could not be written"; here that is
//! [`Recent::unsaved`], one per storage the caller holds. A recent entry is `{kind, id, sizes?}`; `kind` is
//! `shape`, `letter`, `starter` or `mine`. Which shapes exist and what their sizes are is the caller's
//! ([`Known`]): the shelf's recipe table is bigger in the 0.16 JS than in `shapeshelf`.

use serde_json::{Map, Value, json};

use crate::shapesextra::{MINE_KEY, MineResult, MineShape, MineStorage, load_mine};

pub const RECENT_KEY: &str = "cc-mc-recent-shapes";
pub const RECENT_MAX: usize = 12;
const RECENT_CHARS: usize = 20000;
pub const HIDDEN_KEY: &str = "cc-mc-hidden-tabs";

/// One size of a recipe: `(k, min, max, whole)` — only what `goodSizes` reads.
pub type SizeLimit = (String, f64, f64, bool);

/// What the shelf knows: the recipes, letters, starters (by id) and the sizes of a recipe or a letter.
pub struct Known<'a> {
    pub shapes: &'a [String],
    pub letters: &'a str,
    pub starters: &'a [&'a str],
    pub shape_sizes: &'a dyn Fn(&str) -> Option<Vec<SizeLimit>>,
    pub letter_sizes: &'a [SizeLimit],
}

/// One Recently used entry.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentEntry {
    pub kind: String,
    pub id: String,
    /// `Some` for shapes and letters (possibly empty).
    pub sizes: Option<Vec<(String, f64)>>,
}

impl RecentEntry {
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("kind".into(), json!(self.kind));
        o.insert("id".into(), json!(self.id));
        if let Some(s) = &self.sizes {
            o.insert("sizes".into(), Value::Object(s.iter().map(|(k, v)| (k.clone(), json!(v))).collect()));
        }
        Value::Object(o)
    }
}

/// The result of `noteRecent` / `clearRecent`.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentResult {
    pub ok: bool,
    pub error: Option<&'static str>,
    pub list: Vec<RecentEntry>,
}

/// The in-memory list kept while the store could not be written (the JS `unsaved` map, for one storage).
#[derive(Clone, Debug, Default)]
pub struct Recent {
    pub unsaved: Option<Vec<RecentEntry>>,
}

/// The sizes of `params` that are numbers inside their limits; nothing else is carried over (`goodSizes`).
pub fn good_sizes(params: &[SizeLimit], sizes: &Value) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    let Some(o) = sizes.as_object() else { return out };
    for (k, min, max, whole) in params {
        let Some(v) = o.get(k).and_then(Value::as_f64) else { continue };
        if v.is_finite() && v >= *min && v <= *max && (!*whole || v.fract() == 0.0) {
            out.push((k.clone(), v));
        }
    }
    out
}

/// One entry made clean, or `None` (`cleanRecent`); `mine` = the ids of the kept shapes.
pub fn clean_recent(e: &Value, mine: &[String], known: &Known) -> Option<RecentEntry> {
    let o = e.as_object()?;
    let id = o.get("id")?.as_str()?;
    let kind = o.get("kind").and_then(Value::as_str).unwrap_or("");
    let sizes = o.get("sizes").cloned().unwrap_or(Value::Null);
    let mk = |s: Option<Vec<(String, f64)>>| Some(RecentEntry { kind: kind.to_string(), id: id.to_string(), sizes: s });
    match kind {
        "shape" if known.shapes.iter().any(|s| s == id) => mk(Some(good_sizes(&(known.shape_sizes)(id).unwrap_or_default(), &sizes))),
        "letter" if id.chars().count() == 1 && known.letters.contains(id) => mk(Some(good_sizes(known.letter_sizes, &sizes))),
        "starter" if known.starters.contains(&id) => mk(None),
        "mine" if mine.iter().any(|m| m == id) => mk(None),
        _ => None,
    }
}

fn mine_ids(st: &dyn MineStorage) -> Vec<String> {
    load_mine(st).into_iter().map(|m: MineShape| m.id).collect()
}

impl Recent {
    /// `loadRecent(storage)`: the things placed last, newest first; unknown or damaged entries dropped, never thrown.
    pub fn load(&self, st: &dyn MineStorage, known: &Known) -> Vec<RecentEntry> {
        let raw: Value = match &self.unsaved {
            Some(l) => Value::Array(l.iter().map(RecentEntry::to_json).collect()),
            None => match st.get_item(RECENT_KEY) {
                Some(t) if !t.is_empty() => {
                    if t.chars().count() > RECENT_CHARS {
                        Value::Array(vec![])
                    } else {
                        match serde_json::from_str::<Value>(&t) {
                            Ok(v) => v,
                            Err(_) => return Vec::new(),
                        }
                    }
                }
                _ => Value::Array(vec![]),
            },
        };
        let Some(arr) = raw.as_array() else { return Vec::new() };
        let mine = mine_ids(st);
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for e in arr {
            let Some(c) = clean_recent(e, &mine, known) else { continue };
            let key = format!("{}:{}", c.kind, c.id);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            out.push(c);
            if out.len() == RECENT_MAX {
                break;
            }
        }
        out
    }

    fn save(&mut self, st: &mut dyn MineStorage, list: Vec<RecentEntry>) -> RecentResult {
        let text = Value::Array(list.iter().map(RecentEntry::to_json).collect()).to_string();
        let ok = if list.is_empty() { st.set_item(RECENT_KEY, "") } else { st.set_item(RECENT_KEY, &text) };
        if ok {
            self.unsaved = None;
            RecentResult { ok: true, error: None, list }
        } else {
            self.unsaved = Some(list.clone());
            RecentResult { ok: false, error: Some("store"), list }
        }
    }

    /// `noteRecent(storage, kind, id, sizes)`: puts a placing at the front.
    pub fn note(&mut self, st: &mut dyn MineStorage, kind: &str, id: &str, sizes: &Value, known: &Known) -> RecentResult {
        let mine = mine_ids(st);
        let entry = clean_recent(&json!({"kind": kind, "id": id, "sizes": sizes}), &mine, known);
        let old = self.load(st, known);
        let Some(entry) = entry else { return RecentResult { ok: false, error: Some("unknown"), list: old } };
        let mut next = vec![entry];
        next.extend(old.into_iter().filter(|e| e.kind != kind || e.id != id));
        next.truncate(RECENT_MAX);
        self.save(st, next)
    }

    /// `clearRecent(storage)`.
    pub fn clear(&mut self, st: &mut dyn MineStorage) -> RecentResult {
        self.save(st, Vec::new())
    }

    /// `forgetGone(storage)`: writes the list back without what is no longer there; nothing when nothing was remembered.
    pub fn forget_gone(&mut self, st: &mut dyn MineStorage, known: &Known) {
        let any = self.unsaved.is_some() || st.get_item(RECENT_KEY).is_some_and(|t| !t.is_empty());
        if any {
            let list = self.load(st, known);
            self.save(st, list);
        }
    }

    /// `deleteMine(storage, id)` of 0.15: the shape goes, and off the Recently used list too.
    pub fn delete_mine(&mut self, st: &mut dyn MineStorage, id: &str, known: &Known) -> MineResult {
        let next: Vec<MineShape> = load_mine(st).into_iter().filter(|e| e.id != id).collect();
        let v: Vec<Value> = next
            .iter()
            .map(|m| json!({"id": m.id, "name": m.name, "clip": m.clip, "pic": m.pic.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>()}))
            .collect();
        if !st.set_item(MINE_KEY, &Value::Array(v).to_string()) {
            return MineResult { ok: false, list: Vec::new(), id: None, error: Some("store") };
        }
        self.forget_gone(st, known);
        MineResult { ok: true, list: next, id: None, error: None }
    }
}

/// `hiddenAmong(list, all)`: the ids of `all` that are in `list`, in the order of `all`.
pub fn hidden_among(list: &[String], all: &[String]) -> Vec<String> {
    all.iter().filter(|id| list.contains(id)).cloned().collect()
}

/// `loadHiddenTabs(storage, all)`: the hidden tab ids, in the order of `all`; a list that would hide every tab, a
/// damaged value or an unreadable store reads as nothing hidden.
pub fn load_hidden_tabs(st: &dyn MineStorage, all: &[String]) -> Vec<String> {
    let raw: Value = match st.get_item(HIDDEN_KEY) {
        Some(t) if !t.is_empty() => {
            if t.chars().count() > 2000 {
                Value::Array(vec![])
            } else {
                match serde_json::from_str::<Value>(&t) {
                    Ok(v) => v,
                    Err(_) => return Vec::new(),
                }
            }
        }
        _ => Value::Array(vec![]),
    };
    let Some(arr) = raw.as_array() else { return Vec::new() };
    let items: Vec<String> = arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    let list = hidden_among(&items, all);
    if list.len() < all.len() { list } else { Vec::new() }
}

/// `saveHiddenTabs(storage, list, all)`: true, or false when the store cannot be written or the list would hide
/// every tab.
pub fn save_hidden_tabs(st: &mut dyn MineStorage, list: &[String], all: &[String]) -> bool {
    let clean = hidden_among(list, all);
    if clean.len() >= all.len() {
        return false;
    }
    if clean.is_empty() { st.set_item(HIDDEN_KEY, "") } else { st.set_item(HIDDEN_KEY, &json!(clean).to_string()) }
}
