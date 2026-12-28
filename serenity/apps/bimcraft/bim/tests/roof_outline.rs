//! roof-outline.js (draw/roof_outline.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/roof_outline_oracle.json by:
//!   node tests/roof_outline_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::m::V2;
use cc_bim::draw::roof::WallSeg;
use cc_bim::draw::roof_outline::*;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn v2(v: &J) -> V2 {
    [f(&v[0]), f(&v[1])]
}
fn pts(v: &J) -> Vec<V2> {
    v.as_array().unwrap().iter().map(v2).collect()
}
fn roof(v: &J) -> RoofIn {
    RoofIn {
        points: v.get("points").map(pts),
        seed: v2(&v["seed"]),
        edges: v["edges"].as_str().unwrap_or("").to_string(),
        gables: v["gables"].as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default(),
        gutters: v.get("gutters").cloned(),
        glazing: v.get("glazing").cloned(),
    }
}
fn loop_of(v: &J) -> LoopOut {
    LoopOut {
        poly: pts(&v["poly"]),
        holes: v["holes"].as_array().map(|h| h.iter().map(pts).collect()).unwrap_or_default(),
        area: f(&v["area"]),
        perimeter: f(&v["perimeter"]),
    }
}
fn walls(d: &J) -> Vec<WallSeg> {
    d["walls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| WallSeg { guid: w["guid"].as_str().unwrap().into(), a: v2(&w["a"]), b: v2(&w["b"]), t: f(&w["t"]) })
        .collect()
}
fn lo_json(l: &Option<LoopOut>) -> J {
    l.as_ref().map_or(J::Null, |l| json!({ "poly": l.poly, "holes": l.holes, "area": l.area, "perimeter": l.perimeter }))
}
fn opt_map(m: &J) -> Vec<Option<usize>> {
    m.as_array().unwrap().iter().map(|x| x.as_f64().map(|n| n as usize)).collect()
}

#[test]
fn outlines_and_maps() {
    let d = load("roof_outline_oracle.json");
    let outs: Vec<LoopOut> = d["outs"].as_array().unwrap().iter().map(loop_of).collect();
    let ws = walls(&d);
    for (i, e) in d["roofOutline"].as_array().unwrap().iter().enumerate() {
        let r = roof(&e["r"]);
        close(&json!({ "ok": lo_json(&roof_outline(&r, &outs)) }), &e["out"], &format!("roofOutline {i}"));
        close(&json!({ "ok": lo_json(&walls_outline(&r, &outs)) }), &d["wallsOutline"][i]["out"], &format!("wallsOutline {i}"));
        let got: Vec<J> = edge_walls_for(&r, &ws).iter().map(|w| json!({ "guid": w.guid, "a": w.a, "b": w.b, "t": w.t })).collect();
        close(&json!({ "ok": got }), &d["edgeWallsFor"][i]["out"], &format!("edgeWallsFor {i}"));
    }
    let o = &d["outlines"];
    for m in d["maps"].as_array().unwrap() {
        let (p, n) = (pts(&o[m["prev"].as_str().unwrap()]), pts(&o[m["next"].as_str().unwrap()]));
        close(&json!({ "ok": corner_map(&p, &n) }), &m["corner"], &m.to_string());
        close(&json!({ "ok": line_map(&p, &n) }), &m["line"], &m.to_string());
    }
}

#[test]
fn reshaping_and_going_back() {
    let d = load("roof_outline_oracle.json");
    let ws = walls(&d);
    let o = &d["outlines"];
    for e in d["reshapes"].as_array().unwrap() {
        let r = roof(&d["roofs"][e["r"].as_u64().unwrap() as usize]);
        let (p, n) = (pts(&o[e["prev"].as_str().unwrap()]), pts(&o[e["next"].as_str().unwrap()]));
        let got = reshape(&r, &ws, &p, &n, &opt_map(&e["map"]));
        let mut out = json!({ "points": got.points, "edges": got.edges });
        if let Some(g) = got.gutters {
            out["gutters"] = g;
        }
        if let Some(g) = got.glazing {
            out["glazing"] = g;
        }
        // an absent gutters / glazing is `null` in the JS result (JSON.stringify keeps null)
        close(&json!({ "ok": out }), &with_nulls(&e["out"]), &format!("reshape {} {} {}", e["r"], e["prev"], e["next"]));
    }
    let (mut ok, mut threw) = (0, 0);
    for e in d["backs"].as_array().unwrap() {
        let r = roof(&d["roofs"][e["r"].as_u64().unwrap() as usize]);
        let got = back_to_walls(&r, &ws, &loop_of(&e["outline"]));
        let got = match got {
            Ok(b) => {
                ok += 1;
                let mut out = json!({ "edges": b.edges, "lost": b.lost });
                if let Some(g) = b.gutters {
                    out["gutters"] = g;
                }
                if let Some(g) = b.glazing {
                    out["glazing"] = g;
                }
                json!({ "ok": out })
            }
            Err(e) => {
                threw += 1;
                json!({ "threw": e.0 })
            }
        };
        close(&got, &with_nulls(&e["out"]), &e.to_string());
    }
    assert!(ok > 50 && threw > 20, "{ok} {threw}");
}

/// the oracle's `gutters: null` / `glazing: null` are keys the Rust leaves out when there are none
fn with_nulls(v: &J) -> J {
    let mut v = v.clone();
    if let Some(o) = v.get_mut("ok").and_then(J::as_object_mut) {
        o.retain(|key, val| !((key == "gutters" || key == "glazing") && val.is_null()));
    }
    v
}
