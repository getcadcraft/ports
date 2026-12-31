//! drawing-tangent.js (0.14 MW.161, 0.17.0): tangent edges in drawing views, where a round runs smoothly into the face beside it. A
//! drawing says whether they are drawn: `drawing.tangent` ('thin' | 'on'; absent = not drawn) and, for one view,
//! `layout[viewId].tangent` ('off' | 'thin' | 'on'; absent = as the drawing). They never join a view's visible or hidden lines: a view
//! carries them apart (`view.tangent`), so a drawing that does not ask for them is composed exactly as before.
//!
//! A 3D segment is `[x1, y1, z1, x2, y2, z2]` with the id of its body when the edges are worked out body by body (MW.1272): [`Seg3`].

use crate::drawing::{DMesh, Edge};
use crate::{js, jv};
use serde_json::Value;
use std::collections::HashMap;

pub const TANGENT_MODES: [&str; 3] = ["off", "thin", "on"];
/// The phantom line: one long dash, two short ones (mm on paper).
pub const PHANTOM: [f64; 6] = [8.0, 1.5, 1.5, 1.5, 1.5, 1.5];
pub const TANGENT_WIDTH: f64 = 0.18;

fn view_of<'a>(d: Option<&'a Value>, id: &str) -> Option<&'a Value> {
    d.and_then(|d| d.get("layout")).and_then(|l| l.get(id))
}
fn truthy_val(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| jv::truthy(Some(v)))
}

/// `tangentMode(d, id, body)`: how view `id` of drawing `d` draws tangent edges; of body (assembly: part) `body` when the view says so.
pub fn tangent_mode(d: Option<&Value>, id: &str, body: Option<&str>) -> Value {
    let own = body.and_then(|b| view_of(d, id).and_then(|v| v.get("perBody")).and_then(|p| p.get(b)).and_then(|e| e.get("tangent")));
    truthy_val(own)
        .or_else(|| truthy_val(view_of(d, id).and_then(|v| v.get("tangent"))))
        .or_else(|| truthy_val(d.and_then(|d| d.get("tangent"))))
        .cloned()
        .unwrap_or_else(|| Value::String("off".into()))
}

/// `asksPerBody(d)`: does any view say something for a body of its own? Only then are the edges worked out body by body.
pub fn asks_per_body(d: Option<&Value>) -> bool {
    d.and_then(|d| d.get("layout")).and_then(Value::as_object).is_some_and(|l| {
        l.values().any(|v| v.get("perBody").is_some_and(|p| jv::truthy(Some(p)) && p.as_object().is_some_and(|o| !o.is_empty())))
    })
}

fn on(v: Option<&Value>) -> bool {
    jv::truthy(v) && !jv::is_str(v, "off")
}
/// `asksTangent(d)`: does drawing `d` ask for tangent edges anywhere (its sheet setting or one view's)? Only then are they worked out.
pub fn asks_tangent(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    on(d.get("tangent"))
        || d.get("layout").and_then(Value::as_object).is_some_and(|l| {
            l.values().any(|v| {
                on(v.get("tangent"))
                    || v.get("perBody").and_then(Value::as_object).is_some_and(|p| p.values().any(|e| on(e.get("tangent"))))
            })
        })
}

/// `hiddenEdgesOn(d, id, body)`: are view `id`'s hidden (dashed) edges drawn? `layout[id].hiddenEdges` ('on'|'off') over
/// `drawing.hiddenEdges` ('off'); absent = drawn.
pub fn hidden_edges_on(d: Option<&Value>, id: &str, body: Option<&str>) -> bool {
    let own = body.and_then(|b| view_of(d, id).and_then(|v| v.get("perBody")).and_then(|p| p.get(b)).and_then(|e| e.get("hiddenEdges")));
    let mode = truthy_val(own)
        .or_else(|| truthy_val(view_of(d, id).and_then(|v| v.get("hiddenEdges"))))
        .or_else(|| truthy_val(d.and_then(|d| d.get("hiddenEdges"))));
    mode.and_then(Value::as_str) != Some("off")
}

/// A 3D segment with the id of its body (none: unchanged).
#[derive(Clone, Debug, PartialEq)]
pub struct Seg3 {
    pub p: [f64; 6],
    pub body: Option<Value>,
}

/// `tagBody(s, body)`: a segment with the id of its body (none: unchanged).
pub fn tag_body(mut s: Seg3, body: Option<Value>) -> Seg3 {
    if let Some(b) = body.filter(|b| !b.is_null()) {
        s.body = Some(b);
    }
    s
}

struct Face {
    n: [f64; 3],
    c: [f64; 3],
    a: f64,
    flat: bool,
}

/// `tangentSegments(mesh, info, owner)`: the tangent edges of a mesh as 3D segments: edges between two different faces of the part
/// (`tri_face`, one id per triangle, negative = none) whose triangles meet at less than the sharp limit (`edges` =
/// `meshEdges(mesh)`). Two flat faces are never tangent to each other, so a flat face split by two features, and the facets of an
/// imported mesh, give none. A mesh with no faces (`tri_face` None) gives none. `owner` (MW.1272): triangle to body id.
pub fn tangent_segments(
    mesh: &DMesh,
    tri_face: Option<&[i32]>,
    edges: &[Edge],
    owner: Option<&dyn Fn(usize) -> Option<Value>>,
) -> Vec<Seg3> {
    let Some(f_of) = tri_face else { return Vec::new() };
    let (p, idx) = (&mesh.positions, &mesh.indices);
    let nt = idx.len() / 3;
    let pos = |i: usize| p.get(i).copied().unwrap_or(f64::NAN);
    let vert = |t: usize, k: usize| idx.get(t * 3 + k).map_or(0usize, |i| usize::try_from(*i).unwrap_or(0)) * 3;
    let face_id = |t: usize| f_of.get(t).copied().filter(|f| *f >= 0);
    let mut faces: HashMap<i32, Face> = HashMap::new();
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut i = 0;
    while i + 2 < p.len() {
        for k in 0..3 {
            lo[k] = js::min(lo[k], pos(i + k));
            hi[k] = js::max(hi[k], pos(i + k));
        }
        i += 3;
    }
    let tol = 1e-5 * js::max(1e-9, js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]));
    for t in 0..nt {
        let Some(fid) = face_id(t) else { continue };
        let (a, b, c) = (vert(t, 0), vert(t, 1), vert(t, 2));
        let (ux, uy, uz) = (pos(b) - pos(a), pos(b + 1) - pos(a + 1), pos(b + 2) - pos(a + 2));
        let (vx, vy, vz) = (pos(c) - pos(a), pos(c + 1) - pos(a + 1), pos(c + 2) - pos(a + 2));
        let n = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
        let area = js::hypot3(n[0], n[1], n[2]);
        let f = faces.entry(fid).or_insert(Face { n: [0.0; 3], c: [0.0; 3], a: 0.0, flat: true });
        f.a += area;
        for k in 0..3 {
            f.n[k] += n[k];
            f.c[k] += area * (pos(a + k) + pos(b + k) + pos(c + k)) / 3.0;
        }
    }
    for f in faces.values_mut() {
        let l = js::hypot3(f.n[0], f.n[1], f.n[2]);
        // a face that closes on itself (a whole cylinder) sums to no direction: not flat
        if !(l > 0.5 * f.a) {
            f.flat = false;
            continue;
        }
        f.n = f.n.map(|v| v / l);
        f.c = f.c.map(|v| v / f.a);
    }
    for t in 0..nt {
        let Some(f) = face_id(t).and_then(|id| faces.get_mut(&id)) else { continue };
        if !f.flat {
            continue;
        }
        for k in 0..3 {
            let q = vert(t, k);
            if js::abs((pos(q) - f.c[0]) * f.n[0] + (pos(q + 1) - f.c[1]) * f.n[1] + (pos(q + 2) - f.c[2]) * f.n[2]) > tol {
                f.flat = false;
                break;
            }
        }
    }
    let mut out = Vec::new();
    for e in edges {
        let Some(t2) = e.t2.filter(|_| !e.sharp) else { continue };
        let (Some(a), Some(b)) = (face_id(e.t1), face_id(t2)) else { continue };
        if a == b || (faces.get(&a).is_some_and(|f| f.flat) && faces.get(&b).is_some_and(|f| f.flat)) {
            continue;
        }
        let seg =
            Seg3 { p: [pos(e.a * 3), pos(e.a * 3 + 1), pos(e.a * 3 + 2), pos(e.b * 3), pos(e.b * 3 + 1), pos(e.b * 3 + 2)], body: None };
        out.push(tag_body(seg, owner.and_then(|o| o(e.t1))));
    }
    out
}

/// `clipSegments(segs, { n, d })`: 3D segments cut to the half-space `n . p <= d`.
pub fn clip_segments(segs: &[Seg3], n: [f64; 3], d: f64) -> Vec<Seg3> {
    let mut out = Vec::new();
    for s in segs {
        let q = &s.p;
        let a = n[0] * q[0] + n[1] * q[1] + n[2] * q[2] - d;
        let b = n[0] * q[3] + n[1] * q[4] + n[2] * q[5] - d;
        if a <= 0.0 && b <= 0.0 {
            out.push(s.clone());
            continue;
        }
        if a > 0.0 && b > 0.0 {
            continue;
        }
        let k = a / (a - b);
        let m = [0, 1, 2].map(|i| q[i] + (q[i + 3] - q[i]) * k);
        let p = if a <= 0.0 { [q[0], q[1], q[2], m[0], m[1], m[2]] } else { [m[0], m[1], m[2], q[3], q[4], q[5]] };
        out.push(tag_body(Seg3 { p, body: None }, s.body.clone()));
    }
    out
}

/// `chainSegments(segs, tol)`: 2D segments `[x1, y1, x2, y2]` put in running order, end to start, so a dash pattern runs on along a curve
/// instead of starting again at every short piece. The same segments, some turned round.
pub fn chain_segments(segs: &[[f64; 4]], tol: f64) -> Vec<[f64; 4]> {
    let key = |x: f64, y: f64| format!("{},{}", js::num_str(js::round(x / tol)), js::num_str(js::round(y / tol)));
    let mut at: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        for k in [key(s[0], s[1]), key(s[2], s[3])] {
            at.entry(k).or_default().push(i);
        }
    }
    let mut used = vec![false; segs.len()];
    let mut out: Vec<[f64; 4]> = Vec::new();
    let mut walk = |start: usize, from: String, used: &mut Vec<bool>| {
        let (mut k, mut i) = (from, Some(start));
        while let Some(ix) = i {
            if let Some(u) = used.get_mut(ix) {
                *u = true;
            }
            let Some(s) = segs.get(ix) else { break };
            let forward = key(s[0], s[1]) == k;
            let mut q = if forward { [s[0], s[1], s[2], s[3]] } else { [s[2], s[3], s[0], s[1]] };
            if let Some(last) = out.last()
                && key(last[2], last[3]) == k
            {
                q[0] = last[2];
                q[1] = last[3];
            }
            out.push(q);
            k = if forward { key(s[2], s[3]) } else { key(s[0], s[1]) };
            i = at.get(&k).and_then(|l| l.iter().copied().find(|j| !used.get(*j).copied().unwrap_or(true)));
        }
    };
    for (i, s) in segs.iter().enumerate() {
        for k in [key(s[0], s[1]), key(s[2], s[3])] {
            if !used.get(i).copied().unwrap_or(true) && at.get(&k).is_some_and(|l| l.len() == 1) {
                walk(i, k, &mut used);
            }
        }
    }
    for (i, s) in segs.iter().enumerate() {
        if !used.get(i).copied().unwrap_or(true) {
            walk(i, key(s[0], s[1]), &mut used);
        }
    }
    out
}

/// `polylines(segs)`: chained segments (`chainSegments`) as polylines.
pub fn polylines(segs: &[[f64; 4]]) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    for s in segs {
        let joins = out.last().and_then(|c| c.last()).is_some_and(|e| e[0] == s[0] && e[1] == s[1]);
        if joins && let Some(c) = out.last_mut() {
            c.push([s[2], s[3]]);
        } else {
            out.push(vec![[s[0], s[1]], [s[2], s[3]]]);
        }
    }
    out
}
