//! tray-mesh.js (0.17.0) against the JS: `node tests/tray_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/tray_mesh_oracle.json`.
//! The trays were built by the JS on the real manifold-3d wasm, fitted to an open box, a box lid, a drawer box, or a rim face of a hollow body: the
//! tray's volume, triangle and vertex counts, bounds and surface area, its sizes, the file mesh's counts and sums, and a refusal by its message key.

mod p1common;

use cc_manifold::Manifold;
use cc_part::drawerbox_mesh::drawer_solid;
use cc_part::hw_lib::Lib;
use cc_part::i18n::F;
use cc_part::jv;
use cc_part::kernel::Ctx;
use cc_part::tray_mesh::tray_tools_with;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};
use std::rc::Rc;

const DATA: &str = include_str!("data/tray_mesh_oracle.json");

fn key_only(k: &str, _: &[(&str, F)]) -> String {
    k.to_string()
}
fn cube(size: [f64; 3], at: [f64; 3]) -> Manifold {
    Manifold::cube(size, false).translate(at)
}
fn v3(x: &Value) -> [f64; 3] {
    let a = jv::arr(Some(x));
    [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0)]
}
fn body_of(b: &Value) -> Option<Manifold> {
    match jv::s(b, "kind") {
        "solid" => Some(cube([jv::n(b, "L"), jv::n(b, "W"), jv::n(b, "H")], [-jv::n(b, "L") / 2.0, -jv::n(b, "W") / 2.0, 0.0])),
        "drawer" => Some(drawer_solid(&b["src"], &Lib::new(24.0)).m),
        "hollow" => {
            let (l, w, h, wall, bottom) = (jv::n(b, "L"), jv::n(b, "W"), jv::n(b, "H"), jv::n(b, "wall"), jv::n(b, "bottom"));
            let mut m = cube([l, w, h], [-l / 2.0, -w / 2.0, 0.0])
                .subtract(&cube([l - 2.0 * wall, w - 2.0 * wall, h], [-l / 2.0 + wall, -w / 2.0 + wall, bottom]));
            for e in jv::arr(b.get("extra")) {
                let c = cube(v3(&e["size"]), v3(&e["at"]));
                m = if jv::truthy(e.get("cut")) { m.subtract(&c) } else { m.add(&c) };
            }
            Some(m)
        }
        _ => None,
    }
}
fn sum(v: &Value) -> f64 {
    jv::arr(Some(v)).iter().map(|x| x.as_f64().unwrap_or(0.0)).sum()
}

#[test]
fn tray_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut built, mut refused) = (0, 0);
    for c in jv::arr(root.get("calls")) {
        let name = jv::s(c, "name").to_string();
        let t = c["t"].clone();
        let mut feats: Vec<Value> = Vec::new();
        if !c["src"].is_null() {
            feats.push(c["src"].clone());
        }
        feats.push(t.clone());
        if name == "later" {
            feats.reverse();
        }
        let part = json!({"resolution": c["res"], "features": feats});
        let mut ctx = Ctx::new(&part);
        ctx.body = body_of(&c["body"]).map(Rc::new);
        if let Some(b) = &ctx.body {
            for id in b.get_mesh().run_original_id {
                ctx.tool_surfs.insert(id.cast_signed(), c["surfs"].clone());
            }
        }
        for g in &feats {
            if jv::s(g, "id") == "b1" {
                ctx.results.set("b1", json!({"status": "ok"}));
            }
        }
        let want = &c["out"];
        let got = tray_tools_with(&t, &mut ctx, &key_only);
        match (want.get("threw"), got) {
            (Some(w), Err(g)) => {
                refused += 1;
                same(w, &json!(g), &format!("{name} refusal"), &mut bad);
            }
            (Some(w), Ok(_)) => bad.push(format!("{name}: JS refused with {w}, Rust built it")),
            (None, Err(g)) => bad.push(format!("{name}: JS built it, Rust refused with {g}")),
            (None, Ok(out)) => {
                built += 1;
                let tools = out.tools.unwrap_or_default();
                let info = out.info.unwrap_or(Value::Null);
                let mut tr = info["tray"].clone();
                let mesh = tr["mesh"].clone();
                tr["mesh"] = json!({"nPos": jv::arr(mesh.get("positions")).len(), "nIdx": jv::arr(mesh.get("indices")).len(),
                    "sumPos": sum(&mesh["positions"]), "sumIdx": sum(&mesh["indices"])});
                let tool = tools.first().map(|k| json!({"op": k.op, "surfs": k.surfs, "s": solid_summary(&k.m)})).unwrap_or(Value::Null);
                let have = json!({"tool": tool, "tray": tr, "cand": ctx.candidates.get(&jv::s(&t, "id").to_string()).is_some()});
                same(want, &have, &name, &mut bad);
            }
        }
    }
    assert!(built >= 30 && refused >= 15, "built {built}, refused {refused}");
    report("tray-mesh", &bad);
}
