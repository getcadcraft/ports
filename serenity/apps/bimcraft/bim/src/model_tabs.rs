//! model-tabs.js (BimCraft 0.17.0, MW.1683): a project open as several tabs, the parts that need no page: `TabSet`, `copy_name`,
//! `recovery_order`, `same_file`, `compare_tables`. `loadCopy` (a duplicate: the model written to bytes and read again) needs the open
//! `IfcModel` and `IfcEditor` of the page and is not ported.

use serde_json::Value as J;

use crate::js;
use crate::jsv::{self, jobj};

pub const MAX_TABS: usize = 6;

/// `copyName(name, taken, word)`: "<name> copy", "<name> copy 2" … (the extension .ifc .rvt .rfa kept). `word` is taken as plain text
/// (the JavaScript builds a pattern from it; a word with pattern characters in it is not supported).
pub fn copy_name(name: &str, taken: &[String], word: &str) -> String {
    let low = name.to_ascii_lowercase();
    let ext_len = [".ifc", ".rvt", ".rfa"].iter().find(|e| low.ends_with(*e)).map_or(0, |e| e.len());
    let (base, ext) = name.split_at(name.len() - ext_len);
    // `base.replace(new RegExp(' ' + word + '( \\d+)?$'), '')`
    let tail = format!(" {word}");
    let mut base = base.to_string();
    let stripped = base.strip_suffix(&tail).map(str::to_string).or_else(|| {
        let (head, num) = base.rsplit_once(' ')?;
        if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) { head.strip_suffix(&tail).map(str::to_string) } else { None }
    });
    if let Some(s) = stripped {
        base = s;
    }
    let have: std::collections::HashSet<String> = taken.iter().map(|n| js::lower(n)).collect();
    let mut i = 1u64;
    loop {
        let n = format!("{base} {word}{}{ext}", if i > 1 { format!(" {i}") } else { String::new() });
        if !have.contains(&js::lower(&n)) {
            return n;
        }
        i += 1;
    }
}

/// One tab.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: String,
    pub name: String,
    pub from: Option<String>,
    pub renamed: bool,
}

/// `TabSet`: the open tabs and which one is in front.
#[derive(Clone, Debug, Default)]
pub struct TabSet {
    pub tabs: Vec<Tab>,
    pub front_id: Option<String>,
}

impl TabSet {
    pub fn new() -> TabSet {
        TabSet::default()
    }
    pub fn size(&self) -> usize {
        self.tabs.len()
    }
    pub fn full(&self) -> bool {
        self.tabs.len() >= MAX_TABS
    }
    pub fn get(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }
    pub fn front(&self) -> Option<&Tab> {
        self.front_id.as_deref().and_then(|id| self.get(id))
    }
    /// `add({ id, name, from })` → the new tab, or None when the limit is reached. `make_id` stands in for `newTabId()` (a time and a counter).
    pub fn add(&mut self, id: Option<&str>, name: &str, from: Option<&str>, make_id: &mut dyn FnMut() -> String) -> Option<&Tab> {
        if self.full() {
            return None;
        }
        let id = match id {
            Some(i) if !i.is_empty() => i.to_string(),
            _ => make_id(),
        };
        self.tabs.push(Tab { id, name: name.to_string(), from: from.map(str::to_string), renamed: false });
        self.tabs.last()
    }
    /// `rename(id, name)`: the name trimmed and cut to 120; false when there is no such tab or the name is empty.
    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let n = js::slice16(js::trim(name), 120);
        match self.tabs.iter_mut().find(|t| t.id == id) {
            Some(t) if !n.is_empty() => {
                t.name = n;
                t.renamed = true;
                true
            }
            _ => false,
        }
    }
    /// `move(id, to)`: the tab to another place (a place past either end goes to the end).
    pub fn move_tab(&mut self, id: &str, to: f64) -> bool {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return false };
        let tab = self.tabs.remove(i);
        let at = to.max(0.0).min(self.tabs.len() as f64);
        // `splice(NaN, …)` inserts at 0
        let at = if at.is_nan() { 0 } else { at as usize };
        self.tabs.insert(at, tab);
        true
    }
    /// `remove(id)`: the tab that comes forward when `id` goes (None when it was not the front one, or nothing is left).
    pub fn remove(&mut self, id: &str) -> Option<&Tab> {
        let i = self.tabs.iter().position(|t| t.id == id)?;
        self.tabs.remove(i);
        if self.front_id.as_deref() != Some(id) {
            return None;
        }
        self.front_id = None;
        self.tabs.get(i.min(self.tabs.len().saturating_sub(1)))
    }
}

/// `recoveryOrder(records, saved)`: recovered copies (records with `meta.tab`) in the order the tabs had; `saved` = { id: { name, order } }.
pub fn recovery_order(records: &[J], saved: &J) -> Vec<J> {
    let at = |r: &J| -> f64 {
        let tab = jsv::get_o(jsv::get(r, "meta"), "tab");
        let Some(tab) = tab else { return f64::INFINITY };
        if !jsv::truthy(Some(tab)) {
            return f64::INFINITY;
        }
        let key = jsv::sval(jsv::get(tab, "id"));
        fn nn(v: Option<&J>) -> Option<&J> {
            v.filter(|x| !x.is_null())
        }
        let o = nn(jsv::get_o(jsv::get(saved, &key), "order")).or_else(|| nn(jsv::get(tab, "order")));
        o.map_or(f64::INFINITY, |v| jsv::num(Some(v)))
    };
    let mut idx: Vec<(usize, &J)> = records.iter().enumerate().collect();
    idx.sort_by(|a, b| {
        let d = at(a.1) - at(b.1);
        // `d || a.i - b.i`: NaN and 0 fall through to the order they came in
        if d.is_nan() || d == 0.0 { a.0.cmp(&b.0) } else { js::sign_ord(d) }
    });
    idx.into_iter().map(|x| x.1.clone()).collect()
}

fn strict(a: Option<&J>, b: Option<&J>) -> bool {
    match (a, b) {
        (Some(J::Number(x)), Some(J::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(x), Some(y)) => x == y,
        (None, None) => true,
        _ => false,
    }
}

/// `sameFile(a, b)`: the same file chosen again: its name, size and time of last change.
pub fn same_file(a: &J, b: &J) -> bool {
    jsv::truthy(Some(a))
        && jsv::truthy(Some(b))
        && strict(jsv::get(a, "name"), jsv::get(b, "name"))
        && strict(jsv::get(a, "size"), jsv::get(b, "size"))
        && jsv::truthy(jsv::get(a, "lastModified"))
        && strict(jsv::get(a, "lastModified"), jsv::get(b, "lastModified"))
}

/// A `Map` built from rows: a later row with the same key replaces the value but keeps the first place.
fn keyed(rows: &[J], key: &str) -> Vec<(String, J)> {
    let mut out: Vec<(String, J)> = Vec::new();
    for r in rows {
        let k = jsv::sval(jsv::get(r, key));
        match out.iter_mut().find(|(q, _)| *q == k) {
            Some(slot) => slot.1 = r.clone(),
            None => out.push((k, r.clone())),
        }
    }
    out
}

fn pair(k: &str, kind: Option<&str>, a: J, b: J) -> J {
    let _ = k;
    let mut v = jobj(vec![]);
    if let (Some(kd), Some(o)) = (kind, v.as_object_mut()) {
        o.insert("kind".into(), J::String(kd.to_string()));
    }
    if let Some(o) = v.as_object_mut() {
        o.insert("a".into(), a);
        o.insert("b".into(), b);
    }
    v
}

/// `compareTables(a, b)`: levels and saved views of two models → `{ levels: [{ guid, a, b }], views: [{ kind, a, b }] }`. A level is
/// `{ guid, name, elevation (mm) }`; a view `{ id, name, body }`. `a` null: only in the second; `b` null: only in the first.
pub fn compare_tables(a: &J, b: &J) -> J {
    let rows = |v: &J, k: &str| -> Vec<J> { jsv::get(v, k).and_then(J::as_array).cloned().unwrap_or_default() };
    let mut levels: Vec<J> = Vec::new();
    let mut lb = keyed(&rows(b, "levels"), "guid");
    for x in rows(a, "levels") {
        let g = jsv::sval(jsv::get(&x, "guid"));
        let found = lb.iter().position(|(k, _)| *k == g);
        match found {
            None => levels.push(jobj(vec![("guid", jsv::get(&x, "guid").cloned().unwrap_or(J::Null)), ("a", x.clone()), ("b", J::Null)])),
            Some(i) => {
                let y = lb[i].1.clone();
                let de = (jsv::num(jsv::get(&x, "elevation")) - jsv::num(jsv::get(&y, "elevation"))).abs();
                if !strict(jsv::get(&x, "name"), jsv::get(&y, "name")) || de > 0.5 {
                    levels.push(jobj(vec![("guid", jsv::get(&x, "guid").cloned().unwrap_or(J::Null)), ("a", x.clone()), ("b", y)]));
                }
                lb.remove(i);
            }
        }
    }
    for (_, y) in lb {
        levels.push(jobj(vec![("guid", jsv::get(&y, "guid").cloned().unwrap_or(J::Null)), ("a", J::Null), ("b", y.clone())]));
    }
    let mut views: Vec<J> = Vec::new();
    let mut left = keyed(&rows(b, "views"), "id");
    let mut gone: Vec<J> = Vec::new();
    for x in rows(a, "views") {
        let id = jsv::sval(jsv::get(&x, "id"));
        let Some(i) = left.iter().position(|(k, _)| *k == id) else {
            gone.push(x);
            continue;
        };
        let y = left[i].1.clone();
        if !strict(jsv::get(&x, "name"), jsv::get(&y, "name")) {
            views.push(pair("", Some("renamed"), x.clone(), y));
        } else if !strict(jsv::get(&x, "body"), jsv::get(&y, "body")) {
            views.push(pair("", Some("changed"), x.clone(), y));
        }
        left.remove(i);
    }
    for x in gone {
        let xb = jsv::get(&x, "body");
        let hit = left.iter().position(|(_, v)| strict(jsv::get(v, "body"), xb) && xb.and_then(J::as_str) != Some(""));
        match hit {
            Some(i) => {
                let y = left.remove(i).1;
                views.push(pair("", Some("renamed"), x, y));
            }
            None => views.push(pair("", Some("removed"), x, J::Null)),
        }
    }
    for (_, y) in left {
        views.push(pair("", Some("added"), J::Null, y));
    }
    jobj(vec![("levels", J::Array(levels)), ("views", J::Array(views))])
}
