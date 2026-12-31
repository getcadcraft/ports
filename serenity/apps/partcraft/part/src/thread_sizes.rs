//! thread-sizes.js (0.17.0): thread sizes of your own. The JS puts a size into the global `THREAD_TABLES[form]` and `USER_SIZES`; here the
//! same state is a [`ThreadSizes`] value you hold (the list, the part's sizes, the user-size map and the rows added to the tables), and
//! `table_rows` answers a form's table as `THREAD_TABLES[form]` would after the JS had run: the built-in rows, then the sizes of your own.
//! The browser's store (`localStorage`) is not here: `store_text` gives what `writeStore` writes and `load_list` takes what it read.
//!
//! Not the JS: an own size whose name is a canonical integer ("10") would sort ahead of the built-in rows in a JS object; here it comes last.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::omap::OMap;
use crate::threads::{ISO_METRIC, ISO_TRAPEZOIDAL};
use crate::threads_inch::{inch_table, table_dims};
use serde_json::Value;

pub const SIZE_FORMS: [&str; 6] = ["iso", "tr", "unc", "unf", "bsw", "acme"];
pub const SIZE_UNITS: [&str; 2] = ["mm", "tpi"];
pub const STORE_KEY: &str = "partcraft.threadSizes";
pub const FILE_FORMAT: &str = "partcraft-thread-sizes";
pub const FILE_VERSION: i64 = 1;
pub const FILE_EXT: &str = ".pcthreads.json";
pub const MAX_SIZES: usize = 200;
pub const MAX_NAME: usize = 40;
pub const MAX_NOTE: usize = 120;
pub const MAX_CLASS: usize = 12;
/// `MAX_STARTS` of threads.js.
pub const MAX_STARTS: f64 = 8.0;
/// `NO_CLASS`: called out with no class.
pub const NO_CLASS: &str = "-";

/// A size: `{ name, form, d, pitch, unit, starts, note, clsExt?, clsInt? }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    pub name: String,
    pub form: String,
    pub d: f64,
    pub pitch: f64,
    pub unit: String,
    pub starts: f64,
    pub note: String,
    pub cls_ext: Option<String>,
    pub cls_int: Option<String>,
}
impl Size {
    /// `{ name, form, d, pitch, unit, starts, note, ...clsOf(e) }`.
    pub fn to_json(&self) -> Value {
        let mut o = jv::obj(vec![
            ("name", self.name.as_str().into()),
            ("form", self.form.as_str().into()),
            ("d", jv::num(self.d)),
            ("pitch", jv::num(self.pitch)),
            ("unit", self.unit.as_str().into()),
            ("starts", jv::num(self.starts)),
            ("note", self.note.as_str().into()),
        ]);
        if let Some(c) = self.cls_ext.as_ref().filter(|c| !c.is_empty()) {
            jv::set(&mut o, "clsExt", c.as_str().into());
        }
        if let Some(c) = self.cls_int.as_ref().filter(|c| !c.is_empty()) {
            jv::set(&mut o, "clsInt", c.as_str().into());
        }
        o
    }
    /// A size read back from data that was checked (a worker's tables): the fields as they stand.
    pub fn from_json(v: &Value) -> Size {
        Size {
            name: js::str_of(v.get("name")),
            form: js::str_of(v.get("form")),
            d: jv::as_num(v.get("d")).unwrap_or(f64::NAN),
            pitch: jv::as_num(v.get("pitch")).unwrap_or(f64::NAN),
            unit: js::str_of(v.get("unit")),
            starts: jv::as_num(v.get("starts")).unwrap_or(f64::NAN),
            note: js::str_of(v.get("note")),
            cls_ext: v.get("clsExt").and_then(Value::as_str).map(str::to_string),
            cls_int: v.get("clsInt").and_then(Value::as_str).map(str::to_string),
        }
    }
}

/// A size now in the tables, with where it came from: `list`, `part` or `both`.
#[derive(Clone, Debug, PartialEq)]
pub struct UserSize {
    pub size: Size,
    pub where_: &'static str,
}

/// `fmt(v)`: `String(+Number(v).toFixed(4))`.
fn fmt(v: f64) -> String {
    js::fmt_fixed(v, 4)
}
/// `pitchMm(e)`: the one place threads per inch become millimetres.
pub fn pitch_mm(e: &Size) -> f64 {
    if e.unit == "tpi" { 25.4 / e.pitch } else { e.pitch }
}
/// `maxLead(d)`.
pub fn max_lead(d: f64) -> f64 {
    std::f64::consts::PI * d
}
/// `leadOk(d, lead)`.
pub fn lead_ok(d: f64, lead: f64) -> bool {
    lead <= max_lead(d) * (1.0 + 1e-9)
}

/// The names the built-in tables use (any form).
fn built_in(name: &str) -> bool {
    ISO_METRIC.iter().any(|r| r.0 == name)
        || ISO_TRAPEZOIDAL.iter().any(|r| r.0 == name)
        || ["unc", "unf", "bsw", "acme"].iter().any(|f| inch_table(f).iter().any(|r| r.0 == name))
}

fn class_ok(c: &str) -> bool {
    let b: Vec<char> = c.chars().collect();
    b.first().is_some_and(char::is_ascii_alphanumeric) && b.iter().skip(1).all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '/' | '.' | '-'))
}

/// `checkSize(raw, others)`: one size as typed (or read from a file) → the cleaned entry, or the error in words. `others`: the names already taken.
pub fn check_size(raw: &Value, others: &[String]) -> Result<Size, String> {
    let no = |key: &str, vars: &[(&str, F)]| -> Result<Size, String> { Err(t(key, vars)) };
    let Some(o) = raw.as_object() else { return no("thread.sizes.err.not_size", &[]) };
    let name = match o.get("name").and_then(Value::as_str) {
        Some(s) => {
            let mut out = String::new();
            let mut ws = false;
            for c in js::trim(s).chars() {
                if js::is_ws(c) {
                    ws = true;
                } else {
                    if ws {
                        out.push(' ');
                        ws = false;
                    }
                    out.push(c);
                }
            }
            out
        }
        None => String::new(),
    };
    if name.is_empty() {
        return no("thread.sizes.err.name_empty", &[]);
    }
    if js::len16(&name) > MAX_NAME || name.chars().any(|c| c <= '\u{1f}' || c == '<' || c == '>' || c == '"') {
        return no("thread.sizes.err.name_bad", &[("max", F::from(MAX_NAME))]);
    }
    if built_in(&name) {
        return no("thread.sizes.err.name_builtin", &[("name", F::S(name))]);
    }
    if others.contains(&name) {
        return no("thread.sizes.err.name_taken", &[("name", F::S(name))]);
    }
    let Some(form) = o.get("form").and_then(Value::as_str).filter(|f| SIZE_FORMS.contains(f)) else { return no("thread.sizes.err.form", &[]) };
    let unit = match o.get("unit") {
        None | Some(Value::Null) => "mm".to_string(),
        Some(Value::String(u)) if SIZE_UNITS.contains(&u.as_str()) => u.clone(),
        _ => return no("thread.sizes.err.unit", &[]),
    };
    let num = |k: &str| o.get(k).and_then(Value::as_f64);
    let Some(d) = num("d").filter(|d| d.is_finite() && *d >= 0.5 && *d <= 1000.0) else {
        return no("thread.sizes.err.diameter", &[("min", F::N(0.5)), ("max", F::N(1000.0))]);
    };
    let Some(pitch) = num("pitch").filter(|p| p.is_finite() && *p > 0.0 && (if unit == "tpi" { *p <= 500.0 } else { *p <= 1000.0 })) else {
        let u = t(if unit == "tpi" { "thread.sizes.unit.tpi" } else { "thread.sizes.unit.mm" }, &[]);
        return no("thread.sizes.err.pitch_range", &[("unit", F::S(u))]);
    };
    let starts = match o.get("starts") {
        None | Some(Value::Null) => Some(1.0),
        Some(v) => v.as_f64(),
    };
    let Some(starts) = starts.filter(|s| js::is_integer(*s) && *s >= 1.0 && *s <= MAX_STARTS) else {
        return no("thread.sizes.err.starts", &[("max", F::N(MAX_STARTS))]);
    };
    let note = match o.get("note") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) if js::len16(s) <= MAX_NOTE => s.clone(),
        _ => return no("thread.sizes.err.note", &[("max", F::from(MAX_NOTE))]),
    };
    let mut entry = Size {
        name,
        form: form.to_string(),
        d,
        pitch,
        unit,
        starts,
        note: js::trim(&note).to_string(),
        cls_ext: None,
        cls_int: None,
    };
    for k in ["clsExt", "clsInt"] {
        let v = match o.get(k) {
            None | Some(Value::Null) => continue,
            Some(v) => v,
        };
        let label = t(if k == "clsExt" { "thread.sizes.cls_ext" } else { "thread.sizes.cls_int" }, &[]);
        let bad = || no("thread.sizes.err.class_bad", &[("label", F::S(label.clone())), ("max", F::from(MAX_CLASS))]);
        let Some(s) = v.as_str() else { return bad() };
        let c = js::trim(s);
        if c.is_empty() {
            continue;
        }
        let val = if js::lower(c) == "none" || c == NO_CLASS {
            NO_CLASS.to_string()
        } else {
            if js::len16(c) > MAX_CLASS || !class_ok(c) {
                return bad();
            }
            c.to_string()
        };
        if k == "clsExt" {
            entry.cls_ext = Some(val);
        } else {
            entry.cls_int = Some(val);
        }
    }
    let p = pitch_mm(&entry);
    if !(p < d) {
        return no("thread.sizes.err.pitch_large", &[("pitch", F::S(fmt(p))), ("d", F::S(fmt(d)))]);
    }
    if !lead_ok(d, p * starts) {
        return no("thread.sizes.err.lead_steep", &[("lead", F::S(fmt(p * starts))), ("d", F::S(fmt(d))), ("max", F::S(fmt(max_lead(d))))]);
    }
    let g = table_dims(&entry.form, d, p);
    if !(g.depth < d / 4.0) {
        return no("thread.sizes.err.core", &[("depth", F::S(fmt(g.depth))), ("max", F::S(fmt(d / 4.0))), ("d", F::S(fmt(d)))]);
    }
    Ok(entry)
}

/// The module state: `LIST`, `PART`, `USER_SIZES` and the rows the sizes put into `THREAD_TABLES`.
#[derive(Clone, Debug, Default)]
pub struct ThreadSizes {
    list: Vec<Size>,
    part: OMap<Size>,
    user: OMap<UserSize>,
    /// form → name → (d, pitch mm): the rows added to the built-in tables.
    extra: OMap<OMap<(f64, f64)>>,
}

/// What `saveSize` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub entry: Size,
}

/// What `mergeSizes` answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merged {
    pub added: usize,
    pub replaced: usize,
    pub kept: usize,
}

fn without_period(s: &str) -> &str {
    s.strip_suffix('.').unwrap_or(s)
}

impl ThreadSizes {
    pub fn new() -> Self {
        Self::default()
    }

    fn drop_row(&mut self, form: &str, name: &str) {
        if let Some(t) = self.extra.get_mut(form) {
            t.delete(name);
        }
    }

    /// `applyTables()`: put the list, then the part's sizes (they win a shared name), into the tables; take out what was there before.
    pub fn apply_tables(&mut self) {
        let old: Vec<(String, String)> = self.user.iter().map(|(n, u)| (u.size.form.clone(), n.to_string())).collect();
        for (form, name) in old {
            self.drop_row(&form, &name);
        }
        self.user = OMap::new();
        let list = self.list.clone();
        let part: Vec<Size> = self.part.values().cloned().collect();
        for e in &list {
            self.put(e, "list");
        }
        for e in &part {
            let w = if self.user.has(&e.name) { "both" } else { "part" };
            self.put(e, w);
        }
    }
    fn put(&mut self, e: &Size, where_: &'static str) {
        if let Some(old) = self.user.get(&e.name).map(|u| u.size.form.clone()) {
            self.drop_row(&old, &e.name);
        }
        if !self.extra.has(&e.form) {
            self.extra.set(&e.form, OMap::new());
        }
        if let Some(t) = self.extra.get_mut(&e.form) {
            t.set(&e.name, (e.d, pitch_mm(e)));
        }
        self.user.set(&e.name, UserSize { size: e.clone(), where_ });
    }

    /// `THREAD_TABLES[form]` for the six forms of own sizes: (name, d, pitch mm), the built-in rows first.
    pub fn table_rows(&self, form: &str) -> Vec<(String, f64, f64)> {
        let mut rows: Vec<(String, f64, f64)> = match form {
            "iso" => ISO_METRIC.iter().map(|r| (r.0.to_string(), r.1, r.2)).collect(),
            "tr" => ISO_TRAPEZOIDAL.iter().map(|r| (r.0.to_string(), r.1, r.2)).collect(),
            "unc" | "unf" | "bsw" | "acme" => inch_table(form),
            _ => Vec::new(),
        };
        if let Some(t) = self.extra.get(form) {
            rows.extend(t.iter().map(|(n, (d, p))| (n.to_string(), *d, *p)));
        }
        rows
    }

    /// `getList()`.
    pub fn get_list(&self) -> Vec<Size> {
        self.list.clone()
    }
    /// `sizesOfForm(form)`: the sizes of your own for a form.
    pub fn sizes_of_form(&self, form: &str) -> Vec<UserSize> {
        self.user.values().filter(|u| u.size.form == form).cloned().collect()
    }
    /// `USER_SIZES.get(name)`.
    pub fn user_size(&self, name: &str) -> Option<&UserSize> {
        self.user.get(name)
    }
    /// `isUserSize(form, size)`.
    pub fn is_user_size(&self, form: &str, size: &str) -> bool {
        self.user.get(size).is_some_and(|u| u.size.form == form)
    }

    /// `setList(list)`: replace the whole list (already checked). What `writeStore` would keep is `store_text()`.
    pub fn set_list(&mut self, list: &[Size]) {
        self.list = list.to_vec();
        let names: Vec<String> = self.list.iter().map(|e| e.name.clone()).collect();
        for n in names {
            self.part.delete(&n);
        }
        self.apply_tables();
    }
    /// What `writeStore` keeps in the browser's store: `{ version, sizes: LIST }` (the whole entries).
    pub fn store_text(&self) -> String {
        let sizes: Vec<Value> = self.list.iter().map(Size::to_json).collect();
        jv::stringify(&jv::obj(vec![("version", jv::num(FILE_VERSION as f64)), ("sizes", Value::Array(sizes))]))
    }
    /// `loadList()`: the list from what the browser's store held (None: nothing); entries that no longer check are left out.
    pub fn load_list(&mut self, raw: Option<&str>) -> Vec<Size> {
        match raw.filter(|r| !r.is_empty()) {
            None => self.set_list(&[]),
            Some(r) => {
                let sizes = read_list_text(r).unwrap_or_default();
                self.set_list(&sizes);
            }
        }
        self.get_list()
    }

    /// `saveSize(raw, index)`: add (index −1) or change (index) one size of the list.
    pub fn save_size(&mut self, raw: &Value, index: f64) -> Result<Saved, String> {
        let others: Vec<String> =
            self.list.iter().enumerate().filter(|(i, _)| js::f(*i) != index).map(|(_, e)| e.name.clone()).collect();
        let entry = check_size(raw, &others)?;
        let mut next = self.list.clone();
        match js::idx(index).filter(|i| *i < next.len()) {
            Some(i) if index >= 0.0 => {
                if let Some(slot) = next.get_mut(i) {
                    *slot = entry.clone();
                }
            }
            _ => next.push(entry.clone()),
        }
        if next.len() > MAX_SIZES {
            return Err(t("thread.sizes.err.too_many", &[("max", F::from(MAX_SIZES))]));
        }
        self.set_list(&next);
        Ok(Saved { entry })
    }
    /// `removeSize(index)`.
    pub fn remove_size(&mut self, index: f64) {
        if !(index >= 0.0 && index < js::f(self.list.len())) {
            return;
        }
        let next: Vec<Size> = self.list.iter().enumerate().filter(|(i, _)| js::f(*i) != index).map(|(_, e)| e.clone()).collect();
        self.set_list(&next);
    }
    /// `clashes(incoming)`: the names the list has already.
    pub fn clashes(&self, incoming: &[Size]) -> Vec<String> {
        incoming.iter().filter(|e| self.list.iter().any(|x| x.name == e.name)).map(|e| e.name.clone()).collect()
    }
    /// `mergeSizes(incoming, replace)`.
    pub fn merge_sizes(&mut self, incoming: &[Size], replace: bool) -> Result<Merged, String> {
        let mut next = self.list.clone();
        let mut m = Merged { added: 0, replaced: 0, kept: 0 };
        for e in incoming {
            match next.iter().position(|x| x.name == e.name) {
                None => {
                    next.push(e.clone());
                    m.added = m.added.saturating_add(1);
                }
                Some(i) if replace => {
                    if let Some(slot) = next.get_mut(i) {
                        *slot = e.clone();
                    }
                    m.replaced = m.replaced.saturating_add(1);
                }
                Some(_) => m.kept = m.kept.saturating_add(1),
            }
        }
        if next.len() > MAX_SIZES {
            return Err(t("thread.sizes.err.too_many", &[("max", F::from(MAX_SIZES))]));
        }
        self.set_list(&next);
        Ok(m)
    }

    /// `usedSizes(part)`: the sizes of your own the part's threads use, for the part file.
    pub fn used_sizes(&self, part: &Value) -> Vec<Size> {
        let mut out: Vec<Size> = Vec::new();
        for f in jv::arr(part.get("features")) {
            if !jv::is_str(f.get("type"), "thread") {
                continue;
            }
            let form = js::str_of(f.get("form"));
            let cands: Vec<&UserSize> = if jv::is_str(f.get("size"), "auto") {
                self.user.values().filter(|x| x.size.form == form).collect()
            } else {
                f.get("size").and_then(Value::as_str).and_then(|s| self.user.get(s)).into_iter().collect()
            };
            for e in cands {
                if e.size.form != form || out.iter().any(|x| x.name == e.size.name) {
                    continue;
                }
                out.push(e.size.clone());
            }
        }
        out
    }
    /// `adoptPartSizes(raw)`: a part file's `threadSizes` (untrusted) adopted for this session; the words when the carried list is damaged.
    pub fn adopt_part_sizes(&mut self, raw: Option<&Value>) -> Result<(), String> {
        let Some(raw) = raw.filter(|r| !r.is_null()) else { return Ok(()) };
        let Some(arr) = raw.as_array().filter(|a| a.len() <= MAX_SIZES) else { return Err(t("thread.sizes.file.bad_part", &[])) };
        let mut got: Vec<Size> = Vec::new();
        for r in arr {
            let names: Vec<String> = got.iter().map(|e| e.name.clone()).collect();
            match check_size(r, &names) {
                Ok(e) => got.push(e),
                Err(problem) => {
                    let name = r.get("name").and_then(Value::as_str).unwrap_or("?").to_string();
                    return Err(t(
                        "thread.sizes.file.bad_part_size",
                        &[("name", F::S(name)), ("problem", F::S(without_period(&problem).to_string()))],
                    ));
                }
            }
        }
        for e in got {
            self.part.set(&e.name.clone(), e);
        }
        self.apply_tables();
        Ok(())
    }
    /// `resetSizes()`: forget the part's sizes and the list.
    pub fn reset_sizes(&mut self) {
        self.part = OMap::new();
        self.list = Vec::new();
        self.apply_tables();
    }
    /// `allSizes()`: every size now in use (list and part), as plain data.
    pub fn all_sizes(&self) -> Vec<Value> {
        self.user.values().map(|u| u.size.to_json()).collect()
    }
    /// `setWorkerSizes(entries)`: the page's sizes (already checked there) as this worker's own tables.
    pub fn set_worker_sizes(&mut self, entries: &[Size]) {
        self.list = Vec::new();
        self.part = OMap::new();
        for e in entries {
            self.part.set(&e.name.clone(), e.clone());
        }
        self.apply_tables();
    }
}

/// `listText(list)`: the file text.
pub fn list_text(list: &[Size]) -> String {
    let sizes: Vec<Value> = list.iter().map(Size::to_json).collect();
    jv::stringify_pretty(
        &jv::obj(vec![("format", FILE_FORMAT.into()), ("version", jv::num(FILE_VERSION as f64)), ("sizes", Value::Array(sizes))]),
        1,
    )
}

/// `readListText(text)`: file text → the checked sizes, or the words. A file that is not a list is refused.
pub fn read_list_text(text: &str) -> Result<Vec<Size>, String> {
    let Some(j) = jv::parse(text) else { return Err(t("thread.sizes.file.not_json", &[])) };
    let Some(o) = j.as_object().filter(|o| jv::is_str(o.get("format"), FILE_FORMAT)) else {
        return Err(t("thread.sizes.file.not_list", &[]));
    };
    let version = o.get("version").and_then(Value::as_f64).filter(|v| js::is_integer(*v) && *v >= 1.0);
    let Some(version) = version else { return Err(t("thread.sizes.file.no_version", &[])) };
    if version > js::f(1) {
        return Err(t("thread.sizes.file.newer", &[("v", F::N(version)), ("max", F::N(1.0))]));
    }
    let Some(sizes) = o.get("sizes").and_then(Value::as_array) else { return Err(t("thread.sizes.file.no_sizes", &[])) };
    if sizes.len() > MAX_SIZES {
        return Err(t("thread.sizes.err.too_many", &[("max", F::from(MAX_SIZES))]));
    }
    let mut out: Vec<Size> = Vec::new();
    for raw in sizes {
        let names: Vec<String> = out.iter().map(|e| e.name.clone()).collect();
        match check_size(raw, &names) {
            Ok(e) => out.push(e),
            Err(problem) => {
                let name = raw.get("name").and_then(Value::as_str).unwrap_or("?").to_string();
                return Err(t("thread.sizes.file.bad_size", &[("name", F::S(name)), ("problem", F::S(without_period(&problem).to_string()))]));
            }
        }
    }
    Ok(out)
}
