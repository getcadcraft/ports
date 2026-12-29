//! blockparams.js (CadCraft 0.17.0): what a reference of a block with parameters shows: [`bp_parts`] (the visibility states, then the
//! actions), [`default_parts`], [`states_for`], [`ref_choices`] (the rows a list grip opens) and [`bp_insert_matrix`] (the matrix of a
//! reference, with the engine's own trig). The record, the cleaning and the edits are in `cc_cad::blockparams`; the actions are in
//! `blockparams.rs`. The JS keeps a per-block memo of the parts a reference shows: not kept here (same objects, recomputed).

use crate::blockparams::apply_acts;
use crate::geom::M;
use crate::jsmath::JsMath;
use cc_cad::blockparams::{self as B, BlockParams, Edit, Grip, RefBp};
use cc_cad::doc::Block;
use cc_cad::entity::{Entity, Insert};
use cc_cad::expr::format_number;

/// `[sin x, cos x]` as paramblock.js `sinCos` answers: NaN for anything past ±1e5.
fn sin_cos(x: f64) -> (f64, f64) {
    if !(x.abs() <= 1e5) {
        return (f64::NAN, f64::NAN);
    }
    (x.jsin(), x.jcos())
}

/// `bpInsertMatrix(e, blk)`: the reference's matrix, the same bits on every engine.
pub fn bp_insert_matrix(e: &Insert, blk: &Block) -> M {
    let b = blk.base;
    let (sn, c) = sin_cos(cc_cad::js::or(e.rot, 0.0));
    let (sx, sy) = (e.sx.unwrap_or(1.0), e.sy.unwrap_or(1.0));
    let (a, bb, cc, d) = (c * sx, sn * sx, -sn * sy, c * sy);
    [a, bb, cc, d, e.x - a * b.x - cc * b.y, e.y - bb * b.x - d * b.y]
}

fn bpk_of(e: &Entity) -> Option<i64> {
    let f = e.extra.get("bpk")?.as_f64()?;
    (f.fract() == 0.0 && f.abs() < 9e15).then_some(f as i64)
}

/// `bpParts(blk, ref)`: the objects of a block one reference shows (the block's own list when nothing is hidden or changed).
pub fn bp_parts(blk: &Block, reference: Option<&RefBp>) -> Vec<Entity> {
    let Some(bp) = &blk.bp else { return blk.entities.to_vec() };
    if bp.vis.is_empty() && bp.acts.is_empty() {
        return blk.entities.to_vec();
    }
    let r = B::resolve_bp(bp, reference);
    let mut parts: Vec<Entity> = if r.hidden.is_empty() {
        blk.entities.to_vec()
    } else {
        blk.entities.iter().filter(|e| !bpk_of(e).is_some_and(|k| r.is_hidden(k))).cloned().collect()
    };
    if !bp.acts.is_empty() {
        let ev = B::eval_params(bp, reference);
        parts = apply_acts(bp, &parts, &ev).parts;
    }
    parts
}
/// `defaultParts(blk)`: the objects shown in the default state of every visibility parameter.
pub fn default_parts(blk: &Block) -> Vec<Entity> {
    match &blk.bp {
        Some(bp) if !bp.vis.is_empty() || !bp.acts.is_empty() => bp_parts(blk, None),
        _ => blk.entities.to_vec(),
    }
}

/// One state a visibility parameter offers.
#[derive(Clone, Debug, PartialEq)]
pub struct StateRow {
    pub name: String,
    pub current: bool,
    pub when: Option<f64>,
}
/// `statesFor(bp, visName, ref)`: the state names a visibility parameter offers, with the one a reference shows now.
pub fn states_for(bp: &BlockParams, vis_name: &str, reference: Option<&RefBp>) -> Vec<StateRow> {
    let Some(v) = bp.vis.iter().find(|v| v.name == vis_name) else { return Vec::new() };
    let r = B::resolve_bp(bp, reference);
    let cur = r.state(vis_name);
    v.states
        .iter()
        .map(|s| StateRow { name: s.name.clone(), current: Some(s.name.as_str()) == cur, when: s.when.filter(|w| w.is_finite()) })
        .collect()
}

/// What picking a row of a list grip does.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Table { table: String, row: String },
    State { vis: String, state: String },
    Value { param: String, text: String },
}
impl Pick {
    /// The row's `pick()`: the reference's new record.
    pub fn apply(&self, reference: Option<&RefBp>, bp: &BlockParams) -> Edit<Option<RefBp>> {
        match self {
            Pick::Table { table, row } => B::ref_set_table(reference, bp, table, row),
            Pick::State { vis, state } => B::ref_set_state(reference, bp, vis, state),
            Pick::Value { param, text } => B::ref_set_value(reference, bp, param, text),
        }
    }
}
/// One row of a list grip.
#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceRow {
    pub name: String,
    pub current: bool,
    pub pick: Pick,
}
/// The list a list grip opens.
#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub title: String,
    pub rows: Vec<ChoiceRow>,
}
fn set(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|s| !s.is_empty())
}
/// `refChoices(bp, ref, g)`: the list a list grip opens: a size table's rows, a visibility parameter's states or a parameter's values.
pub fn ref_choices(bp: &BlockParams, reference: Option<&RefBp>, g: &Grip) -> Option<Choices> {
    let r = B::resolve_bp(bp, reference);
    if let Some(t) = set(&g.table) {
        let tb = bp.tables.iter().find(|x| x.name == t)?;
        let ev = B::eval_params(bp, reference);
        let cur = B::table_row(tb, &ev).map(|row| row.name.clone());
        return Some(Choices {
            title: tb.name.clone(),
            rows: tb
                .rows
                .iter()
                .map(|row| ChoiceRow {
                    name: row.name.clone(),
                    current: Some(&row.name) == cur.as_ref(),
                    pick: Pick::Table { table: tb.name.clone(), row: row.name.clone() },
                })
                .collect(),
        });
    }
    if let Some(v) = set(&g.vis) {
        let v = bp.vis.iter().find(|x| x.name == v)?;
        return Some(Choices {
            title: v.name.clone(),
            rows: states_for(bp, &v.name, reference)
                .into_iter()
                .map(|s| ChoiceRow { pick: Pick::State { vis: v.name.clone(), state: s.name.clone() }, name: s.name, current: s.current })
                .collect(),
        });
    }
    let p = bp.params.iter().find(|x| Some(x.name.as_str()) == g.param.as_deref())?;
    let cur = r.value(&p.name);
    let list = p.list.clone().unwrap_or_default();
    Some(Choices {
        title: p.name.clone(),
        rows: list
            .into_iter()
            .map(|v| {
                let name = format_number(v);
                ChoiceRow {
                    current: cur.is_some_and(|c| c.is_finite() && (v - c).abs() < 1e-9),
                    pick: Pick::Value { param: p.name.clone(), text: name.clone() },
                    name,
                }
            })
            .collect(),
    })
}

/// `literal0(src)`: a formula that is a plain number → the number, else None (a worked-out parameter).
pub fn literal0(src: &str) -> Option<f64> {
    cc_cad::expr::literal(src)
}
