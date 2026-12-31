//! shapes-shelf-cut.js (0.16 MW.1718) — Shapes shelf pieces that cut. `markCutter` makes a placed cutter a hole, by the same
//! mark as the Beginner style's holes; `cutSplit` says when Group on some placements should cut.
//!
//! The shelf catalog's `cutter` flag (`addPiece(.., cutter)` in shapes-shelf.js): only the two pieces made to cut with, the
//! stud holes and the brick underside. A definition's recipe record (`def.shape`, `{id, sizes, sig}`) is not kept by
//! [`crate::def::Def`], so the functions that read it take the lookup as an argument.

use crate::beginner::{set_hole, solids_and_holes};
use crate::def::Def;
use crate::error::Res;
use crate::model::Model;

/// The shelf ids flagged `cutter: true` in the catalog.
pub const CUTTERS: [&str; 2] = ["studHoles", "studUnder"];

/// `isCutter(id)`: is this shelf shape a piece to cut with?
pub fn is_cutter(id: &str) -> bool {
    CUTTERS.contains(&id)
}

/// `markCutter(m, ctxDef, iid, id)`: a placed cutter (shape `id`) is a hole; other shapes are left alone.
pub fn mark_cutter(m: &mut Model, ctx: &str, iid: f64, id: &str) -> Res<()> {
    if is_cutter(id) {
        set_hole(m, ctx, &[iid], true)?;
    }
    Ok(())
}

/// `cutSplit(model, ctxDef, iids)`: `(solids, holes)` when Group on these placements should cut (a shelf cutter and something
/// else to cut it from), else `None`. `shape_id` is `def.shape?.id` of a definition.
pub fn cut_split(model: &Model, ctx: &str, iids: &[f64], shape_id: impl Fn(&Def) -> Option<String>) -> Option<(Vec<f64>, Vec<f64>)> {
    let (solids, holes) = solids_and_holes(model, ctx, iids);
    let shelf = holes.iter().any(|&iid| {
        model
            .defs
            .get(ctx)
            .and_then(|c| c.insts.get(iid))
            .and_then(|i| model.defs.get(&i.def))
            .and_then(&shape_id)
            .is_some_and(|id| is_cutter(&id))
    });
    (shelf && !solids.is_empty()).then_some((solids, holes))
}
