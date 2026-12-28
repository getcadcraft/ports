//! cam.js `machineModel` (0.17.0): the part seen from the machine. The JS builds a closure bundle (`ctx.model`); here it is
//! [`Model`], a struct built by [`machine_model`] from the exact model's regen data (a JSON value: `mesh {positions,
//! indices, triFace}`, `stats {bbox}`, `faces`, `edges`, `sketches`) and the setup. Every coordinate it hands out is in the
//! work frame. The brep itself is not needed: the regen is plain data.
//!
//! Queries: [`Model::height_at`], [`Model::top_plane`], [`Model::triangles_in`], [`Model::material_below`],
//! [`Model::face_loops`], [`Model::cylinder_info`], [`Model::holes`], [`Model::edge_prims`], [`Model::edge_loop`],
//! [`Model::face_index`], [`Model::edge_index`], [`Model::edge_path`], [`Model::to_m`], [`Model::to_world`].

use crate::cam::axis_frame;
use crate::cam_2d::sheet_of;
use crate::cam_blend::edge_path;
use crate::cam_geo::{EdgeCircle, arc_through, chain_line, chain_open, circum, snap_loop};
use crate::cam_kin::{is_tilted, mul_mv, mul_tv, orient_matrix};
use crate::cam_offset as o;
use crate::cam_pattern::places_of;
use crate::cam_sim::SimGrid;
use crate::cam_zmap::{SimModel, SimStock};
use crate::faces::{Mesh, boundary_loops};
use crate::i18n::t;
use crate::js;
use crate::jv;
use crate::lineage::{edge_score, line_score};
use serde_json::Value;
use std::rc::Rc;

type V3 = [f64; 3];
type P2 = [f64; 2];

/// The stock of a model: `{kind box|cylinder, min, max, c, r}` (work frame).
#[derive(Clone, Debug, PartialEq)]
pub struct StockBox {
    pub kind: String,
    pub min: V3,
    pub max: V3,
    pub c: Option<P2>,
    pub r: Option<f64>,
}

impl StockBox {
    /// The JSON the JS object is.
    pub fn to_value(&self) -> Value {
        jv::obj(vec![
            ("kind", Value::String(self.kind.clone())),
            ("min", jv::pt3(self.min)),
            ("max", jv::pt3(self.max)),
            ("c", self.c.map_or(Value::Null, jv::pt2)),
            ("r", self.r.map_or(Value::Null, jv::num)),
        ])
    }
    /// From the JSON form.
    pub fn from_value(v: &Value) -> StockBox {
        StockBox {
            kind: jv::s(v, "kind").to_string(),
            min: p3(v.get("min")),
            max: p3(v.get("max")),
            c: v.get("c").filter(|c| !c.is_null()).map(|c| p2(Some(c))),
            r: v.get("r").filter(|r| !r.is_null()).and_then(|r| jv::as_num(Some(r))),
        }
    }
}

/// How the stock is turned over for side B: the flip of points and of directions.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Flip {
    None,
    /// about X: `[x, 2ym - y, 2zm - z]`
    AboutX(f64, f64),
    /// about Y: `[2xm - x, y, 2zm - z]`
    AboutY(f64, f64),
}

impl Flip {
    fn pt(self, p: V3) -> V3 {
        match self {
            Flip::None => p,
            Flip::AboutX(ym, zm) => [p[0], 2.0 * ym - p[1], 2.0 * zm - p[2]],
            Flip::AboutY(xm, zm) => [2.0 * xm - p[0], p[1], 2.0 * zm - p[2]],
        }
    }
    fn dir(self, n: V3) -> V3 {
        match self {
            Flip::None => n,
            Flip::AboutX(..) => [n[0], -n[1], -n[2]],
            Flip::AboutY(..) => [-n[0], n[1], -n[2]],
        }
    }
}

/// One triangle bin grid of the model's mesh (XY).
#[derive(Clone, Debug)]
struct Bins {
    n: usize,
    x0: f64,
    y0: f64,
    w: f64,
    h: f64,
    cells: Vec<Vec<usize>>,
}

/// What `edgeLoop` found.
#[derive(Clone, Debug)]
pub enum EdgeLoop {
    /// a closed chain `{z, loop}`
    Closed { z: f64, loop_: Vec<Value> },
    /// one open line without branches `{z, open: true, chain}`
    Open { z: f64, chain: Vec<Value> },
}

/// `ctx.model`: the part in machine coordinates.
#[derive(Clone, Debug)]
pub struct Model {
    /// the worked-out places of a pattern (`{n, x, y, on}`), or None
    pub places: Option<Vec<Value>>,
    /// the whole plate of a pattern
    pub plate: Option<StockBox>,
    /// the order of a pattern's places
    pub order: Option<String>,
    /// the setup's axis key
    pub axis: String,
    /// `'a'` or `'b'`
    pub side: String,
    /// the work frame's axes in world coordinates
    pub frame: (V3, V3, V3),
    /// a job cut from a drawing, with no solid
    pub sheet: bool,
    /// the work origin in the setup's frame
    pub origin: V3,
    pub stock: StockBox,
    pub stock0: StockBox,
    /// the tilt/turn of this frame, if any
    pub orient: Option<Value>,
    pub q: [[f64; 3]; 3],
    pub box_min: V3,
    pub box_max: V3,
    pub top: f64,
    pub bottom: f64,
    /// the faces in the work frame (`{...f, at, n, o, axis {o, d}}`)
    pub faces: Vec<Value>,
    /// the edges in the work frame (`{...e, a, b, at}`)
    pub edges: Vec<Value>,
    /// the mesh in the work frame (`positions` f64)
    pub mesh: Mesh,
    pub tol: f64,
    regen_faces: Vec<Value>,
    regen_edges: Vec<Value>,
    ax: (V3, V3, V3),
    tilted: bool,
    o0: V3,
    flip: Flip,
    bins: Bins,
    ends: Vec<V3>,
    circles: Vec<(f64, EdgeCircle)>,
    /// a stand-in for the solid (cam-sheets.js): the loops each face `i` gives, `faceIndex` reads `ref.i`
    stand_loops: Option<Vec<Vec<Vec<Value>>>>,
}

fn p3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn p2(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn d3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn len3(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn vmin(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::INFINITY, js::min)
}
fn vmax(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::NEG_INFINITY, js::max)
}
fn nz(v: Option<&Value>, d: f64) -> f64 {
    match v {
        None | Some(Value::Null) => d,
        v => jv::as_num(v).unwrap_or(f64::NAN),
    }
}
fn str_list(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().map(|x| js::str_of(Some(x))).collect()
}

/// `findFace(faces, ref)` (brep.js): the face (index into a regen's `faces`) a FaceRef means now; None = gone.
pub fn find_face(faces: &[Value], r: &Value) -> Option<usize> {
    let mut best = None;
    let mut bd = f64::INFINITY;
    let mut bs = 0.0;
    let rname = r.get("name");
    let want_line = r.get("line").and_then(|l| l.as_str());
    for (i, f) in faces.iter().enumerate() {
        let same = jv::strict_eq(f.get("name"), rname);
        let was = jv::arr(f.get("was")).iter().any(|w| jv::strict_eq(Some(w), rname));
        if !same && !was {
            continue;
        }
        let s = line_score(want_line, f.get("line").and_then(|l| l.as_str()));
        let d = if jv::truthy(r.get("at")) {
            len3(sub3(p3(f.get("at")), p3(r.get("at"))))
        } else if same {
            0.0
        } else {
            1.0
        };
        if s != 0.0 && (s > bs || (s == bs && d < bd)) {
            bs = s;
            bd = d;
            best = Some(i);
        }
    }
    best
}

/// `findEdge(edges, ref)` (brep.js): the edge an EdgeRef means now; None = gone.
pub fn find_edge(edges: &[Value], r: &Value) -> Option<usize> {
    let mut fl = str_list(r.get("faces"));
    fl.sort_by(|a, b| js::cmp16(a, b));
    let key = fl.join("|");
    let want: Option<[Option<String>; 2]> = r.get("lines").filter(|l| jv::truthy(Some(l))).map(|l| {
        let a = jv::arr(Some(l));
        let g = |i: usize| a.get(i).and_then(|x| x.as_str()).map(|s| s.to_string());
        [g(0), g(1)]
    });
    let mut best = None;
    let mut bd = f64::INFINITY;
    let mut bs = 0.0;
    for (i, e) in edges.iter().enumerate() {
        let same = e.get("key").and_then(|k| k.as_str()) == Some(key.as_str());
        let alt = jv::arr(e.get("alt")).iter().any(|a| a.as_str() == Some(key.as_str()));
        if !same && !alt {
            continue;
        }
        let have: Option<[Option<String>; 2]> = e.get("lines").filter(|l| jv::truthy(Some(l))).map(|l| {
            let a = jv::arr(Some(l));
            let g = |i: usize| a.get(i).and_then(|x| x.as_str()).map(|s| s.to_string());
            [g(0), g(1)]
        });
        let s = edge_score(&fl, want.as_ref(), have.as_ref());
        let d = if jv::truthy(r.get("at")) { len3(sub3(p3(e.get("at")), p3(r.get("at")))) } else { 0.0 };
        if s != 0.0 && (s > bs || (s == bs && d < bd)) {
            bs = s;
            bd = d;
            best = Some(i);
        }
    }
    best
}

/// `machineModel(regen, setup, orient, side)`: the part, seen from the machine. Errors are the JS's thrown messages.
pub fn machine_model(regen: &Value, setup: &Value, orient: Option<&Value>, side: &str) -> Result<Model, String> {
    let has_mesh = regen.get("mesh").is_some_and(|m| !m.is_null());
    let sheet = if jv::truthy(Some(regen)) && !has_mesh && !is_tilted(orient) { sheet_of(jv::arr(regen.get("sketches"))) } else { None };
    if sheet.is_none() && (!jv::truthy(Some(regen)) || !has_mesh || !jv::truthy(regen.get("stats"))) {
        return Err(t("mfg.no_solid", &[]));
    }
    let is_sheet = sheet.is_some();
    let empty = Value::Null;
    let (mesh_pos, mesh_idx, mesh_tf): (Vec<f64>, Vec<u32>, Vec<i64>) = if is_sheet {
        (Vec::new(), Vec::new(), Vec::new())
    } else {
        let m = regen.get("mesh").unwrap_or(&empty);
        (
            jv::arr(m.get("positions")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect(),
            jv::arr(m.get("indices")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(0.0) as u32).collect(),
            jv::arr(m.get("triFace")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(-1.0) as i64).collect(),
        )
    };
    let axis_key = setup.get("axis").and_then(|a| a.as_str()).unwrap_or("+y");
    let ax = if let Some(s) = &sheet {
        let a = s.get("axes").unwrap_or(&empty);
        (p3(a.get("x")), p3(a.get("y")), p3(a.get("z")))
    } else {
        axis_frame(axis_key).or_else(|| axis_frame("+y")).unwrap_or(([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]))
    };
    let rot = |p: V3| [d3(p, ax.0), d3(p, ax.1), d3(p, ax.2)];
    let tilted = is_tilted(orient);
    let q = orient_matrix(if tilted { orient } else { None });
    let setup_stock = setup.get("stock").unwrap_or(&empty);
    let (bmin, bmax, st_kind, st_mode, st_side, st_top, st_bottom, st_size, st_r);
    if let Some(s) = &sheet {
        let smn = p3(s.get("min"));
        let smx = p3(s.get("max"));
        let thick = nz(setup_stock.get("thickness"), 6.0);
        bmin = [smn[0], smn[1], smx[2] - thick];
        bmax = smx;
        st_kind = "box".to_string();
        st_mode = "offset".to_string();
        st_side = nz(setup_stock.get("margin"), 10.0);
        st_top = 0.0;
        st_bottom = 0.0;
        st_size = [0.0; 3];
        st_r = 0.0;
    } else {
        let bb = regen.get("stats").and_then(|s| s.get("bbox")).unwrap_or(&empty);
        let (wmn, wmx) = (p3(bb.get("min")), p3(bb.get("max")));
        let mut corners = Vec::new();
        for x in [wmn[0], wmx[0]] {
            for y in [wmn[1], wmx[1]] {
                for z in [wmn[2], wmx[2]] {
                    corners.push(rot([x, y, z]));
                }
            }
        }
        bmin = [0, 1, 2].map(|k| vmin(corners.iter().map(|c| c[k])));
        bmax = [0, 1, 2].map(|k| vmax(corners.iter().map(|c| c[k])));
        st_kind = jv::s(setup_stock, "kind").to_string();
        st_mode = jv::s(setup_stock, "mode").to_string();
        st_side = jv::n(setup_stock, "side");
        st_top = jv::n(setup_stock, "top");
        st_bottom = jv::n(setup_stock, "bottom");
        st_size = p3(setup_stock.get("size"));
        st_r = jv::n(setup_stock, "r");
    }
    let kin_none =
        setup.get("machine").and_then(|m| m.get("kin")).filter(|k| jv::truthy(Some(k))).and_then(|k| k.as_str()).unwrap_or("none")
            == "none";
    let places: Option<Vec<Value>> =
        if jv::truthy(setup.get("pattern")) && st_kind != "cylinder" && !jv::truthy(setup.get("sides")) && kin_none && !tilted {
            setup.get("pattern").map(places_of)
        } else {
            None
        };
    let span: Option<[[f64; 2]; 2]> = places.as_ref().map(|pl| {
        [0, 1].map(|k| {
            let v: Vec<f64> = pl.iter().map(|p| jv::n(p, if k == 1 { "y" } else { "x" })).collect();
            [vmin(v.iter().copied()), vmax(v.iter().copied())]
        })
    });
    let (mut smin, mut smax): (V3, V3);
    if st_mode == "fixed" {
        let sp = span.unwrap_or([[0.0, 0.0], [0.0, 0.0]]);
        let sx = if span.is_some() { (sp[0][0] + sp[0][1]) / 2.0 } else { 0.0 };
        let sy = if span.is_some() { (sp[1][0] + sp[1][1]) / 2.0 } else { 0.0 };
        let cx = (bmin[0] + bmax[0]) / 2.0 + sx;
        let cy = (bmin[1] + bmax[1]) / 2.0 + sy;
        let top = bmax[2] + st_top;
        smin = [cx - st_size[0] / 2.0, cy - st_size[1] / 2.0, top - st_size[2]];
        smax = [cx + st_size[0] / 2.0, cy + st_size[1] / 2.0, top];
    } else {
        smin = [bmin[0] - st_side, bmin[1] - st_side, bmin[2] - st_bottom];
        smax = [bmax[0] + st_side, bmax[1] + st_side, bmax[2] + st_top];
    }
    let mut cyl: Option<(P2, f64)> = None;
    if st_kind == "cylinder" {
        let c = [(bmin[0] + bmax[0]) / 2.0, (bmin[1] + bmax[1]) / 2.0];
        let r = if st_mode == "fixed" { st_r } else { js::hypot2(bmax[0] - bmin[0], bmax[1] - bmin[1]) / 2.0 + st_side };
        cyl = Some((c, r));
        smin = [c[0] - r, c[1] - r, smin[2]];
        smax = [c[0] + r, c[1] + r, smax[2]];
    }
    let mut one: Option<(V3, V3)> = None;
    if places.is_some() {
        let m = if jv::s(setup_stock, "mode") == "fixed" && !is_sheet { jv::n(setup_stock, "side") } else { st_side };
        one = Some(([bmin[0] - m, bmin[1] - m, smin[2]], [bmax[0] + m, bmax[1] + m, smax[2]]));
        if st_mode != "fixed" {
            let sp = span.unwrap_or([[0.0, 0.0], [0.0, 0.0]]);
            smin = [smin[0] + sp[0][0], smin[1] + sp[1][0], smin[2]];
            smax = [smax[0] + sp[0][1], smax[1] + sp[1][1], smax[2]];
        }
    }
    let sc = [(smin[0] + smax[0]) / 2.0, (smin[1] + smax[1]) / 2.0];
    let bc = [(bmin[0] + bmax[0]) / 2.0, (bmin[1] + bmax[1]) / 2.0];
    let o0: V3 = match jv::s(setup, "origin") {
        "stock-top-min" => [smin[0], smin[1], smax[2]],
        "stock-top-centre" => [sc[0], sc[1], smax[2]],
        "stock-bottom-min" => [smin[0], smin[1], smin[2]],
        "stock-bottom-centre" => [sc[0], sc[1], smin[2]],
        "model-top-centre" => [bc[0], bc[1], bmax[2]],
        "model-origin" => [0.0, 0.0, 0.0],
        _ => [smin[0], smin[1], smax[2]],
    };
    let sh = |p: V3| [p[0] - o0[0], p[1] - o0[1], p[2] - o0[2]];
    let turn_about = if side == "b" && jv::truthy(setup.get("sides")) && !tilted && !is_sheet {
        Some(jv::s(&setup["sides"], "about").to_string())
    } else {
        None
    };
    let stock0 = {
        let (mn, mx) = one.unwrap_or((smin, smax));
        StockBox {
            kind: if cyl.is_some() { "cylinder".into() } else { "box".into() },
            min: sh(mn),
            max: sh(mx),
            c: cyl.map(|(c, _)| [c[0] - o0[0], c[1] - o0[1]]),
            r: cyl.map(|(_, r)| r),
        }
    };
    let plate = if places.is_some() { Some(StockBox { kind: "box".into(), min: sh(smin), max: sh(smax), c: None, r: None }) } else { None };
    let mut stock = stock0.clone();
    let mut bx = (sh(bmin), sh(bmax));
    let mut flip = Flip::None;
    if let Some(about) = &turn_about {
        let ym = (stock0.min[1] + stock0.max[1]) / 2.0;
        let zm = (stock0.min[2] + stock0.max[2]) / 2.0;
        let xm = (stock0.min[0] + stock0.max[0]) / 2.0;
        flip = if about == "x" { Flip::AboutX(ym, zm) } else { Flip::AboutY(xm, zm) };
        let a = flip.pt(bx.0);
        let b = flip.pt(bx.1);
        bx = ([0, 1, 2].map(|k| js::min(a[k], b[k])), [0, 1, 2].map(|k| js::max(a[k], b[k])));
    }
    let to_m0 = |p: V3| if tilted { mul_tv(q, sh(rot(p))) } else { sh(rot(p)) };
    let to_m = |p: V3| flip.pt(to_m0(p));
    let rot_d = |p: V3| flip.dir(if tilted { mul_tv(q, rot(p)) } else { rot(p) });
    // mesh
    let nv = mesh_pos.len() / 3;
    let mut pos = vec![0.0; mesh_pos.len()];
    for i in 0..nv {
        let m = to_m([mesh_pos[i * 3], mesh_pos[i * 3 + 1], mesh_pos[i * 3 + 2]]);
        pos[i * 3] = m[0];
        pos[i * 3 + 1] = m[1];
        pos[i * 3 + 2] = m[2];
    }
    if tilted {
        let mut mn = [f64::INFINITY; 3];
        let mut mx = [f64::NEG_INFINITY; 3];
        for i in (0..pos.len()).step_by(3) {
            for k in 0..3 {
                if pos[i + k] < mn[k] {
                    mn[k] = pos[i + k];
                }
                if pos[i + k] > mx[k] {
                    mx[k] = pos[i + k];
                }
            }
        }
        bx = (mn, mx);
        let mut sn = [f64::INFINITY; 3];
        let mut sx = [f64::NEG_INFINITY; 3];
        for x in [stock0.min[0], stock0.max[0]] {
            for y in [stock0.min[1], stock0.max[1]] {
                for z in [stock0.min[2], stock0.max[2]] {
                    let m = mul_tv(q, [x, y, z]);
                    for k in 0..3 {
                        sn[k] = js::min(sn[k], m[k]);
                        sx[k] = js::max(sx[k], m[k]);
                    }
                }
            }
        }
        stock = StockBox { kind: "box".into(), min: sn, max: sx, c: None, r: None };
    }
    let regen_faces: Vec<Value> = if is_sheet { Vec::new() } else { jv::arr(regen.get("faces")).to_vec() };
    let regen_edges: Vec<Value> = if is_sheet { Vec::new() } else { jv::arr(regen.get("edges")).to_vec() };
    let faces: Vec<Value> = regen_faces
        .iter()
        .map(|f| {
            let mut g = f.clone();
            jv::set(&mut g, "at", jv::pt3(to_m(p3(f.get("at")))));
            if jv::truthy(f.get("n")) {
                jv::set(&mut g, "n", jv::pt3(rot_d(p3(f.get("n")))));
                jv::set(&mut g, "o", jv::pt3(to_m(p3(f.get("o")))));
            }
            if let Some(a) = f.get("axis").filter(|a| jv::truthy(Some(a))) {
                jv::set(&mut g, "axis", jv::obj(vec![("o", jv::pt3(to_m(p3(a.get("o"))))), ("d", jv::pt3(rot_d(p3(a.get("d")))))]));
            }
            g
        })
        .collect();
    let edges: Vec<Value> = regen_edges
        .iter()
        .map(|e| {
            let mut g = e.clone();
            jv::set(&mut g, "a", jv::pt3(to_m(p3(e.get("a")))));
            jv::set(&mut g, "b", jv::pt3(to_m(p3(e.get("b")))));
            jv::set(&mut g, "at", jv::pt3(to_m(p3(e.get("at")))));
            g
        })
        .collect();
    let size = js::max_of(std::iter::once(1.0).chain((0..3).map(|k| bx.1[k] - bx.0[k])));
    let tol = 1e-4 + 2e-6 * size;
    // triangle bins
    let nt = mesh_idx.len() / 3;
    let bin_n = js::max(4.0, js::min(256.0, js::round((nt as f64 / 2.0).sqrt()))) as usize;
    let bx0 = bx.0[0] - 1e-6;
    let by0 = bx.0[1] - 1e-6;
    let bw = (bx.1[0] - bx.0[0] + 2e-6) / bin_n as f64;
    let bh = (bx.1[1] - bx.0[1] + 2e-6) / bin_n as f64;
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); bin_n * bin_n];
    for tr in 0..nt {
        let (a, b, c) = (mesh_idx[tr * 3] as usize, mesh_idx[tr * 3 + 1] as usize, mesh_idx[tr * 3 + 2] as usize);
        let xs = [pos[a * 3], pos[b * 3], pos[c * 3]];
        let ys = [pos[a * 3 + 1], pos[b * 3 + 1], pos[c * 3 + 1]];
        let i0 = js::max(0.0, ((vmin(xs.iter().copied()) - bx0) / bw).floor());
        let i1 = js::min(bin_n as f64 - 1.0, ((vmax(xs.iter().copied()) - bx0) / bw).floor());
        let j0 = js::max(0.0, ((vmin(ys.iter().copied()) - by0) / bh).floor());
        let j1 = js::min(bin_n as f64 - 1.0, ((vmax(ys.iter().copied()) - by0) / bh).floor());
        if i0.is_nan() || i1.is_nan() || j0.is_nan() || j1.is_nan() {
            continue;
        }
        let (mut i, mut j) = (i0 as usize, j0 as usize);
        while i as f64 <= i1 {
            j = j0 as usize;
            while j as f64 <= j1 {
                cells[j * bin_n + i].push(tr);
                j += 1;
            }
            i += 1;
        }
    }
    // exact vertices and circles from the edge table
    let mut ends: Vec<V3> = Vec::new();
    for e in &edges {
        let (a, b) = (p3(e.get("a")), p3(e.get("b")));
        ends.push(a);
        if js::hypot2(a[0] - b[0], a[1] - b[1]) > tol || (a[2] - b[2]).abs() > tol {
            ends.push(b);
        }
    }
    let mut circles: Vec<(f64, EdgeCircle)> = Vec::new();
    for e in &edges {
        let (a, b, at) = (p3(e.get("a")), p3(e.get("b")), p3(e.get("at")));
        if jv::s(e, "type") != "circle" || (a[2] - b[2]).abs() > tol || (a[2] - at[2]).abs() > tol {
            continue;
        }
        let (c, r);
        if js::hypot2(a[0] - b[0], a[1] - b[1]) < tol {
            c = [(a[0] + at[0]) / 2.0, (a[1] + at[1]) / 2.0];
            r = js::hypot2(a[0] - at[0], a[1] - at[1]) / 2.0;
        } else {
            match circum([a[0], a[1]], [at[0], at[1]], [b[0], b[1]]) {
                Some((cc, rr)) => {
                    c = cc;
                    r = rr;
                }
                None => continue,
            }
        }
        circles.push((a[2], EdgeCircle { c, r, a: [a[0], a[1]], b: [b[0], b[1]], at: [at[0], at[1]] }));
    }
    let tri_face: Option<Vec<i32>> = if is_sheet { Some(Vec::new()) } else { Some(mesh_tf.iter().map(|&v| v as i32).collect()) };
    Ok(Model {
        places: places.clone(),
        plate,
        order: if places.is_some() {
            setup.get("pattern").and_then(|p| p.get("order")).and_then(|o| o.as_str()).map(|s| s.to_string())
        } else {
            None
        },
        axis: axis_key.to_string(),
        side: if turn_about.is_some() { "b".into() } else { "a".into() },
        frame: ax,
        sheet: is_sheet,
        origin: o0,
        stock,
        stock0,
        orient: if tilted { orient.cloned() } else { None },
        q,
        box_min: bx.0,
        box_max: bx.1,
        top: bx.1[2],
        bottom: bx.0[2],
        faces,
        edges,
        mesh: Mesh { positions: pos, indices: mesh_idx, tri_face },
        tol,
        regen_faces,
        regen_edges,
        ax,
        tilted,
        o0,
        flip,
        bins: Bins { n: bin_n, x0: bx0, y0: by0, w: bw, h: bh, cells },
        ends,
        circles,
        stand_loops: None,
    })
}

impl Model {
    /// `standIn(w, h, thickness, faces)` of cam-sheets.js: a small stand-in for the solid, a sheet `w` x `h` x `thickness` with
    /// flat faces at its top, each with the loops to follow (the contour operation reads nothing else).
    pub fn stand_in(w: f64, h: f64, thickness: f64, faces: Vec<Vec<Vec<Value>>>) -> Model {
        let stock = StockBox { kind: "box".into(), min: [0.0, 0.0, -thickness], max: [w, h, 0.0], c: None, r: None };
        let fv: Vec<Value> = faces
            .iter()
            .map(|_| jv::obj(vec![("type", "plane".into()), ("n", Value::Array(vec![jv::num(0.0), jv::num(0.0), jv::num(1.0)]))]))
            .collect();
        Model {
            places: None,
            plate: None,
            order: None,
            axis: "+z".into(),
            side: "a".into(),
            frame: ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            sheet: false,
            origin: [0.0, 0.0, 0.0],
            stock: stock.clone(),
            stock0: stock.clone(),
            orient: None,
            q: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            box_min: stock.min,
            box_max: stock.max,
            top: 0.0,
            bottom: -thickness,
            faces: fv,
            edges: Vec::new(),
            mesh: Mesh { positions: Vec::new(), indices: Vec::new(), tri_face: Some(Vec::new()) },
            tol: 1e-6,
            regen_faces: Vec::new(),
            regen_edges: Vec::new(),
            ax: ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            tilted: false,
            o0: [0.0, 0.0, 0.0],
            flip: Flip::None,
            bins: Bins { n: 1, x0: 0.0, y0: 0.0, w: 1.0, h: 1.0, cells: vec![Vec::new()] },
            ends: Vec::new(),
            circles: Vec::new(),
            stand_loops: Some(faces),
        }
    }
    /// `toM(p)`: a point of the setup's frame in the work frame.
    pub fn to_m(&self, p: V3) -> V3 {
        let r = [d3(p, self.ax.0), d3(p, self.ax.1), d3(p, self.ax.2)];
        let s = [r[0] - self.o0[0], r[1] - self.o0[1], r[2] - self.o0[2]];
        self.flip.pt(if self.tilted { mul_tv(self.q, s) } else { s })
    }
    /// `toWorld(m)`: a work-frame point in world coordinates.
    pub fn to_world(&self, m1: V3) -> V3 {
        let m0 = self.flip.pt(m1);
        let m = if self.tilted { mul_mv(self.q, m0) } else { m0 };
        let q = [m[0] + self.o0[0], m[1] + self.o0[1], m[2] + self.o0[2]];
        [0, 1, 2].map(|k| self.ax.0[k] * q[0] + self.ax.1[k] * q[1] + self.ax.2[k] * q[2])
    }
    fn pos(&self, v: usize, k: usize) -> f64 {
        self.mesh.positions.get(v * 3 + k).copied().unwrap_or(f64::NAN)
    }
    fn corner(&self, t: usize, k: usize) -> usize {
        self.mesh.indices.get(t * 3 + k).copied().unwrap_or(0) as usize
    }
    fn cell_of(&self, x: f64, y: f64) -> Option<&Vec<usize>> {
        let b = &self.bins;
        let i = ((x - b.x0) / b.w).floor();
        let j = ((y - b.y0) / b.h).floor();
        if !(i >= 0.0) || !(j >= 0.0) || i >= b.n as f64 || j >= b.n as f64 {
            return None;
        }
        b.cells.get(j as usize * b.n + i as usize)
    }
    /// The barycentric test of triangle `t` at (x, y): `(z, up)` when it is hit.
    fn hit(&self, t: usize, x: f64, y: f64) -> Option<(f64, bool, f64, f64, f64)> {
        let (a, b, c) = (self.corner(t, 0), self.corner(t, 1), self.corner(t, 2));
        let (x1, y1, x2, y2, x3, y3) = (self.pos(a, 0), self.pos(a, 1), self.pos(b, 0), self.pos(b, 1), self.pos(c, 0), self.pos(c, 1));
        let den = (y2 - y3) * (x1 - x3) + (x3 - x2) * (y1 - y3);
        if den.abs() < 1e-14 {
            return None;
        }
        let l1 = ((y2 - y3) * (x - x3) + (x3 - x2) * (y - y3)) / den;
        let l2 = ((y3 - y1) * (x - x3) + (x1 - x3) * (y - y3)) / den;
        let l3 = 1.0 - l1 - l2;
        if l1 < -1e-12 || l2 < -1e-12 || l3 < -1e-12 {
            return None;
        }
        Some((l1 * self.pos(a, 2) + l2 * self.pos(b, 2) + l3 * self.pos(c, 2), den > 0.0, l1, l2, l3))
    }
    /// `hits(x, y)`: z values where the vertical line at (x, y) meets the mesh `(z, up)`.
    pub fn hits(&self, x: f64, y: f64) -> Vec<(f64, bool)> {
        let Some(cell) = self.cell_of(x, y) else { return Vec::new() };
        cell.iter().filter_map(|&t| self.hit(t, x, y).map(|h| (h.0, h.1))).collect()
    }
    /// `heightAt(x, y)`: the top of the part at (x, y) (-Infinity where there is none).
    pub fn height_at(&self, x: f64, y: f64) -> f64 {
        let Some(cell) = self.cell_of(x, y) else { return f64::NEG_INFINITY };
        let mut m = f64::NEG_INFINITY;
        for &t in cell {
            if let Some((z, ..)) = self.hit(t, x, y) {
                if z > m {
                    m = z;
                }
            }
        }
        m
    }
    /// `trianglesIn(x0, y0, x1, y1)`: the triangles whose bins touch the window (each once, in first-seen order).
    pub fn triangles_in(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<usize> {
        let b = &self.bins;
        let lo = |v: f64, o: f64, s: f64| js::max(0.0, ((v - o) / s).floor());
        let hi = |v: f64, o: f64, s: f64| js::min(b.n as f64 - 1.0, ((v - o) / s).floor());
        let (i0, i1, j0, j1) = (lo(x0, b.x0, b.w), hi(x1, b.x0, b.w), lo(y0, b.y0, b.h), hi(y1, b.y0, b.h));
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        if i0.is_nan() || i1.is_nan() || j0.is_nan() || j1.is_nan() {
            return out;
        }
        let mut j = j0;
        while j <= j1 {
            let mut i = i0;
            while i <= i1 {
                if let Some(c) = b.cells.get(j as usize * b.n + i as usize) {
                    for &t in c {
                        if seen.insert(t) {
                            out.push(t);
                        }
                    }
                }
                i += 1.0;
            }
            j += 1.0;
        }
        out
    }
    /// `topPlane(x, y)`: the highest triangle at (x, y) as `z + gx (X - x) + gy (Y - y)`: `(z, gx, gy)`.
    pub fn top_plane(&self, x: f64, y: f64) -> Option<(f64, f64, f64)> {
        let cell = self.cell_of(x, y)?;
        let mut best: Option<(f64, f64, f64)> = None;
        for &t in cell {
            let Some((z, ..)) = self.hit(t, x, y) else { continue };
            if let Some(b) = best {
                if z <= b.0 {
                    continue;
                }
            }
            let (a, b2, c) = (self.corner(t, 0), self.corner(t, 1), self.corner(t, 2));
            let (x1, y1, x2, y2, x3, y3) =
                (self.pos(a, 0), self.pos(a, 1), self.pos(b2, 0), self.pos(b2, 1), self.pos(c, 0), self.pos(c, 1));
            let d2 = (x2 - x1) * (y3 - y1) - (x3 - x1) * (y2 - y1);
            let (z1, z2, z3) = (self.pos(a, 2), self.pos(b2, 2), self.pos(c, 2));
            best = Some((z, ((z2 - z1) * (y3 - y1) - (z3 - z1) * (y2 - y1)) / d2, ((z3 - z1) * (x2 - x1) - (z2 - z1) * (x3 - x1)) / d2));
        }
        best
    }
    /// `materialBelow(x, y, z, reach)`: does a hole that ends just above z stop at (x, y)?
    pub fn material_below(&self, x: f64, y: f64, z: f64, reach: f64) -> bool {
        let mut hs: Vec<(f64, bool)> = self.hits(x + 1.37e-7, y + 0.91e-7).into_iter().filter(|h| h.0 < z).collect();
        if hs.is_empty() {
            return false;
        }
        hs.sort_by(|a, b| b.0.total_cmp(&a.0));
        !hs[0].1 || z - hs[0].0 <= reach
    }
    /// `isFloor(f)`: a plane facing +Z.
    pub fn is_floor(&self, f: &Value) -> bool {
        jv::s(f, "type") == "plane" && jv::truthy(f.get("n")) && p3(f.get("n"))[2] > 1.0 - 1e-9
    }
    /// `faceLoops(i)`: the loops of planar face i in the work XY plane, curves exact → `(z, loops)`.
    pub fn face_loops(&self, i: i64) -> Result<(f64, Vec<Vec<Value>>), String> {
        if let Some(st) = &self.stand_loops {
            return Ok((0.0, usize::try_from(i).ok().and_then(|i| st.get(i)).cloned().unwrap_or_default()));
        }
        let f = usize::try_from(i).ok().and_then(|i| self.faces.get(i));
        let Some(f) = f.filter(|f| jv::s(f, "type") == "plane" && (p3(f.get("n"))[2].abs() - 1.0).abs() <= 1e-9) else {
            return Err(t("mfg.pick.flat_square", &[]));
        };
        let z = p3(f.get("o"))[2];
        let tf = self.mesh.tri_face.as_deref().unwrap_or(&[]);
        let tris: Vec<usize> = (0..self.mesh.indices.len() / 3).filter(|&t| tf.get(t).copied() == Some(i as i32)).collect();
        let raw = boundary_loops(&self.mesh, &tris);
        let z_ends: Vec<P2> = self.ends.iter().filter(|p| (p[2] - z).abs() < self.tol).map(|p| [p[0], p[1]]).collect();
        let z_circ: Vec<EdgeCircle> = self.circles.iter().filter(|c| (c.0 - z).abs() < self.tol).map(|c| c.1).collect();
        let loops: Vec<Vec<Value>> = raw
            .iter()
            .map(|vl| {
                let pts: Vec<P2> = vl.iter().map(|&v| [self.pos(v, 0), self.pos(v, 1)]).collect();
                snap_loop(&pts, &z_ends, &z_circ, self.tol)
            })
            .filter(|l| !l.is_empty())
            .collect();
        Ok((z, o::orient_region(&loops)))
    }
    /// `cylinderInfo(i)`: a cylinder face along the tool axis → `{c, r, top, bottom, hole, full, through}` or None.
    pub fn cylinder_info(&self, i: i64) -> Option<Value> {
        let f = usize::try_from(i).ok().and_then(|i| self.faces.get(i))?;
        if jv::s(f, "type") != "cylinder" {
            return None;
        }
        let axis = f.get("axis")?;
        if (p3(axis.get("d"))[2].abs() - 1.0).abs() > 1e-9 {
            return None;
        }
        let (mut zmin, mut zmax, mut hole) = (f64::INFINITY, f64::NEG_INFINITY, 0i64);
        let mut ang = std::collections::HashSet::new();
        let c = [p3(axis.get("o"))[0], p3(axis.get("o"))[1]];
        let tf = self.mesh.tri_face.as_deref().unwrap_or(&[]);
        for t in 0..self.mesh.indices.len() / 3 {
            if tf.get(t).copied() != Some(i as i32) {
                continue;
            }
            let vs: Vec<V3> = (0..3)
                .map(|k| {
                    let v = self.corner(t, k);
                    [self.pos(v, 0), self.pos(v, 1), self.pos(v, 2)]
                })
                .collect();
            for p in &vs {
                zmin = js::min(zmin, p[2]);
                zmax = js::max(zmax, p[2]);
                let a = ((js::atan2(p[1] - c[1], p[0] - c[0]) + std::f64::consts::PI) / o::TAU) * 36.0;
                ang.insert((a.floor() as i64).rem_euclid(36));
            }
            let u = sub3(vs[1], vs[0]);
            let w = sub3(vs[2], vs[0]);
            let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            let m = [(vs[0][0] + vs[1][0] + vs[2][0]) / 3.0 - c[0], (vs[0][1] + vs[1][1] + vs[2][1]) / 3.0 - c[1]];
            hole += if n[0] * m[0] + n[1] * m[1] < 0.0 { 1 } else { -1 };
        }
        let snap_z = |z: f64| {
            let (mut best, mut bd) = (z, self.tol);
            for p in &self.ends {
                let d = (p[2] - z).abs();
                if d < bd {
                    bd = d;
                    best = p[2];
                }
            }
            best
        };
        let top = snap_z(zmax);
        let bottom = snap_z(zmin);
        let is_hole = hole > 0;
        let r = jv::n(f, "r");
        let through = if is_hole { !self.material_below(c[0], c[1], bottom - 1e-3, r) } else { false };
        Some(jv::obj(vec![
            ("c", jv::pt2(c)),
            ("r", jv::num(r)),
            ("top", jv::num(top)),
            ("bottom", jv::num(bottom)),
            ("hole", Value::Bool(is_hole)),
            ("full", Value::Bool(ang.len() >= 34)),
            ("through", Value::Bool(through)),
        ]))
    }
    /// `holes()`: every full hole along the tool axis → `[{face, c, r, d, top, bottom, through, ...}]`.
    pub fn holes(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for i in 0..self.faces.len() {
            if let Some(h) = self.cylinder_info(i as i64) {
                if jv::is_true(h.get("hole")) && jv::is_true(h.get("full")) {
                    let mut v = jv::obj(vec![("face", jv::num(i as f64))]);
                    if let Some(m) = h.as_object() {
                        for (k, x) in m {
                            jv::set(&mut v, k, x.clone());
                        }
                    }
                    jv::set(&mut v, "d", jv::num(2.0 * jv::n(&h, "r")));
                    out.push(v);
                }
            }
        }
        out
    }
    /// `edgePrims(list)`: the picked edges (indices) as prims in one plane square to the axis → `(z, prims)`.
    pub fn edge_prims(&self, list: &[usize]) -> Result<(f64, Vec<Value>), String> {
        let es: Vec<&Value> = list.iter().filter_map(|&k| self.edges.get(k)).collect();
        if es.is_empty() {
            return Err(t("mfg.pick.edges_first", &[]));
        }
        let z = p3(es[0].get("a"))[2];
        for e in &es {
            if (p3(e.get("a"))[2] - z).abs() > self.tol
                || (p3(e.get("b"))[2] - z).abs() > self.tol
                || (p3(e.get("at"))[2] - z).abs() > self.tol
            {
                return Err(t("mfg.edges.one_plane", &[]));
            }
        }
        let mut prims = Vec::new();
        for e in es {
            let (a, b, at) = (p3(e.get("a")), p3(e.get("b")), p3(e.get("at")));
            match jv::s(e, "type") {
                "line" => prims.push(o::line([a[0], a[1]], [b[0], b[1]])),
                "circle" => {
                    if js::hypot2(a[0] - b[0], a[1] - b[1]) < self.tol {
                        let c = [(a[0] + at[0]) / 2.0, (a[1] + at[1]) / 2.0];
                        prims.push(o::circle(c, js::hypot2(a[0] - at[0], a[1] - at[1]) / 2.0, true, js::atan2(a[1] - c[1], a[0] - c[0])));
                    } else {
                        let Some((c, r)) = circum([a[0], a[1]], [at[0], at[1]], [b[0], b[1]]) else {
                            return Err("Cannot read properties of null (reading 'c')".to_string());
                        };
                        prims.push(arc_through(c, r, [a[0], a[1]], [at[0], at[1]], [b[0], b[1]]));
                    }
                }
                _ => return Err(t("mfg.edges.free_form", &[])),
            }
        }
        Ok((z, prims))
    }
    /// `edgeLoop(list, open)`: the picked edges in one plane as a closed chain, or (with `open`) one open line.
    pub fn edge_loop(&self, list: &[usize], open: bool) -> Result<EdgeLoop, String> {
        let (z, prims) = self.edge_prims(list)?;
        if let Some(l) = chain_open(&prims, self.tol) {
            return Ok(EdgeLoop::Closed { z, loop_: l });
        }
        if !open {
            return Err(t("mfg.edges.not_closed", &[]));
        }
        let chain = chain_line(&prims, self.tol).ok_or_else(|| t("mfg.edges.branched", &[]))?;
        Ok(EdgeLoop::Open { z, chain })
    }
    /// `faceIndex(ref)`: world-space FaceRef -> index, -1 when gone.
    pub fn face_index(&self, r: &Value) -> i64 {
        if self.stand_loops.is_some() {
            return jv::as_num(r.get("i")).map_or(-1, |v| v as i64);
        }
        find_face(&self.regen_faces, r).map_or(-1, |i| i as i64)
    }
    /// `edgeIndex(ref)`: world-space EdgeRef -> index, -1 when gone.
    pub fn edge_index(&self, r: &Value) -> i64 {
        find_edge(&self.regen_edges, r).map_or(-1, |i| i as i64)
    }
    /// `edgePath(k)`: an edge's own shape, seen from the machine.
    pub fn edge_path(&self, k: usize) -> Option<Vec<V3>> {
        let e = self.regen_edges.get(k)?;
        edge_path(e).map(|pts| pts.into_iter().map(|p| self.to_m(p)).collect())
    }
    /// The model as the JSON the setup helpers read (`side_limits`, `pin_problem`): stock, stock0, box, origin, top, bottom.
    pub fn as_value(&self) -> Value {
        jv::obj(vec![
            ("sheet", Value::Bool(self.sheet)),
            ("axis", Value::String(self.axis.clone())),
            ("side", Value::String(self.side.clone())),
            ("origin", jv::pt3(self.origin)),
            ("stock", self.stock.to_value()),
            ("stock0", self.stock0.to_value()),
            ("box", jv::obj(vec![("min", jv::pt3(self.box_min)), ("max", jv::pt3(self.box_max))])),
            ("top", jv::num(self.top)),
            ("bottom", jv::num(self.bottom)),
            ("tol", jv::num(self.tol)),
            ("places", self.places.clone().map_or(Value::Null, Value::Array)),
            ("plate", self.plate.as_ref().map_or(Value::Null, |p| p.to_value())),
        ])
    }
    /// What `new Sim(model)` reads: the stock, the box and `heightAt`.
    pub fn sim_model(self: &Rc<Model>) -> Rc<SimModel> {
        let me = Rc::clone(self);
        Rc::new(SimModel {
            stock: SimStock {
                kind: self.stock.kind.clone(),
                min: self.stock.min,
                max: self.stock.max,
                c: self.stock.c.unwrap_or([0.0, 0.0]),
                r: self.stock.r.unwrap_or(0.0),
            },
            box_min: self.box_min,
            box_max: self.box_max,
            height_at: Box::new(move |x, y| me.height_at(x, y)),
        })
    }
}
