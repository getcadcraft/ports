//! site3d.js `siteInput(project)` (0.17.0), the part that fills [`SiteExt`] from the Project: the corridors' closed bodies (their sections
//! with `det` and `comps`, the junction corner fills, the clip each body is cut to, its warnings), the retaining walls of the graded
//! items, the terrain templates on their surfaces (site3d-templates.js `terrainTplInput`), the Landscape workspace's paving, paths,
//! ramps and wall / kerb / step bodies (site3d-landscape.js `landscapeInput`'s `hard`), the pipe network's structure types and the
//! element styles' colours for template components and pad walls (`bodyLooks3D`).
//!
//! Not filled (the Rust Project has nothing to build them from): `tracks` (the corridor engine has no railway tracks, so no section
//! carries `track`), `plants` (the plant list and its species seed table, `landscape/plants-seed.json`, and the planted areas' fill are not
//! ported), the stand-in corridors of a project with no existing ground, and the spot levels, solar tables and pits.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::geo::P2;
use crate::js::{arr, truthy};
use crate::landscape_planting::unit_m;
use crate::project::{GradedItem, Project};
use crate::site3d_ext::{CorrExt, SiteExt, TplExt};
use crate::site3d_landscape::Owner;
use crate::site3d_templates::Layer;
use crate::tin::Surface;

fn ring_of(v: &Value) -> Vec<P2> {
    arr(Some(v)).iter().filter_map(|p| Some(P2 { x: p.get("x")?.as_f64()?, y: p.get("y")?.as_f64()? })).collect()
}

/// A corridor item as the closed bodies read it, or `None` for one the view does not build a body for (`x.clip?.after === 0`).
pub fn corridor_ext(it: &GradedItem) -> Option<CorrExt> {
    if !matches!(it.kind, "corridor" | "ftemplate") || !it.info.get("lines").is_some_and(Value::is_object) {
        return None;
    }
    if it.info.get("clip").and_then(|c| c.get("after")).and_then(Value::as_f64) == Some(0.0) {
        return None;
    }
    let clip = it.shown.as_ref().and_then(|s| s.get("own")).filter(|o| o.is_array()).map(|o| arr(Some(o)).iter().map(ring_of).collect());
    let warnings =
        arr(it.info.get("warnings")).iter().map(|w| w.get("text").or(Some(w)).map_or_else(String::new, crate::js::to_js_string)).collect();
    Some(CorrExt {
        id: Some(it.id.clone()),
        name: Some(Value::String(it.name.clone())),
        sections: it.sections3d.clone(),
        corner_fill: arr(it.info.get("cornerFill")).to_vec(),
        clip,
        warnings,
    })
}

impl Project {
    /// `terrainTplInput(project, eg, fg)`: each terrain template with a quantity on its surface and its shapes (a template with several
    /// shapes is one row per shape; a hole of one is a hole of all).
    pub fn terrain_tpl_input(&mut self) -> Vec<TplExt> {
        let rows = self.terrain_results();
        if rows.is_empty() {
            return Vec::new();
        }
        let eg = self.eg();
        let g = self.graded();
        let fg_s: Option<Surface> = g.surface.as_deref().cloned();
        let eg_s: Option<Surface> = eg.surface.clone();
        let tns: Vec<Value> = arr(self.state.get("terrains")).to_vec();
        let mut out = Vec::new();
        for r in rows {
            let q = r.get("q").filter(|q| q.is_object());
            let layers: Vec<Layer> = arr(q.and_then(|q| q.get("layers"))).iter().map(Layer::read).collect();
            if q.and_then(|q| q.get("ok")) != Some(&Value::Bool(true)) || layers.is_empty() {
                continue;
            }
            let surf: Option<Surface> = if let Some(tid) = r.get("terrain").and_then(Value::as_str) {
                tns.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(tid)).and_then(|t| self.terrain_built(t).surface.clone())
            } else if r.get("surface").and_then(Value::as_str) == Some("fg") {
                fg_s.clone().or_else(|| eg_s.clone())
            } else {
                eg_s.clone()
            };
            let Some(region) = self.tt_region(&r) else { continue };
            let Some(surf) = surf else { continue };
            let (inc, exc): (Vec<Value>, Vec<Value>) = match &region {
                Some(reg) => (arr(reg.get("inc")).to_vec(), arr(reg.get("exc")).to_vec()),
                None => (Vec::new(), Vec::new()),
            };
            let mut shapes: Vec<(Vec<P2>, Vec<Vec<P2>>)> = inc
                .iter()
                .map(|q| (arr(q.get("ext")).first().map(ring_of).unwrap_or_default(), arr(q.get("holes")).iter().map(ring_of).collect()))
                .collect();
            let excl: Vec<Vec<P2>> = exc
                .iter()
                .flat_map(|q| arr(q.get("ext")).iter().chain(arr(q.get("holes")).iter()).map(ring_of).collect::<Vec<_>>())
                .collect();
            if shapes.is_empty() {
                let b = surf.bounds();
                shapes.push((
                    vec![
                        P2 { x: b.min_x, y: b.min_y },
                        P2 { x: b.max_x, y: b.min_y },
                        P2 { x: b.max_x, y: b.max_y },
                        P2 { x: b.min_x, y: b.max_y },
                    ],
                    Vec::new(),
                ));
            }
            let clip_kind = r.get("clip").and_then(|c| c.get("kind")).and_then(Value::as_str);
            let clip_id = r.get("clip").and_then(|c| c.get("id"));
            let one = match clip_kind {
                Some("pad") => arr(self.state.get("pads")).iter().find(|x| x.get("id") == clip_id).cloned(),
                Some("feature") => arr(self.state.get("features")).iter().find(|x| x.get("id") == clip_id).cloned(),
                _ => None,
            };
            let single = shapes.len() == 1 && excl.is_empty() && shapes.first().is_some_and(|s| s.1.is_empty());
            let src = if single { one } else { None };
            let surf = Arc::new(surf);
            for (shape, sh_holes) in &shapes {
                let skip: Option<Box<dyn Fn(f64, f64) -> bool + Send + Sync>> = if !exc.is_empty() || !sh_holes.is_empty() {
                    let own = sh_holes.clone();
                    let region = json!({ "inc": [], "exc": exc });
                    let has_exc = !exc.is_empty();
                    Some(Box::new(move |x, y| {
                        own.iter().any(|h| crate::tin::point_in_poly(x, y, h))
                            || (has_exc && !crate::terrain_regions::region_has(Some(&region), x, y))
                    }))
                } else {
                    None
                };
                let mut holes = sh_holes.clone();
                holes.extend(excl.iter().cloned());
                let owner = match &src {
                    Some(s) => Owner { kind: clip_kind.unwrap_or("").to_string(), id: s.get("id").cloned(), name: s.get("name").cloned() },
                    None => Owner { kind: "terrain-template".into(), id: r.get("id").cloned(), name: r.get("name").cloned() },
                };
                out.push(TplExt {
                    name: r.get("name").cloned(),
                    shape: shape.clone(),
                    holes,
                    skip,
                    surf: surf.clone(),
                    layers: layers.clone(),
                    owner,
                });
            }
        }
        out
    }

    /// `landscapeInput(project, …).hard`: the Landscape workspace's paving, paths, ramps and wall / kerb / step bodies on the ground.
    pub fn hard_input(&mut self) -> Vec<Value> {
        let Some(ls) = self.state.get("landscape").filter(|l| l.is_object()).cloned() else { return Vec::new() };
        let units = crate::js::to_js_string(self.state.get("units").unwrap_or(&Value::Null));
        let eg = self.eg();
        let g = self.graded();
        let eg_s: Option<&Surface> = eg.surface.as_ref();
        let ground: Option<&Surface> = g.surface.as_deref().or(eg_s);
        let z_at = |x: f64, y: f64| ground.and_then(|s| s.elevation_at(x, y, 1e-6)).filter(|z| z.is_finite());
        let surface: Option<&dyn Fn(f64, f64) -> Option<f64>> = if ground.is_some() { Some(&z_at) } else { None };
        let k = unit_m(&units);
        // 0.10.1 #1977: the bodies of the roads as built: a path stops at a road's outer edge
        let roads: Vec<Vec<P2>> = g
            .items
            .iter()
            .filter(|x| {
                x.kind == "corridor"
                    && x.info.get("sections").and_then(Value::as_array).is_some_and(|s| s.len() >= 2)
                    && x.problems.is_empty()
            })
            .filter_map(|x| crate::junction::body_of(&x.info))
            .map(|b| arr(b.get("poly")).iter().map(|p| P2 { x: crate::js::number(p.get("x")), y: crate::js::number(p.get("y")) }).collect())
            .collect();
        let els: Vec<Value> = crate::hardscape::hard_elements(Some(&ls), surface, &units);
        let mut out = Vec::new();
        for h in arr(ls.get("hardscape")) {
            let id = h.get("id").cloned().unwrap_or(Value::Null);
            let name = h.get("name").filter(|n| truthy(Some(n))).cloned().unwrap_or_else(|| id.clone());
            let owner = json!({ "kind": "ls-hard", "id": id, "name": name });
            let th0: f64 =
                arr(h.get("layers")).iter().map(|l| crate::js::number(l.get("thickness"))).map(|v| if v.is_nan() { 0.0 } else { v }).sum();
            let th = if th0 != 0.0 { th0 } else { 0.1 / k };
            match h.get("kind").and_then(Value::as_str) {
                Some("paving") => {
                    let top = crate::hardscape::paving_surface(h, surface).to_json();
                    out.push(json!({ "kind": "paving", "owner": owner, "top": top["corners"], "th": th }));
                }
                Some("path") => {
                    let st = crate::hardscape::path_strip(h, surface, Some(&roads)).to_json();
                    for r in arr(st.get("runs")) {
                        out.push(json!({ "kind": "path", "owner": owner, "left": r["left"], "right": r["right"], "th": th }));
                    }
                }
                Some("ramp") => {
                    let lay = crate::hardscape::ramp_layout(h, surface, &units);
                    out.push(json!({ "kind": "ramp", "owner": owner, "pts": h.get("pts"), "width": h.get("width"), "landing": h.get("landing"), "lay": lay, "slab": 0.15 / k }));
                }
                kind => {
                    if let Some(e) = els.iter().find(|e| e.get("tag") == h.get("id")) {
                        out.push(json!({ "kind": kind, "owner": owner, "el": e }));
                    }
                }
            }
        }
        out
    }
}

/// Fills `ext` from the project (see the module header for what stays empty).
pub fn fill_ext(project: &mut Project, ext: &mut SiteExt) {
    let g = project.graded();
    let has_eg = project.eg().surface.is_some();
    if has_eg {
        ext.cbodies = g.items.iter().filter_map(corridor_ext).collect();
    }
    // 0.7.1 71.22: retaining walls of pads and Landscape platforms / berms
    ext.walls = g
        .items
        .iter()
        .filter(|x| x.info.get("walls").and_then(Value::as_array).is_some_and(|w| !w.is_empty()))
        .map(|x| {
            let kind = if x.kind == "pad" { "pad" } else { "ls-grade" };
            json!({ "walls": x.info.get("walls"), "owner": { "kind": kind, "id": x.id, "name": x.name } })
        })
        .collect();
    ext.terrain_tpl = project.terrain_tpl_input();
    ext.hard = project.hard_input();
    if let Some(net) = project.state.get("network").filter(|n| truthy(Some(n))) {
        ext.struct_types = arr(net.get("types")).to_vec();
        ext.struct_type_of = arr(net.get("structures"))
            .iter()
            .filter(|s| truthy(s.get("type")))
            .filter_map(|s| Some((s.get("id").map(crate::js::to_js_string)?, crate::js::to_js_string(s.get("type")?))))
            .collect();
    }
    let styles = Arc::new(crate::element_styles::styles_of(Some(&project.state)));
    if !styles.is_empty() {
        let state = Arc::new(project.state.clone());
        let (s1, st1) = (styles.clone(), state.clone());
        ext.component_color = Some(Box::new(move |cp| crate::element_scene::body_looks_3d(&st1, &s1).component(cp)));
        ext.wall_color = Some(Box::new(move |o| crate::element_scene::body_looks_3d(&state, &styles).wall(o)));
    }
}
