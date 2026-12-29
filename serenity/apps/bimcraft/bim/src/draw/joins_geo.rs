//! joins-model.js, the half that stands on meshes: do two bodies meet (`meet`, `bodyIn`, `grow`), the joins to make (`addJoins`,
//! `touchingPairs`), the openings a join cuts into its loser (`cutLoser`, `layerShares`, `meshBody`), reading them back (`joinOpenings`,
//! `joinCuts`, `withJoinCuts`) and the sync that makes them again where something they depend on changed (`signature`, `syncJoins`,
//! `unsyncJoins`, `followJoins`). The boolean engine is `cc_io_ifc::geo` on the manifold port.

use std::collections::{HashMap, HashSet};

use cc_io_ifc::geo::mesh::Mesh;
use cc_io_ifc::model::{Id, id_key};

use crate::api::{JsErr, R};
use crate::draw::cutters_geo::{CutVolume, HostLayer, bnd, bool_, has_manifold, layers_of_host, mesh_body, mesh_of_tris, world_tris};
use crate::draw::joins_model::{
    JOIN_DEDUCT_PSET, JOIN_OPEN_PSET, JOIN_TYPE, Join, JoinElement, allowed, join_elements, loser_of, read_joins, same_pair, write_joins,
};
use crate::draw::joins_read::{any_join, default_winner, frame_of_element, has_cutters, restore_quantities, take_quantities};
use crate::draw::m;
use crate::draw::tr;
use crate::draw::writer::{W, key_err, round_d, row};
use crate::util::{apply4, inv4};
use crate::wapi::{JV, P};
use cc_io_ifc::value::JsStr;

type V3 = [f64; 3];
const TINY: f64 = 1000.0; // mm³: less than this is no overlap
const I4: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn word(key: &str) -> String {
    match tr::CATALOG_0170.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        _ => tr::t0(key),
    }
}

// ---------------------------------------------------------------------------------------------------------------- meshes
/// `bodyIn(w, id, I)`: the element's body as it stands (openings included) in the axes I leads into (mm).
pub fn body_in(w: &mut W<'_>, id: Id, inv: &[f64; 16]) -> R<Mesh> {
    let tris: Vec<[V3; 3]> = world_tris(w, id)?.iter().map(|t| t.map(|p| apply4(inv, p[0], p[1], p[2]))).collect();
    Ok(mesh_of_tris(&tris))
}
fn rk(v: f64) -> String {
    crate::js::num_str(m::round(v * 100.0))
}
/// `grow(mesh, by)`: the mesh with every corner pushed out `by` mm along the faces that meet there (a prism grows by `by` all round).
pub fn grow(mesh: &Mesh, by: f64) -> Mesh {
    let p = &mesh.pos;
    let at = |i: usize, k: usize| p.get(3 * i + k).copied().unwrap_or(f64::NAN);
    let key = |i: usize| format!("{},{},{}", rk(at(i, 0)), rk(at(i, 1)), rk(at(i, 2)));
    let mut dirs: HashMap<String, Vec<(String, V3)>> = HashMap::new();
    let mut t = 0;
    while t + 2 < mesh.idx.len() {
        let (a, b, c) = (mesh.idx[t] as usize, mesh.idx[t + 1] as usize, mesh.idx[t + 2] as usize);
        t += 3;
        let u = [at(b, 0) - at(a, 0), at(b, 1) - at(a, 1), at(b, 2) - at(a, 2)];
        let v = [at(c, 0) - at(a, 0), at(c, 1) - at(a, 1), at(c, 2) - at(a, 2)];
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = m::hypot3(n[0], n[1], n[2]);
        if !(len > 1e-9) {
            continue;
        }
        let unit = [n[0] / len, n[1] / len, n[2] / len];
        let dk = format!("{},{},{}", rk(unit[0]), rk(unit[1]), rk(unit[2]));
        for i in [a, b, c] {
            let list = dirs.entry(key(i)).or_default();
            match list.iter_mut().find(|e| e.0 == dk) {
                Some(e) => e.1 = unit,
                None => list.push((dk.clone(), unit)),
            }
        }
    }
    let mut tris: Vec<[V3; 3]> = Vec::new();
    let mut t = 0;
    while t + 2 < mesh.idx.len() {
        let mut tri = [[0.0; 3]; 3];
        for (j, slot) in tri.iter_mut().enumerate() {
            let i = mesh.idx[t + j] as usize;
            let mut q = [at(i, 0), at(i, 1), at(i, 2)];
            if let Some(d) = dirs.get(&key(i)) {
                for (_, n) in d {
                    for k in 0..3 {
                        q[k] += n[k] * by;
                    }
                }
            }
            *slot = q;
        }
        tris.push(tri);
        t += 3;
    }
    mesh_of_tris(&tris)
}
fn boxes_meet(a: Option<(V3, V3)>, b: Option<(V3, V3)>, slack: f64) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (0..3).all(|k| a.0[k] <= b.1[k] + slack && b.0[k] <= a.1[k] + slack),
        _ => false,
    }
}
/// `meet(w, x, y, cache)`: do the two bodies overlap or touch (within 1 mm)? `cache` keeps each element's world mesh.
pub fn meet(w: &mut W<'_>, x: &JoinElement, y: &JoinElement, cache: &mut HashMap<u64, Mesh>) -> R<bool> {
    for e in [x, y] {
        if !cache.contains_key(&id_key(e.id)) {
            let b = body_in(w, e.id, &I4)?;
            cache.insert(id_key(e.id), b);
        }
    }
    let (Some(a), Some(b)) = (cache.get(&id_key(x.id)), cache.get(&id_key(y.id))) else { return Ok(false) };
    if a.is_empty() || b.is_empty() || !boxes_meet(bnd(a), bnd(b), 1.0) {
        return Ok(false);
    }
    if !has_manifold() {
        return Ok(true);
    }
    let r = bool_("INTERSECTION", a, &grow(b, 1.0));
    Ok(match r {
        None => true,
        Some(r) => !r.is_empty() && r.volume().abs() > 1.0,
    })
}

// ---------------------------------------------------------------------------------------------------------------- changes
fn index_of(list: &[JoinElement], guid: &str) -> Option<usize> {
    list.iter().position(|e| e.guid == guid)
}
/// `addJoins(w, pairs)` → (made, refused keys); throws the first reason when none could be made
pub fn add_joins(w: &mut W<'_>, pairs: &[(String, String)]) -> R<(usize, Vec<String>)> {
    let e = join_elements(w)?;
    let mut list = read_joins(w)?;
    let mut cache: HashMap<u64, Mesh> = HashMap::new();
    let pr = crate::draw::cut_priority::read_cut_priorities(w, 0.0)?;
    let mut refused: Vec<String> = Vec::new();
    let mut made = 0usize;
    for (a, b) in pairs {
        let x = index_of(&e, a).and_then(|i| e.get(i));
        let y = index_of(&e, b).and_then(|i| e.get(i));
        if let Err(k) = allowed(x, y) {
            refused.push(k.to_string());
            continue;
        }
        let (Some(x), Some(y)) = (x, y) else { continue };
        if list.iter().any(|j| same_pair(j, a, b)) {
            refused.push("joins.err.already".into());
            continue;
        }
        if !meet(w, x, y, &mut cache)? {
            refused.push("joins.err.apart".into());
            continue;
        }
        let wins = if default_winner(w, x, y, Some(&pr))? { y.guid.clone() } else { x.guid.clone() };
        list.push(Join { a: a.clone(), b: b.clone(), wins });
        made += 1;
    }
    if made == 0 {
        return Err(key_err(refused.first().map_or("joins.err.none", String::as_str)));
    }
    write_joins(w, &list)?;
    Ok((made, refused))
}
/// `touchingPairs(w, guids)`: each of these with everything that meets it, can be joined to it and is not yet.
pub fn touching_pairs(w: &mut W<'_>, guids: &[String]) -> R<Vec<(String, String)>> {
    let e = join_elements(w)?;
    let list = read_joins(w)?;
    let mut cache: HashMap<u64, Mesh> = HashMap::new();
    let mut out: Vec<(String, String)> = Vec::new();
    for a in guids {
        let Some(x) = index_of(&e, a).and_then(|i| e.get(i)) else { continue };
        for y in &e {
            if allowed(Some(x), Some(y)).is_err() {
                continue;
            }
            let probe = |p: &str, q: &str| (p == a && q == y.guid) || (p == y.guid && q == a);
            if list.iter().any(|j| same_pair(j, a, &y.guid)) || out.iter().any(|(p, q)| probe(p, q)) {
                continue;
            }
            if meet(w, x, y, &mut cache)? {
                out.push((a.clone(), y.guid.clone()));
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------- reading the openings
/// One join opening in the file (`joinOpenings`).
#[derive(Clone, Debug, PartialEq)]
pub struct JoinOpening {
    pub id: Id,
    pub host: Option<Id>,
    pub winner: String,
    pub loser: String,
    pub volume: f64,
    pub area: f64,
    pub layers: Vec<f64>,
    pub key: String,
}
fn s_or(ps: &HashMap<String, P>, k: &str) -> String {
    ps.get(k).filter(|p| p.truthy()).map(P::string).unwrap_or_default()
}
fn n_or0(ps: &HashMap<String, P>, k: &str) -> f64 {
    ps.get(k).filter(|p| p.truthy()).map_or(0.0, P::number)
}
/// `joinOpenings(w)`
pub fn join_openings(w: &mut W<'_>) -> R<Vec<JoinOpening>> {
    let mut all: Vec<Id> = Vec::new();
    for id in w.ids("IFCOPENINGELEMENT") {
        if w.line(id)?.is_some_and(|l| l.a("ObjectType").val_str().as_deref() == Some(JOIN_TYPE)) {
            all.push(id);
        }
    }
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let h = w.host_index()?;
    let mut out = Vec::new();
    for id in all {
        let ps = w.read_pset(id, JOIN_OPEN_PSET)?.unwrap_or_default();
        out.push(JoinOpening {
            id,
            host: h.void_host.get(&id_key(id)).copied(),
            winner: s_or(&ps, "Winner"),
            loser: s_or(&ps, "Element"),
            volume: n_or0(&ps, "Volume"),
            area: n_or0(&ps, "Area"),
            layers: s_or(&ps, "Layers").split(',').filter(|x| !x.is_empty()).map(|x| P::s(x).number()).collect(),
            key: s_or(&ps, "Key"),
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------- the sync
fn proj_pairs(w: &W<'_>) -> R<Vec<(Id, Id)>> {
    let mut out: Vec<(Id, Id)> = Vec::new();
    for rid in w.ids("IFCRELPROJECTSELEMENT") {
        let r = w.must(rid)?;
        if let (Some(host), Some(f)) = (r.a("RelatingElement").href(), r.a("RelatedFeatureElement").href()) {
            match out.iter_mut().find(|e| id_key(e.0) == id_key(f)) {
                Some(e) => e.1 = host,
                None => out.push((f, host)),
            }
        }
    }
    Ok(out)
}
fn type_code(up: &str) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for b in up.bytes() {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}
fn walk(w: &W<'_>, v: &JV, depth: u32, out: &mut Vec<String>) {
    if depth > 40 {
        out.push("-".into());
        return;
    }
    let prim = |p: &P, out: &mut Vec<String>| match p {
        P::Num(n) => out.push(crate::js::num_str(m::round(n * 1e5))),
        P::Str(s) => out.push(match s {
            JsStr::Utf8(t) => t.to_string(),
            other => other.lossy().to_string(),
        }),
        P::Bool(b) => out.push(b.to_string()),
        P::Arr(a) => {
            out.push("[".into());
            for x in a {
                match x {
                    P::Num(n) => out.push(crate::js::num_str(m::round(n * 1e5))),
                    other => out.push(other.string()),
                }
            }
            out.push("]".into());
        }
        P::Undef | P::Null => out.push("-".into()),
        P::Obj => out.push("-".into()),
    };
    match v {
        JV::Null | JV::Derived => out.push("-".into()),
        JV::L(items) => {
            out.push("[".into());
            for x in items {
                walk(w, x, depth + 1, out);
            }
            out.push("]".into());
        }
        JV::Num(n) => out.push(crate::js::num_str(m::round(n * 1e5))),
        JV::Str(s) => out.push(s.lossy().to_string()),
        JV::Bool(b) => out.push(b.to_string()),
        JV::T(t) => prim(&t.v, out),
        JV::H(id) => match w.line(*id) {
            Ok(Some(l)) => {
                out.push(crate::js::num_str(m::round(f64::from(type_code(&l.up)) * 1e5)));
                for (k, x) in &l.attrs {
                    if &**k != "expressID" && &**k != "ContextOfItems" && &**k != "OwnerHistory" {
                        walk(w, x, depth + 1, out);
                    }
                }
            }
            _ => out.push("-".into()),
        },
    }
}
/// `signature(w, id, H)`: everything about an element that its cut depends on, as text.
fn signature(w: &mut W<'_>, id: Id, voids: &HashMap<u64, Vec<Id>>, projs: &[(Id, Id)]) -> R<String> {
    let mut out: Vec<String> = Vec::new();
    let mut one = |w: &mut W<'_>, e: Id, out: &mut Vec<String>| -> R<()> {
        let l = w.must(e)?;
        out.push(frame_of_element(w, e)?.iter().map(|x| rk(*x)).collect::<Vec<_>>().join(","));
        let reps = match l.a("Representation").href() {
            Some(r) => w.line(r)?.and_then(|s| s.get("Representations").cloned()),
            None => None,
        };
        match reps {
            Some(v) => walk(w, &v, 0, out),
            None => out.push("-".into()),
        }
        Ok(())
    };
    one(w, id, &mut out)?;
    let mut list: Vec<Id> = voids.get(&id_key(id)).cloned().unwrap_or_default();
    list.extend(projs.iter().filter(|(_, h)| id_key(*h) == id_key(id)).map(|(p, _)| *p));
    for o in list {
        let l = w.line(o)?;
        if l.as_ref()
            .is_some_and(|l| l.a("ObjectType").val_str().as_deref() != Some(JOIN_TYPE) && l.get("Representation").is_some_and(JV::truthy))
        {
            one(w, o, &mut out)?;
        }
    }
    Ok(out.join("|"))
}
fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut d: Vec<u8> = Vec::new();
    while n > 0 {
        d.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    d.reverse();
    String::from_utf8(d).unwrap_or_default()
}
fn hash(s: &str) -> String {
    let (mut a, mut b): (u32, u32) = (0x811c_9dc5, 0x0100_0193);
    let mut n = 0u64;
    for c in s.encode_utf16() {
        a = (a ^ u32::from(c)).wrapping_mul(0x0100_0193);
        b = (b ^ u32::from(c)).wrapping_mul(0x85eb_ca6b);
        n += 1;
    }
    format!("{}{}{}", base36(u64::from(a)), base36(u64::from(b)), base36(n))
}
/// `boxMesh(lo, hi)`
fn box_mesh(lo: V3, hi: V3) -> Mesh {
    let p: Vec<V3> = (0..8usize)
        .map(|i| {
            [
                if matches!(i, 1 | 2 | 5 | 6) { hi[0] } else { lo[0] },
                if matches!(i, 2 | 3 | 6 | 7) { hi[1] } else { lo[1] },
                if i > 3 { hi[2] } else { lo[2] },
            ]
        })
        .collect();
    let f = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    mesh_of_tris(&f.iter().map(|t| [p[t[0]], p[t[1]], p[t[2]]]).collect::<Vec<_>>())
}
/// `layerShares(w, e, layers, base, overlap)`: the overlap's volume (m³) in each material layer of a wall (across its Y, from the exterior face) or a
/// floor (from the top).
fn layer_shares(w: &mut W<'_>, e: &JoinElement, layers: &[HostLayer], base: &Mesh, overlap: &Mesh) -> R<Vec<f64>> {
    if layers.len() < 2 {
        return Ok(Vec::new());
    }
    let Some((bmin, bmax)) = bnd(base) else { return Ok(Vec::new()) };
    let axis = if e.kind == "wall" { 1 } else { 2 };
    let total: f64 = layers.iter().fold(0.0, |s, l| s + l.t);
    if !(total > 0.0) {
        return Ok(Vec::new());
    }
    let mut from_high = true;
    if e.kind == "wall" {
        let side = w
            .read_pset(e.id, "CadCraft_Wall")?
            .and_then(|p| p.get("ExteriorSide").cloned())
            .filter(P::truthy)
            .map_or_else(|| "left".to_string(), |p| p.string());
        from_high = side.to_lowercase() != "right";
    }
    let k = (bmax[axis] - bmin[axis]) / total;
    let mut at = 0.0;
    let mut out = Vec::new();
    for l in layers {
        let mut lo = [bmin[0] - 10.0, bmin[1] - 10.0, bmin[2] - 10.0];
        let mut hi = [bmax[0] + 10.0, bmax[1] + 10.0, bmax[2] + 10.0];
        let (from, to) = (at * k, (at + l.t) * k);
        at += l.t;
        lo[axis] = if from_high { bmax[axis] - to } else { bmin[axis] + from };
        hi[axis] = if from_high { bmax[axis] - from } else { bmin[axis] + to };
        if !(hi[axis] - lo[axis] > 0.01) {
            out.push(0.0);
            continue;
        }
        let r = bool_("INTERSECTION", overlap, &box_mesh(lo, hi));
        out.push(match r {
            Some(r) if !r.is_empty() => r.volume().abs() / 1e9,
            _ => 0.0,
        });
    }
    Ok(out)
}
/// `cutLoser(w, e, winners, key)`: cut one loser by its winners, in turn.
fn cut_loser(w: &mut W<'_>, e: &JoinElement, winners: &[JoinElement], key: &str) -> R<()> {
    let lp =
        w.must(e.id)?.a("ObjectPlacement").href().ok_or_else(|| JsErr("Cannot read properties of undefined (reading 'value')".into()))?;
    let inv = inv4(&frame_of_element(w, e.id)?).ok_or_else(|| JsErr("Cannot read properties of null".into()))?;
    let base = body_in(w, e.id, &inv)?;
    if base.is_empty() || !has_manifold() {
        return Ok(());
    }
    // the winners' bodies are read before any of the openings is put on: a winner may be cut by others
    let mut bodies: Vec<(&JoinElement, Mesh)> = Vec::new();
    for x in winners {
        bodies.push((x, body_in(w, x.id, &inv)?));
    }
    let mut carve = base.clone();
    let Some((b0lo, b0hi)) = bnd(&base) else { return Ok(()) };
    let normal: Option<usize> = match e.kind {
        "wall" => Some(1),
        "floor" => Some(2),
        _ => None,
    };
    let layers = if normal.is_some() { layers_of_host(w, e.id)?.0 } else { Vec::new() };
    for (x, mesh) in &bodies {
        if mesh.is_empty() || !boxes_meet(bnd(&carve), bnd(mesh), 1.0) {
            continue;
        }
        let Some(overlap) = bool_("INTERSECTION", &carve, mesh) else { continue };
        if overlap.is_empty() || !(overlap.volume().abs() > TINY) {
            continue;
        }
        let volume = overlap.volume().abs() / 1e9;
        let cutter = bool_("INTERSECTION", &grow(&carve, 1.0), mesh).unwrap_or_else(|| overlap.clone()); // out past the faces, so no face is shared with them
        let (olo, ohi) = bnd(&overlap).ok_or_else(|| JsErr("Cannot read properties of null".into()))?;
        let through = normal.is_some_and(|n| olo[n] <= b0lo[n] + 0.5 && ohi[n] >= b0hi[n] - 0.5);
        let area = match normal {
            Some(n) if through => volume / ((b0hi[n] - b0lo[n]) / 1000.0),
            _ => 0.0,
        };
        let shares = if normal.is_some() { layer_shares(w, e, &layers, &base, &overlap)? } else { Vec::new() };
        carve = bool_("DIFFERENCE", &carve, mesh).unwrap_or(carve);
        let fr = w.axis_frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])?;
        let olp = w.make("IFCLOCALPLACEMENT", vec![JV::H(lp), JV::H(fr)])?;
        let g = w.guid();
        let oh = w.owner_history();
        let nm = w.l(&word("model.join.opening"));
        let ty = w.l(JOIN_TYPE);
        let mut args = vec![g, oh, nm, JV::Null, ty, JV::H(olp), JV::Null, JV::Null];
        if w.v4 {
            args.push(JV::s("RECESS"));
        }
        let oid = w.make("IFCOPENINGELEMENT", args)?;
        let body = mesh_body(w, &cutter)?;
        let rep = w.rep("body", "Body", body.ty, &body.items)?;
        w.set_shape(oid, &[rep])?;
        let g2 = w.guid();
        let oh2 = w.owner_history();
        w.make("IFCRELVOIDSELEMENT", vec![g2, oh2, JV::Null, JV::Null, JV::H(e.id), JV::H(oid)])?;
        w.upsert_pset(
            oid,
            JOIN_OPEN_PSET,
            &[
                row("Winner", "IFCIDENTIFIER", P::s(&x.guid)),
                row("Element", "IFCIDENTIFIER", P::s(&e.guid)),
                row("Volume", "IFCVOLUMEMEASURE", P::Num(round_d(volume, 6))),
                row("Area", "IFCAREAMEASURE", P::Num(round_d(area, 6))),
                row("Layers", "IFCTEXT", P::s(&shares.iter().map(|v| crate::js::num_str(round_d(*v, 6))).collect::<Vec<_>>().join(","))),
                row("Key", "IFCIDENTIFIER", P::s(key)),
            ],
        )?;
    }
    Ok(())
}
/// `unsyncJoins(w)`: before a step is followed, the losers get their own numbers back (and, with cutting solids in the model, the join openings go).
pub fn unsync_joins(w: &mut W<'_>) -> R<()> {
    if !any_join(w)? {
        return Ok(());
    }
    let e = join_elements(w)?;
    restore_quantities(w, &e)?;
    if has_cutters(w)? {
        let all = join_openings(w)?;
        if !all.is_empty() {
            w.drop_product(&all.iter().map(|o| o.id).collect::<Vec<_>>())?;
        }
    }
    Ok(())
}
/// What `syncJoins` made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JoinSync {
    pub made: usize,
    pub kept: usize,
    pub dropped: usize,
}
/// `syncJoins(w)`: every active join has its opening, made again only where something it depends on changed.
pub fn sync_joins(w: &mut W<'_>) -> R<JoinSync> {
    let mut r = JoinSync::default();
    if !any_join(w)? {
        return Ok(r);
    }
    let e = join_elements(w)?;
    let all = read_joins(w)?;
    let list: Vec<Join> = all.iter().filter(|j| index_of(&e, &j.a).is_some() && index_of(&e, &j.b).is_some()).cloned().collect();
    if list.len() != all.len() {
        write_joins(w, &list)?; // a deleted element takes its joins with it
    }
    restore_quantities(w, &e)?;
    let get = |g: &str| index_of(&e, g).and_then(|i| e.get(i)).cloned();
    // loser guid → winners, in the order of the record
    let mut winners: Vec<(String, Vec<JoinElement>)> = Vec::new();
    for j in &list {
        let l = loser_of(j).to_string();
        let Some(wx) = get(&j.wins) else { continue };
        match winners.iter_mut().find(|x| x.0 == l) {
            Some(x) => x.1.push(wx),
            None => winners.push((l, vec![wx])),
        }
    }
    let winners_of = |g: &str| winners.iter().find(|x| x.0 == g).map(|x| x.1.clone());
    let h = w.host_index()?;
    let projs = proj_pairs(w)?;
    let mut sigs: HashMap<u64, String> = HashMap::new();
    let mut sig = |w: &mut W<'_>, id: Id| -> R<String> {
        if !sigs.contains_key(&id_key(id)) {
            let s = signature(w, id, &h.voids, &projs)?;
            sigs.insert(id_key(id), s);
        }
        Ok(sigs.get(&id_key(id)).cloned().unwrap_or_default())
    };
    let mut have: Vec<(String, Vec<JoinOpening>)> = Vec::new();
    let mut lost: Vec<JoinOpening> = Vec::new();
    for o in join_openings(w)? {
        let el = get(&o.loser);
        if el.as_ref().is_none_or(|x| o.host.is_none_or(|hh| id_key(hh) != id_key(x.id))) || winners_of(&o.loser).is_none() {
            lost.push(o); // unjoined, switched, or brought along by a copy
            continue;
        }
        match have.iter_mut().find(|x| x.0 == o.loser) {
            Some(x) => x.1.push(o),
            None => have.push((o.loser.clone(), vec![o])),
        }
    }
    let have_of = |g: &str| have.iter().find(|x| x.0 == g).map(|x| x.1.clone());
    let mut keys: HashMap<String, String> = HashMap::new();
    let mut dirty: Vec<String> = Vec::new();
    for (g, ws) in &winners {
        let Some(me) = get(g) else { continue };
        let mut text = sig(w, me.id)?;
        for x in ws {
            text.push('#');
            text.push_str(&format!("{}:{}", x.guid, sig(w, x.id)?));
        }
        let key = hash(&text);
        keys.insert(g.clone(), key.clone());
        let mine = have_of(g).unwrap_or_default();
        // no opening is also right for a pair that is apart or only touches: told by the key kept on the element
        let was = match mine.first() {
            Some(o) => o.key.clone(),
            None => w.read_pset(me.id, JOIN_DEDUCT_PSET)?.map(|p| s_or(&p, "Idle")).unwrap_or_default(),
        };
        if was != key || mine.iter().any(|o| o.key != key || !ws.iter().any(|x| x.guid == o.winner)) {
            dirty.push(g.clone());
        }
    }
    // a winner that is cut itself must be read whole
    let mut i = 0;
    while i < dirty.len() {
        let g = dirty[i].clone();
        for x in winners_of(&g).unwrap_or_default() {
            if have_of(&x.guid).is_some() && !dirty.contains(&x.guid) {
                dirty.push(x.guid.clone());
            }
        }
        i += 1;
    }
    let mut drop: Vec<Id> = lost.iter().map(|o| o.id).collect();
    for g in &dirty {
        drop.extend(have_of(g).unwrap_or_default().iter().map(|o| o.id));
    }
    if !drop.is_empty() {
        w.drop_product(&drop)?;
        r.dropped = drop.len();
    }
    // every winner's body is read before any new opening is put on: cut the winners last
    let order0 = dirty.clone();
    fn rank(g: &str, order: &[String], winners: &[(String, Vec<JoinElement>)], seen: &mut HashSet<String>) -> usize {
        if !seen.insert(g.to_string()) {
            return 0;
        }
        let mut best = 0;
        for o in order {
            if winners.iter().find(|x| &x.0 == o).is_some_and(|x| x.1.iter().any(|y| y.guid == g)) {
                best = best.max(rank(o, order, winners, seen));
            }
        }
        1 + best
    }
    let mut ranked: Vec<(usize, String)> = Vec::new();
    for g in &order0 {
        ranked.push((rank(g, &order0, &winners, &mut HashSet::new()), g.clone()));
    }
    ranked.sort_by_key(|x| x.0);
    for (_, g) in &ranked {
        let (Some(el), Some(ws), Some(k)) = (get(g), winners_of(g), keys.get(g)) else { continue };
        let _ = cut_loser(w, &el, &ws, k); // a note on the console in the JavaScript
    }
    let mut now: Vec<(String, Vec<JoinOpening>)> = Vec::new();
    for o in join_openings(w)? {
        match now.iter_mut().find(|x| x.0 == o.loser) {
            Some(x) => x.1.push(o),
            None => now.push((o.loser.clone(), vec![o])),
        }
    }
    for (g, _) in &winners {
        let Some(el) = get(g) else { continue };
        let mine = now.iter().find(|x| &x.0 == g).map(|x| x.1.clone()).unwrap_or_default();
        if dirty.contains(g) {
            r.made += mine.len();
        } else {
            r.kept += mine.len();
        }
        if mine.is_empty() {
            w.upsert_pset(el.id, JOIN_DEDUCT_PSET, &[row("Idle", "IFCIDENTIFIER", P::s(keys.get(g).map_or("", String::as_str)))])?;
        } else {
            take_quantities(w, &el, mine.iter().fold(0.0, |s, o| s + o.volume), mine.iter().fold(0.0, |s, o| s + o.area))?;
        }
    }
    Ok(r)
}
/// `followJoins(W, api, mid)`: after a delete that is not a building-tool step; true when the project holds joins and they were followed (inside
/// the caller's change).
pub fn follow_joins(w: &mut W<'_>) -> R<bool> {
    if w.ids("IFCPROJECT").is_empty() || !any_join(w)? {
        return Ok(false);
    }
    unsync_joins(w)?;
    sync_joins(w)?;
    Ok(true)
}

// ---------------------------------------------------------------------------------------------------------------- what the joins took
/// What one element's joins took (`joinCuts`): volume m³, area m², layers m³.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JoinCut {
    pub volume: f64,
    pub area: f64,
    pub layers: Vec<f64>,
}
/// `joinCuts(w)`: per element, in the order the openings are met.
pub fn join_cuts(w: &mut W<'_>) -> R<Vec<(Id, JoinCut)>> {
    let mut out: Vec<(Id, JoinCut)> = Vec::new();
    for o in join_openings(w)? {
        let Some(host) = o.host else { continue };
        if w.line(o.id)?.is_none() {
            continue;
        }
        let at = match out.iter().position(|e| id_key(e.0) == id_key(host)) {
            Some(i) => i,
            None => {
                out.push((host, JoinCut::default()));
                out.len() - 1
            }
        };
        if let Some(c) = out.get_mut(at).map(|e| &mut e.1) {
            c.volume += o.volume;
            c.area += o.area;
            for (i, v) in o.layers.iter().enumerate() {
                while c.layers.len() <= i {
                    c.layers.push(0.0);
                }
                c.layers[i] += v;
            }
        }
    }
    Ok(out)
}
/// `withJoinCuts(w, cut, list)` → (map, any)
pub fn with_join_cuts(w: &mut W<'_>, cut: &[(Id, CutVolume)], list: &[Id]) -> R<(Vec<(Id, CutVolume)>, bool)> {
    let joins = join_cuts(w)?;
    let mut map: Vec<(Id, CutVolume)> = cut.to_vec();
    let mut any = false;
    for &id in list {
        let Some(j) = joins.iter().find(|e| id_key(e.0) == id_key(id)).map(|e| &e.1) else { continue };
        let cur = map.iter().find(|e| id_key(e.0) == id_key(id)).map(|e| e.1.clone());
        let c = cur.clone().unwrap_or(CutVolume { cut: 0.0, add: 0.0, net: 0.0, area: 0.0 });
        let rec = w.read_pset(id, JOIN_DEDUCT_PSET)?;
        let net = match rec.as_ref().and_then(|r| r.get("Written")).filter(|p| !matches!(p, P::Undef | P::Null)) {
            Some(p) => p.number(),
            None => c.net,
        };
        let next = CutVolume {
            cut: c.cut + j.volume,
            add: if c.add == 0.0 || c.add.is_nan() { 0.0 } else { c.add },
            net,
            area: (if c.area.is_nan() { 0.0 } else { c.area }) + j.area,
        };
        match map.iter_mut().find(|e| id_key(e.0) == id_key(id)) {
            Some(e) => e.1 = next,
            None => map.push((id, next)),
        }
        any = true;
    }
    Ok((map, any))
}
