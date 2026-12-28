//! nurbs/analysis.js — cc-nurbs (0.8 SU.747b): the quality views. This first part ports the zebra reflection stripes
//! (`zebraValue`, `zebra`) and `ranges`; `maps`, `comb`, `isoLines` and `deviation` need curve/surface and are open.

use crate::nurbs_curve as c;
use crate::nurbs_surface as s;
use crate::nurbs_vec as v;

/// The continuous stripe phase in [0, 1) of the reflection of `view` about `n`.
pub fn zebra_value(n: [f64; 3], view: [f64; 3], axis: [f64; 3], stripes: f64) -> f64 {
    let d = v::dot(&view, &n);
    let r = v::sub(&view, &v::mul(&n, 2.0 * d));
    let a = v::norm(&axis);
    let x = v::perp([a[0], a[1], a[2]]);
    let y = v::cross([a[0], a[1], a[2]], x);
    let ang = v::dot(&r, &y).atan2(v::dot(&r, &x));
    let ph = ((ang / (2.0 * core::f64::consts::PI)) * stripes) % 1.0;
    if ph < 0.0 { ph + 1.0 } else { ph }
}

/// 0 | 1: the striped environment seen in the reflection.
pub fn zebra(n: [f64; 3], view: [f64; 3], axis: [f64; 3], stripes: f64) -> i32 {
    if zebra_value(n, view, axis, stripes) < 0.5 { 0 } else { 1 }
}

/// `ranges(values)`: min and max of the finite values (0, 0 when none).
pub fn ranges(values: &[f64]) -> (f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for &x in values {
        if x.is_finite() {
            if x < min {
                min = x;
            }
            if x > max {
                max = x;
            }
        }
    }
    if min == f64::INFINITY { (0.0, 0.0) } else { (min, max) }
}

/// `maps(s, {tol, maxPerSpan})`: the tessellation with per-vertex K, H, kmax (largest |principal curvature|) and ranges.
pub struct Maps {
    pub tess: s::Tess,
    pub kmax: Vec<f64>,
    pub range_k: (f64, f64),
    pub range_h: (f64, f64),
    pub range_kmax: (f64, f64),
}

pub fn maps(surf: &s::Surface, tol: f64, max_per_span: usize) -> Maps {
    let t = s::tessellate(surf, tol, max_per_span, true);
    let h = t.h.clone().unwrap_or_default();
    let k = t.k.clone().unwrap_or_default();
    let mut kmax = Vec::with_capacity(k.len());
    for i in 0..k.len() {
        let hh = h[i];
        let kk = k[i];
        let d = (hh * hh - kk).max(0.0).sqrt();
        kmax.push((hh + d).abs().max((hh - d).abs()));
    }
    let range_k = ranges(&k);
    let range_h = ranges(&h);
    let range_kmax = ranges(&kmax);
    Maps { tess: t, kmax, range_k, range_h, range_kmax }
}

/// `comb(c, {samples, scale})`: the curvature comb; q = p − scale·κN.
pub struct Comb {
    pub teeth: Vec<(f64, [f64; 3], [f64; 3], f64)>,
    pub max: f64,
}

pub fn comb(c: &c::Curve, samples: usize, scale: f64) -> Comb {
    let (a, b) = c::domain(c);
    let mut teeth = Vec::new();
    let mut max = 0.0_f64;
    for i in 0..=samples {
        let u = a + (b - a) * i as f64 / samples as f64;
        let p = c::point(c, u);
        let kv = c::curvature_vector(c, u);
        let k = v::len(&kv);
        let qv = v::sub(&p, &v::mul(&kv, scale));
        teeth.push((u, p, [qv[0], qv[1], qv[2]], k));
        if k > max {
            max = k;
        }
    }
    Comb { teeth, max }
}

/// `isoLines(s, {u, v})`: exact iso-curves evenly spaced in parameter each way.
pub fn iso_lines(surf: &s::Surface, nu: usize, nv: usize) -> (Vec<c::Curve>, Vec<c::Curve>) {
    let (ua, ub) = s::domain_u(surf);
    let (va, vb) = s::domain_v(surf);
    let us = (0..=nu).map(|i| s::iso_curve(surf, 'u', ua + (ub - ua) * i as f64 / nu as f64)).collect();
    let vs = (0..=nv).map(|j| s::iso_curve(surf, 'v', va + (vb - va) * j as f64 / nv as f64)).collect();
    (us, vs)
}

/// `deviation(s, points)`: closest-point distances of the points to the surface.
pub struct Deviation {
    pub max: f64,
    pub mean: f64,
    pub rms: f64,
    pub at: usize,
    pub d: Vec<f64>,
}

pub fn deviation(surf: &s::Surface, points: &[[f64; 3]]) -> Deviation {
    let mut d = Vec::with_capacity(points.len());
    let mut max = 0.0_f64;
    let mut sum = 0.0;
    let mut sq = 0.0;
    let mut at = 0usize;
    for (i, p) in points.iter().enumerate() {
        let (_, _, _, dist) = s::closest_point(surf, *p, None);
        d.push(dist);
        sum += dist;
        sq += dist * dist;
        if dist > max {
            max = dist;
            at = i;
        }
    }
    let n = points.len().max(1) as f64;
    Deviation { max, mean: sum / n, rms: (sq / n).sqrt(), at, d }
}

// ------------------------------------------------------------------------------------------------ MW.1367: a net as a table

use crate::nurbs_trim::{Fail, FailVar};

/// `netTable(s)`: a surface's control points as the table Control net saves: one point a line, row and column from 0.
pub fn net_table(sf: &s::Surface) -> String {
    let mut out = String::from("row,column,weight,x,y,z");
    for (i, row) in sf.cvs.iter().enumerate() {
        for (j, p) in row.iter().enumerate() {
            let w = sf.w.as_ref().map(|w| w[i][j]).unwrap_or(1.0);
            out.push('\n');
            out.push_str(&[i as f64, j as f64, w, p[0], p[1], p[2]].iter().map(|x| crate::js::num_str(*x)).collect::<Vec<_>>().join(","));
        }
    }
    out.push('\n');
    out
}

/// What [`read_net_table`] reads: rows of points, and rows of weights (`None` when all are 1).
#[derive(Clone, Debug, PartialEq)]
pub struct NetTable {
    pub grid: Vec<Vec<[f64; 3]>>,
    pub weights: Option<Vec<Vec<f64>>>,
}

fn line_err(line: usize) -> Fail {
    Fail::with("nurbs.err.net_line", vec![("line", FailVar::Num(line as f64))])
}

/// `readNetTable(text)`: read such a table (also typed, or saved again by a spreadsheet: commas, semicolons or tabs; with ; or
/// tabs a decimal comma too). The header line may give the columns in another order or leave out weight; without a header the
/// order above holds.
pub fn read_net_table(text: &str) -> Result<NetTable, Fail> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<(String, usize)> = norm
        .split('\n')
        .enumerate()
        .map(|(i, l)| (crate::js::trim(l).to_string(), i + 1))
        .filter(|(l, _)| !l.is_empty() && !l.chars().all(|c| c == ',' || c == ';' || c == '\t'))
        .collect();
    if lines.is_empty() {
        return Err(Fail::new("nurbs.err.net_empty"));
    }
    let max = crate::nurbs_curve::MAX_CVS;
    if lines.len() > max + 1 {
        return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(max as f64))]));
    }
    let sep = if lines[0].0.contains('\t') {
        '\t'
    } else if lines[0].0.contains(';') {
        ';'
    } else {
        ','
    };
    let cells = |l: &str| -> Vec<String> {
        l.split(sep)
            .map(|c| {
                let c = crate::js::trim(c);
                if c.len() >= 2 && c.starts_with('"') && c.ends_with('"') { c[1..c.len() - 1].to_string() } else { c.to_string() }
            })
            .collect()
    };
    let mut names: Vec<String> = ["row", "column", "weight", "x", "y", "z"].iter().map(|s| s.to_string()).collect();
    let head: Vec<String> = cells(&lines[0].0).iter().map(|c| c.to_lowercase()).collect();
    if head.iter().any(|h| h == "row") && head.iter().any(|h| h == "column") {
        if !["x", "y", "z"].iter().all(|n| head.iter().any(|h| h == n)) {
            return Err(line_err(lines[0].1));
        }
        names = head;
        lines.remove(0);
    }
    let col = |n: &str| names.iter().position(|x| x == n);
    struct P {
        i: f64,
        j: f64,
        w: f64,
        p: [f64; 3],
        at: usize,
    }
    let mut points: Vec<P> = Vec::new();
    for (l, at) in &lines {
        let c = cells(l);
        let num = |n: &str| -> Result<f64, Fail> {
            let raw = col(n).and_then(|k| c.get(k)).cloned().unwrap_or_default();
            let v = if raw.is_empty() { f64::NAN } else { crate::js::str_num(&if sep == ',' { raw } else { raw.replacen(',', ".", 1) }) };
            if v.is_finite() { Ok(v) } else { Err(line_err(*at)) }
        };
        let p = P {
            i: num("row")?,
            j: num("column")?,
            w: if col("weight").is_none() { 1.0 } else { num("weight")? },
            p: [num("x")?, num("y")?, num("z")?],
            at: *at,
        };
        if !crate::js::is_integer(p.i) || !crate::js::is_integer(p.j) {
            return Err(line_err(*at));
        }
        if !(p.w > 0.0) {
            return Err(Fail::new("nurbs.err.weights"));
        }
        points.push(p);
    }
    let sorted = |f: &dyn Fn(&P) -> f64| -> Vec<f64> {
        let mut v: Vec<f64> = points.iter().map(f).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
        v.dedup();
        v
    };
    let is = sorted(&|p| p.i);
    let js_ = sorted(&|p| p.j);
    if is.len() < 2 || js_.len() < 2 {
        return Err(Fail::new("nurbs.err.net_few"));
    }
    let mut rows: Vec<Vec<Option<usize>>> = vec![vec![None; js_.len()]; is.len()];
    for (k, p) in points.iter().enumerate() {
        let (ri, ci) = (is.iter().position(|x| *x == p.i).unwrap_or(0), js_.iter().position(|x| *x == p.j).unwrap_or(0));
        if rows[ri][ci].is_some() {
            return Err(Fail::with("nurbs.err.net_twice", vec![("line", FailVar::Num(p.at as f64))]));
        }
        rows[ri][ci] = Some(k);
    }
    for (k, row) in rows.iter().enumerate() {
        let have = row.iter().filter(|x| x.is_some()).count();
        if have != js_.len() {
            return Err(Fail::with(
                "nurbs.err.net_rows",
                vec![("row", FailVar::Num((k + 1) as f64)), ("have", FailVar::Num(have as f64)), ("want", FailVar::Num(js_.len() as f64))],
            ));
        }
    }
    let at = |f: &dyn Fn(&P) -> f64| -> Vec<Vec<f64>> {
        rows.iter().map(|row| row.iter().map(|k| f(&points[k.unwrap_or(0)])).collect()).collect()
    };
    let grid: Vec<Vec<[f64; 3]>> = rows.iter().map(|row| row.iter().map(|k| points[k.unwrap_or(0)].p).collect()).collect();
    let weights = if points.iter().any(|p| p.w != 1.0) { Some(at(&|p| p.w)) } else { None };
    Ok(NetTable { grid, weights })
}
