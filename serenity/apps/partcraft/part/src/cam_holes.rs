//! cam-holes.js — 0.15 MW.742: the hole sizes found in a part, for the Drill panel, and the order holes are drilled in
//! (DOM-free). [`tap_drills`] reads the thread tables of threads.js for the forms it lists (iso from
//! [`crate::threads::ISO_METRIC`]; unc, unf, bsw and rp are typed here from the same source with the JS's formulas;
//! a user's own sizes, which the JS adds at run time, are not part of the table); [`threads_for_drill`] takes the
//! table as an argument as the JS does.

use crate::js;
use crate::jv;
use serde_json::Value;

/// `TAP_TOL`: mm, how near a hole must be to a tap drill to be listed with its thread.
pub const TAP_TOL: f64 = 0.1;
/// `ROW_TOL`: 0.16 MW.1013, holes whose middles are this close across the rows are one row (mm).
pub const ROW_TOL: f64 = 0.5;

const INCH_UNC: [(&str, f64, f64); 33] = [
    ("#1", 0.073, 64.0),
    ("#2", 0.086, 56.0),
    ("#3", 0.099, 48.0),
    ("#4", 0.112, 40.0),
    ("#5", 0.125, 40.0),
    ("#6", 0.138, 32.0),
    ("#8", 0.164, 32.0),
    ("#10", 0.19, 24.0),
    ("#12", 0.216, 24.0),
    ("1/4", 0.25, 20.0),
    ("5/16", 0.3125, 18.0),
    ("3/8", 0.375, 16.0),
    ("7/16", 0.4375, 14.0),
    ("1/2", 0.5, 13.0),
    ("9/16", 0.5625, 12.0),
    ("5/8", 0.625, 11.0),
    ("3/4", 0.75, 10.0),
    ("7/8", 0.875, 9.0),
    ("1", 1.0, 8.0),
    ("1-1/8", 1.125, 7.0),
    ("1-1/4", 1.25, 7.0),
    ("1-3/8", 1.375, 6.0),
    ("1-1/2", 1.5, 6.0),
    ("1-3/4", 1.75, 5.0),
    ("2", 2.0, 4.5),
    ("2-1/4", 2.25, 4.5),
    ("2-1/2", 2.5, 4.0),
    ("2-3/4", 2.75, 4.0),
    ("3", 3.0, 4.0),
    ("3-1/4", 3.25, 4.0),
    ("3-1/2", 3.5, 4.0),
    ("3-3/4", 3.75, 4.0),
    ("4", 4.0, 4.0),
];
const INCH_UNF: [(&str, f64, f64); 24] = [
    ("#0", 0.06, 80.0),
    ("#1", 0.073, 72.0),
    ("#2", 0.086, 64.0),
    ("#3", 0.099, 56.0),
    ("#4", 0.112, 48.0),
    ("#5", 0.125, 44.0),
    ("#6", 0.138, 40.0),
    ("#8", 0.164, 36.0),
    ("#10", 0.19, 32.0),
    ("#12", 0.216, 28.0),
    ("1/4", 0.25, 28.0),
    ("5/16", 0.3125, 24.0),
    ("3/8", 0.375, 24.0),
    ("7/16", 0.4375, 20.0),
    ("1/2", 0.5, 20.0),
    ("9/16", 0.5625, 18.0),
    ("5/8", 0.625, 18.0),
    ("3/4", 0.75, 16.0),
    ("7/8", 0.875, 14.0),
    ("1", 1.0, 12.0),
    ("1-1/8", 1.125, 12.0),
    ("1-1/4", 1.25, 12.0),
    ("1-3/8", 1.375, 12.0),
    ("1-1/2", 1.5, 12.0),
];
const INCH_BSW: [(&str, f64, f64); 26] = [
    ("1/8", 0.125, 40.0),
    ("3/16", 0.1875, 24.0),
    ("1/4", 0.25, 20.0),
    ("5/16", 0.3125, 18.0),
    ("3/8", 0.375, 16.0),
    ("7/16", 0.4375, 14.0),
    ("1/2", 0.5, 12.0),
    ("9/16", 0.5625, 12.0),
    ("5/8", 0.625, 11.0),
    ("11/16", 0.6875, 11.0),
    ("3/4", 0.75, 10.0),
    ("7/8", 0.875, 9.0),
    ("1", 1.0, 8.0),
    ("1-1/8", 1.125, 7.0),
    ("1-1/4", 1.25, 7.0),
    ("1-1/2", 1.5, 6.0),
    ("1-3/4", 1.75, 5.0),
    ("2", 2.0, 4.5),
    ("2-1/4", 2.25, 4.0),
    ("2-1/2", 2.5, 4.0),
    ("2-3/4", 2.75, 3.5),
    ("3", 3.0, 3.5),
    ("3-1/4", 3.25, 3.25),
    ("3-1/2", 3.5, 3.25),
    ("3-3/4", 3.75, 3.0),
    ("4", 4.0, 3.0),
];
/// ISO 228-1 G rows: (size, major diameter mm, threads per inch); the Rp sizes use the ones listed in `PIPE_R`.
const PIPE_G: [(&str, f64, f64); 22] = [
    ("1/16", 7.723, 28.0),
    ("1/8", 9.728, 28.0),
    ("1/4", 13.157, 19.0),
    ("3/8", 16.662, 19.0),
    ("1/2", 20.955, 14.0),
    ("5/8", 22.911, 14.0),
    ("3/4", 26.441, 14.0),
    ("7/8", 30.201, 14.0),
    ("1", 33.249, 11.0),
    ("1 1/8", 37.897, 11.0),
    ("1 1/4", 41.91, 11.0),
    ("1 1/2", 47.803, 11.0),
    ("1 3/4", 53.746, 11.0),
    ("2", 59.614, 11.0),
    ("2 1/4", 65.71, 11.0),
    ("2 1/2", 75.184, 11.0),
    ("2 3/4", 81.534, 11.0),
    ("3", 87.884, 11.0),
    ("3 1/2", 100.33, 11.0),
    ("4", 113.03, 11.0),
    ("5", 138.43, 11.0),
    ("6", 163.83, 11.0),
];
const PIPE_R: [&str; 15] = ["1/16", "1/8", "1/4", "3/8", "1/2", "3/4", "1", "1 1/4", "1 1/2", "2", "2 1/2", "3", "4", "5", "6"];
const WHITWORTH_DEPTH: f64 = 0.640327;

/// `tapDrills()`: every thread size with the drill it is tapped from → `[{name, drill}]` (forms iso, unc, unf, bsw, rp
/// in that order, as `FORMS` lists them).
pub fn tap_drills() -> Vec<TapDrill> {
    let mut out = Vec::new();
    for (size, d, p) in crate::threads::ISO_METRIC {
        let drill = crate::readers::iso_coarse(size).map_or(d - p, |r| r[2]);
        out.push(TapDrill { name: crate::threads::size_label("iso", size), drill });
    }
    for (rows, word) in [(&INCH_UNC[..], "UNC"), (&INCH_UNF[..], "UNF"), (&INCH_BSW[..], "BSW")] {
        for (size, inch, tpi) in rows {
            let (d, p) = (inch * 25.4, 25.4 / tpi);
            let name = if word == "BSW" { format!("{size} BSW") } else { format!("{size}-{} {word}", js::num_str(*tpi)) };
            let label = name.clone();
            out.push(TapDrill { name: if label.contains(word) { label } else { format!("{label} {word}") }, drill: d - p });
        }
    }
    for size in PIPE_R {
        if let Some((_, d, tpi)) = PIPE_G.iter().find(|r| r.0 == size) {
            let p = 25.4 / tpi;
            let depth = js::round(WHITWORTH_DEPTH * p * 1000.0) / 1000.0;
            let d1 = d - 2.0 * depth;
            out.push(TapDrill { name: format!("Rp {size}"), drill: js::fixed_num(d1, 3) });
        }
    }
    out
}

/// `inDiameterRange(d, lo, hi)`: is a hole of diameter d in [lo, hi]? 0 leaves that end open (1 µm of slack).
pub fn in_diameter_range(d: f64, lo: f64, hi: f64) -> bool {
    d >= lo - 1e-3 && (!(hi > 0.0) || d <= hi + 1e-3)
}

/// One row of the tap-drill table: a thread's name and its drill.
#[derive(Debug, Clone, PartialEq)]
pub struct TapDrill {
    /// the thread's name
    pub name: String,
    /// the drill diameter, mm
    pub drill: f64,
}

/// `threadsForDrill(d, table)`: the names of the threads tapped from a drill of diameter d, the nearest first.
pub fn threads_for_drill(d: f64, table: &[TapDrill]) -> Vec<String> {
    let mut v: Vec<&TapDrill> = table.iter().filter(|x| (x.drill - d).abs() <= TAP_TOL + 1e-9).collect();
    v.sort_by(|a, b| ((a.drill - d).abs() - (b.drill - d).abs()).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    v.into_iter().map(|x| x.name.clone()).collect()
}

fn c_of(h: &Value) -> [f64; 2] {
    let a = jv::arr(h.get("c"));
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn cmp(a: f64, b: f64) -> core::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(core::cmp::Ordering::Equal)
}

/// `nearest(list, start)`: nearest hole next, from `start`; the first of two equally near ones wins.
pub fn nearest(list: &[Value], start: [f64; 2]) -> Vec<Value> {
    let mut order = Vec::new();
    let mut left: Vec<Value> = list.to_vec();
    let mut cur = start;
    while !left.is_empty() {
        let mut bi = 0;
        let mut bd = f64::INFINITY;
        for (i, x) in left.iter().enumerate() {
            let d = js::hypot2(cur[0] - c_of(x)[0], cur[1] - c_of(x)[1]);
            if d < bd - 1e-9 {
                bd = d;
                bi = i;
            }
        }
        let x = left.remove(bi);
        cur = c_of(&x);
        order.push(x);
    }
    order
}

/// `snake(list, u)`: rows along axis `u` (0 = X, 1 = Y), taken from the low side across, every second one run backwards.
pub fn snake(list: &[Value], u: usize) -> Vec<Value> {
    let v = 1 - u;
    let mut rows: Vec<Vec<Value>> = Vec::new();
    let mut sorted: Vec<Value> = list.to_vec();
    sorted.sort_by(|a, b| cmp(c_of(a)[v], c_of(b)[v]));
    for x in sorted {
        let join = rows.last().is_some_and(|row| c_of(&x)[v] - c_of(&row[0])[v] <= ROW_TOL + 1e-9);
        if join {
            if let Some(row) = rows.last_mut() {
                row.push(x);
            }
        } else {
            rows.push(vec![x]);
        }
    }
    let mut out = Vec::new();
    for (i, mut row) in rows.into_iter().enumerate() {
        row.sort_by(|a, b| if i % 2 == 1 { cmp(c_of(b)[u], c_of(a)[u]) } else { cmp(c_of(a)[u], c_of(b)[u]) });
        out.extend(row);
    }
    out
}

/// `orderHoles(list, how, start)`: holes `[{c: [x, y]}]` in the order they are drilled: 'near' (from `start`), 'x' or
/// 'y' (rows along that axis, back and forth), 'picked' (as given). A new list.
pub fn order_holes(list: &[Value], how: &str, start: [f64; 2]) -> Vec<Value> {
    match how {
        "x" => snake(list, 0),
        "y" => snake(list, 1),
        "picked" => list.to_vec(),
        _ => nearest(list, start),
    }
}

/// `travelOf(list)`: the sum of the straight moves from each hole to the next (mm).
pub fn travel_of(list: &[Value]) -> f64 {
    let mut s = 0.0;
    for i in 1..list.len() {
        let (a, b) = (c_of(&list[i - 1]), c_of(&list[i]));
        s += js::hypot2(a[0] - b[0], a[1] - b[1]);
    }
    s
}

/// `holeSizes(holes, lo, hi)`: holes `[{d}]` → `[{d, n, threads, inRange}]` by diameter (alike within 1 µm), with the
/// given tap-drill table.
pub fn hole_sizes(holes: &[Value], lo: f64, hi: f64, table: &[TapDrill]) -> Vec<Value> {
    let mut sorted: Vec<Value> = holes.to_vec();
    sorted.sort_by(|a, b| cmp(jv::n(a, "d"), jv::n(b, "d")));
    let mut groups: Vec<(f64, usize)> = Vec::new();
    for h in &sorted {
        let d = jv::n(h, "d");
        match groups.last_mut() {
            Some(g) if d - g.0 < 1e-3 => g.1 += 1,
            _ => groups.push((d, 1)),
        }
    }
    let ranged = lo > 0.0 || hi > 0.0;
    groups
        .into_iter()
        .map(|(d, n)| {
            jv::obj(vec![
                ("d", jv::num(d)),
                ("n", jv::unum(n)),
                ("threads", jv::strs(&threads_for_drill(d, table))),
                ("inRange", Value::Bool(ranged && in_diameter_range(d, lo, hi))),
            ])
        })
        .collect()
}
