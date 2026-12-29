// Oracle test for sheet_order, sun_shadows_study, phase_scene, plan_turn, viewport_types: the expected values come from
// the JavaScript (node tests/fp19f_a_oracle.mjs <out> <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::jsv::{jarr_f, jnum, jobj, jstr, num, sval, truthy};
use cc_bim::{phase_scene as ps, plan_turn as pt, sheet_order as so, sun_shadows_study as ss, viewport_types as vt};
use serde_json::Value as J;

fn f(a: &[J], i: usize) -> f64 {
    num(a.get(i))
}
fn p2(a: &[J], i: usize) -> [f64; 2] {
    match a.get(i) {
        Some(J::Array(v)) => [num(v.first()), num(v.get(1))],
        _ => [f64::NAN, f64::NAN],
    }
}
fn p4(a: &[J], i: usize) -> [f64; 4] {
    match a.get(i) {
        Some(J::Array(v)) => [num(v.first()), num(v.get(1)), num(v.get(2)), num(v.get(3))],
        _ => [f64::NAN; 4],
    }
}
fn pj(p: [f64; 2]) -> J {
    jarr_f(&p)
}
fn some_p2(a: &[J], i: usize) -> Option<[f64; 2]> {
    match a.get(i) {
        Some(J::Array(_)) => Some(p2(a, i)),
        _ => None,
    }
}
fn bb(v: Option<&J>) -> Option<vt::Bb> {
    let v = v?;
    if !v.is_object() {
        return None;
    }
    Some(vt::Bb { x0: num(v.get("x0")), y0: num(v.get("y0")), x1: num(v.get("x1")), y1: num(v.get("y1")) })
}
fn frame_of(v: &J) -> ss::Frame {
    ss::Frame { date: sval(v.get("date")), minutes: num(v.get("minutes")) }
}
fn frames(v: Vec<ss::Frame>) -> J {
    J::Array(v.iter().map(|x| jobj(vec![("date", jstr(&x.date)), ("minutes", jnum(x.minutes))])).collect())
}
fn type_j(t: &vt::VpType) -> J {
    jobj(vec![
        ("name", jstr(&t.name)),
        ("key", jstr(t.key)),
        ("title", J::Bool(t.title)),
        ("line", J::Bool(t.line)),
        ("scale", J::Bool(t.scale)),
        ("frame", J::Bool(t.frame)),
    ])
}

fn run(name: &str, a: &[J]) -> Option<J> {
    Some(match name {
        "cleanSheetOrder" => so::clean_sheet_order_json(a.first()),
        "sheetOrder" => {
            let list: Vec<J> = a.first().and_then(|x| x.as_array()).cloned().unwrap_or_default();
            J::Array(so::sheet_order(&list, a.get(1)))
        }
        "parseDisciplines" => J::Array(so::parse_disciplines(a.first()).iter().map(|s| jstr(s)).collect()),
        "gifSize" => {
            let (w, h) = ss::gif_size(f(a, 0), f(a, 1), if a.len() > 2 { f(a, 2) } else { 900.0 });
            jobj(vec![("w", jnum(w)), ("h", jnum(h))])
        }
        "dayFrames" => frames(ss::day_frames(&sval(a.first()), f(a, 1), f(a, 2), f(a, 3))),
        "yearFrames" => frames(ss::year_frames(&sval(a.first()), f(a, 1))),
        "sunFrame" => match ss::sun_frame(&sval(a.first())) {
            None => J::Null,
            Some(x) => jobj(vec![
                ("date", jstr(&x.date)),
                ("minutes", jnum(x.minutes)),
                (
                    "box",
                    x.b.map_or(J::Null, |b| jobj(vec![("x0", jnum(b.x0)), ("y0", jnum(b.y0)), ("x1", jnum(b.x1)), ("y1", jnum(b.y1))])),
                ),
            ]),
        },
        "sunFrameText" => {
            let b = a.get(1).filter(|v| v.is_object()).map(|v| ss::Box4 {
                x0: num(v.get("x0")),
                y0: num(v.get("y0")),
                x1: num(v.get("x1")),
                y1: num(v.get("y1")),
            });
            jstr(&ss::sun_frame_text(&frame_of(&a[0]), b.as_ref()))
        }
        "frameName" => jstr(&ss::frame_name(f(a, 0) as usize, &frame_of(&a[1]))),
        "sheetGrid" => {
            let (c, r) = ss::sheet_grid(f(a, 0) as usize, f(a, 1), f(a, 2));
            jobj(vec![("cols", jnum(c as f64)), ("rows", jnum(r as f64))])
        }
        "cleanPhaseView" => jstr(ps::clean_phase_view(a.first())),
        "phaseLook" => jstr(ps::phase_look(a.first(), a.get(1).and_then(|x| x.as_str()), truthy(a.get(2)))),
        "phaseSceneOf" => ps::phase_scene_of(&a[0], a.get(1), truthy(a.get(2)), None),
        "phaseProjection" => {
            let table = a[1].clone();
            let of = move |k: &J| table.get(sval(Some(k))).and_then(|x| x.as_str()).map(str::to_string);
            ps::phase_projection(&a[0], &of, a.get(2), truthy(a.get(3)))
        }
        "normDeg" => jnum(pt::norm_deg(num(a.first()))),
        "upright" => jnum(pt::upright(num(a.first()))),
        "northOfAngle" => pj(pt::north_of_angle(num(a.first()))),
        "turnPt" => pj(pt::turn_pt(p2(a, 0), f(a, 1))),
        "unturnPt" => pj(pt::unturn_pt(p2(a, 0), f(a, 1))),
        "pageStep" => pj(pt::page_step(p2(a, 0), f(a, 1))),
        "textRot" => jnum(pt::text_rot(f(a, 0), f(a, 1), truthy(a.get(2)))),
        "northTurn" => jnum(pt::north_turn(some_p2(a, 0))),
        "northAngle" => jnum(pt::north_angle(some_p2(a, 0))),
        "northArrow" => {
            let (s, h, l) = pt::north_arrow(p2(a, 0));
            jobj(vec![
                ("shaft", J::Array(s.iter().map(|p| pj(*p)).collect())),
                ("head", J::Array(h.iter().map(|p| pj(*p)).collect())),
                ("letter", pj(l)),
            ])
        }
        "squareTurn" => jnum(pt::square_turn(p2(a, 0), p2(a, 1))),
        "viewTurn" => jnum(pt::view_turn(a.first().filter(|v| !v.is_null()), some_p2(a, 1))),
        "cleanTurn" => J::Object(pt::clean_turn_json(a.first().filter(|v| !v.is_null()))),
        "viewCrop" => jarr_f(&pt::view_crop(p4(a, 0), f(a, 1))),
        "storedCrop" => jarr_f(&pt::stored_crop(p4(a, 0), f(a, 1))),
        "pageRect" => jarr_f(&pt::page_rect(p2(a, 0), p2(a, 1), f(a, 2))),
        "rectCorners" => J::Array(pt::rect_corners(p4(a, 0), f(a, 1)).iter().map(|p| pj(*p)).collect()),
        "turnMatrix" => {
            let m = match a.first() {
                Some(J::Array(v)) => [0, 1, 2, 3, 4, 5].map(|i| num(v.get(i))),
                _ => [f64::NAN; 6],
            };
            jarr_f(&pt::turn_matrix(m, f(a, 1)))
        }
        "turnedSize" => {
            let (w, h) = pt::turned_size(f(a, 0), f(a, 1), f(a, 2));
            jobj(vec![("w", jnum(w)), ("h", jnum(h))])
        }
        "turnScene" => pt::turn_scene(&a[0]),
        "uprightScene" => pt::upright_scene(&a[0], f(a, 1)),
        "turnSheetItems" => J::Array(pt::turn_sheet_items(a[0].as_array().map(Vec::as_slice).unwrap_or(&[]), p2(a, 1), f(a, 2))),
        "cleanType" => vt::clean_type(a.first().filter(|v| !v.is_null())).unwrap_or(J::Null),
        "typeOf" => {
            let own: Vec<vt::VpType> = a
                .first()
                .and_then(|x| x.as_array())
                .map(|l| {
                    l.iter()
                        .map(|t| vt::VpType {
                            name: sval(t.get("name")),
                            key: "",
                            title: truthy(t.get("title")),
                            line: truthy(t.get("line")),
                            scale: truthy(t.get("scale")),
                            frame: truthy(t.get("frame")),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let t = vt::type_of(&own, &sval(a.get(1)));
            if t.key.is_empty() {
                jobj(vec![
                    ("name", jstr(&t.name)),
                    ("title", J::Bool(t.title)),
                    ("line", J::Bool(t.line)),
                    ("scale", J::Bool(t.scale)),
                    ("frame", J::Bool(t.frame)),
                ])
            } else {
                type_j(&t)
            }
        }
        "cleanCrop" => vt::clean_crop(a.first()).map_or(J::Null, |c| jarr_f(&c)),
        "cropBounds" => match vt::crop_bounds(bb(a.first()), a.get(1)) {
            None => J::Null,
            Some(b) => jobj(vec![("x0", jnum(b.x0)), ("y0", jnum(b.y0)), ("x1", jnum(b.x1)), ("y1", jnum(b.y1))]),
        },
        "dragCrop" => {
            let o = &a[0];
            let (Some(bbv), Some(full)) = (bb(o.get("bb")), bb(o.get("full"))) else { return None };
            let pnt = match o.get("point") {
                Some(J::Array(v)) => [num(v.first()), num(v.get(1))],
                _ => [f64::NAN; 2],
            };
            let at = match o.get("at") {
                Some(J::Array(v)) => [num(v.first()), num(v.get(1))],
                _ => [f64::NAN; 2],
            };
            let min = if o.get("min").is_some() { num(o.get("min")) } else { 5.0 };
            let turn = if o.get("turn").is_some() { num(o.get("turn")) } else { 0.0 };
            let d = vt::drag_crop(bbv, full, num(o.get("ratio")), turn, at, &sval(o.get("handle")), pnt, min);
            jobj(vec![("crop", d.crop.map_or(J::Null, |c| jarr_f(&c))), ("at", pj(d.at))])
        }
        "uncrop" => {
            let o = &a[0];
            let (Some(bbv), Some(full)) = (bb(o.get("bb")), bb(o.get("full"))) else { return None };
            let at = match o.get("at") {
                Some(J::Array(v)) => [num(v.first()), num(v.get(1))],
                _ => [f64::NAN; 2],
            };
            pj(vt::uncrop(bbv, full, num(o.get("ratio")), if o.get("turn").is_some() { num(o.get("turn")) } else { 0.0 }, at))
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let bad = fp19f_common::check(include_str!("data/fp19f_a_oracle.json"), &run);
    assert!(bad.is_empty(), "{} failures, first 15:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
