//! tool-tray-solid.js (0.17.0), the manifold half: pocketShape, checkTray, rectCross, extrudeTris, boundsOfShape, traySolid, arrange, fitToTools.
//! Expected values: ModelCraft 0.17.0's module run under node on the real manifold-3d 3.5.4 wasm (tests/data/tool_tray_solid_oracle.json):
//!   MC_APP=<modelcraft-0.17.0>/app node o_tray2.mjs tests/data/tool_tray_solid_oracle.json <manifold-3d>/manifold.js
//! (o_tray2.mjs imports tool-tray-solid.js and print-solid.js, joins and cuts with print-solid's booleanTris). Floats to 1e-6 (the kernel's meshes are f32).

use cc_io_m3d::tool_tray_solid::*;
use cc_m3d::tool_tray::{Item, Settings, clean_item, clean_settings};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/tool_tray_solid_oracle.json")).unwrap_or(Value::Null)
}
fn f(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if s == "@nan" => f64::NAN,
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        _ => f64::NAN,
    }
}
fn near(a: f64, b: f64, what: &str) {
    let tol = 1e-6 * (1.0 + b.abs());
    assert!((a - b).abs() <= tol || (a.is_nan() && b.is_nan()), "{what}: rust {a} js {b}");
}
fn opt(v: &Value, k: &str) -> Option<f64> {
    v.get(k).filter(|x| !x.is_null()).map(f)
}
fn setup(c: &Value) -> (Settings, Vec<Item>) {
    let s = clean_settings(&c["S0"]);
    let items = c["raw"].as_array().map(|a| a.iter().filter_map(clean_item).collect()).unwrap_or_default();
    (s, items)
}
fn name(c: &Value) -> String {
    format!("{}/{}", c["s"].as_str().unwrap_or("?"), c["t"].as_str().unwrap_or("?"))
}

#[test]
fn check_tray_matches() {
    let o = oracle();
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 150);
    let mut codes = std::collections::BTreeSet::new();
    for c in &cases {
        let (s, items) = setup(c);
        let got = check_tray(&s, &items);
        let want = c["check"]["ok"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "{}: problems {got:?}", name(c));
        for (g, w) in got.iter().zip(&want) {
            codes.insert(g.code);
            assert_eq!(Some(g.code), w["code"].as_str(), "{}", name(c));
            assert_eq!(g.i.map(|x| x as f64), opt(w, "i"), "{} i", name(c));
            assert_eq!(g.j.map(|x| x as f64), opt(w, "j"), "{} j", name(c));
            for (a, k) in [(g.max, "max"), (g.depth, "depth"), (g.floor, "floor"), (g.need, "need")] {
                assert_eq!(a.is_some(), opt(w, k).is_some(), "{} {k}", name(c));
                if let (Some(a), Some(b)) = (a, opt(w, k)) {
                    near(a, b, k);
                }
            }
        }
    }
    for k in ["floor", "outside", "overlap", "holefit", "holes"] {
        assert!(codes.contains(k), "no case reaches {k}");
    }
}

#[test]
fn pockets_and_bounds_match() {
    let o = oracle();
    for c in o["cases"].as_array().cloned().unwrap_or_default() {
        let (s, items) = setup(&c);
        let want = c["pockets"]["ok"].as_array().cloned().unwrap_or_default();
        assert_eq!(items.len(), want.len());
        for (it, w) in items.iter().zip(&want) {
            let cs = pocket_shape(&s, it);
            near(cs.area(), f(&w["area"]), "area");
            assert_eq!(cs.num_vert() as f64, f(&w["nv"]), "{} nv", name(&c));
            assert_eq!(cs.num_contour() as f64, f(&w["nc"]), "{} nc", name(&c));
            let (lo, hi) = cs.bounds();
            for k in 0..2 {
                near(lo[k], f(&w["b"]["min"][k]), "min");
                near(hi[k], f(&w["b"]["max"][k]), "max");
            }
            let (blo, bhi) = bounds_of_shape(&s, it);
            for k in 0..2 {
                near(blo[k], f(&w["bb"]["min"][k]), "bb min");
                near(bhi[k], f(&w["bb"]["max"][k]), "bb max");
            }
        }
    }
}

fn digest(tris: &[[[f64; 3]; 3]]) -> (usize, f64, f64, [f64; 3], [f64; 3]) {
    let (mut s, mut a) = (0.0, 0.0);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for t in tris {
        for p in t {
            for k in 0..3 {
                s += p[k];
                a += p[k].abs();
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (tris.len(), s, a, lo, hi)
}

#[test]
fn tray_solid_matches() {
    let o = oracle();
    let (mut made, mut refused) = (0, 0);
    for c in o["cases"].as_array().cloned().unwrap_or_default() {
        let items: Vec<Value> = c["raw"].as_array().cloned().unwrap_or_default();
        let got = tray_solid(&c["S0"], &items);
        let r = &c["tray"];
        if let Some(w) = r.get("ok") {
            let (tris, st) = got.unwrap_or_else(|e| panic!("{}: {e:?}", name(&c)));
            made += 1;
            let ws = &w["stats"];
            near(st.width, f(&ws["width"]), "width");
            near(st.depth, f(&ws["depth"]), "depth");
            near(st.height, f(&ws["height"]), "height");
            near(st.volume, f(&ws["volume"]), "volume");
            near(st.removed, f(&ws["removed"]), "removed");
            assert_eq!(st.triangles as f64, f(&ws["triangles"]), "{} triangles", name(&c));
            assert_eq!(st.tools as f64, f(&ws["tools"]));
            near(st.holes, f(&ws["holes"]), "holes");
            assert_eq!(st.block, ws["kind"] == "block");
            assert_eq!(st.units.is_some(), !ws["units"].is_null());
            let d = digest(&tris);
            let wd = &w["d"];
            assert_eq!(d.0 as f64, f(&wd["tris"]), "{} tris", name(&c));
            near(d.1, f(&wd["s"]), "sum");
            near(d.2, f(&wd["a"]), "abs sum");
            for k in 0..3 {
                near(d.3[k], f(&wd["lo"][k]), "lo");
                near(d.4[k], f(&wd["hi"][k]), "hi");
            }
        } else {
            refused += 1;
            let Err(TrayError::Refused { code, problem }) = got else { panic!("{}: expected a refusal, got {got:?}", name(&c)) };
            assert_eq!(Some(code), r["code"].as_str(), "{}", name(&c));
            let ex = &r["extra"];
            if let Some(p) = problem {
                assert_eq!(p.i.map(|x| x as f64), opt(ex, "i"));
                assert_eq!(p.j.map(|x| x as f64), opt(ex, "j"));
                assert_eq!(p.max.is_some(), opt(ex, "max").is_some());
            }
        }
    }
    assert!(made >= 30 && refused >= 30, "made {made} refused {refused}");
}

#[test]
fn arrange_matches() {
    let o = oracle();
    let mut unfit_seen = false;
    for c in o["cases"].as_array().cloned().unwrap_or_default() {
        let (s, items) = setup(&c);
        let w = &c["arrange"]["ok"];
        let got = arrange(&s, &items);
        let want: Vec<Value> = w["items"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.items.len(), want.len());
        for (g, w) in got.items.iter().zip(&want) {
            near(g.x, f(&w["x"]), "x");
            near(g.y, f(&w["y"]), "y");
            near(g.angle, f(&w["angle"]), "angle");
        }
        let wu: Vec<f64> = w["unfit"].as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default();
        let gu: Vec<f64> = got.unfit.iter().map(|x| *x as f64).collect();
        assert_eq!(gu, wu, "{} unfit", name(&c));
        unfit_seen |= !wu.is_empty();
    }
    assert!(unfit_seen, "no case leaves a tool unplaced");
}

#[test]
fn fit_to_tools_matches() {
    let o = oracle();
    for c in o["cases"].as_array().cloned().unwrap_or_default() {
        let (s, items) = setup(&c);
        let w = &c["fit"]["ok"];
        let (gs, gi) = fit_to_tools(&s, &items);
        for (k, v) in [("l", gs.l), ("w", gs.w), ("h", gs.h), ("u", gs.u), ("v", gs.v), ("n", gs.n)] {
            near(v, f(&w["settings"][k]), &format!("{} settings.{k}", name(&c)));
        }
        let want: Vec<Value> = w["items"].as_array().cloned().unwrap_or_default();
        assert_eq!(gi.len(), want.len());
        for (g, w) in gi.iter().zip(&want) {
            near(g.x, f(&w["x"]), "x");
            near(g.y, f(&w["y"]), "y");
        }
    }
}

#[test]
fn rect_cross_and_extrude_match() {
    let o = oracle();
    for r in o["rect"].as_array().cloned().unwrap_or_default() {
        let cs = rect_cross(f(&r["w"]), f(&r["d"]), f(&r["r"]));
        near(cs.area(), f(&r["area"]), "rect area");
        assert_eq!(cs.num_vert() as f64, f(&r["nv"]));
        let (lo, hi) = cs.bounds();
        for k in 0..2 {
            near(lo[k], f(&r["b"]["min"][k]), "rect min");
            near(hi[k], f(&r["b"]["max"][k]), "rect max");
        }
    }
    let cs = rect_cross(10.0, 6.0, 1.0);
    for e in o["ext"].as_array().cloned().unwrap_or_default() {
        let t = extrude_tris(&cs, f(&e["z0"]), f(&e["h"]));
        let d = digest(&t);
        assert_eq!(d.0 as f64, f(&e["d"]["tris"]));
        near(d.1, f(&e["d"]["s"]), "ext sum");
        near(d.2, f(&e["d"]["a"]), "ext abs");
    }
}
