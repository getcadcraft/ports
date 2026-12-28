//! cam-turn.js (0.17.0): the turning operations `turnface`, `turnrough`, `turnfinish`, `turngroove`, `turngroovefinish`, `turnpart`,
//! `turnthread` and `turndrill`, bound to the operation context. The lathe's own state (the spun profile and the stock model)
//! is `ctx.shared.lathe_state`, made by the first of them.

use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_materials::material_of;
use crate::cam_paths::Path;
use crate::cam_tools::{lathe_speeds, speeds as mill_speeds};
use crate::cam_turn::{
    LatheModel, LatheState, ToolShape, drop_shape, find_grooves, lathe_state, spun_profile, thin2, tool_shape, undercut,
};
use crate::cam_turn_words::tw;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

type R = Result<(), String>;
type P2 = [f64; 2];

fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn fmt(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}
fn opt(p: &Value, k: &str) -> Option<f64> {
    match p.get(k) {
        Some(x) if !x.is_null() => jv::as_num(Some(x)),
        _ => None,
    }
}
/// `rc[k] === -Infinity ? 0 : rc[k]`.
fn rcz(rc: &[f64], k: i64) -> f64 {
    let v = rc.get(k as usize).copied().unwrap_or(f64::NAN);
    if v == f64::NEG_INFINITY { 0.0 } else { v }
}
fn sv(s: &crate::cam_turn::LatheStock, j: i64) -> f64 {
    s.s.get(j as usize).copied().unwrap_or(f64::NAN)
}
fn pr(l: &LatheState, k: i64) -> f64 {
    l.prof.r.get(k as usize).copied().unwrap_or(f64::NAN)
}

/// `class Lathe`: moves in terms of the tool's reference point; writes the programmed point and cuts the stock.
struct Lathe {
    shape: ToolShape,
    at: Option<P2>,
    before: f64,
    cut: f64,
}

impl Lathe {
    fn new(l: &LatheState, shape: ToolShape) -> Lathe {
        Lathe { shape, at: None, before: l.stock.volume(), cut: 0.0 }
    }
    fn prog(&self, z: f64, r: f64) -> [f64; 3] {
        [r - self.shape.tip_dr, 0.0, z - self.shape.tip_dz]
    }
    fn rapid(&mut self, pa: &mut Path, z: f64, r: f64) {
        let p = self.prog(z, r);
        pa.rapid(p[0], p[1], p[2]);
        self.at = Some([z, r]);
    }
    fn feed(&mut self, pa: &mut Path, l: &mut LatheState, z: f64, r: f64, f: f64) {
        let p = self.prog(z, r);
        pa.feed(p[0], p[1], p[2], f);
        if let Some(a) = self.at {
            l.stock.sweep(&self.shape, a, [z, r]);
            self.cut += js::hypot2(z - a[0], r - a[1]);
        }
        self.at = Some([z, r]);
    }
    fn done(&self, ctx: &mut Ctx, l: &mut LatheState, extra: Vec<(&str, Value)>) {
        let g = l.stock.gouges(crate::cam_turn::GOUGE_TOL);
        ctx.path_kind = Some("lathe".into());
        ctx.frame = Some(jv::obj(vec![("o", Value::Array(vec![jv::num(l.c[0]), jv::num(l.c[1]), jv::num(0.0)]))]));
        ctx.tip = Some(jv::obj(vec![("dr", jv::num(self.shape.tip_dr)), ("dz", jv::num(self.shape.tip_dz))]));
        let at: Vec<Value> = g
            .iter()
            .take(20)
            .map(|q| Value::Array(vec![jv::num(l.c[0] + pr(l, l.stock.k_of(q[0]))), jv::num(l.c[1]), jv::num(q[1])]))
            .collect();
        ctx.sim_result = Some(jv::obj(vec![
            ("removed", jv::num(js::max(0.0, self.before - l.stock.volume()))),
            ("gouges", jv::unum(g.len())),
            ("at", Value::Array(at)),
            ("rapidCuts", jv::num(0.0)),
            ("rapidAt", Value::Array(vec![])),
        ]));
        jv::set(&mut ctx.info, "cutLength", jv::num(self.cut));
        for (k, v) in extra {
            jv::set(&mut ctx.info, k, v);
        }
        if l.box_ && !l.warned_box {
            ctx.warn(t("mfg.turn.box_stock", &[]), None);
            l.warned_box = true;
        }
    }
}

/// `latheState(ctx)`: made once per program.
fn state_of(ctx: &mut Ctx) -> LatheState {
    if let Some(l) = ctx.shared.lathe_state.take() {
        return l;
    }
    let model = ctx.main_model.clone();
    let st = &model.stock0;
    let cylinder = if st.kind == "cylinder" { Some((st.c.unwrap_or([f64::NAN; 2]), st.r.unwrap_or(f64::NAN))) } else { None };
    let lm = LatheModel {
        cylinder,
        stock_min: st.min,
        stock_max: st.max,
        top: model.top,
        bottom: model.bottom,
        positions: &model.mesh.positions,
        indices: &model.mesh.indices,
    };
    let l = lathe_state(&lm);
    ctx.shared.lathe = Some(jv::obj(vec![
        ("c", Value::Array(vec![jv::num(l.c[0]), jv::num(l.c[1])])),
        ("rStock", jv::num(l.r_stock)),
        ("top", jv::num(l.top)),
        ("bottom", jv::num(l.bottom)),
        ("stockTop", jv::num(l.stock_top)),
        ("box", Value::Bool(l.box_)),
    ]));
    l
}

/// `setup(op, ctx, kinds)`.
fn setup(ctx: &mut Ctx, kinds: &[&str]) -> Result<LatheState, String> {
    let tool = ctx.tool.clone();
    let kind = jv::s(&tool, "kind").to_string();
    if !kinds.contains(&kind.as_str()) {
        return Err(t(
            match kinds[0] {
                "groove" => "mfg.turn.tool_groove",
                "drill" => "mfg.turn.tool_drill",
                _ => "mfg.turn.tool_turn",
            },
            &[],
        ));
    }
    let l = state_of(ctx);
    let mat = material_of(Some(&ctx.setup));
    let machine = ctx.setup.get("machine").cloned();
    if kind == "drill" {
        let m = mill_speeds(&tool, Some(&mat), machine.as_ref());
        let g = |k: &str| m.get(k).cloned().unwrap_or(Value::Null);
        ctx.sp = jv::obj(vec![
            ("rpm", g("rpm")),
            ("feed", g("fz")),
            ("plunge", g("fz")),
            ("ramp", g("fz")),
            ("vc", g("vc")),
            ("fz", g("fz")),
            ("clamped", g("clamped")),
            ("source", g("source")),
            ("lathe", Value::Bool(true)),
            ("css", Value::Null),
            ("fixedRpm", g("rpm")),
            ("maxRpm", machine.as_ref().and_then(|m| m.get("maxRpm")).cloned().unwrap_or(Value::Null)),
            ("refD", tool.get("d").cloned().unwrap_or(Value::Null)),
        ]);
    } else {
        ctx.sp = lathe_speeds(&tool, Some(&mat), machine.as_ref(), 2.0 * l.r_stock);
    }
    Ok(l)
}

fn finish_state(ctx: &mut Ctx, l: LatheState) {
    ctx.shared.lathe_state = Some(l);
}

fn with_state(op: &Value, ctx: &mut Ctx, pa: &mut Path, kinds: &[&str], body: fn(&Value, &mut Ctx, &mut Path, &mut LatheState) -> R) -> R {
    let mut l = setup(ctx, kinds)?;
    let r = body(op, ctx, pa, &mut l);
    finish_state(ctx, l);
    r
}

fn face_body(op: &Value, ctx: &mut Ctx, pa: &mut Path, l: &mut LatheState) -> R {
    let (p, tool, sp) = (op["params"].clone(), ctx.tool.clone(), ctx.sp.clone());
    let shape = tool_shape(&tool, 0.0);
    let rn = shape.rn;
    let mut tl = Lathe::new(l, shape);
    let z_end = l.top + pn(&p, "leave");
    let z_from = l.stock_top;
    let r_safe = l.r_stock + pn(&p, "clearance") + rn;
    let z_safe = l.stock_top + pn(&p, "clearance") + rn;
    let n = if z_from > z_end + 1e-9 { js::max(1.0, ((z_from - z_end) / pn(&p, "stepdown") - 1e-9).ceil()) } else { 1.0 };
    tl.rapid(pa, z_safe, r_safe);
    let mut i = 1.0;
    while i <= n {
        let zf = if z_from > z_end + 1e-9 { z_from - ((z_from - z_end) * i) / n } else { z_end };
        tl.rapid(pa, zf + rn, r_safe);
        tl.feed(pa, l, zf + rn, -pn(&p, "past"), pn(&sp, "feed"));
        tl.feed(pa, l, zf + rn + 0.5, -pn(&p, "past") + 0.5, pn(&sp, "feed"));
        tl.rapid(pa, zf + rn + 0.5, r_safe);
        i += 1.0;
    }
    tl.rapid(pa, z_safe, r_safe);
    tl.done(ctx, l, vec![("levels", jv::num(n))]);
    Ok(())
}

fn rough_body(op: &Value, ctx: &mut Ctx, pa: &mut Path, l: &mut LatheState) -> R {
    let (p, tool, sp) = (op["params"].clone(), ctx.tool.clone(), ctx.sp.clone());
    let shape = tool_shape(&tool, 0.0);
    let rn = shape.rn;
    let mut tl = Lathe::new(l, shape);
    let rc = l.drop_for(&tool, pn(&p, "leave")).clone();
    let z_stop = opt(&p, "stopZ").unwrap_or(l.bottom) + rn;
    let z_front = l.stock_top + pn(&p, "clearance") + rn;
    let r_safe = l.r_stock + pn(&p, "clearance") + rn;
    let z_safe = z_front;
    let (k_top, k_stop) = (l.stock.k_of(l.stock_top + rn), l.stock.k_of(z_stop + 1e-9));
    let mut r_min = f64::INFINITY;
    let mut k = k_stop;
    while k <= k_top {
        r_min = js::min(r_min, js::max(0.0, rcz(&rc, k)));
        k += 1;
    }
    let depth = pn(&p, "depth");
    let mut levels: Vec<f64> = Vec::new();
    let mut r = l.r_stock + rn - depth;
    while r > r_min + 1e-6 {
        levels.push(r);
        r -= depth;
    }
    let mut passes = 0usize;
    let dz = l.stock.dz;
    let c_rn = (rn / dz).ceil() as i64;
    tl.rapid(pa, z_safe, r_safe);
    for &r in &levels {
        let mut k = k_top;
        while k >= k_stop {
            if !(rcz(&rc, k) <= r + 1e-9) {
                k -= 1;
                continue;
            }
            let mut e = k;
            while e - 1 >= k_stop && rcz(&rc, e - 1) <= r + 1e-9 {
                e -= 1;
            }
            let (mut hi, mut lo) = (-1i64, -1i64);
            let mut j = k;
            while j >= e {
                if sv(&l.stock, j) > r - rn + 1e-6 {
                    if hi < 0 {
                        hi = j;
                    }
                    lo = j;
                }
                j -= 1;
            }
            if hi >= 0 {
                let open = k == k_top;
                let za = if open { z_front } else { l.stock.z_of(js::min(k as f64, (hi + c_rn + 1) as f64) as i64) };
                let zb = js::max(z_stop, l.stock.z_of(js::max(e as f64, (lo - c_rn - 1) as f64) as i64));
                if za > zb + 1e-9 {
                    if open {
                        tl.rapid(pa, za, r_safe);
                        tl.rapid(pa, za, r);
                    } else {
                        tl.rapid(pa, za, r_safe);
                        tl.rapid(pa, za, js::min(r_safe, js::max(r, l.stock.max_in(za, rn) + rn + 0.5)));
                        tl.feed(pa, l, za, r, pn(&sp, "plunge"));
                    }
                    tl.feed(pa, l, zb, r, pn(&sp, "feed"));
                    tl.feed(pa, l, js::min(za, zb + pn(&p, "pullout")), r + pn(&p, "pullout"), pn(&sp, "feed"));
                    tl.rapid(pa, js::min(za, zb + pn(&p, "pullout")), r_safe);
                    passes += 1;
                }
            }
            k = e - 1;
        }
    }
    let pts = l.outline(&rc, z_stop, 0.005);
    if pts.len() > 1 {
        let z_in = js::max(pts[0][0] + pn(&p, "clearance"), l.stock_top + rn + 0.5);
        tl.rapid(pa, z_in, r_safe);
        tl.rapid(pa, z_in, pts[0][1]);
        for q in &pts {
            tl.feed(pa, l, q[0], q[1], pn(&sp, "feed"));
        }
        let last = pts[pts.len() - 1];
        tl.feed(pa, l, last[0], js::max(last[1], l.stock.max_in(last[0], rn) + rn) + pn(&p, "pullout"), pn(&sp, "feed"));
        tl.rapid(pa, last[0], r_safe);
    }
    tl.rapid(pa, z_safe, r_safe);
    tl.done(ctx, l, vec![("passes", jv::unum(passes)), ("levels", jv::unum(levels.len()))]);
    Ok(())
}

fn finish_body(op: &Value, ctx: &mut Ctx, pa: &mut Path, l: &mut LatheState) -> R {
    let (p, tool, sp) = (op["params"].clone(), ctx.tool.clone(), ctx.sp.clone());
    let shape = tool_shape(&tool, 0.0);
    let rn = shape.rn;
    let mut tl = Lathe::new(l, shape);
    let rc = l.drop_for(&tool, pn(&p, "leave")).clone();
    let z_stop = opt(&p, "stopZ").unwrap_or(l.bottom) + rn;
    let r_safe = l.r_stock + pn(&p, "clearance") + rn;
    let z_safe = l.stock_top + pn(&p, "clearance") + rn;
    let pts = l.outline(&rc, z_stop, pn(&p, "tolerance") / 2.0);
    if pts.len() < 2 {
        ctx.warn(t("mfg.turn.nothing", &[]), None);
        tl.done(ctx, l, vec![]);
        return Ok(());
    }
    let f = js::round(pn(&sp, "feed") * pn(&p, "feedFactor") * 1000.0) / 1000.0;
    tl.rapid(pa, z_safe, r_safe);
    let z_in = js::max(pts[0][0] + pn(&p, "clearance"), l.stock_top + rn + 0.5);
    tl.rapid(pa, z_in, r_safe);
    tl.rapid(pa, z_in, pts[0][1]);
    for q in &pts {
        tl.feed(pa, l, q[0], q[1], f);
    }
    let last = pts[pts.len() - 1];
    tl.feed(pa, l, last[0], js::max(last[1], l.stock.max_in(last[0], rn) + rn) + 0.5, f);
    tl.rapid(pa, last[0], r_safe);
    tl.rapid(pa, z_safe, r_safe);
    let mut missed = 0usize;
    let (a, b) = (l.stock.k_of(z_stop), l.stock.k_of(l.top - 1e-6));
    let mut k = a;
    while k <= b {
        if pr(l, k) > f64::NEG_INFINITY && sv(&l.stock, k) - pr(l, k) > pn(&p, "leave") + rn + 0.1 {
            missed += 1;
        }
        k += 1;
    }
    let dz = l.stock.dz;
    if missed > 0 {
        ctx.warn(t("mfg.turn.unreached", &[("mm", F::S(fmt(missed as f64 * dz)))]), None);
    }
    tl.done(ctx, l, vec![("points", jv::unum(pts.len())), ("unreached", jv::num(missed as f64 * dz))]);
    Ok(())
}

fn groove_body(op: &Value, ctx: &mut Ctx, pa: &mut Path, l: &mut LatheState) -> R {
    let (p, tool, sp) = (op["params"].clone(), ctx.tool.clone(), ctx.sp.clone());
    let shape = tool_shape(&tool, 0.0);
    let mut tl = Lathe::new(l, shape);
    let w = pn(&tool, "d");
    let rg = l.drop_for(&tool, pn(&p, "leave")).clone();
    let z_hi = js::min(opt(&p, "zFrom").unwrap_or(l.top), l.top) - w / 2.0;
    let z_lo = js::max(opt(&p, "zTo").unwrap_or(l.bottom), l.bottom) + w / 2.0;
    let r_safe = l.r_stock + pn(&p, "clearance");
    let z_safe = l.stock_top + pn(&p, "clearance") + w;
    if !(z_hi >= z_lo - 1e-9) {
        return Err(t("mfg.groove.range", &[]));
    }
    let dz = l.stock.dz;
    let min_depth = pn(&p, "minDepth");
    let want = |s: &crate::cam_turn::LatheStock, k: i64| -> bool {
        let z = s.z_of(k);
        let g = js::max(0.0, rcz(&rg, k));
        let mut wide = 0usize;
        let mut j = s.k_of(z - w / 2.0 + dz);
        let hi = s.k_of(z + w / 2.0 - dz);
        while j <= hi {
            if sv(s, j) - g > min_depth {
                wide += 1;
            }
            j += 1;
        }
        wide as f64 * dz >= 0.2
    };
    let step = js::max(dz, w * pn(&p, "stepover"));
    let (mut plunges, mut deepest) = (0usize, 0.0_f64);
    tl.rapid(pa, z_safe, r_safe);
    let mut k = l.stock.k_of(z_hi);
    let k_lo = l.stock.k_of(z_lo);
    let peck = pn(&p, "peck");
    while k >= k_lo {
        if !want(&l.stock, k) {
            k -= 1;
            continue;
        }
        let mut e = k;
        while e - 1 >= k_lo && want(&l.stock, e - 1) {
            e -= 1;
        }
        let (za, zb) = (l.stock.z_of(k), l.stock.z_of(e));
        let n = js::max(0.0, ((za - zb) / step - 1e-9).ceil());
        let mut i = 0.0;
        while i <= n {
            let z = if n > 0.0 { za - ((za - zb) * i) / n } else { (za + zb) / 2.0 };
            let kk = l.stock.k_of(z);
            let bottom = js::max(0.0, rcz(&rg, kk));
            let from = l.stock.max_in(z, w / 2.0);
            i += 1.0;
            if !(from - bottom > 1e-6) {
                continue;
            }
            tl.rapid(pa, z, r_safe);
            tl.rapid(pa, z, js::min(r_safe, from + 0.5));
            if peck > 0.0 {
                let mut r = from - peck;
                while r > bottom + 1e-9 {
                    tl.feed(pa, l, z, r, pn(&sp, "feed"));
                    tl.rapid(pa, z, r + js::min(0.3, peck / 2.0));
                    r -= peck;
                }
            }
            tl.feed(pa, l, z, bottom, pn(&sp, "feed"));
            tl.rapid(pa, z, r_safe);
            plunges += 1;
            deepest = js::max(deepest, from - bottom);
        }
        k = e - 1;
    }
    tl.rapid(pa, z_safe, r_safe);
    if plunges == 0 {
        ctx.warn(t("mfg.groove.nothing", &[]), None);
    }
    if deepest > pn(&tool, "fluteLen") {
        ctx.warn(t("mfg.groove.deep", &[("depth", F::S(fmt(deepest))), ("reach", F::S(fmt(pn(&tool, "fluteLen"))))]), None);
    }
    tl.done(ctx, l, vec![("plunges", jv::unum(plunges)), ("deepest", jv::num(deepest))]);
    Ok(())
}

fn groove_finish_body(op: &Value, ctx: &mut Ctx, pa: &mut Path, l: &mut LatheState) -> R {
    let (p, tool, sp) = (op["params"].clone(), ctx.tool.clone(), ctx.sp.clone());
    let shape = tool_shape(&tool, 0.0);
    let mut tl = Lathe::new(l, shape);
    let w = pn(&tool, "d");
    let model = ctx.main_model.clone();
    let pos = &model.mesh.positions;
    let z_hi = js::min(opt(&p, "zFrom").unwrap_or(l.top), l.top);
    let z_lo = js::max(opt(&p, "zTo").unwrap_or(l.bottom), l.bottom);
    if !(z_hi - z_lo >= w - 1e-9) {
        return Err(t("mfg.groove.range", &[]));
    }
    let r_safe = l.r_stock + pn(&p, "clearance");
    let z_safe = l.stock_top + pn(&p, "clearance") + w;
    let f = js::round(pn(&sp, "feed") * pn(&p, "feedFactor") * 1000.0) / 1000.0;
    let eps = 0.003;
    let (mut grooves, mut passes, mut found, mut deepest) = (0usize, 0usize, 0usize, 0.0_f64);
    tl.rapid(pa, z_safe, r_safe);
    let c = l.c;
    for g in find_grooves(&l.prof, l.bottom, l.top, pn(&p, "minDepth")) {
        if g.zb < z_lo || g.za > z_hi {
            continue;
        }
        found += 1;
        let at = fmt((g.za + g.zb) / 2.0);
        let narrow = |ctx: &mut Ctx| {
            ctx.warn(
                tw("mfg.groovefin.narrow", &[("z", F::S(at.clone())), ("width", F::S(fmt(g.zb - g.za))), ("blade", F::S(fmt(w)))]),
                None,
            )
        };
        if g.zb - g.za < w - 2.0 * l.prof.dz {
            narrow(ctx);
            continue;
        }
        let dz = js::min(l.prof.dz, js::max(0.001, (g.zb - g.za) / 16000.0));
        let z0 = l.top - ((l.top - (g.za - w - 1.0)) / dz).ceil() * dz;
        let fine = spun_profile(pos, &model.mesh.indices, c, z0, g.zb + w + 1.0, dz);
        let rc = drop_shape(&fine, &tool_shape(&tool, pn(&p, "leave")));
        let lo = js::max(g.za, z_lo + w / 2.0);
        let hi = js::min(g.zb, z_hi - w / 2.0);
        let (mut i0, mut i1, mut floor) = (-1i64, -1i64, f64::INFINITY);
        for k in 0..fine.n as i64 {
            let z = z0 + (k as f64 + 0.5) * dz;
            if z < lo - 1e-9 || z > hi + 1e-9 || !(rc[k as usize] < g.level - 0.01) {
                continue;
            }
            if i0 < 0 {
                i0 = k;
            }
            i1 = k;
            floor = js::min(floor, js::max(0.0, rc[k as usize]));
        }
        if i0 < 0 || g.level - floor < js::min(pn(&p, "minDepth"), g.level - g.floor) - 0.01 {
            narrow(ctx);
            continue;
        }
        let need = l.stock.max_in((g.za + g.zb) / 2.0, (g.zb - g.za) / 2.0) - floor;
        if need > pn(&tool, "fluteLen") + 1e-6 {
            ctx.warn(
                tw(
                    "mfg.groovefin.deep",
                    &[("z", F::S(at.clone())), ("depth", F::S(fmt(need))), ("reach", F::S(fmt(pn(&tool, "fluteLen"))))],
                ),
                None,
            );
            continue;
        }
        if undercut(pos, &model.mesh.indices, c, &g) {
            ctx.warn(tw("mfg.groovefin.undercut", &[("z", F::S(at.clone()))]), None);
        }
        let z_of = |k: i64| z0 + (k as f64 + 0.5) * dz;
        let mid = (z_of(i0) + z_of(i1)) / 2.0;
        let ov = pn(&p, "overlap");
        let k_a = js::max(i0 as f64, js::min(i1 as f64, js::round((mid - ov - z0) / dz - 0.5))) as i64;
        let k_b = js::min(i1 as f64, js::max(i0 as f64, js::round((mid + ov - z0) / dz - 0.5))) as i64;
        for (from, to) in [(i1, k_a), (i0, k_b)] {
            let mut pts: Vec<P2> = Vec::new();
            let stp: i64 = if to >= from { 1 } else { -1 };
            let mut k = from;
            loop {
                pts.push([z_of(k), js::max(0.0, rc[k as usize])]);
                if k == to {
                    break;
                }
                k += stp;
            }
            let path: Vec<P2> = thin2(&pts, eps).into_iter().map(|[z, r]| [z, r + eps]).collect();
            let [z, r] = path[0];
            let top = js::max(l.stock.max_in(z, w / 2.0), r);
            tl.rapid(pa, z, r_safe);
            tl.rapid(pa, z, js::min(r_safe, top + 0.5));
            for q in &path {
                tl.feed(pa, l, q[0], q[1], f);
            }
            tl.rapid(pa, path[path.len() - 1][0], r_safe);
            passes += 1;
        }
        grooves += 1;
        deepest = js::max(deepest, need);
    }
    tl.rapid(pa, z_safe, r_safe);
    if found == 0 {
        ctx.warn(tw("mfg.groovefin.none", &[]), None);
    }
    tl.done(ctx, l, vec![("grooves", jv::unum(grooves)), ("passes", jv::unum(passes)), ("deepest", jv::num(deepest))]);
    Ok(())
}

fn part_body(op: &Value, ctx: &mut Ctx, pa: &mut Path, l: &mut LatheState) -> R {
    let (p, tool, sp) = (op["params"].clone(), ctx.tool.clone(), ctx.sp.clone());
    let shape = tool_shape(&tool, 0.0);
    let mut tl = Lathe::new(l, shape);
    let w = pn(&tool, "d");
    let z = opt(&p, "z").unwrap_or(l.bottom) - w / 2.0;
    let r_safe = l.r_stock + pn(&p, "clearance");
    let z_safe = l.stock_top + pn(&p, "clearance") + w;
    let from = js::max(l.stock.max_in(z, w / 2.0), 0.0);
    tl.rapid(pa, z_safe, r_safe);
    tl.rapid(pa, z, r_safe);
    tl.rapid(pa, z, js::min(r_safe, from + 0.5));
    let (peck, past) = (pn(&p, "peck"), pn(&p, "past"));
    if peck > 0.0 {
        let mut r = from - peck;
        while r > -past + 1e-9 {
            tl.feed(pa, l, z, r, pn(&sp, "feed"));
            tl.rapid(pa, z, r + js::min(0.3, peck / 2.0));
            r -= peck;
        }
    }
    tl.feed(pa, l, z, -past, pn(&sp, "feed"));
    tl.rapid(pa, z, r_safe);
    tl.rapid(pa, z_safe, r_safe);
    if from > pn(&tool, "fluteLen") {
        ctx.warn(t("mfg.groove.deep", &[("depth", F::S(fmt(from))), ("reach", F::S(fmt(pn(&tool, "fluteLen"))))]), None);
    }
    tl.done(ctx, l, vec![("z", jv::num(z - w / 2.0))]);
    Ok(())
}

fn thread_body(op: &Value, ctx: &mut Ctx, pa: &mut Path, l: &mut LatheState) -> R {
    let p = op["params"].clone();
    let pitch = pn(&p, "pitch");
    let depth = if pn(&p, "depth") > 0.0 { pn(&p, "depth") } else { 0.6134 * pitch };
    let r_maj = pn(&p, "diameter") / 2.0;
    let z_start = opt(&p, "zStart").unwrap_or(l.top + js::max(2.0 * pitch, 2.0));
    let z_end = l.top - pn(&p, "length");
    let r_safe = js::max(l.r_stock, r_maj) + pn(&p, "clearance");
    let z_safe = js::max(l.stock_top + pn(&p, "clearance"), z_start);
    if !(z_start > z_end) {
        return Err(t("mfg.thread.range", &[]));
    }
    if depth >= r_maj {
        return Err(t("mfg.thread.depth", &[]));
    }
    let rapid = |pa: &mut Path, z: f64, r: f64| pa.rapid(r, 0.0, z);
    rapid(pa, z_safe, r_safe);
    let passes = pn(&p, "passes");
    let mut cuts: Vec<f64> = Vec::new();
    let mut i = 1.0;
    while i <= passes {
        cuts.push(depth * js::sqrt(i / passes));
        i += 1.0;
    }
    let mut i = 0.0;
    while i < pn(&p, "spring") {
        cuts.push(depth);
        i += 1.0;
    }
    for d in &cuts {
        rapid(pa, z_start, r_safe);
        rapid(pa, z_start, r_maj - d);
        pa.moves.push(jv::obj(vec![("k", "thread".into()), ("p", jv::pt3([r_maj - d, 0.0, z_end])), ("f", jv::num(pitch))]));
        pa.pos = Some([r_maj - d, 0.0, z_end]);
        rapid(pa, z_end, r_safe);
    }
    rapid(pa, z_safe, r_safe);
    let mut shoulder = false;
    let (a, b) = (l.stock.k_of(z_end - 2.0 * pitch), l.stock.k_of(z_end));
    let mut k = a;
    while k <= b {
        if pr(l, k) > r_maj + 0.05 {
            shoulder = true;
        }
        k += 1;
    }
    if shoulder {
        ctx.warn(t("mfg.thread.shoulder", &[]), None);
    }
    lathe_flags(ctx, l);
    jv::set(&mut ctx.info, "passes", jv::unum(cuts.len()));
    jv::set(&mut ctx.info, "depth", jv::num(depth));
    jv::set(&mut ctx.info, "minor", jv::num(2.0 * (r_maj - depth)));
    Ok(())
}

/// The path kind, frame, tip and simulation result of a turning operation that does not cut the stock model.
fn lathe_flags(ctx: &mut Ctx, l: &LatheState) {
    ctx.path_kind = Some("lathe".into());
    ctx.frame = Some(jv::obj(vec![("o", Value::Array(vec![jv::num(l.c[0]), jv::num(l.c[1]), jv::num(0.0)]))]));
    ctx.tip = Some(jv::obj(vec![("dr", jv::num(0.0)), ("dz", jv::num(0.0))]));
    ctx.sim_result = Some(jv::obj(vec![
        ("removed", jv::num(0.0)),
        ("gouges", jv::num(0.0)),
        ("at", Value::Array(vec![])),
        ("rapidCuts", jv::num(0.0)),
        ("rapidAt", Value::Array(vec![])),
    ]));
}

fn drill_body(op: &Value, ctx: &mut Ctx, pa: &mut Path, l: &mut LatheState) -> R {
    let (p, sp) = (op["params"].clone(), ctx.sp.clone());
    let z_safe = l.stock_top + pn(&p, "clearance");
    let z_end = l.top - pn(&p, "depth");
    pa.rapid(0.0, 0.0, z_safe);
    let z = l.stock_top + js::min(1.0, pn(&p, "clearance"));
    pa.rapid(0.0, 0.0, z);
    let peck = pn(&p, "peck");
    if peck > 0.0 {
        let mut cur = l.stock_top;
        while cur > z_end + 1e-9 {
            let next = js::max(z_end, cur - peck);
            pa.feed(0.0, 0.0, next, pn(&sp, "feed"));
            if next > z_end + 1e-9 {
                pa.rapid(0.0, 0.0, z);
                pa.rapid(0.0, 0.0, next + 0.5);
            }
            cur = next;
        }
    } else {
        pa.feed(0.0, 0.0, z_end, pn(&sp, "feed"));
    }
    pa.rapid(0.0, 0.0, z_safe);
    lathe_flags(ctx, l);
    jv::set(&mut ctx.info, "depth", jv::num(pn(&p, "depth")));
    let tool = ctx.tool.clone();
    if pn(&p, "depth") > pn(&tool, "fluteLen") {
        ctx.warn(t("mfg.drill.deep", &[("depth", F::S(fmt(pn(&p, "depth")))), ("flute", F::S(fmt(pn(&tool, "fluteLen"))))]), None);
    }
    Ok(())
}

pub fn op_turn_face(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    with_state(op, ctx, pa, &["turn"], face_body)
}
pub fn op_turn_rough(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    with_state(op, ctx, pa, &["turn"], rough_body)
}
pub fn op_turn_finish(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    with_state(op, ctx, pa, &["turn"], finish_body)
}
pub fn op_turn_groove(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    with_state(op, ctx, pa, &["groove"], groove_body)
}
pub fn op_turn_groove_finish(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    with_state(op, ctx, pa, &["groove"], groove_finish_body)
}
pub fn op_turn_part(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    with_state(op, ctx, pa, &["groove"], part_body)
}
pub fn op_turn_thread(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    with_state(op, ctx, pa, &["turn"], thread_body)
}
pub fn op_turn_drill(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    with_state(op, ctx, pa, &["drill"], drill_body)
}

/// `TURN_OPS`.
pub fn turn_ops() -> Vec<(&'static str, OpFn)> {
    vec![
        ("turnface", op_turn_face),
        ("turnrough", op_turn_rough),
        ("turnfinish", op_turn_finish),
        ("turngroove", op_turn_groove),
        ("turngroovefinish", op_turn_groove_finish),
        ("turnpart", op_turn_part),
        ("turnthread", op_turn_thread),
        ("turndrill", op_turn_drill),
    ]
}
