//! boxlid.js (0.17.0): the Box and lid feature's data, DOM-free: the defaults and the lists, `boxlidProblem` (what to change when the
//! sizes cannot make the box and lid), the screw posts and board mounts, the closed-form volumes and sizes (`boxlidFacts`), the
//! file reader and the "newer file version" tests. The numbers of the closures, compartments, separate lids, screw-in lid and caps are in
//! [`crate::boxlid_parts`]; the solids are built in boxlid-mesh.js (the mesh kernel). The fields' registration with Properties
//! (`registerParamField`) is the panel's and not here.

use crate::boxlid_parts::*;
use crate::hardware::{Problem, screw};
use crate::readers as rd;
use crate::{js, jv, re};
use serde_json::Value;
use std::f64::consts::PI;

pub const BOXLID_MODES: [&str; 2] = ["sizes", "opening"];
/// `BOXLID_STYLES`: plug, cap, both, flat, screw, snap, slide, slideover and the cap styles.
pub const BOXLID_STYLES: [&str; 10] = ["plug", "cap", "both", "flat", "screw", "snap", "slide", "slideover", "screwcap", "bayonet"];
/// `BOXLID_FITS`: clearance per mating side, mm.
pub const BOXLID_FITS: [(&str, f64); 3] = [("tight", 0.1), ("normal", 0.2), ("loose", 0.4)];
pub const BOXLID_POSTS: [f64; 4] = [0.0, 4.0, 6.0, 8.0];
pub const BOXLID_POST_HOLES: [&str; 2] = ["tap", "typed"];
pub const BOXLID_LID_HOLES: [&str; 2] = ["plain", "countersunk"];
pub const BOXLID_BASE: (&str, &str) = ("boxlid", "BoxLid");
pub const BOXLID_ICONS: (&str, &str) = ("boxlid", "box-seam");
/// `BOXLID_LABELS.boxlid`'s key.
pub const BOXLID_LABEL_KEY: &str = "model.feature.boxlid";

/// `BOXLID_DEFAULTS.boxlid(mode)`.
pub fn boxlid_defaults(mode: &str) -> Value {
    let x = jv::num;
    jv::obj(vec![
        ("mode", if mode == "opening" { "opening" } else { "sizes" }.into()),
        ("plane", jv::obj(vec![("kind", "base".into()), ("name", "top".into())])),
        ("at", jv::nums(&[0.0, 0.0])),
        ("angle", x(0.0)),
        ("length", x(80.0)),
        ("width", x(50.0)),
        ("height", x(30.0)),
        ("wall", x(2.0)),
        ("floor", x(2.0)),
        ("radius", x(4.0)),
        ("faces", Value::Array(vec![])),
        ("style", "plug".into()),
        ("thick", x(2.0)),
        ("depth", x(4.0)),
        ("clearance", x(0.2)),
        ("gap", x(10.0)),
        ("posts", x(0.0)),
        ("postD", x(7.0)),
        ("postScrew", "M3".into()),
        ("postHole", "tap".into()),
        ("postHoleD", x(2.5)),
        ("postDepth", x(10.0)),
        ("lidHole", "plain".into()),
        ("mounts", Value::Array(vec![])),
        ("mountH", x(5.0)),
        ("mountD", x(6.0)),
        ("mountHole", "tap".into()),
        ("mountHoleD", x(2.5)),
        ("mountDepth", x(4.0)),
    ])
}

/// `fitOf(c)`: the fit preset name a clearance is (tight, normal, loose), or "custom".
pub fn fit_of(c: f64) -> &'static str {
    BOXLID_FITS.iter().find(|(_, v)| (v - c).abs() < 1e-9).map_or("custom", |(k, _)| k)
}
fn n(f: &Value, k: &str) -> f64 {
    jv::n(f, k)
}
fn x(v: f64) -> Value {
    jv::num(v)
}
fn is(f: &Value, k: &str) -> bool {
    jv::truthy(f.get(k))
}
fn pos(v: f64) -> bool {
    v.is_finite() && v > 0.0
}
fn pb(key: &'static str) -> Problem {
    Problem { key, vars: Vec::new() }
}
fn pv(key: &'static str, vars: Vec<(&'static str, Value)>) -> Problem {
    Problem { key, vars }
}
fn p6(v: f64) -> Value {
    x(js::prec_num(v, 6))
}
fn cap_style(f: &Value) -> bool {
    CAP_STYLES.iter().any(|s| jv::is_str(f.get("style"), s))
}
fn style(f: &Value) -> &str {
    jv::s(f, "style")
}
fn round_box(f: &Value) -> bool {
    (n(f, "length") - n(f, "width")).abs() < 1e-9 * js::max(1.0, n(f, "length")) && n(f, "radius") >= n(f, "length") / 2.0 - 1e-9
}

/// `boxlidProblem(f)`: `Some(key, values)` when the sizes cannot make the box and lid.
pub fn boxlid_problem(f: &Value) -> Option<Problem> {
    let st = style(f);
    if !BOXLID_STYLES.contains(&st) {
        return Some(pb("boxlid.err.style"));
    }
    if !(pos(n(f, "thick")) && n(f, "clearance").is_finite() && n(f, "clearance") >= 0.0 && n(f, "gap").is_finite() && n(f, "gap") >= 0.0) {
        return Some(pb("boxlid.err.positive"));
    }
    if st != "flat" && st != "screw" && st != "slide" && st != "slideover" && !pos(n(f, "depth")) {
        return Some(pb("boxlid.err.positive"));
    }
    if !closure_fields_ok(f) {
        return Some(pb("boxlid.err.closure_range"));
    }
    let opening = jv::is_str(f.get("mode"), "opening");
    if is(f, "seal") && !SEAL_STYLES.contains(&st) {
        return Some(pb("boxlid.err.seal_style"));
    }
    if opening && (st == "snap" || st == "slide" || st == "slideover") {
        return Some(pb("boxlid.err.typed_only"));
    }
    if opening && is(f, "seal") && st != "plug" && st != "both" {
        return Some(pb("boxlid.err.seal_typed"));
    }
    if cap_style(f) && opening {
        return Some(pb("boxlid.err.cap_typed"));
    }
    if cap_style(f) && (is(f, "latch") || is(f, "stack")) {
        return Some(pb("boxlid.err.cap_extras"));
    }
    if st == "screw" && !screw_fields_ok(f) {
        return Some(pb("boxlid.err.positive"));
    }
    if opening && (is(f, "latch") || is(f, "stack")) {
        return Some(pb(if is(f, "latch") { "boxlid.err.latch_typed" } else { "boxlid.err.stack_typed" }));
    }
    if opening {
        return None;
    }
    if !(pos(n(f, "length"))
        && pos(n(f, "width"))
        && pos(n(f, "height"))
        && pos(n(f, "wall"))
        && pos(n(f, "floor"))
        && n(f, "radius").is_finite()
        && n(f, "radius") >= 0.0)
    {
        return Some(pb("boxlid.err.positive"));
    }
    let short = js::min(n(f, "length"), n(f, "width"));
    if 2.0 * n(f, "wall") >= short {
        return Some(pv("boxlid.err.wall", vec![("max", p6(short / 2.0))]));
    }
    if n(f, "radius") > short / 2.0 {
        return Some(pv("boxlid.err.radius", vec![("max", p6(short / 2.0))]));
    }
    if n(f, "floor") >= n(f, "height") {
        return Some(pb("boxlid.err.floor"));
    }
    if let Some(c) = cells_problem(f, &post_centres(f)) {
        return Some(c);
    }
    if let Some(l) = lids_problem(f) {
        return Some(l);
    }
    if st == "screw" {
        return screw_problem(f).or_else(|| extras_problem(f));
    }
    if cap_style(f) {
        return cap_problem(f);
    }
    if st != "flat" && st != "slide" && st != "slideover" && n(f, "depth") > n(f, "height") - n(f, "floor") {
        return Some(pv("boxlid.err.depth", vec![("max", p6(n(f, "height") - n(f, "floor")))]));
    }
    if st != "flat" && 2.0 * n(f, "clearance") >= short - 2.0 * n(f, "wall") {
        return Some(pb("boxlid.err.clearance"));
    }
    let cp = closure_problem(f).or_else(|| if is(f, "seal") { seal_problem(f) } else { None });
    cp.or_else(|| post_problem(f))
}

/// `sealProblem(f)`: the seal groove of a box typed in sizes.
pub fn seal_problem(f: &Value) -> Option<Problem> {
    seal_dims(f, &seal_room(f, n(f, "wall"), None)).err()
}

/// `sealRoom(f, wallT, thread)`: the room the seal groove has: the plug's wall (plug, both) or the flat width of the box rim (snap, screw).
pub fn seal_room(f: &Value, wall_t: f64, thread: Option<&Value>) -> Room {
    let half = js::min(n(f, "length"), n(f, "width")) / 2.0 - wall_t - n(f, "clearance");
    match style(f) {
        "plug" => Room::ring(js::min(wall_t, half)),
        "both" => Room::ring(half),
        st => {
            let inner = match thread {
                Some(t) if st == "screw" && jv::is_str(t.get("where"), "wall") => n(t, "depth"),
                _ => 0.0,
            };
            Room::band(wall_t - inner, inner)
        }
    }
}

/// `notchFieldsOk(f)`: the finger-notch fields: only with that grip, whole count 3 to 48, positive sizes.
pub fn notch_fields_ok(f: &Value) -> bool {
    let any = f.get("notches").is_some() || f.get("notchW").is_some() || f.get("notchD").is_some();
    if !jv::is_str(f.get("grip"), "notches") {
        return !any;
    }
    let posn = |k: &str| f.get(k).is_none() || jv::finite(f.get(k)).is_some_and(|v| v > 0.0 && v <= 1e5);
    (f.get("notches").is_none() || jv::int(f.get("notches")).is_some_and(|v| v >= 3.0 && v <= 48.0)) && posn("notchW") && posn("notchD")
}
/// `screwFieldsOk(f)`: the screw fields hold usable numbers.
pub fn screw_fields_ok(f: &Value) -> bool {
    let posn = |k: &str| f.get(k).is_none() || jv::finite(f.get(k)).is_some_and(|v| v > 0.0);
    posn("pitch")
        && posn("threadDepth")
        && posn("turns")
        && posn("ringWall")
        && (f.get("grip").is_none() || BOXLID_GRIPS.iter().any(|g| jv::is_str(f.get("grip"), g)))
        && (f.get("flats").is_none() || jv::int(f.get("flats")).is_some_and(|v| v >= 3.0 && v <= 24.0))
        && (f.get("ring").is_none() || matches!(f.get("ring"), Some(Value::Bool(_))))
        && notch_fields_ok(f)
}
/// `screwProblem(f)`: the screw-in lid of a box typed in sizes.
pub fn screw_problem(f: &Value) -> Option<Problem> {
    if or0(n(f, "posts")) > 0 || mounts_len(f) != 0.0 {
        return Some(pb("boxlid.err.screw_posts"));
    }
    if !round_box(f) {
        return Some(pb("boxlid.err.screw_round"));
    }
    let d = match screw_dims(f, (n(f, "length") - 2.0 * n(f, "wall")) / 2.0, n(f, "wall"), false) {
        Ok(d) => d,
        Err(e) => return Some(e),
    };
    if jv::is_str(f.get("grip"), "notches") {
        let r_plug1 = d["rPlug"].get(1).and_then(Value::as_f64).unwrap_or(f64::NAN);
        if let Err(e) = notch_dims(f, n(f, "length") / 2.0, r_plug1) {
            return Some(e);
        }
    }
    if n(&d, "zone") > n(f, "height") - n(f, "floor") {
        return Some(pv("boxlid.err.depth", vec![("max", p6(n(f, "height") - n(f, "floor")))]));
    }
    if is(f, "seal") {
        if let Err(e) = seal_dims(f, &seal_room(f, n(f, "wall"), Some(&d))) {
            return Some(e);
        }
    }
    None
}
/// `capProblem(f)`: a screw-on or bayonet cap.
pub fn cap_problem(f: &Value) -> Option<Problem> {
    if or0(n(f, "posts")) > 0 || mounts_len(f) != 0.0 {
        return Some(pb("boxlid.err.cap_posts"));
    }
    if !round_box(f) {
        return Some(pb("boxlid.err.cap_round"));
    }
    cap_dims(f).err()
}

/// `headD(screw)`: head diameter of a countersunk screw: twice the nominal size.
pub fn head_d(screw_name: &str) -> f64 {
    screw(screw_name).map_or(f64::NAN, |s| 2.0 * s.d)
}
/// `postCentres(f)`: where the wall posts stand, in the box's own frame (centre of the box at 0, 0).
pub fn post_centres(f: &Value) -> Vec<[f64; 2]> {
    let k = or0(n(f, "posts"));
    if !(k > 0) {
        return Vec::new();
    }
    let cx = (n(f, "length") - 2.0 * n(f, "wall") - n(f, "postD")) / 2.0;
    let cy = (n(f, "width") - 2.0 * n(f, "wall") - n(f, "postD")) / 2.0;
    let mut p = vec![[cx, cy], [-cx, cy], [-cx, -cy], [cx, -cy]];
    if k >= 6 {
        p.push([0.0, cy]);
        p.push([0.0, -cy]);
    }
    if k >= 8 {
        p.push([cx, 0.0]);
        p.push([-cx, 0.0]);
    }
    p
}
/// `postTop(f)`: top of the posts above the box's base.
pub fn post_top(f: &Value) -> f64 {
    if style(f) == "slide" {
        n(&slide_facts(f), "sill")
    } else {
        n(f, "height") - if style(f) == "plug" || style(f) == "both" { n(f, "depth") } else { 0.0 }
    }
}
/// `mountCentres(f)`: where the board mounts stand in the box's own frame; each is measured from the inside corner in the file.
pub fn mount_centres(f: &Value) -> Vec<[f64; 2]> {
    jv::arr(f.get("mounts"))
        .iter()
        .map(|m| {
            [
                jv::as_num(m.get(0)).unwrap_or(f64::NAN) - (n(f, "length") - 2.0 * n(f, "wall")) / 2.0,
                jv::as_num(m.get(1)).unwrap_or(f64::NAN) - (n(f, "width") - 2.0 * n(f, "wall")) / 2.0,
            ]
        })
        .collect()
}
/// `distToRect(px, py, x0, x1, y0, y1)`: shortest distance from the point to the box (0 inside).
pub fn dist_to_rect(px: f64, py: f64, x0: f64, x1: f64, y0: f64, y1: f64) -> f64 {
    js::hypot2(js::max(js::max(x0 - px, 0.0), px - x1), js::max(js::max(y0 - py, 0.0), py - y1))
}

/// `postProblem(f)`: screw posts and board mounts. Sizes mode only.
pub fn post_problem(f: &Value) -> Option<Problem> {
    let n_posts = or0(n(f, "posts"));
    let m = jv::arr(f.get("mounts"));
    let mounts_json = f.get("mounts");
    let posts_ok = BOXLID_POSTS.contains(&n(f, "posts"))
        && BOXLID_POST_HOLES.contains(&jv::s(f, "postHole"))
        && BOXLID_LID_HOLES.contains(&jv::s(f, "lidHole"))
        && BOXLID_POST_HOLES.contains(&jv::s(f, "mountHole"));
    if !posts_ok {
        return Some(pb("boxlid.err.posts_kind"));
    }
    let m_ok = match mounts_json {
        None | Some(Value::Null) => true,
        Some(Value::Array(a)) => {
            !(a.len() == 1 || a.len() > 6)
                && a.iter().all(|q| jv::as_arr(Some(q)).is_some_and(|p| p.len() == 2 && p.iter().all(|v| jv::finite(Some(v)).is_some())))
        }
        Some(_) => false,
    };
    if !m_ok {
        return Some(pb("boxlid.err.mounts_count"));
    }
    let in_l = n(f, "length") - 2.0 * n(f, "wall");
    let in_w = n(f, "width") - 2.0 * n(f, "wall");
    let top_h = post_top(f) - n(f, "floor");
    let post_screw = screw(jv::s(f, "postScrew"));
    if n_posts > 0 {
        let Some(sc) = post_screw else { return Some(pb("boxlid.err.posts_kind")) };
        let typed_ok = jv::s(f, "postHole") == "tap" || pos(n(f, "postHoleD"));
        if !(pos(n(f, "postD")) && pos(n(f, "postDepth")) && typed_ok) {
            return Some(pb("boxlid.err.positive"));
        }
        if n(f, "postD") > js::min(in_l, in_w) {
            return Some(pv("boxlid.err.post_wide", vec![("max", p6(js::min(in_l, in_w)))]));
        }
        let need = if n_posts >= 8 {
            [3.0, 3.0]
        } else if n_posts >= 6 {
            [3.0, 2.0]
        } else {
            [2.0, 2.0]
        };
        if need[0] * n(f, "postD") >= in_l || need[1] * n(f, "postD") >= in_w {
            return Some(pb("boxlid.err.posts_meet"));
        }
        if !(top_h > 0.0) || n(f, "postDepth") > top_h {
            return Some(pv("boxlid.err.post_deep", vec![("max", p6(js::max(top_h, 0.0)))]));
        }
        let hd = if jv::s(f, "postHole") == "tap" { sc.tap } else { n(f, "postHoleD") };
        if hd > n(f, "postD") - 2.0 * n(f, "wall") {
            return Some(pv("boxlid.err.post_hole", vec![("max", p6(js::max(n(f, "postD") - 2.0 * n(f, "wall"), 0.0)))]));
        }
        if jv::s(f, "lidHole") == "countersunk" {
            let head = 2.0 * sc.d;
            let cone = (head - sc.clear) / 2.0;
            if head / 2.0 > n(f, "wall") + n(f, "postD") / 2.0 || cone >= n(f, "thick") {
                return Some(pv(
                    "boxlid.err.countersink",
                    vec![("max", p6(js::min(2.0 * (n(f, "wall") + n(f, "postD") / 2.0), sc.clear + 2.0 * n(f, "thick"))))],
                ));
            }
        }
    }
    if !m.is_empty() {
        let typed_ok = jv::s(f, "mountHole") == "tap" || pos(n(f, "mountHoleD"));
        if !(pos(n(f, "mountH")) && pos(n(f, "mountD")) && pos(n(f, "mountDepth")) && typed_ok) {
            return Some(pb("boxlid.err.positive"));
        }
        if n(f, "mountH") > top_h {
            return Some(pv("boxlid.err.mount_high", vec![("max", p6(js::max(top_h, 0.0)))]));
        }
        if n(f, "mountDepth") > n(f, "mountH") {
            return Some(pv("boxlid.err.mount_deep", vec![("max", f.get("mountH").cloned().unwrap_or(Value::Null))]));
        }
        let sc = post_screw.map_or(0.0, |s| s.tap);
        let md = if jv::s(f, "mountHole") == "tap" { sc } else { n(f, "mountHoleD") };
        if md >= n(f, "mountD") {
            return Some(pv("boxlid.err.mount_hole", vec![("max", f.get("mountD").cloned().unwrap_or(Value::Null))]));
        }
        let r = n(f, "mountD") / 2.0;
        let pts: Vec<[f64; 2]> =
            m.iter().map(|q| [jv::as_num(q.get(0)).unwrap_or(f64::NAN), jv::as_num(q.get(1)).unwrap_or(f64::NAN)]).collect();
        let centres = post_centres(f);
        for (i, [mx, my]) in pts.iter().enumerate() {
            if *mx < r || *my < r || *mx > in_l - r || *my > in_w - r {
                return Some(pv("boxlid.err.mount_out", vec![("n", x(i as f64 + 1.0))]));
            }
            for (j, q) in pts.iter().enumerate().take(i) {
                if js::hypot2(mx - q[0], my - q[1]) < n(f, "mountD") {
                    return Some(pv("boxlid.err.mount_meet_mount", vec![("n", x(i as f64 + 1.0)), ("m", x(j as f64 + 1.0))]));
                }
            }
            for [px, py] in &centres {
                let (qx, qy, pr) = (px + in_l / 2.0, py + in_w / 2.0, n(f, "postD") / 2.0);
                let mut d = js::hypot2(mx - qx, my - qy) - pr;
                let sx = if px.abs() < 1e-9 {
                    0.0
                } else if *px > 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let sy = if py.abs() < 1e-9 {
                    0.0
                } else if *py > 0.0 {
                    1.0
                } else {
                    -1.0
                };
                if sx != 0.0 {
                    d = js::min(
                        d,
                        dist_to_rect(*mx, *my, if sx > 0.0 { qx } else { 0.0 }, if sx > 0.0 { in_l } else { qx }, qy - pr, qy + pr),
                    );
                }
                if sy != 0.0 {
                    d = js::min(
                        d,
                        dist_to_rect(*mx, *my, qx - pr, qx + pr, if sy > 0.0 { qy } else { 0.0 }, if sy > 0.0 { in_w } else { qy }),
                    );
                }
                if d < r {
                    return Some(pv("boxlid.err.mount_meet_post", vec![("n", x(i as f64 + 1.0))]));
                }
            }
        }
    }
    None
}

/// `roundedArea(L, W, r)`: area of a rounded rectangle (r = 0: square).
pub fn rounded_area(l: f64, w: f64, r: f64) -> f64 {
    l * w - (4.0 - PI) * r * r
}

/// `boxlidFacts(f)`: the closed-form volumes of the true shapes and the measured sizes, sizes mode.
pub fn boxlid_facts(f: &Value) -> Value {
    let mut fa = base_facts(f);
    if is_gasket(f) {
        let thread = fa.get("screw").filter(|v| jv::truthy(Some(v))).cloned();
        jv::set(&mut fa, "ring", ring_facts(f, thread.as_ref()).unwrap_or(Value::Null));
    }
    if has_dividers(f) || separate_lids(f) {
        if let Some(m) = cells_facts(f).as_object() {
            for (k, v) in m {
                jv::set(&mut fa, k, v.clone());
            }
        }
        let top = if style(f) == "slide" { n(&slide_facts(f), "sill") } else { n(f, "height") };
        let boxed = n(&fa, "box") + divider_volume(f, top);
        jv::set(&mut fa, "box", x(boxed));
        if separate_lids(f) || (has_dividers(f) && (style(f) == "plug" || style(f) == "both")) {
            jv::set(&mut fa, "lid", x(f64::NAN));
        }
    }
    if (!is(f, "latch") && !is(f, "stack")) || extras_problem(f).is_some() {
        return fa;
    }
    let (mut bx, mut lid) = (n(&fa, "box"), n(&fa, "lid"));
    let (l, w, r, wall, t, c) = (n(f, "length"), n(f, "width"), n(f, "radius"), n(f, "wall"), n(f, "thick"), n(f, "clearance"));
    if is(f, "latch") {
        let lf = latch_facts(f);
        let p = n(&lf, "catch");
        let ns = jv::arr(lf.get("sides")).len() as f64;
        let out = p + c + n(&lf, "thick");
        bx += ns * 2.0 * p * p * n(&lf, "width");
        let tab = (if style(f) == "cap" { js::max(out - (c + wall), 0.0) } else { out }) * n(&lf, "width") * t;
        let slit = if style(f) == "cap" { wall * (n(&lf, "width") + 2.0) * n(f, "depth") } else { 0.0 };
        lid += ns * ((n(&lf, "thick") * n(&lf, "reach") + 2.0 * p * p) * n(&lf, "width") + tab - slit);
        jv::set(&mut fa, "latch", lf);
    }
    if is(f, "stack") {
        let s = stack_of(f);
        let (sd, sg) = (n(&s, "stackDepth"), n(&s, "stackGap"));
        let inset = STACK_RIM + sg;
        let a = rounded_area(l, w, r);
        bx -= (a - rounded_area(l - 2.0 * inset, w - 2.0 * inset, js::max(r - inset, 0.0))) * sd;
        lid += (a - rounded_area(l - 2.0 * STACK_RIM, w - 2.0 * STACK_RIM, js::max(r - STACK_RIM, 0.0))) * sd;
        jv::set(
            &mut fa,
            "stack",
            jv::obj(vec![
                ("depth", x(sd)),
                ("gap", x(sg)),
                ("rim", x(STACK_RIM)),
                ("inset", x(inset)),
                ("foot", jv::nums(&[l - 2.0 * inset, w - 2.0 * inset])),
                ("tray", jv::nums(&[l - 2.0 * STACK_RIM, w - 2.0 * STACK_RIM])),
            ]),
        );
    }
    jv::set(&mut fa, "box", x(bx));
    jv::set(&mut fa, "lid", x(lid));
    fa
}

/// `baseFacts(f)`.
pub fn base_facts(f: &Value) -> Value {
    let (l, w, h, wall, fl, r, t, d, c) = (
        n(f, "length"),
        n(f, "width"),
        n(f, "height"),
        n(f, "wall"),
        n(f, "floor"),
        n(f, "radius"),
        n(f, "thick"),
        n(f, "depth"),
        n(f, "clearance"),
    );
    let rin = js::max(r - wall, 0.0);
    let bx = rounded_area(l, w, r) * h - rounded_area(l - 2.0 * wall, w - 2.0 * wall, rin) * (h - fl);
    let open = [l - 2.0 * wall, w - 2.0 * wall];
    let (step_l, step_w, step_r) = (open[0] - 2.0 * c, open[1] - 2.0 * c, js::max(rin - c, 0.0));
    let ring = |lx: f64, wx: f64, rx: f64| -> f64 {
        let (il, iw) = (lx - 2.0 * wall, wx - 2.0 * wall);
        if il > 0.0 && iw > 0.0 {
            rounded_area(lx, wx, rx) - rounded_area(il, iw, js::max(rx - wall, 0.0))
        } else {
            rounded_area(lx, wx, rx)
        }
    };
    let mounts_n = mounts_len(f);
    let st = style(f);
    let posts = or0(n(f, "posts")) as f64;
    let mut lid = 0.0;
    let mut plate = [l, w];
    if st == "snap" {
        let s = snap_of(f);
        let b = n(&s, "bead");
        let out = c + n(&s, "skirtWall");
        let pl = [l + 2.0 * out, w + 2.0 * out];
        let lid_v = offset_area(l, w, r, out) * (t + d) - offset_area(l, w, r, c) * d + bead_volume(l, w, r, c, b);
        return jv::obj(vec![
            ("posts", x(posts)),
            ("mounts", x(mounts_n)),
            ("screwUpTo", x(if or0(n(f, "posts")) > 0 { t + n(f, "postDepth") } else { 0.0 })),
            ("box", x(bx - bead_volume(l, w, r, 0.0, b) - seal_groove(f, None))),
            ("lid", x(lid_v)),
            ("opening", jv::nums(&open)),
            ("step", jv::nums(&[0.0, 0.0])),
            ("skirtInside", jv::nums(&[l + 2.0 * c, w + 2.0 * c])),
            ("groove", x(0.0)),
            ("plate", jv::nums(&pl)),
            ("snap", snap_facts(f)),
        ]);
    }
    if st == "slide" {
        let s = slide_facts(f);
        return jv::obj(vec![
            ("posts", x(0.0)),
            ("mounts", x(mounts_n)),
            ("screwUpTo", x(0.0)),
            ("box", x(f64::NAN)),
            ("lid", x(f64::NAN)),
            ("opening", jv::nums(&open)),
            ("step", jv::nums(&[0.0, 0.0])),
            ("skirtInside", jv::nums(&[0.0, 0.0])),
            ("groove", s["groove"].clone()),
            ("plate", s["plate"].clone()),
            ("slide", s),
        ]);
    }
    if st == "slideover" {
        let s = slide_over_facts(f);
        let sw = n(&s, "skirtWall");
        let hk = h + c - n(&s, "skirtFoot");
        let pl =
            [s["plate"].get(0).and_then(Value::as_f64).unwrap_or(f64::NAN), s["plate"].get(1).and_then(Value::as_f64).unwrap_or(f64::NAN)];
        let lid_v = pl[0] * pl[1] * t + 2.0 * sw * pl[0] * hk + sw * (w + 2.0 * c) * hk + 2.0 * (l - wall) * n(&s, "railArea");
        return jv::obj(vec![
            ("posts", x(0.0)),
            ("mounts", x(mounts_n)),
            ("screwUpTo", x(0.0)),
            ("box", x(bx - 2.0 * n(&s, "groove") * (n(&s, "mouth") - n(&s, "groove")) * (l - wall))),
            ("lid", x(lid_v)),
            ("opening", jv::nums(&open)),
            ("step", jv::nums(&[0.0, 0.0])),
            ("skirtInside", jv::nums(&[l + 2.0 * c, w + 2.0 * c])),
            ("groove", s["groove"].clone()),
            ("plate", s["plate"].clone()),
            ("over", s),
        ]);
    }
    if cap_style(f) {
        return jv::obj(vec![
            ("posts", x(0.0)),
            ("mounts", x(0.0)),
            ("screwUpTo", x(0.0)),
            ("box", x(f64::NAN)),
            ("lid", x(f64::NAN)),
            ("opening", jv::nums(&open)),
            ("step", jv::nums(&[0.0, 0.0])),
            ("skirtInside", jv::nums(&[l + 2.0 * c, w + 2.0 * c])),
            ("groove", x(0.0)),
            ("plate", jv::nums(&plate)),
            ("cap", cap_facts(f).unwrap_or(Value::Null)),
        ]);
    }
    if st == "flat" {
        lid = rounded_area(l, w, r) * t;
    } else if st == "plug" {
        lid = rounded_area(l, w, r) * t + ring(step_l, step_w, step_r) * d;
    } else {
        let (pl, pw) = (l + 2.0 * (c + wall), w + 2.0 * (c + wall));
        let pr = if r > 0.0 { r + c + wall } else { 0.0 };
        plate = [pl, pw];
        let skirt = rounded_area(pl, pw, pr) - rounded_area(l + 2.0 * c, w + 2.0 * c, if r > 0.0 { r + c } else { 0.0 });
        lid = rounded_area(pl, pw, pr) * t + skirt * d + if st == "both" { rounded_area(step_l, step_w, step_r) * d } else { 0.0 };
    }
    if is(f, "seal") && (st == "plug" || st == "both") {
        lid -= seal_groove(f, None);
    }
    if st == "screw" && screw_problem(f).is_none() {
        if let Ok(sd) = screw_dims(f, (l - 2.0 * wall) / 2.0, wall, false) {
            let rp = [
                sd["rPlug"].get(0).and_then(Value::as_f64).unwrap_or(f64::NAN),
                sd["rPlug"].get(1).and_then(Value::as_f64).unwrap_or(f64::NAN),
            ];
            let lid2 = rounded_area(l, w, r) * t + PI * rp[0].powi(2) * n(&sd, "lp");
            return jv::obj(vec![
                ("posts", x(posts)),
                ("mounts", x(0.0)),
                ("screwUpTo", x(0.0)),
                ("box", x(bx - seal_groove(f, Some(&sd)))),
                ("lid", x(lid2)),
                ("opening", jv::nums(&open)),
                ("step", jv::nums(&[2.0 * rp[1], 2.0 * rp[1]])),
                ("skirtInside", jv::nums(&[0.0, 0.0])),
                ("groove", x(0.0)),
                ("plate", jv::nums(&plate)),
                (
                    "screw",
                    jv::obj(vec![
                        ("form", SCREW_FORM.into()),
                        ("pitch", sd["pitch"].clone()),
                        ("depth", sd["depth"].clone()),
                        ("where", sd["where"].clone()),
                        ("plug", sd["lp"].clone()),
                        ("hole", x(2.0 * n(&sd, "hole"))),
                        ("major", x(2.0 * rp[1])),
                        ("minor", x(2.0 * rp[0])),
                    ]),
                ),
            ]);
        }
    }
    jv::obj(vec![
        ("posts", x(posts)),
        ("mounts", x(mounts_n)),
        ("screwUpTo", x(if posts > 0.0 { t + n(f, "postDepth") } else { 0.0 })),
        ("box", x(bx)),
        ("lid", x(lid)),
        ("opening", jv::nums(&open)),
        ("step", jv::nums(&[step_l, step_w])),
        ("skirtInside", jv::nums(&[l + 2.0 * c, w + 2.0 * c])),
        ("groove", x(wall + 2.0 * c)),
        ("plate", jv::nums(&plate)),
    ])
}

/// `sealGroove(f, thread)`: volume the seal groove takes out (0 without a seal or when it is refused).
pub fn seal_groove(f: &Value, thread: Option<&Value>) -> f64 {
    if !is(f, "seal") {
        return 0.0;
    }
    let Ok(d) = seal_dims(f, &seal_room(f, n(f, "wall"), thread)) else { return 0.0 };
    let (l, w, r, wall, c) = (n(f, "length"), n(f, "width"), n(f, "radius"), n(f, "wall"), n(f, "clearance"));
    if jv::is_str(d.get("where"), "rim") {
        return (offset_area(l, w, r, -(n(&d, "mid") - n(&d, "width") / 2.0))
            - offset_area(l, w, r, -(n(&d, "mid") + n(&d, "width") / 2.0)))
            * n(&d, "depth");
    }
    let (sl, sw) = (l - 2.0 * wall - 2.0 * c, w - 2.0 * wall - 2.0 * c);
    let sr = js::max(js::max(r - wall, 0.0) - c, 0.0);
    (offset_area(sl, sw, sr, 0.0) - offset_area(sl, sw, sr, -n(&d, "cut"))) * n(&d, "width")
}

/// `ringFacts(f, thread)`: the printed ring of a box typed in sizes (closed form, true arcs), or `None`.
pub fn ring_facts(f: &Value, thread: Option<&Value>) -> Option<Value> {
    if !is_gasket(f) || !SEAL_STYLES.contains(&style(f)) {
        return None;
    }
    let d = seal_dims(f, &seal_room(f, n(f, "wall"), thread)).ok()?;
    let (l, w, r, wall, c) = (n(f, "length"), n(f, "width"), n(f, "radius"), n(f, "wall"), n(f, "clearance"));
    let plug = jv::is_str(d.get("where"), "plug");
    let (bl, bw, br) =
        if plug { (l - 2.0 * wall - 2.0 * c, w - 2.0 * wall - 2.0 * c, js::max(js::max(r - wall, 0.0) - c, 0.0)) } else { (l, w, r) };
    let [a, b] = ring_edges(&d);
    let m = (a + b) / 2.0;
    let rr = if br > 0.0 { js::max(br + m, 0.0) } else { 0.0 };
    let rise = ring_rise(&d);
    let g = d.get("gasket").cloned().unwrap_or(Value::Null);
    let proud = n(&g, "h") - n(&d, "depth");
    let squeeze = if plug { proud - c } else { proud };
    Some(jv::obj(vec![
        ("where", d["where"].clone()),
        ("length", x(2.0 * (bl + bw + 4.0 * m) - (8.0 - 2.0 * PI) * rr)),
        ("middle", x(m)),
        ("across", x(b - a)),
        ("rise", x(rise)),
        ("section", jv::nums(&[n(&g, "w"), n(&g, "h")])),
        ("volume", x((offset_area(bl, bw, br, b) - offset_area(bl, bw, br, a)) * rise)),
        ("squeeze", x(squeeze)),
        ("share", x(100.0 * squeeze / n(&g, "h"))),
        ("proud", x(proud)),
    ]))
}

/// A refusal the file reader says in words: the key and the values (`name`, `problem`).
#[derive(Clone, Debug, PartialEq)]
pub struct Msg(pub &'static str, pub Vec<(&'static str, String)>);
impl Msg {
    /// `t(key, vars)`.
    pub fn text(&self) -> String {
        let vars: Vec<(&str, crate::i18n::F)> = self.1.iter().map(|(k, v)| (*k, crate::i18n::F::S(v.clone()))).collect();
        crate::i18n::t(self.0, &vars)
    }
}
/// `readBoxlid(f, g, c, goodName, nameFeatures)`: read one boxlid from a file (untrusted) onto the clean feature `g`; the refusal in words.
pub fn read_boxlid(f: &Value, g: &mut Value, c: &rd::Ctx) -> Result<(), String> {
    read_boxlid_msg(f, g, c).map_err(|m| m.text())
}
/// [`read_boxlid`] with the refusal as its key and values.
pub fn read_boxlid_msg(f: &Value, g: &mut Value, c: &rd::Ctx) -> Result<(), Msg> {
    let gname = js::str_of(g.get("name"));
    let need = |ok: bool, key: &'static str| if ok { Ok(()) } else { Err(Msg(key, vec![("name", gname.clone())])) };
    let num =
        |v: Option<&Value>, lo: f64, hi: f64| matches!(v, Some(Value::Number(_))) && jv::finite(v).is_some_and(|q| q >= lo && q <= hi);
    let num_u = |v: Option<&Value>, lo: f64, hi: f64| v.is_none() || num(v, lo, hi);
    let mode = jv::s(f, "mode");
    let st = jv::s(f, "style");
    need(BOXLID_MODES.contains(&mode) && f.get("mode").is_some_and(Value::is_string), "boxlid.file.bad.mode")?;
    need(BOXLID_STYLES.contains(&st) && f.get("style").is_some_and(Value::is_string), "boxlid.file.bad.style")?;
    need(jv::as_arr(f.get("at")).is_some_and(|a| a.len() == 2 && a.iter().all(|v| num(Some(v), -1e9, 1e9))), "boxlid.file.bad.at")?;
    need(num_u(f.get("angle"), -3600.0, 3600.0), "boxlid.file.bad.at")?;
    let plane = match rd::read_plane(f.get("plane"), c, true) {
        Ok(p) => p,
        Err(e) => {
            let problem = e.strip_suffix('.').unwrap_or(&e).to_string();
            return Err(Msg("boxlid.file.bad.plane", vec![("name", gname.clone()), ("problem", problem)]));
        }
    };
    for k in ["length", "width", "height", "wall", "floor"] {
        need(num(f.get(k), 1e-6, 1e6), "boxlid.file.bad.size")?;
    }
    need(
        num(f.get("radius"), 0.0, 1e6)
            && num(f.get("thick"), 1e-6, 1e5)
            && num(f.get("depth"), 1e-6, 1e5)
            && num(f.get("clearance"), 0.0, 100.0)
            && num(f.get("gap"), 0.0, 1e6),
        "boxlid.file.bad.size",
    )?;
    let faces = jv::as_arr(f.get("faces"));
    need(
        faces.is_some_and(|a| {
            a.len() <= 1
                && a.iter().all(|r| {
                    jv::truthy(Some(r))
                        && rd::good_name(r.get("name"))
                        && re::name_features(jv::s(r, "name")).iter().all(|x| c.ids.contains(x))
                })
        }),
        "boxlid.file.bad.rim",
    )?;
    need(mode != "opening" || faces.is_some_and(|a| a.len() == 1), "boxlid.file.bad.rim")?;
    // the screw-in style's fields
    let mut sx = jv::obj(vec![]);
    if st == "screw" {
        for k in SCREW_KEYS {
            if let Some(v) = f.get(k) {
                jv::set(&mut sx, k, v.clone());
            }
        }
        need(screw_fields_ok(&sx), "boxlid.file.bad.screw")?;
    } else {
        need(
            SCREW_KEYS.iter().all(|k| {
                f.get(*k).is_none() || (st == "screwcap" && SCREWCAP_KEYS.contains(k)) || (st == "bayonet" && BAYONET_KEYS.contains(k))
            }),
            "boxlid.file.bad.screw",
        )?;
    }
    for k in SCREW_KEYS {
        jv::del(g, k);
    }
    merge(g, &sx);
    // the caps and their tether
    let mut cp = jv::obj(vec![]);
    let mut cap_keys: Vec<&str> = Vec::new();
    if CAP_STYLES.contains(&st) {
        cap_keys.extend(if st == "screwcap" { SCREWCAP_KEYS.to_vec() } else { BAYONET_KEYS.to_vec() });
        if is(f, "tether") {
            cap_keys.push("tether");
            cap_keys.extend(TETHER_KEYS);
        }
    }
    for k in &cap_keys {
        if let Some(v) = f.get(*k) {
            jv::set(&mut cp, k, v.clone());
        }
    }
    need(CAP_ALL_KEYS.iter().all(|k| f.get(*k).is_none() || cap_keys.contains(k)), "boxlid.file.bad.cap")?;
    let cpn = |k: &str| cp.get(k);
    need(
        (cpn("tether").is_none() || jv::is_true(cpn("tether")))
            && (cpn("lugs").is_none() || CAP_LUGS.iter().any(|l| jv::as_num(cpn("lugs")) == Some(*l)))
            && (cpn("grip").is_none() || BOXLID_GRIPS.iter().any(|gr| jv::is_str(cpn("grip"), gr)))
            && (cpn("flats").is_none() || jv::int(cpn("flats")).is_some_and(|v| v >= 3.0 && v <= 24.0))
            && notch_fields_ok(&cp)
            && ["pitch", "threadDepth", "turns", "lugW", "lugH", "lugD", "tetherW", "tetherT"]
                .iter()
                .all(|k| cpn(k).is_none() || num(cpn(k), 1e-6, 1e5))
            && (cpn("tetherLen").is_none() || num(cpn("tetherLen"), 0.0, 1e5)),
        "boxlid.file.bad.cap",
    )?;
    for k in CAP_ALL_KEYS {
        jv::del(g, k);
    }
    merge(g, &cp);
    // the snap, slide and seal fields
    let mut cl = jv::obj(vec![]);
    let mut carried: Vec<&str> = Vec::new();
    if st == "snap" {
        carried.extend(SNAP_KEYS);
    }
    if st == "slide" {
        carried.extend(SLIDE_KEYS);
    }
    if st == "slideover" {
        carried.extend(SLIDEOVER_KEYS);
    }
    if is(f, "seal") {
        carried.push("seal");
        if jv::is_str(f.get("sealKind"), "ring") {
            carried.push("sealKind");
            carried.extend(RING_KEYS);
        } else {
            carried.extend(CORD_KEYS);
        }
    }
    if is(f, "latch") {
        carried.push("latch");
        carried.extend(LATCH_KEYS);
    }
    if is(f, "stack") {
        carried.push("stack");
        carried.extend(STACK_KEYS);
    }
    for k in &carried {
        if let Some(v) = f.get(*k) {
            jv::set(&mut cl, k, v.clone());
        }
    }
    need(
        closure_fields_ok(&cl) && (f.get("seal").is_none() || (jv::is_true(f.get("seal")) && SEAL_STYLES.contains(&st))),
        "boxlid.file.bad.closure",
    )?;
    let all_closure: Vec<&str> = SNAP_KEYS
        .iter()
        .chain(SLIDE_KEYS.iter())
        .chain(SEAL_KEYS.iter())
        .chain(LATCH_KEYS.iter())
        .chain(STACK_KEYS.iter())
        .copied()
        .collect();
    need(all_closure.iter().all(|k| f.get(*k).is_none() || carried.contains(k)), "boxlid.file.bad.closure")?;
    need(
        (f.get("latch").is_none() || jv::is_true(f.get("latch"))) && (f.get("stack").is_none() || jv::is_true(f.get("stack"))),
        "boxlid.file.bad.closure",
    )?;
    for k in ["seal", "latch", "stack"].iter().copied().chain(all_closure.iter().copied()) {
        jv::del(g, k);
    }
    merge(g, &cl);
    // compartments and their lids
    let mut ce = jv::obj(vec![]);
    for k in CELL_KEYS {
        if let Some(v) = f.get(k) {
            jv::set(&mut ce, k, v.clone());
        }
    }
    let whole = |k: &str, lo: f64| ce.get(k).is_none() || jv::int(ce.get(k)).is_some_and(|v| v >= lo && v <= CELLS_MAX);
    let ce_empty = ce.as_object().is_none_or(|m| m.is_empty());
    need(mode == "sizes" || ce_empty, "boxlid.file.bad.cells")?;
    let lids_v = ce.get("lids");
    let group_n = if jv::nullish(ce.get("lidGroup")) { 2.0 } else { jv::n(&ce, "lidGroup") };
    let cells_l = if jv::nullish(ce.get("cellsL")) { 1.0 } else { jv::n(&ce, "cellsL") };
    need(
        whole("cellsL", 1.0)
            && whole("cellsW", 1.0)
            && whole("lidGroup", 2.0)
            && (ce.get("divider").is_none() || num(ce.get("divider"), LEAST_DIVIDER, 1e5))
            && (lids_v.is_none() || BOXLID_LIDS.iter().any(|l| jv::is_str(lids_v, l)))
            && (ce.get("lidGroup").is_none() || jv::is_str(lids_v, "group"))
            && (!jv::is_str(lids_v, "group") || group_n <= cells_l),
        "boxlid.file.bad.cells",
    )?;
    need(
        ce.get("doorGap").is_none() || (jv::is_str(lids_v, "doors") && num(ce.get("doorGap"), DOOR_GAP_MIN, DOOR_GAP_MAX)),
        "boxlid.file.bad.cells",
    )?;
    for k in CELL_KEYS {
        jv::del(g, k);
    }
    merge(g, &ce);
    // what separate lids carry
    let mut lx = jv::obj(vec![]);
    for k in LID_KEYS {
        if let Some(v) = f.get(k) {
            jv::set(&mut lx, k, v.clone());
        }
    }
    let lx_empty = lx.as_object().is_none_or(|m| m.is_empty());
    let ce_lids_one = jv::nullish(ce.get("lids")) || jv::is_str(ce.get("lids"), "one");
    need(lid_fields_ok(&lx) && (lx_empty || (mode == "sizes" && !ce_lids_one)), "boxlid.file.bad.lids")?;
    need(
        !["magnetD", "magnetT", "magnetFit", "magnetShape", "magnetTurn"].iter().any(|k| lx.get(*k).is_some()) || is(&lx, "lidMagnet"),
        "boxlid.file.bad.lids",
    )?;
    need(!["labelL", "labelW", "labelDepth"].iter().any(|k| lx.get(*k).is_some()) || is(&lx, "lidLabel"), "boxlid.file.bad.lids")?;
    for k in LID_KEYS {
        jv::del(g, k);
    }
    merge(g, &lx);
    // screw posts and board mounts
    let dflt = boxlid_defaults("sizes");
    let mut px = jv::obj(vec![]);
    for k in [
        "posts",
        "postD",
        "postScrew",
        "postHole",
        "postHoleD",
        "postDepth",
        "lidHole",
        "mountH",
        "mountD",
        "mountHole",
        "mountHoleD",
        "mountDepth",
    ] {
        jv::set(&mut px, k, f.get(k).or_else(|| dflt.get(k)).cloned().unwrap_or(Value::Null));
    }
    need(
        BOXLID_POSTS.contains(&jv::n(&px, "posts"))
            && BOXLID_POST_HOLES.contains(&jv::s(&px, "postHole"))
            && BOXLID_LID_HOLES.contains(&jv::s(&px, "lidHole"))
            && BOXLID_POST_HOLES.contains(&jv::s(&px, "mountHole"))
            && px.get("postScrew").is_some_and(Value::is_string)
            && screw(jv::s(&px, "postScrew")).is_some(),
        "boxlid.file.bad.posts",
    )?;
    need(
        ["postD", "postHoleD", "postDepth", "mountH", "mountD", "mountHoleD", "mountDepth"].iter().all(|k| num(px.get(*k), 1e-6, 1e5)),
        "boxlid.file.bad.posts",
    )?;
    let mounts: Vec<Value> = match f.get("mounts") {
        None => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(_) => return need(false, "boxlid.file.bad.posts"),
    };
    need(
        mounts.len() <= 6
            && mounts.iter().all(|q| jv::as_arr(Some(q)).is_some_and(|p| p.len() == 2 && p.iter().all(|v| num(Some(v), -1e9, 1e9)))),
        "boxlid.file.bad.posts",
    )?;
    merge(g, &px);
    jv::set(g, "mounts", Value::Array(mounts.iter().map(|q| Value::Array(jv::arr(Some(q)).to_vec())).collect()));
    let face_list: Vec<Value> = faces
        .map(|a| {
            a.iter()
                .map(|r| {
                    let mut o = jv::obj(vec![("name", r.get("name").cloned().unwrap_or(Value::Null))]);
                    if let Some(at) = jv::as_arr(r.get("at")).filter(|a| a.len() == 3 && a.iter().all(|v| num(Some(v), -1e9, 1e9))) {
                        jv::set(&mut o, "at", Value::Array(at.to_vec()));
                    }
                    o
                })
                .collect()
        })
        .unwrap_or_default();
    for (k, v) in [
        ("mode", f.get("mode").cloned().unwrap_or(Value::Null)),
        ("style", f.get("style").cloned().unwrap_or(Value::Null)),
        ("plane", plane),
        ("at", Value::Array(jv::arr(f.get("at")).to_vec())),
        ("angle", if jv::nullish(f.get("angle")) { x(0.0) } else { f["angle"].clone() }),
        ("length", f["length"].clone()),
        ("width", f["width"].clone()),
        ("height", f["height"].clone()),
        ("wall", f["wall"].clone()),
        ("floor", f["floor"].clone()),
        ("radius", f["radius"].clone()),
        ("thick", f["thick"].clone()),
        ("depth", f["depth"].clone()),
        ("clearance", f["clearance"].clone()),
        ("gap", f["gap"].clone()),
        ("faces", Value::Array(face_list)),
    ] {
        jv::set(g, k, v);
    }
    Ok(())
}
fn merge(g: &mut Value, from: &Value) {
    if let Some(m) = from.as_object() {
        for (k, v) in m {
            jv::set(g, k, v.clone());
        }
    }
}
/// `or0` re-exported for callers that read `f.posts | 0`.
pub use crate::boxlid_parts::or0;

/// `boxlidDeps(f, nameFeatures)`: feature ids a boxlid depends on: the face its plane sits on, and the rim it was made from.
pub fn boxlid_deps(f: &Value, name_features: &dyn Fn(&str) -> Vec<String>) -> Vec<String> {
    if !jv::is_str(f.get("type"), "boxlid") || !jv::truthy(f.get("plane")) {
        return Vec::new();
    }
    let mut d: Vec<String> = Vec::new();
    let plane = &f["plane"];
    if jv::is_str(plane.get("kind"), "face") {
        let mut add = |s: String| {
            if !d.contains(&s) {
                d.push(s);
            }
        };
        add(js::str_of(plane.get("feature")));
        if let Some(nm) = jv::as_str(plane.get("name")).filter(|s| !s.is_empty()) {
            name_features(nm).into_iter().for_each(&mut add);
        }
    }
    d
}

fn any_boxlid(part: &Value, test: impl Fn(&Value) -> bool) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "boxlid") && test(f))
}
/// `usesBoxlid(part)`.
pub fn uses_boxlid(part: &Value) -> bool {
    any_boxlid(part, |_| true)
}
/// `usesBoxCap(part)`.
pub fn uses_box_cap(part: &Value) -> bool {
    any_boxlid(part, cap_style)
}
/// `usesBoxScrew(part)`.
pub fn uses_box_screw(part: &Value) -> bool {
    any_boxlid(part, |f| style(f) == "screw")
}
/// `usesBoxClosure(part)`: a snap-on or sliding lid or a seal groove.
pub fn uses_box_closure(part: &Value) -> bool {
    any_boxlid(part, |f| style(f) == "snap" || style(f) == "slide" || is(f, "seal"))
}
/// `usesBoxClickEach(part)`.
pub fn uses_box_click_each(part: &Value) -> bool {
    any_boxlid(part, |f| style(f) == "slide" && jv::is_true(f.get("clickEach")))
}
/// `usesPrintedRing(part)`.
pub fn uses_printed_ring(part: &Value) -> bool {
    any_boxlid(part, is_gasket)
}
/// `usesSlideOver(part)`.
pub fn uses_slide_over(part: &Value) -> bool {
    any_boxlid(part, |f| style(f) == "slideover")
}
/// `usesBoxLatch(part)`: latches or a stacking rim.
pub fn uses_box_latch(part: &Value) -> bool {
    any_boxlid(part, |f| is(f, "latch") || is(f, "stack"))
}
/// `usesHexLidPockets(part)`.
pub fn uses_hex_lid_pockets(part: &Value) -> bool {
    any_boxlid(part, uses_hex_lid_magnets)
}
/// `usesBoxLidExtras(part)`.
pub fn uses_box_lid_extras(part: &Value) -> bool {
    any_boxlid(part, uses_lid_extras)
}
/// `usesBoxDoors(part)`.
pub fn uses_box_doors(part: &Value) -> bool {
    any_boxlid(part, |f| jv::is_str(f.get("lids"), "doors"))
}
/// `usesBoxCompartments(part)`: compartments or separate lids.
pub fn uses_box_compartments(part: &Value) -> bool {
    any_boxlid(part, |f| CELL_KEYS.iter().any(|k| f.get(*k).is_some()))
}
/// `corded(f)`: a seal that is a cord in a groove (not a printed ring).
pub fn corded(f: &Value) -> bool {
    is(f, "seal") && !is_gasket(f)
}
/// `latched(f)`.
pub fn latched(f: &Value) -> bool {
    is(f, "latch")
}
/// `screwOf(f)`: the screw fields with their starting values filled in.
pub fn screw_of(f: &Value) -> Value {
    let mut o = screw_defaults();
    for k in SCREW_KEYS {
        if let Some(v) = f.get(k) {
            jv::set(&mut o, k, v.clone());
        }
    }
    o
}
