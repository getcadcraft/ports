//! cam-paths.js against the JS: `tests/cam_paths_oracle.mjs` ran the 0.16.0 module under node (a copy with its private
//! functions exported) and saved what it answered (`tests/data/cam_paths_oracle.json`); every case is replayed here and
//! compared, numbers at 1e-9 (relative), key order for the segments. A JS throw is an `Err` here.

use cc_part::cam_offset as o;
use cc_part::cam_paths as cp;
use cc_part::jv;
use serde_json::Value;
use std::collections::HashMap;

const DATA: &str = include_str!("data/cam_paths_oracle.json");

fn close(a: &Value, b: &Value, ordered: bool, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, ordered, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let kx: Vec<&String> = x.keys().collect();
            let ky: Vec<&String> = y.keys().collect();
            let mut sx = kx.clone();
            let mut sy = ky.clone();
            sx.sort();
            sy.sort();
            if sx != sy {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            if ordered && kx != ky {
                bad.push(format!("{path}: key order {kx:?} != {ky:?}"));
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, ordered, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// The oracle's spelling back to values: "$NaN" … to numbers, "$undef" dropped (JSON drops it too).
fn dec(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "$Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "$-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec(x))).collect())
        }
        _ => v.clone(),
    }
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn pt(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [a.first().and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN), a.get(1).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN)]
}
fn loop_of(loops: &Value, name: &str) -> Vec<Value> {
    jv::arr(loops.get(name)).to_vec()
}
fn moves_pos(p: &cp::Path) -> Value {
    jv::obj(vec![("moves", Value::Array(p.moves.clone())), ("pos", p.pos.map_or(Value::Null, jv::pt3))])
}
fn with_entries(mut v: Value, entries: f64) -> Value {
    if entries > 0.0 {
        jv::set(&mut v, "entries", jv::num(entries));
    }
    v
}
fn pair(r: Option<(Value, Value)>) -> Value {
    match r {
        Some((a, b)) => jv::obj(vec![("inn", a), ("out", b)]),
        None => Value::Null,
    }
}
fn air_of(a: &Value) -> impl Fn([f64; 2]) -> bool {
    let axis = n(a, "axis") as usize;
    let thr = n(a, "thr");
    move |q: [f64; 2]| q.get(axis).is_some_and(|v| *v < thr)
}
fn height_kind(k: &str) -> Box<dyn Fn(f64, f64) -> f64> {
    match k {
        "none" => Box::new(|_, _| f64::NEG_INFINITY),
        "flat" => Box::new(|_, _| 0.0),
        "wall" => Box::new(|x, _| if x > 12.0 { 6.0 } else { f64::NEG_INFINITY }),
        "post" => Box::new(|x, y| if ((x - 5.0).powi(2) + (y + 3.0).powi(2)).sqrt() < 2.0 { 4.0 } else { f64::NEG_INFINITY }),
        _ => Box::new(|_, y| if y < -1.0 { 9.0 } else { f64::NEG_INFINITY }),
    }
}
/// `O.inside` for loops of lines only (the winding test of cam-offset.js).
fn inside_lines(l: &[Value], q: [f64; 2]) -> bool {
    let mut w = 0;
    for p in l {
        let (a, b) = (pt(p.get("s")), pt(p.get("e")));
        let cross = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
        if a[1] <= q[1] && b[1] > q[1] {
            if cross > 0.0 {
                w += 1;
            }
        } else if b[1] <= q[1] && a[1] > q[1] && cross < 0.0 {
            w -= 1;
        }
    }
    w != 0
}
fn lead_view(v: Vec<Option<Value>>) -> Value {
    Value::Array(v.into_iter().map(|x| x.unwrap_or(Value::Null)).collect())
}
fn dedupe(w: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in w {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}
fn spec_of(v: &Value) -> Option<cp::TabSpec> {
    if v.is_null() {
        return None;
    }
    Some(cp::TabSpec { pts: jv::arr(v.get("pts")).iter().map(|q| pt(Some(q))).collect(), w: n(v, "w") })
}

fn answer(c: &Value, loops: &Value, tree: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let ln = |k: &str| loop_of(loops, i.get(k).and_then(Value::as_str).unwrap_or(""));
    let spd = jv::obj(vec![("plunge", jv::num(120.0)), ("ramp", jv::num(150.0)), ("feed", jv::num(400.0))]);
    let e = |x: cp::PathError| format!("{x:?}");
    Ok(match f {
        "levels" => jv::nums(&cp::levels(n(&i, "top"), n(&i, "bottom"), n(&i, "step")).map_err(e)?),
        "heights" => {
            let mut p = jv::obj(vec![
                ("top", Value::Null),
                ("bottom", Value::Null),
                ("bottomOff", jv::num(0.0)),
                ("clearance", jv::num(5.0)),
                ("retract", jv::num(2.0)),
                ("feedHeight", jv::num(1.0)),
            ]);
            if let Some(m) = c.get("input").and_then(|x| x.get("patch")).and_then(Value::as_object) {
                for (k, v) in m {
                    if v.as_str() == Some("$undef") {
                        jv::del(&mut p, k);
                    } else {
                        jv::set(&mut p, k, v.clone());
                    }
                }
            }
            let opt = |k: &str| i.get(k).and_then(|v| jv::as_num(Some(v)));
            let h = cp::heights(&p, n(&i, "st"), opt("gt"), opt("gb"));
            jv::obj(vec![
                ("clearance", jv::num(h.clearance)),
                ("retract", jv::num(h.retract)),
                ("feed", jv::num(h.feed)),
                ("top", jv::num(h.top)),
                ("bottom", jv::num(h.bottom)),
            ])
        }
        "path" => {
            let mut p = cp::Path::new();
            for op in i.as_array().map(Vec::as_slice).unwrap_or(&[]) {
                let a = jv::arr(Some(op));
                let name = a.first().and_then(Value::as_str).unwrap_or("");
                let x = |k: usize| a.get(k).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
                let l = |k: usize| loop_of(loops, a.get(k).and_then(Value::as_str).unwrap_or(""));
                match name {
                    "rapid" => p.rapid(x(1), x(2), x(3)),
                    "rapidZ" => p.rapid_z(x(1)),
                    "feed" => p.feed(x(1), x(2), x(3), x(4)),
                    "feedZ" => p.feed_z(x(1), x(2)).map_err(e)?,
                    "loop" => p.loop_(&l(1), x(2), x(3)),
                    "prim" => p.prim(l(1).first().unwrap_or(&Value::Null), x(2), x(3), x(4)),
                    "ramp" => p.ramp(&l(1), x(2), x(3), x(4)),
                    _ => return Err("op".into()),
                }
            }
            moves_pos(&p)
        }
        "enterAlong" => {
            let mut p = cp::Path::new();
            p.rapid(0.0, 0.0, 5.0);
            let mut en = 0.0;
            cp::enter_along(&mut p, &ln("pn"), n(&i, "z"), n(&i, "zf"), i.get("pp").unwrap_or(&Value::Null), &spd, &mut en).map_err(e)?;
            with_entries(moves_pos(&p), en)
        }
        "cutRuns" => {
            let hp = i.get("hp").cloned().unwrap_or(Value::Null);
            let mut p = cp::Path::new();
            if jv::is_true(i.get("withPos")) {
                p.rapid(1.0, 1.0, 7.0);
            }
            let h = cp::Heights { clearance: n(&hp, "clearance"), retract: n(&hp, "retract"), feed: 0.0, top: n(&hp, "top"), bottom: 0.0 };
            let (sq, mix, circ) = (loop_of(loops, "sq"), loop_of(loops, "mix"), loop_of(loops, "circ"));
            let at = move |z: f64| -> Vec<cp::Run> {
                if z < -1.5 {
                    vec![cp::Run { prims: sq.clone(), z: None }, cp::Run { prims: mix.clone(), z: Some(-1.2) }]
                } else {
                    vec![cp::Run { prims: circ.clone(), z: None }]
                }
            };
            let zs: Vec<f64> = jv::arr(i.get("zs")).iter().map(|v| jv::as_num(Some(v)).unwrap_or(f64::NAN)).collect();
            let mut en = 0.0;
            cp::cut_runs(&mut p, &at, &zs, &h, &hp, &spd, &mut en).map_err(e)?;
            with_entries(moves_pos(&p), en)
        }
        "leadArcs" => {
            let air = air_of(i.get("air").unwrap_or(&Value::Null));
            pair(cp::lead_arcs(&ln("pn"), n(&i, "rho"), &air))
        }
        "leadOpen" => {
            let r = cp::lead_open(&ln("pn"), n(&i, "rho"), n(&i, "away"));
            let mut o = jv::obj(vec![("r", pair(r.clone()))]);
            if r.is_some() {
                jv::set(&mut o, "leads", jv::num(1.0));
            }
            o
        }
        "leadKeeper" => {
            let l = ln("pn");
            let ls = vec![l.clone()];
            let ins = move |q: [f64; 2]| inside_lines(&l, q);
            let hk = height_kind(i.get("hk").and_then(Value::as_str).unwrap_or(""));
            let inside_is = i.get("insideIs").and_then(Value::as_bool);
            let keep = cp::lead_keeper(&ls, &ins, &*hk, n(&i, "tool"), pt(i.get("from")), n(&i, "d"), inside_is, n(&i, "bottom"));
            Value::Array(jv::arr(i.get("prims")).iter().map(|p| Value::Bool(keep(p))).collect())
        }
        "tryLeads" | "leadsFit" | "leadEnds" => {
            let p = i.get("p").cloned().unwrap_or(Value::Null);
            let sides: Vec<f64> = jv::arr(i.get("sides")).iter().filter_map(|v| jv::as_num(Some(v))).collect();
            let mx = n(i.get("k").unwrap_or(&Value::Null), "maxLen");
            let keep = move |p: &Value| o::length_of(p) <= mx;
            let keep2 = move |p: &Value| o::length_of(p) <= mx * 2.0;
            let path = ln("pn");
            match f {
                "tryLeads" => Value::Array(
                    cp::try_leads(&path, 4.0, &p, &keep, &sides, &keep2).into_iter().map(|x| x.unwrap_or(Value::Null)).collect(),
                ),
                "leadsFit" => Value::Bool(cp::leads_fit(&path, 4.0, &p, &keep, &sides)),
                _ => {
                    let pi = i.get("pi").and_then(|v| jv::as_num(Some(v)));
                    let r = cp::lead_ends(&path, 4.0, &p, &keep, &sides, pi, &keep2);
                    let mut o = jv::obj(vec![("r", r.ends.clone().unwrap_or(Value::Null))]);
                    if let Some(v) = &r.view {
                        jv::set(&mut o, "view", Value::Array(vec![v.clone()]));
                    }
                    jv::set(&mut o, "warned", jv::strs(&dedupe(r.warnings)));
                    o
                }
            }
        }
        "cutWithTabs" => {
            let mut p = cp::Path::new();
            p.rapid(0.0, 0.0, 5.0);
            let set = i.get("set").cloned().unwrap_or(Value::Null);
            let cut = cp::TabCut {
                bottom: -3.0,
                params: i.get("p").unwrap_or(&Value::Null),
                set_tabs: set.get("tabs").and_then(Value::as_bool),
                set_outside: jv::s(&set, "side") == "outside",
                tool_d: 3.0,
            };
            let spec = spec_of(i.get("spec").unwrap_or(&Value::Null));
            let mut rec: Vec<[f64; 2]> = Vec::new();
            let want = jv::is_true(i.get("rec"));
            let ident = |l: &[Value], _closed: bool| l.to_vec();
            cp::cut_with_tabs(&mut p, &ln("pn"), n(&i, "z"), &cut, &spd, &ident, if want { Some(&mut rec) } else { None }, spec.as_ref())
                .map_err(e)?;
            let mut o = moves_pos(&p);
            jv::set(
                &mut o,
                "tabs",
                if want && !rec.is_empty() { Value::Array(rec.iter().map(|q| jv::pt2(*q)).collect()) } else { Value::Null },
            );
            o
        }
        "rampTabs" => {
            let mut p = cp::Path::new();
            p.rapid(0.0, 0.0, 5.0);
            let spec = cp::TabSpec { pts: jv::arr(i.get("pts")).iter().map(|q| pt(Some(q))).collect(), w: 2.5 };
            cp::ramp_tabs(&mut p, &ln("pn"), &spec, n(&i, "zf"), n(&i, "z"), n(&i, "need"), n(&i, "tt"), &spd).map_err(e)?;
            moves_pos(&p)
        }
        "sampleSide" => Value::Array(cp::sample_side(&ln("pn"), n(&i, "off"), n(&i, "side")).into_iter().map(jv::pt2).collect()),
        "nearestPrimOf" => {
            let ls: Vec<Vec<Value>> =
                if jv::is_true(i.get("empty")) { vec![] } else { vec![loop_of(loops, "sq"), loop_of(loops, "circ"), loop_of(loops, "a1")] };
            cp::nearest_prim_of(&ls, pt(i.get("q"))).cloned().unwrap_or(Value::Null)
        }
        "firstPoint" => {
            let t = match i.as_str() {
                Some("deep") => tree.clone(),
                Some("flat") => Value::Array(vec![jv::obj(vec![
                    ("loops", Value::Array(vec![Value::Array(loop_of(loops, "circ"))])),
                    ("children", Value::Array(vec![])),
                ])]),
                Some("empty") => Value::Array(vec![]),
                _ => Value::Array(vec![jv::obj(vec![("loops", Value::Array(vec![])), ("children", Value::Array(vec![]))])]),
            };
            jv::pt2(cp::first_point(&t).ok_or("none")?)
        }
        "countLoops" => {
            let t = if i.as_str() == Some("tree") { tree.clone() } else { Value::Array(vec![]) };
            jv::unum(cp::count_loops(jv::arr(Some(&t))))
        }
        "loopStart" => {
            let l = if i.as_str() == Some("sq") {
                loop_of(loops, "sq")
            } else if i.as_str() == Some("circ") {
                loop_of(loops, "circ")
            } else {
                vec![]
            };
            jv::pt2(cp::loop_start(&l).ok_or("none")?)
        }
        "safeAirLine" => {
            let air = air_of(i.get("air").unwrap_or(&Value::Null));
            Value::Bool(cp::safe_air_line(pt(i.get("a")), pt(i.get("b")), &air))
        }
        "sweptTop" => {
            let h = |k: &str| -> Box<dyn Fn(f64, f64) -> f64> {
                match k {
                    "f1" => Box::new(|x, y| if x > 3.0 { 4.0 + y * 0.1 } else { f64::NEG_INFINITY }),
                    "f2" => Box::new(|_, _| 1.0),
                    _ => Box::new(|x, y| x.sin() + y.cos()),
                }
            };
            let s = |k: &str| -> Box<dyn Fn(f64, f64, f64) -> f64> {
                match k {
                    "s1" => Box::new(|_, _, r| 2.0 + r),
                    "s2" => Box::new(|_, _, _| f64::NEG_INFINITY),
                    _ => Box::new(|_, y, r| (if y > 1.0 { 8.0 } else { 0.0 }) + r),
                }
            };
            let hh = h(i.get("h").and_then(Value::as_str).unwrap_or(""));
            let ss = s(i.get("s").and_then(Value::as_str).unwrap_or(""));
            jv::num(cp::swept_top(pt(i.get("a")), pt(i.get("b")), n(&i, "r"), &*hh, &*ss))
        }
        "reliefOpts" => cp::relief_opts(&i, 6.0, 0.3, &Value::Array(vec![jv::num(1.0), jv::num(2.0)])).unwrap_or(Value::Null),
        "segments" => cp::segments(jv::arr(i.get("paths")), i.get("start").filter(|v| !v.is_null())).map(Value::Array).map_err(e)?,
        "segPoints" => {
            let tol = i.get("tol").and_then(|v| jv::as_num(Some(v))).unwrap_or(0.01);
            cp::seg_points(i.get("s").unwrap_or(&Value::Null), tol).map(Value::Array).map_err(e)?
        }
        "segLength" => jv::num(cp::seg_length(&i)),
        "frameKey" => Value::String(cp::frame_key(&i)),
        "kinProblem" => {
            cp::kin_problem(i.get("path").unwrap_or(&Value::Null), i.get("m").unwrap_or(&Value::Null)).map_or(Value::Null, Value::String)
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn cam_paths_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    assert!(cases.len() > 3000, "oracle data missing: {} cases", cases.len());
    let mut loops = Value::Null;
    let mut tree = Value::Null;
    for c in &cases {
        match jv::s(c, "fn") {
            "loops" => loops = dec(c.get("input").unwrap_or(&Value::Null)),
            "tree" => tree = dec(c.get("input").unwrap_or(&Value::Null)),
            _ => {}
        }
    }
    let mut bad: Vec<String> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut errors = 0;
    for (idx, c) in cases.iter().enumerate() {
        let name = jv::s(c, "fn").to_string();
        if matches!(name.as_str(), "loops" | "tree" | "segList") {
            continue;
        }
        *seen.entry(name.clone()).or_insert(0) += 1;
        let out = c.get("out").unwrap_or(&Value::Null);
        let got = answer(c, &loops, &tree);
        let mut local = Vec::new();
        match (out.get("ok"), out.get("error"), got) {
            (Some(want), _, Ok(g)) => {
                close(&jv::canon_marks(&g), &dec_keep(want), name == "segments", &format!("#{idx} {name}"), &mut local)
            }
            (None, Some(_), Err(_)) => errors += 1,
            (Some(_), _, Err(m)) => local.push(format!("#{idx} {name}: Rust refused ({m}), JS answered")),
            (None, Some(w), Ok(_)) => local.push(format!("#{idx} {name}: JS threw {w}, Rust answered")),
            (None, None, _) => local.push(format!("#{idx} {name}: no answer in the data")),
        }
        bad.extend(local);
    }
    for b in bad.iter().take(40) {
        eprintln!("BAD {b}");
    }
    assert!(bad.is_empty(), "{} mismatches; seen {seen:?}; {errors} agreed refusals", bad.len());
}
/// The JS answer with "$undef" dropped; the marks stay as the canonical strings the Rust side is turned into.
fn dec_keep(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec_keep(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec_keep(x))).collect())
        }
        _ => v.clone(),
    }
}
