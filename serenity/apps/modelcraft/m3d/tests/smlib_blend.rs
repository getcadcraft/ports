//! JS-oracle tests for `cc_m3d::smlib_blend` (kernel-smlib/blend.js of the 0.17.0 tree, run under Node): the section of an edge
//! and its two faces on eleven bodies (`sides`, `sidesAcross`), the blend curve, the tool's profile and its curves in space for
//! fourteen blend specs, the small section helpers, and `sectionBlend`, `acrossBlend` and `coneBlend` against a recording mock of
//! the engine's calls (the SMLib kernel itself is not in this tree): the expected value is the result AND the whole list of calls
//! the JavaScript made (every curve of every tool, every boolean, every disposal), so the sequence must agree. Expected values
//! are the Node output in `data/smlib_blend_oracle.json`, made with
//!   node oracle_blend.mjs > tests/data/smlib_blend_oracle.json
//! (the script imports a copy of `blend.js` with its private helpers exported). Floats to 1e-9.

mod smlib_support;

use cc_m3d::smlib_blend::*;
use cc_m3d::smlib_topo::*;
use serde_json::{Value, json};
use smlib_support::*;
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/smlib_blend_oracle.json");

fn v2(v: &Value) -> V2 {
    [jnum(&v[0]), jnum(&v[1])]
}
fn sc(v: &Value) -> SecCurve {
    if v["line"] == json!(true) { SecCurve::line(v2(&v["p"]), v2(&v["d"])) } else { SecCurve::circle(v2(&v["c"]), jnum(&v["r"])) }
}
fn pc(v: &Value) -> ProfCurve {
    match v["kind"].as_str() {
        Some("line") => ProfCurve::Line { a: jv3(&v["a"]), b: jv3(&v["b"]) },
        Some("arc") => {
            ProfCurve::Arc { c: jv3(&v["c"]), x: jv3(&v["x"]), y: jv3(&v["y"]), r: jnum(&v["r"]), t0: jnum(&v["t0"]), t1: jnum(&v["t1"]) }
        }
        _ => ProfCurve::Nurbs {
            degree: jnum(&v["degree"]) as usize,
            knots: jvec(&v["knots"]),
            cps: v["cps"].as_array().map(|a| a.iter().map(jv3).collect()).unwrap_or_default(),
            w: jvec(&v["w"]),
        },
    }
}
fn pts(v: &Value) -> Vec<V2> {
    v.as_array().map(|a| a.iter().map(v2).collect()).unwrap_or_default()
}
fn spec_of(v: &Value) -> Spec {
    let opt = |k: &str| v.get(k).and_then(|x| x.as_f64());
    Spec {
        kind: if v["kind"] == json!("fillet") { BlendKind::Fillet } else { BlendKind::Chamfer },
        d1: opt("d1").unwrap_or(f64::NAN),
        d2: opt("d2"),
        angle: opt("angle"),
        d1_end: opt("d1End"),
        radius: opt("radius").unwrap_or(f64::NAN),
        radii: v.get("radii").and_then(|r| r.as_array()).map(|a| a.iter().map(|p| [jnum(&p[0]), jnum(&p[1])]).collect()),
        section: v.get("section").filter(|s| s.is_object()).map(|s| BlendSection {
            controls: s.get("controls").and_then(|c| c.as_array()).map(|a| a.iter().map(v2).collect()),
            rho: s.get("rho").and_then(|x| x.as_f64()),
        }),
        side: match v.get("side") {
            Some(Value::String(s)) => Some(SideRef::Name(s.clone())),
            Some(Value::Number(n)) => n.as_u64().map(|i| SideRef::Index(i as usize)),
            _ => None,
        },
    }
}
fn res<T>(r: Result<T, KernelError>, f: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(x) => json!({ "ok": f(x) }),
        Err(e) => json!({ "err": e.code, "vars": e.vars }),
    }
}
fn geo_json(g: &Geo) -> Value {
    let (kind, a, b) = match g.sec.sweep {
        Sweep::Extrude { dir } => ("extrude", dir, Value::Null),
        Sweep::Revolve { axis, base } => ("revolve", axis, json!(base)),
    };
    let sweep = if kind == "extrude" { json!({ "type": kind, "dir": a }) } else { json!({ "type": kind, "axis": a, "base": b }) };
    json!({
        "e": g.e.to_json(), "convex": g.convex, "size": g.size, "skip": g.skip,
        "S": g.s.iter().map(|s| json!({ "curve": s.curve.to_json(), "n": s.n, "into": s.into, "name": s.name })).collect::<Vec<_>>(),
        "P": g.sec.p, "U": g.sec.u, "V": g.sec.v, "W": g.sec.w, "origin": g.sec.m.p, "mt": g.sec.m.t, "sweep": sweep,
        "curves": g.sec.curves.iter().map(SecCurve::to_json).collect::<Vec<_>>(),
    })
}
fn curves_json(c: &[ProfCurve]) -> Value {
    Value::Array(c.iter().map(ProfCurve::to_json).collect())
}
fn k_json(k: &BlendCurve) -> Value {
    let mut m = json!({ "T1": k.t1, "T2": k.t2 });
    if let Some(o) = k.o {
        m["O"] = json!(o);
        m["r"] = json!(k.r);
    }
    if let Some(c) = &k.cps {
        m["cps"] = json!(c);
        m["w"] = json!(k.w);
    }
    m
}
fn prof_json(p: &Profile) -> Value {
    json!({ "blend": { "start": p.start, "end": p.end, "O": p.o, "r": p.r, "cps": p.cps, "w": if p.cps.is_some() { json!(p.w) } else { Value::Null } }, "path": p.path })
}

#[test]
fn small_helpers_match_javascript() {
    let o = parse(ORACLE);
    let mut n = 0;
    for u in o["units"].as_array().unwrap() {
        let f = u["fn"].as_str().unwrap_or("");
        let a = &u["args"];
        let topo_of = |name: &str| Topo::from_json(&o["bodies"][name]);
        let got: Value = match f {
            "curveNormal" => json!({ "ok": curve_normal(&sc(&a[0]), v2(&a[1])) }),
            "offCurve" => json!({ "ok": off_curve(&sc(&a[0]), v2(&a[1])) }),
            "footOn" => json!({ "ok": foot_on(&sc(&a[0]), v2(&a[1])) }),
            "nearest" => json!({ "ok": nearest(&pts(&a[0]), v2(&a[1])) }),
            "meet" => json!({ "ok": meet(&sc(&a[0]), &sc(&a[1])) }),
            "chordPoint" => res(chord_point(&sc(&a[0]), v2(&a[1]), v2(&a[2]), jnum(&a[3])), |p| json!(p)),
            "tangentAt" => json!({ "ok": tangent_at(&sc(&a[0]), v2(&a[1]), v2(&a[2]), v2(&a[3])) }),
            "offsetCurve" => res(offset_curve(&sc(&a[0]), v2(&a[1]), v2(&a[2]), jnum(&a[3])), |k| k.to_json()),
            "angleBetween" => json!({ "ok": angle_between(v2(&a[0]), v2(&a[1])) }),
            "d2" => json!({ "ok": d2(v2(&a[0]), v2(&a[1])) }),
            "u2" => json!({ "ok": u2(v2(&a[0])) }),
            "perp2" => json!({ "ok": perp2(v2(&a[0])) }),
            "l2" => json!({ "ok": l2(v2(&a[0])) }),
            "clipLoop" => json!({ "ok": clip_loop(&pts(&a[0]), jnum(&a[1])) }),
            "tidy" => json!({ "ok": tidy(&pts(&a[0]), jnum(&a[1]), a[2] == json!(true)) }),
            "turnCurve" => json!({ "ok": turn_curve(&pc(&a[0]), jv3(&a[1]), jv3(&a[2]), jnum(&a[3])).to_json() }),
            "edgeMid" => res(edge_mid(&Edge::from_json(&a[0])), |m| json!({ "p": m.p, "t": m.t })),
            "outwardAt" => res(outward_at(&Face::from_json(&a[0]), jv3(&a[1])), |n| json!(n)),
            "circleBetween" => {
                let topo = Topo::from_json(&a[0]);
                let faces: Vec<Face> = a[2].as_array().unwrap().iter().map(Face::from_json).collect();
                let refs: Vec<&Face> = faces.iter().collect();
                json!({ "ok": circle_between(&topo, &Edge::from_json(&a[1]), &refs).map(|e| e.to_json()) })
            }
            "overrun" | "closedOff" => {
                let topo = topo_of(u["body"].as_str().unwrap_or(""));
                let ei = u["edge"].as_u64().unwrap_or(0) as usize;
                let g = sides(&topo, ei, None).unwrap();
                let end = a[0].as_u64().unwrap_or(0) as usize;
                if f == "overrun" {
                    res(overrun(&topo, &g, ei, end, jnum(&a[1])), |x| json!(x))
                } else {
                    res(closed_off(&topo, &g, ei, end), |x| json!(x))
                }
            }
            _ => panic!("unknown unit {f}"),
        };
        // `res` in the script gives { ok } or { err, vars }
        let exp = if u.get("err").is_some() { json!({ "err": u["err"], "vars": u["vars"] }) } else { json!({ "ok": u["ok"] }) };
        assert_same(&format!("{f} {}", a), &exp, &got);
        n += 1;
    }
    assert!(n > 100);
}

#[test]
fn sections_curves_and_profiles_match_javascript() {
    let o = parse(ORACLE);
    let (mut sections, mut curves, mut refused) = (0, 0, 0);
    for p in o["pipelines"].as_array().unwrap() {
        let case = p["case"].as_str().unwrap_or("?");
        let topo = Topo::from_json(&o["bodies"][p["body"].as_str().unwrap_or("")]);
        let ei = p["edge"].as_u64().unwrap_or(0) as usize;
        let geo = if p["pair"].is_array() {
            let pair = [p["pair"][0].as_u64().unwrap_or(0) as usize, p["pair"][1].as_u64().unwrap_or(0) as usize];
            sides_across(&topo, p["face"].as_u64().unwrap_or(0) as usize, pair)
        } else {
            sides(&topo, ei, None)
        };
        if p.get("spec").is_none() {
            assert_same(&format!("{case}: section"), &p["G"], &res(geo.clone(), |g| geo_json(&g)));
            sections += 1;
            continue;
        }
        let Ok(g) = geo else { panic!("{case}: the section is refused but the JavaScript made one") };
        let sn = p["spec"].as_str().unwrap_or("?");
        let spec = spec_of(&p["specv"]);
        let label = format!("{case} / {sn}");
        let k = blend_curve(&g, &spec);
        assert_same(&format!("{label}: blendCurve"), &p["K"], &res(k.clone(), |k| k_json(&k)));
        let Ok(k) = k else {
            refused += 1;
            continue;
        };
        let prof = tool_profile(&g, &k);
        assert_same(&format!("{label}: toolProfile"), &p["prof"], &res(prof.clone(), |q| prof_json(&q)));
        let Ok(prof) = prof else { continue };
        assert_same(&format!("{label}: curves3"), &p["c3"], &res(curves3(&g, &prof, [0.0; 3], false), |c| curves_json(&c)));
        curves += 1;
        if p.get("c3f").is_some() {
            assert_same(
                &format!("{label}: curves3 flipped"),
                &p["c3f"],
                &res(curves3(&g, &prof, [0.1, 0.0, 0.2], true), |c| curves_json(&c)),
            );
        }
    }
    assert!(sections >= 24 && curves >= 190 && refused >= 20, "{sections} {curves} {refused}");
}

// ---------------------------------------------------------------------------------------------- the mock engine

struct Mock {
    topo: Topo,
    log: Vec<Value>,
    vols: HashMap<Handle, f64>,
    counts: HashMap<String, usize>,
    next: Handle,
    opts: Value,
}

impl Mock {
    fn tick(&mut self, n: &str) -> Result<(), KernelError> {
        let c = self.counts.entry(n.to_string()).or_insert(0);
        *c += 1;
        let fail = &self.opts["fail"];
        if fail["on"].as_str() == Some(n) && fail["at"].as_u64() == Some(*c as u64) {
            return Err(KernelError::new("krn.err.failed", json!({ "cause": format!("engine_{n}") })));
        }
        Ok(())
    }
    fn mk(&mut self, kind: &str, v: f64) -> Handle {
        let h = self.next;
        self.next += 1;
        let key = format!("{kind}#{}", self.counts.get(kind).copied().unwrap_or(0));
        let vol = self.opts["vols"].get(&key).and_then(|x| x.as_f64()).unwrap_or(v);
        self.vols.insert(h, vol);
        h
    }
    fn feature(&mut self, kind: &str, opts: Value) -> Result<Handle, KernelError> {
        self.tick(kind)?;
        self.log.push(json!(["feature", kind, opts]));
        Ok(self.mk(kind, 1.0))
    }
}

impl BlendApi for Mock {
    fn topology(&mut self, s: Handle) -> Result<Topo, KernelError> {
        self.tick("topology")?;
        self.log.push(json!(["topology", s]));
        Ok(self.topo.clone())
    }
    fn volume(&mut self, h: Handle) -> Result<f64, KernelError> {
        self.tick("measure")?;
        self.log.push(json!(["measure", h]));
        Ok(self.vols.get(&h).copied().unwrap_or(f64::NAN))
    }
    fn extrude(&mut self, profile: Vec<ProfCurve>, direction: V3, distance: f64, name: &str) -> Result<Handle, KernelError> {
        self.feature("extrude", json!({ "profile": curves_json(&profile), "direction": direction, "distance": distance, "name": name }))
    }
    fn revolve(&mut self, profile: Vec<ProfCurve>, base: V3, axis: V3, angle: f64, name: &str) -> Result<Handle, KernelError> {
        self.feature("revolve", json!({ "profile": curves_json(&profile), "base": base, "axis": axis, "angle": angle, "name": name }))
    }
    fn loft(&mut self, sections: Vec<Vec<ProfCurve>>, degree: usize, name: &str) -> Result<Handle, KernelError> {
        self.feature(
            "loft",
            json!({ "sections": sections.iter().map(|s| curves_json(s)).collect::<Vec<_>>(), "degree": degree, "name": name }),
        )
    }
    fn surface_solid(&mut self, faces: Vec<ToolFace>, name: &str) -> Result<Handle, KernelError> {
        self.feature("surfaceSolid", json!({ "faces": faces.iter().map(ToolFace::to_json).collect::<Vec<_>>(), "name": name }))
    }
    fn cone(&mut self, base: V3, axis: V3, radius: f64, radius2: f64, height: f64, name: &str) -> Result<Handle, KernelError> {
        self.tick("primitive")?;
        self.log.push(json!(["primitive", "cone", { "base": base, "axis": axis, "radius": radius, "radius2": radius2, "height": height, "name": name }]));
        Ok(self.mk("cone", 0.5))
    }
    fn boolean(&mut self, a: Handle, b: Handle, subtract: bool) -> Result<BlendResult, KernelError> {
        self.tick("boolean")?;
        self.log.push(json!(["boolean", a, b, if subtract { "subtract" } else { "union" }]));
        let h = self.next;
        self.next += 1;
        let v = if a == 1 {
            match self.opts["change"].as_f64() {
                Some(c) => 10.0 + c,
                None => {
                    if subtract {
                        9.7
                    } else {
                        10.3
                    }
                }
            }
        } else {
            0.6
        };
        self.vols.insert(h, v);
        Ok(BlendResult { solid: h, shells: self.opts["shells"].as_u64().unwrap_or(1) as usize, fitted_blend: false })
    }
    fn shells(&mut self, s: Handle) -> Result<usize, KernelError> {
        self.tick("shells")?;
        self.log.push(json!(["shells", s]));
        Ok(1)
    }
    fn faces(&mut self, h: Handle) -> Result<Vec<FaceRow>, KernelError> {
        self.tick("faces")?;
        self.log.push(json!(["faces", h]));
        Ok(match self.opts["faces"].as_array() {
            Some(a) => a
                .iter()
                .map(|f| FaceRow { name: f["name"].as_str().unwrap_or("").to_string(), base: f["base"].as_str().map(|s| s.to_string()) })
                .collect(),
            None => vec![FaceRow { name: "a".into(), base: None }, FaceRow { name: "zz".into(), base: Some("fillet.1".into()) }],
        })
    }
    fn dispose(&mut self, h: Handle) -> Result<(), KernelError> {
        self.tick("dispose")?;
        self.log.push(json!(["dispose", h]));
        Ok(())
    }
}

#[test]
fn entry_points_match_javascript_call_for_call() {
    let o = parse(ORACLE);
    let (mut made, mut refused, mut fitted) = (0, 0, 0);
    for s in o["scenarios"].as_array().unwrap() {
        let name = s["name"].as_str().unwrap_or("?");
        let a = &s["args"];
        // the topology the mock hands out is the one the scenario's body has: the script's scenario record holds the body's name
        let body = o["scenario_bodies"][name].as_str().unwrap_or("");
        let topo = Topo::from_json(&o["bodies"][body]);
        let mut m =
            Mock { topo, log: Vec::new(), vols: HashMap::from([(1, 10.0)]), counts: HashMap::new(), next: 100, opts: s["opts"].clone() };
        let r = match s["kind"].as_str().unwrap_or("") {
            "sectionBlend" => section_blend(&mut m, 1, a[1].as_u64().unwrap_or(0) as usize, &spec_of(&a[2])),
            "acrossBlend" => across_blend(
                &mut m,
                1,
                a[1].as_u64().unwrap_or(0) as usize,
                [a[2][0].as_u64().unwrap_or(0) as usize, a[2][1].as_u64().unwrap_or(0) as usize],
                &spec_of(&a[3]),
            ),
            "coneBlend" => {
                let radii: Vec<(usize, f64)> =
                    a[2].as_object().map(|m| m.iter().map(|(k, v)| (k.parse().unwrap_or(0), jnum(v))).collect()).unwrap_or_default();
                cone_blend(&mut m, 1, a[1].as_u64().unwrap_or(0) as usize, &radii, a[3].as_str().unwrap_or(""))
            }
            k => panic!("unknown entry point {k}"),
        };
        let got = res(r, |r| {
            if r.fitted_blend {
                json!({ "solid": r.solid, "shells": r.shells, "fittedBlend": true })
            } else {
                json!({ "solid": r.solid, "shells": r.shells })
            }
        });
        assert_same(&format!("{name}: result"), &s["r"], &got);
        assert_same(&format!("{name}: calls"), &s["log"], &Value::Array(m.log.clone()));
        if got.get("ok").is_some() {
            made += 1
        } else {
            refused += 1
        }
        if got["ok"]["fittedBlend"] == json!(true) {
            fitted += 1
        }
    }
    assert!(made >= 60 && refused >= 25 && fitted >= 1, "{made} {refused} {fitted}");
}
