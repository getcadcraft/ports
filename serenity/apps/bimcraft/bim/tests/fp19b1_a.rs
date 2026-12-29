//! model-grids.js and model-footings.js, the rules and numbers (draw/model_grids.rs, draw/model_footings.rs). Expected values come
//! from the JavaScript (BimCraft 0.17.0), recorded in data/fp19b1_a_oracle.json by:
//!   node tests/fp19b1_a_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::draw::model_footings as mf;
use cc_bim::draw::model_grids as mg;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_a_oracle.json");

fn num(v: &J) -> f64 {
    match v {
        J::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        J::String(s) => cc_bim::js::str_num(s),
        _ => f64::NAN,
    }
}
fn p2(v: &J) -> [f64; 2] {
    [num(&v[0]), num(&v[1])]
}
fn axis(v: &J) -> mg::Axis {
    mg::Axis {
        tag: v["tag"].as_str().unwrap_or("").to_string(),
        a: p2(&v["a"]),
        b: p2(&v["b"]),
        fam: v["fam"].as_str().unwrap_or("").to_string(),
        style: v["style"].as_str().map(str::to_string),
    }
}
fn axes(v: &J) -> Vec<mg::Axis> {
    v.as_array().map(|a| a.iter().map(axis).collect()).unwrap_or_default()
}
fn dir(v: &J) -> mg::Dir {
    let (spacing, single) = match &v["spacing"] {
        J::Array(a) => (Some(a.iter().map(|x| if x.is_null() { None } else { Some(num(x)) }).collect()), false),
        J::Null => (None, false),
        x => (Some(vec![Some(num(x))]), true),
    };
    mg::Dir {
        count: if v["count"].is_null() { 0.0 } else { num(&v["count"]) },
        spacing,
        single,
        first: v["first"].as_str().map(str::to_string),
    }
}
fn ax_json(a: &mg::Axis) -> J {
    json!({ "tag": a.tag, "a": a.a, "b": a.b, "fam": a.fam })
}
fn footing(v: &J) -> mf::Footing {
    mf::Footing { at: p2(&v["at"]), width: num(&v["width"]), length: num(&v["length"]), angle: num(&v["angle"]), top: num(&v["top"]) }
}

fn run(f: &str, a: &[J]) -> Option<J> {
    let ok = |v: J| Some(json!({ "ok": v }));
    match f {
        "nextTag" => ok(json!(mg::next_tag(a[0].as_str().unwrap_or("")))),
        "tagFamily" => ok(json!(mg::tag_family(a[0].as_str().unwrap_or("")))),
        "gridLayout" => {
            let o = &a[0];
            let origin = if o["origin"].is_null() { [0.0, 0.0] } else { p2(&o["origin"]) };
            let angle = if o["angle"].is_null() { 0.0 } else { num(&o["angle"]) };
            let extend = if o["extend"].is_null() { 1500.0 } else { num(&o["extend"]) };
            ok(J::Array(mg::grid_layout(origin, angle, &dir(&o["u"]), &dir(&o["v"]), extend).iter().map(ax_json).collect()))
        }
        "gridSnap" => {
            let s = mg::grid_snap(&axes(&a[0]));
            ok(json!({ "lines": s.lines.iter().map(|l| json!({ "a": l.0, "b": l.1 })).collect::<Vec<_>>(), "points": s.points }))
        }
        "gridsInView" => ok(J::Array(
            mg::grids_in_view(&axes(&a[0]), p2(&a[1]))
                .iter()
                .map(|x| match &x.style {
                    Some(s) => json!({ "tag": x.tag, "x": x.x, "style": s }),
                    None => json!({ "tag": x.tag, "x": x.x }),
                })
                .collect(),
        )),
        "gridSpacing" => ok(match mg::grid_spacing(&axes(&a[0]), a[1].as_str().unwrap_or("")) {
            Some(s) => json!({ "from": s.from, "gap": s.gap, "n": s.n }),
            None => J::Null,
        }),
        "gridSpacingMove" => ok(match mg::grid_spacing_move(&axes(&a[0]), a[1].as_str().unwrap_or(""), num(&a[2])) {
            Some((p, q)) => json!({ "a": p, "b": q }),
            None => J::Null,
        }),
        "gridDims" => ok(J::Array(
            mg::grid_dims(&axes(&a[0]), &|mm| format!("T{}", cc_bim::js::num_str(cc_bim::js::round(mm))))
                .iter()
                .map(|d| json!({ "a": d.a, "b": d.b, "offPx": d.off_px, "text": d.text, "grid": true }))
                .collect(),
        )),
        "pileLayout" => ok(json!(mf::pile_layout(num(&a[0]), num(&a[1])))),
        "capSize" => {
            let (w, l) = mf::cap_size(num(&a[0]), num(&a[1]), num(&a[2]), a.get(3).map_or(150.0, num));
            ok(json!({ "width": w, "length": l }))
        }
        "footingPoly" => ok(json!(mf::footing_poly(&footing(&a[0])))),
        "footingAt" => {
            let l: Vec<mf::Footing> = a[0].as_array()?.iter().map(footing).collect();
            ok(match mf::footing_at(&l, p2(&a[1])) {
                Some(f) => json!(l.iter().position(|x| std::ptr::eq(x, f))),
                None => J::Null,
            })
        }
        "stripOutlines" => {
            let l: Vec<mf::Strip> = a[0]
                .as_array()?
                .iter()
                .map(|x| mf::Strip {
                    guid: x["guid"].as_str().unwrap_or("").to_string(),
                    storey: x["storey"].as_u64().unwrap_or(0),
                    a: p2(&x["a"]),
                    b: p2(&x["b"]),
                    width: num(&x["width"]),
                    top: num(&x["top"]),
                })
                .collect();
            ok(J::Array(mf::strip_outlines(&l).iter().map(|(k, p)| json!([k, p])).collect()))
        }
        "polyArea" => ok(json!(mf::poly_area(&a[0].as_array()?.iter().map(p2).collect::<Vec<_>>()))),
        "constants" => {
            let d = &mf::FOOTING_DEFAULTS;
            ok(json!({
                "d": { "kind": d.kind, "width": d.width, "length": d.length, "thickness": d.thickness, "angle": d.angle, "top": d.top, "piles": d.piles,
                       "pileDia": d.pile_dia, "pileLength": d.pile_length, "pileSpacing": d.pile_spacing, "pileKind": d.pile_kind },
                "p": { "diameter": mf::PILE_DEFAULTS.diameter, "length": mf::PILE_DEFAULTS.length, "top": mf::PILE_DEFAULTS.top, "kind": mf::PILE_DEFAULTS.kind },
                "c": mf::PILE_COUNTS, "sd": { "width": mf::STRIP_WIDTH, "thickness": mf::STRIP_THICKNESS, "top": mf::STRIP_TOP }, "k": mf::FOOTING_KINDS, "pk": mf::PILE_KINDS,
                "ps": [mf::FOOTING_PSET, mf::PILE_PSET, mg::GRID_PSET], "b": mg::BUBBLES,
                "dim": { "spacing": mg::GRID_DIM_PX_SPACING, "overall": mg::GRID_DIM_PX_OVERALL },
            }))
        }
        _ => None,
    }
}

#[test]
fn grids_and_footings_match_the_javascript() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
