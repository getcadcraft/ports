//! purlin.js, where a tube or channel rests on a beam: `purlinCrossings`, `freeCrossings`, `similarCrossings` (a connection is
//! `{ type: 'purlin', purlin, support }`: the place follows from the two members). The cleat itself (`buildPurlinCleat`) is a connection generator and
//! is `conn_build::build_purlin_cleat`.

use crate::geom::{Frame, V3, dot, frame, mul, sub, to_world, voff_for};
use crate::profiles::{P, get_profile_str};
use crate::state::Mem;
use serde_json::Value;
use std::collections::HashSet;

/// held higher than REST over the beam it does not rest on it; offered a cleat only up to FIND (a stair's tread is no purlin)
const REST: f64 = 50.0;
const FIND: f64 = 10.0;

/// A beam as the crossing looks at it.
struct Beam {
    id: String,
    profile: P,
    frame: Frame,
    voff: f64,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}

/// Where P passes over S: `s` along P and `k` along S, the point `q` on P's line over S, `up`, the gap between them and how far P's section is from
/// standing square on S (`turn`).
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub s: f64,
    pub k: f64,
    pub q: V3,
    pub up: V3,
    pub gap: f64,
    pub turn: f64,
}

/// A beam as `crossing` reads it: its section, its frame and where the section sits on the line.
pub struct Over<'a> {
    pub profile: &'a P,
    pub frame: &'a Frame,
    pub voff: f64,
}

/// `crossing(P, S)`: where P passes over S, or none.
pub fn crossing_of(p: &Over, s: &Over) -> Option<Crossing> {
    let up = if s.frame.v[2] >= 0.0 { s.frame.v } else { mul(s.frame.v, -1.0) };
    let den = dot(p.frame.x, s.frame.u);
    if up[2] < 0.7 || den.abs() < 0.5 {
        return None;
    }
    let along = dot(sub(s.frame.o, p.frame.o), s.frame.u) / den;
    if along < -1.0 || along > p.frame.len + 1.0 {
        return None;
    }
    let q = to_world(p.frame, along, 0.0, 0.0, p.voff);
    let rel = sub(q, s.frame.o);
    let k = dot(rel, s.frame.x);
    if k < -1.0 || k > s.frame.len + 1.0 {
        return None;
    }
    let turn = f64::atan2(-dot(up, p.frame.u), dot(up, p.frame.v)) * 180.0 / std::f64::consts::PI;
    let off = if turn > 90.0 {
        turn - 180.0
    } else if turn < -90.0 {
        turn + 180.0
    } else {
        turn
    };
    // measured as if it stood square, so one still to be turned to the slope is found and told so
    let across = if off.abs() > 45.0 { p.profile.width } else { p.profile.depth };
    let gap = dot(rel, up) - crate::js::sign(dot(s.frame.v, up)) * s.voff - s.profile.depth / 2.0 - across / 2.0;
    if gap < -1.5 || gap > REST {
        return None;
    }
    Some(Crossing { s: along, k, q, up, gap, turn: off })
}
fn crossing(p: &Beam, s: &Beam) -> Option<Crossing> {
    crossing_of(&Over { profile: &p.profile, frame: &p.frame, voff: p.voff }, &Over { profile: &s.profile, frame: &s.frame, voff: s.voff })
}

/// What `purlinCrossings` gives: a purlin resting on a support.
#[derive(Clone, Debug, PartialEq)]
pub struct PurlinCrossing {
    pub purlin: String,
    pub support: String,
    pub gap: f64,
}

/// `purlinCrossings(state, ids)`: where a tube or channel rests on a beam (`ids`: only those members).
pub fn purlin_crossings(ms: &[Mem], custom: &[Value], ids: Option<&[String]>) -> Vec<PurlinCrossing> {
    let mut on: Vec<Beam> = Vec::new();
    let mut under: Vec<Beam> = Vec::new();
    for m in ms {
        if m.kind != "beam" {
            continue;
        }
        let Some(profile) = get_profile_str(&m.profile, custom) else { continue };
        let mk = |profile: P| Beam {
            id: m.id.clone(),
            frame: frame(m.start, m.end, m.rotation),
            voff: voff_for(&m.position, profile.depth),
            x0: crate::js::min(m.start[0], m.end[0]) - 5.0,
            x1: crate::js::max(m.start[0], m.end[0]) + 5.0,
            y0: crate::js::min(m.start[1], m.end[1]) - 5.0,
            y1: crate::js::max(m.start[1], m.end[1]) + 5.0,
            profile,
        };
        let kind = profile.kind.clone();
        if kind == "RHS" || kind == "C" {
            on.push(mk(profile.clone()));
        }
        if kind == "I" || kind == "RHS" || kind == "C" {
            under.push(mk(profile));
        }
    }
    let mut out = Vec::new();
    for p in &on {
        for s in &under {
            let same = std::ptr::eq(p, s);
            if same
                || p.x0 > s.x1
                || p.x1 < s.x0
                || p.y0 > s.y1
                || p.y1 < s.y0
                || ids.is_some_and(|ids| !ids.contains(&p.id) && !ids.contains(&s.id))
            {
                continue;
            }
            if let Some(c) = crossing(p, s).filter(|c| c.gap <= FIND) {
                out.push(PurlinCrossing { purlin: p.id.clone(), support: s.id.clone(), gap: c.gap });
            }
        }
    }
    out
}

/// `freeCrossings(state, ids)`: those with no cleat yet. `cleats`: the (purlin, support) of the model's purlin connections.
pub fn free_crossings(ms: &[Mem], custom: &[Value], cleats: &[(String, String)], ids: Option<&[String]>) -> Vec<PurlinCrossing> {
    let taken: HashSet<String> = cleats.iter().map(|(p, s)| format!("{p}|{s}")).collect();
    purlin_crossings(ms, custom, ids).into_iter().filter(|j| !taken.contains(&format!("{}|{}", j.purlin, j.support))).collect()
}

/// `similarCrossings(state, conn)`: free crossings of the same two sections as the given cleat's.
pub fn similar_crossings(ms: &[Mem], custom: &[Value], cleats: &[(String, String)], purlin: &str, support: &str) -> Vec<PurlinCrossing> {
    let name = |id: &str| ms.iter().find(|m| m.id == id).map_or_else(|| "undefined".to_string(), |m| crate::js::upper(&m.profile));
    let key = |p: &str, s: &str| format!("{}|{}", name(p), name(s));
    let k = key(purlin, support);
    free_crossings(ms, custom, cleats, None).into_iter().filter(|j| key(&j.purlin, &j.support) == k).collect()
}
