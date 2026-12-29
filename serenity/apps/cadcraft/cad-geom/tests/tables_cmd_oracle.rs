//! tables_cmd.rs (CadCraft 0.17.0 tables-cmd.js, and `cleanStyles` / `cleanLinks` of tables-file.js) against the JavaScript.
//! `tests/data/tables_cmd_oracle.json`: `node tcm_oracle.mjs` runs the real tables-cmd.js (the file's own source with an export
//! line appended, so its private helpers can be called; its TABLEPASTE command is run through commands.js with a scripted
//! pointer and clipboard) on the real Doc: table styles and links of a drawing, text to rows, the cells copied from a table and
//! pasted into another, the cell a double-click means, the next cell, file and link names, and the tables that follow an edited
//! style. The JavaScript's messages are the catalog keys (its `t` gives the key back), which the Rust functions' results map to.
//! The keep-sizes setting is browser storage, off in node; a long text of the cases is made here from the same recipe.
mod h3common;
use cc_cad::doc::Doc;
use cc_cad_geom::tables::{self, Range, clean_style, clean_table};
use cc_cad_geom::tables_cmd::*;
use cc_cad_geom::tables_doc::{add_table, find_table, tables_of};
use cc_geom::P2;
use h3common::same;
use serde_json::{Map, Value, json};

fn norm(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), norm(x))).collect::<Map<_, _>>()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        other => other.clone(),
    }
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn doc_of(meta: &Value, th: &Value) -> Doc {
    let mut d = Doc::new();
    d.load(&json!({ "meta": meta }));
    if let Some(h) = th.as_f64() {
        d.current.text_height = h;
    }
    d
}
fn with_tables(recs: &Value, meta: &Value) -> Doc {
    let mut d = doc_of(meta, &Value::Null);
    for (n, x, y, rot) in [("plain", 0.0, 0.0, 0.0), ("merged", 100.0, 0.0, 0.0), ("small", 0.0, 100.0, 0.5)] {
        add_table(&mut d, &recs[n], P2 { x, y }, rot, None, "TABLE").unwrap();
    }
    d
}
fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(o) if o.contains_key("big") => {
            (0..300).map(|i| (0..150).map(|j| format!("{i}x{j}")).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n")
        }
        Value::Object(_) => format!("a\tb{}", "x".repeat(2_000_001)),
        _ => String::new(),
    }
}
fn styles_v(v: &[tables::Style]) -> Value {
    Value::Array(v.iter().map(tables::Style::to_value).collect())
}
fn rg(v: &Value) -> Range {
    let g = |i: usize| v[i].as_i64().unwrap();
    Range { r0: g(0), c0: g(1), r1: g(2), c1: g(3) }
}

#[test]
fn tables_cmd_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/tables_cmd_oracle.json")).unwrap();
    let recs = &d["recs"];
    let mut seen = std::collections::BTreeSet::new();
    // the cells last copied are module state in the JavaScript: a copy that fails leaves the earlier one
    let mut clip: Option<CellClip> = None;
    for (n, c) in d["cases"].as_array().unwrap().iter().enumerate() {
        let op = c["op"].as_str().unwrap();
        seen.insert(op.to_string());
        let a = &c["args"];
        let want = &c["out"];
        let tag = format!("case {n} {op} {a}");
        let got: Value = match op {
            "cleanStyles" => styles_v(&clean_styles(Some(&a["v"]))),
            "cleanLinks" => Value::Array(clean_links(Some(&a["v"])).iter().map(Link::to_value).collect()),
            "tableStyles" => styles_v(&table_styles(&doc_of(&a["meta"], &a["th"]))),
            "currentTableStyle" => current_table_style(&doc_of(&a["meta"], &a["th"])).to_value(),
            "findStyle" => {
                let name = match &a["name"] {
                    Value::Null => String::new(),
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                find_style(&doc_of(&a["meta"], &a["th"]), &name).map_or(Value::Null, |s| s.to_value())
            }
            "saveStyle" => {
                let mut dd = doc_of(&a["meta"], &Value::Null);
                let r = save_style(&mut dd, &a["style"], a["current"] == json!(true)).unwrap();
                json!({ "r": r.to_value(), "tableStyles": dd.meta.get("tableStyles").cloned().unwrap_or(Value::Null), "tableStyle": dd.meta.get("tableStyle").cloned().unwrap_or(Value::Null) })
            }
            "rowsFromText" => {
                let (rows, msgs) = match rows_from_text(&text_of(&a["text"])) {
                    Ok(r) => (Some(r), vec![]),
                    Err(RowsErr::Empty) => (None, vec!["tables.paste.empty"]),
                    Err(RowsErr::TooBig) => (None, vec!["tables.toobig"]),
                };
                let rows_v = match rows {
                    Some(r) if r.len() > 20 => {
                        json!({ "n": r.len(), "w": r.iter().map(Vec::len).max(), "first": r.first(), "last": r.last() })
                    }
                    Some(r) => json!(r),
                    None => Value::Null,
                };
                json!({ "rows": rows_v, "msgs": msgs })
            }
            "tablesLooksLikeCells" => json!(tables_looks_like_cells(&text_of(&a["text"]))),
            "tableFromText" => {
                let mut dd = doc_of(&a["meta"], &a["th"]);
                let typed = text_of(&a["text"]);
                if js_blank(&typed) {
                    json!({ "msgs": [], "rec": null, "at": null })
                } else {
                    let mut msgs = vec![];
                    let mut out = json!({ "rec": null, "at": null });
                    match rows_from_text(&typed) {
                        Err(RowsErr::Empty) => msgs.push("tables.paste.empty"),
                        Err(RowsErr::TooBig) => msgs.push("tables.toobig"),
                        Ok(rows) => {
                            let st = current_table_style(&dd);
                            match table_from_rows_in(&rows, &st, None) {
                                None => msgs.push("tables.toobig"),
                                Some(rec) => {
                                    match add_table(&mut dd, &rec.to_value(), P2 { x: 5.0, y: 7.0 }, 0.0, None, "TABLE").unwrap() {
                                        None => msgs.push("tables.toobig"),
                                        Some(_) => {
                                            msgs.push("tables.table.made");
                                            let tb = tables_of(&dd);
                                            out = json!({ "rec": tb.first().map(|t| t.rec.to_value()), "at": tb.first().map(|t| json!([5, 7, t.ent.layer])) });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    out["msgs"] = json!(msgs);
                    out
                }
            }
            "tablesCopy" => {
                let dd = with_tables(recs, &json!({}));
                let id = a["table"].as_u64().unwrap();
                let got = tables_copy(&dd, id, rg(&a["rg"]), &mut clip);
                // `clip(got && got.text)`: a failed copy asks with no text, which any clip answers
                let t = got.as_ref().map(|g| g.0.clone());
                json!({
                    "got": got.map(|(text, r)| json!({ "text": text, "range": { "r0": r.r0, "c0": r.c0, "r1": r.r1, "c1": r.c1 } })),
                    "clipNone": tables_cell_clip(&clip, None).is_some(),
                    "clipSame": tables_cell_clip(&clip, t.as_deref()).is_some(),
                    "clipCrlf": tables_cell_clip(&clip, t.as_deref().map(|s| s.replace('\n', "\r\n")).as_deref()).is_some(),
                    "clipOther": tables_cell_clip(&clip, Some("zzz")).is_some(),
                })
            }
            "pasteCells" => {
                let src = with_tables(recs, &json!({}));
                let mut clip2 = None;
                tables_copy(&src, a["table"].as_u64().unwrap(), rg(&a["rg"]), &mut clip2).unwrap();
                let block = clip2.unwrap().block;
                let mut dd = with_tables(recs, &json!({}));
                let id = a["target"].as_u64().unwrap();
                let (r, cc) = (a["at"][0].as_u64().unwrap() as usize, a["at"][1].as_u64().unwrap() as usize);
                let p = paste_cells(&mut dd, id, r, cc, &block, false).unwrap();
                let (ok, msgs): (bool, Vec<&str>) = match p {
                    Pasted::NoTable => (false, vec![]),
                    Pasted::Refused { why, .. } => (
                        false,
                        vec![match why {
                            tables::PasteWhy::Merge => "tables.paste.cutsmerge",
                            tables::PasteWhy::Size => "tables.toobig",
                            tables::PasteWhy::Out => "tables.edit.refused",
                        }],
                    ),
                    Pasted::TooBig => (false, vec!["tables.toobig"]),
                    Pasted::Done { grew, .. } => (true, vec![if grew { "tables.paste.cells.grew" } else { "tables.paste.cells.done" }]),
                };
                json!({ "ok": ok, "msgs": msgs.iter().map(|m| json!([m, null])).collect::<Vec<_>>(), "rec": find_table(&dd, id).map(|t| t.rec.to_value()) })
            }
            "nextCell" => match clean_table(&recs[a["name"].as_str().unwrap_or("none")]) {
                Some(rec) => {
                    next_cell(&rec, a["r"].as_u64().unwrap() as usize, a["c"].as_u64().unwrap() as usize, a["move"] == json!("left"))
                        .map_or(Value::Null, |(r, cc)| json!({ "id": 7, "r": r, "c": cc }))
                }
                None => Value::Null,
            },
            "anchorCell" => {
                let rec = clean_table(&recs[a["name"].as_str().unwrap()]).unwrap();
                let (r, cc) = anchor_cell(&rec, a["r"].as_u64().unwrap() as usize, a["c"].as_u64().unwrap() as usize);
                json!({ "r": r, "c": cc })
            }
            "tablesDoubleClick" => {
                let mut dd = with_tables(recs, &json!({}));
                if a.get("locked").is_some() {
                    let mut patch = cc_cad::Obj::new();
                    patch.insert("locked".into(), json!(true));
                    dd.change("LY", |x| x.set_layer("0", &patch, false)).unwrap();
                }
                let p = P2 { x: a["p"][0].as_f64().unwrap(), y: a["p"][1].as_f64().unwrap() };
                let e = match &a["e"] {
                    Value::Null => None,
                    Value::String(_) => dd.get_in(0, 4).cloned().or_else(|| {
                        Some(cc_cad::entity::Entity::from_value(
                            &json!({ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1 }),
                        ))
                    }),
                    n => dd.get_in(0, n.as_u64().unwrap()).cloned(),
                };
                json!(tables_double_click(&dd, e.as_ref(), p).map(|x| x.0))
            }
            "csvFileName" => {
                let name = if a["undef"] == json!(true) { None } else { Some(&a["name"]) };
                json!(csv_file_name(name, a["stem"].as_str().unwrap()))
            }
            "fmtL" => json!(fmt_l(&doc_of(&a["meta"], &Value::Null), num(&a["v"]))),
            "freeLinkName" => json!(free_link_name(&doc_of(&json!({ "dataLinks": a["links"] }), &Value::Null), a["file"].as_str())),
            "linkedTables" => {
                let dd = with_tables(recs, &json!({ "dataLinks": [{ "name": "Parts", "file": "p.csv" }, { "name": "other" }] }));
                json!(
                    linked_tables(&dd, a["name"].as_str().unwrap())
                        .iter()
                        .map(|x| json!({ "id": x.ent.id, "link": x.rec.link }))
                        .collect::<Vec<_>>()
                )
            }
            "linksOf" => {
                let dd = with_tables(recs, &json!({ "dataLinks": [{ "name": "Parts", "file": "p.csv" }, { "name": "other" }] }));
                Value::Array(links_of(&dd).iter().map(Link::to_value).collect())
            }
            "restyleTables" => {
                let mut dd = with_tables(recs, &json!({}));
                let st = clean_style(Some(&a["style"]), 2.5);
                let k = restyle_tables(&mut dd, &st).unwrap();
                json!({ "n": k, "tables": tables_of(&dd).iter().map(|x| json!({ "id": x.ent.id, "style": x.rec.style.to_value(), "cells": x.rec.cells.len(), "rows": x.rec.rows, "cols": x.rec.cols })).collect::<Vec<_>>() })
            }
            other => panic!("{tag}: unknown op {other}"),
        };
        same(&norm(&got), &norm(want), &tag);
    }
    assert!(seen.len() >= 18, "{seen:?}");
}
fn js_blank(s: &str) -> bool {
    cc_cad::js::trim(s).is_empty()
}
