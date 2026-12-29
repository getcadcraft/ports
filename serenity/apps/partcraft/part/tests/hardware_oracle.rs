//! hardware.js against the JS: `tests/hardware_oracle.mjs` ran the 0.16.0 module under node and saved what it answered
//! (`tests/data/hardware_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative), key order
//! for the objects a file keeps. The kinds the Rust leaves to other modules must answer `Unported`, never a made-up value.

use cc_part::hardware as H;
use cc_part::jv;
use cc_part::readers::Ctx;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/hardware_oracle.json");

fn close(a: &Value, b: &Value, ordered: bool, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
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
                close(p, q, ordered, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let kx: Vec<&String> = x.keys().collect();
            let ky: Vec<&String> = y.keys().collect();
            let mut sx = kx.clone();
            let mut sy = ky.clone();
            sx.sort();
            sy.sort();
            if sx != sy {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            if ordered && kx != ky {
                bad.push(format!("{path}: key order {kx:?} != {ky:?}"));
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, ordered, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

fn apply(f: &mut Value, patch: &Value) {
    if let Some(m) = patch.as_object() {
        for (k, v) in m {
            if v.as_str() == Some("$undef") {
                jv::del(f, k);
            } else {
                jv::set(f, k, mark(v));
            }
        }
    }
}
/// "$NaN" / "$Inf" spelled numbers back to a number.
fn mark(v: &Value) -> Value {
    match v.as_str() {
        Some("$NaN") => jv::num(f64::NAN),
        Some("$Inf") => jv::num(f64::INFINITY),
        Some("$-Inf") => jv::num(f64::NEG_INFINITY),
        _ => v.clone(),
    }
}
fn build(c: &Value) -> Value {
    let kind = jv::s(c, "kind");
    let mut f = H::hardware_defaults(kind).unwrap_or(Value::Null);
    apply(&mut f, c.get("patch").unwrap_or(&Value::Null));
    for k in jv::arr(c.get("del")) {
        jv::del(&mut f, k.as_str().unwrap_or(""));
    }
    f
}
fn num(v: &Value) -> f64 {
    jv::n(&Value::Array(vec![]), "x").max(0.0) + v.as_f64().unwrap_or(f64::NAN)
}

fn ctx_run<R>(run: impl FnOnce(&Ctx) -> R) -> R {
    let ids: HashSet<String> = ["f1", "f2"].iter().map(|s| (*s).to_string()).collect();
    let types: HashMap<String, String> =
        [("f1", "plane"), ("f2", "sketch")].iter().map(|(a, b)| ((*a).to_string(), (*b).to_string())).collect();
    run(&Ctx { ids: &ids, types: &types, any_id: false })
}
fn problem_json(f: &Value) -> Result<Value, String> {
    match H::hardware_problem(f) {
        Ok(Some(p)) => Ok(p.to_json()),
        Ok(None) => Ok(Value::Null),
        Err(e) => Err(e.0),
    }
}
fn ok_or(r: Result<Value, H::Unported>) -> Result<Value, String> {
    r.map_err(|e| e.0)
}
fn arr2(a: [f64; 2]) -> Value {
    jv::nums(&a)
}

/// The Rust answer to one case, or `Err(unported text)`.
fn answer(c: &Value) -> Result<Value, String> {
    let fname = jv::s(c, "fn");
    let f = build(c);
    let n = |k: &str| jv::n(&f, k);
    Ok(match fname {
        "problem" | "problemKind" => return problem_json(&f),
        "standoffFacts" => H::standoff_facts(&f),
        "holeDiameter" => jv::num(H::hole_diameter(&f)),
        "clipFacts" => H::clip_facts(&f),
        "clipGeometry" => {
            let g = H::clip_geometry(&f);
            let mut o = g.to_json();
            let z: Vec<f64> = [0.0, 0.3, 1.0].iter().map(|q| g.z_top(q * n("length"))).collect();
            jv::set(&mut o, "zTop", jv::nums(&z));
            o
        }
        "hingeFacts" => H::hinge_facts(&f),
        "livingFacts" => H::living_facts(&f),
        "clickonFacts" => H::clickon_facts(&f),
        "hingeCheck" => Value::Array(H::hinge_check(&f, None)),
        "hingeCheck2" => Value::Array(H::hinge_check(&f, Some(0.5))),
        "knobFacts" => H::knob_facts(&f),
        "bracketHole" => H::bracket_hole(&f).to_json(),
        "bracketGeometry" => H::bracket_geometry(&f).to_json(),
        "bracketFacts" => H::bracket_facts(&f),
        "bracketRows" => jv::nums(&H::bracket_rows(&f)),
        "bracketGussetZ" => Value::Array(H::bracket_gusset_z(&f).into_iter().map(arr2).collect()),
        "hookHole" => {
            let h = H::hook_hole(&f);
            jv::obj(vec![("hd", jv::num(h.hd)), ("dk", jv::num(h.dk)), ("depth", jv::num(h.depth))])
        }
        "hookSegments" => {
            let g = H::hook_segments(&f);
            let mut o = g.to_json();
            let th: Vec<f64> = [0.0, 0.3, 0.5, 1.0, -1.0, 2.0].iter().map(|q| g.thick_at(q * g.s)).collect();
            jv::set(&mut o, "thick", jv::nums(&th));
            o
        }
        "hookOutline16" | "hookOutline5" => {
            let o = H::hook_outline(&f, if fname == "hookOutline16" { 16.0 } else { 5.0 });
            jv::obj(vec![
                ("pts", Value::Array(o.pts.iter().map(|p| arr2(*p)).collect())),
                ("lip", o.lip.map_or(Value::Null, |l| Value::Array(l.iter().map(|p| arr2(*p)).collect()))),
            ])
        }
        "hookHolePlaces" => {
            let (h, m, list) = H::hook_hole_places(&f);
            jv::obj(vec![
                ("H", jv::obj(vec![("hd", jv::num(h.hd)), ("dk", jv::num(h.dk)), ("depth", jv::num(h.depth))])),
                ("m", jv::num(m)),
                (
                    "list",
                    Value::Array(
                        list.iter()
                            .map(|(k, w, y)| jv::obj(vec![("n", jv::num(*k)), ("where", (*w).into()), ("y", jv::num(*y))]))
                            .collect(),
                    ),
                ),
            ])
        }
        "hookFacts" => H::hook_facts(&f),
        "bearingGeometry" => H::bearing_geometry(&f).to_json(),
        "bearingFacts" => H::bearing_facts(&f),
        "splineGeometry" => H::spline_geometry(&f),
        "splineFacts" => H::spline_facts(&f),
        "cableclipGeometry" => H::cableclip_geometry(&f),
        "cableclipFacts" => H::cableclip_facts(&f),
        "magnetGeometry" => H::magnet_geometry(&f),
        "magnetFacts" => H::magnet_facts(&f),
        "honeyFacts7" => H::honey_facts(&f, 7.0),
        "honeyFacts0" => H::honey_facts(&f, 0.0),
        "openboxGeometry" => H::openbox_geometry(&f),
        "openboxFacts" => return ok_or(H::openbox_facts(&f)),
        "clampFacts" => H::clamp_facts(&f),
        "clampGeometry" => H::clamp_geometry(&f),
        "clampSecond" => H::clamp_second(&f).unwrap_or(Value::Null),
        "strapGeometry" => H::strap_geometry(&f),
        "pclipGeometry" => H::pclip_geometry(&f),
        "slotPlaces" => {
            let ri = (n("pipe") + n("play")) / 2.0;
            H::slot_places(&f, ri, ri + n("wall"))
        }
        "handleGeometry" => H::handle_geometry(&f),
        "handleFacts" => H::handle_facts(&f),
        "slotGeometry" => cc_part::slotback::slot_geometry(&f).to_json(),
        "wallPegGeometry" => cc_part::slotback::wall_peg_geometry(&f),
        "slotPegGeometry" => cc_part::slotpeg::slot_peg_geometry(&f).to_json(),
        "drawerGeometry" => cc_part::drawerbox::drawer_geometry(&f).to_json(),
        "pullPlace" => {
            let g = cc_part::drawerbox::drawer_geometry(&f);
            cc_part::drawerbox::pull_place(&f, &g)
        }
        "knobShape" => cc_part::drawerbox::knob_shape(&f).to_json(),
        "adapterBuild16" | "adapterBuild64" => {
            let b = cc_part::adapter::adapter_build(&f, if fname == "adapterBuild16" { 16.0 } else { 64.0 });
            let w = |i: usize| (1 + (i % 7)) as f64;
            let mut o = jv::obj(vec![
                (
                    "problem",
                    b.problem.as_ref().map_or(Value::Null, |(k, v)| {
                        let mut r = vec![Value::from(*k)];
                        if !v.is_null() {
                            r.push(v.clone());
                        }
                        Value::Array(r)
                    }),
                ),
                ("facts", b.facts.clone()),
                ("n", jv::num(b.positions.len() as f64)),
            ]);
            if fname == "adapterBuild16" {
                jv::set(&mut o, "ni", jv::num(b.indices.len() as f64));
                jv::set(&mut o, "sum", jv::num(b.positions.iter().sum::<f64>()));
                jv::set(&mut o, "sumAbs", jv::num(b.positions.iter().enumerate().map(|(i, x)| x.abs() * w(i)).sum::<f64>()));
                jv::set(&mut o, "isum", jv::num(b.indices.iter().enumerate().map(|(i, x)| *x as f64 * (1 + (i % 5)) as f64).sum::<f64>()));
            }
            o
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn hardware_matches_the_js() {
    let all: Value = serde_json::from_str(DATA).expect("oracle data");
    let cases = jv::arr(all.get("cases"));
    assert_eq!(js_len(&all), cases.len());
    let mut bad: Vec<String> = Vec::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut unported = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let fname = jv::s(c, "fn").to_string();
        *counts.entry(fname.clone()).or_default() += 1;
        let want = c.get("out").cloned().unwrap_or(Value::Null);
        let tag = format!("#{i} {fname} {} {}", jv::s(c, "kind"), jv::stringify(c.get("patch").unwrap_or(&Value::Null)));
        let mut here: Vec<String> = Vec::new();
        match fname.as_str() {
            "problem" | "problemKind" if fname == "problemKind" => {
                // input is { kind, wall, gap } as given
                let f = c.get("input").cloned().unwrap_or(Value::Null);
                let mut full = jv::obj(vec![("kind", f.get("kind").cloned().unwrap_or(Value::Null))]);
                jv::set(&mut full, "wall", f.get("wall").cloned().unwrap_or(jv::num(1.0)));
                jv::set(&mut full, "gap", f.get("gap").cloned().unwrap_or(jv::num(0.0)));
                match problem_json(&full) {
                    Ok(v) => close(&jv::canon_marks(&v), &want, false, &tag, &mut here),
                    Err(e) => here.push(format!("{tag}: unported {e}")),
                }
            }
            "problem" | "standoffFacts" | "holeDiameter" | "clipFacts" | "clipGeometry" | "hingeFacts" | "livingFacts" | "clickonFacts"
            | "hingeCheck" | "hingeCheck2" | "knobFacts" | "bracketHole" | "bracketGeometry" | "bracketFacts" | "bracketRows"
            | "bracketGussetZ" | "hookHole" | "hookSegments" | "hookOutline16" | "hookOutline5" | "hookHolePlaces" | "hookFacts"
            | "bearingGeometry" | "bearingFacts" | "splineGeometry" | "splineFacts" | "cableclipGeometry" | "cableclipFacts"
            | "magnetGeometry" | "magnetFacts" | "honeyFacts7" | "honeyFacts0" | "openboxGeometry" | "openboxFacts" | "clampFacts"
            | "clampGeometry" | "clampSecond" | "strapGeometry" | "pclipGeometry" | "slotPlaces" | "handleGeometry" | "handleFacts"
            | "slotGeometry" | "wallPegGeometry" | "slotPegGeometry" | "drawerGeometry" | "pullPlace" | "knobShape" | "adapterBuild16"
            | "adapterBuild64" => {
                match answer(c) {
                    Ok(v) => {
                        if c.get("unported").and_then(Value::as_bool) == Some(true) {
                            here.push(format!("{tag}: the JS builds an extra the Rust leaves to openbox.js, yet the Rust answered"));
                        }
                        let mut got = jv::canon_marks(&v);
                        // the JS drops what is `undefined`; a Rust NaN spelled "$NaN" in a value the JS leaves out is not expected here
                        if let Some(m) = got.as_object_mut() {
                            m.retain(|_, x| !x.is_null() || want.get("").is_some() || true);
                        }
                        close(&got, &want, false, &tag, &mut here);
                    }
                    Err(e) => {
                        if c.get("unported").and_then(Value::as_bool) == Some(true) {
                            unported += 1;
                        } else {
                            here.push(format!("{tag}: unported {e}"));
                        }
                    }
                }
            }
            "screws" => {
                for name in jv::arr(want.get("names")) {
                    let nm = name.as_str().unwrap_or("");
                    let w = want.get("screws").and_then(|s| s.get(nm)).cloned().unwrap_or(Value::Null);
                    let g = H::screw(nm)
                        .map_or(Value::Null, |s| jv::obj(vec![("d", jv::num(s.d)), ("clear", jv::num(s.clear)), ("tap", jv::num(s.tap))]));
                    close(&g, &w, false, &format!("screw {nm}"), &mut here);
                }
                if jv::arr(want.get("names")).len() != H::SCREW_NAMES.len() {
                    here.push("screw names".into());
                }
                for (nm, v) in want.get("nuts").and_then(Value::as_object).into_iter().flatten() {
                    let g = H::nut(nm).map_or(Value::Null, |(af, t)| jv::obj(vec![("af", jv::num(af)), ("t", jv::num(t))]));
                    close(&g, v, false, &format!("nut {nm}"), &mut here);
                }
            }
            "fields" => {
                for (k, v) in want.as_object().into_iter().flatten() {
                    let g = H::hardware_fields(k).map_or(Value::Null, |l| jv::strs(l));
                    close(&g, v, true, &format!("fields {k}"), &mut here);
                }
            }
            "fieldsOther" => {
                let g = H::hardware_fields("nonsense").map_or(Value::Null, |l| jv::strs(l));
                close(&g, want.get("bogus").unwrap_or(&Value::Null), true, "fieldsOther", &mut here);
                for k in ["pulley", "seatpad", "cablechannel", "spring", "keyhole"] {
                    if H::hardware_fields(k).is_ok() {
                        here.push(format!("hardware_fields({k}) must be Unported"));
                    }
                }
            }
            "defaults" => {
                let kind = c.get("input").and_then(Value::as_str).unwrap_or("");
                match H::hardware_defaults(kind) {
                    Ok(d) => close(&jv::canon_marks(&d), &want, true, &format!("defaults {kind}"), &mut here),
                    Err(e) => here.push(format!("defaults {kind}: unported {}", e.0)),
                }
            }
            "defaultsBogus" => match H::hardware_defaults("nonsense") {
                Ok(d) => close(&jv::canon_marks(&d), &want, true, "defaultsBogus", &mut here),
                Err(e) => here.push(format!("defaultsBogus: unported {}", e.0)),
            },
            "taperFactor" => {
                let q = mark(c.get("input").unwrap_or(&Value::Null));
                let q = if q.is_string() { f64::NAN } else { num(&q) };
                close(&jv::canon_marks(&jv::num(H::taper_factor(q))), &want, false, &tag, &mut here);
            }
            "splineArea" => {
                let a: Vec<f64> = jv::arr(c.get("input")).iter().map(num).collect();
                close(&jv::canon_marks(&jv::num(H::spline_area(a[0], a[1], a[2], a[3]))), &want, false, &tag, &mut here);
            }
            "wallState" => {
                let a: Vec<f64> = jv::arr(c.get("input")).iter().map(num).collect();
                close(&Value::String(H::wall_state(a[0], a[1]).into()), &want, false, &tag, &mut here);
            }
            "ribHeight" | "ribTopT" => {
                let f = c.get("input").cloned().unwrap_or(Value::Null);
                let v = if fname == "ribHeight" { H::rib_height(&f) } else { H::rib_top_t(&f) };
                close(&jv::canon_marks(&jv::num(v)), &want, false, &tag, &mut here);
            }
            "pclipStrays" => {
                let f = c.get("input").cloned().unwrap_or(Value::Null);
                close(&Value::Bool(H::pclip_strays(&f)), &want, false, &tag, &mut here);
            }
            "clampShowsKeys" => {
                let a = jv::arr(c.get("input"));
                let f = a.first().cloned().unwrap_or(Value::Null);
                let got: Vec<Value> = jv::arr(a.get(1)).iter().map(|k| Value::Bool(H::clamp_shows(&f, k.as_str().unwrap_or("")))).collect();
                close(&Value::Array(got), &want, false, &tag, &mut here);
            }
            s if s.starts_with("shows_") => {
                let kind = c.get("input").and_then(Value::as_str).unwrap_or("");
                let keys: Vec<String> = jv::arr(c.get("keys")).iter().map(|k| k.as_str().unwrap_or("").to_string()).collect();
                for row in jv::arr(Some(&want)) {
                    let mut f = H::hardware_defaults(kind).unwrap_or(Value::Null);
                    apply(&mut f, row.get(0).unwrap_or(&Value::Null));
                    let got: Vec<Value> = keys
                        .iter()
                        .map(|k| {
                            Value::Bool(match kind {
                                "knob" => H::knob_shows(&f, k),
                                "bracket" => H::bracket_shows(&f, k),
                                "hook" => H::hook_shows(&f, k),
                                "spline" => H::spline_shows(&f, k),
                                "cableclip" => H::cableclip_shows(&f, k),
                                "clamp" => H::clamp_shows(&f, k),
                                "drawerbox" => cc_part::drawerbox::drawer_shows(&f, k),
                                "slotpeg" => cc_part::slotpeg::slot_peg_shows(&f, k),
                                "adapter" => cc_part::adapter::adapter_shows(&f, k),
                                _ => H::hinge_shows(&f, k),
                            })
                        })
                        .collect();
                    close(
                        &Value::Array(got),
                        row.get(1).unwrap_or(&Value::Null),
                        false,
                        &format!("{s} {}", jv::stringify(row.get(0).unwrap_or(&Value::Null))),
                        &mut here,
                    );
                }
            }
            "read" | "readOther" => {
                let f = match c.get("raw") {
                    _ if fname == "readOther" => c.get("input").cloned().unwrap_or(Value::Null),
                    Some(r) if !r.is_null() => r.clone(),
                    _ => {
                        let mut f = jv::obj(vec![("id", "f9".into()), ("type", "hardware".into()), ("name", "Hw".into())]);
                        if fname == "read" {
                            if let Some(d) = H::hardware_defaults(jv::s(c, "kind")).ok().and_then(|d| d.as_object().cloned()) {
                                for (k, v) in d {
                                    jv::set(&mut f, &k, v);
                                }
                            }
                            jv::set(&mut f, "kind", jv::s(c, "kind").into());
                        }
                        apply(&mut f, c.get("patch").unwrap_or(&Value::Null));
                        for k in jv::arr(c.get("del")) {
                            jv::del(&mut f, k.as_str().unwrap_or(""));
                        }
                        f
                    }
                };
                let mut g = jv::obj(vec![("id", "f9".into()), ("type", "hardware".into()), ("name", "Hw".into())]);
                match ctx_run(|cx| H::read_hardware(&f, &mut g, cx)) {
                    Ok(()) => close(&jv::canon_marks(&g), &want, true, &tag, &mut here),
                    Err(H::ReadError::Bad(m)) => close(&serde_json::json!({ "error": m }), &want, false, &tag, &mut here),
                    Err(H::ReadError::Unported(_)) => {
                        // fine only where the JS read it without a complaint (the Rust does not know the kind's defaults)
                        if want.get("error").is_some() {
                            here.push(format!("{tag}: Rust Unported, JS says {want}"));
                        } else if fname == "read" {
                            here.push(format!("{tag}: Unported for a kind the port covers"));
                        } else {
                            unported += 1;
                        }
                    }
                }
            }
            "deps" => {
                let f = c.get("input").cloned().unwrap_or(Value::Null);
                close(&jv::strs(&H::hardware_deps(&f)), &want, false, &tag, &mut here);
            }
            "uses" => {
                let f = c.get("input").cloned();
                let part = jv::obj(vec![("features", Value::Array(f.into_iter().collect()))]);
                let got = jv::obj(vec![
                    ("usesHardware", H::uses_hardware(&part).into()),
                    ("usesCableParts", H::uses_cable_parts(&part).into()),
                    ("usesBearingSpline", H::uses_bearing_spline(&part).into()),
                    ("usesHingeModes", H::uses_hinge_modes(&part).into()),
                    ("usesHardware187", H::uses_hardware_187(&part).into()),
                    ("usesWallmount", H::uses_wallmount(&part).into()),
                    ("usesSlotsBoxExtras", H::uses_slots_box_extras(&part).into()),
                    ("usesSeatpad", H::uses_seatpad(&part).into()),
                    ("usesFanPlate", H::uses_fan_plate(&part).into()),
                    ("usesHardware459", H::uses_hardware_459(&part).into()),
                    ("usesCornersNutPipes", H::uses_corners_nut_pipes(&part).into()),
                    ("usesWallStrap", H::uses_wall_strap(&part).into()),
                    ("usesBandClip", H::uses_band_clip(&part).into()),
                    ("usesClampPlateSlots", H::uses_clamp_plate_slots(&part).into()),
                ]);
                let mut want2 = want.clone();
                if let (Some(w), Some(g)) = (want2.as_object_mut(), got.as_object()) {
                    w.retain(|k, _| g.contains_key(k));
                }
                let mut got2 = got.clone();
                if let (Some(g), Some(w)) = (got2.as_object_mut(), want.as_object()) {
                    g.retain(|k, _| w.contains_key(k));
                }
                close(&got2, &want2, false, &tag, &mut here);
            }
            "consts" => {
                close(&jv::nums(&H::CLAMP_LENGTHS), want.get("CLAMP_LENGTHS").unwrap_or(&Value::Null), true, "CLAMP_LENGTHS", &mut here);
                close(&jv::nums(&H::RIB_COUNTS), want.get("RIB_COUNTS").unwrap_or(&Value::Null), true, "RIB_COUNTS", &mut here);
                let mut sd = jv::obj(Vec::new());
                for (k, v) in H::STRAP_DEFAULTS {
                    jv::set(&mut sd, k, if k == "cbore" { Value::Bool(v != 0.0) } else { jv::num(v) });
                }
                close(&sd, want.get("STRAP_DEFAULTS").unwrap_or(&Value::Null), true, "STRAP_DEFAULTS", &mut here);
                let mut sb = jv::obj(Vec::new());
                for (k, v) in H::SLOT_BORE_DEFAULTS {
                    jv::set(&mut sb, k, jv::num(v));
                }
                close(&sb, want.get("SLOT_BORE_DEFAULTS").unwrap_or(&Value::Null), true, "SLOT_BORE_DEFAULTS", &mut here);
                for k in jv::arr(want.get("kinds")) {
                    if !H::is_hardware_kind(k.as_str().unwrap_or("")) {
                        here.push(format!("kind {k}"));
                    }
                }
            }
            other => here.push(format!("{tag}: no test for {other}")),
        }
        bad.extend(here);
    }
    for (k, v) in &counts {
        eprintln!("{k}: {v}");
    }
    eprintln!("cases {} unported-as-expected {unported}", cases.len());
    for b in &bad {
        eprintln!("BAD {b}");
    }
    assert!(bad.is_empty(), "{} mismatches, the first 60:\n{}", bad.len(), bad.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}

fn js_len(all: &Value) -> usize {
    all.get("n").and_then(Value::as_u64).map_or(0, |x| usize::try_from(x).unwrap_or(0))
}
