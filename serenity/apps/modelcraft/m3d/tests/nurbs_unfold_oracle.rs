//! JS-oracle test for `cc_m3d::nurbs_net` (nurbs/net.js of the 0.17.0 tree, run under Node): thirteen bodies — a box (welded and
//! with one vertex per corner), an open tube, a closed cylinder (12 and 16 sides), a cone, a sphere, an L-shaped prism, a fan, a
//! tetrahedron, a torus, two separate boxes and a box with degenerate triangles — unfolded with the default options and with no
//! tabs, triangle and square tabs, tab widths 0.5 / 2 / 12, no numbers with bends, another gap, edges forced apart / together,
//! and tab sides flipped; plus the four refusals (empty, two indices, all degenerate, too many triangles). 77 cases. Expected
//! values are Node output (`data/nurbs_unfold_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_net.mjs > tests/data/nurbs_unfold_oracle.json
//! every number compared to 1e-9 (relative), texts, keys, states and counts exactly.

use cc_m3d::nurbs_net::{Net, NetMesh, NetOpts, unfold_net};
use cc_m3d::nurbs_trim::FailVar;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_unfold_oracle.json");

fn veq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())),
            _ => false,
        },
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| veq(a, b)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| veq(v, w))),
        _ => a == b,
    }
}

fn first_diff(a: &Value, b: &Value, path: &str) -> String {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                if !veq(p, q) {
                    return first_diff(p, q, &format!("{path}[{i}]"));
                }
            }
            path.to_string()
        }
        (Value::Array(x), Value::Array(y)) => format!("{path}: {} entries, want {}", x.len(), y.len()),
        (Value::Object(x), Value::Object(y)) => {
            for (k, p) in x {
                match y.get(k) {
                    Some(q) if veq(p, q) => {}
                    Some(q) => return first_diff(p, q, &format!("{path}.{k}")),
                    None => return format!("{path}.{k} (only in Rust)"),
                }
            }
            format!("{path} (only in JS)")
        }
        _ => format!("{path}: got {a} want {b}"),
    }
}

fn net_json(n: &Net) -> Value {
    let seg = |s: &[[f64; 2]; 2]| json!([s[0], s[1]]);
    json!({
        "pieces": n.pieces.iter().map(|p| json!({ "faces": p.faces, "facets": p.facets, "box": p.bbox })).collect::<Vec<_>>(),
        "cut": n.cut.iter().map(|l| json!({ "pts": l.pts, "closed": l.closed })).collect::<Vec<_>>(),
        "fold": n.fold.iter().map(seg).collect::<Vec<_>>(),
        "valley": n.valley.iter().map(seg).collect::<Vec<_>>(),
        "bend": n.bend.iter().map(seg).collect::<Vec<_>>(),
        "texts": n.texts.iter().map(|t| json!({ "at": t.at, "h": t.h, "text": t.text })).collect::<Vec<_>>(),
        "edges": n.edges.iter().map(|e| {
            let mut o = json!({ "key": e.key, "pair": e.pair, "a": e.a, "b": e.b, "state": e.state });
            if let Some(s) = e.smooth { o["smooth"] = json!(s); }
            o
        }).collect::<Vec<_>>(),
        "width": n.width,
        "height": n.height,
        "stats": { "surfaces": n.stats.surfaces, "faces": n.stats.faces, "pieces": n.stats.pieces, "folds": n.stats.folds, "valleys": n.stats.valleys,
            "bends": n.stats.bends, "pairs": n.stats.pairs, "tabs": n.stats.tabs, "open": n.stats.open, "tabsLeftOut": n.stats.tabs_left_out,
            "untabbed": n.stats.untabbed, "doubly": n.stats.doubly, "stretch": n.stats.stretch },
    })
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

#[test]
fn unfold_net_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let cases = w["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 70);
    let mut bad = Vec::new();
    let (mut refused, mut tabbed, mut multi) = (0, 0, 0);
    for c in &cases {
        let positions: Vec<f64> =
            c["positions"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
        let indices: Vec<usize> = match c["indicesCount"].as_u64() {
            Some(n) => vec![0; n as usize],
            None => c["indices"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect()).unwrap_or_default(),
        };
        let o = &c["opts"];
        let mut opts = NetOpts::default();
        if let Some(b) = o["tabs"].as_bool() {
            opts.tabs = b;
        }
        if let Some(x) = o["tabWidth"].as_f64() {
            opts.tab_width = x;
        }
        if let Some(s) = o["tabShape"].as_str() {
            opts.tab_shape = s.to_string();
        }
        if let Some(b) = o["numbers"].as_bool() {
            opts.numbers = b;
        }
        if let Some(b) = o["bends"].as_bool() {
            opts.bends = b;
        }
        if let Some(x) = o["gap"].as_f64() {
            opts.gap = x;
        }
        opts.cut = strs(&o["cut"]);
        opts.join = strs(&o["join"]);
        opts.flip = strs(&o["flip"]);
        let got = match unfold_net(&NetMesh { positions, indices }, &opts) {
            Ok(n) => {
                if n.stats.tabs > 0 {
                    tabbed += 1;
                }
                if n.stats.pieces > 1 {
                    multi += 1;
                }
                json!({ "ok": net_json(&n) })
            }
            Err(f) => {
                refused += 1;
                let vars: serde_json::Map<String, Value> = f
                    .vars
                    .iter()
                    .map(|(k, v)| {
                        (
                            (*k).to_string(),
                            match v {
                                FailVar::Num(x) => json!(x),
                                FailVar::Text(s) => json!(s),
                            },
                        )
                    })
                    .collect();
                json!({ "err": f.code, "vars": Value::Object(vars) })
            }
        };
        if !veq(&got, &c["r"]) {
            bad.push(format!("{}: {}", c["label"], first_diff(&got, &c["r"], "")));
        }
    }
    assert!(refused >= 4 && tabbed >= 40 && multi >= 3, "mix: {refused} refused, {tabbed} with tabs, {multi} in several pieces");
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
}
