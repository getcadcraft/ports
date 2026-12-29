//! cellgrid-mesh.js (0.17.0) against the JS: `node tests/cellgrid_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/cellgrid_mesh_oracle.json`.
//! The grids were laid by the JS on the real manifold-3d wasm; a refused grid is saved as `key|name=value;...`.

mod p1common;

use cc_part::cellgrid_mesh::{self as m, CellOpts, Wall};
use cc_part::i18n::F;
use cc_part::jv;
use cc_part::vec::Frame;
use p1common::{report, same};
use serde_json::{Value, json};
use std::collections::HashSet;

const DATA: &str = include_str!("data/cellgrid_mesh_oracle.json");

fn un(v: &Value) -> Value {
    match v {
        Value::String(t) if t == "NaN" => jv::num(f64::NAN),
        Value::String(t) if t == "Inf" => jv::num(f64::INFINITY),
        Value::String(t) if t == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}
fn f1(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p2(v: &Value) -> [f64; 2] {
    let a = jv::arr(Some(v));
    [f1(&a[0]), f1(&a[1])]
}
fn p3(v: &Value) -> [f64; 3] {
    let a = jv::arr(Some(v));
    [f1(&a[0]), f1(&a[1]), f1(&a[2])]
}
fn loops(v: &Value) -> Vec<Vec<[f64; 2]>> {
    jv::arr(Some(v)).iter().map(|l| jv::arr(Some(l)).iter().map(p2).collect()).collect()
}
fn jl(l: &[Vec<[f64; 2]>]) -> Value {
    json!(l.iter().map(|x| x.iter().map(|p| p.map(jv::num)).collect::<Vec<_>>()).collect::<Vec<_>>())
}
fn word(key: &str, vals: &[(&str, F)]) -> String {
    format!("{key}|{}", vals.iter().map(|(k, v)| format!("{k}={}", v.text())).collect::<Vec<_>>().join(";"))
}
fn cell_json(c: &m::Cell) -> Value {
    let walls: Vec<Value> = c
        .walls
        .iter()
        .map(|w| match w {
            Wall::Seg(a, b) => json!({"seg": [a.map(jv::num), b.map(jv::num)]}),
            Wall::Cyl(c0, r) => json!({"cyl": c0.map(jv::num), "r": jv::num(*r)}),
        })
        .collect();
    json!({"k": c.k, "i": jv::num(c.i), "j": jv::num(c.j), "c": c.c.map(jv::num), "loops": jl(&c.loops), "whole": c.whole, "walls": walls, "area": jv::num(c.area)})
}
fn summary(r: &m::Cells) -> Value {
    let n = r.cells.len();
    let (mut sa, mut sx, mut sy, mut sp, mut sc, mut sw, mut whole) = (0.0, 0.0, 0.0, 0usize, 0.0, 0usize, 0usize);
    for c in &r.cells {
        sa += c.area;
        sx += c.c[0];
        sy += c.c[1];
        whole += usize::from(c.whole);
        sw += c.walls.len();
        for l in &c.loops {
            for p in l {
                sp += 1;
                sc += p[0] * 1.3 + p[1] * 0.7;
            }
        }
    }
    let some: Vec<Value> =
        if n <= 3 { r.cells.iter().map(cell_json).collect() } else { vec![cell_json(&r.cells[0]), cell_json(&r.cells[n - 1])] };
    let layout = r.layout.map_or(Value::Null, |l| json!({"around": l.around, "rows": l.rows, "gap": jv::num(l.gap)}));
    json!({"n": n, "whole": whole, "sa": sa, "sx": sx, "sy": sy, "sp": sp, "sc": sc, "sw": sw, "insetArea": r.inset_area, "outlineArea": r.outline_area,
        "candidates": r.candidates, "clipped": r.clipped, "layout": layout, "inset": r.inset.len(), "insetPts": r.inset.iter().map(Vec::len).sum::<usize>(), "some": some})
}

#[test]
fn cell_outlines_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut oks, mut fails) = (0, 0);
    for c in jv::arr(root.get("calls")) {
        let name = jv::s(c, "name");
        let f = un(&c["f"]);
        let o = &c["opts"];
        let ls = loops(&c["loops"]);
        let opts = CellOpts {
            res: o.get("res").and_then(Value::as_f64),
            wrap_u: o.get("wrapU").and_then(Value::as_f64).unwrap_or(0.0),
            wall: jv::is_true(o.get("wall")),
            clip: o.get("clip").map(loops),
            fail: Some(&word),
        };
        let got = m::cell_outlines(&ls, &f, &opts);
        let want = &c["out"];
        match (&got, want.get("ok"), want.get("threw")) {
            (Ok(r), Some(w), _) => {
                oks += 1;
                same(&un(w), &summary(r), name, &mut bad);
            }
            (Err(e), _, Some(t)) => {
                fails += 1;
                if Some(e.as_str()) != t.as_str() {
                    bad.push(format!("{name}: JS refused with {t}, Rust with {e}"));
                }
            }
            (Ok(_), _, Some(t)) => bad.push(format!("{name}: JS refused with {t}, Rust built the grid")),
            (Err(e), _, _) => bad.push(format!("{name}: Rust refused ({e}), JS built it")),
            _ => bad.push(format!("{name}: no answer saved")),
        }
    }
    assert!(oks >= 150 && fails >= 15, "oks {oks} fails {fails}");
    for c in jv::arr(root.get("centres")) {
        let f = un(&c["f"]);
        let got = m::cell_centres(&loops(&c["loops"]), &f, &CellOpts { res: Some(24.0), fail: Some(&word), ..CellOpts::default() });
        let want = c["out"].clone();
        same(
            &want,
            &json!(got.unwrap_or_default().iter().map(|p| p.map(jv::num)).collect::<Vec<_>>()),
            &format!("centres {}", jv::s(c, "name")),
            &mut bad,
        );
    }
    for (i, c) in jv::arr(root.get("crosses")).iter().enumerate() {
        let got = m::loops_cross(&loops(&c["loops"]));
        if c["out"].as_bool() != Some(got) {
            bad.push(format!("loopsCross #{i}: JS {} Rust {got}", c["out"]));
        }
    }
    report("cellgrid-mesh cellOutlines", &bad);
}

#[test]
fn cellgrid_mesh_helpers_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let pos: Vec<f64> = jv::arr(root["mesh"].get("P")).iter().map(f1).collect();
    let idx: Vec<u32> = jv::arr(root["mesh"].get("I")).iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect();
    let tf: Vec<i32> = jv::arr(root["mesh"].get("TF")).iter().map(|x| x.as_i64().unwrap_or(0) as i32).collect();
    for (i, c) in jv::arr(root.get("outlines")).iter().enumerate() {
        let mine: HashSet<i32> = jv::arr(c.get("mine")).iter().map(|x| x.as_i64().unwrap_or(0) as i32).collect();
        let axes = c.get("axes").filter(|a| !a.is_null()).map(|a| (p3(&a["X"]), p3(&a["Y"])));
        let r = m::outline_of(&pos, &idx, &tf, &mine, p3(&c["o"]), axes);
        let opt3 = |x: Option<[f64; 3]>| x.map_or(Value::Null, |p| json!(p.map(jv::num)));
        let got = json!({"real": jl(&r.real), "n": opt3(r.n), "X": opt3(r.x), "Y": opt3(r.y), "sample": opt3(r.sample)});
        same(&un(&c["out"]), &got, &format!("outlineOf #{i}"), &mut bad);
    }
    for (i, c) in jv::arr(root.get("bends")).iter().enumerate() {
        let got: Vec<Value> = m::bend_lines(&un(&c["b"]))
            .iter()
            .map(|l| json!({"a": l.a.map(jv::num), "b": l.b.map(jv::num), "into": l.into.map(jv::num)}))
            .collect();
        same(&c["out"], &Value::Array(got), &format!("bendLines #{i}"), &mut bad);
    }
    let st = &root["st"];
    for (i, c) in jv::arr(root.get("pAt")).iter().enumerate() {
        let got = m::panels_at(st, p3(&c["frame"]["n"]), p3(&c["frame"]["o"]));
        let got_j = got.map_or(Value::Null, |(panels, into)| json!({"panels": panels, "into": into.map(jv::num)}));
        same(&c["out"], &got_j, &format!("panelsAt #{i}"), &mut bad);
    }
    let two: Vec<Value> = jv::arr(st.get("pieces")).iter().take(2).cloned().collect();
    for c in jv::arr(root.get("onP")) {
        let got = m::on_panel(&two, p3(&c["q"]));
        if c["out"].as_bool() != Some(got) {
            bad.push(format!("onPanel {}: JS {} Rust {got}", c["q"], c["out"]));
        }
    }
    let part = json!({"features": root["sctx"]["features"]});
    let mut ctx = cc_part::kernel::Ctx::new(&part);
    for kv in jv::arr(root["sctx"].get("sheetmetal")) {
        ctx.sheetmetal.set(kv[0].as_str().unwrap_or(""), kv[1].clone());
    }
    for kv in jv::arr(root["sctx"].get("results")) {
        ctx.results.set(kv[0].as_str().unwrap_or(""), kv[1].clone());
    }
    for c in jv::arr(root.get("before")) {
        let got = m::sheets_before(&ctx, &json!({"id": c["id"]}));
        same(&c["out"], &Value::Array(got), &format!("sheetsBefore {}", c["id"]), &mut bad);
    }
    // nearLookup: the cells of a hexagon grid, a frame and probes
    let nl = &root["nearAll"];
    let cells = m::cell_outlines(
        &[vec![[0.0, 0.0], [120.0, 0.0], [120.0, 90.0], [0.0, 90.0]]],
        &json!({"sketch": null, "faces": [], "shape": "hexagon", "size": 5, "slotLength": 12, "wall": 2, "margin": 2, "layout": "staggered", "angle": 0, "at": [0, 0], "edge": "whole", "end": "through", "depth": 1, "side": "in", "tip": 90, "point": 90, "seed": 1, "round": 0, "pointed": false, "overhang": 45}),
        &CellOpts { res: Some(16.0), fail: Some(&word), ..CellOpts::default() },
    );
    let cells = cells.expect("grid");
    let frame = Frame { o: [1.0, 2.0, 3.0], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] };
    let look = m::near_lookup(&cells.cells, &frame, 3.2);
    for c in jv::arr(Some(nl)) {
        let got = look.at(p3(&c["q"]), c["total"].as_u64().unwrap_or(0) as usize);
        same(&c["out"], &json!(got), &format!("nearLookup {}", c["q"]), &mut bad);
    }
    report("cellgrid-mesh helpers", &bad);
}
