//! earthwork.js (0.17.0): the earthwork balancer (0.8 EG.70): the level (and, if allowed, the tilt) of a pad or a graded area so the
//! cut just fills the fill, then how the dirt moves: which cut goes to which fill, how far, and what is left over to take away or
//! bring in. A CELL is a ground sample `{ x, y, zg }` (project units, inside the area; each stands for `area` of ground). The design
//! surface at a cell is `design(x, y, z0)`. dz = design - ground (+ = fill). `factor` is the cut's usable fraction after swell and
//! shrink: balanced means cut x factor = fill. The haul plan is a minimum-cost transport (successive shortest paths) between blocks
//! of cut and of fill by straight-line distance.

use crate::js;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

/// A ground sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub x: f64,
    pub y: f64,
    pub zg: f64,
}
impl Cell {
    pub fn to_value(self) -> Value {
        json!({ "x": js::jnum(self.x), "y": js::jnum(self.y), "zg": js::jnum(self.zg) })
    }
}
/// The design surface: its level at (x, y) for a base level z0.
pub type Design<'a> = &'a dyn Fn(f64, f64, f64) -> f64;

fn inside(x: f64, y: f64, poly: &[(f64, f64)]) -> bool {
    let mut ins = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (p, q) = (poly[i], poly[j]);
        if (p.1 > y) != (q.1 > y) && x < ((q.0 - p.0) * (y - p.1)) / (q.1 - p.1) + p.0 {
            ins = !ins;
        }
        j = i;
    }
    ins
}
/// `cellsInside(ground, polygon, { cell })`: the ground sampled on a grid inside the polygon; returns the cells and the cell size.
pub fn cells_inside(ground: &dyn Fn(f64, f64) -> Option<f64>, polygon: &[(f64, f64)], cell: Option<f64>) -> (Vec<Cell>, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in polygon {
        x0 = js::min(x0, p.0);
        y0 = js::min(y0, p.1);
        x1 = js::max(x1, p.0);
        y1 = js::max(y1, p.1);
    }
    if !(x1 > x0 && y1 > y0) {
        return (Vec::new(), f64::NAN);
    }
    let c = match cell {
        Some(c) if c > 0.0 => c,
        _ => (((x1 - x0) * (y1 - y0)) / 20000.0).sqrt(),
    };
    let mut out = Vec::new();
    let mut y = y0 + c / 2.0;
    while y < y1 {
        let mut x = x0 + c / 2.0;
        while x < x1 {
            if inside(x, y, polygon) {
                if let Some(z) = ground(x, y).filter(|z| z.is_finite()) {
                    out.push(Cell { x, y, zg: z });
                }
            }
            x += c;
        }
        y += c;
    }
    (out, c)
}

/// What `volumes` gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vols {
    pub cut: f64,
    pub fill: f64,
    pub usable: f64,
    pub net: f64,
}
/// `volumes(cells, designOf, z0, { area, factor })`: net = usable cut - fill (+ = spare dirt).
pub fn volumes(cells: &[Cell], design: Design, z0: f64, area: f64, factor: f64) -> Vols {
    let (mut cut, mut fill) = (0.0, 0.0);
    for p in cells {
        let dz = design(p.x, p.y, z0) - p.zg;
        if dz > 0.0 {
            fill += dz;
        } else {
            cut -= dz;
        }
    }
    cut *= area;
    fill *= area;
    Vols { cut, fill, usable: cut * factor, net: cut * factor - fill }
}

/// What `balanceLevel` gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balance {
    pub z0: f64,
    pub cut: f64,
    pub fill: f64,
    pub net: f64,
    pub ok: bool,
}
impl Balance {
    pub fn to_value(self) -> Value {
        json!({ "z0": js::jnum(self.z0), "cut": js::jnum(self.cut), "fill": js::jnum(self.fill), "net": js::jnum(self.net), "ok": self.ok })
    }
}
/// `balanceLevel(cells, designOf, { area, factor, lo, hi })`: bisection on the sign of net (it falls as z0 rises).
pub fn balance_level(cells: &[Cell], design: Design, area: f64, factor: f64, lo: Option<f64>, hi: Option<f64>) -> Balance {
    if cells.is_empty() {
        return Balance { z0: 0.0, cut: 0.0, fill: 0.0, net: 0.0, ok: false };
    }
    let (mut a, mut b) = match (lo, hi) {
        (Some(a), Some(b)) => (a, b),
        _ => {
            let (mut mn, mut mx) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in cells {
                let d = design(p.x, p.y, 0.0);
                mn = js::min(mn, p.zg - d);
                mx = js::max(mx, p.zg - d);
            }
            (mn - 1.0, mx + 1.0)
        }
    };
    for _ in 0..80 {
        let m = (a + b) / 2.0;
        if volumes(cells, design, m, area, factor).net > 0.0 {
            a = m;
        } else {
            b = m;
        }
    }
    let z0 = (a + b) / 2.0;
    let v = volumes(cells, design, z0, area, factor);
    Balance { z0, cut: v.cut, fill: v.fill, net: v.net, ok: true }
}

/// `planeOf({ cx, cy, gx, gy })`: a plane that rises gx in x and gy in y (rise/run).
pub fn plane_of(cx: f64, cy: f64, gx: f64, gy: f64) -> impl Fn(f64, f64, f64) -> f64 {
    move |x, y, z0| z0 + gx * (x - cx) + gy * (y - cy)
}

/// `moment(cells, designOf, z0, area, factor)` → (m, vol).
pub fn moment(cells: &[Cell], design: Design, z0: f64, area: f64, factor: f64) -> (f64, f64) {
    let (mut cv, mut cx, mut cy, mut fv, mut fx, mut fy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in cells {
        let dz = design(p.x, p.y, z0) - p.zg;
        if dz < 0.0 {
            cv -= dz;
            cx -= dz * p.x;
            cy -= dz * p.y;
        } else if dz > 0.0 {
            fv += dz;
            fx += dz * p.x;
            fy += dz * p.y;
        }
    }
    if !(cv > 0.0 && fv > 0.0) {
        return (0.0, js::min(cv, fv) * area);
    }
    let d = js::hypot(cx / cv - fx / fv, cy / cv - fy / fv);
    let vol = js::min(cv * factor, fv) * area;
    (vol * d, vol)
}

/// What `bestPlane` gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub z0: f64,
    pub gx: f64,
    pub gy: f64,
    pub cx: f64,
    pub cy: f64,
    pub cut: f64,
    pub fill: f64,
    pub net: f64,
    pub haul_moment: f64,
    pub grade: f64,
}
impl Plane {
    pub fn to_value(self) -> Value {
        json!({ "z0": js::jnum(self.z0), "gx": js::jnum(self.gx), "gy": js::jnum(self.gy), "cx": js::jnum(self.cx), "cy": js::jnum(self.cy), "cut": js::jnum(self.cut),
            "fill": js::jnum(self.fill), "net": js::jnum(self.net), "haulMoment": js::jnum(self.haul_moment), "grade": js::jnum(self.grade) })
    }
}
/// The options of `bestPlane`.
#[derive(Clone, Copy, Debug)]
pub struct PlaneOpts {
    pub area: f64,
    pub factor: f64,
    pub max_grade: f64,
    pub steps: i64,
    pub cx: Option<f64>,
    pub cy: Option<f64>,
    pub min_grade: f64,
}
impl Default for PlaneOpts {
    fn default() -> Self {
        PlaneOpts { area: 1.0, factor: 1.0, max_grade: 0.05, steps: 9, cx: None, cy: None, min_grade: 0.0 }
    }
}
#[derive(Clone, Copy)]
struct Score {
    gx: f64,
    gy: f64,
    b: Balance,
    haul_moment: f64,
}
/// `bestPlane(cells, opts)`: the level and tilt (each within +-maxGrade, total at most maxGrade) that balance with the least
/// free-haul moment. None when there are no cells (or the grade allowed is below zero: the JS stops there).
pub fn best_plane(cells: &[Cell], o: &PlaneOpts) -> Option<Plane> {
    if cells.is_empty() {
        return None;
    }
    let n = cells.len() as f64;
    let mx = o.cx.unwrap_or_else(|| cells.iter().fold(0.0, |s, p| s + p.x) / n);
    let my = o.cy.unwrap_or_else(|| cells.iter().fold(0.0, |s, p| s + p.y) / n);
    let score = |gx: f64, gy: f64| -> Option<Score> {
        if js::hypot(gx, gy) > o.max_grade + 1e-12 {
            return None;
        }
        let d = plane_of(mx, my, gx, gy);
        let b = balance_level(cells, &d, o.area, o.factor, None, None);
        Some(Score { gx, gy, b, haul_moment: moment(cells, &d, b.z0, o.area, o.factor).0 })
    };
    let mut best = score(0.0, 0.0)?;
    let half = (o.steps as f64 - 1.0) / 2.0;
    let mut step = o.max_grade / if half == 0.0 || half.is_nan() { 1.0 } else { half };
    let reach = o.steps.div_euclid(2);
    let mut round = 0;
    while round < 6 && o.max_grade > 0.0 {
        let mut moved = false;
        let base = best;
        for i in -reach..=reach {
            for j in -reach..=reach {
                if let Some(s) = score(base.gx + i as f64 * step, base.gy + j as f64 * step) {
                    if s.haul_moment < best.haul_moment - 1e-12 {
                        best = s;
                        moved = true;
                    }
                }
            }
        }
        step = if moved { step } else { step / 2.0 };
        if !moved && step < o.max_grade * 1e-4 {
            break;
        }
        if moved {
            step /= 2.0;
        }
        round += 1;
    }
    if o.min_grade > 0.0 && js::hypot(best.gx, best.gy) < o.min_grade {
        let mut b2: Option<Score> = None;
        for k in 0..16 {
            let a = (f64::from(k) * std::f64::consts::PI) / 8.0;
            if let Some(s) = score(a.cos() * o.min_grade, a.sin() * o.min_grade) {
                if b2.is_none_or(|b| s.haul_moment < b.haul_moment) {
                    b2 = Some(s);
                }
            }
        }
        if let Some(b) = b2 {
            best = b;
        }
    }
    Some(Plane {
        z0: best.b.z0,
        gx: best.gx,
        gy: best.gy,
        cx: mx,
        cy: my,
        cut: best.b.cut,
        fill: best.b.fill,
        net: best.b.net,
        haul_moment: best.haul_moment,
        grade: js::hypot(best.gx, best.gy),
    })
}

// ---------------------------------------------------------------------------
// Haul plan: min-cost transport between blocks of cut and blocks of fill

#[derive(Clone, Copy)]
struct Item {
    x: f64,
    y: f64,
    v: f64,
}
fn blocks_of(list: &[Item], n: f64) -> Vec<Item> {
    if list.len() as f64 <= n {
        return list.to_vec();
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in list {
        x0 = js::min(x0, p.x);
        y0 = js::min(y0, p.y);
        x1 = js::max(x1, p.x);
        y1 = js::max(y1, p.y);
    }
    let k = js::max(1.0, (n * 1.3).sqrt().ceil());
    let nz = |v: f64| if v == 0.0 || v.is_nan() { 1.0 } else { v };
    let (sx, sy) = (nz(x1 - x0) / k, nz(y1 - y0) / k);
    let mut index: HashMap<i64, usize> = HashMap::new();
    let mut acc: Vec<Item> = Vec::new();
    for p in list {
        let i = js::min(k - 1.0, ((p.x - x0) / sx).floor());
        let j = js::min(k - 1.0, ((p.y - y0) / sy).floor());
        let key = (j * k + i) as i64;
        let at = *index.entry(key).or_insert_with(|| {
            acc.push(Item { x: 0.0, y: 0.0, v: 0.0 });
            acc.len() - 1
        });
        acc[at].x += p.x * p.v;
        acc[at].y += p.y * p.v;
        acc[at].v += p.v;
    }
    acc.into_iter().filter(|b| b.v > 0.0).map(|b| Item { x: b.x / b.v, y: b.y / b.v, v: b.v }).collect()
}

/// `transport(supply, demand, cost)`: the transportation problem by successive shortest paths (Bellman-Ford on the residual
/// network). → the flows `(from, to, volume)` and the total moved.
pub fn transport(supply: &[f64], demand: &[f64], cost: &[Vec<f64>]) -> (Vec<(usize, usize, f64)>, f64) {
    let (n, m) = (supply.len(), demand.len());
    let nn = n + m + 2;
    let (s, t) = (n + m, n + m + 1);
    let mut to: Vec<usize> = Vec::new();
    let mut cap: Vec<f64> = Vec::new();
    let mut cst: Vec<f64> = Vec::new();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nn];
    let mut add = |u: usize, v: usize, c: f64, w: f64, to: &mut Vec<usize>, cap: &mut Vec<f64>, cst: &mut Vec<f64>| {
        adj[u].push(to.len());
        to.push(v);
        cap.push(c);
        cst.push(w);
        adj[v].push(to.len());
        to.push(u);
        cap.push(0.0);
        cst.push(-w);
    };
    for (i, sv) in supply.iter().enumerate() {
        add(s, i, *sv, 0.0, &mut to, &mut cap, &mut cst);
    }
    for (j, dv) in demand.iter().enumerate() {
        add(n + j, t, *dv, 0.0, &mut to, &mut cap, &mut cst);
    }
    let first = to.len();
    for (i, row) in cost.iter().enumerate().take(n) {
        for (j, c) in row.iter().enumerate().take(m) {
            add(i, n + j, f64::INFINITY, *c, &mut to, &mut cap, &mut cst);
        }
    }
    let mut flow = 0.0;
    let mut guard = 0;
    loop {
        let mut dist = vec![f64::INFINITY; nn];
        let mut prev = vec![usize::MAX; nn];
        let mut inq = vec![false; nn];
        let mut q: VecDeque<usize> = VecDeque::from([s]);
        dist[s] = 0.0;
        while let Some(u) = q.pop_front() {
            inq[u] = false;
            for &e in &adj[u] {
                if cap[e] > 1e-12 && dist[u] + cst[e] < dist[to[e]] - 1e-12 {
                    dist[to[e]] = dist[u] + cst[e];
                    prev[to[e]] = e;
                    if !inq[to[e]] {
                        inq[to[e]] = true;
                        q.push_back(to[e]);
                    }
                }
            }
        }
        if !dist[t].is_finite() {
            break;
        }
        let mut f = f64::INFINITY;
        let mut v = t;
        while v != s {
            f = js::min(f, cap[prev[v]]);
            v = to[prev[v] ^ 1];
        }
        let mut v = t;
        while v != s {
            cap[prev[v]] -= f;
            cap[prev[v] ^ 1] += f;
            v = to[prev[v] ^ 1];
        }
        flow += f;
        guard += 1;
        if guard > 50000 {
            break;
        }
    }
    let mut flows = Vec::new();
    for i in 0..n {
        for j in 0..m {
            let e = first + 2 * (i * m + j);
            let f = cap[e ^ 1];
            if f > 1e-9 {
                flows.push((i, j, f));
            }
        }
    }
    (flows, flow)
}

/// One move of dirt in a haul plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flow {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub vol: f64,
    pub dist: f64,
}
/// What `haulPlan` gives.
#[derive(Clone, Debug)]
pub struct Haul {
    pub flows: Vec<Flow>,
    pub moved: f64,
    pub haul: f64,
    pub avg: f64,
    pub spare: f64,
    pub short: f64,
    pub cut_total: f64,
    pub fill_total: f64,
    pub cut_blocks: usize,
    pub fill_blocks: usize,
}
impl Haul {
    pub fn to_value(&self) -> Value {
        json!({
            "flows": self.flows.iter().map(|f| json!({ "from": { "x": js::jnum(f.from.0), "y": js::jnum(f.from.1) }, "to": { "x": js::jnum(f.to.0), "y": js::jnum(f.to.1) }, "vol": js::jnum(f.vol), "dist": js::jnum(f.dist) })).collect::<Vec<_>>(),
            "moved": js::jnum(self.moved), "haul": js::jnum(self.haul), "avg": js::jnum(self.avg), "spare": js::jnum(self.spare), "short": js::jnum(self.short),
            "totals": { "cut": js::jnum(self.cut_total), "fill": js::jnum(self.fill_total) }, "blocks": { "cut": self.cut_blocks, "fill": self.fill_blocks },
        })
    }
}
/// `haulPlan(cells, designOf, z0, { area, factor, blocks, offsite })`: cells are grouped into at most `blocks` blocks of cut and of fill.
pub fn haul_plan(cells: &[Cell], design: Design, z0: f64, area: f64, factor: f64, blocks: f64, offsite: Option<f64>) -> Haul {
    let (mut cuts, mut fills) = (Vec::new(), Vec::new());
    for p in cells {
        let dz = design(p.x, p.y, z0) - p.zg;
        if dz < 0.0 {
            cuts.push(Item { x: p.x, y: p.y, v: -dz * area * factor });
        } else if dz > 0.0 {
            fills.push(Item { x: p.x, y: p.y, v: dz * area });
        }
    }
    let (c, f) = (blocks_of(&cuts, blocks), blocks_of(&fills, blocks));
    let cut_v = c.iter().fold(0.0, |s, b| s + b.v);
    let fill_v = f.iter().fold(0.0, |s, b| s + b.v);
    let far = offsite.unwrap_or_else(|| {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in cells {
            x0 = js::min(x0, p.x);
            y0 = js::min(y0, p.y);
            x1 = js::max(x1, p.x);
            y1 = js::max(y1, p.y);
        }
        2.0 * js::hypot(x1 - x0, y1 - y0)
    });
    // a dummy sink takes spare cut, a dummy source brings missing fill; both at distance `far`, so on-site moves win
    let mut supply: Vec<f64> = c.iter().map(|b| b.v).collect();
    let mut demand: Vec<f64> = f.iter().map(|b| b.v).collect();
    let spare_total = js::max(0.0, cut_v - fill_v);
    let short_total = js::max(0.0, fill_v - cut_v);
    if spare_total > 1e-9 {
        demand.push(spare_total);
    }
    if short_total > 1e-9 {
        supply.push(short_total);
    }
    let cost: Vec<Vec<f64>> = (0..supply.len())
        .map(|i| {
            (0..demand.len())
                .map(|j| match (c.get(i), f.get(j)) {
                    (Some(a), Some(b)) => js::hypot(a.x - b.x, a.y - b.y),
                    (None, None) => 1e9,
                    _ => far,
                })
                .collect()
        })
        .collect();
    let (tf, _) = transport(&supply, &demand, &cost);
    let mut flows = Vec::new();
    let (mut moved, mut haul, mut spare, mut short) = (0.0, 0.0, 0.0, 0.0);
    for (i, j, vol) in tf {
        match (c.get(i), f.get(j)) {
            (Some(a), Some(b)) => {
                let d = js::hypot(a.x - b.x, a.y - b.y);
                flows.push(Flow { from: (a.x, a.y), to: (b.x, b.y), vol, dist: d });
                moved += vol;
                haul += vol * d;
            }
            (Some(_), None) => spare += vol,
            (None, Some(_)) => short += vol,
            _ => {}
        }
    }
    js::sort_by(&mut flows, |p, q| q.vol - p.vol);
    Haul {
        flows,
        moved,
        haul,
        avg: if moved > 0.0 { haul / moved } else { 0.0 },
        spare,
        short,
        cut_total: cut_v,
        fill_total: fill_v,
        cut_blocks: c.len(),
        fill_blocks: f.len(),
    }
}
