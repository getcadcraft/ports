//! niche-recess.js (draw/niche_recess.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/niche_recess_oracle.json by:
//!   node tests/niche_recess_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::niche_recess::*;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, read_op};
use serde_json::{Value as J, json};

fn wall(v: &J) -> NicheWall {
    NicheWall {
        t: f(&v["t"]),
        len: f(&v["len"]),
        height: f(&v["height"]),
        base_offset: f(&v["baseOffset"]),
        bulge: f(&v["bulge"]),
        lp: v["lp"].as_f64().unwrap_or(0.0),
    }
}
fn niche_json(n: &Option<NicheBox>) -> J {
    match n {
        None => J::Null,
        Some(n) => json!({ "offset": n.offset, "width": n.width, "height": n.height, "sill": n.sill, "depth": n.depth, "face": n.face }),
    }
}

#[test]
fn recesses_read_from_the_file() {
    let d = load("niche_recess_oracle.json");
    let text = d["text"].as_str().unwrap().to_string();
    let (mut niches, mut locals) = (0, 0);
    for op in d["res"].as_array().unwrap() {
        let id = f(&op["id"]);
        let wl = wall(&op["wall"]);
        read_op(text.clone(), op, |w: &mut W<'_>| {
            let l = w.must(id)?;
            let local = box_corners(w, &l)?;
            let niche = foreign_niche(w, &l, &wl)?;
            niches += usize::from(niche.is_some());
            locals += usize::from(local.is_some());
            Ok(json!({ "recess": is_recess(&l), "local": local, "niche": niche_json(&niche) }))
        });
    }
    assert!(niches >= 20 && locals >= 100, "{niches} {locals}");
}

#[test]
fn boxes_in_the_walls_axes() {
    let d = load("niche_recess_oracle.json");
    let mut some = 0;
    for b in d["boxes"].as_array().unwrap() {
        let corners: Vec<[f64; 3]> = b["corners"].as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1]), f(&p[2])]).collect();
        let got = niche_of_box(&corners, &wall(&b["wall"]), b["tol"].as_f64().unwrap_or(0.5));
        some += usize::from(got.is_some());
        close(&json!({ "ok": niche_json(&got) }), &b["out"], &b.to_string());
    }
    assert!(some > 20);
}
