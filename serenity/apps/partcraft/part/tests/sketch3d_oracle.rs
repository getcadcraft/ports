//! sketch3d.js / sketch3d-arc.js (0.17.0) against the Node oracle: `tests/data/sketch3d_oracle.json` was made by
//!   node tests/sketch3d_oracle.mjs <partcraft-0.17.0/app dir> tests/data/sketch3d_oracle.json
//! from the modules as shipped. Every program of calls is replayed on the Rust and every answer, and the sketch at the
//! end, is compared (numbers at 1e-9 relative).

use cc_m3d::nurbs_curve::Curve;
use cc_part::sketch3d::*;
use cc_part::sketch3d_arc as arc;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/sketch3d_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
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
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                close(v, &y[k], &format!("{path}.{k}"), bad);
            }
        }
        (x, y) => {
            if x != y {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
    }
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn fin(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default()
}
fn id_or_null(o: Option<String>) -> Value {
    o.map_or(Value::Null, Value::String)
}
fn guide(v: &Value) -> Option<Guide> {
    match v.get("kind")?.as_str()? {
        "axis" => Some(Guide::Axis {
            axis: v["axis"].as_u64().unwrap_or(99) as usize,
            through: v.get("through").and_then(Value::as_str).map(str::to_string),
        }),
        "line" => Some(Guide::Line { id: s(&v["id"]) }),
        "edge" => Some(Guide::Edge { r#ref: v["ref"].clone(), o: v3(&v["o"]), d: v3(&v["d"]) }),
        _ => None,
    }
}
fn frame(v: &Value) -> Option<Frame3> {
    if v.is_null() { None } else { Some(Frame3 { o: v3(&v["o"]), n: v3(&v["n"]) }) }
}
fn extra(v: &Value) -> Extra {
    let mut e = Extra::default();
    if let Some(x) = v.get("value") {
        e.value = Some(f(x));
    }
    if let Some(x) = v.get("at") {
        e.at = Some(v3(x));
    }
    if let Some(x) = v.get("plane") {
        e.plane = Some(x.clone());
    }
    if let Some(x) = v.get("frame") {
        e.frame = frame(x);
    }
    if let Some(x) = v.get("pattern") {
        e.pattern = x.as_str().map(str::to_string);
    }
    e.k = v.get("k").and_then(Value::as_u64).unwrap_or(0) as usize;
    e.k2 = v.get("k2").and_then(Value::as_u64).unwrap_or(0) as usize;
    e
}
fn curve_json(c: &Curve) -> Value {
    json!({ "deg": c.deg, "knots": c.knots, "cvs": c.cvs.iter().map(|p| json!(p)).collect::<Vec<_>>(), "w": c.w })
}
fn sorted(set: &std::collections::HashSet<String>) -> Value {
    let mut v: Vec<&String> = set.iter().collect();
    v.sort();
    json!(v)
}
fn snap(sk: &Sketch3d) -> Value {
    if sk.points.len() <= 60 {
        return sk.to_json();
    }
    let sum = |f: fn(&Point) -> f64| sk.points.iter().fold(0.0, |t, p| t + f(p));
    json!({ "n": sk.points.len(), "lines": sk.lines.len(), "constraints": sk.constraints.len(), "sum": [sum(|p| p.x), sum(|p| p.y), sum(|p| p.z)] })
}
fn fail_json(e: &Fail) -> Value {
    json!({ "error": e.code, "data": e.data.clone().unwrap_or_else(|| json!({})) })
}
fn spec_pattern(v: &Value) -> PatternSpec {
    match v["kind"].as_str() {
        Some("linear") => PatternSpec::Linear {
            dir: guide(&v["dir"]),
            n: f(&v["n"]),
            step: f(&v["step"]),
            dir2: guide(&v["dir2"]),
            n2: v.get("n2").map(f),
            step2: f(&v["step2"]),
        },
        Some("circular") => PatternSpec::Circular {
            axis: guide(&v["axis"]),
            n: f(&v["n"]),
            angle: v.get("angle").map(f),
            total: v.get("total").and_then(Value::as_bool),
        },
        _ => PatternSpec::Other,
    }
}
fn changes(v: &Value) -> Changes {
    Changes {
        n: v.get("n").map(f),
        step: v.get("step").map(f),
        n2: v.get("n2").map(f),
        step2: v.get("step2").map(f),
        angle: v.get("angle").map(f),
        total: v.get("total").and_then(Value::as_bool),
    }
}
fn rigid_spec(v: &Value) -> RigidSpec {
    if let Some(m) = v.get("move") {
        return RigidSpec::Move(v3(m));
    }
    let a = &v["axis"];
    let axis = match a["kind"].as_str() {
        Some("axis") => TurnAxis::Axis(a["axis"].as_u64().unwrap_or(99) as usize),
        Some("edge") => TurnAxis::Edge { o: v3(&a["o"]), d: v3(&a["d"]) },
        _ => TurnAxis::Line(s(&a["id"])),
    };
    RigidSpec::Turn { axis, through: v.get("through").and_then(Value::as_str).map(str::to_string), angle: f(&v["angle"]) }
}

struct TEnv {
    refs: HashMap<String, [f64; 3]>,
    shift: f64,
    line: [[f64; 3]; 2],
    curved: bool,
    planes: HashMap<String, Frame3>,
    axes: HashMap<String, ([f64; 3], [f64; 3])>,
}
impl TEnv {
    fn new(e: &Value) -> TEnv {
        let map = |k: &str| e[k].as_object().cloned().unwrap_or_default();
        TEnv {
            refs: map("refs").iter().map(|(k, v)| (k.clone(), v3(v))).collect(),
            shift: f(&e["shift"]),
            line: [v3(&e["line"][0]), v3(&e["line"][1])],
            curved: e["edgeCurved"].as_bool().unwrap_or(false),
            planes: map("planes").iter().map(|(k, v)| (k.clone(), Frame3 { o: v3(&v["o"]), n: v3(&v["n"]) })).collect(),
            axes: map("axes").iter().map(|(k, v)| (k.clone(), (v3(&v["o"]), v3(&v["d"])))).collect(),
        }
    }
}
impl Env for TEnv {
    fn point(&self, r: &Value) -> Result<[f64; 3], Gone> {
        if r["kind"] == "ref" {
            return self.refs.get(r["feature"].as_str().unwrap_or("")).copied().ok_or(Gone);
        }
        Ok([f(&r["p"][0]) + self.shift, f(&r["p"][1]), f(&r["p"][2])])
    }
    fn edge(&self, r: &Value) -> Result<EdgeInfo, Gone> {
        let at = v3(&r["at"]);
        if at[0] < 0.0 {
            return Err(Gone);
        }
        if at[0] == 0.0 {
            return Ok(EdgeInfo { is_line: !self.curved, a: self.line[0], b: self.line[1], at: [9.0, 9.0, 9.0] });
        }
        Ok(EdgeInfo { is_line: false, a: [0.0; 3], b: [1.0, 0.0, 0.0], at })
    }
    fn plane(&self, r: &Value) -> Result<Frame3, Gone> {
        let key = match r["kind"].as_str() {
            Some("base") => r["name"].as_str(),
            Some("ref") => r["feature"].as_str(),
            _ => None,
        };
        key.and_then(|k| self.planes.get(k)).cloned().ok_or(Gone)
    }
    fn axis(&self, feature: &str) -> Result<([f64; 3], [f64; 3]), Gone> {
        self.axes.get(feature).copied().ok_or(Gone)
    }
}
fn read_plane(r: &Value) -> Result<Value, Gone> {
    match r.get("kind").and_then(Value::as_str) {
        Some("base" | "ref" | "face") => Ok(r.clone()),
        _ => Err(Gone),
    }
}
fn good_name(n: &Value) -> bool {
    n.as_str().is_some_and(|s| !s.is_empty() && s.encode_utf16().count() < 50)
}

fn run_op(sk: &mut Sketch3d, env: &Value, op: &str, a: &[Value]) -> Value {
    let a0 = a.first().cloned().unwrap_or(Value::Null);
    let a1 = a.get(1).cloned().unwrap_or(Value::Null);
    let a2 = a.get(2).cloned().unwrap_or(Value::Null);
    let a3 = a.get(3).cloned().unwrap_or(Value::Null);
    let a4 = a.get(4).cloned().unwrap_or(Value::Null);
    let truthy = |v: &Value| !matches!(v, Value::Null | Value::Bool(false));
    match op {
        "addPoint" => Value::String(add_point(sk, v3(&a0), if a1.is_null() { None } else { Some(a1) })),
        "addLine" => id_or_null(add_line(sk, &s(&a0), &s(&a1), truthy(&a2))),
        "addArc" => id_or_null(add_arc(sk, &s(&a0), &s(&a1), &s(&a2), v3(&a3), truthy(&a4))),
        "addCircle" => id_or_null(add_circle(sk, &s(&a0), f(&a1), v3(&a2), truthy(&a3))),
        "addSpline" => id_or_null(add_spline(sk, &strs(&a0), a1["closed"] == true, a1["construction"] == true, false)),
        "addConstraint" => {
            let refs: Vec<Value> = a1.as_array().cloned().unwrap_or_default();
            id_or_null(add_constraint(sk, &s(&a0), &refs, extra(&a2)))
        }
        "setRoundKind" => set_round_kind(sk, &s(&a0), &s(&a1)).map_or(Value::Null, |c| {
            let mut one = Sketch3d::default();
            one.constraints.push(c);
            one.to_json()["constraints"][0].clone()
        }),
        "remove" => {
            remove(sk, &strs(&a0));
            Value::Null
        }
        "insertControl" => match insert_control(sk, &s(&a0)) {
            Ok(Some((id, dropped))) => json!({ "id": id, "dropped": dropped }),
            Ok(None) => Value::Null,
            Err(e) => fail_json(&e),
        },
        "addMirror" => match add_mirror(sk, &strs(&a0), if a1.is_null() { None } else { Some(a1) }, frame(&a2)) {
            Ok(id) => json!(id),
            Err(e) => fail_json(&e),
        },
        "addPattern" => match add_pattern(sk, &strs(&a0), &spec_pattern(&a1)) {
            Ok(id) => json!(id),
            Err(e) => fail_json(&e),
        },
        "setPattern" => match set_pattern(sk, &s(&a0), &changes(&a1)) {
            Ok(r) => r.to_json(),
            Err(e) => fail_json(&e),
        },
        "freeCopy" => json!(free_copy(sk, &strs(&a0))),
        "unlinkPattern" => {
            unlink_pattern(sk, &s(&a0));
            Value::Null
        }
        "syncCopies" => {
            sync_copies(sk);
            Value::Null
        }
        "spacingFromDistance" => match spacing_from_distance(sk, &strs(&a0), f(&a1)) {
            Ok(b) => json!(b),
            Err(e) => fail_json(&e),
        },
        "seat" => {
            seat(sk);
            Value::Null
        }
        "solve" => {
            let pin: Option<Vec<(String, [f64; 3])>> = a0.as_array().map(|l| l.iter().map(|p| (s(&p[0]), v3(&p[1]))).collect());
            let r = solve_sketch3d(sk, pin.as_deref());
            json!({ "ok": r.ok, "status": r.status, "dof": r.dof, "conflicts": r.conflicts, "redundant": r.redundant, "determined": sorted(&r.determined), "sk": snap(sk) })
        }
        "analyze" => {
            let r = analyze(sk);
            json!({ "dof": r.dof, "conflicts": r.conflicts, "redundant": r.redundant, "determined": sorted(&r.determined) })
        }
        "transform" => match transform3d(sk, &strs(&a0), &rigid_spec(&a1)) {
            Ok((points, removed)) => json!({ "points": points, "removed": removed }),
            Err(e) => fail_json(&e),
        },
        "measure" => fin(measure(sk, &s(&a0), &strs(&a1))),
        "curveGeometry" => curve_geometry(sk, &s(&a0)).map_or(Value::Null, |g| {
            let mut m = json!({ "c": g.c, "n": g.n, "r": g.r, "sweep": g.sweep });
            if let Some((p, q)) = g.ends {
                m["a"] = json!(p);
                m["b"] = json!(q);
            }
            m
        }),
        "curveNurbs" => curve_json(&curve_nurbs(sk, &s(&a0)).unwrap_or_else(|e| panic!("{e}"))),
        "curveLength" => fin(curve_length(sk, &s(&a0))),
        "splineLength" => fin(spline_length(sk, &s(&a0)).unwrap_or(f64::NAN)),
        "splineCurve" => {
            curve_json(&spline_curve(sk, spline(sk, &s(&a0)).unwrap_or_else(|| panic!("no spline"))).unwrap_or_else(|e| panic!("{e}")))
        }
        "curvePoints" => {
            let c = spline_curve(sk, spline(sk, &s(&a0)).unwrap_or_else(|| panic!("no spline"))).unwrap_or_else(|e| panic!("{e}"));
            json!(curve_points(&c, a1.as_u64().unwrap_or(24) as usize))
        }
        "pathSegments" => {
            let ids = a0.as_array().map(|_| strs(&a0));
            let segs = path_segments(sk, ids.as_deref()).unwrap_or_else(|e| panic!("{e}"));
            Value::Array(
                segs.iter()
                    .map(|g| {
                        let mut m = json!({ "id": g.id, "a": g.a, "b": g.b });
                        if let Some(c) = &g.curve {
                            m["curve"] = curve_json(c);
                        }
                        if let Some((c, n, r)) = g.arc {
                            m["arc"] = json!({ "c": c, "n": n, "r": r });
                        }
                        if g.closed {
                            m["closed"] = json!(true);
                        }
                        m
                    })
                    .collect(),
            )
        }
        "matchRefs" => match match_refs(sk, &s(&a0), a1.as_array().map_or(&[][..], Vec::as_slice)) {
            Some(r) => json!(r),
            None => Value::Null,
        },
        "valueOk" => json!(value_ok(sk, &s(&a0), &strs(&a1), f(&a2), a3.as_str())),
        "roundKinds" => json!(round_kinds(sk, &s(&a0))),
        "defaultRoundKind" => json!(default_round_kind(sk, &s(&a0))),
        "holdsRadius" => json!(holds_radius(sk, &s(&a0), a1.as_str())),
        "kindOf" => kind_of(sk, &s(&a0)).map_or(Value::Null, |k| json!(k)),
        "copyIds" => sorted(&copy_ids(sk)),
        "extent" => json!(extent(sk)),
        "clone" => sk.clone().to_json(),
        "rebuild" => {
            let r = rebuild3d(sk, &TEnv::new(env));
            json!({ "sketch": r.sketch.to_json(), "lost": r.lost, "ended": r.ended, "solve": { "status": r.status, "dof": r.dof, "conflicts": r.conflicts, "redundant": r.redundant } })
        }
        other => panic!("no op {other}"),
    }
}

#[test]
fn sketch3d_matches_the_js() {
    let d: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let mut checked = 0usize;

    for c in d["arcOut"].as_array().expect("arcOut") {
        let args = c["args"].as_array().expect("args");
        let got: Value = match c["fn"].as_str().unwrap_or("") {
            "frameOfNormal" => {
                let fr = arc::frame_of_normal(v3(&args[0]));
                json!({ "x": fr.x, "y": fr.y, "z": fr.z })
            }
            "turn" => json!(arc::turn(v3(&args[0]), v3(&args[1]), f(&args[2]))),
            "sweepOf" => json!(arc::sweep_of(v3(&args[0]), v3(&args[1]), v3(&args[2]), v3(&args[3]))),
            "arcCurve" => curve_json(&arc::arc_curve(v3(&args[0]), v3(&args[1]), v3(&args[2]), v3(&args[3])).expect("arc")),
            "circleCurve" => curve_json(&arc::circle_curve(v3(&args[0]), v3(&args[1]), f(&args[2])).expect("circle")),
            "through3" => {
                arc::through3(v3(&args[0]), v3(&args[1]), v3(&args[2])).map_or(Value::Null, |t| json!({ "c": t.c, "r": t.r, "n": t.n }))
            }
            "quarters" => {
                let ab = if args[3].is_null() { None } else { Some((v3(&args[3]), v3(&args[4]))) };
                json!(arc::quarters(v3(&args[0]), v3(&args[1]), f(&args[2]), ab))
            }
            other => panic!("no arc fn {other}"),
        };
        close(&c["out"], &got, &format!("arc {} {}", c["fn"], c["args"]), &mut bad);
        checked += 1;
    }

    for c in d["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("?");
        let mut sk = new_sketch3d();
        for (i, op) in c["ops"].as_array().expect("ops").iter().enumerate() {
            let op = op.as_array().expect("op");
            let got = run_op(&mut sk, &c["env"], op[0].as_str().unwrap_or(""), &op[1..]);
            close(&c["out"][i], &got, &format!("{name} #{i} {}", op[0]), &mut bad);
            checked += 1;
        }
        close(&c["sk"], &snap(&sk), &format!("{name} final"), &mut bad);
    }

    for r in d["reads"].as_array().expect("reads") {
        let got = read_sketch3d(&r["input"], &read_plane, &good_name).map_or(Value::Null, |k| k.to_json());
        close(&r["out"], &got, &format!("read {}", r["name"]), &mut bad);
        checked += 1;
    }

    for c in d["facing"].as_array().expect("facing") {
        let had = c["had"].as_u64().map(|h| h as usize);
        let got = facing_axis(v3(&c["n"]), had, f(&c["margin"]));
        close(&c["out"], &json!(got), &format!("facing {} {} {}", c["n"], c["had"], c["margin"]), &mut bad);
        checked += 1;
    }
    let names = |n: &str| -> Vec<String> {
        match n {
            "A" => vec!["FA".into()],
            "B" => vec!["FB".into(), "FA".into()],
            "N1" => vec!["F3".into(), "F9".into()],
            "N2" => vec!["F7".into()],
            _ => vec![],
        }
    };
    for c in d["deps"].as_array().expect("deps") {
        close(&c["out"], &json!(deps3d(&c["input"], &names)), "deps3d", &mut bad);
        checked += 1;
    }
    assert!(bad.is_empty(), "{} of {checked} checks differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(checked > 400, "checked {checked}");
}
