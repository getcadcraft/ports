//! titleBlock, sideTitle, sideRow, detailRefs and fieldWeld of drawings.js of 0.17.0 (`drawings_sheet17.rs`) against the JS under node: 138 cases, each on
//! a fresh sheet builder. Oracle: `DC_APP=<0.17.0 app folder> DC_TMP=<a scratch folder> node --import ./reg.mjs o_views17.mjs ../data/drawings_views17_oracle.json`,
//! run in tests/oracle_js, with `DC_EN=<0.17.0 app>/lang/en.json` and `DC_LANG_DIRS=<the en.json files of the Rust catalogs, joined by :>` so that a word the Rust catalog has compares as the word.

mod common;
use cc_detail::dim_adjust::ConnRef;
use cc_detail::dim_style::with_dims;
use cc_detail::drawings_sheet17::{PO, S17, Sheet17, detail_refs, field_weld, side_row, side_title, title_block};
use cc_detail::office::Office;
use cc_detail::sheet_units::set_sheet_units;
use common::{arr, deq, n};
use serde_json::{Value, json};

fn office(v: &Value) -> Office {
    Office {
        name: v["name"].as_str().unwrap_or("").to_string(),
        address: arr(&v["address"]).iter().map(|a| a.as_str().unwrap_or("").to_string()).collect(),
        drawn_by: v["drawnBy"].as_str().unwrap_or("").to_string(),
    }
}
fn nums(v: &Value) -> Vec<f64> {
    arr(v).iter().map(n).collect()
}
fn group_json(g: &cc_detail::dim_adjust::Group) -> Value {
    json!({ "view": g.view, "dir": g.dir, "from": g.from, "sig": g.sig, "i0": g.i0, "d0": g.d0, "i1": g.i1, "d1": g.d1, "conns": g.conns, "by": g.by.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>() })
}

#[test]
fn views_as_the_js_draws_them() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/drawings_views17_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(all.len(), 138);
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for (i, c) in all.iter().enumerate() {
        let what = c["what"].as_str().unwrap_or("").to_string();
        set_sheet_units(c["units"].as_str().unwrap_or("mm"));
        let mut s = S17::new(Sheet17::use_paper(c["paper"].as_str().unwrap_or("A3"), c["block"].as_str().unwrap_or("corner")));
        match what.as_str() {
            "titleBlock" => title_block(&mut s, &c["tb"], &office(&c["office"])),
            "sideTitle" => {
                let signer = c["ptb"]["drawnBy"].as_str().unwrap_or("");
                side_title(&mut s, &c["tb"], &arr(&c["log"]), c["hash"].as_str().unwrap_or(""), signer, &office(&c["office"]))
                    .expect("side block");
            }
            "sideRow" => {
                let (k, b) = (n(&c["k"]), n(&c["b"]));
                if let Some(u) = c["using"].as_array() {
                    let list: Vec<ConnRef> = u
                        .iter()
                        .map(|q| match q {
                            Value::Array(p) => ConnRef::At(n(&p[0]), p[1].as_str().unwrap_or("").to_string()),
                            q => ConnRef::Id(q.as_str().unwrap_or("").to_string()),
                        })
                        .collect();
                    s.track.using(&list);
                }
                let vals = nums(&c["vals"]);
                let run = |s: &mut S17| side_row(s, &vals, &|v| v * k + b, n(&c["line"]), n(&c["from"]), "v1");
                if c["dims"].is_null() {
                    run(&mut s);
                } else {
                    with_dims(&c["dims"], || run(&mut s));
                }
            }
            "detailRefs" => {
                let (k, b) = (n(&c["k"]), n(&c["b"]));
                for l in arr(&c["pre"]) {
                    s.p(arr(&l).iter().map(|q| [n(&q[0]), n(&q[1])]).collect(), PO::w(0.35));
                }
                let spots: Vec<Vec<[f64; 3]>> =
                    arr(&c["joints"]).iter().map(|j| arr(&j["spots"]).iter().map(|o| [n(&o[0]), n(&o[1]), n(&o[2])]).collect()).collect();
                detail_refs(&mut s, &|p| [p[0] * k + b, p[1] * k + b], n(&c["lo"]), n(&c["hi"]), &spots);
            }
            "fieldWeld" => {
                let both = if c["both"].is_null() { true } else { c["both"].as_bool().unwrap_or(true) };
                field_weld(&mut s, [n(&c["tip"][0]), n(&c["tip"][1])], n(&c["size"]), n(&c["dir"]), both);
            }
            other => panic!("case {other}"),
        }
        set_sheet_units("mm");
        let got = s.items_json();
        let want = arr(&c["items"]);
        assert_eq!(got.len(), want.len(), "case {i} {what}: items");
        for (j, (g, w)) in got.iter().zip(&want).enumerate() {
            deq(g, w, &format!("case {i} {what} item {j}"));
        }
        let taken: Vec<Value> = s.taken.iter().map(|b| json!({ "x0": b.x0, "x1": b.x1, "y0": b.y0, "y1": b.y1 })).collect();
        deq(&Value::Array(taken), &c["taken"], &format!("case {i} {what} taken"));
        let gs: Vec<Value> = s.track.groups.iter().map(group_json).collect();
        deq(&Value::Array(gs), &c["groups"], &format!("case {i} {what} groups"));
        deq(&json!(s.labels), &c["labels"], &format!("case {i} {what} labels"));
        *seen.entry(what).or_default() += got.len();
    }
    assert!(seen.len() == 5 && seen.values().all(|n| *n > 20), "{seen:?}");
}
