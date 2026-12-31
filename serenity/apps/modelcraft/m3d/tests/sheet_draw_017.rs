//! sheet-draw.js (0.17.0) against the JS run under Node on seeded random lines, arcs (some that make no arc) and tables with words of every width: the arcs, table sizes
//! and cell boxes, cell and border picking, spreadsheet text to cells, pasting, adding and removing rows and columns, sizing, snapping, distances, picking, moving
//! (free and held to the page) and the SVG of every item at two text sizes.
//! Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_sheet_draw.mjs tests/data/sheet_draw_017_oracle.json`.

mod m4common;
use cc_m3d::sheet_draw::*;
use m4common::same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn pt(v: &Value) -> Pt {
    [num(&v[0]), num(&v[1])]
}
fn nums(v: &Value) -> Vec<f64> {
    list(v).iter().map(num).collect()
}
fn table(v: &Value) -> Table {
    Table {
        id: v["id"].as_str().unwrap_or("").to_string(),
        x: num(&v["x"]),
        y: num(&v["y"]),
        cols: nums(&v["cols"]),
        rows: nums(&v["rows"]),
        cells: list(&v["cells"]).iter().map(|r| list(r).iter().map(|c| c.as_str().unwrap_or("").to_string()).collect()).collect(),
        pen: num(&v["pen"]),
        dash: v["dash"] == true,
    }
}
fn draw(v: &Value) -> Draw {
    let id = v["id"].as_str().unwrap_or("").to_string();
    let (pen, dash) = (num(&v["pen"]), v["dash"] == true);
    match v["kind"].as_str() {
        Some("line") => Draw::Line { id, a: pt(&v["a"]), b: pt(&v["b"]), pen, dash },
        Some("arc") => Draw::Arc { id, a: pt(&v["a"]), m: pt(&v["m"]), b: pt(&v["b"]), pen, dash },
        _ => Draw::Table(table(v)),
    }
}
fn tj(t: &Table) -> Value {
    let mut o = json!({"kind": "table", "x": t.x, "y": t.y, "cols": t.cols, "rows": t.rows, "cells": t.cells, "pen": t.pen});
    if !t.id.is_empty() {
        o["id"] = json!(t.id);
    }
    if t.dash {
        o["dash"] = json!(true);
    }
    o
}
fn dj(d: &Draw) -> Value {
    match d {
        Draw::Table(t) => tj(t),
        Draw::Line { id, a, b, pen, dash } => json!({"id": id, "kind": "line", "a": a, "b": b, "pen": pen, "dash": dash}),
        Draw::Arc { id, a, m, b, pen, dash } => json!({"id": id, "kind": "arc", "a": a, "m": m, "b": b, "pen": pen, "dash": dash}),
    }
}
fn arcj(a: &Option<Arc>) -> Value {
    a.map_or(Value::Null, |a| json!({"cx": a.cx, "cy": a.cy, "r": a.r, "a0": a.a0, "sweep": a.sweep}))
}
fn bj(b: Option<Border>) -> Value {
    match b {
        Some(Border::Col(c)) => json!({"col": c}),
        Some(Border::Row(r)) => json!({"row": r}),
        None => Value::Null,
    }
}

#[test]
fn drawn_things_as_the_js_has_them() {
    let o: Value = serde_json::from_str(include_str!("data/sheet_draw_017_oracle.json")).expect("oracle");
    let items: Vec<Draw> = list(&o["items"]).iter().map(draw).collect();
    let tables: Vec<&Table> = items.iter().filter_map(|d| if let Draw::Table(t) = d { Some(t) } else { None }).collect();
    let (mut no_arc, mut squeezed) = (0, 0);

    // SVG
    for (i, (it, w)) in items.iter().zip(list(&o["svg"])).enumerate() {
        assert_eq!(item_svg(it, 2.0), w[0].as_str().unwrap_or(""), "svg {i} at 2");
        assert_eq!(item_svg(it, 3.5), w[1].as_str().unwrap_or(""), "svg {i} at 3.5");
        no_arc += usize::from(w[0] == "");
        squeezed += usize::from(w[0].as_str().is_some_and(|s| s.contains("textLength")));
    }
    assert_eq!(drawn_svg(&items[..6], 2.0), o["all"].as_str().unwrap_or(""));
    assert_eq!(drawn_svg(&[], 2.0), o["allEmpty"][0].as_str().unwrap_or("x"));
    assert!(no_arc >= 4 && squeezed >= 3, "{no_arc} {squeezed}");

    // arcs
    let arcs: Vec<&Draw> = items.iter().filter(|d| d.kind() == "arc").collect();
    for (it, w) in arcs.iter().zip(list(&o["arcs"])) {
        let Draw::Arc { a, m, b, .. } = it else { continue };
        let got = arc_of(*a, *m, *b);
        same(&arcj(&got), &w["a"], it.id());
        if let Some(g) = got {
            same(&json!([0.0, 0.25, 0.5, 1.0].map(|t| arc_point(&g, t))), &w["pts"], it.id());
            assert_eq!(arc_path(&g), w["path"].as_str().unwrap_or(""), "{}", it.id());
        }
    }

    // tables
    for (t, w) in tables.iter().zip(list(&o["sizes"])) {
        same(&json!(table_size(t)), &w["size"], &t.id);
        let rects: Vec<[f64; 4]> =
            (0..t.rows.len()).flat_map(|r| (0..t.cols.len()).map(move |c| (r, c))).map(|(r, c)| cell_rect(t, r, c)).collect();
        same(&json!(rects), &w["rects"], &t.id);
    }
    let by_id = |id: &str| tables.iter().find(|t| t.id == id).copied();
    for w in list(&o["cellAt"]) {
        let Some(t) = by_id(w[0].as_str().unwrap_or("")) else { continue };
        let got = cell_at(t, pt(&w[1])).map_or(Value::Null, |(r, c)| json!({"r": r, "c": c}));
        assert_eq!(got, w[2], "cellAt {w}");
    }
    for w in list(&o["borders"]) {
        let Some(t) = by_id(w[0].as_str().unwrap_or("")) else { continue };
        assert_eq!(bj(border_at(t, pt(&w[1]), 1.0)), w[2], "border {w}");
        assert_eq!(bj(border_at(t, pt(&w[3]), num(&w[4]))), w[5], "border wide {w}");
    }
    let parse: Vec<Value> = list(&o["parse"]);
    for w in &parse {
        assert_eq!(json!(parse_cells(w[0].as_str().unwrap_or(""))), w[1], "parse {:?}", w[0]);
    }
    let tab = by_id("t7").expect("t7");
    for w in list(&o["paste"]) {
        let block: Vec<Vec<String>> =
            list(&w["block"]).iter().map(|r| list(r).iter().map(|c| c.as_str().unwrap_or("").to_string()).collect()).collect();
        same(
            &tj(&paste_cells(tab, w["r"].as_u64().unwrap_or(0) as usize, w["c"].as_u64().unwrap_or(0) as usize, &block)),
            &w["t"],
            &format!("paste {}", w["r"]),
        );
    }
    let big_block: Vec<Vec<String>> = (0..205).map(|i| (0..33).map(|j| format!("{i},{j}")).collect()).collect();
    let big = paste_cells(&new_table(0.0, 0.0, 1, 1), 0, 0, &big_block);
    assert_eq!(
        (big.rows.len() as u64, big.cols.len() as u64),
        (o["pasteBig"]["rows"].as_u64().unwrap_or(0), o["pasteBig"]["cols"].as_u64().unwrap_or(0))
    );
    assert_eq!(big.cells.last().and_then(|r| r.last()).map(String::as_str), o["pasteBig"]["last"].as_str());
    same(
        &tj(&paste_cells(&new_table(0.0, 0.0, 2, 2), 1, 1, &[vec!["a".into(), "b".into(), "c".into()]])),
        &o["pasteBig"]["t"],
        "paste small",
    );

    let t4 = by_id("t4").expect("t4");
    for w in list(&o["edit"]) {
        let (name, at) = (w[0].as_str().unwrap_or(""), num(&w[1]));
        let got = match name {
            "insertRow" => tj(&insert_row(t4, at)),
            "removeRow" => tj(&remove_row(t4, at)),
            "insertCol" => tj(&insert_col(t4, at)),
            "removeCol" => tj(&remove_col(t4, at)),
            "removeRow1" => tj(&remove_row(&new_table(0.0, 0.0, 1, 1), at)),
            "removeCol1" => tj(&remove_col(&new_table(0.0, 0.0, 1, 1), at)),
            "fullRow" => json!({"rows": insert_row(&new_table(0.0, 0.0, 200, 30), at).rows.len()}),
            _ => json!({"cols": insert_col(&new_table(0.0, 0.0, 200, 30), at).cols.len()}),
        };
        same(&got, &w[2], &format!("{name} {at}"));
    }
    for w in list(&o["size"]) {
        let which = if let Some(c) = w["w"]["col"].as_u64() {
            Border::Col(c as usize)
        } else {
            Border::Row(w["w"]["row"].as_u64().unwrap_or(0) as usize)
        };
        same(&tj(&size_table(t4, which, num(&w["mm"]))), &w["t"], &format!("size {w}"));
    }

    // snapping and picking
    let ends = |e: Vec<Pt>| json!(e);
    same(&ends(ends_of(&items, None)), &o["ends"][0], "ends");
    same(&ends(ends_of(&items, Some("l3"))), &o["ends"][1], "ends l3");
    same(&ends(ends_of(&items, Some("t2"))), &o["ends"][2], "ends t2");
    assert_eq!(ends_of(&[], None).len(), 0);
    let mut kinds = [0, 0, 0];
    for w in list(&o["snap"]) {
        let op = &w["opt"];
        let tol = op["tol"].as_f64().unwrap_or(2.0);
        let from = if op["from"].is_null() { None } else { Some(pt(&op["from"])) };
        let items_for = if w["r"].get("kind").is_some() && op["tol"] == 0.1 { &[][..] } else { &items[..] };
        let s = snap_at(items_for, pt(&w["p"]), tol, from, op["lock"] == true, op["except"].as_str());
        same(&json!({"p": s.p, "kind": s.kind}), &w["r"], &format!("snap {w}"));
        kinds[match s.kind {
            "end" => 0,
            "angle" => 1,
            _ => 2,
        }] += 1;
    }
    assert!(kinds.iter().all(|&k| k >= 8), "{kinds:?}");
    let mut infinite = 0;
    for w in list(&o["dist"]) {
        let Some(it) = items.iter().find(|d| d.id() == w[0].as_str().unwrap_or("")) else { continue };
        let d = dist_to(it, pt(&w[1]));
        let want = &w[2]["v"];
        if want == "inf" {
            assert!(d.is_infinite(), "dist {w}");
            infinite += 1;
        } else {
            same(&json!(d), want, &format!("dist {w}"));
        }
    }
    assert!(infinite > 0);
    let mut hit = 0;
    for w in list(&o["hit"]) {
        let tol = w["tol"].as_f64().unwrap_or(1.5);
        let kinds: Vec<&str> = w["kinds"].as_array().map_or(vec!["line", "arc", "table"], |a| a.iter().filter_map(Value::as_str).collect());
        let got = hit_draw(&items, pt(&w["p"]), tol, &kinds).and_then(|i| items.get(i)).map(|d| d.id().to_string());
        assert_eq!(got.as_deref(), w["r"].as_str(), "hit {w}");
        hit += usize::from(got.is_some());
    }
    assert!(hit >= 10, "{hit}");

    // moving
    for w in list(&o["move"]) {
        let Some(it) = items.iter().find(|d| d.id() == w["id"].as_str().unwrap_or("")) else { continue };
        same(&dj(&move_drawn(it, num(&w["d"][0]), num(&w["d"][1]))), &w["r"], &format!("move {}", w["id"]));
    }
    for w in list(&o["page"]) {
        let it = if w.get("item").is_some() {
            draw(&w["item"])
        } else {
            items.iter().find(|d| d.id() == w["id"].as_str().unwrap_or("")).cloned().expect("item")
        };
        same(&dj(&move_on_page(&it, num(&w["d"][0]), num(&w["d"][1]), 297.0, 210.0)), &w["r"], &format!("page {}", w["id"]));
    }
    assert_eq!(cell_text("  a\u{1}b\u{7f} "), "a b");
}
