//! wall-shape.js (BimCraft 0.17.0), the body writer of a shaped wall: `readShape`, `bodyFor`, `planOutline`, `writeShaped` (the Shape hooks'
//! `write`), `followThickness`, and the hook object that hands them to the wall writers ([`ShapeWriter`], what wall-shape.js's
//! `setWallShapeHooks` call installs in the JavaScript).
//!
//! Not ported here: a top or base attached to a roof, floor or ceiling (`surfaceOf` reads the 0.17 `readDerived` / `storeyLoops`, which the
//! Rust `slabs.rs` has only at the 0.5 level) and the wall openings' bodies (`readWallOpenings`, `writeOpeningBody`, `putOpening`: their heads,
//! reveals and lintels). A wall that needs either one is refused with a message, never written half way.

use cc_io_ifc::model::{Id, id_key};

use crate::api::{JsErr, R};
use crate::draw::arc_write::arc_axis_curve;
use crate::draw::m::{self, V2};
use crate::draw::qty_rules::wall_side;
use crate::draw::wall_geom::{GWall, Shape, has_shape, line_breaks, parse_shape, profile_at, shape_body};
use crate::draw::wall_model::ModelWall;
use crate::draw::wall_outlines::{Outline, arc_of};
use crate::draw::wall_write::ShapeHooks;
use crate::draw::walls::WALL_PSET;
use crate::draw::writer::{HostIndex, QRow, W, round6, row};
use crate::wapi::{JV, P};
use serde_json::Value as J;

pub const OPENING_PSET: &str = "CadCraft_Opening";
pub const WALL_OPENING: &str = "wallopening";

fn not_ported(what: &str) -> JsErr {
    JsErr(format!("not ported: {what}"))
}

/// `readShape(wall)`: the wall's shape settings, parsed (`readWalls` carries them raw in `wall.shape`).
pub fn read_shape(wall: &ModelWall) -> Shape {
    let Some(raw) = &wall.shape else { return Shape::default() };
    let slant: Vec<f64> = raw[3].split(',').map(|x| crate::js::str_num(x.trim())).filter(|x| x.is_finite()).collect();
    let profile: J = if raw[0].is_empty() { J::Null } else { serde_json::from_str(&raw[0]).unwrap_or(J::Null) };
    let mut o = serde_json::Map::new();
    o.insert("profile".into(), profile);
    o.insert("attachTop".into(), J::String(raw[1].clone()));
    o.insert("attachBase".into(), J::String(raw[2].clone()));
    o.insert("slant".into(), if slant.is_empty() { J::Null } else { J::Array(slant.iter().map(|v| crate::js::jn(*v)).collect()) });
    parse_shape(&J::Object(o).to_string())
}

fn gwall(wall: &ModelWall) -> GWall {
    GWall { a: wall.base.a, b: wall.base.b, t: wall.base.t, height: Some(wall.base.height), bulge: wall.bulge }
}

/// `bodyFor(w, wall, poly)`: the shaped body worked out for a wall (plan mm, its own heights).
pub fn body_for(wall: &ModelWall, poly: &[V2]) -> R<crate::draw::wall_geom::Body> {
    let sh = read_shape(wall);
    if !sh.attach_top.is_empty() || !sh.attach_base.is_empty() {
        return Err(not_ported(
            "a wall attached to a roof, floor or ceiling (wall-shape.js surfaceOf needs the 0.17 model-slabs readDerived)",
        ));
    }
    let own_top = wall.base.height;
    let (top, bot) = (sh.profile.as_ref().and_then(|p| p.top.clone()), sh.profile.as_ref().and_then(|p| p.bottom.clone()));
    let mut breaks: Vec<f64> = Vec::new();
    for line in [&top, &bot].into_iter().flatten() {
        for q in line {
            breaks.push(q[0]);
        }
    }
    let top_at = |_p: V2, s: f64| -> f64 { top.as_deref().and_then(|l| profile_at(Some(l), s)).unwrap_or(own_top) };
    let base_at = |_p: V2, s: f64| -> f64 { bot.as_deref().and_then(|l| profile_at(Some(l), s)).unwrap_or(0.0) };
    shape_body(&gwall(wall), poly, &top_at, &base_at, &breaks, sh.slant.as_deref())
}

fn fnv(s: &str) -> String {
    let mut h: u32 = 2_166_136_261;
    let mut n = 0usize;
    for u in s.encode_utf16() {
        h = (h ^ u32::from(u)).wrapping_mul(16_777_619);
        n += 1;
    }
    let b36 = |mut x: u64| -> String {
        if x == 0 {
            return "0".into();
        }
        let mut d = Vec::new();
        while x > 0 {
            d.push(char::from_digit((x % 36) as u32, 36).unwrap_or('0'));
            x /= 36;
        }
        d.iter().rev().collect()
    };
    format!("{}{}", b36(u64::from(h)), b36(n as u64))
}

/// `isBrep(w, id)`: the product already has a Brep body.
fn is_brep(w: &mut W<'_>, id: Id) -> R<bool> {
    let Some(shape) = w.line(id)?.and_then(|l| l.a("Representation").href()) else { return Ok(false) };
    let Some(sl) = w.line(shape)? else { return Ok(false) };
    for h in sl.a("Representations").hrefs() {
        if let Some(r) = w.line(h)?
            && r.a("RepresentationType").val().string() == "Brep"
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn jnum(v: f64) -> String {
    crate::js::num_str(v)
}

/// `writeShaped(w, wall, poly, host, cache, forced)`: a shaped wall's body (curved walls too) → wrote?
pub fn write_shaped(w: &mut W<'_>, wall: &ModelWall, poly: &Outline, host: &HostIndex, forced: bool) -> R<bool> {
    let sh = read_shape(wall);
    if !has_shape(&sh) {
        crate::draw::wall_write::write_wall_shape(w, wall, poly, host)?;
        return Ok(true);
    }
    let body = body_for(wall, &poly.poly)?;
    let a = wall.base.a;
    let ang = m::atan2(wall.base.b[1] - a[1], wall.base.b[0] - a[0]);
    let (c, s) = (m::cos(ang), m::sin(ang));
    let local: Vec<[f64; 3]> =
        body.verts.iter().map(|v| [(v[0] - a[0]) * c + (v[1] - a[1]) * s, -(v[0] - a[0]) * s + (v[1] - a[1]) * c, v[2]]).collect();
    let mut opens: Vec<[f64; 3]> = Vec::new();
    for op0 in host.voids.get(&id_key(wall.base.id)).cloned().unwrap_or_default() {
        let Some(q) = w.read_pset(op0, OPENING_PSET)? else { continue };
        let ow = q.get("Width").map_or(f64::NAN, P::number) * w.unit_mm;
        let oh = q.get("Height").map_or(f64::NAN, P::number) * w.unit_mm;
        let oa = crate::draw::opening_heads::opening_area(w, op0, ow, oh)?;
        opens.push([ow, oh, oa]);
    }
    let r100 = |v: f64| crate::js::round(v * 100.0);
    let ring_txt: Vec<String> = local.iter().map(|p| format!("[{},{},{}]", jnum(r100(p[0])), jnum(r100(p[1])), jnum(r100(p[2])))).collect();
    let faces_txt: Vec<String> =
        body.faces.iter().map(|f| format!("[{}]", f.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","))).collect();
    let opens_txt: Vec<String> = opens
        .iter()
        .map(|o| format!("[{},{},{}]", jnum(crate::js::round(o[0])), jnum(crate::js::round(o[1])), jnum(crate::js::round(o[2]))))
        .collect();
    let r2 = |v: f64| crate::js::round(v * 100.0) / 100.0;
    let key = fnv(&format!(
        "[[{}],[{}],[{}],{},{}]",
        ring_txt.join(","),
        faces_txt.join(","),
        opens_txt.join(","),
        jnum(r2(wall.base.len)),
        jnum(r2(wall.base.t))
    ));
    if !forced
        && w.read_pset(wall.base.id, WALL_PSET)?.and_then(|p| p.get("ShapeKey").map(|v| v.string())).as_deref() == Some(key.as_str())
        && is_brep(w, wall.base.id)?
    {
        return Ok(false);
    }
    let mut pts: Vec<Id> = Vec::new();
    for l in &local {
        pts.push(w.point3(round6(w.u(l[0])), round6(w.u(l[1])), round6(w.u(l[2])))?);
    }
    let mut faces: Vec<JV> = Vec::new();
    for f in &body.faces {
        let lp = w.make("IFCPOLYLOOP", vec![JV::L(f.iter().map(|i| JV::H(pts.get(*i).copied().unwrap_or(f64::NAN))).collect())])?;
        let bound = w.make("IFCFACEOUTERBOUND", vec![JV::H(lp), w.t("IFCBOOLEAN", P::Bool(true))])?;
        let face = w.make("IFCFACE", vec![JV::L(vec![JV::H(bound)])])?;
        faces.push(JV::H(face));
    }
    let shell = w.make("IFCCLOSEDSHELL", vec![JV::L(faces)])?;
    let brep = w.make("IFCFACETEDBREP", vec![JV::H(shell)])?;
    let axis_item = if arc_of(wall.base.a, wall.base.b, wall.bulge).is_some() {
        arc_axis_curve(w, wall.base.a, wall.base.b, wall.bulge)?
    } else {
        w.polyline2(&[[0.0, 0.0], [wall.base.len, 0.0]], false)?
    };
    let axis = w.rep("axis", "Axis", "Curve2D", &[axis_item])?;
    let bodyrep = w.rep("body", "Body", "Brep", &[brep])?;
    w.set_shape(wall.base.id, &[axis, bodyrep])?;
    let (mut open_area, mut open_vol) = (0.0, 0.0);
    for o in &opens {
        if o[0] > 0.0 && o[1] > 0.0 {
            open_area += o[2];
            open_vol += o[2] * wall.base.t;
        }
    }
    let tops = body.verts.iter().skip(body.ring).map(|v| v[2]).fold(f64::NEG_INFINITY, f64::max);
    let bases = body.verts.iter().take(body.ring).map(|v| v[2]).fold(f64::INFINITY, f64::min);
    let h = tops - bases;
    let net = wall_side(
        0.0,
        0.0,
        Some(body.side_area),
        &[Some(crate::draw::qty_rules::QOpening { id: None, area: Some(open_area), width: 0.0, height: 0.0 })],
        None,
        0.0,
    )
    .m
    .net;
    let q: Vec<QRow> = vec![
        ("Length".into(), "length", wall.base.len),
        ("Width".into(), "length", wall.base.t),
        ("Height".into(), "length", h),
        ("GrossFootprintArea".into(), "area", body.foot_area),
        ("GrossSideArea".into(), "area", body.side_area),
        ("NetSideArea".into(), "area", net),
        ("GrossVolume".into(), "volume", body.volume),
        ("NetVolume".into(), "volume", m::max(0.0, body.volume - open_vol)),
    ];
    w.upsert_qto(wall.base.id, "Qto_WallBaseQuantities", &q)?;
    w.upsert_pset(
        wall.base.id,
        WALL_PSET,
        &[
            row("Length", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(wall.base.len)))),
            row("Thickness", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(wall.base.t)))),
            row("ShapeKey", "IFCIDENTIFIER", P::s(&key)),
        ],
    )?;
    if sh.slant.is_some() && !wall_openings_of(w, host, wall)?.is_empty() {
        return Err(not_ported("the bodies of wall openings in a slanted wall (wall-shape.js writeOpeningBody)"));
    }
    Ok(true)
}

/// The wall openings (no door or window) of a wall.
fn wall_openings_of(w: &mut W<'_>, host: &HostIndex, wall: &ModelWall) -> R<Vec<Id>> {
    let mut out = Vec::new();
    for id in host.voids.get(&id_key(wall.base.id)).cloned().unwrap_or_default() {
        if w.read_pset(id, OPENING_PSET)?.and_then(|p| p.get("Kind").map(|k| k.string())).as_deref() == Some(WALL_OPENING) {
            out.push(id);
        }
    }
    Ok(out)
}

/// The Shape hooks wall-shape.js installs (`setWallShapeHooks({ write, follow, afterMove, copy, openings, curtains })`): `write` and `follow`;
/// the rest of the hook object is the host's ([`crate::draw::wall_ops::OpHost`]).
#[derive(Default)]
pub struct ShapeWriter;
impl ShapeHooks for ShapeWriter {
    fn follow(&mut self, w: &mut W<'_>, wall: &ModelWall, host: &HostIndex) -> R<()> {
        // after a wall's thickness changed: the shaped cuts and lintels of its openings are made again for it
        for id in host.voids.get(&id_key(wall.base.id)).cloned().unwrap_or_default() {
            let through = w.read_pset(id, crate::draw::opening_heads::SHAPE_PSET)?.and_then(|p| p.get("Through").map(P::number));
            if let Some(t) = through
                && (t * w.unit_mm - wall.base.t).abs() > 0.5
                && wall_openings_of(w, host, wall)?.contains(&id)
            {
                return Err(not_ported("the shaped cuts of wall openings made again for a new thickness (wall-shape.js writeOpeningBody)"));
            }
        }
        Ok(())
    }
    fn write(&mut self, w: &mut W<'_>, wall: &ModelWall, poly: &Outline, host: &HostIndex, forced: bool) -> R<bool> {
        write_shaped(w, wall, poly, host, forced)
    }
}

/// `lineBreaks` re-exported for callers that work shaped bodies out themselves.
pub fn breaks_of(wall: &ModelWall, polys: &[Vec<V2>]) -> Vec<f64> {
    line_breaks(&gwall(wall), polys)
}
