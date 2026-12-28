//! rc/laps.js (0.17: places by layer and by bar, share at a section, pieces with their own lap lengths), rc/crossties.js and
//! rc/loose.js (`bendKey`, T90, per-corner radii) against the JS run under node. Oracle data: tests/data/rc_laps_ties_oracle.json,
//! made with `node --import ./reg.mjs o_rc2.mjs rc_laps_ties_oracle.json` (o_rc2.mjs imports app/rc/laps.js, crossties.js, loose.js,
//! the old equal-step `pieces` of elements.js and app/rebar.js of DetailCraft 0.17.0).

mod common;
use cc_detail::rc::crossties::{self, CrossTies, Place, Placed};
use cc_detail::rc::laps;
use cc_detail::rc::loose::{self, BarSize};
use cc_detail::rebar::bar;
use common::{arr, close, deq, n, pts};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_laps_ties_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn lap_plans_places_and_runs() {
    let o = oracle();
    let clean = arr(&o["clean"]);
    assert_eq!(clean.len(), 12);
    let mut plans: Vec<Value> = Vec::new();
    for c in &clean {
        let got = laps::clean_lap_plan(&c["in"]);
        deq(&got, &c["out"], &c["in"].to_string());
        plans.push(got);
    }
    let places = arr(&o["places"]);
    assert_eq!(places.len(), 144);
    let mut given = 0;
    for p in &places {
        let pi = p["pi"].as_u64().unwrap_or(0) as usize;
        let got = laps::bar_places(&plans[pi], p["role"].as_str().unwrap_or(""), n(&p["idx"]));
        match (got, &p["out"]) {
            (None, Value::Null) => {}
            (Some(v), w) => {
                given += 1;
                deq(&json!(v), w, &p.to_string());
            }
            (None, w) => panic!("none vs {w}"),
        }
    }
    assert!(given > 10);
    for r in arr(&o["shareAt"]) {
        let lists: Vec<Vec<f64>> = arr(&r["l"]).iter().map(|l| arr(l).iter().map(n).collect()).collect();
        assert!(close(laps::lap_share_at(n(&r["c"]), &lists, n(&r["L"])), n(&r["out"])), "{r}");
    }
    for r in arr(&o["runPieces"]) {
        let a = arr(&r["a"]);
        let cs: Vec<f64> = arr(&a[2]).iter().map(n).collect();
        let lens: Vec<f64> = arr(&a[3]).iter().map(n).collect();
        deq(&json!(laps::run_pieces(n(&a[0]), n(&a[1]), &cs, &lens)), &r["out"], &r.to_string());
    }
    let (mut centres, mut issues) = (0, 0);
    let rows = arr(&o["plan"]);
    assert_eq!(rows.len(), 288);
    for r in &rows {
        let pi = r["pi"].as_u64().unwrap_or(0) as usize;
        let mut input = r["b"].clone();
        input["plan"] = plans[pi].clone();
        input["index"] = r["index"].clone();
        input["n"] = r["n"].clone();
        input["role"] = r["role"].clone();
        let got = laps::plan_run(&input);
        centres += arr(&got["centres"]).len();
        issues += arr(&got["issues"]).len();
        deq(&got, &r["r"], &format!("{} {} {}", r["pi"], r["b"], r["role"]));
    }
    assert!(centres > 200 && issues > 5, "{centres} {issues}");
}

fn place_of(v: &Value) -> Placed {
    Placed {
        w: arr(&v["w"]).iter().map(|x| n(x) as usize).collect(),
        d: arr(&v["d"]).iter().map(|x| n(x) as usize).collect(),
        sw: n(&v["sw"]),
        sd: n(&v["sd"]),
    }
}
#[test]
fn cross_ties() {
    let o = oracle();
    for r in arr(&o["ctClean"]) {
        let l = &r["long"];
        let got = match crossties::clean_cross_ties(&r["in"], n(&l["nw"]), n(&l["nd"])) {
            None => Value::Null,
            Some(CrossTies::Auto) => json!({ "mode": "auto" }),
            Some(CrossTies::Hand { w, d }) => json!({ "mode": "hand", "w": w, "d": d }),
        };
        deq(&got, &r["out"], &r["in"].to_string());
    }
    for r in arr(&o["ctNeed"]) {
        let got = crossties::cross_ties_needed(n(&r["n"]), n(&r["s"]), n(&r["db"]), r["code"].as_str().unwrap_or(""));
        deq(&json!(got), &r["out"], &r.to_string());
    }
    let mut bars_placed = 0;
    for r in arr(&o["ctPlace"]) {
        let (Some(tb), Some(lb)) = (bar(r["tbn"].as_str().unwrap_or("")), bar(r["lbn"].as_str().unwrap_or(""))) else { panic!("bars") };
        let ct = match r["ct"]["mode"].as_str() {
            Some("auto") => Some(CrossTies::Auto),
            Some("hand") => Some(CrossTies::Hand {
                w: arr(&r["ct"]["w"]).iter().map(|x| n(x) as usize).collect(),
                d: arr(&r["ct"]["d"]).iter().map(|x| n(x) as usize).collect(),
            }),
            _ => None,
        };
        let dims = &r["dims"];
        let levels = [50.0, 200.0, 350.0];
        let p = Place {
            tie_bar_name: r["tbn"].as_str().unwrap_or(""),
            cover: 40.0,
            w: n(&dims["w"]),
            d: n(&dims["d"]),
            nw: n(&dims["nw"]),
            nd: n(&dims["nd"]),
            cross_ties: ct.as_ref(),
            tb,
            lb,
            code: r["code"].as_str().unwrap_or(""),
            xm: n(&r["xm"]),
            ym: n(&r["ym"]),
            levels: &levels,
            rc: 30.0,
        };
        let mut log: Vec<Value> = Vec::new();
        let x = crossties::place_cross_ties(
            &mut |role, b, shape, pts, rc| log.push(json!([role, b, shape, pts, rc])),
            &|x, y, z| [x, y, z],
            &p,
        );
        bars_placed += log.len();
        deq(&json!({ "w": x.w, "d": x.d, "sw": x.sw, "sd": x.sd }), &r["X"], "X");
        deq(&Value::Array(log), &r["log"], &format!("{} {}", r["code"], r["ct"]));
        let c0 = crossties::cross_tie_checks(n(&dims["nw"]), n(&dims["nd"]), &x, lb.db, r["code"] == "aci");
        let c1 = crossties::cross_tie_checks(n(&dims["nw"]), n(&dims["nd"]), &x, lb.db, r["code"] != "aci");
        deq(&json!([c0, c1]), &r["checks"], "checks");
    }
    assert!(bars_placed > 100, "{bars_placed}");
    let mut found = 0;
    for r in arr(&o["ctChecks"]) {
        let a = arr(&r["a"]);
        let x = Placed {
            w: arr(&a[2]).iter().map(|v| n(v) as usize).collect(),
            d: arr(&a[3]).iter().map(|v| n(v) as usize).collect(),
            sw: n(&a[4]),
            sd: n(&a[5]),
        };
        let got = crossties::cross_tie_checks(n(&a[0]), n(&a[1]), &x, 25.0, r["aci"] == true);
        found += got.len();
        deq(&json!(got), &r["out"], &r.to_string());
        let _ = place_of(&json!({ "w": [], "d": [], "sw": 0, "sd": 0 }));
    }
    assert!(found >= 8);
}

#[test]
fn loose_bars() {
    let o = oracle();
    for r in arr(&o["loose"]) {
        let p = pts(&r["pts"]);
        assert_eq!(loose::classify(&p), r["cls"].as_str().unwrap_or(""), "{}", r["k"]);
        let key: Vec<Value> = loose::bend_key(&p).iter().map(|b| json!({ "a": b.a, "d": b.d })).collect();
        deq(&Value::Array(key), &r["key"], &r["k"].to_string());
    }
    let sizes = vec![BarSize { name: "#5".into(), db: 15.9 }, BarSize { name: "H16".into(), db: 16.0 }];
    let mut kept = 0;
    for r in arr(&o["clean_loose"]) {
        let got = loose::clean_loose(&r["in"], &sizes);
        if got.as_ref().is_some_and(|g| g.get("radii").is_some()) {
            kept += 1;
        }
        deq(&got.unwrap_or(Value::Null), &r["out"], &r["in"].to_string());
    }
    assert_eq!(kept, 3);
}
