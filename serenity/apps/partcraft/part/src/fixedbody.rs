//! fixedbody.js (0.17.0) — a body that has left its history (0.15 MW.743). A body of the built part is written as exact solid data
//! (its triangles, and for every face the exact surface it lies on) with its name, colours and material, and read back as a fixed
//! body: an import feature with `fixed: true`. A face with no exact surface (a spline, loft or sweep side, a modelled thread) is
//! refused in words, never stored as facets, unless it was facets already (a body from a mesh).

use crate::bodies_rows::clean_body_name;
use crate::body_export::{list_bodies, material_of_body};
use crate::mesh_import::{MeshError, encode_mesh, sealed_mesh};
use crate::part_free::{FREE_TYPES, fits, record_of_face};
use crate::vec::{self as v, V3};
use crate::{js, jv};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const MESH_DATA: [&str; 3] = ["import", "generated", "addonfeature"];

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn unit(a: V3) -> Option<V3> {
    let l = js::hypot3(a[0], a[1], a[2]);
    if l > 0.0 { Some([a[0] / l, a[1] / l, a[2] / l]) } else { None }
}
fn has3(x: Option<&Value>) -> bool {
    jv::truthy(x)
}

/// `exactSurfaceOf(f)`: a face record of the build → the exact surface it lies on, or None (spline sides, threads, ellipsoids, unnamed).
pub fn exact_surface_of(f: &Value) -> Option<Value> {
    if !jv::truthy(Some(f)) {
        return None;
    }
    let s = f.get("surf").filter(|s| jv::truthy(Some(s)));
    let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
    let s_ty = s.and_then(|s| s.get("type")).and_then(Value::as_str);
    if ty == "plane" {
        let n = f.get("n").filter(|n| has3(Some(n))).and_then(|n| unit(p3(Some(n))));
        let o = f.get("o").filter(|o| has3(Some(o))).or_else(|| f.get("at"));
        return match (n, o) {
            (Some(n), Some(o)) if has3(Some(o)) => Some(json!({"type": "plane", "n": jv::pt3(n), "o": jv::pt3(p3(Some(o)))})),
            _ => None,
        };
    }
    if ty == "cylinder" {
        let a = f.get("axis").filter(|a| jv::truthy(Some(a))).or_else(|| s.filter(|_| s_ty == Some("cylinder")));
        let r = f.get("r").filter(|r| !r.is_null()).or_else(|| s.and_then(|s| s.get("r")));
        let d = a.and_then(|a| unit(p3(a.get("d"))));
        let r = jv::as_num(r).unwrap_or(f64::NAN);
        return match (a, d) {
            (Some(a), Some(d)) if has3(a.get("o")) && r > 0.0 => {
                Some(json!({"type": "cylinder", "o": jv::pt3(p3(a.get("o"))), "d": jv::pt3(d), "r": jv::num(r)}))
            }
            _ => None,
        };
    }
    if ty == "thread" {
        return None;
    }
    let s = s?;
    let k = jv::n(s, "k");
    let r = jv::n(s, "r");
    match s_ty {
        Some("cone") if k > 0.0 => {
            unit(p3(s.get("d"))).map(|d| json!({"type": "cone", "o": jv::pt3(p3(s.get("o"))), "d": jv::pt3(d), "k": jv::num(k)}))
        }
        Some("sphere") if r > 0.0 => {
            let c = s.get("c").filter(|c| jv::truthy(Some(c))).or_else(|| s.get("o"));
            Some(json!({"type": "sphere", "c": jv::pt3(p3(c)), "r": jv::num(r)}))
        }
        Some("torus") if r > 0.0 && jv::n(s, "R") > r => {
            let c = s.get("c").filter(|c| jv::truthy(Some(c))).or_else(|| s.get("o"));
            unit(p3(s.get("d")))
                .map(|d| json!({"type": "torus", "c": jv::pt3(p3(c)), "d": jv::pt3(d), "R": jv::num(jv::n(s, "R")), "r": jv::num(r)}))
        }
        _ => None,
    }
}

/// A body's mesh as the regen keeps it: positions, indices and the per-triangle tables.
struct M {
    pos: Vec<f64>,
    idx: Vec<usize>,
}
impl M {
    fn of(m: &Value) -> M {
        M {
            pos: jv::arr(m.get("positions")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect(),
            idx: jv::arr(m.get("indices")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(0.0) as usize).collect(),
        }
    }
    fn pt(&self, vi: usize) -> V3 {
        let g = |k: usize| self.pos.get(vi * 3 + k).copied().unwrap_or(f64::NAN);
        [g(0), g(1), g(2)]
    }
    fn corner(&self, t: usize, k: usize) -> V3 {
        self.pt(self.idx.get(t * 3 + k).copied().unwrap_or(0))
    }
}

/// `flatPlane(m, tris, size)`: the plane every corner of these triangles lies on (to the 32 bits the mesh holds), or None.
fn flat_plane(m: &M, tris: &[usize], size: f64) -> Option<Value> {
    let (mut n, mut c, mut area) = ([0.0; 3], [0.0; 3], 0.0);
    for &t in tris {
        let p = [m.corner(t, 0), m.corner(t, 1), m.corner(t, 2)];
        let x = v::cross(v::sub(p[1], p[0]), v::sub(p[2], p[0]));
        let a = js::hypot3(x[0], x[1], x[2]) / 2.0;
        area += a;
        for k in 0..3 {
            n[k] += x[k] / 2.0;
            c[k] += a * (p[0][k] + p[1][k] + p[2][k]) / 3.0;
        }
    }
    let u = unit(n)?;
    if !(area > 0.0) {
        return None;
    }
    let o = [c[0] / area, c[1] / area, c[2] / area];
    let tol = 4e-6 * size + 1e-6;
    for &t in tris {
        for k in 0..3 {
            if v::dot(v::sub(m.corner(t, k), o), u).abs() > tol {
                return None;
            }
        }
    }
    Some(json!({"type": "plane", "n": jv::pt3(u), "o": jv::pt3(o)}))
}

/// `liesOn(q, m, tris, size, resolution)`: do all corners of these triangles lie on the surface the build named?
fn lies_on(q: &Value, m: &M, tris: &[usize], size: f64, resolution: f64) -> bool {
    let res = if resolution == 0.0 || resolution.is_nan() { 64.0 } else { resolution };
    let sag = 1.5 * (1.0 - js::cos(std::f64::consts::PI / js::max(8.0, res)));
    let ty = q.get("type").and_then(Value::as_str).unwrap_or("");
    let reach = match ty {
        "cylinder" | "sphere" => jv::n(q, "r"),
        "torus" => jv::n(q, "R") + jv::n(q, "r"),
        "cone" => size,
        _ => 0.0,
    };
    let tol = 4e-6 * size + 1e-5 + sag * reach;
    for &t in tris {
        for k in 0..3 {
            let p = m.corner(t, k);
            let d = match ty {
                "plane" => v::dot(v::sub(p, p3(q.get("o"))), p3(q.get("n"))),
                "sphere" => js::hypot(&v::sub(p, p3(q.get("c")))) - jv::n(q, "r"),
                _ => {
                    let o = q.get("o").filter(|o| jv::truthy(Some(o))).or_else(|| q.get("c"));
                    let vv = v::sub(p, p3(o));
                    let qd = p3(q.get("d"));
                    let h = v::dot(vv, qd);
                    let rho = js::hypot3(vv[0] - qd[0] * h, vv[1] - qd[1] * h, vv[2] - qd[2] * h);
                    match ty {
                        "cylinder" => rho - jv::n(q, "r"),
                        "cone" => (rho - h * jv::n(q, "k")) / js::sqrt(1.0 + jv::n(q, "k") * jv::n(q, "k")),
                        _ => js::hypot2(rho - jv::n(q, "R"), h) - jv::n(q, "r"),
                    }
                }
            };
            if !(d.abs() <= tol) {
                return false;
            }
        }
    }
    true
}

fn key_of(q: &Value) -> String {
    let ty = q.get("type").and_then(Value::as_str).unwrap_or("");
    if FREE_TYPES.contains(&ty) {
        return jv::stringify(q);
    }
    let mut nums: Vec<f64> = Vec::new();
    if ty == "plane" {
        nums.extend(p3(q.get("n")));
        nums.push(v::dot(p3(q.get("n")), p3(q.get("o"))));
    } else {
        let o = q.get("o").filter(|o| jv::truthy(Some(o))).or_else(|| q.get("c"));
        nums.extend(p3(o));
        nums.extend(jv::arr(q.get("d")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)));
        for k in ["r", "R", "k"] {
            nums.push(q.get(k).filter(|x| !x.is_null()).and_then(|x| jv::as_num(Some(x))).unwrap_or(0.0));
        }
    }
    let parts: Vec<String> = nums.iter().map(|x| js::to_precision(if x.abs() < 1e-9 { 0.0 } else { *x }, 12)).collect();
    format!("{ty}:{}", parts.join(","))
}

/// `cut(m, tris, weld)`: the body's own triangles with their corners shared; `weld`: also join corners at one spot.
fn cut(m: &M, tris: &[usize], weld: bool) -> (Vec<f64>, Vec<u32>) {
    let mut at_i: HashMap<usize, u32> = HashMap::new();
    let mut at_k: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut pos: Vec<f64> = Vec::new();
    let mut indices = vec![0u32; tris.len() * 3];
    for (i, &t) in tris.iter().enumerate() {
        for k in 0..3 {
            let vi = m.idx.get(t * 3 + k).copied().unwrap_or(0);
            let p = m.pt(vi);
            let n = if weld {
                let key = (js::round(p[0] * 1e5) as i64, js::round(p[1] * 1e5) as i64, js::round(p[2] * 1e5) as i64);
                let next = (pos.len() / 3) as u32;
                *at_k.entry(key).or_insert_with(|| {
                    pos.extend_from_slice(&p);
                    next
                })
            } else {
                let next = (pos.len() / 3) as u32;
                *at_i.entry(vi).or_insert_with(|| {
                    pos.extend_from_slice(&p);
                    next
                })
            };
            indices[i * 3 + k] = n;
        }
    }
    (pos, indices)
}

/// `captureBody(part, regen, body, { free })`: → `{ ok: true, id, name, mesh, volume, bbox, solids, fcol?, material?, info? }` or
/// `{ ok: false, why, name, face? }`. `body`: `{ id, name, tris, volume, bbox }` (listBodies). `Err`: the JS throws (an empty body).
pub fn capture_body(part: &Value, regen: &Value, body: &Value, free: bool) -> Result<Value, MeshError> {
    let mv = regen.get("mesh").unwrap_or(&Value::Null);
    let m = M::of(mv);
    let faces = jv::arr(regen.get("faces"));
    let lo = p3(body.get("bbox").and_then(|b| b.get("min")));
    let hi = p3(body.get("bbox").and_then(|b| b.get("max")));
    let size = js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
    let body_tris: Vec<usize> = jv::arr(body.get("tris")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(0.0) as usize).collect();
    let tri_face = jv::arr(mv.get("triFace"));
    let res = jv::as_num(part.get("resolution")).unwrap_or(f64::NAN);
    let maker_type = |t: usize| -> Option<String> {
        let feat_ids = mv.get("featIds").filter(|x| jv::truthy(Some(x)));
        let tf = mv.get("triFeature").filter(|x| jv::truthy(Some(x)));
        let id = match (feat_ids, tf) {
            (Some(fi), Some(tf)) => jv::arr(Some(fi)).get(jv::as_num(jv::arr(Some(tf)).get(t)).unwrap_or(f64::NAN) as usize).cloned(),
            _ => None,
        };
        let id = id?;
        jv::arr(part.get("features")).iter().find(|f| f.get("id") == Some(&id)).map(|f| js::str_of(f.get("type")))
    };
    // faces in the order of first appearance
    let mut order: Vec<i64> = Vec::new();
    let mut by_face: HashMap<i64, Vec<usize>> = HashMap::new();
    for &t in &body_tris {
        let k = jv::as_num(tri_face.get(t)).unwrap_or(f64::NAN) as i64;
        by_face
            .entry(k)
            .or_insert_with(|| {
                order.push(k);
                Vec::new()
            })
            .push(t);
    }
    let mut surfs: Vec<Value> = Vec::new();
    let mut ix: HashMap<String, usize> = HashMap::new();
    let mut surf_of_tri: HashMap<usize, i64> = HashMap::new();
    for k in order {
        let list = &by_face[&k];
        let face = if k >= 0 { faces.get(k as usize) } else { None };
        let mut q = if k >= 0 { face.and_then(exact_surface_of) } else { None };
        if let Some(qq) = &q {
            if !lies_on(qq, &m, list, size, res) {
                q = None;
            }
        }
        if q.is_none() && free && k >= 0 {
            if let Some(face) = face {
                let corners: Vec<V3> = list.iter().flat_map(|&t| (0..3).map(move |i| (t, i))).map(|(t, i)| m.corner(t, i)).collect();
                if let Some(rec) = record_of_face(face, &corners) {
                    if fits(&rec, &corners, size, res) {
                        q = Some(rec);
                    }
                }
            }
        }
        if q.is_none() {
            let mesh = list.iter().all(|&t| maker_type(t).is_some_and(|ty| MESH_DATA.contains(&ty.as_str())));
            if k >= 0 && face.is_some_and(|f| jv::truthy(Some(f))) && face.is_some_and(|f| !jv::is_str(f.get("type"), "thread")) {
                q = flat_plane(&m, list, size);
            }
            if q.is_none() && !mesh {
                let why = if face.is_some_and(|f| jv::is_str(f.get("type"), "thread")) { "thread" } else { "curved" };
                let mut r = json!({"ok": false, "why": why, "name": body.get("name").cloned().unwrap_or(Value::Null)});
                if let Some(n) = face.and_then(|f| f.get("name")).filter(|n| jv::truthy(Some(n))) {
                    jv::set(&mut r, "face", n.clone());
                }
                return Ok(r);
            }
        }
        let mut j: i64 = -1;
        if let Some(q) = q {
            let key = key_of(&q);
            let next = surfs.len();
            let e = *ix.entry(key).or_insert_with(|| {
                surfs.push(q);
                next
            });
            j = e as i64;
        }
        for &t in list {
            surf_of_tri.insert(t, j);
        }
    }
    let (mut pos, mut idx) = cut(&m, &body_tris, false);
    let mut closed = sealed_mesh(&pos, &idx)?.closed;
    if !closed {
        (pos, idx) = cut(&m, &body_tris, true);
        closed = sealed_mesh(&pos, &idx)?.closed;
    }
    if !closed {
        return Ok(json!({"ok": false, "why": "open", "name": body.get("name").cloned().unwrap_or(Value::Null)}));
    }
    let tri_surf: Vec<i64> = body_tris.iter().map(|t| surf_of_tri.get(t).copied().unwrap_or(-1)).collect();
    let mesh = encode_mesh(&pos, &idx, if surfs.is_empty() { None } else { Some((surfs.as_slice(), tri_surf.as_slice())) });
    // colours: the body's one colour, or a colour per triangle
    let tri_style = mv.get("triStyle").filter(|x| jv::truthy(Some(x)));
    let styles = jv::arr(mv.get("styles"));
    let colours: Vec<Option<String>> = body_tris
        .iter()
        .map(|&t| {
            let s = tri_style.and_then(|ts| jv::arr(Some(ts)).get(t)).and_then(|x| jv::as_num(Some(x)));
            match s {
                Some(s) if s >= 0.0 => {
                    styles.get(s as usize).and_then(|st| st.get("colour")).filter(|c| jv::truthy(Some(c))).map(|c| js::str_of(Some(c)))
                }
                _ => None,
            }
        })
        .collect();
    let one: Option<String> = if colours.iter().all(|c| *c == colours[0]) { colours[0].clone() } else { None };
    let mut fcol = None;
    if one.is_none() && colours.iter().any(Option::is_some) {
        let mut pal: Vec<String> = Vec::new();
        let mut r: Vec<f64> = Vec::new();
        for c in &colours {
            let mut p: i64 = -1;
            if let Some(c) = c {
                p = match pal.iter().position(|x| x == c) {
                    Some(i) => i as i64,
                    None => {
                        pal.push(c.clone());
                        (pal.len() - 1) as i64
                    }
                };
            }
            if r.len() >= 2 && r[r.len() - 1] == p as f64 {
                let n = r.len();
                r[n - 2] += 1.0;
            } else {
                r.push(1.0);
                r.push(p as f64);
            }
        }
        fcol = Some(json!({"p": pal, "r": jv::nums(&r)}));
    }
    let bn = clean_body_name(body.get("name"));
    let name = if bn.is_empty() { "Body".to_string() } else { bn };
    let bid = js::str_of(body.get("id"));
    let material = material_of_body(part, Some(regen), &bid, &[]);
    let mut info = part.get("bodyInfo").and_then(|b| b.get(&bid)).filter(|x| jv::truthy(Some(x))).cloned().unwrap_or_else(|| json!({}));
    jv::del(&mut info, "material");
    let mut solid = json!({"name": name});
    if let Some(c) = &one {
        jv::set(&mut solid, "colour", c.clone().into());
    }
    jv::set(&mut solid, "tris", json!(body_tris.len()));
    let mut out = json!({"ok": true, "id": body.get("id").cloned().unwrap_or(Value::Null), "name": name, "mesh": mesh, "volume": body.get("volume").cloned().unwrap_or(Value::Null),
        "bbox": body.get("bbox").cloned().unwrap_or(Value::Null), "solids": [solid]});
    if let Some(f) = fcol {
        jv::set(&mut out, "fcol", f);
    }
    if jv::truthy(Some(&material)) {
        jv::set(&mut out, "material", material);
    }
    if info.as_object().is_some_and(|o| !o.is_empty()) {
        jv::set(&mut out, "info", info);
    }
    Ok(out)
}

/// `addFixedBody(part, cap, fileName, { alone })`: the fixed body as a new feature of the part; returns it.
pub fn add_fixed_body(part: &mut Value, cap: &Value, file_name: Option<&str>, alone: bool) -> Result<Value, String> {
    let taken: HashSet<String> = jv::arr(part.get("features")).iter().map(|f| js::str_of(f.get("name"))).collect();
    let cname = js::str_of(cap.get("name"));
    let mut name = js::slice16(&cname, 56);
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{} {n}", js::slice16(&cname, 54));
        n += 1;
    }
    let fname = file_name.map_or_else(|| cname.clone(), str::to_string);
    let mut props = json!({"name": name, "file": js::slice16(&fname, 200), "mesh": cap["mesh"], "units": "mm", "up": "y", "op": "add", "fixed": true, "solids": cap["solids"]});
    if jv::truthy(cap.get("fcol")) {
        jv::set(&mut props, "fcol", cap["fcol"].clone());
    }
    let f = crate::part::add_feature(part, "import", &props)?;
    if let Some(info) = cap.get("info").filter(|i| jv::truthy(Some(i))) {
        let mut e = info.clone();
        jv::del(&mut e, "name");
        if e.as_object().is_some_and(|o| !o.is_empty()) {
            if !part.get("bodyInfo").is_some_and(|b| jv::truthy(Some(b))) {
                jv::set(part, "bodyInfo", json!({}));
            }
            if let Some(b) = part.get_mut("bodyInfo") {
                jv::set(b, &js::str_of(f.get("id")), e);
            }
        }
    }
    if let Some(m) = cap.get("material").filter(|m| jv::truthy(Some(m))) {
        let pm = part.get("material").filter(|x| jv::truthy(Some(x)));
        if alone && pm.is_none() {
            jv::set(part, "material", m.clone());
        } else if !(pm.is_some_and(|p| p.get("name") == m.get("name") && p.get("density") == m.get("density"))) {
            crate::bodies_rows::set_body_material(part, &js::str_of(f.get("id")), Some(m));
        }
    }
    Ok(f)
}

/// Keys of the part that stay: they name no step, or are cleaned against the steps when the file is read.
const KEEP: [&str; 43] = [
    "format",
    "version",
    "name",
    "units",
    "resolution",
    "seq",
    "rollback",
    "features",
    "props",
    "material",
    "drawing",
    "sizeUnits",
    "measureUnits",
    "ownUnit",
    "printClearance",
    "nozzle",
    "printChoice",
    "supportMarks",
    "supportOnlyMarked",
    "print3mfKept",
    "attachments",
    "refpics",
    "refpicData",
    "addonData",
    "addonBodies",
    "notes",
    "bimLink",
    "stdPart",
    "exportVisibleOnly",
    "exportSavedView",
    "fileColours",
    "webPage",
    "paramForm",
    "homeView",
    "exportOnSave",
    "exportRecord",
    "exportDesigns",
    "keepExportDesigns",
    "stock",
    "bodyInfo",
    "combView",
    "filaments",
    "printObjects",
];

fn has(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(x) => jv::truthy(Some(x)),
        None => false,
    }
}

/// `whatGoes(part)`: what a person loses, as keys. Only what the part really has.
pub fn what_goes(part: &Value) -> Vec<String> {
    let feats = jv::arr(part.get("features"));
    let ty = |pre: &dyn Fn(&str) -> bool| feats.iter().any(|f| pre(&js::str_of(f.get("type"))));
    let g = |k: &str| part.get(k);
    let mut out = vec!["steps".to_string()];
    let params = part.get("params");
    if has(params.and_then(|p| p.get("vars"))) || has(params.and_then(|p| p.get("links"))) || has(g("paramGroups")) || has(g("picParams")) {
        out.push("params".into());
    }
    if has(g("configs")) || has(g("rules")) {
        out.push("configs".into());
    }
    if has(g("drawing")) {
        out.push("drawing".into());
    }
    if has(g("studies")) || has(g("laser")) {
        out.push("studies".into());
    }
    if ty(&|t| t.starts_with("sheet")) {
        out.push("sheet".into());
    }
    if ty(&|t| t == "member") {
        out.push("cutlist".into());
    }
    if ty(&|t| t == "thread" || t == "hole") {
        out.push("callouts".into());
    }
    if [
        "checks",
        "annotations",
        "decals",
        "selSets",
        "expects",
        "connectors",
        "askPins",
        "folders",
        "makeRules",
        "sheetCheck",
        "savedViews",
    ]
    .iter()
    .any(|k| has(g(k)))
    {
        out.push("marks".into());
    }
    let rb = g("rollback").filter(|r| !r.is_null()).and_then(Value::as_f64);
    if feats.iter().any(|f| jv::truthy(f.get("suppressed"))) || rb.is_some_and(|r| r < feats.len() as f64) {
        out.push("off".into());
    }
    if has(g("mate")) || has(g("connectors")) {
        out.push("mates".into());
    }
    out
}

/// `planDrop(part, regen)`: → `{ ok: true, bodies, lost, volume }` or `{ ok: false, why, ... }`. `regen.results`: an object of
/// id → `{ status }` (the JS's Map).
pub fn plan_drop(part: &Value, regen: &Value) -> Result<Value, MeshError> {
    if !jv::truthy(regen.get("results")) {
        return Ok(json!({"ok": false, "why": "nothing"}));
    }
    let feats = jv::arr(part.get("features"));
    let built = match part.get("rollback").filter(|r| !r.is_null()).and_then(Value::as_f64) {
        None => feats.len(),
        Some(r) => r.max(0.0) as usize,
    };
    for f in feats.iter().take(built) {
        let r = regen.get("results").and_then(|m| m.get(js::str_of(f.get("id"))));
        if jv::truthy(f.get("suppressed")) {
            continue;
        }
        if jv::is_str(f.get("type"), "import") && !jv::arr(f.get("refSolids")).is_empty() {
            return Ok(json!({"ok": false, "why": "refsolids", "name": f.get("name")}));
        }
        if r.is_some_and(|r| jv::is_str(r.get("status"), "error") || jv::is_str(r.get("status"), "skipped")) {
            return Ok(json!({"ok": false, "why": "failing", "name": f.get("name")}));
        }
    }
    if feats
        .iter()
        .all(|f| jv::is_str(f.get("type"), "import") && (jv::truthy(f.get("fixed")) || f.get("reference") == Some(&Value::Bool(true))))
    {
        return Ok(json!({"ok": false, "why": "already"}));
    }
    let linked: HashSet<String> =
        feats.iter().filter(|f| jv::truthy(f.get("lk")) && !jv::truthy(f.get("suppressed"))).map(|f| js::str_of(f.get("id"))).collect();
    let list: Vec<_> =
        list_bodies(part, Some(regen)).into_iter().filter(|b| !linked.contains(b.id.split(':').next().unwrap_or(""))).collect();
    if list.is_empty() {
        return Ok(json!({"ok": false, "why": "nothing"}));
    }
    let mut bodies = Vec::new();
    for b in &list {
        let c = capture_body(part, regen, &b.to_json(), false)?;
        if c.get("ok") != Some(&Value::Bool(true)) {
            return Ok(c);
        }
        bodies.push(c);
    }
    let vol = bodies.iter().fold(0.0, |a, b| a + jv::n(b, "volume"));
    Ok(json!({"ok": true, "bodies": bodies, "lost": what_goes(part), "volume": jv::num(vol)}))
}

/// `applyDrop(part, plan)`: replaces the steps of `part` in place (one undo step is the caller's).
pub fn apply_drop(part: &mut Value, plan: &Value) -> Result<(), String> {
    let refs: Vec<Value> = jv::arr(part.get("features"))
        .iter()
        .filter(|f| {
            jv::is_str(f.get("type"), "import")
                && (f.get("reference") == Some(&Value::Bool(true)) || jv::truthy(f.get("lk")))
                && !jv::truthy(f.get("suppressed"))
        })
        .cloned()
        .collect();
    let old_info = part.get("bodyInfo").cloned().unwrap_or_else(|| json!({}));
    jv::set(part, "features", Value::Array(refs.clone()));
    jv::set(part, "rollback", Value::Null);
    let keys: Vec<String> = part.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    for k in keys {
        if !KEEP.contains(&k.as_str()) {
            jv::del(part, &k);
        }
    }
    jv::del(part, "bodyInfo");
    if let Some(o) = old_info.as_object() {
        for (id, e) in o {
            let head = id.split(':').next().unwrap_or("");
            if refs.iter().any(|f| jv::is_str(f.get("id"), head)) {
                if !part.get("bodyInfo").is_some_and(|b| jv::truthy(Some(b))) {
                    jv::set(part, "bodyInfo", json!({}));
                }
                if let Some(b) = part.get_mut("bodyInfo") {
                    jv::set(b, id, e.clone());
                }
            }
        }
    }
    for cap in jv::arr(plan.get("bodies")) {
        add_fixed_body(part, cap, None, false)?;
    }
    Ok(())
}
