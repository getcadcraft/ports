//! dims-solid.js (CadCraft 0.17.0, MW.1528): dimensions tied to the corners, edges and round edges of 3D solids. The drafting view
//! snaps to the drawing's own solids (the 3D model, seen in plan: world X and Y in drawing units) and a dimension made on those
//! points ties itself to them. A tie is kept in the dimension's `assoc` as `{ t: 'i<instance id>', g, p, w, m, d, r }`:
//!
//! - `g`: `sv<vertex>` corner · `se<edge>:m|a|b` middle or end of an edge · `sc<curve>` centre of a round edge · `so<curve>` the
//!   round edge itself (radius, diameter) · `sp` a point of a solid nested inside the solid (position only)
//! - `p` the feature in the solid's own coordinates (metres) · `w` where it was in the model (metres) · `m` the solid's placement
//!   then · `d` the definition then · `r` the radius (metres, `so` only).
//!
//! The functions take the model and `k` (metres per drawing unit; JS `doc.model3d.k`). Where the JS answers nothing while a big
//! file's loose faces are still arriving (`facesWaiting`) the caller does the same by not calling. The JS caches the solids of
//! a model by its version; here they are worked out on each call.
//!
//! Solids of other programs inside a block (`blockSolidPoints`, `blockPoint`) take the blocks as JSON through a lookup, and the
//! ACIS reader's bodies through a callback (the reader is not in this crate; the callback answers `None` while it is "loading").

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use cc_cad::js;
use cc_cad_geom::acis_plan::{Body, wire_of};
use cc_m3d::Model;
use cc_m3d::def::{Def, Inst};
use cc_m3d::js::hypot3;
use cc_m3d::ops::curve_info;
use cc_m3d::vec::{M4, P3, apply, apply_dir, dist, invert, mmul, norm};
use serde_json::{Map, Value, json};

/// 0.01 mm: how near a feature must be to count as the same one.
const TOL_M: f64 = 1e-5;

/// `solidLink(g)`: a link to one of our own solids.
pub fn solid_link(g: &str) -> bool {
    let mut c = g.chars();
    c.next() == Some('s') && matches!(c.next(), Some('v' | 'e' | 'c' | 'o' | 'p'))
}

/// A feature of a definition, in its own coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalFeature {
    pub g: String,
    /// `end`, `qua`, `mid`, `cen` or `rim`
    pub kind: &'static str,
    pub p: P3,
    pub r: f64,
    pub n: P3,
    pub pts: Vec<P3>,
    pub closed: bool,
}
fn lf(g: String, kind: &'static str, p: P3) -> LocalFeature {
    LocalFeature { g, kind, p, r: 0.0, n: [0.0; 3], pts: vec![], closed: false }
}
fn id_str(id: f64) -> String {
    js::num_to_string(id)
}

/// `localFeatures(def)`: the features a definition offers, in its own coordinates.
pub fn local_features(def: &Def) -> Vec<LocalFeature> {
    let mut out = Vec::new();
    if def.mesh.is_some() {
        return out;
    }
    let mut cids: Vec<&str> = Vec::new();
    for e in def.edges.values() {
        if let Some(c) = e.curve.as_deref()
            && !cids.contains(&c)
        {
            cids.push(c);
        }
    }
    let mut on_round: Vec<u64> = Vec::new();
    for cid in cids {
        let Some(ci) = curve_info(def, cid) else { continue };
        if !ci.round {
            continue;
        }
        let (Some(center), normal) = (ci.center, ci.normal.unwrap_or([0.0, 0.0, 1.0])) else { continue };
        out.push(lf(format!("sc{cid}"), "cen", center));
        let radius = ci.radius;
        out.push(LocalFeature {
            g: format!("so{cid}"),
            kind: "rim",
            p: center,
            r: radius,
            n: normal,
            pts: ci.verts.iter().filter_map(|v| def.verts.get(*v).copied()).collect(),
            closed: ci.closed,
        });
        if ci.kind == "polygon" {
            continue;
        }
        on_round.extend(ci.edges.iter().map(|e| e.to_bits()));
        for v in &ci.verts {
            let Some(q) = def.verts.get(*v).copied() else { continue };
            let (dx, dy) = (q[0] - center[0], q[1] - center[1]);
            let quarter = dx.abs() <= radius * 1e-6 || dy.abs() <= radius * 1e-6;
            let end = !ci.closed && (ci.verts.first() == Some(v) || ci.verts.last() == Some(v));
            if quarter || end {
                out.push(lf(format!("sv{}", id_str(*v)), if end { "end" } else { "qua" }, q));
            }
        }
    }
    let mut ends: Vec<f64> = Vec::new();
    for (id, e) in def.edges.iter() {
        if e.soft || e.hidden || on_round.contains(&id.to_bits()) {
            continue;
        }
        let (Some(a), Some(b)) = (def.verts.get(e.a), def.verts.get(e.b)) else { continue };
        for v in [e.a, e.b] {
            if !ends.iter().any(|x| *x == v) {
                ends.push(v);
            }
        }
        out.push(lf(format!("se{}:m", id_str(id)), "mid", [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0]));
    }
    for v in ends {
        if let Some(q) = def.verts.get(v) {
            out.push(lf(format!("sv{}", id_str(v)), "end", *q));
        }
    }
    out
}

/// `lengthScale(m)`
pub fn length_scale(m: &M4) -> f64 {
    let l = hypot3(m[0], m[1], m[2]);
    if l == 0.0 || l.is_nan() { 1.0 } else { l }
}

/// A feature in model coordinates (metres).
#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub g: String,
    pub kind: &'static str,
    /// in the solid's own coordinates
    pub p: P3,
    /// in the model
    pub w: P3,
    pub iid: f64,
    pub def: String,
    pub m: M4,
    pub r: f64,
    pub n: P3,
    pub pts: Vec<P3>,
    pub closed: bool,
}

/// One top-level solid: its plan box and what it holds.
struct Solid {
    iid: f64,
    inst: Inst,
    /// minx, miny, maxx, maxy
    bbox: [f64; 4],
    /// (definition id, placement in the model, depth)
    nodes: Vec<(String, M4, usize)>,
}
impl Solid {
    /// Every feature in model coordinates, nested parts included (position only).
    fn list(&self, m3: &Model) -> Vec<Feature> {
        let mut out = Vec::new();
        for (did, m, depth) in &self.nodes {
            let Some(d) = m3.defs.get(did.as_str()) else { continue };
            for f in local_features(d) {
                let w = apply(m, f.p);
                let mut it = Feature {
                    g: if *depth > 0 { "sp".into() } else { f.g.clone() },
                    kind: f.kind,
                    p: if *depth > 0 { apply(&invert(&self.inst.m), w) } else { f.p },
                    w,
                    iid: self.iid,
                    def: self.inst.def.clone(),
                    m: self.inst.m,
                    r: 0.0,
                    n: [0.0; 3],
                    pts: vec![],
                    closed: false,
                };
                if f.kind == "rim" {
                    if *depth > 0 {
                        continue;
                    }
                    it.r = f.r * length_scale(m);
                    it.n = norm(apply_dir(m, f.n));
                    it.pts = f.pts.iter().map(|q| apply(m, *q)).collect();
                    it.closed = f.closed;
                }
                out.push(it);
            }
        }
        out
    }
}
fn walk_nodes(
    m3: &Model,
    d: &Def,
    did: &str,
    m: &M4,
    depth: usize,
    off: &std::collections::HashSet<String>,
    nodes: &mut Vec<(String, M4, usize)>,
) {
    nodes.push((did.to_string(), *m, depth));
    if depth < 16 {
        for child in d.insts.values() {
            let Some(cd) = m3.defs.get(child.def.as_str()) else { continue };
            if !child.hidden && !child.tag.as_ref().is_some_and(|t| off.contains(t)) {
                walk_nodes(m3, cd, &child.def, &mmul(m, &child.m), depth + 1, off, nodes);
            }
        }
    }
}
fn solid_at(m3: &Model, iid: f64, inst: &Inst, off: &std::collections::HashSet<String>) -> Option<Solid> {
    let def = m3.defs.get(inst.def.as_str())?;
    let mut nodes = Vec::new();
    walk_nodes(m3, def, &inst.def, &inst.m, 0, off, &mut nodes);
    let mut bbox = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for (did, m, _) in &nodes {
        let Some(d) = m3.defs.get(did.as_str()) else { continue };
        for q in d.verts.values() {
            let w = apply(m, *q);
            if w[0] < bbox[0] {
                bbox[0] = w[0];
            }
            if w[1] < bbox[1] {
                bbox[1] = w[1];
            }
            if w[0] > bbox[2] {
                bbox[2] = w[0];
            }
            if w[1] > bbox[3] {
                bbox[3] = w[1];
            }
        }
    }
    Some(Solid { iid, inst: inst.clone(), bbox, nodes })
}
fn solids(m3: &Model) -> Vec<Solid> {
    let Some(root) = m3.root() else { return vec![] };
    if root.insts.is_empty() {
        return vec![];
    }
    let off = m3.hidden_tags();
    let mut out = Vec::new();
    for (iid, inst) in root.insts.iter() {
        if inst.hidden || inst.tag.as_ref().is_some_and(|t| off.contains(t)) {
            continue;
        }
        if let Some(s) = solid_at(m3, iid, inst, &off) {
            out.push(s);
        }
    }
    out
}
fn in_box(s: &Solid, w: P3, tol: f64) -> bool {
    w[0] >= s.bbox[0] - tol && w[0] <= s.bbox[2] + tol && w[1] >= s.bbox[1] - tol && w[1] <= s.bbox[3] + tol
}

/// A snap point on a solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub pr: f64,
}
fn priority(kind: &str) -> f64 {
    match kind {
        "end" => 0.5,
        "mid" => 1.5,
        "cen" => 2.5,
        _ => 3.5,
    }
}
/// `solidSnaps(doc, p, r, kinds)`: the solid snaps near the point `(px, py)` within `r` (drawing units).
pub fn solid_snaps(m3: &Model, k: f64, px: f64, py: f64, r: f64, kinds: &[&str]) -> Vec<Snap> {
    let list = solids(m3);
    if list.is_empty() || !["end", "mid", "cen", "qua"].iter().any(|x| kinds.contains(x)) {
        return vec![];
    }
    let (x, y, rm) = (px * k, py * k, r * k);
    let mut out = Vec::new();
    for s in &list {
        if x < s.bbox[0] - rm || x > s.bbox[2] + rm || y < s.bbox[1] - rm || y > s.bbox[3] + rm {
            continue;
        }
        for f in s.list(m3) {
            if !kinds.contains(&f.kind) || (f.w[0] - x).abs() > rm || (f.w[1] - y).abs() > rm {
                continue;
            }
            out.push(Snap { kind: f.kind, x: f.w[0] / k, y: f.w[1] / k, z: f.w[2] / k, pr: priority(f.kind) });
        }
    }
    out
}

fn link_of(f: &Feature) -> Value {
    let mut o = Map::new();
    o.insert("t".into(), json!(format!("i{}", id_str(f.iid))));
    o.insert("g".into(), json!(f.g));
    o.insert("p".into(), json!(f.p));
    o.insert("w".into(), json!(f.w));
    o.insert("m".into(), json!(f.m));
    o.insert("d".into(), json!(f.def));
    if f.kind == "rim" {
        o.insert("r".into(), json!(f.r));
    }
    Value::Object(o)
}
/// `tolM(k, x, y)`
pub fn tol_m(k: f64, x: f64, y: f64) -> f64 {
    js::max(TOL_M * 0.1, 1e-6 * js::max(1.0, js::max(x.abs(), y.abs())) * k)
}

/// `featureAt(doc, p, z)`: the solid feature at a point of the drawing plane (the highest, or the nearest `z`) → a link.
pub fn feature_at(m3: &Model, k: f64, px: f64, py: f64, z: Option<f64>) -> Option<Value> {
    let list = solids(m3);
    if list.is_empty() {
        return None;
    }
    let (x, y, tol) = (px * k, py * k, tol_m(k, px, py));
    let mut best: Option<Feature> = None;
    let mut bs: Option<(f64, f64)> = None;
    let rank = |kind: &str| match kind {
        "end" | "qua" => 0.0,
        "cen" => 1.0,
        "mid" => 2.0,
        _ => 3.0,
    };
    for s in &list {
        if x < s.bbox[0] - tol || x > s.bbox[2] + tol || y < s.bbox[1] - tol || y > s.bbox[3] + tol {
            continue;
        }
        for f in s.list(m3) {
            if f.kind == "rim" || (f.w[0] - x).abs() > tol || (f.w[1] - y).abs() > tol {
                continue;
            }
            let h = match z {
                Some(z) if z.is_finite() => (f.w[2] - z * k).abs(),
                _ => -f.w[2],
            };
            let score = (h, rank(f.kind));
            let better = match bs {
                None => true,
                Some(b) => score.0 < b.0 - TOL_M || ((score.0 - b.0).abs() <= TOL_M && score.1 < b.1),
            };
            if better {
                best = Some(f);
                bs = Some(score);
            }
        }
    }
    best.map(|f| link_of(&f))
}

fn flat_circle(f: &Feature) -> bool {
    f.n[2].abs() > 1.0 - 1e-9
}
fn seg_dist(x: f64, y: f64, a: P3, b: P3) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 != 0.0 { js::max(0.0, js::min(1.0, ((x - a[0]) * dx + (y - a[1]) * dy) / l2)) } else { 0.0 };
    js::hypot(x - a[0] - dx * t, y - a[1] - dy * t)
}
/// What [`rim_at`] finds: the link, the centre and the radius (drawing units).
#[derive(Clone, Debug, PartialEq)]
pub struct Rim {
    pub link: Value,
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
}
/// `rimAt(doc, p, tol, z)`: the round edge (in a plane parallel to the drawing's) nearest the point.
pub fn rim_at(m3: &Model, k: f64, px: f64, py: f64, tol: f64, z: Option<f64>) -> Option<Rim> {
    let list = solids(m3);
    if list.is_empty() {
        return None;
    }
    let (x, y, tm) = (px * k, py * k, tol * k);
    let mut best: Option<Feature> = None;
    let mut bd = f64::INFINITY;
    let mut bz = f64::NEG_INFINITY;
    for s in &list {
        if x < s.bbox[0] - tm || x > s.bbox[2] + tm || y < s.bbox[1] - tm || y > s.bbox[3] + tm {
            continue;
        }
        for f in s.list(m3) {
            if f.kind != "rim" || !flat_circle(&f) {
                continue;
            }
            let mut d = f64::INFINITY;
            let n = f.pts.len();
            let mut i = 0usize;
            while i + 1 < n + usize::from(f.closed) {
                if let (Some(a), Some(b)) = (f.pts.get(i), f.pts.get((i + 1) % n)) {
                    d = js::min(d, seg_dist(x, y, *a, *b));
                }
                i += 1;
            }
            let h = match z {
                Some(z) if z.is_finite() => -(f.w[2] - z * k).abs(),
                _ => f.w[2],
            };
            if d <= tm && (d < bd - TOL_M || ((d - bd).abs() <= TOL_M && h > bz)) {
                bd = d;
                bz = h;
                best = Some(f);
            }
        }
    }
    best.map(|f| Rim { link: link_of(&f), cx: f.w[0] / k, cy: f.w[1] / k, r: f.r / k })
}

fn same3(a: P3, b: P3, tol: f64) -> bool {
    dist(a, b) <= tol
}
fn kind_fits(g: &str, f: &Feature) -> bool {
    if g.starts_with("so") {
        return f.kind == "rim";
    }
    if g.starts_with("sc") {
        return f.kind == "cen";
    }
    if g.starts_with("se") {
        return f.kind == "mid" || (!g.ends_with(":m") && (f.kind == "end" || f.kind == "qua"));
    }
    f.kind == "end" || f.kind == "qua" || g == "sp"
}
fn digits(s: &str) -> Option<f64> {
    (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())).then(|| js::str_to_number(s))
}
/// `byIds(m3, iid, inst, g)`: the feature a link names by its ids in a solid that still has the same definition.
fn by_ids(m3: &Model, iid: f64, inst: &Inst, g: &str) -> Option<Feature> {
    let def = m3.defs.get(inst.def.as_str())?;
    if def.mesh.is_some() {
        return None;
    }
    let made = |p: P3, kind: &'static str, r: f64| Feature {
        g: g.to_string(),
        kind,
        p,
        w: apply(&inst.m, p),
        iid,
        def: inst.def.clone(),
        m: inst.m,
        r,
        n: [0.0; 3],
        pts: vec![],
        closed: false,
    };
    if let Some(rest) = g.strip_prefix("sv")
        && let Some(id) = digits(rest)
    {
        let q = def.verts.get(id)?;
        return Some(made(*q, "end", 0.0));
    }
    if let Some(rest) = g.strip_prefix("se")
        && let Some((ids, w)) = rest.split_once(':')
        && let Some(id) = digits(ids)
        && matches!(w, "a" | "b" | "m")
    {
        let e = def.edges.get(id)?;
        let (a, b) = (*def.verts.get(e.a)?, *def.verts.get(e.b)?);
        let p = match w {
            "a" => a,
            "b" => b,
            _ => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0],
        };
        return Some(made(p, if w == "m" { "mid" } else { "end" }, 0.0));
    }
    if let Some(rest) = g.strip_prefix('s')
        && let Some(c) = rest.chars().next()
        && (c == 'c' || c == 'o')
        && rest.len() > 1
    {
        let ci = curve_info(def, rest.get(1..)?)?;
        if !ci.round {
            return None;
        }
        let center = ci.center?;
        return Some(if c == 'o' { made(center, "rim", ci.radius * length_scale(&inst.m)) } else { made(center, "cen", 0.0) });
    }
    None
}

/// Where a tied feature is now (drawing units), its radius when it is a round edge, and the link brought up to date.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub x: f64,
    pub y: f64,
    pub r: Option<f64>,
    pub link: Value,
}
fn p3_of(v: Option<&Value>) -> Option<P3> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}
/// `resolve(doc, link)`: where a tied feature is now, and the link brought up to date.
pub fn resolve(m3: &Model, k: f64, link: &Value) -> Option<Resolved> {
    let g = js::to_js_string(link.get("g").unwrap_or(&Value::Null));
    let t = js::to_js_string(link.get("t").unwrap_or(&Value::Null));
    let iid = js::str_to_number(t.get(1..).unwrap_or(""));
    let done = |f: &Feature| Resolved { x: f.w[0] / k, y: f.w[1] / k, r: (f.kind == "rim").then(|| f.r / k), link: link_of(f) };
    let link_r = link.get("r").and_then(Value::as_f64);
    if let Some(inst) = m3.root().and_then(|r| r.insts.get(iid))
        && Some(inst.def.as_str()) == link.get("d").and_then(Value::as_str)
        && let Some(f) = by_ids(m3, iid, inst, &g)
    {
        return Some(done(&f));
    }
    let list = solids(m3);
    let ok_r = |x: &Feature| !g.starts_with("so") || link_r.is_none() || (x.r - link_r.unwrap_or(0.0)).abs() <= TOL_M;
    if let Some(own) = list.iter().find(|s| s.iid == iid)
        && let Some(p) = p3_of(link.get("p"))
    {
        let want = apply(&own.inst.m, p);
        if let Some(f) = own.list(m3).iter().find(|x| kind_fits(&g, x) && same3(x.w, want, TOL_M) && ok_r(x)) {
            return Some(done(f));
        }
    }
    if let Some(w) = p3_of(link.get("w")) {
        for s in &list {
            if !in_box(s, w, TOL_M * 100.0) {
                continue;
            }
            if let Some(f) = s.list(m3).iter().find(|x| kind_fits(&g, x) && same3(x.w, w, TOL_M) && ok_r(x)) {
                return Some(done(f));
            }
        }
    }
    None
}

/// The movement between two links of the same feature of a solid that was only moved, turned, scaled or mirrored.
#[derive(Clone, Debug, PartialEq)]
pub struct Movement {
    d: M4,
    k: f64,
    z: f64,
    /// the matrix rounded to 1e-7, as text (the JS function's `key`)
    pub key: String,
}
impl Movement {
    /// The moved drawing point.
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let v = apply(&self.d, [x * self.k, y * self.k, self.z]);
        (v[0] / self.k, v[1] / self.k)
    }
}
/// `movement(doc, was, now)`: a function of a drawing point, or None when the solid was reshaped or replaced.
pub fn movement(k: f64, was: &Value, now: &Value) -> Option<Movement> {
    let m16 = |v: &Value| -> Option<M4> {
        let a = v.get("m")?.as_array()?;
        let mut m = [0.0; 16];
        for (i, s) in m.iter_mut().enumerate() {
            *s = a.get(i)?.as_f64()?;
        }
        Some(m)
    };
    if was.get("t") != now.get("t") || was.get("d") != now.get("d") {
        return None;
    }
    let (wm, nm) = (m16(was)?, m16(now)?);
    let (wp, np) = (p3_of(was.get("p"))?, p3_of(now.get("p"))?);
    if dist(wp, np) > 1e-9 {
        return None;
    }
    let d = mmul(&nm, &invert(&wm));
    let key = d.iter().map(|v| js::num_to_string(js::round(v * 1e7))).collect::<Vec<_>>().join(",");
    Some(Movement { d, k, z: p3_of(was.get("w"))?[2], key })
}

/// `tieNew(doc, dim, zs)`: the ties a new linear or aligned dimension gets (`p1`, `p2` as drawing points).
pub fn tie_new(m3: &Model, k: f64, p1: Option<(f64, f64)>, p2: Option<(f64, f64)>, zs: &[Option<f64>]) -> (Option<Value>, Option<Value>) {
    if m3.root().is_none() {
        return (None, None);
    }
    let (Some(a), Some(b)) = (p1, p2) else { return (None, None) };
    (feature_at(m3, k, a.0, a.1, zs.first().copied().flatten()), feature_at(m3, k, b.0, b.1, zs.get(1).copied().flatten()))
}

// ---- solids of other programs inside blocks ----
const MAX_POINTS: usize = 20000;
type M2 = [f64; 6];
fn apply2(m: &M2, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
/// `invert2(m)`
pub fn invert2(m: &M2) -> Option<M2> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det == 0.0 || det.is_nan() {
        return None;
    }
    let (a, b, c, e) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    Some([a, b, c, e, -(a * m[4] + c * m[5]), -(b * m[4] + e * m[5])])
}
fn mul2(a: &M2, b: &M2) -> M2 {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}
fn num_or0(v: Option<&Value>) -> f64 {
    let x = match v {
        None | Some(Value::Null) => 0.0,
        Some(x) => js::to_number(x),
    };
    if x == 0.0 || x.is_nan() { 0.0 } else { x }
}
fn num_nn(v: Option<&Value>, d: f64) -> f64 {
    match v {
        None | Some(Value::Null) => d,
        Some(x) => js::to_number(x),
    }
}
/// `insertMatrix2(e, b)` (blockplace.js): the 2D affine of a block reference.
pub fn insert_matrix2(e: &Value, b: &Value) -> M2 {
    let rot = num_or0(e.get("rot"));
    let (c, s) = (rot.cos(), rot.sin());
    let (sx, sy) = (num_nn(e.get("sx"), 1.0), num_nn(e.get("sy"), 1.0));
    let base = b.get("base");
    let (bx, by) = (num_or0(base.and_then(|x| x.get("x"))), num_or0(base.and_then(|x| x.get("y"))));
    let (a, bb, cc, d) = (c * sx, s * sx, -s * sy, c * sy);
    [a, bb, cc, d, num_or0(e.get("x")) - (a * bx + cc * by), num_or0(e.get("y")) - (bb * bx + d * by)]
}
const MAX_DEPTH: usize = 16;
fn holds(b: &Value) -> bool {
    b.get("solids").and_then(Value::as_array).is_some_and(|l| !l.is_empty())
}
/// `leadsTo(blockOf, has)(name)`: does this block, or a block it references, hold a solid?
fn leads_to<'a>(
    block_of: &dyn Fn(&str) -> Option<&'a Value>,
    name: &str,
    depth: usize,
    memo: &mut std::collections::HashMap<String, bool>,
) -> bool {
    if let Some(k) = memo.get(name) {
        return *k;
    }
    if depth > MAX_DEPTH {
        return false;
    }
    memo.insert(name.to_string(), false);
    let Some(b) = block_of(name) else { return false };
    let mut r = holds(b);
    if !r && let Some(ents) = b.get("entities").and_then(Value::as_array) {
        for e in ents {
            if e.get("type").and_then(Value::as_str) != Some("insert") {
                continue;
            }
            let Some(cn) = e.get("block").and_then(Value::as_str) else { continue };
            if block_of(cn).is_some() && leads_to(block_of, cn, depth + 1, memo) {
                r = true;
                break;
            }
        }
    }
    memo.insert(name.to_string(), r);
    r
}
/// `walkRefs([e], blockOf, { has: holds })`: (block, matrix to model space) of the reference and of the references nested in it.
fn walk_refs<'a>(e: &'a Value, block_of: &dyn Fn(&str) -> Option<&'a Value>) -> Vec<(&'a Value, M2)> {
    fn go<'a>(
        list: &'a [Value],
        at: &M2,
        depth: usize,
        block_of: &dyn Fn(&str) -> Option<&'a Value>,
        memo: &mut std::collections::HashMap<String, bool>,
        out: &mut Vec<(&'a Value, M2)>,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        for e in list {
            if e.get("type").and_then(Value::as_str) != Some("insert") {
                continue;
            }
            let Some(name) = e.get("block").and_then(Value::as_str) else { continue };
            let Some(b) = block_of(name) else { continue };
            if !leads_to(block_of, name, 0, memo) {
                continue;
            }
            let m = mul2(at, &insert_matrix2(e, b));
            out.push((b, m));
            if let Some(ents) = b.get("entities").and_then(Value::as_array) {
                go(ents, &m, depth + 1, block_of, memo, out);
            }
        }
    }
    let mut out = Vec::new();
    let mut memo = std::collections::HashMap::new();
    go(std::slice::from_ref(e), &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, block_of, &mut memo, &mut out);
    out
}
/// A point of the solids a block reference shows: world x, y and the point in the reference's block coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockPt {
    pub x: f64,
    pub y: f64,
    pub p: [f64; 2],
}
/// `blockSolidPoints(e, blocks)`: `bodies_of(item)` is what the ACIS reader made of an ACIS item (None while it is not ready).
pub fn block_solid_points<'a>(
    e: &'a Value,
    block_of: &dyn Fn(&str) -> Option<&'a Value>,
    bodies_of: &dyn Fn(&Value) -> Option<Vec<Body>>,
) -> Vec<BlockPt> {
    let mut out = Vec::new();
    if e.get("type").and_then(Value::as_str) != Some("insert") {
        return out;
    }
    let Some(b) = e.get("block").and_then(Value::as_str).and_then(block_of) else { return out };
    let m = insert_matrix2(e, b);
    let Some(inv) = invert2(&m) else { return out };
    for (blk, rm) in walk_refs(e, block_of) {
        for s in blk.get("solids").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let bodies = bodies_of(s);
            let Some(wire) = wire_of(s, bodies.as_deref()) else { continue };
            let mut i = 0usize;
            while i < wire.segs.len() && out.len() < MAX_POINTS {
                let (Some(sx), Some(sy)) = (wire.segs.get(i), wire.segs.get(i + 1)) else { break };
                let w = apply2(&rm, *sx, *sy);
                let q = apply2(&inv, w.0, w.1);
                out.push(BlockPt { x: w.0, y: w.1, p: [q.0, q.1] });
                i += 2;
            }
        }
    }
    out
}
/// `blockPoint(e, p, blocks)`: where a tied block point is now, or None when the block was redefined and the point is gone.
/// `reader_ready`: the solid reader has loaded (until then nothing can be said and the point is kept).
pub fn block_point<'a>(
    e: &'a Value,
    p: [f64; 2],
    block_of: &dyn Fn(&str) -> Option<&'a Value>,
    bodies_of: &dyn Fn(&Value) -> Option<Vec<Body>>,
    reader_ready: bool,
) -> Option<(f64, f64)> {
    if e.get("type").and_then(Value::as_str) != Some("insert") {
        return None;
    }
    let b = e.get("block").and_then(Value::as_str).and_then(block_of)?;
    let q = apply2(&insert_matrix2(e, b), p[0], p[1]);
    let pts = if reader_ready { block_solid_points(e, block_of, bodies_of) } else { vec![] };
    if !pts.is_empty() && !pts.iter().any(|x| js::hypot(x.x - q.0, x.y - q.1) <= 1e-6 * js::max(1.0, js::max(q.0.abs(), q.1.abs()))) {
        return None;
    }
    Some(q)
}
