//! Oracle from node with app/mesh/modifiers.js (`decimateTris`) and app/mesh/decimate-guard.js (`conflict`) at
//! modelcraft-0.16.0:  node guard_oracle.mjs > tests/data/decimate_guard_oracle.json  (meshes: grid, flat, sphere, two
//! close plates, two touching spheres, a triangle soup, random shared corners; 126 decimations over lock/manifold/guard
//! and three targets; 400 triangle pairs for `conflict`). Arrays by count, sum, weighted sum, first and last six.
use cc_m3d::decimate_guard::{conflict, decimate_tris_ex};
use cc_m3d::mesh_modifiers::{DecimateOpts, decimate_tris};
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/decimate_guard_oracle.json")).expect("oracle json")
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn near(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * (1.0 + b.abs())
}
fn sum_check(what: &str, a: &[f64], want: &Value) {
    assert_eq!(a.len() as f64, f(&want["n"]), "{what} length");
    let (mut s, mut w) = (0.0, 0.0);
    for (i, x) in a.iter().enumerate() {
        s += x;
        w += x * ((i % 13) + 1) as f64;
    }
    assert!(near(s, f(&want["s"]), 1e-8), "{what} sum {s} vs {}", want["s"]);
    assert!(near(w, f(&want["w"]), 1e-8), "{what} weighted {w} vs {}", want["w"]);
    for (k, x) in want["f"].as_array().unwrap().iter().enumerate() {
        assert!(near(a[k], f(x), 1e-9), "{what} first[{k}]");
    }
    let last = want["l"].as_array().unwrap();
    for (k, x) in last.iter().enumerate() {
        assert!(near(a[a.len() - last.len() + k], f(x), 1e-9), "{what} last[{k}]");
    }
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}

#[test]
fn decimate_with_guard_matches_js() {
    let d = data();
    let mut guarded_fewer = 0;
    for c in d["dec"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let m = &d["meshes"][name];
        let pos = nums(&m["pos"]);
        let tri: Vec<i32> = nums(&m["tri"]).iter().map(|x| *x as i32).collect();
        let nv = pos.len() / 3;
        let lock: Vec<u8> = (0..nv).map(|i| u8::from(i % 7 == 0)).collect();
        let target = f(&c["target"]) as usize;
        let (manifold, guard, locked) = (c["manifold"].as_bool().unwrap(), c["guard"].as_bool().unwrap(), c["locked"].as_bool().unwrap());
        let r = decimate_tris_ex(&pos, &tri, target, locked.then_some(&lock[..]), manifold, guard);
        let what = format!("{name} target {target} manifold {manifold} guard {guard} locked {locked}");
        sum_check(&format!("{what} pos"), &r.pos, &c["pos"]);
        sum_check(&format!("{what} tri"), &r.tri.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(), &c["tri"]);
        sum_check(&format!("{what} keep"), &r.keep.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(), &c["keep"]);
        sum_check(&format!("{what} vsrc"), &r.vsrc.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(), &c["vsrc"]);
        if guard && r.tri.len() / 3 > target {
            guarded_fewer += 1;
        }
        if !guard {
            // without the guard it is the older `decimate_tris`, exactly
            let o = decimate_tris(&pos, &tri, target, &DecimateOpts { lock: locked.then(|| lock.clone()), manifold });
            assert_eq!(o.tri, r.tri, "{what}: same as decimate_tris");
        }
    }
    assert!(guarded_fewer > 0, "the guard must have held some collapse back in these cases");
}

#[test]
fn conflict_matches_js() {
    let d = data();
    let mut yes = 0;
    for c in d["conflict"].as_array().unwrap() {
        let id = |k: &str| {
            let a = nums(&c[k]);
            [a[0] as usize, a[1] as usize, a[2] as usize]
        };
        let (ia, ib) = (id("ia"), id("ib"));
        let flat = nums(&c["flat"]);
        let r = conflict(ia, &flat, ia, ib, &flat, ib, f(&c["eps"]));
        assert_eq!(r, c["r"].as_bool().unwrap(), "conflict {ia:?} {ib:?}");
        yes += usize::from(r);
    }
    assert!(yes > 50 && yes < 350, "a mix of both answers: {yes}");
}
