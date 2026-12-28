//! cam-flats.js (0.17.0): the operation `opFlats`: finishing of every flat floor of the part, with nothing to pick.

use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_dropper::{DropOpts, Dropper};
use crate::cam_finish::CutDropper;
use crate::cam_finish_ops::finish_heights_of;
use crate::cam_flats::{FloorArea, Run, floor_area, good_runs, outside};
use crate::cam_offset as o;
use crate::cam_paths::Path;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

type R = Result<(), String>;
type P2 = [f64; 2];

fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn z_text(z: f64) -> String {
    js::num_str(js::fixed_num(z, 3))
}

struct Floor {
    i: usize,
    z: f64,
    covered: bool,
}

/// `opFlats(op, ctx, P)`.
pub fn op_flats(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let kind = jv::s(&tool, "kind");
    if kind != "flat" && kind != "bull" {
        return Err(t("mfg.flats.tool", &[]));
    }
    let dd = pn(&tool, "d");
    let r = dd / 2.0;
    let d = r + pn(&p, "leave");
    let h = finish_heights_of(op, ctx);
    let flat_part = if kind == "bull" { js::max(dd - 2.0 * pn(&tool, "cornerR"), 0.3 * dd) } else { dd };
    let step = pn(&p, "stepover") * flat_part;
    let mut small = tool.clone();
    jv::set(&mut small, "d", jv::num(js::max(0.1, dd + 2.0 * pn(&p, "leave") - 0.2)));
    let dr = Dropper::new(&model, &small, &DropOpts::default())?;
    let pos = &model.mesh.positions;
    let idx = &model.mesh.indices;
    let tf: &[i32] = model.mesh.tri_face.as_deref().unwrap_or(&[]);
    let mut floors: Vec<Floor> = Vec::new();
    for (i, f) in model.faces.iter().enumerate() {
        if !model.is_floor(f) {
            continue;
        }
        let z = jv::arr(f.get("o")).get(2).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
        if z < h.floor - model.tol {
            continue;
        }
        let mut covered = true;
        let mut k = 0;
        while covered && k < tf.len() {
            if tf[k] as i64 != i as i64 {
                k += 1;
                continue;
            }
            let (a, b, c) = (idx[k * 3] as usize * 3, idx[k * 3 + 1] as usize * 3, idx[k * 3 + 2] as usize * 3);
            for (u, v) in [(1.0 / 3.0, 1.0 / 3.0), (0.9, 0.05), (0.05, 0.9), (0.05, 0.05)] {
                let x = pos[a] * (1.0 - u - v) + pos[b] * u + pos[c] * v;
                let y = pos[a + 1] * (1.0 - u - v) + pos[b + 1] * u + pos[c + 1] * v;
                if !(model.height_at(x, y) > z + 0.01) {
                    covered = false;
                    break;
                }
            }
            k += 1;
        }
        floors.push(Floor { i, z, covered });
    }
    floors.sort_by(|a, b| (b.z).partial_cmp(&a.z).unwrap_or(std::cmp::Ordering::Equal));
    if floors.is_empty() {
        ctx.warn(t("mfg.flats.none", &[]), None);
        return Ok(());
    }
    let (mut left_out, mut narrow, mut partly): (Vec<String>, Vec<String>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
    let (mut done, mut passes, mut deep) = (0usize, 0usize, false);

    let clear_at = |q: P2, z: f64| dr.tip(q[0], q[1]) <= z + 0.01;
    let clear_line = |a: P2, b: P2, z: f64| {
        let n = js::max(1.0, (js::hypot2(b[0] - a[0], b[1] - a[1]) / 0.5).ceil()) as usize;
        for k in 0..=n {
            let u = k as f64 / n as f64;
            if !clear_at([a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u], z) {
                return false;
            }
        }
        true
    };

    let mut at = 0;
    while at < floors.len() {
        let mut end = at;
        while end < floors.len() && floors[at].z - floors[end].z < model.tol {
            end += 1;
        }
        let level: Vec<usize> = (at..end).collect();
        at = end;
        let mut ready: Vec<FloorArea> = Vec::new();
        for li in level {
            let f = &floors[li];
            if f.covered {
                left_out.push(z_text(f.z));
                continue;
            }
            let (z, loops) = model.face_loops(f.i as i64)?;
            let area = floor_area(z, &loops, model.tol, &|x, y| model.height_at(x, y), d);
            if area.core.is_empty() {
                narrow.push(z_text(f.z));
                continue;
            }
            ready.push(area);
        }
        while !ready.is_empty() {
            let (mut bi, mut bd) = (0usize, f64::INFINITY);
            if let Some(q) = pa.pos {
                for (k, a) in ready.iter().enumerate() {
                    for l in &a.core {
                        let s = o::point_at(&l[0], 0.0);
                        let dd2 = js::hypot2(s[0] - q[0], s[1] - q[1]);
                        if dd2 < bd {
                            bd = dd2;
                            bi = k;
                        }
                    }
                }
            }
            let area = ready.remove(bi);
            let zc = area.z + pn(&p, "leaveAxial");
            let mut levels: Vec<Vec<Vec<Value>>> = vec![area.core.clone()];
            for k in 1..5000 {
                let ls = o::offset_region(&area.core, k as f64 * step, o::TOL);
                if ls.is_empty() {
                    break;
                }
                levels.push(ls);
            }
            let has_open = !area.open.is_empty()
                && area.core.iter().any(|l| l.iter().any(|q| area.open.iter().any(|e| o::dist_to_prim(o::point_at(q, 0.5), e) < 1e-5)));
            if !has_open {
                levels.reverse();
            }
            let (mut cut, mut lost) = (0usize, false);
            for loops in &levels {
                let mut todo: Vec<Vec<Value>> = loops.clone();
                while !todo.is_empty() {
                    let (mut li, mut ld) = (0usize, f64::INFINITY);
                    if let Some(q) = pa.pos {
                        for (k, l) in todo.iter().enumerate() {
                            let nl = o::start_nearest(l, [q[0], q[1]]).map(|x| x.0).unwrap_or_else(|| l.clone());
                            let n = o::point_at(&nl[0], 0.0);
                            let dd2 = js::hypot2(n[0] - q[0], n[1] - q[1]);
                            if dd2 < ld {
                                ld = dd2;
                                li = k;
                            }
                        }
                    }
                    let mut lp = todo.remove(li);
                    if let Some(q) = pa.pos {
                        if let Some(x) = o::start_nearest(&lp, [q[0], q[1]]) {
                            lp = x.0;
                        }
                    }
                    let z = area.z;
                    let runs = good_runs(&lp, &|q| clear_at(q, z), 0.5);
                    if runs.len() != 1 || !runs[0].closed {
                        lost = true;
                    }
                    for run in &runs {
                        if o::loop_length(&run.prims) < 0.01 {
                            continue;
                        }
                        enter(pa, run, area.z, zc, &area, &h, &p, &sp, dd, r, &model, &clear_line)?;
                        pa.loop_(&run.prims, zc, pn(&sp, "feed"));
                        cut += 1;
                        passes += 1;
                        let s = o::point_at(&run.prims[0], 0.0);
                        if ctx.stock_at(s[0], s[1], r) - zc > dd * 0.5 {
                            deep = true;
                        }
                    }
                }
            }
            if cut == 0 {
                left_out.push(z_text(area.z));
            } else {
                done += 1;
                if lost {
                    partly.push(z_text(area.z));
                }
            }
        }
    }
    if !left_out.is_empty() {
        ctx.warn(t("mfg.flats.covered", &[("z", F::S(left_out.join(", ")))]), None);
    }
    if !narrow.is_empty() {
        ctx.warn(t("mfg.flats.narrow", &[("z", F::S(narrow.join(", ")))]), None);
    }
    if !partly.is_empty() {
        ctx.warn(t("mfg.flats.partly", &[("z", F::S(partly.join(", ")))]), None);
    }
    if pa.pos.is_some() {
        pa.rapid_z(h.clearance);
    }
    if deep {
        ctx.warn(t("mfg.finish.rough_first", &[]), None);
    }
    ctx.info_set("floors", jv::unum(done));
    ctx.info_set("passes", jv::unum(passes));
    ctx.info_set("stepover", jv::num(step));
    ctx.info_set("leftOut", jv::unum(left_out.len() + narrow.len()));
    Ok(())
}

/// The `enter` helper of opFlats: down to the start of a run.
#[allow(clippy::too_many_arguments)]
fn enter(
    pa: &mut Path,
    run: &Run,
    z: f64,
    zc: f64,
    area: &FloorArea,
    h: &crate::cam_finish::FinishHeights,
    p: &Value,
    sp: &Value,
    dd: f64,
    r: f64,
    model: &crate::cam_model::Model,
    clear_line: &dyn Fn(P2, P2, f64) -> bool,
) -> R {
    let s = o::point_at(&run.prims[0], 0.0);
    if let Some(q) = pa.pos {
        if (q[2] - zc).abs() < 1e-9 {
            let from = [q[0], q[1]];
            let l = js::hypot2(s[0] - from[0], s[1] - from[1]);
            if l <= dd && clear_line(from, s, z) {
                pa.feed(s[0], s[1], zc, pn(sp, "feed"));
                return Ok(());
            }
        }
    }
    let go = |pa: &mut Path, q: P2| {
        if pa.pos.is_some() {
            pa.rapid_z(h.retract);
            pa.rapid(q[0], q[1], h.retract);
        } else {
            pa.rapid(q[0], q[1], h.clearance);
            pa.rapid_z(h.retract);
        }
    };
    let on_open = area.open.iter().find(|e| o::dist_to_prim(s, e) < 1e-5);
    if let Some(e) = on_open {
        let u = jv::n(&o::closest_on_prim(s, e), "t");
        let out = outside(e, u, r + pn(p, "leave") + 1.0);
        if !(model.height_at(out[0], out[1]) > z - 0.01) && clear_line(out, s, z) {
            go(pa, out);
            pa.rapid_z(js::min(h.retract, zc + pn(p, "feedHeight")));
            pa.feed_z(zc, pn(sp, "plunge"))?;
            pa.feed(s[0], s[1], zc, pn(sp, "feed"));
            return Ok(());
        }
    }
    let l = o::loop_length(&run.prims);
    let z_top = js::min(h.retract, zc + pn(p, "feedHeight"));
    go(pa, s);
    pa.rapid_z(z_top);
    if l < 0.5 {
        pa.feed_z(zc, pn(sp, "plunge"))?;
        return Ok(());
    }
    let need = (z_top - zc) / js::tan((pn(p, "rampAngle") * std::f64::consts::PI) / 180.0);
    let mut laps = js::max(1.0, (need / l - 1e-9).ceil());
    if laps > 500.0 {
        pa.feed_z(zc, pn(sp, "plunge"))?;
        return Ok(());
    }
    if !run.closed && (laps as i64) % 2 != 0 {
        laps += 1.0;
    }
    let back = o::reverse_loop(&run.prims);
    let n = laps as usize;
    for k in 0..n {
        let kk = k as f64;
        let prims = if run.closed || k % 2 == 0 { &run.prims } else { &back };
        pa.ramp(prims, z_top + ((zc - z_top) * kk) / laps, z_top + ((zc - z_top) * (kk + 1.0)) / laps, pn(sp, "ramp"));
    }
    Ok(())
}

/// `FLAT_OPS`.
pub fn flats_ops() -> Vec<(&'static str, OpFn)> {
    vec![("flats", op_flats)]
}
