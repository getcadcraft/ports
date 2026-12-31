//! The untrusted-file readers of the feature types part.js hands off: design-features.js (`makeReaders`,
//! `readDesign`, `designDeps`, `usesDesign`, ISO coarse threads), bodies.js (`readBodies`, `bodiesDeps`, `readBodyInfo`,
//! `usesBodies`), surface.js (`readSurface`, `surfaceDeps`, `usesSurface`), sheetmetal.js (`readSheet`, `sheetDeps`),
//! rib.js (`readRib`) and threads.js (`readThread`, `readHoleThread`). Every reader returns a clean copy or the
//! message; each check comes in the JS's order, so the first problem found is the one named.

#[allow(unused_imports)]
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::re;
use crate::sketch::proto_key;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// part.js's reader context: the feature ids read so far and their types.
pub struct Ctx<'a> {
    pub ids: &'a HashSet<String>,
    pub types: &'a HashMap<String, String>,
    /// assembly.js: `{ has: (id) => /^f\d{1,16}$/.test(id) }` — any feature id is let through
    pub any_id: bool,
}
impl Ctx<'_> {
    fn has(&self, v: Option<&Value>) -> bool {
        v.and_then(Value::as_str).is_some_and(|s| self.has_str(s))
    }
    fn has_str(&self, s: &str) -> bool {
        if self.any_id { re::feature_id16(s) } else { self.ids.contains(s) }
    }
    fn ty(&self, v: Option<&Value>) -> Option<&str> {
        v.and_then(Value::as_str).and_then(|s| self.types.get(s)).map(String::as_str)
    }
}

fn num(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}
fn num_d(v: Option<&Value>) -> bool {
    num(v, -1e9, 1e9)
}
/// part.js / design-features.js `vec3`: three numbers in ±1e9, |v| ≤ 1e9.
pub fn vec3(v: Option<&Value>) -> bool {
    jv::as_arr(v).is_some_and(|a| {
        a.len() == 3
            && a.iter().all(|x| num_d(Some(x)))
            && js::hypot(&a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect::<Vec<_>>()) <= 1e9
    })
}
/// The mesh-feature readers' `vec3`: three finite numbers, each within ±1e9.
pub fn vec3_abs(v: Option<&Value>) -> bool {
    jv::as_arr(v).is_some_and(|a| a.len() == 3 && a.iter().all(|x| jv::finite(Some(x)).is_some_and(|f| f.abs() <= 1e9)))
}
/// surface.js `vec3` (±1e7).
fn vec3s(v: Option<&Value>) -> bool {
    jv::as_arr(v).is_some_and(|a| a.len() == 3 && a.iter().all(|x| num(Some(x), -1e7, 1e7)))
}
/// `goodName(n)`.
pub fn good_name(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| js::len16(s) <= 400 && re::face_name(s))
}
fn cp(v: &Value, k: &str) -> Value {
    v.get(k).cloned().unwrap_or(Value::Null)
}
fn cp_k(v: Option<&Value>, k: &str) -> Value {
    v.and_then(|x| x.get(k)).cloned().unwrap_or(Value::Null)
}
/// `f.fids`: one distinct whole number below 1e7 for each face of the cage.
fn fids_ok(v: Option<&Value>, n: usize) -> bool {
    let Some(a) = jv::as_arr(v) else { return false };
    let mut seen: Vec<f64> = Vec::new();
    a.len() == n
        && a.iter().all(|x| jv::int(Some(x)).is_some_and(|i| (0.0..1e7).contains(&i)))
        && a.iter().all(|x| {
            let i = x.as_f64().unwrap_or(f64::NAN);
            if seen.contains(&i) {
                false
            } else {
                seen.push(i);
                true
            }
        })
}
/// `readFollow(x, cage)` (surface.js, MW.1730): a kept `start` and `sig` from a file, or `None`.
fn read_follow(x: &Value, cage: &Value) -> Option<Value> {
    if !jv::is_str(x.get("follow"), "face") {
        return None;
    }
    let vec =
        |p: &Value| p.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(|n| jv::finite(Some(n)).is_some_and(|v| v.abs() < 1e9)));
    let start = jv::as_arr(x.get("start"))?;
    let sig = jv::as_arr(x.get("sig"))?;
    if start.len() != jv::arr(cage.get("verts")).len()
        || !start.iter().all(vec)
        || sig.len() > 2000
        || !sig.iter().all(|s| jv::finite(Some(s)).is_some())
    {
        return None;
    }
    Some(jv::obj(vec![
        ("follow", "face".into()),
        ("start", Value::Array(start.iter().map(|p| arr_copy(Some(p))).collect())),
        ("sig", Value::Array(sig.clone())),
    ]))
}
fn ent_ok(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty() && s.len() <= 40 && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'-')))
}
fn arr_copy(v: Option<&Value>) -> Value {
    Value::Array(jv::arr(v).to_vec())
}
fn err(key: &str, name: &str) -> String {
    t(key, &[("name", F::from(name))])
}
fn wrap<T>(r: Result<T, String>, key: &str, name: &str) -> Result<T, String> {
    r.map_err(|e| t(key, &[("name", F::from(name)), ("problem", F::S(js::drop_final_dot(&e)))]))
}

// ---------------------------------------------------------------- PlaneRef / DirRef (part.js)

/// `readPlane(p, ids, types)` (types: Some = check `ref` targets are planes).
pub fn read_plane(p: Option<&Value>, c: &Ctx, with_types: bool) -> Result<Value, String> {
    read_plane_round(p, c, with_types, false)
}

/// `readPlane(p, ids, types, round)` of 0.17: `round` lets a sketch stand on a cylinder or a cone (MW.1526); a flat face of an
/// imported mesh (`face: 'flat'`) and the fixed plane's own x axis are read too.
pub fn read_plane_round(p: Option<&Value>, c: &Ctx, with_types: bool, round: bool) -> Result<Value, String> {
    let Some(p) = p.filter(|p| jv::truthy(Some(p)) && jv::is_obj_like(Some(p))) else {
        return Err(t("model.part.file.plane_missing", &[]));
    };
    let kind = p.get("kind").and_then(Value::as_str).unwrap_or("\u{0}");
    if round && kind == "round" {
        let r = p.get("face");
        let ok = r.is_some_and(|r| jv::truthy(Some(r)) && good_name(r.get("name")))
            && r.and_then(|r| r.get("name")).and_then(Value::as_str).is_some_and(|n| re::name_features(n).iter().all(|x| c.has_str(x)))
            && r.is_some_and(|r| r.get("at").is_none() || vec3(r.get("at")))
            && num(p.get("angle"), -3600.0, 3600.0)
            && num(p.get("shift"), -1e5, 1e5)
            && matches!(p.get("flip"), Some(Value::Bool(_)));
        if !ok {
            return Err(t("model.part.file.face_bad", &[]));
        }
        let r = r.unwrap_or(&Value::Null);
        let name = jv::s(r, "name");
        let mut face = jv::obj(vec![("name", name.into())]);
        if jv::truthy(r.get("at")) {
            jv::set(&mut face, "at", arr_copy(r.get("at")));
        }
        let feature = re::name_features(name).into_iter().next().unwrap_or_default();
        return Ok(jv::obj(vec![
            ("kind", "round".into()),
            ("feature", feature.into()),
            ("face", face),
            ("angle", p.get("angle").cloned().unwrap_or(Value::Null)),
            ("shift", p.get("shift").cloned().unwrap_or(Value::Null)),
            ("flip", p.get("flip").cloned().unwrap_or(Value::Null)),
        ]));
    }
    if kind == "ref" && c.has(p.get("feature")) && (!with_types || c.ty(p.get("feature")) == Some("plane")) {
        return Ok(jv::obj(vec![("kind", "ref".into()), ("feature", p.get("feature").cloned().unwrap_or(Value::Null))]));
    }
    if kind == "base" && matches!(p.get("name").and_then(Value::as_str), Some("front" | "top" | "right")) {
        return Ok(jv::obj(vec![("kind", "base".into()), ("name", p.get("name").cloned().unwrap_or(Value::Null))]));
    }
    let face = p.get("face").and_then(Value::as_str);
    if kind == "face" && c.has(p.get("feature")) && matches!(face, Some("start" | "end" | "side")) {
        let mut r = jv::obj(vec![
            ("kind", "face".into()),
            ("feature", p.get("feature").cloned().unwrap_or(Value::Null)),
            ("face", face.unwrap_or("").into()),
        ]);
        if face == Some("side") {
            match p.get("entity") {
                Some(Value::String(e)) if js::len16(e) <= 40 => jv::set(&mut r, "entity", e.as_str().into()),
                _ => return Err(t("model.part.file.face_bad", &[])),
            }
        }
        return Ok(r);
    }
    if kind == "face" && jv::is_str(p.get("face"), "flat") && c.has(p.get("feature")) {
        let e = js::string_of(p.get("entity"));
        if (1..=5).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(jv::obj(vec![
                ("kind", "face".into()),
                ("feature", p.get("feature").cloned().unwrap_or(Value::Null)),
                ("face", "flat".into()),
                ("entity", e.into()),
            ]));
        }
    }
    if kind == "face" && face == Some("named") && good_name(p.get("name")) {
        let name = jv::s(p, "name");
        let first = re::name_features(name).into_iter().next();
        if let Some(f0) = first.filter(|f| c.has_str(f)) {
            return Ok(jv::obj(vec![("kind", "face".into()), ("feature", f0.into()), ("face", "named".into()), ("name", name.into())]));
        }
    }
    if kind == "fixed" && vec3(p.get("o")) && vec3(p.get("n")) {
        let n: Vec<f64> = jv::arr(p.get("n")).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        if js::hypot(&n) > 1e-9 {
            let mut out = jv::obj(vec![("kind", "fixed".into()), ("o", arr_copy(p.get("o"))), ("n", arr_copy(p.get("n")))]);
            if vec3(p.get("x")) && js::hypot(&jv::arr(p.get("x")).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect::<Vec<_>>()) > 1e-9
            {
                jv::set(&mut out, "x", arr_copy(p.get("x")));
            }
            return Ok(out);
        }
    }
    Err(t("model.part.file.plane_bad", &[]))
}

/// `readDir(d, ids, types)`.
pub fn read_dir(d: Option<&Value>, c: &Ctx, with_types: bool) -> Result<Value, String> {
    let Some(d) = d.filter(|d| jv::truthy(Some(d)) && jv::is_obj_like(Some(d))) else { return Err(t("model.part.file.dir_missing", &[])) };
    let kind = d.get("kind").and_then(Value::as_str).unwrap_or("\u{0}");
    if kind == "ref" && c.has(d.get("feature")) && (!with_types || matches!(c.ty(d.get("feature")), Some("axis" | "plane"))) {
        return Ok(jv::obj(vec![("kind", "ref".into()), ("feature", d.get("feature").cloned().unwrap_or(Value::Null))]));
    }
    if kind == "world" && matches!(d.get("axis").and_then(Value::as_str), Some("x" | "y" | "z")) {
        return Ok(jv::obj(vec![("kind", "world".into()), ("axis", d.get("axis").cloned().unwrap_or(Value::Null))]));
    }
    if kind == "line" && c.has(d.get("sketch")) && d.get("entity").and_then(Value::as_str).is_some_and(|e| js::len16(e) <= 40) {
        return Ok(jv::obj(vec![
            ("kind", "line".into()),
            ("sketch", d.get("sketch").cloned().unwrap_or(Value::Null)),
            ("entity", d.get("entity").cloned().unwrap_or(Value::Null)),
        ]));
    }
    if kind == "axis" && c.has(d.get("feature")) {
        return Ok(jv::obj(vec![("kind", "axis".into()), ("feature", d.get("feature").cloned().unwrap_or(Value::Null))]));
    }
    if kind == "fixed" && vec3(d.get("o")) && vec3(d.get("d")) {
        let v: Vec<f64> = jv::arr(d.get("d")).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        if js::hypot(&v) > 1e-9 {
            return Ok(jv::obj(vec![("kind", "fixed".into()), ("o", arr_copy(d.get("o"))), ("d", arr_copy(d.get("d")))]));
        }
    }
    Err(t("model.part.file.dir_bad", &[]))
}

// ---------------------------------------------------------------- design-features.js

pub const HOLE_KINDS: [&str; 4] = ["simple", "cbore", "csink", "tapped"];
const PLANE_MODES: [&str; 8] = ["offset", "angle", "3pt", "mid", "tangent", "normal", "edgept", "midnormal"];
const AXIS_MODES: [&str; 5] = ["2pt", "cyl", "planes", "edge", "normal"];
const POINT_MODES: [&str; 6] = ["at", "center", "xyz", "mid", "meet", "planes3"];
const OPS: [&str; 4] = ["add", "cut", "intersect", "new"];
const ORIENTS: [&str; 5] = ["frenet", "corrected", "fixed", "binormal", "guide"];

/// ISO metric coarse threads M2–M24: (size, nominal d, pitch, tap drill).
pub const ISO_COARSE: [(&str, f64, f64, f64); 15] = [
    ("M2", 2.0, 0.4, 1.6),
    ("M2.5", 2.5, 0.45, 2.05),
    ("M3", 3.0, 0.5, 2.5),
    ("M4", 4.0, 0.7, 3.3),
    ("M5", 5.0, 0.8, 4.2),
    ("M6", 6.0, 1.0, 5.0),
    ("M8", 8.0, 1.25, 6.8),
    ("M10", 10.0, 1.5, 8.5),
    ("M12", 12.0, 1.75, 10.2),
    ("M14", 14.0, 2.0, 12.0),
    ("M16", 16.0, 2.0, 14.0),
    ("M18", 18.0, 2.5, 15.5),
    ("M20", 20.0, 2.5, 17.5),
    ("M22", 22.0, 2.5, 19.5),
    ("M24", 24.0, 3.0, 21.0),
];
/// `ISO_COARSE[size]` → [d, pitch, tap drill].
pub fn iso_coarse(size: &str) -> Option<[f64; 3]> {
    ISO_COARSE.iter().find(|r| r.0 == size).map(|r| [r.1, r.2, r.3])
}

/// design-features.js `threadCallout(f, depth)`.
pub fn hole_callout(f: &Value, depth: Option<f64>) -> String {
    let Some(tt) = iso_coarse(jv::s(f, "size")) else { return String::new() };
    let fmt = |v: f64| js::fmt_fixed(v, 3);
    let size = js::str_of(f.get("size"));
    if jv::truthy(f.get("through")) && !jv::truthy(f.get("threadDepth")) {
        return t("model.design_features.callout.through", &[("size", F::S(size)), ("pitch", F::S(fmt(tt[1])))]);
    }
    let td = jv::as_num(f.get("threadDepth")).filter(|x| *x != 0.0 && !x.is_nan());
    let d = td.or(depth.filter(|x| *x != 0.0 && !x.is_nan())).unwrap_or_else(|| jv::n(f, "depth"));
    t("model.design_features.callout.deep", &[("size", F::S(size)), ("pitch", F::S(fmt(tt[1]))), ("depth", F::S(fmt(d)))])
}

/// `refDeps(r, add, nameFeatures)`.
fn ref_deps(r: Option<&Value>, add: &mut dyn FnMut(&str), depth: u32) {
    let Some(r) = r.filter(|r| jv::is_obj_like(Some(r))) else { return };
    if depth > 16 {
        return;
    }
    let kind = r.get("kind").and_then(Value::as_str);
    let has_kind = jv::truthy(r.get("kind"));
    let feat = |add: &mut dyn FnMut(&str)| {
        if let Some(s) = r.get("feature").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            add(s);
        }
    };
    if kind == Some("ref") || (kind == Some("face") && jv::truthy(r.get("feature"))) || kind == Some("axis") {
        feat(add);
    }
    if kind == Some("face") && jv::truthy(r.get("face")) {
        ref_deps(r.get("face"), add, depth.saturating_add(1)); // MW.1246: a helix on a round face
    }
    if kind == Some("face")
        && let Some(n) = r.get("name").filter(|n| jv::truthy(Some(n)))
    {
        for x in re::name_features(&js::str_of(Some(n))) {
            add(&x);
        }
    }
    if kind == Some("normal") {
        ref_deps(r.get("face"), add, depth.saturating_add(1)); // 0.16 MW.1191: Direction: Normal to a face
    }
    if kind == Some("points") {
        ref_deps(r.get("a"), add, depth.saturating_add(1)); // ... Through two points
        ref_deps(r.get("b"), add, depth.saturating_add(1));
    }
    if matches!(kind, Some("line" | "sketch"))
        && let Some(s) = r.get("sketch").and_then(Value::as_str).filter(|s| !s.is_empty())
    {
        add(s);
    }
    if matches!(kind, Some("vertex" | "center")) {
        ref_deps(r.get("edge"), add, depth.saturating_add(1));
    }
    if let Some(fs) = jv::as_arr(r.get("faces"))
        && fs.iter().all(Value::is_string)
    {
        for n in fs {
            for x in re::name_features(jv::as_str(Some(n)).unwrap_or("")) {
                add(&x);
            }
        }
    }
    if let Some(n) = r.get("name").and_then(Value::as_str)
        && !has_kind
    {
        for x in re::name_features(n) {
            add(&x);
        }
    }
    if !has_kind && let Some(s) = r.get("sketch").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        add(s);
    }
    if !has_kind && jv::truthy(r.get("edge")) {
        ref_deps(r.get("edge"), add, depth.saturating_add(1));
    }
    if !has_kind && jv::truthy(r.get("face")) {
        ref_deps(r.get("face"), add, depth.saturating_add(1));
    }
    if !has_kind && jv::truthy(r.get("point")) {
        ref_deps(r.get("point"), add, depth.saturating_add(1));
    }
}

/// `refDeps(r, add, nameFeatures)` for other readers (helix / coil references).
pub fn ref_deps_each(r: Option<&Value>, add: &mut dyn FnMut(&str)) {
    ref_deps(r, add, 0);
}

/// `designDeps(f)`.
pub fn design_deps(f: &Value) -> Vec<String> {
    let mut d: Vec<String> = Vec::new();
    let mut add = |x: &str| {
        if !x.is_empty() && !d.iter().any(|y| y == x) {
            d.push(x.to_string());
        }
    };
    let each = |v: Option<&Value>, add: &mut dyn FnMut(&str)| match v {
        Some(Value::Array(a)) => {
            for r in a {
                ref_deps(Some(r), add, 0);
            }
        }
        other => ref_deps(other, add, 0),
    };
    for k in ["planes", "points", "path", "guide", "sections", "rails", "centerline"] {
        each(f.get(k), &mut add);
    }
    for k in ["face", "edge", "edge2", "upto", "vertex", "upto2", "vertex2", "neutral", "pull", "binormal", "startFace", "nutSlot"] {
        each(f.get(k), &mut add);
    }
    let ty = jv::s(f, "type");
    if matches!(ty, "plane" | "axis" | "point") {
        each(f.get("axis"), &mut add);
    }
    if ty == "revolve" && f.get("axis").is_some_and(|a| jv::truthy(Some(a)) && jv::is_obj_like(Some(a))) {
        each(f.get("axis"), &mut add);
    }
    if ty == "sweep"
        && let Some(h) = f.get("helix").filter(|h| jv::truthy(Some(h)))
    {
        add(&js::str_of(Some(h))); // 0.14 MW.536: a Helix as the path
    }
    if ty == "point"
        && jv::is_str(f.get("mode"), "mass")
        && let Some(b) = f.get("body").filter(|b| jv::truthy(Some(b)))
    {
        for x in re::body_features(&js::str_of(Some(b))) {
            add(&x); // 0.15 MW.723
        }
    }
    if ty == "extrude" && jv::truthy(f.get("dir")) {
        each(f.get("dir"), &mut add); // 0.14 MW.549
    }
    d
}

/// snap-marks.js `MARK_KINDS`.
const MARK_KINDS: [&str; 8] = ["corner", "mid", "center", "face", "body", "onface", "onedge", "onaxis"];
/// `makeReaders(c).edgeRef`.
pub fn edge_ref(e: Option<&Value>, c: &Ctx) -> Result<Value, String> {
    let known = |n: &Value| good_name(Some(n)) && re::name_features(jv::as_str(Some(n)).unwrap_or("")).iter().all(|x| c.ids.contains(x));
    let ok = e.filter(|e| jv::truthy(Some(e))).is_some_and(|e| {
        jv::as_arr(e.get("faces")).is_some_and(|fs| fs.len() == 2 && fs.iter().all(known)) && (e.get("at").is_none() || vec3(e.get("at")))
    });
    let Some(e) = e.filter(|_| ok) else { return Err(t("model.design_features.ref.an_edge_reference_is_bad", &[])) };
    let mut o = jv::obj(vec![("faces", arr_copy(e.get("faces")))]);
    if jv::truthy(e.get("at")) {
        jv::set(&mut o, "at", arr_copy(e.get("at")));
    }
    Ok(o)
}
/// `makeReaders(c).faceRef`.
pub fn face_ref(r: Option<&Value>, c: &Ctx) -> Result<Value, String> {
    let ok = r.filter(|r| jv::truthy(Some(r))).is_some_and(|r| {
        good_name(r.get("name"))
            && re::name_features(jv::s(r, "name")).iter().all(|x| c.ids.contains(x))
            && (r.get("at").is_none() || vec3(r.get("at")))
    });
    let Some(r) = r.filter(|_| ok) else { return Err(t("model.design_features.ref.a_face_reference_is_bad", &[])) };
    let mut o = jv::obj(vec![("name", r.get("name").cloned().unwrap_or(Value::Null))]);
    if jv::truthy(r.get("at")) {
        jv::set(&mut o, "at", arr_copy(r.get("at")));
    }
    Ok(o)
}
/// `makeReaders(c).pointRef`.
pub fn point_ref(p: Option<&Value>, c: &Ctx) -> Result<Value, String> {
    let Some(p) = p.filter(|p| jv::truthy(Some(p)) && jv::is_obj_like(Some(p))) else {
        return Err(t("model.design_features.ref.a_point_reference_is_missing", &[]));
    };
    let kind = p.get("kind").and_then(Value::as_str).unwrap_or("\u{0}");
    if kind == "sketch" && c.ty(p.get("sketch")) == Some("sketch") && ent_ok(p.get("entity")) {
        return Ok(jv::obj(vec![
            ("kind", "sketch".into()),
            ("sketch", p.get("sketch").cloned().unwrap_or(Value::Null)),
            ("entity", p.get("entity").cloned().unwrap_or(Value::Null)),
        ]));
    }
    if kind == "vertex" && vec3(p.get("p")) {
        let e = edge_ref(p.get("edge"), c)?;
        return Ok(jv::obj(vec![("kind", "vertex".into()), ("edge", e), ("p", arr_copy(p.get("p")))]));
    }
    if kind == "center" {
        // 0.16 MW.1548: the centre of a circular edge
        return Ok(jv::obj(vec![("kind", "center".into()), ("edge", edge_ref(p.get("edge"), c)?)]));
    }
    if kind == "ref" && c.ty(p.get("feature")) == Some("point") {
        return Ok(jv::obj(vec![("kind", "ref".into()), ("feature", p.get("feature").cloned().unwrap_or(Value::Null))]));
    }
    if kind == "fixed" && vec3(p.get("p")) {
        return Ok(jv::obj(vec![("kind", "fixed".into()), ("p", arr_copy(p.get("p")))]));
    }
    // 0.16 MW.1327: a snap mark of Move body (snap-marks.js MARK_KINDS)
    let mark = p.get("mark").and_then(Value::as_str);
    if kind == "mark" && mark.is_some_and(|m| MARK_KINDS.contains(&m)) && vec3(p.get("p")) {
        let mark = mark.unwrap_or("");
        let mut out = jv::obj(vec![("kind", "mark".into()), ("mark", mark.into()), ("p", arr_copy(p.get("p")))]);
        if mark == "body" {
            let ok = jv::as_arr(p.get("bodies")).is_some_and(|a| {
                !a.is_empty()
                    && a.len() <= 500
                    && a.iter().all(|b| {
                        b.as_str().is_some_and(|b| {
                            js::len16(b) <= 300 && re::body_id(b) && re::name_features(b).iter().all(|x| c.ids.contains(x))
                        })
                    })
            });
            if !ok {
                return Err(t("model.design_features.ref.a_point_reference_is_bad", &[]));
            }
            jv::set(&mut out, "bodies", arr_copy(p.get("bodies")));
        } else if mark == "face" || mark == "onface" || (mark == "onaxis" && jv::truthy(p.get("face"))) {
            jv::set(&mut out, "face", face_ref(p.get("face"), c)?);
        } else {
            jv::set(&mut out, "edge", edge_ref(p.get("edge"), c)?);
        }
        return Ok(out);
    }
    Err(t("model.design_features.ref.a_point_reference_is_bad", &[]))
}
/// `makeReaders(c).pathItem`.
pub fn path_item(it: Option<&Value>, c: &Ctx) -> Result<Value, String> {
    if let Some(it) = it.filter(|i| jv::truthy(Some(i)))
        && let Some(sk) = it.get("sketch").and_then(Value::as_str)
    {
        if !matches!(c.types.get(sk).map(String::as_str), Some("sketch" | "sketch3d")) {
            return Err(t("model.design_features.ref.a_path_sketch_is_bad", &[]));
        }
        let ents = it.get("entities");
        if !jv::nullish(ents) && !jv::as_arr(ents).is_some_and(|a| a.len() <= 500 && a.iter().all(|e| ent_ok(Some(e)))) {
            return Err(t("model.design_features.ref.a_path_curve_list_is_bad", &[]));
        }
        let mut o = jv::obj(vec![("sketch", sk.into())]);
        if jv::as_arr(ents).is_some() {
            jv::set(&mut o, "entities", arr_copy(ents));
        }
        return Ok(o);
    }
    if let Some(it) = it.filter(|i| jv::truthy(Some(i)))
        && jv::truthy(it.get("edge"))
    {
        return Ok(jv::obj(vec![("edge", edge_ref(it.get("edge"), c)?)]));
    }
    Err(t("model.design_features.ref.a_path_piece_is_bad", &[]))
}
/// `makeReaders(c).list`.
fn list(v: Option<&Value>, max: usize, key: &str, f: &mut dyn FnMut(&Value) -> Result<Value, String>) -> Result<Value, String> {
    let Some(a) = jv::as_arr(v).filter(|a| a.len() <= max) else { return Err(t(key, &[])) };
    let mut out = Vec::with_capacity(a.len());
    for x in a {
        out.push(f(x)?);
    }
    Ok(Value::Array(out))
}

fn opt(v: Option<&Value>, f: &dyn Fn(Option<&Value>) -> Result<Value, String>, key: &str, name: &str) -> Result<Value, String> {
    if jv::nullish(v) {
        return Ok(Value::Null);
    }
    wrap(f(v), key, name)
}

fn in_list(v: Option<&Value>, l: &[&str]) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| l.contains(&s))
}

/// `readStart(f, g, c)` (0.13 MW.6): where an extrude starts. Written back only when used, so an old part reads back
/// the same. A start from a face is refused for a revolve; `open` (a Hole): From a face may wait for its face.
pub(crate) fn read_start(f: &Value, g: &mut Value, c: &Ctx, name: &str, revolve: bool, open: bool) -> Result<(), String> {
    let start = f.get("start");
    if start.is_none() || matches!(start, Some(Value::Null)) || jv::is_str(start, "sketch") {
        return Ok(());
    }
    let bad = |key: &str| t(key, &[("name", F::from(name))]);
    let Some(s) = start.and_then(Value::as_str) else { return Err(bad("model.file.bad.the_start")) };
    if s != "offset" && !(s == "face" && !revolve) {
        return Err(bad("model.file.bad.the_start"));
    }
    if let Some(off) = f.get("startOffset")
        && !(off.is_number() && off.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= 1e6))
    {
        return Err(bad("model.file.bad.the_start_offset"));
    }
    jv::set(g, "start", s.into());
    if s == "offset" {
        let off = f.get("startOffset").and_then(Value::as_f64).unwrap_or(0.0);
        jv::set(g, "startOffset", jv::num(off));
    } else if !open || !jv::nullish(f.get("startFace")) {
        let sf = wrap(read_plane(f.get("startFace"), c, true), "model.file.in.its_start_face", name)?;
        jv::set(g, "startFace", sf);
    }
    Ok(())
}

/// hole-shape.js `readHoleShape(f, g, need)` (0.15 MW.649): the Print shape of a Hole. Written only when set.
fn read_hole_shape(f: &Value, g: &mut Value, name: &str) -> Result<(), String> {
    let used = |k: &str| !jv::nullish(f.get(k));
    let need = |cond: bool| if cond { Ok(()) } else { Err(err("holeshape.file.bad", name)) };
    need(!used("printShape") || in_list(f.get("printShape"), &["round", "teardrop", "flatroof", "auto"]))?;
    need(!used("roofTip") || num(f.get("roofTip"), 60.0, 120.0))?;
    need(!used("roundUpTo") || num(f.get("roundUpTo"), 1e-6, 1e6))?;
    if !used("printShape") || jv::is_str(f.get("printShape"), "round") {
        return Ok(());
    }
    jv::set(g, "printShape", f.get("printShape").cloned().unwrap_or(Value::Null));
    for k in ["roofTip", "roundUpTo"] {
        if used(k) {
            jv::set(g, k, f.get(k).cloned().unwrap_or(Value::Null));
        }
    }
    Ok(())
}

/// `readDesign(f, g, c)` → handled the type.
pub fn read_design(f: &Value, g: &mut Value, c: &Ctx) -> Result<bool, String> {
    let name = js::str_of(g.get("name"));
    let name = name.as_str();
    let need = |cond: bool, key: &str| if cond { Ok(()) } else { Err(err(key, name)) };
    let empty = Value::Array(Vec::new());
    let planes = |n: usize| -> Result<Value, String> {
        let src = f.get("planes").filter(|v| !v.is_null()).unwrap_or(&empty);
        wrap(list(Some(src), n, "model.file.list.the_plane_list", &mut |p| read_plane(Some(p), c, true)), "model.file.in.its_planes", name)
    };
    let points = |n: usize| -> Result<Value, String> {
        let src = f.get("points").filter(|v| !v.is_null()).unwrap_or(&empty);
        wrap(list(Some(src), n, "model.file.list.the_point_list", &mut |p| point_ref(Some(p), c)), "model.file.in.its_points", name)
    };
    let dirf = |a: Option<&Value>| read_dir(a, c, true);
    let facef = |a: Option<&Value>| face_ref(a, c);
    let edgef = |a: Option<&Value>| edge_ref(a, c);
    let ty = jv::s(f, "type");
    let or0 = |v: Option<&Value>, d: f64| v.filter(|x| !x.is_null()).cloned().unwrap_or_else(|| jv::num(d));
    match ty {
        "plane" => {
            need(in_list(f.get("mode"), &PLANE_MODES), "model.file.bad.the_plane_type")?;
            need(num_d(Some(&or0(f.get("d"), 0.0))), "model.file.bad.the_distance")?;
            need(num(Some(&or0(f.get("angle"), 0.0)), -360.0, 360.0), "model.file.bad.the_angle")?;
            let pl = planes(2)?;
            let ax = opt(f.get("axis"), &dirf, "model.file.in.its_axis", name)?;
            let pts = points(3)?;
            let fc = opt(f.get("face"), &facef, "model.file.in.its_face", name)?;
            let ed = opt(f.get("edge"), &edgef, "model.file.in.its_edge", name)?;
            for (k, v) in [
                ("mode", f.get("mode").cloned().unwrap_or(Value::Null)),
                ("planes", pl),
                ("d", or0(f.get("d"), 0.0)),
                ("angle", or0(f.get("angle"), 0.0)),
                ("axis", ax),
                ("points", pts),
                ("face", fc),
                ("edge", ed),
                ("flip", jv::is_true(f.get("flip")).into()),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "axis" => {
            need(in_list(f.get("mode"), &AXIS_MODES), "model.file.bad.the_axis_type")?;
            let pl = planes(2)?;
            let pts = points(2)?;
            let fc = opt(f.get("face"), &facef, "model.file.in.its_face", name)?;
            let ed = opt(f.get("edge"), &edgef, "model.file.in.its_edge", name)?;
            for (k, v) in
                [("mode", f.get("mode").cloned().unwrap_or(Value::Null)), ("planes", pl), ("points", pts), ("face", fc), ("edge", ed)]
            {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "point" => {
            need(in_list(f.get("mode"), &POINT_MODES), "model.file.bad.the_point_type")?;
            need(f.get("p").is_none() || vec3(f.get("p")), "model.file.bad.the_coordinates")?;
            let pts = points(2)?;
            let ed = opt(f.get("edge"), &edgef, "model.file.in.its_edge", name)?;
            let p = if jv::truthy(f.get("p")) { arr_copy(f.get("p")) } else { jv::nums(&[0.0, 0.0, 0.0]) };
            for (k, v) in [("mode", f.get("mode").cloned().unwrap_or(Value::Null)), ("points", pts), ("edge", ed), ("p", p)] {
                jv::set(g, k, v);
            }
            if !jv::nullish(f.get("planes")) {
                let pl = planes(3)?;
                jv::set(g, "planes", pl);
            }
            if !jv::nullish(f.get("axis")) {
                let ax = opt(f.get("axis"), &dirf, "model.file.in.its_axis", name)?;
                jv::set(g, "axis", ax);
            }
            if !jv::nullish(f.get("face")) {
                let fc = opt(f.get("face"), &facef, "model.file.in.its_face", name)?;
                jv::set(g, "face", fc);
            }
            if jv::is_true(f.get("flip")) {
                jv::set(g, "flip", true.into());
            }
            Ok(true)
        }
        "sweep" => {
            need(c.ty(f.get("sketch")) == Some("sketch"), "model.file.bad.its_profile_sketch")?;
            need(in_list(f.get("op"), &OPS), "model.file.bad.the_operation")?;
            need(in_list(f.get("orient"), &ORIENTS), "model.file.bad.the_orientation")?;
            need(num(Some(&or0(f.get("scale"), 1.0)), 1e-3, 1e3), "model.file.bad.the_end_scale")?;
            need(f.get("twist").is_none() || num(f.get("twist"), -3600.0, 3600.0), "model.file.bad.the_twist")?; // 0.14 MW.226
            need(
                f.get("helix").is_none()
                    || f.get("helix").and_then(Value::as_str).is_some_and(|h| c.types.get(h).map(String::as_str) == Some("helix")),
                "model.file.bad.the_helix_path",
            )?; // 0.14 MW.536
            let path = wrap(
                list(f.get("path"), 200, "model.file.list.the_path", &mut |p| {
                    if p.get("curve").is_some_and(Value::is_string) { read_curve_item(p) } else { path_item(Some(p), c) }
                }),
                "model.file.in.its_path",
                name,
            )?;
            let bin = opt(f.get("binormal"), &dirf, "model.file.in.its_direction", name)?;
            let guide = opt(
                f.get("guide"),
                &|v| list(v, 200, "model.file.list.the_guide", &mut |p| path_item(Some(p), c)),
                "model.file.in.its_guide",
                name,
            )?;
            for (k, v) in [
                ("sketch", f.get("sketch").cloned().unwrap_or(Value::Null)),
                ("path", path),
                ("op", f.get("op").cloned().unwrap_or(Value::Null)),
                ("orient", f.get("orient").cloned().unwrap_or(Value::Null)),
                ("binormal", bin),
                ("guide", guide),
                ("scale", or0(f.get("scale"), 1.0)),
            ] {
                jv::set(g, k, v);
            }
            if jv::truthy(f.get("twist")) {
                jv::set(g, "twist", f.get("twist").cloned().unwrap_or(Value::Null)); // written only when used
            }
            need(f.get("taper").is_none() || num(f.get("taper"), -89.0, 89.0), "model.file.bad.the_taper_angle")?;
            if jv::truthy(f.get("taper")) {
                jv::set(g, "taper", f.get("taper").cloned().unwrap_or(Value::Null)); // 0.16 MW.1263
            }
            if jv::truthy(f.get("helix")) {
                jv::set(g, "helix", f.get("helix").cloned().unwrap_or(Value::Null)); // 0.14 MW.536
            }
            need(f.get("profileAt").is_none() || in_list(f.get("profileAt"), &["drawn", "start"]), "model.file.bad.the_orientation")?;
            need(f.get("profileTurn").is_none() || num(f.get("profileTurn"), -360.0, 360.0), "model.file.bad.the_twist")?;
            if jv::is_str(f.get("profileAt"), "start") {
                jv::set(g, "profileAt", "start".into()); // MW.1662
                if jv::truthy(f.get("profileTurn")) {
                    jv::set(g, "profileTurn", f.get("profileTurn").cloned().unwrap_or(Value::Null));
                }
            }
            Ok(true)
        }
        "loft" => {
            need(in_list(f.get("op"), &OPS), "model.file.bad.the_operation")?;
            let secs = wrap(
                list(f.get("sections"), 100, "model.file.list.the_section_list", &mut |s| {
                    if jv::truthy(Some(s))
                        && let Some(sk) = s.get("sketch").and_then(Value::as_str)
                    {
                        if c.types.get(sk).map(String::as_str) != Some("sketch") {
                            return Err(t("model.design_features.ref.a_section_sketch_is_bad", &[]));
                        }
                        return Ok(jv::obj(vec![("sketch", sk.into())]));
                    }
                    if jv::truthy(Some(s)) && jv::truthy(s.get("face")) {
                        return Ok(jv::obj(vec![("face", face_ref(s.get("face"), c)?)]));
                    }
                    if jv::truthy(Some(s)) && jv::truthy(s.get("point")) {
                        return Ok(jv::obj(vec![("point", point_ref(s.get("point"), c)?)]));
                    }
                    Err(t("model.design_features.ref.a_section_is_bad", &[]))
                }),
                "model.file.in.its_sections",
                name,
            )?;
            jv::set(g, "sections", secs);
            jv::set(g, "op", f.get("op").cloned().unwrap_or(Value::Null));
            jv::set(g, "ruled", jv::is_true(f.get("ruled")).into());
            if !jv::nullish(f.get("rails")) {
                let r = wrap(
                    list(f.get("rails"), 200, "model.file.list.the_rail_list", &mut |p| path_item(Some(p), c)),
                    "model.file.in.its_guide_rails",
                    name,
                )?;
                if !jv::arr(Some(&r)).is_empty() {
                    jv::set(g, "rails", r);
                }
            }
            if f.get("railTol").is_some() {
                need(num(f.get("railTol"), 1e-7, 10.0), "model.file.bad.the_rail_tolerance")?;
                jv::set(g, "railTol", f.get("railTol").cloned().unwrap_or(Value::Null));
            }
            Ok(true)
        }
        "draft" => {
            need(num(f.get("angle"), -89.0, 89.0), "model.file.bad.the_angle")?;
            let faces = wrap(
                list(f.get("faces"), 500, "model.file.list.the_face_list", &mut |r| face_ref(Some(r), c)),
                "model.file.in.its_faces",
                name,
            )?;
            let neutral = wrap(read_plane(f.get("neutral"), c, true), "model.file.in.its_neutral_plane", name)?;
            let pull = opt(f.get("pull"), &dirf, "model.file.in.its_pull_direction", name)?;
            for (k, v) in
                [("faces", faces), ("neutral", neutral), ("pull", pull), ("angle", f.get("angle").cloned().unwrap_or(Value::Null))]
            {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "extrude" => {
            need(f.get("offset").is_none() || num(f.get("offset"), -1e6, 1e6), "model.file.bad.the_offset")?;
            need(f.get("depth2").is_none() || num(f.get("depth2"), 1e-6, 1e6), "model.file.bad.the_second_depth")?;
            need(f.get("taper").is_none() || num(f.get("taper"), -89.0, 89.0), "model.file.bad.the_taper_angle")?;
            need(jv::nullish(f.get("taper2")) || num(f.get("taper2"), -89.0, 89.0), "model.file.bad.the_taper_angle")?; // 0.14 MW.341
            need(f.get("twist").is_none() || num(f.get("twist"), -3600.0, 3600.0), "model.file.bad.the_twist")?;
            let edges_ok = match f.get("taperEdges") {
                None => true,
                Some(Value::Array(a)) => {
                    a.len() <= 500 && a.iter().all(|id| id.as_str().is_some_and(|s| !s.is_empty() && js::len16(s) <= 64))
                }
                _ => false,
            };
            need(edges_ok, "model.file.bad.the_taper_edges")?;
            need(f.get("depthSq").is_none() || f.get("depthSq").is_some_and(Value::is_boolean), "model.file.bad.the_direction")?;
            let regions_ok = match f.get("regions") {
                None | Some(Value::Null) => true,
                Some(Value::Array(a)) => {
                    a.len() <= 200
                        && a.iter().all(|p| jv::as_arr(Some(p)).is_some_and(|q| q.len() == 2 && q.iter().all(|v| num_d(Some(v)))))
                }
                _ => false,
            };
            need(regions_ok, "model.file.bad.the_picked_regions")?;
            let upto = opt(f.get("upto"), &|p| read_plane(p, c, true), "model.file.in.the_face_it_goes_up_to", name)?;
            let vertex = opt(f.get("vertex"), &|p| point_ref(p, c), "model.file.in.its_vertex", name)?;
            let regions = match f.get("regions") {
                Some(Value::Array(a)) => Value::Array(a.iter().map(|p| arr_copy(Some(p))).collect()),
                _ => Value::Null,
            };
            let dir = opt(
                f.get("dir"),
                &|a| {
                    let kind = a.filter(|x| jv::truthy(Some(x))).map(|x| x.get("kind"));
                    if kind.is_some_and(|k| jv::is_str(k, "normal")) {
                        let mut o = jv::obj(vec![("kind", "normal".into())]);
                        if let Some(fc) = a.and_then(|x| x.get("face")).filter(|x| jv::truthy(Some(x))) {
                            jv::set(&mut o, "face", face_ref(Some(fc), c)?);
                        }
                        Ok(o)
                    } else if kind.is_some_and(|k| jv::is_str(k, "points")) {
                        let mut o = jv::obj(vec![("kind", "points".into())]);
                        for k in ["a", "b"] {
                            if let Some(p) = a.and_then(|x| x.get(k)).filter(|x| jv::truthy(Some(x))) {
                                jv::set(&mut o, k, point_ref(Some(p), c)?);
                            }
                        }
                        Ok(o)
                    } else {
                        read_dir(a, c, true)
                    }
                },
                "model.file.in.its_direction",
                name,
            )?;
            let depth_sq = if jv::truthy(f.get("dir")) { jv::is_true(f.get("depthSq")) } else { false };
            let mut seen: Vec<Value> = Vec::new();
            for e in jv::arr(f.get("taperEdges")) {
                if !seen.contains(e) {
                    seen.push(e.clone());
                }
            }
            let extra = [
                ("upto", upto, Value::Null),
                ("vertex", vertex, Value::Null),
                ("offset", or0(f.get("offset"), 0.0), jv::num(0.0)),
                ("two", jv::is_true(f.get("two")).into(), false.into()),
                ("depth2", or0(f.get("depth2"), 10.0), jv::num(10.0)),
                ("taper", or0(f.get("taper"), 0.0), jv::num(0.0)),
                ("taper2", f.get("taper2").cloned().unwrap_or(Value::Null), Value::Null),
                ("regions", regions, Value::Null),
                ("twist", or0(f.get("twist"), 0.0), jv::num(0.0)),
                ("dir", dir, Value::Null),
                ("depthSq", depth_sq.into(), false.into()),
                ("taperEdges", Value::Array(seen), Value::Array(vec![])),
            ];
            for (k, v, d) in extra {
                if jv::stringify(&v) != jv::stringify(&d) {
                    jv::set(g, k, v);
                }
            }
            read_start(f, g, c, name, false, false)?;
            crate::design_features::read_thin(f, g)?;
            Ok(true)
        }
        "hole" => {
            need(f.get("csinkD").is_none() || num(f.get("csinkD"), 1e-6, 1e6), "model.file.bad.the_countersink_diameter")?;
            need(
                f.get("csinkAngle").is_none() || matches!(jv::as_num(f.get("csinkAngle")), Some(x) if x == 90.0 || x == 82.0),
                "model.file.bad.the_countersink_angle",
            )?;
            need(
                f.get("size").is_none()
                    || f.get("size").and_then(Value::as_str).is_some_and(|s| crate::threads_inch::hole_thread(s).is_some()),
                "model.file.bad.the_thread_size",
            )?;
            need(jv::nullish(f.get("threadDepth")) || num(f.get("threadDepth"), 1e-6, 1e6), "model.file.bad.the_thread_depth")?;
            let kind = jv::s(f, "kind");
            if kind == "csink" || kind == "tapped" || f.get("csinkD").is_some() || f.get("size").is_some() {
                let nn = |k: &str, d: Value| f.get(k).filter(|v| !v.is_null()).cloned().unwrap_or(d);
                jv::set(g, "csinkD", nn("csinkD", jv::num(12.0)));
                jv::set(g, "csinkAngle", nn("csinkAngle", jv::num(90.0)));
                jv::set(g, "size", nn("size", "M6".into()));
                jv::set(g, "threadDepth", nn("threadDepth", Value::Null));
            }
            crate::design_features::read_hole_screw(f, g, c)?;
            read_hole_shape(f, g, name)?; // 0.15 MW.649: the Print shape
            read_start(f, g, c, name, false, true)?; // MW.1754
            Ok(true)
        }
        "chamfer" => {
            need(
                f.get("mode").is_none() || in_list(f.get("mode"), &["equal", "two", "angle", "corner"]),
                "model.file.bad.the_chamfer_type",
            )?;
            need(f.get("d2").is_none() || num(f.get("d2"), 1e-6, 1e5), "model.file.bad.the_second_distance")?;
            need(f.get("angle").is_none() || num(f.get("angle"), 1e-3, 89.999), "model.file.bad.the_angle")?;
            need(f.get("cornerCut").is_none() || in_list(f.get("cornerCut"), &["flat", "miter"]), "model.file.bad.the_chamfer_type")?;
            if jv::truthy(f.get("cornerCut")) && !jv::is_str(f.get("mode"), "corner") {
                jv::set(g, "cornerCut", f.get("cornerCut").cloned().unwrap_or(Value::Null)); // MW.1623
            }
            if jv::is_str(f.get("mode"), "corner") {
                // MW.769: one distance, or three (d, d2, d3)
                jv::set(g, "mode", "corner".into());
                need(f.get("three").is_none() || f.get("three").is_some_and(Value::is_boolean), "model.file.bad.the_chamfer_type")?;
                if jv::truthy(f.get("three")) {
                    need(num(f.get("d2"), 1e-6, 1e5) && num(f.get("d3"), 1e-6, 1e5), "model.file.bad.the_second_distance")?;
                    jv::set(g, "three", true.into());
                    jv::set(g, "d2", f.get("d2").cloned().unwrap_or(Value::Null));
                    jv::set(g, "d3", f.get("d3").cloned().unwrap_or(Value::Null));
                }
                return Ok(true);
            }
            if jv::truthy(f.get("mode")) && !jv::is_str(f.get("mode"), "equal") {
                let d2 = f.get("d2").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| g.get("d").cloned().unwrap_or(Value::Null));
                jv::set(g, "mode", f.get("mode").cloned().unwrap_or(Value::Null));
                jv::set(g, "d2", d2);
                jv::set(g, "angle", f.get("angle").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| jv::num(45.0)));
                jv::set(g, "flip", jv::is_true(f.get("flip")).into());
            }
            Ok(true)
        }
        "fillet" => {
            need(jv::nullish(f.get("by")) || jv::is_str(f.get("by"), "width"), "model.file.bad.the_size_by")?;
            if !jv::nullish(f.get("full")) {
                // MW.891: a Full round: the faces it takes (radius worked out, not typed)
                need(!jv::is_str(f.get("by"), "width") && jv::nullish(f.get("r2")), "model.file.bad.full_round_with")?;
                let faces = wrap(
                    list(f.get("full"), 500, "model.file.list.the_face_list", &mut |r| face_ref(Some(r), c)),
                    "model.file.in.its_faces",
                    name,
                )?;
                jv::set(g, "full", faces);
                return Ok(true);
            }
            if jv::is_str(f.get("by"), "width") {
                need(num(f.get("w"), 1e-6, 1e5), "model.file.bad.the_width")?;
                need(jv::nullish(f.get("r2")), "model.file.bad.width_and_end_radius")?;
                jv::set(g, "by", "width".into());
                jv::set(g, "w", f.get("w").cloned().unwrap_or(Value::Null));
                return Ok(true);
            }
            need(jv::nullish(f.get("r2")) || num(f.get("r2"), 1e-6, 1e5), "model.file.bad.the_end_radius")?;
            if jv::as_num(f.get("r2")).is_some() {
                jv::set(g, "r2", f.get("r2").cloned().unwrap_or(Value::Null));
                jv::set(g, "flip", jv::is_true(f.get("flip")).into());
            }
            Ok(true)
        }
        "toolgroove" => {
            // MW.1530
            let tool = f.get("tool").filter(|t| jv::truthy(Some(t)));
            let tg = |k: &str| tool.and_then(|t| t.get(k));
            let kind = tg("kind").and_then(Value::as_str).unwrap_or("");
            let bull_ok = kind != "bull"
                || (num(tg("cornerR"), 1e-3, 1e5)
                    && jv::finite(tg("cornerR")).zip(jv::finite(tg("d"))).is_some_and(|(r, d)| r <= d / 2.0 + 1e-9));
            need(["flat", "ball", "bull", "sphere"].contains(&kind) && num(tg("d"), 1e-3, 1e5) && bull_ok, "toolgroove.file.tool")?;
            need(in_list(f.get("op"), &OPS), "model.file.bad.the_operation")?;
            need(num(Some(&or0(f.get("depth"), 0.0)), -1e6, 1e6), "model.file.bad.the_distance")?;
            need(jv::nullish(f.get("shank")) || num(f.get("shank"), 1e-3, 1e6), "model.file.bad.the_distance")?;
            let mut tv = jv::obj(vec![("kind", kind.into()), ("d", tg("d").cloned().unwrap_or(Value::Null))]);
            if kind == "bull" {
                jv::set(&mut tv, "cornerR", tg("cornerR").cloned().unwrap_or(Value::Null));
            }
            if let Some(n) = tg("name").and_then(Value::as_str).filter(|n| !n.is_empty()) {
                let cleaned: String = n.chars().filter(|c| !matches!(*c, '\u{0}'..='\u{1f}' | '\u{7f}')).collect();
                jv::set(&mut tv, "name", js::slice16(&cleaned, 80).into());
            }
            let empty = Value::Array(Vec::new());
            let path_src = f.get("path").filter(|v| !v.is_null()).unwrap_or(&empty);
            let path = wrap(
                list(Some(path_src), 200, "model.file.list.the_path", &mut |p| {
                    if p.get("curve").is_some_and(Value::is_string) { read_curve_item(p) } else { path_item(Some(p), c) }
                }),
                "model.file.in.its_path",
                name,
            )?;
            for (k, v) in [
                ("tool", tv),
                ("path", path),
                ("depth", or0(f.get("depth"), 0.0)),
                ("shank", f.get("shank").cloned().filter(|v| !v.is_null()).unwrap_or(Value::Null)),
                ("op", f.get("op").cloned().unwrap_or(Value::Null)),
            ] {
                jv::set(g, k, v);
            }
            if !jv::nullish(f.get("moves")) {
                let pt = |p: Option<&Value>| jv::as_arr(p).is_some_and(|a| a.len() == 3 && a.iter().all(|v| num(Some(v), -1e7, 1e7)));
                let moves_ok = jv::as_arr(f.get("moves")).is_some_and(|ms| {
                    (1..=500).contains(&ms.len())
                        && ms.iter().all(|m| {
                            jv::truthy(Some(m))
                                && pt(m.get("a"))
                                && pt(m.get("b"))
                                && (jv::is_str(m.get("k"), "line")
                                    || (jv::is_str(m.get("k"), "arc")
                                        && jv::as_arr(m.get("c"))
                                            .is_some_and(|c| c.len() == 2 && c.iter().all(|v| num(Some(v), -1e7, 1e7)))
                                        && num(m.get("sweep"), -1000.0, 1000.0)))
                        })
                });
                need(moves_ok, "toolgroove.file.moves")?;
                let mv: Vec<Value> = jv::arr(f.get("moves"))
                    .iter()
                    .map(|m| {
                        let mut o = jv::obj(vec![
                            ("k", m.get("k").cloned().unwrap_or(Value::Null)),
                            ("a", arr_copy(m.get("a"))),
                            ("b", arr_copy(m.get("b"))),
                        ]);
                        if jv::is_str(m.get("k"), "arc") {
                            jv::set(&mut o, "c", arr_copy(m.get("c")));
                            jv::set(&mut o, "sweep", m.get("sweep").cloned().unwrap_or(Value::Null));
                        }
                        o
                    })
                    .collect();
                jv::set(g, "moves", Value::Array(mv));
                if jv::truthy(f.get("frame")) {
                    let fr = f.get("frame");
                    need(["o", "x", "y", "z"].iter().all(|k| pt(fr.and_then(|x| x.get(k)))), "toolgroove.file.moves")?;
                    let mut o = jv::obj(vec![]);
                    for k in ["o", "x", "y", "z"] {
                        jv::set(&mut o, k, arr_copy(fr.and_then(|x| x.get(k))));
                    }
                    jv::set(g, "frame", o);
                }
            }
            Ok(true)
        }
        "pipe" => {
            // 0.14 MW.243
            need(in_list(f.get("op"), &OPS), "model.file.bad.the_operation")?;
            need(num(f.get("d"), 1e-6, 1e6), "model.file.bad.the_pipe_diameter")?;
            need(num(Some(&or0(f.get("wall"), 0.0)), 0.0, 1e6), "model.file.bad.the_pipe_wall")?;
            need(num(Some(&or0(f.get("bend"), 0.0)), 0.0, 1e6), "model.file.bad.the_bend_radius")?;
            let path =
                wrap(list(f.get("path"), 200, "model.file.list.the_path", &mut |p| path_item(Some(p), c)), "model.file.in.its_path", name)?;
            for (k, v) in [
                ("path", path),
                ("op", f.get("op").cloned().unwrap_or(Value::Null)),
                ("d", f.get("d").cloned().unwrap_or(Value::Null)),
                ("wall", or0(f.get("wall"), 0.0)),
                ("bend", or0(f.get("bend"), 0.0)),
                ("capped", jv::is_true(f.get("capped")).into()),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// `DESIGN_LABELS[type]` (truthy).
pub fn is_design_type(ty: &str) -> bool {
    matches!(ty, "plane" | "axis" | "point" | "sweep" | "loft" | "draft" | "pipe" | "toolgroove") || proto_key(ty)
}
/// `SURFACE_LABELS[type]`.
pub fn is_surface_type(ty: &str) -> bool {
    matches!(ty, "form" | "formfill" | "patch" | "surfloft" | "stitch" | "thicken" | "offsetsurf" | "extendsurf" | "trimsurf" | "gordon")
        || proto_key(ty)
}
/// `BODY_LABELS[type]`.
pub fn is_body_type(ty: &str) -> bool {
    matches!(ty, "combine" | "movebody" | "scalebody" | "pathpattern") || proto_key(ty)
}
/// `SHEET_LABELS[type]`.
pub fn is_sheet_type(ty: &str) -> bool {
    crate::sheetmetal::is_sheet_type(ty)
}

/// `usesDesign(part)`.
pub fn uses_design(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| {
        let ty = jv::s(f, "type");
        let obj_ref =
            |d: Option<&Value>| d.is_some_and(|d| jv::truthy(Some(d)) && jv::is_obj_like(Some(d)) && jv::is_str(d.get("kind"), "ref"));
        is_design_type(ty)
            || in_list(f.get("end"), &["upto", "next", "vertex", "offset"])
            || jv::truthy(f.get("two"))
            || jv::truthy(f.get("taper"))
            || jv::truthy(f.get("regions"))
            || jv::is_str(f.get("kind"), "csink")
            || jv::is_str(f.get("kind"), "tapped")
            || (jv::truthy(f.get("mode")) && ty == "chamfer" && !jv::is_str(f.get("mode"), "equal"))
            || jv::as_num(f.get("r2")).is_some()
            || (ty == "revolve" && f.get("axis").is_some_and(|a| jv::truthy(Some(a)) && jv::is_obj_like(Some(a))))
            || jv::is_str(f.get("start"), "offset")
            || jv::is_str(f.get("start"), "face")
            || f.get("plane").is_some_and(|p| jv::truthy(Some(p)) && jv::is_str(p.get("kind"), "ref"))
            || obj_ref(f.get("dir"))
            || obj_ref(f.get("axis"))
    })
}

// ---------------------------------------------------------------- bodies.js

/// `goodBody(id)`.
pub fn good_body(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| js::len16(s) <= 300 && re::body_id(s))
}

/// `bodiesDeps(f)` (the 0.17 one: Weld, Split, Cells, Slide pocket, sides and the frames of Move and Scale body too; `bodies_rows`).
pub fn bodies_deps(f: &Value) -> Vec<String> {
    crate::bodies_rows::bodies_deps_full(f)
}

const COMBINE_OPS: [&str; 3] = ["join", "cut", "intersect"];
const MOVE_MODES: [&str; 6] = ["translate", "points", "rotate", "align", "frames", "space"];
const FRAME_KINDS: [&str; 3] = ["corner", "face", "points"];
const FRAME_NUMBERS: [&str; 6] = ["ox", "oy", "oz", "rx", "ry", "rz"];
const PATH_SPACING: [&str; 4] = ["equal", "distance", "length", "chord"];
const PATH_ORIENT: [&str; 2] = ["path", "fixed"];
const SPLIT_KEEP: [&str; 3] = ["both", "positive", "negative"];
const SPLIT_JOINS: [&str; 3] = ["none", "peg", "dowel"];
const SPLIT_MAX_PIECES: f64 = 10.0;
const POCKET_BACKS: [&str; 2] = ["flat", "fitted"];
const COMBINE_OPT_KEYS: [&str; 3] = ["tol", "merge", "each"];
const COMBINE_TOL_MAX: f64 = 1000.0;
/// `OFFSET_MAX`: the largest an Offset body or a Combine's cut gap may be (mm).
pub const OFFSET_MAX: f64 = 10.0;
/// `RIB_DRAFT_MAX` and `RIB_DRAFT_AT` (rib.js).
const RIB_DRAFT_MAX: f64 = 30.0;
const RIB_DRAFT_AT: [&str; 2] = ["edge", "root"];
const FILL_MAX_PLANES: usize = 10;
const FILL_MAX_KEEP: usize = 100;
/// `WELD_PROCESSES` (weld-process.js).
pub const WELD_PROCESSES: [&str; 5] = ["", "stick", "wire", "tig", "spot"];

fn bad_ref() -> String {
    t("model.bodies.bad_ref", &[])
}
fn field_err(name: &str, field: &str) -> String {
    t("model.file.bad.field", &[("name", F::from(name)), ("field", F::from(field))])
}
fn is_obj_not_arr(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_)))
}
fn is_zero(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Number(n)) if n.as_f64() == Some(0.0))
}
fn eq_true(f: &Value, k: &str) -> bool {
    jv::is_true(f.get(k))
}
/// `readFrame(r, R)`: a frame of a Move between two parts or two places (corner, face, three points).
pub fn read_frame(r: Option<&Value>, c: &Ctx) -> Result<Value, String> {
    let Some(r) = r.filter(|r| jv::truthy(Some(r)) && jv::is_obj_like(Some(r))) else { return Err(bad_ref()) };
    let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
    if !FRAME_KINDS.contains(&kind) {
        return Err(bad_ref());
    }
    Ok(match kind {
        "corner" => {
            let x = edge_ref(r.get("x"), c)?;
            let y = edge_ref(r.get("y"), c)?;
            jv::obj(vec![("kind", "corner".into()), ("x", x), ("y", y)])
        }
        "face" => {
            let face = face_ref(r.get("face"), c)?;
            let edge = edge_ref(r.get("edge"), c)?;
            let end: i64 = if jv::as_num(r.get("end")) == Some(1.0) { 1 } else { 0 };
            jv::obj(vec![("kind", "face".into()), ("face", face), ("edge", edge), ("end", end.into())])
        }
        _ => {
            let origin = point_ref(r.get("origin"), c)?;
            let x = point_ref(r.get("x"), c)?;
            let xy = point_ref(r.get("xy"), c)?;
            jv::obj(vec![("kind", "points".into()), ("origin", origin), ("x", x), ("xy", xy)])
        }
    })
}
/// `readLine(r, c, R)`: a line a Move aligns by: an edge, the axis of a round face, or a direction.
pub fn read_line(r: Option<&Value>, c: &Ctx) -> Result<Value, String> {
    let Some(r) = r.filter(|r| jv::truthy(Some(r)) && jv::is_obj_like(Some(r))) else { return Err(bad_ref()) };
    match r.get("kind").and_then(Value::as_str) {
        Some("edge") => Ok(jv::obj(vec![("kind", "edge".into()), ("edge", edge_ref(r.get("edge"), c)?)])),
        Some("round") => Ok(jv::obj(vec![("kind", "round".into()), ("face", face_ref(r.get("face"), c)?)])),
        _ => read_dir(Some(r), c, true),
    }
}
/// `readCurveItem(it)` (path-joined.js): a Surfaces curve as a Path pattern's path piece.
pub fn read_curve_item(it: &Value) -> Result<Value, String> {
    let st = |v: Option<&Value>, max: usize| v.and_then(Value::as_str).is_some_and(|s| !s.is_empty() && js::len16(s) <= max);
    if !st(it.get("curve"), 64)
        || (it.get("key").is_some() && !st(it.get("key"), 40))
        || (it.get("name").is_some() && !st(it.get("name"), 200))
    {
        return Err(t("model.design_features.ref.a_path_piece_is_bad", &[]));
    }
    let mut o = jv::obj(vec![("curve", it["curve"].clone())]);
    for k in ["key", "name"] {
        if let Some(v) = it.get(k) {
            jv::set(&mut o, k, v.clone());
        }
    }
    Ok(o)
}

/// `readBodies(f, g, c, R)` → handled the type (0.17.0: Combine's targets, gap, sides and options, Slide pocket, the frames and lines of
/// Move body, Scale body's Match size, Split, Offset body, Remove, Separate, Web, Cells, Boundary fill, Panels, Weld, Envelope and Path pattern's
/// Surfaces curves).
pub fn read_bodies(f: &Value, g: &mut Value, c: &Ctx) -> Result<bool, String> {
    let name = js::str_of(g.get("name"));
    let name = name.as_str();
    let need = |cond: bool, key: &str| if cond { Ok(()) } else { Err(err(key, name)) };
    let need_f = |cond: bool, field: &str| if cond { Ok(()) } else { Err(field_err(name, field)) };
    let body = |b: &Value| -> Result<Value, String> {
        if !good_body(Some(b)) || !re::body_features(jv::as_str(Some(b)).unwrap_or("")).iter().all(|x| c.has_str(x)) {
            return Err(bad_ref());
        }
        Ok(b.clone())
    };
    let bodies = |v: Option<&Value>| -> Result<Value, String> {
        let Some(a) = jv::as_arr(v).filter(|a| a.len() <= 500) else { return Err(err("model.file.bad.its_body_list", name)) };
        let r: Result<Vec<Value>, String> = a.iter().map(body).collect();
        Ok(Value::Array(wrap(r, "model.file.in.its_bodies", name)?))
    };
    let body_opt = |v: Option<&Value>, key: &str| -> Result<Value, String> {
        if jv::nullish(v) { Ok(Value::Null) } else { wrap(body(v.unwrap_or(&Value::Null)), key, name) }
    };
    let or_d = |k: &str, d: f64| f.get(k).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| jv::num(d));
    let empty = Value::Array(Vec::new());
    let bodies_or_empty = |k: &str| bodies(Some(f.get(k).filter(|v| !v.is_null()).unwrap_or(&empty)));
    let plane_list = |key: &str| -> Result<Value, String> {
        let r: Result<Vec<Value>, String> = jv::arr(f.get("planes")).iter().map(|p| read_plane(Some(p), c, true)).collect();
        Ok(Value::Array(wrap(r, key, name)?))
    };
    // a direction given as a face, an edge or a plain direction
    let dir_of = |d: &Value| -> Result<Value, String> {
        wrap(
            match jv::s(d, "kind") {
                "face" => face_ref(d.get("face"), c).map(|x| jv::obj(vec![("kind", "face".into()), ("face", x)])),
                "edge" => edge_ref(d.get("edge"), c).map(|x| jv::obj(vec![("kind", "edge".into()), ("edge", x)])),
                _ => read_dir(Some(d), c, true),
            },
            "model.file.in.its_axis",
            name,
        )
    };
    // MW.1443: `sides`: only sideways
    let read_sides = |g: &mut Value| -> Result<(), String> {
        let Some(s) = f.get("sides").filter(|v| !v.is_null()) else { return Ok(()) };
        let ok = is_obj_not_arr(Some(s)) && s.as_object().is_some_and(|o| o.len() == 1) && {
            let axis = s.get("axis").and_then(Value::as_str);
            axis.is_some_and(|a| ["x", "y", "z"].contains(&a))
                || s.get("ref").is_some_and(|r| jv::truthy(Some(r)) && jv::is_obj_like(Some(r)))
        };
        need_f(ok, "sides")?;
        let v = if jv::truthy(s.get("axis")) {
            jv::obj(vec![("axis", s["axis"].clone())])
        } else {
            let r = &s["ref"];
            jv::obj(vec![("ref", dir_of(r)?)])
        };
        jv::set(g, "sides", v);
        Ok(())
    };
    match jv::s(f, "type") {
        "combine" => {
            need(in_list(f.get("op"), &COMBINE_OPS), "model.file.bad.the_operation")?;
            let target = body_opt(f.get("target"), "model.file.in.its_target")?;
            let tools = bodies(f.get("tools"))?;
            jv::set(g, "op", f["op"].clone());
            jv::set(g, "target", target);
            jv::set(g, "tools", tools);
            jv::set(g, "keep", eq_true(f, "keep").into());
            if eq_true(f, "keepTarget") {
                jv::set(g, "keepTarget", true.into());
            }
            if let Some(ts) = f.get("targets").filter(|v| !v.is_null()) {
                let list = bodies(Some(ts))?;
                let mut more: Vec<Value> = Vec::new();
                for x in jv::arr(Some(&list)) {
                    if !more.contains(x) && g.get("target") != Some(x) {
                        more.push(x.clone());
                    }
                }
                if jv::nullish(g.get("target")) || !jv::truthy(g.get("target")) {
                    if !more.is_empty() {
                        let first = more.remove(0);
                        jv::set(g, "target", first);
                    }
                }
                if !more.is_empty() {
                    jv::set(g, "targets", Value::Array(more));
                }
            }
            if eq_true(f, "keepRemoved") && jv::is_str(f.get("op"), "cut") {
                jv::set(g, "keepRemoved", true.into());
            }
            if f.get("gap").is_some() && !is_zero(f.get("gap")) {
                need_f(num(f.get("gap"), 0.0, OFFSET_MAX), "gap")?;
                if jv::is_str(f.get("op"), "cut") {
                    jv::set(g, "gap", f["gap"].clone());
                }
            }
            if jv::n(g, "gap") > 0.0 {
                read_sides(g)?;
            }
            if in_list(f.get("shared"), &["surface", "identical"]) {
                jv::set(g, "shared", f["shared"].clone());
            }
            if let Some(o) = f.get("opts").filter(|v| !v.is_null()) {
                need_f(
                    is_obj_not_arr(Some(o)) && o.as_object().is_some_and(|m| m.keys().all(|k| COMBINE_OPT_KEYS.contains(&k.as_str()))),
                    "opts",
                )?;
                if o.get("tol").is_some() {
                    need_f(num(o.get("tol"), 1e-9, COMBINE_TOL_MAX) && jv::n(o, "tol") > 0.0, "opts.tol")?;
                }
                if let Some(m) = o.get("merge") {
                    need_f(matches!(m, Value::Bool(_)) || in_list(Some(m), &["flat", "all"]), "opts.merge")?;
                }
                if let Some(e) = o.get("each") {
                    need_f(matches!(e, Value::Bool(_)), "opts.each")?;
                }
                let o = crate::bodies_rows::clean_combine_opts(Some(o));
                if !o.is_null() {
                    jv::set(g, "opts", o);
                }
            }
            Ok(true)
        }
        "slidepocket" => {
            need_f(in_list(f.get("back"), &POCKET_BACKS), "back")?;
            need_f(num(f.get("gap"), 0.0, 100.0), "gap")?;
            need_f(f.get("dir").is_some_and(|d| jv::truthy(Some(d)) && jv::is_obj_like(Some(d))), "dir")?;
            let dir = dir_of(&f["dir"])?;
            let target = body_opt(f.get("target"), "model.file.in.its_target")?;
            let tools = bodies(f.get("tools"))?;
            for (k, v) in [
                ("target", target),
                ("tools", tools),
                ("dir", dir),
                ("flip", eq_true(f, "flip").into()),
                ("gap", f["gap"].clone()),
                ("back", f["back"].clone()),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "movebody" => {
            need(in_list(f.get("mode"), &MOVE_MODES), "model.file.bad.the_move_type")?;
            for k in ["dx", "dy", "dz"] {
                need_f(num(Some(&or_d(k, 0.0)), -1e6, 1e6), k)?;
            }
            need(num(Some(&or_d("angle", 0.0)), -3600.0, 3600.0), "model.file.bad.the_angle")?;
            need(
                f.get("planes").is_none() || jv::as_arr(f.get("planes")).is_some_and(|a| a.len() <= 2),
                "model.file.bad.its_align_planes",
            )?;
            let bs = bodies(f.get("bodies"))?;
            let from = opt(f.get("from"), &|p| point_ref(p, c), "model.file.in.its_from_point", name)?;
            let to = opt(f.get("to"), &|p| point_ref(p, c), "model.file.in.its_to_point", name)?;
            let axis = opt(f.get("axis"), &|a| read_dir(a, c, true), "model.file.in.its_axis", name)?;
            let edge = opt(f.get("edge"), &|a| edge_ref(a, c), "model.file.in.its_axis_edge", name)?;
            let face = opt(f.get("face"), &|a| face_ref(a, c), "model.file.in.its_axis_face", name)?;
            let planes = if jv::truthy(f.get("planes")) { plane_list("model.file.in.its_align_planes")? } else { Value::Array(Vec::new()) };
            for (k, v) in [
                ("bodies", bs),
                ("mode", f["mode"].clone()),
                ("dx", or_d("dx", 0.0)),
                ("dy", or_d("dy", 0.0)),
                ("dz", or_d("dz", 0.0)),
                ("from", from),
                ("to", to),
                ("axis", axis),
                ("edge", edge),
                ("face", face),
                ("angle", or_d("angle", 0.0)),
                ("planes", planes),
                ("flip", eq_true(f, "flip").into()),
                ("copy", eq_true(f, "copy").into()),
            ] {
                jv::set(g, k, v);
            }
            // 0.14 MW.183: frame to frame, a gap, aligning by lines (kept only when the file has them)
            for k in ["fromFrame", "toFrame"] {
                if let Some(v) = f.get(k).filter(|v| !v.is_null()) {
                    let r = wrap(read_frame(Some(v), c), "model.file.in.its_frame", name)?;
                    jv::set(g, k, r);
                }
            }
            for k in FRAME_NUMBERS {
                let v = match f.get(k).filter(|v| !v.is_null()) {
                    Some(v) => v.clone(),
                    None if jv::is_str(f.get("mode"), "frames") => jv::num(0.0),
                    None => continue,
                };
                let lim = if k.starts_with('r') { 3600.0 } else { 1e6 };
                need_f(num(Some(&v), -lim, lim), k)?;
                jv::set(g, k, v);
            }
            if let Some(o) = f.get("offset").filter(|v| !v.is_null()) {
                need_f(jv::as_arr(Some(o)).is_some_and(|a| a.len() == 3 && a.iter().all(|v| num(Some(v), -1e6, 1e6))), "offset")?;
                jv::set(g, "offset", arr_copy(Some(o)));
            }
            if eq_true(f, "slide") {
                jv::set(g, "slide", true.into());
            }
            if eq_true(f, "byPoints") {
                jv::set(g, "byPoints", true.into());
            }
            if f.get("gap").is_some() {
                need_f(num(f.get("gap"), -1e6, 1e6), "gap")?;
                jv::set(g, "gap", f["gap"].clone());
            }
            if f.get("align").is_some() {
                need_f(in_list(f.get("align"), &["line", "edgeface"]), "align")?;
                jv::set(g, "align", f["align"].clone());
            }
            if let Some(l) = f.get("lines") {
                need_f(jv::as_arr(Some(l)).is_some_and(|a| a.len() <= 2), "lines")?;
                let r: Result<Vec<Value>, String> =
                    jv::arr(Some(l)).iter().map(|x| if x.is_null() { Ok(Value::Null) } else { read_line(Some(x), c) }).collect();
                jv::set(g, "lines", Value::Array(wrap(r, "model.file.in.its_axis", name)?));
            }
            Ok(true)
        }
        "scalebody" => {
            for k in ["s", "sx", "sy", "sz"] {
                if !num(Some(&or_d(k, 1.0)), 1e-6, 1e6) {
                    return Err(t("model.file.bad.the_scale", &[("name", F::from(name)), ("k", F::from(k))]));
                }
            }
            let bs = bodies(f.get("bodies"))?;
            let point = opt(f.get("point"), &|p| point_ref(p, c), "model.file.in.its_point", name)?;
            for (k, v) in [
                ("bodies", bs),
                ("uniform", (!matches!(f.get("uniform"), Some(Value::Bool(false)))).into()),
                ("s", or_d("s", 1.0)),
                ("sx", or_d("sx", 1.0)),
                ("sy", or_d("sy", 1.0)),
                ("sz", or_d("sz", 1.0)),
                ("point", point),
            ] {
                jv::set(g, k, v);
            }
            if let Some(m) = f.get("match").filter(|v| !v.is_null()) {
                need_f(is_obj_not_arr(Some(m)), "match")?;
                let one = |v: Option<&Value>| -> Result<Value, String> {
                    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(Value::Null) };
                    need_f(jv::truthy(Some(v)) && jv::is_obj_like(Some(v)), "match")?;
                    if let Some(e) = v.get("edge") {
                        return Ok(jv::obj(vec![("edge", wrap(edge_ref(Some(e), c), "model.file.in.its_match", name)?)]));
                    }
                    if let Some(fc) = v.get("face") {
                        return Ok(jv::obj(vec![("face", wrap(face_ref(Some(fc), c), "model.file.in.its_match", name)?)]));
                    }
                    need_f(jv::as_arr(v.get("faces")).is_some_and(|a| a.len() == 2), "match")?;
                    let r: Result<Vec<Value>, String> = jv::arr(v.get("faces")).iter().map(|x| face_ref(Some(x), c)).collect();
                    Ok(jv::obj(vec![("faces", Value::Array(wrap(r, "model.file.in.its_match", name)?))]))
                };
                let a = one(m.get("a"))?;
                let b = one(m.get("b"))?;
                jv::set(g, "match", jv::obj(vec![("a", a), ("b", b), ("along", eq_true(m, "along").into())]));
            }
            if let Some(x) = f.get("fixed").filter(|v| !v.is_null()) {
                let r = wrap(face_ref(Some(x), c), "model.file.in.its_match", name)?;
                jv::set(g, "fixed", r);
            }
            Ok(true)
        }
        "split" => {
            need(in_list(f.get("keep"), &SPLIT_KEEP), "model.file.bad.the_split_keep")?;
            if let Some(p) = f.get("pieces").filter(|p| jv::as_num(Some(p)) != Some(1.0)) {
                need(jv::int(Some(p)).is_some_and(|n| (2.0..=SPLIT_MAX_PIECES).contains(&n)), "model.file.bad.the_split_pieces")?;
                jv::set(g, "pieces", p.clone());
            }
            if let Some(cn) = f.get("connector").filter(|v| v.as_str() != Some("none")) {
                need(in_list(Some(cn), &SPLIT_JOINS), "model.file.bad.the_split_connector")?;
                for (k, lo, hi) in [("connD", 1e-3, 1e3), ("connL", 1e-3, 1e4), ("clearance", 0.0, 10.0), ("wall", 0.0, 1e3)] {
                    need_f(num(f.get(k), lo, hi), k)?;
                }
                need_f(jv::int(f.get("perFace")).is_some_and(|n| (1.0..=4.0).contains(&n)), "perFace")?;
                for (k, v) in [
                    ("connector", cn.clone()),
                    ("connD", f["connD"].clone()),
                    ("connL", f["connL"].clone()),
                    ("clearance", f["clearance"].clone()),
                    ("perFace", f["perFace"].clone()),
                    ("wall", f["wall"].clone()),
                ] {
                    jv::set(g, k, v);
                }
            }
            let bodyv = body_opt(f.get("body"), "model.file.in.its_body")?;
            let tool = {
                let tl = f.get("tool");
                let r = match tl {
                    Some(t_) if jv::truthy(Some(t_)) && jv::is_str(t_.get("kind"), "sketch") => {
                        crate::bodies_read17::read_sketch_tool(t_, c)
                    }
                    _ => read_plane(tl, c, true),
                };
                wrap(r, "model.file.in.its_cutting_plane", name)?
            };
            jv::set(g, "body", bodyv);
            jv::set(g, "tool", tool);
            jv::set(g, "keep", f["keep"].clone());
            if f.get("offset").is_some() {
                need_f(num(f.get("offset"), -1e6, 1e6), "offset")?;
            }
            jv::set(g, "offset", f.get("offset").cloned().unwrap_or_else(|| jv::num(0.0)));
            if let Some(d) = f.get("depth").filter(|d| !is_zero(Some(d))) {
                need_f(num(Some(d), 0.0, 1e6), "depth")?;
                jv::set(g, "depth", d.clone());
            }
            Ok(true)
        }
        "offsetbody" => {
            need_f(num(f.get("d"), -OFFSET_MAX, OFFSET_MAX), "d")?;
            let bs = bodies_or_empty("bodies")?;
            jv::set(g, "bodies", bs);
            jv::set(g, "d", f["d"].clone());
            read_sides(g)?;
            Ok(true)
        }
        "removebody" => {
            let bs = bodies(f.get("bodies"))?;
            jv::set(g, "bodies", bs);
            Ok(true)
        }
        "separate" => {
            let bs = bodies_or_empty("bodies")?;
            jv::set(g, "bodies", bs);
            Ok(true)
        }
        "web" => {
            need(c.has(f.get("sketch")) && c.ty(f.get("sketch")) == Some("sketch"), "model.file.bad.its_sketch")?;
            need(num(f.get("t"), 1e-4, 1e5), "model.file.bad.its_thickness")?;
            need(in_list(f.get("side"), &["mid", "left", "right", "both"]), "model.file.bad.its_side")?;
            jv::set(g, "sketch", f["sketch"].clone());
            jv::set(g, "t", f["t"].clone());
            jv::set(g, "side", f["side"].clone());
            jv::set(g, "join", (!matches!(f.get("join"), Some(Value::Bool(false)))).into());
            if let Some(d) = f.get("draft") {
                need(
                    num(Some(d), 0.0, RIB_DRAFT_MAX)
                        && jv::n(f, "draft") > 0.0
                        && (f.get("draftAt").is_none() || in_list(f.get("draftAt"), &RIB_DRAFT_AT)),
                    "model.file.bad.its_draft",
                )?;
                jv::set(g, "draft", d.clone());
                if let Some(a) = f.get("draftAt") {
                    jv::set(g, "draftAt", a.clone());
                }
            }
            Ok(true)
        }
        "cells" => {
            need(jv::as_arr(f.get("planes")).is_some_and(|a| a.len() <= 10), "model.file.bad.the_planes")?;
            let bodyv = body_opt(f.get("body"), "model.file.in.its_body")?;
            let planes = plane_list("model.file.in.its_cutting_plane")?;
            jv::set(g, "body", bodyv);
            jv::set(g, "planes", planes);
            Ok(true)
        }
        "boundaryfill" => {
            need(jv::as_arr(f.get("planes")).is_some_and(|a| a.len() <= FILL_MAX_PLANES), "model.file.bad.the_planes")?;
            let keep_ok = jv::as_arr(f.get("keep")).is_some_and(|a| {
                let mut ns: Vec<f64> = Vec::new();
                let all = a.len() <= FILL_MAX_KEEP
                    && a.iter().all(|k| {
                        let n = jv::int(k.get("n"));
                        ns.push(n.unwrap_or(f64::NAN));
                        jv::truthy(Some(k))
                            && n.is_some_and(|n| (1.0..=9999.0).contains(&n))
                            && jv::as_arr(k.get("at")).is_some_and(|p| p.len() == 3 && p.iter().all(|x| num(Some(x), -1e7, 1e7)))
                    });
                all && {
                    let mut u = ns.clone();
                    u.sort_by(f64::total_cmp);
                    u.dedup();
                    u.len() == a.len()
                }
            });
            need_f(keep_ok, "keep")?;
            let bs = bodies(f.get("bodies"))?;
            let planes = plane_list("model.file.in.its_cutting_plane")?;
            let keep: Vec<Value> =
                jv::arr(f.get("keep")).iter().map(|k| jv::obj(vec![("n", k["n"].clone()), ("at", arr_copy(k.get("at")))])).collect();
            jv::set(g, "bodies", bs);
            jv::set(g, "planes", planes);
            jv::set(g, "keep", Value::Array(keep));
            let empty_l = Value::Array(Vec::new());
            let lst = f.get("surfaces").filter(|v| !v.is_null()).unwrap_or(&empty_l);
            let refs: Vec<Option<Value>> = match lst.as_array().filter(|a| a.len() <= crate::bodies_read17::FILL_MAX_SURFACES) {
                Some(a) => a.iter().map(|x| crate::bodies_read17::read_surface_ref(Some(x))).collect(),
                None => vec![None],
            };
            let mut seen: Vec<String> = Vec::new();
            let mut ok = refs.iter().all(Option::is_some);
            if ok {
                for r in refs.iter().flatten() {
                    seen.push(js::string_of(r.get("surface")));
                }
                seen.sort();
                seen.dedup();
                ok = seen.len() == refs.len();
            }
            need_f(ok, "surfaces")?;
            jv::set(g, "surfaces", Value::Array(refs.into_iter().flatten().collect()));
            Ok(true)
        }
        "panels" => {
            need(num(f.get("t"), 1e-6, 1e6), "model.file.bad.its_thickness")?;
            need(jv::as_arr(f.get("steps")).is_some_and(|a| a.len() <= 200), "model.file.bad.the_steps")?;
            let bodyv = body_opt(f.get("body"), "model.file.in.its_body")?;
            let steps = wrap(crate::bodies_read17::read_panel_steps(jv::arr(f.get("steps"))), "model.file.in.its_steps", name)?;
            jv::set(g, "body", bodyv);
            jv::set(g, "t", f["t"].clone());
            jv::set(g, "keepInside", eq_true(f, "keepInside").into());
            jv::set(g, "steps", Value::Array(steps));
            Ok(true)
        }
        "weld" => {
            use crate::bodies_read17 as b17;
            let nums = |list: &[b17::WeldNumber]| -> Result<(), String> {
                for (k, _, lo, hi) in list {
                    need_f(num(f.get(k), *lo, *hi), k)?;
                }
                Ok(())
            };
            let flag = |k: &str| eq_true(f, k);
            let short_str = |v: Option<&Value>, max: usize| v.and_then(Value::as_str).is_some_and(|s| js::len16(s) <= max);
            nums(&b17::WELD_NUMBERS)?;
            let str_list = |v: Option<&Value>, max: usize| {
                jv::as_arr(v).is_some_and(|a| a.len() <= b17::WELD_MAX_OFF && a.iter().all(|k| short_str(Some(k), max)))
            };
            need_f(str_list(f.get("off"), 700), "off")?;
            let bs = bodies_or_empty("bodies")?;
            jv::set(g, "bodies", bs);
            jv::set(g, "off", arr_copy(f.get("off")));
            for k in ["leg", "width", "height"] {
                jv::set(g, k, f[k].clone());
            }
            jv::set(g, "tacks", flag("tacks").into());
            for k in ["tackLength", "pitch", "gap"] {
                jv::set(g, k, f[k].clone());
            }
            if let Some(o) = f.get("order") {
                need_f(str_list(Some(o), 700), "order")?;
                jv::set(g, "order", arr_copy(Some(o)));
            }
            if let Some(p) = f.get("process").filter(|p| p.as_str() != Some("")) {
                need_f(in_list(Some(p), &WELD_PROCESSES), "process")?;
                jv::set(g, "process", p.clone());
                if matches!(f.get("surface"), Some(Value::Bool(false))) {
                    jv::set(g, "surface", false.into());
                }
            }
            if let Some(p) = f.get("passes") {
                need_f(jv::int(Some(p)).is_some_and(|n| (1.0..=b17::WELD_MAX_PASSES).contains(&n)), "passes")?;
                if jv::n(f, "passes") > 1.0 && !flag("spots") && !flag("seam") && !flag("flare") && !flag("projections") {
                    jv::set(g, "passes", p.clone());
                }
            }
            if flag("stitch") {
                nums(&b17::WELD_STITCH_NUMBERS)?;
                need_f(
                    jv::n(f, "stitchPitch") >= jv::n(f, "stitchLength")
                        && in_list(f.get("stitchSides"), &["chain", "staggered"])
                        && !flag("tacks"),
                    "stitch",
                )?;
                jv::set(g, "stitch", true.into());
                for k in ["stitchLength", "stitchPitch", "stitchSides"] {
                    jv::set(g, k, f[k].clone());
                }
            }
            if flag("spots") {
                for (k, _, lo, hi) in &b17::WELD_SPOT_NUMBERS {
                    need_f(num(f.get(k), *lo, *hi) && (*k != "spotCount" || jv::int(f.get(k)).is_some()), k)?;
                }
                need_f(in_list(f.get("spotBy"), &["pitch", "count"]) && !flag("tacks") && !flag("stitch"), "spots")?;
                jv::set(g, "spots", true.into());
                for k in ["spotDiameter", "spotInset", "spotBy", "spotPitch", "spotCount"] {
                    jv::set(g, k, f[k].clone());
                }
            }
            if flag("seam") {
                nums(&b17::WELD_SEAM_NUMBERS)?;
                need_f(in_list(f.get("seamShow"), &["nugget", "through"]) && !flag("spots") && !flag("tacks") && !flag("stitch"), "seam")?;
                jv::set(g, "seam", true.into());
                for k in ["seamWidth", "seamInset", "seamShow", "seamInto"] {
                    jv::set(g, k, f[k].clone());
                }
            }
            if flag("flare") {
                nums(&b17::WELD_FLARE_NUMBERS)?;
                need_f(!flag("spots") && !flag("seam"), "flare")?;
                jv::set(g, "flare", true.into());
                jv::set(g, "flareFill", f["flareFill"].clone());
            }
            if flag("projections") {
                nums(&b17::WELD_PROJ_NUMBERS)?;
                need_f(
                    short_str(f.get("projSketch"), 64)
                        && in_list(f.get("projShape"), &b17::WELD_PROJ_SHAPES)
                        && !flag("spots")
                        && !flag("seam")
                        && !flag("flare")
                        && !flag("tacks")
                        && !flag("stitch"),
                    "projections",
                )?;
                jv::set(g, "projections", true.into());
                jv::set(g, "projSketch", f["projSketch"].clone());
                jv::set(g, "projShape", f["projShape"].clone());
                for (k, ..) in &b17::WELD_PROJ_NUMBERS {
                    jv::set(g, k, f[*k].clone());
                }
            }
            if flag("plug") {
                nums(&b17::WELD_STUD_NUMBERS)?;
                need_f(
                    short_str(f.get("studSketch"), 64)
                        && (f.get("plugDepth").is_none() || num(f.get("plugDepth"), 0.1, 1000.0))
                        && !["spots", "seam", "flare", "projections", "tacks", "stitch", "picked"].iter().any(|k| flag(k)),
                    "plug",
                )?;
                jv::set(g, "plug", true.into());
                for k in ["studSketch", "studDiameter", "studLength"] {
                    jv::set(g, k, f[k].clone());
                }
                if let Some(d) = f.get("plugDepth") {
                    jv::set(g, "plugDepth", d.clone());
                }
            }
            if let Some(al) = f.get("along") {
                nums(&b17::WELD_ALONG_NUMBERS)?;
                let id = |x: Option<&Value>| short_str(x, 64);
                let ok = jv::as_arr(Some(al)).is_some_and(|a| {
                    a.len() <= b17::WELD_MAX_PICKS
                        && a.iter().all(|x| {
                            jv::truthy(Some(x))
                                && id(x.get("sketch"))
                                && (x.get("entities").is_none()
                                    || jv::as_arr(x.get("entities")).is_some_and(|e| e.len() <= 2000 && e.iter().all(|y| id(Some(y)))))
                        })
                }) && in_list(f.get("alongShape"), &["round", "triangle"])
                    && !["spots", "seam", "flare", "projections", "plug", "picked"].iter().any(|k| flag(k));
                need_f(ok, "along")?;
                let list: Vec<Value> = jv::arr(Some(al))
                    .iter()
                    .map(|x| {
                        let mut o = jv::obj(vec![("sketch", x["sketch"].clone())]);
                        if jv::truthy(x.get("entities")) {
                            jv::set(&mut o, "entities", arr_copy(x.get("entities")));
                        }
                        o
                    })
                    .collect();
                jv::set(g, "along", Value::Array(list));
                for k in ["alongShape", "alongD", "alongTurn"] {
                    jv::set(g, k, f[k].clone());
                }
            }
            if flag("picked") {
                need_f(
                    jv::as_arr(f.get("picks")).is_some_and(|a| a.len() <= b17::WELD_MAX_PICKS)
                        && !["spots", "seam", "flare", "projections"].iter().any(|k| flag(k)),
                    "picks",
                )?;
                let picks: Vec<Option<Value>> = jv::arr(f.get("picks")).iter().map(crate::bodies_rows::read_pick).collect();
                need_f(picks.iter().all(Option::is_some), "picks")?;
                jv::set(g, "picked", true.into());
                jv::set(g, "picks", Value::Array(picks.into_iter().flatten().collect()));
            }
            Ok(true)
        }
        "envelope" => {
            need(in_list(f.get("shape"), &["box", "cylinder"]), "model.file.bad.the_shape")?;
            need(in_list(f.get("axis"), &["x", "y", "z"]), "model.file.bad.the_axis")?;
            need(num(f.get("margin"), 0.0, 1e5), "model.file.bad.the_margin")?;
            need(
                jv::nullish(f.get("sides"))
                    || jv::as_arr(f.get("sides")).is_some_and(|a| a.len() == 6 && a.iter().all(|x| num(Some(x), 0.0, 1e5))),
                "model.file.bad.the_margin",
            )?;
            let bs = bodies_or_empty("bodies")?;
            jv::set(g, "bodies", bs);
            jv::set(g, "shape", f["shape"].clone());
            jv::set(g, "axis", f["axis"].clone());
            jv::set(g, "margin", f["margin"].clone());
            jv::set(g, "sides", if jv::truthy(f.get("sides")) { arr_copy(f.get("sides")) } else { Value::Null });
            Ok(true)
        }
        "pathpattern" => {
            need(
                jv::as_arr(f.get("seeds")).is_some_and(|a| a.len() <= 500 && a.iter().all(|s| c.has(Some(s)))),
                "model.file.bad.the_features_to_pattern",
            )?;
            need(jv::int(f.get("count")).is_some_and(|n| (1.0..=1000.0).contains(&n)), "model.file.bad.the_count")?;
            need(in_list(f.get("spacing"), &PATH_SPACING), "model.file.bad.the_spacing_type")?;
            need(num(f.get("d"), 1e-6, 1e6), "model.file.bad.the_spacing")?;
            need(in_list(f.get("orient"), &PATH_ORIENT), "model.file.bad.the_orientation")?;
            let bs = bodies_or_empty("bodies")?;
            let path = wrap(
                list(f.get("path"), 200, "model.file.list.the_path", &mut |p| {
                    if p.get("curve").is_some() && jv::truthy(Some(p)) { read_curve_item(p) } else { path_item(Some(p), c) }
                }),
                "model.file.in.its_path",
                name,
            )?;
            for (k, v) in [
                ("seeds", arr_copy(f.get("seeds"))),
                ("bodies", bs),
                ("path", path),
                ("count", f["count"].clone()),
                ("spacing", f["spacing"].clone()),
                ("d", f["d"].clone()),
                ("orient", f["orient"].clone()),
                ("reverse", eq_true(f, "reverse").into()),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "lpattern" | "cpattern" => {
            if !jv::nullish(f.get("bodies")) {
                let b = bodies(f.get("bodies"))?;
                if !jv::arr(Some(&b)).is_empty() {
                    jv::set(g, "bodies", b);
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

/// `readBodyInfo(raw, ids)`: None when empty.
pub fn read_body_info(raw: &Value, ids: &HashSet<String>) -> Result<Option<Value>, String> {
    let Some(o) = raw.as_object() else { return Err(t("file.bodies.bad", &[])) };
    if o.len() > 500 {
        return Err(t("file.bodies.too_many", &[]));
    }
    let mut out = jv::Obj::new();
    for (id, v) in o {
        if !good_body(Some(&Value::String(id.clone()))) || !v.is_object() {
            return Err(t("file.bodies.entry_bad", &[]));
        }
        if v.get("name").is_some_and(|n| !n.is_string()) {
            return Err(t("file.bodies.name_bad", &[]));
        }
        if !re::body_features(id).iter().all(|x| ids.contains(x)) {
            continue;
        }
        let mut e = jv::obj(vec![]);
        let name = js::slice16(js::trim(&js::strip_ctrl(&js::str_of(v.get("name")))), 60);
        if !name.is_empty() {
            jv::set(&mut e, "name", name.into());
        }
        if jv::is_true(v.get("hidden")) {
            jv::set(&mut e, "hidden", true.into());
        }
        if e.get("name").is_some() || e.get("hidden").is_some() {
            out.insert(id.clone(), e);
        }
    }
    Ok(if out.is_empty() { None } else { Some(Value::Object(out)) })
}

/// `usesBodies(part)`.
pub fn uses_bodies(part: &Value) -> bool {
    jv::as_obj(part.get("bodyInfo")).is_some_and(|o| !o.is_empty())
        || jv::arr(part.get("features")).iter().any(|f| {
            let ty = jv::s(f, "type");
            is_body_type(ty)
                || ((ty == "extrude" || ty == "revolve") && in_list(f.get("op"), &["new", "intersect"]))
                || jv::as_arr(f.get("bodies")).is_some_and(|a| !a.is_empty())
        })
}

// ---------------------------------------------------------------- surface.js

/// `surfaceDeps(f)`.
pub fn surface_deps(f: &Value) -> Vec<String> {
    let mut d: Vec<String> = Vec::new();
    let ty = jv::s(f, "type");
    if !is_surface_type(ty) {
        return d;
    }
    let s = |v: &Value| js::string_of(Some(v));
    if let Some(x) = f.get("sheet").filter(|v| v.is_string()) {
        d.push(s(x));
    }
    if let Some(a) = jv::as_arr(f.get("sheets")) {
        d.extend(a.iter().map(s));
    }
    if let Some(x) = f.get("tool").and_then(Value::as_str).filter(|x| *x != "body") {
        d.push(x.to_string());
    }
    if let Some(a) = jv::as_arr(f.get("sketches")) {
        d.extend(a.iter().map(s));
    }
    if ty == "gordon" {
        for k in ["profiles", "guides"] {
            for cv in jv::arr(f.get(k)) {
                if let Some(sk) = cv.get("sketch").filter(|v| jv::truthy(Some(v))) {
                    d.push(s(sk));
                }
                if let Some(e) = cv.get("edge").filter(|v| jv::truthy(Some(v))) {
                    for n in jv::arr(e.get("faces")) {
                        d.extend(re::name_features(&js::str_of(Some(n))));
                    }
                }
            }
        }
        for p in jv::arr(f.get("tangent")) {
            let kind = p.get("kind").and_then(Value::as_str);
            if kind == Some("ref") {
                d.push(js::string_of(p.get("feature")));
            }
            if kind == Some("face") {
                d.push(js::string_of(p.get("feature")));
                if let Some(n) = p.get("name").filter(|v| jv::truthy(Some(v))) {
                    d.extend(re::name_features(&js::str_of(Some(n))));
                }
            }
        }
    }
    d
}

/// `usesSurface(part)`.
pub fn uses_surface(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| is_surface_type(jv::s(f, "type")))
}

/// `readSurface(f, g, c)`.
pub fn read_surface(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let name = js::str_of(g.get("name"));
    let name = name.as_str();
    let need = |cond: bool, key: &str| if cond { Ok(()) } else { Err(err(key, name)) };
    let sheet_ref = |id: Option<&Value>| -> Result<Value, String> {
        need(c.has(id) && c.ty(id).is_some_and(is_surface_type), "model.file.bad.its_surface")?;
        Ok(id.cloned().unwrap_or(Value::Null))
    };
    let op = || -> Result<Value, String> {
        need(in_list(f.get("op"), &["new", "add", "cut", "intersect"]), "model.file.bad.the_operation")?;
        Ok(f.get("op").cloned().unwrap_or(Value::Null))
    };
    let edge_list = |v: Option<&Value>| -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        for e in jv::arr(v) {
            need(
                jv::truthy(Some(e))
                    && jv::as_arr(e.get("faces")).is_some_and(|fs| {
                        fs.len() == 2
                            && fs.iter().all(|n| good_name(Some(n)))
                            && fs.iter().all(|n| re::name_features(jv::as_str(Some(n)).unwrap_or("")).iter().all(|x| c.ids.contains(x)))
                    }),
                "model.file.bad.an_edge_reference",
            )?;
            need(e.get("at").is_none() || vec3s(e.get("at")), "model.file.bad.an_edge_position")?;
            let mut o = jv::obj(vec![("faces", arr_copy(e.get("faces")))]);
            if jv::truthy(e.get("at")) {
                jv::set(&mut o, "at", arr_copy(e.get("at")));
            }
            out.push(o);
        }
        Ok(out)
    };
    match jv::s(f, "type") {
        "form" => {
            let cage = crate::form::read_form(f.get("cage"))
                .map_err(|e| t("model.surface.form_bad", &[("name", F::from(name)), ("problem", F::S(e))]))?;
            need(!jv::arr(cage.get("faces")).is_empty(), "model.file.bad.its_cage")?;
            need(
                jv::nullish(f.get("level")) || jv::int(f.get("level")).is_some_and(|l| (0.0..=3.0).contains(&l)),
                "model.file.bad.the_level",
            )?;
            let o = op()?;
            jv::set(g, "cage", cage);
            jv::set(g, "op", o);
            jv::set(g, "level", f.get("level").filter(|v| !v.is_null()).cloned().unwrap_or(Value::Null));
            if f.get("fids").is_some() {
                // MW.1688: cage face ids kept across edits
                let n = jv::arr(g.get("cage").and_then(|c| c.get("faces"))).len();
                let ok = fids_ok(f.get("fids"), n);
                need(ok, "model.file.bad.its_cage")?;
                jv::set(g, "fids", arr_copy(f.get("fids")));
            }
        }
        "formfill" => {
            // MW.1689: a form sheet on a loop of edges; its references may name a step that is gone
            let cage = crate::form::read_form(f.get("cage"))
                .map_err(|e| t("model.surface.form_bad", &[("name", F::from(name)), ("problem", F::S(e))]))?;
            need(!jv::arr(cage.get("faces")).is_empty(), "model.file.bad.its_cage")?;
            let nv = jv::arr(cage.get("verts")).len();
            let hold = jv::as_arr(f.get("hold"));
            let hold_ok = hold.is_some_and(|h| {
                let mut seen: Vec<f64> = Vec::new();
                h.len() >= 3
                    && h.iter().all(|x| {
                        jv::as_arr(Some(x)).is_some_and(|p| {
                            p.len() == 2 && jv::int(p.first()).is_some_and(|i| i >= 0.0 && i < js::f(nv)) && num(p.get(1), 0.0, 1.0)
                        })
                    })
                    && h.iter().all(|x| {
                        let i = jv::as_num(jv::arr(Some(x)).first()).unwrap_or(f64::NAN);
                        if seen.contains(&i) {
                            false
                        } else {
                            seen.push(i);
                            true
                        }
                    })
            });
            need(hold_ok, "model.file.bad.its_cage")?;
            need(
                jv::int(f.get("sides")).is_some_and(|s| (3.0..=8.0).contains(&s)) && in_list(f.get("mode"), &["replace", "sheet"]),
                "model.file.bad.its_cage",
            )?;
            need(
                jv::nullish(f.get("level")) || jv::int(f.get("level")).is_some_and(|l| (0.0..=3.0).contains(&l)),
                "model.file.bad.the_level",
            )?;
            let hold_v: Vec<Value> = jv::arr(f.get("hold"))
                .iter()
                .map(|h| Value::Array(vec![h.get(0).cloned().unwrap_or(Value::Null), h.get(1).cloned().unwrap_or(Value::Null)]))
                .collect();
            let level = f.get("level").filter(|v| !v.is_null()).cloned().unwrap_or(Value::Null);
            let ncage = cage.clone();
            for (k, v) in [
                ("cage", cage),
                ("hold", Value::Array(hold_v)),
                ("sides", cp(f, "sides")),
                ("mode", cp(f, "mode")),
                ("level", level),
                ("want", Value::Null),
            ] {
                jv::set(g, k, v);
            }
            if jv::truthy(f.get("want")) {
                let w = f.get("want");
                let key = w.and_then(|w| w.get("key"));
                need(
                    vec3s(w.and_then(|w| w.get("dir")))
                        && (jv::nullish(key) || key.and_then(Value::as_str).is_some_and(|k| js::len16(k) < 400)),
                    "model.file.bad.its_position",
                )?;
                jv::set(
                    g,
                    "want",
                    jv::obj(vec![
                        ("dir", arr_copy(w.and_then(|w| w.get("dir")))),
                        ("key", key.filter(|k| !k.is_null()).cloned().unwrap_or(Value::Null)),
                    ]),
                );
            }
            let face = |r: Option<&Value>| -> Result<Value, String> {
                need(
                    r.is_some_and(|r| jv::truthy(Some(r)))
                        && good_name(r.and_then(|r| r.get("name")))
                        && vec3s(r.and_then(|r| r.get("at"))),
                    "model.file.bad.an_edge_reference",
                )?;
                Ok(jv::obj(vec![("name", cp_k(r, "name")), ("at", arr_copy(r.and_then(|r| r.get("at"))))]))
            };
            if f.get("sheet").is_some() {
                let sh = sheet_ref(f.get("sheet"))?;
                jv::set(g, "sheet", sh);
            } else if f.get("on").is_some() {
                let on = face(f.get("on"))?;
                jv::set(g, "on", on);
            } else {
                need(jv::as_arr(f.get("rim")).is_some_and(|a| (1..=500).contains(&a.len())), "model.file.bad.its_edge_list")?;
                let mut rim = Vec::new();
                for e in jv::arr(f.get("rim")) {
                    let ok = jv::truthy(Some(e))
                        && jv::as_arr(e.get("faces")).is_some_and(|fs| fs.len() == 2 && fs.iter().all(|n| good_name(Some(n))))
                        && vec3s(e.get("at"));
                    need(ok, "model.file.bad.an_edge_reference")?;
                    rim.push(jv::obj(vec![("faces", arr_copy(e.get("faces"))), ("at", arr_copy(e.get("at")))]));
                }
                jv::set(g, "rim", Value::Array(rim));
            }
            if f.get("inner").is_some() {
                let inner = face(f.get("inner"))?;
                jv::set(g, "inner", inner);
            }
            if f.get("follow").is_some() {
                // MW.1730: the fitted start cage and the mark of the face it was fitted to
                let kept = if g.get("on").is_some() { read_follow(f, &ncage) } else { None };
                need(kept.is_some(), "model.file.bad.its_cage")?;
                if let Some(Value::Object(o)) = kept {
                    for (k, v) in o {
                        jv::set(g, &k, v);
                    }
                }
            }
            if f.get("fids").is_some() {
                let n = jv::arr(ncage.get("faces")).len();
                need(fids_ok(f.get("fids"), n), "model.file.bad.its_cage")?;
                jv::set(g, "fids", arr_copy(f.get("fids")));
            }
        }
        "patch" => {
            need(jv::as_arr(f.get("edges")).is_some_and(|a| a.len() <= 500), "model.file.bad.its_edge_list")?;
            let edges = edge_list(f.get("edges"))?;
            let n_edges = edges.len();
            jv::set(g, "edges", Value::Array(edges));
            let sheet = if jv::nullish(f.get("sheet")) { Value::Null } else { sheet_ref(f.get("sheet"))? };
            let has_sheet = jv::truthy(Some(&sheet));
            jv::set(g, "sheet", sheet);
            need(has_sheet != (n_edges > 0) || (!has_sheet && n_edges == 0), "model.file.bad.its_boundary_edges_or_a_surface_not_both")?;
            need(jv::nullish(f.get("at")) || vec3s(f.get("at")), "model.file.bad.its_position")?;
            let cont = f.get("cont").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| "G0".into());
            need(in_list(Some(&cont), &["G0", "G1"]), "model.file.bad.the_continuity")?;
            jv::set(g, "at", if jv::truthy(f.get("at")) { arr_copy(f.get("at")) } else { Value::Null });
            jv::set(g, "cont", cont);
        }
        "surfloft" => {
            let ok = jv::as_arr(f.get("sketches")).is_some_and(|a| {
                let uniq: HashSet<String> = a.iter().map(|v| v.to_string()).collect();
                a.len() <= 50 && a.iter().all(|s| c.has(Some(s)) && c.ty(Some(s)) == Some("sketch")) && uniq.len() == a.len()
            });
            need(ok, "model.file.bad.its_sketches")?;
            jv::set(g, "sketches", arr_copy(f.get("sketches")));
        }
        "stitch" => {
            let ok = jv::as_arr(f.get("sheets")).is_some_and(|a| {
                let uniq: HashSet<String> = a.iter().map(|v| v.to_string()).collect();
                a.len() <= 200 && uniq.len() == a.len()
            });
            need(ok, "model.file.bad.its_surfaces")?;
            let mut sheets = Vec::new();
            for s in jv::arr(f.get("sheets")) {
                sheets.push(sheet_ref(Some(s))?);
            }
            jv::set(g, "sheets", Value::Array(sheets));
            let tol = f.get("tol").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| jv::num(0.01));
            need(num(Some(&tol), 1e-7, 10.0), "model.file.bad.the_tolerance")?;
            let o = op()?;
            jv::set(g, "op", o);
            jv::set(g, "tol", tol);
        }
        "thicken" => {
            let sheet = if matches!(f.get("sheet"), Some(Value::Null)) { Value::Null } else { sheet_ref(f.get("sheet"))? };
            jv::set(g, "sheet", sheet);
            need(num(f.get("t"), 1e-6, 1e5), "model.file.bad.the_thickness")?;
            need(in_list(f.get("side"), &["out", "in", "both"]), "model.file.bad.the_side")?;
            let o = op()?;
            jv::set(g, "t", f.get("t").cloned().unwrap_or(Value::Null));
            jv::set(g, "side", f.get("side").cloned().unwrap_or(Value::Null));
            jv::set(g, "op", o);
        }
        "offsetsurf" => {
            let sheet = if matches!(f.get("sheet"), Some(Value::Null)) { Value::Null } else { sheet_ref(f.get("sheet"))? };
            jv::set(g, "sheet", sheet);
            need(num(f.get("d"), -1e5, 1e5) && jv::as_num(f.get("d")) != Some(0.0), "model.file.bad.the_distance")?;
            jv::set(g, "d", f.get("d").cloned().unwrap_or(Value::Null));
        }
        "extendsurf" => {
            let sheet = if matches!(f.get("sheet"), Some(Value::Null)) { Value::Null } else { sheet_ref(f.get("sheet"))? };
            jv::set(g, "sheet", sheet);
            need(num(f.get("d"), 1e-6, 1e5), "model.file.bad.the_distance")?;
            let sides_ok = jv::as_arr(f.get("sides"))
                .is_some_and(|a| !a.is_empty() && a.iter().all(|s| in_list(Some(s), &["umin", "umax", "vmin", "vmax"])));
            need(sides_ok, "model.file.bad.the_sides")?;
            let mut sides: Vec<Value> = Vec::new();
            for s in jv::arr(f.get("sides")) {
                if !sides.contains(s) {
                    sides.push(s.clone());
                }
            }
            jv::set(g, "d", f.get("d").cloned().unwrap_or(Value::Null));
            jv::set(g, "sides", Value::Array(sides));
        }
        "trimsurf" => {
            let sheet = if matches!(f.get("sheet"), Some(Value::Null)) { Value::Null } else { sheet_ref(f.get("sheet"))? };
            jv::set(g, "sheet", sheet);
            let tool = f.get("tool");
            let tool_ok = matches!(tool, Some(Value::Null))
                || jv::is_str(tool, "body")
                || (tool.is_some_and(Value::is_string)
                    && c.has(tool)
                    && c.ty(tool).is_some_and(is_surface_type)
                    && !jv::strict_eq(tool, f.get("sheet")));
            need(tool_ok, "model.file.bad.its_cutting_tool")?;
            need(jv::nullish(f.get("at")) || vec3s(f.get("at")), "model.file.bad.the_point_to_keep")?;
            need(in_list(f.get("keep"), &["near", "far"]), "model.file.bad.which_piece_to_keep")?;
            jv::set(g, "tool", tool.cloned().unwrap_or(Value::Null));
            jv::set(g, "at", if jv::truthy(f.get("at")) { arr_copy(f.get("at")) } else { Value::Null });
            jv::set(g, "keep", f.get("keep").cloned().unwrap_or(Value::Null));
        }
        "gordon" => {
            for (k, bads) in [
                (
                    "profiles",
                    [
                        "model.file.bad.its_profiles",
                        "model.file.bad.a_curve_of_its_profiles",
                        "model.file.bad.an_edge_of_its_profiles",
                        "model.file.bad.a_sketch_of_its_profiles",
                        "model.file.bad.the_curves_picked_from_a_sketch_of_its_profiles",
                    ],
                ),
                (
                    "guides",
                    [
                        "model.file.bad.its_guides",
                        "model.file.bad.a_curve_of_its_guides",
                        "model.file.bad.an_edge_of_its_guides",
                        "model.file.bad.a_sketch_of_its_guides",
                        "model.file.bad.the_curves_picked_from_a_sketch_of_its_guides",
                    ],
                ),
            ] {
                let [b_list, b_curve, b_edge, b_sketch, b_picked] = bads;
                need(jv::as_arr(f.get(k)).is_some_and(|a| a.len() <= 200), b_list)?;
                let mut out = Vec::new();
                for x in jv::arr(f.get(k)) {
                    need(jv::truthy(Some(x)) && jv::is_obj_like(Some(x)), b_curve)?;
                    if x.get("edge").is_some() {
                        let e = x.get("edge");
                        let ok = e.filter(|e| jv::truthy(Some(e))).is_some_and(|e| {
                            jv::as_arr(e.get("faces")).is_some_and(|fs| {
                                fs.len() == 2
                                    && fs.iter().all(|n| good_name(Some(n)))
                                    && fs
                                        .iter()
                                        .all(|n| re::name_features(jv::as_str(Some(n)).unwrap_or("")).iter().all(|y| c.ids.contains(y)))
                            }) && (e.get("at").is_none() || vec3s(e.get("at")))
                        });
                        need(ok, b_edge)?;
                        let e = e.unwrap_or(&Value::Null);
                        let mut eo = jv::obj(vec![("faces", arr_copy(e.get("faces")))]);
                        if jv::truthy(e.get("at")) {
                            jv::set(&mut eo, "at", arr_copy(e.get("at")));
                        }
                        out.push(jv::obj(vec![("edge", eo)]));
                        continue;
                    }
                    need(
                        x.get("sketch").is_some_and(Value::is_string) && c.has(x.get("sketch")) && c.ty(x.get("sketch")) == Some("sketch"),
                        b_sketch,
                    )?;
                    let ents = x.get("entities");
                    need(
                        ents.is_none()
                            || jv::as_arr(ents).is_some_and(|a| {
                                !a.is_empty() && a.len() <= 5000 && a.iter().all(|y| y.as_str().is_some_and(|s| js::len16(s) <= 40))
                            }),
                        b_picked,
                    )?;
                    let mut o = jv::obj(vec![("sketch", x.get("sketch").cloned().unwrap_or(Value::Null))]);
                    if jv::truthy(ents) {
                        jv::set(&mut o, "entities", arr_copy(ents));
                    }
                    out.push(o);
                }
                jv::set(g, k, Value::Array(out));
            }
            need(
                f.get("tangent").is_none() || jv::as_arr(f.get("tangent")).is_some_and(|a| a.len() <= 4),
                "model.file.bad.its_tangent_planes",
            )?;
            if let Some(a) = jv::as_arr(f.get("tangent")).filter(|a| !a.is_empty()) {
                let mut out = Vec::new();
                for p in a {
                    out.push(read_plane(Some(p), c, true)?);
                }
                jv::set(g, "tangent", Value::Array(out));
            }
            let tol = f.get("tol").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| jv::num(0.01));
            need(num(Some(&tol), 1e-7, 10.0), "model.file.bad.the_tolerance")?;
            let o = op()?;
            jv::set(g, "tol", tol);
            jv::set(g, "solid", jv::is_true(f.get("solid")).into());
            jv::set(g, "op", o);
        }
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------- sheetmetal.js, rib.js, threads.js

/// `sheetDeps(f)`.
pub fn sheet_deps(f: &Value) -> Vec<String> {
    let mut d = Vec::new();
    let ty = jv::s(f, "type");
    if !crate::sheetmetal::SHEET_TYPE_LIST_017.contains(&ty) {
        return d;
    }
    if let Some(e) = f.get("edge").filter(|e| jv::truthy(Some(e)))
        && let Some(fs) = jv::as_arr(e.get("faces"))
    {
        for n in fs {
            d.extend(re::name_features(&js::str_of(Some(n))));
        }
    }
    if let Some(face) = f.get("face").filter(|x| jv::truthy(Some(x)))
        && let Some(n) = face.get("name").filter(|n| jv::truthy(Some(n)))
    {
        d.extend(re::name_features(&js::str_of(Some(n))));
    }
    // the feature that made the bend a shape or a gusset is pressed across (`f.bend` is `<feature>.<n>`)
    // (`s.slice(0, s.lastIndexOf(c))`: a missing `c` is -1, which drops the last character)
    let before = |x: &str, c: char| {
        let chars: Vec<char> = x.chars().collect();
        let i = chars.iter().rposition(|k| *k == c).unwrap_or(chars.len().saturating_sub(1));
        chars.get(..i).map(|p| p.iter().collect::<String>()).unwrap_or_default()
    };
    if ty == "sheetform"
        && jv::is_str(f.get("place"), "bend")
        && let Some(b) = f.get("bend").filter(|b| jv::truthy(Some(b)))
    {
        d.push(before(&js::str_of(Some(b)), '.'));
    }
    if ty == "sheetgusset"
        && let Some(b) = f.get("bend").filter(|b| jv::truthy(Some(b)))
    {
        d.push(before(&js::str_of(Some(b)), '.'));
    }
    if ty == "sheetflange"
        && let Some(p) = f.get("profile").filter(|p| jv::truthy(Some(p)))
    {
        d.push(js::str_of(Some(p)));
    }
    if ty == "sheetloft" {
        for k in ["a", "b"] {
            if let Some(x) = f.get(k).filter(|x| jv::truthy(Some(x))) {
                d.push(js::str_of(Some(x)));
            }
        }
    }
    if ty == "sheetflatcut"
        && let Some(p) = f.get("piece").filter(|p| jv::truthy(Some(p)))
    {
        let s = js::str_of(Some(p));
        d.push(before(&s, ':'));
    }
    if ty == "sheetroll"
        && let Some(ax) = f.get("axis").filter(|a| jv::truthy(Some(a)))
    {
        for k in ["sketch", "feature"] {
            if let Some(x) = ax.get(k).filter(|x| jv::truthy(Some(x))) {
                d.push(js::str_of(Some(x)));
            }
        }
        if let Some(fs) = jv::as_arr(ax.get("edge").and_then(|e| e.get("faces"))) {
            for n in fs {
                d.extend(re::name_features(&js::str_of(Some(n))));
            }
        }
    }
    let up = if ty == "sheetflange" { f.get("upTo") } else { None };
    if let Some(up) = up.filter(|u| jv::truthy(Some(u)) && jv::is_obj_like(Some(u))) {
        match up.get("kind").and_then(Value::as_str) {
            Some("sketch") => {
                if let Some(x) = up.get("sketch").filter(|x| jv::truthy(Some(x))) {
                    d.push(js::str_of(Some(x)));
                }
            }
            Some("ref") => {
                if let Some(x) = up.get("feature").filter(|x| jv::truthy(Some(x))) {
                    d.push(js::str_of(Some(x)));
                }
            }
            Some("vertex") => {
                if let Some(e) = up.get("edge").filter(|e| jv::truthy(Some(e)))
                    && let Some(fs) = jv::as_arr(e.get("faces"))
                {
                    for n in fs {
                        d.extend(re::name_features(&js::str_of(Some(n))));
                    }
                }
            }
            _ => {}
        }
    }
    if ty == "sheetcorner"
        && let Some(fs) = jv::as_arr(f.get("flanges"))
    {
        for x in fs {
            if jv::truthy(Some(x)) {
                d.push(js::str_of(Some(x)));
            }
        }
    }
    d
}

/// `lostPoint(p, c)` (0.14 MW.137): a flange keeps naming its point after the sketch or point feature was deleted.
fn lost_point(p: Option<&Value>, c: &Ctx) -> Option<Value> {
    let p = p.filter(|p| jv::truthy(Some(p)) && jv::is_obj_like(Some(p)))?;
    let ref_id = |v: Option<&Value>| -> Option<String> {
        let s = v?.as_str()?;
        ((1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'-')))
            .then(|| s.to_string())
    };
    match p.get("kind").and_then(Value::as_str) {
        Some("sketch") => {
            let sketch = ref_id(p.get("sketch"))?;
            let entity = ref_id(p.get("entity"))?;
            if !c.ids.contains(&sketch) {
                return Some(jv::obj(vec![("kind", "sketch".into()), ("sketch", sketch.into()), ("entity", entity.into())]));
            }
        }
        Some("ref") => {
            let feature = ref_id(p.get("feature"))?;
            if !c.ids.contains(&feature) {
                return Some(jv::obj(vec![("kind", "ref".into()), ("feature", feature.into())]));
            }
        }
        _ => {}
    }
    None
}

/// `readSheet(f, g, c, R)`.
pub fn read_sheet(f: &Value, g: &mut Value, c: &Ctx) -> Result<bool, String> {
    let name = js::str_of(g.get("name"));
    let need = |cond: bool, key: &str| if cond { Ok(()) } else { Err(err(key, &name)) };
    let edge_or_null = |e: Option<&Value>| -> Result<Value, String> { if jv::nullish(e) { Ok(Value::Null) } else { edge_ref(e, c) } };
    let sketch_ref = || -> Result<Value, String> {
        need(c.has(f.get("sketch")) && c.ty(f.get("sketch")) == Some("sketch"), "model.file.bad.its_sketch")?;
        Ok(f.get("sketch").cloned().unwrap_or(Value::Null))
    };
    let offsets = || -> Result<Value, String> {
        need(
            jv::as_arr(f.get("offsets")).is_some_and(|a| a.len() == 2 && a.iter().all(|o| num(Some(o), 0.0, 1e5))),
            "model.file.bad.its_offsets",
        )?;
        Ok(arr_copy(f.get("offsets")))
    };
    let table = || -> Result<Option<(&'static str, Value)>, String> {
        if f.get("table").is_none_or(|v| v.is_null()) {
            return Ok(None);
        }
        let tb = crate::sheetmetal::clean_table(f.get("table")).ok_or_else(|| err("sheet.file.bad_table", &name))?;
        Ok(Some(("table", tb)))
    };
    let order = || -> Option<(&'static str, Value)> {
        if f.get("bendOrder").is_none_or(|v| v.is_null()) {
            return None;
        }
        let o = crate::sheetmetal::clean_bend_order(f.get("bendOrder"));
        if o.is_empty() { None } else { Some(("bendOrder", Value::Array(o.into_iter().map(Value::String).collect()))) }
    };
    match jv::s(f, "type") {
        "sheetbase" => {
            need(c.has(f.get("sketch")) && c.ty(f.get("sketch")) == Some("sketch"), "model.file.bad.its_sketch")?;
            need(
                num(f.get("t"), 0.01, 100.0) && num(f.get("r"), 0.0, 1000.0) && num(f.get("k"), 0.0, 0.5) && num(f.get("depth"), 0.01, 1e5),
                "model.file.bad.its_thickness_radius_k_factor_or_depth",
            )?;
            let tb = table()?;
            let ord = order();
            for k in ["sketch", "t", "r", "k", "depth"] {
                jv::set(g, k, f.get(k).cloned().unwrap_or(Value::Null));
            }
            jv::set(g, "reverse", jv::is_true(f.get("reverse")).into());
            if let Some((k, v)) = tb {
                jv::set(g, k, v);
            }
            if let Some((k, v)) = ord {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetflange" => {
            need(num(f.get("angle"), 1.0, 180.0) && num(f.get("length"), 0.01, 1e5), "model.file.bad.its_angle_or_length")?;
            offsets()?;
            need(
                in_list(f.get("relief"), &crate::sheetmetal::RELIEFS) && num(f.get("reliefWidth"), 0.01, 100.0),
                "model.file.bad.its_relief",
            )?;
            let edge = if jv::nullish(f.get("edge")) { Value::Null } else { edge_ref(f.get("edge"), c)? };
            for (k, v) in [
                ("edge", edge),
                ("angle", f.get("angle").cloned().unwrap_or(Value::Null)),
                ("length", f.get("length").cloned().unwrap_or(Value::Null)),
                ("flip", jv::is_true(f.get("flip")).into()),
                ("offsets", arr_copy(f.get("offsets"))),
                ("relief", f.get("relief").cloned().unwrap_or(Value::Null)),
                ("reliefWidth", f.get("reliefWidth").cloned().unwrap_or(Value::Null)),
            ] {
                jv::set(g, k, v);
            }
            if let Some(p) = f.get("profile").filter(|p| !p.is_null()) {
                need(c.has(f.get("profile")) && c.ty(f.get("profile")) == Some("sketch"), "model.file.bad.its_sketch")?;
                jv::set(g, "profile", p.clone());
            }
            if let Some(u) = f.get("unfold").filter(|u| !u.is_null()) {
                need(in_list(f.get("unfold"), &crate::sheetmetal::UNFOLDS), "sheet.file.bad_values")?;
                if jv::is_str(f.get("unfold"), "k") {
                    let (lo, hi) = crate::sheetmetal::limit("k");
                    need(num(f.get("ownK"), lo, hi), "sheet.file.bad_own_k")?;
                    jv::set(g, "unfold", "k".into());
                    jv::set(g, "ownK", f.get("ownK").cloned().unwrap_or(Value::Null));
                } else {
                    let (lo, hi) = crate::sheetmetal::limit("ownBa");
                    need(num(f.get("ownBa"), lo, hi), "sheet.file.bad_own_ba")?;
                    jv::set(g, "unfold", "allowance".into());
                    jv::set(g, "ownBa", f.get("ownBa").cloned().unwrap_or(Value::Null));
                }
                let _ = u;
            }
            if let Some(seg) = f.get("segments").filter(|s| !s.is_null()) {
                let (o_lo, o_hi) = crate::sheetmetal::limit("offset");
                let (l_lo, l_hi) = crate::sheetmetal::limit("length");
                let (a_lo, a_hi) = crate::sheetmetal::limit("angle");
                let ok = jv::as_arr(Some(seg)).is_some_and(|a| {
                    (1..=crate::sheetmetal::SEGMENTS_MAX).contains(&a.len())
                        && a.iter().all(|x| {
                            jv::truthy(Some(x))
                                && num(x.get("start"), o_lo, o_hi)
                                && num(x.get("width"), l_lo, l_hi)
                                && num(x.get("length"), l_lo, l_hi)
                                && num(x.get("angle"), a_lo, a_hi)
                        })
                });
                need(ok, "sheet.file.bad_values")?;
                let mapped: Vec<Value> = jv::arr(Some(seg))
                    .iter()
                    .map(|x| {
                        jv::obj(vec![
                            ("start", x.get("start").cloned().unwrap_or(Value::Null)),
                            ("width", x.get("width").cloned().unwrap_or(Value::Null)),
                            ("length", x.get("length").cloned().unwrap_or(Value::Null)),
                            ("angle", x.get("angle").cloned().unwrap_or(Value::Null)),
                        ])
                    })
                    .collect();
                jv::set(g, "segments", Value::Array(mapped));
                return Ok(true);
            }
            if let Some(up) = f.get("upTo").filter(|u| !u.is_null()) {
                let (lo, hi) = crate::sheetmetal::limit("upOffset");
                need(f.get("upOffset").is_none() || num(f.get("upOffset"), lo, hi), "sheet.file.bad_values")?;
                let r = match lost_point(Some(up), c) {
                    Some(v) => v,
                    None => point_ref(Some(up), c)?,
                };
                jv::set(g, "upTo", r);
                let off = match f.get("upOffset") {
                    None | Some(Value::Null) => jv::num(0.0),
                    Some(v) => v.clone(),
                };
                jv::set(g, "upOffset", off);
            }
            Ok(true)
        }
        "sheetcontour" => {
            let edge = edge_or_null(f.get("edge"))?;
            let sketch = sketch_ref()?;
            let flip = jv::is_true(f.get("flip")).into();
            let offs = offsets()?;
            for (k, v) in [("edge", edge), ("sketch", sketch), ("flip", flip), ("offsets", offs)] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetmiter" => {
            need(
                num(f.get("angle"), 1.0, 180.0) && num(f.get("length"), 0.01, 1e5) && num(f.get("gap"), 0.0, 100.0),
                "sheet.file.bad_values",
            )?;
            need(jv::as_arr(f.get("edges")).is_some_and(|a| a.len() <= 64), "sheet.file.bad_values")?;
            let mut edges = Vec::new();
            for e in jv::arr(f.get("edges")) {
                edges.push(edge_ref(Some(e), c)?);
            }
            for (k, v) in [
                ("edges", Value::Array(edges)),
                ("angle", f.get("angle").cloned().unwrap_or(Value::Null)),
                ("length", f.get("length").cloned().unwrap_or(Value::Null)),
                ("flip", jv::is_true(f.get("flip")).into()),
                ("gap", f.get("gap").cloned().unwrap_or(Value::Null)),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheethem" => {
            need(
                in_list(f.get("hem"), &crate::sheetmetal::HEMS)
                    && num(f.get("length"), 0.01, 1e5)
                    && num(f.get("gap"), 0.0, 100.0)
                    && num(f.get("r"), 0.0, 1000.0)
                    && num(f.get("angle"), 181.0, 330.0),
                "sheet.file.bad_values",
            )?;
            let edge = edge_or_null(f.get("edge"))?;
            let offs = offsets()?;
            for (k, v) in [
                ("edge", edge),
                ("hem", f.get("hem").cloned().unwrap_or(Value::Null)),
                ("length", f.get("length").cloned().unwrap_or(Value::Null)),
                ("gap", f.get("gap").cloned().unwrap_or(Value::Null)),
                ("r", f.get("r").cloned().unwrap_or(Value::Null)),
                ("angle", f.get("angle").cloned().unwrap_or(Value::Null)),
                ("flip", jv::is_true(f.get("flip")).into()),
                ("offsets", offs),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetjog" => {
            need(
                num(f.get("offset"), 0.02, 1e4)
                    && num(f.get("angle"), 5.0, 150.0)
                    && (matches!(f.get("r"), Some(Value::Null)) || num(f.get("r"), 0.0, 1000.0)),
                "sheet.file.bad_values",
            )?;
            let sketch = sketch_ref()?;
            for (k, v) in [
                ("sketch", sketch),
                ("offset", f.get("offset").cloned().unwrap_or(Value::Null)),
                ("angle", f.get("angle").cloned().unwrap_or(Value::Null)),
                ("r", f.get("r").cloned().unwrap_or(Value::Null)),
                ("flip", jv::is_true(f.get("flip")).into()),
                ("swap", jv::is_true(f.get("swap")).into()),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetbend" => {
            need(
                num(f.get("angle"), 1.0, 170.0) && (matches!(f.get("r"), Some(Value::Null)) || num(f.get("r"), 0.0, 1000.0)),
                "sheet.file.bad_values",
            )?;
            let sketch = sketch_ref()?;
            for (k, v) in [
                ("sketch", sketch),
                ("angle", f.get("angle").cloned().unwrap_or(Value::Null)),
                ("r", f.get("r").cloned().unwrap_or(Value::Null)),
                ("flip", jv::is_true(f.get("flip")).into()),
                ("swap", jv::is_true(f.get("swap")).into()),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetcorner" => {
            let fs = jv::as_arr(f.get("flanges"));
            let ok = in_list(f.get("corner"), &crate::sheetmetal::CORNERS)
                && num(f.get("gap"), 0.0, 100.0)
                && fs.is_some_and(|a| a.is_empty() || (a.len() == 2 && a.iter().all(|x| c.has(Some(x)))));
            need(ok, "sheet.file.bad_values")?;
            for (k, v) in [
                ("flanges", arr_copy(f.get("flanges"))),
                ("corner", f.get("corner").cloned().unwrap_or(Value::Null)),
                ("gap", f.get("gap").cloned().unwrap_or(Value::Null)),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetrip" => {
            need(matches!(f.get("gap"), Some(Value::Null)) || num(f.get("gap"), 0.0, 100.0), "sheet.file.bad_values")?;
            let edge = edge_or_null(f.get("edge"))?;
            let sketch = if jv::nullish(f.get("sketch")) { Value::Null } else { sketch_ref()? };
            for (k, v) in [("edge", edge), ("sketch", sketch), ("gap", f.get("gap").cloned().unwrap_or(Value::Null))] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetform" => {
            need(crate::sheet_form::form_numbers_ok(f), "sheet.file.bad_values")?;
            let sketch = sketch_ref()?;
            let face = if jv::nullish(f.get("face")) { Value::Null } else { face_ref(f.get("face"), c)? };
            let mut kv: Vec<(&str, Value)> = vec![
                ("sketch", sketch),
                ("face", face),
                ("shape", f.get("shape").cloned().unwrap_or(Value::Null)),
                ("diameter", f.get("diameter").cloned().unwrap_or(Value::Null)),
                ("depth", f.get("depth").cloned().unwrap_or(Value::Null)),
                ("top", f.get("top").cloned().unwrap_or(Value::Null)),
                ("length", f.get("length").cloned().unwrap_or(Value::Null)),
                ("width", f.get("width").cloned().unwrap_or(Value::Null)),
                ("height", f.get("height").cloned().unwrap_or(Value::Null)),
                ("angle", f.get("angle").cloned().unwrap_or(Value::Null)),
                ("flip", jv::is_true(f.get("flip")).into()),
            ];
            if jv::is_str(f.get("shape"), "knockout") {
                kv.push(("tabs", f.get("tabs").cloned().unwrap_or(Value::Null)));
                kv.push(("tabWidth", f.get("tabWidth").cloned().unwrap_or(Value::Null)));
                kv.push(("offset", f.get("offset").cloned().unwrap_or(Value::Null)));
            }
            for (k, v) in kv {
                jv::set(g, k, v);
            }
            if jv::is_str(f.get("shape"), "own") {
                let out_ok = match f.get("outline") {
                    Some(Value::Null) => true,
                    Some(Value::String(_)) => c.has(f.get("outline")) && c.ty(f.get("outline")) == Some("sketch"),
                    _ => false,
                };
                need(out_ok, "model.file.bad.its_sketch")?;
                let loops: Vec<Value> = jv::arr(f.get("loops"))
                    .iter()
                    .map(|l| {
                        Value::Array(
                            jv::arr(Some(l))
                                .iter()
                                .map(|p| {
                                    let q = jv::arr(Some(p));
                                    Value::Array(vec![q.first().cloned().unwrap_or(Value::Null), q.get(1).cloned().unwrap_or(Value::Null)])
                                })
                                .collect(),
                        )
                    })
                    .collect();
                for (k, v) in [
                    ("outline", f.get("outline").cloned().unwrap_or(Value::Null)),
                    ("form", f.get("form").cloned().unwrap_or(Value::Null)),
                    ("loops", Value::Array(loops)),
                    ("lean", f.get("lean").cloned().unwrap_or(Value::Null)),
                    ("open", f.get("open").cloned().unwrap_or(Value::Null)),
                ] {
                    jv::set(g, k, v);
                }
            }
            Ok(true)
        }
        "sheetjoin" => {
            need(
                (matches!(f.get("r"), Some(Value::Null)) || num(f.get("r"), 0.0, 1000.0))
                    && jv::as_arr(f.get("edges")).is_some_and(|a| a.len() <= 2),
                "sheet.file.bad_values",
            )?;
            let mut edges = Vec::new();
            for e in jv::arr(f.get("edges")) {
                edges.push(edge_ref(Some(e), c)?);
            }
            for (k, v) in [("edges", Value::Array(edges)), ("r", f.get("r").cloned().unwrap_or(Value::Null))] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetseam" => {
            need(
                in_list(f.get("seam"), &crate::sheetmetal::SEAMS)
                    && in_list(f.get("relief"), &crate::sheetmetal::SEAM_RELIEFS)
                    && num(f.get("gap"), 0.0, 100.0)
                    && num(f.get("size"), 0.01, 100.0)
                    && jv::as_arr(f.get("edges")).is_some_and(|a| a.len() <= 2),
                "sheet.file.bad_values",
            )?;
            let mut edges = Vec::new();
            for e in jv::arr(f.get("edges")) {
                edges.push(edge_ref(Some(e), c)?);
            }
            for (k, v) in [
                ("edges", Value::Array(edges)),
                ("seam", f.get("seam").cloned().unwrap_or(Value::Null)),
                ("gap", f.get("gap").cloned().unwrap_or(Value::Null)),
                ("relief", f.get("relief").cloned().unwrap_or(Value::Null)),
                ("size", f.get("size").cloned().unwrap_or(Value::Null)),
            ] {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        "sheetconvert" => {
            need(num(f.get("r"), 0.0, 1000.0) && num(f.get("k"), 0.0, 0.5), "sheet.file.bad_values")?;
            let bend_r_ok = match f.get("bendR") {
                None | Some(Value::Null) => true,
                v => num(v, 0.0, 1000.0),
            };
            let bends_ok = match f.get("bends") {
                None | Some(Value::Null) => true,
                Some(Value::Array(a)) => {
                    a.len() <= 200
                        && a.iter().all(|b| {
                            jv::is_obj_like(Some(b))
                                && num(b.get("r"), 0.0, 1000.0)
                                && b.get("at").is_some_and(|at| jv::truthy(Some(at)) && jv::is_obj_like(Some(at)))
                        })
                }
                _ => false,
            };
            need(bend_r_ok && bends_ok, "sheet.file.bad_values")?;
            let face = if jv::nullish(f.get("face")) { Value::Null } else { face_ref(f.get("face"), c)? };
            let mut kv: Vec<(&str, Value)> =
                vec![("face", face), ("r", f.get("r").cloned().unwrap_or(Value::Null)), ("k", f.get("k").cloned().unwrap_or(Value::Null))];
            if let Some((k, v)) = table()? {
                kv.push((k, v));
            }
            if let Some((k, v)) = order() {
                kv.push((k, v));
            }
            if let Some(br) = f.get("bendR").filter(|v| !v.is_null()) {
                kv.push(("bendR", br.clone()));
            }
            if let Some(a) = jv::as_arr(f.get("bends")).filter(|a| !a.is_empty()) {
                let mut out = Vec::new();
                for b in a {
                    let at = match b.get("at") {
                        Some(at) if jv::as_arr(at.get("faces")).is_some() => edge_ref(Some(at), c)?,
                        Some(at) => face_ref(Some(at), c)?,
                        None => face_ref(None, c)?,
                    };
                    out.push(jv::obj(vec![("at", at), ("r", b.get("r").cloned().unwrap_or(Value::Null))]));
                }
                kv.push(("bends", Value::Array(out)));
            }
            for (k, v) in kv {
                jv::set(g, k, v);
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// `bendPlaceOk(f)` of sheetmetal.js: the numbers of a shape pressed across a bend.
fn bend_place_ok(f: &Value) -> bool {
    crate::sheet_gusset::bend_ref_ok(f.get("bend"))
        && num(f.get("from"), -1e5, 1e5)
        && num(f.get("across"), -1e5, 1e5)
        && jv::int(f.get("count")).is_some_and(|c| (1.0..=200.0).contains(&c))
        && (jv::is_str(f.get("spacing"), "even") || num(f.get("spacing"), 0.1, 1e5))
}

/// `readSheet(f, g, c, R)` of 0.17: the sheet metal types as the 0.17 file reader takes them. The types whose reading did
/// not change are read by [`read_sheet`]; the 0.17 additions are the `rule` tag, a bend's `bump`, the formed shapes of a
/// body or across a bend, a round shell of `sheetconvert`, and `sheetloft`, `sheetroll`, `sheetgusset`, `sheetflatcut`
/// and `sheetprojcut`.
pub fn read_sheet_017(f: &Value, g: &mut Value, c: &Ctx) -> Result<bool, String> {
    use crate::sheetmetal as sm;
    let name = js::str_of(g.get("name"));
    let need = |cond: bool, key: &str| if cond { Ok(()) } else { Err(err(key, &name)) };
    let bad = "sheet.file.bad_values";
    let lim = |k: &str, v: Option<&Value>| {
        let (lo, hi) = sm::limit_017(k);
        num(v, lo, hi)
    };
    let sketch_ref = || -> Result<Value, String> {
        need(c.has(f.get("sketch")) && c.ty(f.get("sketch")) == Some("sketch"), "model.file.bad.its_sketch")?;
        Ok(f.get("sketch").cloned().unwrap_or(Value::Null))
    };
    let sketch_or_null = || if jv::nullish(f.get("sketch")) { Ok(Value::Null) } else { sketch_ref() };
    let edge_or_null = |e: Option<&Value>| -> Result<Value, String> { if jv::nullish(e) { Ok(Value::Null) } else { edge_ref(e, c) } };
    let offsets = || -> Result<Value, String> {
        need(
            jv::as_arr(f.get("offsets")).is_some_and(|a| a.len() == 2 && a.iter().all(|o| lim("offset", Some(o)))),
            "model.file.bad.its_offsets",
        )?;
        Ok(arr_copy(f.get("offsets")))
    };
    let table = || -> Result<Option<Value>, String> {
        if jv::nullish(f.get("table")) {
            return Ok(None);
        }
        Ok(Some(sm::clean_table(f.get("table")).ok_or_else(|| err("sheet.file.bad_table", &name))?))
    };
    let order = || -> Option<Value> {
        if jv::nullish(f.get("bendOrder")) {
            return None;
        }
        let o = sm::clean_bend_order(f.get("bendOrder"));
        if o.is_empty() { None } else { Some(Value::Array(o.into_iter().map(Value::String).collect())) }
    };
    let rule = || crate::sheet_rules::clean_rule_tag(f.get("rule"));
    let cp = |k: &str| f.get(k).cloned().unwrap_or(Value::Null);
    let put = |g: &mut Value, kv: Vec<(&str, Value)>| {
        for (k, v) in kv {
            jv::set(g, k, v);
        }
    };
    match jv::s(f, "type") {
        "sheetbase" | "sheetbend" | "sheetconvert" => {
            let ty = jv::s(f, "type").to_string();
            // the numbers of a bend's bump are read after the rest of the bend, as the JS does
            read_sheet(f, g, c)?;
            if ty == "sheetbase" {
                if let Some(r) = rule() {
                    jv::set(g, "rule", r);
                }
            } else if ty == "sheetbend" {
                if let Some(b) = f.get("bump").filter(|b| !b.is_null()) {
                    let by_count = b.get("count").is_some();
                    let (r0, r1) = sm::bump_range("radius");
                    let (s0, s1) = sm::bump_range("step");
                    let (c0, c1) = sm::bump_range("count");
                    let ok = b.is_object()
                        && num(b.get("radius"), r0, r1)
                        && by_count != b.get("step").is_some()
                        && if by_count {
                            jv::int(b.get("count")).is_some() && num(b.get("count"), c0, c1)
                        } else {
                            num(b.get("step"), s0, s1)
                        };
                    need(ok, bad)?;
                    let bump = if by_count {
                        jv::obj(vec![("radius", cp_of(b, "radius")), ("count", cp_of(b, "count"))])
                    } else {
                        jv::obj(vec![("radius", cp_of(b, "radius")), ("step", cp_of(b, "step"))])
                    };
                    jv::set(g, "bump", bump);
                }
            } else {
                if let Some(r) = rule() {
                    jv::set(g, "rule", r);
                }
                if jv::truthy(f.get("round")) {
                    jv::set(g, "round", true.into());
                }
                if jv::as_arr(f.get("rip")).is_some_and(|a| a.len() == 3 && a.iter().all(|x| jv::finite(Some(x)).is_some())) {
                    jv::set(g, "rip", arr_copy(f.get("rip")));
                }
                if lim("gap", f.get("gap")) && jv::finite(f.get("gap")).is_some_and(|x| x > 0.0) {
                    jv::set(g, "gap", cp("gap"));
                }
            }
            Ok(true)
        }
        "sheetloft" => {
            let prof = |k: &str| -> Result<Value, String> {
                need(c.has(f.get(k)) && c.ty(f.get(k)) == Some("sketch"), "model.file.bad.its_sketch")?;
                Ok(cp(k))
            };
            need(
                lim("t", f.get("t"))
                    && lim("r", f.get("r"))
                    && lim("k", f.get("k"))
                    && lim("tol", f.get("tol"))
                    && in_list(f.get("output"), &sm::LOFT_OUTPUTS)
                    && lim("t", f.get("reliefWidth")),
                bad,
            )?;
            let (a, b) = (prof("a")?, prof("b")?);
            let tb = table()?;
            put(
                g,
                vec![
                    ("a", a),
                    ("b", b),
                    ("tol", cp("tol")),
                    ("output", cp("output")),
                    ("reverse", jv::is_true(f.get("reverse")).into()),
                    ("flipB", jv::is_true(f.get("flipB")).into()),
                    ("t", cp("t")),
                    ("r", cp("r")),
                    ("k", cp("k")),
                    ("reliefWidth", cp("reliefWidth")),
                ],
            );
            if let Some(tb) = tb {
                jv::set(g, "table", tb);
            }
            if let Some(o) = order() {
                jv::set(g, "bendOrder", Value::Array(jv::arr(Some(&o)).to_vec()));
            }
            if let Some(r) = rule() {
                jv::set(g, "rule", r);
            }
            if let Some(sm_) = f.get("seam").filter(|s| !s.is_null()) {
                need(jv::is_obj_like(Some(sm_)) && num(sm_.get("at"), 0.0, 1.0) && lim("seamGap", sm_.get("gap")), bad)?;
                jv::set(g, "seam", jv::obj(vec![("at", cp_of(sm_, "at")), ("gap", cp_of(sm_, "gap"))]));
            }
            for key in ["startA", "startB"] {
                if let Some(v) = f.get(key).filter(|v| !v.is_null()) {
                    need(num(Some(v), 0.0, 1.0), bad)?;
                    jv::set(g, key, v.clone());
                }
            }
            Ok(true)
        }
        "sheetroll" => {
            need(
                lim("rollAngle", f.get("angle"))
                    && lim("rollGap", f.get("gap"))
                    && lim("rollRadius", f.get("radius"))
                    && lim("rollRadius", f.get("unrollR"))
                    && lim("length", f.get("unrollL"))
                    && in_list(f.get("unroll"), &sm::ROLL_UNROLL)
                    && in_list(f.get("relief"), &["rect", "none"])
                    && lim("t", f.get("reliefWidth")),
                bad,
            )?;
            let mut axis = Value::Null;
            if let Some(a) = f.get("axis").filter(|a| jv::truthy(Some(a))) {
                need(jv::is_obj_like(Some(a)) && in_list(a.get("kind"), &sm::ROLL_AXES), bad)?;
                axis = match jv::s(a, "kind") {
                    "edge" => jv::obj(vec![("kind", "edge".into()), ("edge", edge_ref(a.get("edge"), c)?)]),
                    "world" => {
                        need(in_list(a.get("axis"), &["x", "y", "z"]), bad)?;
                        jv::obj(vec![("kind", "world".into()), ("axis", cp_of(a, "axis"))])
                    }
                    "line" => {
                        need(c.has(a.get("sketch")) && a.get("entity").and_then(Value::as_str).is_some_and(|e| js::len16(e) <= 40), bad)?;
                        jv::obj(vec![("kind", "line".into()), ("sketch", cp_of(a, "sketch")), ("entity", cp_of(a, "entity"))])
                    }
                    _ => {
                        need(c.has(a.get("feature")), bad)?;
                        jv::obj(vec![("kind", cp_of(a, "kind")), ("feature", cp_of(a, "feature"))])
                    }
                };
            }
            let sk = sketch_or_null()?;
            let edge = edge_or_null(f.get("edge"))?;
            let offs = offsets()?;
            put(
                g,
                vec![
                    ("sketch", sk),
                    ("axis", axis),
                    ("edge", edge),
                    ("angle", cp("angle")),
                    ("reverse", jv::is_true(f.get("reverse")).into()),
                    ("flip", jv::is_true(f.get("flip")).into()),
                    ("gap", cp("gap")),
                    ("radius", cp("radius")),
                    ("offsets", offs),
                    ("relief", cp("relief")),
                    ("reliefWidth", cp("reliefWidth")),
                    ("unroll", cp("unroll")),
                    ("unrollR", cp("unrollR")),
                    ("unrollL", cp("unrollL")),
                ],
            );
            if f.get("t").is_some() {
                need(
                    lim("t", f.get("t")) && lim("r", f.get("r")) && lim("k", f.get("k")),
                    "model.file.bad.its_thickness_radius_k_factor_or_depth",
                )?;
                let tb = table()?;
                put(g, vec![("t", cp("t")), ("r", cp("r")), ("k", cp("k"))]);
                if let Some(tb) = tb {
                    jv::set(g, "table", tb);
                }
                if let Some(o) = order() {
                    jv::set(g, "bendOrder", Value::Array(jv::arr(Some(&o)).to_vec()));
                }
                if let Some(r) = rule() {
                    jv::set(g, "rule", r);
                }
            }
            Ok(true)
        }
        "sheetform" => {
            need(crate::sheet_form::form_numbers_ok_017(f), bad)?;
            let place_bend = jv::is_str(f.get("place"), "bend");
            let sketch = if place_bend && !jv::truthy(f.get("sketch")) { Value::Null } else { sketch_ref()? };
            let face = if jv::nullish(f.get("face")) { Value::Null } else { face_ref(f.get("face"), c)? };
            put(
                g,
                vec![
                    ("sketch", sketch),
                    ("face", face),
                    ("shape", cp("shape")),
                    ("diameter", cp("diameter")),
                    ("depth", cp("depth")),
                    ("top", cp("top")),
                    ("length", cp("length")),
                    ("width", cp("width")),
                    ("height", cp("height")),
                    ("angle", cp("angle")),
                    ("flip", jv::is_true(f.get("flip")).into()),
                ],
            );
            if jv::is_str(f.get("shape"), "knockout") {
                put(g, vec![("tabs", cp("tabs")), ("tabWidth", cp("tabWidth")), ("offset", cp("offset"))]);
            }
            if jv::is_str(f.get("shape"), "body") {
                let punch = match f.get("punch").filter(|p| !p.is_null()) {
                    Some(p) => crate::sheet_punch::Punch::from_json(p).map_or_else(|| p.clone(), |q| q.to_json()),
                    None => Value::Null,
                };
                put(g, vec![("punch", punch), ("form", cp("form"))]);
            }
            if place_bend {
                need(bend_place_ok(f), bad)?;
                put(
                    g,
                    vec![
                        ("place", "bend".into()),
                        ("bend", cp("bend")),
                        ("from", cp("from")),
                        ("across", cp("across")),
                        ("count", cp("count")),
                        ("spacing", cp("spacing")),
                    ],
                );
            }
            if jv::is_str(f.get("shape"), "own") {
                let out_ok = match f.get("outline") {
                    Some(Value::Null) => true,
                    Some(Value::String(_)) => c.has(f.get("outline")) && c.ty(f.get("outline")) == Some("sketch"),
                    _ => false,
                };
                need(out_ok, "model.file.bad.its_sketch")?;
                let loops: Vec<Value> = jv::arr(f.get("loops"))
                    .iter()
                    .map(|l| {
                        Value::Array(
                            jv::arr(Some(l))
                                .iter()
                                .map(|p| {
                                    let q = jv::arr(Some(p));
                                    Value::Array(vec![q.first().cloned().unwrap_or(Value::Null), q.get(1).cloned().unwrap_or(Value::Null)])
                                })
                                .collect(),
                        )
                    })
                    .collect();
                put(
                    g,
                    vec![
                        ("outline", cp("outline")),
                        ("form", cp("form")),
                        ("loops", Value::Array(loops)),
                        ("lean", cp("lean")),
                        ("open", cp("open")),
                    ],
                );
            }
            Ok(true)
        }
        "sheetgusset" => {
            need(crate::sheet_gusset::gusset_numbers_ok(f), bad)?;
            put(
                g,
                vec![
                    ("bend", cp("bend")),
                    ("style", cp("style")),
                    ("width", cp("width")),
                    ("reach", cp("reach")),
                    ("count", cp("count")),
                    ("from", cp("from")),
                    ("spacing", cp("spacing")),
                    ("flip", jv::is_true(f.get("flip")).into()),
                ],
            );
            Ok(true)
        }
        "sheetflatcut" => {
            let sk_ok = jv::nullish(f.get("sketch")) || f.get("sketch").is_some_and(Value::is_string);
            let pc_ok = jv::nullish(f.get("piece")) || f.get("piece").and_then(Value::as_str).is_some_and(|s| js::len16(s) <= 80);
            need(sk_ok && pc_ok, bad)?;
            put(g, vec![("sketch", cp("sketch")), ("piece", cp("piece"))]);
            Ok(true)
        }
        "sheetprojcut" => {
            let sk_ok = jv::nullish(f.get("sketch")) || f.get("sketch").is_some_and(Value::is_string);
            let through = if jv::nullish(f.get("through")) { Value::String("all".into()) } else { cp("through") };
            let tol_ok = f.get("tol").is_none() || num(f.get("tol"), 0.001, 1.0);
            need(sk_ok && in_list(Some(&through), &sm::PROJCUT_THROUGH) && tol_ok, bad)?;
            let tol = if jv::nullish(f.get("tol")) { jv::num(0.005) } else { cp("tol") };
            put(g, vec![("sketch", cp("sketch")), ("through", through), ("flip", jv::truthy(f.get("flip")).into()), ("tol", tol)]);
            Ok(true)
        }
        _ => read_sheet(f, g, c),
    }
}

fn cp_of(v: &Value, k: &str) -> Value {
    v.get(k).cloned().unwrap_or(Value::Null)
}

/// `readRib(f, g, c)`.
pub fn read_rib(f: &Value, g: &mut Value, c: &Ctx) -> Result<bool, String> {
    if jv::s(f, "type") != "rib" {
        return Ok(false);
    }
    let name = js::str_of(g.get("name"));
    let need = |cond: bool, key: &str| if cond { Ok(()) } else { Err(err(key, &name)) };
    need(c.has(f.get("sketch")) && c.ty(f.get("sketch")) == Some("sketch"), "model.file.bad.its_sketch")?;
    need(num(f.get("t"), 1e-4, 1e5), "model.file.bad.its_thickness")?;
    need(in_list(f.get("side"), &["mid", "front", "back"]), "model.file.bad.its_side")?;
    for k in ["sketch", "t", "side"] {
        jv::set(g, k, f.get(k).cloned().unwrap_or(Value::Null));
    }
    jv::set(g, "flip", jv::is_true(f.get("flip")).into());
    Ok(true)
}

/// `readThread(f, g, c, R)`.
pub fn read_thread(f: &Value, g: &mut Value, c: &Ctx) -> Result<bool, String> {
    if jv::s(f, "type") != "thread" {
        return Ok(false);
    }
    let name = js::str_of(g.get("name"));
    let need = |cond: bool, key: &str| if cond { Ok(()) } else { Err(err(key, &name)) };
    let form = f.get("form").and_then(Value::as_str);
    need(matches!(form, Some("iso" | "tr")), "thread.file.bad.form")?;
    let size_ok = jv::is_str(f.get("size"), "auto")
        || f.get("size").and_then(Value::as_str).is_some_and(|s| crate::threads::table_row(form.unwrap_or(""), s).is_some());
    need(size_ok, "model.file.bad.the_thread_size")?;
    need(jv::nullish(f.get("length")) || num(f.get("length"), 1e-3, 1e5), "thread.file.bad.length")?;
    need(f.get("clearance").is_none() || num(f.get("clearance"), 0.0, 5.0), "thread.file.bad.clearance")?;
    need(f.get("hand").is_none() || in_list(f.get("hand"), &["right", "left"]), "thread.file.bad.hand")?;
    need(jv::as_arr(f.get("faces")).is_some_and(|a| a.len() <= 100), "model.file.list.the_face_list")?;
    let faces: Result<Vec<Value>, String> = jv::arr(f.get("faces")).iter().map(|r| face_ref(Some(r), c)).collect();
    let faces = wrap(faces, "model.file.in.its_faces", &name)?;
    let nn = |k: &str, d: Value| f.get(k).filter(|v| !v.is_null()).cloned().unwrap_or(d);
    for (k, v) in [
        ("faces", Value::Array(faces)),
        ("form", f.get("form").cloned().unwrap_or(Value::Null)),
        ("size", f.get("size").cloned().unwrap_or(Value::Null)),
        ("length", nn("length", Value::Null)),
        ("flip", jv::is_true(f.get("flip")).into()),
        ("modelled", jv::is_true(f.get("modelled")).into()),
        ("clearance", nn("clearance", jv::num(crate::threads::DEFAULT_CLEARANCE))),
        ("hand", nn("hand", "right".into())),
    ] {
        jv::set(g, k, v);
    }
    if f.get("followClearance") == Some(&Value::Bool(true)) {
        jv::set(g, "followClearance", true.into());
    }
    Ok(true)
}

/// `readHoleThread(f, g)`.
pub fn read_hole_thread(f: &Value, g: &mut Value) -> Result<(), String> {
    if f.get("modelled").is_none() && f.get("clearance").is_none() {
        return Ok(());
    }
    if f.get("clearance").is_some() && !num(f.get("clearance"), 0.0, 5.0) {
        return Err(t("thread.file.bad.clearance", &[("name", F::S(js::str_of(g.get("name"))))]));
    }
    if jv::is_true(f.get("modelled")) {
        jv::set(g, "modelled", true.into());
        jv::set(
            g,
            "clearance",
            f.get("clearance").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| jv::num(crate::threads::DEFAULT_CLEARANCE)),
        );
        if f.get("followClearance") == Some(&Value::Bool(true)) {
            jv::set(g, "followClearance", true.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ctx() -> (HashSet<String>, HashMap<String, String>) {
        let mut ids = HashSet::new();
        ids.insert("f1".to_string());
        let mut types = HashMap::new();
        types.insert("f1".to_string(), "extrude".to_string());
        (ids, types)
    }

    #[test]
    fn the_extrude_reader_keeps_twist_dir_and_start() {
        let (ids, types) = ctx();
        let c = Ctx { ids: &ids, types: &types, any_id: false };
        let f = json!({
            "id": "f1", "type": "extrude", "name": "Extrude1",
            "start": "offset", "startOffset": 12.5,
            "twist": 45, "dir": {"kind": "world", "axis": "x"}, "depthSq": true
        });
        let mut g = json!({"id":"f1","type":"extrude","name":"Extrude1"});
        assert!(read_design(&f, &mut g, &c).unwrap_or(false));
        assert_eq!(g.get("start").and_then(Value::as_str), Some("offset"));
        assert_eq!(g.get("startOffset").and_then(Value::as_f64), Some(12.5));
        assert_eq!(g.get("twist").and_then(Value::as_f64), Some(45.0));
        assert_eq!(g.get("depthSq").and_then(Value::as_bool), Some(true));
        assert_eq!(g.get("dir").and_then(|d| d.get("axis")).and_then(Value::as_str), Some("x"));
        // the defaults are not written (an old part reads back byte for byte the same)
        let f2 = json!({"id":"f1","type":"extrude","name":"E","twist":0,"depthSq":true,"startOffset":3});
        let mut g2 = json!({"id":"f1","type":"extrude","name":"E"});
        assert!(read_design(&f2, &mut g2, &c).unwrap_or(false));
        assert!(g2.get("twist").is_none());
        assert!(g2.get("depthSq").is_none());
        assert!(g2.get("dir").is_none());
        assert!(g2.get("start").is_none());
        // a start 'sketch' is the same as none
        let f3 = json!({"id":"f1","type":"extrude","start":"sketch"});
        let mut g3 = json!({"id":"f1","type":"extrude"});
        assert!(read_design(&f3, &mut g3, &c).unwrap_or(false));
        assert!(g3.get("start").is_none());
        // a start from a plane is kept
        let f4 = json!({"id":"f1","type":"extrude","start":"face","startFace":{"kind":"base","name":"front"}});
        let mut g4 = json!({"id":"f1","type":"extrude"});
        assert!(read_design(&f4, &mut g4, &c).unwrap_or(false));
        assert_eq!(g4.get("start").and_then(Value::as_str), Some("face"));
        assert_eq!(g4.get("startFace").and_then(|p| p.get("kind")).and_then(Value::as_str), Some("base"));
        assert_eq!(g4.get("startFace").and_then(|p| p.get("name")).and_then(Value::as_str), Some("front"));
    }

    #[test]
    fn bad_start_twist_and_dir_are_refused() {
        let (ids, types) = ctx();
        let c = Ctx { ids: &ids, types: &types, any_id: false };
        let mut g = json!({"id":"f1","type":"extrude"});
        for (f, what) in [
            (json!({"id":"f1","type":"extrude","start":"side"}), "start"),
            (json!({"id":"f1","type":"extrude","start":"offset","startOffset":"x"}), "offset text"),
            (json!({"id":"f1","type":"extrude","start":"offset","startOffset":2000000}), "offset too big"),
            (json!({"id":"f1","type":"extrude","start":"offset","startOffset":null}), "offset null"),
            (json!({"id":"f1","type":"extrude","twist":4000}), "twist"),
            (json!({"id":"f1","type":"extrude","depthSq":"yes"}), "depthSq text"),
            (json!({"id":"f1","type":"extrude","depthSq":null}), "depthSq null"),
            (json!({"id":"f1","type":"extrude","dir":{"kind":"world","axis":"q"}}), "dir"),
            (json!({"id":"f1","type":"extrude","start":"face","startFace":{"kind":"nope"}}), "start face"),
        ] {
            assert!(read_design(&f, &mut g, &c).is_err(), "{what} was accepted");
        }
        // the start face error names the feature and the problem without its full stop
        let f = json!({"id":"f1","type":"extrude","start":"face","startFace":{"kind":"nope"}});
        let err = read_design(&f, &mut g, &c).err().unwrap_or_default();
        assert!(err.ends_with('.') && !err.contains(".."), "{err}");
        // a start offset of 0 is still written (only "sketch"/absent is left out)
        let f = json!({"id":"f1","type":"extrude","start":"offset"});
        let mut g5 = json!({"id":"f1","type":"extrude"});
        assert!(read_design(&f, &mut g5, &c).unwrap_or(false));
        assert_eq!(g5.get("start").and_then(Value::as_str), Some("offset"));
        assert_eq!(g5.get("startOffset").and_then(Value::as_f64), Some(0.0));
    }
}
