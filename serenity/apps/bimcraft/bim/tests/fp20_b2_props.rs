//! props-sheet.js (propsTable, kindsOf, tableToCsv, readPropsTable): expected values come from the JavaScript (BimCraft 0.17.0),
//! recorded in data/fp20_b2_props_oracle.json by:
//!   node tests/fp20_b2_props_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::writer::W;
use cc_bim::props_sheet as ps;
use common_e::{close, load, open};
use serde_json::{Value as J, json};

fn val_json(v: &ps::Val) -> J {
    match v {
        ps::Val::Text(s) => json!(s),
        ps::Val::Num(n) => json!(n),
        ps::Val::Bool(b) => json!(b),
    }
}

#[test]
fn the_tables() {
    let d = load("fp20_b2_props_oracle.json");
    let mut seen = 0;
    for r in d["reads"].as_array().unwrap() {
        let name = r["name"].as_str().unwrap();
        let text = d["texts"][r["text"].as_str().unwrap()].as_str().unwrap().to_string();
        let guids: Vec<String> = r["guids"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        let max = r["max"].as_u64().map_or(ps::MAX_COLUMNS, |m| m as usize);
        let mut api = open(text);
        let mut w = W::new(&mut api).unwrap();
        let t = ps::props_table(&mut w, &guids, max).unwrap();
        let got = json!({
            "head": t.head, "kinds": t.kinds, "left": t.left, "count": t.count,
            "rows": t.rows.iter().map(|row| row.iter().map(val_json).collect::<Vec<_>>()).collect::<Vec<_>>(),
        });
        close(&got, &r["table"], name);
        assert_eq!(ps::table_to_csv(&t), r["csv"].as_str().unwrap(), "{name}: csv");
        seen += 1;
    }
    assert_eq!(seen, 7);
}

#[test]
fn the_kinds() {
    let d = load("fp20_b2_props_oracle.json");
    let mut api = open(d["texts"]["full"].as_str().unwrap().to_string());
    let mut w = W::new(&mut api).unwrap();
    let got: Vec<J> = ps::kinds_of(&mut w).into_iter().map(|(c, g)| json!({"cls": c, "guids": g})).collect();
    close(&J::Array(got), &d["kinds"], "kindsOf");
}

#[test]
fn the_csv_reader() {
    let d = load("fp20_b2_props_oracle.json");
    for c in d["csvReads"].as_array().unwrap() {
        let input = c["input"].as_str().unwrap();
        let got = ps::read_props_table(input.as_bytes());
        match (&got, c["threw"].as_str()) {
            (Err(ps::PropsErr::NoGuid), Some("noguid")) => {}
            (Err(e), Some(t)) => panic!("{input:?}: Rust {e:?}, JS {t}"),
            (Err(e), None) => panic!("{input:?}: Rust refused {e:?}, JS did not"),
            (Ok(_), Some(t)) => panic!("{input:?}: JS threw {t}"),
            (Ok(f), None) => {
                let want = &c["result"];
                assert_eq!(json!(f.head), want["head"], "{input:?} head");
                assert_eq!(json!(f.kinds), want["kinds"], "{input:?} kinds");
                assert_eq!(json!(f.rows), want["rows"], "{input:?} rows");
                assert_eq!(json!(f.guid_col), want["guidCol"], "{input:?} guidCol");
                assert_eq!(json!(f.delimiter), want["delimiter"], "{input:?} delimiter");
            }
        }
    }
    assert_eq!(d["zipThrew"].as_str(), Some("threw"));
    assert_eq!(ps::read_props_table(&[0x50, 0x4b, 3, 4, 0]), Err(ps::PropsErr::Xlsx));
}

#[test]
fn the_helpers() {
    assert_eq!(ps::base_class("IfcWallStandardCase"), "IfcWall");
    assert_eq!(ps::base_class("IfcSlabElementedCase"), "IfcSlab");
    assert_eq!(ps::base_class("IfcDoor"), "IfcDoor");
    assert_eq!(ps::kind_of_type("IFCBOOLEAN"), "yes-no");
    assert_eq!(ps::kind_of_type("IFCLOGICAL"), "yes-no");
    assert_eq!(ps::kind_of_type("IFCDURATION"), "text");
    assert_eq!(ps::kind_of_type("IFCDESCRIPTIVEMEASURE"), "text");
    assert_eq!(ps::kind_of_type("IFCCOUNTMEASURE"), "number");
    assert_eq!(ps::kind_of_type("IFCLABEL"), "text");
    assert!(ps::same15(0.1 + 0.2, 0.3));
    assert!(!ps::same15(1.0, 1.0000001));
}
