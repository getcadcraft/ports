//! JS-oracle tests for `cc_m3d::trace_frames` (trace-frames.js of ModelCraft 0.17.0, run under Node on a real `Model`): the board's axes, the video plan,
//! the onion opacity, free names, the picture budget, finding a frame, cleaning the list, collecting a drawing, and copying and clearing a drawing.
//! The model holds two tracings (three and two frames) and a drawing in them: edges (one soft, one hidden), a face, a curve with its spline, a nested
//! group and a component. `buildTracing` is not ported (it files the frames in an outliner folder), so the oracle's model, built by it, is read from the file.
//! Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node o_trace.mjs data/trace_frames_oracle.json`.

mod m4common;
use cc_m3d::Model;
use cc_m3d::trace_frames::*;
use m4common::same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/trace_frames_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn p3(v: &Value) -> [f64; 3] {
    let n = |i: usize| v[i].as_f64().unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn model(o: &Value) -> Model {
    let mut m = Model::new();
    let j: Value = serde_json::from_str(o["text"].as_str().unwrap_or("")).expect("model text");
    m.set_images(&o["images"]);
    m.load(&j, false).expect("load");
    m
}
fn defs(m: &Model) -> Value {
    Value::Array(
        m.defs
            .values()
            .map(|d| {
                json!({
                    "id": d.id, "name": d.name, "kind": d.kind,
                    "verts": d.verts.iter().map(|(id, p)| json!([id, p[0], p[1], p[2]])).collect::<Vec<_>>(),
                    "edges": d.edges.iter().map(|(id, e)| json!([id, e.a, e.b, e.soft, e.curve, e.hidden])).collect::<Vec<_>>(),
                    "faces": d.faces.iter().map(|(id, f)| json!([id, f.loops, f.color, f.hidden])).collect::<Vec<_>>(),
                    "insts": d.insts.iter().map(|(id, i)| json!([id, i.def, i.m.to_vec(), i.hidden])).collect::<Vec<_>>(),
                    "splines": d.splines.iter().map(|(k, s)| json!([k, s.pts, s.closed, s.segs])).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}
fn frames_of(r: &Value) -> Vec<Frame> {
    list(&r["frames"])
        .iter()
        .map(|f| Frame {
            tag: f["tag"].as_str().unwrap_or("").into(),
            pic: f["pic"].as_str().unwrap_or("").into(),
            image: f["image"].as_str().unwrap_or("").into(),
            delay_ms: f["delayMs"].as_f64().unwrap_or(0.0),
        })
        .collect()
}
fn tracing_value(t: &Tracing) -> Value {
    json!({
        "name": t.name, "w": t.w, "h": t.h, "loop": t.loop_count, "folder": t.folder, "o": t.o, "u": t.u, "v": t.v, "width": t.width, "height": t.height,
        "frames": t.frames.iter().map(|f| json!({"tag": f.tag, "pic": f.pic, "image": f.image, "delayMs": f.delay_ms})).collect::<Vec<_>>(),
    })
}

#[test]
fn axes_plan_onion_width_and_names() {
    let o = oracle();
    for c in list(&o["axes"]) {
        let q = &c["o"];
        let eye = if q["eye"].is_array() { p3(&q["eye"]) } else { [0.0, -1.0, 0.0] };
        let target = if q["target"].is_array() { p3(&q["target"]) } else { [0.0, 0.0, 0.0] };
        let normal = q["normal"].is_array().then(|| p3(&q["normal"]));
        let a = board_axes(c["k"].as_str().unwrap_or(""), eye, target, normal);
        same(&json!({"u": a.u, "v": a.v, "n": a.n}), &c["r"], &format!("axes {c}"));
    }
    for c in list(&o["delays"]) {
        let d: Vec<f64> = list(&c["d"]).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        let p = video_plan(&d);
        same(&json!({"fps": p.fps, "counts": p.counts, "seconds": p.seconds}), &c["r"], &format!("plan {c}"));
    }
    for c in list(&o["onion"]) {
        let r = onion_opacity(c["s"].as_f64().unwrap_or(0.0), c["d"].as_f64().unwrap_or(0.0));
        let got = if r.is_finite() { json!(r) } else { json!("@inf") };
        same(&got, &c["r"], "onion");
    }
    for c in list(&o["width"]) {
        same(&json!(default_width(c[0].as_f64().unwrap_or(0.0))), &c[1], "width");
    }
    let m = model(&o);
    let names: Vec<String> = ["Run", "run 2", "Walk"].iter().map(|s| s.to_string()).collect();
    for c in list(&o["names"]) {
        let n = match &c["n"] {
            Value::String(s) if s == "@undef" => None,
            Value::String(s) => Some(s.clone()),
            // null and 0 are falsy: `String(name || 'GIF')`
            _ => None,
        };
        assert_eq!(free_name(&m, &names, n.as_deref()), c["r"].as_str().unwrap_or(""), "name {c}");
    }
}

#[test]
fn budget_and_find_frame() {
    let o = oracle();
    let m = model(&o);
    let have: Vec<String> = m.images_json().iter().map(|(_, i)| i.data.clone()).collect();
    let one = |k: usize| format!("Q{k:06}");
    let cases: Vec<Vec<String>> = vec![
        vec![],
        vec!["QUJD".into()],
        vec![have[0].clone()],
        vec!["QUJD".into(), "QUJD".into(), "REVG".into()],
        vec!["A".repeat(25_000_000)],
        vec![have[0].clone(), "A".repeat(25_000_000)],
        (0..300).map(one).collect(),
        (0..251).map(one).collect(),
        (0..252).map(one).collect(),
        (0..5).map(|i| format!("{i}{}", "A".repeat(23_000_000))).collect(),
    ];
    let want = list(&o["budget"]);
    assert_eq!(cases.len(), want.len());
    for (a, w) in cases.iter().zip(&want) {
        assert_eq!(a.len() as i64, w["n"].as_i64().unwrap_or(-1));
        assert_eq!(over_budget(&m, a), w["r"].as_str(), "budget {w}");
    }
    for c in list(&o["find"]) {
        let got = find_frame(&m, c["f"]["tag"].as_str().unwrap_or(""), c["f"]["pic"].as_str().unwrap_or(""));
        let got = got.map(|f| json!({"iid": f.iid, "def": f.def, "picIid": f.pic_iid}));
        same(&got.unwrap_or(Value::Null), &c["r"], &format!("find {c}"));
    }
    // the records `buildTracing` made, read back through the list cleaner
    let rec = frames_of(&o["rec"]);
    assert_eq!(rec.len(), 3);
}

#[test]
fn the_list_from_a_file() {
    let o = oracle();
    let m = model(&o);
    let rows = list(&o["clean"]);
    assert_eq!(rows.len(), 42);
    let mut kept = 0;
    for (i, c) in rows.iter().enumerate() {
        let got: Vec<Value> = clean_tracings(&c["in"], &m).iter().map(tracing_value).collect();
        kept += got.len();
        same(&Value::Array(got), &c["out"], &format!("clean {i}"));
    }
    assert!(kept >= 30, "{kept}");
}

#[test]
fn drawings_copied_and_cleared() {
    let o = oracle();
    let m = model(&o);
    let rec = frames_of(&o["rec"]);
    let rec2 = frames_of(&o["rec2"]);
    let all: Vec<&Frame> = rec.iter().chain(rec2.iter()).collect();
    let want = list(&o["draw"]);
    assert_eq!(all.len(), want.len());
    for (f, w) in all.iter().zip(&want) {
        let at = find_frame(&m, &f.tag, &f.pic).expect("frame");
        let d = collect_drawing(&m, &at.def, &f.pic);
        let got = json!({
            "f": f.tag,
            "has": m.def(&at.def).is_some_and(|x| has_drawing(x, &f.pic)),
            "segs": d.segs,
            "faces": d.faces.iter().map(|x| json!({"loops": x.loops, "color": x.color})).collect::<Vec<_>>(),
        });
        same(&got, w, &format!("draw {}", f.tag));
    }
    let mut copied = 0;
    for c in list(&o["copies"]) {
        let (from, to) = (c["from"].as_u64().unwrap_or(0) as usize, c["to"].as_u64().unwrap_or(0) as usize);
        let mut q = model(&o);
        let a = find_frame(&q, &rec[from].tag, &rec[from].pic).expect("from").def;
        let b = find_frame(&q, &rec[to].tag, &rec[to].pic).expect("to").def;
        copy_drawing(&mut q, &a, &rec[from].pic, &b, 0);
        same(&defs(&q), &c["defs"], &format!("copy {from}->{to}"));
        copy_drawing(&mut q, &a, &rec[from].pic, &b, 0);
        same(&defs(&q), &c["again"], &format!("copy again {from}->{to}"));
        copied += 1;
    }
    assert_eq!(copied, 4);
    for c in list(&o["clears"]) {
        let i = c["i"].as_u64().unwrap_or(0) as usize;
        let mut q = model(&o);
        let a = find_frame(&q, &rec[i].tag, &rec[i].pic).expect("frame").def;
        clear_drawing(&mut q, &a, &rec[i].pic);
        same(&defs(&q), &c["defs"], &format!("clear {i}"));
        let has = find_frame(&q, &rec[i].tag, &rec[i].pic).and_then(|f| q.def(&f.def).map(|d| has_drawing(d, &rec[i].pic)));
        assert_eq!(has, c["has"].as_bool(), "has after clear {i}");
    }
}
