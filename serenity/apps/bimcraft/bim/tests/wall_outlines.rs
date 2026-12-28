//! The 0.17 wall outlines (draw/wall_outlines.rs, draw/wall_taper.rs): corners, tees, styles, curved and tapered walls, stacks, twins.
//! Expected values come from the JavaScript (BimCraft 0.17.0: model-walls.js, model-arcs.js, wall-taper.js, walls/joinstyle.js,
//! wall-stack.js, walls/joins.js), recorded in data/wall_outlines_oracle.json by:
//!   node tests/wall_outlines_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::wall_outlines as wo;
use cc_bim::draw::wall_taper as tp;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn v2(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn opt_f(v: &J) -> Option<f64> {
    v.as_f64()
}
fn spec(w: &J) -> wo::WallSpec {
    let end = |e: &J| -> Option<wo::EndStyle> {
        if e.is_null() {
            None
        } else {
            Some(wo::EndStyle {
                style: e["style"].as_str().unwrap_or("").to_string(),
                through: e["through"].as_bool().unwrap_or(false),
                other: e["other"].as_str().unwrap_or("").to_string(),
            })
        }
    };
    let off = w.get("off").filter(|o| !o.is_null()).map(|o| wo::Off {
        a: o["a"].as_bool().unwrap_or(false),
        b: o["b"].as_bool().unwrap_or(false),
        step: o["step"].as_f64(),
        st_a: end(&o["st"]["a"]),
        st_b: end(&o["st"]["b"]),
    });
    wo::WallSpec {
        key: w["key"].as_str().unwrap_or("").to_string(),
        a: v2(&w["a"]),
        b: v2(&w["b"]),
        t: f(&w["t"]),
        bulge: w["bulge"].as_f64().unwrap_or(0.0),
        off,
        ts: opt_f(&w["ts"]),
        te: opt_f(&w["te"]),
        fix: w["fix"].as_str().map(str::to_string),
    }
}
fn specs(v: &J) -> Vec<wo::WallSpec> {
    v.as_array().map(|a| a.iter().map(spec).collect()).unwrap_or_default()
}

#[test]
fn outlines() {
    let d = load("wall_outlines_oracle.json");
    let cases = d["cases"].as_array().unwrap();
    assert!(cases.len() > 150);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let styles: Option<wo::Styles> = c["styles"].as_array().map(|a| {
            a.iter()
                .map(|e| {
                    (
                        e[0].as_str().unwrap().to_string(),
                        (e[1]["style"].as_str().unwrap().to_string(), e[1]["through"].as_str().unwrap().to_string()),
                    )
                })
                .collect()
        });
        let out = wo::wall_outlines(&specs(&c["walls"]), f(&c["tol"]), styles.as_ref());
        let got: Vec<J> = out.iter().map(|(k, v)| json!([k, v.as_ref().map(wo::outline_json)])).collect();
        close(&J::Array(got), &c["ok"], name);
    }
}

#[test]
fn enclosing_twins_and_step_groups() {
    let d = load("wall_outlines_oracle.json");
    let cases = d["cases"].as_array().unwrap();
    let by = |name: &str| cases.iter().find(|c| c["name"] == name).unwrap();
    for n in d["nodes"].as_array().unwrap() {
        let walls = specs(&by(n["name"].as_str().unwrap())["walls"]);
        let keep: Vec<J> = wo::enclosing_walls(&walls, 1.0).iter().map(|&i| json!(walls[i].key)).collect();
        close(&J::Array(keep), &n["enclosing"]["ok"], n["name"].as_str().unwrap());
    }
    for t in d["twins"].as_array().unwrap() {
        let walls = specs(&by(t["name"].as_str().unwrap())["walls"]);
        let got: Vec<J> = wo::stack_twins(&walls, 1.0).iter().map(|(k, v)| json!([k, v])).collect();
        close(&J::Array(got), &t["twins"], t["name"].as_str().unwrap());
    }
    for g in d["groups"].as_array().unwrap() {
        let walls = specs(&by(g["name"].as_str().unwrap())["walls"]);
        let got = wo::step_groups(&walls, |x| x.off.as_ref().and_then(|o| o.step));
        let keys = |l: &[wo::WallSpec]| -> Vec<J> { l.iter().map(|x| json!(x.key)).collect() };
        let got = match got {
            None => J::Null,
            Some(gs) => J::Array(gs.iter().map(|(m, a)| json!({ "members": keys(m), "around": keys(a) })).collect()),
        };
        close(&got, &g["groups"], g["name"].as_str().unwrap());
    }
}

fn arc_json(k: Option<wo::ArcK>) -> J {
    match k {
        None => J::Null,
        Some(k) => json!({ "C": k.c, "R": k.r, "theta": k.theta, "sg": k.sg, "a0": k.a0, "len": k.len, "chord": k.chord, "mid": k.mid }),
    }
}
fn xy(p: [f64; 2]) -> J {
    json!([p[0], p[1]])
}

#[test]
fn arcs() {
    let d = load("wall_outlines_oracle.json");
    for (i, e) in d["arcs"].as_array().unwrap().iter().enumerate() {
        let (a, b) = (v2(&e["a"]), v2(&e["b"]));
        let bg = match &e["bulge"] {
            J::String(s) if s == "nan" => f64::NAN,
            J::String(s) => s.parse::<f64>().unwrap_or(f64::NAN),
            J::Null => 0.0,
            x => f(x),
        };
        let bg = if bg.is_nan() { 0.0 } else { bg };
        let g = wo::wall_geom(a, b, bg);
        let s = [0.0, 100.0, 1500.0, 3999.0];
        let params: Vec<J> =
            [[0.0, 0.0], [2000.0, 500.0], [2000.0, -500.0], [100.0, 100.0], [-1000.0, 800.0], [6000.0, 0.0], [2000.0, 2000.0]]
                .iter()
                .map(|p| {
                    let q = g.param(*p);
                    json!({ "s": q.0, "off": q.1 })
                })
                .collect();
        let geom = json!({
            "L": g.l(), "chord": g.chord(), "arc": g.arc().is_some(),
            "at": s.iter().map(|x| json!([xy(g.at(*x, 0.0)), xy(g.at(*x, 100.0)), xy(g.at(*x, -150.0))])).collect::<Vec<_>>(),
            "tan": s.iter().map(|x| xy(g.tan(*x))).collect::<Vec<_>>(),
            "normal": s.iter().map(|x| xy(g.normal(*x))).collect::<Vec<_>>(),
            "param": params,
        });
        let got = json!({
            "a": a, "b": b, "bulge": e["bulge"], "k": arc_json(wo::arc_of(a, b, bg)), "len": wo::arc_length(a, b, bg),
            "chordFor": wo::chord_for(1234.0, bg), "mid": xy(wo::arc_mid(a, b, bg)), "height": wo::arc_height(a, b, bg),
            "fromHeight": wo::bulge_from_height(a, b, 300.0), "pts": wo::arc_points(a, b, bg, wo::ARC_STEP).into_iter().map(xy).collect::<Vec<_>>(),
            "geom": geom,
        });
        close(&got, e, &format!("arcs[{i}]"));
    }
    for e in d["through"].as_array().unwrap() {
        close(&json!(wo::bulge_through(v2(&e["a"]), v2(&e["p"]), v2(&e["b"]))), &e["bulge"], "through");
    }
    for e in d["keypts"].as_array().unwrap() {
        let poly: Vec<[f64; 3]> =
            e["poly"].as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1]), p.get(2).and_then(J::as_f64).unwrap_or(0.0)]).collect();
        let got: Vec<J> = wo::profile_key_points(&poly, e["v4"].as_bool().unwrap()).into_iter().map(xy).collect();
        close(&J::Array(got), &e["out"], "keypts");
    }
    for e in d["flat"].as_array().unwrap() {
        let poly: Vec<[f64; 3]> =
            e["poly"].as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1]), p.get(2).and_then(J::as_f64).unwrap_or(0.0)]).collect();
        let got: Vec<J> = wo::flat_poly(&poly, wo::ARC_STEP).into_iter().map(xy).collect();
        close(&J::Array(got), &e["flat"], "flat");
    }
}

fn row(x: &J) -> tp::TaperRow {
    let num = |v: &J| match v {
        J::Number(n) => n.as_f64(),
        J::Null => None,
        // Number('x') is NaN: not a thickness
        _ => Some(f64::NAN),
    };
    tp::TaperRow {
        a: v2(&x["a"]),
        b: v2(&x["b"]),
        t: f(&x["t"]),
        len: x["len"].as_f64(),
        ts: num(&x["ts"]),
        te: num(&x["te"]),
        fix: x["fix"].as_str().map(str::to_string),
        justification: x["justification"].as_str().map(str::to_string),
        ext_side: x["extSide"].as_str().map(str::to_string),
    }
}
fn taper_json(t: Option<tp::Taper>) -> J {
    t.map_or(J::Null, |t| json!({ "ts": t.ts, "te": t.te, "fix": t.fix }))
}

#[test]
fn frames_and_openings() {
    let d = load("wall_outlines_oracle.json");
    for e in d["frames"].as_array().unwrap() {
        let w = &e["wall"];
        let r = row(w);
        let bg = w["bulge"].as_f64().unwrap_or(0.0);
        let (off, width) = (f(&e["off"]), f(&e["width"]));
        let fr = wo::host_frame(&r, bg, off, width);
        let mx: Vec<f64> = e["M"].as_array().unwrap().iter().map(f).collect();
        let mut m16 = [0.0; 16];
        m16.copy_from_slice(&mx);
        let cut = |proud: f64| {
            wo::opening_cut(r.a, r.b, bg, r.t, off, width, proud).map_or(J::Null, |c| J::Array(c.into_iter().map(xy).collect()))
        };
        let got = json!({
            "wall": w, "off": off, "width": width, "frame": { "x": fr.0, "y": fr.1, "ang": fr.2 },
            "cut": cut(10.0), "cut2": cut(0.0), "back": wo::host_offset(r.a, r.b, bg, &m16, width), "M": e["M"],
        });
        close(&got, e, "frame");
    }
}

#[test]
fn taper_helpers() {
    let d = load("wall_outlines_oracle.json");
    for e in d["taper"].as_array().unwrap() {
        let x = row(&e["x"]);
        let faces = tp::taper_faces(&x).map_or(J::Null, |q| json!({ "yl0": q.yl0, "yl1": q.yl1, "yr0": q.yr0, "yr1": q.yr1 }));
        let at: Vec<J> = [-100.0, 0.0, 1000.0, 2000.0, 4000.0, 9000.0]
            .iter()
            .map(|&s| {
                let (a, b) = (tp::faces_at(&x, s, None), tp::faces_at(&x, s, Some(2500.0)));
                json!([{ "yl": a.0, "yr": a.1 }, tp::thickness_at(&x, s, None), { "yl": b.0, "yr": b.1 }, tp::thickness_at(&x, s, Some(2500.0))])
            })
            .collect();
        let free = tp::free_face_points(&x);
        let na = tp::normal_at_end(&x, true);
        let nb = tp::normal_at_end(&x, false);
        let r = tp::tapered_row(&x, 180.0, 320.0);
        let mut row_json = e["x"].clone();
        if let Some(o) = row_json.as_object_mut() {
            o.insert("a".into(), json!(r.a));
            o.insert("b".into(), json!(r.b));
            o.insert("t".into(), json!(r.t));
            o.insert("ts".into(), json!(r.ts));
            o.insert("te".into(), json!(r.te));
            o.insert("fix".into(), json!(r.fix));
        }
        let got = json!({
            "x": e["x"], "taperOf": taper_json(tp::taper_of(&x)), "faces": faces, "at": at,
            "text": tp::thickness_text(&x, &tp::thickness_fmt), "key": tp::thickness_key(&x), "fixedFace": tp::fixed_face_of(&x),
            "free": { "ok": { "a": free.0, "b": free.1, "fix": free.2 } },
            "normA": { "ok": { "o": na.0, "d": na.1, "fix": na.2 } },
            "normB": { "ok": { "o": nb.0, "d": nb.1, "fix": nb.2 } },
            "thickFor": { "ok": [tp::thickness_for(&x, true, [10.0, 120.0]), tp::thickness_for(&x, false, [3990.0, -80.0])] },
            "row": { "ok": row_json },
        });
        close(&got, e, "taper");
    }
    for e in d["taperLayers"].as_array().unwrap() {
        let ls: Option<Vec<J>> = e["layers"].as_array().cloned();
        let l: &[J] = ls.as_deref().unwrap_or(&[]);
        let ends: Vec<J> = [
            (Some(200.0), Some(300.0)),
            (Some(100.0), Some(100.0)),
            (Some(20.0), Some(300.0)),
            (None, Some(200.0)),
            (Some(0.0), Some(0.0)),
        ]
        .iter()
        .map(|&(a, b)| match tp::layers_at_ends(l, a, b) {
            None => json!({ "ok": null }),
            Some((x, y)) => json!({ "ok": { "a": x, "b": y } }),
        })
        .collect();
        let got = json!({
            "layers": e["layers"], "variable": tp::variable_layer(l), "fixed": { "ok": tp::fixed_layers_thickness(l) },
            "min": tp::min_thickness(ls.as_deref()), "ends": ends,
        });
        close(&got, e, "taperLayers");
    }
    for e in d["clean"].as_array().unwrap() {
        let raw = &e["raw"];
        let num = |k: &str| match raw.get(k) {
            None => tp::RawNum { nullish: true, n: f64::NAN },
            Some(J::Null) => tp::RawNum { nullish: true, n: 0.0 },
            Some(J::Number(n)) => tp::RawNum { nullish: false, n: n.as_f64().unwrap_or(f64::NAN) },
            Some(_) => tp::RawNum { nullish: false, n: f64::NAN },
        };
        let r = if raw.is_object() { Some((num("ts"), num("te"), raw["fix"].as_str())) } else { None };
        let layers: Option<Vec<J>> = e["layers"].as_array().cloned();
        let got = match tp::clean_taper(r, layers.as_deref()) {
            tp::CleanTaper::None => json!({ "ok": null }),
            tp::CleanTaper::Value { ts, te, fix } => json!({ "ok": { "ts": ts, "te": te, "fix": fix } }),
            tp::CleanTaper::Error(k) => json!({ "ok": { "error": k } }),
        };
        close(&got, &e["out"], "clean");
    }
    for e in d["sides"].as_array().unwrap() {
        close(&json!(tp::fixed_side_for(e["just"].as_str(), e["ext"].as_str())), &e["out"], "side");
    }
    for e in d["shifts"].as_array().unwrap() {
        close(&json!(tp::centre_shift(e["f"].as_str().unwrap(), f(&e["a"]), f(&e["b"]))), &e["out"], "shift");
    }
}

#[test]
fn join_styles() {
    let d = load("wall_outlines_oracle.json");
    let cw = |v: &J| wo::CornerWall { p: v2(&v["p"]), d: v2(&v["d"]), h: f(&v["h"]) };
    let cut = |c: &wo::Cut| json!({ "left": c.left.map(xy), "right": c.right.map(xy) });
    let ends = d["ends"].as_array().unwrap();
    assert!(ends.len() > 100);
    for e in ends {
        let (a, b, st) =
            wo::corner_ends(&cw(&e["A"]), &cw(&e["B"]), e["style"].as_str().unwrap(), e["through"].as_str().unwrap_or("a"), 1.0);
        close(&json!({ "a": cut(&a), "b": cut(&b), "style": st }), &e["out"], &format!("{} {}", e["style"], e["through"]));
    }
    for e in d["tokens"].as_array().unwrap() {
        let (style, through) = wo::parse_style_token(e["t"].as_str().unwrap());
        close(&json!({ "style": style, "through": through }), &e["out"], e["t"].as_str().unwrap());
    }
    for e in d["stoks"].as_array().unwrap() {
        let through = e["through"].as_u64().unwrap_or(1) as u8;
        close(&json!(wo::style_token(e["style"].as_str().unwrap(), through)), &e["out"], "token");
    }
    for e in d["nexts"].as_array().unwrap() {
        close(&json!(wo::next_style(e["s"].as_str().unwrap())), &e["out"], "next");
    }
    for e in d["keys"].as_array().unwrap() {
        let k = wo::join_key(e["g1"].as_str().unwrap(), e["p1"].as_str().unwrap(), e["g2"].as_str().unwrap(), e["p2"].as_str().unwrap());
        assert_eq!(J::String(k), e["out"], "{e}");
    }
}
