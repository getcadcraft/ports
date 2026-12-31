//! The 0.17.0 split of `buildSite3D` (site3d.js): `buildBodies3D` (site3d-bodies.js), the terrain templates and hardscape, and
//! `buildObjects3D` (site3d-objects.js), over what [`SiteExt`] carries: the corridors' sections (their closed bodies), retaining
//! walls, railway tracks and turnouts, spot levels, ground PV tables, open pits, terrain templates, the Landscape workspace's
//! paving and plants, building masses, the IFC reference elements and the pipe network's structure types (structs.js `structGeom`).
//! [`crate::site3d::build_site3d`] calls these in the JS order, so an empty `SiteExt` (what [`SiteInput::empty`] gives) draws what
//! the unsplit builder drew.
//!
//! One quirk of the JS is kept: `buildBodies3D` reads `ctx.units`, which `buildSite3D` does not put in its context, so the corridor
//! bodies' metres-per-unit is always 0.3048 (feet), also on a metre project.

use crate::js::JsHypot;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;

use crate::geo::P2;
use crate::js::{JsMath, arr, hypot3, truthy};
use crate::massing::{Mass, centroid, mass_height, mass_mesh};
use crate::massing_shape::shaped_mesh;
use crate::site3d::{Line, Mesh, Origin, Owner, Scene, Show, SiteInput, rgb};
use crate::site3d_clip::{ClipBuilder, Sink};
use crate::site3d_corridor_body::{BodyOpts, Comp, CorridorIn, MAX_BODY_TRIANGLES, corridor_body_mesh};
use crate::site3d_landscape::{
    Builder, LandscapeMesh, MAX_PLANTS_3D, Palette, Plant, PlantOpts, hard_mesh, plant_instances, wall_mesh_with,
};
use crate::site3d_rail::{RAIL_COLORS, Track, ballast_mesh, rail_mesh, sleeper_instances};
use crate::site3d_solar_pit::{PIT_COLORS, pit_lines, pit_mesh, solar_mesh};
use crate::site3d_templates::{Layer, TplIn, template_mesh};
use crate::tin::Surface;
use crate::tr;
use crate::units::fixed;

/// A corridor as `siteInput` hands it to the closed bodies: id, name, sections (with `det`, `comps`, `tie`), junction corner fills, the
/// clip boundaries its meshes are cut to, and its warnings (the `text` of each).
#[derive(Clone, Debug, Default)]
pub struct CorrExt {
    pub id: Option<Value>,
    pub name: Option<Value>,
    pub sections: Vec<Value>,
    pub corner_fill: Vec<Value>,
    pub clip: Option<Vec<Vec<P2>>>,
    pub warnings: Vec<String>,
}

/// A terrain template on its surface (`terrainTplInput`'s row).
pub struct TplExt {
    pub name: Option<Value>,
    pub shape: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
    pub skip: Option<Box<dyn Fn(f64, f64) -> bool + Send + Sync>>,
    pub surf: Arc<Surface>,
    pub layers: Vec<Layer>,
    pub owner: crate::site3d_landscape::Owner,
}

/// One building mass on its ground: `{ id, name, mass, z0, zBottom, shape }`.
pub struct MassIn {
    pub id: Option<Value>,
    pub name: Option<Value>,
    pub mass: Mass,
    pub z0: f64,
    pub z_bottom: f64,
    pub shape: Option<Value>,
}

/// An IFC reference element: positions (xyz per vertex, project coordinates) and triangle indices.
#[derive(Clone, Debug, Default)]
pub struct IfcRef {
    pub positions: Vec<f64>,
    pub indices: Vec<f64>,
}

/// The inputs of the 0.17.0 builders (every field may be empty).
#[derive(Default)]
pub struct SiteExt {
    pub cbodies: Vec<CorrExt>,
    /// `[{ walls: [{ pts: [{ x, y, ox, oy, top, bottom }], closed }], owner }]` (`input.walls`)
    pub walls: Vec<Value>,
    /// `[{ pts: [{ x, y, z }], owner }]`: each turnout's diverging rails
    pub turnouts: Vec<Value>,
    pub tracks: Vec<Track>,
    /// `[{ kind, dz, extreme, x, y, zd }]`: spot levels over the platforms
    pub spots: Vec<Value>,
    /// `[{ id, name, plan }]`
    pub solar: Vec<Value>,
    pub pits: Vec<Value>,
    pub terrain_tpl: Vec<TplExt>,
    /// `landscape.hard`
    pub hard: Vec<Value>,
    pub plants: Vec<Plant>,
    pub plants_unknown: usize,
    pub masses: Vec<MassIn>,
    pub ifc_refs: Vec<IfcRef>,
    /// the network's structure types (`net.types`) and each structure's type id (`s.type`)
    pub struct_types: Vec<Value>,
    pub struct_type_of: HashMap<String, String>,
    /// element styles' colour of a template component / of a pad's walls (`bodyLooks3D`)
    pub component_color: Option<Box<dyn Fn(&Value) -> Option<String> + Send + Sync>>,
    pub wall_color: Option<Box<dyn Fn(&Value) -> Option<String> + Send + Sync>>,
}

/// What the builders share: the show flags, exaggeration, local coordinates and colours.
pub struct Ctx<'a> {
    pub show: &'a Show,
    pub exag: f64,
    pub units: &'a str,
    pub origin: Origin,
    pub l: &'a dyn Fn(f64, f64, f64) -> [f64; 3],
    pub pal: &'a Palette,
}

/// `label(kind, text, x, y, z, color)` of the scene.
pub type LabelCb<'a> = &'a mut dyn FnMut(&'static str, String, f64, f64, Option<f64>, String);

/// An owner kind as a `'static` text (the kinds are few; each new one is kept once).
pub fn intern(kind: &str) -> &'static str {
    static KINDS: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut m = KINDS.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(k) = m.get(kind) {
        return k;
    }
    let k: &'static str = Box::leak(kind.to_string().into_boxed_str());
    m.insert(kind.to_string(), k);
    k
}

fn conv_owner(o: &crate::site3d_landscape::Owner) -> Owner {
    Owner { kind: intern(&o.kind), id: o.id.clone(), name: o.name.clone() }
}

/// A builder's mesh as a scene mesh.
pub fn mesh_of(m: LandscapeMesh, on_ground: bool) -> Mesh {
    Mesh {
        key: m.key,
        name: m.name,
        positions: m.positions,
        normals: m.normals,
        colors: m.colors,
        indices: m.indices,
        uvs: None,
        owners: Some(m.owners.iter().map(conv_owner).collect()),
        tri_owner: Some(m.tri_owner),
        on_ground,
    }
}

fn f32s(v: &[f64]) -> Vec<f32> {
    v.iter().map(|x| *x as f32).collect()
}
fn js_text(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".to_string(), crate::js::to_js_string)
}
fn pal_get(c: &Palette, key: &str, fallback: &str) -> String {
    let v = c.get(key);
    if v.is_empty() { fallback.to_string() } else { v.to_string() }
}
fn ground_fn<'a>(input: &'a SiteInput) -> Option<impl Fn(f64, f64) -> Option<f64> + 'a> {
    let s = input.fg().or_else(|| input.eg())?;
    Some(move |x: f64, y: f64| s.elevation_at(x, y, 1e-6).filter(|z| z.is_finite()))
}

// ---------------------------------------------------------------------------- bodies

/// `buildBodies3D`: the corridors' closed bodies, retaining walls, turnouts, rails and ballast, spot labels, solar tables and pits.
pub fn build_bodies3d(cx: &Ctx, input: &SiteInput, scene: &mut Scene, notes: &mut Vec<String>, label: LabelCb) {
    let ext = &input.ext;
    let show = cx.show;
    let l = cx.l;
    if show.cbodies && !ext.cbodies.is_empty() {
        let mut cb = Builder::new();
        let eg = input.eg();
        let ground = move |x: f64, y: f64| eg.and_then(|s| s.elevation_at(x, y, 1e-6)).filter(|z| z.is_finite());
        let comp_color = |c: &Comp| ext.component_color.as_ref().and_then(|f| f(&c.raw));
        let mut made = 0usize;
        for c in &ext.cbodies {
            let one = CorridorIn { id: c.id.clone(), name: c.name.clone(), sections: &c.sections, corner_fill: &c.corner_fill };
            let opts = BodyOpts {
                k: 0.3048,
                comp_color: if ext.component_color.is_some() { Some(&comp_color) } else { None },
                ground_at: if eg.is_some() { Some(&ground) } else { None },
            };
            made += match &c.clip {
                Some(rings) => {
                    let local: Vec<Vec<[f64; 2]>> = rings
                        .iter()
                        .map(|r| {
                            r.iter()
                                .map(|p| {
                                    let q = l(p.x, p.y, 0.0);
                                    [q[0], q[1]]
                                })
                                .collect()
                        })
                        .collect();
                    let mut cbld = ClipBuilder::new(&mut cb, &local);
                    corridor_body_mesh(&mut cbld, &[one], l, cx.pal, &opts)
                }
                None => corridor_body_mesh(&mut cb, &[one], l, cx.pal, &opts),
            };
        }
        if made >= MAX_BODY_TRIANGLES {
            notes.push(tr!("s3.cbodies.cut"));
        }
        let m = cb.done("cbodies", &tr!("s3.cbodies"));
        if !m.indices.is_empty() {
            scene.meshes.push(mesh_of(m, true));
        }
    }
    for c in &ext.cbodies {
        for w in &c.warnings {
            notes.push(tr!("s3.warning", name = js_text(c.name.as_ref()).as_str(), text = w.as_str()));
        }
    }
    if show.walls && !ext.walls.is_empty() {
        let mut wb = Builder::new();
        let wall_color = |o: &Value| ext.wall_color.as_ref().and_then(|f| f(o));
        let n = wall_mesh_with(&mut wb, &ext.walls, l, cx.pal, if ext.wall_color.is_some() { Some(&wall_color) } else { None });
        if n > 0 {
            scene.meshes.push(mesh_of(wb.done("walls", &tr!("s3.walls")), true));
        }
    }
    if show.track && !ext.turnouts.is_empty() {
        let mut pos: Vec<f64> = Vec::new();
        for t in &ext.turnouts {
            let pts = arr(t.get("pts"));
            for i in 1..pts.len() {
                let (Some(a), Some(b)) = (pts.get(i - 1), pts.get(i)) else { continue };
                let g = |p: &Value, k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
                pos.extend_from_slice(&l(g(a, "x"), g(a, "y"), g(a, "z")));
                pos.extend_from_slice(&l(g(b, "x"), g(b, "y"), g(b, "z")));
            }
        }
        if !pos.is_empty() {
            let rail = RAIL_COLORS.first().map_or("", |(_, v)| *v);
            scene.lines.push(Line {
                key: "turnouts".into(),
                name: tr!("s3.turnouts"),
                color: pal_get(cx.pal, "rail", rail),
                positions: f32s(&pos),
                ..Line::default()
            });
        }
    }
    if show.track && !ext.tracks.is_empty() {
        let (mut rb, mut bb) = (Builder::new(), Builder::new());
        if rail_mesh(&mut rb, &ext.tracks, l, cx.pal) > 0 {
            scene.meshes.push(mesh_of(rb.done("rails", &tr!("s3.rails")), false));
        }
        if ballast_mesh(&mut bb, &ext.tracks, l, cx.pal) > 0 {
            scene.meshes.push(mesh_of(bb.done("ballast", &tr!("s3.ballast")), true));
        }
    }
    if show.spots && !ext.spots.is_empty() {
        for sp in &ext.spots {
            let g = |k: &str| sp.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
            let dz = g("dz");
            let kind = sp.get("kind").and_then(Value::as_str).unwrap_or("");
            let txt = if kind == "level" {
                "0".to_string()
            } else {
                format!("{}{}", if dz > 0.0 { "+" } else { "\u{2212}" }, fixed(dz.abs(), if dz.abs() < 10.0 { 2 } else { 1 }))
            };
            let text = if truthy(sp.get("extreme")) { format!("{txt} \u{25c6}") } else { txt };
            let color = match kind {
                "cut" => cx.pal.get("problem"),
                "fill" => cx.pal.get("pad"),
                _ => cx.pal.get("alignment"),
            };
            label("spot", text, g("x"), g("y"), Some(g("zd")), color.to_string());
        }
    }
    if show.solar && !ext.solar.is_empty() {
        let mut sb = Builder::new();
        let g = ground_fn(input);
        let n = match &g {
            Some(f) => solar_mesh(&mut sb, &ext.solar, l, Some(f)),
            None => solar_mesh(&mut sb, &ext.solar, l, None),
        };
        if n > 0 {
            scene.meshes.push(mesh_of(sb.done("solar", &tr!("solar.title")), false));
        }
    }
    if show.pit && !ext.pits.is_empty() {
        let mut pb = Builder::new();
        if pit_mesh(&mut pb, &ext.pits, l) > 0 {
            scene.meshes.push(mesh_of(pb.done("pit-ramp", &tr!("geo.pit.show3d")), false));
        }
        let rim = pit_lines(&ext.pits, l);
        if !rim.is_empty() {
            scene.lines.push(Line {
                key: "pit-bench".into(),
                name: tr!("geo.pit.benchlines"),
                color: PIT_COLORS.get(1).map_or(String::new(), |(_, v)| (*v).to_string()),
                positions: rim,
                ..Line::default()
            });
        }
    }
}

/// The terrain templates and the Landscape workspace's hardscape (between the bodies and the objects in `buildSite3D`).
pub fn build_templates_hard(cx: &Ctx, input: &SiteInput, scene: &mut Scene, label: LabelCb) {
    let ext = &input.ext;
    if cx.show.templates && !ext.terrain_tpl.is_empty() {
        let list: Vec<TplIn> = ext
            .terrain_tpl
            .iter()
            .map(|t| TplIn {
                name: t.name.clone(),
                shape: t.shape.clone(),
                holes: t.holes.clone(),
                skip: t.skip.as_deref().map(|f| f as &dyn Fn(f64, f64) -> bool),
                surf: &t.surf,
                layers: t.layers.clone(),
                owner: t.owner.clone(),
            })
            .collect();
        let mut tb = Builder::new();
        let mut cb = |_kind: &str, text: &str, x: f64, y: f64, z: f64, color: &str| {
            label("feature", text.to_string(), x, y, Some(z), color.to_string())
        };
        if template_mesh(&mut tb, &list, cx.l, Some(&mut cb)) > 0 {
            scene.meshes.push(mesh_of(tb.done("templates", &tr!("tpl.tb.tt")), true));
        }
    }
    if cx.show.hardscape && !ext.hard.is_empty() {
        let mut hb = Builder::new();
        let g = ground_fn(input);
        let n = match &g {
            Some(f) => hard_mesh(&mut hb, &ext.hard, cx.l, cx.exag, cx.pal, Some(f)),
            None => hard_mesh(&mut hb, &ext.hard, cx.l, cx.exag, cx.pal, None),
        };
        if n > 0 {
            scene.meshes.push(mesh_of(hb.done("hardscape", &tr!("s3.hardscape")), true));
        }
    }
}

// ---------------------------------------------------------------------------- objects

fn num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// `structGeom(s, net, units)` as far as the 3D view reads it: whether a type gives the size, its shape and the outside sizes.
pub struct StructGeom {
    pub typed: bool,
    pub rect: bool,
    pub out_w: f64,
    pub out_l: f64,
}
/// `structGeom(s, net, units)` for the structure `id` with inside diameter `dia`.
pub fn struct_geom(ext: &SiteExt, id: &str, dia: f64, units: &str) -> StructGeom {
    let per = crate::pipes::per_unit(units);
    let ty = ext
        .struct_type_of
        .get(id)
        .and_then(|tid| ext.struct_types.iter().find(|k| k.get("id").and_then(Value::as_str) == Some(tid.as_str())));
    let Some(k) = ty else {
        let d = (if dia == 0.0 || dia.is_nan() { 0.0 } else { dia }) / per;
        return StructGeom { typed: false, rect: false, out_w: d, out_l: d };
    };
    let wall0 = num(k.get("wall"));
    let wall = (if wall0 == 0.0 || wall0.is_nan() { 0.0 } else { wall0 }) / per;
    let round = k.get("shape").and_then(Value::as_str) == Some("round");
    let in_w = (if round { num(k.get("dia")) } else { num(k.get("w")) }) / per;
    let in_l = (if round { num(k.get("dia")) } else { num(k.get("l")) }) / per;
    StructGeom {
        typed: true,
        rect: k.get("shape").and_then(Value::as_str) == Some("rect"),
        out_w: in_w + 2.0 * wall,
        out_l: in_l + 2.0 * wall,
    }
}

fn nrm(n: [f64; 3], exag: f64) -> [f64; 3] {
    let m = [n[0], n[1], n[2] / exag];
    let l0 = hypot3(m[0], m[1], m[2]);
    let l = if l0 != 0.0 && !l0.is_nan() { l0 } else { 1.0 };
    m.map(|x| x / l)
}

/// `cylinder(B, a, b, r, sides, caps, L, exag, color)`.
#[allow(clippy::too_many_arguments)]
pub fn cylinder(
    bld: &mut Builder,
    a: [f64; 3],
    b: [f64; 3],
    r: f64,
    sides: usize,
    caps: bool,
    l: &dyn Fn(f64, f64, f64) -> [f64; 3],
    exag: f64,
    color: [f64; 3],
) {
    let ax = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len = hypot3(ax[0], ax[1], ax[2]);
    if len <= 0.0 {
        return;
    }
    let w = ax.map(|v| v / len);
    let u0 = if w[2].abs() < 0.9 { [-w[1], w[0], 0.0] } else { [1.0, 0.0, 0.0] };
    let ul = hypot3(u0[0], u0[1], u0[2]);
    let u = u0.map(|v| v / ul);
    let v = [w[1] * u[2] - w[2] * u[1], w[2] * u[0] - w[0] * u[2], w[0] * u[1] - w[1] * u[0]];
    let mut ring: Vec<([u32; 2], [[f64; 3]; 2])> = Vec::with_capacity(sides);
    for k in 0..sides {
        let t = (2.0 * std::f64::consts::PI * k as f64) / sides as f64;
        let (c, s) = (t.jcos(), t.jsin());
        let n = [u[0] * c + v[0] * s, u[1] * c + v[1] * s, u[2] * c + v[2] * s];
        let p0 = l(a[0] + n[0] * r, a[1] + n[1] * r, a[2] + n[2] * r);
        let p1 = l(b[0] + n[0] * r, b[1] + n[1] * r, b[2] + n[2] * r);
        let nn = nrm(n, exag);
        let i0 = bld.vert(p0, nn, color);
        let i1 = bld.vert(p1, nn, color);
        ring.push(([i0, i1], [p0, p1]));
    }
    for k in 0..sides {
        let (Some(&([a0, a1], _)), Some(&([b0, b1], _))) = (ring.get(k), ring.get((k + 1) % sides)) else { continue };
        bld.tri(a0, b0, b1);
        bld.tri(a0, b1, a1);
    }
    if caps {
        for (end, sgn, j) in [(a, -1.0, 0usize), (b, 1.0, 1usize)] {
            let n = nrm(w.map(|x| x * sgn), exag);
            let c = bld.vert(l(end[0], end[1], end[2]), n, color);
            let rim: Vec<u32> = ring.iter().map(|q| bld.vert(q.1.get(j).copied().unwrap_or([0.0; 3]), n, color)).collect();
            for k in 0..sides {
                let (r0, r1) = (rim.get(k).copied().unwrap_or(0), rim.get((k + 1) % sides).copied().unwrap_or(0));
                if sgn > 0.0 {
                    bld.tri(c, r0, r1);
                } else {
                    bld.tri(c, r1, r0);
                }
            }
        }
    }
}

/// `box(B, x, y, ang, hl, hw, z0, z1, L, exag, color)`: an upright box centred on (x, y), turned by `ang`, half sizes hl (along) × hw (across).
#[allow(clippy::too_many_arguments)]
pub fn box_b(
    bld: &mut Builder,
    x: f64,
    y: f64,
    ang: f64,
    hl: f64,
    hw: f64,
    z0: f64,
    z1: f64,
    l: &dyn Fn(f64, f64, f64) -> [f64; 3],
    exag: f64,
    color: [f64; 3],
) {
    let (c, s) = (ang.jcos(), ang.jsin());
    let p = |a: f64, b: f64, z: f64| l(x + a * c - b * s, y + a * s + b * c, z);
    let corners = [[-hl, -hw], [hl, -hw], [hl, hw], [-hl, hw]];
    for k in 0..4 {
        let (a0, b0) = (corners[k][0], corners[k][1]);
        let (a1, b1) = (corners[(k + 1) % 4][0], corners[(k + 1) % 4][1]);
        let (ex, ey) = (a1 - a0, b1 - b0);
        let el = ex.hypot2(ey);
        let (nx, ny) = (ey / el, -ex / el);
        let n = nrm([nx * c - ny * s, nx * s + ny * c, 0.0], exag);
        let v: Vec<u32> = [p(a0, b0, z0), p(a1, b1, z0), p(a1, b1, z1), p(a0, b0, z1)].iter().map(|q| bld.vert(*q, n, color)).collect();
        if let [v0, v1, v2, v3] = v[..] {
            bld.tri(v0, v1, v2);
            bld.tri(v0, v2, v3);
        }
    }
    for (z, up) in [(z0, false), (z1, true)] {
        let n = nrm([0.0, 0.0, if up { 1.0 } else { -1.0 }], exag);
        let v: Vec<u32> = corners.iter().map(|q| bld.vert(p(q[0], q[1], z), n, color)).collect();
        if let [v0, v1, v2, v3] = v[..] {
            if up {
                bld.tri(v0, v1, v2);
                bld.tri(v0, v2, v3);
            } else {
                bld.tri(v0, v2, v1);
                bld.tri(v0, v3, v2);
            }
        }
    }
}

/// `buildObjects3D`, first half: the IFC reference elements, the pipe network (structures by their types) and the building masses.
/// The GIS layers follow in `buildSite3D` (they stay where the unsplit builder had them), then [`build_objects3d_plants`].
pub fn build_objects3d_a(cx: &Ctx, input: &SiteInput, scene: &mut Scene, notes: &mut Vec<String>, label: LabelCb) {
    let ext = &input.ext;
    let (show, l, exag, units) = (cx.show, cx.l, cx.exag, cx.units);
    // 0.7.1 71.24: reference elements from an opened IFC (project coordinates, flat-shaded, one grey; not picked: no owners)
    if !ext.ifc_refs.is_empty() {
        let (mut pos, mut nor, mut col, mut idx): (Vec<f64>, Vec<f64>, Vec<f64>, Vec<u32>) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let c = rgb(cx.pal.get("ifcRef"));
        for r in &ext.ifc_refs {
            let g = |i: f64, k: usize| {
                if i.is_finite() && i >= 0.0 { r.positions.get(i as usize * 3 + k).copied().unwrap_or(f64::NAN) } else { f64::NAN }
            };
            let mut i = 0;
            while i < r.indices.len() {
                let ix = |k: usize| r.indices.get(i + k).copied().unwrap_or(f64::NAN);
                let (ia, ib, id) = (ix(0), ix(1), ix(2));
                let a = l(g(ia, 0), g(ia, 1), g(ia, 2));
                let b = l(g(ib, 0), g(ib, 1), g(ib, 2));
                let d = l(g(id, 0), g(id, 1), g(id, 2));
                let (ux, uy, uz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
                let (vx, vy, vz) = (d[0] - a[0], d[1] - a[1], d[2] - a[2]);
                let (mut nx, mut ny, mut nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
                let l0 = hypot3(nx, ny, nz);
                let ln = if l0 != 0.0 && !l0.is_nan() { l0 } else { 1.0 };
                nx /= ln;
                ny /= ln;
                nz /= ln;
                let k = (pos.len() / 3) as u32;
                for q in [a, b, d] {
                    pos.extend_from_slice(&q);
                    nor.extend_from_slice(&[nx, ny, nz]);
                    col.extend_from_slice(&c);
                }
                idx.extend_from_slice(&[k, k + 1, k + 2]);
                i += 3;
            }
        }
        if !idx.is_empty() {
            scene.counts.triangles += idx.len() as f64 / 3.0;
            scene.meshes.push(Mesh {
                key: "ifc-refs".into(),
                name: tr!("s3.ifcrefs"),
                positions: f32s(&pos),
                normals: f32s(&nor),
                colors: f32s(&col),
                indices: idx,
                ..Mesh::default()
            });
        }
    }

    // pipe network
    if show.pipes
        && let Some(net) = &input.network
    {
        let chk = input.check.as_ref();
        let per = crate::pipes::per_unit(units);
        let bad: std::collections::HashSet<&str> =
            chk.map(|c| c.problems.iter().filter_map(|p| p.id.as_deref()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
        let mut by_id: HashMap<&str, &crate::pipes::Structure> = HashMap::new();
        for s in &net.structures {
            by_id.insert(s.id.as_str(), s);
        }
        let (mut pipe_b, mut str_b) = (Builder::new(), Builder::new());
        let (mut no_inv, mut no_rim) = (0usize, 0usize);
        let c = |k: &str| cx.pal.get(k).to_string();
        for p in &net.pipes {
            let (Some(a), Some(b)) = (by_id.get(p.from.as_str()), by_id.get(p.to.as_str())) else { continue };
            let (Some(iu), Some(id)) = (p.inv_up.filter(|v| v.is_finite()), p.inv_dn.filter(|v| v.is_finite())) else {
                no_inv += 1;
                continue;
            };
            let dia = if p.dia.is_nan() { 0.0 } else { p.dia };
            let dd = dia / per;
            if !(dd > 0.0) {
                continue;
            }
            let r = dd / 2.0;
            pipe_b.owner(crate::site3d_landscape::Owner {
                kind: "pipe".into(),
                id: Some(Value::String(p.id.clone())),
                name: Some(Value::String(p.name.clone())),
            });
            let col = rgb(&c(if bad.contains(p.id.as_str()) { "problem" } else { "pipe" }));
            cylinder(&mut pipe_b, [a.x, a.y, iu + r], [b.x, b.y, id + r], r, 16, false, l, exag, col);
            scene.counts.pipes += 1.0;
        }
        for s in &net.structures {
            let info = chk.and_then(|c| c.structs.iter().find(|(k, _)| *k == s.id)).map(|(_, v)| v);
            let rim = info.and_then(|i| i.rim).or(s.rim.filter(|r| r.is_finite()));
            let Some(rim) = rim.filter(|r| r.is_finite()) else {
                no_rim += 1;
                continue;
            };
            let mut bottom = info.and_then(|i| i.sump).unwrap_or(f64::NAN);
            if !bottom.is_finite() {
                bottom = rim - if units == "m" { 1.5 } else { 5.0 };
            }
            let g = struct_geom(ext, &s.id, s.dia, units);
            let r = if g.typed { g.out_w / 2.0 } else { (if s.dia == 0.0 || s.dia.is_nan() { 0.0 } else { s.dia }) / per / 2.0 };
            if !(r > 0.0) || bottom >= rim {
                continue;
            }
            str_b.owner(crate::site3d_landscape::Owner {
                kind: "structure".into(),
                id: Some(Value::String(s.id.clone())),
                name: Some(Value::String(s.name.clone())),
            });
            label("structure", s.name.clone(), s.x, s.y, Some(rim), c("structure"));
            let col = rgb(&c(if bad.contains(s.id.as_str()) { "problem" } else { "structure" }));
            if g.typed && g.rect {
                let out = net.pipes.iter().find(|p| p.from == s.id);
                let to = out.and_then(|o| by_id.get(o.to.as_str()));
                let ang = to.map_or(0.0, |t| (t.y - s.y).jatan2(t.x - s.x));
                box_b(&mut str_b, s.x, s.y, ang, g.out_l / 2.0, g.out_w / 2.0, bottom, rim, l, exag, col);
            } else {
                cylinder(&mut str_b, [s.x, s.y, bottom], [s.x, s.y, rim], r, 24, true, l, exag, col);
            }
            scene.counts.structures += 1.0;
        }
        if no_inv > 0 {
            notes.push(tr!("s3.noinv", n = no_inv));
        }
        if no_rim > 0 {
            notes.push(tr!("s3.norim", n = no_rim));
        }
        if pipe_b.count() > 0 {
            scene.meshes.push(mesh_of(pipe_b.done("pipes", &tr!("scene.layer.pipe")), false));
        }
        if str_b.count() > 0 {
            scene.meshes.push(mesh_of(str_b.done("structures", &tr!("scene.layer.strc")), false));
        }
    }

    // 0.7 LC.1 M2: building masses: a prism per mass, a line round every floor, the name over the roof
    scene.roofs.clear();
    if show.masses && !ext.masses.is_empty() {
        let mut mb = Builder::new();
        let (mut lb, mut so): (Vec<f64>, Vec<u32>) = (Vec::new(), Vec::new());
        let mut lo: Vec<Owner> = Vec::new();
        let col = rgb(cx.pal.get("mass"));
        for ms in &ext.masses {
            let shaped = ms.shape.as_ref().and_then(|s| shaped_mesh(Some(s), &ms.mass, ms.z0));
            let is_shaped = shaped.is_some();
            let m = &ms.mass;
            let mesh = shaped.unwrap_or_else(|| mass_mesh(m, ms.z0, ms.z_bottom));
            mb.owner(crate::site3d_landscape::Owner { kind: "mass".into(), id: ms.id.clone(), name: ms.name.clone() });
            let mut base = 0u32;
            for i in 0..mesh.positions.len() / 3 {
                let p = |k: usize| f64::from(mesh.positions.get(i * 3 + k).copied().unwrap_or(f32::NAN));
                let n = |k: usize| f64::from(mesh.normals.get(i * 3 + k).copied().unwrap_or(f32::NAN));
                let q = l(p(0), p(1), p(2));
                let nz = n(2) / exag;
                let nl0 = hypot3(n(0), n(1), nz);
                let nl = if nl0 != 0.0 && !nl0.is_nan() { nl0 } else { 1.0 };
                let vi = mb.vert(q, [n(0) / nl, n(1) / nl, nz / nl], col);
                if i == 0 {
                    base = vi;
                }
            }
            let mut t = 0;
            while t + 2 < mesh.indices.len() {
                let g = |k: usize| mesh.indices.get(t + k).copied().unwrap_or(0);
                mb.tri(base + g(0), base + g(1), base + g(2));
                t += 3;
            }
            lo.push(Owner { kind: "mass", id: ms.id.clone(), name: ms.name.clone() });
            let owner = (lo.len() - 1) as u32;
            let kmax = if is_shaped { 0.0 } else { m.floors };
            let mut k = 0.0;
            while k <= kmax {
                let z = ms.z0 + k * m.floor_height;
                for i in 0..m.pts.len() {
                    let (Some(a), Some(b)) = (m.pts.get(i), m.pts.get((i + 1) % m.pts.len())) else { continue };
                    lb.extend_from_slice(&l(a.x, a.y, z));
                    lb.extend_from_slice(&l(b.x, b.y, z));
                    so.push(owner);
                }
                k += 1.0;
            }
            let c = centroid(&m.pts);
            label("mass", js_text(ms.name.as_ref()), c.x, c.y, Some(ms.z0 + mass_height(m)), cx.pal.get("massLine").to_string());
            scene.roofs.push(crate::site3d::Roof {
                id: ms.id.clone(),
                z: ms.z0 + mass_height(m),
                z0: ms.z0,
                floor_height: m.floor_height,
                floors: m.floors,
            });
            scene.counts.masses += 1.0;
        }
        scene.meshes.push(mesh_of(mb.done("masses", &tr!("scene.layer.mass")), false));
        scene.lines.push(Line {
            key: "mass-floors".into(),
            name: tr!("ms.floors.lines"),
            color: cx.pal.get("massLine").to_string(),
            positions: f32s(&lb),
            owners: Some(lo),
            seg_owner: Some(so),
        });
    }
}

/// `buildObjects3D`, second half: the plants and the sleepers as instance sets.
pub fn build_objects3d_plants(cx: &Ctx, input: &SiteInput, scene: &mut Scene, notes: &mut Vec<String>) {
    let ext = &input.ext;
    scene.instances.clear();
    if cx.show.plants && !ext.plants.is_empty() {
        let r = plant_instances(&ext.plants, cx.l, cx.exag, cx.pal, PlantOpts { max: None, ground_z: Some(cx.origin.z) });
        scene.instances = r.sets;
        scene.counts.plants = r.count as f64;
        if r.cut {
            notes.push(tr!("s3.plants.cut", n = "100,000"));
            let _ = MAX_PLANTS_3D;
        }
    }
    if cx.show.track
        && !ext.tracks.is_empty()
        && let Some(sl) = sleeper_instances(&ext.tracks, cx.l, cx.pal, &tr!("s3.sleepers"), 200_000)
    {
        scene.counts.sleepers = sl.count as f64;
        scene.instances.push(sl);
    }
    if cx.show.plants && ext.plants_unknown > 0 {
        notes.push(tr!("s3.plants.unknown", n = ext.plants_unknown));
    }
}
