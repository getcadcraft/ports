//! element-sheet.js ("Sheet for the selection", MW.1649), the parts that need no view or sheet machinery: the long side of what is chosen
//! (`longSide`, `uprightDir`, `extents`), the three section lines (`viewLines`), the angled view's triangles (`axonElements`), the overall notes and plan
//! dimensions, `levelTurn`, `linePart`, the records on the project (`readElementSheets`) and the chosen elements with what they host (`onlySet`).
//! `makeElementSheetIn`, `setAxonAngles`, `partItems`, `partsTable` and `onlyScene` stand on model-ops.js `op`, views-model.js, res-sheets.js and
//! projected-views.js, and on the browser's collation (see the ledger).

use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::m;
use crate::draw::writer::{W, row};
use crate::wapi::P;

pub const ELEMENT_SHEET_PSET: &str = "CadCraft_ElementSheets";
pub const PARTS: [&str; 6] = ["plan", "front", "side", "section", "axon", "parts"];
pub const AXON_DEFAULTS: (f64, f64) = (30.0, 45.0); // down, round
const FAR: f64 = 10000.0;
const ALONG: f64 = 1000.0;

type V2 = [f64; 2];

fn cmp(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}
/// Convex hull (monotone chain) of [[x, y]].
fn hull(pts: &[V2]) -> Vec<V2> {
    let mut p: Vec<V2> = pts.to_vec();
    p.sort_by(|a, b| cmp(a[0], b[0]).then(cmp(a[1], b[1])));
    if p.len() < 3 {
        return p;
    }
    let cross = |o: V2, a: V2, b: V2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |src: &[V2]| -> Vec<V2> {
        let mut h: Vec<V2> = Vec::new();
        for q in src {
            while h.len() > 1 && cross(h[h.len() - 2], h[h.len() - 1], *q) <= 0.0 {
                h.pop();
            }
            h.push(*q);
        }
        h.pop();
        h
    };
    let mut out = half(&p);
    p.reverse();
    out.extend(half(&p));
    out
}
/// `uprightDir(u)`
pub fn upright_dir(u: V2) -> V2 {
    if u[0] < -1e-9 || (u[0].abs() <= 1e-9 && u[1] < 0.0) { [-u[0], -u[1]] } else { [u[0], u[1]] }
}
/// `longSide(pts)`: the long side of the smallest rectangle round the points, a unit vector with a positive x (or +y).
pub fn long_side(pts: &[V2]) -> V2 {
    let h = hull(pts);
    let mut best: Option<(f64, V2)> = None;
    for i in 0..h.len() {
        let (a, b) = (h[i], h[(i + 1) % h.len()]);
        let l = m::hypot(b[0] - a[0], b[1] - a[1]);
        if l < 1e-6 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for q in &h {
            let (x, y) = (q[0] * u[0] + q[1] * u[1], q[1] * u[0] - q[0] * u[1]);
            x0 = m::min(x0, x);
            x1 = m::max(x1, x);
            y0 = m::min(y0, y);
            y1 = m::max(y1, y);
        }
        let area = (x1 - x0) * (y1 - y0);
        if best.is_none_or(|b| area < b.0 - 1e-3) {
            best = Some((area, if x1 - x0 >= y1 - y0 { u } else { [-u[1], u[0]] }));
        }
    }
    upright_dir(best.map_or([1.0, 0.0], |b| b.1))
}
/// An element's triangles (x, y, z flat, plan mm, z up).
#[derive(Clone, Debug, PartialEq)]
pub struct Elem {
    pub key: String,
    pub cls: String,
    pub tris: Vec<f64>,
}
/// Extent of the triangles along u (long side), across it and in height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    pub u0: f64,
    pub u1: f64,
    pub n0: f64,
    pub n1: f64,
    pub z0: f64,
    pub z1: f64,
}
/// `extents(els, u)`
pub fn extents(els: &[Elem], u: V2) -> Extent {
    let n = [-u[1], u[0]];
    let mut e = Extent {
        u0: f64::INFINITY,
        u1: f64::NEG_INFINITY,
        n0: f64::INFINITY,
        n1: f64::NEG_INFINITY,
        z0: f64::INFINITY,
        z1: f64::NEG_INFINITY,
    };
    for el in els {
        let mut i = 0;
        while i + 2 < el.tris.len() {
            let (a, b, z) = (el.tris[i] * u[0] + el.tris[i + 1] * u[1], el.tris[i] * n[0] + el.tris[i + 1] * n[1], el.tris[i + 2]);
            e.u0 = m::min(e.u0, a);
            e.u1 = m::max(e.u1, a);
            e.n0 = m::min(e.n0, b);
            e.n1 = m::max(e.n1, b);
            e.z0 = m::min(e.z0, z);
            e.z1 = m::max(e.z1, z);
            i += 3;
        }
    }
    e
}
/// The plan point at `a` along u and `b` across it.
fn at(u: V2, a: f64, b: f64) -> V2 {
    [u[0] * a - u[1] * b, u[1] * a + u[0] * b]
}
fn line_for(mid: V2, look: V2, half: f64) -> J {
    let d = [look[1], -look[0]];
    json!({ "a": [mid[0] - d[0] * half, mid[1] - d[1] * half], "b": [mid[0] + d[0] * half, mid[1] + d[1] * half], "look": "left" })
}
/// `viewLines(E, u)`: the front elevation looks across the long side, the side elevation looks back along it from its far end, the section cuts the
/// middle and looks along it. → { front, side, section } each { a, b, look }
pub fn view_lines(e: &Extent, u: V2) -> J {
    let n = [-u[1], u[0]];
    let (mu, mn) = ((e.u0 + e.u1) / 2.0, (e.n0 + e.n1) / 2.0);
    let (hu, hn) = ((e.u1 - e.u0) / 2.0 + ALONG, (e.n1 - e.n0) / 2.0 + ALONG);
    json!({
        "front": line_for(at(u, mu, e.n0 - FAR), n, hu),
        "side": line_for(at(u, e.u1 + FAR, mn), [-u[0], -u[1]], hn),
        "section": line_for(at(u, mu, mn), u, hn),
    })
}
/// `axonElements(els, down, round)`: triangles turned so that looking along +y sees them from above: `round` in plan, `down` degrees
pub fn axon_elements(els: &[Elem], down: f64, round: f64) -> Vec<Elem> {
    let (a, b) = (round * std::f64::consts::PI / 180.0, down * std::f64::consts::PI / 180.0);
    let (ca, sa, cb, sb) = (m::cos(a), m::sin(a), m::cos(b), m::sin(b));
    els.iter()
        .map(|e| {
            let mut out = vec![0.0; e.tris.len()];
            let mut i = 0;
            while i + 2 < e.tris.len() {
                let (x, y, z) = (e.tris[i] * ca - e.tris[i + 1] * sa, e.tris[i] * sa + e.tris[i + 1] * ca, e.tris[i + 2]);
                out[i] = x;
                out[i + 1] = y * cb - z * sb;
                out[i + 2] = y * sb + z * cb;
                i += 3;
            }
            Elem { key: e.key.clone(), cls: e.cls.clone(), tris: out }
        })
        .collect()
}
/// `overallNotes(bounds, fmt)`: overall width and height of a projected view, as view notes. bounds = (x0, y0, x1, y1)
pub fn overall_notes(bounds: Option<[f64; 4]>, fmt: &dyn Fn(f64) -> String) -> Vec<J> {
    let Some([x0, y0, x1, y1]) = bounds else { return Vec::new() };
    let mut out = Vec::new();
    if x1 - x0 > 0.5 {
        out.push(json!({ "t": "dim", "a": [x0, y0], "b": [x1, y0], "off": -6, "text": fmt(x1 - x0) }));
    }
    if y1 - y0 > 0.5 {
        out.push(json!({ "t": "dim", "a": [x0, y0], "b": [x0, y1], "off": 6, "text": fmt(y1 - y0) }));
    }
    out
}
/// `overallPlanDims(els, u, fmt, chains)`: overall width and depth of the elements, square to u, as plan dimensions
pub fn overall_plan_dims(els: &[Elem], u: V2, fmt: &dyn Fn(f64) -> String, chains: bool) -> Vec<J> {
    if els.is_empty() {
        return Vec::new();
    }
    let e = extents(els, u);
    let off = if chains { 18.0 } else { 8.0 };
    let mut out = Vec::new();
    let mut dim = |a: V2, b: V2, side: f64, len: f64| {
        out.push(
            json!({ "a": a, "b": b, "text": fmt(len), "offPx": side * off * 4.0, "offMm": side * off, "key": "overall", "overall": true }),
        );
    };
    if e.u1 - e.u0 > 0.5 {
        dim(at(u, e.u0, e.n0), at(u, e.u1, e.n0), -1.0, e.u1 - e.u0);
    }
    if e.n1 - e.n0 > 0.5 {
        dim(at(u, e.u0, e.n0), at(u, e.u0, e.n1), 1.0, e.n1 - e.n0);
    }
    out
}
/// `levelTurn(u)`: the turn (degrees, counter-clockwise on the page) that lays the direction u level, as the front elevation shows it.
pub fn level_turn(u: V2) -> f64 {
    let d = -m::atan2(u[1], u[0]) * 180.0 / std::f64::consts::PI;
    if d.abs() < 0.05 { 0.0 } else { m::round((((d % 360.0) + 360.0) % 360.0) * 1000.0) / 1000.0 }
}
/// `linePart(name)`: which view a line made here is ('front' | 'side' | 'section'), from its name, or ''.
pub fn line_part(name: &str) -> &'static str {
    let b = name.as_bytes();
    let Some(&first) = b.first() else { return "" };
    if first != b'E' && first != b'S' {
        return "";
    }
    let mut i = 1;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i == 1 {
        return "";
    }
    let tail = &b[i..];
    let flag = match tail {
        [] => 0u8,
        [c @ (b'F' | b'S')] => *c,
        _ => return "",
    };
    match (first, flag) {
        (b'S', _) => "section",
        (_, b'F') => "front",
        (_, b'S') => "side",
        _ => "",
    }
}

// ---------------------------------------------------------------------------------------------------------------- the record
/// One sheet's record on the project (`readElementSheets`).
#[derive(Clone, Debug, PartialEq)]
pub struct SheetRec {
    pub id: String,
    pub only: Vec<String>,
    pub title: String,
    pub down: f64,
    pub round: f64,
    pub parts: bool,
    pub axon: bool,
}
impl SheetRec {
    pub fn to_json(&self) -> J {
        json!({ "id": self.id, "only": self.only, "title": self.title, "down": self.down, "round": self.round, "parts": self.parts, "axon": self.axon })
    }
}
fn js_string(v: &J) -> String {
    match v {
        J::Null => "null".into(),
        J::Bool(b) => b.to_string(),
        J::Number(n) => crate::js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        J::String(s) => s.clone(),
        other => other.to_string(),
    }
}
fn js_number(v: Option<&J>) -> f64 {
    match v {
        None => f64::NAN,
        Some(J::Null) => 0.0,
        Some(J::Bool(b)) => f64::from(u8::from(*b)),
        Some(J::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(J::String(s)) => crate::js::str_num(s),
        Some(_) => f64::NAN,
    }
}
fn angle(v: Option<&J>, d: f64, lo: f64, hi: f64) -> f64 {
    let n = js_number(v);
    m::max(lo, m::min(hi, if n.is_finite() { n } else { d }))
}
fn truthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) => false,
        Some(J::Bool(b)) => *b,
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(J::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn is_sheet_id(id: &str) -> bool {
    id.strip_prefix("es-").is_some_and(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()))
}
/// `readElementSheets(w)`: in the order the property set lists them
pub fn read_element_sheets(w: &mut W<'_>) -> R<Vec<SheetRec>> {
    let pj = w.ids("IFCPROJECT").first().copied();
    let rows: Vec<(String, P)> = match pj {
        Some(p) => w.read_pset_rows(p, ELEMENT_SHEET_PSET)?.unwrap_or_default(),
        None => Vec::new(),
    };
    let mut out: Vec<SheetRec> = Vec::new();
    for (id, v) in rows {
        let text = if v.truthy() { v.string() } else { "null".into() };
        let Ok(s) = serde_json::from_str::<J>(&text) else { continue };
        if !is_sheet_id(&id) {
            continue;
        }
        let Some(only) = s.get("only").and_then(J::as_array) else { continue };
        let rec = SheetRec {
            id: id.clone(),
            only: only.iter().map(js_string).filter(|x| !x.is_empty()).collect(),
            title: if truthy(s.get("title")) { js_string(&s["title"]).chars().take(120).collect() } else { String::new() },
            down: angle(s.get("down"), AXON_DEFAULTS.0, 0.0, 90.0),
            round: angle(s.get("round"), AXON_DEFAULTS.1, -360.0, 360.0),
            parts: s.get("parts") != Some(&J::Bool(false)),
            axon: s.get("axon") != Some(&J::Bool(false)),
        };
        match out.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = rec,
            None => out.push(rec),
        }
    }
    Ok(out)
}
/// `onlySet(w, chosen)`: the chosen GlobalIds with what comes with each (aggregated and nested parts, the openings of a wall and what fills them).
/// → (guids, express ids found, in the order found)
pub fn only_set(w: &mut W<'_>, chosen: &[String]) -> R<(Vec<String>, Vec<Id>)> {
    let mut down: HashMap<u64, Vec<Id>> = HashMap::new();
    let mut add = |a: Option<Id>, b: Option<Id>| {
        if let (Some(a), Some(b)) = (a, b) {
            down.entry(id_key(a)).or_default().push(b);
        }
    };
    for cls in ["IFCRELAGGREGATES", "IFCRELNESTS"] {
        for r in w.ids(cls) {
            let l = w.must(r)?;
            for o in l.a("RelatedObjects").hrefs() {
                add(l.a("RelatingObject").href(), Some(o));
            }
        }
    }
    for r in w.ids("IFCRELVOIDSELEMENT") {
        let l = w.must(r)?;
        add(l.a("RelatingBuildingElement").href(), l.a("RelatedOpeningElement").href());
    }
    for r in w.ids("IFCRELFILLSELEMENT") {
        let l = w.must(r)?;
        add(l.a("RelatingOpeningElement").href(), l.a("RelatedBuildingElement").href());
    }
    let mut found: Vec<Id> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut todo: Vec<Id> = Vec::new();
    for g in chosen {
        if let Some(id) = w.product_by_guid(g)? {
            todo.push(id);
        }
    }
    while let Some(id) = todo.pop() {
        if !seen.insert(id_key(id)) {
            continue;
        }
        found.push(id);
        todo.extend(down.get(&id_key(id)).cloned().unwrap_or_default());
    }
    let mut guids: Vec<String> = Vec::new();
    for id in &found {
        if let Some(g) = w.guid_of(*id)?.filter(|g| !g.is_empty())
            && !guids.contains(&g)
        {
            guids.push(g);
        }
    }
    Ok((guids, found))
}

/// `writeRecord(w, id, rec)`: one element sheet's record, as the property set keeps it.
pub fn write_record(w: &mut W<'_>, id: &str, rec: &SheetRec) -> R<()> {
    let pj = w.ids("IFCPROJECT").first().copied().ok_or_else(|| JsErr("TypeError: no project".into()))?;
    let mut m = serde_json::Map::new();
    m.insert("only".into(), json!(rec.only));
    m.insert("title".into(), json!(rec.title));
    // a whole number is written without a fraction, as JSON.stringify does
    let num = |x: f64| if x.fract() == 0.0 && x.abs() < 1e15 { json!(x as i64) } else { json!(x) };
    m.insert("down".into(), num(rec.down));
    m.insert("round".into(), num(rec.round));
    if !rec.parts {
        m.insert("parts".into(), J::Bool(false));
    }
    if !rec.axon {
        m.insert("axon".into(), J::Bool(false));
    }
    w.upsert_pset(pj, ELEMENT_SHEET_PSET, &[row(id, "IFCTEXT", P::s(&crate::jsv::stringify(&J::Object(m))))])?;
    Ok(())
}

/// `setAxonAngles(id, changes)`: the angled view's angles typed in its properties (the body of the one undo step) → `{ id, ids }`.
pub fn set_axon_angles(w: &mut W<'_>, id: &str, changes: &J) -> R<J> {
    let rec = read_element_sheets(w)?.into_iter().find(|r| r.id == id).ok_or_else(|| JsErr("model.err.es.gone".into()))?;
    let (down, round) = (angle(changes.get("down"), rec.down, 0.0, 90.0), angle(changes.get("round"), rec.round, -360.0, 360.0));
    write_record(w, id, &SheetRec { down, round, ..rec })?;
    let pj = w.ids("IFCPROJECT").first().copied();
    Ok(json!({ "id": pj, "ids": [] }))
}
