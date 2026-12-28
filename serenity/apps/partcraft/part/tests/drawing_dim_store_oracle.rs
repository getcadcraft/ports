//! drawing-dim-store.js, dim-figures.js and the reading half of drawing-color.js (0.17.0) against the JS:
//! `node tests/drawing_dim_store_oracle.mjs <partcraft-0.17.0>/app > tests/data/drawing_dim_store_oracle.json`
//! (floats to 1e-9, texts exactly; the reading errors come from the English catalog).

mod common;

use cc_part::dim_figures as f;
use cc_part::drawing_color as k;
use cc_part::drawing_dim_store as s;
use cc_part::jv;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/drawing_dim_store_oracle.json");

fn und(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.as_str() != Some("$undefined"))
}
fn rd(n: f64) -> Value {
    json!({"k": "uv", "uv": [n, n + 1.0]})
}
fn doc0() -> Value {
    json!({"views": [{"id": "v3"}], "sheets": [{"id": "s7"}], "items": [{"id": "a9"}], "dims": [{"id": "m2", "view": "front", "refs": []}], "marks": [{"id": "c4"}],
        "ordinates": [{"id": "o5", "view": "top", "points": [rd(1.0), rd(2.0), rd(3.0)], "jog": {"1": 1, "2": 2, "3": 3}}],
        "notes": [{"id": "n1", "dim": "m2", "view": "front"}, {"id": "n2"}, {"id": "n3", "dim": "m9"}]})
}
fn many(n: usize, f: impl Fn(usize) -> Value) -> Vec<Value> {
    (0..n).map(f).collect()
}
fn read(d: &Value) -> Result<Value, String> {
    let mut out = json!({});
    s::read_dims(d, &mut out)?;
    Ok(out)
}
fn msg(r: Result<String, String>) -> Result<Value, String> {
    Ok(Value::String(match r {
        Ok(_) => "no error".into(),
        Err(e) => e,
    }))
}
fn edit(f: impl FnOnce(&mut Value) -> Value) -> Result<Value, String> {
    let mut d = doc0();
    let r = f(&mut d);
    Ok(json!({"d": d, "r": r}))
}

#[test]
fn dim_store_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let id = jv::s(g, "id");
        let got: Result<Value, String> = match op {
            "readColor" => Ok(k::read_color(und(g.get("v"))).map_or(Value::Null, Value::String)),
            "readColors" => Ok(k::read_colors(und(g.get("v"))).unwrap_or(Value::Null)),
            "readLineColors" => Ok(k::read_line_colors(und(g.get("v"))).unwrap_or(Value::Null)),
            "fmtNum" => Ok(Value::String(f::fmt_num(jv::n(g, "v"), und(g.get("dec")).and_then(Value::as_u64).map(|d| d as usize)))),
            "tolFields" => Ok(f::tol_fields(&g["src"])),
            "isFit" => Ok(Value::Bool(f::is_fit(und(g.get("v"))))),
            "markFields" => Ok(f::mark_fields(&g["src"])),
            "tolWords" => Ok(Value::String(f::tol_words(&g["a"]))),
            "sketchTol" => Ok(f::sketch_tol(und(g.get("c")))),
            "drawingTol" => Ok(f::drawing_tol(und(g.get("c")), jv::n(g, "value")).unwrap_or(Value::Null)),
            "spread" => {
                let items: Vec<f::SpreadItem> = jv::arr(g.get("items"))
                    .iter()
                    .map(|q| f::SpreadItem { at: jv::n(q, "at"), fixed: q.get("fixed").map(|x| x.as_f64()) })
                    .collect();
                let gap = g.get("gap").and_then(Value::as_f64).unwrap_or(f::ORD_GAP);
                Ok(json!(f::spread(&items, gap)))
            }
            "readDims" if g.get("many").is_some() => {
                let list = if g["many"] == "dims800" {
                    many(
                        800,
                        |i| json!({"id": format!("m{}", i + 1), "view": "front", "type": "h", "off": [1, 2], "refs": [rd(i as f64), rd(i as f64 + 2.0)]}),
                    )
                } else {
                    many(
                        801,
                        |i| json!({"id": format!("m{}", i + 1), "view": "front", "type": "h", "off": [1, 2], "refs": [rd(1.0), rd(2.0)]}),
                    )
                };
                read(&json!({"dims": list})).map(|o| if g["many"] == "dims800" { json!({"n": jv::arr(o.get("dims")).len()}) } else { o })
            }
            "readDims" => {
                let mut d = g["d"].clone();
                if d.get("dims").is_some_and(|x| x.as_str() == Some("$undefined")) {
                    jv::del(&mut d, "dims");
                }
                read(&d)
            }
            "readStamp" => Ok(s::read_stamp(und(g.get("s"))).unwrap_or(Value::Null)),
            "readTextHeight" => Ok(s::read_text_height(und(g.get("v"))).map_or(Value::Null, jv::num)),
            "readLabelHeight" => Ok(s::read_label_height(und(g.get("v"))).map_or(Value::Null, jv::num)),
            "readCenters" => Ok(s::read_centers(und(g.get("c"))).unwrap_or(Value::Null)),
            "consts" => Ok(
                json!({"DIM_TYPES": s::DIM_TYPES, "LINEAR": s::LINEAR, "DIR_KINDS": s::DIR_KINDS, "TOL_KINDS": s::TOL_KINDS, "MARK_KINDS": s::MARK_KINDS, "CENTER_PATTERN": s::CENTER_PATTERN,
                "CENTER_LIMITS": {"past": s::CENTER_PAST, "cross": s::CENTER_CROSS, "dash": s::CENTER_DASH}, "TEXT_HEIGHT": s::TEXT_HEIGHT, "TEXT_HEIGHT_LIMITS": s::TEXT_HEIGHT_LIMITS, "LABEL_HEIGHT": s::LABEL_HEIGHT,
                "LABEL_HEIGHT_LIMITS": s::LABEL_HEIGHT_LIMITS, "MAX_DIMS": s::MAX_DIMS, "MAX_MARKS": s::MAX_MARKS, "MAX_ORDINATES": s::MAX_ORDINATES, "MAX_ORD_POINTS": s::MAX_ORD_POINTS,
                "ORD_TEXT": f::ORD_TEXT, "ORD_GAP": f::ORD_GAP, "TOL_KEYS": f::TOL_KEYS, "MARK_KEYS": f::MARK_KEYS}),
            ),
            "usesAlongDims" => Ok(Value::Bool(s::uses_along_dims(und(g.get("d"))))),
            "usesBoltCircle" => Ok(Value::Bool(s::uses_bolt_circle(und(g.get("d"))))),
            "usesDimExtras" => Ok(Value::Bool(s::uses_dim_extras(und(g.get("d"))))),
            "nextOf" => edit(|d| json!([s::next_of(d, "m"), s::next_of(d, "c")])),
            "addDim" if g.get("many").is_some() => {
                let mut d = json!({"dims": many(800, |i| json!({"id": format!("m{}", i + 1)}))});
                msg(s::add_dim(&mut d, &json!({})))
            }
            "addMark" if g.get("many").is_some() => {
                let mut d = json!({"marks": many(800, |i| json!({"id": format!("c{}", i + 1)}))});
                msg(s::add_mark(&mut d, &json!({})))
            }
            "addOrdinate" if g.get("many").is_some() => {
                let mut d = json!({"ordinates": many(100, |i| json!({"id": format!("o{}", i + 1)}))});
                msg(s::add_ordinate(&mut d, &json!({})))
            }
            "addOrdPoint" if g.get("many").is_some() => {
                let mut d = json!({"ordinates": [{"id": "o1", "points": many(200, |i| rd(i as f64))}]});
                msg(s::add_ord_point(&mut d, "o1", &rd(1.0)).map(|()| String::new()))
            }
            "addDim" => edit(|d| s::add_dim(d, &g["def"]).map_or(Value::Null, Value::String)),
            "addMark" if g.get("twice").is_some() => edit(|d| {
                json!([
                    s::add_mark(d, &json!({"kind": "center"})).unwrap_or_default(),
                    s::add_mark(d, &json!({"kind": "axis"})).unwrap_or_default(),
                    s::next_of(d, "x")
                ])
            }),
            "addMark" => edit(|d| s::add_mark(d, &g["def"]).map_or(Value::Null, Value::String)),
            "removeDim" => edit(|d| {
                s::remove_dim(d, id);
                Value::Null
            }),
            "removeMark" => edit(|d| {
                s::remove_mark(d, id);
                Value::Null
            }),
            "removeOrdinate" => edit(|d| {
                s::remove_ordinate(d, id);
                Value::Null
            }),
            "addOrdinate" => edit(|d| s::add_ordinate(d, &g["def"]).map_or(Value::Null, Value::String)),
            "addOrdPoint" => edit(|d| {
                let _ = s::add_ord_point(d, id, &rd(9.0));
                Value::Null
            }),
            "removeOrdPoint" => edit(|d| {
                s::remove_ord_point(d, id, jv::n(g, "n"));
                Value::Null
            }),
            "dropFramesOf" => edit(|d| {
                s::drop_frames_of(d);
                Value::Null
            }),
            "pruneFrames" if g.get("other").is_some() => {
                let mut o = json!({"dims": [{"id": "m1", "view": "top"}, {"id": "m2", "view": "front"}], "notes": [{"dim": "m1", "view": "front"}, {"dim": "m2", "view": "front"}, {"dim": "m3"}, {}]});
                s::prune_frames(&mut o);
                edit(|_| o)
            }
            "pruneFrames" => edit(|d| {
                let mut o = d.clone();
                s::prune_frames(&mut o);
                o
            }),
            "dimById" => Ok(s::dim_by_id(Some(&doc0()), id).cloned().unwrap_or(Value::Null)),
            "markById" => Ok(s::mark_by_id(Some(&doc0()), id).cloned().unwrap_or(Value::Null)),
            "ordById" => Ok(s::ord_by_id(Some(&doc0()), id).cloned().unwrap_or(Value::Null)),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
