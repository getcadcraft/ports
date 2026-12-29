//! shapes-shelf-resize.js (0.17.0), its standalone functions, against the JS under node. Oracle data:
//! tests/data/resize_oracle.json, made with `JSAPP=<ModelCraft 0.17.0 app folder> node resize_oracle.mjs > resize_oracle.json`
//! (the script runs a copy of the module with one export line added, so that linearSame, unscaled, workedOut, boxThrough, sideKey,
//! carryPaint and samePaint can be called; the meshes are painted boxes). Every expected value is what the JS returned.

use cc_m3d::def::Def;
use cc_m3d::mesh_ws::Mesh;
use cc_m3d::shelf_resize::{
    StudSizes, WholeResult, WorkedFlags, box_through, carry_paint, fill, linear_same, same_paint, side_key, unscaled, whole_line,
    whole_say, worked_out,
};
use cc_m3d::vec::{BBox, M4};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/resize_oracle.json")).unwrap_or(Value::Null)
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn all_close(got: &[f64], want: &Value, at: &str) {
    let w = want.as_array().cloned().unwrap_or_default();
    assert_eq!(got.len(), w.len(), "{at}: length");
    for (i, (g, x)) in got.iter().zip(w.iter()).enumerate() {
        assert!(close(*g, num(x)), "{at}[{i}]: {g} vs {x}");
    }
}
const I: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
fn with(m: M4, i: usize, v: f64) -> M4 {
    let mut o = m;
    o[i] = v;
    o
}
const ROT: M4 = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 6.0, 7.0, 1.0];

#[test]
fn matrices_agree_with_the_js() {
    let o = oracle();
    let big = with(I, 0, 1000.0);
    let pairs: Vec<(&str, M4, M4)> = vec![
        ("id_id", I, I),
        ("id_rot", I, ROT),
        ("near", I, with(I, 5, 1.0 + 5e-10)),
        ("far", I, with(I, 5, 1.0 + 2e-9)),
        ("big", big, with(big, 0, 1000.0 + 5e-7)),
        ("big3", big, with(big, 0, 1000.0 + 5e-5)),
        ("trans", I, with(I, 12, 99.0)),
        ("nan", I, with(I, 1, f64::NAN)),
        ("nan2", with(I, 1, f64::NAN), with(I, 1, f64::NAN)),
    ];
    for (k, a, b) in pairs {
        assert_eq!(json!(linear_same(&a, &b)), o["linearSame"][k], "linearSame {k}");
    }
    let ms: Vec<(&str, M4)> = vec![
        ("id", I),
        ("scaled", [2.0, 0.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 1.0, 2.0, 3.0, 1.0]),
        ("zero", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
        ("rot", [0.0, 2.0, 0.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 6.0, 7.0, 1.0]),
        ("skew", [1.0, 1.0, 0.0, 0.0, 3.0, 4.0, 0.0, 0.0, 0.0, 0.0, 1e-3, 0.0, 0.0, 0.0, 0.0, 1.0]),
        ("nan", with(I, 1, f64::NAN)),
    ];
    for (k, m) in &ms {
        let (u, len) = unscaled(m);
        all_close(&u, &o["unscaled"][*k]["m"], &format!("unscaled {k}"));
        all_close(&len, &o["unscaled"][*k]["len"], &format!("unscaled {k} len"));
    }
    let bx = BBox { min: [-1.0, -2.0, 0.0], max: [3.0, 2.0, 5.0] };
    let mats: Vec<(&str, M4)> = vec![
        ("id", I),
        ("rot", ROT),
        ("scaled", ms[1].1),
        ("neg", [-1.0, 0.0, 0.0, 0.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
        ("persp", with(I, 3, 0.1)),
    ];
    for (k, m) in mats {
        let r = box_through(&m, &bx);
        all_close(&r.min, &o["boxThrough"][k]["min"], &format!("boxThrough {k} min"));
        all_close(&r.max, &o["boxThrough"][k]["max"], &format!("boxThrough {k} max"));
    }
}

#[test]
fn worked_out_agrees_with_the_js() {
    let o = oracle();
    let cases: Vec<(&str, Def, WorkedFlags)> = {
        let d = || Def::new("d1", "group", "g");
        let mut dyn_ = d();
        dyn_.dyn_ = Some(cc_m3d::def::Dyn { src: "x".into(), size: vec![], values: None });
        let mut mods = d();
        mods.mods = Some(cc_m3d::def::GroupMods { src: "d1".into(), ops: vec![] });
        let mut cuts = d();
        cuts.cuts = vec![cc_m3d::openings::CutRec { at: vec![], front: vec![], back: vec![], jambs: vec![] }];
        let mut stands = d();
        stands.stands = Some(cc_m3d::stands_on::Stands { on: String::new(), back: String::new(), fit: false, margin: 0.0, cut: None });
        let f = WorkedFlags::default();
        vec![
            ("plain", d(), f),
            ("dyn", dyn_, f),
            ("mods", mods, f),
            ("cuts", cuts, f),
            ("nocuts", d(), f),
            ("drawing", d(), WorkedFlags { drawing: true, ..f }),
            ("made", d(), WorkedFlags { made: true, ..f }),
            ("stands", stands, f),
            ("meshmods", d(), f),
            ("meshmods2", d(), WorkedFlags { mesh_mods: true, ..f }),
        ]
    };
    for (k, d, f) in cases {
        assert_eq!(json!(worked_out(&d, f)), o["workedOut"][k], "workedOut {k}");
    }
}

fn t(k: &str, vars: &[(&str, String)]) -> String {
    if vars.is_empty() {
        k.to_string()
    } else {
        format!("{k}{{{}}}", vars.iter().map(|(n, v)| format!("\"{n}\":{v}")).collect::<Vec<_>>().join(","))
    }
}
fn sh(k: &str, vars: &[(&str, String)]) -> String {
    if k == "sh.stud.made-pieces" { fill("{across} × {along} studs", vars) } else { t(k, vars) }
}

#[test]
fn status_lines_agree_with_the_js() {
    let o = oracle();
    let l = |nx, ny, plates| whole_line(&StudSizes { nx, ny, plates }, &t, &sh);
    let want = o["line"].as_array().cloned().unwrap_or_default();
    assert_eq!(json!(l(2.0, 4.0, Some(3.0))), want[0]);
    assert_eq!(json!(l(1.0, 16.0, None)), want[1]);
    assert_eq!(json!(l(2.5, 4.0, Some(0.0))), want[2]);
    assert_eq!(json!(sh("sh.stud.made-pieces", &[("across", "2".into()), ("along", "4".into())])), o["shword"]);
    let made = WholeResult { made: Some(StudSizes { nx: 2.0, ny: 4.0, plates: Some(3.0) }), ..Default::default() };
    let pieces = WholeResult { made: Some(StudSizes { nx: 3.0, ny: 5.0, plates: None }), ..Default::default() };
    let group = |r: &WholeResult| WholeResult { group: true, ..r.clone() };
    let left = |n, why| WholeResult { left: Some((n, why)), ..Default::default() };
    let plain = WholeResult { plain: true, ..Default::default() };
    let cases: Vec<(&str, Vec<WholeResult>)> = vec![
        ("single_made", vec![made.clone()]),
        ("single_plain", vec![plain.clone()]),
        ("two", vec![made.clone(), pieces.clone()]),
        ("pieces_last", vec![made.clone(), pieces.clone()]),
        ("group", vec![group(&made), group(&made), plain.clone()]),
        ("mixed", vec![group(&made), left(3.0, "copies"), left(2.0, "worked"), plain.clone()]),
        ("leftonly", vec![left(4.0, "worked")]),
        ("left0", vec![left(0.0, "copies"), made.clone()]),
        ("groupplain", vec![WholeResult { plain: true, group: true, ..Default::default() }]),
    ];
    for (k, r) in cases {
        let got = whole_say(&r, &t, &sh);
        assert_eq!(json!(got), o["say"][k], "wholeSay {k}");
    }
    assert!(whole_say(&[], &t, &sh).is_none());
    assert_eq!(o["say"]["empty"]["threw"], 1);
}

fn box3(m: &mut Mesh, b: [f64; 6], mats: [i32; 6]) {
    let [x0, y0, z0, x1, y1, z1] = b;
    let pts = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
    let v: Vec<i32> = pts.iter().map(|p| m.add_vertex(p[0], p[1], p[2])).collect();
    let faces = [[0usize, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
    for (i, f) in faces.iter().enumerate() {
        let _ = m.add_face(&f.iter().map(|&j| v[j]).collect::<Vec<_>>(), mats[i]);
    }
}
fn mk(b: [f64; 6], mats: [i32; 6], paints: &[&str]) -> Mesh {
    let mut m = Mesh::new();
    for p in paints {
        let _ = m.paint_index(p);
    }
    box3(&mut m, b, mats);
    m
}
fn describe(m: &Mesh) -> Value {
    json!((0..m.nf as i32).map(|f| if m.face_dead(f) { json!("dead") } else { json!(m.face_paint(f)) }).collect::<Vec<_>>())
}

#[test]
fn paint_follows_the_side_like_the_js() {
    let o = oracle();
    let paints = ["#ff0000", "#00ff00", "#0000ff"];
    let none = [-1; 6];
    let cases: Vec<(&str, [f64; 6], [i32; 6], [f64; 6])> = vec![
        ("carry_all", [0.0, 0.0, 0.0, 1.0, 2.0, 3.0], [0, 1, 2, 0, 1, 2], [0.0, 0.0, 0.0, 2.0, 4.0, 6.0]),
        ("carry_none", [0.0, 0.0, 0.0, 1.0, 2.0, 3.0], none, [0.0, 0.0, 0.0, 2.0, 4.0, 6.0]),
        ("carry_some", [0.0, 0.0, 0.0, 1.0, 2.0, 3.0], [0, -1, -1, 1, -1, 2], [-1.0, -1.0, 0.0, 3.0, 3.0, 1.0]),
    ];
    for (k, fb, fm, tb) in cases {
        let from = mk(fb, fm, &paints);
        let mut to = mk(tb, none, &[]);
        carry_paint(&from, &mut to);
        let mut to2 = mk(tb, none, &[]);
        same_paint(&from, &mut to2);
        let w = &o["paint"][k];
        assert_eq!(describe(&to), w["carry"], "{k}: carry");
        assert_eq!(describe(&to2), w["same"], "{k}: same");
        assert_eq!(json!(to.paints), w["paints"], "{k}: paints");
        let bb = from.bounds().map(|b| BBox { min: b.min, max: b.max }).unwrap_or(BBox { min: [0.0; 3], max: [0.0; 3] });
        for f in 0..6 {
            let (key, area) = side_key(&from, f, &bb);
            assert_eq!(json!(key), w["key"][f as usize][0], "{k}: sideKey {f}");
            assert!(close(area, num(&w["key"][f as usize][1])), "{k}: area {f}");
        }
    }
    // a different face count: samePaint falls back to carryPaint
    let from = mk([0.0, 0.0, 0.0, 1.0, 2.0, 3.0], [0, 1, 2, 0, 1, 2], &paints);
    let mut to = Mesh::new();
    box3(&mut to, [0.0, 0.0, 0.0, 2.0, 4.0, 6.0], none);
    to.add_vertex(9.0, 9.0, 9.0);
    let v: Vec<i32> = (0..3).map(|i| to.add_vertex(f64::from(i) * 10.0, 0.0, 50.0)).collect();
    let _ = to.add_face(&v, -1);
    same_paint(&from, &mut to);
    assert_eq!(describe(&to), o["paint"]["same_fallback"]);
    // a face that looks no way along an axis
    let mut m = Mesh::new();
    let (a, b, c) = (m.add_vertex(0.0, 0.0, 0.0), m.add_vertex(1.0, 1.0, 0.0), m.add_vertex(0.0, 1.0, 1.0));
    let _ = m.paint_index("#123456");
    let _ = m.add_face(&[a, b, c], 0);
    let bb = m.bounds().map(|b| BBox { min: b.min, max: b.max }).unwrap_or(BBox { min: [0.0; 3], max: [0.0; 3] });
    let (key, area) = side_key(&m, 0, &bb);
    assert_eq!(json!(key), o["paint"]["round"][0]);
    assert!(close(area, num(&o["paint"]["round"][1])));
}
