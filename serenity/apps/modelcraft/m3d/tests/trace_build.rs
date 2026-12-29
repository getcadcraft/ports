//! `buildTracing` of trace-frames.js and the Outliner folders of model.js (0.17.0), against the JS run under Node on a real `Model`: seven boards (camera,
//! ground, plane, tilted, 12, 100 frames, default words, two on one model), what `addFolder`, `renameFolder`, `folderTree`, `moveFolder`, `setFolder`,
//! `lockedFolder` and `deleteFolder` do or refuse, and a file with bad folders read (duplicates, a loop, a missing parent, a bad id, a placement in a
//! missing folder). Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_trace_build.mjs tests/data/trace_build_oracle.json`.

mod m4common;
use cc_m3d::Model;
use cc_m3d::trace_frames::{NewFrame, board_axes, build_tracing, default_words};
use m4common::same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/trace_build_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn defs(m: &Model) -> Value {
    Value::Array(
        m.defs
            .values()
            .map(|d| {
                json!({
                    "id": d.id, "name": d.name, "kind": d.kind,
                    "verts": d.verts.iter().map(|(id, p)| json!([id, p[0], p[1], p[2]])).collect::<Vec<_>>(),
                    "faces": d.faces.iter().map(|(id, f)| json!([id, f.loops, f.color, f.hidden])).collect::<Vec<_>>(),
                    "insts": d.insts.iter().map(|(id, i)| json!([id, i.def, i.m.to_vec(), i.hidden, i.tag, i.folder])).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}
fn folders(m: &Model) -> Value {
    Value::Array(
        m.folders.iter().map(|f| json!({ "id": f.id, "name": f.name, "parent": f.parent, "open": f.open, "locked": f.locked })).collect(),
    )
}
/// The file text's keys this port writes the same as the JS (the 0.15 and 0.16 keys, such as `sectionHatch`, are not written by it yet): the units, the
/// next id, the tags and the folders.
fn text(m: &mut Model) -> Value {
    keep(&serde_json::from_str(&m.to_json_string(false)).expect("model text"))
}
fn keep(v: &Value) -> Value {
    let mut o = serde_json::Map::new();
    for k in ["units", "nextId", "tags", "folders"] {
        if let Some(x) = v.get(k) {
            o.insert(k.to_string(), x.clone());
        }
    }
    Value::Object(o)
}
fn words(k: &str, f: &[(&str, &str)]) -> String {
    let get = |n: &str| f.iter().find(|(x, _)| *x == n).map_or("", |(_, v)| *v).to_string();
    match k {
        "folder" => format!("Trace {}", get("name")),
        "frame" => format!("f{}", get("n")),
        _ => format!("Pic {}", get("name")),
    }
}
fn new_frames(m: &mut Model, n: usize, avg: Option<&str>, every: bool) -> Vec<NewFrame> {
    let png = "iVBORw0KGgo";
    (0..n)
        .map(|i| {
            let data = format!("{png}{}", "AAAA".repeat(i + 1));
            let image = m.add_image(&format!("f{i}"), "image/png", &data, None).expect("image");
            let avg = if every {
                avg.map(str::to_string)
            } else if i % 2 == 1 {
                avg.map(str::to_string)
            } else {
                None
            };
            NewFrame { image, avg, delay_ms: 100.0 + i as f64 }
        })
        .collect()
}
fn tracing_value(t: &cc_m3d::trace_frames::Tracing) -> Value {
    json!({
        "name": t.name, "w": t.w, "h": t.h, "loop": t.loop_count, "folder": t.folder, "o": t.o, "u": t.u, "v": t.v, "width": t.width, "height": t.height,
        "frames": t.frames.iter().map(|f| json!({ "tag": f.tag, "delayMs": f.delay_ms, "pic": f.pic, "image": f.image })).collect::<Vec<_>>(),
    })
}

#[test]
fn boards_are_built_as_the_js_builds_them() {
    let o = oracle();
    let cases = list(&o["cases"]);
    assert_eq!(cases.len(), 7);
    for c in &cases {
        let label = c["label"].as_str().unwrap_or("");
        let mut m = Model::new();
        let avg = Some("#808080");
        let res: Vec<Value> = m
            .change("trace", |m| {
                let mut all = Vec::new();
                let mut go = |m: &mut Model,
                              name: &str,
                              n: usize,
                              every_avg: Option<&str>,
                              every: bool,
                              w: f64,
                              h: f64,
                              width: f64,
                              axes,
                              lp: Option<f64>,
                              wf: bool| {
                    let fr = new_frames(m, n, every_avg, every);
                    let t = if wf {
                        build_tracing(m, name, &fr, w, h, width, &axes, lp, &words)
                    } else {
                        build_tracing(m, name, &fr, w, h, width, &axes, lp, &default_words)
                    }?;
                    all.push(tracing_value(&t));
                    Ok::<(), cc_m3d::Error>(())
                };
                match label {
                    "camera" => go(
                        m,
                        "Run",
                        3,
                        avg,
                        false,
                        64.0,
                        32.0,
                        0.64,
                        board_axes("camera", [0.0, -3.0, 1.0], [0.0; 3], None),
                        Some(0.0),
                        true,
                    )?,
                    "ground" => {
                        go(m, "Walk", 2, avg, false, 10.0, 10.0, 0.1, board_axes("ground", [0.0; 3], [0.0; 3], None), Some(3.0), true)?
                    }
                    "plane" => go(
                        m,
                        "Wall",
                        12,
                        avg,
                        false,
                        30.0,
                        90.0,
                        2.0,
                        board_axes("plane", [0.0, -1.0, 0.0], [0.0; 3], Some([0.0, 1.0, 0.0])),
                        Some(0.0),
                        true,
                    )?,
                    "tilted" => go(
                        m,
                        "Tilt",
                        2,
                        avg,
                        false,
                        40.0,
                        40.0,
                        1.0,
                        board_axes("plane", [5.0; 3], [0.0; 3], Some([1.0, 1.0, 1.0])),
                        None,
                        true,
                    )?,
                    "hundred" => go(
                        m,
                        "Many",
                        100,
                        Some("#102030"),
                        true,
                        8.0,
                        8.0,
                        0.08,
                        board_axes("ground", [0.0; 3], [0.0; 3], None),
                        Some(0.0),
                        true,
                    )?,
                    "default words" => go(
                        m,
                        "Dflt",
                        2,
                        avg,
                        false,
                        16.0,
                        9.0,
                        1.6,
                        board_axes("camera", [4.0, 0.0, 2.0], [0.0; 3], None),
                        Some(0.0),
                        false,
                    )?,
                    _ => {
                        let g = board_axes("ground", [0.0; 3], [0.0; 3], None);
                        go(m, "A", 2, avg, false, 4.0, 4.0, 1.0, g, Some(0.0), true)?;
                        go(m, "a", 2, avg, false, 4.0, 4.0, 1.0, g, Some(0.0), true)?;
                    }
                }
                Ok(all)
            })
            .expect(label);
        let want = &c["rec"];
        let got = if label == "two boards" { Value::Array(res) } else { res.into_iter().next().unwrap_or(Value::Null) };
        // the oracle's "two boards" second one has the first one's word for its name
        same(&got, want, label);
        same(&defs(&m), &c["defs"], &format!("{label} defs"));
        same(&folders(&m), &c["folders"], &format!("{label} folders"));
        let tags: Vec<Value> =
            m.tags.iter().map(|g| if g.hidden { json!({ "name": g.name, "hidden": true }) } else { json!({ "name": g.name }) }).collect();
        same(&Value::Array(tags), &c["tags"], &format!("{label} tags"));
        // the images are the ones the JS made; the file text (undo and save read it) holds the same folders, tags and placements
        let want_text = keep(&c["text"].as_str().map(|s| serde_json::from_str::<Value>(s).unwrap_or(Value::Null)).unwrap_or(Value::Null));
        same(&text(&mut m), &want_text, &format!("{label} file text"));
    }
}

#[test]
fn folders_do_what_the_js_does() {
    let o = oracle();
    let log = list(&o["log"]);
    let mut m = Model::new();
    let mut got: Vec<Value> = Vec::new();
    let key = |e: &cc_m3d::Error| e.to_string();
    let r = m.change("folders", |m| {
        let mut push = |what: &str, r: Result<Value, cc_m3d::Error>| match r {
            Ok(v) => got.push(json!({ "what": what, "r": v })),
            Err(e) => got.push(json!({ "what": what, "err": key(&e) })),
        };
        push("add", m.add_folder("Kitchen", None).map(Value::from));
        push("add again", m.add_folder("kitchen", None).map(Value::from));
        push("add under", m.add_folder("Sinks", Some("F1")).map(Value::from));
        push("add under gone", m.add_folder("X", Some("F99")).map(Value::from));
        push("add empty", m.add_folder("   ", None).map(Value::from));
        push("add long", m.add_folder(&"y".repeat(200), Some("F3")).map(Value::from));
        push("rename", m.rename_folder("F2", "Pantry").map(|_| Value::Null));
        push("rename empty", m.rename_folder("F2", " ").map(|_| Value::Null));
        push("rename gone", m.rename_folder("F42", "Z").map(|_| Value::Null));
        push("rename taken", m.rename_folder("F2", "kitchen").map(|_| Value::Null));
        let mut tree: Vec<String> = m.folder_tree("F1").into_iter().collect();
        tree.sort();
        push("tree", Ok(json!(tree)));
        push("tree gone", Ok(json!(m.folder_tree("F77").into_iter().collect::<Vec<_>>())));
        push("move into itself", m.move_folder("F1", Some("F3")).map(|_| Value::Null));
        push("move to top", m.move_folder("F3", None).map(|_| Value::Null));
        push("move gone", m.move_folder("F3", Some("F55")).map(|_| Value::Null));
        push("move under", m.move_folder("F3", Some("F1")).map(|_| Value::Null));
        let d = m.new_def("group", Some("G"));
        let a = cc_m3d::model::place(m.root_mut().ok_or(cc_m3d::Error::Msg(String::new()))?, &d, &cc_m3d::vec::translation([0.0; 3]));
        let b =
            cc_m3d::model::place(m.root_mut().ok_or(cc_m3d::Error::Msg(String::new()))?, &d, &cc_m3d::vec::translation([1.0, 0.0, 0.0]));
        push("setFolder", m.set_folder("root", &[a, b], Some("F3")).map(|_| Value::Null));
        push("setFolder gone", m.set_folder("root", &[a, b], Some("F99")).map(|_| Value::Null));
        push("setFolder out", m.set_folder("root", &[b], None).map(|_| Value::Null));
        push("lockedFolder none", Ok(m.locked_folder("F3").map_or(Value::Null, |f| json!(f.id))));
        if let Some(f) = m.folders.iter_mut().find(|f| f.id == "F1") {
            f.locked = true;
        }
        push("lockedFolder", Ok(m.locked_folder("F3").map_or(Value::Null, |f| json!(f.id))));
        let lock_of = |m: &Model, iid: f64| {
            m.root()
                .and_then(|r| r.insts.get(iid))
                .and_then(|i| i.folder.as_deref())
                .and_then(|f| m.locked_folder(f))
                .map_or(Value::Null, |f| json!(f.id))
        };
        push("lockOf", Ok(lock_of(m, a)));
        push("lockOf free", Ok(lock_of(m, b)));
        push("delete", Ok(json!(m.delete_folder("F1"))));
        push("delete gone", Ok(json!(m.delete_folder("F1"))));
        Ok(())
    });
    r.expect("change");
    assert_eq!(got.len(), log.len());
    for (g, w) in got.iter().zip(&log) {
        let what = w["what"].as_str().unwrap_or("");
        assert_eq!(g["what"], w["what"]);
        match w["err"].as_str() {
            Some(k) => assert_eq!(g["err"].as_str(), Some(cc_m3d::i18n::t(k, &[]).as_str()), "{what}"),
            None => same(&g["r"], &w["r"], what),
        }
    }
    same(&defs(&m), &o["folders"]["defs"], "defs after the folders");
    let want = keep(&o["folders"]["text"].as_str().map(|s| serde_json::from_str::<Value>(s).unwrap_or(Value::Null)).unwrap_or(Value::Null));
    same(&text(&mut m), &want, "file text after the folders");
}

#[test]
fn a_file_with_bad_folders_is_cleaned() {
    let o = oracle();
    let mut m = Model::new();
    m.load(&o["read"]["input"], false).expect("load");
    same(&folders(&m), &o["read"]["folders"], "folders read");
    same(&defs(&m), &o["read"]["defs"], "defs read");
    let want = keep(&o["read"]["text"].as_str().map(|s| serde_json::from_str::<Value>(s).unwrap_or(Value::Null)).unwrap_or(Value::Null));
    same(&text(&mut m), &want, "file text read");
}
