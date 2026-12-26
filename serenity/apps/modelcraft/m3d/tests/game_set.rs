//! JS-oracle tests for `cc_m3d::game_set` (game-set.js at modelcraft-v0.16.0, Node, on real `Model`s): `cleanBase` on 12
//! strings, `planSet` + `collect` on 22 models (sets with LOD and collision parts, name clashes, twins, members, loose
//! selections, mirrored and singular matrices, shared copies, hidden parts, painted and image-painted faces, empty and flat
//! objects) and `workOut` on each with eight share/collision settings (reduced levels, boxes, hulls, loose pieces, the
//! 'small', 'flat' and 'pieces' refusals), and `loosePieces`. Triangles and levels are compared by count and by two
//! weighted sums of their numbers. Oracle: `node gs.mjs > data/game_set_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::def::GroupMods;
use cc_m3d::game_set::*;
use cc_m3d::model::place;
use cc_m3d::ops::{Sel, add_polygon, rect_pts};
use cc_m3d::vec::{IDENT, M4, mmul, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/game_set_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn t(x: f64, y: f64, z: f64) -> M4 {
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
/// A shape of the beginner's shelf placed in the root; (placement id, definition id).
fn room(m: &mut Model, shape: &str, name: &str, mat: M4) -> cc_m3d::Res<(f64, String)> {
    let d = build_shape(m, shape, name)?;
    let iid = place(m.def_mut("root").ok_or_else(e)?, &d, &mat);
    Ok((iid, d))
}
fn isel(id: f64) -> Sel {
    Sel::new("i", id)
}

type Build = fn(&mut Model) -> cc_m3d::Res<Vec<Sel>>;

fn builders() -> Vec<(&'static str, Build)> {
    vec![
        ("one", |m| Ok(vec![isel(room(m, "box", "Crate", IDENT)?.0)])),
        ("sphere2", |m| {
            let a = room(m, "sphere", "Ball", IDENT)?.0;
            let b = room(m, "box", "Ball_LOD0", t(5.0, 0.0, 0.0))?.0;
            Ok(vec![isel(a), isel(b)])
        }),
        ("dup", |m| {
            let a = room(m, "box", "Crate", IDENT)?.0;
            let b = room(m, "box", "Crate", t(3.0, 0.0, 0.0))?.0;
            Ok(vec![isel(a), isel(a), isel(b)])
        }),
        ("clash", |m| {
            room(m, "box", "Crate_LOD0", t(9.0, 0.0, 0.0))?;
            room(m, "box", "Crate_2_LOD0", t(11.0, 0.0, 0.0))?;
            room(m, "box", "Crate_LOD1", t(12.0, 0.0, 0.0))?;
            Ok(vec![isel(room(m, "box", "Crate", t(1.0, 0.0, 0.0))?.0)])
        }),
        ("set", |m| {
            let a = room(m, "sphere", "Rock_LOD0", IDENT)?.0;
            room(m, "box", "Rock_LOD1", t(3.0, 0.0, 0.0))?;
            room(m, "box", "UCX_Rock_01", t(5.0, 0.0, 0.0))?;
            room(m, "box", "Other", t(7.0, 0.0, 0.0))?;
            Ok(vec![isel(a)])
        }),
        ("member", |m| {
            room(m, "sphere", "Rock_LOD0", IDENT)?;
            Ok(vec![isel(room(m, "box", "Rock_LOD1", t(3.0, 0.0, 0.0))?.0)])
        }),
        ("twin", |m| {
            let a = room(m, "sphere", "Rock_LOD0", IDENT)?.0;
            room(m, "box", "Rock_LOD0", t(3.0, 0.0, 0.0))?;
            room(m, "box", "Rock_LOD1", t(5.0, 0.0, 0.0))?;
            Ok(vec![isel(a)])
        }),
        ("loose", |m| Ok(vec![isel(room(m, "box", "A", IDENT)?.0), Sel::new("f", 1.0)])),
        ("none", |_| Ok(vec![])),
        ("none2", |m| {
            room(m, "box", "A", IDENT)?;
            Ok(vec![isel(99999.0)])
        }),
        ("empty", |m| {
            let d = m.new_def("component", Some("Void"));
            Ok(vec![isel(place(m.def_mut("root").ok_or_else(e)?, &d, &IDENT))])
        }),
        ("mirror", |m| Ok(vec![isel(room(m, "box", "M", mmul(&t(2.0, 0.0, 0.0), &s3(-2.0, 1.0, 3.0)))?.0)])),
        ("singular", |m| Ok(vec![isel(room(m, "box", "S", s3(1.0, 1.0, 0.0))?.0)])),
        ("shared", |m| {
            let (a, d) = room(m, "box", "Sh", IDENT)?;
            place(m.def_mut("root").ok_or_else(e)?, &d, &t(4.0, 0.0, 0.0));
            Ok(vec![isel(a)])
        }),
        ("hiddenPart", |m| {
            let (a, d) = room(m, "sphere", "Hp", IDENT)?;
            let inner = build_shape(m, "box", "inner")?;
            let dd = m.def_mut(&d).ok_or_else(e)?;
            let ii = place(dd, &inner, &t(0.0, 0.0, 3.0));
            if let Some(i) = dd.insts.get_mut(ii) {
                i.hidden = true;
            }
            place(dd, &inner, &t(0.0, 0.0, -3.0));
            Ok(vec![isel(a)])
        }),
        ("painted", |m| {
            let (a, d) = room(m, "sphere", "P", IDENT)?;
            for (i, f) in m.def_mut(&d).ok_or_else(e)?.faces.values_mut().enumerate() {
                if i % 3 == 0 {
                    f.color = Some("#ff0000".into());
                }
            }
            if let Some(i) = m.def_mut("root").ok_or_else(e)?.insts.get_mut(a) {
                i.color = Some("#00ff00".into());
            }
            Ok(vec![isel(a)])
        }),
        ("uvpaint", |m| {
            let (a, d) = room(m, "box", "U", IDENT)?;
            for f in m.def_mut(&d).ok_or_else(e)?.faces.values_mut() {
                f.color = Some("img:abc|1,0,0,0,0,1,0,0|x".into());
            }
            Ok(vec![isel(a)])
        }),
        ("stacked", |m| {
            let (a, d) = room(m, "box", "St", IDENT)?;
            m.def_mut(&d).ok_or_else(e)?.mods = Some(GroupMods { src: "d1".into(), ops: vec![] });
            Ok(vec![isel(a)])
        }),
        ("far", |m| Ok(vec![isel(room(m, "sphere", "Far", t(1e6, -3e5, 7.0))?.0)])),
        ("pieces", |m| {
            let d = m.new_def("component", Some("Pcs"));
            let s = build_shape(m, "sphere", "s")?;
            for i in 0..4 {
                place(m.def_mut(&d).ok_or_else(e)?, &s, &t(f64::from(i) * 5.0, 0.0, 0.0));
            }
            Ok(vec![isel(place(m.def_mut("root").ok_or_else(e)?, &d, &IDENT))])
        }),
        ("manypieces", |m| {
            let d = m.new_def("component", Some("Mp"));
            let s = build_shape(m, "box", "s")?;
            for i in 0..34 {
                place(m.def_mut(&d).ok_or_else(e)?, &s, &t(f64::from(i) * 5.0, 0.0, 0.0));
            }
            Ok(vec![isel(place(m.def_mut("root").ok_or_else(e)?, &d, &IDENT))])
        }),
        ("flat", |m| {
            let d = m.new_def("component", Some("Fl"));
            add_polygon(m.def_mut(&d).ok_or_else(e)?, &rect_pts([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0, 2.0), None)?;
            Ok(vec![isel(place(m.def_mut("root").ok_or_else(e)?, &d, &IDENT))])
        }),
    ]
}

fn sm_f(a: &[f64]) -> Value {
    json!({"n": a.len(), "sum": a.iter().sum::<f64>(), "w": a.iter().enumerate().map(|(i, y)| y * (i % 7 + 1) as f64).sum::<f64>()})
}
fn sm_u(a: &[u32]) -> Value {
    sm_f(&a.iter().map(|x| f64::from(*x)).collect::<Vec<_>>())
}
fn strs(a: &[String]) -> Value {
    let d: std::collections::HashSet<&String> = a.iter().collect();
    json!({"n": a.len(), "str": a.len(), "nul": 0, "distinct": d.len()})
}
/// The shape of the oracle's `trisSm`: only the fields the oracle holds are compared.
fn check_sm(got: &Value, want: &Value, ctx: &str) {
    if want.is_null() {
        assert!(got.is_null(), "{ctx}: expected none, got {got}");
        return;
    }
    for k in ["n", "sum", "w"] {
        if want.get(k).is_some_and(|w| w.as_f64().is_some_and(|x| x != 0.0)) || k == "n" {
            same(&got[k], &want[k], &format!("{ctx}.{k}"));
        }
    }
}
fn check_tris(positions: &[f64], indices: &[u32], paints: Option<Value>, uvs: Option<&[f64]>, want: &Value, ctx: &str) {
    check_sm(&sm_f(positions), &want["positions"], &format!("{ctx} positions"));
    check_sm(&sm_u(indices), &want["indices"], &format!("{ctx} indices"));
    match (&paints, want["paints"].is_null()) {
        (None, true) => {}
        (Some(p), false) => {
            same(&p["n"], &want["paints"]["n"], &format!("{ctx} paints n"));
            same(&p["distinct"], &want["paints"]["distinct"], &format!("{ctx} paints distinct"));
        }
        (p, _) => panic!("{ctx}: paints {p:?} vs {}", want["paints"]),
    }
    match (uvs, want["uvs"].is_null()) {
        (None, true) => {}
        (Some(u), false) => check_sm(&sm_f(u), &want["uvs"], &format!("{ctx} uvs")),
        _ => panic!("{ctx}: uvs differ"),
    }
}

#[test]
fn clean_and_loose() {
    let o = oracle(ORACLE);
    for r in list(&o["clean"]) {
        assert_eq!(json!(clean_base(r[0].as_str().unwrap_or_default())), r[1], "cleanBase {}", r[0]);
    }
    let l = &o["looseIn"];
    let pos: Vec<f64> = list(&l["positions"]).iter().filter_map(Value::as_f64).collect();
    let idx: Vec<u32> = list(&l["indices"]).iter().filter_map(|x| x.as_u64().map(|v| v as u32)).collect();
    same(&json!(loose_pieces(&pos, &idx)), &o["loose"], "loosePieces");
    same(&json!(loose_pieces(&[], &[])), &o["loose0"], "loosePieces empty");
}

#[test]
fn plans_and_work() {
    let o = oracle(ORACLE);
    let cases = list(&o["cases"]);
    for ((label, f), want) in builders().into_iter().zip(&cases) {
        assert_eq!(want["label"], json!(label));
        let mut m = Model::new();
        let mut sel = Vec::new();
        m.change(label, |m| {
            sel = f(m)?;
            Ok(())
        })
        .expect("build");
        let w = &want["plan"];
        let plan = match plan_set(&m, &[], &sel) {
            Ok(p) => {
                assert_eq!(w["ok"], json!(true), "{label}: plan ok");
                p
            }
            Err((code, name)) => {
                assert_eq!(w["ok"], json!(false), "{label}: plan refused with {code}");
                assert_eq!(w["code"], json!(code), "{label}");
                assert_eq!(w["name"], json!(name), "{label}");
                continue;
            }
        };
        let wi = list(&w["items"]);
        assert_eq!(plan.len(), wi.len(), "{label}: items");
        for (it, wt) in plan.iter().zip(&wi) {
            let ctx = format!("{label} item");
            assert_eq!(json!(it.base), wt["base"], "{ctx} base");
            assert_eq!(json!(it.renamed), wt["renamed"], "{ctx} renamed");
            assert_eq!(json!(it.shown), wt["shown"], "{ctx} shown");
            same(&json!(it.shared), &wt["shared"], &ctx);
            same(&json!(it.old), &wt["old"], &ctx);
            same(&json!(it.linear), &wt["linear"], &ctx);
            let paints = it
                .tris
                .paints
                .as_ref()
                .map(|p| json!({"n": p.len(), "distinct": p.iter().flatten().collect::<std::collections::HashSet<_>>().len()}));
            check_tris(&it.tris.positions, &it.tris.indices, paints, it.tris.uvs.as_deref(), &wt["tris"], &ctx);
        }
        let settings: [(&[f64], &str); 8] = [
            (&[], "none"),
            (&[0.5], "none"),
            (&[0.5, 0.25, 0.1], "box"),
            (&[0.3], "hull"),
            (&[], "pieces"),
            (&[0.9, 0.2, 0.2, 0.2, 0.2], "none"),
            (&[0.0001], "none"),
            (&[2.0], "none"),
        ];
        for (ww, (shares, coll)) in list(&want["work"]).iter().zip(settings) {
            let ctx = format!("{label} work {shares:?} {coll}");
            match work_out(&plan, shares, coll) {
                Ok(items) => {
                    assert_eq!(ww["ok"], json!(true), "{ctx}");
                    for (it, wi) in items.iter().zip(list(&ww["items"])) {
                        assert_eq!(it.levels.len(), list(&wi["levels"]).len(), "{ctx} levels");
                        for (l, wl) in it.levels.iter().zip(list(&wi["levels"])) {
                            check_tris(&l.positions, &l.indices, l.paints.as_ref().map(|p| strs(p)), l.uvs.as_deref(), &wl, &ctx);
                        }
                        assert_eq!(it.shapes.len(), list(&wi["shapes"]).len(), "{ctx} shapes");
                        for (s, ws) in it.shapes.iter().zip(list(&wi["shapes"])) {
                            check_sm(&sm_f(&s.iter().flatten().flatten().copied().collect::<Vec<_>>()), &ws, &ctx);
                        }
                    }
                }
                Err((code, name, n)) => {
                    assert_eq!(ww["ok"], json!(false), "{ctx}: refused with {code}");
                    assert_eq!(ww["code"], json!(code), "{ctx}");
                    assert_eq!(ww["name"], json!(name), "{ctx}");
                    if !n.is_nan() {
                        same(&json!(n), &ww["n"], &ctx);
                    }
                }
            }
        }
    }
}
