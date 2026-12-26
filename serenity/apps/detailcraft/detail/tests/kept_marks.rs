//! `kept-marks.js` against the JS run under node. Oracle data: tests/data/kept_marks_oracle.json, made with `node km.mjs`
//! (a script that imports app/kept-marks.js and runs printOf, footingForm, claimKept on ten scenarios, keptFrom on six sheet
//! sets over one model, and cleanKept on 18 hostile records).

use cc_detail::kept_marks::*;
use serde_json::Value;
use std::collections::HashMap;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/kept_marks_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn strs(v: &Value) -> Vec<String> {
    list(v).iter().map(s).collect()
}
fn kept(v: &Value) -> Kept {
    Kept { id: s(&v["id"]), m: s(&v["m"]), p: v["p"].as_f64().unwrap_or(f64::NAN), s: s(&v["s"]), ids: strs(&v["ids"]) }
}

#[test]
fn prints_and_footing_forms() {
    let o = oracle();
    assert_eq!(list(&o["print"]).len(), 6);
    for r in list(&o["print"]) {
        assert_eq!(print_of(r["f"].as_str().unwrap_or("")), s(&r["v"]));
    }
    for r in list(&o["foot"]) {
        assert_eq!(footing_form(&r["f"]), s(&r["v"]));
    }
    assert_eq!(letters_of("12-AB345"), "AB");
    assert_eq!(letters_of("B7"), "B");
    assert_eq!(letters_of("3-"), "3-".trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches('-'));
}

#[test]
fn claims_match() {
    let o = oracle();
    let rows = list(&o["claim"]);
    assert_eq!(rows.len(), 10);
    for r in &rows {
        let sc = &r["sc"];
        let groups: Vec<KeptGroup> = list(&sc["groups"])
            .iter()
            .map(|g| KeptGroup {
                print: s(&g["print"]),
                ids: strs(&g["ids"]),
                phase: g["phase"].as_f64().unwrap_or(0.0),
                letters: s(&g["letters"]),
            })
            .collect();
        let ks: Vec<Kept> = list(&sc["kept"]).iter().map(kept).collect();
        let got = claim_kept(&groups, &ks, sc["kind"].as_str().unwrap_or(""), sc["phased"].as_bool().unwrap_or(false));
        let want: Vec<(usize, String)> = list(&r["marks"]).iter().map(|p| (p[0].as_u64().unwrap_or(99) as usize, s(&p[1]))).collect();
        assert_eq!(got.marks, want, "scenario {sc}");
        assert_eq!(got.taken.iter().cloned().collect::<Vec<_>>(), strs(&r["taken"]), "taken in {sc}");
    }
}

#[test]
fn kept_from_matches() {
    let o = oracle();
    let i = &o["fromIn"];
    let map = |v: &Value| -> HashMap<String, String> {
        v.as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), s(v))).collect()).unwrap_or_default()
    };
    let input = KeptInput {
        parts: list(&i["parts"])
            .iter()
            .map(|p| KeptRow { mark: s(&p["mark"]), phase: p["phase"].as_f64(), ids: strs(&p["ids"]) })
            .collect(),
        assemblies: list(&i["assemblies"])
            .iter()
            .map(|p| KeptAsm { mark: s(&p["mark"]), phase: p["phase"].as_f64(), ids: strs(&p["ids"]), members: strs(&p["members"]) })
            .collect(),
        forms: map(&i["forms"]),
        footing_mark: map(&i["footingMark"]),
        asm_mark: map(&i["asmMark"]),
        asm_of: map(&i["asmOf"]),
    };
    let feet: Vec<KeptFooting> =
        list(&i["feet"]).iter().map(|f| KeptFooting { id: s(&f["id"]), phase: f["phase"].as_f64(), rec: f.clone() }).collect();
    let rows = list(&o["from"]);
    assert_eq!(rows.len(), 6);
    for r in &rows {
        let sheets: Option<Vec<KeptSheet>> = r["sh"].as_array().map(|a| {
            a.iter()
                .map(|sh| KeptSheet {
                    prints: sh["prints"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default(),
                    places: list(&sh["field"]).iter().flat_map(|d| list(&d["places"])).map(|p| (s(&p["a"]), s(&p["b"]))).collect(),
                })
                .collect()
        });
        let got = kept_from(&input, &feet, sheets.as_deref());
        let want: Vec<Kept> = list(&r["v"]).iter().map(kept).collect();
        assert_eq!(got, want, "sheets {}", r["sh"]);
    }
}

#[test]
fn hostile_records_are_cleaned() {
    let o = oracle();
    let rows = list(&o["clean"]);
    assert_eq!(rows.len(), 18);
    for r in &rows {
        match (clean_kept(&r["x"]), &r["v"]) {
            (None, Value::Null) => {}
            (Some(g), w) if !w.is_null() => assert_eq!(g, kept(w), "record {}", r["x"]),
            (g, w) => panic!("{}: JS {w}, Rust {g:?}", r["x"]),
        }
    }
}
