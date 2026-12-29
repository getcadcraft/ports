// Oracle test for plan-dxf.js modelDxf: expected values come from the JavaScript
// (node tests/fp20b3_dxf_oracle.mjs tests/data/fp20b3_dxf_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use serde_json::{Value as J, json};
use sha2::{Digest, Sha256};

const DOC: &str = include_str!("data/fp20b3_dxf_oracle.json");

fn run(name: &str, a: &[J]) -> Option<J> {
    if name != "modelDxf" {
        return None;
    }
    Some(match cc_bim::plan_dxf::model_dxf(a.first()?) {
        Err(_) => json!({"$throws": true}),
        Ok((text, counts)) => {
            let lines: Vec<&str> = text.split("\r\n").collect();
            let sha: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
            let n = lines.len();
            json!({
                "len": text.encode_utf16().count(), "sha": sha, "counts": counts, "count": n,
                "head": lines.iter().take(40).collect::<Vec<_>>(),
                "tail": lines.iter().skip(n.saturating_sub(30)).collect::<Vec<_>>(),
            })
        }
    })
}

#[test]
fn fp20b3_model_dxf() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
