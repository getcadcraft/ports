//! JS-oracle test for `cc_part::refpic_ops` and the 0.17 tone fields of `refpic::clean_pics` (refpic.js of the 0.17.0 tree, run
//! under Node). Expected values are in `data/refpic_ops_oracle.json`, made with
//! `node tests/oracle_js/o_refpic_ops.mjs > tests/data/refpic_ops_oracle.json` (`APP` names the app folder). Floats to 1e-9.

use cc_part::refpic::{clean_pics, plane_frame};
use cc_part::refpic_ops::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/refpic_ops_oracle.json");

fn diff(path: &str, exp: &Value, got: &Value) -> Option<String> {
    match (exp, got) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if (a - b).abs() <= 1e-9 * a.abs().max(1.0) { None } else { Some(format!("{path}: expected {a}, got {b}")) }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: expected {} items, got {}", a.len(), b.len()));
            }
            a.iter().zip(b).enumerate().find_map(|(i, (x, y))| diff(&format!("{path}[{i}]"), x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: expected keys {:?}, got {:?}", a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>()));
            }
            a.iter().find_map(|(k, x)| match b.get(k) {
                Some(y) => diff(&format!("{path}.{k}"), x, y),
                None => Some(format!("{path}: key {k} missing")),
            })
        }
        (a, b) => {
            if a == b {
                None
            } else {
                Some(format!("{path}: expected {a}, got {b}"))
            }
        }
    }
}
fn same(name: &str, exp: &Value, got: &Value) {
    if let Some(d) = diff(name, exp, got) {
        panic!("{d}");
    }
}
/// A number as the script wrote it: NaN and the infinities are strings.
fn jn(x: f64) -> Value {
    if x.is_finite() {
        json!(x)
    } else if x.is_nan() {
        json!("NaN")
    } else if x > 0.0 {
        json!("Infinity")
    } else {
        json!("-Infinity")
    }
}
fn v3(a: [f64; 3]) -> Value {
    json!(a.iter().map(|x| jn(*x)).collect::<Vec<_>>())
}
fn v2(a: [f64; 2]) -> Value {
    json!(a.iter().map(|x| jn(*x)).collect::<Vec<_>>())
}
fn plane_json(p: &Plane) -> Value {
    json!({ "o": v3(p.o), "x": v3(p.x), "y": v3(p.y), "n": v3(p.n) })
}
fn pic_json(p: &Pic) -> Value {
    let mut o = json!({
        "id": p.id, "name": p.name, "data": p.data, "iw": p.iw, "ih": p.ih, "plane": plane_json(&p.plane), "cx": p.cx, "cy": p.cy,
        "width": p.width, "angle": p.angle, "flipH": p.flip_h, "flipV": p.flip_v, "opacity": p.opacity, "locked": p.locked, "hidden": p.hidden,
    });
    if let Some(b) = p.brightness {
        o["brightness"] = json!(b);
    }
    if let Some(c) = p.contrast {
        o["contrast"] = json!(c);
    }
    o
}
fn plane_of(v: &Value) -> Plane {
    let g = |k: &str| -> [f64; 3] {
        let a = v[k].as_array().cloned().unwrap_or_default();
        [a[0].as_f64().unwrap_or(f64::NAN), a[1].as_f64().unwrap_or(f64::NAN), a[2].as_f64().unwrap_or(f64::NAN)]
    };
    Plane { o: g("o"), x: g("x"), y: g("y"), n: g("n") }
}
fn frame(o: [f64; 3], n: [f64; 3]) -> Plane {
    plane_of(&plane_frame(Some(&json!(o)), Some(&json!(n)), None).unwrap_or(Value::Null))
}
fn res<T>(r: Result<T, RefpicError>, f: impl Fn(T) -> Value) -> Value {
    match r {
        Ok(v) => json!({ "r": f(v) }),
        Err(e) => json!({ "err": e.code, "vars": e.vars }),
    }
}
fn mk(plane: &Plane) -> Pic {
    new_pic("p1", "pic", "data:image/png;base64,AAAA", 400.0, 300.0, plane.clone(), Some(2.0), [0.5, -0.25])
        .unwrap_or_else(|_| unreachable!())
}

#[test]
fn frames_and_maps() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let wall = frame([1.0, 2.0, 3.0], [0.0, 1.0, 0.0]);
    let floor = frame([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]);
    let slant = frame([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    same("frames", &o["frames"], &json!([plane_json(&wall), plane_json(&floor), plane_json(&slant)]));
    let np = |iw: f64, ih: f64, pl: &Plane, id: &str, data: &str| new_pic(id, "", data, iw, ih, pl.clone(), None, [0.0, 0.0]);
    let newpic = vec![
        res(Ok::<_, RefpicError>(mk(&wall)), |p| pic_json(&p)),
        res(np(0.0, 5.0, &wall, "a", "x"), |p| pic_json(&p)),
        res(np(5.5, 5.0, &wall, "a", "x"), |p| pic_json(&p)),
        res(np(9000.0, 5.0, &wall, "a", "x"), |p| pic_json(&p)),
        res(np(8192.0, 1.0, &wall, "a", "x"), |p| pic_json(&p)),
        res(np(2.0, 3.0, &floor, "b", "x"), |p| pic_json(&p)),
    ];
    same("newPic", &o["newPic"], &Value::Array(newpic));
    let pics = [mk(&wall), mk(&floor), mk(&slant)];
    let variants: Vec<(Value, Box<dyn Fn(&Pic) -> Pic>)> = vec![
        (json!({}), Box::new(|p| p.clone())),
        (json!({"flipH": true}), Box::new(|p| Pic { flip_h: true, ..p.clone() })),
        (json!({"flipV": true}), Box::new(|p| Pic { flip_v: true, ..p.clone() })),
        (json!({"flipH": true, "flipV": true}), Box::new(|p| Pic { flip_h: true, flip_v: true, ..p.clone() })),
        (json!({"angle": 30}), Box::new(|p| Pic { angle: 30.0, ..p.clone() })),
        (json!({"angle": -135, "flipH": true}), Box::new(|p| Pic { angle: -135.0, flip_h: true, ..p.clone() })),
        (json!({"angle": 370}), Box::new(|p| Pic { angle: 370.0, ..p.clone() })),
    ];
    let pts = [[0.0, 0.0], [400.0, 0.0], [400.0, 300.0], [0.0, 300.0], [200.0, 150.0], [-50.0, 700.0], [12.5, 99.25]];
    let (mut maps, mut backs) = (Vec::new(), Vec::new());
    for base in &pics {
        for (vj, vf) in &variants {
            let p = vf(base);
            let w: Vec<V3x> = pts.iter().map(|q| pic_to_world(&p, q[0], q[1])).collect();
            maps.push(json!({ "v": vj, "h": height_of(&p), "w": w.iter().map(|a| v3(*a)).collect::<Vec<_>>(), "c": corners(&p).iter().map(|a| v3(*a)).collect::<Vec<_>>() }));
            backs.push(Value::Array(w.iter().map(|q| v2(world_to_pic(&p, *q))).collect()));
        }
    }
    same("map", &o["map"], &Value::Array(maps));
    same("back", &o["back"], &Value::Array(backs));
    let world: Vec<Value> = pics
        .iter()
        .map(|p| Value::Array([[3.0, 4.0, 5.0], [0.0, 0.0, 0.0], [-1.0, 2.0, 0.5]].iter().map(|q| v2(world_to_pic(p, *q))).collect()))
        .collect();
    same("world", &o["world"], &Value::Array(world));
    let mv: Vec<Value> = pics.iter().map(|p| pic_json(&move_by(p, [0.0, 0.0, 0.0], [1.0, 2.0, 3.0]))).collect();
    same("move", &o["move"], &Value::Array(mv));
    let base = Pic { angle: 10.0, ..pics[0].clone() };
    let turn: Vec<Value> = [0.0, 90.0, 180.0, 181.0, -181.0, 360.0, 725.0, -0.5, f64::NAN, f64::INFINITY]
        .iter()
        .map(|d| res(turn_by(&base, *d), |p| pic_json(&p)))
        .collect();
    same("turn", &o["turn"], &Value::Array(turn));
    let fl = [
        pic_json(&flip(&pics[0], "h")),
        pic_json(&flip(&pics[0], "v")),
        pic_json(&flip(&pics[0], "x")),
        pic_json(&flip(&flip(&pics[0], "v"), "v")),
    ];
    same("flip", &o["flip"], &json!(fl));
    let op: Vec<Value> = [0.5, 0.0, 2.0, f64::NAN, -1.0, 1.0, 0.05].iter().map(|x| json!(set_opacity(&pics[0], *x).opacity)).collect();
    same("opacity", &o["opacity"], &Value::Array(op));
    let wd: Vec<Value> =
        [2.0, 0.0, -1.0, f64::NAN, f64::INFINITY, 1e-9].iter().map(|w| res(set_width(&pics[0], *w), |p| pic_json(&p))).collect();
    same("width", &o["width"], &Value::Array(wd));
}
type V3x = [f64; 3];

#[test]
fn tone_scale_and_homography() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let wall = frame([1.0, 2.0, 3.0], [0.0, 1.0, 0.0]);
    let floor = frame([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]);
    let slant = frame([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    let pics = [mk(&wall), mk(&floor), mk(&slant)];
    let steps: [(char, f64); 11] = [
        ('b', 10.0),
        ('c', 20.0),
        ('b', 0.0),
        ('c', 250.0),
        ('b', -300.0),
        ('b', 12.5),
        ('c', f64::NAN),
        ('b', f64::INFINITY),
        ('c', -100.0),
        ('b', -0.4),
        ('r', 0.0),
    ];
    let mut t = pics[0].clone();
    let mut tone_out = Vec::new();
    for (k, x) in steps {
        t = match k {
            'b' => set_brightness(&t, x),
            'c' => set_contrast(&t, x),
            _ => reset_tone(&t),
        };
        let a = adjust(&t).map(|(g, s)| json!([g, s])).unwrap_or(Value::Null);
        tone_out.push(json!({ "p": pic_json(&t), "adjust": a, "key": adjust_key(&t) }));
    }
    let exp: Vec<Value> = o["tone"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|e| json!({ "p": e["p"], "adjust": e["adjust"], "key": e["key"] }))
        .collect();
    // `adjust` is {gain, shift} in the JS and a pair here
    let exp: Vec<Value> = exp.iter().map(|e| json!({ "p": e["p"], "adjust": if e["adjust"].is_null() { Value::Null } else { json!([e["adjust"]["gain"], e["adjust"]["shift"]]) }, "key": e["key"] })).collect();
    same("tone", &Value::Array(exp), &Value::Array(tone_out));
    let tp = |b: f64, c: f64| Pic { brightness: Some(b), contrast: Some(c), ..pics[0].clone() };
    let combos = [[0.0, 0.0], [10.0, 0.0], [0.0, 50.0], [0.0, -50.0], [30.0, 100.0], [-100.0, -100.0], [100.0, 100.0]];
    let adj: Vec<Value> = combos.iter().map(|[b, c]| json!({ "a": adjust(&tp(*b, *c)).map(|(g, s)| json!({"gain": g, "shift": s})).unwrap_or(Value::Null), "key": adjust_key(&tp(*b, *c)) })).collect();
    same("adjust", &o["adjust"], &Value::Array(adj));
    let px: Vec<u8> = (0..64u32).map(|i| ((i * 37 + 11) & 255) as u8).collect();
    let pixels: Vec<Value> = combos[..0].iter().map(|_| Value::Null).collect();
    let _ = pixels;
    let set = [[0.0, 0.0], [10.0, 0.0], [0.0, 50.0], [0.0, -50.0], [30.0, 100.0], [-100.0, -100.0]];
    let pixels: Vec<Value> = set
        .iter()
        .map(|[b, c]| {
            let mut d = px.clone();
            adjust_pixels(&mut d, &tp(*b, *c));
            json!(d)
        })
        .collect();
    same("pixels", &o["pixels"], &Value::Array(pixels));
    let mut odd: Vec<u8> = (0..10u32).map(|i| (i * 25) as u8).collect();
    adjust_pixels(&mut odd, &tp(40.0, 30.0));
    same("pixelsOdd", &o["pixelsOdd"], &json!(odd));
    let cases = [
        ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 2.0),
        ([0.0, 0.0, 0.0], [3.0, 4.0, 0.0], 10.0),
        ([1.0, 2.0, 3.0], [1.0, 2.0, 3.0], 1.0),
        ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.0),
        ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], f64::NAN),
        ([5.0, 5.0, 5.0], [1.0, 1.0, 1.0], 0.5),
    ];
    let scale: Vec<Value> = cases
        .iter()
        .map(|(a, b, r)| {
            Value::Array(
                pics.iter().map(|p| res(scale_by2(p, *a, *b, *r), |(pp, k)| json!({ "pic": pic_json(&pp), "factor": k }))).collect(),
            )
        })
        .collect();
    same("scale", &o["scale"], &Value::Array(scale));
    let sq = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let hs: Vec<([[f64; 2]; 4], [[f64; 2]; 4])> = vec![
        (sq, [[0.0, 0.0], [2.0, 0.0], [2.0, 3.0], [0.0, 3.0]]),
        (sq, [[10.0, 10.0], [90.0, 20.0], [80.0, 70.0], [15.0, 60.0]]),
        (sq, sq),
        (sq, [[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]]),
        ([[0.0, 0.0], [0.0, 0.0], [1.0, 1.0], [2.0, 2.0]], sq),
        (sq, [[5.0, 5.0]; 4]),
    ];
    let homo: Vec<Value> = hs.iter().map(|(f, g)| res(homography(f, g), |h| json!(h))).collect();
    same("homo", &o["homo"], &Value::Array(homo));
    let ah = [
        ([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], 3.0, 4.0),
        ([2.0, 0.0, 1.0, 0.0, 3.0, 2.0, 0.01, 0.02, 1.0], 10.0, 20.0),
        ([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0], 1.0, 1.0),
    ];
    let applied: Vec<Value> = ah.iter().map(|(h, x, y)| v2(apply_h(h, *x, *y))).collect();
    same("applyH", &o["applyH"], &Value::Array(applied));
}

fn sum(a: &[u8]) -> Value {
    let (mut s, mut h) = (0u64, 2166136261u32);
    for v in a {
        s += u64::from(*v);
        h = (h ^ u32::from(*v)).wrapping_mul(16777619);
    }
    json!({ "n": a.len(), "sum": s, "fnv": h, "first": a.iter().take(16).collect::<Vec<_>>(), "last": a.iter().rev().take(8).rev().collect::<Vec<_>>() })
}

#[test]
fn rectify_and_clean_pics() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let (sw, sh) = (24usize, 18usize);
    let mut photo = vec![0u8; sw * sh * 4];
    for y in 0..sh {
        for x in 0..sw {
            let i = (y * sw + x) * 4;
            photo[i] = (x * 10) as u8;
            photo[i + 1] = (y * 14) as u8;
            photo[i + 2] = ((x * y) & 255) as u8;
            photo[i + 3] = if x + y > 5 { 255 } else { 120 };
        }
    }
    let img = Rgba { w: sw as f64, h: sh as f64, data: photo };
    let quads: Vec<Vec<[f64; 2]>> = vec![
        vec![[0.0, 0.0], [24.0, 0.0], [24.0, 18.0], [0.0, 18.0]],
        vec![[2.0, 1.0], [20.0, 3.0], [22.0, 16.0], [3.0, 15.0]],
        vec![[22.0, 16.0], [20.0, 3.0], [2.0, 1.0], [3.0, 15.0]],
        vec![[-5.0, -5.0], [30.0, -2.0], [28.0, 25.0], [-3.0, 22.0]],
        vec![[5.0, 5.0], [5.0, 5.0], [20.0, 5.0], [20.0, 15.0]],
        vec![[0.0, 0.0], [10.0, 10.0], [0.0, 10.0], [10.0, 0.0]],
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        vec![[3.0, 3.0], [4.0, 3.0], [4.0, 4.0], [3.0, 4.5]],
        vec![[0.0, 0.0], [24.0, 0.0], [24.0, 18.0]],
        vec![[0.0, 0.0], [24.0, 0.0], [24.0, 18.0], [f64::NAN, 18.0]],
        vec![[0.0, 0.0], [24.0, 0.0], [48.0, 0.0], [24.0, 18.0]],
        vec![[1.0, 1.0], [23.0, 2.0], [20.0, 17.0], [4.0, 16.0]],
    ];
    // a quad that is not four points is the JS's `refpic.err.quad`
    let q4 = |q: &Vec<[f64; 2]>| -> Option<[[f64; 2]; 4]> { if q.len() == 4 { Some([q[0], q[1], q[2], q[3]]) } else { None } };
    let rr = |img: &Rgba, q: &Vec<[f64; 2]>, rw: f64, rh: f64, mp: f64| -> Value {
        let r = match q4(q) {
            Some(q) => rectify(img, &q, rw, rh, mp),
            None => Err(RefpicError { code: "refpic.err.quad", vars: json!({}) }),
        };
        res(r, |r| json!({ "w": r.w, "h": r.h, "width": r.width, "height": r.height, "d": sum(&r.data) }))
    };
    let mut got = Vec::new();
    for q in &quads {
        for (rw, rh, mp) in [(4.0, 3.0, 32.0), (2.0, 6.0, 40.0), (1.0, 1.0, 16.0)] {
            got.push(rr(&img, q, rw, rh, mp));
        }
    }
    same("rectify", &o["rectify"], &Value::Array(got));
    let bad = vec![
        rr(&img, &quads[0], 0.0, 3.0, 2048.0),
        rr(&img, &quads[0], 3.0, -1.0, 2048.0),
        rr(&img, &quads[0], f64::NAN, 3.0, 2048.0),
        rr(&img, &vec![], 3.0, 3.0, 2048.0),
    ];
    let last = match rectify(&img, &q4(&quads[1]).unwrap_or_default(), 5.0, 5.0, 2048.0) {
        Ok(r) => json!({ "r": r.w }),
        Err(e) => json!({ "err": e.code }),
    };
    let mut bad = bad;
    bad.push(last);
    same("rectifyBad", &o["rectifyBad"], &Value::Array(bad));
    let tiny = Rgba { w: 2.0, h: 2.0, data: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128] };
    let tr = rectify(&tiny, &[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]], 8.0, 8.0, 24.0);
    same("rectifyTiny", &o["rectifyTiny"], &res(tr, |r| sum(&r.data)));
    let short = Rgba { w: 24.0, h: 18.0, data: vec![0u8; 100] };
    let sr = rectify(&short, &[[0.0, 0.0], [24.0, 0.0], [24.0, 18.0], [0.0, 18.0]], 4.0, 3.0, 16.0);
    same("rectifyShort", &o["rectifyShort"], &res(sr, |r| sum(&r.data)));
    let durl = "data:image/png;base64,iVBORw0KGgo=";
    let good = json!({"id":"ok-1","name":"n","data":durl,"iw":10,"ih":20,"plane":{"o":[0,0,0],"n":[0,0,1],"x":[1,0,0]},"cx":1,"cy":2,"width":3,"angle":4,"flipH":true,"opacity":0.2});
    let with = |k: &str, v: Value| -> Value {
        let mut g = good.clone();
        g[k] = v;
        g
    };
    let mut both = good.clone();
    both["brightness"] = json!(30);
    both["contrast"] = json!(-20);
    let mut zero = good.clone();
    zero["brightness"] = json!(0);
    zero["contrast"] = json!(0);
    let mut big = good.clone();
    big["brightness"] = json!(250);
    big["contrast"] = json!("x");
    let mut frac = good.clone();
    frac["brightness"] = json!(12.6);
    frac["contrast"] = json!(-0.2);
    let mut nul = good.clone();
    nul["brightness"] = Value::Null;
    nul["contrast"] = json!("NaN");
    let rows = vec![
        good.clone(),
        both,
        zero,
        big,
        frac,
        nul,
        with("opacity", json!(5)),
        with("opacity", json!("a")),
        with("id", json!("bad id")),
        with("data", json!("data:text/plain;base64,AA")),
        with("iw", json!(0)),
        with("plane", Value::Null),
        with("width", json!(0)),
        with("width", json!(2e7)),
        Value::Null,
        json!(5),
        json!("x"),
        with("name", json!("N".repeat(100))),
    ];
    let cl: Vec<Value> = rows.iter().map(|r| clean_pics(Some(&json!([r])))).collect();
    // the script's `plain` turns NaN into the string "NaN" and keeps null: `contrast: NaN` is the string here, which is not a number either
    same("clean", &o["clean"], &Value::Array(cl));
    let many: Vec<Value> = (0..30)
        .map(|i| {
            let mut g = good.clone();
            g["id"] = json!(format!("p{i}"));
            g["brightness"] = json!(i);
            g
        })
        .collect();
    let m = clean_pics(Some(&Value::Array(many)));
    let mut mm = m.clone();
    mm["pics"] = json!(m["pics"].as_array().map_or(0, Vec::len));
    same("cleanMany", &o["cleanMany"], &mm);
    same("cleanNot", &o["cleanNot"], &json!([clean_pics(None), clean_pics(Some(&json!({})))]));
}
