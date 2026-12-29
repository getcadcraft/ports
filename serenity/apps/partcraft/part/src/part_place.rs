//! part-place.js (0.17.0) — 0.16 MW.1810: where a linked body, sketch or plane sits in this part. The rigid-move sums are
//! import-place.js's (`import_place.rs`); nothing here mirrors.
//!
//! `partLink.place = { move: [x, y, z], turn: [rx, ry, rz], onto?: { point?, plane?, flip? }, last?: { r, t } }`.

use crate::import_place::{self as ip, Place};
use crate::mesh_import::{decode_mesh, encode_mesh_tol};
use crate::vec::{self as v, V3};
use crate::{js, jv};
use serde_json::{Map, Value, json};

fn p3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn r_fixed(x: f64, d: usize) -> f64 {
    let y = js::fixed_num(x, d);
    if y == 0.0 || y.is_nan() { 0.0 } else { y }
}
fn near(a: V3, b: V3) -> bool {
    js::hypot3(a[0] - b[0], a[1] - b[1], a[2] - b[2]) < 1e-7
}

/// `basicPlace(place)`: the typed move and turn alone.
pub fn basic_place(place: Option<&Value>) -> Place {
    let tn = place.and_then(|p| p.get("turn")).filter(|t| jv::truthy(Some(t)));
    let mv = place.and_then(|p| p.get("move")).filter(|t| jv::truthy(Some(t)));
    Place { r: ip::from_angles(tn.map_or([0.0; 3], |t| p3(Some(t)))), t: mv.map_or([0.0; 3], |m| p3(Some(m))) }
}
/// `lastOf(place)`.
pub fn last_of(place: Option<&Value>) -> Place {
    if let Some(l) = place.and_then(|p| p.get("last")).filter(|l| jv::truthy(Some(l))) {
        return Place::from_json(l).unwrap_or_else(ip::no_place);
    }
    match place {
        Some(p) if !jv::truthy(p.get("onto")) => basic_place(Some(p)),
        _ => ip::no_place(),
    }
}

/// What a build worked out for the references of a place: `{ point, plane: { o, n } }`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Built {
    pub point: Option<V3>,
    pub plane: Option<(V3, V3)>,
}

/// `placeFrom(place, built)`: where a link's place puts it, `built`: the references as built now.
pub fn place_from(place: Option<&Value>, built: &Built) -> Place {
    let base = basic_place(place);
    let Some(onto) = place.and_then(|p| p.get("onto")).filter(|o| jv::truthy(Some(o))) else { return base };
    let n = built.plane.map(|(_, n)| v::norm(n));
    let mut r0 = match n {
        Some(n) => ip::turn_onto([0.0, 1.0, 0.0], n),
        None => ip::no_place().r,
    };
    if onto.get("flip").is_some_and(|f| jv::truthy(Some(f))) {
        r0 = ip::compose(&Place { r: r0, t: [0.0; 3] }, &Place { r: ip::from_angles([180.0, 0.0, 0.0]), t: [0.0; 3] }).r;
    }
    let mut o = match (built.point, n, built.plane) {
        (Some(p), _, _) => p,
        (None, Some(n), Some((po, _))) => v::mul(n, v::dot(po, n)),
        _ => [0.0; 3],
    };
    if let (Some(n), Some(_), Some((po, _))) = (n, built.point, built.plane) {
        o = v::sub(o, v::mul(n, v::dot(v::sub(o, po), n)));
    }
    let t = v::add(o, base.t).map(|x| if x.abs() < 1e-12 { 0.0 } else { x });
    Place { r: ip::compose(&Place { r: base.r, t: [0.0; 3] }, &Place { r: r0, t: [0.0; 3] }).r, t }
}
/// `placeMatrix(place, built)`.
pub fn place_matrix(place: Option<&Value>, built: &Built) -> [f64; 16] {
    ip::matrix4(&place_from(place, built))
}
/// `between(from, to)`: the move that takes what stands at `from` to `to`.
pub fn between(from: Option<&Place>, to: &Place) -> Place {
    ip::compose(to, &ip::inverse(&from.copied().unwrap_or_else(ip::no_place)))
}
/// `samePlace(a, b)`.
pub fn same_place(a: Option<&Place>, b: Option<&Place>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a.r.iter().zip(b.r.iter()).all(|(x, y)| (x - y).abs() < 1e-10) && a.t.iter().zip(b.t.iter()).all(|(x, y)| (x - y).abs() < 1e-8)
        }
        _ => false,
    }
}

// ---------------------------------------------------------------- geometry

fn point_json(p: &Place, q: &Value) -> Value {
    jv::pt3(ip::point(Some(p), p3(Some(q))))
}
fn dir_json(p: &Place, q: &Value) -> Value {
    jv::pt3(ip::direction(Some(p), p3(Some(q))))
}
fn is_v3(x: Option<&Value>) -> bool {
    x.and_then(Value::as_array).is_some_and(|a| a.len() == 3)
}

/// `moveSurface(s, p)`: a surface or curve record moved: points by the whole move, directions by the turn.
pub fn move_surface(s: &Value, p: &Place) -> Value {
    if !jv::truthy(Some(s)) || ip::is_zero(Some(p)) {
        return s.clone();
    }
    let mut out = s.clone();
    for k in ["o", "c"] {
        if is_v3(s.get(k)) {
            jv::set(&mut out, k, point_json(p, &s[k]));
        }
    }
    for k in ["d", "n", "x", "y"] {
        if is_v3(s.get(k)) {
            jv::set(&mut out, k, dir_json(p, &s[k]));
        }
    }
    if jv::truthy(s.get("curve")) {
        jv::set(&mut out, "curve", move_surface(&s["curve"], p));
    }
    if let Some(pp) = s.get("P").and_then(Value::as_array).filter(|a| a.len() % 3 == 0) {
        let mut flat: Vec<Value> = Vec::new();
        for c in pp.chunks(3) {
            let q = ip::point(
                Some(p),
                [
                    jv::as_num(c.first()).unwrap_or(f64::NAN),
                    jv::as_num(c.get(1)).unwrap_or(f64::NAN),
                    jv::as_num(c.get(2)).unwrap_or(f64::NAN),
                ],
            );
            flat.extend(q.iter().map(|x| jv::num(*x)));
        }
        jv::set(&mut out, "P", Value::Array(flat));
    }
    out
}

/// `moveMeshData(mesh, p)`: a kept mesh (encodeMesh) moved: the same corners, triangles and surface numbers.
pub fn move_mesh_data(mesh: &Value, p: &Place) -> Result<Value, crate::mesh_import::MeshError> {
    if ip::is_zero(Some(p)) {
        return Ok(mesh.clone());
    }
    let m = decode_mesh(mesh)?;
    let mut positions: Vec<f64> = Vec::with_capacity(m.positions.len());
    for c in m.positions.chunks(3) {
        let q = ip::point(Some(p), [c[0], c.get(1).copied().unwrap_or(f64::NAN), c.get(2).copied().unwrap_or(f64::NAN)]);
        positions.extend_from_slice(&q);
    }
    let moved: Option<(Vec<Value>, Vec<i64>)> = m.round.as_ref().map(|(s, f)| (s.iter().map(|x| move_surface(x, p)).collect(), f.clone()));
    Ok(encode_mesh_tol(&positions, &m.indices, moved.as_ref().map(|(s, f)| (s.as_slice(), f.as_slice())), m.tol.unwrap_or(0.0)))
}

/// `moveLref(lref, p)`: the linked faces and curves of a reference body (part-refs.js), moved.
pub fn move_lref(lref: &Value, p: &Place) -> Result<Value, crate::mesh_import::MeshError> {
    if ip::is_zero(Some(p)) {
        return Ok(lref.clone());
    }
    let mut out = lref.clone();
    let mut faces = Vec::new();
    for f in jv::arr(lref.get("faces")) {
        let mut g = f.clone();
        jv::set(&mut g, "s", move_surface(f.get("s").unwrap_or(&Value::Null), p));
        jv::set(&mut g, "mesh", move_mesh_data(f.get("mesh").unwrap_or(&Value::Null), p)?);
        faces.push(g);
    }
    let curves: Vec<Value> = jv::arr(lref.get("curves"))
        .iter()
        .map(|c| {
            let mut g = c.clone();
            for k in ["a", "b", "at"] {
                jv::set(&mut g, k, point_json(p, c.get(k).unwrap_or(&Value::Null)));
            }
            jv::set(&mut g, "pts", Value::Array(jv::arr(c.get("pts")).iter().map(|q| point_json(p, q)).collect()));
            if let Some(ci) = c.get("circ").filter(|x| jv::truthy(Some(x))) {
                jv::set(&mut g, "circ", json!({"c": point_json(p, &ci["c"]), "n": dir_json(p, &ci["n"]), "r": ci.get("r")}));
            }
            g
        })
        .collect();
    jv::set(&mut out, "faces", Value::Array(faces));
    jv::set(&mut out, "curves", Value::Array(curves));
    Ok(out)
}

/// `moveItem(kind, x, p)`: a sketch ('s'), plane ('p'), axis ('a') or point ('t') as part-links.js reads it, moved.
pub fn move_item(kind: &str, x: &Value, p: &Place) -> Value {
    if ip::is_zero(Some(p)) || jv::truthy(x.get("why")) {
        return x.clone();
    }
    let mut o = x.clone();
    match kind {
        "p" => {
            jv::set(&mut o, "o", point_json(p, &x["o"]));
            jv::set(&mut o, "n", dir_json(p, &x["n"]));
        }
        "a" => {
            jv::set(&mut o, "o", point_json(p, &x["o"]));
            jv::set(&mut o, "d", dir_json(p, &x["d"]));
        }
        "t" => jv::set(&mut o, "at", point_json(p, &x["at"])),
        _ => {
            let f = x.get("frame").unwrap_or(&Value::Null);
            let mut fr = f.clone();
            jv::set(&mut fr, "o", point_json(p, &f["o"]));
            for k in ["x", "y", "n"] {
                jv::set(&mut fr, k, dir_json(p, &f[k]));
            }
            jv::set(&mut o, "frame", fr);
        }
    }
    o
}

fn round_v(a: V3, d: usize) -> Value {
    Value::Array(a.iter().map(|x| jv::num(r_fixed(*x, d))).collect())
}

/// `sketchPlane(frame, planeId, planeStep)`: where a sketch of this frame stands: on the linked plane when that plane gives the
/// very same frame, else on a fixed one.
pub fn sketch_plane(frame: &v::Frame, plane_id: Option<&str>, plane_step: Option<&Value>) -> Value {
    if let Some(r) = plane_step.and_then(|s| s.get("planes")).and_then(|p| p.get(0)).filter(|r| jv::truthy(Some(r))) {
        let g = v::frame_for(p3(r.get("n")), p3(r.get("o")));
        if near(g.o, frame.o) && near(g.x, frame.x) && near(g.n, frame.n) {
            return json!({"kind": "ref", "feature": plane_id});
        }
    }
    let g = v::frame_for(frame.n, frame.o);
    if near(g.o, frame.o) && near(g.x, frame.x) {
        json!({"kind": "fixed", "o": round_v(frame.o, 9), "n": round_v(frame.n, 12)})
    } else {
        json!({"kind": "fixed", "o": round_v(frame.o, 9), "n": round_v(frame.n, 12), "x": round_v(frame.x, 12)})
    }
}

/// `V.fixedFrame(ref)`.
fn fixed_frame(r: &Value) -> v::Frame {
    if !jv::truthy(r.get("x")) {
        return v::frame_for(p3(r.get("n")), p3(r.get("o")));
    }
    let n = v::norm(p3(r.get("n")));
    let rx = p3(r.get("x"));
    let x = v::norm(v::sub(rx, v::mul(n, v::dot(rx, n))));
    v::Frame { o: p3(r.get("o")), x, y: v::cross(n, x), n }
}

/// `moveLayout(part, link, p)`: the linked steps of one layout link, moved by `p` from where they stand. `link_id` names the
/// link in `part.layoutLinks`; `link.map.on` keeps which linked plane a sketch belongs on.
pub fn move_layout(part: &mut Value, link_id: &str, p: &Place) {
    if ip::is_zero(Some(p)) {
        return;
    }
    let feats: Vec<Value> = jv::arr(part.get("features")).to_vec();
    let on_map: Value = part
        .get("layoutLinks")
        .and_then(Value::as_array)
        .and_then(|l| l.iter().find(|x| jv::is_str(x.get("id"), link_id)))
        .and_then(|l| l.get("map"))
        .and_then(|m| m.get("on"))
        .cloned()
        .unwrap_or(Value::Null);
    let by_id = |id: &str| feats.iter().find(|f| jv::is_str(f.get("id"), id));
    // sketches first read where they stand, before their planes move
    let mut sketches: Vec<(String, Option<String>, v::Frame)> = Vec::new();
    for f in feats.iter().filter(|f| jv::is_str(f.get("linked"), link_id)) {
        if !jv::is_str(f.get("type"), "sketch") || !jv::truthy(f.get("plane")) {
            continue;
        }
        let pl = &f["plane"];
        let on: Option<String> = if jv::is_str(pl.get("kind"), "ref") {
            pl.get("feature").and_then(Value::as_str).map(str::to_string)
        } else {
            on_map.get(js::str_of(f.get("id"))).and_then(Value::as_str).map(str::to_string)
        };
        let frame = if jv::is_str(pl.get("kind"), "ref") {
            by_id(&js::str_of(pl.get("feature")))
                .and_then(|g| g.get("planes"))
                .and_then(|ps| ps.get(0))
                .filter(|r| jv::truthy(Some(r)))
                .map(|r| v::frame_for(p3(r.get("n")), p3(r.get("o"))))
        } else if jv::is_str(pl.get("kind"), "fixed") {
            Some(fixed_frame(pl))
        } else {
            v::base_plane(&js::str_of(pl.get("name")))
        };
        if let Some(fr) = frame {
            let moved = move_item("s", &json!({"frame": fr.to_json()}), p);
            sketches.push((js::str_of(f.get("id")), on, v::Frame::from_json(&moved["frame"])));
        }
    }
    if let Some(fs) = part.get_mut("features").and_then(Value::as_array_mut) {
        for f in fs.iter_mut().filter(|f| jv::is_str(f.get("linked"), link_id)) {
            let ty = js::str_of(f.get("type"));
            if ty == "plane" {
                if let Some(first) = f.get("planes").and_then(|a| a.get(0)).filter(|r| jv::truthy(Some(r))).cloned() {
                    let o = ip::point(Some(p), p3(first.get("o")));
                    let n = ip::direction(Some(p), p3(first.get("n")));
                    jv::set(f, "planes", json!([{"kind": "fixed", "o": round_v(o, 9), "n": round_v(n, 12)}]));
                }
            }
            if ty == "axis" {
                let (o, d) = (ip::point(Some(p), p3(f.get("o"))), ip::direction(Some(p), p3(f.get("d"))));
                jv::set(f, "o", round_v(o, 9));
                jv::set(f, "d", round_v(d, 12));
            }
            if ty == "point" && jv::truthy(f.get("p")) {
                let q = ip::point(Some(p), p3(f.get("p")));
                jv::set(f, "p", round_v(q, 9));
            }
        }
    }
    let plane_of = |part: &Value, id: &str| {
        part.get("features").and_then(Value::as_array).and_then(|a| a.iter().find(|f| jv::is_str(f.get("id"), id))).cloned()
    };
    for (fid, on, frame) in sketches {
        let step = on.as_deref().and_then(|o| plane_of(part, o));
        let np = sketch_plane(&frame, on.as_deref(), step.as_ref());
        if let Some(f) =
            part.get_mut("features").and_then(Value::as_array_mut).and_then(|a| a.iter_mut().find(|f| jv::is_str(f.get("id"), &fid)))
        {
            jv::set(f, "plane", np);
        }
        if let Some(on) = on {
            if let Some(l) = part
                .get_mut("layoutLinks")
                .and_then(Value::as_array_mut)
                .and_then(|a| a.iter_mut().find(|x| jv::is_str(x.get("id"), link_id)))
            {
                if !l.get("map").is_some_and(Value::is_object) {
                    jv::set(l, "map", json!({}));
                }
                if let Some(m) = l.get_mut("map") {
                    if !m.get("on").is_some_and(|o| jv::truthy(Some(o))) {
                        jv::set(m, "on", json!({}));
                    }
                    if let Some(o) = m.get_mut("on") {
                        jv::set(o, &fid, on.into());
                    }
                }
            }
        }
    }
}

/// What a build worked out for one link: `placed.set(id, { last, lost })`.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub last: Place,
    pub lost: bool,
}

/// `takePlaced(part, placed)`: what a build worked out for links on a point or plane (kernel.js `placeLinks`), put into the page's part.
pub fn take_placed(part: &mut Value, placed: &[(String, Placed)]) {
    for (id, got) in placed {
        let step_idx = part.get("features").and_then(Value::as_array).and_then(|a| a.iter().position(|f| jv::is_str(f.get("id"), id)));
        if let Some(i) = step_idx {
            let has = part["features"][i].get("partLink").and_then(|l| l.get("place")).is_some_and(|p| jv::truthy(Some(p)));
            if has {
                if let Some(pl) = part["features"][i]["partLink"].get_mut("place") {
                    jv::del(pl, "built");
                    jv::del(pl, "builtLost");
                    if !got.lost {
                        jv::set(pl, "last", got.last.to_json());
                    }
                }
                continue;
            }
        }
        let li = part.get("layoutLinks").and_then(Value::as_array).and_then(|a| a.iter().position(|l| jv::is_str(l.get("id"), id)));
        let Some(li) = li else { continue };
        let pl = part["layoutLinks"][li]["partLink"].get("place").cloned();
        if pl.is_none() || got.lost {
            continue;
        }
        let was = last_of(pl.as_ref());
        if !same_place(Some(&got.last), Some(&was)) {
            let mv = between(Some(&was), &got.last);
            move_layout(part, id, &mv);
        }
        if let Some(p) = part["layoutLinks"][li]["partLink"].get_mut("place") {
            jv::set(p, "last", got.last.to_json());
        }
    }
}

// ---------------------------------------------------------------- setting a place (the window and the assistant)

/// `itemOf(part, id)`: the link step (`Ok(feature index)`) or layout link (`Err(layout index)`) of an id.
pub fn item_of(part: &Value, id: &str) -> Option<Result<usize, usize>> {
    if let Some(i) = jv::arr(part.get("features")).iter().position(|f| jv::is_str(f.get("id"), id) && jv::truthy(f.get("partLink"))) {
        return Some(Ok(i));
    }
    jv::arr(part.get("layoutLinks")).iter().position(|l| jv::is_str(l.get("id"), id)).map(Err)
}
fn item_val<'a>(part: &'a Value, it: Result<usize, usize>) -> &'a Value {
    match it {
        Ok(i) => &part["features"][i],
        Err(i) => &part["layoutLinks"][i],
    }
}
/// `setOf(part, id)`: the items linked in one go (they are placed together).
pub fn set_of(part: &Value, id: &str) -> Vec<String> {
    let Some(it) = item_of(part, id) else { return Vec::new() };
    let set = item_val(part, it)["partLink"].get("set").filter(|s| jv::truthy(Some(s)));
    let Some(set) = set else { return vec![id.to_string()] };
    let mut out: Vec<String> = jv::arr(part.get("features"))
        .iter()
        .filter(|f| f.get("partLink").and_then(|l| l.get("set")) == Some(set))
        .map(|f| js::str_of(f.get("id")))
        .collect();
    out.extend(
        jv::arr(part.get("layoutLinks"))
            .iter()
            .filter(|l| l.get("partLink").and_then(|x| x.get("set")) == Some(set))
            .map(|l| js::str_of(l.get("id"))),
    );
    out
}
/// `startOf(part, ids)`: where in the history the items begin: what they are put on has to be earlier.
pub fn start_of(part: &Value, ids: &[String]) -> usize {
    let fs = jv::arr(part.get("features"));
    fs.iter()
        .position(|f| {
            ids.contains(&js::str_of(f.get("id"))) || f.get("linked").and_then(Value::as_str).is_some_and(|l| ids.iter().any(|i| i == l))
        })
        .unwrap_or(fs.len())
}
/// `laterStep(part, place, at)`: the first step a place leans on that does not come before history position `at`, or None.
pub fn later_step<'a>(part: &'a Value, place: &Value, at: usize) -> Option<&'a Value> {
    fn walk(r: &Value, need: &mut std::collections::HashSet<String>) {
        if !r.is_object() {
            return;
        }
        if let Some(f) = r.get("feature").and_then(Value::as_str) {
            need.insert(f.to_string());
        }
        if let Some(s) = r.get("sketch").and_then(Value::as_str) {
            need.insert(s.to_string());
        }
        let mut names: Vec<&Value> = vec![r.get("name").unwrap_or(&Value::Null)];
        if let Some(a) = r.get("faces").and_then(Value::as_array) {
            names.extend(a.iter());
        }
        for n in names {
            if let Some(s) = n.as_str() {
                let b = s.as_bytes();
                let mut i = 0;
                while i < b.len() {
                    if b[i] == b'f' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
                        let mut j = i + 1;
                        while j < b.len() && b[j].is_ascii_digit() {
                            j += 1;
                        }
                        need.insert(s[i..j].to_string());
                        i = j;
                    } else {
                        i += 1;
                    }
                }
            }
        }
        if let Some(e) = r.get("edge") {
            walk(e, need);
        }
        if let Some(f) = r.get("face") {
            walk(f, need);
        }
    }
    let mut need = std::collections::HashSet::new();
    if let Some(o) = place.get("onto") {
        if let Some(p) = o.get("point") {
            walk(p, &mut need);
        }
        if let Some(p) = o.get("plane") {
            walk(p, &mut need);
        }
    }
    jv::arr(part.get("features")).iter().enumerate().find(|(i, f)| need.contains(&js::str_of(f.get("id"))) && *i >= at).map(|(_, f)| f)
}

/// `applyPlace(part, ids, raw)`: put the items `ids` at `raw` (None or all zero: where the other file has them).
pub fn apply_place(part: &mut Value, ids: &[String], raw: Option<&Value>) {
    let clean = raw.filter(|r| jv::truthy(Some(r))).and_then(|r| {
        crate::part_links_read::read_place(Some(&json!({"move": r.get("move"), "turn": r.get("turn"), "onto": r.get("onto")})))
    });
    for id in ids {
        let Some(it) = item_of(part, id) else { continue };
        let layout = it.is_err();
        let place_now = item_val(part, it)["partLink"].get("place").cloned();
        let was = match &place_now {
            Some(p) if jv::truthy(Some(p)) => last_of(Some(p)),
            _ => ip::no_place(),
        };
        let to = clean.as_ref().filter(|c| !jv::truthy(c.get("onto"))).map(|c| basic_place(Some(c)));
        if layout && !clean.as_ref().is_some_and(|c| jv::truthy(c.get("onto"))) {
            let mv = between(Some(&was), &to.unwrap_or_else(ip::no_place));
            move_layout(part, id, &mv);
        }
        let item = match it {
            Ok(i) => &mut part["features"][i],
            Err(i) => &mut part["layoutLinks"][i],
        };
        match &clean {
            Some(c) => {
                let mut pc = c.clone();
                jv::set(&mut pc, "last", to.unwrap_or(was).to_json());
                if let Some(l) = item.get_mut("partLink") {
                    jv::set(l, "place", pc);
                }
            }
            None => {
                if let Some(l) = item.get_mut("partLink") {
                    jv::del(l, "place");
                }
            }
        }
    }
}

/// `usesLinkPlace(part)`: every link of the part that has a place, as the file version asks.
pub fn uses_link_place(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| f.get("partLink").and_then(|l| l.get("place")).is_some_and(|p| jv::truthy(Some(p))))
        || jv::arr(part.get("layoutLinks"))
            .iter()
            .any(|l| l.get("partLink").and_then(|x| x.get("place")).is_some_and(|p| jv::truthy(Some(p))))
}
