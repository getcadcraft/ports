//! roadstd/roadstd.js (0.17.0) against the module run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs rs_oracle.mjs > tests/data/roadstd_oracle.json` (the standards,
//! every cited value, the cross-fall and transition laws at many radii, and 3 alignments x every category x both unit factors).
mod oracle_util;
use cc_civil::roadstd::*;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/roadstd_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn the_standards_and_their_citations_match_the_javascript() {
    let o = oracle();
    let ids: Vec<Value> = standards().iter().map(|s| s["id"].clone()).collect();
    assert_same(&o["ids"], &json!(ids), "ids");
    assert_same(&o["countries"], &json!(countries()), "countries");
    for (id, want) in o["byId"].as_object().cloned().unwrap_or_default() {
        assert_eq!(standard_by_id(&id).is_some(), want.as_bool().unwrap_or(false), "byId {id}");
    }
    let st: Vec<Value> = standards().iter().map(status_of).collect();
    assert_same(&o["status"], &json!(st), "status");
    assert_same(&o["statusNull"], &status_of(&Value::Null), "status of nothing");
    // listValues for every standard
    for s in standards() {
        assert_same(&o["values"][s["id"].as_str().unwrap_or("")], &json!(list_values(s)), "listValues");
    }
    // valueCitation / citeText: replay in the order the oracle wrote them
    let mut it = o["cite"].as_array().cloned().unwrap_or_default().into_iter();
    for s in standards() {
        for c in s["categories"].as_array().cloned().unwrap_or_default() {
            let vals = [
                c["rm"].clone(),
                c["rn"].clone(),
                c["grade"].clone(),
                c["crest"]["min"].clone(),
                json!({ "ref": "zzz" }),
                Value::Null,
                json!({}),
            ];
            for v in vals {
                let want = it.next().unwrap_or(Value::Null);
                let got = value_citation(s, &v);
                match want.get("c") {
                    Some(w) if !w.is_null() => assert_same(w, &got.unwrap_or(Value::Null), "citation"),
                    _ => assert!(got.is_none(), "no citation for {v}"),
                }
            }
            let want = it.next().unwrap_or(Value::Null);
            let text = cite_text(value_citation(s, &c["rm"]).as_ref());
            assert_eq!(want["t"][0].as_str().unwrap_or("?"), text, "citeText");
            assert_eq!(want["t"][1].as_str().unwrap_or("?"), cite_text(None), "citeText of nothing");
        }
    }
}

#[test]
fn the_crossfall_and_transition_laws_match_the_javascript() {
    let o = oracle();
    for row in o["crossfall"].as_array().cloned().unwrap_or_default() {
        let s = standard_by_id(row["id"].as_str().unwrap_or("")).cloned().unwrap_or(Value::Null);
        let c = category_of(&s, row["cat"].as_str().unwrap_or("")).cloned().unwrap_or(Value::Null);
        let r: f64 = match row["r"].as_str().unwrap_or("NaN") {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            t => t.parse().unwrap_or(f64::NAN),
        };
        let what = format!("{} {} R={}", row["id"], row["cat"], row["r"]);
        assert_same(&row["cf"], &json!(crossfall(&s, &c, r)), &format!("crossfall {what}"));
        assert_same(&row["tl"], &json!(min_transition_length(&s, &c, r)), &format!("transition {what}"));
    }
    let ict = standard_by_id("ictaal-2015").cloned().unwrap_or(Value::Null);
    let unit = json!({ "superelev": { "kind": "x", "normal": { "v": 1 } }, "rn": { "v": 1 }, "rm": { "v": 1 } });
    let nulls = [
        crossfall(&Value::Null, &Value::Null, 100.0),
        crossfall(&Value::Null, &json!({}), 100.0),
        min_transition_length(&Value::Null, &json!({}), 100.0),
        crossfall(&ict, &unit, 5.0),
    ];
    assert_same(&o["cfNull"], &json!(nulls), "nulls");
}

fn els(n: &str) -> Vec<Value> {
    let el = |t: &str, o: Value| {
        let mut v = o;
        v["type"] = json!(t);
        v
    };
    match n {
        "e1" => vec![
            el("line", json!({ "len": 120, "sta": 0 })),
            el("spiral", json!({ "len": 30, "io": "in", "tr": "clothoid", "sta": 120 })),
            el("arc", json!({ "r": 450, "len": 90, "ccw": true, "sta": 150 })),
            el("spiral", json!({ "len": 30, "io": "out", "tr": "cubic", "sta": 240 })),
            el("line", json!({ "len": 80, "sta": 270 })),
            el("arc", json!({ "r": 300, "len": 60, "ccw": true, "sta": 350 })),
            el("line", json!({ "len": 40, "sta": 410 })),
            el("arc", json!({ "r": 250, "len": 60, "ccw": false, "sta": 450 })),
            el("arc", json!({ "r": 90, "len": 40, "ccw": false, "sta": 510 })),
            el("spiral", json!({ "len": 10, "io": "cs", "tr": "clothoid", "sta": 550 })),
        ],
        "e2" => vec![
            el("arc", json!({ "r": 1500, "len": 100, "ccw": true, "sta": 0 })),
            el("line", json!({ "len": 150, "sta": 100 })),
            el("arc", json!({ "r": 700, "len": 100, "ccw": true, "sta": 250 })),
        ],
        _ => vec![
            el("arc", json!({ "r": 500, "len": 100, "ccw": true, "sta": 0 })),
            el("spiral", json!({ "len": 20, "io": "in", "sta": 100 })),
            el("line", json!({ "len": 50, "sta": 120 })),
            el("arc", json!({ "r": 500, "len": 100, "ccw": false, "sta": 170 })),
            el("curve", json!({ "len": 5, "sta": 270 })),
            el("arc", json!({ "r": 480, "len": 20, "ccw": false, "sta": 275 })),
        ],
    }
}

#[test]
fn the_alignment_checks_match_the_javascript() {
    let o = oracle();
    let curves = vec![
        json!({ "kind": "crest", "L": 200, "g1": 0.03, "g2": -0.02, "pvi": 100, "i": 0 }),
        json!({ "kind": "sag", "L": 150, "g1": -0.02, "g2": 0.03, "pvi": 300, "i": 1 }),
        json!({ "kind": "sag", "R": 3000, "g1": 0.01, "g2": 0.012, "pvi": 400, "i": 2 }),
        json!({ "kind": "crest", "circ": true, "R": 8000, "pvi": 500, "i": 3 }),
        json!({ "kind": "crest", "L": 100, "g1": 0.01, "g2": 0.01, "pvi": 600, "i": 4 }),
        json!({ "kind": "sag", "L": 400, "g1": -0.01, "g2": 0.02, "pvi": 700, "i": 5 }),
    ];
    let grades = vec![
        json!({ "from": 0, "to": 100, "g": 0.03 }),
        json!({ "from": 100, "to": 300, "g": -0.07 }),
        json!({ "from": 300, "to": 400, "g": 0.0499 }),
        json!({ "from": 400.4, "to": 500, "g": -0.06 }),
    ];
    let mut total = 0;
    for c in o["checks"].as_array().cloned().unwrap_or_default() {
        let sid = c["std"].as_str().unwrap_or("");
        let what = format!("{} {} {} x{}", c["std"], c["cat"], c["e"], c["toM"]);
        let got = match sid {
            "none" => check_alignment(&Value::Null, &Value::Null, &[], &[], &[], 1.0),
            "ict" => {
                let ict = standard_by_id("ictaal-2015").cloned().unwrap_or(Value::Null);
                if c["cat"] == "zz" {
                    check_alignment(&ict, &json!("zz"), &els("e1"), &[], &[], 1.0)
                } else {
                    let cat = ict["categories"][2].clone();
                    check_alignment(&ict, &cat, &els("e1"), &curves, &grades, 1.0)
                }
            }
            _ => {
                let s = standard_by_id(sid).cloned().unwrap_or(Value::Null);
                check_alignment(
                    &s,
                    &json!(c["cat"]),
                    &els(c["e"].as_str().unwrap_or("e1")),
                    &curves,
                    &grades,
                    c["toM"].as_f64().unwrap_or(1.0),
                )
            }
        };
        total += got.len();
        assert_same(&c["f"], &json!(got), &what);
    }
    assert!(total > 500, "the oracle holds many findings: {total}");
}
