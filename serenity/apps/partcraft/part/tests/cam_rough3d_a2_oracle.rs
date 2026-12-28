//! The grid machinery of cam-rough3d.js against the JS (`tests/cam_rough3d_a2_oracle.mjs`): `heightMax`, `distance2`,
//! `isoLines2`, `simplify2`, `opened`, `levelsOf`, `RoughGrid`. Numbers at 1e-9.

mod a2_common;
use a2_common::replay;
use cc_part::cam_rough3d as r;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_rough3d_a2_oracle.json");

fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn n(v: &Value, k: &str) -> f64 {
    jv::as_num(v.get(k)).unwrap_or(f64::NAN)
}
fn us(v: &Value, k: &str) -> usize {
    n(v, k) as usize
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn mesh(v: &Value) -> (Vec<f64>, Vec<u32>) {
    (nums(v.get("positions")), nums(v.get("indices")).iter().map(|x| *x as u32).collect())
}
fn p2s(v: Option<&Value>) -> Vec<[f64; 2]> {
    jv::arr(v)
        .iter()
        .map(|p| {
            let a = nums(Some(p));
            [a.first().copied().unwrap_or(f64::NAN), a.get(1).copied().unwrap_or(f64::NAN)]
        })
        .collect()
}
fn pv(a: &[[f64; 2]]) -> Value {
    Value::Array(a.iter().map(|p| json!([nv(p[0]), nv(p[1])])).collect())
}
fn sm(a: &[f64]) -> Value {
    let fin: f64 = a.iter().filter(|v| v.is_finite()).sum();
    jv::obj(vec![
        ("n", nv(a.len() as f64)),
        ("sum", nv(fin)),
        ("ninf", nv(a.iter().filter(|v| **v == f64::NEG_INFINITY).count() as f64)),
        ("big", nv(a.iter().filter(|v| **v >= 1e8).count() as f64)),
        ("sample", Value::Array(a.iter().step_by(13).map(|v| nv(*v)).collect())),
    ])
}
fn fl(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| nv(*x)).collect())
}

fn grid_case(i: &Value) -> Value {
    let st = i.get("stock").cloned().unwrap_or(Value::Null);
    let arr3 = |k: &str| {
        let a = nums(st.get(k));
        [a.first().copied().unwrap_or(0.0), a.get(1).copied().unwrap_or(0.0), a.get(2).copied().unwrap_or(0.0)]
    };
    let c = nums(st.get("c"));
    let stock = r::GridStock {
        kind: jv::s(&st, "kind").to_string(),
        min: arr3("min"),
        max: arr3("max"),
        c: [c.first().copied().unwrap_or(0.0), c.get(1).copied().unwrap_or(0.0)],
        r: n(&st, "r"),
    };
    let (pos, idx) = mesh(i.get("mesh").unwrap_or(&Value::Null));
    let mut o = r::GridOpts::default();
    let ov = i.get("o").cloned().unwrap_or(Value::Null);
    let opt = |k: &str| jv::as_num(ov.get(k));
    if let Some(x) = opt("leave") {
        o.leave = x;
    }
    if let Some(x) = opt("bottom") {
        o.bottom = x;
    }
    if let Some(x) = opt("maxPoints") {
        o.max_points = x;
    }
    if let Some(x) = opt("cell") {
        o.cell = x;
    }
    if let Some(x) = opt("simCell") {
        o.sim_cell = x;
    }
    if let Some(x) = opt("keep") {
        o.keep = x;
    }
    let tool = i.get("tool").cloned().unwrap_or(Value::Null);
    let mut g = r::RoughGrid::new(&stock, &pos, &idx, &tool, &o);
    let off_sum: f64 = g.off.iter().map(|(di, dj, h)| *di as f64 * 3.0 + *dj as f64 * 7.0 + h).sum();
    let mut out = jv::obj(vec![
        ("g", nv(g.g)),
        ("m", nv(g.m)),
        ("R", nv(g.r)),
        ("x0", nv(g.x0)),
        ("y0", nv(g.y0)),
        ("nx", nv(g.nx as f64)),
        ("ny", nv(g.ny as f64)),
        ("keptArea", nv(g.kept_area)),
        ("off", nv(g.off.len() as f64)),
        ("need", nv(g.off_need.len() as f64)),
        ("near", nv(g.off_near.len() as f64)),
        ("touch", nv(g.off_touch.len() as f64)),
        ("offSum", nv(off_sum)),
        ("T0", sm(&g.t)),
        ("S0", sm(&g.s)),
    ]);
    let z0 = stock.max[2] - 1.5;
    let (ix5, iy5) = (g.ix(5.0), g.iy(5.0));
    g.stamp(ix5, iy5, z0);
    g.stamp_line([1.0, 1.0], [9.0, 6.0], z0 - 0.5);
    g.stamp_path([2.2, 3.1], [8.7, 9.3], z0 - 1.0);
    let mut q = Vec::new();
    for j in (0..g.ny).step_by(3) {
        for ii in (0..g.nx).step_by(3) {
            q.push(json!([
                nv(g.touch(ii, j)),
                g.needed(ii, j, z0 - 2.0, 0.2, false),
                g.needed(ii, j, z0 - 3.0, 0.5, true),
                g.allowed(ii, j, z0)
            ]));
        }
    }
    jv::set(&mut out, "q", Value::Array(q));
    jv::set(&mut out, "S1", sm(&g.s));
    let clear: Vec<Value> = [
        ([0.0, 0.0], [10.0, 10.0], 1.0),
        ([3.0, 3.0], [4.0, 3.0], 20.0),
        ([-5.0, -5.0], [30.0, 30.0], 0.0),
        ([5.0, 5.0], [5.0, 5.0], -50.0),
    ]
    .iter()
    .map(|(a, b, z)| Value::Bool(g.clear_line(*a, *b, *z)))
    .collect();
    jv::set(&mut out, "clear", Value::Array(clear));
    let ixv: Vec<Value> = [-100.0, 0.0, 5.5, 1e9].iter().map(|v| json!([g.ix(*v), g.iy(*v), nv(g.x(3)), nv(g.y(4))])).collect();
    jv::set(&mut out, "ix", Value::Array(ixv));
    let ol: Vec<Value> = [z0, -1.0].iter().map(|z| Value::Array(g.outline(*z).iter().map(|l| pv(l)).collect())).collect();
    jv::set(&mut out, "outline", Value::Array(ol));
    out
}

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    let (nx, ny) = (us(i, "nx"), us(i, "ny"));
    Ok(match f {
        "heightMax" => {
            let (p, ix) = mesh(i.get("mesh").unwrap_or(&Value::Null));
            sm(&r::height_max(&p, &ix, n(i, "x0"), n(i, "y0"), n(i, "g"), nx, ny))
        }
        "distance2" => fl(&r::distance2(&nums(i.get("Hm")), nx, ny)),
        "opened" => {
            let m: Vec<u8> = nums(i.get("mask")).iter().map(|x| *x as u8).collect();
            Value::Array(r::opened(&m, nx, ny, n(i, "r")).iter().map(|x| nv(f64::from(*x))).collect())
        }
        "isoLines2" => {
            Value::Array(r::iso_lines2(&nums(i.get("G")), nx, ny, 0.5, -1.0, 2.0, n(i, "level")).iter().map(|l| pv(l)).collect())
        }
        "simplify2" => pv(&r::simplify2(&p2s(i.get("pts")), n(i, "eps"))),
        "levelsOf" => fl(&r::levels_of(n(i, "top"), n(i, "bottom"), n(i, "step"), &nums(i.get("extra")))),
        "RoughGrid" => grid_case(i),
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn rough3d_grid_matches_the_js() {
    let (n, bad) = replay(DATA, &answer);
    assert!(n > 300, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
