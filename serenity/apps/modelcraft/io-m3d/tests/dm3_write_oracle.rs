//! `io/3dm/write.js` (cc-3dm): the writer's bytes against the JavaScript's, byte for byte. Expected values from
//! `modelcraft-0.17.0/app/io/3dm/write.js` under node (`node gen.mjs`: the input is tests/data/dm3/wspec.json, the
//! bytes are base64 in tests/data/dm3_write_oracle.json), and the file read back by the reader of this crate.

use cc_io_m3d::dm3_read::{ItemKind, SceneOpts, open_3dm};
use cc_io_m3d::dm3_write::{
    TextOn, WBody, WBrep, WCurve, WEdge, WFace, WLayer, WLoop, WObject, WSurface, WText, WTrim, WVertex, Write3dm, nested_layers, write_3dm,
};
use serde_json::Value;

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn fv(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default()
}
fn p3(v: &Value) -> [f64; 3] {
    let a = fv(v);
    [a[0], a[1], a[2]]
}
fn p2(v: &Value) -> [f64; 2] {
    let a = fv(v);
    [a[0], a[1]]
}

fn curve(v: &Value) -> WCurve {
    match v["kind"].as_str() {
        Some("line") => WCurve::Line { a: fv(&v["a"]), b: fv(&v["b"]), t: p2(&v["t"]), dim: v["dim"].as_i64().unwrap_or(0) },
        Some("arc") => WCurve::Arc { o: p3(&v["o"]), x: p3(&v["x"]), y: p3(&v["y"]), r: f(&v["r"]), t: p2(&v["t"]) },
        _ => WCurve::Nurbs {
            deg: v["deg"].as_u64().unwrap_or(0) as usize,
            knots: fv(&v["knots"]),
            cvs: v["cvs"].as_array().map(|a| a.iter().map(fv).collect()).unwrap_or_default(),
            w: v["w"].as_array().map(|a| a.iter().map(f).collect()),
        },
    }
}

fn surface(v: &Value) -> WSurface {
    match v["kind"].as_str() {
        Some("plane") => WSurface::Plane { o: p3(&v["o"]), x: p3(&v["x"]), y: p3(&v["y"]), u: p2(&v["u"]), v: p2(&v["v"]) },
        Some("rev") => {
            WSurface::Rev { o: p3(&v["o"]), z: p3(&v["z"]), x: p3(&v["x"]), angle: p2(&v["angle"]), profile: curve(&v["profile"]) }
        }
        _ => WSurface::Nurbs {
            deg_u: v["degU"].as_u64().unwrap_or(0) as usize,
            deg_v: v["degV"].as_u64().unwrap_or(0) as usize,
            knots_u: fv(&v["knotsU"]),
            knots_v: fv(&v["knotsV"]),
            cvs: v["cvs"]
                .as_array()
                .map(|a| a.iter().map(|r| r.as_array().map(|r| r.iter().map(fv).collect()).unwrap_or_default()).collect())
                .unwrap_or_default(),
            w: v["w"].as_array().map(|a| a.iter().map(fv).collect()),
        },
    }
}

fn brep(v: &Value) -> WBrep {
    let arr = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    WBrep {
        vertices: arr("vertices").iter().map(|x| WVertex { p: p3(&x["p"]), tol: f(&x["tol"]) }).collect(),
        edges: arr("edges")
            .iter()
            .map(|e| WEdge {
                curve: curve(&e["curve"]),
                vi: [e["vi"][0].as_u64().unwrap_or(0) as usize, e["vi"][1].as_u64().unwrap_or(0) as usize],
                tol: f(&e["tol"]),
            })
            .collect(),
        surfaces: arr("surfaces").iter().map(surface).collect(),
        faces: arr("faces")
            .iter()
            .map(|fc| WFace {
                surface: fc["surface"].as_u64().unwrap_or(0) as usize,
                rev: fc["rev"].as_bool().unwrap_or(false),
                loops: fc["loops"]
                    .as_array()
                    .map(|ls| {
                        ls.iter()
                            .map(|l| WLoop {
                                outer: l["outer"].as_bool().unwrap_or(false),
                                trims: l["trims"]
                                    .as_array()
                                    .map(|ts| {
                                        ts.iter()
                                            .map(|t| WTrim {
                                                curve: curve(&t["curve"]),
                                                edge: t["edge"].as_i64().unwrap_or(-1),
                                                vertices: [t["vertices"][0].as_i64().unwrap_or(0), t["vertices"][1].as_i64().unwrap_or(0)],
                                                rev: t["rev"].as_bool().unwrap_or(false),
                                                iso: t["iso"].as_i64().unwrap_or(0),
                                                tol: f(&t["tol"]),
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect(),
    }
}

fn color(v: &Value) -> Option<[u8; 3]> {
    v.as_array().map(|c| [c[0].as_u64().unwrap_or(0) as u8, c[1].as_u64().unwrap_or(0) as u8, c[2].as_u64().unwrap_or(0) as u8])
}

fn texts(v: &Value) -> Vec<WText> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|t| WText {
                    key: t["key"].as_str().unwrap_or("").into(),
                    value: t["value"].as_str().unwrap_or("").into(),
                    on: match t["on"].as_str() {
                        Some("geometry") => Some(TextOn::Geometry),
                        Some("attributes") => Some(TextOn::Attributes),
                        _ => None,
                    },
                })
                .collect()
        })
        .unwrap_or_default()
}

fn spec(v: &Value) -> Write3dm {
    Write3dm {
        application: v["application"].as_str().unwrap_or("CadCraft").to_string(),
        tolerance: v["tolerance"].as_f64().unwrap_or(0.001),
        layers: v["layers"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|l| WLayer {
                        name: l["name"].as_str().unwrap_or("").into(),
                        color: color(&l["color"]),
                        parent: l["parent"].as_u64().map(|p| p as usize),
                        hidden: l["hidden"].as_bool().unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        user_text: texts(&v["userText"]),
        objects: v["objects"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|o| WObject {
                        name: o["name"].as_str().map(str::to_string),
                        layer: o["layer"].as_i64().unwrap_or(0),
                        color: color(&o["color"]),
                        hidden: o["hidden"].as_bool().unwrap_or(false),
                        user_text: texts(&o["userText"]),
                        body: match o["type"].as_str() {
                            Some("brep") => WBody::Brep(brep(&o["brep"])),
                            Some("curve") => WBody::Curve(curve(&o["curve"])),
                            Some("surface") => WBody::Surface(surface(&o["surface"])),
                            Some("mesh") => WBody::Mesh {
                                positions: fv(&o["positions"]),
                                indices: fv(&o["indices"]).iter().map(|x| *x as u32).collect(),
                                normals: o["normals"].as_array().map(|a| a.iter().map(f).collect()),
                            },
                            _ => WBody::Other,
                        },
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn b64(s: &str) -> Vec<u8> {
    let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut acc, mut n) = (0u32, 0);
    for c in s.bytes() {
        if let Some(i) = t.iter().position(|x| *x == c) {
            acc = (acc << 6) | i as u32;
            n += 6;
            if n >= 8 {
                n -= 8;
                out.push((acc >> n) as u8);
                acc &= (1 << n) - 1;
            }
        }
    }
    out
}

fn files() -> (Value, Value) {
    let d = env!("CARGO_MANIFEST_DIR");
    let s = std::fs::read_to_string(format!("{d}/tests/data/dm3/wspec.json")).unwrap_or_default();
    let o = std::fs::read_to_string(format!("{d}/tests/data/dm3_write_oracle.json")).unwrap_or_default();
    (serde_json::from_str(&s).unwrap_or(Value::Null), serde_json::from_str(&o).unwrap_or(Value::Null))
}

#[test]
fn the_writer_gives_the_javascripts_bytes() {
    let (s, o) = files();
    let want = b64(o["spec"].as_str().unwrap_or(""));
    assert!(want.len() > 5000);
    let got = write_3dm(&spec(&s)).unwrap_or_default();
    assert_eq!(got.len(), want.len());
    let diff: Vec<usize> = (0..got.len()).filter(|i| got[*i] != want[*i]).collect();
    assert!(diff.is_empty(), "{} bytes differ, first at {:?}", diff.len(), diff.iter().take(10).collect::<Vec<_>>());
    let empty = write_3dm(&Write3dm::default()).unwrap_or_default();
    assert_eq!(empty, b64(o["empty"].as_str().unwrap_or("")));
}

#[test]
fn the_writer_refuses_what_the_javascript_refuses() {
    let (_, o) = files();
    let mut w = Write3dm::default();
    w.objects.push(WObject {
        name: None,
        layer: 0,
        color: None,
        hidden: false,
        user_text: Vec::new(),
        body: WBody::Curve(WCurve::Line { a: vec![0.0, 0.0, f64::NAN], b: vec![1.0, 1.0, 1.0], t: [0.0, 1.0], dim: 0 }),
    });
    assert_eq!(write_3dm(&w).err().as_deref(), o["bad"].as_str());
    let w2 = Write3dm {
        objects: vec![WObject { name: None, layer: 0, color: None, hidden: false, user_text: Vec::new(), body: WBody::Other }],
        ..Default::default()
    };
    assert_eq!(write_3dm(&w2).err().as_deref(), o["bad2"].as_str());
}

#[test]
fn the_reader_reads_what_the_writer_wrote() {
    let (s, _) = files();
    let bytes = write_3dm(&spec(&s)).unwrap_or_default();
    let scene = open_3dm(&bytes, None, SceneOpts::default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(scene.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Walls", "Walls::Glass", "Walls::Glass::Hidden", "Loop"]);
    assert_eq!(scene.user_text.iter().map(|t| t.key.as_str()).collect::<Vec<_>>(), ["Project", "Empty"]);
    assert_eq!(scene.items.len(), 9);
    assert_eq!(scene.items.iter().filter(|i| i.kind == ItemKind::Curve).count(), 3);
    let cube = scene.items.iter().find(|i| i.name == "Cube");
    assert_eq!(cube.map(|c| c.layer), Some(1));
    assert_eq!(cube.and_then(|c| c.color.clone()).as_deref(), Some("#c80a0a"));
    assert_eq!(cube.and_then(|c| c.mesh.as_ref()).map(|m| m.indices.len()), Some(36));
    assert!(scene.items.iter().any(|i| i.name == "Ünïcode ☃"));
}

#[test]
fn nested_layers_match_the_javascript() {
    let (_, o) = files();
    let flat: Vec<(String, Option<[u8; 3]>)> = vec![
        ("A::B::C".into(), Some([1, 2, 3])),
        ("A::B".into(), None),
        ("A::D".into(), Some([4, 5, 6])),
        (String::new(), None),
        ("::".into(), None),
        ("x".into(), None),
    ];
    let (layers, map) = nested_layers(&flat);
    let want = &o["nested"];
    assert_eq!(
        map,
        want["map"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(99) as usize).collect::<Vec<_>>()).unwrap_or_default()
    );
    let wl = want["layers"].as_array().cloned().unwrap_or_default();
    assert_eq!(layers.len(), wl.len());
    for (l, w) in layers.iter().zip(&wl) {
        assert_eq!(Some(l.name.as_str()), w["name"].as_str());
        assert_eq!(l.parent.map(|p| p as u64), w["parent"].as_u64());
        assert_eq!(l.color, color(&w["color"]));
    }
}
