//! progress.js (0.17.0) `progressGrid`, `forecast`, `scheduleAt` and `cleanProgress` against the module run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs pg_oracle.mjs > ../data/progress_oracle.json` from `tests/oracle_js_w4_v4`.
//! Surfaces are built from the point sets the oracle carries (a sloping ground, a design that cuts the west and fills the east, three
//! surveys of different completeness and extent, a flat one, one far away); the grid's cells of the last survey are compared as their
//! count, sums and first and last cell.
mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::progress::{Opts, Survey, clean_progress, forecast, progress_grid, schedule_at};
use cc_civil::tin::{Surface, ZPt, build_surface};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/progress_oracle.json")).unwrap_or(Value::Null)
}
fn surface(o: &Value, k: &str) -> Surface {
    let pts: Vec<ZPt> = o["sets"][k]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|p| ZPt { x: p["x"].as_f64().unwrap_or(f64::NAN), y: p["y"].as_f64().unwrap_or(f64::NAN), z: p["z"].as_f64() })
        .collect();
    build_surface(&pts, &[], None, 0.0).surface.expect("surface")
}
fn polys(v: &Value) -> Vec<Vec<P2>> {
    v.as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| {
            r.as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|p| P2 { x: p[0].as_f64().unwrap_or(0.0), y: p[1].as_f64().unwrap_or(0.0) })
                .collect()
        })
        .collect()
}

#[test]
fn progress_grid_matches_the_javascript() {
    let o = oracle();
    let sets: Vec<(&str, Surface)> = ["existing", "design", "s1", "s2", "s3", "flat", "far"].iter().map(|k| (*k, surface(&o, k))).collect();
    let get = |k: &str| -> &Surface { &sets.iter().find(|s| s.0 == k).expect("set").1 };
    for case in o["cases"].as_array().cloned().unwrap_or_default() {
        let name = case["name"].as_str().unwrap_or("?");
        let a = &case["args"];
        let surveys: Vec<Survey> = a["surveys"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|s| Survey {
                date: s[0].as_str().unwrap_or("").into(),
                label: s[1].as_str().unwrap_or("").into(),
                surface: get(s[2].as_str().unwrap_or("")),
            })
            .collect();
        let design = match a["design2"].as_str() {
            Some("far") => get("far"),
            Some("existing") => get("existing"),
            _ => get("design"),
        };
        let mut opts = Opts::default();
        if let Some(r) = a.get("region") {
            opts.region = Some(vec![
                r.as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(|p| P2 { x: p[0].as_f64().unwrap_or(0.0), y: p[1].as_f64().unwrap_or(0.0) })
                    .collect(),
            ]);
        }
        if a.get("regions").is_some() {
            opts.region = Some(polys(&a["regions"]));
        }
        opts.cell = a["cell"].as_f64();
        if let Some(t) = a["tol"].as_f64() {
            opts.tol = t;
        }
        if let Some(m) = a["maxCells"].as_f64() {
            opts.max_cells = m;
        }
        opts.schedule = a["schedule"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|r| (r[0].as_str().unwrap_or("").to_string(), r[1].as_f64().unwrap_or(f64::NAN)))
            .collect();
        let got = progress_grid(get("existing"), design, &surveys, &opts);
        let mut j = got.to_json();
        let cells = &got.map;
        let sum = |k: usize| cells.iter().map(|c| c[k]).sum::<f64>();
        let cell_j = |c: &[f64; 5]| json!({ "x": c[0], "y": c[1], "plan": c[2], "now": c[3], "dz": c[4] });
        j["map"] = json!({ "n": cells.len(), "sum": { "x": sum(0), "y": sum(1), "plan": sum(2), "now": sum(3), "dz": sum(4) },
            "first": cells.first().map(cell_j), "last": cells.last().map(cell_j) });
        assert_same(&case["out"], &j, name);
    }
}

#[test]
fn forecast_and_schedule_match_the_javascript() {
    let o = oracle();
    for f in o["forecasts"].as_array().cloned().unwrap_or_default() {
        let rows: Vec<cc_civil::progress::Row> = f["rows"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|r| cc_civil::progress::Row {
                date: r[0].as_str().unwrap_or("").into(),
                pct: if r[1].is_string() { f64::NAN } else { r[1].as_f64().unwrap_or(f64::NAN) },
                ..Default::default()
            })
            .collect();
        let last = f["opts"]["last"].as_u64().map_or(3, |n| n as usize);
        let got = forecast(&rows, last).map(|(d, p)| json!({ "date": d, "perDay": p, "estimate": true })).unwrap_or(Value::Null);
        assert_same(&f["out"], &got, &format!("forecast {}", f["rows"]));
    }
    let sch: Vec<(String, f64)> = vec![("2026-03-01".into(), 40.0), ("2026-01-01".into(), 0.0), ("2026-06-01".into(), 100.0)];
    for s in o["schedules"].as_array().cloned().unwrap_or_default() {
        let list: &[(String, f64)] = if s["empty"].as_bool() == Some(true) || s["none"].as_bool() == Some(true) { &[] } else { &sch };
        let got = schedule_at(list, s["date"].as_str().unwrap_or("")).map_or(Value::Null, |v| json!(v));
        assert_same(&s["out"], &got, &format!("scheduleAt {}", s["date"]));
    }
}

#[test]
fn clean_progress_matches_the_javascript() {
    let o = oracle();
    for h in o["hostile"].as_array().cloned().unwrap_or_default() {
        let got = Value::Array(clean_progress(Some(&h["in"])));
        assert_same(&h["out"], &got, &format!("cleanProgress {}", h["in"].to_string().chars().take(40).collect::<String>()));
    }
}
