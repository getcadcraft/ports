//! `io/3dm/*.js` (cc-3dm) read side: archive, objects, geom, cdt, tess, read, scene, index, against the JavaScript.
//! Expected values from `modelcraft-0.17.0/app/io/3dm/index.js` under node, on six `.3dm` files (tests/data/dm3: one
//! saved with the showcase's mixed objects, four written by CadCraft's own writer, one written by `write.js` with curves,
//! surfaces, a B-rep and a mesh) and on 56 damaged copies of them (cut short, bytes changed) and five hostile starts:
//! `node oracle.mjs` (the script is quoted in tests/data/dm3_reader_oracle.json's `cmd`). Floats within 1e-9.

use cc_io_m3d::dm3_archive::ThreeDmError;
use cc_io_m3d::dm3_read::{ItemKind, Scene, SceneItem, SceneOpts, is_3dm, kind_words, open_3dm, read_3dm, surface_words, to_scene};
use cc_io_m3d::dm3_tess::Mode;
use serde_json::{Map, Value, json};

fn data(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/dm3/{name}.3dm", env!("CARGO_MANIFEST_DIR"))).unwrap_or_default()
}

fn oracle() -> Value {
    let t = std::fs::read_to_string(format!("{}/tests/data/dm3_reader_oracle.json", env!("CARGO_MANIFEST_DIR"))).unwrap_or_default();
    serde_json::from_str(&t).unwrap_or(Value::Null)
}

fn arr(a: &[f64]) -> Value {
    let n = a.len();
    json!({"n": n, "sum": a.iter().sum::<f64>(), "first": a.iter().take(3).collect::<Vec<_>>(), "last": a[n.saturating_sub(3)..].to_vec()})
}
fn arr_opt(a: &Option<Vec<f64>>) -> Value {
    a.as_ref().map_or(Value::Null, |a| arr(a))
}

fn item(it: &SceneItem) -> Value {
    let ut: Vec<Value> = it.user_text.iter().map(|t| json!({"key": t.key, "value": t.value, "on": t.on})).collect();
    let mut o = Map::new();
    o.insert(
        "kind".into(),
        json!(match it.kind {
            ItemKind::Mesh => "mesh",
            ItemKind::Curve => "curve",
            ItemKind::Instance => "instance",
        }),
    );
    o.insert("name".into(), json!(it.name));
    o.insert("id".into(), json!(it.id));
    o.insert("layer".into(), json!(it.layer));
    o.insert("color".into(), json!(it.color));
    o.insert("hidden".into(), json!(it.hidden));
    o.insert("userText".into(), Value::Array(ut));
    match it.kind {
        ItemKind::Mesh => {
            let m = it.mesh.clone().unwrap_or_default();
            o.insert("source".into(), json!(it.source));
            o.insert("positions".into(), arr(&m.positions));
            let idx: Vec<f64> = m.indices.iter().map(|x| f64::from(*x)).collect();
            o.insert("indices".into(), arr(&idx));
            o.insert("normals".into(), arr_opt(&m.normals));
            o.insert("uvs".into(), arr_opt(&m.uvs));
            o.insert("colors".into(), arr_opt(&m.colors));
            o.insert("triFace".into(), arr_opt(&m.tri_face.as_ref().map(|t| t.iter().map(|x| f64::from(*x)).collect())));
        }
        ItemKind::Curve => {
            let flat: Vec<f64> = it.pts.iter().flatten().copied().collect();
            o.insert("pts".into(), arr(&flat));
            o.insert("npts".into(), json!(it.pts.len()));
        }
        ItemKind::Instance => {
            o.insert("block".into(), json!(it.block));
            o.insert("xform".into(), json!(it.xform));
        }
    }
    Value::Object(o)
}

fn counts(l: &[(String, u64)]) -> Value {
    Value::Object(l.iter().map(|(k, n)| (k.clone(), json!(n))).collect())
}
fn notes(n: &[(String, Vec<(String, String)>)]) -> Value {
    Value::Array(
        n.iter().map(|(k, v)| json!({"key": k, "vars": Value::Object(v.iter().map(|(a, b)| (a.clone(), json!(b))).collect())})).collect(),
    )
}

fn scene_digest(s: &Scene) -> Value {
    let r = &s.report;
    let mut report = json!({
        "meshes": r.meshes, "faces": r.faces, "curves": r.curves, "instances": r.instances, "blocks": r.blocks, "hidden": r.hidden,
        "surfaces": {"cached": r.surfaces.cached, "ours": counts(&r.surfaces.ours), "notRead": counts(&r.surfaces.not_read), "capped": r.surfaces.capped, "mitered": r.surfaces.mitered},
        "skipped": counts(&r.skipped), "unreadable": r.unreadable, "missingBlocks": r.missing_blocks, "linkedBlocks": r.linked_blocks,
        "mitered": r.mitered, "capped": r.capped, "userText": r.user_text,
    });
    if let (Some(p), Some(o)) = (r.partial, report.as_object_mut()) {
        o.insert("partial".into(), json!(p));
    }
    json!({
        "units": {"name": s.units_name, "metres": s.units_metres},
        "layers": s.layers.iter().map(|l| json!({"index": l.index, "name": l.name, "color": l.color, "visible": l.visible, "material": l.material})).collect::<Vec<_>>(),
        "items": s.items.iter().map(item).collect::<Vec<_>>(),
        "blocks": s.blocks.iter().map(|(_, b)| json!({"id": b.id, "name": b.name, "items": b.items.iter().map(item).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "report": report,
        "notes": notes(&s.notes),
        "userText": s.user_text.iter().map(|t| json!({"key": t.key, "value": t.value})).collect::<Vec<_>>(),
    })
}

fn digest(bytes: &[u8], mode: Mode) -> Value {
    let mut out = Map::new();
    out.insert("is3dm".into(), json!(is_3dm(bytes)));
    let m = match read_3dm(bytes, None) {
        Ok(m) => m,
        Err(e) => return err_digest(out, &e),
    };
    let layers: Vec<Value> = m
        .layers
        .iter()
        .map(|l| {
            json!({"index": l.index, "name": l.name, "path": l.path, "color": l.color, "visible": l.visible, "locked": l.locked, "material": l.material,
                   "id": l.id, "parent": l.parent, "shownByParent": l.shown_by_parent})
        })
        .collect();
    let materials: Vec<Value> = m
        .materials
        .iter()
        .map(|x| x.as_ref().map_or(Value::Null, |x| json!({"index": x.index, "name": x.name, "diffuse": x.diffuse, "id": x.id})))
        .collect();
    let blocks: Vec<Value> =
        m.blocks.iter().map(|b| json!({"id": b.id, "name": b.name, "n": b.objects.len(), "linked": b.linked})).collect();
    let classes: Vec<String> = m.objects.iter().map(|o| format!("{}{}", o.geom.cls(), if o.geom.unread() { "!" } else { "" })).collect();
    out.insert(
        "model".into(),
        json!({"version": m.version, "onVersion": m.on_version, "application": m.application,
               "units": {"system": m.units.system, "name": m.units.name, "metres": m.units.metres}, "tolerance": m.tolerance,
               "layers": layers, "materials": materials, "blocks": blocks, "userText": m.user_text.iter().map(|t| json!({"key": t.key, "value": t.value})).collect::<Vec<_>>(), "nobjects": m.objects.len(), "unread": counts(&m.unread),
               "unreadable": m.unreadable, "notes": notes(&m.notes), "classes": classes}),
    );
    let s = to_scene(&m, SceneOpts { mode, ..Default::default() });
    out.insert("scene".into(), scene_digest(&s));
    Value::Object(out)
}

fn err_digest(mut out: Map<String, Value>, e: &ThreeDmError) -> Value {
    out.insert("error".into(), json!({"code": e.code, "message": e.message}));
    Value::Object(out)
}

fn same(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if !(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs()))) {
                bad.push(format!("{path}: {x} vs {y}"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => same(v, w, &format!("{path}.{k}"), bad),
                    None => bad.push(format!("{path}.{k}: missing in expected")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    bad.push(format!("{path}.{k}: missing in result"));
                }
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} vs {}", x.len(), y.len()));
                return;
            }
            for (i, (v, w)) in x.iter().zip(y).enumerate() {
                same(v, w, &format!("{path}[{i}]"), bad);
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} vs {b}"));
            }
        }
    }
}

fn mutate(bytes: &[u8], m: &Value) -> Vec<u8> {
    if let Some(n) = m["cut"].as_u64() {
        return bytes[..(n as usize).min(bytes.len())].to_vec();
    }
    let mut b = bytes.to_vec();
    for f in m["flips"].as_array().cloned().unwrap_or_default() {
        let (off, v) = (f[0].as_u64().unwrap_or(0) as usize, f[1].as_u64().unwrap_or(0) as u8);
        if let Some(x) = b.get_mut(off) {
            *x = v;
        }
    }
    b
}

#[test]
fn files_and_damaged_copies_match_the_javascript() {
    let o = oracle();
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 60);
    let mut all_bad = Vec::new();
    let (mut ok, mut errs) = (0, 0);
    for (n, c) in cases.iter().enumerate() {
        let file = c["file"].as_str().unwrap_or("");
        let mut bytes = data(file);
        assert!(!bytes.is_empty(), "fixture {file}");
        if c.get("mut").is_some() {
            bytes = mutate(&bytes, &c["mut"]);
        }
        let mode = if c["mode"].as_str() == Some("ours") { Mode::Ours } else { Mode::CachedFirst };
        let got = digest(&bytes, mode);
        if c.get("error").is_some() {
            errs += 1
        } else {
            ok += 1
        }
        let mut bad = Vec::new();
        same(
            &got,
            c,
            &format!("case{n}({file} {})", c.get("mut").map_or(String::new(), |m| m.to_string().chars().take(60).collect())),
            &mut bad,
        );
        // the expected digest carries `file`, `mut` and `mode` keys of its own
        bad.retain(|b| !b.contains(".file:") && !b.contains(".mut:") && !b.contains(".mode:"));
        all_bad.extend(bad.into_iter().take(6));
    }
    assert!(
        all_bad.is_empty(),
        "{} (ok {ok}, errors {errs}):\n{}",
        all_bad.len(),
        all_bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(ok >= 30 && errs >= 10);
}

#[test]
fn hostile_starts_match_the_javascript() {
    let o = oracle();
    let hs: [&[u8]; 5] = [
        b"",
        &[0u8; 31],
        b"3D Geometry File Format        1 padpadpadpad",
        b"3D Geometry File Format       xx padpadpadpad",
        b"3D Geometry File Format      999 padpadpadpad",
    ];
    let want = o["hostile"].as_array().cloned().unwrap_or_default();
    assert_eq!(want.len(), 5);
    for (i, b) in hs.iter().enumerate() {
        let got = digest(b, Mode::CachedFirst);
        let mut bad = Vec::new();
        same(&got, &want[i], &format!("hostile{i}"), &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
    }
}

#[test]
fn words_match_the_javascript() {
    let o = oracle();
    for k in ["textDot", "oldBrep", "curveProxy", "nope", "subd"] {
        assert_eq!(Value::String(kind_words(k)), o["words"][format!("k:{k}")], "{k}");
    }
    for k in ["nurbsSurface", "extrusion:trims", "planeSurface:trims", "zzz"] {
        assert_eq!(Value::String(surface_words(k)), o["words"][format!("s:{k}")], "{k}");
    }
}

#[test]
fn unit_table_matches_the_javascript() {
    let o = oracle();
    let units = o["units"].as_object().cloned().unwrap_or_default();
    assert_eq!(units.len(), 25);
    for (k, v) in units {
        let id: u32 = k.parse().unwrap_or(999);
        let (name, metres) = cc_io_m3d::dm3_read::units_of(id).unwrap_or(("?", 0.0));
        assert_eq!(v[0].as_str(), Some(name), "{k}");
        assert!((v[1].as_f64().unwrap_or(0.0) - metres).abs() <= 1e-9 * metres.abs().max(1.0), "{k}");
    }
    assert!(cc_io_m3d::dm3_read::units_of(11).is_none());
}

#[test]
fn the_importer_entry_reads_a_file() {
    let bytes = data("g1");
    let scene = cc_io_m3d::dm3_import::read_3dm_file(&bytes).map_err(|e| e.to_string());
    let scene = scene.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(scene.items.len(), 9);
    assert_eq!(scene.metres, 1e-3);
    let s: Scene = open_3dm(&bytes, None, SceneOpts::default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(s.items.len(), 9);
    assert!(cc_io_m3d::dm3_import::read_3dm_file(b"3D Geometry File Format").is_err());
}
