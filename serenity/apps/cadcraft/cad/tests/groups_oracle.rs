//! groups.js (CadCraft 0.17.0) against the JavaScript: `tests/data/groups_oracle.json` is the output of
//! `tests/data/groups_oracle.mjs` run under node on the real 0.17.0 modules (scripted scenarios, raw xd readings, file functions).

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad::groups::*;
use cc_cad::{MODEL, SpaceId};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/groups_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n{a}\n{b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for k in kx {
                same(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn group_json(g: &Group) -> Value {
    json!({"name": g.name, "selectable": g.selectable, "desc": g.desc})
}
fn lists(d: &Doc) -> Value {
    Value::Array(
        list_groups(d, d.space).iter().map(|g| json!({"name": g.name, "desc": g.desc, "selectable": g.selectable, "ids": g.ids})).collect(),
    )
}
fn xds(d: &Doc) -> Value {
    Value::Array(d.entities().map(|e| json!({"id": e.id, "xd": e.extra.get("xd").cloned().unwrap_or(Value::Null)})).collect())
}
fn ids(v: &Value) -> Vec<u64> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default()
}
fn opt(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_string)
}

#[test]
fn scenarios_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    install();
    let sc = json!({
        "basic": {"n": 5}, "copies": {"n": 4}, "locked": {"n": 3}
    });
    let mut checked = 0;
    for (k, steps) in o["scenarios"].as_object().unwrap() {
        let n = sc[k]["n"].as_u64().unwrap();
        let mut d = Doc::new();
        let layers = if k == "locked" { json!([{"name": "0"}, {"name": "L", "locked": true}]) } else { json!([{"name": "0"}]) };
        let ents: Vec<Value> = (0..n)
            .map(|i| {
                let x = i as f64;
                let layer = if k == "locked" && i == 1 { "L" } else { "0" };
                json!({"type": "line", "layer": layer, "x1": x, "y1": 0, "x2": x + 1.0, "y2": 1})
            })
            .collect();
        d.load(&json!({"layers": layers, "entities": ents}));
        for (si, r) in steps.as_array().unwrap().iter().enumerate() {
            let s = &r["s"];
            let w = format!("{k} step {si} {s}");
            let name = opt(s, "name").unwrap_or_default();
            let sid = d.space;
            match s["op"].as_str().unwrap() {
                "make" => {
                    let c = d
                        .change("g", |d| {
                            make_group(
                                d,
                                &name,
                                &ids(&s["ids"]),
                                s["desc"].as_str().unwrap_or(""),
                                s["selectable"].as_bool().unwrap_or(true),
                                sid,
                            )
                        })
                        .unwrap();
                    assert_eq!(json!(c), r["n"], "{w}");
                }
                "ungroup" => assert_eq!(json!(d.change("g", |d| ungroup(d, &name, sid)).unwrap()), r["n"], "{w}"),
                "add" => assert_eq!(json!(d.change("g", |d| add_to_group(d, &name, &ids(&s["ids"]), sid)).unwrap()), r["n"], "{w}"),
                "remove" => assert_eq!(json!(d.change("g", |d| remove_from_group(d, &name, &ids(&s["ids"]), sid)).unwrap()), r["n"], "{w}"),
                "info" => {
                    let c = d
                        .change("g", |d| {
                            set_group_info(
                                d,
                                &name,
                                opt(s, "rename").as_deref(),
                                opt(s, "desc").as_deref(),
                                s.get("selectable").and_then(Value::as_bool),
                                sid,
                            )
                        })
                        .unwrap();
                    assert_eq!(json!(c), r["n"], "{w}");
                }
                "rename" => {
                    let to = opt(s, "to").unwrap_or_default();
                    assert_eq!(json!(d.change("g", |d| rename_group(d, &name, &to, sid)).unwrap()), r["n"], "{w}");
                }
                "style" => assert_eq!(json!(set_pick_style(s["n"].as_i64().unwrap() as i32)), r["n"], "{w}"),
                "expand" => assert_eq!(json!(expand_groups(&d, &ids(&s["ids"]), sid)), r["r"], "{w}"),
                "erase" => {
                    d.change("g", |d| {
                        for i in ids(&s["ids"]) {
                            d.remove(i)?;
                        }
                        Ok(())
                    })
                    .unwrap();
                }
                "copy" => {
                    let src = ids(&s["ids"]);
                    d.change("g", |d| {
                        for _ in 0..s["times"].as_u64().unwrap() {
                            for &i in &src {
                                let mut e = d.get(i).cloned().unwrap();
                                e.id = None;
                                d.add(e)?;
                            }
                        }
                        Ok(())
                    })
                    .unwrap();
                }
                other => panic!("{other}"),
            }
            same(&lists(&d), &r["lists"], &format!("{w} lists"));
            same(&xds(&d), &r["ents"], &format!("{w} ents"));
            let click: Vec<Value> = d.entities().map(|e| Value::Array(click_groups(e).iter().map(group_json).collect())).collect();
            same(&Value::Array(click), &r["click"], &format!("{w} click"));
            checked += 1;
        }
        set_pick_style(1);
    }
    assert!(checked > 20);
}

#[test]
fn raw_readings_and_writings_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for (i, r) in o["raw"].as_array().unwrap().iter().enumerate() {
        let e = if r["e"].is_null() { Entity::from_value(&json!({"type": "line"})) } else { Entity::from_value(&r["e"]) };
        let e = if r["e"].is_null() { e } else { with_xd_only(&e, &r["e"]) };
        let got: Vec<Value> = groups_of(&e).iter().map(group_json).collect();
        same(&Value::Array(got), &r["g"], &format!("raw {i} groupsOf"));
        if r["e"].is_null() {
            continue;
        }
        let lists: Vec<Vec<Group>> = vec![
            vec![],
            groups_of(&e),
            vec![Group { name: "N".into(), desc: "dd".into(), selectable: false }],
            vec![Group { name: "M".repeat(300), desc: "d".repeat(300), selectable: true }],
        ];
        for (j, l) in lists.iter().enumerate() {
            let w = with_groups(&e, l);
            let want = &r["w"][j];
            same(w.extra.get("xd").unwrap_or(&Value::Null), want.get("xd").unwrap_or(&Value::Null), &format!("raw {i} withGroups {j}"));
        }
    }
}
/// `Entity::from_value` of a bare `{ xd }` keeps the xd in `extra`; the helper only makes that explicit.
fn with_xd_only(e: &Entity, v: &Value) -> Entity {
    let mut e = e.clone();
    if let Some(x) = v.get("xd") {
        e.extra.insert("xd".into(), x.clone());
    }
    e
}

#[test]
fn name_rules_match() {
    // names are checked against the doc each scenario ended with: rebuild the groups it ended with
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(o["names"].as_array().unwrap().len(), 3);
    // the "basic" scenario ends with groups Wall2 and X; "copies" with A, *A1, ...: replay the last states from the recorded xd
    for (n, v) in o["names"].as_array().unwrap().iter().enumerate() {
        let k = v["k"].as_str().unwrap();
        let last = o["scenarios"][k].as_array().unwrap().last().unwrap();
        let ents: Vec<Value> = last["ents"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut x = json!({"type": "line", "layer": "0", "x1": i, "y1": 0, "x2": i + 1, "y2": 1});
                if !e["xd"].is_null() {
                    x["xd"] = e["xd"].clone();
                }
                x
            })
            .collect();
        let mut d = Doc::new();
        d.load(&json!({"layers": [{"name": "0"}], "entities": ents}));
        let names = ["", " ", "a b", "a<b", &"x".repeat(251), &"x".repeat(250), "Wall", " wall ", "WALL2", "ok", "*A1"];
        let got: Vec<Value> = names.iter().map(|n| name_problem(&d, n, MODEL).map_or(Value::Null, |s| json!(s))).collect();
        same(&Value::Array(got), &v["probs"], &format!("{k} nameProblem"));
        let un = json!([unnamed_name(&d, "*A", MODEL), unnamed_name(&d, "*R", MODEL), unnamed_name(&d, "*B", MODEL)]);
        same(&un, &v["un"], &format!("{k} unnamedName"));
        assert_eq!(find_group(&d, " wAll ", MODEL).map_or(Value::Null, |s| json!(s)), v["find"], "{k} findGroup");
        let _ = n;
    }
}

fn pairs_of(v: &Value) -> Vec<(i64, String)> {
    v.as_array().unwrap().iter().map(|p| (p[0].as_i64().unwrap(), cc_cad::js::to_js_string(&p[1]))).collect()
}
fn fg_json(g: &FileGroup) -> Value {
    json!({"h": g.h, "desc": g.desc, "selectable": g.selectable, "handles": g.handles})
}

#[test]
fn file_functions_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let gp = json!([
        [[5, "1a"], [330, "x"], [100, "AcDbGroup"], [300, "D one"], [71, 1], [340, "a1"], [340, "zz"], [340, " 2B "]],
        [[5, "2"], [300, "skipped"], [100, "AcDbGroup"], [71, " 0 "], [340, "10"], [340, ""]],
        [[5, "3"], [300, "no marker"], [71, 1], [340, "4"]],
        [[5, "4"]],
        [],
        [[100, "AcDbGroup"], [340, "ffffffffffffffffF"]]
    ]);
    let plain = |s: &str| s.to_string();
    let up = |s: &str| s.to_uppercase();
    for (i, p) in gp.as_array().unwrap().iter().enumerate() {
        let pr = pairs_of(p);
        same(&fg_json(&file_group_from_dxf(&pr, &plain)), &o["files"]["dxf"][i], &format!("dxf {i}"));
        same(&fg_json(&file_group_from_dxf(&pr, &up)), &o["files"]["dxfDecoded"][i], &format!("dxf decoded {i}"));
    }
    let mk = || -> Vec<Entity> {
        ["A1", "a1", "2B", "10", "4", "ZZ", "", "X"]
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let mut v = json!({"type": "line", "x1": i, "y1": 0, "x2": i + 1, "y2": 0});
                if !h.is_empty() {
                    v["handle"] = json!(h);
                }
                if i == 3 {
                    v["xd"] = json!({"CADCRAFT_GROUP": [[1070, 0]]});
                }
                Entity::from_value(&v)
            })
            .collect()
    };
    let fg = |h: &str, d: &str, s: bool, hs: &[&str]| FileGroup {
        h: h.into(),
        desc: d.into(),
        selectable: s,
        handles: hs.iter().map(|x| x.to_string()).collect(),
    };
    let named = vec![
        fg("1A", "D one", true, &["A1", "2B"]),
        fg("2", "", false, &["10", "A1"]),
        fg("4", "x", true, &["4", "A1"]),
        fg("9", "", true, &["X"]),
    ];
    let dict = vec![
        vec![("Walls".to_string(), "1A".to_string()), ("Doors".into(), "2".into()), ("".into(), "3".into())],
        vec![("Walls2".to_string(), "1a".to_string()), ("Other".into(), "4".into())],
    ];
    let mut ents = mk();
    let n = apply_file_groups(&mut ents, &named, &dict);
    assert_eq!(json!(n), o["files"]["apply"]["n"]);
    let got: Vec<Value> = ents.iter().map(Entity::to_value).collect();
    same(&Value::Array(got), &o["files"]["apply"]["ents"], "apply ents");
    let mut e2 = mk();
    let r = [apply_file_groups(&mut e2, &[], &dict), apply_file_groups(&mut e2, &[], &[]), apply_file_groups(&mut e2, &named, &[])];
    same(&json!(r), &o["files"]["applyNone"], "applyNone");

    let objs = json!([
        {"type": "GROUP", "handle": "1a", "name": "tag one", "selectable": 1, "entities": ["A1", "2b"]},
        {"type": "GROUP", "handle": "2", "selectable": 0, "entities": ["10"]},
        {"type": "GROUP", "handle": "5", "name": "unlisted", "entities": ["X"]},
        {"type": "GROUP", "handle": "6", "entities": []},
        {"type": "DICTIONARY", "entries": {"Walls": "1A", "Doors": "2"}},
        {"type": "ACDBDICTIONARYWDFLT", "entries": {"Zed": "1a"}}, null, 5
    ]);
    let tg = group_tagger(objs.as_array().unwrap()).unwrap();
    let mut e3: Vec<Entity> = vec![
        Entity::from_value(&json!({"type": "line"})),
        Entity::from_value(&json!({"type": "line"})),
        Entity::from_value(&json!({"type": "line", "xd": {"CADCRAFT_GROUP": [[1070, 0]]}})),
        Entity::from_value(&json!({"type": "line"})),
    ];
    for (e, h) in e3.iter_mut().zip(["a1", "2B", "A1", "nope"]) {
        tg.tag(e, h);
    }
    let got: Vec<Value> = e3.iter().map(Entity::to_value).collect();
    same(&Value::Array(got), &o["files"]["tagger"]["ents"], "tagger ents");
    let none = [
        group_tagger(&[]).is_some(),
        group_tagger(&[]).is_some(),
        group_tagger(&[json!({"type": "GROUP", "handle": "1", "entities": ["A"]})]).is_some(),
    ];
    same(&json!(none), &o["files"]["tagger"]["none"], "tagger none");

    let mut d = Doc::new();
    let l = |x: f64, h: Option<&str>| {
        let mut v = json!({"type": "line", "layer": "0", "x1": x, "y1": 0, "x2": x + 1.0, "y2": 1});
        if let Some(h) = h {
            v["handle"] = json!(h);
        }
        v
    };
    d.load(&json!({"layers": [{"name": "0"}], "entities": [l(0.0, Some("A1")), l(1.0, Some("B2")), l(2.0, Some("zz")), l(3.0, None), l(4.0, Some("C3"))],
        "layouts": [{"name": "L1", "paper": {"w": 100, "h": 100}, "entities": []}]}));
    d.change("g", |d| {
        make_group(d, "Same", &[1, 2], "d", true, MODEL)?;
        make_group(d, "*A1", &[2, 3], "", true, MODEL)?;
        make_group(d, "NoHandles", &[3, 4], "", true, MODEL)?;
        make_group(d, "same", &[5], "", false, MODEL)?;
        Ok(())
    })
    .unwrap();
    let mut hc = 100u32;
    let objs = group_objects(&d, &mut || {
        hc += 1;
        format!("{:X}", hc - 1)
    });
    let got: Vec<Value> = objs
        .iter()
        .map(|g| json!({"h": g.h, "name": g.name, "desc": g.desc, "unnamed": g.unnamed, "selectable": g.selectable, "handles": g.handles}))
        .collect();
    same(&Value::Array(got), &o["files"]["objects"], "groupObjects");
    let _: SpaceId = MODEL;
}
