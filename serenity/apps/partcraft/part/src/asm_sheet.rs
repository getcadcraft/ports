//! asm-sheet.js (0.17.0) — the assembly drawing's geometry that stands on the placed parts alone: which part is seen where in a view
//! (the sorted grid of a view's triangles, the nearest facet at a place, the part under a click, a place really seen on a part), the
//! automatic balloons, a view point as a point of its part, the exploded chain lines, the parts the assembly knows as standard
//! fasteners, and the scene those use (the assembly as one mesh, its parts kept apart as pieces).
//!
//! Not here (they stand on modules that have no Rust port yet): `asmViewData` / `addStateLines` / `stateMesh` (drawing.js
//! `meshWithout` and `bodyOwner`, drawing-tangent.js `tangentSegments`, drawing-cut.js `uncutFor`, asm-state-view.js), `asmInfo`
//! (asm-parts-list.js, asm-addon-rows.js, bom.js `listing` / `rowKeyOf`, drawing-cut.js `hatchOf`), `asmDrawingNew` (those and
//! drawing-items-draw.js `tableGeometry` / `partsRecord`), `asmSheets` (`composeSheet`). `asmScene`'s swap of a part's reference-body
//! mesh for its export mesh and its `cut` function are the caller's: [`Scene::new`] takes the meshes as they are drawn.
//!
//! A place counts as moved when it differs by value from the part's own (the JS compares the matrices' identity).

use crate::asm::rigid_inverse;
use crate::asm_drawing::assembly_mesh;
use crate::js;
use crate::jv;
use crate::vec::{self as v, M4, V3};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// `BALLOON_R` of drawing-items-draw.js: the balloon's radius (sheet mm).
pub const BALLOON_R: f64 = 4.0;

/// A placed part: its instance id and its part id.
#[derive(Debug, Clone, PartialEq)]
pub struct Inst {
    pub id: String,
    pub part: String,
}

/// One part's own triangles, placed.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub part: String,
    pub inst: String,
}

/// The assembly as one mesh with its parts kept apart in `pieces`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneMesh {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub pieces: Vec<Piece>,
}

/// A box: min and max corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bbox {
    pub min: V3,
    pub max: V3,
}

/// `boxOfMesh(m)`: the box of a mesh's positions.
pub fn box_of_mesh(positions: &[f64]) -> Bbox {
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in positions.chunks_exact(3) {
        for k in 0..3 {
            min[k] = js::min(min[k], p[k]);
            max[k] = js::max(max[k], p[k]);
        }
    }
    Bbox { min, max }
}

/// A sorted grid of a view's triangles (`gridFor`).
#[derive(Debug, Clone, PartialEq)]
pub struct Tri {
    /// The instance index.
    pub k: usize,
    pub c: [[f64; 3]; 3],
    pub area: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub tris: Vec<Tri>,
    pub cells: HashMap<i64, Vec<usize>>,
    pub n: f64,
    pub u0: f64,
    pub v0: f64,
    pub cw: f64,
    pub ch: f64,
}
impl Grid {
    /// `g.at(x, lo, w)`: the cell index along one axis (NaN when the grid is empty).
    fn at(&self, x: f64, lo: f64, w: f64) -> f64 {
        js::max(0.0, js::min(self.n - 1.0, ((x - lo) / w).floor()))
    }
}

/// The scene the view queries run on.
pub struct Scene {
    pub instances: Vec<Inst>,
    pub world: HashMap<String, M4>,
    /// The places the exploded view shows (the same as `world` when nothing moved).
    pub shown: HashMap<String, M4>,
    /// `scene.shown !== scene.world`: some part is in another place in the exploded view.
    pub moved: bool,
    pub mesh: SceneMesh,
    pub shown_mesh: Option<SceneMesh>,
    pub bbox: Bbox,
    grids: RefCell<HashMap<String, Rc<Grid>>>,
}

fn mesh_of(instances: &[Inst], meshes: &HashMap<String, (Vec<f64>, Vec<u32>)>, world: &HashMap<String, M4>) -> SceneMesh {
    let items: Vec<(Vec<f64>, Vec<u32>, M4)> = instances
        .iter()
        .map(|i| {
            let (p, ix) = meshes.get(&i.part).cloned().unwrap_or_default();
            (p, ix, world.get(&i.id).copied().unwrap_or([f64::NAN; 16]))
        })
        .collect();
    let (positions, indices) = assembly_mesh(&items);
    let pieces = items
        .iter()
        .enumerate()
        .map(|(k, it)| {
            let (p, ix) = assembly_mesh(std::slice::from_ref(it));
            Piece { positions: p, indices: ix, part: instances[k].part.clone(), inst: instances[k].id.clone() }
        })
        .collect();
    SceneMesh { positions, indices, pieces }
}

impl Scene {
    /// `asmScene(asm, builds, world, shown)` for meshes that are drawn as they are: `instances` = the assembly's instances in order,
    /// `meshes` = part id → (positions, indices). Instances without a mesh or a place are left out.
    pub fn new(
        instances: &[Inst],
        meshes: &HashMap<String, (Vec<f64>, Vec<u32>)>,
        world: &HashMap<String, M4>,
        shown: Option<&HashMap<String, M4>>,
    ) -> Scene {
        let insts: Vec<Inst> = instances.iter().filter(|i| meshes.contains_key(&i.part) && world.contains_key(&i.id)).cloned().collect();
        let moved = shown.is_some_and(|s| insts.iter().any(|i| s.get(&i.id) != world.get(&i.id)));
        let mesh = mesh_of(&insts, meshes, world);
        let shown_map = if moved { shown.cloned().unwrap_or_default() } else { world.clone() };
        let shown_mesh = if moved { Some(mesh_of(&insts, meshes, &shown_map)) } else { None };
        let bbox = if insts.is_empty() { Bbox { min: [0.0; 3], max: [1.0; 3] } } else { box_of_mesh(&mesh.positions) };
        Scene {
            instances: insts,
            world: world.clone(),
            shown: shown_map,
            moved,
            mesh,
            shown_mesh,
            bbox,
            grids: RefCell::new(HashMap::new()),
        }
    }
}

/// `worldFor(scene, viewId)`: the matrices a view shows (the built-in isometric view shows the exploded places).
pub fn world_for<'a>(scene: &'a Scene, view_id: &str) -> &'a HashMap<String, M4> {
    if view_id == "iso" { &scene.shown } else { &scene.world }
}

/// `fastenerParts(asm)`: the parts the assembly knows as standard screws, nuts and washers (marked as such, or from the standard parts).
pub fn fastener_parts(asm: &Value) -> Vec<String> {
    let kind_of = |family: Option<&Value>| -> bool {
        matches!(family.and_then(Value::as_str), Some("iso4017" | "iso4014" | "asme-hex-bolt" | "iso4032" | "asme-hex-nut" | "iso7089"))
    };
    let Some(parts) = asm.get("parts").and_then(Value::as_object) else { return vec![] };
    parts
        .iter()
        .filter(|(_, p)| {
            jv::truthy(p.get("fastener").and_then(|f| f.get("kind")))
                || (jv::truthy(p.get("part").and_then(|x| x.get("stdPart")))
                    && kind_of(p.get("part").and_then(|x| x.get("stdPart")).and_then(|s| s.get("family"))))
        })
        .map(|(k, _)| k.clone())
        .collect()
}

/// A view of a composed sheet, as far as these queries read it (`map` of composeSheet).
pub struct MapView<'a> {
    pub id: String,
    /// `map.basis` (right, up, dir): none for a view that has no projection.
    pub basis: Option<[V3; 3]>,
    pub unfold: bool,
    pub kind: String,
    /// `map.bodyHide`: instances this view leaves out.
    pub body_hide: Option<HashSet<String>>,
    /// `map.hidden(u, v)`.
    pub hidden: Option<&'a dyn Fn(f64, f64) -> bool>,
    /// `map.modelToSheet(p)`.
    pub model_to_sheet: &'a dyn Fn(V3) -> [f64; 2],
    /// `map.toSheet(u, v)`.
    pub to_sheet: &'a dyn Fn(f64, f64) -> [f64; 2],
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// `canBalloon(map)`.
pub fn can_balloon(map: &MapView) -> bool {
    map.basis.is_some() && !map.unfold && map.kind != "section" && map.kind != "flat"
}

/// `gridFor(scene, map)`: the triangles of a view, in view coordinates, sorted into a grid (cached on the scene).
pub fn grid_for(scene: &Scene, map: &MapView) -> Option<Rc<Grid>> {
    let basis = map.basis?;
    let exploded = map.id == "iso" && scene.moved;
    let mut key = String::from(if exploded { "x" } else { "w" });
    key.push_str(
        &[basis[0][0], basis[0][1], basis[0][2], basis[1][0], basis[1][1], basis[1][2]]
            .iter()
            .map(|x| js::to_fixed(*x, 9))
            .collect::<Vec<_>>()
            .join(","),
    );
    if let Some(h) = &map.body_hide {
        let mut ids: Vec<&String> = h.iter().collect();
        ids.sort_by(|a, b| js::cmp16(a, b));
        key.push('|');
        key.push_str(&ids.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","));
    }
    if let Some(g) = scene.grids.borrow().get(&key) {
        return Some(Rc::clone(g));
    }
    let mesh = if exploded { scene.shown_mesh.as_ref().unwrap_or(&scene.mesh) } else { &scene.mesh };
    let mut tris: Vec<Tri> = Vec::new();
    let (mut u0, mut v0, mut u1, mut v1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (k, piece) in mesh.pieces.iter().enumerate() {
        if map.body_hide.as_ref().is_some_and(|h| h.contains(&piece.inst)) {
            continue; // a part this view leaves out is not there to be hit
        }
        let (p, ix) = (&piece.positions, &piece.indices);
        let n = p.len() / 3;
        let mut uvw = vec![0.0f64; n * 3];
        for i in 0..n {
            let q = [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]];
            uvw[i * 3] = v::dot(q, basis[0]);
            uvw[i * 3 + 1] = v::dot(q, basis[1]);
            uvw[i * 3 + 2] = v::dot(q, basis[2]);
        }
        for t in ix.chunks_exact(3) {
            let c: [[f64; 3]; 3] = [0, 1, 2].map(|j| {
                let i = t[j] as usize;
                [0, 1, 2].map(|a| uvw.get(i * 3 + a).copied().unwrap_or(f64::NAN))
            });
            let area = (c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (c[1][1] - c[0][1]);
            if js::abs(area) < 1e-12 {
                continue; // seen edge-on
            }
            tris.push(Tri { k, c, area });
            for q in &c {
                u0 = js::min(u0, q[0]);
                v0 = js::min(v0, q[1]);
                u1 = js::max(u1, q[0]);
                v1 = js::max(v1, q[1]);
            }
        }
    }
    let n = js::max(1.0, js::min(160.0, (tris.len() as f64).sqrt().ceil()));
    let cw = js::max(1e-9, (u1 - u0) / n);
    let ch = js::max(1e-9, (v1 - v0) / n);
    let mut g = Grid { tris: vec![], cells: HashMap::new(), n, u0, v0, cw, ch };
    for (ti, t) in tris.iter().enumerate() {
        let xs = [t.c[0][0], t.c[1][0], t.c[2][0]];
        let ys = [t.c[0][1], t.c[1][1], t.c[2][1]];
        let (i0, i1) = (g.at(js::min_of(xs), u0, cw), g.at(js::max_of(xs), u0, cw));
        let (j0, j1) = (g.at(js::min_of(ys), v0, ch), g.at(js::max_of(ys), v0, ch));
        let (mut i, i1) = (i0, i1);
        while i <= i1 {
            let mut j = j0;
            while j <= j1 {
                g.cells.entry((i * n + j) as i64).or_default().push(ti);
                j += 1.0;
            }
            i += 1.0;
        }
    }
    g.tris = tris;
    let g = Rc::new(g);
    scene.grids.borrow_mut().insert(key, Rc::clone(&g));
    Some(g)
}

/// `topAt(g, u, v)`: the nearest facet at (u, v): its instance index and depth, or none.
pub fn top_at(g: &Grid, u: f64, v: f64) -> Option<(usize, f64)> {
    let key = g.at(u, g.u0, g.cw) * g.n + g.at(v, g.v0, g.ch);
    if key.is_nan() {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    for ti in g.cells.get(&(key as i64)).map_or(&[][..], Vec::as_slice) {
        let t = &g.tris[*ti];
        let [a, b, c] = t.c;
        let s = ((u - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (v - a[1])) / t.area;
        let r = ((b[0] - a[0]) * (v - a[1]) - (u - a[0]) * (b[1] - a[1])) / t.area;
        if s < -1e-9 || r < -1e-9 || s + r > 1.0 + 1e-9 {
            continue;
        }
        let depth = a[2] + s * (b[2] - a[2]) + r * (c[2] - a[2]);
        if best.is_none_or(|bst| depth > bst.1) {
            best = Some((t.k, depth));
        }
    }
    best
}

/// What `hitInstance` finds: the part, the point in the world, and the view place.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub inst: String,
    pub point: V3,
    pub uv: [f64; 2],
}

/// `hitInstance(scene, map, uv, reach)`: the part seen at view coordinates uv (looking within `reach` view mm when the point itself is on no face).
pub fn hit_instance(scene: &Scene, map: &MapView, uv: [f64; 2], reach: f64) -> Option<Hit> {
    if !can_balloon(map) {
        return None;
    }
    let g = grid_for(scene, map)?;
    let basis = map.basis?;
    let mut tries: Vec<[f64; 2]> = vec![[0.0, 0.0]];
    if reach != 0.0 && !reach.is_nan() {
        for r in [reach / 3.0, reach] {
            for i in 0..12 {
                let a = f64::from(i) * std::f64::consts::PI / 6.0;
                tries.push([r * js::cos(a), r * js::sin(a)]);
            }
        }
    }
    for [du, dv] in tries {
        let (u, vv) = (uv[0] + du, uv[1] + dv);
        let Some((k, depth)) = top_at(&g, u, vv) else { continue };
        let point = v::add(v::add(v::mul(basis[0], u), v::mul(basis[1], vv)), v::mul(basis[2], depth));
        return Some(Hit { inst: scene.instances.get(k)?.id.clone(), point, uv: [u, vv] });
    }
    None
}

/// `localPoint(scene, viewId, inst, point)`: a point of a view as a point of a part in its own axes.
pub fn local_point(scene: &Scene, view_id: &str, inst: &str, point: V3) -> Option<V3> {
    let m = world_for(scene, view_id).get(inst)?;
    let p = v::apply_mat(&rigid_inverse(m), point);
    Some(p.map(|x| js::round(x * 1e5) / 1e5))
}

/// `visiblePoint(g, k)`: a place on part `k` that is really seen in this view, as far into a big visible face as can be found.
pub fn visible_point(g: &Grid, k: usize) -> Option<[f64; 2]> {
    let mut own: Vec<&Tri> = g.tris.iter().filter(|t| t.k == k && t.area > 0.0).collect();
    own.sort_by(|a, b| (b.area - a.area).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut tried = 0;
    let third = 1.0 / 3.0;
    for w in
        [[third, third, third], [0.6, 0.2, 0.2], [0.2, 0.6, 0.2], [0.2, 0.2, 0.6], [0.9, 0.05, 0.05], [0.05, 0.9, 0.05], [0.05, 0.05, 0.9]]
    {
        for t in &own {
            let at = |c: usize| w[0] * t.c[0][c] + w[1] * t.c[1][c] + w[2] * t.c[2][c];
            let (u, vv) = (at(0), at(1));
            if let Some((hk, _)) = top_at(g, u, vv) {
                if hk == k {
                    return Some([u, vv]);
                }
            }
            tried += 1;
            if tried > 4000 {
                return None;
            }
        }
    }
    None
}

/// The parts-list information `autoBalloons` reads (`info` of asmInfo): the bill of materials' rows (part id, name), the keys of the rows
/// that are listed, and how an instance finds its row's key.
pub struct BalloonInfo<'a> {
    pub bom: Vec<(String, String)>,
    pub listed: Option<HashSet<String>>,
    pub key_of: Option<&'a dyn Fn(&str) -> Option<String>>,
}

/// The sheet `autoBalloons` reads: its size and the items already on it (each with its `kind` and `box` [x0, y0, x1, y1]).
pub struct SheetLite {
    pub w: f64,
    pub h: f64,
    pub items: Vec<Value>,
}

/// A balloon `autoBalloons` made.
#[derive(Debug, Clone, PartialEq)]
pub struct Balloon {
    pub view: String,
    pub inst: String,
    pub p: V3,
    pub at: [f64; 2],
    pub off: [f64; 2],
}

/// What `autoBalloons` returns.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AutoBalloons {
    pub made: Vec<Balloon>,
    pub hidden: Vec<String>,
    pub already: usize,
    pub wrong_view: bool,
}

/// `autoBalloons(scene, info, drawing, sheet, viewId)`: a balloon for every parts-list part that has none anywhere on the drawing, on the
/// view `map` (None: the sheet has no such view). `drawing_items` = `drawing.items`.
pub fn auto_balloons(
    scene: &Scene,
    info: &BalloonInfo,
    drawing_items: &[Value],
    sheet: &SheetLite,
    map: Option<&MapView>,
    view_id: &str,
) -> AutoBalloons {
    let Some(map) = map.filter(|m| can_balloon(m)) else { return AutoBalloons { wrong_view: true, ..AutoBalloons::default() } };
    let key_for = |inst: &str| -> Option<String> {
        match info.key_of {
            Some(f) => f(inst),
            None => scene.instances.iter().find(|i| i.id == inst).map(|i| i.part.clone()),
        }
    };
    let have: HashSet<String> = drawing_items
        .iter()
        .filter(|q| jv::s(q, "kind") == "balloon")
        .filter_map(|q| key_for(jv::s(q, "inst")))
        .filter(|k| !k.is_empty())
        .collect();
    let Some(g) = grid_for(scene, map) else { return AutoBalloons::default() };
    let mut made: Vec<(Balloon, [f64; 2])> = Vec::new();
    let mut hidden: Vec<String> = Vec::new();
    let mut already = 0;
    for (pid, name) in &info.bom {
        if info.listed.as_ref().is_some_and(|l| !l.contains(pid)) {
            continue; // no new balloon for a part left off the list
        }
        if have.contains(pid) {
            already += 1;
            continue;
        }
        let mut best: Option<Hit> = None;
        let mut k = 0;
        while k < scene.instances.len() && best.is_none() {
            let inst = &scene.instances[k];
            let key = match info.key_of {
                Some(f) => f(&inst.id),
                None => Some(inst.part.clone()),
            };
            if key.as_deref() == Some(pid.as_str()) {
                if let Some(uv) = visible_point(&g, k) {
                    if !map.hidden.is_some_and(|h| h(uv[0], uv[1])) {
                        best = hit_instance(scene, map, uv, 0.0);
                    }
                }
            }
            k += 1;
        }
        match best {
            Some(b) => {
                let p = local_point(scene, view_id, &b.inst, b.point).unwrap_or([f64::NAN; 3]);
                let a = (map.to_sheet)(b.uv[0], b.uv[1]);
                made.push((
                    Balloon { view: view_id.to_string(), inst: b.inst, p, at: b.uv.map(|x| js::round(x * 1e4) / 1e4), off: [0.0; 2] },
                    a,
                ));
            }
            None => hidden.push(name.clone()),
        }
    }
    // a ring round the view: places along its outline, walked from each balloon's own direction until one is free
    let pad = 10.0;
    let (x0, y0, x1, y1) = (map.x - pad, map.y - pad, map.x + map.w + pad, map.y + map.h + pad);
    let (w, h) = (x1 - x0, y1 - y0);
    let per = 2.0 * (w + h);
    let on_ring = |s: f64| -> [f64; 2] {
        let s = ((s % per) + per) % per;
        if s < w {
            [x0 + s, y0]
        } else if s < w + h {
            [x1, y0 + s - w]
        } else if s < 2.0 * w + h {
            [x1 - (s - w - h), y1]
        } else {
            [x0, y1 - (s - 2.0 * w - h)]
        }
    };
    let nearest_s = |p: [f64; 2]| -> f64 {
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (dx, dy) = (p[0] - cx, p[1] - cy);
        if dx == 0.0 && dy == 0.0 {
            return 0.0;
        }
        let k = js::min(
            if dx != 0.0 { (w / 2.0) / js::abs(dx) } else { f64::INFINITY },
            if dy != 0.0 { (h / 2.0) / js::abs(dy) } else { f64::INFINITY },
        );
        let (qx, qy) = (cx + dx * k, cy + dy * k);
        if js::abs(qy - y0) < 1e-6 {
            return qx - x0;
        }
        if js::abs(qx - x1) < 1e-6 {
            return w + qy - y0;
        }
        if js::abs(qy - y1) < 1e-6 {
            return w + h + x1 - qx;
        }
        2.0 * w + h + y1 - qy
    };
    let boxed = |q: &Value| -> Option<[f64; 4]> {
        let a = jv::arr(q.get("box"));
        if a.is_empty() { None } else { Some([0, 1, 2, 3].map(|i| jv::as_num(a.get(i)).unwrap_or(f64::NAN))) }
    };
    let mut taken: Vec<[f64; 2]> = sheet
        .items
        .iter()
        .filter(|q| jv::s(q, "kind") == "balloon")
        .filter_map(boxed)
        .map(|b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0])
        .collect();
    let mut blocked: Vec<[f64; 4]> =
        sheet.items.iter().filter(|q| matches!(jv::s(q, "kind"), "partslist" | "table" | "note")).filter_map(boxed).collect();
    blocked.push([sheet.w - 190.0, 0.0, sheet.w, 52.0]); // the title block
    let free = |p: [f64; 2], taken: &[[f64; 2]]| -> bool {
        p[0] > 10.0 + BALLOON_R
            && p[1] > 10.0 + BALLOON_R
            && p[0] < sheet.w - 10.0 - BALLOON_R
            && p[1] < sheet.h - 10.0 - BALLOON_R
            && taken.iter().all(|q| js::hypot2(q[0] - p[0], q[1] - p[1]) >= 2.0 * BALLOON_R + 2.0)
            && !blocked
                .iter()
                .any(|b| p[0] > b[0] - BALLOON_R && p[0] < b[2] + BALLOON_R && p[1] > b[1] - BALLOON_R && p[1] < b[3] + BALLOON_R)
    };
    made.sort_by(|p, q| nearest_s(p.1).partial_cmp(&nearest_s(q.1)).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    for (mut b, a) in made {
        let s = nearest_s(a);
        let mut c = on_ring(s);
        let mut d = 0.0;
        while d <= per / 2.0 {
            if free(on_ring(s + d), &taken) {
                c = on_ring(s + d);
                break;
            }
            if free(on_ring(s - d), &taken) {
                c = on_ring(s - d);
                break;
            }
            d += 2.0;
        }
        taken.push(c);
        b.off = [js::round((c[0] - a[0]) * 100.0) / 100.0, js::round((c[1] - a[1]) * 100.0) / 100.0];
        out.push(b);
    }
    AutoBalloons { made: out, hidden, already, wrong_view: false }
}

/// `trailSegs(map, trails)`: chain lines from the assembled to the exploded places on the exploded isometric view; `trails` are world polylines.
pub fn trail_segs(map: &MapView, trails: &[Vec<V3>]) -> Vec<[f64; 4]> {
    let mut out = Vec::new();
    for pts in trails {
        for w in pts.windows(2) {
            let (a, b) = ((map.model_to_sheet)(w[0]), (map.model_to_sheet)(w[1]));
            out.push([a[0], a[1], b[0], b[1]]);
        }
    }
    out
}
