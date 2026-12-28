//! textrecover.rs (textrecover.js; CadCraft 0.17.0) against the JavaScript. `tests/data/textrecover_oracle.json` was made by
//! running the reference under node: `node tr_oracle.mjs > cad-geom/tests/data/textrecover_oracle.json` (tr_oracle.mjs imports
//! textrecover.js with its private helpers exported; the file holds the inputs, the expected values come from the JavaScript only).
mod h3common;
use cc_cad_geom::textrecover::*;
use h3common::{fl, same};
use serde_json::{Value, json};
use std::rc::Rc;

fn paths(v: &Value) -> Vec<Path> {
    v.as_array().unwrap().iter().map(|p| p.as_array().unwrap().iter().map(|q| [fl(&q[0]), fl(&q[1])]).collect()).collect()
}
fn bx(v: &Value) -> BBox {
    BBox { x0: fl(&v["x0"]), y0: fl(&v["y0"]), x1: fl(&v["x1"]), y1: fl(&v["y1"]), w: fl(&v["w"]), h: fl(&v["h"]) }
}
fn bx_json(b: &BBox) -> Value {
    json!({"x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1, "w": b.w, "h": b.h})
}
fn nums(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| num(*x)).collect())
}
fn num(x: f64) -> Value {
    if x.is_nan() {
        json!("NaN")
    } else if x == f64::INFINITY {
        json!("Infinity")
    } else if x == f64::NEG_INFINITY {
        json!("-Infinity")
    } else {
        json!(x)
    }
}
fn ref_json(r: &Ref) -> Value {
    let g: f64 = r.g.iter().sum();
    let gs: Vec<f64> = r.g.iter().enumerate().filter(|(i, _)| i % 53 == 0).map(|(_, v)| *v).collect();
    json!({"ch": r.ch, "src": r.src, "rank": r.rank, "x0": r.x0, "x1": r.x1, "y0": r.y0, "y1": r.y1, "w": r.w, "h": r.h, "aspect": r.aspect,
        "adv": r.adv, "plain": r.plain, "q": nums(&r.q), "gsum": g, "gs": nums(&gs)})
}
fn items(v: &Value) -> Vec<Item> {
    v.as_array().unwrap().iter().map(|i| Item { id: i["id"].as_i64().unwrap(), paths: paths(&i["paths"]) }).collect()
}
fn objs_of(its: &[Item]) -> Vec<Rc<Obj>> {
    its.iter()
        .filter_map(|it| {
            let ps: Vec<Path> =
                it.paths.iter().filter(|p| !p.is_empty() && p.iter().all(|q| q[0].is_finite() && q[1].is_finite())).cloned().collect();
            if ps.is_empty() {
                return None;
            }
            Some(Rc::new(Obj { id: it.id, bx: bbox_of(&ps), segs: segs_of(&ps), ink: ink_of(&ps), paths: ps }))
        })
        .collect()
}
fn ids_json(v: &[i64]) -> Value {
    json!(v)
}
fn word_json(w: &Word) -> Value {
    let mut v = json!({"text": w.text, "chars": w.chars.iter().map(|c| json!({"ch": c.ch, "conf": c.conf, "ids": c.ids})).collect::<Vec<_>>(),
        "ids": w.ids, "x": w.x, "y": w.y, "h": w.h, "rot": w.rot, "refWidth": w.ref_width, "width": w.width, "conf": w.conf});
    if w.taught {
        v["taught"] = json!(true); // the JavaScript leaves the key out otherwise
    }
    v
}

#[test]
fn textrecover_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/textrecover_oracle.json")).unwrap();
    let find = |n: &str| cases.iter().find(|c| c["name"] == n).unwrap();
    // reference letters
    let rin = find("refsIn");
    let mut refs: Vec<Ref> = Vec::new();
    for r in rin["refs"].as_array().unwrap() {
        refs.push(make_ref(r["ch"].as_str().unwrap(), &paths(&r["paths"]), "font", r["adv"].as_f64(), 2.0).unwrap());
    }
    let t = &rin["taught"];
    let taught = make_ref("Z", &paths(&t["paths"]), "taught", t["adv"].as_f64(), 0.0).unwrap();

    for c in find("makeRef")["cases"].as_array().unwrap() {
        let got = make_ref(
            c["ch"].as_str().unwrap(),
            &paths(&c["paths"]),
            c["src"].as_str().unwrap(),
            c["adv"].as_f64(),
            c["rank"].as_f64().unwrap(),
        );
        let got = got.map_or(Value::Null, |r| ref_json(&r));
        same(&got, &c["out"], &format!("makeRef {}", c["ch"]));
    }
    for (n, c) in find("shape")["cases"].as_array().unwrap().iter().enumerate() {
        let p = paths(&c["paths"]);
        let b = bbox_of(&p);
        let q = normalize(&resample(&p, 64.0), &b);
        let g: Vec<f64> = distance_grid(&q).into_iter().enumerate().filter(|(i, _)| i % 7 == 0).map(|(_, v)| v).collect();
        let got = json!({"paths": c["paths"], "bbox": bx_json(&b), "ink": ink_of(&p), "resample": resample(&p, 17.0).iter().map(|q| json!([q[0], q[1]])).collect::<Vec<_>>(),
            "q": nums(&q), "grid": nums(&g), "plain": is_plain(&p, &b), "straight": is_straight(&p), "aspect": aspect_of(&b)});
        same(&got, c, &format!("shape {n}"));
    }
    let d = find("difference");
    let shapes: Vec<Vec<Path>> = d["shapes"].as_array().unwrap().iter().map(paths).collect();
    let prep = |p: &[Path], k: f64| {
        let q = normalize(&resample(p, k), &bbox_of(p));
        let g = distance_grid(&q);
        (q, g)
    };
    for c in d["cases"].as_array().unwrap() {
        let (i, j) = (c["i"].as_u64().unwrap() as usize, c["j"].as_u64().unwrap() as usize);
        let (qa, ga) = prep(&shapes[i], 90.0);
        let (qb, gb) = prep(&shapes[j], 110.0);
        let opt = |o: Option<f64>| o.map_or(Value::Null, |x| json!(x));
        let r = reach(&qa, &gb, 0.2);
        let got = json!({"i": i, "j": j, "d": opt(difference(&qa, &ga, &qb, &gb, MAX_DIST)), "d2": opt(difference(&qa, &ga, &qb, &gb, 0.2)),
            "r": r.map_or(Value::Null, |(m, f)| json!({"mean": m, "far": f}))});
        same(&got, c, &format!("difference {i} {j}"));
    }
    for c in find("percentile")["cases"].as_array().unwrap() {
        let v: Vec<f64> = c["v"].as_array().unwrap().iter().map(fl).collect();
        same(&json!(percentile(&v, fl(&c["p"]))), &c["out"], "percentile");
    }
    let tc = find("touches");
    for c in tc["cases"].as_array().unwrap() {
        let seg =
            |v: &Value| -> Vec<[f64; 4]> { v.as_array().unwrap().iter().map(|s| [fl(&s[0]), fl(&s[1]), fl(&s[2]), fl(&s[3])]).collect() };
        assert_eq!(json!(touches(&seg(&c["a"]), &seg(&c["b"]), fl(&c["tol"]))), c["out"], "touches {c}");
    }
    for c in tc["seg"].as_array().unwrap() {
        let s = &c["s"];
        same(&json!(point_seg(fl(&c["x"]), fl(&c["y"]), &[fl(&s[0]), fl(&s[1]), fl(&s[2]), fl(&s[3])])), &c["out"], "pointSeg");
    }
    let nr = find("near");
    let boxes: Vec<BBox> = nr["boxes"].as_array().unwrap().iter().map(bx).collect();
    for (k, g) in nr["gaps"].as_array().unwrap().iter().enumerate() {
        let pairs = near_pairs(&boxes, fl(g));
        let got: Vec<Value> = pairs.iter().map(|(a, b)| json!([a, b])).collect();
        assert_eq!(Value::Array(got), nr["out"][k], "nearPairs {k}");
        assert_eq!(json!(groups_by(boxes.len(), &pairs)), nr["groups"][k], "groupsBy {k}");
    }

    let mut scenes = 0;
    for c in cases.iter().filter(|c| c["name"] == "scene") {
        scenes += 1;
        let name = c["scene"].as_str().unwrap();
        let its = items(&c["items"]);
        let max = c["max"].as_u64().unwrap() as usize;
        let mut rf = refs.clone();
        if c["taught"] == json!(true) {
            rf.push(taught.clone());
        }
        let res = recognize(&its, &rf, max);
        let got = json!({"words": res.words.iter().map(word_json).collect::<Vec<_>>(), "used": ids_json(&res.used), "capped": res.capped, "looked": res.looked});
        same(&got, &c["res"], &format!("{name}: recognize"));

        let objs: Vec<Rc<Obj>> = objs_of(&its);
        let mut capped = objs.clone();
        capped.truncate(max);
        let comps = if objs.is_empty() { Vec::new() } else { components(&objs, 0.5) };
        let got: Vec<Value> =
            comps.iter().map(|k| json!({"ids": k.objs.iter().map(|o| o.id).collect::<Vec<_>>(), "box": bx_json(&k.bx)})).collect();
        same(&Value::Array(got), &c["comps"], &format!("{name}: components"));
        if !objs.is_empty() {
            same(&json!(letter_size(&components(&objs, 1e-9))), &c["h"], &format!("{name}: letterSize"));
            let all = components(&objs, 1e9);
            let got: Vec<Value> = all.iter().map(|k| nums(&angle_candidates(std::slice::from_ref(k)))).collect();
            same(&Value::Array(got), &c["angles"], &format!("{name}: angleCandidates"));
            let near = components(&objs, 0.3);
            same(&nums(&angle_candidates(&near)), &c["anglesAll"], &format!("{name}: angleCandidates all"));
            same(&json!(level_angle(&near)), &c["level"], &format!("{name}: levelAngle"));
            let got: Vec<bool> = components(&objs, 1e-9).iter().map(is_rectangle).collect();
            assert_eq!(json!(got), c["rect"], "{name}: isRectangle");
        }
        let lines = text_lines(&its, max, None);
        let got: Vec<Value> = lines
            .iter()
            .map(|l| {
                json!({"theta": l.theta, "H": l.h, "ids": l.ids, "origin": l.origin,
                "parts": l.parts.iter().map(|p| json!({"ids": p.ids, "box": bx_json(&p.bx), "paths": p.paths})).collect::<Vec<_>>()})
            })
            .collect();
        same(&Value::Array(got), &c["lc"], &format!("{name}: textLines"));
        same(&json!(lettering_count(&its, max)), &c["lettering"], &format!("{name}: letteringCount"));
    }
    assert!(scenes >= 20);
}
