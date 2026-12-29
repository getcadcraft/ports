//! res-roofshape.js, the geometry of the shaped roofs (MW.367, the JavaScript 0.17.0 `app/res-roofshape.js`): a barrel (arched) roof
//! over a rectangle or, cut to its outline (FX.1113), over any outline; a roof from a drawn profile (MW.1054); a mansard (two slopes
//! a side) over a convex outline; and the fascia boards and soffits on their level eaves (MW.1708). `shaped_geometry` is the entry.
//! The plan is what the pitched roof's `roofGeometry` returns, with what is particular to each shape; the `under(p)` closure of the
//! JavaScript is the method [`ShapedPlan::under`]. Plan millimetres, angles in degrees; an error is the catalog key the JavaScript
//! returns as `{ error }`.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::Value as J;

use crate::draw::res_roofcurved as rc;
use crate::draw::res_roofshape::{clip_band, enclosing_rect, poly_area};
use crate::js;
use crate::jsv::{get, num, sval, truthy};

const D2R: f64 = std::f64::consts::PI / 180.0;
type V2 = [f64; 2];

/// The shape settings of `readShape` as a typed value.
#[derive(Clone, Debug)]
pub struct Shape {
    pub kind: String,
    pub rise: f64,
    pub springs: String,
    pub lower: f64,
    pub upper: f64,
    pub brk: f64,
    pub bars_along: f64,
    pub bars_across: f64,
    pub bar_w: f64,
    pub bar_d: f64,
    pub profile: String,
    pub flip: bool,
    pub section: Option<Vec<V2>>,
    pub width: f64,
}
impl Shape {
    /// from the object `read_shape` returns
    pub fn from_json(s: &J) -> Shape {
        let n = |k: &str| num(get(s, k));
        Shape {
            kind: sval(get(s, "kind")),
            rise: n("rise"),
            springs: sval(get(s, "springs")),
            lower: n("lower"),
            upper: n("upper"),
            brk: n("brk"),
            bars_along: n("barsAlong"),
            bars_across: n("barsAcross"),
            bar_w: n("barW"),
            bar_d: n("barD"),
            profile: sval(get(s, "profile")),
            flip: truthy(get(s, "flip")),
            section: get(s, "section").and_then(J::as_array).map(|a| a.iter().map(|q| [num(q.get(0)), num(q.get(1))]).collect()),
            width: n("width"),
        }
    }
}

/// A face of a shaped roof plan.
#[derive(Clone, Debug)]
pub struct ShFace {
    pub poly: Vec<V2>,
    pub edge: i64,
    pub seg: Option<u8>,
    pub o: V2,
    pub u: V2,
    pub n: V2,
    pub c: f64,
    pub start: f64,
    pub slope: f64,
    pub pitch: f64,
}
/// A gable (rake) wall: the outline edge and its ends.
#[derive(Clone, Debug, PartialEq)]
pub struct ShGable {
    pub edge: usize,
    pub a: V2,
    pub b: V2,
}
/// A level eave run (a fascia board position): `a`, `b` are on the roof's top at the eave; `tv` the roof's depth there.
#[derive(Clone, Debug)]
pub struct ShFascia {
    pub kind: &'static str,
    pub edge: usize,
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub n: V2,
    pub len: f64,
    pub tv: Option<f64>,
    pub no_board: bool,
    pub board: bool,
}
/// A level soffit back to the wall.
#[derive(Clone, Debug)]
pub struct ShSoffit {
    pub edge: usize,
    pub poly: Vec<V2>,
    pub z: f64,
}
/// `lengths`
#[derive(Clone, Copy, Debug, Default)]
pub struct Lengths {
    pub ridge: f64,
    pub hip: f64,
    pub valley: f64,
    pub eave: f64,
    pub rake: f64,
}
/// The frame of a barrel or profile roof: origin and the two unit axes.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: V2,
    pub u: V2,
    pub v: V2,
}
/// What `plan.barrel` / `plan.profile` hold besides the arch itself.
#[derive(Clone, Debug)]
pub struct RunPlan {
    pub run_x: bool,
    pub frame: Frame,
    pub length: f64,
    pub wall_length: f64,
    pub mid: V2,
    pub along: V2,
    pub across: V2,
    /// a glazed barrel's panes: the result of `glazedPanes` and `eaveRows`
    pub glass: Option<(rc::Panes, Option<u8>)>,
    /// the outline in the barrel's own measures (along the run, across it, from its middle), for an outline that is not a rectangle
    pub clip: Option<Vec<V2>>,
    pub cut: bool,
}
/// `plan.mansard`
#[derive(Clone, Copy, Debug)]
pub struct MansardPlan {
    pub run1: f64,
    pub brk: f64,
    pub lower: f64,
    pub upper: f64,
}
#[derive(Clone, Copy, Debug)]
struct Plane {
    s: f64,
    g: V2,
    h: f64,
}
enum Under {
    Barrel { b: rc::Barrel, o: V2, u: V2, v: V2, plate: f64 },
    Profile { b: rc::ProfileRoof, o: V2, u: V2, v: V2, plate: f64 },
    Mansard { planes: Vec<Plane>, po: Vec<V2>, p: Vec<V2>, plate: f64 },
}
/// The roof plan of a shaped roof.
pub struct ShapedPlan {
    pub kind: &'static str,
    pub eave: Vec<V2>,
    pub plate: f64,
    pub thickness: f64,
    pub faces: Vec<ShFace>,
    pub projected: f64,
    pub area: f64,
    pub top: f64,
    pub ridge: Vec<[f64; 4]>,
    pub gables: Vec<ShGable>,
    pub fascia: Vec<ShFascia>,
    pub soffit: Vec<ShSoffit>,
    pub lengths: Lengths,
    pub polys: Vec<Vec<V2>>,
    pub arc_length: f64,
    pub glazed_area: f64,
    pub barrel: Option<(rc::Barrel, RunPlan)>,
    pub profile: Option<(rc::ProfileRoof, RunPlan)>,
    pub mansard: Option<MansardPlan>,
    under: Under,
}
impl ShapedPlan {
    /// `plan.under(p)`: the underside's height over a plan point, `None` outside the roof
    pub fn under(&self, p: V2) -> Option<f64> {
        match &self.under {
            Under::Barrel { b, o, u, v, plate } => b.underside(loc(*o, *u, *v, p)).map(|z| plate + z),
            Under::Profile { b, o, u, v, plate } => b.underside(loc(*o, *u, *v, p)).map(|z| plate + z),
            Under::Mansard { planes, po, p: pp, plate } => {
                if !in_convex(p, po) {
                    return None;
                }
                let z = planes.iter().fold(f64::INFINITY, |m, q| js::min(m, q.g[0] * p[0] + q.g[1] * p[1] + q.h));
                Some(plate + if in_convex(p, pp) { js::max(0.0, z) } else { z })
            }
        }
    }
}

fn dot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn loc(o: V2, u: V2, v: V2, p: V2) -> V2 {
    [dot([p[0] - o[0], p[1] - o[1]], u), dot([p[0] - o[0], p[1] - o[1]], v)]
}
fn area_of(p: &[V2]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let (q, r) = (p[i], p[(i + 1) % p.len()]);
        a += q[0] * r[1] - q[1] * r[0];
    }
    (a / 2.0).abs()
}
fn base(thickness: f64, plate: f64, eave: Vec<V2>, under: Under) -> ShapedPlan {
    ShapedPlan {
        kind: "",
        eave,
        plate,
        thickness,
        faces: vec![],
        projected: 0.0,
        area: 0.0,
        top: 0.0,
        ridge: vec![],
        gables: vec![],
        fascia: vec![],
        soffit: vec![],
        lengths: Lengths::default(),
        polys: vec![],
        arc_length: 0.0,
        glazed_area: 0.0,
        barrel: None,
        profile: None,
        mansard: None,
        under,
    }
}
fn nz(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

/// The options of `shapedGeometry`.
#[derive(Clone, Copy, Debug)]
pub struct ShapeOpts {
    pub thickness: f64,
    pub plate: f64,
    pub overhang: f64,
    pub fascia: f64,
    pub soffit: bool,
}
impl Default for ShapeOpts {
    fn default() -> Self {
        ShapeOpts { thickness: 200.0, plate: 0.0, overhang: 0.0, fascia: 0.0, soffit: false }
    }
}
/// `shapedGeometry(outline, kinds, shape, opts)`: `kinds[i]` is the kind of outline edge i (`pitch`, …), `None` where there is none
pub fn shaped_geometry(outline: &[V2], kinds: &[Option<String>], shape: Option<&Shape>, o: &ShapeOpts) -> Result<ShapedPlan, &'static str> {
    let Some(shape) = shape else { return Err("model.err.roofshape") };
    let plan = shaped_plan(outline, kinds, shape, o.thickness, o.plate, o.overhang)?;
    Ok(boards_and_soffit(plan, outline, o.fascia, o.soffit))
}
/// `shapedPlan(outline, kinds, shape, thickness, plate, overhang)`
pub fn shaped_plan(
    outline: &[V2],
    kinds: &[Option<String>],
    shape: &Shape,
    thickness: f64,
    plate: f64,
    overhang: f64,
) -> Result<ShapedPlan, &'static str> {
    if shape.kind == "profile" {
        return profile_geometry(outline, shape, thickness, plate, overhang);
    }
    if shape.kind == "barrel" {
        barrel_geometry(outline, shape, thickness, plate, overhang)
    } else {
        mansard_geometry(outline, kinds, shape, thickness, plate, overhang)
    }
}
/// `boardsAndSoffit(plan, outline, fascia, soffit)` (MW.1708): a fascia board on every level eave run of a shaped roof and, where the
/// eave stands out past the wall (5 mm or more, as on a hip roof), a level soffit back to the wall: no higher than the underside at the
/// eave, at the board's bottom when the board reaches below it. Ends that are gables (rakes) get no soffit.
pub fn boards_and_soffit(mut plan: ShapedPlan, outline: &[V2], fascia: f64, soffit: bool) -> ShapedPlan {
    let n = outline.len();
    let mut add: Vec<ShSoffit> = Vec::new();
    for run in plan.fascia.iter_mut() {
        let tv = run.tv.unwrap_or(plan.thickness);
        run.board = fascia > 0.0 && !run.no_board;
        if !soffit || run.no_board {
            continue;
        }
        let (Some(p), Some(q)) = (outline.get(run.edge).copied(), outline.get((run.edge + 1) % n.max(1)).copied()) else { continue };
        let l = nz((q[0] - p[0]).hypot(q[1] - p[1]));
        if ((q[0] - p[0]) * (run.a[1] - p[1]) - (q[1] - p[1]) * (run.a[0] - p[0])).abs() / l < 5.0 {
            continue;
        }
        let poly = vec![p, q, [run.b[0], run.b[1]], [run.a[0], run.a[1]]];
        if area_of(&poly) < 1e4 {
            continue;
        }
        let z = js::min(run.a[2] - tv, if fascia > 0.0 { run.a[2] - fascia } else { run.a[2] - tv });
        add.push(ShSoffit { edge: run.edge, poly, z });
    }
    plan.soffit.extend(add);
    plan
}

fn is_rect(p: &[V2]) -> bool {
    rc::is_rectangle(p)
}
/// the outline's rectangle frame: origin, unit u along edge 0, v into the building, the plan size W (along u) and H
fn frame_of(p: &[V2]) -> (V2, V2, V2, [V2; 4], f64, f64) {
    let o = p[0];
    let mut u = [p[1][0] - o[0], p[1][1] - o[1]];
    let lu = u[0].hypot(u[1]);
    u = [u[0] / lu, u[1] / lu];
    let v = [-u[1], u[0]];
    let q = [loc(o, u, v, p[0]), loc(o, u, v, p[1]), loc(o, u, v, p[2]), loc(o, u, v, p[3])];
    let w0 = (q[1][0] - q[0][0]).abs();
    let w = if w0 == 0.0 || w0.is_nan() { (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]) } else { w0 };
    let h = (p[2][0] - p[1][0]).hypot(p[2][1] - p[1][1]);
    (o, u, v, q, w, h)
}
/// the eave rectangle wound anticlockwise
fn wind(mut eave: Vec<V2>) -> Vec<V2> {
    if ((eave[1][0] - eave[0][0]) * (eave[2][1] - eave[1][1]) - (eave[1][1] - eave[0][1]) * (eave[2][0] - eave[1][0])) < 0.0 {
        eave.reverse();
    }
    eave
}
/// the outline edge nearest the middle of an eave run, among those parallel to `along`
fn nearest_edge(p: &[V2], along: V2, mid2: V2) -> usize {
    let n = p.len();
    let (mut best, mut bd) = (0usize, f64::INFINITY);
    for (k, a) in p.iter().enumerate() {
        let c = p[(k + 1) % n];
        let d = ((a[0] + c[0]) / 2.0 - mid2[0]).hypot((a[1] + c[1]) / 2.0 - mid2[1]);
        if ((c[0] - a[0]) * along[1] - (c[1] - a[1]) * along[0]).abs() < 1e-6 * (c[0] - a[0]).hypot(c[1] - a[1]) && d < bd {
            bd = d;
            best = k;
        }
    }
    best
}

fn barrel_geometry(p0: &[V2], shape: &Shape, thickness: f64, plate: f64, ov0: f64) -> Result<ShapedPlan, &'static str> {
    let cut = !is_rect(p0);
    let rect4;
    let p: &[V2] = if cut {
        rect4 = enclosing_rect(p0).ok_or("res.err.barrelrect")?;
        &rect4
    } else {
        p0
    };
    let ov = if cut { 0.0 } else { ov0 };
    if p.len() < 4 {
        return Err("res.err.barrelrect");
    }
    let (o, u, v, q, w, h) = frame_of(p);
    let glz = shape.bars_along > 0.0 && shape.bars_across > 0.0;
    let long_x = w >= h;
    let run_x = if shape.springs == "short" { !long_x } else { long_x };
    let mut curves = 16.0;
    let (length, span) = if run_x { (w, h) } else { (h, w) };
    let ext = js::max(0.0, ov);
    let along_s = if run_x { "x" } else { "y" };
    let opts =
        |curves: f64| rc::BarrelOpts { rise: shape.rise, radius: f64::NAN, along: Some(along_s.to_string()), thickness, curves, eave: ext };
    let qv: Vec<V2> = q.to_vec();
    let b0 = rc::barrel_roof(&rc::RectIn::Poly(qv.clone()), &opts(curves))?;
    let mut glass: Option<rc::Panes> = None;
    if glz {
        let g = rc::glazed_panes(length, b0.arc_length, shape.bars_along, f64::NAN, shape.bars_across, f64::NAN, shape.bar_w)?;
        if g.count > 400 || (b0.eave > 0.0 && g.cols * (g.rows + 2) > 400) {
            return Err("res.err.glazedmany");
        }
        curves = g.rows as f64;
        glass = Some(g);
    }
    let b = if glz { rc::barrel_roof(&rc::RectIn::Poly(qv), &opts(curves))? } else { b0 };
    let eave_rows = if glass.is_some() && b.eave > 0.0 { Some(2u8) } else { None };
    let span_all = span + 2.0 * b.eave_run;
    let length_all = length + 2.0 * ext;
    let area = (b.arc_length + 2.0 * b.eave) * length_all;
    let (along, across) = if run_x { (u, v) } else { (v, u) };
    let mid = [o[0] + (u[0] * w + v[0] * h) / 2.0, o[1] + (u[1] * w + v[1] * h) / 2.0];
    let corner = |la: f64, ac: f64| [mid[0] + along[0] * la + across[0] * ac, mid[1] + along[1] * la + across[1] * ac];
    let eave = wind(vec![
        corner(-length_all / 2.0, -span_all / 2.0),
        corner(length_all / 2.0, -span_all / 2.0),
        corner(length_all / 2.0, span_all / 2.0),
        corner(-length_all / 2.0, span_all / 2.0),
    ]);
    let mut plan = base(thickness, plate, eave.clone(), Under::Barrel { b: b.clone(), o, u, v, plate });
    plan.kind = "barrel";
    plan.faces = vec![ShFace {
        poly: eave.clone(),
        edge: -1,
        seg: None,
        o: eave[0],
        u: along,
        n: across,
        c: 0.0,
        start: plate,
        slope: 0.0,
        pitch: js::min(1.0, span_all / (b.arc_length + 2.0 * b.eave)).acos() / D2R,
    }];
    plan.projected = span_all * length_all;
    plan.area = area;
    plan.top = plate + b.rise + thickness;
    let end_edges: [usize; 2] = if run_x { [1, 3] } else { [0, 2] };
    plan.gables = end_edges.iter().map(|&i| ShGable { edge: i, a: p[i], b: p[(i + 1) % 4] }).collect();
    let c0 = corner(-length_all / 2.0, 0.0);
    let c1 = corner(length_all / 2.0, 0.0);
    plan.ridge = vec![[c0[0], c0[1], c1[0], c1[1]]];
    plan.lengths = Lengths { ridge: length_all, hip: 0.0, valley: 0.0, eave: 2.0 * length_all, rake: 0.0 };
    plan.polys = (0..b.section.len() - 1)
        .map(|i| {
            let (q1, q2) = (b.section[i], b.section[i + 1]);
            vec![
                corner(-length_all / 2.0, q1[0]),
                corner(length_all / 2.0, q1[0]),
                corner(length_all / 2.0, q2[0]),
                corner(-length_all / 2.0, q2[0]),
            ]
        })
        .collect();
    let tv = thickness / js::max(0.2, (b.half_angle * D2R).cos());
    let z_eave = plate + b.z_edge - b.eave_drop + tv;
    for i in 0..4 {
        let (pp, qq) = (eave[i], eave[(i + 1) % 4]);
        let l = (qq[0] - pp[0]).hypot(qq[1] - pp[1]);
        let uu = [(qq[0] - pp[0]) / l, (qq[1] - pp[1]) / l];
        if (uu[0] * along[0] + uu[1] * along[1]).abs() < 0.999 {
            continue;
        }
        let mid2 = [(pp[0] + qq[0]) / 2.0, (pp[1] + qq[1]) / 2.0];
        let best = nearest_edge(p, along, mid2);
        plan.fascia.push(ShFascia {
            kind: "eave",
            edge: best,
            a: [pp[0], pp[1], z_eave],
            b: [qq[0], qq[1], z_eave],
            n: [-uu[1], uu[0]],
            len: l,
            tv: Some(tv),
            no_board: b.half_angle > 89.0,
            board: false,
        });
    }
    plan.arc_length = b.arc_length;
    plan.glazed_area = match &glass {
        Some(g) => g.area + if b.eave > 0.0 { 2.0 * b.eave * length_all } else { 0.0 },
        None => 0.0,
    };
    let run = RunPlan {
        run_x,
        frame: Frame { o, u, v },
        length: length_all,
        wall_length: length,
        mid,
        along,
        across,
        glass: glass.map(|g| (g, eave_rows)),
        clip: None,
        cut: false,
    };
    plan.barrel = Some((b, run));
    if cut {
        cut_to_outline(&mut plan, p0, along, across, mid, plate);
    }
    Ok(plan)
}

/// `cutToOutline(plan, P, ctx)` (FX.1113): a barrel over an outline that is not a rectangle. The arch is the one over the enclosing
/// rectangle; what the roof is over is the outline: the plan the others read (faces, strips, crown line, eaves, end walls) and the
/// areas are the outline's, cut strip by strip (each facet of the arch is flat, so a strip's area is its plan area over the cosine of
/// its slope). `clip` is the outline in the barrel's own measures for the writer.
fn cut_to_outline(plan: &mut ShapedPlan, p: &[V2], along: V2, across: V2, mid: V2, plate: f64) {
    let _ = across;
    let rot = [-along[1], along[0]];
    let locp = |q: V2| [(q[0] - mid[0]) * along[0] + (q[1] - mid[1]) * along[1], (q[0] - mid[0]) * rot[0] + (q[1] - mid[1]) * rot[1]];
    let back = |la: f64, ac: f64| [mid[0] + along[0] * la + rot[0] * ac, mid[1] + along[1] * la + rot[1] * ac];
    let acr = |q: V2| (q[0] - mid[0]) * rot[0] + (q[1] - mid[1]) * rot[1];
    let Some((b, run)) = plan.barrel.as_mut() else { return };
    let sec = b.section.clone();
    let mut area = 0.0;
    plan.polys = Vec::new();
    for i in 0..sec.len() - 1 {
        let x0 = js::min(sec[i][0], sec[i + 1][0]);
        let x1 = js::max(sec[i][0], sec[i + 1][0]);
        let strip = clip_band(p, &acr, x0 - if i == 0 { 1e9 } else { 0.0 }, x1 + if i == sec.len() - 2 { 1e9 } else { 0.0 });
        let (dx, dz) = (sec[i + 1][0] - sec[i][0], sec[i + 1][1] - sec[i][1]);
        let cos = dx.abs() / nz(dx.hypot(dz));
        let a = poly_area(&strip);
        if a > 1.0 {
            plan.polys.push(strip);
            area += a / js::max(0.05, cos);
        }
    }
    plan.projected = poly_area(p);
    plan.area = area;
    plan.glazed_area = if run.glass.is_some() { area } else { 0.0 };
    plan.eave = p.to_vec();
    if let Some(f) = plan.faces.first_mut() {
        f.poly = p.to_vec();
    }
    run.clip = Some(p.iter().map(|q| locp(*q)).collect());
    run.cut = true;
    let (mut gables, mut fascia) = (Vec::new(), Vec::new());
    let n = p.len();
    for (i, a) in p.iter().enumerate() {
        let c = p[(i + 1) % n];
        let l = nz((c[0] - a[0]).hypot(c[1] - a[1]));
        let uu = [(c[0] - a[0]) / l, (c[1] - a[1]) / l];
        if (uu[0] * along[0] + uu[1] * along[1]).abs() >= 0.999 {
            let z = plate + b.z_edge + plan.thickness;
            fascia.push(ShFascia {
                kind: "eave",
                edge: i,
                a: [a[0], a[1], z],
                b: [c[0], c[1], z],
                n: [-uu[1], uu[0]],
                len: l,
                tv: Some(plan.thickness),
                no_board: false,
                board: false,
            });
        } else {
            gables.push(ShGable { edge: i, a: *a, b: c });
        }
    }
    plan.gables = gables;
    let mut hit: Vec<f64> = Vec::new();
    for i in 0..n {
        let (a, c) = (locp(p[i]), locp(p[(i + 1) % n]));
        if (a[1] > 0.0) != (c[1] > 0.0) {
            hit.push(a[0] + (c[0] - a[0]) * (0.0 - a[1]) / (c[1] - a[1]));
        }
    }
    hit.sort_by(|x, y| js::num_cmp(*x, *y));
    plan.ridge = Vec::new();
    let mut ridge = 0.0;
    let mut i = 0;
    while i + 1 < hit.len() {
        let (pp, qq) = (back(hit[i], 0.0), back(hit[i + 1], 0.0));
        plan.ridge.push([pp[0], pp[1], qq[0], qq[1]]);
        ridge += hit[i + 1] - hit[i];
        i += 2;
    }
    plan.lengths = Lengths { ridge, hip: 0.0, valley: 0.0, eave: fascia.iter().fold(0.0, |s, f: &ShFascia| s + f.len), rake: 0.0 };
    plan.fascia = fascia;
}

fn profile_geometry(p: &[V2], shape: &Shape, thickness: f64, plate: f64, ov: f64) -> Result<ShapedPlan, &'static str> {
    if !is_rect(p) {
        return Err("res.err.profilerect");
    }
    let Some(section) = &shape.section else { return Err("res.err.profilegone") };
    let (o, u, v, q, w, h) = frame_of(p);
    let long_x = w >= h;
    let run_x = if shape.springs == "short" { !long_x } else { long_x };
    let length = if run_x { w } else { h };
    let ext = js::max(0.0, ov);
    let b = rc::profile_roof(
        &rc::RectIn::Poly(q.to_vec()),
        &rc::ProfileOpts {
            section: section.clone(),
            along: Some(if run_x { "x" } else { "y" }.to_string()),
            thickness,
            eave: ext,
            flip: shape.flip,
        },
    )?;
    let (e0, e1) = (b.eaves[0], b.eaves[1]);
    let span_all = b.span + e0.run + e1.run;
    let length_all = length + 2.0 * ext;
    let area = (b.arc_length + e0.len + e1.len) * length_all;
    let (along, across) = if run_x { (u, v) } else { (v, u) };
    let mid = [o[0] + (u[0] * w + v[0] * h) / 2.0, o[1] + (u[1] * w + v[1] * h) / 2.0];
    let corner = |la: f64, ac: f64| [mid[0] + along[0] * la + across[0] * ac, mid[1] + along[1] * la + across[1] * ac];
    let eave = wind(vec![
        corner(-length_all / 2.0, -b.span / 2.0 - e0.run),
        corner(length_all / 2.0, -b.span / 2.0 - e0.run),
        corner(length_all / 2.0, b.span / 2.0 + e1.run),
        corner(-length_all / 2.0, b.span / 2.0 + e1.run),
    ]);
    let mut plan = base(thickness, plate, eave.clone(), Under::Profile { b: b.clone(), o, u, v, plate });
    plan.kind = "profile";
    plan.faces = vec![ShFace {
        poly: eave.clone(),
        edge: -1,
        seg: None,
        o: eave[0],
        u: along,
        n: across,
        c: 0.0,
        start: plate,
        slope: 0.0,
        pitch: js::min(1.0, span_all / (b.arc_length + e0.len + e1.len)).acos() / D2R,
    }];
    plan.projected = span_all * length_all;
    plan.area = area;
    plan.top = plate + b.rise + thickness;
    let end_edges: [usize; 2] = if run_x { [1, 3] } else { [0, 2] };
    plan.gables = end_edges.iter().map(|&i| ShGable { edge: i, a: p[i], b: p[(i + 1) % 4] }).collect();
    let mut hi = b.section[0];
    for q in &b.section {
        if q[1] > hi[1] {
            hi = *q;
        }
    }
    let (c0, c1) = (corner(-length_all / 2.0, hi[0]), corner(length_all / 2.0, hi[0]));
    plan.ridge = vec![[c0[0], c0[1], c1[0], c1[1]]];
    plan.lengths = Lengths { ridge: length_all, hip: 0.0, valley: 0.0, eave: 2.0 * length_all, rake: 0.0 };
    plan.polys = (0..b.section.len() - 1)
        .map(|i| {
            let (q1, q2) = (b.section[i], b.section[i + 1]);
            vec![
                corner(-length_all / 2.0, q1[0]),
                corner(length_all / 2.0, q1[0]),
                corner(length_all / 2.0, q2[0]),
                corner(-length_all / 2.0, q2[0]),
            ]
        })
        .collect();
    for i in 0..4 {
        let (pp, qq) = (eave[i], eave[(i + 1) % 4]);
        let l = (qq[0] - pp[0]).hypot(qq[1] - pp[1]);
        let uu = [(qq[0] - pp[0]) / l, (qq[1] - pp[1]) / l];
        if (uu[0] * along[0] + uu[1] * along[1]).abs() < 0.999 {
            continue;
        }
        let mid2 = [(pp[0] + qq[0]) / 2.0, (pp[1] + qq[1]) / 2.0];
        let side = if dot([mid2[0] - mid[0], mid2[1] - mid[1]], across) < 0.0 { e0 } else { e1 };
        let best = nearest_edge(p, along, mid2);
        let z_e = plate + side.z + thickness;
        plan.fascia.push(ShFascia {
            kind: "eave",
            edge: best,
            a: [pp[0], pp[1], z_e],
            b: [qq[0], qq[1], z_e],
            n: [-uu[1], uu[0]],
            len: l,
            tv: Some(thickness),
            no_board: false,
            board: false,
        });
    }
    plan.arc_length = b.arc_length;
    plan.glazed_area = 0.0;
    let run = RunPlan {
        run_x,
        frame: Frame { o, u, v },
        length: length_all,
        wall_length: length,
        mid,
        along,
        across,
        glass: None,
        clip: None,
        cut: false,
    };
    plan.profile = Some((b, run));
    Ok(plan)
}

/// `clipHalf(poly, nx, ny, c)`: the part of a polygon with `nx·x + ny·y <= c`
fn clip_half(poly: &[V2], nx: f64, ny: f64, c: f64) -> Vec<V2> {
    let f = |p: V2| nx * p[0] + ny * p[1] - c;
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (fa, fb) = (f(a), f(b));
        if fa <= 1e-9 {
            out.push(a);
        }
        if (fa < -1e-9 && fb > 1e-9) || (fa > 1e-9 && fb < -1e-9) {
            let t = fa / (fa - fb);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}
/// `inConvex(p, P)`: inside (or on) a convex anticlockwise outline
pub fn in_convex(p: V2, poly: &[V2]) -> bool {
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) < -1e-6 {
            return false;
        }
    }
    true
}
fn is_convex(poly: &[V2]) -> bool {
    let mut sign = 0.0;
    let n = poly.len();
    for i in 0..n {
        let (a, b, c) = (poly[i], poly[(i + 1) % n], poly[(i + 2) % n]);
        let z = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if z.abs() < 1e-6 {
            continue;
        }
        let s = if z > 0.0 { 1.0 } else { -1.0 };
        if sign == 0.0 {
            sign = s;
        } else if s != sign {
            return false;
        }
    }
    true
}
struct Edge {
    a: V2,
    b: V2,
    l: f64,
    u: V2,
    n: V2,
}
fn is_pitch(kinds: &[Option<String>], i: usize) -> bool {
    kinds.get(i).and_then(|k| k.as_deref()) == Some("pitch")
}
fn mansard_geometry(
    p: &[V2],
    kinds: &[Option<String>],
    shape: &Shape,
    thickness: f64,
    plate: f64,
    ov: f64,
) -> Result<ShapedPlan, &'static str> {
    let (lower, upper, brk) = (shape.lower, shape.upper, shape.brk);
    if !(lower > 1.0 && lower < 89.5) || !(upper > 1.0 && upper < 89.5) {
        return Err("model.err.pitch");
    }
    if !(upper < lower) {
        return Err("res.err.mansardpitch");
    }
    if !(brk > 0.0) {
        return Err("res.err.mansardbreak");
    }
    if !is_convex(p) {
        return Err("res.err.mansardconvex");
    }
    let n = p.len();
    let (tl, tu) = ((lower * D2R).tan(), (upper * D2R).tan());
    let run1 = brk / tl;
    let e: Vec<Edge> = (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let uu = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            Edge { a, b, l, u: uu, n: [-uu[1], uu[0]] }
        })
        .collect();
    let pitched: Vec<usize> = (0..n).filter(|&i| is_pitch(kinds, i)).collect();
    if pitched.is_empty() {
        return Err("res.err.nopitch");
    }
    let mut inner = 0.0;
    let xs = || p.iter().map(|q| q[0]);
    let ys = || p.iter().map(|q| q[1]);
    let x0 = xs().fold(f64::INFINITY, js::min);
    let x1 = xs().fold(f64::NEG_INFINITY, js::max);
    let y0 = ys().fold(f64::INFINITY, js::min);
    let y1 = ys().fold(f64::NEG_INFINITY, js::max);
    let g = 40usize;
    for i in 0..=g {
        for j in 0..=g {
            let pt = [x0 + (x1 - x0) * i as f64 / g as f64, y0 + (y1 - y0) * j as f64 / g as f64];
            if !in_convex(pt, p) {
                continue;
            }
            let d = pitched.iter().fold(f64::INFINITY, |m, &k| js::min(m, dot([pt[0] - e[k].a[0], pt[1] - e[k].a[1]], e[k].n)));
            if d > inner {
                inner = d;
            }
        }
    }
    if !(run1 < inner * 0.999) {
        return Err("res.err.mansardbreak");
    }
    struct Pl {
        edge: usize,
        seg: u8,
        pl: Plane,
        pitch: f64,
    }
    let mut planes: Vec<Pl> = Vec::new();
    for &i in &pitched {
        let ed = &e[i];
        let off = dot(ed.n, ed.a);
        planes.push(Pl { edge: i, seg: 0, pitch: lower, pl: Plane { s: tl, g: [tl * ed.n[0], tl * ed.n[1]], h: -tl * off } });
        planes.push(Pl {
            edge: i,
            seg: 1,
            pitch: upper,
            pl: Plane { s: tu, g: [tu * ed.n[0], tu * ed.n[1]], h: brk - run1 * tu - tu * off },
        });
    }
    let mut po: Vec<V2> = p.to_vec();
    if ov > 0.0 {
        let bx = [x0 - ov - 1.0, y0 - ov - 1.0, x1 + ov + 1.0, y1 + ov + 1.0];
        po = vec![[bx[0], bx[1]], [bx[2], bx[1]], [bx[2], bx[3]], [bx[0], bx[3]]];
        for (i, ed) in e.iter().enumerate() {
            let off = if is_pitch(kinds, i) { ov } else { 0.0 };
            po = clip_half(&po, -ed.n[0], -ed.n[1], -dot(ed.n, ed.a) + off);
        }
    }
    let mut faces: Vec<ShFace> = Vec::new();
    for (ai, a) in planes.iter().enumerate() {
        let mut poly = po.clone();
        for (bi, b) in planes.iter().enumerate() {
            if bi == ai {
                continue;
            }
            poly = clip_half(&poly, a.pl.g[0] - b.pl.g[0], a.pl.g[1] - b.pl.g[1], b.pl.h - a.pl.h);
            if poly.len() < 3 {
                break;
            }
        }
        if poly.len() < 3 || area_of(&poly) < 1.0 {
            continue;
        }
        let ed = &e[a.edge];
        faces.push(ShFace {
            poly,
            edge: a.edge as i64,
            seg: Some(a.seg),
            o: ed.a,
            u: ed.u,
            n: ed.n,
            c: 0.0,
            start: plate + if a.seg == 0 { 0.0 } else { brk - run1 * tu },
            slope: a.pl.s,
            pitch: a.pitch,
        });
    }
    if faces.is_empty() {
        return Err("model.err.roofshape");
    }
    let pls: Vec<Plane> = planes.iter().map(|q| q.pl).collect();
    let mut plan = base(thickness, plate, po.clone(), Under::Mansard { planes: pls, po: po.clone(), p: p.to_vec(), plate });
    plan.kind = "mansard";
    plan.mansard = Some(MansardPlan { run1, brk, lower, upper });
    plan.projected = area_of(&po);
    plan.area = faces.iter().fold(0.0, |s, f| s + area_of(&f.poly) / (f.pitch * D2R).cos());
    let mut top = 0.0;
    for i in 0..=g {
        for j in 0..=g {
            let pt = [x0 + (x1 - x0) * i as f64 / g as f64, y0 + (y1 - y0) * j as f64 / g as f64];
            if let Some(z) = plan.under(pt) {
                if z - plate > top {
                    top = z - plate;
                }
            }
        }
    }
    plan.top = plate + top + thickness;
    plan.gables = (0..n).filter(|&i| !is_pitch(kinds, i)).map(|i| ShGable { edge: i, a: e[i].a, b: e[i].b }).collect();
    // ridge / break lines are where two faces of the same slope set meet
    let mut seen: Vec<(String, (u32, [f64; 4]))> = Vec::new();
    for f in &faces {
        for i in 0..f.poly.len() {
            let (a, b) = (f.poly[i], f.poly[(i + 1) % f.poly.len()]);
            let mut ks = vec![
                format!("{},{}", js::num_str(js::round(a[0])), js::num_str(js::round(a[1]))),
                format!("{},{}", js::num_str(js::round(b[0])), js::num_str(js::round(b[1]))),
            ];
            ks.sort_by(|x, y| js::locale_cmp_plain(x, y));
            let k = ks.join("|");
            let line = [a[0], a[1], b[0], b[1]];
            match seen.iter_mut().find(|(kk, _)| *kk == k) {
                Some(s) => s.1 = (s.1.0 + 1, line),
                None => seen.push((k, (1, line))),
            }
        }
    }
    plan.ridge = seen.iter().filter(|(_, (c, _))| *c == 2).map(|(_, (_, l))| *l).collect();
    let cl = (lower * D2R).cos();
    for f in &faces {
        if f.seg != Some(0) {
            continue;
        }
        let ed = &e[f.edge as usize];
        let want = dot(ed.n, ed.a) - if is_pitch(kinds, f.edge as usize) { ov } else { 0.0 };
        for i in 0..f.poly.len() {
            let (pp, qq) = (f.poly[i], f.poly[(i + 1) % f.poly.len()]);
            if (dot(ed.n, pp) - want).abs() > 1.0 || (dot(ed.n, qq) - want).abs() > 1.0 {
                continue;
            }
            let l = (qq[0] - pp[0]).hypot(qq[1] - pp[1]);
            if l < 1.0 {
                continue;
            }
            let zf = |r: V2| plate + tl * (dot(ed.n, r) - dot(ed.n, ed.a)) + thickness / cl;
            let fwd = (qq[0] - pp[0]) * ed.u[0] + (qq[1] - pp[1]) * ed.u[1] >= 0.0;
            let (a, b) = if fwd { (pp, qq) } else { (qq, pp) };
            plan.fascia.push(ShFascia {
                kind: "eave",
                edge: f.edge as usize,
                a: [a[0], a[1], zf(a)],
                b: [b[0], b[1], zf(b)],
                n: ed.n,
                len: l,
                tv: Some(thickness / cl),
                no_board: false,
                board: false,
            });
        }
    }
    plan.faces = faces;
    plan.lengths = Lengths { ridge: 0.0, hip: 0.0, valley: 0.0, eave: pitched.iter().fold(0.0, |s, &i| s + e[i].l), rake: 0.0 };
    Ok(plan)
}
