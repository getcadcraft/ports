//! TCIRCLE (`tcircle-cmd.js`, CadCraft 0.14.0, MW.163): a circle, slot or rectangle round each chosen text. The frames
//! are [`cc_cad_geom::tcircle`].
//!
//! ```text
//! TCIRCLE  select texts → offset factor (0 to 5, the gap as a share of the text height) → [Circles / Slots /
//!          Rectangles] → [Variable / Constant] size → (Constant slots and rectangles: hold [Width / Height / Both])
//! ```
//!
//! The frames are plain circles and closed polylines on their text's layer, color ByLayer, made in one undo step; they
//! do not follow the text. The offset factor typed last is the default the next time (`engine.lastTcircleOffset`).

use cc_cad::entity::{Entity, Geo};
use cc_cad_geom::tcircle::{FrameOpts, Hold, Shape, TCIRCLE_OFFSET, framable, frames_for};

use crate::engine::{Ctx, Opts, R, Reply};
use crate::input::{Def, Opt};

/// `choose(c, prompt, options, def)`: the key of the option taken, or the default's.
async fn choose(c: &Ctx, prompt: String, options: Vec<Opt>, def: &str) -> R<String> {
    Ok(match c.keyword(prompt, Opts { options, default: Some(Def::Str(def.into())), ..Opts::default() }).await? {
        Reply::Opt(k) | Reply::Str(k) => k,
        _ => String::new(),
    })
}

/// `TCIRCLE`.
pub async fn tcircle(c: Ctx) -> R {
    let set = c.select(Some(c.t("tcircle.select")), false).await?;
    let picked: Vec<Entity> = {
        let d = c.doc();
        set.0.iter().filter_map(|id| d.get(*id).cloned()).collect()
    };
    if picked.is_empty() {
        c.print(&c.t("tcircle.none"));
        return Ok(());
    }
    let texts: Vec<Entity> = picked.iter().filter(|e| framable(e)).cloned().collect();
    let other = picked.iter().filter(|e| e.typ() != "text").count();
    let in_block = picked.iter().any(|e| matches!(e.geo, Geo::Insert(_)));
    let empty = picked.len().saturating_sub(texts.len()).saturating_sub(other);
    let skipped = || {
        if other > 0 {
            c.print(&c.tv("tcircle.nottext", &[("n", other.to_string())]));
        }
        if in_block {
            c.print(&c.t("tcircle.inblock"));
        }
        if empty > 0 {
            c.print(&c.tv("tcircle.empty", &[("n", empty.to_string())]));
        }
    };
    if texts.is_empty() {
        skipped();
        c.print(&c.t("tcircle.none"));
        return Ok(());
    }
    let factor = loop {
        let default = c.st().memo.tcircle_offset.unwrap_or(TCIRCLE_OFFSET);
        match c.number(c.t("tcircle.offset"), Opts { default: Some(Def::Num(default)), ..Opts::default() }).await? {
            Reply::Num(f) if (0.0..=5.0).contains(&f) => break f,
            Reply::Num(_) => c.print(&c.t("tcircle.badoffset")),
            _ => return Ok(()),
        }
    };
    c.st().memo.tcircle_offset = Some(factor);
    let shapes = vec![c.opt("C", "Circles"), c.opt("S", "Slots"), c.opt("R", "Rectangles")];
    let Some(shape) = Shape::from_key(&choose(&c, c.t("tcircle.shape"), shapes, "C").await?) else { return Ok(()) };
    let sizes = vec![c.opt("V", "Variable"), c.opt("C", "Constant")];
    let size = choose(&c, c.t("tcircle.size"), sizes, "V").await?;
    if size.is_empty() {
        return Ok(());
    }
    let constant = size == "C";
    let mut hold = Hold::Both;
    if constant && shape != Shape::Circle {
        let holds = vec![c.opt("W", "Width"), c.opt("H", "Height"), c.opt("B", "Both")];
        let Some(h) = Hold::from_key(&choose(&c, c.t("tcircle.hold"), holds, "B").await?) else { return Ok(()) };
        hold = h;
    }
    let frames = frames_for(&texts, FrameOpts { factor, shape, constant, hold });
    let n = frames.len();
    c.change("TCIRCLE", |d| {
        for f in frames {
            d.add_id(f)?;
        }
        Ok(())
    })?;
    c.print(&c.tv("tcircle.done", &[("n", n.to_string())]));
    skipped();
    Ok(())
}
