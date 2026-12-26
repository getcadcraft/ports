//! printstage/ps-plates.js — several plates on one print stage (millimetres, Z up). Plate 1 has its corner at 0,0 and the
//! others stand to its right, each the size of its printer's bed, with a margin between them. Something belongs to the
//! plate its centre is over; what is over no plate is "beside the plates" and is not printed.
//!
//! `plateView` wraps the print panel's host object (`ps-panel.js`, DOM side) and is not ported.
//! Spec gap: a stored printer key that is not in `PRINTERS` reads as the stage's bed (the JS would throw).

use serde_json::Value;

use crate::js;
use crate::ps_arrange::{Box3, arrange};
use crate::ps_profiles::printer;

pub const MAX_PLATES: usize = 100;
pub const DEFAULT_GAP: f64 = 5.0;
const E: f64 = 0.01;

/// The bed of every plate: the stage's, or (`bedsOf`) a printer of its own on some plates. `own` = how many plates may
/// differ from the stage's.
#[derive(Clone, Debug, PartialEq)]
pub struct Bed {
    pub stage: [f64; 3],
    pub printers: Option<Vec<Option<String>>>,
}
impl Bed {
    pub fn plain(stage: [f64; 3]) -> Bed {
        Bed { stage, printers: None }
    }
    pub fn own(&self) -> usize {
        self.printers.as_ref().map_or(0, Vec::len)
    }
}

/// `plateMargin(bed)`.
pub fn plate_margin(bed: &[f64]) -> f64 {
    js::max(30.0, js::round(bed[0] * 0.2))
}
/// `plateStep(bed)`.
pub fn plate_step(bed: &[f64]) -> f64 {
    bed[0] + plate_margin(bed)
}
/// `bedAt(bed, i)`.
pub fn bed_at(bed: &Bed, i: usize) -> [f64; 3] {
    match bed.printers.as_ref().and_then(|p| p.get(i)).and_then(|k| k.as_deref()).and_then(printer) {
        Some(p) => p.bed,
        None => bed.stage,
    }
}
/// `plateOrigin(i, bed)`.
pub fn plate_origin(i: usize, bed: &Bed) -> [f64; 2] {
    if bed.printers.is_none() {
        return [i as f64 * plate_step(&bed.stage), 0.0];
    }
    let mut x = 0.0;
    for k in 0..i {
        x += plate_step(&bed_at(bed, k));
    }
    [x, 0.0]
}
/// `printerKey(v)`: the key when it names a printer, else None.
pub fn printer_key(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) if printer(s).is_some() => Some(s.clone()),
        _ => None,
    }
}
/// `bedsOf(state, stageBed)`: the stage's bed, or one with the plates' own printers when the state has them.
pub fn beds_of(state: Option<&Plates>, stage: [f64; 3]) -> Bed {
    Bed { stage, printers: state.and_then(|s| s.printers.clone()) }
}

fn fits_bed(s: &[f64; 3], bed: &[f64; 3]) -> bool {
    s[0] <= bed[0] + E && s[1] <= bed[1] + E && s[2] <= bed[2] + E
}

/// `plateOf(box, bed, count)`: the plate the box's centre is over, or None.
pub fn plate_of(b: &Box3, bed: &Bed, count: usize) -> Option<usize> {
    let cx = (b.min[0] + b.max[0]) / 2.0;
    let cy = (b.min[1] + b.max[1]) / 2.0;
    if cx < -E {
        return None;
    }
    let mut x = 0.0;
    for i in 0..count {
        let bd = bed_at(bed, i);
        if cx - x <= bd[0] + E && cx - x >= -E {
            return if cy < -E || cy > bd[1] + E { None } else { Some(i) };
        }
        x += plate_step(&bd);
    }
    None
}

/// What `cleanPlates` keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Plates {
    pub count: usize,
    pub current: usize,
    pub gap: f64,
    pub bed: Option<[f64; 2]>,
    pub printers: Option<Vec<Option<String>>>,
}

/// `cleanPlates(any)`: None = this model has never used plates.
pub fn clean_plates(v: Option<&Value>) -> Option<Plates> {
    let Some(Value::Object(o)) = v else { return None };
    let fin = |k: &str| match o.get(k) {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    };
    let count_raw = fin("count")?;
    let count = js::min(MAX_PLATES as f64, js::max(1.0, js::round(count_raw))) as usize;
    let current = match fin("current") {
        Some(c) => js::min(count as f64 - 1.0, js::max(0.0, js::round(c))) as usize,
        None => 0,
    };
    let gap = match fin("gap") {
        Some(g) => js::min(100.0, js::max(0.0, g)),
        None => DEFAULT_GAP,
    };
    let bed = match o.get("bed") {
        Some(Value::Array(a)) if a.len() >= 2 => {
            let ok = |x: &Value| matches!(x, Value::Number(n) if n.as_f64().is_some_and(|n| n.is_finite() && (10.0..=5000.0).contains(&n)));
            if ok(&a[0]) && ok(&a[1]) { Some([a[0].as_f64()?, a[1].as_f64()?]) } else { None }
        }
        _ => None,
    };
    let printers = match o.get("printers") {
        Some(Value::Array(a)) => {
            let p: Vec<Option<String>> = (0..count).map(|i| printer_key(a.get(i))).collect();
            if p.iter().any(Option::is_some) { Some(p) } else { None }
        }
        _ => None,
    };
    Some(Plates { count, current, gap, bed, printers })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arranged {
    pub plate: Vec<Option<usize>>,
    pub at: Vec<Option<[f64; 2]>>,
    pub count: usize,
    pub oversize: Vec<usize>,
}

/// `arrangePlates(sizes, bed, {gap})`: plate after plate, each filled by the single bed's own packer.
pub fn arrange_plates(sizes: &[[f64; 3]], bed: &Bed, gap: f64) -> Arranged {
    let n = sizes.len();
    let mut plate: Vec<Option<usize>> = vec![None; n];
    let mut at: Vec<Option<[f64; 2]>> = vec![None; n];
    let mut oversize: Vec<usize> = Vec::new();
    let own = bed.own();
    let mut rest: Vec<usize> = Vec::new();
    for (i, s) in sizes.iter().enumerate() {
        let mut fits = false;
        let mut k = 0;
        while k <= own && !fits {
            fits = fits_bed(s, &bed_at(bed, k));
            k += 1;
        }
        if fits {
            rest.push(i);
        } else {
            oversize.push(i);
        }
    }
    let mut count = 0;
    let mut k = 0;
    while !rest.is_empty() && k < MAX_PLATES {
        let b = bed_at(bed, k);
        let here: Vec<usize> = rest.iter().copied().filter(|&i| fits_bed(&sizes[i], &b)).collect();
        let held: Vec<[f64; 3]> = here.iter().map(|&i| [js::min(sizes[i][0], b[0]), js::min(sizes[i][1], b[1]), 0.0]).collect();
        let lay = arrange(&held, b, gap);
        for (m, &i) in here.iter().enumerate() {
            if let Some(a) = lay.at[m] {
                plate[i] = Some(k);
                at[i] = Some(a);
            }
        }
        if lay.placed > 0 {
            rest.retain(|&i| plate[i].is_none());
            count = k + 1;
        } else if k >= own {
            break;
        }
        k += 1;
    }
    if count < MAX_PLATES {
        oversize.extend_from_slice(&rest);
    }
    oversize.sort_unstable();
    Arranged { plate, at, count, oversize }
}

/// `parkSpots(sizes, bed, {from, gap})`: a row in front of the plates.
pub fn park_spots(sizes: &[[f64; 3]], bed: &[f64; 3], from: f64, gap: f64) -> Vec<[f64; 2]> {
    let mut x = from;
    sizes
        .iter()
        .map(|s| {
            let spot = [x, -plate_margin(bed) - s[1]];
            x += s[0] + gap;
            spot
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub size: [f64; 3],
    /// the index of the piece it belongs beside
    pub near: Option<usize>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Pieces {
    pub plate: Vec<Option<usize>>,
    pub at: Vec<Option<[f64; 2]>>,
    pub count: usize,
    pub oversize: Vec<usize>,
    pub over: Vec<usize>,
}

/// `piecePlates(items, bed, {first, gap})`: one piece in the middle of each plate from `first` on.
pub fn piece_plates(items: &[Item], bed: &Bed, first: usize, gap: f64) -> Pieces {
    let len = items.len();
    let mut plate: Vec<Option<usize>> = vec![None; len];
    let mut at: Vec<Option<[f64; 2]>> = vec![None; len];
    let (mut oversize, mut over): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    let mut n = first;
    for (i, it) in items.iter().enumerate() {
        if it.near.is_some() {
            continue;
        }
        let mut m = n;
        while m < bed.own() && !fits_bed(&it.size, &bed_at(bed, m)) {
            m += 1;
        }
        let b = bed_at(bed, m);
        if !fits_bed(&it.size, &b) {
            oversize.push(i);
            continue;
        }
        if m >= MAX_PLATES {
            over.push(i);
            continue;
        }
        plate[i] = Some(m);
        n = m + 1;
        at[i] = Some([(b[0] - it.size[0]) / 2.0, (b[1] - it.size[1]) / 2.0]);
    }
    for (i, it) in items.iter().enumerate() {
        let Some(j) = it.near else { continue };
        let (Some(host), Some(pj)) = (items.get(j), plate.get(j).copied().flatten()) else {
            over.push(i);
            continue;
        };
        let [w, d, z] = it.size;
        let Some([hx, hy]) = at[j] else {
            over.push(i);
            continue;
        };
        let [hw, hd, _] = host.size;
        let b = bed_at(bed, pj);
        let tries = [[hx + hw + gap, hy], [hx - gap - w, hy], [hx, hy + hd + gap], [hx, hy - gap - d]];
        let spot = if z <= b[2] + E {
            tries.iter().find(|[x, y]| *x >= -E && *y >= -E && *x + w <= b[0] + E && *y + d <= b[1] + E).copied()
        } else {
            None
        };
        match spot {
            Some(s) => {
                plate[i] = Some(pj);
                at[i] = Some(s);
            }
            None => over.push(i),
        }
    }
    Pieces { plate, at, count: n.max(first), oversize, over }
}

/// A group of triangles that share corners, with its box.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub tris: Vec<[[f64; 3]; 3]>,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// `looseGroups(tris)`: triangles joined by shared corners (to a thousandth of a millimetre).
pub fn loose_groups(tris: &[[[f64; 3]; 3]]) -> Vec<Group> {
    let mut parent: Vec<usize> = (0..tris.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        for p in t {
            let k = format!(
                "{},{},{}",
                js::num_str(js::round(p[0] * 1000.0)),
                js::num_str(js::round(p[1] * 1000.0)),
                js::num_str(js::round(p[2] * 1000.0))
            );
            match seen.get(&k) {
                None => {
                    seen.insert(k, i);
                }
                Some(&j) => {
                    let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                    parent[a] = b;
                }
            }
        }
    }
    let mut index: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut groups: Vec<Group> = Vec::new();
    for (i, t) in tris.iter().enumerate() {
        let r = find(&mut parent, i);
        let gi = *index.entry(r).or_insert_with(|| {
            groups.push(Group { tris: Vec::new(), min: [f64::INFINITY; 3], max: [f64::NEG_INFINITY; 3] });
            groups.len() - 1
        });
        let g = &mut groups[gi];
        g.tris.push(*t);
        for p in t {
            for k in 0..3 {
                if p[k] < g.min[k] {
                    g.min[k] = p[k];
                }
                if p[k] > g.max[k] {
                    g.max[k] = p[k];
                }
            }
        }
    }
    groups
}

// seven strokes of a figure on a 1 × 2 cell: top, upper right, lower right, bottom, lower left, upper left, middle
const STROKES: [[f64; 4]; 7] = [
    [0.0, 2.0, 1.0, 2.0],
    [1.0, 2.0, 1.0, 1.0],
    [1.0, 1.0, 1.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
    [0.0, 1.0, 0.0, 2.0],
    [0.0, 1.0, 1.0, 1.0],
];
const FIGURES: [&str; 10] = ["012345", "12", "01643", "01623", "5612", "05623", "056234", "012", "0123456", "012356"];

#[derive(Clone, Debug, PartialEq)]
pub struct PlateLines {
    pub outline: Vec<f64>,
    pub number: Vec<f64>,
}

/// `plateLines(i, bed)`: line segments (x y x y …) to draw plate `i` (0-based) and its number.
pub fn plate_lines(i: usize, bed: &Bed) -> PlateLines {
    let own = bed_at(bed, i);
    let [x, y] = plate_origin(i, bed);
    let (w, d, m) = (own[0], own[1], plate_margin(&own));
    let outline = vec![x, y, x + w, y, x + w, y, x + w, y + d, x + w, y + d, x, y + d, x, y + d, x, y];
    let text = (i + 1).to_string();
    let u = m * 0.36;
    let wide = text.len() as f64 * u * 1.5 - u * 0.5;
    let mut number = Vec::new();
    for (k, ch) in text.chars().enumerate() {
        let x0 = x + w / 2.0 - wide / 2.0 + k as f64 * u * 1.5;
        let y0 = y - m * 0.86;
        let fig = ch.to_digit(10).map_or("", |dg| FIGURES[dg as usize]);
        for s in fig.chars() {
            let [ax, ay, bx, by] = STROKES[s.to_digit(10).unwrap_or(0) as usize];
            number.extend_from_slice(&[x0 + ax * u, y0 + ay * u, x0 + bx * u, y0 + by * u]);
        }
    }
    PlateLines { outline, number }
}
