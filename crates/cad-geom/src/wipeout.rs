//! wipeout.js (CadCraft 0.14.0, MW.337): wipeouts — the rules. The WIPEOUT command is cc-engine's `cmd::wipeout`.
//!
//! A wipeout is a closed polyline marked `wipeout: true` (a polygon in drawing units): in the reference it hides what
//! is under it in its draw order, on the screen, in plots and in PDF. Everything a polyline does (move, copy, rotate,
//! scale, mirror, erase, layers, grips) works on it as it is. Its sides are straight: a curved polyline is turned
//! into short straight sides ([`flatten`]), as a file's wipeout is.
//!
//! The frame setting is the drawing's `meta.wipeframe`, the file's own wipeout frame variable:
//! `0` hidden · `1` shown and plotted (the default, not stored) · `2` shown, not plotted.
//!
//! Ported function for function: [`is_wipeout`], [`frame_mode`], [`frame_shows`], [`set_wipe_frame`], [`flatten`],
//! [`loop_of`] and [`to_file`] (the file's form: lower-left corner, the box's sides, a 1 × 1 pixel grid, the outline
//! in that grid).

use cc_cad::entity::{Entity, Obj, Vertex};
use cc_cad::{Doc, DocError, js, num};
use cc_geom::P2;
use serde_json::Value;

use crate::geom::PI;
use crate::jsmath::JsMath;

/// `WIPE_FRAME_DEFAULT`: frames shown and plotted.
pub const WIPE_FRAME_DEFAULT: u8 = 1;

/// `isWipeout(e)`: a polyline whose `wipeout` is exactly `true`.
pub fn is_wipeout(e: &Entity) -> bool {
    e.typ() == "poly" && e.get("wipeout") == Some(&Value::Bool(true))
}

/// `m === 0 || m === 2 ? m : WIPE_FRAME_DEFAULT` for a stored value (a number only: the text "0" is not 0).
fn mode_of(v: Option<&Value>) -> u8 {
    let m = v.and_then(Value::as_f64);
    if m == Some(0.0) {
        0
    } else if m == Some(2.0) {
        2
    } else {
        WIPE_FRAME_DEFAULT
    }
}

/// `frameMode(doc)` → 0 | 1 | 2.
pub fn frame_mode(doc: &Doc) -> u8 {
    mode_of(doc.meta.get("wipeframe"))
}

/// `frameShows(mode, plot)`: is the frame drawn on `plot` (true: on paper; false: on the screen)?
pub fn frame_shows(mode: u8, plot: bool) -> bool {
    if plot { mode == 1 } else { mode != 0 }
}

/// `setWipeFrame(doc, mode, label)`: one undo step; `false` when nothing changed. Any mode but 0 and 2 is the default,
/// which is stored as null (the reference's `setMeta({ wipeframe: null })`).
pub fn set_wipe_frame(doc: &mut Doc, mode: u8, label: &str) -> Result<bool, DocError> {
    let m = if mode == 0 || mode == 2 { mode } else { WIPE_FRAME_DEFAULT };
    if frame_mode(doc) == m {
        return Ok(false);
    }
    let mut patch = Obj::new();
    patch.insert("wipeframe".into(), if m == WIPE_FRAME_DEFAULT { Value::Null } else { num(f64::from(m)) });
    doc.change(label, |d| d.set_meta(&patch))?;
    Ok(true)
}

/// `flatten(pts, closed)`: straight corners for a polyline's points. Each arc side (bulge b) becomes short chords, at
/// most 7.5 degrees each and never fewer than two; a side of no length stays one corner. An arc's sweep is under a
/// full turn, so a side adds at most 47 corners.
pub fn flatten(pts: &[Vertex], closed: bool) -> Vec<P2> {
    let n = pts.len();
    let mut out: Vec<P2> = Vec::with_capacity(n);
    for (i, a) in pts.iter().enumerate() {
        out.push(P2::new(a.x, a.y));
        let b = a.bulge();
        let last = i.saturating_add(1) == n;
        if b == 0.0 || (last && !closed) {
            continue;
        }
        let Some(c) = pts.get(if last { 0 } else { i.saturating_add(1) }) else { continue };
        let th = 4.0 * b.jatan(); // the arc's included angle, counter-clockwise positive
        let (dx, dy) = (c.x - a.x, c.y - a.y);
        let d = js::hypot(dx, dy);
        if !(d > 0.0) {
            continue;
        }
        let off = (d / 2.0) * ((1.0 - b * b) / (2.0 * b)); // the centre, to the left of the chord for a counter-clockwise arc
        let cx = (a.x + c.x) / 2.0 - off * (dy / d);
        let cy = (a.y + c.y) / 2.0 + off * (dx / d);
        let r = js::hypot(a.x - cx, a.y - cy);
        let a0 = (a.y - cy).jatan2(a.x - cx);
        let steps = js::max(2.0, (th.abs() / (PI / 24.0)).ceil());
        let mut k = 1.0;
        while k < steps {
            let t = a0 + th * (k / steps);
            out.push(P2::new(cx + r * t.jcos(), cy + r * t.jsin()));
            k += 1.0;
        }
    }
    out
}

/// `loopOf(pts)` → `[x, y, x, y, …]`: a ring for the fill.
pub fn loop_of(pts: &[P2]) -> Vec<f64> {
    let mut l = Vec::with_capacity(pts.len().saturating_mul(2));
    for p in pts {
        l.push(p.x);
        l.push(p.y);
    }
    l
}

/// What `toFile` gives: a file's wipeout.
#[derive(Clone, Debug, PartialEq)]
pub struct WipeFile {
    /// the lower-left corner of the outline's box
    pub insert: P2,
    /// the box's sides: along x and along y
    pub u: P2,
    pub v: P2,
    /// the pixel grid: 1 × 1
    pub size: P2,
    /// the outline in that grid (-0.5 … 0.5, y down), the first corner repeated at the end
    pub clip: Vec<P2>,
}

/// `toFile(pts)`: the file's form of an outline. A box with no width or no height takes 1 for that side. None for no
/// points at all (the reference has no outline to give then).
pub fn to_file(pts: &[P2]) -> Option<WipeFile> {
    let first = pts.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in pts {
        x0 = js::min(x0, p.x);
        y0 = js::min(y0, p.y);
        x1 = js::max(x1, p.x);
        y1 = js::max(y1, p.y);
    }
    let w = if x1 - x0 > 0.0 { x1 - x0 } else { 1.0 };
    let h = if y1 - y0 > 0.0 { y1 - y0 } else { 1.0 };
    let q = |p: &P2| P2::new((p.x - x0) / w - 0.5, 0.5 - (p.y - y0) / h);
    let mut clip: Vec<P2> = pts.iter().map(q).collect();
    clip.push(q(first));
    Some(WipeFile { insert: P2::new(x0, y0), u: P2::new(w, 0.0), v: P2::new(0.0, h), size: P2::new(1.0, 1.0), clip })
}

#[cfg(test)]
mod tests {
    //! Expected values: the 0.14.0 `wipeout.js` run under node on the same inputs (the reference has no Node test for
    //! this module, only a browser one).
    use super::*;
    use serde_json::json;

    fn v(x: f64, y: f64, b: f64) -> Vertex {
        Vertex::new(x, y, b)
    }
    fn close(p: P2, x: f64, y: f64) -> bool {
        (p.x - x).abs() < 1e-12 && (p.y - y).abs() < 1e-12
    }

    #[test]
    fn a_half_circle_side_becomes_twenty_four_chords() {
        // a square whose second side bulges by 1 (a half circle): 4 corners + 23 on the arc
        let sq = [v(0.0, 0.0, 0.0), v(10.0, 0.0, 1.0), Vertex { x: 10.0, y: 10.0, b: None, extra: Obj::new() }, v(0.0, 10.0, 0.0)];
        let f = flatten(&sq, true);
        assert_eq!(f.len(), 27);
        assert!(close(f[0], 0.0, 0.0) && close(f[1], 10.0, 0.0));
        assert!(close(f[2], 10.652_630_961_100_26, 0.042_775_693_130_947_98), "{:?}", f[2]);
        assert!(close(f[3], 11.294_095_225_512_603, 0.170_370_868_554_658_55), "{:?}", f[3]);
        assert!(close(f[12], 14.957_224_306_869_051, 4.347_369_038_899_742), "{:?}", f[12]);
        assert!(close(f[25], 10.0, 10.0) && close(f[26], 0.0, 10.0));
    }

    #[test]
    fn the_last_side_bulges_only_when_closed() {
        let tri = [
            Vertex { x: 0.0, y: 0.0, b: None, extra: Obj::new() },
            Vertex { x: 4.0, y: 0.0, b: None, extra: Obj::new() },
            v(4.0, 3.0, -0.5),
        ];
        let closed = flatten(&tri, true);
        assert_eq!(closed.len(), 17);
        assert!(close(closed[3], 3.976_144_955_819_190_6, 2.614_610_634_556_18), "{:?}", closed[3]);
        assert!(close(closed[5], 3.787_484_244_472_208, 1.867_277_383_601_284_6), "{:?}", closed[5]);
        let open = flatten(&tri, false);
        assert_eq!(open, vec![P2::new(0.0, 0.0), P2::new(4.0, 0.0), P2::new(4.0, 3.0)]);
    }

    #[test]
    fn a_slight_arc_still_gets_two_chords_and_a_side_of_no_length_none() {
        let small = flatten(&[v(0.0, 0.0, 0.01), v(2.0, 0.0, 0.0)], false);
        assert_eq!(small.len(), 3);
        assert!(close(small[1], 0.999_999_999_999_992, -0.010_000_000_000_005_116), "{:?}", small[1]);
        let zero = flatten(&[v(1.0, 1.0, 1.0), v(1.0, 1.0, 0.0), v(5.0, 5.0, 0.0)], true);
        assert_eq!(zero, vec![P2::new(1.0, 1.0), P2::new(1.0, 1.0), P2::new(5.0, 5.0)]);
        assert!(flatten(&[], true).is_empty());
        // a bulge that is not a number is no bulge (`a.b || 0`); an endless one is bounded at 48 steps
        assert_eq!(flatten(&[v(0.0, 0.0, f64::NAN), v(1.0, 0.0, 0.0)], true).len(), 2);
        assert_eq!(flatten(&[v(0.0, 0.0, f64::INFINITY), v(1.0, 0.0, 0.0)], false).len(), 49);
    }

    #[test]
    fn the_ring_and_the_files_form() {
        assert_eq!(loop_of(&[P2::new(1.0, 2.0), P2::new(3.0, 4.0)]), vec![1.0, 2.0, 3.0, 4.0]);
        let f = to_file(&[P2::new(2.0, 1.0), P2::new(6.0, 1.0), P2::new(6.0, 3.0), P2::new(2.0, 3.0)]).expect("an outline");
        assert_eq!((f.insert, f.u, f.v, f.size), (P2::new(2.0, 1.0), P2::new(4.0, 0.0), P2::new(0.0, 2.0), P2::new(1.0, 1.0)));
        assert_eq!(f.clip, vec![P2::new(-0.5, 0.5), P2::new(0.5, 0.5), P2::new(0.5, -0.5), P2::new(-0.5, -0.5), P2::new(-0.5, 0.5)]);
        let t = to_file(&[P2::new(0.0, 0.0), P2::new(4.0, 0.0), P2::new(1.0, 8.0)]).expect("an outline");
        assert_eq!(t.clip, vec![P2::new(-0.5, 0.5), P2::new(0.5, 0.5), P2::new(-0.25, -0.5), P2::new(-0.5, 0.5)]);
        // a box with no height takes 1 for it
        let flat = to_file(&[P2::new(0.0, 5.0), P2::new(4.0, 5.0), P2::new(2.0, 5.0)]).expect("an outline");
        assert_eq!((flat.insert, flat.u, flat.v), (P2::new(0.0, 5.0), P2::new(4.0, 0.0), P2::new(0.0, 1.0)));
        assert_eq!(flat.clip, vec![P2::new(-0.5, 0.5), P2::new(0.5, 0.5), P2::new(0.0, 0.5), P2::new(-0.5, 0.5)]);
        assert_eq!(to_file(&[]), None);
    }

    #[test]
    fn the_frame_setting_is_a_number_zero_or_two_else_the_default() {
        for (stored, want) in [
            (json!(null), 1),
            (json!(0), 0),
            (json!(1), 1),
            (json!(2), 2),
            (json!(3), 1),
            (json!("0"), 1),
            (json!("2"), 1),
            (json!(-0.0), 0),
            (json!(2.0), 2),
            (json!(true), 1),
        ] {
            let mut d = Doc::new();
            d.meta.insert("wipeframe".into(), stored.clone());
            assert_eq!(frame_mode(&d), want, "{stored}");
        }
        assert_eq!(frame_mode(&Doc::new()), 1);
        assert_eq!([frame_shows(0, false), frame_shows(0, true)], [false, false]);
        assert_eq!([frame_shows(1, false), frame_shows(1, true)], [true, true]);
        assert_eq!([frame_shows(2, false), frame_shows(2, true)], [true, false]);
    }

    #[test]
    fn only_a_polyline_marked_true_is_a_wipeout() {
        let e = |v: serde_json::Value| Entity::from_value(&v);
        let pts = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}, {"x": 1, "y": 1}]);
        assert!(is_wipeout(&e(json!({"type": "poly", "closed": true, "wipeout": true, "pts": pts}))));
        assert!(!is_wipeout(&e(json!({"type": "poly", "closed": true, "wipeout": 1, "pts": pts}))));
        assert!(!is_wipeout(&e(json!({"type": "poly", "closed": true, "pts": pts}))));
        assert!(!is_wipeout(&e(json!({"type": "line", "wipeout": true, "x1": 0, "y1": 0, "x2": 1, "y2": 0}))));
    }

    #[test]
    fn setting_the_frames_is_one_undo_step_and_nothing_when_it_is_the_same() {
        let mut d = Doc::new();
        let u0 = d.undo_stack.len();
        assert!(!set_wipe_frame(&mut d, 1, "WIPEOUT").expect("no change"));
        assert_eq!((d.undo_stack.len() - u0, d.meta.get("wipeframe")), (0, None));
        assert!(set_wipe_frame(&mut d, 0, "WIPEOUT").expect("changed"));
        assert_eq!((d.undo_stack.len() - u0, d.meta.get("wipeframe")), (1, Some(&json!(0))));
        assert_eq!(d.undo_stack.last().map(|s| s.label.as_str()), Some("WIPEOUT"));
        assert!(!set_wipe_frame(&mut d, 0, "WIPEOUT").expect("no change"));
        assert_eq!(d.undo_stack.len() - u0, 1);
        assert!(set_wipe_frame(&mut d, 2, "X").expect("changed"));
        assert_eq!((d.meta.get("wipeframe"), d.undo_stack.last().map(|s| s.label.as_str())), (Some(&json!(2)), Some("X")));
        // any other mode is the default, stored as null
        assert!(set_wipe_frame(&mut d, 7, "WIPEOUT").expect("changed"));
        assert_eq!((d.undo_stack.len() - u0, d.meta.get("wipeframe")), (3, Some(&Value::Null)));
        d.undo();
        assert_eq!((d.meta.get("wipeframe"), frame_mode(&d)), (Some(&json!(2)), 2));
    }
}
