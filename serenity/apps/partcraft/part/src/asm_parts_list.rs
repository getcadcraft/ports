//! asm-parts-list.js (0.17.0, 0.12 ORS4.14): the parts list on an assembly drawing, with an order, item numbers and wording that are the
//! drawing's own (DOM-free). `drawing.partsList = { sheet?, at?, cols, order, numbers, edits, extra, fasteners?, props?, hidden? }`; a key is a
//! part's id in the assembly (one row for each part, as bom.js `bomRows`) or `x<n>`. The list and the bom rows are JSON values; a bom row's
//! `props` (a Map in the JS: lower-case field name → text) is an object.
//!
//! The Kind column's words `pipelist.kind` and `mw520.kind.part` are in no Rust catalog yet (reported): `t` answers the key.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const PL_COLUMNS: [&str; 9] = ["item", "qty", "number", "name", "description", "supplier", "orderNo", "material", "mass"];
pub const PL_DEFAULT_COLUMNS: [&str; 6] = ["item", "qty", "number", "name", "material", "mass"];
pub const PL_FIELDS: [&str; 8] = ["number", "name", "description", "supplier", "orderNo", "material", "qty", "mass"];
pub const MAX_ROWS: usize = 2000;
pub const MAX_EXTRA: usize = 100;
pub const MAX_PROP_COLS: usize = 100;

/// `KEY = /^[A-Za-z0-9_-]{1,40}$/`.
fn good_key(s: &str) -> bool {
    (1..=40).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
/// `/^x[1-9]\d{0,3}$/` (`first` = 'x') or `/^s[1-9]\d{0,4}$/`.
fn tagged(s: &str, first: char, max_digits: usize) -> bool {
    let mut cs = s.chars();
    cs.next() == Some(first) && {
        let rest: Vec<char> = cs.collect();
        (1..=max_digits).contains(&rest.len()) && rest[0] != '0' && rest.iter().all(char::is_ascii_digit)
    }
}

/// `newPartsList()`.
pub fn new_parts_list() -> Value {
    json!({"cols": PL_DEFAULT_COLUMNS, "order": [], "numbers": {}, "edits": {}, "extra": []})
}

/// `massText(g)`.
pub fn mass_text(g: Option<&Value>) -> String {
    match g {
        None | Some(Value::Null) => String::new(),
        Some(v) => {
            let x = jv::as_num(Some(v)).unwrap_or(f64::NAN);
            if x >= 1000.0 {
                format!("{} kg", js::num_str(js::fixed_num(x / 1000.0, 3)))
            } else {
                format!("{} g", js::num_str(js::fixed_num(x, 2)))
            }
        }
    }
}

fn strs(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().map(|x| js::string_of(Some(x))).collect()
}
fn pid(r: &Value) -> String {
    js::string_of(r.get("pid"))
}
fn set_strs(pl: &mut Value, k: &str, v: Vec<String>) {
    jv::set(pl, k, Value::Array(v.into_iter().map(Value::String).collect()));
}
/// `fastenerKeys(bom)`.
fn fastener_keys(bom: &[Value]) -> HashSet<String> {
    bom.iter().filter(|r| jv::truthy(r.get("fastener"))).map(pid).collect()
}
fn extra_keys(pl: &Value) -> Vec<String> {
    jv::arr(pl.get("extra")).iter().map(|x| js::string_of(x.get("key"))).collect()
}
/// `keysNow(pl, bom)`.
fn keys_now(pl: &Value, bom: &[Value]) -> Vec<String> {
    let live: HashSet<String> = bom.iter().map(pid).chain(extra_keys(pl)).collect();
    let keys: Vec<String> = strs(pl.get("order")).into_iter().filter(|k| live.contains(k)).collect();
    let f = pl.get("fasteners");
    if !jv::is_str(f, "group") && !jv::is_str(f, "omit") {
        return keys;
    }
    let fast = fastener_keys(bom);
    let (plain, fastened): (Vec<String>, Vec<String>) = keys.into_iter().partition(|k| !fast.contains(k));
    if jv::is_str(f, "omit") { plain } else { plain.into_iter().chain(fastened).collect() }
}

/// `listCols(pl, rows)`: every column in order; a part field's column is `p:<field name>`.
pub fn list_cols(pl: &Value, rows: &[Value]) -> Vec<String> {
    let mut cols = strs(pl.get("cols"));
    cols.extend(strs(pl.get("props")).into_iter().map(|n| format!("p:{n}")));
    let pipes = rows.iter().any(|r| jv::truthy(r.get("pipe")));
    if pipes || rows.iter().any(|r| jv::truthy(r.get("harness"))) {
        let at = cols.iter().position(|c| c == "item").map_or(0, |i| i + 1);
        cols.insert(at, "kind".to_string());
        let anchor = if cols.iter().any(|c| c == "qty") { "qty" } else { "kind" };
        let at = cols.iter().position(|c| c == anchor).map_or(0, |i| i + 1);
        let mut add = vec!["length".to_string()];
        if pipes {
            add.push("size".to_string());
        }
        for (k, c) in add.into_iter().enumerate() {
            cols.insert(at + k, c);
        }
    }
    cols
}
/// `setPropColumn(pl, name, on)`.
pub fn set_prop_column(pl: &mut Value, name: &str, on: bool) {
    let low = js::lower(name);
    let mut next: Vec<String> = strs(pl.get("props")).into_iter().filter(|n| js::lower(n) != low).collect();
    if on {
        next.push(name.to_string());
        next.truncate(MAX_PROP_COLS);
    }
    if next.is_empty() {
        jv::del(pl, "props");
    } else {
        set_strs(pl, "props", next);
    }
}

/// `withFastenerHeading(rows, pl, heading)`: the rows with the fasteners' heading line put before the first of them (grouped lists only).
pub fn with_fastener_heading(rows: &[Value], pl: &Value, heading: &str) -> Vec<Value> {
    let at = if jv::is_str(pl.get("fasteners"), "group") { rows.iter().position(|r| jv::truthy(r.get("fastener"))) } else { None };
    let Some(at) = at else { return rows.to_vec() };
    let cols = strs(pl.get("cols"));
    let col = if cols.iter().any(|c| c == "name") {
        "name".to_string()
    } else {
        cols.iter().find(|c| *c != "item").cloned().unwrap_or_else(|| "item".to_string())
    };
    let mut line = json!({"item": "", "qty": "", "number": "", "name": "", "description": "", "supplier": "", "orderNo": "", "material": "", "mass": "", "heading": true});
    jv::set(&mut line, &col, json!(heading));
    let mut out = rows[..at].to_vec();
    out.push(line);
    out.extend_from_slice(&rows[at..]);
    out
}
/// `maxNumber(pl)`.
fn max_number(pl: &Value) -> f64 {
    pl.get("numbers")
        .and_then(Value::as_object)
        .map_or(0.0, |o| o.values().fold(0.0, |m, v| js::max(m, jv::as_num(Some(v)).unwrap_or(f64::NAN))))
}

/// `syncPartsList(pl, bom)`: give every part of the assembly a place and a number → true when something was added.
pub fn sync_parts_list(pl: &mut Value, bom: &[Value]) -> bool {
    let mut changed = false;
    let keys: Vec<String> = bom.iter().map(pid).chain(extra_keys(pl)).collect();
    for key in keys {
        let mut order = strs(pl.get("order"));
        if !order.contains(&key) {
            order.push(key.clone());
            set_strs(pl, "order", order);
            changed = true;
        }
        if pl.get("numbers").and_then(|n| n.get(&key)).is_none() {
            let m = max_number(pl) + 1.0;
            if !jv::is_obj_like(pl.get("numbers")) {
                jv::set(pl, "numbers", json!({}));
            }
            if let Some(n) = pl.get_mut("numbers") {
                jv::set(n, &key, jv::num(m));
            }
            changed = true;
        }
    }
    changed
}

/// `r.<k> || ''`.
fn or_blank(r: &Value, k: &str) -> Value {
    match r.get(k) {
        Some(v) if jv::truthy(Some(v)) => v.clone(),
        _ => json!(""),
    }
}

/// `partsRows(pl, bom, more)`: the rows as listed. `more` (MW.520): an add-on's rows (`listRows`), after the parts and numbered after them.
pub fn parts_rows(pl: &Value, bom: &[Value], more: &[Value]) -> Vec<Value> {
    let by: HashMap<String, &Value> = bom.iter().map(|r| (pid(r), r)).collect();
    let mut list = pl.clone();
    sync_parts_list(&mut list, bom);
    let fast = fastener_keys(bom);
    let mut rows: Vec<Value> = Vec::new();
    for key in keys_now(&list, bom) {
        let r = by.get(&key).copied();
        let own = list.get("edits").and_then(|e| e.get(&key)).filter(|o| jv::truthy(Some(o))).cloned().unwrap_or_else(|| json!({}));
        let mut row = Map::new();
        row.insert("key".into(), json!(key));
        row.insert("item".into(), list.get("numbers").and_then(|n| n.get(&key)).cloned().unwrap_or(Value::Null));
        let mut put = |k: &str, v: Option<Value>| {
            if let Some(v) = v {
                row.insert(k.into(), v);
            }
        };
        match r {
            Some(r) => {
                put("qty", Some(json!(js::string_of(r.get("qty")))));
                put("number", Some(or_blank(r, "number")));
                put("name", r.get("name").cloned());
                put("description", Some(or_blank(r, "description")));
                put("supplier", Some(or_blank(r, "supplier")));
                put("orderNo", Some(or_blank(r, "orderNo")));
                put("material", Some(or_blank(r, "material")));
                put("mass", Some(json!(mass_text(r.get("massEach")))));
            }
            None => {
                for k in ["qty", "number", "name", "description", "supplier", "orderNo", "material", "mass"] {
                    put(k, Some(json!("")));
                }
            }
        }
        for n in strs(list.get("props")) {
            let v = r
                .and_then(|r| r.get("props"))
                .and_then(|p| p.get(js::lower(&n)))
                .filter(|v| !v.is_null())
                .cloned()
                .unwrap_or_else(|| json!(""));
            put(&format!("p:{n}"), Some(v));
        }
        if let Some(o) = own.as_object() {
            for (k, v) in o {
                row.insert(k.clone(), v.clone());
            }
        }
        row.insert("hand".into(), json!(r.is_none()));
        row.insert("edited".into(), json!(own.as_object().map_or_else(Vec::new, |o| o.keys().cloned().collect())));
        row.insert("modelQty".into(), r.and_then(|r| r.get("qty")).cloned().unwrap_or(Value::Null));
        if fast.contains(&key) {
            row.insert("fastener".into(), json!(true));
        }
        rows.push(Value::Object(row));
    }
    let any_pipe = rows
        .iter()
        .any(|r| r.get("key").and_then(Value::as_str).and_then(|k| by.get(k)).is_some_and(|p| jv::is_str(p.get("kind"), "pipe")));
    if more.is_empty() && !any_pipe {
        return rows;
    }
    let last = max_number(&list);
    let mut out: Vec<Value> = Vec::new();
    for mut r in rows {
        let p = r.get("key").and_then(Value::as_str).and_then(|k| by.get(k)).copied();
        match p {
            Some(p) if jv::is_str(p.get("kind"), "pipe") => {
                jv::set(&mut r, "pipe", json!(true));
                jv::set(&mut r, "kind", json!(t("pipelist.kind", &[])));
                jv::set(&mut r, "length", p.get("lengthText").cloned().unwrap_or(Value::Null));
                jv::set(&mut r, "size", p.get("size").cloned().unwrap_or(Value::Null));
            }
            _ => {
                jv::set(&mut r, "kind", json!(t("mw520.kind.part", &[])));
                jv::set(&mut r, "length", json!(""));
                jv::set(&mut r, "size", json!(""));
            }
        }
        out.push(r);
    }
    for (i, r) in more.iter().enumerate() {
        // a field the add-on's row lacks is `undefined`: left out
        let mut o = json!({"key": r.get("key").cloned().unwrap_or(Value::Null), "item": last + i as f64 + 1.0, "harness": true});
        for (k, v) in [
            ("kind", r.get("kind")),
            ("qty", None),
            ("length", r.get("length")),
            ("size", None),
            ("number", None),
            ("name", r.get("name")),
            ("description", r.get("description")),
        ] {
            match k {
                "qty" => jv::set(&mut o, k, json!(js::string_of(r.get("qty")))),
                "size" | "number" => jv::set(&mut o, k, json!("")),
                _ => {
                    if let Some(v) = v {
                        jv::set(&mut o, k, v.clone());
                    }
                }
            }
        }
        for k in ["supplier", "orderNo", "material", "mass"] {
            jv::set(&mut o, k, json!(""));
        }
        jv::set(&mut o, "hand", json!(false));
        jv::set(&mut o, "edited", json!([]));
        jv::set(&mut o, "modelQty", Value::Null);
        out.push(o);
    }
    out
}

/// `movePart(pl, key, delta, bom)`.
pub fn move_part(pl: &mut Value, key: &str, delta: i64, bom: &[Value]) -> bool {
    sync_parts_list(pl, bom);
    let shown = keys_now(pl, bom);
    let Some(i) = shown.iter().position(|k| k == key) else { return false };
    let j = i64::try_from(i).unwrap_or(0) + delta;
    let Some(sj) = usize::try_from(j).ok().and_then(|j| shown.get(j)) else { return false };
    if jv::is_str(pl.get("fasteners"), "group") {
        let fast = fastener_keys(bom);
        if fast.contains(&shown[i]) != fast.contains(sj) {
            return false;
        }
    }
    let mut order = strs(pl.get("order"));
    let (Some(a), Some(b)) = (order.iter().position(|k| k == key), order.iter().position(|k| k == sj)) else { return false };
    order.swap(a, b);
    set_strs(pl, "order", order);
    true
}

/// `renumberParts(pl, bom)`: number the rows 1, 2, 3 … as they stand.
pub fn renumber_parts(pl: &mut Value, bom: &[Value]) {
    sync_parts_list(pl, bom);
    let shown = keys_now(pl, bom);
    let listed: HashSet<&String> = shown.iter().collect();
    let live: HashSet<String> = bom.iter().map(pid).collect();
    let mut order = shown.clone();
    order.extend(strs(pl.get("order")).into_iter().filter(|k| !listed.contains(k) && live.contains(k)));
    let numbers: Map<String, Value> = order.iter().enumerate().map(|(i, k)| (k.clone(), json!(i + 1))).collect();
    set_strs(pl, "order", order);
    jv::set(pl, "numbers", Value::Object(numbers));
}

/// `sortByNumber(pl, bom)`.
pub fn sort_by_number(pl: &mut Value, bom: &[Value]) {
    sync_parts_list(pl, bom);
    let num = |pl: &Value, k: &str| pl.get("numbers").and_then(|n| n.get(k)).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
    let mut order = strs(pl.get("order"));
    let snap = pl.clone();
    order.sort_by(|a, b| (num(&snap, a) - num(&snap, b)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    set_strs(pl, "order", order);
}

/// `setItemNumber(pl, key, n, bom)`: the row that had the number takes the old one.
pub fn set_item_number(pl: &mut Value, key: &str, n: f64, bom: &[Value]) -> Result<(), String> {
    sync_parts_list(pl, bom);
    if !js::is_integer(n) || n < 1.0 || n > 9999.0 || pl.get("numbers").and_then(|x| x.get(key)).is_none() {
        return Err(t("draw.pl.err.number", &[]));
    }
    let other = pl
        .get("numbers")
        .and_then(Value::as_object)
        .and_then(|o| o.iter().find(|(k, v)| *k != key && jv::as_num(Some(v)) == Some(n)).map(|(k, _)| k.clone()));
    let mine = pl.get("numbers").and_then(|x| x.get(key)).cloned().unwrap_or(Value::Null);
    if let Some(nums) = pl.get_mut("numbers") {
        if let Some(o) = other {
            jv::set(nums, &o, mine);
        }
        jv::set(nums, key, jv::num(n));
    }
    Ok(())
}

/// `words(v, n)`: `String(v ?? '').replace(/[\u0000-\u001f\u007f-\u009f]/g, '').slice(0, n)`.
pub fn words(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::string_of(Some(x)),
    };
    let s: String = s.chars().filter(|c| !(*c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(c))).collect();
    js::slice16(&s, n)
}

/// `setPartText(pl, key, field, value, bom)`: type over a cell of a row; `Some(Null)` goes back to what the model says.
pub fn set_part_text(pl: &mut Value, key: &str, field: &str, value: Option<&Value>, bom: &[Value]) {
    if !PL_FIELDS.contains(&field) {
        return;
    }
    let mut own = pl.get("edits").and_then(|e| e.get(key)).cloned().filter(|o| o.is_object()).unwrap_or_else(|| json!({}));
    let model: Option<Value> = match bom.iter().find(|x| pid(x) == key) {
        Some(r) => parts_rows(&new_parts_list(), std::slice::from_ref(r), &[]).first().and_then(|row| row.get(field).cloned()),
        None => Some(json!("")),
    };
    let typed = words(value, 120);
    if matches!(value, Some(Value::Null)) || model.as_ref().and_then(Value::as_str) == Some(typed.as_str()) {
        jv::del(&mut own, field);
    } else {
        jv::set(&mut own, field, json!(typed));
    }
    if !jv::is_obj_like(pl.get("edits")) {
        jv::set(pl, "edits", json!({}));
    }
    if let Some(e) = pl.get_mut("edits") {
        if own.as_object().is_some_and(|o| !o.is_empty()) {
            jv::set(e, key, own);
        } else {
            jv::del(e, key);
        }
    }
}

/// `addHandRow(pl, bom)` → the new row's key.
pub fn add_hand_row(pl: &mut Value, bom: &[Value]) -> Result<String, String> {
    if jv::arr(pl.get("extra")).len() >= MAX_EXTRA {
        return Err(t("draw.pl.err.rows", &[("n", F::N(MAX_EXTRA as f64))]));
    }
    let mut k = 1;
    let extra = extra_keys(pl);
    while pl.get("numbers").and_then(|n| n.get(format!("x{k}"))).is_some() || extra.contains(&format!("x{k}")) {
        k += 1;
    }
    let key = format!("x{k}");
    let mut ex = jv::arr(pl.get("extra")).to_vec();
    ex.push(json!({"key": key}));
    jv::set(pl, "extra", Value::Array(ex));
    sync_parts_list(pl, bom);
    Ok(key)
}
/// `removeHandRow(pl, key)`.
pub fn remove_hand_row(pl: &mut Value, key: &str) {
    let ex: Vec<Value> = jv::arr(pl.get("extra")).iter().filter(|x| !jv::is_str(x.get("key"), key)).cloned().collect();
    jv::set(pl, "extra", Value::Array(ex));
    set_strs(pl, "order", strs(pl.get("order")).into_iter().filter(|k| k != key).collect());
    for f in ["numbers", "edits"] {
        if let Some(o) = pl.get_mut(f) {
            jv::del(o, key);
        }
    }
}
/// `setColumn(pl, col, on)`.
pub fn set_column(pl: &mut Value, col: &str, on: bool) {
    let mut want: HashSet<String> = strs(pl.get("cols")).into_iter().collect();
    if on {
        want.insert(col.to_string());
    } else if col != "item" {
        want.remove(col);
    }
    set_strs(pl, "cols", PL_COLUMNS.iter().filter(|c| want.contains(**c)).map(|c| c.to_string()).collect());
}

/// `Object.entries(v)` of a value that is an object (an array gives its indices).
fn entries(v: Option<&Value>) -> Vec<(String, Value)> {
    match v {
        Some(Value::Object(o)) => o.iter().map(|(k, x)| (k.clone(), x.clone())).collect(),
        Some(Value::Array(a)) => a.iter().enumerate().map(|(i, x)| (i.to_string(), x.clone())).collect(),
        _ => Vec::new(),
    }
}
/// `readPartsList(raw)`: drawing.partsList of an untrusted file → a clean copy, or `None` when it is not one.
pub fn read_parts_list(raw: &Value) -> Option<Value> {
    let order_in = raw.get("order").and_then(Value::as_array);
    if !jv::truthy(Some(raw)) || !raw.is_object() || order_in.is_none_or(|o| o.len() > MAX_ROWS) {
        return None;
    }
    let mut out = new_parts_list();
    if let Some(cols) = raw.get("cols").and_then(Value::as_array) {
        let c: Vec<&str> = PL_COLUMNS.iter().copied().filter(|x| *x == "item" || cols.iter().any(|y| y.as_str() == Some(x))).collect();
        if c.len() > 1 {
            jv::set(&mut out, "cols", json!(c));
        }
    }
    let mut order: Vec<String> = Vec::new();
    for k in order_in.map_or(&[][..], Vec::as_slice) {
        if let Some(s) = k.as_str().filter(|s| good_key(s)) {
            if !order.iter().any(|o| o == s) {
                order.push(s.to_string());
            }
        }
    }
    set_strs(&mut out, "order", order);
    let mut used: Vec<f64> = Vec::new();
    let mut numbers = Map::new();
    for (k, v) in entries(raw.get("numbers")).into_iter().take(MAX_ROWS) {
        let n = jv::as_num(Some(&v)).unwrap_or(f64::NAN);
        if good_key(&k) && k != "__proto__" && js::is_integer(n) && (1.0..=9999.0).contains(&n) && !used.contains(&n) {
            numbers.insert(k, v);
            used.push(n);
        }
    }
    jv::set(&mut out, "numbers", Value::Object(numbers));
    let mut edits = Map::new();
    for (k, e) in entries(raw.get("edits")).into_iter().take(MAX_ROWS) {
        if !good_key(&k) || k == "__proto__" || !(e.is_object() || e.is_array()) {
            continue;
        }
        let mut own = Map::new();
        for f in PL_FIELDS {
            if let Some(s) = e.get(f).and_then(Value::as_str) {
                own.insert(f.to_string(), json!(words(Some(&json!(s)), 120)));
            }
        }
        if !own.is_empty() {
            edits.insert(k, Value::Object(own));
        }
    }
    jv::set(&mut out, "edits", Value::Object(edits));
    let mut extra: Vec<Value> = Vec::new();
    for x in jv::arr(raw.get("extra")).iter().take(MAX_EXTRA) {
        if let Some(k) = x.get("key").and_then(Value::as_str).filter(|k| tagged(k, 'x', 4)) {
            if !extra.iter().any(|y| jv::is_str(y.get("key"), k)) {
                extra.push(json!({"key": k}));
            }
        }
    }
    jv::set(&mut out, "extra", Value::Array(extra));
    if let Some(s) = raw.get("sheet").and_then(Value::as_str).filter(|s| tagged(s, 's', 5)) {
        jv::set(&mut out, "sheet", json!(s));
    }
    if let Some(a) = raw.get("at").and_then(Value::as_array).filter(|a| {
        a.len() == 2
            && a.iter().all(|v| jv::as_num(Some(v)).is_some_and(|n| n.is_finite() && n.abs() <= 5000.0))
            && a.iter().all(Value::is_number)
    }) {
        jv::set(&mut out, "at", Value::Array(a.clone()));
    }
    if jv::truthy(raw.get("hidden")) {
        jv::set(&mut out, "hidden", json!(true));
    }
    for f in ["group", "omit"] {
        if jv::is_str(raw.get("fasteners"), f) {
            jv::set(&mut out, "fasteners", json!(f));
        }
    }
    for n in jv::arr(raw.get("props")).iter().take(MAX_PROP_COLS) {
        if n.is_string() {
            let w = words(Some(n), 40);
            let w = js::trim(&w);
            if !w.is_empty() {
                set_prop_column(&mut out, w, true);
            }
        }
    }
    Some(out)
}
