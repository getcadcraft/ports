//! shapes-shelf-stud.js (0.17.0; 0.16 MW.1265, MW.1718) — the studded building brick of the Shapes shelf, and the pieces cut from
//! it (stud holes, the hollow underside, the studs alone). Pure geometry: [`stud_fix`], [`stud_brick_plan`], [`stud_brick`],
//! [`piece_plan`], [`stud_holes`], [`studs_only`], [`stud_under`], with the recipes' size limits ([`stud_clamp_sizes`],
//! [`stud_default_sizes`]) and the whole-count scale ([`stud_whole_scaled`], the `wholeScaled` of shapes-shelf.js for these four
//! recipes).
//!
//! Sizes: `kind` (0 brick, 1 plate, 2 tile, 3 slope, 4 round), `nx` studs across (y), `ny` studs along (x), `plates` (height),
//! `pitch`, `plateh`, `studd`, `studh`, `swall`, `fit` (all metres), `bscale` (0, 1, 2 = 1x, 2x, 4x, multiplies every length).
//! The arithmetic is the JS's, in `f64`, in the same order; `Math.round` is `floor(x + .5)`.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, SQRT_2};

use crate::shapeshelf::Shape;

/// The kind names of the `kind` choice.
pub const STUD_KINDS: [&str; 5] = ["brickkind", "platekind", "tilekind", "slopekind", "roundkind"];
/// The names of the `bscale` choice.
pub const STUD_SCALES: [&str; 3] = ["x1", "x2", "x4"];
/// The recipes that carry a stud fit.
pub const STUD_IDS: [&str; 4] = ["studBrick", "studHoles", "studUnder", "studsOnly"];
/// How far a piece reaches below z = 0, so that a cut leaves no skin and a union has no faces that merely touch.
pub const SUNK: f64 = 0.0002;
const FACTOR: [f64; 3] = [1.0, 2.0, 4.0];
/// The sides of a stud or a tube.
const SIDES: usize = 16;

fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// The size record of the recipes (every size of a brick; a piece leaves out what it does not show).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StudSizes {
    pub kind: f64,
    pub nx: f64,
    pub ny: f64,
    pub plates: f64,
    pub fit: f64,
    pub bscale: f64,
    pub pitch: f64,
    pub plateh: f64,
    pub studd: f64,
    pub studh: f64,
    pub swall: f64,
    pub hollow: f64,
}
impl Default for StudSizes {
    /// `{ ...defaultSizes('studBrick'), hollow: 0 }`.
    fn default() -> Self {
        StudSizes {
            kind: 0.0,
            nx: 2.0,
            ny: 4.0,
            plates: 3.0,
            fit: 0.0001,
            bscale: 0.0,
            pitch: 0.008,
            plateh: 0.0032,
            studd: 0.0048,
            studh: 0.0017,
            swall: 0.0015,
            hollow: 0.0,
        }
    }
}
impl StudSizes {
    /// The sizes of a `{key: number}` record; a missing key is NaN (the JS's `undefined`).
    pub fn from_map(m: &HashMap<String, f64>) -> Self {
        let g = |k: &str| m.get(k).copied().unwrap_or(f64::NAN);
        StudSizes {
            kind: g("kind"),
            nx: g("nx"),
            ny: g("ny"),
            plates: g("plates"),
            fit: g("fit"),
            bscale: g("bscale"),
            pitch: g("pitch"),
            plateh: g("plateh"),
            studd: g("studd"),
            studh: g("studh"),
            swall: g("swall"),
            hollow: g("hollow"),
        }
    }
    fn get(&self, k: &str) -> f64 {
        match k {
            "kind" => self.kind,
            "nx" => self.nx,
            "ny" => self.ny,
            "plates" => self.plates,
            "fit" => self.fit,
            "bscale" => self.bscale,
            "pitch" => self.pitch,
            "plateh" => self.plateh,
            "studd" => self.studd,
            "studh" => self.studh,
            "swall" => self.swall,
            _ => self.hollow,
        }
    }
    fn set(&mut self, k: &str, v: f64) {
        match k {
            "kind" => self.kind = v,
            "nx" => self.nx = v,
            "ny" => self.ny = v,
            "plates" => self.plates = v,
            "fit" => self.fit = v,
            "bscale" => self.bscale = v,
            "pitch" => self.pitch = v,
            "plateh" => self.plateh = v,
            "studd" => self.studd = v,
            "studh" => self.studh = v,
            "swall" => self.swall = v,
            _ => self.hollow = v,
        }
    }
}

/// One size of a recipe: key, default, limits, whether it is rounded to a whole number.
struct P(&'static str, f64, f64, f64, bool);

const BRICK: [P; 11] = [
    P("kind", 0.0, 0.0, 4.0, true),
    P("nx", 2.0, 1.0, 16.0, true),
    P("ny", 4.0, 1.0, 48.0, true),
    P("plates", 3.0, 1.0, 36.0, true),
    P("fit", 0.0001, 0.0, 0.0005, false),
    P("bscale", 0.0, 0.0, 2.0, true),
    P("pitch", 0.008, 0.002, 0.05, false),
    P("plateh", 0.0032, 0.001, 0.02, false),
    P("studd", 0.0048, 0.001, 0.04, false),
    P("studh", 0.0017, 0.0005, 0.02, false),
    P("swall", 0.0015, 0.0003, 0.01, false),
];
const HOLLOW: P = P("hollow", 0.0, 0.0, 0.1, false);

/// The keys of each recipe, in order.
fn keys_of(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "studBrick" => &["kind", "nx", "ny", "plates", "fit", "bscale", "pitch", "plateh", "studd", "studh", "swall"],
        "studHoles" | "studsOnly" => &["nx", "ny", "fit", "bscale", "pitch", "studd", "studh"],
        "studUnder" => &["nx", "ny", "hollow", "fit", "bscale", "pitch", "studd", "plateh", "swall"],
        _ => return None,
    })
}
/// The keys of recipe `id` in the order the recipe lists its sizes (`None` for another id).
pub fn stud_keys(id: &str) -> Option<&'static [&'static str]> {
    keys_of(id)
}
fn param(k: &str) -> Option<&'static P> {
    if k == "hollow" { Some(&HOLLOW) } else { BRICK.iter().find(|p| p.0 == k) }
}

/// `defaultSizes(id)` of the four recipes: the sizes the recipe has (`None` for another id).
pub fn stud_default_sizes(id: &str) -> Option<HashMap<String, f64>> {
    let keys = keys_of(id)?;
    Some(keys.iter().filter_map(|k| param(k)).map(|p| (p.0.to_string(), p.1)).collect())
}

/// `clampSizes(id, sizes)`: every size of the recipe forced into its limits (a missing or non-number size takes the default),
/// then the recipe's `fix` (a brick only). `None` for another id.
pub fn stud_clamp_sizes(id: &str, sizes: &HashMap<String, f64>) -> Option<HashMap<String, f64>> {
    let keys = keys_of(id)?;
    let mut out = StudSizes::default();
    let given = StudSizes::from_map(sizes);
    for k in keys {
        let q = param(k)?;
        let mut v = given.get(k);
        if !v.is_finite() {
            v = q.1;
        }
        if q.4 {
            v = round(v);
        }
        out.set(k, q.2.max(q.3.min(v)));
    }
    if id == "studBrick" {
        out = stud_fix(out);
    }
    Some(keys.iter().map(|k| ((*k).to_string(), out.get(k))).collect())
}

/// What `wholeSizes(id)` says of one count: the step (the length of one) and whether the kind fixes it.
pub fn stud_whole_step(key: &str, s: &StudSizes) -> Option<f64> {
    let k = factor(s.bscale);
    match key {
        "nx" | "ny" => Some(s.pitch * k),
        "plates" => Some(s.plateh * k),
        _ => None,
    }
}
fn whole_fixed(id: &str, key: &str, s: &StudSizes) -> bool {
    id == "studBrick" && ((key == "plates" && s.kind == 1.0) || ((key == "nx" || key == "ny") && s.kind == 4.0))
}

/// `wholeScaled(id, sizes, f)`: the sizes after the shape is made `f = [x, y, z]` times as long along its own axes: each whole
/// count becomes the nearest whole number, at least one. `None` for another id (or one without counts).
pub fn stud_whole_scaled(id: &str, sizes: &HashMap<String, f64>, f: [f64; 3]) -> Option<HashMap<String, f64>> {
    let keys = keys_of(id)?;
    let mut out = stud_clamp_sizes(id, sizes)?;
    // `dir` of each count: nx → y, ny → x, plates → z
    for k in keys {
        let dir = match *k {
            "nx" => f[1],
            "ny" => f[0],
            "plates" => f[2],
            _ => continue,
        };
        let cur = StudSizes::from_map(&out);
        let fixed = whole_fixed(id, k, &cur);
        if dir.is_finite() && !fixed {
            if let Some(v) = out.get_mut(*k) {
                *v = round(*v * dir);
            }
        }
    }
    stud_clamp_sizes(id, &out)
}

/// `studFix(s)`: the counts a kind fixes (a plate is 1 plate high, a round brick is 1 x 1 studs).
pub fn stud_fix(mut s: StudSizes) -> StudSizes {
    if s.kind == 1.0 {
        s.plates = 1.0;
    }
    if s.kind == 4.0 {
        s.nx = 1.0;
        s.ny = 1.0;
    }
    s
}

fn factor(bscale: f64) -> f64 {
    // `FACTOR[p.bscale] || 1`: only 0, 1, 2 index the table
    if bscale == 0.0 || bscale == 1.0 || bscale == 2.0 { FACTOR.get(bscale as usize).copied().unwrap_or(1.0) } else { 1.0 }
}

/// The plan of a studded brick, in metres.
#[derive(Debug, Clone, PartialEq)]
pub struct StudPlan {
    pub kind: f64,
    pub nx: f64,
    pub ny: f64,
    pub plates: f64,
    pub pitch: f64,
    pub plateh: f64,
    /// Along x.
    pub l: f64,
    /// Across y.
    pub w: f64,
    pub h: f64,
    pub wall: f64,
    pub roof: f64,
    pub fit: f64,
    pub studs: Vec<[f64; 2]>,
    pub tubes: Vec<[f64; 2]>,
    pub stud_r: f64,
    pub stud_h: f64,
    pub tube_r: f64,
    pub tube_ri: f64,
    pub roof_z: f64,
    pub inset: f64,
}

/// `studBrickPlan(sizes)`: the plan of a brick of these sizes (as given: the caller clamps).
pub fn stud_brick_plan(sizes: &StudSizes) -> StudPlan {
    let p = stud_fix(*sizes);
    let k = factor(p.bscale);
    let (kind, nx, ny, plates) = (p.kind, p.nx, p.ny, p.plates);
    let pitch = p.pitch * k;
    let plateh = p.plateh * k;
    let fit = p.fit * k;
    let (l, w, h) = (ny * pitch, nx * pitch, plates * plateh);
    let wall = (p.swall * k - fit).min(0.3 * pitch).max(0.02 * pitch);
    let roof = (p.swall * k).min(0.5 * h).min(0.3 * pitch);
    let stud_r = (p.studd * k).min(0.9 * pitch) / 2.0;
    let stud_h = p.studh * k;
    let tube_r = ((pitch * SQRT_2 - p.studd * k - fit) / 2.0).min(0.48 * pitch).min(pitch - wall - 0.02 * pitch);
    let tube_ri = stud_r.min(tube_r * 0.8);
    // a slope: the front long side (-y) is cut at 45 degrees above the first plate, leaving at least a stud row
    let inset = if kind == 3.0 { 0f64.max((h - plateh).min((w - pitch).max(w / 2.0))) } else { 0.0 };
    let mut roof_z = h - roof;
    if inset > 0.0 {
        roof_z = (roof_z.min(h - inset + wall - roof * SQRT_2)).max(0.25 * (h - inset));
    }
    let (mut studs, mut tubes) = (Vec::new(), Vec::new());
    if kind != 2.0 {
        for j in 0..nx as usize {
            let y = -w / 2.0 + (j as f64 + 0.5) * pitch;
            if inset > 0.0 && y - stud_r < -w / 2.0 + inset + 1e-7 {
                continue; // only on the flat part
            }
            for i in 0..ny as usize {
                studs.push([-l / 2.0 + (i as f64 + 0.5) * pitch, y]);
            }
        }
    }
    if kind != 4.0 && tube_r > 0.1 * pitch {
        for j in 1..nx as usize {
            for i in 1..ny as usize {
                tubes.push([-l / 2.0 + i as f64 * pitch, -w / 2.0 + j as f64 * pitch]);
            }
        }
    }
    StudPlan { kind, nx, ny, plates, pitch, plateh, l, w, h, wall, roof, fit, studs, tubes, stud_r, stud_h, tube_r, tube_ri, roof_z, inset }
}

// ---------- the mesh ----------

struct Builder {
    pts: Vec<[f64; 3]>,
    faces: Vec<Vec<usize>>,
    seen: HashMap<(i64, i64, i64), usize>,
}
impl Builder {
    fn new() -> Self {
        Builder { pts: Vec::new(), faces: Vec::new(), seen: HashMap::new() }
    }
    fn v(&mut self, x: f64, y: f64, z: f64) -> usize {
        let k = (round(x * 1e9) as i64, round(y * 1e9) as i64, round(z * 1e9) as i64);
        if let Some(&i) = self.seen.get(&k) {
            return i;
        }
        let i = self.pts.len();
        self.seen.insert(k, i);
        self.pts.push([x, y, z]);
        i
    }
    fn face(&mut self, mut f: Vec<usize>, flip: bool) {
        if flip {
            f.reverse();
        }
        self.faces.push(f);
    }
    fn done(self) -> Shape {
        Shape { pts: self.pts, faces: self.faces }
    }
}

/// A point of a line for [`zipper`]: `[u, x, y, z]` with u rising.
type Q = [f64; 4];

fn ix(v: &[usize], i: usize) -> usize {
    v.get(i).copied().unwrap_or(0)
}
fn fx(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(0.0)
}

/// The triangles between two parallel lines of points: the outside is along u × (towards b). No zero-width triangle, however
/// unevenly the two lines are divided.
fn zipper(s: &mut Builder, a: &[Q], b: &[Q], flip: bool) {
    let aa: Vec<usize> = a.iter().map(|q| s.v(q[1], q[2], q[3])).collect();
    let bb: Vec<usize> = b.iter().map(|q| s.v(q[1], q[2], q[3])).collect();
    let (mut i, mut j) = (0usize, 0usize);
    while i + 1 < a.len() || j + 1 < b.len() {
        let a_next = a.get(i + 1).map(|q| q[0]);
        let b_next = b.get(j + 1).map(|q| q[0]);
        let take_a = match (a_next, b_next) {
            (Some(au), Some(bu)) => au <= bu,
            (Some(_), None) => true,
            _ => false,
        };
        if take_a {
            s.face(vec![ix(&aa, i), ix(&aa, i + 1), ix(&bb, j)], flip);
            i += 1;
        } else {
            s.face(vec![ix(&aa, i), ix(&bb, j + 1), ix(&bb, j)], flip);
            j += 1;
        }
    }
}

fn ring(s: &mut Builder, cx: f64, cy: f64, r: f64, z: f64, n: usize) -> Vec<usize> {
    (0..n)
        .map(|m| {
            let a = (2.0 * PI * m as f64) / n as f64;
            s.v(cx + r * a.cos(), cy + r * a.sin(), z)
        })
        .collect()
}

/// The rectangle x0..x1, y0..y1 at height z with a round hole (the ring `c` of SIDES points), facing up (or down with flip).
fn holed(s: &mut Builder, x0: f64, x1: f64, y0: f64, y1: f64, z: f64, c: &[usize], flip: bool) {
    let corner = [s.v(x1, y1, z), s.v(x0, y1, z), s.v(x0, y0, z), s.v(x1, y0, z)];
    let q = SIDES / 4;
    for k in 0..4usize {
        for i in 0..q {
            s.face(vec![ix(&corner, k), ix(c, (k * q + i + 1) % SIDES), ix(c, k * q + i)], flip);
        }
        s.face(vec![ix(&corner, k), ix(&corner, (k + 1) % 4), ix(c, ((k + 1) * q) % SIDES)], flip);
    }
}

/// The wall of a round bar between two rings (outward; inward with flip).
fn band(s: &mut Builder, low: &[usize], high: &[usize], flip: bool) {
    let n = low.len();
    for m in 0..n {
        let o = (m + 1) % n;
        s.face(vec![ix(low, m), ix(low, o), ix(high, o), ix(high, m)], flip);
    }
}

fn add_stud(s: &mut Builder, p: &StudPlan, x: f64, y: f64, base: &[usize]) {
    let top = ring(s, x, y, p.stud_r, p.h + p.stud_h, SIDES);
    band(s, base, &top, false);
    s.face(top, false);
}

/// A round brick: a cylinder one stud across, hollow underneath, one stud on top.
fn round_brick(p: &StudPlan) -> Shape {
    let mut s = Builder::new();
    let (r, ri, n) = (p.pitch / 2.0, p.pitch / 2.0 - p.wall, SIDES * 2);
    let low = ring(&mut s, 0.0, 0.0, r, 0.0, n);
    let high = ring(&mut s, 0.0, 0.0, r, p.h, n);
    band(&mut s, &low, &high, false);
    let stud = ring(&mut s, 0.0, 0.0, p.stud_r, p.h, SIDES);
    for m in 0..SIDES {
        let o = (m + 1) % SIDES;
        s.face(vec![ix(&high, 2 * m), ix(&high, 2 * m + 1), ix(&stud, m)], false);
        s.face(vec![ix(&high, 2 * m + 1), ix(&stud, o), ix(&stud, m)], false);
        s.face(vec![ix(&high, 2 * m + 1), ix(&high, (2 * m + 2) % n), ix(&stud, o)], false);
    }
    add_stud(&mut s, p, 0.0, 0.0, &stud);
    let mouth = ring(&mut s, 0.0, 0.0, ri, 0.0, n);
    let ceil = ring(&mut s, 0.0, 0.0, ri, p.roof_z, n);
    for m in 0..n {
        let o = (m + 1) % n;
        s.face(vec![ix(&low, m), ix(&low, o), ix(&mouth, o), ix(&mouth, m)], true);
    }
    band(&mut s, &mouth, &ceil, true);
    s.face(ceil, true);
    s.done()
}

fn cuts(a: f64, b: f64, o: f64, n: f64, pitch: f64, has_tubes: bool) -> Vec<f64> {
    let mut v = vec![a];
    if has_tubes {
        let count = (n - 2.0).max(0.0) as usize;
        v.extend((0..count).map(|i| o + (i as f64 + 1.5) * pitch));
    }
    v.push(b);
    v
}

/// The four sides of the cavity as lines with u rising counter-clockwise round it.
#[allow(clippy::too_many_arguments)]
fn cavity_sides(cx: &[f64], cy: &[f64], ix0: f64, ix1: f64, iy0: f64, iy1: f64, z: f64) -> [Vec<Q>; 4] {
    [
        cx.iter().map(|&x| [x, x, iy0, z]).collect(),
        cy.iter().map(|&y| [y, ix1, y, z]).collect(),
        cx.iter().map(|&x| [-x, x, iy1, z]).rev().collect(),
        cy.iter().map(|&y| [-y, ix0, y, z]).rev().collect(),
    ]
}

/// `studBrick(sizes)`: one closed solid, outward, standing on z = 0, centred on x = 0 and y = 0 (sizes as given: the caller
/// clamps).
pub fn stud_brick(sizes: &StudSizes) -> Shape {
    let p = stud_brick_plan(sizes);
    if p.kind == 4.0 {
        return round_brick(&p);
    }
    let mut s = Builder::new();
    let (l, w, h, pitch, nx, ny, inset) = (p.l, p.w, p.h, p.pitch, p.nx, p.ny, p.inset);
    let (x0, x1, y0, y1) = (-l / 2.0, l / 2.0, -w / 2.0, w / 2.0);
    let (yf, z0) = (y0 + inset, h - inset);
    let nyu = ny as usize;
    let nxu = nx as usize;
    let xs: Vec<f64> = (0..=nyu).map(|i| if i == nyu { x1 } else { x0 + i as f64 * pitch }).collect();
    let rows: Vec<f64> = (0..=nxu).map(|j| if j == nxu { y1 } else { y0 + j as f64 * pitch }).collect();
    let ys: Vec<f64> = if inset > 0.0 {
        let mut v = vec![yf];
        v.extend(rows.iter().copied().filter(|&y| y > yf + 1e-7));
        v
    } else {
        rows.clone()
    };

    // the top, stud by stud
    let studded: HashSet<(i64, i64)> =
        p.studs.iter().map(|q| (round((q[0] - x0) / pitch - 0.5) as i64, round((q[1] - y0) / pitch - 0.5) as i64)).collect();
    for j in 0..ys.len().saturating_sub(1) {
        let (ya, yb) = (fx(&ys, j), fx(&ys, j + 1));
        let row = (((ya + yb) / 2.0 - y0) / pitch).floor();
        for i in 0..nyu {
            let (xa, xb) = (fx(&xs, i), fx(&xs, i + 1));
            if studded.contains(&(i as i64, row as i64)) {
                let cx = x0 + (i as f64 + 0.5) * pitch;
                let cy = y0 + (row + 0.5) * pitch;
                let base = ring(&mut s, cx, cy, p.stud_r, h, SIDES);
                holed(&mut s, xa, xb, ya, yb, h, &base, false);
                add_stud(&mut s, &p, cx, cy, &base);
            } else {
                let f = vec![s.v(xa, ya, h), s.v(xb, ya, h), s.v(xb, yb, h), s.v(xa, yb, h)];
                s.face(f, false);
            }
        }
    }

    // the outside walls, each walked so that u x up points out
    let front = |z: f64| -> Vec<Q> { vec![[x0, x0, y0, z], [x1, x1, y0, z]] };
    let side_r = |list: &[f64], z: f64| -> Vec<Q> { list.iter().map(|&y| [y, x1, y, z]).collect() };
    let side_l = |list: &[f64], z: f64| -> Vec<Q> { list.iter().map(|&y| [-y, x0, y, z]).rev().collect() };
    let back = |z: f64| -> Vec<Q> { vec![[-x1, x1, y1, z], [-x0, x0, y1, z]] };
    let back_top: Vec<Q> = xs.iter().map(|&x| [-x, x, y1, h]).rev().collect();
    let ends = [y0, y1];
    if inset > 0.0 {
        zipper(&mut s, &back(0.0), &back(z0), false);
        zipper(&mut s, &back(z0), &back_top, false);
        zipper(&mut s, &front(0.0), &front(z0), false);
        let ft: Vec<Q> = xs.iter().map(|&x| [x, x, yf, h]).collect();
        zipper(&mut s, &front(z0), &ft, false);
        zipper(&mut s, &side_r(&ends, 0.0), &side_r(&ends, z0), false);
        zipper(&mut s, &side_r(&ends, z0), &side_r(&ys, h), false);
        zipper(&mut s, &side_l(&ends, 0.0), &side_l(&ends, z0), false);
        zipper(&mut s, &side_l(&ends, z0), &side_l(&ys, h), false);
    } else {
        zipper(&mut s, &back(0.0), &back_top, false);
        let ft: Vec<Q> = xs.iter().map(|&x| [x, x, y0, h]).collect();
        zipper(&mut s, &front(0.0), &ft, false);
        zipper(&mut s, &side_r(&ends, 0.0), &side_r(&ys, h), false);
        zipper(&mut s, &side_l(&ends, 0.0), &side_l(&ys, h), false);
    }

    // underneath: the rim, the cavity's walls, its ceiling and the tubes
    let t = p.wall;
    let (ix0, ix1, iy0, iy1) = (x0 + t, x1 - t, y0 + t, y1 - t);
    let zc = p.roof_z;
    let has_tubes = !p.tubes.is_empty();
    let cx = cuts(ix0, ix1, x0, ny, pitch, has_tubes);
    let cy = cuts(iy0, iy1, y0, nx, pitch, has_tubes);
    let outer: [Vec<Q>; 4] = [
        vec![[x0, x0, y0, 0.0], [x1, x1, y0, 0.0]],
        vec![[y0, x1, y0, 0.0], [y1, x1, y1, 0.0]],
        vec![[-x1, x1, y1, 0.0], [-x0, x0, y1, 0.0]],
        vec![[-y1, x0, y1, 0.0], [-y0, x0, y0, 0.0]],
    ];
    let low = cavity_sides(&cx, &cy, ix0, ix1, iy0, iy1, 0.0);
    let high = cavity_sides(&cx, &cy, ix0, ix1, iy0, iy1, zc);
    for k in 0..4usize {
        if let (Some(o), Some(lo), Some(hi)) = (outer.get(k), low.get(k), high.get(k)) {
            zipper(&mut s, o, lo, true);
            zipper(&mut s, lo, hi, true);
        }
    }
    for j in 0..cy.len().saturating_sub(1) {
        for i in 0..cx.len().saturating_sub(1) {
            let (xa, xb, ya, yb) = (fx(&cx, i), fx(&cx, i + 1), fx(&cy, j), fx(&cy, j + 1));
            if !has_tubes {
                let f = vec![s.v(xa, ya, zc), s.v(xb, ya, zc), s.v(xb, yb, zc), s.v(xa, yb, zc)];
                s.face(f, true);
                continue;
            }
            let Some(tb) = p.tubes.get(j * (nyu.saturating_sub(1)) + i) else { continue };
            let (tx, ty) = (tb[0], tb[1]);
            let o_top = ring(&mut s, tx, ty, p.tube_r, zc, SIDES);
            let o_low = ring(&mut s, tx, ty, p.tube_r, 0.0, SIDES);
            let i_top = ring(&mut s, tx, ty, p.tube_ri, zc, SIDES);
            let i_low = ring(&mut s, tx, ty, p.tube_ri, 0.0, SIDES);
            holed(&mut s, xa, xb, ya, yb, zc, &o_top, true);
            band(&mut s, &o_low, &o_top, false);
            band(&mut s, &i_low, &i_top, true);
            for m in 0..SIDES {
                let o = (m + 1) % SIDES;
                s.face(vec![ix(&o_low, m), ix(&o_low, o), ix(&i_low, o), ix(&i_low, m)], true);
            }
            s.face(i_top, true);
        }
    }
    s.done()
}

// ---------- 0.16 MW.1718: the brick's studs, stud holes and hollow underside as pieces of their own ----------

/// The plan of a piece (the brick's own, one plate high) with the hole size and depth.
#[derive(Debug, Clone, PartialEq)]
pub struct PiecePlan {
    pub plan: StudPlan,
    pub hole_r: f64,
    pub hole_h: f64,
    /// That of the holes or of the hollow (`hollow`; 0 = as under a plate).
    pub depth: f64,
}

/// `piecePlan(sizes)`: `sizes` holds every size of a brick (the caller fills what the piece does not show).
pub fn piece_plan(sizes: &StudSizes) -> PiecePlan {
    let plan = stud_brick_plan(&StudSizes { kind: 0.0, plates: 1.0, ..*sizes });
    let k = factor(sizes.bscale);
    let hole_r = (plan.stud_r + plan.fit / 2.0).min(0.49 * plan.pitch);
    let hole_h = plan.stud_h + plan.fit;
    let depth = if sizes.hollow > 0.0 { sizes.hollow * k } else { plan.roof_z };
    PiecePlan { plan, hole_r, hole_h, depth }
}

/// A closed round bar from z0 to z1.
fn cylinder(s: &mut Builder, x: f64, y: f64, r: f64, z0: f64, z1: f64) {
    let low = ring(s, x, y, r, z0, SIDES);
    let high = ring(s, x, y, r, z1, SIDES);
    s.face(low.clone(), true);
    band(s, &low, &high, false);
    s.face(high, false);
}

fn rods(p: &PiecePlan, r: f64, z1: f64) -> Shape {
    let mut s = Builder::new();
    for q in &p.plan.studs {
        cylinder(&mut s, q[0], q[1], r, -SUNK, z1);
    }
    s.done()
}

/// `studHoles(sizes)`: cutter, a hole for every stud, wider than the stud and deeper than it is high by the fit.
pub fn stud_holes(sizes: &StudSizes) -> Shape {
    let p = piece_plan(sizes);
    rods(&p, p.hole_r, p.hole_h)
}

/// `studsOnly(sizes)`: the studs alone, as the brick makes them.
pub fn studs_only(sizes: &StudSizes) -> Shape {
    let p = piece_plan(sizes);
    rods(&p, p.plan.stud_r, p.plan.stud_h)
}

/// `studUnder(sizes)`: cutter, the hollow under a brick as a body (a round hole where each tube stands, the tube's core a shell
/// of its own inside it).
pub fn stud_under(sizes: &StudSizes) -> Shape {
    let pp = piece_plan(sizes);
    let (p, depth) = (&pp.plan, pp.depth);
    let mut s = Builder::new();
    let (l, w, pitch, nx, ny, wall) = (p.l, p.w, p.pitch, p.nx, p.ny, p.wall);
    let (ix0, ix1, iy0, iy1) = (-l / 2.0 + wall, l / 2.0 - wall, -w / 2.0 + wall, w / 2.0 - wall);
    let has_tubes = !p.tubes.is_empty();
    let cx = cuts(ix0, ix1, -l / 2.0, ny, pitch, has_tubes);
    let cy = cuts(iy0, iy1, -w / 2.0, nx, pitch, has_tubes);
    let low = cavity_sides(&cx, &cy, ix0, ix1, iy0, iy1, -SUNK);
    let high = cavity_sides(&cx, &cy, ix0, ix1, iy0, iy1, depth);
    for k in 0..4usize {
        if let (Some(lo), Some(hi)) = (low.get(k), high.get(k)) {
            zipper(&mut s, lo, hi, false);
        }
    }
    let nyu = ny as usize;
    for j in 0..cy.len().saturating_sub(1) {
        for i in 0..cx.len().saturating_sub(1) {
            let (xa, xb, ya, yb) = (fx(&cx, i), fx(&cx, i + 1), fx(&cy, j), fx(&cy, j + 1));
            if !has_tubes {
                let top = vec![s.v(xa, ya, depth), s.v(xb, ya, depth), s.v(xb, yb, depth), s.v(xa, yb, depth)];
                s.face(top, false);
                let bot = vec![s.v(xa, ya, -SUNK), s.v(xb, ya, -SUNK), s.v(xb, yb, -SUNK), s.v(xa, yb, -SUNK)];
                s.face(bot, true);
                continue;
            }
            let Some(tb) = p.tubes.get(j * nyu.saturating_sub(1) + i) else { continue };
            let (tx, ty) = (tb[0], tb[1]);
            let top = ring(&mut s, tx, ty, p.tube_r, depth, SIDES);
            let foot = ring(&mut s, tx, ty, p.tube_r, -SUNK, SIDES);
            holed(&mut s, xa, xb, ya, yb, depth, &top, false);
            holed(&mut s, xa, xb, ya, yb, -SUNK, &foot, true);
            band(&mut s, &foot, &top, true);
            cylinder(&mut s, tx, ty, p.tube_ri, -SUNK, depth);
        }
    }
    s.done()
}
