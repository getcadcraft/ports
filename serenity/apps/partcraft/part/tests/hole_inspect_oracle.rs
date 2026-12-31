//! hole-inspect.js (0.17.0) against the JS: `node tests/oracle_js/hole_inspect.mjs <partcraft-0.17.0>/app > tests/data/hole_inspect_oracle.json`.
//! The geometry helpers on helical and bored meshes, the hand of a thread, a tapped hole's thread, a body mirror's plane and the CSV text.

mod p1common;

use cc_part::hole_inspect as hi;
use cc_part::jv;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/hole_inspect_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    let a = v.as_array().unwrap();
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}
fn ext(e: hi::Extent) -> Value {
    json!({"lo": jv::num(e.lo), "hi": jv::num(e.hi), "reach": jv::num(e.reach)})
}

#[test]
fn hole_inspect_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad: Vec<String> = Vec::new();
    same(
        &root["kinds"],
        &json!(hi::KINDS.iter().map(|k| (k.0.to_string(), json!(k.1))).collect::<serde_json::Map<String, Value>>()),
        "kinds",
        &mut bad,
    );
    let meshes: std::collections::HashMap<String, (Vec<f64>, Vec<u32>)> = root["meshes"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, m)| (k.clone(), (nums(&m["positions"]), nums(&m["indices"]).into_iter().map(|x| x as u32).collect())))
        .collect();
    for (n, c) in root["runs"].as_array().unwrap().iter().enumerate() {
        let (pos, idx) = &meshes[c["mesh"].as_str().unwrap()];
        let mesh = hi::TriMesh { positions: pos, indices: idx };
        let (o, d) = (v3(&c["o"]), v3(&c["d"]));
        let all: Vec<usize> = (0..mesh.tri_count()).collect();
        let id = format!("run[{n}] {}", c["mesh"]);
        same(&c["polar"], &json!(hi::polar([1.0, 2.0, 3.0], o, d)), &format!("{id} polar"), &mut bad);
        let cn = hi::canonical(o, d);
        same(&c["canon"], &json!({"o": cn.o, "d": cn.d, "shift": cn.shift, "flip": cn.flip}), &format!("{id} canon"), &mut bad);
        same(&c["extent"], &ext(hi::extent(&mesh, &all, o, d)), &format!("{id} extent"), &mut bad);
        let some: Vec<usize> = all.iter().copied().filter(|t| t % 3 == 0).collect();
        same(&c["extentSome"], &ext(hi::extent(&mesh, &some, o, d)), &format!("{id} extentSome"), &mut bad);
        same(&c["extentNone"], &ext(hi::extent(&mesh, &[], o, d)), &format!("{id} extentNone"), &mut bad);
        for (i, a) in
            [[3.2, 0.0, 10.0, 1e-5], [3.7, -1.0, 11.0, 1e-3], [0.5, 0.0, 5.0, 1e-5], [100.0, -50.0, 50.0, 1e-2]].iter().enumerate()
        {
            same(&c["near"][i], &json!(hi::tris_near(&mesh, o, d, a[0], a[1], a[2], a[3])), &format!("{id} near[{i}]"), &mut bad);
        }
        for (i, a) in [
            [3.0, 3.0, 0.0, 10.0, 1e-4],
            [3.0, 3.6, -1.0, 12.0, 1e-4],
            [2.9, 2.9, 0.0, 10.0, 0.5],
            [3.0, 3.0, 100.0, 200.0, 1e-4],
            [1.0, 3.6, 0.0, 10.0, 1e-3],
        ]
        .iter()
        .enumerate()
        {
            same(&c["wall"][i], &json!(hi::has_wall(&mesh, o, d, a[0], a[1], a[2], a[3], a[4])), &format!("{id} wall[{i}]"), &mut bad);
        }
        for (i, a) in [[0.0, 3.1, 1e-4], [5.0, 3.1, 1e-4], [0.0, 1.0, 1e-4], [0.00001, 3.0, 1e-4]].iter().enumerate() {
            same(&c["floor"][i], &json!(hi::floor_at(&mesh, &all, o, d, a[0], a[1], a[2])), &format!("{id} floor[{i}]"), &mut bad);
        }
        for (i, a) in [[0.0, 1e-5], [5.0, 1e-3], [9.9, 1e-2]].iter().enumerate() {
            same(&c["extentAt"][i], &jv::num(hi::extent_at(&mesh, &all, o, d, a[0], a[1])), &format!("{id} extentAt[{i}]"), &mut bad);
        }
        for (i, a) in
            [[1.5, 1.0, 3.7], [1.5, 1.0, 3.3], [3.0, 2.0, 3.7], [1.5, 1.0, 100.0], [2.0, 1.0, 3.7], [1.5, 2.0, 3.7], [0.75, 1.0, 3.7]]
                .iter()
                .enumerate()
        {
            same(&c["hand"][i], &json!(hi::measure_hand(&mesh, &all, o, d, a[0], a[1], a[2])), &format!("{id} hand[{i}]"), &mut bad);
        }
        same(&c["handDefault"], &json!(hi::measure_hand(&mesh, &all, o, d, 1.5, 1.0, 3.7)), &format!("{id} handDefault"), &mut bad);
        let even: Vec<usize> = all.iter().copied().filter(|t| t % 2 == 0).collect();
        same(&c["handSome"], &json!(hi::measure_hand(&mesh, &even, o, d, 1.5, 1.0, 3.7)), &format!("{id} handSome"), &mut bad);
    }
    for (i, c) in root["lines"].as_array().unwrap().iter().enumerate() {
        let (ao, ad, bo, bd) = (v3(&c["ao"]), v3(&c["ad"]), v3(&c["bo"]), v3(&c["bd"]));
        let un = |d: [f64; 3]| {
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            [d[0] / l, d[1] / l, d[2] / l]
        };
        same(&c["r"], &json!(hi::same_line(ao, un(ad), bo, un(bd))), &format!("line[{i}] same"), &mut bad);
        same(&c["on"], &json!(hi::on_line(ao, un(ad), bo, bd)), &format!("line[{i}] on"), &mut bad);
        same(&c["onFar"], &json!(hi::on_line(ao, un(ad), [bo[0] + 0.02, bo[1], bo[2]], bd)), &format!("line[{i}] onFar"), &mut bad);
    }
    for (i, c) in root["touch"].as_array().unwrap().iter().enumerate() {
        let (a, b) = (nums(&c["a"]), nums(&c["b"]));
        same(&c["r"], &json!(hi::touch([a[0], a[1]], [b[0], b[1]], c["tol"].as_f64().unwrap())), &format!("touch[{i}]"), &mut bad);
    }
    for (i, c) in root["tapped"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &hi::tapped_thread(&c["f"]).unwrap_or(Value::Null), &format!("tapped[{i}] {}", c["f"]), &mut bad);
    }
    for (i, c) in root["mirror"].as_array().unwrap().iter().enumerate() {
        let got = match hi::mirror_plane_of(&c["part"], &c["f"], Some(&c["res"]).filter(|r| !r.is_null())) {
            Some((o, n)) => json!({"o": o, "n": n}),
            None => Value::Null,
        };
        same(&c["r"], &got, &format!("mirror[{i}]"), &mut bad);
    }
    for (i, c) in root["csv"].as_array().unwrap().iter().enumerate() {
        let header = c["header"].as_array().unwrap().clone();
        let rows: Vec<Vec<Value>> = c["rows"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().clone()).collect();
        assert_eq!(c["r"].as_str().unwrap(), hi::hole_csv(&header, &rows), "csv[{i}]");
    }
    report("hole_inspect", &bad);
}
