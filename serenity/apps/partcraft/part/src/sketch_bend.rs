//! sketch-bend.js (0.17.0, MW.1262): bend a line into an arc by dragging it, or change an arc's bulge. The two end points
//! stay (same ids, so relations on them stay), and the curve keeps its id, so what names it still finds it. A curve that a
//! relation or dimension holds to its shape is not bent.
//!
//! Here: the smooth joins at a curve's ends, whether a curve may be re-shaped (with the reason in words), the arc a drag gives,
//! and the in-place bend of a line or arc. Not here: `bendPlan` and what it calls (the drag on a copy with the relations solved:
//! `planArc` / `planSpline` / `planEllipse` / `planFree`, `follow`, `attempt`, `holder`, `seed`, `givesWay`, `fitChange`,
//! `controlChange`): they need solver.js `solveSketch` with its `tight` option (MW.1441), which `solver.rs` does not have, and
//! the ellipse and conic curves of sketch.js (`ellipseOf`, `curveBS`).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::sketch::{self, Ent};
use serde_json::{Value, json};

const SMOOTH: [&str; 2] = ["tangent", "curvature"];
const BENDABLE: [&str; 4] = ["line", "arc", "spline", "ellipse"];

/// A smooth join at the end of a curve: the relation (its place in the sketch's list and the relation), the neighbor's id, the two end points.
#[derive(Clone, Debug)]
pub struct Join {
    pub index: usize,
    pub c: Value,
    pub other: String,
    pub mine: String,
    pub theirs: String,
}

/// `joinsOf(sk, id)`: the smooth joins at the ends of a curve (Tangent, Equal curvature).
pub fn joins_of(sk: &Value, id: &str) -> Vec<Join> {
    let mut out = Vec::new();
    let Some(e) = sketch::by_id(sk, id) else { return out };
    for (index, c) in sketch::constraints(sk).iter().enumerate() {
        let refs = jv::arr(c.get("refs"));
        let ty = c.get("type").and_then(Value::as_str).unwrap_or("");
        let names: Vec<String> = refs.iter().map(|r| js::str_of(Some(r))).collect();
        if !SMOOTH.contains(&ty) || names.len() != 2 || !names.iter().any(|r| r == id) {
            continue;
        }
        let Some(other_id) = names.iter().find(|r| r.as_str() != id) else { continue };
        let Some(other) = sketch::by_id(sk, other_id) else { continue };
        if let Some((mine, theirs)) = sketch::end_meet(sk, &e, &other) {
            out.push(Join { index, c: c.clone(), other: other_id.clone(), mine, theirs });
        }
    }
    out
}

/// `canBend(sk, id)`: { ok: true } or { ok: false, why (a sentence), rel? (the relation's id) }.
pub fn can_bend(sk: &Value, id: &str) -> Value {
    let e = sketch::by_id(sk, id);
    let no = |why: String, rel: Option<&Value>| match rel.filter(|r| jv::truthy(Some(r))) {
        Some(r) => json!({ "ok": false, "why": why, "rel": r }),
        None => json!({ "ok": false, "why": why }),
    };
    let ty = e.as_ref().map_or("", Ent::ty);
    if ty == "circle" {
        return no(t("ui.sketch.bend.circle", &[]), None);
    }
    let Some(e) = e.filter(|e| BENDABLE.contains(&e.ty()) && !jv::truthy(e.val("endless"))) else {
        return no(t("ui.sketch.bend.pick", &[]), None);
    };
    if jv::truthy(e.val("derived")) || jv::truthy(e.val("proj")) {
        return no(t("ui.sketch.bend.reference", &[]), None);
    }
    let line = ty == "line";
    let ends: Vec<String> =
        if line { vec![e.str("p1").to_string(), e.str("p2").to_string()] } else { vec![e.str("s").to_string(), e.str("e").to_string()] };
    let said = |c: &Value| {
        let key = if line {
            "ui.sketch.bend.held"
        } else if ty == "arc" {
            "ui.sketch.bend.held_arc"
        } else {
            "ui.sketch.bend.held_curve"
        };
        no(t(key, &[("relation", F::S(sketch::describe(c)))]), c.get("id"))
    };
    let smooth: Vec<usize> = joins_of(sk, id).iter().map(|j| j.index).collect();
    let names = |c: &Value| -> Vec<String> { jv::arr(c.get("refs")).iter().map(|r| js::str_of(Some(r))).collect() };
    for (i, c) in sketch::constraints(sk).iter().enumerate() {
        if smooth.contains(&i) {
            continue;
        }
        let refs = names(c);
        let cty = c.get("type").and_then(Value::as_str).unwrap_or("");
        let on_it = refs.iter().any(|r| r == id);
        if ty == "spline" || ty == "ellipse" {
            if cty == "fix" && on_it {
                return said(c);
            }
            continue;
        }
        if on_it {
            return said(c);
        }
        if line && (cty == "horizontal" || cty == "vertical") && refs.len() == 2 && ends.iter().all(|p| refs.contains(p)) {
            return said(c);
        }
        if !line && refs.iter().any(|r| r == e.str("c")) {
            return said(c);
        }
    }
    if ty == "arc"
        && sketch::entities(sk).iter().any(|x| {
            x.get("id").and_then(Value::as_str) != Some(id)
                && jv::s(x, "type") != "point"
                && sketch::points_of(&Ent::E(x)).iter().any(|p| p == e.str("c"))
        })
    {
        return no(t("ui.sketch.bend.center_used", &[]), None);
    }
    let named = json!([
        sk.get("patterns").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| json!([])),
        sk.get("texts").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| json!([]))
    ])
    .to_string();
    if named.contains(&format!("\"{id}\"")) {
        return no(t("ui.sketch.bend.made_from", &[]), None);
    }
    json!({ "ok": true })
}

/// What `shapeThrough` gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// `{ line: true }`.
    Line,
    /// `{ c, r, flip }`: the arc's centre and radius; `flip` = it runs counter-clockwise from the second end.
    Arc { c: [f64; 2], r: f64, flip: bool },
}

/// `shapeThrough(first, second, through, snap)`: the shape a drag to `through` gives a line or arc between its ends: a line
/// when `through` is within `snap` of the straight chord, else the arc. `first`, `second`: the curve's end positions.
pub fn shape_through(first: [f64; 2], second: [f64; 2], through: [f64; 2], snap: f64) -> Shape {
    let (ax, ay) = (second[0] - first[0], second[1] - first[1]);
    let (bx, by) = (through[0] - first[0], through[1] - first[1]);
    let l = js::hypot2(ax, ay);
    if !(l > 0.0) {
        return Shape::Line;
    }
    let cross = ax * by - ay * bx;
    if !(cross.abs() / l > js::max(snap, 1e-9 * l)) {
        return Shape::Line;
    }
    let d = 2.0 * (bx * ay - by * ax);
    let b2 = bx * bx + by * by;
    let a2 = ax * ax + ay * ay;
    let c = [first[0] + (ay * b2 - by * a2) / d, first[1] + (bx * a2 - ax * b2) / d];
    Shape::Arc { c, r: js::hypot2(first[0] - c[0], first[1] - c[1]), flip: cross > 0.0 }
}

/// `bend(sk, id, through, snap)`: replace a line or arc with the shape through `through` (in place). Refuses with the reason when held.
pub fn bend(sk: &mut Value, id: &str, through: [f64; 2], snap: f64) -> Result<(), String> {
    let can = can_bend(sk, id);
    if can.get("ok") != Some(&json!(true)) {
        return Err(js::str_of(can.get("why")));
    }
    let Some(i) = sketch::entities(sk).iter().position(|e| jv::is_str(e.get("id"), id)) else { return Ok(()) };
    let e = sketch::entities(sk).get(i).cloned().unwrap_or(Value::Null);
    let line = jv::s(&e, "type") == "line";
    let (first, second) = if line {
        (jv::s(&e, "p1").to_string(), jv::s(&e, "p2").to_string())
    } else {
        (jv::s(&e, "s").to_string(), jv::s(&e, "e").to_string())
    };
    let sh = shape_through(sketch::pxy(sk, &first), sketch::pxy(sk, &second), through, snap);
    let mut rest: Vec<(&str, Value)> = Vec::new();
    if jv::truthy(e.get("construction")) {
        rest.push(("construction", json!(true)));
    }
    if jv::truthy(e.get("color")) {
        rest.push(("color", e.get("color").cloned().unwrap_or(Value::Null)));
    }
    let centre = jv::s(&e, "c").to_string();
    let drop_centre = |sk: &mut Value| {
        if line {
            return;
        }
        let used = sketch::entities(sk)
            .iter()
            .any(|x| jv::s(x, "type") != "point" && jv::s(x, "id") != id && sketch::points_of(&Ent::E(x)).iter().any(|p| *p == centre));
        if !used && let Some(list) = sketch::entities_mut(sk) {
            list.retain(|x| jv::s(x, "id") != centre);
        }
    };
    match sh {
        Shape::Line => {
            if line {
                return Ok(());
            }
            let mut l =
                jv::obj(vec![("id", id.into()), ("type", "line".into()), ("p1", first.as_str().into()), ("p2", second.as_str().into())]);
            for (k, v) in rest {
                jv::set(&mut l, k, v);
            }
            if let Some(slot) = sketch::entities_mut(sk).and_then(|l| l.get_mut(i)) {
                *slot = l;
            }
            drop_centre(sk);
        }
        Shape::Arc { c, flip, .. } => {
            let (s, to) = if flip { (second.clone(), first.clone()) } else { (first.clone(), second.clone()) };
            if line {
                let cid = sketch::add_point(sk, c[0], c[1], false);
                let mut a = jv::obj(vec![
                    ("id", id.into()),
                    ("type", "arc".into()),
                    ("c", cid.as_str().into()),
                    ("s", s.as_str().into()),
                    ("e", to.as_str().into()),
                ]);
                for (k, v) in rest {
                    jv::set(&mut a, k, v);
                }
                if let Some(slot) = sketch::entities_mut(sk).and_then(|l| l.iter_mut().find(|x| jv::s(x, "id") == id)) {
                    *slot = a;
                }
            } else {
                if let Some(p) = sketch::by_id_mut(sk, &centre) {
                    jv::set(p, "x", jv::num(c[0]));
                    jv::set(p, "y", jv::num(c[1]));
                }
                if let Some(a) = sketch::by_id_mut(sk, id) {
                    jv::set(a, "s", s.as_str().into());
                    jv::set(a, "e", to.as_str().into());
                }
            }
        }
    }
    Ok(())
}

/// `bendLine(sk, lineId, through, snap)`.
pub fn bend_line(sk: &mut Value, line_id: &str, through: [f64; 2], snap: f64) -> Result<(), String> {
    if sketch::by_id(sk, line_id).map(|e| e.ty()) != Some("line") {
        return Err(t("ui.sketch.bend.pick", &[]));
    }
    bend(sk, line_id, through, snap)
}

/// `bendArc(sk, arcId, through, snap)`.
pub fn bend_arc(sk: &mut Value, arc_id: &str, through: [f64; 2], snap: f64) -> Result<(), String> {
    if sketch::by_id(sk, arc_id).map(|e| e.ty()) != Some("arc") {
        return Err(t("ui.sketch.bend.pick", &[]));
    }
    bend(sk, arc_id, through, snap)
}
