//! The bodies of a built part and what leaves the app (0.17.0): bodies.js (`meshWhere`, `bodyMesh`, `paintRemoved`, `exportBodies`,
//! `exportRegen`, `exportMesh`, `referenceMesh`), body-shells.js (`listBodies`, `makerOf`), body-material.js (`bodyRows`,
//! `materialOfBody`, `ownMaterial`, `weighPart`, `weightMaterial`) and drawing-body-list.js (`bodyGroups`, `bodyListRows`,
//! `bodyNumbers`, `bodyPointFor`, `bodyHit`, `bodyPointInView`).
//!
//! A rebuild (`regen`) is the JSON shape the JS has: `mesh` { positions, indices, triFace, triFeature, triStyle, styles, featIds },
//! `faceBody`, `bodies` [{ id, volume, bbox }], `results`, `stats`. The imported reference bodies of refimport.js
//! (`referenceImports(part)`: they need meshimport.js, import-place.js and kicad-layers.js to turn a feature's mesh into
//! positions) come in as `apart`: the list the JS function answers, `[]` for a part without any.

use crate::bodies_rows as br;
use crate::i18n::t;
use crate::js;
use crate::jv;
use crate::re;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

type V3 = [f64; 3];

fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn idx_list(v: Option<&Value>) -> Vec<usize> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).map_or(usize::MAX, |f| if f >= 0.0 { f as usize } else { usize::MAX })).collect()
}
fn ints(v: Option<&Value>) -> Vec<i64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).map_or(i64::MIN, |f| f as i64)).collect()
}
fn arr_nums(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| jv::num(*x)).collect())
}
fn arr_usize(v: &[usize]) -> Value {
    Value::Array(v.iter().map(|x| Value::from(*x as u64)).collect())
}

/// A mesh read out of its JSON.
struct M {
    pos: Vec<f64>,
    idx: Vec<usize>,
}
impl M {
    fn of(m: &Value) -> M {
        M { pos: nums(m.get("positions")), idx: idx_list(m.get("indices")) }
    }
    /// `pt(m, i)`: vertex i.
    fn pt(&self, i: usize) -> V3 {
        let g = |k: usize| i.checked_mul(3).and_then(|b| self.pos.get(b + k)).copied().unwrap_or(f64::NAN);
        [g(0), g(1), g(2)]
    }
    /// The vertex index of corner `k` of triangle `t`.
    fn corner(&self, t: usize, k: usize) -> usize {
        self.idx.get(t * 3 + k).copied().unwrap_or(usize::MAX)
    }
    fn tri(&self, t: usize) -> [V3; 3] {
        [self.pt(self.corner(t, 0)), self.pt(self.corner(t, 1)), self.pt(self.corner(t, 2))]
    }
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn r1(v: f64) -> f64 {
    js::round(v * 1e4) / 1e4
}

/// `measure(m, tris)`: the volume and the box of some triangles.
fn measure(m: &M, tris: &[usize]) -> (f64, V3, V3) {
    let mut v = 0.0;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let o = tris.first().map_or([0.0; 3], |t| m.pt(m.corner(*t, 0)));
    for t in tris {
        let p = m.tri(*t);
        for q in &p {
            for k in 0..3 {
                lo[k] = js::min(lo[k], q[k]);
                hi[k] = js::max(hi[k], q[k]);
            }
        }
        v += dot(sub(p[0], o), cross(sub(p[1], o), sub(p[2], o))) / 6.0;
    }
    (v, lo, hi)
}
fn box_json(lo: V3, hi: V3) -> Value {
    json!({"min": arr_nums(&lo), "max": arr_nums(&hi)})
}

/// Is p inside the closed shell `tris`? (A ray along a skew direction; an odd number of hits.)
fn inside(m: &M, tris: &[usize], p: V3) -> bool {
    let d = [0.5377, 0.6216, 0.5693];
    let mut n = 0usize;
    for t in tris {
        let [a, b, c] = m.tri(*t);
        let (e1, e2) = (sub(b, a), sub(c, a));
        let h = cross(d, e2);
        let det = dot(e1, h);
        if det.abs() < 1e-14 {
            continue;
        }
        let s = sub(p, a);
        let u = dot(s, h) / det;
        if u < 0.0 || u > 1.0 {
            continue;
        }
        let q = cross(s, e1);
        let v = dot(d, q) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        if dot(e2, q) / det > 1e-9 {
            n += 1;
        }
    }
    n % 2 == 1
}

struct Shell {
    tris: Vec<usize>,
    volume: f64,
    lo: V3,
    hi: V3,
}
/// The connected shells of a mesh, a cavity kept with the solid around it: the triangle numbers of each.
fn shells(m: &M) -> Vec<Vec<usize>> {
    let nv = m.pos.len() / 3;
    let mut up: Vec<usize> = (0..nv).collect();
    fn find(up: &mut [usize], mut x: usize) -> usize {
        while up.get(x).copied().unwrap_or(x) != x {
            let p = up[x];
            up[x] = up.get(p).copied().unwrap_or(p);
            x = up[x];
        }
        x
    }
    let nt = m.idx.len() / 3;
    for t in 0..nt {
        let a = find(&mut up, m.corner(t, 0));
        for k in 1..3 {
            let b = find(&mut up, m.corner(t, k));
            if a != b && b < up.len() {
                up[b] = a;
            }
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut by: HashMap<usize, Vec<usize>> = HashMap::new();
    for t in 0..nt {
        let r = find(&mut up, m.corner(t, 0));
        by.entry(r)
            .or_insert_with(|| {
                order.push(r);
                Vec::new()
            })
            .push(t);
    }
    let all: Vec<Shell> = order
        .iter()
        .filter_map(|r| by.remove(r))
        .map(|tris| {
            let (volume, lo, hi) = measure(m, &tris);
            Shell { tris, volume, lo, hi }
        })
        .collect();
    let (mut outer, voids): (Vec<Shell>, Vec<Shell>) = all.into_iter().partition(|s| s.volume > 0.0);
    for v in voids.into_iter().filter(|v| v.volume <= 0.0) {
        let p = v.tris.first().map_or([f64::NAN; 3], |t| m.pt(m.corner(*t, 0)));
        let mut best: Option<usize> = None;
        for (i, s) in outer.iter().enumerate() {
            let boxed = (0..3).all(|k| s.lo[k] <= v.lo[k]) && (0..3).all(|k| s.hi[k] >= v.hi[k]);
            if boxed && inside(m, &s.tris, p) && best.is_none_or(|b| s.volume < outer[b].volume) {
                best = Some(i);
            }
        }
        if let Some(i) = best {
            outer[i].tris.extend(v.tris.iter().copied());
            outer[i].volume += v.volume;
        }
    }
    outer
        .into_iter()
        .map(|mut s| {
            s.tris.sort_unstable();
            s.tris
        })
        .collect()
}

/// `makerOf(part, m, tris)`: the earliest step of the history among these triangles, as its index in `features`.
fn maker_of(part: &Value, m: &Value, tris: &[usize]) -> Option<usize> {
    let tf = m.get("triFeature").filter(|v| jv::truthy(Some(v))).map(|v| ints(Some(v)));
    let feat_ids = jv::arr(m.get("featIds"));
    let feats = jv::arr(part.get("features"));
    let mut best = usize::MAX;
    for t in tris {
        let k = match &tf {
            Some(v) => v.get(*t).copied().unwrap_or(i64::MIN),
            None => -1,
        };
        if k < 0 {
            continue;
        }
        let want = usize::try_from(k).ok().and_then(|k| feat_ids.get(k));
        if let Some(i) = feats.iter().position(|f| jv::strict_eq(f.get("id"), want))
            && i < best
        {
            best = i;
        }
    }
    (best != usize::MAX).then_some(best)
}

/// One of the bodies of `listBodies`.
#[derive(Clone, Debug)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub tris: Vec<usize>,
    pub volume: f64,
    pub lo: V3,
    pub hi: V3,
}
impl Listed {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "name": self.name, "tris": arr_usize(&self.tris), "volume": jv::num(self.volume), "bbox": box_json(self.lo, self.hi)})
    }
}

fn truthy_mesh(regen: Option<&Value>) -> Option<&Value> {
    regen.and_then(|r| r.get("mesh")).filter(|m| jv::truthy(Some(m)))
}
/// `fb[triFace[t]]` as the id text (a missing entry is `undefined`).
fn face_body_of(fb: &[Value], tri_face: &[i64], t: usize) -> Option<String> {
    let f = tri_face.get(t).copied()?;
    let f = usize::try_from(f).ok()?;
    fb.get(f).filter(|v| !v.is_null()).map(|v| js::string_of(Some(v)))
}

/// `listBodies(part, regen)`: the exact build's bodies; else the separate solids of the mesh.
pub fn list_bodies(part: &Value, regen: Option<&Value>) -> Vec<Listed> {
    let Some(mv) = truthy_mesh(regen) else { return Vec::new() };
    let Some(regen) = regen else { return Vec::new() };
    if jv::arr(mv.get("indices")).is_empty() || !jv::truthy(mv.get("triFace")) {
        return Vec::new();
    }
    let m = M::of(mv);
    let mk = |id: String, name: String, tris: Vec<usize>| {
        let (volume, lo, hi) = measure(&m, &tris);
        Listed { id, name, tris, volume, lo, hi }
    };
    let bodies = jv::arr(regen.get("bodies"));
    if jv::truthy(regen.get("faceBody")) && !bodies.is_empty() {
        let tri_face = ints(mv.get("triFace"));
        let fb = jv::arr(regen.get("faceBody"));
        let mut order: Vec<String> = Vec::new();
        let mut by: HashMap<String, Vec<usize>> = HashMap::new();
        for b in bodies {
            let id = js::string_of(b.get("id"));
            if let std::collections::hash_map::Entry::Vacant(e) = by.entry(id.clone()) {
                order.push(id);
                e.insert(Vec::new());
            }
        }
        for t in 0..tri_face.len() {
            if let Some(id) = face_body_of(fb, &tri_face, t)
                && let Some(l) = by.get_mut(&id)
            {
                l.push(t);
            }
        }
        return order
            .into_iter()
            .filter_map(|id| {
                let tris = by.remove(&id)?;
                (!tris.is_empty()).then(|| mk(id.clone(), br::body_label(part, &id), tris))
            })
            .collect();
    }
    let mut out: Vec<Listed> = Vec::new();
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    let tri_style = mv.get("triStyle").filter(|v| jv::truthy(Some(v))).map(|v| ints(Some(v)));
    let feats = jv::arr(part.get("features"));
    for tris in shells(&m) {
        let meas = measure(&m, &tris);
        let f = maker_of(part, mv, &tris).and_then(|i| feats.get(i));
        let mut id: Option<String> = None;
        let st = tri_style.as_ref().and_then(|ts| {
            let s = ts.get(tris.first().copied().unwrap_or(usize::MAX)).copied()?;
            usize::try_from(s).ok().and_then(|s| jv::arr(mv.get("styles")).get(s))
        });
        if let Some(st) = st.filter(|s| jv::truthy(Some(s))) {
            let body = st.get("body").filter(|b| jv::truthy(Some(b)));
            let suffix = match body {
                Some(Value::Number(n)) => format!(":{}", js::num_str(n.as_f64().unwrap_or(f64::NAN) + 1.0)),
                Some(b) => format!(":{}1", js::string_of(Some(b))),
                None => String::new(),
            };
            id = Some(format!("{}{}", js::string_of(st.get("feature")), suffix));
        } else if let Some(f) = f.filter(|f| jv::is_str(f.get("type"), "import") && !jv::arr(f.get("solids")).is_empty()) {
            let fid = js::string_of(f.get("id"));
            let mut mine: Vec<(&Value, String)> = bodies
                .iter()
                .map(|b| (b, js::string_of(b.get("id"))))
                .filter(|(_, bid)| (*bid == fid || bid.starts_with(&format!("{fid}:"))) && !taken.contains(bid))
                .collect();
            mine.sort_by(|a, b| {
                let da = (jv::n(a.0, "volume") - meas.0).abs();
                let db = (jv::n(b.0, "volume") - meas.0).abs();
                (da - db).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
            });
            id = mine.first().map(|x| x.1.clone());
        }
        let id = match id.filter(|i| !taken.contains(i)) {
            Some(i) => i,
            None => {
                let base = f.map_or_else(|| "f0".to_string(), |f| js::string_of(f.get("id")));
                let mut n = used.get(&base).copied().unwrap_or(0);
                let mut cand;
                loop {
                    n += 1;
                    cand = if n == 1 { base.clone() } else { format!("{base}:{n}") };
                    if !taken.contains(&cand) {
                        break;
                    }
                }
                used.insert(base, n);
                cand
            }
        };
        taken.insert(id.clone());
        let name = if f.is_some() { br::body_label(part, &id) } else { br::auto_body_label(part, &id) };
        out.push(Listed { id, name, tris, volume: meas.0, lo: meas.1, hi: meas.2 });
    }
    out
}

/// `meshWhere(m, fb, keep)`: the triangles of `m` whose body passes `keep`, as a mesh of the same shape.
pub fn mesh_where(m: &Value, fb: &[Value], keep: &dyn Fn(Option<&str>) -> bool) -> Value {
    let tri_face = ints(m.get("triFace"));
    let tris: Vec<usize> = (0..tri_face.len()).filter(|t| keep(face_body_of(fb, &tri_face, *t).as_deref())).collect();
    let mm = M::of(m);
    let mut at: HashMap<usize, usize> = HashMap::new();
    let mut pos: Vec<f64> = Vec::new();
    let mut indices: Vec<usize> = Vec::new();
    for t in &tris {
        for k in 0..3 {
            let v = mm.corner(*t, k);
            let n = *at.entry(v).or_insert_with(|| {
                let p = mm.pt(v);
                pos.extend(p);
                pos.len() / 3 - 1
            });
            indices.push(n);
        }
    }
    let pick = |v: Option<&Value>| -> Value {
        let l = ints(v);
        Value::Array(tris.iter().map(|t| Value::from(l.get(*t).copied().unwrap_or(0))).collect())
    };
    let mut out = m.clone();
    jv::set(&mut out, "positions", arr_nums(&pos));
    jv::set(&mut out, "indices", arr_usize(&indices));
    jv::set(&mut out, "triFace", pick(m.get("triFace")));
    if jv::truthy(m.get("triFeature")) {
        jv::set(&mut out, "triFeature", pick(m.get("triFeature")));
    }
    if jv::truthy(m.get("triStyle")) {
        jv::set(&mut out, "triStyle", pick(m.get("triStyle")));
    }
    jv::del(&mut out, "edgeSegs");
    jv::del(&mut out, "segEdge");
    out
}

/// `bodyMesh(regen, id)`: the triangles of one body as `{ positions, indices }`, or none.
pub fn body_mesh(regen: Option<&Value>, id: &str) -> Option<Value> {
    let m = truthy_mesh(regen)?;
    let fb = regen?.get("faceBody").filter(|v| jv::truthy(Some(v)))?;
    if !jv::truthy(m.get("triFace")) {
        return None;
    }
    let fb = fb.as_array().map_or(&[][..], Vec::as_slice);
    let tri_face = ints(m.get("triFace"));
    let keep: Vec<usize> = (0..tri_face.len()).filter(|t| face_body_of(fb, &tri_face, *t).as_deref() == Some(id)).collect();
    if keep.is_empty() {
        return None;
    }
    let mm = M::of(m);
    let indices: Vec<usize> = keep.iter().flat_map(|t| (0..3).map(|k| mm.corner(*t, k)).collect::<Vec<_>>()).collect();
    Some(json!({"positions": m.get("positions").cloned().unwrap_or(Value::Null), "indices": arr_usize(&indices)}))
}

const REMOVED_COLOURS: [&str; 6] = ["#e8871e", "#8a4fbe", "#1f9d8b", "#c2456b", "#5c8a1e", "#2f6fd0"];
fn split_id(id: &str) -> &str {
    id.split([':', '@']).next().unwrap_or("")
}
/// `paintRemoved(part, out)`: colour the kept pieces (and copies of them) of an exact rebuild.
pub fn paint_removed(part: &Value, out: &mut Value) {
    let made: Vec<String> =
        jv::arr(part.get("features")).iter().filter(|f| br::keeps_removed(Some(f))).map(|f| js::string_of(f.get("id"))).collect();
    let Some(m) = out.get("mesh").filter(|m| jv::truthy(Some(m))).cloned() else { return };
    if made.is_empty() || !jv::truthy(m.get("triFace")) || !jv::truthy(out.get("faceBody")) {
        return;
    }
    let colour_of = |id: Option<&str>| -> Option<&'static str> {
        let k = made.iter().position(|x| x == split_id(id.unwrap_or("")))?;
        Some(REMOVED_COLOURS[k % REMOVED_COLOURS.len()])
    };
    let bodies: Vec<Value> = jv::arr(out.get("bodies"))
        .iter()
        .map(|b| match colour_of(Some(&js::string_of(b.get("id")))) {
            Some(c) => {
                let mut b = b.clone();
                jv::set(&mut b, "colour", c.into());
                b
            }
            None => b.clone(),
        })
        .collect();
    if !bodies.iter().any(|b| colour_of(Some(&js::string_of(b.get("id")))).is_some()) {
        return;
    }
    let mut styles: Vec<Value> = jv::arr(m.get("styles")).to_vec();
    let mut at: HashMap<String, usize> = HashMap::new();
    let nt = jv::arr(m.get("indices")).len() / 3;
    let mut tri_style: Vec<i64> = if jv::truthy(m.get("triStyle")) { ints(m.get("triStyle")) } else { vec![-1; nt] };
    let tri_face = ints(m.get("triFace"));
    let fb = jv::arr(out.get("faceBody"));
    for (t, slot) in tri_style.iter_mut().enumerate() {
        let id = face_body_of(fb, &tri_face, t);
        let Some(colour) = colour_of(id.as_deref()) else { continue };
        let id = id.unwrap_or_default();
        let n = *at.entry(id.clone()).or_insert_with(|| {
            styles.push(json!({"feature": split_id(&id), "body": id, "colour": colour}));
            styles.len() - 1
        });
        *slot = n as i64;
    }
    jv::set(out, "bodies", Value::Array(bodies));
    let mut m2 = m;
    jv::set(&mut m2, "styles", Value::Array(styles));
    jv::set(&mut m2, "triStyle", Value::Array(tri_style.into_iter().map(Value::from).collect()));
    jv::set(out, "mesh", m2);
}

/// `addReferenceMeshes(mesh, list)`: `mesh` with the reference bodies' triangles added (no edge lines, no face names).
pub fn add_reference_meshes(mesh: Option<&Value>, list: &[Value]) -> Option<Value> {
    if list.is_empty() {
        return mesh.cloned();
    }
    let mesh = mesh.filter(|m| jv::truthy(Some(m)));
    let mut positions: Vec<f64> = mesh.map_or_else(Vec::new, |m| nums(m.get("positions")));
    let mut indices: Vec<usize> = mesh.map_or_else(Vec::new, |m| idx_list(m.get("indices")));
    for b in list {
        let base = positions.len() / 3;
        positions.extend(nums(b.get("positions")));
        indices.extend(idx_list(b.get("indices")).into_iter().map(|i| i + base));
    }
    let nt = indices.len() / 3;
    let mut tri_face = vec![-1i64; nt];
    let mut tri_feature = vec![-1i64; nt];
    if let Some(m) = mesh {
        for (i, v) in ints(m.get("triFace")).into_iter().enumerate().take(nt) {
            tri_face[i] = v;
        }
        for (i, v) in ints(m.get("triFeature")).into_iter().enumerate().take(nt) {
            tri_feature[i] = v;
        }
    }
    let mut out = mesh.cloned().unwrap_or_else(|| Value::Object(Map::new()));
    jv::set(&mut out, "positions", arr_nums(&positions));
    jv::set(&mut out, "indices", arr_usize(&indices));
    jv::set(&mut out, "triFace", Value::Array(tri_face.into_iter().map(Value::from).collect()));
    jv::set(&mut out, "triFeature", Value::Array(tri_feature.into_iter().map(Value::from).collect()));
    jv::set(&mut out, "featIds", mesh.and_then(|m| m.get("featIds")).filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| json!([])));
    for k in ["edgeSegs", "segEdge", "cornerNormals", "triStyle", "styles"] {
        jv::del(&mut out, k);
    }
    Some(out)
}

/// `hiddenIds(part, regen)`: the bodies an export leaves out because they are hidden (when the part says so).
pub fn hidden_ids(part: &Value, regen: Option<&Value>) -> Vec<String> {
    if !matches!(part.get("exportVisibleOnly"), Some(Value::Bool(true))) {
        return Vec::new();
    }
    jv::arr(regen.and_then(|r| r.get("bodies")))
        .iter()
        .map(|b| js::string_of(b.get("id")))
        .filter(|id| br::is_body_hidden(part, id))
        .collect()
}

/// The options of `exportBodies`.
#[derive(Clone, Debug)]
pub struct ExportOpts {
    pub include_reference: bool,
    pub hidden: bool,
    /// `savedView`: `None` = not given (the part's own choice), `Some(Null)` = null.
    pub saved_view: Option<Value>,
    pub only: Option<Vec<String>>,
}
impl Default for ExportOpts {
    fn default() -> Self {
        ExportOpts { include_reference: false, hidden: true, saved_view: None, only: None }
    }
}
/// What `exportBodies` answers.
#[derive(Clone, Debug)]
pub struct Exported {
    pub mesh: Option<Value>,
    pub skip: Vec<String>,
    pub reference: usize,
    pub hidden: usize,
    pub volume: Option<f64>,
    pub bbox: Option<Value>,
    pub kept: Vec<Value>,
    pub none: bool,
    pub unsplit: bool,
    pub extra: usize,
}
impl Exported {
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        if let Some(m) = &self.mesh {
            o.insert("mesh".into(), m.clone());
        }
        o.insert("skip".into(), json!(self.skip));
        o.insert("reference".into(), Value::from(self.reference as u64));
        o.insert("hidden".into(), Value::from(self.hidden as u64));
        o.insert("volume".into(), self.volume.map_or(Value::Null, jv::num));
        o.insert("bbox".into(), self.bbox.clone().unwrap_or(Value::Null));
        o.insert("kept".into(), Value::Array(self.kept.clone()));
        o.insert("none".into(), self.none.into());
        o.insert("unsplit".into(), self.unsplit.into());
        o.insert("extra".into(), Value::from(self.extra as u64));
        Value::Object(o)
    }
}
fn box_union(boxes: &[Value]) -> Value {
    let side = |which: &str, f: fn(f64, f64) -> f64, start: f64| -> Value {
        arr_nums(
            &(0..3)
                .map(|k| boxes.iter().fold(start, |a, b| f(a, jv::as_num(b.get(which).and_then(|x| x.get(k))).unwrap_or(f64::NAN))))
                .collect::<Vec<_>>(),
        )
    };
    json!({"min": side("min", js::min, f64::INFINITY), "max": side("max", js::max, f64::NEG_INFINITY)})
}

/// `exportBodies(part, regen, opts)`: THE one answer to "which bodies of this part leave the app". `apart` = `referenceImports(part)`.
pub fn export_bodies(part: &Value, regen: Option<&Value>, o: &ExportOpts, apart: &[Value]) -> Exported {
    let all: &[Value] = jv::arr(regen.and_then(|r| r.get("bodies")));
    let all_ids: Vec<String> = all.iter().map(|b| js::string_of(b.get("id"))).collect();
    let m = truthy_mesh(regen);
    let fb = regen.and_then(|r| r.get("faceBody")).filter(|v| jv::truthy(Some(v)));
    let fb_len = fb.map_or(0, |v| jv::arr(Some(v)).len());
    let split = m.is_some_and(|m| jv::truthy(m.get("triFace"))) && fb.is_some() && fb_len > 0;
    let picked: Option<HashSet<String>> = o.only.as_ref().filter(|l| !l.is_empty() && split).map(|l| l.iter().cloned().collect());
    let view = if o.hidden && picked.is_none() { br::export_view(part, o.saved_view.as_ref()) } else { Value::Null };
    let hid_list: Vec<String> = if let Some(p) = &picked {
        all_ids.iter().filter(|id| !p.contains(*id)).cloned().collect()
    } else if jv::truthy(Some(&view)) {
        let hide: Vec<String> = jv::arr(view.get("hide").and_then(|h| h.get("bodies"))).iter().map(|x| js::string_of(Some(x))).collect();
        all_ids.iter().filter(|id| hide.contains(id)).cloned().collect()
    } else if o.hidden {
        hidden_ids(part, regen)
    } else {
        Vec::new()
    };
    let hid: HashSet<String> = hid_list.iter().cloned().collect();
    let refs: Vec<String> = if o.include_reference || !split { Vec::new() } else { br::reference_ids(part, regen) };
    let ref_set: HashSet<String> = refs.iter().cloned().collect();
    let mut skip: Vec<String> = Vec::new();
    if split {
        for id in hid_list.iter().chain(refs.iter()) {
            if !skip.contains(id) {
                skip.push(id.clone());
            }
        }
    }
    let skip_set: HashSet<String> = skip.iter().cloned().collect();
    let carved: HashSet<String> = br::carved_ids(part).into_iter().collect();
    let kept: Vec<Value> =
        all.iter().zip(&all_ids).filter(|(_, id)| !skip_set.contains(*id) && !carved.contains(*id)).map(|(b, _)| b.clone()).collect();
    let in_pick = |b: &Value| picked.as_ref().is_none_or(|p| p.contains(&js::string_of(b.get("id"))));
    let imps: Vec<Value> = apart.iter().filter(|b| !jv::truthy(b.get("layer")) && in_pick(b)).cloned().collect();
    let layers: Vec<Value> = apart.iter().filter(|b| jv::truthy(b.get("layer")) && in_pick(b)).cloned().collect();
    let mut mesh: Option<Value> = match m {
        Some(mv) if !skip.is_empty() => Some(mesh_where(mv, jv::arr(fb), &|id| id.is_none_or(|i| !skip_set.contains(i)))),
        other => other.cloned(),
    };
    let bi = part.get("bodyInfo");
    let unsplit = !split
        && !o.include_reference
        && m.is_some()
        && br::uses_reference_bodies(part)
        && bi.and_then(Value::as_object).is_some_and(|info| {
            info.iter().any(|(id, e)| {
                jv::is_true(e.get("ref"))
                    && !carved.contains(id)
                    && re::body_features(id).first().is_some_and(|f0| {
                        regen
                            .and_then(|r| r.get("results"))
                            .and_then(|r| r.get(f0.as_str()))
                            .is_some_and(|r| jv::is_str(r.get("status"), "ok"))
                    })
            })
        });
    let stats = regen.and_then(|r| r.get("stats"));
    let mut volume: Option<f64> = match stats.and_then(|s| s.get("volume")) {
        Some(v) if !v.is_null() => Some(jv::as_num(Some(v)).unwrap_or(f64::NAN)),
        _ => None,
    };
    let mut bbox: Option<Value> = stats.and_then(|s| s.get("bbox")).filter(|v| !v.is_null()).cloned();
    if !skip.is_empty() {
        volume = kept
            .iter()
            .all(|b| jv::as_num(b.get("volume")).is_some_and(f64::is_finite))
            .then(|| kept.iter().map(|b| jv::n(b, "volume")).sum());
        bbox = (!kept.is_empty() && kept.iter().all(|b| jv::truthy(b.get("bbox")))).then(|| {
            let boxes: Vec<Value> = kept.iter().map(|b| b["bbox"].clone()).collect();
            box_union(&boxes)
        });
    }
    let left_imps = if o.include_reference { 0 } else { imps.len() };
    let mut add = |list: &[Value], mesh: &mut Option<Value>| {
        *mesh = add_reference_meshes(mesh.as_ref(), list);
        if let Some(v) = volume.as_mut() {
            *v += list.iter().map(|b| jv::n(b, "volume")).sum::<f64>();
        }
        let mut boxes: Vec<Value> = bbox.iter().cloned().collect();
        boxes.extend(list.iter().map(|b| b.get("bbox").cloned().unwrap_or(Value::Null)));
        bbox = Some(box_union(&boxes));
    };
    if o.include_reference && !imps.is_empty() {
        add(&imps, &mut mesh);
    }
    if !layers.is_empty() {
        add(&layers, &mut mesh);
    }
    let none = (!skip.is_empty() || left_imps > 0) && mesh.as_ref().is_none_or(|m| jv::arr(m.get("indices")).is_empty());
    Exported {
        mesh,
        skip,
        reference: ref_set.len() + left_imps,
        hidden: if picked.is_some() { 0 } else { hid.len() },
        volume,
        bbox,
        kept,
        none,
        unsplit,
        extra: (if o.include_reference { imps.len() } else { 0 }) + layers.len(),
    }
}

/// `exportRegen(part, regen, opts)`: the rebuild as the writers that take a whole rebuild should see it (the same when nothing is left out).
pub fn export_regen(part: &Value, regen: &Value, o: &ExportOpts, apart: &[Value]) -> Value {
    let out = export_bodies(part, Some(regen), o, apart);
    if out.skip.is_empty() && out.extra == 0 {
        return regen.clone();
    }
    let mesh = out.mesh.clone().unwrap_or(Value::Null);
    let mm = M::of(&mesh);
    let mut area = 0.0;
    for t in 0..mm.idx.len() / 3 {
        let [a, b, c] = mm.tri(t);
        let (u, v) = (sub(b, a), sub(c, a));
        area += js::hypot3(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2.0;
    }
    let mut r = regen.clone();
    if let Some(s) = regen.get("stats").filter(|s| jv::truthy(Some(s))) {
        let mut st = s.clone();
        jv::set(&mut st, "volume", out.volume.map_or_else(|| s.get("volume").cloned().unwrap_or(Value::Null), jv::num));
        jv::set(&mut st, "bbox", out.bbox.clone().unwrap_or_else(|| s.get("bbox").cloned().unwrap_or(Value::Null)));
        jv::set(&mut st, "area", jv::num(area));
        jv::set(&mut st, "bodies", Value::from(out.kept.len() as u64));
        jv::set(&mut st, "tris", jv::num((mm.idx.len() / 3) as f64));
        jv::set(&mut r, "stats", st);
    }
    jv::set(&mut r, "mesh", mesh);
    jv::set(&mut r, "bodies", Value::Array(out.kept));
    r
}
/// `exportMesh(part, regen, opts)`: the mesh an export writes.
pub fn export_mesh(part: &Value, regen: Option<&Value>, o: &ExportOpts, apart: &[Value]) -> Option<Value> {
    export_bodies(part, regen, o, apart).mesh
}
/// `referenceMesh(part, regen)`: the reference bodies' own triangles (drawing views draw them as phantom lines), or none.
/// `apart` = `referenceImports(part)`.
pub fn reference_mesh(part: &Value, regen: Option<&Value>, apart: &[Value]) -> Option<Value> {
    let refs: HashSet<String> = br::reference_ids(part, regen).into_iter().collect();
    let m = truthy_mesh(regen);
    let fb = regen.and_then(|r| r.get("faceBody")).filter(|v| jv::truthy(Some(v)));
    let mut out: Option<Value> = None;
    if !refs.is_empty()
        && let (Some(m), Some(fb)) = (m, fb)
        && jv::truthy(m.get("triFace"))
    {
        let r = mesh_where(m, jv::arr(Some(fb)), &|id| id.is_some_and(|i| refs.contains(i)));
        if !jv::arr(r.get("indices")).is_empty() {
            out = Some(r);
        }
    }
    let imps: Vec<Value> = apart.iter().filter(|b| !jv::truthy(b.get("layer"))).cloned().collect();
    if imps.is_empty() { out } else { add_reference_meshes(out.as_ref(), &imps) }
}

// ---------------------------------------------------------------- body-material.js

/// The id a copy or a piece came from: "f3@f5#1" → "f3".
fn source(id: &str) -> String {
    let mut s = id;
    while let Some(at) = s.rfind("@f") {
        let tail = &s[at + 2..];
        let Some((a, b)) = tail.split_once('#') else { break };
        if !a.is_empty() && a.bytes().all(|c| c.is_ascii_digit()) && !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()) {
            s = &s[..at];
        } else {
            break;
        }
    }
    s.to_string()
}
/// `ownMaterial(part, id)`: the material kept for this body id (or the one it came from), or none.
pub fn own_material(part: &Value, id: &str) -> Option<Value> {
    let info = part.get("bodyInfo").filter(|v| jv::truthy(Some(v)))?;
    if id.is_empty() {
        return None;
    }
    let m = |k: &str| info.get(k).and_then(|e| e.get("material")).filter(|m| jv::truthy(Some(m))).cloned();
    m(id).or_else(|| m(&source(id)))
}
/// `hasBodyMaterials(part)`.
pub fn has_body_materials(part: &Value) -> bool {
    part.get("bodyInfo").and_then(Value::as_object).is_some_and(|o| o.values().any(|e| jv::truthy(e.get("material"))))
}
/// A row of `bodyRows`.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub shell: Option<String>,
    pub volume: Value,
    pub separate: bool,
    pub own: bool,
    pub material: Value,
    /// The triangles of the shell (a mesh kernel's body); `None` for an exact build's body.
    pub tris: Option<Vec<usize>>,
}
impl Row {
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("id".into(), self.id.clone().into());
        if let Some(s) = &self.shell {
            o.insert("shell".into(), s.clone().into());
        }
        o.insert("volume".into(), self.volume.clone());
        o.insert("separate".into(), self.separate.into());
        o.insert("own".into(), self.own.into());
        o.insert("material".into(), self.material.clone());
        Value::Object(o)
    }
    /// `row.mesh()`.
    pub fn mesh(&self, regen: &Value) -> Option<Value> {
        match &self.tris {
            None => body_mesh(Some(regen), &self.id),
            Some(tris) => {
                let m = regen.get("mesh")?;
                let mm = M::of(m);
                let indices: Vec<usize> = tris.iter().flat_map(|t| (0..3).map(|k| mm.corner(*t, k)).collect::<Vec<_>>()).collect();
                Some(json!({"positions": m.get("positions").cloned().unwrap_or(Value::Null), "indices": arr_usize(&indices)}))
            }
        }
    }
}
/// `bodyRows(part, regen)`: the bodies as built (reference bodies out). `apart` = `referenceImports(part)`.
pub fn body_rows(part: &Value, regen: Option<&Value>, apart: &[Value]) -> Vec<Row> {
    let Some(mv) = truthy_mesh(regen) else { return Vec::new() };
    let Some(regen) = regen else { return Vec::new() };
    if jv::arr(mv.get("indices")).is_empty() {
        return Vec::new();
    }
    let skip: HashSet<String> = if jv::truthy(regen.get("faceBody")) {
        export_bodies(part, Some(regen), &ExportOpts { hidden: false, ..ExportOpts::default() }, apart).skip.into_iter().collect()
    } else {
        HashSet::new()
    };
    let exact = jv::truthy(regen.get("faceBody")) && !jv::arr(regen.get("bodies")).is_empty();
    let feats = jv::arr(part.get("features"));
    let rows: Vec<Row> = if exact {
        jv::arr(regen.get("bodies"))
            .iter()
            .map(|b| Row {
                id: js::string_of(b.get("id")),
                shell: None,
                volume: b.get("volume").cloned().unwrap_or(Value::Null),
                separate: true,
                own: false,
                material: Value::Null,
                tris: None,
            })
            .collect()
    } else {
        list_bodies(part, Some(regen))
            .into_iter()
            .map(|b| {
                let maker = maker_of(part, mv, &b.tris).and_then(|i| feats.get(i));
                let f0 = re::body_features(&b.id).into_iter().next();
                let f = f0.as_ref().and_then(|f0| feats.iter().find(|x| jv::s(x, "id") == f0));
                let separate = maker.is_none() || maker.is_some_and(|mk| f0.as_deref() == Some(jv::s(mk, "id")));
                let lone = separate && f.is_some_and(|f| jv::is_str(f.get("type"), "import") && jv::arr(f.get("solids")).len() <= 1);
                let id = if lone { f.map_or_else(|| b.id.clone(), |f| js::string_of(f.get("id"))) } else { b.id.clone() };
                Row {
                    id,
                    shell: Some(b.id.clone()),
                    volume: jv::num(b.volume),
                    separate,
                    own: false,
                    material: Value::Null,
                    tris: Some(b.tris),
                }
            })
            .collect()
    };
    rows.into_iter()
        .filter(|r| !skip.contains(&r.id))
        .map(|mut r| {
            let own = if r.separate { own_material(part, &r.id) } else { None };
            r.own = own.is_some();
            r.material = own.or_else(|| part.get("material").filter(|m| jv::truthy(Some(m))).cloned()).unwrap_or(Value::Null);
            r
        })
        .collect()
}
fn part_material(part: &Value) -> Value {
    part.get("material").filter(|m| jv::truthy(Some(m))).cloned().unwrap_or(Value::Null)
}
/// `materialOfBody(part, regen, id)`: the material a body is weighed with (its own, else the part's), or null.
pub fn material_of_body(part: &Value, regen: Option<&Value>, id: &str, apart: &[Value]) -> Value {
    if !has_body_materials(part) {
        return part_material(part);
    }
    let rows = body_rows(part, regen, apart);
    let row = rows.iter().find(|r| r.shell.as_deref().unwrap_or(&r.id) == id).or_else(|| rows.iter().find(|r| r.id == id));
    row.map_or_else(|| part_material(part), |r| r.material.clone())
}
fn good_density(material: &Value) -> Option<f64> {
    let d = jv::as_num(material.get("density"))?;
    (d.is_finite() && d > 0.0).then_some(d)
}
/// `weighPart(part, regen, other)`: the mass of a part, body by body when bodies have materials of their own.
pub fn weigh_part(part: &Value, regen: Option<&Value>, other: Option<&Value>, apart: &[Value]) -> Value {
    let other_m = other.cloned().unwrap_or_else(|| part_material(part));
    let st = regen.and_then(|r| r.get("stats")).filter(|s| jv::truthy(Some(s)));
    let st_vol = st.and_then(|s| s.get("volume")).filter(|v| !v.is_null()).cloned().unwrap_or(Value::Null);
    let none = json!({"grams": null, "volume": st_vol, "density": null, "own": 0, "missing": 0, "bodies": []});
    let (Some(st), Some(regen)) = (st, regen) else { return none };
    if !jv::truthy(regen.get("mesh")) {
        return none;
    }
    let rows = if has_body_materials(part) { body_rows(part, Some(regen), apart) } else { Vec::new() };
    let own = rows.iter().filter(|r| r.own).count();
    if own == 0 {
        let kept = jv::truthy(regen.get("faceBody"))
            .then(|| export_bodies(part, Some(regen), &ExportOpts { hidden: false, ..ExportOpts::default() }, apart));
        let volume = match &kept {
            Some(k) if k.reference > 0 => k.volume.map_or(Value::Null, jv::num),
            _ => st.get("volume").cloned().unwrap_or(Value::Null),
        };
        let density = good_density(&other_m);
        let vol = jv::as_num(Some(&volume)).unwrap_or(f64::NAN);
        let grams = density.filter(|_| vol > 0.0).map(|d| vol * d / 1000.0);
        return json!({"grams": grams.map_or(Value::Null, jv::num), "volume": volume, "density": grams.and(density).map_or(Value::Null, jv::num),
            "own": 0, "missing": if density.is_none() { 1 } else { 0 }, "bodies": []});
    }
    let bodies: Vec<(String, f64, Value, Option<f64>)> = rows
        .iter()
        .map(|r| {
            let material = if r.own { r.material.clone() } else { other_m.clone() };
            let vol = jv::as_num(Some(&r.volume)).unwrap_or(f64::NAN);
            let grams = good_density(&material).map(|d| vol * d / 1000.0);
            (r.id.clone(), vol, material, grams)
        })
        .collect();
    let volume: f64 = bodies.iter().map(|b| b.1).sum();
    let missing = bodies.iter().filter(|b| b.3.is_none()).count();
    let grams =
        if missing > 0 || volume <= 0.0 || volume.is_nan() { None } else { Some(bodies.iter().map(|b| b.3.unwrap_or(0.0)).sum::<f64>()) };
    json!({"grams": grams.map_or(Value::Null, jv::num), "volume": jv::num(volume), "density": grams.map_or(Value::Null, |g| jv::num(g * 1000.0 / volume)),
        "own": own, "missing": missing,
        "bodies": bodies.iter().map(|b| json!({"id": b.0, "volume": jv::num(b.1), "material": b.2, "grams": b.3.map_or(Value::Null, jv::num)})).collect::<Vec<_>>()})
}
/// `weightMaterial(part, regen)`: the material an export's weight is worked out with, or null when the mass is not known.
pub fn weight_material(part: &Value, regen: Option<&Value>, apart: &[Value]) -> Value {
    let w = if has_body_materials(part) { Some(weigh_part(part, regen, None, apart)) } else { None };
    let Some(w) = w.filter(|w| jv::n(w, "own") > 0.0) else { return part_material(part) };
    let vol = regen.and_then(|r| r.get("stats")).map_or(f64::NAN, |s| jv::n(s, "volume"));
    let Some(grams) = jv::as_num(w.get("grams")).filter(|_| vol > 0.0) else { return Value::Null };
    json!({"name": part.get("material").and_then(|m| m.get("name")).cloned().unwrap_or_else(|| "".into()), "density": jv::num(grams * 1000.0 / vol)})
}

// ---------------------------------------------------------------- drawing-body-list.js

/// A body of `bodiesOf`.
struct Kept {
    id: String,
    name: String,
    own: String,
    size: [f64; 3],
    volume: f64,
    material: String,
    density: Option<f64>,
    grams: Option<f64>,
    lo: V3,
    hi: V3,
}
fn bodies_of(part: &Value, regen: Option<&Value>, apart: &[Value]) -> Vec<Kept> {
    let rows = body_rows(part, regen, apart);
    if rows.is_empty() {
        return Vec::new();
    }
    let keep: HashSet<String> = rows.iter().map(|r| r.shell.clone().unwrap_or_else(|| r.id.clone())).collect();
    list_bodies(part, regen)
        .into_iter()
        .filter(|b| keep.contains(&b.id) && b.volume.is_finite() && b.volume > 0.0)
        .map(|b| {
            let mut size = [b.hi[0] - b.lo[0], b.hi[1] - b.lo[1], b.hi[2] - b.lo[2]];
            size.sort_by(|p, q| q.partial_cmp(p).unwrap_or(std::cmp::Ordering::Equal));
            let own = part
                .get("bodyInfo")
                .and_then(|i| i.get(&b.id))
                .and_then(|e| e.get("name"))
                .filter(|n| jv::truthy(Some(n)))
                .map(|n| js::string_of(Some(n)))
                .unwrap_or_default();
            let mat = material_of_body(part, regen, &b.id, apart);
            let density = good_density(&mat);
            Kept {
                name: if own.is_empty() { br::body_label(part, &b.id) } else { own.clone() },
                own,
                size,
                volume: b.volume,
                material: if jv::truthy(mat.get("name")) { js::string_of(mat.get("name")) } else { String::new() },
                density,
                grams: density.map(|d| b.volume * d / 1000.0),
                lo: b.lo,
                hi: b.hi,
                id: b.id,
            }
        })
        .collect()
}
fn same_body(a: &Kept, b: &Kept) -> bool {
    (a.volume - b.volume).abs() <= 1e-3 * js::max(a.volume, b.volume)
        && a.size.iter().zip(&b.size).all(|(x, y)| (x - y).abs() <= 0.01)
        && a.material == b.material
        && (a.own.is_empty() || b.own.is_empty() || a.own == b.own)
}
/// `bodyGroups(part, regen)`: identical bodies as one line with a quantity.
pub fn body_groups(part: &Value, regen: Option<&Value>, apart: &[Value]) -> Vec<Value> {
    let mut groups: Vec<(Kept, Vec<String>)> = Vec::new();
    for b in bodies_of(part, regen, apart) {
        if let Some(g) = groups.iter_mut().find(|g| same_body(&g.0, &b)) {
            g.1.push(b.id);
            continue;
        }
        let id = b.id.clone();
        groups.push((b, vec![id]));
    }
    groups
        .iter()
        .enumerate()
        .map(|(i, (f, ids))| {
            json!({"item": i + 1, "qty": ids.len(), "ids": ids, "name": f.name, "size": f.size.map(r1), "volume": jv::num(f.volume),
                "material": f.material, "density": f.density.map_or(Value::Null, jv::num), "grams": f.grams.map_or(Value::Null, jv::num)})
        })
        .collect()
}
/// `bodyCount(part, regen)`.
pub fn body_count(part: &Value, regen: Option<&Value>, apart: &[Value]) -> usize {
    bodies_of(part, regen, apart).len()
}
fn fmt2(v: f64) -> String {
    js::num_str(js::fixed_num(v, 2))
}
fn mass_text(g: Option<f64>) -> String {
    match g {
        None => String::new(),
        Some(g) if g >= 1000.0 => format!("{} kg", js::num_str(js::fixed_num(g / 1000.0, 3))),
        Some(g) => format!("{} g", js::num_str(js::fixed_num(g, 2))),
    }
}
/// `bodyListRows(part, regen)`: `[[header…], [row…]…]` for a drawing table (nothing when the part holds fewer than two bodies).
pub fn body_list_rows(part: &Value, regen: Option<&Value>, apart: &[Value]) -> Vec<Vec<String>> {
    let groups = body_groups(part, regen, apart);
    if groups.iter().map(|g| jv::n(g, "qty")).sum::<f64>() < 2.0 {
        return Vec::new();
    }
    let mut rows =
        vec![["item", "qty", "name", "size", "material", "mass"].iter().map(|k| t(&format!("draw.bl.h.{k}"), &[])).collect::<Vec<_>>()];
    for g in &groups {
        let size: Vec<String> = nums(g.get("size")).into_iter().map(fmt2).collect();
        rows.push(vec![
            js::num_str(jv::n(g, "item")),
            js::num_str(jv::n(g, "qty")),
            js::string_of(g.get("name")),
            size.join(" x "),
            js::string_of(g.get("material")),
            mass_text(jv::as_num(g.get("grams"))),
        ]);
    }
    rows
}
/// `bodyNumbers(part, regen)`: body id → item number, for the balloons (in the order the JS `Map` has them).
pub fn body_numbers(part: &Value, regen: Option<&Value>, apart: &[Value]) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for g in body_groups(part, regen, apart) {
        for id in jv::arr(g.get("ids")) {
            let id = js::string_of(Some(id));
            let item = jv::n(&g, "item");
            match out.iter_mut().find(|x| x.0 == id) {
                Some(x) => x.1 = item,
                None => out.push((id, item)),
            }
        }
    }
    out
}
/// `bodyPointFor(part, regen, id)`: the middle of the body's box (model axes).
pub fn body_point_for(part: &Value, regen: Option<&Value>, id: &str, apart: &[Value]) -> Option<V3> {
    let b = bodies_of(part, regen, apart).into_iter().find(|x| x.id == id)?;
    Some([0, 1, 2].map(|k| r1((b.lo[k] + b.hi[k]) / 2.0)))
}
/// A hit of `bodyHit`.
#[derive(Clone, Debug)]
pub struct Hit {
    pub id: String,
    pub point: V3,
    pub dist: f64,
}
impl Hit {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "point": arr_nums(&self.point), "dist": jv::num(self.dist)})
    }
}
/// `bodyHit(part, regen, o, dir, only)`: the first body a ray `o + dir * t` meets (t >= 0).
pub fn body_hit(part: &Value, regen: Option<&Value>, o: V3, dir: V3, only: Option<&str>, apart: &[Value]) -> Option<Hit> {
    let mv = truthy_mesh(regen)?;
    if jv::arr(mv.get("indices")).is_empty() {
        return None;
    }
    let m = M::of(mv);
    let keep: HashSet<String> = body_rows(part, regen, apart).iter().map(|r| r.shell.clone().unwrap_or_else(|| r.id.clone())).collect();
    let mut best: Option<Hit> = None;
    for b in list_bodies(part, regen) {
        if !keep.contains(&b.id) || only.is_some_and(|x| b.id != x) {
            continue;
        }
        for t0 in &b.tris {
            let p = m.tri(*t0);
            let (e1, e2) = (sub(p[1], p[0]), sub(p[2], p[0]));
            let h = [dir[1] * e2[2] - dir[2] * e2[1], dir[2] * e2[0] - dir[0] * e2[2], dir[0] * e2[1] - dir[1] * e2[0]];
            let det = dot(e1, h);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = sub(o, p[0]);
            let u = dot(s, h) / det;
            if u < -1e-9 || u > 1.0 + 1e-9 {
                continue;
            }
            let q = cross(s, e1);
            let v = dot(dir, q) / det;
            if v < -1e-9 || u + v > 1.0 + 1e-9 {
                continue;
            }
            let tt = dot(e2, q) / det;
            if tt < 0.0 {
                continue;
            }
            if best.as_ref().is_none_or(|h| tt < h.dist) {
                best = Some(Hit { id: b.id.clone(), point: [0, 1, 2].map(|k| r1(o[k] + dir[k] * tt)), dist: tt });
            }
        }
    }
    best
}
/// `bodyPointInView(part, regen, id, basis)`: a point on the body's visible skin and where it falls in the view, or none.
pub fn body_point_in_view(part: &Value, regen: Option<&Value>, id: &str, basis: (V3, V3, V3), apart: &[Value]) -> Option<(V3, [f64; 2])> {
    let (right, up, dir) = basis;
    let b = bodies_of(part, regen, apart).into_iter().find(|x| x.id == id)?;
    let c = [0, 1, 2].map(|k| (b.lo[k] + b.hi[k]) / 2.0);
    let (cu, cv) = (dot(c, right), dot(c, up));
    let ext = [0, 1, 2].map(|k| b.hi[k] - b.lo[k]);
    let ru = right[0].abs() * ext[0] + right[1].abs() * ext[1] + right[2].abs() * ext[2];
    let rv = up[0].abs() * ext[0] + up[1].abs() * ext[1] + up[2].abs() * ext[2];
    let far = js::max_of([ext[0], ext[1], ext[2], 1.0]) * 4.0 + js::hypot(&c);
    for (fu, fv) in [
        (0.0, 0.0),
        (-0.25, 0.0),
        (0.25, 0.0),
        (0.0, -0.25),
        (0.0, 0.25),
        (-0.25, -0.25),
        (0.25, 0.25),
        (-0.25, 0.25),
        (0.25, -0.25),
        (-0.4, 0.0),
        (0.4, 0.0),
        (0.0, -0.4),
        (0.0, 0.4),
    ] {
        let (u, v) = (cu + fu * ru, cv + fv * rv);
        let o = [0, 1, 2].map(|k| right[k] * u + up[k] * v + dir[k] * far);
        let neg = dir.map(|x| -x);
        if let Some(hit) = body_hit(part, regen, o, neg, None, apart)
            && hit.id == id
        {
            return Some((hit.point, [r1(dot(hit.point, right)), r1(dot(hit.point, up))]));
        }
    }
    None
}
