//! asm-face-middle.js (0.17.0) — 0.16 MW.1592: the middle of a flat face (the centroid of its outline, holes counted), for a joint end
//! with Center the faces. Worked out each time the assembly is solved, so it follows an edited face.
//!   face_islands(build, end, frame) → [{ c, area }]   the connected pieces of the face in the part's coordinates
//!   face_middle(build, end, frame)  → Some([x,y,z])   one piece; of several, the one nearest the end's point `at`, else the largest

use crate::asm_origin::brep_ref_name;
use crate::js;
use crate::jv;
use crate::vec::{Frame, V3, cross, dot, len, sub};
use serde_json::Value;
use std::collections::HashMap;

const PLANE_TOL: f64 = 1e-3;

/// One connected piece of a face: its middle and area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Island {
    pub c: V3,
    pub area: f64,
}

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}

fn exact_islands(build: &Value, end: &Value, frame: &Frame) -> Vec<Island> {
    let plane = end.get("plane").unwrap_or(&Value::Null);
    if jv::arr(build.get("faces")).is_empty() || !jv::is_str(plane.get("kind"), "face") {
        return vec![];
    }
    let name = brep_ref_name(plane);
    jv::arr(build.get("faces"))
        .iter()
        .filter(|f| {
            jv::is_str(f.get("type"), "plane")
                && name.as_ref().is_some_and(|n| jv::is_str(f.get("name"), n))
                && jv::n(f, "area") > 0.0
                && jv::truthy(f.get("at"))
                && dot(sub(p3(f.get("at")), frame.o), frame.n).abs() < PLANE_TOL
        })
        .map(|f| Island { c: p3(f.get("at")), area: jv::n(f, "area") })
        .collect()
}

fn mesh_islands(build: &Value, frame: &Frame) -> Vec<Island> {
    let mesh = build.get("mesh");
    let (Some(p), Some(i)) = (
        mesh.and_then(|m| m.get("positions")).filter(|x| jv::truthy(Some(x))),
        mesh.and_then(|m| m.get("indices")).filter(|x| jv::truthy(Some(x))),
    ) else {
        return vec![];
    };
    let (pos, idx) = (jv::arr(Some(p)), jv::arr(Some(i)));
    let num = |a: &[Value], k: usize| jv::as_num(a.get(k)).unwrap_or(f64::NAN);
    let at = |v: f64| -> V3 {
        let b = (v * 3.0) as usize;
        [num(pos, b), num(pos, b + 1), num(pos, b + 2)]
    };
    // the keys of the corners, as the JS joins them: Math.round(v * 1e4) per coordinate
    let key_of = |q: V3| {
        format!("{},{},{}", js::num_str(js::round(q[0] * 1e4)), js::num_str(js::round(q[1] * 1e4)), js::num_str(js::round(q[2] * 1e4)))
    };
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut parent: Vec<usize> = Vec::new();
    fn root(parent: &mut [usize], k: usize) -> usize {
        let mut r = k;
        while parent[r] != r {
            r = parent[r];
        }
        let mut k = k;
        while parent[k] != r {
            let n = parent[k];
            parent[k] = r;
            k = n;
        }
        r
    }
    struct Tri {
        key: usize,
        a: f64,
        c: V3,
    }
    let mut tris: Vec<Tri> = Vec::new();
    let mut k = 0;
    while k + 2 < idx.len() {
        let p3s = [at(num(idx, k)), at(num(idx, k + 1)), at(num(idx, k + 2))];
        k += 3;
        if p3s.iter().any(|q| dot(sub(*q, frame.o), frame.n).abs() > PLANE_TOL) {
            continue;
        }
        let n = cross(sub(p3s[1], p3s[0]), sub(p3s[2], p3s[0]));
        let a = len(n) / 2.0;
        if !(a > 1e-12) || dot(n, frame.n).abs() / (2.0 * a) < 0.9999 {
            continue;
        }
        let mut keys = [0usize; 3];
        for (m, q) in p3s.iter().enumerate() {
            let kk = key_of(*q);
            let id = *ids.entry(kk).or_insert_with(|| {
                parent.push(parent.len());
                parent.len() - 1
            });
            keys[m] = id;
        }
        let (r1, r0) = (root(&mut parent, keys[1]), root(&mut parent, keys[0]));
        parent[r1] = r0;
        let (r2, r0b) = (root(&mut parent, keys[2]), root(&mut parent, keys[0]));
        parent[r2] = r0b;
        // about the frame: exact far from the origin
        let c = [0, 1, 2].map(|m| (p3s[0][m] + p3s[1][m] + p3s[2][m]) / 3.0 - frame.o[m]);
        tris.push(Tri { key: keys[0], a, c });
    }
    let mut order: Vec<usize> = Vec::new();
    let mut sums: HashMap<usize, (f64, V3)> = HashMap::new();
    for tri in &tris {
        let r = root(&mut parent, tri.key);
        if !sums.contains_key(&r) {
            order.push(r);
        }
        let s = sums.entry(r).or_insert((0.0, [0.0; 3]));
        s.0 += tri.a;
        for m in 0..3 {
            s.1[m] += tri.c[m] * tri.a;
        }
    }
    order.iter().filter_map(|r| sums.get(r)).map(|s| Island { area: s.0, c: [0, 1, 2].map(|m| frame.o[m] + s.1[m] / s.0) }).collect()
}

/// `faceIslands(build, end, frame)`.
pub fn face_islands(build: Option<&Value>, end: &Value, frame: &Frame) -> Vec<Island> {
    let Some(b) = build.filter(|b| jv::truthy(Some(b))) else { return vec![] };
    let exact = if jv::truthy(b.get("exact")) { exact_islands(b, end, frame) } else { vec![] };
    if exact.is_empty() { mesh_islands(b, frame) } else { exact }
}

/// `faceMiddle(build, end, frame)`.
pub fn face_middle(build: Option<&Value>, end: &Value, frame: &Frame) -> Option<V3> {
    let list = face_islands(build, end, frame);
    let at = end.get("at").filter(|a| jv::truthy(Some(a))).map(|a| p3(Some(a)));
    let far = |x: &Island| match at {
        Some(a) => len(sub(x.c, a)),
        None => -x.area,
    };
    let mut best = list.first()?;
    for x in list.iter().skip(1) {
        if far(x) < far(best) {
            best = x;
        }
    }
    Some(best.c)
}
