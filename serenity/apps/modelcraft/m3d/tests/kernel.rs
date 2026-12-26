//! JS-oracle tests for `cc_m3d::model_kernel` and the starter-id rule of `defFromJSON` (model.js at modelcraft-v0.16.0,
//! Node): `starterFrom` on 23 values (hyphens and up to 40 characters are allowed), `rollId` on 14 numbers (plus the four
//! that roll to a random tag, checked by their form), `copyInto` on three runs of copies into one destination (welding at
//! 0.01 µm, mirrored matrices, paints), `flatMesh`, `copyOwnGeometry` and `clipDefs` (good and six bad clips).
//! Oracle: `node kern.mjs > data/kernel_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::def::Def;
use cc_m3d::file::{Fail, def_from_json, def_value};
use cc_m3d::i18n::t;
use cc_m3d::model::place;
use cc_m3d::model_kernel::*;
use cc_m3d::vec::{IDENT, M4, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/kernel_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn tr(x: f64, y: f64, z: f64) -> M4 {
    translation([x, y, z])
}
fn s3(a: f64, b: f64, c: f64) -> M4 {
    let mut m = IDENT;
    m[0] = a;
    m[5] = b;
    m[10] = c;
    m
}
fn e() -> cc_m3d::Error {
    cc_m3d::Error::Type
}

#[test]
fn starter_and_roll() {
    let o = oracle(ORACLE);
    for r in list(&o["starter"]) {
        let mut d = Def::new("d1", "group", "");
        def_from_json(&mut d, &json!({"starter": r[0]}), Fail::Plain).expect("reads");
        assert_eq!(json!(d.starter), r[1], "starter {}", r[0]);
    }
    for r in list(&o["roll"]) {
        let n = match &r[0] {
            Value::String(s) if s == "NaN" => f64::NAN,
            Value::String(s) => s.parse().unwrap_or(f64::NAN),
            Value::Null => 0.0,
            v => v.as_f64().unwrap_or(f64::NAN),
        };
        same(&json!(roll_id(n)), &r[1], &format!("rollId {}", r[0]));
    }
    for r in list(&o["rollSpecial"]) {
        let n = r[0].as_f64().unwrap_or(0.0);
        let got = roll_id(n);
        let tag = ((got - 1.0) / TAG_SPAN).floor();
        assert!(got % TAG_SPAN == 1.0 && (1.0..=4_294_967_294.0).contains(&tag), "rollId {n} gave {got}");
        assert!(tag != (n / TAG_SPAN).floor() && tag != ((n - 1.0) / TAG_SPAN).floor(), "rollId {n} kept the tag");
    }
    // a refused tag is drawn again, as in the JS
    let mut draws = vec![0u32, 4_294_967_295, 1, 7].into_iter();
    let got = roll_id_with(2_097_152.0, &mut || draws.next().unwrap_or(9));
    assert_eq!(got, 7.0 * TAG_SPAN + 1.0, "tags 0, 4294967295 (out of range) and 1 (the tag of n) are drawn again; 7 is taken");
}

fn sum(d: &Def) -> Value {
    json!({
        "verts": d.verts.iter().map(|(id, p)| json!([id, p[0], p[1], p[2]])).collect::<Vec<_>>(),
        "edges": d.edges.iter().map(|(id, e)| json!([id, e.a, e.b, e.soft, e.hidden])).collect::<Vec<_>>(),
        "faces": d.faces.iter().map(|(id, f)| json!([id, f.loops, f.color, f.hidden])).collect::<Vec<_>>(),
        "next": d.next,
    })
}

fn pair() -> (Model, String, String) {
    let mut m = Model::new();
    let (mut g1, mut g2) = (String::new(), String::new());
    m.change("s", |m| {
        g1 = build_shape(m, "box", "b")?;
        g2 = build_shape(m, "sphere", "s")?;
        Ok(())
    })
    .expect("build");
    {
        let d = m.def_mut(&g1).expect("g1");
        if let Some(f) = d.faces.values_mut().next() {
            f.color = Some("#ff0000".into());
        }
        if let Some(f) = d.faces.values_mut().nth(1) {
            f.hidden = true;
        }
        if let Some(x) = d.edges.values_mut().next() {
            x.soft = true;
        }
        if let Some(x) = d.edges.values_mut().nth(1) {
            x.hidden = true;
        }
    }
    (m, g1, g2)
}

#[test]
fn copies() {
    let o = oracle(ORACLE);
    let (m, g1, g2) = pair();
    same(&sum(m.def(&g1).expect("g1")), &o["copyMeta"]["g1"], "g1");
    same(&sum(m.def(&g2).expect("g2")), &o["copyMeta"]["g2"], "g2");
    let runs: Vec<Vec<(&str, M4, Option<&str>)>> = vec![
        vec![
            (&g1, IDENT, None),
            (&g1, tr(1e-9, 0.0, 0.0), None),
            (&g1, tr(3.0, 0.0, 0.0), Some("#00ff00")),
            (&g1, s3(-1.0, 1.0, 1.0), Some("img:a|1,0,0,0,0,1,0,0|")),
        ],
        vec![(&g2, IDENT, Some("#123456")), (&g2, tr(0.5, 0.0, 0.0), None), (&g1, s3(1.0, -2.0, 3.0), None)],
        vec![
            (&g1, tr(1e-9, 1e-9, 0.0), None),
            (&g1, tr(4.9e-9, 0.0, 0.0), None),
            (&g1, tr(5e-9, 0.0, 0.0), None),
            (&g1, tr(1.5e-8, 0.0, 0.0), None),
        ],
    ];
    for (i, (run, want)) in runs.iter().zip(list(&o["copy"])).enumerate() {
        let mut dst = Def::new("dst", "group", "");
        let mut grid = CopyGrid::default();
        for (k, (src, mat, paint)) in run.iter().enumerate() {
            copy_into(&mut dst, &mut grid, m.def(src).expect("src"), mat, *paint);
            same(&sum(&dst), &want["steps"][k], &format!("copy run {i} step {k}"));
        }
    }
    let mut dst = Def::new("x", "group", "");
    copy_own_geometry(m.def(&g1).expect("g1"), &mut dst).expect("own");
    same(&def_value(&dst), &o["own"][0], "copyOwnGeometry");
}

#[test]
fn flat() {
    let o = oracle(ORACLE);
    let mut m = Model::new();
    let mut grp = String::new();
    m.change("s", |m| {
        let a = build_shape(m, "box", "a")?;
        let s = build_shape(m, "sphere", "s")?;
        grp = m.new_def("group", Some("grp"));
        place(m.def_mut(&grp).ok_or_else(e)?, &a, &tr(0.0, 0.0, 0.0));
        let si = place(m.def_mut(&grp).ok_or_else(e)?, &s, &tr(3.0, 0.0, 0.0));
        if let Some(i) = m.def_mut(&grp).ok_or_else(e)?.insts.get_mut(si) {
            i.color = Some("#336699".into());
        }
        place(m.def_mut("root").ok_or_else(e)?, &grp, &tr(0.0, 0.0, 0.0));
        place(m.def_mut("root").ok_or_else(e)?, &grp, &s3(1.0, 1.0, -1.0));
        Ok(())
    })
    .expect("build");
    assert_eq!(json!(grp), o["flatIn"]["grp"]);
    let r = flat_mesh(&m, &grp).expect("flat");
    same(&json!([r.loose, r.dropped]), &json!([o["flat"][0]["loose"], o["flat"][0]["dropped"]]), "flatMesh counts");
    same(&r.mesh.to_json(), &o["flat"][0]["mesh"], "flatMesh mesh");
}

#[test]
fn clips() {
    let o = oracle(ORACLE);
    let (top, defs) = clip_defs(&o["clipIn"]).expect("clip");
    let got = json!({"ok": true, "top": def_value(&top), "defs": defs.iter().map(|(k, d)| json!([k, def_value(d)])).collect::<Vec<_>>()});
    same(&got, &o["clip"][0], "clipDefs");
    for r in list(&o["clipBad"]) {
        let clip = if r[0]["defs"] == json!("many") {
            json!({"format": "modelcraft-clip", "version": 1, "top": o["clipIn"]["top"], "defs": vec![json!({"id": "d1"}); 10001]})
        } else {
            r[0].clone()
        };
        let Err(err) = clip_defs(&clip) else { panic!("clip {} was accepted", r[0]) };
        let key = r[1].as_str().unwrap_or_default();
        assert_eq!(err.to_string(), t(key, &[]), "clipDefs error for {}", r[0]);
    }
}
