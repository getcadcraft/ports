//! JS-oracle tests for `cc_m3d::ids_mc` and `cc_m3d::history_ids` (ids-mc.js and history/ids.js at modelcraft-v0.16.0,
//! Node, `crypto` replaced by a fixed generator the test repeats): `takeIdBlock` on a loaded model, `fileIds`,
//! `olderCopy` on a model with tag-space ids and on seven hostile files, and `openBlock`, `savedCounter`, `nextNumber`,
//! `idNumber`, `idNumbers` and `narrowIds` on their own. Oracle: `node ids.mjs > data/ids_mc_oracle.json`.

mod m4common;
use cc_m3d::Model;
use cc_m3d::history_ids::*;
use cc_m3d::ids_mc::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/ids_mc_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// `seed = (Math.imul(seed, 1103515245) + 12345) >>> 0`, as the oracle's generator.
struct Lcg(u32);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12345);
        f64::from(self.0)
    }
}

#[test]
fn take_and_file() {
    let o = oracle(ORACLE);
    let mut g = Lcg(12345);
    let seq: Vec<f64> = (0..8).map(|_| g.next()).collect();
    same(&json!(seq), &o["seq"], "generator");
    let mut m = Model::new();
    m.load(&o["model"], false).expect("loads");
    let mut holder = IdBlocks::default();
    let mut g = Lcg(12345);
    let next = take_id_block(&mut m, &mut holder, &mut || g.next()).expect("takes");
    same(&json!(next), &o["take"]["next"], "takeIdBlock result");
    same(&json!(m.next_id), &o["take"]["nextId"], "nextId");
    let defs: Vec<Value> = m.defs.values().map(|d| json!([d.id, d.next])).collect();
    same(&Value::Array(defs), &o["take"]["defs"], "def counters");
    let mut j = o["fileIdsIn"].clone();
    file_ids(&holder, &mut j);
    same(&j, &o["fileIds"], "fileIds");
    // a counter this session did use is written as it is
    let mut j2 = o["fileIdsIn"].clone();
    j2["nextId"] = json!(m.next_id + 1.0);
    file_ids(&holder, &mut j2);
    same(&j2["nextId"], &json!(m.next_id + 1.0), "used counter");
}

#[test]
fn older() {
    let o = oracle(ORACLE);
    let first = older_copy(&o["big"]).expect("older");
    same(&first, &o["older"][0], "olderCopy of a tag-space file");
    for (i, h) in list(&o["hostile"]).iter().enumerate() {
        let want = &o["older"][i + 1];
        match older_copy(h) {
            Ok(v) => same(&v, want, &format!("olderCopy hostile {i}")),
            Err(e) => assert_eq!(want["error"], json!(e), "hostile {i}"),
        }
    }
}

#[test]
fn history() {
    let o = oracle(ORACLE);
    let mut g = Lcg(777);
    for r in list(&o["hist"]["open"]) {
        let c = r[0].as_f64().unwrap_or(f64::NAN);
        let used: Vec<f64> = list(&r[1]).iter().filter_map(Value::as_f64).collect();
        let (last, key) = (r[2] == json!(true), r[3].as_str().unwrap_or(""));
        let mut h = IdBlocks::default();
        let raised = open_block(Some(&mut h), key, c, &used, last, &mut || g.next()).expect("opens");
        same(&json!(raised), &r[4], "openBlock");
        let b = block_of_key(&h, key).expect("block");
        let mut tags = b.used.clone();
        tags.sort_by(|a, b| a.total_cmp(b));
        tags.dedup(); // the JS keeps a Set
        same(&json!({"base": b.base, "raised": b.raised, "tag": b.tag, "used": tags}), &r[5], "block");
        same(
            &json!([saved_counter(Some(&h), key, raised), saved_counter(Some(&h), key, raised + 1.0), saved_counter(Some(&h), key, c)]),
            &json!([r[6], r[7], r[8]]),
            "savedCounter",
        );
    }
    let mut g = Lcg(99);
    for r in list(&o["hist"]["next"]) {
        let n = r[0].as_f64().unwrap_or(0.0);
        same(&json!(next_number(n, None, "", &mut || g.next()).expect("next")), &r[1], &format!("nextNumber {n}"));
    }
    for r in list(&o["hist"]["idNumber"]) {
        let s = match &r[0] {
            Value::String(s) => s.clone(),
            _ => String::new(),
        };
        // a number or null is read as its text in the JS: 12 -> 12, null -> 'null' -> 0
        let want = r[1].as_f64().unwrap_or(0.0);
        let got = if r[0].is_number() {
            id_number(&r[0].to_string())
        } else if r[0].is_null() {
            id_number("null")
        } else {
            id_number(&s)
        };
        same(&json!(got), &json!(want), &format!("idNumber {}", r[0]));
    }
    let obj = json!({"id": "m5", "a": [{"id": "d7", "points": {"id": "z9"}}, {"id": 12}, {"id": "x"}], "b": {"id": 3.5}});
    same(&json!(id_numbers(&obj, true)), &o["hist"]["idNumbers"], "idNumbers numeric");
    same(&json!(id_numbers(&json!({"id": "m5", "a": [{"id": 12}]}), false)), &o["hist"]["idNumbersPlain"], "idNumbers");
    let cases: Vec<(Value, Option<Vec<f64>>, f64, bool)> = vec![
        (
            json!({"a": "m4503599627370497", "b": [4503599627370497u64, 5], "c": {"k4503599627370498": "x4503599627370497y"}}),
            None,
            999_999_999.0,
            true,
        ),
        (json!({"a": "m4503599627370497"}), None, 999_999_999.0, false),
        (json!({"id": "m4503599627370499", "n": "f4503599627370498.face@f12#2"}), None, 999_999_999.0, false),
        (json!({"a": 5}), Some(vec![5.0, 6.0, 7.0]), 3.0, false),
        (json!({"a": 1}), Some(vec![]), 999_999_999.0, false),
    ];
    for (i, (v, ids, limit, numeric)) in cases.iter().enumerate() {
        let want = &o["hist"]["narrow"][i];
        match narrow_ids(v, ids.as_deref(), *limit, *numeric) {
            Ok(r) => same(
                &json!({"obj": r.obj, "map": r.map.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(), "floor": r.floor}),
                want,
                &format!("narrowIds {i}"),
            ),
            Err(e) => assert_eq!(want["error"], json!(e), "narrowIds {i}"),
        }
    }
}
