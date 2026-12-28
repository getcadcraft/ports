//! cam-copy.js — copy and paste Manufacture operations (or a whole setup), also into another part, and take the settings of
//! one operation for another (0.17.0). A "packet" is plain JSON `{kind: "cadcraft-cam-ops", version, from, box, ops, tools,
//! posts?, setup?}`; whatever is pasted is read back through `read_study`, so a damaged or foreign packet is refused.

use crate::cam::{STUDY_VERSION, Spec, new_op, new_setup, op_params, read_study};
use crate::cam_tools::{merge_tools, same_tool};
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::HashSet;

pub const PACKET_KIND: &str = "cadcraft-cam-ops";
pub const PACKET_VERSION: f64 = 1.0;
pub const PACKET_BYTES: usize = 2 * 1024 * 1024;
/// `NEEDS_GEO`: the operation types that cut what is picked on the part (the others take the whole model).
pub const NEEDS_GEO: [&str; 9] = ["pocket", "adaptive", "contour", "drill", "chamfer", "probe", "blend", "bore", "threadmill"];

fn refuse<T>(key: &str) -> Result<T, String> {
    Err(t(key, &[]))
}

/// `hasGeo(o)`: faces, edges or sketch loops are picked.
pub fn has_geo(o: &Value) -> bool {
    let Some(g) = o.get("geo").filter(|g| jv::truthy(Some(g))) else { return false };
    let n = |v: Option<&Value>| v.and_then(Value::as_array).map_or(0, Vec::len);
    n(g.get("faces")) > 0 || n(g.get("edges")) > 0 || n(g.get("sketch").and_then(|s| s.get("loops"))) > 0
}

/// `needsGeometry(o)`: an operation of a kind that cuts what is picked, with nothing picked and no main operation.
pub fn needs_geometry(o: &Value) -> bool {
    let ty = jv::s(o, "type");
    NEEDS_GEO.contains(&ty) && !jv::truthy(o.get("restOf")) && !has_geo(o)
}

fn id_in(want: &[Value], v: Option<&Value>) -> bool {
    want.iter().any(|w| jv::strict_eq(Some(w), v))
}

/// `packetOps(study, ids)`: the operations with these ids, in list order; a detail operation taken without its main one
/// stands alone.
pub fn packet_ops(study: &Value, ids: &[Value]) -> Vec<Value> {
    let ops = jv::arr(study.get("ops"));
    ops.iter()
        .filter(|o| id_in(ids, o.get("id")))
        .map(|o| {
            let mut out = o.clone();
            if jv::truthy(out.get("restOf")) && !id_in(ids, out.get("restOf")) {
                let main = ops.iter().find(|m| jv::strict_eq(m.get("id"), out.get("restOf")));
                if let Some(m) = main {
                    let mut geo = m.get("geo").cloned().unwrap_or(Value::Null);
                    if geo.get("sketch").is_some_and(|s| jv::truthy(Some(s))) {
                        if let Some(sk) = geo.get_mut("sketch") {
                            jv::set(sk, "use", jv::obj(vec![]));
                        }
                    }
                    jv::set(&mut out, "geo", geo);
                }
                jv::del(&mut out, "restOf");
            }
            out
        })
        .collect()
}

/// `usedTools(study, ops, extra)`: the study's tools that the operations (or `extra`) use.
pub fn used_tools(study: &Value, ops: &[Value], extra: &[Value]) -> Vec<Value> {
    let used: Vec<&Value> = ops.iter().filter_map(|o| o.get("tool")).chain(extra.iter()).filter(|v| jv::truthy(Some(v))).collect();
    jv::arr(study.get("tools")).iter().filter(|x| used.iter().any(|u| jv::strict_eq(Some(u), x.get("id")))).cloned().collect()
}

fn head(from: &str, bx: Option<&Value>) -> Vec<(&'static str, Value)> {
    vec![
        ("kind", PACKET_KIND.into()),
        ("version", jv::num(PACKET_VERSION)),
        ("from", js::slice16(from, 80).into()),
        ("box", bx.filter(|b| b.is_array()).cloned().unwrap_or(Value::Null)),
    ]
}

/// `copyOps(study, ids, from, box)`: the operations with these ids (in list order) and the tools they use.
pub fn copy_ops(study: &Value, ids: &[Value], from: &str, bx: Option<&Value>) -> Value {
    let ops = packet_ops(study, ids);
    let tools = used_tools(study, &ops, &[]);
    let mut h = head(from, bx);
    h.push(("ops", Value::Array(ops)));
    h.push(("tools", Value::Array(tools)));
    pairs(h)
}

fn pairs(h: Vec<(&'static str, Value)>) -> Value {
    jv::obj(h)
}

/// `copySetup(study, from, box)`: every operation with the setup (machine, post choice, stock, origin, two sides, more places).
pub fn copy_setup(study: &Value, from: &str, bx: Option<&Value>) -> Value {
    let all: Vec<Value> = jv::arr(study.get("ops")).iter().filter_map(|o| o.get("id").cloned()).collect();
    let ops = packet_ops(study, &all);
    let setup = study.get("setup").cloned().unwrap_or(Value::Null);
    let post = setup.get("machine").and_then(|m| m.get("post")).cloned().unwrap_or(Value::Null);
    let pin = setup.get("sides").and_then(|s| s.get("pinTool")).cloned().unwrap_or(Value::Null);
    let tools = used_tools(study, &ops, &[pin]);
    let posts: Vec<Value> = jv::arr(study.get("posts"))
        .iter()
        .filter(|p| format!("custom:{}", js::str_of(p.get("id"))) == js::string_of(Some(&post)))
        .cloned()
        .collect();
    let mut h = head(from, bx);
    h.push(("ops", Value::Array(ops)));
    h.push(("tools", Value::Array(tools)));
    h.push(("setup", setup));
    h.push(("posts", Value::Array(posts)));
    pairs(h)
}

/// `readPacket(src)`: text or object to a checked packet; Err is the message to show.
pub fn read_packet(src: &Value) -> Result<Value, String> {
    let parsed;
    let j: &Value = match src {
        Value::String(s) => {
            if js::len16(s) > PACKET_BYTES || s.len() > PACKET_BYTES {
                return refuse("mfg.copy.err.big");
            }
            match jv::parse(s) {
                Some(v) => {
                    parsed = v;
                    &parsed
                }
                None => return refuse("mfg.copy.err.not_packet"),
            }
        }
        other => other,
    };
    if !(j.is_object() || j.is_array()) || !jv::is_str(j.get("kind"), PACKET_KIND) {
        return refuse("mfg.copy.err.not_packet");
    }
    if jv::as_num(j.get("version")) != Some(PACKET_VERSION) || !j.get("version").is_some_and(Value::is_number) {
        return refuse("mfg.copy.err.version");
    }
    let full = j.get("setup").is_some();
    if full && !j.get("setup").is_some_and(|s| jv::truthy(Some(s)) && (s.is_object() || s.is_array())) {
        return refuse("mfg.copy.err.not_packet");
    }
    let mut sj = jv::obj(vec![("version", jv::num(STUDY_VERSION)), ("setup", if full { j["setup"].clone() } else { new_setup() })]);
    if let Some(v) = j.get("tools") {
        jv::set(&mut sj, "tools", v.clone());
    }
    if let Some(v) = j.get("ops") {
        jv::set(&mut sj, "ops", v.clone());
    }
    if full {
        if let Some(v) = j.get("posts") {
            jv::set(&mut sj, "posts", v.clone());
        }
    } else {
        jv::set(&mut sj, "posts", Value::Array(vec![]));
    }
    let st = read_study(Some(&sj))?;
    let bx = match j.get("box").and_then(Value::as_array) {
        Some(b) if b.len() == 6 && b.iter().all(|v| v.is_number()) => j["box"].clone(),
        _ => Value::Null,
    };
    let from = js::slice16(&js::strip_ctrl(&if jv::truthy(j.get("from")) { js::str_of(j.get("from")) } else { String::new() }), 80);
    let mut out = jv::obj(vec![
        ("kind", PACKET_KIND.into()),
        ("version", jv::num(PACKET_VERSION)),
        ("from", from.into()),
        ("box", bx),
        ("ops", st.get("ops").cloned().unwrap_or(Value::Null)),
        ("tools", st.get("tools").cloned().unwrap_or(Value::Null)),
    ]);
    if full {
        jv::set(&mut out, "setup", st.get("setup").cloned().unwrap_or(Value::Null));
        jv::set(&mut out, "posts", st.get("posts").cloned().unwrap_or(Value::Null));
    }
    Ok(out)
}

/// `packetText(packet)`: the packet as text; refused when it is over 2 MiB.
pub fn packet_text(packet: &Value) -> Result<String, String> {
    let s = jv::stringify(packet);
    if s.len() > PACKET_BYTES {
        return refuse("mfg.copy.err.big");
    }
    Ok(s)
}

/// `freeName(names, name)`: "Pocket 1" stays when it is free; otherwise "Pocket 1 (2)", "(3)" and on.
pub fn free_name(names: &HashSet<String>, name: &str) -> String {
    if !names.contains(name) {
        return name.to_string();
    }
    // name.replace(/ \(\d{1,4}\)$/, '') || name
    let mut base = name.to_string();
    if let Some(inner) = name.strip_suffix(')') {
        if let Some(at) = inner.rfind(" (") {
            let d = &inner[at + 2..];
            if (1..=4).contains(&d.len()) && d.chars().all(|c| c.is_ascii_digit()) {
                base = inner[..at].to_string();
            }
        }
    }
    if base.is_empty() {
        base = name.to_string();
    }
    let mut n = 2;
    loop {
        let s = format!("{} ({n})", js::slice16(&base, 72));
        if !names.contains(&s) {
            return s;
        }
        n += 1;
    }
}

fn fresh_id(ty: &str, taken: &mut HashSet<String>) -> Result<String, String> {
    loop {
        let id = js::str_of(new_op(ty, None)?.get("id"));
        if taken.insert(id.clone()) {
            return Ok(id);
        }
    }
}

/// What [`paste_ops`] did.
#[derive(Clone, Debug)]
pub struct Pasted {
    pub ids: Vec<String>,
    pub names: Vec<String>,
    /// Ids of the operations that need geometry picked.
    pub needs: Vec<String>,
    /// Names of the tools added.
    pub added: Vec<String>,
    /// True when the setup was taken.
    pub setup: bool,
}

/// `pasteOps(study, packet, afterId, {samePart, withSetup})`: put a packet's operations into `study` (changed in place, only
/// after everything has been checked); they go behind `after_id` (and its detail operations), else at the end. A part that
/// is not the same drops picked geometry.
pub fn paste_ops(study: &mut Value, packet: &Value, after_id: Option<&Value>, same_part: bool, with_setup: bool) -> Result<Pasted, String> {
    let p = read_packet(packet)?;
    let mut tools: Vec<Value> = jv::arr(study.get("tools")).to_vec();
    let mut tool_map: Vec<(Value, Option<Value>)> = Vec::new();
    let mut added: Vec<String> = Vec::new();
    for tl in jv::arr(p.get("tools")) {
        if let Some(same) = tools.iter().find(|x| same_tool(x, tl)) {
            tool_map.push((tl.get("id").cloned().unwrap_or(Value::Null), same.get("id").cloned()));
            continue;
        }
        let m = merge_tools(&tools, std::slice::from_ref(tl))?;
        tools = jv::arr(m.get("tools")).to_vec();
        let a = jv::arr(m.get("added")).first().cloned().unwrap_or(Value::Null);
        added.push(js::str_of(a.get("name")));
        tool_map.push((tl.get("id").cloned().unwrap_or(Value::Null), a.get("id").cloned()));
    }
    let map_tool = |id: &Value| tool_map.iter().find(|(k, _)| jv::strict_eq(Some(k), Some(id))).and_then(|(_, v)| v.clone());
    if tools.len() > 200 {
        return refuse("mfg.copy.err.tools");
    }
    let study_ops: Vec<Value> = jv::arr(study.get("ops")).to_vec();
    let pops: Vec<Value> = jv::arr(p.get("ops")).to_vec();
    if study_ops.len() + pops.len() > 500 {
        return refuse("mfg.copy.err.ops");
    }
    let mut setup = study.get("setup").cloned().unwrap_or(Value::Null);
    let mut posts: Vec<Value> = jv::arr(study.get("posts")).to_vec();
    let take_setup = with_setup && jv::truthy(p.get("setup"));
    if take_setup {
        setup = p["setup"].clone();
        if jv::truthy(setup.get("sides")) {
            if !same_part {
                if let Some(s) = setup.get_mut("sides") {
                    jv::del(s, "pins");
                }
            }
            if let Some(pt) = setup.get("sides").and_then(|s| s.get("pinTool")).filter(|v| jv::truthy(Some(v))).cloned() {
                let to = map_tool(&pt).filter(|v| jv::truthy(Some(v)));
                if let Some(s) = setup.get_mut("sides") {
                    match to {
                        Some(to) => jv::set(s, "pinTool", to),
                        None => jv::del(s, "pinTool"),
                    }
                }
            }
        }
        let post = js::str_of(setup.get("machine").and_then(|m| m.get("post")));
        if post.starts_with("custom:") {
            let pposts = jv::arr(p.get("posts"));
            let Some(mine) = pposts.iter().find(|q| format!("custom:{}", js::str_of(q.get("id"))) == post) else {
                return Err("Cannot read properties of undefined (reading 'id')".to_string());
            };
            let mine_id = js::str_of(mine.get("id"));
            let mut id = mine_id.clone();
            let mut n = 1;
            while posts.iter().any(|q| js::str_of(q.get("id")) == id && !jv::strict_eq(q.get("text"), mine.get("text"))) {
                n += 1;
                id = format!("{}-{n}", js::slice16(&mine_id, 36));
            }
            if !posts.iter().any(|q| js::str_of(q.get("id")) == id) {
                posts.push(jv::obj(vec![("id", id.clone().into()), ("text", mine.get("text").cloned().unwrap_or(Value::Null))]));
            }
            if posts.len() > 20 {
                return refuse("mfg.copy.err.posts");
            }
            if let Some(m) = setup.get_mut("machine") {
                jv::set(m, "post", format!("custom:{id}").into());
            }
        }
    }
    let mut taken: HashSet<String> = study_ops.iter().chain(pops.iter()).map(|o| js::str_of(o.get("id"))).collect();
    let mut id_map: Vec<(Value, String)> = Vec::new();
    for o in &pops {
        id_map.push((o.get("id").cloned().unwrap_or(Value::Null), fresh_id(jv::s(o, "type"), &mut taken)?));
    }
    let mut names: HashSet<String> = study_ops.iter().map(|o| js::str_of(o.get("name"))).collect();
    let mut made: Vec<Value> = Vec::new();
    for (k, o) in pops.iter().enumerate() {
        let mut out = o.clone();
        jv::set(&mut out, "id", id_map[k].1.clone().into());
        let nm = free_name(&names, &js::str_of(o.get("name")));
        names.insert(nm.clone());
        jv::set(&mut out, "name", nm.into());
        if jv::truthy(out.get("tool")) {
            let to = map_tool(&out["tool"]).filter(|v| jv::truthy(Some(v)));
            jv::set(&mut out, "tool", to.unwrap_or(Value::Null));
        }
        if jv::truthy(out.get("restOf")) {
            match id_map.iter().find(|(a, _)| jv::strict_eq(Some(a), out.get("restOf"))) {
                Some((_, b)) => jv::set(&mut out, "restOf", b.clone().into()),
                None => jv::del(&mut out, "restOf"),
            }
        }
        if !same_part {
            jv::set(&mut out, "geo", jv::obj(vec![("faces", Value::Array(vec![])), ("edges", Value::Array(vec![]))]));
            if let Some(pp) = out.get_mut("params") {
                jv::del(pp, "tabAt");
                jv::del(pp, "startAt");
            }
        }
        if !jv::truthy(setup.get("sides")) {
            jv::del(&mut out, "side");
        }
        made.push(out);
    }
    let mut at = match after_id {
        Some(a) => study_ops.iter().position(|o| jv::strict_eq(o.get("id"), Some(a))),
        None => None,
    };
    let at = match at.take() {
        None => study_ops.len(),
        Some(mut k) => {
            k += 1;
            while k < study_ops.len() && jv::strict_eq(study_ops[k].get("restOf"), after_id) {
                k += 1;
            }
            k
        }
    };
    let result = Pasted {
        ids: made.iter().map(|o| js::str_of(o.get("id"))).collect(),
        names: made.iter().map(|o| js::str_of(o.get("name"))).collect(),
        needs: made.iter().filter(|o| needs_geometry(o)).map(|o| js::str_of(o.get("id"))).collect(),
        added,
        setup: take_setup,
    };
    let mut new_ops = study_ops;
    new_ops.splice(at..at, made);
    jv::set(study, "tools", Value::Array(tools));
    jv::set(study, "setup", setup);
    jv::set(study, "posts", Value::Array(posts));
    jv::set(study, "ops", Value::Array(new_ops));
    Ok(result)
}

// keys that say what is cut or where it lies on this part: they stay with the operation that has them
const STAYS: [&str; 17] = [
    "side",
    "holes",
    "openSide",
    "reverse",
    "diameter",
    "z",
    "zFrom",
    "zTo",
    "zStart",
    "stopZ",
    "xFrom",
    "xTo",
    "axisY",
    "axisZ",
    "angleFrom",
    "angleTo",
    "length",
];
// settings written only when used (cam.js readParams); they follow their kind
fn extras(ty: &str) -> &'static [&'static str] {
    match ty {
        "rough3d" => &["clearing", "evenWidth", "deepStep", "fineStep"],
        "contour" => &["finish", "finishFeed", "leadIn", "leadOut", "leadInLen", "leadOutLen", "tabShape"],
        "pocket" => &["tabShape"],
        "adaptive" => &["entry"],
        "face" => &["oneWay"],
        "bore" => &["diaMin", "diaMax"],
        "drill" => &["dwell", "peckReduce", "diaMin", "diaMax", "peckMin", "order", "chamferDia", "pitch", "tapDepth", "boreOut"],
        _ => &[],
    }
}
const HOLE_PICK: [&str; 2] = ["diaMin", "diaMax"];

fn lathe(ty: &str) -> bool {
    ty.starts_with("turn")
}

fn fits(spec: &Spec, v: Option<&Value>) -> bool {
    let finite = |v: Option<&Value>| v.and_then(Value::as_f64).is_some_and(f64::is_finite);
    match spec {
        Spec::Flag(_) => v.is_some_and(Value::is_boolean),
        Spec::One => v.is_some_and(Value::is_null) || finite(v),
        Spec::Choice(list) => {
            if list.len() == 1 {
                v.is_some_and(Value::is_null) || finite(v)
            } else {
                v.and_then(Value::as_str).is_some_and(|s| list.contains(&s))
            }
        }
        Spec::Num(lo, hi, _) => v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x >= *lo && x <= *hi),
    }
}

/// `copySettings(fromOp, toOp, {suits, tools})`: take another operation's tool and every setting both kinds have, when the
/// value is one this kind accepts. Geometry, name, side and kind-only settings stay. `suits(tool)` says whether this kind can
/// cut with that tool. Gives the keys taken (`tool` among them).
pub fn copy_settings(from_op: &Value, to_op: &mut Value, suits: &dyn Fn(&Value) -> bool, tools: &[Value]) -> Vec<String> {
    let mut took: Vec<String> = Vec::new();
    let (ft, tt) = (jv::s(from_op, "type").to_string(), jv::s(to_op, "type").to_string());
    if ft == "manual" || tt == "manual" {
        return took;
    }
    let tool = tools.iter().find(|x| jv::strict_eq(x.get("id"), from_op.get("tool")));
    if jv::truthy(from_op.get("tool")) && tool.is_none_or(|tl| suits(tl)) {
        jv::set(to_op, "tool", from_op["tool"].clone());
        took.push("tool".into());
    }
    if lathe(&ft) != lathe(&tt) {
        return took;
    }
    let (Some(a), Some(b)) = (op_params(&ft), op_params(&tt)) else { return took };
    let fp = from_op.get("params");
    for (k, spec) in b {
        if *k == "pitch" && (ft == "threadmill" || tt == "threadmill") {
            continue;
        }
        if !a.iter().any(|(ak, _)| ak == k) || STAYS.contains(k) || !fits(spec, fp.and_then(|p| p.get(*k))) {
            continue;
        }
        if let Some(v) = fp.and_then(|p| p.get(*k)) {
            if let Some(tp) = to_op.get_mut("params") {
                jv::set(tp, k, v.clone());
            }
        }
        took.push((*k).to_string());
    }
    if ft == tt {
        for k in extras(&tt) {
            if HOLE_PICK.contains(k) {
                continue;
            }
            match fp.and_then(|p| p.get(*k)) {
                Some(v) => {
                    if let Some(tp) = to_op.get_mut("params") {
                        jv::set(tp, k, v.clone());
                    }
                    took.push((*k).to_string());
                }
                None => {
                    if let Some(tp) = to_op.get_mut("params") {
                        jv::del(tp, k);
                    }
                }
            }
        }
    }
    took
}
