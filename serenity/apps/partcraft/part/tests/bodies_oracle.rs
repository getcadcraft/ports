//! bodies.js (0.17.0) against the JS: `tests/bodies_oracle.mjs` ran the functions under node on chosen inputs (hostile ones too),
//! `node tests/bodies_oracle.mjs <partcraft-0.17.0>/app > tests/data/bodies_oracle.json`; every case is replayed here and compared
//! (floats at 1e-9, texts, flags and lists exactly). A big input is kept once in `fixtures` and a case names it as `{"$fx": n}`.

use cc_part::bodies_rows as b;
use cc_part::jv;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/bodies_oracle.json");

fn close(a: &Value, c: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, c) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => close(v, w, &format!("{path}.{k}"), bad),
                    None => bad.push(format!("{path}.{k}: missing in the Rust answer")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    bad.push(format!("{path}.{k}: extra in the Rust answer"));
                }
            }
        }
        _ => {
            if a != c {
                bad.push(format!("{path}: {a} != {c}"));
            }
        }
    }
}
/// A JS NaN is a null in the saved JSON; the Rust keeps it as a mark.
fn plain(v: &Value) -> Value {
    match v {
        Value::String(_) if jv::nonfinite(v).is_some() => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), plain(x))).collect()),
        other => other.clone(),
    }
}

fn s(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}
fn strs(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().filter_map(|x| x.as_str().map(str::to_string)).collect()
}
fn list(v: Vec<String>) -> Value {
    Value::Array(v.into_iter().map(Value::String).collect())
}
fn nn(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| !x.is_null())
}
fn f(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Null) | None => f64::NAN,
        Some(x) => jv::as_num(Some(x)).unwrap_or(f64::NAN),
    }
}
fn v3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [f(a.first()), f(a.get(1)), f(a.get(2))]
}
fn m3(v: Option<&Value>) -> [[f64; 3]; 3] {
    let a = jv::arr(v);
    [v3(a.first()), v3(a.get(1)), v3(a.get(2))]
}
fn m3_json(m: &[[f64; 3]; 3]) -> Value {
    Value::Array(m.iter().map(|r| jv::nums(r)).collect())
}
fn m4(v: Option<&Value>) -> [f64; 16] {
    let mut m = [0.0; 16];
    for (i, x) in jv::arr(v).iter().enumerate().take(16) {
        m[i] = f(Some(x));
    }
    m
}
fn frame(v: Option<&Value>) -> b::Frame3 {
    let v = v.cloned().unwrap_or(Value::Null);
    b::Frame3 { o: v3(v.get("o")), x: v3(v.get("x")), y: v3(v.get("y")), z: v3(v.get("z")) }
}
fn frame_json(fr: Option<b::Frame3>) -> Value {
    match fr {
        Some(x) => json!({"o": jv::pt3(x.o), "x": jv::pt3(x.x), "y": jv::pt3(x.y), "z": jv::pt3(x.z)}),
        None => Value::Null,
    }
}
fn line(v: Option<&Value>) -> b::Line3 {
    let v = v.cloned().unwrap_or(Value::Null);
    b::Line3 { o: v3(v.get("o")), d: v3(v.get("d")) }
}
fn opt_v3(v: Option<&Value>) -> Option<[f64; 3]> {
    nn(v).map(|x| v3(Some(x)))
}
fn fns() -> Vec<(&'static str, fn(&Value) -> bool)> {
    vec![
        ("usesWeldPlugPicked", b::uses_weld_plug_picked),
        ("usesWeldAlong", b::uses_weld_along),
        ("usesWeld", b::uses_weld),
        ("usesWeldProcess", b::uses_weld_process),
        ("usesWeldStitch", b::uses_weld_stitch),
        ("usesWeldPasses", b::uses_weld_passes),
        ("usesWeldSpots", b::uses_weld_spots),
        ("usesWeldSeam", b::uses_weld_seam),
        ("usesWeldProjections", b::uses_weld_projections),
        ("usesWeldFlare", b::uses_weld_flare),
        ("usesOffsetSides", b::uses_offset_sides),
        ("usesOffsetBody", b::uses_offset_body),
        ("usesCombineOpts", b::uses_combine_opts),
        ("usesFlatMerge", b::uses_flat_merge),
        ("usesCombineTargets", b::uses_combine_targets),
        ("usesWebDraft", b::uses_web_draft),
        ("usesKeepRemoved", b::uses_keep_removed),
        ("usesSeparate", b::uses_separate),
        ("usesBoundaryFill", b::uses_boundary_fill),
        ("usesSlidePocket", b::uses_slide_pocket),
        ("usesSplitPieces", b::uses_split_pieces),
        ("usesSplitOffset", b::uses_split_offset),
        ("usesSplitDepth", b::uses_split_depth),
        ("usesSplit", b::uses_split),
        ("usesPathLength", b::uses_path_length),
        ("usesPathChord", b::uses_path_chord),
        ("usesMoveFrames", b::uses_move_frames),
        ("usesMoveOffset", b::uses_move_offset),
        ("usesSnapMarks", b::uses_snap_marks),
        ("usesReferenceBodies", b::uses_reference_bodies),
        ("usesShapeLock", b::uses_shape_lock),
        ("usesBodyMaterial", b::uses_body_material),
        ("usesBodies", b::uses_bodies),
        ("usesReferenceImport", b::uses_reference_import),
    ]
}
fn pathpoint(kind: &str, s: f64) -> [f64; 3] {
    match kind {
        "line" => [s, 0.0, 0.0],
        "circle" => [50.0 * (s / 50.0).cos(), 50.0 * (s / 50.0).sin(), 0.0],
        _ => [s, 10.0 * (s / 10.0).sin(), 0.0],
    }
}

struct Mock;
fn edge_g(v: &Value) -> b::EdgeG {
    let g = v.get("g").cloned().unwrap_or(Value::Null);
    b::EdgeG { ty: s(g.get("type")), a: v3(g.get("a")), b: v3(g.get("b")), axis: nn(g.get("axis")).map(|x| line(Some(x))) }
}
fn face_g(v: &Value) -> b::FaceG {
    let g = v.get("g").cloned().unwrap_or(Value::Null);
    b::FaceG {
        ty: s(g.get("type")),
        n: opt_v3(g.get("n")),
        at: opt_v3(g.get("at")),
        o: opt_v3(g.get("o")),
        axis: nn(g.get("axis")).map(|x| line(Some(x))),
        r: nn(g.get("r")).map(|x| f(Some(x))),
    }
}
impl b::Refs for Mock {
    fn point(&self, r: &Value) -> Result<[f64; 3], String> {
        Ok(v3(r.get("p")))
    }
    fn edge(&self, r: &Value) -> Result<b::EdgeG, String> {
        Ok(edge_g(r))
    }
    fn face(&self, r: &Value) -> Result<b::FaceG, String> {
        Ok(face_g(r))
    }
    fn dir(&self, r: &Value) -> Result<b::Line3, String> {
        Ok(line(r.get("g")))
    }
    fn body_of(&self, name: &str) -> Option<String> {
        if name.starts_with('f') { Some(name.split('.').next().unwrap_or("").to_string()) } else { None }
    }
}
fn size_json(z: &b::Size) -> Value {
    json!({"kind": z.kind, "v": z.v, "d": z.d.map_or(Value::Null, jv::pt3), "names": z.names})
}
fn scene_part(info: Option<&Value>) -> Value {
    let mut p = json!({"features": [{"id": "f1", "type": "extrude", "name": "Base"}, {"id": "f2", "type": "extrude", "name": "Boss"}]});
    if let Some(i) = info {
        jv::set(&mut p, "bodyInfo", i.clone());
    }
    p
}

fn run(op: &str, a: &Map<String, Value>) -> Result<Value, String> {
    let g = |k: &str| a.get(k);
    let part = g("part").cloned().unwrap_or(Value::Null);
    let regen = nn(g("regen"));
    let id = s(g("id"));
    Ok(match op {
        "usesAll" => {
            let mut o = Map::new();
            for (name, func) in fns() {
                o.insert(name.into(), json!(func(&part)));
            }
            o.insert("lockedIds".into(), list(b::locked_ids(&part)));
            o.insert("importReferenceIds".into(), list(b::import_reference_ids(&part)));
            o.insert("carvedIds".into(), list(b::carved_ids(&part)));
            Value::Object(o)
        }
        "idsAll" => {
            let mut o = Map::new();
            for k in ["f1", "f2", "f1:2", "f1@f2#1", ""] {
                o.insert(
                    k.into(),
                    json!([
                        b::is_weld_body(&part, k),
                        b::is_reference_body(&part, k),
                        b::is_body_hidden(&part, k),
                        b::is_shape_locked(&part, k),
                        b::body_editable(&part, k)
                    ]),
                );
            }
            Value::Object(o)
        }
        "cutGap" => jv::num(b::cut_gap(nn(g("f")))),
        "sidesOf" => b::sides_of(nn(g("f"))),
        "combineOpts" => {
            let (tol, merge, each) = b::combine_opts(nn(g("f")));
            json!({"tol": tol, "merge": merge, "each": each})
        }
        "sharedFaces" => json!(b::shared_faces(nn(g("f")))),
        "combineTargets" => list(b::combine_targets(nn(g("f")))),
        "canKeepRemoved" => json!(b::can_keep_removed(nn(g("f")))),
        "keepsRemoved" => json!(b::keeps_removed(nn(g("f")))),
        "keptOriginalId" => json!(b::kept_original_id(g("f").unwrap_or(&json!({})), "f1")),
        "newOriginals" => list(b::new_originals(nn(g("before")), nn(g("after")))),
        "combineMergeLevel" => json!(b::combine_merge_level(nn(g("v")))),
        "cleanCombineOpts" => b::clean_combine_opts(nn(g("o"))),
        "combineTolMax" => jv::num(b::combine_tol_max(f(g("size")))),
        "projUses" => json!(b::proj_uses(&s(g("shape")), &s(g("k")))),
        "readPick" => b::read_pick(g("p").unwrap_or(&Value::Null)).unwrap_or(Value::Null),
        "goodOpacity" => json!(b::good_opacity(nn(g("v")))),
        "setBodyName" | "setBodyMaterial" | "setBodiesHidden" | "setBodyDisplay" | "setBodyReference" | "setShapeLock"
        | "resetBodyDisplay" => {
            let mut p = scene_part(g("info"));
            match op {
                "setBodyName" => b::set_body_name(&mut p, &id, g("name")),
                "setBodyMaterial" => b::set_body_material(&mut p, &id, g("material")),
                "setBodiesHidden" => b::set_bodies_hidden(&mut p, &strs(g("ids")), g("hidden") == Some(&json!(true))),
                "setBodyDisplay" => b::set_body_display(&mut p, &id, &s(g("key")), g("value")),
                "setBodyReference" => b::set_body_reference(&mut p, &strs(g("ids")), g("on") == Some(&json!(true))),
                "setShapeLock" => b::set_shape_lock(&mut p, &strs(g("ids")), g("on") == Some(&json!(true))),
                _ => b::reset_body_display(&mut p, &strs(g("ids"))),
            }
            p
        }
        "bodiesListed" => json!(b::bodies_listed(regen)),
        "displayIds" => list(b::display_ids(regen)),
        "stepIds" => list(b::step_ids(&part, regen, g("hiddenToo") == Some(&json!(true)))),
        "hasDisplay" => json!(b::has_display(nn(g("e")))),
        "invertHiddenPlan" => b::invert_hidden_plan(&part, regen, &strs(g("extra"))),
        "invertBodiesHidden" => {
            let mut p = part.clone();
            let plan = b::invert_hidden_plan(&p, regen, &[]);
            b::invert_bodies_hidden(&mut p, &plan);
            p
        }
        "bodyLook" => b::body_look(&part, regen, nn(g("focus")).and_then(Value::as_str)),
        "hiddenGeometry" => {
            let ids = nn(g("ids")).map(|x| strs(Some(x)));
            b::hidden_geometry(&part, regen, nn(g("shown")).and_then(Value::as_str), ids.as_deref())
        }
        "bodyJoins" => Value::Array(b::body_joins(&part, regen)),
        "mixedJoins" => Value::Array(b::mixed_joins(&part, regen)),
        "referenceIds" => list(b::reference_ids(&part, regen)),
        "joinedWith" => list(b::joined_with(&part, regen, &id)),
        "lockPrints" => Value::Array(b::lock_prints(&part, regen).into_iter().map(|(k, v)| json!([k, v])).collect()),
        "lockBroken" => {
            let pr = b::lock_prints(&part, regen);
            let r2 = if a.contains_key("regen2") { nn(g("regen2")) } else { regen };
            b::lock_broken(&part, r2, &pr).map(Value::String).unwrap_or(Value::Null)
        }
        "bodyEdgeSet" => b::body_edge_set(regen, nn(g("under"))),
        "shapePrint" => b::shape_print(regen, &id),
        "samePrint" => {
            let other = if a.contains_key("regen2") { nn(g("regen2")) } else { regen };
            json!(b::same_print(&b::shape_print(regen, &id), &b::shape_print(other, &s(g("id2")))))
        }
        "stepNext" => {
            let ids = strs(g("ids"));
            let order = nn(g("order")).map(|x| strs(Some(x))).unwrap_or_else(|| ids.clone());
            let dir = g("dir").and_then(Value::as_i64).unwrap_or(1);
            b::step_next(&ids, nn(g("cur")).and_then(Value::as_str), dir, &order).map(Value::String).unwrap_or(Value::Null)
        }
        "copyTargetLook" => {
            let mut p =
                json!({"features": [{"id": "f1", "type": "extrude"}, {"id": "f9", "type": "combine", "keepTarget": true, "target": "f1"}]});
            if let Some(i) = nn(g("info")) {
                jv::set(&mut p, "bodyInfo", i.clone());
            }
            if let Some(c) = nn(g("colors")) {
                jv::set(&mut p, "faceColors", c.clone());
            }
            b::copy_target_look(&mut p, &json!({"id": "f9", "type": "combine"}), &strs(g("ids")), regen);
            p
        }
        "autoBodyLabel" => {
            json!(b::auto_body_label(&part, &if matches!(g("id"), Some(Value::Null)) { "null".to_string() } else { s(g("id")) }))
        }
        "bodyLabel" => json!(b::body_label(&part, &s(g("id")))),
        "panelWords" => json!(b::panel_words(g("f").unwrap_or(&Value::Null), &s(g("n")), &s(g("block")))),
        "cleanBodyName" => json!(b::clean_body_name(g("s"))),
        "bodiesDeps" => list(b::bodies_deps_full(g("f").unwrap_or(&Value::Null))),
        "moveRefDeps" => {
            let mut out = Vec::new();
            b::move_ref_deps(g("v"), &mut out);
            list(out)
        }
        "minimalRotation" => m3_json(&b::minimal_rotation(v3(g("a")), v3(g("b")), opt_v3(g("perp")))),
        "axisRotation" => m3_json(&b::axis_rotation(v3(g("k")), f(g("ang")))),
        "mat3Mul" => m3_json(&b::mat3_mul(&m3(g("A")), &m3(g("B")))),
        "mat3Apply" => jv::pt3(b::mat3_apply(&m3(g("A")), v3(g("v")))),
        "rigid" => jv::nums(&b::rigid(&m3(g("R")), opt_v3(g("c")).unwrap_or([0.0; 3]), opt_v3(g("t")).unwrap_or([0.0; 3]))),
        "scaleAbout" => jv::nums(&b::scale_about(v3(g("c")), f(g("sx")), f(g("sy")), f(g("sz")))),
        "frameFromVectors" => frame_json(b::frame_from_vectors(v3(g("o")), v3(g("xv")), v3(g("yv")))),
        "frameRotation" => match b::frame_from_vectors(v3(g("o")), v3(g("xv")), v3(g("yv"))) {
            Some(fr) => m3_json(&b::frame_rotation(&fr)),
            None => Value::Null,
        },
        "frameMatrix" => jv::nums(&b::frame_matrix(
            &frame(g("from")),
            &frame(g("to")),
            opt_v3(g("offset")).unwrap_or([0.0; 3]),
            opt_v3(g("turn")).unwrap_or([0.0; 3]),
        )),
        "lineMatrix" => jv::nums(&b::line_matrix(&line(g("a")), &line(g("b")), g("flip") == Some(&json!(true)), opt_v3(g("about")))),
        "faceMatrix" => {
            let (fa, fb) = (g("a").cloned().unwrap_or(Value::Null), g("b").cloned().unwrap_or(Value::Null));
            jv::nums(&b::face_matrix(
                v3(fa.get("o")),
                v3(fa.get("n")),
                opt_v3(fa.get("center")),
                v3(fb.get("o")),
                v3(fb.get("n")),
                g("flip") == Some(&json!(true)),
                g("gap").map_or(0.0, |x| f(Some(x))),
            ))
        }
        "edgeOntoPlane" => {
            let (e, p) = (g("e").cloned().unwrap_or(Value::Null), g("p").cloned().unwrap_or(Value::Null));
            jv::nums(&b::edge_onto_plane(
                v3(e.get("a")),
                v3(e.get("b")),
                v3(p.get("o")),
                v3(p.get("n")),
                nn(g("gap")).map_or(0.0, |x| f(Some(x))),
            )?)
        }
        "spaceShifts" => {
            let items: Vec<(String, f64, f64)> =
                jv::arr(g("items")).iter().map(|x| (s(x.get("id")), f(x.get("lo")), f(x.get("hi")))).collect();
            let (gap, shifts) = b::space_shifts(&items);
            let mut o = Map::new();
            for (k, v) in shifts {
                o.insert(k, jv::num(v));
            }
            json!({"gap": gap, "shifts": o})
        }
        "alongX" => jv::nums(&b::along_x(v3(g("d")))),
        "unmove" => jv::pt3(b::unmove(&m4(g("M")), v3(g("p")))),
        "scaleCentre" => {
            let fx = nn(g("fixed")).map(|x| (v3(x.get("n")), v3(x.get("o"))));
            jv::pt3(b::scale_centre(v3(g("c")), fx))
        }
        "withOffset" => jv::nums(&b::with_offset(g("f").unwrap_or(&Value::Null), &m4(g("M4")))),
        "pathStations" => {
            let kind = s(g("kind"));
            let pa = |sv: f64| pathpoint(&kind, sv);
            match b::path_stations(
                f(g("L")),
                f(g("s0")),
                g("closed") == Some(&json!(true)),
                f(g("count")),
                &s(g("spacing")),
                f(g("d")),
                g("reverse") == Some(&json!(true)),
                &pa,
            ) {
                Ok(v) => jv::nums(&v),
                Err(e) => json!({"error": e}),
            }
        }
        "frameMove" => {
            let (from, to, m) = b::frame_move(g("f").unwrap_or(&Value::Null), &Mock)?;
            json!({"from": frame_json(Some(from)), "to": frame_json(Some(to)), "M": jv::nums(&m)})
        }
        "lineOf" => {
            let l = b::line_of(g("r").unwrap_or(&Value::Null), &Mock)?;
            json!({"o": jv::pt3(l.o), "d": jv::pt3(l.d)})
        }
        "sizeOf" => size_json(&b::size_of(nn(g("sp")), &Mock)?),
        "matchScale" => {
            let m = b::match_scale(g("f").unwrap_or(&Value::Null), &Mock, &strs(g("own")))?;
            json!({"s": jv::pt3(m.s), "from": m.from, "to": m.to, "fixed": m.fixed.map_or(Value::Null, |(n, o)| json!({"n": jv::pt3(n), "o": jv::pt3(o)}))})
        }
        "readSketchTool" => {
            let ids = strs(g("ids"));
            let types = vec![("f1", "sketch"), ("f2", "extrude"), ("f3", "sketch")]
                .into_iter()
                .map(|(x, y)| (x.to_string(), y.to_string()))
                .collect::<Vec<_>>();
            b::read_sketch_tool(g("r").unwrap_or(&Value::Null), &ids, &types)?
        }
        "readPanelSteps" => Value::Array(b::read_panel_steps(jv::arr(g("v")))?),
        "badRef" => return Err(b::bad_ref()),
        "exportView" => {
            let id = match g("id") {
                Some(x) if x.get("$none").is_some() => None,
                other => other,
            };
            b::export_view(&part, id)
        }
        other => return Err(format!("op not handled: {other}")),
    })
}

#[test]
fn bodies_match_the_js_under_node() {
    let data: Value = serde_json::from_str(DATA).expect("the oracle file parses");
    let fixtures = data["fixtures"].as_array().cloned().unwrap_or_default();
    let cases = data["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 2000, "{} cases", cases.len());
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let mut args = c["args"].as_object().cloned().unwrap_or_default();
        for v in args.values_mut() {
            if let Some(n) = v.get("$fx").and_then(Value::as_u64) {
                *v = fixtures.get(n as usize).cloned().unwrap_or(Value::Null);
            }
        }
        let label = format!(
            "#{i} {op} {}",
            Value::Object(c["args"].as_object().cloned().unwrap_or_default()).to_string().chars().take(100).collect::<String>()
        );
        let got = run(op, &args);
        match (c["out"].get("ok"), c["out"].get("err")) {
            (Some(w), _) => match got {
                Ok(g) => close(w, &plain(&g), &label, &mut bad),
                Err(e) => bad.push(format!("{label}: the JS answered, the Rust refused: {e}")),
            },
            (None, Some(e)) => match got {
                Err(g) if Some(g.as_str()) == e.as_str() => {}
                Err(g) => bad.push(format!("{label}: error text {g:?} != {e}")),
                Ok(g) => bad.push(format!("{label}: the JS refused ({e}), the Rust answered {g}")),
            },
            _ => bad.push(format!("{label}: no answer in the oracle")),
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ; first ones:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(60).cloned().collect::<Vec<_>>().join("\n")
    );
}
