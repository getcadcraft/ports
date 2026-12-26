//! `mitre-preview.js` — what the Mitre dialog draws (0.7.1 71.20). Millimeters.
//!
//! The two members and the mitre are built on their own (the rest of the model is left out, so a large model stays quick) with
//! [`crate::build::build`], the same code the model uses, and drawn square to the plane the two members share: x along the mitre
//! plane's normal (from a toward b), y toward the outside corner, origin where the center lines meet. Each member is drawn for 1.6 ×
//! the deeper section from its cut.

use crate::build::{Built, Part, build};
use crate::geom::{V3, add, dot, mul, sub, to_world};
use crate::js::{Res, max_of, min_of};
use serde_json::{Value, json};

/// A mitre joint to draw: its two members and the ends that meet (`connections.js findMitres`).
pub struct MitreEnds<'a> {
    pub a: &'a str,
    pub a_end: &'a str,
    pub b: &'a str,
    pub b_end: &'a str,
}

/// Convex hull (monotone chain) of 2D points, counter-clockwise.
pub fn hull2(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut p: Vec<[f64; 2]> = pts.to_vec();
    p.sort_by(|a, b| crate::js::ord(a[0] - b[0]).then_with(|| crate::js::ord(a[1] - b[1])));
    if p.len() < 3 {
        return p;
    }
    let cr = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let turn = |h: &Vec<[f64; 2]>, q: [f64; 2]| match (h.len().checked_sub(2).and_then(|i| h.get(i)), h.last()) {
        (Some(o), Some(a)) => cr(*o, *a, q) <= 0.0,
        _ => false,
    };
    let (mut lo, mut hi): (Vec<[f64; 2]>, Vec<[f64; 2]>) = (Vec::new(), Vec::new());
    for q in &p {
        while turn(&lo, *q) {
            lo.pop();
        }
        lo.push(*q);
    }
    for q in p.iter().rev() {
        while turn(&hi, *q) {
            hi.pop();
        }
        hi.push(*q);
    }
    lo.pop();
    hi.pop();
    lo.extend(hi);
    lo
}

fn end_x(p: &Part, end: &str, u: f64, v: f64) -> f64 {
    let c = p.end_cuts.as_ref().and_then(|e| if end == "start" { e.start.as_ref() } else { e.end.as_ref() });
    match c {
        None => {
            if end == "start" {
                0.0
            } else {
                p.length
            }
        }
        Some(f) => f.x0 + f.ku * u + f.kv * v,
    }
}

fn v3(v: Option<&Value>) -> V3 {
    let a = v.and_then(Value::as_array);
    let n = |i: usize| a.and_then(|a| a.get(i)).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn pts_json(p: &[[f64; 2]]) -> Value {
    Value::Array(p.iter().map(|q| json!([crate::js::jnum(q[0]), crate::js::jnum(q[1])])).collect())
}
fn mid(pts: &[[f64; 2]]) -> [f64; 2] {
    let n = pts.len() as f64;
    [pts.iter().fold(0.0, |s, q| s + q[0]) / n, pts.iter().fold(0.0, |s, q| s + q[1]) / n]
}

struct Shape {
    kind: &'static str,
    pts: Vec<[f64; 2]>,
    closed: bool,
    id: Option<String>,
}

/// `mitrePreview(state, joint, params, id)` → `{ ok, problems [{ text, hard }], angle, cut, shapes, bolts, callouts, box }`
/// (`{ ok: false, problems }` when the mitre cannot be built). `id` is the connection being edited (its stored version is left
/// out), or none for a new one.
pub fn mitre_preview(state: &crate::store::State, joint: &MitreEnds, params: Option<&Value>, id: Option<&str>) -> Res<Value> {
    let cid = id.filter(|s| !s.is_empty()).unwrap_or("mitre-preview").to_string();
    let mut p = crate::connections::defaults_of("mitre").unwrap_or_else(|| json!({}));
    if let (Some(m), Some(over)) = (p.as_object_mut(), params.and_then(Value::as_object)) {
        for (k, v) in over {
            m.insert(k.clone(), v.clone());
        }
    }
    let conn = json!({ "id": cid, "type": "mitre", "a": joint.a, "aEnd": joint.a_end, "b": joint.b, "bEnd": joint.b_end, "params": p });
    let mut s = state.to_value();
    if let Some(o) = s.as_object_mut() {
        let members: Vec<Value> = o
            .get("members")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter(|m| matches!(m.get("id").and_then(Value::as_str), Some(i) if i == joint.a || i == joint.b))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        o.insert("members".into(), Value::Array(members));
        o.insert("connections".into(), json!([conn]));
        for k in ["footings", "stairs", "bolts"] {
            o.insert(k.into(), json!([]));
        }
    }
    let built: Built = build(&crate::store::State::from_value(s))?;
    let problems: Vec<Value> = built
        .problems
        .iter()
        .filter(|x| matches!(x.r#ref.as_deref(), Some(r) if r == cid || r == joint.a || r == joint.b))
        .map(|x| json!({ "text": x.text, "hard": x.hard == Some(true) }))
        .collect();
    let info = built.infos.iter().find(|(k, _)| *k == cid).map(|(_, v)| v.clone());
    let info = match info {
        Some(i) if !problems.iter().any(|x| x["hard"] == json!(true)) => i,
        _ => return Ok(json!({ "ok": false, "problems": problems })),
    };
    let (j, n, out) = (v3(info.get("J")), v3(info.get("n")), v3(info.get("out")));
    let p2 = |w: V3| -> [f64; 2] {
        let d = sub(w, j);
        [dot(d, n), dot(d, out)]
    };
    let mut shapes: Vec<Shape> = Vec::new();
    let r = 1.6 * max_of([joint.a, joint.b].iter().map(|m| built.get(m).map_or(0.0, |p| p.profile.depth)));
    for (mid_id, end) in [(joint.a, joint.a_end), (joint.b, joint.b_end)] {
        let Some(part) = built.get(mid_id) else { continue };
        let pr = &part.profile;
        let (w2, h2) = (pr.width / 2.0, pr.depth / 2.0);
        let bx = [[-w2, -h2], [w2, -h2], [w2, h2], [-w2, h2]];
        let faces: Vec<f64> = bx.iter().map(|&[u, v]| end_x(part, end, u, v)).collect();
        let far = if end == "end" {
            crate::js::max(0.0, min_of(faces.iter().copied()) - r)
        } else {
            crate::js::min(part.length, max_of(faces.iter().copied()) + r)
        };
        let mut pts = Vec::new();
        for &[u, v] in &bx {
            pts.push(p2(to_world(&part.frame, end_x(part, end, u, v), u, v, part.voff)));
            pts.push(p2(to_world(&part.frame, far, u, v, part.voff)));
        }
        shapes.push(Shape { kind: "member", pts: hull2(&pts), closed: true, id: Some(mid_id.to_string()) });
        // the flanges' inner faces, seen through the web
        for sg in [-1.0, 1.0] {
            let v = sg * (h2 - pr.tf());
            shapes.push(Shape {
                kind: "flange",
                pts: vec![
                    p2(to_world(&part.frame, end_x(part, end, 0.0, v), 0.0, v, part.voff)),
                    p2(to_world(&part.frame, far, 0.0, v, part.voff)),
                ],
                closed: false,
                id: None,
            });
        }
    }
    for p in built.parts.iter().filter(|p| p.conn.as_deref() == Some(cid.as_str())) {
        let (w2, h2) = (p.profile.width / 2.0, p.profile.depth / 2.0);
        let mut pts = Vec::new();
        for x in [0.0, p.length] {
            for [u, v] in [[-w2, -h2], [w2, -h2], [w2, h2], [-w2, h2]] {
                pts.push(p2(to_world(&p.frame, x, u, v, p.voff)));
            }
        }
        shapes.push(Shape {
            kind: if is_stiffener_id(&p.id) { "stiffener" } else { "plate" },
            pts: hull2(&pts),
            closed: true,
            id: Some(p.id.clone()),
        });
    }
    let bolts: Vec<[[f64; 2]; 2]> = built
        .bolts
        .iter()
        .filter(|b| b.conn.as_deref() == Some(cid.as_str()))
        .map(|b| [p2(b.head), p2(add(b.head, mul(b.axis, b.length)))])
        .collect();
    let mut callouts: Vec<Value> = vec![json!({ "n": 1, "at": [0, 0] })];
    let by_id = |want: String| shapes.iter().find(|s| s.id.as_deref() == Some(want.as_str()));
    if let Some(pa) = by_id(format!("{cid}.pa")) {
        callouts.push(json!({ "n": 2, "at": pts_json(&[mid(&pa.pts)])[0] }));
        let ys: Vec<f64> = pa.pts.iter().map(|q| q[1]).collect();
        let top = pa.pts.get(first_index(&ys, max_of(ys.iter().copied()))).copied().unwrap_or([f64::NAN; 2]);
        let bot = pa.pts.get(first_index(&ys, min_of(ys.iter().copied()))).copied().unwrap_or([f64::NAN; 2]);
        callouts.push(json!({ "n": 4, "at": pts_json(&[top])[0] }));
        callouts.push(json!({ "n": 5, "at": pts_json(&[bot])[0] }));
    }
    if !bolts.is_empty() {
        let flat: Vec<[f64; 2]> = bolts.iter().flat_map(|b| b.iter().copied()).collect();
        callouts.push(json!({ "n": 3, "at": pts_json(&[mid(&flat)])[0] }));
    }
    if let Some(sa) = by_id(format!("{cid}.sa1")) {
        callouts.push(json!({ "n": 6, "at": pts_json(&[mid(&sa.pts)])[0] }));
    }
    if let Some(sb) = by_id(format!("{cid}.sb1")) {
        callouts.push(json!({ "n": 7, "at": pts_json(&[mid(&sb.pts)])[0] }));
    }
    let all: Vec<[f64; 2]> =
        shapes.iter().flat_map(|s| s.pts.iter().copied()).chain(bolts.iter().flat_map(|b| b.iter().copied())).collect();
    let xs: Vec<f64> = all.iter().map(|q| q[0]).collect();
    let ys: Vec<f64> = all.iter().map(|q| q[1]).collect();
    let (x0, x1, y0, y1) = (min_of(xs.iter().copied()), max_of(xs.iter().copied()), min_of(ys.iter().copied()), max_of(ys.iter().copied()));
    let m = 0.12 * crate::js::max(x1 - x0, y1 - y0);
    let shapes_json: Vec<Value> = shapes
        .iter()
        .map(|s| {
            let mut o = serde_json::Map::new();
            o.insert("kind".into(), json!(s.kind));
            o.insert("pts".into(), pts_json(&s.pts));
            o.insert("closed".into(), json!(s.closed));
            if let Some(i) = &s.id {
                o.insert("id".into(), json!(i));
            }
            Value::Object(o)
        })
        .collect();
    Ok(json!({
        "ok": true, "problems": problems,
        "angle": info.get("angle").cloned().unwrap_or(Value::Null), "cut": info.get("cut").cloned().unwrap_or(Value::Null),
        "shapes": shapes_json,
        "bolts": bolts.iter().map(|b| pts_json(b)).collect::<Vec<_>>(),
        "callouts": callouts,
        "box": [crate::js::jnum(x0 - m), crate::js::jnum(y0 - m), crate::js::jnum(x1 + m), crate::js::jnum(y1 + m)]
    }))
}

/// `ys.indexOf(v)`: the first place of `v` (the first one, or 0 when none is equal: NaN never is, and JS would say -1).
fn first_index(ys: &[f64], v: f64) -> usize {
    ys.iter().position(|y| *y == v).unwrap_or(usize::MAX)
}

/// `/\.s[ab][12]$/`.
fn is_stiffener_id(id: &str) -> bool {
    let b = id.as_bytes();
    let tail = b.len().checked_sub(4).and_then(|i| b.get(i..));
    matches!(tail, Some([b'.', b's', b'a' | b'b', b'1' | b'2']))
}
