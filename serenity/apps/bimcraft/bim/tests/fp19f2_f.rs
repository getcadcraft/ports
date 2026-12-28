// Oracle test for coves_shape (coves-shape.js) and render_bim_pure (the number-and-row parts of render-bim.js): the expected values come from
// the JavaScript (node tests/fp19f2_f_oracle.mjs tests/data/fp19f2_f_oracle.json <bimcraft-0.17.0 folder> <scratch dir>), never from the Rust.
mod fp19f_common;
use cc_bim::coves_shape as cs;
use cc_bim::jsv::{jnum, num};
use cc_bim::render_bim_pure as rb;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f2_f_oracle.json");

fn nums(v: Option<&J>) -> Vec<f64> {
    v.and_then(J::as_array).map(|a| a.iter().map(|x| num(Some(x))).collect()).unwrap_or_default()
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    let opt = |i: usize| a.get(i).filter(|x| !x.is_null());
    Some(match name {
        "bimSunBase" => {
            let b = rb::bim_sun_base(a0.filter(|x| !x.is_null()));
            json!({ "month": b.month, "day": b.day, "hour": b.hour, "lat": jnum(b.lat), "lon": jnum(b.lon), "tz": jnum(b.tz) })
        }
        "bimSun" => {
            let place = opt(2).map(|p| nums(Some(p)));
            match rb::bim_sun(opt(0), opt(1), place.as_deref()).ok()? {
                Some(v) => json!([jnum(v[0]), jnum(v[1]), jnum(v[2])]),
                None => J::Null,
            }
        }
        "coveColor" => J::Bool(rb::cove_color(a0.and_then(J::as_str).unwrap_or(""))),
        "kelvinRgb" => {
            let k = match a0 {
                Some(J::String(s)) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
                other => num(other),
            };
            json!(cs::kelvin_rgb(k))
        }
        "cleanStrip" => {
            let s = cs::clean_strip(opt(0));
            json!({ "on": s.on, "kelvin": jnum(s.kelvin), "brightness": jnum(s.brightness) })
        }
        "stripColor" => json!(cs::strip_color(opt(0)).map(jnum)),
        "isGlowRgb" => {
            let c = nums(a0);
            J::Bool(cs::is_glow_rgb(c[0], c[1], c[2]))
        }
        "coveProfile" => cs::cove_profile(
            a.first().map_or(160.0, |x| if x.is_null() { 160.0 } else { num(Some(x)) }),
            a.get(1).map_or(200.0, |x| num(Some(x))),
        ),
        "stripProfile" => cs::strip_profile(),
        "stripLamps" => {
            let o = a.get(3);
            let g = |k: &str, d: f64| o.and_then(|o| o.get(k)).map_or(d, |v| num(Some(v)));
            cs::strip_lamps(a0?, a.get(1)?, opt(2), g("step", 600.0), g("max", 12.0))
        }
        "lampOp" => json!([a0?, rb::LAMP_PSET, rb::lamp_rows(a.get(1)?)]),
        _ => return None,
    })
}

#[test]
fn fp19f2_f_coves_render_bim() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
