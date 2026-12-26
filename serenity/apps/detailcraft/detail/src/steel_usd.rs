//! `usd-detailcraft.js` — the steel model as OpenUSD (0.7 XF.8; docs/USD-CONVENTIONS.md § 10).
//!
//! One Xform per assembly (kind component; its assembly mark, else the main part's name) holding its parts (kind subcomponent): the
//! main member and every part attached to it (plates of connections, stair parts). Each part is its section extruded along its
//! frame, copes cut as the 3D view cuts them (the section clipped where a cope runs), caps triangulated (hollow sections keep their
//! hole), in metres, Z up. On each part: `ifc:class`, `cadcraft:mark`, `cadcraft:profile`, `cadcraft:grade`, `cadcraft:length` (m)
//! and `cadcraft:weight` (kg, gross). Not in the meshes: bolt holes, bolts, welds and footings (they are in the IFC, NC and BOM
//! outputs) — the report says so.

use crate::build::{Built, Part};
use crate::geom::{Frame, V3, clip_loop_v, to_world};
use crate::marks::Marks;
use crate::usd_build::UsdBuilder;
use crate::usd_sdf::v;
use serde_json::{Value, json};

/// What the export reports: parts and assemblies written, and what the meshes leave out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SteelUsdReport {
    pub parts: usize,
    pub assemblies: usize,
    pub notes: Vec<&'static str>,
}

fn metres(p: V3) -> [f64; 3] {
    [p[0] / 1000.0, p[1] / 1000.0, p[2] / 1000.0]
}

fn area(l: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for (i, a) in l.iter().enumerate() {
        let b = l.get((i + 1) % l.len()).copied().unwrap_or(*a);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// A part's solid: its section loops extruded from x = 0 to its length, split where copes start, in metres: the mesh as
/// `{ points, counts, indices }` (points rounded to float32, as the JS holds them), or None.
pub fn part_mesh(p: &Part) -> Option<Value> {
    // FX.852: a shaped plate is its outline extruded through the thickness (the same frame turn as clash.js)
    let t = p.profile.t.unwrap_or(f64::NAN);
    let (loops, length, voff, frame, cuts, end_cuts): (Vec<Vec<[f64; 2]>>, f64, f64, Frame, &[crate::state::Cut], bool) = match &p.outline {
        Some(o) => {
            let mut ls = vec![crate::plate_shape::tessellate_loop(o.get("pts").unwrap_or(&Value::Null), 7.5)];
            for l in o.get("inner").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
                ls.push(crate::plate_shape::tessellate_loop(l, 7.5));
            }
            let f = &p.frame;
            let k = p.voff - t / 2.0;
            let o3 = [f.o[0] + f.v[0] * k, f.o[1] + f.v[1] * k, f.o[2] + f.v[2] * k];
            (ls, t, 0.0, Frame { o: o3, x: f.v, u: f.x, v: f.u, len: f.len }, &[], false)
        }
        None => (p.profile.loops.clone(), p.length, p.voff, p.frame, p.cuts.as_slice(), true),
    };
    if loops.is_empty() || !(length > 0.0) {
        return None;
    }
    let depth = p.profile.depth;
    let mut xs: Vec<f64> = vec![0.0, length];
    for c in cuts {
        xs.push(if c.end == "start" { crate::js::min(c.length, length) } else { crate::js::max(length - c.length, 0.0) });
    }
    xs.sort_by(|a, b| crate::js::ord(a - b));
    xs.dedup();
    let (mut pts, mut counts, mut index): (Vec<f64>, Vec<i64>, Vec<i64>) = (Vec::new(), Vec::new(), Vec::new());
    // a mitre's end (0.7.1 71.20): the end ring sits on its cut face
    let cut_x = |x: f64, u: f64, v: f64| -> f64 {
        let ec = p.end_cuts.as_ref().filter(|_| end_cuts);
        if let Some(f) = ec.and_then(|e| e.start.as_ref()).filter(|_| x == 0.0) {
            f.x0 + f.ku * u + f.kv * v
        } else if let Some(f) = ec.and_then(|e| e.end.as_ref()).filter(|_| x == length) {
            f.x0 + f.ku * u + f.kv * v
        } else {
            x
        }
    };
    let vert = |pts: &mut Vec<f64>, x: f64, u: f64, v: f64| -> i64 {
        let m = metres(to_world(&frame, cut_x(x, u, v), u, v, voff));
        pts.extend(m.iter().map(|c| f64::from(*c as f32)));
        (pts.len() / 3) as i64 - 1
    };
    for w in xs.windows(2) {
        let (a, z) = (w[0], w[1]);
        if z - a < 0.01 {
            continue;
        }
        let mid = (a + z) / 2.0;
        let mut ls: Vec<Vec<[f64; 2]>> = loops.clone();
        for c in cuts {
            let in_cope = if c.end == "start" { mid < c.length } else { mid > length - c.length };
            if !in_cope {
                continue;
            }
            let first = ls.first().map(|l| {
                if c.side == "top" { clip_loop_v(l, depth / 2.0 - c.depth, true) } else { clip_loop_v(l, -depth / 2.0 + c.depth, false) }
            });
            ls = first.into_iter().filter(|l| !l.is_empty()).collect();
        }
        if ls.first().is_none_or(|l| l.len() < 3) {
            continue;
        }
        // outer loop counter-clockwise in (u, v), holes clockwise: then (u, v, x) right-handed puts every side face outward
        let ordered: Vec<Vec<[f64; 2]>> = ls
            .iter()
            .enumerate()
            .map(|(k, l)| if (k == 0) == (area(l) > 0.0) { l.clone() } else { l.iter().rev().copied().collect() })
            .collect();
        for l in &ordered {
            for (i, p1) in l.iter().enumerate() {
                let p2 = l.get((i + 1) % l.len()).copied().unwrap_or(*p1);
                let q = [
                    vert(&mut pts, a, p1[0], p1[1]),
                    vert(&mut pts, a, p2[0], p2[1]),
                    vert(&mut pts, z, p2[0], p2[1]),
                    vert(&mut pts, z, p1[0], p1[1]),
                ];
                counts.push(4);
                index.extend(q);
            }
        }
        // caps: one triangulation, used at both ends (the near end turned round)
        let mut flat: Vec<f64> = Vec::new();
        let mut holes: Vec<usize> = Vec::new();
        for (k, l) in ordered.iter().enumerate() {
            if k > 0 {
                holes.push(flat.len() / 2);
            }
            for q in l {
                flat.extend_from_slice(q);
            }
        }
        let tris = cc_m3d::earcut::earcut(&flat, &holes);
        let n = flat.len() / 2;
        let at = |pts: &mut Vec<f64>, x: f64| -> i64 {
            let base = (pts.len() / 3) as i64;
            for i in 0..n {
                vert(pts, x, flat.get(i * 2).copied().unwrap_or(f64::NAN), flat.get(i * 2 + 1).copied().unwrap_or(f64::NAN));
            }
            base
        };
        let b0 = at(&mut pts, a);
        let b1 = at(&mut pts, z);
        for t3 in tris.chunks_exact(3) {
            let (i0, mut i1, mut i2) = (t3[0], t3[1], t3[2]);
            let f = |i: usize, k: usize| flat.get(i * 2 + k).copied().unwrap_or(f64::NAN);
            let cr = (f(i1, 0) - f(i0, 0)) * (f(i2, 1) - f(i0, 1)) - (f(i1, 1) - f(i0, 1)) * (f(i2, 0) - f(i0, 0));
            if cr < 0.0 {
                std::mem::swap(&mut i1, &mut i2);
            }
            counts.extend([3, 3]);
            let (i0, i1, i2) = (i0 as i64, i1 as i64, i2 as i64);
            index.extend([b0 + i0, b0 + i2, b0 + i1]);
            index.extend([b1 + i0, b1 + i1, b1 + i2]);
        }
    }
    if counts.is_empty() {
        return None;
    }
    Some(json!({ "points": pts, "counts": counts, "indices": index }))
}

/// `steelUsd(built, marks, { format, name })` → (the file's bytes, the report). `format` is `usda`, `usdc` or `usdz`.
pub fn steel_usd(built: &Built, marks: Option<&Marks>, format: &str, name: &str) -> Result<(Vec<u8>, SteelUsdReport), String> {
    let e = |x: crate::usd_codec::UsdError| x.to_string();
    let mut b = UsdBuilder::new(&json!({ "app": "DetailCraft", "source": name, "doc": name })).map_err(e)?;
    let mut report = SteelUsdReport::default();
    let steel = b
        .material("Steel", &json!({ "base_color": [0.56, 0.57, 0.58], "base_metalness": 1, "specular_roughness": 0.45 }), None, None)
        .map_err(e)?;
    let main_of = |p: &Part| -> String {
        marks
            .and_then(|m| m.asm_of(&p.id))
            .map(str::to_string)
            .or_else(|| p.attach_to.clone().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| p.id.clone())
    };
    let mut groups: Vec<(String, Vec<&Part>)> = Vec::new();
    for p in &built.parts {
        let m = main_of(p);
        match groups.iter_mut().find(|(k, _)| *k == m) {
            Some(g) => g.1.push(p),
            None => groups.push((m, vec![p])),
        }
    }
    let unit = |u: &str| json!({ "customData": v("dictionary", json!({ "unit": v("string", json!(u)) })) });
    let custom = json!({ "custom": true, "uniform": true });
    let pick = |a: Option<String>, b: Option<String>, c: String| a.filter(|s| !s.is_empty()).or(b.filter(|s| !s.is_empty())).unwrap_or(c);
    let root = b.root.clone();
    for (main_id, parts) in &groups {
        let main = built.get(main_id).or_else(|| parts.first().copied());
        let amark = marks.and_then(|m| m.asm_mark(main_id)).map(str::to_string);
        let nm = pick(
            amark.clone(),
            main.and_then(|m| m.name.as_ref().map(ToString::to_string)),
            main.and_then(|m| m.role.clone()).unwrap_or_else(|| main_id.clone()),
        );
        let nm = if nm.is_empty() { main_id.clone() } else { nm };
        let ap = b.group(&root, &nm, &json!({ "kind": "component", "displayName": nm })).map_err(e)?;
        if let Some(a) = &amark {
            b.attr(&ap, "cadcraft:assemblyMark", "string", Some(&json!(a)), &custom).map_err(e)?;
        }
        report.assemblies += 1;
        for p in parts {
            let mark = marks.and_then(|m| m.part_mark(&p.id)).map(str::to_string);
            let pn = pick(
                mark.clone(),
                p.name.as_ref().map(ToString::to_string),
                p.role.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| p.id.clone()),
            );
            let pp = b.group(&ap, &pn, &json!({ "kind": "subcomponent", "displayName": pn })).map_err(e)?;
            b.attr(&pp, "ifc:class", "token", Some(&json!(p.ifc.unwrap_or("IfcMember"))), &custom).map_err(e)?;
            if let Some(m) = &mark {
                b.attr(&pp, "cadcraft:mark", "string", Some(&json!(m)), &custom).map_err(e)?;
            }
            b.attr(&pp, "cadcraft:profile", "string", Some(&json!(p.profile_name)), &custom).map_err(e)?;
            if !p.material.is_empty() {
                b.attr(&pp, "cadcraft:grade", "string", Some(&json!(p.material.to_string())), &custom).map_err(e)?;
            }
            let mut o = custom.clone();
            if let Some(m) = o.as_object_mut() {
                m.insert("meta".into(), unit("m"));
            }
            b.attr(&pp, "cadcraft:length", "double", Some(&json!(p.length / 1000.0)), &o).map_err(e)?;
            if p.weight.is_finite() {
                if let Some(m) = o.as_object_mut() {
                    m.insert("meta".into(), unit("kg"));
                }
                b.attr(&pp, "cadcraft:weight", "double", Some(&json!(p.weight)), &o).map_err(e)?;
            }
            if let Some(geo) = part_mesh(p) {
                b.mesh(&pp, "Body", &geo, &json!({ "material": steel })).map_err(e)?;
            }
            report.parts += 1;
        }
    }
    if !built.bolts.is_empty() {
        report.notes.push("bolts");
    }
    if !built.footings.is_empty() {
        report.notes.push("footings");
    }
    let data = if format == "usdz" { b.usdz(&[]).map_err(e)? } else { b.write(format).map_err(e)? };
    Ok((data, report))
}
