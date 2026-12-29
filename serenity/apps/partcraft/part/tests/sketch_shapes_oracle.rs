//! sketch-shapes.js (0.17.0) against the JS: `tests/sketch_shapes_oracle.mjs` saved every answer and the sketch each call left behind.
//!   node tests/sketch_shapes_oracle.mjs <app dir> tests/data/sketch_shapes_oracle.json

mod fp19b;

use cc_part::jv;
use cc_part::sketch::At;
use cc_part::sketch_shapes as H;
use fp19b::{arr2, err, replay};

/// `replay` unwraps `{ ok }` on the JS side, so the Rust answer is given bare.
fn ok(v: Value) -> Value {
    v
}
use serde_json::Value;

const DATA: &str = include_str!("data/sketch_shapes_oracle.json");

fn at(v: &Value) -> At {
    match v.as_str() {
        Some(id) => At::Id(id.to_string()),
        None => At::Xy(arr2(Some(v))),
    }
}
fn pt(p: [f64; 2]) -> Value {
    jv::pt2(p)
}
fn opt<T>(r: Option<T>, f: impl Fn(T) -> Value) -> Value {
    r.map_or(Value::Null, f)
}
fn cg(r: Option<([f64; 2], f64)>) -> Value {
    opt(r, |(c, r)| jv::obj(vec![("c", pt(c)), ("r", jv::num(r))]))
}
fn picks(v: &Value) -> Vec<(String, [f64; 2])> {
    jv::arr(Some(v))
        .iter()
        .map(|p| (jv::arr(Some(p)).first().and_then(Value::as_str).unwrap_or("").to_string(), arr2(jv::arr(Some(p)).get(1))))
        .collect()
}
fn ids(v: &Value) -> Vec<String> {
    jv::arr(Some(v)).iter().filter_map(|x| x.as_str().map(str::to_string)).collect()
}

/// A call on a sketch: `{ ret, sk }` after, or the error text.
fn on_sketch(i: &Value, f: impl Fn(&mut Value, &[Value]) -> Result<Value, String>) -> Value {
    let mut sk = i.get("sk").cloned().unwrap_or(Value::Null);
    let args = jv::arr(i.get("args")).to_vec();
    match f(&mut sk, &args) {
        Ok(ret) => ok(jv::obj(vec![("ret", ret), ("sk", sk)])),
        Err(e) => err(e),
    }
}

fn num(a: &[Value], k: usize) -> f64 {
    jv::as_num(a.get(k)).unwrap_or(f64::NAN)
}
fn first_line(a: &[Value], k: usize) -> Option<String> {
    a.get(k).and_then(Value::as_str).map(str::to_string)
}

fn run(f: &str, i: &Value) -> Option<Value> {
    let (a, b, c) = (arr2(i.get("a")), arr2(i.get("b")), arr2(i.get("c")));
    Some(match f {
        "circle2P" => ok(cg(H::circle_2p(a, b))),
        "circle3P" => ok(cg(H::circle_3p(a, b, c))),
        "polygonOnEdge" => ok(opt(H::polygon_on_edge(a, b, jv::n(i, "n")), |(c, v)| jv::obj(vec![("c", pt(c)), ("v", pt(v))]))),
        "slotOverall" => ok(opt(H::slot_overall(a, b, jv::n(i, "w")), |cs| Value::Array(vec![pt(cs[0]), pt(cs[1])]))),
        "slotCentre" => {
            let cs = H::slot_centre(arr2(i.get("c")), b);
            ok(Value::Array(vec![pt(cs[0]), pt(cs[1])]))
        }
        "clipEndless" => {
            let bx = jv::arr(i.get("box")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect::<Vec<_>>();
            ok(opt(H::clip_endless(a, b, [bx[0], bx[1], bx[2], bx[3]]), |s| Value::Array(vec![pt(s[0]), pt(s[1])])))
        }
        "ellipseBox" => match H::ellipse_box(a, b) {
            Ok((c, m, r)) => ok(jv::obj(vec![("c", pt(c)), ("m", pt(m)), ("r", jv::num(r))])),
            Err(e) => err(e),
        },
        "addCenterRect" => on_sketch(i, |sk, a| H::add_center_rect(sk, &at(&a[0]), &at(&a[1]))),
        "add3PointRect" => on_sketch(i, |sk, a| H::add_3point_rect(sk, &at(&a[0]), &at(&a[1]), &at(&a[2]))),
        "addRoundedRect" => on_sketch(i, |sk, a| H::add_rounded_rect(sk, &at(&a[0]), &at(&a[1]), num(a, 2))),
        "tangentCircle" => on_sketch(i, |sk, a| Ok(cg(H::tangent_circle(sk, &picks(&a[0]))))),
        "addTangentCircle" => on_sketch(i, |sk, a| H::add_tangent_circle(sk, &picks(&a[0]))),
        "addPolygonOnEdge" => on_sketch(i, |sk, a| H::add_polygon_on_edge(sk, &at(&a[0]), &at(&a[1]), num(a, 2))),
        "addPolygonAround" => on_sketch(i, |sk, a| H::add_polygon_around(sk, &at(&a[0]), &at(&a[1]), num(a, 2))),
        "addSlotOverall" => on_sketch(i, |sk, a| H::add_slot_overall(sk, &at(&a[0]), &at(&a[1]), num(a, 2))),
        "addSlotFromCentre" => on_sketch(i, |sk, a| H::add_slot_from_centre(sk, &at(&a[0]), &at(&a[1]), num(a, 2))),
        "addArcSlot" => on_sketch(i, |sk, a| {
            H::add_arc_slot(sk, &at(&a[0]), &at(&a[1]), &at(&a[2]), num(a, 3), a.get(4).and_then(Value::as_bool).unwrap_or(true))
        }),
        "addMidLine" => on_sketch(i, |sk, a| H::add_mid_line(sk, &at(&a[0]), &at(&a[1]))),
        "cornerLines" => on_sketch(i, |sk, a| {
            let id = a[0].as_str().unwrap_or("");
            Ok(Value::Array(
                H::corner_lines(sk, id)
                    .iter()
                    .map(|e| {
                        jv::obj(vec![
                            ("line", e.line.as_str().into()),
                            ("mine", e.mine.as_str().into()),
                            ("other", e.other.as_str().into()),
                        ])
                    })
                    .collect(),
            ))
        }),
        "cornerAngle" => on_sketch(i, |sk, a| Ok(opt(H::corner_angle(sk, a[0].as_str().unwrap_or("")), jv::num))),
        "chamferCorner" => {
            on_sketch(i, |sk, a| H::chamfer_corner(sk, a[0].as_str().unwrap_or(""), num(a, 1), num(a, 2), first_line(a, 3).as_deref()))
        }
        "chamferAngle" => {
            on_sketch(i, |sk, a| H::chamfer_angle(sk, a[0].as_str().unwrap_or(""), num(a, 1), num(a, 2), first_line(a, 3).as_deref()))
        }
        "chamferSecond" => on_sketch(i, |sk, a| H::chamfer_second(sk, a[0].as_str().unwrap_or(""), num(a, 1), num(a, 2)).map(jv::num)),
        "xlineLength" => on_sketch(i, |sk, _| Ok(jv::num(H::xline_length(sk)))),
        "addXLine" => on_sketch(i, |sk, a| H::add_xline(sk, &at(&a[0]), arr2(a.get(1)))),
        "bisector" => on_sketch(i, |sk, a| {
            let toward = a.get(2).filter(|x| !x.is_null()).map(|x| arr2(Some(x)));
            Ok(opt(H::bisector(sk, a[0].as_str().unwrap_or(""), a[1].as_str().unwrap_or(""), toward), |(p, d)| {
                jv::obj(vec![("p", pt(p)), ("dir", opt(d, pt))])
            }))
        }),
        "tangentAt" => on_sketch(i, |sk, a| {
            Ok(opt(H::tangent_at(sk, a[0].as_str().unwrap_or(""), arr2(a.get(1))), |(p, d)| jv::obj(vec![("p", pt(p)), ("dir", pt(d))])))
        }),
        "findRect" => on_sketch(i, |sk, a| Ok(opt(H::find_rect(sk, &ids(&a[0])), |l| jv::strs(&l)))),
        "rectState" => on_sketch(i, |sk, a| {
            Ok(opt(H::rect_state(sk, &ids(&a[0])), |(l, lv)| jv::obj(vec![("lines", jv::strs(&l)), ("level", lv.into())])))
        }),
        "rectRelations" => on_sketch(i, |sk, a| H::rect_relations(sk, &ids(&a[0]), a[1].as_str().unwrap_or(""))),
        _ => return None,
    })
}

#[test]
fn sketch_shapes_match_js() {
    let (seen, bad) = replay(DATA, &|f, i| run(f, i));
    assert!(bad.is_empty(), "{} of {seen} mismatches:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(seen > 340);
}
