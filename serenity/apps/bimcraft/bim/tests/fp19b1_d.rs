// Oracle test for model-workplane.js (BimCraft 0.17.0) and the workplane/plane.js, curve.js maths: the pure functions, then the model
// operations replayed step by step on one model. Expected values come from the JavaScript, run through the real `op` of model-ops.js:
//   node tests/fp19b1_d_oracle.mjs tests/data <bimcraft-0.17.0 folder>   (this also writes data/fp19b1_d_base.ifc)
mod fp19f_common;
use std::sync::Arc;

use cc_bim::draw::levels::read_levels;
use cc_bim::draw::model_workplane as mw;
use cc_bim::draw::writer::W;
use cc_bim::wapi::Api;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_d_oracle.json");
const BASE: &str = include_str!("data/fp19b1_d_base.ifc");

fn n(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &J) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}
fn p2(v: &J) -> [f64; 2] {
    [n(&v[0]), n(&v[1])]
}
fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(p2).collect()).unwrap_or_default()
}
fn frame_of(v: &J) -> mw::Frame {
    mw::Frame { o: v3(&v["o"]), x: v3(&v["x"]), y: v3(&v["y"]), n: v3(&v["n"]) }
}
fn arc_of(v: &J) -> mw::Arc {
    mw::Arc {
        c: p2(&v["c"]),
        r: n(&v["r"]),
        a0: n(&v["a0"]),
        a1: n(&v["a1"]),
        ccw: v["ccw"].as_bool().unwrap_or(false),
        sweep: n(&v["sweep"]),
    }
}
fn pj(p: &[[f64; 2]]) -> J {
    J::Array(p.iter().map(|q| json!([q[0], q[1]])).collect())
}
fn strs(v: &J) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}

#[test]
fn fp19b1_workplane_pure_functions_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut bad = Vec::new();
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let (f, a) = (c["fn"].as_str().unwrap_or(""), &c["args"]);
        // the JavaScript throws a TypeError on an arc of fewer than three points (its callers check curveProblem first); Rust answers
        if c.get("throws").is_some_and(|t| !t.is_null()) {
            continue;
        }
        let got: J = match f {
            "arcThrough" => mw::arc_through(p2(&a[0]), p2(&a[1]), p2(&a[2])).map_or(J::Null, |x| x.to_json()),
            "arcPoints" => pj(&mw::arc_points(&arc_of(&a[0]), if a.get(1).is_some() { n(&a[1]) } else { 2.0 })),
            "curveProblem" => mw::curve_problem(a[0].as_str().unwrap_or(""), &pts(&a[1])).map_or(J::Null, |s| json!(s)),
            "curvePoints" => {
                pj(&mw::curve_points(a[0].as_str().unwrap_or(""), &pts(&a[1]), a.get(2).and_then(J::as_bool).unwrap_or(false)))
            }
            "curveLength" => {
                json!(mw::curve_length(a[0].as_str().unwrap_or(""), &pts(&a[1]), a.get(2).and_then(J::as_bool).unwrap_or(false)))
            }
            "frame" => mw::frame(v3(&a[0]), v3(&a[1]), a.get(2).map(v3)).map_or(J::Null, |x| x.to_json()),
            "fromPlane" => json!(mw::from_plane(&frame_of(&a[0]), n(&a[1]), n(&a[2]), n(&a[3]))),
            "toPlane" => json!(mw::to_plane(&frame_of(&a[0]), v3(&a[1]))),
            "levelPlane" => mw::level_plane(n(&a[0])).to_json(),
            other => panic!("unknown case {other}"),
        };
        if let Err(e) = fp19f_common::same(&got, &c["out"], &format!("{f}#{i}")) {
            bad.push(e);
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(10).collect::<Vec<_>>());
}

fn without_ids(v: &J, map: &[(String, String)]) -> J {
    match v {
        J::Object(m) => J::Object(
            m.iter()
                .filter(|(k, _)| !matches!(k.as_str(), "id" | "ids" | "journal" | "storey"))
                .map(|(k, x)| (k.clone(), without_ids(x, map)))
                .collect(),
        ),
        J::Array(a) => J::Array(a.iter().map(|x| without_ids(x, map)).collect()),
        J::String(s) => J::String(map.iter().find(|(r, _)| r == s).map_or_else(|| s.clone(), |(_, j)| j.clone())),
        o => o.clone(),
    }
}
fn to_rust(v: &J, map: &[(String, String)]) -> J {
    match v {
        J::Array(a) => J::Array(a.iter().map(|x| to_rust(x, map)).collect()),
        J::Object(m) => J::Object(m.iter().map(|(k, x)| (k.clone(), to_rust(x, map))).collect()),
        J::String(s) => J::String(map.iter().find(|(_, j)| j == s).map_or_else(|| s.clone(), |(r, _)| r.clone())),
        o => o.clone(),
    }
}
fn learn(map: &mut Vec<(String, String)>, ours: &J, js: &J) {
    let (Some(a), Some(b)) = (ours.as_array(), js.as_array()) else { return };
    for (x, y) in a.iter().zip(b.iter()) {
        if let (Some(r), Some(j)) = (x["guid"].as_str(), y["guid"].as_str())
            && !map.iter().any(|(rr, _)| rr == r)
        {
            map.push((r.to_string(), j.to_string()));
        }
    }
}
fn state(w: &mut W<'_>, names: &[(cc_io_ifc::model::Id, String)]) -> J {
    let wp = mw::read_work_plane(w).expect("wp").map_or(J::Null, |x| x.to_json());
    let dwp = mw::default_work_plane(w).expect("dwp").to_json();
    let refs: Vec<J> = mw::read_ref_planes(w).expect("refs").iter().map(mw::RefPlane::to_json).collect();
    let lines = mw::read_model_lines(w).expect("lines");
    let texts: Vec<J> = mw::read_model_texts(w).expect("texts").iter().map(mw::ModelText::to_json).collect();
    let z: Vec<J> = [-100.0, 0.0, 0.4, 2999.6, 3000.0, 3000.5, 5999.0, 6000.0, 9000.0]
        .iter()
        .map(|z| {
            let id = mw::storey_for_z(w, *z).expect("z");
            id.and_then(|i| names.iter().find(|(x, _)| *x == i).map(|(_, nm)| json!(nm))).unwrap_or(J::Null)
        })
        .collect();
    json!({ "wp": wp, "dwp": dwp, "refs": refs, "lines": lines.iter().map(mw::ModelLine::to_json).collect::<Vec<_>>(),
            "pts3": lines.iter().map(|l| json!(mw::line_points3(l))).collect::<Vec<_>>(), "texts": texts, "z": z })
}

#[test]
fn fp19b1_workplane_operations_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let names: Vec<(cc_io_ifc::model::Id, String)> = read_levels(&mut w).expect("levels").iter().map(|l| (l.id, l.name.clone())).collect();
    let mut map: Vec<(String, String)> = Vec::new();
    // the levels' guids are the base file's own, the same on both sides
    let mut bad: Vec<String> = Vec::new();
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let a = &to_rust(&s["args"], &map);
        let f = s["fn"].as_str().unwrap_or("");
        let got = w
            .run(|w| match f {
                "setWorkPlane" => mw::set_work_plane(w, &a[0]),
                "addRefPlane" => mw::add_ref_plane(w, &a[0]),
                "changeRefPlane" => mw::change_ref_plane(w, a[0].as_str().unwrap_or(""), &a[1]),
                "removeRefPlanes" => mw::remove_ref_planes(w, &strs(&a[0])),
                "addModelLine" => mw::add_model_line(w, &a[0]),
                "moveModelLines" => mw::move_model_lines(w, &strs(&a[0]), n(&a[1]), n(&a[2])),
                "removeModelLines" => mw::remove_model_lines(w, &strs(&a[0])),
                "addModelText" => mw::add_model_text(w, &a[0]),
                "changeModelText" => mw::change_model_text(w, a[0].as_str().unwrap_or(""), &a[1]),
                "removeModelTexts" => mw::remove_model_texts(w, &strs(&a[0])),
                other => panic!("unknown step {other}"),
            })
            .map(|(v, _)| v)
            .map_err(|e| e.0);
        let mut st = state(&mut w, &names);
        let want = &s["state"];
        for k in ["refs", "lines", "texts"] {
            learn(&mut map, &st[k], &want[k]);
        }
        st = without_ids(&st, &map);
        match (&got, s.get("throws").and_then(J::as_str)) {
            (Err(k), Some(want)) => {
                if k != want {
                    bad.push(format!("step#{i} {f}: refused with {k}, JS {want}"));
                }
            }
            (Ok(v), None) => {
                if let Err(e) =
                    fp19f_common::same(&without_ids(&v.to_json(), &map), &without_ids(&s["out"], &[]), &format!("step#{i} {f}.out"))
                {
                    bad.push(e);
                }
            }
            (g, t) => bad.push(format!("step#{i} {f}: Rust {g:?}, JS throws {t:?}")),
        }
        for k in ["wp", "dwp", "refs", "lines", "pts3", "texts", "z"] {
            let wk = if k == "z" { want[k].clone() } else { without_ids(&want[k], &[]) };
            if let Err(e) = fp19f_common::same(&st[k], &wk, &format!("step#{i} {f}.{k}")) {
                bad.push(e);
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(12).collect::<Vec<_>>());
}
