//! wall-plan-graphics.js (BimCraft 0.17.0): the plan graphics of walls (draw/wall_plan_graphics.rs): every detail, openings of every kind
//! (shaped heads, niches), curved, tapered and sketch-stage walls, bad recipes, the layer priority at junctions, `layerPrimitives`,
//! `colorRgb` and `wallPlanEdges`. The joined outlines were made by the JavaScript's own wallOutlines and are recorded with each scene.
//! Expected values come from the JavaScript, recorded in data/wall_plan_graphics*_oracle.json by:
//!   node tests/wall_plan_graphics_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashMap;

use cc_bim::draw::m::V2;
use cc_bim::draw::opening_heads::Head;
use cc_bim::draw::wall_outlines::Outline;
use cc_bim::draw::wall_plan_graphics::{
    LayerOut, Material, Opts, PlanOp, PlanWall, Row, WallJoin, color_rgb, layer_primitives, wall_plan_edges, wall_plan_graphics,
};
use cc_bim::hatch_patterns::PatLine;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn num(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn jn(x: f64) -> J {
    if x.is_finite() { json!(x) } else { J::Null }
}
fn v2(v: &J) -> V2 {
    [num(&v[0]), num(&v[1])]
}
fn poly_of(v: &J) -> Vec<V2> {
    v.as_array().map(|a| a.iter().map(v2).collect()).unwrap_or_default()
}
fn jv(p: &V2) -> J {
    json!([jn(p[0]), jn(p[1])])
}
fn jpoly(p: &[V2]) -> J {
    J::Array(p.iter().map(jv).collect())
}
fn jpolys(p: &[Vec<V2>]) -> J {
    J::Array(p.iter().map(|q| jpoly(q)).collect())
}
fn opt_str(v: &J, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(str::to_string)
}
fn opt_f(v: &J, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.as_f64())
}
fn truthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) => false,
        Some(J::Bool(b)) => *b,
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(J::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn pat_lines(v: &J) -> Option<Vec<PatLine>> {
    v.as_array().map(|a| {
        a.iter()
            .map(|l| PatLine {
                angle: num(&l["angle"]),
                x: num(&l["x"]),
                y: num(&l["y"]),
                dx: num(&l["dx"]),
                dy: num(&l["dy"]),
                dashes: l["dashes"].as_array().map(|d| d.iter().map(num).collect()).unwrap_or_default(),
            })
            .collect()
    })
}
fn wall_of(w: &J) -> PlanWall {
    PlanWall {
        id: num(&w["id"]),
        guid: w["guid"].as_str().unwrap_or("").into(),
        a: v2(&w["a"]),
        b: v2(&w["b"]),
        t: num(&w["t"]),
        bulge: w.get("bulge").map_or(0.0, num),
        ext_side: opt_str(w, "extSide").unwrap_or_default(),
        ts: opt_f(w, "ts"),
        te: opt_f(w, "te"),
        fix: opt_str(w, "fix"),
        len: None,
        join_off: (false, false),
        joins: w.get("joins").and_then(|j| j.as_array()).map(|a| {
            a.iter()
                .map(|j| WallJoin {
                    key: j["key"].as_str().unwrap_or("").into(),
                    kind: j["kind"].as_str().unwrap_or("").into(),
                    pos: j["pos"].as_str().unwrap_or("").into(),
                    other: j["other"].as_str().unwrap_or("").into(),
                    other_pos: j["otherPos"].as_str().unwrap_or("").into(),
                    style: truthy(j.get("style")),
                    through: truthy(j.get("through")),
                })
                .collect()
        }),
        lod: w["assembly"].get("lod").and_then(|x| x.as_f64()),
        layers: w["assembly"].get("layers").and_then(|l| l.as_array()).cloned(),
    }
}
fn op_of(o: &J) -> PlanOp {
    PlanOp {
        wall: num(&o["wall"]),
        offset: num(&o["offset"]),
        width: num(&o["width"]),
        sill: num(&o["sill"]),
        height: num(&o["height"]),
        head: o.get("head").filter(|h| h.is_object()).map(|h| Head {
            kind: h["kind"].as_str().unwrap_or("").into(),
            rise: opt_f(h, "rise").unwrap_or(f64::NAN),
            radius: opt_f(h, "radius").unwrap_or(f64::NAN),
            pts: None,
        }),
        kind: opt_str(o, "kind").unwrap_or_default(),
        face: opt_str(o, "face").unwrap_or_default(),
        depth: opt_f(o, "depth").unwrap_or(f64::NAN),
    }
}
fn material_of(m: &J) -> Material {
    Material {
        id: m["id"].clone(),
        name: opt_str(m, "name"),
        color: opt_str(m, "color"),
        fill: opt_str(m, "fill"),
        fill_color: opt_str(m, "fillColor"),
        pattern_lines: m.get("patternLines").and_then(pat_lines),
    }
}
fn outline_of(o: &J) -> Outline {
    Outline {
        poly: poly_of(&o["poly"]),
        bulged: o["bulged"].as_array().map(|a| a.iter().map(|p| [num(&p[0]), num(&p[1]), num(&p[2])]).collect()),
        ends: o["ends"].as_array().map(|e| [[v2(&e[0][0]), v2(&e[0][1])], [v2(&e[1][0]), v2(&e[1][1])]]),
    }
}
fn opts_of(o: &J) -> Opts {
    let d = Opts::default();
    Opts {
        detail: opt_str(o, "detail").unwrap_or(d.detail),
        cut_z: opt_f(o, "cutZ").unwrap_or(d.cut_z),
        scale: opt_f(o, "scale").unwrap_or(d.scale),
        key_base: opt_f(o, "keyBase").unwrap_or(d.key_base),
        priority: o.get("priority").is_some_and(|x| truthy(Some(x))),
        sketch: o.get("sketch").map_or(d.sketch, |x| truthy(Some(x))),
    }
}
fn pat_json(l: &[PatLine]) -> J {
    J::Array(l.iter().map(|p| json!({ "angle": jn(p.angle), "x": jn(p.x), "y": jn(p.y), "dx": jn(p.dx), "dy": jn(p.dy), "dashes": p.dashes.iter().map(|d| jn(*d)).collect::<Vec<_>>() })).collect())
}
fn nums(v: &[f64]) -> J {
    J::Array(v.iter().map(|x| jn(*x)).collect())
}
fn layer_json(l: &LayerOut, sketch: bool) -> J {
    let mut o = json!({ "index": l.index, "materialId": l.material_id, "kind": l.kind, "thickness": jn(l.thickness), "from": jn(l.from), "to": jn(l.to),
        "polys": jpolys(&l.polys), "fill": l.fill, "color": l.color, "fillColor": l.fill_color, "hatch": nums(&l.hatch) });
    if let Some(m) = o.as_object_mut() {
        if !sketch {
            m.insert("materialName".into(), json!(l.material_name));
        }
        if let (Some(a), Some(b)) = (l.thickness_start, l.thickness_end) {
            m.insert("thicknessStart".into(), jn(a));
            m.insert("thicknessEnd".into(), jn(b));
        }
        if let Some(p) = &l.pattern_lines {
            m.insert("patternLines".into(), pat_json(p));
        }
        if let Some(s) = l.pattern_scale {
            m.insert("patternScale".into(), jn(s));
        }
    }
    o
}
fn row_json(r: &Row) -> J {
    let mut o = json!({ "key": jn(r.key), "guid": r.guid, "poly": jpoly(&r.poly), "pieces": jpolys(&r.pieces) });
    let Some(m) = o.as_object_mut() else { return o };
    if r.sketch {
        m.insert("sketch".into(), json!(true));
    }
    if let Some(ls) = &r.layers {
        m.insert("layers".into(), J::Array(ls.iter().map(|l| layer_json(l, r.sketch)).collect()));
    }
    if let Some(bs) = &r.boundaries {
        let v = bs
            .iter()
            .map(|b| {
                if b.join {
                    return json!({ "join": true, "paths": jpolys(&b.paths) });
                }
                let mut x = json!({ "offset": b.offset.map_or(J::Null, jn), "paths": jpolys(&b.paths) });
                if let Some(m) = x.as_object_mut() {
                    if let Some(s) = b.slant {
                        m.insert("slant".into(), json!([jn(s[0]), jn(s[1])]));
                    }
                    if b.membrane {
                        m.insert("membrane".into(), json!(true));
                        m.insert("color".into(), json!(b.color));
                    }
                }
                x
            })
            .collect();
        m.insert("boundaries".into(), J::Array(v));
    }
    if let Some(w) = r.graphic_warning {
        m.insert("graphicWarning".into(), json!(w));
    }
    if let Some(n) = r.layer_joins {
        m.insert("layerJoins".into(), json!(n));
    }
    o
}
struct Scene {
    walls: Vec<PlanWall>,
    ops: Vec<PlanOp>,
    outlines: HashMap<String, Outline>,
    materials: Option<Vec<Material>>,
}
fn scene_of(s: &J) -> Scene {
    Scene {
        walls: s["walls"].as_array().map(|a| a.iter().map(wall_of).collect()).unwrap_or_default(),
        ops: s["openings"].as_array().map(|a| a.iter().map(op_of).collect()).unwrap_or_default(),
        outlines: s["outlines"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), outline_of(v))).collect()).unwrap_or_default(),
        materials: s["materials"].as_array().map(|a| a.iter().map(material_of).collect()),
    }
}
fn graphics(sc: &Scene, o: &J) -> Result<Vec<Row>, String> {
    wall_plan_graphics(&sc.walls, &sc.outlines, &sc.ops, sc.materials.as_deref(), &opts_of(o)).map_err(|e| e.0)
}
fn result_json(r: Result<Vec<Row>, String>) -> J {
    match r {
        Ok(rows) => json!({ "ok": rows.iter().map(row_json).collect::<Vec<_>>() }),
        Err(e) => json!({ "threw": e }),
    }
}
fn run_cases(file: &str) -> usize {
    let d = load(file);
    let scenes: HashMap<String, Scene> =
        d["scenes"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), scene_of(v))).collect()).unwrap_or_default();
    let mut n = 0;
    for (i, c) in d["cases"].as_array().unwrap().iter().enumerate() {
        let name = c["scene"].as_str().unwrap();
        let sc = scenes.get(name).unwrap_or_else(|| panic!("scene {name}"));
        let got = result_json(graphics(sc, &c["opts"]));
        close(&got, &c["result"], &format!("{file} case {i} {name} {}", c["opts"]));
        n += 1;
    }
    n
}

#[test]
fn hand_made_scenes_agree_with_the_javascript() {
    assert!(run_cases("wall_plan_graphics_oracle.json") >= 30);
}
#[test]
fn random_scenes_agree_with_the_javascript() {
    assert!(run_cases("wall_plan_graphics2_oracle.json") >= 15);
}
#[test]
fn primitives_colours_and_edges_agree_with_the_javascript() {
    let d = load("wall_plan_graphics3_oracle.json");
    let first = load("wall_plan_graphics_oracle.json");
    let room = scene_of(&first["scenes"]["room"]);
    let rows = graphics(&room, &json!({ "detail": "fine", "priority": true })).unwrap_or_default();
    let dash = |_: &str, fallback: &J| fallback.clone();
    let mut np = 0;
    for p in d["prims"].as_array().unwrap() {
        let got = match p["fn"].as_str().unwrap() {
            "colorRgb" => json!(color_rgb(p["color"].as_str().unwrap()).iter().map(|x| jn(*x)).collect::<Vec<_>>()),
            _ => {
                let guid = p["row"].as_str().unwrap();
                let row = if guid == "M1" {
                    // a membrane layer (a line of no thickness)
                    graphics(&scene_of(&first["scenes"]["membrane"]), &json!({ "detail": "fine" })).unwrap_or_default().remove(0)
                } else {
                    rows.iter().find(|r| r.guid == guid).cloned().unwrap_or_default()
                };
                let m1 = guid == "M1";
                let mark_fn = |l: &LayerOut| if m1 { json!("x") } else { json!({ "idx": l.index, "fill": l.fill }) };
                let mark: Option<&dyn Fn(&LayerOut) -> J> = if p["mark"].as_bool() == Some(true) { Some(&mark_fn) } else { None };
                J::Array(layer_primitives(&row, mark, &dash))
            }
        };
        close(&got, &p["result"], &format!("prim {np} {}", p["fn"]));
        np += 1;
    }
    assert!(np >= 22, "{np}");
    for e in d["edgeCases"].as_array().unwrap() {
        let rows: Vec<Row> = e["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| Row {
                pieces: r["pieces"].as_array().map(|a| a.iter().map(poly_of).collect()).unwrap_or_default(),
                join_fill: r["joinFill"].as_array().map(|a| a.iter().map(poly_of).collect()),
                ..Default::default()
            })
            .collect();
        let got = jpolys(&wall_plan_edges(&rows));
        close(&got, &e["result"], &format!("edges {}", e["name"]));
    }
}
