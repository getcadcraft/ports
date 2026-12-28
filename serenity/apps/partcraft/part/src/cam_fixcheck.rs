//! cam-fixtures.js — the fixture check (0.17.0): [`fixture_refusal`], [`check_fixture_moves`], [`fixture_warnings`] and
//! [`check_program_fixtures`]. Moves are the segments `cam_paths::segments` gives; obstacles are `cam_fixtures::obstacles`.

use crate::cam::op_group;
use crate::cam_holder::{Part, holder_discs, part_top};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

const RED_CAP: usize = 3000;
const TOL_Z: f64 = 0.02;

fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn is_arc(s: &Value) -> bool {
    jv::s(s, "k") == "arc"
}

/// `fixtureRefusal(study, groups)`: why fixtures are drawn but not checked in this study: `turn`, `sides`, `rotary` or None.
pub fn fixture_refusal(study: &Value) -> Option<&'static str> {
    let s = &study["setup"];
    let ops: Vec<&Value> = jv::arr(study.get("ops")).iter().filter(|o| !jv::truthy(o.get("suppressed"))).collect();
    let group = |o: &Value| op_group(jv::s(o, "type"));
    if ops.iter().any(|o| group(o) == Some("turn")) {
        return Some("turn");
    }
    if jv::truthy(s.get("sides")) {
        return Some("sides");
    }
    let kin = match s["machine"].get("kin") {
        Some(v) if jv::truthy(Some(v)) => v.as_str().unwrap_or(""),
        _ => "none",
    };
    if kin != "none" || ops.iter().any(|o| group(o) == Some("multi")) {
        return Some("rotary");
    }
    None
}

fn length_of(s: &Value) -> f64 {
    let (a, b) = (p3(s.get("a")), p3(s.get("b")));
    if !is_arc(s) {
        js::hypot3(b[0] - a[0], b[1] - a[1], b[2] - a[2])
    } else {
        let c = p3(s.get("c"));
        js::hypot2(jv::n(s, "sw").abs() * js::hypot2(a[0] - c[0], a[1] - c[1]), b[2] - a[2])
    }
}
fn point_at(s: &Value, u: f64) -> [f64; 3] {
    let (a, b) = (p3(s.get("a")), p3(s.get("b")));
    if !is_arc(s) {
        return [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u];
    }
    let c = p3(s.get("c"));
    let r = js::hypot2(a[0] - c[0], a[1] - c[1]);
    let an = js::atan2(a[1] - c[1], a[0] - c[0]) + jv::n(s, "sw") * u;
    [c[0] + r * js::cos(an), c[1] + r * js::sin(an), a[2] + (b[2] - a[2]) * u]
}

struct Disc {
    h: f64,
    r: f64,
    part: &'static str,
}

/// `checkFixtureMoves(tool, fixtures, segs, cap)`: one operation's moves against the fixtures. `tool` with or without a holder.
/// -> `{status 'clear'|'hit'|'unchecked', list [{id, name, at, depth, part, fast}], red, hits, capped?, samples}`.
pub fn check_fixture_moves(tool: &Value, fixtures: &[Value], segs: &[Value], cap: usize) -> Value {
    let mut discs = vec![Disc { h: 0.0, r: jv::n(tool, "d") / 2.0, part: "cutter" }];
    if jv::truthy(tool.get("holder")) {
        let hd = holder_discs(tool);
        for (k, part) in [("shank", "shank"), ("holder", "holder")] {
            for d in jv::arr(hd.get(k)) {
                discs.push(Disc { h: jv::n(d, "h"), r: jv::n(d, "r"), part });
            }
        }
    }
    let reach = discs.iter().fold(f64::NEG_INFINITY, |m, d| js::max(m, d.r));
    struct Fx {
        id: Value,
        name: Value,
        min: [f64; 3],
        max: [f64; 3],
        mesh: Part,
    }
    let fx: Vec<Fx> = fixtures
        .iter()
        .map(|f| Fx {
            id: f.get("id").cloned().unwrap_or(Value::Null),
            name: f.get("name").cloned().unwrap_or(Value::Null),
            min: p3(f.get("min")),
            max: p3(f.get("max")),
            mesh: Part::from_value(f.get("mesh").unwrap_or(&Value::Null)),
        })
        .collect();
    let thin = fixtures.iter().fold(f64::INFINITY, |m, f| js::min(m, jv::n(f, "thin")));
    let d_tool = jv::n(tool, "d");
    let fine = js::max(0.1, js::min(js::min(1.0, js::max(0.25, d_tool / 6.0)), thin / 2.0));
    let mut near: Vec<&Value> = Vec::new();
    for s in segs {
        let (a, b) = (p3(s.get("a")), p3(s.get("b")));
        let c = p3(s.get("c"));
        let rad = if is_arc(s) { js::hypot2(a[0] - c[0], a[1] - c[1]) } else { 0.0 };
        let lo: Vec<f64> = (0..2).map(|k| (if is_arc(s) { c[k] - rad } else { js::min(a[k], b[k]) }) - reach).collect();
        let hi: Vec<f64> = (0..2).map(|k| (if is_arc(s) { c[k] + rad } else { js::max(a[k], b[k]) }) + reach).collect();
        let low = js::min(a[2], b[2]);
        if fx.iter().any(|f| low < f.max[2] && lo[0] <= f.max[0] && hi[0] >= f.min[0] && lo[1] <= f.max[1] && hi[1] >= f.min[1]) {
            near.push(s);
        }
    }
    let total = near.iter().fold(0.0, |n, s| n + length_of(s));
    let step = js::max(fine, total / js::max(1.0, cap as f64 - near.len() as f64));
    let capped = if step > thin + 1e-9 { Some(step) } else { None };
    // found: (id, record) in first-seen order
    let mut found: Vec<(Value, Value)> = Vec::new();
    let mut red: Vec<f64> = Vec::new();
    let mut hits: Vec<Value> = Vec::new();
    let mut samples = 0usize;
    let mut sample = |p: [f64; 3], fast: bool, found: &mut Vec<(Value, Value)>| -> bool {
        let [x, y, z] = p;
        let mut hit = false;
        samples += 1;
        for f in &fx {
            if z >= f.max[2] || x + reach < f.min[0] || x - reach > f.max[0] || y + reach < f.min[1] || y - reach > f.max[1] {
                continue;
            }
            for d in &discs {
                let floor = z + d.h + TOL_Z;
                if floor >= f.max[2] {
                    continue;
                }
                let top = part_top(&f.mesh, x, y, d.r - 1e-6, floor, false);
                if !(top > floor) {
                    continue;
                }
                hit = true;
                let depth = top - z - d.h;
                match found.iter_mut().find(|(id, _)| jv::strict_eq(Some(id), Some(&f.id))) {
                    None => found.push((
                        f.id.clone(),
                        jv::obj(vec![
                            ("id", f.id.clone()),
                            ("name", f.name.clone()),
                            ("at", jv::pt3(p)),
                            ("depth", jv::num(depth)),
                            ("part", d.part.into()),
                            ("fast", Value::Bool(fast)),
                        ]),
                    )),
                    Some((_, was)) => {
                        if depth > jv::n(was, "depth") {
                            jv::set(was, "at", jv::pt3(p));
                            jv::set(was, "depth", jv::num(depth));
                            jv::set(was, "part", d.part.into());
                        }
                        if fast {
                            jv::set(was, "fast", Value::Bool(true));
                        }
                    }
                }
            }
        }
        hit
    };
    for s in &near {
        let n = js::max(1.0, (length_of(s) / step).ceil()) as i64;
        let fast = jv::s(s, "k") == "rapid";
        let mut prev: Option<[f64; 3]> = None;
        let mut prev_hit = false;
        for i in 0..=n {
            let p = point_at(s, i as f64 / n as f64);
            let hit = sample(p, fast, &mut found);
            if hit && red.len() < RED_CAP * 6 {
                let q = match prev {
                    Some(q) if prev_hit || i > 0 => q,
                    _ => point_at(s, js::min(1.0, (i + 1) as f64 / n as f64)),
                };
                red.extend_from_slice(&[q[0], q[1], q[2], p[0], p[1], p[2]]);
            }
            prev = Some(p);
            prev_hit = hit;
        }
        if prev_hit && hits.len() < RED_CAP {
            hits.push(jv::pt3(p3(s.get("b"))));
        }
    }
    let list: Vec<Value> = found.into_iter().map(|(_, v)| v).collect();
    let status = if !list.is_empty() {
        "hit"
    } else if capped.is_some() {
        "unchecked"
    } else {
        "clear"
    };
    let mut out =
        jv::obj(vec![("status", status.into()), ("list", Value::Array(list)), ("red", jv::nums(&red)), ("hits", Value::Array(hits))]);
    if let Some(c) = capped {
        jv::set(&mut out, "capped", jv::num(c));
    }
    jv::set(&mut out, "samples", jv::unum(samples));
    out
}

fn f2(v: f64) -> String {
    js::num_str(js::fixed_num(v, 2))
}

/// `fixtureWarnings(r)`: the sentences for an operation's warning list (lengths in millimeters).
pub fn fixture_warnings(r: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for h in jv::arr(r.get("list")) {
        let at = p3(h.get("at"));
        let mut s = t(
            &format!("mfg.fix.warn.{}", jv::s(h, "part")),
            &[
                ("name", F::S(jv::as_str(h.get("name")).unwrap_or("").to_string())),
                ("x", F::S(f2(at[0]))),
                ("y", F::S(f2(at[1]))),
                ("z", F::S(f2(at[2]))),
                ("depth", F::S(f2(jv::n(h, "depth")))),
            ],
        );
        if jv::truthy(h.get("fast")) {
            s.push(' ');
            s.push_str(&t("mfg.fix.warn_fast", &[]));
        }
        out.push(s);
    }
    if jv::truthy(r.get("capped")) {
        out.push(t("mfg.fix.warn_capped", &[("step", F::S(f2(jv::n(r, "capped"))))]));
    }
    if jv::s(r, "reason") == "tilted" {
        out.push(t("mfg.fix.warn_tilted", &[]));
    }
    out
}

/// `checkProgramFixtures(paths, {fixtures, origin, groups, segmentsOf, refused})`: the whole program against the setup's
/// fixtures, after a pattern has put the moves at every place. The first section of each operation gets the record `fixture`
/// for all its places, and its warnings. `segments_of(path, start)` is `cam_paths::segments` of that one path.
pub fn check_program_fixtures(
    paths: &mut [Value],
    fixtures: &[Value],
    origin: [f64; 3],
    refused: Option<&str>,
    segments_of: &dyn Fn(&Value, Option<&Value>) -> Vec<Value>,
) {
    if fixtures.is_empty() {
        return;
    }
    let solid = if refused.is_some() { Vec::new() } else { crate::cam_fixtures::obstacles(fixtures, origin) };
    // per operation id (first seen first): (index of its first path, the result record)
    let mut by_op: Vec<(Value, usize, Value)> = Vec::new();
    let mut last: Option<(Value, Value)> = None; // (tool id, where the last move ended)
    for pi in 0..paths.len() {
        let p = paths[pi].clone();
        let kind = op_group(jv::s(&p["op"], "type"));
        let has_moves = !jv::arr(p.get("moves")).is_empty();
        if !has_moves
            || jv::truthy(p.get("error"))
            || jv::truthy(p.get("suppressed"))
            || !jv::truthy(p.get("tool"))
            || !matches!(kind, Some("mill") | Some("probe"))
        {
            if has_moves {
                last = None;
            }
            continue;
        }
        let op_id = p["op"].get("id").cloned().unwrap_or(Value::Null);
        let slot = match by_op.iter().position(|(id, _, _)| jv::strict_eq(Some(id), Some(&op_id))) {
            Some(k) => k,
            None => {
                by_op.push((
                    op_id.clone(),
                    pi,
                    jv::obj(vec![
                        ("status", "clear".into()),
                        ("list", Value::Array(vec![])),
                        ("red", Value::Array(vec![])),
                        ("hits", Value::Array(vec![])),
                    ]),
                ));
                by_op.len() - 1
            }
        };
        let tilted = jv::truthy(p.get("frame").and_then(|f| f.get("Q")));
        if refused.is_some() || tilted {
            let rec = &mut by_op[slot].2;
            jv::set(rec, "status", "unchecked".into());
            jv::set(rec, "reason", refused.unwrap_or("tilted").into());
            last = None;
            continue;
        }
        let tool_id = p["tool"].get("id").cloned();
        let start = match &last {
            Some((lt, at)) if jv::strict_eq(Some(lt), tool_id.as_ref()) => Some(at.clone()),
            _ => None,
        };
        let segs = segments_of(&p, start.as_ref());
        let r = check_fixture_moves(&p["tool"], &solid, &segs, crate::cam_fixtures::FIXTURE_SAMPLE_CAP);
        let all = &mut by_op[slot].2;
        let mut list: Vec<Value> = jv::arr(all.get("list")).to_vec();
        for h in jv::arr(r.get("list")) {
            match list.iter_mut().find(|x| jv::strict_eq(x.get("id"), h.get("id"))) {
                None => list.push(h.clone()),
                Some(was) => {
                    let fast = jv::truthy(was.get("fast")) || jv::truthy(h.get("fast"));
                    if jv::n(h, "depth") > jv::n(was, "depth") {
                        if let (Value::Object(w), Value::Object(hh)) = (&mut *was, h) {
                            for (k, v) in hh {
                                w.insert(k.clone(), v.clone());
                            }
                        }
                    }
                    jv::set(was, "fast", Value::Bool(fast));
                }
            }
        }
        jv::set(all, "list", Value::Array(list));
        let mut red: Vec<Value> = jv::arr(all.get("red")).to_vec();
        for v in jv::arr(r.get("red")) {
            if red.len() < RED_CAP * 6 {
                red.push(v.clone());
            }
        }
        jv::set(all, "red", Value::Array(red));
        let mut hits: Vec<Value> = jv::arr(all.get("hits")).to_vec();
        for v in jv::arr(r.get("hits")) {
            if hits.len() < RED_CAP {
                hits.push(v.clone());
            }
        }
        jv::set(all, "hits", Value::Array(hits));
        if jv::truthy(r.get("capped")) {
            let c = js::max(if jv::truthy(all.get("capped")) { jv::n(all, "capped") } else { 0.0 }, jv::n(&r, "capped"));
            jv::set(all, "capped", jv::num(c));
        }
        let status = if !jv::arr(all.get("list")).is_empty() {
            "hit"
        } else if jv::truthy(all.get("capped")) || jv::s(all, "status") == "unchecked" {
            "unchecked"
        } else {
            "clear"
        };
        jv::set(all, "status", status.into());
        if let Some(sl) = segs.last() {
            last = Some((tool_id.unwrap_or(Value::Null), sl.get("b").cloned().unwrap_or(Value::Null)));
        }
    }
    for (_, first, result) in by_op {
        let reason = jv::s(&result, "reason").to_string();
        let words = if reason == "tilted" || reason.is_empty() { fixture_warnings(&result) } else { Vec::new() };
        jv::set(&mut paths[first], "fixture", result);
        if !words.is_empty() {
            let mut w: Vec<Value> = jv::arr(paths[first].get("warnings")).to_vec();
            w.extend(words.into_iter().map(Value::String));
            jv::set(&mut paths[first], "warnings", Value::Array(w));
        }
    }
}
