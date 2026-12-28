//! pad-edit.js and apply-draft.js (0.17.0) against the modules run under Node. Expected values are the JavaScript's own:
//!   node pd_oracle.mjs > tests/data/pad_draft_oracle.json
//! (pad corners: own or pad elevation, set and cleared, levelled, side grades, corners inserted and removed with the side
//! settings following, the nearest side; drafts and pending copies: applied list, working copy, every edit mode against drafts,
//! pending and plain objects, commit, drop, rebase with and without an adjuster, split drafts, changed fields).
//! The file holds the inputs the script used.

mod oracle_util;
use cc_civil::apply_draft as ad;
use cc_civil::js::jnum;
use cc_civil::pad_edit as pe;
use oracle_util::assert_same;
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/pad_draft_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn jn(x: f64) -> Value {
    jnum(x)
}

#[test]
fn pads() {
    let o = oracle();
    let p = &o["pad"];
    let pads = list(&p["in"]["pads"]);
    let cz: Vec<Vec<Value>> = pads.iter().map(|pd| [0usize, 1, 2, 7].iter().map(|i| jn(pe::corner_z(pd, *i))).collect()).collect();
    assert_same(&p["cz"], &json!(cz), "corner z");
    assert_same(&p["has"], &json!(pads.iter().map(pe::has_corner_z).collect::<Vec<_>>()), "has corner z");
    let mut sets = Vec::new();
    for pd in [&pads[0], &pads[1], &pads[4], &pads[5]] {
        for (i, z) in [
            (0usize, json!(100.5)),
            (1, Value::Null),
            (3, json!(0)),
            (9, json!(1)),
            (0, json!("x")),
            (0, json!("$NaN")),
            (2, json!("undefined")),
        ] {
            sets.push(pe::set_corner_z(pd, i, &z));
        }
    }
    assert_same(&p["set"], &Value::Array(sets), "set corner z");
    assert_same(&p["level"], &json!([pe::level_pad(&pads[0]), pe::level_pad(&pads[1])]), "level");
    let grades: Vec<Vec<Value>> =
        pads[..4].iter().map(|pd| pe::edge_grades(pd).into_iter().map(|g| g.map_or(Value::Null, jn)).collect()).collect();
    assert_same(&p["grades"], &json!(grades), "edge grades");
    let mut ins = Vec::new();
    for pd in [&pads[0], &pads[1], &pads[2], &pads[3], &pads[4], &pads[5]] {
        for (k, u) in [
            (0.0, 0.5),
            (1.0, 0.25),
            (3.0, 0.5),
            (2.0, 0.999_999_999_999),
            (1.5, 0.5),
            (-1.0, 0.5),
            (9.0, 0.5),
            (0.0, 0.0),
            (0.0, 1.0),
            (0.0, 0.5),
        ] {
            ins.push(pe::insert_corner(pd, k, u));
        }
    }
    assert_same(&p["ins"], &Value::Array(ins), "insert corner");
    let mut rem = Vec::new();
    for pd in [&pads[0], &pads[1], &pads[2], &pads[3], &pads[4], &pads[5]] {
        for k in [Some(0usize), Some(1), Some(2), Some(3), Some(9), None] {
            rem.push(k.and_then(|k| pe::remove_corner(pd, k)).unwrap_or(Value::Null));
        }
    }
    assert_same(&p["rem"], &Value::Array(rem), "remove corner");
    let mut near = Vec::new();
    let one = json!({"pts": [{"x": 0, "y": 0}]});
    for pd in [&pads[0], &pads[1], &pads[3], &pads[4], &pads[5], &one] {
        for (x, y) in [(5.0, -2.0), (12.0, 5.0), (-1.0, -1.0), (5.0, 5.0), (0.0, 0.0)] {
            near.push(pe::nearest_side(pd, x, y).unwrap_or(Value::Null));
        }
    }
    assert_same(&p["near"], &Value::Array(near), "nearest side");
}

fn t(id: &str, extra: Value) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("name".into(), json!(format!("T{id}")));
    m.insert("surface".into(), json!("g"));
    m.insert("shapes".into(), json!([1, 2]));
    if let Some(e) = extra.as_object() {
        for (k, v) in e {
            m.insert(k.clone(), v.clone());
        }
    }
    Value::Object(m)
}
fn op(name: &str, w: &mut Value) {
    let Some(m) = w.as_object_mut() else { return };
    match name {
        "rename" => {
            m.insert("name".into(), json!("Renamed"));
        }
        "add" => {
            m.insert("extra".into(), json!({"a": [1, 2, {"b": 3}]}));
        }
        "del" => {
            m.shift_remove("surface");
        }
        "swap" => {
            m.insert("shapes".into(), json!([2, 1]));
        }
        "terrain" => {
            m.insert("terrain".into(), json!("x"));
            m.insert("clip".into(), json!(1));
        }
        _ => {}
    }
}

#[test]
fn drafts() {
    let o = oracle();
    let d = &o["draft"];
    let l = list(&d["in"]["list"]);
    let basic = json!([
        l.iter().map(|x| json!([ad::is_draft(x), ad::has_pend(x)])).collect::<Vec<_>>(),
        ad::pending_count(&l),
        ad::pending_count(&[]),
        ad::pending_count(&[]),
        ad::pending_count(&[t("z", json!({}))])
    ]);
    assert_same(&d["basic"], &basic, "basic");
    assert_same(
        &d["applied"],
        &json!([ad::applied(&l), ad::applied(&[t("a", json!({}))]), Value::Null, ad::applied(&[])]),
        "applied (a missing list has no Rust form: the JS hands null back)",
    );
    assert_same(&d["working"], &Value::Array(l.iter().map(ad::working).collect()), "working");
    let bases = [
        t("a", json!({})),
        t("b", json!({"draft": true})),
        t("c", json!({"pend": {"name": "new", "surface": "g", "shapes": [1, 2]}})),
        t("d", json!({"pend": {"name": "Td", "surface": "h"}, "flag": true})),
    ];
    let mut edits = Vec::new();
    for base in &bases {
        for auto in [false, true] {
            for name in ["rename", "same", "add", "del", "swap", "none", "terrain"] {
                let mut x = base.clone();
                ad::edit(&mut x, &mut |w| op(name, w), auto);
                edits.push(json!({"op": name, "auto": auto, "x": x}));
            }
        }
    }
    assert_same(&d["edit"], &Value::Array(edits), "edit");
    let commits: Vec<Value> = l
        .iter()
        .map(|x| {
            let mut y = x.clone();
            ad::commit(&mut y);
            y
        })
        .collect();
    assert_same(&d["commit"], &Value::Array(commits), "commit");
    let drops: Vec<Value> = l
        .iter()
        .map(|x| {
            let mut y = x.clone();
            ad::drop_pend(&mut y);
            y
        })
        .collect();
    assert_same(&d["drop"], &Value::Array(drops), "drop");
    assert_same(&d["snap"], &Value::Array(l.iter().map(ad::snap_body).collect()), "snap body");
    let mut rb = Vec::new();
    for base in [
        t("c", json!({"pend": {"name": "new", "surface": "g", "shapes": [1, 2]}})),
        t("d", json!({"pend": {"name": "Td", "surface": "h"}})),
        t("a", json!({})),
    ] {
        for mutn in ["rename", "pendkey", "del", "add", "revert"] {
            for adj in [false, true] {
                let mut x = base.clone();
                let before = ad::snap_body(&x);
                let pend = x.get("pend").cloned();
                if let Some(m) = x.as_object_mut() {
                    match mutn {
                        "rename" => {
                            m.insert("name".into(), json!("Changed"));
                        }
                        "pendkey" => {
                            m.insert(
                                "surface".into(),
                                pend.as_ref().map_or(json!("zz"), |p| p.get("surface").cloned().unwrap_or(Value::Null)),
                            );
                        }
                        "del" => {
                            m.shift_remove("surface");
                        }
                        "add" => {
                            m.insert("k".into(), json!([1]));
                        }
                        _ => {
                            if let Some(p) = &pend {
                                for k in ["name", "surface", "shapes"] {
                                    match p.get(k) {
                                        Some(v) => {
                                            m.insert(k.into(), v.clone());
                                        }
                                        None => {
                                            m.shift_remove(k);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let f = |_k: &str, v: Value, _x: &Value| match v {
                    Value::String(s) => Value::String(format!("{s}!")),
                    o => o,
                };
                ad::rebase(&mut x, &before, if adj { Some(&f) } else { None });
                rb.push(json!({"mut": mutn, "adj": adj, "x": x}));
            }
        }
    }
    assert_same(&d["rebase"], &Value::Array(rb), "rebase");
    let (k1, d1) = ad::split_drafts(&l);
    assert_same(&d["split"], &json!([{"keep": k1, "drafts": d1}, {"keep": [], "drafts": []}, {"keep": [], "drafts": []}]), "split");
    let mut all = l.clone();
    all.extend(list(&d["in"]["fieldsExtra"]));
    all.push(Value::Null);
    assert_same(&d["fields"], &json!(all.iter().map(ad::changed_fields).collect::<Vec<_>>()), "changed fields");
}
