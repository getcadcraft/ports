// Oracle test for elev-marks.js: expected values come from the JavaScript
// (node tests/fp20b3_elev_marks_oracle.mjs tests/data/fp20b3_elev_marks_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
// The words of a mark are stand-ins on both sides (the oracle's markText / stepText / head fields are the closures below).
mod fp19f_common;
use cc_bim::anno_symbols::tag_words;
use cc_bim::elev_edit::{Frame, frame_of};
use cc_bim::elev_marks as m;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp20b3_elev_marks_oracle.json");

fn arr(v: &J) -> Vec<J> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn s(v: &J) -> &str {
    v.as_str().unwrap_or("")
}
fn fail(k: String) -> J {
    json!({"$throws": true, "key": k})
}
fn rows_of(v: &J) -> Vec<(String, String)> {
    arr(v).iter().map(|r| (s(&r[0]).to_string(), s(&r[1]).to_string())).collect()
}
fn written(rows: Vec<(String, String)>) -> J {
    if rows.is_empty() {
        return json!([]);
    }
    json!([{"pset": "CadCraft_ViewMarks", "rows": rows.iter().map(|(k, v)| json!([k, "IFCTEXT", v])).collect::<Vec<_>>()}])
}
fn lv() -> Vec<J> {
    json!([{"id": 1, "guid": "L1", "name": "Ground", "elevation": 0, "height": 3000}, {"id": 2, "guid": "L2", "name": "First", "elevation": 3200, "height": 2800},
           {"id": 3, "guid": "L3", "name": "Roof", "elevation": 6000, "height": 0}])
    .as_array()
    .cloned()
    .unwrap_or_default()
}
fn sec() -> Vec<J> {
    json!([{"guid": "A".repeat(22), "storey": 2, "a": [0, 2000], "b": [8000, 2000], "look": "left", "depth": 5000},
           {"guid": "B".repeat(22), "storey": 1, "a": [1000, 0], "b": [1000, 6000], "look": "right", "depth": 0}])
    .as_array()
    .cloned()
    .unwrap_or_default()
}
fn frame(k: &str) -> Option<Frame> {
    frame_of(k, &lv(), &sec(), &[])
}

// the stand-ins of the oracle
fn mark_text(mark: &J, fr: &J) -> String {
    let el = &fr["el"];
    let w = match el.get("mark").filter(|x| !x.is_null()).or_else(|| el.get("name")) {
        Some(J::String(t)) => t.clone(),
        _ => String::new(),
    };
    if w.is_empty() {
        return String::new();
    }
    let svc = if fr["svc"].is_null() { "" } else { "svc" };
    format!("{}|{}|{}|{}|{}", s(&fr["of"]), s(&mark["src"]), w, svc, fr["names"].as_object().map_or(0, |o| o.len()))
}
fn step_text(el: &J, mk: &J) -> String {
    format!(
        "S{}{}{}mm",
        el["k"],
        if mk["going"].as_bool().unwrap_or(false) { "g" } else { "" },
        if mk["rise"].as_bool().unwrap_or(false) { "r" } else { "" }
    )
}
fn head_fields(e: &J) -> Option<J> {
    if s(&e["of"]) != "door" {
        return None;
    }
    let el = &e["el"];
    let info = format!("second:{}", el.get("mark").map_or("undefined".to_string(), |x| x.as_str().map_or(x.to_string(), str::to_string)));
    Some(tag_words(el, &info, "mm"))
}

fn run(name: &str, a: &[J], refs: &J, w: &m::Words<'_>) -> Option<J> {
    let seen_of = |k: &J| arr(&refs[format!("seen:{}", &s(k)[..s(k).len().min(12)])]);
    Some(match name {
        "is3dView" => json!(m::is_3d_view(s(&a[0]))),
        "viewKindOf" => json!(m::view_kind_of(s(&a[0]))),
        "key3d" => json!(m::key3d(s(&a[0]))),
        "keyOfMarked" => json!(m::key_of_marked(&a[0])),
        "seenElements" => {
            let (Some(fr), true) = (a[0].as_str().and_then(frame), a[1].is_object()) else { return Some(json!([])) };
            let b = a[3].as_object().map(|o| [f(&o["x0"]), f(&o["x1"]), f(&o["y0"]), f(&o["y1"])]);
            json!(m::seen_elements(&fr, &a[1], &a[2], b))
        }
        "readViewMarks" => json!(m::view_marks_of(&rows_of(&refs["ROWS"]), a[0].as_str())),
        "sizeOf" => {
            let r = m::size_of(s(&a[0]), s(&a[1]), f(&a[2]));
            json!({"w": r.0, "h": r.1})
        }
        "defaultViewOffset" => json!(m::default_view_offset(&a[0], (f(&a[1]["w"]), f(&a[1]["h"])))),
        "ratioOf" => json!(m::ratio_of(Some(&a[0]))),
        "placeMarks" => json!(m::place_marks(w, &arr(&a[0]), &seen_of(&a[1]), if a[2].is_null() { None } else { Some(&a[2]) }, f(&a[3]))),
        "markAll" => {
            let seen = if s(&a[1]) == "empty" { vec![] } else { seen_of(&a[0]) };
            let marks = arr(&refs["MARKS"]);
            let ctx = &refs["CTX"];
            let key = s(&a[0]);
            let none: Vec<J> = vec![];
            let mut p = match s(&a[1]) {
                "more" => m::MarkAll::new(&seen, &marks, Some(ctx), key),
                _ => m::MarkAll::new(&seen, &none, Some(ctx), key),
            };
            match s(&a[1]) {
                "more" => {
                    p.kinds = m::MARK_OF.iter().map(|x| x.to_string()).collect();
                    p.shape = "hex";
                    p.wall_src = "type";
                    p.leader = false;
                    p.ratio = 50.0;
                    p.taken = vec![[0.0, 0.0, 400.0, 300.0]];
                    p.min_run = 300.0;
                }
                "keynote" => {
                    p.kinds = vec!["wall".into(), "duct".into(), "door".into()];
                    p.wall_src = "keynote";
                    p.shape = "bogus";
                    p.ratio = 200.0;
                }
                "tight" => {
                    p.kinds = vec!["door".into(), "window".into(), "wall".into(), "terminal".into()];
                    p.ratio = 1000.0;
                    p.taken = vec![[-1e6, -1e6, 1e6, 1e6]];
                }
                "empty" => p.key = "elevation:north",
                _ => {}
            }
            m::mark_all(w, &p)
        }
        "markLike" | "nudgeLike" => {
            let k = s(&a[0]);
            let ei = a[1].as_u64()? as usize;
            let pi = a[2].as_u64()? as usize;
            let marks_all = arr(&refs["MARKS"]);
            let marks: Vec<J> = if k == "elevation:north" {
                marks_all.iter().filter(|x| s(&x["view"]) == k).cloned().collect()
            } else {
                arr(&refs["PLACE_IN"])
            };
            let north = arr(&refs["NORTH"]);
            let example: J = match ei {
                0 => north[0].clone(),
                1 => north[1].clone(),
                2 => north[2].clone(),
                3 => marks_all.iter().find(|x| s(&x["of"]) == "step").cloned()?,
                4 => {
                    let mut e = north[0].clone();
                    e["offset"] = json!(["a", 1]);
                    e
                }
                5 => J::Null,
                _ => marks_all.iter().find(|x| s(&x["of"]) == "terminal" && s(&x["id"]) == "vmark-11").cloned()?,
            };
            let parts = match pi {
                0 => m::Parts::default(),
                1 => m::Parts { place: false, shape: false, ..m::Parts::default() },
                2 => m::Parts { text: false, leader: false, ..m::Parts::default() },
                _ => m::Parts { place: false, ..m::Parts::default() },
            };
            let scope = if pi >= 2 { "type" } else { "view" };
            let replace = pi == 1 || pi == 3;
            let ratio = if name == "nudgeLike" {
                1000.0
            } else if pi == 1 {
                50.0
            } else {
                100.0
            };
            let plan = m::mark_like(w, &seen_of(&a[0]), &marks, Some(&refs["CTX"]), &example, parts, scope, replace, ratio, k);
            if name == "markLike" {
                plan
            } else if plan.get("fixed").is_some() {
                m::nudge_like(&plan)
            } else {
                J::Null
            }
        }
        "numberPlan" => m::number_plan(w, &arr(&refs["PLACE_IN"]), &seen_of(&a[0]), s(&a[0]), s(&a[1]), s(&a[2]), 100.0),
        "stepSpec" => {
            let o = &a[1];
            let b = |k: &str| o[k].as_bool().unwrap_or(false);
            m::step_spec(
                w,
                &a[0],
                "section:AAAAAAAAAAAAAAAAAAAAAA",
                b("going"),
                b("rise"),
                b("num"),
                b("leader"),
                o["shape"].as_str().unwrap_or("none"),
                o["ratio"].as_f64().unwrap_or(100.0),
            )
        }
        "viewMarkNotes" => json!(m::view_mark_notes(&arr(&a[0]))),
        "boxOfMark" => json!(arr(&a[0]).iter().map(m::box_of_mark).collect::<Vec<_>>()),
        "saveViewMarks" | "applyViewMarks" => {
            let (list, gone): (Vec<J>, Vec<String>) = if name == "saveViewMarks" {
                (arr(&a[0]), vec![])
            } else {
                (arr(&a[0]), arr(&a[1]).iter().map(|x| s(x).to_string()).collect())
            };
            match m::apply_view_marks_rows(&rows_of(&refs["ROWS"]), &list, &gone) {
                Ok(r) => json!({"r": {"id": 1, "ids": []}, "rows": written(r)}),
                Err(k) => fail(k),
            }
        }
        "moveViewMarks" => {
            let mv: Vec<(String, [f64; 2])> =
                arr(&a[0]).iter().map(|x| (s(&x["id"]).to_string(), [f(&x["by"][0]), f(&x["by"][1])])).collect();
            match m::move_view_marks_rows(&rows_of(&refs["ROWS"]), &mv) {
                Ok(r) => json!({"r": {"id": 1, "ids": []}, "rows": written(r)}),
                Err(k) => fail(k),
            }
        }
        "removeViewMarks" => {
            let ids: Vec<String> = arr(&a[0]).iter().map(|x| s(x).to_string()).collect();
            match m::remove_view_marks_rows(&rows_of(&refs["ROWS"]), &ids) {
                Ok(r) => json!({"r": {"id": null, "ids": []}, "rows": written(r)}),
                Err(k) => fail(k),
            }
        }
        "carry3dMarks" => match m::carry_3d_marks_rows(&rows_of(&refs["ROWS"]), s(&a[0]), a[1].as_str()) {
            Ok(r) => json!({"n": r.len(), "rows": written(r)}),
            Err(k) => fail(k),
        },
        _ => return None,
    })
}

#[test]
fn fp20b3_elev_marks() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let refs = doc["refs"].clone();
    let words = m::Words { mark_text: &mark_text, step_text: &step_text, head_fields: &head_fields };
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let name = s(&c["fn"]);
        let a: Vec<J> = arr(&c["args"])
            .iter()
            .map(|x| match x.get("$ref").and_then(J::as_str) {
                Some(r) => refs[r].clone(),
                None => x.clone(),
            })
            .collect();
        match run(name, &a, &refs, &words) {
            None => bad.push(format!("case {i}: no Rust answer for {name}")),
            Some(got) => {
                ran += 1;
                if let Err(e) = fp19f_common::same(&c["out"], &got, &format!("{name}#{i}")) {
                    bad.push(e);
                }
            }
        }
    }
    assert!(ran > 500, "only {ran} cases ran");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
