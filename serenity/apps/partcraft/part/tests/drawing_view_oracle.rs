//! drawing-map.js, drawing-ends.js and drawing-body-hide.js (0.17.0) against the JS (with drawing-model.js viewHide, parentOf, ownHidden):
//! `node tests/drawing_view_oracle.mjs <partcraft-0.17.0>/app > tests/data/drawing_view_oracle.json`; every case is replayed.

mod common;

use cc_part::drawing_body_hide as h;
use cc_part::drawing_ends as e;
use cc_part::drawing_map as m;
use cc_part::jv;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/drawing_view_oracle.json");

fn p2(x: Option<&Value>) -> [f64; 2] {
    let l = jv::arr(x);
    let g = |i: usize| jv::as_num(l.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn p3(x: Option<&Value>) -> [f64; 3] {
    let l = jv::arr(x);
    let g = |i: usize| jv::as_num(l.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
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
fn undefined(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.as_str() != Some("$undefined"))
}
fn sorted(s: std::collections::HashSet<String>) -> Value {
    let mut v: Vec<String> = s.into_iter().collect();
    v.sort();
    json!(v)
}
fn shape(s: &e::EndShape) -> Value {
    json!({"fills": s.fills.iter().map(|f| json!({"pts": f.iter().map(|p| jv::pt2(*p)).collect::<Vec<_>>()})).collect::<Vec<_>>(),
           "segs": s.segs.iter().map(|g| jv::nums(g)).collect::<Vec<_>>()})
}

#[test]
fn drawing_view_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let fx = &root["fixtures"];
    let maps: Vec<m::ViewMap> = jv::arr(fx.get("views")).iter().map(m::ViewMap::from_json).collect();
    let dr = &fx["drawing"];
    let model = &fx["model"];
    let hide = h::body_hide_test(dr, Some(model));
    let no_table = json!({"regen": {"faces": [{"name": "a"}]}, "part": {}});
    let hide_no = h::body_hide_test(dr, Some(&no_table));
    let hide_none = h::body_hide_test(dr, None);
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let vm = || &maps[g["view"].as_u64().unwrap_or(0) as usize];
        let uv = || p2(g.get("uv"));
        let got: Result<Value, String> = match op {
            "viewMap" => Ok(json!({"w": jv::num(vm().w), "h": jv::num(vm().h)})),
            "toSheet" => Ok(jv::pt2(vm().to_sheet(uv()[0], uv()[1]))),
            "fromSheet" => Ok(jv::pt2(vm().from_sheet(uv()[0], uv()[1]))),
            "roundTrip" => {
                let s = vm().to_sheet(uv()[0], uv()[1]);
                Ok(jv::pt2(vm().from_sheet(s[0], s[1])))
            }
            "hidden" => Ok(Value::Bool(vm().hidden(uv()[0], uv()[1]))),
            "ray" => Ok(vm().ray(uv()[0], uv()[1]).map_or(Value::Null, |(o, d)| json!({"o": jv::pt3(o), "d": jv::pt3(d)}))),
            "project" => Ok(vm().project(p3(g.get("p"))).map_or(Value::Null, jv::pt2)),
            "modelToSheet" => Ok(vm().model_to_sheet(p3(g.get("p"))).map_or(Value::Null, jv::pt2)),
            "split" => Ok(Value::Array(vm().split(&segs(g.get("segs"))).iter().map(|s| jv::nums(s)).collect())),
            "splitAtBreaks" => {
                let (s, b) = if g.get("none").is_some() {
                    (vec![[0.0, 0.0, 1.0, 1.0]], Vec::new())
                } else {
                    (
                        vec![[0.0, 0.0, 100.0, 100.0], [100.0, 0.0, 0.0, 100.0]],
                        vec![
                            m::Break { axis: 'u', from: 20.0, to: 40.0 },
                            m::Break { axis: 'v', from: 30.0, to: 50.0 },
                            m::Break { axis: 'u', from: 45.0, to: 47.0 },
                        ],
                    )
                };
                Ok(Value::Array(m::split_at_breaks(&s, &b).iter().map(|s| jv::nums(s)).collect()))
            }
            "paperSize" => {
                let bx = [-10.0, -5.0, 90.0, 45.0];
                if g.get("breaks").is_some() {
                    Ok(jv::pt2(m::paper_size(
                        bx,
                        2.0,
                        &[m::Break { axis: 'u', from: 10.0, to: 60.0 }, m::Break { axis: 'v', from: 0.0, to: 4.0 }],
                    )))
                } else {
                    Ok(jv::pt2(m::paper_size(bx, 0.5, &[])))
                }
            }
            "consts" => {
                if g.get("ends").is_some() {
                    Ok(
                        json!({"END_KINDS": e::END_KINDS, "S1_KEYS": e::S1_KEYS.iter().map(|(a, b)| ((*a).to_string(), json!(b))).collect::<serde_json::Map<String, Value>>()}),
                    )
                } else {
                    Ok(json!({"BREAK_GAP": m::BREAK_GAP}))
                }
            }
            "isEnd" => Ok(Value::Bool(e::is_end(undefined(g.get("v"))))),
            "resolveEnd" => {
                let nn = |k: &str| g.get(k).filter(|x| !x.is_null());
                Ok(Value::String(e::resolve_end(nn("own"), nn("dim"), nn("sheet"), nn("drawing")).to_string()))
            }
            "resolveLeader" => {
                let nn = |k: &str| g.get(k).filter(|x| !x.is_null());
                Ok(Value::String(e::resolve_leader(undefined(nn("head")), nn("sheet"), nn("drawing")).to_string()))
            }
            "sheetEnds" => {
                if jv::s(g, "id") == "none" {
                    Ok(e::sheet_ends(None, "s1"))
                } else {
                    Ok(e::sheet_ends(
                        Some(
                            &json!({"dimEnd": "dot", "leaderEnd": "open", "s1DimEnd": "slash", "s1LeaderEnd": "none", "sheets": [{"id": "s2", "dimEnd": "none"}, {"id": "s3", "leaderEnd": "zz", "dimEnd": "open"}]}),
                        ),
                        jv::s(g, "id"),
                    ))
                }
            }
            "needsTail" => Ok(Value::Bool(e::needs_tail(jv::s(g, "k")))),
            "endShape" => {
                let (l, w) = if g.get("L").is_some() { (jv::n(g, "L"), jv::n(g, "w")) } else { (3.0, 0.9) };
                Ok(shape(&e::end_shape(jv::s(g, "kind"), p2(g.get("at")), p2(g.get("dir")), l, w)))
            }
            "putEnd" => {
                let (mut f, mut s) = (vec![vec![[9.0, 9.0]]], vec![[0.0, 0.0, 1.0, 1.0]]);
                e::put_end(&mut f, &mut s, "arrow", [1.0, 2.0], [1.0, 0.0], 3.0, 0.9);
                e::put_end(&mut f, &mut s, "open", [1.0, 2.0], [0.0, 1.0], 3.0, 0.9);
                Ok(
                    json!({"f": f.iter().map(|p| json!({"pts": p.iter().map(|q| jv::pt2(*q)).collect::<Vec<_>>()})).collect::<Vec<_>>(), "s": s.iter().map(|x| jv::nums(x)).collect::<Vec<_>>()}),
                )
            }
            "usesDrawingEnds" => Ok(Value::Bool(e::uses_drawing_ends(undefined(g.get("d"))))),
            "parentOf" => Ok(h::parent_of(Some(dr), jv::s(g, "id")).map_or(Value::Null, Value::String)),
            "ownHidden" => Ok(Value::Array(h::own_hidden(Some(dr), jv::s(g, "id")).to_vec())),
            "viewHide" => {
                if g.get("none").is_some() {
                    Ok(sorted(h::view_hide(None, "front")))
                } else {
                    Ok(sorted(h::view_hide(Some(dr), jv::s(g, "id"))))
                }
            }
            "hideView" => Ok(sorted(hide.view(jv::s(g, "view")))),
            "hideRef" => Ok(Value::Bool(hide.reference(jv::s(g, "view"), undefined(g.get("anchor"))))),
            "hideDim" => Ok(Value::Bool(hide.dim(&g["dim"]))),
            "hideItem" => Ok(Value::Bool(hide.item(&g["item"]))),
            "hideNoTable" => {
                let a = &fx["anchors"][0];
                Ok(json!([
                    hide_no.reference("front", Some(a)),
                    hide_no.dim(&json!({"view": "front", "type": "model", "src": {"f": "f1"}}))
                ]))
            }
            "hideNoModel" => {
                let a = &fx["anchors"][0];
                Ok(json!([
                    hide_none.reference("front", Some(a)),
                    hide_none.dim(&json!({"view": "front", "refs": [a]})),
                    sorted(hide_none.view("front"))
                ]))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
    );
}
