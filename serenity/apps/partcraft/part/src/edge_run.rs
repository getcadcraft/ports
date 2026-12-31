//! edge-run.js: the pieces one picked edge carries on into, for Fillet and Chamfer (MW.817; both kernels). A build is a named build:
//! flat faces and edges (a straight `line` or a piece of a `circle` with its circle).

use crate::vec::{self as v, V3};
use serde_json::Value;

/// A face of a named build (only what the run needs: its name and, for a plane, a point and the normal).
#[derive(Clone, Debug, PartialEq)]
pub struct RunFace {
    pub name: String,
    pub plane: Option<(V3, V3)>,
}
/// An edge of a named build.
#[derive(Clone, Debug, PartialEq)]
pub struct RunEdge {
    pub a: V3,
    pub b: V3,
    pub is_line: bool,
    pub is_circle: bool,
    pub faces: [String; 2],
    pub key: String,
    /// The circle: its normal and centre.
    pub circ: Option<(V3, V3)>,
    pub at: V3,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunBuild {
    pub faces: Vec<RunFace>,
    pub edges: Vec<RunEdge>,
}

fn v3(x: Option<&Value>) -> Option<V3> {
    let a = x?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}
impl RunBuild {
    /// A build from its JSON: `{ faces: [{ name, type, n, o }], edges: [{ a, b, type, faces, key, circ: { n, c }, at }] }`.
    pub fn from_json(j: &Value) -> RunBuild {
        let faces = j
            .get("faces")
            .and_then(Value::as_array)
            .map(|fs| {
                fs.iter()
                    .map(|f| RunFace {
                        name: f.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                        plane: if f.get("type").and_then(Value::as_str) == Some("plane") {
                            v3(f.get("o")).zip(v3(f.get("n")))
                        } else {
                            None
                        },
                    })
                    .collect()
            })
            .unwrap_or_default();
        let edges = j
            .get("edges")
            .and_then(Value::as_array)
            .map(|es| {
                es.iter()
                    .map(|e| {
                        let ty = e.get("type").and_then(Value::as_str).unwrap_or("");
                        let name = |i: usize| e.get("faces").and_then(|f| f.get(i)).and_then(Value::as_str).unwrap_or("").to_string();
                        RunEdge {
                            a: v3(e.get("a")).unwrap_or([0.0; 3]),
                            b: v3(e.get("b")).unwrap_or([0.0; 3]),
                            is_line: ty == "line",
                            is_circle: ty == "circle",
                            faces: [name(0), name(1)],
                            key: e.get("key").and_then(Value::as_str).unwrap_or("").to_string(),
                            circ: e.get("circ").and_then(|c| v3(c.get("c")).zip(v3(c.get("n"))).map(|(c, n)| (n, c))),
                            at: v3(e.get("at")).unwrap_or([0.0; 3]),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        RunBuild { faces, edges }
    }
}

fn plane<'a>(b: &'a RunBuild, name: &str) -> Option<&'a (V3, V3)> {
    b.faces.iter().find(|f| f.name == name).and_then(|f| f.plane.as_ref())
}
fn same(a: V3, b: V3) -> bool {
    v::len(v::sub(a, b)) <= 1e-4 * 1.0f64.max(v::len(a))
}
/// Are two faces the same side: one name, or two flat faces in one plane facing the same way.
fn same_side(b: &RunBuild, x: &str, y: &str) -> bool {
    if x == y {
        return true;
    }
    match (plane(b, x), plane(b, y)) {
        (Some((po, pn)), Some((qo, qn))) => {
            v::dot(*pn, *qn) > 1.0 - 1e-7 && v::dot(v::sub(*qo, *po), *pn).abs() <= 1e-4 * 1.0f64.max(v::len(*po))
        }
        _ => false,
    }
}
fn closed(e: &RunEdge) -> bool {
    same(e.a, e.b)
}
fn usable(e: &RunEdge) -> bool {
    (e.is_line || (e.is_circle && e.circ.is_some())) && !closed(e)
}
/// The unit direction leading from the end `p` into the piece.
fn into(e: &RunEdge, p: V3) -> V3 {
    let other = if same(e.a, p) { e.b } else { e.a };
    if e.is_line {
        return v::norm(v::sub(other, p));
    }
    let (n, c) = e.circ.unwrap_or(([0.0; 3], [0.0; 3]));
    let t = v::norm(v::cross(n, v::sub(p, c)));
    if v::dot(v::sub(e.at, p), t) < 0.0 { v::mul(t, -1.0) } else { t }
}
/// How `q` carries on from `p`: `None` (not at all) or `Some(swapped)`.
fn follows(b: &RunBuild, p: &RunEdge, q: &RunEdge) -> Option<bool> {
    let (fa, fb) = (p.faces[0].as_str(), p.faces[1].as_str());
    let (fc, fd) = (q.faces[0].as_str(), q.faces[1].as_str());
    let pair = |test: &dyn Fn(&str, &str) -> bool| {
        if test(fa, fc) && test(fb, fd) {
            Some(false)
        } else if test(fa, fd) && test(fb, fc) {
            Some(true)
        } else {
            None
        }
    };
    if p.is_line && q.is_line {
        let dir = v::norm(v::sub(p.b, p.a));
        let tol = 1e-4 * 1.0f64.max(v::len(p.a));
        let off = |x: V3| {
            let w = v::sub(x, p.a);
            v::len(v::sub(w, v::mul(dir, v::dot(w, dir))))
        };
        if off(q.a) <= tol && off(q.b) <= tol {
            if p.key == q.key {
                return Some(false);
            }
            let touch = [p.a, p.b].iter().any(|x| [q.a, q.b].iter().any(|y| same(*x, *y)));
            return if touch { pair(&|x, y| same_side(b, x, y)) } else { None };
        }
        return None;
    }
    for x in [p.a, p.b] {
        if ![q.a, q.b].iter().any(|y| same(x, *y)) {
            continue;
        }
        if v::dot(into(p, x), into(q, x)) > -0.9995 {
            continue;
        }
        // the flat face both lie on says which side is which
        for (i, m) in p.faces.iter().enumerate() {
            for (j, n) in q.faces.iter().enumerate() {
                if plane(b, m).is_some() && plane(b, n).is_some() && same_side(b, m, n) {
                    return Some(i != j);
                }
            }
        }
    }
    None
}

/// `runsOn(build, ei)`: does the edge carry on tangentially at both of its ends (the mesh kernel builds an arc only then).
pub fn runs_on(b: &RunBuild, ei: usize) -> bool {
    let Some(e) = b.edges.get(ei).filter(|e| usable(e)) else { return false };
    [e.a, e.b].iter().all(|x| {
        b.edges.iter().enumerate().any(|(i, q)| {
            i != ei
                && usable(q)
                && [q.a, q.b].iter().any(|y| same(*x, *y))
                && follows(b, e, q).is_some()
                && v::dot(into(e, *x), into(q, *x)) < -0.9995
        })
    })
}

/// `edgeRun(build, ei, can)`: the picked edge first, then every piece it carries on into, with `swapped` (the piece's second face is
/// the side the picked edge's first face is). `can(i)` says which pieces the caller can take.
pub fn edge_run(b: &RunBuild, ei: usize, can: &dyn Fn(usize) -> bool) -> Vec<(usize, bool)> {
    let mut out = vec![(ei, false)];
    if !b.edges.get(ei).is_some_and(usable) {
        return out;
    }
    let mut seen = vec![false; b.edges.len()];
    if let Some(s) = seen.get_mut(ei) {
        *s = true;
    }
    let mut k = 0;
    while let Some(&(pi, pswap)) = out.get(k) {
        if let Some(p) = b.edges.get(pi) {
            for (i, q) in b.edges.iter().enumerate() {
                if seen.get(i).copied().unwrap_or(true) || !usable(q) || q.faces[0] == q.faces[1] {
                    continue;
                }
                let Some(sw) = follows(b, p, q) else { continue };
                if !can(i) {
                    continue;
                }
                if let Some(s) = seen.get_mut(i) {
                    *s = true;
                }
                out.push((i, pswap != sw));
            }
        }
        k += 1;
    }
    out
}
