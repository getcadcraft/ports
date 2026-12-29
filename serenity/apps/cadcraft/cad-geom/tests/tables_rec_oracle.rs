//! tables_rec.rs (CadCraft 0.17.0 tables-cad.js on the table engine) against the JavaScript. `tests/data/tables_rec_oracle.json`:
//! `node tc_oracle.mjs`, which runs the real tables-cad.js (with a field evaluator that turns each "%<..>%" into `v<row><col>`, and
//! "boom" into an error) on five records (plain, styled, merged cells, a big one that needs pieces, a one-cell one) placed five
//! ways, the DXF groups of the earlier tables_cad test, and eleven DWG table entities with their files. The cells use only the
//! escapes `\P`, `\\`, `\{`, `\}` so that the test's plain-text conversion is mtext.js `plainOf`. sameShown is reached through
//! adoptFileTables, which keeps CadCraft's record exactly when sameShown says the file's table shows the same.
mod h3common;
use cc_cad::entity::Entity;
use cc_cad_geom::tables::{Rec, clean_table};
use cc_cad_geom::tables_rec::*;
use cc_geom::P2;
use h3common::{fl, same};
use serde_json::{Map, Value, json};

fn norm(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), norm(x))).collect::<Map<_, _>>()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        other => other.clone(),
    }
}
fn field(s: &str, r: usize, c: usize) -> Result<String, ()> {
    if s.contains("boom") {
        return Err(());
    }
    let b: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b.get(i) == Some(&'%') && b.get(i + 1) == Some(&'<') {
            let mut j = i + 2;
            while j < b.len() && b.get(j) != Some(&'>') {
                j += 1;
            }
            if b.get(j) == Some(&'>') && b.get(j + 1) == Some(&'%') {
                out.push_str(&format!("v{r}{c}"));
                i = j + 2;
                continue;
            }
        }
        out.push(b.get(i).copied().unwrap_or(' '));
        i += 1;
    }
    Ok(out)
}
fn plain(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let c = b.get(i).copied().unwrap_or(' ');
        let n = b.get(i + 1).copied();
        if c == '\\' && n == Some('P') {
            out.push('\n');
            i += 2;
        } else if c == '\\' && matches!(n, Some('\\' | '{' | '}')) {
            out.push(n.unwrap_or(' '));
            i += 2;
        } else if c == '{' || c == '}' {
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}
fn insert_of(place: &Value) -> Entity {
    let mut o = json!({ "id": 7, "type": "insert", "block": "*T1", "x": 0, "y": 0, "sx": 1, "sy": 1, "rot": 0 });
    if let (Some(m), Some(p)) = (o.as_object_mut(), place.as_object()) {
        for (k, v) in p {
            m.insert(k.clone(), v.clone());
        }
    }
    Entity::from_value(&o)
}
fn pts(p: [P2; 4]) -> Value {
    Value::Array(p.iter().map(|q| json!({"x": q.x, "y": q.y})).collect())
}

#[test]
fn tables_rec_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/tables_rec_oracle.json")).unwrap();
    let recs = d["recs"].as_object().unwrap();
    let cases = d["cases"].as_array().unwrap();
    assert!(cases.len() > 300);
    let f: &dyn Fn(&str, usize, usize) -> Result<String, ()> = &field;
    let p: &dyn Fn(&str) -> String = &plain;
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap();
        *seen.entry(op.to_string()).or_default() += 1;
        let a = &c["args"];
        let rec: Option<Rec> = c["rec"].as_str().and_then(|k| recs.get(k)).and_then(clean_table);
        let want = &c["out"];
        let tag = format!("case {n} {op} {} {a}", c["rec"]);
        let r = || rec.clone().unwrap_or_else(|| panic!("{tag}: no record"));
        let got: Value = match op {
            "tableGeo" | "tableCsv" | "tableShown" | "tableSummary" if a.get("nonTable").is_some() => Value::Null,
            "tableGeo" => table_geo(&r(), Some(f)).to_value(),
            "tableCsv" => json!(table_csv(&r(), Some(f))),
            "tableShown" => json!(table_shown(&r(), Some(f))),
            "tableSummary" => table_summary(&r()),
            "tableEntities" => {
                let rr = r();
                let pk = if a["pieces"] == json!(true) { cc_cad_geom::tables::pack(&rr) } else { None };
                let mut v = table_entities(&rr, if a.get("field").is_some() { Some(f) } else { None }, pk.as_deref());
                if pk.is_some() {
                    for x in &mut v {
                        if let Some(o) = x.as_object_mut()
                            && let Some(xd) = o.remove("xd")
                        {
                            let lens: Vec<usize> =
                                xd.as_object().map(|m| m.values().map(|i| i.as_array().map_or(0, Vec::len)).collect()).unwrap_or_default();
                            o.insert("xd".into(), json!({ "n": lens }));
                        }
                    }
                }
                Value::Array(v)
            }
            "tableEntitiesBig" => {
                let rr = r();
                let pk = cc_cad_geom::tables::pack(&rr).unwrap();
                let ents = table_entities(&rr, None, Some(&pk));
                let per: Vec<usize> = ents
                    .iter()
                    .map(|x| {
                        x.get("xd")
                            .and_then(|xd| xd.get("CADCRAFT_TABLE"))
                            .and_then(Value::as_array)
                            .map_or(0, |a| a.iter().map(|i| i[1].as_str().map_or(0, |s| s.encode_utf16().count())).sum())
                    })
                    .collect();
                let mut types = Map::new();
                for x in &ents {
                    let t = x["type"].as_str().unwrap().to_string();
                    let k = types.get(&t).and_then(Value::as_u64).unwrap_or(0) + 1;
                    types.insert(t, json!(k));
                }
                json!({ "pieces": pk.len(), "sizes": pk.iter().map(Vec::len).collect::<Vec<_>>(), "n": ents.len(), "types": types,
                        "first": ents.iter().take(3).collect::<Vec<_>>(), "per": per.iter().take(pk.len() + 2).collect::<Vec<_>>(),
                        "carry": ents.iter().filter(|x| x.get("xd").is_some()).count() })
            }
            "tableEntitiesPieces" => {
                let pk: Vec<Vec<String>> = a["pieces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect())
                    .collect();
                Value::Array(table_entities(&r(), None, Some(&pk)))
            }
            "cellAtPoint" => {
                let e = insert_of(&a["place"]);
                let q = P2 { x: fl(&a["p"][0]), y: fl(&a["p"][1]) };
                cell_at_point(&r(), &e, q, Some(f)).map_or(Value::Null, |(r, c)| json!({"r": r, "c": c}))
            }
            "cellCorners" => {
                let e = insert_of(&a["place"]);
                cell_corners(&r(), &e, fl(&a["r"]) as usize, fl(&a["c"]) as usize, Some(f)).map_or(Value::Null, pts)
            }
            "sameShown" => {
                let other = clean_table(&recs[a["other"].as_str().unwrap()]).unwrap();
                let own = r();
                json!({ "same": same_shown(&own, &other) })
            }
            "recordFromDxf" => record_from_dxf(&a["groups"], p).map_or(Value::Null, |r| r.to_value()),
            "dxfTableFields" => dxf_table_fields(&a["groups"], p).map_or(Value::Null, Value::Object),
            "recordFromDwg" => record_from_dwg(&a["e"], &a["db"], p).map_or(Value::Null, |r| r.to_value()),
            "dwgTableFields" => Value::Object(dwg_table_fields(&a["e"], &a["db"], p)),
            other => panic!("{tag}: unknown op {other}"),
        };
        same(&norm(&got), &norm(want), &tag);
    }
    assert!(seen.len() >= 13, "{seen:?}");
}
