//! WIPEOUT (`wipeout-cmd.js`, CadCraft 0.14.0, MW.337): a blank area marked to hide what is drawn under it. The rules
//! are [`cc_cad_geom::wipeout`].
//!
//! ```text
//! WIPEOUT (WIPE)   pick the corners (Enter closes it)
//!                  Polyline: turn a closed polyline into one (arcs become short straight sides; the polyline can be
//!                            erased)
//!                  Frames:   shown and plotted, shown but not plotted, hidden (the drawing's setting)
//! ```
//!
//! A wipeout is a closed polyline marked `wipeout`, so it moves, rotates, scales, mirrors, copies and erases like one
//! and its corners are its grips. The command makes the object and keeps the frame setting; painting the area in the
//! background colour over what is under it is the drawing code's part.
//!
//! 0.14.0's catalog writes each question's choices into its text ("… [Polyline/Frames]") and its prompt line drops
//! them for the list built from the options; the prompts here go through [`without_option_list`] for the same line.

use std::rc::Rc;

use cc_cad::entity::{Color, Entity, Geo, Poly, Vertex};
use cc_cad::js;
use cc_cad_geom::wipeout::{flatten, frame_mode, set_wipe_frame};
use cc_geom::P2;
use serde_json::Value;

use crate::cmd::draw::ent;
use crate::engine::{Ctx, Opts, R, Reply, doc_err};
use crate::input::{Def, without_option_list};

/// `kw(k, d)`: the option picked, a default given as text, else `d`.
fn kw(r: &Reply, d: &str) -> String {
    match r {
        Reply::Opt(k) if !k.is_empty() => k.clone(),
        Reply::Str(s) => s.clone(),
        _ => d.to_string(),
    }
}

/// `askFrames(c)`: the drawing's frame setting — Shown and plotted, Shown only, Hidden. Enter keeps what it is.
async fn ask_frames(c: &Ctx) -> R {
    let cur = match frame_mode(&c.doc()) {
        1 => "P",
        2 => "S",
        _ => "H",
    };
    let options = vec![c.opt("P", &c.t("wipeout.frames.P")), c.opt("S", &c.t("wipeout.frames.S")), c.opt("H", &c.t("wipeout.frames.H"))];
    let prompt = without_option_list(&c.tv("wipeout.frames.ask", &[("now", c.t(&format!("wipeout.frames.{cur}")))]));
    let r = c.keyword(prompt, Opts { options, default: Some(Def::Str(cur.into())), ..Opts::default() }).await?;
    let k = kw(&r, cur);
    let mode = match k.as_str() {
        "P" => 1,
        "S" => 2,
        "H" => 0,
        _ => return Ok(()),
    };
    let changed = set_wipe_frame(&mut c.sh().doc.borrow_mut(), mode, "WIPEOUT").map_err(doc_err)?;
    c.flush_notes();
    let said = if changed { "wipeout.frames.done" } else { "wipeout.frames.same" };
    c.print(&c.tv(said, &[("mode", c.t(&format!("wipeout.frames.{k}")))]));
    Ok(())
}

/// `make(c, pts, from)`: the wipeout with these corners — on the polyline's layer and in its colour when it comes from
/// one, else on the current layer, in the current colour, linetype and lineweight.
fn make(c: &Ctx, pts: &[P2], from: Option<&Entity>) -> Entity {
    let geo = Geo::Poly(Poly { pts: pts.iter().map(|p| Vertex::new(p.x, p.y, 0.0)).collect(), closed: Some(true) });
    let mut e = match from {
        Some(f) => Entity { layer: f.layer.clone(), color: Some(Color::or_null(&f.color)), ..Entity::new(geo) },
        None => ent(c, geo),
    };
    e.extra.insert("wipeout".into(), Value::Bool(true));
    e
}

/// Can this polyline become a wipeout? Not one already, on a layer that can be changed, three corners or more, and
/// closed (or ending where it starts).
fn closed_polyline(c: &Ctx, e: &Entity) -> bool {
    let Geo::Poly(pl) = &e.geo else { return false };
    if js::truthy(e.get("wipeout")) || !c.doc().editable(e) || pl.pts.len() < 3 {
        return false;
    }
    if pl.is_closed() {
        return true;
    }
    match (pl.pts.first(), pl.pts.last()) {
        (Some(a), Some(b)) => {
            let gap = js::hypot(a.x - b.x, a.y - b.y);
            gap <= 1e-9 || gap.is_nan() // the reference refuses only a gap that is more than 1e-9
        }
        _ => false,
    }
}

/// `fromPolyline(c)`: pick a closed polyline; it becomes a wipeout and is erased or kept. One undo step.
async fn from_polyline(c: &Ctx) -> R {
    loop {
        let Reply::Pick { id, .. } = c.entity(c.t("wipeout.pick"), Opts::default()).await? else { return Ok(()) };
        let Some(e) = c.doc().get(id).filter(|e| closed_polyline(c, e)).cloned() else {
            c.print(&c.t("wipeout.notclosed"));
            continue;
        };
        let Geo::Poly(pl) = &e.geo else { return Ok(()) };
        let options = vec![c.opt("Y", &c.t("opt.yes")), c.opt("N", &c.t("opt.no"))];
        let ask = without_option_list(&c.t("wipeout.erase"));
        let k = kw(&c.keyword(ask, Opts { options, default: Some(Def::Str("Y".into())), ..Opts::default() }).await?, "Y");
        let mut pts = flatten(&pl.pts, true);
        if !pl.is_closed() && pts.len() > 3 {
            pts.pop(); // an open polyline whose last point is its first
        }
        let n = pts.len();
        let made = make(c, &pts, Some(&e));
        c.change("WIPEOUT", |d| {
            d.add(made)?;
            if k == "Y" {
                d.remove(id)?;
            }
            Ok(())
        })?;
        c.print(&c.tv("wipeout.done", &[("n", n.to_string())]));
        return Ok(());
    }
}

pub async fn wipeout(c: Ctx) -> R {
    let mut pts: Vec<P2> = Vec::new();
    loop {
        let first = pts.is_empty();
        let snap = pts.clone();
        c.preview(Some(Rc::new(move |_, cur| {
            if snap.is_empty() {
                return Vec::new();
            }
            let closed = snap.len() >= 2;
            let v = snap.iter().chain(std::iter::once(&cur)).map(|p| Vertex::new(p.x, p.y, 0.0)).collect();
            vec![Entity::new(Geo::Poly(Poly { pts: v, closed: Some(closed) }))]
        })));
        let (prompt, options) = if first {
            (
                without_option_list(&c.t("wipeout.first")),
                vec![c.opt("P", &c.t("wipeout.opt.polyline")), c.opt("F", &c.t("wipeout.opt.frames"))],
            )
        } else {
            (c.t("wipeout.next"), Vec::new())
        };
        match c.point(prompt, Opts { none: !first, base: pts.last().copied(), options, ..Opts::default() }).await? {
            Reply::Null => break, // Enter: close it
            Reply::Opt(k) if k == "F" => return ask_frames(&c).await,
            Reply::Opt(k) if k == "P" => return from_polyline(&c).await,
            // (the same point twice is one corner)
            Reply::Point(p, _) if !pts.last().is_some_and(|l| js::hypot(p.x - l.x, p.y - l.y) < 1e-12) => pts.push(p),
            _ => {}
        }
    }
    if pts.len() < 3 {
        if !pts.is_empty() {
            c.print(&c.t("wipeout.few"));
        }
        return Ok(());
    }
    c.add(make(&c, &pts, None))?;
    c.print(&c.tv("wipeout.done", &[("n", pts.len().to_string())]));
    Ok(())
}
