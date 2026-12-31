//! `read_part` against part.js (0.17.0) `readPart` on the 0.17 steps it gained: Generated, Structural member, a configuration row's
//! `off`, an extrude's normal / points direction. Expected values: tests/oracle_js/read_part17_oracle.mjs run under node on the
//! real 0.17.0 app (see its header); an error is compared as the same words.

mod common;
use cc_part::part;
use common::close;
use serde_json::Value;

#[test]
fn read_part_reads_the_0_17_steps_as_the_js_does() {
    let data: Value = serde_json::from_str(include_str!("data/read_part17_oracle.json")).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    for c in data["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("");
        let got = part::read_part(&c["raw"]);
        match (c.get("ok"), got) {
            (Some(want), Ok(g)) => close(want, &g, name, &mut bad),
            (Some(_), Err(e)) => bad.push(format!("{name}: Rust error: {e}")),
            (None, Ok(_)) => bad.push(format!("{name}: the JS refused ({}) and Rust read it", c["err"])),
            (None, Err(e)) => {
                let want = c["err"].as_str().unwrap_or("");
                // the JS ran without a catalog for some keys: it answers the key, which the Rust catalog turns into the words
                let said = c["errName"].as_str().map(|n| cc_part::i18n::t(want, &[("name", cc_part::i18n::F::from(n))]));
                if e != want && said.as_deref() != Some(e.as_str()) {
                    bad.push(format!("{name}: error {e:?} != {want:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(20)]);
}
