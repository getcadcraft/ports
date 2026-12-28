//! sheet-foldmap.js — MW.1676: the one map from the unrolled strip of a sheet metal bend onto the folded part, and its
//! inverse (DOM-free, no words). A shape pressed across a bend is built flat and every vertex is carried through here.
//!
//! Strip coordinates: x along the bend, y across it (the flat distance: 0 where the bend starts, `ba` where it ends;
//! below 0 on the parent wall, above `ba` on the leg), z out of the sheet as on a wall (0 the back face, `th` the raised
//! face). `inside` = the shape rises toward the side the bend turns to. The section frame is sheet-mesh.js's: origin
//! `o`, `e` along the bend, `u` out from the edge, `v` toward the side the bend turns to; the bend's axis at
//! (u, v) = (0, r3). The round is faceted like the bend in the solid (`nseg` chords).
//!
//! `foldTool` (a closed tool carried onto the folded part) is [`fold_tool`].

use crate::js;
use crate::jv;
use crate::vec::V3;
use serde_json::Value;

/// A bend of the sheet state as the map reads it.
#[derive(Clone, Copy, Debug)]
pub struct FoldBend {
    pub o: V3,
    pub e: V3,
    pub u: V3,
    pub v: V3,
    pub r3: f64,
    pub theta: f64,
    pub nseg: f64,
    pub ba: f64,
}

impl FoldBend {
    /// From the sheet state's bend piece `{ sec: { o, e, u, v }, r3, theta, nseg, ba }`.
    pub fn from_json(b: &Value) -> FoldBend {
        let p3 = |k: &str| -> V3 {
            let a = jv::arr(b.get("sec").and_then(|s| s.get(k)));
            let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
            [g(0), g(1), g(2)]
        };
        FoldBend {
            o: p3("o"),
            e: p3("e"),
            u: p3("u"),
            v: p3("v"),
            r3: jv::n(b, "r3"),
            theta: jv::n(b, "theta"),
            nseg: jv::n(b, "nseg"),
            ba: jv::n(b, "ba"),
        }
    }
}

fn add3(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `foldSection({ r3, theta, nseg, ba }, y, m)`: (y, m) → (u, v); `m` is the depth from the inner face into the metal.
pub fn fold_section(b: &FoldBend, y: f64, m: f64) -> [f64; 2] {
    if y <= 0.0 {
        return [y, -m];
    }
    if y >= b.ba {
        let d = y - b.ba;
        let c = js::cos(b.theta);
        let s = js::sin(b.theta);
        return [b.r3 * s + d * c + m * s, b.r3 * (1.0 - c) + d * s - m * c];
    }
    let q = (y / b.ba) * b.nseg;
    let k = js::min(b.nseg - 1.0, q.floor());
    let f = q - k;
    let a0 = b.theta * k / b.nseg;
    let a1 = b.theta * (k + 1.0) / b.nseg;
    let rho = b.r3 + m;
    [rho * (js::sin(a0) * (1.0 - f) + js::sin(a1) * f), b.r3 - rho * (js::cos(a0) * (1.0 - f) + js::cos(a1) * f)]
}

/// `foldMap(bend, [x, y, z], th, inside)`: a strip point → the point on the folded part.
pub fn fold_map(bend: &FoldBend, p: V3, th: f64, inside: bool) -> V3 {
    let [u, v] = fold_section(bend, p[1], if inside { th - p[2] } else { p[2] });
    add3(add3(add3(bend.o, bend.e, p[0]), bend.u, u), bend.v, v)
}

/// `unfoldMap(bend, p, th, inside)`: the strip point of a point on (or near) the folded part.
pub fn unfold_map(bend: &FoldBend, p: V3, th: f64, inside: bool) -> V3 {
    let d = [p[0] - bend.o[0], p[1] - bend.o[1], p[2] - bend.o[2]];
    let x = dot3(d, bend.e);
    let u = dot3(d, bend.u);
    let v = dot3(d, bend.v);
    let (r3, theta, nseg, ba) = (bend.r3, bend.theta, bend.nseg, bend.ba);
    let c = js::cos(theta);
    let s = js::sin(theta);
    let du = u - r3 * s;
    let dv = v - r3 * (1.0 - c);
    let on_leg = du * c + dv * s;
    let (y, m);
    if u <= 0.0 && !(on_leg > 0.0 && theta > core::f64::consts::PI / 2.0 && v > r3) {
        y = u;
        m = -v;
    } else if on_leg >= -1e-12 {
        y = ba + on_leg;
        m = du * s - dv * c;
    } else {
        let w = [u, r3 - v];
        let cross = |a: f64| w[0] * js::cos(a) - w[1] * js::sin(a);
        let psi = js::atan2(w[0], w[1]);
        let k = js::max(0.0, js::min(nseg - 1.0, (psi / theta * nseg + 1e-12).floor()));
        let a0 = theta * k / nseg;
        let a1 = theta * (k + 1.0) / nseg;
        let f = cross(a0) / (cross(a0) - cross(a1));
        let lx = js::sin(a0) * (1.0 - f) + js::sin(a1) * f;
        let ly = js::cos(a0) * (1.0 - f) + js::cos(a1) * f;
        y = (k + f) / nseg * ba;
        m = js::hypot2(w[0], w[1]) / js::hypot2(lx, ly) - r3;
    }
    [x, y, if inside { th - m } else { m }]
}

/// `foldTool(M, T, tool, bend, th, inside, alongOf)`: a closed tool (a manifold in strip coordinates, apart from x which the
/// caller maps with `along_of`) carried onto the folded part: its long edges are divided first, so it follows the curve, then
/// every vertex goes through [`fold_map`]. (One warp of one mesh: the tool stays closed.)
pub fn fold_tool(
    tool: &cc_manifold::Manifold,
    bend: &FoldBend,
    th: f64,
    inside: bool,
    along_of: &dyn Fn(f64) -> f64,
) -> cc_manifold::Manifold {
    let fine = js::min(js::max(2.0 * bend.ba / bend.nseg, 0.2 * th), 0.75 * th);
    tool.refine_to_length(fine).warp(&|p: [f64; 3]| fold_map(bend, [along_of(p[0]), p[1], p[2]], th, inside))
}
