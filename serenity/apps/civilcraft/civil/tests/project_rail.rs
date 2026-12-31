//! project.js `railAsm`, `railPlan`, `railTurnouts`, `allTurnouts` and the `turnouts` of site3d.js `siteInput` against the 0.17.0 JavaScript.
//! Oracle: `APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs rl_oracle.mjs > ../data/project_rail_oracle.json` from
//! `tests/oracle_js_w5_v1`.
mod oracle_util;
use cc_civil::project::Project;
use cc_civil::rail::rail_defaults;
use cc_civil::site3d::site_input;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn sum_obj(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0),
        Value::Array(a) => a.iter().map(sum_obj).sum(),
        Value::Object(m) => m.values().map(sum_obj).sum(),
        _ => 0.0,
    }
}
fn head(a: &[Value], n: usize) -> Value {
    json!({ "n": a.len(), "first": a.iter().take(n).collect::<Vec<_>>(), "last": a.iter().skip(a.len().saturating_sub(n)).collect::<Vec<_>>() })
}

fn project(units: &str) -> Project {
    let mut p = Project::new();
    let k = if units == "m" { 1.0 } else { 3.28084 };
    let mut rail = rail_defaults(units);
    rail["on"] = json!(true);
    let al = |id: &str, name: &str, pis: Value, pv: Option<(f64, f64)>, len: f64, extra: Value| {
        let mut a = json!({ "id": id, "name": name, "pis": pis, "start": 0, "pvis": pv.map_or(json!([]), |(z0, z1)| json!([{ "sta": 0, "z": z0 }, { "sta": len, "z": z1 }])) });
        if let Some(m) = extra.as_object() {
            for (kk, v) in m {
                a[kk] = v.clone();
            }
        }
        a
    };
    let (sp, un) = if units == "m" { (120, "km/h") } else { (75, "mph") };
    let mut rail3 = rail.clone();
    rail3["minSpeed"] = json!(30);
    p.state["units"] = json!(units);
    p.state["alignments"] = json!([
        al(
            "a1",
            "Main line",
            json!([{ "x": 0, "y": 0 }, { "x": 300.0 * k, "y": 0 }, { "x": 500.0 * k, "y": 100.0 * k, "r": 400.0 * k }, { "x": 700.0 * k, "y": 300.0 * k }]),
            Some((100.0, 104.0)),
            760.0 * k,
            json!({ "rail": rail, "design": { "speed": sp, "unit": un } })
        ),
        al(
            "a2",
            "Road",
            json!([{ "x": 0, "y": 200.0 * k }, { "x": 400.0 * k, "y": 200.0 * k }]),
            Some((100.0, 101.0)),
            400.0 * k,
            json!({})
        ),
        al(
            "a3",
            "No profile",
            json!([{ "x": 0, "y": 400.0 * k }, { "x": 300.0 * k, "y": 400.0 * k }]),
            None,
            0.0,
            json!({ "rail": rail3, "design": { "speed": 50, "unit": "km/h" } })
        ),
        al("a4", "Broken", json!([{ "x": 0, "y": 0 }]), None, 0.0, json!({ "rail": rail })),
    ]);
    let t = |id: &str, name: &str, al: &str, n: f64, side: &str, sta: f64, extra: Value| {
        let mut v = json!({ "id": id, "name": name, "alignment": al, "n": n, "gauge": 1.435, "side": side, "switchLength": 6.1, "switchAngle": null, "station": sta });
        if let Some(m) = extra.as_object() {
            for (kk, x) in m {
                v[kk] = x.clone();
            }
        }
        v
    };
    p.state["geo"] = json!({ "turnouts": [
        t("t1", "T1", "a1", 9.0, "L", 60.0 * k, json!({})),
        t("t2", "T2", "a1", 12.0, "R", 200.0 * k, json!({ "show": "no" })),
        t("t3", "C3", "a2", 9.0, "L", 100.0 * k, json!({ "spacing": 4.5 })),
        t("t4", "T4", "a3", 9.0, "L", 20.0 * k, json!({})),
        t("t5", "T5", "a4", 9.0, "L", 20.0 * k, json!({})),
        t("t6", "Far", "a2", 9.0, "L", 900.0 * k, json!({})),
    ] });
    p
}

#[test]
fn the_railway_parts_of_the_project_are_the_javascripts() {
    let o: Value = serde_json::from_str(include_str!("data/project_rail_oracle.json")).unwrap_or(Value::Null);
    for units in ["m", "ft"] {
        let want = &o[units];
        let mut p = project(units);
        let als = p.state["alignments"].as_array().cloned().unwrap_or_default();
        let asm: Vec<Value> = als.iter().map(|a| p.rail_asm(a)).collect();
        assert_same(&want["asm"], &json!(asm), &format!("{units} asm"));
        let plan: Vec<Value> = als
            .iter()
            .map(|a| match p.rail_plan(a) {
                Some(r) => {
                    let curves = r["curves"].as_array().cloned().unwrap_or_default();
                    let segs = r["segments"].as_array().cloned().unwrap_or_default();
                    let st = r["stations"].as_array().cloned().unwrap_or_default();
                    json!({ "curves": curves.len(), "segments": segs.len(), "stations": head(&st, 4), "warnings": r["warnings"].as_array().map_or(0, Vec::len),
                        "sum": sum_obj(&json!(curves)) + sum_obj(&json!(segs)), "pivot": r["pivot"] })
                }
                None => Value::Null,
            })
            .collect();
        assert_same(&want["plan"], &json!(plan), &format!("{units} plan"));
        let tu: Vec<Value> = als
            .iter()
            .map(|a| {
                let placed = p.rail_turnouts(a);
                json!(placed
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(|t| {
                        let rails = t.get("rails").and_then(Value::as_array).map(|r| json!(r.iter().map(|x| x.as_array().map_or(0, Vec::len)).collect::<Vec<_>>()));
                        let sm = t.get("centre").map(|c| json!({ "sum": sum_obj(c), "json": serde_json::to_string(c).map_or(0, |s| s.len()) }));
                        json!({ "ok": t["ok"], "id": t["id"], "name": t["name"], "n": t["n"], "side": t["side"], "show": t["show"], "problems": t["problems"], "toeSta": t["toeSta"],
                            "endSta": t["endSta"], "speed": t["speed"], "lead": t["lead"], "rails": rails, "sum": sm, "crossover": t.get("crossover").filter(|c| !c.is_null()).map(sum_obj) })
                    })
                    .collect::<Vec<_>>())
            })
            .collect();
        let mut w = want["turnouts"].clone();
        // the JavaScript's `json` length is of its own text of the numbers: only the sum is compared
        for a in w.as_array_mut().into_iter().flatten() {
            for t in a.as_array_mut().into_iter().flatten() {
                if let Some(s) = t.get_mut("sum").and_then(Value::as_object_mut) {
                    s.remove("json");
                }
            }
        }
        let mut g = json!(tu);
        for a in g.as_array_mut().into_iter().flatten() {
            for t in a.as_array_mut().into_iter().flatten() {
                if let Some(s) = t.get_mut("sum").and_then(Value::as_object_mut) {
                    s.remove("json");
                }
            }
        }
        assert_same(&w, &g, &format!("{units} turnouts"));
        let all: Vec<Value> =
            p.all_turnouts().iter().map(|(a, pl)| json!({ "alignment": a["id"], "n": pl.as_array().map_or(0, Vec::len) })).collect();
        assert_same(&want["all"], &json!(all), &format!("{units} all"));
        let site: Vec<Value> = site_input(&mut p)
            .ext
            .turnouts
            .iter()
            .map(|l| json!({ "id": l["id"], "n": l["pts"].as_array().map_or(0, Vec::len), "sum": sum_obj(&l["pts"]), "owner": l["owner"] }))
            .collect();
        assert_same(&want["site"], &json!(site), &format!("{units} site"));
    }
}
