//! design-features.js (0.17.0) — the data side of the Design workspace's modeling features: what is not in [`crate::readers`]
//! under the JS's name. The "uses…" tests a file writer asks, `faceAngle` / `filletRadiusForWidth`, `holeForm` / `holeMinor` /
//! `straightCallout`, and the readers of the extra fields of a feature (`readThin`, `readRevolveEnd`, `readThrough`,
//! `readHoleScrew`). `makeReaders` is [`crate::readers`] (`edge_ref`, `face_ref`, `point_ref`, `path_item`, `list`).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::readers::{Ctx, point_ref, read_plane};
use crate::screw_sizes as S;
use crate::threads;
use crate::threads_inch;
use serde_json::Value;

/// Faces flatter than this to each other (180° = one plane) take no width.
pub const FILLET_WIDTH_MAX_ANGLE: f64 = 170.0 * std::f64::consts::PI / 180.0;
pub const THIN_SIDES: [&str; 3] = ["in", "out", "mid"];

fn features(part: &Value) -> &[Value] {
    jv::arr(part.get("features"))
}
fn ty_is(f: &Value, ty: &str) -> bool {
    jv::is_str(f.get("type"), ty)
}
fn num(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}
fn err(key: &str, name: &str) -> String {
    t(key, &[("name", F::from(name))])
}
fn wrap<T>(r: Result<T, String>, key: &str, name: &str) -> Result<T, String> {
    r.map_err(|e| t(key, &[("name", F::from(name)), ("problem", F::S(js::drop_final_dot(&e)))]))
}

/// `usesThin(part)`.
pub fn uses_thin(part: &Value) -> bool {
    features(part).iter().any(|f| jv::truthy(f.get("thin")))
}
/// `usesScrewKinds(part)`: a hole of a nut pocket, insert, self-tap or rivet nut kind.
pub fn uses_screw_kinds(part: &Value) -> bool {
    features(part).iter().any(|f| ty_is(f, "hole") && f.get("kind").and_then(Value::as_str).is_some_and(|k| S::NEW_KINDS.contains(&k)))
}
/// `usesCornerCut(part)` (MW.1623).
pub fn uses_corner_cut(part: &Value) -> bool {
    features(part).iter().any(|f| ty_is(f, "chamfer") && f.get("cornerCut").is_some() && !jv::is_str(f.get("mode"), "corner"))
}
/// `usesCornerChamfer(part)` (MW.769).
pub fn uses_corner_chamfer(part: &Value) -> bool {
    features(part).iter().any(|f| ty_is(f, "chamfer") && jv::is_str(f.get("mode"), "corner"))
}
/// `usesFullRound(part)` (MW.891).
pub fn uses_full_round(part: &Value) -> bool {
    features(part).iter().any(|f| ty_is(f, "fillet") && f.get("full").is_some_and(Value::is_array))
}
/// `usesFilletWidth(part)`.
pub fn uses_fillet_width(part: &Value) -> bool {
    features(part).iter().any(|f| ty_is(f, "fillet") && jv::is_str(f.get("by"), "width"))
}
/// `usesExtrudeDir(part)` (0.14 MW.549).
pub fn uses_extrude_dir(part: &Value) -> bool {
    features(part).iter().any(|f| ty_is(f, "extrude") && jv::truthy(f.get("dir")))
}
/// `usesTaperEdges(part)`: a taper on picked edges only.
pub fn uses_taper_edges(part: &Value) -> bool {
    // `!!f.taperEdges?.length`: an array's or a string's length
    features(part).iter().any(|f| {
        ty_is(f, "extrude")
            && match f.get("taperEdges") {
                Some(Value::Array(a)) => !a.is_empty(),
                Some(Value::String(s)) => !s.is_empty(),
                _ => false,
            }
    })
}
/// `usesExtrudeDirTaken(part)` (0.16 MW.1191): a direction normal to a face or through two points.
pub fn uses_extrude_dir_taken(part: &Value) -> bool {
    features(part).iter().any(|f| {
        ty_is(f, "extrude") && f.get("dir").is_some_and(|d| jv::is_str(d.get("kind"), "normal") || jv::is_str(d.get("kind"), "points"))
    })
}
/// `usesSweepCurve(part)` (0.16 MW.943): a sweep whose path has a curve item.
pub fn uses_sweep_curve(part: &Value) -> bool {
    features(part)
        .iter()
        .any(|f| ty_is(f, "sweep") && jv::arr(f.get("path")).iter().any(|it| it.get("curve").is_some_and(Value::is_string)))
}
/// `usesSweepHelix(part)` (0.14 MW.536).
pub fn uses_sweep_helix(part: &Value) -> bool {
    features(part).iter().any(|f| ty_is(f, "sweep") && jv::truthy(f.get("helix")))
}
/// `usesTwist(part)` (0.14 MW.226): a twist on an extrude or a sweep.
pub fn uses_twist(part: &Value) -> bool {
    features(part).iter().any(|f| (ty_is(f, "extrude") || ty_is(f, "sweep")) && jv::truthy(f.get("twist")))
}
/// `usesPipe(part)` (0.14 MW.243).
pub fn uses_pipe(part: &Value) -> bool {
    features(part).iter().any(|f| ty_is(f, "pipe"))
}

/// `faceAngle(n1, n2)`: the angle between two flat faces on the side the round sits, from their unit outward normals.
pub fn face_angle(n1: [f64; 3], n2: [f64; 3]) -> f64 {
    std::f64::consts::PI
        - js::atan2(
            js::hypot3(n1[1] * n2[2] - n1[2] * n2[1], n1[2] * n2[0] - n1[0] * n2[2], n1[0] * n2[1] - n1[1] * n2[0]),
            n1[0] * n2[0] + n1[1] * n2[1] + n1[2] * n2[2],
        )
}
/// `filletRadiusForWidth(w, alpha, n)`: the radius of the round whose straight-across width is `w` between faces at angle `alpha`
/// (rad): w / (2 cos(α/2)). The faces nearly in one plane are refused in words; `n` is the edge's place in the fillet's list.
pub fn fillet_radius_for_width(w: f64, alpha: f64, n: f64) -> Result<f64, String> {
    if !(alpha <= FILLET_WIDTH_MAX_ANGLE + 1e-9) {
        return Err(t("model.fillet.width_flat", &[("n", F::S(js::num_str(n)))]));
    }
    Ok(w / (2.0 * js::cos(alpha / 2.0)))
}

/// `holeForm(size)`: its family ('iso', 'unc', 'unf', 'bsw', 'acme', …).
pub fn hole_form(size: &str) -> &'static str {
    threads_inch::inch_form_of(size).unwrap_or("iso")
}
/// `holeMinor(size)`: its minor diameter (mm), as the thread solid has it. None where the JS would throw (a size in no table).
pub fn hole_minor(size: &str) -> Option<f64> {
    if let Some(form) = threads_inch::inch_form_of(size) {
        return threads_inch::thread_dims_inch(form, size, Some(false)).map(|g| g.d1);
    }
    let r = crate::readers::iso_coarse(size)?;
    Some(r[0] - 1.082532 * r[1])
}
/// `straightCallout(f, depth)`: the callout of a straight tapped hole: "M8×1.25 - 6H, thread 12 deep" (or "through").
pub fn straight_callout(f: &Value, depth: Option<f64>) -> Result<String, String> {
    let size = jv::s(f, "size");
    let truthy_num = |v: f64| v != 0.0 && !v.is_nan();
    let thread_depth = jv::as_num(f.get("threadDepth")).filter(|x| truthy_num(*x));
    if let Some(inch) = threads_inch::inch_form_of(size) {
        let length = thread_depth.or(depth.filter(|x| truthy_num(*x))).unwrap_or_else(|| jv::n(f, "depth"));
        let through = jv::truthy(f.get("through")) && thread_depth.is_none();
        return threads::thread_callout(inch, size, false, length, through, false);
    }
    Ok(crate::readers::hole_callout(f, depth))
}

/// `readThrough(s)` (MW.1775): a loft section the loft crosses square; written only when ticked → the fields to add.
pub fn read_through(s: &Value) -> Result<Vec<(&'static str, Value)>, String> {
    let through = s.get("through");
    if through.is_none() || matches!(through, Some(Value::Bool(false))) {
        return Ok(Vec::new());
    }
    let strength = if jv::nullish(s.get("throughStrength")) { 1.0 } else { jv::as_num(s.get("throughStrength")).unwrap_or(f64::NAN) };
    if !jv::is_true(through) || !strength.is_finite() || strength < 0.1 || strength > 3.0 {
        return Err(t("model.design_features.ref.a_section_is_bad", &[]));
    }
    let mut out = vec![("through", Value::Bool(true))];
    if strength != 1.0 {
        out.push(("throughStrength", jv::num(strength)));
    }
    Ok(out)
}

/// `readThin(f, g)` (0.14 MW.168): Thin wall on an extrude or revolve: { t: mm > 0, side: 'in' | 'out' | 'mid' }, written only when used.
pub fn read_thin(f: &Value, g: &mut Value) -> Result<(), String> {
    if jv::nullish(f.get("thin")) {
        return Ok(());
    }
    let w = f.get("thin").unwrap_or(&Value::Null);
    let ok = jv::is_obj_like(Some(w))
        && num(w.get("t"), 1e-6, 1e6)
        && w.get("side").and_then(Value::as_str).is_some_and(|s| THIN_SIDES.contains(&s));
    if !ok {
        return Err(err("model.file.bad.the_thin_wall", &js::str_of(g.get("name"))));
    }
    jv::set(
        g,
        "thin",
        jv::obj(vec![("t", w.get("t").cloned().unwrap_or(Value::Null)), ("side", w.get("side").cloned().unwrap_or(Value::Null))]),
    );
    Ok(())
}

/// `readRevolveEnd(f, g, c)` (0.15 MW.652): where a revolve ends: a face or a plane (`upto`) or a point (`vertex`), and Reverse.
pub fn read_revolve_end(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let name = js::str_of(g.get("name"));
    if jv::is_true(f.get("reverse")) {
        jv::set(g, "reverse", true.into());
    }
    let end = f.get("end");
    if jv::nullish(end) || jv::is_str(end, "angle") {
        return Ok(());
    }
    if !end.and_then(Value::as_str).is_some_and(|e| ["face", "plane", "point"].contains(&e)) {
        return Err(err("model.file.bad.the_end_condition", &name));
    }
    jv::set(g, "end", end.cloned().unwrap_or(Value::Null));
    if jv::is_str(end, "point") {
        if jv::truthy(f.get("vertex")) {
            let v = point_ref(f.get("vertex"), c)?;
            jv::set(g, "vertex", v);
        }
        return Ok(());
    }
    if !jv::truthy(f.get("upto")) {
        return Ok(());
    }
    let up = wrap(read_plane(f.get("upto"), c, true), "model.file.in.the_face_it_goes_up_to", &name)?;
    jv::set(g, "upto", up);
    Ok(())
}

/// `readHoleScrew(f, g, need, c)` (0.14 MW.159): a hole sized by its screw, and the nut pocket. Written only when used.
pub fn read_hole_screw(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let name = js::str_of(g.get("name"));
    let need = |cond: bool, key: &str| if cond { Ok(()) } else { Err(err(key, &name)) };
    let opt = |k: &str| !jv::nullish(f.get(k));
    let is_bool = |k: &str| matches!(f.get(k), Some(Value::Bool(_)));
    need(!opt("corners") || is_bool("corners"), "model.file.bad.the_corner_distances")?;
    if jv::is_true(f.get("corners")) {
        need(num(f.get("cornerU"), 1e-6, 1e6) && num(f.get("cornerV"), 1e-6, 1e6), "model.file.bad.the_corner_distances")?;
        jv::set(g, "corners", true.into());
        jv::set(g, "cornerU", f.get("cornerU").cloned().unwrap_or(Value::Null));
        jv::set(g, "cornerV", f.get("cornerV").cloned().unwrap_or(Value::Null));
    }
    need(!opt("nutThin") || is_bool("nutThin"), "model.file.bad.the_nut_depth")?;
    need(!opt("nutSink") || num(f.get("nutSink"), 0.0, 1e6), "model.file.bad.the_nut_depth")?;
    let kind = jv::s(g, "kind").to_string();
    if kind == "nut" {
        if jv::is_true(f.get("nutThin")) {
            jv::set(g, "nutThin", true.into());
        }
        if jv::as_num(f.get("nutSink")).is_some_and(|x| x > 0.0) {
            jv::set(g, "nutSink", f.get("nutSink").cloned().unwrap_or(Value::Null));
        }
        if opt("nutSlot") {
            let p = wrap(read_plane(f.get("nutSlot"), c, true), "model.file.in.its_slot_face", &name)?;
            jv::set(g, "nutSlot", p);
        }
    }
    need(!opt("screw") || S::is_size_value(f.get("screw")), "model.file.bad.the_screw_size")?;
    need(!opt("fit") || f.get("fit").and_then(Value::as_str).is_some_and(|x| S::FITS.contains(&x)), "model.file.bad.the_fit")?;
    let typed_ok = !opt("typed")
        || f.get("typed").and_then(Value::as_array).is_some_and(|a| {
            a.len() <= S::SCREW_FIELDS.len() && a.iter().all(|k| k.as_str().is_some_and(|k| S::SCREW_FIELDS.contains(&k)))
        });
    need(typed_ok, "model.file.bad.the_typed_sizes")?;
    need(!opt("gap") || num(f.get("gap"), 0.0, 5.0), "model.file.bad.the_nut_gap")?;
    need(!opt("taper") || num(f.get("taper"), -45.0, 45.0), "model.file.bad.the_taper")?;
    if opt("taper") && jv::as_num(f.get("taper")) != Some(0.0) && (kind == "simple" || kind == "tapped") {
        jv::set(g, "taper", f.get("taper").cloned().unwrap_or(Value::Null));
    }
    need(!opt("turn") || num(f.get("turn"), -360.0, 360.0), "model.file.bad.the_nut_turn")?;
    need(!opt("nutAF") || num(f.get("nutAF"), 1e-6, 1e6), "model.file.bad.the_nut_width")?;
    need(!opt("nutDepth") || num(f.get("nutDepth"), 1e-6, 1e6), "model.file.bad.the_nut_depth")?;
    for k in ["gap", "turn", "nutAF", "nutDepth"] {
        if opt(k) {
            jv::set(g, k, f.get(k).cloned().unwrap_or(Value::Null));
        }
    }
    let grip_ok = !opt("grip") || jv::as_num(f.get("grip")).is_some_and(|x| x == 0.0 || x == 1.0);
    need(grip_ok, "model.file.bad.the_grip_range")?;
    if opt("grip") && kind == "rivetnut" {
        jv::set(g, "grip", f.get("grip").cloned().unwrap_or(Value::Null));
    }
    if kind == "nut" {
        S::nut_defaults(g);
    }
    if !opt("screw") {
        return Ok(());
    }
    jv::set(g, "screw", f.get("screw").cloned().unwrap_or(Value::Null));
    jv::set(g, "fit", if jv::truthy(f.get("fit")) { f.get("fit").cloned().unwrap_or(Value::Null) } else { "normal".into() });
    if !jv::arr(f.get("typed")).is_empty() {
        let mut seen: Vec<Value> = Vec::new();
        for k in jv::arr(f.get("typed")) {
            if !seen.contains(k) {
                seen.push(k.clone());
            }
        }
        jv::set(g, "typed", Value::Array(seen));
    }
    if jv::is_str(f.get("clearFrom"), "table") {
        jv::set(g, "clearFrom", "table".into());
    }
    S::apply_screw(g);
    Ok(())
}
