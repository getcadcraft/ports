//! cam-templates.js (0.17.0): Manufacture operations, or a whole setup, kept under a name for the next job. A template is
//! `{name, packet}`: the packet of cam-copy with nothing picked on a part left in it. The browser's store is the [`Storage`]
//! trait here (`getItem` / `setItem`); a store that is switched off or full answers `Err(StoreError)`, as the JS catches.

use crate::cam_copy::{packet_text, read_packet};
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;

pub const TEMPLATE_KEY: &str = "partcraft.camtemplates";
pub const TEMPLATE_FORMAT: &str = "partcraft-cam-template";
pub const TEMPLATE_MAX: usize = 100;
/// A template file: a packet (2 MB) and its wrapping.
pub const TEMPLATE_BYTES: usize = 2_621_440;

/// A store that is switched off or full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreError;

/// The browser's key/value store (`localStorage`).
pub trait Storage {
    fn get_item(&self, key: &str) -> Result<Option<String>, StoreError>;
    fn set_item(&mut self, key: &str, value: &str) -> Result<(), StoreError>;
}

/// A store in memory; `limit` is the most bytes (keys and values) it will hold, as a full browser store refuses.
#[derive(Default, Debug, Clone)]
pub struct MemoryStorage {
    pub items: Vec<(String, String)>,
    pub limit: Option<usize>,
    pub off: bool,
}

impl Storage for MemoryStorage {
    fn get_item(&self, key: &str) -> Result<Option<String>, StoreError> {
        if self.off {
            return Err(StoreError);
        }
        Ok(self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
    }
    fn set_item(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        if self.off {
            return Err(StoreError);
        }
        let others: usize = self.items.iter().filter(|(k, _)| k != key).map(|(k, v)| k.len() + v.len()).sum();
        if self.limit.is_some_and(|l| others + key.len() + value.len() > l) {
            return Err(StoreError);
        }
        match self.items.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = value.to_string(),
            None => self.items.push((key.to_string(), value.to_string())),
        }
        Ok(())
    }
}

/// What a save, rename or import answers: `{ok, why, name}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub ok: bool,
    /// 'name' | 'empty' | 'exists' | 'full' | 'gone' | 'storage'
    pub why: Option<&'static str>,
    pub name: Option<String>,
}

impl Saved {
    fn no(why: &'static str) -> Saved {
        Saved { ok: false, why: Some(why), name: None }
    }
    fn yes(name: String) -> Saved {
        Saved { ok: true, why: None, name: Some(name) }
    }
    /// The answer as the JS object (`{ok, why?, name?}`).
    pub fn to_value(&self) -> Value {
        let mut v = jv::obj(vec![("ok", Value::Bool(self.ok))]);
        if let Some(w) = self.why {
            jv::set(&mut v, "why", w.into());
        }
        if let Some(n) = &self.name {
            jv::set(&mut v, "name", n.clone().into());
        }
        v
    }
}

/// `templateName(s)`: control characters to spaces, runs of white space to one, trimmed, 80 characters at most.
pub fn template_name(s: &str) -> String {
    let spaced: String = s.chars().map(|c| if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c }).collect();
    let mut out = String::new();
    let mut gap = false;
    for c in spaced.chars() {
        if js::is_ws(c) {
            gap = true;
        } else {
            if gap {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    let head = js::slice16(js::trim(&out), 80);
    js::trim(&head).to_string()
}

/// `templateName(v)` for any JSON value: `String(v || '')`.
pub fn template_name_of(v: Option<&Value>) -> String {
    if jv::truthy(v) { template_name(&js::string_of(v)) } else { String::new() }
}

fn same_name(a: Option<&Value>, b: Option<&Value>) -> bool {
    template_name_of(a).to_lowercase() == template_name_of(b).to_lowercase()
}

/// `bare(packet)`: a packet with what was picked on its part taken out (faces, edges, sketches, tab, start and pin places).
pub fn bare(packet: &Value) -> Value {
    let mut p = packet.clone();
    if let Some(ops) = p.get_mut("ops").and_then(Value::as_array_mut) {
        for o in ops.iter_mut() {
            jv::set(o, "geo", jv::obj(vec![("faces", Value::Array(vec![])), ("edges", Value::Array(vec![]))]));
            if let Some(pr) = o.get_mut("params") {
                jv::del(pr, "tabAt");
                jv::del(pr, "startAt");
            }
        }
    }
    if let Some(sides) = p.get_mut("setup").and_then(|s| s.get_mut("sides")) {
        jv::del(sides, "pins");
    }
    p
}

/// `readEntry(e)`: a stored entry to `{name, packet}`, or None when it cannot be read.
fn read_entry(e: &Value) -> Option<Value> {
    let name = template_name_of(e.get("name"));
    if name.is_empty() {
        return None;
    }
    let packet = read_packet(e.get("packet").unwrap_or(&Value::Null)).ok()?;
    Some(jv::obj(vec![("name", name.into()), ("packet", packet)]))
}

/// The store as it lies: entries that cannot be read stay in `all`, so writing back never drops them.
pub struct Opened {
    pub all: Vec<Value>,
    pub broken: Option<String>,
}

/// `openStore(storage)`.
pub fn open_store(storage: Option<&dyn Storage>) -> Opened {
    let empty = Opened { all: vec![], broken: None };
    let Some(s) = storage else { return empty };
    let raw = match s.get_item(TEMPLATE_KEY) {
        Ok(r) => r,
        Err(StoreError) => return empty,
    };
    let Some(raw) = raw.filter(|r| !r.is_empty()) else { return empty };
    if let Some(j) = jv::parse(&raw) {
        if let Some(a) = j.get("templates").and_then(Value::as_array) {
            return Opened { all: a.clone(), broken: None };
        }
    }
    Opened { all: vec![], broken: Some(raw) }
}

/// `writeStore(st, storage)`: false when the browser's store is full or switched off.
pub fn write_store(st: &Opened, storage: Option<&mut dyn Storage>) -> bool {
    let Some(s) = storage else { return false };
    if let Some(b) = &st.broken {
        if s.set_item(&format!("{TEMPLATE_KEY}.damaged"), b).is_err() {
            return false;
        }
    }
    let text = jv::stringify(&jv::obj(vec![("version", jv::num(1.0)), ("templates", Value::Array(st.all.clone()))]));
    s.set_item(TEMPLATE_KEY, &text).is_ok()
}

fn find(all: &[Value], name: &str) -> Option<usize> {
    let n = Value::String(name.to_string());
    all.iter().position(|e| same_name(e.get("name"), Some(&n)) && read_entry(e).is_some())
}

/// `savedTemplates(storage)` → (list of `{name, packet}`, damaged); never fails.
pub fn saved_templates(storage: Option<&dyn Storage>) -> (Vec<Value>, bool) {
    let st = open_store(storage);
    let read: Vec<Option<Value>> = st.all.iter().map(read_entry).collect();
    let damaged = st.broken.is_some() || read.iter().any(Option::is_none);
    (read.into_iter().flatten().collect(), damaged)
}

/// `saveTemplate(name, packet, storage, {replace})`. A packet too big is an `Err`, as the JS throws.
pub fn save_template(name: &str, packet: &Value, storage: Option<&mut dyn Storage>, replace: bool) -> Result<Saved, String> {
    let n = template_name(name);
    if n.is_empty() {
        return Ok(Saved::no("name"));
    }
    let ops =
        packet.get("ops").and_then(Value::as_array).ok_or_else(|| "Cannot read properties of undefined (reading 'length')".to_string())?;
    if ops.is_empty() {
        return Ok(Saved::no("empty"));
    }
    let kept = bare(packet);
    packet_text(&kept)?;
    let mut storage = storage;
    let mut st = open_store(storage.as_deref());
    let at = find(&st.all, &n);
    if let Some(i) = at {
        if !replace {
            return Ok(Saved { ok: false, why: Some("exists"), name: Some(template_name_of(st.all[i].get("name"))) });
        }
    }
    if at.is_none() && st.all.len() >= TEMPLATE_MAX {
        return Ok(Saved::no("full"));
    }
    let entry = jv::obj(vec![("name", n.clone().into()), ("packet", kept)]);
    match at {
        Some(i) => st.all[i] = entry,
        None => st.all.push(entry),
    }
    Ok(if write_store(&st, storage) { Saved::yes(n) } else { Saved::no("storage") })
}

/// `renameTemplate(from, to, storage)`.
pub fn rename_template(from: &str, to: &str, storage: Option<&mut dyn Storage>) -> Saved {
    let n = template_name(to);
    if n.is_empty() {
        return Saved::no("name");
    }
    let mut st = open_store(storage.as_deref());
    let at = find(&st.all, from);
    let other = find(&st.all, &n);
    let Some(at) = at else { return Saved::no("gone") };
    if let Some(o) = other {
        if o != at {
            return Saved { ok: false, why: Some("exists"), name: Some(template_name_of(st.all[o].get("name"))) };
        }
    }
    jv::set(&mut st.all[at], "name", n.clone().into());
    if write_store(&st, storage) { Saved::yes(n) } else { Saved::no("storage") }
}

/// `deleteTemplate(name, storage)`.
pub fn delete_template(name: &str, storage: Option<&mut dyn Storage>) -> bool {
    let mut st = open_store(storage.as_deref());
    let Some(at) = find(&st.all, name) else { return false };
    st.all.remove(at);
    write_store(&st, storage)
}

/// `exportTemplate(entry)`: one template as a file (JSON text).
pub fn export_template(entry: &Value) -> String {
    let v = jv::obj(vec![
        ("format", TEMPLATE_FORMAT.into()),
        ("version", jv::num(1.0)),
        ("name", template_name_of(entry.get("name")).into()),
        ("packet", entry.get("packet").cloned().unwrap_or(Value::Null)),
    ]);
    jv::stringify_pretty(&v, 1) + "\n"
}

/// `importTemplate(src, fallback, storage)`: a template file as a new template; a taken name gets a number. A file that is
/// not a template is an `Err` with the message.
pub fn import_template(src: &str, fallback: &str, storage: Option<&mut dyn Storage>) -> Result<Saved, String> {
    if js::len16(src) > TEMPLATE_BYTES {
        return Err(t("mfg.copy.err.big", &[]));
    }
    let bad = || t("mfg.tpl.err.file", &[]);
    let j = jv::parse(src).ok_or_else(bad)?;
    if !jv::truthy(Some(&j)) || !jv::is_str(j.get("format"), TEMPLATE_FORMAT) {
        return Err(bad());
    }
    if j.get("version").and_then(Value::as_f64) != Some(1.0) {
        return Err(t("mfg.copy.err.version", &[]));
    }
    let packet = read_packet(j.get("packet").unwrap_or(&Value::Null))?;
    let mut base = template_name_of(j.get("name"));
    if base.is_empty() {
        base = template_name(fallback);
    }
    if base.is_empty() {
        base = "Template".to_string();
    }
    let have = open_store(storage.as_deref()).all;
    let mut name = base.clone();
    let mut n = 2;
    while have.iter().any(|e| same_name(e.get("name"), Some(&Value::String(name.clone())))) {
        name = format!("{} ({n})", js::trim(&js::slice16(&base, 72)));
        n += 1;
    }
    save_template(&name, &packet, storage, false)
}
