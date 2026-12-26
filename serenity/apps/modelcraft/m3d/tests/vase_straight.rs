//! JS-oracle tests for `cc_m3d::vase_straight` (vase-solid.js at modelcraft-v0.16.0, Node): `straightFacts` on 34 option sets
//! (both pieces, solid and hollow, every section and pattern, drawn bodies, the length limit at its edge, refusals),
//! `shapedMin`, `checkCommon` on nine, and the piece map (`u`, `at`, `flat`), the profile radius and the plan rings
//! (`makeRing`, with and without a shrink) of eight of them. Oracle: `node vs.mjs > data/vase_straight_oracle.json`.

mod m4common;
use cc_m3d::vase::{VaseOpts, section};
use cc_m3d::vase_straight::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/vase_straight_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
/// The oracle's option object over the JS defaults, as the Rust options.
fn opts(c: &Value) -> StraightOpts {
    let mut v = VaseOpts {
        body: "belly".into(),
        width: 90.0,
        height: 120.0,
        foot_w: Some(60.0),
        mouth_w: Some(70.0),
        wall: 2.0,
        rows: 40.0,
        n: 96.0,
        hollow: true,
        pat_count: 12.0,
        pat_depth: 0.0,
        ..VaseOpts::default()
    };
    let get = |k: &str| c.get(k);
    if let Some(x) = get("body").and_then(Value::as_str) {
        v.body = x.into();
    }
    for (k, slot) in [
        ("width", &mut v.width),
        ("height", &mut v.height),
        ("wall", &mut v.wall),
        ("n", &mut v.n),
        ("twist", &mut v.twist),
        ("patCount", &mut v.pat_count),
        ("patDepth", &mut v.pat_depth),
    ] {
        if let Some(x) = get(k) {
            *slot = num(x);
        }
    }
    if let Some(x) = get("footW") {
        v.foot_w = Some(num(x));
    }
    if let Some(x) = get("mouthW") {
        v.mouth_w = Some(num(x));
    }
    if let Some(x) = get("hollow").and_then(Value::as_bool) {
        v.hollow = x;
    }
    if let Some(x) = get("section").and_then(Value::as_str) {
        v.section = x.into();
    }
    if let Some(x) = get("sectionOpt") {
        v.section_opt = x.clone();
    }
    if let Some(x) = get("top").and_then(Value::as_str) {
        v.top = x.into();
    }
    if let Some(x) = get("topOpt") {
        v.top_opt = x.clone();
    }
    if let Some(x) = get("pattern").and_then(Value::as_str) {
        v.pattern = x.into();
    }
    if let Some(x) = get("foot") {
        v.foot_height = x["height"].as_f64().unwrap_or(0.0);
    }
    if let Some(p) = get("points").and_then(Value::as_array) {
        v.points = p.iter().map(|q| [num(&q[0]), num(&q[1])]).collect();
    }
    StraightOpts { vase: v, foot_straight: get("footStraight").map_or(0.0, num), mouth_straight: get("mouthStraight").map_or(0.0, num) }
}
fn code(e: &cc_m3d::Error) -> String {
    e.to_string().split(':').next().unwrap_or("").to_string()
}
fn end(e: &Option<EndFacts>) -> Value {
    match e {
        None => Value::Null,
        Some(f) => json!({"length": f.length, "outside": f.outside, "inside": f.inside, "fits": f.fits}),
    }
}

#[test]
fn facts() {
    let o = oracle(ORACLE);
    for r in list(&o["facts"]) {
        let got = straight_facts(&opts(&r[0]));
        match (&got, r[1].get("ok")) {
            (Ok((f, m)), Some(want)) => same(&json!({"foot": end(f), "mouth": end(m)}), want, &format!("straightFacts {}", r[0])),
            (Err(e), None) => assert_eq!(json!(code(e)), r[1]["err"], "straightFacts {}", r[0]),
            _ => panic!("straightFacts {}: {got:?} vs {}", r[0], r[1]),
        }
    }
}

#[test]
fn shaped_and_common() {
    let o = oracle(ORACLE);
    for r in list(&o["shaped"]) {
        let g = shaped_min(num(&r[0]));
        same(&if g.is_nan() { json!("NaN") } else { json!(g) }, &r[1], &format!("shapedMin {}", r[0]));
    }
    for r in list(&o["common"]) {
        let (hollow, wall, twist) = (
            r[0]["hollow"].as_bool().unwrap_or(true),
            num(&r[0]["wall"]),
            if r[0].get("twist").is_some() { num(&r[0]["twist"]) } else { 0.0 },
        );
        let got = match check_common(hollow, wall, twist) {
            Ok(()) => "ok".to_string(),
            Err(e) => code(&e),
        };
        assert_eq!(json!(got), r[1], "checkCommon {}", r[0]);
    }
}

#[test]
fn rings() {
    let o = oracle(ORACLE);
    for r in list(&o["rings"]) {
        let so = opts(&r[0]);
        let want = &r[1];
        let pf = Profile::new(&so, so.vase.wall).expect("profile");
        let n = 24;
        let null = Value::Null;
        let sec_a =
            section(&so.vase.section, n, if so.vase.section_opt.is_null() { &null } else { &so.vase.section_opt }).expect("section");
        let sec_b = if !so.vase.top.is_empty() && so.vase.top != "same" {
            section(&so.vase.top, n, if so.vase.top_opt.is_null() { &null } else { &so.vase.top_opt }).expect("top")
        } else {
            sec_a.clone()
        };
        let mk = MakeRing::new(&so.vase, n, &pf, &sec_a, &sec_b);
        let fs: Vec<f64> = list(&want["fs"]).iter().map(num).collect();
        let p = &want["part"];
        same(&json!([pf.part.a, pf.part.b]), &json!([p["a"], p["b"]]), "part lengths");
        same(&json!(pf.part.cuts), &p["cuts"], "cuts");
        same(&json!(fs.iter().map(|f| pf.part.u(*f)).collect::<Vec<_>>()), &p["u"], "u");
        same(&json!(fs.iter().map(|f| pf.part.at(*f)).collect::<Vec<_>>()), &p["at"], "at");
        same(&json!(fs.iter().map(|f| pf.part.flat(*f)).collect::<Vec<_>>()), &p["flat"], "flat");
        same(&json!(fs.iter().map(|f| pf.r(*f)).collect::<Vec<_>>()), &want["r"], "radius");
        same(&json!(fs.iter().map(|f| mk.ring(*f, 0.0)).collect::<Vec<_>>()), &want["rings"], &format!("rings {}", r[0]));
        same(&json!(fs.iter().map(|f| mk.ring(*f, 1.5)).collect::<Vec<_>>()), &want["shr"], "shrunk rings");
        same(&json!([pf.held(), mk.held()]), &want["held"], "held");
    }
}
