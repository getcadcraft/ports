// Oracle test for view_store (pens.js and view-filters.js writers) and views_model (views-model.js reads and writers) of BimCraft 0.17.0.
// Expected values come from the JavaScript (node tests/fp19f4_c_oracle.mjs tests/data <bimcraft-0.17.0 folder>); the ops ran through the real
// `op` of model-ops.js on the model text that file also writes, which this test opens. Math.random was replaced there by the fixed list in `rand`.
mod fp19f_common;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

use cc_bim::draw::wall_ops::{Ctx, PlainHost};
use cc_bim::draw::wall_write::Hooks;
use cc_bim::draw::writer::W;
use cc_bim::view_store as vs;
use cc_bim::views_model as vm;
use cc_bim::wapi::{Api, P};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f4_c_oracle.json");
const MODEL: &str = include_str!("data/fp19f4_c_model.ifc");
const PSETS: [&str; 11] = [
    "CadCraft_PlanView",
    "CadCraft_CeilingPlan",
    "CadCraft_ViewTemplates",
    "CadCraft_Sheets",
    "CadCraft_CalloutViews",
    "CadCraft_NoteSets",
    "CadCraft_CalcSets",
    "CadCraft_ViewportTypes",
    "CadCraft_ViewFilters",
    "CadCraft_ViewPens",
    "CadCraft_ViewNotes",
];

fn p_json(v: &P) -> J {
    match v {
        P::Bool(b) => J::Bool(*b),
        P::Num(n) => json!(n),
        P::Null | P::Undef => J::Null,
        other => J::String(other.string()),
    }
}
fn pset_json(w: &mut W, name: &str) -> J {
    let pj = w.ids("IFCPROJECT").first().copied().expect("project");
    match w.read_pset(pj, name).expect("pset") {
        None => J::Null,
        Some(m) => J::Object(m.into_iter().map(|(k, v)| (k, p_json(&v))).collect()),
    }
}
fn s0(v: &J) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn opt(v: &J) -> Option<&J> {
    if v.is_null() { None } else { Some(v) }
}
fn arr(v: &J) -> Vec<J> {
    v.as_array().cloned().unwrap_or_default()
}
fn strs(v: &J) -> Vec<String> {
    arr(v).iter().map(s0).collect()
}
fn pairs(v: Vec<(cc_io_ifc::model::Id, J)>) -> J {
    J::Array(v.into_iter().map(|(i, x)| json!([i, x])).collect())
}
fn named(v: Vec<(String, J)>) -> J {
    J::Array(v.into_iter().map(|(k, x)| json!([k, x])).collect())
}

fn reads(w: &mut W, doc: &J) -> J {
    let _ = doc;
    let north = |placed: bool, w: &mut W| {
        let (n, set) = vm::read_true_north(w, placed).expect("north");
        json!({ "north": n, "set": set })
    };
    let pj = w.ids("IFCPROJECT").first().copied().expect("project");
    let _ = pj;
    let pens = {
        let ps = vs::project_pset(w, cc_bim::pens::VIEWPENS_PSET).expect("pens");
        named(cc_bim::pens_file::read_view_pens(ps.as_ref()).into_iter().map(|(k, l)| (k, J::Array(l))).collect())
    };
    let hands = {
        let ps = vs::project_pset(w, cc_bim::pens::VIEWPENS_PSET).expect("pens");
        named(cc_bim::pens_file::read_view_hands(ps.as_ref()))
    };
    let filters = {
        let ps = vs::project_pset(w, cc_bim::view_filters::FILTERS_PSET).expect("filters");
        named(cc_bim::view_filters::read_view_filters(ps.as_ref()).into_iter().map(|(k, l)| (k, J::Array(l))).collect())
    };
    json!({
        "plan": pairs(vm::read_plan_views(w, "plan").expect("plan")),
        "rcp": pairs(vm::read_plan_views(w, "rcp").expect("rcp")),
        "templates": vm::read_templates(w).expect("templates"),
        "north": north(false, w), "northPlaced": north(true, w),
        "notes": vm::read_note_sets(w).expect("notes"),
        "calcs": vm::read_calc_sets(w).expect("calcs"),
        "types": vm::read_viewport_types(w).expect("types"),
        "sheets": vm::read_sheets(w).expect("sheets"),
        "order": vm::read_sheet_order(w).expect("order"),
        "positions": vm::read_sheet_positions(w).expect("positions"),
        "callouts": vm::read_callouts(w).expect("callouts"),
        "nextId": vm::next_view_id(w).expect("next"),
        "pens": pens, "hands": hands, "filters": filters,
    })
}

#[test]
fn fp19f4_views_model_matches_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let bad: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let chk = |got: J, want: &J, path: String| {
        if let Err(e) = fp19f_common::same(&got, want, &path) {
            bad.borrow_mut().push(e);
        }
    };
    let mut api = Api::open(Arc::from(MODEL.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    // north is {north: [x,y], set}; the JS gives the same keys
    let got = reads(&mut w, &doc);
    for k in doc["initial"].as_object().expect("initial").keys() {
        chk(got[k.as_str()].clone(), &doc["initial"][k.as_str()], format!("initial.{k}"));
    }
    let rand: Vec<f64> = arr(&doc["rand"]).iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
    let ri = Cell::new(0usize);
    let mut random = || {
        let v = rand[ri.get() % rand.len()];
        ri.set(ri.get() + 1);
        v
    };
    let mut host = PlainHost;
    let mut ctx = Ctx { wall: Hooks::default(), host: &mut host, starter_lod: None };
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let a = &s["args"];
        let name = s["fn"].as_str().unwrap_or("");
        let got: Result<J, String> = w
            .run(|w| match name {
                "setPlanView" => vm::set_plan_view(w, &mut ctx, &s0(&a[0]), &a[1], &s0(&a[2])),
                "copyPlanRegions" => vm::copy_plan_regions(w, &mut ctx, &a[0], &strs(&a[1])),
                "setTrueNorth" => vm::set_true_north(w, &mut ctx, &a[0]),
                "saveTemplate" => vm::save_template(w, &mut ctx, &a[0], a[1].as_str()),
                "deleteTemplate" => vm::delete_template(w, &mut ctx, &s0(&a[0])),
                "setViewPens" => vs::set_view_pens(w, &mut ctx, &s0(&a[0]), &arr(&a[1])),
                "setViewHand" => vs::set_view_hand(w, &mut ctx, &s0(&a[0]), opt(&a[1])),
                "setViewFilters" => vs::set_view_filters(w, &mut ctx, &s0(&a[0]), opt(&a[1])),
                "setHandIn" => vs::set_hand_in(w, &s0(&a[0]), opt(&a[1])).map(|()| J::Null),
                "setPensIn" => vs::set_pens_in(w, &s0(&a[0]), &arr(&a[1])).map(|()| J::Null),
                "copyViewPensIn" => vs::copy_view_pens_in(w, &s0(&a[0]), &s0(&a[1]), opt(&a[2])).map(|n| json!(n)),
                "copyFiltersIn" => vs::copy_filters_in(w, &s0(&a[0]), &s0(&a[1])).map(|n| json!(n)),
                "setFollow3dIn" => vs::set_follow3d_in(w, &s0(&a[0])).map(|()| J::Null),
                "saveTemplateFiltersIn" => vs::save_template_filters_in(w, &s0(&a[0]), opt(&a[1])).map(|()| J::Null),
                "saveNoteSet" => vm::save_note_set(w, &mut ctx, &a[0], &mut random),
                "deleteNoteSet" => vm::delete_note_set(w, &mut ctx, &s0(&a[0])),
                "saveCalcSet" => vm::save_calc_set(w, &mut ctx, &a[0]),
                "deleteCalcSet" => vm::delete_calc_set(w, &mut ctx, &s0(&a[0])),
                "saveViewportType" => vm::save_viewport_type(w, &mut ctx, &a[0], a[1].as_str()),
                "deleteViewportType" => vm::delete_viewport_type(w, &mut ctx, &s0(&a[0])),
                "saveSheet" => vm::save_sheet(w, &mut ctx, &a[0]),
                "saveSheetOrder" => vm::save_sheet_order(w, &mut ctx, &a[0]),
                "saveSheetPositions" => vm::save_sheet_positions(w, &mut ctx, &a[0]),
                "moveSheetViews" => vm::move_sheet_views(w, &mut ctx, &a[0], &a[1]),
                "deleteSheet" => vm::delete_sheet(w, &mut ctx, &s0(&a[0])),
                "saveCallout" => vm::save_callout(w, &mut ctx, &a[0]),
                "deleteCallout" => vm::delete_callout(w, &mut ctx, &s0(&a[0])),
                "removeCalloutsOf" => vm::remove_callouts_of(w, &strs(&a[0])).map(|v| json!(v)),
                other => panic!("unknown step {other}"),
            })
            .map(|(v, _)| v)
            .map_err(|e| e.0);
        let direct = matches!(
            name,
            "setHandIn" | "setPensIn" | "copyViewPensIn" | "copyFiltersIn" | "setFollow3dIn" | "saveTemplateFiltersIn" | "removeCalloutsOf"
        );
        match (&got, s.get("throws").and_then(J::as_str)) {
            (Err(k), Some(want)) => {
                if k != want {
                    bad.borrow_mut().push(format!("step#{i} {name}: refused with {k}, JS {want}"));
                }
            }
            (Ok(v), None) => {
                if !direct {
                    let mut got = v.clone();
                    let mut want = s["out"].clone();
                    for x in [&mut got, &mut want] {
                        if let Some(m) = x.as_object_mut() {
                            m.remove("journal");
                        }
                    }
                    if let Err(e) = fp19f_common::same(&got, &want, &format!("step#{i}.out")) {
                        bad.borrow_mut().push(e);
                    }
                }
            }
            (g, t) => bad.borrow_mut().push(format!("step#{i} {name}: Rust {g:?}, JS throws {t:?}")),
        }
        for (k, ps) in PSETS.iter().enumerate() {
            chk(pset_json(&mut w, ps), &s["state"]["rows"][k], format!("step#{i} {name} rows {ps}"));
        }
    }
    let got = reads(&mut w, &doc);
    for k in doc["final"].as_object().expect("final").keys() {
        chk(got[k.as_str()].clone(), &doc["final"][k.as_str()], format!("final.{k}"));
    }
    let bad = bad.into_inner();
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}
