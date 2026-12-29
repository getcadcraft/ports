// Oracle test for draw::res_roofshape_geo. The expected values come from the JavaScript (BimCraft 0.17.0), recorded in
// data/fp21b4_d_oracle.json by:
//   node tests/fp21b4_d_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::draw::res_roofshape_geo as g;
use cc_bim::jsv::{jnum, num};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_d_oracle.json");

fn v2(v: &J) -> [f64; 2] {
    [num(v.get(0)), num(v.get(1))]
}
fn v2s(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(v2).collect()).unwrap_or_default()
}
fn pj(p: [f64; 2]) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn pjs(p: &[[f64; 2]]) -> J {
    J::Array(p.iter().map(|q| pj(*q)).collect())
}
fn p3(p: [f64; 3]) -> J {
    json!([jnum(p[0]), jnum(p[1]), jnum(p[2])])
}
fn probes() -> Vec<[f64; 2]> {
    let mut v = Vec::new();
    let (mut i, mut j);
    i = -1;
    while i <= 11 {
        j = -1;
        while j <= 7 {
            v.push([f64::from(i) * 1000.0 + 37.0, f64::from(j) * 1000.0 + 11.0]);
            j += 3;
        }
        i += 3;
    }
    v
}
fn run_json(rp: &g::RunPlan) -> J {
    json!({ "runX": rp.run_x, "frame": { "o": pj(rp.frame.o), "u": pj(rp.frame.u), "v": pj(rp.frame.v) }, "length": jnum(rp.length), "wallLength": jnum(rp.wall_length),
        "mid": pj(rp.mid), "along": pj(rp.along), "across": pj(rp.across) })
}
fn merge(a: &mut J, b: J) {
    if let (Some(x), J::Object(y)) = (a.as_object_mut(), b) {
        for (k, v) in y {
            x.insert(k, v);
        }
    }
}
fn out_json(p: &g::ShapedPlan) -> J {
    let board_known = p.kind == "barrel" && p.barrel.as_ref().is_some_and(|b| !b.1.cut);
    let faces: Vec<J> = p
        .faces
        .iter()
        .map(|f| {
            let mut o = json!({ "poly": pjs(&f.poly), "edge": f.edge, "o": pj(f.o), "u": pj(f.u), "n": pj(f.n), "c": jnum(f.c), "start": jnum(f.start), "slope": jnum(f.slope), "pitch": jnum(f.pitch) });
            if let Some(s) = f.seg {
                o["seg"] = json!(s);
            }
            o
        })
        .collect();
    let fascia: Vec<J> = p
        .fascia
        .iter()
        .map(|f| {
            let mut o =
                json!({ "kind": f.kind, "edge": f.edge, "a": p3(f.a), "b": p3(f.b), "n": pj(f.n), "len": jnum(f.len), "board": f.board });
            if let Some(t) = f.tv {
                o["tv"] = jnum(t);
            }
            if board_known {
                o["noBoard"] = json!(f.no_board);
            }
            o
        })
        .collect();
    let mut o = json!({
        "eave": pjs(&p.eave), "plate": jnum(p.plate), "thickness": jnum(p.thickness), "ridge": p.ridge.iter().map(|r| json!([jnum(r[0]), jnum(r[1]), jnum(r[2]), jnum(r[3])])).collect::<Vec<_>>(),
        "gables": p.gables.iter().map(|x| json!({ "edge": x.edge, "a": pj(x.a), "b": pj(x.b) })).collect::<Vec<_>>(), "fascia": fascia,
        "soffit": p.soffit.iter().map(|s| json!({ "edge": s.edge, "poly": pjs(&s.poly), "z": jnum(s.z) })).collect::<Vec<_>>(),
        "lengths": { "ridge": jnum(p.lengths.ridge), "hip": jnum(p.lengths.hip), "valley": jnum(p.lengths.valley), "eave": jnum(p.lengths.eave), "rake": jnum(p.lengths.rake) },
        "kind": p.kind, "faces": faces, "projected": jnum(p.projected), "area": jnum(p.area), "top": jnum(p.top), "polys": p.polys.iter().map(|q| pjs(q)).collect::<Vec<_>>(),
        "arcLength": jnum(p.arc_length), "glazedArea": jnum(p.glazed_area),
        "under": probes().iter().map(|q| p.under(*q).map_or(J::Null, jnum)).collect::<Vec<_>>(),
    });
    if p.kind == "mansard" {
        if let Some(m) = o.as_object_mut() {
            m.remove("polys");
            m.remove("arcLength");
            m.remove("glazedArea");
        }
    }
    if let Some((b, rp)) = &p.barrel {
        let glass = rp.glass.as_ref().map_or(J::Null, |(pn, er)| {
            let mut j = json!({ "cols": pn.cols, "rows": pn.rows, "count": pn.count, "paneW": jnum(pn.pane_w), "paneH": jnum(pn.pane_h), "area": jnum(pn.area), "barArea": jnum(pn.bar_area) });
            if let Some(e) = er {
                j["eaveRows"] = json!(e);
            }
            j
        });
        let mut bj = json!({ "eave": jnum(b.eave), "eaveRun": jnum(b.eave_run), "eaveDrop": jnum(b.eave_drop), "zEdge": jnum(b.z_edge), "radius": jnum(b.radius), "rise": jnum(b.rise),
            "span": jnum(b.span), "length": jnum(rp.length), "halfAngle": jnum(b.half_angle), "arcLength": jnum(b.arc_length), "area": jnum(b.area), "facets": b.facets,
            "facetArea": jnum(b.facet_area), "thickness": jnum(b.thickness), "section": pjs(&b.section), "glass": glass });
        merge(&mut bj, run_json(rp));
        if rp.cut {
            bj["cut"] = json!(true);
            bj["clip"] = pjs(rp.clip.as_deref().unwrap_or(&[]));
        }
        o["barrel"] = bj;
    }
    if let Some((b, rp)) = &p.profile {
        let eaves: Vec<J> = b
            .eaves
            .iter()
            .map(|e| json!({ "run": jnum(e.run), "len": jnum(e.len), "drop": jnum(e.drop), "z": jnum(e.z), "slope": jnum(e.slope) }))
            .collect();
        let mut pj_ = json!({ "rise": jnum(b.rise), "span": jnum(b.span), "length": jnum(rp.length), "arcLength": jnum(b.arc_length), "area": jnum(b.area), "facets": b.facets,
            "facetArea": jnum(b.facet_area), "thickness": jnum(b.thickness), "section": pjs(&b.section), "eaves": eaves, "eave": jnum(b.eave), "eaveRun": jnum(b.eave_run),
            "eaveDrop": jnum(b.eave_drop), "zEdge": jnum(b.z_edge) });
        merge(&mut pj_, run_json(rp));
        o["profile"] = pj_;
    }
    if let Some(m) = &p.mansard {
        o["mansard"] = json!({ "run1": jnum(m.run1), "brk": jnum(m.brk), "lower": jnum(m.lower), "upper": jnum(m.upper) });
    }
    o
}

fn run(f: &str, a: &[J]) -> Option<J> {
    if f != "shapedGeometry" {
        return None;
    }
    let a = a.first()?;
    let outline = v2s(&a["outline"]);
    let kinds: Vec<Option<String>> = a["kinds"]
        .as_array()
        .map(|k| k.iter().map(|x| x.get("kind").and_then(J::as_str).map(str::to_string)).collect())
        .unwrap_or_default();
    let shape = if a["shape"].is_null() { None } else { Some(g::Shape::from_json(&a["shape"])) };
    let o = &a["opt"];
    let d = g::ShapeOpts::default();
    let f = |k: &str, dv: f64| o.get(k).map_or(dv, |v| num(Some(v)));
    let opts = g::ShapeOpts {
        thickness: f("thickness", d.thickness),
        plate: f("plate", d.plate),
        overhang: f("overhang", d.overhang),
        fascia: f("fascia", d.fascia),
        soffit: o.get("soffit") == Some(&J::Bool(true)),
    };
    Some(match g::shaped_geometry(&outline, &kinds, shape.as_ref(), &opts) {
        Err(e) => json!({ "error": e }),
        Ok(p) => out_json(&p),
    })
}

#[test]
fn matches_the_javascript() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(
        bad.is_empty(),
        "{} of the cases differ:\n{}",
        bad.len(),
        bad.iter().take(12).map(|s| s.chars().take(700).collect::<String>()).collect::<Vec<_>>().join("\n")
    );
}
