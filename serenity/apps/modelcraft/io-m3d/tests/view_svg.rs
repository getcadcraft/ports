//! io/view-svg.js (mergeFaces, topoOrder, writeSvg) and view-pens.js (dashOf, through writeSvg) against the JavaScript's own
//! results.
//!
//! The oracle: `tests/data/view_svg_oracle.json`, written by `node gen-svg.mjs`: a script that imports `io/view-svg.js` from
//! `modelcraft-0.16.0/app` (a copy with `export { mergeFaces, topoOrder }` added, as the file keeps those two private) and
//! runs mergeFaces over 14 polygon sets (quads, triangles, two colours, two objects, degenerate, a coplanar grid, a frame with
//! a hole, opposite walls, near-coplanar, and the output of cutPolys with caps), topoOrder over 17 graphs (cycles, self edges,
//! NaN depth, 8 random graphs of 40 to 110 nodes) and writeSvg over 3 drawings (all layers, names and titles with
//! characters that need escaping, odd numbers).

use cc_io_m3d::view_cut::CutPoly;
use cc_io_m3d::view_svg::*;
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/view_svg_oracle.json");

fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "__NaN" => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn p3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

#[test]
fn merge_faces_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["merge"].as_array().expect("merge") {
        let name = c["name"].as_str().expect("name");
        let polys: Vec<CutPoly> = c["polys"]
            .as_array()
            .expect("polys")
            .iter()
            .map(|p| {
                let mut q = CutPoly::new(
                    f(&p["obj"]),
                    p["pts"].as_array().expect("pts").iter().map(p3).collect(),
                    p["col"].as_array().map(|a| p3(&json!(a))),
                );
                q.cap = p["cap"].as_u64().map(|x| x as usize);
                q
            })
            .collect();
        let (faces, info) = merge_faces(&polys);
        let got = json!({
            "faces": faces.iter().map(|x| json!({"obj": x.obj, "loops": x.loops, "n": x.n, "col": x.col, "cap": x.cap, "members": x.members})).collect::<Vec<_>>(),
            "info": info.iter().map(|i| json!({"n": i.n, "d": i.d, "ok": i.ok, "col": i.col})).collect::<Vec<_>>(),
        });
        if let Err(e) = same(&c["res"]["ok"], &got, name) {
            panic!("{e}");
        }
    }
}

#[test]
fn topo_order_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["topo"].as_array().expect("topo") {
        let edges: Vec<(usize, usize)> = c["edges"]
            .as_array()
            .expect("e")
            .iter()
            .map(|e| (e[0].as_u64().expect("a") as usize, e[1].as_u64().expect("b") as usize))
            .collect();
        let far: Vec<f64> = c["far"].as_array().expect("far").iter().map(f).collect();
        let (order, cycles) = topo_order(c["count"].as_u64().expect("n") as usize, &edges, &far);
        let want = &c["res"]["ok"];
        assert_eq!(want["order"], json!(order), "{}", c["count"]);
        assert_eq!(want["cycles"], json!(cycles), "{}", c["count"]);
    }
}

fn pen(v: &Value) -> Pen {
    Pen { w: f(&v["w"]), style: v["style"].as_str().expect("s").into(), color: v["color"].as_str().expect("c").into() }
}
fn loops2(v: &Value) -> Vec<Vec<[f64; 2]>> {
    v.as_array().expect("loops").iter().map(|l| l.as_array().expect("l").iter().map(|p| [f(&p[0]), f(&p[1])]).collect()).collect()
}
fn segs(v: &Value) -> Vec<[f64; 4]> {
    v.as_array().expect("segs").iter().map(|s| [f(&s[0]), f(&s[1]), f(&s[2]), f(&s[3])]).collect()
}
fn objfaces(v: &Value) -> Vec<ObjFaces> {
    v.as_array()
        .expect("g")
        .iter()
        .map(|g| ObjFaces {
            obj: f(&g["obj"]),
            name: g["name"].as_str().expect("n").into(),
            paths: g["paths"]
                .as_array()
                .expect("paths")
                .iter()
                .map(|p| FacePath { loops: loops2(&p["loops"]), color: p["color"].as_str().expect("c").into() })
                .collect(),
            kind: g["kind"].as_str().map(str::to_string),
            hatch_color: g["hatchColor"].as_str().map(str::to_string),
            hatch: g.get("hatch").map_or(Vec::new(), segs),
        })
        .collect()
}
fn objlines(v: &Value) -> Vec<ObjLines> {
    v.as_array()
        .expect("l")
        .iter()
        .map(|g| ObjLines { obj: f(&g["obj"]), name: g["name"].as_str().expect("n").into(), segs: segs(&g["segs"]) })
        .collect()
}

#[test]
fn write_svg_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["svg"].as_array().expect("svg") {
        let d = &c["dw"];
        let l = &d["labels"];
        let s = |k: &str| l[k].as_str().expect("label").to_string();
        let dw = Drawing {
            width: f(&d["width"]),
            height: f(&d["height"]),
            labels: Labels {
                ground: s("ground"),
                faces: s("faces"),
                fill: s("fill"),
                edges: s("edges"),
                outline: s("outline"),
                cut: s("cut"),
                hidden: s("hidden"),
            },
            pens: Pens {
                crease: pen(&d["pens"]["crease"]),
                outline: pen(&d["pens"]["outline"]),
                cut: pen(&d["pens"]["cut"]),
                hidden: pen(&d["pens"]["hidden"]),
            },
            shadows: d["shadows"]
                .as_array()
                .expect("sh")
                .iter()
                .map(|g| Shadow { obj: f(&g["obj"]), name: g["name"].as_str().expect("n").into(), loops: loops2(&g["loops"]) })
                .collect(),
            shadow_opacity: f(&d["shadowOpacity"]),
            faces: objfaces(&d["faces"]),
            fills: objfaces(&d["fills"]),
            crease: objlines(&d["lines"]["crease"]),
            outline: objlines(&d["lines"]["outline"]),
            cut: objlines(&d["lines"]["cut"]),
            hidden: objlines(&d["lines"]["hidden"]),
        };
        let got = write_svg(&dw, c["title"].as_str().expect("title"));
        assert_eq!(c["res"]["ok"]["text"].as_str(), Some(got.as_str()), "{}", c["title"]);
    }
}
