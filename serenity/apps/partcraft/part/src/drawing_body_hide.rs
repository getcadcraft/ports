//! drawing-body-hide.js (0.16 MW.1580, 0.17.0): what sits on a body that its view leaves out. A dimension, center mark, ordinate
//! series, symbol, leader or balloon on such a body is not drawn and not lost. An anchor belongs to a body by the named faces it
//! holds to (`regen.faces`, `regen.faceBody`); it counts as hidden when every face it can be traced by is of a hidden body.
//! Also the three drawing-model.js helpers it stands on: `addedView`, `parentOf`, `ownHidden` and `viewHide`.

use crate::jv;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// `addedView(d, id)`: the view an added view id names.
pub fn added_view<'a>(d: Option<&'a Value>, id: &str) -> Option<&'a Value> {
    jv::arr(d.and_then(|d| d.get("views"))).iter().find(|v| jv::s(v, "id") == id)
}
/// `parentOf(d, id)`: the parent a view is drawn from (none for standard, flat and built-in main views).
pub fn parent_of(d: Option<&Value>, id: &str) -> Option<String> {
    if id == "detail" {
        let of = d.and_then(|d| d.get("detail")).and_then(|x| x.get("of"));
        return if jv::truthy(of) { of.map(|x| crate::js::string_of(Some(x))) } else { None };
    }
    let v = added_view(d, id)?;
    if jv::truthy(v.get("of")) { Some(crate::js::string_of(v.get("of"))) } else { None }
}
/// `ownHidden(d, id)`: the bodies view `id` itself leaves out (layout[id].hideBodies).
pub fn own_hidden<'a>(d: Option<&'a Value>, id: &str) -> &'a [Value] {
    let l = d.and_then(|d| d.get("layout")).and_then(|l| l.get(id)).and_then(|x| x.get("hideBodies"));
    if jv::truthy(l) { jv::arr(l) } else { &[] }
}
/// `viewHide(d, id)`: the bodies view `id` leaves out: its saved view's (or its parent view's) and its own.
pub fn view_hide(d: Option<&Value>, id: &str) -> HashSet<String> {
    let mut out: HashSet<String> = own_hidden(d, id).iter().map(|x| crate::js::string_of(Some(x))).collect();
    let mut k = Some(id.to_string());
    let mut n = 0;
    while let Some(key) = k.filter(|s| !s.is_empty()) {
        if n >= 50 {
            break;
        }
        let s = d.and_then(|d| d.get("layout")).and_then(|l| l.get(key.as_str())).and_then(|l| l.get("saved"));
        if jv::truthy(s) {
            for b in jv::arr(s.and_then(|s| s.get("hide")).and_then(|h| h.get("bodies"))) {
                out.insert(crate::js::string_of(Some(b)));
            }
            break;
        }
        k = parent_of(d, &key);
        n += 1;
    }
    out
}

fn names_of(a: Option<&Value>, out: &mut Vec<String>) {
    let Some(a) = a.filter(|a| jv::truthy(Some(a))) else { return };
    for f in jv::arr(a.get("faces")) {
        out.push(crate::js::string_of(Some(f)));
    }
    if jv::truthy(a.get("face")) {
        out.push(crate::js::string_of(a.get("face")));
    }
    for h in jv::arr(a.get("holes")) {
        names_of(Some(h), out);
    }
}

/// `bodyHideTest(drawing, model)`: `view(id)`, `reference(viewId, anchor)` (the JS `ref`), `dim(dimension)`, `item(item)`.
pub struct BodyHide<'a> {
    drawing: &'a Value,
    features: &'a [Value],
    /// Face name → body id of one build, with the names in the order they were set.
    map: Option<(HashMap<String, String>, Vec<String>)>,
    seen: RefCell<HashMap<String, HashSet<String>>>,
}

/// `bodyHideTest(drawing, model)`; model = `{ regen, part }`.
pub fn body_hide_test<'a>(drawing: &'a Value, model: Option<&'a Value>) -> BodyHide<'a> {
    let regen = model.and_then(|m| m.get("regen"));
    let map = regen.and_then(|r| {
        let faces = r.get("faces").filter(|x| jv::truthy(Some(x)))?;
        let fb = r.get("faceBody").filter(|x| jv::truthy(Some(x)))?;
        let fb = jv::arr(Some(fb));
        let mut m: HashMap<String, String> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        for (i, f) in jv::arr(Some(faces)).iter().enumerate() {
            let name = f.get("name");
            let body = fb.get(i);
            if jv::truthy(name) && jv::truthy(body) {
                let (n, b) = (crate::js::string_of(name), crate::js::string_of(body));
                if m.insert(n.clone(), b).is_none() {
                    order.push(n);
                }
            }
        }
        Some((m, order))
    });
    let features = model.and_then(|m| m.get("part")).map_or(&[][..], |p| jv::arr(p.get("features")));
    BodyHide { drawing, features, map, seen: RefCell::new(HashMap::new()) }
}

impl BodyHide<'_> {
    /// `view(id)`: the bodies the view leaves out.
    pub fn view(&self, id: &str) -> HashSet<String> {
        let mut s = self.seen.borrow_mut();
        s.entry(id.to_string()).or_insert_with(|| view_hide(Some(self.drawing), id)).clone()
    }
    fn names(&self, list: &[String], hide: &HashSet<String>) -> bool {
        let Some((map, _)) = &self.map else { return false };
        let ids: Vec<&String> = list.iter().filter_map(|n| map.get(n)).collect();
        !ids.is_empty() && ids.iter().all(|id| hide.contains(*id))
    }
    /// `ref(viewId, anchor)`: is the anchor on a hidden body?
    pub fn reference(&self, view_id: &str, a: Option<&Value>) -> bool {
        let hide = self.view(view_id);
        if hide.is_empty() {
            return false;
        }
        let mut l = Vec::new();
        names_of(a, &mut l);
        self.names(&l, &hide)
    }
    /// A model dimension: the faces its feature (or the features that use its sketch) made.
    fn source(&self, view_id: &str, src: Option<&Value>) -> bool {
        let hide = self.view(view_id);
        let Some((_, order)) = &self.map else { return false };
        let f = src.and_then(|s| s.get("f")).filter(|x| jv::truthy(Some(x)));
        if hide.is_empty() || f.is_none() {
            return false;
        }
        let f = crate::js::string_of(f);
        let mut makers = vec![f.clone()];
        for x in self.features {
            if jv::is_str(x.get("sketch"), &f) {
                makers.push(crate::js::string_of(x.get("id")));
            }
        }
        let mine: Vec<String> = order.iter().filter(|n| makers.iter().any(|id| n.starts_with(&format!("{id}.")))).cloned().collect();
        self.names(&mine, &hide)
    }
    /// `dim(m)`: is a dimension on a hidden body?
    pub fn dim(&self, m: &Value) -> bool {
        let view = jv::s(m, "view");
        jv::arr(m.get("refs")).iter().any(|a| self.reference(view, Some(a)))
            || (match m.get("dir").and_then(|d| d.get("ref")).filter(|r| jv::truthy(Some(r))) {
                Some(r) => self.reference(view, Some(r)),
                None => false,
            })
            || (jv::s(m, "type") == "model" && self.source(view, m.get("src")))
    }
    /// `item(q)`: is a symbol, leader or balloon on a hidden body?
    pub fn item(&self, q: &Value) -> bool {
        if !jv::truthy(q.get("view")) {
            return false;
        }
        let view = crate::js::string_of(q.get("view"));
        let hide = self.view(&view);
        if hide.is_empty() {
            return false;
        }
        if jv::s(q, "kind") == "balloon" {
            let key = if q.get("body").is_some() { q.get("body") } else { q.get("inst") };
            return match key {
                Some(Value::String(s)) => hide.contains(s),
                _ => false,
            };
        }
        self.reference(&view, q.get("ref"))
    }
}
