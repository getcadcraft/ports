//! fea.js and buckling.js (0.17.0) against the JS: `tests/fea_oracle.mjs` ran static and modal studies on the voxel grid, thermal
//! stress and linear buckling under node on chosen inputs (hostile ones too):
//! `node tests/fea_oracle.mjs <partcraft-0.17.0>/app > tests/data/fea_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

mod common;

use cc_part::buckling as bk;
use cc_part::fea::{self, MaxAt, Post, Study, bcs_of};
use common::compare;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/fea_oracle.json");

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn arr(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| nj(x)).collect())
}
fn summ(v: &[f64]) -> Value {
    let fin: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    let (mut sum, mut w) = (0.0, 0.0);
    for (i, &x) in v.iter().enumerate() {
        if x.is_finite() {
            sum += x;
            w += x * ((i % 7) + 1) as f64;
        }
    }
    let mn = fin.iter().copied().fold(f64::INFINITY, f64::min);
    let mx = fin.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    json!({"n": v.len(), "nan": v.len() - fin.len(), "sum": sum, "wsum": w,
        "min": if fin.is_empty() { Value::Null } else { json!(mn) }, "max": if fin.is_empty() { Value::Null } else { json!(mx) },
        "first": arr(&v[..v.len().min(5)]), "last": arr(&v[v.len().saturating_sub(5)..])})
}
fn s32(v: &[f32]) -> Value {
    summ(&v.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())
}
fn usz(v: &[usize]) -> Vec<f64> {
    v.iter().map(|&x| x as f64).collect()
}
fn at(a: Option<[f64; 3]>) -> Value {
    a.map_or(Value::Null, |p| arr(&p))
}
fn maxat(m: &MaxAt, with_node: bool, with_vec: bool) -> Value {
    let mut o = Map::new();
    o.insert("value".into(), nj(m.value));
    if with_node {
        o.insert("node".into(), json!(m.node));
    }
    o.insert("at".into(), at(m.at));
    if with_vec {
        o.insert("vec".into(), at(m.vec));
    }
    Value::Object(o)
}
fn post(p: &Post) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("maxVm".into(), maxat(&p.max_vm, true, false));
    o.insert("maxVmElem".into(), json!({"value": nj(p.max_vm_elem.value), "at": at(p.max_vm_elem.at)}));
    o.insert("maxDisp".into(), maxat(&p.max_disp, true, true));
    o.insert("minSafety".into(), nj(p.min_safety));
    o.insert("reaction".into(), arr(&p.reaction));
    o.insert("groupReactions".into(), p.group_reactions.as_ref().map_or(Value::Null, |g| Value::Array(g.iter().map(|r| arr(r)).collect())));
    o.insert("compliance".into(), nj(p.compliance));
    o.insert("vmNode".into(), s32(&p.vm_node));
    o.insert("vmElem".into(), s32(&p.vm_elem));
    o.insert("disp".into(), s32(&p.disp));
    o
}
fn summary(s: &fea::Summary) -> Value {
    json!({"elements": s.elements, "nodes": s.nodes, "h": s.h, "nx": s.nx, "ny": s.ny, "nz": s.nz, "oddRows": s.odd_rows, "volume": s.volume, "mass": s.mass, "dofs": s.dofs})
}
fn groups(g: &[fea::Group]) -> Value {
    Value::Array(g.iter().map(|x| json!({"type": x.kind, "nodes": summ(&usz(&x.nodes))})).collect())
}
fn study_out(r: &Study) -> Value {
    if r.kind == "modal" {
        return json!({"kind": "modal", "summary": summary(&r.summary), "freqs": arr(&r.freqs), "shape0": summ(&r.shapes[0])});
    }
    let mut o = Map::new();
    o.insert("kind".into(), json!("static"));
    o.insert("summary".into(), summary(&r.summary));
    o.insert("iterations".into(), json!(r.iterations));
    o.insert("converged".into(), json!(r.residual < 1e-7));
    o.insert("u".into(), summ(&r.u));
    o.insert("loadTotal".into(), arr(&r.load_total));
    let (c, l) = r.groups.as_ref().map_or((Vec::new(), Vec::new()), |g| g.clone());
    o.insert("groups".into(), json!({"constraints": groups(&c), "loads": groups(&l)}));
    if let Some(p) = &r.post {
        o.extend(post(p));
    }
    Value::Object(o)
}
fn temp(t: &Option<bk::TempInfo>) -> Value {
    match t {
        None => Value::Null,
        Some(t) => json!({"minDT": nj(t.min_dt), "maxDT": nj(t.max_dt), "time": t.time.map_or(Value::Null, nj),
            "heat": t.heat.as_ref().map_or(Value::Null, |(lo, hi, b)| json!({"minT": json!({"value": nj(lo.value), "at": at(lo.at)}), "maxT": json!({"value": nj(hi.value), "at": at(hi.at)}), "balance":
                {"items": arr(&b.items), "gen": nj(b.generation), "stored": nj(b.stored), "inflow": nj(b.inflow), "outflow": nj(b.outflow), "imbalance": nj(b.imbalance)}}))}),
    }
}
fn load_sets(job: &Value) -> Vec<Vec<fea::LoadSpec>> {
    job["loadSets"].as_array().map(|a| a.iter().map(|s| bcs_of(Some(&json!({"loads": s["loads"]}))).loads).collect()).unwrap_or_default()
}

#[test]
fn fea_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let job = &c["job"];
        let got: Result<Value, String> = match op {
            "study" => fea::solve_study(job, None, None).map(|r| study_out(&r)),
            "cases" => {
                let sets = load_sets(job);
                fea::solve_study_cases(job, Some(&sets), None, None).map(|v| Value::Array(v.iter().map(study_out).collect()))
            }
            "buckling" => bk::solve_buckling(job, None, None).map(|r| {
                json!({"summary": summary(&r.summary), "factors": arr(&r.factors), "shapes": Value::Array(r.shapes.iter().map(|s| summ(s)).collect()),
                    "converged": r.converged, "negative": r.negative.map_or(Value::Null, nj), "loadTotal": arr(&r.load_total),
                    "loadMagnitude": nj(r.load_magnitude), "preMaxVm": maxat(&r.pre_max_vm, true, false), "preMaxDisp": maxat(&r.pre_max_disp, true, true),
                    "reaction": arr(&r.reaction), "thermal": temp(&r.thermal)})
            }),
            "thermoStatic" => bk::solve_thermo_static(job, None, None).map(|r| {
                let mut o = Map::new();
                o.insert("kind".into(), json!("static"));
                o.insert("summary".into(), summary(&r.summary));
                o.insert("iterations".into(), json!(r.iterations));
                o.insert("u".into(), summ(&r.u));
                o.insert("loadTotal".into(), arr(&r.load_total));
                o.insert("thermal".into(), temp(&r.thermal));
                o.insert("dT".into(), r.dt.as_ref().map_or(Value::Null, |d| summ(d)));
                o.extend(post(&r.post));
                Value::Object(o)
            }),
            "typeWord" => Ok(json!({"fixed": fea::type_word("fixed"), "unknown": fea::type_word("zzz")})),
            "symEig" => {
                let (v, vec) = fea::sym_eig(&[4.0, 1.0, 0.5, 1.0, 3.0, 0.2, 0.5, 0.2, 2.0], 3);
                Ok(json!({"values": arr(&v), "vectors": arr(&vec)}))
            }
            "faceIndex" => {
                let f = vec![("a".to_string(), Some([0.0, 0.0, 0.0])), ("b".to_string(), None), ("a".to_string(), Some([5.0, 0.0, 0.0]))];
                Ok(json!([fea::face_index(&f, "a", Some([4.0, 0.0, 0.0])), fea::face_index(&[("a".to_string(), None)], "z", None)]))
            }
            "vonMises" => Ok(json!([fea::von_mises(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]), fea::von_mises(&[0.0; 6])])),
            other => Err(format!("unknown op {other}")),
        };
        compare(i, &format!("{op} {}", c["name"].as_str().unwrap_or("")), &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(400)]);
    assert!(cases.len() >= 35, "{} cases", cases.len());
}
