//! The 0.17 readers of the step types `read_part` did not read: outlines, heal, split face, offset face, merge faces, resize hole,
//! reblend, tab and slot, move face, make plain, QR code, braille, edge profile, shape, point pattern (with pattern-skip.js `cleanSkip`,
//! pattern-moved.js `cleanMoved`, pattern-values.js `cleanValues`). Each is the reader of the same name in the 0.17.0 JavaScript; a
//! refusal says what the JS says (`t(key, { name })`). `c` is part.js's reader context (`ids`, `types`).

use crate::expr;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::re;
use crate::readers::{self as rd, Ctx};
use serde_json::{Map, Value};

fn fin(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}
fn bad(key: &str, g: &Value) -> String {
    t(key, &[("name", F::S(js::string_of(g.get("name"))))])
}
fn need(ok: bool, key: &str, g: &Value) -> Result<(), String> {
    if ok { Ok(()) } else { Err(bad(key, g)) }
}
fn cp(f: &Value, k: &str) -> Value {
    f.get(k).cloned().unwrap_or(Value::Null)
}
fn in_list(v: Option<&Value>, l: &[&str]) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| l.contains(&s))
}
fn known_name(c: &Ctx, n: Option<&Value>) -> bool {
    rd::good_name(n) && re::name_features(jv::as_str(n).unwrap_or("")).iter().all(|x| c.ids.contains(x))
}
fn arr_copy(v: Option<&Value>) -> Value {
    Value::Array(jv::arr(v).to_vec())
}
/// `{ name, ...(r.at ? { at: [...r.at] } : {}) }` after the face reference and position checks.
fn face_rec(r: &Value, c: &Ctx, g: &Value) -> Result<Value, String> {
    need(jv::truthy(Some(r)) && known_name(c, r.get("name")), "model.file.bad.a_face_reference", g)?;
    need(r.get("at").is_none() || rd::vec3_abs(r.get("at")), "model.file.bad.a_face_position", g)?;
    let mut o = jv::obj(vec![("name", cp(r, "name"))]);
    if jv::truthy(r.get("at")) {
        jv::set(&mut o, "at", arr_copy(r.get("at")));
    }
    Ok(o)
}
fn face_recs(f: &Value, c: &Ctx, g: &Value, max: usize) -> Result<Value, String> {
    need(jv::as_arr(f.get("faces")).is_some_and(|a| a.len() <= max), "model.file.bad.its_face_list", g)?;
    let mut out = Vec::new();
    for r in jv::arr(f.get("faces")) {
        out.push(face_rec(r, c, g)?);
    }
    Ok(Value::Array(out))
}
/// `c.readPlane(f.plane, c.ids, c.types)` with the step's own words for a refusal.
fn plane_with(f: &Value, c: &Ctx, g: &Value, key: &str) -> Result<Value, String> {
    rd::read_plane(f.get("plane"), c, true)
        .map_err(|e| t(key, &[("name", F::S(js::string_of(g.get("name")))), ("problem", F::S(js::drop_final_dot(&e)))]))
}

// ---------------------------------------------------------------- outlines.js

pub const OUTLINE_MAX: usize = 3;
pub const OUTLINE_OPS: [&str; 4] = ["add", "cut", "intersect", "new"];
/// `readOutlines(f, g, c)`.
pub fn read_outlines(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let k = "outlines.file.bad";
    need(jv::as_arr(f.get("sketches")).is_some_and(|a| a.len() <= OUTLINE_MAX), k, g)?;
    let all = jv::arr(f.get("sketches"))
        .iter()
        .all(|s| s.as_str().is_some_and(|s| c.ids.contains(s) && c.types.get(s).map(String::as_str) == Some("sketch")));
    need(all, k, g)?;
    need(in_list(f.get("op"), &OUTLINE_OPS), k, g)?;
    jv::set(g, "sketches", arr_copy(f.get("sketches")));
    jv::set(g, "op", cp(f, "op"));
    Ok(())
}

// ---------------------------------------------------------------- heal-model.js

/// `readHeal(f, g, need, num)`.
pub fn read_heal(f: &Value, g: &mut Value) -> Result<(), String> {
    let body_ok = f.get("body").and_then(Value::as_str).is_some_and(|b| {
        let n = js::len16(b);
        n > 0 && n <= 200
    });
    need(body_ok, "model.file.bad.a_body", g)?;
    need(fin(f.get("loose"), 0.0, 0.5), "model.file.bad.the_size", g)?;
    need(fin(f.get("sliver"), 1e-9, 1e5), "model.file.bad.the_size", g)?;
    if !jv::nullish(f.get("join")) {
        need(fin(f.get("join"), 1e-9, 1e5), "model.file.bad.the_size", g)?;
    }
    let join = if f.get("join").is_none() { Value::Null } else { cp(f, "join") };
    for (k, v) in [
        ("body", cp(f, "body")),
        ("loose", cp(f, "loose")),
        ("sliver", cp(f, "sliver")),
        ("flip", Value::Bool(!matches!(f.get("flip"), Some(Value::Bool(false))))),
        ("close", Value::Bool(!matches!(f.get("close"), Some(Value::Bool(false))))),
        ("join", join),
    ] {
        jv::set(g, k, v);
    }
    if let Some(rep) = f.get("report").filter(|r| jv::is_obj_like(Some(r))) {
        let mut r = Map::new();
        for k in [
            "looseRemoved",
            "looseVolume",
            "flipped",
            "slivers",
            "welded",
            "holesFilled",
            "holesLeft",
            "crossingBefore",
            "crossingAfter",
            "volumeBefore",
            "volumeAfter",
            "removedShare",
            "joined",
            "joinDist",
        ] {
            if let Some(x) = jv::finite(rep.get(k)) {
                r.insert(k.to_string(), jv::num(x));
            }
        }
        jv::set(g, "report", Value::Object(r));
    }
    Ok(())
}

// ---------------------------------------------------------------- splitface.js, directface.js

pub const MAX_SPLIT_FACES: usize = 64;
/// `readSplitface(f, g, c)`.
pub fn read_splitface(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let faces = face_recs(f, c, g, MAX_SPLIT_FACES)?;
    jv::set(g, "faces", faces);
    let tool = f.get("tool");
    let kind = tool.and_then(|t| t.get("kind")).and_then(Value::as_str);
    let key = "splitface.file.bad.cutter";
    match kind {
        Some("base") => {
            need(in_list(tool.and_then(|t| t.get("name")), &["front", "top", "right"]), key, g)?;
            jv::set(g, "tool", jv::obj(vec![("kind", "base".into()), ("name", cp(tool.unwrap_or(&Value::Null), "name"))]));
        }
        Some("ref") => {
            let feat = tool.and_then(|t| t.get("feature"));
            let ok = feat.and_then(Value::as_str).is_some_and(|s| c.ids.contains(s) && c.types.get(s).map(String::as_str) == Some("plane"));
            need(ok, key, g)?;
            jv::set(g, "tool", jv::obj(vec![("kind", "ref".into()), ("feature", feat.cloned().unwrap_or(Value::Null))]));
        }
        Some("face") => {
            let r = tool.and_then(|t| t.get("face")).cloned().unwrap_or(Value::Null);
            let face = face_rec(&r, c, g)?;
            jv::set(g, "tool", jv::obj(vec![("kind", "face".into()), ("face", face)]));
        }
        _ => {
            let sk = f.get("sketch").and_then(Value::as_str);
            need(
                sk.is_some_and(|s| c.ids.contains(s) && c.types.get(s).map(String::as_str) == Some("sketch")) && kind == Some("sketch"),
                key,
                g,
            )?;
            jv::set(g, "tool", jv::obj(vec![("kind", "sketch".into())]));
            jv::set(g, "sketch", cp(f, "sketch"));
        }
    }
    Ok(())
}

pub const MAX_DIRECT_FACES: usize = 64;
/// `readDirectface(f, g, c)` (offsetface and mergefaces).
pub fn read_directface(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let faces = face_recs(f, c, g, MAX_DIRECT_FACES)?;
    jv::set(g, "faces", faces);
    if jv::is_str(g.get("type"), "mergefaces") {
        need(matches!(f.get("all"), None | Some(Value::Bool(_))), "mergefaces.file.bad.value", g)?;
        jv::set(g, "all", jv::is_true(f.get("all")).into());
        return Ok(());
    }
    need(fin(f.get("distance"), -1e5, 1e5), "offsetface.file.bad.value", g)?;
    jv::set(g, "distance", cp(f, "distance"));
    if !jv::nullish(f.get("to")) {
        let p = rd::read_plane(f.get("to"), c, true)?;
        jv::set(g, "to", p);
    }
    Ok(())
}

// ---------------------------------------------------------------- resizehole.js, reblend.js

/// `readResizehole(f, g, c)`.
pub fn read_resizehole(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    need(jv::as_arr(f.get("faces")).is_some_and(|a| a.len() <= 1), "model.file.bad.its_face_list", g)?;
    let mut faces = Vec::new();
    for r in jv::arr(f.get("faces")) {
        faces.push(face_rec(r, c, g)?);
    }
    jv::set(g, "faces", Value::Array(faces));
    let or0 = |k: &str| if jv::nullish(f.get(k)) { jv::num(0.0) } else { cp(f, k) };
    let (d, u, v) = (or0("diameter"), or0("moveU"), or0("moveV"));
    let ok = fin(Some(&d), 0.0, 1e5) && fin(Some(&u), -1e5, 1e5) && fin(Some(&v), -1e5, 1e5);
    jv::set(g, "diameter", d);
    jv::set(g, "moveU", u);
    jv::set(g, "moveV", v);
    need(ok, "resizehole.file.bad.value", g)
}

pub const MAX_REBLEND_FACES: usize = 64;
/// `readReblend(f, g, c)`.
pub fn read_reblend(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let faces = face_recs(f, c, g, MAX_REBLEND_FACES)?;
    jv::set(g, "faces", faces);
    let kind = if jv::nullish(f.get("kind")) { Value::String(String::new()) } else { cp(f, "kind") };
    let size = if jv::nullish(f.get("size")) { jv::num(0.0) } else { cp(f, "size") };
    let ok = in_list(Some(&kind), &["", "fillet", "chamfer"]) && fin(Some(&size), 0.0, 1e5);
    jv::set(g, "kind", kind);
    jv::set(g, "size", size);
    need(ok, "reblend.file.bad.value", g)
}

// ---------------------------------------------------------------- tab-slot.js

pub const MAX_TABS: f64 = 100.0;
/// `tabSlotProblem(f)`: is anything wrong with the numbers and choices?
pub fn tab_slot_problem(f: &Value) -> bool {
    let style = f.get("style");
    if style.is_some() && !in_list(style, &["tab", "finger"]) {
        return true;
    }
    if !in_list(f.get("layout"), &["count", "spacing"]) {
        return true;
    }
    let layout = jv::s(f, "layout");
    let count_ok = |lo: f64| jv::int(f.get("count")).is_some_and(|n| n >= lo && n <= MAX_TABS);
    if jv::is_str(style, "finger") && layout == "count" && !count_ok(2.0) {
        return true;
    }
    if layout == "count" && !count_ok(1.0) {
        return true;
    }
    if layout == "spacing" && !fin(f.get("spacing"), 1e-6, 1e5) {
        return true;
    }
    !(fin(f.get("length"), 0.0, 1e5)
        && fin(f.get("margin"), 0.0, 1e5)
        && fin(f.get("gap"), 0.0, 100.0)
        && fin(f.get("relief"), 0.0, 1000.0))
}
/// `readTabSlot(f, g, c)`.
pub fn read_tab_slot(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    need(jv::as_arr(f.get("faces")).is_some_and(|a| a.len() == 2), "tabslot.file.bad.faces", g)?;
    let mut faces = Vec::new();
    for r in jv::arr(f.get("faces")) {
        need(jv::truthy(Some(r)) && known_name(c, r.get("name")), "model.file.bad.a_face_reference", g)?;
        need(r.get("at").is_none() || rd::vec3_abs(r.get("at")), "model.file.bad.a_face_position", g)?;
        let mut o = jv::obj(vec![("name", cp(r, "name"))]);
        if jv::truthy(r.get("at")) {
            jv::set(&mut o, "at", arr_copy(r.get("at")));
        }
        faces.push(o);
    }
    jv::set(g, "faces", Value::Array(faces));
    for k in ["layout", "count", "spacing", "length", "margin", "gap", "relief"] {
        if let Some(v) = f.get(k) {
            jv::set(g, k, v.clone());
        }
    }
    if let Some(s) = f.get("style")
        && !jv::is_str(Some(s), "tab")
    {
        jv::set(g, "style", s.clone());
    }
    need(!tab_slot_problem(g), "tabslot.file.bad.size", g)
}

// ---------------------------------------------------------------- moveface.js

pub const MOVEFACE_DIRS: [&str; 4] = ["normal", "x", "y", "z"];
pub const COPY_AXES: [&str; 4] = ["x", "y", "z", "face"];
pub const MAX_MOVE_FACES: usize = 64;
pub const MAX_TURN: f64 = 60.0;

fn edge_ok(e: Option<&Value>, known: &dyn Fn(Option<&Value>) -> bool) -> bool {
    let Some(e) = e.filter(|e| jv::truthy(Some(e))) else { return false };
    jv::as_arr(e.get("faces")).is_some_and(|fs| fs.len() == 2 && fs.iter().all(|n| known(Some(n))))
        && (e.get("at").is_none() || rd::vec3_abs(e.get("at")))
}
fn edge_copy(e: &Value) -> Value {
    let mut o = jv::obj(vec![("faces", arr_copy(e.get("faces")))]);
    if jv::truthy(e.get("at")) {
        jv::set(&mut o, "at", arr_copy(e.get("at")));
    }
    o
}
fn move_vec_ok(v: Option<&Value>) -> bool {
    jv::as_arr(v).is_some_and(|a| a.len() == 3 && a.iter().all(|x| fin(Some(x), -1e5, 1e5) && x.as_f64().is_some_and(|y| y.abs() <= 1e5)))
}
/// `copyProblem(f)` (moveface.js): is anything wrong with a copy's numbers?
fn copy_problem(f: &Value) -> bool {
    let shifts = ["x", "y", "z"].iter().all(|k| fin(f.get(k), -1e5, 1e5));
    !(shifts && fin(f.get("angle"), -3600.0, 3600.0) && in_list(f.get("axis"), &COPY_AXES))
}
/// `readMoveface(f, g, c)`.
pub fn read_moveface(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let mut faces = Vec::new();
    need(jv::as_arr(f.get("faces")).is_some_and(|a| a.len() <= MAX_MOVE_FACES), "model.file.bad.its_face_list", g)?;
    for r in jv::arr(f.get("faces")) {
        faces.push(face_rec(r, c, g)?);
    }
    // a picked face twice is a bad list
    let key = |r: &Value| {
        let at = jv::arr(r.get("at")).iter().map(|x| js::num_str(x.as_f64().unwrap_or(f64::NAN))).collect::<Vec<_>>().join(",");
        format!("{}@{at}", jv::s(r, "name"))
    };
    let mut seen: Vec<String> = Vec::new();
    for r in &faces {
        let k = key(r);
        if !seen.contains(&k) {
            seen.push(k);
        }
    }
    need(seen.len() == faces.len(), "model.file.bad.its_face_list", g)?;
    jv::set(g, "faces", Value::Array(faces));
    let known = |n: Option<&Value>| known_name(c, n);
    let axis_ok = |a: Option<&Value>| match a {
        Some(Value::String(s)) => ["x", "y", "z"].contains(&s.as_str()),
        Some(v) if jv::truthy(Some(v)) && v.is_object() => edge_ok(v.get("edge"), &known),
        _ => false,
    };
    let dir_ok = |d: Option<&Value>| match d {
        Some(Value::String(s)) => MOVEFACE_DIRS.contains(&s.as_str()),
        Some(v) if jv::truthy(Some(v)) && v.is_object() => edge_ok(v.get("edge"), &known),
        _ => false,
    };
    if f.get("copy").is_some() && !matches!(f.get("copy"), Some(Value::Bool(false))) {
        need(jv::is_true(f.get("copy")) && !copy_problem(f), "moveface.file.bad.value", g)?;
        jv::set(g, "copy", true.into());
        for k in ["x", "y", "z", "angle", "axis"] {
            jv::set(g, k, cp(f, k));
        }
        for k in ["dir", "distance", "turn"] {
            jv::del(g, k);
        }
        return Ok(());
    }
    jv::del(g, "copy");
    if jv::is_true(f.get("curved")) && !jv::truthy(f.get("turn")) {
        jv::set(g, "curved", true.into());
    } else {
        jv::del(g, "curved");
    }
    if !jv::nullish(f.get("turn")) {
        let u = f.get("turn").cloned().unwrap_or(Value::Null);
        let ok = (u.is_object() || u.is_array()) && axis_ok(u.get("axis")) && fin(u.get("angle"), -MAX_TURN, MAX_TURN);
        need(ok && u.get("angle").and_then(Value::as_f64).is_some_and(|a| a.abs() <= MAX_TURN), "moveface.file.bad.turn", g)?;
        let mut through: Option<Value> = None;
        if !jv::nullish(u.get("through")) {
            match rd::point_ref(u.get("through"), c) {
                Ok(p) => through = Some(p),
                Err(_) => need(false, "moveface.file.bad.turn", g)?,
            }
        }
        let axis = match u.get("axis") {
            Some(Value::String(s)) => Value::String(s.clone()),
            Some(a) => jv::obj(vec![("edge", edge_copy(a.get("edge").unwrap_or(&Value::Null)))]),
            None => Value::Null,
        };
        let mut turn = jv::obj(vec![("axis", axis), ("angle", cp(&u, "angle"))]);
        if let Some(p) = through {
            jv::set(&mut turn, "through", p);
        }
        jv::set(g, "turn", turn);
        jv::del(g, "dir");
        jv::del(g, "distance");
        return Ok(());
    }
    let dir = match f.get("dir") {
        None | Some(Value::Null) => Value::String("normal".into()),
        Some(d) => d.clone(),
    };
    if dir.is_object() && dir.get("v").is_some_and(Value::is_array) {
        need(move_vec_ok(dir.get("v")), "moveface.file.bad.value", g)?;
        jv::set(g, "dir", jv::obj(vec![("v", arr_copy(dir.get("v")))]));
        jv::del(g, "distance");
        return Ok(());
    }
    need(dir_ok(Some(&dir)), "moveface.file.bad.value", g)?;
    need(fin(f.get("distance"), -1e5, 1e5), "moveface.file.bad.value", g)?;
    let d = match &dir {
        Value::String(_) => dir.clone(),
        o => jv::obj(vec![("edge", edge_copy(o.get("edge").unwrap_or(&Value::Null)))]),
    };
    jv::set(g, "dir", d);
    jv::set(g, "distance", cp(f, "distance"));
    Ok(())
}

// ---------------------------------------------------------------- plain-thread.js

/// `plainProblem(f)`: is anything wrong with the values?
pub fn plain_problem(f: &Value) -> bool {
    let vec = |a: Option<&Value>| jv::as_arr(a).is_some_and(|v| v.len() == 3 && v.iter().all(|x| fin(Some(x), -1e9, 1e9)));
    let side = f.get("side").and_then(Value::as_str);
    let dv = |k: usize| jv::arr(f.get("d")).get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    if !matches!(side, Some("outside" | "inside")) || !vec(f.get("o")) || !vec(f.get("d")) || !(js::hypot3(dv(0), dv(1), dv(2)) > 0.5) {
        return true;
    }
    let n = |k: &str| jv::finite(f.get(k)).unwrap_or(f64::NAN);
    if !(fin(f.get("len"), 1e-6, 1e5)
        && fin(f.get("r"), 1e-6, 1e5)
        && fin(f.get("k"), -1.0, 1.0)
        && fin(f.get("core"), 0.0, 1e5)
        && fin(f.get("reach"), 1e-6, 1e5))
    {
        return true;
    }
    let end = n("r") + n("k") * n("len");
    if !(end > 1e-6) {
        return true;
    }
    if side == Some("outside") { !(n("core") < n("r") && n("reach") > n("r")) } else { !(n("reach") > n("r")) }
}
/// `readPlainthread(f, g)`.
pub fn read_plainthread(f: &Value, g: &mut Value) -> Result<(), String> {
    let or0 = |k: &str| if jv::nullish(f.get(k)) { jv::num(0.0) } else { cp(f, k) };
    let mut h = jv::obj(vec![]);
    for (k, v) in [
        ("side", cp(f, "side")),
        ("o", cp(f, "o")),
        ("d", cp(f, "d")),
        ("len", cp(f, "len")),
        ("r", cp(f, "r")),
        ("k", or0("k")),
        ("core", or0("core")),
        ("reach", cp(f, "reach")),
    ] {
        jv::set(&mut h, k, v.clone());
        if !v.is_null() {
            jv::set(g, k, v);
        }
    }
    need(!plain_problem(&h), "plainthread.file.bad", g)
}

// ---------------------------------------------------------------- qrcode.js, braille.js

pub const QR_TEXT_MAX: usize = 1000;
/// `readQrcode(f, g, c)`.
pub fn read_qrcode(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let k = "qrcode.file.bad";
    need(f.get("text").and_then(Value::as_str).is_some_and(|s| js::len16(s) <= QR_TEXT_MAX), k, g)?;
    let at_ok = jv::as_arr(f.get("at")).is_some_and(|a| a.len() == 2 && a.iter().all(|v| fin(Some(v), -1e9, 1e9)));
    need(at_ok && fin(f.get("angle"), -3600.0, 3600.0), k, g)?;
    need(
        in_list(f.get("ecc"), &["L", "M", "Q", "H"])
            && in_list(f.get("op"), &["add", "cut"])
            && matches!(f.get("quiet"), Some(Value::Bool(_))),
        k,
        g,
    )?;
    let lines_ok = jv::int(f.get("lines")).is_some_and(|n| (1.0..=10.0).contains(&n));
    need(fin(f.get("size"), 0.1, 1e4) && fin(f.get("depth"), 1e-3, 1e3) && fin(f.get("nozzle"), 0.01, 10.0) && lines_ok, k, g)?;
    let plane = plane_with(f, c, g, "qrcode.file.bad_plane")?;
    jv::set(g, "plane", plane);
    jv::set(g, "at", arr_copy(f.get("at")));
    for key in ["angle", "text", "ecc", "size", "depth", "op", "quiet", "nozzle", "lines"] {
        jv::set(g, key, cp(f, key));
    }
    Ok(())
}

pub const BRAILLE_TEXT_MAX: usize = 500;
pub const BRAILLE_LINES_MAX: usize = 20;
pub const BRAILLE_CELLS_MAX: usize = 2000;
pub const BRF_TEXT_MAX: usize = 100_000;
/// `BRAILLE_SIZES` and `BRAILLE_PLATE`: key, min, max (their order is the order of the keys written).
pub const BRAILLE_NUMBERS: [(&str, f64, f64); 7] = [
    ("dotDia", 0.2, 20.0),
    ("dotHeight", 0.05, 10.0),
    ("dotSpacing", 0.3, 30.0),
    ("cellSpacing", 0.5, 100.0),
    ("lineSpacing", 1.0, 200.0),
    ("margin", 0.0, 100.0),
    ("plateHeight", 0.05, 100.0),
];
/// `goodCells(cells)`.
pub fn good_cells(cells: Option<&Value>) -> bool {
    let Some(lines) = jv::as_arr(cells).filter(|l| l.len() <= BRAILLE_LINES_MAX) else { return false };
    let mut total = 0usize;
    lines.iter().all(|line| {
        let Some(line) = line.as_array() else { return false };
        total = total.saturating_add(line.len());
        total <= BRAILLE_CELLS_MAX
            && line.iter().all(|c| {
                let Some(c) = c.as_array().filter(|c| c.len() <= 6) else { return false };
                c.iter().enumerate().all(|(i, d)| {
                    let Some(d) = jv::int(Some(d)).filter(|d| (1.0..=6.0).contains(d)) else { return false };
                    i == 0 || c.get(i.saturating_sub(1)).and_then(Value::as_f64).is_some_and(|p| d > p)
                })
            })
    })
}
/// `readBraille(f, g, c)`.
pub fn read_braille(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let k = "braille.file.bad";
    let brf = jv::is_str(f.get("grade"), "brf");
    let text_ok = f.get("text").and_then(Value::as_str).is_some_and(|s| {
        if brf { js::len16(s) <= BRF_TEXT_MAX } else { js::len16(s) <= BRAILLE_TEXT_MAX && s.split('\n').count() <= BRAILLE_LINES_MAX }
    });
    need(text_ok, k, g)?;
    need(!brf || f.get("page").is_none() || jv::int(f.get("page")).is_some_and(|p| p >= 1.0 && p <= js::f(BRF_TEXT_MAX)), k, g)?;
    let at_ok = jv::as_arr(f.get("at")).is_some_and(|a| a.len() == 2 && a.iter().all(|v| fin(Some(v), -1e9, 1e9)));
    need(at_ok && fin(f.get("angle"), -3600.0, 3600.0) && matches!(f.get("plate"), Some(Value::Bool(_))), k, g)?;
    for (key, lo, hi) in BRAILLE_NUMBERS {
        need(fin(f.get(key), lo, hi), k, g)?;
    }
    let grade_ok = f.get("grade").is_none()
        || jv::is_str(f.get("grade"), "1")
        || brf
        || (jv::is_str(f.get("grade"), "2") && good_cells(f.get("cells")));
    need(grade_ok, k, g)?;
    let plane = plane_with(f, c, g, "braille.file.bad_plane")?;
    jv::set(g, "plane", plane);
    jv::set(g, "at", arr_copy(f.get("at")));
    jv::set(g, "angle", cp(f, "angle"));
    jv::set(g, "text", cp(f, "text"));
    jv::set(g, "plate", cp(f, "plate"));
    for (key, _, _) in BRAILLE_NUMBERS {
        jv::set(g, key, cp(f, key));
    }
    if jv::is_str(f.get("grade"), "2") {
        jv::set(g, "grade", "2".into());
        jv::set(
            g,
            "cells",
            Value::Array(
                jv::arr(f.get("cells"))
                    .iter()
                    .map(|l| Value::Array(jv::arr(Some(l)).iter().map(|c| arr_copy(Some(c))).collect()))
                    .collect(),
            ),
        );
    }
    if brf {
        jv::set(g, "grade", "brf".into());
        if f.get("page").and_then(Value::as_f64).is_some_and(|p| p > 1.0) {
            jv::set(g, "page", cp(f, "page"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- edgeprofile.js

pub const EDGE_MAX: f64 = 1e4;
/// `BIT_KINDS`: kind → the size names it takes.
pub fn bit_sizes(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "roundover" | "bead" => &["r", "s"],
        "cove" => &["r"],
        "ogee" | "romanogee" => &["r1", "r2", "s"],
        "rabbet" => &["w", "d"],
        "chamfer" => &["a", "h"],
        "vgroove" => &["a", "d"],
        _ => return None,
    })
}
pub const OUTWARD_KINDS: [&str; 2] = ["cove", "chamfer"];
/// `bitProblem(bit)`: is anything wrong with a bit?
pub fn bit_problem(bit: &Value) -> bool {
    let kind = bit.get("kind").and_then(Value::as_str).unwrap_or("");
    let Some(names) = bit_sizes(kind) else { return true };
    names.iter().any(|n| {
        let v = match bit.get(*n) {
            None | Some(Value::Null) if *n == "s" && kind != "bead" => Some(jv::num(0.0)),
            None | Some(Value::Null) => None,
            Some(v) => Some(v.clone()),
        };
        let v = v.as_ref();
        let good = if *n == "s" && kind != "bead" {
            fin(v, 0.0, EDGE_MAX)
        } else if *n == "a" {
            fin(v, 1.0, if kind == "vgroove" { 170.0 } else { 85.0 })
        } else {
            fin(v, 1e-3, EDGE_MAX)
        };
        !good
    })
}
fn clean_text(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null | Value::Bool(false)) => String::new(),
        Some(Value::Number(x)) if x.as_f64() == Some(0.0) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(x) => js::string_of(Some(x)),
    };
    let s: String = s.chars().filter(|c| !matches!(*c, '\u{0}'..='\u{1f}' | '\u{7f}')).collect();
    js::slice16(&s, n)
}
/// `cleanBit(b)`: a bit record with only its own fields.
pub fn clean_bit(b: &Value) -> Value {
    let mut out = jv::obj(vec![("kind", cp(b, "kind")), ("name", clean_text(b.get("name"), 80).into())]);
    for n in bit_sizes(jv::s(b, "kind")).unwrap_or(&[]) {
        let v = if *n == "s" && jv::nullish(b.get("s")) { jv::num(0.0) } else { cp(b, n) };
        if !v.is_null() {
            jv::set(&mut out, n, v);
        }
    }
    if let Some(id) = b.get("id").and_then(Value::as_str)
        && (1..=40).contains(&id.len())
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        jv::set(&mut out, "id", id.into());
    }
    out
}
/// The first of `starterBits()`: what a new Edge profile starts with.
pub fn starter_bit() -> Value {
    clean_bit(&jv::obj(vec![
        ("id", "std-ro6".into()),
        ("kind", "roundover".into()),
        ("name", "".into()),
        ("r", jv::num(6.0)),
        ("s", jv::num(0.0)),
        ("shank", jv::num(8.0)),
    ]))
}
/// `readEdgeprofile(f, g, c)`.
pub fn read_edgeprofile(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    need(jv::as_arr(f.get("edges")).is_some_and(|a| a.len() <= 500), "model.file.bad.its_edge_list", g)?;
    let mut edges = Vec::new();
    for e in jv::arr(f.get("edges")) {
        let ok =
            jv::truthy(Some(e)) && jv::as_arr(e.get("faces")).is_some_and(|fs| fs.len() == 2 && fs.iter().all(|n| known_name(c, Some(n))));
        need(ok, "model.file.bad.an_edge_reference", g)?;
        need(e.get("at").is_none() || rd::vec3_abs(e.get("at")), "model.file.bad.an_edge_position", g)?;
        edges.push(edge_copy(e));
    }
    jv::set(g, "edges", Value::Array(edges));
    let bit = f.get("bit");
    need(bit.is_some_and(|b| jv::is_obj_like(Some(b)) && !bit_problem(b)), "edgeprofile.file.bad.bit", g)?;
    let bit = bit.cloned().unwrap_or(Value::Null);
    let outward_ok = f.get("outward").is_none() || (jv::is_true(f.get("outward")) && in_list(bit.get("kind"), &OUTWARD_KINDS));
    need(outward_ok, "edgeprofile.file.bad.outward", g)?;
    let depth = if jv::nullish(f.get("depth")) { jv::num(0.0) } else { cp(f, "depth") };
    need(fin(Some(&depth), 0.0, EDGE_MAX), "model.file.bad.the_depth", g)?;
    jv::set(g, "bit", clean_bit(&bit));
    jv::set(g, "depth", depth);
    jv::set(g, "flip", jv::is_true(f.get("flip")).into());
    jv::del(g, "outward");
    if jv::is_true(f.get("outward")) {
        jv::set(g, "outward", true.into());
    }
    Ok(())
}

// ---------------------------------------------------------------- shape.js

pub const SHAPE_KINDS: [&str; 10] = ["box", "cylinder", "cone", "sphere", "torus", "tube", "pyramid", "wedge", "ellipsoid", "dome"];
const SHAPE_OPS: [&str; 4] = ["add", "cut", "intersect", "new"];
const TUBE_OUTERS_L: [&str; 7] = ["round", "square", "hex", "oct", "poly", "ellipse", "slot"];
const TUBE_INNERS_L: [&str; 7] = ["same", "round", "square", "hex", "oct", "poly", "none"];
const TUBE_OVALS_L: [&str; 2] = ["ellipse", "slot"];
const FLARE_NUMBERS: [&str; 4] = ["footFlare", "topFlare", "footFlareHeight", "topFlareHeight"];
const FLARE_WORDS: [&str; 2] = ["footFlareKind", "topFlareKind"];
const OPEN_SIDES: [&str; 3] = ["openX", "openY", "openZ"];
/// `SHAPE_FIELDS[kind]`.
pub fn shape_fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "box" => &["length", "width", "height"],
        "cylinder" => &["diameter", "height"],
        "cone" => &["diameter", "diameter2", "height"],
        "sphere" => &["diameter"],
        "torus" => &["diameter", "diameter2"],
        "tube" => &["diameter", "wall", "height"],
        "pyramid" => &["sides", "diameter", "length", "width", "height", "top"],
        "wedge" => &["length", "width", "height", "topLength", "topWidth"],
        "ellipsoid" => &["diameter", "diameter2", "height"],
        "dome" => &["diameter", "height"],
        _ => &[],
    }
}
/// `SHAPE_OPTION_NUMBERS[kind]`.
fn shape_options(kind: &str) -> &'static [&'static str] {
    match kind {
        "box" => &["bar", "radius"],
        "cylinder" | "cone" => &["sweep", "start"],
        "tube" => &["sweep", "start", "length", "width", "across", "bore", "corner", "sides", "boreSides"],
        "torus" => &["sweep", "start", "tubeSweep", "tubeStart", "wall"],
        _ => &[],
    }
}
/// `shapeProblem(f)` for a box, cylinder, cone, sphere or torus without options (the only kinds `readShape` asks it about).
fn shape_problem_plain(g: &Value) -> bool {
    let pos = |k: &str| jv::finite(g.get(k)).is_some_and(|x| x > 0.0);
    let ok = |k: &str| jv::finite(g.get(k)).is_some_and(|x| x >= 0.0);
    let n = |k: &str| jv::finite(g.get(k)).unwrap_or(f64::NAN);
    match jv::s(g, "kind") {
        "box" => !(pos("length") && pos("width") && pos("height")),
        "cylinder" => !(pos("diameter") && pos("height")),
        "cone" => !(ok("diameter") && ok("diameter2") && pos("height")) || !(n("diameter") > 0.0 || n("diameter2") > 0.0),
        "sphere" => !pos("diameter"),
        "torus" => !(pos("diameter") && pos("diameter2")) || !(n("diameter2") < n("diameter")),
        _ => false,
    }
}
/// `readShape(f, g, c)`.
pub fn read_shape(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let kind = f.get("kind").and_then(Value::as_str).unwrap_or("");
    need(SHAPE_KINDS.contains(&kind), "shape.file.bad.kind", g)?;
    need(in_list(f.get("op"), &SHAPE_OPS), "model.file.bad.the_operation", g)?;
    need(jv::as_arr(f.get("at")).is_some_and(|a| a.len() == 2 && a.iter().all(|v| fin(Some(v), -1e9, 1e9))), "shape.file.bad.at", g)?;
    need(f.get("angle").is_none() || fin(f.get("angle"), -3600.0, 3600.0), "shape.file.bad.angle", g)?;
    let plane = plane_with(f, c, g, "shape.file.bad.plane")?;
    let size_key = "shape.file.bad.size";
    let later = matches!(kind, "tube" | "pyramid" | "wedge" | "ellipsoid" | "dome");
    if kind == "dome" {
        need(f.get("form").is_none() || in_list(f.get("form"), &["sphere", "ellipsoid"]), size_key, g)?;
    }
    if kind == "pyramid" {
        need(in_list(f.get("base"), &["polygon", "rect"]), size_key, g)?;
    }
    let mut sizes: Vec<(&str, Value)> = Vec::new();
    for k in shape_fields(kind) {
        let lo = if matches!(*k, "diameter" | "diameter2" | "top" | "topLength" | "topWidth") { 0.0 } else { 1e-6 };
        need(fin(f.get(k), lo, 1e7), size_key, g)?;
        sizes.push((k, cp(f, k)));
    }
    let mut opts: Vec<(&str, Value)> = Vec::new();
    for k in shape_options(kind) {
        let Some(v) = f.get(k) else { continue };
        if kind == "tube" && (*k == "sides" || *k == "boreSides") {
            need(jv::int(Some(v)).is_some_and(|n| (3.0..=64.0).contains(&n)), "shape.file.bad.sides", g)?;
            opts.push((k, v.clone()));
            continue;
        }
        let lo = match *k {
            "wall" | "radius" | "corner" => 0.0,
            "sweep" | "tubeSweep" | "across" | "bore" | "length" | "width" => 1e-6,
            _ => -3600.0,
        };
        let hi = match *k {
            "sweep" | "tubeSweep" => 360.0,
            "start" | "tubeStart" => 3600.0,
            _ => 1e7,
        };
        need(fin(Some(v), lo, hi), size_key, g)?;
        opts.push((k, v.clone()));
    }
    if kind == "tube" {
        for (k, list) in [("outer", &TUBE_OUTERS_L), ("inner", &TUBE_INNERS_L)] {
            let Some(v) = f.get(k) else { continue };
            need(in_list(Some(v), list), size_key, g)?;
            opts.push((k, v.clone()));
        }
        if let Some(v) = f.get("roundEnds") {
            need(v.is_boolean(), size_key, g)?;
            opts.push(("roundEnds", v.clone()));
        }
    }
    if matches!(kind, "box" | "cylinder" | "tube") {
        for k in FLARE_NUMBERS {
            let Some(v) = f.get(k) else { continue };
            need(fin(Some(v), if k.ends_with("Height") { 1e-6 } else { 0.0 }, 1e5), size_key, g)?;
            opts.push((k, v.clone()));
        }
        for k in FLARE_WORDS {
            let Some(v) = f.get(k) else { continue };
            need(in_list(Some(v), &["round", "chamfer"]), size_key, g)?;
            opts.push((k, v.clone()));
        }
    }
    if kind == "box" {
        for k in ["frame", OPEN_SIDES[0], OPEN_SIDES[1], OPEN_SIDES[2]] {
            let Some(v) = f.get(k) else { continue };
            need(v.is_boolean(), size_key, g)?;
            opts.push((k, v.clone()));
        }
    }
    let angle = if jv::nullish(f.get("angle")) { jv::num(0.0) } else { cp(f, "angle") };
    jv::set(g, "kind", kind.into());
    jv::set(g, "plane", plane);
    jv::set(g, "at", arr_copy(f.get("at")));
    jv::set(g, "angle", angle);
    jv::set(g, "op", cp(f, "op"));
    jv::set(g, "reverse", jv::is_true(f.get("reverse")).into());
    if kind == "box" {
        jv::set(g, "centred", (!matches!(f.get("centred"), Some(Value::Bool(false)))).into());
    }
    if kind == "pyramid" {
        jv::set(g, "base", cp(f, "base"));
    }
    if kind == "dome" {
        jv::set(g, "form", if jv::is_str(f.get("form"), "ellipsoid") { "ellipsoid" } else { "sphere" }.into());
    }
    for (k, v) in sizes.iter().chain(opts.iter()) {
        jv::set(g, k, v.clone());
    }
    if kind == "tube" {
        let o = |k: &str| opts.iter().find(|(x, _)| *x == k).map(|(_, v)| v);
        let outer_ok = match o("outer").and_then(Value::as_str) {
            None | Some("round") => true,
            Some(x) if TUBE_OVALS_L.contains(&x) => o("length").is_some() && o("width").is_some(),
            Some(_) => o("across").is_some(),
        };
        need(outer_ok, size_key, g)?;
        let inner_ok = match o("inner").and_then(Value::as_str) {
            None | Some("same" | "none") => true,
            Some(_) => o("bore").is_some(),
        };
        need(inner_ok, size_key, g)?;
    }
    if !later && opts.is_empty() {
        need(!shape_problem_plain(g), size_key, g)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- pattern-skip.js, pattern-moved.js, pattern-values.js; point pattern

pub const SKIP_MAX: f64 = 1000.0;
/// `cleanSkip(list)`: whole numbers 1 .. 1000, no repeats, in order.
pub fn clean_skip(list: Option<&Value>) -> Vec<f64> {
    let mut v: Vec<f64> = jv::arr(list)
        .iter()
        .filter_map(|x| match x {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => {
                let n = js::str_num(s);
                (!n.is_nan()).then_some(n)
            }
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Null => Some(0.0),
            _ => None,
        })
        .filter(|n| js::is_integer(*n) && *n >= 1.0 && *n <= SKIP_MAX)
        .collect();
    v.sort_by(|a, b| a.total_cmp(b));
    v.dedup();
    v
}
/// part.js `readSkip(f, g)`.
pub fn read_skip(f: &Value, g: &mut Value) -> Result<(), String> {
    let Some(s) = f.get("skip") else { return Ok(()) };
    let ok = s.as_array().is_some_and(|a| a.len() <= 1000 && a.iter().all(|n| jv::int(Some(n)).is_some_and(|n| n >= 1.0 && n <= SKIP_MAX)));
    need(ok, "skip.err.file", g)?;
    let l = clean_skip(Some(s));
    if !l.is_empty() {
        jv::set(g, "skip", Value::Array(l.into_iter().map(jv::num).collect()));
    }
    Ok(())
}
const MOVE_MAX: f64 = 1e6;
const NUMBER_MAX: f64 = 100_000.0;
fn good_offset(v: Option<&Value>) -> bool {
    jv::as_arr(v).is_some_and(|a| a.len() == 3 && a.iter().all(|x| jv::finite(Some(x)).is_some_and(|y| y.abs() <= MOVE_MAX)))
}
fn good_number(n: f64) -> bool {
    js::is_integer(n) && n >= 1.0 && n <= NUMBER_MAX
}
/// The numbers an object's keys read as, in order (`Object.keys(raw).map(Number).filter(ok).sort()`).
fn numbered(raw: &Map<String, Value>, ok: &dyn Fn(f64) -> bool) -> Vec<f64> {
    let mut ns: Vec<f64> = raw.keys().map(|k| js::str_num(k)).filter(|n| ok(*n)).collect();
    ns.sort_by(|a, b| a.total_cmp(b));
    ns
}
/// `cleanMoved(raw)`.
pub fn clean_moved(raw: &Value) -> Option<Value> {
    let raw = raw.as_object()?;
    let mut out = Map::new();
    for n in numbered(raw, &good_number) {
        let key = js::num_str(n);
        let v = raw.get(&key);
        if good_offset(v) && jv::arr(v).iter().any(|x| x.as_f64().is_some_and(|y| y != 0.0)) {
            out.insert(key, arr_copy(v));
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}
/// `readMoved(f, g)`.
pub fn read_moved(f: &Value, g: &mut Value) -> Result<(), String> {
    let Some(m) = f.get("moved") else { return Ok(()) };
    let ok = m.as_object().is_some_and(|o| o.iter().all(|(k, v)| good_number(js::str_num(k)) && good_offset(Some(v))));
    need(ok, "patternmove.err.file", g)?;
    if let Some(c) = clean_moved(m) {
        jv::set(g, "moved", c);
    }
    Ok(())
}
fn values_key(k: &str) -> bool {
    let Some((a, b)) = k.split_once('.') else { return false };
    let first = !a.is_empty() && a.len() <= 40 && a.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'));
    let mut bs = b.bytes();
    let second = bs.next().is_some_and(|c| c.is_ascii_alphabetic()) && b.len() <= 31 && bs.all(|c| c.is_ascii_alphanumeric());
    first && second
}
/// `cleanValues(raw)`: the sizes per copy as the file keeps them, or `None`.
pub fn clean_values(raw: Option<&Value>) -> Option<Value> {
    let raw = raw?.as_object()?;
    let mut out = Map::new();
    for n in numbered(raw, &good_number) {
        let key = js::num_str(n);
        let Some(row) = raw.get(&key).and_then(Value::as_object) else { continue };
        let mut kept = Map::new();
        for (k, v) in row {
            let s = match v {
                Value::String(s) => js::trim(s).to_string(),
                _ => match jv::finite(Some(v)) {
                    Some(x) => expr::format_number(x),
                    None => String::new(),
                },
            };
            if values_key(k) && !s.is_empty() && js::len16(&s) <= 200 {
                kept.insert(k.clone(), Value::String(s));
            }
        }
        if !kept.is_empty() {
            out.insert(key, Value::Object(kept));
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}
/// `readPointPattern`: the `pointpattern` arm of `readPart`.
pub fn read_pointpattern(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let seeds_ok = jv::as_arr(f.get("seeds")).is_some_and(|a| a.iter().all(|s| s.as_str().is_some_and(|s| c.ids.contains(s))));
    need(seeds_ok, "model.file.bad.the_features_to_pattern", g)?;
    let sk_ok = jv::nullish(f.get("sketch")) || f.get("sketch").and_then(Value::as_str).is_some_and(|s| c.ids.contains(s));
    need(sk_ok, "model.file.bad.its_sketch", g)?;
    jv::set(g, "seeds", arr_copy(f.get("seeds")));
    jv::set(g, "sketch", cp(f, "sketch"));
    jv::set(g, "centers", jv::is_true(f.get("centers")).into());
    read_skip(f, g)?;
    read_moved(f, g)?;
    if let Some(v) = clean_values(f.get("values")) {
        jv::set(g, "values", v);
    }
    Ok(())
}

// ---------------------------------------------------------------- addon-features.js, script-feature.js

fn addon_id(s: &str) -> bool {
    let b = s.as_bytes();
    (2..=64).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-'))
}
fn addon_kind(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=41).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}
fn addon_key(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=31).contains(&b.len())
        && b[0].is_ascii_alphabetic()
        && b[1..].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
        && !matches!(s, "constructor" | "prototype")
}
fn version_ok(s: &str) -> bool {
    (1..=60).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'+' | b'-'))
}
fn stamp_ok(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'.')
}
/// `words(v, n)`: text with control characters and angle brackets turned to spaces, trimmed, cut to `n`.
fn words(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::string_of(Some(x)),
    };
    let s: String = s.chars().map(|c| if matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}' | '<' | '>') { ' ' } else { c }).collect();
    js::slice16(js::trim(&s), n)
}
/// `cleanStored(raw)`: stored inputs from a file, or `None`.
pub fn clean_stored(raw: Option<&Value>) -> Option<Value> {
    let o = raw?.as_object()?;
    if o.len() > 60 {
        return None;
    }
    let mut out = Map::new();
    for (k, v) in o {
        if !addon_key(k) {
            return None;
        }
        let good_ref = |r: &Value| !crate::topo_refs::clean_ref(crate::topo_refs::kind_of_ref(r), Some(r)).is_null();
        let good = match v {
            Value::Array(a) => a.len() <= 20 && a.iter().all(good_ref),
            Value::Number(_) => jv::finite(Some(v)).is_some_and(|x| x.abs() <= 1e12),
            Value::Bool(_) => true,
            Value::String(s) => js::len16(s) <= 2000,
            _ => false,
        };
        if !good {
            return None;
        }
        let kept = match v {
            Value::Array(a) => {
                Value::Array(a.iter().map(|r| crate::topo_refs::clean_ref(crate::topo_refs::kind_of_ref(r), Some(r))).collect())
            }
            x => x.clone(),
        };
        out.insert(k.clone(), kept);
    }
    Some(Value::Object(out))
}
fn lim(v: Option<&Value>) -> Option<f64> {
    jv::finite(v).filter(|x| x.abs() <= 1e6)
}
fn vecn(v: Option<&Value>, n: usize) -> Option<Vec<f64>> {
    let a = jv::as_arr(v).filter(|a| a.len() == n)?;
    a.iter().map(|x| lim(Some(x))).collect()
}
fn clean_solid(s: &Value, points: &mut usize, tris: &mut usize) -> Option<Value> {
    s.as_object()?;
    match s.get("type").and_then(Value::as_str) {
        Some("box") => {
            let (a, b) = (vecn(s.get("min"), 3)?, vecn(s.get("max"), 3)?);
            for i in 0..3 {
                if !(b.get(i)? - a.get(i)? > 1e-6) {
                    return None;
                }
            }
            Some(jv::obj(vec![("type", "box".into()), ("min", jv::nums(&a)), ("max", jv::nums(&b))]))
        }
        Some("cylinder") => {
            let axis = if s.get("axis").is_none() { vec![0.0, 0.0, 1.0] } else { vecn(s.get("axis"), 3)? };
            if !(js::hypot3(*axis.first()?, *axis.get(1)?, *axis.get(2)?) > 1e-6) {
                return None;
            }
            let at = vecn(s.get("at"), 3)?;
            let size = |k: &str| lim(s.get(k)).filter(|v| *v > 1e-6);
            Some(jv::obj(vec![
                ("type", "cylinder".into()),
                ("at", jv::nums(&at)),
                ("axis", jv::nums(&axis)),
                ("r", jv::num(size("r")?)),
                ("h", jv::num(size("h")?)),
            ]))
        }
        Some("prism") => {
            let loops = jv::as_arr(s.get("loops")).filter(|l| !l.is_empty())?;
            let mut out = Vec::new();
            for l in loops {
                let l = l.as_array().filter(|l| l.len() >= 3)?;
                *points = points.saturating_add(l.len());
                if *points > 20_000 {
                    return None;
                }
                let mut pts = Vec::new();
                for p in l {
                    pts.push(jv::nums(&vecn(Some(p), 2)?));
                }
                out.push(Value::Array(pts));
            }
            let (from, to) = (lim(s.get("from"))?, lim(s.get("to"))?);
            if !((to - from).abs() > 1e-6) {
                return None;
            }
            Some(jv::obj(vec![
                ("type", "prism".into()),
                ("loops", Value::Array(out)),
                ("from", jv::num(js::min(from, to))),
                ("to", jv::num(js::max(from, to))),
            ]))
        }
        Some("mesh") => {
            let (p, i) = (jv::as_arr(s.get("positions"))?, jv::as_arr(s.get("indices"))?);
            if p.len() < 12 || p.len() % 3 != 0 || i.len() < 12 || i.len() % 3 != 0 {
                return None;
            }
            *tris = tris.saturating_add(i.len() / 3);
            if *tris > 60_000 || p.len() > 180_000 {
                return None;
            }
            let pos: Option<Vec<f64>> = p.iter().map(|x| lim(Some(x))).collect();
            let pos = pos?;
            let nv = js::f(p.len() / 3);
            let idx: Vec<Value> =
                i.iter().map(|x| jv::int(Some(x)).filter(|v| *v >= 0.0 && *v < nv).map(jv::num)).collect::<Option<Vec<_>>>()?;
            Some(jv::obj(vec![("type", "mesh".into()), ("positions", jv::nums(&pos)), ("indices", Value::Array(idx))]))
        }
        _ => None,
    }
}
/// `cleanOut(raw)`: what a build returned (or a file holds) as the clean `{ tools }`, or `None`.
pub fn clean_out(raw: &Value) -> Option<Value> {
    let tools = jv::as_arr(raw.get("tools")).filter(|t| raw.is_object() && (1..=500).contains(&t.len()))?;
    let (mut points, mut tris) = (0usize, 0usize);
    let mut out = Vec::new();
    for tl in tools {
        tl.as_object()?;
        if !in_list(tl.get("op"), &["add", "cut", "intersect"]) {
            return None;
        }
        let solid = clean_solid(tl.get("solid").unwrap_or(&Value::Null), &mut points, &mut tris)?;
        out.push(jv::obj(vec![("op", cp(tl, "op")), ("solid", solid)]));
    }
    let o = jv::obj(vec![("tools", Value::Array(out))]);
    if js::len16(&jv::stringify(&o)) > 4_000_000 {
        return None;
    }
    Some(o)
}
/// `readAddonFeature(f, g, ids, types, need)` and `readScriptFeature(f, g, need)`.
pub fn read_addonfeature(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let k = "addonfeat.file.bad_type";
    let ok = f.get("addon").and_then(Value::as_str).is_some_and(addon_id)
        && f.get("kind").and_then(Value::as_str).is_some_and(addon_kind)
        && jv::int(f.get("v")).is_some_and(|v| (1.0..=9999.0).contains(&v));
    need(ok, k, g)?;
    let inputs = clean_stored(f.get("inputs"));
    need(inputs.is_some(), "addonfeat.file.bad_inputs", g)?;
    let label = words(f.get("label"), 60);
    let addon_name = words(f.get("addonName"), 60);
    let by = f.get("by").and_then(Value::as_str).filter(|b| version_ok(b)).unwrap_or("0");
    for (key, v) in [
        ("addon", cp(f, "addon")),
        ("kind", cp(f, "kind")),
        ("v", cp(f, "v")),
        ("label", if label.is_empty() { cp(f, "kind") } else { label.into() }),
        ("addonName", if addon_name.is_empty() { cp(f, "addon") } else { addon_name.into() }),
        ("by", by.into()),
        ("inputs", inputs.unwrap_or(Value::Null)),
    ] {
        jv::set(g, key, v);
    }
    if !jv::nullish(f.get("sketch")) {
        let sk = f.get("sketch").and_then(Value::as_str);
        need(
            sk.is_some_and(|s| c.ids.contains(s) && c.types.get(s).map(String::as_str) == Some("sketch")),
            "addonfeat.file.bad_sketch",
            g,
        )?;
        jv::set(g, "sketch", cp(f, "sketch"));
    }
    for key in ["stamp", "refs"] {
        if let Some(s) = f.get(key).and_then(Value::as_str).filter(|s| stamp_ok(s)) {
            jv::set(g, key, s.into());
        }
    }
    if let Some(o) = f.get("out") {
        let out = clean_out(o);
        need(out.is_some(), "addonfeat.file.bad_shape", g)?;
        jv::set(g, "out", out.unwrap_or(Value::Null));
    }
    if let Some(s) = f.get("fail").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        jv::set(g, "fail", words(Some(&Value::String(s.to_string())), 300).into());
    }
    // script-feature.js: a script step is the same form with its text
    if jv::is_str(g.get("addon"), "cadcraft.script") && jv::is_str(g.get("kind"), "script") {
        let s = f.get("script").filter(|s| jv::truthy(Some(s)) && s.is_object());
        let ok = s.is_some_and(|s| {
            in_list(s.get("lang"), &["craft", "lua", "python", "ts"])
                && s.get("text").and_then(Value::as_str).is_some_and(|t| js::len16(t) <= 200_000)
                && in_list(s.get("op"), &["add", "cut", "new"])
        });
        need(ok, k, g)?;
        if let Some(s) = s {
            jv::set(g, "script", jv::obj(vec![("lang", cp(s, "lang")), ("text", cp(s, "text")), ("op", cp(s, "op"))]));
        }
        if let Some(fl) = f.get("fail").filter(|x| jv::truthy(Some(x)) && jv::is_obj_like(Some(x))) {
            let st = |k: &str, n: usize| {
                let v = fl.get(k);
                if jv::truthy(v) { js::slice16(&js::string_of(v), n) } else { String::new() }
            };
            let line = jv::int(fl.get("line")).unwrap_or(0.0);
            jv::set(
                g,
                "fail",
                jv::obj(vec![("code", st("code", 20).into()), ("line", jv::num(line)), ("message", st("message", 300).into())]),
            );
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- what the steps depend on

/// `shapeDeps(f, nameFeatures)`: the face a shape stands on.
pub fn shape_deps(f: &Value) -> Vec<String> {
    if !jv::is_str(f.get("type"), "shape") {
        return Vec::new();
    }
    face_plane_deps_of(f)
}
/// `brailleDeps` and `qrcodeDeps`: the face the step stands on.
pub fn face_plane_deps(f: &Value, ty: &str) -> Vec<String> {
    if !jv::is_str(f.get("type"), ty) {
        return Vec::new();
    }
    face_plane_deps_of(f)
}
fn face_plane_deps_of(f: &Value) -> Vec<String> {
    let Some(p) = f.get("plane").filter(|p| jv::truthy(Some(p)) && jv::is_str(p.get("kind"), "face")) else { return Vec::new() };
    let mut d = vec![js::string_of(p.get("feature"))];
    if jv::truthy(p.get("name")) {
        for x in re::name_features(&js::str_of(p.get("name"))) {
            if !d.contains(&x) {
                d.push(x);
            }
        }
    }
    d
}
/// `splitfaceDeps(f, nameFeatures)`: the features the cutter needs.
pub fn splitface_deps(f: &Value) -> Vec<String> {
    if !jv::is_str(f.get("type"), "splitface") {
        return Vec::new();
    }
    let tool = f.get("tool");
    match tool.and_then(|t| t.get("kind")).and_then(Value::as_str) {
        Some("ref") => vec![js::string_of(tool.and_then(|t| t.get("feature")))],
        Some("face") => re::name_features(&js::str_of(tool.and_then(|t| t.get("face")).and_then(|r| r.get("name")))),
        _ => Vec::new(),
    }
}
/// `outlinesDeps(f)`: the sketches of an Outlines step.
pub fn outlines_deps(f: &Value) -> Vec<String> {
    if !jv::is_str(f.get("type"), "outlines") {
        return Vec::new();
    }
    jv::arr(f.get("sketches")).iter().filter_map(|s| s.as_str().map(str::to_string)).collect()
}
