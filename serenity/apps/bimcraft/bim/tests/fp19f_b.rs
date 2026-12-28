// Oracle test for view_display, hand_lines, sheet_own_notes, stair_plan_graphics, plan_regions: the expected values come
// from the JavaScript (node tests/fp19f_b_oracle.mjs <out> <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use std::collections::HashSet;

use cc_bim::jsv::{jarr_f, jnum, jobj, jstr, num, sval, truthy};
use cc_bim::{hand_lines as hl, plan_regions as pr, sheet_own_notes as on, stair_plan_graphics as sg, view_display as vd};
use serde_json::{Map, Value as J};

fn f(a: &[J], i: usize) -> f64 {
    num(a.get(i))
}
fn st(a: &[J], i: usize) -> String {
    match a.get(i) {
        Some(J::String(s)) => s.clone(),
        _ => String::new(),
    }
}
fn opt_set(v: Option<&J>) -> Option<vd::Setting> {
    vd::clean_setting(v.filter(|x| !x.is_null()))
}
fn set_j(s: Option<vd::Setting>) -> J {
    s.map_or(J::Null, |x| x.json())
}
fn strs(v: Option<&J>) -> Vec<String> {
    match v {
        Some(J::Array(a)) => a.iter().map(|x| sval(Some(x))).collect(),
        _ => Vec::new(),
    }
}
fn p2s(v: Option<&J>) -> Vec<[f64; 2]> {
    match v {
        Some(J::Array(a)) => a
            .iter()
            .map(|p| match p {
                J::Array(q) => [num(q.first()), num(q.get(1))],
                _ => [f64::NAN; 2],
            })
            .collect(),
        _ => Vec::new(),
    }
}
fn pj(v: &[[f64; 2]]) -> J {
    J::Array(v.iter().map(|p| jarr_f(p)).collect())
}
fn polys_j(v: &[Vec<[f64; 2]>]) -> J {
    J::Array(v.iter().map(|p| pj(p)).collect())
}
fn flat(v: Option<&J>) -> Vec<f64> {
    match v {
        Some(J::Array(a)) => a.iter().map(|x| num(Some(x))).collect(),
        _ => Vec::new(),
    }
}
fn sum_poly(p: &[[f64; 2]]) -> Map<String, J> {
    let mut m = Map::new();
    m.insert("n".into(), jnum(p.len() as f64));
    m.insert("first".into(), p.first().map_or(J::Null, |x| jarr_f(x)));
    m.insert("last".into(), p.last().map_or(J::Null, |x| jarr_f(x)));
    m.insert("sx".into(), jnum(p.iter().map(|q| q[0]).sum()));
    m.insert("sy".into(), jnum(p.iter().map(|q| q[1]).sum()));
    m.insert("sxi".into(), jnum(p.iter().enumerate().map(|(i, q)| q[0] * i as f64).sum()));
    m.insert("syi".into(), jnum(p.iter().enumerate().map(|(i, q)| q[1] * i as f64).sum()));
    m
}
fn sum_polys(l: &[Vec<[f64; 2]>]) -> J {
    J::Array(l.iter().map(|p| J::Object(sum_poly(p))).collect())
}
fn sum_strokes(l: &[(Vec<[f64; 2]>, usize)]) -> J {
    J::Array(
        l.iter()
            .map(|(p, pass)| {
                let mut m = sum_poly(p);
                m.insert("pass".into(), jnum(*pass as f64));
                J::Object(m)
            })
            .collect(),
    )
}
fn measure(id: &str) -> Box<dyn Fn(&str, f64, bool) -> f64> {
    if id == "alt" {
        Box::new(|s: &str, size: f64, bold: bool| cc_bim::js::len16(s) as f64 * size * 0.4 + if bold { 1.0 } else { 0.0 })
    } else {
        Box::new(on::estimate)
    }
}
fn opts_of(v: Option<&J>) -> (String, f64) {
    (sval(v.and_then(|o| o.get("key"))), v.and_then(|o| o.get("paper")).map_or(f64::NAN, |x| num(Some(x))))
}
fn table_who<'a>(who: &'a J) -> impl Fn(&J) -> Option<(String, String)> + 'a {
    move |x: &J| {
        let id = sval(x.get("id").or(Some(x)));
        who.get(&id).map(|w| (sval(w.get("guid")), sval(w.get("category"))))
    }
}
fn seg4(v: &J) -> [f64; 4] {
    let a = flat(Some(v));
    [
        a.first().copied().unwrap_or(f64::NAN),
        a.get(1).copied().unwrap_or(f64::NAN),
        a.get(2).copied().unwrap_or(f64::NAN),
        a.get(3).copied().unwrap_or(f64::NAN),
    ]
}

fn run(name: &str, a: &[J]) -> Option<J> {
    let who_tab = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    Some(match name {
        // ---- view-display
        "cleanSetting" => set_j(vd::clean_setting(a.first())),
        "fillAlpha" => jnum(vd::fill_alpha(opt_set(a.first()).as_ref())),
        "cleanDisplay" => vd::clean_display(a.first()).json(),
        "isEmptyDisplay" => J::Bool(vd::is_empty_display(a.first())),
        "serializeDisplay" => jstr(&vd::serialize_display(a.first())),
        "templateDisplay" => vd::template_display(a.first()).json(),
        "clearAllElements" => vd::clear_all_elements(a.first()).json(),
        "displayOf" => set_j(vd::display_of(a.first(), &st(a, 1), a.get(2).and_then(|x| x.as_str()))),
        "setElements" => {
            let g = strs(a.get(1));
            let gr: Vec<&str> = g.iter().map(String::as_str).collect();
            vd::set_elements(a.first(), &gr, a.get(2).filter(|x| !x.is_null())).json()
        }
        "clearElements" => {
            let g = strs(a.get(1));
            let gr: Vec<&str> = g.iter().map(String::as_str).collect();
            vd::clear_elements(a.first(), &gr).json()
        }
        "setCategory" => vd::set_category(a.first(), &st(a, 1), a.get(2).filter(|x| !x.is_null())).json(),
        "countElements" => {
            let live: Option<HashSet<String>> = a.get(1).filter(|x| !x.is_null()).map(|x| strs(Some(x)).into_iter().collect());
            jnum(vd::count_elements(a.first(), live.as_ref()) as f64)
        }
        "pruneDisplay" => {
            let live: Option<HashSet<String>> = a.get(1).filter(|x| !x.is_null()).map(|x| strs(Some(x)).into_iter().collect());
            vd::prune_display(a.first(), live.as_ref()).json()
        }
        "parseDisplay" => vd::parse_display(a.first().and_then(|x| x.as_str())).json(),
        "paleHex" => vd::pale_hex(a.first().unwrap_or(&J::Null), f(a, 1)),
        "halftoneColor" => jstr(vd::halftone_color(opt_set(a.first()).as_ref(), &st(a, 1))),
        "paleItem" => vd::pale_item(a.first()?, truthy(a.get(1)), a.get(2).filter(|x| !x.is_null()).map(|x| num(Some(x)))),
        "applyDisplayToScene" => {
            let who = jobj(vec![]);
            let _ = who;
            let tab = J::Object(
                [
                    ("w1", ("g1", "IfcWall")),
                    ("w2", ("g2", "IfcDoor")),
                    ("w3", ("g3", "IfcSlab")),
                    ("w4", ("zz", "IfcDoor")),
                    ("7", ("g1", "")),
                ]
                .iter()
                .map(|(k, (g, c))| (k.to_string(), jobj(vec![("guid", jstr(g)), ("category", jstr(c))])))
                .collect(),
            );
            vd::apply_display_to_scene(a.first()?, a.get(1).filter(|x| !x.is_null()), &table_who(&tab))
        }
        "applyDisplayToView" => {
            let tab = J::Object(
                [
                    ("w1", ("g1", "IfcWall")),
                    ("w2", ("g2", "IfcDoor")),
                    ("w3", ("g3", "IfcSlab")),
                    ("w4", ("zz", "IfcDoor")),
                    ("7", ("g1", "")),
                ]
                .iter()
                .map(|(k, (g, c))| (k.to_string(), jobj(vec![("guid", jstr(g)), ("category", jstr(c))])))
                .collect(),
            );
            let _ = who_tab(0);
            let who =
                move |k: &J| -> Option<(String, String)> { tab.get(sval(Some(k))).map(|w| (sval(w.get("guid")), sval(w.get("category")))) };
            vd::apply_display_to_view(a.first()?, a.get(1).filter(|x| !x.is_null()), &who)
        }
        // ---- hand-lines
        "maxDev" => jnum(hl::max_dev(&st(a, 0), f(a, 1), f(a, 2))),
        "passLook" => {
            let (al, w) = hl::pass_look(&st(a, 0), f(a, 1) as usize);
            jobj(vec![("alpha", jnum(al)), ("wMul", jnum(w))])
        }
        "fade" => jnum(hl::fade(f(a, 0), f(a, 1))),
        "handPath" => {
            let s = seg4(a.first()?);
            let (key, paper) = opts_of(a.get(3));
            sum_polys(&hl::hand_path(s, &st(a, 1), f(a, 2), &hl::Opts { key: &key, paper }))
        }
        "handArc" => {
            let (key, paper) = opts_of(a.get(7));
            sum_polys(&hl::hand_arc(f(a, 0), f(a, 1), f(a, 2), f(a, 3), f(a, 4), &st(a, 5), f(a, 6), &hl::Opts { key: &key, paper }))
        }
        "handPoly" => {
            let (key, paper) = opts_of(a.get(4));
            sum_polys(&hl::hand_poly(&p2s(a.first()), truthy(a.get(1)), &st(a, 2), f(a, 3), &hl::Opts { key: &key, paper }))
        }
        "handStrokes" | "handSegStrokes" | "handArcStrokes" => {
            let h = a.last()?;
            let (key, hand) = (sval(h.get("key")), sval(h.get("hand")));
            let s = hl::Style { hand: &hand, strength: num(h.get("strength")), key: &key, paper: num(h.get("paper")) };
            match name {
                "handStrokes" => sum_strokes(&hl::hand_strokes(&p2s(a.first()), truthy(a.get(1)), &s)),
                "handSegStrokes" => sum_strokes(&hl::hand_seg_strokes(&flat(a.first()), &s)),
                _ => {
                    let o = a.first()?;
                    let c = match o.get("c") {
                        Some(J::Array(q)) => [num(q.first()), num(q.get(1))],
                        _ => [f64::NAN; 2],
                    };
                    sum_strokes(&hl::hand_arc_strokes(c, num(o.get("r")), num(o.get("a0")), num(o.get("a1")), &s))
                }
            }
        }
        "normHand" => hl::norm_hand(a.first().filter(|x| !x.is_null())).unwrap_or(J::Null),
        "drawnHand" => match hl::drawn_hand(a.first().filter(|x| !x.is_null())) {
            None => J::Null,
            Some((h, s, k)) => {
                let mut m = Map::new();
                m.insert("hand".into(), jstr(&h));
                m.insert("strength".into(), s);
                if let Some(k) = k {
                    m.insert("key".into(), k);
                }
                J::Object(m)
            }
        },
        // ---- sheet-own-notes
        "cleanSet" => on::clean_set(a.first().filter(|x| !x.is_null())),
        "cleanCalcSet" => on::clean_calc_set(a.first().filter(|x| !x.is_null())),
        "cleanPlaced" => J::Array(on::clean_placed(a.first())),
        "cleanCalcPlaced" => J::Array(on::clean_calc_placed(a.first())),
        "cleanSymbolPlace" => on::clean_symbol_place(a.first().filter(|x| !x.is_null())).unwrap_or(J::Null),
        "cleanLegendFit" => on::clean_legend_fit(a.first().filter(|x| !x.is_null())).unwrap_or(J::Null),
        "parseMarkup" => J::Array(on::parse_markup(&st(a, 0)).iter().map(|b| b.json()).collect()),
        "fillFields" => {
            let (t, u) = on::fill_fields(&st(a, 0), a.get(1));
            J::Array(vec![jstr(&t), J::Array(u.iter().map(|s| jstr(s)).collect())])
                .as_array()
                .map(|v| jobj(vec![("text", v[0].clone()), ("unfilled", v[1].clone())]))?
        }
        "wrapText" => {
            let m = measure(&st(a, 4));
            J::Array(on::wrap_text(&st(a, 0), f(a, 1), f(a, 2), &*m, truthy(a.get(3))).iter().map(|s| jstr(s)).collect())
        }
        "layOutNotes" => {
            let m = measure(&st(a, 5));
            let values = jobj(vec![("sheet.number", jstr("A-101")), ("date", jstr("2026-12-28"))]);
            let o = on::NotesOpts {
                width: f(a, 1),
                height: f(a, 2),
                columns: f(a, 3),
                size: f(a, 4),
                measure: &*m,
                values: Some(&values),
                skip: f(a, 6) as usize,
            };
            on::lay_out_notes(a.first().filter(|x| !x.is_null()), &o)
        }
        "ownNotesItems" => J::Array(on::own_notes_items(a.first()?, f(a, 1), f(a, 2))),
        "layOutCalc" => {
            let m = measure(&st(a, 5));
            on::lay_out_calc(a.first().filter(|x| !x.is_null()), a.get(1).filter(|x| !x.is_null()), f(a, 2), f(a, 3), f(a, 4), &*m)
        }
        "calcItems" => J::Array(on::calc_items(a.first()?, f(a, 1), f(a, 2))),
        // ---- stair-plan-graphics
        "cleanStairSettings" => sg::clean_stair_settings(a.first().filter(|x| !x.is_null())),
        "sameStairSettings" => J::Bool(sg::same_stair_settings(a.first().filter(|x| !x.is_null()), a.get(1).filter(|x| !x.is_null()))),
        "stairDetailFor" => jstr(&sg::stair_detail_for(a.first().filter(|x| !x.is_null()))),
        "stairPlanGraphics" => sg::stair_plan_graphics(a.first().filter(|x| !x.is_null()), a.get(1).filter(|x| !x.is_null())),
        // ---- plan-regions
        "cleanRegions" => J::Array(pr::clean_regions(a.first())),
        "serializeRegions" => jstr(&pr::serialize_regions(a.first())),
        "parseRegions" => J::Array(pr::parse_regions(a.first().and_then(|x| x.as_str()))),
        "regionProblem" => {
            pr::region_problem(a.first().filter(|x| !x.is_null()).unwrap_or(&J::Object(Map::new())), f(a, 1)).map_or(J::Null, jstr)
        }
        "area" => jnum(pr::area(&p2s(a.first()))),
        "inOutline" => J::Bool(pr::in_outline(f(a, 0), f(a, 1), &p2s(a.get(2)))),
        "clipSegments" => jarr_f(&pr::clip_segments(&flat(a.first()), &p2s(a.get(1)), truthy(a.get(2)))),
        "booleanLoops" | "booleanPieces" => {
            let loops: Vec<Vec<[f64; 2]>> = match a.first() {
                Some(J::Array(l)) => l.iter().map(|p| p2s(Some(p))).collect(),
                _ => Vec::new(),
            };
            let poly = p2s(a.get(1));
            let op = st(a, 2);
            polys_j(&if name == "booleanLoops" { pr::boolean_loops(&loops, &poly, &op) } else { pr::boolean_pieces(&loops, &poly, &op, 0) })
        }
        "regionsOverlap" => J::Bool(pr::regions_overlap(&p2s(a.first()?.get("pts")), &p2s(a.get(1)?.get("pts")))),
        "mergeRegionScenes" => pr::merge_region_scenes(a.first()?, a.get(1).and_then(|x| x.as_array()).map(Vec::as_slice).unwrap_or(&[])),
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let bad = fp19f_common::check(include_str!("data/fp19f_b_oracle.json"), &run);
    assert!(bad.is_empty(), "{} failures, first 60:\n{}", bad.len(), bad.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}
