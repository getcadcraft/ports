//! READYOUTLINE and -READYOUTLINE (`outlines-cmd.js`, CadCraft 0.14.0, MW.307): a star, heart, arrow, gear outline,
//! slot, cross, ring or tag drawn from typed sizes, with a corner radius, as ordinary closed polylines on the current
//! layer. The shapes are [`cc_cad_geom::outlines`].
//!
//! ```text
//! READYOUTLINE (ROL)   the shape, each of its sizes, the corner radius (shapes with sharp corners), then the point
//! -READYOUTLINE        the same
//! ```
//!
//! One undo step. The last sizes of each shape are remembered for the window (`engine.outlineKept`), converted when
//! the drawing's units change.
//!
//! In the reference READYOUTLINE opens a dialog (shape, sizes, radius, a live preview) where the page has one, and asks
//! on the command line where it has none (a headless host); -READYOUTLINE always asks on the command line. This port
//! has no such dialog, so both names ask on the command line. The reference also keeps the sizes in the browser's
//! storage between visits; here they last as long as the window.

use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::{Entity, Geo, Poly, Vertex};
use cc_cad::js;
use cc_cad_geom::outlines::{self as model, Built, Fail, SHAPES, Sizes};
use cc_cad_geom::units::mm_per_drawing_unit;
use cc_geom::P2;

use crate::engine::{Ctx, Opts, R, Reply};
use crate::input::{Def, Opt};

/// What READYOUTLINE remembers (`engine.outlineKept`): the last shape, every shape's sizes and corner radius, and the
/// drawing unit they were typed in (millimeters per unit).
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub mm: f64,
    pub id: &'static str,
    pub sizes: Vec<(&'static str, Sizes)>,
    pub radius: Vec<(&'static str, f64)>,
}

/// `mmOf(doc)`: millimeters in one drawing unit, 1 when the drawing does not say.
pub(crate) fn mm_of(doc: &Doc) -> f64 {
    let lunits = doc.meta.get("lunits").map_or(2.0, js::to_number);
    let units = doc.meta.get("units").and_then(serde_json::Value::as_str).unwrap_or("");
    mm_per_drawing_unit(lunits, units).unwrap_or(1.0)
}

/// `num(v)`: five decimals at most.
fn num(v: f64) -> String {
    js::num_to_string(js::round(v * 1e5) / 1e5)
}

/// The sizes to start from for a shape, in the drawing's units: the last ones (converted when the drawing's units
/// changed), else the defaults (`startSizes`).
pub fn start_sizes(doc: &Doc, id: &str, kept: Option<&Kept>) -> Sizes {
    let mm = mm_of(doc);
    let base = model::defaults(id, mm);
    let Some(kept) = kept else { return base };
    let Some((_, k)) = kept.sizes.iter().find(|(s, _)| *s == id) else { return base };
    let Some(shape) = model::shape_of(id) else { return base };
    let from = if kept.mm > 0.0 { kept.mm } else { 1.0 };
    let mut out = base;
    for f in shape.fields {
        let v = k.get(f.key);
        if v.is_finite() && v >= 0.0 {
            out.set(f.key, if f.int { v } else { (v * from) / mm });
        }
    }
    out
}

/// The corner radius to start from for a shape (`startRadius`).
pub fn start_radius(doc: &Doc, id: &str, kept: Option<&Kept>) -> f64 {
    let Some(kept) = kept else { return 0.0 };
    match kept.radius.iter().find(|(s, _)| *s == id) {
        Some((_, r)) if r.is_finite() && *r >= 0.0 => (r * (if kept.mm > 0.0 { kept.mm } else { 1.0 })) / mm_of(doc),
        _ => 0.0,
    }
}

/// Why a shape was refused, in words (`outlineError`).
pub fn outline_error(c: &Ctx, r: &Fail, radius: f64) -> String {
    let (min, max) = match r {
        Fail::Points { min, max } | Fail::Teeth { min, max } => (Some(*min), Some(f64::from(*max))),
        Fail::Radius { max } => (None, Some(*max)),
        _ => (None, None),
    };
    let mut vars: Vec<(&str, String)> = Vec::new();
    if let Some(min) = min {
        vars.push(("min", min.to_string()));
    }
    vars.push(("max", max.map_or_else(String::new, |m| num((m * 1e4).floor() / 1e4))));
    vars.push(("radius", if radius.is_finite() { num(radius) } else { String::new() }));
    c.tv(&format!("outline.err.{}", r.code()), &vars)
}

/// One loop as a closed polyline's geometry with the shape's center at `at`.
fn loop_geo(lp: &[model::Pt], at: P2) -> Geo {
    Geo::Poly(Poly { pts: lp.iter().map(|p| Vertex::new(at.x + p.x, at.y + p.y, p.b)).collect(), closed: Some(true) })
}

/// The polylines of a built shape with its center at `at` (`outlineEntities`, without a style: the preview's).
pub fn outline_entities(res: &Built, at: P2) -> Vec<Entity> {
    res.loops.iter().map(|lp| Entity::new(loop_geo(lp, at))).collect()
}

/// Make it in one undo step → the new ids (`placeOutline`): on the current layer, in the current color, linetype and
/// lineweight.
pub fn place_outline(c: &Ctx, res: &Built, at: P2) -> R<Vec<u64>> {
    let ents: Vec<Entity> = res.loops.iter().map(|lp| crate::cmd::draw::ent(c, loop_geo(lp, at))).collect();
    c.change("READYOUTLINE", |d| {
        let mut ids = Vec::with_capacity(ents.len());
        for e in ents {
            ids.push(d.add_id(e)?);
        }
        Ok(ids)
    })
}

/// `READYOUTLINE` (`ROL`) and `-READYOUTLINE`: the shape, its sizes, the corner radius, then where it goes.
pub async fn readyoutline(c: Ctx) -> R {
    let kept = c.st().memo.outline.clone();
    let mm = mm_of(&c.doc());
    let mut sizes_all: Vec<(&'static str, Sizes)> = Vec::with_capacity(SHAPES.len());
    let mut radii: Vec<(&'static str, f64)> = Vec::with_capacity(SHAPES.len());
    {
        let d = c.doc();
        for s in &SHAPES {
            sizes_all.push((s.id, start_sizes(&d, s.id, kept.as_ref())));
            radii.push((s.id, start_radius(&d, s.id, kept.as_ref())));
        }
    }
    let id = kept.as_ref().map(|k| k.id).filter(|id| SHAPES.iter().any(|s| s.id == *id)).unwrap_or("star");
    let options: Vec<Opt> = SHAPES
        .iter()
        .map(|s| {
            let label = c.t(&format!("outline.shape.{}", s.id));
            Opt { key: s.id.to_uppercase(), label: label.clone(), en: Some(label), hidden: false }
        })
        .collect();
    let k = c.keyword(c.t("outline.prompt.shape"), Opts { options, default: Some(Def::Str(id.to_uppercase())), ..Opts::default() }).await?;
    let k = match k {
        Reply::Opt(k) | Reply::Str(k) => k.to_lowercase(),
        _ => String::new(),
    };
    let Some(pick) = SHAPES.iter().find(|s| s.id == k || s.id.starts_with(&k)) else { return Ok(()) };
    let id = pick.id;
    let mut sizes = sizes_all.iter().find(|(s, _)| *s == id).map(|(_, v)| v.clone()).unwrap_or_default();
    let mut radius = radii.iter().find(|(s, _)| *s == id).map_or(0.0, |(_, r)| *r);
    for f in pick.fields {
        let opts = Opts { default: Some(Def::Num(sizes.get(f.key))), length: !f.int, ..Opts::default() };
        if let Reply::Num(v) = c.number(c.t(&format!("outline.field.{}", f.key)), opts).await?
            && v.is_finite()
        {
            sizes.set(f.key, v);
        }
    }
    if pick.rounds {
        let opts = Opts { default: Some(Def::Num(radius)), length: true, ..Opts::default() };
        if let Reply::Num(v) = c.number(c.t("outline.ask.radius"), opts).await?
            && v.is_finite()
            && v >= 0.0
        {
            radius = v;
        }
    }
    for slot in &mut sizes_all {
        if slot.0 == id {
            slot.1 = sizes.clone();
        }
    }
    for slot in &mut radii {
        if slot.0 == id {
            slot.1 = radius;
        }
    }
    let res = match model::build(id, &sizes, radius) {
        Ok(res) => res,
        Err(e) => {
            c.print(&outline_error(&c, &e, radius));
            return Ok(());
        }
    };
    let shown = res.clone();
    c.preview(Some(Rc::new(move |_, cur| outline_entities(&shown, cur))));
    let p = c.point(c.t("outline.prompt.point"), Opts::default()).await?;
    c.preview(None);
    let Reply::Point(p, _) = p else { return Ok(()) };
    place_outline(&c, &res, p)?;
    c.st().memo.outline = Some(Kept { mm, id, sizes: sizes_all, radius: radii });
    let vars = [("shape", c.t(&format!("outline.shape.{id}")).to_lowercase()), ("width", num(res.width)), ("height", num(res.height))];
    c.print(&c.tv("outline.done", &vars));
    Ok(())
}
