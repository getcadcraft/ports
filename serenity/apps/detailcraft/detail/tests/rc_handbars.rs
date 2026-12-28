//! rc/handbars.js against the JS run under node. Oracle data: tests/data/rc_handbars_oracle.json, made with
//! `node --import ./reg.mjs o_hand.mjs rc_handbars_oracle.json` (o_hand.mjs imports app/rc/handbars.js and rebar.js of DetailCraft
//! 0.17.0; 18 records of every shape with hooks, fittings, cranks, flip, turned and sets along bent paths, 55 hostile records, lap plans
//! equal/at with drawing styles, two codes; every expected value is what the JS returned).

mod common;
use cc_detail::rc::barlaps::{hook_json, rc_json};
use cc_detail::rc::handbars as hb;
use cc_detail::rebar::bar;
use common::{arr, deq};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_handbars_oracle.json")).unwrap_or(Value::Null)
}
fn bar_of(name: &str) -> Option<cc_detail::rebar::Bar> {
    bar(name).cloned()
}

#[test]
fn clean_records() {
    let o = oracle();
    let (mut ok, mut no) = (0, 0);
    for c in arr(&o["clean"]) {
        let got = match hb::clean_placed(&c["in"], &bar_of) {
            Ok(r) => {
                ok += 1;
                json!({ "ok": true, "rec": r })
            }
            Err(b) => {
                no += 1;
                b.to_json()
            }
        };
        if c["out"].is_string() {
            continue;
        }
        deq(&got, &c["out"], &format!("{} {}", c["k"], c["in"]));
    }
    assert!(ok >= 25 && no >= 35, "{ok} {no}");
}

#[test]
fn local_layout_groups() {
    let o = oracle();
    for r in arr(&o["local"]) {
        let rec = &r["r"];
        let Some(b) = bar_of(rec["bar"].as_str().unwrap_or("")) else { panic!("bar") };
        let l = hb::local_pts(rec, &b, r["code"].as_str().unwrap_or("aci"));
        let sh = |s: &cc_detail::rc::barlaps::Shape| json!({ "pts": s.pts, "rc": rc_json(&s.rc), "def": s.def });
        let lc: Vec<Value> = l.loc.lap_cranks.iter().map(|c| json!({ "s0": c.s0, "s1": c.s1, "after": c.after, "by": c.by })).collect();
        let mut got = json!({
            "pts": l.loc.pts, "rc": rc_json(&l.loc.rc), "def": l.loc.def, "base": sh(&l.loc.base), "core": sh(&l.loc.core),
            "hooks": [hook_json(&l.loc.hooks[0]), hook_json(&l.loc.hooks[1])], "adds": l.loc.adds, "extra": l.loc.extra,
            "ends": l.ends, "refused": l.refused.as_ref().map(|r| hb::Bad::from(r.clone()).to_json()),
        });
        if !l.plain {
            got["lapCranks"] = json!(lc);
        }
        if got["refused"].is_null() {
            got.as_object_mut().map(|m| m.remove("refused"));
        }
        let want = r["l"].clone();
        deq(&got, &want, &format!("local {} {}", r["k"], r["code"]));
    }
    for r in arr(&o["layout"]) {
        let rec = &r["r"];
        let Some(b) = bar_of(rec["bar"].as_str().unwrap_or("")) else { panic!("bar") };
        let got = match hb::layout(rec, &b) {
            Ok(l) => json!({
                "ok": true,
                "frames": l.frames.iter().map(|f| { let mut v = json!({ "o": f.o, "x": f.x, "y": f.y, "z": f.z, "at": f.at }); if rec.get("set").is_some_and(|s| !s.is_null()) { v["corner"] = json!(f.corner); } v }).collect::<Vec<_>>(),
                "info": l.info.to_json(),
            }),
            Err(e) => e.to_json(),
        };
        deq(&got, &r["L"], &format!("layout {}", r["k"]));
    }
    for r in arr(&o["groups"]) {
        let got = hb::placed_groups(std::slice::from_ref(&r["r"]), &bar_of, None);
        deq(&json!(got), &r["g"], &format!("groups {}", r["k"]));
    }
    let recs: Vec<(String, Value)> = arr(&o["local"])
        .iter()
        .filter(|r| r["code"] == "aci")
        .map(|r| (r["k"].as_str().unwrap_or("").to_string(), r["r"].clone()))
        .collect();
    for (k, w) in arr(&o["hasEnds"]).iter().map(|p| (p[0].as_str().unwrap_or(""), p[1].clone())) {
        let want = w == json!(true);
        let got = match k {
            "odd" => hb::has_ends(&json!({ "lapPlan": { "odd": true } })),
            "share" => hb::has_ends(&json!({ "lapPlan": { "share": 3 } })),
            "at" => hb::has_ends(&json!({ "set": { "rule": { "kind": "at" } } })),
            "none" => hb::has_ends(&Value::Null),
            _ => match arr(&o["clean"]).iter().find(|c| c["k"] == k) {
                Some(c) => hb::has_ends(&c["in"]),
                None => continue,
            },
        };
        assert_eq!(got, want, "hasEnds {k}");
    }
    for p in arr(&o["isCurved"]) {
        if let Some(c) = arr(&o["clean"]).iter().find(|c| c["k"] == p[0]) {
            assert_eq!(hb::is_curved(&c["in"]), p[1] == json!(true), "isCurved {}", p[0]);
        }
    }
    for u in arr(&o["used"]) {
        if let Some(c) = arr(&o["clean"]).iter().find(|c| c["k"] == u[0]) {
            let Some(b) = bar_of(c["in"]["bar"].as_str().unwrap_or("")) else { continue };
            deq(&json!(hb::ends_used(&c["in"], &b, "aci")), &u[1], &format!("used {}", u[0]));
        }
    }
    for f in arr(&o["form"]) {
        let rc = match &f["rc"] {
            Value::Array(a) => cc_detail::rc::bars::Rc::Each(a.iter().map(common::n).collect()),
            x => cc_detail::rc::bars::Rc::One(common::n(x)),
        };
        let got = hb::form_of(&common::pts(&f["p"]), &rc, common::n(&f["def"]));
        let mut gj = Value::Null;
        if let Some(g) = got {
            gj = json!({ "key": g.key });
            if let Some(r) = g.radii {
                gj["radii"] = json!(r);
            }
            if g.space {
                gj["space"] = json!(true);
            }
        }
        deq(&gj, &f["out"], "form");
    }
    let _ = recs;
}

fn dig(g: &Value) -> Value {
    let mut g = g.clone();
    if let Some(li) = g.get("lapInfo").cloned() {
        let bars = arr(&li["bars"]);
        g["lapInfo"] = json!({
            "L": li["L"], "issues": li["issues"],
            "laps": bars.iter().map(|b| b["laps"].clone()).collect::<Vec<_>>(),
            "pieces": bars.iter().map(|b| json!(arr(&b["pieces"]).len())).collect::<Vec<_>>(),
            "shares": bars.iter().map(|b| b["share"].clone()).collect::<Vec<_>>(),
        });
    }
    g
}

#[test]
fn lapped_groups() {
    let o = oracle();
    let settings = [
        json!({ "code": "aci", "fc": 28, "fy": 420, "stock": 12000, "lapClass": "B" }),
        json!({ "code": "ec2", "fc": 30, "fy": 500, "stock": 6000, "lapArc": 15 }),
    ];
    let (mut parts, mut cases) = (0, 0);
    for r in arr(&o["lapped"]) {
        if r.get("bad").is_some() {
            continue;
        }
        let s = &settings[r["si"].as_u64().unwrap_or(0) as usize];
        let got: Vec<Value> = hb::placed_groups(std::slice::from_ref(&r["r"]), &bar_of, Some(s)).iter().map(dig).collect();
        cases += 1;
        parts += got.iter().filter(|g| g.get("part").is_some()).count();
        deq(&json!(got), &r["g"], &format!("lapped {} p{} s{}", r["k"], r["pi"], r["si"]));
    }
    assert!(cases > 60 && parts > 100, "{cases} {parts}");
}
