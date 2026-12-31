//! The circle and arc half of guides.js (BimCraft 0.17.0, guides_arcs.rs) against the JavaScript. Expected values are recorded by the Node
//! oracle in data/fp22_b2_guides_oracle.json:
//!   node tests/fp22_b2_guides_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::arch_guides::{Guide, PD};
use cc_bim::guides_arcs as ga;
use cc_bim::jsv::{jnum, jstr};
use serde_json::{Value as J, json};
use std::collections::HashSet;

const DOC: &str = include_str!("data/fp22_b2_guides_oracle.json");

fn pt(v: &J) -> Option<[f64; 2]> {
    ga::pt_of(Some(v))
}
fn pj(p: [f64; 2]) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn arc_j(a: &ga::Arc) -> J {
    json!({ "c": a.c, "r": a.r, "a0": a.a0, "a1": a.a1 })
}
fn poly_j(l: &[[f64; 2]]) -> J {
    json!({ "count": l.len(), "first": l.first().map_or(J::Null, |p| pj(*p)), "last": l.last().map_or(J::Null, |p| pj(*p)),
        "sumX": l.iter().fold(0.0, |s, q| s + q[0]), "sumY": l.iter().fold(0.0, |s, q| s + q[1]) })
}
fn pts_j(l: &[[f64; 2]]) -> J {
    J::Array(l.iter().map(|p| pj(*p)).collect())
}
fn circle(v: &J) -> ga::Circle {
    ga::Circle { c: pt(&v["c"]).unwrap_or([f64::NAN; 2]), r: v["r"].as_f64().unwrap_or(f64::NAN) }
}
fn line(v: &J) -> PD {
    PD { p: pt(&v["p"]).unwrap_or([f64::NAN; 2]), d: pt(&v["d"]).unwrap_or([f64::NAN; 2]) }
}
fn guide(v: &J) -> Guide {
    Guide {
        id: v["id"].as_str().unwrap_or("").into(),
        scope: "model".into(),
        level: String::new(),
        p: pt(&v["p"]).unwrap_or([0.0; 2]),
        d: pt(&v["d"]).unwrap_or([0.0; 2]),
        view: None,
        plane: None,
    }
}
/// What `crossArc` / `crossCircle` take as the other: an arc form, a circle or a line.
fn other(v: &J) -> Option<ga::Other> {
    if let Some(a) = ga::arc_of(v) {
        return Some(ga::Other::Arc(a));
    }
    if ga::is_circle(v) {
        return Some(ga::Other::Circle(circle(v)));
    }
    Some(ga::Other::Line(line(v)))
}
/// The ids a cleaner makes up (a blank or repeated id) are not the JavaScript's (`Date.now()`): both sides record them as NEW.
fn norm_id(mut v: J) -> J {
    if let Some(a) = v.as_array_mut() {
        for r in a {
            if let Some(id) = r.get("id").and_then(J::as_str) {
                if id.starts_with('g') && id.len() > 4 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) {
                    r["id"] = jstr("NEW");
                }
            }
        }
    }
    v
}

fn run(f: &str, a: &[J]) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    Some(Ok(match f {
        "cleanGuides" => {
            // only circle and arc rows: the dispatch of `cleanGuides` for them
            let mut list = a0.clone();
            if let J::String(s) = &list {
                list = serde_json::from_str(s).unwrap_or(J::Null);
            }
            if !list.is_array() && list.get("guides").is_some_and(J::is_array) {
                list = list["guides"].clone();
            }
            let mut seen = HashSet::new();
            let mut n = 0u32;
            let mut next = || {
                n += 1;
                format!("g{n:06}")
            };
            let mut out = Vec::new();
            for x in list.as_array().map(|v| v.iter().take(ga::MAX_ROWS).collect::<Vec<_>>()).unwrap_or_default() {
                if x.is_object() && x.get("arc").is_some() && x.get("c").is_none() {
                    if let Some(g) = ga::clean_arc(x, &mut seen, &mut next) {
                        out.push(g.to_json());
                    }
                } else if x.is_object() && x.get("c").is_some() {
                    if let Some(g) = ga::clean_circle(x, &mut seen, &mut next) {
                        out.push(g.to_json());
                    }
                }
            }
            norm_id(J::Array(out))
        }
        "isArc" => J::Bool(ga::is_arc(&a0)),
        "isCircle" => J::Bool(ga::is_circle(&a0)),
        "isLine" => J::Bool(ga::is_line(&a0)),
        "arcPoints" => ga::arc_of(&a0).map_or(J::Null, |x| {
            let e = ga::arc_points(&x);
            json!({ "start": pj(e.start), "mid": pj(e.mid), "end": pj(e.end) })
        }),
        "inArc" => J::Bool(ga::arc_of(&a0).is_some_and(|x| ga::in_arc(&x, pt(&a1).unwrap_or([f64::NAN; 2])))),
        "onArc" => ga::arc_of(&a0).map_or(J::Null, |x| pj(ga::on_arc(&x, pt(&a1).unwrap_or([f64::NAN; 2])))),
        "arcPolyline" => {
            let per = a1.as_f64().unwrap_or(2.0);
            poly_j(&ga::arc_of(&a0).map(|x| ga::arc_polyline(&x, per)).unwrap_or_default())
        }
        "arcThrough" => ga::arc_through(&a0, &a1, a.get(2).unwrap_or(&J::Null)).map_or(J::Null, |x| arc_j(&x)),
        "arcBy" => ga::arc_of(&a0)
            .and_then(|x| ga::arc_by(&x, a1.as_str().unwrap_or(""), a.get(2).unwrap_or(&J::Null)))
            .map_or(J::Null, |x| arc_j(&x)),
        "circleOf" => ga::circle_of(&a0, &a1).map_or(J::Null, |c| json!({ "c": c.c, "r": c.r })),
        "crossCircle" => pts_j(&ga::cross_circle(&circle(&a0), &other(&a1)?)),
        "crossArc" => match ga::arc_of(&a0) {
            Some(x) => pts_j(&ga::cross_arc(&x, &other(&a1)?)),
            None => json!([]),
        },
        "onCircle" => pj(ga::on_circle(&circle(&a0), pt(&a1)?)),
        "radiusTo" => {
            let c = ga::radius_to(&circle(&a0), pt(&a1)?);
            json!({ "c": c.c, "r": c.r })
        }
        "circlePolyline" => poly_j(&ga::circle_polyline(&circle(&a0), a1.as_u64().map_or(360, |n| n as usize))),
        "bisector" => ga::bisector(&a0, &a1, a.get(2).unwrap_or(&J::Null)).map_or(J::Null, |l| json!({ "p": l.p, "d": l.d })),
        "snapView" => {
            let lines: Vec<Guide> = a1.as_array().map(|v| v.iter().map(guide).collect()).unwrap_or_default();
            let rings: Vec<ga::Circle> = a.get(2).and_then(J::as_array).map(|v| v.iter().map(circle).collect()).unwrap_or_default();
            let tol = a.get(3).and_then(J::as_f64).unwrap_or(f64::NAN);
            let arcs: Vec<ga::Arc> = a.get(4).and_then(J::as_array).map(|v| v.iter().filter_map(ga::arc_of).collect()).unwrap_or_default();
            ga_snap(&a0, &lines, &rings, tol, &arcs)
        }
        _ => return None,
    }))
}

fn ga_snap(p: &J, lines: &[Guide], rings: &[ga::Circle], tol: f64, arcs: &[ga::Arc]) -> J {
    match ga::snap_view(pt(p).unwrap_or([f64::NAN; 2]), lines, rings, tol, arcs) {
        Some(s) => json!({ "p": s.p, "kind": s.kind, "ids": s.ids }),
        None => J::Null,
    }
}

#[test]
fn circle_and_arc_guides_match_the_javascript() {
    let bad = fp22_b2_common::check(DOC, 2500, &run);
    assert!(bad.is_empty(), "{} failures, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
