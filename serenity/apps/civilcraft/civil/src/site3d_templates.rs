//! site3d-templates.js (0.17.0, 0.12 #2116): terrain templates in the 3D site scene. A terrain template (topsoil and the like) is a stack
//! of layers measured straight up and down from a surface, inside a plan shape. In 3D it is drawn as a tinted area lying on that surface
//! (the colour of its top layer) with an EDGE BAND round the shape: one strip per layer from the layer's bottom to its top, at true
//! thickness (times the view's vertical exaggeration).
//!
//! - [`drape_of`]: the surface inside the shape as triangles: its own vertices inside the shape plus the shape's outline (cut where it
//!   leaves the surface), triangulated again; over `max_pts` vertices inside, a grid of samples instead.
//! - [`template_mesh`]: the meshes, into a [`Sink`].
//! - [`layer_color`], [`TPL_COLORS`].

use crate::geo::{P2, P3};
use crate::js::{G, hypot};
use crate::site3d_clip::Sink;
use crate::site3d_corridor_body::{course_color, is_gravel};
use crate::site3d_landscape::{Owner, rgb_of};
use crate::tin::{Breakline, Surface, ZPt, build_surface, point_in_poly, poly_area};
use serde_json::Value;

/// `TPL_COLORS`: top down, as the sections (model-cut.js).
pub const TPL_COLORS: [&str; 6] = ["#7a5a2e", "#9a9a9a", "#c2a35c", "#5a5a5a", "#a0704a", "#7f8c6b"];

/// One layer of a terrain template: `{ top, bottom, kind, material, name }` (heights from the surface).
#[derive(Clone, Debug)]
pub struct Layer {
    pub top: f64,
    pub bottom: f64,
    pub kind: Option<String>,
    pub material: Option<Value>,
    pub name: Option<Value>,
}
impl Layer {
    /// A layer from its JSON form.
    pub fn read(v: &Value) -> Layer {
        Layer {
            top: v.get("top").and_then(Value::as_f64).unwrap_or(f64::NAN),
            bottom: v.get("bottom").and_then(Value::as_f64).unwrap_or(f64::NAN),
            kind: v.get("kind").and_then(Value::as_str).map(str::to_string),
            material: v.get("material").cloned(),
            name: v.get("name").cloned(),
        }
    }
}

/// `layerColor(Ly, i)`: a layer's colour in 3D by what it is made of; anything else keeps the sections' colour for its place from the top.
pub fn layer_color(ly: Option<&Layer>, i: usize) -> String {
    if let Some(l) = ly {
        if is_gravel(l.material.as_ref(), l.name.as_ref()) {
            return course_color("gravel").unwrap_or("").to_string();
        }
        if l.kind.as_deref() == Some("topsoil") {
            return course_color("topsoil").unwrap_or("").to_string();
        }
    }
    TPL_COLORS.get(i % TPL_COLORS.len()).copied().unwrap_or("").to_string()
}

/// `drapeOf`'s result: its points, triangle indices and the outline runs (cut where the shape leaves the surface).
#[derive(Clone, Debug)]
pub struct Drape {
    pub pts: Vec<P3>,
    pub tris: Vec<usize>,
    pub ring: Vec<Vec<P3>>,
}

fn rev_if(poly: &[P2], flip: bool) -> Vec<P2> {
    let mut v = poly.to_vec();
    if flip {
        v.reverse();
    }
    v
}

/// `drapeOf(surf, shape, { maxPts, holes, skip })`: `holes` are polygons whose outline is a cut edge too; `skip(x, y)` = true where the
/// template does not lie.
pub fn drape_of(surf: &Surface, shape: &[P2], max_pts: usize, holes: &[Vec<P2>], skip: Option<&dyn Fn(f64, f64) -> bool>) -> Option<Drape> {
    let poly = rev_if(shape, poly_area(shape) < 0.0);
    if poly.len() < 3 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1, mut per) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, 0.0);
    for (i, p) in poly.iter().enumerate() {
        let q = poly.g((i + 1) % poly.len());
        per += hypot(q.x - p.x, q.y - p.y);
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let z_at = |x: f64, y: f64| surf.elevation_at(x, y, 1e-6).filter(|z| z.is_finite());
    // the outline (and each hole's), a point at least every 1/200 of its length, on the surface; a hole is walked clockwise so the band faces into it
    let mut rings: Vec<Vec<P2>> = vec![poly.clone()];
    rings.extend(holes.iter().filter(|h| h.len() >= 3).map(|h| rev_if(h, poly_area(h) > 0.0)));
    let step = crate::js::max(per / 200.0, 1e-6);
    let mut runs: Vec<Vec<P3>> = Vec::new();
    let mut edge: Vec<P3> = Vec::new();
    for pl in &rings {
        let mut ring: Vec<Option<P3>> = Vec::new();
        for (i, p) in pl.iter().enumerate() {
            let q = pl.g((i + 1) % pl.len());
            let n = crate::js::max(1.0, (hypot(q.x - p.x, q.y - p.y) / step).ceil()) as usize;
            for k in 0..n {
                let x = p.x + ((q.x - p.x) * k as f64) / n as f64;
                let y = p.y + ((q.y - p.y) * k as f64) / n as f64;
                ring.push(z_at(x, y).map(|z| P3 { x, y, z }));
            }
        }
        let mut run: Vec<P3> = Vec::new();
        let closing = ring.first().copied().flatten();
        for p in ring.iter().copied().chain(std::iter::once(closing)) {
            match p {
                Some(p) => run.push(p),
                None => {
                    if run.len() >= 2 {
                        runs.push(std::mem::take(&mut run));
                    }
                    run.clear();
                }
            }
        }
        if run.len() >= 2 {
            runs.push(run);
        }
        edge.extend(ring.iter().flatten());
    }
    // inside: the surface's own vertices (exact), or samples when there are too many
    let mut inner: Vec<P3> = Vec::new();
    let mut n = 0usize;
    let mut i = 0;
    while i < surf.x.len() && n <= max_pts {
        let (x, y) = (surf.x.g(i) + surf.ox, surf.y.g(i) + surf.oy);
        if x > x0 && x < x1 && y > y0 && y < y1 && point_in_poly(x, y, &poly) && !skip.is_some_and(|s| s(x, y)) {
            n += 1;
            inner.push(P3 { x, y, z: surf.z.g(i) });
        }
        i += 1;
    }
    if n > max_pts {
        inner.clear();
        let c0 = (((x1 - x0) * (y1 - y0)) / 4000.0).sqrt();
        let c = if c0 != 0.0 && !c0.is_nan() { c0 } else { 1.0 };
        let mut y = y0 + c / 2.0;
        while y < y1 {
            let mut x = x0 + c / 2.0;
            while x < x1 {
                if point_in_poly(x, y, &poly)
                    && !skip.is_some_and(|s| s(x, y))
                    && let Some(z) = z_at(x, y)
                {
                    inner.push(P3 { x, y, z });
                }
                x += c;
            }
            y += c;
        }
    }
    if edge.len() + inner.len() < 3 {
        return None;
    }
    let tol = step / 1e3;
    let far = |p: &P3| !edge.iter().any(|q| (q.x - p.x).abs() < tol && (q.y - p.y).abs() < tol);
    let points: Vec<ZPt> = edge.iter().chain(inner.iter().filter(|p| far(p))).map(|p| ZPt { x: p.x, y: p.y, z: Some(p.z) }).collect();
    let bls: Vec<Breakline> = runs.iter().map(|pts| Breakline { name: "edge".into(), pts: pts.clone(), from_group: false, terrain_support: false }).collect();
    let built = build_surface(&points, &bls, None, 0.0).surface?;
    let pts: Vec<P3> = (0..built.x.len()).map(|i| P3 { x: built.x.g(i) + built.ox, y: built.y.g(i) + built.oy, z: built.z.g(i) }).collect();
    let mut tris: Vec<usize> = Vec::new();
    let mut k = 0;
    while k + 2 < built.tris.len() {
        let (ia, ib, ic) = (built.tris.g(k) as usize, built.tris.g(k + 1) as usize, built.tris.g(k + 2) as usize);
        let (a, b, c) = (pts.g(ia), pts.g(ib), pts.g(ic));
        let (cx, cy) = ((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0);
        if point_in_poly(cx, cy, &poly) && !skip.is_some_and(|s| s(cx, cy)) {
            tris.extend_from_slice(&[ia, ib, ic]);
        }
        k += 3;
    }
    if tris.is_empty() { None } else { Some(Drape { pts, tris, ring: runs }) }
}

/// One terrain template as `terrainTplInput` makes it: its shape, the holes round it, the surface it lies on and its layers.
pub struct TplIn<'a> {
    pub name: Option<Value>,
    pub shape: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
    pub skip: Option<Box<dyn Fn(f64, f64) -> bool + 'a>>,
    pub surf: &'a Surface,
    pub layers: Vec<Layer>,
    pub owner: Owner,
}

/// The callback `label(kind, text, x, y, z, color)` the scene gives (`label('feature', name, x, y, z, colour)`).
pub type LabelFn<'a> = &'a mut dyn FnMut(&str, &str, f64, f64, f64, &str);

/// `templateMesh(B, list, L, label)` → the number of templates drawn.
pub fn template_mesh(b: &mut dyn Sink, list: &[TplIn], l: &dyn Fn(f64, f64, f64) -> [f64; 3], mut label: Option<LabelFn>) -> usize {
    let mut n = 0;
    for t in list {
        let Some(d) = drape_of(t.surf, &t.shape, 20000, &t.holes, t.skip.as_deref()) else { continue };
        let top_max = t.layers.iter().fold(0.0, |m: f64, x| crate::js::max(m, x.top));
        b.owner(t.owner.clone());
        let top_color = layer_color(t.layers.first(), 0);
        let col_top = rgb_of(&top_color);
        let vi: Vec<u32> = d.pts.iter().map(|p| b.vert(l(p.x, p.y, p.z + top_max), [0.0, 0.0, 1.0], col_top)).collect();
        let mut k = 0;
        while k + 2 < d.tris.len() {
            b.tri(vi.g(d.tris.g(k)), vi.g(d.tris.g(k + 1)), vi.g(d.tris.g(k + 2)));
            k += 3;
        }
        // the edge band: one strip per layer, bottom to top, facing out
        for (li, ly) in t.layers.iter().enumerate() {
            let col = rgb_of(&layer_color(Some(ly), li));
            for run in &d.ring {
                for i in 1..run.len() {
                    let (a, bb) = (run.g(i - 1), run.g(i));
                    let (ex, ey) = (bb.x - a.x, bb.y - a.y);
                    let el = hypot(ex, ey);
                    if !(el > 0.0) {
                        continue;
                    }
                    let nrm = [ey / el, -ex / el, 0.0];
                    let v0 = b.vert(l(a.x, a.y, a.z + ly.bottom), nrm, col);
                    let v1 = b.vert(l(bb.x, bb.y, bb.z + ly.bottom), nrm, col);
                    let v2 = b.vert(l(bb.x, bb.y, bb.z + ly.top), nrm, col);
                    let v3 = b.vert(l(a.x, a.y, a.z + ly.top), nrm, col);
                    b.tri(v0, v1, v2);
                    b.tri(v0, v2, v3);
                }
            }
        }
        if let Some(lab) = label.as_mut() {
            let m = t.shape.len() as f64;
            let (cx, cy) = t.shape.iter().fold((0.0, 0.0), |s, p| (s.0 + p.x / m, s.1 + p.y / m));
            if let Some(z) = t.surf.elevation_at(cx, cy, 1e-6).filter(|z| z.is_finite()) {
                lab("feature", &crate::js::to_js_string(t.name.as_ref().unwrap_or(&Value::Null)), cx, cy, z + top_max, &top_color);
            }
        }
        n += 1;
    }
    n
}
