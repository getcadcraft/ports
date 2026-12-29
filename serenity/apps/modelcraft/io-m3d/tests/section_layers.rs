//! m3d/section-layers.js (cadcraft 0.17.0) against the JavaScript's own results.
//!
//! The oracle: `tests/data/section_layers_oracle.json`, written by
//! `node tests/data/section_layers_oracle.mjs > tests/data/section_layers_oracle.json` (the script imports
//! `app/m3d/section-layers.js` with `view-cut.js`, `earcut.js` and `section-styles.js` from `cadcraft-0.17.0` and runs it
//! over a box, a slab, a quarter-ring curved wall (soft edges), an open box and an empty definition, each under a plain, a
//! rotated and a mirrored matrix; hostile layer lists, assignments and build-up lists; 5 build-ups at 7 depths, flipped
//! and not; rays; polygon outlines). Floats compare to 1e-9.

use cc_io_m3d::section_layers::*;
use cc_io_m3d::view_cut::Plane;
use cc_m3d::def::{Def, Edge, Face};
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/section_layers_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).expect("oracle json")
}
fn num(x: f64) -> Value {
    if x.is_finite() {
        json!(x)
    } else if x.is_nan() {
        json!("NaN")
    } else if x > 0.0 {
        json!("Infinity")
    } else {
        json!("-Infinity")
    }
}
fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        Value::String(s) if s == "NaN" => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn p3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn m4(v: &Value) -> [f64; 16] {
    let mut m = [0.0; 16];
    for (i, x) in m.iter_mut().enumerate() {
        *x = f(&v[i]);
    }
    m
}
fn pv(p: [f64; 3]) -> Value {
    json!([num(p[0]), num(p[1]), num(p[2])])
}
/// Drop keys whose value is null (the JavaScript leaves them out or writes null: the same thing here).
fn strip(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), strip(x))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(strip).collect()),
        _ => v.clone(),
    }
}
fn check(got: &Value, want: &Value, what: &str) {
    if let Err(e) = same(&strip(want), &strip(got), what) {
        panic!("{e}");
    }
}
fn def_of(s: &Value) -> Def {
    let mut d = Def::new("d", "group", "d");
    for (i, v) in s["verts"].as_array().expect("verts").iter().enumerate() {
        d.verts.set((i + 1) as f64, p3(v));
    }
    for (i, l) in s["faces"].as_array().expect("faces").iter().enumerate() {
        let loops = l.as_array().expect("loops").iter().map(|lp| lp.as_array().expect("lp").iter().map(f).collect()).collect();
        d.faces.set((i + 1) as f64, Face { loops, color: None, hidden: false });
    }
    for (i, e) in s["soft"].as_array().expect("soft").iter().enumerate() {
        d.edges.set((i + 1) as f64, Edge { a: f(&e[0]), b: f(&e[1]), soft: true, curve: None, hidden: false });
    }
    d
}
fn layers_json(ls: &[Layer]) -> Value {
    Value::Array(
        ls.iter()
            .map(|l| {
                json!({"material": l.material, "thickness": match l.thickness { Thick::Rest => json!("rest"), Thick::M(x) => json!(x) }, "name": l.name})
            })
            .collect(),
    )
}
fn bu_json(b: &BuildUp) -> Value {
    json!({"name": b.name, "layers": layers_json(&b.layers)})
}
fn assign_json(a: &Assign) -> Value {
    json!({"name": a.name, "from": a.from.map(|f| json!({"p": pv(f.p), "n": pv(f.n)})), "flip": if a.flip { Some(true) } else { None }})
}
/// A build-up as the script wrote it (raw, not cleaned).
fn raw_bu(v: &Value) -> BuildUp {
    let layers = v["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .map(|l| Layer {
            material: l["material"].as_str().map(str::to_string),
            thickness: if l["thickness"] == json!("rest") { Thick::Rest } else { Thick::M(f(&l["thickness"])) },
            name: l["name"].as_str().map(str::to_string),
        })
        .collect();
    BuildUp { name: "B".into(), layers }
}
fn sum_tris(tris: &[[[f64; 3]; 3]]) -> Value {
    let (mut s, mut w) = (0.0, 0.0);
    for (i, t) in tris.iter().enumerate() {
        for p in t {
            for (k, x) in p.iter().enumerate() {
                s += x;
                w += x * ((i % 7) + 1) as f64 * (k + 1) as f64;
            }
        }
    }
    json!({"len": tris.len(), "sum": s, "wsum": w})
}
fn from_json(o: Option<From3>) -> Value {
    o.map(|f| json!({"p": pv(f.p), "n": pv(f.n)})).unwrap_or(Value::Null)
}

#[test]
fn cleaning_matches_the_javascript() {
    let o = oracle();
    for (i, inp) in o["clean"]["layers_in"].as_array().expect("in").iter().enumerate() {
        let got = clean_layers(inp).map(|l| layers_json(&l)).unwrap_or(Value::Null);
        check(&got, &o["clean"]["layers"][i], &format!("layers[{i}]"));
    }
    for (i, inp) in o["clean"]["bu_in"].as_array().expect("in").iter().enumerate() {
        let got = Value::Array(clean_build_ups(inp).iter().map(bu_json).collect());
        check(&got, &o["clean"]["bu"][i], &format!("bu[{i}]"));
    }
    for (i, inp) in o["clean"]["as_in"].as_array().expect("in").iter().enumerate() {
        let a = clean_assign(inp);
        check(&a.as_ref().map(assign_json).unwrap_or(Value::Null), &o["clean"]["as"][i], &format!("as[{i}]"));
        let w = a.as_ref().map(write_assign).unwrap_or(Value::Null);
        check(&w, &o["clean"]["written"][i], &format!("written[{i}]"));
    }
    let bus = clean_build_ups(&o["clean"]["bu_in"][0]);
    check(&write_build_ups(&bus), &o["clean"]["bu_written"], "bu_written");
}

#[test]
fn model_helpers_match_the_javascript() {
    let o = oracle();
    let m = &o["model"];
    let lay = json!([{"thickness": 0.1}, {"thickness": 0.2, "material": "mat:x"}]);
    let mut d = LayerData::default();
    d.def_assign.insert("d".into(), Assign { name: "W".into(), from: None, flip: false });
    d.inst_assign.insert(("d".into(), 1f64.to_bits()), Assign { name: "W".into(), from: None, flip: false });
    let mut res: Vec<Value> = Vec::new();
    let mut add = |d: &mut LayerData, name: &str, l: &Value| match add_build_up(&mut d.build_ups, name, l) {
        Some(i) => res.push(bu_json(&d.build_ups[i])),
        None => res.push(Value::Null),
    };
    add(&mut d, "W", &lay);
    add(&mut d, "W", &lay);
    add(&mut d, "  ", &lay);
    add(&mut d, "W", &json!([{"thickness": 1}]));
    let long = "x".repeat(70);
    add(&mut d, &long, &lay);
    add(&mut d, &long, &lay);
    res.push(json!(set_layers(&mut d.build_ups, "W", &json!([{"thickness": 3}, {"thickness": "rest"}]))));
    res.push(json!(set_layers(&mut d.build_ups, "nope", &lay)));
    res.push(json!(set_layers(&mut d.build_ups, "W", &json!([]))));
    for (a, b) in [("W", "W 2"), ("W", "Z"), ("W 2", "W 2"), ("W 2", "  "), ("W 2", "Build-up"), ("W 2", " Roof ")] {
        res.push(json!(rename_build_up(&mut d, a, b)));
    }
    // the script's results list starts with the build-up objects of the first calls (the same objects, later renamed)
    let want = m["results"].as_array().expect("results");
    for (i, w) in want.iter().enumerate() {
        if w.is_boolean() || w.is_null() {
            check(&res[i], w, &format!("results[{i}]"));
        }
    }
    let names: Vec<Value> = d.build_ups.iter().map(bu_json).collect();
    check(&Value::Array(names), &m["buildUps"], "buildUps");
    check(&json!({"name": d.def_assign["d"].name}), &m["defAssign"], "defAssign");
    check(&json!({"name": d.inst_assign[&("d".to_string(), 1f64.to_bits())].name}), &m["instAssign"], "instAssign");
    let by = [build_up_by_name(&d.build_ups, "Roof").map(bu_json), build_up_by_name(&d.build_ups, "zz").map(bu_json)];
    check(&json!(by), &m["byName"], "byName");
    let a = Assign { name: "a".into(), from: None, flip: false };
    let b = Assign { name: "b".into(), from: None, flip: false };
    let got = json!([
        assign_of(Some(&a), Some(&b)).map(|x| x.name.clone()),
        assign_of(Some(&a), None).map(|x| x.name.clone()),
        assign_of(None, None).map(|x| x.name.clone()),
        Value::Null
    ]);
    let wantn = json!(["b", "a", null, null]);
    check(&got, &wantn, "assignOf");
    let names: Vec<Value> = ["", "  ", "W", "Roof", &"x".repeat(80)].iter().map(|n| json!(free_name(&d.build_ups, n))).collect();
    check(&Value::Array(names), &m["names"], "free names");
    let mut full: Vec<BuildUp> = Vec::new();
    let mut made = 0;
    for i in 0..205 {
        if add_build_up(&mut full, &format!("n{i}"), &lay).is_some() {
            made += 1;
        }
    }
    check(&json!({"made": made, "len": full.len(), "last": full.last().map(|b| b.name.clone())}), &m["full"], "full");
}

#[test]
fn intervals_match_the_javascript() {
    let o = oracle();
    for (n, e) in o["intervals"].as_array().expect("iv").iter().enumerate() {
        let b = raw_bu(&e["b"]);
        let got: Vec<Value> = intervals(&b, f(&e["total"]), e["flip"] == json!(true))
            .iter()
            .map(|i| json!({"d0": num(i.d0), "d1": num(i.d1), "material": i.material, "name": i.name, "layer": i.layer, "thickness": num(i.thickness)}))
            .collect();
        check(&Value::Array(got), &e["iv"], &format!("intervals[{n}]"));
    }
}

#[test]
fn solids_match_the_javascript() {
    let o = oracle();
    let lay = |bi: usize| -> BuildUp {
        let bus: [Value; 5] = [
            json!({"layers": [{"thickness": 0.1, "material": "mat:a", "name": "one"}, {"thickness": 0.2}]}),
            json!({"layers": [{"thickness": 0.1, "material": "mat:a"}, {"thickness": "rest", "material": "mat:b"}, {"thickness": 0.05}]}),
            json!({"layers": [{"thickness": "rest"}, {"thickness": 0.3}]}),
            json!({"layers": [{"thickness": 5}, {"thickness": 6}]}),
            json!({"layers": [{"thickness": 0.1}, {"thickness": 0.1}, {"thickness": "rest"}]}),
        ];
        raw_bu(&bus[bi % 5])
    };
    let bi_of = [1usize, 2, 3, 0, 1, 2, 3, 0, 0];
    for (ci, c) in o["cases"].as_array().expect("cases").iter().enumerate() {
        let name = c["key"].as_str().expect("key");
        let def = def_of(&o["solids"][name]);
        let wm = m4(&c["wm"]);
        let tag = format!("{}#{ci}", name);
        assert_eq!(is_solid(&def), c["isSolid"].as_bool().expect("b"), "{tag} isSolid");
        let wt = world_tris(&def, &wm);
        if !c["world"].is_null() {
            let mut w = sum_tris(&wt.tris);
            w["sign"] = json!(wt.sign);
            check(&w, &c["world"], &format!("{tag} world"));
        }
        let sf: Vec<Value> = def.faces.keys().map(|id| json!(surface_faces(&def, id))).collect();
        check(&Value::Array(sf), &c["sf"], &format!("{tag} sf"));
        let df = default_from(&def);
        check(&from_json(df), &c["defaultFrom"], &format!("{tag} defaultFrom"));
        if let Some(d) = &df {
            assert_eq!(find_face(&def, Some(d)), c["findDefault"].as_f64(), "{tag} findDefault");
        }
        assert_eq!(find_face(&def, Some(&From3 { p: [100.0; 3], n: [0.0, 0.0, 1.0] })), None);
        assert_eq!(find_face(&def, None), None);
        let po: Vec<Value> = def.faces.values().map(|fc| pv(point_on(&def, fc))).collect();
        check(&Value::Array(po), &c["pointOn"], &format!("{tag} pointOn"));
        let mut froms: Vec<Option<From3>> = Vec::new();
        if let Some(d) = df {
            froms.push(Some(d));
        }
        if c["key"] == "box" {
            froms.push(Some(From3 { p: [1.0, 0.5, 0.5], n: [0.0, 0.0, 1.0] }));
            froms.push(Some(From3 { p: [0.0, 0.5, 0.25], n: [-1.0, 0.0, 0.0] }));
        }
        if c["key"] == "wall" {
            froms.push(Some(From3 { p: [2.3 * 0.3f64.cos(), 2.3 * 0.3f64.sin(), 0.5], n: [0.3f64.cos(), 0.3f64.sin(), 0.0] }));
            froms.push(Some(From3 { p: [0.0, 0.0, 1.0], n: [0.0, 0.0, 1.0] }));
        }
        let want_refs = c["refs"].as_array().expect("refs");
        assert_eq!(want_refs.len(), froms.len(), "{tag} refs");
        for (ri, from) in froms.iter().enumerate() {
            let w = &want_refs[ri];
            let rf = ref_surface(&def, &wm, from.as_ref());
            assert_eq!(rf.is_some(), w["found"].as_bool().expect("b"), "{tag} found {ri}");
            let Some(rf) = rf else { continue };
            let t = format!("{tag} ref{ri}");
            check(&from_json(rf.flat), &w["flat"], &format!("{t} flat"));
            check(&num(rf.total), &w["total"], &format!("{t} total"));
            assert_eq!(rf.tris.len() as f64, f(&w["ntris"]), "{t} ntris");
            check(&sum_tris(&rf.tris.iter().map(|x| x.v).collect::<Vec<_>>()), &w["tris"], &format!("{t} tris"));
            check(&sum_tris(&rf.tris.iter().map(|x| x.n).collect::<Vec<_>>()), &w["nsum"], &format!("{t} nsum"));
            let probes = [[0.0, 0.0, 0.0], [0.5, 0.5, 0.2], [1.0, 1.0, 1.0], [2.1, 0.4, 0.5], [-1.0, 2.0, 3.0], [3.0, 3.0, 0.1]];
            let dp: Vec<Value> = probes.iter().map(|p| num(depth_at(&rf, *p))).collect();
            check(&Value::Array(dp), &w["depths"], &format!("{t} depths"));
            let mut bu = lay(bi_of[ci]);
            bu.name = "B".into();
            let ivs = intervals(&bu, rf.total, false);
            let ivj: Vec<Value> = ivs.iter().map(|i| json!({"d0": num(i.d0), "d1": num(i.d1), "layer": i.layer})).collect();
            check(&Value::Array(ivj), &w["ivs"], &format!("{t} ivs"));
            let info = LayerInfo { build_up: bu.clone(), rf: rf.clone(), ivs: ivs.clone(), tris: wt.tris.clone() };
            let planes: [Vec<Plane>; 4] = [
                vec![Plane { n: [0.0, 0.0, 1.0], d: 0.2 }],
                vec![Plane { n: [0.0, 0.0, 1.0], d: 0.37 }, Plane { n: [1.0, 0.0, 0.0], d: 5.0 }],
                vec![Plane { n: [1.0, 0.0, 0.0], d: 0.8 }],
                vec![Plane { n: [0.6, 0.8, 0.0], d: 1.5 }],
            ];
            let mut caps = Vec::new();
            for pl in &planes {
                let cb = cap_bands(&info, pl);
                caps.push(Value::Array(
                    cb.iter()
                        .map(|c| {
                            json!({"plane": c.plane, "n": pv(c.n), "nbands": c.bands.len(),
                                "bands": c.bands.iter().map(|b| json!({"iv": b.iv, "np": b.polys.len(), "area": polys_area(&b.polys, c.n), "pts": b.polys.iter().map(|p| p.len()).sum::<usize>()})).collect::<Vec<_>>(),
                                "nlines": c.lines.len(), "lsum": c.lines.iter().sum::<f64>()})
                        })
                        .collect(),
                ));
            }
            check(&Value::Array(caps), &w["caps"], &format!("{t} caps"));
            let v = volumes(&info);
            check(&json!({"vols": v.vols, "total": v.total, "about": v.about}), &w["vols"], &format!("{t} vols"));
            let bus = vec![bu.clone()];
            let asg = Assign { name: "B".into(), from: *from, flip: false };
            let lv = match layered(&bus, &def, &wm, Some(&asg)) {
                Layered::None => Value::Null,
                Layered::Lost => json!("lost"),
                Layered::Info(i) => json!({"ivs": i.ivs.len(), "total": i.rf.total}),
            };
            check(&lv, &w["layered"], &format!("{t} layered"));
        }
        let lost_asg = Assign { name: "B".into(), from: Some(From3 { p: [50.0; 3], n: [0.0, 0.0, 1.0] }), flip: false };
        let mut b0 = lay(0);
        b0.name = "B".into();
        let lost = match layered(&[b0], &def, &wm, Some(&lost_asg)) {
            Layered::None => Value::Null,
            Layered::Lost => json!("lost"),
            Layered::Info(_) => json!("info"),
        };
        check(&lost, &c["lost"], &format!("{tag} lost"));
        assert!(matches!(layered(&[], &def, &wm, Some(&Assign { name: "B".into(), from: None, flip: false })), Layered::None));
        assert!(matches!(layered(&[], &def, &wm, None), Layered::None));
    }
}

#[test]
fn hits_outlines_and_splits_match_the_javascript() {
    let o = oracle();
    let id = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    for (i, h) in o["hit"].as_array().expect("hit").iter().enumerate() {
        let def = def_of(&o["solids"][h["name"].as_str().expect("n")]);
        let ray = Ray { o: p3(&h["ray"]["o"]), d: p3(&h["ray"]["d"]) };
        check(&from_json(hit_face(&def, &id, &ray, None)), &h["hit"], &format!("hit[{i}]"));
        let keep = |p: [f64; 3]| p[2] < 0.6;
        check(&from_json(hit_face(&def, &id, &ray, Some(&keep))), &h["keep"], &format!("hit keep[{i}]"));
    }
    let sq = |x: f64, y: f64, s: f64| vec![[x, y, 0.0], [x + s, y, 0.0], [x + s, y + s, 0.0], [x, y + s, 0.0]];
    let ins: [Vec<Vec<[f64; 3]>>; 4] = [
        vec![sq(0.0, 0.0, 1.0), sq(1.0, 0.0, 1.0), sq(1.0, 1.0, 1.0), sq(0.0, 1.0, 1.0)],
        vec![sq(0.0, 0.0, 3.0), vec![[1.0, 1.0, 0.0], [1.0, 2.0, 0.0], [2.0, 2.0, 0.0], [2.0, 1.0, 0.0]]],
        vec![sq(0.0, 0.0, 1.0), sq(0.0, 0.0, 1.0)],
        vec![],
    ];
    for (i, p) in ins.iter().enumerate() {
        let got = Value::Array(outline(p).iter().map(|l| Value::Array(l.iter().map(|q| pv(*q)).collect())).collect());
        check(&got, &o["outline"][i], &format!("outline[{i}]"));
    }
    let ivs = intervals(
        &BuildUp { name: "x".into(), layers: (0..3).map(|_| Layer { material: None, thickness: Thick::M(0.2), name: None }).collect() },
        1.0,
        false,
    );
    let rr = RefSurface { flat: Some(From3 { p: [0.0; 3], n: [1.0, 0.0, 0.0] }), tris: vec![], total: 1.0 };
    let s = split_cap(
        &[[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 2.0]], [[2.0, 0.0, 0.0], [2.0, 0.0, 2.0], [0.0, 0.0, 2.0]]],
        &rr,
        &ivs,
        [0.0, 1.0, 0.0],
    );
    let got = json!({"bands": s.bands.iter().map(|b| json!({"iv": b.iv, "polys": b.polys.iter().map(|p| Value::Array(p.iter().map(|q| pv(*q)).collect())).collect::<Vec<_>>()})).collect::<Vec<_>>(), "lines": s.lines});
    check(&got, &o["split"], "split");
    check(
        &json!(polys_area(&[sq(0.0, 0.0, 1.0), vec![[0.0, 0.0, 1.0], [2.0, 0.0, 1.0], [2.0, 2.0, 1.0]]], [0.0, 0.0, 1.0])),
        &o["small"]["area"],
        "area",
    );
}
