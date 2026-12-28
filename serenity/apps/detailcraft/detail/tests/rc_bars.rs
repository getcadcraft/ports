//! rc/bars.js (0.17: per-corner radii, hooks, cross-ties) and rc/barends.js against the JS run under node. Oracle data:
//! tests/data/rc_bars_oracle.json, made with `node --import ./reg.mjs o_bars.mjs rc_bars_oracle.json` (o_bars.mjs imports app/rc/bars.js,
//! app/rc/barends.js and app/rebar.js of DetailCraft 0.17.0; the polylines, radii, hooks, ends and cranks are chosen, several hostile).

mod common;
use cc_detail::rc::barends::{self, Crank, End, LapAt, Refusal};
use cc_detail::rc::bars::{self, EndHook, Rc, Seg};
use cc_detail::rebar::bar;
use common::{arr, close, deq, n, pts, v3};
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_bars_oracle.json")).unwrap_or(Value::Null)
}
fn rc_of(v: &Value) -> Rc {
    match v {
        Value::Array(a) => Rc::Each(a.iter().map(n).collect()),
        x => Rc::One(n(x)),
    }
}
fn rc_json(r: &Rc) -> Value {
    match r {
        Rc::One(x) => json!(x),
        Rc::Each(v) => json!(v),
    }
}

#[test]
fn segments_and_tessellation() {
    let o = oracle();
    let rows = arr(&o["seg"]);
    assert_eq!(rows.len(), 48);
    let mut arcs = 0;
    for r in &rows {
        let p = pts(&r["pts"]);
        let rc = rc_of(&r["rc"]);
        let what = format!("{} {}", r["ln"], r["rn"]);
        let segs = bars::segments(&p, &rc);
        let want = arr(&r["segs"]);
        assert_eq!(segs.len(), want.len(), "{what}");
        for (g, w) in segs.iter().zip(want.iter()) {
            match g {
                Seg::Line { a, b } => {
                    assert_eq!(w["k"], "L", "{what}");
                    deq(&json!([a, b]), &json!([w["a"], w["b"]]), &what);
                }
                Seg::Arc { a, m, b, c, r, angle, i } => {
                    arcs += 1;
                    assert_eq!(w["k"], "A", "{what}");
                    deq(&json!([a, m, b, c, r, angle, i]), &json!([w["a"], w["m"], w["b"], w["c"], w["r"], w["angle"], w["i"]]), &what);
                }
            }
        }
        assert!(close(bars::center_length(&p, &rc), n(&r["len"])), "{what}");
        for (k, seg) in [("t6", 6usize), ("t2", 2), ("t12", 12)] {
            let t = bars::tessellate(&p, &rc, seg);
            deq(&json!(t), &r[k], &format!("{what} {k}"));
        }
    }
    assert!(arcs > 40, "{arcs}");
    for r in arr(&o["radiusAt"]) {
        assert!(close(bars::radius_at(&rc_of(&r["rc"]), r["i"].as_u64().unwrap_or(0) as usize), n(&r["out"])), "{r}");
    }
}

#[test]
fn dims_hooks_ties() {
    let o = oracle();
    let rows = arr(&o["dims"]);
    assert_eq!(rows.len(), 140);
    let shapes = ["S", "L", "U", "K", "T", "T90", "CT"];
    let lines = |sn: &str| -> Vec<[f64; 3]> {
        let k = |a: &[[f64; 3]]| a.to_vec();
        match sn {
            "S" => k(&[[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]]),
            "L" => k(&[[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 500.0, 0.0]]),
            "U" => k(&[[0.0, 400.0, 0.0], [0.0, 0.0, 0.0], [800.0, 0.0, 0.0], [800.0, 400.0, 0.0]]),
            "K" => k(&[[0.0, 0.0, 0.0], [500.0, 0.0, 0.0], [500.0, 400.0, 300.0], [900.0, 400.0, 700.0]]),
            "T" => k(&[
                [107.5, 15.0, 0.0],
                [0.0, 100.0, 0.0],
                [0.0, 0.0, 0.0],
                [200.0, 0.0, 0.0],
                [200.0, 100.0, 0.0],
                [0.0, 100.0, 0.0],
                [100.0, 2.0, 0.0],
            ]),
            "T90" => k(&[
                [15.0, 100.0, 0.0],
                [0.0, 100.0, 0.0],
                [0.0, 0.0, 0.0],
                [200.0, 0.0, 0.0],
                [200.0, 100.0, 0.0],
                [0.0, 100.0, 0.0],
                [0.0, 85.0, 0.0],
            ]),
            _ => k(&[[10.0, 20.0, 0.0], [100.0, 0.0, 0.0], [800.0, 0.0, 0.0], [800.0, 90.0, 0.0]]),
        }
    };
    for r in &rows {
        let sn = r["sn"].as_str().unwrap_or("");
        assert!(shapes.contains(&sn));
        let Some(b) = bar(r["bn"].as_str().unwrap_or("")) else { panic!("bar {}", r["bn"]) };
        let rc = rc_of(&r["rc"]);
        let p = lines(sn);
        let what = format!("{} {} {}", r["bn"], sn, r["rc"]);
        deq(&bars::out_dims(sn, &p, b, &rc), &r["d"], &what);
        assert!(close(bars::cut_length(sn, &p, b, &rc), n(&r["cl"])), "{what}");
    }
    for r in arr(&o["hookAdd"]) {
        let h = r["h"].as_object().map(|h| EndHook { angle: n(&h["angle"]), tail: n(&h["tail"]), u: [0.0; 3] });
        assert!(close(bars::hook_add(n(&r["d"]), h.as_ref()), n(&r["out"])));
    }
    let lines2: Vec<(&str, Vec<[f64; 3]>)> = vec![
        ("straight", vec![[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]]),
        ("L", vec![[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 500.0, 0.0]]),
        ("U", vec![[0.0, 400.0, 0.0], [0.0, 0.0, 0.0], [800.0, 0.0, 0.0], [800.0, 400.0, 0.0]]),
        ("K3", vec![[0.0, 0.0, 0.0], [500.0, 0.0, 0.0], [500.0, 400.0, 300.0], [900.0, 400.0, 700.0]]),
    ];
    let att = arr(&o["attach"]);
    assert_eq!(att.len(), 40);
    for r in &att {
        let p = &lines2.iter().find(|(k, _)| Some(*k) == r["ln"].as_str()).map(|(_, p)| p.clone()).unwrap_or_default();
        let hooks: Vec<Option<EndHook>> = arr(&r["hooks"])
            .iter()
            .map(|h| h.as_object().map(|h| EndHook { angle: n(&h["angle"]), tail: n(&h["tail"]), u: v3(&h["u"]) }))
            .collect();
        let (out, rc) = bars::attach_hooks(p, rc_of(&r["rc"]), 25.0, [hooks[0], hooks[1]]);
        deq(&json!({ "pts": out, "rc": rc_json(&rc) }), &r["r"], &format!("{} {}", r["ln"], r["hooks"]));
    }
    let (out, _) = bars::attach_hooks(&lines2[1].1, 40.0, 25.0, [None, None]);
    assert_eq!(out.len(), 3);
    for r in arr(&o["closed"]) {
        let a = ([1.0, 2.0, 3.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let got = if r["hook"].is_null() {
            bars::closed_tie(a.0, a.1, a.2, a.3, 300.0, 400.0, 60.0, 10.0)
        } else {
            bars::closed_tie_hooked(a.0, a.1, a.2, a.3, 300.0, 400.0, 60.0, 10.0, n(&r["hook"]), n(&r["rc"]))
        };
        deq(&json!(got), &r["pts"], &format!("{} {}", r["hook"], r["rc"]));
    }
    for r in arr(&o["cross"]) {
        let a: Vec<f64> = arr(&r["a"]).iter().map(n).collect();
        let got = bars::cross_tie(&|u, v| [u, v, 0.0], a[0], a[1], a[2], a[3], a[4], a[5]);
        deq(&json!(got), &r["out"], "cross");
    }
}

fn end_json(e: &End) -> Value {
    let mut m = Map::new();
    m.insert("kind".into(), json!(e.kind));
    for (k, v) in [
        ("angle", e.angle),
        ("tail", e.tail),
        ("length", e.length),
        ("dia", e.dia),
        ("side", e.side),
        ("thick", e.thick),
        ("allow", e.allow),
    ] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    Value::Object(m)
}
fn crank_json(c: &Crank) -> Value {
    let mut m = Map::new();
    m.insert("at".into(), json!(c.at));
    m.insert("offset".into(), json!(c.offset));
    m.insert("length".into(), json!(c.length));
    m.insert("side".into(), json!(c.side));
    if c.steep {
        m.insert("steep".into(), json!(true));
    }
    match c.lap {
        Some(LapAt::At) => m.insert("lap".into(), json!(true)),
        Some(LapAt::After) => m.insert("lap".into(), json!("after")),
        None => None,
    };
    Value::Object(m)
}
fn refusal_json(r: &Refusal) -> Value {
    let mut vars = Map::new();
    for (k, v) in &r.vars {
        vars.insert((*k).to_string(), json!(v));
    }
    json!({ "ok": false, "code": r.code, "vars": vars })
}

#[test]
fn ends_cranks_and_lines() {
    let o = oracle();
    let (mut ok_e, mut bad_e) = (0, 0);
    for r in arr(&o["ends"]) {
        let got = match barends::clean_ends(&r["in"]) {
            Ok(None) => json!({ "ok": true, "ends": null }),
            Ok(Some([a, b])) => {
                ok_e += 1;
                json!({ "ok": true, "ends": [end_json(&a), end_json(&b)] })
            }
            Err(e) => {
                bad_e += 1;
                refusal_json(&e)
            }
        };
        deq(&got, &r["out"], &r["in"].to_string());
    }
    assert!(ok_e >= 5 && bad_e >= 7, "{ok_e} {bad_e}");
    let (mut ok_c, mut bad_c) = (0, 0);
    for r in arr(&o["cranks"]) {
        let got = match barends::clean_cranks(&r["in"]) {
            Ok(None) => json!({ "ok": true, "cranks": null }),
            Ok(Some(l)) => {
                ok_c += 1;
                json!({ "ok": true, "cranks": l.iter().map(crank_json).collect::<Vec<_>>() })
            }
            Err(e) => {
                bad_c += 1;
                refusal_json(&e)
            }
        };
        deq(&got, &r["out"], &r["in"].to_string());
    }
    assert!(ok_c >= 6 && bad_c >= 7, "{ok_c} {bad_c}");
    for r in arr(&o["way"]) {
        deq(&json!(barends::crank_way(v3(&r["d"]), n(&r["s"]))), &r["out"], &r["d"].to_string());
    }
    let cl = |k: &str| -> Vec<[f64; 3]> {
        match k {
            "straight" => vec![[0.0, 0.0, 0.0], [3000.0, 0.0, 0.0]],
            "L" => vec![[0.0, 0.0, 0.0], [3000.0, 0.0, 0.0], [3000.0, 800.0, 0.0]],
            "U" => vec![[0.0, 600.0, 0.0], [0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], [2000.0, 600.0, 0.0]],
            "K3" => vec![[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], [2000.0, 900.0, 300.0], [2600.0, 900.0, 900.0]],
            _ => vec![[0.0, 0.0, 0.0], [0.0, 0.0, 3000.0]],
        }
    };
    let (mut done, mut refused) = (0, 0);
    let rows = arr(&o["line"]);
    assert_eq!(rows.len(), 120);
    for r in &rows {
        let p = cl(r["ln"].as_str().unwrap_or(""));
        let cranks: Vec<Crank> = arr(&r["cs"])
            .iter()
            .map(|c| Crank {
                at: n(&c["at"]),
                offset: n(&c["offset"]),
                length: n(&c["length"]),
                side: n(&c["side"]),
                steep: c["steep"] == true,
                lap: match &c["lap"] {
                    Value::Bool(true) => Some(LapAt::At),
                    Value::String(s) if s == "after" => Some(LapAt::After),
                    _ => None,
                },
            })
            .collect();
        let what = format!("{} {} {}", r["ln"], r["rc"], r["cs"]);
        let got = match barends::crank_line(&p, rc_of(&r["rc"]), 45.0, &cranks) {
            Ok(l) => {
                done += 1;
                json!({ "ok": true, "pts": l.pts, "rc": rc_json(&l.rc), "extra": l.extra,
                    "marks": l.marks.iter().map(|m| json!({ "a": m.a, "b": m.b, "shift": m.shift, "crank": crank_json(&m.crank) })).collect::<Vec<_>>() })
            }
            Err(e) => {
                refused += 1;
                refusal_json(&e)
            }
        };
        deq(&got, &r["r"], &what);
    }
    assert!(done > 40 && refused > 20, "{done} {refused}");
    let ways = arr(&o["ways"]);
    assert_eq!(ways.len(), 9);
    for r in ways {
        let [a, b] = barends::hook_ways(&pts(&r["pts"]));
        deq(&json!([a, b]), &r["out"], &r["ln"].to_string());
    }
    for r in arr(&o["tail"]) {
        let Some(b) = bar(r["bn"].as_str().unwrap_or("")) else { panic!("bar") };
        let got = barends::table_tail(b, n(&r["a"]), r["code"].as_str().unwrap_or("aci"));
        match (got, &r["out"]) {
            (None, Value::Null) => {}
            (Some(v), w) => assert!(close(v, n(w)), "{r}"),
            (None, w) => panic!("tail none vs {w}"),
        }
    }
}
