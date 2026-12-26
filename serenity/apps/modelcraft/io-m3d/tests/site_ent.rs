//! io.js 0.16 `dxfEnt0` / `dxfEnt` / `dwgEnt0` / `dwgEnt` (the entity readers with layer, handle, attribute data,
//! dimension data and ACIS data), `acisGroup` and `placementPositions` against the JavaScript's own results.
//!
//! The oracle: `tests/data/site_ent_oracle.json`, written by `node gen-ents.mjs ents.json` (a script that imports a copy
//! of `modelcraft-0.16.0/app/io.js` with `export { dxfEnt0, dwgEnt0, dxfEnt, dwgEnt, acisGroup, NONE }` added): 65 DXF
//! entities and 60 DWG entities, normal and hostile (flipped extrusion, paper space, invisible, bad numbers, hatches of
//! every edge kind, dimensions of each kind with and without points, ACIS solids, prototype-like type names).
//! `tests/data/acis_group_oracle.json` (`node gen-acis.mjs`, same copy) holds what `acisGroup` makes of 12 bodies (flat, curved, holes,
//! repeated corners, out of reach, NaN) and what `placementPositions` returns for a model with mirrored, coloured and hidden
//! placements (the model as JSON, loaded by the Rust kernel).

use cc_io_m3d::site::{Ent, Text};
use cc_io_m3d::site_ent::{AcisBody, AcisFace, Ent16, Extra, acis_group, dwg_ent, dwg_ent0, dxf_ent, dxf_ent0, placement_positions};
use serde_json::{Map, Value, json};

mod common;
use common::same;

type Follow = Vec<(String, Vec<(f64, String)>)>;
type FollowRef<'a> = Vec<(String, Vec<(f64, &'a str)>)>;

const ORACLE: &str = include_str!("data/site_ent_oracle.json");

fn n(x: f64) -> Value {
    if x.is_nan() {
        json!("NaN")
    } else if x == f64::INFINITY {
        json!("Infinity")
    } else if x == f64::NEG_INFINITY {
        json!("-Infinity")
    } else {
        json!(x)
    }
}
fn p2(p: &[f64; 2]) -> Value {
    json!([n(p[0]), n(p[1])])
}
fn p3(p: &[f64; 3]) -> Value {
    json!([n(p[0]), n(p[1]), n(p[2])])
}
fn text(t: &Text) -> Value {
    let mut o = Map::new();
    o.insert("t".into(), json!("text"));
    o.insert("lines".into(), json!(t.lines));
    for (k, v) in [("h", t.h), ("wf", t.wf), ("oblique", t.oblique), ("rot", t.rot), ("x", t.x), ("y", t.y)] {
        o.insert(k.into(), n(v));
    }
    if let Some(a) = t.attach {
        o.insert("attach".into(), n(a));
        o.insert("width".into(), n(t.width));
        o.insert("spacing".into(), n(t.spacing));
    } else {
        for (k, v) in [("hAlign", t.h_align), ("vAlign", t.v_align), ("ax", t.ax), ("ay", t.ay)] {
            o.insert(k.into(), n(v));
        }
    }
    if t.mirror {
        o.insert("mirror".into(), json!(true));
    }
    Value::Object(o)
}
fn shape(e: &Ent16) -> Value {
    let mut o = Map::new();
    let mut put = |k: &str, v: Value| {
        o.insert(k.to_string(), v);
    };
    match &e.ent {
        Ent::Paper => put("t", json!("paper")),
        Ent::Nothing => put("t", json!("none")),
        Ent::Skip(w) => {
            if let Extra::Acis { typ, groups, handle } = &e.extra {
                put("t", json!("acis"));
                put("type", json!(typ));
                put("groups", json!(groups.iter().map(|(c, v)| json!([c, v])).collect::<Vec<_>>()));
                put("handle", json!(handle));
            } else if let Extra::AcisDwg { typ, acis } = &e.extra {
                put("t", json!("acis"));
                put("type", json!(typ));
                put("acis", acis.clone().unwrap_or(Value::Null));
            } else {
                put("t", json!("skip"));
                put("what", json!(w));
            }
        }
        Ent::Line(a, b) => {
            put("t", json!("line"));
            put("a", p2(a));
            put("b", p2(b));
        }
        Ent::Poly { vs, closed } => {
            put("t", json!("poly"));
            put("vs", Value::Array(vs.iter().map(|(p, b)| json!({"p": p2(p), "b": n(*b)})).collect()));
            put("closed", json!(closed));
        }
        Ent::Circle { c, r } => {
            put("t", json!("circle"));
            put("c", p2(c));
            put("r", n(*r));
        }
        Ent::Arc { c, r, a0, a1 } => {
            put("t", json!("arc"));
            put("c", p2(c));
            put("r", n(*r));
            put("a0", n(*a0));
            put("a1", n(*a1));
        }
        Ent::Insert { block, x, y, sx, sy, rot, cols, rows, dc, dr, attribs } => {
            put("t", json!("insert"));
            put("block", json!(block));
            for (k, v) in [("x", x), ("y", y), ("sx", sx), ("sy", sy), ("rot", rot), ("cols", cols), ("rows", rows), ("dc", dc), ("dr", dr)]
            {
                put(k, n(*v));
            }
            put("attribs", Value::Array(attribs.iter().map(text).collect()));
            let ad = match &e.extra {
                Extra::Insert { attr_data } => attr_data.iter().map(|(a, b)| json!([a, b])).collect(),
                _ => Vec::new(),
            };
            put("attrData", Value::Array(ad));
        }
        Ent::Curve { spline, pts, closed } => {
            put("t", json!("curve"));
            put("kind", json!(if *spline { "spline" } else { "ellipse" }));
            put("pts", Value::Array(pts.iter().map(p2).collect()));
            put("closed", json!(closed));
        }
        Ent::Face(pts) => {
            put("t", json!("face"));
            put("pts", Value::Array(pts.iter().map(p3).collect()));
        }
        Ent::Hatch(loops) => {
            put("t", json!("hatch"));
            put("loops", Value::Array(loops.iter().map(|l| Value::Array(l.iter().map(p2).collect())).collect()));
        }
        Ent::Text(t) => return finish(text(t), e),
        Ent::Dim(b) => {
            put("t", json!("dim"));
            put("block", json!(b));
            if let Extra::Dim { lin: Some(l) } = &e.extra {
                let ang = l.ang.map_or(Value::Null, n);
                put("lin", json!({"a": p2(&l.a), "b": p2(&l.b), "d": p2(&l.d), "ang": ang}));
            }
        }
    }
    finish(Value::Object(o), e)
}
fn finish(mut v: Value, e: &Ent16) -> Value {
    if let Some(o) = v.as_object_mut() {
        if let Some(l) = &e.layer {
            o.insert("layer".into(), json!(l));
        }
        if let Some(h) = &e.handle {
            o.insert("handle".into(), json!(h));
        }
    }
    v
}
/// `{ok: v}` / `{err: message}`.
fn res(r: cc_io_m3d::Res<Ent16>) -> Value {
    match r {
        Ok(e) => json!({"ok": shape(&e)}),
        Err(e) => json!({"err": e.to_string()}),
    }
}
fn strip_layer(mut v: Value) -> Value {
    if let Some(o) = v.get_mut("ok").and_then(Value::as_object_mut) {
        o.remove("layer");
        // an ACIS entity's own handle (upper case) is not the wrapper's
        if o.get("t") != Some(&json!("acis")) {
            o.remove("handle");
        }
    }
    v
}

#[test]
fn dxf_entities() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for (i, c) in o["dxf"].as_array().expect("dxf").iter().enumerate() {
        let typ = c["type"].as_str().expect("type");
        let g: Vec<(f64, String)> =
            c["g"].as_array().expect("g").iter().map(|p| (p[0].as_f64().expect("code"), p[1].as_str().expect("v").to_string())).collect();
        let gr: Vec<(f64, &str)> = g.iter().map(|(c, v)| (*c, v.as_str())).collect();
        let follow: Option<Follow> = c["follow"].as_array().map(|a| {
            a.iter()
                .map(|f| {
                    (
                        f[0].as_str().expect("t").to_string(),
                        f[1].as_array()
                            .expect("g")
                            .iter()
                            .map(|p| (p[0].as_f64().expect("code"), p[1].as_str().expect("v").to_string()))
                            .collect(),
                    )
                })
                .collect()
        });
        let fr: Option<FollowRef<'_>> =
            follow.as_ref().map(|f| f.iter().map(|(t, g)| (t.clone(), g.iter().map(|(c, v)| (*c, v.as_str())).collect())).collect());
        let top = c["top"].as_bool().expect("top");
        // dxf_ent0 has no layer or handle: the expectation of dxfEnt0 has none either
        let got0 = res(dxf_ent0(typ, &gr, fr.as_deref(), top));
        if let Err(e) = same(&strip_layer(c["r0"].clone()), &got0, &format!("dxfEnt0 #{i} {typ}")) {
            panic!("{e}");
        }
        let got = res(dxf_ent(typ, &gr, fr.as_deref(), top));
        if let Err(e) = same(&c["r"], &got, &format!("dxfEnt #{i} {typ}")) {
            panic!("{e}");
        }
    }
}

#[test]
fn dwg_entities() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for (i, c) in o["dwg"].as_array().expect("dwg").iter().enumerate() {
        let e = &c["e"];
        let got0 = res(dwg_ent0(e));
        if let Err(m) = same(&strip_layer(c["r0"].clone()), &got0, &format!("dwgEnt0 #{i}")) {
            panic!("{m}");
        }
        let got = res(dwg_ent(e));
        if let Err(m) = same(&c["r"], &got, &format!("dwgEnt #{i}")) {
            panic!("{m}");
        }
    }
}

const ACIS: &str = include_str!("data/acis_group_oracle.json");

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn pt(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn body(b: &Value) -> AcisBody {
    let list = |k: &str| b[k].as_array().expect(k).clone();
    AcisBody {
        positions: list("positions").iter().map(f).collect(),
        triangles: list("triangles").iter().map(|x| x.as_u64().expect("tri") as usize).collect(),
        face_of: list("faceOf").iter().map(|x| x.as_u64().expect("fo") as usize).collect(),
        faces: list("faces")
            .iter()
            .map(|fc| AcisFace {
                planar: fc["planar"].as_bool().expect("planar"),
                loops: fc["loops"].as_array().map(|gs| {
                    gs.iter()
                        .map(|g| g.as_array().expect("g").iter().map(|r| r.as_array().expect("r").iter().map(pt).collect()).collect())
                        .collect()
                }),
            })
            .collect(),
    }
}
fn dump(m: &cc_m3d::Model, id: &str) -> Value {
    let d = m.def(id).expect("def");
    json!({
        "name": d.name, "kind": d.kind,
        "verts": d.verts.iter().map(|(i, p)| json!([i, n(p[0]), n(p[1]), n(p[2])])).collect::<Vec<_>>(),
        "edges": d.edges.iter().map(|(i, e)| json!([i, e.a, e.b, e.soft])).collect::<Vec<_>>(),
        "faces": d.faces.iter().map(|(i, fc)| json!([i, fc.loops])).collect::<Vec<_>>(),
    })
}

#[test]
fn acis_groups() {
    let o: Value = serde_json::from_str(ACIS).expect("oracle");
    for c in o["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().expect("name");
        let b = body(&c["body"]);
        let typ = c["type"].as_str().expect("type");
        let big = c["scale"].as_str() == Some("big");
        let w = move |p: [f64; 3]| if big { [p[0] * 1e5, p[1], p[2]] } else { [p[0] * 0.001, p[1] * 0.001, p[2] * 0.001] };
        let mut model = cc_m3d::Model::new();
        let got = match acis_group(&mut model, &b, &w, typ) {
            Ok(id) => json!({"ok": dump(&model, &id)}),
            Err(e) => json!({"err": e.to_string()}),
        };
        if let Err(e) = same(&c["r"], &got, name) {
            panic!("{e}");
        }
    }
    // a second body of the same kind is named #2
    let mut model = cc_m3d::Model::new();
    let b = body(&o["cases"][0]["body"]);
    let w = |p: [f64; 3]| [p[0] * 0.001, p[1] * 0.001, p[2] * 0.001];
    let a = acis_group(&mut model, &b, &w, "3DSOLID").expect("first");
    let b2 = acis_group(&mut model, &b, &w, "3DSOLID").expect("second");
    assert_eq!(model.def(&a).expect("a").name, "3DSOLID#1");
    assert_eq!(model.def(&b2).expect("b").name, "3DSOLID#2");
}

#[test]
fn placement_positions_match() {
    let o: Value = serde_json::from_str(ACIS).expect("oracle");
    let mut model = cc_m3d::Model::new();
    model.load(&o["placement"]["model"], false).expect("load");
    for c in o["placement"]["cases"].as_array().expect("cases") {
        let ids: Option<Vec<String>> = c["ids"].as_array().map(|a| a.iter().map(|x| x.as_str().expect("id").to_string()).collect());
        let got = placement_positions(&model, ids.as_deref());
        let want: Vec<f64> = c["res"]["a"].as_array().expect("a").iter().map(f).collect();
        assert_eq!(got.len(), want.len(), "{:?}", c["ids"]);
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            assert!((f64::from(*g) - w).abs() <= 1e-6 * (1.0 + w.abs()), "{:?} #{i}: {g} vs {w}", c["ids"]);
        }
    }
}
