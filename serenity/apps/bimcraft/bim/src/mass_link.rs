//! mass-link.js (0.15 MW.694; the JavaScript 0.17.0 `app/mass-link.js`): walls, floors and a roof slab made on the faces of a building
//! mass, which remember the face and follow it. The part that works on plain data is here: the faces of a mass outline
//! (`side_faces`, `compass_of`), the wall centre line on a face (`centre_line`, `free_line`), which face a wall was made on
//! (`side_match`, `free_match`), what a wall or floor is now (`current_of`), whether a person edited it (`wall_edited`) and the
//! verdict on each link against its mass (`judge`, `judge_free`: same / update / edited / gone), and the Pset rows a link is kept in
//! (`link_rows`). Reading the masses and cages (model-site-mass.js, mass-cage.js) and writing the walls and floors are not in
//! this crate; their results come in as records (`serde_json::Value`, plan mm, world coordinates).

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Value as J, json};

use crate::js::{self, max, min};
use crate::jsv::{get, jnum, num, sval, truthy};
use crate::util::{M4, apply4, inv4};

pub const LINK_PSET: &str = "CadCraft_MassFace";
const TOL: f64 = 1.0;
type Pt = [f64; 2];

fn list(v: Option<&J>) -> &[J] {
    match v {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}
fn pt(v: Option<&J>) -> Pt {
    match v {
        Some(J::Array(a)) => [num(a.first()), num(a.get(1))],
        _ => [f64::NAN, f64::NAN],
    }
}
fn pts(v: Option<&J>) -> Vec<Pt> {
    list(v).iter().map(|p| pt(Some(p))).collect()
}
fn pj(p: Pt) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn dist(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < TOL
}
fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
/// `rightOf(a, b)`: the unit vector to the right of a → b.
pub fn right_of(a: Pt, b: Pt) -> Pt {
    let l = dist(a, b);
    let l = if l != 0.0 { l } else { 1.0 };
    [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]
}
/// `compassOf(n)`: 'e' | 'ne' | 'n' | … of an outward normal.
pub fn compass_of(n: Pt) -> &'static str {
    const NAMES: [&str; 8] = ["e", "ne", "n", "nw", "w", "sw", "s", "se"];
    let k = (js::round(n[1].atan2(n[0]) / (std::f64::consts::PI / 4.0)) + 8.0) % 8.0;
    NAMES.get(k as usize).copied().unwrap_or("e")
}
/// `sideFaces(pts)` → [{ i, a, b, len, n, compass }].
pub fn side_faces(p: &[Pt]) -> Vec<J> {
    p.iter()
        .enumerate()
        .map(|(i, a)| {
            let b = p[(i + 1) % p.len()];
            let n = right_of(*a, b);
            json!({"i": i, "a": pj(*a), "b": pj(b), "len": jnum(dist(*a, b)), "n": pj(n), "compass": compass_of(n)})
        })
        .collect()
}
/// The wall's centre line on side i: the outline moved inward by half the thickness, so the wall's outer face is the mass face.
pub fn centre_line(p: &[Pt], i: usize, t: f64) -> (Pt, Pt) {
    let n = p.len() as i64;
    let line = |k: i64| {
        let a = p[(((k % n) + n) % n) as usize];
        let b = p[((((k + 1) % n) + n) % n) as usize];
        let o = right_of(a, b);
        ([a[0] - o[0] * t / 2.0, a[1] - o[1] * t / 2.0], [b[0] - o[0] * t / 2.0, b[1] - o[1] * t / 2.0], [b[0] - a[0], b[1] - a[1]])
    };
    let meet = |p: &(Pt, Pt, Pt), q: &(Pt, Pt, Pt), fallback: Pt| -> Pt {
        let k = p.2[0] * q.2[1] - p.2[1] * q.2[0];
        if k.abs() < 1e-6 * dist([0.0, 0.0], p.2) * dist([0.0, 0.0], q.2) {
            return fallback;
        }
        let s = ((q.0[0] - p.0[0]) * q.2[1] - (q.0[1] - p.0[1]) * q.2[0]) / k;
        [p.0[0] + s * p.2[0], p.0[1] + s * p.2[1]]
    };
    let me = line(i as i64);
    (meet(&me, &line(i as i64 - 1), me.0), meet(&me, &line(i as i64 + 1), me.1))
}
/// `cutLevels(levels, s)`: the levels that cut the mass (`z0`..`z1`).
pub fn cut_levels(levels: &[J], z0: f64, z1: f64) -> Vec<J> {
    levels.iter().filter(|l| num(get(l, "elevation")) >= z0 - TOL && num(get(l, "elevation")) < z1 - TOL).cloned().collect()
}
/// `levelAt(levels, z)`: the highest level at or below z, else the first.
pub fn level_at(levels: &[J], z: f64) -> Option<&J> {
    levels.iter().rev().find(|l| num(get(l, "elevation")) <= z + TOL).or_else(|| levels.first())
}
/// `toStorey(w, storey, p)` for the storey's world matrix.
pub fn to_storey(world: &M4, p: Pt) -> Option<Pt> {
    let q = apply4(&inv4(world)?, p[0], p[1], 0.0);
    Some([q[0], q[1]])
}
/// `toWorld(w, storey, p)`.
pub fn to_world(world: &M4, p: Pt) -> Pt {
    let q = apply4(world, p[0], p[1], 0.0);
    [q[0], q[1]]
}
/// `findMass(masses, l)`: the link's mass, by GlobalId or else by its mass id.
pub fn find_mass<'a>(masses: &'a [J], l: &J) -> Option<&'a J> {
    masses
        .iter()
        .find(|m| get(m, "guid") == get(l, "mass"))
        .or_else(|| if truthy(get(l, "massId")) { masses.iter().find(|m| get(m, "massId") == get(l, "massId")) } else { None })
}
/// `current(w, l)`: what the element is now, world mm (the same words Made uses). `l` = { kind, face, el }; `world` = the storey's
/// world matrix.
pub fn current_of(l: &J, world: &M4) -> J {
    let x = get(l, "el").unwrap_or(&J::Null);
    let up = world[14];
    if get(l, "kind").and_then(J::as_str) == Some("wall") {
        let (a, b) = (to_world(world, pt(get(x, "a"))), to_world(world, pt(get(x, "b"))));
        return json!({"a": pj(a), "b": pj(b), "t": get(x, "t"), "z": jnum(up + num(get(x, "baseOffset"))), "h": get(x, "height"), "ext": get(x, "extSide")});
    }
    let top = up + num(get(x, "offset"));
    let ring: Vec<J> = pts(get(x, "points")).iter().map(|p| pj(to_world(world, *p))).collect();
    let z = if get(l, "face").and_then(J::as_str) == Some("roof") { top - num(get(x, "thickness")) } else { top };
    json!({"pts": ring, "t": get(x, "thickness"), "z": jnum(z)})
}
fn middle_of(p: &[Pt]) -> Pt {
    [p.iter().map(|q| q[0]).sum::<f64>() / p.len() as f64, p.iter().map(|q| q[1]).sum::<f64>() / p.len() as f64]
}
/// `nearest(list, score)`: the item with the lowest score (the first of equals), or None.
fn nearest<'a, T>(items: &'a [T], score: impl Fn(&T) -> f64) -> Option<&'a T> {
    let mut v: Vec<(f64, &T)> = items.iter().map(|x| (score(x), x)).collect();
    v.sort_by(|a, b| (a.0 - b.0).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    v.first().map(|x| x.1)
}
fn same_ring(p: &[Pt], q: &[Pt]) -> bool {
    p.len() == q.len() && p.iter().all(|a| q.iter().any(|b| dist(*a, *b) < TOL)) && q.iter().all(|b| p.iter().any(|a| dist(*a, *b) < TOL))
}
/// A wall's outer face line (world): `v` = { a, b, t }.
pub fn outer(v: &J) -> [Pt; 2] {
    let (a, b, t) = (pt(get(v, "a")), pt(get(v, "b")), num(get(v, "t")));
    let n = right_of(a, b);
    [[a[0] + n[0] * t / 2.0, a[1] + n[1] * t / 2.0], [b[0] + n[0] * t / 2.0, b[1] + n[1] * t / 2.0]]
}
/// `wallEdited(c, made)`: has a person changed the wall since it was made?
pub fn wall_edited(c: &J, made: &J) -> bool {
    if get(c, "ext").and_then(J::as_str) != Some("right")
        || !near(num(get(c, "z")), num(get(made, "z")))
        || !near(num(get(c, "h")), num(get(made, "h")))
    {
        return true;
    }
    if near(num(get(c, "t")), num(get(made, "t"))) {
        return dist(pt(get(c, "a")), pt(get(made, "a"))) >= TOL || dist(pt(get(c, "b")), pt(get(made, "b"))) >= TOL;
    }
    let (now, was) = (outer(c), outer(made));
    let n = right_of(was[0], was[1]);
    now.iter().any(|p| ((p[0] - was[0][0]) * n[0] + (p[1] - was[0][1]) * n[1]).abs() >= TOL)
}
/// `sideMatch(l, pts)`: which side of the outline is the face a wall was made on: an index, or None when it is gone (or is now
/// several pieces). `l` = { edge, index, count }.
pub fn side_match(l: &J, p: &[Pt]) -> Option<usize> {
    let faces = side_faces(p);
    let edge = list(get(l, "edge"));
    let (a, b) = (pt(edge.first()), pt(edge.get(1)));
    let e = right_of(a, b);
    let len = dist(a, b);
    let u = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
    let fidx = |f: &J| num(get(f, "i")) as usize;
    let same: Vec<&J> = faces.iter().filter(|f| dot(pt(get(f, "n")), e) > 0.99996).collect();
    if p.len() as f64 == num(get(l, "count")) {
        let idx = num(get(l, "index"));
        return if same.iter().any(|f| num(get(f, "i")) == idx) { Some(idx as usize) } else { None };
    }
    let along = |q: Pt| (q[0] - a[0]) * u[0] + (q[1] - a[1]) * u[1];
    let over: Vec<&J> =
        same.iter().copied().filter(|f| min(along(pt(get(f, "b"))), len) - max(along(pt(get(f, "a"))), 0.0) > TOL).collect();
    let on: Vec<&J> =
        over.iter().copied().filter(|f| ((pt(get(f, "a"))[0] - a[0]) * e[0] + (pt(get(f, "a"))[1] - a[1]) * e[1]).abs() < TOL).collect();
    if !on.is_empty() {
        return if on.len() == 1 { Some(fidx(on[0])) } else { None };
    }
    if over.len() == 1 { Some(fidx(over[0])) } else { None }
}
/// The wall centre line of an upright face of a freeform mass: moved in by half the wall, mitred with the faces that meet it.
/// `sides` = [{ i, a, b, len, n, z0, z1 }], `f` = one of them.
pub fn free_line(sides: &[J], f: &J, t: f64) -> (Pt, Pt) {
    let line = |g: &J| {
        let (a, b, n) = (pt(get(g, "a")), pt(get(g, "b")), pt(get(g, "n")));
        ([a[0] - n[0] * t / 2.0, a[1] - n[1] * t / 2.0], [b[0] - n[0] * t / 2.0, b[1] - n[1] * t / 2.0], [b[0] - a[0], b[1] - a[1]])
    };
    let me = line(f);
    let over =
        |g: &J| get(g, "i") != get(f, "i") && min(num(get(f, "z1")), num(get(g, "z1"))) - max(num(get(f, "z0")), num(get(g, "z0"))) > TOL;
    let meet = |g: Option<&J>, fallback: Pt| -> Pt {
        let Some(g) = g else { return fallback };
        let q = line(g);
        let k = me.2[0] * q.2[1] - me.2[1] * q.2[0];
        if k.abs() < 1e-6 * num(get(f, "len")) * num(get(g, "len")) {
            return fallback;
        }
        let s = ((q.0[0] - me.0[0]) * q.2[1] - (q.0[1] - me.0[1]) * q.2[0]) / k;
        [me.0[0] + s * me.2[0], me.0[1] + s * me.2[1]]
    };
    let fa = pt(get(f, "a"));
    let fb = pt(get(f, "b"));
    (
        meet(sides.iter().find(|g| over(g) && dist(pt(get(g, "b")), fa) < TOL), me.0),
        meet(sides.iter().find(|g| over(g) && dist(pt(get(g, "a")), fb) < TOL), me.1),
    )
}
/// Which upright face of a freeform mass a wall was made on, or None. `l` = { edge, made { z, h } }.
pub fn free_match<'a>(l: &J, sides: &'a [J]) -> Option<&'a J> {
    let edge = pts(get(l, "edge"));
    let e = right_of(edge.first().copied().unwrap_or([f64::NAN; 2]), edge.get(1).copied().unwrap_or([f64::NAN; 2]));
    let mid = middle_of(&edge);
    let made = get(l, "made");
    let cands: Vec<&J> = sides.iter().filter(|f| dot(pt(get(f, "n")), e) > 0.99996).collect();
    nearest(&cands, |f| {
        dist(mid, middle_of(&[pt(get(f, "a")), pt(get(f, "b"))]))
            + (num(get(f, "z0")) - num(get_o(made, "z"))).abs()
            + (num(get(f, "z1")) - num(get(f, "z0")) - num(get_o(made, "h"))).abs() / 2.0
    })
    .copied()
}
fn get_o<'a>(v: Option<&'a J>, k: &str) -> Option<&'a J> {
    v.and_then(|x| get(x, k))
}
/// The verdict on one link against a mass of upright faces: `s` = { pts (anticlockwise, world mm), z0, z1 }, `c` = `current_of`
/// → { status: 'same' | 'update' | 'edited' | 'gone', to? }.
pub fn judge(c: &J, l: &J, s: &J, levels: &[J]) -> J {
    let sp = pts(get(s, "pts"));
    let (z0, z1) = (num(get(s, "z0")), num(get(s, "z1")));
    let made = get(l, "made");
    if get(l, "face").and_then(J::as_str) == Some("side") {
        let Some(i) = side_match(l, &sp) else { return json!({"status": "gone"}) };
        let (la, lb) = (centre_line(&sp, i, num(get(c, "t"))).0, centre_line(&sp, i, num(get(c, "t"))).1);
        let edge = [sp[i], sp[(i + 1) % sp.len()]];
        let to = json!({"a": pj(la), "b": pj(lb), "z": jnum(z0), "h": jnum(z1 - z0), "index": i, "edge": [pj(edge[0]), pj(edge[1])], "count": sp.len()});
        if dist(pt(get(c, "a")), la) < TOL
            && dist(pt(get(c, "b")), lb) < TOL
            && near(num(get(c, "z")), z0)
            && near(num(get(c, "h")), z1 - z0)
        {
            return json!({"status": "same", "to": to});
        }
        let le = pts(get(l, "edge"));
        let moved = dist(edge[0], le[0]) >= TOL
            || dist(edge[1], le[1]) >= TOL
            || !near(z0, num(get_o(made, "z")))
            || !near(z1 - z0, num(get_o(made, "h")));
        if !moved {
            return json!({"status": "same"});
        }
        return json!({"status": if wall_edited(c, made.unwrap_or(&J::Null)) { "edited" } else { "update" }, "to": to});
    }
    let z = if get(l, "face").and_then(J::as_str) == Some("floor") {
        let cut = cut_levels(levels, z0, z1);
        let Some(level) = cut.iter().find(|x| get(x, "guid") == get(l, "level")) else { return json!({"status": "gone"}) };
        num(get(level, "elevation"))
    } else {
        z1
    };
    let to = json!({"pts": get(s, "pts"), "z": jnum(z), "count": sp.len()});
    let (cp, mp) = (pts(get(c, "pts")), pts(get_o(made, "pts")));
    let (ct, mt, mz) = (num(get(c, "t")), num(get_o(made, "t")), num(get_o(made, "z")));
    let retyped = !near(ct, mt);
    let made_z = if get(l, "face").and_then(J::as_str) == Some("roof") && retyped { mz + mt - ct } else { mz };
    if same_ring(&cp, &sp) && near(num(get(c, "z")), z) {
        return json!({"status": "same", "to": to});
    }
    if same_ring(&mp, &sp) && near(mz, z) {
        return json!({"status": "same"});
    }
    json!({"status": if !same_ring(&cp, &mp) || !near(num(get(c, "z")), made_z) { "edited" } else { "update" }, "to": to})
}
/// MW.1366: the same for a freeform mass: `s` = { sides, roofs [{ pts, z }] }; `loops_at(z)` = the outline loops of the mass cut at z.
pub fn judge_free(c: &J, l: &J, s: &J, loops_at: &dyn Fn(f64) -> Vec<Vec<Pt>>, levels: &[J]) -> J {
    let sides = list(get(s, "sides"));
    let made = get(l, "made");
    if get(l, "face").and_then(J::as_str) == Some("side") {
        let Some(f) = free_match(l, sides) else { return json!({"status": "gone"}) };
        let (la, lb) = free_line(sides, f, num(get(c, "t")));
        let edge = [pt(get(f, "a")), pt(get(f, "b"))];
        let (fz0, fz1) = (num(get(f, "z0")), num(get(f, "z1")));
        let to = json!({"a": pj(la), "b": pj(lb), "z": jnum(fz0), "h": jnum(fz1 - fz0), "index": get(f, "i"), "edge": [pj(edge[0]), pj(edge[1])], "count": sides.len()});
        if dist(pt(get(c, "a")), la) < TOL
            && dist(pt(get(c, "b")), lb) < TOL
            && near(num(get(c, "z")), fz0)
            && near(num(get(c, "h")), fz1 - fz0)
        {
            return json!({"status": "same", "to": to});
        }
        let le = pts(get(l, "edge"));
        let moved = dist(edge[0], le[0]) >= TOL
            || dist(edge[1], le[1]) >= TOL
            || !near(fz0, num(get_o(made, "z")))
            || !near(fz1 - fz0, num(get_o(made, "h")));
        return if moved {
            json!({"status": if wall_edited(c, made.unwrap_or(&J::Null)) { "edited" } else { "update" }, "to": to})
        } else {
            json!({"status": "same"})
        };
    }
    let mp = pts(get_o(made, "pts"));
    let was = middle_of(&mp);
    let (ring, z): (Option<Vec<Pt>>, f64) = if get(l, "face").and_then(J::as_str) == Some("floor") {
        let cut = cut_levels(levels, num(get(s, "z0")), num(get(s, "z1")));
        match cut.iter().find(|x| get(x, "guid") == get(l, "level")) {
            Some(level) => {
                let el = num(get(level, "elevation"));
                let loops = loops_at(el);
                (nearest(&loops, |p| dist(middle_of(p), was)).cloned(), el)
            }
            None => (None, f64::NAN),
        }
    } else {
        let mz = num(get_o(made, "z"));
        match nearest(list(get(s, "roofs")), |r| dist(middle_of(&pts(get(r, "pts"))), was) + (num(get(r, "z")) - mz).abs()) {
            Some(r) => (Some(pts(get(r, "pts"))), num(get(r, "z"))),
            None => (None, f64::NAN),
        }
    };
    let Some(ring) = ring else { return json!({"status": "gone"}) };
    let to = json!({"pts": ring.iter().map(|p| pj(*p)).collect::<Vec<_>>(), "z": jnum(z), "count": sides.len()});
    let cp = pts(get(c, "pts"));
    if same_ring(&cp, &ring) && near(num(get(c, "z")), z) {
        return json!({"status": "same", "to": to});
    }
    if same_ring(&mp, &ring) && near(num(get_o(made, "z")), z) {
        return json!({"status": "same"});
    }
    json!({"status": if !same_ring(&cp, &mp) || !near(num(get(c, "z")), num(get_o(made, "z"))) { "edited" } else { "update" }, "to": to})
}
fn r3(p: Pt) -> J {
    let r = |v: f64| js::round(v * 1000.0) / 1000.0;
    pj([r(p[0]), r(p[1])])
}
/// `writeLink(w, id, link, made)`: the rows (name, IFC type, value) of the `CadCraft_MassFace` set: `link` = { mass, massId, face,
/// index, count, edge, level }, `made` = what was written (world mm).
pub fn link_rows(link: &J, made: &J) -> Vec<(String, String, J)> {
    let edge = match get(link, "edge").filter(|e| truthy(Some(e))) {
        Some(e) => serde_json::to_string(&J::Array(list(Some(e)).iter().map(|p| r3(pt(Some(p)))).collect())).unwrap_or_default(),
        None => String::new(),
    };
    let s = |v: Option<&J>| sval(v);
    let int = |v: Option<&J>| json!(num(v));
    vec![
        ("Mass".into(), "IFCIDENTIFIER".into(), json!(s(get(link, "mass")))),
        ("MassId".into(), "IFCLABEL".into(), json!(s(get(link, "massId")))),
        ("Face".into(), "IFCLABEL".into(), json!(s(get(link, "face")))),
        ("Index".into(), "IFCINTEGER".into(), int(get(link, "index"))),
        ("Count".into(), "IFCINTEGER".into(), int(get(link, "count"))),
        ("Edge".into(), "IFCTEXT".into(), json!(edge)),
        ("Level".into(), "IFCIDENTIFIER".into(), json!(s(get(link, "level")))),
        ("Made".into(), "IFCTEXT".into(), json!(serde_json::to_string(made).unwrap_or_default())),
    ]
}
/// The mass's own "update automatically" tick (pset CadCraft_SiteMass FollowFaces).
pub fn follows_text(v: Option<&str>) -> bool {
    let t = v.unwrap_or("").to_lowercase();
    t == "t" || t == ".t." || t == ".t" || t == "t." || t == "true"
}
