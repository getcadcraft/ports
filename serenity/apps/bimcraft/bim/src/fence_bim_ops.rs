//! fence-bim.js (BimCraft 0.17.0), the parts that stand on numbers and the fence generator ([`crate::fence_gen`]) alone: the record of a drawn
//! path (`fenceRecord`), the layout in plan millimetres (`buildFence`, `partsMm`), the ground advice of a layout (`fenceAdvice`), the path pieces
//! (`pathPieces`) and the radius arc (`radiusThrough`). The IFC writers and readers (`writeFence`, `placeFence`, `reshapeFence`, `fenceItems`,
//! `partItems`, `readFences`, …) need the model writer and are not here.

use serde_json::{Map, Value as J, json};

use crate::draw::fence_bim::{layout_mm, z_at_of};
use crate::draw_advice::{AdviceLog, Logged};
use crate::fence_gen as fg;
use crate::jsv::{get, jnum, num, truthy};

/// A drawn path in plan millimetres → the options of `fenceRecord` (`undefined` = `None`).
#[derive(Clone, Debug, Default)]
pub struct RecordOpts {
    pub id: Option<String>,
    pub name: Option<String>,
    pub closed: bool,
    pub style: Option<String>,
    pub height: Option<f64>,
    /// `{ s, width, name }` in mm
    pub gates: Vec<(f64, f64, String)>,
    pub terrain: Option<String>,
    pub bulges: Option<Vec<f64>>,
    pub smooth: bool,
}
/// `fenceRecord(points, opts)`: the record for a drawn path (plan mm in, metres in the record)
pub fn fence_record(points: &[[f64; 2]], o: &RecordOpts) -> J {
    let d = fg::defaults("m");
    let mut r: Map<String, J> = d.as_object().cloned().unwrap_or_default();
    let mut put = |k: &str, v: J| {
        r.insert(k.to_string(), v);
    };
    put("id", json!(o.id.clone().unwrap_or_else(|| "fc1".into())));
    put("name", json!(o.name.clone().unwrap_or_else(|| "Fence".into())));
    put("pts", J::Array(points.iter().map(|p| json!({ "x": jnum(p[0] / 1000.0), "y": jnum(p[1] / 1000.0) })).collect()));
    put("closed", json!(o.closed));
    put("style", json!(o.style.clone().unwrap_or_else(|| "panel".into())));
    put("terrain", json!(o.terrain.clone().unwrap_or_else(|| "raked".into())));
    if let Some(b) = &o.bulges {
        if b.iter().any(|v| *v != 0.0 && !v.is_nan()) && !o.smooth {
            put("bulges", J::Array(b.iter().map(|v| jnum(if v.is_nan() { 0.0 } else { *v })).collect()));
        }
    }
    if o.smooth {
        put("smooth", json!(true));
    }
    put(
        "gates",
        J::Array(o.gates.iter().map(|(s, w, n)| json!({ "s": jnum(s / 1000.0), "width": jnum(w / 1000.0), "name": n })).collect()),
    );
    let h = match o.height {
        Some(h) if h > 0.0 => jnum(h / 1000.0),
        _ => d.get("height").cloned().unwrap_or(J::Null),
    };
    put("height", h);
    J::Object(r)
}
type Ground<'a> = Option<&'a dyn Fn(f64, f64) -> Option<f64>>;
fn build_m(rec: &J, ground: Ground) -> J {
    match ground {
        None => fg::build(rec, Some(&|x, y| z_at_of(None, x, y)), "m"),
        Some(g) => {
            let z = move |x: f64, y: f64| z_at_of(Some(g), x, y);
            fg::build(rec, Some(&z), "m")
        }
    }
}
/// `buildFence(rec, ground)`: the layout in plan mm; `ground(x, y)` in mm → height mm | `None`; no `ground` = the level
pub fn build_fence(rec: &J, ground: Ground) -> J {
    layout_mm(&build_m(rec, ground))
}
/// `partsMm(rec, item, ground)`: `{ rec, parts, layout }` in mm; the error is the catalog key (`fence.err.item`, `fence.err.empty`)
pub fn parts_mm(rec: &J, item: Option<&J>, ground: Ground) -> Result<J, &'static str> {
    let patch = match item {
        Some(it) if truthy(Some(it)) => Some(fg::type_from_item(it, "m").ok_or("fence.err.item")?),
        _ => None,
    };
    let mut r: Map<String, J> = rec.as_object().cloned().unwrap_or_default();
    if let Some(J::Object(p)) = &patch {
        for (k, v) in p {
            r.insert(k.clone(), v.clone());
        }
    }
    r.insert("units".into(), json!("m"));
    let clean = fg::clean(&J::Object(r), "m").ok_or("fence.err.empty")?;
    let mut rr = clean.to_json();
    if let Some(o) = rr.as_object_mut() {
        o.insert("units".into(), json!("m"));
    }
    let l = build_m(&rr, ground);
    let list = fg::parts(&l, &rr);
    let k = 1000.0;
    let p = |q: Option<&J>| -> Option<J> {
        let q = q?;
        let mut o: Map<String, J> = q.as_object().cloned().unwrap_or_default();
        for key in ["x", "y", "z"] {
            o.insert(key.into(), jnum(num(get(q, key)) * k));
        }
        Some(J::Object(o))
    };
    let parts: Vec<J> = list
        .as_array()
        .map(|a| {
            a.iter()
                .map(|q| {
                    let mut o: Map<String, J> = q.as_object().cloned().unwrap_or_default();
                    for key in ["x", "y", "z", "ground", "base", "top", "size", "height", "len", "width", "w"] {
                        o.insert(key.into(), jnum(num(get(q, key)) * k));
                    }
                    for key in ["a", "b"] {
                        match p(get(q, key)) {
                            Some(v) => o.insert(key.into(), v),
                            None => o.remove(key),
                        };
                    }
                    J::Object(o)
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({ "rec": rr, "parts": parts, "layout": layout_mm(&l) }))
}
/// The advice a layout's ground problems make, as `[(what, vars)]` (one of each kind): mm
pub fn fence_advice_items(problems: &J) -> Vec<(String, J)> {
    let mut out: Vec<(String, J)> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for p in problems.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let code = p.get("code").and_then(J::as_str).unwrap_or("");
        let mut take = |tag: &'static str, what: &str, vars: J| {
            if !seen.contains(&tag) {
                seen.push(tag);
                out.push((what.to_string(), vars));
            }
        };
        match code {
            "gap.wide" => take(
                "wide",
                "gapwide",
                json!({ "is": crate::js::round(num(get(p, "gap")) * 1000.0), "lo": crate::js::round(num(get(p, "limit")) * 1000.0) }),
            ),
            "gap.ground" => take("ground", "gapground", json!({ "is": crate::js::round(num(get(p, "by")) * 1000.0) })),
            "ground.off" => take("off", "groundoff", json!({ "is": get(p, "count").cloned().unwrap_or(J::Null) })),
            _ => {}
        }
    }
    out
}
/// `fenceAdvice(problems, about)`: records the advice in `log` → the advice records made
pub fn fence_advice(log: &mut AdviceLog, problems: &J, about: Option<&J>) -> Vec<Logged> {
    log.advise("fence", &fence_advice_items(problems), about)
}
/// `radiusThrough(a, b, r, side)`: the middle of the arc of radius r (mm) from a to b, the shorter way, bulging to the side of `side`; `None` when r is under half the distance
pub fn radius_through(a: [f64; 2], b: [f64; 2], r: f64, side: [f64; 2]) -> Option<[f64; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let c = crate::draw::m::hypot(dx, dy);
    if !(c > 0.0) || !(r >= c / 2.0 - 1e-6) {
        return None;
    }
    let n = [-dy / c, dx / c];
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let s = r - crate::js::max(0.0, r * r - c * c / 4.0).sqrt();
    let k = if (side[0] - m[0]) * n[0] + (side[1] - m[1]) * n[1] >= 0.0 { s } else { -s };
    Some([m[0] + n[0] * k, m[1] + n[1] * k])
}
/// `pathPieces(pts, bulges, smooth, closed, n)` (plan mm): `[{ poly, mid, len, curved, a, b }]`; `None` = fewer than two points
pub fn path_pieces(pts: &[[f64; 2]], bulges: Option<&[f64]>, smooth: bool, closed: bool, n: usize) -> Option<J> {
    let rec = json!({
        "id": "fc1", "pts": pts.iter().map(|p| json!({ "x": jnum(p[0] / 1000.0), "y": jnum(p[1] / 1000.0) })).collect::<Vec<_>>(), "closed": closed, "smooth": smooth,
        "bulges": if smooth { vec![] } else { bulges.unwrap_or(&[]).iter().map(|b| jnum(*b)).collect::<Vec<_>>() },
    });
    let rec = fg::clean(&rec, "m")?;
    let k = 1000.0;
    let xy = |q: [f64; 2]| json!([jnum(q[0] * k), jnum(q[1] * k)]);
    let segs = fg::path_segs(&fg::PathRec::from_rec(&rec));
    Some(J::Array(
        segs.iter()
            .map(|g| {
                let kk = if g.curved { n.max(1) } else { 1 };
                let poly: Vec<J> = (0..=kk).map(|i| xy(g.pt(i as f64 / kk as f64))).collect();
                json!({ "poly": poly, "mid": xy(g.pt(0.5)), "len": jnum(g.l * k), "curved": g.curved, "a": xy(g.a), "b": xy(g.b) })
            })
            .collect(),
    ))
}
