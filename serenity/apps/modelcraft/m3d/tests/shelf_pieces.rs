//! JS-oracle tests for `cc_m3d::shelf_deck`, `shelf_brick` and `shelf_head` (shapes-shelf-deck.js,
//! shapes-shelf-brick.js, shapes-shelf-head.js at modelcraft-v0.16.0, Node). The sizes are what shapes-shelf.js's
//! `clampSizes` gives for each hostile or ordinary input; long surfaces are compared as counts, coordinate sums, an
//! order-sensitive face hash and the first and last points.
//! Oracle: `node shelf.mjs > data/shelf_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::shelf_brick::*;
use cc_m3d::shelf_deck::*;
use cc_m3d::shelf_head::*;
use m4common::{oracle, same, sizes, surf};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/shelf_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn sum_boxes(b: &[Box6]) -> f64 {
    b.iter().flat_map(|x| x.iter()).sum()
}

#[test]
fn grated_deck() {
    for (n, c) in list(&oracle(ORACLE)["deck"]).iter().enumerate() {
        let p = sizes(&c["p"]);
        let pl = deck_plan(&p);
        same(
            &json!({"bars": pl.bars, "gap": pl.gap, "capped": pl.capped, "frame": pl.frame, "span": pl.span}),
            &c["plan"],
            &format!("plan{n}"),
        );
        let thin: Vec<Value> = deck_thin(&p).iter().map(|(a, b)| json!({"part": a, "size": b})).collect();
        same(&Value::Array(thin), &c["thin"], &format!("thin{n}"));
        let bx = deck_boxes(&p);
        same(&json!([bx.len(), sum_boxes(&bx)]), &json!([c["boxes"], c["boxSum"]]), &format!("boxes{n}"));
        let s = deck_solid(&p);
        same(&surf(&s.pts, &s.faces), &c["solid"], &format!("solid{n}"));
    }
}

#[test]
fn brick_arch() {
    for (n, c) in list(&oracle(ORACLE)["arch"]).iter().enumerate() {
        let p = sizes(&c["p"]);
        let pl = arch_plan(&p);
        let rings: Vec<Value> = pl.rings.iter().map(|r| json!({"bricks": r.bricks, "tFoot": r.t_foot, "tApex": r.t_apex})).collect();
        same(
            &json!({"rings": rings, "radius": pl.radius, "riseLen": pl.rise_len, "total": pl.total, "capped": pl.capped, "uneven": pl.uneven}),
            &c["plan"],
            &format!("plan{n}"),
        );
        let lay: Vec<Value> =
            arch_layout(&p).rings.iter().map(|r| json!([r.a, r.b, r.n, r.joint, r.brick, r.capped, r.edges.len()])).collect();
        same(&Value::Array(lay), &c["layoutRings"], &format!("layout{n}"));
        let s = brick_arch_solid(&p);
        same(&surf(&s.pts, &s.faces), &c["solid"], &format!("solid{n}"));
    }
}

#[test]
fn brick_cap() {
    for (n, c) in list(&oracle(ORACLE)["cap"]).iter().enumerate() {
        let p = sizes(&c["p"]);
        let pl = brick_cap_plan(&p);
        let courses: Vec<Value> = pl.courses.iter().map(|(w, k)| json!({"whole": w, "cut": k})).collect();
        same(
            &json!({"courses": courses, "edge": {"whole": pl.edge.0, "cut": pl.edge.1}, "height": pl.height, "length": pl.length, "limited": pl.limited, "total": pl.total}),
            &c["plan"],
            &format!("plan{n}"),
        );
        let bx = brick_cap_boxes(&p);
        same(&json!([bx.len(), sum_boxes(&bx)]), &json!([c["nbox"], c["boxSum"]]), &format!("boxes{n}"));
        let s = brick_cap_solid(&p);
        same(&surf(&s.pts, &s.faces), &c["solid"], &format!("solid{n}"));
    }
}

#[test]
fn head_form() {
    for (n, c) in list(&oracle(ORACLE)["head"]).iter().enumerate() {
        let p = sizes(&c["p"]);
        let pl = head_plan(&p);
        same(
            &json!({"neck": pl.neck, "flat": pl.flat, "browZ": pl.brow_z, "total": pl.total, "round": pl.round}),
            &c["plan"],
            &format!("plan{n}"),
        );
        let s = head_solid(&p);
        same(&surf(&s.pts, &s.faces), &c["solid"], &format!("solid{n}"));
    }
}
