//! massing-options.js (0.17.0): `readOptions`, `fitOption`, `toMass` and `envelopeFile` against the module run under Node.
//! Expected values are the JavaScript's own:
//!   node.sh mo_oracle.mjs > tests/data/massing_options_oracle.json
//! A parcel with no corners makes the JS throw a TypeError inside `courseSetbacks` (`envelopeFile` has no guard); the Rust
//! answers `{ ok: false, problem }` and those cases are not compared.

mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::js::J;
use cc_civil::js::jnum;
use cc_civil::massing_options as mo;
use cc_civil::zoning::clean_zone;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/massing_options_oracle.json")).expect("oracle")
}
fn pts_j(p: &[P2]) -> Value {
    Value::Array(p.iter().map(|p| json!({"x": jnum(p.x), "y": jnum(p.y)})).collect())
}
fn pts_of(v: &Value) -> Vec<P2> {
    v.as_array()
        .map(|a| a.iter().map(|p| P2 { x: p["x"].as_f64().unwrap_or(f64::NAN), y: p["y"].as_f64().unwrap_or(f64::NAN) }).collect())
        .unwrap_or_default()
}
fn option_j(o: &mo::Option_) -> Value {
    json!({"key": o.key, "name": o.name, "pts": pts_j(&o.pts), "floors": jnum(o.floors), "floorHeight": jnum(o.floor_height), "use": o.use_,
           "areaM2": jnum(o.area_m2), "gfaM2": jnum(o.gfa_m2), "longest": jnum(o.longest)})
}
fn option_of(v: &Value) -> mo::Option_ {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let f = |k: &str| v[k].as_f64().unwrap_or(0.0);
    mo::Option_ {
        key: s("key"),
        name: s("name"),
        pts: pts_of(&v["pts"]),
        floors: f("floors"),
        floor_height: f("floorHeight"),
        use_: s("use"),
        area_m2: f("areaM2"),
        gfa_m2: f("gfaM2"),
        longest: f("longest"),
    }
}

#[test]
fn read_options_matches() {
    let o = oracle();
    let texts = o["in"]["texts"].as_array().expect("texts");
    for (i, (t, want)) in texts.iter().zip(o["read"].as_array().expect("read")).enumerate() {
        let text: Option<String> = match t {
            Value::String(s) if s == "$undefined" => None,
            Value::String(s) => Some(s.clone()),
            Value::Object(m) if m.contains_key("spaces") => {
                let n = m["spaces"].as_u64().unwrap_or(0) as usize;
                Some(format!("{}{}", " ".repeat(n - m["tail"].as_str().unwrap_or("").len()), m["tail"].as_str().unwrap_or("")))
            }
            // not a string in the JS (null, a number): not a text
            _ => None,
        };
        let r = mo::read_options(text.as_deref());
        let got = if r.error == Some("mo.err.size") && r.options.is_empty() && want["notes"].is_null() {
            json!({"ok": false, "error": "mo.err.size", "options": [], "program": null, "notes": null})
        } else if !r.ok && r.options.is_empty() && r.program.is_empty() && r.notes.is_empty() && want["program"].is_null() {
            json!({"ok": false, "error": r.error, "options": [], "program": null, "notes": null})
        } else {
            json!({"ok": r.ok, "error": r.error, "options": r.options.iter().map(option_j).collect::<Vec<_>>(),
                   "program": r.program.iter().map(|p| json!({"name": p.name, "count": jnum(p.count), "area_m2": jnum(p.area_m2), "ground": p.ground})).collect::<Vec<_>>(),
                   "notes": r.notes.iter().map(|n| json!({"key": "mo.note.skip", "vars": {"name": n}})).collect::<Vec<_>>()})
        };
        assert_same(want, &got, &format!("readOptions text {i}"));
    }
}

#[test]
fn fit_and_mass_match() {
    let o = oracle();
    let mut k = 0usize;
    let mut masses = o["mass"].as_array().expect("mass").iter();
    for c in o["fit"].as_array().expect("fit") {
        let opt = o["in"]["options"].as_array().expect("options").iter().find(|x| x["key"] == c["key"]).map(option_of).expect("option");
        let units = c["units"].as_str().unwrap_or("ft");
        let poly: Option<Vec<P2>> = if c["scaled"].is_null() { None } else { Some(pts_of(&c["scaled"])) };
        let r = mo::fit_option(&opt, poly.as_deref(), units);
        let want = &c["f"];
        let got = match &r {
            Ok(f) => {
                json!({"ok": true, "pts": pts_j(&f.pts), "centre": {"x": jnum(f.centre.x), "y": jnum(f.centre.y)}, "rotation": jnum(f.rotation), "inside": jnum(f.inside), "outside": jnum(f.outside)})
            }
            Err(e) => json!({"ok": false, "error": e}),
        };
        assert_same(want, &got, &format!("fitOption {} {} {}", c["units"], c["pn"], c["key"]));
        if let (Ok(f), true) = (&r, c["pn"] != "default-units") {
            let m = masses.next().expect("mass row");
            let parcel = if k % 2 == 1 { Some("par-1") } else { None };
            k += 1;
            let mass = mo::to_mass(&opt, f, parcel, units);
            assert_same(&m["m"], &mass.map_or(Value::Null, |m| m.j()), &format!("toMass {} {} {}", m["units"], m["pn"], m["key"]));
        }
    }
    assert!(masses.next().is_none());
}

#[test]
fn envelope_file_matches() {
    let o = oracle();
    let mut compared = 0;
    for e in o["env"].as_array().expect("env") {
        if e["r"].get("threw").is_some() {
            continue;
        }
        let units = e["units"].as_str().unwrap_or("ft");
        let parcel = &o["in"]["parcels"][e["pn"].as_str().unwrap_or("")];
        let mut zj = o["in"]["zones"][e["zn"].as_str().unwrap_or("")].clone();
        zj["parcel"] = parcel["id"].clone();
        let zone = clean_zone(&zj, units).expect("zone");
        let got = mo::envelope_file(parcel, &zone, units);
        assert_same(&e["r"], &got, &format!("envelopeFile {units} {} {}", e["pn"], e["zn"]));
        compared += 1;
    }
    assert!(compared >= 30);
}
