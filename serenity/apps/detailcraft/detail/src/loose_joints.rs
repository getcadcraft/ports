//! loose-joints.js — the joints made with bolts put in one by one (or that came in with an IFC file), which no connection owns:
//! `loose_joints(built, marks)`. A joint is the two assemblies (or more) that loose bolts standing together go through: its main parts
//! (the one that carries first of each assembly), the attached parts the bolts go through (`plates`) and the bolts with the grip they have
//! in the model. Anchor rods are on the anchor bolt plan, and bolts that stay within one assembly are put in at the shop: neither is here.
//! Parts are indices into `Built::parts`.

use crate::build::{Built, Part};
use crate::connections::Bolt;
use crate::geom::{V3, add, dot, mul, norm, sub, to_world};
use crate::js::utf16_cmp;
use crate::marks::Marks;
use crate::solidview::{Solid, part_solid};
use std::collections::{HashMap, HashSet};

/// farther apart than this, two bolts are two joints
pub const REACH: f64 = 350.0;
const CELL: f64 = 1000.0;
/// no real model spans this many cells along an axis; a hostile bolt length must not loop for ever
const CELLS_MAX: i64 = 4096;

/// `{ type: 'bolted', id, parts, plates, bolts }`
#[derive(Clone, Debug)]
pub struct LooseJoint {
    pub id: String,
    pub parts: Vec<usize>,
    pub plates: Vec<usize>,
    pub bolts: Vec<Bolt>,
}

/// The runs of a bolt from p along z, `max` long, inside a solid: `[[in, out] …]`, mm from p. A head drawn a little inside the steel still counts.
pub fn runs(solid: &Solid, p: V3, z: V3, max: f64) -> Vec<[f64; 2]> {
    let mut t: Vec<f64> = Vec::new();
    for f in &solid.faces {
        let c = dot(f.n, z);
        if c.abs() < 1e-6 {
            continue;
        }
        let s = (f.d - dot(f.n, p)) / c;
        let q = add(p, mul(z, s));
        let mut k = [0usize, 1, 2];
        k.sort_by(|&a, &b| f.n[a].abs().partial_cmp(&f.n[b].abs()).unwrap_or(std::cmp::Ordering::Equal));
        let (i, j) = (k[0], k[1]);
        let mut on = false;
        for l in &f.loops {
            let mut b = l.len().wrapping_sub(1);
            for a in 0..l.len() {
                let (la, lb) = (l[a], l[b]);
                if (la[j] > q[j]) != (lb[j] > q[j]) && q[i] < (lb[i] - la[i]) * (q[j] - la[j]) / (lb[j] - la[j]) + la[i] {
                    on = !on;
                }
                b = a;
            }
        }
        if on {
            t.push(s);
        }
    }
    t.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < t.len() {
        if t[i + 1] - t[i] > 0.5 && t[i + 1] > 0.5 && t[i] < max - 0.5 {
            out.push([t[i], t[i + 1]]);
        }
        i += 2;
    }
    out
}

/// Does a part have a hole on the bolt's line?
pub fn hole_at(p: &Part, head: V3, z: V3) -> bool {
    let depth = p.profile.depth;
    p.holes.iter().any(|h| {
        let web = h.face.as_str() == "web";
        let u = if web { 0.0 } else { h.y };
        let v = if web {
            h.y
        } else {
            match h.face.as_str() {
                "top" => depth / 2.0,
                "bottom" => -depth / 2.0,
                _ => 0.0,
            }
        };
        if let Some(c) = &p.shaped.curve {
            let end_x = |e: &str, u: f64, v: f64| p.end_x(e, u, v);
            let s = crate::curve::rolled_point(c, &p.frame, p.voff, &end_x, h.x, u, v);
            let q = sub(s, head);
            let r = sub(q, mul(z, dot(q, z)));
            return (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt() < h.d / 2.0;
        }
        let c = to_world(&p.frame, h.x, u, v, p.voff);
        let n = if web { p.frame.u } else { p.frame.v };
        if dot(n, z).abs() < 0.98 {
            return false;
        }
        let q = sub(c, head);
        let r = sub(q, mul(z, dot(q, z)));
        (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt() < h.d / 2.0 + h.slot.map_or(0.0, |s| s.run)
    })
}

fn rank(p: &Part) -> i32 {
    match p.kind.as_str() {
        "column" => 0,
        "beam" => 1,
        "brace" => 2,
        _ => 3,
    }
}

fn cell(v: f64) -> i64 {
    (v / CELL).floor().clamp(-1e9, 1e9) as i64
}

struct Entry {
    p: usize,
    lo: [f64; 3],
    hi: [f64; 3],
}

struct Hit {
    bolt: Bolt,
    parts: Vec<usize>,
}

/// `looseJoints(built, marks)`
pub fn loose_joints(built: &Built, marks: &Marks) -> Vec<LooseJoint> {
    let loose: Vec<&Bolt> =
        built.bolts.iter().filter(|b| b.loose.as_deref().is_some_and(|s| !s.is_empty()) && b.kind != "ANCHORBOLT").collect();
    if loose.is_empty() {
        return Vec::new();
    }
    // the parts near each bolt: boxes in a coarse grid, so a big model does not try every part for every bolt
    let mut cells: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut entries: Vec<Option<Entry>> = Vec::new();
    let mut solids: Vec<Solid> = Vec::new();
    for (pi, p) in built.parts.iter().enumerate() {
        let mut whole = p.clone();
        whole.holes = Vec::new(); // the bolt's own hole would let it pass without touching
        let s = part_solid(&whole);
        let pts: Vec<V3> = s.faces.iter().flat_map(|f| f.loops.first().cloned().unwrap_or_default()).collect();
        solids.push(s);
        if pts.is_empty() {
            entries.push(None);
            continue;
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for q in &pts {
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        let lo = lo.map(|v| v - 2.0);
        let hi = hi.map(|v| v + 2.0);
        let ei = entries.len();
        let (x0, x1, y0, y1, z0, z1) = (cell(lo[0]), cell(hi[0]), cell(lo[1]), cell(hi[1]), cell(lo[2]), cell(hi[2]));
        if x1 - x0 < CELLS_MAX && y1 - y0 < CELLS_MAX && z1 - z0 < CELLS_MAX {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        cells.entry((x, y, z)).or_default().push(ei);
                    }
                }
            }
        }
        entries.push(Some(Entry { p: pi, lo, hi }));
    }
    let near = |a: V3, b: V3| -> Vec<usize> {
        let lo = [0, 1, 2].map(|k| a[k].min(b[k]));
        let hi = [0, 1, 2].map(|k| a[k].max(b[k]));
        let mut out: Vec<usize> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        let (x0, x1, y0, y1, z0, z1) = (cell(lo[0]), cell(hi[0]), cell(lo[1]), cell(hi[1]), cell(lo[2]), cell(hi[2]));
        if x1 - x0 >= CELLS_MAX || y1 - y0 >= CELLS_MAX || z1 - z0 >= CELLS_MAX {
            return out;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    for &ei in cells.get(&(x, y, z)).map(Vec::as_slice).unwrap_or(&[]) {
                        if let Some(Some(e)) = entries.get(ei)
                            && (0..3).all(|k| e.lo[k] <= hi[k] && e.hi[k] >= lo[k])
                            && seen.insert(e.p)
                        {
                            out.push(e.p);
                        }
                    }
                }
            }
        }
        out
    };
    let asm_of = |p: &Part| marks.asm_of(&p.id).unwrap_or(&p.id).to_string();
    // the assemblies joined → their bolts
    let mut by: Vec<(String, Vec<Hit>)> = Vec::new();
    let mut by_ix: HashMap<String, usize> = HashMap::new();
    for b in loose {
        let z = norm(b.axis);
        let mut through: Vec<(usize, Vec<[f64; 2]>)> = Vec::new();
        for pi in near(b.head, add(b.head, mul(z, b.length))) {
            let r = runs(&solids[pi], b.head, z, b.length);
            if !r.is_empty() {
                through.push((pi, r));
            }
        }
        // what has a hole for it is what it joins; steel it only runs into (a clash) is not part of the joint. Without holes to tell, all of it is
        let drilled: Vec<(usize, Vec<[f64; 2]>)> = through.iter().filter(|q| hole_at(&built.parts[q.0], b.head, z)).cloned().collect();
        if drilled.len() < through.len() {
            let n: HashSet<String> = drilled.iter().map(|q| asm_of(&built.parts[q.0])).collect();
            if n.len() > 1 {
                through = drilled;
            }
        }
        let mut asm: Vec<String> = through.iter().map(|q| asm_of(&built.parts[q.0])).collect::<HashSet<_>>().into_iter().collect();
        asm.sort_by(|a, b| utf16_cmp(a, b));
        if asm.len() < 2 {
            continue;
        }
        let far = through.iter().flat_map(|q| q.1.iter().map(|r| r[1])).fold(f64::NEG_INFINITY, f64::max);
        let key = asm.join("|");
        let mut bolt = b.clone();
        bolt.grip = if b.grip != 0.0 && !b.grip.is_nan() { b.grip } else { b.length.min(far) };
        let hit = Hit { bolt, parts: through.iter().map(|q| q.0).collect() };
        match by_ix.get(&key) {
            Some(&i) => by[i].1.push(hit),
            None => {
                by_ix.insert(key.clone(), by.len());
                by.push((key, vec![hit]));
            }
        }
    }
    let mut out = Vec::new();
    for (key, list) in by {
        let mut left: Vec<Hit> = list;
        while !left.is_empty() {
            let first = left.remove(0);
            let mut group = vec![first];
            let mut i = 0;
            while i < group.len() {
                let at = group[i].bolt.head;
                let mut k = 0;
                while k < left.len() {
                    let d = sub(left[k].bolt.head, at);
                    if (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= REACH {
                        let q = left.remove(k);
                        group.push(q);
                    } else {
                        k += 1;
                    }
                }
                i += 1;
            }
            let sum = group.iter().fold([0.0; 3], |t, q| add(t, q.bolt.head));
            let o = mul(sum, 1.0 / group.len() as f64);
            let ends = |p: &Part| -> i32 {
                let x = dot(sub(o, p.frame.o), p.frame.x);
                // it stops at the joint: the other one carries it
                if p.kind.as_str() != "column" && x.min(p.length - x) < REACH { 1 } else { 0 }
            };
            let ids: Vec<&str> = key.split('|').collect();
            let mut mains: Vec<usize> = ids.iter().filter_map(|id| built.by_id.get(*id).copied()).collect();
            mains.sort_by(|&a, &b| {
                let (pa, pb) = (&built.parts[a], &built.parts[b]);
                ends(pa)
                    .cmp(&ends(pb))
                    .then(rank(pa).cmp(&rank(pb)))
                    .then(pb.profile.depth.partial_cmp(&pa.profile.depth).unwrap_or(std::cmp::Ordering::Equal))
                    .then(if pa.id < pb.id { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater })
            });
            let as_main: HashSet<&str> = ids.iter().copied().collect();
            let mut plates: Vec<usize> = Vec::new();
            for q in &group {
                for &pi in &q.parts {
                    if !as_main.contains(built.parts[pi].id.as_str()) && !plates.contains(&pi) {
                        plates.push(pi);
                    }
                }
            }
            let id = format!("loose:{}", group[0].bolt.loose.as_deref().unwrap_or(""));
            out.push(LooseJoint { id, parts: mains, plates, bolts: group.into_iter().map(|q| q.bolt).collect() });
        }
    }
    out
}
