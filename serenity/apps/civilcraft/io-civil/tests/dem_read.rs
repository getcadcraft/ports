//! dem-read.js (0.17.0) against the module run under Node, on generated USGS DEM texts (fixed-column header, profiles with and without
//! line ends and padding, voids, a cut profile, the coordinate systems and units, and every refusal). The text of each case is in the
//! oracle. The grid is compared by size, count of values, sum, first / last and the top row.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs dem_oracle.mjs > tests/data/dem_read_oracle.json`.
use cc_io_civil::dem_read::read_usgs_dem;
use serde_json::Value;

fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())), "{what}: {a} vs {b}");
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

#[test]
fn usgs_dems_read_as_the_javascript_does() {
    let o: Value = serde_json::from_str(include_str!("data/dem_read_oracle.json")).unwrap_or(Value::Null);
    let cases = o.as_object().cloned().unwrap_or_default();
    assert!(cases.len() >= 25);
    for (k, c) in &cases {
        let text = c["text"].as_str().unwrap_or("");
        let r = &c["r"];
        match (read_usgs_dem(text), r.get("err").and_then(Value::as_str)) {
            (Err(e), Some(want)) => assert_eq!(e, want, "{k}: the refusal"),
            (Err(e), None) => panic!("{k}: refused with {e}, the JavaScript read it"),
            (Ok(_), Some(want)) => panic!("{k}: read, the JavaScript refused with {want}"),
            (Ok(d), None) => {
                let w = &r["ok"];
                assert_eq!(d.name, w["name"].as_str().unwrap_or(""), "{k}: name");
                assert_eq!((d.width, d.height), (num(&w["width"]) as usize, num(&w["height"]) as usize), "{k}: size");
                for (n, got) in [
                    ("x0", d.x0),
                    ("y0", d.y0),
                    ("dx", d.dx),
                    ("dy", d.dy),
                    ("nodata", d.nodata),
                    ("level", d.level),
                    ("sides", d.sides),
                    ("lo", d.lo),
                    ("hi", d.hi),
                ] {
                    near(got, num(if n == "lo" || n == "hi" { &w["header"][n] } else { &w[n] }), &format!("{k}: {n}"));
                }
                if w["zone"].is_null() {
                    assert!(d.zone.is_nan(), "{k}: zone");
                } else {
                    near(d.zone, num(&w["zone"]), &format!("{k}: zone"));
                }
                assert_eq!(d.system, w["system"].as_str().unwrap_or(""), "{k}: system");
                assert_eq!(d.xy_unit, w["xyUnit"].as_str().unwrap_or(""), "{k}: xyUnit");
                assert_eq!(d.z_unit, w["zUnit"].as_str().unwrap_or(""), "{k}: zUnit");
                assert_eq!(d.epsg.map(f64::from), w["epsg"].as_f64(), "{k}: epsg");
                assert_eq!(d.profiles as f64, num(&w["profiles"]), "{k}: profiles");
                assert_eq!((d.voids as f64, d.cells as f64), (num(&w["voids"]), num(&w["cells"])), "{k}: counts");
                let notes: Vec<&str> = w["notes"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                assert_eq!(d.notes, notes, "{k}: notes");
                near(d.min.unwrap_or(f64::NAN), num(&w["min"]), &format!("{k}: min"));
                near(d.max.unwrap_or(f64::NAN), num(&w["max"]), &format!("{k}: max"));
                assert_eq!(d.z.len() as f64, num(&w["zn"]), "{k}: grid size");
                let fin: Vec<f64> = d.z.iter().filter(|v| !v.is_nan()).map(|v| f64::from(*v)).collect();
                assert_eq!(fin.len() as f64, num(&w["zfin"]), "{k}: values");
                near(fin.iter().sum::<f64>(), num(&w["zsum"]), &format!("{k}: sum"));
                let same = |g: f32, want: &Value, n: &str| {
                    if want.is_null() {
                        assert!(g.is_nan(), "{k}: {n}");
                    } else {
                        near(f64::from(g), num(want), &format!("{k}: {n}"));
                    }
                };
                same(d.z[0], &w["zfirst"], "first");
                same(d.z[d.z.len() - 1], &w["zlast"], "last");
                let top: Vec<Value> = w["zrow0"].as_array().cloned().unwrap_or_default();
                for (i, want) in top.iter().enumerate() {
                    if want == "NaN" {
                        assert!(d.z[i].is_nan(), "{k}: top row {i}");
                    } else {
                        near(f64::from(d.z[i]), num(want), &format!("{k}: top row {i}"));
                    }
                }
            }
        }
    }
}
