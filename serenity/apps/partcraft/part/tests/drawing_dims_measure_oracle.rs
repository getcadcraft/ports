//! drawing-dims.js (0.17.0), the measuring half, against the JS: `tests/drawing_dims_measure_oracle.mjs` ran resolveRefs, measureDim,
//! modelShape (through model dimensions), inUnits, dimText, drawDim, drawMark and sheetDims under node on one fixture (a box with
//! holes, a sketch with a dimension of every type, extrudes, a fillet, chamfers, flat pattern lines, views of every kind) and the
//! sketch.js pieces they use:
//!   node tests/drawing_dims_measure_oracle.mjs <partcraft-0.17.0>/app a > tests/data/drawing_dims_measure_a_oracle.json   (b, c likewise)
//! Every case is replayed here (floats to 1e-9, the rest exactly); long lists of segments are compared by count and sum.
//! A case in which the JS itself throws (a malformed reference list) is not in the files.

mod common;

use cc_part::drawing_anchors as an;
use cc_part::drawing_dims as dd;
use cc_part::drawing_dims_rows::Words;
use cc_part::drawing_map::ViewMap;
use cc_part::drawing_units as du;
use cc_part::jv;
use cc_part::sketch_dims as sd;
use cc_part::vec::V3;
use common::compare;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::rc::Rc;

const A: &str = include_str!("data/drawing_dims_measure_a_oracle.json");
const B: &str = include_str!("data/drawing_dims_measure_b_oracle.json");
const C: &str = include_str!("data/drawing_dims_measure_c_oracle.json");

fn v3(x: Option<&Value>) -> V3 {
    let l = jv::arr(x);
    let g = |i: usize| jv::as_num(l.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn p2(x: Option<&Value>) -> [f64; 2] {
    let l = jv::arr(x);
    let g = |i: usize| jv::as_num(l.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn segs(v: Option<&Value>) -> Vec<[f64; 4]> {
    jv::arr(v)
        .iter()
        .map(|s| {
            let l = jv::arr(Some(s));
            let g = |i: usize| jv::as_num(l.get(i)).unwrap_or(f64::NAN);
            [g(0), g(1), g(2), g(3)]
        })
        .collect()
}
fn null() -> Value {
    json!({"$null": 1})
}
fn opt2(p: Option<[f64; 2]>) -> Value {
    p.map_or(Value::Null, jv::pt2)
}

struct World {
    model: dd::DimModel,
    maps: HashMap<String, ViewMap>,
    data: dd::DimData,
    dims: HashMap<String, Value>,
    marks: HashMap<String, Value>,
    sheets: Vec<Value>,
    sketch: Value,
}

fn world(fx: &Value) -> World {
    let holes: Vec<dd::DimHole> = jv::arr(fx.get("holes"))
        .iter()
        .map(|h| {
            let dia = jv::n(h, "dia");
            let words: Option<dd::HoleWords> =
                if jv::truthy(h.get("words")) { Some(Rc::new(move |len: &dyn Fn(f64) -> String| format!("W{}", len(dia)))) } else { None };
            dd::DimHole {
                o: v3(h.get("o")),
                d: v3(h.get("d")),
                dia,
                callout: jv::s(h, "callout").into(),
                feature: jv::s(h, "feature").into(),
                words,
            }
        })
        .collect();
    let model = dd::dim_model(&fx["part"], Some(&fx["regen"]), holes);
    let maps = jv::arr(fx.get("maps")).iter().map(|e| (jv::s(e, "id").to_string(), ViewMap::from_json(e))).collect();
    let d = &fx["data"];
    let mut views = HashMap::new();
    for (k, v) in d["views"].as_object().into_iter().flatten() {
        views.insert(k.clone(), dd::ViewSegs { visible: segs(v.get("visible")), hidden: segs(v.get("hidden")), cut: segs(v.get("cut")) });
    }
    let data = dd::DimData::new(views, segs(d.get("flatSegs")), d.get("flat").cloned());
    let by_id =
        |k: &str| -> HashMap<String, Value> { jv::arr(fx.get(k)).iter().map(|x| (jv::s(x, "id").to_string(), x.clone())).collect() };
    let sketch = fx["part"]["features"][0]["sketch"].clone();
    World { model, maps, data, dims: by_id("dims"), marks: by_id("marks"), sheets: jv::arr(fx.get("sheets")).to_vec(), sketch }
}

/// The dimension of a case: the saved one with its view and the case's own changes.
fn dim_of(w: &World, a: &Value) -> Value {
    let mut m = w.dims.get(jv::s(a, "dim")).cloned().unwrap_or_else(|| panic!("no dimension {}", jv::s(a, "dim")));
    jv::set(&mut m, "view", jv::s(a, "map").into());
    if let Some(Value::Object(e)) = a.get("ext") {
        for (k, v) in e {
            jv::set(&mut m, k, v.clone());
        }
    }
    m
}

fn words_json(x: &Words) -> Value {
    let mut o = Map::new();
    o.insert("main".into(), x.main.as_str().into());
    o.insert("upper".into(), x.upper.as_deref().map_or(Value::Null, Value::from));
    o.insert("lower".into(), x.lower.as_deref().map_or(Value::Null, Value::from));
    if let Some(b) = &x.boxed {
        o.insert("box".into(), json!({"before": b.before, "figure": b.figure, "after": b.after}));
    }
    Value::Object(o)
}

/// The JS side keeps these lists as their count and sum.
fn dig(v: &Value) -> Value {
    fn sum(v: &Value) -> f64 {
        match v {
            Value::Number(n) => n.as_f64().unwrap_or(0.0),
            Value::Array(a) => a.iter().map(sum).sum(),
            Value::Object(o) => o.values().map(sum).sum(),
            _ => 0.0,
        }
    }
    match v {
        Value::Array(a) => Value::Array(a.iter().map(dig).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| {
                    let digest = ["segs", "fills", "thin", "chain", "round"].contains(&k.as_str()) && x.is_array();
                    (k.clone(), if digest { json!({"n": x.as_array().map_or(0, Vec::len), "sum": sum(x)}) } else { dig(x) })
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// `g` of a case as `measureDim` gave it, then in the dimension's unit, with the rules and the words of a turned view.
fn measured(w: &World, m: &Value, map: &ViewMap, drawing: &Value, with_words: bool) -> Option<dd::Meas> {
    let g = dd::measure_dim(m, &w.model, map, &w.data, None);
    let mut gg = dd::in_units(Some(drawing), m, g)?;
    gg.rules = Some(du::dim_rules(Some(drawing), "en"));
    if with_words && gg.ntl {
        gg.ntl_word = Some(if gg.shape == "angle" { "ANG".into() } else { "LEN".into() });
    }
    Some(gg)
}

fn run_case(w: &World, op: &str, a: &Value) -> Result<Value, String> {
    let map = a.get("map").and_then(Value::as_str).and_then(|k| w.maps.get(k));
    Ok(match op {
        "resolveRefs" => {
            let r = dd::resolve_refs(&dim_of(w, a), &w.model, map.ok_or("map")?, &w.data);
            json!({"refs": r.refs.iter().map(|x| x.clone().unwrap_or(Value::Null)).collect::<Vec<_>>(), "lost": r.lost})
        }
        "measureDim" => dd::measure_dim(&dim_of(w, a), &w.model, map.ok_or("map")?, &w.data, None).map_or_else(null, |g| g.to_json()),
        "anchorUv" => {
            let map = map.ok_or("map")?;
            let res = if a.get("a").is_some_and(|x| !x.is_null()) { a.get("a") } else { None };
            opt2(dd::anchor_uv(map, res, &a["was"]))
        }
        "edgeDir" => {
            let map = map.ok_or("map")?;
            let res = a.get("a").filter(|x| !x.is_null());
            let (u, e3) = dd::edge_dir(map, res, &a["was"], jv::truthy(a.get("square")));
            json!({"u": opt2(u), "e3": e3.map_or(Value::Null, jv::pt3)})
        }
        "viewSegments" => {
            let s = dd::view_segments(&w.data, jv::s(a, "view"), map.ok_or("map")?);
            Value::Array(s.iter().map(|x| jv::nums(x)).collect())
        }
        "flatParts" => {
            if a.get("none").is_some() {
                let d = dd::DimData::default();
                dd::flat_parts(&d).map_or(Value::Null, |p| p.to_json())
            } else {
                dd::flat_parts(&w.data).map_or(Value::Null, |p| p.to_json())
            }
        }
        "holeInfo" => {
            let none = a.get("none").is_some();
            let model = dd::dim_model(&w.model.part, Some(&w.model.regen), if none { Vec::new() } else { w.model.holes.clone() });
            let basis = map.and_then(|m| m.basis);
            match dd::hole_info(&model, &a["a"], basis.as_ref()) {
                None => null(),
                Some(h) => json!({"callout": h.callout, "count": h.count, "feature": h.feature, "dia": h.dia, "words": h.words.is_some()}),
            }
        }
        "dirOfDim" => {
            let d = dd::dir_of_dim(&dim_of(w, a), &w.model, map.ok_or("map")?, &w.data);
            json!({"u": opt2(d.u), "e3": d.e3.map_or(Value::Null, jv::pt3), "lost": d.lost})
        }
        "project" => opt2(dd::uv_of_point(map.ok_or("map")?, v3(a.get("p")))),
        "matchSig" => {
            let refs: Vec<String> = jv::arr(a.get("refs")).iter().map(|r| jv::s(&json!({"x": r}), "x").to_string()).collect();
            match sd::match_sig(&w.sketch, jv::s(a, "type"), &refs) {
                Some((s, r)) => json!({"sig": s, "refs": r}),
                None => null(),
            }
        }
        "isEdgeDim" => json!(sd::is_edge_dim(jv::s(a, "type"), jv::s(a, "sig"))),
        "edgeEnds" => {
            let c = if let Some(id) = a.get("id") {
                jv::arr(w.sketch.get("constraints")).iter().find(|k| jv::strict_eq(k.get("id"), Some(id))).cloned().ok_or("constraint")?
            } else {
                a["c"].clone()
            };
            match sd::edge_ends(&w.sketch, &c) {
                Some(e) => json!([jv::pt2(e[0]), jv::pt2(e[1])]),
                None => null(),
            }
        }
        "ellipseOf" => {
            let e = cc_part::sketch::by_id(&w.sketch, jv::s(a, "id")).ok_or("entity")?;
            let el = sd::ellipse_of(&w.sketch, &e);
            json!({"c": jv::pt2(el.c), "a": el.a, "b": el.b, "phi": el.phi})
        }
        "noteAt" => {
            let model = if a.get("nomodel").is_some() { None } else { Some(&w.model) };
            let (at, lost) = dd::note_at(&a["note"], model, map.ok_or("map")?);
            json!({"at": jv::pt2(at), "lost": lost})
        }
        "refPoint" => {
            let m = dim_of(w, a);
            let map = map.ok_or("map")?;
            match dd::measure_dim(&m, &w.model, map, &w.data, None) {
                Some(g) => jv::pt2(dd::ref_point(&g, map)),
                None => return Err("no measure".into()),
            }
        }
        "inUnits" => {
            let m = dim_of(w, a);
            let g = dd::measure_dim(&m, &w.model, map.ok_or("map")?, &w.data, None);
            dd::in_units(Some(&a["drawing"]), &m, g).map_or(Value::Null, |g| g.to_json())
        }
        "dimText" => {
            let (m, g) = if a["dim"].is_object() {
                // the figure alone: a made-up measure
                let g0 = &a["g"];
                let g = dd::Meas {
                    shape: jv::s(g0, "shape").into(),
                    value: jv::n(g0, "value"),
                    mode: g0.get("mode").and_then(Value::as_str).map(str::to_string),
                    dia: g0.get("dia").map(|_| true),
                    driven: g0.get("driven").map(|_| true),
                    lost: jv::truthy(g0.get("lost")),
                    ..dd::Meas::default()
                };
                let g = dd::in_units(Some(&a["drawing"]), &a["dim"], Some(g.clone())).unwrap_or(g);
                let mut g = g;
                g.rules = Some(du::dim_rules(Some(&a["drawing"]), "en"));
                (a["dim"].clone(), g)
            } else {
                let m = dim_of(w, a);
                let mut g = measured(w, &m, map.ok_or("map")?, &a["drawing"], true).ok_or("no measure")?;
                if g.shape == "angle" && g.driven.is_none() && g.value == 0.0 {
                    g.value = 41.2;
                }
                (m, g)
            };
            words_json(&dd::dim_text(&m, &g))
        }
        "drawDim" => {
            let m = dim_of(w, a);
            let map = map.ok_or("map")?;
            let g = measured(w, &m, map, &a["drawing"], true).ok_or("no measure")?;
            let sheet = json!({"dimEnd": "arrow"});
            match dd::draw_dim(&m, &g, map, jv::n(a, "height"), Some(&sheet), Some(&a["drawing"])) {
                Some(d) => dig(&d.to_json()),
                None => null(),
            }
        }
        "drawMark" => {
            let map = map.ok_or("map")?;
            let mut mk = w.marks.get(jv::s(a, "mark")).cloned().unwrap_or_else(|| panic!("no mark {}", jv::s(a, "mark")));
            jv::set(&mut mk, "view", jv::s(a, "map").into());
            let set = a.get("set").filter(|s| s.get("$none").is_none());
            let res = dd::resolve_refs(&mk, &w.model, map, &w.data);
            let mut round = Vec::new();
            let s = dd::draw_mark(&mk, &res, map, set, Some(&mut round));
            dig(
                &json!({"segs": s.iter().map(|x| jv::nums(x)).collect::<Vec<_>>(), "round": round.iter().map(|x| jv::nums(x)).collect::<Vec<_>>()}),
            )
        }
        "sheetDims" => {
            let i = jv::n(a, "sheet") as usize;
            let drawing = w.sheets.get(i).ok_or("sheet")?;
            let words = if i == 1 { Some(("NTL", "NTLA")) } else { None };
            let sheet = if i == 2 { Some(json!({"dimEnd": "slash"})) } else { None };
            let r = dd::sheet_dims(drawing, &w.maps, &w.data, &w.model, words, sheet.as_ref(), "en");
            dig(&r.to_json())
        }
        _ => return Err(format!("unknown op {op}")),
    })
}

fn replay(text: &str) -> usize {
    let d: Value = serde_json::from_str(text).expect("oracle json");
    let w = world(&d["fixture"]);
    let mut bad: Vec<String> = Vec::new();
    let mut keys = 0;
    let cases = jv::arr(d.get("cases"));
    for (i, c) in cases.iter().enumerate() {
        let (op, args) = (jv::s(c, "op"), &c["args"]);
        let got = run_case(&w, op, args);
        compare(i, op, &c["out"], got, &mut bad, &mut keys);
    }
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    cases.len()
}

#[test]
fn measure_resolve_and_sketch_pieces_match_the_js() {
    assert!(replay(A) > 1000);
}
#[test]
fn units_and_figure_words_match_the_js() {
    assert!(replay(B) > 100);
}
#[test]
fn drawn_dimensions_marks_and_sheets_match_the_js() {
    assert!(replay(C) > 100);
}
