//! JS-oracle test for the 0.17 additions to the construction and net rows: `from_net`, `coons3`, `crown`, `surface_distance`
//! (nurbs/construct.js), `net_table`, `read_net_table` (nurbs/analysis.js), and `patch_build`, `net_input`, `net_match`
//! (nurbs/tools.js). Expected values are Node output (`data/nurbs_net_oracle.json`), made with
//!   node oracle_net.mjs > tests/data/nurbs_net_oracle.json
//! which imports the 0.17.0 `app/nurbs/*.js` (tools.js with an `export { ... }` line added for its inner functions). Input
//! documents are the JS documents written with `toJSON` and read back by `nurbs_doc::from_json`. Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_analysis as an;
use cc_m3d::nurbs_construct as kc;
use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_doc::{self as dc, CAPS, Doc, Geom};
use cc_m3d::nurbs_surface::{self as s, Surface};
use cc_m3d::nurbs_tools as tl;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_net_oracle.json");

fn doc_of(v: &Value) -> Doc {
    dc::from_json(&v.to_string(), &CAPS).unwrap_or_else(|e| panic!("doc: {}", e.code))
}
fn err_json(e: &Fail) -> Value {
    let vars: serde_json::Map<String, Value> = e
        .vars
        .iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                match v {
                    FailVar::Num(x) => json!(x),
                    FailVar::Text(t) => json!(t),
                },
            )
        })
        .collect();
    json!({ "err": e.code, "vars": vars })
}
fn s_out(sf: &Surface) -> Value {
    let nv = sf.cvs[0].len();
    json!({ "degU": sf.deg_u, "degV": sf.deg_v, "knotsU": sf.knots_u, "knotsV": sf.knots_v, "nu": sf.cvs.len(), "nv": nv,
        "sum": sf.cvs.iter().flatten().flat_map(|p| p.iter()).sum::<f64>(),
        "w": sf.w.as_ref().map(|w| w.iter().flatten().copied().collect::<Vec<f64>>()),
        "first": sf.cvs[0][0], "last": sf.cvs[sf.cvs.len() - 1][nv - 1], "mid": s::point(sf, 0.5, 0.5), "p1": s::point(sf, 0.3, 0.8) })
}
fn grid_of(v: &Value) -> Vec<Vec<[f64; 3]>> {
    list(v).iter().map(|r| list(r).iter().map(p3).collect()).collect()
}
fn dump(d: &Doc) -> Value {
    json!({
        "items": d.items.iter().map(|i| {
            let (kind, sum) = match &i.geom {
                Geom::Surface(sf) => ("surface", sf.cvs.iter().flatten().flat_map(|p| p.iter()).sum::<f64>()),
                Geom::Curve(c) => ("curve", c.cvs.iter().flatten().sum::<f64>()),
            };
            let patch = i.patch.as_ref().map(|p| json!({ "curves": p.curves, "continuity": p.continuity, "crown": if p.crown != 0.0 { json!(p.crown) } else { Value::Null },
                "neighbours": p.neighbours.iter().map(|n| n.as_ref().map(|(a, b)| json!({ "surface": a, "edge": b }))).collect::<Vec<_>>() }));
            json!({ "id": i.id, "name": i.name, "kind": kind, "sum": sum, "patch": patch })
        }).collect::<Vec<_>>(),
        "links": d.links.iter().map(|l| json!({ "a": l.a, "ea": l.edge_a, "b": l.b, "eb": l.edge_b, "want": l.want })).collect::<Vec<_>>(),
    })
}
fn row_json(r: &tl::MatchRow) -> Value {
    json!({ "index": r.index, "edge": r.edge, "want": r.want, "neighbour": r.neighbour.as_ref().map(|n| json!({ "surface": n.surface, "edge": n.edge })),
        "got": r.got, "gap": r.gap, "angle": r.angle, "dk": r.dk, "rel": r.rel, "note": r.note })
}
fn res(r: Result<Value, Fail>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err(e) => err_json(&e),
    }
}
fn code_only(r: Result<Value, Fail>) -> Value {
    res(r)
}

#[test]
fn from_net_matches_js() {
    let w = parse(ORACLE);
    let wave = grid_of(&w["wave"]);
    let weights: Vec<Vec<f64>> = (0..4).map(|i| (0..5).map(|j| 1.0 + 0.2 * ((i + j) % 3) as f64).collect()).collect();
    let g3 = |nu: usize, nv: usize| -> Vec<Vec<[f64; 3]>> {
        (0..nu).map(|i| (0..nv).map(|j| [i as f64, j as f64, (i * j) as f64]).collect()).collect()
    };
    let o = kc::NetOpts::default;
    let run = |grid: &[Vec<[f64; 3]>], o: kc::NetOpts| -> Value {
        res(kc::from_net(grid, &o)
            .map(|(sf, r)| json!({ "surface": s_out(&sf), "report": { "through": r.through, "deviation": r.deviation } })))
    };
    let cases: Vec<(&str, Vec<Vec<[f64; 3]>>, kc::NetOpts)> = vec![
        ("plain", wave.clone(), o()),
        ("deg", wave.clone(), kc::NetOpts { deg_u: 2, deg_v: 4, ..o() }),
        ("w", wave.clone(), kc::NetOpts { weights: Some(weights), ..o() }),
        (
            "knots",
            g3(3, 3),
            kc::NetOpts {
                deg_u: 2,
                deg_v: 2,
                knots_u: Some(vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
                knots_v: Some(vec![0.0, 0.0, 0.0, 2.0, 2.0, 2.0]),
                ..o()
            },
        ),
        ("through", wave.clone(), kc::NetOpts { through: true, ..o() }),
        ("through2", wave.clone(), kc::NetOpts { through: true, deg_u: 2, deg_v: 2, ..o() }),
        ("few", vec![vec![[0.0; 3], [1.0, 0.0, 0.0]]], o()),
        ("few2", vec![vec![[0.0; 3]], vec![[1.0, 0.0, 0.0]]], o()),
        ("rows", vec![vec![[0.0; 3], [1.0, 0.0, 0.0]], vec![[0.0, 1.0, 0.0]]], o()),
        ("doubled", vec![vec![[0.0; 3], [1.0, 0.0, 0.0]], vec![[0.0; 3], [1.0, 0.0, 0.0]]], o()),
        ("nan", vec![vec![[0.0; 3], [1.0, f64::NAN, 0.0]], vec![[0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]], o()),
        ("badDeg", wave.clone(), kc::NetOpts { deg_u: 0, ..o() }),
        ("badDeg2", wave.clone(), kc::NetOpts { deg_v: 99, ..o() }),
        (
            "doubledCol",
            vec![vec![[0.0; 3], [0.0; 3], [1.0, 0.0, 0.0]], vec![[0.0, 1.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]],
            kc::NetOpts { through: true, ..o() },
        ),
    ];
    for (name, grid, opts) in cases {
        let got = run(&grid, opts);
        let mut want = w["fromNet"][name].clone();
        if let Some(r) = want.get_mut("ok").and_then(|o| o.get_mut("report")) {
            if r.get("deviation").is_none() {
                r["deviation"] = Value::Null;
            }
        }
        same(&format!("fromNet {name}"), &got, &want);
    }
}

fn tri_curves(w: &Value) -> (Curve, Curve, Curve) {
    let doc = doc_of(&w["buildDoc"]);
    let c = |id: &str| doc.items.iter().find(|i| i.id == id).and_then(|i| i.curve().cloned()).unwrap_or_else(|| panic!("curve {id}"));
    (c("c7"), c("c8"), c("c9"))
}

#[test]
fn coons3_crown_distance_match_js() {
    let w = parse(ORACLE);
    let (a, b, c) = tri_curves(&w);
    let l = |p: [f64; 3], q: [f64; 3]| cc_m3d::nurbs_curve::line(p, q);
    let c3 = |a: &Curve, b: &Curve, c: &Curve| -> Value {
        res(kc::coons3(a, b, c, 1e-6).map(|r| json!({ "surface": s_out(&r.coons.surface),
            "report": { "exact": r.coons.exact, "deviation": r.coons.deviation, "cornerGap": r.coons.corner_gap, "corner": r.corner, "sides": r.sides } })))
    };
    same("coons3 basic", &c3(&a, &b, &c), &w["coons3"]["basic"]);
    same("coons3 swapped", &c3(&a, &c, &b), &w["coons3"]["swapped"]);
    same("coons3 flipped", &c3(&a, &cc_m3d::nurbs_curve::reverse(&b), &c), &w["coons3"]["flipped"]);
    same("coons3 gap", &c3(&a, &b, &l([10.0, 0.0, 0.0], [5.0, 9.0, 1.0])), &w["coons3"]["gap"]);
    same("coons3 flat", &c3(&a, &l([0.0; 3], [0.0, 0.0, 0.1]), &l([10.0, 0.0, 0.0], [0.0, 0.0, 0.1])), &w["coons3"]["flat"]);
    let din = &w["distanceIn"];
    let (bowl, shifted, flat, wave, wave2) =
        (surf(&din["bowl"]), surf(&din["shifted"]), surf(&din["flat"]), surf(&din["wave"]), surf(&din["wave2"]));
    let cr = |sf: &Surface, h: f64, order: [i64; 4]| -> Value {
        res(kc::crown(sf, h, order)
            .map(|(x, r)| json!({ "surface": s_out(&x), "report": { "crown": r.crown, "height": r.height, "normal": r.normal } })))
    };
    let cases: Vec<(&str, Value)> = vec![
        ("flat", cr(&flat, 2.0, [0; 4])),
        ("neg", cr(&flat, -3.0, [0; 4])),
        ("zero", cr(&flat, 0.0, [0; 4])),
        ("g1", cr(&bowl, 1.5, [1, 1, 0, 0])),
        ("g2", cr(&bowl, 1.5, [2, 2, 2, 2])),
        ("mixed", cr(&bowl, -1.0, [1, 0, 2, 1])),
        ("nan", cr(&flat, f64::NAN, [0; 4])),
        ("inf", cr(&flat, f64::INFINITY, [0; 4])),
        ("big", cr(&flat, 1e5, [2, 2, 2, 2])),
    ];
    for (name, got) in cases {
        let mut want = w["crown"][name].clone();
        if let Some(r) = want.get_mut("ok").and_then(|o| o.get_mut("report")) {
            if r.get("normal").is_none() {
                r["normal"] = Value::Null;
            }
        }
        same(&format!("crown {name}"), &got, &want);
    }
    let pairs = [(&bowl, &bowl), (&bowl, &shifted), (&flat, &bowl), (&wave, &wave2)];
    for (k, (x, y)) in pairs.iter().enumerate() {
        let (m, n) = kc::surface_distance(x, y);
        same(&format!("distance {k}"), &json!({ "ok": { "max": m, "samples": n } }), &w["distance"][k]);
    }
}

#[test]
fn net_tables_match_js() {
    let w = parse(ORACLE);
    let wave = grid_of(&w["wave"]);
    let weights: Vec<Vec<f64>> = (0..4).map(|i| (0..5).map(|j| 1.0 + 0.2 * ((i + j) % 3) as f64).collect()).collect();
    let plain = kc::from_net(&wave, &kc::NetOpts::default()).unwrap_or_else(|e| panic!("{}", e.code)).0;
    let rated =
        kc::from_net(&wave, &kc::NetOpts { weights: Some(weights), ..kc::NetOpts::default() }).unwrap_or_else(|e| panic!("{}", e.code)).0;
    assert_eq!(an::net_table(&plain), w["table"]["text"].as_str().unwrap_or(""));
    assert_eq!(an::net_table(&rated), w["table"]["textW"].as_str().unwrap_or(""));
    let t = |x: &str| res(an::read_net_table(x).map(|r| json!({ "grid": r.grid, "weights": r.weights })));
    let text = w["table"]["text"].as_str().unwrap_or("").to_string();
    let textw = w["table"]["textW"].as_str().unwrap_or("").to_string();
    let cases: Vec<(&str, String)> = vec![
        ("plain", text.clone()),
        ("weights", textw),
        ("semi", text.replace(',', ";")),
        ("tabs", text.replace(',', "\t")),
        ("decimalComma", "row;column;weight;x;y;z\n0;0;1;0,5;0;0\n0;1;1;1;0;0\n1;0;1;0;1;0\n1;1;1;1;1;0\n".into()),
        ("noHeader", "0,0,1,0,0,0\n0,1,1,1,0,0\n1,0,1,0,1,0\n1,1,1,1,1,0".into()),
        ("reordered", "z,y,x,column,row\n0,0,0,0,0\n0,0,1,1,0\n0,1,0,0,1\n0,1,1,1,1".into()),
        ("bom", "\u{feff}row,column,x,y,z\n0,0,0,0,0\n0,1,1,0,0\n1,0,0,1,0\n1,1,1,1,0".into()),
        ("quoted", "\"row\",\"column\",\"x\",\"y\",\"z\"\n0,0,0,0,0\n0,1,1,0,0\n1,0,0,1,0\n1,1,1,1,0".into()),
        ("empty", "".into()),
        ("blank", ",,\n;;\n".into()),
        ("noXyz", "row,column,x,y\n0,0,0,0".into()),
        ("badNum", "row,column,x,y,z\n0,0,a,0,0".into()),
        ("frac", "row,column,x,y,z\n0.5,0,0,0,0".into()),
        ("badW", "row,column,weight,x,y,z\n0,0,-1,0,0,0\n0,1,1,1,0,0\n1,0,1,0,1,0\n1,1,1,1,1,0".into()),
        ("few", "row,column,x,y,z\n0,0,0,0,0\n0,1,1,0,0".into()),
        ("twice", "row,column,x,y,z\n0,0,0,0,0\n0,0,1,0,0\n1,0,0,1,0\n1,1,1,1,0".into()),
        ("ragged", "row,column,x,y,z\n0,0,0,0,0\n0,1,1,0,0\n1,0,0,1,0\n1,1,1,1,0\n2,0,0,2,0".into()),
        ("sparse", "row,column,x,y,z\n5,3,0,0,0\n5,9,1,0,0\n7,3,0,1,0\n7,9,1,1,0".into()),
    ];
    for (name, text) in cases {
        let got = t(&text);
        let mut want = w["read"][name].clone();
        if let Some(o) = want.get_mut("ok") {
            if o.get("weights").is_none() {
                o["weights"] = Value::Null;
            }
        }
        same(&format!("read {name}"), &got, &want);
    }
    let _ = code_only(Ok(Value::Null));
}

fn build_json(r: Result<(Doc, String, tl::PatchBuilt), Fail>) -> Value {
    res(r.map(|(d, id, p)| {
        let mut rep = json!({ "exact": p.exact, "deviation": p.deviation, "cornerGap": p.corner_gap, "corner": p.corner, "sides": p.sides, "crown": p.crown, "height": p.height });
        if let Some(rows) = &p.patch {
            rep["patch"] = Value::Array(rows.iter().map(row_json).collect());
        }
        json!({ "doc": dump(&d), "id": id, "report": rep })
    }))
}

#[test]
fn patch_build_matches_js() {
    let w = parse(ORACLE);
    let doc = doc_of(&w["buildDoc"]);
    let ids = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let o = |curves: &[&str]| tl::PatchBuildOpts { curves: ids(curves), name: "P".into(), ..Default::default() };
    let four = ["c3", "c4", "c5", "c6"];
    let cont = |l: &[&str]| l.iter().map(|x| Some(x.to_string())).collect::<Vec<_>>();
    let cases: Vec<(&str, tl::PatchBuildOpts)> = vec![
        ("four", o(&four)),
        ("g1", tl::PatchBuildOpts { continuity: cont(&["G0", "G0", "G0", "G1"]), ..o(&four) }),
        ("g1both", tl::PatchBuildOpts { continuity: cont(&["G1", "G0", "G0", "G1"]), ..o(&four) }),
        ("crown", tl::PatchBuildOpts { crown: 1.5, ..o(&four) }),
        ("crownG1", tl::PatchBuildOpts { continuity: cont(&["G1", "G0", "G0", "G1"]), crown: 2.0, ..o(&four) }),
        ("crownG2", tl::PatchBuildOpts { continuity: cont(&["G2", "G0", "G0", "G2"]), crown: -1.0, ..o(&four) }),
        ("given", tl::PatchBuildOpts { continuity: cont(&["G1"]), neighbours: vec![Some(("s1".into(), "u1".into()))], ..o(&four) }),
        ("badCrown", tl::PatchBuildOpts { crown: 1e9, ..o(&four) }),
        ("few", o(&["c3", "c4"])),
        ("noCurve", o(&["zz", "c4", "c5"])),
        ("tri", tl::PatchBuildOpts { name: "T".into(), ..o(&["c7", "c8", "c9"]) }),
        ("triG1", tl::PatchBuildOpts { name: "T".into(), continuity: cont(&["G1", "G0", "G0"]), ..o(&["c7", "c8", "c9"]) }),
        ("triCrown", tl::PatchBuildOpts { name: "T".into(), crown: 1.0, ..o(&["c7", "c8", "c9"]) }),
        ("triOdd", tl::PatchBuildOpts { name: "T".into(), ..o(&["c3", "c5", "c6"]) }),
        ("triBad", tl::PatchBuildOpts { name: "T".into(), ..o(&["c3", "c4", "c5"]) }),
        ("nofound", tl::PatchBuildOpts { continuity: cont(&["G1", "G1", "G1", "G1"]), ..o(&four) }),
    ];
    for (name, opts) in cases {
        let got = build_json(tl::patch_build(&doc, &opts));
        let mut want = w["build"][name].clone();
        // `triOdd` is a count-3 patch made of curves that do not meet in a corner: only the error code is compared with variables
        if want.get("err").is_some() && want["vars"].is_null() {
            want["vars"] = json!({});
        }
        same(&format!("build {name}"), &got, &want);
    }
    // rebuilt in place from what the item was made from
    let first = tl::patch_build(&doc, &tl::PatchBuildOpts { continuity: cont(&["G1", "G0", "G0", "G1"]), ..o(&four) })
        .unwrap_or_else(|e| panic!("{}", e.code));
    assert_eq!(first.1, w["buildAgain"]["id"].as_str().unwrap_or(""));
    for (name, crown) in [("crown", 1.0), ("same", 0.0)] {
        let opts = tl::PatchBuildOpts { surface: Some(first.1.clone()), crown, ..Default::default() };
        same(&format!("again {name}"), &build_json(tl::patch_build(&first.0, &opts)), &w["buildAgain"][name]);
    }
    for (name, id) in [("gone", "s1"), ("none", "zz")] {
        let opts = tl::PatchBuildOpts { surface: Some(id.into()), ..Default::default() };
        same(&format!("again {name}"), &build_json(tl::patch_build(&first.0, &opts)), &w["buildAgain"][name]);
    }
}

#[test]
fn net_input_and_match_match_js() {
    let w = parse(ORACLE);
    let doc = doc_of(&w["netDoc"]);
    let ni = |o: tl::NetInputOpts| {
        res(tl::net_input(&doc, &o).map(|r| json!({ "source": r.source, "grid": r.grid, "weights": r.weights, "turned": r.turned })))
    };
    let ids = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let flat = |nu: f64, nv: f64, su: f64, sv: f64| tl::NetInputOpts {
        flat: Some(tl::NetFlat { nu, nv, size_u: su, size_v: sv }),
        ..Default::default()
    };
    let curves = |a: &[&str]| tl::NetInputOpts { curves: ids(a), ..Default::default() };
    let table = |t: tl::NetTableIn| tl::NetInputOpts { table: Some(t), ..Default::default() };
    let text = w["table"]["text"].as_str().unwrap_or("").to_string();
    let cases: Vec<(&str, tl::NetInputOpts)> = vec![
        ("curves", curves(&["c1", "c2", "c3"])),
        ("four", curves(&["c1", "c2", "c3", "c4"])),
        ("mismatch", curves(&["c1", "c2", "c3", "c5"])),
        ("one", curves(&["c1"])),
        ("none", curves(&[])),
        ("noItem", curves(&["c1", "zz"])),
        ("flat", flat(3.0, 4.0, 10.0, 6.0)),
        ("flatBad", flat(1.0, 4.0, 10.0, 6.0)),
        ("flatFrac", flat(2.5, 4.0, 10.0, 6.0)),
        ("flatSize", flat(3.0, 4.0, 0.0, 6.0)),
        ("flatBig", flat(1000.0, 1000.0, 1.0, 1.0)),
        ("table", table(tl::NetTableIn::Text(text))),
        (
            "tableObj",
            table(tl::NetTableIn::Grid(an::NetTable {
                grid: vec![vec![[0.0; 3], [1.0, 0.0, 0.0]], vec![[0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]],
                weights: None,
            })),
        ),
        ("tableBad", table(tl::NetTableIn::Text("junk".into()))),
    ];
    for (name, o) in cases {
        let mut want = w["input"][name].clone();
        if let Some(r) = want.get_mut("ok") {
            if r.get("weights").is_none() {
                r["weights"] = Value::Null;
            }
        }
        same(&format!("input {name}"), &ni(o), &want);
    }
    let md = doc_of(&w["matchDoc"]);
    let wave = grid_of(&w["wave"]);
    let ones = |x: f64| -> Vec<Vec<f64>> { (0..4).map(|_| vec![x; 5]).collect() };
    let made = |o: kc::NetOpts| kc::from_net(&wave, &o).unwrap_or_else(|e| panic!("{}", e.code)).0;
    let moved: Vec<Vec<[f64; 3]>> = wave.iter().map(|r| r.iter().map(|p| [p[0] + 1.0, p[1], p[2]]).collect()).collect();
    let nm = |grid: &[Vec<[f64; 3]>], wt: Option<&[Vec<f64>]>, m: &Surface| match tl::net_match(&md, grid, wt, m) {
        Some(x) => json!({ "ok": { "id": x.id, "name": x.name, "distance": x.distance, "evened": x.evened } }),
        None => json!({ "ok": null }),
    };
    let d = kc::NetOpts::default;
    same("match same", &nm(&wave, None, &made(d())), &w["netMatch"]["same"]);
    same("match deg", &nm(&wave, None, &made(kc::NetOpts { deg_u: 2, ..d() })), &w["netMatch"]["deg"]);
    same("match knots", &nm(&wave, None, &made(kc::NetOpts { deg_u: 3, deg_v: 2, ..d() })), &w["netMatch"]["knots"]);
    same("match through", &nm(&wave, None, &made(kc::NetOpts { through: true, ..d() })), &w["netMatch"]["through"]);
    same("match none", &nm(&moved, None, &made(d())), &w["netMatch"]["none"]);
    same("match weights", &nm(&wave, Some(&ones(1.0)), &made(d())), &w["netMatch"]["weights"]);
    same("match weightsOff", &nm(&wave, Some(&ones(2.0)), &made(d())), &w["netMatch"]["weightsOff"]);
}
