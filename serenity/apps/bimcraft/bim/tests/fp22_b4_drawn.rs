//! sheet-drawn.js (BimCraft 0.17.0): the site plan, the roof plan and the build-up detail against the JavaScript (oracle file
//! data/fp22_b4_drawn_oracle.json):
//!   node tests/oracle_js/fp22_b4_drawn.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::dim_ends::Active;
use cc_bim::jsv::{jnum, jobj, jstr};
use cc_bim::sheet_drawn as sd;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_drawn_oracle.json");

fn proj(k: f64) -> impl Fn([f64; 2]) -> [f64; 2] {
    move |[x, y]| [20.0 + x * k, 200.0 - y * k]
}
fn bounds(bs: &[sd::Bounds]) -> J {
    J::Array(bs.iter().map(sd::Bounds::to_json).collect())
}
fn scales(s: &[f64]) -> J {
    J::Array(s.iter().map(|x| jnum(*x)).collect())
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let len = |mm: f64| format!("{:.2} m", mm.round() / 1000.0);
    let setback = |t: &str| format!("setback {t}");
    let line = |k: &str| format!("L:{k}");
    let total = |t: &str| format!("total {t}");
    let side = |k: &str| format!("S:{k}");
    let words = sd::Words { len: &len, setback: &setback, line: &line, total: &total, side: &side };
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    Some(Ok(match f {
        "siteView" => {
            let v = sd::SiteView::new(doc["sites"].get(a0.as_str()?)?);
            let mut act = Active::default();
            act.set_drawing(Some(&jobj(vec![("dashes", doc["dashes"].get(a1.as_str()?)?.clone())])));
            let k = a.get(2)?.as_f64()?;
            json!({ "scales": scales(&v.scales()), "bounds": bounds(&[v.bounds_at(0.5), v.bounds_at(1.0), v.bounds_at(100.0)]), "items": v.items(&proj(k), k, &words, &act) })
        }
        "roofView" => {
            let v = sd::RoofView::new(doc["roofs"].get(a0.as_str()?)?);
            let k = a1.as_f64()?;
            json!({ "scales": scales(&v.scales()), "bounds": bounds(&[v.bounds_at(1.0), v.bounds_at(50.0), v.bounds_at(100.0)]), "items": v.items(&proj(k), k, &words) })
        }
        "buildupView" => {
            let v = sd::BuildupView::new(doc["builds"].get(a0.as_str()?)?, &words);
            let k = a1.as_f64()?;
            let labels: Vec<J> = [4.0, 5.0, 8.0, 10.0, 16.0, 20.0].iter().map(|r| jstr(&v.label(*r))).collect();
            json!({ "scales": scales(&v.scales()), "labels": labels, "bounds": bounds(&[v.bounds_at(1.0), v.bounds_at(5.0), v.bounds_at(10.0), v.bounds_at(20.0)]), "items": v.items(&proj(k), k, &words) })
        }
        "barLength" => {
            let (mm, n, unit) = sd::bar_length(a0.as_f64()?, a1.as_bool()?);
            json!({ "mm": mm, "n": n, "unit": unit })
        }
        "scalesOf" => scales(&sd::scales_of(a0.as_str()?, a1.as_bool()?)),
        "hatch" | "zigzag" => {
            let b: Vec<f64> = a0.as_array()?.iter().filter_map(J::as_f64).collect();
            let bx = [*b.first()?, *b.get(1)?, *b.get(2)?, *b.get(3)?];
            let mut out = Vec::new();
            if f == "hatch" {
                sd::hatch(&mut out, &proj(0.1), bx, a1.as_f64()?);
            } else {
                sd::zigzag(&mut out, &proj(0.1), bx, a1.as_bool()?);
            }
            J::Array(out)
        }
        _ => return None,
    }))
}

#[test]
fn sheet_drawn_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 90, &run);
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
