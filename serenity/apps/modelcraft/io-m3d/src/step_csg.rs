//! io/step/csg.js (0.17.0): the solids a STEP file gives as a tree of primitives and Boolean operations (csg_solid, boolean_result,
//! block, right_circular_cylinder, right_circular_cone, sphere, torus). Untrusted input: depth, node count and every reference are
//! checked, a loop is refused.

use std::collections::HashSet;

use crate::step_geom::{self as g, Frame, P3, len, norm};
use crate::step_part21::{StepIndex, V};
use crate::step_rec::{Ent, Records, num};

pub const MAX_DEPTH: usize = 200;
pub const MAX_NODES: usize = 5000;

/// One node of a tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Op {
        op: &'static str,
        a: Box<Node>,
        b: Box<Node>,
    },
    /// `shape` (block, cylinder, cone, sphere, torus), its `sizes` (name, mm) in the JavaScript's order, `place` (4 x 4, row major).
    Shape {
        shape: &'static str,
        sizes: Vec<(&'static str, f64)>,
        place: [[f64; 4]; 4],
        name: Option<String>,
    },
    Unread(String),
}

/// One tree: `{ name, unitMm, root, refused?, vars? }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub name: Option<String>,
    pub unit_mm: f64,
    pub root: Option<Node>,
    /// a code (step.err.csg_deep, csg_big, csg_loop, csg_bad, csg_cone) when the tree cannot be read
    pub refused: Option<String>,
    pub vars: Vec<(String, String)>,
}

struct Refuse(String, Vec<(String, String)>);
type R<T> = Result<T, Refuse>;

fn refuse<T>(code: &str, vars: &[(&str, String)]) -> R<T> {
    Err(Refuse(code.to_string(), vars.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()))
}

fn name_of(e: &Ent) -> Option<String> {
    match e.p(0) {
        V::Str(s) if !cc_m3d::js::trim(s).is_empty() => Some(cc_m3d::js::slice16(cc_m3d::js::trim(s), 120)),
        _ => None,
    }
}

fn prim_name(t: &str) -> bool {
    matches!(t, "BLOCK" | "RIGHT_CIRCULAR_CYLINDER" | "RIGHT_CIRCULAR_CONE" | "SPHERE" | "TORUS")
}

fn matrix(f: &Frame) -> [[f64; 4]; 4] {
    [[f.x[0], f.y[0], f.z[0], f.o[0]], [f.x[1], f.y[1], f.z[1], f.o[1]], [f.x[2], f.y[2], f.z[2], f.o[2]], [0.0, 0.0, 0.0, 1.0]]
}

struct Ctx<'a> {
    r: &'a Records<'a>,
    unit_mm: f64,
    angle: f64,
    nodes: usize,
}

impl Ctx<'_> {
    fn point(&self, id: Option<i64>) -> Option<P3> {
        let e = self.r.get(id)?;
        if !e.is("CARTESIAN_POINT") {
            return None;
        }
        let c = e.p(1).as_list()?;
        if c.len() < 2 || !c.iter().all(|x| x.fin().is_some()) {
            return None;
        }
        let f = |i: usize| c.get(i).and_then(V::fin);
        Some([f(0)? * self.unit_mm, f(1)? * self.unit_mm, f(2).unwrap_or(0.0) * self.unit_mm])
    }
    fn dir(&self, id: Option<i64>) -> Option<P3> {
        let e = self.r.get(id)?;
        if !e.is("DIRECTION") {
            return None;
        }
        let c = e.p(1).as_list()?;
        if c.len() < 2 || !c.iter().all(|x| x.fin().is_some()) {
            return None;
        }
        let f = |i: usize| c.get(i).and_then(V::fin);
        let d = [f(0)?, f(1)?, f(2).unwrap_or(0.0)];
        if len(d) > 0.0 { Some(norm(d)) } else { None }
    }
    /// The frame of an axis2_placement_3d (3D) or an axis1_placement (z = its axis; x any square direction).
    fn frame_of(&self, id: Option<i64>, one: bool) -> Option<Frame> {
        let e = self.r.get(id)?;
        if !(if one { e.is("AXIS1_PLACEMENT") } else { e.is("AXIS2_PLACEMENT_3D") }) {
            return None;
        }
        let o = self.point(e.p(1).as_ref())?;
        let a = if e.p(2).truthy() { self.dir(e.p(2).as_ref()) } else { None };
        if e.p(2).truthy() && a.is_none() {
            return None;
        }
        if one {
            return Some(g::frame(o, a, None));
        }
        let r = if e.p(3).truthy() { self.dir(e.p(3).as_ref()) } else { None };
        if e.p(3).truthy() && r.is_none() {
            return None;
        }
        Some(g::frame(o, a, r))
    }
    fn len1(&self, x: &V) -> f64 {
        let v = num(x);
        if v.is_finite() { v * self.unit_mm } else { f64::NAN }
    }

    fn primitive(&self, e: &Ent) -> R<Node> {
        let pos = |v: f64| if v.is_finite() && v > 0.0 { Some(v) } else { None };
        let bad = || refuse::<Node>("step.err.csg_bad", &[("type", e.ty().to_string())]);
        let nm = name_of(e);
        match e.ty() {
            "BLOCK" => {
                let f = self.frame_of(e.p(1).as_ref(), false);
                let (x, y, z) = (pos(self.len1(e.p(2))), pos(self.len1(e.p(3))), pos(self.len1(e.p(4))));
                match (f, x, y, z) {
                    (Some(f), Some(x), Some(y), Some(z)) => {
                        Ok(Node::Shape { shape: "block", sizes: vec![("x", x), ("y", y), ("z", z)], place: matrix(&f), name: nm })
                    }
                    _ => bad(),
                }
            }
            "RIGHT_CIRCULAR_CYLINDER" => {
                let f = self.frame_of(e.p(1).as_ref(), true);
                let (height, radius) = (pos(self.len1(e.p(2))), pos(self.len1(e.p(3))));
                match (f, height, radius) {
                    (Some(f), Some(h), Some(r)) => {
                        Ok(Node::Shape { shape: "cylinder", sizes: vec![("radius", r), ("height", h)], place: matrix(&f), name: nm })
                    }
                    _ => bad(),
                }
            }
            "RIGHT_CIRCULAR_CONE" => {
                let f = self.frame_of(e.p(1).as_ref(), true);
                let height = pos(self.len1(e.p(2)));
                let radius = self.len1(e.p(3));
                let a = num(e.p(4)) * self.angle;
                let (Some(f), Some(height)) = (f, height) else { return bad() };
                if !radius.is_finite() || radius < 0.0 || !a.is_finite() {
                    return bad();
                }
                if a.abs() >= std::f64::consts::PI / 2.0 - 1e-9 {
                    return refuse("step.err.csg_cone", &[("why", "angle".into())]);
                }
                use cc_m3d::jsmath::JsMath;
                let radius2 = radius - height * a.jtan();
                if radius2 < -1e-12 * cc_m3d::js::max(1.0, radius) {
                    return refuse("step.err.csg_cone", &[("why", "past_apex".into())]);
                }
                let r2 = cc_m3d::js::max(0.0, radius2);
                if !(radius > 0.0 || r2 > 0.0) {
                    return refuse("step.err.csg_cone", &[("why", "flat".into())]);
                }
                Ok(Node::Shape {
                    shape: "cone",
                    sizes: vec![("radius", radius), ("radius2", r2), ("height", height)],
                    place: matrix(&f),
                    name: nm,
                })
            }
            "SPHERE" => {
                let radius = pos(self.len1(e.p(1)));
                let c = self.point(e.p(2).as_ref());
                match (radius, c) {
                    (Some(r), Some(c)) => {
                        let f = Frame { o: c, x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] };
                        Ok(Node::Shape { shape: "sphere", sizes: vec![("radius", r)], place: matrix(&f), name: nm })
                    }
                    _ => bad(),
                }
            }
            _ => {
                let f = self.frame_of(e.p(1).as_ref(), true);
                let (major, minor) = (pos(self.len1(e.p(2))), pos(self.len1(e.p(3))));
                match (f, major, minor) {
                    (Some(f), Some(major), Some(minor)) if major > minor => {
                        Ok(Node::Shape { shape: "torus", sizes: vec![("major", major), ("minor", minor)], place: matrix(&f), name: nm })
                    }
                    _ => bad(),
                }
            }
        }
    }

    fn node(&mut self, id: Option<i64>, path: &mut HashSet<i64>, depth: usize) -> R<Node> {
        if depth > MAX_DEPTH {
            return refuse("step.err.csg_deep", &[("max", MAX_DEPTH.to_string())]);
        }
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return refuse("step.err.csg_big", &[("max", MAX_NODES.to_string())]);
        }
        let Some(id) = id else { return refuse("step.err.csg_bad", &[("type", "?".into())]) };
        if path.contains(&id) {
            return refuse("step.err.csg_loop", &[]);
        }
        let Some(e) = self.r.get(Some(id)) else { return refuse("step.err.csg_bad", &[("type", "?".into())]) };
        let t = if !e.ty().is_empty() { e.ty().to_string() } else { e.part_types().first().map_or("?".to_string(), |s| s.to_string()) };
        if prim_name(e.ty()) {
            return self.primitive(&e);
        }
        if e.is("BOOLEAN_RESULT") {
            let op = match e.p(1).enum_name() {
                Some("UNION") => Some("union"),
                Some("INTERSECTION") => Some("intersection"),
                Some("DIFFERENCE") => Some("difference"),
                _ => None,
            };
            let Some(op) = op else { return refuse("step.err.csg_bad", &[("type", e.ty().to_string())]) };
            path.insert(id);
            let a = self.node(e.p(2).as_ref(), path, depth + 1)?;
            let b = self.node(e.p(3).as_ref(), path, depth + 1)?;
            path.remove(&id);
            return Ok(Node::Op { op, a: Box::new(a), b: Box::new(b) });
        }
        if e.is("CSG_SOLID") {
            path.insert(id);
            let r = self.node(e.p(1).as_ref(), path, depth + 1)?;
            path.remove(&id);
            return Ok(r);
        }
        Ok(Node::Unread(t))
    }
}

/// `readTrees(R, ix, { unitMm, angle })`.
pub fn read_trees(r: &Records, ix: &StepIndex, unit_mm: f64, angle: f64) -> Vec<Tree> {
    let roots: Vec<i64> = (0..ix.count).filter(|&i| ix.type_name(i) == "CSG_SOLID").map(|i| i64::from(ix.ids[i])).collect();
    if roots.is_empty() {
        return Vec::new();
    }
    let mut cx = Ctx { r, unit_mm, angle, nodes: 0 };
    let mut out: Vec<(i64, Tree)> = Vec::new();
    for &id in &roots {
        let Some(e) = r.get(Some(id)) else { continue };
        cx.nodes = 0;
        let mut t = Tree { name: name_of(&e), unit_mm, root: None, refused: None, vars: Vec::new() };
        match cx.node(Some(id), &mut HashSet::new(), 0) {
            Ok(n) => t.root = Some(n),
            Err(Refuse(code, vars)) => {
                t.refused = Some(code);
                t.vars = vars;
            }
        }
        out.push((id, t));
    }
    // a csg_solid another one is built on is part of that one, not a tree of its own
    let mut inner: HashSet<i64> = HashSet::new();
    for &id in &roots {
        let e = r.get(Some(id));
        let rr = e.as_ref().and_then(|e| e.p(1).as_ref());
        if let Some(rr) = rr {
            if r.get(Some(rr)).is_some_and(|x| x.is("CSG_SOLID")) {
                inner.insert(rr);
            }
        }
    }
    let mut refd: HashSet<i64> = HashSet::new();
    for i in 0..ix.count {
        if ix.type_name(i) == "BOOLEAN_RESULT" {
            if let Some(e) = r.get(Some(i64::from(ix.ids[i]))) {
                for x in e.params() {
                    if let Some(rr) = x.as_ref() {
                        if r.get(Some(rr)).is_some_and(|x| x.is("CSG_SOLID")) {
                            refd.insert(rr);
                        }
                    }
                }
            }
        }
    }
    out.into_iter().filter(|(id, _)| !inner.contains(id) && !refd.contains(id)).map(|(_, t)| t).collect()
}
