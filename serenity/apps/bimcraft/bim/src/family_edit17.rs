//! family-edit.js 0.17.0, the editor moves of the 0.17 families: size tables and the lookups that read them (`setLookup`,
//! `makeParams`, `putTable`, `renameTable`, `removeTable`, `renameColumn`, `addColumn`, `removeColumn`, `setColumnKind`, `setCell`,
//! `addRow`, `removeRow`, `freeTableName`, `pinKeys`, `lookupFields`, `formulaReads`), shared parameters (`addSharedParam`), thin forms
//! (`setThin`), the points a family is placed by (`padPoints`, `addPointSolid`, `addFamPoint`, `setFamPoint`, `renumberPoints`,
//! `pointUsed`, `removeFamPoint`, `moveFamPoint`) and the sections of a loft (`editSections`, `addSection`, `removeSection`,
//! `setSectionAt`).
//!
//! Each takes a recipe ([`Family`]), works on a copy of its JSON as the JavaScript works on a copy of the recipe, and reads the result back
//! through `read_family` (`checked`): a refusal is the first `{ key, fill }`, with `fam` `None` (an unreadable recipe is not a `Family`). The
//! family a success holds is that read-back, with the recipe's `sizes` kept.

use serde_json::{Map, Value as J, json};

use crate::expr17 as expr;
use crate::family_edit::{EditResult, names as names16};
use crate::family_loft::{MAX_PATH, MAX_SECTIONS, MIN_SECTIONS};
use crate::family_model::{self as fm, FamErr, Family, is_word_kind, read_family};
use crate::family_points as fpts;
use crate::family_tables::{self as ft, TABLE_COL, TABLE_COLS, TABLE_KEYS, TABLE_NAME, TABLE_ROWS, TABLE_TABLES};
use crate::js;

/// `names(fam)` of 0.17: the parameters, the wall's context names, and the family's points (`p1.x` …, `dist_1_2` …).
pub fn names(fam: &Family) -> Vec<String> {
    let mut out = names16(fam);
    out.extend(fpts::point_names(fam.points.as_ref().map_or(0, Vec::len)));
    out
}

fn jstr(s: &str) -> J {
    J::String(s.to_string())
}
fn mk_err(key: &str, kv: &[(&str, J)]) -> FamErr {
    let mut m = Map::new();
    for (k, v) in kv {
        m.insert((*k).into(), v.clone());
    }
    FamErr { key: key.into(), fill: J::Object(m) }
}
fn err(key: &str, kv: &[(&str, J)]) -> EditResult {
    EditResult { ok: false, error: Some(mk_err(key, kv)), ..EditResult::default() }
}
fn done(f: Family) -> EditResult {
    EditResult { ok: true, fam: Some(f), ..EditResult::default() }
}

/// `checked(f)`: the copy, read back by the untrusted reader (so the editor never keeps a recipe the model would refuse).
fn checked(f: &J) -> EditResult {
    let mut probe = f.clone();
    if let Some(m) = probe.as_object_mut() {
        m.remove("sizes");
    }
    let r = read_family(&probe);
    if !r.ok {
        return EditResult {
            ok: false,
            fam: None,
            error: Some(r.errors.into_iter().next().unwrap_or_else(|| mk_err("fam.err.notfamily", &[]))),
            ..EditResult::default()
        };
    }
    // `done(f)` hands back the edited copy itself: the version it held stays (the reader would stamp the one its content needs)
    let mut fam = r.family.unwrap_or_default();
    if let Some(v) = f.get("version").and_then(J::as_i64) {
        fam.version = v;
    }
    done(fam)
}
/// `{ ...checked(f), id }`
fn checked_id(f: &J, id: &str) -> EditResult {
    let mut r = checked(f);
    r.id = Some(id.to_string());
    r
}

fn list<'a>(f: &'a J, k: &str) -> &'a [J] {
    match f.get(k) {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}
fn sv(v: Option<&J>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(x) => cc_cad::js::to_js_string(x),
    }
}
fn s_of(v: Option<&J>) -> &str {
    v.and_then(J::as_str).unwrap_or("")
}
/// `s.replace(/\s+/g, ' ').trim()`
fn collapse(s: &str) -> String {
    let mut out = String::new();
    let mut pending = false;
    for c in s.chars() {
        if cc_cad::js::is_ws(c) {
            pending = !out.is_empty();
        } else {
            if pending {
                out.push(' ');
                pending = false;
            }
            out.push(c);
        }
    }
    out
}

// ======================================================================================================== where a formula may read a table
/// One place a `lookup()` may stand: where it is listed, and the path to the text.
pub struct LookupField {
    pub where_: String,
    pub path: Vec<Seg>,
    pub src: String,
}
/// A step of a path into the recipe.
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Key(String),
    Idx(usize),
}
fn at_mut<'a>(f: &'a mut J, path: &[Seg]) -> Option<&'a mut J> {
    let mut cur = f;
    for s in path {
        cur = match s {
            Seg::Key(k) => cur.get_mut(k.as_str())?,
            Seg::Idx(i) => cur.get_mut(*i)?,
        };
    }
    Some(cur)
}
/// Put text where `lookupFields` found it.
pub fn set_field(f: &mut J, path: &[Seg], v: &str) {
    if let Some(slot) = at_mut(f, path) {
        *slot = jstr(v);
    }
}

/// `lookupFields(fam)`: every field that may read a table with `lookup()`: parameter formulas, hotspots, nested parts.
pub fn lookup_fields(fam: &J) -> Vec<LookupField> {
    let mut out: Vec<LookupField> = Vec::new();
    let mut add = |where_: String, path: Vec<Seg>, v: Option<&J>| {
        if let Some(J::String(s)) = v
            && expr::has_lookup(s)
        {
            out.push(LookupField { where_, path, src: s.clone() });
        }
    };
    let k = |s: &str| Seg::Key(s.to_string());
    for (i, p) in list(fam, "params").iter().enumerate() {
        add(s_of(p.get("key")).to_string(), vec![k("params"), Seg::Idx(i), k("formula")], p.get("formula"));
    }
    for (i, h) in list(fam, "hotspots").iter().enumerate() {
        for lk in ["at", "to"] {
            if let Some(J::Array(a)) = h.get(lk) {
                for (j, v) in a.iter().enumerate() {
                    add(format!("hotspot {}", s_of(h.get("id"))), vec![k("hotspots"), Seg::Idx(i), k(lk), Seg::Idx(j)], Some(v));
                }
            }
        }
    }
    for (i, p) in list(fam, "parts").iter().enumerate() {
        let w = format!("part {}", s_of(p.get("id")));
        if let Some(J::Array(a)) = p.get("at") {
            for (j, v) in a.iter().enumerate() {
                add(w.clone(), vec![k("parts"), Seg::Idx(i), k("at"), Seg::Idx(j)], Some(v));
            }
        }
        add(w.clone(), vec![k("parts"), Seg::Idx(i), k("rot")], p.get("rot"));
        add(w.clone(), vec![k("parts"), Seg::Idx(i), k("visible")], p.get("visible"));
        if let Some(J::Object(vs)) = p.get("values") {
            for (key, v) in vs {
                add(w.clone(), vec![k("parts"), Seg::Idx(i), k("values"), k(key)], Some(v));
            }
        }
    }
    out
}

/// `formulaReads(fam, table)`: the fields whose `lookup()` names this table: `(where, column)`.
pub fn formula_reads(fam: &J, table: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for f in lookup_fields(fam) {
        if let Ok(p) = expr::parse_with(&f.src, None, &expr::Opts::lookup(Vec::new())) {
            for n in expr::lookups_in(&p.ast) {
                if let expr::Ast::Lookup { table: t, column: c, .. } = n
                    && let (expr::Ast::Str { v: tv, .. }, expr::Ast::Str { v: cv, .. }) = (&**t, &**c)
                    && ft::same(tv, table)
                {
                    out.push((f.where_.clone(), cv.clone()));
                }
            }
        }
    }
    out
}

/// `pinKeys(f)`: each table remembers the columns its parameter lookups pick a row by, so a formula's keys keep their meaning when they go.
pub fn pin_keys(f: &mut J) {
    let params: Vec<J> = list(f, "params").to_vec();
    let Some(J::Array(tables)) = f.get_mut("tables") else { return };
    for t in tables.iter_mut() {
        let tname = s_of(t.get("name")).to_string();
        let mut best: Vec<String> = Vec::new();
        for p in &params {
            if let Some(l) = p.get("lookup")
                && s_of(l.get("table")) == tname
                && let Some(J::Array(ks)) = l.get("keys")
                && ks.len() > best.len()
            {
                best = ks.iter().map(|k| s_of(k.get("col")).to_string()).collect();
            }
        }
        if !best.is_empty()
            && let Some(o) = t.as_object_mut()
        {
            o.insert("keys".into(), json!(best));
        }
    }
}

/// `tableKeys(fam, table)` on a recipe's JSON table.
fn table_keys_j(f: &J, t: &J) -> Option<Vec<String>> {
    let tname = s_of(t.get("name"));
    let mut best: Option<Vec<String>> = None;
    for p in list(f, "params") {
        if let Some(l) = p.get("lookup")
            && ft::same(s_of(l.get("table")), tname)
            && let Some(J::Array(ks)) = l.get("keys")
            && ks.len() > best.as_ref().map_or(0, Vec::len)
        {
            best = Some(ks.iter().map(|k| s_of(k.get("col")).to_string()).collect());
        }
    }
    let best = best.or_else(|| match t.get("keys") {
        Some(J::Array(a)) => Some(a.iter().map(|x| s_of(Some(x)).to_string()).collect()),
        _ => None,
    });
    best.filter(|b| b.iter().all(|k| find_col(t, k) >= 0))
}
fn find_col(t: &J, key: &str) -> i64 {
    list(t, "columns").iter().position(|c| ft::same(s_of(c.get("key")), key)).map_or(-1, |i| i64::try_from(i).unwrap_or(-1))
}
fn find_tab<'a>(f: &'a J, name: &str) -> Option<&'a J> {
    list(f, "tables").iter().find(|t| ft::same(s_of(t.get("name")), name))
}
fn find_tab_idx(f: &J, name: &str) -> Option<usize> {
    list(f, "tables").iter().position(|t| ft::same(s_of(t.get("name")), name))
}

// ======================================================================================================== parameters
/// `keyProblem(fam, key)` on the recipe's names.
fn key_problem(f: &J, key: &str) -> bool {
    !expr::name_ok(key)
        || expr::reserved(key)
        || fm::CONTEXT_NAMES.contains(&key)
        || list(f, "params").iter().any(|p| s_of(p.get("key")) == key)
        || list(f, "planes").iter().any(|p| s_of(p.get("name")) == key)
}
fn normalize_key(header: &str) -> String {
    // header.normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^A-Za-z0-9_]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 36)
    let mut out = String::new();
    let mut gap = false;
    for c in header.chars() {
        let base = strip_accent(c);
        for b in base.chars() {
            if b.is_ascii_alphanumeric() || b == '_' {
                if gap {
                    out.push('_');
                    gap = false;
                }
                out.push(b);
            } else if !('\u{300}'..='\u{36f}').contains(&b) {
                gap = true;
            }
        }
    }
    if gap {
        out.push('_');
    }
    let t = out.trim_matches('_');
    js::slice16(t, 36)
}
/// The letter an accented one decomposes to (the Latin-1 and Latin Extended-A letters; others have no decomposition here).
fn strip_accent(c: char) -> String {
    let m = match c {
        'À'..='Å' => "A",
        'Ç' => "C",
        'È'..='Ë' => "E",
        'Ì'..='Ï' => "I",
        'Ñ' => "N",
        'Ò'..='Ö' => "O",
        'Ù'..='Ü' => "U",
        'Ý' => "Y",
        'à'..='å' => "a",
        'ç' => "c",
        'è'..='ë' => "e",
        'ì'..='ï' => "i",
        'ñ' => "n",
        'ò'..='ö' => "o",
        'ù'..='ü' => "u",
        'ý' | 'ÿ' => "y",
        _ => return c.to_string(),
    };
    m.to_string()
}

/// `addSharedParam(fam, field)`: a parameter from the shared parameters: the family takes its name (as the label, and as the key where the
/// letters allow it), kind and id. The same id twice is refused. `field` is `{ name, kind, shared }`.
pub fn add_shared_param(fam: &Family, field: &J) -> EditResult {
    let name = s_of(field.get("name")).to_string();
    let guid = s_of(field.get("shared").and_then(|s| s.get("guid"))).to_string();
    if fam.params.iter().any(|p| {
        p.shared.as_ref().is_some_and(|s| s_of(s.get("guid")) == guid)
            || p.label.clone().unwrap_or_else(|| p.key.clone()).to_lowercase() == name.to_lowercase()
    }) {
        return err("fam.err.param", &[("name", jstr(&js::slice16(&name, 40)))]);
    }
    let mut base = normalize_key(&name);
    if !base.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') {
        base = format!("P_{base}");
    }
    let f0 = fam.to_json();
    let mut key = base.clone();
    let mut i = 2;
    while key_problem(&f0, &key) {
        key = format!("{base}{i}");
        i += 1;
        if i > 100_000 {
            break;
        }
    }
    let kind = s_of(field.get("kind")).to_string();
    let value = if kind == "length" {
        json!(100)
    } else if kind == "yesno" {
        json!(1)
    } else if kind == "integer" {
        json!(0)
    } else if is_word_kind(&kind) {
        jstr("")
    } else {
        json!(0)
    };
    let r = crate::family_edit::add_param(fam, &json!({ "key": key, "kind": kind, "value": value, "label": name }));
    if !r.ok {
        return r;
    }
    // the JavaScript sets the field's `shared` as given on the new last parameter, and answers without reading the recipe back
    let mut r = r;
    if let Some(f) = r.fam.as_mut()
        && let Some(p) = f.params.last_mut()
        && let Some(sh) = field.get("shared")
        && let Some(o) = sh.as_object()
    {
        p.shared = Some(J::Object(o.clone()));
    }
    r
}

/// `setLookup(fam, key, look)`: drive a parameter from a row of a table (`None`: typed again). It takes the formula's place.
pub fn set_lookup(fam: &Family, key: &str, look: Option<&J>) -> EditResult {
    let mut f = fam.to_json();
    let Some(pi) = list(&f, "params").iter().position(|p| s_of(p.get("key")) == key) else {
        return err("fam.err.noparam", &[("name", jstr(key))]);
    };
    let Some(look) = look.filter(|l| cc_cad::js::truthy(Some(l))) else {
        pin_keys(&mut f);
        if let Some(o) = f.get_mut("params").and_then(|p| p.get_mut(pi)).and_then(J::as_object_mut) {
            o.remove("lookup");
        }
        return checked(&f);
    };
    if fam.host == "wall" && (key == "Width" || key == "Height") {
        return err("fam.err.needs", &[("name", jstr(key))]);
    }
    if !ft::MATCHES.contains(&s_of(look.get("match"))) {
        return err("fam.err.lookup.bad", &[("name", jstr(key))]);
    }
    pin_keys(&mut f);
    if let Some(o) = f.get_mut("params").and_then(|p| p.get_mut(pi)).and_then(J::as_object_mut) {
        o.insert("lookup".into(), look.clone());
        o.remove("formula");
        o.remove("instance");
    }
    let r = checked(&f);
    if let Some(fam2) = &r.fam {
        let ctx = fm::EvalCtx { wall_thickness: Some(140.0), ..fm::EvalCtx::default() };
        if let Err(e) = fm::evaluate_family(fam2, Some(&Map::new()), &ctx)
            && e.key == "fam.err.cycle"
        {
            return EditResult { ok: false, error: Some(e), ..EditResult::default() };
        }
    }
    r
}

// ======================================================================================================== size tables
/// `tableName(fam, name, except)`: a table name as it may be kept, or `None`.
fn table_name(f: &J, name: &J, except: Option<&str>) -> Option<String> {
    let n = js::slice16(&collapse(&if matches!(name, J::Null) { String::new() } else { cc_cad::js::to_js_string(name) }), TABLE_NAME);
    let taken =
        list(f, "tables").iter().any(|t| Some(s_of(t.get("name"))) != except && s_of(t.get("name")).to_lowercase() == n.to_lowercase());
    if n.is_empty() || taken { None } else { Some(n) }
}
/// `freeTableName(fam, base)`: "Pipe", "Pipe 2", …
pub fn free_table_name(fam: &Family, base: &str) -> String {
    let f = fam.to_json();
    for i in 1..100_000 {
        let n = if i == 1 { base.to_string() } else { format!("{base} {i}") };
        if table_name(&f, &jstr(&n), None).is_some() {
            return n;
        }
    }
    base.to_string()
}
/// `keyFor(fam, header)`: a column header as a parameter name the expression language takes, not yet in use.
fn key_for(f: &J, header: &str) -> String {
    let mut base = normalize_key(header);
    if !base.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') {
        base = format!("P_{base}");
    }
    let trimmed = base.trim_end_matches('_').to_string();
    base = if trimmed.is_empty() { "P".into() } else { trimmed };
    let mut key = base.clone();
    let mut i = 2;
    while key_problem(f, &key) && i < 100_000 {
        key = format!("{base}{i}");
        i += 1;
    }
    key
}

/// What `makeParams` made: a parameter per column, and the columns that did not fit.
#[derive(Clone, Debug, Default)]
pub struct MadeParams {
    pub result: EditResult,
    /// `(column, key)`
    pub made: Vec<(String, String)>,
    /// `(column, why)`: why is `full`
    pub left: Vec<(String, String)>,
}

/// `makeParams(fam, table, keys)`: a parameter for every column of a table that no parameter reads or keys yet: the `keys` columns (which
/// pick the row) as typed parameters with the first row's value, every other column read From a table by them, match Exact. A second
/// run adds nothing.
pub fn make_params(fam: &Family, table_name_: &str, keys: Option<&[String]>) -> MadeParams {
    let bad = |r: EditResult| MadeParams { result: r, ..MadeParams::default() };
    let f0 = fam.to_json();
    let Some(src) = find_tab(&f0, table_name_) else { return bad(err("fam.err.table.none", &[("name", jstr(table_name_))])) };
    if list(src, "rows").is_empty() {
        return bad(err("fam.err.table.norows", &[("name", jstr(s_of(src.get("name"))))]));
    }
    let want: Vec<String> = match keys {
        Some(k) if !k.is_empty() => k.to_vec(),
        _ => vec![s_of(list(src, "columns").first().and_then(|c| c.get("key"))).to_string()],
    };
    let mut picks: Vec<usize> = Vec::new();
    for k in &want {
        let i = find_col(src, k);
        if let Ok(i) = usize::try_from(i)
            && !picks.contains(&i)
        {
            picks.push(i);
        }
    }
    if picks.is_empty() || picks.len() > TABLE_KEYS {
        return bad(err("fam.err.table.keys", &[("n", js::ju(TABLE_KEYS))]));
    }
    let tname = s_of(src.get("name")).to_string();
    let mut f = f0.clone();
    let columns: Vec<J> = list(src, "columns").to_vec();
    let first_row: Vec<J> = list(src, "rows").first().and_then(|r| r.as_array().cloned()).unwrap_or_default();
    let mut made: Vec<(String, String)> = Vec::new();
    let mut left: Vec<(String, String)> = Vec::new();
    let mut keyed: Vec<(String, String)> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    for p in list(&f, "params") {
        if let Some(l) = p.get("lookup")
            && ft::same(s_of(l.get("table")), &tname)
        {
            taken.push(s_of(l.get("read")).to_lowercase());
            for k in list(l, "keys") {
                taken.push(s_of(k.get("col")).to_lowercase());
            }
        }
    }
    let value_of = |col: &J, i: usize| -> J {
        let cell = first_row.get(i).cloned().unwrap_or(J::Null);
        if s_of(col.get("kind")) == "words" {
            match cell {
                J::Null => jstr(""),
                other => jstr(&cc_cad::js::to_js_string(&other)),
            }
        } else {
            match cell {
                J::Null => json!(0),
                other => js::jn(cc_cad::js::to_number(&other)),
            }
        }
    };
    // adds a parameter for a column; None when the family is full
    let add = |f: &mut J, made: &mut Vec<(String, String)>, left: &mut Vec<(String, String)>, col: &J, i: usize| -> Option<usize> {
        let ckey = s_of(col.get("key")).to_string();
        if list(f, "params").len() >= fm::LIMIT_PARAMS {
            left.push((ckey, "full".into()));
            return None;
        }
        let key = key_for(f, &ckey);
        let kind = if s_of(col.get("kind")) == "words" { "text".to_string() } else { s_of(col.get("kind")).to_string() };
        let mut q = Map::new();
        q.insert("key".into(), jstr(&key));
        q.insert("kind".into(), jstr(&kind));
        q.insert("value".into(), fm::clean_value(&kind, Some(&value_of(col, i))).to_json());
        if key != ckey {
            q.insert("label".into(), jstr(&ckey));
        }
        let params = f.get_mut("params").and_then(J::as_array_mut)?;
        params.push(J::Object(q));
        made.push((ckey, key));
        Some(params.len().saturating_sub(1))
    };
    for &i in &picks {
        let Some(col) = columns.get(i) else { continue };
        let ckey = s_of(col.get("key")).to_string();
        let is_words = s_of(col.get("kind")) == "words";
        // a typed parameter of this name that fits picks the row as it is
        let have = list(&f, "params").iter().position(|p| {
            p.get("formula").is_none()
                && p.get("lookup").is_none()
                && (ft::same(s_of(p.get("key")), &ckey) || ft::same(s_of(p.get("label")), &ckey))
                && is_word_kind(s_of(p.get("kind"))) == is_words
        });
        let qi = have.or_else(|| add(&mut f, &mut made, &mut left, col, i));
        let Some(qi) = qi else { return bad(err("fam.err.toomany", &[("what", jstr("params")), ("n", js::ju(fm::LIMIT_PARAMS))])) };
        keyed.push((ckey, s_of(list(&f, "params").get(qi).and_then(|p| p.get("key"))).to_string()));
    }
    let key_json: Vec<J> = keyed.iter().map(|(c, p)| json!({ "col": c, "param": p })).collect();
    for (i, col) in columns.iter().enumerate() {
        if picks.contains(&i) || taken.contains(&s_of(col.get("key")).to_lowercase()) {
            continue;
        }
        if let Some(qi) = add(&mut f, &mut made, &mut left, col, i)
            && let Some(q) = f.get_mut("params").and_then(|p| p.get_mut(qi)).and_then(J::as_object_mut)
        {
            q.insert("lookup".into(), json!({ "table": tname, "read": s_of(col.get("key")), "keys": key_json, "match": "exact" }));
        }
    }
    if !made.is_empty()
        && let Some(i) = find_tab_idx(&f, &tname)
        && let Some(t) = f.get_mut("tables").and_then(|t| t.get_mut(i)).and_then(J::as_object_mut)
    {
        t.insert("keys".into(), json!(keyed.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>()));
    }
    let r = checked(&f);
    if r.ok { MadeParams { result: r, made, left } } else { bad(r) }
}

/// `putTable(fam, table, replace)`: a table put into the family: a new one, or in place of the one called `replace` (its lookups must still
/// find their columns).
pub fn put_table(fam: &Family, table: &J, replace: Option<&str>) -> EditResult {
    let mut f = fam.to_json();
    if f.get("tables").is_none()
        && let Some(o) = f.as_object_mut()
    {
        // the JavaScript makes the list at once: a recipe that holds none gets one (and loses it again when nothing is put in it)
        o.insert("tables".into(), J::Array(Vec::new()));
    }
    let i = replace.and_then(|r| list(&f, "tables").iter().position(|t| s_of(t.get("name")) == r));
    if i.is_none() && list(&f, "tables").len() >= TABLE_TABLES {
        return err("fam.err.toomany", &[("what", jstr("tables")), ("n", js::ju(TABLE_TABLES))]);
    }
    let Some(name) = table_name(&f, table.get("name").unwrap_or(&J::Null), replace) else {
        let raw =
            table.get("name").map_or(String::new(), |n| if matches!(n, J::Null) { String::new() } else { cc_cad::js::to_js_string(n) });
        return err("fam.err.table.name", &[("name", jstr(&js::slice16(&raw, 40)))]);
    };
    if list(table, "rows").len() > TABLE_ROWS {
        return err("fam.err.table.rows", &[("n", js::ju(TABLE_ROWS))]);
    }
    if list(table, "columns").len() > TABLE_COLS {
        return err("fam.err.table.cols", &[("n", js::ju(TABLE_COLS))]);
    }
    let mut new_table = table.as_object().cloned().unwrap_or_default();
    new_table.insert("name".into(), jstr(&name));
    if let Some(i) = i {
        let replace = replace.unwrap_or_default();
        let params: Vec<J> = list(&f, "params").to_vec();
        for (pi, p) in params.iter().enumerate() {
            let Some(l) = p.get("lookup") else { continue };
            if s_of(l.get("table")) != replace {
                continue;
            }
            let mut cols = vec![s_of(l.get("read")).to_string()];
            cols.extend(list(l, "keys").iter().map(|k| s_of(k.get("col")).to_string()));
            if let Some(lost) = cols.iter().find(|c| find_col(table, c) < 0) {
                return err("fam.err.table.colused", &[("column", jstr(lost)), ("name", p.get("key").cloned().unwrap_or(J::Null))]);
            }
            if let Some(o) = f.get_mut("params").and_then(|p| p.get_mut(pi)).and_then(|p| p.get_mut("lookup")).and_then(J::as_object_mut) {
                o.insert("table".into(), jstr(&name));
            }
        }
        let was = list(&f, "tables").get(i).cloned().unwrap_or(J::Null);
        let reads = formula_reads(&f, replace);
        let gone = reads.iter().find(|(_, c)| find_col(table, c) < 0).map(|(w, c)| (c.clone(), w.clone())).or_else(|| {
            if reads.is_empty() {
                return None;
            }
            table_keys_j(&f, &was).unwrap_or_default().into_iter().find(|c| find_col(table, c) < 0).map(|c| (c, reads[0].0.clone()))
        });
        if let Some((column, where_)) = gone {
            return err("fam.err.table.colused", &[("column", jstr(&column)), ("name", jstr(&where_))]);
        }
        if name != replace {
            for x in lookup_fields(&f) {
                let next = expr::rename_in_lookups(&x.src, replace, None, &name);
                set_field(&mut f, &x.path, &next);
            }
        }
        // a paste keeps what picks a row
        let mut merged = Map::new();
        if let Some(k) = was.get("keys") {
            merged.insert("keys".into(), k.clone());
        }
        for (k, v) in new_table {
            merged.insert(k, v);
        }
        if let Some(slot) = f.get_mut("tables").and_then(|t| t.get_mut(i)) {
            *slot = J::Object(merged);
        }
    } else if let Some(J::Array(ts)) = f.get_mut("tables") {
        ts.push(J::Object(new_table));
    }
    checked(&f)
}
/// `renameTable(fam, from, to)`
pub fn rename_table(fam: &Family, from: &str, to: &str) -> EditResult {
    let f = fam.to_json();
    let Some(t) = find_tab(&f, from) else { return err("fam.err.table.none", &[("name", jstr(from))]) };
    let mut t2 = t.clone();
    if let Some(o) = t2.as_object_mut() {
        o.insert("name".into(), jstr(to));
    }
    put_table(fam, &t2, Some(s_of(t.get("name"))))
}
/// `removeTable(fam, name)`
pub fn remove_table(fam: &Family, name: &str) -> EditResult {
    let f = fam.to_json();
    let mut used: Vec<String> = Vec::new();
    for p in fam.params.iter().filter(|p| p.lookup.as_ref().is_some_and(|l| s_of(l.get("table")) == name)) {
        if !used.contains(&p.key) {
            used.push(p.key.clone());
        }
    }
    for (w, _) in formula_reads(&f, name) {
        if !used.contains(&w) {
            used.push(w);
        }
    }
    if !used.is_empty() {
        let where_: Vec<String> = used.into_iter().take(3).collect();
        return err("fam.err.table.used", &[("name", jstr(name)), ("where", jstr(&where_.join(", ")))]);
    }
    let mut f = f;
    if let Some(J::Array(ts)) = f.get_mut("tables") {
        ts.retain(|t| s_of(t.get("name")) != name);
        if ts.is_empty()
            && let Some(o) = f.as_object_mut()
        {
            o.remove("tables");
        }
    }
    checked(&f)
}
/// `renameColumn(fam, table, from, to)`
pub fn rename_column(fam: &Family, table: &str, from: &str, to: &J) -> EditResult {
    let mut f = fam.to_json();
    let Some(ti) = find_tab_idx(&f, table) else { return err("fam.err.table.nocolumn", &[("column", jstr(from))]) };
    let t = list(&f, "tables").get(ti).cloned().unwrap_or(J::Null);
    let i = find_col(&t, from);
    let Ok(i) = usize::try_from(i) else { return err("fam.err.table.nocolumn", &[("column", jstr(from))]) };
    let raw = if matches!(to, J::Null) { String::new() } else { cc_cad::js::to_js_string(to) };
    let key = js::slice16(&collapse(&raw), TABLE_COL);
    let dup = list(&t, "columns").iter().enumerate().any(|(j, c)| j != i && s_of(c.get("key")).to_lowercase() == key.to_lowercase());
    if key.is_empty() || dup {
        return err("fam.err.table.header", &[("column", jstr(&key))]);
    }
    let was = s_of(list(&t, "columns").get(i).and_then(|c| c.get("key"))).to_string();
    let tname = s_of(t.get("name")).to_string();
    if let Some(tt) = f.get_mut("tables").and_then(|x| x.get_mut(ti)).and_then(J::as_object_mut) {
        if let Some(c) = tt.get_mut("columns").and_then(|c| c.get_mut(i)).and_then(J::as_object_mut) {
            c.insert("key".into(), jstr(&key));
        }
        if let Some(J::Array(ks)) = tt.get_mut("keys") {
            for k in ks.iter_mut() {
                if s_of(Some(k)) == was {
                    *k = jstr(&key);
                }
            }
        }
    }
    for x in lookup_fields(&f) {
        let next = expr::rename_in_lookups(&x.src, &tname, Some(&was), &key);
        set_field(&mut f, &x.path, &next);
    }
    if let Some(J::Array(ps)) = f.get_mut("params") {
        for p in ps.iter_mut() {
            let Some(l) = p.get_mut("lookup").and_then(J::as_object_mut) else { continue };
            if s_of(l.get("table")) != tname {
                continue;
            }
            if s_of(l.get("read")) == was {
                l.insert("read".into(), jstr(&key));
            }
            if let Some(J::Array(ks)) = l.get_mut("keys") {
                for k in ks.iter_mut() {
                    if s_of(k.get("col")) == was
                        && let Some(o) = k.as_object_mut()
                    {
                        o.insert("col".into(), jstr(&key));
                    }
                }
            }
        }
    }
    checked(&f)
}
/// `addColumn(fam, table, key, kind)`
pub fn add_column(fam: &Family, table: &str, key: &str, kind: &str) -> EditResult {
    let f = fam.to_json();
    let Some(t) = find_tab(&f, table) else { return err("fam.err.table.none", &[("name", jstr(table))]) };
    let mut k = key.to_string();
    let mut i = 2;
    while find_col(t, &k) >= 0 && i < 100_000 {
        k = format!("{key}{i}");
        i += 1;
    }
    let mut t2 = t.as_object().cloned().unwrap_or_default();
    let mut cols: Vec<J> = list(t, "columns").to_vec();
    cols.push(json!({ "key": k, "kind": kind }));
    t2.insert("columns".into(), J::Array(cols));
    let blank = if kind == "words" { jstr("") } else { J::Null };
    let rows: Vec<J> = list(t, "rows")
        .iter()
        .map(|r| {
            let mut r2 = r.as_array().cloned().unwrap_or_default();
            r2.push(blank.clone());
            J::Array(r2)
        })
        .collect();
    t2.insert("rows".into(), J::Array(rows));
    put_table(fam, &J::Object(t2), Some(s_of(t.get("name"))))
}
/// `removeColumn(fam, table, key)`: a column a formula names, or picks its row by, stays.
pub fn remove_column(fam: &Family, table: &str, key: &str) -> EditResult {
    let f = fam.to_json();
    let t = find_tab(&f, table);
    let i = t.map_or(-1, |t| find_col(t, key));
    let (Some(t), Ok(iu)) = (t, usize::try_from(i)) else { return err("fam.err.table.nocolumn", &[("column", jstr(key))]) };
    if list(t, "columns").len() < 2 {
        return err("fam.err.table.nocolumn", &[("column", jstr(key))]);
    }
    let used = formula_reads(&f, s_of(t.get("name")));
    let pick = !used.is_empty() && table_keys_j(&f, t).unwrap_or_default().iter().any(|c| ft::same(c, key));
    let by = used.iter().find(|(_, c)| ft::same(c, key)).cloned().or_else(|| if pick { used.first().cloned() } else { None });
    if let Some((where_, _)) = by {
        let col = s_of(list(t, "columns").get(iu).and_then(|c| c.get("key"))).to_string();
        return err("fam.err.table.colused", &[("column", jstr(&col)), ("name", jstr(&where_))]);
    }
    let mut t2 = t.as_object().cloned().unwrap_or_default();
    t2.insert(
        "columns".into(),
        J::Array(list(t, "columns").iter().enumerate().filter(|(j, _)| *j != iu).map(|(_, c)| c.clone()).collect()),
    );
    t2.insert(
        "rows".into(),
        J::Array(
            list(t, "rows")
                .iter()
                .map(|r| {
                    J::Array(
                        r.as_array()
                            .map(|a| a.iter().enumerate().filter(|(j, _)| *j != iu).map(|(_, v)| v.clone()).collect())
                            .unwrap_or_default(),
                    )
                })
                .collect(),
        ),
    );
    put_table(fam, &J::Object(t2), Some(s_of(t.get("name"))))
}
/// `setColumnKind(fam, table, key, kind, units)`
pub fn set_column_kind(fam: &Family, table: &str, key: &str, kind: &str, units: &str) -> EditResult {
    let f = fam.to_json();
    let Some(t) = find_tab(&f, table) else {
        return err("fam.err.table.nocolumn", &[("column", jstr(key))]);
    };
    let typed = ft::clean_tables(&J::Array(vec![t.clone()]));
    let Some(tt) = typed.first() else { return err("fam.err.table.nocolumn", &[("column", jstr(key))]) };
    let c = match ft::convert_column(tt, key, kind, units) {
        Ok(c) => c,
        Err((k, fill)) => return EditResult { ok: false, error: Some(FamErr { key: k, fill }), ..EditResult::default() },
    };
    let r = put_table(fam, &c.to_json(), Some(s_of(t.get("name"))));
    match &r.error {
        Some(e) if !r.ok && e.key == "fam.err.lookup.bad" => {
            err("fam.err.table.colused", &[("column", jstr(key)), ("name", e.fill.get("name").cloned().unwrap_or(J::Null))])
        }
        _ => r,
    }
}
/// `setCell(fam, table, row, col, value)`
pub fn set_cell(fam: &Family, table: &str, row: usize, col: usize, value: &J) -> EditResult {
    let f = fam.to_json();
    let Some(t) = find_tab(&f, table) else { return err("fam.err.table.none", &[("name", jstr(table))]) };
    let ok = list(t, "rows").get(row).is_some() && list(t, "columns").get(col).is_some();
    if !ok {
        return err("fam.err.table.none", &[("name", jstr(table))]);
    }
    let mut rows: Vec<J> = list(t, "rows").to_vec();
    if let Some(J::Array(r)) = rows.get_mut(row)
        && let Some(slot) = r.get_mut(col)
    {
        *slot = value.clone();
    }
    let mut t2 = t.as_object().cloned().unwrap_or_default();
    t2.insert("rows".into(), J::Array(rows));
    put_table(fam, &J::Object(t2), Some(s_of(t.get("name"))))
}
/// `addRow(fam, table)`
pub fn add_row(fam: &Family, table: &str) -> EditResult {
    let f = fam.to_json();
    let Some(t) = find_tab(&f, table) else { return err("fam.err.table.none", &[("name", jstr(table))]) };
    let mut rows: Vec<J> = list(t, "rows").to_vec();
    rows.push(J::Array(list(t, "columns").iter().map(|c| if s_of(c.get("kind")) == "words" { jstr("") } else { J::Null }).collect()));
    let mut t2 = t.as_object().cloned().unwrap_or_default();
    t2.insert("rows".into(), J::Array(rows));
    put_table(fam, &J::Object(t2), Some(s_of(t.get("name"))))
}
/// `removeRow(fam, table, row)`
pub fn remove_row(fam: &Family, table: &str, row: usize) -> EditResult {
    let f = fam.to_json();
    let Some(t) = find_tab(&f, table) else { return err("fam.err.table.none", &[("name", jstr(table))]) };
    let rows: Vec<J> = list(t, "rows").iter().enumerate().filter(|(i, _)| *i != row).map(|(_, r)| r.clone()).collect();
    let mut t2 = t.as_object().cloned().unwrap_or_default();
    t2.insert("rows".into(), J::Array(rows));
    put_table(fam, &J::Object(t2), Some(s_of(t.get("name"))))
}

// ======================================================================================================== thin forms (MW.1802)
/// `setThin(fam, id, patch)`: a drawn form switched between a closed outline and an open line with a thickness, and back. `patch` is
/// `None` (closed) or `{ t?, side?, ends? }` laid over what the solid has. A round-bar sweep gets a U line to carry.
pub fn set_thin(fam: &Family, id: &str, patch: Option<&J>) -> EditResult {
    let mut f = fam.to_json();
    let si = list(&f, "solids")
        .iter()
        .position(|s| s_of(s.get("id")) == id && matches!(s_of(s.get("op")), "extrude" | "revolve" | "loft" | "sweep"));
    let Some(si) = si else { return err("fam.err.solid", &[("id", jstr(id))]) };
    let sname = |f: &J| s_of(list(f, "solids").get(si).and_then(|s| s.get("name"))).to_string();
    let Some(patch) = patch else {
        let had = list(&f, "solids").get(si).and_then(|s| s.get("thin")).is_some();
        if !had {
            return checked(&f);
        }
        let Some(s) = f.get_mut("solids").and_then(|x| x.get_mut(si)).and_then(J::as_object_mut) else { return checked(&f) };
        s.remove("thin");
        if s_of(s.get("op")) == "sweep" {
            s.remove("profile");
            s.insert("radius".into(), jstr("15"));
        }
        // a line of two points cannot close: a third one, out to the side of the first piece
        let close = |p: &mut Vec<J>| {
            if p.len() != 2 || p.iter().any(|q| q.get(2).is_some_and(|b| cc_cad::js::truthy(Some(b)))) {
                return;
            }
            let pt = |q: &J| -> [f64; 2] {
                let g = |i: usize| q.get(i).and_then(J::as_str).and_then(expr::literal).unwrap_or(0.0);
                [g(0), g(1)]
            };
            let (a, b) = (pt(&p[0]), pt(&p[1]));
            p.push(json!([expr::format_number(b[0] - (b[1] - a[1])), expr::format_number(b[1] + (b[0] - a[0]))]));
        };
        if s_of(s.get("op")) == "loft" {
            if let Some(J::Array(secs)) = s.get_mut("sections") {
                for c in secs.iter_mut() {
                    if let Some(J::Array(p)) = c.get_mut("profile") {
                        close(p);
                    }
                }
            }
        } else if let Some(J::Array(p)) = s.get_mut("profile") {
            close(p);
        }
        return checked(&f);
    };
    let pobj = patch.as_object().cloned().unwrap_or_default();
    if let Some(t) = pobj.get("t") {
        let src = match t {
            J::Number(n) => expr::format_number(n.as_f64().unwrap_or(f64::NAN)),
            other => js::trim(&cc_cad::js::to_js_string(other)).to_string(),
        };
        let allowed = names(fam);
        if let Err(er) = expr::parse(&src, Some(&allowed)) {
            let nm = sname(&f);
            let label = if nm.is_empty() { id.to_string() } else { nm };
            return err("fam.err.unknown", &[("where", jstr(&format!("{label} thickness"))), ("why", jstr(&er.message))]);
        }
    }
    let Some(s) = f.get_mut("solids").and_then(|x| x.get_mut(si)).and_then(J::as_object_mut) else { return checked(&f) };
    let was = s.get("thin").is_some_and(|t| cc_cad::js::truthy(Some(t)));
    let mut thin = Map::new();
    thin.insert("t".into(), jstr("5"));
    thin.insert("side".into(), jstr("left"));
    thin.insert("ends".into(), jstr("square"));
    if let Some(J::Object(old)) = s.get("thin") {
        for (k, v) in old {
            thin.insert(k.clone(), v.clone());
        }
    }
    for (k, v) in &pobj {
        thin.insert(k.clone(), v.clone());
    }
    if let Some(J::Number(n)) = thin.get("t").cloned() {
        thin.insert("t".into(), jstr(&expr::format_number(n.as_f64().unwrap_or(f64::NAN))));
    }
    s.insert("thin".into(), J::Object(thin));
    if !was {
        if s.get("cons").is_some()
            && let Some(J::Array(prof)) = s.get("profile")
        {
            // the closing segment goes, and the relations on it
            let last = format!("s{}", prof.len().saturating_sub(1));
            if let Some(J::Array(cons)) = s.get_mut("cons") {
                cons.retain(|c| !list(c, "r").iter().any(|r| s_of(Some(r)) == last));
                if cons.is_empty() {
                    s.remove("cons");
                }
            }
        }
        if s_of(s.get("op")) == "sweep" {
            s.remove("radius");
            s.insert("profile".into(), json!([["-60", "60"], ["-60", "0"], ["60", "0"], ["60", "60"]]));
        }
        // the closed outline's last piece goes: what was drawn stays as the line (its last point has no arc any more)
        let cut = |p: &mut Vec<J>| {
            if let Some(J::Array(last)) = p.last_mut() {
                last.truncate(2);
            }
        };
        if s_of(s.get("op")) == "loft" {
            if let Some(J::Array(secs)) = s.get_mut("sections") {
                for c in secs.iter_mut() {
                    if let Some(J::Array(p)) = c.get_mut("profile") {
                        cut(p);
                    }
                }
            }
        } else if let Some(J::Array(p)) = s.get_mut("profile") {
            cut(p);
        }
    }
    checked(&f)
}

// ======================================================================================================== points (MW.1657)
fn spot(i: usize) -> [f64; 3] {
    match i {
        0 => [0.0, 0.0, 0.0],
        1 => [2000.0, 0.0, 0.0],
        2 => [2000.0, 0.0, 1200.0],
        3 => [0.0, 0.0, 1200.0],
        _ => [(i as f64 - 3.0) * 500.0, 1000.0, 0.0],
    }
}
/// `padPoints(f, n)`: points added until the family has n (two at least), each where it is not on another.
pub fn pad_points(f: &mut J, n: usize) {
    let mut pts: Vec<J> = list(f, "points").to_vec();
    while pts.len() < n {
        let mut at = spot(pts.len());
        let near = |at: &[f64; 3], pts: &[J]| {
            pts.iter().any(|p| {
                let a: Vec<f64> = list(p, "at").iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
                let g = |i: usize| a.get(i).copied().unwrap_or(0.0);
                js::hypot3(g(0) - at[0], g(1) - at[1], g(2) - at[2]) < 1.0
            })
        };
        let mut guard = 0;
        while near(&at, &pts) && guard < 100_000 {
            at = [at[0] + 500.0, at[1] + 500.0, at[2]];
            guard += 1;
        }
        pts.push(json!({ "name": "", "at": at.iter().map(|x| js::jn(*x)).collect::<Vec<_>>() }));
    }
    if let Some(o) = f.as_object_mut() {
        o.insert("points".into(), J::Array(pts));
    }
}
fn free_id(f: &J, prefix: &str) -> String {
    let have: Vec<&str> = list(f, "solids").iter().chain(list(f, "booleans")).map(|s| s_of(s.get("id"))).collect();
    for i in 1..1_000_000 {
        let k = format!("{prefix}{i}");
        if !have.contains(&k.as_str()) {
            return k;
        }
    }
    format!("{prefix}1000001")
}
/// `addPointSolid(fam, op)`: a span between two points or a panel through three or four.
pub fn add_point_solid(fam: &Family, op: &str) -> EditResult {
    if fam.host == "wall" || fam.script.is_some() {
        return err("fam.err.pts.host", &[]);
    }
    let mut f = fam.to_json();
    let id = free_id(&f, "s");
    let have = list(&f, "points").len();
    pad_points(
        &mut f,
        if op == "span" {
            2
        } else if have >= 3 {
            3
        } else {
            4
        },
    );
    let n = list(&f, "points").len();
    let s = if op == "span" {
        json!({ "id": id, "op": op, "style": "metal", "from": 1, "to": 2, "shape": "rect", "width": "100", "height": "100", "start": "0", "end": "0", "roll": "0", "toward": "x" })
    } else {
        json!({ "id": id, "op": op, "style": "glass", "pts": if n >= 4 { json!([1, 2, 3, 4]) } else { json!([1, 2, 3]) }, "thickness": "20", "side": "front" })
    };
    if let Some(J::Array(ss)) = f.get_mut("solids") {
        ss.push(s);
    }
    checked_id(&f, &id)
}
/// `addFamPoint(fam)`
pub fn add_fam_point(fam: &Family) -> EditResult {
    if fam.host == "wall" || fam.script.is_some() {
        return err("fam.err.pts.host", &[]);
    }
    if fam.points.as_ref().map_or(0, Vec::len) >= fpts::MAX_POINTS {
        return err("fam.err.pts.count", &[]);
    }
    let mut f = fam.to_json();
    let have = list(&f, "points").len();
    pad_points(&mut f, if have > 0 { have + 1 } else { 2 });
    checked(&f)
}
/// `setFamPoint(fam, i, { name, at })`
pub fn set_fam_point(fam: &Family, i: usize, name: Option<&str>, at: Option<&[f64; 3]>) -> EditResult {
    let mut f = fam.to_json();
    let Some(p) = f.get_mut("points").and_then(|p| p.get_mut(i)).and_then(J::as_object_mut) else {
        return err("fam.err.pts.ref", &[("name", jstr(&(i + 1).to_string()))]);
    };
    if let Some(n) = name {
        p.insert("name".into(), jstr(&js::slice16(&collapse(n), 40)));
    }
    if let Some(a) = at {
        p.insert("at".into(), J::Array(a.iter().map(|x| js::jn(*x)).collect()));
    }
    checked(&f)
}
/// `text(v)` of `renumberPoints`: `p3.x` and `dist_1_2` renumbered by `map` (old number → new).
fn renumber_text(v: &str, map: &dyn Fn(i64) -> i64) -> String {
    let chars: Vec<char> = v.chars().collect();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let before_ok = i == 0 || !word(chars[i - 1]);
        if before_ok && (c == 'p' || c == 'd') {
            // p(\d{1,2})\.([xyz])
            if c == 'p' {
                let mut j = i + 1;
                let s = j;
                while j < chars.len() && chars[j].is_ascii_digit() && j - s < 2 {
                    j += 1;
                }
                if j > s
                    && chars.get(j) == Some(&'.')
                    && matches!(chars.get(j + 1), Some('x' | 'y' | 'z'))
                    && !chars.get(j + 2).is_some_and(|c| word(*c))
                {
                    let n: i64 = chars[s..j].iter().collect::<String>().parse().unwrap_or(0);
                    out.push_str(&format!("p{}.{}", map(n), chars[j + 1]));
                    i = j + 2;
                    continue;
                }
            } else if chars[i..].starts_with(&['d', 'i', 's', 't', '_']) {
                let mut j = i + 5;
                let a0 = j;
                while j < chars.len() && chars[j].is_ascii_digit() && j - a0 < 2 {
                    j += 1;
                }
                if j > a0 && chars.get(j) == Some(&'_') {
                    let a: i64 = chars[a0..j].iter().collect::<String>().parse().unwrap_or(0);
                    let b0 = j + 1;
                    let mut k = b0;
                    while k < chars.len() && chars[k].is_ascii_digit() && k - b0 < 2 {
                        k += 1;
                    }
                    if k > b0 && !chars.get(k).is_some_and(|c| word(*c)) {
                        let b: i64 = chars[b0..k].iter().collect::<String>().parse().unwrap_or(0);
                        out.push_str(&format!("dist_{}_{}", map(a), map(b)));
                        i = k;
                        continue;
                    }
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}
/// `renumberPoints(f, map)`: every mention of a point in the recipe (solids' from / to / pts and every expression) renumbered by `map`.
pub fn renumber_points(f: &mut J, map: &[(i64, i64)]) {
    let to = |n: i64| map.iter().find(|(a, _)| *a == n).map_or(n, |(_, b)| *b);
    if let Some(J::Array(ss)) = f.get_mut("solids") {
        for s in ss.iter_mut() {
            let op = s_of(s.get("op")).to_string();
            let Some(o) = s.as_object_mut() else { continue };
            if op == "span" {
                for k in ["from", "to"] {
                    if let Some(v) = o.get(k).map(|v| json!(to(cc_cad::js::to_number(v) as i64))) {
                        o.insert(k.into(), v);
                    }
                }
            }
            if op == "panel"
                && let Some(J::Array(p)) = o.get_mut("pts")
            {
                for x in p.iter_mut() {
                    *x = json!(to(cc_cad::js::to_number(x) as i64));
                }
            }
        }
    }
    fn walk(o: &mut J, map: &dyn Fn(i64) -> i64) {
        match o {
            J::Object(m) => {
                for (k, v) in m.iter_mut() {
                    if matches!(k.as_str(), "name" | "label" | "notes" | "key" | "id" | "points" | "text") {
                        continue;
                    }
                    match v {
                        J::String(s) => *s = renumber_text(s, map),
                        J::Object(_) | J::Array(_) => walk(v, map),
                        _ => {}
                    }
                }
            }
            J::Array(a) => {
                for v in a.iter_mut() {
                    match v {
                        J::String(s) => *s = renumber_text(s, map),
                        J::Object(_) | J::Array(_) => walk(v, map),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    walk(f, &to);
}
/// `pointUsed(fam, n)`: is point n (from 1) named by a solid or a formula?
pub fn point_used(fam: &Family, n: i64) -> bool {
    let named = fam.solids.iter().any(|s| {
        (s.op == "span" && (s.from == Some(n) || s.to == Some(n)))
            || (s.op == "panel" && s.pts.as_ref().is_some_and(|p| p.contains(&Some(n))))
    });
    if named {
        return true;
    }
    let mut f = fam.to_json();
    let before = f.clone();
    renumber_points(&mut f, &[(n, 99)]);
    f != before
}
/// `removeFamPoint(fam, i)`
pub fn remove_fam_point(fam: &Family, i: usize) -> EditResult {
    let n = fam.points.as_ref().map_or(0, Vec::len);
    if i >= n {
        return err("fam.err.pts.ref", &[("name", jstr(&(i + 1).to_string()))]);
    }
    let num = i64::try_from(i + 1).unwrap_or(0);
    if point_used(fam, num) {
        return err("fam.err.pts.used", &[("n", json!(num))]);
    }
    if n <= 2 && (1..=n).any(|j| point_used(fam, i64::try_from(j).unwrap_or(0))) {
        return err("fam.err.pts.count", &[]);
    }
    let mut f = fam.to_json();
    let map: Vec<(i64, i64)> =
        (0..n).filter(|j| *j > i).map(|j| (i64::try_from(j + 1).unwrap_or(0), i64::try_from(j).unwrap_or(0))).collect();
    renumber_points(&mut f, &map);
    if let Some(J::Array(p)) = f.get_mut("points") {
        p.remove(i);
        if p.len() < 2
            && let Some(o) = f.as_object_mut()
        {
            o.remove("points");
        }
    }
    checked(&f)
}
/// `moveFamPoint(fam, i, dir)`: point i moved one up (dir −1) or down (+1) in the clicking order; what names the points follows.
pub fn move_fam_point(fam: &Family, i: usize, dir: i64) -> EditResult {
    let n = fam.points.as_ref().map_or(0, Vec::len);
    let j = i64::try_from(i).unwrap_or(0) + dir;
    let ju = usize::try_from(j).ok().filter(|k| *k < n);
    let (true, Some(ju)) = (i < n, ju) else { return err("fam.err.pts.ref", &[("name", jstr(&(i + 1).to_string()))]) };
    let mut f = fam.to_json();
    let (a, b) = (i64::try_from(i + 1).unwrap_or(0), i64::try_from(ju + 1).unwrap_or(0));
    renumber_points(&mut f, &[(a, b), (b, a)]);
    if let Some(J::Array(p)) = f.get_mut("points") {
        p.swap(i, ju);
    }
    checked(&f)
}

// ======================================================================================================== sections (MW.1735)
/// What a section move says besides the family: the number of the section it leaves selected.
#[derive(Clone, Debug, Default)]
pub struct SectionResult {
    pub result: EditResult,
    pub sec: Option<usize>,
}
/// `editSections(fam, id, fn)`: `f` is given the loft's section list and answers the section to select, or a refusal.
pub fn edit_sections(fam: &Family, id: &str, run: &dyn Fn(&mut Vec<J>, &J) -> Result<usize, EditResult>) -> SectionResult {
    let mut f = fam.to_json();
    let si = list(&f, "solids").iter().position(|s| s_of(s.get("id")) == id && s_of(s.get("op")) == "loft");
    let Some(si) = si else { return SectionResult { result: err("fam.err.solid", &[("id", jstr(id))]), sec: None } };
    let sol = list(&f, "solids").get(si).cloned().unwrap_or(J::Null);
    let mut secs: Vec<J> = list(&sol, "sections").to_vec();
    match run(&mut secs, &sol) {
        Err(e) => SectionResult { result: e, sec: None },
        Ok(k) => {
            if let Some(s) = f.get_mut("solids").and_then(|x| x.get_mut(si)).and_then(J::as_object_mut) {
                s.insert("sections".into(), J::Array(secs));
            }
            SectionResult { result: checked(&f), sec: Some(k) }
        }
    }
}
fn sol_name(s: &J, id: &str) -> String {
    let n = s_of(s.get("name"));
    if n.is_empty() { id.to_string() } else { n.to_string() }
}
/// `addSection(fam, id, k)`: a copy of section k, put half way to the next one (the last: half way to the one before).
pub fn add_section(fam: &Family, id: &str, k: usize) -> SectionResult {
    edit_sections(fam, id, &|list, s| {
        if list.len() >= MAX_SECTIONS {
            return Err(err("fam.err.loft.count", &[("name", jstr(&sol_name(s, id)))]));
        }
        let i = if k + 1 < list.len() { k } else { list.len().saturating_sub(2) };
        let at_a = s_of(list.get(i).and_then(|c| c.get("at"))).to_string();
        let at_b = s_of(list.get(i + 1).and_then(|c| c.get("at"))).to_string();
        let at = match (expr::literal(&at_a), expr::literal(&at_b)) {
            (Some(a), Some(b)) => expr::format_number(js::round((a + b) / 2.0 * 1e6) / 1e6),
            _ => format!("(({at_a}) + ({at_b})) / 2"),
        };
        let from = list.get(k.min(list.len().saturating_sub(1))).cloned().unwrap_or(J::Null);
        let profile = from.get("profile").cloned().unwrap_or(J::Array(Vec::new()));
        if i + 1 > list.len() {
            return Err(err("fam.err.solid", &[("id", jstr(id))]));
        }
        list.insert(i + 1, json!({ "at": at, "profile": profile }));
        Ok(i + 1)
    })
}
/// `removeSection(fam, id, k)`
pub fn remove_section(fam: &Family, id: &str, k: usize) -> SectionResult {
    edit_sections(fam, id, &|list, s| {
        if list.len() <= MIN_SECTIONS || k >= list.len() {
            return Err(err("fam.err.loft.count", &[("name", jstr(&sol_name(s, id)))]));
        }
        list.remove(k);
        Ok(k.min(list.len().saturating_sub(1)))
    })
}
/// `setSectionAt(fam, id, k, src)`
pub fn set_section_at(fam: &Family, id: &str, k: usize, src: &J) -> SectionResult {
    let text = js::trim(&if matches!(src, J::Null) { String::new() } else { cc_cad::js::to_js_string(src) }).to_string();
    if let Err(er) = expr::parse(&text, Some(&names(fam))) {
        return SectionResult {
            result: err("fam.err.unknown", &[("where", jstr(&format!("{id} at"))), ("why", jstr(&er.message))]),
            sec: None,
        };
    }
    edit_sections(fam, id, &|list, _| match list.get_mut(k).and_then(J::as_object_mut) {
        Some(c) => {
            c.insert("at".into(), jstr(&text));
            Ok(k)
        }
        None => Err(err("fam.err.solid", &[("id", jstr(id))])),
    })
}

// ======================================================================================================== addSolid (loft, span, panel)
fn rectangle(h: i64) -> J {
    json!([
        [(-h).to_string(), (-h).to_string()],
        [h.to_string(), (-h).to_string()],
        [h.to_string(), h.to_string()],
        [(-h).to_string(), h.to_string()]
    ])
}
/// `addSolid(fam, op)` for the forms 0.17 adds: a loft of two sections along a path (MW.1735), and the point forms span and panel (MW.1657).
/// `family_edit::add_solid` hands these over; the older forms stay there.
pub fn add_solid(fam: &Family, op: &str) -> EditResult {
    if !fm::SOLID_OPS.contains(&op) {
        return err("fam.err.solid", &[("id", jstr(op))]);
    }
    if fam.solids.len() >= fm::LIMIT_SOLIDS {
        return err("fam.err.toomany", &[("what", jstr("solids")), ("n", js::ju(fm::LIMIT_SOLIDS))]);
    }
    if fpts::POINT_OPS.contains(&op) {
        return add_point_solid(fam, op);
    }
    if op != "loft" {
        return crate::family_edit::add_solid(fam, op);
    }
    let mut f = fam.to_json();
    let id = free_id(&f, "s");
    let s = json!({ "id": id, "op": "loft", "sections": [{ "at": "0", "profile": rectangle(200) }, { "at": "1", "profile": rectangle(100) }],
        "path": [["0", "0", "0"], ["0", "0", "1000"]], "style": "solid" });
    if let Some(J::Array(ss)) = f.get_mut("solids") {
        ss.push(s);
    }
    checked_id(&f, &id)
}
