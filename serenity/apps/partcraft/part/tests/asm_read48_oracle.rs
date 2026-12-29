//! `readAssembly` of assembly.js (0.17.0, file version 48) and its four `last*Dropped` states against the JS: every case is replayed.
//! Regenerate: `for s in 0 1 2 3; do node tests/asm_read48_oracle.mjs <partcraft-0.17.0>/app $s > tests/data/asm_read48_${s}_oracle.json; done`.
//! Each file holds the fixture (`base`) and the cases as changes to it (`patch`); the first 160 keep the whole answer, the others a hash.

mod common;

use cc_part::asm;
use cc_part::jv;
use common::{close, plain, text_like};
use serde_json::{Value, json};

const DATA: [&str; 4] = [
    include_str!("data/asm_read48_0_oracle.json"),
    include_str!("data/asm_read48_1_oracle.json"),
    include_str!("data/asm_read48_2_oracle.json"),
    include_str!("data/asm_read48_3_oracle.json"),
];

fn canon(v: &Value, out: &mut String) {
    match v {
        Value::Number(n) => out.push_str(&cc_part::js::num_str(n.as_f64().unwrap_or(f64::NAN))),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canon(x, out);
            }
            out.push(']');
        }
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort_by(|a, b| cc_part::js::cmp16(a, b));
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).unwrap_or_default());
                out.push(':');
                canon(&o[*k], out);
            }
            out.push('}');
        }
        other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
    }
}

fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn set_at(v: &mut Value, path: &[Value], val: Value) {
    let Some((first, rest)) = path.split_first() else { return };
    let del = val.as_str() == Some("$del");
    match (first, v) {
        (Value::String(s), Value::Object(o)) => {
            if rest.is_empty() {
                if del {
                    o.remove(s);
                } else {
                    o.insert(s.clone(), val);
                }
            } else if let Some(x) = o.get_mut(s) {
                set_at(x, rest, val);
            }
        }
        (idx, Value::Array(a)) => {
            if let Some(slot) = a.get_mut(idx.as_u64().unwrap_or(0) as usize) {
                if rest.is_empty() {
                    *slot = val;
                } else {
                    set_at(slot, rest, val);
                }
            }
        }
        _ => {}
    }
}

fn apply(base: &Value, patch: &Value) -> Value {
    let mut v = base.clone();
    for step in jv::arr(Some(patch)) {
        set_at(&mut v, jv::arr(step.get(0)), step.get(1).cloned().unwrap_or(Value::Null));
    }
    v
}

fn spec_raw(base: &Value, spec: &Value) -> Value {
    let n = spec["n"].as_u64().unwrap_or(0) as usize;
    let part = base["parts"].as_object().and_then(|o| o.values().next()).cloned().unwrap_or(Value::Null);
    let pid = base["parts"].as_object().and_then(|o| o.keys().next()).cloned().unwrap_or_default();
    let place = base["instances"][0]["place"].clone();
    match spec["gen"].as_str().unwrap_or("") {
        "instances" => json!({"format": "partcraft-assembly", "version": 48, "parts": base["parts"],
            "instances": (1..=n).map(|k| json!({"id": format!("i{k}"), "part": pid, "place": place})).collect::<Vec<_>>(), "joints": []}),
        "joints" => json!({"format": "partcraft-assembly", "version": 48, "parts": base["parts"], "instances": [],
            "joints": (0..n).map(|_| json!({})).collect::<Vec<_>>()}),
        "parts_empty" => {
            json!({"format": "partcraft-assembly", "version": 48, "parts": (1..=n).map(|k| (format!("p{k}"), json!({}))).collect::<serde_json::Map<_, _>>(), "instances": [], "joints": []})
        }
        _ => {
            json!({"format": "partcraft-assembly", "version": 48, "parts": (1..=n).map(|k| (format!("p{k}"), part.clone())).collect::<serde_json::Map<_, _>>(), "instances": [], "joints": []})
        }
    }
}

#[test]
fn read_assembly_matches_the_js() {
    let (mut bad, mut missing, mut total, mut oks, mut hashed) = (Vec::<String>::new(), 0usize, 0usize, 0usize, 0usize);
    for (shard, data) in DATA.iter().enumerate() {
        let root: Value = serde_json::from_str(data).expect("oracle json");
        let base = &root["base"];
        for (n, c) in jv::arr(root.get("cases")).iter().enumerate() {
            total += 1;
            let tag = format!("{shard}/{n} {}", jv::s(c, "op"));
            let raw = if let Some(spec) = c.get("spec") {
                spec_raw(base, spec)
            } else if let Some(p) = c.get("patch") {
                apply(base, p)
            } else {
                match c.get("raw") {
                    Some(Value::String(s)) if s == "$undefined" => Value::Null,
                    Some(r) => r.clone(),
                    None => Value::Null,
                }
            };
            let mut k = 0.0f64;
            let mut rng = || {
                k += 1.0;
                (k * 0.0137 + 0.003) % 1.0
            };
            let got = asm::read_assembly_with(&raw, &mut rng);
            let out = &c["out"];
            if let Some(want) = out.get("err").and_then(Value::as_str) {
                match &got {
                    Err(g) if g == want || text_like(want, g) => {
                        if g != want {
                            missing += 1;
                        }
                    }
                    Err(g) => bad.push(format!("{tag}: error {want:?} != {g:?}")),
                    Ok(_) => bad.push(format!("{tag}: JS failed with {want:?}, Rust answered")),
                }
                continue;
            }
            let Ok(g) = got else {
                bad.push(format!("{tag}: JS answered, Rust failed with {:?}", got.err()));
                continue;
            };
            oks += 1;
            let dropped = json!([
                asm::last_saved_views_dropped(),
                asm::last_home_view_dropped(),
                asm::last_attach_dropped(),
                asm::last_layouts_dropped()
            ]);
            let want_d = out.get("dropped").or_else(|| out.get("d")).cloned().unwrap_or(Value::Null);
            close(&want_d, &dropped, &format!("{tag} dropped"), &mut bad);
            if let Some(h) = out.get("h").and_then(Value::as_str) {
                hashed += 1;
                let mut s = String::new();
                canon(&plain(&g), &mut s);
                if fnv(&s) != h {
                    bad.push(format!("{tag}: hash differs patch={} rust={s}", c.get("patch").map_or(String::new(), Value::to_string)));
                }
            } else {
                close(&out["ok"], &plain(&g), &tag, &mut bad);
            }
        }
    }
    assert!(oks > 3000 && hashed > 3000, "only {oks} accepted cases of {total} ({hashed} hashed)");
    assert!(
        bad.is_empty(),
        "{} of {total} cases differ ({missing} messages from catalog keys):\n{}",
        bad.len(),
        bad.iter().take(if std::env::var_os("CC_SHOW_ALL").is_some() { 100_000 } else { 40 }).cloned().collect::<Vec<_>>().join("\n")
    );
}
