//! JS-oracle tests for `cc_m3d::smlib_profile_solid` (kernel-smlib/profile-solid.js of the 0.17.0 tree, run under Node): the
//! module's helpers (`sizeOfTopo`, `edgesOfFace`, `put`, `chained`, `revolved`, `meridianAbout`, `extrudedAlong`, `extruded`,
//! `perpendicular`) on ten bodies, and `createProfileOps`' `offset`, `wall`, `thicken` and `read` run against a recording mock of
//! the engine's calls (the SMLib kernel itself is not in this tree): the expected value is the result AND the whole list of calls
//! the JavaScript made (curves handed to `revolve` / `extrude`, `facesDistance` points, face names, disposals), so the
//! sequence, the curves and the names must agree. Expected values are the Node output in
//! `data/smlib_profile_solid_oracle.json`, made with
//!   node oracle_profile.mjs > tests/data/smlib_profile_solid_oracle.json
//! (the script imports a copy of `profile-solid.js` with its private helpers exported). Floats to 1e-9.

mod smlib_support;

use cc_m3d::smlib_profile_solid::*;
use cc_m3d::smlib_profile2d::{C2, arc, line};
use cc_m3d::smlib_topo::*;
use serde_json::{Value, json};
use smlib_support::*;

const ORACLE: &str = include_str!("data/smlib_profile_solid_oracle.json");

fn c2j(c: &C2) -> Value {
    match *c {
        C2::L { a, b } => json!({ "t": "L", "a": a, "b": b }),
        C2::A { c, r, a0, sw } => json!({ "t": "A", "c": c, "r": r, "a0": a0, "sw": sw }),
    }
}
fn body_json(b: &Option<Body>) -> Value {
    match b {
        None => Value::Null,
        Some(b) => {
            let segs: Vec<Value> = b.segs().iter().map(|s| json!({ "c": c2j(&s.c), "faces": s.faces })).collect();
            match b {
                Body::Revolve { size, o, e1, z, .. } => json!({ "kind": "revolve", "segs": segs, "size": size, "o": o, "e1": e1, "z": z }),
                Body::Prism { size, caps, e1, e2, d, z0, z1, .. } => {
                    json!({ "kind": "prism", "segs": segs, "size": size, "caps": caps, "e1": e1, "e2": e2, "D": d, "z0": z0, "z1": z1 })
                }
            }
        }
    }
}
fn ok(x: Value) -> Value {
    json!({ "ok": x })
}

#[test]
fn helpers_match_javascript() {
    let o = parse(ORACLE);
    for h in o["helpers"].as_array().unwrap() {
        let name = h["name"].as_str().unwrap_or("?");
        let topo = Topo::from_json(&h["topo"]);
        let got_size = size_of_topo(&topo);
        assert_same(&format!("{name} sizeOfTopo"), &h["sizeOfTopo"]["ok"], &json!(got_size));
        let edges: Vec<Value> = topo.faces.iter().map(|f| json!(edges_of_face(f))).collect();
        assert_same(&format!("{name} edgesOfFace"), &h["edgesOfFace"], &Value::Array(edges));
        for sheet in [false, true] {
            let want_r = &h[format!("revolved{sheet}")];
            let want_e = &h[format!("extruded{sheet}")];
            // `read(t, sheet, false)` is the revolution alone; with the extrusion it is the first of the two that reads
            let rev = read(&topo, sheet, false);
            assert_same(&format!("{name} revolved {sheet}"), &want_r["ok"], &body_json(&rev));
            let both = read(&topo, sheet, true);
            let want_both = if want_r["ok"].is_null() { &want_e["ok"] } else { &want_r["ok"] };
            assert_same(&format!("{name} read {sheet}"), want_both, &body_json(&both));
        }
    }
}

#[test]
fn direct_calls_match_javascript() {
    let o = parse(ORACLE);
    let d = &o["direct"];
    let cyl = Topo::from_json(&o["helpers"][1]["topo"]);
    let bx = Topo::from_json(&o["helpers"][0]["topo"]);
    let unit_xy = unit([1.0, 1.0, 0.0]);
    assert_same("meridianRight", &d["meridianRight"], &body_json(&meridian_about(&cyl, false, [0.0; 3], [0.0, 0.0, 1.0])));
    assert_same("meridianWrong", &d["meridianWrong"], &body_json(&meridian_about(&cyl, false, [0.0; 3], [1.0, 0.0, 0.0])));
    assert_same("meridianOff", &d["meridianOff"], &body_json(&meridian_about(&cyl, false, [0.5, 0.0, 0.0], [0.0, 0.0, 1.0])));
    assert_same("prismRight", &d["prismRight"], &body_json(&extruded_along(&bx, [0.0, 0.0, 1.0], false)));
    assert_same("prismWrong", &d["prismWrong"], &body_json(&extruded_along(&bx, unit_xy, false)));
    assert_same("prismCyl", &d["prismCyl"], &body_json(&extruded_along(&cyl, [0.0, 0.0, 1.0], false)));
    let perps: Vec<V3> =
        [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.7, 0.7, 0.0], [0.0, 1.0, 0.0]].iter().map(|a| perpendicular_to(*a)).collect();
    assert_same("perpendicular", &d["perpendicular"], &json!(perps));
    let pars: Vec<bool> = [([1.0, 0.0, 0.0], [2.0, 0.0, 0.0]), ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), ([1.0, 0.0, 0.0], [1.0, 1e-10, 0.0])]
        .iter()
        .map(|(a, b)| parallel(*a, *b))
        .collect();
    assert_eq!(d["parallel"], json!(pars));
}

// ---------------------------------------------------------------------------------------------- the mock engine

fn dist_to(s: &Surf, p: V3) -> f64 {
    match s.kind {
        SKind::Plane => dot(sub(p, s.o), unit(s.n.unwrap_or([f64::NAN; 3]))).abs(),
        SKind::Sphere => (len(sub(p, s.o)) - s.r).abs(),
        _ => {
            let z = unit(s.z);
            let q = sub(p, s.o);
            let h = dot(q, z);
            let r = len(sub(q, mul(z, h)));
            match s.kind {
                SKind::Cylinder => (r - s.r).abs(),
                SKind::Torus => ((r - s.big_r).hypot(h) - s.r).abs(),
                _ => (r * s.a.cos() - h * s.a.sin()).abs(),
            }
        }
    }
}

struct Mock {
    source: Topo,
    result: Topo,
    next: usize,
    log: Vec<Value>,
    fail: Option<(String, usize)>,
    counts: std::collections::HashMap<String, usize>,
}

impl Mock {
    fn trap(&mut self, name: &str) -> Result<(), KernelError> {
        let n = self.counts.entry(name.to_string()).or_insert(0);
        *n += 1;
        match &self.fail {
            Some((on, at)) if on == name && at == n => Err(KernelError::new("boom", Value::Null)),
            _ => Ok(()),
        }
    }
    fn make(&mut self) -> Handle {
        self.next += 1;
        self.next - 1
    }
}

fn curves_json(c: &[ProfCurve]) -> Value {
    Value::Array(c.iter().map(ProfCurve::to_json).collect())
}

impl ProfileEngine for Mock {
    fn topology(&mut self, h: Handle) -> Result<Topo, KernelError> {
        self.trap("topology")?;
        self.log.push(json!(["topology", h]));
        Ok(if h == 1 { self.source.clone() } else { self.result.clone() })
    }
    fn revolve(&mut self, profile: Vec<ProfCurve>, base: V3, axis: V3, angle: f64, tag: &str) -> Result<Handle, KernelError> {
        self.trap("revolve")?;
        self.log.push(json!(["revolve", curves_json(&profile), base, axis, angle, tag]));
        Ok(self.make())
    }
    fn extrude(&mut self, profile: Vec<ProfCurve>, direction: V3, distance: f64, tag: &str) -> Result<Handle, KernelError> {
        self.trap("extrude")?;
        self.log.push(json!(["extrude", curves_json(&profile), direction, distance, tag]));
        Ok(self.make())
    }
    fn boolean(&mut self, a: Handle, b: Handle, op: u8) -> Result<Handle, KernelError> {
        self.trap("boolean")?;
        self.log.push(json!(["boolean", a, b, op]));
        Ok(self.make())
    }
    fn dispose(&mut self, h: Handle) -> Result<(), KernelError> {
        self.trap("dispose")?;
        self.log.push(json!(["dispose", h]));
        Ok(())
    }
    fn faces_distance(&mut self, h: Handle, faces: &[usize], pts: &[V3]) -> Result<Vec<Vec<f64>>, KernelError> {
        self.trap("facesDistance")?;
        let flat: Vec<f64> = pts.iter().flatten().copied().collect();
        self.log.push(json!(["facesDistance", h, faces, flat]));
        Ok(pts.iter().map(|p| faces.iter().map(|f| dist_to(&self.source.faces[*f].s, *p)).collect()).collect())
    }
    fn set_face_name(&mut self, h: Handle, face: usize, name: &str) -> Result<(), KernelError> {
        self.trap("setFaceName")?;
        self.log.push(json!(["setFaceName", h, face, name]));
        Ok(())
    }
    fn fillet(&mut self, h: Handle, edges: &[usize], radius: f64, mode: i32, tag: &str) -> Result<Handle, KernelError> {
        self.trap("fillet")?;
        self.log.push(json!(["fillet", h, edges, radius, mode, tag]));
        Ok(self.make())
    }
    fn curve_list(&mut self, list: Vec<ProfCurve>, arg: &str) -> Result<Vec<ProfCurve>, KernelError> {
        self.log.push(json!(["curveList", arg, list.len()]));
        Ok(list)
    }
}

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}

#[test]
fn operations_match_javascript_call_for_call() {
    let o = parse(ORACLE);
    let mut counts = std::collections::HashMap::new();
    for s in o["scenarios"].as_array().unwrap() {
        let name = s["name"].as_str().unwrap_or("?");
        let op = s["op"].as_str().unwrap_or("");
        let topo = Topo::from_json(&s["topo"]);
        let mut m = Mock {
            source: topo.clone(),
            result: Topo::from_json(&s["result"]),
            next: 100,
            log: Vec::new(),
            fail: s["fail"].as_object().map(|f| (f["on"].as_str().unwrap_or("").to_string(), f["at"].as_u64().unwrap_or(0) as usize)),
            counts: Default::default(),
        };
        let a = &s["args"];
        let r: Result<Value, KernelError> = match op {
            "read" => Ok(ok(body_json(&read(&topo, a["sheet"].as_bool().unwrap_or(false), a["prism"].as_bool().unwrap_or(true))))),
            "offset" => ProfileOps::new(&mut m)
                .offset(1, &topo, a["d"].as_f64().unwrap_or(f64::NAN), a["sharp"].as_bool().unwrap_or(false), "tg")
                .map(|h| ok(json!(h))),
            "wall" => {
                let thick = nums(&a["thick"]);
                let open: Vec<usize> = nums(&a["open"]).iter().map(|x| *x as usize).collect();
                let f = move |i: usize| thick.get(i).copied().unwrap_or(f64::NAN);
                ProfileOps::new(&mut m).wall(1, &topo, &open, &f, a["inward"].as_bool().unwrap_or(false), "tg").map(|h| ok(json!(h)))
            }
            "thicken" => {
                let normals = a["normals"].clone();
                let mut nf = move |_k: &mut Mock, i: usize| -> Result<Option<(V3, V3)>, KernelError> {
                    Ok(normals.get(i.to_string()).map(|n| (jv3(&n["p"]), jv3(&n["n"]))))
                };
                ProfileOps::new(&mut m)
                    .thicken(
                        1,
                        &topo,
                        a["thickness"].as_f64().unwrap_or(f64::NAN),
                        a["both"].as_bool().unwrap_or(false),
                        a["round"].as_bool().unwrap_or(false),
                        "tg",
                        &mut nf,
                    )
                    .map(|h| ok(json!(h)))
            }
            _ => panic!("unknown op {op}"),
        };
        let got = match r {
            Ok(v) => v,
            Err(e) => json!({ "err": e.code }),
        };
        assert_same(&format!("{name}: result"), &s["r"], &got);
        assert_same(&format!("{name}: calls"), &s["log"], &Value::Array(m.log.clone()));
        *counts.entry(got["ok"].is_number()).or_insert(0) += 1;
    }
    // some scenarios made a solid, some were refused
    assert!(counts.get(&true).copied().unwrap_or(0) >= 30 && counts.get(&false).copied().unwrap_or(0) >= 10);
}

#[test]
fn put_and_chained_match_javascript() {
    let o = parse(ORACLE);
    let mut segs: Vec<Seg> = Vec::new();
    let tol = 1e-7;
    put(&mut segs, line([0.0, 0.0], [1.0, 0.0]), 0, tol);
    put(&mut segs, line([1.0, 0.0], [0.0, 0.0]), 1, tol);
    put(&mut segs, line([1.0, 0.0], [1.0, 1.0]), 2, tol);
    put(&mut segs, arc([0.0, 0.0], 1.0, 0.0, 2.0 * std::f64::consts::PI), 3, tol);
    let got: Vec<Value> = segs.iter().map(|s| json!({ "c": c2j(&s.c), "faces": s.faces })).collect();
    assert_same("put", &o["put"]["segs"], &Value::Array(got));
    let all = |_: V2| true;
    let right = |p: V2| p[0] > 0.5;
    let got = [chained(&segs, 1e-6, true, &all), chained(&segs, 1e-6, false, &all), chained(&segs, 1e-6, true, &right)];
    assert_eq!(o["put"]["chained"], json!(got));
}

#[test]
fn nothing_reads_as_nothing() {
    assert!(read(&Topo::default(), false, true).is_none());
    assert!(read(&Topo::default(), true, true).is_none());
}
