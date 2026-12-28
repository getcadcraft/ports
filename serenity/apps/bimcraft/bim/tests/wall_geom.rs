//! walls/shape.js (draw/wall_geom.rs) and quantities/rules.js (draw/qty_rules.rs). Expected values come from the JavaScript (BimCraft
//! 0.17.0), recorded in data/wall_geom_oracle.json by:
//!   node tests/wall_geom_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::m::V2;
use cc_bim::draw::qty_rules::{self as q, QOpening, Rule};
use cc_bim::draw::wall_geom::*;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn v2(v: &J) -> V2 {
    [f(&v[0]), f(&v[1])]
}
fn pts(v: &J) -> Vec<V2> {
    v.as_array().unwrap().iter().map(v2).collect()
}
fn wall(v: &J) -> GWall {
    GWall { a: v2(&v["a"]), b: v2(&v["b"]), t: f(&v["t"]), height: v["height"].as_f64(), bulge: v["bulge"].as_f64().unwrap_or(0.0) }
}
fn line1() -> Vec<[f64; 2]> {
    vec![[0.0, 2400.0], [2000.0, 2400.0], [3000.0, 3200.0], [6000.0, 3200.0]]
}
fn top(k: &str) -> Box<dyn Fn(V2, f64) -> f64> {
    match k {
        "flat" => Box::new(|_, _| 3000.0),
        "slope" => Box::new(|_, s| 2500.0 + 0.1 * s),
        "prof" => Box::new(|_, s| profile_at(Some(&line1()), s).unwrap()),
        "low" => Box::new(|_, _| 5.0),
        "nan" => Box::new(|_, _| f64::NAN),
        "ypos" => Box::new(|p, _| 2600.0 + 0.05 * p[1]),
        o => panic!("{o}"),
    }
}
fn base(k: &str) -> Box<dyn Fn(V2, f64) -> f64> {
    match k {
        "zero" => Box::new(|_, _| 0.0),
        "ramp" => Box::new(|_, s| 0.02 * s),
        "step" => Box::new(|_, s| if s > 2500.0 { 300.0 } else { 0.0 }),
        "neg" => Box::new(|_, _| -200.0),
        o => panic!("{o}"),
    }
}
fn ok_or_threw<T>(r: Result<T, cc_bim::api::JsErr>, f: impl FnOnce(T) -> J) -> J {
    match r {
        Ok(v) => json!({ "ok": f(v) }),
        Err(e) => json!({ "threw": e.0 }),
    }
}
fn opt_line(v: &J) -> Option<Vec<[f64; 2]>> {
    if v.is_null() { None } else { Some(pts(v)) }
}

#[test]
fn shape_settings() {
    let d = load("wall_geom_oracle.json");
    for e in d["parse"].as_array().unwrap() {
        let text = e["json"].as_str().unwrap_or("");
        let s = parse_shape(text);
        let got = json!({
            "profile": s.profile.as_ref().map(|p| json!({ "top": p.top, "bottom": p.bottom })),
            "slant": s.slant, "attachTop": s.attach_top, "attachBase": s.attach_base });
        close(&got, &e["shape"], text);
        assert_eq!(has_shape(&s), e["has"].as_bool().unwrap(), "{text}");
        assert_eq!(format_shape(&s), e["fmt"].as_str().unwrap(), "{text}");
    }
}

#[test]
fn profiles_and_checks() {
    let d = load("wall_geom_oracle.json");
    for e in d["profile"].as_array().unwrap() {
        let l = opt_line(&e["line"]);
        let got = json!({ "ok": profile_at(l.as_deref(), f(&e["s"])) });
        close(&got, &e["out"], &e.to_string());
    }
    for e in d["checks"].as_array().unwrap() {
        let l = opt_line(&e["line"]);
        let over = if e["over"].is_null() { [0.0, 0.0] } else { v2(&e["over"]) };
        let got = ok_or_threw(check_profile(l.as_deref(), f(&e["L"]), over), |_| json!("ok"));
        close(&got, &e["out"], &e.to_string());
    }
    for e in d["inpoly"].as_array().unwrap() {
        assert_eq!(in_poly(v2(&e["p"]), &pts(&e["poly"])), e["out"].as_bool().unwrap());
    }
}

#[test]
fn breaks_and_arc_frames() {
    let d = load("wall_geom_oracle.json");
    for e in d["breaksCases"].as_array().unwrap() {
        let polys: Vec<Vec<V2>> = e["polys"].as_array().unwrap().iter().map(pts).collect();
        let got = json!({ "ok": line_breaks(&wall(&e["wall"]), &polys) });
        close(&got, &e["out"], &e.to_string());
    }
    let mut arcs = 0;
    for e in d["frames"].as_array().unwrap() {
        let fr = arc_frame(&wall(&e["wall"]));
        let got = match fr {
            None => json!({ "ok": null }),
            Some(fr) => {
                arcs += 1;
                let m = |l: &[[f64; 2]], g: &dyn Fn([f64; 2]) -> V2| l.iter().map(|p| g(*p)).collect::<Vec<_>>();
                json!({ "ok": {
                    "C": fr.c, "R": fr.r, "sg": fr.sg, "theta": fr.theta, "L": fr.l,
                    "toL": m(&[[0.0, 0.0], [1500.0, 600.0], [2500.0, -50.0], [5000.0, 0.0], [-300.0, 40.0]], &|p| fr.to_l(p)),
                    "toW": m(&[[0.0, 0.0], [100.0, 50.0], [fr.l / 2.0, -30.0], [fr.l, 30.0]], &|p| fr.to_w(p)),
                    "normal": [fr.normal(0.0), fr.normal(100.0), fr.normal(fr.l)] } })
            }
        };
        close(&got, &e["out"], &e.to_string());
    }
    assert!(arcs >= 4);
}

#[test]
fn shaped_bodies() {
    let d = load("wall_geom_oracle.json");
    let (mut ok, mut threw) = (0, 0);
    for e in d["bodies"].as_array().unwrap() {
        let w = wall(&e["wall"]);
        let (t, b) = (top(e["top"].as_str().unwrap()), base(e["base"].as_str().unwrap()));
        let breaks: Vec<f64> = e["breaks"].as_array().unwrap().iter().map(f).collect();
        let slant: Option<Vec<f64>> = e["slant"].as_array().map(|a| a.iter().map(f).collect());
        let r = shape_body(&w, &pts(&e["outline"]), &*t, &*b, &breaks, slant.as_deref());
        if r.is_ok() {
            ok += 1
        } else {
            threw += 1
        }
        let got = ok_or_threw(
            r,
            |b| json!({ "verts": b.verts, "faces": b.faces, "volume": b.volume, "sideArea": b.side_area, "footArea": b.foot_area, "ring": b.ring }),
        );
        close(&got, &e["out"], &format!("{} {} {}", e["wall"], e["top"], e["base"]));
    }
    assert!(ok > 80 && threw > 20, "{ok} {threw}");
}

#[test]
fn slanted_outlines() {
    let d = load("wall_geom_oracle.json");
    for e in d["cuts"].as_array().unwrap() {
        let w = wall(&e["wall"]);
        let slant: Option<Vec<f64>> = e["slant"].as_array().map(|a| a.iter().map(f).collect());
        let t = e["top"].as_str().map(top);
        let b = e["base"].as_str().map(base);
        let got = cut_outline(
            &w,
            &pts(&e["outline"]),
            slant.as_deref(),
            f(&e["cut"]),
            t.as_deref().map(|g| g as HeightAt<'_>),
            b.as_deref().map(|g| g as HeightAt<'_>),
        );
        close(&json!({ "ok": got }), &e["out"], &e.to_string());
    }
}

fn rule(v: &J) -> Option<Rule> {
    if v.is_null() { None } else { Some(Rule { min_area: v["minArea"].as_f64().unwrap_or(0.0), inclusive: v["inclusive"].as_bool() }) }
}
fn side_json(s: &q::Side) -> J {
    let mut o = json!({ "gross": s.m.gross, "deductions": s.m.deductions, "net": s.m.net });
    if let Some(x) = &s.extra {
        o["junctions"] = json!(x.junctions);
        o["deducted"] = json!(x.deducted);
        o["notDeducted"] = json!(x.not_deducted);
        o["notDeductedArea"] = json!(x.not_deducted_area);
    }
    o
}
fn nums(v: &J) -> Vec<f64> {
    match v {
        J::Array(l) => l.iter().map(f).collect(),
        J::Number(n) => vec![n.as_f64().unwrap()],
        _ => vec![],
    }
}
fn mj(m: &q::Measure) -> J {
    json!({ "ok": { "gross": m.gross, "deductions": m.deductions, "net": m.net } })
}

#[test]
fn quantity_rules() {
    let d = load("wall_geom_oracle.json");
    for e in d["wsides"].as_array().unwrap() {
        let a = &e["args"];
        let ops: Vec<Option<QOpening>> = a["openings"]
            .as_array()
            .map(|l| {
                l.iter()
                    .map(|o| {
                        if o.is_null() {
                            return None;
                        }
                        let id =
                            o.get("id").map(|i| if i.is_string() { format!("s:{}", i.as_str().unwrap()) } else { format!("n:{}", f(i)) });
                        // an `area` that is not a number (the oracle's 'x') counts 0 through num()
                        let area = o.get("area").map(|x| x.as_f64().unwrap_or(0.0));
                        Some(QOpening { id, area, width: o["width"].as_f64().unwrap_or(0.0), height: o["height"].as_f64().unwrap_or(0.0) })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let r = rule(&a["rule"]);
        let s = q::wall_side(
            a["length"].as_f64().unwrap_or(0.0),
            a["height"].as_f64().unwrap_or(0.0),
            a["gross"].as_f64(),
            &ops,
            r.as_ref(),
            a["cut"].as_f64().unwrap_or(0.0),
        );
        close(&json!({ "ok": side_json(&s) }), &e["out"], &a.to_string());
    }
    for e in d["measures"].as_array().unwrap() {
        let m = q::measure(e["g"].as_f64().unwrap_or(f64::NAN), &nums(&e["d"]));
        close(&mj(&m), &e["out"], &e.to_string());
    }
    for e in d["deds"].as_array().unwrap() {
        let a = e["a"].as_f64().unwrap_or(f64::NAN);
        assert_eq!(json!({ "ok": q::deducts(a, rule(&e["r"]).as_ref()) }), e["out"], "{e}");
    }
    for e in d["oas"].as_array().unwrap() {
        let m = q::outline_area(f(&e["outer"]), &nums(&e["holes"]), rule(&e["r"]).as_ref());
        close(&mj(&m), &e["out"], &e.to_string());
    }
    for e in d["ffs"].as_array().unwrap() {
        let l = e["layers"].as_array().unwrap();
        let got: Vec<J> = q::finish_faces(l)
            .iter()
            .map(|x| json!({ "index": x.index, "mat": x.mat, "materialId": x.material_id, "side": x.side }))
            .collect();
        close(&json!({ "ok": got }), &e["out"], &e.to_string());
    }
    for e in d["adds"].as_array().unwrap() {
        let l: Vec<Option<q::Measure>> = e["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                if m.is_null() {
                    None
                } else {
                    Some(q::Measure {
                        gross: m["gross"].as_f64().unwrap_or(f64::NAN),
                        deductions: m["deductions"].as_f64().unwrap_or(f64::NAN),
                        net: m["net"].as_f64().unwrap_or(f64::NAN),
                    })
                }
            })
            .collect();
        close(&mj(&q::add_measures(&l)), &e["out"], &e.to_string());
    }
}
