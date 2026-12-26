//! gear-math.js against the JS: `tests/gear_math_oracle.mjs` ran the 0.16.0 module under node (a copy with its private
//! functions exported) and saved what it answered (`tests/data/gear_math_oracle.json`); every case is replayed here and
//! compared, numbers at 1e-9 (relative). Long polygons are compared by the summary the oracle saved. A JS throw is an `Err`.

use cc_part::gear_math as g;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/gear_math_oracle.json");

fn close(a: &Value, b: &Value, ordered: bool, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, ordered, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let kx: Vec<&String> = x.keys().collect();
            let ky: Vec<&String> = y.keys().collect();
            let mut sx = kx.clone();
            let mut sy = ky.clone();
            sx.sort();
            sy.sort();
            // a number the JS leaves `undefined` (its key is then missing) is NaN here
            let only_a: Vec<&&String> = sx.iter().filter(|k| !sy.contains(k)).collect();
            let only_b: Vec<&&String> = sy.iter().filter(|k| !sx.contains(k)).collect();
            let nan_only = only_a.iter().all(|k| x.get(k.as_str()).and_then(Value::as_str) == Some("$NaN"));
            if !only_b.is_empty() || !nan_only {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            if ordered && kx != ky {
                bad.push(format!("{path}: key order {kx:?} != {ky:?}"));
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, ordered, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

fn dec(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "$Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "$-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec(x))).collect())
        }
        _ => v.clone(),
    }
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn pt(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [a.first().and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN), a.get(1).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN)]
}
fn poly(v: Option<&Value>) -> Vec<[f64; 2]> {
    jv::arr(v).iter().map(|p| pt(Some(p))).collect()
}
fn prob(p: Option<cc_part::hardware::Problem>) -> Value {
    p.map_or(Value::Null, |p| p.to_json())
}
fn sum(p: &[[f64; 2]]) -> Value {
    let mut o = jv::obj(vec![
        ("n", jv::unum(p.len())),
        ("area", jv::num(g::area(p))),
        ("sx", jv::num(p.iter().fold(0.0, |s, q| s + q[0]))),
        ("sy", jv::num(p.iter().fold(0.0, |s, q| s + q[1]))),
        ("sxx", jv::num(p.iter().enumerate().fold(0.0, |s, (i, q)| s + q[0] * (i % 7) as f64))),
    ]);
    if let (Some(f), Some(m), Some(l)) = (p.first(), p.get(p.len() >> 1), p.last()) {
        jv::set(&mut o, "first", jv::pt2(*f));
        jv::set(&mut o, "mid", jv::pt2(*m));
        jv::set(&mut o, "last", jv::pt2(*l));
    }
    o
}
fn sum_segs(s: Option<Vec<Value>>) -> Value {
    match s {
        None => Value::Null,
        Some(v) => Value::Array(
            v.iter()
                .map(|x| {
                    let get = |k: &str| x.get(k).cloned().unwrap_or(Value::Null);
                    Value::Array(vec![get("type"), get("id"), get("a"), get("b"), get("c"), get("mid"), get("r")])
                })
                .collect(),
        ),
    }
}
fn flank_json(f: &g::Flank, with_rho: bool) -> Value {
    let mut o = jv::obj(vec![
        ("plus", Value::Array(f.plus.iter().map(|p| jv::pt2(*p)).collect())),
        ("phiC", jv::num(f.phi_c)),
        ("tipR", jv::num(f.tip_r)),
        ("pointed", Value::Bool(f.pointed)),
    ]);
    if with_rho {
        jv::set(&mut o, "rho", jv::num(f.rho));
    }
    o
}
fn face_json(d: &g::FaceDims) -> Value {
    jv::obj(vec![
        ("n", jv::num(d.n)),
        ("phi", jv::num(d.phi)),
        ("kr", jv::num(d.kr)),
        ("shift", jv::num(d.shift)),
        ("Ro", jv::num(d.ro)),
        ("Ri", jv::num(d.ri)),
        ("Rb", jv::num(d.rb)),
        ("B", jv::num(d.b)),
        ("tanH", jv::num(d.tan_h)),
        ("ca", jv::num(d.ca)),
        ("fa", jv::num(d.fa)),
        ("da", jv::num(d.da)),
        ("q", jv::num(d.q)),
        ("eta", jv::num(d.eta)),
        ("Wb", jv::num(d.wb)),
        ("hc", jv::num(d.hc)),
        ("wt", jv::num(d.wt)),
        ("A", jv::num(d.a)),
        ("cut", Value::Bool(d.cut)),
        ("hOut", jv::num(d.h_out)),
        ("hIn", jv::num(d.h_in)),
        ("step", jv::num(d.step)),
        ("pitchOut", jv::num(d.pitch_out)),
        ("pitchIn", jv::num(d.pitch_in)),
        ("zTop", jv::num(d.z_top)),
        ("stack", jv::num(d.stack)),
    ])
}
fn worm_json(d: &g::WormDims) -> Value {
    jv::obj(vec![
        ("m", jv::num(d.m)),
        ("z1", jv::num(d.z1)),
        ("dw", jv::num(d.dw)),
        ("rp", jv::num(d.rp)),
        ("ha", jv::num(d.ha)),
        ("hf", jv::num(d.hf)),
        ("ra", jv::num(d.ra)),
        ("rf", jv::num(d.rf)),
        ("alpha", jv::num(d.alpha)),
        ("tan", jv::num(d.tan)),
        ("L", jv::num(d.l)),
        ("gamma", jv::num(d.gamma)),
        ("s", jv::num(d.s)),
    ])
}
fn bevel_json(b: &g::BevelDims) -> Value {
    jv::obj(vec![
        ("m", jv::num(b.m)),
        ("z", jv::num(b.z)),
        ("z2", jv::num(b.z2)),
        ("sigma", jv::num(b.sigma)),
        ("delta", jv::num(b.delta)),
        ("delta2", jv::num(b.delta2)),
        ("cd", jv::num(b.cd)),
        ("sd", jv::num(b.sd)),
        ("R", jv::num(b.r)),
        ("Fmax", jv::num(b.f_max)),
        ("F", jv::num(b.f)),
        ("clamped", Value::Bool(b.clamped)),
        ("H", jv::num(b.h)),
        ("zP", jv::num(b.z_p)),
        ("scaleTop", jv::num(b.scale_top)),
        ("rp", jv::num(b.rp)),
        ("zv", jv::num(b.zv)),
        ("vd", b.vd.to_json()),
        ("od", jv::num(b.od)),
        ("zP2", jv::num(b.z_p2)),
    ])
}
fn ratchet_json(q: &g::Ratchet) -> Value {
    jv::obj(vec![
        ("Ro", jv::num(q.ro)),
        ("n", jv::num(q.n)),
        ("h", jv::num(q.h)),
        ("g", jv::num(q.g)),
        ("land", jv::num(q.land)),
        ("r", jv::num(q.r)),
    ])
}
fn res<T>(r: Result<T, &'static str>) -> Result<T, String> {
    r.map_err(String::from)
}
fn mat(v: Option<&Value>) -> g::Mat {
    let a = jv::arr(v);
    let mut m = [0.0; 16];
    for (i, x) in m.iter_mut().enumerate() {
        *x = a.get(i).and_then(|y| jv::as_num(Some(y))).unwrap_or(f64::NAN);
    }
    m
}

fn answer(c: &Value, variants: &[Value]) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    // the feature: a saved variant, or the `p` of the case, or the input itself
    let p: Value = match i.get("v").and_then(Value::as_u64) {
        Some(k) => variants.get(k as usize).map(dec).unwrap_or(Value::Null),
        None => i.get("p").cloned().unwrap_or_else(|| i.clone()),
    };
    let p = &p;
    let nf = |k: &str| n(&i, k);
    let nfu = |k: &str, d: usize| {
        let v = nf(k);
        if v.is_nan() { d } else { v as usize }
    };
    Ok(match f {
        "gearProblem" => prob(g::gear_problem(p)),
        "gearDims" => g::gear_dims(p).to_json(),
        "boreProblem" => prob(g::bore_problem(p, nf("wallR"))),
        "boreHole" => {
            let h = g::bore_hole(p);
            jv::obj(vec![("shape", Value::String(h.shape.into())), ("r", jv::num(h.r)), ("xf", h.xf.map_or(Value::Null, jv::num))])
        }
        "boreShapeOf" => Value::String(g::bore_shape_of(p).into()),
        "splineCount" => jv::num(g::spline_count(p)),
        "splineRootOf" => jv::num(g::spline_root_of(p)),
        "splineStar" => {
            let mut q = p.clone();
            if jv::nullish(q.get("bore")) {
                jv::set(&mut q, "bore", jv::num(8.0));
            }
            Value::Array(g::spline_star(&q).into_iter().map(|a| jv::nums(&a)).collect())
        }
        "boreLoop" => Value::Array(g::bore_loop(p, nf("res")).into_iter().map(|a| jv::nums(&a)).collect()),
        "boreSegs" => sum_segs(g::bore_segs(p)),
        "ratchetProblem" => prob(g::ratchet_problem(p)),
        "ratchetNums" => ratchet_json(&g::ratchet_nums(p)),
        "faceProblem" => prob(g::face_problem(p)),
        "faceDims" => face_json(&g::face_dims(p)),
        "wormDims" => worm_json(&g::worm_dims(p)),
        "wormProblem" => prob(g::worm_problem(p)),
        "wheelProblem" => prob(g::wheel_problem(p)),
        "wheelSpec" => g::wheel_spec(p),
        "bevelDims" => bevel_json(&g::bevel_dims(p)),
        "bevelProblem" => prob(g::bevel_problem(p)),
        "crownProblem" => prob(g::crown_problem(p)),
        "crownAsFace" => g::crown_as_face(p),
        "undercutLimit" => jv::num(g::undercut_limit(n(&jv::obj(vec![("x", i.clone())]), "x"))),
        "inv" => jv::num(g::inv(n(&jv::obj(vec![("x", i.clone())]), "x"))),
        "halfAngle" => jv::num(g::half_angle(&g::gear_dims(p), nf("r"))),
        "pointRadius" => jv::num(g::point_radius(&g::gear_dims(p), nf("hi"))),
        "twistOf" => jv::num(g::twist_of(&g::gear_dims(p), nf("w"), nf("h"))),
        "plusSide" => flank_json(&res(g::plus_side(&g::gear_dims(p), nfu("nF", 4)))?, true),
        "cycFlank" => match g::cyc_flank(&g::gear_dims(p), nfu("nF", 4)) {
            Ok(fl) => flank_json(&fl, false),
            Err(w) => jv::obj(vec![("bad", Value::String(w.into()))]),
        },
        "outline" => {
            let o = res(g::outline(&g::gear_dims(p), nfu("n", 4), None))?;
            if jv::is_true(i.get("full")) { Value::Array(o.into_iter().map(jv::pt2).collect()) } else { sum(&o) }
        }
        "outlineInfo" => {
            let (pointed, rho, tip) = res(g::outline_info(&g::gear_dims(p)))?;
            jv::obj(vec![("pointed", Value::Bool(pointed)), ("rho", jv::num(rho)), ("tipR", jv::num(tip))])
        }
        "areaClosed" => jv::num(g::area_closed(&g::gear_dims(p))),
        "gearReadout" => res(g::gear_readout(p, nf("mt")))?,
        "ringOutline" => {
            let r = res(g::ring_outline(p, nfu("n", 4), nf("seg")))?;
            let outer = if nf("seg") == 10.0 { Value::Array(r.outer.iter().map(|q| jv::pt2(*q)).collect()) } else { sum(&r.outer) };
            let mut o = jv::obj(vec![("outer", outer), ("hole", sum(&r.hole)), ("Ro", jv::num(r.ro))]);
            if nf("seg") != 10.0 {
                jv::set(&mut o, "d", r.d.to_json());
            }
            o
        }
        "rackCyc" => {
            let r = g::rack_cyc(p);
            jv::obj(vec![
                ("rc", jv::num(r.rc)),
                ("ta", jv::num(r.ta)),
                ("tf", jv::num(r.tf)),
                ("bad", r.bad.map_or(Value::Null, |b| Value::String(b.into()))),
            ])
        }
        "rackOutline" => {
            let r = g::rack_outline(p);
            jv::obj(vec![
                ("poly", sum(&r.poly)),
                ("length", jv::num(r.length)),
                ("tipY", jv::num(r.tip_y)),
                ("rootY", jv::num(r.root_y)),
                ("baseY", jv::num(r.base_y)),
            ])
        }
        "rackArea" => jv::num(g::rack_area(p)),
        "area" => jv::num(g::area(&poly(Some(&i)))),
        "bevelOutline" => sum(&res(g::bevel_outline(p, nfu("nF", 4)))?),
        "bevelReadout" => res(g::bevel_readout(p))?,
        "bevelRootR" => jv::num(g::bevel_root_r(&g::bevel_dims(p))),
        "bevelMap" => {
            let b = g::bevel_dims(p);
            let m = g::bevel_map(&b);
            Value::Array(vec![jv::pt2(m(b.vd.rp, 0.01)), jv::pt2(m(b.vd.ra, 0.05)), jv::pt2(m(b.vd.rf, 0.0))])
        }
        "crownReadout" => g::crown_readout(p),
        "wormOutline" => sum(&g::worm_outline(p, nfu("nF", 6))),
        "wormReadout" => g::worm_readout(p),
        "wormEta" => jv::num(g::worm_eta(&g::worm_dims(p), nf("r"))),
        "wheelDims" => {
            let w = g::wheel_dims(p);
            let th = w.throat.map_or(Value::Null, |t| {
                jv::obj(vec![("T", jv::num(t.t)), ("a", jv::num(t.a)), ("edge", jv::num(t.edge)), ("mid", jv::num(t.mid))])
            });
            jv::obj(vec![("spec", w.spec), ("d", w.d.to_json()), ("w", worm_json(&w.w)), ("a", jv::num(w.a)), ("throat", th)])
        }
        "kindReadout" => res(g::kind_readout(p))?.unwrap_or(Value::Null),
        "matRigidInv" => jv::nums(&g::mat_rigid_inv(&mat(Some(&i)))),
        "matMul" => jv::nums(&g::mat_mul(&mat(i.get("a")), &mat(i.get("b")))),
        "matRotZ" => jv::nums(&g::mat_rot_z(n(&jv::obj(vec![("x", i.clone())]), "x"))),
        "matTransZ" => jv::nums(&g::mat_trans_z(n(&jv::obj(vec![("x", i.clone())]), "x"))),
        "pairPlan" => g::pair_plan(&i).unwrap_or(Value::Null),
        "ratchetFillet" => g::ratchet_fillet(&g::ratchet_nums(p), nf("res")).map_or(Value::Null, jv::num),
        "ratchetTooth" => g::ratchet_tooth(&g::ratchet_nums(p), nf("r"), nf("res")).map_or(Value::Null, |t| sum(&t)),
        "ratchetOutline" => g::ratchet_outline(p, nf("res")).map_or(Value::Null, |t| sum(&t)),
        "ratchetSegs" => sum_segs(g::ratchet_segs(p)),
        "ratchetReadout" => g::ratchet_readout(p, nf("res")),
        "faceReadout" => g::face_readout(p),
        "faceProfile" => {
            let d = g::face_dims(p);
            let pr = res(g::face_profile(&d, nf("step")))?;
            let s: Vec<Value> = pr
                .iter()
                .enumerate()
                .filter(|(k, _)| k % 5 == 0)
                .map(|(_, x)| jv::nums(&[x.th, x.a.th, x.a.g, x.b.th, x.b.g, x.bt, x.j as f64, x.k as f64]))
                .collect();
            let last = pr.last().map_or(Value::Null, |x| jv::nums(&[x.th, x.bt]));
            jv::obj(vec![("n", jv::unum(pr.len())), ("s", Value::Array(s)), ("last", last)])
        }
        "faceZ" => {
            let d = g::face_dims(p);
            let pr = res(g::face_profile(&d, 0.3))?;
            let mut out = Vec::new();
            for (k, s) in pr.iter().enumerate() {
                if k % 7 == 0 {
                    for fr in [0.6, 1.0] {
                        out.push(jv::num(g::face_z(&d, d.ro * fr, s.th + 0.0001, s.a, s.b, s.bt)));
                    }
                }
            }
            Value::Array(out)
        }
        "faceHeightAt" => {
            let d = g::face_dims(p);
            jv::nums(&[g::face_height_at(&d, d.ri), g::face_height_at(&d, d.ro), g::face_height_at(&d, 0.0)])
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn gear_math_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    assert!(cases.len() > 10000, "oracle data missing: {} cases", cases.len());
    let variants: Vec<Value> = cases
        .iter()
        .find(|c| jv::s(c, "fn") == "variants")
        .and_then(|c| c.get("input"))
        .map(|v| jv::arr(Some(v)).to_vec())
        .unwrap_or_default();
    let mut bad: Vec<String> = Vec::new();
    let mut seen: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut agreed_errors = 0;
    for (idx, c) in cases.iter().enumerate() {
        let name = jv::s(c, "fn").to_string();
        if name == "variants" {
            continue;
        }
        *seen.entry(name.clone()).or_insert(0) += 1;
        let out = c.get("out").unwrap_or(&Value::Null);
        let mut local = Vec::new();
        match (out.get("ok"), out.get("error"), answer(c, &variants)) {
            (Some(want), _, Ok(got)) => close(&jv::canon_marks(&got), &dec_keep(want), false, &format!("#{idx} {name}"), &mut local),
            (None, Some(_), Err(_)) => agreed_errors += 1,
            (Some(_), _, Err(m)) => local.push(format!("#{idx} {name}: Rust refused ({m}), JS answered")),
            (None, Some(w), Ok(_)) => local.push(format!("#{idx} {name}: JS threw {w}, Rust answered")),
            (None, None, _) => local.push(format!("#{idx} {name}: no answer in the data")),
        }
        bad.extend(local);
    }
    for b in bad.iter().take(40) {
        eprintln!("BAD {b}");
    }
    assert!(bad.is_empty(), "{} mismatches; seen {seen:?}; {agreed_errors} agreed refusals", bad.len());
}
fn dec_keep(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec_keep(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec_keep(x))).collect())
        }
        _ => v.clone(),
    }
}
