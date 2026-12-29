//! terrain-objects.js `clippedPart` (0.13 FX.799): an object that a clip boundary cuts becomes one part per piece left, each its own
//! surface with the cut-out holes open, joined as one terrain-shaped build ([`crate::terrain_objects::join_parts`]).

use crate::geo::{P2, P3};
use crate::grading::Patch;
use crate::i18n::F;
use crate::terrain_objects::{TerrainShape, join_parts};
use crate::tin::{Breakline, ZPt, build_surface, point_in_poly, surface_from_faces};
use serde_json::{Value, json};

/// `clippedPart(obj, pt, t)`: `obj` = `{ kind, id, name }` and `pt` the object's patch cut to its clip shapes (the first piece; `more` holds
/// the others, `clip_rings` a piece's outer ring and holes). `t` = the app's words.
pub fn clipped_part(obj: &Value, pt: &Patch, t: &dyn Fn(&str, &[(&str, F)]) -> String) -> TerrainShape {
    if !pt.problems.is_empty() {
        return TerrainShape::failed(Some(obj.clone()), pt.problems.clone());
    }
    let name = crate::js::string_of(obj.get("name"));
    let Some(region) = pt.region.as_ref().filter(|r| r.len() >= 3) else {
        return TerrainShape::failed(Some(obj.clone()), vec![t("tn.obj.clipped", &[("name", F::from(name.as_str()))])]);
    };
    let _ = region;
    let mut parts: Vec<TerrainShape> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for piece in std::iter::once(pt).chain(pt.more.iter()) {
        let rings: Vec<Vec<P3>> = match piece.clip_rings.as_ref().filter(|r| !r.is_empty()) {
            Some(r) => r.clone(),
            None => vec![piece.region.clone().unwrap_or_default()],
        };
        let outer = rings.first().cloned().unwrap_or_default();
        let holes: Vec<Vec<P3>> = rings.iter().skip(1).cloned().collect();
        let breaklines: Vec<Breakline> = piece.breaklines.iter().filter(|b| b.pts.len() >= 2 && b.name != "clip-ground").cloned().collect();
        let points: Vec<ZPt> = piece.points.iter().map(|p| ZPt { x: p.x, y: p.y, z: Some(p.z) }).collect();
        let boundary: Vec<P2> = outer.iter().map(|p| P2 { x: p.x, y: p.y }).collect();
        let r = build_surface(&points, &breaklines, Some(&boundary), 0.0);
        let Some(mut sf) = r.surface else {
            if r.report.errors.is_empty() {
                notes.push(t("tn.err.flat", &[]));
            } else {
                notes.extend(r.report.errors);
            }
            continue;
        };
        if !holes.is_empty() {
            let (fp, ff) = sf.to_faces();
            let in_hole = |x: f64, y: f64| holes.iter().any(|h| point_in_poly(x, y, h));
            let faces: Vec<Vec<f64>> = ff
                .iter()
                .filter(|f| {
                    let (a, b, c) = (fp.get(f[0] as usize), fp.get(f[1] as usize), fp.get(f[2] as usize));
                    match (a, b, c) {
                        (Some(a), Some(b), Some(c)) => !in_hole((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0),
                        _ => true,
                    }
                })
                .map(|f| vec![f64::from(f[0]), f64::from(f[1]), f64::from(f[2])])
                .collect();
            let s2 =
                if faces.is_empty() { None } else { surface_from_faces(&fp.iter().map(|p| Some(*p)).collect::<Vec<_>>(), &faces).surface };
            let Some(s2) = s2 else {
                notes.push(t("tn.err.holes", &[]));
                continue;
            };
            sf = s2;
        }
        let st = sf.stats();
        let stats = json!({ "points": st.points, "triangles": st.triangles, "minZ": st.min_z, "maxZ": st.max_z, "area2d": st.area2d, "area3d": st.area3d });
        let zz = |p: &P3| P3 { x: p.x, y: p.y, z: if p.z.is_finite() { p.z } else { sf.elevation_at(p.x, p.y, 1e-6).unwrap_or(0.0) } };
        let outer_z: Vec<P3> = outer.iter().map(zz).collect();
        let holes_z: Vec<Vec<P3>> = holes.iter().map(|h| h.iter().map(zz).collect()).collect();
        let data_breaklines = breaklines
            .iter()
            .map(|b| json!({ "name": b.name, "pts": b.pts.iter().map(|p| json!({ "x": p.x, "y": p.y, "z": p.z })).collect::<Vec<_>>() }))
            .collect();
        parts.push(TerrainShape {
            surface: Some(sf),
            problems: Vec::new(),
            notes: r.report.notes,
            outer: Some(outer_z),
            holes: holes_z,
            stats: Some(stats),
            counts_features: breaklines.len(),
            counts_points: points.len(),
            data_breaklines,
            data_points: Vec::new(),
            object: Some(obj.clone()),
            gone: false,
            parts: Vec::new(),
            clipped: false,
        });
    }
    if parts.is_empty() {
        let problems = if notes.is_empty() { vec![t("tn.err.flat", &[])] } else { notes };
        return TerrainShape::failed(Some(obj.clone()), problems);
    }
    let mut b = join_parts(parts, Vec::new(), Vec::new());
    b.object = Some(obj.clone());
    b.clipped = true;
    b
}
