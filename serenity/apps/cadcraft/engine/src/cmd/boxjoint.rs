//! BOXJOINT and -BOXJOINT (`boxjoint-cmd.js`, CadCraft 0.14.0, MW.241): the flat panels of a laser-cut box with finger
//! joints. The geometry is [`cc_cad_geom::boxjoint`].
//!
//! ```text
//! BOXJOINT / -BOXJOINT   options Width, Depth, Height, Measure, Thickness, Finger, Kerf, Fit, Type, then the place of
//!                        the lower-left corner of the first panel
//! ```
//!
//! Made in one undo step: closed polylines on the layer BOX, each panel's name as text on the layer BOX-TEXT (text is
//! not sent to a laser). The values are remembered for the window (`engine.boxKept`), converted when the drawing's
//! units change.
//!
//! In the reference BOXJOINT opens a dialog (the sizes, a preview) where the page has one and asks the point only;
//! where it has none it asks as -BOXJOINT does. This port has no such dialog, so both names ask on the command line.
//! The reference also keeps the values in the browser's storage between visits; here they last as long as the window.

use std::rc::Rc;

use cc_cad::entity::{Color, Entity, Geo, Poly, Text, Vertex};
use cc_cad::{Doc, js};
use cc_cad_geom::boxjoint::{Fingers, Fit, Kind, Panels, Refusal, Spec, box_panels, default_spec, layout_row};
use cc_geom::P2;
use serde_json::json;

use crate::cmd::outlines::mm_of;
use crate::engine::{Ctx, Opts, R, Reply};
use crate::input::{Def, Opt};

/// The layer the outlines go on, and the layer of the panels' names.
pub const CUT_LAYER: &str = "BOX";
pub const TEXT_LAYER: &str = "BOX-TEXT";

/// What BOXJOINT remembers (`engine.boxKept`): the last recipe and the drawing unit it was typed in (millimeters per
/// unit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    pub mm: f64,
    pub spec: Spec,
}

/// `num(v)`: four decimals at most.
fn num(v: f64) -> String {
    js::num_to_string(js::round(v * 1e4) / 1e4)
}

/// The values to start from, in the drawing's units (`startSpec`): round inch sizes in a drawing in inches, the
/// millimeter ones converted elsewhere; the last recipe's lengths converted when the units changed.
pub fn start_spec(doc: &Doc, kept: Option<&Kept>) -> Spec {
    let mm = mm_of(doc);
    let base = if mm == 25.4 {
        Spec { width: 4.0, depth: 2.5, height: 1.5, thickness: 0.125, finger: 0.3125, ..default_spec(1.0) }
    } else {
        default_spec(mm)
    };
    let Some(kept) = kept else { return base };
    let from = if kept.mm > 0.0 { kept.mm } else { 1.0 };
    let conv = |v: f64, cur: f64, zero_ok: bool| {
        if v.is_finite() && v >= 0.0 && (v > 0.0 || zero_ok) { if from == mm { v } else { (v * from) / mm } } else { cur }
    };
    let k = kept.spec;
    Spec {
        width: conv(k.width, base.width, false),
        depth: conv(k.depth, base.depth, false),
        height: conv(k.height, base.height, false),
        thickness: conv(k.thickness, base.thickness, false),
        finger: conv(k.finger, base.finger, false),
        kerf: conv(k.kerf, base.kerf, true),
        kind: k.kind,
        fit: k.fit,
        inside: k.inside,
    }
}

/// Why a recipe is refused, in words (`boxError`).
pub fn box_error(c: &Ctx, r: &Refusal) -> String {
    let (max, min, side, axis) = match r {
        Refusal::FingerThin { min } => (0.0, *min, 0.0, None),
        Refusal::Thick { max, side } => (*max, 0.0, *side, None),
        Refusal::SideShort { axis, max, .. } => (*max, 0.0, 0.0, Some(*axis)),
        _ => (0.0, 0.0, 0.0, None),
    };
    let vars = [
        ("max", num((max * 1000.0).floor() / 1000.0)),
        ("min", num(min)),
        ("side", num(side)),
        ("axis", axis.map_or_else(String::new, |a| c.t(&format!("boxjoint.axis.{}", a.key())))),
    ];
    c.tv(&format!("boxjoint.err.{}", r.code()), &vars)
}

/// The fitted finger widths, one line (`fingerLine`).
pub fn finger_line(c: &Ctx, r: &Panels) -> String {
    let one = |x: &Fingers| c.tv("boxjoint.fingers.one", &[("f", num(x.f)), ("n", js::num_to_string(x.n))]);
    let vars = [
        ("width", one(&r.width)),
        ("depth", one(&r.depth)),
        ("height", one(&r.height)),
        ("front", r.height_front.as_ref().map_or_else(String::new, one)),
    ];
    c.tv(if r.height_front.is_some() { "boxjoint.fingers.sliding" } else { "boxjoint.fingers" }, &vars)
}

/// The gap between two panels in a row (`gapFor`).
fn gap_for(s: &Spec, mm: f64) -> f64 {
    js::max(5.0 / mm, 2.0 * s.thickness)
}

/// The objects of a box with the lower-left corner of the first panel at `at` (`boxEntities`); `names` = each panel's
/// name as text. `label` gives a panel's name (`boxjoint.panel.<id>`).
pub fn box_entities(r: &Panels, s: &Spec, mm: f64, at: P2, names: Option<&dyn Fn(&str) -> String>) -> Vec<Entity> {
    let mut out = Vec::new();
    for (p, px) in r.panels.iter().zip(layout_row(&r.panels, gap_for(s, mm))) {
        let x = at.x + px;
        for lp in std::iter::once(&p.outline).chain(p.holes.iter()) {
            let pts = lp.iter().map(|q| Vertex::new(x + q[0], at.y + q[1], 0.0)).collect();
            out.push(Entity::with(Geo::Poly(Poly { pts, closed: Some(true) }), Some(CUT_LAYER.into()), Some(Color::Null)));
        }
        if let Some(label) = names {
            let word = label(p.id);
            // `label.length + 4`: a name is a few letters
            let letters = f64::from(u32::try_from(word.encode_utf16().count()).unwrap_or(u32::MAX));
            let h = js::min(js::min(5.0 / mm, p.h / 6.0), p.w / (letters + 4.0));
            let text = Text {
                x: x + p.w / 2.0,
                y: at.y + p.h / 2.0,
                h,
                s: word,
                rot: Some(0.0),
                ha: Some("center".into()),
                va: Some("middle".into()),
                wf: Some(1.0),
                ww: None,
                ls: None,
            };
            out.push(Entity::with(Geo::Text(text), Some(TEXT_LAYER.into()), Some(Color::Null)));
        }
    }
    out
}

/// Make the box in one undo step → the new ids (`placeBox`). The two layers are made when the drawing has none of
/// that name: BOX red, BOX-TEXT green.
pub fn place_box(c: &Ctx, r: &Panels, s: &Spec, at: P2) -> R<Vec<u64>> {
    let mm = mm_of(&c.doc());
    let label = |id: &str| c.t(&format!("boxjoint.panel.{id}"));
    let ents = box_entities(r, s, mm, at, Some(&label));
    c.change("BOXJOINT", |d| {
        for (name, color) in [(CUT_LAYER, 1), (TEXT_LAYER, 3)] {
            if !d.layers.contains_key(name) {
                d.add_layer(&json!({ "name": name, "color": color }));
            }
        }
        let mut ids = Vec::with_capacity(ents.len());
        for e in ents {
            ids.push(d.add_id(e)?);
        }
        Ok(ids)
    })
}

/// An option whose word is a catalog key (`O(key, word)`), shown as written.
fn own(c: &Ctx, key: &str, word: &str) -> Opt {
    let label = c.t(word);
    Opt { key: key.into(), label: label.clone(), en: Some(label), hidden: false }
}

/// A typed answer as upper-case text (`kw`).
fn kw(r: &Reply) -> String {
    match r {
        Reply::Opt(k) | Reply::Str(k) => k.to_uppercase(),
        _ => String::new(),
    }
}

fn first_letter(s: &str) -> String {
    s.chars().next().map(String::from).unwrap_or_default()
}

/// `BOXJOINT` and `-BOXJOINT`.
pub async fn boxjoint(c: Ctx) -> R {
    let mm = mm_of(&c.doc());
    let mut s = {
        let kept = c.st().memo.boxjoint;
        start_spec(&c.doc(), kept.as_ref())
    };
    let (r, at) = loop {
        let r = box_panels(&s, mm);
        match &r {
            Ok(ok) => c.print(&finger_line(&c, ok)),
            Err(bad) => c.print(&box_error(&c, bad)),
        }
        let shown = r.clone().ok();
        c.preview(Some(Rc::new(move |_, cur| shown.as_ref().map_or_else(Vec::new, |ok| box_entities(ok, &s, mm, cur, None)))));
        let options = vec![
            own(&c, "W", "boxjoint.opt.width"),
            own(&c, "D", "boxjoint.opt.depth"),
            own(&c, "H", "boxjoint.opt.height"),
            own(&c, "M", "boxjoint.opt.measure"),
            own(&c, "T", "boxjoint.opt.thickness"),
            own(&c, "F", "boxjoint.opt.finger"),
            own(&c, "K", "boxjoint.opt.kerf"),
            own(&c, "FI", "boxjoint.opt.fit"),
            own(&c, "TY", "boxjoint.opt.type"),
        ];
        let o = match c.point(c.t("boxjoint.prompt.point"), Opts { options, ..Opts::default() }).await? {
            Reply::Point(p, _) => match r {
                Ok(ok) => break (ok, p),
                Err(_) => continue,
            },
            Reply::Opt(k) => k.to_uppercase(),
            _ => {
                c.preview(None);
                return Ok(());
            }
        };
        let length = match o.as_str() {
            "W" => Some(("width", s.width)),
            "D" => Some(("depth", s.depth)),
            "H" => Some(("height", s.height)),
            "T" => Some(("thickness", s.thickness)),
            "F" => Some(("finger", s.finger)),
            "K" => Some(("kerf", s.kerf)),
            _ => None,
        };
        if let Some((key, cur)) = length {
            let opts = Opts { default: Some(Def::Num(cur)), length: true, ..Opts::default() };
            match c.number(c.t(&format!("boxjoint.ask.{key}")), opts).await? {
                Reply::Num(v) if v.is_finite() && v >= 0.0 && (v > 0.0 || key == "kerf") => match key {
                    "width" => s.width = v,
                    "depth" => s.depth = v,
                    "height" => s.height = v,
                    "thickness" => s.thickness = v,
                    "finger" => s.finger = v,
                    _ => s.kerf = v,
                },
                _ => c.print(&c.t("boxjoint.err.number")),
            }
        } else if o == "M" {
            s.inside = !s.inside;
            let v = c.t(if s.inside { "boxjoint.measure.inside" } else { "boxjoint.measure.outside" });
            c.print(&c.tv("boxjoint.now.measure", &[("v", v)]));
        } else if o == "FI" {
            let options = vec![own(&c, "L", "boxjoint.fit.loose"), own(&c, "S", "boxjoint.fit.snug"), own(&c, "T", "boxjoint.fit.tight")];
            let default = Some(Def::Str(first_letter(s.fit.key()).to_uppercase()));
            let v = kw(&c.keyword(c.t("boxjoint.ask.fit"), Opts { options, default, ..Opts::default() }).await?);
            match first_letter(&v).as_str() {
                "L" => s.fit = Fit::Loose,
                "S" => s.fit = Fit::Snug,
                "T" => s.fit = Fit::Tight,
                _ => {}
            }
        } else if o == "TY" {
            let options =
                vec![own(&c, "C", "boxjoint.kind.closed"), own(&c, "O", "boxjoint.kind.open"), own(&c, "S", "boxjoint.kind.sliding")];
            let default = Some(Def::Str(first_letter(s.kind.key()).to_uppercase()));
            let v = kw(&c.keyword(c.t("boxjoint.ask.kind"), Opts { options, default, ..Opts::default() }).await?);
            match first_letter(&v).as_str() {
                "C" => s.kind = Kind::Closed,
                "O" => s.kind = Kind::Open,
                "S" => s.kind = Kind::Sliding,
                _ => {}
            }
        }
    };
    c.preview(None);
    place_box(&c, &r, &s, at)?;
    c.st().memo.boxjoint = Some(Kept { mm, spec: s });
    let vars = [("n", r.panels.len().to_string()), ("width", num(r.outer.0)), ("depth", num(r.outer.1)), ("height", num(r.outer.2))];
    c.print(&c.tv("boxjoint.done", &vars));
    if s.kerf > 0.0 {
        c.print(&c.tv("boxjoint.kerf.warn", &[("kerf", num(s.kerf))]));
    }
    let hidden: Vec<&str> = {
        let d = c.doc();
        [CUT_LAYER, TEXT_LAYER].into_iter().filter(|n| d.layers.get(*n).is_some_and(|l| !l.on || l.frozen)).collect()
    };
    if !hidden.is_empty() {
        c.print(&c.tv("boxjoint.layer.hidden", &[("layers", hidden.join(", "))]));
    }
    Ok(())
}
