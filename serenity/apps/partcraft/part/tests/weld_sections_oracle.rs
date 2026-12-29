//! shapes/sections.js, slotted.js, weld-corner-words.js and the section helpers of weldment.js (0.17.0) against the JS:
//! `tests/weld_sections_oracle.mjs` ran them under node:
//! `node tests/weld_sections_oracle.mjs <partcraft-0.17.0>/app > tests/data/weld_sections_oracle.json`.

mod common;

use cc_part::i18n::F;
use cc_part::slotted as sl;
use cc_part::weld_corner_words as cw;
use cc_part::weld_sections as s;
use cc_part::weldment as w;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/weld_sections_oracle.json");

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn rec(p: &s::Shape) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("name".into(), json!(p.name));
    o.insert("family".into(), json!(p.family));
    o.insert("kind".into(), json!(p.kind));
    o.insert("source".into(), json!(p.source));
    for (k, v) in [
        ("d", p.d),
        ("bf", p.bf),
        ("tw", p.tw),
        ("tf", p.tf),
        ("r", p.r),
        ("b", p.b),
        ("t", p.t),
        ("h", p.h),
        ("tNom", p.t_nom),
        ("ro", p.ro),
        ("ri", p.ri),
        ("D", p.dd),
        ("areaPub", p.area_pub),
        ("massPub", p.mass_pub),
    ] {
        if let Some(v) = v {
            o.insert(k.into(), nj(v));
        }
    }
    let pubv = match p.pub_units {
        Some(u) => {
            let mut m = serde_json::Map::new();
            m.insert("units".into(), json!(u));
            for (k, v) in &p.pub_vals {
                m.insert((*k).into(), nj(*v));
            }
            Value::Object(m)
        }
        None => Value::Null,
    };
    if !pubv.is_null() {
        o.insert("pub".into(), pubv);
    }
    Value::Object(o)
}
fn loops_json(l: &[Vec<[f64; 2]>]) -> Value {
    Value::Array(l.iter().map(|x| Value::Array(x.iter().map(|q| json!([nj(q[0]), nj(q[1])])).collect())).collect())
}
fn shape_of(name: &str) -> Option<s::Shape> {
    s::find_section(name).cloned()
}
fn totals(seg: usize) -> Value {
    let mut t = [0.0f64; 4];
    for p in s::section_rows() {
        let l = s::outline(p, seg);
        t[0] += l.len() as f64;
        t[1] += l.iter().map(|x| x.len() as f64).sum::<f64>();
        let mut a = 0.0;
        let mut b = 0.0;
        for x in &l {
            a += s::shoelace(x);
            b += s::loop_length(x);
        }
        // the JS adds each loop's value to the running total in turn
        t[2] += a;
        t[3] += b;
    }
    json!(t)
}
fn sec_json(m: &w::MemberSection) -> Value {
    json!({"name": m.name(), "family": m.family()})
}
fn row_json(r: &sl::SlotRow) -> Value {
    json!({"name": r.name, "family": "SLOT", "w": r.w, "h": r.h, "series": r.series, "slot": r.slot, "bore": r.bore, "r": r.r})
}

#[test]
fn weld_sections_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match op {
            "rows" => {
                let rows = s::section_rows();
                let fields: [(&str, fn(&s::Shape) -> Option<f64>); 14] = [
                    ("d", |p| p.d),
                    ("bf", |p| p.bf),
                    ("tw", |p| p.tw),
                    ("tf", |p| p.tf),
                    ("r", |p| p.r),
                    ("b", |p| p.b),
                    ("t", |p| p.t),
                    ("h", |p| p.h),
                    ("tNom", |p| p.t_nom),
                    ("ro", |p| p.ro),
                    ("ri", |p| p.ri),
                    ("D", |p| p.dd),
                    ("areaPub", |p| p.area_pub),
                    ("massPub", |p| p.mass_pub),
                ];
                let mut sums = serde_json::Map::new();
                for (k, f) in fields {
                    let n = rows.iter().filter(|p| f(p).is_some()).count();
                    let sum = rows.iter().fold(0.0, |a, p| a + f(p).unwrap_or(0.0));
                    sums.insert(k.into(), json!([n, nj(sum)]));
                }
                let tags: Vec<Value> = rows
                    .iter()
                    .map(|p| {
                        let keys: Vec<&str> = p.pub_vals.iter().map(|(k, _)| *k).collect();
                        // `[family, kind, source, pub?.units, keys].join('|')`: a missing units is an empty string
                        json!(format!(
                            "{}|{}|{}|{}|{}",
                            p.family,
                            p.kind,
                            p.source,
                            p.pub_units.unwrap_or(""),
                            if p.pub_units.is_some() { format!("units,{}", keys.join(",")) } else { String::new() }
                        ))
                    })
                    .collect();
                let pub_sum = rows.iter().fold(0.0, |a, p| a + p.pub_vals.iter().fold(0.0, |x, (_, y)| x + y));
                let sample: Vec<Value> =
                    rows.iter().enumerate().filter(|(i, _)| i % 13 == 0 || *i == rows.len() - 1).map(|(i, p)| json!([i, rec(p)])).collect();
                Ok(
                    json!({"count": rows.len(), "names": rows.iter().map(|p| json!(p.name)).collect::<Vec<_>>(), "tags": tags, "sums": Value::Object(sums), "pubSum": nj(pub_sum), "sample": sample}),
                )
            }
            "exactAreas" => Ok(Value::Array(s::section_rows().iter().map(|p| nj(s::exact_area(p))).collect())),
            "families" => Ok(Value::Array(s::FAMILIES.iter().map(|f| json!({"id": f.id, "source": f.source, "kind": f.kind})).collect())),
            "familyCounts" => Ok(Value::Array(
                s::FAMILIES
                    .iter()
                    .map(|f| {
                        let r = s::family_rows(f.id);
                        json!([
                            f.id,
                            r.len(),
                            r.iter().map(|p| p.name.clone()).collect::<Vec<_>>().join("|").chars().map(char::len_utf16).sum::<usize>()
                        ])
                    })
                    .collect(),
            )),
            "outlineSummary" => Ok(Value::Array(
                s::section_rows()
                    .iter()
                    .map(|p| {
                        let l = s::outline(p, 4);
                        let mut a = 0.0;
                        let mut b = 0.0;
                        for x in &l {
                            a += s::shoelace(x);
                            b += s::loop_length(x);
                        }
                        json!([l.len(), l.iter().map(Vec::len).sum::<usize>(), nj(a), nj(b)])
                    })
                    .collect(),
            )),
            "outlineTotals" => Ok(totals(a["seg"].as_u64().unwrap_or(0) as usize)),
            "outline" => Ok(shape_of(a["name"].as_str().unwrap_or(""))
                .map_or(Value::Null, |p| loops_json(&s::outline(&p, a["seg"].as_u64().unwrap_or(0) as usize)))),
            "outlinePlate" => {
                let p = s::Shape { kind: "PL".into(), b: Some(100.0), t: Some(10.0), ..s::Shape::default() };
                Ok(loops_json(&s::outline(&p, 4)))
            }
            "outlineOther" => Ok(loops_json(&s::outline(&s::Shape { kind: "X".into(), ..s::Shape::default() }, 4))),
            "exactAreaOther" => {
                let p = s::Shape { kind: "PL".into(), b: Some(100.0), t: Some(10.0), ..s::Shape::default() };
                Ok(json!([s::exact_area(&p), s::exact_area(&s::Shape { kind: "X".into(), ..s::Shape::default() })]))
            }
            "findSection" => Ok(s::find_section(a["name"].as_str().unwrap_or("")).map_or(Value::Null, rec)),
            "memberSection" => {
                let names = [
                    "W12X26",
                    "w12x26",
                    " W12x26 ",
                    "HSS2X2X1/4",
                    "hss2x2x1/4",
                    "HSS2x2x1/4",
                    "IPE200",
                    "ipe 200",
                    "UPN200",
                    "",
                    " ",
                    "nope",
                    "W",
                    "W12X26X",
                    "Pipe4STD",
                    "PIPE4STD",
                    "305x165x40 UB",
                    "305x165x40UB",
                    "UB305x165x40",
                    "UB 305 x 165 x 40",
                    "UB305X165X40",
                    "UB305x165x40.0",
                    "203x203x46 UC",
                    "UC203x203x46",
                    "PFC200x75x23",
                    "200x75x23 PFC",
                    "L100x100x10",
                    "L 100 x 100 x 10",
                    "L100x100x10.0",
                    "L100x75x8",
                    "L100x75x8.0",
                    "L150x90x10",
                    "EA100x100x10",
                    "UEA150x90x10",
                    "100x100x10 EA",
                    "150x90x10 UEA",
                    "SHS100x5",
                    "SHS100x5.0",
                    "shs100x5",
                    "SHS 100 x 5",
                    "SHS100x100x5",
                    "SHS100x100x5.0",
                    "CFSHS100x5",
                    "CFSHS100x100x5",
                    "HFSHS100x5",
                    "HFRHS200x100x8",
                    "RHS200x100x8",
                    "RHS200x100x8.0",
                    "HFRHS200x100x8.0",
                    "CHS60.3x5",
                    "CHS60.3x5.0",
                    "HFCHS60.3x5",
                    "CFCHS60.3x3",
                    "60.3x5 CHS",
                    "CFRHS200x100x8",
                    "CFRHS200x100x8.0",
                    "100x100x5 SHS",
                    "100\u{d7}100\u{d7}5 SHS",
                    "SHS100*5",
                    "SHS100x",
                    "SHSx5",
                    "L100x100",
                    "LXX",
                    "L1x1x",
                    "UB",
                    "UB1",
                    "1UB",
                    "XUB1",
                    "\u{feff}W12X26",
                    "\u{a0}W12X26\u{a0}",
                    "W12X26\u{2028}",
                    "W12X26\u{85}",
                    "Ä",
                    "ß",
                    "ǆ",
                ];
                Ok(Value::Array(names.iter().map(|n| w::member_section(n).map_or(Value::Null, |m| sec_json(&m))).collect()))
            }
            "displayName" => Ok(json!(s::display_name(a["n"].as_str().unwrap_or("")))),
            "slotSizes" => Ok(Value::Array(sl::slot_sizes().iter().map(row_json).collect())),
            "slotText" => Ok(Value::Array(
                sl::slot_sizes()
                    .iter()
                    .map(|r| {
                        let hw = sl::slot_hardware(r).map_or(Value::Null, |h| json!({"screw": h.screw, "hole": h.hole}));
                        let cen: serde_json::Map<String, Value> =
                            sl::slot_centres(r).iter().map(|(k, v)| ((*k).to_string(), json!(v))).collect();
                        json!([
                            sl::slot_size_text(r),
                            hw,
                            Value::Object(cen),
                            nj(sl::slot_area(r, 4.0, false)),
                            nj(sl::slot_area(r, 8.0, false)),
                            nj(sl::slot_area(r, 4.0, true)),
                            sl::is_slot(&r.name),
                            sl::find_slot(&r.name).is_some()
                        ])
                    })
                    .collect(),
            )),
            "slotOutline" => {
                let r = sl::find_slot(a["name"].as_str().unwrap_or(""));
                Ok(r.map_or(Value::Null, |r| {
                    loops_json(&sl::slot_outline(r, a["seg"].as_f64().unwrap_or(f64::NAN), a["solid"].as_bool().unwrap_or(false)))
                }))
            }
            "isSlot" => Ok(Value::Array(
                ["SL30X30", "sl30x30", "SL30X31", "", "SL20X40", "SL45X90", "SLOT"]
                    .iter()
                    .map(|n| json!([sl::is_slot(n), sl::find_slot(n).map(|r| r.name.clone())]))
                    .collect(),
            )),
            "families2" => {
                let f = w::member_families();
                let n: Vec<usize> = f.iter().map(|id| w::member_family_rows(id).len()).collect();
                Ok(json!([f, n]))
            }
            "familyRows" => Ok(Value::Array(
                ["SLOT", "W", "HSS", "nope", "UB", "CFCHS"]
                    .iter()
                    .map(|id| Value::Array(w::member_family_rows(id).iter().map(|m| json!(m.name())).collect()))
                    .collect(),
            )),
            "memberDisplay" => {
                let names = ["SL30X60", "SL20X20", "W12X26", "HSS2X2X1/4", "nope", "UB305x165x40", "SHS100x5", ""];
                let _ = names;
                // the JS list: every name of the findSection list (the found section's own name) then two slotted sizes
                Ok(Value::Null)
            }
            "cwKeys" => Ok(Value::Array(cw::WELD_CORNER_EN.iter().map(|(k, _)| json!(k)).collect())),
            "cw" => {
                let vars: Vec<(&str, F)> = vec![
                    ("n", F::N(3.0)),
                    ("a", "A".into()),
                    ("b", "B".into()),
                    ("len", F::N(12.5)),
                    ("gap", F::N(1.5)),
                    ("v", F::N(2.0)),
                    ("list", "1, 2, 3".into()),
                    ("names", "x, y".into()),
                    ("sketch", "S".into()),
                    ("line", "L".into()),
                    ("corner", "C".into()),
                ];
                Ok(json!(cw::cw(a["k"].as_str().unwrap_or(""), &vars)))
            }
            "cwPlural" => {
                let n = if a["n"].is_string() {
                    F::S(a["n"].as_str().unwrap_or("").to_string())
                } else {
                    F::N(a["n"].as_f64().unwrap_or(f64::NAN))
                };
                Ok(json!(cw::cw("mw1727.applied", &[("n", n)])))
            }
            "cwUnknown" => Ok(json!([
                cw::cw("no.such.key", &[]),
                cw::cw("mw1727.corner", &[]),
                cw::cw("mw1727.corner", &[("n", F::N(1.0)), ("a", F::N(2.0))])
            ])),
            other => Err(format!("unknown op {other}")),
        };
        if op == "memberDisplay" {
            // checked below, against the names the JS listed
            continue;
        }
        compare(i, op, &c["out"], got, &mut bad, &mut missing);
    }
    // memberDisplay: the JS answered [name, display] for each name of its list
    let md = cases.iter().find(|c| c["op"] == "memberDisplay").and_then(|c| c["out"]["ok"].as_array()).expect("memberDisplay");
    for p in md {
        let name = p[0].as_str().unwrap_or("");
        let want = p[1].as_str().unwrap_or("");
        let got = w::member_display(name);
        if want != got {
            bad.push(format!("memberDisplay({name:?}): {want:?} != {got:?}"));
        }
    }
    assert!(md.len() > 60, "{} names", md.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 100, "{} cases", cases.len());
}
