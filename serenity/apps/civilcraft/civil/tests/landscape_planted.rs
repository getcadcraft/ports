//! landscape/areas.js `clipRegion`, landscape/planted.js (planted areas), landscape/planting.js `placed`, and the plants of site3d.js
//! `siteInput` (site3d-landscape.js `landscapeInput`) against the 0.17.0 JavaScript.
//! Oracle: `APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs pl_oracle.mjs > ../data/landscape_planted_oracle.json` from
//! `tests/oracle_js_w5_v1` (the loader needs the vendored delaunator and robust-predicates in an `nm/` folder next to it).
mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::landscape_areas::{Region, clip_region, point_in, poly_area, seg_cross};
use cc_civil::landscape_planted::*;
use cc_civil::landscape_planting::{Index, species_index};
use cc_civil::plants_seed::{plants_seed, seed_index};
use cc_civil::points::Pt;
use cc_civil::project::Project;
use cc_civil::site3d::{site_input, site_input_with};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/landscape_planted_oracle.json")).unwrap_or(Value::Null)
}
fn p(x: f64, y: f64) -> P2 {
    P2 { x, y }
}
fn sq(x: f64, y: f64, w: f64, h: f64) -> Vec<P2> {
    vec![p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)]
}
fn head(a: &[Value], n: usize) -> Value {
    json!({ "n": a.len(), "first": a.iter().take(n).collect::<Vec<_>>(), "last": a.iter().skip(a.len().saturating_sub(n)).collect::<Vec<_>>() })
}
fn num(v: f64) -> Value {
    if v.is_finite() { json!(v) } else { Value::Null }
}
fn sum_obj(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0),
        Value::Array(a) => a.iter().map(sum_obj).sum(),
        Value::Object(m) => m.values().map(sum_obj).sum(),
        _ => 0.0,
    }
}
fn grid() -> Vec<P2> {
    let mut g = Vec::new();
    let mut y = -2.0;
    while y <= 22.0 {
        let mut x = -2.0;
        while x <= 22.0 {
            g.push(p(x, y));
            x += 2.5;
        }
        y += 2.5;
    }
    g
}
fn region_of(r: &Region, probes: &[P2]) -> Value {
    let ins: String = probes.iter().map(|q| if r.inside(q.x, q.y) { '1' } else { '0' }).collect();
    let near: Vec<Value> = probes
        .iter()
        .map(|q| {
            let d = r.near(q.x, q.y);
            if d.is_finite() { json!(d) } else { json!("inf") }
        })
        .collect();
    let edges: Vec<Value> = r.edges.iter().map(|e| json!([e.a.x, e.a.y, e.b.x, e.b.y, e.from()])).collect();
    let sum: f64 = r.edges.iter().map(|e| e.a.x + e.a.y + e.b.x + e.b.y).sum();
    json!({ "area": r.area, "perimeter": r.perimeter, "outlineLength": r.outline_length, "cutLength": r.cut_length, "capped": r.capped,
        "edges": head(&edges, 4), "edgeSum": sum, "cuts": r.edges.iter().filter(|e| e.cut).count(), "ins": ins, "near": near })
}

#[test]
fn clip_region_is_the_javascripts() {
    let o = oracle();
    let g = grid();
    let nan = p(20.0, f64::NAN);
    type Case<'a> = (&'a str, Vec<P2>, Vec<Vec<P2>>);
    let cases: Vec<Case> = vec![
        ("square", sq(0.0, 0.0, 20.0, 20.0), vec![]),
        ("one hole", sq(0.0, 0.0, 20.0, 20.0), vec![sq(5.0, 5.0, 6.0, 6.0)]),
        ("two overlapping holes", sq(0.0, 0.0, 20.0, 20.0), vec![sq(4.0, 4.0, 8.0, 8.0), sq(8.0, 8.0, 8.0, 8.0)]),
        ("hole sticking out", sq(0.0, 0.0, 20.0, 20.0), vec![sq(15.0, 15.0, 10.0, 10.0)]),
        ("hole outside", sq(0.0, 0.0, 20.0, 20.0), vec![sq(30.0, 30.0, 5.0, 5.0)]),
        ("hole covers outline", sq(0.0, 0.0, 20.0, 20.0), vec![sq(-5.0, -5.0, 30.0, 30.0)]),
        ("hole equal to outline", sq(0.0, 0.0, 20.0, 20.0), vec![sq(0.0, 0.0, 20.0, 20.0)]),
        (
            "clockwise outline, triangle hole",
            sq(0.0, 0.0, 20.0, 20.0).into_iter().rev().collect(),
            vec![vec![p(5.0, 5.0), p(15.0, 5.0), p(10.0, 14.0)]],
        ),
        ("concave", vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 20.0), p(10.0, 8.0), p(0.0, 20.0)], vec![sq(2.0, 1.0, 4.0, 3.0)]),
        ("hole sharing an edge", sq(0.0, 0.0, 20.0, 20.0), vec![sq(0.0, 0.0, 10.0, 20.0)]),
        ("hole touching the corner", sq(0.0, 0.0, 20.0, 20.0), vec![sq(15.0, 15.0, 5.0, 5.0)]),
        ("degenerate hole", sq(0.0, 0.0, 20.0, 20.0), vec![vec![p(1.0, 1.0), p(2.0, 2.0), p(3.0, 3.0)], vec![p(1.0, 1.0), p(2.0, 2.0)]]),
        ("two points", vec![p(0.0, 0.0), p(1.0, 1.0)], vec![]),
        ("nan point", vec![p(0.0, 0.0), nan, p(20.0, 0.0), p(20.0, 20.0), p(0.0, 20.0)], vec![vec![], sq(5.0, 5.0, 2.0, 2.0)]),
        ("no holes arg", sq(0.0, 0.0, 5.0, 5.0), vec![]),
    ];
    let mut want = o["clip"].as_array().cloned().unwrap_or_default().into_iter();
    for (name, outline, holes) in &cases {
        let w = want.next().unwrap_or(Value::Null);
        let mut got = region_of(&clip_region(outline, holes, 6000), &g);
        got["name"] = json!(name);
        assert_same(&w, &got, name);
    }
    for (name, max) in [("capped at 10 edges", 10), ("capped at 5", 5)] {
        let w = want.next().unwrap_or(Value::Null);
        let mut got = region_of(&clip_region(&sq(0.0, 0.0, 20.0, 20.0), &[sq(4.0, 4.0, 8.0, 8.0), sq(8.0, 8.0, 8.0, 8.0)], max), &g);
        got["name"] = json!(name);
        assert_same(&w, &got, name);
    }
    assert!(want.next().is_none());
    let rect = sq(0.0, 0.0, 4.0, 3.0);
    let rev: Vec<P2> = rect.iter().rev().copied().collect();
    let probes = [(2.0, 1.0), (5.0, 1.0), (0.0, 0.0), (4.0, 3.0), (2.0, 3.0)];
    let inside: Vec<bool> = probes.iter().map(|(x, y)| point_in(*x, *y, &rect)).collect();
    let h = json!({
        "polyArea": [poly_area(&rect), poly_area(&rev), poly_area(&[])],
        "pointIn": inside,
        "segCross": [
            seg_cross(p(0.0, 0.0), p(4.0, 4.0), p(0.0, 4.0), p(4.0, 0.0)), seg_cross(p(0.0, 0.0), p(4.0, 0.0), p(0.0, 1.0), p(4.0, 1.0)),
            seg_cross(p(0.0, 0.0), p(2.0, 0.0), p(2.0, 0.0), p(2.0, 3.0)), seg_cross(p(0.0, 0.0), p(1.0, 0.0), p(2.0, -1.0), p(2.0, 1.0)),
            seg_cross(p(0.0, 0.0), p(4.0, 0.0), p(1.0, -1.0), p(1.0, 0.0)),
        ],
    });
    assert_same(&o["helpers"], &h, "helpers");
}

fn raw_areas() -> Value {
    let pts = |v: Vec<P2>| v.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>();
    json!([
        { "id": "l1", "kind": "lawn", "name": "Front lawn", "pts": pts(sq(10.0, 10.0, 30.0, 20.0)) },
        { "id": "l2", "kind": "bed", "pts": pts(sq(50.0, 10.0, 20.0, 20.0)),
          "mix": [{ "key": "acer-campestre", "pct": 60, "cv": "x1" }, { "key": "abelia-x-grandiflora", "pct": 40, "sup": "c5" }, { "key": "BAD KEY", "pct": 10 }, { "key": "x", "pct": 0 }],
          "spacing": 2.5, "buildup": { "topsoil": 0.4, "mulch": 0.1, "membrane": true, "edging": "timber" }, "angle": -30, "seed": 7, "level": 101.5 },
        { "id": "l3", "kind": "nonsense", "name": "x".repeat(200), "pts": [{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }, { "x": 1, "y": 1 }], "pattern": "square", "angle": 725, "seed": 2.5, "clip": false, "spacing": 0.01 },
        { "id": "l4", "kind": "meadow", "pts": [{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }], "mix": [] },
        { "id": "bad", "kind": "bed", "pts": pts(sq(0.0, 0.0, 3.0, 3.0)) }, null, 5,
        { "id": "l5", "pts": [{ "x": null, "y": 0 }, { "x": 1, "y": 1 }, { "x": 2, "y": 2 }, { "x": 3, "y": 3 }], "buildup": { "topsoil": -1, "mulch": 200, "membrane": "yes", "edging": "gold" } },
        { "id": "l6", "kind": "groundcover", "name": "tab\there", "pts": pts(sq(100.0, 100.0, 5.0, 5.0)), "link": { "source": "x" } },
    ])
}

#[test]
fn planted_areas_are_cleaned_as_the_javascript_does() {
    let o = oracle();
    let raw = raw_areas();
    assert_same(&o["cleaned"]["m"], &json!(clean_areas(Some(&raw), "m")), "cleaned m");
    assert_same(&o["cleaned"]["ft"], &json!(clean_areas(Some(&raw), "ft")), "cleaned ft");
    assert_same(&o["cleaned"]["notArray"], &json!(clean_areas(Some(&json!("x")), "m")), "cleaned notArray");
    let mut d = Vec::new();
    for k in ["lawn", "bed", "meadow", "groundcover", "other"] {
        for u in ["m", "ft"] {
            let b = area_defaults(k, u);
            d.push(json!([k, u, { "topsoil": b.topsoil, "mulch": b.mulch, "membrane": b.membrane, "edging": b.edging }]));
        }
    }
    assert_same(&o["defaults"], &json!(d), "defaults");
}

fn ls_of(o: &Value) -> Value {
    o["ls"].clone()
}
fn index_of(ls: &Value) -> Index {
    species_index(&[], ls["palette"].as_array().map_or(&[], Vec::as_slice))
}
fn fill_sum(f: &cc_civil::landscape_planting::BedFill) -> Value {
    let pts: Vec<Value> = f.pts.iter().map(|q| json!([q.x, q.y, q.key])).collect();
    let counts: serde_json::Map<String, Value> = f.counts.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    json!({ "n": f.pts.len(), "sum": f.pts.iter().map(|q| q.x + q.y).sum::<f64>(), "head": head(&pts, 3), "counts": counts, "mixCounts": f.mix_counts,
        "spacing": f.spacing, "area": f.area, "capped": f.capped })
}

#[test]
fn planted_areas_are_filled_and_measured_as_the_javascript_does() {
    let o = oracle();
    let ls = ls_of(&o);
    let index = index_of(&ls);
    let g = grid();
    let obs: Vec<Value> = obstacles(&ls)
        .iter()
        .map(|b| json!({ "id": b.id, "kind": b.kind, "pts": b.pts.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>() }))
        .collect();
    assert_same(&o["obstacles"], &json!(obs), "obstacles");
    let areas: Vec<Value> = ls["areas"].as_array().cloned().unwrap_or_default();
    let mut got = Vec::new();
    for a in &areas {
        let q = area_quantities(a, &ls, &index, "m");
        let counts: serde_json::Map<String, Value> = q.counts.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        got.push(json!({ "id": a["id"], "region": region_of(&q.region, &g), "fill": fill_sum(&q.fill),
            "q": { "area": q.area, "perimeter": q.perimeter, "edging": q.edging, "topsoil": q.topsoil, "mulch": q.mulch, "membrane": q.membrane,
                "plants": q.plants, "mixCounts": q.mix_counts, "counts": counts, "clipped": q.clipped } }));
    }
    assert_same(&o["areas"], &json!(got), "areas");
    assert_same(&o["items"]["m"], &json!(area_quantity_items(&ls, &index, "m")), "items m");
    assert_same(&o["items"]["ft"], &json!(area_quantity_items(&ls, &index, "ft")), "items ft");
    let zf = |x: f64, y: f64| Some(100.0 + x * 0.01 + y * 0.004);
    assert_same(&o["elements"], &json!(area_elements(&ls, &index, "m", Some(&zf))), "elements");
    assert_same(&o["elementsNoZ"], &json!(area_elements(&ls, &index, "m", None)), "elementsNoZ");
    let grade: Vec<Value> = area_grade_items(&ls);
    assert_same(&o["gradeItems"], &json!(grade), "gradeItems");
    let scene: Vec<Value> =
        area_scene(&ls, &index, "m").iter().map(|s| json!({ "id": s.a["id"], "area": s.region.area, "n": s.fill.pts.len() })).collect();
    assert_same(&o["scene"], &json!(scene), "scene");
}

#[test]
fn every_plant_of_the_project_is_placed_as_the_javascript_does() {
    let o = oracle();
    let ls = ls_of(&o);
    let index = index_of(&ls);
    let za = |x: f64, y: f64| if x > 150.0 { None } else { Some(100.0 + x * 0.01 + y * 0.004) };
    let pl = |z: Option<&dyn Fn(f64, f64) -> Option<f64>>| {
        let r = placed(&ls, &index, "m", z);
        let mut by = serde_json::Map::new();
        for q in &r {
            let n = by.get(q.from).and_then(Value::as_f64).unwrap_or(0.0) + 1.0;
            by.insert(q.from.to_string(), json!(n));
        }
        let rows: Vec<Value> = r.iter().map(|q| json!([q.x, q.y, q.z, q.key, q.from, q.id])).collect();
        json!({ "n": r.len(), "by": by, "sum": r.iter().map(|q| q.x + q.y + q.z.unwrap_or(0.0)).sum::<f64>(), "nullZ": r.iter().filter(|q| q.z.is_none()).count(), "head": head(&rows, 4) })
    };
    assert_same(&o["placed"]["noZ"], &pl(None), "noZ");
    assert_same(&o["placed"]["zAt"], &pl(Some(&za)), "zAt");
    let ft = placed(&ls, &index, "ft", None);
    assert_same(&o["placed"]["ft"], &json!({ "n": ft.len(), "sum": ft.iter().map(|q| q.x + q.y).sum::<f64>() }), "ft");
}

fn project(ls: &Value) -> Project {
    let mut pr = Project::new();
    let mut pts = Vec::new();
    let mut n = 1usize;
    let mut x = 0.0;
    while x <= 200.0 {
        let mut y = -100.0;
        while y <= 150.0 {
            pts.push(Pt { n: n.to_string(), x, y, z: Some(100.0 + x * 0.01 + y * 0.004), d: "G".into(), blk: None });
            n += 1;
            y += 10.0;
        }
        x += 10.0;
    }
    pr.set_points(pts, "ground");
    pr.state["units"] = json!("m");
    pr.state["landscape"] = ls.clone();
    pr
}
fn site_summary(pr: &mut Project, species: Option<&Index>) -> Value {
    let inp = site_input_with(pr, species);
    let pl = &inp.ext.plants;
    let rows: Vec<Value> = pl
        .iter()
        .map(|q| {
            let mut r = json!({ "x": q.x, "y": q.y, "z": q.z, "h": q.h, "s": q.s, "type": q.type_, "form": q.form, "foliage": q.foliage,
            "owner": { "kind": q.owner.kind, "id": q.owner.id, "name": q.owner.name }, "seed": q.seed });
            if q.simple {
                r["simple"] = json!(true);
            }
            r
        })
        .collect();
    let mut owners: Vec<String> = Vec::new();
    for q in pl {
        let s = format!(
            "{}:{}:{}",
            q.owner.kind,
            q.owner.id.as_ref().and_then(Value::as_str).unwrap_or(""),
            q.owner.name.as_ref().and_then(Value::as_str).unwrap_or("")
        );
        if !owners.contains(&s) {
            owners.push(s);
        }
    }
    let seeds: Vec<Value> = pl.iter().map(|q| json!(q.seed)).collect();
    let flat: Vec<Value> = pl.iter().map(|q| json!([q.x, q.y, q.z, q.h, q.s])).collect();
    json!({ "unknown": inp.ext.plants_unknown, "n": pl.len(), "sum": sum_obj(&json!(flat)), "nullZ": pl.iter().filter(|q| q.z.is_none()).count(),
        "head": head(&rows, 6), "owners": owners, "seeds": head(&seeds, 3), "hard": inp.ext.hard.len() })
}
/// The JavaScript's plant rows also carry `grownH` / `grownS` (the grown size, used by the renderer's plant kinds); the Rust `Plant` has none.
fn without_grown(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(a) = v["head"]["first"].as_array_mut() {
        for r in a {
            if let Some(m) = r.as_object_mut() {
                m.remove("grownH");
                m.remove("grownS");
            }
        }
    }
    if let Some(a) = v["head"]["last"].as_array_mut() {
        for r in a {
            if let Some(m) = r.as_object_mut() {
                m.remove("grownH");
                m.remove("grownS");
            }
        }
    }
    v
}

#[test]
fn the_site_input_lists_the_plants_as_the_javascript_does() {
    let o = oracle();
    let ls = ls_of(&o);
    let mut pr = project(&ls);
    let mut want = o["site"].clone();
    for k in ["plain", "withSeed", "young", "plant"] {
        want[k] = without_grown(&want[k]);
    }
    assert_same(&want["plain"], &site_summary(&mut pr, None), "plain");
    let seed = seed_index(ls["palette"].as_array().map_or(&[], Vec::as_slice));
    assert_same(&want["withSeed"], &site_summary(&mut pr, Some(&seed)), "withSeed");
    let mut l2 = ls.clone();
    l2["show"] = json!("young");
    l2["plants3d"] = json!("simple");
    let mut pr2 = project(&l2);
    assert_same(&want["young"], &site_summary(&mut pr2, None), "young");
    let mut l3 = ls.clone();
    l3["show"] = json!("plant");
    l3["plants3d"] = json!("forms");
    let mut pr3 = project(&l3);
    assert_same(&want["plant"], &site_summary(&mut pr3, None), "plant");
    // without a landscape there are no plants
    let mut empty = Project::new();
    assert_eq!(site_input(&mut empty).ext.plants.len(), 0);
}

#[test]
fn the_seed_list_is_the_one_the_application_ships() {
    let seed = plants_seed();
    assert_eq!(seed.len(), 421);
    assert_eq!(seed.first().and_then(|s| s.get("key")).and_then(Value::as_str), Some("acer-campestre"));
    let idx = seed_index(&[]);
    assert_eq!(idx.len(), 421);
}
