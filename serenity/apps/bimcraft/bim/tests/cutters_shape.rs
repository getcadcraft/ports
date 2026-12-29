//! cutters-solid.js and cutters-shape.js (draw/cutters_solid.rs, draw/cutters_shape.rs). Expected values come from the JavaScript (BimCraft 0.17.0),
//! recorded in data/cutters_shape_oracle.json by:
//!   node tests/cutters_shape_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashMap;

use cc_bim::draw::cutters_model::Shape;
use cc_bim::draw::cutters_shape as cs;
use cc_bim::draw::cutters_solid as so;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

type V2 = [f64; 2];
type V3 = [f64; 3];

fn v3(v: &J) -> V3 {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn tris(v: &J) -> Vec<so::Tri> {
    v.as_array().map(|a| a.iter().map(|t| [v3(&t[0]), v3(&t[1]), v3(&t[2])]).collect()).unwrap_or_default()
}
fn polys(v: &J) -> Vec<Vec<V2>> {
    cs::polys_of(Some(v))
}
fn pj(p: &[Vec<V2>]) -> J {
    cs::polys_json(p)
}
fn ptsj(p: &[V2]) -> J {
    json!(p.iter().map(|q| json!([q[0], q[1]])).collect::<Vec<_>>())
}
fn v3j(p: &[V3]) -> J {
    json!(p.iter().map(|q| json!([q[0], q[1], q[2]])).collect::<Vec<_>>())
}
fn trisj(t: &[so::Tri]) -> J {
    json!(t.iter().map(|x| v3j(x)).collect::<Vec<_>>())
}
fn m16(v: &J) -> [f64; 16] {
    let mut o = [0.0; 16];
    for (i, x) in v.as_array().unwrap().iter().enumerate() {
        o[i] = f(x);
    }
    o
}
fn num(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn shape(v: &J) -> Shape {
    Shape {
        shape: v["shape"].as_str().unwrap_or("").into(),
        width: num(&v["width"]),
        depth: num(&v["depth"]),
        height: num(&v["height"]),
        diameter: num(&v["diameter"]),
        points: v["points"].as_array().map(|a| polys(&json!([a]))[0].clone()).unwrap_or_default(),
    }
}
fn ok(v: J) -> J {
    json!({ "ok": v })
}
fn mesh_of(d: &J, k: &str) -> Vec<so::Tri> {
    if k == "empty" { Vec::new() } else { tris(&d["cases"]["meshes"][k]) }
}
fn source(d: &J, c: &J, solid_key: Option<&str>) -> cs::Source {
    match solid_key {
        Some(k) => cs::Source {
            shape: Shape { shape: "solid".into(), ..Shape::default() },
            mesh: mesh_of(d, k),
            problem: c["problem"].as_str().unwrap_or("").into(),
        },
        None => cs::Source { shape: shape(c), ..cs::Source::default() },
    }
}
fn prism_j(p: &cs::Prism) -> J {
    if p.solid {
        json!({ "solid": true, "missing": p.missing, "tris": trisj(&p.tris), "bottom": v3j(&p.bottom), "top": v3j(&p.top) })
    } else {
        json!({ "bottom": v3j(&p.bottom), "top": v3j(&p.top) })
    }
}
fn prism_of(v: &J) -> cs::Prism {
    let arr = |k: &str| v[k].as_array().map(|a| a.iter().map(v3).collect::<Vec<_>>()).unwrap_or_default();
    cs::Prism {
        solid: v["solid"].as_bool().unwrap_or(false),
        missing: v["missing"].as_bool().unwrap_or(false),
        tris: tris(&v["tris"]),
        bottom: arr("bottom"),
        top: arr("top"),
        mode: v["mode"].as_str().unwrap_or("").into(),
        group: v["group"].as_str().unwrap_or("").into(),
        layer: v["layer"].as_f64(),
    }
}
fn plane(c: &J) -> (V3, V3, V3, V3) {
    (v3(&c["o"]), v3(&c["n"]), v3(&c["ex"]), v3(&c["ey"]))
}
/// the hatch the oracle passes: `(p, l) => [p.length, l.index ?? -1, 0, 1]`
fn hatch(p: &[V2], l: &J) -> Vec<J> {
    vec![json!(p.len()), l.get("index").filter(|x| !x.is_null()).cloned().unwrap_or(json!(-1)), json!(0), json!(1)]
}
fn features_j(fe: &cs::Features) -> J {
    json!({
        "adds": fe.adds.iter().map(|a| json!({ "layer": a.layer, "polys": pj(&a.polys) })).collect::<Vec<_>>(),
        "keeps": fe.keeps.iter().map(|k| pj(k)).collect::<Vec<_>>(),
        "cuts": pj(&fe.cuts),
    })
}
fn feat_of(d: &J, ix: &J) -> Vec<cs::Prism> {
    d["cases"]["featSets"][ix.as_u64().unwrap() as usize].as_array().unwrap().iter().map(prism_of).collect()
}
fn prism_ring(ring: &[V2], z0: f64, z1: f64) -> Vec<so::Tri> {
    let n = ring.len();
    let mut out: Vec<so::Tri> = Vec::new();
    for i in 1..n - 1 {
        out.push([[ring[0][0], ring[0][1], z0], [ring[i + 1][0], ring[i + 1][1], z0], [ring[i][0], ring[i][1], z0]]);
        out.push([[ring[0][0], ring[0][1], z1], [ring[i][0], ring[i][1], z1], [ring[i + 1][0], ring[i + 1][1], z1]]);
    }
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        out.push([[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1]]);
        out.push([[a[0], a[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]]);
    }
    out
}

#[test]
fn closed_loops_pieces_and_feature_edges() {
    let d = load("cutters_shape_oracle.json");
    let c = &d["cases"];
    for e in c["closed"].as_array().unwrap() {
        let k = e["k"].as_str().unwrap();
        let t = if k == "undef" { Vec::new() } else { mesh_of(&d, k) };
        close(&ok(json!(so::closed_problem(&t))), &e["out"], &format!("closed {k}"));
    }
    for e in c["loops"].as_array().unwrap() {
        let (o, n, ex, ey) = plane(e);
        let t = mesh_of(&d, e["k"].as_str().unwrap());
        close(&ok(pj(&so::section_loops(&t, o, n, ex, ey))), &e["out"], &format!("loops {} {}", e["k"], e["o"]));
    }
    for e in c["pieces"].as_array().unwrap() {
        let (o, n, ex, ey) = plane(e);
        if e["summary"].as_bool() == Some(true) {
            let ring: Vec<V2> = e["ring"].as_array().unwrap().iter().map(|q| [f(&q[0]), f(&q[1])]).collect();
            let r = so::section_pieces(&prism_ring(&ring, 0.0, 400.0), o, n, ex, ey);
            let got = json!({ "count": r.len(), "sizes": r.iter().take(5).map(Vec::len).collect::<Vec<_>>(), "first": ptsj(&r[0]), "last": ptsj(&r[r.len() - 1]) });
            close(&ok(got), &e["out"], "dense");
            continue;
        }
        let t = mesh_of(&d, e["k"].as_str().unwrap());
        close(&ok(pj(&so::section_pieces(&t, o, n, ex, ey))), &e["out"], &format!("pieces {} {}", e["k"], e["o"]));
    }
    for e in c["feature"].as_array().unwrap() {
        let t = mesh_of(&d, e["k"].as_str().unwrap());
        let deg = e["deg"].as_f64().unwrap_or(20.0);
        let r = so::feature_edges(&t, deg);
        close(
            &ok(json!(r.iter().map(|(a, b)| v3j(&[*a, *b])).collect::<Vec<_>>())),
            &e["out"],
            &format!("feature {} {}", e["k"], e["deg"]),
        );
    }
}

#[test]
fn hull_convex_outline_prisms_slices() {
    let d = load("cutters_shape_oracle.json");
    let c = &d["cases"];
    for e in c["hull"].as_array().unwrap() {
        let p = polys(&json!([e["p"]]))[0].clone();
        close(&ok(ptsj(&cs::hull(&p))), &e["out"], "hull");
    }
    for e in c["convex"].as_array().unwrap() {
        let p = polys(&json!([e["p"]]))[0].clone();
        close(&ok(pj(&cs::convex_parts(&p))), &e["out"], "convex");
    }
    for e in c["outline"].as_array().unwrap() {
        close(&ok(ptsj(&cs::outline_of(&shape(&e["c"])))), &e["out"], "outline");
    }
    for e in c["prisms"].as_array().unwrap() {
        let src = source(&d, &e["c"], e["solidKey"].as_str());
        let r = cs::prisms_of(&src, &m16(&e["M"]));
        close(&ok(json!(r.iter().map(prism_j).collect::<Vec<_>>())), &e["out"], "prisms");
    }
    for e in c["slices"].as_array().unwrap() {
        let src = source(&d, &e["c"], e["solidKey"].as_str());
        let (o, n, ex, ey) = plane(e);
        let prs = cs::prisms_of(&src, &m16(&e["M"]));
        let r: Vec<J> = prs
            .iter()
            .map(|p| json!({ "slices": pj(&cs::slices_of(p, o, n, ex, ey)), "outlines": pj(&cs::outlines_of(p, o, n, ex, ey)) }))
            .collect();
        close(&ok(json!(r)), &e["out"], &format!("slices {} {}", e["c"], e["o"]));
    }
    for e in c["shadow"].as_array().unwrap() {
        let prs = cs::prisms_of(&source(&d, &e["c"], None), &m16(&e["M"]));
        let (ex, ey) = (v3(&e["ex"]), v3(&e["ey"]));
        close(&ok(json!(prs.iter().map(|p| ptsj(&cs::shadow(p, ex, ey))).collect::<Vec<_>>())), &e["out"], "shadow");
    }
}

#[test]
fn flat_helpers_union_and_features() {
    let d = load("cutters_shape_oracle.json");
    let c = &d["cases"];
    for e in c["cutFlat"].as_array().unwrap() {
        close(&ok(pj(&cs::cut_flat(&polys(&e["polys"]), &polys(&e["cuts"])))), &e["out"], "cutFlat");
    }
    for e in c["keepFlat"].as_array().unwrap() {
        close(&ok(pj(&cs::keep_flat(&polys(&e["polys"]), &polys(&e["keep"])))), &e["out"], "keepFlat");
    }
    for e in c["cutPaths"].as_array().unwrap() {
        close(&ok(pj(&cs::cut_paths(&polys(&e["paths"]), &polys(&e["cuts"])))), &e["out"], "cutPaths");
    }
    for e in c["keepPaths"].as_array().unwrap() {
        close(&ok(pj(&cs::keep_paths(&polys(&e["paths"]), &polys(&e["keep"])))), &e["out"], "keepPaths");
    }
    for e in c["grown"].as_array().unwrap() {
        let p = polys(&json!([e["p"]]))[0].clone();
        close(&ok(ptsj(&cs::grown(&p, num(&e["d"])))), &e["out"], "grown");
    }
    for e in c["union"].as_array().unwrap() {
        close(&ok(pj(&cs::union_rings(&polys(&e["polys"])))), &e["out"], "union");
    }
    for e in c["edges"].as_array().unwrap() {
        close(&ok(pj(&cs::wall_plan_edges(&polys(&e["polys"])))), &e["out"], "wallPlanEdges");
    }
    for e in c["features"].as_array().unwrap() {
        let prs = feat_of(&d, &e["featIx"]);
        let (o, n, ex, ey) = plane(e);
        let fe = cs::features_of(&prs, o, n, ex, ey);
        close(&ok(json!({ "f": features_j(&fe), "changes": cs::changes(&fe) })), &e["out"], "features");
    }
}

#[test]
fn join_row_and_section_faces() {
    let d = load("cutters_shape_oracle.json");
    let c = &d["cases"];
    for e in c["joinRow"].as_array().unwrap() {
        let prs = feat_of(&d, &e["featIx"]);
        let (o, n, ex, ey) = plane(e);
        let fe = cs::features_of(&prs, o, n, ex, ey);
        let row = &c[e["rowIs"].as_str().unwrap()];
        let h: Option<cs::Hatch> = if e["hatch"].as_bool() == Some(true) { Some(&hatch) } else { None };
        close(&ok(cs::join_row(row, e["key"].as_str().unwrap(), &fe, h)), &e["out"], &format!("joinRow {} {}", e["featIx"], e["key"]));
    }
    for e in c["section"].as_array().unwrap() {
        let mut by: HashMap<String, Vec<cs::Prism>> = HashMap::new();
        for kv in c["byKeys"][e["bi"].as_u64().unwrap() as usize].as_array().unwrap() {
            by.insert(kv[0].as_str().unwrap().into(), kv[1].as_array().unwrap().iter().map(prism_of).collect());
        }
        let cut = e["cut"]["o"].as_array().map(|o| [f(&o[0]), f(&o[1])]);
        let dir = [f(&e["dir"][0]), f(&e["dir"][1])];
        let h: Option<cs::Hatch> = if e["hatch"].as_bool() == Some(true) { Some(&hatch) } else { None };
        close(
            &ok(cs::cut_section_faces(&c["view"], &by, cut, dir, h)),
            &e["out"],
            &format!("section {} {} {}", e["bi"], e["cut"], e["dir"]),
        );
    }
}
