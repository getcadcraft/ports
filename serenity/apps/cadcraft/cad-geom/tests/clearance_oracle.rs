//! clearance.rs (clearance.js: `primDistance`, `clearanceBetween`, `clearancePairs`, `cloudFrame`; CadCraft 0.17.0) against the
//! JavaScript. `tests/data/clearance_oracle.json` was made by `node clearance_oracle.mjs <0.17.0 app dir>
//! > data/clearance_oracle.json`: 20 pairs of lines and arcs (crossing, parallel, apart, circles nested and concentric, arcs
//! that miss), 14 pairs of drawing objects (lines, circles, a bulged polyline, a point, an arc, text and a dimension as boxes),
//! nine searches over sets of objects (a fixed gap, the widening search, a limit, two sets, the same set twice, none) and
//! three cloud frames. The JavaScript's search with a gap of 0 finds nothing (its box test is `>= min(best, 0)`); so does this.

use cc_cad::entity::Entity;
use cc_cad_geom::clearance::*;
use cc_cad_geom::geom::Prim;
use serde_json::Value;

fn close(x: f64, y: f64, what: &str) {
    assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}
fn prim(v: &Value) -> Prim {
    let n = |k: &str| v[k].as_f64().unwrap();
    if v["k"] == "L" {
        Prim::l(n("x1"), n("y1"), n("x2"), n("y2"))
    } else {
        let mut p = Prim::a(n("cx"), n("cy"), n("r"), n("a0"), n("a1"));
        p.full = v["full"].as_bool().unwrap_or(false);
        p
    }
}
fn pt(p: Option<Pt>, w: &Value, what: &str) {
    let p = p.unwrap();
    close(p.x, w["x"].as_f64().unwrap(), &format!("{what} x"));
    close(p.y, w["y"].as_f64().unwrap(), &format!("{what} y"));
}
fn pair(g: &Pair, w: &Value, what: &str) {
    assert_eq!(g.a, w["a"].as_u64().unwrap(), "{what} a");
    assert_eq!(g.b, w["b"].as_u64().unwrap(), "{what} b");
    close(g.distance, w["distance"].as_f64().unwrap(), &format!("{what} distance"));
    pt(Some(g.point_a), &w["point_a"], &format!("{what} point_a"));
    pt(Some(g.point_b), &w["point_b"], &format!("{what} point_b"));
    assert_eq!(g.touching, w["touching"].as_bool().unwrap(), "{what} touching");
    assert_eq!(g.boxed, w["box"].as_bool().unwrap(), "{what} box");
}

#[test]
fn clearance_matches() {
    let o: Value = serde_json::from_str(include_str!("data/clearance_oracle.json")).unwrap();
    for c in o["prims"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let r = prim_distance(&prim(&c["p"]), &prim(&c["q"]));
        let w = &c["r"];
        match w["d"].as_f64() {
            Some(d) => close(r.d, d, &format!("prim {name} d")),
            None => assert!(r.d.is_infinite(), "prim {name}: {}", r.d),
        }
        if w["a"].is_object() {
            pt(r.a, &w["a"], &format!("prim {name} a"));
            pt(r.b, &w["b"], &format!("prim {name} b"));
        } else {
            assert!(r.a.is_none(), "prim {name}");
        }
    }
    let ents: Vec<Entity> = o["ents"].as_array().unwrap().iter().map(Entity::from_value).collect();
    let by = |id: u64| ents.iter().find(|e| e.id == Some(id)).unwrap();
    let mut measured = 0;
    for c in o["between"].as_array().unwrap() {
        let (a, b) = (c["a"].as_u64().unwrap(), c["b"].as_u64().unwrap());
        let r = clearance_between(by(a), by(b), None);
        match (&r, &c["r"]) {
            (None, Value::Null) => {}
            (Some(g), w) => {
                measured += 1;
                pair(g, w, &format!("between {a} {b}"));
            }
            (None, w) => panic!("between {a} {b}: nothing, want {w}"),
        }
    }
    assert!(measured >= 12, "{measured}");
    let pick = |ids: &Value| -> Vec<Entity> { ids.as_array().unwrap().iter().map(|i| by(i.as_u64().unwrap()).clone()).collect() };
    let mut found = 0;
    for c in o["pairs"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let a = pick(&c["a"]);
        let b = c["b"].is_array().then(|| pick(&c["b"]));
        let r = clearance_pairs(&a, b.as_deref(), None, c["minGap"].as_f64(), usize::try_from(c["limit"].as_u64().unwrap()).unwrap());
        let w = &c["r"];
        let wp = w["pairs"].as_array().unwrap();
        assert_eq!(r.pairs.len(), wp.len(), "pairs {name}");
        for (i, (g, x)) in r.pairs.iter().zip(wp).enumerate() {
            pair(g, x, &format!("pairs {name} #{i}"));
        }
        found += r.pairs.len();
        assert_eq!(r.looked_at as u64, w["looked_at"].as_u64().unwrap(), "pairs {name} looked_at");
        assert_eq!(r.truncated, w["truncated"].as_bool().unwrap(), "pairs {name} truncated");
        assert_eq!(r.candidates as u64, w["candidates"].as_u64().unwrap(), "pairs {name} candidates");
        let bm: Vec<u64> = w["box_measured"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
        assert_eq!(r.box_measured, bm, "pairs {name} box_measured");
    }
    assert!(found > 80, "{found}");
    for c in o["cloud"].as_array().unwrap() {
        let p = |v: &Value| Pt { x: v["x"].as_f64().unwrap(), y: v["y"].as_f64().unwrap() };
        let r = cloud_frame(p(&c["pa"]), p(&c["pb"]), c["h"].as_f64().unwrap());
        for (g, w) in r.iter().zip(c["r"].as_array().unwrap()) {
            pt(Some(*g), w, "cloud");
        }
    }
}
