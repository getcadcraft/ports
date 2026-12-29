//! cam-worker.js `camProgram` against the JS: `tests/cam_worker_oracle.mjs` ran the unchanged 0.17.0 module on the solids and studies
//! of the cam_program_a3 oracle (read from `tests/data/cam_program_a3*_oracle.json`), alone, with a pattern at more places, with two
//! sides, and on damaged studies, and saved the answer (moves and Z-map meshes summarised: counts and weighted sums). Numbers at 1e-9.
//!   node tests/cam_worker_oracle.mjs <app dir of PartCraft 0.17.0> tests/data/cam_worker_oracle.json

mod a2_common;
use a2_common::replay;
use cc_part::cam_sim::Mesh;
use cc_part::cam_worker::cam_program;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_worker_oracle.json");
const A: &str = include_str!("data/cam_program_a3_oracle.json");
const B: &str = include_str!("data/cam_program_a3b_oracle.json");

fn wsum(x: &[f64]) -> f64 {
    x.iter().enumerate().map(|(i, v)| v * ((i % 7) + 1) as f64).sum()
}
fn zsum(m: &Mesh) -> Value {
    let pos: Vec<f64> = m.positions.iter().map(|&x| f64::from(x)).collect();
    let idx: Vec<f64> = m.indices.iter().map(|&x| f64::from(x)).collect();
    let mut o = json!({"nPos": pos.len(), "nIdx": idx.len(), "sumPos": jv::num(wsum(&pos)), "sumIdx": jv::num(wsum(&idx))});
    if let Some(c) = &m.colors {
        let col: Vec<f64> = c.iter().map(|&x| f64::from(x)).collect();
        jv::set(&mut o, "nCol", json!(col.len()));
        jv::set(&mut o, "sumCol", jv::num(wsum(&col)));
    }
    o
}
fn moves(m: &Value) -> Value {
    let list = jv::arr(Some(m));
    let mut s = [0.0; 3];
    let mut f = 0.0;
    for (i, q) in list.iter().enumerate() {
        if let Some(p) = q.get("p").filter(|p| jv::truthy(Some(p))) {
            for (k, slot) in s.iter_mut().enumerate() {
                *slot += jv::as_num(jv::arr(Some(p)).get(k)).unwrap_or(f64::NAN)
                    * (1 + (list.iter().position(|x| std::ptr::eq(x, q)).unwrap_or(i) % 5)) as f64;
            }
        }
        f += if jv::truthy(q.get("f")) { jv::as_num(q.get("f")).unwrap_or(f64::NAN) } else { 0.0 };
    }
    json!({"n": list.len(), "first": list.iter().take(3).collect::<Vec<_>>(), "last": list[list.len().saturating_sub(2)..], "sum": [jv::num(s[0]), jv::num(s[1]), jv::num(s[2])], "f": jv::num(f)})
}

#[test]
fn cam_program_matches_the_js() {
    let a: Value = serde_json::from_str(A).unwrap_or(Value::Null);
    let b: Value = serde_json::from_str(B).unwrap_or(Value::Null);
    let a = a2_common::dec(&a);
    let b = a2_common::dec(&b);
    let (n, bad) = replay(DATA, &|f, i| {
        if f != "camProgram" {
            return Err(format!("unknown {f}"));
        }
        let cell = jv::as_num(i.get("cell")).unwrap_or(1.0);
        let (study, regen) = match i.get("name").and_then(Value::as_str) {
            Some(name) => {
                let in_b = jv::arr(b.get("cases")).iter().any(|c| jv::s(c, "name") == name);
                let src = if in_b { &b } else { &a };
                let mut st = jv::arr(src.get("cases"))
                    .iter()
                    .find(|c| jv::s(c, "name") == name)
                    .map(|c| c["study"].clone())
                    .ok_or("no such case")?;
                jv::set(&mut st, "tools", src["tools"].clone());
                if let Some(p) = i.get("pattern").filter(|p| !p.is_null()) {
                    if let Some(s) = st.get_mut("setup") {
                        jv::set(s, "pattern", p.clone());
                    }
                }
                (st, src["regen"].clone())
            }
            None => (i.get("study").cloned().unwrap_or(Value::Null), a["regen"].clone()),
        };
        let r = cam_program(&study, &regen, cell)?;
        let mut v = r.value;
        if let Some(ps) = v.get_mut("paths").and_then(Value::as_array_mut) {
            for p in ps {
                let m = moves(&p["moves"]);
                jv::set(p, "moves", m);
            }
        }
        jv::set(&mut v, "zmap", zsum(&r.zmap));
        if let Some(z) = &r.zmap_a {
            jv::set(&mut v, "zmapA", zsum(z));
        }
        Ok(v)
    });
    assert!(bad.is_empty(), "{} cases, {} wrong:\n{}", n, bad.len(), bad.join("\n"));
    assert!(n >= 38);
}
