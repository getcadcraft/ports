//! model-grids.js, the rules and numbers (no model, no writer): the next grid label, the family of a label, the grid a spec lays
//! out, the points lines snap to, the lines a view looks along, the spacing of a line and the dimensions of a grid; plus the small
//! helpers the writing half stands on (`parseFamilies`, `isRectangular`, `freeTag`, `familyFor`, `short`).
//!
//! The writing half (`writeGrid`, `placeGrid`, `mergeGridAxesIn`, `changeGridAxis`, `moveGridAxes`, `removeGridAxes`, `changeGrid`,
//! `readGrids`) stands on wall-tools.js `afterGridMove`, scope-boxes.js `renameShowInGrid` and anno-heads.js `gridUseChanged` through
//! `model-ops.js`' `op`; `readGrids` is a reader of the file (see the ledger).

use std::collections::{HashMap, HashSet};

use crate::draw::m;

pub const GRID_PSET: &str = "CadCraft_Grid";
pub const BUBBLES: [&str; 4] = ["both", "start", "end", "none"];
/// 0.9 D9.2: past an 11 px bubble beyond the line's end
pub const GRID_DIM_PX_SPACING: f64 = 38.0;
pub const GRID_DIM_PX_OVERALL: f64 = 60.0;

/// One grid line in plan millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub tag: String,
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// `u` (numbered), `v` (lettered) or `w`
    pub fam: String,
    pub style: Option<String>,
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// `nextTag(tag)`: 1 → 2, A → B (I and O skipped), Z → AA, A9 → A10, empty → 1
pub fn next_tag(tag: &str) -> String {
    let s = tag;
    // /^(.*?)(\d+)$/: the digits are the whole trailing run
    let chars: Vec<char> = s.chars().collect();
    let mut k = chars.len();
    while k > 0 && is_digit(chars[k - 1]) {
        k -= 1;
    }
    if k < chars.len() {
        let head: String = chars[..k].iter().collect();
        let digits: String = chars[k..].iter().collect();
        let n: f64 = digits.parse().unwrap_or(f64::NAN);
        return format!("{head}{}", crate::js::num_str(n + 1.0));
    }
    // /^(.*?)([A-Z]+)$/
    let mut k = chars.len();
    while k > 0 && chars[k - 1].is_ascii_uppercase() {
        k -= 1;
    }
    if k < chars.len() {
        let head: String = chars[..k].iter().collect();
        let mut letters: Vec<u32> = chars[k..].iter().map(|c| *c as u32).collect();
        let mut i = letters.len() as isize - 1;
        loop {
            if i < 0 {
                letters.insert(0, 'A' as u32);
                break;
            }
            let mut c = letters[i as usize] + 1;
            while c == 'I' as u32 || c == 'O' as u32 {
                c += 1;
            }
            if c <= 90 {
                letters[i as usize] = c;
                break;
            }
            letters[i as usize] = 'A' as u32;
            i -= 1;
        }
        let tail: String = letters.iter().filter_map(|c| char::from_u32(*c)).collect();
        return format!("{head}{tail}");
    }
    if s.is_empty() { "1".to_string() } else { format!("{s}1") }
}

/// `tagFamily(tag)`: a label ending in a digit is a numbered (`u`) line, else a lettered (`v`) one
pub fn tag_family(tag: &str) -> &'static str {
    if tag.chars().last().is_some_and(is_digit) { "u" } else { "v" }
}

/// What one direction of a grid spec says: a count, the spacing(s) in mm and the first label.
#[derive(Clone, Debug, Default)]
pub struct Dir {
    pub count: f64,
    /// one spacing for every bay, or one per bay (the last repeats); `None` = 6000
    pub spacing: Option<Vec<Option<f64>>>,
    /// true when `spacing` was a single number
    pub single: bool,
    pub first: Option<String>,
}

/// `gridLayout({ origin, angle, u, v, extend })`
pub fn grid_layout(origin: [f64; 2], angle: f64, u: &Dir, v: &Dir, extend: f64) -> Vec<Axis> {
    fn at(d: &Dir, n: usize) -> Vec<f64> {
        let mut out = vec![0.0];
        let sp: Vec<Option<f64>> = d.spacing.clone().unwrap_or_else(|| vec![Some(6000.0)]);
        for i in 1..n {
            let step = if d.single || d.spacing.is_none() {
                sp.first().copied().flatten().unwrap_or(f64::NAN)
            } else {
                // Number(sp[i - 1] ?? sp[sp.length - 1]): a null entry is `Number(null)` = 0 when it is the last one too
                match sp.get(i - 1).copied().flatten() {
                    Some(x) => x,
                    None => match sp.last() {
                        Some(Some(x)) => *x,
                        Some(None) => 0.0,
                        None => f64::NAN,
                    },
                }
            };
            let prev = out[i - 1];
            out.push(prev + step);
        }
        out
    }
    let cnt = |d: &Dir| -> usize {
        let c = if d.count.is_finite() { d.count.floor().max(0.0) } else { 0.0 };
        c as usize
    };
    let (nu, nv) = (cnt(u), cnt(v));
    let (xs, ys) = (at(u, nu), at(v, nv));
    let x_max = xs.last().copied().unwrap_or(0.0);
    let y_max = ys.last().copied().unwrap_or(0.0);
    let rad = angle * std::f64::consts::PI / 180.0;
    let (c, s) = (m::cos(rad), m::sin(rad));
    let p = |x: f64, y: f64| [origin[0] + x * c - y * s, origin[1] + x * s + y * c];
    let mut out = Vec::new();
    let mut tg = u.first.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| "1".to_string());
    for x in &xs {
        out.push(Axis { tag: tg.clone(), a: p(*x, -extend), b: p(*x, y_max + extend), fam: "u".into(), style: None });
        tg = next_tag(&tg);
    }
    tg = v.first.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| "A".to_string());
    for y in &ys {
        out.push(Axis { tag: tg.clone(), a: p(-extend, *y), b: p(x_max + extend, *y), fam: "v".into(), style: None });
        tg = next_tag(&tg);
    }
    out
}

/// `parseFamilies(text)`: "A=v;1=u" → label → family (a part with no `=` after its first character is skipped)
pub fn parse_families(text: &str) -> HashMap<String, String> {
    let mut mp = HashMap::new();
    for part in text.split(';') {
        if let Some(i) = part.rfind('=')
            && i > 0
        {
            mp.insert(part[..i].to_string(), part[i + 1..].to_string());
        }
    }
    mp
}

/// What `gridSnap` finds: the lines and where two of them cross.
#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub lines: Vec<([f64; 2], [f64; 2])>,
    pub points: Vec<[f64; 2]>,
}
/// `gridSnap(axes)`
pub fn grid_snap(axes: &[Axis]) -> Snap {
    let lines = axes.iter().map(|x| (x.a, x.b)).collect();
    let mut points = Vec::new();
    for i in 0..axes.len() {
        for j in i + 1..axes.len() {
            let p = axes[i].a;
            let r = [axes[i].b[0] - p[0], axes[i].b[1] - p[1]];
            let q = axes[j].a;
            let s = [axes[j].b[0] - q[0], axes[j].b[1] - q[1]];
            let den = r[0] * s[1] - r[1] * s[0];
            if den.abs() < 1e-6 * m::hypot(r[0], r[1]) * m::hypot(s[0], s[1]) {
                continue;
            }
            let t = ((q[0] - p[0]) * s[1] - (q[1] - p[1]) * s[0]) / den;
            let u = ((q[0] - p[0]) * r[1] - (q[1] - p[1]) * r[0]) / den;
            if t < -1e-6 || t > 1.0 + 1e-6 || u < -1e-6 || u > 1.0 + 1e-6 {
                continue;
            }
            points.push([p[0] + r[0] * t, p[1] + r[1] * t]);
        }
    }
    Snap { lines, points }
}

/// A grid line a view looks along: its label, its place across the view and its style.
#[derive(Clone, Debug, PartialEq)]
pub struct InView {
    pub tag: String,
    pub x: f64,
    pub style: Option<String>,
}
/// `gridsInView(axes, dir)`: the lines that run along the view direction (within 30°), sorted across
pub fn grids_in_view(axes: &[Axis], dir: [f64; 2]) -> Vec<InView> {
    let l = m::hypot(dir[0], dir[1]);
    let d = [dir[0] / l, dir[1] / l];
    let right = [d[1], -d[0]];
    let mut out = Vec::new();
    for x in axes {
        let e = [x.b[0] - x.a[0], x.b[1] - x.a[1]];
        let mm = m::hypot(e[0], e[1]);
        // `!m || Math.abs(...) / m < 0.866`: a zero length or a NaN skips
        if mm == 0.0 || mm.is_nan() || (e[0] * d[0] + e[1] * d[1]).abs() / mm < 0.866 {
            continue;
        }
        out.push(InView { tag: x.tag.clone(), x: x.a[0] * right[0] + x.a[1] * right[1], style: x.style.clone().filter(|s| !s.is_empty()) });
    }
    out.sort_by(|p, q| p.x.partial_cmp(&q.x).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// `isRectangular(axes)`: numbered lines all parallel, lettered lines all parallel, and the two families square to each other
pub fn is_rectangular(axes: &[Axis]) -> bool {
    let dir = |x: &Axis| {
        let d = [x.b[0] - x.a[0], x.b[1] - x.a[1]];
        let l = m::hypot(d[0], d[1]);
        [d[0] / l, d[1] / l]
    };
    let uu: Vec<[f64; 2]> = axes.iter().filter(|x| x.fam != "v").map(dir).collect();
    let vv: Vec<[f64; 2]> = axes.iter().filter(|x| x.fam == "v").map(dir).collect();
    if uu.is_empty() || vv.is_empty() {
        return false;
    }
    let par = |p: [f64; 2], q: [f64; 2]| (p[0] * q[1] - p[1] * q[0]).abs() < 1e-6;
    uu.iter().all(|d| par(*d, uu[0])) && vv.iter().all(|d| par(*d, vv[0])) && (uu[0][0] * vv[0][0] + uu[0][1] * vv[0][1]).abs() < 1e-6
}

/// `short(x)`: under 10 mm there is no line to label
pub fn short(x: &Axis) -> bool {
    m::hypot(x.b[0] - x.a[0], x.b[1] - x.a[1]) < 10.0
}

/// `freeTag(axes, fam)`: the next free label of a family after what the grid has
pub fn free_tag(axes: &[Axis], fam: &str) -> String {
    let used: HashSet<&str> = axes.iter().map(|x| x.tag.as_str()).collect();
    let mine: Vec<&Axis> = axes.iter().filter(|x| x.fam == fam).collect();
    let mut tg = match mine.last() {
        Some(x) => next_tag(&x.tag),
        None => (if fam == "v" { "A" } else { "1" }).to_string(),
    };
    while used.contains(tg.as_str()) {
        tg = next_tag(&tg);
    }
    tg
}

/// `familyFor(axes, a, b)`: the family of the existing line the new one runs most nearly along, else by its direction
pub fn family_for(axes: &[Axis], a: [f64; 2], b: [f64; 2]) -> String {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = m::hypot(d[0], d[1]);
    let mut best: Option<(f64, &str)> = None;
    for x in axes {
        let e = [x.b[0] - x.a[0], x.b[1] - x.a[1]];
        let mm = m::hypot(e[0], e[1]);
        let c = (d[0] * e[0] + d[1] * e[1]).abs() / (l * mm);
        if c > 0.866 && best.is_none_or(|b| c > b.0) {
            best = Some((c, x.fam.as_str()));
        }
    }
    match best {
        Some((_, f)) => f.to_string(),
        None => (if d[1].abs() >= d[0].abs() { "u" } else { "v" }).to_string(),
    }
}

/// The gap of a line to its neighbour, and the direction it moves in to widen it.
#[derive(Clone, Debug, PartialEq)]
pub struct Spacing {
    pub from: String,
    pub gap: f64,
    pub n: [f64; 2],
}

fn natural_less(a: &str, b: &str) -> bool {
    crate::js::locale_cmp(a, b) == std::cmp::Ordering::Less
}

/// `gridSpacing(axes, tag)`: how far the line is from its neighbour and which way to move it; `None` when it cannot be
pub fn grid_spacing(axes: &[Axis], tag: &str) -> Option<Spacing> {
    let mi = axes.iter().position(|x| x.tag == tag)?;
    let me = &axes[mi];
    let d0 = [me.b[0] - me.a[0], me.b[1] - me.a[1]];
    let l0 = m::hypot(d0[0], d0[1]);
    // `l0 < 1` is false for NaN
    if l0 < 1.0 {
        return None;
    }
    let d = [d0[0] / l0, d0[1] / l0];
    let n = [-d[1], d[0]];
    let s = |p: [f64; 2]| p[0] * n[0] + p[1] * n[1];
    let sm = s(me.a);
    let mut lo: Option<(String, f64)> = None;
    let mut hi: Option<(String, f64)> = None;
    for (i, x) in axes.iter().enumerate() {
        if i == mi {
            continue;
        }
        let e = [x.b[0] - x.a[0], x.b[1] - x.a[1]];
        let l = m::hypot(e[0], e[1]);
        if l < 1.0 || ((e[0] * d[1] - e[1] * d[0]) / l).abs() >= 0.01 {
            continue;
        }
        let sx = s(x.a);
        if sx < sm - 0.5 && lo.as_ref().is_none_or(|q| sx > q.1) {
            lo = Some((x.tag.clone(), sx));
        }
        if sx > sm + 0.5 && hi.as_ref().is_none_or(|q| sx < q.1) {
            hi = Some((x.tag.clone(), sx));
        }
    }
    if lo.is_none() && hi.is_none() {
        return None;
    }
    let before = |q: &Option<(String, f64)>| q.as_ref().is_some_and(|q| natural_less(&q.0, tag));
    let rf = match (&lo, &hi) {
        (Some(l), Some(h)) => {
            if before(&lo) && !before(&hi) {
                l.clone()
            } else if before(&hi) && !before(&lo) {
                h.clone()
            } else if sm - l.1 <= h.1 - sm {
                l.clone()
            } else {
                h.clone()
            }
        }
        (Some(l), None) => l.clone(),
        (None, Some(h)) => h.clone(),
        (None, None) => return None,
    };
    let sign = if rf.1 < sm { 1.0 } else { -1.0 };
    Some(Spacing { from: rf.0, gap: (sm - rf.1).abs(), n: [n[0] * sign, n[1] * sign] })
}

/// `gridSpacingMove(axes, tag, value)`: the line moved square to itself so that its distance to its neighbour is `value`
pub fn grid_spacing_move(axes: &[Axis], tag: &str, value: f64) -> Option<([f64; 2], [f64; 2])> {
    let me = axes.iter().find(|x| x.tag == tag)?;
    let g = grid_spacing(axes, tag)?;
    if !(value >= 1.0) || !value.is_finite() {
        return None;
    }
    let k = value - g.gap;
    Some(([me.a[0] + g.n[0] * k, me.a[1] + g.n[1] * k], [me.b[0] + g.n[0] * k, me.b[1] + g.n[1] * k]))
}

/// One dimension of a grid.
#[derive(Clone, Debug, PartialEq)]
pub struct GridDim {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub off_px: f64,
    pub text: String,
}
/// `gridDims(axes, fmt)`: per family, a row of spacings between neighbours and, with three lines or more, one with the overall size
pub fn grid_dims(axes: &[Axis], fmt: &dyn Fn(f64) -> String) -> Vec<GridDim> {
    let mut out = Vec::new();
    for fam in ["u", "v"] {
        let mine: Vec<&Axis> = axes.iter().filter(|x| if fam == "v" { x.fam == "v" } else { x.fam != "v" }).collect();
        if mine.len() < 2 {
            continue;
        }
        let d0 = [mine[0].b[0] - mine[0].a[0], mine[0].b[1] - mine[0].a[1]];
        let l0 = m::hypot(d0[0], d0[1]);
        if l0 < 1.0 {
            continue;
        }
        let d = [d0[0] / l0, d0[1] / l0];
        let n = [-d[1], d[0]];
        let par: Vec<&&Axis> = mine
            .iter()
            .filter(|x| {
                let e = [x.b[0] - x.a[0], x.b[1] - x.a[1]];
                let l = m::hypot(e[0], e[1]);
                l >= 1.0 && ((e[0] * d[1] - e[1] * d[0]) / l).abs() < 0.01
            })
            .collect();
        if par.len() < 2 {
            continue;
        }
        let dot = |p: [f64; 2], q: [f64; 2]| p[0] * q[0] + p[1] * q[1];
        let mut rows: Vec<f64> = par.iter().map(|x| dot(x.a, n)).collect();
        rows.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
        let t0 = par.iter().map(|x| m::min(dot(x.a, d), dot(x.b, d))).fold(f64::INFINITY, m::min);
        let at = |s: f64| [n[0] * s + d[0] * t0, n[1] * s + d[1] * t0];
        for i in 0..rows.len().saturating_sub(1) {
            let gap = rows[i + 1] - rows[i];
            if gap < 1.0 {
                continue;
            }
            out.push(GridDim { a: at(rows[i]), b: at(rows[i + 1]), off_px: GRID_DIM_PX_SPACING, text: fmt(gap) });
        }
        if rows.len() > 2 {
            let (first, last) = (rows[0], rows[rows.len() - 1]);
            out.push(GridDim { a: at(first), b: at(last), off_px: GRID_DIM_PX_OVERALL, text: fmt(last - first) });
        }
    }
    out
}
