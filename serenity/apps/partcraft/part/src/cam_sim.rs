//! cam-sim.js — the parts of the stock simulation that are plain arithmetic (0.14 MW.476, 0.16 MW.1757):
//! the stock cut from both sides ([`both_sides`] over two [`SimGrid`]s), the acceleration planner
//! ([`corner_speed`], [`plan_run`], [`planned_minutes`], [`plain_minutes`]) and [`cycle_time`] of a program.
//! The `Sim` class itself (cutting a Z-map move by move) is not here.

use crate::cam_paths::{seg_length, segments_017 as segments};
use crate::cam_tools::lathe_rpm;
use crate::js;
use crate::jv;
use serde_json::Value;

/// The colours of the stock-versus-model view.
pub const GOUGE_RGB: [f64; 3] = [0.88, 0.19, 0.16];
pub const ON_RGB: [f64; 3] = [0.2, 0.7, 0.35];
pub const THIN_RGB: [f64; 3] = [0.96, 0.85, 0.25];
pub const MID_RGB: [f64; 3] = [0.92, 0.5, 0.15];
pub const STOCK_RGB: [f64; 3] = [0.62, 0.66, 0.74];

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// What `bothSides` reads of a simulation (`Sim`): its grid, the part's heights at the cell centres and the stock's.
#[derive(Clone, Debug)]
pub struct SimGrid {
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
    pub top: f64,
    pub bottom: f64,
    pub tol_v: f64,
    pub z: Vec<f64>,
    pub in_stock: Vec<u8>,
    /// `partHeights()`.
    pub part_heights: Vec<f64>,
}

impl SimGrid {
    /// `colorAt(dev, scale)`: the colour of the stock against the model at a deviation.
    pub fn color_at(&self, dev: f64, scale: f64) -> [f64; 3] {
        if dev.is_nan() {
            return STOCK_RGB;
        }
        if dev < -self.tol_v {
            return GOUGE_RGB;
        }
        if dev <= self.tol_v {
            return ON_RGB;
        }
        let u = js::min(1.0, (dev - self.tol_v) / scale);
        if u >= 1.0 {
            return STOCK_RGB;
        }
        if u < 0.5 { lerp3(THIN_RGB, MID_RGB, u * 2.0) } else { lerp3(MID_RGB, STOCK_RGB, (u - 0.5) * 2.0) }
    }
}

/// `mirrorCell(sim, i, j, about)`: the cell of a grid that lies where cell (i, j) of its turned grid was.
pub fn mirror_cell(nx: usize, ny: usize, i: usize, j: usize, about: &str) -> usize {
    if about == "x" { (ny - 1 - j) * nx + i } else { j * nx + (nx - 1 - i) }
}

/// The stock cut from both sides, in side A's frame (`bothSides(a, b, about)`).
#[derive(Clone, Debug)]
pub struct Both {
    pub remaining: f64,
    pub max_left: f64,
    pub volume: f64,
    pub empty: usize,
    hi: Vec<f64>,
    low: Vec<f64>,
    full: Vec<u8>,
    dev_top: Vec<f32>,
    dev_low: Vec<f32>,
}

/// A mesh: `positions` (x y z per vertex), `indices`, and `colors` when asked.
#[derive(Clone, Debug)]
pub struct Mesh {
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
    pub colors: Option<Vec<f32>>,
}

/// `bothSides(a, b, about)`: each column of material runs from side B's cut up to side A's. `b` is side A's `turnedSim` after
/// side B.
pub fn both_sides(a: &SimGrid, b: &SimGrid, about: &str) -> Both {
    let n = a.nx * a.ny;
    let mut hi = vec![0.0; n];
    let mut low = vec![0.0; n];
    let mut full = vec![0u8; n];
    let mut dev_top = vec![0f32; n];
    let mut dev_low = vec![0f32; n];
    let flip = a.top + a.bottom;
    let (mut remaining, mut max_left, mut volume, mut empty) = (0.0, 0.0, 0.0, 0usize);
    for j in 0..a.ny {
        for i in 0..a.nx {
            let k = j * a.nx + i;
            let m = mirror_cell(a.nx, a.ny, i, j, about);
            if a.in_stock[k] == 0 {
                dev_top[k] = f32::NAN;
                dev_low[k] = f32::NAN;
                continue;
            }
            hi[k] = js::max(a.z[k], a.bottom);
            low[k] = js::min(a.top, js::max(a.bottom, flip - b.z[m]));
            let part = a.part_heights[k] > f64::NEG_INFINITY;
            let under = if part && b.part_heights[m] > f64::NEG_INFINITY { flip - b.part_heights[m] } else { low[k] };
            dev_top[k] = (if part { hi[k] - a.part_heights[k] } else { hi[k] - low[k] }) as f32;
            dev_low[k] = (if part { under - low[k] } else { hi[k] - low[k] }) as f32;
            if hi[k] - low[k] <= a.tol_v {
                empty += 1;
                continue;
            }
            full[k] = 1;
            volume += hi[k] - low[k];
            let skins: Vec<f64> =
                if part { vec![hi[k] - js::max(a.part_heights[k], low[k]), js::min(under, hi[k]) - low[k]] } else { vec![hi[k] - low[k]] };
            for left in skins {
                if left > a.tol_v {
                    remaining += left;
                    max_left = js::max(max_left, left);
                }
            }
        }
    }
    let area = a.cell * a.cell;
    Both { remaining: remaining * area, max_left, volume: volume * area, empty, hi, low, full, dev_top, dev_low }
}

impl Both {
    /// `mesh(step, {colors, scale})`: the top and the underside of what is left.
    pub fn mesh(&self, a: &SimGrid, step: usize, colors: bool, scale: f64) -> Mesh {
        let nx = a.nx.div_ceil(step) + 1;
        let ny = a.ny.div_ceil(step) + 1;
        let nv = nx * ny;
        let mut pos = vec![0f32; nv * 6];
        let mut col = if colors { Some(vec![0f32; nv * 6]) } else { None };
        let mut idx: Vec<u32> = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                let c = (a.ny - 1).min(j * step) * a.nx + (a.nx - 1).min(i * step);
                for s in 0..2 {
                    let k = (s * nv + j * nx + i) * 3;
                    pos[k] = (a.x0 + a.nx.min(i * step) as f64 * a.cell) as f32;
                    pos[k + 1] = (a.y0 + a.ny.min(j * step) as f64 * a.cell) as f32;
                    pos[k + 2] = (if a.in_stock[c] != 0 { if s == 1 { self.low[c] } else { self.hi[c] } } else { a.bottom }) as f32;
                    if let Some(col) = col.as_mut() {
                        let dev = if s == 1 { self.dev_low[c] } else { self.dev_top[c] };
                        let rgb = a.color_at(f64::from(dev), scale);
                        col[k] = rgb[0] as f32;
                        col[k + 1] = rgb[1] as f32;
                        col[k + 2] = rgb[2] as f32;
                    }
                }
            }
        }
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                if self.full[(a.ny - 1).min(j * step) * a.nx + (a.nx - 1).min(i * step)] == 0 {
                    continue;
                }
                let (p, q, r) = (j * nx + i, j * nx + i + 1, (j + 1) * nx + i);
                let u = r + 1;
                for v in [p, q, u, p, u, r, nv + p, nv + u, nv + q, nv + p, nv + r, nv + u] {
                    idx.push(v as u32);
                }
            }
        }
        Mesh { positions: pos, indices: idx, colors: col }
    }
}

// ---------------------------------------------------------------- 0.16 MW.1757: time with acceleration

/// One move of a run to plan: length L (mm), top speed v (mm/s), unit direction of travel at the start and end.
#[derive(Clone, Copy, Debug)]
pub struct RunMove {
    pub l: f64,
    pub v: f64,
    pub into: [f64; 3],
    pub out: [f64; 3],
}

fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// `tangents(s, L)`: the direction of travel (unit vector) at the start and end of a segment of length L.
pub fn tangents(s: &Value, l: f64) -> ([f64; 3], [f64; 3]) {
    let (a, b) = (p3(s.get("a")), p3(s.get("b")));
    if jv::s(s, "k") != "arc" {
        let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l, (b[2] - a[2]) / l];
        return (d, d);
    }
    let c = p3(s.get("c"));
    let sw = jv::n(s, "sw");
    let r = js::hypot2(a[0] - c[0], a[1] - c[1]);
    let flat = (sw.abs() * r) / l;
    let up = (b[2] - a[2]) / l;
    let sign = if sw.is_nan() || sw == 0.0 { 0.0 } else { sw.signum() };
    let way = if sign == 0.0 || sign.is_nan() { 1.0 } else { sign };
    let at = |p: [f64; 3]| {
        let x = p[0] - c[0];
        let y = p[1] - c[1];
        let n0 = js::hypot2(x, y);
        let n = if n0 == 0.0 || n0.is_nan() { 1.0 } else { n0 };
        [(-way * y * flat) / n, (way * x * flat) / n, up]
    };
    (at(a), at(b))
}

/// `cornerSpeed(into, out, accel, tol)`: the fastest a corner is taken (mm/s): a circle that touches both moves and passes
/// `tol` mm inside the corner, run at the acceleration `accel` (mm/s²). Straight on is unlimited, a reversal is a stop.
pub fn corner_speed(into: [f64; 3], out: [f64; 3], accel: f64, tol: f64) -> f64 {
    let cos = js::max(-1.0, js::min(1.0, into[0] * out[0] + into[1] * out[1] + into[2] * out[2]));
    let half = ((1.0 + cos) / 2.0).sqrt();
    if half > 1.0 - 1e-12 {
        return f64::INFINITY;
    }
    if half < 1e-6 { 0.0 } else { ((accel * tol * half) / (1.0 - half)).sqrt() }
}

/// `planRun(run, accel, tol)`: seconds for each of a run of moves that starts and ends at rest.
pub fn plan_run(run: &[RunMove], accel: f64, tol: f64) -> Vec<f64> {
    let n = run.len();
    let mut joint = vec![0.0; n + 1];
    for i in 1..n {
        joint[i] = js::min(js::min(run[i - 1].v, run[i].v), corner_speed(run[i - 1].out, run[i].into, accel, tol));
    }
    for i in (1..n).rev() {
        joint[i] = js::min(joint[i], (joint[i + 1] * joint[i + 1] + 2.0 * accel * run[i].l).sqrt());
    }
    for i in 1..n {
        joint[i] = js::min(joint[i], (joint[i - 1] * joint[i - 1] + 2.0 * accel * run[i - 1].l).sqrt());
    }
    run.iter()
        .enumerate()
        .map(|(i, m)| {
            let (v0, v1) = (joint[i], joint[i + 1]);
            let top = js::min(m.v, ((2.0 * accel * m.l + v0 * v0 + v1 * v1) / 2.0).sqrt());
            let cruise = js::max(0.0, m.l - (2.0 * top * top - v0 * v0 - v1 * v1) / (2.0 * accel));
            (2.0 * top - v0 - v1) / accel + cruise / top
        })
        .collect()
}

/// `planLimits(machine)`: the acceleration and corner tolerance a setup plans with, or None when either is left empty.
pub fn plan_limits(machine: Option<&Value>) -> Option<(f64, f64)> {
    let m = machine?;
    let (a, t) = (jv::n(m, "accel"), jv::n(m, "cornerTol"));
    if a > 0.0 && t > 0.0 { Some((a, t)) } else { None }
}

/// `plainMinutes(ph, s, L)`: minutes of a segment at its feed (a lathe feed is mm/rev × rpm at the mean diameter).
pub fn plain_minutes(ph: &Value, s: &Value, l: f64) -> f64 {
    let f = jv::n(s, "f");
    if jv::s(ph, "kind") == "lathe" {
        let a0 = p3(s.get("a"))[0].abs();
        let b0 = p3(s.get("b"))[0].abs();
        let sp = ph.get("speeds").cloned().unwrap_or(Value::Null);
        l / (f * js::max(1.0, lathe_rpm(&sp, a0 + b0)))
    } else {
        l / f
    }
}

/// `plannedMinutes(ph, segs, rapid, lim)`: (feed, rapid) minutes of one path planned with the limits. Moves fed by the
/// spindle keep their plain time.
pub fn planned_minutes(ph: &Value, segs: &[Value], rapid: f64, lim: (f64, f64)) -> (f64, f64) {
    let (accel, tol) = lim;
    let (mut feed, mut rap) = (0.0, 0.0);
    let mut run: Vec<RunMove> = Vec::new();
    let mut kinds: Vec<bool> = Vec::new();
    let flush = |run: &mut Vec<RunMove>, kinds: &mut Vec<bool>, feed: &mut f64, rap: &mut f64| {
        if !run.is_empty() {
            for (i, s) in plan_run(run, accel, tol).into_iter().enumerate() {
                if kinds[i] {
                    *rap += s / 60.0;
                } else {
                    *feed += s / 60.0;
                }
            }
        }
        run.clear();
        kinds.clear();
    };
    for s in segs {
        if jv::truthy(s.get("halt")) {
            flush(&mut run, &mut kinds, &mut feed, &mut rap);
        }
        let l = seg_length(s);
        let is_rapid = jv::s(s, "k") == "rapid";
        if !(l > 1e-9) {
            continue;
        }
        if !is_rapid && (jv::s(ph, "kind") == "lathe" || jv::truthy(s.get("tap")) || jv::s(s, "was") == "thread") {
            flush(&mut run, &mut kinds, &mut feed, &mut rap);
            feed += plain_minutes(ph, s, l);
            continue;
        }
        let mut v = (if is_rapid { rapid } else { jv::n(s, "f") }) / 60.0;
        if jv::s(s, "k") == "arc" {
            let (a, c) = (p3(s.get("a")), p3(s.get("c")));
            v = js::min(v, (accel * js::hypot2(a[0] - c[0], a[1] - c[1])).sqrt());
        }
        let (into, out) = tangents(s, l);
        run.push(RunMove { l, v, into, out });
        kinds.push(is_rapid);
        if jv::s(s, "was") == "probe" {
            flush(&mut run, &mut kinds, &mut feed, &mut rap);
        }
    }
    flush(&mut run, &mut kinds, &mut feed, &mut rap);
    (feed, rap)
}

/// `cycleTime(program, setup)`: machining time of a program `{paths}`: feed moves at their feed, rapids at the setup's
/// rapid rate, tool changes. With `setup.machine.accel` and `.cornerTol` both set the moves are planned with speeding up
/// and slowing down, and `plain` holds the seconds without it.
pub fn cycle_time(program: &Value, setup: &Value) -> Result<Value, crate::cam_paths::PathError> {
    let machine = setup.get("machine").cloned().unwrap_or(Value::Null);
    let rapid = jv::n(&machine, "rapid");
    let tc = jv::n(&machine, "toolChange");
    let lim = plan_limits(Some(&machine));
    let (mut feed, mut rap, mut changes, mut plain) = (0.0, 0.0, 0usize, 0.0);
    let mut prev_tool: Option<Value> = None;
    let mut per_op: Vec<(String, f64)> = Vec::new();
    for ph in jv::arr(program.get("paths")) {
        if jv::arr(ph.get("moves")).is_empty() {
            continue;
        }
        if let Some(tool) = ph.get("tool").filter(|v| jv::truthy(Some(v))) {
            let id = tool.get("id").cloned().unwrap_or(Value::Null);
            if prev_tool.as_ref().is_none_or(|p| !jv::strict_eq(Some(p), Some(&id))) {
                if prev_tool.is_some() {
                    changes += 1;
                }
                prev_tool = Some(id);
            }
        }
        let (mut f, mut r) = (0.0, 0.0);
        let segs = segments(std::slice::from_ref(ph), None)?;
        for s in &segs {
            let l = seg_length(s);
            if jv::s(s, "k") == "rapid" {
                r += l / rapid;
            } else {
                f += plain_minutes(ph, s, l);
            }
        }
        let mut dwell = 0.0;
        for m in jv::arr(ph.get("moves")) {
            if jv::s(m, "k") == "cycle" && jv::n(m, "dwell") > 0.0 {
                dwell += (jv::n(m, "dwell") * jv::arr(m.get("holes")).len() as f64) / 60.0;
            }
        }
        f += dwell;
        if let Some(l) = lim {
            plain += f + r;
            let p = planned_minutes(ph, &segs, rapid, l);
            f = p.0 + dwell;
            r = p.1;
        }
        let id = jv::stringify(ph.get("op").and_then(|o| o.get("id")).unwrap_or(&Value::Null));
        let key = id.trim_matches('"').to_string();
        match per_op.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => *v += (f + r) * 60.0,
            None => per_op.push((key, (f + r) * 60.0)),
        }
        feed += f;
        rap += r;
    }
    let mut out = jv::obj(vec![
        ("seconds", jv::num((feed + rap) * 60.0 + changes as f64 * tc)),
        ("feed", jv::num(feed * 60.0)),
        ("rapid", jv::num(rap * 60.0)),
        ("toolChanges", jv::unum(changes)),
        ("perOp", Value::Object(per_op.into_iter().map(|(k, v)| (k, jv::num(v))).collect())),
        ("rapidRate", jv::num(rapid)),
        ("toolChangeTime", jv::num(tc)),
    ]);
    if let Some((a, t)) = lim {
        jv::set(&mut out, "plain", jv::num(plain * 60.0 + changes as f64 * tc));
        jv::set(&mut out, "accel", jv::num(a));
        jv::set(&mut out, "cornerTol", jv::num(t));
    }
    Ok(out)
}
