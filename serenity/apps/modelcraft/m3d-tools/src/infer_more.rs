//! The parts of infer.js (0.17) that `infer.rs` (an earlier copy of the file) does not have: soft and hidden edges picked
//! and window-selected (`pickSoftEdge`, `softEdgesIn`), window selection that can also pick the corners of edges
//! (`pickWindowAll` with an `allow` list, `vertexSel`), the dimension text size the file chooses (`setDimTextSize`,
//! `dimTextSize`, `dimTextBox`), where on a leader a click lands (`leadPart`), a mesh definition's faces and edges
//! (`localOfMesh`) and the scene's trees made ahead of time (`warmScene`).
//!
//! The JS answers `pickWindow` on a scene of placements through each definition's trees (`pickWindowTrees`); those find
//! the same items, only without measuring every one, so they are not repeated here: [`pick_window_all`] measures item by
//! item as the JS does for a scene with a section cut.

use std::cell::Cell;
use std::collections::HashMap;

use cc_geom::bvh::{BoxTree, boxes_of};
use cc_m3d::def::Def;
use cc_m3d::model::Model;
use cc_m3d::ops::Sel;
use cc_m3d::vec::{IDENT, M4, P3, apply, ray_to_segment};

use crate::camera::Camera;
use crate::infer::{Rect, seg_rect};
use crate::js::{hypot2, jmax, jmin, num_str};
use crate::scene::{LEdge, LFace, Local, LocalCache, Scene, cut_away};

thread_local! {
    static DIM_PX: Cell<f64> = const { Cell::new(12.0) };
}

/// `setDimTextSize(px)`: the dimension text size in screen pixels (the file's choice, set by the app); a size outside 8…32
/// (or not a number) is 12, the old fixed size.
pub fn set_dim_text_size(px: f64) {
    DIM_PX.with(|c| c.set(if px.is_finite() && (8.0..=32.0).contains(&px) { cc_m3d::js::round(px) } else { 12.0 }));
}
/// `dimTextSize()`
pub fn dim_text_size() -> f64 {
    DIM_PX.with(Cell::get)
}
/// `dimTextBox(M, text)`: the box of a dimension's text centred on screen point M, at the text size set: (x, y, w, h).
pub fn dim_text_box(m: &[f64], text: &str) -> (f64, f64, f64, f64) {
    let k = dim_text_size() / 12.0;
    let w = (text.encode_utf16().count() as f64 * 7.0) * k + 12.0;
    let h = 20.0 * k;
    let (x, y) = (m.first().copied().unwrap_or(f64::NAN), m.get(1).copied().unwrap_or(f64::NAN));
    (x - w / 2.0, y - h / 2.0, w, h)
}

/// A leader as laid out on screen: the end it points at, where its words go, and the words.
#[derive(Clone, Debug, Default)]
pub struct LeadLayout {
    /// `l.A`: the screen end (x, y)
    pub a: Option<[f64; 2]>,
    /// `l.M`: where the words are centred
    pub m: Option<[f64; 2]>,
    /// `l.text`
    pub text: String,
}

/// `leadPart(l, x, y, r)`: which part of leader layout l the screen point x, y is on: "end" (its point, within r), "words"
/// (their box), or None.
pub fn lead_part(l: &LeadLayout, x: f64, y: f64, r: f64) -> Option<&'static str> {
    if let Some(a) = l.a
        && hypot2(x - a[0], y - a[1]) <= r
    {
        return Some("end");
    }
    if let Some(m) = l.m {
        let (bx, by, bw, bh) = dim_text_box(&m, &l.text);
        if x >= bx && x <= bx + bw && y >= by && y <= by + bh {
            return Some("words");
        }
    }
    None
}

/// A picked corner: its place is its name (to a micrometre).
#[derive(Clone, Debug, PartialEq)]
pub struct VertexSel {
    pub id: String,
    pub p: P3,
}
/// `vertexSel(q)`: `{t: 'v', id: q.map((c) => +c.toFixed(6)).join(','), p}`.
pub fn vertex_sel(q: P3) -> VertexSel {
    let id = q
        .iter()
        .map(|c| {
            let s = cc_m3d::js::to_fixed(*c, 6);
            num_str(cc_m3d::js::str_num(&s))
        })
        .collect::<Vec<_>>()
        .join(",");
    VertexSel { id, p: q }
}

/// What a window can select: an edge, face or placement ('e', 'f', 'i'), or a corner ('v').
#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    Sel(Sel),
    Vertex(VertexSel),
}

fn starts_with(path: &[f64], pre: &[f64]) -> bool {
    pre.iter().enumerate().all(|(i, x)| path.get(i) == Some(x))
}
fn in_tri2(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let s = |u: [f64; 2], v: [f64; 2], w: [f64; 2]| (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0]);
    let (d1, d2, d3) = (s(a, b, p), s(b, c, p), s(c, a, p));
    !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
}

/// `pickWindow(sc, cam, rect, crossing, {path, allow})`: window (wholly inside) or crossing (touching) selection;
/// `allow` (the selection filter's kinds, "f" "e" "v" "i") keeps only those kinds, and asks for corners too when it has "v".
pub fn pick_window_all(sc: &Scene, cam: &Camera, rect: Rect, crossing: bool, path: &[f64], allow: Option<&[&str]>) -> Vec<Picked> {
    let vp = cam.view_proj();
    let (x0, x1) = (jmin(rect.x0, rect.x1), jmax(rect.x0, rect.x1));
    let (y0, y1) = (jmin(rect.y0, rect.y1), jmax(rect.y0, rect.y1));
    let inside = |s: &Option<[f64; 3]>| s.is_some_and(|s| s[0] >= x0 && s[0] <= x1 && s[1] >= y0 && s[1] <= y1);
    let seg_in = |a: P3, b: P3| -> bool {
        let (Some(aa), Some(bb)) = (cam.project_vp(a, &vp), cam.project_vp(b, &vp)) else { return false };
        if crossing { seg_rect([aa[0], aa[1]], [bb[0], bb[1]], x0, y0, x1, y1) } else { inside(&Some(aa)) && inside(&Some(bb)) }
    };
    // per selectable item: every segment must pass (window) / any segment (crossing)
    struct Item {
        sel: Picked,
        all: bool,
        any: bool,
    }
    let mut order: Vec<String> = Vec::new();
    let mut items: HashMap<String, Item> = HashMap::new();
    let set = |order: &mut Vec<String>, items: &mut HashMap<String, Item>, k: String, it: Item| {
        if items.insert(k.clone(), it).is_none() {
            order.push(k);
        }
    };
    let wants_v = allow.is_some_and(|a| a.contains(&"v"));
    for e in sc.edges() {
        if !starts_with(&e.path, path) {
            continue;
        }
        let deeper = e.path.len() > path.len();
        let sel = if deeper { Sel::new("i", e.path[path.len()]) } else { Sel::new("e", e.id) };
        if !deeper && e.soft {
            continue;
        }
        let ok = seg_in(e.a, e.b);
        let k = format!("{}{}", sel.t, num_str(sel.id));
        let (mut all, mut any) = (true, false);
        if let Some(it) = items.get(&k) {
            all = it.all;
            any = it.any;
        }
        set(&mut order, &mut items, k, Item { sel: Picked::Sel(sel), all: all && ok, any: any || ok });
        if wants_v && !deeper {
            for q in [e.a, e.b] {
                if inside(&cam.project_vp(q, &vp)) {
                    let v = vertex_sel(q);
                    set(&mut order, &mut items, format!("v{}", v.id), Item { sel: Picked::Vertex(v), all: true, any: true });
                }
            }
        }
    }
    for f in sc.faces() {
        if !starts_with(&f.path, path) {
            continue;
        }
        let deeper = f.path.len() > path.len();
        let sel = if deeper { Sel::new("i", f.path[path.len()]) } else { Sel::new("f", f.id) };
        let (mut all, mut any) = (true, false);
        for [a, b, c] in &f.tris {
            for (p, q) in [(*a, *b), (*b, *c), (*c, *a)] {
                let o = seg_in(p, q);
                all = all && o;
                any = any || o;
            }
        }
        if crossing && !any {
            // the window may sit wholly inside a face
            let c = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
            for [a, b, cc] in &f.tris {
                if let (Some(aa), Some(bb), Some(c3)) = (cam.project_vp(*a, &vp), cam.project_vp(*b, &vp), cam.project_vp(*cc, &vp))
                    && in_tri2(c, [aa[0], aa[1]], [bb[0], bb[1]], [c3[0], c3[1]])
                {
                    any = true;
                    break;
                }
            }
        }
        let k = format!("{}{}", sel.t, num_str(sel.id));
        let (pa, pn) = items.get(&k).map_or((true, false), |it| (it.all, it.any));
        set(&mut order, &mut items, k, Item { sel: Picked::Sel(sel), all: pa && all, any: pn || any });
    }
    let found: Vec<Picked> =
        order.iter().filter_map(|k| items.get(k)).filter(|it| if crossing { it.any } else { it.all }).map(|it| it.sel.clone()).collect();
    match allow {
        Some(a) => found
            .into_iter()
            .filter(|p| match p {
                Picked::Sel(s) => a.contains(&s.t.as_str()),
                Picked::Vertex(_) => a.contains(&"v"),
            })
            .collect(),
        None => found,
    }
}

/// `pickSoftEdge(sc, cam, x, y, {def, m, path, radius})`: the soft and hidden edges of the open context, which `pick` leaves
/// out: the edge nearest the pointer (not behind a face) as {t: "e", id}, or None. `def` and `m` are the open context's
/// definition and matrix.
#[allow(clippy::too_many_arguments)]
pub fn pick_soft_edge(sc: &Scene, cam: &Camera, x: f64, y: f64, def: &Def, m: &M4, path: &[f64], radius: f64) -> Option<Sel> {
    let ray = cam.ray(x, y);
    let vp = cam.view_proj();
    let occ = sc.hit(&ray, Some(&|f: &crate::scene::SFace| starts_with(&f.path, path)));
    let mut best: Option<(f64, f64)> = None;
    for (id, e) in def.edges.iter() {
        if !e.soft && !e.hidden {
            continue;
        }
        let (a, b) = (apply(m, def.v(e.a)), apply(m, def.v(e.b)));
        let (t, _, _, on_seg) = ray_to_segment(ray.o, ray.d, a, b);
        if t < 0.0 || cut_away(sc.keep.as_ref(), on_seg) {
            continue;
        }
        let Some(s) = cam.project_vp(on_seg, &vp) else { continue };
        let d = hypot2(s[0] - x, s[1] - y);
        if d > radius || best.is_some_and(|b| d >= b.0) {
            continue;
        }
        if let Some(o) = &occ
            && t > o.t + jmax(1e-4, o.t * 1e-3)
        {
            continue;
        }
        best = Some((d, id));
    }
    best.map(|(_, id)| Sel::new("e", id))
}

/// `softEdgesIn(cam, rect, crossing, {def, m})`: the soft and hidden edges of the open context inside a window (or
/// touching it, for a crossing window).
pub fn soft_edges_in(cam: &Camera, rect: Rect, crossing: bool, def: &Def, m: &M4) -> Vec<Sel> {
    let vp = cam.view_proj();
    let (x0, x1) = (jmin(rect.x0, rect.x1), jmax(rect.x0, rect.x1));
    let (y0, y1) = (jmin(rect.y0, rect.y1), jmax(rect.y0, rect.y1));
    let inside = |s: [f64; 3]| s[0] >= x0 && s[0] <= x1 && s[1] >= y0 && s[1] <= y1;
    let mut out = Vec::new();
    for (id, e) in def.edges.iter() {
        if !e.soft && !e.hidden {
            continue;
        }
        let a = cam.project_vp(apply(m, def.v(e.a)), &vp);
        let b = cam.project_vp(apply(m, def.v(e.b)), &vp);
        if let (Some(a), Some(b)) = (a, b)
            && (if crossing { seg_rect([a[0], a[1]], [b[0], b[1]], x0, y0, x1, y1) } else { inside(a) && inside(b) })
        {
            out.push(Sel::new("e", id));
        }
    }
    out
}

/// `localOfMesh(def)`: a mesh definition's faces and edges (0.7 MD.1), from the mesh's arrays: triangles into the face
/// tree; the faces (id = the mesh's face index); edges = sharp and open edges. None when `def` holds no mesh.
pub fn local_of_mesh(def: &Def) -> Option<Local> {
    use cc_m3d::mesh_ws::{FL_HIDE, FL_SHARP};
    let mesh = def.mesh.as_ref()?;
    let t = mesh.triangulate(false);
    let mut local: Vec<i64> = vec![-1; mesh.nf];
    let mut fidx: Vec<usize> = Vec::new();
    for i in 0..t.n {
        let f = *t.face.get(i)? as usize;
        if *local.get(f)? < 0 {
            local[f] = fidx.len() as i64;
            fidx.push(f);
        }
    }
    let mut tri = vec![0.0; t.n * 9];
    let mut tri_face = vec![0u32; t.n];
    let mut tb = vec![0.0; t.n * 6];
    let mut faces: Vec<LFace> =
        fidx.iter().map(|&f| LFace { id: f as f64, tris: Vec::new(), n: mesh.face_normal(f as i32), p: [0.0; 3] }).collect();
    for i in 0..t.n {
        let lf = local[*t.face.get(i)? as usize] as usize;
        tri_face[i] = lf as u32;
        let mut pts = [[0.0; 3]; 3];
        for (k, pt) in pts.iter_mut().enumerate() {
            let v = mesh.half_edge_vertex(*t.tri.get(i * 3 + k)?);
            *pt = mesh.pos(v);
            tri[i * 9 + k * 3..i * 9 + k * 3 + 3].copy_from_slice(pt);
        }
        for a in 0..3 {
            let (x, y, z) = (tri[i * 9 + a], tri[i * 9 + 3 + a], tri[i * 9 + 6 + a]);
            tb[i * 6 + a] = jmin(jmin(x, y), z);
            tb[i * 6 + 3 + a] = jmax(jmax(x, y), z);
        }
        faces.get_mut(lf)?.tris.push(pts);
    }
    for f in &mut faces {
        // `tris[0]?.[0] || [0, 0, 0]`
        f.p = f.tris.first().map_or([0.0; 3], |t| t[0]);
    }
    let mut edges: Vec<LEdge> = Vec::new();
    for h in 0..mesh.nh as i32 {
        if mesh.he_dead(h) || mesh.face_flag(mesh.half_edge_face(h), FL_HIDE) {
            continue;
        }
        let tw = mesh.half_edge_twin(h);
        if tw >= 0 && (tw < h || mesh.half_edge_flag(h) & FL_SHARP == 0) {
            continue;
        }
        edges.push(LEdge { id: h as f64, a: mesh.pos(mesh.half_edge_vertex(h)), b: mesh.pos(mesh.head(h)), soft: false });
    }
    let lists: Vec<[P3; 2]> = edges.iter().map(|e| [e.a, e.b]).collect();
    Some(Local {
        faces,
        edges,
        tri,
        tri_face,
        ftree: BoxTree::new(tb),
        etree: BoxTree::new(boxes_of(lists.iter().map(|l| &l[..]), 0.0)),
        boxes: Default::default(),
    })
}

/// `warmScene(model, more)`: make the trees of the definitions on screen ahead of time, a few at a time while `more()`
/// (idle time left), so the first hover over a big model does not wait for them. → true when every one is ready.
pub fn warm_scene(model: &Model, cache: &mut LocalCache, more: &mut dyn FnMut() -> bool) -> bool {
    let mut seen: Vec<String> = Vec::new();
    let mut todo: Vec<String> = Vec::new();
    model.walk_shown("root", &IDENT, &mut |d, _, _, _| {
        if seen.contains(&d.id) {
            return false;
        }
        seen.push(d.id.clone());
        if !cache.is_fresh(d) {
            todo.push(d.id.clone());
        }
        true
    });
    for id in todo {
        if !more() {
            return false;
        }
        if let Some(d) = model.defs.get(&id) {
            let _ = cache.get(d);
        }
    }
    true
}
