//! scale-extra.js `scaleSizesIn`, the columns and beams half ("Scale sizes too", MW.1083, MW.1227): a plain section grows with the model, a
//! steel or drawn-profile one is kept as it is and counted. The walls half (tapers and scaled wall types) waits for updateWall / writeAssembly.

use std::collections::HashSet;

use crate::api::R;
use crate::draw::model_beam_ops::{read_beams, remake_beam};
use crate::draw::model_columns::{read_columns, remake_column};
use crate::draw::writer::W;

fn t1(v: f64) -> f64 {
    crate::js::round(v * 10.0) / 10.0
}
/// `scaleSizesIn(w, targets, k, report)` for columns and beams → how many were kept (`report.kept`)
pub fn scale_member_sizes_in(w: &mut W<'_>, targets: &[String], k: f64) -> R<usize> {
    let set: HashSet<&str> = targets.iter().map(String::as_str).collect();
    let mut kept = 0;
    for c in read_columns(w, None)? {
        if !c.guid.as_deref().is_some_and(|g| set.contains(g)) {
            continue;
        }
        if c.shape == "steel" || c.shape == "profile" {
            kept += 1;
        } else {
            let mut n = c.clone();
            n.width = t1(c.width * k);
            n.depth = t1(c.depth * k);
            remake_column(w, &n)?;
        }
    }
    for b in read_beams(w, None)? {
        if !b.guid.as_deref().is_some_and(|g| set.contains(g)) {
            continue;
        }
        if b.shape == "steel" || b.shape == "profile" {
            kept += 1;
        } else {
            let mut n = b.clone();
            n.width = t1(b.width * k);
            n.depth = t1(b.depth * k);
            n.end_rise = t1(if b.end_rise.is_nan() { 0.0 } else { b.end_rise } * k);
            for o in &mut n.blockouts {
                for v in [&mut o.along, &mut o.length, &mut o.width, &mut o.depth, &mut o.across, &mut o.down] {
                    *v = t1(*v * k);
                }
            }
            remake_beam(w, &n)?;
        }
    }
    Ok(kept)
}
