//! wall-shape.js (BimCraft 0.17.0), what a wall's top and base can attach to: `attachChoices` (every roof, floor and ceiling with the
//! words that name it) and the surface readers that follow it.

use crate::api::R;
use crate::draw::levels::read_levels;
use crate::draw::slabs::read_derived;
use crate::draw::tr::t0;
use crate::draw::writer::W;

/// One thing a wall can attach to: `{ guid, kind, label, top, base }`.
#[derive(Clone, Debug, PartialEq)]
pub struct AttachChoice {
    pub guid: String,
    pub kind: &'static str,
    pub label: String,
    pub top: bool,
    pub base: bool,
}

/// `attachChoices(w, wall)`: the roofs (top only), floors and ceilings (top and base) of the model.
pub fn attach_choices(w: &mut W<'_>) -> R<Vec<AttachChoice>> {
    let d = read_derived(w)?;
    let levels = read_levels(w)?;
    let name =
        |id: Option<cc_io_ifc::model::Id>| id.and_then(|i| levels.iter().find(|l| l.id == i)).map(|l| l.name.clone()).unwrap_or_default();
    let mut out = Vec::new();
    for r in &d.roofs {
        let lv = levels.iter().find(|l| l.guid.as_deref() == Some(r.walls.as_str())).map(|l| l.id);
        out.push(AttachChoice {
            guid: r.guid.clone(),
            kind: "roof",
            label: format!("{} ({})", t0("model.roof"), name(lv)),
            top: true,
            base: false,
        });
    }
    for f in &d.floors {
        let k = if f.kind.is_empty() { "wood" } else { f.kind.as_str() };
        out.push(AttachChoice {
            guid: f.guid.clone(),
            kind: "floor",
            label: format!("{} ({})", t0(&format!("model.floor.{k}")), name(f.storey)),
            top: true,
            base: true,
        });
    }
    for c in &d.ceilings {
        out.push(AttachChoice {
            guid: c.guid.clone(),
            kind: "ceiling",
            label: format!("{} ({})", t0("model.ceiling"), name(c.storey)),
            top: true,
            base: true,
        });
    }
    Ok(out)
}
