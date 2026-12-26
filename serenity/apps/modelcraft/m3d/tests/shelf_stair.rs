//! JS-oracle tests for `cc_m3d::shelf_stair` (shapes-shelf.js at modelcraft-v0.16.0, Node): the entry stair (solid
//! and open, with rails, hostile sizes), the trapezohedron, `clampSizes` of the new recipes and the plan functions
//! that read them. Inputs the JS reads as NaN (a string, `NaN`) are absent here (both take the default).
//! Oracle: `node stair.mjs > data/shelf_stair_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::shelf_stair::*;
use m4common::{obj, oracle, same, sizes, surf};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/shelf_stair_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn entry_stair_solids() {
    for (n, c) in list(&oracle(ORACLE)["stair"]).iter().enumerate() {
        let inp = sizes(&c["in"]);
        let p = clamp_new("entryStair", &inp).expect("recipe");
        same(&obj(&p), &c["p"], &format!("clamp{n}"));
        let pl = stair_plan(&p);
        same(
            &json!({"steps": pl.steps, "treads": pl.treads, "rise": pl.rise, "run": pl.run, "length": pl.length}),
            &c["plan"],
            &format!("plan{n}"),
        );
        let s = entry_stair(&p);
        same(&surf(&s.pts, &s.faces), &c["solid"], &format!("solid{n}"));
    }
}

#[test]
fn trapezohedron_dice() {
    for (n, c) in list(&oracle(ORACLE)["trap"]).iter().enumerate() {
        let p = clamp_new("trapezohedron", &sizes(&c["in"])).expect("recipe");
        same(&obj(&p), &c["p"], &format!("clamp{n}"));
        let s = trapezohedron(&p);
        same(&surf(&s.pts, &s.faces), &c["solid"], &format!("solid{n}"));
    }
}

#[test]
fn clamp_of_the_new_recipes() {
    for (n, c) in list(&oracle(ORACLE)["clamp"]).iter().enumerate() {
        let id = c["id"].as_str().unwrap_or("");
        let got = clamp_new(id, &sizes(&c["in"])).expect("recipe");
        same(&obj(&got), &c["out"], &format!("{id}{n}"));
    }
    assert!(clamp_new("box", &Default::default()).is_none());
}

#[test]
fn plans() {
    let o = oracle(ORACLE);
    let ps = list(&o["plans"]);
    let none = Default::default();
    let d = grated_deck_plan(&none).expect("deck");
    same(&json!({"bars": d.bars, "gap": d.gap, "capped": d.capped, "frame": d.frame, "span": d.span}), &ps[0]["plan"], "deck0");
    assert_eq!(grated_deck_thin(&none).map(|v| v.len()), Some(ps[0]["thin"].as_array().map_or(0, |a| a.len())));
    let a = brick_arch_plan(&none).expect("arch");
    same(
        &json!([a.total, a.radius, a.rise_len]),
        &json!([ps[3]["plan"]["total"], ps[3]["plan"]["radius"], ps[3]["plan"]["riseLen"]]),
        "arch",
    );
    let c = brick_cap_plan(&none).expect("cap");
    same(&json!([c.total, c.height, c.length]), &json!([ps[5]["plan"]["total"], ps[5]["plan"]["height"], ps[5]["plan"]["length"]]), "cap");
    let h = head_form_plan(&none).expect("head");
    same(
        &json!([h.neck, h.flat, h.brow_z, h.total, h.round]),
        &json!([ps[7]["plan"]["neck"], ps[7]["plan"]["flat"], ps[7]["plan"]["browZ"], ps[7]["plan"]["total"], ps[7]["plan"]["round"]]),
        "head",
    );
}
