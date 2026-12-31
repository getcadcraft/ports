//! site3d.js `siteInput(project)` (0.17.0), the part that fills [`SiteExt`] from the Project: the corridors' closed bodies (their sections
//! with `det` and `comps`, the junction corner fills, the clip each body is cut to, its warnings), the retaining walls of the graded
//! items, the terrain templates on their surfaces (site3d-templates.js `terrainTplInput`), the Landscape workspace's paving, paths,
//! ramps and wall / kerb / step bodies (site3d-landscape.js `landscapeInput`'s `hard`), the pipe network's structure types and the
//! element styles' colours for template components and pad walls (`bodyLooks3D`).
//!
//! The plants (site3d-landscape.js `landscapeInput`'s `plants`: the plant list, the beds, hedges and planted areas filled, each at its size for
//! the stage the workspace shows) are filled by [`landscape_plants`] from the palette, or from the species list the host passes (the seed
//! list is [`crate::plants_seed::plants_seed`]); a record's own 3D model (`plants3d: 'own'`) is not read.
//!
//! The turnouts' diverging rails (`turnouts`) come from [`Project::turnouts_3d`](crate::project::Project::turnouts_3d) (project_rail.rs).
//!
//! Not filled (the Rust Project has nothing to build them from): `tracks` (the corridor engine has no railway tracks, so no section
//! carries `track`), the stand-in corridors of a project with no existing ground, and the spot levels, solar tables and pits.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::geo::{P2, P3};
use crate::js::{arr, truthy};
use crate::landscape_planted::placed;
use crate::landscape_planting::{Index, species_index, unit_m};
use crate::project::{GradedItem, Project};
use crate::site3d_ext::{CorrExt, SiteExt, TplExt};
use crate::site3d_landscape::{Owner, Plant};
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

/// A stand-in corridor (`Project::stand_in_corridors`, a JSON object) as the closed bodies read it.
pub fn corridor_ext_value(x: &Value) -> CorrExt {
    CorrExt {
        id: x.get("id").cloned(),
        name: x.get("name").cloned(),
        sections: arr(x.get("sections3d")).to_vec(),
        corner_fill: arr(x.get("cornerFill")).to_vec(),
        clip: None,
        warnings: arr(x.get("warnings"))
            .iter()
            .map(|w| w.get("text").or(Some(w)).map_or_else(String::new, crate::js::to_js_string))
            .collect(),
    }
}

/// The feature lines of a stand-in corridor: `lines` is `{ name: [{ x, y, z }] }`.
pub fn lines_of_value(x: &Value) -> Vec<(String, Vec<P3>)> {
    x.get("lines")
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), arr(Some(v)).iter().map(crate::geo::read_p3).collect())).collect())
        .unwrap_or_default()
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

/// `displayName(sp, 'en')`: the English name, else the botanical one.
fn display_name_en(sp: &Value) -> Value {
    let n = sp.get("names");
    let pick = n.and_then(|n| n.get("en")).filter(|v| truthy(Some(v)));
    pick.or_else(|| sp.get("botanical")).cloned().unwrap_or(Value::Null)
}

/// site3d-landscape.js `landscapeInput(project, { species, zAt })`, the plants: every plant of the project (single plants, beds, hedges,
/// planted areas) whose species is in the list, with its size at the stage the workspace shows (metres turned to project units), its
/// ground elevation, and the owner it is picked as. `species` is the host's plant list (an index by key); without it the project's own
/// palette. Returns the plants and how many were of a species that is not in the list.
pub fn landscape_plants(state: &Value, species: Option<&Index>, z_at: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> (Vec<Plant>, usize) {
    let Some(ls) = state.get("landscape").filter(|l| truthy(Some(l))) else { return (Vec::new(), 0) };
    let units = crate::js::to_js_string(state.get("units").unwrap_or(&Value::Null));
    let own_index;
    let index = match species {
        Some(i) => i,
        None => {
            own_index = species_index(&[], arr(ls.get("palette")));
            &own_index
        }
    };
    let k = unit_m(&units);
    let which = ls.get("show").filter(|v| truthy(Some(v))).and_then(Value::as_str).unwrap_or("mature").to_string();
    let simple = ls.get("plants3d").and_then(Value::as_str) == Some("simple");
    let mut owners: std::collections::HashMap<String, Owner> = std::collections::HashMap::new();
    let (mut out, mut unknown) = (Vec::new(), 0usize);
    for p in placed(ls, index, &units, z_at) {
        let Some(sp) = index.get(&p.key) else {
            unknown += 1;
            continue;
        };
        let (h, s) = cc_m3d::plants::size_of(sp, &which);
        let id_text = crate::js::string_of(Some(&p.id));
        let owner = owners
            .entry(format!("{}:{id_text}", p.from))
            .or_insert_with(|| {
                let list = match p.from {
                    "plant" => "plants",
                    "bed" => "beds",
                    "area" => "areas",
                    _ => "hedges",
                };
                let rec = arr(ls.get(list)).iter().find(|x| x.get("id") == Some(&p.id));
                let name = if p.from == "plant" { Some(display_name_en(sp)) } else { rec.and_then(|r| r.get("name")).cloned() };
                let name = name.filter(|n| truthy(Some(n))).unwrap_or_else(|| p.id.clone());
                let kind = if p.from == "area" { "ls-pa".to_string() } else { format!("ls-{}", p.from) };
                Owner { kind, id: Some(p.id.clone()), name: Some(name) }
            })
            .clone();
        let text = |k: &str| sp.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        out.push(Plant {
            x: p.x,
            y: p.y,
            z: p.z.filter(|z| z.is_finite()),
            h: h / k,
            s: s / k,
            type_: text("type"),
            form: text("form"),
            foliage: text("foliage"),
            owner,
            seed: format!("{id_text}:{}", out.len()),
            own: None,
            simple,
        });
    }
    (out, unknown)
}

/// Fills `ext` from the project (see the module header for what stays empty).
pub fn fill_ext(project: &mut Project, ext: &mut SiteExt) {
    fill_ext_with(project, ext, None);
}

/// [`fill_ext`] with the host's plant list (`siteInput(project, { species })`).
pub fn fill_ext_with(project: &mut Project, ext: &mut SiteExt, species: Option<&Index>) {
    let _ = fill_ext_on(project, ext, species, None);
}

/// [`fill_ext_with`] on the ground of the scene: `cut` is the existing ground with the pits dug out of it (`pitScene(project).ground`), which
/// the plants stand on when there is no graded surface; then the saved solar arrays, the pits and the corridors built as tracks.
pub fn fill_ext_on(project: &mut Project, ext: &mut SiteExt, species: Option<&Index>, cut: Option<&crate::tin::Surface>) -> Vec<Value> {
    let g = project.graded();
    let has_eg = project.eg().surface.is_some();
    {
        let eg = project.eg();
        let surf = g.surface.as_deref().or(cut).or(eg.surface.as_ref());
        let z_at = |x: f64, y: f64| surf.and_then(|s| s.elevation_at(x, y, 1e-6)).filter(|z| z.is_finite());
        let (plants, unknown) = landscape_plants(&project.state, species, if surf.is_some() { Some(&z_at) } else { None });
        ext.plants = plants;
        ext.plants_unknown = unknown;
    }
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
    ext.turnouts = project.turnouts_3d();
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
    // 0.8 EG.15: the saved ground PV arrays as tables on the terrain (`solarInput`)
    let arrays: Vec<Value> = arr(project.state.get("solar").and_then(|s| s.get("arrays"))).to_vec();
    ext.solar = arrays
        .iter()
        .map(|a| json!({ "id": a.get("id"), "name": a.get("name"), "plan": (*crate::solar_run::plan_array(project, a)).clone() }))
        .filter(|x| truthy(x["plan"].get("ok")) && truthy(x["plan"].get("count")))
        .collect();
    // 0.7.1 71.26: corridors built as railway tracks (`railInput`): the project's own, or the stand-in ones when there is no existing ground
    let items: Vec<Value> = if has_eg {
        g.items
            .iter()
            .map(|x| json!({ "id": x.id, "name": x.name, "kind": x.kind, "rail": x.info.get("rail"), "sections": x.sections3d }))
            .collect()
    } else {
        project.stand_in_corridors()
    };
    ext.tracks = crate::site3d_rail::rail_input(&items);
    let stand_in: Vec<Value> = if has_eg { Vec::new() } else { items };
    if !has_eg {
        ext.cbodies = stand_in.iter().map(corridor_ext_value).collect();
    }
    let styles = Arc::new(crate::element_styles::styles_of(Some(&project.state)));
    if !styles.is_empty() {
        let state = Arc::new(project.state.clone());
        let (s1, st1) = (styles.clone(), state.clone());
        ext.component_color = Some(Box::new(move |cp| crate::element_scene::body_looks_3d(&st1, &s1).component(cp)));
        ext.wall_color = Some(Box::new(move |o| crate::element_scene::body_looks_3d(&state, &styles).wall(o)));
    }
    stand_in
}
