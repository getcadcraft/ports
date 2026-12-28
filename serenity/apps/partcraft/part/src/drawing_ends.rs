//! drawing-ends.js (MW.1725, 0.17.0): how dimension lines and leaders end. Five kinds: arrow (the default), open, slash, dot, none.
//! The choice can be made at four levels, the first one set wins: the end of a dimension (end1, end2), the dimension (end), the sheet
//! (dimEnd / leaderEnd; sheet 1 keeps them on the drawing as s1DimEnd / s1LeaderEnd), the drawing (dimEnd / leaderEnd).

use crate::js;
use crate::jv;
use serde_json::{Map, Value};

type P2 = [f64; 2];

/// `END_KINDS`.
pub const END_KINDS: [&str; 5] = ["arrow", "open", "slash", "dot", "none"];
/// `S1_KEYS`: the keys a sheet's two choices have on the drawing for sheet 1.
pub const S1_KEYS: [(&str, &str); 2] = [("dimEnd", "s1DimEnd"), ("leaderEnd", "s1LeaderEnd")];

/// `isEnd(v)`.
pub fn is_end(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| END_KINDS.contains(&s))
}
fn first<'a>(list: &[Option<&'a Value>]) -> &'a str {
    list.iter().copied().find(|v| is_end(*v)).and_then(|v| v.and_then(Value::as_str)).unwrap_or("arrow")
}
/// `resolveEnd(own, dim, sheet, drawing)`: the kind of one end of a dimension.
pub fn resolve_end<'a>(own: Option<&'a Value>, dim: Option<&'a Value>, sheet: Option<&'a Value>, drawing: Option<&'a Value>) -> &'a str {
    first(&[own, dim.and_then(|d| d.get("end")), sheet.and_then(|d| d.get("dimEnd")), drawing.and_then(|d| d.get("dimEnd"))])
}
/// `resolveLeader(head, sheet, drawing)`: the kind of a leader's end.
pub fn resolve_leader<'a>(head: Option<&'a Value>, sheet: Option<&'a Value>, drawing: Option<&'a Value>) -> &'a str {
    first(&[head, sheet.and_then(|d| d.get("leaderEnd")), drawing.and_then(|d| d.get("leaderEnd"))])
}
/// `sheetEnds(drawing, sheetId)`: a sheet's own choices, read from the drawing → `{ dimEnd?, leaderEnd? }`.
pub fn sheet_ends(drawing: Option<&Value>, sheet_id: &str) -> Value {
    let s =
        if sheet_id == "s1" { None } else { jv::arr(drawing.and_then(|d| d.get("sheets"))).iter().find(|q| jv::s(q, "id") == sheet_id) };
    let mut out = Map::new();
    for (k, k1) in S1_KEYS {
        let v = match s {
            Some(s) => s.get(k),
            None if sheet_id == "s1" => drawing.and_then(|d| d.get(k1)),
            None => None,
        };
        if is_end(v) {
            if let Some(v) = v {
                out.insert(k.into(), v.clone());
            }
        }
    }
    Value::Object(out)
}
/// `needsTail(kind)`: does the dimension line go on past this end when the arrows come in from outside?
pub fn needs_tail(kind: &str) -> bool {
    kind == "arrow" || kind == "open"
}

const DOT_R: f64 = 0.6 / 3.0;
const TICK_HALF: f64 = 0.5;

/// One end: filled polygons and stroke segments.
#[derive(Clone, Debug, Default)]
pub struct EndShape {
    pub fills: Vec<Vec<P2>>,
    pub segs: Vec<[f64; 4]>,
}

/// `endShape(kind, at, dir, { L, w })`: one end. dir = the unit direction an arrow points (into `at`); L, w = the arrow's length and half width.
pub fn end_shape(kind: &str, at: P2, dir: P2, l: f64, w: f64) -> EndShape {
    let (x, y) = (at[0], at[1]);
    let (dx, dy) = (dir[0], dir[1]);
    let mut out = EndShape::default();
    let back = |side: f64| [x - dx * l - dy * w * side, y - dy * l + dx * w * side];
    if kind == "arrow" {
        out.fills.push(vec![[x, y], back(1.0), back(-1.0)]);
    } else if kind == "open" {
        for side in [1.0, -1.0] {
            let p = back(side);
            out.segs.push([p[0], p[1], x, y]);
        }
    } else if kind == "slash" {
        let h = l * TICK_HALF;
        let ux = (dx - dy) * std::f64::consts::FRAC_1_SQRT_2;
        let uy = (dx + dy) * std::f64::consts::FRAC_1_SQRT_2;
        let s = if ux + uy < -1e-9 || ((ux + uy).abs() <= 1e-9 && ux < 0.0) { -h } else { h };
        out.segs.push([x - ux * s, y - uy * s, x + ux * s, y + uy * s]);
    } else if kind == "dot" {
        let r = l * DOT_R;
        let pi = std::f64::consts::PI;
        out.fills.push((0..12).map(|i| [x + r * js::cos(f64::from(i) * pi / 6.0), y + r * js::sin(f64::from(i) * pi / 6.0)]).collect());
    }
    out
}
/// `putEnd(fills, segs, kind, at, dir, size)`: `endShape` into the caller's lists.
pub fn put_end(fills: &mut Vec<Vec<P2>>, segs: &mut Vec<[f64; 4]>, kind: &str, at: P2, dir: P2, l: f64, w: f64) {
    let s = end_shape(kind, at, dir, l, w);
    fills.extend(s.fills);
    segs.extend(s.segs);
}

/// `usesDrawingEnds(d)`: does this drawing use any of the MW.1725 choices?
pub fn uses_drawing_ends(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    let t = |k: &str| jv::truthy(d.get(k));
    t("dimEnd")
        || t("leaderEnd")
        || t("s1DimEnd")
        || t("s1LeaderEnd")
        || jv::arr(d.get("sheets")).iter().any(|s| jv::truthy(s.get("dimEnd")) || jv::truthy(s.get("leaderEnd")))
        || jv::arr(d.get("dims")).iter().any(|m| jv::truthy(m.get("end")) || jv::truthy(m.get("end1")) || jv::truthy(m.get("end2")))
        || jv::arr(d.get("items")).iter().any(|q| {
            jv::s(q, "kind") == "leader"
                && !jv::is_str(q.get("head"), "arrow")
                && !jv::is_str(q.get("head"), "dot")
                && !jv::is_str(q.get("head"), "none")
        })
        || jv::arr(d.get("notes")).iter().any(|n| n.get("head").is_some())
}
