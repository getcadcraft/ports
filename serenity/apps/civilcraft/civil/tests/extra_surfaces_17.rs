//! extra-surfaces.js (0.17.0): the TIN cleaners with marked edges and the 'offset' / 'levels' origins, against the module run under Node.
//! Oracle: `node --import <loader for the vendored packages> scratch/xs_oracle.mjs > tests/data/extra_surfaces_17_oracle.json`
//! (hostile TINs and edge lists; the default name is a catalog key under Node and a sentence here: compared as "the default").
mod oracle_util;
use cc_civil::extra_surfaces::*;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn tin_cleaners_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/extra_surfaces_17_oracle.json")).unwrap_or(Value::Null);
    assert_same(&o["consts"], &json!([MAX_EXTRA, MAX_EXTRA_POINTS, MAX_TOTAL_POINTS]), "limits");
    let tins = list(&o["tins"]);
    for (i, t) in tins.iter().enumerate() {
        let inp = if t.is_null() { None } else { Some(t) };
        assert_same(&o["clean"][i], &clean_tin(inp, MAX_EXTRA_POINTS).unwrap_or(Value::Null), &format!("cleanTin {i}"));
        assert_same(&o["clean2"][i], &clean_tin(inp, 3).unwrap_or(Value::Null), &format!("cleanTin max 3 {i}"));
    }
    for r in list(&o["edges"]) {
        let l = if r[0].is_null() { None } else { Some(&r[0]) };
        assert_same(&r[2], &Value::Array(clean_edges(l, r[1].as_u64().unwrap_or(0) as usize)), &format!("cleanEdges {}", r[0]));
    }
    for r in list(&o["compact"]) {
        assert_same(&r[1], &compact_tin(&r[0]), &format!("compactTin {}", r[0]));
    }
    for r in list(&o["extra"]) {
        let mut n = 100;
        let l = if r[0].is_null() { None } else { Some(&r[0]) };
        let (items, dropped) = clean_extra_list(l, || {
            n += 1;
            format!("sf{n}")
        });
        let got = json!({ "items": items.iter().map(|(m, t)| json!({ "meta": m, "tin": t })).collect::<Vec<_>>(), "dropped": dropped });
        let mut want = r[1].clone();
        let mut got = got;
        // the default name: a catalog key under Node
        for v in [&mut want, &mut got] {
            if let Some(a) = v["items"].as_array_mut() {
                for it in a {
                    let nm = it["meta"]["name"].as_str().unwrap_or("");
                    if nm == "xs.name.default" || nm == cc_civil::i18n::t("xs.name.default", &[]) {
                        it["meta"]["name"] = json!("<default>");
                    }
                }
            }
        }
        assert_same(&want, &got, &format!("cleanExtraList {}", r[0].to_string().chars().take(60).collect::<String>()));
    }
}
