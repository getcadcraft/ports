//! cc-clashfix (geom.js, disciplines.js, services.js, sandbox.js): expected values come from the JavaScript (BimCraft 0.17.0),
//! recorded in data/fp20_b2_clashfix_oracle.json by:
//!   node tests/fp20_b2_clashfix_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::{HashMap, HashSet};

use cc_bim::clashfix as cf;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn p3(v: &J) -> cf::P3 {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap()]
}
fn element(v: &J) -> cf::Element {
    let mut e = cf::Element { id: v["id"].as_str().unwrap().into(), kind: v["kind"].as_str().unwrap().into(), ..Default::default() };
    e.discipline = v["discipline"].as_str().map(str::to_string);
    e.system = v["system"].as_str().map(str::to_string);
    e.box_ = v["box"].as_array().map(|b| [0, 1, 2, 3, 4, 5].map(|i| b[i].as_f64().unwrap()));
    e.path = v["path"].as_array().map(|p| p.iter().map(p3).collect());
    e.section = v["section"].as_object().map(|_| cf::Section {
        w: v["section"]["w"].as_f64().unwrap_or(f64::NAN),
        h: v["section"]["h"].as_f64().unwrap_or(f64::NAN),
        round: v["section"]["round"].as_bool().unwrap_or(false),
    });
    e.insulation = v["insulation"].as_f64().unwrap_or(0.0);
    e.slope = v["slope"].as_f64().unwrap_or(0.0);
    e.bend = v["bend"].as_f64().unwrap_or(0.0);
    e.drain = v["drain"].as_bool().unwrap_or(false);
    e.group = v["group"].as_str().map(str::to_string);
    e.fixed_ends = v["fixedEnds"].as_array().map(|a| a.iter().map(|x| x.as_bool().unwrap_or(false)).collect());
    e.level = v["level"].as_f64();
    e.load_bearing = v["loadBearing"].as_bool();
    e.fire_rated = v["fireRated"].as_bool().unwrap_or(false);
    e.age = v["age"].as_f64();
    e.valves = v["valves"]
        .as_array()
        .map(|a| a.iter().map(|x| cf::Valve { s: x["s"].as_f64().unwrap(), half: x["half"].as_f64().unwrap() }).collect())
        .unwrap_or_default();
    e
}

/// the scene of the oracle: 16 elements as the oracle's `base()` makes them are rebuilt from the JSON of the first proposal's model
/// (the oracle file keeps them in `scene`).
fn scene(d: &J) -> Vec<cf::Element> {
    d["scene"].as_array().unwrap().iter().map(element).collect()
}

fn clash_json(c: &cf::Clash) -> J {
    json!({"id": c.id, "a": c.a, "b": c.b, "depth": c.depth, "point": c.point})
}
fn proposal(p: &J) -> cf::Proposal {
    cf::Proposal {
        clash: p["clash"].as_str().unwrap_or("").to_string(),
        discipline: p["discipline"].as_str().unwrap_or("").to_string(),
        actions: p["actions"].as_array().unwrap().iter().map(cf::Action::from_json).collect(),
    }
}
fn follow_of(name: &str) -> Option<&'static cf::Follow> {
    fn mv(run: &mut cf::FollowRun, end: usize, to: cf::P3) -> bool {
        let n = run.points.len();
        let i = if end == 1 { n - 1 } else { 0 };
        run.points[i] = to;
        true
    }
    fn fail(_: &mut cf::FollowRun, _: usize, _: cf::P3) -> bool {
        false
    }
    fn square(run: &mut cf::FollowRun, end: usize, to: cf::P3) -> bool {
        if end == 1 {
            run.points.push(to);
        } else {
            run.points.insert(0, to);
        }
        true
    }
    match name {
        "move" => Some(&mv),
        "fail" => Some(&fail),
        "square" => Some(&square),
        _ => None,
    }
}

#[test]
fn the_sandbox_matches_the_javascript() {
    let d = load("fp20_b2_clashfix_oracle.json");
    let (mut valid, mut applied, mut scored, mut stuck, mut refused) = (0, 0, 0, 0, 0);
    for case in d["cases"].as_array().unwrap() {
        let cfg = &case["config"];
        let limits = cfg["limits"].as_object().map_or_else(cf::Limits::default, |_| cf::merge_limits(&cfg["limits"]));
        let make = || {
            let mut m = cf::Model::new(scene(&d));
            m.allowed = cfg["allowed"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
            if cfg["voids"].as_bool().unwrap() {
                m.voids = d["voids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| cf::Void {
                        x0: v["x0"].as_f64().unwrap(),
                        y0: v["y0"].as_f64().unwrap(),
                        x1: v["x1"].as_f64().unwrap(),
                        y1: v["y1"].as_f64().unwrap(),
                        lo: v["lo"].as_f64().unwrap(),
                        hi: v["hi"].as_f64().unwrap(),
                    })
                    .collect();
            }
            if cfg["limits"].is_object() {
                m.limits = Some(limits.clone());
            }
            m.follow = follow_of(cfg["follow"].as_str().unwrap());
            m
        };
        let ci = d["cases"].as_array().unwrap().iter().position(|c| std::ptr::eq(c, case)).unwrap();
        let baseline_all: Vec<cf::Clash> = find_baseline(&make(), &limits);
        close(&J::Array(baseline_all.iter().map(clash_json).collect()), &case["baseline"], "baseline");
        let baseline: Vec<cf::Clash> = baseline_all.iter().take(3 + ci % 2).cloned().collect();
        for r in case["props"].as_array().unwrap() {
            let p = proposal(&r["p"]);
            let tag = format!("case {ci} {}", r["p"]);
            let model = make();
            let v = cf::validate(&model, &p, &limits);
            match (&v, r.get("validate")) {
                (Ok(list), Some(want)) => {
                    let got: Vec<J> = list.iter().map(|x| json!({"code": x.code, "element": x.element, "vars": x.vars})).collect();
                    close(&J::Array(got), want, &format!("{tag} validate"));
                    valid += usize::from(list.is_empty());
                }
                (Err(_), None) => {}
                (a, b) => panic!("{tag}: validate {a:?} vs {b:?}"),
            }
            let ap = cf::apply_actions(&model, &p.actions);
            match (&ap, r.get("apply")) {
                (Ok(a), Some(want)) => {
                    applied += 1;
                    stuck += usize::from(a.stuck.is_some());
                    assert_eq!(json!(a.changed), want["changed"], "{tag} changed");
                    close(&json!(a.moved), &want["moved"], &format!("{tag} moved"));
                    close(&json!(a.added), &want["added"], &format!("{tag} added"));
                    close(&json!(a.fittings), &want["fittings"], &format!("{tag} fittings"));
                    let by_op: HashMap<&str, f64> = a.by_op.iter().map(|(k, v)| (k.as_str(), *v)).collect();
                    let want_op: HashMap<&str, f64> =
                        want["byOp"].as_object().unwrap().iter().map(|(k, v)| (k.as_str(), v.as_f64().unwrap())).collect();
                    assert_eq!(by_op, want_op, "{tag} byOp");
                    assert_eq!(a.stuck.as_deref(), want["stuck"].as_str(), "{tag} stuck");
                    let mut al: Vec<&String> = a.allowed.iter().collect();
                    al.sort();
                    assert_eq!(json!(al), want["allowed"], "{tag} allowed");
                    let mut paths = serde_json::Map::new();
                    for e in a.elements.iter().filter(|e| a.changed.contains(&e.id)) {
                        paths.insert(e.id.clone(), json!({"path": e.path, "box": e.box_, "section": e.section.as_ref().map(|s| json!({"w": s.w, "h": s.h, "round": s.round}))}));
                    }
                    let mut want_paths = want["paths"].clone();
                    // a section the JavaScript spreads keeps only the keys it had: compare numbers and the round flag where present
                    for (k, v) in want_paths.as_object_mut().unwrap() {
                        if let Some(s) = v["section"].as_object_mut() {
                            s.entry("round").or_insert(json!(false));
                            for key in ["w", "h"] {
                                s.entry(key).or_insert(J::Null);
                            }
                        }
                        let _ = k;
                    }
                    close(&J::Object(paths), &want_paths, &format!("{tag} paths"));
                    let ck = cf::checks(&model, a, &a.changed, &p.actions, &limits).unwrap();
                    let want_ck = &r["checks"];
                    let breaks: Vec<J> = ck.0.iter().map(|b| json!({"rule": b.rule, "element": b.element, "vars": b.vars})).collect();
                    close(&J::Array(breaks), &want_ck["breaks"], &format!("{tag} breaks"));
                    let notes: Vec<J> = ck.1.iter().map(|n| json!({"key": n.key, "vars": {"element": n.element}})).collect();
                    close(&J::Array(notes), &want_ck["notes"], &format!("{tag} notes"));
                }
                (Err(_), None) => {}
                (a, b) => panic!("{tag}: apply {:?} vs {b:?}", a.as_ref().map(|_| "ok")),
            }
            let ev = cf::evaluate(&model, &p, &limits, &cf::Costs::default(), &baseline);
            match (&ev, r.get("evaluate")) {
                (Ok(cf::Evaluation::Refused(list)), Some(want)) => {
                    refused += 1;
                    assert_eq!(want["ok"], json!(false), "{tag}");
                    let got: Vec<J> = list.iter().map(|x| json!({"code": x.code, "element": x.element, "vars": x.vars})).collect();
                    close(&J::Array(got), &want["refused"], &format!("{tag} refused"));
                }
                (Ok(cf::Evaluation::Scored(s)), Some(want)) => {
                    scored += 1;
                    assert_eq!(want["ok"], json!(true), "{tag}");
                    assert_eq!(want["resolved"], json!(s.resolved), "{tag} resolved");
                    assert_eq!(want["alsoResolved"], json!(s.also_resolved), "{tag} alsoResolved");
                    close(&J::Array(s.new_clashes.iter().map(clash_json).collect()), &want["newClashes"], &format!("{tag} newClashes"));
                    close(&json!(s.breaks.len()), &json!(want["breaks"].as_array().unwrap().len()), &format!("{tag} breaks"));
                    close(&json!(s.notes.len()), &json!(want["notes"].as_array().unwrap().len()), &format!("{tag} notes"));
                    for k in ["moved", "added", "fittings", "cost", "score"] {
                        let got = match k {
                            "moved" => s.moved,
                            "added" => s.added,
                            "fittings" => s.fittings,
                            "cost" => s.cost,
                            _ => s.score,
                        };
                        close(&json!(got), &want[k], &format!("{tag} {k}"));
                    }
                    assert_eq!(json!(s.changed), want["changed"], "{tag} changed");
                }
                (Err(_), None) => {}
                (a, b) => panic!("{tag}: evaluate {a:?} vs {b:?}"),
            }
        }
    }
    assert!(valid >= 30 && applied >= 100 && scored >= 30 && refused >= 30 && stuck >= 5, "{valid} {applied} {scored} {refused} {stuck}");
}

fn find_baseline(m: &cf::Model<'_>, l: &cf::Limits) -> Vec<cf::Clash> {
    cf::find_clashes(&m.elements, l.tolerance, None, None)
}

/// a refusal's `vars` is `{}` in the JavaScript when it has none
fn null_vars(v: &J) -> J {
    let mut v = v.clone();
    if let Some(a) = v.as_array_mut() {
        for r in a {
            if r["vars"].is_object() && r["vars"].as_object().is_some_and(|o| o.is_empty()) {
                r["vars"] = J::Null;
            }
        }
    }
    v
}

#[test]
fn geometry_and_services_match_the_javascript() {
    let d = load("fp20_b2_clashfix_oracle.json");
    let els = scene(&d);
    let by: HashMap<&str, &cf::Element> = els.iter().map(|e| (e.id.as_str(), e)).collect();
    for g in d["geo"].as_array().unwrap() {
        let name = g["fn"].as_str().unwrap();
        let r = &g["r"];
        match name {
            "findClashes" => close(&J::Array(cf::find_clashes(&els, 10.0, None, None).iter().map(clash_json).collect()), r, name),
            "findClashes5" => {
                close(&J::Array(cf::find_clashes(&els, 0.0, Some(&["D1".to_string()]), None).iter().map(clash_json).collect()), r, name)
            }
            "findClashesAllowed" => {
                let allowed: HashSet<String> = ["D1|P1", "B1|D1"].iter().map(|s| s.to_string()).collect();
                close(&J::Array(cf::find_clashes(&els, 0.0, None, Some(&allowed)).iter().map(clash_json).collect()), r, name)
            }
            "nearest" => {
                for row in r.as_array().unwrap() {
                    let e = by[row[0].as_str().unwrap()];
                    let got: Vec<J> =
                        cf::nearest(e, &els, 500.0, &|_| false).iter().map(|(id, gap)| json!({"id": id, "gap": gap})).collect();
                    close(&J::Array(got), &row[1], &format!("nearest {}", e.id));
                }
            }
            "pieces" => {
                for row in r.as_array().unwrap() {
                    let e = by[row[0].as_str().unwrap()];
                    close(&json!(cf::pieces_of(e)), &row[1], &format!("pieces {}", e.id));
                    close(&json!(cf::box_of(e)), &row[2], &format!("box {}", e.id));
                    close(&json!(cf::path_length(e)), &row[3], &format!("len {}", e.id));
                    close(&json!(cf::run_vertices(e)), &row[4], &format!("verts {}", e.id));
                    close(&json!(cf::half_section(e)), &row[5], &format!("half {}", e.id));
                }
            }
            "slanted" => {
                let e = cf::Element {
                    id: "s".into(),
                    kind: "duct".into(),
                    path: Some(vec![[0.0, 0.0, 0.0], [3000.0, 1000.0, 500.0], [3000.0, 1000.0, 2000.0]]),
                    section: Some(cf::Section { w: 200.0, h: 100.0, round: false }),
                    slope: 0.02,
                    ..Default::default()
                };
                close(&json!(cf::pieces_of(&e)), &r[0], "slanted pieces");
                close(&json!(cf::path_length(&e)), &r[1], "slanted length");
            }
            "gap" => {
                let got = [cf::gap_between(&els[0], &els[2]), cf::gap_between(&els[0], &els[7]), cf::gap_between(&els[4], &els[10])];
                close(&json!(got), r, name);
            }
            "serviceOrder" => {
                for row in r.as_array().unwrap() {
                    let list: Vec<String> = row[0].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
                    assert_eq!(json!(cf::service_order(&list)), row[1], "{row}");
                }
            }
            "serviceOf" => {
                for row in r.as_array().unwrap() {
                    let e = by[row[0].as_str().unwrap()];
                    let def = cf::service_order(&[]);
                    assert_eq!(json!(cf::service_of(e)), row[1]);
                    assert_eq!(json!(cf::rank_of(e, &def)), row[2]);
                    assert_eq!(json!(cf::rank_of(e, &["tray".to_string(), "pipe".to_string()])), row[3]);
                }
            }
            "whichMoves" => {
                let order = cf::service_order(&[]);
                for row in r.as_array().unwrap() {
                    let (a, b) = (by[row[0].as_str().unwrap()], by[row[1].as_str().unwrap()]);
                    let at = row[2].as_array().map(|x| [x[0].as_f64().unwrap(), x[1].as_f64().unwrap()]);
                    let w = cf::which_moves(a, b, &order, at);
                    let pick = |i: Option<usize>| i.map(|i| if i == 0 { a.id.clone() } else { b.id.clone() });
                    assert_eq!(json!(pick(w.mv)), row[3], "{row}");
                    assert_eq!(json!(pick(w.stay)), row[4], "{row}");
                    assert_eq!(json!(w.why), row[5], "{row}");
                }
            }
            "ifc" => {
                for row in r.as_array().unwrap() {
                    let c = row[0].as_str().unwrap();
                    assert_eq!(json!(cf::kind_of_ifc(c)), row[1], "{c}");
                    assert_eq!(json!(cf::discipline_of_ifc(c)), row[2], "{c}");
                }
            }
            "run" => {
                for row in r.as_array().unwrap() {
                    let (k, s) = (row[0].as_str().unwrap(), row[1].as_str());
                    assert_eq!(json!(cf::discipline_of_run(k, s)), row[2], "{row}");
                    assert_eq!(json!(cf::run_kind(k, s)), row[3], "{row}");
                }
            }
            "owner" => {
                for row in r.as_array().unwrap() {
                    let e = by[row[0].as_str().unwrap()];
                    assert_eq!(json!(cf::owner_of(e)), row[1], "{row}");
                    assert_eq!(json!(cf::is_drain(e)), row[2], "{row}");
                }
            }
            "tools" => {
                for row in r.as_array().unwrap() {
                    let dsc = row[0].as_str().unwrap();
                    assert_eq!(json!(cf::tools_of(dsc)), row[1], "{row}");
                    assert_eq!(json!(cf::scope_tags(dsc).len()), row[2], "{row}");
                }
            }
            "voidAt" => {
                let voids: Vec<cf::Void> = d["voids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| cf::Void {
                        x0: v["x0"].as_f64().unwrap(),
                        y0: v["y0"].as_f64().unwrap(),
                        x1: v["x1"].as_f64().unwrap(),
                        y1: v["y1"].as_f64().unwrap(),
                        lo: v["lo"].as_f64().unwrap(),
                        hi: v["hi"].as_f64().unwrap(),
                    })
                    .collect();
                for row in r.as_array().unwrap() {
                    let got = cf::void_at(&voids, row[0].as_f64().unwrap(), row[1].as_f64().unwrap(), row[2].as_f64().unwrap());
                    close(
                        &got.map(|v| json!({"x0": v.x0, "y0": v.y0, "x1": v.x1, "y1": v.y1, "lo": v.lo, "hi": v.hi})).unwrap_or(J::Null),
                        &row[3],
                        &format!("{row}"),
                    );
                }
            }
            "valveInJog" => {
                let p1 = by["P1"];
                for row in r.as_array().unwrap() {
                    let a = row[0].as_array().unwrap();
                    let got = cf::valve_in_jog(
                        p1,
                        a[0].as_f64().unwrap(),
                        a[1].as_f64().unwrap(),
                        a[2].as_f64().unwrap(),
                        a[3].as_f64().unwrap(),
                    )
                    .unwrap();
                    close(&got.map(|v| json!({"s": v.s, "half": v.half})).unwrap_or(J::Null), &row[1], &format!("{row}"));
                }
            }
            "rebase" => {
                let old = [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 1000.0, 0.0]];
                let new = [
                    [0.0, 0.0, 0.0],
                    [400.0, 0.0, 0.0],
                    [400.0, 0.0, 300.0],
                    [700.0, 0.0, 300.0],
                    [700.0, 0.0, 0.0],
                    [1000.0, 0.0, 0.0],
                    [1000.0, 1000.0, 0.0],
                ];
                let v = |s: f64| vec![cf::Valve { s, half: 10.0 }];
                let j = |x: Option<Vec<cf::Valve>>| {
                    x.map(|l| J::Array(l.iter().map(|v| json!({"s": v.s, "half": v.half})).collect())).unwrap_or(J::Null)
                };
                let got = [
                    j(cf::rebase_valves(&old, &new, &[cf::Valve { s: 200.0, half: 10.0 }, cf::Valve { s: 1500.0, half: 10.0 }])),
                    j(cf::rebase_valves(&old, &new, &v(2500.0))),
                    j(cf::rebase_valves(&old, &old, &[])),
                    j(cf::rebase_valves(&old, &[[0.0, 5.0, 5.0], [1.0, 5.0, 5.0]], &[cf::Valve { s: 10.0, half: 1.0 }])),
                ];
                close(&json!(got), r, name);
            }
            "mergeJogs" => {
                let act = |op: &str, el: &str, from: f64, to: f64, dz: f64| {
                    let mut a = cf::Action::new(op, el);
                    a.segment = 0.0;
                    a.from = from;
                    a.to = to;
                    a.dz = dz;
                    a
                };
                let lists = [
                    vec![act("crossover", "D1", 100.0, 500.0, 300.0), act("crossover", "D1", 520.0, 900.0, 400.0)],
                    vec![act("crossover", "D1", 100.0, 500.0, 300.0), act("crossover", "D1", 520.0, 900.0, -400.0)],
                    vec![cf::Action::new("shift", "D1"), act("crossover", "P1", 0.0, 100.0, 200.0)],
                    vec![],
                ];
                for (i, l) in lists.iter().enumerate() {
                    let m = cf::merge_jogs(l, &by, &cf::Limits::default()).unwrap();
                    let want = &r[i];
                    assert_eq!(m.actions.len(), want["actions"].as_array().unwrap().len(), "mergeJogs {i}");
                    for (a, w) in m.actions.iter().zip(want["actions"].as_array().unwrap()) {
                        assert_eq!(json!(a.op), w["op"]);
                        assert_eq!(json!(a.element), w["element"]);
                        if a.op == "crossover" {
                            close(&json!([a.from, a.to, a.dz]), &json!([w["from"], w["to"], w["dz"]]), "jog");
                        }
                    }
                    assert_eq!(m.clash.is_some(), !want["clash"].is_null(), "clash {i}");
                    assert_eq!(m.dense.is_some(), !want["dense"].is_null(), "dense {i}");
                }
            }
            other => panic!("unknown oracle group {other}"),
        }
    }
}
