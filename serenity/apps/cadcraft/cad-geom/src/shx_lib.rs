//! shx-lib.js (0.17.0): the SHX fonts you gave CadCraft (0.8 D8.7), kept in memory. A font file is parsed the moment it is added.
//! `idbStore()` (the browser's IndexedDB) and the library's store (`init`, `persist`) are not ported: no browser here, the fonts last
//! as long as the library does.
//!
//!   [`ShxLibrary`]: `add`, `add_session`, `get`, `item`, `has`, `list`, `remove`, `clear`, `set_reverse`, `on_change`; a `generation`
//!   number that goes up on every change (the layout and face caches are dropped when it moves).
//! `list()` sorts by key in byte order (the JS uses `localeCompare`: the same for plain letters and digits).

use crate::shx::{ShxFont, ShxKind, parse_shx};
use std::collections::HashMap;
use std::rc::Rc;

/// `fontKey(name)`: "SIMPLEX.SHX", "simplex" and a path to Simplex.shx are all key "simplex".
pub fn font_key(name: &str) -> String {
    let last = name.rsplit(['\\', '/']).next().unwrap_or("");
    let low = last.to_lowercase();
    let t = if low.ends_with(".shx") && last.len() >= 4 { last.get(..last.len() - 4).unwrap_or(last) } else { last };
    cc_cad::js::trim(t).to_lowercase()
}
pub const MAX_FONT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_FONTS: usize = 200;

/// One font of the library.
#[derive(Clone)]
pub struct ShxItem {
    pub key: String,
    pub name: String,
    pub bytes: usize,
    pub font: Rc<ShxFont>,
    pub reverse: bool,
    pub raw: Vec<u8>,
    /// a font from a sheet set's support folder (used this session)
    pub support: bool,
}
/// `add`'s answer.
#[derive(Clone, Debug, PartialEq)]
pub enum AddResult {
    Ok { key: String, name: String, kind: ShxKind, shapes: usize, replaced: bool },
    Err { error: &'static str, detail: Option<String> },
}
/// `list()`'s rows.
#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub key: String,
    pub name: String,
    pub bytes: usize,
    pub kind: ShxKind,
    pub font_name: String,
    pub shapes: usize,
    pub reverse: bool,
}

#[derive(Default)]
pub struct ShxLibrary {
    pub items: HashMap<String, ShxItem>,
    pub generation: u64,
    listeners: Vec<Option<Box<dyn FnMut()>>>,
}
impl ShxLibrary {
    pub fn new() -> ShxLibrary {
        ShxLibrary::default()
    }
    /// `changed()`: a font was added, removed or re-marked: everyone who keeps faces or layouts forgets them.
    pub fn changed(&mut self) {
        self.generation += 1;
        for l in self.listeners.iter_mut().flatten() {
            l();
        }
    }
    /// `onChange(fn)`: the id to hand to [`ShxLibrary::off`].
    pub fn on_change(&mut self, f: Box<dyn FnMut()>) -> usize {
        self.listeners.push(Some(f));
        self.listeners.len() - 1
    }
    pub fn off(&mut self, id: usize) {
        if let Some(s) = self.listeners.get_mut(id) {
            *s = None;
        }
    }
    fn base_name(name: &str) -> String {
        name.rsplit(['\\', '/']).next().unwrap_or("").to_string()
    }
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> AddResult {
        let key = font_key(name);
        if key.is_empty() {
            return AddResult::Err { error: "no_name", detail: None };
        }
        if bytes.len() > MAX_FONT_BYTES {
            return AddResult::Err { error: "too_big", detail: None };
        }
        if !self.items.contains_key(&key) && self.items.len() >= MAX_FONTS {
            return AddResult::Err { error: "too_many", detail: None };
        }
        let font = match parse_shx(bytes) {
            Ok(f) => f,
            Err(e) => return AddResult::Err { error: "not_shx", detail: Some(e.0) },
        };
        let old = self.items.get(&key);
        let it = ShxItem {
            key: key.clone(),
            name: Self::base_name(name),
            bytes: bytes.len(),
            reverse: old.is_some_and(|o| o.reverse),
            raw: bytes.to_vec(),
            font: Rc::new(font),
            support: false,
        };
        let r = AddResult::Ok {
            key: key.clone(),
            name: it.name.clone(),
            kind: it.font.kind,
            shapes: it.font.shapes.len(),
            replaced: old.is_some(),
        };
        self.items.insert(key, it);
        self.changed();
        r
    }
    /// MW.592: a font from a sheet set's support folder: used this session, in place of one of the same name. `Ok(replaced)`.
    pub fn add_session(&mut self, name: &str, bytes: &[u8]) -> Result<bool, &'static str> {
        let key = font_key(name);
        if key.is_empty() {
            return Err("no_name");
        }
        if bytes.len() > MAX_FONT_BYTES {
            return Err("too_big");
        }
        let font = parse_shx(bytes).map_err(|_| "not_shx")?;
        let old = self.items.get(&key);
        let it = ShxItem {
            key: key.clone(),
            name: Self::base_name(name),
            bytes: bytes.len(),
            reverse: old.is_some_and(|o| o.reverse),
            raw: bytes.to_vec(),
            font: Rc::new(font),
            support: true,
        };
        let replaced = old.is_some();
        self.items.insert(key, it);
        self.changed();
        Ok(replaced)
    }
    pub fn get(&self, name: &str) -> Option<Rc<ShxFont>> {
        self.items.get(&font_key(name)).map(|i| i.font.clone())
    }
    pub fn item(&self, name: &str) -> Option<&ShxItem> {
        self.items.get(&font_key(name))
    }
    pub fn has(&self, name: &str) -> bool {
        self.items.contains_key(&font_key(name))
    }
    pub fn list(&self) -> Vec<ListRow> {
        let mut v: Vec<ListRow> = self
            .items
            .values()
            .map(|i| ListRow {
                key: i.key.clone(),
                name: i.name.clone(),
                bytes: i.bytes,
                kind: i.font.kind,
                font_name: i.font.name.clone(),
                shapes: i.font.shapes.len(),
                reverse: i.reverse,
            })
            .collect();
        v.sort_by(|a, b| a.key.cmp(&b.key));
        v
    }
    pub fn remove(&mut self, name: &str) -> bool {
        if self.items.remove(&font_key(name)).is_none() {
            return false;
        }
        self.changed();
        true
    }
    pub fn clear(&mut self) -> usize {
        if self.items.is_empty() {
            return 0;
        }
        let n = self.items.len();
        self.items.clear();
        self.changed();
        n
    }
    pub fn set_reverse(&mut self, name: &str, on: bool) -> bool {
        let Some(it) = self.items.get_mut(&font_key(name)) else { return false };
        it.reverse = on;
        self.changed();
        true
    }
}
