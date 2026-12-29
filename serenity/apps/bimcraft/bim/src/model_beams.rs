//! model-beams.js (the pure parts): the true length of a sloped beam, the points of a curved beam's axis, the cut-piece text
//! the file keeps, the project's beam-cut switch and the storey a beam-system part sits on.
//!
//! NOT here: everything that reads or writes the model (`readBeams`, `writeBeam`, `changeBeam`, `syncBeams`, `columnsAt` …): those
//! run on the IFC editor and the column / blockout / section modules of the host (model-ops, model-columns, struct-types,
//! beam-blockouts), none of which is in this crate.

use std::collections::HashMap;

use serde_json::Value as J;

use crate::draw::wall_outlines::{arc_of, arc_points};
use crate::draw::writer::round6;
use crate::js;
use crate::jsv::{get, num, sval};

/// `beamTrueLen(len, rise)`: the length along the slope.
pub fn beam_true_len(len: f64, rise: f64) -> f64 {
    cc_io_ifc::jsmath::hypot2(len, if rise != 0.0 && !rise.is_nan() { rise } else { 0.0 })
}
/// `beamArcPoints(a, b, bulge)`: the axis of a curved beam, at most 4° and 0.5 mm of chord error apart (a straight one: its two ends).
pub fn beam_arc_points(a: [f64; 2], b: [f64; 2], bulge: f64) -> Vec<[f64; 2]> {
    let Some(k) = arc_of(a, b, bulge) else { return vec![a, b] };
    let step = js::min(4.0 * std::f64::consts::PI / 180.0, 2.0 * js::max(0.0, 1.0 - 0.5 / k.r).acos());
    let mut out = vec![a];
    out.extend(arc_points(a, b, bulge, js::max(step, 1e-4)));
    out.push(b);
    out
}
/// `isCut(pieces, len)`: false when the one piece is the whole beam.
pub fn is_cut(pieces: &[[f64; 2]], len: f64) -> bool {
    !(pieces.len() == 1 && pieces[0][0] < 0.5 && (pieces[0][1] - len).abs() < 0.5)
}
/// `piecesText(w, pieces, len)`: "from:length;…" in file units (`u` = mm → file units), empty when the beam is whole.
pub fn pieces_text(u: &dyn Fn(f64) -> f64, pieces: &[[f64; 2]], len: f64) -> String {
    if !is_cut(pieces, len) {
        return String::new();
    }
    pieces.iter().map(|p| format!("{}:{}", js::num_str(round6(u(p[0]))), js::num_str(round6(u(p[1]))))).collect::<Vec<_>>().join(";")
}
fn is_true(v: Option<&J>) -> bool {
    match v {
        Some(J::Bool(b)) => *b,
        None | Some(J::Null) => false,
        Some(x) => {
            let s = sval(Some(x)).to_lowercase();
            matches!(s.as_str(), "t" | ".t" | "t." | ".t." | "true")
        }
    }
}
/// `readBeamCuts(w)`: `{ cut, gap }` from the project's CadCraft_BeamCuts (`ps`, None when it has none) and the file's mm per unit.
pub fn read_beam_cuts(ps: Option<&J>, unit_mm: f64) -> (bool, f64) {
    match ps {
        None => (false, 0.0),
        Some(p) => {
            let g = num(get(p, "Gap"));
            let g = if g.is_nan() { 0.0 } else { g };
            (is_true(get(p, "Cut")), js::max(0.0, g * unit_mm))
        }
    }
}
/// `partStoreys(w, so)`: the storey of each part of an assembly: the storey of the assembly that aggregates it.
/// `rels` = (relating object id, related ids) for each IfcRelAggregates; `so` = storey of each placed product.
pub fn part_storeys(rels: &[(i64, Vec<i64>)], so: &HashMap<i64, i64>) -> HashMap<i64, i64> {
    let mut m = HashMap::new();
    for (rel, parts) in rels {
        if let Some(st) = so.get(rel) {
            for p in parts {
                m.insert(*p, *st);
            }
        }
    }
    m
}
