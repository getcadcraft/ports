//! rcBuild with the dapped ends, corbels and hand bars placed on members (placed-rc.js `placedOf`, `placedChecks`, `nibsOver`), cleanRc with hand bars,
//! `roleText` through the schedule and rcAnchor of a hand bar, of rc-detail.js of 0.17.0 against the JS under node: 10 structures with 2 to 4 members, dapped
//! ends and corbels (some seated on each other), 6 cleanRc inputs, 33 anchors. Oracle: `DC_APP=<0.17.0 app folder> DC_TMP=<scratch folder> DC_KEYONLY=1 node
//! --import ./reg.mjs o_rcbuild17.mjs ../data/rc_build_placed_017_oracle.json ../data/rc_handbars_oracle.json`, run in tests/oracle_js (the JS i18n gives
//! the key alone, as `t` does here).

mod common;
use cc_detail::placed_rc::{nibs_over, placed_of};
use cc_detail::rc_detail::{clean_rc, rc_anchor, rc_build};
use common::{arr, deq};
use serde_json::{Value, json};

fn key_t(k: &str, _: Option<&Value>) -> String {
    k.to_string()
}

#[test]
fn rc_build_with_placed_details() {
    let o: Value = serde_json::from_str(include_str!("data/rc_build_placed_017_oracle.json")).unwrap_or(Value::Null);
    // cleanRc: bars placed by hand are kept (or counted in the warning), the key only when there are some
    for (i, c) in arr(&o["clean"]).iter().enumerate() {
        let got = clean_rc(&c["j"]);
        deq(&got, &c["rc"], &format!("clean {i}"));
    }
    let (mut seats, mut checks) = (0, 0);
    for (i, b) in arr(&o["build"]).iter().enumerate() {
        let rb = rc_build(&b["state"], &key_t);
        let at = format!("build {i}");
        let items: Vec<Value> = arr(&rb["items"])
            .iter()
            .map(|it| {
                let groups: Vec<Value> = arr(&it["res"]["groups"])
                    .iter()
                    .map(|g| {
                        json!([
                            g["role"],
                            g["bar"],
                            g.get("count").cloned().unwrap_or(Value::Null),
                            cc_detail::js::round(g["length"].as_f64().unwrap_or(0.0)),
                            g["polys"].as_array().map_or(0, Vec::len)
                        ])
                    })
                    .collect();
                json!({
                    "id": it["el"]["id"], "checks": it["checks"], "groups": groups,
                    "body": { "issues": it["res"]["body"].get("issues").cloned().unwrap_or(Value::Null), "size": it["res"]["body"]["size"] },
                    "info": it["res"]["info"].get("placedError").cloned().unwrap_or(Value::Null),
                })
            })
            .collect();
        deq(&Value::Array(items), &b["items"], &format!("{at} items"));
        deq(&rb["hand"], &b["hand"], &format!("{at} hand"));
        deq(&rb["seats"], &b["seats"], &format!("{at} seats"));
        deq(&rb["placed"], &b["placed"], &format!("{at} placed"));
        deq(&rb["schedule"]["rows"], &b["schedule"]["rows"], &format!("{at} schedule rows"));
        let keys: Vec<&str> = rb["byId"].as_object().into_iter().flatten().map(|(k, _)| k.as_str()).collect();
        assert_eq!(json!(keys), b["byIdKeys"], "{at} byId keys");
        for it in arr(&rb["items"]) {
            assert_eq!(rb["byId"][it["el"]["id"].as_str().unwrap_or("")], it, "{at}: byId holds the checked item");
        }
        // nibsOver
        let state = &b["state"];
        let els = arr(&state["rc"]["elements"]);
        if let (Some(col), Some(cb)) = (els.get(1), arr(&state["corbels"]).first()) {
            let placed = placed_of(state);
            deq(&Value::Array(nibs_over(state, &placed, col, cb)), &b["nibs"], &format!("{at} nibsOver"));
        }
        seats += arr(&rb["seats"]).len();
        checks += arr(&rb["items"]).iter().map(|i| arr(&i["checks"]).len()).sum::<usize>();
    }
    assert!(seats >= 3 && checks > 300, "{seats} seats, {checks} checks");
    // rcAnchor of a bar placed by hand: a set's first path point, else its frame's origin
    let rc = &o["anchorRc"];
    let state = json!({ "rc": rc });
    for a in arr(&o["anchors"]) {
        let r = json!({ "kind": "rchand", "id": a["id"] });
        deq(&rc_anchor(&state, Some(&r)), &a["anchor"], &format!("anchor {}", a["id"]));
    }
}
