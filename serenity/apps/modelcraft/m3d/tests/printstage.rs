//! JS-oracle tests for `cc_m3d::ps_arrange`, `ps_profiles` and `ps_plates` (printstage/ps-arrange.js, ps-profiles.js,
//! ps-plates.js, 0.16.0). Expected values are the Node output (`data/printstage_oracle.json`, made by `node o_ps.mjs`; the
//! unexported `given`, `cleanPauses`, `printerKey` were read through copies of the two modules with an `export` line
//! added). Numbers are compared to 1e-9 relative; non-finite numbers travel as strings.

use cc_m3d::ps_arrange::*;
use cc_m3d::ps_plates::*;
use cc_m3d::ps_profiles::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/printstage_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

/// Number of a JSON value, with the non-finite strings of the oracle.
fn nf(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        Value::String(s) if s == "NaN" => f64::NAN,
        _ => f64::NAN,
    }
}
fn fs(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(nf).collect()
}
fn f3(v: &Value) -> [f64; 3] {
    let a = fs(v);
    [a[0], a[1], *a.get(2).unwrap_or(&f64::INFINITY)]
}
fn same(got: &Value, want: &Value, path: &str) {
    match (got, want) {
        (Value::Number(_), Value::Number(_)) | (Value::Number(_), Value::String(_)) | (Value::String(_), Value::Number(_)) => {
            if matches!(want, Value::String(s) if !matches!(s.as_str(), "Infinity" | "-Infinity" | "NaN")) {
                assert_eq!(got, want, "{path}");
                return;
            }
            let (a, b) = (nf(got), nf(want));
            assert!((a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{path}: {a} vs {b}");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}: length");
            for (k, (x, y)) in a.iter().zip(b).enumerate() {
                same(x, y, &format!("{path}[{k}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let ka: Vec<_> = a.keys().collect();
            let mut kb: Vec<_> = b.keys().collect();
            let mut ka2 = ka.clone();
            ka2.sort();
            kb.sort();
            assert_eq!(ka2, kb, "{path}: keys");
            for (k, x) in a {
                same(x, &b[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(got, want, "{path}"),
    }
}
fn opt_f(v: Option<f64>) -> Value {
    v.map_or(Value::Null, |x| json!(x))
}

#[test]
fn arrange_fit_check() {
    let o = oracle();
    for c in o["arrange"].as_array().unwrap().iter().chain(o["arrange2d"].as_array().unwrap()) {
        let sizes: Vec<[f64; 3]> = c["s"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                let a = fs(s);
                [a[0], a[1], *a.get(2).unwrap_or(&0.0)]
            })
            .collect();
        let bed = f3(&c["bed"]);
        let gap = c.get("gap").map_or(5.0, |g| if g.is_null() { 5.0 } else { nf(g) });
        let got = arrange(&sizes, bed, gap);
        let want = &c["r"];
        assert_eq!(got.placed as f64, nf(&want["placed"]), "{c}");
        assert_eq!(got.left as f64, nf(&want["left"]), "{c}");
        let at: Vec<Value> = got.at.iter().map(|a| a.map_or(Value::Null, |p| json!([p[0], p[1]]))).collect();
        same(&Value::Array(at), &want["at"], &format!("arrange {c}"));
    }
    for c in o["fit"].as_array().unwrap() {
        let m = if c["m"].is_null() { 0.9 } else { nf(&c["m"]) };
        same(&json!(fit_scale(f3(&c["s"]), f3(&c["b"]), m)), &c["r"], &format!("fit {c}"));
    }
    for c in o["check"].as_array().unwrap() {
        let boxes: Vec<Box3> = c["b"].as_array().unwrap().iter().map(|b| Box3 { min: f3(&b["min"]), max: f3(&b["max"]) }).collect();
        let got = check_plate(&boxes, f3(&c["bed"]));
        same(&json!({"off": got.off, "overlaps": got.overlaps}), &c["r"], "check_plate");
    }
}

fn regions_value(r: &[Region]) -> Value {
    Value::Array(
        r.iter()
            .map(|x| match (&x.tris, x.min, x.max) {
                (Some(t), _, _) => json!({"walls": x.walls, "infill": x.infill, "tris": t}),
                (None, Some(a), Some(b)) => json!({"walls": x.walls, "infill": x.infill, "min": a, "max": b}),
                _ => Value::Null,
            })
            .collect(),
    )
}
fn job_value(j: &Job) -> Value {
    json!({
        "printer": j.printer, "material": j.material, "quality": j.quality, "bed": j.bed,
        "infill": j.infill, "supports": j.supports, "supportStyle": j.support_style, "skirt": j.skirt, "brim": j.brim, "bridges": j.bridges, "seam": j.seam,
        "start": j.start, "end": j.end, "nozzle": j.nozzle, "filament": j.filament, "nozzle_temp": j.nozzle_temp, "bed_temp": j.bed_temp,
        "fan": j.fan, "density": j.density, "retract": j.retract, "layer": j.layer, "walls": j.walls, "top": j.top, "bottom": j.bottom, "speed": j.speed,
        "firstSpeed": opt_f(j.first_speed), "outerSpeed": opt_f(j.outer_speed), "infillSpeed": opt_f(j.infill_speed), "travel": opt_f(j.travel), "retractSpeed": opt_f(j.retract_speed),
        "zhop": j.zhop, "lineWidth": opt_f(j.line_width), "infillAngle": j.infill_angle, "vase": j.vase, "pauses": j.pauses, "pauseGcode": j.pause_gcode, "regions": regions_value(&j.regions),
    })
}
fn input(v: &Value) -> Option<&Value> {
    if v.as_str() == Some("__undefined__") { None } else { Some(v) }
}

#[test]
fn clean_job_matches_js() {
    let o = oracle();
    for c in o["cleanJob"].as_array().unwrap() {
        let got = clean_job(input(&c["in"]));
        same(&job_value(&got), &c["r"], &format!("cleanJob({})", c["in"]));
    }
    // the defaults of a new job (DEFAULT_JOB) are what an empty clean gives for the fields it names
    let d = &o["consts"]["DEFAULT_JOB"];
    let e = job_value(&clean_job(None));
    for k in ["printer", "material", "quality", "infill", "supports", "supportStyle", "skirt", "brim", "bridges", "seam", "start", "end"] {
        same(&e[k], &d[k], &format!("DEFAULT_JOB.{k}"));
    }
    assert_eq!(MAX_PAUSES as f64, nf(&o["consts"]["MAX_PAUSES"]));
    assert_eq!(MAX_REGIONS as f64, nf(&o["consts"]["MAX_REGIONS"]));
    assert_eq!(MAX_PLATES as f64, nf(&o["consts"]["MAX_PLATES"]));
    assert_eq!(DEFAULT_GAP, nf(&o["consts"]["DEFAULT_GAP"]));
}

#[test]
fn lines_defaults_given() {
    let o = oracle();
    for c in o["lines"].as_array().unwrap() {
        let j = clean_job(Some(&c["in"]));
        same(&json!(start_lines(&j)), &c["start"], "startLines");
        same(&json!(end_lines(&j)), &c["end"], "endLines");
        same(&json!(pause_lines(&j)), &c["pause"], "pauseLines");
        same(&job_value(&effective(&j)), &c["eff2"], "effective (plain)");
        let mut v = c["in"].as_object().cloned().unwrap_or_default();
        v.insert("vase".into(), json!(true));
        v.insert("infill".into(), json!(30));
        v.insert("supports".into(), json!(true));
        v.insert("regions".into(), json!([{"min": [0, 0, 0], "max": [1, 1, 1]}]));
        v.insert("bottom".into(), json!(0));
        same(&job_value(&effective(&clean_job(Some(&Value::Object(v))))), &c["eff"], "effective (vase)");
    }
    for c in o["defaults"].as_array().unwrap() {
        let p = c["p"].as_str().unwrap_or("\u{0}not a printer");
        assert_eq!(default_start(p), c["s"].as_str().unwrap());
        assert_eq!(default_end(p), c["e"].as_str().unwrap());
        assert_eq!(default_pause(p), c["pa"].as_str().unwrap());
    }
    for c in o["given"].as_array().unwrap() {
        let v = &c[0];
        // the oracle writes the non-finite numbers NaN and Infinity as strings; given() is false for them
        if matches!(v.as_str(), Some("NaN") | Some("Infinity")) {
            assert_eq!(c[1], json!(false));
            continue;
        }
        assert_eq!(json!(given(input(v))), c[1], "given({v})");
    }
    for c in o["clean_pauses"].as_array().unwrap() {
        same(&json!(clean_pauses(Some(&c[0]))), &c[1], &format!("cleanPauses({})", c[0]));
    }
    let adv = advanced();
    let want = o["advanced"].as_array().unwrap();
    assert_eq!(adv.len(), want.len());
    for (a, w) in adv.iter().zip(want) {
        assert_eq!(a.key, w["key"].as_str().unwrap());
        assert_eq!(a.unit, w["unit"].as_str().unwrap());
        assert_eq!(a.int, w.get("int").and_then(Value::as_bool).unwrap_or(false));
        same(&json!(a.step), &w["step"], "step");
        same(&opt_f(a.min), &w["min"], "min");
        same(&opt_f(a.max), &w["max"], "max");
    }
}

#[test]
fn grid_pauses_speeds() {
    let o = oracle();
    for c in o["grid"].as_array().unwrap() {
        let j = clean_job(Some(&c["o"]));
        let g = layer_grid(&j);
        let ls = [0.0, 1.0, 2.0, 10.0];
        let hs = [0.0, 0.1, 1.0, 10.0, 55.5, 100.3];
        let (tops, cuts, counts) = (ls.map(|l| g.top(l)), ls.map(|l| g.cut(l)), hs.map(|h| g.count(h)));
        let got = json!({"h": g.h, "first": g.first, "tops": tops, "cuts": cuts, "counts": counts});
        same(&got, &c["r"], "layerGrid");
    }
    for c in o["pauses"].as_array().unwrap() {
        let r = pause_layers(&clean_job(Some(&c["o"])), nf(&c["h"]));
        let at: Vec<Value> = r.at.iter().map(|a| json!({"layer": a.layer, "z": a.z, "height": a.height})).collect();
        same(&json!({"at": at, "outside": r.outside}), &c["r"], "pauseLayers");
    }
    let sv = |s: Speeds| json!({"base": s.base, "outer": s.outer, "infill": s.infill, "travel": s.travel, "retractSpeed": s.retract_speed, "zhop": s.zhop, "width": s.width, "angle": s.angle});
    for c in o["speeds"].as_array().unwrap() {
        same(&sv(speeds_of(&clean_job(Some(&c["o"])), nf(&c["l"]))), &c["r"], &format!("speedsOf {c}"));
    }
    same(&sv(speeds_of(&clean_job(None), 1.0)), &o["speeds_default"], "speedsOf default layer");
    for c in o["advdef"].as_array().unwrap() {
        let got: serde_json::Map<String, Value> =
            advanced_defaults(&clean_job(Some(&c["o"]))).into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        same(&Value::Object(got), &c["r"], "advancedDefaults");
    }
}

fn plates_value(p: &Option<Plates>) -> Value {
    match p {
        None => Value::Null,
        Some(p) => {
            let mut m = serde_json::Map::new();
            m.insert("count".into(), json!(p.count));
            m.insert("current".into(), json!(p.current));
            m.insert("gap".into(), json!(p.gap));
            m.insert("bed".into(), p.bed.map_or(Value::Null, |b| json!(b)));
            if let Some(pr) = &p.printers {
                m.insert("printers".into(), json!(pr));
            }
            Value::Object(m)
        }
    }
}
fn bed_of(v: &Value) -> Bed {
    let printers = if v["printers"].is_null() {
        None
    } else {
        Some(v["printers"].as_array().unwrap().iter().map(|p| p.as_str().map(str::to_string)).collect())
    };
    Bed { stage: f3(&v["stage"]), printers }
}
fn opt_u(v: &Option<usize>) -> Value {
    v.map_or(Value::Null, |x| json!(x))
}

#[test]
fn plates_match_js() {
    let o = oracle();
    for c in o["clean_plates"].as_array().unwrap() {
        if c["in"].as_str() == Some("__inf__") {
            continue;
        }
        same(&plates_value(&clean_plates(input(&c["in"]))), &c["r"], &format!("cleanPlates({})", c["in"]));
    }
    for c in o["keys"].as_array().unwrap() {
        let got = printer_key(input(&c[0]));
        same(&got.map_or(Value::Null, Value::from), &c[1], "printerKey");
    }
    for c in o["margin"].as_array().unwrap() {
        let b = [nf(&c[0])];
        same(&json!(plate_margin(&b)), &c[1], "plateMargin");
        same(&json!(plate_step(&b)), &c[2], "plateStep");
    }
    for c in o["bedsOf"].as_array().unwrap() {
        let b = bed_of(&c["b"]);
        let state = Plates { count: 9, current: 0, gap: 5.0, bed: None, printers: b.printers.clone() };
        let f = beds_of(if b.printers.is_some() { Some(&state) } else { None }, b.stage);
        assert_eq!(f, b);
        assert_eq!(f.own() as f64, nf(&c["own"]));
        let idx = [0usize, 1, 2, 3, 5];
        same(&json!(idx.map(|i| bed_at(&f, i))), &c["at"], "bedAt");
        same(&json!(idx.map(|i| plate_origin(i, &f))), &c["origin"], "plateOrigin");
    }
    let pboxes: Vec<Box3> = [
        [10.0, 10.0],
        [235.0, 100.0],
        [330.0, 5.0],
        [100.0, -50.0],
        [-5.0, 10.0],
        [500.0, 10.0],
        [250.0, 300.0],
        [1000.0, 1.0],
        [260.0, 100.0],
        [219.9, 219.9],
        [220.2, 10.0],
        [-0.005, 10.0],
        [0.0, 219.995],
    ]
    .iter()
    .map(|[x, y]| Box3 { min: [x - 5.0, y - 5.0, 0.0], max: [x + 5.0, y + 5.0, 5.0] })
    .collect();
    for c in o["plateOf"].as_array().unwrap() {
        let b = bed_of(&c["b"]);
        let got: Vec<Value> = pboxes.iter().map(|x| opt_u(&plate_of(x, &b, c["count"].as_u64().unwrap() as usize))).collect();
        same(&Value::Array(got), &c["r"], &format!("plateOf {c}"));
    }
    for c in o["plateLines"].as_array().unwrap() {
        let r = plate_lines(c["i"].as_u64().unwrap() as usize, &bed_of(&c["b"]));
        same(&json!({"outline": r.outline, "number": r.number}), &c["r"], "plateLines");
    }
    for c in o["arrangePlates"].as_array().unwrap() {
        let sizes: Vec<[f64; 3]> = c["s"].as_array().unwrap().iter().map(f3).collect();
        let gap = if c["gap"].is_null() { DEFAULT_GAP } else { nf(&c["gap"]) };
        let r = arrange_plates(&sizes, &bed_of(&c["b"]), gap);
        let at: Vec<Value> = r.at.iter().map(|a| a.map_or(Value::Null, |p| json!(p))).collect();
        let plate: Vec<Value> = r.plate.iter().map(opt_u).collect();
        same(&json!({"plate": plate, "at": at, "count": r.count, "oversize": r.oversize}), &c["r"], &format!("arrangePlates {}", c["s"]));
    }
    for c in o["park"].as_array().unwrap() {
        let sizes: Vec<[f64; 3]> = c["s"].as_array().unwrap().iter().map(f3).collect();
        let from = if c["f"].is_null() { 0.0 } else { nf(&c["f"]) };
        let gap = if c["g"].is_null() { DEFAULT_GAP } else { nf(&c["g"]) };
        same(&json!(park_spots(&sizes, &f3(&c["b"]), from, gap)), &c["r"], "parkSpots");
    }
    for c in o["piecePlates"].as_array().unwrap() {
        let items: Vec<Item> = c["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| Item { size: f3(&i["size"]), near: i["near"].as_u64().map(|n| n as usize) })
            .collect();
        let first = c["first"].as_u64().unwrap_or(0) as usize;
        let r = piece_plates(&items, &bed_of(&c["b"]), first, DEFAULT_GAP);
        let at: Vec<Value> = r.at.iter().map(|a| a.map_or(Value::Null, |p| json!(p))).collect();
        let plate: Vec<Value> = r.plate.iter().map(opt_u).collect();
        same(
            &json!({"plate": plate, "at": at, "count": r.count, "oversize": r.oversize, "over": r.over}),
            &c["r"],
            &format!("piecePlates {}", c["items"]),
        );
    }
    for c in o["loose"].as_array().unwrap() {
        let tris: Vec<[[f64; 3]; 3]> = c["tris"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let a = t.as_array().unwrap();
                [f3(&a[0]), f3(&a[1]), f3(&a[2])]
            })
            .collect();
        let inf = |a: [f64; 3]| {
            Value::Array(
                a.iter().map(|x| if x.is_infinite() { json!(if *x > 0.0 { "Infinity" } else { "-Infinity" }) } else { json!(x) }).collect(),
            )
        };
        let g: Vec<Value> = loose_groups(&tris).iter().map(|g| json!({"tris": g.tris, "min": inf(g.min), "max": inf(g.max)})).collect();
        same(&Value::Array(g), &c["r"], "looseGroups");
    }
}
