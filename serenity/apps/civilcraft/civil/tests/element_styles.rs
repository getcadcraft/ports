//! element-styles.js (0.17.0) against the module run under Node:
//!   node es_oracle.mjs > tests/data/element_styles_oracle.json
//! (cleaning of numbers, colors, names, views, records and lists; the catalog; the ready standard, compared record by record
//! through a hash of each record's JSON text; the styles in use; find, view and names; store operations; the CSV out and in;
//! the keys an element keeps.) The two big CSV texts (the ready standard as CSV, and that with one cell changed) are not
//! stored: the test makes them as the JS did and checks their hash first.

mod oracle_util;
use cc_civil::element_styles as es;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/element_styles_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn fnv(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}
fn opt_s(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}
fn text_of(v: &Value) -> Option<&Value> {
    Some(v)
}

#[test]
fn cleaning() {
    let o = oracle();
    let i = &o["in"];
    let nums: Vec<f64> = list(&i["nums"]).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
    let got: Vec<Value> = nums.iter().map(|n| json!(es::color_number(*n))).collect();
    assert_same(&o["colorNumber"], &json!(got), "colorNumber");
    assert_eq!(es::color_number(f64::NAN), o["colorNumberNaN"].as_str().unwrap_or("?"));
    let f = |k: &str, g: &dyn Fn(&Value) -> Value| json!(list(&i[k]).iter().map(g).collect::<Vec<_>>());
    assert_same(&o["colorOf"], &f("colors", &|v| json!(es::color_of(text_of(v)))), "colorOf");
    assert_same(&o["layerName"], &f("layers", &|v| json!(es::layer_name(text_of(v)))), "layerName");
    assert_same(&o["cleanName"], &f("names", &|v| json!(es::clean_name(text_of(v)))), "cleanName");
    assert_same(&o["cleanView"], &f("views", &|v| es::clean_view(Some(v)).to_value()), "cleanView");
    assert_same(&o["typeNow"], &f("types", &|v| json!(es::type_now(v.as_str().unwrap_or("")))), "typeNow");
    let pairs = list(&i["namePairs"]);
    let got: Vec<Value> = pairs.iter().map(|p| json!(es::name_now(p[0].as_str().unwrap_or(""), p[1].as_str().unwrap_or("")))).collect();
    assert_same(&o["nameNow"], &json!(got), "nameNow");
    let ifc: Vec<Value> = [json!("IfcWall"), json!("ifcwall"), json!("IfcSlab.SIDEWALK"), json!(5), Value::Null, json!("")]
        .iter()
        .map(|v| json!(es::clean_ifc(Some(v))))
        .collect();
    assert_same(&o["cleanIfc"], &json!(ifc), "cleanIfc");
    let k: Vec<Value> = list(&i["keys"]).iter().map(|v| es::style_keys(Some(v))).collect();
    assert_same(&o["styleKeys"], &json!(k), "styleKeys");
    let p: Vec<Value> = list(&i["parts"]).iter().map(|v| es::clean_part_styles(Some(v)).unwrap_or(Value::Null)).collect();
    assert_same(&o["cleanPartStyles"], &json!(p), "cleanPartStyles");
}

#[test]
fn catalog_and_classes() {
    let o = oracle();
    let cat: Vec<Value> =
        es::catalog().iter().map(|(c, ts)| json!([c, ts.iter().map(|(t, n)| json!([t, n])).collect::<Vec<_>>()])).collect();
    assert_same(&o["catalog"], &json!(cat), "CATALOG");
    assert_same(&o["categories"], &json!(es::categories()), "CATEGORIES");
    assert_same(&o["types"], &json!(es::types()), "TYPES");
    let mut ts = es::types();
    ts.push("Surface cross section display".into());
    ts.push("nothing".into());
    assert_same(&o["categoryOf"], &json!(ts.iter().map(|t| es::category_of(t)).collect::<Vec<_>>()), "categoryOf");
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (_, types) in es::catalog() {
        for (t, ns) in types {
            for n in ns {
                pairs.push((t.clone(), n.clone()));
            }
        }
    }
    assert_eq!(o["pairs"].as_u64(), Some(pairs.len() as u64));
    assert_same(&o["defaultClass"], &json!(pairs.iter().map(|(t, n)| es::default_class(t, n)).collect::<Vec<_>>()), "defaultClass");
    let mut ts = es::types();
    ts.push("Alignment PI tangent line".into());
    ts.push("x".into());
    assert_same(&o["defaultIfc"], &json!(ts.iter().map(|t| es::default_ifc(t)).collect::<Vec<_>>()), "defaultIfc");
}

#[test]
fn records_and_ready() {
    let o = oracle();
    let i = &o["in"];
    let got: Vec<Value> = list(&i["records"]).iter().map(|r| es::clean_record(r).map_or(Value::Null, |r| r.to_value())).collect();
    assert_same(&o["cleanRecord"], &json!(got), "cleanRecord");
    let l = es::clean_element_styles(Some(&i["list"]));
    assert_same(&o["cleanElementStyles"], &json!(l.iter().map(es::Record::to_value).collect::<Vec<_>>()), "cleanElementStyles");
    assert_eq!(es::clean_element_styles(None).len(), 0);
    let ready = es::ready_styles();
    assert_eq!(o["ready"]["n"].as_u64(), Some(ready.len() as u64));
    let hashes: Vec<Value> = ready.iter().map(|r| json!(fnv(&r.json_text()))).collect();
    assert_same(&o["ready"]["hashes"], &json!(hashes), "readyStyles hashes");
    let sample: Vec<Value> = [0usize, 1, 5, 40, 77, 150, 200, 300, 400, 500, 600, 700, 712].iter().map(|k| ready[*k].to_value()).collect();
    assert_same(&o["ready"]["sample"], &json!(sample), "readyStyles samples");
    let isr: Vec<Value> =
        [("Alignment line", "Alignment Red"), ("alignment LINE", "alignment red"), ("Pad top", "Top"), ("Pad top", "Pad top"), ("x", "y")]
            .iter()
            .map(|(t, n)| json!(es::is_ready_style(t, n)))
            .collect();
    assert_same(&o["isReady"], &json!(isr), "isReadyStyle");
}

#[test]
fn in_use() {
    let o = oracle();
    let i = &o["in"];
    let state = &i["state"];
    let st = es::styles_of(Some(state));
    let st0 = es::styles_of(Some(&json!({})));
    let st1 = es::styles_of(None);
    let h = |s: &[es::Style]| json!(s.iter().map(|x| fnv(&x.rec.json_text())).collect::<Vec<_>>());
    assert_same(&o["stylesOf"], &json!({ "n": st.len(), "n0": st0.len(), "same": st1.len(), "hashes": h(&st) }), "stylesOf");
    let finds = list(&i["finds"]);
    let nm = |p: &Value| opt_s(&p[1]);
    let got: Vec<Value> = [&st, &st0]
        .iter()
        .map(|s| {
            json!(
                finds
                    .iter()
                    .map(|p| es::find_style(s, p[0].as_str().unwrap_or(""), nm(p).as_deref())
                        .map_or(Value::Null, |r| json!(fnv(&r.rec.json_text()))))
                    .collect::<Vec<_>>()
            )
        })
        .collect();
    assert_same(&o["find"], &json!(got), "findStyle");
    let mut views: Vec<Value> = Vec::new();
    for p in &finds {
        let (t, n) = (p[0].as_str().unwrap_or(""), nm(p));
        views.push(es::view_of(&st, t, n.as_deref(), false, "plan").to_value());
        views.push(es::view_of(&st, t, n.as_deref(), true, "profile").to_value());
        views.push(es::view_of(&st0, t, n.as_deref(), false, "section").to_value());
    }
    assert_same(&o["viewOf"], &json!(views), "viewOf");
    let sets: [&[&str]; 5] =
        [&["Alignment line"], &["Pad top", "Pad daylight"], &["Linear feature"], &["Offset alignment", "Curve returns"], &["nothing"]];
    let names: Vec<Value> = sets.iter().map(|ts| json!([es::names_of(&st, ts), es::names_of(&st0, ts)])).collect();
    assert_same(&o["namesOf"], &json!(names), "namesOf");
    let own: Vec<Value> = [Some("Parcel line"), Some("Custom line"), Some("right-of-way line type B"), Some("zzz"), Some(""), None]
        .iter()
        .map(|n| json!(es::ownership_type(&st, *n)))
        .collect();
    assert_same(&o["ownershipType"], &json!(own), "ownershipType");
    // diffStyles of the ready standard changed as the oracle does
    let mut m: Vec<Value> = es::ready_styles().iter().map(es::Record::to_value).collect();
    m[3]["design"]["plan"]["color"] = json!("#123456");
    m.drain(10..13);
    m.push(json!({ "type": "Alignment line", "name": "Mine", "design": { "plan": { "color": "red" } } }));
    let d = es::diff_styles(&m);
    let want = &o["diff"];
    assert_eq!(want["n"].as_u64(), Some(d.len() as u64));
    assert_same(&want["hashes"], &json!(d.iter().map(|r| fnv(&r.json_text())).collect::<Vec<_>>()), "diffStyles hashes");
    assert_same(&want["first"], &json!(d.iter().take(3).map(es::Record::to_value).collect::<Vec<_>>()), "diffStyles first");
    assert_same(&want["last"], &json!(d.iter().skip(d.len() - 2).map(es::Record::to_value).collect::<Vec<_>>()), "diffStyles last");
    let ready: Vec<Value> = es::ready_styles().iter().map(es::Record::to_value).collect();
    assert_eq!(es::diff_styles(&ready).len(), 0);
}

#[test]
fn store_operations() {
    let o = oracle();
    let mut s = json!({});
    let mut got: Vec<Value> = Vec::new();
    for op in list(&o["in"]["ops"]) {
        let a = |k: usize| op[k].as_str().unwrap_or("").to_string();
        let r = match op[0].as_str().unwrap_or("") {
            "set" => json!(es::set_style(&mut s, &op[1])),
            "delete" => json!(es::delete_style(&mut s, &a(1), &a(2))),
            "reset" => {
                es::reset_style(&mut s, &a(1), &a(2));
                Value::Null
            }
            "changed" => json!(es::is_changed(&s, &a(1), &a(2))),
            _ => {
                es::reset_all(&mut s);
                Value::Null
            }
        };
        got.push(json!({ "r": r, "state": s.clone() }));
    }
    assert_same(&o["ops"], &json!(got), "set/delete/reset");
}

fn rows_json(r: &es::CsvRead) -> Value {
    let one = |x: &es::CsvRow| json!({ "record": x.record.to_value(), "valued": x.valued });
    if r.rows.len() > 12 {
        let text: Vec<String> = r.rows.iter().map(|x| format!("{{\"record\":{},\"valued\":{}}}", x.record.json_text(), x.valued)).collect();
        json!({ "first": one(&r.rows[0]), "last": one(&r.rows[r.rows.len() - 1]), "hash": fnv(&format!("[{}]", text.join(","))) })
    } else {
        json!(r.rows.iter().map(one).collect::<Vec<_>>())
    }
}

#[test]
fn csv_out_and_in() {
    let o = oracle();
    let i = &o["in"];
    let all = es::to_csv(&es::styles_of(None));
    let c = &o["csv"];
    assert_eq!(c["len"].as_u64(), Some(all.encode_utf16().count() as u64));
    assert_eq!(c["hash"].as_u64(), Some(u64::from(fnv(&all))));
    assert_eq!(c["head"].as_str(), Some(all.chars().take(1200).collect::<String>().as_str()));
    let tail: String = all.chars().rev().take(600).collect::<Vec<_>>().into_iter().rev().collect();
    assert_eq!(c["tail"].as_str(), Some(tail.as_str()));
    let lines: Vec<&str> = all.split("\r\n").collect();
    assert_eq!(c["rows"].as_u64(), Some(lines.len() as u64));
    assert_eq!(c["line100"].as_str(), Some(lines[100]));
    let state = &i["state"];
    let cs = es::to_csv(&es::styles_of(Some(state)));
    assert_eq!(o["csvState"]["len"].as_u64(), Some(cs.encode_utf16().count() as u64));
    assert_eq!(o["csvState"]["hash"].as_u64(), Some(u64::from(fnv(&cs))));
    let edited = all.replace(
        "Alignment Red,Civil-Site-Alignment-Line-AlignmentRed,C-ALGN-RED,#c0392b",
        "Alignment Red,Civil-Site-Alignment-Line-AlignmentRed,C-ALGN-RED,blue",
    );
    assert_eq!(i["bigCsv"]["roundtripHash"].as_u64(), Some(u64::from(fnv(&all))));
    assert_eq!(i["bigCsv"]["editedHash"].as_u64(), Some(u64::from(fnv(&edited))));
    let mut texts: Vec<(String, String)> = i["csvTexts"]
        .as_object()
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default();
    texts.push(("roundtrip".into(), all.clone()));
    texts.push(("edited".into(), edited.clone()));
    for (k, t) in &texts {
        let r = es::from_csv(t);
        let want = &o["csvRead"][k.as_str()];
        assert_eq!(want["ok"].as_bool(), Some(r.ok), "fromCsv {k} ok");
        assert_eq!(want["why"].as_str(), r.why, "fromCsv {k} why");
        assert_eq!(want["n"].as_u64(), Some(r.rows.len() as u64), "fromCsv {k} rows");
        let notes: Vec<Value> = r.notes.iter().map(|n| json!({ "row": n.row, "column": n.column, "value": n.value })).collect();
        assert_same(&want["notes"], &json!(notes), &format!("fromCsv {k} notes"));
        assert_same(&want["rows"], &rows_json(&r), &format!("fromCsv {k} rows"));
    }
    let samples = ["a,b\n\"x,1\",2\r\n\r\n,\n", "a;b;c\n1;2", "", "a\tb\n\"q\"\"r\"\t3\n", "\u{feff}a,b\n1,2\n"];
    let got: Vec<Value> = samples.iter().map(|t| json!(es::parse_csv(t))).collect();
    assert_same(&o["parseCsv"], &json!(got), "parseCsv");
    // importRows in sequence on one state
    let mut s = json!({ "elementStyles": [{ "type": "Alignment line", "name": "Alignment Red", "design": { "plan": { "color": "#111111" } }, "existing": {} }] });
    let small = &texts.iter().find(|(k, _)| k == "small").map(|x| x.1.clone()).unwrap_or_default();
    let bom = &texts.iter().find(|(k, _)| k == "bom").map(|x| x.1.clone()).unwrap_or_default();
    let mut got: Vec<Value> = Vec::new();
    for t in [small, &edited, &all, bom] {
        let r = es::from_csv(t);
        let cnt = es::import_rows(&mut s, &r.rows);
        let recs: Vec<es::Record> = list(&s["elementStyles"]).iter().filter_map(es::clean_record).collect();
        let text: Vec<String> = recs.iter().map(es::Record::json_text).collect();
        got.push(json!({ "cnt": { "added": cnt.added, "changed": cnt.changed, "same": cnt.same },
            "state": { "n": recs.len(), "hash": fnv(&format!("[{}]", text.join(","))), "first": recs.iter().take(3).map(es::Record::to_value).collect::<Vec<_>>() } }));
    }
    assert_same(&o["import"], &json!(got), "importRows");
}
