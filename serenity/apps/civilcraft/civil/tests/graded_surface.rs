//! grading.js (0.17.0) `gradedSurface`: overlay patches, terrain pieces (terrains.js `terrainItem`: `inside`, `baseRuns`, `priorBreaklines`),
//! `outsideRuns`, `owners` and `final`, against the module run under Node. The scenario specs are in the oracle file.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs tests/oracle_js_w4_v2/gg_oracle.mjs > tests/data/graded_surface_oracle.json`.
mod oracle_util;
use cc_civil::geo::{P2, P3};
use cc_civil::grading::{Item, Patch, graded_surface};
use cc_civil::terrains::{build_terrain, terrain_item};
use cc_civil::tin::{Breakline, Surface, ZPt, build_surface};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> P3 {
    P3 { x: num(&v["x"]), y: num(&v["y"]), z: v["z"].as_f64().unwrap_or(0.0) }
}
fn zpt(v: &Value) -> ZPt {
    ZPt { x: num(&v["x"]), y: num(&v["y"]), z: v["z"].as_f64() }
}
fn bl(v: &Value) -> Breakline {
    Breakline {
        name: v["name"].as_str().unwrap_or("").to_string(),
        pts: list(&v["pts"]).iter().map(p3).collect(),
        from_group: false,
        terrain_support: v["terrainSupport"] == true,
    }
}
fn dump_surf(s: &Surface) -> Value {
    let st = s.stats();
    let mut sample: Vec<Value> = Vec::new();
    let mut y = 3.0;
    while y < 110.0 {
        let mut x = 3.0;
        while x < 118.0 {
            sample.push(s.elevation_at(x, y, 1e-6).map_or(Value::Null, |z| json!(z)));
            x += 12.5;
        }
        y += 12.5;
    }
    json!({ "stats": { "points": st.points, "triangles": st.triangles, "minZ": st.min_z, "maxZ": st.max_z, "area2d": st.area2d, "area3d": st.area3d }, "sample": sample })
}
fn dump_bl(b: &Breakline) -> Value {
    json!({ "name": b.name.replace("Pad A edge", "grade.bl.edge").replace("Pad A daylight", "grade.bl.daylight"), "ts": b.terrain_support, "n": b.pts.len(), "sx": b.pts.iter().map(|p| p.x).sum::<f64>(),
        "sy": b.pts.iter().map(|p| p.y).sum::<f64>(), "sz": b.pts.iter().map(|p| p.z).sum::<f64>() })
}

#[test]
fn graded_surface_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/graded_surface_oracle.json")).unwrap_or(Value::Null);
    let cases = list(&o);
    assert!(cases.len() >= 12);
    for c in cases {
        let (spec, want) = (&c["spec"], &c["r"]);
        let name = c["name"].as_str().unwrap_or("");
        let points: Vec<ZPt> = list(&spec["base"]["points"]).iter().map(zpt).collect();
        let bls: Vec<Breakline> = list(&spec["base"]["breaklines"]).iter().map(bl).collect();
        let base = build_surface(&points, &bls, None, 0.0).surface;
        let Some(base) = base else { panic!("{name}: no base surface") };
        let feats = list(&spec["features"]);
        let build = |p: &[ZPt], b: &[Breakline]| build_surface(p, b, None, 0.0);
        let mut items: Vec<(String, Item)> = Vec::new();
        for it in list(&spec["items"]) {
            let kind = it["kind"].as_str().unwrap_or("");
            if kind == "pad" {
                let p = &spec["pad"];
                let pad = cc_civil::grading::Pad {
                    pts: list(&p["pts"]).iter().map(|q| cc_civil::geo::PZ { x: num(&q["x"]), y: num(&q["y"]), z: None }).collect(),
                    z: num(&p["z"]),
                    cut: num(&p["cut"]),
                    fill: num(&p["fill"]),
                    name: p["name"].as_str().unwrap_or("").to_string(),
                    ..Default::default()
                };
                items.push((pad.name.clone(), Item::Pad(Box::new(pad))));
            } else if let Some(i) = kind.strip_prefix("terrain:").or(if kind == "info-terrain" { Some("0") } else { None }) {
                let tn = &spec["terrains"][i.parse::<usize>().unwrap_or(0)];
                let built = build_terrain(tn, &feats, &[], "ft");
                let item = terrain_item(tn, built);
                let item = if kind == "info-terrain" { Item::InfoOnly(Box::new(item)) } else { item };
                items.push((tn["name"].as_str().unwrap_or("").to_string(), item));
            } else if kind == "overlay" || kind == "overlay-fail" {
                let lines: Vec<Breakline> = list(&it["lines"]).iter().map(bl).collect();
                let problems = if kind == "overlay" { vec![] } else { vec!["no good".to_string()] };
                let nm = if kind == "overlay" { "Overlay" } else { "Bad overlay" };
                items.push((
                    nm.into(),
                    Item::Patch(Box::new(move |_s: &Surface| Patch {
                        overlay: true,
                        problems: problems.clone(),
                        breaklines: lines.clone(),
                        info: json!({}),
                        ..Patch::default()
                    })),
                ));
            } else if kind == "fail" {
                items.push((
                    "Failing".into(),
                    Item::Patch(Box::new(|_s: &Surface| Patch {
                        problems: vec!["it failed".into()],
                        info: json!({ "x": 1 }),
                        ..Patch::default()
                    })),
                ));
            } else if kind == "poly" {
                let region: Vec<P3> = list(&it["region"]).iter().map(p3).collect();
                let pts: Vec<P3> = list(&it["points"]).iter().map(p3).collect();
                let lines: Vec<Breakline> = list(&it["breaklines"]).iter().map(bl).collect();
                items.push((
                    "Poly".into(),
                    Item::Patch(Box::new(move |_s: &Surface| Patch {
                        region: Some(region.clone()),
                        points: pts.clone(),
                        breaklines: lines.clone(),
                        info: json!({}),
                        ..Patch::default()
                    })),
                ));
            } else {
                panic!("{name}: item kind {kind}");
            }
        }
        let g = graded_surface(&base, &points, &bls, &items, &build);
        let regions: Vec<Value> = g
            .regions
            .iter()
            .map(|r| r.as_ref().map_or(Value::Null, |r| json!(r.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect::<Vec<_>>())))
            .chain(g.extra.iter().map(|(_, r)| json!(r.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect::<Vec<_>>())))
            .collect();
        let info: Vec<Value> = g
            .infos
            .iter()
            .map(|i| json!({ "terrain": i.get("terrain") == Some(&json!(true)), "inside": i.get("inside").cloned().unwrap_or(Value::Null), "holes": i.get("holes").cloned().unwrap_or(Value::Null) }))
            .collect();
        let fin = g.final_pts.as_ref().map_or(Value::Null, |(p, b)| {
            json!({ "points": p.len(), "sz": p.iter().map(|q| q.z.unwrap_or(0.0)).sum::<f64>(), "breaklines": b.iter().map(dump_bl).collect::<Vec<_>>() })
        });
        let got = json!({
            "surface": g.surface.as_ref().map_or(Value::Null, dump_surf), "notes": g.notes.len(), "errors": g.errors.len(),
            "items": g.items_report.iter().map(|(n, p)| json!({ "name": n, "problems": p })).collect::<Vec<_>>(),
            "regions": regions, "owners": g.owners(), "info": info, "final": fin,
        });
        let _ = P2 { x: 0.0, y: 0.0 };
        assert_same(want, &got, name);
    }
}
