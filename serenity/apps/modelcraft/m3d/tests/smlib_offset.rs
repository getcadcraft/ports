//! JS-oracle tests for `cc_m3d::smlib_offset` (kernel-smlib/offset.js of the 0.17.0 tree, run under Node): `offset`, `wall`,
//! `thicken`, `sheet` and `exactWall` of `createOffsetOps(K)`, with the adapter's helpers and the engine replaced by a recording
//! mock whose bodies are unions of boxes (voids are inverted boxes) and one flat sheet, with exact distances to their faces. The
//! expected value is the result AND the whole list of calls the JavaScript made (every engine call with its arguments, every
//! adoption, finish and disposal), so every way through an offset, every check and the order they run in must agree. The profile
//! section ways run through the ported `smlib_profile_solid` on the same mock. Expected values are the Node output in
//! `data/smlib_offset_oracle.json`, made with
//!   node oracle_offset.mjs > tests/data/smlib_offset_oracle.json
//! (the script imports a copy of `offset.js` and `mockk.mjs`, the mock). Floats to 1e-9.

mod smlib_support;

use cc_m3d::smlib_offset::*;
use cc_m3d::smlib_profile_solid::ProfileEngine;
use cc_m3d::smlib_topo::*;
use serde_json::{Value, json};
use smlib_support::*;
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/smlib_offset_oracle.json");

#[derive(Clone, Debug)]
struct Shell {
    lo: V3,
    hi: V3,
    inv: bool,
}
#[derive(Clone, Debug)]
struct Body {
    sheet: Option<(f64, f64, f64)>,
    shells: Vec<Shell>,
}

fn body_of_json(v: &Value) -> Body {
    Body {
        sheet: if v["sheet"].is_object() { Some((jnum(&v["sheet"]["z"]), jnum(&v["sheet"]["w"]), jnum(&v["sheet"]["h"]))) } else { None },
        shells: v["shells"]
            .as_array()
            .map(|a| a.iter().map(|s| Shell { lo: jv3(&s["lo"]), hi: jv3(&s["hi"]), inv: s["inv"] == json!(true) }).collect())
            .unwrap_or_default(),
    }
}

fn ax(f: usize) -> usize {
    f >> 1
}
fn side(f: usize) -> f64 {
    if f & 1 == 1 { 1.0 } else { -1.0 }
}

/// `box(W, H, L, o).topo` of the oracle's `lib.mjs`.
fn box_topo(w: f64, h: f64, l: f64, o: V3) -> Topo {
    let size = [w, h, l];
    let vertices: Vec<V3> =
        (0..8usize).map(|i| add(o, [(i & 1) as f64 * w, ((i >> 1) & 1) as f64 * h, ((i >> 2) & 1) as f64 * l])).collect();
    let mut edges: Vec<Edge> = Vec::new();
    let mut key: HashMap<(usize, usize), i64> = HashMap::new();
    let mut faces: Vec<Face> = Vec::new();
    let _ = size;
    let names = ["x", "y", "z"];
    for k in 0..3usize {
        for sgn in [-1.0, 1.0] {
            let (u, v) = ((k + 1) % 3, (k + 2) % 3);
            let idx = |a: usize, b: usize| -> usize { (if sgn > 0.0 { 1 } else { 0 }) << k | a << u | b << v };
            let mut ring = vec![idx(0, 0), idx(1, 0), idx(1, 1), idx(0, 1)];
            if sgn < 0.0 {
                ring.reverse();
            }
            let mut lp: Vec<i64> = Vec::new();
            for i in 0..4 {
                let (a, b) = (ring[i], ring[(i + 1) % 4]);
                let (lo, hi) = (a.min(b), a.max(b));
                if !key.contains_key(&(lo, hi)) {
                    let d = sub(vertices[hi], vertices[lo]);
                    edges.push(Edge {
                        c: Curve::line(vertices[lo], unit(d)),
                        t: [0.0, len(d)],
                        v: [lo, hi],
                        mid: Some(mul(add(vertices[lo], vertices[hi]), 0.5)),
                        faces: Vec::new(),
                    });
                    key.insert((lo, hi), edges.len() as i64);
                }
                let no = key[&(lo, hi)];
                lp.push(if a < b { no } else { -no });
            }
            let mut n = [0.0; 3];
            n[k] = sgn;
            let x = unit(cross(n, if n[0].abs() > 0.5 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }));
            let y = cross(n, x);
            let ctr = mul(ring.iter().map(|i| vertices[*i]).fold([0.0; 3], add), 0.25);
            let s = Surf { kind: SKind::Plane, o: ctr, x, y, n: Some(n), ..Surf::default() };
            faces.push(Face {
                name: format!("{}{}", if sgn > 0.0 { "+" } else { "-" }, names[k]),
                s,
                out: 1.0,
                loops: vec![lp],
                at: ctr,
                pole_inside: false,
                seam_at: None,
            });
        }
    }
    Topo { vertices, edges, faces }
}

fn topology_of(body: &Body) -> Topo {
    if let Some((z, w, h)) = body.sheet {
        let vs = vec![[0.0, 0.0, z], [w, 0.0, z], [w, h, z], [0.0, h, z]];
        let edges = (0..4)
            .map(|i| {
                let (a, b) = (vs[i], vs[(i + 1) % 4]);
                let l = len(sub(b, a));
                Edge {
                    c: Curve::line(a, [(b[0] - a[0]) / l, (b[1] - a[1]) / l, 0.0]),
                    t: [0.0, l],
                    v: [i, (i + 1) % 4],
                    mid: Some([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, z]),
                    faces: Vec::new(),
                }
            })
            .collect();
        let s = Surf {
            kind: SKind::Plane,
            o: [0.0, 0.0, z],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            n: Some([0.0, 0.0, 1.0]),
            ..Surf::default()
        };
        return Topo {
            vertices: vs,
            edges,
            faces: vec![Face {
                name: "sheet".into(),
                s,
                out: 1.0,
                loops: vec![vec![1, 2, 3, 4]],
                at: [w / 2.0, h / 2.0, z],
                pole_inside: false,
                seam_at: None,
            }],
        };
    }
    let mut t = Topo::default();
    for (k, sh) in body.shells.iter().enumerate() {
        let b = box_topo(sh.hi[0] - sh.lo[0], sh.hi[1] - sh.lo[1], sh.hi[2] - sh.lo[2], sh.lo);
        t.vertices.extend(b.vertices);
        t.edges.extend(b.edges.into_iter().map(|e| Edge { v: [e.v[0] + 8 * k, e.v[1] + 8 * k], ..e }));
        t.faces.extend(b.faces.into_iter().map(|f| Face {
            name: format!("{}{}", if k > 0 { k.to_string() } else { String::new() }, f.name),
            out: if sh.inv { -f.out } else { f.out },
            loops: f.loops.iter().map(|l| l.iter().map(|c| c.signum() * (c.abs() + 12 * k as i64)).collect()).collect(),
            ..f
        }));
    }
    t
}

fn mesh_of_body(body: &Body) -> Mesh {
    let mut m = Mesh::default();
    let mut seen: HashMap<[u64; 3], usize> = HashMap::new();
    fn push(m: &mut Mesh, seen: &mut HashMap<[u64; 3], usize>, p: V3) -> usize {
        let k = [(p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits(), (p[2] + 0.0).to_bits()];
        if let Some(i) = seen.get(&k) {
            return *i;
        }
        m.positions.extend(p);
        let i = m.positions.len() / 3 - 1;
        seen.insert(k, i);
        i
    }
    if let Some((z, w, h)) = body.sheet {
        let (a, b, c, d) = (
            push(&mut m, &mut seen, [0.0, 0.0, z]),
            push(&mut m, &mut seen, [w, 0.0, z]),
            push(&mut m, &mut seen, [w, h, z]),
            push(&mut m, &mut seen, [0.0, h, z]),
        );
        m.indices.extend([a, b, c, a, c, d]);
        m.tri_face.extend([0, 0]);
        return m;
    }
    for (k, sh) in body.shells.iter().enumerate() {
        seen.clear();
        for f in 0..6 {
            let a = ax(f);
            let (u, v) = ((a + 1) % 3, (a + 2) % 3);
            let at = if side(f) > 0.0 { sh.hi[a] } else { sh.lo[a] };
            let corner = |x: usize, y: usize| -> V3 {
                let mut p = [0.0; 3];
                p[a] = at;
                p[u] = if x == 1 { sh.hi[u] } else { sh.lo[u] };
                p[v] = if y == 1 { sh.hi[v] } else { sh.lo[v] };
                p
            };
            let mut q = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
            let n = [
                (q[1][1] - q[0][1]) * (q[2][2] - q[0][2]) - (q[1][2] - q[0][2]) * (q[2][1] - q[0][1]),
                (q[1][2] - q[0][2]) * (q[2][0] - q[0][0]) - (q[1][0] - q[0][0]) * (q[2][2] - q[0][2]),
                (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]),
            ];
            if n[a] * side(f) * (if sh.inv { -1.0 } else { 1.0 }) < 0.0 {
                q = [q[0], q[3], q[2], q[1]];
            }
            let i: Vec<usize> = q.iter().map(|p| push(&mut m, &mut seen, *p)).collect();
            m.indices.extend([i[0], i[1], i[2], i[0], i[2], i[3]]);
            m.tri_face.extend([6 * k + f, 6 * k + f]);
        }
    }
    m
}

struct SolidRec {
    h: Handle,
    topo: Option<Topo>,
}

struct M {
    o: Value,
    log: Vec<Value>,
    bodies: HashMap<Handle, Body>,
    solids: HashMap<usize, SolidRec>,
    counts: HashMap<String, usize>,
    next_h: Handle,
    next_n: usize,
}

fn failed(cause: &str) -> KernelError {
    KernelError::new("krn.err.failed", json!({ "cause": cause, "vars": {} }))
}

impl M {
    fn new(o: &Value) -> M {
        M { o: o.clone(), log: Vec::new(), bodies: HashMap::new(), solids: HashMap::new(), counts: HashMap::new(), next_h: 100, next_n: 1 }
    }
    fn l(&mut self, v: Value) {
        self.log.push(summ(&v));
    }
    fn tick(&mut self, n: &str) -> Result<(), KernelError> {
        let c = self.counts.entry(n.to_string()).or_insert(0);
        *c += 1;
        let f = &self.o["fail"];
        if f["on"].as_str() == Some(n) && (f["at"].is_null() || f["at"].as_u64() == Some(*c as u64)) {
            return Err(failed(&format!("engine_{n}")));
        }
        Ok(())
    }
    fn mk(&mut self, b: Body) -> Handle {
        let h = self.next_h;
        self.next_h += 1;
        self.bodies.insert(h, b);
        h
    }
    fn body(&self, h: Handle) -> Result<Body, KernelError> {
        self.bodies.get(&h).cloned().ok_or_else(|| failed("no_body"))
    }
    fn flag(&self, k: &str) -> bool {
        self.o[k] == json!(true)
    }
    /// `call(name, ...args)`: tick, then log.
    fn call(&mut self, name: &str, args: Vec<Value>) -> Result<(), KernelError> {
        self.tick(name)?;
        let mut v = vec![json!("call"), json!(name)];
        v.extend(args);
        self.l(Value::Array(v));
        Ok(())
    }
    fn stats(&mut self, h: Handle) -> Result<(usize, bool, bool), KernelError> {
        self.call("stats", vec![json!(h)])?;
        let b = self.body(h)?;
        Ok((if b.sheet.is_some() { 1 } else { 6 * b.shells.len() }, !self.flag("approx"), b.sheet.is_none()))
    }
    fn bbox(pts: &[V3]) -> (V3, V3) {
        let (mut lo, mut hi): (V3, V3) = ([1e300; 3], [-1e300; 3]);
        for p in pts {
            for k in 0..3 {
                lo[k] = cc_m3d::js::min(lo[k], p[k]);
                hi[k] = cc_m3d::js::max(hi[k], p[k]);
            }
        }
        (lo, hi)
    }
    fn moved(sh: &Shell, plane: usize, by: f64) -> Shell {
        let (mut lo, mut hi) = (sh.lo, sh.hi);
        if side(plane) > 0.0 {
            hi[ax(plane)] += by
        } else {
            lo[ax(plane)] -= by
        }
        Shell { lo, hi, inv: sh.inv }
    }
    fn valid(sh: &Shell) -> bool {
        (0..3).all(|i| sh.hi[i] - sh.lo[i] > 1e-9)
    }
    fn solid_body(shells: Vec<Shell>) -> Body {
        Body { sheet: None, shells }
    }
    fn do_adopt(&mut self, h: Handle, name: &str) -> Entry {
        let n = self.next_n;
        self.next_n += 1;
        self.solids.insert(n, SolidRec { h, topo: None });
        self.l(json!(["adopt", h, name, n]));
        Entry { h, public: n, name: name.to_string(), aka: Value::Null }
    }
    fn curves_json(c: &[ProfCurve]) -> Value {
        Value::Array(c.iter().map(ProfCurve::to_json).collect())
    }
    fn extrude_like(&mut self, name: &str, profile: &[ProfCurve], dir: V3, dist: f64) -> Handle {
        let pts: Vec<V3> = profile
            .iter()
            .flat_map(|c| match c {
                ProfCurve::Line { a, b } => vec![*a, *b],
                ProfCurve::Arc { c, .. } => vec![*c],
                ProfCurve::Nurbs { .. } => vec![[f64::NAN; 3]],
            })
            .collect();
        let (lo, hi) = Self::bbox(&pts);
        let e = add(lo, mul(dir, dist));
        let f = add(hi, mul(dir, dist));
        let (alo, ahi) = Self::bbox(&[lo, hi, e, f]);
        let g = if name == "revolve" { 1.0 } else { 0.0 };
        self.mk(Self::solid_body(vec![Shell { lo: alo.map(|x| x - g), hi: ahi.map(|x| x + g), inv: false }]))
    }
}

impl ProfileEngine for M {
    fn topology(&mut self, h: Handle) -> Result<Topo, KernelError> {
        self.call("topology", vec![json!(h), json!(false)])?;
        Ok(topology_of(&self.body(h)?))
    }
    fn revolve(&mut self, profile: Vec<ProfCurve>, base: V3, axis: V3, angle: f64, tag: &str) -> Result<Handle, KernelError> {
        self.call("revolve", vec![Self::curves_json(&profile), json!(base), json!(axis), json!(angle), json!(tag)])?;
        Ok(self.extrude_like("revolve", &profile, [0.0; 3], 0.0))
    }
    fn extrude(&mut self, profile: Vec<ProfCurve>, direction: V3, distance: f64, tag: &str) -> Result<Handle, KernelError> {
        self.call("extrude", vec![Self::curves_json(&profile), json!(direction), json!(distance), json!(tag)])?;
        Ok(self.extrude_like("extrude", &profile, direction, distance))
    }
    fn boolean(&mut self, a: Handle, b: Handle, op: u8) -> Result<Handle, KernelError> {
        self.call("boolean", vec![json!(a), json!(b), json!(op), json!(false)])?;
        let (ba, bb) = (self.body(a)?, self.body(b)?);
        if ba.sheet.is_some() || bb.sheet.is_some() {
            return Err(failed("engine_boolean"));
        }
        let mut shells = ba.shells.clone();
        shells.extend(bb.shells.iter().map(|s| Shell { inv: if op == 1 { !s.inv } else { s.inv }, ..s.clone() }));
        Ok(self.mk(Self::solid_body(shells)))
    }
    fn dispose(&mut self, h: Handle) -> Result<(), KernelError> {
        self.call("dispose", vec![json!(h)])?;
        self.bodies.remove(&h);
        Ok(())
    }
    fn faces_distance(&mut self, h: Handle, faces: &[usize], pts: &[V3]) -> Result<Vec<Vec<f64>>, KernelError> {
        let flat: Vec<f64> = pts.iter().flatten().copied().collect();
        self.call("facesDistance", vec![json!(h), json!(faces), json!(flat)])?;
        let b = self.body(h)?;
        let rect = |p: V3, a: usize, at: f64, lo: V3, hi: V3| -> f64 {
            let mut s2 = (p[a] - at).powi(2);
            for k in 0..3 {
                if k != a {
                    let c = p[k].max(lo[k]).min(hi[k]);
                    s2 += (p[k] - c).powi(2);
                }
            }
            s2.sqrt()
        };
        Ok(pts
            .iter()
            .map(|p| {
                faces
                    .iter()
                    .map(|f| match b.sheet {
                        Some((z, w, hh)) => rect(*p, 2, z, [0.0; 3], [w, hh, 0.0]),
                        None => {
                            let sh = &b.shells[f / 6];
                            let a = ax(f % 6);
                            rect(*p, a, if side(f % 6) > 0.0 { sh.hi[a] } else { sh.lo[a] }, sh.lo, sh.hi)
                        }
                    })
                    .collect()
            })
            .collect())
    }
    fn set_face_name(&mut self, h: Handle, face: usize, name: &str) -> Result<(), KernelError> {
        self.call("setFaceName", vec![json!(h), json!(face), json!(name)])
    }
    fn fillet(&mut self, h: Handle, edges: &[usize], radius: f64, mode: i32, tag: &str) -> Result<Handle, KernelError> {
        self.call("fillet", vec![json!(h), json!(edges), json!(radius), json!(mode), json!(tag)])?;
        let b = self.body(h)?;
        let grows = self.flag("filletGrows");
        let shells = b
            .shells
            .iter()
            .map(|s| {
                if grows { Shell { lo: s.lo.map(|x| x - radius / 4.0), hi: s.hi.map(|x| x + radius / 4.0), inv: s.inv } } else { s.clone() }
            })
            .collect();
        Ok(self.mk(Self::solid_body(shells)))
    }
    fn curve_list(&mut self, list: Vec<ProfCurve>, arg: &str) -> Result<Vec<ProfCurve>, KernelError> {
        self.l(json!(["curveList", arg, list.len()]));
        if list.is_empty() {
            return Err(KernelError::bad(arg));
        }
        Ok(list)
    }
}

impl OffsetKernel for M {
    fn engine_id(&self) -> String {
        "smlib".into()
    }
    fn entry(&mut self, public: Handle) -> Result<Entry, KernelError> {
        Err(KernelError::new("krn.err.handle", json!({}))).or_else(|e| match self.solids.get(&public) {
            Some(r) => Ok(Entry { h: r.h, public, name: String::new(), aka: Value::Null }),
            None => Err(e),
        })
    }
    fn adopt(&mut self, h: Handle, name: &str) -> Entry {
        self.do_adopt(h, name)
    }
    fn mark_sheet(&mut self, _e: &Entry) {}
    fn finish(&mut self, _t0: f64, h: Handle, name: &str, opts: &Value, extra: &Value, _aka: &Value) -> Result<Finished, KernelError> {
        let st = match self.stats(h) {
            Ok(s) => s,
            Err(e) => {
                let _ = self.dispose(h);
                return Err(e);
            }
        };
        let method = if st.1 { "exact" } else { "approximate" };
        if !st.2 {
            self.dispose(h)?;
            return Err(failed("not_solid"));
        }
        let mut out = json!({ "ok": true, "method": method });
        if let Some(m) = extra.as_object() {
            for (k, v) in m {
                out[k] = v.clone();
            }
        }
        let s = self.do_adopt(h, name);
        out["faces"] = json!(st.0);
        out["solid"] = json!(s.public);
        self.l(json!(["finish", h, name, opts, extra]));
        Ok(Finished { solid: s.public, method: method.into(), out })
    }
    fn drop_entry(&mut self, e: &Entry) -> Result<(), KernelError> {
        self.solids.remove(&e.public);
        self.dispose(e.h)
    }
    fn tessellate(&mut self, public: Handle, _angle: f64) -> Result<Mesh, KernelError> {
        let e = self.entry(public)?;
        Ok(mesh_of_body(&self.body(e.h)?))
    }
    fn topo_of(&mut self, e: &Entry) -> Result<Topo, KernelError> {
        if let Some(t) = self.solids.get(&e.public).and_then(|r| r.topo.clone()) {
            return Ok(t);
        }
        self.call("topology", vec![json!(e.h), json!(true)])?;
        let t = topology_of(&self.body(e.h)?);
        if let Some(r) = self.solids.get_mut(&e.public) {
            r.topo = Some(t.clone());
        }
        Ok(t)
    }
    fn edge_rows(&mut self, public: Handle) -> Result<Vec<EdgeRow>, KernelError> {
        let e = self.entry(public)?;
        let t = topology_of(&self.body(e.h)?);
        Ok(t.edges.iter().enumerate().map(|(i, e)| EdgeRow { index: i, at: e.mid.unwrap_or([f64::NAN; 3]) }).collect())
    }
    fn face_count(&mut self, h: Handle) -> Result<usize, KernelError> {
        Ok(self.stats(h)?.0)
    }
    fn offset_brep(&mut self, h: Handle, d: f64, sharp: bool, tag: &str) -> Result<Handle, KernelError> {
        self.call("offsetBrep", vec![json!(h), json!(d), json!(sharp), json!(tag)])?;
        let b = self.body(h)?;
        if b.sheet.is_some() || b.shells.len() != 1 || self.flag("noBrep") {
            return Err(failed("engine_offset"));
        }
        let sh = &b.shells[0];
        let n = Shell { lo: sh.lo.map(|x| x - d), hi: sh.hi.map(|x| x + d), inv: false };
        if !Self::valid(&n) {
            return Err(failed("engine_collapse"));
        }
        Ok(self.mk(Self::solid_body(vec![n])))
    }
    fn has_shell_body(&self) -> bool {
        self.flag("shellBody")
    }
    fn shell_body(&mut self, h: Handle, faces: &[usize]) -> Result<Handle, KernelError> {
        self.call("shellBody", vec![json!(h), json!(faces)])?;
        let b = self.body(h)?;
        let mut shells: Vec<Shell> = Vec::new();
        for f in faces {
            let s = Shell { lo: b.shells[f / 6].lo, hi: b.shells[f / 6].hi, inv: false };
            if !shells.iter().any(|x| x.lo == s.lo && x.hi == s.hi) {
                shells.push(s);
            }
        }
        Ok(self.mk(Self::solid_body(shells)))
    }
    fn import_solid(&mut self, t: &Topo) -> Result<Handle, KernelError> {
        self.call("importSolid", vec![json!({ "vertices": t.vertices.len(), "edges": t.edges.len(), "faces": t.faces.len(), "names": t.faces.iter().map(|f| f.name.clone()).collect::<Vec<_>>() })])?;
        if t.vertices.is_empty() {
            return Err(failed("engine_import"));
        }
        let (lo, hi) = Self::bbox(&t.vertices);
        Ok(self.mk(Self::solid_body(vec![Shell { lo, hi, inv: false }])))
    }
    fn offset_wall(&mut self, h: Handle, t: f64, idx: &[usize], by: &[f64], tag: &str) -> Result<Handle, KernelError> {
        self.call("offsetWall", vec![json!(h), json!(t), json!(idx), json!(by), json!(tag)])?;
        let b = self.body(h)?;
        let sh = &b.shells[0];
        let mut n = Shell { lo: sh.lo, hi: sh.hi, inv: false };
        for f in 0..6 {
            n = Self::moved(
                &n,
                f,
                match idx.iter().position(|x| *x == f) {
                    Some(j) => -by[j],
                    None => t,
                },
            );
        }
        if !Self::valid(&n) {
            return Err(failed("engine_collapse"));
        }
        Ok(self.mk(Self::solid_body(vec![n])))
    }
    fn offset_sheet(&mut self, h: Handle, d: f64, sharp: bool, tag: &str) -> Result<Handle, KernelError> {
        self.call("offsetSheet", vec![json!(h), json!(d), json!(sharp), json!(tag)])?;
        let b = self.body(h)?;
        let Some((z, w, hh)) = b.sheet else { return Err(failed("engine_sheet")) };
        Ok(self.mk(Body { sheet: Some((z + d, w, hh)), shells: Vec::new() }))
    }
    fn thicken_sheet(&mut self, h: Handle, d: f64, sharp: bool, tag: &str) -> Result<Handle, KernelError> {
        self.call("thickenSheet", vec![json!(h), json!(d), json!(sharp), json!(tag)])?;
        let b = self.body(h)?;
        let Some((z, w, hh)) = b.sheet else { return Err(failed("engine_sheet")) };
        let zz = if self.flag("thickWrong") {
            [z, z + d / 3.0]
        } else if d > 0.0 {
            [z, z + d]
        } else {
            [z + d, z]
        };
        Ok(self.mk(Self::solid_body(vec![Shell { lo: [0.0, 0.0, zz[0]], hi: [w, hh, zz[1]], inv: false }])))
    }
    fn has_planes(&self) -> bool {
        self.flag("planes")
    }
    fn planes(&mut self, e: &Entry, d: f64) -> Result<Option<Handle>, KernelError> {
        self.l(json!(["planes", e.h, d]));
        let b = self.body(e.h)?;
        if b.sheet.is_some() || b.shells.len() != 1 {
            return Ok(None);
        }
        let sh = &b.shells[0];
        if self.flag("planesSmall") && len(sub(sh.hi, sh.lo)) > 150.0 {
            return Ok(None);
        }
        let n = Shell { lo: sh.lo.map(|x| x - d), hi: sh.hi.map(|x| x + d), inv: false };
        if !Self::valid(&n) {
            return Ok(None);
        }
        Ok(Some(self.mk(Self::solid_body(vec![n]))))
    }
    fn has_scaled(&self) -> bool {
        self.flag("scaled")
    }
    fn scaled(&mut self, h: Handle, k: f64) -> Result<Handle, KernelError> {
        self.call("scaled", vec![json!(h), json!(k)])?;
        let b = self.body(h)?;
        if b.sheet.is_some() {
            return Ok(self.mk(b));
        }
        Ok(self.mk(Self::solid_body(
            b.shells.iter().map(|s| Shell { lo: s.lo.map(|x| x * k), hi: s.hi.map(|x| x * k), inv: s.inv }).collect(),
        )))
    }
    fn model_extent(&mut self, h: Handle) -> Result<f64, KernelError> {
        self.call("modelExtent", vec![json!(h)])?;
        let b = self.body(h)?;
        let pts: Vec<V3> = match b.sheet {
            Some((_, w, hh)) => vec![[0.0; 3], [w, hh, 0.0]],
            None => b.shells.iter().flat_map(|s| [s.lo, s.hi]).collect(),
        };
        let (lo, hi) = Self::bbox(&pts);
        Ok(len(sub(hi, lo)))
    }
    fn sheet_extrude(&mut self, curves: Vec<ProfCurve>, direction: V3, distance: f64, tag: &str) -> Result<Handle, KernelError> {
        self.call("sheetExtrude", vec![Self::curves_json(&curves), json!(direction), json!(distance), json!(tag)])?;
        Ok(self.mk(Body { sheet: Some((0.0, 4.0, 3.0)), shells: Vec::new() }))
    }
    fn sheet_revolve(&mut self, curves: Vec<ProfCurve>, base: V3, axis: V3, angle: f64, tag: &str) -> Result<Handle, KernelError> {
        self.call("sheetRevolve", vec![Self::curves_json(&curves), json!(base), json!(axis), json!(angle), json!(tag)])?;
        Ok(self.mk(Body { sheet: Some((0.0, 4.0, 3.0)), shells: Vec::new() }))
    }
    fn sheet_planar(&mut self, curves: Vec<ProfCurve>, tag: &str) -> Result<Handle, KernelError> {
        self.call("sheetPlanar", vec![Self::curves_json(&curves), json!(tag)])?;
        Ok(self.mk(Body { sheet: Some((0.0, 4.0, 3.0)), shells: Vec::new() }))
    }
    fn sheet_sew(&mut self, sheets: &[Handle], tag: &str) -> Result<Handle, KernelError> {
        self.call("sheetSew", vec![json!(sheets), json!(tag)])?;
        Ok(self.mk(Body { sheet: Some((0.0, 5.0, 2.0)), shells: Vec::new() }))
    }
}

fn pc(v: &Value) -> ProfCurve {
    ProfCurve::Line { a: jv3(&v["a"]), b: jv3(&v["b"]) }
}

fn result_json(r: Result<Value, KernelError>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": e.code, "vars": e.vars }),
    }
}
fn fin(f: Finished) -> Value {
    json!({ "solid": f.solid, "out": f.out })
}

#[test]
fn thin_matches_javascript() {
    let o = parse(ORACLE);
    for t in o["thin"].as_array().unwrap() {
        let n = t["n"].as_u64().unwrap_or(0) as usize;
        let got = thin((0..n).collect::<Vec<usize>>(), jnum(&t["k"]));
        assert_same("thin", &t["got"], &json!(got));
    }
}

#[test]
fn offsets_walls_and_sheets_match_javascript_call_for_call() {
    let o = parse(ORACLE);
    let (mut made, mut refused) = (0, 0);
    let mut ways: HashMap<String, usize> = HashMap::new();
    for s in o["scenarios"].as_array().unwrap() {
        let name = s["name"].as_str().unwrap_or("?");
        let c = &s["call"];
        let mut m = M::new(&s["opts"]);
        let h = m.mk(body_of_json(&s["body"]));
        let src = m.do_adopt(h, "src");
        let tag = "tg";
        let none = json!({});
        let r: Result<Value, KernelError> = {
            let mut ops = OffsetOps::new(&mut m);
            match c["op"].as_str().unwrap_or("") {
                "offset" => ops.offset(0.0, &src, jnum(&c["d"]), c["corners"].as_str().unwrap_or(""), tag, &c["opts"]).map(fin),
                "wall" => {
                    let open: Vec<usize> = c["open"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect();
                    let own: Vec<(usize, f64)> =
                        c["own"].as_array().unwrap().iter().map(|p| (p[0].as_u64().unwrap_or(0) as usize, jnum(&p[1]))).collect();
                    ops.wall(0.0, &src, &open, jnum(&c["t"]), &own, tag, &none).map(fin)
                }
                "thicken" => ops
                    .thicken(0.0, &src, jnum(&c["thickness"]), c["both"] == json!(true), c["corners"].as_str().unwrap_or(""), tag, &none)
                    .map(fin),
                "exactWall" => {
                    let open: Vec<usize> = c["open"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect();
                    ops.exact_wall(0.0, &src, &open, jnum(&c["t"]), tag, &none).map(|r| r.map(fin).unwrap_or(Value::Null))
                }
                "sheet" => {
                    let spec = &c["spec"];
                    let a = &spec["a"];
                    let profile: Vec<ProfCurve> = a["profile"].as_array().map(|p| p.iter().map(pc).collect()).unwrap_or_default();
                    let sp = match spec["kind"].as_str().unwrap_or("") {
                        "extrude" => Some(SheetSpec::Extrude { profile, direction: jv3(&a["direction"]), distance: jnum(&a["distance"]) }),
                        "revolve" => {
                            Some(SheetSpec::Revolve { profile, base: jv3(&a["base"]), axis: jv3(&a["axis"]), angle: a["angle"].as_f64() })
                        }
                        "planar" => Some(SheetSpec::Planar { profile }),
                        "sew" => {
                            let hh = ops.k.mk(Body { sheet: Some((0.0, 1.0, 1.0)), shells: Vec::new() });
                            let e = ops.k.do_adopt(hh, "a");
                            Some(SheetSpec::Sew { sheets: vec![e.public] })
                        }
                        _ => None,
                    };
                    match sp {
                        Some(sp) => ops.sheet(sp, "nm").map(|d| json!({ "solid": d.solid, "sheet": true, "engine": d.engine })),
                        None => Err(KernelError::bad("kind")),
                    }
                }
                other => panic!("unknown op {other}"),
            }
        };
        let got = result_json(r);
        assert_same(&format!("{name}: result"), &s["r"], &got);
        assert_same(&format!("{name}: calls"), &s["log"], &Value::Array(m.log.clone()));
        if got.get("ok").is_some() {
            made += 1
        } else {
            refused += 1
        }
        if let Some(w) = got["ok"]["out"]["way"].as_str() {
            *ways.entry(w.to_string()).or_insert(0) += 1;
        }
    }
    assert!(made >= 30 && refused >= 10, "{made} {refused}");
    for w in ["kernel", "shells", "planes", "scaled", "cut", "section"] {
        assert!(ways.contains_key(w), "no scenario went the way {w}: {ways:?}");
    }
}
