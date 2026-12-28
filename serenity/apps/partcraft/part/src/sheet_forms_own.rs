//! sheet-forms-own.js — 0.16: forms of your own for sheet metal shapes. DOM-free.
//!
//! A form: `{ name, loops: [[x, y] …] (one closed loop, mm, its origin the middle of its box), depth, lean (degrees
//! from the upright), open (top cut away), note }`, or (MW.1676, from a body) `{ name, punch, note }`. Three places
//! hold forms: the LIST (your list, kept in the browser's store in the JS; here [`OwnForms::store`], the text the
//! browser would hold under [`STORE_KEY`]), the PART (forms carried by an opened part file) and the file
//! `.pcforms.json`: `{ format, version, forms }`.
//!
//! The JS keeps the list and the part's forms in module variables; here they are the fields of an [`OwnForms`].

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::sheet_form::{OWN_POINTS, simple_loop};
use crate::sheet_punch::{Punch, punch_local, punch_numbers_ok, punch_outline};
use crate::spline::P2;
use serde_json::Value;

/// `STORE_KEY`.
pub const STORE_KEY: &str = "partcraft.sheetForms";
/// `FILE_FORMAT`.
pub const FILE_FORMAT: &str = "partcraft-sheet-forms";
/// `FILE_VERSION`: 2: a list may hold a form from a body (MW.1676); a list without one is still written as 1.
pub const FILE_VERSION: f64 = 2.0;
/// `FILE_EXT`.
pub const FILE_EXT: &str = ".pcforms.json";
/// `MAX_FORMS`.
pub const MAX_FORMS: usize = 100;
/// `MAX_NAME`.
pub const MAX_NAME: usize = 40;
/// `MAX_NOTE`.
pub const MAX_NOTE: usize = 120;

fn num(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}

/// `centred(loop)`: the loop moved so the middle of its box is the origin.
pub fn centred(lp: &[P2]) -> Vec<P2> {
    let xs = lp.iter().map(|p| p[0]);
    let ys = lp.iter().map(|p| p[1]);
    let cx = (js::min_of(xs.clone()) + js::max_of(xs)) / 2.0;
    let cy = (js::min_of(ys.clone()) + js::max_of(ys)) / 2.0;
    lp.iter().map(|p| [js::fixed_num(p[0] - cx, 6), js::fixed_num(p[1] - cy, 6)]).collect()
}

fn strip_ctrl_note(s: &str) -> String {
    js::trim(&js::strip_ctrl(s)).to_string()
}

fn punch_copy_unlinked(p: &Value) -> Value {
    match Punch::from_json(p) {
        Some(mut q) => {
            q.from = None;
            q.to_json()
        }
        None => Value::Null,
    }
}

/// `checkForm(raw, others)`: check one form as typed or read from a file → the cleaned entry, or the refusal in words.
/// `others`: names already taken.
pub fn check_form(raw: &Value, others: &[String]) -> Result<Value, String> {
    let no = |key: &str, vars: &[(&str, F)]| Err(t(key, vars));
    if !raw.is_object() {
        return no("sheet.forms.err.not_form", &[]);
    }
    let name = match jv::as_str(raw.get("name")) {
        Some(s) => {
            let kept: String = s.chars().filter(|&c| !(c <= '\u{1f}' || c == '\u{7f}' || c == '<' || c == '>' || c == '"')).collect();
            let mut out = String::new();
            let mut ws = false;
            for c in js::trim(&kept).chars() {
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
        return no("sheet.forms.err.name_empty", &[]);
    }
    if js::len16(&name) > MAX_NAME {
        return no("sheet.forms.err.name_bad", &[("max", F::N(js::f(MAX_NAME)))]);
    }
    if others.contains(&name) {
        return no("sheet.forms.err.name_taken", &[("name", F::S(name))]);
    }
    if let Some(p) = raw.get("punch") {
        let good = jv::truthy(Some(p)) && punch_numbers_ok(p) && Punch::from_json(p).is_some_and(|q| punch_local(&q).is_ok());
        if !good {
            return no("sheet.forms.err.numbers", &[]);
        }
        let about = jv::as_str(raw.get("note")).map(|n| strip_ctrl_note(&js::slice16(n, MAX_NOTE))).unwrap_or_default();
        return Ok(jv::obj(vec![("name", name.into()), ("punch", punch_copy_unlinked(p)), ("note", about.into())]));
    }
    let Some(loops) = jv::as_arr(raw.get("loops")).filter(|l| l.len() == 1) else { return no("sheet.forms.err.loops", &[]) };
    let Some(l) = loops[0].as_array().filter(|l| l.len() >= 3 && l.len() <= OWN_POINTS) else {
        return no("sheet.forms.err.points", &[("max", F::N(js::f(OWN_POINTS)))]);
    };
    let pts_ok = l.iter().all(|p| p.as_array().is_some_and(|q| q.len() == 2 && num(q.first(), -1e5, 1e5) && num(q.get(1), -1e5, 1e5)));
    if !pts_ok {
        return no("sheet.forms.err.numbers", &[]);
    }
    let pts: Vec<P2> = l
        .iter()
        .map(|p| {
            let q = jv::arr(Some(p));
            [jv::as_num(q.first()).unwrap_or(f64::NAN), jv::as_num(q.get(1)).unwrap_or(f64::NAN)]
        })
        .collect();
    let Some(simple) = simple_loop(&pts) else { return no("sheet.forms.err.cross", &[]) };
    if !num(raw.get("depth"), 0.01, 1000.0) {
        return no("sheet.forms.err.depth", &[]);
    }
    if !num(raw.get("lean"), 5.0, 60.0) {
        return no("sheet.forms.err.lean", &[]);
    }
    if let Some(o) = raw.get("open") {
        if !o.is_boolean() {
            return no("sheet.forms.err.open", &[]);
        }
    }
    let note = match raw.get("note") {
        None | Some(Value::Null) => "",
        Some(Value::String(s)) if js::len16(s) <= MAX_NOTE => s.as_str(),
        _ => return no("sheet.forms.err.note", &[("max", F::N(js::f(MAX_NOTE)))]),
    };
    Ok(jv::obj(vec![
        ("name", name.into()),
        ("loops", Value::Array(vec![Value::Array(centred(&simple).iter().map(|p| jv::pt2(*p)).collect())])),
        ("depth", raw.get("depth").cloned().unwrap_or(Value::Null)),
        ("lean", raw.get("lean").cloned().unwrap_or(Value::Null)),
        ("open", jv::is_true(raw.get("open")).into()),
        ("note", strip_ctrl_note(note).into()),
    ]))
}

/// The three places forms live: the list (and the text the store holds), and the forms of an opened part.
#[derive(Clone, Debug, Default)]
pub struct OwnForms {
    list: Vec<Value>,
    part: Vec<(String, Value)>,
    /// The text under `localStorage['partcraft.sheetForms']`.
    pub store: Option<String>,
    /// A full or blocked store: the list lasts this session.
    pub store_blocked: bool,
}

impl OwnForms {
    /// A store holding `stored` (what `localStorage` has under [`STORE_KEY`]), blocked when it refuses writes.
    pub fn with_store(stored: Option<String>, blocked: bool) -> OwnForms {
        OwnForms { store: stored, store_blocked: blocked, ..Default::default() }
    }

    /// `getList()`.
    pub fn get_list(&self) -> Vec<Value> {
        self.list.clone()
    }

    /// `allForms()`: every form a shape can use: the list's, then the part's (the part's numbers win a shared name),
    /// each with `where`: `list`, `part` or `both`.
    pub fn all_forms(&self) -> Vec<Value> {
        let mut m: Vec<(String, Value)> = Vec::new();
        let with = |e: &Value, w: &str| {
            let mut c = e.clone();
            jv::set(&mut c, "where", w.into());
            c
        };
        for e in &self.list {
            let name = js::str_of(e.get("name"));
            let v = with(e, "list");
            match m.iter().position(|x| x.0 == name) {
                Some(p) => m[p].1 = v,
                None => m.push((name, v)),
            }
        }
        for (_, e) in &self.part {
            let name = js::str_of(e.get("name"));
            let has = m.iter().position(|x| x.0 == name);
            let v = with(e, if has.is_some() { "both" } else { "part" });
            match has {
                Some(p) => m[p].1 = v,
                None => m.push((name, v)),
            }
        }
        m.into_iter().map(|x| x.1).collect()
    }

    /// `getForm(name)`.
    pub fn get_form(&self, name: &str) -> Option<Value> {
        self.all_forms().into_iter().find(|e| jv::is_str(e.get("name"), name))
    }

    /// `setList(list, { store })`.
    pub fn set_list(&mut self, list: Vec<Value>, store: bool) {
        self.list = list;
        if store && !self.store_blocked {
            let v = jv::obj(vec![("version", jv::num(FILE_VERSION)), ("forms", Value::Array(self.list.clone()))]);
            self.store = Some(jv::stringify(&v));
        }
    }

    /// `loadList()`: the list from the store.
    pub fn load_list(&mut self) -> Vec<Value> {
        let forms = match self.store.clone().filter(|s| !s.is_empty()) {
            Some(raw) => read_list_text(&raw).unwrap_or_default(),
            None => Vec::new(),
        };
        self.set_list(forms, false);
        self.get_list()
    }

    /// `saveForm(raw, index)`: add (index -1) or change (index) one form → the entry, or the refusal in words.
    pub fn save_form(&mut self, raw: &Value, index: f64) -> Result<Value, String> {
        let others: Vec<String> =
            self.list.iter().enumerate().filter(|(i, _)| js::f(*i) != index).map(|(_, e)| js::str_of(e.get("name"))).collect();
        let entry = check_form(raw, &others)?;
        let mut next = self.list.clone();
        match js::idx(index).filter(|i| *i < next.len()) {
            Some(i) => next[i] = entry.clone(),
            None => next.push(entry.clone()),
        }
        if next.len() > MAX_FORMS {
            return Err(t("sheet.forms.err.too_many", &[("max", F::N(js::f(MAX_FORMS)))]));
        }
        self.set_list(next, true);
        Ok(entry)
    }

    /// `removeForm(index)`.
    pub fn remove_form(&mut self, index: f64) {
        if let Some(i) = js::idx(index).filter(|i| *i < self.list.len()) {
            let next: Vec<Value> = self.list.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, e)| e.clone()).collect();
            self.set_list(next, true);
        }
    }

    /// `listText(list)` of this list.
    pub fn list_text(&self) -> String {
        list_text(&self.list)
    }

    /// `clashes(incoming)`: the names of incoming forms the list already has.
    pub fn clashes(&self, incoming: &[Value]) -> Vec<String> {
        incoming.iter().filter(|e| self.list.iter().any(|x| x.get("name") == e.get("name"))).map(|e| js::str_of(e.get("name"))).collect()
    }

    /// `mergeForms(incoming, replace)`: merge a file's forms into the list: new names added; a name the list has is
    /// replaced (`replace`) or kept → `{ added, replaced, kept }`, or the refusal in words.
    pub fn merge_forms(&mut self, incoming: &[Value], replace: bool) -> Result<Value, String> {
        let mut next = self.list.clone();
        let (mut added, mut replaced, mut kept) = (0usize, 0usize, 0usize);
        for e in incoming {
            match next.iter().position(|x| x.get("name") == e.get("name")) {
                None => {
                    next.push(e.clone());
                    added += 1;
                }
                Some(i) if replace => {
                    next[i] = e.clone();
                    replaced += 1;
                }
                Some(_) => kept += 1,
            }
        }
        if next.len() > MAX_FORMS {
            return Err(t("sheet.forms.err.too_many", &[("max", F::N(js::f(MAX_FORMS)))]));
        }
        self.set_list(next, true);
        Ok(jv::obj(vec![("added", jv::unum(added)), ("replaced", jv::unum(replaced)), ("kept", jv::unum(kept))]))
    }

    /// `usedForms(part)`: the forms the part's shapes use, for the part file.
    pub fn used_forms(&self, part: &Value) -> Vec<Value> {
        let mut out = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for f in jv::arr(part.get("features")) {
            let shape = jv::s(f, "shape");
            if jv::s(f, "type") != "sheetform" || (shape != "own" && shape != "body") || !jv::truthy(f.get("form")) {
                continue;
            }
            let form = js::str_of(f.get("form"));
            if seen.contains(&form) {
                continue;
            }
            let missing = if shape == "body" {
                !jv::truthy(f.get("punch"))
            } else {
                !jv::arr(f.get("loops")).first().is_some_and(|l| jv::truthy(Some(l)))
            };
            if missing {
                continue;
            }
            seen.push(form.clone());
            let note: Value =
                self.get_form(&form).and_then(|e| e.get("note").filter(|n| jv::truthy(Some(n))).cloned()).unwrap_or_else(|| "".into());
            if shape == "body" {
                out.push(jv::obj(vec![
                    ("name", form.into()),
                    ("punch", punch_copy_unlinked(f.get("punch").unwrap_or(&Value::Null))),
                    ("note", note),
                ]));
                continue;
            }
            out.push(jv::obj(vec![
                ("name", form.into()),
                ("loops", f.get("loops").cloned().unwrap_or(Value::Null)),
                ("depth", f.get("depth").cloned().unwrap_or(Value::Null)),
                ("lean", f.get("lean").cloned().unwrap_or(Value::Null)),
                ("open", jv::is_true(f.get("open")).into()),
                ("note", note),
            ]));
        }
        out
    }

    /// `adoptPartForms(raw)`: a part file's `ownForms` (untrusted) → adopted for this session. The refusal in words
    /// when damaged.
    pub fn adopt_part_forms(&mut self, raw: Option<&Value>) -> Result<(), String> {
        let Some(raw) = raw.filter(|r| !r.is_null()) else { return Ok(()) };
        let Some(a) = raw.as_array().filter(|a| a.len() <= MAX_FORMS) else { return Err(t("sheet.forms.file.bad_part", &[])) };
        let mut got: Vec<Value> = Vec::new();
        for r in a {
            let names: Vec<String> = got.iter().map(|e| js::str_of(e.get("name"))).collect();
            match check_form(r, &names) {
                Ok(e) => got.push(e),
                Err(e) => {
                    let name = jv::as_str(r.get("name")).map(|s| js::slice16(s, MAX_NAME)).unwrap_or_else(|| "?".to_string());
                    return Err(t("sheet.forms.file.bad_part_form", &[("name", F::S(name)), ("problem", F::S(js::drop_final_dot(&e)))]));
                }
            }
        }
        for e in got {
            let name = js::str_of(e.get("name"));
            match self.part.iter().position(|x| x.0 == name) {
                Some(p) => self.part[p].1 = e,
                None => self.part.push((name, e)),
            }
        }
        Ok(())
    }

    /// `resetForms()`.
    pub fn reset_forms(&mut self) {
        self.part.clear();
        self.list.clear();
    }
}

/// `listText(list)`: the text of a `.pcforms.json` file.
pub fn list_text(list: &[Value]) -> String {
    let version = if list.iter().any(|e| jv::truthy(e.get("punch"))) { FILE_VERSION } else { 1.0 };
    let forms: Vec<Value> = list
        .iter()
        .map(|e| {
            let g = |k: &str| e.get(k).cloned().unwrap_or(Value::Null);
            if jv::truthy(e.get("punch")) {
                jv::obj(vec![("name", g("name")), ("punch", g("punch")), ("note", g("note"))])
            } else {
                jv::obj(vec![
                    ("name", g("name")),
                    ("loops", g("loops")),
                    ("depth", g("depth")),
                    ("lean", g("lean")),
                    ("open", g("open")),
                    ("note", g("note")),
                ])
            }
        })
        .collect();
    jv::stringify_pretty(&jv::obj(vec![("format", FILE_FORMAT.into()), ("version", jv::num(version)), ("forms", Value::Array(forms))]), 1)
}

/// `readListText(text)`: read file text → the checked forms, or the refusal in words. Nothing in a file is run.
pub fn read_list_text(text: &str) -> Result<Vec<Value>, String> {
    let Some(j) = jv::parse(text) else { return Err(t("sheet.forms.file.not_json", &[])) };
    if !j.is_object() || !jv::is_str(j.get("format"), FILE_FORMAT) {
        return Err(t("sheet.forms.file.not_list", &[]));
    }
    let Some(v) = jv::int(j.get("version")).filter(|v| *v >= 1.0) else { return Err(t("sheet.forms.file.no_version", &[])) };
    if v > FILE_VERSION {
        return Err(t("sheet.forms.file.newer", &[("v", F::N(v)), ("max", F::N(FILE_VERSION))]));
    }
    let Some(forms) = jv::as_arr(j.get("forms")) else { return Err(t("sheet.forms.file.no_forms", &[])) };
    if forms.len() > MAX_FORMS {
        return Err(t("sheet.forms.err.too_many", &[("max", F::N(js::f(MAX_FORMS)))]));
    }
    let mut out: Vec<Value> = Vec::new();
    for raw in forms {
        let names: Vec<String> = out.iter().map(|e| js::str_of(e.get("name"))).collect();
        match check_form(raw, &names) {
            Ok(e) => out.push(e),
            Err(e) => {
                let name = jv::as_str(raw.get("name")).map(|s| js::slice16(s, MAX_NAME)).unwrap_or_else(|| "?".to_string());
                return Err(t("sheet.forms.file.bad_form", &[("name", F::S(name)), ("problem", F::S(js::drop_final_dot(&e)))]));
            }
        }
    }
    Ok(out)
}

/// `formPicture(e)`: the outline of a form as it stands on the wall, for its small picture.
pub fn form_picture(e: &Value) -> Vec<P2> {
    match e.get("punch").filter(|p| jv::truthy(Some(p))).and_then(Punch::from_json) {
        None => jv::arr(e.get("loops"))
            .first()
            .map(|l| {
                jv::arr(Some(l))
                    .iter()
                    .map(|p| {
                        let q = jv::arr(Some(p));
                        [jv::as_num(q.first()).unwrap_or(f64::NAN), jv::as_num(q.get(1)).unwrap_or(f64::NAN)]
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Some(p) => punch_local(&p).map(|l| punch_outline(&l)).unwrap_or_default(),
    }
}

/// `punchSize(e)`: a body form's sizes `{ w, l, h }`.
pub fn punch_size(e: &Value) -> Value {
    match e.get("punch").and_then(Punch::from_json).and_then(|p| punch_local(&p).ok()) {
        Some(l) => jv::obj(vec![("w", jv::num(l.size[0])), ("l", jv::num(l.size[1])), ("h", jv::num(l.height))]),
        None => jv::obj(vec![("w", jv::num(0.0)), ("l", jv::num(0.0)), ("h", jv::num(0.0))]),
    }
}
