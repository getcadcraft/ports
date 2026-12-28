//! form.js (0.17.0) — the default form cage (`box`) and the untrusted reader (`readForm` with its topology check, point
//! weights, plane and circular symmetry). The cage model, subdivision, patches and the edits are in `form_cage`, `form_sym`,
//! `form_circ` and `form_edit`.

#[allow(unused_imports)]
use crate::form_cage::{Circ, Form, MAX_SECTORS, Sym, ek, empty_form, ok_weight, stamp};
pub use crate::form_cage::{FORMAT, MAX_FACES, MAX_VERTS, SHARP, VERSION};
use crate::form_sym::checked;
use crate::i18n::{F, t};
use crate::jv;
use crate::sketch::proto_key;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn fail(key: &str, fills: &[(&str, F)]) -> String {
    crate::form_cage::fw(key, fills)
}

/// `emptyForm()` with verts and faces.
fn form_value(verts: Value, faces: Value, creases: Value, corners: Value, sym: Value) -> Value {
    jv::obj(vec![
        ("format", FORMAT.into()),
        ("version", 1.into()),
        ("verts", verts),
        ("faces", faces),
        ("creases", creases),
        ("corners", corners),
        ("sym", sym),
    ])
}

/// `box(nx, ny, nz, sx, sy, sz)`: a box of nx × ny × nz faces per side, centred on the origin. A count that is NaN stays NaN
/// as in the JS (`Math.max(1, Math.min(32, NaN))`): the sides that loop over it have no faces and the others have NaN corners.
pub fn box_form(nx: f64, ny: f64, nz: f64, sx: f64, sy: f64, sz: f64) -> Value {
    let n: [f64; 3] = [nx, ny, nz].map(|x| {
        let r = crate::js::round(x);
        if r.is_nan() { f64::NAN } else { r.clamp(1.0, 32.0) }
    });
    let mut verts: Vec<Value> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut faces: Vec<Value> = Vec::new();
    let size = [sx, sy, sz];
    let mut vid = |l: [f64; 3]| -> usize {
        let k = format!("{},{},{}", crate::js::num_str(l[0]), crate::js::num_str(l[1]), crate::js::num_str(l[2]));
        if let Some(&i) = index.get(&k) {
            return i;
        }
        let i = verts.len();
        index.insert(k, i);
        let c = |a: usize| (l[a] / n[a] - 0.5) * size[a];
        verts.push(jv::nums(&[c(0), c(1), c(2)]));
        i
    };
    const SIDES: [[usize; 4]; 6] = [[0, 1, 1, 2], [0, 0, 2, 1], [1, 1, 2, 0], [1, 0, 0, 2], [2, 1, 0, 1], [2, 0, 1, 0]];
    for [ax, side, sa, ta] in SIDES {
        let (ns, nt) = (n[sa], n[ta]);
        let mut i = 0.0;
        while i < ns {
            let mut j = 0.0;
            while j < nt {
                let mut at = |s: f64, tt: f64| {
                    let mut l = [0.0f64; 3];
                    l[ax] = if side == 1 { n[ax] } else { 0.0 };
                    l[sa] = s;
                    l[ta] = tt;
                    vid(l)
                };
                let f = [at(i, j), at(i + 1.0, j), at(i + 1.0, j + 1.0), at(i, j + 1.0)];
                faces.push(Value::Array(f.iter().map(|&v| jv::unum(v)).collect()));
                j += 1.0;
            }
            i += 1.0;
        }
    }
    form_value(Value::Array(verts), Value::Array(faces), Value::Array(Vec::new()), Value::Array(Vec::new()), Value::Null)
}

fn num(v: Option<&Value>) -> Option<f64> {
    jv::as_num(v).filter(|x| x.is_finite() && x.abs() <= 1e6)
}

fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = jv::as_arr(v)?;
    if a.len() != 3 {
        return None;
    }
    Some([num(a.first())?, num(a.get(1))?, num(a.get(2))?])
}
fn ref_feature(s: &Value) -> Result<Option<String>, String> {
    let Some(r) = s.get("ref") else { return Ok(None) };
    let ok = jv::is_obj_like(Some(r)) && jv::is_str(r.get("kind"), "ref");
    match (ok, jv::as_str(r.get("feature"))) {
        (true, Some(f)) if !f.is_empty() && crate::js::len16(f) <= 80 => Ok(Some(f.to_string())),
        _ => Err(fail("form.file.symmetry", &[])),
    }
}
/// `readCircular(s)`: the circular sym of a file, checked.
fn read_circular(s: &Value) -> Result<Sym, String> {
    let bad = || fail("form.file.symmetry", &[]);
    let unit = |p: Option<&Value>| vec3(p).filter(|v| (crate::vec::len(*v) - 1.0).abs() <= 1e-9);
    let (Some(origin), Some(axis), Some(start)) = (vec3(s.get("origin")), unit(s.get("axis")), unit(s.get("start"))) else {
        return Err(bad());
    };
    if !jv::is_str(s.get("kind"), "circular") || crate::vec::dot(axis, start).abs() > 1e-9 {
        return Err(bad());
    }
    let count = match jv::int(s.get("count")) {
        Some(c) if (2.0..=MAX_SECTORS as f64).contains(&c) => c as usize,
        _ => return Err(bad()),
    };
    let mirror = match s.get("mirror") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad()),
    };
    let reff = ref_feature(s)?;
    Ok(Sym::Circular(Circ { origin, axis, start, count, mirror, reff }))
}

/// `readForm(raw)` as a typed cage.
pub fn read_form_typed(raw: Option<&Value>) -> Result<Form, String> {
    let parsed;
    let j = match raw {
        Some(Value::String(s)) => {
            parsed = jv::parse(s).ok_or_else(|| fail("form.file.not_json", &[]))?;
            &parsed
        }
        Some(v) => v,
        None => return Err(fail("form.file.not_form", &[])),
    };
    if !jv::is_obj_like(Some(j)) || !jv::is_str(j.get("format"), FORMAT) {
        return Err(fail("form.file.not_form", &[]));
    }
    let ver = match jv::int(j.get("version")) {
        Some(v) if v >= 1.0 => v,
        _ => return Err(fail("form.file.no_version", &[])),
    };
    if ver > VERSION {
        return Err(fail("form.file.newer", &[("v", F::N(ver)), ("mine", F::N(VERSION))]));
    }
    let Some(vs) = jv::as_arr(j.get("verts")).filter(|a| a.len() <= MAX_VERTS) else {
        return Err(fail("form.file.max_verts", &[("n", F::from(MAX_VERTS))]));
    };
    let Some(fs) = jv::as_arr(j.get("faces")).filter(|a| a.len() <= MAX_FACES) else {
        return Err(fail("form.file.max_faces", &[("n", F::from(MAX_FACES))]));
    };
    let mut verts = Vec::with_capacity(vs.len());
    for p in vs {
        match vec3(Some(p)) {
            Some(q) => verts.push(q),
            None => return Err(fail("form.file.vertex", &[])),
        }
    }
    let nv = verts.len();
    let vid = |v: Option<&Value>| -> Option<usize> {
        let x = v?.as_f64()?;
        if crate::js::is_integer(x) && x >= 0.0 && x < crate::js::f(nv) { Some(crate::js::usize_of(crate::js::i64_of(x))) } else { None }
    };
    let mut faces: Vec<Vec<usize>> = Vec::with_capacity(fs.len());
    for f in fs {
        let ids: Option<Vec<usize>> =
            jv::as_arr(Some(f)).filter(|a| a.len() >= 3 && a.len() <= 64).and_then(|a| a.iter().map(|x| vid(Some(x))).collect());
        let Some(ids) = ids else { return Err(fail("form.file.face", &[])) };
        if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
            return Err(fail("form.file.face", &[]));
        }
        faces.push(ids);
    }
    let mut f = Form { verts, faces, ..empty_form() };
    f = checked(f)?;
    let edges = crate::form_sym::face_edges(&f.faces);
    if let Some(cr) = j.get("creases") {
        let Some(list) = jv::as_arr(Some(cr)).filter(|a| a.len() <= 4 * MAX_FACES) else { return Err(fail("form.file.creases", &[])) };
        let mut cs = Vec::new();
        for c in list {
            let good = jv::as_arr(Some(c)).filter(|a| a.len() == 3).and_then(|a| {
                let (x, y) = (vid(a.first())?, vid(a.get(1))?);
                let w = a.get(2).and_then(Value::as_f64).filter(|w| *w > 0.0 && *w <= SHARP)?;
                if edges.contains(&ek(x, y)) { Some((x, y, w)) } else { None }
            });
            match good {
                Some(c) => cs.push(c),
                None => return Err(fail("form.file.crease", &[])),
            }
        }
        f.creases = crate::form_sym::dedupe_creases(&cs);
    }
    if let Some(co) = j.get("corners") {
        let list =
            jv::as_arr(Some(co)).filter(|a| a.len() <= nv).and_then(|a| a.iter().map(|x| vid(Some(x))).collect::<Option<Vec<usize>>>());
        let Some(list) = list else { return Err(fail("form.file.corners", &[])) };
        let mut seen = HashSet::new();
        f.corners = list.into_iter().filter(|c| seen.insert(*c)).collect();
    }
    if let Some(w) = j.get("weights") {
        let Some(list) = jv::as_arr(Some(w)).filter(|a| a.len() <= nv) else { return Err(fail("form.file.weights", &[])) };
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for c in list {
            let ok = jv::as_arr(Some(c)).filter(|a| a.len() == 2).and_then(|a| {
                let v = vid(a.first())?;
                let w = a.get(1).and_then(Value::as_f64).filter(|w| ok_weight(*w))?;
                Some((v, w))
            });
            match ok {
                Some((v, w)) if seen.insert(v) => out.push((v, w)),
                _ => return Err(fail("form.file.weights", &[])),
            }
        }
        f.weights = out;
    }
    if let Some(s) = j.get("sym").filter(|s| !s.is_null()) {
        let bad = || fail("form.file.symmetry", &[]);
        let side = match s.get("side") {
            None | Some(Value::Null) => Some(1.0),
            Some(v) => v.as_f64().filter(|x| *x == 1.0 || *x == -1.0),
        };
        let Some(side) = side else { return Err(bad()) };
        if s.get("kind").is_some() {
            f.sym = Some(read_circular(s)?);
            f.version = 3;
        } else if s.get("origin").is_none() && s.get("normal").is_none() {
            let k = crate::js::str_of(s.get("axis"));
            let axis_ok = s.get("axis").is_some() && (matches!(k.as_str(), "x" | "y" | "z") || proto_key(&k));
            let Some(at) = num(s.get("at")).filter(|_| axis_ok) else { return Err(bad()) };
            f.sym = Some(Sym::Axis { name: k, at, side });
        } else {
            let (Some(origin), Some(normal)) = (vec3(s.get("origin")), vec3(s.get("normal"))) else { return Err(bad()) };
            if (crate::vec::len(normal) - 1.0).abs() > 1e-9 {
                return Err(bad());
            }
            let reff = ref_feature(s)?;
            f.sym = Some(Sym::Plane { origin, normal, side, reff });
            f.version = 2;
        }
    }
    Ok(stamp(f))
}

/// `readForm(raw)`: check a form from a file, the clipboard or a part feature; a clean copy or the plain message.
pub fn read_form(raw: Option<&Value>) -> Result<Value, String> {
    read_form_typed(raw).map(|f| f.to_value())
}

/// `toJSON(form)`.
pub fn to_json(form: &Form) -> String {
    jv::stringify(&form.to_value())
}
fn cage_of<'a>(f: &'a Value) -> Option<&'a Value> {
    f.get("cage")
}
/// `usesPlaneSym(part)`: a part file with a form mirrored about a plane that is not a plain axis plane (it says a newer file version).
pub fn uses_plane_sym(part: &Value) -> bool {
    let has = |c: Option<&Value>| jv::truthy(c.and_then(|c| c.get("sym")).and_then(|s| s.get("origin")));
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "form") && has(cage_of(f)))
        || has(part.get("studies").and_then(|s| s.get("form")).and_then(cage_of))
}
/// `usesFormWeights(part)`: a part file with weighted cage points (MW.1632).
pub fn uses_form_weights(part: &Value) -> bool {
    let has = |c: Option<&Value>| jv::as_arr(c.and_then(|c| c.get("weights"))).is_some_and(|a| !a.is_empty());
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "form") && has(cage_of(f)))
        || has(part.get("studies").and_then(|s| s.get("form")).and_then(cage_of))
}
