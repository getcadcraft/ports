//! JS-oracle tests for `cc_m3d::size_map` (size-map.js at modelcraft-v0.16.0, Node): strBytes (lone surrogates,
//! escapes), jsonBytes at two depths, squarify (incl. zero-size refusals), layout ("Other (n)" box) and largest.
//! Oracle: `node size.mjs > data/size_map_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::size_map::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/size_map_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn tree(b: f64, kids: Vec<Node>, thing: bool) -> Node {
    let mut n = Node::new(&format!("n{}", cc_m3d::js::num_str(b)), "k", b);
    n.thing = thing;
    n.children = kids;
    n
}

#[test]
fn bytes() {
    let o = oracle(ORACLE);
    for r in list(&o["strs"]) {
        let u: Vec<u16> = list(&r[0]).iter().map(|c| c.as_u64().unwrap_or(0) as u16).collect();
        same(&json!(str_bytes_units(&u)), &r[1], "strBytes");
    }
    for r in list(&o["vals"]) {
        let got = json!([json_bytes(&r[0], 0.0), json_bytes(&r[0], 2.0)]);
        same(&got, &r[1], &format!("jsonBytes {}", r[0]));
    }
    assert_eq!(line_bytes("ab", &json!(1), 3.0), 3.0 + 4.0 + 2.0 + 1.0 + 2.0);
}

#[test]
fn boxes() {
    let o = oracle(ORACLE);
    for r in list(&o["sq"]) {
        let a = &r[0];
        let vals: Vec<f64> = list(&a[0]).iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
        let got: Vec<Value> = squarify(
            &vals,
            a[1].as_f64().unwrap_or(0.0),
            a[2].as_f64().unwrap_or(0.0),
            a[3].as_f64().unwrap_or(0.0),
            a[4].as_f64().unwrap_or(0.0),
        )
        .iter()
        .map(|b| json!({"i": b.i, "x": b.x, "y": b.y, "w": b.w, "h": b.h}))
        .collect();
        same(&Value::Array(got), &r[1], &format!("squarify {a}"));
    }
    let kids: Vec<Node> = [500.0, 300.0, 100.0, 50.0, 20.0, 10.0, 1.0, 1.0, 0.0].iter().map(|b| tree(*b, vec![], true)).collect();
    let t1 = tree(981.0, kids.clone(), false);
    let got: Vec<Value> = layout(&t1, 100.0, 60.0)
        .iter()
        .map(|(n, b)| json!({"name": n.name, "bytes": n.bytes, "n": n.children.len(), "x": b.x, "y": b.y, "w": b.w, "h": b.h}))
        .collect();
    same(&Value::Array(got), &o["layout"][0], "layout");
    assert_eq!(layout(&tree(0.0, kids, false), 5.0, 5.0).len(), 0);
    assert_eq!(layout(&tree(5.0, vec![], false), 5.0, 5.0).len(), 0);
    let t2 = tree(10.0, vec![tree(5.0, vec![tree(5.0, vec![], true)], false), tree(5.0, vec![], true)], false);
    let names = |v: Vec<Node>| Value::Array(v.into_iter().map(|n| json!(n.name)).collect());
    assert_eq!(names(largest(&t2, 20)), o["largest"][0]);
    assert_eq!(names(largest(&t1, 3)), o["largest"][1]);
}
