//! analytical-ifc.js — the analytical model inside the IFC file (0.14 MW.388, 0.15 MW.634). The frame model the panel
//! shows (`cc-detail`'s `frame_model`, a JSON value) is written as the structural analysis records of IFC4 and read
//! back from them:
//!
//! - an `IfcStructuralAnalysisModel` "CadCraft analytical model" (LOADING_3D) with its members and connections
//!   grouped to it; an `IfcStructuralPointConnection` per node (a support's held degrees of freedom, and its springs,
//!   as an `IfcBoundaryNodeCondition`), an `IfcStructuralCurveMember` per member joined to its two connections by
//!   `IfcRelConnectsStructuralMember` (its released actions as the boundary condition), an `IfcStructuralSurfaceMember`
//!   per plate, `IfcRelAssignsToProduct` to the beam, column, slab or wall they came from;
//! - an `IfcStructuralLoadCase` per case, an `IfcStructuralLoadGroup` LOAD_COMBINATION per combination, and the loads
//!   as `IfcStructuralPointAction` / `CurveAction` / `PlanarAction`.
//!
//! [`write_analytical_ifc`] / [`remove_analytical_ifc`] are the ops (one journal, one undo step: [`OpResult`]),
//! [`read_analytical_ifc`] reads them back (a file with none → `None`), [`analytical_ifc_info`] counts them,
//! [`settings_from_file`] / [`frame_from_file`] turn what was read into the panel's settings and a frame to run.
//! A load kind the reader does not know is listed in `left_out`, never invented. Everything read from a file is
//! hostile: where the JavaScript would throw on a malformed line this reads as an error, not a panic.

use std::collections::{HashMap, HashSet};

use cc_detail::frame_concrete::diaphragms_of;
use cc_detail::frame_model::{FORMAT, VERSION, clean_frame, expand_totals, total_lines};
use cc_detail::plate_bim::floor_load_cases;
use cc_detail::plate_fem::plate_axes;
use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::ops::OpResult;
use crate::draw::writer::{Row, W, row};
use crate::js::num_str;
use crate::wapi::{Api, JV, Line, P};

pub const MODEL_NAME: &str = "CadCraft analytical model";
pub const AN_PSET: &str = "CadCraft_Analytical";
pub const CHOICE_PSET: &str = "CadCraft_AnalysisRecords";
const AX: [&str; 3] = ["X", "Y", "Z"];

fn terr<T>(what: &str) -> R<T> {
    Err(JsErr(format!("TypeError: {what}")))
}
fn jnum(x: f64) -> J {
    serde_json::Number::from_f64(x).map_or(J::Null, J::Number)
}
fn jstr(v: &J, k: &str) -> String {
    match v.get(k) {
        Some(J::String(s)) => s.clone(),
        Some(J::Null) | None => String::new(),
        Some(x) => x.to_string(),
    }
}
fn jf(v: &J, k: &str) -> f64 {
    v.get(k).and_then(J::as_f64).unwrap_or(f64::NAN)
}
fn jarr<'v>(v: &'v J, k: &str) -> &'v [J] {
    v.get(k).and_then(J::as_array).map_or(&[], Vec::as_slice)
}
/// `x || 0` of a number.
fn or0(x: f64) -> f64 {
    if x != 0.0 && !x.is_nan() { x } else { 0.0 }
}

/// `api.GetLine(mid, h.value, false)` for a handle; anything else is null.
fn ln(api: &Api, h: Option<&JV>) -> R<Option<Line>> {
    match h {
        Some(JV::H(n)) if *n > 0.0 => api.line(*n),
        _ => Ok(None),
    }
}
fn ln_id(api: &Api, id: Option<f64>) -> R<Option<Line>> {
    match id {
        Some(n) if n > 0.0 => api.line(n),
        _ => Ok(None),
    }
}
/// `(line.X || [])`: a missing or null attribute is empty; anything else that is not a list throws.
fn list<'l>(l: &'l Line, name: &str) -> R<&'l [JV]> {
    match l.get(name) {
        None | Some(JV::Null) => Ok(&[]),
        Some(JV::L(v)) => Ok(v),
        Some(_) => terr("is not iterable"),
    }
}
/// `isH(v)`
fn is_h(v: &JV) -> bool {
    matches!(v, JV::H(_))
}
/// `val(p.Name)` as the JS object key it becomes.
fn key_of(v: &JV) -> String {
    v.val().string()
}
/// `String(val(x) ?? '')`
fn string_or_empty(v: &JV) -> String {
    match v.val() {
        P::Null | P::Undef => String::new(),
        p => p.string(),
    }
}
/// `ids(api, mid, name)` in file order.
fn ids(api: &Api, up: &str) -> Vec<Id> {
    api.ids(up, false)
}
fn upper_type(api: &Api, id: Id) -> String {
    api.f.ty(id).map(str::to_ascii_uppercase).unwrap_or_default()
}

// ------------------------------------------------------------------------------------------- what the project keeps

/// `{ source: '' | 'beams' | 'records', settings: JSON text or '' }` kept on the project (untrusted).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub source: String,
    pub settings: String,
}

/// `readRecordsChoice(W, api, mid)`.
pub fn read_records_choice(api: &Api) -> R<Choice> {
    let mut out = Choice::default();
    let Some(proj) = ids(api, "IFCPROJECT").first().copied() else { return Ok(out) };
    for rid in ids(api, "IFCRELDEFINESBYPROPERTIES") {
        let r = api.must(rid)?;
        if !r.a("RelatedObjects").hrefs().iter().any(|o| id_key(*o) == id_key(proj)) {
            continue;
        }
        let ps = ln(api, Some(r.a("RelatingPropertyDefinition")))?;
        if ps.as_ref().map(|p| p.a("Name").val()).and_then(|n| n.as_str().map(|s| s.into_owned())).as_deref() != Some(CHOICE_PSET) {
            continue;
        }
        let Some(ps) = ps else { continue };
        for h in list(&ps, "HasProperties")? {
            let Some(p) = ln(api, Some(h))? else { return terr("Cannot read properties of null (reading 'Name')") };
            let name = p.a("Name").val();
            let v = string_or_empty(p.a("NominalValue"));
            if name.as_str().as_deref() == Some("Source") && (v == "beams" || v == "records") {
                out.source = v.clone();
            }
            if name.as_str().as_deref() == Some("Settings") {
                out.settings = v;
            }
        }
    }
    Ok(out)
}

/// `putRecordsChoice(w, { source, settings })`, inside an op: keep the answer and the records' own settings on the project.
pub fn put_records_choice(w: &mut W<'_>, c: &Choice) -> R<()> {
    if let Some(proj) = w.ids("IFCPROJECT").first().copied() {
        let rows: Vec<Row> = vec![row("Source", "IFCLABEL", P::s(&c.source)), row("Settings", "IFCTEXT", P::s(&c.settings))];
        w.upsert_pset(proj, CHOICE_PSET, &rows)?;
    }
    Ok(())
}
fn clear_records_choice(w: &mut W<'_>) -> R<()> {
    let c = read_records_choice(w.api)?;
    if !c.source.is_empty() || !c.settings.is_empty() {
        put_records_choice(w, &Choice::default())?;
    }
    Ok(())
}

/// `ours(api, mid, W)`: the analysis models this file wrote (by name).
fn ours(api: &Api) -> R<Vec<Id>> {
    let mut out = Vec::new();
    for id in ids(api, "IFCSTRUCTURALANALYSISMODEL") {
        let l = api.must(id)?;
        if l.a("Name").val().as_str().as_deref() == Some(MODEL_NAME) {
            out.push(id);
        }
    }
    Ok(out)
}

/// `zSign(P)`: +1 or −1: the normal of the outline as written (its corners in order, the file's own z of that surface)
/// against the plate's own z of the solver.
pub fn z_sign(p: &[[f64; 3]; 4]) -> f64 {
    let d = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let e = d(p[2], p[0]);
    let f = d(p[3], p[1]);
    let ez = plate_axes(p).ez;
    if (e[1] * f[2] - e[2] * f[1]) * ez[0] + (e[2] * f[0] - e[0] * f[2]) * ez[1] + (e[0] * f[1] - e[1] * f[0]) * ez[2] < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// `forceUnitN(api, mid, W)`: N per force unit of the file (N when it states none).
pub fn force_unit_n(api: &Api) -> R<f64> {
    for id in ids(api, "IFCSIUNIT") {
        let u = api.must(id)?;
        if u.a("UnitType").val().as_str().as_deref() == Some("FORCEUNIT") {
            let k = u.a("Prefix").val();
            return Ok(match k.as_str().as_deref() {
                Some("KILO") => 1e3,
                Some("MEGA") => 1e6,
                Some("GIGA") => 1e9,
                Some("HECTO") => 100.0,
                Some("DECA") => 10.0,
                Some("MILLI") => 1e-3,
                _ => 1.0,
            });
        }
    }
    Ok(1.0)
}

const COND_KEYS: [&str; 6] = [
    "TranslationalStiffnessX",
    "TranslationalStiffnessY",
    "TranslationalStiffnessZ",
    "RotationalStiffnessX",
    "RotationalStiffnessY",
    "RotationalStiffnessZ",
];
/// `x === true || x === 'T' || x === '.T.'`
fn is_held(x: &P) -> bool {
    match x {
        P::Bool(b) => *b,
        P::Str(s) => matches!(&*s.lossy(), "T" | ".T."),
        _ => false,
    }
}

/// `flagsOf(api, mid, ref, held)`: a boundary condition → six booleans (held / free), or None.
pub fn flags_of(api: &Api, r: &JV) -> R<Option<[bool; 6]>> {
    if !is_h(r) {
        return Ok(None);
    }
    let Some(c) = ln(api, Some(r))? else { return terr("Cannot read properties of null") };
    let mut out = [false; 6];
    for (i, k) in COND_KEYS.iter().enumerate() {
        out[i] = match c.get(k) {
            None | Some(JV::Null) => false,
            Some(v) => {
                let x = v.val();
                is_held(&x) || matches!(x, P::Num(n) if n > 0.0)
            }
        };
    }
    Ok(Some(out))
}

/// A boundary condition → `fix` (TRUE = held) and `k`: the stiffness in N/mm and N·mm/rad (0 = none).
#[derive(Clone, Debug, PartialEq)]
pub struct Spring {
    pub fix: [bool; 6],
    pub k: [f64; 6],
}

/// `springsOf(api, mid, ref, unit, fN)`
pub fn springs_of(api: &Api, r: &JV, unit: f64, f_n: f64) -> R<Option<Spring>> {
    if !is_h(r) {
        return Ok(None);
    }
    let Some(c) = ln(api, Some(r))? else { return terr("Cannot read properties of null") };
    let mut s = Spring { fix: [false; 6], k: [0.0; 6] };
    for (i, key) in COND_KEYS.iter().enumerate() {
        let x = match c.get(key) {
            None | Some(JV::Null) => P::Bool(false),
            Some(v) => v.val(),
        };
        s.fix[i] = is_held(&x);
        s.k[i] = match x {
            P::Num(n) if n > 0.0 => {
                if i < 3 {
                    n * f_n / unit
                } else {
                    n * f_n * unit
                }
            }
            _ => 0.0,
        };
    }
    Ok(Some(s))
}

/// `ourIds(w)`: our records' ids: the analysis model and everything grouped to it.
pub fn our_ids(w: &W<'_>) -> R<Vec<Id>> {
    let api: &Api = w.api;
    let models = ours(api)?;
    let mut all: Vec<Id> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut add = |all: &mut Vec<Id>, id: Id| {
        if seen.insert(id_key(id)) {
            all.push(id);
        }
    };
    for m in &models {
        add(&mut all, *m);
    }
    for rid in ids(api, "IFCRELASSIGNSTOGROUP") {
        let l = api.must(rid)?;
        if l.a("RelatingGroup").href().is_some_and(|g| models.iter().any(|m| id_key(*m) == id_key(g))) {
            for h in l.a("RelatedObjects").hrefs() {
                add(&mut all, h);
            }
        }
    }
    let mut groups: HashSet<u64> = HashSet::new();
    for m0 in &models {
        let l = api.must(*m0)?;
        for h in list(&l, "LoadedBy")? {
            if let Some(g) = h.href() {
                groups.insert(id_key(g));
                add(&mut all, g);
            }
        }
    }
    for rid in ids(api, "IFCRELASSIGNSTOGROUP") {
        let l = api.must(rid)?; // the actions of our cases
        if l.a("RelatingGroup").href().is_some_and(|g| groups.contains(&id_key(g))) {
            for h in l.a("RelatedObjects").hrefs() {
                add(&mut all, h);
            }
        }
    }
    Ok(all)
}

// ------------------------------------------------------------------------------------------------------------- ops

/// `removeAnalyticalIfc()` inside a running op: our records go (and the choice kept on the project is cleared).
pub fn remove_analytical_ifc_in(w: &mut W<'_>) -> R<(Option<Id>, Vec<Id>)> {
    clear_records_choice(w)?;
    let list = our_ids(w)?;
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok((Some(list.first().copied().unwrap_or(0.0)), list))
}

/// `removeAnalyticalIfc()`: an op that takes our records out (one change, one undo step).
pub fn remove_analytical_ifc(api: &mut Api) -> R<OpResult> {
    let mut w = W::new(api)?;
    let ((id, ids), journal) = w.run(remove_analytical_ifc_in)?;
    Ok(OpResult { journal, id, ids, made: Vec::new() })
}

/// `w.byGuid(g) || w.productByGuid?.(g)`: any product by its GlobalId (the map is made on the first call; the last
/// product of a GlobalId wins).
fn product_by_guid(w: &mut W<'_>, any: &mut Option<HashMap<String, Id>>, guid: &str) -> R<Option<Id>> {
    if guid.is_empty() {
        return Ok(None);
    }
    if let Some(id) = w.by_guid(guid)? {
        return Ok(Some(id));
    }
    if any.is_none() {
        let mut m = HashMap::new();
        for id in w.api.ids("IFCPRODUCT", true) {
            if let Some(g) = w.guid_of(id)?.filter(|g| !g.is_empty()) {
                m.insert(g, id);
            }
        }
        *any = Some(m);
    }
    Ok(any.as_ref().and_then(|m| m.get(guid).copied()))
}

/// What a write of the analytical model made.
#[derive(Clone, Debug, Default)]
pub struct Written {
    pub id: Id,
    /// load kinds not written, known once the op has run: `{ kind, case }`
    pub left_out: Vec<J>,
}

fn kind_action(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "dead" => ("PERMANENT_G", "DEAD_LOAD_G"),
        "live" | "roof" => ("VARIABLE_Q", "LIVE_LOAD_Q"),
        "wind" => ("VARIABLE_Q", "WIND_W"),
        "snow" => ("VARIABLE_Q", "SNOW_S"),
        "seismic" => ("EXTRAORDINARY_A", "EARTHQUAKE_E"),
        _ => ("NOTDEFINED", "NOTDEFINED"),
    }
}
/// `String(id).replace(/\.\d+$/, '')`
fn strip_piece(id: &str) -> String {
    if let Some(dot) = id.rfind('.')
        && dot + 1 < id.len()
        && id[dot + 1..].bytes().all(|b| b.is_ascii_digit())
    {
        return id[..dot].to_string();
    }
    id.to_string()
}
fn h(id: Id) -> JV {
    JV::H(id)
}
fn hs(ids: &[Id]) -> JV {
    JV::L(ids.iter().map(|i| h(*i)).collect())
}

/// `writeAnalyticalIfc(frame)` inside a running op: `frame` = `{ model }`, `gid_of` = `frame.gidOf`, when it has one
/// (earlier records of ours are replaced).
pub fn write_analytical_ifc_in(w: &mut W<'_>, frame: &J, gid_of: Option<&dyn Fn(&J) -> String>) -> R<Written> {
    let m = frame.get("model").cloned().unwrap_or(J::Null);
    clear_records_choice(w)?;
    let list = our_ids(w)?;
    let mut loose: Vec<Id> = Vec::new();
    for id in &list {
        if let Some(l) = w.line(*id)? {
            for name in ["AppliedLoad", "AppliedCondition"] {
                if let Some(x) = l.a(name).href().filter(|x| *x != 0.0) {
                    loose.push(x);
                }
            }
        }
    }
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    for id in loose {
        w.drop_tree(id)?;
    }
    let un = if w.unit_mm != 0.0 && !w.unit_mm.is_nan() { w.unit_mm } else { 1.0 };
    let u = |mm: f64| mm / un;
    let f_n = force_unit_n(w.api)?;
    let oh = w.owner_history();
    let s_f = |w: &W<'_>, v: f64| w.t("IFCFORCEMEASURE", P::Num(v / f_n));
    let s_m = |w: &W<'_>, v: f64| w.t("IFCTORQUEMEASURE", P::Num(v / (f_n * un)));
    let s_lf = |w: &W<'_>, v: f64| w.t("IFCLINEARFORCEMEASURE", P::Num(v * un / f_n));
    let s_pf = |w: &W<'_>, v: f64| w.t("IFCPLANARFORCEMEASURE", P::Num(v * un * un / f_n));
    let boolean = |w: &W<'_>, v: bool| w.t("IFCBOOLEAN", P::Bool(v));

    // nodes by id (the last of a repeated id wins, as `new Map`)
    let nodes = jarr(&m, "nodes");
    let at: HashMap<String, &J> = nodes.iter().map(|n| (jstr(n, "id"), n)).collect();
    let node_xyz = |id: &str| -> R<[f64; 3]> {
        match at.get(id) {
            Some(n) => Ok([jf(n, "x"), jf(n, "y"), jf(n, "z")]),
            None => terr("Cannot read properties of undefined"),
        }
    };
    let mut vertex: HashMap<String, Id> = HashMap::new();
    let supports = jarr(&m, "supports");
    let fix_of: HashMap<String, &J> = supports.iter().map(|s| (jstr(s, "node"), s)).collect();

    // a boundary condition: `fix` TRUE = held, `k` the stiffness of a free dof (mm, N)
    let cond = |w: &mut W<'_>, name: &str, fix: &[bool], k: Option<&[f64]>| -> R<Id> {
        let mut args = vec![w.l(name)];
        for (i, f) in fix.iter().enumerate() {
            let spring = if !*f && let Some(k) = k { k.get(i).copied().filter(|v| *v > 0.0) } else { None };
            args.push(match spring {
                Some(v) if i < 3 => w.t("IFCLINEARSTIFFNESSMEASURE", P::Num(v * un / f_n)),
                Some(v) => w.t("IFCROTATIONALSTIFFNESSMEASURE", P::Num(v / (f_n * un))),
                None => boolean(w, *f),
            });
        }
        w.make("IFCBOUNDARYNODECONDITION", args)
    };
    let bools = |v: &J, k: &str| -> Vec<bool> { jarr(v, k).iter().map(|x| x.as_bool().unwrap_or(false)).collect() };
    let floats = |v: &J, k: &str| -> Option<Vec<f64>> {
        v.get(k).and_then(J::as_array).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect())
    };

    // vp(n): a vertex point per node, made once
    macro_rules! vp {
        ($w:expr, $id:expr) => {{
            let key: String = $id.to_string();
            if let Some(v) = vertex.get(&key) {
                *v
            } else {
                let [x, y, z] = node_xyz(&key)?;
                let p = $w.point3(u(x), u(y), u(z))?;
                let v = $w.make("IFCVERTEXPOINT", vec![h(p)])?;
                vertex.insert(key, v);
                v
            }
        }};
    }
    // shape(kind, item)
    let shape = |w: &mut W<'_>, kind: &str, item: Id| -> R<Id> {
        let c = w.ctx_of("axis")?;
        let l1 = w.l("Reference");
        let l2 = w.l(kind);
        let rep = w.make("IFCTOPOLOGYREPRESENTATION", vec![h(c), l1, l2, JV::L(vec![h(item)])])?;
        w.make("IFCPRODUCTDEFINITIONSHAPE", vec![JV::Null, JV::Null, JV::L(vec![h(rep)])])
    };

    let mut any_guids: Option<HashMap<String, Id>> = None;
    let mut conn: HashMap<String, Id> = HashMap::new();
    let mut grouped: Vec<Id> = Vec::new();
    for n in nodes {
        let nid = jstr(n, "id");
        let g = w.guid();
        let name = w.l(&nid);
        let v = vp!(w, nid);
        let shp = shape(w, "Vertex", v)?;
        let cnd = match fix_of.get(&nid) {
            Some(s) => {
                let fix = bools(s, "fix");
                let k = floats(s, "k");
                JV::H(cond(w, &format!("{nid} support"), &fix, k.as_deref())?)
            }
            None => JV::Null,
        };
        let id = w.make("IFCSTRUCTURALPOINTCONNECTION", vec![g, oh.clone(), name, JV::Null, JV::Null, JV::Null, h(shp), cnd, JV::Null])?;
        conn.insert(nid, id);
        grouped.push(id);
    }
    let sec: HashMap<String, &J> = jarr(&m, "sections").iter().map(|s| (jstr(s, "id"), s)).collect();
    let mat: HashMap<String, &J> = jarr(&m, "materials").iter().map(|s| (jstr(s, "id"), s)).collect();
    let mut made: HashMap<String, Id> = HashMap::new();
    struct Geom {
        a: [f64; 3],
        z: [f64; 3],
        l: f64,
    }
    let mut mem_geom: HashMap<String, Geom> = HashMap::new();
    for b in jarr(&m, "members") {
        let bi = jstr(b, "i");
        let bj = jstr(b, "j");
        let bid = jstr(b, "id");
        let a = node_xyz(&bi)?;
        let z = node_xyz(&bj)?;
        let rel = b.get("rel").cloned().unwrap_or(J::Null);
        let rel_i = bools(&rel, "i");
        let rel_j = bools(&rel, "j");
        let pinned = [&rel_i, &rel_j].iter().all(|r| r.get(4).copied().unwrap_or(false) || r.get(5).copied().unwrap_or(false));
        let va = vp!(w, bi);
        let vz = vp!(w, bj);
        let edge = w.make("IFCEDGE", vec![h(va), h(vz)])?;
        let g = w.guid();
        let name = w.l(&bid);
        let shp = shape(w, "Edge", edge)?;
        let dir = w.make("IFCDIRECTION", vec![JV::L(vec![JV::Num(1.0), JV::Num(0.0), JV::Num(0.0)])])?;
        let id = w.make(
            "IFCSTRUCTURALCURVEMEMBER",
            vec![
                g,
                oh.clone(),
                name,
                JV::Null,
                JV::Null,
                JV::Null,
                h(shp),
                JV::s(if pinned { "PIN_JOINED_MEMBER" } else { "RIGID_JOINED_MEMBER" }),
                h(dir),
            ],
        )?;
        grouped.push(id);
        made.insert(bid.clone(), id);
        mem_geom.insert(bid.clone(), Geom { a, z, l: crate::draw::m::hypot3(z[0] - a[0], z[1] - a[1], z[2] - a[2]) });
        for (end, node, free) in [("i", &bi, &rel_i), ("j", &bj, &rel_j)] {
            let has_free = free.iter().any(|f| *f);
            let g2 = w.guid();
            let c = match conn.get(node) {
                Some(c) => *c,
                None => return terr("conn is undefined"),
            };
            let bc = if has_free {
                let inv: Vec<bool> = free.iter().map(|f| !f).collect();
                JV::H(cond(w, &format!("{bid} end {end}"), &inv, None)?)
            } else {
                JV::Null
            };
            w.make(
                "IFCRELCONNECTSSTRUCTURALMEMBER",
                vec![g2, oh.clone(), JV::Null, JV::Null, h(id), h(c), bc, JV::Null, JV::Null, JV::Null],
            )?;
        }
        let (Some(s), Some(g)) = (sec.get(&jstr(b, "section")), mat.get(&jstr(b, "material"))) else {
            return terr("Cannot read properties of undefined (reading 'name')");
        };
        let element = match gid_of {
            Some(f) => f(b),
            None => strip_piece(&bid),
        };
        let rows: Vec<Row> = vec![
            row("Section", "IFCLABEL", P::s(&jstr(s, "name"))),
            row("A", "IFCREAL", P::Num(jf(s, "A"))),
            row("Iy", "IFCREAL", P::Num(jf(s, "Iy"))),
            row("Iz", "IFCREAL", P::Num(jf(s, "Iz"))),
            row("J", "IFCREAL", P::Num(jf(s, "J"))),
            row("Material", "IFCLABEL", P::s(&jstr(g, "name"))),
            row("E", "IFCREAL", P::Num(jf(g, "E"))),
            row("G", "IFCREAL", P::Num(jf(g, "G"))),
            row("Rho", "IFCREAL", P::Num(jf(g, "rho"))),
            row("Roll", "IFCREAL", P::Num(or0(jf(b, "roll")))),
            row("Element", "IFCLABEL", P::s(&element)),
        ];
        w.upsert_pset(id, AN_PSET, &rows)?;
        let gid = strip_piece(&bid);
        if let Some(phys) = product_by_guid(w, &mut any_guids, &gid)? {
            let g3 = w.guid();
            w.make("IFCRELASSIGNSTOPRODUCT", vec![g3, oh.clone(), JV::Null, JV::Null, hs(&[id]), JV::Null, h(phys)])?;
        }
    }
    // slabs and walls: one surface member per plate (its outline as a face), joined to its four connections
    struct Surface {
        id: Id,
        pts: Vec<Id>,
        sign: f64,
    }
    let mut surfaces: HashMap<String, Surface> = HashMap::new();
    let polyface = |w: &mut W<'_>, pts: &[Id]| -> R<Id> {
        let lp = w.make("IFCPOLYLOOP", vec![hs(pts)])?;
        let t = boolean(w, true);
        let fb = w.make("IFCFACEOUTERBOUND", vec![h(lp), t])?;
        w.make("IFCFACE", vec![JV::L(vec![h(fb)])])
    };
    for p in jarr(&m, "plates") {
        let pnodes: Vec<String> = jarr(p, "nodes").iter().map(|n| n.as_str().unwrap_or("").to_string()).collect();
        let mut pts = Vec::new();
        for n in &pnodes {
            let [x, y, z] = node_xyz(n)?;
            pts.push(w.point3(u(x), u(y), u(z))?);
        }
        let face = polyface(w, &pts)?;
        let g = w.guid();
        let pid = jstr(p, "id");
        let name = w.l(&pid);
        let shp = shape(w, "Face", face)?;
        let th = w.t("IFCPOSITIVELENGTHMEASURE", P::Num(u(jf(p, "t"))));
        let id =
            w.make("IFCSTRUCTURALSURFACEMEMBER", vec![g, oh.clone(), name, JV::Null, JV::Null, JV::Null, h(shp), JV::s("SHELL"), th])?;
        grouped.push(id);
        let corners: Vec<[f64; 3]> = pnodes.iter().map(|n| node_xyz(n)).collect::<R<Vec<_>>>()?;
        let sign = match <[[f64; 3]; 4]>::try_from(corners.clone()) {
            Ok(c4) => z_sign(&c4),
            Err(_) => f64::NAN,
        };
        surfaces.insert(pid.clone(), Surface { id, pts: pts.clone(), sign });
        for n in &pnodes {
            let g2 = w.guid();
            let c = match conn.get(n) {
                Some(c) => *c,
                None => return terr("conn is undefined"),
            };
            w.make(
                "IFCRELCONNECTSSTRUCTURALMEMBER",
                vec![g2, oh.clone(), JV::Null, JV::Null, h(id), h(c), JV::Null, JV::Null, JV::Null, JV::Null],
            )?;
        }
        let Some(g) = mat.get(&jstr(p, "material")) else { return terr("Cannot read properties of undefined (reading 'name')") };
        let from_ref = p.get("from").map(|f| jstr(f, "ref")).unwrap_or_default();
        let rows: Vec<Row> = vec![
            row("Material", "IFCLABEL", P::s(&jstr(g, "name"))),
            row("E", "IFCREAL", P::Num(jf(g, "E"))),
            row("G", "IFCREAL", P::Num(jf(g, "G"))),
            row("Rho", "IFCREAL", P::Num(jf(g, "rho"))),
            row("Element", "IFCLABEL", P::s(&from_ref)),
        ];
        w.upsert_pset(id, AN_PSET, &rows)?;
        if !from_ref.is_empty()
            && let Some(phys) = product_by_guid(w, &mut any_guids, &from_ref)?
        {
            let g3 = w.guid();
            w.make("IFCRELASSIGNSTOPRODUCT", vec![g3, oh.clone(), JV::Null, JV::Null, hs(&[id]), JV::Null, h(phys)])?;
        }
    }
    // load cases, their loads, and the combinations
    let mut load_groups: Vec<Id> = Vec::new();
    let mut case_id: HashMap<String, Id> = HashMap::new();
    // dirOf(dir): the axis and whether the direction is written in lower case (the member's own)
    let dir_of = |d: &str| -> (usize, bool) { ("XYZ".find(&d.to_uppercase()).unwrap_or(0), d == d.to_lowercase()) };
    let coords = |local: bool| JV::s(if local { "LOCAL_COORDS" } else { "GLOBAL_COORDS" });
    // act(name, kind, load, local, rep, onto)
    let act = |w: &mut W<'_>, name: &str, kind: &str, load: Id, local: bool, rep: Option<(&str, Id)>, onto: Id| -> R<Id> {
        let g = w.guid();
        let nm = w.l(name);
        let rp = match rep {
            Some((k, item)) => h(shape(w, k, item)?),
            None => JV::Null,
        };
        let mut base = vec![g, oh.clone(), nm, JV::Null, JV::Null, JV::Null, rp, h(load), coords(local), JV::Null];
        let id = match kind {
            "point" => w.make("IFCSTRUCTURALPOINTACTION", base)?,
            "area" => {
                base.push(JV::s("TRUE_LENGTH"));
                base.push(JV::s("CONST"));
                w.make("IFCSTRUCTURALPLANARACTION", base)?
            }
            _ => {
                base.push(JV::Null);
                base.push(JV::s(if kind == "const" { "CONST" } else { "LINEAR" }));
                w.make("IFCSTRUCTURALCURVEACTION", base)?
            }
        };
        let g2 = w.guid();
        w.make("IFCRELCONNECTSSTRUCTURALACTIVITY", vec![g2, oh.clone(), JV::Null, JV::Null, h(onto), h(id)])?;
        Ok(id)
    };
    let along = |g: &Geom, a: f64| -> [f64; 3] {
        let t = if g.l > 0.0 { a / g.l } else { 0.0 };
        [g.a[0] + (g.z[0] - g.a[0]) * t, g.a[1] + (g.z[1] - g.a[1]) * t, g.a[2] + (g.z[2] - g.a[2]) * t]
    };
    let vpt = |w: &mut W<'_>, p: [f64; 3]| -> R<Id> {
        let pt = w.point3(u(p[0]), u(p[1]), u(p[2]))?;
        w.make("IFCVERTEXPOINT", vec![h(pt)])
    };
    let lin = |ax: usize, v: f64| -> [f64; 6] {
        let mut o = [0.0; 6];
        o[ax] = v;
        o
    };
    let lin_force = |w: &mut W<'_>, name: &str, o: [f64; 6]| -> R<Id> {
        let mut args = vec![w.l(name)];
        for v in &o[..3] {
            args.push(s_lf(w, *v));
        }
        for _ in 0..3 {
            args.push(w.t("IFCLINEARMOMENTMEASURE", P::Num(0.0)));
        }
        w.make("IFCSTRUCTURALLOADLINEARFORCE", args)
    };
    let mut left_out: Vec<J> = Vec::new();
    let expanded = expand_totals(&m);
    for c in jarr(&expanded, "cases") {
        let cid = jstr(c, "id");
        let (at0, src) = kind_action(&jstr(c, "kind"));
        let g = w.guid();
        let name = w.l(&jstr(c, "name"));
        let sw = or0(jf(c, "selfWeight"));
        let coef =
            JV::L(vec![w.t("IFCRATIOMEASURE", P::Num(0.0)), w.t("IFCRATIOMEASURE", P::Num(0.0)), w.t("IFCRATIOMEASURE", P::Num(-sw))]);
        let gid = w.make(
            "IFCSTRUCTURALLOADCASE",
            vec![g, oh.clone(), name, JV::Null, JV::Null, JV::s("LOAD_CASE"), JV::s(at0), JV::s(src), JV::Null, JV::Null, coef],
        )?;
        case_id.insert(cid.clone(), gid);
        load_groups.push(gid);
        let rows: Vec<Row> = vec![
            row("Id", "IFCLABEL", P::s(&cid)),
            row("Kind", "IFCLABEL", P::s(&jstr(c, "kind"))),
            row("SelfWeight", "IFCREAL", P::Num(sw)),
        ];
        w.upsert_pset(gid, AN_PSET, &rows)?;
        let mut acts: Vec<Id> = Vec::new();
        for l in jarr(c, "loads") {
            let ltype = jstr(l, "type");
            let lnode = jstr(l, "node");
            let lmember = jstr(l, "member");
            let lplate = jstr(l, "plate");
            if ltype == "node" && conn.contains_key(&lnode) {
                let f: Vec<f64> = jarr(l, "F").iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
                let mut args = vec![w.l(&format!("{cid} {lnode}"))];
                for v in f.iter().take(3) {
                    args.push(s_f(w, *v));
                }
                for v in f.iter().skip(3) {
                    args.push(s_m(w, *v));
                }
                let load = w.make("IFCSTRUCTURALLOADSINGLEFORCE", args)?;
                let [x, y, z] = node_xyz(&lnode)?;
                let item = vpt(w, [x, y, z])?;
                let onto = conn.get(&lnode).copied().unwrap_or(0.0);
                acts.push(act(w, &format!("{lnode} load"), "point", load, false, Some(("Vertex", item)), onto)?);
            } else if ltype == "point" && made.contains_key(&lmember) {
                let (ax, local) = dir_of(&jstr(l, "dir"));
                let Some(g) = mem_geom.get(&lmember) else { return terr("g is undefined") };
                let mut args = vec![w.l(&format!("{cid} {lmember}"))];
                let six = lin(ax, jf(l, "P"));
                for v in &six[..3] {
                    args.push(s_f(w, *v));
                }
                for _ in 0..3 {
                    args.push(s_m(w, 0.0));
                }
                let load = w.make("IFCSTRUCTURALLOADSINGLEFORCE", args)?;
                let item = vpt(w, along(g, jf(l, "a")))?;
                let onto = made.get(&lmember).copied().unwrap_or(0.0);
                acts.push(act(w, &format!("{lmember} point"), "point", load, local, Some(("Vertex", item)), onto)?);
            } else if ltype == "udl" && made.contains_key(&lmember) {
                let (ax, local) = dir_of(&jstr(l, "dir"));
                let Some(g) = mem_geom.get(&lmember) else { return terr("g is undefined") };
                let a = crate::js::max(0.0, l.get("a").and_then(J::as_f64).unwrap_or(0.0));
                let b = crate::js::min(g.l, l.get("b").and_then(J::as_f64).unwrap_or(g.l));
                let wv = jf(l, "w");
                let w2 = l.get("w2").and_then(J::as_f64).unwrap_or(wv);
                let flat = (w2 - wv).abs() < 1e-12;
                let load = if flat {
                    lin_force(w, &format!("{cid} {lmember}"), lin(ax, wv))?
                } else {
                    let name = w.l(&format!("{cid} {lmember}"));
                    let f1 = lin_force(w, "start", lin(ax, wv))?;
                    let f2 = lin_force(w, "end", lin(ax, w2))?;
                    let zero = w.t("IFCLENGTHMEASURE", P::Num(0.0));
                    let span = w.t("IFCLENGTHMEASURE", P::Num(u(b - a)));
                    w.make("IFCSTRUCTURALLOADCONFIGURATION", vec![name, hs(&[f1, f2]), JV::L(vec![JV::L(vec![zero]), JV::L(vec![span])])])?
                };
                let p0 = along(g, a);
                let v0 = vpt(w, p0)?;
                let p1 = along(g, b);
                let v1 = vpt(w, p1)?;
                let edge = w.make("IFCEDGE", vec![h(v0), h(v1)])?;
                let onto = made.get(&lmember).copied().unwrap_or(0.0);
                acts.push(act(
                    w,
                    &format!("{lmember} line"),
                    if flat { "const" } else { "linear" },
                    load,
                    local,
                    Some(("Edge", edge)),
                    onto,
                )?);
            } else if ltype == "area" && surfaces.contains_key(&lplate) {
                let Some(s) = surfaces.get(&lplate) else { return terr("s is undefined") };
                let ldir = jstr(l, "dir");
                let local = ldir == "n";
                let ax = if local { 2 } else { "XYZ".find(&ldir).unwrap_or(0) };
                let p = jf(l, "p");
                let o = lin(ax, if local { p * s.sign } else { p });
                let mut args = vec![w.l(&format!("{cid} {lplate}"))];
                for v in &o[..3] {
                    args.push(s_pf(w, *v));
                }
                let load = w.make("IFCSTRUCTURALLOADPLANARFORCE", args)?;
                let face = polyface(w, &s.pts)?;
                acts.push(act(w, &format!("{lplate} area"), "area", load, local, Some(("Face", face)), s.id)?);
            } else {
                left_out.push(json!({ "kind": ltype, "case": cid }));
            }
        }
        if !acts.is_empty() {
            let g2 = w.guid();
            w.make("IFCRELASSIGNSTOGROUP", vec![g2, oh.clone(), JV::Null, JV::Null, hs(&acts), JV::Null, h(gid)])?;
        }
    }
    for k in jarr(&m, "combos") {
        let g = w.guid();
        let name = w.l(&jstr(k, "name"));
        let cg = w.make(
            "IFCSTRUCTURALLOADGROUP",
            vec![
                g,
                oh.clone(),
                name,
                JV::Null,
                JV::Null,
                JV::s("LOAD_COMBINATION"),
                JV::s("NOTDEFINED"),
                JV::s("NOTDEFINED"),
                JV::Null,
                JV::Null,
            ],
        )?;
        load_groups.push(cg);
        let rows: Vec<Row> = vec![
            row("Id", "IFCLABEL", P::s(&jstr(k, "id"))),
            row("Limit", "IFCLABEL", P::s(&jstr(k, "limit"))),
            row("Clause", "IFCLABEL", P::s(&jstr(k, "clause"))),
        ];
        w.upsert_pset(cg, AN_PSET, &rows)?;
        for f in jarr(k, "factors") {
            if let Some(cid) = case_id.get(&jstr(f, "case")).copied() {
                let g2 = w.guid();
                let fac = w.t("IFCRATIOMEASURE", P::Num(jf(f, "f")));
                w.make("IFCRELASSIGNSTOGROUPBYFACTOR", vec![g2, oh.clone(), JV::Null, JV::Null, hs(&[cid]), JV::Null, h(cg), fac])?;
            }
        }
    }
    let g = w.guid();
    let name = w.l(MODEL_NAME);
    let model = w.make(
        "IFCSTRUCTURALANALYSISMODEL",
        vec![g, oh.clone(), name, JV::Null, JV::Null, JV::s("LOADING_3D"), JV::Null, hs(&load_groups), JV::Null, JV::Null],
    )?;
    let g2 = w.guid();
    w.make("IFCRELASSIGNSTOGROUP", vec![g2, oh.clone(), JV::Null, JV::Null, hs(&grouped), JV::Null, h(model)])?;
    Ok(Written { id: model, left_out })
}

/// `writeAnalyticalIfc(frame)`: an op (one undo step; earlier records of ours are replaced) → its result and the load
/// kinds it did not write (`op.leftOut`).
pub fn write_analytical_ifc(api: &mut Api, frame: &J, gid_of: Option<&dyn Fn(&J) -> String>) -> R<(OpResult, Vec<J>)> {
    let mut w = W::new(api)?;
    let (wrote, journal) = w.run(|w| write_analytical_ifc_in(w, frame, gid_of))?;
    Ok((OpResult { journal, id: Some(wrote.id), ids: vec![wrote.id], made: Vec::new() }, wrote.left_out))
}

// ------------------------------------------------------------------------------------------------------------ reading

/// A member read from the records, as `readAnalyticalIfc`'s `members` list has it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileMember {
    pub id: String,
    pub i: String,
    pub j: String,
    pub section: String,
    pub material: String,
    pub roll: f64,
    pub rel_i: [bool; 6],
    pub rel_j: [bool; 6],
    /// the beam, column or member it came from (GlobalId), or ''
    pub gid: String,
}

/// What [`read_analytical_ifc`] found.
#[derive(Clone, Debug)]
pub struct AnalyticalFile {
    pub name: String,
    pub nodes: Vec<J>,
    pub members: Vec<FileMember>,
    pub supports: Vec<J>,
    /// the cleaned frame model (`cleanFrame(...).model`)
    pub model: J,
    pub warnings: Vec<J>,
    /// the analysis model is one this app wrote
    pub ours: bool,
    pub left_out: Vec<J>,
    pub loads_read: usize,
    pub has_cases: bool,
    pub surface_members: usize,
}

/// A property set's values, as `{ name: value }`.
type Props = HashMap<String, P>;

/// `num(v, d)` of the load reader: not undefined, null or '' and finite.
fn num_l(v: Option<&P>, d: f64) -> f64 {
    match v {
        None | Some(P::Null) | Some(P::Undef) => d,
        Some(P::Str(s)) if s.is_empty() => d,
        Some(p) => {
            let n = p.number();
            if n.is_finite() { n } else { d }
        }
    }
}
/// `num(k, d)` of the member reader: `Number.isFinite(Number(p[k])) && p[k] !== undefined`.
fn num_m(p: &Props, k: &str, d: f64) -> f64 {
    match p.get(k) {
        None | Some(P::Undef) => d,
        Some(v) => {
            let n = v.number();
            if n.is_finite() { n } else { d }
        }
    }
}
/// `String(p[k] ?? d)`
fn text_of(p: &Props, k: &str, d: &str) -> String {
    match p.get(k) {
        None | Some(P::Null) | Some(P::Undef) => d.to_string(),
        Some(v) => v.string(),
    }
}
/// `nm(v)`: `v === null || v === undefined ? 0 : num(val(v), 0)`
fn nm(l: &Line, name: &str) -> f64 {
    match l.get(name) {
        None | Some(JV::Null) => 0.0,
        Some(v) => num_l(Some(&v.val()), 0.0),
    }
}
fn gi(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
/// A line the JS reads with `line(h.value)` and then dereferences: missing is a TypeError.
fn must_ln(api: &Api, h: Option<&JV>) -> R<Line> {
    match ln(api, h)? {
        Some(l) => Ok(l),
        None => terr("Cannot read properties of null"),
    }
}
/// `line.X.map(x => val(x) * unit)` of a coordinate list.
fn coords_mm(l: &Line, unit: f64) -> R<Vec<f64>> {
    match l.get("Coordinates") {
        Some(JV::L(v)) => Ok(v.iter().map(|x| x.val().number() * unit).collect()),
        _ => terr("Cannot read properties of undefined (reading 'map')"),
    }
}
fn props_of(api: &Api, ps: &Line) -> R<Props> {
    let mut props = Props::new();
    for h in list(ps, "HasProperties")? {
        let p = must_ln(api, Some(h))?;
        props.insert(key_of(p.a("Name")), p.a("NominalValue").val());
    }
    Ok(props)
}

/// An ordered set of materials or sections, keyed by what they hold.
#[derive(Default)]
struct Interned {
    list: Vec<J>,
    index: HashMap<String, usize>,
}
impl Interned {
    /// `if (!map.has(k)) map.set(k, { id: prefix + (size + 1), ...rest })` → the id of the entry for `k`.
    fn intern(&mut self, key: String, prefix: &str, mut value: Map<String, J>) -> String {
        if let Some(&i) = self.index.get(&key) {
            return self.list.get(i).map_or_else(String::new, |v| jstr(v, "id"));
        }
        let id = format!("{prefix}{}", self.list.len() + 1);
        let mut o = Map::new();
        o.insert("id".into(), json!(id));
        o.append(&mut value);
        self.index.insert(key, self.list.len());
        self.list.push(J::Object(o));
        id
    }
}

/// `pointOf(line)`: a connection's position: its vertex point, else its placement (mm).
fn point_of(api: &mut Api, l: &Line, unit: f64) -> R<Option<[f64; 3]>> {
    if l.a("Representation").truthy() {
        let shape = must_ln(api, Some(l.a("Representation")))?;
        for r in list(&shape, "Representations")? {
            let rep = must_ln(api, Some(r))?;
            for it in list(&rep, "Items")? {
                let v = must_ln(api, Some(it))?;
                if v.a("VertexGeometry").truthy() {
                    let pt = must_ln(api, Some(v.a("VertexGeometry")))?;
                    let c: Vec<P> = match pt.get("Coordinates") {
                        Some(JV::L(v)) => v.iter().map(JV::val).collect(),
                        _ => return terr("Cannot read properties of undefined (reading 'map')"),
                    };
                    let at = |i: usize| c.get(i).map_or(f64::NAN, P::number);
                    let z = match c.get(2) {
                        None | Some(P::Null) | Some(P::Undef) => 0.0,
                        Some(p) => p.number(),
                    };
                    return Ok(Some([at(0) * unit, at(1) * unit, z * unit]));
                }
            }
        }
    }
    if l.a("ObjectPlacement").truthy() {
        let Some(pl) = l.a("ObjectPlacement").href() else { return terr("placement") };
        let mx = api.world(pl)?;
        return Ok(Some([mx[12] * unit, mx[13] * unit, mx[14] * unit]));
    }
    Ok(None)
}

/// `readAnalyticalIfc(W, api, mid)`: the records of ours (or another program's) → a frame model; None when the file has none.
pub fn read_analytical_ifc(api: &mut Api) -> R<Option<AnalyticalFile>> {
    let mids = ids(api, "IFCSTRUCTURALCURVEMEMBER");
    let surf = ids(api, "IFCSTRUCTURALSURFACEMEMBER");
    if mids.is_empty() && surf.is_empty() {
        return Ok(None);
    }
    let unit0 = api.length_unit_mm()?;
    let unit = if unit0 != 0.0 && !unit0.is_nan() { unit0 } else { 1.0 };
    let f_n = force_unit_n(api)?;
    let mut nodes: Vec<J> = Vec::new();
    let mut node_of: HashMap<u64, String> = HashMap::new();
    let mut supports: Vec<J> = Vec::new();
    for cid in ids(api, "IFCSTRUCTURALPOINTCONNECTION") {
        let l = api.must(cid)?;
        let Some(p) = point_of(api, &l, unit)? else { continue };
        let name = l.a("Name").val();
        let id = if name.truthy() { name.string() } else { format!("n{}", nodes.len() + 1) };
        nodes.push(json!({ "id": id, "x": jnum(p[0]), "y": jnum(p[1]), "z": jnum(p[2]) }));
        node_of.insert(id_key(cid), id.clone());
        if let Some(sp) = springs_of(api, l.a("AppliedCondition"), unit, f_n)?
            && (sp.fix.iter().any(|b| *b) || sp.k.iter().any(|v| *v > 0.0))
        {
            let fix: Vec<J> = sp.fix.iter().map(|b| json!(b)).collect();
            if sp.k.iter().any(|v| *v > 0.0) {
                supports.push(json!({ "node": id, "fix": fix, "k": sp.k.iter().map(|v| jnum(*v)).collect::<Vec<_>>() }));
            } else {
                supports.push(json!({ "node": id, "fix": fix }));
            }
        }
    }
    struct Mb {
        id: String,
        props: Props,
        ends: Vec<Option<String>>,
        rel_i: [bool; 6],
        rel_j: [bool; 6],
    }
    let mut members: Vec<(Id, Mb)> = Vec::new();
    for &sid in &mids {
        let l = api.must(sid)?;
        let mut props = Props::new();
        for rid in ids(api, "IFCRELDEFINESBYPROPERTIES") {
            let r = api.must(rid)?;
            if !list(&r, "RelatedObjects")?.iter().any(|o| o.href().is_some_and(|x| id_key(x) == id_key(sid))) {
                continue;
            }
            let ps = ln(api, Some(r.a("RelatingPropertyDefinition")))?;
            let Some(ps) = ps.filter(|p| p.a("Name").val().as_str().as_deref() == Some(AN_PSET)) else { continue };
            for h in list(&ps, "HasProperties")? {
                let p = must_ln(api, Some(h))?;
                props.insert(key_of(p.a("Name")), p.a("NominalValue").val());
            }
        }
        let name = l.a("Name").val();
        let id = if name.truthy() { name.string() } else { format!("m{}", num_str(sid)) };
        members.push((sid, Mb { id, props, ends: Vec::new(), rel_i: [false; 6], rel_j: [false; 6] }));
    }
    for rid in ids(api, "IFCRELCONNECTSSTRUCTURALMEMBER") {
        let r = api.must(rid)?;
        let Some(mb) =
            r.a("RelatingStructuralMember").href().and_then(|k| members.iter_mut().find(|(s, _)| id_key(*s) == id_key(k))).map(|(_, m)| m)
        else {
            continue;
        };
        let node = r.a("RelatedStructuralConnection").href().and_then(|c| node_of.get(&id_key(c)).cloned());
        let k = mb.ends.len();
        mb.ends.push(node);
        if let Some(held) = flags_of(api, r.a("AppliedCondition"))?
            && k < 2
        {
            let rel = held.map(|b| !b);
            if k > 0 {
                mb.rel_j = rel;
            } else {
                mb.rel_i = rel;
            }
        }
    }
    let mut sections = Interned::default();
    let mut materials = Interned::default();
    let mut list_m: Vec<FileMember> = Vec::new();
    for (_, mb) in &members {
        if mb.ends.len() != 2 || mb.ends.iter().any(Option::is_none) {
            continue;
        }
        let p = &mb.props;
        let sec_name = text_of(p, "Section", "Section");
        let sec = [("A", num_m(p, "A", 1e4)), ("Iy", num_m(p, "Iy", 1e8)), ("Iz", num_m(p, "Iz", 1e8)), ("J", num_m(p, "J", 1e6))];
        let mat_name = text_of(p, "Material", "Steel");
        let mat = [("E", num_m(p, "E", 200_000.0)), ("G", num_m(p, "G", 77_000.0)), ("rho", num_m(p, "Rho", 7850.0))];
        let sk = std::iter::once(sec_name.clone()).chain(sec.iter().map(|(_, v)| num_str(*v))).collect::<Vec<_>>().join("|");
        let mk = std::iter::once(mat_name.clone()).chain(mat.iter().map(|(_, v)| num_str(*v))).collect::<Vec<_>>().join("|");
        let mut so = Map::new();
        so.insert("name".into(), json!(sec_name));
        for (k, v) in sec {
            so.insert(k.into(), jnum(v));
        }
        let mut mo = Map::new();
        mo.insert("name".into(), json!(mat_name));
        for (k, v) in mat {
            mo.insert(k.into(), jnum(v));
        }
        let section = sections.intern(sk, "s", so);
        let material = materials.intern(mk, "g", mo);
        list_m.push(FileMember {
            id: mb.id.clone(),
            i: mb.ends.first().cloned().flatten().unwrap_or_default(),
            j: mb.ends.get(1).cloned().flatten().unwrap_or_default(),
            section,
            material,
            roll: num_m(p, "Roll", 0.0),
            rel_i: mb.rel_i,
            rel_j: mb.rel_j,
            gid: text_of(p, "Element", ""),
        });
    }
    let model_id = ours(api)?.first().copied();
    let name = match model_id {
        Some(m) => api.must(m)?.a("Name").val().string(),
        None => String::new(),
    };
    let mut left_out: Vec<J> = Vec::new();
    let (plates, cases, combos, loads_read) =
        read_loads_and_plates(api, unit, f_n, model_id, &surf, &nodes, &list_m, &mut materials, &mut left_out)?;
    let rel_j = |r: &[bool; 6]| json!(r.to_vec());
    let mut frame_obj = json!({
        "format": FORMAT, "version": VERSION, "name": name, "nodes": nodes,
        "materials": materials.list, "sections": sections.list,
        "members": list_m.iter().map(|b| json!({ "id": b.id, "i": b.i, "j": b.j, "section": b.section, "material": b.material,
            "roll": jnum(b.roll), "rel": { "i": rel_j(&b.rel_i), "j": rel_j(&b.rel_j) }, "from": { "app": "ifc", "ref": b.gid } })).collect::<Vec<_>>(),
        "supports": supports,
        "cases": if cases.is_empty() { vec![json!({ "id": "D", "name": "Dead", "kind": "dead", "selfWeight": 1, "loads": [] })] } else { cases.clone() },
        "combos": if combos.is_empty() { vec![json!({ "id": "C1", "name": "Dead", "factors": [{ "case": "D", "f": 1 }] })] } else { combos },
    });
    if !plates.is_empty() {
        frame_obj["plates"] = json!(plates);
    }
    let cleaned = clean_frame(&frame_obj).map_err(|e| JsErr(format!("cleanFrame: {e}")))?;
    let model = cleaned.get("model").cloned().unwrap_or(J::Null);
    let warnings = jarr(&cleaned, "warnings").to_vec();
    Ok(Some(AnalyticalFile {
        name,
        nodes: jarr(&model, "nodes").to_vec(),
        members: list_m,
        supports: jarr(&model, "supports").to_vec(),
        model,
        warnings,
        ours: model_id.is_some(),
        left_out,
        loads_read,
        has_cases: !cases.is_empty(),
        surface_members: plates.len(),
    }))
}

/// A surface member's outline: the coordinates (mm) of the first polyloop of its first face.
fn loop_pts(api: &Api, sid: Id, unit: f64) -> R<Option<Vec<Vec<f64>>>> {
    let l = api.must(sid)?;
    if !l.a("Representation").truthy() {
        return Ok(None);
    }
    let shape = must_ln(api, Some(l.a("Representation")))?;
    for r in list(&shape, "Representations")? {
        let rep = must_ln(api, Some(r))?;
        for it in list(&rep, "Items")? {
            let f = must_ln(api, Some(it))?;
            for bh in list(&f, "Bounds")? {
                let bd = must_ln(api, Some(bh))?;
                let lp = must_ln(api, Some(bd.a("Bound")))?;
                if lp.a("Polygon").truthy() {
                    let mut out = Vec::new();
                    match lp.a("Polygon") {
                        JV::L(pts) => {
                            for hnd in pts {
                                out.push(coords_mm(&must_ln(api, Some(hnd))?, unit)?);
                            }
                        }
                        _ => return terr("lp.Polygon.map is not a function"),
                    }
                    return Ok(Some(out));
                }
            }
        }
    }
    Ok(None)
}

/// `pt(vid)`: a vertex's coordinates (mm), or None.
fn vertex_pt(api: &Api, vid: Option<Id>, unit: f64) -> R<Option<Vec<f64>>> {
    let v = must_ln(api, vid.map(JV::H).as_ref())?;
    if !v.a("VertexGeometry").truthy() {
        return Ok(None);
    }
    Ok(Some(coords_mm(&must_ln(api, Some(v.a("VertexGeometry")))?, unit)?))
}
/// `repPts(l)`: the points of an action's representation (vertex, or an edge's two ends).
fn rep_pts(api: &Api, l: &Line, unit: f64) -> R<Vec<Vec<f64>>> {
    let mut out = Vec::new();
    if !l.a("Representation").truthy() {
        return Ok(out);
    }
    let shape = must_ln(api, Some(l.a("Representation")))?;
    for r in list(&shape, "Representations")? {
        let rep = must_ln(api, Some(r))?;
        for it in list(&rep, "Items")? {
            let e = must_ln(api, Some(it))?;
            if e.a("VertexGeometry").truthy() {
                out.extend(vertex_pt(api, it.href(), unit)?);
            } else if e.a("EdgeStart").truthy() {
                out.extend(vertex_pt(api, e.a("EdgeStart").href(), unit)?);
                out.extend(vertex_pt(api, e.a("EdgeEnd").href(), unit)?);
            }
        }
    }
    Ok(out)
}

/// `readLoadsAndPlates(...)`: load cases, loads, combinations and surface members of a file → pieces for the frame
/// model; kinds it does not know go to `left_out`. → (plates, cases, combos, loads read)
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn read_loads_and_plates(
    api: &Api,
    unit: f64,
    f_n: f64,
    model_id: Option<Id>,
    surf: &[Id],
    nodes: &[J],
    list_m: &[FileMember],
    materials: &mut Interned,
    left_out: &mut Vec<J>,
) -> R<(Vec<J>, Vec<J>, Vec<J>, usize)> {
    // object id → our set's values
    let mut psets: HashMap<u64, Props> = HashMap::new();
    for rid in ids(api, "IFCRELDEFINESBYPROPERTIES") {
        let r = api.must(rid)?;
        let ps = if is_h(r.a("RelatingPropertyDefinition")) { ln(api, Some(r.a("RelatingPropertyDefinition")))? } else { None };
        let Some(ps) = ps.filter(|p| p.a("Name").val().as_str().as_deref() == Some(AN_PSET)) else { continue };
        let props = props_of(api, &ps)?;
        for o in list(&r, "RelatedObjects")? {
            if let Some(x) = o.href() {
                psets.insert(id_key(x), props.clone());
            }
        }
    }
    let empty = Props::new();
    let pos_of: HashMap<String, [f64; 3]> = nodes.iter().map(|n| (jstr(n, "id"), [jf(n, "x"), jf(n, "y"), jf(n, "z")])).collect();
    // ---- surface members → plates
    let mut plates: Vec<J> = Vec::new();
    for &sid in surf {
        let l = api.must(sid)?;
        let pts = loop_pts(api, sid, unit)?;
        let nm0 = l.a("Name").val();
        let pid = if nm0.truthy() { nm0.string() } else { format!("s{}", num_str(sid)) };
        let ids4: Vec<Option<String>> = match &pts {
            Some(pts) => pts
                .iter()
                .map(|p| {
                    nodes
                        .iter()
                        .find(|n| {
                            crate::draw::m::hypot3(
                                jf(n, "x") - gi(p, 0),
                                jf(n, "y") - gi(p, 1),
                                jf(n, "z") - p.get(2).copied().unwrap_or(0.0),
                            ) < 0.01
                        })
                        .map(|n| jstr(n, "id"))
                })
                .collect(),
            None => Vec::new(),
        };
        let t = num_l(Some(&l.a("Thickness").val()), 0.0) * unit;
        let distinct = ids4.iter().collect::<HashSet<_>>().len();
        if ids4.len() != 4 || ids4.iter().any(Option::is_none) || distinct != 4 || !(t > 0.0) {
            left_out.push(json!({ "kind": "surface member", "id": pid }));
            continue;
        }
        let p = psets.get(&id_key(sid)).unwrap_or(&empty);
        let mname = text_of(p, "Material", "Concrete");
        let (e, g, rho) = (num_l(p.get("E"), 30000.0), num_l(p.get("G"), 12500.0), num_l(p.get("Rho"), 2400.0));
        let mk = [mname.clone(), num_str(e), num_str(g), num_str(rho)].join("|");
        let mut mo = Map::new();
        mo.insert("name".into(), json!(mname));
        mo.insert("E".into(), jnum(e));
        mo.insert("G".into(), jnum(g));
        mo.insert("rho".into(), jnum(rho));
        let material = materials.intern(mk, "g", mo);
        plates.push(json!({ "id": pid, "nodes": ids4.iter().map(|x| x.clone().unwrap_or_default()).collect::<Vec<_>>(), "t": jnum(t),
            "material": material, "from": { "app": "ifc", "ref": text_of(p, "Element", "") } }));
    }
    // ---- load groups
    let mut case_ids = ids(api, "IFCSTRUCTURALLOADCASE");
    let model_loaded: Vec<Id> = match model_id {
        Some(m) => {
            let l = api.must(m)?;
            list(&l, "LoadedBy")?.iter().filter_map(JV::href).collect()
        }
        None => Vec::new(),
    };
    let rank = |x: Id| -> f64 { model_loaded.iter().position(|y| id_key(*y) == id_key(x)).map_or(1e9, |i| i as f64) };
    case_ids.sort_by(|x, y| {
        let d = rank(*x) - rank(*y);
        let d = if d != 0.0 { d } else { *x - *y };
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut case_of: HashMap<u64, usize> = HashMap::new();
    let mut cases: Vec<J> = Vec::new();
    for &gid in &case_ids {
        let l = api.must(gid)?;
        let p = psets.get(&id_key(gid)).unwrap_or(&empty);
        let kind_p = p.get("Kind").and_then(P::as_str).map(|s| s.into_owned());
        let kind = match kind_p {
            Some(k) if ["dead", "live", "roof", "wind", "snow", "seismic", "other"].contains(&k.as_str()) => k,
            _ => match l.a("ActionSource").val().as_str().as_deref() {
                Some("DEAD_LOAD_G") => "dead",
                Some("LIVE_LOAD_Q") => "live",
                Some("WIND_W") => "wind",
                Some("SNOW_S") => "snow",
                Some("EARTHQUAKE_E") => "seismic",
                _ => "other",
            }
            .to_string(),
        };
        let sw = if p.contains_key("SelfWeight") {
            num_l(p.get("SelfWeight"), 0.0)
        } else {
            let coef: Vec<P> = list(&l, "SelfWeightCoefficients")?.iter().map(JV::val).collect();
            -num_l(coef.get(2), 0.0)
        };
        let idp = p.get("Id").filter(|v| v.truthy());
        let cid = match idp {
            Some(v) => v.string(),
            None => format!("L{}", cases.len() + 1),
        };
        let nm0 = l.a("Name").val();
        cases.push(json!({ "id": cid, "name": if nm0.truthy() { nm0.string() } else { cid.clone() }, "kind": kind, "selfWeight": jnum(sw), "loads": [] }));
        case_of.insert(id_key(gid), cases.len() - 1);
    }
    // member / connection of each action
    let mut target: HashMap<u64, Id> = HashMap::new();
    for rid in ids(api, "IFCRELCONNECTSSTRUCTURALACTIVITY") {
        let r = api.must(rid)?;
        if let (Some(a), Some(e)) = (r.a("RelatedStructuralActivity").href(), r.a("RelatingElement").href()) {
            target.insert(id_key(a), e);
        }
    }
    let mut group_of: HashMap<u64, Id> = HashMap::new();
    for rid in ids(api, "IFCRELASSIGNSTOGROUP") {
        let r = api.must(rid)?;
        if let Some(g) = r.a("RelatingGroup").href().filter(|g| case_of.contains_key(&id_key(*g))) {
            for h in list(&r, "RelatedObjects")? {
                if let Some(x) = h.href() {
                    group_of.insert(id_key(x), g);
                }
            }
        }
    }
    let mut node_by_conn: HashMap<u64, P> = HashMap::new();
    for cid in ids(api, "IFCSTRUCTURALPOINTCONNECTION") {
        node_by_conn.insert(id_key(cid), api.must(cid)?.a("Name").val());
    }
    let mlist: HashMap<&str, &FileMember> = list_m.iter().map(|b| (b.id.as_str(), b)).collect();
    let mut mem_by_line: HashMap<u64, &FileMember> = HashMap::new();
    for sid in ids(api, "IFCSTRUCTURALCURVEMEMBER") {
        let nm0 = api.must(sid)?.a("Name").val();
        if let Some(b) = nm0.as_str().and_then(|s| mlist.get(&*s).copied()) {
            mem_by_line.insert(id_key(sid), b);
        }
    }
    struct Axis {
        a: [f64; 3],
        l: f64,
        e: [f64; 3],
    }
    let axis_of = |b: &FileMember| -> R<Axis> {
        let (Some(a), Some(z)) = (pos_of.get(&b.i), pos_of.get(&b.j)) else { return terr("Cannot read properties of undefined") };
        let l = crate::draw::m::hypot3(z[0] - a[0], z[1] - a[1], z[2] - a[2]);
        Ok(Axis { a: *a, l, e: [(z[0] - a[0]) / l, (z[1] - a[1]) / l, (z[2] - a[2]) / l] })
    };
    let proj = |g: &Axis, p: &[f64]| -> f64 {
        crate::js::max(0.0, crate::js::min(g.l, (gi(p, 0) - g.a[0]) * g.e[0] + (gi(p, 1) - g.a[1]) * g.e[1] + (gi(p, 2) - g.a[2]) * g.e[2]))
    };
    let surface_types = ["IFCSTRUCTURALSURFACEACTION", "IFCSTRUCTURALPLANARACTION"];
    let acts_types = ["IFCSTRUCTURALPOINTACTION", "IFCSTRUCTURALCURVEACTION", surface_types[0], surface_types[1]];
    let mut plate_of: HashMap<u64, usize> = HashMap::new();
    for &sid in surf {
        let nm0 = api.must(sid)?.a("Name").val();
        let want = if nm0.truthy() { nm0.string() } else { format!("s{}", num_str(sid)) };
        if let Some(i) = plates.iter().position(|q| jstr(q, "id") == want) {
            plate_of.insert(id_key(sid), i);
        }
    }
    let normal_of = |p: &J| -> R<[f64; 3]> {
        let q: Vec<[f64; 3]> = jarr(p, "nodes")
            .iter()
            .map(|n| pos_of.get(n.as_str().unwrap_or("")).copied().ok_or_else(|| JsErr("TypeError: q".into())))
            .collect::<R<_>>()?;
        if q.len() < 4 {
            return terr("Cannot read properties of undefined");
        }
        let d = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let (e, f) = (d(q[2], q[0]), d(q[3], q[1]));
        let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
        let h0 = crate::draw::m::hypot3(n[0], n[1], n[2]);
        let l = if h0 != 0.0 && !h0.is_nan() { h0 } else { 1.0 };
        Ok([n[0] / l, n[1] / l, n[2] / l])
    };
    let mut loads_read = 0usize;
    let push_load = |cases: &mut Vec<J>, ci: usize, load: J| {
        if let Some(c) = cases.get_mut(ci)
            && let Some(a) = c.get_mut("loads").and_then(J::as_array_mut)
        {
            a.push(load);
        }
    };
    for ty in acts_types {
        for aid in ids(api, ty) {
            let a = api.must(aid)?;
            let what = upper_type(api, aid).trim_start_matches("IFCSTRUCTURAL").to_lowercase();
            let Some(&ci) = group_of.get(&id_key(aid)).and_then(|g| case_of.get(&id_key(*g))) else {
                let nm0 = a.a("Name").val();
                left_out.push(
                    json!({ "kind": format!("{what} outside a load case"), "id": if nm0.truthy() { nm0.string() } else { num_str(aid) } }),
                );
                continue;
            };
            let case_name = cases.get(ci).map_or_else(String::new, |c| jstr(c, "id"));
            if surface_types.contains(&ty) {
                let plate = target.get(&id_key(aid)).and_then(|t| plate_of.get(&id_key(*t))).and_then(|i| plates.get(*i)).cloned();
                let f = match a.a("AppliedLoad").href() {
                    Some(x) if upper_type(api, x) == "IFCSTRUCTURALLOADPLANARFORCE" => Some(api.must(x)?),
                    _ => None,
                };
                let own_axes = a.a("GlobalOrLocal").val().as_str().as_deref() == Some("LOCAL_COORDS");
                let projected = a.a("ProjectedOrTrue").val().as_str().as_deref() == Some("PROJECTED_LENGTH");
                let shape_of = a.a("PredefinedType").val();
                let v: Option<[f64; 3]> = f.as_ref().map(|f| {
                    let k = f_n / (unit * unit);
                    [nm(f, "PlanarForceX") * k, nm(f, "PlanarForceY") * k, nm(f, "PlanarForceZ") * k]
                });
                let bad_shape = shape_of.truthy() && !matches!(shape_of.as_str().as_deref(), Some("CONST") | Some("NOTDEFINED"));
                let (Some(plate), Some(v)) = (plate, v) else {
                    left_out.push(json!({ "kind": "surface action", "case": case_name }));
                    continue;
                };
                if bad_shape || (own_axes && (projected || or0(v[0]) != 0.0 || or0(v[1]) != 0.0)) {
                    left_out.push(json!({ "kind": "surface action", "case": case_name }));
                    continue;
                }
                let nrm = if projected { Some(normal_of(&plate)?) } else { None };
                let sign = if own_axes {
                    let mut c4 = [[0.0; 3]; 4];
                    let pn = jarr(&plate, "nodes");
                    if pn.len() != 4 {
                        return terr("Cannot read properties of undefined");
                    }
                    for (i, n) in pn.iter().enumerate() {
                        c4[i] = pos_of.get(n.as_str().unwrap_or("")).copied().ok_or_else(|| JsErr("TypeError: n".into()))?;
                    }
                    z_sign(&c4)
                } else {
                    1.0
                };
                for k in 0..3 {
                    let p = v[k] * sign * if let Some(n) = &nrm { n[k].abs() } else { 1.0 };
                    if p.abs() > 1e-12 {
                        push_load(
                            &mut cases,
                            ci,
                            json!({ "type": "area", "plate": jstr(&plate, "id"), "dir": if own_axes { "n" } else { AX[k] }, "p": jnum(p) }),
                        );
                        loads_read += 1;
                    }
                }
                continue;
            }
            let ld = match a.a("AppliedLoad").href() {
                Some(x) => api.line(x)?.map(|l| (l, upper_type(api, x), x)),
                None => None,
            };
            let lt = ld.as_ref().map_or("", |(_, t, _)| t.as_str());
            let local = a.a("GlobalOrLocal").val().as_str().as_deref() == Some("LOCAL_COORDS");
            let tg = target.get(&id_key(aid)).copied();
            let mem = tg.and_then(|t| mem_by_line.get(&id_key(t)).copied());
            let node_id = tg.and_then(|t| node_by_conn.get(&id_key(t)));
            let dirs = |k: usize| -> String { if local { ["x", "y", "z"][k].to_string() } else { AX[k].to_string() } };
            if lt == "IFCSTRUCTURALLOADSINGLEFORCE" && ty == "IFCSTRUCTURALPOINTACTION" {
                let Some((ld, _, _)) = &ld else { continue };
                let fm = [
                    nm(ld, "ForceX") * f_n,
                    nm(ld, "ForceY") * f_n,
                    nm(ld, "ForceZ") * f_n,
                    nm(ld, "MomentX") * f_n * unit,
                    nm(ld, "MomentY") * f_n * unit,
                    nm(ld, "MomentZ") * f_n * unit,
                ];
                let any = |s: &[f64]| s.iter().any(|v| or0(*v) != 0.0);
                let node_name = node_id.filter(|n| n.truthy()).map(P::string).filter(|n| pos_of.contains_key(n));
                if let Some(nn) = node_name {
                    if any(&fm) {
                        push_load(
                            &mut cases,
                            ci,
                            json!({ "type": "node", "node": nn, "F": fm.iter().map(|v| jnum(*v)).collect::<Vec<_>>() }),
                        );
                        loads_read += 1;
                    }
                } else if let Some(mem) = mem {
                    let g = axis_of(mem)?;
                    let pts = rep_pts(api, &a, unit)?;
                    let at = match pts.first() {
                        Some(p) => proj(&g, p),
                        None => g.l / 2.0,
                    };
                    for k in 0..3 {
                        if or0(fm[k]) != 0.0 {
                            push_load(
                                &mut cases,
                                ci,
                                json!({ "type": "point", "member": mem.id, "dir": dirs(k), "P": jnum(fm[k]), "a": jnum(at) }),
                            );
                            loads_read += 1;
                        }
                    }
                    if any(&fm[3..]) {
                        left_out.push(json!({ "kind": "moment on a member", "case": case_name }));
                    }
                } else {
                    left_out.push(json!({ "kind": "point action on an unknown item", "case": case_name }));
                }
            } else if ty == "IFCSTRUCTURALCURVEACTION"
                && mem.is_some()
                && (lt == "IFCSTRUCTURALLOADLINEARFORCE" || lt == "IFCSTRUCTURALLOADCONFIGURATION")
            {
                let (Some(mem), Some((ld, _, _))) = (mem, &ld) else { continue };
                let g = axis_of(mem)?;
                let lf =
                    |x: &Line| [nm(x, "LinearForceX") * f_n / unit, nm(x, "LinearForceY") * f_n / unit, nm(x, "LinearForceZ") * f_n / unit];
                let pts = rep_pts(api, &a, unit)?;
                let span: Option<[f64; 2]> = if let (Some(p0), Some(p1)) = (pts.first(), pts.get(1)) {
                    let mut s = [proj(&g, p0), proj(&g, p1)];
                    if s[0] > s[1] {
                        s.swap(0, 1);
                    }
                    Some(s)
                } else {
                    None
                };
                let (w1, w2);
                if lt == "IFCSTRUCTURALLOADCONFIGURATION" {
                    let vals = list(ld, "Values")?;
                    let mut vs: Vec<Option<Line>> = Vec::new();
                    for hnd in vals {
                        vs.push(ln(api, Some(hnd))?);
                    }
                    let first_ok = vals.first().and_then(JV::href).is_some_and(|x| upper_type(api, x) == "IFCSTRUCTURALLOADLINEARFORCE");
                    let (Some(Some(first)), Some(Some(last)), true) = (vs.first(), vs.last(), vs.len() >= 2 && first_ok) else {
                        if vs.len() < 2 || !first_ok {
                            left_out.push(json!({ "kind": "line load configuration", "case": case_name }));
                            continue;
                        }
                        return terr("Cannot read properties of null");
                    };
                    w1 = lf(first);
                    w2 = lf(last);
                } else {
                    w1 = lf(ld);
                    w2 = w1;
                }
                if ["LinearMomentX", "LinearMomentY", "LinearMomentZ"].iter().any(|k| or0(nm(ld, k)) != 0.0) {
                    left_out.push(json!({ "kind": "line moment", "case": case_name }));
                }
                for k in 0..3 {
                    if or0(w1[k]) != 0.0 || or0(w2[k]) != 0.0 {
                        let mut o = json!({ "type": "udl", "member": mem.id, "dir": dirs(k), "w": jnum(w1[k]) });
                        if w2[k] != w1[k] {
                            o["w2"] = jnum(w2[k]);
                        }
                        if let Some(s) = span
                            && (s[0] > 1e-6 || s[1] < g.l - 1e-6)
                        {
                            o["a"] = jnum(s[0]);
                            o["b"] = jnum(s[1]);
                        }
                        push_load(&mut cases, ci, o);
                        loads_read += 1;
                    }
                }
            } else {
                let kind = if lt.is_empty() {
                    "load".to_string()
                } else {
                    format!("{} load", lt.trim_start_matches("IFCSTRUCTURALLOAD").to_lowercase())
                };
                left_out.push(json!({ "kind": kind, "case": case_name }));
            }
        }
    }
    // ---- combinations
    let mut combos: Vec<J> = Vec::new();
    let mut by_group: HashMap<u64, usize> = HashMap::new();
    for gid in ids(api, "IFCSTRUCTURALLOADGROUP") {
        let l = api.must(gid)?;
        if l.a("PredefinedType").val().as_str().as_deref() != Some("LOAD_COMBINATION") {
            continue;
        }
        let p = psets.get(&id_key(gid)).unwrap_or(&empty);
        let cid = match p.get("Id").filter(|v| v.truthy()) {
            Some(v) => v.string(),
            None => format!("C{}", combos.len() + 1),
        };
        let nm0 = l.a("Name").val();
        let mut k = json!({ "id": cid, "name": if nm0.truthy() { nm0.string() } else { cid.clone() }, "factors": [] });
        if let Some(lim) = p.get("Limit").and_then(P::as_str).filter(|s| s == "strength" || s == "service") {
            k["limit"] = json!(lim.as_ref());
            k["clause"] = json!(match p.get("Clause") {
                Some(v) if v.truthy() => v.string(),
                _ => String::new(),
            });
        }
        combos.push(k);
        by_group.insert(id_key(gid), combos.len() - 1);
    }
    for rid in ids(api, "IFCRELASSIGNSTOGROUPBYFACTOR") {
        let r = api.must(rid)?;
        let Some(&ki) = r.a("RelatingGroup").href().and_then(|g| by_group.get(&id_key(g))) else { continue };
        for hnd in list(&r, "RelatedObjects")? {
            if let Some(&ci) = hnd.href().and_then(|x| case_of.get(&id_key(x))) {
                let cid = cases.get(ci).map_or_else(String::new, |c| jstr(c, "id"));
                if let Some(f) = combos.get_mut(ki).and_then(|k| k.get_mut("factors")).and_then(J::as_array_mut) {
                    f.push(json!({ "case": cid, "f": jnum(nm(&r, "Factor")) }));
                }
            }
        }
    }
    if !cases.is_empty() && combos.is_empty() {
        for cs in &cases {
            let id = jstr(cs, "id");
            combos.push(json!({ "id": format!("C{id}"), "name": jstr(cs, "name"), "factors": [{ "case": id, "f": 1 }] }));
        }
    }
    Ok((plates, cases, combos, loads_read))
}

/// What `analyticalIfcInfo` counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub nodes: usize,
    pub members: usize,
    pub supports: usize,
    pub plates: usize,
    pub cases: usize,
    pub combos: usize,
    pub loads: usize,
    pub left_out: usize,
    pub ours: bool,
}

/// `analyticalIfcInfo(W, api, mid)`: what the file holds.
pub fn analytical_ifc_info(api: &mut Api) -> R<Option<Info>> {
    Ok(read_analytical_ifc(api)?.map(|r| Info {
        nodes: jarr(&r.model, "nodes").len(),
        members: jarr(&r.model, "members").len(),
        supports: jarr(&r.model, "supports").len(),
        plates: r.surface_members,
        cases: jarr(&r.model, "cases").len(),
        combos: jarr(&r.model, "combos").len(),
        loads: r.loads_read,
        left_out: r.left_out.len(),
        ours: r.ours,
    }))
}

/// `settingsFromFile(file, base)`: the settings the panel starts from when the records hold load cases: their cases
/// (loads named by member id), their combinations. Area loads are not settings (the panel has no row for them).
pub fn settings_from_file(file: &AnalyticalFile, base: &J) -> R<J> {
    let m = &file.model;
    let at: HashMap<String, &J> = jarr(m, "nodes").iter().map(|n| (jstr(n, "id"), n)).collect();
    let mut cases = Vec::new();
    for c in jarr(m, "cases") {
        let mut loads = Vec::new();
        for l in jarr(c, "loads") {
            if l.get("type").and_then(J::as_str) == Some("area") {
                continue;
            }
            if l.get("type").and_then(J::as_str) == Some("node") {
                let Some(n) = at.get(&jstr(l, "node")) else { return terr("Cannot read properties of undefined (reading 'x')") };
                loads.push(json!({ "type": "node", "at": [n.get("x"), n.get("y"), n.get("z")], "F": l.get("F") }));
            } else {
                loads.push(l.clone());
            }
        }
        cases.push(
            json!({ "id": c.get("id"), "name": c.get("name"), "kind": c.get("kind"), "selfWeight": c.get("selfWeight"), "loads": loads }),
        );
    }
    let mut out = base.as_object().cloned().unwrap_or_default();
    out.insert("cases".into(), J::Array(cases));
    out.insert("combos".into(), J::Array(jarr(m, "combos").to_vec()));
    Ok(J::Object(out))
}

/// One piece of a beam the records split into members: member index, and where it starts and ends along the beam.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub k: usize,
    pub s0: f64,
    pub s1: f64,
}

/// What `frameFromFile` gives.
#[derive(Clone, Debug)]
pub struct FrameFromFile {
    pub model: J,
    /// beam GlobalId → its pieces, in order along it
    pub parts: Vec<(String, Vec<Part>)>,
    pub nodes: Vec<J>,
    pub notes: Vec<J>,
    pub warnings: Vec<J>,
    pub left_out_file: Vec<J>,
}

/// `frameFromFile(file, analysis, { name })`: a frame the panel can run from the records (a file with no beams of its
/// own, or the records chosen over the beams): the settings' cases and combinations are used, the records' area loads
/// added to their case. A load that names a beam (not a member of the records) goes onto the members that came from
/// that beam, in their order along it.
pub fn frame_from_file(file: &AnalyticalFile, analysis: &J, name: &str) -> R<FrameFromFile> {
    use crate::draw::m::hypot3;
    let m = &file.model;
    let nodes = jarr(m, "nodes");
    let near = |p: &[f64]| -> Option<String> {
        nodes.iter().find(|n| hypot3(jf(n, "x") - gi(p, 0), jf(n, "y") - gi(p, 1), jf(n, "z") - gi(p, 2)) <= 1.0).map(|n| jstr(n, "id"))
    };
    let node_by_id = |id: &str| nodes.iter().find(|n| jstr(n, "id") == id);
    let mut lens: HashMap<String, f64> = HashMap::new();
    for b in jarr(m, "members") {
        let (Some(a), Some(z)) = (node_by_id(&jstr(b, "i")), node_by_id(&jstr(b, "j"))) else {
            return terr("Cannot read properties of undefined (reading 'x')");
        };
        lens.insert(jstr(b, "id"), hypot3(jf(z, "x") - jf(a, "x"), jf(z, "y") - jf(a, "y"), jf(z, "z") - jf(a, "z")));
    }
    let piece = |id: &str| -> f64 {
        match id.rfind('.') {
            Some(d) if d + 1 < id.len() && id[d + 1..].bytes().all(|c| c.is_ascii_digit()) => crate::js::str_num(&id[d + 1..]),
            _ => 0.0,
        }
    };
    let mut sorted: Vec<&FileMember> = file.members.iter().collect();
    sorted.sort_by(|x, y| (piece(&x.id) - piece(&y.id)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut parts: Vec<(String, Vec<Part>)> = Vec::new();
    for b in sorted {
        let Some(k) = jarr(m, "members").iter().position(|x| jstr(x, "id") == b.id) else { continue };
        if b.gid.is_empty() {
            continue;
        }
        let len = lens.get(&b.id).copied().unwrap_or(f64::NAN);
        let list = match parts.iter_mut().find(|(g, _)| *g == b.gid) {
            Some((_, l)) => l,
            None => {
                parts.push((b.gid.clone(), Vec::new()));
                match parts.last_mut() {
                    Some((_, l)) => l,
                    None => return terr("parts"),
                }
            }
        };
        let s0 = list.last().map_or(0.0, |p| p.s1);
        list.push(Part { k, s0, s1: s0 + len });
    }
    let length_of = |id: &str| -> f64 {
        lens.get(id).copied().or_else(|| parts.iter().find(|(g, _)| g == id).and_then(|(_, l)| l.last()).map(|p| p.s1)).unwrap_or(0.0)
    };
    let members = jarr(m, "members");
    let on_members = |l: &J| -> R<Vec<J>> {
        let ty = l.get("type").and_then(J::as_str).unwrap_or("");
        if ty == "floor" {
            return Ok(Vec::new());
        }
        if ty == "node" {
            let at: Vec<f64> = jarr(l, "at").iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
            let mut o = json!({ "type": "node", "F": l.get("F") });
            if let Some(n) = near(&at) {
                o["node"] = json!(n);
            }
            return Ok(vec![o]);
        }
        let member = jstr(l, "member");
        if lens.contains_key(&member) {
            return Ok(vec![l.clone()]);
        }
        let Some((_, list)) = parts.iter().find(|(g, _)| *g == member) else { return Ok(Vec::new()) };
        let Some(last) = list.last() else { return terr("Cannot read properties of undefined") };
        let mid_of = |k: usize| members.get(k).map(|b| jstr(b, "id")).unwrap_or_default();
        if ty == "point" {
            let a = jf(l, "a");
            let q = list.iter().find(|x| a >= x.s0 - 1e-9 && a <= x.s1 + 1e-9).unwrap_or(last);
            return Ok(vec![
                json!({ "type": "point", "member": mid_of(q.k), "dir": l.get("dir"), "P": l.get("P"), "a": jnum(crate::js::max(0.0, a - q.s0)) }),
            ]);
        }
        let a0 = l.get("a").and_then(J::as_f64).unwrap_or(0.0);
        let b0 = l.get("b").and_then(J::as_f64).unwrap_or(last.s1);
        let lw = jf(l, "w");
        let w2 = l.get("w2").and_then(J::as_f64).unwrap_or(lw);
        let w_at = |x: f64| if b0 > a0 { lw + (w2 - lw) * (x - a0) / (b0 - a0) } else { lw };
        let mut out = Vec::new();
        for q in list {
            let x0 = crate::js::max(a0, q.s0);
            let x1 = crate::js::min(b0, q.s1);
            if x1 - x0 > 1e-6 {
                out.push(json!({ "type": "udl", "member": mid_of(q.k), "dir": l.get("dir"), "w": jnum(w_at(x0)), "w2": jnum(w_at(x1)), "a": jnum(x0 - q.s0), "b": jnum(x1 - q.s0) }));
            }
        }
        Ok(out)
    };
    let mut n_area = 0usize;
    let mut cases: Vec<J> = Vec::new();
    for c in jarr(analysis, "cases") {
        let cid = c.get("id");
        let area: Vec<J> = if file.has_cases {
            jarr(m, "cases")
                .iter()
                .find(|q| q.get("id") == cid)
                .map(|q| jarr(q, "loads").iter().filter(|l| l.get("type").and_then(J::as_str) == Some("area")).cloned().collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        n_area += area.len();
        let mut loads = Vec::new();
        for l in total_lines(jarr(c, "loads"), &length_of) {
            loads.extend(on_members(&l)?);
        }
        loads.extend(area);
        cases.push(
            json!({ "id": c.get("id"), "name": c.get("name"), "kind": c.get("kind"), "selfWeight": c.get("selfWeight"), "loads": loads }),
        );
    }
    let mut raw = m.clone();
    raw["name"] = json!(name);
    raw["cases"] = J::Array(cases);
    match analysis.get("combos") {
        Some(c) => raw["combos"] = c.clone(),
        None => {
            if let Some(o) = raw.as_object_mut() {
                o.remove("combos");
            }
        }
    }
    let floors: Vec<J> = analysis.get("concrete").map(|c| jarr(c, "floors").to_vec()).unwrap_or_default();
    raw["diaphragms"] = J::Array(diaphragms_of(&floors));
    let an_cases = analysis.get("cases").cloned().unwrap_or_else(|| json!([]));
    floor_load_cases(&mut raw, &an_cases);
    let cleaned = clean_frame(&raw).map_err(|e| JsErr(format!("cleanFrame: {e}")))?;
    let model = cleaned.get("model").cloned().unwrap_or(J::Null);
    let mut notes = vec![json!({ "key": "frame.note.from-file", "n": jarr(&model, "members").len() })];
    if n_area > 0 {
        notes.push(json!({ "key": "frame.note.file-area", "n": n_area }));
    }
    let mut warnings = jarr(&cleaned, "warnings").to_vec();
    warnings.extend(file.warnings.iter().cloned());
    let node_list = jarr(&model, "nodes").iter().map(|n| json!({ "id": n.get("id"), "p": [n.get("x"), n.get("y"), n.get("z")] })).collect();
    Ok(FrameFromFile { model, parts, nodes: node_list, notes, warnings, left_out_file: file.left_out.clone() })
}
