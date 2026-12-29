//! issues.js (0.17.0) and navis/bcf.js `newUuid` / `isUuid` against the modules run under Node. Expected values are the
//! JavaScript's own:
//!   node.sh iss_oracle.mjs > tests/data/issues_oracle.json     (TZ=UTC, `crypto.randomUUID` replaced by a counter, `new Date()`
//!   fixed at 2024-05-06T07:08:09.123Z so the "now" fallbacks are reproducible; inputs are stored in the oracle's `in` object)
//!   node.sh nu_oracle.mjs > tests/data/navis_uuid_oracle.json (the fallback uuid maker fed fixed bytes).

mod oracle_util;
use cc_civil::issues as iss;
use cc_civil::js::jnum;
use oracle_util::assert_same;
use serde_json::{Value, json};

const NOW: f64 = 1_714_979_289_123.0;
fn oracle() -> Value {
    serde_json::from_str(include_str!("data/issues_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn counter() -> impl FnMut() -> String {
    let mut n = 0u64;
    move || {
        n += 1;
        format!("00000000-0000-4000-8000-{n:012}")
    }
}
fn ms(s: &str) -> f64 {
    iss::parse_iso(s).expect("iso")
}

#[test]
fn constants_pins_and_stations() {
    let o = oracle();
    assert_eq!(o["consts"]["STATES"], json!(iss::STATES));
    assert_eq!(o["consts"]["PIN_KINDS"], json!(iss::PIN_KINDS));
    assert_eq!(
        o["consts"]["LIMITS"],
        json!({"issues": iss::LIMIT_ISSUES, "comments": iss::LIMIT_COMMENTS, "text": iss::LIMIT_TEXT, "title": iss::LIMIT_TITLE})
    );
    let defs: Vec<Value> = iss::LAYER_DEFS.iter().map(|d| json!([d.0, d.1, d.2])).collect();
    assert_same(&o["consts"]["LAYER_DEFS"], &Value::Array(defs), "LAYER_DEFS");
    // cleanPin through makeIssue
    let pins = list(&o["in"]["pins"]);
    let got: Vec<Value> = pins
        .iter()
        .map(|p| {
            iss::make_issue(&iss::NewIssue { id: "i1", title: "t", pin: Some(p), ..Default::default() }, &mut counter(), NOW)["pin"].clone()
        })
        .collect();
    assert_same(&o["pinsViaMake"], &Value::Array(got), "cleanPin");
    let pa = list(&o["in"]["pinAt"]);
    let got: Vec<Value> = pa
        .iter()
        .map(|c| {
            let x = c[0].as_f64().unwrap_or(f64::NAN);
            let y = c[1].as_f64().unwrap_or(f64::NAN);
            let kind = c[2]["kind"].as_str().unwrap_or("plan");
            iss::pin_at(x, y, kind, c[2]["z"].as_f64(), c[2].get("ref")).unwrap_or(Value::Null)
        })
        .collect();
    assert_same(&o["pinAt"], &Value::Array(got), "pinAt");
    // stationPin with a fake alignment: pointAt(s)
    let point = |s: f64| -> Option<iss::StationPoint> {
        if s < 0.0 {
            None
        } else if s > 1000.0 {
            Some(iss::StationPoint { x: f64::NAN, y: 0.0, dir: Some(0.0), az: None })
        } else if s == 7.0 {
            Some(iss::StationPoint { x: 10.0, y: 20.0, dir: None, az: Some(1.0) })
        } else if s == 8.0 {
            Some(iss::StationPoint { x: 10.0, y: 20.0, dir: None, az: None })
        } else {
            Some(iss::StationPoint { x: 100.0 + s, y: 50.0, dir: Some(0.5), az: None })
        }
    };
    let got: Vec<Value> = list(&o["in"]["sp"])
        .iter()
        .map(|c| {
            let (s, off) = (c[0].as_f64().unwrap_or(0.0), c[1].as_f64().unwrap_or(0.0));
            let opt = &c[2];
            iss::station_pin(point(s), s, off, opt["name"].as_str().unwrap_or(""), opt["id"].as_str().unwrap_or(""), opt["z"].as_f64())
                .unwrap_or(Value::Null)
        })
        .collect();
    assert_same(&o["stationPin"], &Value::Array(got), "stationPin");
    assert!(iss::station_pin(None, 1.0, 1.0, "", "", None).is_none());
    assert_eq!(o["nullAl"], Value::Null);
}

#[test]
fn clean_and_make() {
    let o = oracle();
    let mut g = counter();
    let got = iss::clean_issues(&o["in"]["list"], &mut g, NOW);
    assert_same(&o["clean"], &Value::Array(got), "cleanIssues");
    let used = g();
    assert_eq!(used, format!("00000000-0000-4000-8000-{:012}", o["cleanUuids"].as_u64().expect("n") + 1));
    let got = vec![
        iss::clean_issues(&Value::Null, &mut counter(), NOW),
        iss::clean_issues(&json!({}), &mut counter(), NOW),
        iss::clean_issues(&json!("x"), &mut counter(), NOW),
    ];
    assert_same(&o["cleanNotArray"], &json!(got), "cleanIssues of not a list");
    let many: Vec<Value> = (0..5003)
        .map(|i| json!({"id": format!("i{i}"), "guid": format!("00000000-0000-4000-8000-{:012}", i + 1), "title": format!("T{i}")}))
        .collect();
    let cm = iss::clean_issues(&Value::Array(many), &mut counter(), NOW);
    assert_same(&o["cleanMany"], &json!({"n": cm.len(), "first": cm[0], "last": cm[cm.len() - 1]}), "cleanIssues limit");
    // makeIssue
    let mut g = counter();
    let mk = list(&o["in"]["mk"]);
    let got: Vec<Value> = mk
        .iter()
        .map(|m| {
            let s = |k: &str| m.get(k).and_then(Value::as_str);
            let now = s("now").map_or(NOW, ms);
            iss::make_issue(
                &iss::NewIssue {
                    id: s("id").unwrap_or(""),
                    title: s("title").unwrap_or(""),
                    description: s("description").unwrap_or(""),
                    author: s("author").unwrap_or(""),
                    pin: m.get("pin"),
                    view: m.get("view"),
                    type_: s("type").or(Some("Issue")),
                    status: s("status"),
                    from: s("from").unwrap_or(""),
                },
                &mut g,
                now,
            )
        })
        .collect();
    assert_same(&o["make"], &Value::Array(got), "makeIssue");
    // comments and statuses
    let mut i1 = iss::make_issue(&iss::NewIssue { id: "i1", title: "c", ..Default::default() }, &mut counter(), ms("2021-02-03T04:05:06Z"));
    let t22 = ms("2022-01-01T00:00:00Z");
    let r = [
        iss::add_comment(&mut i1, "hello", "bob", t22),
        iss::add_comment(&mut i1, "  ", "x", NOW),
        iss::add_comment(&mut i1, "t\u{2}x", &"a\u{1}".repeat(100), NOW),
    ];
    assert_same(&o["addComment"], &json!(r), "addComment results");
    for i in 0..205 {
        iss::add_comment(&mut i1, &format!("c{i}"), "", t22);
    }
    let cs = i1["comments"].as_array().expect("comments");
    assert_same(
        &o["addCommentIssue"],
        &json!({"n": cs.len(), "first": cs[0], "second": cs[1], "third": cs[2], "last": cs[cs.len() - 1]}),
        "addComment issue",
    );
    let mut s1 = iss::make_issue(&iss::NewIssue { id: "i9", title: "s", ..Default::default() }, &mut counter(), NOW);
    let st = [
        json!(iss::set_status(&mut s1, "active")),
        json!(iss::set_status(&mut s1, "active")),
        json!(iss::set_status(&mut s1, "nope")),
        json!(iss::set_status(&mut s1, "closed")),
        s1["status"].clone(),
    ];
    assert_same(&o["setStatus"], &json!(st), "setStatus");
    // the BCF words
    let words = list(&o["in"]["words"]);
    let got: Vec<Value> = words
        .iter()
        .map(|w| {
            let v = if w == "$undefined" { None } else { Some(w) };
            json!(iss::state_from_bcf(v))
        })
        .collect();
    assert_same(&o["stateFromBcf"], &Value::Array(got), "stateFromBcf");
}

#[test]
fn topics_both_ways() {
    let o = oracle();
    let issues = list(&o["in"]["issues"]);
    for (key, units, set) in [
        ("toTopicsFt", "ft", &issues[..]),
        ("toTopicsM", "m", &issues[..]),
        ("toTopicsDefault", "ft", &issues[..1]),
        ("toTopicsEmpty", "ft", &issues[..0]),
    ] {
        let mut g = counter();
        // toTopicsFt and toTopicsM run one after the other in the JavaScript with one counter: ft first
        if key == "toTopicsM" {
            for _ in
                0..(issues.iter().map(|r| r["comments"].as_array().map_or(0, Vec::len) + usize::from(!r["pin"].is_null())).sum::<usize>())
            {
                g();
            }
        }
        if key == "toTopicsDefault" {
            let n = issues.iter().map(|r| r["comments"].as_array().map_or(0, Vec::len) + usize::from(!r["pin"].is_null())).sum::<usize>();
            for _ in 0..(2 * n) {
                g();
            }
        }
        let got = iss::to_topics(set, units, &mut g);
        assert_same(&o[key], &Value::Array(got), key);
    }
    let topics = &o["in"]["topics"];
    let ex: Vec<Value> = issues[..3].to_vec();
    let mut nid = 100;
    let mut next = |p: &str| {
        nid += 1;
        format!("{p}{nid}")
    };
    let a = iss::from_topics(topics, "ft", &ex, Some(&mut next), NOW);
    let b = iss::from_topics(topics, "m", &[], None, NOW);
    let c = iss::from_topics(&Value::Null, "ft", &[], None, NOW);
    let d = iss::from_topics(&json!([]), "ft", &ex, None, NOW);
    let mut nx = |p: &str| format!("{p}X");
    let sub = Value::Array(list(topics)[4..6].to_vec());
    let e = iss::from_topics(&sub, "ft", &[], Some(&mut nx), NOW);
    let show = |r: &iss::FromTopics| json!({"issues": r.issues, "added": r.added, "updated": r.updated});
    assert_same(&o["fromTopics"], &json!([show(&a), show(&b), show(&c), show(&d), show(&e)]), "fromTopics");
    assert_same(&o["existingAfter"], &Value::Array(ex), "existing untouched");
}

#[test]
fn problems_stats_scene_uuid() {
    let o = oracle();
    let probs = &o["in"]["probs"];
    let mut g = counter();
    let mut n2 = 10;
    let mut next = |p: &str| {
        n2 += 1;
        format!("{p}{n2}")
    };
    let ex = [json!({"from": "problem:p3"}), json!({"from": ""})];
    let a = iss::issues_from_problems(probs, &mut next, &ex, NOW, "auto", &mut g);
    let b = iss::issues_from_problems(&Value::Null, &mut |p: &str| p.to_string(), &[], NOW, "", &mut g);
    let c = iss::issues_from_problems(&json!([probs[0]]), &mut |p: &str| format!("{p}1"), &[], NOW, "", &mut g);
    assert_same(&o["fromProblems"], &json!([a, b, c]), "issuesFromProblems");
    let issues = list(&o["in"]["issues"]);
    let st = [iss::stats(&issues), iss::stats(&[]), iss::stats(&[json!({"status": "open", "pin": {"x": 1}}), json!({"status": "open"})])];
    assert_same(&o["stats"], &json!(st), "stats");
    let sc = [iss::scene_items(&issues, 1.0), iss::scene_items(&issues, 0.5), iss::scene_items(&[], 1.0)];
    assert_same(&o["scene"], &json!(sc), "sceneItems");
    // newUuid's fallback and isUuid
    let n: Value = serde_json::from_str(include_str!("data/navis_uuid_oracle.json")).expect("oracle");
    let got: Vec<Value> = list(&n["bytes"])
        .iter()
        .map(|b| {
            let mut a = [0u8; 16];
            for (i, v) in list(b).iter().enumerate().take(16) {
                a[i] = v.as_u64().unwrap_or(0) as u8;
            }
            json!(iss::uuid_from_bytes(a))
        })
        .collect();
    assert_same(&n["uuid"], &Value::Array(got), "newUuid");
    let got: Vec<Value> = list(&n["in"]).iter().map(|c| json!(c.as_str().is_some_and(|s| s != "$undefined" && iss::is_uuid(s)))).collect();
    assert_same(&n["isUuid"], &Value::Array(got), "isUuid");
    let fresh = iss::new_uuid();
    assert!(iss::is_uuid(&fresh) && fresh.as_bytes()[14] == b'4' && "89ab".contains(fresh.as_bytes()[19] as char));
    assert_ne!(fresh, iss::new_uuid());
    let _ = jnum(0.0);
}
