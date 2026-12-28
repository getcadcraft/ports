//! cam-finish.js (0.17.0): the operations `opParallel` and `opScallop`, on the operation context and the mesh `Dropper`.

use crate::cam_blend::{BlendIn, Piece, blend_passes, blend_problem, cut_pass, gather_lines};
use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_dropper::{DropOpts, Dropper};
use crate::cam_finish::{
    CutDropper, EmitCtx, FinishHeights, cut_line, emit_runs, finish_heights, iso_lines, simplify, spacing_for, surface_distance,
};
use crate::cam_paths::Path;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

const DEG: f64 = std::f64::consts::PI / 180.0;
type R = Result<(), String>;

fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}

/// `finishHeights(op, ctx)` on the context.
pub fn finish_heights_of(op: &Value, ctx: &Ctx) -> FinishHeights {
    finish_heights(&op["params"], ctx.model.stock.max[2], ctx.clamp_z)
}

/// `emitRuns(runs, ctx, P, dr, tol, linkMax)` on the context: the deep-stock warning is given at the end.
pub fn emit_runs_ctx(
    runs: &[Vec<[f64; 3]>],
    ctx: &mut Ctx,
    h: &FinishHeights,
    pa: &mut Path,
    dr: &dyn CutDropper,
    tol: f64,
    link_max: f64,
) {
    let warn = {
        let c: &Ctx = ctx;
        let stock = |x: f64, y: f64, r: f64| c.stock_at(x, y, r);
        let ec = EmitCtx {
            feed: pn(&c.sp, "feed"),
            plunge: pn(&c.sp, "plunge"),
            tool_d: pn(&c.tool, "d"),
            retract: h.retract,
            clearance: h.clearance,
            stock_at: &stock,
        };
        emit_runs(runs, &ec, pa, dr, tol, link_max)
    };
    if let Some(w) = warn {
        ctx.warn(w, None);
    }
}

/// `opParallel(op, ctx, P)`: raster lines at any angle over the whole model.
pub fn op_parallel(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let p = op["params"].clone();
    let h = finish_heights_of(op, ctx);
    let mut dr = Dropper::new(
        &model,
        &tool,
        &DropOpts { leave: pn(&p, "leave"), floor: h.floor, slope: [pn(&p, "slopeFrom"), pn(&p, "slopeTo")], whole: false },
    )?;
    let s = pn(&p, "stepover") * pn(&tool, "d");
    let th = pn(&p, "angle") * DEG;
    let u = [js::cos(th), js::sin(th)];
    let v = [-js::sin(th), js::cos(th)];
    dr.skirt = ctx.two_sided && pn(&p, "slopeTo") >= 90.0;
    let e0 = if dr.skirt { pn(&tool, "d") / 2.0 } else { 0.0 };
    let (bmin, bmax) = (model.box_min, model.box_max);
    let b = ([bmin[0] - e0, bmin[1] - e0], [bmax[0] + e0, bmax[1] + e0]);
    let cs = [[b.0[0], b.0[1]], [b.1[0], b.0[1]], [b.1[0], b.1[1]], [b.0[0], b.1[1]]];
    let us: Vec<f64> = cs.iter().map(|c| c[0] * u[0] + c[1] * u[1]).collect();
    let vs: Vec<f64> = cs.iter().map(|c| c[0] * v[0] + c[1] * v[1]).collect();
    let fold = |a: &[f64], lo: bool| {
        a.iter().fold(if lo { f64::INFINITY } else { f64::NEG_INFINITY }, |m, x| if lo { js::min(m, *x) } else { js::max(m, *x) })
    };
    let (u0, u1, v0, v1) = (fold(&us, true), fold(&us, false), fold(&vs, true), fold(&vs, false));
    let nf = js::max(1.0, ((v1 - v0) / s - 1e-9).ceil());
    if !(nf < 5.0e6) {
        return Err("Invalid array length".to_string());
    }
    let n = nf as usize;
    let tol = pn(&p, "tolerance");
    let mut runs: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut flip = false;
    for k in 0..=n {
        let vv = v0 + ((v1 - v0) * k as f64) / nf;
        let a = [u[0] * u0 + v[0] * vv, u[1] * u0 + v[1] * vv];
        let e = [u[0] * u1 + v[0] * vv, u[1] * u1 + v[1] * vv];
        let mut pieces = cut_line(&dr, a, e, tol, 0.0);
        if flip {
            pieces.reverse();
            for r in pieces.iter_mut() {
                r.reverse();
            }
        }
        runs.extend(pieces);
        if jv::truthy(p.get("zigzag")) {
            flip = !flip;
        }
    }
    if runs.is_empty() {
        ctx.warn(t("mfg.finish.nothing", &[]), None);
        return Ok(());
    }
    emit_runs_ctx(&runs, ctx, &h, pa, &dr, tol, 2.5 * s);
    ctx.info_set("lines", jv::unum(n + 1));
    ctx.info_set("pieces", jv::unum(runs.len()));
    ctx.info_set("stepover", jv::num(s));
    Ok(())
}

/// `opScallop(op, ctx, P)`: passes a constant surface distance apart, so the cusp between neighbours stays at the height asked.
pub fn op_scallop(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let p = op["params"].clone();
    if jv::s(&tool, "kind") == "flat" {
        return Err(t("mfg.scallop.flat", &[]));
    }
    let h = finish_heights_of(op, ctx);
    let dr = Dropper::new(
        &model,
        &tool,
        &DropOpts { leave: pn(&p, "leave"), floor: h.floor, slope: [pn(&p, "slopeFrom"), pn(&p, "slopeTo")], whole: false },
    )?;
    let rb = (if jv::s(&tool, "kind") == "ball" { pn(&tool, "d") / 2.0 } else { pn(&tool, "cornerR") }) + pn(&p, "leave");
    let s = spacing_for(rb, pn(&p, "height"));
    let from_top = jv::s(&p, "from") == "top";
    let fc = js::max(0.02, js::min(s / 3.0, pn(&tool, "d") / 8.0));
    let f = surface_distance(model.box_min, model.box_max, &|x, y| model.height_at(x, y), fc, from_top, 1.5e6);
    let mut gmax = 0.0;
    for &g in &f.g {
        if g < f64::INFINITY && g > gmax {
            gmax = g;
        }
    }
    let nlf = js::max(1.0, (gmax / s - 1e-9).ceil());
    if !(nlf < 5.0e6) {
        return Err("Invalid array length".to_string());
    }
    let nl = nlf as usize;
    let tol = pn(&p, "tolerance");
    let climb = jv::truthy(p.get("climb"));
    let mut runs: Vec<(usize, Vec<[f64; 3]>)> = Vec::new();
    let side = f.c;
    for k in 0..nl {
        let level = js::min((k as f64 + 0.5) * s, js::max(gmax - 1e-6, f.c));
        for mut line in iso_lines(&f, level) {
            let mut score = 0.0;
            for q in 0..line.len().saturating_sub(1) {
                let (a, bb) = (line[q], line[q + 1]);
                let (dx, dy) = (bb[0] - a[0], bb[1] - a[1]);
                let l = js::hypot2(dx, dy);
                if l < 1e-9 {
                    continue;
                }
                let (mx, my) = ((a[0] + bb[0]) / 2.0, (a[1] + bb[1]) / 2.0);
                let hr = model.height_at(mx + (dy / l) * side, my - (dx / l) * side);
                let hl = model.height_at(mx - (dy / l) * side, my + (dx / l) * side);
                if hr > f64::NEG_INFINITY && hl > f64::NEG_INFINITY {
                    let d = hr - hl;
                    score += if d > 0.0 {
                        1.0
                    } else if d < 0.0 {
                        -1.0
                    } else {
                        0.0
                    };
                } else if hr > f64::NEG_INFINITY {
                    score += 1.0;
                } else if hl > f64::NEG_INFINITY {
                    score -= 1.0;
                }
            }
            if (climb && score < 0.0) || (!climb && score > 0.0) {
                line.reverse();
            }
            let mut cur: Vec<[f64; 3]> = Vec::new();
            let flush = |cur: &mut Vec<[f64; 3]>, runs: &mut Vec<(usize, Vec<[f64; 3]>)>| {
                if cur.len() > 1 {
                    let mut l = 0.0;
                    for q in 1..cur.len() {
                        l += js::hypot2(cur[q][0] - cur[q - 1][0], cur[q][1] - cur[q - 1][1]);
                    }
                    if l >= 3.0 * f.c {
                        runs.push((k, simplify(cur, tol / 4.0)));
                    }
                }
                cur.clear();
            };
            for q in &line {
                if dr.ok(q[0], q[1]) {
                    cur.push([q[0], q[1], dr.tip(q[0], q[1])]);
                } else {
                    flush(&mut cur, &mut runs);
                }
            }
            flush(&mut cur, &mut runs);
        }
    }
    if runs.is_empty() {
        ctx.warn(t("mfg.finish.nothing", &[]), None);
        return Ok(());
    }
    let mut ordered: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for k in 0..nl {
        let mut left: Vec<&Vec<[f64; 3]>> = runs.iter().filter(|r| r.0 == k).map(|r| &r.1).collect();
        while !left.is_empty() {
            let (mut bi, mut bd) = (0, f64::INFINITY);
            for (i, r) in left.iter().enumerate() {
                let d = match at {
                    Some(a) => js::hypot2(r[0][0] - a[0], r[0][1] - a[1]),
                    None => r[0][0] + r[0][1],
                };
                if d < bd {
                    bd = d;
                    bi = i;
                }
            }
            let r = left.remove(bi);
            at = r.last().copied();
            ordered.push(r.clone());
        }
    }
    emit_runs_ctx(&ordered, ctx, &h, pa, &dr, tol, 2.5 * s);
    ctx.info_set("spacing", jv::num(s));
    ctx.info_set("cusp", jv::num(pn(&p, "height")));
    ctx.info_set("passes", jv::unum(ordered.len()));
    ctx.info_set("reach", jv::num(gmax));
    Ok(())
}

fn flat2(p: &[f64], q: &[f64]) -> f64 {
    js::hypot2(q[0] - p[0], q[1] - p[1])
}

/// `opBlend(op, ctx, P)`: passes blended between the lines of picked edges, dropped onto the model.
pub fn op_blend(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let p = op["params"].clone();
    // picked(op, model)
    let edges = jv::arr(op["geo"].get("edges")).to_vec();
    if edges.is_empty() {
        return Err(t("mfg.blend.few", &[]));
    }
    let mut idx: Vec<i64> = Vec::new();
    for r in &edges {
        let k = model.edge_index(r);
        if k < 0 {
            return Err(t("mfg.err.edge_gone", &[]));
        }
        if !idx.contains(&k) {
            idx.push(k);
        }
    }
    let mut pieces = Vec::new();
    for &i in &idx {
        let pts = model.edge_path(i as usize).ok_or_else(|| t("mfg.blend.no_shape", &[]))?;
        pieces.push(Piece { i, pts });
    }
    let prefs: Vec<(i64, bool)> =
        jv::arr(op["geo"].get("lines")).iter().map(|r| (model.edge_index(r), jv::truthy(r.get("rev")))).filter(|r| r.0 >= 0).collect();
    let lines = gather_lines(&pieces, &prefs);
    if let Some(bad) = lines.iter().position(|l| l.error.is_some()) {
        return Err(blend_problem("branch", None, bad));
    }
    let h = finish_heights_of(op, ctx);
    let dr = Dropper::new(&model, &tool, &DropOpts { leave: pn(&p, "leave"), floor: h.floor, ..DropOpts::default() })?;
    let s = pn(&p, "stepover") * pn(&tool, "d");
    let along = jv::truthy(p.get("along"));
    let input: Vec<BlendIn> = lines.iter().map(|l| BlendIn { pts: l.pts.clone(), closed: l.closed, rev: l.rev }).collect();
    let b = blend_passes(&input, s, along, 1.0);
    if let Some(e) = b.error {
        return Err(blend_problem(e, b.lines, 0));
    }
    for &i in &b.twisted {
        let key = if lines.get(i).is_some_and(|l| l.rev) { "mfg.blend.twist_ticked" } else { "mfg.blend.twist" };
        ctx.warn(t(key, &[("n", F::N((i + 1) as f64))]), None);
    }
    let mut passes: Vec<Vec<[f64; 2]>> = b.passes.clone();
    if along && passes.len() > 1 {
        let inward = |a: &[[f64; 2]], c: &[[f64; 2]]| -> Vec<[f64; 2]> {
            a.iter()
                .enumerate()
                .map(|(j, q)| {
                    let o = c.get(j).copied().unwrap_or([f64::NAN, f64::NAN]);
                    let d = flat2(q, &o);
                    if d > 1e-6 { [q[0] + ((o[0] - q[0]) * 1e-4) / d, q[1] + ((o[1] - q[1]) * 1e-4) / d] } else { *q }
                })
                .collect()
        };
        let n = passes.len();
        passes[0] = inward(&b.passes[0], &b.passes[1]);
        passes[n - 1] = inward(&b.passes[n - 1], &b.passes[n - 2]);
    } else if !along {
        for pass in passes.iter_mut() {
            let m = pass.len().saturating_sub(1);
            for (a, c) in [(0usize, 1usize), (m, m.wrapping_sub(1))] {
                let (Some(qa), Some(qb)) = (pass.get(a).copied(), pass.get(c).copied()) else { continue };
                let d = flat2(&qa, &qb);
                if d > 1e-3 {
                    pass[a] = [qa[0] + ((qb[0] - qa[0]) * 1e-4) / d, qa[1] + ((qb[1] - qa[1]) * 1e-4) / d];
                }
            }
        }
    }
    let tol = pn(&p, "tolerance");
    let mut runs: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut flip = false;
    let mut cut_short = 0usize;
    for pass in &passes {
        let mut parts = cut_pass(&dr, pass, tol);
        if parts.len() != 1 {
            cut_short += 1;
        } else if let (Some(a), Some(z), Some(f0), Some(fl)) = (parts[0].first(), parts[0].last(), pass.first(), pass.last()) {
            if flat2(a, f0) > 0.05 || flat2(z, fl) > 0.05 {
                cut_short += 1;
            }
        }
        if flip {
            parts.reverse();
            for r in parts.iter_mut() {
                r.reverse();
            }
        }
        runs.extend(parts);
        if jv::truthy(p.get("zigzag")) {
            flip = !flip;
        }
    }
    if cut_short > 0 {
        ctx.warn(t("mfg.blend.cut_short", &[("n", F::N(cut_short as f64))]), None);
    }
    if runs.is_empty() {
        ctx.warn(t("mfg.finish.nothing", &[]), None);
        return Ok(());
    }
    emit_runs_ctx(&runs, ctx, &h, pa, &dr, tol, 2.5 * js::max(s, b.spacing));
    ctx.info_set("lines", jv::unum(passes.len()));
    ctx.info_set("pieces", jv::unum(runs.len()));
    ctx.info_set("stepover", jv::num(b.spacing));
    Ok(())
}

/// `FINISH_OPS` and the blend.
pub fn finish_ops() -> Vec<(&'static str, OpFn)> {
    vec![("parallel", op_parallel), ("scallop", op_scallop), ("blend", op_blend)]
}
