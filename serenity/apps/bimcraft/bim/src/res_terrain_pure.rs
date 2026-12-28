//! res-terrain.js (BimCraft 0.17.0), the parts that work on plain ground data and not on the IFC model: the detail limit, the grid cell of
//! a point cloud, the thinning report, the ground the brush leaves (`shapedFaces`, `groundPoints`), the brush's packed text, the
//! ground's triangle edges cut to an outline, and the LandXML surface reader. A ground is `{ pts: [{x, y, z}], faces: [[i, j, k]] }`.
//! The TIN builder (`tin.js`: `buildSurface`, `surfaceFromFaces`) is not in Rust, so `clipSurface` and `keepFaces` (which build a
//! surface) are not here, nor is anything that reads or writes the model.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::HashSet;

use serde_json::{Map, Value as J, json};

use crate::js::{self, num_str, round, str_num};
use crate::jsv::{get, jnum, jstr, num, truthy};
use crate::xml::{Doc, lossy, parse_xml, u16s};

pub const TERRAIN_POINTS: f64 = 100_000.0;
pub const TERRAIN_MAX: f64 = 200_000.0;

/// `clampDetail(n)`.
pub fn clamp_detail(n: f64) -> f64 {
    let v = round(n);
    if v.is_finite() { js::max(1000.0, js::min(TERRAIN_MAX, v)) } else { TERRAIN_POINTS }
}
/// `groundCell(points, detail, unitMm)` → `(m, cell)`; points are `(x, y)`.
pub fn ground_cell(points: &[(f64, f64)], detail: f64, unit_mm: f64) -> (f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for &(x, y) in points {
        if x < x0 {
            x0 = x;
        }
        if x > x1 {
            x1 = x;
        }
        if y < y0 {
            y0 = y;
        }
        if y > y1 {
            y1 = y;
        }
    }
    let k = unit_mm / 1000.0;
    let area = js::max(0.0, (x1 - x0) * k) * js::max(0.0, (y1 - y0) * k);
    let m = js::max(0.05, js::min(1.0, (area / clamp_detail(detail)).sqrt()));
    let m = if m.is_finite() { m } else { 1.0 };
    (m, m * 1000.0 / unit_mm)
}
/// `thinReport(all, surface)`: `surface_pts` = `surface.toFaces().pts` as `(x, y)`, `elevation(x, y)` = `surface.elevationAt` (None outside).
pub fn thin_report(all: &[[f64; 3]], surface_pts: &[(f64, f64)], elevation: &dyn Fn(f64, f64) -> Option<f64>) -> J {
    let key = |x: f64, y: f64| format!("{},{}", num_str(x), num_str(y));
    let have: HashSet<String> = surface_pts.iter().map(|p| key(p.0, p.1)).collect();
    let step = js::max(1.0, (all.len() as f64 / 40000.0).ceil()) as usize;
    let mut dropped: Vec<[f64; 3]> = vec![];
    let mut i = 0;
    while i < all.len() {
        let p = all[i];
        if !have.contains(&key(p[0], p[1])) {
            dropped.push(p);
        }
        i += step;
    }
    let k = js::max(1.0, (dropped.len() as f64 / 20000.0).ceil()) as usize;
    let (mut n, mut ss, mut mx) = (0.0, 0.0, 0.0);
    let mut i = 0;
    while i < dropped.len() {
        let p = dropped[i];
        i += k;
        let Some(z) = elevation(p[0], p[1]) else { continue };
        let d = (p[2] - z).abs();
        n += 1.0;
        ss += d * d;
        if d > mx {
            mx = d;
        }
    }
    json!({ "read": all.len(), "kept": surface_pts.len(), "rms": jnum(if n != 0.0 { (ss / n).sqrt() } else { 0.0 }), "max": jnum(mx) })
}

fn arr(v: Option<&J>) -> &[J] {
    v.and_then(J::as_array).map_or(&[], Vec::as_slice)
}
fn pt3(p: &J) -> J {
    json!({ "x": get(p, "x").cloned().unwrap_or(J::Null), "y": get(p, "y").cloned().unwrap_or(J::Null), "z": get(p, "z").cloned().unwrap_or(J::Null) })
}
/// `shapedFaces(trn)`: the ground the brush leaves, `{ pts, faces, removed: [i...] }`, or None with no brush. The brush is
/// `{ added: [{x,y,z}], faces, edits: [[i, z]...], removed: [i...] }` (the JS Map and Set as arrays).
pub fn shaped_faces(trn: &J) -> Option<J> {
    let b = get(trn, "brush").filter(|b| truthy(Some(b)))?;
    let mut pts: Vec<J> = arr(get(trn, "pts")).iter().map(pt3).collect();
    pts.extend(arr(get(b, "added")).iter().cloned());
    for e in arr(get(b, "edits")) {
        let i = num(e.get(0));
        if i >= 0.0
            && i.fract() == 0.0
            && (i as usize) < pts.len()
            && let Some(o) = pts[i as usize].as_object_mut()
        {
            o.insert("z".into(), e.get(1).cloned().unwrap_or(J::Null));
        }
    }
    let bf = arr(get(b, "faces"));
    let faces = if get(b, "faces").is_some_and(|f| truthy(Some(f))) && !bf.is_empty() {
        get(b, "faces").cloned()
    } else {
        get(trn, "faces").cloned()
    };
    let removed = get(b, "removed").filter(|r| truthy(Some(r))).cloned().unwrap_or_else(|| json!([]));
    Some(json!({ "pts": pts, "faces": faces.unwrap_or(J::Null), "removed": removed }))
}
/// `groundPoints(trn)`: `[{ i, x, y, z }]`, the removed points left out.
pub fn ground_points(trn: &J) -> J {
    let (pts, removed): (Vec<J>, Vec<f64>) = match shaped_faces(trn) {
        Some(sh) => (arr(get(&sh, "pts")).to_vec(), arr(get(&sh, "removed")).iter().map(|x| num(Some(x))).collect()),
        None => (arr(get(trn, "pts")).to_vec(), vec![]),
    };
    J::Array(
        pts.iter()
            .enumerate()
            .filter(|(i, _)| !removed.contains(&(*i as f64)))
            .map(|(i, p)| json!({ "i": i, "x": get(p, "x").cloned().unwrap_or(J::Null), "y": get(p, "y").cloned().unwrap_or(J::Null), "z": get(p, "z").cloned().unwrap_or(J::Null) }))
            .collect(),
    )
}
/// `packEdits(map)`: `[[i, z]...]` as `"i,z;i,z"` with the heights to a tenth.
pub fn pack_edits(edits: &[(f64, f64)]) -> String {
    edits.iter().map(|(i, z)| format!("{},{}", num_str(*i), num_str(round(z * 10.0) / 10.0))).collect::<Vec<_>>().join(";")
}
/// `packAdded(pts)`: `"x,y,z;..."` to a tenth.
pub fn pack_added(pts: &[[f64; 3]]) -> String {
    let t = |v: f64| num_str(round(v * 10.0) / 10.0);
    pts.iter().map(|p| format!("{},{},{}", t(p[0]), t(p[1]), t(p[2]))).collect::<Vec<_>>().join(";")
}

/// `groundEdgesIn(ground, poly, box)`: the ground's triangle edges cut to a closed outline, each `{ pts: [{x,y,z}, {x,y,z}] }`.
/// `box` = `[x0, y0, x1, y1]`, or None for the outline's own box.
pub fn ground_edges_in(ground: &J, poly: &[[f64; 2]], bx: Option<[f64; 4]>) -> J {
    let pts = arr(get(ground, "pts"));
    let faces = arr(get(ground, "faces"));
    let xyz = |p: Option<&J>| -> [f64; 3] { p.map_or([f64::NAN; 3], |p| [num(get(p, "x")), num(get(p, "y")), num(get(p, "z"))]) };
    let n = poly.len();
    let [bx0, by0, bx1, by1] = bx.unwrap_or_else(|| {
        poly.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
            [js::min(b[0], p[0]), js::min(b[1], p[1]), js::max(b[2], p[0]), js::max(b[3], p[1])]
        })
    });
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<J> = vec![];
    for f in faces {
        for k in 0..3 {
            let (fi, fj) = (num(f.get(k)), num(f.get((k + 1) % 3)));
            let key = if fi < fj { format!("{}_{}", num_str(fi), num_str(fj)) } else { format!("{}_{}", num_str(fj), num_str(fi)) };
            if !seen.insert(key) {
                continue;
            }
            let at_i = |v: f64| if v >= 0.0 && v.fract() == 0.0 { pts.get(v as usize) } else { None };
            let (a, b) = (xyz(at_i(fi)), xyz(at_i(fj)));
            if js::max(a[0], b[0]) < bx0 || js::min(a[0], b[0]) > bx1 || js::max(a[1], b[1]) < by0 || js::min(a[1], b[1]) > by1 {
                continue;
            }
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let mut cuts = vec![0.0, 1.0];
            for e in 0..n {
                let (p, q) = (poly[e], poly[(e + 1) % n]);
                let (ex, ey) = (q[0] - p[0], q[1] - p[1]);
                let den = dx * ey - dy * ex;
                if den.abs() < 1e-9 {
                    continue;
                }
                let t = ((p[0] - a[0]) * ey - (p[1] - a[1]) * ex) / den;
                let u = ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx) / den;
                if t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&u) {
                    cuts.push(t);
                }
            }
            cuts.sort_by(|m, o| js::num_cmp(*m, *o));
            let at = |t: f64| json!({ "x": jnum(a[0] + dx * t), "y": jnum(a[1] + dy * t), "z": jnum(a[2] + (b[2] - a[2]) * t) });
            for c in 0..cuts.len().saturating_sub(1) {
                let (t0, t1) = (cuts[c], cuts[c + 1]);
                if (t1 - t0) * dx.hypot(dy) < 1.0 {
                    continue;
                }
                let m = (a[0] + dx * ((t0 + t1) / 2.0), a[1] + dy * ((t0 + t1) / 2.0));
                if in_poly(m.0, m.1, poly) {
                    out.push(json!({ "pts": [at(t0), at(t1)] }));
                }
            }
        }
    }
    J::Array(out)
}
/// geom2d `pointInRing`.
fn in_poly(x: f64, y: f64, p: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = p.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (p[i], p[j]);
        if (a[1] > y) != (b[1] > y) && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn lx_unit(lin: &str) -> Option<(&'static str, f64)> {
    Some(match lin {
        "meter" => ("m", 1.0),
        "millimeter" => ("mm", 1.0),
        "centimeter" => ("m", 0.01),
        "kilometer" => ("m", 1000.0),
        "foot" | "intlFoot" => ("ft", 1.0),
        "USSurveyFoot" => ("ftUS", 1.0),
        "inch" => ("ft", 1.0 / 12.0),
        _ => return None,
    })
}
fn words(s: &[u16]) -> Vec<String> {
    let t = lossy(s);
    js::trim(&t).split(cc_cad::js::is_ws).filter(|w| !w.is_empty()).map(str::to_string).collect()
}
/// `readLandXmlSurfaces(text)`: `{ unit, surfaces: [{ name, pts, faces, breaklines, invisible }], notes }`; a note is `{ key, vars }` (the
/// JS makes the text of it with `t(key, vars)`; a surface without a name is `{ key: "res.lx.surface", vars: { n } }` in `name_key`). Err is the
/// error key (`res.err.landxml`), or the text of an XML error.
pub fn read_land_xml_surfaces(text: &str) -> Result<J, String> {
    let doc: Doc = parse_xml(&u16s(text))?;
    let root = doc.node(0).and_then(|d| d.children.first().copied());
    if root.is_none() {
        // the JS parser throws an XmlError (no key) when the text has no element
        return Err("xml: no root element".into());
    }
    let rn = root.and_then(|r| doc.node(r));
    if rn.map(|n| lossy(&n.name)).as_deref() != Some("LandXML") {
        return Err("res.err.landxml".into());
    }
    let s16 = |v: Option<&[u16]>| v.map(lossy);
    let mut notes: Vec<J> = vec![];
    let u = doc.kid(root, "Units");
    let uel = u.and_then(|u| doc.kid(Some(u), "Metric").or_else(|| doc.kid(Some(u), "Imperial")));
    let uel_name = uel.and_then(|e| doc.node(e)).map(|n| lossy(&n.name));
    let lin_attr = s16(doc.attr(uel, "linearUnit")).filter(|s| !s.is_empty());
    let lin = lin_attr.unwrap_or_else(|| if uel_name.as_deref() == Some("Imperial") { "foot".into() } else { "meter".into() });
    let known = lx_unit(&lin);
    let (unit, k) = known.unwrap_or(if uel_name.as_deref() == Some("Imperial") { ("ft", 1.0) } else { ("m", 1.0) });
    if known.is_none() {
        notes.push(json!({ "key": "res.lx.unit", "vars": { "unit": lin } }));
    }
    let nez = |s: &[u16]| -> Option<J> {
        let v: Vec<f64> = words(s).iter().map(|w| str_num(w)).collect();
        (v.len() >= 3 && v.iter().all(|x| x.is_finite())).then(|| json!({ "x": jnum(v[1] * k), "y": jnum(v[0] * k), "z": jnum(v[2] * k) }))
    };
    let text_of =
        |n: Option<usize>| -> Vec<u16> { n.and_then(|n| doc.node(n)).map_or(vec![], |x| lossy(&x.text).trim().encode_utf16().collect()) };
    let mut surfaces: Vec<J> = vec![];
    for s in doc.kids(doc.kid(root, "Surfaces"), "Surface") {
        let sn = Some(s);
        let name_attr = s16(doc.attr(sn, "name")).filter(|x| !x.is_empty());
        let name = name_attr.clone().unwrap_or_else(|| "res.lx.surface".to_string());
        let name_vars = if name_attr.is_none() { json!({ "n": surfaces.len() + 1 }) } else { J::Null };
        let d = doc.kid(sn, "Definition");
        let surf_type = s16(doc.attr(d, "surfType")).filter(|x| !x.is_empty());
        if d.is_none() || surf_type.is_some_and(|t| t != "TIN") {
            notes.push(json!({ "key": "res.lx.notin", "vars": { "name": name } }));
            continue;
        }
        let mut ids2: Vec<(String, usize)> = vec![];
        let mut pts: Vec<J> = vec![];
        for p in doc.kids(doc.kid(d, "Pnts"), "P") {
            let Some(q) = nez(&text_of(Some(p))) else { continue };
            let id = s16(doc.attr(Some(p), "id")).unwrap_or_else(|| "undefined".into());
            match ids2.iter_mut().find(|(k, _)| *k == id) {
                Some(e) => e.1 = pts.len(),
                None => ids2.push((id, pts.len())),
            }
            pts.push(q);
        }
        let mut faces: Vec<J> = vec![];
        let mut invisible = 0;
        for f in doc.kids(doc.kid(d, "Faces"), "F") {
            if s16(doc.attr(Some(f), "i")).as_deref() == Some("1") {
                invisible += 1;
                continue;
            }
            let ws = words(&text_of(Some(f)));
            let idx: Vec<Option<usize>> = ws.iter().map(|w| ids2.iter().find(|(k, _)| k == w).map(|e| e.1)).collect();
            if idx.len() == 3 && idx.iter().all(Option::is_some) {
                faces.push(json!(idx));
            }
        }
        let mut breaklines: Vec<J> = vec![];
        let sd = doc.kid(sn, "SourceData");
        let bl = sd.and_then(|sd| doc.kid(Some(sd), "Breaklines"));
        for b in if bl.is_some() { doc.kids(bl, "Breakline") } else { vec![] } {
            let Some(list) = doc.kid(Some(b), "PntList3D") else { continue };
            let v: Vec<f64> = words(&text_of(Some(list))).iter().map(|w| str_num(w)).collect();
            let mut line: Vec<J> = vec![];
            let mut i = 0;
            while i + 2 < v.len() {
                line.push(json!({ "x": jnum(v[i + 1] * k), "y": jnum(v[i] * k), "z": jnum(v[i + 2] * k) }));
                i += 3;
            }
            if line.len() >= 2 {
                breaklines.push(J::Array(line));
            }
        }
        if pts.len() < 3 {
            notes.push(json!({ "key": "res.lx.empty", "vars": { "name": name } }));
            continue;
        }
        surfaces.push(json!({ "name": jstr(&name), "nameVars": name_vars, "pts": pts, "faces": faces, "breaklines": breaklines, "invisible": invisible }));
    }
    if surfaces.is_empty() {
        return Err("res.err.landxml".into());
    }
    let mut o = Map::new();
    o.insert("unit".into(), jstr(unit));
    o.insert("surfaces".into(), J::Array(surfaces));
    o.insert("notes".into(), J::Array(notes));
    Ok(J::Object(o))
}
