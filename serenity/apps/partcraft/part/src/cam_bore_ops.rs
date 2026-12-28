//! cam-bore.js (0.17.0): the operations `opBore` (a round hole milled to size by helices) and `opThreadMill` (a helix whose pitch
//! is the thread's, in holes and on round bosses), bound to the operation context.

use crate::cam_bore::{Levels, bore_radii, lead_half, levels_of, minor_diameter, picked_rounds};
use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_helix::{Helix, feed_at_centre, helix, on_circle};
use crate::cam_holes::{in_diameter_range, order_holes, travel_of};
use crate::cam_offset as o;
use crate::cam_paths::Path;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

type R = Result<(), String>;

fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn fmt(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}
fn f_(v: f64) -> F {
    F::S(fmt(v))
}
fn c2(h: &Value) -> [f64; 2] {
    let a = jv::arr(h.get("c"));
    let g = |k: usize| a.get(k).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}

fn levels(op: &Value, ctx: &Ctx, h: &Value) -> Levels {
    levels_of(&op["params"], ctx.model.stock.max[2], pn(h, "top"), pn(h, "bottom"), ctx.clamp_z)
}

fn rounds(op: &Value, ctx: &Ctx, bosses: bool) -> Result<Vec<Value>, String> {
    let model = ctx.model.clone();
    let faces = jv::arr(op["geo"].get("faces")).to_vec();
    picked_rounds(&faces, bosses, &|r| model.face_index(r), &|i| model.cylinder_info(i))
}

/// `opBore(op, ctx, P)`.
pub fn op_bore(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let kind = jv::s(&tool, "kind");
    if kind != "flat" && kind != "bull" {
        return Err(t("mfg.bore.tool", &[]));
    }
    let mut list = rounds(op, ctx, false)?;
    let num0 = |k: &str| if jv::truthy(p.get(k)) { pn(&p, k) } else { 0.0 };
    let (lo, hi) = (num0("diaMin"), num0("diaMax"));
    if list.is_empty() && (lo > 0.0 || hi > 0.0) {
        if hi > 0.0 && lo > hi {
            return Err(t("mfg.drill.range_order", &[]));
        }
        list = model.holes().into_iter().filter(|x| in_diameter_range(pn(x, "d"), lo, hi)).collect();
        if list.is_empty() {
            return Err(t("mfg.drill.range_none", &[]));
        }
    }
    if list.is_empty() {
        return Err(t("mfg.bore.pick", &[]));
    }
    let td = pn(&tool, "d");
    let target_of = |h: &Value| if pn(&p, "diameter") > 0.0 { pn(&p, "diameter") } else { pn(h, "d") };
    for h in &list {
        let target = target_of(h);
        if td >= js::min(pn(h, "d"), target) - 1e-6 {
            return Err(t("mfg.bore.too_wide", &[("d", f_(td)), ("hole", f_(js::min(pn(h, "d"), target)))]));
        }
        if target < pn(h, "d") - 1e-3 {
            return Err(t("mfg.bore.smaller", &[("target", f_(target)), ("hole", f_(pn(h, "d")))]));
        }
    }
    let order = order_holes(&list, "near", [model.stock.min[0], model.stock.min[1]]);
    ctx.info_set("travel", jv::num(travel_of(&order)));
    let r = td / 2.0;
    let ccw = jv::truthy(p.get("climb"));
    let mut diameters: Vec<String> = Vec::new();
    let mut deepest = 0.0_f64;
    let (pitch, breakthrough) = (pn(&p, "pitch"), pn(&p, "breakthrough"));
    for h in &order {
        let target = target_of(h);
        let s = fmt(target);
        if !diameters.contains(&s) {
            diameters.push(s);
        }
        let full = target / 2.0 - r;
        let finish = if pn(&p, "finishAllow") < full { pn(&p, "finishAllow") } else { 0.0 };
        let lv = levels(op, ctx, h);
        let through = jv::truthy(h.get("through"));
        let z_end = lv.bottom - if through { breakthrough } else { 0.0 };
        if !(lv.feed > z_end + 1e-6) {
            return Err(t("mfg.bore.no_depth", &[]));
        }
        deepest = js::max(deepest, lv.top - z_end);
        let c = c2(h);
        let radii = bore_radii(full - finish, r, pn(&p, "stepover") * td);
        pa.rapid(c[0], c[1], pa.pos.map_or(lv.clearance, |q| js::max(q[2], lv.clearance)));
        pa.rapid_z(lv.retract);
        for (k, &rho) in radii.iter().enumerate() {
            let f = feed_at_centre(pn(&sp, "feed"), rho, r, true);
            if k > 0 {
                pa.rapid_z(lv.retract);
                pa.rapid(c[0], c[1], lv.retract);
            }
            pa.feed_z(lv.feed, pn(&sp, "plunge"))?;
            lead_half(pa, c, rho, 0.0, lv.feed, ccw, f, false);
            let turns = (lv.feed - z_end) / pitch;
            let mut a = helix(pa, &Helix { c, r: rho, z0: lv.feed, z1: z_end, turns, ccw, f, a0: 0.0 });
            if !through || breakthrough < pitch {
                a = helix(pa, &Helix { c, r: rho, z0: z_end, z1: z_end, turns: 1.0, ccw, f, a0: a });
            }
            lead_half(pa, c, rho, a, z_end, ccw, f, true);
        }
        if finish > 0.0 || jv::truthy(p.get("springPass")) {
            let f = feed_at_centre(pn(&sp, "feed"), full, r, true);
            let n = if finish > 0.0 && jv::truthy(p.get("springPass")) { 2 } else { 1 };
            for _ in 0..n {
                lead_half(pa, c, full, 0.0, z_end, ccw, f, false);
                helix(pa, &Helix { c, r: full, z0: z_end, z1: z_end, turns: 1.0, ccw, f, a0: 0.0 });
                lead_half(pa, c, full, 0.0, z_end, ccw, f, true);
            }
        }
        pa.rapid_z(lv.clearance);
    }
    ctx.info_set("holes", jv::num(order.len() as f64));
    ctx.info_set("boreDia", Value::Array(diameters.into_iter().map(Value::String).collect()));
    if deepest > pn(&tool, "fluteLen") + 1e-6 {
        ctx.warn(t("mfg.drill.deep", &[("depth", f_(deepest)), ("flute", f_(pn(&tool, "fluteLen")))]), None);
    }
    Ok(())
}

struct Run {
    z0: f64,
    turns: f64,
}

/// `opThreadMill(op, ctx, P)`.
pub fn op_thread_mill(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    if jv::s(&tool, "kind") != "threadmill" {
        return Err(t("mfg.thread.tool", &[]));
    }
    let list = rounds(op, ctx, true)?;
    if list.is_empty() {
        return Err(t("mfg.thread.pick", &[]));
    }
    let (major, pitch) = (pn(&p, "diameter"), pn(&p, "pitch"));
    if !(major > 0.0) || !(pitch > 0.0) {
        return Err(t("mfg.thread.size_needed", &[]));
    }
    let r = pn(&tool, "d") / 2.0;
    let own = if pn(&tool, "pitch") > 0.0 { pn(&tool, "pitch") } else { 0.0 };
    let rows = if own != 0.0 { if jv::truthy(tool.get("rows")) { pn(&tool, "rows") } else { 1.0 } } else { 1.0 };
    if own != 0.0 && (own - pitch).abs() > 1e-6 {
        return Err(t("mfg.thread.pitch_tool", &[("tool", f_(own)), ("thread", f_(pitch))]));
    }
    let right = jv::s(&p, "hand") != "left";
    let mut paths: Vec<String> = Vec::new();
    let order = order_holes(&list, "near", [model.stock.min[0], model.stock.min[1]]);
    let (mut deepest, mut turns_all) = (0.0_f64, 0.0_f64);
    let passes = pn(&p, "passes");
    for h in &order {
        let inside = jv::truthy(h.get("hole"));
        let minor = minor_diameter(major, pitch, inside);
        if !(minor > 0.0) {
            return Err(t("mfg.thread.pitch_big", &[("pitch", f_(pitch)), ("d", f_(major))]));
        }
        let hd = pn(h, "d");
        if inside {
            if hd >= major - 1e-6 {
                return Err(t("mfg.thread.hole_big", &[("hole", f_(hd)), ("d", f_(major))]));
            }
            let fits = js::min(hd, minor);
            if pn(&tool, "d") >= fits - 1e-6 {
                return Err(t("mfg.thread.no_fit", &[("d", f_(pn(&tool, "d"))), ("minor", f_(fits))]));
            }
            if hd < minor - 0.25 * pitch {
                ctx.warn(t("mfg.thread.hole_small", &[("hole", f_(hd)), ("minor", f_(minor))]), None);
            }
        } else {
            if hd <= minor + 1e-6 {
                return Err(t("mfg.thread.boss_small", &[("boss", f_(hd)), ("minor", f_(minor))]));
            }
            if hd > major + 0.25 * pitch {
                ctx.warn(t("mfg.thread.boss_big", &[("boss", f_(hd)), ("d", f_(major))]), None);
            }
        }
        let lv = levels(op, ctx, h);
        let through = jv::truthy(h.get("through"));
        let mut len = if pn(&p, "length") > 0.0 { pn(&p, "length") } else { lv.top - lv.bottom };
        if !(len > 1e-6) {
            return Err(t("mfg.bore.no_depth", &[]));
        }
        if len > lv.top - pn(h, "bottom") + 1e-6 && !through {
            len = lv.top - pn(h, "bottom");
            ctx.warn(t("mfg.thread.short", &[("length", f_(len))]), None);
        }
        deepest = js::max(deepest, len);
        let climb = jv::truthy(p.get("climb"));
        let ccw = if inside { climb } else { !climb };
        let s = if ccw { 1.0 } else { -1.0 };
        let up = ccw == right;
        let target = if inside { major / 2.0 - r } else { minor / 2.0 + r };
        let key = fmt(if inside { major } else { minor });
        if !paths.contains(&key) {
            paths.push(key);
        }
        let face = pn(h, "r");
        let depth = if inside { major / 2.0 - face } else { face - minor / 2.0 };
        let mut radii: Vec<f64> = Vec::new();
        let mut k = 1.0;
        while k <= passes {
            radii.push(target + (if inside { -1.0 } else { 1.0 }) * depth * (1.0 - js::sqrt(k / passes)));
            k += 1.0;
        }
        if jv::truthy(p.get("springPass")) {
            radii.push(target);
        }
        let mut runs: Vec<Run> = Vec::new();
        if rows > 1.0 {
            let mut pitches = (len / pitch - 1e-9).ceil();
            if !through && lv.top - pitches * pitch < pn(h, "bottom") - 1e-6 {
                pitches = ((lv.top - pn(h, "bottom")) / pitch + 1e-9).floor();
                ctx.warn(t("mfg.thread.short", &[("length", f_(pitches * pitch))]), None);
            }
            if pitches < 1.0 {
                return Err(t("mfg.bore.no_depth", &[]));
            }
            let stations = (pitches / rows).ceil() as usize;
            for k in 0..stations {
                let base = lv.top - js::min((k as f64 + 1.0) * rows, pitches) * pitch;
                runs.push(Run { z0: if up { base } else { base + pitch }, turns: 1.0 });
            }
        } else {
            runs.push(Run { z0: if up { lv.top - len } else { lv.top }, turns: len / pitch });
        }
        let c = c2(h);
        let dz = if up { 1.0 } else { -1.0 };
        let lead = (dz * pitch) / 4.0;
        let a = js::max(js::max(2.0, r), face - target + r + 1.0);
        let mut first = true;
        for run in &runs {
            for &rho in &radii {
                let f = feed_at_centre(pn(&sp, "feed"), rho, r, inside);
                let z_end = run.z0 + dz * pitch * run.turns;
                turns_all += run.turns;
                if inside {
                    if first {
                        pa.rapid(c[0], c[1], pa.pos.map_or(lv.clearance, |q| js::max(q[2], lv.clearance)));
                        pa.rapid_z(lv.retract);
                        first = false;
                    }
                    pa.feed(c[0], c[1], run.z0 - lead, pn(&sp, "plunge"));
                    let a0 = o::arc(on_circle(c, rho / 2.0, 0.0), rho / 2.0, std::f64::consts::PI, s * std::f64::consts::PI, None, None);
                    pa.prim(&a0, run.z0 - lead, run.z0, f);
                    let end = helix(pa, &Helix { c, r: rho, z0: run.z0, z1: z_end, turns: run.turns, ccw, f, a0: 0.0 });
                    let a1 = o::arc(on_circle(c, rho / 2.0, end), rho / 2.0, end, s * std::f64::consts::PI, None, None);
                    pa.prim(&a1, z_end, z_end + lead, f);
                } else {
                    let start_centre = on_circle(c, rho + a, 0.0);
                    let from = -s * std::f64::consts::PI / 2.0;
                    let start = on_circle(start_centre, a, from);
                    pa.rapid_z(lv.retract);
                    if pa.pos.is_none() {
                        pa.rapid(start[0], start[1], lv.clearance);
                    }
                    let z = pa.pos.map_or(f64::NAN, |q| q[2]);
                    pa.rapid(start[0], start[1], z);
                    pa.rapid_z(lv.retract);
                    pa.feed_z(run.z0 - lead, pn(&sp, "plunge"))?;
                    let a0 = o::arc(start_centre, a, from, -s * std::f64::consts::PI / 2.0, None, None);
                    pa.prim(&a0, run.z0 - lead, run.z0, f);
                    let end = helix(pa, &Helix { c, r: rho, z0: run.z0, z1: z_end, turns: run.turns, ccw, f, a0: 0.0 });
                    let a1 = o::arc(on_circle(c, rho + a, end), a, end + std::f64::consts::PI, -s * std::f64::consts::PI / 2.0, None, None);
                    pa.prim(&a1, z_end, z_end + lead, f);
                    pa.rapid_z(lv.retract);
                }
            }
        }
        pa.rapid_z(lv.clearance);
    }
    ctx.info_set("holes", jv::num(order.len() as f64));
    ctx.info_set("threadPath", Value::Array(paths.into_iter().map(Value::String).collect()));
    ctx.info_set("threadInside", Value::Array(order.iter().map(|h| Value::Bool(jv::truthy(h.get("hole")))).collect()));
    ctx.info_set("threadTurns", jv::num(js::fixed_num(turns_all, 3)));
    ctx.no_sim = true;
    if rows == 1.0 && deepest > pn(&tool, "fluteLen") + 1e-6 {
        ctx.warn(t("mfg.thread.reach", &[("depth", f_(deepest)), ("reach", f_(pn(&tool, "fluteLen")))]), None);
    }
    Ok(())
}

/// `BORE_OPS`.
pub fn bore_ops() -> Vec<(&'static str, OpFn)> {
    vec![("bore", op_bore), ("threadmill", op_thread_mill)]
}
