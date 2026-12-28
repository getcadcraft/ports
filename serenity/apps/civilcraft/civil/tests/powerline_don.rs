//! powerline/don.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node don_oracle.mjs > tests/data/powerline_don_oracle.json
//! (a study with a real sag solution and stringing table from sag.js, written in metres and in feet, with odd names and
//! markup characters; the file read back; hostile XML: entities, CDATA, DOCTYPE, comments, unclosed and stray tags,
//! attributes in three quotings, 120 levels of nesting, decimal commas, lists in one value, text of 6000 characters).

mod oracle_util;
use cc_civil::powerline_don as don;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::collections::HashMap;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/powerline_don_oracle.json")).expect("oracle")
}

// the study the script writes (the sag solution and the stringing rows are read from the oracle's own file: they are
// the values sag.js made, and the writer only formats them)
fn study(o: &Value) -> (Value, HashMap<String, Value>) {
    let sec0 = &o["secs"][0];
    let sec1 = &o["secs"][1];
    let analysis = json!({
        "roles": ["deadend", "suspension", "angle", "deadend"],
        "supports": [
            {"groundZ": 101, "aboveGround_m": 10.2, "loads": {"ed": {"V": 1234.5, "T": 100, "L": 0}, "cold": {"V": 1, "T": 2, "L": 3}, "ice": {"V": "$NaN", "T": "x", "L": 5}}, "sizeOk": true, "foundation": {"dia_m": 0.8, "depth_m": 1.9}},
            {"sizeOk": false, "suggest": "pole2", "loads": {"ed": {"V": 1, "T": 2, "L": 3}}}, {}, null],
        "spans": [{"L_m": 100.02, "section": 0}, {"L_m": 120.03, "section": 0}, {"L_m": 90, "section": -1}],
        "sections": [sec0, sec1],
    });
    let line = json!({"name":"Line A","conductor":"cc1","phases":3,"circuits":2,"voltage_kV":20,"equip":["arm"],"supports":[
        {"name":"S1","x":0,"y":0,"support":"pole1","equip":[],"role":"deadend","ground":100.5,"h":10,"existing":true},
        {"name":"","x":100,"y":2,"support":"pole2","equip":["arm2"]},
        {"x":220,"y":-3,"support":"nope","h":null},
        {"name":"S4","x":300,"y":0,"support":"pole1","role":"auto","ground":null}]});
    let rules = json!({"name":"Zone <1> & \"co\"","cases":[{"id":"ed","name":"Every, day"},{"id":"cold","name":"Cold"},{"id":"ice"}]});
    let st = json!({"state":{"rules":rules},"line":line,"analysis":analysis,"units":"m","meta":{"description":"Study\u{1} \"x\"","project":7,"version":"1.0","step":3}});
    let mut lib = HashMap::new();
    for (k, v) in [
        ("cc1", json!({"name":"ACSR 150"})),
        ("pole1", json!({"name":"Pole 10/4","material":"wood","height_m":10,"nominal_N":4000,"embed_m":1.5,"class":"C1"})),
        ("pole2", json!({"name":"Pole 12/6","material":"concrete","height_m":12,"nominal_N":6500})),
        ("arm", json!({"name":"Arm 1.5","type":"crossarm"})),
        ("arm2", json!({"name":"Arm2","type":"insulator"})),
    ] {
        lib.insert(k.to_string(), v);
    }
    (st, lib)
}

#[test]
fn writes_the_study() {
    let o = oracle();
    let (st, lib) = study(&o);
    let mut ft = st.clone();
    ft["units"] = json!("ft");
    ft["meta"] = json!({});
    let mut few = json!({"state":{},"line":{"supports":[{"x":1,"y":2}]}});
    few["units"] = Value::Null;
    let got = json!([
        don::write_don(&st, &lib),
        don::write_don(&ft, &lib),
        don::write_don(&json!({}), &lib),
        don::write_don(&Value::Null, &lib),
        don::write_don(&few, &lib)
    ]);
    assert_eq!(o["write"], got);
}

#[test]
fn bytes() {
    let o = oracle();
    let b = |s: &str| json!(don::don_bytes(s));
    let xml = o["write"][0].as_str().unwrap_or("");
    let first60: String = xml.chars().take(60).collect();
    assert_eq!(o["bytes"], json!([b("aé€\u{ff}z\u{1F600}"), b(""), b(&first60)]));
}

#[test]
fn reads_hostile_files_and_makes_a_line() {
    let o = oracle();
    let (st, lib) = study(&o);
    let xml = don::write_don(&st, &lib);
    let big = format!(
        "<Etude><Support><Nom>{}</Nom><X>1e3</X><Y>1e999</Y><Hauteur> 1 2 </Hauteur><HSol>.5</HSol><Altitude>-</Altitude></Support></Etude>",
        "x".repeat(6000)
    );
    let deep = format!(
        "<Etude>{}<Support><Nom>deep</Nom></Support>{}<Support><Nom>top</Nom></Support></Etude>",
        "<a>".repeat(120),
        "</a>".repeat(120)
    );
    let texts: Vec<Value> = vec![
        json!(xml),
        json!(don::write_don(
            &{
                let mut f = st.clone();
                f["units"] = json!("ft");
                f["meta"] = json!({});
                f
            },
            &lib
        )),
        json!(""),
        json!(5),
        json!("<root/>"),
        json!("<Etude/>"),
        json!(
            "\u{feff}<?xml version=\"1.0\"?><!-- c --><wrap><Etude Version=\"2\" Description=\"D &amp; E &#65; &#x42; &bogus; &#0;\"><Support Nom=\"a\" X=\"1,5\" Y=\"2\" Fonction=\"da\" Existant=\"vrai\"/><Support><Nom>b</Nom><X>3</X><Y>4</Y><AngleDeriv>10</AngleDeriv><DimFouilleChoisi_a>0.5</DimFouilleChoisi_a><ResultatHypo><NomHypo>h</NomHypo><VR>1,5</VR></ResultatHypo></Support><Canton Nom=\"c\" NbFils=\"3.6\" Portees=\"10;20 30\" Portee=\"9\"><TabPose><LongCable>5</LongCable><Fleches Fleche=\"1,2,3\" LongueurChainette=\"4;5\"/></TabPose><Hypothese>txt</Hypothese></Canton><GroupeHypo> a, b ,,c </GroupeHypo><TemperatureReglage>1 2 3</TemperatureReglage><Hypothese>H1</Hypothese><Hypothese>H2</Hypothese></Etude></wrap>"
        ),
        json!("<!DOCTYPE x [<!ENTITY a \"b\">]><Etude><![CDATA[x<y]]><Support><Nom>n<</Nom></Support><Unclosed></Etude>"),
        json!(
            "<Etude UniteAngleGrade=\"1\" SensAngleTrigo=\"0\"><Support><AngleDeriv>100</AngleDeriv><Fonction>DA</Fonction><Nature>BA</Nature></Support></Etude></stray>"
        ),
        json!("<Etude><Support Nom=\"q\" X=1 Y='2' Z=\"unterminated><Nom>w</Nom></Support></Etude>"),
        json!(deep),
        json!(
            "<Etude><TemperatureReglage>1;2,3</TemperatureReglage><Hypothese>A;B</Hypothese><Canton><Portees>1,2,3</Portees></Canton><Canton><Portees><Portee>7</Portee><Portee>8,5</Portee></Portees></Canton></Etude>"
        ),
        json!(big),
        json!("<etude><SUPPORT><nom>U</nom><x>1</x></SUPPORT><support nom=\"V\" x=\"2\" y=\"3\"></support></etude>"),
    ];
    let reads: Vec<Value> = texts.iter().map(don::read_don_value).collect();
    assert_same(&o["read"], &Value::Array(reads.clone()), "read");
    let good = &reads[0];
    let ft = &reads[6];
    let hv = json!({"supports":[{"x_m":1e10,"y_m":1,"name":"z"},{"x_m":1,"y_m":2,"above_m":0,"height_m":8,"ground_m":2e6,"role":"deadend","nature":"wood","crossarm":"a","chosen":"b"}],"cantons":[{"wires":20,"voltage_V":2e7}],"meta":{"description":" d\u{1}  e "}});
    let got = json!([
        don::don_to_state(good, "m"),
        don::don_to_state(good, "ft"),
        don::don_to_state(ft, "ft"),
        don::don_to_state(&reads[8], "m"),
        don::don_to_state(&Value::Null, "m"),
        don::don_to_state(&hv, "ft")
    ]);
    assert_same(&o["toState"], &got, "toState");
}
