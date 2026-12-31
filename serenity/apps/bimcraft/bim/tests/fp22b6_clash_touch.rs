//! clash.js `clashes(skip, touch)`, `triTouch`, `touching`, `nearness` (clash_touch.rs) against the JavaScript's own run
//! (BimCraft 0.17.0), recorded in data/clash_touch_oracle.json by:
//!   node tests/oracle_js/clash_touch.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use std::cell::Cell;

use cc_bim::clash::Element;
use cc_bim::clash_touch::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
/// The cube sets the oracle was run on, rebuilt (the oracle file keeps results only).
fn cube(key: f64, x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Element {
    let p = |x: f64, y: f64, z: f64| [x, y, z];
    let q = |a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]| [a, b, c, a, c, d].concat();
    let t: Vec<f64> = [
        q(p(x0, y0, z0), p(x0, y1, z0), p(x1, y1, z0), p(x1, y0, z0)),
        q(p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)),
        q(p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1)),
        q(p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1)),
        q(p(x1, y1, z0), p(x0, y1, z0), p(x0, y1, z1), p(x1, y1, z1)),
        q(p(x0, y1, z0), p(x0, y0, z0), p(x0, y0, z1), p(x0, y1, z1)),
    ]
    .concat();
    Element { key, bx: [x0, y0, z0, x1, y1, z1], tris: t.iter().map(|x| *x as f32).collect() }
}
fn set_a() -> Vec<Element> {
    vec![
        cube(1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0),
        cube(2.0, 5.0, 0.0, 0.0, 6.0, 1.0, 1.0),
        cube(3.0, 0.0, 5.0, 0.0, 1.0, 6.0, 1.0),
        cube(4.0, 10.0, 10.0, 0.0, 11.0, 11.0, 1.0),
        cube(5.0, 20.0, 0.0, 0.0, 22.0, 2.0, 2.0),
        cube(6.0, 30.0, 0.0, 0.0, 31.0, 1.0, 1.0),
    ]
}
fn set_b() -> Vec<Element> {
    vec![
        cube(11.0, 1.0, 0.0, 0.0, 2.0, 1.0, 1.0),
        cube(12.0, 6.0004, 0.0, 0.0, 7.0, 1.0, 1.0),
        cube(13.0, 0.5, 0.5, 0.5, 1.5, 1.5, 1.5),
        cube(14.0, 1.0, 5.0, 0.0, 2.0, 6.0, 1.0),
        cube(15.0, 3.0, 3.0, 0.0, 4.0, 4.0, 1.0),
        cube(16.0, 0.0, 6.4, 0.3, 1.0, 7.0, 1.3),
        cube(17.0, 11.5, 10.2, 0.4, 12.5, 11.2, 1.4),
        cube(1.0, 20.0, 20.0, 20.0, 21.0, 21.0, 21.0),
        cube(18.0, 22.0, 0.5, 0.5, 23.0, 1.5, 1.5),
        cube(19.0, 21.0, 0.0, 0.0, 22.5, 2.0, 2.0),
        cube(20.0, 31.0, 0.5, 0.0, 32.0, 1.5, 1.0),
        cube(21.0, 31.0005, 0.0, 0.0, 32.0, 1.0, 1.0),
        cube(22.0, 31.1, 0.0, 0.0, 32.0, 1.0, 1.0),
    ]
}

fn t(v: [f32; 9]) -> Vec<f32> {
    v.to_vec()
}
fn tri_set() -> Vec<Vec<f32>> {
    vec![
        t([0., 0., 0., 2., 0., 0., 0., 2., 0.]),
        t([0., 0., 0., 0., 2., 0., 2., 0., 0.]),
        t([0.2, 0.2, 0., 1., 0.2, 0., 0.2, 1., 0.]),
        t([0.2, 0.2, 0.0005, 1., 0.2, 0.0005, 0.2, 1., 0.0005]),
        t([0.2, 0.2, 0.01, 1., 0.2, 0.01, 0.2, 1., 0.01]),
        t([2., 0., 0., 4., 0., 0., 2., 2., 0.]),
        t([2., 0., 0., 0., 2., 0., 2., 2., 0.]),
        t([1., 1., 0., 3., 1., 0., 1., 3., 0.]),
        t([0., 0., 0., 0., 0., 0., 1., 1., 0.]),
        t([0.5, 0.5, 0., 1.5, 0.5, 0., 0.5, 1.5, 0.]),
        t([0., 0., 0., 1., 0., 0., 0., 1., 1.]),
        t([-1., -1., 0., 3., -1., 0., -1., 3., 0.]),
        t([0.1, 0.1, 0., 0.1, 1.1, 0., 1.1, 0.1, 0.]),
    ]
}

fn row(c: &ClashT) -> J {
    let mut m = json!({"a": c.a, "b": c.b, "point": c.point, "depth": c.depth});
    if c.touch {
        m["touch"] = json!(true);
    }
    m
}

#[test]
fn clashes_with_skip_and_touch_match() {
    let d = load("clash_touch_oracle.json");
    assert_eq!(f(&d["touch"]), TOUCH);
    let (a, b) = (set_a(), set_b());
    let mut touches = 0;
    for c in d["clashes"].as_array().unwrap() {
        let tolerance = f(&c["tolerance"]);
        let touch = c["touch"].as_bool().unwrap();
        let skip_kind = c["skip"].as_str().unwrap_or("none");
        let stop_at = c["stopAt"].as_u64().unwrap_or(0);
        let n = Cell::new(0u64);
        let stop = || {
            n.set(n.get() + 1);
            n.get() > stop_at
        };
        let list = [[1.0, 11.0], [20.0, 6.0]];
        let fnskip = |x: f64, y: f64| (x + y) % 7.0 == 0.0;
        let mut prog: Vec<J> = Vec::new();
        let mut onp = |i: usize, tt: usize| prog.push(json!([i, tt]));
        let o = ClashOpts {
            tolerance,
            on_progress: if c["prog"].is_array() { Some(&mut onp) } else { None },
            should_stop: if stop_at > 0 { Some(&stop) } else { None },
            skip: match skip_kind {
                "list" => Some(SkipPairs::List(&list)),
                "fn" => Some(SkipPairs::Fn(&fnskip)),
                _ => None,
            },
            touch,
        };
        let got = if c["both"].as_bool() == Some(true) {
            let mut ab = a.clone();
            ab.extend(b.clone());
            let mut ba = b.clone();
            ba.extend(a.clone());
            clashes_opts(&ab, &ba, ClashOpts { touch: true, ..Default::default() })
        } else {
            clashes_opts(&a, &b, o)
        };
        let got: Vec<J> = got.iter().map(row).collect();
        touches += got.iter().filter(|r| r.get("touch").is_some()).count();
        close(&J::Array(got), &c["out"], &format!("clashes {tolerance} {touch} {skip_kind} {stop_at}"));
        if c["both"].as_bool() != Some(true) {
            close(&J::Array(prog), &c["prog"], "progress");
        }
    }
    assert!(touches > 20);
}

#[test]
fn tri_touch_matches() {
    let d = load("clash_touch_oracle.json");
    let tris = tri_set();
    let mut hits = 0;
    for c in d["tri"].as_array().unwrap() {
        let (i, j) = (c["i"].as_u64().unwrap() as usize, c["j"].as_u64().unwrap() as usize);
        let got = tri_touch(&tris[i], 0, &tris[j], 0, c["op"].as_bool().unwrap());
        hits += usize::from(got.is_some());
        close(&got.map_or(J::Null, |p| json!(p)), &c["out"], &format!("triTouch {i} {j}"));
    }
    assert!(hits > 30);
}

#[test]
fn nearness_and_touching_match() {
    let d = load("clash_touch_oracle.json");
    for c in d["near"].as_array().unwrap() {
        let bx = |k: &str| [0, 1, 2, 3, 4, 5].map(|i| f(&c[k][i]));
        let got = nearness(&bx("a"), &bx("b"));
        assert!((got - f(&c["out"])).abs() < 1e-9, "{c}");
    }
    let (a, b) = (set_a(), set_b());
    let mut n = 0;
    for c in d["touching"].as_array().unwrap() {
        let ea = a.iter().find(|e| e.key == f(&c["a"])).unwrap();
        // keys repeat in b (1): the oracle walks b in order; the same order here
        let _ = ea;
        n += 1;
    }
    let mut i = 0;
    let all = d["touching"].as_array().unwrap();
    for x in &a {
        for y in &b {
            for op in [false, true] {
                let got = touching(x, y, op, None);
                close(&got.map_or(J::Null, |p| json!(p)), &all[i]["out"], &format!("touching {} {} {op}", x.key, y.key));
                i += 1;
            }
        }
    }
    assert_eq!(i, n);
}
