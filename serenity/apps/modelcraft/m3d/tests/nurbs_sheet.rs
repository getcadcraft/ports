//! JS-oracle test for `cc_m3d::nurbs_sheet` (nurbs/sheet.js of the 0.17.0 tree, run under Node): `sheet_of` (oriented and not,
//! on flat, bent, trimmed, apart, flipped, box, cylinder, sphere and cone faces), `joined_to`, `boundary_gap`, `is_open_at`,
//! `open_stretches`, `open_edges`, `mark_open`, `edge_groups`. Expected values are Node output (`data/nurbs_sheet_oracle.json`),
//! made with
//!   node oracle_sheet.mjs > tests/data/nurbs_sheet_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_doc::ShellRec;
use cc_m3d::nurbs_sheet::*;
use cc_m3d::nurbs_trim::Trim;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_sheet_oracle.json");

fn lp(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn items(v: &Value) -> Vec<SheetItem> {
    list(v)
        .iter()
        .map(|i| SheetItem {
            surface: surf(&i["surface"]),
            trim: if i["trim"].is_null() {
                None
            } else {
                Some(Trim {
                    outer: if i["trim"]["outer"].is_null() { None } else { Some(lp(&i["trim"]["outer"])) },
                    holes: list(&i["trim"]["holes"]).iter().map(lp).collect(),
                })
            },
            name: i["name"].as_str().unwrap_or("").to_string(),
            id: i["id"].as_str().unwrap_or("").to_string(),
            open_at: None,
        })
        .collect()
}
fn piece(p: &Piece) -> Value {
    match p {
        Piece::Edge(e) => json!({ "edge": e }),
        Piece::Loop { k, pts } => json!({ "loop": k, "pts": pts }),
    }
}
fn out_json(r: &Result<SheetOut, cc_m3d::nurbs_trim::Fail>) -> Value {
    match r {
        Err(e) => {
            json!({ "err": e.code, "vars": e.vars.iter().map(|(k, v)| (k.to_string(), match v { cc_m3d::nurbs_trim::FailVar::Text(t) => json!(t), _ => Value::Null })).collect::<serde_json::Map<String, Value>>() })
        }
        Ok(s) => json!({ "ok": {
            "flip": s.flip,
            "neighbours": s.neighbours.iter().map(|l| l.iter().map(|n| json!({ "face": n.face, "angle": n.angle, "sense": n.sense })).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "shared": s.shared.iter().map(|e| json!({ "a": e.a, "b": e.b, "piece": piece(&e.piece), "t0": e.t0, "t1": e.t1, "whole": e.whole, "angle": e.angle, "sense": e.sense })).collect::<Vec<_>>(),
            "runs": s.runs.iter().map(|e| json!({ "face": e.face, "piece": piece(&e.piece), "t0": e.t0, "t1": e.t1, "whole": e.whole })).collect::<Vec<_>>(),
            "angle": s.angle,
            "connected": if s.flip.is_some() { json!(s.connected) } else { Value::Null },
        } }),
    }
}
fn summary(pts: &[[f64; 3]]) -> Value {
    json!({ "n": pts.len(), "first": pts[0], "last": pts[pts.len() - 1] })
}

#[test]
fn sheet_of_matches_js() {
    let w = parse(ORACLE);
    let sets = &w["sets"];
    let mut n = 0;
    for (k, want) in w["sheet"].as_object().cloned().unwrap_or_default() {
        let (name, free) = match k.strip_suffix(":free") {
            Some(x) => (x.to_string(), true),
            None => (k.clone(), false),
        };
        let name = if name == "two:tol" { "two".to_string() } else { name };
        let tol = if k == "two:tol" { 0.5 } else { 0.05 };
        let its = items(&sets[name.as_str()]);
        let got = sheet_of(&its, &SheetOpts { tol, orient: !free });
        same(&format!("sheetOf {k}"), &out_json(&got), &want);
        n += 1;
    }
    assert!(n >= 25);
}

#[test]
fn joined_gap_groups_match_js() {
    let w = parse(ORACLE);
    let sets = &w["sets"];
    for (k, want) in w["join"].as_object().cloned().unwrap_or_default() {
        let (its, got) = match k.as_str() {
            "skip" => {
                let its = items(&sets["three"]);
                let r = joined_to(&its, 0, &JoinOpts { skip: [1usize].into_iter().collect(), ..Default::default() });
                (its, vec![r])
            }
            "groups" => {
                let its = items(&sets["apart"]);
                let r = joined_to(&its, 0, &JoinOpts { groups: vec![vec![0, 1]], ..Default::default() });
                (its, vec![r])
            }
            _ => {
                let its = items(&sets[k.as_str()]);
                let r = (0..its.len()).map(|i| joined_to(&its, i, &JoinOpts::default())).collect();
                (its, r)
            }
        };
        let _ = its;
        let flat = if k == "skip" || k == "groups" { json!(got[0]) } else { json!(got) };
        same(&format!("joinedTo {k}"), &flat, &want);
    }
    for (k, want) in w["gap"].as_object().cloned().unwrap_or_default() {
        if k == "among" {
            let its = items(&sets["three"]);
            same("gap among", &json!(boundary_gap(&its, 0, Some(&[2]))), &want);
            continue;
        }
        let its = items(&sets[k.as_str()]);
        let got: Vec<Value> = (0..its.len())
            .map(|i| {
                let g = boundary_gap(&its, i, None);
                if g.is_finite() { json!(g) } else { json!("Infinity") }
            })
            .collect();
        same(&format!("gap {k}"), &Value::Array(got), &want);
    }
    for (k, want) in w["groups"].as_object().cloned().unwrap_or_default() {
        let its = items(&sets[k.as_str()]);
        let got = match edge_groups(&its, 0.05) {
            Ok(g) => json!({ "ok": g }),
            Err(e) => json!({ "err": e.code }),
        };
        same(&format!("edgeGroups {k}"), &got, &want);
    }
}

#[test]
fn open_edges_match_js() {
    let w = parse(ORACLE);
    let sets = &w["sets"];
    let o = &w["open"];
    let item = |pts: Option<Vec<[f64; 3]>>| {
        let mut it = items(&json!([{ "surface": sets["two"][0]["surface"], "trim": null, "name": "", "id": "a" }])).remove(0);
        it.open_at = pts.map(|p| vec![("b".to_string(), p)]);
        it
    };
    let line = vec![[10.0, 0.0, 0.0], [10.0, 10.0, 0.0]];
    let got = [
        is_open_at(&item(Some(line.clone())), "b", [10.0, 5.0, 0.0], 0.05),
        is_open_at(&item(Some(line.clone())), "b", [10.0, 5.0, 1.0], 0.05),
        is_open_at(&item(Some(line.clone())), "c", [10.0, 5.0, 0.0], 0.05),
        is_open_at(&item(None), "b", [0.0, 0.0, 0.0], 0.05),
    ];
    same("isOpenAt", &json!(got), &o["isOpenAt"]);
    for (k, want) in o["stretches"].as_object().cloned().unwrap_or_default() {
        let src = match k.as_str() {
            "bent" => items(&sets["bent"]),
            "box" => items(&sets["box"]),
            "cyl01" => items(&sets["cyl"]),
            _ => items(&sets["two"]),
        };
        let (a, b) = if k == "box" { (0, 2) } else { (0, 1) };
        let got = match open_stretches(&src[a], &src[b], 0.05) {
            Ok(l) => {
                json!({ "ok": l.iter().map(|p| json!({ "n": p.len(), "first": p[0], "last": p[p.len() - 1], "sum": p.iter().map(|q| q[0] + 2.0 * q[1] + 3.0 * q[2]).sum::<f64>() })).collect::<Vec<_>>() })
            }
            Err(e) => json!({ "err": e.code }),
        };
        same(&format!("openStretches {k}"), &got, &want);
    }
    let shell = |v: &Value| ShellRec {
        id: v["id"].as_str().unwrap_or("").to_string(),
        name: String::new(),
        faces: list(&v["faces"]).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect(),
        closed: false,
        tol: None,
        open: list(&v["open"])
            .iter()
            .map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string(), p[2].as_i64()))
            .collect(),
    };
    let two = items(&sets["two"]);
    let shells: Vec<ShellRec> = list(&o["shells"]).iter().map(shell).collect();
    let got: Vec<Value> = shells
        .iter()
        .map(|h| {
            Value::Array(
                open_edges(&two, std::slice::from_ref(h), 0.05)
                    .iter()
                    .map(|e| json!({ "sheet": e.sheet, "a": e.a, "b": e.b, "k": e.k, "pts": summary(&e.pts) }))
                    .collect(),
            )
        })
        .collect();
    same("openEdges", &Value::Array(got), &o["edges"]);
    let marked = mark_open(&two, &shells[..1], 0.05, None);
    let got: Vec<Value> = marked
        .iter()
        .map(|it| {
            it.open_at.as_ref().map_or(Value::Null, |l| {
                Value::Array(l.iter().map(|(id, p)| json!({ "id": id, "n": p.len(), "first": p[0], "last": p[p.len() - 1] })).collect())
            })
        })
        .collect();
    same("markOpen", &Value::Array(got), &o["mark"]);
    let same_list = mark_open(&two, &shells[1..2], 0.05, None);
    assert_eq!(o["markSame"].as_bool(), Some(same_list.iter().all(|i| i.open_at.is_none())));
    // a sheet with an edge held open
    let three = items(&sets["three"]);
    let sh = ShellRec {
        id: "h".into(),
        name: String::new(),
        faces: vec!["a".into(), "b".into(), "c".into()],
        closed: false,
        tol: None,
        open: vec![("a".into(), "b".into(), None)],
    };
    let opened = mark_open(&three, std::slice::from_ref(&sh), 0.05, None);
    same("opened sheet", &out_json(&sheet_of(&opened, &SheetOpts { tol: 0.05, orient: false })), &o["openedSheet"]);
    let g = match edge_groups(&opened, 0.05) {
        Ok(g) => json!({ "ok": g }),
        Err(e) => json!({ "err": e.code }),
    };
    same("opened groups", &g, &o["openedGroups"]);
    let oi: Vec<Value> = opened
        .iter()
        .map(|it| {
            it.open_at.as_ref().map_or(Value::Null, |l| Value::Array(l.iter().map(|(id, p)| json!({ "id": id, "pts": p })).collect()))
        })
        .collect();
    same("opened items", &Value::Array(oi), &o["openedItems"]);
}
