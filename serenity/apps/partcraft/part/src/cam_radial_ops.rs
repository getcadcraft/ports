//! cam-radial.js (0.17.0): the operations `opRadial` (spokes from a centre) and `opSpiral` (an Archimedean spiral), for domes and
//! bowls, on the mesh drop cutter.

use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_dropper::{DropOpts, Dropper};
use crate::cam_finish::{CutDropper, cut_line};
use crate::cam_finish_ops::{emit_runs_ctx, finish_heights_of};
use crate::cam_paths::Path;
use crate::cam_radial::{cut_curve, radial_spokes, round_area, spiral_curve};
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;

type R = Result<(), String>;
const DEG: f64 = std::f64::consts::PI / 180.0;

fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}

/// A param with the JS default for `undefined` (a missing key).
fn pd(p: &Value, k: &str, d: f64) -> f64 {
    match p.get(k) {
        None => d,
        Some(_) => jv::n(p, k),
    }
}

fn reverse_runs(runs: Vec<Vec<[f64; 3]>>) -> Vec<Vec<[f64; 3]>> {
    runs.into_iter()
        .rev()
        .map(|mut r| {
            r.reverse();
            r
        })
        .collect()
}

/// `opRadial(op, ctx, P)`.
pub fn op_radial(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let p = op["params"].clone();
    let h = finish_heights_of(op, ctx);
    let dr = Dropper::new(
        &model,
        &tool,
        &DropOpts { leave: pn(&p, "leave"), floor: h.floor, slope: [pn(&p, "slopeFrom"), pn(&p, "slopeTo")], whole: false },
    )?;
    let ra = round_area(model.box_min, model.box_max, &p)?;
    let (c, r_in, r_out) = (ra.c, ra.r_in, ra.r_out);
    let s0 = pn(&p, "stepover") * pn(&tool, "d");
    let angle = if pn(&p, "spokeAngle") > 0.0 { pn(&p, "spokeAngle") } else { s0 / r_out / DEG };
    let s = angle * DEG * r_out;
    let spokes = radial_spokes(angle, r_out, r_in, s, pd(&p, "startAngle", 0.0), pd(&p, "sweepAngle", 360.0))?;
    let tol = pn(&p, "tolerance");
    let dir = jv::s(&p, "radialDir").to_string();
    let mut runs: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut flip = dir == "in";
    for k in &spokes {
        let u = [js::cos(k.a * DEG), js::sin(k.a * DEG)];
        let mut pieces = cut_line(&dr, [c[0] + u[0] * k.r0, c[1] + u[1] * k.r0], [c[0] + u[0] * r_out, c[1] + u[1] * r_out], tol, 0.0);
        if flip {
            pieces = reverse_runs(pieces);
        }
        runs.extend(pieces);
        if dir == "zigzag" {
            flip = !flip;
        }
    }
    if runs.is_empty() {
        ctx.warn(t("mfg.finish.nothing", &[]), None);
        return Ok(());
    }
    emit_runs_ctx(&runs, ctx, &h, pa, &dr, tol, 2.5 * s);
    ctx.info_set("spokes", jv::unum(spokes.len()));
    ctx.info_set("spokeAngle", jv::num(angle));
    ctx.info_set("pieces", jv::unum(runs.len()));
    ctx.info_set("stepover", jv::num(s));
    ctx.info_set("rOut", jv::num(r_out));
    Ok(())
}

/// `opSpiral(op, ctx, P)`.
pub fn op_spiral(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let p = op["params"].clone();
    let h = finish_heights_of(op, ctx);
    let dr = Dropper::new(
        &model,
        &tool,
        &DropOpts { leave: pn(&p, "leave"), floor: h.floor, slope: [pn(&p, "slopeFrom"), pn(&p, "slopeTo")], whole: false },
    )?;
    let ra = round_area(model.box_min, model.box_max, &p)?;
    let (c, r_in, r_out) = (ra.c, ra.r_in, ra.r_out);
    let pitch = pn(&p, "stepover") * pn(&tool, "d");
    let sp = spiral_curve(c, r_in, r_out, pitch, if jv::truthy(p.get("climb")) { 1.0 } else { -1.0 })?;
    let ds = js::min(dr.r() / 4.0, 1.0);
    let len = 2.0 * std::f64::consts::PI * ((r_in + r_out) / 2.0) * sp.turns + 2.0 * std::f64::consts::PI * (r_out + r_in);
    let n = js::max(64.0, js::max(len / ds, sp.total * 48.0).ceil());
    if n > 4e5 {
        return Err(t("mfg.round.too_many", &[]));
    }
    let tol = pn(&p, "tolerance");
    let mut runs = cut_curve(&dr, &|u| sp.at(u), n, tol);
    if jv::s(&p, "spiralDir") == "in" {
        runs = reverse_runs(runs);
    }
    if runs.is_empty() {
        ctx.warn(t("mfg.finish.nothing", &[]), None);
        return Ok(());
    }
    emit_runs_ctx(&runs, ctx, &h, pa, &dr, tol, 2.5 * pitch);
    ctx.info_set("turns", jv::num(sp.turns));
    ctx.info_set("pieces", jv::unum(runs.len()));
    ctx.info_set("stepover", jv::num(pitch));
    ctx.info_set("rOut", jv::num(r_out));
    Ok(())
}

/// `ROUND_OPS`.
pub fn radial_ops() -> Vec<(&'static str, OpFn)> {
    vec![("radial", op_radial), ("spiral", op_spiral)]
}
