//! Small functions of clipboard.js, rebar.js and corbel.js against the JS run under node. Oracle data: tests/data/rc_misc_oracle.json,
//! made with `node --import ./reg.mjs o_priv1.mjs rc_misc_oracle.json` (o_priv1.mjs imports app/corbel.js and rebar.js of DetailCraft
//! 0.17.0 and, through a copy that exports them (expose.mjs), the private `rcPoints`, `moveRc`, `startersAt` and `starterWay`: six
//! member kinds, six starter layouts, eleven hook directions, 27 hostile corbel hosts, fifteen footings with starters whose hooks end
//! inside, outside or just at the footing's side, and five corbel records; every expected value is what the JS returned).

mod common;
use cc_detail::clipboard::{move_rc, rc_points};
use cc_detail::corbel::{clean_corbel, clean_corbel_host};
use cc_detail::rebar::{Starters, clean_footing, footing_problems, starter_way, starters_at};
use common::{arr, deq, n};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_misc_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn members_moved() {
    let o = oracle();
    for r in arr(&o["rc"]) {
        deq(&json!(rc_points(&r["e"])), &r["r"], "rcPoints");
    }
    for r in arr(&o["move"]) {
        let d = arr(&r["d"]);
        deq(&move_rc(&r["e"], [n(&d[0]), n(&d[1]), n(&d[2])]), &r["r"], "moveRc");
    }
}

#[test]
fn corbels_hosted() {
    let o = oracle();
    let mut ok = 0;
    for r in arr(&o["host"]) {
        let got = clean_corbel_host(Some(&r["h"]));
        if got.is_some() {
            ok += 1;
        }
        deq(&json!(got), &r["r"], &format!("{}", r["h"]));
    }
    assert_eq!(ok, 11);
    for r in arr(&o["corbel"]) {
        let got = clean_corbel(Some(&r["c"]));
        let (g, w) = (got.unwrap_or(Value::Null), &r["r"]);
        for k in ["host", "bwOwn"] {
            deq(g.get(k).unwrap_or(&Value::Null), w.get(k).unwrap_or(&Value::Null), &format!("{k} of {}", r["c"]));
        }
    }
}

#[test]
fn starters() {
    let o = oracle();
    for r in arr(&o["starters"]) {
        let s = &r["s"];
        let st = Starters {
            on: true,
            bar: "#6".into(),
            nx: n(&s["nx"]),
            ny: n(&s["ny"]),
            sx: n(&s["sx"]),
            sy: n(&s["sy"]),
            projection: 600.0,
            hook: true,
        };
        deq(&json!(starters_at(&st)), &r["r"], &format!("{s}"));
    }
    for r in arr(&o["way"]) {
        deq(&json!(starter_way(n(&r["lx"]), n(&r["ly"]))), &r["r"], &format!("{} {}", r["lx"], r["ly"]));
    }
    let (mut with_out, mut checked) = (0, 0);
    for r in arr(&o["footing"]) {
        if r["r"].get("threw").is_some() {
            continue;
        }
        let f = clean_footing(&r["r"]["f"]).map_err(|e| e.to_string());
        let Ok(f) = f else { panic!("footing refused: {}", r["spec"]) };
        let got = footing_problems(&f);
        let want = arr(&r["r"]["p"]);
        assert_eq!(got.len(), want.len(), "{}", r["spec"]);
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(g.hard, w["hard"] == json!(true));
            let key = w["text"].as_str().unwrap_or("").split('#').next().unwrap_or("");
            if key == "rebar.warn.starter-hooks-out" {
                with_out += 1;
            }
            // the Rust catalog has no "rebar.warn.starter-hooks-out" (0.17): the key stands for the text; the other key it words
            if key == "rebar.warn.starter-hooks-out" {
                assert_eq!(g.text, key);
            } else {
                assert!(!g.text.is_empty() && g.text != "rebar.warn.starter-hooks-out", "{}", g.text);
            }
        }
        checked += 1;
    }
    assert!(with_out >= 3 && checked >= 13, "{with_out} {checked}");
}
