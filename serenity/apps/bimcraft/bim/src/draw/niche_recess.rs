//! niche-recess.js — MW.46: a recess another program wrote (an IfcOpeningElement typed as a recess, without CadCraft_Niche) read as a
//! niche when its body is ONE box square to the wall's face. Read only. [`is_recess`], [`box_corners`] (the 8 corners of the opening's
//! single extruded rectangle in its own axes, file units), [`niche_of_box`] (corners in the wall's axes, mm), [`foreign_niche`] (the same
//! from the line): anything else (two bodies, a clipped or slanted solid, a turned box, a box through the whole wall or outside it, a
//! filled opening is the caller's test) stays what it was.

use cc_io_ifc::model::Id;

use crate::api::R;
use crate::draw::m;
use crate::draw::writer::W;
use crate::wapi::{JV, Line};

/// `typeIs(w, id, name)`: the line is exactly this entity.
fn type_is(w: &W<'_>, id: Id, name: &str) -> R<bool> {
    Ok(w.line(id)?.is_some_and(|l| &*l.up == name))
}
/// `line(w, h)`: the line a handle points at, or None.
fn line_of(w: &W<'_>, h: &JV) -> R<Option<Line>> {
    match h.href() {
        Some(id) if id != 0.0 => w.line(id),
        _ => Ok(None),
    }
}
/// `nums(list)`: `(list || []).map(v => Number(val(v)))`.
fn nums(l: &JV) -> Vec<f64> {
    match l {
        JV::L(v) => v.iter().map(|x| x.val().number()).collect(),
        _ => Vec::new(),
    }
}
fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}
/// `unit(v)`: None for a vector with no length.
fn unit(v: &[f64]) -> Option<[f64; 3]> {
    let l = m::hypot3(at(v, 0), at(v, 1), at(v, 2));
    if l > 1e-12 { Some([v[0] / l, v[1] / l, v[2] / l]) } else { None }
}

/// `isRecess(l)`: the recess typing: IFC4's PredefinedType RECESS, or (IFC2X3 has none) the ObjectType word.
pub fn is_recess(l: &Line) -> bool {
    let up = |k: &str| {
        let v = l.a(k).val();
        if v.truthy() { v.string() } else { String::new() }
    };
    up("PredefinedType").to_uppercase() == "RECESS" || up("ObjectType").eq_ignore_ascii_case("recess")
}

/// The four corners of a rectangle profile (2D, file units), or None for any other outline.
fn rect_outline(w: &W<'_>, id: Id) -> R<Option<Vec<[f64; 2]>>> {
    let Some(p) = w.line(id)? else { return Ok(None) };
    if type_is(w, id, "IFCRECTANGLEPROFILEDEF")? {
        let at_l = line_of(w, p.a("Position"))?;
        let o: Vec<f64> = match &at_l {
            Some(a) => match line_of(w, a.a("Location"))? {
                Some(l) => nums(l.a("Coordinates")),
                None => Vec::new(),
            },
            None => vec![0.0, 0.0],
        };
        let rd = match &at_l {
            Some(a) => line_of(w, a.a("RefDirection"))?,
            None => None,
        };
        let d: Vec<f64> = match &rd {
            Some(r) => nums(r.a("DirectionRatios")),
            None => vec![1.0, 0.0],
        };
        let hl = m::hypot(at(&d, 0), at(&d, 1));
        let l = if truthy(hl) { hl } else { 1.0 };
        let x = [at(&d, 0) / l, at(&d, 1) / l];
        let y = [-x[1], x[0]];
        let a = p.a("XDim").val().number() / 2.0;
        let b = p.a("YDim").val().number() / 2.0;
        let o0 = if truthy(at(&o, 0)) { o[0] } else { 0.0 };
        let o1 = if truthy(at(&o, 1)) { o[1] } else { 0.0 };
        return Ok(Some(
            [[-a, -b], [a, -b], [a, b], [-a, b]].iter().map(|[u, v]| [o0 + x[0] * u + y[0] * v, o1 + x[1] * u + y[1] * v]).collect(),
        ));
    }
    if !type_is(w, id, "IFCARBITRARYCLOSEDPROFILEDEF")? {
        return Ok(None);
    }
    let Some(curve) = p.a("OuterCurve").href().filter(|c| *c != 0.0) else { return Ok(None) };
    let mut pts: Option<Vec<Vec<f64>>> = None;
    if type_is(w, curve, "IFCPOLYLINE")? {
        let c = w.must(curve)?;
        let mut v = Vec::new();
        for h in c.a("Points").hrefs() {
            v.push(match w.line(h)? {
                Some(l) => nums(l.a("Coordinates")),
                None => Vec::new(),
            });
        }
        pts = Some(v);
    } else if type_is(w, curve, "IFCINDEXEDPOLYCURVE")? {
        let c = w.must(curve)?;
        let list: Vec<Vec<f64>> = match line_of(w, c.a("Points"))? {
            Some(l) => match l.a("CoordList") {
                JV::L(rows) => rows.iter().map(nums).collect(),
                _ => Vec::new(),
            },
            None => Vec::new(),
        };
        let mut index: Vec<f64> = Vec::new();
        if let JV::L(segs) = c.a("Segments") {
            for s in segs {
                let is_line = s.tname().is_some_and(|n| n.to_uppercase().contains("LINEINDEX"));
                if !is_line {
                    return Ok(None);
                }
                if let JV::T(t) = s {
                    match &t.v {
                        crate::wapi::P::Arr(a) => index.extend(a.iter().map(crate::wapi::P::number)),
                        other => index.push(other.number()),
                    }
                }
            }
        }
        if index.is_empty() {
            pts = Some(list);
        } else {
            let mut out = Vec::new();
            for (i, v) in index.iter().enumerate() {
                if i == 0 || *v != index[i - 1] {
                    // `list[i - 1]`: a missing row is undefined, which refuses the whole outline
                    let k = *v - 1.0;
                    if k < 0.0 || k.fract() != 0.0 || k as usize >= list.len() {
                        return Ok(None);
                    }
                    out.push(list[k as usize].clone());
                }
            }
            pts = Some(out);
        }
    }
    let Some(pts) = pts else { return Ok(None) };
    if pts.iter().any(|q| q.len() < 2) {
        return Ok(None);
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    for (i, q) in pts.iter().enumerate() {
        if i == 0 || m::hypot(q[0] - pts[i - 1][0], q[1] - pts[i - 1][1]) > 1e-9 {
            out.push([q[0], q[1]]);
        }
    }
    if out.len() > 1 && m::hypot(out[0][0] - out[out.len() - 1][0], out[0][1] - out[out.len() - 1][1]) < 1e-9 {
        out.pop();
    }
    Ok(if out.len() == 4 { Some(out) } else { None })
}

/// `boxCorners(w, line)`: the 8 corners of the opening's single extruded rectangle in its own axes (file units), or None.
pub fn box_corners(w: &W<'_>, l: &Line) -> R<Option<Vec<[f64; 3]>>> {
    let shape = line_of(w, l.a("Representation"))?;
    let mut reps: Vec<Line> = Vec::new();
    if let Some(s) = &shape {
        for h in s.a("Representations").hrefs() {
            if let Some(r) = w.line(h)? {
                reps.push(r);
            }
        }
    }
    if reps.len() > 1 {
        reps.retain(|r| r.a("RepresentationIdentifier").val().string() == "Body");
    }
    if reps.len() != 1 {
        return Ok(None);
    }
    let items = reps[0].a("Items").hrefs();
    if items.len() != 1 {
        return Ok(None);
    }
    let id = items[0];
    if !type_is(w, id, "IFCEXTRUDEDAREASOLID")? {
        return Ok(None);
    }
    let solid = w.must(id)?;
    let Some(sweep) = solid.a("SweptArea").href() else { return Ok(None) };
    let Some(outline) = rect_outline(w, sweep)? else { return Ok(None) };
    let pos = line_of(w, solid.a("Position"))?;
    let loc = |w: &W<'_>, p: &Line| -> R<Vec<f64>> { Ok(line_of(w, p.a("Location"))?.map_or_else(Vec::new, |l| nums(l.a("Coordinates")))) };
    let o: Vec<f64> = match &pos {
        Some(p) => loc(w, p)?,
        None => vec![0.0, 0.0, 0.0],
    };
    let zv: Vec<f64> = match &pos {
        Some(p) => match line_of(w, p.a("Axis"))? {
            Some(a) => nums(a.a("DirectionRatios")),
            None => vec![0.0, 0.0, 1.0],
        },
        None => vec![0.0, 0.0, 1.0],
    };
    let rv: Vec<f64> = match &pos {
        Some(p) => match line_of(w, p.a("RefDirection"))? {
            Some(r) => nums(r.a("DirectionRatios")),
            None => vec![1.0, 0.0, 0.0],
        },
        None => vec![1.0, 0.0, 0.0],
    };
    let Some(z) = unit(&zv) else { return Ok(None) };
    let k = at(&rv, 0) * z[0] + at(&rv, 1) * z[1] + at(&rv, 2) * z[2];
    let Some(x) = unit(&[at(&rv, 0) - k * z[0], at(&rv, 1) - k * z[1], at(&rv, 2) - k * z[2]]) else { return Ok(None) };
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    let to = |v: [f64; 3]| -> [f64; 3] { [0, 1, 2].map(|i| x[i] * v[0] + y[i] * v[1] + z[i] * v[2]) };
    let ed: Vec<f64> = match line_of(w, solid.a("ExtrudedDirection"))? {
        Some(d) => nums(d.a("DirectionRatios")),
        None => Vec::new(),
    };
    let dir = unit(&ed);
    let depth = solid.a("Depth").val().number();
    let (Some(dir), true) = (dir, depth > 0.0) else { return Ok(None) };
    let e = to(dir);
    let o3 = |i: usize| if truthy(at(&o, i)) { o[i] } else { 0.0 };
    let base: Vec<[f64; 3]> = outline
        .iter()
        .map(|[u, v]| {
            let q = to([*u, *v, 0.0]);
            [0, 1, 2].map(|i| o3(i) + q[i])
        })
        .collect();
    let mut out = base.clone();
    out.extend(base.iter().map(|p| [0, 1, 2].map(|i| p[i] + e[i] * depth)));
    Ok(Some(out))
}

/// The wall a recess is read against (mm, the wall's own axes): thickness, length, height, base offset, bulge and its placement.
#[derive(Clone, Copy, Debug)]
pub struct NicheWall {
    pub t: f64,
    pub len: f64,
    pub height: f64,
    pub base_offset: f64,
    pub bulge: f64,
    pub lp: Id,
}

/// What `nicheOfBox` answers (mm): `{ offset, width, height, sill, depth, face }`.
#[derive(Clone, Debug, PartialEq)]
pub struct NicheBox {
    pub offset: f64,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
    pub depth: f64,
    pub face: &'static str,
}

/// `nicheOfBox(corners, wall, tol)`: corners in the wall's axes, mm.
pub fn niche_of_box(corners: &[[f64; 3]], wall: &NicheWall, tol: f64) -> Option<NicheBox> {
    let lo: [f64; 3] = [0, 1, 2].map(|i| m::min_of(corners.iter().map(|c| c[i])));
    let hi: [f64; 3] = [0, 1, 2].map(|i| m::max_of(corners.iter().map(|c| c[i])));
    let mut seen: Vec<u32> = Vec::new();
    for c in corners {
        let mut key = 0u32;
        for i in 0..3 {
            if (c[i] - hi[i]).abs() <= tol {
                key |= 1 << i;
            } else if (c[i] - lo[i]).abs() > tol {
                return None;
            }
        }
        if !seen.contains(&key) {
            seen.push(key);
        }
    }
    if seen.len() != 8 {
        return None;
    }
    let t = wall.t;
    let left = hi[1] >= t / 2.0 - tol;
    let right = lo[1] <= -t / 2.0 + tol;
    if left == right {
        return None;
    }
    let depth = if left { t / 2.0 - lo[1] } else { hi[1] + t / 2.0 };
    let (width, height) = (hi[0] - lo[0], hi[2] - lo[2]);
    if !(depth > tol && depth < t - tol && width > tol && height > tol) {
        return None;
    }
    if lo[0] < -tol || hi[0] > wall.len + tol || lo[2] < -tol || hi[2] > wall.height + tol {
        return None;
    }
    let bo = if truthy(wall.base_offset) { wall.base_offset } else { 0.0 };
    Some(NicheBox { offset: lo[0], width, height, sill: lo[2] + bo, depth, face: if left { "left" } else { "right" } })
}

/// `foreignNiche(w, line, wall)`: the same from the line, or None.
pub fn foreign_niche(w: &mut W<'_>, l: &Line, wall: &NicheWall) -> R<Option<NicheBox>> {
    let place = l.a("ObjectPlacement").href().filter(|p| *p != 0.0);
    if !is_recess(l) || truthy(wall.bulge) || place.is_none() {
        return Ok(None);
    }
    let Some(local) = box_corners(w, l)? else { return Ok(None) };
    let Some(place) = place else { return Ok(None) };
    let mx = w.rel_matrix(wall.lp, place)?;
    let u = w.unit_mm;
    let corners: Vec<[f64; 3]> =
        local.iter().map(|[x, y, z]| [0, 1, 2].map(|i| (mx[i] * x + mx[4 + i] * y + mx[8 + i] * z) * u + mx[12 + i])).collect();
    Ok(niche_of_box(&corners, wall, 0.5))
}
