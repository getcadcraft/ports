//! intersection-corridor.js (0.17.0) `installIntersections` and `createRuledSync` against the module run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs ix_oracle.mjs > ../data/intersection_project_oracle.json`, run from
//! `tests/oracle_js_w4_v4` (a main road, a cross road, a curved road and a flat one, five offset alignments, five curve returns, ruled
//! lines, eight intersection groups; the English catalog of the app is loaded so the notes compare as words).
mod oracle_util;
use cc_civil::intersection_project::{LineRef, RefLine, RuledSync};
use cc_civil::js::jnum;
use cc_civil::project::Project;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/intersection_project_oracle.json")).unwrap_or(Value::Null)
}
fn project(o: &Value) -> Project {
    let mut p = Project::new();
    for k in ["units", "alignments", "offsetAlignments", "curveReturns", "features"] {
        p.state[k] = o["state"][k].clone();
    }
    p
}
fn n(v: Option<f64>) -> Value {
    v.map_or(Value::Null, jnum)
}
fn ref_sum(r: Option<&LineRef>, probes: &[f64]) -> Value {
    let Some(r) = r else { return Value::Null };
    let pt: Value = if r.ok {
        Value::Array(
            probes
                .iter()
                .map(|s| {
                    let c = s.max(r.start).min(r.end);
                    let q = r.al.as_ref().and_then(|a| a.point_at(c));
                    q.map_or(Value::Null, |q| json!([jnum(q.x), jnum(q.y), jnum(q.dir)]))
                })
                .collect(),
        )
    } else {
        Value::Null
    };
    let mut sum = json!({
        "id": r.id, "name": r.name, "ok": r.ok, "errors": r.errors, "start": jnum(r.start), "end": jnum(r.end),
        "hasAl": r.al.is_some(), "hasProfile": r.profile.is_some(),
        "pvis": if r.pvi_stas.is_empty() { Value::Null } else { json!(r.pvi_stas) },
        "z": probes.iter().map(|s| n(r.z(*s))).collect::<Vec<_>>(),
        "toParent": probes.iter().map(|s| n(r.to_parent(*s))).collect::<Vec<_>>(),
        "ofParent": probes.iter().map(|s| n(r.of_parent(*s))).collect::<Vec<_>>(),
        "parentLen": r.parent_al.as_ref().map_or(Value::Null, |a| jnum(a.length)),
        "alLen": r.al.as_ref().map_or(Value::Null, |a| jnum(a.length)),
        "pt": pt,
    });
    // the JS gives only an offset alignment and a curve return a `stroke`
    if r.id.starts_with("rt") || r.id.starts_with("oa") {
        sum["stroke"] = jnum(r.stroke);
    }
    sum
}
fn pts_sum(pts: &[cc_civil::geo::P3]) -> Value {
    let list: Vec<Value> = pts.iter().map(|q| json!({ "x": jnum(q.x), "y": jnum(q.y), "z": jnum(q.z) })).collect();
    list.into()
}
fn sum_json(v: &Value) -> Value {
    let a = v.as_array().cloned().unwrap_or_default();
    let s: f64 = a
        .iter()
        .map(|q| q["x"].as_f64().unwrap_or(0.0) * 1.3 + q["y"].as_f64().unwrap_or(0.0) * 0.7 + q["z"].as_f64().unwrap_or(0.0) * 2.1)
        .sum();
    let first: Vec<Value> = a.iter().take(3).cloned().collect();
    let last: Vec<Value> = a.iter().skip(a.len().saturating_sub(2)).cloned().collect();
    json!({ "n": a.len(), "first": first, "last": last, "sum": s })
}
fn ends(v: &Value) -> Value {
    let a = v.as_array().cloned().unwrap_or_default();
    if a.len() > 40 { Value::Array(a.iter().take(20).chain(a.iter().skip(a.len() - 20)).cloned().collect()) } else { v.clone() }
}

#[test]
fn line_refs_and_curve_returns_match_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    let probes = [-10.0, 0.0, 17.5, 60.0, 100.0, 130.0, 199.0, 250.0];
    for row in o["lineRef"].as_array().cloned().unwrap_or_default() {
        let id = row["id"].as_str().unwrap_or("");
        let (a, f) = (p.line_ref(id, false), p.line_ref(id, true));
        assert_same(&row["a"], &ref_sum(a.as_ref(), &probes), &format!("lineRef {id}"));
        assert_same(&row["full"], &ref_sum(f.as_ref(), &probes), &format!("lineRef full {id}"));
    }
    let list: Vec<Value> = p
        .curve_returns()
        .iter()
        .map(|(rec, cr)| {
            let z: Vec<Value> = [cr.start, (cr.start + cr.end) / 2.0, cr.end].iter().map(|s| n(cr.z(*s))).collect();
            let mut v = json!({ "id": rec["id"], "ok": cr.ok, "errors": cr.errors, "notes": cr.notes, "length": jnum(cr.length), "start": jnum(cr.start), "end": jnum(cr.end),
                "arcs": cr.arcs.iter().map(|a| json!({ "r": a.r, "len": a.len, "delta": a.delta, "c": { "x": a.c.x, "y": a.c.y } })).collect::<Vec<_>>(),
                "side": cr.side, "auto": cr.auto, "z": z });
            if !cr.ok {
                v.as_object_mut().map(|m| m.shift_remove("auto")); // the JS result of a failed build has none
            }
            v
        })
        .collect();
    assert_same(&o["curveReturns"], &Value::Array(list), "curveReturns");
}

#[test]
fn places_points_and_crossings_match_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    for row in o["placeOn"].as_array().cloned().unwrap_or_default() {
        let (id, place) = (row["id"].as_str().unwrap_or(""), row["place"].clone());
        let r = p.line_ref(id, place.is_object());
        let v = p.place_on(r.as_ref(), &place);
        assert_same(&row["v"], &n(v), &format!("placeOn {id} {place}"));
        let q = p.point_on(id, &place).map_or(Value::Null, |(x, y, z, s)| json!({ "x": jnum(x), "y": jnum(y), "z": n(z), "sta": jnum(s) }));
        assert_same(&row["pt"], &q, &format!("pointOn {id} {place}"));
    }
    for row in o["crossingOn"].as_array().cloned().unwrap_or_default() {
        let (a, b) = (row["a"].as_str().unwrap_or(""), row["b"].as_str().unwrap_or(""));
        let near = if row["near"].is_null() { None } else { Some(row["near"].clone()) };
        let r = p.line_ref(a, false);
        let k = r.and_then(|r| p.crossing_on(&r, Some(b), near.as_ref()));
        let v = k.map_or(Value::Null, |k| json!({ "s": jnum(k.s), "t": jnum(k.t), "x": jnum(k.x), "y": jnum(k.y) }));
        assert_same(&row["k"], &v, &format!("crossingOn {a} {b}"));
    }
}

#[test]
fn ref_lines_and_line_as_feature_match_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    for row in o["refLine"].as_array().cloned().unwrap_or_default() {
        let id = row["id"].as_str().unwrap_or("");
        let c = &row["o"];
        let l =
            p.ref_line(id, c.get("from"), c.get("to"), c.get("meet").and_then(Value::as_str), c.get("flat") == Some(&Value::Bool(true)));
        let v = match l {
            None => Value::Null,
            Some(RefLine::Problem(m)) => json!({ "problem": m }),
            Some(RefLine::Line { id, name, pts, eased }) => {
                let all = pts_sum(&pts);
                let s = sum_json(&all);
                json!({ "id": id, "name": name, "eased": jnum(eased), "n": pts.len(), "pts": ends(&all), "sum": s["sum"] })
            }
        };
        assert_same(&row["L"], &v, &format!("refLine {id} {c}"));
    }
    for row in o["lineAsFeature"].as_array().cloned().unwrap_or_default() {
        let id = row["id"].as_str().unwrap_or("");
        let v = p.line_as_feature(id).map_or(Value::Null, |mut f| {
            let all = f["pts"].clone();
            f["n"] = json!(all.as_array().map_or(0, Vec::len));
            f["pts"] = ends(&all);
            f
        });
        assert_same(&row["f"], &v, &format!("lineAsFeature {id}"));
    }
}

#[test]
fn intersection_parts_match_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    p.state["features"] = o["stateAfterBoxes"]["features"].clone();
    for (g, want) in o["groups"].as_array().cloned().unwrap_or_default().iter().zip(o["ixParts"].as_array().cloned().unwrap_or_default()) {
        let r = p.ix_parts(g);
        let extra: Vec<Value> = r
            .extra
            .iter()
            .map(|e| {
                let mut e = e.clone();
                e["pts"] = sum_json(&e["pts"]);
                e
            })
            .collect();
        let v = json!({ "name": g["name"], "lines": r.lines, "edge": r.edge, "notes": r.notes, "problems": r.problems, "extra": extra });
        assert_same(&want, &v, &format!("ixParts {}", g["name"]));
    }
}

fn fixed(p: &Project, keys: &[&str]) -> Value {
    let mut m = serde_json::Map::new();
    for k in keys {
        m.insert((*k).to_string(), p.state[*k].clone());
    }
    Value::Object(m)
}

#[test]
fn sync_ruled_and_the_change_listener_match_the_javascript() {
    let o = oracle();
    let mut p = project(&o);
    p.state["alignments"][1]["pis"] = json!([{ "x": 112, "y": -100 }, { "x": 112, "y": 100 }]);
    let ch = p.sync_ruled();
    assert_same(&o["sync1"]["changed"], &json!(ch), "sync1 changed");
    assert_same(&o["sync1"]["offsetAlignments"], &p.state["offsetAlignments"], "sync1 offsetAlignments");
    assert_same(&o["sync1"]["features"], &p.state["features"], "sync1 features");
    p.state["alignments"][0]["pvis"] = json!([{ "sta": 0, "z": 101 }, { "sta": 200, "z": 106 }]);
    p.state["alignments"][0]["pis"] = json!([{ "x": 0, "y": 2 }, { "x": 200, "y": 2 }]);
    let ch = p.sync_ruled();
    assert_same(&o["sync2"]["changed"], &json!(ch), "sync2 changed");
    assert_same(&o["sync2"]["features"], &p.state["features"], "sync2 features");
    assert_same(&o["sync2"]["offsetAlignments"], &p.state["offsetAlignments"], "sync2 offsetAlignments");
    assert_same(&o["sync3"]["changed"], &json!(p.sync_ruled()), "sync3 changed");

    // the listener: the change that moves the cross road also moves what is ruled to it, in the same undo step
    let mut w = project(&o);
    let _ = w.take_events();
    let mut sync = RuledSync::new();
    let mut seen: Vec<String> = Vec::new();
    w.change("move cross", &mut |s: &mut Value| s["alignments"][1]["pis"] = json!([{ "x": 112, "y": -100 }, { "x": 112, "y": 100 }]));
    sync.pump(&mut w, Some(&mut |k: &str| seen.push(k.to_string())));
    let after = fixed(&w, &["features", "offsetAlignments"]);
    assert_same(&o["ruledSync"]["afterChange"]["features"], &after["features"], "ruledSync change features");
    assert_same(&o["ruledSync"]["afterChange"]["offsetAlignments"], &after["offsetAlignments"], "ruledSync change offsetAlignments");
    assert_eq!(w.undo_stack.len() as u64, o["ruledSync"]["afterChange"]["undo"].as_u64().unwrap_or(99));
    w.undo();
    sync.pump(&mut w, Some(&mut |k: &str| seen.push(k.to_string())));
    assert_same(&o["ruledSync"]["afterUndo"]["features"], &w.state["features"], "ruledSync undo features");
    assert_same(&o["ruledSync"]["afterUndo"]["offsetAlignments"], &w.state["offsetAlignments"], "ruledSync undo offsetAlignments");
    w.redo();
    sync.pump(&mut w, Some(&mut |k: &str| seen.push(k.to_string())));
    assert_same(&o["ruledSync"]["afterRedo"]["features"], &w.state["features"], "ruledSync redo features");
    assert_same(&o["ruledSync"]["seen"], &json!(seen), "ruledSync seen");
}
