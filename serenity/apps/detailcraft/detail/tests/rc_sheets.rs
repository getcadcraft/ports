//! JS-oracle tests for `cc_detail::rc::sheets` against app/rc/sheets.js of DetailCraft 0.17.0 under Node (the i18n module replaced by a key echo, as in the other
//! 0.17 oracles): `elementSheet` for the eight elements of the reinforcement scene (two columns, two beams, a rotated column, a slab with a mesh layer and an
//! opening, two walls) on three papers, with every mark or every third, notes, and two drawn details; `bendingSheets` for the scene's schedule and for
//! generated row sets (planar and curved rows, fittings, paging); and `barArea`, `rowVolume`, `sizeTotals`, `barViews`, `endWords`, `fitWords`.
//! A sheet is compared in brief (the oracle keeps 200 KB, not 3 MB): counts, every number and every text summed with weights by place, the flags, the first
//! six and the last three items, and all the other fields. The words come through a stand-in `w(key, vars)` = `key{name=value,…}`; a text is 0.55 h a letter
//! wide, 0.6 h in bold. The elements and their reinforcement `res` come from the oracle (the JS 0.17 `elementBars`): the Rust `element_bars` still makes the 0.16 closed tie (see the report).
//! Oracle: `node --import ./reg.mjs o_sheets.mjs data/rc_sheets_oracle.json` with DC_APP the 0.17.0 app folder.

use cc_detail::js;
use cc_detail::rc::sheets::*;
use cc_detail::rc_detail::bar_of;
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_sheets_oracle.json")).expect("oracle")
}
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{at}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in y.keys() {
                assert!(x.contains_key(k), "{at}: missing {k}");
            }
            for (k, p) in x {
                let q = y.get(k);
                assert!(q.is_some(), "{at}: extra {k}");
                if let Some(q) = q {
                    same(p, q, &format!("{at}.{k}"));
                }
            }
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// The oracle's `digest(sheet)`.
fn digest(sheet: &Value) -> Value {
    let (mut k, mut s, mut wt, mut ts, mut tk) = (0usize, 0.0, 0.0, 0.0, 0usize);
    let mut kinds = (0, 0, 0);
    let mut flags: Vec<String> = Vec::new();
    let num = |v: &Value, s: &mut f64, wt: &mut f64, k: &mut usize| {
        let x = v.as_f64().unwrap_or(f64::NAN);
        *s += x;
        *wt += x * ((*k % 13) + 1) as f64;
        *k += 1;
    };
    let items = list(&sheet["items"]);
    for it in &items {
        match it["k"].as_str().unwrap_or("") {
            "path" => {
                kinds.0 += 1;
                for p in list(&it["pts"]) {
                    for c in list(&p) {
                        num(&c, &mut s, &mut wt, &mut k);
                    }
                }
                num(&it["w"], &mut s, &mut wt, &mut k);
                let dash = it["dash"]
                    .as_array()
                    .map(|a| a.iter().map(|d| js::num_to_string(d.as_f64().unwrap_or(f64::NAN))).collect::<Vec<_>>().join("/"));
                flags.push(format!(
                    "{}{}{}",
                    if it["closed"] == json!(true) { 'c' } else { '-' },
                    if it["fill"] == json!(true) { 'f' } else { '-' },
                    dash.unwrap_or("-".into())
                ));
            }
            "text" => {
                kinds.1 += 1;
                for u in it["s"].as_str().unwrap_or("").encode_utf16() {
                    ts += f64::from(u) * ((tk % 31) + 1) as f64;
                    tk += 1;
                }
                tk += 1;
                for f in ["x", "y", "h", "rot"] {
                    num(&it[f], &mut s, &mut wt, &mut k);
                }
                flags.push(format!("{}{}", it["align"].as_str().unwrap_or(""), if it["bold"] == json!(true) { 'b' } else { '-' }));
            }
            _ => {
                kinds.2 += 1;
                num(&it["c"][0], &mut s, &mut wt, &mut k);
                num(&it["c"][1], &mut s, &mut wt, &mut k);
                num(&it["r"], &mut s, &mut wt, &mut k);
                num(&it["w"], &mut s, &mut wt, &mut k);
                flags.push(if it["fill"] == json!(true) { "f".into() } else { "-".into() });
            }
        }
    }
    let mut fh: u64 = 0;
    for f in &flags {
        for u in f.encode_utf16() {
            fh = (fh * 31 + u64::from(u)) % 1_000_003;
        }
    }
    let mut out = Map::new();
    if let Some(o) = sheet.as_object() {
        for (key, v) in o {
            if key != "items" {
                out.insert(key.clone(), v.clone());
            }
        }
    }
    out.insert("n".into(), json!(items.len()));
    out.insert("kinds".into(), json!({"path": kinds.0, "text": kinds.1, "circle": kinds.2}));
    out.insert("s".into(), json!(s));
    out.insert("wt".into(), json!(wt));
    out.insert("ts".into(), json!(ts));
    out.insert("fh".into(), json!(fh));
    out.insert("nums".into(), json!(k));
    out.insert("first".into(), json!(items.iter().take(6).collect::<Vec<_>>()));
    out.insert("last".into(), json!(items.iter().skip(items.len().saturating_sub(3)).collect::<Vec<_>>()));
    Value::Object(out)
}

fn paper(name: &str) -> Paper {
    match name {
        "A3" => Paper { w: 420.0, h: 297.0, key: "A3".into(), k: 1.0 },
        "A1" => Paper { w: 841.0, h: 594.0, key: "A1".into(), k: 2.0 },
        _ => Paper { w: 297.0, h: 210.0, key: "A4".into(), k: 0.7 },
    }
}
fn words(key: &str, vars: &[(&str, String)]) -> String {
    if vars.is_empty() {
        key.to_string()
    } else {
        format!("{key}{{{}}}", vars.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(","))
    }
}
fn width(s: &str, h: f64, bold: bool) -> f64 {
    s.encode_utf16().count() as f64 * h * if bold { 0.6 } else { 0.55 }
}
fn bar(n: &str) -> Option<Bar> {
    let b = bar_of(n);
    if b.is_null() {
        return None;
    }
    Some(Bar { db: b["db"].as_f64().unwrap_or(f64::NAN), area: b["area"].as_f64().unwrap_or(f64::NAN) })
}
fn bar_label(n: &str) -> String {
    format!("#{n}")
}
fn shape_code(s: &str) -> String {
    format!("SC-{s}")
}
fn dims(_shape: &str, d: &Value) -> [Option<f64>; 3] {
    [d["A"].as_f64(), d["B"].as_f64(), d["C"].as_f64()]
}
fn opts<'a>(
    p: &str,
    label: Option<&'a dyn Fn(&Value) -> String>,
    fittings: Vec<Value>,
    first: f64,
    total: Option<f64>,
    sub: Option<String>,
) -> Opts<'a> {
    Opts {
        paper: paper(p),
        text_width: &width,
        w: &words,
        model: "Tower".into(),
        ref_: "R-7".into(),
        date: "2026-12-29".into(),
        bar: &bar,
        bar_label: &bar_label,
        shape_code: &shape_code,
        schedule_dims: &dims,
        code_name: "ACI 318".into(),
        codes_name: "ACI".into(),
        first,
        total,
        sub,
        label,
        fittings,
        lap_arc: None,
    }
}
fn detail() -> Detail {
    Detail {
        title: "Dapped end".into(),
        lines: vec!["check ok".into(), "Vu 120 kN".into()],
        drawing: json!({ "w": 100, "h": 60, "paths": [{ "d": "M0 0 L100 0 L100 60 L0 60 Z", "k": "outline" }, { "d": "M10 10 L90 10", "k": "dim" }, { "d": "M20 20 L80 40", "k": "crack" }, { "d": "M5 5 L6 6", "k": "rebar" }],
            "circles": [{ "cx": 50, "cy": 30, "r": 2 }, { "cx": 60, "cy": 30, "r": 0.01 }], "texts": [{ "s": "A", "x": 5, "y": 5, "a": "start" }, { "s": "B", "x": 50, "y": 5, "a": "middle" }, { "s": "C", "x": 95, "y": 5, "a": "end" }] }),
    }
}

#[test]
fn element_sheets_of_the_scene() {
    let o = oracle();
    // the cleaned elements and what `elementBars` made of them in the JS (the Rust `element_bars` is not used: see the module's note)
    let elements = list(&o["elements"]);
    let results: Vec<Value> = elements.iter().map(|el| o["res"][el["id"].as_str().unwrap_or("")].clone()).collect();
    let rows = list(&o["sheets"]);
    assert_eq!(rows.len(), 48);
    let notes: Vec<String> =
        ["Cover 40", "Concrete 28 MPa", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"].iter().map(|s| s.to_string()).collect();
    let (mut with_circles, mut with_dims) = (0, 0);
    for (n, row) in rows.iter().enumerate() {
        let id = row["id"].as_str().unwrap_or("");
        let at = elements.iter().position(|e| e["id"] == json!(id)).expect("element");
        let marks: Vec<(usize, String)> = list(&row["marks"])
            .iter()
            .map(|m| (m["group"].as_u64().unwrap_or(0) as usize, m["mark"].as_str().unwrap_or("").to_string()))
            .collect();
        let item = ElementItem {
            el: &elements[at],
            res: &results[at],
            marks,
            n: 2.0,
            total: 5.0,
            notes: notes.clone(),
            details: if row["details"].as_u64() == Some(2) {
                vec![detail(), Detail { title: "Corbel".into(), ..detail() }]
            } else {
                Vec::new()
            },
        };
        let sheet = element_sheet(&item, &opts(row["paper"].as_str().unwrap_or("A3"), None, Vec::new(), 0.0, None, None));
        with_circles += usize::from(list(&sheet["items"]).iter().any(|i| i["k"] == json!("circle")));
        with_dims += list(&sheet["dims"]).len();
        same(&digest(&sheet), &row["sheet"], &format!("sheet {n}: {} {id} marks every {}", row["paper"], row["markEvery"]));
    }
    assert!(with_circles >= 40 && with_dims >= 200, "{with_circles} {with_dims}");
}

#[test]
fn bending_sheets_and_the_small_helpers() {
    let o = oracle();
    let scene_rows = list(&o["rows"]);
    let mut sets: Vec<(&str, Vec<Value>)> = vec![("scene", scene_rows.clone()), ("none", Vec::new())];
    for k in ["few", "one", "pageful", "pages", "tall"] {
        sets.push((k, list(&o["rowSets"][k])));
    }
    let fits = list(&o["fits"]);
    let rows = list(&o["bending"]);
    assert_eq!(rows.len(), 42);
    let (mut pages, mut curved) = (0, 0);
    for row in &rows {
        let name = row["name"].as_str().unwrap_or("");
        let rs = &sets.iter().find(|(k, _)| *k == name).expect("rows").1;
        let label = |r: &Value| format!("L-{}", r["mark"].as_str().unwrap_or(""));
        let lab: Option<&dyn Fn(&Value) -> String> = if row["label"] == json!(true) { Some(&label) } else { None };
        let fit = row["fit"] == json!(true);
        let op = opts(
            row["paper"].as_str().unwrap_or("A3"),
            lab,
            if fit { fits.clone() } else { Vec::new() },
            if name == "pages" { 3.0 } else { 0.0 },
            if name == "few" { Some(9.0) } else { None },
            if name == "one" { Some("Custom sub".into()) } else { None },
        );
        let got = bending_sheets(rs, &op);
        let want = list(&row["sheets"]);
        assert_eq!(got.len(), want.len(), "{name} {} {fit}: pages", row["paper"]);
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            same(&digest(g), w, &format!("bending {name} {} fit {fit} page {i}", row["paper"]));
            curved += usize::from(
                list(&g["items"])
                    .iter()
                    .any(|x| x["k"] == json!("text") && x["s"].as_str().is_some_and(|s| s.starts_with("rc.sheet.space"))),
            );
        }
        pages += got.len();
    }
    assert!(pages >= 60 && curved >= 1, "{pages} {curved}");
    // the helpers
    let h = &o["helpers"];
    for r in list(&h["barArea"]) {
        let n = r[0].as_str().unwrap_or("");
        let table: &dyn Fn(&str) -> Option<Bar> = &bar;
        let x: &dyn Fn(&str) -> Option<Bar> = &|q: &str| if q == "x" { Some(Bar { db: 1.0, area: 99.0 }) } else { None };
        same(&json!(bar_area(n, Some(table))), &r[1], &format!("barArea {n}"));
        same(&json!(bar_area(n, None)), &r[2], &format!("barArea {n} (no table)"));
        same(&json!(bar_area(n, Some(x))), &r[3], &format!("barArea {n} (typed)"));
    }
    for (i, w) in list(&h["rowVolume"]).iter().enumerate() {
        same(&json!(row_volume(&scene_rows[i], Some(&bar))), w, &format!("rowVolume {i}"));
    }
    let many = |k: usize| list(&o["rowSets"][["", "one", "few", "pageful", "pages", "tall"][k]]);
    let sets4 = [scene_rows.clone(), many(3), Vec::new(), many(2)];
    for (i, w) in list(&h["sizeTotals"]).iter().enumerate() {
        let (sizes, total) = size_totals(&sets4[i], Some(&bar));
        let one = |s: &SizeTotal| json!({"bar": s.bar, "count": s.count, "m": s.m, "v": s.v, "kg": s.kg});
        same(
            &json!({"sizes": sizes.iter().map(one).collect::<Vec<_>>(), "total": {"count": total.count, "m": total.m, "v": total.v, "kg": total.kg}}),
            w,
            &format!("sizeTotals {i}"),
        );
    }
    let lines: Vec<Vec<[f64; 3]>> = vec![
        vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]],
        vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 50.0]],
        vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [200.0, 0.0, 0.0]],
        vec![[0.0, 0.0, 5.0], [100.0, 0.0, 5.0], [100.0, 100.0, 5.0]],
        vec![[0.0, 0.0, 0.0], [0.0, 100.0, 100.0], [0.0, 200.0, 0.0], [100.0, 200.0, 0.0]],
    ];
    for (i, w) in list(&h["barViews"]).iter().enumerate() {
        let v = bar_views(&lines[i]);
        let views: Vec<Vec<[f64; 2]>> = (0..v.axes.len()).map(|a| lines[i].iter().map(|p| v.project(a, *p)).collect()).collect();
        same(&json!({"space": v.space, "views": views}), w, &format!("barViews {i}"));
    }
    let op = opts("A3", None, Vec::new(), 0.0, None, None);
    let rows_w = [
        json!({ "ends": [{ "kind": "hook", "angle": 135, "tail": 100 }, { "kind": "hook", "angle": 90 }] }),
        json!({ "ends": [{ "kind": "plain" }], "cranks": [{ "offset": 50.4, "length": 300.6, "at": 700 }] }),
        json!({}),
        json!({ "cranks": [{ "offset": 1, "length": 2, "at": 3 }, { "offset": 4, "length": 5, "at": 6 }] }),
    ];
    for (i, w) in list(&h["endWords"]).iter().enumerate() {
        assert_eq!(end_words(&rows_w[i], &op), w.as_str().unwrap_or(""), "endWords {i}");
    }
    let mut all_fits = fits.clone();
    all_fits.push(json!({ "kind": "other" }));
    for (i, w) in list(&h["fitWords"]).iter().enumerate() {
        assert_eq!(fit_words(&all_fits[i], &op), w.as_str().unwrap_or(""), "fitWords {i}");
    }
}
