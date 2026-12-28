//! mining.js (0.17.0): block models and open-pit design. SI inside (m, t, t/m3, currency per tonne). A calculation aid: a
//! mine plan is signed by a competent person; every price, cost, recovery and slope here is the user's.
//!
//! Published maths: a block model (a regular grid of blocks with density, grade and rock type) filled from drill-hole
//! samples by inverse distance weighting (Shepard 1968); the block economic value (Hustrulid and Kuchta); the ultimate pit
//! as a maximum-weight closure (Lerchs and Grossmann 1965; Picard 1976) by Dinic's maximum flow; bench geometry
//! (Read and Stacey); the grade-tonnage curve; nested pits by revenue factor; a capacity-limited production schedule
//! with discounted cash flow; ramp length.
//!
//! `z` is up, layer `k = 0` is the bottom. Blocks are numbered `i + nx (j + ny k)`.

use cc_cad::js::{hypot, max, min};

const DEG: f64 = std::f64::consts::PI / 180.0;

/// `overallSlope({ benchHeight, faceAngle, berm, ramp, rampShare })`: `atan(H / (H / tan(alpha) + B))` in radians.
pub fn overall_slope(bench_height: f64, face_angle: f64, berm: f64, ramp: f64, ramp_share: f64) -> f64 {
    let run = bench_height / face_angle.tan() + berm + if ramp != 0.0 && !ramp.is_nan() { ramp * ramp_share } else { 0.0 };
    (bench_height / run).atan()
}

/// A block model.
#[derive(Clone, Debug)]
pub struct Model {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub size: [f64; 3],
    pub origin: [f64; 3],
    pub density: Vec<f64>,
    pub grade: Vec<f64>,
    pub rock: Vec<u8>,
    pub volume: f64,
}
impl Model {
    /// `makeModel({ nx, ny, nz, size, origin, density })` (the JS defaults are size 1, origin 0, density 2.7).
    pub fn new(nx: usize, ny: usize, nz: usize, size: [f64; 3], origin: [f64; 3], density: f64) -> Self {
        let n = nx * ny * nz;
        Self {
            nx,
            ny,
            nz,
            size,
            origin,
            density: vec![density; n],
            grade: vec![0.0; n],
            rock: vec![0; n],
            volume: size[0] * size[1] * size[2],
        }
    }
    pub fn index(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.nx * (j + self.ny * k)
    }
    pub fn centre(&self, i: usize, j: usize, k: usize) -> [f64; 3] {
        [
            self.origin[0] + (i as f64 + 0.5) * self.size[0],
            self.origin[1] + (j as f64 + 0.5) * self.size[1],
            self.origin[2] + (k as f64 + 0.5) * self.size[2],
        ]
    }
}

/// A drill-hole sample.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub grade: f64,
}
/// `idw(model, samples, { power, radius, min })`: fills `model.grade` from the samples by inverse distance weighting
/// (a block with fewer than `min` samples in range gets 0; a sample on the block centre wins). The JS defaults are power 2,
/// radius Infinity and min 1.
pub fn idw(model: &mut Model, samples: &[Sample], power: f64, radius: f64, min_n: f64) {
    for k in 0..model.nz {
        for j in 0..model.ny {
            for i in 0..model.nx {
                let c = model.centre(i, j, k);
                let (mut sw, mut sv, mut n) = (0.0, 0.0, 0.0);
                let mut exact: Option<f64> = None;
                for s in samples {
                    let d = crate::js::hypot3(c[0] - s.x, c[1] - s.y, c[2] - s.z);
                    if d > radius {
                        continue;
                    }
                    if d < 1e-9 {
                        exact = Some(s.grade);
                        break;
                    }
                    let w = 1.0 / crate::js::pow(d, power);
                    sw += w;
                    sv += w * s.grade;
                    n += 1.0;
                }
                let idx = model.index(i, j, k);
                model.grade[idx] = match exact {
                    Some(g) => g,
                    None if n >= min_n => sv / sw,
                    None => 0.0,
                };
            }
        }
    }
}

/// `blockValues(model, { price, recovery, processCost, miningCost, wasteCost })`: V = tonnes (grade recovery price -
/// processing cost) - tonnes mining cost for ore (the process margin is positive), -tonnes waste cost otherwise.
pub fn block_values(model: &Model, price: f64, recovery: f64, process_cost: f64, mining_cost: f64, waste_cost: Option<f64>) -> Vec<f64> {
    (0..model.grade.len())
        .map(|b| {
            let t = model.volume * model.density[b];
            let ore = t * (model.grade[b] * recovery * price - process_cost);
            if ore > 0.0 { ore - t * mining_cost } else { -t * waste_cost.unwrap_or(mining_cost) }
        })
        .collect()
}

/// Dinic's algorithm on an adjacency-list graph built for the closure.
struct Flow {
    n: usize,
    head: Vec<i64>,
    to: Vec<usize>,
    cap: Vec<f64>,
    next: Vec<i64>,
    level: Vec<i64>,
    it: Vec<i64>,
}
impl Flow {
    fn new(n: usize) -> Self {
        Self { n, head: vec![-1; n], to: vec![], cap: vec![], next: vec![], level: vec![], it: vec![] }
    }
    fn add(&mut self, u: usize, v: usize, c: f64) {
        self.to.push(v);
        self.cap.push(c);
        self.next.push(self.head[u]);
        self.head[u] = self.to.len() as i64 - 1;
        self.to.push(u);
        self.cap.push(0.0);
        self.next.push(self.head[v]);
        self.head[v] = self.to.len() as i64 - 1;
    }
    fn bfs(&mut self, s: usize, t: usize) -> bool {
        self.level = vec![-1; self.n];
        let mut q = vec![s];
        self.level[s] = 0;
        let mut h = 0;
        while h < q.len() {
            let u = q[h];
            h += 1;
            let mut e = self.head[u];
            while e != -1 {
                let eu = e as usize;
                if self.cap[eu] > 1e-12 && self.level[self.to[eu]] < 0 {
                    self.level[self.to[eu]] = self.level[u] + 1;
                    q.push(self.to[eu]);
                }
                e = self.next[eu];
            }
        }
        self.level[t] >= 0
    }
    fn maxflow(&mut self, s: usize, t: usize) -> f64 {
        let mut flow = 0.0;
        self.it = vec![-1; self.n];
        while self.bfs(s, t) {
            self.it.clone_from(&self.head);
            loop {
                let mut stack = vec![s];
                let mut edges: Vec<usize> = Vec::new();
                let mut found = false;
                while let Some(&u) = stack.last() {
                    if u == t {
                        found = true;
                        break;
                    }
                    let mut advanced = false;
                    while self.it[u] != -1 {
                        let e = self.it[u] as usize;
                        let v = self.to[e];
                        if self.cap[e] > 1e-12 && self.level[v] == self.level[u] + 1 {
                            stack.push(v);
                            edges.push(e);
                            advanced = true;
                            break;
                        }
                        self.it[u] = self.next[e];
                    }
                    if !advanced {
                        stack.pop();
                        match edges.pop() {
                            Some(e) => {
                                if let Some(&top) = stack.last() {
                                    self.it[top] = self.next[e];
                                }
                            }
                            None => break,
                        }
                    }
                }
                if !found {
                    break;
                }
                let mut f = f64::INFINITY;
                for e in &edges {
                    f = min(f, self.cap[*e]);
                }
                for e in &edges {
                    self.cap[*e] -= f;
                    self.cap[*e ^ 1] += f;
                }
                flow += f;
            }
        }
        flow
    }
}

/// The result of [`ultimate_pit`].
#[derive(Clone, Debug)]
pub struct Pit {
    pub mined: Vec<u8>,
    pub value: f64,
    pub ore: f64,
    pub waste: f64,
    pub blocks: usize,
    pub flow: f64,
    pub bound: f64,
}
impl Pit {
    pub fn to_json(&self) -> serde_json::Value {
        crate::jo! { "mined" => self.mined.iter().map(|m| u32::from(*m)).collect::<Vec<_>>(), "value" => self.value, "ore" => self.ore, "waste" => self.waste, "blocks" => self.blocks, "flow" => self.flow, "bound" => self.bound }
    }
}

/// `ultimatePit(model, values, { slope, pattern })`: the most valuable set of blocks that can be mined within the slope
/// (`slope` in radians; pattern 8 or 4 neighbours per layer). The JS defaults are 45 degrees and 8.
pub fn ultimate_pit(model: &Model, values: &[f64], slope: f64, pattern: u32) -> Pit {
    let (nx, ny, nz, size) = (model.nx, model.ny, model.nz, model.size);
    let n = nx * ny * nz;
    let (s, t) = (n, n + 1);
    let mut g = Flow::new(n + 2);
    let inf = 1e18;
    let reach = |dz: f64| (dz * size[2]) / slope.tan();
    for k in 0..nz.saturating_sub(1) {
        let r = reach(1.0);
        let rx = cc_cad::js::round(r / size[0]);
        let ry = cc_cad::js::round(r / size[1]);
        if !rx.is_finite() || !ry.is_finite() {
            continue;
        }
        let (rx, ry) = (rx as i64, ry as i64);
        for j in 0..ny {
            for i in 0..nx {
                let u = model.index(i, j, k);
                for dj in -ry..=ry {
                    for di in -rx..=rx {
                        if pattern == 4 && di != 0 && dj != 0 {
                            continue;
                        }
                        if hypot(di as f64 * size[0], dj as f64 * size[1]) > r + 1e-9 {
                            continue;
                        }
                        let (ii, jj) = (i as i64 + di, j as i64 + dj);
                        if ii < 0 || jj < 0 || ii >= nx as i64 || jj >= ny as i64 {
                            continue;
                        }
                        g.add(u, model.index(ii as usize, jj as usize, k + 1), inf);
                    }
                }
            }
        }
    }
    let mut pos = 0.0;
    for b in 0..n {
        let v = values[b];
        if v > 0.0 {
            g.add(s, b, v);
            pos += v;
        } else if v < 0.0 {
            g.add(b, t, -v);
        }
    }
    let flow = g.maxflow(s, t);
    let mut seen = vec![false; n + 2];
    let mut q = vec![s];
    seen[s] = true;
    let mut h = 0;
    while h < q.len() {
        let u = q[h];
        h += 1;
        let mut e = g.head[u];
        while e != -1 {
            let eu = e as usize;
            if g.cap[eu] > 1e-9 && !seen[g.to[eu]] {
                seen[g.to[eu]] = true;
                q.push(g.to[eu]);
            }
            e = g.next[eu];
        }
    }
    let mut mined = vec![0u8; n];
    let (mut value, mut ore, mut waste, mut blocks) = (0.0, 0.0, 0.0, 0usize);
    for b in 0..n {
        if seen[b] {
            mined[b] = 1;
            value += values[b];
            blocks += 1;
            if values[b] > 0.0 {
                ore += model.volume * model.density[b];
            } else {
                waste += model.volume * model.density[b];
            }
        }
    }
    Pit { mined, value, ore, waste, blocks, flow, bound: pos - flow }
}

/// `gradeTonnage(model, cutoffs, mined)`: `(cutoff, tonnes, grade)` of everything at or above each cut-off (only the mined
/// blocks when `mined` is given).
pub fn grade_tonnage(model: &Model, cutoffs: &[f64], mined: Option<&[u8]>) -> Vec<(f64, f64, f64)> {
    cutoffs
        .iter()
        .map(|c| {
            let (mut t, mut m) = (0.0, 0.0);
            for b in 0..model.grade.len() {
                if mined.is_none_or(|mm| mm[b] != 0) && model.grade[b] >= *c {
                    let tt = model.volume * model.density[b];
                    t += tt;
                    m += tt * model.grade[b];
                }
            }
            (*c, t, if t != 0.0 { m / t } else { 0.0 })
        })
        .collect()
}

/// One bench of [`bench_report`].
#[derive(Clone, Copy, Debug)]
pub struct Bench {
    pub level: usize,
    pub z: f64,
    pub ore: f64,
    pub waste: f64,
    pub grade: f64,
    pub strip: f64,
}
impl Bench {
    pub fn to_json(&self) -> serde_json::Value {
        crate::jo! { "level" => self.level, "z" => self.z, "ore" => self.ore, "waste" => self.waste, "grade" => self.grade, "strip" => self.strip }
    }
}
/// `benchReport(model, mined, values, { benchBlocks })`: from the top layer down, benches of `bench_blocks` layers that hold
/// any mined block.
pub fn bench_report(model: &Model, mined: &[u8], values: &[f64], bench_blocks: usize) -> Vec<Bench> {
    let mut out = Vec::new();
    let bb = bench_blocks.max(1);
    let mut k0 = model.nz as i64 - 1;
    while k0 >= 0 {
        let (mut ore, mut waste, mut gm) = (0.0, 0.0, 0.0);
        let lo = max(0.0, (k0 - bb as i64 + 1) as f64) as usize;
        for k in lo..=(k0 as usize) {
            for j in 0..model.ny {
                for i in 0..model.nx {
                    let b = model.index(i, j, k);
                    if mined[b] == 0 {
                        continue;
                    }
                    let t = model.volume * model.density[b];
                    if values[b] > 0.0 {
                        ore += t;
                        gm += t * model.grade[b];
                    } else {
                        waste += t;
                    }
                }
            }
        }
        if ore != 0.0 || waste != 0.0 {
            out.push(Bench {
                level: k0 as usize,
                z: model.origin[2] + (k0 as f64 + 1.0) * model.size[2],
                ore,
                waste,
                grade: if ore != 0.0 { gm / ore } else { 0.0 },
                strip: if ore != 0.0 { waste / ore } else { f64::INFINITY },
            });
        }
        k0 -= bb as i64;
    }
    out
}

/// `layerCells(model, mined, k)`: the cells `(i, j)` mined at layer `k`, for the drawing.
pub fn layer_cells(model: &Model, mined: &[u8], k: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for j in 0..model.ny {
        for i in 0..model.nx {
            if mined[model.index(i, j, k)] != 0 {
                out.push((i, j));
            }
        }
    }
    out
}

/// `pitSummary(model, values, result, { benchBlocks })`: `(value, ore, waste, strip, blocks, benches)`; the strip ratio is
/// waste tonnes per ore tonne.
pub fn pit_summary(model: &Model, values: &[f64], r: &Pit, bench_blocks: usize) -> (f64, f64, f64, f64, usize, Vec<Bench>) {
    (
        r.value,
        r.ore,
        r.waste,
        if r.ore != 0.0 { r.waste / r.ore } else { f64::INFINITY },
        r.blocks,
        bench_report(model, &r.mined, values, bench_blocks),
    )
}

/// Parameters of [`block_values`] for [`nested_pits`].
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub price: f64,
    pub recovery: f64,
    pub process_cost: f64,
    pub mining_cost: f64,
    pub waste_cost: Option<f64>,
}
/// One nested pit.
#[derive(Clone, Debug)]
pub struct Nested {
    pub factor: f64,
    pub values: Vec<f64>,
    pub result: Pit,
}
/// `nestedPits(model, params, { factors, slope })`: the pit at each revenue factor (price x factor), smallest first. The
/// JS defaults are factors 0.4, 0.6, 0.8, 1 and a 45 degree slope.
pub fn nested_pits(model: &Model, p: &Params, factors: &[f64], slope: f64) -> Vec<Nested> {
    let mut f = factors.to_vec();
    crate::js::sort_by(&mut f, |a, b| a - b);
    f.into_iter()
        .map(|factor| {
            let values = block_values(model, p.price * factor, p.recovery, p.process_cost, p.mining_cost, p.waste_cost);
            let result = ultimate_pit(model, &values, slope, 8);
            Nested { factor, values, result }
        })
        .collect()
}

/// `rampLength({ benchHeight, grade, benches })`: `(perBench, total)`, the ramp to climb `benches` benches at `grade`
/// (rise over run).
pub fn ramp_length(bench_height: f64, grade: f64, benches: f64) -> (f64, f64) {
    let per = if grade > 0.0 { bench_height / grade } else { f64::INFINITY };
    (per, per * benches)
}

/// One period of a schedule.
#[derive(Clone, Copy, Debug)]
pub struct Period {
    pub period: usize,
    pub ore: f64,
    pub waste: f64,
    pub grade: f64,
    pub cash: f64,
    pub pv: f64,
}
/// A production schedule.
#[derive(Clone, Debug)]
pub struct Schedule {
    pub periods: Vec<Period>,
    pub npv: f64,
    pub undiscounted: f64,
    pub period: Vec<i32>,
    pub unscheduled: usize,
}
/// `schedule(model, pits, values, { oreCapacity, moveCapacity, discount, periods })`: production over nested pits (phases =
/// the pits in order, top layer down inside a phase), capacity-limited by period, discounted at `discount` per period.
/// `values` are the block values of the LAST (full-price) factor. The JS defaults are infinite capacities, 0.1 and 60.
pub fn schedule(
    model: &Model,
    pits: &[Nested],
    values: &[f64],
    ore_capacity: f64,
    move_capacity: f64,
    discount: f64,
    periods: f64,
) -> Schedule {
    let n = model.nx * model.ny * model.nz;
    let mut per = vec![-1i32; n];
    let mut order: Vec<usize> = Vec::new();
    let mut seen = vec![false; n];
    for p in pits {
        for k in (0..model.nz).rev() {
            for j in 0..model.ny {
                for i in 0..model.nx {
                    let b = model.index(i, j, k);
                    if p.result.mined[b] != 0 && !seen[b] {
                        seen[b] = true;
                        order.push(b);
                    }
                }
            }
        }
    }
    let mut rows: Vec<Period> = Vec::new();
    let (mut t, mut ore, mut mov, mut waste, mut gm, mut cash) = (0usize, 0.0, 0.0, 0.0, 0.0, 0.0);
    let mut unscheduled = 0usize;
    macro_rules! close {
        () => {
            if ore != 0.0 || waste != 0.0 {
                let pv = cash / crate::js::pow(1.0 + discount, t as f64 + 1.0);
                rows.push(Period { period: t + 1, ore, waste, grade: if ore != 0.0 { gm / ore } else { 0.0 }, cash, pv });
                t += 1;
                ore = 0.0;
                mov = 0.0;
                waste = 0.0;
                gm = 0.0;
                cash = 0.0;
            }
        };
    }
    for &b in &order {
        let tn = model.volume * model.density[b];
        let is_ore = values[b] > 0.0;
        if tn > ore_capacity || tn > move_capacity {
            unscheduled += 1;
            continue;
        }
        if (is_ore && ore + tn > ore_capacity) || mov + tn > move_capacity {
            close!();
            if t as f64 >= periods {
                unscheduled += order.len();
                break;
            }
        }
        if t as f64 >= periods {
            unscheduled += 1;
            continue;
        }
        per[b] = t as i32;
        mov += tn;
        cash += values[b];
        if is_ore {
            ore += tn;
            gm += tn * model.grade[b];
        } else {
            waste += tn;
        }
    }
    close!();
    let npv = rows.iter().fold(0.0, |s, r| s + r.pv);
    let und = rows.iter().fold(0.0, |s, r| s + r.cash);
    Schedule { periods: rows, npv, undiscounted: und, period: per, unscheduled }
}
