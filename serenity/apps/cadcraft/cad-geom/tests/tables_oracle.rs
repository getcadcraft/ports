//! tables.rs (CadCraft 0.17.0 tables.js) against the JavaScript. `tests/data/tables_oracle.json`: `node tb_oracle.mjs` runs the real
//! tables.js on five records (plain, styled with every cell setting, circular and broken formulas, merged cells, hostile file
//! contents) and a few dozen raw inputs, over every exported function: cleaning, new tables, names and ranges, numbers and formulas,
//! fields, every edit, copy and paste of blocks, layout, text files, CSV, packing into a file, and tables other programs wrote.
//! The JavaScript's `undefined` is written as null, so a null is the same as no key. Expected values are the JavaScript's, to 13
//! significant digits (the test allows 1e-9).
mod h3common;
use cc_cad_geom::tables::*;
use h3common::{fl, same};
use serde_json::{Map, Value, json};

/// Objects without their null members, as the JavaScript's JSON of `undefined` is.
fn norm(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), norm(x))).collect::<Map<_, _>>()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        other => other.clone(),
    }
}
fn rv(r: Option<Rec>) -> Value {
    r.map_or(Value::Null, |r| r.to_value())
}
/// `s.replace(/%<[^>]*>%/g, 'v' + r + c)` and a failure for "boom".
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
    let mut out = String::new();
    let b: Vec<char> = s.chars().collect();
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
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}
fn ev_value(e: Evaluated) -> Value {
    json!({
        "text": e.text,
        "value": e.value.iter().map(|r| r.iter().map(|v| v.map_or(Value::Null, |x| json!(x))).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "errors": e.errors.iter().map(|(r, c, x)| json!({"r": r, "c": c, "error": x})).collect::<Vec<_>>(),
    })
}
fn rows_s(v: &Value) -> Vec<Vec<String>> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|r| {
                    r.as_array()
                        .map(|x| x.iter().map(|c| if c.is_null() { String::new() } else { cc_cad::js::to_js_string(c) }).collect())
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default()
}
fn i(v: &Value) -> i64 {
    fl(v) as i64
}
fn ni(v: &Value) -> i64 {
    cc_cad::js::int32(fl(v)) as i64
}
fn why_p(w: Option<PasteWhy>) -> Value {
    match w {
        None => Value::Null,
        Some(PasteWhy::Out) => json!("out"),
        Some(PasteWhy::Size) => json!("size"),
        Some(PasteWhy::Merge) => json!("merge"),
    }
}
fn kind1(v: &Value) -> Option<char> {
    let s = v.as_str()?;
    let mut it = s.chars();
    match (it.next(), it.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    }
}

#[test]
fn tables_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/tables_oracle.json")).unwrap();
    let recs = d["recs"].as_object().unwrap();
    let cases = d["cases"].as_array().unwrap();
    assert!(cases.len() > 1000);
    let fld: &dyn Fn(&str, usize, usize) -> Result<String, ()> = &field;
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap();
        let a = &c["args"];
        let raw = match &c["rec"] {
            Value::String(name) => recs.get(name).cloned().unwrap_or(Value::Null),
            other => other.clone(),
        };
        let rec = clean_table(&raw);
        let want = &c["out"];
        let tag = format!("case {n} {op} {} {a}", c["rec"].as_str().unwrap_or("raw"));
        let e_field = Eval { field: if a["field"] == json!(true) { Some(fld) } else { None }, measure: None };
        let rr = || rec.clone().unwrap_or_else(|| panic!("{tag}: no record"));
        let got: Value = match op {
            "clean" => rv(rec),
            "cleanStyle" => {
                let h = fl(a);
                let raw_style = &c["rec"];
                clean_style(if raw_style.is_null() { None } else { Some(raw_style) }, h).to_value()
            }
            "defaultStyle" => {
                let arr = a.as_array().unwrap();
                default_style(if arr[0].is_null() { None } else { Some(fl(&arr[0])) }, arr[1].as_str().unwrap()).to_value()
            }
            "newTable" => {
                let mut o = NewTable::default();
                if let Some(x) = a.get("rows") {
                    o.rows = fl(x);
                }
                if let Some(x) = a.get("cols") {
                    o.cols = fl(x);
                }
                if let Some(x) = a.get("h") {
                    o.h = fl(x);
                }
                if let Some(x) = a.get("title") {
                    o.title = x.as_bool().unwrap();
                }
                if let Some(x) = a.get("header") {
                    o.header = x.as_bool().unwrap();
                }
                o.style = a.get("style").cloned();
                o.width = a.get("width").map(fl);
                o.height = a.get("height").map(fl);
                rv(new_table(&o))
            }
            "tableFromRows" => {
                let o = &a["o"];
                let fo = FromRows {
                    h: o.get("h").map(fl),
                    header: o.get("header").and_then(Value::as_bool),
                    title: o.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                    style: o.get("style").cloned(),
                    measure: None,
                    note: o.get("note").and_then(Value::as_str).map(str::to_string),
                    link: o.get("link").and_then(Value::as_str).map(str::to_string),
                };
                rv(table_from_rows(&a["list"], &fo))
            }
            "colName" => json!(col_name(i(a) as usize)),
            "cellName" => json!(cell_name(i(&a[0]) as usize, i(&a[1]) as usize)),
            "parseCell" => {
                parse_cell(a.as_str().unwrap_or("")).filter(|_| a.is_string()).map_or(Value::Null, |(r, c)| json!({"r": r, "c": c}))
            }
            "parseRange" => parse_range(a.as_str().unwrap_or(""))
                .filter(|_| a.is_string())
                .map_or(Value::Null, |g| json!({"r0": g.r0, "c0": g.c0, "r1": g.r1, "c1": g.c1})),
            "numberOf" => number_of(a.as_str().unwrap()).map_or(Value::Null, |x| json!(x)),
            "formatValue" => {
                let arr = a.as_array().unwrap();
                json!(format_value(fl(&arr[0]), if arr[1].is_null() { None } else { Some(i(&arr[1]) as usize) }))
            }
            "evaluate" => ev_value(evaluate(&rr(), &e_field)),
            "display" if a.get("from").is_some() => {
                let t = &a["t"];
                let st = if a["styles"].is_null() { None } else { Some(&a["styles"]) };
                json!(display(&from_file_table(t, &plain, st).unwrap(), &Eval::default()))
            }
            "display" => json!(display(&rr(), &Eval::default())),
            "shiftFormula" => {
                let o = &a["o"];
                let opt = |k: &str| o.get(k).map(i);
                json!(shift_formula(a["s"].as_str().unwrap(), opt("row"), opt("col"), o.get("n").map_or(0, i)))
            }
            "moveFormula" => json!(move_formula(a["s"].as_str().unwrap(), i(&a["dr"]), i(&a["dc"]))),
            "setCell" => {
                let patch = a["patch"].as_object();
                // `{ bg: undefined }` is a patch that removes nothing the JavaScript can see: it arrives as null here and removes `bg`
                rv(set_cell(&rr(), i(&a["r"]), i(&a["c"]), a["t"].as_str(), patch))
            }
            "setCells" => rv(set_cells(&rr(), i(&a["r"]), i(&a["c"]), &rows_s(&a["rows"]), a["grow"].as_bool().unwrap())),
            "insertRows" => rv(insert_rows(&rr(), i(&a["at"]), ni(&a["n"]), kind1(&a["kind"]).unwrap_or('d'))),
            "deleteRows" => rv(delete_rows(&rr(), i(&a["at"]), ni(&a["n"]))),
            "insertCols" => rv(insert_cols(&rr(), i(&a["at"]), ni(&a["n"]))),
            "deleteCols" => rv(delete_cols(&rr(), i(&a["at"]), ni(&a["n"]))),
            "moveCols" => match move_cols(&rr(), i(&a["f"]), i(&a["t"])) {
                Ok(r) => json!({"rec": r.to_value(), "why": null}),
                Err(w) => {
                    json!({"rec": null, "why": match w { MoveWhy::Out => "out", MoveWhy::Merge => "merge", MoveWhy::Range => "range" }})
                }
            },
            "setColWidth" => rv(set_col_width(&rr(), i(&a["c"]), fl(&a["w"]))),
            "setRowHeight" => rv(set_row_height(&rr(), i(&a["r"]), fl(&a["h"]))),
            "setRowKind" => rv(kind1(&a["k"]).and_then(|k| set_row_kind(&rr(), i(&a["r"]), k))),
            "merge" => rv(merge(&rr(), i(&a["a"]), i(&a["b"]), i(&a["c"]), i(&a["d"]))),
            "unmerge" => rv(unmerge(&rr(), i(&a["r"]), i(&a["c"]))),
            "setStyle" => {
                let st = if a["st"].is_null() { json!(null) } else { a["st"].clone() };
                set_style(&rr(), &st).to_value()
            }
            "setData" => rv(set_data(&rr(), &a["rows"])),
            "wholeRange" => {
                let g = &a["rg"];
                let r = whole_range(&rr(), Range { r0: i(&g["r0"]), c0: i(&g["c0"]), r1: i(&g["r1"]), c1: i(&g["c1"]) });
                json!({"r0": r.r0, "c0": r.c0, "r1": r.r1, "c1": r.c1})
            }
            "copyBlock" => copy_block(&rr(), i(&a["a"]), i(&a["b"]), i(&a["c"]), i(&a["d"]), &Eval::default(), None)
                .map_or(Value::Null, |b| b.to_value()),
            "blockFromRows" => block_from_rows(&a["rows"]).map_or(Value::Null, |b| b.to_value()),
            "blockText" | "pasteBlockWhy" | "pasteBlock" => {
                let blk = if a.get("rows").is_some() {
                    block_from_rows(&a["rows"])
                } else {
                    copy_block(&rr(), i(&a["a"]), i(&a["b"]), i(&a["c"]), i(&a["d"]), &Eval::default(), None)
                };
                let blk = blk.unwrap_or_else(|| panic!("{tag}: no block"));
                match op {
                    "blockText" => json!(block_text(&blk)),
                    "pasteBlockWhy" => why_p(paste_block_why(&rr(), i(&a["pr"]), i(&a["pc"]), &blk)),
                    _ => rv(paste_block(&rr(), i(&a["pr"]), i(&a["pc"]), &blk, a["sizes"].as_bool().unwrap_or(false))),
                }
            }
            "clearBlock" => rv(clear_block(&rr(), i(&a["a"]), i(&a["b"]), i(&a["c"]), i(&a["d"]))),
            "layout" => {
                let r = rr();
                let shown: Option<Vec<Vec<String>>> = if a["shown"] == json!(true) {
                    Some(display(&r, &Eval::default()).into_iter().map(|row| row.into_iter().map(|s| s + "\nmore").collect()).collect())
                } else {
                    None
                };
                layout(&r, &e_field, shown.as_ref()).to_value()
            }
            "cellAt" => {
                let g = layout(&rr(), &Eval::default(), None);
                cell_at(&g, fl(&a["x"]), fl(&a["y"])).map_or(Value::Null, |(r, c)| json!({"r": r, "c": c}))
            }
            "tableRows" => json!(table_rows(&rr(), &e_field)),
            "fitColumns" => fit_columns(&rr(), &Eval::default(), a.get("min").map(fl)).to_value(),
            "toFileTable" if a.get("from").is_some() => {
                let st = if a["styles"].is_null() { None } else { Some(&a["styles"]) };
                to_file_table(&from_file_table(&a["t"], &plain, st).unwrap(), &Eval::default(), None)
            }
            "toFileTable" => to_file_table(&rr(), &e_field, None),
            "fromFileTable" => {
                let st = if a["styles"].is_null() { None } else { Some(&a["styles"]) };
                rv(from_file_table(&a["t"], &plain, st))
            }
            "pack" => {
                let (r, summary) = if a.get("rows").is_some() {
                    let rows = &a["rows"];
                    if rows == "huge" {
                        let big: Vec<Value> = (0..1999).map(|_| Value::Array(vec![json!("a"); 200])).collect();
                        (table_from_rows(&Value::Array(big), &FromRows::default()), 2)
                    } else {
                        (table_from_rows(rows, &FromRows { header: Some(true), ..FromRows::default() }), 1)
                    }
                } else {
                    (rec.clone(), 0)
                };
                let pk = r.as_ref().map(|r| (pack(r), r));
                match (summary, pk) {
                    (2, Some((p, _))) => {
                        if p.is_some() {
                            json!("packed")
                        } else {
                            Value::Null
                        }
                    }
                    (2, None) => json!("norec"),
                    (1, Some((Some(p), _))) => {
                        let flat: Vec<&String> = p.iter().flatten().collect();
                        json!({"pieces": p.len(), "counts": p.iter().map(Vec::len).collect::<Vec<_>>(),
                               "first": p[0].iter().take(3).collect::<Vec<_>>(), "last": p.last().map(|l| l.iter().rev().take(2).rev().collect::<Vec<_>>()),
                               "chars": flat.iter().map(|s| s.chars().count()).sum::<usize>()})
                    }
                    (0, Some((Some(p), _))) => json!(p),
                    _ => Value::Null,
                }
            }
            "unpack" => {
                if let Some(list) = a.get("list") {
                    let l: Vec<String> =
                        list.as_array().map(|x| x.iter().map(|s| s.as_str().unwrap().to_string()).collect()).unwrap_or_default();
                    rv(unpack(&l))
                } else {
                    let (base_rec, built) = if a.get("rows").is_some() {
                        let r = table_from_rows(&a["rows"], &FromRows { header: Some(true), ..FromRows::default() }).unwrap();
                        (r.clone(), pack(&r).unwrap())
                    } else {
                        let r = rr();
                        (r.clone(), pack(&r).unwrap())
                    };
                    let mut flat: Vec<String> = built.into_iter().flatten().collect();
                    if a["shuffle"] == json!(true) {
                        flat.reverse();
                    }
                    if a["tamper"] == json!(true)
                        && let Some(s) = flat.get_mut(1)
                    {
                        s.pop();
                        s.push('Z');
                    }
                    if a["drop"] == json!(true) {
                        flat.remove(1);
                    }
                    match unpack(&flat) {
                        Some(r) if r == base_rec => json!("roundtrip"),
                        Some(_) => json!("DIFFERENT"),
                        None => Value::Null,
                    }
                }
            }
            "parseDelimited" => {
                let text = a["text"].as_str().unwrap_or("");
                let (rows, delim) = parse_delimited(text, a["o"]["delimiter"].as_str());
                json!({"rows": rows, "delimiter": delim})
            }
            "toCsv" => {
                let o = &a["o"];
                json!(to_csv(&rows_s(&a["rows"]), o["delimiter"].as_str().unwrap_or(","), o["guard"].as_bool().unwrap_or(true)))
            }
            other => panic!("{tag}: unknown op {other}"),
        };
        same(&norm(&got), &norm(want), &tag);
    }
}
