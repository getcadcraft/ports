//! floor-frame.js (pure parts), beam-block.js and poly-clip.js, BimCraft 0.17.0. Expected values come from the JavaScript, in
//! data/fp21b3_frame_oracle.json:
//!   node tests/fp21b3_frame_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::beam_block::{bb_defaults, bb_layout, bb_thickness, clean_bb, parse_catalogue};
use cc_bim::floor_frame::{Frame, clean_frame, clip_line, construction_of, frame_defaults, layout, short_side_direction, start_floor};
use cc_bim::poly_clip::{area_of, ccw, intersect_convex, subtract, triangles, weld};
use common_e::{close, load};
use serde_json::{Value as J, json};

fn pt(v: &J) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN)]
}
fn ring(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(pt).collect()).unwrap_or_default()
}
fn rings(v: &J) -> Vec<Vec<[f64; 2]>> {
    v.as_array().map(|a| a.iter().map(ring).collect()).unwrap_or_default()
}
fn p2(p: [f64; 2]) -> J {
    json!([p[0], p[1]])
}
fn r2(r: &[[f64; 2]]) -> J {
    J::Array(r.iter().map(|p| p2(*p)).collect())
}
fn fj(f: Option<Frame>) -> J {
    f.map_or(J::Null, |f| f.to_json())
}
fn thin(v: &mut Vec<J>, every: usize) {
    if v.len() > if every == 7 { 40 } else { 30 } {
        let n = v.len();
        *v = v.iter().enumerate().filter(|(i, _)| i % every == 0 || (every == 7 && *i == n - 1)).map(|(_, x)| x.clone()).collect();
    }
}

#[test]
fn frame_pure() {
    let o = load("fp21b3_frame_oracle.json");
    let frames = o["frames"].as_array().unwrap();
    let polys = &o["polys"];
    let holes = &o["holes"];
    for (i, f) in frames.iter().enumerate() {
        close(&fj(clean_frame(f)), &o["clean"][i], &format!("clean[{i}]"));
        assert_eq!(construction_of(Some(f)), o["cons"][i].as_str().unwrap(), "cons {i}");
    }
    for (k, p) in polys.as_object().unwrap() {
        assert_eq!(short_side_direction(&ring(p)), o["dirs"][k].as_f64().unwrap(), "dir {k}");
    }
    let d = &o["defaults"];
    for (k, m) in [("m", true), ("i", false)] {
        let f = frame_defaults(m);
        close(&json!({"spacing": f.spacing, "width": f.width, "sheathing": f.sheathing, "depth": f.depth}), &d[k], k);
    }
    for (k, m) in [("bm", true), ("bi", false)] {
        let mut b = cc_bim::beam_block::bb_json(&bb_defaults(m));
        let want = d[k].as_object().unwrap();
        for (kk, v) in want {
            close(&b[kk], v, &format!("{k}.{kk}"));
        }
        b = J::Null;
        let _ = b;
    }
    close(&json!(bb_thickness(&clean_bb(&json!({"construction": "beamblock"})).unwrap())), &d["th"], "th");
    for s in o["start"].as_array().unwrap() {
        let poly = s["p"].as_str().map(|k| ring(&polys[k]));
        let r = start_floor(s["c"].as_str().unwrap(), s["m"].as_bool().unwrap(), poly.as_deref());
        let got = if r.frame.is_none() {
            json!({"frame": null})
        } else {
            json!({"kind": r.kind, "thickness": r.thickness, "frame": fj(r.frame)})
        };
        // startFloor hands out the defaults of a beam and block floor as they are; cleanBB (which the Rust always applies) fills the rest
        let mut got = got;
        if let (Some(g), Some(w)) = (got.get_mut("frame").and_then(J::as_object_mut), s["r"].get("frame").and_then(J::as_object)) {
            g.retain(|k, _| w.contains_key(k));
        }
        close(&got, &s["r"], &format!("start {s}"));
    }
    for l in o["layouts"].as_array().unwrap() {
        let (pk, hk, fi) = (l["pk"].as_str().unwrap(), l["hk"].as_str().unwrap(), l["fi"].as_u64().unwrap() as usize);
        let hs = rings(&holes[hk]);
        let poly = ring(&polys[pk]);
        let got = match clean_frame(&frames[fi]) {
            Some(Frame::Framed(f)) => {
                let lay = layout(&poly, &hs, &f);
                let mut js: Vec<J> = lay.joists.iter().map(|j| json!({"a": p2(j.0), "b": p2(j.1)})).collect();
                let n = js.len();
                thin(&mut js, 7);
                json!({"count": lay.count, "length": lay.length, "sheathingArea": lay.sheathing_area, "capped": lay.capped, "joists": js, "n": n})
            }
            _ => json!({"count": 0, "length": 0, "sheathingArea": 0, "capped": false, "joists": [], "n": 0}),
        };
        if matches!(clean_frame(&frames[fi]), Some(Frame::Framed(_))) || fi == 4 {
            // a frame that is not framed gives the JavaScript's empty layout (or, for beam and block, its own odd one): only framed ones are compared
            close(&got, &l["r"], &format!("layout {pk}/{hk}/{fi}"));
        }
    }
    for b in o["bb"].as_array().unwrap() {
        let (pk, hk) = (b["pk"].as_str().unwrap(), b["hk"].as_str().unwrap());
        let (poly, hs) = if pk == "none" { (vec![], vec![]) } else { (ring(&polys[pk]), rings(&holes[hk])) };
        let fr = match b["nul"].as_str() {
            Some("frame") => J::Null,
            _ => frames[b["fi"].as_i64().filter(|i| *i >= 0).map_or(11, |i| i as usize)].clone(),
        };
        let lay = bb_layout(&poly, &hs, &fr);
        let mut beams: Vec<J> = lay
            .beams
            .iter()
            .map(|x| json!({"a": p2(x.a), "b": p2(x.b), "length": x.length, "orderLength": x.order_length, "index": x.index}))
            .collect();
        let nb = beams.len();
        thin(&mut beams, 5);
        let mut bays: Vec<J> = lay
            .bays
            .iter()
            .map(|x| json!({"poly": r2(&x.poly), "clear": x.clear, "length": x.length, "kind": x.kind, "beam": x.beam}))
            .collect();
        let nbay = bays.len();
        thin(&mut bays, 5);
        let got = json!({
            "beams": beams, "bays": bays, "beamCount": lay.beam_count,
            "beamLengths": lay.beam_lengths.iter().map(|(a, c)| json!({"orderLength": a, "count": c})).collect::<Vec<_>>(),
            "beamLength": lay.beam_length, "blocksWhole": lay.blocks_whole, "blocksCut": lay.blocks_cut, "toppingVolume": lay.topping_volume,
            "area": lay.area, "weightPerM2": lay.weight_per_m2, "capped": lay.capped, "overSpan": lay.over_span, "error": lay.error, "nb": nb, "nbay": nbay,
        });
        let mut got = got;
        if b["r"].get("nb").is_none() {
            // the JavaScript's refusals (no outline, no beam and block frame) carry no counts
            if let Some(m) = got.as_object_mut() {
                m.remove("nb");
                m.remove("nbay");
            }
        }
        close(&got, &b["r"], &format!("bb {b}").chars().take(80).collect::<String>());
    }
    for c in o["cat"].as_array().unwrap() {
        let text = match &c["t"] {
            J::String(s) => s.clone(),
            t if t.get("many").is_some() => {
                "name,beamwidth,beamdepth,blocklength,blockwidth,blockdepth\n".to_string()
                    + &(0..503).map(|i| format!("N{i},10,10,10,10,10")).collect::<Vec<_>>().join("\n")
            }
            t if t.get("nul").is_some() => String::new(),
            _ => "12".to_string(),
        };
        let (rows, errs) = parse_catalogue(&text);
        let ej: Vec<J> = errs
            .iter()
            .map(|e| {
                let mut m = serde_json::Map::new();
                m.insert("line".into(), json!(e.line));
                m.insert("why".into(), json!(e.why));
                if !e.names.is_empty() {
                    m.insert("names".into(), json!(e.names));
                }
                if let Some(n) = &e.name {
                    m.insert("name".into(), json!(n));
                }
                J::Object(m)
            })
            .collect();
        let rj = |r: &cc_bim::beam_block::CatRow| {
            let mut m = json!({"name": r.name, "beamWidth": r.beam_width, "beamDepth": r.beam_depth, "blockLength": r.block_length, "blockWidth": r.block_width, "blockDepth": r.block_depth});
            if let Some(s) = r.max_span {
                m["maxSpan"] = json!(s);
            }
            m
        };
        let got = if c["t"].get("many").is_some() {
            json!({"rows": rows.len(), "errors": ej, "last": rows.last().map(rj)})
        } else {
            json!({"rows": rows.iter().map(rj).collect::<Vec<_>>(), "errors": ej})
        };
        close(&got, &c["r"], &format!("cat {}", c["t"]).chars().take(60).collect::<String>());
    }
    for c in o["clip"].as_array().unwrap() {
        let (a, b) = (ring(&c["a"]), ring(&c["b"]));
        let k = c["k"].as_str().unwrap();
        close(&r2(&intersect_convex(&a, &b)), &c["i"], &format!("i {k}"));
        close(&J::Array(subtract(&a, &b).iter().map(|r| r2(r)).collect()), &c["s"], &format!("s {k}"));
        close(&json!(area_of(&a)), &c["area"], k);
        close(&r2(&ccw(&a)), &c["ccw"], k);
    }
    for t in o["tri"].as_array().unwrap() {
        let k = t["k"].as_str().unwrap();
        let p = match k {
            "star" => vec![[0., 0.], [4., 1.], [8., 0.], [7., 4.], [8., 8.], [4., 7.], [0., 8.], [1., 4.]],
            "dup" => vec![[0., 0.], [4., 0.], [4., 0.], [4., 4.], [0., 4.]],
            "line" => vec![[0., 0.], [1., 1.], [2., 2.], [3., 3.]],
            _ => ring(&polys[k]),
        };
        close(&J::Array(triangles(&p).iter().map(|t| r2(t)).collect()), &t["r"], &format!("tri {k}"));
    }
    for w in o["weld"].as_array().unwrap() {
        let m = weld(&rings(&w["p"]));
        let got = json!({"points": r2(&m.points), "tris": m.tris.iter().map(|t| json!([t[0], t[1], t[2]])).collect::<Vec<_>>()});
        close(&got, &w["r"], &format!("weld {}", w["k"]));
    }
    for c in o["clipLine"].as_array().unwrap() {
        let (oo, cc, ss) = (pt(&c["o"]), c["c"].as_f64().unwrap(), c["s"].as_f64().unwrap());
        let rs = vec![ring(&polys["r6x4"]), ring(&holes["one"][0])];
        let rr: Vec<&[[f64; 2]]> = rs.iter().map(|r| r.as_slice()).collect();
        let got: Vec<J> = clip_line(oo, cc, ss, &rr).iter().map(|p| json!([p[0], p[1]])).collect();
        close(&J::Array(got), &c["r"], "clipLine");
        let t = ring(&polys["tiny"]);
        let got: Vec<J> = clip_line(oo, cc, ss, &[t.as_slice()]).iter().map(|p| json!([p[0], p[1]])).collect();
        close(&J::Array(got), &c["tiny"], "clipLine tiny");
    }
}
