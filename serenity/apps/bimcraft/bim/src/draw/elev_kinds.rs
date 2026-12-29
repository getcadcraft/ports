//! elev-edit.js `readKinds(w)`: what a view needs beyond the snapshot's walls: beams, columns and stairs (with the plan outline of each stair).

use cc_io_ifc::model::Id;

use crate::api::R;
use crate::draw::levels::read_levels;
use crate::draw::model_beam_ops::{Beam, read_beams};
use crate::draw::model_columns::{Column, read_columns};
use crate::draw::resstair::{read_stairs, stair_height, stair_layout};
use crate::draw::writer::W;

/// A stair as a view picks it: `{ guid, storey, outline, height }` (the top from the level)
#[derive(Clone, Debug, PartialEq)]
pub struct KindStair {
    pub guid: String,
    pub storey: Option<Id>,
    pub outline: Vec<Vec<[f64; 2]>>,
    pub height: f64,
}
/// `readKinds`' answer
#[derive(Clone, Debug, Default)]
pub struct Kinds {
    pub beams: Vec<Beam>,
    pub columns: Vec<Column>,
    pub stairs: Vec<KindStair>,
}
/// `readKinds(w)`: a reader that fails leaves its list empty
pub fn read_kinds(w: &mut W<'_>) -> R<Kinds> {
    let levels = read_levels(w)?;
    let mut out =
        Kinds { beams: read_beams(w, None).unwrap_or_default(), columns: read_columns(w, None).unwrap_or_default(), stairs: Vec::new() };
    if let Ok(list) = read_stairs(w) {
        for st in list {
            let height = stair_height(&st, &levels).0;
            let outline = stair_layout(&st, height).map(|l| l.outline()).unwrap_or_default();
            out.stairs.push(KindStair { guid: st.guid.clone(), storey: st.storey, outline, height });
        }
    } else {
        out.stairs = Vec::new();
    }
    Ok(out)
}
