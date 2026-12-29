//! slot-frame.js (0.17.0) — connectors, panels and the hardware count of a frame of slotted profile (0.14 MW.453; no words:
//! warnings are codes the page words). `member_tools` calls `slot_frame` once the members are cut.
//!
//! Joint types (`feature.conn = { all, over: { 'x,y,z': type }, show }`): 'none' | 'bracket' | 'endfastener' | 'hidden', square
//! butt joints only. Panels (`feature.panels = [{ members: [4 lines], t, depth, gap }]`): a sheet in the bay the four members
//! make, its edges `depth - gap` into the slots, `t` thick, centred on a slot of the rails.
//!
//! Also here: `node_key`, `slot_rows` (the hardware and panel rows of the cut list), `find_bays`, `drive_step` and `drive_rows`
//! (the pulley facts of pulley.js are passed in as functions: the module is in another slice).

use crate::js;
use crate::jv;
use crate::kernel::{Ctx, FR, Tool, xf};
use crate::slotted::{slot_centres, slot_hardware};
use crate::vec::{self as v, V3};
use crate::weld_member::Mem;
use crate::weldment::{MemberSection, Profile};
use cc_manifold::Manifold;
use serde_json::{Map, Value, json};

const SLOT_DEPTH: f64 = 0.3; // of the series: neck + chamber (slotted.js)

/// `nodeKey(P)`: a node's name: its point rounded to a thousandth.
pub fn node_key(p: V3) -> String {
    p.iter()
        .map(|&x| {
            let r = js::round(x * 1000.0) / 1000.0;
            js::num_str(if r == 0.0 || r.is_nan() { 0.0 } else { r })
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// What `slot_frame` reads (`c` of the JS minus the members and the arena).
pub struct SlotCtx<'a> {
    pub f: &'a Value,
    pub p: &'a MemberSection,
    pub prof: &'a Profile,
    pub nodes: &'a [crate::weld_member::Node],
}

/// `slotFrame(c)`'s answer.
pub struct SlotOut {
    pub tools: Vec<Tool>,
    pub joints: Value,
    pub hardware: Value,
    pub panels: Value,
    pub warnings: Value,
}

fn r1d(x: f64) -> f64 {
    js::round(x * 100.0) / 100.0
}
fn num(x: f64) -> Value {
    jv::num(x)
}
fn v3(p: V3) -> Value {
    jv::pt3(p)
}

/// Two unit vectors across a direction.
pub fn perp(d: V3) -> [V3; 2] {
    let a = if d[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let x = v::norm(v::cross(a, d));
    [x, v::cross(d, x)]
}

/// `slotFrame(c)`: also cuts the cross holes into the through members (`m.solid`, `m.cross`) and marks `m.tapped`.
pub fn slot_frame(c: &SlotCtx, mem: &mut [Mem], ctx: &mut Ctx) -> FR<SlotOut> {
    let mut out = SlotOut { tools: Vec::new(), joints: json!([]), hardware: json!([]), panels: json!([]), warnings: json!([]) };
    let MemberSection::Slot(p) = c.p else { return Ok(out) };
    let f = c.f;
    let prof = c.prof;
    let mut hw: Vec<(String, String, f64)> = Vec::new();
    let mut count = |kind: &str, size: &str, qty: f64| {
        if let Some(r) = hw.iter_mut().find(|r| r.0 == kind && r.1 == size) {
            r.2 += qty;
        } else {
            hw.push((kind.to_string(), size.to_string(), qty));
        }
    };
    let cn = f.get("conn").filter(|x| jv::truthy(Some(x))).cloned().unwrap_or_else(|| json!({"all": "none", "over": {}, "show": false}));
    let Some(h) = slot_hardware(p) else { return Ok(out) };
    let size = h.screw;
    let series = p.series;
    let proj = |m: &Mem, q: V3, pick: &dyn Fn(Vec<f64>) -> f64| -> f64 {
        pick(prof.loops[0].iter().map(|&[x, y]| v::dot(v::add(v::mul(m.u, x), v::mul(m.v, y)), q)).collect())
    };
    let max_p = |m: &Mem, q: V3| proj(m, q, &|xs| js::max_of(xs));
    let min_p = |m: &Mem, q: V3| proj(m, q, &|xs| js::min_of(xs));
    let mut joints: Vec<Value> = Vec::new();
    let mut warnings: Vec<Value> = Vec::new();
    let cn_all = cn.get("all").filter(|x| jv::truthy(Some(x))).and_then(Value::as_str).unwrap_or("none").to_string();

    for nd in c.nodes {
        for b in &nd.butts {
            let key = node_key(nd.p);
            let jk = format!("{key}/{}", mem[b.b].i);
            let over = cn.get("over");
            let ty = over
                .and_then(|o| o.get(jk.as_str()).filter(|x| !x.is_null()).or_else(|| o.get(key.as_str()).filter(|x| !x.is_null())))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| cn_all.clone());
            let square = v::dot(b.d_in, b.d_out).abs() < 1e-6;
            joints.push(json!({"key": jk, "a": mem[b.a].i, "b": mem[b.b].i, "type": ty, "square": square}));
            if ty == "none" {
                continue;
            }
            if !square {
                warnings.push(json!({"code": "conn_not_square", "key": jk}));
                continue;
            }
            if ty == "bracket" {
                count("bracket", &js::num_str(series), 1.0);
                count("screw", size, 4.0);
                count("slotnut", size, 4.0);
                if cn.get("show").is_some_and(|s| jv::truthy(Some(s))) {
                    // legs lie on A's face toward B and on B's face toward A, in the corner's inside
                    let n_g = v::norm(v::cross(b.d_in, b.d_out));
                    let tb = js::max(2.0, 0.1 * series);
                    let l = 1.5 * series;
                    let bw = 0.8 * series;
                    let basis = v::basis_matrix(b.d_in, b.d_out, n_g, nd.p);
                    let mut mk = |sx: f64, sy: f64, cx: f64, cy: f64, ctx: &mut Ctx, tools: &mut Vec<Tool>| {
                        let cube = ctx.t(Manifold::cube([sx, sy, bw], true));
                        let moved = cube.translate([cx, cy, 0.0]);
                        let m = ctx.t(xf(&moved, &basis));
                        tools.push(Tool { m, op: "add".into(), surfs: None });
                    };
                    let (ra, rb) = (b.reach_a, b.reach_b);
                    mk(l + tb, tb, (-rb - l + (-rb + tb)) / 2.0, ra + tb / 2.0, ctx, &mut out.tools);
                    mk(tb, l, -rb - tb / 2.0, ra + l / 2.0, ctx, &mut out.tools);
                }
            } else if ty == "endfastener" {
                count("screw", size, 1.0);
                count("tap", size, 1.0);
                // the cross hole through A along B's direction, through A's whole section at the node
                let len = 2.0 * prof.r + 2.0;
                let cyl = ctx.t(Manifold::cylinder(len, h.hole / 2.0, h.hole / 2.0, 24, true));
                let [p0, p1] = perp(b.d_out);
                let hole = ctx.t(xf(&cyl, &v::basis_matrix(p0, p1, b.d_out, nd.p)));
                let a_solid = mem[b.a].solid.clone();
                if let Some(s) = a_solid {
                    let ns = ctx.t(s.subtract(&hole));
                    mem[b.a].solid = Some(ns);
                }
                let at = v::dot(v::sub(nd.p, mem[b.a].a), mem[b.a].d);
                mem[b.a].cross.push(at);
                let mut tp = mem[b.b].tapped.unwrap_or([false, false]);
                tp[b.e_b] = true;
                mem[b.b].tapped = Some(tp);
            } else if ty == "hidden" {
                count("hidden", &js::num_str(series), 1.0);
                count("setscrew", size, 2.0);
            }
        }
    }
    if joints.is_empty() && (cn_all != "none" || cn.get("over").and_then(Value::as_object).is_some_and(|o| !o.is_empty())) {
        warnings.push(json!({"code": "conn_needs_butt"}));
    }

    // panels
    let mut panels: Vec<Value> = Vec::new();
    for (nn, q) in jv::arr(f.get("panels")).iter().enumerate() {
        let n1 = nn + 1;
        let ms: Vec<Option<usize>> = jv::arr(q.get("members"))
            .iter()
            .map(|r| mem.iter().position(|m| jv::is_str(r.get("sketch"), &m.seg_sketch) && jv::is_str(r.get("line"), &m.seg_line)))
            .collect();
        let mut bad = |why: &str, warnings: &mut Vec<Value>| warnings.push(json!({"code": "panel_bay", "n": n1, "why": why}));
        if ms.iter().any(Option::is_none) || ms.is_empty() {
            bad("gone", &mut warnings);
            continue;
        }
        let ms: Vec<usize> = ms.into_iter().flatten().collect();
        let e1 = mem[ms[0]].d;
        let rails: Vec<usize> = ms.iter().copied().filter(|&m| v::dot(mem[m].d, e1).abs() > 0.999).collect();
        let stiles: Vec<usize> = ms.iter().copied().filter(|&m| v::dot(mem[m].d, e1).abs() < 1e-6).collect();
        if rails.len() != 2 || stiles.len() != 2 {
            bad("shape", &mut warnings);
            continue;
        }
        let nrm = v::norm(v::cross(e1, mem[stiles[0]].d));
        let e2 = v::norm(v::cross(nrm, e1));
        let mut rl = rails.clone();
        rl.sort_by(|&x, &y| (v::dot(mem[x].a, e2) - v::dot(mem[y].a, e2)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut sl = stiles.clone();
        sl.sort_by(|&x, &y| (v::dot(mem[x].a, e1) - v::dot(mem[y].a, e1)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let (r1, r2, s1, s2) = (rl[0], rl[1], sl[0], sl[1]);
        let plane_n: Vec<f64> = ms.iter().map(|&m| v::dot(mem[m].a, nrm)).collect();
        let spread = js::max_of(plane_n.iter().copied()) - js::min_of(plane_n.iter().copied());
        if spread > 1e-3 * js::max(1.0, prof.r) {
            bad("plane", &mut warnings);
            continue;
        }
        let in2a = v::dot(mem[r1].a, e2) + max_p(&mem[r1], e2);
        let in2b = v::dot(mem[r2].a, e2) + min_p(&mem[r2], e2);
        let in1a = v::dot(mem[s1].a, e1) + max_p(&mem[s1], e1);
        let in1b = v::dot(mem[s2].a, e1) + min_p(&mem[s2], e1);
        if !(in2b > in2a + 1e-6) || !(in1b > in1a + 1e-6) {
            bad("size", &mut warnings);
            continue;
        }
        let depth = jv::as_num(q.get("depth")).unwrap_or(8.0);
        let gap = jv::as_num(q.get("gap")).unwrap_or(1.0);
        let dd = js::max(0.0, depth - gap);
        let qt = jv::as_num(q.get("t")).unwrap_or(f64::NAN);
        if qt > p.slot + 1e-9 {
            warnings.push(json!({"code": "panel_thick", "n": n1, "t": num(qt), "slot": num(p.slot)}));
        }
        if depth > SLOT_DEPTH * series {
            warnings.push(
                json!({"code": "panel_depth", "n": n1, "depth": num(depth), "max": num(js::round(SLOT_DEPTH * series * 10.0) / 10.0)}),
            );
        }
        // which slot of the rails' bay-facing side the sheet sits in: the one nearest the line's plane
        let cu = v::dot(e2, mem[r1].u);
        let cv = v::dot(e2, mem[r1].v);
        let side_u = cu.abs() > cv.abs();
        let key = if side_u {
            if cu > 0.0 { "+u" } else { "-u" }
        } else if cv > 0.0 {
            "+v"
        } else {
            "-v"
        };
        let cents = slot_centres(p).into_iter().find(|(k, _)| *k == key).map(|(_, c)| c).unwrap_or_default();
        let axis = if side_u { mem[r1].v } else { mem[r1].u };
        let shift = prof.a[if side_u { 1 } else { 0 }];
        let mut off = f64::INFINITY;
        for ct in &cents {
            let o = (ct - shift) * v::dot(axis, nrm);
            if o.abs() < off.abs() {
                off = o;
            }
        }
        let w = in1b - in1a + 2.0 * dd;
        let h2 = in2b - in2a + 2.0 * dd;
        let centre = v::add(v::add(v::mul(e1, (in1a + in1b) / 2.0), v::mul(e2, (in2a + in2b) / 2.0)), v::mul(nrm, plane_n[0] + off));
        let cube = ctx.t(Manifold::cube([w, h2, qt], true));
        let m = ctx.t(xf(&cube, &v::basis_matrix(e1, e2, nrm, centre)));
        out.tools.push(Tool { m, op: "add".into(), surfs: None });
        panels.push(json!({"w": num(r1d(w)), "h": num(r1d(h2)), "t": num(qt), "depth": num(depth), "gap": num(gap), "n": n1, "members": ms.iter().map(|&m| mem[m].i).collect::<Vec<_>>(), "centre": v3(centre)}));
    }
    out.joints = Value::Array(joints);
    out.warnings = Value::Array(warnings);
    out.panels = Value::Array(panels);
    out.hardware = Value::Array(hw.iter().map(|(k, s, q)| json!({"kind": k, "size": s, "qty": num(*q)})).collect());
    Ok(out)
}

/// The hardware and panel rows of the cut list. → `[{ kind: 'panel'|'hardware', … }]`
pub fn slot_rows(info: &Value) -> Vec<Value> {
    if !jv::truthy(Some(info)) {
        return Vec::new();
    }
    let mut rows: Vec<Map<String, Value>> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for q in jv::arr(info.get("panels")) {
        let k = ["w", "h", "t"].iter().map(|f| js::string_of(q.get(f))).collect::<Vec<_>>().join("|");
        if let Some(i) = keys.iter().position(|x| *x == k) {
            let r = &mut rows[i];
            let nq = r.get("qty").and_then(Value::as_f64).unwrap_or(0.0) + 1.0;
            r.insert("qty".into(), json!(nq));
            if let Some(Value::Array(it)) = r.get_mut("items") {
                it.push(q.get("n").cloned().unwrap_or(Value::Null));
            }
        } else {
            keys.push(k);
            let mut o = Map::new();
            o.insert("kind".into(), json!("panel"));
            for f in ["w", "h", "t"] {
                o.insert(f.into(), q.get(f).cloned().unwrap_or(Value::Null));
            }
            o.insert("qty".into(), json!(1));
            o.insert("items".into(), json!([q.get("n").cloned().unwrap_or(Value::Null)]));
            rows.push(o);
        }
    }
    let mut out: Vec<Value> = rows.into_iter().map(Value::Object).collect();
    for h in jv::arr(info.get("hardware")) {
        out.push(json!({"kind": "hardware", "what": h.get("kind"), "size": h.get("size"), "qty": h.get("qty"), "items": []}));
    }
    out
}

/// 0.16 MW.1174: a Printed hardware pulley or a Gear step whose plane is a face of the frame's members.
pub fn drive_step(f: &Value, member_feature_id: &str) -> bool {
    let ty = jv::s(f, "type");
    let pulley = ty == "hardware" && jv::s(f, "kind") == "pulley";
    (pulley || ty == "gear")
        && jv::s(f.get("plane").unwrap_or(&Value::Null), "kind") == "face"
        && jv::is_str(f.get("plane").and_then(|p| p.get("feature")), member_feature_id)
}

/// The belt-drive facts of a pulley (`driveFacts(f)`): the belt's teeth, length and whether it is toothed.
#[derive(Clone, Copy, Debug)]
pub struct DriveFacts {
    pub toothed: bool,
    pub n: f64,
    pub length: f64,
}

fn r3d(x: f64) -> f64 {
    js::round(x * 1000.0) / 1000.0
}
fn put(o: &mut Map<String, Value>, k: &str, x: Option<&Value>) {
    // `JSON.stringify` leaves an undefined field out
    if let Some(x) = x {
        o.insert(k.to_string(), x.clone());
    }
}
fn pulley_size(f: &Value) -> Value {
    let mut o = Map::new();
    if jv::is_str(f.get("groove"), "teeth") {
        put(&mut o, "teeth", f.get("beltTeeth"));
        put(&mut o, "pitch", f.get("beltPitch"));
    } else {
        put(&mut o, "od", f.get("od"));
    }
    if jv::is_str(f.get("centre"), "bearing") {
        put(&mut o, "seat", f.get("seatD"));
    } else {
        put(&mut o, "bore", f.get("bore"));
    }
    Value::Object(o)
}

/// 0.16 MW.1174: the drives of one frame for its cut list: pulleys, belts and gears made by steps on its members' faces.
/// `built(step)` says whether a step is built now; `face_names` (optional) limits the faces that count. `drive_facts` and
/// `mate_pulley` are pulley.js's `driveFacts` and `matePulley` (the module is not in this tree).
/// → `[{ kind: 'drive', what, size, qty, items: [step names] }]`, identical ones grouped.
pub fn drive_rows(
    part: &Value,
    member_feature_id: &str,
    built: &dyn Fn(&Value) -> bool,
    face_names: Option<&[String]>,
    drive_facts: &dyn Fn(&Value) -> Option<DriveFacts>,
    mate_pulley: &dyn Fn(&Value) -> Value,
) -> Vec<Value> {
    let mut keys: Vec<String> = Vec::new();
    let mut rows: Vec<(String, Value, f64, Vec<String>)> = Vec::new();
    let mut add = |what: &str, size: Value, name: &str| {
        let k = format!("{what}|{}", jv::stringify(&size));
        if let Some(i) = keys.iter().position(|x| *x == k) {
            rows[i].2 += 1.0;
            if !rows[i].3.iter().any(|x| x == name) {
                rows[i].3.push(name.to_string());
            }
        } else {
            keys.push(k);
            rows.push((what.to_string(), size, 1.0, vec![name.to_string()]));
        }
    };
    for f in jv::arr(part.get("features")) {
        if !drive_step(f, member_feature_id) || jv::truthy(f.get("suppressed")) {
            continue;
        }
        if let Some(names) = face_names {
            let ent = js::str_of(f.get("plane").and_then(|p| p.get("entity")));
            if !names.iter().any(|x| *x == ent) {
                continue;
            }
        }
        if !built(f) {
            continue;
        }
        let name = js::str_of(f.get("name"));
        if jv::s(f, "type") == "gear" {
            let kind = jv::s(f, "kind");
            let mut one = |teeth: Option<&Value>, add: &mut dyn FnMut(&str, Value, &str)| {
                let mut o = Map::new();
                if kind != "face" && kind != "ratchet" {
                    put(&mut o, "module", f.get("module"));
                }
                put(&mut o, "teeth", teeth);
                if kind == "worm" {
                    put(&mut o, "starts", f.get("starts"));
                }
                put(&mut o, "width", f.get("width"));
                add("gear", Value::Object(o), &name);
            };
            if kind == "worm" {
                let mut o = Map::new();
                put(&mut o, "module", f.get("module"));
                put(&mut o, "starts", f.get("starts"));
                put(&mut o, "width", f.get("width"));
                add("gear", Value::Object(o), &name);
            } else {
                one(f.get("teeth"), &mut add);
            }
            if jv::truthy(f.get("pair"))
                && jv::as_num(f.get("mate")).is_some_and(|m| m > 0.0)
                && ["spur", "helical", "bevel", "worm", "wheel"].contains(&kind)
            {
                one(f.get("mate"), &mut add);
            }
            continue;
        }
        add("pulley", pulley_size(f), &name);
        let d = if jv::is_str(f.get("groove"), "teeth") { drive_facts(f) } else { None };
        let Some(d) = d else { continue };
        add("pulley", pulley_size(&mate_pulley(f)), &name);
        let mut o = Map::new();
        if d.toothed {
            o.insert("teeth".into(), num(d.n));
            put(&mut o, "pitch", f.get("beltPitch"));
        }
        o.insert("length".into(), num(r3d(d.length)));
        o.insert(
            "width".into(),
            num(r3d(jv::as_num(f.get("width")).unwrap_or(f64::NAN) - 2.0 * jv::as_num(f.get("toothFit")).unwrap_or(f64::NAN))),
        );
        add("belt", Value::Object(o), &name);
    }
    let order = |w: &str| match w {
        "pulley" => 0,
        "belt" => 1,
        _ => 2,
    };
    let mut rows = rows;
    rows.sort_by_key(|r| order(&r.0));
    rows.into_iter()
        .map(|(what, size, qty, items)| json!({"kind": "drive", "what": what, "size": size, "qty": num(qty), "items": items}))
        .collect()
}

/// The rectangular bays the lines make: four members, two parallel pairs, joined end to end in one plane.
/// `members`: `info.members` (`{ i, a, b }`), `segs`: the feature's lines. → `[{ segs: [4 lines], w, h, ids, d2 }]`
pub fn find_bays(members: &[Value], segs: &[Value], limit: usize) -> Vec<Value> {
    if members.len() < 4 || members.len() > limit {
        return Vec::new();
    }
    struct M {
        i: f64,
        a: V3,
        b: V3,
        d: V3,
        l: f64,
    }
    let p3 = |x: Option<&Value>| -> V3 {
        let a = jv::arr(x);
        let g = |k: usize| jv::as_num(a.get(k)).unwrap_or(f64::NAN);
        [g(0), g(1), g(2)]
    };
    let ms: Vec<M> = members
        .iter()
        .map(|m| {
            let (a, b) = (p3(m.get("a")), p3(m.get("b")));
            M { i: jv::as_num(m.get("i")).unwrap_or(f64::NAN), a, b, d: v::norm(v::sub(b, a)), l: v::len(v::sub(b, a)) }
        })
        .collect();
    let tol = 1e-3;
    let same = |p: V3, q: V3| v::len(v::sub(p, q)) <= tol;
    let joins = |x: &M, y: &M| [x.a, x.b].iter().any(|&p| [y.a, y.b].iter().any(|&q| same(p, q)));
    let mut out: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for i in 0..ms.len() {
        for j in (i + 1)..ms.len() {
            let (r1, r2) = (&ms[i], &ms[j]);
            if v::dot(r1.d, r2.d).abs() < 0.999 || joins(r1, r2) {
                continue;
            }
            let link: Vec<&M> = ms
                .iter()
                .enumerate()
                .filter(|(k, s)| *k != i && *k != j && v::dot(s.d, r1.d).abs() < 1e-6 && joins(s, r1) && joins(s, r2))
                .map(|(_, s)| s)
                .collect();
            if link.len() != 2 {
                continue;
            }
            let (s1, s2) = (link[0], link[1]);
            let mut ids = [r1.i, r2.i, s1.i, s2.i];
            ids.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            let key = ids.iter().map(|x| js::num_str(*x)).collect::<Vec<_>>().join(",");
            if seen.contains(&key) {
                continue;
            }
            // same plane: all four lines' endpoints within a plane
            let nn = v::norm(v::cross(r1.d, s1.d));
            let pts = [r1.a, r1.b, r2.a, r2.b, s1.a, s1.b, s2.a, s2.b];
            if pts.iter().any(|&p| v::dot(v::sub(p, r1.a), nn).abs() > tol) {
                continue;
            }
            seen.push(key);
            let e2 = v::cross(nn, r1.d);
            let at = |m: &M| segs.get(m.i as usize).cloned().unwrap_or(Value::Null);
            out.push(json!({
                "segs": [at(r1), at(s1), at(r2), at(s2)],
                "w": num(if s1.l > 0.0 { r1.l } else { 0.0 }),
                "h": num(s1.l),
                "ids": [num(r1.i), num(s1.i), num(r2.i), num(s2.i)],
                "d2": num(v::dot(v::sub(r2.a, r1.a), e2).abs()),
            }));
        }
    }
    out
}
