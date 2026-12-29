//! floor-shape.js (BimCraft 0.17.0, MW.1655): the slab itself shaped by points: a floor or flat roof drawn by outline takes height points, corner
//! heights and fold lines, each a height from the slab's top (up or down). The underside follows the top (the thickness stays) or stays flat (the
//! thickness varies, never under `least`). Millimetres. Also `carryHeights` of floor-falls-model.js (heights you set after the outline changed),
//! which the shaped slab and the finish share.
//!
//! `overlayFinish` (the finish mesh laid on the shaped top) is a drawing step of the plan view and is not part of this port.

use cc_io_ifc::jsmath::hypot2;
use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::R;
use crate::arch_floor_falls::on_floor;
use crate::draw::writer::{W, round6, row};
use crate::floor_falls_heights::{HEIGHTS_EDGE, HLine, HPoint, HeightsClean, Slope, check_heights, heights_at, slab_build, surface_z};
use crate::floor_falls_model::{RigidMap, rigid_map};
use crate::js::{max, min, round};
use crate::poly_clip::{area_of, intersect_convex, triangles};
use crate::wapi::P;

type Pt = [f64; 2];

pub const SHAPE_PSET: &str = "CadCraft_SlabShape";
pub const SHAPE_RANGE: (f64, f64) = (-2000.0, 2000.0);
pub const LEAST_MIN: f64 = 5.0;
const DEFAULT_LEAST: f64 = 50.0;

/// A shape: `{ under, least, points, corners, lines }` (and the rings it was made for, when read from a file)
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// 'follow' | 'flat'
    pub under: String,
    pub least: f64,
    pub points: Vec<HPoint>,
    pub corners: Vec<Option<f64>>,
    pub lines: Vec<HLine>,
    pub rings: Vec<Vec<Pt>>,
}
impl Default for Shape {
    fn default() -> Self {
        Shape {
            under: "follow".into(),
            least: DEFAULT_LEAST,
            points: Vec::new(),
            corners: Vec::new(),
            lines: Vec::new(),
            rings: Vec::new(),
        }
    }
}
/// The part of a floor these functions look at
#[derive(Clone, Debug, Default)]
pub struct ShapeFloor {
    pub points: Vec<Pt>,
    pub openings: Vec<Vec<Pt>>,
    /// a raised or sunk area (`f.fa`)
    pub fa: bool,
    /// `f.frame.construction`
    pub construction: Option<String>,
    pub thickness: f64,
    pub offset: f64,
    pub shape: Option<Shape>,
}
/// `{ err: { key, what, n, have? } }`
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeErr {
    pub key: String,
    pub what: String,
    pub n: usize,
    pub have: Option<f64>,
}
fn err(key: &str, what: &str, n: usize) -> ShapeErr {
    ShapeErr { key: key.into(), what: what.into(), n, have: None }
}
/// `cannotShape(floor)`: None, or the lang key of why not (a raised or sunk area and a beam and block floor keep a flat slab)
pub fn cannot_shape(f: &ShapeFloor) -> Option<&'static str> {
    if f.fa {
        return Some("shape.err.area");
    }
    if f.construction.as_deref() == Some("beamblock") {
        return Some("shape.err.beamblock");
    }
    None
}
fn holes_of(f: &ShapeFloor) -> Vec<Vec<Pt>> {
    f.openings.clone()
}
/// `checkShape(shape, floor)` → the clean shape, or the error
pub fn check_shape(s: &Shape, f: &ShapeFloor) -> Result<Shape, ShapeErr> {
    if let Some(no) = cannot_shape(f) {
        return Err(err(no, "edge", 0));
    }
    if s.under == "flat" && f.construction.as_deref() == Some("framed") {
        return Err(err("shape.err.joists", "edge", 0));
    }
    if s.under == "flat" && !(s.least >= LEAST_MIN && s.least <= 2000.0) {
        return Err(err("shape.err.least", "edge", 0));
    }
    let doc = json!({
        "mode": "heights", "edge": 0,
        "points": s.points.iter().map(|q| json!({"p": q.p, "h": q.h})).collect::<Vec<_>>(),
        "corners": s.corners.iter().map(|c| c.map_or(J::Null, crate::jsv::jnum)).collect::<Vec<_>>(),
        "lines": s.lines.iter().map(|l| json!({"a": l.a, "b": l.b})).collect::<Vec<_>>(),
    });
    let r = check_heights(&doc, Some(&f.points), &holes_of(f), Some(SHAPE_RANGE)).map_err(|e| {
        let key = if e.key == "model.err.heights.below" { "shape.err.range" } else { e.key };
        err(key, e.what, e.n)
    })?;
    let clean = Shape {
        under: if s.under == "flat" { "flat".into() } else { "follow".into() },
        least: s.least,
        points: r.points,
        corners: r.corners,
        lines: r.lines,
        rings: Vec::new(),
    };
    if clean.under == "flat" {
        // the thinnest place is at a mesh point: a height point, a corner, or where a line meets the outline
        let mut worst: Option<(f64, &str, usize)> = None;
        for (i, q) in clean.points.iter().enumerate() {
            if worst.is_none_or(|w| q.h < w.0) {
                worst = Some((q.h, "point", i + 1));
            }
        }
        for (i, h) in clean.corners.iter().enumerate() {
            if let Some(h) = h
                && worst.is_none_or(|w| *h < w.0)
            {
                worst = Some((*h, "corner", i + 1));
            }
        }
        if let Some((h, what, n)) = worst
            && f.thickness + h < clean.least - 1e-9
        {
            return Err(ShapeErr { key: "shape.err.thin".into(), what: what.into(), n, have: Some(f.thickness + h) });
        }
    }
    Ok(clean)
}
fn falls_of(s: &Shape) -> HeightsClean {
    HeightsClean {
        fall: 0.0,
        least: 0.0,
        limit: 0.0,
        grid: 0.0,
        edge: 0.0,
        points: s.points.clone(),
        corners: s.corners.clone(),
        lines: s.lines.clone(),
        slope: None,
    }
}
fn tri_pts(b: &crate::floor_falls_heights::HeightsBuild, t: [usize; 3]) -> Vec<Pt> {
    t.iter().map(|i| [b.p[*i][0] + b.ox, b.p[*i][1] + b.oy]).collect()
}
/// The height of the plane through a triangle of the build at p
fn plane_z(b: &crate::floor_falls_heights::HeightsBuild, t: [usize; 3], p: Pt) -> f64 {
    let q = tri_pts(b, t);
    let (a, c, d) = (q[0], q[1], q[2]);
    let area = (c[0] - a[0]) * (d[1] - a[1]) - (c[1] - a[1]) * (d[0] - a[0]);
    let wc = ((p[0] - a[0]) * (d[1] - a[1]) - (p[1] - a[1]) * (d[0] - a[0])) / area;
    let wd = ((c[0] - a[0]) * (p[1] - a[1]) - (c[1] - a[1]) * (p[0] - a[0])) / area;
    b.z[t[0]] * (1.0 - wc - wd) + b.z[t[1]] * wc + b.z[t[2]] * wd
}
/// The integral of the top's height over a polygon that lies inside triangle t
fn under(b: &crate::floor_falls_heights::HeightsBuild, t: [usize; 3], poly: &[Pt]) -> f64 {
    let mut v = 0.0;
    let mut i = 1;
    while i + 1 < poly.len() {
        let q = [poly[0], poly[i], poly[i + 1]];
        v += area_of(&q) * (plane_z(b, t, q[0]) + plane_z(b, t, q[1]) + plane_z(b, t, q[2])) / 3.0;
        i += 1;
    }
    v
}
/// What `solidOf` answers: the closed solid (z from the level) and its volumes.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub points: Vec<[f64; 3]>,
    pub tris: Vec<[usize; 3]>,
    pub volume: f64,
    pub gross_volume: f64,
    pub z_min: f64,
    pub z_max: f64,
    pub thinnest: f64,
    pub thickest: f64,
}
/// `solidOf(floor)`: None when the outline has fewer than three corners (the JavaScript has no answer) or no shape is set
pub fn solid_of(f: &ShapeFloor) -> Option<Solid> {
    let shape = f.shape.as_ref()?;
    let b = slab_build(&f.points, &[], &falls_of(shape))?;
    let (t, flat) = (f.thickness, shape.under == "flat");
    let top = f.offset;
    let bottom_z = |z: f64| if flat { top - t } else { top + z - t };
    let n = b.p.len();
    let mut points: Vec<[f64; 3]> = b.p.iter().enumerate().map(|(i, p)| [p[0] + b.ox, p[1] + b.oy, top + b.z[i]]).collect();
    points.extend(b.p.iter().enumerate().map(|(i, p)| [p[0] + b.ox, p[1] + b.oy, bottom_z(b.z[i])]));
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for &[a, c, d] in &b.m.tris {
        tris.push([a, c, d]);
        tris.push([n + a, n + d, n + c]);
    }
    for (a, c) in b.m.rim() {
        tris.push([n + a, n + c, c]);
        tris.push([n + a, c, a]);
    }
    let (mut area, mut sum) = (0.0, 0.0);
    for t_ in &b.m.tris {
        let a = area_of(&tri_pts(&b, *t_));
        area += a;
        sum += a * (b.z[t_[0]] + b.z[t_[1]] + b.z[t_[2]]) / 3.0;
    }
    let gross = area * t + if flat { sum } else { 0.0 };
    let mut volume = gross;
    for h in &f.openings {
        for hp in triangles(h) {
            for t_ in &b.m.tris {
                let poly = intersect_convex(&tri_pts(&b, *t_), &hp);
                if !poly.is_empty() {
                    volume -= area_of(&poly) * t + if flat { under(&b, *t_, &poly) } else { 0.0 };
                }
            }
        }
    }
    let mut used: Vec<usize> = b.m.tris.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    let lo = used.iter().fold(f64::INFINITY, |m, i| min(m, b.z[*i]));
    let hi = used.iter().fold(f64::NEG_INFINITY, |m, i| max(m, b.z[*i]));
    Some(Solid {
        points,
        tris,
        volume,
        gross_volume: gross,
        z_min: top + lo,
        z_max: top + hi,
        thinnest: if flat { t + lo } else { t },
        thickest: if flat { t + hi } else { t },
    })
}
/// `heightOf(floor, p)`: the top's height from the nominal top at p (0 off the floor)
pub fn height_of(f: &ShapeFloor, p: Pt) -> f64 {
    let Some(shape) = &f.shape else { return 0.0 };
    slab_build(&f.points, &[], &falls_of(shape)).and_then(|b| surface_z(&b, p)).unwrap_or(0.0)
}
/// `carryShape(shape, oldRings, floor)`: after a move, turn or new outline: what still lies on the floor stays
pub fn carry_shape(shape: &Shape, old_rings: &[Vec<Pt>], f: &ShapeFloor) -> Shape {
    if old_rings.is_empty() {
        return shape.clone();
    }
    let mut now: Vec<Vec<Pt>> = vec![f.points.clone()];
    now.extend(f.openings.iter().cloned());
    let same = now.len() == old_rings.len()
        && now
            .iter()
            .zip(old_rings)
            .all(|(r, o)| r.len() == o.len() && r.iter().zip(o).all(|(p, q)| hypot2(p[0] - q[0], p[1] - q[1]) < 0.5));
    if same {
        return shape.clone();
    }
    let map = rigid_map(old_rings, &now).or_else(|| rigid_map(&old_rings[..1], &now[..1]));
    let falls = Falls {
        edge: Some(0.0),
        least: Some(0.0),
        points: shape.points.clone(),
        corners: shape.corners.clone(),
        lines: shape.lines.clone(),
        slope: None,
    };
    let r = carry_heights(&falls, old_rings, &f.points, &f.openings, map.as_ref(), Some(SHAPE_RANGE));
    Shape { points: r.points, corners: r.corners, lines: r.lines, ..shape.clone() }
}

/// The heights you set (floor-falls.js, mode 'heights'): what `carryHeights` takes and gives
#[derive(Clone, Debug, Default)]
pub struct Falls {
    pub edge: Option<f64>,
    pub least: Option<f64>,
    pub points: Vec<HPoint>,
    pub corners: Vec<Option<f64>>,
    pub lines: Vec<HLine>,
    pub slope: Option<Slope>,
}
fn falls_json(f: &Falls, edge: f64) -> J {
    json!({
        "mode": "heights", "edge": edge,
        "points": f.points.iter().map(|q| json!({"p": q.p, "h": q.h})).collect::<Vec<_>>(),
        "corners": f.corners.iter().map(|c| c.map_or(J::Null, crate::jsv::jnum)).collect::<Vec<_>>(),
        "lines": f.lines.iter().map(|l| json!({"a": l.a, "b": l.b})).collect::<Vec<_>>(),
        "slope": f.slope.as_ref().map(|s| json!({"edge": s.edge, "fall": s.fall})),
    })
}
/// `carryHeights(falls, oldRings, floor, T, range)` (floor-falls-model.js): heights you set after the floor's outline changed: points move with a
/// rigid move and go when they are off the floor; each new corner keeps the height of the old corner at the same place, or takes the old surface
/// there; lines follow their ends.
pub fn carry_heights(
    falls: &Falls,
    old_rings: &[Vec<Pt>],
    outline: &[Pt],
    openings: &[Vec<Pt>],
    t: Option<&RigidMap>,
    range: Option<(f64, f64)>,
) -> Falls {
    let tf = |p: Pt| t.map_or(p, |m| m.apply(p));
    let holes: Vec<Vec<Pt>> = openings.to_vec();
    let old_out: Option<&Vec<Pt>> = old_rings.first();
    let old_holes: Vec<Vec<Pt>> = old_rings.iter().skip(1).cloned().collect();
    let edge = falls.edge.unwrap_or(HEIGHTS_EDGE);
    let base = Falls { edge: Some(edge), ..falls.clone() };
    // references: 'p<i>' / 'c<i>' → their new names
    let mut point_map: Vec<(String, String)> = Vec::new();
    let mut points: Vec<HPoint> = Vec::new();
    for (i, q) in base.points.iter().enumerate() {
        let p = tf(q.p);
        if on_floor(p, outline, &holes) {
            point_map.push((format!("p{i}"), format!("p{}", points.len())));
            points.push(HPoint { p, h: q.h });
        }
    }
    let mut corner_map: Vec<(String, String)> = Vec::new();
    let mut corners: Vec<Option<f64>> = Vec::new();
    let near = |a: Pt, b: Pt| hypot2(a[0] - b[0], a[1] - b[1]) < 1.0;
    let base_falls = HeightsClean {
        fall: 0.0,
        least: 0.0,
        limit: 0.0,
        grid: 0.0,
        edge,
        points: base.points.clone(),
        corners: base.corners.clone(),
        lines: base.lines.clone(),
        slope: base.slope.clone(),
    };
    for (j, c) in outline.iter().enumerate() {
        let found = old_out.and_then(|o| o.iter().position(|q| near(tf(*q), *c)));
        if let Some(i) = found {
            corners.push(base.corners.get(i).copied().flatten());
            corner_map.push((format!("c{i}"), format!("c{j}")));
            continue;
        }
        let mut h: Option<f64> = None;
        if let Some(o) = old_out
            && o.len() >= 3
        {
            h = heights_at(&base_falls, *c, o, &old_holes);
        }
        let floor_lo = range.map_or(falls.least.unwrap_or(20.0), |r| r.0);
        corners.push(h.filter(|v| v.is_finite()).map(|v| max(floor_lo, round(v * 1000.0) / 1000.0)));
    }
    let find = |m: &[(String, String)], r: &str| m.iter().find(|x| x.0 == r).map(|x| x.1.clone());
    let reference = |r: &str| find(&point_map, r).or_else(|| find(&corner_map, r));
    let lines: Vec<HLine> = base.lines.iter().filter_map(|l| Some(HLine { a: reference(&l.a)?, b: reference(&l.b)? })).collect();
    let mut next = Falls { edge: Some(edge), least: base.least, points, corners, lines, slope: base.slope.clone() };
    // what no longer holds on the new floor goes: a point that now sits on a corner, a line that crosses another
    for _ in 0..200 {
        let Err(e) = check_heights(&falls_json(&next, edge), Some(outline), &holes, range) else { break };
        if e.what == "line" {
            let k = e.n.wrapping_sub(1);
            next.lines = next.lines.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, l)| l.clone()).collect();
        } else if e.what == "point" && e.n > 0 {
            let k = e.n - 1;
            let ren = |s: &str| -> Option<String> {
                match s.strip_prefix('p').and_then(|d| d.parse::<usize>().ok()) {
                    Some(n) if s.starts_with('p') => {
                        if n == k {
                            None
                        } else {
                            Some(format!("p{}", if n > k { n - 1 } else { n }))
                        }
                    }
                    _ => Some(s.to_string()),
                }
            };
            next.points = next.points.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, q)| q.clone()).collect();
            next.lines = next.lines.iter().filter_map(|l| Some(HLine { a: ren(&l.a)?, b: ren(&l.b)? })).collect();
        } else {
            break;
        }
    }
    // a slope from an edge stays only through a move, turn or mirror (the edge is found again by its two corners)
    let mut slope = None;
    if t.is_some()
        && let Some(s) = &base.slope
        && old_out.is_some_and(|o| o.len() == outline.len())
    {
        let n_old = old_out.map_or(0, Vec::len);
        let a = find(&corner_map, &format!("c{}", s.edge));
        let b = find(&corner_map, &format!("c{}", (s.edge + 1) % n_old));
        if let (Some(a), Some(b)) = (a, b)
            && let (Ok(i), Ok(j)) = (a[1..].parse::<usize>(), b[1..].parse::<usize>())
        {
            let m = outline.len();
            if (i + 1) % m == j {
                slope = Some(Slope { edge: i, fall: s.fall });
            } else if (j + 1) % m == i {
                slope = Some(Slope { edge: j, fall: s.fall });
            }
        }
    }
    Falls { edge: Some(edge), least: None, points: next.points, corners: next.corners, lines: next.lines, slope }
}

// ------------------------------------------------------------------------------------------------------------ in the file
fn is_true(p: Option<&P>) -> bool {
    match p {
        Some(P::Bool(b)) => *b,
        None | Some(P::Undef | P::Null) => false,
        Some(x) => matches!(crate::js::lower(&x.string()).as_str(), "t" | ".t" | "t." | ".t." | "true"),
    }
}
fn num_s(s: &str) -> f64 {
    crate::jsv::num(Some(&J::String(s.to_string())))
}
fn nums(v: &str) -> Vec<f64> {
    v.split(',').map(num_s).collect()
}
/// `readShape(w, id)`: the shape kept on a slab (mm), or None
pub fn read_shape(w: &mut W<'_>, id: Id) -> R<Option<Shape>> {
    let Some(p) = w.read_pset(id, SHAPE_PSET)? else { return Ok(None) };
    if !is_true(p.get("On")) {
        return Ok(None);
    }
    let mm = w.unit_mm;
    let text = |k: &str| p.get(k).filter(|x| x.truthy()).map(P::string).unwrap_or_default();
    let list = |t: &str| -> Vec<String> { t.split(';').filter(|x| !x.is_empty()).map(String::from).collect() };
    let points: Vec<HPoint> = list(&text("Points"))
        .iter()
        .map(|x| nums(x))
        .filter(|v| v.len() == 3 && v.iter().all(|n| n.is_finite()))
        .map(|v| HPoint { p: [v[0] * mm, v[1] * mm], h: v[2] * mm })
        .collect();
    let corners: Vec<Option<f64>> = if p.get("Corners").is_some_and(P::truthy) {
        text("Corners").split(';').map(|x| if x.is_empty() || !num_s(x).is_finite() { None } else { Some(num_s(x) * mm) }).collect()
    } else {
        Vec::new()
    };
    let lines: Vec<HLine> = list(&text("Lines"))
        .iter()
        .map(|x| x.split('-').map(String::from).collect::<Vec<_>>())
        .filter(|v| v.len() == 2)
        .map(|v| HLine { a: v[0].clone(), b: v[1].clone() })
        .collect();
    let rings: Vec<Vec<Pt>> = text("Rings")
        .split('|')
        .filter(|x| !x.is_empty())
        .map(|r| {
            r.split(';')
                .map(|x| nums(x))
                .map(|v| [v.first().copied().unwrap_or(f64::NAN) * mm, v.get(1).copied().unwrap_or(f64::NAN) * mm])
                .collect()
        })
        .collect();
    let least = p.get("Least").map_or(f64::NAN, P::number);
    Ok(Some(Shape {
        under: if matches!(p.get("Under"), Some(P::Str(_))) && p.get("Under").map(P::string).as_deref() == Some("flat") {
            "flat".into()
        } else {
            "follow".into()
        },
        least: if least > 0.0 { least * mm } else { DEFAULT_LEAST },
        points,
        corners,
        lines,
        rings,
    }))
}
/// `writeShape(w, id, shape, rings)`: the shape written on the slab (None: taken off; a property is never removed from its set, so On says it)
pub fn write_shape(w: &mut W<'_>, id: Id, shape: Option<&Shape>, rings: &[Vec<Pt>]) -> R<()> {
    let Some(shape) = shape else {
        if w.read_pset(id, SHAPE_PSET)?.is_some() {
            w.upsert_pset(id, SHAPE_PSET, &[row("On", "IFCBOOLEAN", P::Bool(false))])?;
        }
        return Ok(());
    };
    let u = |w: &W<'_>, v: f64| round6(w.u(v));
    let s = |x: f64| crate::js::num_str(x);
    let pts =
        shape.points.iter().map(|q| format!("{},{},{}", s(u(w, q.p[0])), s(u(w, q.p[1])), s(u(w, q.h)))).collect::<Vec<_>>().join(";");
    let cor = shape.corners.iter().map(|h| h.map_or(String::new(), |h| s(u(w, h)))).collect::<Vec<_>>().join(";");
    let lin = shape.lines.iter().map(|l| format!("{}-{}", l.a, l.b)).collect::<Vec<_>>().join(";");
    let rin = rings
        .iter()
        .map(|r| r.iter().map(|q| format!("{},{}", s(u(w, q[0])), s(u(w, q[1])))).collect::<Vec<_>>().join(";"))
        .collect::<Vec<_>>()
        .join("|");
    w.upsert_pset(
        id,
        SHAPE_PSET,
        &[
            row("On", "IFCBOOLEAN", P::Bool(true)),
            row("Under", "IFCLABEL", P::s(&shape.under)),
            row("Least", "IFCPOSITIVELENGTHMEASURE", P::Num(u(w, shape.least))),
            row("Points", "IFCTEXT", P::s(&pts)),
            row("Corners", "IFCTEXT", P::s(&cor)),
            row("Lines", "IFCTEXT", P::s(&lin)),
            row("Rings", "IFCTEXT", P::s(&rin)),
        ],
    )?;
    Ok(())
}
