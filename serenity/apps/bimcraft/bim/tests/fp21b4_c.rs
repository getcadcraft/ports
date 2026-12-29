// Oracle test for draw::res_roofcurved. The expected values come from the JavaScript (BimCraft 0.17.0), recorded in
// data/fp21b4_c_oracle.json by:
//   node tests/fp21b4_c_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::arch_profiles::LoopPoint;
use cc_bim::draw::res_roofcurved as rc;
use cc_bim::jsv::{jnum, num, sval};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_c_oracle.json");

fn v2s(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect()).unwrap_or_default()
}
fn pj(p: &[f64; 2]) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn pjs(p: &[[f64; 2]]) -> J {
    J::Array(p.iter().map(pj).collect())
}
fn rect_in(v: &J) -> rc::RectIn {
    match v {
        J::Array(_) => rc::RectIn::Poly(v2s(v)),
        _ => rc::RectIn::Rect(rc::Rect { x0: num(v.get("x0")), y0: num(v.get("y0")), x1: num(v.get("x1")), y1: num(v.get("y1")) }),
    }
}
fn opt_f(v: Option<&J>, d: f64) -> f64 {
    match v {
        None => d,
        Some(x) => num(Some(x)),
    }
}
const PROBE: [[f64; 2]; 14] = [
    [0.0, 0.0],
    [5000.0, 3000.0],
    [5000.0, 0.0],
    [5000.0, 6000.0],
    [5000.0, -100.0],
    [5000.0, 6100.0],
    [5000.0, 6700.0],
    [-10.0, 3000.0],
    [10000.0, 3000.0],
    [10001.0, 3000.0],
    [2500.0, 1500.0],
    [1000.0, 2999.0],
    [3000.0, 3000.0],
    [-200.0, 3200.0],
];
fn under_json(f: &dyn Fn([f64; 2]) -> Option<f64>) -> J {
    J::Array(PROBE.iter().map(|p| f(*p).map_or(J::Null, jnum)).collect())
}
fn eave_json(e: &rc::Eave) -> J {
    json!({ "run": jnum(e.run), "len": jnum(e.len), "drop": jnum(e.drop), "z": jnum(e.z), "slope": jnum(e.slope) })
}
fn glazing_of(v: &J) -> Option<rc::Glazing> {
    if v.is_null() { None } else { rc::clean_glazing(v) }
}

fn run(f: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    Some(match f {
        "barrelRoof" => {
            let o = arg(1);
            let opts = rc::BarrelOpts {
                rise: opt_f(o.get("rise"), f64::NAN),
                radius: opt_f(o.get("radius"), f64::NAN),
                along: o.get("along").and_then(J::as_str).map(str::to_string),
                thickness: opt_f(o.get("thickness"), 200.0),
                curves: opt_f(o.get("curves"), 12.0),
                eave: opt_f(o.get("eave"), 0.0),
            };
            match rc::barrel_roof(&rect_in(&arg(0)), &opts) {
                Err(e) => json!({ "error": e }),
                Ok(r) => json!({
                    "eave": jnum(r.eave), "eaveRun": jnum(r.eave_run), "eaveDrop": jnum(r.eave_drop), "zEdge": jnum(r.z_edge), "radius": jnum(r.radius),
                    "rise": jnum(r.rise), "span": jnum(r.span), "length": jnum(r.length), "along": r.along, "halfAngle": jnum(r.half_angle),
                    "arcLength": jnum(r.arc_length), "area": jnum(r.area), "facets": r.facets, "facetArea": jnum(r.facet_area), "thickness": jnum(r.thickness),
                    "section": pjs(&r.section), "under": under_json(&|p| r.underside(p)),
                }),
            }
        }
        "sectionOfProfile" => {
            let lp: Vec<LoopPoint> = match arg(0).as_array() {
                Some(l) => l
                    .iter()
                    .map(|p| LoopPoint { x: num(p.get("x")), y: num(p.get("y")), bulge: p.get("bulge").map(|b| num(Some(b))) })
                    .collect(),
                None => vec![],
            };
            match rc::section_of_profile(&lp) {
                Err(e) => json!({ "error": e }),
                Ok(s) => json!({ "section": pjs(&s.section), "width": jnum(s.width), "rise": jnum(s.rise) }),
            }
        }
        "profileRoof" => {
            let o = arg(1);
            let opts = rc::ProfileOpts {
                section: v2s(&o["section"]),
                along: o.get("along").and_then(J::as_str).map(str::to_string),
                thickness: opt_f(o.get("thickness"), 200.0),
                eave: opt_f(o.get("eave"), 0.0),
                flip: o.get("flip") == Some(&J::Bool(true)),
            };
            // a missing section (null) is a refusal as for an empty list
            match rc::profile_roof(&rect_in(&arg(0)), &opts) {
                Err(e) => json!({ "error": e }),
                Ok(r) => json!({
                    "rise": jnum(r.rise), "span": jnum(r.span), "length": jnum(r.length), "along": r.along, "arcLength": jnum(r.arc_length), "area": jnum(r.area),
                    "facets": r.facets, "facetArea": jnum(r.facet_area), "thickness": jnum(r.thickness), "section": pjs(&r.section),
                    "eaves": [eave_json(&r.eaves[0]), eave_json(&r.eaves[1])], "eave": jnum(r.eave), "eaveRun": jnum(r.eave_run), "eaveDrop": jnum(r.eave_drop),
                    "zEdge": jnum(r.z_edge), "under": under_json(&|p| r.underside(p)),
                }),
            }
        }
        "mansardProfile" => {
            let o = arg(0);
            match rc::mansard_profile(num(o.get("lower")), num(o.get("upper")), num(o.get("breakHeight")), num(o.get("half"))) {
                Err(e) => json!({ "error": e }),
                Ok(m) => {
                    let zs: Vec<J> = [-1.0, 0.0, 100.0, 500.0, 1000.0, 1500.0, 2000.0, 3000.0, 4999.0, 5000.0, 9999.0]
                        .iter()
                        .map(|d| jnum(m.z(*d)))
                        .collect();
                    json!({ "run1": jnum(m.run1), "run2": jnum(m.run2), "top": jnum(m.top), "lowerSlope": jnum(m.lower_slope), "upperSlope": jnum(m.upper_slope), "z": zs })
                }
            }
        }
        "glazedPanes" => {
            let o = arg(0);
            let g = |k: &str| opt_f(o.get(k), f64::NAN);
            match rc::glazed_panes(
                g("length"),
                g("width"),
                g("alongSpacing"),
                g("alongCount"),
                g("acrossSpacing"),
                g("acrossCount"),
                opt_f(o.get("barWidth"), 50.0),
            ) {
                Err(e) => json!({ "error": e }),
                Ok(p) => {
                    json!({ "cols": p.cols, "rows": p.rows, "count": p.count, "paneW": jnum(p.pane_w), "paneH": jnum(p.pane_h), "area": jnum(p.area), "barArea": jnum(p.bar_area) })
                }
            }
        }
        "cleanGlazing" => rc::clean_glazing(&arg(0)).map_or(J::Null, |g| g.to_json()),
        "glazingText" => J::String(rc::glazing_text(glazing_of(&arg(0)).as_ref())),
        "glazePlane" => {
            let o = arg(1);
            match rc::glaze_plane(
                &v2s(&arg(0)),
                opt_f(o.get("along"), f64::NAN),
                opt_f(o.get("across"), f64::NAN),
                opt_f(o.get("barW"), 50.0),
            ) {
                Err(e) => json!({ "error": e }),
                Ok(g) => json!({
                    "panes": g.panes.iter().map(|p| pjs(p)).collect::<Vec<_>>(), "bars": g.bars.iter().map(|p| pjs(p)).collect::<Vec<_>>(),
                    "cols": g.cols, "rows": g.rows, "paneW": jnum(g.pane_w), "paneH": jnum(g.pane_h), "paneArea": jnum(g.pane_area), "barArea": jnum(g.bar_area),
                }),
            }
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let _ = sval;
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} of the cases differ:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
