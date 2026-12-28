//! The stand-alone parts of cam-turn.js (0.17.0) against the JS: `tests/cam_turn_oracle.mjs` ran them under node and saved
//! what they answered (`tests/data/cam_turn_oracle.json`); every case is replayed here and compared, numbers at 1e-9
//! (relative). Long arrays are compared through the summary the oracle made of them.

use cc_part::cam_turn as tu;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_turn_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y || (x.is_nan() && y.is_nan()) {
                return;
            }
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) || x.is_nan() != y.is_nan() {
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
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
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

/// The oracle's spelling back to values: "$NaN" … to numbers.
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
fn f64s(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn p2(v: Option<&Value>) -> [f64; 2] {
    let a = f64s(v);
    [a[0], a[1]]
}
/// `sm(a)` of the oracle.
fn sm(a: &[f64]) -> Value {
    let fin: Vec<f64> = a.iter().copied().filter(|v| v.is_finite()).collect();
    let mut wsum = 0.0;
    for (i, v) in fin.iter().enumerate() {
        wsum += v * (i % 17) as f64;
    }
    jv::obj(vec![
        ("n", jv::unum(a.len())),
        ("nInf", jv::unum(a.len() - fin.len())),
        ("sum", jv::num(fin.iter().fold(0.0, |s, v| s + v))),
        ("wsum", jv::num(wsum)),
        ("head", jv::nums(&a[..a.len().min(4)])),
        ("tail", jv::nums(&a[a.len().saturating_sub(4)..])),
    ])
}
fn mesh(ctx: &Value, name: &str) -> (Vec<f32>, Vec<u32>) {
    let m = &ctx["meshes"][name];
    (f64s(m.get("positions")).iter().map(|&v| v as f32).collect(), f64s(m.get("indices")).iter().map(|&v| v as u32).collect())
}
fn prof_of(ctx: &Value, mn: &str, dz: f64) -> tu::Profile {
    let (p, i) = mesh(ctx, mn);
    tu::spun_profile(&p, &i, [1.0, 2.0], -35.0, 2.0, dz)
}
fn tool<'a>(ctx: &'a Value, k: &str) -> &'a Value {
    &ctx["tools"][k]
}
fn grow_of(i: &Value) -> f64 {
    match i.get("grow") {
        Some(v) if v.as_str() != Some("$undef") => jv::as_num(Some(v)).unwrap_or(f64::NAN),
        _ => 0.0,
    }
}
fn groove_json(g: &tu::Groove) -> Value {
    jv::obj(vec![("za", jv::num(g.za)), ("zb", jv::num(g.zb)), ("level", jv::num(g.level)), ("floor", jv::num(g.floor))])
}
fn pts_json(l: &[[f64; 2]]) -> Value {
    Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())
}
fn flat(l: &[[f64; 2]]) -> Vec<f64> {
    l.iter().flat_map(|p| p.iter().copied()).collect()
}

fn answer(c: &Value, ctx: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    Ok(match f {
        "spunProfile" => {
            let p = if i.get("off").is_some() {
                let (pp, ii) = mesh(ctx, "stepped");
                tu::spun_profile(&pp, &ii, [1.0, 2.0], -8.0, -3.0, 1.0)
            } else {
                prof_of(ctx, i["n"].as_str().unwrap_or(""), n(&i, "dz"))
            };
            jv::obj(vec![("z0", jv::num(p.z0)), ("dz", jv::num(p.dz)), ("n", jv::unum(p.n)), ("r", sm(&p.r))])
        }
        "isLatheTool" => Value::Bool(tu::is_lathe_tool(tool(ctx, i["n"].as_str().unwrap_or("")))),
        "toolShape" => {
            let s = tu::tool_shape(tool(ctx, i["n"].as_str().unwrap_or("")), grow_of(&i));
            let bs: Vec<f64> =
                [-8.0, -3.0, -1.5, -1.0, -0.5, -0.2, 0.0, 0.2, 0.5, 1.0, 1.25, 1.5, 2.0, 3.0, 6.0].iter().map(|&u| (s.b)(u)).collect();
            let mut out = jv::obj(vec![
                ("kind", Value::String(s.kind.to_string())),
                ("w", jv::num(s.w)),
                ("tip", jv::obj(vec![("dr", jv::num(s.tip_dr)), ("dz", jv::num(s.tip_dz))])),
                ("uMin", jv::num(s.u_min)),
                ("uMax", jv::num(s.u_max)),
                ("b", jv::nums(&bs)),
            ]);
            if s.kind != "drill" {
                jv::set(&mut out, "rn", jv::num(s.rn)); // a drill's shape has no nose radius
            }
            out
        }
        "dropShape" => {
            let p = prof_of(ctx, i["mn"].as_str().unwrap_or(""), 0.25);
            sm(&tu::drop_shape(&p, &tu::tool_shape(tool(ctx, i["tn"].as_str().unwrap_or("")), n(&i, "grow"))))
        }
        "latheStock" | "stamp" => {
            if f == "stamp" {
                let p = prof_of(ctx, "stepped", 0.25);
                let mut s = tu::LatheStock::new(&p, 14.0, 0.0);
                let sh = tu::tool_shape(tool(ctx, "turn"), 0.0);
                s.stamp(&sh, -6.0, 10.0);
                s.stamp(&sh, -6.0, 3.0);
                s.stamp(&sh, -100.0, 3.0);
                return Ok(sm(&s.s));
            }
            let p = prof_of(ctx, i["mn"].as_str().unwrap_or(""), 0.25);
            let mut s = tu::LatheStock::new(&p, n(&i, "rStock"), n(&i, "zTop"));
            let sh = tu::tool_shape(tool(ctx, i["tn"].as_str().unwrap_or("")), 0.0);
            for mv in jv::arr(ctx["moveSets"].get(i["ms"].as_str().unwrap_or(""))) {
                let m = jv::arr(Some(mv));
                s.sweep(&sh, p2(m.first()), p2(m.get(1)));
            }
            let g = s.gouges(tu::GOUGE_TOL);
            let max_in: Vec<f64> =
                [(-10.0, 3.0), (0.0, 0.5), (-20.0, 8.0), (-40.0, 2.0), (5.0, 1.0)].iter().map(|&(z, h)| s.max_in(z, h)).collect();
            jv::obj(vec![
                ("S", sm(&s.s)),
                ("volume", jv::num(s.volume())),
                ("gouges", sm(&flat(&g))),
                ("gouges2", jv::unum(s.gouges(0.5).len())),
                ("maxIn", jv::nums(&max_in)),
                ("kOf", jv::nums(&[-100.0, -10.0, 0.0, 1.0, 10.0].iter().map(|&z| s.k_of(z) as f64).collect::<Vec<_>>())),
                ("zOf", jv::nums(&[0i64, 5, 100].iter().map(|&k| s.z_of(k)).collect::<Vec<_>>())),
            ])
        }
        "findGrooves" => {
            let p = prof_of(ctx, i["mn"].as_str().unwrap_or(""), 0.25);
            Value::Array(tu::find_grooves(&p, n(&i, "bottom"), n(&i, "top"), n(&i, "minDepth")).iter().map(groove_json).collect())
        }
        "undercut" => {
            let (pp, ii) = mesh(ctx, i["mn"].as_str().unwrap_or(""));
            let g = &i["g"];
            Value::Bool(tu::undercut(
                &pp,
                &ii,
                [1.0, 2.0],
                &tu::Groove { za: n(g, "za"), zb: n(g, "zb"), level: n(g, "level"), floor: n(g, "floor") },
            ))
        }
        "thin2" => {
            if i.get("same").is_some() {
                return Ok(pts_json(&tu::thin2(&[[1.0, 1.0]; 4], 0.1)));
            }
            let pts: Vec<[f64; 2]> = jv::arr(i.get("pts")).iter().map(|p| p2(Some(p))).collect();
            pts_json(&tu::thin2(&pts, n(&i, "eps")))
        }
        "latheState" => {
            let mn = i["mn"].as_str().unwrap_or("");
            let sn = i["sn"].as_str().unwrap_or("");
            let cyl = tu::LatheModel {
                cylinder: Some(([1.0, 2.0], 13.0)),
                stock_min: [-12.0, -11.0, -32.0],
                stock_max: [14.0, 15.0, 2.0],
                top: 0.0,
                bottom: -20.0,
                positions: &[],
                indices: &[],
            };
            let (pp, ii) = mesh(ctx, mn);
            let ex = &i["extra"];
            let top = if ex.get("top").is_some() { n(ex, "top") } else { 0.0 };
            let bottom = if ex.get("bottom").is_some() { n(ex, "bottom") } else { -20.0 };
            let model =
                tu::LatheModel { cylinder: if sn == "bx" { None } else { cyl.cylinder }, top, bottom, positions: &pp, indices: &ii, ..cyl };
            let mut l = tu::lathe_state(&model);
            if sn == "stock0" {
                return Ok(jv::obj(vec![
                    ("c", jv::pt2(l.c)),
                    ("rStock", jv::num(l.r_stock)),
                    ("n", jv::unum(l.prof.n)),
                    ("box", Value::Bool(l.box_)),
                    ("stockTop", jv::num(l.stock_top)),
                ]));
            }
            let rc = l.drop_for(tool(ctx, "turn"), 0.2).clone();
            let n_before = l.drops.len();
            let rc2 = l.drop_for(&tool(ctx, "turn").clone(), 0.2).clone();
            let same = n_before == l.drops.len() && rc == rc2;
            let o = l.outline(&rc, -25.0, 0.02);
            let rc3 = l.drop_for(tool(ctx, "groove"), 0.0).clone();
            let o2 = l.outline(&rc3, -5.0, 0.1);
            jv::obj(vec![
                ("c", jv::pt2(l.c)),
                ("rStock", jv::num(l.r_stock)),
                ("n", jv::unum(l.prof.n)),
                ("dz", jv::num(l.prof.dz)),
                ("z0", jv::num(l.prof.z0)),
                ("r", sm(&l.prof.r)),
                ("S", sm(&l.stock.s)),
                ("top", jv::num(l.top)),
                ("bottom", jv::num(l.bottom)),
                ("stockTop", jv::num(l.stock_top)),
                ("box", Value::Bool(l.box_)),
                ("again", Value::Bool(true)),
                ("same", Value::Bool(same)),
                ("drops", jv::unum(l.drops.len())),
                ("rc", sm(&rc)),
                ("outline", sm(&flat(&o))),
                ("outlineN", jv::unum(o.len())),
                ("outline2", sm(&flat(&o2))),
                ("outline2N", jv::unum(o2.len())),
            ])
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}

#[test]
fn cam_turn_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .map(|c| dec(&c["out"])["ok"].clone())
            .unwrap_or(Value::Null)
    };
    let ctx = jv::obj(vec![("meshes", find("meshes")), ("tools", find("tools")), ("moveSets", find("moveSets"))]);
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "meshes" | "tools" | "moveSets" | "latheStateIn") {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c, &ctx)) {
            (Some(_), Err(_)) => {}
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked > 140, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
