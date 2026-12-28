//! connections.js rules (conn_rules.rs) against the JS run under node. Oracle data: tests/data/conn_rules_oracle.json, made with
//! `node --import ./reg.mjs o_conn.mjs conn_rules_oracle.json` (o_conn.mjs imports connections.js of DetailCraft 0.17.0 with its private
//! `membersAt`, `rise`, `grooveOf`, `grooveProblems`, `columnFace`, `squareTo` exported and runs everything on framing plans with girders, skew
//! beams, near misses, a very long girder, rows of beams at one height, settings of every weld kind, seated and tube gussets, and grooves of
//! all kinds). The Rust gives the same answers.

use cc_detail::conn_rules::*;
use cc_detail::geom::frame;
use cc_detail::state::{Conn, Mem};
use serde_json::{Value, json};

fn data() -> Value {
    serde_json::from_str(include_str!("data/conn_rules_oracle.json")).unwrap_or(Value::Null)
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => close(x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w)),
        _ => a == b,
    }
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn mems(v: &Value) -> Vec<Mem> {
    arr(v).iter().map(Mem::from_value).collect()
}
fn conns(v: &Value) -> Vec<Conn> {
    arr(v).iter().map(Conn::from_json).collect()
}
fn same_ends(got: &[BeamEnd], want: &Value, name: &str) {
    let w = arr(want);
    assert_eq!(got.len(), w.len(), "{name}: count");
    for (g, w) in got.iter().zip(&w) {
        assert_eq!(g.beam, w["beam"].as_str().unwrap_or(""), "{name}");
        assert_eq!(g.end, w["end"].as_str().unwrap_or(""), "{name}");
        assert_eq!(g.column, w["column"].as_str().unwrap_or(""), "{name}");
        assert_eq!(g.face, w["face"].as_str().unwrap_or(""), "{name}");
        assert_eq!(g.girder, w["girder"].as_bool().unwrap_or(false), "{name}");
        let a = p3(&w["away"]);
        assert!(g.away.iter().zip(a).all(|(x, y)| close(*x, y)), "{name}: away");
    }
}

#[test]
fn beam_ends_at_columns_and_girders() {
    let d = data();
    let mut girders = 0;
    for j in arr(&d["joints"]) {
        let ms = mems(&j["state"]["members"]);
        let cs = conns(&j["state"]["connections"]);
        let name = j["state"]["name"].as_str().unwrap_or("");
        same_ends(&find_beam_ends(&ms, &[], None), &j["all"], name);
        let ids: Vec<String> = ms.iter().take(4).map(|m| m.id.clone()).collect();
        same_ends(&find_girder_joints(&ms, &[], Some(&ids)), &j["girders"], name);
        girders += arr(&j["girders"]).len();
        for s in arr(&j["sims"]) {
            let c = &s["c"];
            let got =
                similar_beam_ends(&ms, &cs, &[], c["type"].as_str().unwrap_or(""), c["beam"].as_str(), c["end"].as_str().unwrap_or(""));
            same_ends(&got, &s["r"], name);
        }
        let rs = arr(&j["rises"]);
        if let (Some(r0), Some(r1)) = (rs.first(), rs.get(1)) {
            assert_eq!(rise(&ms[1], "end", &ms[0]), r0.as_str().unwrap_or(""));
            assert_eq!(rise(&ms[2], "start", &ms[0]), r1.as_str().unwrap_or(""));
        }
        let ps = [[0.0, 4000.0, 3000.0], [0.0, 0.0, 3000.0], [9999.0, 9999.0, 0.0]];
        for (p, w) in ps.iter().zip(arr(&j["at"])) {
            let got: Vec<String> = members_at(&ms, *p, &ms[0].id).iter().map(|m| m.id.clone()).collect();
            let want: Vec<String> = arr(&w).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
            assert_eq!(got, want, "{name}: membersAt");
        }
    }
    assert!(girders >= 5, "{girders}");
    let ms = mems(&d["joints"][0]["state"]["members"]);
    let ids: Vec<String> = vec![ms[1].id.clone(), ms[3].id.clone()];
    same_ends(&find_beam_ends(&ms, &[], Some(&ids)), &d["joints"][0]["ids"], "ids");
}

#[test]
fn what_the_settings_hide_and_how_a_weld_is_told() {
    let d = data();
    for x in arr(&d["weld"]) {
        assert_eq!(weld_key(&x["w"]), x["key"].as_str().unwrap_or(""));
    }
    for x in arr(&d["says"]) {
        let w = &x["w"];
        let got = weld_says(w);
        let want = &x["r"];
        assert_eq!(got["s"], want["s"]);
        assert_eq!(got["e"], want["e"]);
        assert_eq!(got["where"], want["where"]);
        assert_eq!(got["size"], want["size"]);
    }
    for x in arr(&d["kind"]) {
        let c = &x["c"];
        assert_eq!(conn_kind(c), x["r"].as_str().map(str::to_string), "{c}");
    }
    for x in arr(&d["haunch"]) {
        assert_eq!(haunch_hides(&x["p"], x["k"].as_str().unwrap_or("")), x["r"].as_bool().unwrap_or(false), "{x}");
    }
    let mut hidden = 0;
    for x in arr(&d["weldHides"]) {
        let r = weld_hides(&x["p"], x["k"].as_str().unwrap_or(""), x["pre"].as_str().unwrap_or(""));
        assert_eq!(r, x["r"].as_bool().unwrap_or(false), "{x}");
        hidden += usize::from(r);
    }
    assert!(hidden > 50, "{hidden}");
    for x in arr(&d["seat"]) {
        assert_eq!(seat_hides(&x["p"], x["k"].as_str().unwrap_or("")), x["r"].as_bool().unwrap_or(false), "{x}");
    }
    for x in arr(&d["gusset"]) {
        let r = gusset_hides(
            &x["p"],
            x["k"].as_str().unwrap_or(""),
            x["kind"].as_str().unwrap_or("undefined"),
            x["onPlate"].as_bool().unwrap_or(false),
        );
        assert_eq!(r, x["r"].as_bool().unwrap_or(false), "{x}");
    }
    for x in arr(&d["slim"]) {
        let mut p = x["params"].as_object().cloned().unwrap_or_default();
        slim_params(x["type"].as_str().unwrap_or(""), &mut p);
        assert!(same(&Value::Object(p), &x["r"]), "{x}");
    }
}

#[test]
fn gussets_to_add() {
    let g = &data()["gussets"];
    let ms = mems(&g["members"]);
    let cs = conns(&g["connections"]);
    let mut some = 0;
    for r in arr(&g["runs"]) {
        let ids: Vec<String> = arr(&r["ids"]).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
        let got = gussets_for(&ms, &cs, &[], &ids);
        let want = arr(&r["r"]);
        assert_eq!(got.len(), want.len(), "{ids:?}");
        for (a, b) in got.iter().zip(&want) {
            for k in ["type", "brace", "end", "support", "params"] {
                assert_eq!(a.get(k).cloned().unwrap_or(Value::Null), b.get(k).cloned().unwrap_or(Value::Null), "{ids:?} {k}");
            }
        }
        some += want.len();
    }
    assert!(some >= 8, "{some}");
}

#[test]
fn grooves_and_what_is_wrong_with_them() {
    let d = data();
    let all = arr(&d["grooves"]);
    assert_eq!(all.len(), 144);
    let mut warned = 0;
    for x in &all {
        let (pre, t) = (x["pre"].as_str().unwrap_or(""), num(&x["T"]));
        let g = groove_of(&x["p"], pre, t);
        let w = &x["g"];
        assert_eq!(g.cjp, w["cjp"].as_bool().unwrap_or(false), "{x}");
        assert_eq!(g.pjp, w["pjp"].as_bool().unwrap_or(false), "{x}");
        assert_eq!(g.dbl, w["dbl"].as_bool().unwrap_or(false), "{x}");
        for (a, k) in [(g.bevel, "bevel"), (g.root, "root"), (g.depth, "depth"), (g.throat, "throat"), (g.land, "land"), (g.lim, "lim")] {
            assert!(close(a, num(&w[k])), "{x} {k}: {a}");
        }
        assert!(same(&g.weld, &w["weld"]), "{x}");
        let mut got: Vec<String> = Vec::new();
        groove_problems(&x["p"], pre, &g, t, &mut got);
        let want: Vec<String> = arr(&x["problems"]).iter().map(|s| s.as_str().unwrap_or("").to_string()).collect();
        assert_eq!(got.len(), want.len(), "{x}");
        warned += got.len();
    }
    assert!(warned >= 20, "{warned}");
}

#[test]
fn column_faces_and_squareness() {
    let d = data();
    let all = arr(&d["faces"]);
    assert_eq!(all.len(), 64);
    for x in &all {
        let fc = frame([0.0, 0.0, 0.0], [0.0, 0.0, 3000.0], num(&x["rot"]));
        let r = column_face(&fc, num(&x["d"]), num(&x["tw"]), p3(&x["a"]), num(&x["voff"]));
        let w = &x["r"];
        assert_eq!(r.on_web, w["onWeb"].as_bool().unwrap_or(false), "{x}");
        assert!(close(r.off, num(&w["off"])), "{x}");
        let n = p3(&w["n"]);
        assert!(r.n.iter().zip(n).all(|(a, b)| close(*a, b) || (a.is_nan() && b.is_nan()) || (*a == 0.0 && b == 0.0)), "{x}: {:?}", r.n);
        let sq = arr(&x["sq"]);
        for (i, n) in
            [[1.0, 0.0, 0.0], [std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2, 0.0], [0.0, 1.0, 0.0]].iter().enumerate()
        {
            assert_eq!(square_to("CHS", &fc, *n), sq[i][0].as_bool().unwrap_or(false), "{x}");
            assert_eq!(square_to("I", &fc, *n), sq[i][1].as_bool().unwrap_or(false), "{x}");
        }
    }
    let _ = json!(null);
}
