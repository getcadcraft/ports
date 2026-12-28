//! cam-holeops.js — the holes of a part as groups by diameter, and the drill tools and operations that take them (0.17.0):
//! [`hole_groups`] and [`hole_ops`] with `isDrill`, `takenBy` and `freshTool`. A new operation's id is `oN` here and `oN`
//! plus random letters in the JS; compare the rest.

use crate::cam::{default_params, new_op, op_type_label};
use crate::cam_cycle::HOLE_CYCLES;
use crate::cam_holes::{in_diameter_range, tap_drills, threads_for_drill};
use crate::cam_tools::{new_tool, profile};
use crate::js;
use crate::jv;
use serde_json::Value;

/// Lines listed; the rest are counted and left out.
pub const GROUP_MAX: usize = 60;
/// mm: a drill this near the hole's diameter is the drill for it.
pub const DRILL_TOL: f64 = 0.01;
/// mm: the diameter range written on an operation is d -/+ this.
pub const RANGE_HALF: f64 = 0.005;

fn fmt(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}

fn is_drill(x: &Value, d: f64) -> bool {
    jv::s(x, "kind") == "drill" && (jv::n(x, "d") - d).abs() <= DRILL_TOL + 1e-9
}

/// `takenBy(op, g, faceOf)`: a live Drill operation takes this group: its range holds d, its diameter is d, or its picked
/// faces are all this group's holes. `face_of(ref)` is the picked face's index (None = not given).
fn taken_by(op: &Value, g: &Value, face_of: Option<&dyn Fn(&Value) -> f64>) -> bool {
    let p = op.get("params").filter(|v| jv::truthy(Some(v)));
    let cycle = p.map_or("", |p| jv::s(p, "cycle"));
    if jv::s(op, "type") != "drill" || jv::truthy(op.get("suppressed")) || HOLE_CYCLES.contains(&cycle) {
        return false;
    }
    let num_or0 = |k: &str| p.map_or(0.0, |p| if jv::truthy(p.get(k)) { jv::n(p, k) } else { 0.0 });
    let (lo, hi) = (num_or0("diaMin"), num_or0("diaMax"));
    let faces = op.get("geo").map(|g| jv::arr(g.get("faces"))).unwrap_or(&[]);
    if !faces.is_empty() {
        let Some(face_of) = face_of else { return false };
        let picked: Vec<f64> = faces.iter().map(face_of).collect();
        let mine = jv::arr(g.get("faces"));
        return !mine.is_empty() && mine.iter().all(|i| picked.iter().any(|q| Some(*q) == jv::as_num(Some(i))));
    }
    if lo > 0.0 || hi > 0.0 {
        return !(hi > 0.0 && lo > hi) && in_diameter_range(jv::n(g, "d"), lo, hi);
    }
    num_or0("diameter") > 0.0 && (num_or0("diameter") - jv::n(g, "d")).abs() < 1e-3
}

/// The groups of `holeGroups` and how many sizes were left out (`.left`).
pub struct HoleGroups {
    pub groups: Vec<Value>,
    pub left: usize,
}

/// `holeGroups(holes, tools, library, ops, opts)`: `holes` `[{d, top, bottom, through, face}]` -> `[{d, n, depth, through
/// ('all'|'some'|'none'), threads, faces, reach, tool: {from, tool}, deep, done}]` by diameter, at most `GROUP_MAX` of them.
/// `stock_top` = `opts.stockTop` (None: no limit), `side_b` = `opts.side === 'b'`, `face_of` = `opts.faceOf`.
pub fn hole_groups(
    holes: &[Value],
    tools: &[Value],
    library: &[Value],
    ops: &[Value],
    stock_top: Option<f64>,
    side_b: bool,
    face_of: Option<&dyn Fn(&Value) -> f64>,
) -> HoleGroups {
    let mut sorted: Vec<&Value> = holes.iter().collect();
    sorted.sort_by(|a, b| {
        let d = jv::n(a, "d") - jv::n(b, "d");
        if d < 0.0 {
            std::cmp::Ordering::Less
        } else if d > 0.0 {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let mut by: Vec<(f64, Vec<&Value>)> = Vec::new();
    for h in sorted {
        let d = jv::n(h, "d");
        match by.last_mut() {
            Some(g) if d - g.0 < 1e-3 => g.1.push(h),
            _ => by.push((d, vec![h])),
        }
    }
    let table = tap_drills();
    let dp = default_params("drill");
    let top = stock_top.unwrap_or(f64::NEG_INFINITY);
    let mut out: Vec<Value> = Vec::new();
    for (bd, list) in by.iter().take(GROUP_MAX) {
        let depth = list.iter().fold(0.0, |m, h| {
            let v = jv::n(h, "top") - jv::n(h, "bottom");
            js::max(m, if v.is_nan() || v == 0.0 { 0.0 } else { v })
        });
        let thr = list.iter().filter(|h| jv::truthy(h.get("through"))).count();
        let through = if thr == list.len() {
            "all"
        } else if thr > 0 {
            "some"
        } else {
            "none"
        };
        let faces: Vec<Value> = list.iter().filter_map(|h| h.get("face").filter(|f| !f.is_null()).cloned()).collect();
        let reach = |tip: f64| -> f64 {
            list.iter().fold(f64::NEG_INFINITY, |m, h| {
                let bottom = if jv::truthy(h.get("through")) {
                    jv::n(h, "bottom") - jv::n(&dp, "breakthrough") - if jv::truthy(dp.get("fullDiameter")) { tip } else { 0.0 }
                } else {
                    jv::n(h, "bottom")
                };
                js::max(m, js::max(jv::n(h, "top"), top) + jv::n(&dp, "rPlane") - bottom)
            })
        };
        let mut g = jv::obj(vec![
            ("d", jv::num(*bd)),
            ("n", jv::unum(list.len())),
            ("depth", jv::num(depth)),
            ("through", through.into()),
            ("threads", jv::strs(&threads_for_drill(*bd, &table))),
            ("faces", Value::Array(faces)),
        ]);
        jv::set(&mut g, "reach", jv::num(reach(0.3 * bd)));
        let mine = tools.iter().find(|x| is_drill(x, *bd));
        let lib = if mine.is_some() { None } else { library.iter().find(|x| is_drill(x, *bd)) };
        let tool = if let Some(m) = mine {
            jv::obj(vec![("from", "study".into()), ("tool", m.clone())])
        } else if let Some(l) = lib {
            jv::obj(vec![("from", "library".into()), ("tool", l.clone())])
        } else {
            let flute = (js::max(3.0 * bd, reach(0.31 * bd) + 0.5)).ceil();
            let props = jv::obj(vec![("d", jv::num(js::fixed_num(*bd, 4))), ("fluteLen", jv::num(flute))]);
            jv::obj(vec![("from", "new".into()), ("tool", new_tool("drill", Some(&props)))])
        };
        let tip = profile(&tool["tool"]).tip().unwrap_or(0.0);
        let tip = if tip.is_nan() { 0.0 } else { tip };
        let r = reach(tip);
        jv::set(&mut g, "reach", jv::num(r));
        jv::set(&mut g, "deep", Value::Bool(r > jv::n(&tool["tool"], "fluteLen") + 1e-9));
        jv::set(&mut g, "tool", tool);
        let done = ops.iter().any(|o| (jv::s(o, "side") == "b") == side_b && taken_by(o, &g, face_of));
        jv::set(&mut g, "done", Value::Bool(done));
        out.push(g);
    }
    HoleGroups { groups: out, left: by.len().saturating_sub(GROUP_MAX) }
}

/// `freshTool(s, tool)`: a copy of the tool with an id and a number the study (with the tools added so far) has not used.
fn fresh_tool(tools: &[Value], tool: &Value) -> Value {
    let mut i = 1;
    while tools.iter().any(|x| jv::s(x, "id") == format!("hd{i}")) {
        i += 1;
    }
    let num = tools.iter().fold(0.0, |m, x| js::max(m, if jv::truthy(x.get("number")) { jv::n(x, "number") } else { 0.0 }));
    let mut t = tool.clone();
    jv::set(&mut t, "id", format!("hd{i}").into());
    jv::set(&mut t, "number", jv::num(js::min(999.0, 1.0 + num)));
    t
}

/// What `holeOps` answers: the new tools and the Drill operations, one per group.
pub struct HoleOps {
    pub tools: Vec<Value>,
    pub ops: Vec<Value>,
}

/// `holeOps(groups, picked, study)`: the tools and operations that take the ticked groups (`picked` = indices into
/// `groups`). The study is not changed.
pub fn hole_ops(groups: &[Value], picked: &[usize], study: &Value) -> Result<HoleOps, String> {
    let mut s_tools: Vec<Value> = jv::arr(study.get("tools")).to_vec();
    let mut tools: Vec<Value> = Vec::new();
    let mut ops: Vec<Value> = Vec::new();
    let mut names: Vec<String> = jv::arr(study.get("ops")).iter().map(|o| jv::as_str(o.get("name")).unwrap_or("").to_string()).collect();
    let mut by_drill: Vec<(String, Value)> = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        if !picked.contains(&i) {
            continue;
        }
        let from = jv::s(&g["tool"], "from");
        let tool = if from == "study" {
            g["tool"]["tool"].clone()
        } else {
            let key = format!("{}:{}", from, js::num_str(jv::n(&g["tool"]["tool"], "d")));
            match by_drill.iter().find(|(k, _)| *k == key) {
                Some((_, t)) => t.clone(),
                None => {
                    let t = fresh_tool(&s_tools, &g["tool"]["tool"]);
                    s_tools.push(t.clone());
                    tools.push(t.clone());
                    by_drill.push((key, t.clone()));
                    t
                }
            }
        };
        let d = jv::n(g, "d");
        let mut name = format!("{} {}", op_type_label("drill").unwrap_or_default(), fmt(d));
        if names.contains(&name) {
            let mut k = 2;
            while names.contains(&format!("{name} ({k})")) {
                k += 1;
            }
            name = format!("{name} ({k})");
        }
        names.push(name.clone());
        let mut params =
            jv::obj(vec![("diaMin", jv::num(js::fixed_num(d - RANGE_HALF, 4))), ("diaMax", jv::num(js::fixed_num(d + RANGE_HALF, 4)))]);
        if jv::n(g, "depth") > 3.0 * d {
            jv::set(&mut params, "cycle", "peck".into());
        }
        let props = jv::obj(vec![("name", name.into()), ("tool", tool.get("id").cloned().unwrap_or(Value::Null)), ("params", params)]);
        ops.push(new_op("drill", Some(&props))?);
    }
    Ok(HoleOps { tools, ops })
}
