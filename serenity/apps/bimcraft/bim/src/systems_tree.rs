//! systems-tree.js — MW.499 lane 1: the Systems browser's tree. Pure: it takes plain rows that the model reader makes from
//! the model's systems, runs, ports and circuits, and returns kind (pipe | duct | electrical) → system → source equipment,
//! runs grouped by size with a total length, fittings and valves counted by kind, served fixtures / terminals / devices,
//! marks; and a bucket "Not in a system". Every row carries `ids` (the element ids under it).
//!
//! Labels and ids are carried as the JSON values the reader gave (`J`), compared and sorted as the JavaScript does: ids by
//! `===` (a Set / `find` on equality), labels through `String(x)` and `localeCompare(…, { numeric: true, sensitivity: 'base' })`.

use std::cmp::Ordering;

use serde_json::{Map, Value as J, json};

use crate::js::{locale_cmp, num_str, round, sign_ord, str_num};
use crate::jsv::{num, sstr, sval, truthy};

pub const KIND_ORDER: [&str; 3] = ["pipe", "duct", "electrical"];

fn uniq(a: &[J]) -> Vec<J> {
    let mut out: Vec<J> = Vec::new();
    for x in a {
        if !out.contains(x) {
            out.push(x.clone());
        }
    }
    out
}

/// `natural(a, b)`: `String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: 'base' })`.
pub fn natural(a: &J, b: &J) -> Ordering {
    let fold = |s: &str| -> String { s.to_lowercase().chars().map(base_letter).collect() };
    locale_cmp(&fold(&sstr(Some(a))), &fold(&sstr(Some(b))))
}

/// `sensitivity: 'base'` ignores accents: the Latin-1 and Latin Extended-A letters with a diacritic stand for their base letter
/// (the rest of Unicode is left as it is: a spec gap).
fn base_letter(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// JS `\s`.
fn is_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}
fn digits(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_digit).count()
}

/// `sizeValue(label)`: a size label as a number to order by (`1/2"`, `1 1/2"`, `DN25`, `300x200`: the first number; a
/// fraction or mixed number understood). Infinity when it has no number.
pub fn size_value(label: &J) -> f64 {
    let s = sstr(Some(label));
    let Some(p) = s.find(|c: char| c.is_ascii_digit()) else { return f64::INFINITY };
    let rest = s.get(p..).unwrap_or("");
    let d1 = digits(rest);
    let m1 = rest.get(..d1).unwrap_or("");
    let after = rest.get(d1..).unwrap_or("");
    // alternative 1: \s+ (\d+) / (\d+)
    let ws = after.len() - after.trim_start_matches(is_ws).len();
    if ws > 0 {
        let t = after.get(ws..).unwrap_or("");
        let d2 = digits(t);
        if d2 > 0
            && let Some(u) = t.get(d2..).and_then(|x| x.strip_prefix('/'))
        {
            let d3 = digits(u);
            if d3 > 0 {
                return str_num(m1) + str_num(t.get(..d2).unwrap_or("")) / str_num(u.get(..d3).unwrap_or(""));
            }
        }
    }
    // alternative 2: / (\d+)
    if let Some(u) = after.strip_prefix('/') {
        let d3 = digits(u);
        if d3 > 0 {
            return str_num(m1) / str_num(u.get(..d3).unwrap_or(""));
        }
    }
    str_num(m1)
}

/// `bySize(a, b)`: by the number in the label, then naturally.
pub fn by_size(a: &J, b: &J) -> Ordering {
    let d = size_value(a) - size_value(b);
    if d != 0.0 && !d.is_nan() { sign_ord(d) } else { natural(a, b) }
}

/// A system as the reader gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct SysIn {
    pub id: J,
    pub kind: String,
    pub key: J,
    pub name: J,
    pub color: Option<String>,
    /// `{ id, name }` of the source equipment
    pub source: Vec<(J, J)>,
    pub ids: Vec<J>,
}

/// One row per size of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct RunIn {
    pub id: J,
    /// the system id, None for no system
    pub system: Option<J>,
    pub size: J,
    pub length: J,
    pub ids: Vec<J>,
    /// open ends `{ id, name }`
    pub open: Vec<(J, J)>,
}

/// Fittings and valves of a system.
#[derive(Clone, Debug, PartialEq)]
pub struct FittingIn {
    pub system: J,
    pub what: J,
    pub valve: bool,
    pub n: J,
    pub ids: Vec<J>,
}

/// A served fixture, terminal or device.
#[derive(Clone, Debug, PartialEq)]
pub struct ServedIn {
    pub system: J,
    pub id: J,
    pub name: J,
}

/// A part no system holds.
#[derive(Clone, Debug, PartialEq)]
pub struct LooseIn {
    pub id: J,
    pub name: J,
}

/// The input of `buildSystemsTree`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeIn {
    pub systems: Vec<SysIn>,
    pub runs: Vec<RunIn>,
    pub fittings: Vec<FittingIn>,
    pub served: Vec<ServedIn>,
    pub loose: Vec<LooseIn>,
}

/// A mark: `{ type, id, name }` (`name` absent when the JavaScript gave none).
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub ty: String,
    pub id: J,
    pub name: Option<J>,
    pub system_id: Option<J>,
}

/// Runs of one size.
#[derive(Clone, Debug, PartialEq)]
pub struct RunRow {
    pub size: J,
    pub n: f64,
    pub length: f64,
    pub ids: Vec<J>,
}

/// Fittings of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct FittingRow {
    pub what: J,
    pub valve: bool,
    pub n: J,
    pub ids: Vec<J>,
}

/// One system of the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemOut {
    pub id: J,
    pub kind: String,
    pub key: J,
    pub name: J,
    pub color: Option<String>,
    pub source: Vec<(J, J)>,
    pub runs: Vec<RunRow>,
    pub fittings: Vec<FittingRow>,
    pub served: Vec<(J, J)>,
    pub marks: Vec<Mark>,
    pub total: f64,
    pub ids: Vec<J>,
}

/// A kind's systems.
#[derive(Clone, Debug, PartialEq)]
pub struct KindOut {
    pub kind: String,
    pub systems: Vec<SystemOut>,
    pub ids: Vec<J>,
}

/// "Not in a system".
#[derive(Clone, Debug, PartialEq)]
pub struct NoSys {
    pub marks: Vec<Mark>,
    pub ids: Vec<J>,
    pub parts: Vec<LooseIn>,
}

/// The tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub kinds: Vec<KindOut>,
    pub not_in_system: Option<NoSys>,
}

/// `buildSystemsTree(input, { sizeOrder })`.
pub fn build_systems_tree(inp: &TreeIn, size_order: Option<&dyn Fn(&J, &J) -> Ordering>) -> Tree {
    let cmp_size = |a: &J, b: &J| -> Ordering { size_order.map_or_else(|| by_size(a, b), |f| f(a, b)) };
    struct Work {
        out: SystemOut,
        ids: Vec<J>,
    }
    let mut by: Vec<Work> = Vec::new();
    for s in &inp.systems {
        // `by.set(s.id, …)`: a later system with the same id replaces the earlier one in the map (keeping its place)
        let w = Work {
            out: SystemOut {
                id: s.id.clone(),
                kind: s.kind.clone(),
                key: s.key.clone(),
                name: s.name.clone(),
                color: s.color.clone().filter(|c| !c.is_empty()),
                source: s.source.clone(),
                runs: Vec::new(),
                fittings: Vec::new(),
                served: Vec::new(),
                marks: Vec::new(),
                total: 0.0,
                ids: Vec::new(),
            },
            ids: uniq(&s.ids),
        };
        match by.iter().position(|x| x.out.id == s.id) {
            Some(i) => {
                if let Some(slot) = by.get_mut(i) {
                    *slot = w;
                }
            }
            None => by.push(w),
        }
    }
    let mut no_ids: Vec<J> = Vec::new();
    let mut no_marks: Vec<Mark> = Vec::new();
    let open_mark = |o: &(J, J), sys: Option<J>| Mark { ty: "open-end".into(), id: o.0.clone(), name: Some(o.1.clone()), system_id: sys };
    for r in &inp.runs {
        let pos = r.system.as_ref().and_then(|sid| by.iter().position(|x| &x.out.id == sid));
        let Some(i) = pos else {
            no_ids.extend(r.ids.iter().cloned());
            for o in &r.open {
                no_marks.push(open_mark(o, None));
            }
            continue;
        };
        let Some(w) = by.get_mut(i) else { continue };
        let len = {
            let n = num(Some(&r.length));
            if n.is_nan() || n == 0.0 { 0.0 } else { n }
        };
        let idx = match w.out.runs.iter().position(|x| x.size == r.size) {
            Some(k) => k,
            None => {
                w.out.runs.push(RunRow { size: r.size.clone(), n: 0.0, length: 0.0, ids: Vec::new() });
                w.out.runs.len() - 1
            }
        };
        if let Some(row) = w.out.runs.get_mut(idx) {
            row.n += 1.0;
            row.length += len;
            row.ids.extend(r.ids.iter().cloned());
        }
        w.out.total += len;
        for x in &r.ids {
            if !w.ids.contains(x) {
                w.ids.push(x.clone());
            }
        }
        for o in &r.open {
            w.out.marks.push(open_mark(o, None));
        }
    }
    for f in &inp.fittings {
        let Some(w) = by.iter_mut().find(|x| x.out.id == f.system) else {
            no_ids.extend(f.ids.iter().cloned());
            continue;
        };
        w.out.fittings.push(FittingRow { what: f.what.clone(), valve: f.valve, n: f.n.clone(), ids: f.ids.clone() });
        for x in &f.ids {
            if !w.ids.contains(x) {
                w.ids.push(x.clone());
            }
        }
    }
    for v in &inp.served {
        if let Some(w) = by.iter_mut().find(|x| x.out.id == v.system)
            && !w.out.served.iter().any(|x| x.0 == v.id)
        {
            w.out.served.push((v.id.clone(), v.name.clone()));
        }
    }
    let mut kinds: Vec<(String, Vec<SystemOut>)> = KIND_ORDER.iter().map(|k| ((*k).to_string(), Vec::new())).collect();
    for mut w in by {
        w.out.runs.sort_by(|a, b| cmp_size(&a.size, &b.size));
        w.out.fittings.sort_by(|a, b| {
            let d = f64::from(u8::from(a.valve)) - f64::from(u8::from(b.valve));
            if d != 0.0 { sign_ord(d) } else { natural(&a.what, &b.what) }
        });
        w.out.served.sort_by(|a, b| natural(&a.1, &b.1));
        if w.out.source.is_empty() {
            w.out.marks.insert(0, Mark { ty: "no-source".into(), id: J::Null, name: Some(w.out.name.clone()), system_id: None });
        }
        w.out.ids = w.ids;
        match kinds.iter_mut().find(|k| k.0 == w.out.kind) {
            Some(k) => k.1.push(w.out),
            None => kinds.push((w.out.kind.clone(), vec![w.out])),
        }
    }
    for (_, l) in &mut kinds {
        l.sort_by(|a, b| natural(&a.name, &b.name).then_with(|| natural(&a.key, &b.key)));
    }
    for l in &inp.loose {
        no_ids.push(l.id.clone());
    }
    let no_ids = uniq(&no_ids);
    let mut parts = inp.loose.clone();
    parts.sort_by(|a, b| natural(&a.name, &b.name));
    let kinds_out: Vec<KindOut> = kinds
        .into_iter()
        .filter(|(_, l)| !l.is_empty())
        .map(|(kind, list)| {
            let all: Vec<J> = list.iter().flat_map(|s| s.ids.iter().cloned()).collect();
            KindOut { kind, ids: uniq(&all), systems: list }
        })
        .collect();
    let not_in_system = if !no_ids.is_empty() || !no_marks.is_empty() { Some(NoSys { marks: no_marks, ids: no_ids, parts }) } else { None };
    Tree { kinds: kinds_out, not_in_system }
}

/// `treeMarks(tree)`: the marks of the whole tree, flat (each with its `system_id`; None for "not in a system").
pub fn tree_marks(tree: &Tree) -> Vec<Mark> {
    let mut out = Vec::new();
    for k in &tree.kinds {
        for s in &k.systems {
            for m in &s.marks {
                out.push(Mark { system_id: Some(s.id.clone()), ..m.clone() });
            }
        }
    }
    if let Some(n) = &tree.not_in_system {
        for m in &n.marks {
            out.push(Mark { system_id: None, ..m.clone() });
        }
    }
    out
}

/// `filterTree(tree, text)`: keep the systems whose name, a size, a fitting, a source or a served name contains the text
/// (case blind); kinds with none go.
pub fn filter_tree(tree: &Tree, text: &str) -> Tree {
    let q = crate::js::trim(text).to_lowercase();
    if q.is_empty() {
        return tree.clone();
    }
    let has = |v: &J| sstr(Some(v)).to_lowercase().contains(&q);
    let keep = |s: &SystemOut| {
        has(&s.name)
            || has(&s.key)
            || s.source.iter().any(|x| has(&x.1))
            || s.runs.iter().any(|r| has(&r.size))
            || s.fittings.iter().any(|f| has(&f.what))
            || s.served.iter().any(|x| has(&x.1))
    };
    Tree {
        kinds: tree
            .kinds
            .iter()
            .map(|k| KindOut { systems: k.systems.iter().filter(|s| keep(s)).cloned().collect(), ..k.clone() })
            .filter(|k| !k.systems.is_empty())
            .collect(),
        not_in_system: tree.not_in_system.clone(),
    }
}

fn join_ids(ids: &[J]) -> J {
    J::String(ids.iter().map(|x| sval(Some(x))).collect::<Vec<_>>().join(" "))
}
fn mark_item(m: &Mark) -> J {
    let name = match &m.name {
        Some(n) if truthy(Some(n)) => format!(": {}", sstr(Some(n))),
        _ => String::new(),
    };
    J::String(format!("{}{}", m.ty, name))
}
fn count(n: usize) -> J {
    J::from(n)
}

/// `treeCsvRows(tree, fmtLen)`: the tree as CSV rows `[kind, system, row type, item, count, length, ids]`.
pub fn tree_csv_rows(tree: &Tree, fmt_len: Option<&dyn Fn(f64) -> String>) -> Vec<Vec<J>> {
    let fmt = |x: f64| -> J { J::String(fmt_len.map_or_else(|| num_str(round(x * 100.0) / 100.0), |f| f(x))) };
    let s = |x: &str| J::String(x.to_string());
    let mut rows: Vec<Vec<J>> = vec![["Kind", "System", "Row", "Item", "Count", "Length", "Elements"].iter().map(|x| s(x)).collect()];
    for k in &tree.kinds {
        let kind = s(&k.kind);
        for sy in &k.systems {
            rows.push(vec![
                kind.clone(),
                sy.name.clone(),
                s("system"),
                sy.key.clone(),
                count(sy.ids.len()),
                fmt(sy.total),
                join_ids(&sy.ids),
            ]);
            for x in &sy.source {
                rows.push(vec![kind.clone(), sy.name.clone(), s("source"), x.1.clone(), json!(1), s(""), x.0.clone()]);
            }
            for r in &sy.runs {
                rows.push(vec![
                    kind.clone(),
                    sy.name.clone(),
                    s("run"),
                    r.size.clone(),
                    crate::js::jn(r.n),
                    fmt(r.length),
                    join_ids(&r.ids),
                ]);
            }
            for f in &sy.fittings {
                rows.push(vec![
                    kind.clone(),
                    sy.name.clone(),
                    s(if f.valve { "valve" } else { "fitting" }),
                    f.what.clone(),
                    f.n.clone(),
                    s(""),
                    join_ids(&f.ids),
                ]);
            }
            for v in &sy.served {
                rows.push(vec![kind.clone(), sy.name.clone(), s("serves"), v.1.clone(), json!(1), s(""), v.0.clone()]);
            }
            for m in &sy.marks {
                rows.push(vec![
                    kind.clone(),
                    sy.name.clone(),
                    s("mark"),
                    mark_item(m),
                    s(""),
                    s(""),
                    if m.id.is_null() { s("") } else { m.id.clone() },
                ]);
            }
        }
    }
    if let Some(n) = &tree.not_in_system {
        rows.push(vec![s(""), s(""), s("not-in-system"), s(""), count(n.ids.len()), s(""), join_ids(&n.ids)]);
        for m in &n.marks {
            rows.push(vec![s(""), s(""), s("mark"), mark_item(m), s(""), s(""), if m.id.is_null() { s("") } else { m.id.clone() }]);
        }
    }
    rows
}

/// `csvText(rows)`: the rows as CSV text (a cell with a quote, comma or newline is quoted).
pub fn csv_text(rows: &[Vec<J>]) -> String {
    let mut out = rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| {
                    let s = sval(Some(c));
                    if s.contains(['"', ',', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n");
    out.push('\n');
    out
}

impl Mark {
    /// `{ type, id, name?, systemId? }` as the JavaScript's object.
    pub fn to_json(&self, with_system: bool) -> J {
        let mut m = Map::new();
        m.insert("type".into(), J::String(self.ty.clone()));
        m.insert("id".into(), self.id.clone());
        if let Some(n) = &self.name {
            m.insert("name".into(), n.clone());
        }
        if with_system {
            m.insert("systemId".into(), self.system_id.clone().unwrap_or(J::Null));
        }
        J::Object(m)
    }
}

impl Tree {
    /// The JavaScript's object (sources, runs, fittings, served, marks as the oracle writes them).
    pub fn to_json(&self) -> J {
        let id_obj = |p: &(J, J)| json!({"id": p.0, "name": p.1});
        let kinds: Vec<J> = self
            .kinds
            .iter()
            .map(|k| {
                let systems: Vec<J> = k
                    .systems
                    .iter()
                    .map(|s| {
                        json!({"id": s.id, "kind": s.kind, "key": s.key, "name": s.name, "color": s.color,
                            "source": s.source.iter().map(id_obj).collect::<Vec<_>>(),
                            "runs": s.runs.iter().map(|r| json!({"size": r.size, "n": r.n, "length": r.length, "ids": r.ids})).collect::<Vec<_>>(),
                            "fittings": s.fittings.iter().map(|f| json!({"what": f.what, "valve": f.valve, "n": f.n, "ids": f.ids})).collect::<Vec<_>>(),
                            "served": s.served.iter().map(id_obj).collect::<Vec<_>>(),
                            "marks": s.marks.iter().map(|m| m.to_json(false)).collect::<Vec<_>>(),
                            "total": s.total, "ids": s.ids})
                    })
                    .collect();
                json!({"kind": k.kind, "systems": systems, "ids": k.ids})
            })
            .collect();
        let nis = self.not_in_system.as_ref().map_or(J::Null, |n| {
            json!({"runs": [], "marks": n.marks.iter().map(|m| m.to_json(false)).collect::<Vec<_>>(), "ids": n.ids,
                "parts": n.parts.iter().map(|p| json!({"id": p.id, "name": p.name})).collect::<Vec<_>>()})
        });
        json!({"kinds": kinds, "notInSystem": nis})
    }
}
