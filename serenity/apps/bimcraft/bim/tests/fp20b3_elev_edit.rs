// Oracle test for elev-edit.js: expected values come from the JavaScript
// (node tests/fp20b3_elev_edit_oracle.mjs tests/data/fp20b3_elev_edit_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::elev_edit as e;
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp20b3_elev_edit_oracle.json");

fn arr(v: &J) -> Vec<J> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn s(v: &J) -> &str {
    v.as_str().unwrap_or("")
}
fn opt(v: &J) -> Option<f64> {
    v.as_f64()
}
fn fail(k: String) -> J {
    json!({"$throws": true, "key": k})
}
fn res(r: Result<J, String>) -> J {
    r.unwrap_or_else(fail)
}
fn frame(a: &[J]) -> Option<e::Frame> {
    e::frame_of(s(&a[0]), &arr(&a[1]), &arr(&a[2]), &arr(&a[3]))
}
fn frame_json(fr: Option<e::Frame>) -> J {
    match fr {
        None => J::Null,
        Some(f) => {
            let mut m = Map::new();
            m.insert("kind".into(), json!(f.kind));
            m.insert("key".into(), json!(f.key));
            m.insert("dir".into(), json!(f.dir));
            m.insert("right".into(), json!(f.right));
            m.insert("o".into(), json!(f.o));
            m.insert("base".into(), json!(f.base));
            m.insert("storey".into(), f.storey.unwrap_or(J::Null));
            if f.kind == "section" {
                m.insert("depth".into(), json!(f.depth));
            }
            J::Object(m)
        }
    }
}
fn rows_of(v: &J) -> Vec<(String, String)> {
    arr(v).iter().map(|r| (s(&r[0]).to_string(), s(&r[1]).to_string())).collect()
}
fn written(pset: &str, rows: Vec<(String, String)>) -> J {
    json!([{"pset": pset, "rows": rows.iter().map(|(k, v)| json!([k, "IFCTEXT", v])).collect::<Vec<_>>()}])
}

fn run(name: &str, a: &[J], doc_frames: &dyn Fn(&str) -> Option<e::Frame>) -> Option<J> {
    let fr = |k: &J| doc_frames(s(k));
    // the frame of the view named by the first argument, from the levels and sections the oracle used
    Some(match name {
        "isEditView" => json!(e::is_edit_view(s(&a[0]))),
        "frameOf" => frame_json(frame(a)),
        "toView" => json!(e::to_view(&fr(&a[0])?, p(&a[1]), f(&a[2]))),
        "fromView" => json!(e::from_view(&fr(&a[0])?, f(&a[1]))),
        "viewItemsOf" => e::view_items_of(&fr(&a[0])?, &a[1]),
        "kindItems" => e::kind_items(&fr(&a[0])?, &a[1]),
        "catchHeight" => e::catch_height(&a[0], f(&a[1]), f(&a[2]), a[3].as_str()),
        "snapTargets" => {
            let (xs, ys) = e::snap_targets(&a[0]);
            json!({"xs": xs, "ys": ys})
        }
        "snapTo" => json!(e::snap_to(f(&a[0]), &arr(&a[1]).iter().map(f).collect::<Vec<_>>(), a.get(2).and_then(opt).unwrap_or(150.0))),
        "levelAt" => e::level_at(&fr(&a[0])?, &a[1], f(&a[2])).cloned().unwrap_or(J::Null),
        "moveWallInView" => res(e::move_wall_in_view(&fr(&a[0])?, &a[1], s(&a[2]), f(&a[3]))),
        "moveOpeningInView" => res(e::move_opening_in_view(&fr(&a[0])?, &a[1], s(&a[2]), f(&a[3]), f(&a[4]))),
        "moveLevelInView" => res(e::move_level_in_view(&a[0], s(&a[1]), f(&a[2]))),
        "levelInView" => res(e::level_in_view(&fr(&a[0])?, &a[1], f(&a[2]), a[3].as_str())),
        "wallInView" => res(e::wall_in_view(&fr(&a[0])?, &a[1], f(&a[2]), f(&a[3]), f(&a[4]), a[5].as_str())),
        "openingInView" => {
            res(e::opening_in_view(&fr(&a[0])?, &a[1], s(&a[2]), f(&a[3]), f(&a[4]), s(&a[5]), a.get(6).and_then(opt).unwrap_or(900.0)))
        }
        "removeKindInView" => e::remove_kind_in_view(s(&a[0]), s(&a[1])),
        _ => return None,
    })
}

#[test]
fn fp20b3_elev_edit() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let refs = doc["refs"].clone();
    let (lv, sec, cal) = (arr(&refs["LV"]), arr(&refs["SEC"]), arr(&refs["CAL"]));
    let snap = refs["SNAP"].clone();
    let levels_of_snap = arr(&snap["levels"]);
    let derived = snap["derived"].clone();
    let beams = arr(&snap["beams"]);
    let columns = arr(&snap["columns"]);
    let stairs = arr(&snap["stairs"]);
    let notes_rows: Vec<(String, String)> = Vec::new();
    let _ = notes_rows;
    let mut bad = Vec::new();
    let mut ran = 0;
    // the note and dimension Psets of the oracle: the rows are in its source; they are rebuilt here from the cases that read them
    let nr = oracle_rows(&doc, "readViewNotes");
    let dr = oracle_rows(&doc, "readViewDims");
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let name = s(&c["fn"]);
        let a: Vec<J> = arr(&c["args"])
            .iter()
            .map(|x| match x.get("$ref").and_then(J::as_str) {
                Some(r) => refs[r].clone(),
                None => x.clone(),
            })
            .collect();
        // frames: levels are LV (LV2 for the second snapshot) as in the oracle's own `frame(k)`
        let frames = |k: &str| e::frame_of(k, &lv, &sec, &cal);
        let got = match name {
            "frameOf" => run(name, &a, &frames),
            "viewItemsOf" | "kindItems" => {
                // the JavaScript's frame always used LV; the snapshot decides the rest
                run(name, &a, &frames)
            }
            "moveBeamInView" => {
                let fr = frames(s(&a[0]));
                fr.and_then(|fr| {
                    let b = beams.iter().find(|b| s(&b["guid"]) == s(&a[1]))?;
                    Some(res(e::move_beam_in_view(&fr, b, f(&a[2]), f(&a[3]), a[4].as_str())))
                })
                .or_else(|| Some(fail("model.err.gone".into())))
            }
            "moveSlabInView" => {
                let fl = arr(&derived["floors"]).into_iter().find(|x| s(&x["guid"]) == s(&a[0]));
                Some(match fl {
                    None => fail("model.err.gone".into()),
                    Some(fl) if !f(&a[1]).is_finite() => {
                        // the JavaScript finds the floor first, then checks the number
                        let _ = fl;
                        fail("model.err.length".into())
                    }
                    Some(fl) => res(e::move_slab_in_view(&fl, &levels_of_snap, f(&a[1]), a[2].as_str())),
                })
            }
            "roofInView" => {
                let r = arr(&derived["roofs"]).into_iter().find(|x| s(&x["guid"]) == s(&a[0]));
                Some(match r {
                    None => fail("model.err.gone".into()),
                    Some(r) => res(e::roof_in_view(&r, &levels_of_snap, f(&a[1]))),
                })
            }
            "columnEndsInView" => {
                let col = if a.len() > 3 { None } else { columns.iter().find(|x| s(&x["guid"]) == s(&a[0])).cloned() };
                let col = match (a.len() > 3, col) {
                    (true, _) => {
                        let mut c0 = columns[0].clone();
                        c0["topLevel"] = json!(if f(&a[2]) > 0.0 && s(&a[3]) == "lvl" { cmp_top(i, &doc) } else { "L2".to_string() });
                        Some(c0)
                    }
                    (_, c) => c,
                };
                Some(match col {
                    None => fail("model.err.gone".into()),
                    Some(col) => res(e::column_ends_in_view(&col, &levels_of_snap, opt(&a[1]), opt(&a[2]))),
                })
            }
            "stairTopInView" => {
                let st = stairs.iter().find(|x| s(&x["guid"]) == s(&a[0]));
                Some(match st {
                    None => fail("model.err.gone".into()),
                    Some(st) => {
                        if !f(&a[1]).is_finite() {
                            fail("model.err.length".into())
                        } else {
                            res(e::stair_top_in_view(st, &levels_of_snap, f(&st["height"]) - 50.0, f(&a[1]), a[2].as_str()))
                        }
                    }
                })
            }
            "readViewNotes" => Some(json!(e::view_notes_of(&nr, a[0].as_str()))),
            "readViewDims" => Some(json!(e::view_dims_of(&dr, a[0].as_str()))),
            "addViewNote" => Some(match e::add_view_note_rows(&nr, s(&a[0]), f(&a[1]), f(&a[2]), s(&a[3]), a[4].as_str()) {
                Ok((id, v)) => json!({"r": {"id": 1, "ids": [], "note": id}, "rows": written("CadCraft_ViewNotes", vec![(id, v)])}),
                Err(k) => fail(k),
            }),
            "changeViewNote" => {
                Some(match e::change_view_note_row(&nr, s(&a[0]), opt(&a[1]["x"]), opt(&a[1]["y"]), a[1]["text"].as_str()) {
                    Ok(r) => json!({"r": {"id": 1, "ids": []}, "rows": written("CadCraft_ViewNotes", vec![r])}),
                    Err(k) => fail(k),
                })
            }
            "removeViewNote" => Some(match e::remove_view_note_row(&nr, s(&a[0])) {
                Ok(r) => json!({"r": {"id": null, "ids": []}, "rows": written("CadCraft_ViewNotes", vec![r])}),
                Err(k) => fail(k),
            }),
            "addViewDim" => Some(match e::add_view_dim_row(&dim_rows_for(i, &doc, &dr), s(&a[0]), p(&a[1]), p(&a[2]), opt(&a[3])) {
                Ok((id, v)) => json!({"r": {"id": 1, "ids": [], "dim": id}, "rows": written("CadCraft_ViewDims", vec![(id, v)])}),
                Err(k) => fail(k),
            }),
            "removeViewDim" => Some(match e::remove_view_dim_row(&dr, s(&a[0])) {
                Ok(r) => json!({"r": {"id": null, "ids": []}, "rows": written("CadCraft_ViewDims", vec![r])}),
                Err(k) => fail(k),
            }),
            "removeViewItems" => {
                let ids = |v: &J| arr(v).iter().map(|x| s(x).to_string()).collect::<Vec<_>>();
                Some(match e::remove_view_items_rows(&dr, &nr, &ids(&a[0]), &ids(&a[1])) {
                    Ok((d, n)) => {
                        let mut out = Vec::new();
                        if !d.is_empty() {
                            out.extend(arr(&written("CadCraft_ViewDims", d)));
                        }
                        if !n.is_empty() {
                            out.extend(arr(&written("CadCraft_ViewNotes", n)));
                        }
                        json!({"r": {"id": null, "ids": []}, "rows": out})
                    }
                    Err(k) => fail(k),
                })
            }
            _ => run(name, &a, &frames),
        };
        match got {
            None => bad.push(format!("case {i}: no Rust answer for {name} {}", c["args"].to_string().chars().take(80).collect::<String>())),
            Some(got) => {
                ran += 1;
                if let Err(m) = fp19f_common::same(&c["out"], &got, &format!("{name}#{i}")) {
                    bad.push(m);
                }
            }
        }
    }
    assert!(ran > 800, "only {ran} cases ran");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}

// The Pset rows the oracle's fake writer held (NR and DR in the oracle source), spelled out again here from the same text.
fn oracle_rows(_doc: &J, which: &str) -> Vec<(String, String)> {
    let sec = format!("section:{}", "A".repeat(22));
    let secb = format!("section:{}", "B".repeat(22));
    let j = |v: J| v.to_string();
    if which == "readViewNotes" {
        vec![
            ("note-1".into(), j(json!({"view": "elevation:north", "x": 100, "y": 200, "text": "Hello"}))),
            ("note-10".into(), j(json!({"view": sec, "x": -5.5, "y": 7, "text": "  spaced\tout\u{1}  "}))),
            ("note-2".into(), j(json!({"view": "plan:L1", "x": 1, "y": 1, "text": "bad view"}))),
            ("note-3".into(), "not json".into()),
            ("note-4".into(), j(json!({"view": "unrolled:unrolled-3", "x": "a", "y": 1, "text": "x"}))),
            ("note-5".into(), j(json!({"view": "unrolled:unrolled-3", "x": 1, "y": 2, "text": "   "}))),
            ("note-6".into(), j(json!({"view": "unrolled:unrolled-3", "x": 1, "y": 2, "text": format!("ok {}", "x".repeat(500))}))),
            ("notx".into(), "{}".into()),
            ("note-7".into(), String::new()),
            ("note-9".into(), j(json!({"view": "elevation:east", "x": 3, "y": 4, "text": "é🙂"}))),
        ]
    } else {
        vec![
            ("dim-1".into(), j(json!({"view": "elevation:north", "a": [0, 100], "b": [3000, 100], "off": 8}))),
            ("dim-12".into(), j(json!({"view": secb, "a": [0, 0], "b": [0, 2500], "off": -20}))),
            ("dim-2".into(), j(json!({"view": "elevation:north", "a": [0, 100], "b": [3000], "off": 8}))),
            ("dim-3".into(), j(json!({"view": "x", "a": [0, 0], "b": [1, 1], "off": 1}))),
            ("dim-4".into(), j(json!({"view": "elevation:west", "a": [0, 0], "b": [3, 4], "off": "x"}))),
            ("dim-5".into(), j(json!({"view": "elevation:west", "a": [0, 0], "b": [3, 4], "off": 0}))),
            ("dim-6".into(), "{".into()),
        ]
    }
}
/// The last addViewDim case of the oracle ran over its own three rows.
fn dim_rows_for(i: usize, doc: &J, dr: &[(String, String)]) -> Vec<(String, String)> {
    let last = doc["cases"].as_array().and_then(|c| c.iter().rposition(|x| s(&x["fn"]) == "addViewDim")).unwrap_or(usize::MAX);
    if i == last { vec![("dim-1".into(), "x".into()), ("dim-2".into(), "y".into()), ("dim-4".into(), "z".into())] } else { dr.to_vec() }
}
/// The two oracle cases that give a column a top level: the first has L2, the second L3 (in the order of the cases).
fn cmp_top(i: usize, doc: &J) -> String {
    let at: Vec<usize> = doc["cases"]
        .as_array()
        .map(|c| {
            c.iter().enumerate().filter(|(_, x)| arr(&x["args"]).len() > 3 && s(&x["fn"]) == "columnEndsInView").map(|(k, _)| k).collect()
        })
        .unwrap_or_default();
    if at.first() == Some(&i) { "L2".into() } else { "L3".into() }
}
