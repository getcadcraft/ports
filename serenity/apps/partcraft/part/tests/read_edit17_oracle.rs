//! `read_part` against part.js (0.17.0) on the step types whose reader was the 0.5 one: linear and circular pattern (second direction,
//! extent, layers, rings, bounds, steps, skip, moved, bodies, faces), mirror (faces), fillet and chamfer (edge rule, corners, run,
//! section, second distance, keep, room), shell (face rule, walls), and the far side of a hole; hostile inputs too.
//! Expected values: tests/oracle_js/read_edit17_oracle.mjs run under node on the real 0.17.0 app (see its header).

mod common;
use cc_part::part;
use common::close;
use serde_json::{Value, json};

fn part_of(features: Vec<Value>, extra: &Value) -> Value {
    let mut p = json!({ "format": "partcraft", "version": 2, "name": "R", "units": "mm", "resolution": 32, "seq": 100, "rollback": null });
    if let (Some(po), Some(eo)) = (p.as_object_mut(), extra.as_object()) {
        for (k, v) in eo {
            po.insert(k.clone(), v.clone());
        }
    }
    p["features"] = Value::Array(features);
    p
}

#[test]
fn read_part_reads_patterns_rounds_mirror_and_shell_as_the_js_does() {
    let data: Value = serde_json::from_str(include_str!("data/read_edit17_oracle.json")).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let pres = data["pres"].as_object().expect("pres");
    for (k, pre) in pres {
        if let Err(e) = part::read_part(&part_of(pre.as_array().cloned().unwrap_or_default(), &Value::Null)) {
            bad.push(format!("prefix {k}: Rust error: {e}"));
        }
    }
    for c in data["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("");
        let mut fs = pres[c["pre"].as_str().unwrap_or("")].as_array().cloned().unwrap_or_default();
        fs.push(c["step"].clone());
        let got = part::read_part(&part_of(fs, &c["extra"]));
        match (c.get("ok"), got) {
            (Some(want), Ok(g)) => {
                let last = g["features"].as_array().and_then(|a| a.last()).cloned().unwrap_or(Value::Null);
                close(want, &last, name, &mut bad);
                close(&c["seq"], &g["seq"], &format!("{name} seq"), &mut bad);
            }
            (Some(_), Err(e)) => bad.push(format!("{name}: Rust error: {e}")),
            (None, Ok(_)) => bad.push(format!("{name}: the JS refused ({}) and Rust read it", c["err"])),
            (None, Err(e)) => {
                let want = c["err"].as_str().unwrap_or("");
                let said = c["errName"].as_str().map(|n| cc_part::i18n::t(want, &[("name", cc_part::i18n::F::from(n))]));
                // a refusal that carries the words of the problem under it: the JS (no catalog) answers the key alone
                let wrapped = ["model.file.in.its_bodies", "model.file.in.its_path", "model.surface.form_bad", "hardware.file.bad.plane"]
                    .contains(&want)
                    && e.starts_with("S: ");
                if e != want && said.as_deref() != Some(e.as_str()) && !wrapped {
                    bad.push(format!("{name}: error {e:?} != {want:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(60)]);
}
