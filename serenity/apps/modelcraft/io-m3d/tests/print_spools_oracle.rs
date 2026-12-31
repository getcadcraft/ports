//! JS-oracle test for `cc_io_m3d::print_spools` (print-spools.js of the 0.17.0 tree, run under Node). Expected values are in
//! `data/print_spools_oracle.json`, made with `node tests/oracle_js/o_print_spools.mjs > tests/data/print_spools_oracle.json`
//! (`MC_APP` names the app folder). Floats to 1e-9 (relative above 1); strings and key order exactly.

use cc_io_m3d::print_spools::*;
use serde_json::{Value, json};
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/print_spools_oracle.json");

fn diff(path: &str, exp: &Value, got: &Value) -> Option<String> {
    match (exp, got) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if (a - b).abs() <= 1e-9 * a.abs().max(1.0) { None } else { Some(format!("{path}: expected {a}, got {b}")) }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: expected {} items, got {}", a.len(), b.len()));
            }
            a.iter().zip(b).enumerate().find_map(|(i, (x, y))| diff(&format!("{path}[{i}]"), x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: expected keys {:?}, got {:?}", a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>()));
            }
            a.iter().find_map(|(k, x)| match b.get(k) {
                Some(y) => diff(&format!("{path}.{k}"), x, y),
                None => Some(format!("{path}: key {k} missing")),
            })
        }
        (a, b) => {
            if a == b {
                None
            } else {
                Some(format!("{path}: expected {a}, got {b}"))
            }
        }
    }
}
fn same(name: &str, exp: &Value, got: &Value) {
    if let Some(d) = diff(name, exp, got) {
        panic!("{d}");
    }
}
fn spool_json(s: &Spool) -> Value {
    json!({ "id": s.id, "name": s.name, "maker": s.maker, "material": s.material, "color": s.color })
}
fn spools_json(l: &[Spool]) -> Value {
    Value::Array(l.iter().map(spool_json).collect())
}
fn first(v: Vec<Spool>, n: usize) -> Value {
    spools_json(&v.into_iter().take(n).collect::<Vec<_>>())
}
fn lists() -> Vec<Value> {
    let many: Vec<Value> = (0..1005).map(|i| json!({"color": format!("#{:06x}", i % 4096), "name": format!("n{i}")})).collect();
    vec![
        json!(null),
        json!(5),
        json!("x"),
        json!({}),
        json!([]),
        json!([null, 1, "a", []]),
        json!([{"color":"#ff0000"}]),
        json!([{"color":"#ff0000","id":"a"},{"color":"#00ff00","id":"a"},{"color":"#0000ff","id":"s1"},{"color":"#ffffff"}]),
        json!([{"color":"255,0,0","name":"  Red\u{0} \t PLA  ","maker":"M".repeat(60),"material":"PETG","id":"bad id!"}]),
        json!([{"color":"#111111","name":123,"maker":4.5,"material":true,"id":"ok-id_1"},{"color":"#222222","name":null,"id":"x".repeat(41)},{"color":"#333333","id":""}]),
        json!([{"color":"#111111","name":"N".repeat(100)}]),
        Value::Array(many),
        json!([{"color":"#abcdef","name":"\u{2003}wide\u{2003}space\u{2003}"},{"color":"#fedcba","name":"a\u{7f}b\u{1f}c"}]),
    ]
}

#[test]
fn colours_lists_and_csv() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let colors = vec![
        json!("#ff0000"),
        json!("FF0000"),
        json!(" #aBcDeF "),
        json!("12abcd"),
        json!("#12abc"),
        json!("#12abcdef"),
        json!("#gggggg"),
        json!("255,0,0"),
        json!("255 , 128 ; 0"),
        json!("256,0,0"),
        json!("1,2"),
        json!("1,2,3,4"),
        json!("0;0;0"),
        json!("999,0,0"),
        json!(""),
        json!(null),
        json!(null),
        json!(12),
        json!(123456),
        json!(1e21),
        json!(true),
        json!([]),
        json!(["#ff0000"]),
        json!({}),
        json!("##ff0000"),
        json!("#ff00 00"),
        json!("\u{a0}#ff0000\u{a0}"),
        json!("1234,1,1"),
        json!("  7,8,9  "),
        json!("1\n,2,\t3"),
        json!("#ABCDEF\n"),
    ];
    let got: Vec<Value> = colors.iter().map(|c| spool_color(c).map(Value::from).unwrap_or(Value::Null)).collect();
    same("color", &o["color"], &Value::Array(got));
    let ls = lists();
    let clean: Vec<Value> = ls.iter().map(|l| first(clean_spools(l), 40)).collect();
    same("clean", &o["clean"], &Value::Array(clean));
    let n: Vec<Value> = ls.iter().map(|l| json!(clean_spools(l).len())).collect();
    same("cleanN", &o["cleanN"], &Value::Array(n));
    let head = ["Name", "Color", "Maker", "Material"];
    let csv_lists = [
        ls[7].clone(),
        ls[8].clone(),
        ls[9].clone(),
        ls[1].clone(),
        json!([{"color":"#111111","name":"=SUM(A1)","maker":"a,b","material":"say \"hi\""},{"color":"#222222","name":"+1","maker":"@x","material":"-2"},{"color":"#333333","name":"two\nlines","maker":";","material":"\tTab"}]),
    ];
    let csv: Vec<Value> = csv_lists.iter().map(|l| json!(spools_csv(l, &head))).collect();
    same("csv", &o["csv"], &Value::Array(csv));
    same("csvHead", &o["csvHead"], &json!(spools_csv(&ls[7], &["Nom", "Couleur", "Marque", "Matière"])));
}

fn texts() -> Vec<String> {
    let mut t: Vec<String> = vec![
        "",
        "\n",
        "Name,Color,Maker,Material\r\nRed,#ff0000,Acme,PLA\r\nBlue,#0000ff,,PETG\r\n",
        "name;colour;brand;type\nRed;#ff0000;Acme;PLA\nGreen;00ff00;;ABS",
        "\u{feff}Name,Color\n\"Red, dark\",#aa0000\n\"Say \"\"hi\"\"\",#00aa00",
        "Red,#ff0000,Acme,PLA\nBlue,#0000ff",
        "Red,255,0,0,Acme,PLA\nBlue,0,0,255",
        "Red,\"255,0,0\",Acme\nBlue,\"0, 0, 255\",X",
        "name,hex\nA,'=1+1\nB,#abcdef\nC,not a colour\nD,12abcd",
        "color,name\n#ff0000,Red\n#00ff00,Green",
        "rgb,brand,type,name\n1 2 3,x,y,z\n10,20,30,w",
        "Name,Color\n\"unterminated,#ff0000\nnext,#00ff00",
        "a;b,c;d\n1;2",
        "Name,Color,Maker,Material\n\n\n,,,\nOne,#010101,,\n",
        "Name,Color\rRed,#ff0000\rBlue,#0000ff",
        "Name,Color\n\"multi\nline\",#123456",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    t.push(format!("{},#ffffff", "x".repeat(50)));
    t.push("Name,Colour,Maker,Material\n'+cmd,#ffffff,'@m,'-t".to_string());
    t.push((0..1200).map(|i| format!("n{i},#{:06x}", i + 1)).collect::<Vec<_>>().join("\n"));
    t.push("\"a\"\"b\",#ffffff,\"x\",y".to_string());
    t.push("Nom,Couleur\nA,#ff0000".to_string());
    t.push(" Name , Color \nA,#ff0000".to_string());
    t
}

#[test]
fn csv_reading_and_colour_distances() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let tx = texts();
    let read: Vec<Value> = tx.iter().map(|t| first(read_spools_csv(t, None), 30)).collect();
    same("read", &o["read"], &Value::Array(read));
    let readn: Vec<Value> = tx.iter().map(|t| json!(read_spools_csv(t, None).len())).collect();
    same("readN", &o["readN"], &Value::Array(readn));
    let fr = ["Nom", "Couleur", "Marque", "Matière"];
    let second_last = tx.get(tx.len() - 2).cloned().unwrap_or_default();
    same("readHead", &o["readHead"], &spools_json(&read_spools_csv(&second_last, Some(&fr))));
    same("readHead2", &o["readHead2"], &spools_json(&read_spools_csv("Nom;Couleur\nA;#ff0000", Some(&["nom", "couleur"]))));
    let labs: Vec<Value> = ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#808080", "#123456", "#abcdef", "zz", "#12", "#1z2y3x"]
        .iter()
        .map(|c| {
            json!(
                lab_of(c)
                    .iter()
                    .map(|x| if x.is_finite() { json!(x) } else { json!(x.to_string().replace("inf", "Infinity")) })
                    .collect::<Vec<_>>()
            )
        })
        .collect();
    // the script wrote NaN as the string "NaN": the same text here
    same("lab", &o["lab"], &Value::Array(labs));
    let grid = [
        "#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#00ffff", "#ff00ff", "#808080", "#c0c0c0", "#804000", "#123456",
        "#654321", "#0a0b0c", "#f0e1d2", "#7f7f7f",
    ];
    let mut gap = Vec::new();
    for a in grid {
        for b in grid {
            gap.push(json!(color_gap(a, b)));
        }
    }
    same("gap", &o["gap"], &Value::Array(gap));
    // the 300 random pairs: the script gave the colours, the gap is the JS's
    let rand = o["rand"].as_array().cloned().unwrap_or_default();
    assert_eq!(rand.len(), 300);
    for (i, r) in rand.iter().enumerate() {
        let (a, b) = (r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""));
        same(&format!("rand[{i}]"), &r[2], &json!(color_gap(a, b)));
    }
}

fn near_json(n: Option<Nearest>, spools: &[Spool]) -> Value {
    match n {
        None => Value::Null,
        Some(n) => json!({
            "spool": spools.get(n.spool).map(spool_json), "gap": n.gap,
            "word": match n.word { Near::Same => "same", Near::Close => "close", Near::Far => "far" },
        }),
    }
}

#[test]
fn nearest_and_snap() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let spools = clean_spools(&json!([
        {"color":"#ff0000","name":"Red","id":"r"},{"color":"#00ff00","name":"Green","id":"g"},{"color":"#0000ff","name":"Blue","id":"b"},
        {"color":"#ffffff","name":"White","id":"w"},{"color":"#202020","name":"Black","id":"k"}
    ]));
    same("spools", &o["spools"], &spools_json(&spools));
    let near: Vec<Value> = [
        ("#fe0101", 6.0),
        ("#ff0000", 6.0),
        ("#800000", 6.0),
        ("#808080", 2.0),
        ("#808080", 100.0),
        ("#fefefe", 1.0),
        ("nothex", 6.0),
        ("#12", 6.0),
        ("#101010", 0.5),
    ]
    .iter()
    .map(|(c, l)| near_json(nearest(c, &spools, *l), &spools))
    .collect();
    same("near", &o["near"], &Value::Array(near));
    same("nearNone", &o["nearNone"], &json!([null, null, near_json(nearest("#ff0000", &spools, SNAP_LIMIT), &spools)]));
    let cols = ["#fe0101", "#fd0202", "#808080", "#fefefe", "#303030", "#112233", "#ff0000"];
    let picks1: HashMap<String, String> =
        [("#112233", "k"), ("#808080", "nope")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let picks2: HashMap<String, String> =
        [("#112233", "k"), ("#fe0101", "g")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let runs = [
        snap_colors(&cols, &spools, SNAP_LIMIT, None, true),
        snap_colors(&cols, &spools, 100.0, None, true),
        snap_colors(&cols, &spools, 0.1, None, true),
        snap_colors(&cols, &spools, SNAP_LIMIT, Some(&picks1), true),
        snap_colors(&cols, &spools, SNAP_LIMIT, None, false),
        snap_colors(&cols, &spools, SNAP_LIMIT, Some(&picks2), false),
        snap_colors(&[], &spools, SNAP_LIMIT, None, true),
        snap_colors(&cols, &[], SNAP_LIMIT, None, true),
    ];
    let got: Vec<Value> = runs
        .iter()
        .map(|r| {
            let map: serde_json::Map<String, Value> = r.map.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            let names: serde_json::Map<String, Value> = r.names.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            json!({ "map": map, "mapKeys": r.map.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(), "names": names,
                    "nameKeys": r.names.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(), "left": r.left, "joined": r.joined })
        })
        .collect();
    same("snap", &o["snap"], &Value::Array(got));
    same("consts", &o["consts"], &json!([SNAP_LIMIT, SAME_LIMIT, SPOOL_MAX]));
}
