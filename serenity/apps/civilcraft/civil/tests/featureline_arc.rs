//! featureline.js (0.17.0), the arc, stroking, construction, source, tied-slope, DXF and crossing functions, against the
//! module run under Node. Expected values are the JavaScript's own:
//!   node.sh fl_oracle.mjs > tests/data/featureline_arc_oracle.json   (a Node script that imports featureline.js, with the
//!   vendor packages stubbed and the English catalog loaded; the inputs are stored in the oracle's `in` object).

mod oracle_util;
use cc_civil::alignment::{Arc as AlArc, Element};
use cc_civil::featureline as fl;
use cc_civil::featureline_arc as fa;
use cc_civil::geo::{P2, P3};
use cc_civil::js::jnum;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/featureline_arc_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn n(v: &Value) -> f64 {
    cc_civil::js::numf(Some(v))
}
fn feat(v: &Value) -> fl::Feature {
    let mut f = fl::read_feature(v);
    f.construction = v.get("construction") == Some(&Value::Bool(true));
    f
}
fn proj(f: &fl::Feature) -> Value {
    json!({"name": f.name, "closed": f.closed, "use": f.use_, "construction": f.construction,
        "pts": f.pts.iter().enumerate().map(|(i, p)| json!({"x": jnum(p.x), "y": jnum(p.y), "z": jnum(p.z), "b": jnum(f.bulges.get(i).copied().unwrap_or(0.0))})).collect::<Vec<_>>()})
}
fn proj_opt(f: &Option<fl::Feature>) -> Value {
    f.as_ref().map_or(Value::Null, proj)
}
fn arc_json(a: &Option<fl::Arc>) -> Value {
    a.map_or(
        Value::Null,
        |a| json!({"cx": jnum(a.cx), "cy": jnum(a.cy), "r": jnum(a.r), "a0": jnum(a.a0), "sweep": jnum(a.sweep), "L": jnum(a.l)}),
    )
}
fn p(v: &Value) -> P3 {
    P3 { x: n(&v["x"]), y: n(&v["y"]), z: n(&v["z"]) }
}
fn arc_of(v: &Value) -> fl::Arc {
    fl::Arc { cx: n(&v["cx"]), cy: n(&v["cy"]), r: n(&v["r"]), a0: n(&v["a0"]), sweep: n(&v["sweep"]), l: n(&v["L"]) }
}
fn sum_flat(fl: &[fl::FlatPt]) -> Value {
    let sum = fl.iter().fold(0.0, |s, p| s + p.x + p.y * 3.0 + p.z * 5.0 + (p.v as f64) * 7.0);
    let pt = |p: Option<&fl::FlatPt>| p.map_or(Value::Null, |p| json!({"x": jnum(p.x), "y": jnum(p.y), "z": jnum(p.z), "v": p.v}));
    let vs: Vec<String> = fl.iter().map(|p| p.v.to_string()).collect();
    json!({"n": fl.len(), "sum": jnum(sum), "first": pt(fl.first()), "last": pt(fl.last()), "vs": vs.join(",")})
}

#[test]
fn cleaning_and_segments() {
    let o = oracle();
    let feats = list(&o["in"]["feats"]);
    let cf: Vec<Option<fl::Feature>> = feats.iter().map(|f| fl::clean_feature(f, "ft")).collect();
    assert_same(&o["clean"], &Value::Array(cf.iter().map(proj_opt).collect()), "clean");
    let segs: Vec<Value> = cf
        .iter()
        .map(|f| {
            let f = f.clone().expect("feature");
            Value::Array(
                fa::segments_full(&f)
                    .iter()
                    .map(|s| json!({"i": s.i, "j": s.j, "len": jnum(s.len), "chord": jnum(s.chord), "len3d": jnum(s.len3d), "dz": jnum(s.dz), "grade": s.grade.map_or(Value::Null, jnum), "arc": arc_json(&s.arc)}))
                    .collect(),
            )
        })
        .collect();
    assert_same(&o["segs"], &Value::Array(segs), "segments");
}

#[test]
fn bulge_arc_text_and_parse() {
    let o = oracle();
    let a = P3 { x: 0.0, y: 0.0, z: 0.0 };
    let b = P3 { x: 10.0, y: 0.0, z: 0.0 };
    let cases = [
        (a, b, 5.0, true),
        (a, b, 5.0, false),
        (a, b, 4.0, true),
        (a, b, 100.0, true),
        (a, a, 5.0, true),
        (a, b, 0.0, true),
        (a, b, 5.0000000001, true),
    ];
    let got: Vec<Value> = cases.iter().map(|&(a, b, r, l)| fa::bulge_for_radius(a, b, r, l).map_or(Value::Null, jnum)).collect();
    assert_same(&o["bfr"], &Value::Array(got), "bulgeForRadius");
    let cf: Vec<fl::Feature> = list(&o["in"]["feats"]).iter().map(|f| fl::clean_feature(f, "ft").expect("f")).collect();
    let mut texts = Vec::new();
    for fi in [0usize, 1, 3] {
        for i in 0..4 {
            texts.push(json!(fa::arc_text(&cf[fi], i, 2)));
        }
    }
    texts.push(json!(fa::arc_text(&cf[0], 0, 0)));
    texts.push(json!(fa::arc_text(&cf[0], 1, 4)));
    assert_same(&o["arcText"], &Value::Array(texts), "arcText");
    let mut parsed = Vec::new();
    for t in list(&o["in"]["txt"]) {
        for left in [true, false] {
            parsed.push(fa::parse_arc(t.as_str(), left).map_or(Value::Null, |(r, l)| json!({"r": jnum(r), "left": l})));
        }
    }
    assert_same(&o["parseArc"], &Value::Array(parsed), "parseArc");
}

#[test]
fn set_arc_cases() {
    let o = oracle();
    let cf: Vec<fl::Feature> = list(&o["in"]["feats"]).iter().map(|f| fl::clean_feature(f, "ft").expect("f")).collect();
    let got: Vec<Value> = list(&o["setArc"])
        .iter()
        .map(|c| {
            let fi = c["fi"].as_u64().expect("fi") as usize;
            let i = c["i"].as_u64().expect("i") as usize;
            let r = c["r"].as_f64();
            let f = fa::set_arc(&cf[fi], i, r, c["left"].as_bool().expect("left"));
            json!({"fi": c["fi"], "i": c["i"], "r": c["r"], "left": c["left"], "f": proj(&f)})
        })
        .collect();
    assert_same(&o["setArc"], &Value::Array(got), "setArc");
}

#[test]
fn nearest_and_stroked() {
    let o = oracle();
    let cf: Vec<fl::Feature> = list(&o["in"]["feats"]).iter().map(|f| fl::clean_feature(f, "ft").expect("f")).collect();
    let pts = list(&o["in"]["pts"]);
    let mut got = Vec::new();
    for fi in [0usize, 1, 3, 2, 4] {
        for q in &pts {
            let r = fa::nearest_on_feature(&cf[fi], n(&q[0]), n(&q[1]));
            got.push(r.map_or(
                Value::Null,
                |r| json!({"i": r.i, "u": jnum(r.u), "x": jnum(r.x), "y": jnum(r.y), "z": jnum(r.z), "d": jnum(r.d)}),
            ));
        }
    }
    assert_same(&o["nearest"], &Value::Array(got), "nearest");
    let ivs: Vec<f64> = list(&o["in"]["intervals"]).iter().map(n).collect();
    let mut st = Vec::new();
    for fi in [0usize, 1, 3, 4] {
        for &iv in &ivs {
            st.push(sum_flat(&fa::stroked(&cf[fi], iv)));
        }
    }
    assert_same(&o["stroked"], &Value::Array(st), "stroked");
}

#[test]
fn construction() {
    let o = oracle();
    let cf: Vec<fl::Feature> = list(&o["in"]["feats"]).iter().map(|f| fl::clean_feature(f, "ft").expect("f")).collect();
    let got = [fa::is_construction(Some(&cf[4])), fa::is_construction(Some(&cf[0])), fa::is_construction(None), fa::is_construction(None)];
    assert_same(&o["isCons"], &json!(got), "isConstruction");
    for (k, fi) in [0usize, 3, 4].iter().enumerate() {
        let f = &cf[*fi];
        let on = fa::with_construction(f, true, None);
        let was = fa::construction_was(f);
        let w = &o["withCons"][k];
        assert_eq!(w["on"]["construction"], json!(on.construction), "on {fi}");
        assert_eq!(w["on"]["use"], json!(on.use_), "on use {fi}");
        let want_was = w["on"].get("was").and_then(Value::as_str);
        assert_eq!(want_was, if f.construction { None } else { was }, "was {fi}");
        let off = fa::with_construction(&on, false, was);
        assert_eq!(w["off"]["use"], json!(off.use_), "off use {fi}");
        assert_eq!(w["off"]["construction"].as_bool().unwrap_or(false), off.construction);
        let again = fa::with_construction(f, false, None);
        assert_eq!(w["offAlready"]["use"], json!(again.use_));
    }
    let odd = fa::with_construction(
        &fl::Feature { construction: true, use_: "off".into(), ..fl::read_feature(&json!({"pts": []})) },
        false,
        Some("zzz"),
    );
    assert_eq!(o["withCons"][3]["offOdd"]["use"], json!(odd.use_));
}

#[test]
fn src_and_slope_from() {
    let o = oracle();
    let srcs = list(&o["in"]["srcs"]);
    let got: Vec<Value> = srcs.iter().map(|s| fa::clean_src(s).unwrap_or(Value::Null)).collect();
    assert_same(&o["cleanSrc"], &Value::Array(got), "cleanSrc");
    let sl = list(&o["in"]["slopes"]);
    let got: Vec<Value> = sl.iter().map(|s| fa::clean_slope_from(s).unwrap_or(Value::Null)).collect();
    assert_same(&o["cleanSlope"], &Value::Array(got), "cleanSlopeFrom");
}

#[test]
fn breakline_items() {
    let o = oracle();
    let cf: Vec<fl::Feature> = list(&o["in"]["feats"]).iter().map(|f| fl::clean_feature(f, "ft").expect("f")).collect();
    let on_surf = |x: f64, _y: f64| if (0.0..=45.0).contains(&x) { Some(1.0) } else { None };
    let mut got = Vec::new();
    for fi in [0usize, 3, 1, 4] {
        got.push(match fa::breakline_item(&cf[fi], on_surf) {
            None => Value::Null,
            Some(b) => {
                let runs: Vec<Value> = b
                    .runs
                    .iter()
                    .map(|r| {
                        let s = r.iter().fold(0.0, |s, q| s + q.x + q.y * 3.0 + q.z * 5.0);
                        json!({"n": r.len(), "sum": jnum(s), "first": r.first().map(|q| json!({"x": jnum(q.x), "y": jnum(q.y), "z": jnum(q.z)})), "last": r.last().map(|q| json!({"x": jnum(q.x), "y": jnum(q.y), "z": jnum(q.z)}))})
                    })
                    .collect();
                json!({"problems": b.problems, "runs": runs, "off": b.off, "nb": b.runs.len(), "overlay": true})
            }
        });
    }
    let b = fa::breakline_item(&cf[0], |_, _| None).expect("item");
    got.push(json!({"problems": b.problems, "off": b.off, "runs": b.runs.len()}));
    assert_same(&o["bl"], &Value::Array(got), "breaklineItem");
}

#[test]
fn cad_round_trip() {
    let o = oracle();
    let cf: Vec<fl::Feature> = list(&o["in"]["feats"]).iter().map(|f| fl::clean_feature(f, "ft").expect("f")).collect();
    let got: Vec<Value> = cf
        .iter()
        .map(|f| {
            let c = fa::cad_polyline(f);
            let s = c.pts.iter().fold(0.0, |s, q| s + q.x + q.y * 3.0 + q.z * 5.0);
            let pt = |q: Option<&P3>| q.map(|q| json!({"x": jnum(q.x), "y": jnum(q.y), "z": jnum(q.z)}));
            json!({"n": c.pts.len(), "sum": jnum(s), "first": pt(c.pts.first()), "last": pt(c.pts.last()), "closed": c.closed, "xdata": {"CADCRAFT": c.xdata}, "arcsLeft": c.arcs_left})
        })
        .collect();
    assert_same(&o["cad"], &Value::Array(got), "cadPolyline");
    // 600 arcs: the extended data stops at 500 and says how many were left
    let pts: Vec<Value> = (0..600)
        .map(|i| {
            if i < 599 {
                json!({"x": i * 3, "y": (i % 2) * 2, "z": i as f64 * 0.01, "b": 0.2})
            } else {
                json!({"x": i * 3, "y": 0, "z": 5.99})
            }
        })
        .collect();
    let f = fl::clean_feature(&json!({"name": "big", "closed": false, "use": "design", "pts": pts}), "ft").expect("big");
    let c = fa::cad_polyline(&f);
    assert_eq!(o["cadBig"]["n"], json!(c.pts.len()));
    assert_eq!(o["cadBig"]["arcsLeft"], json!(c.arcs_left));
    assert_eq!(o["cadBig"]["nx"], json!(c.xdata.len()));
    assert_same(&o["cadBig"]["firstx"], &Value::Array(c.xdata[..9].to_vec()), "big first");
    assert_same(&o["cadBig"]["lastx"], &Value::Array(c.xdata[c.xdata.len() - 3..].to_vec()), "big last");
    let rt = list(&o["in"]["rt"]);
    let got: Vec<Value> =
        rt.iter().map(|r| proj_opt(&fa::feature_from_cad(&r["v"], r["closed"].as_bool().unwrap_or(false), &r["x"], "ft"))).collect();
    assert_same(&o["fromCad"], &Value::Array(got), "featureFromCad");
}

fn element(v: &Value) -> Element {
    let pt = |q: &Value| P2 { x: n(&q["x"]), y: n(&q["y"]) };
    if v["type"] == "line" {
        Element::Line { p0: pt(&v["p0"]), p1: pt(&v["p1"]), dir: 0.0, sta: n(&v["sta"]), len: n(&v["len"]) }
    } else {
        Element::Arc(AlArc {
            p0: P2::default(),
            p1: P2::default(),
            c: pt(&v["c"]),
            r: n(&v["r"]),
            ccw: v["ccw"].as_bool().unwrap_or(false),
            delta: n(&v["delta"]),
            a0: n(&v["a0"]),
            sta: n(&v["sta"]),
            len: 0.0,
            pi: P2::default(),
            pi_index: 0,
            t: 0.0,
            e: 0.0,
            m: 0.0,
            chord: 0.0,
            dir_in: 0.0,
            dir_out: 0.0,
            sp_in: None,
            sp_out: None,
        })
    }
}

#[test]
fn cross_arc_elements() {
    let o = oracle();
    let els: Vec<Element> = list(&o["in"]["els"]).iter().map(element).collect();
    let mut got = Vec::new();
    for a in list(&o["in"]["A"]) {
        let a = arc_of(&a);
        for e in &els {
            got.push(Value::Array(fa::cross_arc_element(e, &a).iter().map(|&(t, sta)| json!({"t": jnum(t), "sta": jnum(sta)})).collect()));
        }
    }
    assert_same(&o["crossArc"], &Value::Array(got), "crossArcElement");
}
