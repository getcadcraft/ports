//! JS-oracle tests for `cc_m3d_tools::entourage` (entourage.js at modelcraft-v0.16.0, Node, which has no imports): all 22
//! items' parts (name, colour, alpha, and for positions and indices the count, sum, position-weighted sum and first and
//! last nine numbers), `merged`, `partsText` and `readPartsText` on 37 hostile texts (alpha forms, repeated spaces, tabs,
//! non-ASCII digits and spaces, overlap, 64 and 65 ranges, 2001 characters).
//! Oracle: `node entourage.mjs > data/entourage_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d_tools::entourage::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/entourage_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn sums(a: &[f64]) -> Value {
    let (mut s, mut w) = (0.0, 0.0);
    for (i, v) in a.iter().enumerate() {
        s += v;
        w += (i as f64 + 1.0) * v;
    }
    let k = a.len();
    json!({"n": k, "s": s, "w": w, "first": a[..k.min(9)].to_vec(), "last": a[k.saturating_sub(9)..].to_vec()})
}
fn ranges_json(r: &[Range]) -> Value {
    json!(r.iter().map(|x| json!({"from": x.from, "to": x.to, "color": x.color, "alpha": x.alpha})).collect::<Vec<_>>())
}

#[test]
fn items() {
    let o = oracle(ORACLE);
    let want = list(&o["items"]);
    assert_eq!(want.len(), SLUGS.len());
    for (w, slug) in want.iter().zip(SLUGS) {
        assert_eq!(w["slug"], json!(slug));
        let it = item(slug).expect("item");
        assert_eq!(w["cat"], json!(it.cat), "{slug}");
        let parts = list(&w["parts"]);
        assert_eq!(parts.len(), it.parts.len(), "{slug}");
        for (wp, p) in parts.iter().zip(&it.parts) {
            let got = json!({"name": p.name, "color": p.color, "alpha": p.alpha, "P": sums(&p.p), "I": sums(&p.i.iter().map(|x| *x as f64).collect::<Vec<_>>())});
            same(&got, wp, &format!("{slug} {}", p.name));
        }
    }
    assert!(item("rock-medium").is_none());
}

#[test]
fn merged_and_text() {
    let o = oracle(ORACLE);
    for (w, slug) in list(&o["merged"]).iter().zip(SLUGS) {
        let it = item(slug).expect("item");
        let (pos, idx, ranges) = merged(&it);
        same(&sums(&pos), &w["P"], slug);
        same(&sums(&idx.iter().map(|x| *x as f64).collect::<Vec<_>>()), &w["I"], slug);
        same(&ranges_json(&ranges), &w["ranges"], slug);
        assert_eq!(json!(parts_text(&ranges)), w["text"], "{slug}");
    }
    for r in list(&o["parts"]) {
        let rs: Vec<Range> = list(&r[0])
            .iter()
            .map(|x| Range {
                from: x["from"].as_f64().unwrap_or(0.0),
                to: x["to"].as_f64().unwrap_or(0.0),
                color: x["color"].as_str().unwrap_or("").to_string(),
                alpha: x["alpha"].as_f64().unwrap_or(1.0),
            })
            .collect();
        assert_eq!(json!(parts_text(&rs)), r[1], "partsText {}", r[0]);
    }
}

#[test]
fn read_texts() {
    let o = oracle(ORACLE);
    let (texts, want) = (list(&o["texts"]), list(&o["read"]));
    assert_eq!(texts.len(), want.len());
    for (t, w) in texts.iter().zip(&want) {
        let s = t.as_str().unwrap_or("");
        let got = match read_parts_text(s) {
            Some(r) => ranges_json(&r),
            None => Value::Null,
        };
        same(&got, w, &format!("readPartsText {:?}", &s[..s.len().min(40)]));
    }
}
