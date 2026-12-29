//! site3d-rail.js (0.17.0) `railInput`, `railMesh`, `ballastMesh`, `sleeperInstances`, `boxProto`, `rotateQ` against the module run under
//! Node (tests/oracle_js_w4_v3/rl_oracle.mjs): two canted tracks on a curve, a spur in feet, a rail and a sleeper material the JS does not know.
mod oracle_mesh;
mod oracle_util;
use cc_civil::site3d_landscape::{Builder, Palette, PlantSet};
use cc_civil::site3d_rail::{ballast_mesh, box_proto, rail_input, rail_mesh, rotate_q, sleeper_instances};
use oracle_mesh::{mesh_summary, owner_json, sum_of};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn inst(s: &Option<PlantSet>) -> Value {
    let Some(s) = s else { return Value::Null };
    let f = |v: &[f32]| -> Vec<f64> { v.iter().map(|x| f64::from(*x)).collect() };
    json!({
        "key": s.key, "shape": s.shape, "name": s.name, "count": s.count, "at": sum_of(&f(&s.at)), "size": sum_of(&f(&s.size)),
        "rot": sum_of(&f(s.rot.as_deref().unwrap_or(&[]))), "colors": sum_of(&f(&s.colors)), "owners": s.owners.iter().map(owner_json).collect::<Vec<_>>(),
        "instOwner": sum_of(&s.inst_owner.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()),
    })
}

#[test]
fn rail_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_rail_oracle.json")).expect("oracle json");
    let org =
        [o["origin"]["x"].as_f64().unwrap_or(0.0), o["origin"]["y"].as_f64().unwrap_or(0.0), o["origin"]["z"].as_f64().unwrap_or(0.0)];
    let exag = o["exag"].as_f64().unwrap_or(1.0);
    let l = move |x: f64, y: f64, z: f64| [x - org[0], y - org[1], (z - org[2]) * exag];
    let items = o["items"].as_array().expect("items");
    let tracks = rail_input(items);
    let got: Vec<Value> = tracks.iter().map(|t| json!({ "id": t.id, "n": t.sections.len(), "units": t.units })).collect();
    assert_same(&o["tracks"], &Value::Array(got), "railInput");
    for (n, c) in o["cases"].as_array().expect("cases").iter().enumerate() {
        let mut pal = Palette::new();
        for (k, v) in c["C"].as_object().expect("C") {
            pal = pal.with(k, v.as_str().unwrap_or(""));
        }
        let (mut rb, mut bb) = (Builder::new(), Builder::new());
        assert_eq!(rail_mesh(&mut rb, &tracks, &l, &pal) as f64, c["nr"].as_f64().unwrap_or(-1.0));
        assert_eq!(ballast_mesh(&mut bb, &tracks, &l, &pal) as f64, c["nb"].as_f64().unwrap_or(-1.0));
        assert_same(&c["rails"], &mesh_summary(&rb.done("k", "n")), &format!("rails {n}"));
        assert_same(&c["ballast"], &mesh_summary(&bb.done("k", "n")), &format!("ballast {n}"));
        assert_same(&c["sleepers"], &inst(&sleeper_instances(&tracks, &l, &pal, "Sleepers", 200_000)), &format!("sleepers {n}"));
        assert_same(&c["few"], &inst(&sleeper_instances(&tracks, &l, &pal, "Few", 25)), &format!("few {n}"));
    }
}

#[test]
fn box_proto_and_rotate_q_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_rail_oracle.json")).expect("oracle json");
    let p = box_proto();
    let f = |v: &[f32]| -> Value { json!(v.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()) };
    assert_same(&o["boxProto"], &json!({ "positions": f(&p.positions), "normals": f(&p.normals), "indices": p.indices }), "boxProto");
    for q in o["rotateQ"].as_array().expect("rotateQ") {
        let a = |v: &Value| -> Vec<f64> { v.as_array().expect("array").iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect() };
        let (qq, vv) = (a(&q[0]), a(&q[1]));
        let r = rotate_q([qq[0], qq[1], qq[2], qq[3]], [vv[0], vv[1], vv[2]]);
        assert_same(&q[2], &json!(r), "rotateQ");
    }
}
