//! family-sketch.js (MW.1536, the JavaScript 0.17.0 `app/family-sketch.js`): relations and dimensions on a family's sketch. The
//! sketch is plain data (`serde_json::Value`): a recipe solid `{ plane, thin, guides, cons }` and its state `{ pts, lit, planes,
//! env }`. Here: reading the stored relations as untrusted data (`read_sketch`), the sketch's entities and what each ref names
//! (`ents`, `ref_kind`, `map_kind`), the relation → solver constraint translation (`to_solver`, `system`), the pinned fields, what a
//! dimension measures (`measure`), a new relation made from picks (`make_con`), the automatic level / upright relations
//! (`level_cons`), and the relations following a point put in or taken out (`remap_insert`, `remap_remove`, `remove_guide`).
//!
//! NOT here: the solver itself (gsolve.js: `solveSystem`, `analyze`), which `solve`, `solve_once`, `info`, `try_con`, `holders` and
//! `drag` run on. A Rust port of it exists in the CadCraft gcons crate, but this crate does not depend on it and its manifest is not
//! this slice's to change. Formula values (`valueOf`, expr.js) and the words (`tr`) are passed in.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Map, Value as J, json};

use crate::js;
use crate::jsv::{get, jnum, num, sval, truthy};

pub const CON_TYPES: [&str; 12] = [
    "dist",
    "radius",
    "angle",
    "align",
    "eqspace",
    "equal",
    "horizontal",
    "vertical",
    "parallel",
    "perpendicular",
    "coincident",
    "tangent",
];
pub const VALUED: [&str; 3] = ["dist", "radius", "angle"];
pub const SK_CONS: usize = 200;
pub const SK_GUIDES: usize = 40;
pub const SK_REFS: usize = 40;
type Pt = [f64; 2];

fn list(v: Option<&J>) -> &[J] {
    match v {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}
fn f64s(v: Option<&J>) -> Vec<f64> {
    list(v).iter().map(|x| num(Some(x))).collect()
}
fn clean(x: f64) -> f64 {
    let r = js::round(x * 1e6) / 1e6;
    if r == 0.0 { 0.0 } else { r }
}
fn s(v: Option<&J>) -> &str {
    v.and_then(J::as_str).unwrap_or("")
}
fn is_valued(t: &str) -> bool {
    VALUED.contains(&t)
}

/// Is `q` a ref string (`v3`, `s2`, `g0`, `g0a`, `au`, `av`, `pl:Name`)?
fn ref_ok(q: &str) -> bool {
    let digits = |t: &str, max: usize| !t.is_empty() && t.len() <= max && t.bytes().all(|b| b.is_ascii_digit());
    if let Some(r) = q.strip_prefix('v').or_else(|| q.strip_prefix('s')) {
        return digits(r, 3);
    }
    if let Some(r) = q.strip_prefix('g') {
        let r = r.strip_suffix('a').or_else(|| r.strip_suffix('b')).unwrap_or(r);
        return digits(r, 2);
    }
    if q == "au" || q == "av" {
        return true;
    }
    if let Some(n) = q.strip_prefix("pl:") {
        let mut ch = n.chars();
        return n.chars().count() <= 40
            && ch.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && ch.all(|c| c.is_ascii_alphanumeric() || c == '_');
    }
    false
}
fn id_ok(q: &str) -> bool {
    q.strip_prefix('c').is_some_and(|r| !r.is_empty() && r.len() <= 5 && r.bytes().all(|b| b.is_ascii_digit()))
}

/// `hasSketch(s)`.
pub fn has_sketch(sk: &J) -> bool {
    !list(get(sk, "cons")).is_empty() || !list(get(sk, "guides")).is_empty()
}
/// `readSketch(s)`: the relations and guides of a recipe solid as untrusted data: what reads is kept.
pub fn read_sketch(sk: &J) -> J {
    let mut out = Map::new();
    let guides: Vec<J> = list(get(sk, "guides"))
        .iter()
        .take(SK_GUIDES)
        .filter(|g| matches!(g, J::Array(a) if a.len() == 4 && a.iter().all(|x| matches!(x, J::Number(n) if n.as_f64().is_some_and(|v| v.is_finite() && v.abs() <= 1e7)))))
        .cloned()
        .collect();
    if !guides.is_empty() {
        out.insert("guides".into(), J::Array(guides));
    }
    let mut cons: Vec<J> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for c in list(get(sk, "cons")).iter().take(SK_CONS) {
        let t = s(get(c, "t"));
        if !c.is_object() || !CON_TYPES.contains(&t) {
            continue;
        }
        let id = match get(c, "id") {
            Some(J::String(i)) if id_ok(i) && !seen.contains(i) => i.clone(),
            _ => continue,
        };
        let r = list(get(c, "r"));
        if r.is_empty() || r.len() > SK_REFS || !r.iter().all(|q| q.as_str().is_some_and(ref_ok)) {
            continue;
        }
        seen.push(id.clone());
        let mut k = Map::new();
        k.insert("id".into(), json!(id));
        k.insert("t".into(), json!(t));
        k.insert("r".into(), J::Array(r.to_vec()));
        if is_valued(t) {
            match get(c, "val") {
                Some(J::Number(n)) if n.as_f64().is_some_and(|v| v.is_finite() && v.abs() <= 1e7) => {
                    k.insert("val".into(), get(c, "val").cloned().unwrap_or(J::Null));
                }
                Some(J::String(v)) if !js::trim(v).is_empty() && v.encode_utf16().count() <= 200 => {
                    k.insert("val".into(), json!(js::trim(v)));
                }
                _ => {
                    if get(c, "show") != Some(&J::Bool(true)) && !truthy(get(c, "show")) {
                        continue;
                    }
                }
            }
        }
        if get(c, "locked") == Some(&J::Bool(true)) {
            k.insert("locked".into(), json!(true));
        }
        if get(c, "show") == Some(&J::Bool(true)) && is_valued(t) {
            k.insert("show".into(), json!(true));
        }
        if let Some(sg) = get(c, "sign").and_then(J::as_f64).filter(|v| *v == 1.0 || *v == -1.0) {
            k.insert("sign".into(), jnum(sg));
        }
        if let Some(d) = get(c, "dirs")
            .filter(|d| matches!(d, J::Array(a) if a.len() == 2 && a.iter().all(|x| x.as_f64().is_some_and(|v| v == 1.0 || v == -1.0))))
        {
            k.insert("dirs".into(), d.clone());
        }
        if let Some(d) =
            get(c, "dir").filter(|d| matches!(d, J::Array(a) if a.len() == 2 && a.iter().all(|x| x.as_f64().is_some_and(f64::is_finite))))
        {
            k.insert("dir".into(), d.clone());
        }
        cons.push(J::Object(k));
    }
    if !cons.is_empty() {
        out.insert("cons".into(), J::Array(cons));
    }
    J::Object(out)
}

/// The planes that show as lines in a sketch on this profile plane: axis 'u' is an upright line u = at, 'v' a level one.
pub fn plane_lines(solid: &J, planes: &J) -> Vec<J> {
    let (au, av) = match s(get(solid, "plane")) {
        "xz" => ("x", "z"),
        "yz" => ("y", "z"),
        _ => ("x", "y"),
    };
    list(Some(planes))
        .iter()
        .filter(|p| s(get(p, "axis")) == au || s(get(p, "axis")) == av)
        .map(|p| json!({"name": get(p, "name"), "axis": if s(get(p, "axis")) == au { "u" } else { "v" }, "at": get(p, "at")}))
        .collect()
}
/// `vref(i)`.
pub fn vref(i: i64) -> String {
    format!("v{i}")
}
fn index_of(q: &str, c: char) -> i64 {
    match q.strip_prefix(c) {
        Some(r) if !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()) => r.parse::<i64>().unwrap_or(-1),
        _ => -1,
    }
}
/// `vindex(q)`: the point a `v<n>` ref names, or -1.
pub fn vindex(q: &str) -> i64 {
    index_of(q, 'v')
}
/// `sindex(q)`: the edge an `s<n>` ref names, or -1.
pub fn sindex(q: &str) -> i64 {
    index_of(q, 's')
}

/// A ref string → the solver's { e, k }.
pub fn fix(q: &str) -> (String, String) {
    if q.starts_with('v') || q.starts_with('s') {
        return ("p".into(), q.to_string());
    }
    if q == "au" || q == "av" || q.starts_with("pl:") {
        return (q.to_string(), "L".into());
    }
    let body = q.strip_prefix('g').unwrap_or("");
    let digits: String = body.chars().take_while(char::is_ascii_digit).collect();
    let tail = &body[digits.len()..];
    (
        format!("g{digits}"),
        if tail == "a" {
            "p1".into()
        } else if tail == "b" {
            "p2".into()
        } else {
            "L".into()
        },
    )
}

/// The sketch's entities by id, in the order the JavaScript made them: the profile `p`, the guides `g<i>`, the origin lines `au`,
/// `av` and the plane lines `pl:<name>`.
pub fn ents(solid: &J, state: &J) -> Vec<(String, J)> {
    let pts = list(get(state, "pts"));
    let segs = pts.len();
    let mut bvar: Vec<usize> = Vec::new();
    for c in list(get(solid, "cons")) {
        let t = s(get(c, "t"));
        if truthy(get(c, "show")) || !(t == "radius" || t == "equal" || t == "tangent") {
            continue;
        }
        for q in list(get(c, "r")) {
            let i = sindex(s(Some(q)));
            if i >= 0 && (i as usize) < segs && truthy(pts[i as usize].get(2)) && !bvar.contains(&(i as usize)) {
                bvar.push(i as usize);
            }
        }
    }
    let mut map: Vec<(String, J)> = Vec::new();
    let mut p = json!({"id": "p", "type": "poly", "closed": !truthy(get(solid, "thin")),
                       "pts": pts.iter().map(|q| json!({"x": q.get(0), "y": q.get(1), "b": if truthy(q.get(2)) { q.get(2).cloned().unwrap_or(J::Null) } else { json!(0) }})).collect::<Vec<_>>()});
    if !bvar.is_empty() {
        p["bvar"] = json!(bvar);
    }
    map.push(("p".into(), p));
    for (i, g) in list(get(solid, "guides")).iter().enumerate() {
        map.push((
            format!("g{i}"),
            json!({"id": format!("g{i}"), "type": "line", "x1": g.get(0), "y1": g.get(1), "x2": g.get(2), "y2": g.get(3)}),
        ));
    }
    let span = 1000.0;
    let mut line = |id: String, axis: &str, at: f64| {
        let e = if axis == "u" {
            json!({"id": id, "type": "line", "x1": jnum(at), "y1": -span, "x2": jnum(at), "y2": span})
        } else {
            json!({"id": id, "type": "line", "x1": -span, "y1": jnum(at), "x2": span, "y2": jnum(at)})
        };
        map.push((id, e));
    };
    line("au".into(), "u", 0.0);
    line("av".into(), "v", 0.0);
    for p in plane_lines(solid, &state.get("planes").cloned().unwrap_or(J::Null)) {
        line(format!("pl:{}", s(get(&p, "name"))), s(get(&p, "axis")), num(get(&p, "at")));
    }
    map
}
fn ent<'a>(map: &'a [(String, J)], id: &str) -> Option<&'a J> {
    map.iter().rev().find(|(k, _)| k == id).map(|(_, v)| v)
}
/// `segCount(e)` of gsolve.js: segments of a polyline (closed ones wrap round).
fn seg_count(e: &J) -> usize {
    let n = list(get(e, "pts")).len();
    if n < 2 {
        0
    } else if get(e, "closed") == Some(&J::Bool(true)) {
        n
    } else {
        n - 1
    }
}
/// `refKind(e, k)` of gsolve.js for the kinds a sketch holds: 'P' point · 'L' straight line · 'R' arc, or None.
pub fn ref_kind(e: &J, k: &str) -> Option<char> {
    match s(get(e, "type")) {
        "line" => {
            if k == "L" {
                Some('L')
            } else if matches!(k, "p1" | "p2" | "mid") {
                Some('P')
            } else {
                None
            }
        }
        "poly" => {
            let (kind, rest) = (k.chars().next()?, &k[1..]);
            if !(kind == 'v' || kind == 's') || rest.is_empty() || rest.len() > 6 || !rest.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let i: usize = rest.parse().ok()?;
            if kind == 'v' {
                return if i < list(get(e, "pts")).len() { Some('P') } else { None };
            }
            if i >= seg_count(e) {
                return None;
            }
            let b = list(get(e, "pts")).get(i).map_or(0.0, |p| or0(get(p, "b")));
            Some(if b.abs() < 1e-12 { 'L' } else { 'R' })
        }
        _ => None,
    }
}
fn or0(v: Option<&J>) -> f64 {
    if truthy(v) { num(v) } else { 0.0 }
}
/// `mapKind(map, q)`.
pub fn map_kind(map: &[(String, J)], q: &str) -> Option<char> {
    let (e, k) = fix(q);
    ref_kind(ent(map, &e)?, &k)
}
/// `kindOfRef(solid, state, q)`.
pub fn kind_of_ref(solid: &J, state: &J, q: &str) -> Option<char> {
    map_kind(&ents(solid, state), q)
}
/// Fields no solve may move: planes, the origin lines, points held by a formula.
pub fn pins(map: &[(String, J)], state: &J) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (id, _) in map {
        if id == "au" || id == "av" || id.starts_with("pl:") {
            for f in ["x1", "y1", "x2", "y2"] {
                out.push(format!("{id}|{f}"));
            }
        }
    }
    for (i, l) in list(get(state, "lit")).iter().enumerate() {
        if !truthy(l.get(0)) {
            out.push(format!("p|{i}x"));
        }
        if !truthy(l.get(1)) {
            out.push(format!("p|{i}y"));
        }
    }
    out
}

/// How one stored relation came out.
#[derive(Debug, Clone, PartialEq)]
pub enum Solved {
    /// a ref it names is gone
    Gone,
    /// its value is not a number the relation can have (the relation's id)
    Bad(String),
    /// the solver's constraint
    Con(J),
}
fn rf(e: &str, k: &str) -> J {
    json!({"e": e, "k": k})
}
fn rf_of(q: &str) -> J {
    let (e, k) = fix(q);
    rf(&e, &k)
}
/// One stored relation → the solver's constraint. `value_of(c)` = valueOf of a number or formula (Err = a formula that does not
/// read: the JavaScript throws); `over` = values to use in place of the relations' own (a walk in steps).
pub fn to_solver(
    c: &J,
    map: &[(String, J)],
    state: &J,
    over: Option<&[(String, f64)]>,
    value_of: &dyn Fn(&J) -> Result<f64, String>,
) -> Result<Solved, String> {
    let r: Vec<&str> = list(get(c, "r")).iter().map(|q| s(Some(q))).collect();
    let kinds: Vec<Option<char>> = r.iter().map(|q| map_kind(map, q)).collect();
    if kinds.iter().any(Option::is_none) {
        return Ok(Solved::Gone);
    }
    let kinds: Vec<char> = kinds.into_iter().flatten().collect();
    let refs: Vec<J> = r.iter().map(|q| rf_of(q)).collect();
    let t = s(get(c, "t"));
    let id = sval(get(c, "id"));
    let sign = if truthy(get(c, "sign")) { get(c, "sign").cloned().unwrap_or(json!(1)) } else { json!(1) };
    let base = |ty: &str, refs: Vec<J>| {
        let mut m = Map::new();
        m.insert("id".into(), json!(id));
        m.insert("locked".into(), json!(truthy(get(c, "locked"))));
        m.insert("sign".into(), sign.clone());
        m.insert("type".into(), json!(ty));
        m.insert("refs".into(), J::Array(refs));
        m
    };
    let pts_n = list(get(state, "pts")).len() as i64;
    let ends = |q: &str| -> Vec<J> {
        let i = sindex(q);
        if i >= 0 {
            return vec![rf("p", &format!("v{i}")), rf("p", &format!("v{}", (i + 1) % pts_n.max(1)))];
        }
        let (e, _) = fix(q);
        vec![rf(&e, "p1"), rf(&e, "p2")]
    };
    let mut value = f64::NAN;
    if is_valued(t) {
        value = match over.and_then(|o| o.iter().find(|(k, _)| *k == id)) {
            Some((_, v)) => *v,
            None => value_of(c)?,
        };
        if !value.is_finite() || (t != "angle" && !(value >= 0.0)) || (t == "radius" && !(value > 0.0)) {
            return Ok(Solved::Bad(id));
        }
    }
    let with_value = |mut m: Map<String, J>| {
        m.insert("value".into(), jnum(value));
        m
    };
    let k0 = kinds.first().copied();
    let k1 = kinds.get(1).copied();
    Ok(Solved::Con(J::Object(match t {
        "dist" => {
            if refs.len() == 1 {
                with_value(base("dist", ends(r[0])))
            } else if k0 == Some('L') && k1 == Some('P') {
                with_value(base("dist", vec![refs[1].clone(), refs[0].clone()]))
            } else {
                with_value(base("dist", refs))
            }
        }
        "radius" => with_value(base("radius", vec![refs[0].clone()])),
        "angle" => {
            let mut m = with_value(base("angle", refs));
            m.insert("dirs".into(), if truthy(get(c, "dirs")) { get(c, "dirs").cloned().unwrap_or(J::Null) } else { json!([1, 1]) });
            m
        }
        "align" => {
            if k0 == Some('P') {
                base("coincident", refs)
            } else {
                base("collinear", vec![refs[1].clone(), refs[0].clone()])
            }
        }
        "eqspace" => {
            let mut m = base("eqspace", refs);
            m.insert("dir".into(), if truthy(get(c, "dir")) { get(c, "dir").cloned().unwrap_or(J::Null) } else { json!([1, 0]) });
            m
        }
        "coincident" => base("coincident", if k0 == Some('P') { refs } else { vec![refs[1].clone(), refs[0].clone()] }),
        "tangent" => {
            let l = if k0 == Some('L') { 0 } else { 1 };
            let (line, arc) = (r[l], r[1 - l]);
            let (i, j, n) = (sindex(line), sindex(arc), pts_n);
            let open = ent(map, "p").is_some_and(|p| get(p, "closed") == Some(&J::Bool(false)));
            let mut joint: Option<i64> = None;
            if i >= 0 && j >= 0 {
                joint = if (i + 1) % n == j && !(open && j == 0) {
                    Some(j)
                } else if (j + 1) % n == i && !(open && i == 0) {
                    Some(i)
                } else {
                    None
                };
            }
            let mut rs = vec![refs[l].clone(), refs[1 - l].clone()];
            if let Some(jn) = joint {
                rs.push(rf("p", &format!("v{jn}")));
            }
            base("tangent", rs)
        }
        other => base(other, refs),
    })))
}
/// `system(solid, state, override)`: the constraints the solver gets, the relations that failed and the pinned fields.
pub fn system(solid: &J, state: &J, over: Option<&[(String, f64)]>, value_of: &dyn Fn(&J) -> Result<f64, String>) -> J {
    let map = ents(solid, state);
    let (mut cons, mut failed): (Vec<J>, Vec<J>) = (vec![], vec![]);
    for c in list(get(solid, "cons")) {
        if truthy(get(c, "show")) {
            continue;
        }
        match to_solver(c, &map, state, over, value_of) {
            Err(_) => failed.push(get(c, "id").cloned().unwrap_or(J::Null)),
            Ok(Solved::Gone) => {}
            Ok(Solved::Bad(id)) => failed.push(json!(id)),
            Ok(Solved::Con(k)) => cons.push(k),
        }
    }
    json!({"cons": cons, "failed": failed, "pinned": pins(&map, state)})
}
/// The value of a relation that is a number: the formula reader (expr.js) is the host's.
pub fn number_value(c: &J) -> Result<f64, String> {
    match get(c, "val") {
        Some(J::Number(n)) => Ok(n.as_f64().unwrap_or(f64::NAN)),
        _ => Err("formula".into()),
    }
}

/// Level and upright edges and guides are kept so from the first relation of a sketch on.
pub fn level_cons(solid: &J, state: &J) -> Vec<J> {
    if !list(get(solid, "cons")).is_empty() {
        return vec![];
    }
    let mut out: Vec<J> = Vec::new();
    let mut n = 1;
    let mut add = |r: String, du: f64, dv: f64| {
        if dv.abs() < 1e-9 && du.abs() > 1e-9 {
            out.push(json!({"id": format!("c{n}"), "t": "horizontal", "r": [r]}));
            n += 1;
        } else if du.abs() < 1e-9 && dv.abs() > 1e-9 {
            out.push(json!({"id": format!("c{n}"), "t": "vertical", "r": [r]}));
            n += 1;
        }
    };
    let pts = list(get(state, "pts"));
    for (i, p) in pts.iter().enumerate() {
        let q = &pts[(i + 1) % pts.len()];
        if !truthy(p.get(2)) && !(truthy(get(solid, "thin")) && i == pts.len() - 1) {
            add(format!("s{i}"), num(q.get(0)) - num(p.get(0)), num(q.get(1)) - num(p.get(1)));
        }
    }
    for (i, g) in list(get(solid, "guides")).iter().enumerate() {
        add(format!("g{i}"), num(g.get(2)) - num(g.get(0)), num(g.get(3)) - num(g.get(1)));
    }
    out
}

fn len2(a: Pt, b: Pt) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn pt2(v: Option<&J>) -> Pt {
    [num(v.and_then(|x| x.get(0))), num(v.and_then(|x| x.get(1)))]
}
/// One side of a `measure`: a point, or a line (with its arc's bulge).
enum At {
    P(Pt),
    L([Pt; 2], f64),
}
fn at_of(map: &[(String, J)], q: &str) -> Option<At> {
    let (e, k) = fix(q);
    let ent = ent(map, &e)?;
    if s(get(ent, "type")) == "line" {
        let a = [num(get(ent, "x1")), num(get(ent, "y1"))];
        let b = [num(get(ent, "x2")), num(get(ent, "y2"))];
        return Some(match k.as_str() {
            "p1" => At::P(a),
            "p2" => At::P(b),
            _ => At::L([a, b], f64::NAN),
        });
    }
    let i: usize = k[1..].parse().ok()?;
    let ps = list(get(ent, "pts"));
    let a = ps.get(i)?;
    let b = &ps[(i + 1) % ps.len()];
    let pa = [num(get(a, "x")), num(get(a, "y"))];
    if k.starts_with('v') {
        return Some(At::P(pa));
    }
    Some(At::L([pa, [num(get(b, "x")), num(get(b, "y"))]], or0(get(a, "b"))))
}
/// What a dimension measures on the points as they are (mm or degrees), or None.
pub fn measure(solid: &J, state: &J, c: &J) -> Option<f64> {
    let map = ents(solid, state);
    let mut g: Vec<At> = Vec::new();
    for q in list(get(c, "r")) {
        g.push(at_of(&map, s(Some(q)))?);
    }
    let sd = |p: Pt, l: &[Pt; 2]| {
        let (a, b) = (l[0], l[1]);
        let ln = len2(a, b);
        ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / (if ln != 0.0 { ln } else { 1.0 })
    };
    let t = s(get(c, "t"));
    if t == "radius" {
        return match g.first()? {
            At::L(l, b) if truthy(Some(&jnum(*b))) && !b.is_nan() => Some((len2(l[0], l[1]) / (2.0 * (2.0 * b.atan()).sin())).abs()),
            _ => None,
        };
    }
    if t == "angle" {
        let (At::L(l0, _), At::L(l1, _)) = (g.first()?, g.get(1)?) else { return None };
        let dirs = f64s(get(c, "dirs"));
        let (s1, s2) = if truthy(get(c, "dirs")) {
            (dirs.first().copied().unwrap_or(f64::NAN), dirs.get(1).copied().unwrap_or(f64::NAN))
        } else {
            (1.0, 1.0)
        };
        let u = [(l0[1][0] - l0[0][0]) * s1, (l0[1][1] - l0[0][1]) * s1];
        let v = [(l1[1][0] - l1[0][0]) * s2, (l1[1][1] - l1[0][1]) * s2];
        return Some((u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs() * 180.0 / std::f64::consts::PI);
    }
    if g.len() == 1 {
        return match &g[0] {
            At::L(l, _) => Some(len2(l[0], l[1])),
            At::P(_) => None,
        };
    }
    match (&g[0], &g[1]) {
        (At::P(a), At::P(b)) => Some(len2(*a, *b)),
        (At::P(p), At::L(l, _)) => Some(sd(*p, l).abs()),
        (At::L(l, _), At::P(p)) => Some(sd(*p, l).abs()),
        (At::L(a, _), At::L(b, _)) => Some(sd(b[0], a).abs()),
    }
}

fn seg_of(map: &[(String, J)], q: &str) -> [Pt; 2] {
    let (e, k) = fix(q);
    let Some(en) = ent(map, &e) else { return [[f64::NAN; 2]; 2] };
    if s(get(en, "type")) == "line" {
        return [[num(get(en, "x1")), num(get(en, "y1"))], [num(get(en, "x2")), num(get(en, "y2"))]];
    }
    let i: usize = k[1..].parse().unwrap_or(0);
    let ps = list(get(en, "pts"));
    let (a, b) = (ps.get(i), ps.get((i + 1) % ps.len().max(1)));
    [
        [num(a.and_then(|p| get(p, "x"))), num(a.and_then(|p| get(p, "y")))],
        [num(b.and_then(|p| get(p, "x"))), num(b.and_then(|p| get(p, "y")))],
    ]
}
fn point_of(map: &[(String, J)], q: &str) -> Pt {
    let (e, k) = fix(q);
    let Some(en) = ent(map, &e) else { return [f64::NAN; 2] };
    if s(get(en, "type")) == "line" {
        return if k == "p2" { [num(get(en, "x2")), num(get(en, "y2"))] } else { [num(get(en, "x1")), num(get(en, "y1"))] };
    }
    let p = list(get(en, "pts")).get(k[1..].parse::<usize>().unwrap_or(usize::MAX));
    [num(p.and_then(|x| get(x, "x"))), num(p.and_then(|x| get(x, "y")))]
}
fn side(p: Pt, l: [Pt; 2]) -> f64 {
    let (a, b) = (l[0], l[1]);
    if (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) < 0.0 { -1.0 } else { 1.0 }
}
fn sign_or1(v: f64) -> f64 {
    let v = if v != 0.0 && !v.is_nan() { v } else { 1.0 };
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        v
    }
}
fn is_ref(q: &str) -> bool {
    q == "au" || q == "av" || q.starts_with("pl:")
}

/// The parts of a new relation that come from the picks as they stand now (signs, directions, the measured value), or None
/// when the relation does not fit what was picked. → { id: '', t, r, sign?, dirs?, dir?, val? }
pub fn make_con(solid: &J, state: &J, t: &str, refs: &[String]) -> Option<J> {
    let map = ents(solid, state);
    let kinds: Option<Vec<char>> = refs.iter().map(|q| map_kind(&map, q)).collect();
    let kinds = kinds?;
    let mut uniq: Vec<&String> = Vec::new();
    for q in refs {
        if !uniq.contains(&q) {
            uniq.push(q);
        }
    }
    if !CON_TYPES.contains(&t) || uniq.len() != refs.len() {
        return None;
    }
    let n = kinds.len();
    let is = |w: &[char]| n == w.len() && w.iter().zip(&kinds).all(|(a, b)| a == b);
    let mut r: Vec<String> = refs.to_vec();
    let mut c = Map::new();
    c.insert("id".into(), json!(""));
    c.insert("t".into(), json!(t));
    if t == "dist" && is(&['L', 'L']) {
        let dir = |q: &str| {
            let sg = seg_of(&map, q);
            [sg[1][0] - sg[0][0], sg[1][1] - sg[0][1]]
        };
        let (u, v) = (dir(&refs[0]), dir(&refs[1]));
        if (u[0] * v[1] - u[1] * v[0]).abs() > 1e-6 * u[0].hypot(u[1]) * v[0].hypot(v[1]) {
            return None;
        }
    }
    let okay = match t {
        "dist" => is(&['L']) || is(&['P', 'P']) || is(&['P', 'L']) || is(&['L', 'P']) || is(&['L', 'L']),
        "radius" => is(&['R']),
        "angle" => is(&['L', 'L']),
        "align" => is(&['P', 'L']) || is(&['L', 'P']) || is(&['L', 'L']),
        "eqspace" => n >= 3 && kinds.iter().all(|k| *k == 'P' || *k == 'L'),
        "equal" => is(&['L', 'L']) || is(&['R', 'R']),
        "horizontal" | "vertical" => is(&['L']) || is(&['P', 'P']),
        "parallel" | "perpendicular" => is(&['L', 'L']),
        "coincident" => is(&['P', 'P']) || is(&['P', 'L']) || is(&['L', 'P']) || is(&['P', 'R']) || is(&['R', 'P']),
        "tangent" => is(&['L', 'R']) || is(&['R', 'L']),
        _ => false,
    };
    if !okay {
        return None;
    }
    c.insert("r".into(), json!(r));
    if t == "align" {
        if kinds[0] == 'P' {
        } else if kinds[1] == 'P' {
            r = vec![r[1].clone(), r[0].clone()];
        } else if is_ref(&r[0]) || !is_ref(&r[1]) {
            r = vec![r[1].clone(), r[0].clone()];
        }
        c.insert("r".into(), json!(r));
    }
    if t == "dist" {
        if is(&['L', 'P']) {
            r = vec![r[1].clone(), r[0].clone()];
        }
        if is(&['L', 'L']) && is_ref(&r[1]) && !is_ref(&r[0]) {
            r = vec![r[1].clone(), r[0].clone()];
        }
        c.insert("r".into(), json!(r));
        if r.len() == 2 {
            let k: Vec<Option<char>> = r.iter().map(|q| map_kind(&map, q)).collect();
            if k[0] == Some('P') && k[1] == Some('L') {
                c.insert("sign".into(), jnum(side(point_of(&map, &r[0]), seg_of(&map, &r[1]))));
            } else if k[0] == Some('L') {
                c.insert("sign".into(), jnum(side(seg_of(&map, &r[1])[0], seg_of(&map, &r[0]))));
            }
        }
    }
    if t == "angle" {
        let (a, b) = (seg_of(&map, &r[0]), seg_of(&map, &r[1]));
        let mut best: Option<(f64, usize, usize)> = None;
        for i in 0..2 {
            for j in 0..2 {
                let d = len2(a[i], b[j]);
                if best.is_none_or(|bb| d < bb.0 - 1e-9) {
                    best = Some((d, i, j));
                }
            }
        }
        let (_, bi, bj) = best?;
        let dirs = [if bi != 0 { -1.0 } else { 1.0 }, if bj != 0 { -1.0 } else { 1.0 }];
        let u = [(a[1][0] - a[0][0]) * dirs[0], (a[1][1] - a[0][1]) * dirs[0]];
        let v = [(b[1][0] - b[0][0]) * dirs[1], (b[1][1] - b[0][1]) * dirs[1]];
        c.insert("dirs".into(), json!([dirs[0], dirs[1]]));
        c.insert("sign".into(), json!(if u[0] * v[1] - u[1] * v[0] < 0.0 { -1 } else { 1 }));
    }
    if t == "eqspace" {
        let mid = |q: &str, k: char| -> Pt {
            if k == 'P' {
                point_of(&map, q)
            } else {
                let sg = seg_of(&map, q);
                [(sg[0][0] + sg[1][0]) / 2.0, (sg[0][1] + sg[1][1]) / 2.0]
            }
        };
        let li = kinds.iter().position(|k| *k == 'L');
        let d: Pt = match li {
            Some(i) => {
                let sg = seg_of(&map, &r[i]);
                [-(sg[1][1] - sg[0][1]), sg[1][0] - sg[0][0]]
            }
            None => {
                let a = point_of(&map, &r[0]);
                let far = r
                    .iter()
                    .map(|q| point_of(&map, q))
                    .fold(a, |m, p| if (p[0] - a[0]).hypot(p[1] - a[1]) > (m[0] - a[0]).hypot(m[1] - a[1]) { p } else { m });
                [far[0] - a[0], far[1] - a[1]]
            }
        };
        let l = d[0].hypot(d[1]);
        let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
        let (sx, sy) = (sign_or1(d[0]), sign_or1(d[1]));
        let dir = if d[0].abs() >= d[1].abs() {
            [clean(d[0] / l * sx), clean(d[1] / l * sx)]
        } else {
            [clean(d[0] / l * sy), clean(d[1] / l * sy)]
        };
        let pos = |q: &str| {
            let k = map_kind(&map, q).unwrap_or('P');
            let m = mid(q, k);
            m[0] * dir[0] + m[1] * dir[1]
        };
        let mut sorted = r.clone();
        sorted.sort_by(|a, b| (pos(a) - pos(b)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        c.insert("dir".into(), json!([jnum(dir[0]), jnum(dir[1])]));
        c.insert("r".into(), json!(sorted));
    }
    if is_valued(t) {
        let m = measure(solid, state, &J::Object(c.clone()))?;
        c.insert("val".into(), jnum(clean(m)));
    }
    Some(J::Object(c))
}

/// Point put after point i (n points before): refs move along; a length on the split edge becomes the two ends' distance.
/// `open` (MW.1802): a line has no segment from its last point back.
pub fn remap_insert(cons: &[J], i: i64, n: i64, open: bool) -> Vec<J> {
    let shift = |q: &str| -> String {
        let (v, sg) = (vindex(q), sindex(q));
        if v >= 0 {
            vref(if v > i { v + 1 } else { v })
        } else if sg >= 0 {
            format!("s{}", if sg > i { sg + 1 } else { sg })
        } else {
            q.to_string()
        }
    };
    cons.iter()
        .map(|c| {
            let r = list(get(c, "r"));
            let mut o = c.as_object().cloned().unwrap_or_default();
            if s(get(c, "t")) == "dist" && r.len() == 1 && sindex(s(r.first())) == i {
                o.insert("r".into(), json!([vref(i), vref(if !open && i + 2 > n { 0 } else { i + 2 })]));
            } else {
                o.insert("r".into(), J::Array(r.iter().map(|q| json!(shift(s(Some(q))))).collect()));
            }
            J::Object(o)
        })
        .collect()
}
/// Point i taken out (n points before): the relations on it, and on the two edges that met there, go. → (kept, gone)
pub fn remap_remove(cons: &[J], i: i64, n: i64, open: bool) -> (Vec<J>, Vec<J>) {
    let before = if open { i - 1 } else { (i - 1 + n) % n };
    let (mut out, mut gone) = (Vec::new(), Vec::new());
    for c in cons {
        let r = list(get(c, "r"));
        if r.iter().any(|q| {
            let q = s(Some(q));
            vindex(q) == i || sindex(q) == i || (before >= 0 && sindex(q) == before)
        }) {
            gone.push(c.clone());
            continue;
        }
        let mut o = c.as_object().cloned().unwrap_or_default();
        o.insert(
            "r".into(),
            J::Array(
                r.iter()
                    .map(|q| {
                        let q = s(Some(q));
                        let (v, sg) = (vindex(q), sindex(q));
                        json!(if v > i {
                            vref(v - 1)
                        } else if sg > i {
                            format!("s{}", sg - 1)
                        } else {
                            q.to_string()
                        })
                    })
                    .collect(),
            ),
        );
        out.push(J::Object(o));
    }
    (out, gone)
}
fn guide_ref(q: &str) -> Option<(i64, String)> {
    let body = q.strip_prefix('g')?;
    let digits: String = body.chars().take_while(char::is_ascii_digit).collect();
    let tail = &body[digits.len()..];
    if digits.is_empty() || !(tail.is_empty() || tail == "a" || tail == "b") {
        return None;
    }
    Some((digits.parse().ok()?, tail.to_string()))
}
/// A guide taken out: its relations go, later guides move down. → { guides, cons, gone }
pub fn remove_guide(solid: &J, g: i64) -> J {
    let (mut cons, mut gone): (Vec<J>, Vec<J>) = (vec![], vec![]);
    for c in list(get(solid, "cons")) {
        let r = list(get(c, "r"));
        if r.iter().any(|q| guide_ref(s(Some(q))).is_some_and(|m| m.0 == g)) {
            gone.push(c.clone());
            continue;
        }
        let mut o = c.as_object().cloned().unwrap_or_default();
        o.insert(
            "r".into(),
            J::Array(
                r.iter()
                    .map(|q| {
                        let q = s(Some(q));
                        match guide_ref(q) {
                            Some((n, tail)) if n > g => json!(format!("g{}{}", n - 1, tail)),
                            _ => json!(q),
                        }
                    })
                    .collect(),
            ),
        );
        cons.push(J::Object(o));
    }
    let guides: Vec<J> = list(get(solid, "guides")).iter().enumerate().filter(|(i, _)| *i as i64 != g).map(|(_, x)| x.clone()).collect();
    json!({"guides": guides, "cons": cons, "gone": gone})
}
/// `conName(c, env)`: a relation in words: "dimension W (600)", "angle 60°". `tr` = the catalog (`fam.sk.t.<type>`), `value_of` reads
/// a formula against `env` (None: no environment, so no value in brackets).
pub fn con_name(c: &J, has_env: bool, tr: &dyn Fn(&str) -> String, value_of: &dyn Fn(&J) -> Result<f64, String>) -> String {
    let t = s(get(c, "t"));
    let ty = tr(&format!("fam.sk.t.{t}"));
    if !is_valued(t) || get(c, "val").is_none() {
        return ty;
    }
    let unit = if t == "angle" { "°" } else { "" };
    if let Some(J::Number(v)) = get(c, "val") {
        return format!("{ty} {}{unit}", js::num_str(clean(v.as_f64().unwrap_or(f64::NAN))));
    }
    let now = if has_env { value_of(c).ok().map(clean) } else { None };
    format!("{ty} {}{}", sval(get(c, "val")), now.map_or(String::new(), |v| format!(" ({}{unit})", js::num_str(v))))
}
/// `conNames(cons, ids, env)`: the named relations in words, joined by ", ".
pub fn con_names(
    cons: &[J],
    ids: &[String],
    has_env: bool,
    tr: &dyn Fn(&str) -> String,
    value_of: &dyn Fn(&J) -> Result<f64, String>,
) -> String {
    ids.iter()
        .filter_map(|id| cons.iter().find(|c| s(get(c, "id")) == id))
        .map(|c| con_name(c, has_env, tr, value_of))
        .collect::<Vec<_>>()
        .join(", ")
}
