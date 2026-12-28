//! text_para.rs (geom.js paragraph layout helpers, 0.17.0) against the JavaScript: `tests/data/text_para_oracle.json` came from
//! `node text_para_oracle.mjs <0.17.0 app dir> > data/text_para_oracle.json`.

use cc_cad_geom::text_para::*;
use serde_json::Value;

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn style(v: &Value) -> Option<ParaStyle> {
    let o = v.as_object()?;
    Some(ParaStyle {
        px: o.get("px").is_some_and(|x| x.as_f64() != Some(0.0)),
        pt: o.get("pt").and_then(Value::as_array).map(|a| a.iter().map(num).collect()),
        pi: o.get("pi").map_or(0.0, num),
        pl: o.get("pl").map_or(0.0, num),
        pq: o.get("pq").and_then(Value::as_str).unwrap_or("").to_string(),
        tr: o.get("tr").map_or(0.0, num),
    })
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()) || (a.is_nan() && b.is_nan()), "{what}: {a} vs {b}");
}
fn segs(t: &Value) -> Vec<Seg> {
    t["rich"]["segs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| Seg { text: g["text"].as_str().unwrap().to_string(), st: style(&g["st"]) })
        .collect()
}

#[test]
fn paragraph_helpers_match() {
    let w: Value = serde_json::from_str(include_str!("data/text_para_oracle.json")).unwrap();
    let sts = &w["sts"];
    for c in w["tabStop"].as_array().unwrap() {
        let st = style(&sts[c["st"].as_str().unwrap()]);
        close(tab_stop(num(&c["x"]), num(&c["h"]), st.as_ref()), num(&c["r"]), &format!("tabStop {c}"));
    }
    for c in w["tabStopNoSt"].as_array().unwrap() {
        close(tab_stop(num(&c["x"]), 2.5, None), num(&c["r"]), "tabStop none");
    }
    for c in w["paraUnit"].as_array().unwrap() {
        close(para_unit(style(&sts[c["st"].as_str().unwrap()]).as_ref(), 3.5), num(&c["r"]), "paraUnit");
    }
    let texts = &w["texts"];
    for c in w["indentAt"].as_array().unwrap() {
        let t = &texts[c["t"].as_str().unwrap()];
        let got = indent_at(t["s"].as_str().unwrap(), &segs(t), c["i"].as_u64().unwrap() as usize, num(&c["h"]));
        close(got, num(&c["r"]), &format!("indentAt {c}"));
    }
    for c in w["paraAligns"].as_array().unwrap() {
        let t = &texts[c["t"].as_str().unwrap()];
        let lines: Vec<String> = c["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        let got = para_aligns(&lines, t["s"].as_str().unwrap(), &segs(t));
        let got_v = got.map_or(Value::Null, |v| Value::Array(v.into_iter().map(|o| o.map_or(Value::Null, Value::String)).collect()));
        assert_eq!(got_v, c["r"], "paraAligns {c}");
    }
    let avg = num(&w["avg"]);
    for c in w["trackOf"].as_array().unwrap() {
        close(track_of(style(&sts[c["st"].as_str().unwrap()]).as_ref(), avg), num(&c["r"]), &format!("trackOf {c}"));
    }
    for c in w["shxTrack"].as_array().unwrap() {
        close(shx_track(style(&sts[c["st"].as_str().unwrap()]).as_ref()), num(&c["r"]), "shxTrack");
    }
    for c in w["lineLeft"].as_array().unwrap() {
        let lay = &w["lays"][c["lay"].as_u64().unwrap() as usize];
        let widths: Vec<f64> = lay["widths"].as_array().unwrap().iter().map(num).collect();
        let dx: Option<Vec<f64>> = lay.get("dx").and_then(Value::as_array).map(|a| a.iter().map(num).collect());
        let i = c["i"].as_u64().unwrap() as usize;
        let ww = if c["W"].is_null() { widths.get(i).copied().unwrap_or(0.0) } else { num(&c["W"]) };
        close(line_left(c["ha"].as_str().unwrap_or(""), ww, dx.as_deref(), i), num(&c["r"]), &format!("lineLeft {c}"));
    }
}
