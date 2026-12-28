//! asm-tangent.js (0.17.0) — the Tangent joint's geometry: a round face (cylinder or sphere) of part A kept touching a flat
//! face, a cylinder or a sphere of part B. The free values place A against B so the distance between the two surfaces is zero
//! by construction; the radii are read from the built parts at solve time. DOM-free; a build is the JSON of the kernel's result
//! (`faces`, `mesh`), a reference is the JSON of the file's own `{ kind: 'round', name, at }`.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::vec::{self as v, M4, V3};
use serde_json::Value;

pub const PAIRS: [&str; 5] = ["cp", "sp", "cc", "sc", "ss"];
pub const TANGENT_KEYS: [&str; 5] = ["roll", "swing", "around", "along", "rise"];
/// Every free value some pair has (what a check that only knows the type allows).
pub const TANGENT_ALL: [&str; 9] = ["dx", "dy", "roll", "around", "along", "rise", "angle", "tiltX", "tiltY"];
/// The pairs where A can be inside B.
pub fn inside_pairs(pair: &str) -> bool {
    matches!(pair, "cc" | "sc" | "ss")
}

const D: f64 = 180.0 / core::f64::consts::PI;
const R: f64 = core::f64::consts::PI / 180.0;
const NAN3: V3 = [f64::NAN; 3];

fn clean(x: f64) -> f64 {
    let r = js::round(x * 1e9) / 1e9;
    if r == 0.0 { 0.0 } else { r }
}

/// A point of the JSON (three numbers; anything else is NaN, as arithmetic on `undefined` is in the JS).
fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}

/// `{ kind: 'cyl' | 'sph', face, r, o+d | c }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub sphere: bool,
    pub face: usize,
    pub r: f64,
    pub o: V3,
    pub d: V3,
    pub c: V3,
}

/// The surface B of a joint: the flat face's mate frame, or a round face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surf {
    Plane(M4),
    Round(Round),
}

/// What `geometry` answers: `{ A, B, pair, inside, tangent: true }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geo {
    pub a: Round,
    pub b: Surf,
    pub pair: &'static str,
    pub inside: bool,
}

fn radial(p: V3, o: V3, d: V3) -> f64 {
    let w = v::sub(p, o);
    v::len(v::sub(w, v::mul(d, v::dot(w, d))))
}

fn record_of(f: &Value, k: usize) -> Option<Round> {
    let ty = jv::s(f, "type");
    let axis = f.get("axis").filter(|a| jv::truthy(Some(a)));
    if ty == "cylinder" && axis.is_some() && jv::n(f, "r") > 0.0 {
        let ax = axis.unwrap_or(&Value::Null);
        let mut d = v::norm(p3(ax.get("d")));
        // the first component that is not (nearly) zero decides the sign: the axis keeps a steady direction
        let lead = d.iter().copied().find(|x| x.abs() > 1e-6);
        if lead.is_some_and(|l| l < 0.0) {
            d = v::mul(d, -1.0);
        }
        let ao = p3(ax.get("o"));
        let at = if jv::truthy(f.get("at")) { p3(f.get("at")) } else { ao };
        // the middle of the face, put on the axis: it stays in the middle when the part's sizes change
        let o = v::add(ao, v::mul(d, v::dot(v::sub(at, ao), d)));
        return Some(Round { sphere: false, face: k, r: jv::n(f, "r"), o, d, c: NAN3 });
    }
    if ty == "sphere" {
        let surf = f.get("surf").filter(|s| jv::is_str(s.get("type"), "sphere"))?;
        if jv::n(surf, "r") > 0.0 {
            return Some(Round { sphere: true, face: k, r: jv::n(surf, "r"), o: NAN3, d: NAN3, c: p3(surf.get("c")) });
        }
    }
    None
}

/// `roundFace(build, ref)`: the round face a reference names in a built part, or None when it is not there. Faces with one
/// name: the one `at` lies on.
pub fn round_face(build: Option<&Value>, rf: Option<&Value>) -> Option<Round> {
    let rf = rf?;
    let faces = build.and_then(|b| b.get("faces")).filter(|f| jv::truthy(Some(f)))?;
    if !jv::is_str(rf.get("kind"), "round") {
        return None;
    }
    let mut best = None;
    let mut off = f64::INFINITY;
    for (k, f) in jv::arr(Some(faces)).iter().enumerate() {
        if !jv::strict_eq(f.get("name"), rf.get("name")) {
            continue;
        }
        let Some(q) = record_of(f, k) else { continue };
        let d = if !jv::truthy(rf.get("at")) {
            0.0
        } else {
            let at = p3(rf.get("at"));
            (if q.sphere { v::len(v::sub(at, q.c)) } else { radial(at, q.o, q.d) } - q.r).abs()
        };
        if d < off {
            off = d;
            best = Some(q);
        }
    }
    best
}

/// `roundRef(build, faceIndex, point)`: the reference for a click on a cylinder or sphere face, or None.
pub fn round_ref(build: Option<&Value>, face_index: usize, point: V3) -> Option<Value> {
    let f = build?.get("faces")?.get(face_index)?;
    if !jv::truthy(f.get("name")) || record_of(f, face_index).is_none() {
        return None;
    }
    let at: Vec<f64> = point.iter().map(|x| js::fixed_num(*x, 9)).collect();
    Some(jv::obj(vec![("kind", "round".into()), ("name", f.get("name").cloned().unwrap_or(Value::Null)), ("at", jv::nums(&at))]))
}

/// `pairOf(A, B)`.
pub fn pair_of(a: &Round, b: &Surf) -> Option<&'static str> {
    match b {
        Surf::Plane(_) => Some(if a.sphere { "sp" } else { "cp" }),
        Surf::Round(r) if !r.sphere => Some(if a.sphere { "sc" } else { "cc" }),
        Surf::Round(_) => {
            if a.sphere {
                Some("ss")
            } else {
                None
            }
        }
    }
}

/// `geometry(j, buildA, buildB, planeB)`: the two surfaces of a joint, checked (Err in words). `plane_b` = B's mate frame when B
/// is flat, else None.
pub fn geometry(j: &Value, build_a: Option<&Value>, build_b: Option<&Value>, plane_b: Option<&M4>) -> Result<Geo, String> {
    let a = round_face(build_a, j.get("a").and_then(|e| e.get("plane"))).ok_or_else(|| t("asm.tangent.err.face_gone", &[]))?;
    let b = match plane_b {
        Some(m) => Surf::Plane(*m),
        None => {
            Surf::Round(round_face(build_b, j.get("b").and_then(|e| e.get("plane"))).ok_or_else(|| t("asm.tangent.err.face_gone", &[]))?)
        }
    };
    let pair = pair_of(&a, &b).ok_or_else(|| t("asm.tangent.err.ball_first", &[]))?;
    if jv::truthy(j.get("pair")) && !jv::is_str(j.get("pair"), pair) {
        return Err(t("asm.tangent.err.kind_changed", &[]));
    }
    let inside = jv::truthy(j.get("inside")) && inside_pairs(pair);
    if inside {
        let br = match &b {
            Surf::Round(r) => r.r,
            Surf::Plane(_) => f64::NAN,
        };
        if !(a.r < br - 1e-9) {
            return Err(t("asm.tangent.err.not_smaller", &[("a", F::N(clean(2.0 * a.r))), ("b", F::N(clean(2.0 * br)))]));
        }
    }
    Ok(Geo { a, b, pair, inside })
}

/// Distance between the axes / centres (round B).
fn reach(g: &Geo) -> f64 {
    let br = match &g.b {
        Surf::Round(r) => r.r,
        Surf::Plane(_) => f64::NAN,
    };
    if g.inside { br - g.a.r } else { g.a.r + br }
}
fn rot_part(m: &M4) -> M4 {
    [m[0], m[1], m[2], 0.0, m[4], m[5], m[6], 0.0, m[8], m[9], m[10], 0.0, 0.0, 0.0, 0.0, 1.0]
}
fn transpose(m: &M4) -> M4 {
    [m[0], m[4], m[8], 0.0, m[1], m[5], m[9], 0.0, m[2], m[6], m[10], 0.0, 0.0, 0.0, 0.0, 1.0]
}
fn col(m: &M4, k: usize) -> V3 {
    [m[4 * k], m[4 * k + 1], m[4 * k + 2]]
}
fn turn_about(d: V3, deg: f64, x: V3) -> V3 {
    v::apply_dir(&v::rotation_about([0.0; 3], d, deg), x)
}
fn euler(val: &dyn Fn(&str) -> f64) -> M4 {
    v::mat_mul(
        &v::rotation_about([0.0; 3], [1.0, 0.0, 0.0], val("tiltX")),
        &v::mat_mul(
            &v::rotation_about([0.0; 3], [0.0, 1.0, 0.0], val("tiltY")),
            &v::rotation_about([0.0; 3], [0.0, 0.0, 1.0], val("angle")),
        ),
    )
}
/// The angles (degrees) that `euler` turns back into the rotation m.
fn euler_of(m: &M4) -> (f64, f64, f64) {
    let s = js::max(-1.0, js::min(1.0, m[8]));
    if s.abs() > 1.0 - 1e-12 {
        return (js::atan2(m[6], m[5]) * D, js::asin(s) * D, 0.0);
    }
    (js::atan2(-m[9], m[10]) * D, js::asin(s) * D, js::atan2(-m[4], m[0]) * D)
}
/// A cylinder's own frame: u, v across its axis w.
fn own_frame(d: V3) -> [V3; 3] {
    let u = v::frame_for(d, [0.0; 3]).x;
    [u, v::cross(d, u), d]
}
fn across(d: V3) -> [V3; 2] {
    let [e1, e2, _] = own_frame(d);
    [e1, e2]
}
fn sphere_dir(around: f64, rise: f64) -> V3 {
    [js::cos(rise * R) * js::cos(around * R), js::sin(rise * R), -js::cos(rise * R) * js::sin(around * R)]
}
/// Inverse of a rotation + translation.
fn rigid(m: &M4) -> M4 {
    let mut r = transpose(&rot_part(m));
    let p = v::apply_dir(&r, col(m, 3));
    r[12] = -p[0];
    r[13] = -p[1];
    r[14] = -p[2];
    r
}

/// `pose(g, j, val)`: A's placement in B's coordinates from the joint's values (`val(key)` = a value, held inside its limits).
pub fn pose(g: &Geo, j: &Value, val: &dyn Fn(&str) -> f64) -> M4 {
    let a = &g.a;
    let flip = jv::truthy(j.get("flip"));
    if g.pair == "cp" || g.pair == "cc" {
        let [u, vv, w] = own_frame(a.d);
        let (e, up, c);
        match &g.b {
            Surf::Plane(pl) if g.pair == "cp" => {
                let (x, y, n, o) = (col(pl, 0), col(pl, 1), col(pl, 2), col(pl, 3));
                let s = val("swing") * R;
                e = v::add(v::mul(x, js::cos(s)), v::mul(y, js::sin(s)));
                up = turn_about(e, val("roll"), n);
                c = v::add(o, v::add(v::add(v::mul(x, val("dx")), v::mul(y, val("dy"))), v::mul(n, a.r)));
            }
            Surf::Round(b) => {
                let [e1, e2] = across(b.d);
                let ang = val("around") * R;
                let k = reach(g);
                e = v::mul(b.d, if flip { -1.0 } else { 1.0 });
                up = turn_about(b.d, val("roll"), e1);
                c = v::add(v::add(b.o, v::mul(b.d, val("along"))), v::add(v::mul(e1, k * js::cos(ang)), v::mul(e2, k * js::sin(ang))));
            }
            Surf::Plane(_) => return [f64::NAN; 16],
        }
        return v::mat_mul(&v::basis_matrix(up, v::cross(e, up), e, c), &rigid(&v::basis_matrix(u, vv, w, a.o)));
    }
    let mut base = euler(val);
    let c;
    match (&g.b, g.pair) {
        (Surf::Plane(pl), "sp") => {
            let (x, y, n, o) = (col(pl, 0), col(pl, 1), col(pl, 2), col(pl, 3));
            c = v::add(o, v::add(v::add(v::mul(x, val("dx")), v::mul(y, val("dy"))), v::mul(n, a.r)));
            base = v::mat_mul(&rot_part(pl), &base);
        }
        (Surf::Round(b), "sc") => {
            let [e1, e2] = across(b.d);
            let ang = val("around") * R;
            let k = reach(g);
            c = v::add(v::add(b.o, v::mul(b.d, val("along"))), v::add(v::mul(e1, k * js::cos(ang)), v::mul(e2, k * js::sin(ang))));
        }
        (Surf::Round(b), _) => c = v::add(b.c, v::mul(sphere_dir(val("around"), val("rise")), reach(g))),
        (Surf::Plane(_), _) => return [f64::NAN; 16],
    }
    v::mat_mul(&v::translation(c), &v::mat_mul(&base, &v::translation(v::mul(a.c, -1.0))))
}

/// `nearest(g, rel)`: the values that put A nearest to where it is now (`rel` = A coords → B coords today).
pub fn nearest(g: &Geo, rel: &M4) -> Value {
    let a = &g.a;
    let centre = v::apply_mat(rel, if g.pair == "cp" || g.pair == "cc" { a.o } else { a.c });
    let mut out: Vec<(&str, Value)> = Vec::new();
    let mut put = |k: &'static str, x: Value| {
        if let Some(e) = out.iter_mut().find(|e| e.0 == k) {
            e.1 = x;
        } else {
            out.push((k, x));
        }
    };
    let in_plane = |put: &mut dyn FnMut(&'static str, Value)| {
        if let Surf::Plane(pl) = &g.b {
            let q = v::sub(centre, col(pl, 3));
            put("dx", jv::num(v::dot(q, col(pl, 0))));
            put("dy", jv::num(v::dot(q, col(pl, 1))));
        }
    };
    let about_axis = |put: &mut dyn FnMut(&'static str, Value)| {
        if let Surf::Round(b) = &g.b {
            let [e1, e2] = across(b.d);
            let q = v::sub(centre, b.o);
            put("along", jv::num(v::dot(q, b.d)));
            put("around", jv::num(js::atan2(v::dot(q, e2), v::dot(q, e1)) * D));
        }
    };
    if g.pair == "cp" || g.pair == "cc" {
        let u = own_frame(a.d)[0];
        let d = v::norm(v::apply_dir(rel, a.d));
        let u_now = v::norm(v::apply_dir(rel, u));
        let (e, zero, about);
        match &g.b {
            Surf::Plane(pl) => {
                let (x, y) = (col(pl, 0), col(pl, 1));
                let (dx, dy) = (v::dot(d, x), v::dot(d, y));
                let s = if js::hypot2(dx, dy) > 1e-6 { js::atan2(dy, dx) } else { 0.0 };
                put("swing", jv::num(s * D));
                e = v::add(v::mul(x, js::cos(s)), v::mul(y, js::sin(s)));
                zero = col(pl, 2);
                about = e;
                in_plane(&mut put);
            }
            Surf::Round(b) => {
                let flip = v::dot(d, b.d) < 0.0;
                put("flip", Value::Bool(flip));
                e = v::mul(b.d, if flip { -1.0 } else { 1.0 });
                zero = across(b.d)[0];
                about = b.d;
                about_axis(&mut put);
            }
        }
        // tip the axis into place by the smallest turn, then read how far the part has rolled about it
        let k = v::cross(d, e);
        let s = v::len(k);
        let c = v::dot(d, e);
        let tipped = if s > 1e-9 { turn_about(v::mul(k, 1.0 / s), js::atan2(s, c) * D, u_now) } else { u_now };
        put("roll", jv::num(js::atan2(v::dot(tipped, v::cross(about, zero)), v::dot(tipped, zero)) * D));
    } else {
        let mut base = rot_part(rel);
        match g.pair {
            "sp" => {
                in_plane(&mut put);
                if let Surf::Plane(pl) = &g.b {
                    base = v::mat_mul(&transpose(&rot_part(pl)), &base);
                }
            }
            "sc" => about_axis(&mut put),
            _ => {
                if let Surf::Round(b) = &g.b {
                    let q = v::sub(centre, b.c);
                    let n = if v::len(q) > 1e-9 { v::norm(q) } else { [0.0, 1.0, 0.0] };
                    put("rise", jv::num(js::asin(js::max(-1.0, js::min(1.0, n[1]))) * D));
                    put("around", jv::num(js::atan2(-n[2], n[0]) * D));
                }
            }
        }
        let (tx, ty, an) = euler_of(&base);
        put("tiltX", jv::num(tx));
        put("tiltY", jv::num(ty));
        put("angle", jv::num(an));
    }
    let mut o = jv::obj(vec![]);
    for (k, x) in out {
        let x = match x.as_f64() {
            Some(n) if x.is_number() => jv::num(clean(n)),
            _ => x,
        };
        jv::set(&mut o, k, x);
    }
    o
}

/// `awayOf(g, val)`: the unit direction, in B's coordinates, that takes A away from B at the contact.
pub fn away_of(g: &Geo, val: &dyn Fn(&str) -> f64) -> V3 {
    match &g.b {
        Surf::Plane(pl) => col(pl, 2),
        Surf::Round(b) => {
            let d = if g.pair == "ss" {
                sphere_dir(val("around"), val("rise"))
            } else {
                let [e1, e2] = across(b.d);
                let a = val("around") * R;
                v::add(v::mul(e1, js::cos(a)), v::mul(e2, js::sin(a)))
            };
            if g.inside { v::mul(d, -1.0) } else { d }
        }
    }
}

/// `sagitta(build, round)`: how far the built mesh of a round face sinks inside the true surface, at the middles of its
/// triangles' edges (mm).
pub fn sagitta(build: Option<&Value>, round: &Round) -> f64 {
    let mesh = build.and_then(|b| b.get("mesh"));
    let (Some(p), Some(i), Some(tf)) = (
        mesh.and_then(|m| m.get("positions")).filter(|x| jv::truthy(Some(x))),
        mesh.and_then(|m| m.get("indices")).filter(|x| jv::truthy(Some(x))),
        mesh.and_then(|m| m.get("triFace")).filter(|x| jv::truthy(Some(x))),
    ) else {
        return 0.0;
    };
    let (pos, idx, tfa) = (jv::arr(Some(p)), jv::arr(Some(i)), jv::arr(Some(tf)));
    let num = |a: &[Value], k: usize| jv::as_num(a.get(k)).unwrap_or(f64::NAN);
    let mut worst = 0.0;
    for k in 0..idx.len() / 3 {
        if num(tfa, k) != round.face as f64 {
            continue;
        }
        for e in 0..3 {
            let a = num(idx, k * 3 + e) * 3.0;
            let b = num(idx, k * 3 + (e + 1) % 3) * 3.0;
            let at = |s: f64, q: usize| num(pos, (s as usize).saturating_add(q));
            let m = [(at(a, 0) + at(b, 0)) / 2.0, (at(a, 1) + at(b, 1)) / 2.0, (at(a, 2) + at(b, 2)) / 2.0];
            let dist = if round.sphere { v::len(v::sub(m, round.c)) } else { radial(m, round.o, round.d) };
            worst = js::max(worst, (round.r - dist).abs());
        }
    }
    worst
}

/// `shrink(round, by)`: a matrix (part coordinates) that draws the part in towards its round face's axis or centre so that
/// radius falls by `by`.
pub fn shrink(round: &Round, by: f64) -> M4 {
    let k = js::max(0.5, 1.0 - by / round.r);
    if round.sphere {
        return v::mat_mul(
            &v::translation(round.c),
            &v::mat_mul(
                &[k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, 1.0],
                &v::translation(v::mul(round.c, -1.0)),
            ),
        );
    }
    let [u, vv, w] = own_frame(round.d);
    let f = v::basis_matrix(u, vv, w, round.o);
    v::mat_mul(&f, &v::mat_mul(&[k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0], &rigid(&f)))
}
