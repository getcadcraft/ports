//! `legendSwatch` (shapes.js, WB.4: a legend row's picture is the shape its markup type really has) against the JS run under node.
//! Oracle data: tests/data/swatch_oracle.json, made with `node ls.mjs`: imports app/shapes.js and draws every type (and an unknown
//! one) in two boxes through three affine maps (identity, a turn, a flip).

use cc_markup::shapes::{Seg, legend_swatch};
use serde_json::Value;

fn seg_of(v: &Value) -> Option<Seg> {
    let a = v.as_array()?;
    let n = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    Some(match a.first()?.as_str()? {
        "M" => Seg::M(n(1), n(2)),
        "L" => Seg::L(n(1), n(2)),
        "C" => Seg::C(n(1), n(2), n(3), n(4), n(5), n(6)),
        _ => Seg::Z,
    })
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn same(g: &Seg, w: &Seg) -> bool {
    match (g, w) {
        (Seg::M(a, b), Seg::M(c, d)) | (Seg::L(a, b), Seg::L(c, d)) => close(*a, *c) && close(*b, *d),
        (Seg::C(a, b, c, d, e, f), Seg::C(a2, b2, c2, d2, e2, f2)) => {
            [(a, a2), (b, b2), (c, c2), (d, d2), (e, e2), (f, f2)].iter().all(|(x, y)| close(**x, **y))
        }
        (Seg::Z, Seg::Z) => true,
        _ => false,
    }
}

#[test]
fn every_swatch_matches() {
    let rows: Vec<Value> =
        serde_json::from_str::<Value>(include_str!("data/swatch_oracle.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    assert_eq!(rows.len(), 3 * 21 * 2);
    for r in &rows {
        let f = |k: &str| r[k].as_f64().unwrap_or(f64::NAN);
        let at = |x: f64, y: f64| match r["ai"].as_u64() {
            Some(0) => [x, y],
            Some(1) => [100.0 + 0.8 * x - 0.6 * y, 50.0 + 0.6 * x + 0.8 * y],
            _ => [x, 200.0 - y],
        };
        let got = legend_swatch("#336699", r["type"].as_str().unwrap_or(""), &at, f("x"), f("y"), f("w"), f("h"));
        let want = r["v"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "{}", r["type"]);
        for (g, w) in got.iter().zip(&want) {
            let d: Vec<Seg> = w["d"].as_array().cloned().unwrap_or_default().iter().filter_map(seg_of).collect();
            assert_eq!(g.d.len(), d.len(), "{} path length", r["type"]);
            assert!(g.d.iter().zip(&d).all(|(a, b)| same(a, b)), "{} path {:?} vs {:?}", r["type"], g.d, d);
            assert_eq!(g.stroke.as_deref(), w["stroke"].as_str(), "{}", r["type"]);
            assert_eq!(g.fill.as_deref(), w["fill"].as_str(), "{}", r["type"]);
            assert!(
                close(g.w, w["w"].as_f64().unwrap_or(f64::NAN))
                    && close(g.alpha, w["alpha"].as_f64().unwrap_or(f64::NAN))
                    && close(g.falpha, w["falpha"].as_f64().unwrap_or(f64::NAN)),
                "{} widths",
                r["type"]
            );
            assert_eq!(
                (g.cap, g.join, g.blend),
                (w["cap"].as_str().unwrap_or("?"), w["join"].as_str().unwrap_or("?"), w["blend"].as_str()),
                "{}",
                r["type"]
            );
        }
    }
}
