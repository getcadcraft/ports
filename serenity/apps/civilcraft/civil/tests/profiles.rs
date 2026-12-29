//! profiles.js (0.17.0) against the module run under Node.
//! Oracle: `node scratch/prof_oracle.mjs > tests/data/profiles_oracle.json` (replays the same calls on a fresh alignment record).
mod oracle_util;
use cc_civil::profiles::*;
use oracle_util::assert_same;
use serde_json::{Value, json};

const D: &str = "Finished grade";

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/profiles_oracle.json")).unwrap_or(Value::Null)
}
fn pv(z: f64) -> Value {
    json!([{ "sta": 0, "z": z }, { "sta": 100, "z": z + 1.0 }])
}
fn list_json(a: &Value) -> Value {
    Value::Array(
        profiles_of(a, D)
            .iter()
            .map(|p| json!({ "id": p.id, "name": p.name, "color": p.color, "active": p.active, "pvis": p.pvis }))
            .collect(),
    )
}

#[test]
fn a_session_of_profile_edits_matches_the_javascript() {
    let o = oracle();
    let log = o["log"].as_array().cloned().unwrap_or_default();
    let mut a = json!({ "pvis": pv(10.0) });
    let mut got: Vec<(String, Value, Value)> = Vec::new();
    let mut step = |label: &str, a: &Value, extra: Value| got.push((label.to_string(), a.clone(), extra));
    step(
        "start",
        &a,
        json!({ "count": count_of(&a), "act": [active_id(&a), active_color(&a), active_name(&a, D)], "list": list_json(&a) }),
    );
    let r = add_profile(&mut a, "Ditch", D, None);
    step("add", &a, json!(r));
    let r = add_profile(&mut a, "  ditch  ", D, None);
    step("add dup", &a, json!(r));
    let r = add_profile(&mut a, "", D, Some(&pv(3.0)));
    step("add empty", &a, json!(r));
    let r = unique_name(&a, "Finished  GRADE", D, None);
    step("uniq", &a, json!(r));
    let r = rename_profile(&mut a, "p2", "finished grade", D);
    step("rename taken", &a, r);
    let r = rename_profile(&mut a, "p2", "   ", D);
    step("rename empty", &a, r);
    let r = rename_profile(&mut a, "p9", "x", D);
    step("rename missing", &a, r);
    let r = rename_profile(&mut a, "p1", "Road\u{1}  top", D);
    step("rename active", &a, r);
    let r = rename_profile(&mut a, "p3", "Wall", D);
    step("rename other", &a, r);
    for (label, id, c) in [
        ("color bad", "p2", "pink"),
        ("color other", "p2", "green"),
        ("color active", "p1", "cyan"),
        ("color active red", "p1", "red"),
        ("color missing", "p7", "red"),
    ] {
        let r = set_color(&mut a, id, c, D);
        step(label, &a, json!(r));
    }
    for (label, id) in [("active p2", "p2"), ("active same", "p2"), ("active missing", "p8")] {
        let r = set_active(&mut a, id, D);
        step(label, &a, json!(r));
    }
    a["profEs"] = json!("es1");
    step("with profEs", &a, Value::Null);
    let r = set_active(&mut a, "p1", D);
    step("active p1", &a, json!(r));
    step("list", &a, list_json(&a));
    for (label, id) in [("del active", "p1"), ("del other", "p3"), ("del missing", "p3"), ("del last", "p2")] {
        let r = delete_profile(&mut a, id, D);
        step(label, &a, json!(r));
    }
    assert_eq!(log.len(), got.len());
    for (want, (label, a, extra)) in log.iter().zip(&got) {
        assert_eq!(want["label"], json!(label));
        assert_same(&want["a"], a, &format!("{label} record"));
        assert_same(&want["extra"], extra, &format!("{label} result"));
    }
}

#[test]
fn the_profile_limit_and_the_file_readers_match_the_javascript() {
    let o = oracle();
    let mut b = json!({ "pvis": [] });
    let mut n = 0;
    while add_profile(&mut b, "", D, None).is_some() {
        n += 1;
    }
    let ids: Vec<Value> = profiles_of(&b, D).iter().map(|p| json!([p.id, p.name, p.color])).collect();
    assert_same(&o["fill"], &json!({ "n": n, "count": count_of(&b), "ids": ids }), "fill");
    let cp = |v: &Value| v.get("z").and_then(Value::as_f64).map(|z| json!({ "z": z }));
    let mut raws: Vec<Value> = vec![
        json!({}),
        Value::Null,
        json!({ "profId": "p5", "profName": " Main  ", "profColor": "blue", "profEs": " st\u{0}yle ", "profiles": [
            { "id": "p5", "name": "main", "color": "x", "pvis": [{ "z": 1 }, { "q": 1 }, null] }, { "id": "p5" }, "str", null,
            { "id": "p3", "name": "", "color": "green", "es": "e", "pvis": [{ "z": 2 }] }, { "id": "bad", "name": "Main", "pvis": "no" }, [] ] }),
    ];
    raws.push(json!({ "profId": "zz", "profColor": "red", "profiles": (0..20).map(|_| json!({ "id": "p2", "name": "N", "pvis": [{ "z": 1 }] })).collect::<Vec<_>>() }));
    let got: Vec<Value> = raws.iter().map(|r| clean_profile_keys(r, &cp, D, 5)).collect();
    assert_same(&o["clean"], &Value::Array(got), "clean");
    assert_same(&o["cleanLimit"], &clean_profile_keys(&raws[2], &cp, D, 1), "cleanLimit");
    let imp = [
        import_profiles(&[], D),
        import_profiles(&[], D),
        import_profiles(&[json!({ "name": "", "pvis": [1] })], D),
        import_profiles(
            &[
                json!({ "name": "EG", "pvis": [1] }),
                json!({ "name": "eg", "pvis": [2] }),
                json!({ "pvis": [3] }),
                json!({ "name": "EG 2", "pvis": [4] }),
            ],
            D,
        ),
        json!(import_profiles(&vec![json!({ "name": "a", "pvis": [] }); 15], D)["profiles"].as_array().map_or(0, Vec::len)),
    ];
    assert_same(&o["imp"], &Value::Array(imp.to_vec()), "import");
    assert_same(
        &o["consts"],
        &json!([
            PROFILE_COLORS,
            MAX_PROFILES,
            NAME_MAX,
            color_key(Some(&json!("blue"))),
            color_key(Some(&json!("nope"))),
            color_key(Some(&json!(3)))
        ]),
        "consts",
    );
}
