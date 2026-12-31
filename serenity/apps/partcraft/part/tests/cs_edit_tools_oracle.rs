//! cs-edit-tools.js (0.17.0) against the JS: `node tests/oracle_js/cs_edit_tools.mjs <partcraft-0.17.0>/app > tests/data/cs_edit_tools_oracle.json`.
//! Folding of craft and lua scripts, the call the caret stands in, and the fold markers (made, found, stripped, expanded).

use cc_part::cs_edit_tools as ce;
use serde_json::Value;
use std::collections::HashMap;

const DATA: &str = include_str!("data/cs_edit_tools_oracle.json");

fn text_of(v: &Value) -> String {
    v.as_array().map(|a| a.iter().filter_map(|c| c.as_u64().and_then(|n| char::from_u32(n as u32))).collect()).unwrap_or_default()
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

#[test]
fn cs_edit_tools_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut folded = 0;
    for c in arr(&root["fold"]) {
        let p = c["p"].as_str().unwrap_or("");
        let lines: Vec<String> = p.split('\n').map(str::to_string).collect();
        let got = ce::fold_blocks(&lines, c["lang"].as_str().filter(|l| *l != "default").unwrap_or("craft"));
        let want: Vec<(u64, u64)> =
            arr(&c["r"]).iter().map(|f| (f["start"].as_u64().unwrap_or(0), f["end"].as_u64().unwrap_or(0))).collect();
        let have: Vec<(u64, u64)> = got.iter().map(|f| (f.start as u64, f.end as u64)).collect();
        assert_eq!(want, have, "fold {} {p:?}", c["lang"]);
        folded += want.len();
    }
    assert!(folded > 40, "{folded}");
    for c in arr(&root["sig"]) {
        let t = c["t"].as_str().unwrap_or("");
        let pos = c["pos"].as_u64().unwrap_or(0) as usize;
        let want = c["r"].get("name").and_then(Value::as_str).map(str::to_string);
        assert_eq!(want, ce::signature_at(t, pos), "signatureAt {t:?} {pos}");
    }
    for c in arr(&root["marker"]) {
        if let Some(id) = c.get("id") {
            let id = id.as_f64().unwrap_or(0.0) as u64;
            assert_eq!(text_of(&c["m"]), ce::fold_marker(id), "foldMarker {id}");
            let ms = ce::markers_in(&ce::fold_marker(id));
            assert_eq!((ms.len(), ms[0].id), (1, id as f64));
            assert_eq!(c["back"][0]["id"].as_f64(), Some(id as f64));
        } else {
            let t = text_of(&c["t"]);
            let got: Vec<(f64, u64, u64)> = ce::markers_in(&t).iter().map(|m| (m.id, m.at as u64, m.len as u64)).collect();
            let want: Vec<(f64, u64, u64)> = arr(&c["markers"])
                .iter()
                .map(|m| (m["id"].as_f64().unwrap_or(0.0), m["at"].as_u64().unwrap_or(0), m["len"].as_u64().unwrap_or(0)))
                .collect();
            assert_eq!(want, got, "markersIn {t:?}");
            assert_eq!(text_of(&c["strip"]), ce::strip_markers(&format!("{t}\u{200b}q")), "stripMarkers {t:?}");
        }
    }
    for c in arr(&root["expand"]) {
        let t = text_of(&c["t"]);
        let hidden: HashMap<u64, String> = arr(&c["hidden"]).iter().map(|e| (e[0].as_u64().unwrap_or(0), text_of(&e[1]))).collect();
        assert_eq!(text_of(&c["r"]), ce::expand_folds(&t, &hidden), "expandFolds {t:?}");
    }
}
