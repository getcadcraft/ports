//! asm-origin.js (0.17.0) — MW.1274: a joint's origin on a corner, the middle of a straight edge or the center of a round edge of the
//! face that was picked; MW.1756: the center of a ring (torus) face. DOM-free.
//!   End = { inst, plane: <the face, as any joint keeps it>, origin: { at: 'vertex' | 'edge' | 'torus', on: <topo-refs reference> } }
//! Also the two brep.js functions it stands on, `refName` and `refForName`.

use crate::connectors as con;
use crate::js;
use crate::jv;
use crate::topo_refs as tr;
use crate::vec::{V3, cross, dot, sub};
use serde_json::Value;

/// px on screen: a click further from a corner, an edge middle or a rim is a click on the face.
pub const ORIGIN_REACH: f64 = 10.0;
const TAU: f64 = 2.0 * core::f64::consts::PI;
/// A ring face offers its center only when it goes more than half way round its axis.
const RING_TURN: f64 = core::f64::consts::PI + 1e-3;

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn r9(x: f64) -> f64 {
    js::fixed_num(x, 9)
}
fn unit(a: V3) -> V3 {
    let l = js::hypot3(a[0], a[1], a[2]);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}

/// brep.js `refName(ref)`: the face name a PlaneRef points at (old files: feature + face + entity).
pub fn brep_ref_name(r: &Value) -> Option<String> {
    if !jv::is_str(r.get("kind"), "face") {
        return None;
    }
    if jv::truthy(r.get("name")) {
        return Some(js::string_of(r.get("name")));
    }
    let ent = if jv::truthy(r.get("entity")) { format!(":{}", js::string_of(r.get("entity"))) } else { String::new() };
    Some(format!("{}.{}{}", js::string_of(r.get("feature")), js::string_of(r.get("face")), ent))
}

/// brep.js `refForName(name)`: a PlaneRef for a named planar face: the old `{feature, face, entity}` shape when it fits, else by name.
pub fn brep_ref_for_name(name: &str) -> Value {
    // /^(f\d+)\.(start|end|side)(?::([A-Za-z0-9_:-]+))?$/
    let parsed = (|| {
        let rest = name.strip_prefix('f')?;
        let nd = rest.bytes().take_while(u8::is_ascii_digit).count();
        if nd == 0 {
            return None;
        }
        let feat = &name[..=nd];
        let after = rest[nd..].strip_prefix('.')?;
        for w in ["start", "end", "side"] {
            if let Some(tail) = after.strip_prefix(w) {
                if tail.is_empty() {
                    return Some((feat.to_string(), w, None));
                }
                let ent = tail.strip_prefix(':')?;
                if !ent.is_empty() && ent.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b':' || c == b'-') {
                    return Some((feat.to_string(), w, Some(ent.to_string())));
                }
                return None;
            }
        }
        None
    })();
    if let Some((feat, w, ent)) = parsed
        && (w != "side" || ent.is_some())
    {
        let mut o = jv::obj(vec![("kind", "face".into()), ("feature", feat.into()), ("face", w.into())]);
        if let Some(e) = ent {
            jv::set(&mut o, "entity", e.into());
        }
        return o;
    }
    let mut o = jv::obj(vec![("kind", "face".into())]);
    if let Some(f) = crate::re::name_features(name).first() {
        jv::set(&mut o, "feature", f.as_str().into());
    }
    jv::set(&mut o, "face", "named".into());
    jv::set(&mut o, "name", name.into());
    o
}

/// `usesOrigins(asm)`.
pub fn uses_origins(asm: &Value) -> bool {
    jv::arr(asm.get("joints"))
        .iter()
        .any(|j| jv::truthy(j.get("a").and_then(|e| e.get("origin"))) || jv::truthy(j.get("b").and_then(|e| e.get("origin"))))
}
/// `usesRingOrigins(asm)`: MW.1756: a joint on the center of a ring face (its own, higher file version).
pub fn uses_ring_origins(asm: &Value) -> bool {
    let torus = |e: Option<&Value>| jv::is_str(e.and_then(|x| x.get("origin")).and_then(|o| o.get("at")), "torus");
    jv::arr(asm.get("joints")).iter().any(|j| torus(j.get("a")) || torus(j.get("b")))
}

/// A ring face's `{ c, d, R }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub c: V3,
    pub d: V3,
    pub r: f64,
}

/// The axis direction with a steady sign, so a joint does not turn over after a rebuild (the first real part of it is positive).
fn steady(d: V3) -> V3 {
    let u = unit(d);
    match u.iter().copied().find(|v| v.abs() > 1e-6) {
        Some(x) if x < 0.0 => u.map(|v| -v),
        _ => u,
    }
}

/// `ringOfFace(rec)`: `{ c, d, R }` of a ring face record, or None.
pub fn ring_of_face(rec: Option<&Value>) -> Option<Ring> {
    let rec = rec.filter(|r| jv::is_str(r.get("type"), "torus"))?;
    let surf = rec.get("surf").filter(|s| jv::truthy(Some(s)));
    let axis = rec.get("axis").filter(|s| jv::truthy(Some(s)));
    fn pick<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
        if a.is_some_and(|x| jv::truthy(Some(x))) { a } else { b }
    }
    let c = pick(surf.and_then(|s| s.get("c")), axis.and_then(|s| s.get("o")))?;
    let d = pick(surf.and_then(|s| s.get("d")), axis.and_then(|s| s.get("d")))?;
    if !jv::truthy(Some(c)) || !jv::truthy(Some(d)) {
        return None;
    }
    // `rec.surf?.R ?? rec.R`
    let rr = match surf.and_then(|s| s.get("R")).filter(|x| !x.is_null()) {
        Some(x) => Some(x),
        None => rec.get("R"),
    };
    let r = rr.and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    if r > 0.0 { Some(Ring { c: p3(Some(c)), d: steady(p3(Some(d))), r }) } else { None }
}

/// `ringTurn(build, faceIndex)`: how far (radians) face `faceIndex` goes round the ring's axis.
pub fn ring_turn(build: Option<&Value>, face_index: usize) -> f64 {
    let Some(build) = build else { return 0.0 };
    let f = build.get("faces").and_then(|f| f.get(face_index));
    let Some(ring) = ring_of_face(f) else { return 0.0 };
    let f = f.unwrap_or(&Value::Null);
    if let Some(range) = f.get("surf").and_then(|s| s.get("range")).filter(|r| jv::truthy(Some(r))) {
        let r = jv::arr(Some(range));
        let g = |i: usize| jv::as_num(r.get(i)).unwrap_or(f64::NAN);
        return js::min(TAU, g(1) - g(0));
    }
    let mesh = build.get("mesh");
    let of = mesh
        .and_then(|m| m.get("triFace"))
        .filter(|x| jv::truthy(Some(x)))
        .or_else(|| build.get("triFace").filter(|x| jv::truthy(Some(x))));
    let Some(of) = of else { return 0.0 };
    let z = if ring.d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let x = unit(cross(z, ring.d));
    let y = cross(ring.d, x);
    let mut angles: Vec<f64> = Vec::new();
    let num = |a: &[Value], k: usize| jv::as_num(a.get(k)).unwrap_or(f64::NAN);
    let (of, idx, pos) = (jv::arr(Some(of)), jv::arr(mesh.and_then(|m| m.get("indices"))), jv::arr(mesh.and_then(|m| m.get("positions"))));
    for (t, tf) in of.iter().enumerate() {
        if jv::as_num(Some(tf)) != Some(face_index as f64) {
            continue;
        }
        for k in 0..3 {
            let v = num(idx, t * 3 + k) * 3.0;
            let b = v as usize;
            let w = sub([num(pos, b), num(pos, b + 1), num(pos, b + 2)], ring.c);
            angles.push(js::atan2(dot(w, y), dot(w, x)));
        }
    }
    if angles.is_empty() {
        return 0.0;
    }
    angles.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let mut gap = angles[0] + TAU - angles[angles.len() - 1];
    for i in 1..angles.len() {
        gap = js::max(gap, angles[i] - angles[i - 1]);
    }
    TAU - gap
}

/// `ringAt(build, origin)`: the ring a torus origin means on this build, or None when the face is gone or is no ring now.
pub fn ring_at(build: Option<&Value>, origin: Option<&Value>) -> Option<Ring> {
    let build = build.filter(|b| jv::truthy(Some(b)))?;
    let origin = origin.filter(|o| jv::is_str(o.get("at"), "torus"))?;
    let rec = tr::find("face", &tr::tables(Some(build)), origin.get("on").unwrap_or(&Value::Null));
    if rec.is_null() { None } else { ring_of_face(Some(&rec)) }
}

/// `ringCandidate(build, faceIndex)`: the ring-center candidate of the face with index `faceIndex`, or None.
pub fn ring_candidate(build: Option<&Value>, face_index: usize) -> Option<Value> {
    let tbl = tr::tables(build);
    let hit = jv::arr(tbl.get("faces")).iter().find(|f| jv::as_num(f.get("index")) == Some(face_index as f64))?;
    let ring = ring_of_face(build.and_then(|b| b.get("faces")).and_then(|f| f.get(face_index)))?;
    if !(ring_turn(build, face_index) > RING_TURN) {
        return None;
    }
    let on = tr::ref_of("face", hit).ok()?;
    Some(jv::obj(vec![
        ("kind", "ring".into()),
        ("p", jv::pt3(ring.c)),
        ("d", jv::pt3(ring.d)),
        ("origin", jv::obj(vec![("at", "torus".into()), ("on", on)])),
    ]))
}

/// `originPoint(build, origin)`: the point (part coordinates) an end's origin means on this build, or None when what it was on is gone.
pub fn origin_point(build: Option<&Value>, origin: Option<&Value>) -> Result<Option<V3>, String> {
    let Some(b) = build.filter(|b| jv::truthy(Some(b))) else { return Ok(None) };
    if origin.is_none_or(Value::is_null) {
        // the JS reads `ref.at` of nothing
        return Err(format!("Cannot read properties of {} (reading 'at')", if origin.is_none() { "undefined" } else { "null" }));
    }
    if origin.is_some_and(|o| jv::is_str(o.get("at"), "torus")) {
        return Ok(ring_at(Some(b), origin).map(|r| r.c));
    }
    let Some(got) = con::place_from_ref(&tr::tables(Some(b)), origin.unwrap_or(&Value::Null))? else { return Ok(None) };
    let place = &got.0;
    if jv::is_str(place.get("kind"), "vertex") { Ok(Some(p3(place.get("p")))) } else { Ok(Some(con::placement(place)?.0)) }
}

/// `originRecord(build, origin)`: the edge or corner record an origin means on this build, or None.
pub fn origin_record(build: Option<&Value>, origin: Option<&Value>) -> Option<Value> {
    let (b, o) = (build.filter(|b| jv::truthy(Some(b)))?, origin.filter(|o| jv::truthy(Some(o)))?);
    let rec = tr::find(jv::s(o, "at"), &tr::tables(Some(b)), o.get("on").unwrap_or(&Value::Null));
    if rec.is_null() { None } else { Some(rec) }
}

/// `rimPoints(edge, n)`: a round edge as points along it (only the arc it has): for measuring the pointer's distance on screen.
pub fn rim_points(edge: &Value, n: usize) -> Vec<V3> {
    let circ = edge.get("circ").unwrap_or(&Value::Null);
    let (c, r) = (p3(circ.get("c")), jv::n(circ, "r"));
    let z = unit(p3(circ.get("n")));
    let h = if z[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let x = unit(cross(h, z));
    let y = cross(z, x);
    let angle = |p: V3| js::atan2(dot(sub(p, c), y), dot(sub(p, c), x));
    let (ea, eb) = (p3(edge.get("a")), p3(edge.get("b")));
    let mut from = 0.0;
    let mut sweep = TAU;
    if js::hypot3(ea[0] - eb[0], ea[1] - eb[1], ea[2] - eb[2]) > 1e-6 * js::max(1.0, r) {
        // an arc: from a to b, the way that passes `at`
        let a = angle(ea);
        let turn = |p: V3| ((angle(p) - a) % TAU + TAU) % TAU;
        let to_b = turn(eb);
        from = a;
        sweep = if turn(p3(edge.get("at"))) <= to_b { to_b } else { to_b - TAU };
    }
    (0..=n)
        .map(|i| {
            let t = from + sweep * (i as f64) / (n as f64);
            [0, 1, 2].map(|k| c[k] + r * (js::cos(t) * x[k] + js::sin(t) * y[k]))
        })
        .collect()
}

/// `originCandidates(build, faceIndex)`: what a joint can sit on around the face with index `faceIndex` of a build: corners,
/// straight-edge middles, round-edge centers. On a round face (a hole's wall) the round edges where it meets a flat face, with that
/// flat face. → [{ kind: 'corner' | 'middle' | 'center', p, face (the flat face's record), origin, rim? }]
pub fn origin_candidates(build: Option<&Value>, face_index: usize) -> Result<Vec<Value>, String> {
    let tbl = tr::tables(build);
    let Some(hit) = jv::arr(tbl.get("faces")).iter().find(|f| jv::as_num(f.get("index")) == Some(face_index as f64)) else {
        return Ok(vec![]);
    };
    let flat = |f: &Value| !f.is_null() && jv::is_str(f.get("type"), "plane") && jv::truthy(f.get("n"));
    let hit_name = hit.get("name").cloned().unwrap_or(Value::Null);
    let flat_across = |e: &Value| -> Option<Value> {
        jv::arr(e.get("faces"))
            .iter()
            .filter(|n| !jv::strict_eq(Some(n), Some(&hit_name)))
            .map(|n| tr::find("face", &tbl, &jv::obj(vec![("name", n.clone()), ("at", e.get("at").cloned().unwrap_or(Value::Null))])))
            .find(|f| flat(f))
    };
    let mut out: Vec<Value> = Vec::new();
    let add = |out: &mut Vec<Value>, kind: &str, face: &Value, at: &str, rec: &Value, rim: Option<Vec<V3>>| -> Result<(), String> {
        let on_ref = tr::ref_of(at, rec)?;
        let Some((place, on)) = con::place_from_ref(&tbl, &jv::obj(vec![("at", at.into()), ("on", on_ref)]))? else { return Ok(()) };
        let p = if jv::is_str(place.get("kind"), "vertex") { p3(place.get("p")) } else { con::placement(&place)?.0 };
        let mut o = jv::obj(vec![
            ("kind", kind.into()),
            ("face", face.clone()),
            ("p", jv::pt3(p)),
            ("origin", jv::obj(vec![("at", at.into()), ("on", on)])),
        ]);
        if let Some(r) = rim {
            jv::set(&mut o, "rim", Value::Array(r.into_iter().map(jv::pt3).collect()));
        }
        out.push(o);
        Ok(())
    };
    let hit_flat = flat(hit);
    let edges: Vec<&Value> = jv::arr(tbl.get("edges"))
        .iter()
        .filter(|e| jv::arr(e.get("faces")).iter().any(|n| jv::strict_eq(Some(n), Some(&hit_name))))
        .collect();
    for e in &edges {
        let face = if hit_flat { Some(hit.clone()) } else { flat_across(e) };
        let Some(face) = face else { continue };
        if jv::truthy(e.get("circ")) {
            add(&mut out, "center", &face, "edge", e, Some(rim_points(e, 64)))?;
        } else if hit_flat && jv::is_str(e.get("type"), "line") {
            add(&mut out, "middle", &face, "edge", e, None)?;
        }
    }
    if hit_flat {
        let ids: Vec<Value> = edges.iter().map(|e| e.get("index").cloned().unwrap_or(Value::Null)).collect();
        for v in jv::arr(tbl.get("vertices")) {
            // a corner of the outline: where two edges of this face meet (a full circle's own seam point is not one)
            let list = jv::arr(v.get("edges"));
            let mine = list
                .iter()
                .enumerate()
                .filter(|(k, i)| {
                    ids.iter().any(|x| jv::strict_eq(Some(x), Some(i)))
                        && list.iter().position(|y| jv::strict_eq(Some(y), Some(i))) == Some(*k)
                })
                .count();
            if mine >= 2 {
                add(&mut out, "corner", hit, "vertex", v, None)?;
            }
        }
    }
    Ok(out)
}

fn seg_px(x: f64, y: f64, a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let k = if l > 0.0 { js::max(0.0, js::min(1.0, ((x - a[0]) * dx + (y - a[1]) * dy) / l)) } else { 0.0 };
    js::hypot2(x - a[0] - k * dx, y - a[1] - k * dy)
}

/// `snapOrigin(candidates, screen, x, y, reach)`: the candidate under the pointer, or None. `screen(p)` → `[x, y]` on screen (or
/// None when behind the eye). A corner or an edge middle is taken near the point itself; a round edge anywhere near its rim or its
/// center. Nearest wins; a corner wins a tie.
pub fn snap_origin(cands: &[Value], screen: &dyn Fn(V3) -> Option<[f64; 2]>, x: f64, y: f64, reach: f64) -> Option<usize> {
    let rank = |k: &str| match k {
        "corner" => 0.0,
        "middle" => 1.0,
        "center" => 2.0,
        _ => f64::NAN,
    };
    let mut best: Option<usize> = None;
    let mut bd = f64::INFINITY;
    for (n, c) in cands.iter().enumerate() {
        let q = screen(p3(c.get("p")));
        let mut d = q.map_or(f64::INFINITY, |q| js::hypot2(q[0] - x, q[1] - y));
        if let Some(rim) = c.get("rim").filter(|r| jv::truthy(Some(r))) {
            let pts: Vec<V3> = jv::arr(Some(rim)).iter().map(|p| p3(Some(p))).collect();
            let mut prev = pts.first().and_then(|p| screen(*p));
            for p in pts.iter().skip(1) {
                let next = screen(*p);
                if let (Some(a), Some(b)) = (prev, next) {
                    d = js::min(d, seg_px(x, y, a, b));
                }
                prev = next;
            }
        }
        let better = d < bd - 0.5 || (d <= bd + 0.5 && best.is_some_and(|b| rank(jv::s(c, "kind")) < rank(jv::s(&cands[b], "kind"))));
        if d <= reach && better {
            best = Some(n);
            bd = d;
        }
    }
    best
}

/// `originEnd(instId, c)`: the joint end for a candidate on instance `instId`: the flat face by name (as a face joint keeps it) and
/// the origin on it.
pub fn origin_end(inst_id: &str, c: &Value) -> Value {
    let n12 = |v: V3| jv::nums(&v.map(|x| js::fixed_num(x, 12)));
    let r9v = |v: V3| jv::nums(&v.map(r9));
    // MW.1756: a ring has no flat face of its own: the plane is only where the ring stood (as for a connector), the origin holds it
    if jv::is_str(c.get("kind"), "ring") {
        let plane = jv::obj(vec![("kind", "fixed".into()), ("o", r9v(p3(c.get("p")))), ("n", n12(p3(c.get("d"))))]);
        return jv::obj(vec![("inst", inst_id.into()), ("plane", plane), ("origin", c.get("origin").cloned().unwrap_or(Value::Null))]);
    }
    let face = c.get("face").unwrap_or(&Value::Null);
    let plane = if jv::truthy(face.get("name")) {
        brep_ref_for_name(&js::string_of(face.get("name")))
    } else {
        jv::obj(vec![("kind", "fixed".into()), ("o", r9v(p3(c.get("p")))), ("n", n12(p3(face.get("n"))))])
    };
    jv::obj(vec![("inst", inst_id.into()), ("plane", plane), ("origin", c.get("origin").cloned().unwrap_or(Value::Null))])
}

/// `readOrigin(raw)`: a file's `origin` (untrusted) → the clean one, or None.
pub fn read_origin(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| jv::truthy(Some(r)))?;
    let at = raw.get("at").and_then(Value::as_str).filter(|a| matches!(*a, "vertex" | "edge" | "torus"))?;
    let on = tr::clean_ref(if at == "torus" { "face" } else { at }, raw.get("on"));
    if on.is_null() { None } else { Some(jv::obj(vec![("at", at.into()), ("on", on)])) }
}
