//! sheet-form.js (the shape geometry and 0.17's additions) and sheet-forms-own.js of PartCraft 0.17.0 against the JS:
//! `tests/asm_sheet_form_oracle.mjs` ran them under node (with the real manifold-3d wasm for the solids, and a copy of
//! sheet-form.js with its private names exported) and saved every answer in `tests/data/sheet_form_oracle.json`; each
//! case is replayed here and compared, numbers at 1e-9 (relative).

mod fp19b;

use cc_manifold::Manifold;
use cc_part::jv;
use cc_part::sheet_form as sf;
use cc_part::sheet_forms_own as fo;
use cc_part::spline::P2;
use fp19b::{arr2, n, replay};
use serde_json::Value;

const DATA: &str = include_str!("data/sheet_form_oracle.json");

fn sum(m: &Manifold) -> Value {
    let (lo, hi) = m.bounding_box();
    jv::obj(vec![
        ("empty", m.is_empty().into()),
        ("volume", jv::num(m.volume())),
        ("area", jv::num(m.surface_area())),
        ("min", jv::nums(&lo)),
        ("max", jv::nums(&hi)),
        ("tris", jv::unum(m.num_tri())),
    ])
}
fn tool_sum(t: &sf::FormTools) -> Value {
    let mut o = jv::obj(vec![("add", sum(&t.add)), ("cut", sum(&t.cut))]);
    if let Some(s) = &t.slit {
        jv::set(&mut o, "slit", sum(s));
    }
    if let Some(s) = &t.cut2 {
        jv::set(&mut o, "cut2", sum(s));
    }
    o
}
fn loop_in(v: Option<&Value>) -> Vec<P2> {
    jv::arr(v).iter().map(|p| arr2(Some(p))).collect()
}
fn pts(l: &[P2]) -> Value {
    Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())
}
fn err(e: String) -> Value {
    jv::obj(vec![("error", e.into())])
}
fn get(i: &Value, k: &str) -> Value {
    i.get(k).cloned().unwrap_or(Value::Null)
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "bendPlaceDefaults" => sf::bend_place_defaults(),
        "formDefaults" => sf::form_defaults_017(jv::s(i, "s"), n(i, "th")),
        "formNumbersOk" | "formNumbersOkEdge" => sf::form_numbers_ok_017(i).into(),
        "simpleLoop" => sf::simple_loop(&loop_in(i.get("l"))).map_or(Value::Null, |l| pts(&l)),
        "ownLoopsOk" => sf::own_loops_ok(Some(&Value::Array(vec![i.get("l").cloned()?]))).into(),
        "ownLoopsOkEdge" => sf::own_loops_ok(i.get("l")).into(),
        "prePunch" => jv::num(sf::pre_punch(n(i, "r"), n(i, "h"), n(i, "th"))),
        "slitWidth" => jv::num(sf::slit_width(n(i, "th"))),
        "circleSegs" => jv::num(sf::circle_segs(jv::as_num(i.get("res")).unwrap_or(f64::NAN))),
        "koSides" => jv::num(sf::ko_sides(jv::as_num(i.get("res")).unwrap_or(f64::NAN))),
        "formSizeProblem" => sf::form_size_problem(i.get("f")?, n(i, "th")).map_or(Value::Null, Value::String),
        "formSizeProblemShape" => sf::form_size_problem(&jv::obj(vec![("shape", "nope".into())]), 1.0).map_or(Value::Null, Value::String),
        "formFootprint" | "formFootprintKo" => {
            sf::form_footprint(i.get("f")?, arr2(i.get("c")), jv::as_num(i.get("res")).unwrap_or(64.0), n(i, "th"))
        }
        "slitRuns" => Value::Array(sf::slit_runs(i.get("f")?, n(i, "n")).iter().map(|r| jv::nums(r)).collect()),
        "tabAngles" => jv::nums(&sf::tab_angles(i)),
        "circLoop" => pts(&sf::circ_loop(arr2(i.get("c")), n(i, "R"), n(i, "n"))),
        "chunk3" => Value::Array(vec![jv::nums(&[1.0, 2.0, 3.0]), jv::nums(&[4.0, 5.0, 6.0])]),
        "formTools" | "formToolsMore" => match sf::form_tools(i.get("f")?, n(i, "th"), n(i, "res"), 0.0) {
            Ok(t) => tool_sum(&t),
            Err(e) => err(e),
        },
        "formToolsLift" => match sf::form_tools(&sf::form_defaults_017("lance", 1.0), 1.0, 64.0, 2.5) {
            Ok(t) => tool_sum(&t),
            Err(e) => err(e),
        },
        "leanSolid" => match sf::lean_solid(&loop_in(i.get("l")), n(i, "z0"), n(i, "z1"), n(i, "foot"), n(i, "tanL"), n(i, "grow"), 64.0) {
            Ok(m) => sum(&m),
            Err(e) => err(e),
        },
        "checkForm" | "checkFormTaken" => {
            let others: Vec<String> = if fname == "checkFormTaken" { vec!["A".into(), "B b".into()] } else { vec![] };
            match fo::check_form(i, &others) {
                Ok(e) => jv::obj(vec![("entry", e)]),
                Err(e) => err(e),
            }
        }
        "centred" => pts(&fo::centred(&[[0.0, 0.0], [10.0, 0.0], [10.0, 4.123456789], [0.0, 4.0]])),
        "readListText" => match fo::read_list_text(jv::s(i, "t")) {
            Ok(f) => jv::obj(vec![("forms", Value::Array(f))]),
            Err(e) => err(e),
        },
        _ => return None,
    })
}

fn save_json(r: Result<Value, String>) -> Value {
    match r {
        Ok(e) => jv::obj(vec![("ok", true.into()), ("entry", e)]),
        Err(e) => err(e),
    }
}
fn list_of(v: Option<&Value>) -> Vec<Value> {
    jv::arr(v).to_vec()
}
fn names_of(l: &[Value]) -> Value {
    Value::Array(l.iter().map(|e| get(e, "name")).collect())
}
fn store_text(st: &fo::OwnForms) -> Value {
    st.store.clone().map_or(Value::Null, Value::String)
}
/// A fresh set of forms with `init` as the list (not stored), as the JS script's `fresh(init)`.
fn fresh(init: Option<&Value>, stored: Option<&str>, blocked: bool) -> fo::OwnForms {
    let mut st = fo::OwnForms::with_store(stored.map(str::to_string), blocked);
    st.set_list(list_of(init), false);
    st
}

fn run_state(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "formsSequence" => {
            let mut st = fresh(None, None, false);
            let mut log = Vec::new();
            for op in jv::arr(i.get("ops")) {
                let a = jv::arr(Some(op));
                if a.first().and_then(Value::as_str) == Some("save") {
                    log.push(save_json(st.save_form(a.get(1)?, jv::as_num(a.get(2)).unwrap_or(-1.0))));
                } else {
                    st.remove_form(jv::as_num(a.get(1)).unwrap_or(f64::NAN));
                    log.push(names_of(&st.get_list()));
                }
            }
            let first = st.get_list().first().map(|e| get(e, "name"));
            let incoming = list_of(i.get("incoming"));
            jv::obj(vec![
                ("log", Value::Array(log)),
                ("list", Value::Array(st.get_list())),
                ("store", store_text(&st)),
                ("text", st.list_text().into()),
                ("clashes", jv::strs(&st.clashes(&incoming))),
                ("all", Value::Array(st.all_forms())),
                ("one", first.and_then(|n| st.get_form(n.as_str().unwrap_or(""))).unwrap_or(Value::Null)),
                ("none", st.get_form("nope").unwrap_or(Value::Null)),
            ])
        }
        "mergeForms" => {
            let mut st = fresh(i.get("init"), None, false);
            let r = match st.merge_forms(&list_of(i.get("inc")), jv::is_true(i.get("replace"))) {
                Ok(v) => v,
                Err(e) => err(e),
            };
            jv::obj(vec![("r", r), ("list", Value::Array(st.get_list())), ("store", store_text(&st))])
        }
        "usedForms" => Value::Array(fresh(i.get("init"), None, false).used_forms(i.get("part")?)),
        "usedFormsNoFeatures" => Value::Array(fo::OwnForms::default().used_forms(&jv::obj(vec![]))),
        "adoptPartForms" => {
            let mut st = fresh(i.get("init"), None, false);
            let r = match st.adopt_part_forms(i.get("raw")) {
                Ok(()) => "ok".to_string(),
                Err(e) => e,
            };
            jv::obj(vec![("r", r.into()), ("all", Value::Array(st.all_forms())), ("list", Value::Array(st.get_list()))])
        }
        "formPicture" => Value::Array(jv::arr(i.get("pics")).iter().map(|e| pts(&fo::form_picture(e))).collect()),
        "punchSize" => Value::Array(jv::arr(i.get("pics")).iter().skip(1).map(fo::punch_size).collect()),
        "loadList" => {
            let mut st = fo::OwnForms::with_store(i.get("stored").and_then(Value::as_str).map(str::to_string), false);
            let list = st.load_list();
            jv::obj(vec![("list", Value::Array(list)), ("store", store_text(&st))])
        }
        "saveBlocked" | "saveStored" => {
            let mut st = fresh(None, None, fname == "saveBlocked");
            let r = save_json(st.save_form(&own("X"), -1.0));
            if fname == "saveBlocked" {
                jv::obj(vec![("r", r), ("list", Value::Array(st.get_list())), ("store", store_text(&st))])
            } else {
                jv::obj(vec![("r", r), ("store", store_text(&st))])
            }
        }
        _ => return None,
    })
}

fn own(name: &str) -> Value {
    jv::obj(vec![
        ("name", name.into()),
        ("loops", Value::Array(vec![pts(&[[-6.0, -3.0], [6.0, -3.0], [6.0, 0.0], [0.0, 0.0], [0.0, 3.0], [-6.0, 3.0]])])),
        ("depth", jv::num(1.5)),
        ("lean", jv::num(30.0)),
        ("open", false.into()),
        ("note", "n".into()),
    ])
}

#[test]
fn sheet_form_and_forms_own_match_the_js() {
    let (seen, bad) = replay(DATA, &|f, i| run(f, i).or_else(|| run_state(f, i)));
    assert!(seen > 300, "only {seen} cases ran");
    assert!(bad.is_empty(), "{} mismatches, first 15:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
