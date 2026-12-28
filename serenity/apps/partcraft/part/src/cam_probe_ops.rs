//! cam-probe.js (0.17.0): the probing operation `opProbe`: touch the part with a probe and set (or only measure) the work
//! offset from where it was found. One cycle per picked face: a flat face looking up the tool axis (`z`), a flat face square
//! to work X or Y (`x`, `y`), a full round face along the tool axis (`center`, four touches).

use crate::cam_ctx::{Ctx, OpFn};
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
/// The k-th number of an array field (NaN when missing).
fn at_n(v: &Value, key: &str, k: usize) -> f64 {
    jv::arr(v.get(key)).get(k).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN)
}

fn set_move(action: &Value, kvs: Vec<(&str, Value)>) -> Value {
    let mut m = jv::obj(vec![
        ("k", "probeset".into()),
        ("action", action.clone()),
        ("expect", Value::Null),
        ("cx", Value::Null),
        ("cy", Value::Null),
    ]);
    for (k, v) in kvs {
        jv::set(&mut m, k, v);
    }
    m
}

/// `opProbe(op, ctx, P)`.
pub fn op_probe(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    if jv::s(&tool, "kind") != "probe" {
        return Err(t("mfg.probe.tool", &[]));
    }
    let refs = jv::arr(op["geo"].get("faces")).to_vec();
    if refs.is_empty() {
        return Err(t("mfg.probe.pick", &[]));
    }
    let rb = pn(&tool, "d") / 2.0;
    let st = model.stock.max[2];
    let mut clearance = st + pn(&p, "clearance");
    let mut retract = js::min(clearance, st + pn(&p, "retract"));
    if let Some(c) = ctx.clamp_z {
        clearance = js::max(clearance, c);
        retract = js::max(retract, c);
    }
    let feed = pn(&sp, "feed");
    let pos = if feed > 0.0 { js::min(1000.0, feed * 10.0) } else { 500.0 };
    let (approach, over_, depth) = (pn(&p, "approach"), pn(&p, "over"), pn(&p, "depth"));
    let action = p.get("action").cloned().unwrap_or(Value::Null);
    let z_range = |fi: usize| {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let tf = model.mesh.tri_face.as_deref().unwrap_or(&[]);
        for (k, f) in tf.iter().enumerate() {
            if *f as i64 == fi as i64 {
                for e in 0..3 {
                    let vi = model.mesh.indices.get(k * 3 + e).map_or(0, |v| *v as usize);
                    let z = model.mesh.positions.get(vi * 3 + 2).copied().unwrap_or(f64::NAN);
                    if z < lo {
                        lo = z;
                    }
                    if z > hi {
                        hi = z;
                    }
                }
            }
        }
        (lo, hi)
    };
    let free = |x: f64, y: f64, z: f64| {
        [[0.0, 0.0], [rb, 0.0], [-rb, 0.0], [0.0, rb], [0.0, -rb]].iter().all(|d| !(model.height_at(x + d[0], y + d[1]) > z + 1e-6))
    };
    let probe = |pa: &mut Path, target: [f64; 3], axis: &str, n: usize| {
        pa.moves.push(jv::obj(vec![
            ("k", "probe".into()),
            ("p", jv::pt3(target)),
            ("f", jv::num(feed)),
            ("axis", axis.into()),
            ("n", jv::unum(n)),
        ]));
        pa.pos = Some(target);
    };
    let over = |pa: &mut Path, x: f64, y: f64| {
        if pa.pos.is_none() {
            pa.rapid(x, y, clearance);
        } else {
            pa.rapid_z(retract);
            pa.rapid(x, y, retract);
        }
    };
    let mut cycles: Vec<String> = Vec::new();
    for r in &refs {
        let i = model.face_index(r);
        if i < 0 {
            return Err(t("mfg.err.face_gone", &[("name", F::S(jv::s(r, "name").to_string()))]));
        }
        let f = model.faces.get(i as usize).cloned().unwrap_or(Value::Null);
        let is_plane = jv::s(&f, "type") == "plane" && jv::truthy(f.get("n"));
        let (n0, n1, n2) = (at_n(&f, "n", 0), at_n(&f, "n", 1), at_n(&f, "n", 2));
        if is_plane && n2 > 1.0 - 1e-9 {
            let (x, y, z) = (at_n(&f, "at", 0), at_n(&f, "at", 1), at_n(&f, "o", 2));
            if model.height_at(x, y) > z + model.tol + 1e-3 {
                return Err(t("mfg.probe.covered", &[]));
            }
            over(pa, x, y);
            pa.feed(x, y, z + approach, pos);
            probe(pa, [x, y, z - over_], "z", 1);
            pa.moves.push(set_move(&action, vec![("kind", "z".into()), ("expect", jv::num(z))]));
            pa.feed(x, y, z + approach, pos);
            cycles.push("z".into());
        } else if is_plane && n2.abs() < 1e-9 && ((n0.abs() - 1.0).abs() < 1e-9 || (n1.abs() - 1.0).abs() < 1e-9) {
            let ax = if n0.abs() > 0.5 { 0 } else { 1 };
            let sgn = js::sign(if ax == 0 { n0 } else { n1 });
            let (lo, hi) = z_range(i as usize);
            let z = js::max(lo, hi - depth - rb);
            let at = [at_n(&f, "at", 0), at_n(&f, "at", 1)];
            let mut start = at;
            start[ax] += sgn * (rb + approach);
            let mut target = at;
            target[ax] += sgn * (rb - over_);
            if !free(start[0], start[1], z) {
                return Err(t("mfg.probe.blocked", &[]));
            }
            over(pa, start[0], start[1]);
            pa.feed(start[0], start[1], z, pos);
            let kind = if ax == 1 { "y" } else { "x" };
            probe(pa, [target[0], target[1], z], kind, 1);
            pa.moves.push(set_move(&action, vec![("kind", kind.into()), ("expect", jv::num(at[ax] + sgn * rb))]));
            pa.feed(start[0], start[1], z, pos);
            cycles.push(kind.into());
        } else if jv::s(&f, "type") == "cylinder" {
            let Some(h) = model.cylinder_info(i) else { return Err(t("mfg.probe.round", &[])) };
            if !jv::truthy(h.get("full")) {
                return Err(t("mfg.probe.round", &[]));
            }
            let (cx, cy) = (at_n(&h, "c", 0), at_n(&h, "c", 1));
            let (hr, top, bottom) = (pn(&h, "r"), pn(&h, "top"), pn(&h, "bottom"));
            let z = js::max(bottom, top - depth - rb);
            let dirs: [(f64, f64, &str); 4] = [(1.0, 0.0, "x"), (-1.0, 0.0, "x"), (0.0, 1.0, "y"), (0.0, -1.0, "y")];
            if jv::truthy(h.get("hole")) {
                if hr - rb < 0.5 {
                    return Err(t("mfg.probe.small", &[("d", F::S(fmt(2.0 * hr))), ("ball", F::S(fmt(pn(&tool, "d"))))]));
                }
                over(pa, cx, cy);
                pa.feed(cx, cy, z, pos);
                for (n, (dx, dy, axis)) in dirs.iter().enumerate() {
                    let near = hr - rb - approach;
                    if near > 0.01 {
                        pa.feed(cx + dx * near, cy + dy * near, z, pos);
                    }
                    probe(pa, [cx + dx * (hr - rb + over_), cy + dy * (hr - rb + over_), z], axis, n + 1);
                    pa.feed(cx, cy, z, pos);
                }
            } else {
                for (n, (dx, dy, axis)) in dirs.iter().enumerate() {
                    let out = hr + rb + approach;
                    let (sx, sy) = (cx + dx * out, cy + dy * out);
                    if !free(sx, sy, z) {
                        return Err(t("mfg.probe.blocked", &[]));
                    }
                    over(pa, sx, sy);
                    pa.feed(sx, sy, z, pos);
                    probe(pa, [cx + dx * (hr + rb - over_), cy + dy * (hr + rb - over_), z], axis, n + 1);
                    pa.feed(sx, sy, z, pos);
                }
            }
            pa.moves.push(set_move(&action, vec![("kind", "center".into()), ("cx", jv::num(cx)), ("cy", jv::num(cy))]));
            cycles.push("center".into());
        } else {
            return Err(t("mfg.probe.kinds", &[]));
        }
    }
    pa.rapid_z(clearance);
    ctx.path_kind = Some("probe".to_string());
    ctx.no_sim = true;
    ctx.info_set("cycles", jv::unum(cycles.len()));
    ctx.info_set("kinds", Value::Array(cycles.into_iter().map(Value::String).collect()));
    Ok(())
}

/// `PROBE_OPS`.
pub fn probe_ops() -> Vec<(&'static str, OpFn)> {
    vec![("probe", op_probe)]
}
