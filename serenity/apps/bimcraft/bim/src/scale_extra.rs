//! scale-extra.js (the JavaScript 0.17.0 `app/scale-extra.js`): what Scale (MW.612) does besides the elements, the parts that work on
//! plain data: how many extras a scale takes (`extra_count`), the words for what it leaves (`left_words`), a note, dimension, spot
//! level or mark after the scale (`anno_after`), a curtain system after the scale (`scaled_curtain`), the rooms a scale holds on to
//! (`bounded`, `near_seg`) and a door or window after "Scale sizes too" (`sized_opening`). Records are the JavaScript's, as
//! `serde_json::Value`; plan mm in each level's own axes.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::BTreeMap;

use serde_json::{Map, Value as J, json};

use crate::js::{self, max, min};
use crate::jsv::{get, jnum, num, truthy};
use crate::plan_annos::ref_point;

type Pt = [f64; 2];

/// `scaling(c, k)` of xform.js: every point goes to c + k (p − c).
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    pub k: f64,
    pub centre: Pt,
}
impl Scale {
    /// `scaling(c, k)`: a factor that is not a number above 0 and under 1e6, or is 1, is refused with the JavaScript's key.
    pub fn new(centre: Pt, k: f64) -> Result<Scale, &'static str> {
        if !(k.is_finite() && k > 0.0 && k < 1e6) {
            return Err("model.scale.err.factor");
        }
        if (k - 1.0).abs() < 1e-9 {
            return Err("model.scale.err.same");
        }
        Ok(Scale { k, centre })
    }
    pub fn pt(&self, p: Pt) -> Pt {
        [self.centre[0] + (p[0] - self.centre[0]) * self.k, self.centre[1] + (p[1] - self.centre[1]) * self.k]
    }
}

fn list(v: Option<&J>) -> &[J] {
    match v {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}
fn pt(v: Option<&J>) -> Pt {
    match v {
        Some(J::Array(a)) => [num(a.first()), num(a.get(1))],
        _ => [f64::NAN, f64::NAN],
    }
}
fn pj(p: Pt) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn or0(v: Option<&J>) -> f64 {
    if truthy(v) { num(v) } else { 0.0 }
}
fn count(v: Option<&J>) -> usize {
    list(v).len()
}

/// `extraCount(extra)`: how many things Scale would change besides the elements.
pub fn extra_count(extra: Option<&J>) -> usize {
    let Some(x) = extra.filter(|x| truthy(Some(x))) else { return 0 };
    ["annos", "drafting", "tags", "pictures", "bounds", "refplanes", "lines", "grids", "curtains", "underlays"]
        .iter()
        .map(|k| count(get(x, k)))
        .sum()
}
/// `leftWords(list)`: "curtain wall (2), Duct": the names of what stays, counted (in the order first met).
pub fn left_words(items: &[String]) -> String {
    let mut seen: Vec<(String, usize)> = Vec::new();
    for x in items {
        match seen.iter_mut().find(|(k, _)| k == x) {
            Some(e) => e.1 += 1,
            None => seen.push((x.clone(), 1)),
        }
    }
    seen.iter().map(|(k, c)| if *c > 1 { format!("{k} ({c})") } else { k.clone() }).collect::<Vec<_>>().join(", ")
}
/// `nearSeg(p, a, b)`: the distance from p to the segment a–b.
pub fn near_seg(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let s = if l2 > 0.0 { max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) } else { 0.0 };
    (p[0] - a[0] - dx * s).hypot(p[1] - a[1] - dy * s)
}
/// `bounded(loop, lines)`: is every corner and edge middle of the loop's polygon on one of these lines ({ pts, t })?
pub fn bounded(poly: &[Pt], lines: &[(Vec<Pt>, f64)]) -> bool {
    if poly.is_empty() {
        return false;
    }
    poly.iter().enumerate().all(|(i, p)| {
        let q = poly[(i + 1) % poly.len()];
        [*p, [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]].iter().all(|s| {
            lines.iter().any(|(pts, t)| pts.iter().enumerate().any(|(k, a)| k > 0 && near_seg(*s, pts[k - 1], *a) <= t * 0.75 + 30.0))
        })
    })
}
fn t1(v: f64) -> f64 {
    js::round(v * 10.0) / 10.0
}
/// A door or window after "Scale sizes too": k times as wide and as high about the same scaled middle, no taller than its wall
/// leaves room for. A Library door or window keeps its own size. → { offset, width, height }; `kept` / `capped` counted in `report`.
pub fn sized_opening(o: &J, wall_height: f64, k: f64, report: &mut BTreeMap<String, u64>) -> J {
    let (offset, width, height) = (num(get(o, "offset")), num(get(o, "width")), num(get(o, "height")));
    let mid = (offset + width / 2.0) * k;
    if truthy(get(o, "library")) {
        *report.entry("kept".into()).or_insert(0) += 1;
        return json!({"offset": jnum(mid - width / 2.0), "width": jnum(width), "height": jnum(height)});
    }
    let w = t1(width * k);
    let mut h = t1(height * k);
    let room = if wall_height > 0.0 { t1(wall_height - or0(get(o, "sill")) - 1.0) } else { 0.0 };
    if room > 0.0 && h > room {
        h = room;
        *report.entry("capped".into()).or_insert(0) += 1;
    }
    json!({"offset": jnum(mid - w / 2.0), "width": jnum(w), "height": jnum(h)})
}

/// What `annoAfter` needs of the scale operation: whether it is a copy, whether text height scales, and where a wall, opening or
/// column went when copied (`copyOf(guid)`).
pub struct AnnoCtx<'a> {
    pub copy: bool,
    pub text_height: bool,
    pub copy_of: &'a dyn Fn(&str) -> Option<String>,
}
/// One note, dimension, spot level or mark as it is after f: the spec to save, or None when a copy of it cannot be made.
/// `plan_ctx` = planContext of the annotation's level (what `refPoint` reads).
pub fn anno_after(a: &J, f: &Scale, ctx: &AnnoCtx<'_>, plan_ctx: &J) -> Option<J> {
    let k = f.k;
    let mut spec = a.clone();
    let kind = get(a, "kind").and_then(J::as_str).unwrap_or("");
    let copy = ctx.copy;
    let copy_of = |v: Option<&J>| v.and_then(J::as_str).and_then(|g| (ctx.copy_of)(g));
    let free_at = |p: Pt| json!({"k": "p", "p": pj(f.pt(p))});
    // `ref(R)`: Ok(Some) the new reference, Ok(None) a falsy reference stays as it is, Err when it cannot be made
    let rf = |r: &J| -> Result<J, ()> {
        if !truthy(Some(r)) {
            return Ok(r.clone());
        }
        let rk = get(r, "k").and_then(J::as_str).unwrap_or("");
        if rk == "p" {
            return Ok(free_at(pt(get(r, "p"))));
        }
        if !copy {
            return Ok(r.clone());
        }
        let to = match rk {
            "w" => copy_of(get(r, "wall")).map(|t| ("wall", t)),
            "o" => copy_of(get(r, "open")).map(|t| ("open", t)),
            "c" => copy_of(get(r, "col")).map(|t| ("col", t)),
            _ => None,
        };
        if let Some((key, t)) = to {
            let mut m: Map<String, J> = r.as_object().cloned().unwrap_or_default();
            m.insert(key.into(), json!(t));
            if truthy(get(r, "c")) {
                m.insert("c".into(), pj(f.pt(pt(get(r, "c")))));
            } else {
                m.remove("c");
            }
            return Ok(J::Object(m));
        }
        match ref_point(Some(r), plan_ctx, get(a, "storey")) {
            Some((p, _)) => Ok(free_at(p)),
            None => Err(()),
        }
    };
    let set = |spec: &mut J, key: &str, v: J| {
        if let J::Object(m) = spec {
            m.insert(key.into(), v);
        }
    };
    if kind == "mark" {
        if !copy {
            return Some(spec);
        }
        let r = get(a, "ref")?;
        let rk = get(r, "k").and_then(J::as_str).unwrap_or("");
        let to = if rk == "o" {
            copy_of(get(r, "open")).map(|t| ("open", t))
        } else if rk == "w" {
            copy_of(get(r, "wall")).map(|t| ("wall", t))
        } else {
            None
        };
        let (key, t) = to?;
        let mut m: Map<String, J> = r.as_object().cloned().unwrap_or_default();
        m.insert(key.into(), json!(t));
        set(&mut spec, "ref", J::Object(m));
        return Some(spec);
    }
    if kind == "angle" && get(a, "mode").and_then(J::as_str) == Some("walls") {
        set(&mut spec, "r", jnum(num(get(a, "r")) * k));
        if copy {
            let two: Vec<Option<String>> = list(get(a, "walls")).iter().map(|g| copy_of(Some(g))).collect();
            if !two.iter().all(Option::is_some) {
                return None;
            }
            set(&mut spec, "walls", json!(two));
        }
        return Some(spec);
    }
    if truthy(get(&spec, "refs")) {
        let mut out = Vec::new();
        for r in list(get(&spec, "refs")) {
            match rf(r) {
                Ok(v) if truthy(Some(&v)) => out.push(v),
                _ => return None,
            }
        }
        set(&mut spec, "refs", J::Array(out));
    }
    if truthy(get(&spec, "along")) {
        let mut out = Vec::new();
        let mut ok = true;
        for r in list(get(&spec, "along")) {
            match rf(r) {
                Ok(v) if truthy(Some(&v)) => out.push(v),
                _ => ok = false,
            }
        }
        if ok {
            set(&mut spec, "along", J::Array(out));
        } else if let J::Object(m) = &mut spec {
            m.remove("along");
        }
    }
    if truthy(get(&spec, "ref")) {
        match rf(get(&spec, "ref")?) {
            Ok(v) if truthy(Some(&v)) => set(&mut spec, "ref", v),
            _ => return None,
        }
    }
    if kind == "angle" {
        set(&mut spec, "r", jnum(num(get(a, "r")) * k));
    }
    if kind == "dim" || kind == "chain" {
        set(&mut spec, "offset", jnum(num(get(a, "offset")) * k));
    }
    if kind == "text" {
        set(&mut spec, "p", pj(f.pt(pt(get(a, "p")))));
        if ctx.text_height {
            let size = if truthy(get(a, "size")) { num(get(a, "size")) } else { 1.0 };
            set(&mut spec, "size", jnum(size * k));
        }
    }
    Some(spec)
}

/// `linesAtSpacing(lo, hi, spacing)` of curtain/layout.js: lines every `spacing` from `lo`, none within 1e-6 of `hi`.
pub fn lines_at_spacing(lo: f64, hi: f64, spacing: f64) -> Vec<f64> {
    const TOL: f64 = 1e-6;
    let mut out = Vec::new();
    if !(spacing > TOL) {
        return out;
    }
    for k in 1..100_000 {
        let at = lo + f64::from(k) * spacing;
        if at >= hi - TOL {
            break;
        }
        out.push(at);
    }
    out
}
/// `scaleTop(line, k)` of curtain-top.js: a top profile [[station, z]] with the stations scaled (3 decimals).
pub fn scale_top(line: Option<&J>, k: f64) -> J {
    let r3 = |v: f64| js::round(v * 1000.0) / 1000.0;
    match line.filter(|l| truthy(Some(l))) {
        Some(J::Array(a)) => {
            J::Array(a.iter().map(|p| json!([jnum(r3(num(p.get(0)) * k)), p.get(1).cloned().unwrap_or(J::Null)])).collect())
        }
        _ => J::Null,
    }
}
/// The storey's axes over the plan (workplane `localOf(w, storey)`): `p` takes a world point to the level's own, `d` a direction.
pub struct Local<'a> {
    pub p: &'a dyn Fn([f64; 3]) -> [f64; 3],
    pub d: &'a dyn Fn([f64; 3]) -> [f64; 3],
}
/// MW.757: a curtain system drawn along a line, after Scale: its base line goes to its scaled place, its height stays. A grid set
/// out every so much is set out again at the same spacing over the new length (k times the spacing with sizes); grid lines placed
/// one by one keep their share of the length. With sizes, mullion sections and panel thickness grow too.
pub fn scaled_curtain(c: &J, f: &Scale, local: &Local<'_>, sizes: bool) -> J {
    let k = f.k;
    let fo = get(c, "frame").and_then(|fr| get(fr, "o"));
    let o3 = |i: usize| num(fo.and_then(|o| o.get(i)));
    let p = (local.p)([o3(0), o3(1), o3(2)]);
    let q = f.pt([p[0], p[1]]);
    let (x, y) = ((local.d)([1.0, 0.0, 0.0]), (local.d)([0.0, 1.0, 0.0]));
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let o = [o3(0) + dx * x[0] + dy * x[1], o3(1) + dx * y[0] + dy * y[1], o3(2)];
    let outline: Vec<[f64; 2]> = list(get(c, "outline")).iter().map(|v| [num(v.get(0)) * k, num(v.get(1))]).collect();
    let us: Vec<f64> = outline.iter().map(|v| v[0]).collect();
    let sp_u = num(get(c, "spacingU"));
    let spacing_u = if sp_u > 1.0 && sizes { sp_u * k } else { get(c, "spacingU").map_or(f64::NAN, |v| num(Some(v))) };
    let lines_u = list(get(c, "linesU"));
    let lines: Vec<J> = if sp_u > 1.0 {
        let lo = us.iter().fold(f64::INFINITY, |m, v| min(m, *v));
        let hi = us.iter().fold(f64::NEG_INFINITY, |m, v| max(m, *v));
        lines_at_spacing(lo, hi, spacing_u)
            .into_iter()
            .enumerate()
            .map(|(i, at)| {
                let src = lines_u.get(i).or_else(|| lines_u.last());
                let m = match src.and_then(|l| get(l, "m")) {
                    Some(J::Null) | None => J::Bool(true),
                    Some(v) => v.clone(),
                };
                json!({"at": jnum(at), "m": m})
            })
            .collect()
    } else {
        lines_u.iter().map(|l| json!({"at": jnum(num(get(l, "at")) * k), "m": get(l, "m")})).collect()
    };
    let grown = |v: f64| js::round(v * k * 10.0) / 10.0;
    let mut out: Map<String, J> = c.as_object().cloned().unwrap_or_default();
    let mut frame: Map<String, J> = get(c, "frame").and_then(J::as_object).cloned().unwrap_or_default();
    frame.insert("o".into(), json!([jnum(o[0]), jnum(o[1]), jnum(o[2])]));
    out.insert("frame".into(), J::Object(frame));
    out.insert("outline".into(), J::Array(outline.iter().map(|v| pj(*v)).collect()));
    out.insert("linesU".into(), J::Array(lines));
    out.insert("spacingU".into(), jnum(spacing_u));
    out.insert("topProfile".into(), scale_top(get(c, "topProfile"), k));
    if sizes {
        let (mw, md) = (num(get(c, "mullion").and_then(|m| get(m, "width"))), num(get(c, "mullion").and_then(|m| get(m, "depth"))));
        out.insert("mullion".into(), json!({"width": jnum(grown(mw)), "depth": jnum(grown(md))}));
        out.insert("panel".into(), json!({"thickness": jnum(grown(num(get(c, "panel").and_then(|m| get(m, "thickness")))))}));
    }
    J::Object(out)
}
