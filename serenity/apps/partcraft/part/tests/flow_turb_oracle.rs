//! flow-turb.js (0.17.0) against the JS: `node tests/oracle_js/flow_turb.mjs <partcraft-0.17.0>/app > tests/data/flow_turb_oracle.json`.
//! Spalding's law and its inverse, the friction velocity, and the model attached to small lattices (channels with and without
//! feedback / reference point, a sphere with known wall normals, an inflow / outflow duct with and without a per-cell inflow
//! profile) and stepped; the lattice, ν̃, ν_t, the wall cells' u_τ, y⁺ and slip, the links' terms and the wall statistics are
//! compared as digests (length, sums, ends) to 1e-9.

mod p1common;

use cc_part::flow as FL;
use cc_part::flow_turb as FT;
use cc_part::jv;
use p1common::{report, same};
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/flow_turb_oracle.json");

fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        Value::Null => f64::NAN,
        o => o.as_f64().unwrap_or(f64::NAN),
    }
}
fn digest(a: &[f64]) -> Value {
    let keep = 6;
    let (mut s, mut w, mut q, mut nan) = (0.0f64, 0.0f64, 0.0f64, 0usize);
    for (i, x) in a.iter().enumerate() {
        if x.is_nan() {
            nan += 1;
            continue;
        }
        s += x;
        w += x * (1 + (i % 13)) as f64;
        q += x * x;
    }
    let head: Vec<Value> = a.iter().take(keep).map(|x| jv::num(*x)).collect();
    let tail: Vec<Value> = a[a.len().saturating_sub(keep)..].iter().map(|x| jv::num(*x)).collect();
    jv::obj(vec![
        ("n", jv::unum(a.len())),
        ("nan", jv::unum(nan)),
        ("sum", jv::num(s)),
        ("wsum", jv::num(w)),
        ("sq", jv::num(q)),
        ("head", Value::Array(head)),
        ("tail", Value::Array(tail)),
    ])
}
fn dig<T: Copy + Into<f64>>(a: &[T]) -> Value {
    digest(&a.iter().map(|x| (*x).into()).collect::<Vec<f64>>())
}

fn group_of(v: &Value) -> Option<FL::Group> {
    if v.is_null() {
        return None;
    }
    let ty = match jv::s(v, "type") {
        "velocity" => FL::GroupType::Velocity,
        "pressure" => FL::GroupType::Pressure,
        "slip" => FL::GroupType::Slip,
        _ => FL::GroupType::Wall,
    };
    Some(FL::Group {
        ty,
        u: v.get("u").map(|u| {
            let a = nums(Some(u));
            [a[0], a[1], a[2]]
        }),
        rho: jv::n(v, "rho"),
        axis: v.get("axis").and_then(Value::as_f64).map(|x| x as usize),
        force: jv::truthy(v.get("force")),
    })
}

fn state_of(sc: &Value) -> FL::State {
    let d = &sc["dom"];
    let mut walls: HashMap<(usize, usize), FL::WallHit> = HashMap::new();
    if let Some(Value::Object(m)) = d.get("walls") {
        for (k, h) in m {
            let Some((c, i)) = k.split_once(':') else { continue };
            let n = h.get("n").map(|n| nums(Some(n))).filter(|a| a.len() == 3).map(|a| [a[0], a[1], a[2]]);
            walls.insert(
                (c.parse().unwrap_or(0), i.parse().unwrap_or(0)),
                FL::WallHit {
                    g: h.get("g").and_then(Value::as_f64),
                    q: h.get("q").and_then(Value::as_f64),
                    d: h.get("d").and_then(Value::as_f64),
                    n,
                },
            );
        }
    }
    let per = jv::arr(d.get("periodic"));
    let wf = |c: usize, i: usize| walls.get(&(c, i)).copied();
    let dom = FL::Domain {
        nx: jv::n(d, "nx") as usize,
        ny: jv::n(d, "ny") as usize,
        nz: jv::n(d, "nz") as usize,
        kind: nums(d.get("kind")).iter().map(|x| *x as i32).collect(),
        periodic: [0, 1, 2].map(|i| per.get(i).and_then(Value::as_bool).unwrap_or(false)),
        groups: jv::arr(d.get("groups")).iter().map(group_of).collect(),
        wall_group: if walls.is_empty() { None } else { Some(&wf) },
        profile: None,
    };
    let lat = FL::build_lattice(&dom).expect("lattice");
    let st = &sc["st"];
    let mut o = FL::StateOpts::new(jv::n(st, "tau"));
    if let Some(u) = st.get("u0") {
        let a = nums(Some(u));
        o.u0 = [a[0], a[1], a[2]];
    }
    if let Some(f) = st.get("force") {
        let a = nums(Some(f));
        o.force = Some([a[0], a[1], a[2]]);
    }
    o.eddy = jv::truthy(st.get("eddy"));
    if let Some(s) = st.get("smagorinsky").and_then(Value::as_f64) {
        o.smagorinsky = s;
    }
    FL::make_state(&lat, &o).expect("state")
}

fn snap(s: &FL::State, t: &FT::Sa) -> Value {
    let nut = s.nut.clone().unwrap_or_default();
    jv::obj(vec![
        ("step", jv::unum(s.step)),
        ("updates", jv::unum(t.updates)),
        ("dt", jv::num(t.dt)),
        ("nt", digest(&t.nt)),
        ("ntNew", digest(&t.nt_new)),
        ("nut", digest(&nut)),
        ("nueff", s.nueff.as_ref().map_or(Value::Null, |v| digest(v))),
        ("ux", digest(&s.ux)),
        ("uy", digest(&s.uy)),
        ("uz", digest(&s.uz)),
        ("rho", digest(&s.rho)),
        ("utau", digest(&t.wall.utau)),
        ("yplus", digest(&t.wall.yplus)),
        ("us", digest(&t.wall.us)),
        ("uw", digest(&t.wall.uw)),
        ("linA", digest(&s.lin.a)),
        ("wallStress", s.wall_stress.as_ref().map_or(Value::Null, |v| digest(v))),
    ])
}

#[test]
fn model_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    for sc in root["scenarios"].as_array().expect("scenarios") {
        let name = sc["name"].as_str().unwrap_or("?");
        let mut s = state_of(sc);
        let sa = &sc["sa"];
        let mut o = FT::SaOpts::new(jv::n(sa, "nu"));
        o.nu_in = sa.get("nuIn").and_then(Value::as_f64);
        o.nt0 = sa.get("nt0").and_then(Value::as_f64);
        if let Some(e) = sa.get("every").and_then(Value::as_f64) {
            o.every = e as usize;
        }
        if let Some(r) = sa.get("relax").and_then(Value::as_f64) {
            o.relax = r;
        }
        if let Some(f) = sa.get("feedback").and_then(Value::as_bool) {
            o.feedback = f;
        }
        o.reference = sa.get("ref").and_then(Value::as_bool).unwrap_or(false);
        if !sc["inflow"].is_null() {
            o.inflow = Some(nums(sc.get("inflow")));
        }
        let mut t = FT::attach_sa(&mut s, &o).expect("attach");
        // after attaching
        let w = &t.wall;
        let init = jv::obj(vec![
            ("nb6", dig(&t.nb6)),
            ("wallOf", dig(&t.wall_of)),
            ("dist", digest(&t.dist)),
            (
                "wall",
                jv::obj(vec![
                    ("cell", dig(&w.cell)),
                    ("n", digest(&w.n)),
                    ("d", digest(&w.d)),
                    ("part", dig(&w.part)),
                    ("start", dig(&w.start)),
                    ("lin", dig(&w.lin)),
                    ("c", dig(&w.c)),
                    ("fac", digest(&w.fac)),
                    ("refIdx", dig(&w.ref_idx)),
                    ("refW", digest(&w.ref_w)),
                ]),
            ),
            ("snap", snap(&s, &t)),
            ("wallSlot", s.wall_slot.as_ref().map_or(Value::Null, |v| dig(v))),
            ("dt0", jv::num(t.dt)),
        ]);
        let want = &sc["init"];
        let mut want_init = want.clone();
        let want_snap = jv::obj(vec![]);
        let _ = want_snap;
        // the JS saved the snapshot's fields beside the lattice's; gather them under "snap"
        if let Value::Object(m) = &mut want_init {
            let mut sn = jv::Obj::new();
            for k in [
                "step",
                "updates",
                "dt",
                "nt",
                "ntNew",
                "nut",
                "nueff",
                "ux",
                "uy",
                "uz",
                "rho",
                "utau",
                "yplus",
                "us",
                "uw",
                "linA",
                "wallStress",
            ] {
                if let Some(v) = m.remove(k) {
                    sn.insert(k.to_string(), v);
                }
            }
            m.insert("snap".to_string(), Value::Object(sn));
        }
        same(&want_init, &init, &format!("{name} init"), &mut bad);
        let mut at = 0;
        for shot in sc["shots"].as_array().expect("shots") {
            let target = shot["at"].as_u64().unwrap_or(0) as usize;
            while at < target {
                FT::step_turb(&mut s, &mut t);
                at += 1;
            }
            let mut want_shot = shot.clone();
            if let Value::Object(m) = &mut want_shot {
                m.remove("at");
            }
            same(&want_shot, &snap(&s, &t), &format!("{name} step {target}"), &mut bad);
        }
        match (FT::wall_stats(&t), sc["stats"].is_null()) {
            (None, true) => {}
            (Some(g), false) => {
                let got = json!({"cells": g.cells, "min": jv::num(g.min), "max": jv::num(g.max), "mean": jv::num(g.mean), "p05": jv::num(g.p05), "p50": jv::num(g.p50), "p95": jv::num(g.p95), "below": jv::num(g.below), "above": jv::num(g.above)});
                same(&sc["stats"], &got, &format!("{name} wallStats"), &mut bad);
            }
            _ => bad.push(format!("{name}: wallStats presence")),
        }
        same(&sc["force"], &jv::nums(&FT::wall_force_correction(&t, &s)), &format!("{name} wallForceCorrection"), &mut bad);
    }
    report("flow-turb scenarios", &bad);
}

#[test]
fn laws_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    assert_eq!(
        root["noEddy"].as_str(),
        FL::make_state(&FL::build_lattice(&tiny()).expect("lat"), &FL::StateOpts::new(0.6))
            .ok()
            .and_then(|mut s| FT::attach_sa(&mut s, &FT::SaOpts::new(2e-4)).err())
            .as_deref()
    );
    for r in root["spald"].as_array().expect("spald") {
        let u = num(&r["u"]);
        let got = json!({"u": jv::num(u), "s": jv::num(FT::spalding(u)), "d": jv::num(FT::d_spalding(u)), "fv": jv::num(FT::fv1(u))});
        same(r, &got, &format!("spalding {u}"), &mut bad);
    }
    for r in root["upl"].as_array().expect("upl") {
        let y = num(&r["y"]);
        same(r, &json!({"y": jv::num(y), "u": jv::num(FT::u_plus(y))}), &format!("uPlus {y}"), &mut bad);
    }
    for r in root["fric"].as_array().expect("fric") {
        let a = nums(r.get("args"));
        let guess = if a[3].is_nan() { 0.0 } else { a[3] };
        same(&r["v"], &jv::num(FT::friction_velocity(a[0], a[1], a[2], guess)), &format!("frictionVelocity {a:?}"), &mut bad);
    }
    for r in root["mm"].as_array().expect("mm") {
        same(&r["v"], &jv::num(FT::minmod(num(&r["a"]), num(&r["b"]))), &format!("minmod {} {}", r["a"], r["b"]), &mut bad);
    }
    let a = [1.0, 4.0, 9.0, 16.0, 25.0];
    for r in root["gr"].as_array().expect("gr") {
        let (n, p, m) = (r["n"].as_u64().unwrap_or(0) as usize, r["p"].as_i64().unwrap_or(0) as i32, r["m"].as_i64().unwrap_or(0) as i32);
        same(&r["v"], &jv::num(FT::grad(&a, n, p, m)), &format!("grad {n} {p} {m}"), &mut bad);
    }
    let c = FT::sa_const();
    let k = &root["consts"];
    for (n, v) in [
        ("cb1", c.cb1),
        ("sigma", c.sigma),
        ("cb2", c.cb2),
        ("kappa", c.kappa),
        ("cw2", c.cw2),
        ("cw3", c.cw3),
        ("cv1", c.cv1),
        ("cv2", c.cv2),
        ("cv3", c.cv3),
        ("cw1", c.cw1),
    ] {
        same(&k["SA"][n], &jv::num(v), &format!("SA.{n}"), &mut bad);
    }
    same(&k["WALL_LAW"], &json!({"kappa": FT::KAPPA, "B": FT::WALL_B}), "WALL_LAW", &mut bad);
    same(&k["YPLUS_RANGE"], &jv::nums(&FT::YPLUS_RANGE), "YPLUS_RANGE", &mut bad);
    same(&k["STABILIZER"], &jv::num(FT::STABILIZER), "STABILIZER", &mut bad);
    report("flow-turb laws", &bad);
}

fn tiny() -> FL::Domain<'static> {
    FL::Domain { nx: 4, ny: 4, nz: 3, kind: vec![0; 48], periodic: [true, true, true], groups: vec![None], wall_group: None, profile: None }
}
