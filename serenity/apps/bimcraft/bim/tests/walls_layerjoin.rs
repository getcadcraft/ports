//! lib/walls layerjoin.js and lod.js (BimCraft 0.17.0): layer priority, layer bands, the clean-up at wall junctions (L, T and X, with and
//! without outlines and shared faces, hostile shapes) and the LOD tag helpers (draw/walls_layerjoin.rs, walls_lod.rs). Expected values
//! come from the JavaScript, recorded in data/walls_layerjoin_oracle.json by:
//!   node tests/walls_layerjoin_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::m::V2;
use cc_bim::draw::walls_layerjoin::{Band, JWall, Junction, clean_junction, layer_bands, layer_priority};
use cc_bim::draw::walls_lod as lod;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn num(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn v2(v: &J) -> V2 {
    [num(&v[0]), num(&v[1])]
}
fn jn(x: f64) -> J {
    if x.is_finite() { json!(x) } else { J::Null }
}
fn jv(p: V2) -> J {
    json!([jn(p[0]), jn(p[1])])
}
fn poly(p: &[V2]) -> J {
    J::Array(p.iter().map(|q| jv(*q)).collect())
}
fn band_of(b: &J) -> Band {
    Band {
        index: b["index"].as_u64().unwrap_or(0) as usize,
        lo: num(&b["lo"]),
        hi: num(&b["hi"]),
        prio: num(&b["prio"]),
        mat: b["mat"].as_str().unwrap_or("").to_string(),
    }
}
fn wall_of(w: &J) -> Option<JWall> {
    if !w.is_object() {
        return None;
    }
    Some(JWall {
        key: w["key"].as_str().unwrap_or("").to_string(),
        a: v2(&w["a"]),
        b: v2(&w["b"]),
        bands: w["bands"].as_array().map(|a| a.iter().map(band_of).collect()).unwrap_or_default(),
        body: w["body"].as_array().map(|a| a.iter().map(v2).collect()),
        end: w["end"].as_str().and_then(|s| s.chars().next()),
        face: w["face"].as_array().filter(|a| a.len() == 2).map(|a| [v2(&a[0]), v2(&a[1])]),
    })
}
fn junction(j: &Junction) -> J {
    json!({
        "adds": j.adds.iter().map(|a| json!({ "wall": a.wall, "band": a.band, "mat": a.mat, "poly": poly(&a.poly), "into": a.into })).collect::<Vec<_>>(),
        "cuts": j.cuts.iter().map(|c| json!({ "wall": c.wall, "poly": poly(&c.poly) })).collect::<Vec<_>>(),
        "lines": j.lines.iter().map(|l| json!([jv(l[0]), jv(l[1])])).collect::<Vec<_>>(),
    })
}
fn lod_arg(v: &J) -> Option<f64> {
    v.as_f64()
}
fn run(name: &str, a: &[J]) -> J {
    match name {
        "layerPriority" => json!({ "ok": jn(layer_priority(&a[0])) }),
        "layerBands" => {
            let layers: Vec<J> = a[0].as_array().cloned().unwrap_or_default();
            let ext = a[1].as_str().unwrap_or("left");
            json!({ "ok": layer_bands(&layers, ext).iter().map(|b| json!({ "index": b.index, "lo": jn(b.lo), "hi": jn(b.hi), "prio": jn(b.prio), "mat": b.mat })).collect::<Vec<_>>() })
        }
        "cleanJunction" => {
            let arg = &a[0];
            let walls: Option<Vec<JWall>> = arg["walls"].as_array().and_then(|w| w.iter().map(wall_of).collect());
            let j = match walls {
                Some(w) => clean_junction(arg["kind"].as_str().unwrap_or(""), &w, arg["through"].as_str()),
                None => Junction::default(),
            };
            json!({ "ok": junction(&j) })
        }
        "isLod" => json!({ "ok": lod_arg(&a[0]).is_some_and(lod::is_lod) }),
        "lodLabel" => json!({ "ok": lod::lod_label(lod_arg(&a[0])) }),
        "lodBand" => json!({ "ok": lod::lod_band(lod_arg(&a[0])) }),
        "parseLod" => {
            let r = match &a[0] {
                J::Number(n) => n.as_f64().filter(|v| lod::is_lod(*v)),
                J::String(s) => lod::parse_lod(s),
                _ => None,
            };
            json!({ "ok": r })
        }
        "lodOf" => json!({ "ok": lod::lod_of(lod_arg(&a[0]), lod_arg(&a[1])) }),
        "lodChange" => json!({ "ok": lod::lod_change(lod_arg(&a[0]), lod_arg(&a[1])) }),
        other => panic!("unknown {other}"),
    }
}

#[test]
fn layer_junctions_and_lod_agree_with_the_javascript() {
    let d = load("walls_layerjoin_oracle.json");
    let mut n = 0;
    for (i, c) in d.as_array().unwrap().iter().enumerate() {
        let name = c[0].as_str().unwrap();
        let args = c[1].as_array().unwrap();
        let got = run(name, args);
        close(&got, &c[2], &format!("case {i} {name} {}", c[1].to_string().chars().take(160).collect::<String>()));
        n += 1;
    }
    assert!(n > 400, "{n} cases");
}
