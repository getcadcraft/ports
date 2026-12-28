//! landscape/irrigation.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node irr_oracle.mjs > tests/data/landscape_irrigation_oracle.json
//! (the script imports `landscape/irrigation.js` from the 0.17.0 sources with the vendor packages `delaunator` and
//! `robust-predicates`, which only its import chain names, stubbed; it runs hostile head lists, a project with loops,
//! missing mains, islands, overpressure and mixed zones, the analysis in feet and metres, and the coverage grid).

mod oracle_util;
use cc_civil::landscape_irrigation as ir;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/landscape_irrigation_oracle.json")).expect("oracle")
}
fn heads_json(v: &[ir::HeadType]) -> Value {
    Value::Array(v.iter().map(ir::HeadType::to_json).collect())
}
fn notes_json(v: &[String]) -> Value {
    json!(v)
}

#[test]
fn tables_and_hydraulics() {
    let o = oracle();
    let sizes: Vec<Value> =
        ir::pipe_sizes().iter().map(|s| json!({ "key": s.key, "label": s.label, "id": s.id, "system": s.system })).collect();
    assert_same(&o["sizes"], &Value::Array(sizes), "sizes");
    assert_same(&o["generic"], &heads_json(&ir::generic_heads()), "generic");
    let hw = [
        (50.0, 0.03, 100.0, 150.0),
        (0.0, 0.03, 10.0, 150.0),
        (12.5, 0.0196, 33.3, 120.0),
        (-3.0, 0.02, 5.0, 150.0),
        (20.0, 0.0, 5.0, 150.0),
    ];
    let got: Vec<Value> = hw
        .iter()
        .map(|a| {
            let (hf, kpa, v) = ir::hazen_williams(a.0, a.1, a.2, a.3);
            json!({ "hf": hf, "kPa": kpa, "v": v })
        })
        .collect();
    assert_same(&o["hw"], &Value::Array(got), "hw");
    assert_same(&o["psi"], &json!([ir::psi_per_100ft(10.0, 1.0, 150.0), ir::psi_per_100ft(3.5, 0.75, 140.0)]), "psi");
    let of = [
        ir::outlet_factor(0.0, 1.852, true),
        ir::outlet_factor(1.0, 1.852, true),
        ir::outlet_factor(2.0, 1.852, true),
        ir::outlet_factor(7.0, 1.852, true),
        ir::outlet_factor(12.5, 1.852, true),
        ir::outlet_factor(5.0, 1.852, false),
        ir::outlet_factor(3.0, 2.0, true),
    ];
    assert_same(&o["outlet"], &json!(of), "outlet");
    let pr = [
        ir::precip_rate(10.0, 50.0),
        ir::precip_rate(10.0, 0.0),
        ir::precip_rate(10.0, -1.0),
        ir::pr_inches(5.0, 300.0),
        ir::pr_inches(5.0, 0.0),
    ];
    assert_same(&o["pr"], &json!(pr), "pr");
}

#[test]
fn read_heads_and_typicals() {
    let o = oracle();
    // the same hostile list as the script
    let long = "n".repeat(300);
    let list = json!([
        {"key":"a-1","kind":"rotor","name":"Own\u{1} rotor","radius":7,"pr":12,"pressure":{"min":200,"nominal":300,"max":400},"arcs":[90,360,0,400,"x",180],"adjustable":true},
        {"key":"bad key","radius":3,"flow":1}, null, 5, [], {},
        {"key":"mk","radius":3,"flow":2,"source":{"kind":"maker","maker":"M"}},
        {"key":"mk2","radius":3,"flow":2,"source":{"kind":"maker","maker":"M","grant":"2025-01-02","licence":"L","url":"u","attribution":"a"}},
        {"key":"op1","radius":3,"flow":2,"source":{"kind":"open","basis":"b"}},
        {"key":"op2","kind":"zzz","radius":3,"flow":2,"nozzleMm":3.5,"source":{"kind":"open","basis":"book","licence":"CC0","holder":"h","refs":["r1","r2",3,4,5,6,7]}},
        {"key":"pp","radius":3,"flow":2,"pressure":{"min":300,"nominal":200,"max":400}},
        {"key":"nr","radius":0,"flow":2},{"key":"nf","radius":5},{"key":"big","radius":100,"flow":1},
        {"key":"dflt","radius":2,"pr":5,"pressure":{"min":-1,"nominal":0},"source":"x"},
        {"key":"o2","radius":2,"flow":1,"name":"","source":{"kind":"own","note":long}},
        {"key":"arcs","radius":2,"flow":1,"arcs":"no"}
    ]);
    let (h, n) = ir::read_heads(Some(&list));
    assert_same(&o["read"], &json!({ "heads": heads_json(&h), "notes": notes_json(&n) }), "read");
    let (h, n) = ir::read_heads(Some(&json!("x")));
    assert_same(&o["readNo"], &json!({ "heads": heads_json(&h), "notes": notes_json(&n) }), "readNo");

    let typ = json!({"format":"cadcraft-irrigation-heads","heads":[
        {"key":"t-1","radius":6,"pr":15,"source":{"kind":"open","basis":"catalog data","licence":"CC0"}},
        {"key":"t-1","radius":7,"pr":16,"source":{"kind":"open","basis":"catalog data","licence":"CC0"}},
        {"key":"t-2","radius":3,"flow":2,"source":{"kind":"open","basis":"x","licence":"y"}},
        {"key":"t-3","radius":3,"flow":2}]});
    let (h, n) = ir::load_typical_heads(&json!({"format":"x"}));
    assert_same(&o["typBad"], &json!({ "heads": heads_json(&h), "notes": notes_json(&n) }), "typBad");
    let (h, n) = ir::load_typical_heads(&Value::Null);
    assert_same(&o["typBad2"], &json!({ "heads": heads_json(&h), "notes": notes_json(&n) }), "typBad2");
    let (h, n) = ir::load_typical_heads(&typ);
    assert_same(&o["typ"], &json!({ "heads": heads_json(&h), "notes": notes_json(&n) }), "typ");
    assert_same(&o["typList"], &heads_json(&ir::typical_heads()), "typList");
    let mut irr0 = ir::clean_irrigation(&json!({"heads":[],"catalog":[]}));
    let got: Vec<bool> = ["t-1", "t-1", "spray-3", "nope"].iter().map(|k| ir::adopt_typical(&mut irr0, k)).collect();
    assert_same(&o["adopt"], &json!(got), "adopt");
    assert_same(&o["adoptCat"], &heads_json(&irr0.catalog), "adoptCat");
}

#[test]
fn head_flows_and_spacing() {
    let o = oracle();
    let cat = ir::catalog_of(&[]);
    let mut rows = Vec::new();
    for t in &cat {
        for arc in [0.0, 45.0, 90.0, 180.0, 360.0] {
            for r in [None, Some(2.5)] {
                let h = ir::Head { id: String::new(), x: 0.0, y: 0.0, type_: t.key.clone(), arc, rot: 0.0, radius: r };
                rows.push(json!([t.key, arc, r, ir::head_flow(&h, Some(t)), ir::head_radius(r, Some(t)), ir::head_cell(&h, Some(t))]));
            }
        }
    }
    assert_same(&o["flows"], &Value::Array(rows), "flows");
    let mut sp = Vec::new();
    for t in &cat {
        sp.push(ir::spacing_pr(t, 4.0, "square"));
        sp.push(ir::spacing_pr(t, 4.0, "triangle"));
        sp.push(ir::spacing_pr(t, 0.0, "square"));
    }
    assert_same(&o["spacing"], &json!(sp), "spacing");
    let h = ir::Head { id: String::new(), x: 0.0, y: 0.0, type_: String::new(), arc: 90.0, rot: 0.0, radius: None };
    assert_same(&o["flowNo"], &json!(ir::head_flow(&h, None)), "flowNo");
}

fn project() -> Value {
    let long_hostile = json!({"key":"a-1","kind":"rotor","name":"Own\u{1} rotor","radius":7,"pr":12,"pressure":{"min":200,"nominal":300,"max":400},"arcs":[90,360,0,400,"x",180],"adjustable":true});
    let t1 = json!({"key":"t-1","radius":6,"pr":15,"source":{"kind":"open","basis":"catalog data","licence":"CC0"}});
    let h = |id: &str, x: f64, y: f64, ty: &str| json!({"id":id,"x":x,"y":y,"type":ty});
    let mut heads = vec![
        json!({"id":"i1","x":20,"y":0,"type":"spray-4.5","arc":360}),
        json!({"id":"i2","x":30,"y":0,"type":"spray-4.5","arc":180,"rot":370}),
        json!({"id":"i3","x":40,"y":0,"type":"spray-3","arc":90,"rot":-45}),
        json!({"id":"i4","x":50,"y":10,"type":"rotor-9","arc":270,"radius":8}),
        json!({"id":"i5","x":50,"y":20,"type":"a-1","arc":360}),
        json!({"id":"i6","x":100,"y":100,"type":"microspray","arc":90}),
        h("i7", 70.0, 0.0, "bubbler"),
        h("i8", 70.0, 0.0, "emitter-4"),
        h("bad", 1.0, 1.0, "spray-3"),
        h("i9", 1.0, 1.0, "unknown"),
        h("i10", 1e10, 1.0, "spray-3"),
        h("i11", 300.0, 300.0, "rotor-9"),
    ];
    heads.push(json!({"id":"i12","x":20,"y":0,"type":"t-1","arc":0}));
    let pipe = |id: &str, k: &str, a: (f64, f64), b: (f64, f64), s: &str| json!({"id":id,"kind":k,"a":{"x":a.0,"y":a.1},"b":{"x":b.0,"y":b.1},"size":s});
    json!({
        "supply": {"x":0,"y":0,"pressure":450,"flow":200,"loss":30},
        "catalog": [long_hostile, t1],
        "heads": heads,
        "pipes": [
            pipe("i1","main",(0.0,0.0),(10.0,0.0),"ips-1-1/2"),
            pipe("i2","main",(10.0,0.0),(10.0,40.0),"ips-1-1/2"),
            pipe("i3","lateral",(10.0,0.0),(20.0,0.0),"ips-1"),
            pipe("i4","lateral",(20.0,0.0),(30.0,0.0),"ips-3/4"),
            pipe("i5","lateral",(30.0,0.0),(40.0,0.0),"ips-3/4"),
            pipe("i6","lateral",(10.0,40.0),(50.0,10.0),"ips-1"),
            pipe("i7","lateral",(50.0,10.0),(50.0,20.0),"ips-1/2"),
            pipe("i8","lateral",(50.0,20.0),(50.01,10.01),"ips-1/2"),
            pipe("i9","lateral",(40.0,0.0),(70.0,0.0),"pe-25"),
            pipe("i10","main",(10.0,40.0),(100.0,100.0),"pe-16"),
            pipe("i11","lateral",(100.0,100.0),(130.0,100.0),"pe-16"),
            pipe("i12","lateral",(0.0,0.0),(1.0,1.0),"nope"),
            pipe("i13","lateral",(500.0,500.0),(510.0,500.0),"pe-20"),
        ],
        "valves": [{"id":"i1","x":10,"y":0,"name":"Front"},{"id":"i2","x":10,"y":40,"name":""},{"id":"i3","x":100,"y":100,"name":"Far\u{7}"},{"id":"i4","x":-50,"y":-50,"name":"Lost"},{"id":"i5","x":500,"y":500,"name":"Island"}],
        "drips": [
            {"id":"i1","pts":[{"x":70,"y":0},{"x":70,"y":30},{"x":90,"y":30}],"q":3,"spacing":0.5,"size":"pe-16"},
            {"id":"i2","pts":[{"x":1,"y":1}],"size":"pe-16"},
            {"id":"i3","pts":[{"x":130,"y":100},{"x":130,"y":120}],"q":500,"spacing":9,"size":"pe-16"}
        ],
        "settings": {"C":140,"vMax":0.9,"valveLoss":25,"weekly":30,"joinTol":0.1}
    })
}

#[test]
fn clean_and_analyse() {
    let o = oracle();
    let irr = ir::clean_irrigation(&project());
    assert_same(&o["clean"], &irr.to_json(), "clean");
    let no = [
        ir::clean_irrigation(&Value::Null),
        ir::clean_irrigation(&json!("x")),
        ir::clean_irrigation(&json!({"supply":{"x":1,"y":1,"pressure":6000},"settings":{"C":10,"vMax":9,"joinTol":7}})),
    ];
    assert_same(&o["cleanNo"], &Value::Array(no.iter().map(ir::Irrigation::to_json).collect()), "cleanNo");
    let z_at = |x: f64, y: f64| if x > 200.0 { None } else { Some(100.0 + 0.05 * x - 0.02 * y) };
    let ft = ir::analyse(&irr, "ft", Some(&z_at));
    let m = ir::analyse(&irr, "m", None);
    let bom = ir::bill_of_materials(&irr, "ft");
    assert_same(&o["an"], &json!({ "ft": ft.to_json(), "m": m.to_json(), "bom": bom.to_json() }), "an");
    let irr2 = ir::clean_irrigation(&json!({"supply":{"x":0,"y":0,"pressure":100,"flow":5},
        "heads":[{"id":"i1","x":10,"y":0,"type":"rotor-14"},{"id":"i2","x":10,"y":0,"type":"spray-3"}],
        "pipes":[{"id":"i1","kind":"main","a":{"x":0,"y":0},"b":{"x":10,"y":0},"size":"ips-1/2"}],"valves":[{"id":"i1","x":10,"y":0}]}));
    assert_same(&o["an2"], &ir::analyse(&irr2, "ft", None).to_json(), "an2");
    let irr3 = ir::clean_irrigation(&json!({"supply":{"x":5,"y":5,"pressure":100},"heads":[],"pipes":[],"valves":[]}));
    assert_same(&o["an3"], &ir::analyse(&irr3, "m", None).to_json(), "an3");
    let irr4 = ir::clean_irrigation(&json!({"heads":[{"id":"i1","x":1,"y":1,"type":"spray-3"}],"valves":[{"id":"i1","x":3,"y":3}]}));
    assert_same(&o["an4"], &ir::analyse(&irr4, "m", None).to_json(), "an4");
}

#[test]
fn coverage_grid() {
    let o = oracle();
    let irr = ir::clean_irrigation(&project());
    let sq = [(0.0, 0.0), (60.0, 0.0), (60.0, 30.0), (0.0, 30.0)];
    let c = &o["cov"];
    assert_same(&c["none"], &ir::coverage(&ir::clean_irrigation(&json!({})), "ft", None, None, 200000.0).to_json(), "none");
    assert_same(&c["def"], &ir::coverage(&irr, "ft", None, None, 200000.0).to_json(), "def");
    assert_same(&c["area"], &ir::coverage(&irr, "ft", Some(&sq), Some(2.0), 200000.0).to_json(), "area");
    assert_same(&c["areaM"], &ir::coverage(&irr, "m", Some(&sq), Some(1.5), 200000.0).to_json(), "areaM");
    assert_same(&c["small"], &ir::coverage(&irr, "ft", Some(&sq), Some(0.01), 5000.0).to_json(), "small");
    let one = ir::clean_irrigation(&json!({"heads":[{"id":"i1","x":0,"y":0,"type":"rotor-9","arc":90,"rot":45}]}));
    assert_same(&c["one"], &ir::coverage(&one, "m", None, None, 200000.0).to_json(), "one");
}
