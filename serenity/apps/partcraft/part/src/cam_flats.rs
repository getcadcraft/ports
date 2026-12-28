//! cam-flats.js — 0.16 MW.1768: finishing of every flat floor of the part, with nothing to pick (0.17.0): the stand-alone
//! geometry, [`floor_area`] (where the tool centre may go on a floor), [`split_where`], [`good_runs`] and [`outside`]. `opFlats`
//! writes moves through the operation context and is not here.

use crate::cam_offset as o;
use crate::js;
use crate::jv;
use serde_json::Value;

type P2 = [f64; 2];

fn left(v: P2) -> P2 {
    [-v[1], v[0]]
}

/// `outside(p, u, off)`: just outside a floor's outline at parameter u of prim p (outer loops run counter-clockwise, holes
/// clockwise).
pub fn outside(p: &Value, u: f64, off: f64) -> P2 {
    let q = o::point_at(p, u);
    let tg = o::tangent_at(p, u);
    [q[0] + tg[1] * off, q[1] - tg[0] * off]
}

/// One piece of a prim and whether `good` held there.
#[derive(Clone, Debug)]
pub struct Piece {
    pub prim: Value,
    pub good: bool,
}

/// `splitWhere(p, good, ds)`: split prim p where `good(u)` changes.
pub fn split_where(p: &Value, good: &dyn Fn(f64) -> bool, ds: f64) -> Vec<Piece> {
    let l = o::length_of(p);
    let n = js::max(3.0, js::min(2000.0, (l / ds).ceil())) as i64;
    let at = |k: i64| (k as f64 + 0.5) / n as f64;
    let mut cuts: Vec<f64> = Vec::new();
    let mut flags: Vec<bool> = vec![good(at(0))];
    for k in 1..n {
        let g = good(at(k));
        if Some(&g) == flags.last() {
            continue;
        }
        let (mut a, mut b) = (at(k - 1), at(k));
        for _ in 0..24 {
            let m = (a + b) / 2.0;
            if good(m) == g {
                b = m;
            } else {
                a = m;
            }
        }
        cuts.push((a + b) / 2.0);
        flags.push(g);
    }
    if cuts.is_empty() {
        return vec![Piece { prim: p.clone(), good: flags[0] }];
    }
    let mut ends = vec![0.0];
    ends.extend(cuts);
    ends.push(1.0);
    let mut out = Vec::new();
    for i in 0..ends.len() - 1 {
        if (ends[i + 1] - ends[i]) * l > 1e-6 {
            out.push(Piece { prim: o::sub_prim(p, ends[i], ends[i + 1], None, None), good: flags[i] });
        }
    }
    out
}

/// What `floorArea` answers: the floor's height, its outline, where the tool centre may go and the open sides.
#[derive(Clone, Debug)]
pub struct FloorArea {
    pub z: f64,
    pub loops: Vec<Vec<Value>>,
    pub core: Vec<Vec<Value>>,
    pub open: Vec<Value>,
}

/// `floorArea(model, face, d)`: where the tool centre may go on floor `face`, d = tool radius + wall stock. `z` and `loops`
/// are `model.faceLoops(face)`, `tol` the model's tolerance and `height_at` its `heightAt`.
pub fn floor_area(z: f64, loops: &[Vec<Value>], tol: f64, height_at: &dyn Fn(f64, f64) -> f64, d: f64) -> FloorArea {
    let rise = z + js::max(tol * 4.0, 0.005);
    let mut walls: Vec<Value> = Vec::new();
    let mut open: Vec<Value> = Vec::new();
    for lp in loops {
        for p in lp {
            let good = |u: f64| {
                let q = outside(p, u, 0.05);
                height_at(q[0], q[1]) > rise
            };
            for s in split_where(p, &good, 0.5) {
                if s.good {
                    walls.push(s.prim);
                } else {
                    open.push(s.prim);
                }
            }
        }
    }
    if walls.is_empty() {
        return FloorArea { z, loops: loops.to_vec(), core: loops.to_vec(), open };
    }
    let mut raw: Vec<Value> = open.clone();
    let mut corners: Vec<P2> = Vec::new();
    let pt = |v: Option<&Value>| {
        let a = jv::arr(v);
        [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
    };
    for p in &walls {
        let (s, e) = (pt(p.get("s")), pt(p.get("e")));
        if jv::s(p, "k") == "L" {
            let n0 = left(o::tangent_at(p, 0.0));
            raw.push(o::line([s[0] + n0[0] * d, s[1] + n0[1] * d], [e[0] + n0[0] * d, e[1] + n0[1] * d]));
        } else {
            let r = if jv::n(p, "sw") > 0.0 { jv::n(p, "r") - d } else { jv::n(p, "r") + d };
            if r > 1e-9 {
                raw.push(o::arc(pt(p.get("c")), r, jv::n(p, "a0"), jv::n(p, "sw"), None, None));
            }
        }
        for v in [s, e] {
            if !corners.iter().any(|c| js::hypot2(c[0] - v[0], c[1] - v[1]) < 1e-6) {
                corners.push(v);
            }
        }
    }
    for c in &corners {
        raw.push(o::circle(*c, d, false, 0.0));
    }
    let mut kept: Vec<Value> = Vec::new();
    let mut mids: Vec<P2> = Vec::new();
    let wall_loop = vec![walls.clone()];
    for piece in o::split_all(&raw) {
        if o::length_of(&piece) < 1e-6 {
            continue;
        }
        let m = o::point_at(&piece, 0.5);
        if o::dist_to_loops(m, &wall_loop, d - 1e-6) < d - 1e-6 {
            continue;
        }
        if !open.iter().any(|p| o::dist_to_prim(m, p) < 1e-6) && !o::inside(loops, m) {
            continue;
        }
        if mids.iter().any(|q| js::hypot2(q[0] - m[0], q[1] - m[1]) < 1e-5) {
            continue;
        }
        mids.push(m);
        kept.push(piece);
    }
    let core: Vec<Vec<Value>> = o::chain(&kept).into_iter().filter(|l| !l.is_empty() && o::loop_area(l).abs() > 1e-6).collect();
    FloorArea { z, loops: loops.to_vec(), core, open }
}

/// A run of a loop where a point test holds.
#[derive(Clone, Debug)]
pub struct Run {
    pub prims: Vec<Value>,
    pub closed: bool,
}

/// `goodRuns(loop, good, ds)`: the parts of a closed loop where `good(point)` holds.
pub fn good_runs(lp: &[Value], good: &dyn Fn(P2) -> bool, ds: f64) -> Vec<Run> {
    let mut parts: Vec<Piece> = Vec::new();
    for p in lp {
        let g = |u: f64| good(o::point_at(p, u));
        parts.extend(split_where(p, &g, ds));
    }
    if parts.iter().all(|x| x.good) {
        return vec![Run { prims: lp.to_vec(), closed: true }];
    }
    let first = parts.iter().position(|x| !x.good).unwrap_or(0);
    let mut runs = Vec::new();
    let mut cur: Vec<Value> = Vec::new();
    for i in 1..=parts.len() {
        let x = &parts[(first + i) % parts.len()];
        if x.good {
            cur.push(x.prim.clone());
        } else if !cur.is_empty() {
            runs.push(Run { prims: std::mem::take(&mut cur), closed: false });
        }
    }
    runs
}
