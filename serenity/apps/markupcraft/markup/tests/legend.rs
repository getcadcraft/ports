//! `legend.js` (cleanLegendFilter, leftOut, legendKinds, legendRows with a filter, rowsKey) against the JS run under node.
//! Oracle data: tests/data/legend_oracle.json, made with `node lg.mjs > legend_oracle.json` (a script that imports app/legend.js
//! and runs it on 19 markups on two sheets (colors, layers, counts, locked, legend / foreign / space ones, subjects that differ
//! in case and accents) with 15 filters (hostile ones too), two name functions, both scopes and three sheets).

use cc_markup::json::markup_from_value;
use cc_markup::model::Markup;
use cc_markup::spaces::*;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/legend_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn names(i: u64) -> Box<dyn Fn(&Markup) -> String> {
    if i == 0 { Box::new(|m: &Markup| m.kind.clone()) } else { Box::new(|m: &Markup| format!("N:{}", m.kind.to_uppercase())) }
}
fn filter_of(v: &Value) -> Option<LegendFilter> {
    if v == "@undef" { None } else { clean_legend_filter(v) }
}

#[test]
fn filters_are_cleaned() {
    let o = oracle();
    for r in &list(&o["clean"]) {
        let got = if r["f"] == "@undef" { None } else { clean_legend_filter(&r["f"]) };
        match (&r["v"], got) {
            (Value::String(s), g) if s == "@undef" => assert!(g.is_none(), "{}", r["f"]),
            (v, Some(g)) => {
                let strs = |k: &str| list(&v[k]).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
                assert_eq!(g.types, strs("types"), "types of {}", r["f"]);
                assert_eq!(g.layers, strs("layers"), "layers of {}", r["f"]);
                assert_eq!(g.text, v["text"].as_str().unwrap_or(""), "text of {}", r["f"]);
            }
            (v, None) => panic!("expected {v} for {}", r["f"]),
        }
    }
}

#[test]
fn rows_kinds_and_keys() {
    let o = oracle();
    let ms: Vec<Markup> = list(&o["ms"]).iter().map(markup_from_value).collect();
    let refs: Vec<&Markup> = ms.iter().collect();
    let filters: Vec<Option<LegendFilter>> = list(&o["clean"]).iter().map(|r| filter_of(&r["v"])).collect();
    for r in &list(&o["kinds"]) {
        let name = names(r["ni"].as_u64().unwrap_or(0));
        let got = legend_kinds(&refs, r["sheet"].as_str(), r["scope"].as_str().unwrap_or(""), &*name);
        let want_t = list(&r["v"]["types"]);
        assert_eq!(got.types.len(), want_t.len(), "kinds {r}");
        for (g, w) in got.types.iter().zip(&want_t) {
            assert_eq!(
                (g.0.as_str(), g.1.as_str(), g.2),
                (w["type"].as_str().unwrap_or(""), w["name"].as_str().unwrap_or(""), w["n"].as_f64().unwrap_or(-1.0))
            );
        }
        let want_l = list(&r["v"]["layers"]);
        assert_eq!(got.layers.len(), want_l.len(), "layers {r}");
        for (g, w) in got.layers.iter().zip(&want_l) {
            assert_eq!((g.0.as_str(), g.1), (w["layer"].as_str().unwrap_or(""), w["n"].as_f64().unwrap_or(-1.0)));
        }
    }
    let rows = list(&o["rows"]);
    assert_eq!(rows.len(), 2 * 2 * 3 * 15);
    for r in &rows {
        let name = names(r["ni"].as_u64().unwrap_or(0));
        let f = filters.get(r["fi"].as_u64().unwrap_or(0) as usize).cloned().flatten();
        let got = legend_rows_filtered(&refs, r["sheet"].as_str(), r["scope"].as_str().unwrap_or(""), &*name, f.as_ref());
        let want = list(&r["rows"]);
        assert_eq!(got.len(), want.len(), "rows {} {} {} {}", r["ni"], r["scope"], r["sheet"], r["fi"]);
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(
                (g.label.as_str(), g.color.as_str(), g.kind.as_str(), g.n),
                (
                    w["label"].as_str().unwrap_or(""),
                    w["color"].as_str().unwrap_or(""),
                    w["type"].as_str().unwrap_or(""),
                    w["n"].as_f64().unwrap_or(-1.0)
                )
            );
        }
        assert_eq!(rows_key(&got), r["key"].as_str().unwrap_or(""));
    }
}

#[test]
fn what_a_filter_leaves_out() {
    let o = oracle();
    let ms: Vec<Markup> = list(&o["ms"]).iter().map(markup_from_value).collect();
    let name = names(0);
    let filters: Vec<Option<LegendFilter>> = list(&o["clean"]).iter().map(|r| filter_of(&r["v"])).collect();
    for r in &list(&o["out"]) {
        let f = filters.get(r["fi"].as_u64().unwrap_or(0) as usize).cloned().flatten();
        for (m, w) in ms.iter().zip(list(&r["v"])) {
            // the JS answer is "this markup shows up as a row"; a locked / legend / foreign / space one never does
            let skipped = matches!(m.kind.as_str(), "legend" | "foreign" | "space") || m.locked;
            let shows = !skipped && !left_out(m, f.as_ref(), &*name);
            assert_eq!(shows, w[1].as_bool().unwrap_or(false), "markup {} under filter {}", m.id, r["fi"]);
        }
    }
}
