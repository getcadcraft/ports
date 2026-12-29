//! shapes-shelf-resize.js (0.17.0; 0.16 MW.1265, MW.1438, MW.1691) — the standalone functions of the module that makes a studded
//! brick again when it is scaled or a size is typed: [`linear_same`], [`unscaled`], [`box_through`], [`whole_line`],
//! [`whole_say`], [`worked_out`], and the paint that follows a face to the shape made again ([`side_key`], [`carry_paint`],
//! [`same_paint`]).
//!
//! Not here (they stand on code the Rust tree does not have): `wholeShape`, `remake`, `wholeScale`, `wholeType`, `holders`,
//! `groupScope`, `bricksUnder`, `groupScale`, `studBricks`, `asMade`, `fitAll` need the recipe record of a mesh definition
//! (`Def.shape`), the 0.16 studded brick recipe (shapes-shelf-stud.js) with `wholeSizes` / `wholeScaled` from shapes-shelf.js
//! (the Rust shelf is the 0.14 one), and `model.lockOf`.

use crate::def::Def;
use crate::js;
use crate::mesh_ws::Mesh;
use crate::model_extra::is_stacked;
use crate::vec::{BBox, M4, apply};

/// `linearSame(a, b)`: do two matrices have the same linear part (to 1e-9, relative above 1)?
pub fn linear_same(a: &M4, b: &M4) -> bool {
    [0usize, 1, 2, 4, 5, 6, 8, 9, 10].iter().all(|&k| (a[k] - b[k]).abs() <= 1e-9 * js::max(1.0, a[k].abs()))
}

/// `unscaled(M)`: the placement matrix with its axes at length 1, and the lengths they had (a zero length counts as 1).
pub fn unscaled(m: &M4) -> (M4, [f64; 3]) {
    let mut out = *m;
    let len: [f64; 3] = std::array::from_fn(|j| js::or(js::hypot3(m[4 * j], m[4 * j + 1], m[4 * j + 2]), 1.0));
    for j in 0..3 {
        for i in 0..3 {
            out[4 * j + i] = m[4 * j + i] / len[j];
        }
    }
    (out, len)
}

/// `boxThrough(m, b)`: the box that holds the eight corners of box `b` moved by `m`.
pub fn box_through(m: &M4, b: &BBox) -> BBox {
    let mut out = BBox { min: [f64::INFINITY; 3], max: [f64::NEG_INFINITY; 3] };
    for k in 0..8u32 {
        let corner: [f64; 3] = std::array::from_fn(|i| if (k >> i) & 1 == 1 { b.max[i] } else { b.min[i] });
        let p = apply(m, corner);
        for i in 0..3 {
            out.min[i] = js::min(out.min[i], p[i]);
            out.max[i] = js::max(out.max[i], p[i]);
        }
    }
    out
}

/// What the JS definition has that the Rust `Def` does not hold: the `drawing` and `made` records being present, and a mesh
/// definition's `mods` array being non-empty (`Def.mods` is the group stack, which `is_stacked` tests).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WorkedFlags {
    pub drawing: bool,
    pub made: bool,
    pub mesh_mods: bool,
}

/// `workedOut(d)`: is the definition calculated from settings or edited in a way a scale must not go into?
pub fn worked_out(d: &Def, extra: WorkedFlags) -> bool {
    d.dyn_.is_some() || is_stacked(d) || extra.mesh_mods || !d.cuts.is_empty() || extra.drawing || extra.made || d.stands.is_some()
}

/// The sizes of a studded brick `wholeLine` reads: `plates` is `None` for the pieces (holes, underside, studs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StudSizes {
    pub nx: f64,
    pub ny: f64,
    pub plates: Option<f64>,
}

/// `fill(text, vars)`: `{name}` replaced by its value.
pub fn fill(text: &str, vars: &[(&str, String)]) -> String {
    let mut out = text.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// `wholeLine(sizes, t)`: the status line for a remade brick. `t(key, vars)` is the language file's text, `sh_word` the shelf's
/// own (`shWord`: the language file's string when it has one, else the English of shapes-shelf-words.js).
pub fn whole_line(
    sizes: &StudSizes,
    t: &dyn Fn(&str, &[(&str, String)]) -> String,
    sh_word: &dyn Fn(&str, &[(&str, String)]) -> String,
) -> String {
    let across = ("across", js::num_str(sizes.nx));
    let along = ("along", js::num_str(sizes.ny));
    match sizes.plates {
        None => sh_word("sh.stud.made-pieces", &[across, along]),
        Some(n) => t("sh.stud.made", &[across, along, ("n", js::num_str(n))]),
    }
}

/// One result of a scale: `{made}`, `{plain: true}`, `{group: true, ...}` or `{left, why}`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WholeResult {
    pub made: Option<StudSizes>,
    pub plain: bool,
    pub group: bool,
    /// bricks left stretched, and why: `"copies"` or `"worked"`
    pub left: Option<(f64, &'static str)>,
}

/// `wholeSay(results, t)`: the status line after a scale. `None` where the JS throws (no results at all).
pub fn whole_say(
    results: &[WholeResult],
    t: &dyn Fn(&str, &[(&str, String)]) -> String,
    sh_word: &dyn Fn(&str, &[(&str, String)]) -> String,
) -> Option<String> {
    let left_of = |q: &WholeResult| q.left.filter(|(n, _)| js::truthy(*n));
    if !results.iter().any(|q| q.group || left_of(q).is_some()) {
        let q = results.last()?;
        return Some(match &q.made {
            Some(m) => whole_line(m, t, sh_word),
            None => t("sh.stud.plain", &[]),
        });
    }
    let made = results.iter().filter(|q| q.group && q.made.is_some()).count();
    let mut out: Vec<String> = Vec::new();
    if made > 0 {
        out.push(t("sh.stud.group", &[("n", made.to_string())]));
    }
    if results.iter().any(|q| q.plain) {
        out.push(t("sh.stud.plain", &[]));
    }
    for q in results {
        if let Some((n, why)) = left_of(q) {
            out.push(t(if why == "copies" { "sh.stud.copies" } else { "sh.stud.worked" }, &[("n", js::num_str(n))]));
        }
    }
    Some(out.join(" "))
}

/// `sideKey(mesh, f, box, n)`: which side of a mesh a face is on: the way it looks, and whether it lies on the outside of the
/// box. → (key, area); a face that looks no way along an axis is `"round"`.
pub fn side_key(mesh: &Mesh, f: i32, bx: &BBox) -> (String, f64) {
    let n = mesh.face_normal_raw(f);
    let l = js::or(js::hypot3(n[0], n[1], n[2]), 1.0);
    let axis = (0..3).find(|&i| n[i].abs() / l > 0.999);
    let Some(a) = axis else { return ("round".to_string(), l) };
    let up = n[a] > 0.0;
    let edge = if up { bx.max[a] } else { bx.min[a] };
    let at = mesh.face_verts(f).first().map_or(f64::NAN, |v| mesh.pos(*v)[a]);
    (format!("{}{}{}", a, if up { "+" } else { "-" }, if (at - edge).abs() < 1e-9 { "out" } else { "in" }), l)
}

fn bounds_box(m: &Mesh) -> BBox {
    m.bounds().map_or(BBox { min: [0.0; 3], max: [0.0; 3] }, |b| BBox { min: b.min, max: b.max })
}

/// `carryPaint(from, to)`: paint follows the side it was on: a side mostly of one paint keeps it on the shape made again.
pub fn carry_paint(from: &Mesh, to: &mut Mesh) {
    if from.paints.is_empty() {
        return;
    }
    let (fb, tb) = (bounds_box(from), bounds_box(to));
    // side → (paint → area), both in insertion order as the JS Maps are
    let mut sides: Vec<(String, Vec<(Option<String>, f64)>)> = Vec::new();
    for f in 0..from.nf as i32 {
        if from.face_dead(f) {
            continue;
        }
        let (key, area) = side_key(from, f, &fb);
        let p = from.face_paint(f);
        let si = match sides.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                sides.push((key, Vec::new()));
                sides.len() - 1
            }
        };
        let s = &mut sides[si].1;
        match s.iter_mut().find(|(q, _)| *q == p) {
            Some(e) => e.1 += area,
            None => s.push((p, area)),
        }
    }
    let mut pick: Vec<(String, String)> = Vec::new();
    for (key, s) in &sides {
        let mut sorted = s.clone();
        js::sort_by(&mut sorted, |a, b| b.1 - a.1);
        let total: f64 = s.iter().fold(0.0, |a, e| a + e.1);
        if let Some((Some(p), area)) = sorted.first() {
            if *area >= total / 2.0 {
                pick.push((key.clone(), p.clone()));
            }
        }
    }
    if pick.is_empty() {
        return;
    }
    for f in 0..to.nf as i32 {
        if to.face_dead(f) {
            continue;
        }
        let (key, _) = side_key(to, f, &tb);
        if let Some((_, p)) = pick.iter().find(|(k, _)| *k == key) {
            if let Ok(i) = to.paint_index(p) {
                to.set_face_mat(f, i);
            }
        }
    }
}

/// `samePaint(from, to)`: a change of fit keeps the faces, so each face keeps its own paint; with other faces, paint goes by
/// side as in a resize.
pub fn same_paint(from: &Mesh, to: &mut Mesh) {
    if from.nf != to.nf {
        carry_paint(from, to);
        return;
    }
    for f in 0..from.nf as i32 {
        if from.face_dead(f) {
            continue;
        }
        if let Some(p) = from.face_paint(f) {
            if let Ok(i) = to.paint_index(&p) {
                to.set_face_mat(f, i);
            }
        }
    }
}
