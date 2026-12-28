//! cam-cycle.js — a canned cycle as the plain moves a control makes of it (a leaf module: the posts, the simulation and
//! cam-paths.js share it). [`PECK_BACKOFF`] is the G83/G73 back-off as LinuxCNC documents it; [`peck_steps`] gives the
//! depth of each peck from the R plane down to z; [`expand_cycle`] turns a cycle into rapid/feed moves (and `dwell`
//! waits), starting at z = init over the first hole.

use crate::js;
use crate::jv;
use serde_json::Value;

/// mm: G83/G73 back-off as LinuxCNC documents it (Fanuc: a machine parameter).
/// `HOLE_CYCLES` (cam-cycle.js): the cycles of a hole that is drilled already.
pub const HOLE_CYCLES: [&str; 3] = ["tap", "ream", "bore"];

/// `CYCLE_TOOL`: the kind of tool each hole cycle needs.
pub const CYCLE_TOOL: [(&str, &str); 3] = [("tap", "tap"), ("ream", "reamer"), ("bore", "bore")];

pub const PECK_BACKOFF: f64 = 0.254;

/// `peckSteps(q, reduce, qmin, total, limit)`: the depth of each peck from the R plane down to z (the last one is what is
/// left). With `reduce` each peck is that much shorter than the one before, never shorter than `qmin`.
pub fn peck_steps(q: f64, reduce: f64, qmin: f64, total: f64, limit: usize) -> Vec<f64> {
    let mut out = Vec::new();
    let mut left = total;
    let limit = if limit == 0 { usize::MAX } else { limit };
    while left > 1e-9 && out.len() < limit {
        let n = out.len() as f64;
        let step = if reduce > 0.0 { js::max(js::min(qmin, q), q - n * reduce) } else { q };
        out.push(js::min(step, left));
        left -= step;
    }
    out
}

fn move_of(k: &str, p: [f64; 3], f: Option<f64>) -> Value {
    let mut pairs = vec![("k", Value::from(k)), ("p", jv::pt3(p))];
    if let Some(f) = f {
        pairs.push(("f", jv::num(f)));
    }
    jv::obj(pairs)
}

/// `expandCycle(m)`: a canned cycle as plain rapid/feed moves (what the control does), starting at z = init over the
/// first hole. A cycle with `dwell` (seconds) also has `{k:'dwell', s}` at the bottom of each hole; with `reduce` and
/// `qmin` its pecks get shorter.
pub fn expand_cycle(m: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let mf = |k: &str| jv::n(m, k);
    let kind = jv::s(m, "kind");
    let mut z = mf("init");
    let reduce = mf("reduce");
    let qmin = mf("qmin");
    let dwell = mf("dwell");
    let f = mf("f");
    for hl in jv::arr(m.get("holes")) {
        let at = jv::arr(hl.get("at"));
        let x = at.first().and_then(|v| jv::as_num(Some(v))).unwrap_or(0.0);
        let y = at.get(1).and_then(|v| jv::as_num(Some(v))).unwrap_or(0.0);
        let r = jv::n(hl, "r");
        let hz = jv::n(hl, "z");
        let q = jv::n(hl, "q");
        out.push(move_of("rapid", [x, y, z], None));
        out.push(move_of("rapid", [x, y, r], None));
        if HOLE_CYCLES.contains(&kind) {
            // MW.1751: in at the feed; out at the same feed (a tap reverses), or the spindle stops and the tool leaves at
            // rapid (boring bar). The moves of a tap are for the simulation and the checks only.
            out.push(move_of("feed", [x, y, hz], Some(f)));
            if dwell > 0.0 {
                out.push(jv::obj(vec![("k", "dwell".into()), ("s", jv::num(dwell))]));
            }
            if kind == "bore" && jv::s(m, "out") == "stop" {
                out.push(jv::obj(vec![("k", "spindle".into()), ("on", Value::Bool(false))]));
                out.push(move_of("rapid", [x, y, r], None));
                out.push(jv::obj(vec![("k", "spindle".into()), ("on", Value::Bool(true))]));
            } else {
                out.push(move_of("feed", [x, y, r], Some(f)));
            }
            z = if jv::s(hl, "ret") == "r" { r } else { mf("init") };
            if z != r {
                out.push(move_of("rapid", [x, y, z], None));
            }
            continue;
        }
        if kind == "drill" || !(q > 0.0) {
            out.push(move_of("feed", [x, y, hz], Some(f)));
        } else {
            let mut cur = r;
            let mut n = 0.0f64;
            while cur > hz + 1e-9 {
                let step = if reduce > 0.0 {
                    let n0 = n;
                    n += 1.0;
                    js::max(js::min(qmin, q), q - n0 * reduce)
                } else {
                    q
                };
                let next = js::max(hz, cur - step);
                if kind == "peck" && cur < r {
                    out.push(move_of("rapid", [x, y, cur + PECK_BACKOFF], None));
                }
                out.push(move_of("feed", [x, y, next], Some(f)));
                if next > hz + 1e-9 {
                    if kind == "peck" {
                        out.push(move_of("rapid", [x, y, r], None));
                    } else {
                        out.push(move_of("rapid", [x, y, next + PECK_BACKOFF], None));
                    }
                }
                cur = next;
            }
        }
        if dwell > 0.0 {
            out.push(jv::obj(vec![("k", "dwell".into()), ("s", jv::num(dwell))]));
        }
        z = if jv::s(hl, "ret") == "r" { r } else { mf("init") };
        out.push(move_of("rapid", [x, y, z], None));
    }
    out
}
