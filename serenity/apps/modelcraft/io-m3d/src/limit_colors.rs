//! print3d.js (0.14 MW.319): `limitColors` — colours counted by triangle, merged down to `max` by distance in CIE Lab (the
//! smallest joins its nearest, so the biggest groups win). → map colour → the colour it became, in first-seen order of the list.

use cc_m3d::js;
use cc_m3d::jsmath::JsMath;
use std::collections::HashMap;

fn is_hex(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

/// `labOf(h)`.
pub fn lab_of(h: &str) -> [f64; 3] {
    let lin: Vec<f64> = [1usize, 3, 5]
        .iter()
        .map(|k| {
            let c = f64::from(u8::from_str_radix(&h[*k..*k + 2], 16).unwrap_or(0)) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).jpow(2.4) }
        })
        .collect();
    let x = (0.4124564 * lin[0] + 0.3575761 * lin[1] + 0.1804375 * lin[2]) / 0.95047;
    let y = 0.2126729 * lin[0] + 0.7151522 * lin[1] + 0.072175 * lin[2];
    let z = (0.0193339 * lin[0] + 0.119192 * lin[1] + 0.9503041 * lin[2]) / 1.08883;
    let f = |v: f64| if v > 216.0 / 24389.0 { v.cbrt() } else { (24389.0 / 27.0 * v + 16.0) / 116.0 };
    [116.0 * f(y) - 16.0, 500.0 * (f(x) - f(y)), 200.0 * (f(y) - f(z))]
}

/// `limitColors(colors, max)` → (colour, became) pairs in the order of the sorted list (most used first, then by name).
pub fn limit_colors(colors: &[Option<&str>], max: usize) -> Vec<(String, String)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for c in colors.iter().flatten().filter(|c| is_hex(c)) {
        let k = c.to_lowercase();
        match at.get(&k) {
            Some(i) => counts[*i].1 += 1,
            None => {
                at.insert(k.clone(), counts.len());
                counts.push((k, 1));
            }
        }
    }
    js::sort_by(&mut counts, |a, b| {
        let d = b.1 as f64 - a.1 as f64;
        if d != 0.0 {
            d
        } else if a.0 < b.0 {
            -1.0
        } else {
            1.0
        }
    });
    let list: Vec<String> = counts.into_iter().map(|c| c.0).collect();
    if list.len() <= max {
        return list.into_iter().map(|c| (c.clone(), c)).collect();
    }
    let labs: HashMap<&String, [f64; 3]> = list.iter().map(|c| (c, lab_of(c))).collect();
    let d = |a: &String, b: &String| {
        let (x, y) = (labs[a], labs[b]);
        js::hypot(&[x[0] - y[0], x[1] - y[1], x[2] - y[2]])
    };
    let mut keep: Vec<String> = Vec::new();
    let mut step = 24.0;
    while step >= 1.0 {
        for c in &list {
            if keep.len() < max && !keep.contains(c) && keep.iter().all(|k| d(c, k) >= step) {
                keep.push(c.clone());
            }
        }
        if keep.len() >= max {
            break;
        }
        step /= 1.5;
    }
    list.iter()
        .map(|c| {
            let mut best = &keep[0];
            for k in &keep {
                if d(c, k) < d(c, best) {
                    best = k;
                }
            }
            (c.clone(), best.clone())
        })
        .collect()
}
