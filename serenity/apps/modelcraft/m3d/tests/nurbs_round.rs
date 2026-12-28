//! JS-oracle test for `round_corners` (nurbs/fit.js roundCorners of the 0.17.0 tree, run under Node): polylines, closed
//! polygons, a corner that folds back, smooth curves (nothing to round) and the bad-tolerance refusals. Expected values are Node
//! output (`data/nurbs_round_oracle.json`), made with
//!   node oracle_round.mjs > tests/data/nurbs_round_oracle.json
//! Floats are compared to 1e-9 (relative, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_fit::round_corners;
use nurbs_g3_util::*;
use serde_json::json;

const ORACLE: &str = include_str!("data/nurbs_round_oracle.json");

#[test]
fn round_corners_matches_js() {
    let w = parse(ORACLE);
    for c in list(&w["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let got = match round_corners(&curve(&c["curve"]), num(&c["tol"])) {
            Ok(r) => {
                let cv = &r.curve;
                json!({ "ok": { "rounded": r.rounded, "kept": r.kept, "maxDeviation": r.max_deviation,
                    "curve": { "deg": cv.deg, "knots": cv.knots, "cvs": cv.cvs, "n": cv.cvs.len() } } })
            }
            Err(e) => json!({ "err": e.code }),
        };
        let mut want = c["r"].clone();
        if let Some(o) = want.get_mut("ok") {
            let cv = curve(&o["curve"]);
            o["curve"] = json!({ "deg": cv.deg, "knots": cv.knots, "cvs": cv.cvs, "n": cv.cvs.len() });
        }
        if want.get("err").is_some() {
            want = json!({ "err": want["err"] });
        }
        same(name, &got, &want);
    }
}
