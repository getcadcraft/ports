//! model-grids.js, the rules and numbers (no model, no writer): the next grid label, the family of a label, the grid a spec lays
//! out, the points lines snap to, the lines a view looks along, the spacing of a line and the dimensions of a grid; plus the small
//! helpers the writing half stands on (`parseFamilies`, `isRectangular`, `freeTag`, `familyFor`, `short`).
//!
//! The writing half (`writeGrid`, `placeGrid`, `mergeGridAxesIn`, `changeGridAxis`, `moveGridAxes`, `removeGridAxes`, `changeGrid`,
//! `readGrids`) stands on wall-tools.js `afterGridMove`, scope-boxes.js `renameShowInGrid` and anno-heads.js `gridUseChanged` through
//! `model-ops.js`' `op`; `readGrids` is a reader of the file (see the ledger).

use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::m;
use crate::draw::writer::{W, round6, row, scale_t};
use crate::jsv::{get, num, sstr, truthy};
use crate::wapi::{JV, P};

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

// ------------------------------------------------------------------------------------------------------------ the grid in the file
fn refuse<T>(key: &str) -> R<T> {
    Err(JsErr(key.to_string()))
}
/// One line of the building's grid as `readGrids` gives it (world millimetres).
#[derive(Clone, Debug, PartialEq)]
pub struct GridAxis {
    pub tag: String,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub fam: String,
    pub axis_id: Id,
}
/// One IfcGrid as `readGrids` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub id: Id,
    pub guid: String,
    pub own: bool,
    pub bubbles: String,
    pub dims: bool,
    pub jog: bool,
    pub axes: Vec<GridAxis>,
}
impl Grid {
    pub fn to_json(&self) -> J {
        json!({ "guid": self.guid, "own": self.own, "bubbles": self.bubbles, "dims": self.dims, "jog": self.jog,
            "axes": self.axes.iter().map(|x| json!({ "tag": x.tag, "a": [crate::jsv::jnum(x.a[0]), crate::jsv::jnum(x.a[1])], "b": [crate::jsv::jnum(x.b[0]), crate::jsv::jnum(x.b[1])], "fam": x.fam })).collect::<Vec<_>>() })
    }
    fn plain(&self) -> Vec<Axis> {
        self.axes.iter().map(|x| Axis { tag: x.tag.clone(), a: x.a, b: x.b, fam: x.fam.clone(), style: None }).collect()
    }
}
/// `worldMm(w, lp)`
fn world_mm(w: &mut W<'_>, lp: Option<Id>) -> R<[f64; 16]> {
    Ok(match lp {
        Some(p) => scale_t(&w.api.world(p)?, w.unit_mm),
        None => scale_t(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0], w.unit_mm),
    })
}
fn apply2(m: &[f64; 16], x: f64, y: f64) -> [f64; 2] {
    let r = crate::util::apply4(m, x, y, 0.0);
    [r[0], r[1]]
}
/// the points of an IfcPolyline curve (file millimetres), None for anything else
fn curve_points(w: &mut W<'_>, cid: Option<Id>) -> R<Option<Vec<Vec<f64>>>> {
    let Some(c) = cid else { return Ok(None) };
    let Some(l) = w.line(c)? else { return Ok(None) };
    if &*l.up != "IFCPOLYLINE" {
        return Ok(None);
    }
    let mut out = Vec::new();
    for h in l.a("Points").hrefs() {
        let p = w.must(h)?;
        out.push(match p.a("Coordinates") {
            JV::L(v) => v.iter().map(|x| x.val().number() * w.unit_mm).collect(),
            _ => Vec::new(),
        });
    }
    Ok(Some(out))
}
/// `readGrids(w)`
pub fn read_grids(w: &mut W<'_>) -> R<Vec<Grid>> {
    let mut out = Vec::new();
    for id in w.ids("IFCGRID") {
        let Some(g) = w.line(id)? else { continue };
        let ps = w.read_pset(id, GRID_PSET)?;
        let fams = parse_families(&ps.as_ref().and_then(|p| p.get("Families")).map(P::string).unwrap_or_default());
        let twin = ps.as_ref().is_some_and(|p| p.get("Twin").is_some_and(|t| t.string() == "true"));
        let m = world_mm(w, g.a("ObjectPlacement").href())?;
        let mut axes = Vec::new();
        for (key, fam) in [("UAxes", "u"), ("VAxes", "v"), ("WAxes", "w")] {
            for h in g.a(key).hrefs() {
                let Some(ax) = w.line(h)? else { continue };
                let tagv = ax.a("AxisTag").val();
                let has_tag = matches!(&tagv, P::Str(t) if !t.lossy().is_empty()) || !matches!(tagv, P::Str(_) | P::Null | P::Undef);
                if twin && !has_tag {
                    continue;
                }
                let Some(pts) = curve_points(w, ax.a("AxisCurve").href())?.filter(|p| p.len() >= 2) else { continue };
                let (Some(first), Some(last)) = (pts.first(), pts.last()) else { continue };
                let ends = if matches!(ax.a("SameSense").val(), P::Bool(false)) { [last, first] } else { [first, last] };
                let q = |p: &Vec<f64>| apply2(&m, p.first().copied().unwrap_or(f64::NAN), p.get(1).copied().unwrap_or(f64::NAN));
                let tag = if matches!(tagv, P::Null | P::Undef) { String::new() } else { tagv.string() };
                let fam_of = fams.get(&tag).cloned().unwrap_or_else(|| fam.to_string());
                axes.push(GridAxis { tag, a: q(ends[0]), b: q(ends[1]), fam: fam_of, axis_id: h });
            }
        }
        let bubbles = match ps.as_ref().and_then(|p| p.get("Bubbles")) {
            Some(P::Str(b)) if BUBBLES.contains(&&*b.lossy()) => b.lossy().into_owned(),
            _ => "both".to_string(),
        };
        out.push(Grid {
            id,
            guid: g.a("GlobalId").val_str().unwrap_or_default(),
            own: ps.is_some(),
            bubbles,
            dims: ps.as_ref().is_some_and(|p| p.get("Dims").is_some_and(|t| t.string() == "true")),
            jog: !ps.as_ref().and_then(|p| p.get("JogHeads")).is_some_and(|t| t.string() == "false"),
            axes,
        });
    }
    Ok(out)
}
/// `toPlan(w, storey, grids)`: the same with a, b in that storey's plan
pub fn to_plan(w: &mut W<'_>, storey: Id, grids: &[Grid]) -> R<Vec<Grid>> {
    let mi = crate::draw::writer::inv4j(&w.storey_world(storey)?)?;
    Ok(grids
        .iter()
        .map(|g| {
            let mut n = g.clone();
            for x in &mut n.axes {
                x.a = apply2(&mi, x.a[0], x.a[1]);
                x.b = apply2(&mi, x.b[0], x.b[1]);
            }
            n
        })
        .collect())
}
fn building(w: &W<'_>) -> R<Id> {
    match w.ids("IFCBUILDING").first() {
        Some(b) => Ok(*b),
        None => refuse("model.err.grid.none"),
    }
}
fn own_grid(w: &mut W<'_>) -> R<Option<Grid>> {
    Ok(read_grids(w)?.into_iter().find(|g| g.own))
}
/// `gridFrame(w, g)`: the building grid's frame in world mm
fn grid_frame(w: &mut W<'_>, id: Option<Id>) -> R<[f64; 16]> {
    let own = match id {
        Some(i) => w.line(i)?.and_then(|l| l.a("ObjectPlacement").href()),
        None => None,
    };
    let lp = match own {
        Some(p) => Some(p),
        None => {
            let b = building(w)?;
            w.must(b)?.a("ObjectPlacement").href()
        }
    };
    world_mm(w, lp)
}
/// `writeGrid(w, g, axes, bubbles, dims, jog)`: the building's grid written (or again) with these axes (world mm)
fn write_grid(w: &mut W<'_>, g: Option<&Grid>, axes: &[Axis], bubbles: &str, dims: bool, jog: bool) -> R<Id> {
    let bid = building(w)?;
    let (id, mut line) = match g {
        None => {
            let bl = w.must(bid)?;
            let lp = w.place_at(bl.a("ObjectPlacement").href(), 0.0, 0.0, 0.0, 0.0)?;
            let (gu, oh, nm) = (w.guid(), w.owner_history(), w.l("Grid"));
            let mut args = vec![gu, oh, nm, JV::Null, JV::Null, JV::H(lp), JV::Null, JV::L(vec![]), JV::L(vec![]), JV::Null];
            if w.v4 {
                args.push(JV::e("NOTDEFINED"));
            }
            let id = w.make("IFCGRID", args)?;
            w.contain(id, bid)?;
            (id, w.touch(id)?)
        }
        Some(g) => {
            let line = w.touch(g.id)?;
            for k in ["UAxes", "VAxes", "WAxes"] {
                for h in line.a(k).hrefs() {
                    w.drop_tree(h)?;
                }
            }
            (g.id, line)
        }
    };
    let gi = crate::draw::writer::inv4j(&grid_frame(w, Some(id))?)?;
    let local = |q: [f64; 2]| apply2(&gi, q[0], q[1]);
    let mut axis = |w: &mut W<'_>, x: &Axis, sense: bool| -> R<Id> {
        let pts = if sense { [local(x.a), local(x.b)] } else { [local(x.b), local(x.a)] };
        let pl = w.polyline2(&pts, false)?;
        let (tag, t) = (w.l(&x.tag), w.t("IFCBOOLEAN", P::Bool(sense)));
        w.make("IFCGRIDAXIS", vec![tag, JV::H(pl), t])
    };
    let mut u: Vec<&Axis> = axes.iter().filter(|x| x.fam != "v").collect();
    let mut v: Vec<&Axis> = axes.iter().filter(|x| x.fam == "v").collect();
    let (mut twin, mut irregular) = (false, false);
    if axes.len() == 1 {
        twin = true;
    } else if u.is_empty() || v.is_empty() {
        irregular = true;
        if v.is_empty() {
            let last = u.pop();
            v = last.into_iter().collect();
        } else {
            let last = v.pop();
            u = last.into_iter().collect();
        }
    }
    if twin {
        let a0 = &axes[0];
        let one = JV::H(axis(w, a0, true)?);
        let pl = w.polyline2(&[local(a0.b), local(a0.a)], false)?;
        let f = w.t("IFCBOOLEAN", P::Bool(false));
        let tw = JV::H(w.make("IFCGRIDAXIS", vec![JV::Null, JV::H(pl), f])?);
        if a0.fam == "v" {
            line.set("UAxes", JV::L(vec![tw]));
            line.set("VAxes", JV::L(vec![one]));
        } else {
            line.set("UAxes", JV::L(vec![one]));
            line.set("VAxes", JV::L(vec![tw]));
        }
    } else {
        let mut ul = Vec::new();
        for x in &u {
            ul.push(JV::H(axis(w, x, true)?));
        }
        let mut vl = Vec::new();
        for x in &v {
            vl.push(JV::H(axis(w, x, true)?));
        }
        line.set("UAxes", JV::L(ul));
        line.set("VAxes", JV::L(vl));
    }
    line.set("WAxes", JV::Null);
    if w.v4 {
        line.set("PredefinedType", JV::e(if irregular || twin || !is_rectangular(axes) { "IRREGULAR" } else { "RECTANGULAR" }));
    }
    w.write(&mut line)?;
    let mut curves = Vec::new();
    for x in axes {
        curves.push(JV::H(w.polyline2(&[local(x.a), local(x.b)], false)?));
    }
    let cs = w.make("IFCGEOMETRICCURVESET", vec![JV::L(curves)])?;
    let rep = w.rep("foot", "FootPrint", "GeometricCurveSet", &[cs])?;
    w.set_shape(id, &[rep])?;
    let mut rows = vec![
        row(
            "Families",
            "IFCTEXT",
            P::s(&axes.iter().map(|x| format!("{}={}", x.tag, if x.fam == "v" { "v" } else { "u" })).collect::<Vec<_>>().join(";")),
        ),
        row("Bubbles", "IFCLABEL", P::s(if bubbles.is_empty() { "both" } else { bubbles })),
        row("Twin", "IFCBOOLEAN", P::Bool(twin)),
        row("Dims", "IFCBOOLEAN", P::Bool(dims)),
    ];
    if !jog {
        rows.push(row("JogHeads", "IFCBOOLEAN", P::Bool(false)));
    }
    w.upsert_pset(id, GRID_PSET, &rows)?;
    if jog {
        drop_jog(w, id)?;
    }
    Ok(id)
}
/// `dropJog(w, id)`: JogHeads is in the set only while the setting is off
fn drop_jog(w: &mut W<'_>, id: Id) -> R<()> {
    let Some((def, _, dl)) = w.def_named(id, GRID_PSET)? else { return Ok(()) };
    let mut gone = Vec::new();
    for h in dl.a("HasProperties").hrefs() {
        if w.line(h)?.is_some_and(|p| p.a("Name").val_str().as_deref() == Some("JogHeads")) {
            gone.push(h);
        }
    }
    if gone.is_empty() {
        return Ok(());
    }
    let mut set = w.touch(def)?;
    let keep: Vec<JV> = set
        .a("HasProperties")
        .hrefs()
        .into_iter()
        .filter(|h| !gone.iter().any(|x| cc_io_ifc::model::id_key(*x) == cc_io_ifc::model::id_key(*h)))
        .map(JV::H)
        .collect();
    set.set("HasProperties", JV::L(keep));
    w.write(&mut set)?;
    for h in gone {
        w.drop_tree(h)?;
    }
    Ok(())
}
fn plan_to_world(w: &mut W<'_>, storey: Id, p: [f64; 2]) -> R<[f64; 2]> {
    let m = w.storey_world(storey)?;
    Ok(apply2(&m, p[0], p[1]))
}
fn pt2(v: Option<&J>) -> [f64; 2] {
    let a = v.and_then(J::as_array);
    [num(a.and_then(|a| a.first())), num(a.and_then(|a| a.get(1)))]
}
/// What the writing operations give: the grid's id (none when it was removed whole).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GridOut {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
}
impl GridOut {
    pub fn to_json(&self) -> J {
        json!({ "id": self.id, "ids": self.ids })
    }
}
fn out_of(id: Id) -> GridOut {
    GridOut { id: Some(id), ids: vec![id] }
}
/// What `changeGridAxis`, `moveGridAxes` and `removeGridAxes` hand to the modules this crate does not hold: wall-tools.js (walls locked to a
/// grid line: `afterGridMove(tag, newTag)`, `afterGridRemove(tags)`) and scope-boxes.js (`renameShowInGrid(old, new)`). A caller that has
/// them passes them; a file without such locks and boxes is written the same either way.
#[derive(Default)]
pub struct GridHooks<'a> {
    pub after_move: Option<&'a mut dyn FnMut(&mut W<'_>, &str, &str) -> R<()>>,
    pub after_remove: Option<&'a mut dyn FnMut(&mut W<'_>, &[String]) -> R<()>>,
    pub rename_show_in_grid: Option<&'a mut dyn FnMut(&mut W<'_>, &str, &str) -> R<()>>,
}
/// `placeGrid({ storey, axes })` in a running writer: lines added to the building's grid (made when it has none)
pub fn place_grid(w: &mut W<'_>, storey: Option<&str>, add: &[J]) -> R<GridOut> {
    let g = own_grid(w)?;
    let mut axes: Vec<Axis> = g.as_ref().map(Grid::plain).unwrap_or_default();
    let st = match storey {
        Some(s) if !s.is_empty() => w.by_guid(s)?,
        _ => None,
    };
    for x in add {
        let (xa, xb) = (pt2(get(x, "a")), pt2(get(x, "b")));
        let (a, b) = match st {
            Some(s) => (plan_to_world(w, s, xa)?, plan_to_world(w, s, xb)?),
            None => (xa, xb),
        };
        let fam = match get(x, "fam").and_then(J::as_str) {
            Some(f @ ("u" | "v")) => f.to_string(),
            _ => family_for(&axes, a, b),
        };
        if short(&Axis { tag: String::new(), a, b, fam: String::new(), style: None }) {
            return refuse("model.err.grid.short");
        }
        let mut tag = match get(x, "tag") {
            Some(t) if truthy(Some(t)) => crate::js::trim(&sstr(Some(t))).to_string(),
            _ => String::new(),
        };
        if tag.is_empty() || axes.iter().any(|y| y.tag == tag) {
            tag = free_tag(&axes, &fam);
        }
        axes.push(Axis { tag, a, b, fam, style: None });
    }
    let bubbles = g.as_ref().map_or("both", |g| g.bubbles.as_str()).to_string();
    let (dims, jog) = g.as_ref().map_or((false, true), |g| (g.dims, g.jog));
    Ok(out_of(write_grid(w, g.as_ref(), &axes, &bubbles, dims, jog)?))
}
/// `mergeGridAxesIn(w, storey, { remove, add })`: lines with these tags dropped and these added (plan points of `storey`, numbered family) → the tags made
pub fn merge_grid_axes_in(w: &mut W<'_>, storey: Id, remove: &[String], add: &[J]) -> R<Vec<String>> {
    let g = own_grid(w)?;
    let mut axes: Vec<Axis> = g.as_ref().map(Grid::plain).unwrap_or_default();
    axes.retain(|x| !remove.contains(&x.tag));
    let mut made = Vec::new();
    for x in add {
        let a = plan_to_world(w, storey, pt2(get(x, "a")))?;
        let b = plan_to_world(w, storey, pt2(get(x, "b")))?;
        if short(&Axis { tag: String::new(), a, b, fam: String::new(), style: None }) {
            continue;
        }
        let mut tag = match get(x, "tag") {
            Some(t) if truthy(Some(t)) => crate::js::trim(&sstr(Some(t))).to_string(),
            _ => String::new(),
        };
        if tag.is_empty() || axes.iter().any(|y| y.tag == tag) {
            tag = free_tag(&axes, "u");
        }
        axes.push(Axis { tag: tag.clone(), a, b, fam: "u".into(), style: None });
        made.push(tag);
    }
    if !axes.is_empty() || g.is_some() {
        let bubbles = g.as_ref().map_or("both", |g| g.bubbles.as_str()).to_string();
        let (dims, jog) = g.as_ref().map_or((false, true), |g| (g.dims, g.jog));
        write_grid(w, g.as_ref(), &axes, &bubbles, dims, jog)?;
    }
    Ok(made)
}
/// `changeGridAxisIn(w, tag, c)`: c may hold tag, a, b and storey (the plan a and b are in)
pub fn change_grid_axis_in(w: &mut W<'_>, tag: &str, c: &J, hooks: &mut GridHooks<'_>) -> R<GridOut> {
    let Some(g) = own_grid(w)? else { return refuse("model.err.grid.none") };
    if !g.axes.iter().any(|x| x.tag == tag) {
        return refuse("model.err.grid.none");
    }
    let mut axes = g.plain();
    let at = axes.iter().position(|x| x.tag == tag).ok_or_else(|| JsErr("model.err.grid.none".into()))?;
    if get(c, "tag").is_some() {
        let nt = crate::js::trim(&sstr(get(c, "tag"))).to_string();
        if nt.is_empty() || (nt != tag && axes.iter().any(|x| x.tag == nt)) {
            return refuse("model.err.grid.tag");
        }
        axes[at].tag = nt;
    }
    let st = match get(c, "storey") {
        Some(s) if truthy(Some(s)) => w.by_guid(&sstr(Some(s)))?,
        _ => None,
    };
    for k in ["a", "b"] {
        if let Some(p) = get(c, k).filter(|p| truthy(Some(p))) {
            let q = pt2(Some(p));
            let r = match st {
                Some(s) => plan_to_world(w, s, q)?,
                None => q,
            };
            if k == "a" {
                axes[at].a = r;
            } else {
                axes[at].b = r;
            }
        }
    }
    if short(&axes[at]) {
        return refuse("model.err.grid.short");
    }
    let id = write_grid(w, Some(&g), &axes, &g.bubbles, g.dims, g.jog)?;
    let new_tag = axes[at].tag.clone();
    if new_tag != tag {
        if let Some(h) = hooks.rename_show_in_grid.as_mut() {
            h(w, tag, &new_tag)?;
        }
        crate::anno_heads::grid_use_changed(w, &[(tag.to_string(), new_tag.clone())], &[], &[])?;
    }
    if let Some(h) = hooks.after_move.as_mut() {
        h(w, tag, &new_tag)?;
    }
    Ok(out_of(id))
}
/// `moveGridAxes(moves, { storey, copy })`: lines moved or copied by a plan vector, one change; moves are (tag, dx, dy)
pub fn move_grid_axes(
    w: &mut W<'_>,
    moves: &[(String, f64, f64)],
    storey: Option<&str>,
    copy: bool,
    hooks: &mut GridHooks<'_>,
) -> R<GridOut> {
    let Some(g) = own_grid(w)? else { return refuse("model.err.grid.none") };
    let st = match storey {
        Some(s) if !s.is_empty() => w.by_guid(s)?,
        _ => None,
    };
    let mut axes = g.plain();
    let (mut moved, mut copies): (Vec<String>, Vec<(String, String)>) = (Vec::new(), Vec::new());
    for m in moves {
        let Some(at) = axes.iter().position(|x| x.tag == m.0) else { return refuse("model.err.grid.none") };
        let (z, q) = match st {
            Some(s) => (plan_to_world(w, s, [0.0, 0.0])?, plan_to_world(w, s, [m.1, m.2])?),
            None => ([0.0, 0.0], [m.1, m.2]),
        };
        let dw = [q[0] - z[0], q[1] - z[1]];
        let (a, b) = ([axes[at].a[0] + dw[0], axes[at].a[1] + dw[1]], [axes[at].b[0] + dw[0], axes[at].b[1] + dw[1]]);
        if copy {
            let fam = axes[at].fam.clone();
            let nt = free_tag(&axes, &fam);
            axes.push(Axis { tag: nt.clone(), a, b, fam, style: None });
            copies.push((axes[at].tag.clone(), nt));
        } else {
            axes[at].a = a;
            axes[at].b = b;
            moved.push(m.0.clone());
        }
    }
    let id = write_grid(w, Some(&g), &axes, &g.bubbles, g.dims, g.jog)?;
    if !copies.is_empty() {
        crate::anno_heads::grid_use_changed(w, &[], &copies, &[])?;
    }
    for tg in &moved {
        if let Some(h) = hooks.after_move.as_mut() {
            h(w, tg, tg)?;
        }
    }
    Ok(out_of(id))
}
/// `removeGridAxes(tags)`: the lines gone; the last one takes the grid with it
pub fn remove_grid_axes(w: &mut W<'_>, tags: &[String], hooks: &mut GridHooks<'_>) -> R<GridOut> {
    let Some(g) = own_grid(w)? else { return refuse("model.err.grid.none") };
    let mut gone: Vec<String> = Vec::new();
    for t in tags {
        if !gone.contains(t) {
            gone.push(t.clone());
        }
    }
    let axes: Vec<Axis> = g.plain().into_iter().filter(|x| !gone.contains(&x.tag)).collect();
    if let Some(h) = hooks.after_remove.as_mut() {
        h(w, &gone)?;
    }
    crate::anno_heads::grid_use_changed(w, &[], &[], &gone)?;
    if axes.is_empty() {
        let line = w.must(g.id)?;
        for k in ["UAxes", "VAxes", "WAxes"] {
            for h in line.a(k).hrefs() {
                w.drop_tree(h)?;
            }
        }
        w.drop_product(&[g.id])?;
        return Ok(GridOut::default());
    }
    Ok(out_of(write_grid(w, Some(&g), &axes, &g.bubbles, g.dims, g.jog)?))
}
/// `changeGrid({ bubbles, dims, jog })`
pub fn change_grid(w: &mut W<'_>, bubbles: Option<&str>, dims: Option<bool>, jog: Option<bool>) -> R<GridOut> {
    let Some(g) = own_grid(w)? else { return refuse("model.err.grid.none") };
    let b = match bubbles {
        Some(b) if BUBBLES.contains(&b) => b.to_string(),
        _ => g.bubbles.clone(),
    };
    Ok(out_of(write_grid(w, Some(&g), &g.plain(), &b, dims.unwrap_or(g.dims), jog.unwrap_or(g.jog))?))
}
