//! STEELMEMBER (SMEMBER) and PARTSLIST (PLIST) of the Standard tab (`stdlib.js` `installStandard`, CadCraft 0.17.0): the commands' prompts and
//! what they make. The section and part cards, the member solid and the parts list are in `stdlib_cards`, `stdlib_items` and `stdlib_parts`;
//! the panel (`lib.panel.std.parts`, the cards) is the shell's.
//!
//! ```text
//! STEELMEMBER  section size <last> → Start point [Column] → End point            (a beam, on the 3D tab's model)
//!                                  → Base point → Height                          (Column)
//! PARTSLIST    Top left corner → Text height <h>                                   (the list as lines and text)
//! ```

use std::rc::Rc;

use cc_cad::entity::{Entity, Geo, Line};
use cc_cad::js;
use cc_cad_geom::units::{format_length, units_of};
use cc_io_cad::m3dmodel as m3;
use serde_json::Value;

use crate::cmd::solid3d::{change3d, keep, see_tab};
use crate::engine::{Ctx, Opts, R, Reply};
use crate::input::Def;
use crate::stdlib_cards::{find_section, place_member};
use crate::stdlib_parts::{parts_list, parts_table};

/// The text of the typed answer (`String(answer ?? '').trim()`).
fn typed_text(r: &Reply) -> String {
    match r {
        Reply::Str(s) => js::trim(s).to_string(),
        Reply::Num(n) => js::num_to_string(*n),
        _ => String::new(),
    }
}

/// `len(c, v)`: a length in the drawing's own units and precision.
fn len(c: &Ctx, v: f64) -> String {
    let (code, prec) = units_of(Some(&c.doc().meta));
    format_length(v, f64::from(code), Some(&Value::from(prec)))
}

/// STEELMEMBER: a steel section as a solid, from point to point or as a column.
pub async fn steelmember(c: Ctx) -> R {
    let last = c.st().memo.steel_last.clone().unwrap_or_else(|| "W12x26".to_string());
    let typed = typed_text(&c.string(c.tv("std.member.size", &[("name", last.clone())]), Opts::default()).await?);
    let Some(sec) = find_section(if typed.is_empty() { &last } else { &typed }) else {
        c.print(&c.tv("std.member.unknown", &[("name", typed)]));
        return Ok(());
    };
    c.st().memo.steel_last = Some(sec.name.clone());
    if !c.doc().in_model() {
        c.print(&c.t("std.member.model_only"));
        return Ok(());
    }
    let first =
        c.point(c.t("std.member.start"), Opts { options: vec![c.opt("C", &c.t("std.member.opt.column"))], ..Opts::default() }).await?;
    let k = m3::k_of(&c.doc());
    let (m, length) = match first {
        Reply::Opt(o) if o == "C" => {
            let Reply::Point(b, _) = c.point(c.t("std.member.base"), Opts::default()).await? else { return Ok(()) };
            let Reply::Num(h) = c.distance(c.t("std.member.height"), Opts { base: Some(b), ..Opts::default() }).await? else {
                return Ok(());
            };
            if !(h > 0.0) {
                return Ok(());
            }
            let (m, _) = change3d(&c, "Member", |m| place_member(m, sec, None, [b.x, b.y], h, k, &|key, v| c.tv(key, v)))?;
            (m, h)
        }
        Reply::Point(a, _) => {
            c.preview(Some(Rc::new(move |_, cur| vec![Entity::new(Geo::Line(Line { x1: a.x, y1: a.y, x2: cur.x, y2: cur.y }))])));
            let b = c.point(c.t("std.member.end"), Opts { base: Some(a), ..Opts::default() }).await;
            c.preview(None);
            let Reply::Point(b, _) = b? else { return Ok(()) };
            let (m, _) = change3d(&c, "Member", |m| place_member(m, sec, Some([a.x, a.y]), [b.x, b.y], 0.0, k, &|key, v| c.tv(key, v)))?;
            (m, js::hypot(b.x - a.x, b.y - a.y))
        }
        _ => return Ok(()),
    };
    c.print(&format!("{}{}", c.tv("std.member.made", &[("name", sec.name.clone()), ("length", len(&c, length))]), see_tab(&c)));
    keep(&c, m);
    Ok(())
}

/// PARTSLIST: the parts of the drawing as a table of lines and text.
pub async fn partslist(c: Ctx) -> R {
    let rows = parts_list(&c.doc());
    if rows.is_empty() {
        c.print(&c.t("std.parts.none"));
        return Ok(());
    }
    let Reply::Point(at, _) = c.point(c.t("std.parts.corner"), Opts::default()).await? else { return Ok(()) };
    let h0 = {
        let h = c.doc().current.text_height;
        if h != 0.0 && h.is_finite() { h } else { 2.5 }
    };
    let ask = c.tv("std.parts.height", &[("h", len(&c, h0))]);
    let h = match c.distance(ask, Opts { base: Some(at), default: Some(Def::Num(h0)), none: true, ..Opts::default() }).await? {
        Reply::Num(h) => h,
        _ => 0.0,
    };
    let th = if h > 0.0 { h } else { h0 };
    let table = parts_table(&rows, at, th, &|k| c.t(k));
    c.change("PARTSLIST", |d| {
        for e in table {
            d.add(e)?;
        }
        Ok(())
    })?;
    c.print(&c.tv("std.parts.made", &[("n", rows.len().to_string())]));
    Ok(())
}
