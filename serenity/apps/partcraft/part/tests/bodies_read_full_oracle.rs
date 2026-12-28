//! `readBodies` of bodies.js (0.17.0) with the readers it uses, against the JS: every case is replayed. Regenerate the eight data files with
//! `for s in 0 1 2 3 4 5 6 7; do node tests/bodies_read_full_oracle.mjs <partcraft-0.17.0>/app $s > tests/data/bodies_read_full_${s}_oracle.json; done`.

mod common;

use cc_part::jv;
use cc_part::readers::{Ctx, read_bodies};
use common::{close, compare, plain};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DATA: [&str; 8] = [
    include_str!("data/bodies_read_full_0_oracle.json"),
    include_str!("data/bodies_read_full_1_oracle.json"),
    include_str!("data/bodies_read_full_2_oracle.json"),
    include_str!("data/bodies_read_full_3_oracle.json"),
    include_str!("data/bodies_read_full_4_oracle.json"),
    include_str!("data/bodies_read_full_5_oracle.json"),
    include_str!("data/bodies_read_full_6_oracle.json"),
    include_str!("data/bodies_read_full_7_oracle.json"),
];

#[test]
fn read_bodies_matches_the_js() {
    let ids: HashSet<String> = (1..=7).map(|i| format!("f{i}")).collect();
    let types: HashMap<String, String> =
        [("f1", "sketch"), ("f2", "extrude"), ("f3", "sketch"), ("f4", "point"), ("f5", "plane"), ("f6", "axis"), ("f7", "sketch3d")]
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
    let ctx = Ctx { ids: &ids, types: &types, any_id: false };
    let (mut bad, mut missing, mut total, mut oks) = (Vec::new(), 0usize, 0usize, 0usize);
    let mut keys: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (shard, data) in DATA.iter().enumerate() {
        let root: Value = serde_json::from_str(data).expect("oracle json");
        for (n, c) in jv::arr(root.get("cases")).iter().enumerate() {
            total += 1;
            let op = jv::s(c, "op");
            let f = &c["args"]["f"];
            let name = jv::s(&c["args"], "name");
            let mut g = json!({"name": name});
            let got = read_bodies(f, &mut g, &ctx);
            let tag = format!("{shard}/{n}");
            let out = &c["out"];
            if out.get("ok").is_some() {
                oks += 1;
            }
            if let Err(e) = &got
                && !e.contains(' ')
            {
                keys.insert(e.clone());
            }
            let as_value = got.map(|h| json!({"handled": h, "g": g.clone()}));
            compare(n, &format!("{tag} {op}"), &out_for_compare(out), as_value, &mut bad, &mut missing);
            if out.get("err").is_some() {
                close(&out["g"], &plain(&g), &format!("#{tag} {op} partial g"), &mut bad);
            }
        }
    }
    assert!(oks > 1000, "only {oks} accepted cases of {total}");
    assert!(bad.is_empty(), "{} of {total} cases differ:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
    // the catalogs of the Rust side lack these four keys of lang/en.json (reported, assets/ is not edited here): the message is the key
    let lacking: Vec<&str> = keys.iter().map(String::as_str).collect();
    assert_eq!(
        lacking,
        ["model.file.bad.its_draft", "model.file.bad.the_split_connector", "model.file.bad.the_split_pieces", "model.file.in.its_match"],
        "{missing} messages differ in their text"
    );
}

fn out_for_compare(out: &Value) -> Value {
    match out.get("ok") {
        Some(_) => out.clone(),
        None => json!({"err": out["err"]}),
    }
}
