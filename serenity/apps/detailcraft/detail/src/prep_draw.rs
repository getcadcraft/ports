//! prep-draw.js — FX.1153 / FX.1154: what a plate's shop drawing and an assembly drawing say about edge preparations and cone holes. No DOM.
//! It only adds display-list items (the callers' `T` text, `P` polyline and `C` circle) and note lines; the numbers come from prep.rs. A part is its JSON
//! (the profile as its record, `preps`, `holes`, `endBevels`, `length`), as prep.rs reads it.

use crate::i18n::{F, t, t0};
use crate::js::{hypot, max, min, num_to_string, round};
use crate::prep::{cone_depth, cone_mark, cone_text, part_cones, part_preps, prep_mark, prep_text};
use crate::sheet_units::tenth_text;
use serde_json::{Value, json};

/// The drawing options of an item: `w` line width, `dash`, `closed`, `bold`, `align`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opts {
    pub w: Option<f64>,
    pub dash: Option<[f64; 2]>,
    pub closed: bool,
    pub bold: bool,
    pub align: Option<&'static str>,
}
/// `T(text, x, y, height, opts)`.
pub type TextFn<'a> = &'a mut dyn FnMut(&str, f64, f64, f64, Opts);
/// `P(points, opts)`.
pub type LineFn<'a> = &'a mut dyn FnMut(&[[f64; 2]], Opts);
/// `C(center, r, opts)`.
pub type CircleFn<'a> = &'a mut dyn FnMut([f64; 2], f64, Opts);

fn f1(v: f64) -> String {
    num_to_string(round(v * 10.0) / 10.0 + 0.0)
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn mark_value(mark: &str) -> Value {
    Value::from(mark)
}
fn pt(v: &Value) -> [f64; 2] {
    [num(&v[0]), num(&v[1])]
}

/// `edgeMarks`: a dashed line inside each prepared edge with a leader and the mark, in the face view. `ex(x)` and `ey(y)` give paper mm.
pub fn edge_marks(part: &Value, mark: &str, ex: &dyn Fn(f64) -> f64, ey: &dyn Fn(f64) -> f64, tx: TextFn, p: LineFn) {
    let mv = mark_value(mark);
    for g in part_preps(part) {
        let (ga, gb) = (pt(&g["a"]), pt(&g["b"]));
        let a = [ex(ga[0]), ey(ga[1])];
        let b = [ex(gb[0]), ey(gb[1])];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let hy = hypot(dx, dy);
        let len = if hy == 0.0 || hy.is_nan() { 1.0 } else { hy };
        let n = [dy / len, -dx / len]; // outward for a counter-clockwise contour
        let off = |q: [f64; 2], d: f64| [q[0] - n[0] * d, q[1] - n[1] * d];
        p(&[off(a, 1.3), off(b, 1.3)], Opts { w: Some(0.18), dash: Some([1.5, 1.0]), ..Opts::default() });
        let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let q = [mid[0] - n[0] * 3.2, mid[1] - n[1] * 3.2]; // the mark sits inside the plate, under the dashed line
        let shift = if n[0] < -0.3 {
            0.6
        } else if n[0] > 0.3 {
            -0.6
        } else {
            0.0
        };
        let align = if n[0] < -0.3 {
            "left"
        } else if n[0] > 0.3 {
            "right"
        } else {
            "center"
        };
        tx(&prep_mark(Some(&mv), num(&g["n"])), q[0] + shift, q[1] - 0.7, 2.0, Opts { bold: true, align: Some(align), ..Opts::default() });
    }
}

/// `coneMarks`: the large circle of every cone hole in the face view. `rs` = paper mm per model mm across the hole (the view's scale).
pub fn cone_marks(part: &Value, mark: &str, ex: &dyn Fn(f64) -> f64, ey: &dyn Fn(f64) -> f64, rs: f64, c: CircleFn, tx: TextFn) {
    let mv = mark_value(mark);
    for h in part_cones(part) {
        let face = h["face"].as_str().unwrap_or("");
        if face != "plate" && face != "web" {
            continue; // drawn where the hole itself is drawn as a circle
        }
        let r = max(0.9, num(&h["cone"]["D"]) / 2.0 * rs);
        let (x, y) = (ex(num(&h["x"])), ey(num(&h["y"])));
        let far = h["cone"]["side"].as_str() == Some("far");
        c(
            [x, y],
            r,
            if far { Opts { w: Some(0.2), dash: Some([1.5, 1.0]), ..Opts::default() } } else { Opts { w: Some(0.25), ..Opts::default() } },
        );
        tx(&cone_mark(Some(&mv), num(&h["n"])), x + r + 1.0, y + r * 0.6, 1.8, Opts { bold: true, ..Opts::default() });
    }
}

/// `coneLines(part)`: hole schedule lines for cone holes, counted by diameter.
pub fn cone_lines(part: &Value) -> Vec<String> {
    let mut groups: Vec<(String, usize, f64, f64, f64, String)> = Vec::new();
    for h in part_cones(part) {
        let (d, dd, angle) = (num(&h["d"]), num(&h["cone"]["D"]), num(&h["cone"]["angle"]));
        let side = h["cone"]["side"].as_str().unwrap_or("undefined").to_string();
        let key = [num_to_string(d), num_to_string(dd), num_to_string(angle), side.clone()].join("|");
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.1 += 1,
            None => groups.push((key, 1, d, dd, angle, side)),
        }
    }
    groups
        .into_iter()
        .map(|(_, n, d, dd, angle, side)| {
            t(
                "shopdwg.cone.group",
                &[
                    ("n", F::N(n as f64)),
                    ("d", F::from(tenth_text(d).as_str())),
                    ("D", F::from(tenth_text(dd).as_str())),
                    ("angle", F::from(f1(angle).as_str())),
                    ("depth", F::from(tenth_text(cone_depth(d, &json!({ "D": dd, "angle": angle }))).as_str())),
                    ("side", F::from(t0(&format!("prep.side.{side}")).as_str())),
                ],
            )
        })
        .collect()
}

/// The groove sketch of one preparation: the plate's edge in section, plate to the right, near face up. Origin (x, y) = the edge at the plate's middle.
fn sketch(g: &Value, x: f64, y: f64, tx: TextFn, p: LineFn) -> f64 {
    let tk = num(&g["tk"]);
    let geo = &g["geo"];
    let two = geo["two"].as_bool().unwrap_or(false);
    let (run, depth, land) = (num(&geo["run"]), num(&geo["depth"]), num(&geo["land"]));
    let sc = min(min(15.0 / tk, 2.5), 22.0 / (run + 6.0));
    let w = run + 6.0;
    let near = g["side"].as_str() != Some("far");
    let (xx, yy) = (|v: f64| x + v * sc, |v: f64| y + v * sc);
    let h = tk / 2.0;
    let pts: Vec<[f64; 2]> = if two {
        vec![[0.0, -h + depth], [0.0, h - depth], [run, h], [w, h], [w, -h], [run, -h]]
    } else if near {
        vec![[0.0, -h], [0.0, -h + land], [run, h], [w, h], [w, -h]]
    } else {
        vec![[0.0, h], [0.0, h - land], [run, -h], [w, -h], [w, h]]
    };
    let mapped: Vec<[f64; 2]> = pts.iter().map(|q| [xx(q[0]), yy(q[1])]).collect();
    p(&mapped, Opts { w: Some(0.4), closed: true, ..Opts::default() });
    let gap = num(&g["gap"]);
    if gap > 0.0 {
        p(&[[xx(-gap), yy(-h)], [xx(-gap), yy(h)]], Opts { w: Some(0.15), dash: Some([1.5, 1.0]), ..Opts::default() });
        tx(
            &t("shopdwg.prep.gap", &[("gap", F::from(tenth_text(gap).as_str()))]),
            xx(-gap) - 0.8,
            yy(-h) - 3.2,
            1.8,
            Opts { align: Some("right"), ..Opts::default() },
        );
    }
    let up = near || two;
    tx(
        &t("shopdwg.prep.angle", &[("angle", F::from(f1(num(&g["angle"])).as_str()))]),
        xx(run) + 1.0,
        yy(if up { h } else { -h }) + if up { 1.2 } else { -3.0 },
        1.8,
        Opts::default(),
    );
    tx(&t("shopdwg.prep.land", &[("land", F::from(tenth_text(land).as_str()))]), xx(w) + 1.2, yy(0.0) - 0.6, 1.8, Opts::default());
    max(tk * sc, 12.0)
}

/// `endBevelRows(part)`: a member's ends whose flanges a connection's groove weld has beveled (build.js endBevels): a row each.
pub fn end_bevel_rows(part: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for e in ["start", "end"] {
        let g = &part["endBevels"][e];
        if !crate::js::truthy(Some(g)) {
            continue;
        }
        let depth = if crate::js::truthy(g.get("depth")) {
            t("shopdwg.bevel.depth", &[("s", F::from(tenth_text(num(&g["depth"])).as_str()))])
        } else {
            String::new()
        };
        let text = if crate::js::truthy(g.get("angle")) {
            let key = if g["double"].as_bool().unwrap_or(false) { "shopdwg.bevel.double" } else { "shopdwg.bevel.single" };
            t(key, &[("angle", F::from(f1(num(&g["angle"])).as_str())), ("depth", F::from(depth.as_str()))])
        } else {
            t0("shopdwg.bevel.wps")
        };
        let x = if e == "start" { 0.0 } else { num(&part["length"]) };
        out.push(t("shopdwg.bevel.row", &[("x", F::from(tenth_text(x).as_str())), ("text", F::from(text.as_str()))]));
    }
    out
}

/// `prepBlockHeight(part)`: how tall the block is, in paper mm (so a sheet can put it above its title block).
pub fn prep_block_height(part: &Value) -> f64 {
    let (np, nc) = (part_preps(part).len(), part_cones(part).len());
    let n = np + nc;
    if n == 0 { 0.0 } else { 4.5 + max(if np > 0 { 30.0 } else { 0.0 }, 3.6 * (n as f64 + 1.0)) }
}

/// `prepBlock({ part, mark, T, P, x, y, minY })`: heading, the sketch of the first preparation, a row for each preparation and each cone hole. → the y under
/// it. Stops above `min_y` (the JS default is 14).
pub fn prep_block(part: &Value, mark: &str, tx: TextFn, p: LineFn, x: f64, y: f64, min_y: f64) -> f64 {
    let mv = mark_value(mark);
    let (preps, cones) = (part_preps(part), part_cones(part));
    if preps.is_empty() && cones.is_empty() {
        return y;
    }
    tx(&t0("shopdwg.prep.title"), x, y, 2.8, Opts { bold: true, ..Opts::default() });
    let mut ty = y - 4.5;
    let mut tcol = x;
    if let Some(g0) = preps.first() {
        let hh = sketch(g0, x + 24.0, ty - 9.0, tx, p);
        tcol = x + 62.0;
        tx(
            &t("shopdwg.prep.sketch", &[("mark", F::from(prep_mark(Some(&mv), num(&g0["n"])).as_str()))]),
            x + 24.0,
            ty - 9.0 - hh / 2.0 - 4.5,
            1.8,
            Opts::default(),
        );
    }
    let mut rows: Vec<String> = preps
        .iter()
        .map(|g| {
            t(
                "shopdwg.prep.row",
                &[
                    ("mark", F::from(prep_mark(Some(&mv), num(&g["n"])).as_str())),
                    ("edge", F::N(num(&g["edge"]) + 1.0)),
                    ("len", F::from(tenth_text(num(&g["len"])).as_str())),
                    ("text", F::from(prep_text(g).as_str())),
                ],
            )
        })
        .collect();
    rows.extend(cones.iter().map(|h| {
        t(
            "shopdwg.cone.row",
            &[
                ("mark", F::from(cone_mark(Some(&mv), num(&h["n"])).as_str())),
                ("text", F::from(cone_text(num(&h["d"]), &h["cone"]).as_str())),
            ],
        )
    }));
    let mut shown = 0usize;
    for r in &rows {
        if ty - 3.6 < min_y {
            break;
        }
        ty -= 3.6;
        tx(r, tcol, ty, 2.0, Opts::default());
        shown += 1;
    }
    if shown < rows.len() {
        ty -= 3.6;
        tx(&t("shopdwg.prep.more", &[("n", F::N((rows.len() - shown) as f64))]), tcol, ty, 2.0, Opts::default());
    }
    min(ty, y - 4.5 - if preps.is_empty() { 0.0 } else { 28.0 })
}

/// `assemblyNotes(parts)`: note lines for an assembly drawing: every part of the assembly with a preparation or cone hole. parts = (part JSON, mark).
pub fn assembly_notes(parts: &[(Value, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (part, mark) in parts {
        let mv = mark_value(mark);
        for g in part_preps(part) {
            out.push(t(
                "sheet.prep",
                &[
                    ("mark", F::from(prep_mark(Some(&mv), num(&g["n"])).as_str())),
                    ("part", F::from(mark.as_str())),
                    ("edge", F::N(num(&g["edge"]) + 1.0)),
                    ("text", F::from(prep_text(&g).as_str())),
                ],
            ));
        }
        for h in part_cones(part) {
            out.push(t(
                "sheet.cone",
                &[
                    ("mark", F::from(cone_mark(Some(&mv), num(&h["n"])).as_str())),
                    ("part", F::from(mark.as_str())),
                    ("text", F::from(cone_text(num(&h["d"]), &h["cone"]).as_str())),
                ],
            ));
        }
        for text in end_bevel_rows(part) {
            out.push(t("sheet.bevel", &[("part", F::from(mark.as_str())), ("text", F::from(text.as_str()))]));
        }
    }
    out
}
