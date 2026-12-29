//! handle-math.js (0.17.0): where a selected feature's drag handle sits and what a drag does to its value, DOM-free: the arrows of Extrude, Revolve,
//! Draft, Linear and Circular patterns, Split, Offset face, Move face, Scale face and the size arrows (Fillet, Chamfer, Corner chamfer, Hole, Shell,
//! pattern count, Offset surface), the drag maths and the mouse-wheel steps. Handles, faces and infos are JSON objects as in the JS; vectors are
//! `[f64; 3]`. `ringAngles`'s `{ error }` answer has no `at`, so the copy's angle is 0, as in the JS.

use crate::js;
use crate::jv;
use crate::pattern_extent::{base_places, extent_of, ring_angles};
use crate::sketch;
use crate::vec::{self as v, Frame, V3, add, cross, dot, mul, sub};
use serde_json::{Value, json};

fn n(x: &Value, k: &str) -> f64 {
    jv::n(x, k)
}
fn s<'a>(x: &'a Value, k: &str) -> &'a str {
    jv::s(x, k)
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn tr(x: &Value, k: &str) -> bool {
    jv::truthy(x.get(k))
}
fn gt0(x: &Value, k: &str) -> bool {
    n(x, k) > 0.0
}
fn pt(p: V3) -> Value {
    jv::pt3(p)
}
/// An array of three numbers (a missing one is NaN), none for a non-array.
fn a3(x: Option<&Value>) -> Option<V3> {
    let a = jv::as_arr(x)?;
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    Some([g(0), g(1), g(2)])
}
/// `Math.hypot(...a)`.
fn hyp(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
/// handle-math's own `norm`: a vector shorter than 1e-300 stays as it is.
fn norm(a: V3) -> V3 {
    let l = hyp(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { a }
}
fn world(fr: &Frame, u: f64, w: f64) -> V3 {
    add(fr.o, add(mul(fr.x, u), mul(fr.y, w)))
}
fn with_id(mut o: Value, f: &Value) -> Value {
    if let Some(id) = f.get("id") {
        jv::set(&mut o, "id", id.clone());
    }
    o
}
fn extend(o: &mut Value, extra: &Value) {
    if let Some(m) = extra.as_object() {
        for (k, x) in m {
            jv::set(o, k, x.clone());
        }
    }
}

/// `niceStep(v)`: the step a drag rounds to: a tenth of the value's order of magnitude.
pub fn nice_step(x: f64) -> f64 {
    let m = js::pow(10.0, js::log10(js::max(js::abs(x), 1e-3)).floor());
    js::max(0.01, m / 10.0)
}
fn round_to(x: f64, step: f64) -> f64 {
    js::fixed_num(js::round(x / step) * step, 6)
}

/// `profileMiddle(sk)`: the middle of a sketch's closed profile (its loops' bounding box); none without a profile.
pub fn profile_middle(sk: Option<&Value>) -> Option<[f64; 2]> {
    let sk = sk.filter(|x| jv::truthy(Some(x)))?;
    let p = sketch::profile(sk, 64.0).ok()?;
    if p.loops.is_empty() {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for l in &p.loops {
        for q in l {
            x0 = js::min(x0, q[0]);
            y0 = js::min(y0, q[1]);
            x1 = js::max(x1, q[0]);
            y1 = js::max(y1, q[1]);
        }
    }
    Some([(x0 + x1) / 2.0, (y0 + y1) / 2.0])
}

/// `extrudeHandle(f, frame, sk)`.
pub fn extrude_handle(f: &Value, frame: Option<&Frame>, sk: Option<&Value>) -> Option<Value> {
    let frame = frame?;
    if s(f, "type") != "extrude" || !(s(f, "end") == "blind" || s(f, "end") == "mid") || !gt0(f, "depth") {
        return None;
    }
    let m = profile_middle(sk)?;
    let sign = (if s(f, "op") == "cut" { -1.0 } else { 1.0 }) * (if tr(f, "reverse") { -1.0 } else { 1.0 });
    Some(with_id(
        json!({"kind": "extrude", "key": "depth", "base": pt(world(frame, m[0], m[1])), "dir": pt(norm(mul(frame.n, sign))), "value": nv(n(f, "depth")), "scale": if s(f, "end") == "mid" { 2 } else { 1 }}),
        f,
    ))
}

/// `shapeHandle(f, frame)`: a Box, Cylinder or Cone's height arrow.
pub fn shape_handle(f: &Value, frame: Option<&Frame>) -> Option<Value> {
    let frame = frame?;
    if s(f, "type") != "shape"
        || !["box", "cylinder", "cone", "tube", "pyramid", "wedge", "ellipsoid", "dome"].contains(&s(f, "kind"))
        || !gt0(f, "height")
    {
        return None;
    }
    let ang = n(f, "angle");
    let a = (if ang.is_nan() || ang == 0.0 { 0.0 } else { ang }) * std::f64::consts::PI / 180.0;
    let ex = add(mul(frame.x, js::cos(a)), mul(frame.y, js::sin(a)));
    let ey = add(mul(frame.x, -js::sin(a)), mul(frame.y, js::cos(a)));
    let at = jv::arr(f.get("at"));
    let au = jv::as_num(at.first()).unwrap_or(f64::NAN);
    let av = jv::as_num(at.get(1)).unwrap_or(f64::NAN);
    let mut base = world(frame, au, av);
    if s(f, "kind") == "box" && matches!(f.get("centred"), Some(Value::Bool(false))) {
        base = add(base, add(mul(ex, n(f, "length") / 2.0), mul(ey, n(f, "width") / 2.0)));
    }
    let centred = s(f, "kind") == "ellipsoid";
    let sign = if centred { 1.0 } else { (if s(f, "op") == "cut" { -1.0 } else { 1.0 }) * (if tr(f, "reverse") { -1.0 } else { 1.0 }) };
    Some(with_id(
        json!({"kind": "extrude", "key": "height", "base": pt(base), "dir": pt(norm(mul(frame.n, sign))), "value": nv(n(f, "height")), "scale": if centred { 2 } else { 1 }}),
        f,
    ))
}

/// `draftHandle(f, face)`.
pub fn draft_handle(f: &Value, face: &Value) -> Option<Value> {
    if s(f, "type") != "draft" || !jv::truthy(Some(face)) || !n(f, "angle").is_finite() {
        return None;
    }
    let mut dir = a3(face.get("n")).filter(|_| jv::truthy(face.get("n")));
    if dir.is_none() {
        if let Some(ax) = face.get("axis").filter(|x| jv::truthy(Some(x))) {
            let d = norm(a3(ax.get("d")).unwrap_or([f64::NAN; 3]));
            let vv = sub(a3(face.get("at")).unwrap_or([f64::NAN; 3]), a3(ax.get("o")).unwrap_or([f64::NAN; 3]));
            dir = Some(norm(sub(vv, mul(d, dot(vv, d)))));
        }
    }
    let dir = dir?;
    if !(hyp(dir) > 0.5) {
        return None;
    }
    let key = if tr(face, "second") && n(f, "angle2").is_finite() { "angle2" } else { "angle" };
    Some(with_id(
        json!({"kind": "draft", "key": key, "base": pt(a3(face.get("at")).unwrap_or([f64::NAN; 3])), "dir": pt(norm(dir)), "value": nv(n(f, key))}),
        f,
    ))
}

/// `copyCentre(faces, id, n)`: the mean of the `at` points of the built faces named `...@<id>#<n>`, or none.
fn copy_centre(faces: Option<&Value>, id: &str, k: f64) -> Option<V3> {
    let tail = format!("@{id}#{}", js::num_str(k));
    let ps: Vec<V3> = jv::arr(faces)
        .iter()
        .filter(|q| tr(q, "at") && jv::as_str(q.get("name")).is_some_and(|nm| nm.ends_with(&tail)))
        .filter_map(|q| a3(q.get("at")))
        .collect();
    if ps.is_empty() {
        return None;
    }
    let c = |i: usize| ps.iter().fold(0.0, |s, p| s + p[i]) / ps.len() as f64;
    Some([c(0), c(1), c(2)])
}
fn id_of(f: &Value) -> String {
    js::str_of(f.get("id"))
}

/// `patternHandle(f, faces, info)`: a Linear pattern's spacing arrow or a part-turn Circular pattern's angle arrow.
pub fn pattern_handle(f: &Value, faces: Option<&Value>, info: &Value) -> Option<Value> {
    if !jv::truthy(Some(info)) {
        return None;
    }
    if s(f, "type") == "lpattern" {
        if !tr(info, "dir")
            || jv::is_true(f.get("both"))
            || extent_of(f, false) != "spacing"
            || !(gt0(f, "spacing") || (s(f, "spacingIs") == "gap" && n(f, "spacing") == 0.0))
            || !(n(f, "count") > 1.0)
        {
            return None;
        }
        let c = copy_centre(faces, &id_of(f), 1.0)?;
        let d = norm(a3(info.get("dir"))?);
        return Some(with_id(
            json!({"kind": "extrude", "key": "spacing", "base": pt(sub(c, mul(d, n(f, "spacing")))), "dir": pt(d), "value": nv(n(f, "spacing")), "scale": 1, "step": 1, "label": "app.handle.spacing_label"}),
            f,
        ));
    }
    if s(f, "type") == "cpattern" {
        if !tr(info, "axis") || !(gt0(f, "angle") && n(f, "angle") < 360.0 && n(f, "count") > 1.0) || !tr(info, "step") {
            return None;
        }
        let c = copy_centre(faces, &id_of(f), 1.0)?;
        let ax = info.get("axis")?;
        let (o, d) = (a3(ax.get("o"))?, norm(a3(ax.get("d"))?));
        let step = n(info, "step");
        return Some(with_id(
            json!({"kind": "revolve", "key": "angle", "axis": {"o": pt(o), "d": pt(d)}, "start": pt(turn(c, o, d, -step)), "value": nv(n(f, "angle"))}),
            f,
        ));
    }
    None
}

/// `patternExtraHandles(f, faces, info)`: a Linear pattern's second-direction and layer spacing arrows.
pub fn pattern_extra_handles(f: &Value, faces: Option<&Value>, info: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    if !jv::truthy(Some(info)) || s(f, "type") != "lpattern" {
        return out;
    }
    if tr(info, "dir2")
        && n(f, "count2") > 1.0
        && !jv::is_true(f.get("both2"))
        && extent_of(f, true) == "spacing"
        && (gt0(f, "spacing2") || (s(f, "spacingIs") == "gap" && n(f, "spacing2") == 0.0))
    {
        let c = copy_centre(faces, &id_of(f), n(f, "count"));
        if let (Some(c), Some(d0)) = (c, a3(info.get("dir2"))) {
            let d = norm(d0);
            out.push(with_id(
                json!({"kind": "extrude", "key": "spacing2", "base": pt(sub(c, mul(d, n(f, "spacing2")))), "dir": pt(d), "value": nv(n(f, "spacing2")), "scale": 1, "step": 1, "label": "app.handle.spacing2_label"}),
                f,
            ));
        }
    }
    if tr(info, "layer") && n(f, "layers") > 1.0 && tr(f, "layerSpacing") {
        let c = copy_centre(faces, &id_of(f), base_places(f));
        if let (Some(c), Some(d0)) = (c, a3(info.get("layer"))) {
            let d = norm(d0);
            out.push(with_id(
                json!({"kind": "offset", "key": "layerSpacing", "nonzero": true, "base": pt(sub(c, mul(d, n(f, "layerSpacing")))), "dir": pt(d), "value": nv(n(f, "layerSpacing")), "step": 1, "label": "app.handle.layer_spacing_label"}),
                f,
            ));
        }
    }
    out
}

/// `splitHandle(f, info, bodies)`: the arrow on a Split's cut.
pub fn split_handle(f: &Value, info: &Value, bodies: Option<&Value>) -> Option<Value> {
    if s(f, "type") != "split"
        || nz1(f.get("pieces")) > 1.0
        || f.get("tool").is_some_and(|t| s(t, "kind") == "sketch")
        || !tr(info, "n")
        || !tr(info, "o")
    {
        return None;
    }
    let all = jv::arr(bodies);
    let mark = format!("@{}#", id_of(f));
    let made: Vec<&Value> = all.iter().filter(|b| js::string_of(b.get("id")).contains(&mark)).collect();
    let pool: Vec<&Value> =
        if !made.is_empty() { made } else { all.iter().filter(|b| !tr(f, "body") || jv::strict_eq(b.get("id"), f.get("body"))).collect() };
    let list: Vec<&Value> = pool.into_iter().filter(|b| tr(b, "bbox")).collect();
    if list.is_empty() {
        return None;
    }
    let bb = |b: &Value, which: &str| a3(b.get("bbox").and_then(|x| x.get(which))).unwrap_or([f64::NAN; 3]);
    let lo: V3 = [0, 1, 2].map(|k| list.iter().fold(f64::INFINITY, |m, b| js::min(m, bb(b, "min")[k])));
    let hi: V3 = [0, 1, 2].map(|k| list.iter().fold(f64::NEG_INFINITY, |m, b| js::max(m, bb(b, "max")[k])));
    let nn = norm(a3(info.get("n"))?);
    let c = mul(add(lo, hi), 0.5);
    let o = a3(info.get("o"))?;
    let off = n(f, "offset");
    Some(with_id(
        json!({"kind": "offset", "key": "offset", "base": pt(sub(c, mul(nn, dot(sub(c, o), nn)))), "dir": pt(nn), "value": nv(if off.is_nan() || off == 0.0 { 0.0 } else { off }),
            "step": nv(js::min(1.0, nice_step(hyp(sub(hi, lo))))), "label": "app.handle.offset_label"}),
        f,
    ))
}
/// `v ?? 1` as a number.
fn nz1(x: Option<&Value>) -> f64 {
    match x {
        None | Some(Value::Null) => 1.0,
        y => jv::as_num(y).unwrap_or(f64::NAN),
    }
}

/// `sized(f, key, base, dir, value, extra)`.
fn sized(f: &Value, key: &str, base: V3, dir: V3, value: f64, extra: Value) -> Value {
    let mut o = with_id(
        json!({"kind": "size", "key": key, "base": pt(base), "dir": pt(norm(dir)), "value": nv(value), "gain": 1, "step": nv(nice_step(value)), "min": nv(nice_step(value)), "max": 1e5, "integer": false, "unit": " mm"}),
        f,
    );
    extend(&mut o, &extra);
    o
}

/// `roundArm(walls, point)`: the arrow on a round wall → `(at, dir)`.
fn round_arm(walls: &[Value], point: Option<V3>) -> Option<(V3, V3)> {
    let radial = |w: &Value, p: V3| {
        let d = norm(a3(w.get("axis")).unwrap_or([f64::NAN; 3]));
        let vv = sub(p, a3(w.get("c")).unwrap_or([f64::NAN; 3]));
        sub(vv, mul(d, dot(vv, d)))
    };
    let off = |w: &Value, p: V3| js::abs(hyp(radial(w, p)) - n(w, "d") / 2.0);
    let w = match point {
        Some(p) => {
            let mut a = walls.first()?;
            for b in &walls[1..] {
                if off(b, p) < off(a, p) {
                    a = b;
                }
            }
            a
        }
        None => walls.first()?,
    };
    let c = a3(w.get("c")).unwrap_or([f64::NAN; 3]);
    let mut r = match point {
        Some(p) => radial(w, p),
        None => [0.0, 0.0, 0.0],
    };
    if !(hyp(r) > 1e-9) {
        for p in [[1.0, 0.3, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            r = radial(w, add(c, p));
            if hyp(r) > 1e-6 {
                break;
            }
        }
    }
    let u = norm(r);
    let d = n(w, "d");
    Some((add(c, mul(u, d / 2.0)), if s(w, "kind") == "boss" { u } else { mul(u, -1.0) }))
}

/// `offsetfaceHandle(f, info, point)`.
pub fn offsetface_handle(f: &Value, info: &Value, point: Option<V3>) -> Option<Value> {
    if s(f, "type") != "offsetface" || tr(f, "to") || !n(f, "distance").is_finite() {
        return None;
    }
    let walls = jv::arr(info.get("walls"));
    let (at, dir) = if !walls.is_empty() && (tr(info, "wallFirst") || !tr(info, "dir")) {
        round_arm(walls, point)?
    } else {
        (a3(info.get("at")).filter(|_| tr(info, "at"))?, a3(info.get("dir")).filter(|_| tr(info, "dir"))?)
    };
    let d = n(f, "distance");
    Some(sized(
        f,
        "distance",
        at,
        dir,
        d,
        json!({"step": nv(nice_step(js::abs(d))), "min": -1e5, "max": 1e5, "label": "app.handle.offsetface_label"}),
    ))
}

/// `movefaceHandle(f, info)`.
pub fn moveface_handle(f: &Value, info: &Value) -> Option<Value> {
    if s(f, "type") != "moveface" || !tr(info, "dir") || !tr(info, "at") || !n(f, "distance").is_finite() {
        return None;
    }
    let d = n(f, "distance");
    Some(sized(
        f,
        "distance",
        a3(info.get("at"))?,
        a3(info.get("dir"))?,
        d,
        json!({"step": nv(nice_step(js::abs(d))), "min": -1e5, "max": 1e5, "label": "app.handle.moveface_label"}),
    ))
}

/// `scalefaceHandles(f, info)`.
pub fn scaleface_handles(f: &Value, info: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    if s(f, "type") != "scaleface" || !jv::truthy(Some(info)) {
        return out;
    }
    let opts = |r: f64, label: &str| json!({"gain": nv(1.0 / r), "step": 0.01, "min": 0.01, "max": 1e4, "unit": "", "label": label});
    if let Some(rnd) = info.get("round").filter(|x| jv::truthy(Some(x))) {
        let ax = rnd.get("axis");
        let d = norm(a3(ax.and_then(|a| a.get("d"))).unwrap_or([f64::NAN; 3]));
        let o = a3(ax.and_then(|a| a.get("o"))).unwrap_or([f64::NAN; 3]);
        let (mut u, mut vv) = (a3(rnd.get("u")), a3(rnd.get("v")));
        if !tr(rnd, "u") {
            let a = [0usize, 1, 2].iter().fold(0usize, |m, &i| if js::abs(d[i]) < js::abs(d[m]) { i } else { m });
            let mut e = [0.0; 3];
            e[a] = 1.0;
            let uu = norm(sub(e, mul(d, dot(e, d))));
            u = Some(uu);
            vv = Some(cross(d, uu));
        }
        let (u, vv) = (u.unwrap_or([f64::NAN; 3]), vv.unwrap_or([f64::NAN; 3]));
        let mut ends: Vec<&Value> = jv::arr(rnd.get("ends")).iter().collect();
        ends.sort_by(|x, y| (n(x, "h") - n(y, "h")).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let (at, r, r0);
        if tr(rnd, "end") {
            let first = d.iter().find(|x| js::abs(**x) > 1e-6).copied().unwrap_or(1.0);
            let sg = if first > 0.0 { 1.0 } else { -1.0 };
            let pick = if (s(rnd, "end") == "hi") == (sg > 0.0) { ends.last() } else { ends.first() };
            let Some(pick) = pick else { return out };
            at = a3(pick.get("c")).unwrap_or([f64::NAN; 3]);
            r = n(pick, "r");
            r0 = n(pick, "r0");
        } else {
            let k = ends.len() as f64;
            r = ends.iter().fold(0.0, |a, e| a + n(e, "r")) / k;
            r0 = ends.iter().fold(0.0, |a, e| a + n(e, "r0")) / k;
            at = add(o, mul(d, ends.iter().fold(0.0, |a, e| a + n(e, "h")) / k));
        }
        if !(r0 > 0.0) {
            return out;
        }
        let ru = if tr(rnd, "u") { r0 * n(info, "factor") } else { r };
        out.push(sized(
            f,
            "factor",
            add(at, mul(u, ru)),
            u,
            n(f, "factor"),
            opts(r0, if tr(rnd, "end") { "app.handle.scalerim_label" } else { "app.handle.scalewall_label" }),
        ));
        if s(f, "mode") == "one" && !tr(rnd, "end") {
            let ru2 = if tr(rnd, "u") { r0 * n(info, "factor2") } else { r };
            out.push(sized(f, "factor2", add(at, mul(vv, ru2)), vv, nz1(f.get("factor2")), opts(r0, "app.handle.scaleacross_label")));
        }
        return out;
    }
    let reach = n(info, "reach");
    if !tr(info, "at") || !tr(info, "n") || !(reach > 0.0) {
        return out;
    }
    let nn = norm(a3(info.get("n")).unwrap_or([f64::NAN; 3]));
    if s(f, "mode") == "one" {
        return out;
    }
    let a = [0usize, 1, 2].iter().fold(0usize, |m, &i| if js::abs(nn[i]) < js::abs(nn[m]) { i } else { m });
    let mut e = [0.0; 3];
    e[a] = 1.0;
    let u = norm(sub(e, mul(nn, dot(e, nn))));
    out.push(sized(
        f,
        "factor",
        add(a3(info.get("at")).unwrap_or([f64::NAN; 3]), mul(u, reach)),
        u,
        n(f, "factor"),
        opts(reach / n(f, "factor"), "app.handle.scalewall_label"),
    ));
    out
}

/// `dragOffset(h, v0, t0, t)`.
pub fn drag_offset(h: &Value, v0: f64, t0: f64, t: f64) -> f64 {
    let x = js::max(-1e6, js::min(1e6, round_to(v0 + (t - t0), n(h, "step"))));
    if x.is_nan() || x == 0.0 { 0.0 } else { x }
}

/// `ownFaces(faces, id, tag)`: built faces of feature `id` whose name is `<id>.<tag>:<k>` → `(face, k)`.
fn own_faces<'a>(faces: Option<&'a Value>, id: &str, tag: &str) -> Vec<(&'a Value, f64)> {
    let head = format!("{id}.{tag}:");
    let mut out: Vec<(&Value, f64)> = Vec::new();
    for q in jv::arr(faces) {
        if !tr(q, "at") {
            continue;
        }
        let Some(nm) = jv::as_str(q.get("name")) else { continue };
        if let Some(rest) = nm.strip_prefix(&head) {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                out.push((q, js::str_num(rest)));
            }
        }
    }
    out.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// `onFaceBeside(faces, ref, edge, toward, reach)` → `(base, dir, s)`.
fn on_face_beside(faces: Option<&Value>, rf: Option<&Value>, edge: V3, toward: V3, reach: &dyn Fn(V3) -> f64) -> Option<(V3, V3, f64)> {
    let mut flat: Vec<(V3, V3)> = Vec::new();
    for name in jv::arr(rf.and_then(|r| r.get("faces"))) {
        let mut best: Option<(V3, V3)> = None;
        let mut off = f64::INFINITY;
        for q in jv::arr(faces) {
            if jv::strict_eq(q.get("name"), Some(name)) && tr(q, "n") && tr(q, "o") {
                let (qn, qo) = (a3(q.get("n"))?, a3(q.get("o"))?);
                let d = js::abs(dot(sub(edge, qo), qn));
                if d < off {
                    off = d;
                    best = Some((qn, qo));
                }
            }
        }
        if let Some(b) = best {
            flat.push(b);
        }
    }
    flat.sort_by(|a, b| (b.0[0] + b.0[1] + b.0[2]).partial_cmp(&(a.0[0] + a.0[1] + a.0[2])).unwrap_or(std::cmp::Ordering::Equal));
    for (qn, _) in flat {
        let u = sub(toward, mul(qn, dot(toward, qn)));
        if !(hyp(u) > 1e-9) {
            continue;
        }
        let d = norm(u);
        let sv = reach(d);
        if sv > 1e-9 && sv.is_finite() {
            return Some((add(edge, mul(d, sv)), d, sv));
        }
    }
    None
}

fn fillet_handle(f: &Value, faces: Option<&Value>) -> Option<Value> {
    if matches!(f.get("full"), Some(Value::Array(_))) {
        return None;
    }
    let key = if s(f, "by") == "width" { "w" } else { "r" };
    if !gt0(f, key) {
        return None;
    }
    let label = if key == "w" { "app.handle.width_label" } else { "app.handle.radius_label" };
    for (face, k) in own_faces(faces, &id_of(f), "blend") {
        let rf = jv::arr(f.get("edges")).get(k as usize).filter(|_| k.is_finite());
        let edge = rf.and_then(|r| a3(r.get("at")).filter(|_| tr(r, "at")));
        let mut axis = face.get("axis").filter(|x| jv::truthy(Some(x)));
        let mut centre: Option<V3> = None;
        let mut r = n(face, "r");
        if let (Some(sf), Some(e)) = (face.get("surf").filter(|x| s(x, "type") == "torus"), edge) {
            let (c, d, rr, tube) = (a3(sf.get("c"))?, a3(sf.get("d"))?, n(sf, "R"), n(sf, "r"));
            let w = sub(e, c);
            let radial = norm(sub(w, mul(d, dot(w, d))));
            centre = Some(add(c, mul(radial, rr)));
            r = tube;
            axis = None;
        }
        let from = edge.or_else(|| a3(face.get("at")))?;
        if let Some(ax) = axis {
            let (o, d) = (a3(ax.get("o"))?, norm(a3(ax.get("d"))?));
            centre = Some(add(o, mul(d, dot(sub(from, o), d))));
        }
        let Some(centre) = centre else { continue };
        if !(r > 0.0) {
            continue;
        }
        let u = sub(from, centre);
        if !(hyp(u) > 1e-9) {
            continue;
        }
        let flat = edge.and_then(|e| on_face_beside(faces, rf, e, sub(centre, e), &|d| dot(sub(centre, e), d)));
        if let Some((base, dir, sv)) = flat {
            return Some(sized(f, key, base, dir, n(f, key), json!({"gain": nv(n(f, key) / sv), "label": label})));
        }
        let nn = norm(u);
        return Some(sized(f, key, add(centre, mul(nn, r)), mul(nn, -1.0), n(f, key), json!({"label": label})));
    }
    None
}

fn chamfer_handle(f: &Value, faces: Option<&Value>) -> Option<Value> {
    if !gt0(f, "d") {
        return None;
    }
    for (face, k) in own_faces(faces, &id_of(f), "bevel") {
        let rf = jv::arr(f.get("edges")).get(k as usize).filter(|_| k.is_finite());
        let Some(edge) = rf.and_then(|r| a3(r.get("at")).filter(|_| tr(r, "at"))) else { continue };
        let fn_ = a3(face.get("n")).filter(|_| tr(face, "n"));
        let fo = a3(face.get("o")).filter(|_| tr(face, "o"));
        let base = match (fn_, fo) {
            (Some(nn), Some(o)) => sub(edge, mul(nn, dot(sub(edge, o), nn))),
            _ => a3(face.get("at"))?,
        };
        let dir = sub(base, edge);
        if !(hyp(dir) > 1e-9) {
            continue;
        }
        let flat = match (fn_, fo) {
            (Some(nn), Some(o)) => on_face_beside(faces, rf, edge, dir, &|d| dot(sub(o, edge), nn) / dot(d, nn)),
            _ => None,
        };
        let d = n(f, "d");
        return Some(match flat {
            Some((b, dr, sv)) => sized(f, "d", b, dr, d, json!({"gain": nv(d / sv), "label": "app.handle.distance_label"})),
            None => sized(f, "d", base, dir, d, json!({"gain": 1, "label": "app.handle.distance_label"})),
        });
    }
    None
}

fn corner_handles(f: &Value, corners: Option<&Value>) -> Vec<Value> {
    let mut out = Vec::new();
    for c in jv::arr(corners).iter().take(4) {
        for (i, e) in jv::arr(c.get("edges")).iter().enumerate() {
            if !tr(f, "three") && i > 0 {
                continue;
            }
            let Some(key) = ["d", "d2", "d3"].get(i) else { continue };
            if !gt0(f, key) {
                continue;
            }
            let (Some(p), Some(u)) = (a3(c.get("p")), a3(e.get("u"))) else { continue };
            let extra = if tr(f, "three") {
                json!({"label": "app.handle.corner_distance", "labelVars": {"n": i + 1}, "tag": (i + 1).to_string()})
            } else {
                json!({"label": "app.handle.distance_label"})
            };
            out.push(sized(f, key, add(p, mul(u, n(e, "d"))), u, n(f, key), extra));
        }
    }
    out
}

fn hole_handles(f: &Value, axes: Option<&Value>, frame: Option<&Value>) -> Vec<Value> {
    let mut out = Vec::new();
    let at = jv::arr(axes).first().and_then(|a| a3(a.get("o")).filter(|_| tr(a, "o")));
    let (Some(at), Some(fr)) = (at, frame.filter(|x| jv::truthy(Some(x)))) else { return out };
    let (Some(fnn), Some(x)) = (a3(fr.get("n")), a3(fr.get("x"))) else { return out };
    let into = mul(fnn, if tr(f, "reverse") { 1.0 } else { -1.0 });
    if s(f, "kind") != "tapped" && gt0(f, "d") {
        out.push(sized(f, "d", add(at, mul(x, n(f, "d") / 2.0)), x, n(f, "d"), json!({"gain": 2, "label": "app.handle.diameter_label"})));
    }
    if !tr(f, "through") && gt0(f, "depth") {
        out.push(sized(
            f,
            "depth",
            add(at, mul(into, n(f, "depth"))),
            into,
            n(f, "depth"),
            json!({"label": "app.handle.hole_depth_label"}),
        ));
    }
    out
}

fn shell_handle(f: &Value, faces: Option<&Value>) -> Option<Value> {
    if !gt0(f, "t") {
        return None;
    }
    let tail = format!("~{}", id_of(f));
    let open = jv::arr(f.get("faces")).first().and_then(|x| a3(x.get("at")).filter(|_| tr(x, "at")));
    let mut best: Option<(V3, V3)> = None;
    let mut score = f64::NEG_INFINITY;
    for q in jv::arr(faces) {
        if !tr(q, "at") || !tr(q, "n") || !(if tr(q, "name") { js::string_of(q.get("name")) } else { String::new() }).ends_with(&tail) {
            continue;
        }
        let (qa, qn) = (a3(q.get("at"))?, a3(q.get("n"))?);
        let towards = match open {
            Some(o) => sub(o, qa),
            None => [0.0, 0.0, 1.0],
        };
        let area = n(q, "area");
        let sc = dot(qn, norm(towards)) + 1e-9 * (if area.is_nan() || area == 0.0 { 0.0 } else { area });
        if sc > score {
            score = sc;
            best = Some((qa, qn));
        }
    }
    best.map(|(a, nn)| sized(f, "t", a, nn, n(f, "t"), json!({"label": "app.handle.wall_label"})))
}

/// `countHandle(f, faces, info)`: a pattern's count arrow.
pub fn count_handle(f: &Value, faces: Option<&Value>, info: &Value) -> Option<Value> {
    if !jv::truthy(Some(info)) || !(n(f, "count") >= 2.0) {
        return None;
    }
    let extra = json!({"step": 1, "min": 2, "max": 1000, "integer": true, "unit": "", "label": "app.handle.count_label"});
    let count = n(f, "count");
    if s(f, "type") == "lpattern" {
        if !tr(info, "dir") || jv::is_true(f.get("both")) || extent_of(f, false) != "spacing" || !gt0(f, "spacing") {
            return None;
        }
        let c = copy_centre(faces, &id_of(f), 1.0)?;
        let d = norm(a3(info.get("dir"))?);
        let mut ex = extra;
        jv::set(&mut ex, "gain", nv(1.0 / n(f, "spacing")));
        return Some(sized(f, "count", add(c, mul(d, n(f, "spacing") * (count - 1.5))), d, count, ex));
    }
    if s(f, "type") != "cpattern" || !tr(info, "axis") || !tr(info, "step") {
        return None;
    }
    let c = copy_centre(faces, &id_of(f), 1.0)?;
    let ax = info.get("axis")?;
    let (ao, ad) = (a3(ax.get("o"))?, norm(a3(ax.get("d"))?));
    let step = n(info, "step");
    let full = !(n(f, "angle") < 360.0);
    let base = if full {
        c
    } else {
        let deg = if tr(f, "angleStep") {
            // an `{ error }` answer has no `at`: the copy's angle is then 0
            let idx = count - 2.0;
            let at = ring_angles(f, count as usize)
                .ok()
                .and_then(|ra| if idx >= 0.0 && idx.fract() == 0.0 { ra.at.get(idx as usize).copied() } else { None });
            at.unwrap_or(0.0) * js::sign(step)
        } else {
            step * (count - 2.0)
        };
        turn(c, ao, ad, deg)
    };
    let q = sub(base, add(ao, mul(ad, dot(sub(base, ao), ad))));
    let radius = hyp(q);
    let arc = radius * js::abs(step) * std::f64::consts::PI / 180.0;
    if !(arc > 1e-9) {
        return None;
    }
    let mut ex = extra;
    jv::set(&mut ex, "gain", nv(1.0 / arc));
    Some(sized(f, "count", base, mul(cross(ad, norm(q)), js::sign(step)), count, ex))
}

/// `sheetCentre(m)`: the area-weighted centre of a surface body's display mesh `{ positions, indices }`.
fn sheet_centre(m: Option<&Value>) -> Option<V3> {
    let m = m?;
    let idx = jv::arr(m.get("indices"));
    if idx.is_empty() {
        return None;
    }
    let p: Vec<f64> = jv::arr(m.get("positions")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect();
    let ix = |i: usize| jv::as_num(idx.get(i)).unwrap_or(f64::NAN);
    let g = |k: f64| p.get(k as usize).copied().unwrap_or(f64::NAN);
    let mut c = [0.0; 3];
    let mut a = 0.0;
    let mut i = 0;
    while i < idx.len() {
        let [x, y, z] = [0, 1, 2].map(|k| ix(i + k) * 3.0);
        let u = [g(y) - g(x), g(y + 1.0) - g(x + 1.0), g(y + 2.0) - g(x + 2.0)];
        let w2 = [g(z) - g(x), g(z + 1.0) - g(x + 1.0), g(z + 2.0) - g(x + 2.0)];
        let w = hyp(cross(u, w2)) / 2.0;
        for (k, ck) in c.iter_mut().enumerate() {
            let kf = k as f64;
            *ck += w * (g(x + kf) + g(y + kf) + g(z + kf)) / 3.0;
        }
        a += w;
        i += 3;
    }
    if a > 1e-12 { Some(mul(c, 1.0 / a)) } else { None }
}

fn offset_surface_handle(f: &Value, sheets: Option<&Value>) -> Option<Value> {
    if s(f, "type") != "offsetsurf" || !tr(f, "sheet") || !n(f, "d").is_finite() || n(f, "d") == 0.0 {
        return None;
    }
    let find = |key: Option<&Value>| jv::arr(sheets).iter().find(|x| jv::strict_eq(x.get("feature"), key));
    let a = sheet_centre(find(f.get("sheet")))?;
    let b = sheet_centre(find(f.get("id")))?;
    if !(hyp(sub(b, a)) > 1e-9) {
        return None;
    }
    let d = n(f, "d");
    let up = d > 0.0;
    let dir = mul(norm(sub(b, a)), if up { 1.0 } else { -1.0 });
    let extra = if up {
        json!({"gain": 1, "step": nv(nice_step(d)), "min": 0.01, "max": 1e5, "label": "app.handle.surface_offset_label"})
    } else {
        json!({"gain": 1, "step": nv(nice_step(d)), "min": -1e5, "max": -0.01, "label": "app.handle.surface_offset_label"})
    };
    Some(sized(f, "d", b, dir, d, extra))
}

/// `sizeHandles(f, { faces, holeAxes, frame, pattern, sheets, corners })`.
pub fn size_handles(f: &Value, env: &Value) -> Vec<Value> {
    if !jv::truthy(Some(f)) {
        return Vec::new();
    }
    let ty = s(f, "type");
    if ty == "chamfer" && s(f, "mode") == "corner" {
        return corner_handles(f, env.get("corners"));
    }
    if ty == "offsetsurf" {
        return offset_surface_handle(f, env.get("sheets")).into_iter().collect();
    }
    if ty == "hole" {
        return hole_handles(f, env.get("holeAxes"), env.get("frame"));
    }
    let one = match ty {
        "fillet" => fillet_handle(f, env.get("faces")),
        "chamfer" => chamfer_handle(f, env.get("faces")),
        "shell" => shell_handle(f, env.get("faces")),
        "lpattern" | "cpattern" => env.get("pattern").and_then(|p| count_handle(f, env.get("faces"), p)),
        _ => None,
    };
    one.into_iter().collect()
}

/// `dragSize(h, v0, t0, t)`.
pub fn drag_size(h: &Value, v0: f64, t0: f64, t: f64) -> f64 {
    let x = round_to(v0 + n(h, "gain") * (t - t0), n(h, "step"));
    js::min(n(h, "max"), js::max(n(h, "min"), x))
}

/// `revolveHandle(f, axis, frame, sk)`.
pub fn revolve_handle(f: &Value, axis: Option<&Value>, frame: Option<&Frame>, sk: Option<&Value>) -> Option<Value> {
    let (axis, frame) = (axis.filter(|x| jv::truthy(Some(x)))?, frame?);
    if s(f, "type") != "revolve" || tr(f, "end") || !gt0(f, "angle") {
        return None;
    }
    let m = profile_middle(sk)?;
    let (o, d) = (a3(axis.get("o"))?, a3(axis.get("d"))?);
    let dd = norm(if tr(f, "reverse") { mul(d, -1.0) } else { d });
    Some(with_id(
        json!({"kind": "revolve", "key": "angle", "axis": {"o": pt(o), "d": pt(dd)}, "start": pt(world(frame, m[0], m[1])), "value": nv(n(f, "angle"))}),
        f,
    ))
}

/// `turn(p, { o, d }, deg)`: p turned by `deg` degrees about the line `{o, d}` (right hand, d unit).
pub fn turn(p: V3, o: V3, d: V3, deg: f64) -> V3 {
    let a = deg * std::f64::consts::PI / 180.0;
    let vv = sub(p, o);
    let (c, sn) = (js::cos(a), js::sin(a));
    add(o, add(add(mul(vv, c), mul(cross(d, vv), sn)), mul(d, dot(d, vv) * (1.0 - c))))
}

/// `handleTip(h, value = h.value)`.
pub fn handle_tip(h: &Value, value: Option<f64>) -> V3 {
    let value = value.unwrap_or_else(|| n(h, "value"));
    let base = a3(h.get("base")).unwrap_or([f64::NAN; 3]);
    let dir = a3(h.get("dir")).unwrap_or([f64::NAN; 3]);
    match s(h, "kind") {
        "offset" | "way" | "copy" => add(base, mul(dir, value)),
        "extrude" => add(base, mul(dir, value / n(h, "scale"))),
        "draft" | "size" | "script" | "copyturn" => base,
        _ => {
            let ax = h.get("axis");
            turn(
                a3(h.get("start")).unwrap_or([f64::NAN; 3]),
                a3(ax.and_then(|a| a.get("o"))).unwrap_or([f64::NAN; 3]),
                a3(ax.and_then(|a| a.get("d"))).unwrap_or([f64::NAN; 3]),
                value,
            )
        }
    }
}

/// `axisParam(o, d, ro, rd)`: the point `o + t·d` on the handle's axis nearest the pointer's ray `ro + s·rd`.
pub fn axis_param(o: V3, d: V3, ro: V3, rd: V3) -> Option<f64> {
    let w0 = sub(o, ro);
    let (a, b, c, dd, e) = (dot(d, d), dot(d, rd), dot(rd, rd), dot(d, w0), dot(rd, w0));
    let den = a * c - b * b;
    if js::abs(den) < 1e-9 * a * c {
        return None;
    }
    Some((b * e - c * dd) / den)
}

/// `dragExtrude(h, v0, t0, t)`.
pub fn drag_extrude(h: &Value, v0: f64, t0: f64, t: f64) -> f64 {
    let st = n(h, "step");
    let step = if st.is_nan() || st == 0.0 { nice_step(v0) } else { st };
    js::max(step, round_to(v0 + n(h, "scale") * (t - t0), step))
}

/// `dragDraft(h, v0, t0, t, len, free)`.
pub fn drag_draft(h: &Value, v0: f64, t0: f64, t: f64, len: f64, free: bool) -> f64 {
    let _ = h;
    let step = if free { 0.01 } else { 0.5 };
    let raw = v0 - (t - t0) / js::max(len, 1e-9) * 5.0;
    let mut x = round_to(js::max(-89.0, js::min(89.0, raw)), step);
    if x == 0.0 {
        x = if raw < 0.0 { -step } else { step };
    }
    x
}

/// `dragRevolve(h, v0, ro, rd, prev = v0)`.
pub fn drag_revolve(h: &Value, v0: f64, ro: V3, rd: V3, prev: Option<f64>) -> f64 {
    let prev = prev.unwrap_or(v0);
    let ax = h.get("axis");
    let o = a3(ax.and_then(|a| a.get("o"))).unwrap_or([f64::NAN; 3]);
    let d = a3(ax.and_then(|a| a.get("d"))).unwrap_or([f64::NAN; 3]);
    let start = a3(h.get("start")).unwrap_or([f64::NAN; 3]);
    let c = add(o, mul(d, dot(sub(start, o), d)));
    let den = dot(rd, d);
    if js::abs(den) < 1e-9 {
        return prev;
    }
    let hit = add(ro, mul(rd, dot(sub(c, ro), d) / den));
    let u = norm(sub(start, c));
    let w = cross(d, u);
    let q = sub(hit, c);
    let mut ang = js::atan2(dot(q, w), dot(q, u)) * 180.0 / std::f64::consts::PI;
    ang = ((ang % 360.0) + 360.0) % 360.0;
    let k = js::round((prev - ang) / 360.0);
    ang += 360.0 * k;
    js::min(360.0, js::max(1.0, js::round(ang)))
}

fn tidy_wheel(x: f64) -> f64 {
    js::fixed_num(x, 6)
}
/// `isAngleHandle(h)`.
pub fn is_angle_handle(h: &Value) -> bool {
    matches!(s(h, "kind"), "revolve" | "draft" | "copyturn") || s(h, "unit") == "°"
}
/// `isWheelLength(v)`: null (Automatic) or a number from 0.001 to 1000.
pub fn is_wheel_length(x: Option<&Value>) -> bool {
    matches!(x, Some(Value::Null)) || jv::as_num(x).is_some_and(|v| v >= 0.001 && v <= 1000.0)
}
/// `isWheelAngle(v)`.
pub fn is_wheel_angle(x: Option<&Value>) -> bool {
    jv::as_num(x).is_some_and(|v| v >= 0.01 && v <= 90.0)
}

/// `wheelStep(h, v0, { shift, ctrl, lengthStep, angleStep })`: what one notch of the mouse wheel adds while the handle is held.
pub fn wheel_step(h: &Value, v0: f64, shift: bool, ctrl: bool, length_step: Option<f64>, angle_step: Option<f64>) -> f64 {
    if tr(h, "integer") {
        return if n(h, "step") >= 1.0 { n(h, "step") } else { 1.0 };
    }
    if s(h, "kind") == "script" {
        return tidy_wheel(n(h, "step") * if shift && !ctrl { 10.0 } else { 1.0 });
    }
    let set = if is_angle_handle(h) { angle_step.or(Some(1.0)) } else { length_step };
    let st = n(h, "step");
    let base = match set {
        Some(x) if x > 0.0 => x,
        _ => {
            if st.is_nan() || st == 0.0 {
                nice_step(v0)
            } else {
                st
            }
        }
    };
    tidy_wheel(if ctrl {
        base / 10.0
    } else if shift {
        base * 10.0
    } else {
        base
    })
}

/// `applyWheel(h, v, offset = 0)`.
pub fn apply_wheel(h: &Value, v: f64, offset: f64) -> f64 {
    if offset == 0.0 || offset.is_nan() {
        return v;
    }
    let (mut min, mut max) = (h.get("min").and_then(|x| jv::as_num(Some(x))), h.get("max").and_then(|x| jv::as_num(Some(x))));
    match s(h, "kind") {
        "extrude" => {
            min = Some(0.01);
            max = Some(1e5);
        }
        "revolve" => {
            min = Some(1.0);
            max = Some(360.0);
        }
        "draft" => {
            min = Some(-89.0);
            max = Some(89.0);
        }
        "offset" => {
            min = Some(-1e6);
            max = Some(1e6);
        }
        _ => {}
    }
    let mut out = tidy_wheel(v + offset);
    if let Some(m) = max {
        if out > m {
            out = m;
        }
    }
    if let Some(m) = min {
        if out < m {
            out = m;
        }
    }
    if s(h, "kind") == "draft" && out == 0.0 {
        out = if offset > 0.0 { 0.01 } else { -0.01 };
    }
    if tr(h, "integer") { js::round(out) } else { out }
}

/// `wheelNotches(acc, e)` → `(n, acc)`: whole notches in a wheel event (up = +1); small deltas are added up to about 100.
pub fn wheel_notches(acc: f64, delta_y: f64, delta_x: f64, delta_mode: f64) -> (f64, f64) {
    let raw = if delta_y.is_nan() || delta_y == 0.0 { if delta_x.is_nan() || delta_x == 0.0 { 0.0 } else { delta_x } } else { delta_y };
    let d = raw
        * if delta_mode == 1.0 {
            100.0 / 3.0
        } else if delta_mode == 2.0 {
            100.0
        } else {
            1.0
        };
    if js::abs(d) >= 90.0 {
        return (-js::sign(d) * js::max(1.0, (js::abs(d) / 100.0).floor()), 0.0);
    }
    let sum = (if acc * d < 0.0 { 0.0 } else { acc }) + d;
    let k = js::trunc(sum / 100.0);
    let nn = -k;
    (if nn == 0.0 { 0.0 } else { nn }, sum - k * 100.0)
}
