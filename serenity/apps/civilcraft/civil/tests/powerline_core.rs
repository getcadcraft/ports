//! powerline/units.js, sag.js, library.js and model.js (0.17.0) against the modules run under Node. Expected values are
//! the JavaScript's own:
//!   node pl_oracle.mjs > tests/data/powerline_core_oracle.json
//! (imports the 0.17.0 modules with the vendor packages their import chain names stubbed; hostile libraries, CSV with a
//! BOM, tabs, semicolons and decimal commas, formula-looking cells, a rule set and a project file full of bad entries,
//! sag cases with limits that are missing, unknown, fixed or of the support tension; keys made by `freshKey()` are
//! replaced by `<fresh>` on both sides).

mod oracle_util;
use cc_civil::i18n;
use cc_civil::powerline_library as lib;
use cc_civil::powerline_model as pm;
use cc_civil::powerline_sag as sag;
use oracle_util::{assert_same, fresh};
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/powerline_core_oracle.json")).expect("oracle")
}
fn items_json(v: &[Map<String, Value>]) -> Value {
    Value::Array(v.iter().map(|m| Value::Object(m.clone())).collect())
}
fn read_json(r: (Vec<Map<String, Value>>, Vec<Value>)) -> Value {
    json!({ "items": items_json(&r.0), "notes": r.1 })
}

#[test]
fn units() {
    let o = oracle();
    let u = json!({
        "G": sag::G,
        "ft": [sag::unit_m("ft"), sag::unit_m("m"), sag::unit_m("x")],
        "fu": [sag::force_unit("m"), sag::force_unit("ft")],
        "to": [sag::to_force(1000.0, "m"), sag::to_force(1000.0, "ft")],
        "from": [sag::from_force(100.0, "m"), sag::from_force(100.0, "ft")],
        "round": [sag::round(1.23456, 2), sag::round(1.23456, 4), sag::round(-2.5, 0), sag::round(1234.5678, -2)],
    });
    assert_same(&o["units"], &u, "units");
}

fn conductor() -> (sag::Conductor, Vec<sag::LoadCase>) {
    let c = sag::Conductor::from_json(&json!({"diameter_mm":16,"mass_kg_m":0.6,"area_mm2":150,"e_GPa":70,"alpha_e6":19,"rts_N":50000}));
    let cases = json!([
        {"id":"ed","temp":15,"wind_Pa":0,"ice_mm":0},{"id":"cold","temp":-20,"wind_Pa":0,"ice_mm":0},{"id":"wind","temp":15,"wind_Pa":480,"ice_mm":0},
        {"id":"ice","temp":-5,"wind_Pa":180,"ice_mm":10,"iceDensity":900},{"id":"ice2","temp":-5,"wind_Pa":180,"ice_mm":10,"iceDensity":-5,"windIce":false},{"id":"hot","temp":60,"wind_Pa":0,"ice_mm":0}]);
    (c, cases.as_array().map(|a| a.iter().map(sag::LoadCase::from_json).collect()).unwrap_or_default())
}
fn spans() -> Vec<sag::Span> {
    vec![sag::Span { l: 200.0, dz: 0.0 }, sag::Span { l: 250.0, dz: 10.0 }, sag::Span { l: 150.0, dz: -5.0 }]
}
fn load_json(l: &sag::Load) -> Value {
    json!({ "wv": l.wv, "wh": l.wh, "w": l.w, "iceN": l.ice_n, "dWind": l.d_wind })
}

#[test]
fn sag_pieces() {
    let o = oracle();
    let (c, cases) = conductor();
    let loads = [
        sag::conductor_load(&c, Some(&cases[0])),
        sag::conductor_load(&c, Some(&cases[3])),
        sag::conductor_load(&c, Some(&cases[4])),
        sag::conductor_load(&c, None),
        sag::conductor_load(&sag::Conductor::default(), Some(&sag::LoadCase { ice_mm: -3.0, wind_pa: -9.0, ..Default::default() })),
    ];
    assert_same(&o["load"], &Value::Array(loads.iter().map(load_json).collect()), "load");
    let r = [
        sag::ruling_span(&spans()),
        sag::ruling_span(&[]),
        sag::ruling_span(&[sag::Span { l: -100.0, dz: 0.0 }, sag::Span { l: 50.0, dz: 0.0 }]),
    ];
    assert_same(&o["ruling"], &json!(r), "ruling");
    let st0 = sag::State { h: 12000.0, w: sag::conductor_load(&c, Some(&cases[0])).w, temp: 15.0 };
    let wind_w = sag::conductor_load(&c, Some(&cases[2])).w;
    let cos: Vec<f64> = [(100.0, 60.0), (250.0, -20.0), (250.0, 100.0), (0.0, 15.0), (250.0, 15.0)]
        .iter()
        .map(|(l, t)| sag::change_of_state(&c, *l, &st0, wind_w, *t))
        .collect();
    assert_same(&o["cos"], &Value::Array(cos.iter().map(|x| cc_civil::js::jnum(*x)).collect()), "cos");
    let bad = [
        sag::change_of_state(&sag::Conductor::default(), 100.0, &st0, 1.0, 1.0),
        sag::change_of_state(&c, 100.0, &sag::State { h: 0.0, ..st0 }, 1.0, 1.0),
    ];
    assert_same(&o["cosBad"], &Value::Array(bad.iter().map(|x| cc_civil::js::jnum(*x)).collect()), "cosBad");
    let sp = [(200.0, 0.0), (250.0, 10.0), (100.0, -60.0), (-80.0, 3.0), (120.0, f64::NAN)];
    let cat: Vec<Value> = sp
        .iter()
        .map(|(l, dz)| {
            let k = sag::catenary(&sag::Span { l: *l, dz: *dz }, 11000.0, 6.9);
            let mut j = k.to_json();
            let y: Vec<f64> = [0.0, 0.25, 0.5, 1.0].iter().map(|f| k.y_at(f * k.l)).collect();
            j["y"] = json!(y);
            j
        })
        .collect();
    assert_same(&o["cat"], &Value::Array(cat), "cat");
}

#[test]
fn sag_sections() {
    let o = oracle();
    let (c, cases) = conductor();
    let lim = |v: Value| -> Vec<sag::Limit> { v.as_array().map(|a| a.iter().map(sag::Limit::from_json).collect()).unwrap_or_default() };
    let l_a = lim(json!([{"caseId":"ed","kind":"H","pct":18},{"caseId":"ice","kind":"T","pct":50},{"caseId":"cold","kind":"T","pct":50}]));
    let sec = |c: &sag::Conductor, sp: &[sag::Span], l: &[sag::Limit]| sag::solve_section(c, sp, &cases, l).to_json();
    let weak = sag::Conductor { e_gpa: 0.0, ..c.clone() };
    let got = json!({
        "a": sec(&c, &spans(), &l_a),
        "b": sec(&c, &spans(), &lim(json!([{"caseId":"ed","kind":"H","pct":18}]))),
        "c": sec(&c, &spans(), &lim(json!([{"caseId":"ed","kind":"H","fixed":9000},{"caseId":"ice","kind":"T","pct":50}]))),
        "d": sec(&c, &spans(), &lim(json!([{"caseId":"nope","kind":"H","pct":18},{"caseId":"ed","kind":"H"}]))),
        "e": sec(&c, &[], &l_a),
        "f": sec(&weak, &spans(), &l_a),
        "g": sec(&c, &spans(), &lim(json!([{"caseId":"wind","kind":"T","N":20000},{"caseId":"ed","N":8000}]))),
        "h": sec(&c, &[sag::Span { l: 60.0, dz: 0.0 }], &lim(json!([{"caseId":"cold","kind":"H","pct":25}]))),
        "i": sec(&c, &spans(), &[]),
        "j": sec(&c, &[sag::Span { l: 300.0, dz: 40.0 }, sag::Span { l: 100.0, dz: -20.0 }], &lim(json!([{"caseId":"ice","kind":"T","pct":40},{"caseId":"ed","kind":"H","pct":10}]))),
    });
    assert_same(&o["sec"], &got, "sec");
    let a = sag::solve_section(&c, &spans(), &cases, &l_a);
    let r = a.reference.clone().expect("ref");
    let reference = sag::State { h: r.1, w: r.2, temp: r.3 };
    let rows: Vec<Value> =
        sag::stringing_table(&c, &spans(), &reference, &[-10.0, 0.0, 15.0, 30.0, 60.0]).iter().map(sag::StringRow::to_json).collect();
    assert_same(&o["str"], &Value::Array(rows), "str");
    let ub = |sp: &[sag::Span], bare: Option<&sag::LoadCase>| -> Value {
        Value::Array(
            sag::unbalanced_ice(&c, sp, &reference, &cases[3], bare).iter().map(|(i, d)| json!({ "support": i, "dT": d })).collect(),
        )
    };
    let got = json!([ub(&spans(), Some(&cases[0])), ub(&spans(), None), ub(&[sag::Span { l: 100.0, dz: 0.0 }], None)]);
    assert_same(&o["ub"], &got, "ub");
}

fn field_json(f: &lib::Field) -> Value {
    let mut m = Map::new();
    m.insert("k".into(), f.k.into());
    m.insert("type".into(), f.kind.into());
    m.insert("req".into(), f.req.into());
    if let Some(u) = f.unit {
        m.insert("unit".into(), u.into());
    }
    if let Some(x) = f.min {
        m.insert("min".into(), json!(x));
    }
    if let Some(x) = f.max {
        m.insert("max".into(), json!(x));
    }
    if f.kind == "enum" {
        m.insert("opts".into(), json!(f.opts));
    }
    Value::Object(m)
}

#[test]
fn library_items_and_files() {
    let o = oracle();
    let mut f = Map::new();
    for k in lib::KINDS {
        f.insert(k.into(), Value::Array(lib::fields(k).iter().map(field_json).collect()));
    }
    assert_same(&o["fields"], &Value::Object(f), "fields");
    let raws = vec![
        json!({"key":"c1","kind":"conductor","name":" Own\u{1} ACSR ","category":" Overhead// LV /Bare ","area_mm2":"150","diameter_mm":16,"mass_kg_m":0.6,"rts_N":5e4,"e_GPa":70,"alpha_e6":19,"material":"ACSR","foo":1}),
        json!({"kind":"conductor","name":"nokey","area_mm2":1e9,"diameter_mm":" 1 2 ","mass_kg_m":0.6,"material":"Copper"}),
        json!({"kind":"nope","name":"x"}),
        Value::Null,
        json!(5),
        json!({"kind":"trench","name":""}),
        json!({"kind":"cable","name":"c\u{7}","cores":"3","voltage_kV":"0x10","source":"starter","note":"n".repeat(1200)}),
        json!({"key":"bad key!","kind":"support","name":"S","height_m":"10,5","nominal_N":1e4,"roles":"a,b"}),
        json!({"key":"e1","kind":"equipment","name":"E","type":"CROSSARM","angle_deg":5}),
    ];
    let mut notes = Vec::new();
    let items: Vec<Value> = raws.iter().map(|r| lib::clean_item(r, &mut notes, None).map_or(Value::Null, Value::Object)).collect();
    assert_same(&fresh(&o["items"]), &fresh(&Value::Array(items)), "items");
    assert_same(&o["itemNotes"], &Value::Array(notes), "itemNotes");
    let file = json!({"format":"cadcraft-lines","version":1,"items":[{"key":"a","kind":"trench","name":"T","depth_m":1,"width_m":0.5,"cover_m":0.8},{"key":"a","kind":"trench","name":"T2","depth_m":1,"width_m":0.5,"cover_m":0.8},{"kind":"trench","name":"T3"}]});
    let read = [
        read_json(lib::read_library(&file)),
        read_json(lib::read_library(&json!({"format":"cadcraft-lines","version":2,"items":"x"}))),
        read_json(lib::read_library(&json!({"format":"zzz"}))),
        read_json(lib::read_library(&Value::Null)),
        read_json(lib::read_library(&json!([{"key":"q","kind":"trench","name":"Q"}]))),
    ];
    assert_same(&fresh(&o["read"]), &fresh(&Value::Array(read.to_vec())), "read");
    let (its, _) = lib::read_library(&file);
    let tj = [lib::library_to_json(&its, None, None), lib::library_to_json(&[], Some(&json!(" My ")), Some(&json!("d\u{2}")))];
    assert_same(&fresh(&o["toJson"]), &fresh(&Value::Array(tj.to_vec())), "toJson");
    let new = [
        lib::new_item("trench", &Value::Null).map_or(Value::Null, Value::Object),
        lib::new_item("trench", &json!({"name":"Mine","depth_m":2,"key":"zzz"})).map_or(Value::Null, Value::Object),
        lib::new_item("bogus", &Value::Null).map_or(Value::Null, Value::Object),
    ];
    assert_same(&fresh(&o["newItem"]), &fresh(&Value::Array(new.to_vec())), "newItem");
    let m = |v: Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_object().cloned()).collect::<Vec<_>>()).unwrap_or_default();
    let got = json!([
        items_json(&lib::merge_libraries(
            &m(json!([{"key":"a","n":1},{"key":"b","n":2}])),
            &m(json!([{"key":"b","n":3},{"key":"c","n":4}]))
        )),
        items_json(&lib::merge_libraries(&[], &m(json!([{"key":"z"}]))))
    ]);
    assert_same(&o["merge"], &got, "merge");
    let mf = |v: Value| json!(lib::missing_fields(v.as_object().unwrap_or(&Map::new())));
    let got = json!([
        mf(json!({"kind":"trench","name":"x"})),
        mf(json!({"kind":"trench","name":"x","depth_m":1,"width_m":1,"cover_m":0})),
        mf(Value::Null),
        mf(json!({"kind":"zz"})),
        mf(json!({"kind":"support","height_m":null,"nominal_N":""}))
    ]);
    assert_same(&o["missing"], &got, "missing");
    assert_eq!(o["itemKey"], json!("abc"));
}

#[test]
fn library_csv_tree_and_starter() {
    let o = oracle();
    let starter = lib::starter_library();
    assert_same(&o["starter"], &items_json(&starter), "starter");
    let m = |v: Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_object().cloned()).collect::<Vec<_>>()).unwrap_or_default();
    let odd = m(
        json!([{"kind":"trench","key":"k","name":"=SUM(A1)"},{"kind":"trench","key":"k2","name":"a,b \"q\"\nz"},{"kind":"trench","key":"k3","name":"-5"},{"kind":"trench","key":"k4","name":"@x"}]),
    );
    let got =
        json!([lib::library_to_csv(&starter, "conductor"), lib::library_to_csv(&starter, "trench"), lib::library_to_csv(&odd, "trench")]);
    assert_eq!(o["csvTo"], got);
    let csv1 = lib::library_to_csv(&starter, "conductor");
    let from = [
        read_json(lib::library_from_csv(&csv1, "conductor")),
        read_json(lib::library_from_csv(
            "Name;Area (mm2);Diameter;mass;RTS;E;alpha;Foo\r\n\"X;1\";\"12,5\";3,2;0,5;1000;60;20;z\r\n",
            "conductor",
        )),
        read_json(lib::library_from_csv("a,b\n1,2\n", "conductor")),
        read_json(lib::library_from_csv("name\n", "conductor")),
        read_json(lib::library_from_csv("x", "nope")),
        read_json(lib::library_from_csv("\u{feff}name\tdepth\twidth\tcover\n'=cmd\t1\t.5\t.8\nT2\t1\t.5\t.8\n", "trench")),
        read_json(lib::library_from_csv("Name,Height m,Nominal\n\"a \"\"q\"\"\",10,4000\n\n  \nb,11,5000", "support")),
    ];
    assert_same(&fresh(&o["csvFrom"]), &fresh(&Value::Array(from.to_vec())), "csvFrom");
    let tree = [
        lib::category_tree(&starter).to_json(),
        lib::category_tree(&m(json!([{"name":"b","category":"A/B"},{"name":"a"},{"name":"c","category":"A"},{"name":"d","category":"a/z"},{"name":"B2","category":"A/B"}]))).to_json(),
    ];
    assert_same(&o["tree"], &Value::Array(tree.to_vec()), "tree");
}

#[test]
fn model_rules_and_project() {
    let o = oracle();
    assert_same(&o["rulesCold"], &pm::example_rules("cold"), "cold");
    assert_same(&o["rulesMild"], &pm::example_rules("mild"), "mild");
    assert_same(&o["empty"], &pm::empty_powerlines(), "empty");
    let bad = json!({"cases":[{"id":"a","name":"A","kind":"wind","temp":500,"wind_Pa":-1},{"id":"a"},{"id":"b!"},{"id":"c","kind":"zz","iceDensity":5},null],
        "limits":[{"caseId":"a","kind":"T","fixed":5},{"caseId":"zz"},{"caseId":"c","pct":500},{"caseId":"a","kind":"x","pct":30}],
        "clearances":[{"id":"ground","min_m":5},{"id":"x y"},{"id":"road","name":"R"}],"hotCase":"a","iceCase":"nope","lsTrees":null,"lsWalls":"zzz","ugCross":"road",
        "temps":{"from":-100,"to":50,"step":0.1},"coverMin_m":3,"dropMax_pct":100,"example":true,"spacingK":9,"name":"N\u{1}"});
    let rules = [
        pm::clean_rules(&bad),
        pm::clean_rules(&Value::Null),
        pm::clean_rules(&json!({"cases":[]})),
        pm::clean_rules(&json!({"cases":[{"id":"q"}]})),
        pm::clean_rules(&json!({"cases":[{"id":"q"}],"clearances":[{"id":"a"}],"lsTrees":"a","ugCross":null})),
        pm::clean_rules(&json!({"cases":[{"id":"q"}],"clearances":[{"id":"building"},{"id":"underground"}]})),
    ];
    assert_same(&o["rules"], &Value::Array(rules.to_vec()), "rules");
    let pl = json!({"items":[{"key":"c1","kind":"conductor","name":"C","area_mm2":100},{"kind":"trench","name":"T"}],"rules":bad,
        "lines":[{"id":"e1","name":"L1","conductor":"c1","phases":20,"circuits":2,"voltage_kV":20,"equip":["k1","b k",3,"k2"],"clearance":"road","supports":[
            {"id":"e2","x":0,"y":0,"name":"A","support":"s1","equip":["q"],"role":"deadend","ground":10,"h":12,"existing":true},{"id":"e3","x":100,"y":0,"role":"zz"},{"id":"e4","x":200,"y":30},{"id":"e5","x":300,"y":30},{"id":"e6","x":300,"y":-100},{"id":"bad","x":1,"y":1},{"id":"e7","x":1e10,"y":1},{"id":"e8","x":400,"y":-100,"role":"angle"}]},
            {"id":"x1"},{"id":"e9","supports":"no"},null],
        "routes":[{"id":"e10","name":"R","pts":[{"x":0,"y":0},{"x":5,"y":5},{"x":"a"}],"cable":"k","trench":"t","count":100,"from":{"line":"e1","support":"e2"},"to":{"equipment":"e11"},"clearance":"ground"},{"id":"e12","pts":[{"x":0,"y":0}]},{"id":"e13","pts":[{"x":0,"y":0},{"x":1,"y":1}],"from":{"line":"x","support":"e2"},"clearance":"bad id"}],
        "equipment":[{"id":"e11","x":10,"y":10,"item":"tx","load_kW":50,"pf":2,"source":true,"voltage_kV":11,"name":"T"},{"id":"e14","x":1,"y":1},{"id":"z","x":1,"y":1}],
        "obstacles":[{"id":"e15","name":"O","pts":[{"x":0,"y":0}],"h":5,"clearance":"building"},{"id":"e16","pts":[]},{"id":"e17","pts":[{"x":1,"y":1}],"clearance":5,"h":-1}]});
    let cl = fresh(&pm::clean_powerlines(&pl));
    let got = json!([cl, pm::clean_powerlines(&Value::Null), pm::clean_powerlines(&json!("x"))]);
    assert_same(&fresh(&o["clean"]), &fresh(&got), "clean");
    let line = cl["lines"][0].clone();
    assert_same(&o["turn"], &json!(pm::turn_angles(&line)), "turn");
    let roles = pm::support_roles(&line, Some(&cl["rules"]));
    let got =
        json!([roles, pm::support_roles(&line, None), pm::support_roles(&line, Some(&json!({"angleDeadEnd_deg":20,"angleSusp_deg":1})))]);
    assert_same(&o["roles"], &got, "roles");
    let sec = |l: &Value, r: &[String]| Value::Array(pm::sections(l, r).iter().map(|(a, b)| json!({ "from": a, "to": b })).collect());
    let two = json!({"supports":[{"x":0,"y":0},{"x":1,"y":1}]});
    let got = json!([sec(&line, &roles), sec(&two, &["deadend".to_string(), "deadend".to_string()]), sec(&json!({"supports":[]}), &[])]);
    assert_same(&o["sections"], &got, "sections");
    assert_same(&o["chain"], &json!([pm::chainage(&line), pm::chainage(&json!({"supports":[]}))]), "chain");
    assert_same(&o["used"], &json!(pm::used_keys(&cl)), "used");
    let t2 = json!([
        pm::turn_angles(&json!({"supports":[]})),
        pm::turn_angles(&json!({"supports":[{"x":0,"y":0},{"x":1,"y":0},{"x":0,"y":0.0001}]}))
    ]);
    assert_same(&o["turn2"], &t2, "turn2");
    let _ = i18n::has("pl.ex.cold");
}
