//! JS-oracle test for `cc_bim::register` (register.js of the 0.17.0 tree, run under Node). Expected values are in
//! `data/register_oracle.json`, made with `node tests/oracle_js/o_register.mjs > tests/data/register_oracle.json`
//! (`BIM_APP` names the app folder). Floats to 1e-9 (relative above 1); `null` and a non-finite number are the same thing.

use cc_bim::register::*;
use serde_json::{Value as J, json};

const ORACLE: &str = include_str!("data/register_oracle.json");

fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn nums(v: &J) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default()
}
fn v3(v: &J) -> V3 {
    let n = nums(v);
    [n[0], n[1], n[2]]
}
fn m4(v: &J) -> M4 {
    let n = nums(v);
    let mut o = [0.0; 16];
    o.copy_from_slice(&n);
    o
}
fn pts(v: &J) -> Vec<V3> {
    v.as_array().unwrap().iter().map(v3).collect()
}

/// Every key of `exp` is in `got` with an equal value.
fn same(path: &str, exp: &J, got: &J) {
    match (exp, got) {
        (J::Number(_) | J::Null, J::Number(_) | J::Null) => {
            let (x, y) = (f(exp), f(got));
            if !x.is_finite() || !y.is_finite() {
                assert!(!x.is_finite() && !y.is_finite() || exp.is_null() && got.is_null(), "{path}: expected {exp}, got {got}");
            } else {
                assert!((x - y).abs() <= 1e-9 * x.abs().max(1.0), "{path}: expected {x}, got {y}");
            }
        }
        (J::Array(a), J::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}: length");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                same(&format!("{path}[{i}]"), x, y);
            }
        }
        (J::Object(a), J::Object(_)) => {
            for (k, x) in a {
                let y = got.get(k).unwrap_or_else(|| panic!("{path}: key {k} missing in {got}"));
                same(&format!("{path}.{k}"), x, y);
            }
        }
        _ => assert_eq!(exp, got, "{path}"),
    }
}

/// A result as the script's `run` writes it.
fn res<T>(r: Result<T, RegError>, g: impl Fn(T) -> J) -> J {
    match r {
        Ok(v) => json!({ "r": g(v) }),
        Err(e) => {
            let (n, matched) = if e.code == "no_overlap" { (None, e.n) } else { (e.n, None) };
            json!({ "err": e.code, "n": n, "matched": matched, "why": e.why })
        }
    }
}

#[test]
fn matrices() {
    let o: J = serde_json::from_str(ORACLE).unwrap();
    let m = &o["m4"];
    let (rotz, rotx, mm) = (m4(&m["rotz"]), m4(&m["rotx"]), m4(&m["M"]));
    same("I4", &m["I4"], &json!(i4()));
    same("rotz", &m["rotz"], &json!(rotation4([0.0, 0.0, 1.0], 0.3, [1.0, 2.0, 3.0])));
    same("rotx", &m["rotx"], &json!(rotation4([1.0, 0.0, 0.0], -0.7, [0.0; 3])));
    same("mul", &m["mul"], &json!(mul4(&rotz, &rotx)));
    same("apply", &m["apply"], &json!(apply4(&mm, [1.0, 2.0, 3.0])));
    same("inv", &m["inv"], &json!(inv4(&mm)));
    same("shiftFwd", &m["shiftFwd"], &json!(shift_m(&mm, [100.0, 200.0, 300.0], false)));
    same("shiftBack", &m["shiftBack"], &json!(shift_m(&mm, [100.0, 200.0, 300.0], true)));
    let mut bad = mm;
    bad[15] = 2.0;
    let mut flip = i4();
    flip[10] = -1.0;
    let mut scaled = i4();
    scaled[0] = 2.0;
    let rigid = [
        is_rigid(&mm, 1e-6),
        is_rigid(&rotz, 1e-6),
        is_rigid(&bad, 1e-6),
        is_rigid(&scaled, 1e-6),
        is_rigid(&flip, 1e-6),
        is_rigid(&mm, 1e-12),
        is_rigid(&[1.0, 2.0], 1e-6),
    ];
    same("rigid", &m["rigid"], &json!(rigid));
    let d = |x: &M4| {
        let (a, s) = describe_m(x);
        json!({ "angle": a, "shift": s })
    };
    same("describe", &m["describe"], &json!([d(&mm), d(&i4()), d(&rotation4([0.0, 1.0, 0.0], 3.0, [0.0; 3]))]));
}

#[test]
fn eigen_and_fit() {
    let o: J = serde_json::from_str(ORACLE).unwrap();
    for (i, c) in o["eigen"].as_array().unwrap().iter().enumerate() {
        let a: Vec<Vec<f64>> = c["a"].as_array().unwrap().iter().map(nums).collect();
        let (values, vectors) = eigen_sym(&a);
        same(&format!("eigen {i}"), &c["r"], &json!({ "values": values, "vectors": vectors }));
    }
    for (name, c) in o["fit"].as_object().unwrap() {
        let r = fit_rigid(&pts(&c["src"]), &pts(&c["dst"]));
        same(name, &c["r"], &res(r, |x| json!({ "M": x.m, "rms": x.rms, "residuals": x.residuals })));
    }
}

fn near(r: &Grid, q: &J) -> J {
    let (i, d) = r.nearest(f(&q[0]), f(&q[1]), f(&q[2]), f(&q[3]));
    json!({ "i": i, "d": d })
}

#[test]
fn grid_normals_decimate() {
    let o: J = serde_json::from_str(ORACLE).unwrap();
    let cloud = nums(&o["cloud"]["fixed"]);
    let g = Grid::new(&cloud).unwrap();
    let e = &o["grid"];
    let head = json!({ "n": e["n"], "lo": e["lo"], "hi": e["hi"], "diag": e["diag"], "cell": e["cell"], "dims": e["dims"] });
    same("grid", &head, &json!({ "n": g.n, "lo": g.lo, "hi": g.hi, "diag": g.diag, "cell": g.cell, "dims": g.dims }));
    for (i, c) in e["nearest"].as_array().unwrap().iter().enumerate() {
        same(&format!("nearest {i}"), c, &{
            let mut j = near(&g, &c["q"]);
            j["q"] = c["q"].clone();
            j
        });
    }
    for (i, c) in e["knn"].as_array().unwrap().iter().enumerate() {
        let q = &c["q"];
        same(&format!("knn {i}"), &c["r"], &json!(g.knn(f(&q[0]), f(&q[1]), f(&q[2]), f(&q[3]) as usize)));
    }
    let empty = Grid::new(&[]).unwrap();
    let (i, d) = empty.nearest(1.0, 1.0, 1.0, 5.0);
    same("empty", &e["empty"], &json!({ "n": empty.n, "nearest": i, "d": d, "knn": empty.knn(0.0, 0.0, 0.0, 3) }));
    let nr = estimate_normals_all(&g, 10);
    let nd = &o["normals"];
    let ok_count: u32 = nr.ok.iter().map(|v| u32::from(*v)).sum();
    let mut sum = 0.0;
    for v in &nr.normals {
        sum += f64::from(*v);
    }
    let sample: Vec<Vec<f64>> =
        [0usize, 1, 2, 100, 499, 500, 799].iter().map(|i| nr.normals[i * 3..i * 3 + 3].iter().map(|v| f64::from(*v)).collect()).collect();
    same("normals", &nd["ok"], &json!({ "count": ok_count, "first": nr.ok[..40], "sum": sum, "sample": sample }));
    let mut part = Normals::new(g.n);
    estimate_normals(&g, 6, &mut part, 10, 20);
    same(
        "part",
        &nd["part"],
        &json!({ "sample": part.normals[30..60].iter().map(|v| f64::from(*v)).collect::<Vec<_>>(), "ok": part.ok[..25] }),
    );
    for c in o["decimate"].as_array().unwrap() {
        let d = decimate(&cloud, f(&c["max"]));
        let n = d.len();
        same(
            "decimate",
            c,
            &json!({ "max": c["max"], "n": n / 3, "sum": d.iter().sum::<f64>(), "first": d.iter().take(6).collect::<Vec<_>>(), "last": d[n.saturating_sub(6)..] }),
        );
    }
    let t = transform_pts(&[1.0, 2.0, 3.0, -4.0, 5.5, 6.0], &m4(&o["m4"]["M"]));
    same("transformPts", &o["transformPts"], &json!(t));
}

fn run_json(r: &IcpRun, cb: usize) -> J {
    json!({ "M": r.m, "converged": r.converged, "stopped": r.stopped, "rms": r.rms, "planeRms": r.plane_rms, "cb": cb,
            "iterations": r.iterations.iter().map(|i| json!({ "n": i.n, "phase": i.phase, "rms": i.rms, "planeRms": i.plane_rms, "matched": i.matched, "of": i.of })).collect::<Vec<_>>() })
}

#[test]
fn icp() {
    let o: J = serde_json::from_str(ORACLE).unwrap();
    let (fixed, moved) = (nums(&o["cloud"]["fixed"]), nums(&o["cloud"]["moved"]));
    let go = |moving: &[f64], opts: &IcpOpts, abort: bool| {
        let mut cb = 0usize;
        let r = icp_run(moving, &fixed, &i4(), opts, &|| abort, &mut |_, _| cb += 1);
        res(r, |x| run_json(&x, cb))
    };
    let mode = |m: &str| IcpOpts { mode: m.into(), ..IcpOpts::default() };
    let e = &o["icp"];
    same("both", &e["both"], &go(&moved, &mode("both"), false));
    same("p2p", &e["p2p"], &go(&moved, &mode("p2p"), false));
    same("plane", &e["plane"], &go(&moved, &mode("plane"), false));
    same("few", &e["few"], &go(&moved, &IcpOpts { p2p_iterations: 3.0, plane_iterations: 3.0, ..mode("both") }, false));
    same("tight", &e["tight"], &go(&moved, &IcpOpts { max_distance: Some(0.001), ..mode("p2p") }, false));
    same("dec", &e["dec"], &go(&moved, &IcpOpts { moving_points: 300.0, fixed_points: 400.0, ..mode("both") }, false));
    same("tol", &e["tol"], &go(&moved, &IcpOpts { tolerance: 0.5, ..mode("p2p") }, false));
    same("tooFew", &e["tooFew"], &go(&[0.0; 6], &IcpOpts::default(), false));
    same("noP", &e["noP"], &go(&moved, &IcpOpts { p2p_iterations: 0.0, plane_iterations: 0.0, ..IcpOpts::default() }, false));
    same("aborted", &e["aborted"], &go(&moved, &IcpOpts::default(), true));
    same("abortedP2p", &e["abortedP2p"], &go(&moved, &mode("p2p"), true));
}

fn project_json(p: &Project) -> J {
    json!({ "format": PROJECT_FORMAT, "version": 1, "created": p.created, "log": [],
            "scans": p.scans.iter().map(|s| json!({ "file": { "name": s.name, "size": s.size, "head": s.head }, "matrix": s.matrix,
                "pairs": s.pairs.iter().map(|q| json!({ "p": q.p, "target": q.target })).collect::<Vec<_>>() })).collect::<Vec<_>>() })
}
fn pairs_json(p: Vec<Pair>) -> J {
    json!(p.iter().map(|q| json!({ "p": q.p, "target": q.target })).collect::<Vec<_>>())
}
fn work_json(s: &Session, i: usize) -> J {
    let w = &s.scans[i].work;
    json!({ "n": w.len() / 3, "sum": w.iter().sum::<f64>(), "first": w[..6] })
}

#[test]
fn session() {
    let o: J = serde_json::from_str(ORACLE).unwrap();
    let (fixed, moved) = (nums(&o["cloud"]["fixed"]), nums(&o["cloud"]["moved"]));
    let cloud = |p: &[f64]| ScanCloud { n: p.len() / 3, pos: p.iter().map(|v| *v as f32).collect(), origin: [1000.4, 2000.6, 30.0] };
    let now = "2026-12-30T10:00:00.000Z";
    let mut s = Session::new(400.0);
    let rotz = rotation4([0.0, 0.0, 1.0], 0.3, [1.0, 2.0, 3.0]);
    let steps = o["session"]["steps"].as_array().unwrap();
    let ok = |v: J| json!({ "r": v });
    let mut its: Vec<M4> = Vec::new();
    for st in steps {
        let name = st["name"].as_str().unwrap();
        let got: J = match name {
            "addA" => res(s.add_scan("a.e57", 1000.0, "aa", cloud(&fixed)), |i| json!(i)),
            "addB" => res(s.add_scan("b.e57", 2000.0, "bb", cloud(&moved)), |i| json!(i)),
            "origin" => ok(json!(s.origin)),
            "workA" => ok(work_json(&s, 0)),
            "workB" => ok(work_json(&s, 1)),
            "setMatrixBad" => res(s.set_matrix(1, &[1.0; 16], ""), |_| J::Null),
            "setMatrix" => res(s.set_matrix(1, &rotz, "try").map(|_| s.matrix(1)), |m| json!(m)),
            "local" => ok(json!(s.local(1))),
            "undo" => {
                let (a, b) = (s.undo(1), s.undo(1));
                ok(json!([a, b, s.matrix(1)]))
            }
            "reset" => {
                s.reset(1).unwrap();
                ok(json!([s.matrix(1), s.scans[1].hist.len()]))
            }
            "addPair1" => res(s.add_pair(1, [1010.0, 2010.0, 31.0], Some([1010.1, 2010.0, 31.0])), |i| json!(i)),
            "addPair2" => res(s.add_pair(1, [1020.0, 2005.0, 32.0], Some([1020.0, 2005.2, 32.1])), |i| json!(i)),
            "addPair3" => res(s.add_pair(1, [1005.0, 2020.0, 30.5], Some([1005.0, 2020.1, 30.4])), |i| json!(i)),
            "addPair4" => res(s.add_pair(1, [1015.0, 2015.0, 33.0], None), |i| json!(i)),
            "addPair5" => res(s.add_pair(1, [1002.0, 2002.0, 30.0], Some([1002.0, 2002.0, 30.3])), |i| json!(i)),
            "pairs" => ok(pairs_json(s.pairs(1))),
            "residualsBefore" | "residualsAfter" => ok(json!(s.pair_residuals(1))),
            "setTarget" => {
                s.set_target(1, 3, Some([1015.0, 2015.1, 33.0]));
                ok(pairs_json(vec![s.pairs(1)[3].clone()]).as_array().unwrap()[0].clone())
            }
            "solve" => res(s.solve_pairs(1, now), |r| json!({ "M": r.m, "rms": r.rms, "residuals": r.residuals, "used": r.used, "log": s.log.len() })),
            "removePair" => {
                s.remove_pair(1, 0);
                ok(json!(s.pairs(1).len()))
            }
            "worldAbs" => ok(json!(s.world_abs(1, [1.0, 2.0, 3.0]))),
            "worldN" => {
                let w = s.world(0, 50.0);
                ok(json!({ "n": w.len() / 3, "first": w[..6] }))
            }
            "noRef" => res(s.icp(0, &[], &IcpOpts::default(), now, &|| false, &mut |_, _| {}), |_| J::Null),
            "selfRef" => res(s.icp(1, &[1], &IcpOpts::default(), now, &|| false, &mut |_, _| {}), |_| J::Null),
            "icp" => {
                let r = s.icp(1, &[0], &IcpOpts::default(), now, &|| false, &mut |_, m| its.push(*m));
                let hist = s.scans[1].hist.len();
                res(r, |x| json!({ "M": x.m, "converged": x.converged, "stopped": x.stopped, "rms": x.rms, "planeRms": x.plane_rms, "n": x.iterations.len(), "cb": its.len(), "lastCb": its.last(), "hist": hist }))
            }
            "icpAborted" => res(s.icp(1, &[0], &IcpOpts::default(), now, &|| true, &mut |_, _| {}), |x| json!({ "M": x.m, "converged": x.converged, "stopped": x.stopped, "rms": x.rms, "planeRms": x.plane_rms, "iterations": [] })),
            "log" => ok(json!(s.log.iter().map(|l| json!({ "scan": l.scan, "method": l.method, "rms": l.rms, "planeRms": l.plane_rms, "pairs": l.pairs, "iterations": l.iterations, "stopped": l.stopped, "when": "@now" })).collect::<Vec<_>>())),
            other => panic!("unknown step {other}"),
        };
        let mut exp = st.clone();
        exp.as_object_mut().unwrap().remove("name");
        same(name, &exp, &got);
    }
    let mut p = s.to_project(now);
    for l in p["log"].as_array_mut().unwrap() {
        l["when"] = json!("@now");
    }
    same("project", &o["session"]["project"], &p);
    let reg: Vec<J> = s.registered().iter().map(|(n, c, m)| json!({ "name": n, "n": c.n, "M": m })).collect();
    same("registered", &o["session"]["registered"], &json!(reg));
}

#[test]
fn project_check_and_apply() {
    let o: J = serde_json::from_str(ORACLE).unwrap();
    for (name, c) in o["project"].as_object().unwrap() {
        same(name, &c["r"], &res(Session::check_project(&c["in"]), |p| project_json(&p)));
    }
    let mut s2 = Session::new(400.0);
    for sc in o["apply"]["scans"].as_array().unwrap() {
        let a = sc.as_array().unwrap();
        let _ = s2.add_scan(a[0].as_str().unwrap(), f(&a[1]), a[2].as_str().unwrap(), ScanCloud::default());
    }
    let checked = Session::check_project(&o["project"]["ok"]["in"]).unwrap();
    let r = s2.apply_project(&checked);
    same(
        "apply",
        &o["apply"]["r"],
        &res(
            r,
            |(matched, missing)| json!({ "matched": matched, "missing": missing, "m": s2.scans.iter().map(|s| s.m).collect::<Vec<_>>(), "pairs": s2.scans.iter().map(|s| s.pairs.len()).collect::<Vec<_>>() }),
        ),
    );
    same("loose", &o["apply"]["loose"], &res(Session::check_project(&o["project"]["looseMatrix"]["in"]), |p| project_json(&p)));
}
