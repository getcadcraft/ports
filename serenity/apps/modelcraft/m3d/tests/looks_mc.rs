//! JS-oracle tests for `cc_m3d::select_look_mc` (select-look-mc.js) and `cc_m3d::scene_pictures` (scene-pictures.js) at
//! modelcraft-v0.16.0, Node, on real definitions and models: `sameLookFaces` on eight definitions (painted, hidden
//! faces, loose faces, a missing id) and seven selections each, `sharpEdges` on the same eight at 15 limits (negative,
//! 89.9, 90.0000001, 180, 200, NaN, Infinity; soft and hidden edges, an open border, an edge of three faces), the model
//! fingerprint `modelMark` on nine models (empty, shapes, painted with hidden faces and placement colours, nested,
//! soft edges, a definition inside itself, a missing definition, hostile numbers, sections) and the picture ids.
//! Oracle: `node looks.mjs > data/looks_oracle.json` (this file is new; tests/looks.rs is the FP14 one, untouched) (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::def::Inst;
use cc_m3d::model::{Section, place};
use cc_m3d::ops::{add_polygon, rect_pts};
use cc_m3d::paint::paint_faces;
use cc_m3d::scene_pictures::*;
use cc_m3d::select_look_mc::*;
use cc_m3d::vec::{IDENT, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/looks_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn rect(d: &mut cc_m3d::Def, o: [f64; 3], u: [f64; 3], v: [f64; 3], w: f64, h: f64) -> cc_m3d::Res<()> {
    add_polygon(d, &rect_pts(o, u, v, w, h), None)?;
    Ok(())
}

#[test]
fn selections() {
    let o = oracle(ORACLE);
    let mut m = Model::new();
    let mut defs: Vec<(&str, String)> = Vec::new();
    m.change("d", |m| {
        for (k, s) in [("box", "box"), ("cyl", "cylinder"), ("sph", "sphere"), ("roof", "roof"), ("cone", "cone")] {
            defs.push((k, build_shape(m, s, &k[..1])?));
        }
        let bid = defs[0].1.clone();
        let fb = m.def(&bid).ok_or(cc_m3d::Error::Type)?.faces.key_vec();
        let bd = m.def_mut(&bid).ok_or(cc_m3d::Error::Type)?;
        paint_faces(bd, &fb[0..2], Some("#ff0000"))?;
        paint_faces(bd, &fb[2..3], Some("mat:glass"))?;
        if let Some(f) = bd.faces.get_mut(fb[3]) {
            f.hidden = true;
        }
        let rid = defs[3].1.clone();
        let fr = m.def(&rid).ok_or(cc_m3d::Error::Type)?.faces.key_vec();
        paint_faces(m.def_mut(&rid).ok_or(cc_m3d::Error::Type)?, &fr[0..2], Some("#00ff00"))?;
        let loose = m.new_def("group", Some("loose"));
        let d = m.def_mut(&loose).ok_or(cc_m3d::Error::Type)?;
        rect(d, [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 1.0)?;
        rect(d, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 1.0, 1.0)?;
        rect(d, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 1.0, 1.0)?;
        defs.push(("loose", loose));
        let tri = m.new_def("group", Some("tri"));
        let d = m.def_mut(&tri).ok_or(cc_m3d::Error::Type)?;
        rect(d, [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 1.0)?;
        rect(d, [0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 1.0, 1.0)?;
        rect(d, [0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0, 1.0)?;
        rect(d, [0.0; 3], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0, 1.0)?;
        defs.push(("tri", tri));
        let he = build_shape(m, "box", "he")?;
        let es = m.def(&he).ok_or(cc_m3d::Error::Type)?.edges.key_vec();
        let hd = m.def_mut(&he).ok_or(cc_m3d::Error::Type)?;
        if let Some(e) = hd.edges.get_mut(es[0]) {
            e.hidden = true;
        }
        if let Some(e) = hd.edges.get_mut(es[1]) {
            e.soft = true;
        }
        defs.push(("he", he));
        Ok(())
    })
    .expect("defs");
    let named = |k: &str| defs.iter().find(|d| d.0 == k).map(|d| d.1.clone()).expect("def");
    for r in list(&o["same"]) {
        let k = r[0].as_str().unwrap_or("");
        let d = m.def(&named(k)).expect("def");
        let sel: Vec<f64> = list(&r[1]).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        same(&json!(same_look_faces(d, &sel)), &r[2], &format!("sameLookFaces {k} {}", r[1]));
    }
    for r in list(&o["sharp"]) {
        let k = r[0].as_str().unwrap_or("");
        let d = m.def(&named(k)).expect("def");
        let deg = match &r[1] {
            Value::String(s) if s == "NaN" => f64::NAN,
            Value::String(_) => f64::INFINITY,
            x => x.as_f64().unwrap_or(f64::NAN),
        };
        let got: Vec<Value> = sharp_edges(d, deg).iter().map(|(id, turn)| json!({"id": id, "turn": turn})).collect();
        same(&Value::Array(got), &r[2], &format!("sharpEdges {k} {}", r[1]));
    }
}

fn marks() -> Vec<(&'static str, Model)> {
    let mut out = Vec::new();
    let mut build = |label: &'static str, f: &dyn Fn(&mut Model) -> cc_m3d::Res<()>| {
        let mut m = Model::new();
        m.change(label, |m| f(m)).expect("build");
        out.push((label, m));
    };
    build("empty", &|_| Ok(()));
    build("boxes", &|m| {
        for (i, s) in ["box", "cylinder", "cone", "sphere", "roof"].iter().enumerate() {
            let d = build_shape(m, s, &format!("x{i}"))?;
            place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &d, &translation([i as f64 * 2.0, 0.0, 0.0]));
        }
        Ok(())
    });
    build("painted", &|m| {
        let d = build_shape(m, "box", "p")?;
        let f = m.def(&d).ok_or(cc_m3d::Error::Type)?.faces.key_vec();
        let dd = m.def_mut(&d).ok_or(cc_m3d::Error::Type)?;
        paint_faces(dd, &f[0..1], Some("#123456"))?;
        if let Some(x) = dd.faces.get_mut(f[1]) {
            x.hidden = true;
        }
        let r = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        let i = place(r, &d, &IDENT);
        if let Some(x) = r.insts.get_mut(i) {
            x.color = Some("#abcdef".into());
        }
        let j = place(r, &d, &translation([3.0, 0.0, 0.0]));
        if let Some(x) = r.insts.get_mut(j) {
            x.color = Some("mat:wood".into());
        }
        Ok(())
    });
    build("nested", &|m| {
        let d = build_shape(m, "cone", "n")?;
        let c = m.new_def("component", Some("C"));
        let cd = m.def_mut(&c).ok_or(cc_m3d::Error::Type)?;
        place(cd, &d, &translation([0.0, 1.0, 0.0]));
        place(cd, &d, &translation([0.0, 2.0, 0.0]));
        let c2 = m.new_def("component", Some("C2"));
        place(m.def_mut(&c2).ok_or(cc_m3d::Error::Type)?, &c, &translation([5.0, 0.0, 0.0]));
        let r = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        place(r, &c2, &IDENT);
        place(r, &c, &translation([0.0, 0.0, 9.0]));
        Ok(())
    });
    build("softedges", &|m| {
        let d = build_shape(m, "sphere", "sp")?;
        place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &d, &IDENT);
        Ok(())
    });
    build("cycle", &|m| {
        let c = m.new_def("component", Some("Cy"));
        let d = build_shape(m, "box", "cb")?;
        let cd = m.def_mut(&c).ok_or(cc_m3d::Error::Type)?;
        place(cd, &d, &IDENT);
        place(cd, &c, &translation([1.0, 0.0, 0.0]));
        place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &c, &IDENT);
        Ok(())
    });
    build("missingdef", &|m| {
        let d = build_shape(m, "box", "q")?;
        let r = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        place(r, &d, &IDENT);
        r.insts.set(77.0, Inst::new("nothing".to_string(), IDENT));
        Ok(())
    });
    build("hostile", &|m| {
        let d = m.new_def("group", Some("h"));
        rect(m.def_mut(&d).ok_or(cc_m3d::Error::Type)?, [0.123456789, 1e-7, -0.00000049], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1e5, 3e-6)?;
        place(
            m.def_mut("root").ok_or(cc_m3d::Error::Type)?,
            &d,
            &[1e9, 0.0, 0.0, 0.0, 0.0, 1e-9, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1e6, -1e6, 1e-6, 1.0],
        );
        Ok(())
    });
    build("sections", &|m| {
        let d = build_shape(m, "box", "s")?;
        place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &d, &IDENT);
        m.sections.set(1.0, Section { p: [0.0, 0.0, 0.5], n: [0.0, 0.0, 1.0], name: "a".into() });
        m.sections.set(2.0, Section { p: [1.5, 0.0, 0.0], n: [1.0, 0.0, 0.0], name: "b".into() });
        Ok(())
    });
    out
}

#[test]
fn marks_and_pids() {
    let o = oracle(ORACLE);
    let want = list(&o["mark"]);
    let got = marks();
    assert_eq!(want.len(), got.len());
    for (w, (label, m)) in want.iter().zip(&got) {
        assert_eq!(w[0], json!(label));
        assert_eq!(json!(model_mark(m)), w[1], "modelMark {label}");
    }
    // the picture ids: 'p' + the session tag + the count in base 36; the session was random in the oracle run
    let first = o["pid"][1][1][0].as_str().unwrap_or("");
    let session = &first[1..first.len() - 1];
    let n = u32::from_str_radix(session, 36).expect("session");
    let mut p = Pids::new(n);
    let ids: Vec<String> = (0..3).map(|_| p.next()).collect();
    assert_eq!(json!(ids), o["pid"][1][1]);
    assert_eq!(PIC_MAX_CHARS, 20000.0);
    assert_eq!(PIC_WIDTH, 240.0);
}
