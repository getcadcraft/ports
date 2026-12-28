//! `patchesOf` and `curvedShadow` of sheet-projcut.js (PartCraft 0.17.0) against the JS: `tests/asm_sheet_patches_oracle.mjs`
//! ran them under node on pieces of built sheets and saved shadows (summarised), edges and the maps back sampled on the
//! shadow; each case is replayed here, numbers at 1e-9 (relative).
//!   node tests/asm_sheet_patches_oracle.mjs <app dir> tests/data/sheet_patches_oracle.json <manifold.js>

mod fp19b;

use cc_part::jv;
use cc_part::sheet_projcut as sp;
use cc_part::spline::P2;
use fp19b::replay;
use serde_json::Value;

const DATA: &str = include_str!("data/sheet_patches_oracle.json");

fn p2(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    [0, 1].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [0, 1, 2].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn area(l: &[P2]) -> f64 {
    sp::area2(l)
}
fn sum_sh(loops: &[Vec<P2>]) -> Value {
    let col = |f: &dyn Fn(&Vec<P2>) -> Value| Value::Array(loops.iter().map(f).collect());
    jv::obj(vec![
        ("n", jv::unum(loops.len())),
        ("pts", col(&|l| jv::unum(l.len()))),
        ("area", col(&|l| jv::num(area(l)))),
        ("first", col(&|l| l.first().map_or(Value::Null, |p| jv::pt2(*p)))),
        ("last", col(&|l| l.last().map_or(Value::Null, |p| jv::pt2(*p)))),
        ("sx", col(&|l| jv::num(l.iter().map(|p| p[0]).sum()))),
        ("sy", col(&|l| jv::num(l.iter().map(|p| p[1]).sum()))),
    ])
}
fn frame(i: &Value) -> sp::Frame3 {
    let f = i.get("F").unwrap_or(&Value::Null);
    sp::Frame3 { o: p3(f.get("o")), x: p3(f.get("x")), y: p3(f.get("y")) }
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    let pc = i.get("pc")?;
    let th = jv::n(i, "th");
    Some(match fname {
        "curvedShadow" => {
            let q = sp::curved_shadow(pc, frame(i), th);
            let mut o = sum_sh(&q);
            jv::set(&mut o, "q0", q.first().map_or(Value::Null, |l| Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())));
            jv::set(&mut o, "qn", q.last().map_or(Value::Null, |l| Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())));
            o
        }
        "patchesOf" => {
            let (patches, edges) = sp::patches_of(pc, frame(i), p3(i.get("d")), th);
            let ps: Vec<Value> = patches
                .iter()
                .map(|p| {
                    let pts: Vec<P2> = p.shadow.iter().flatten().copied().collect();
                    let step = (pts.len() as f64 / 12.0).ceil().max(1.0) as usize;
                    let mut probes: Vec<P2> = pts.iter().enumerate().filter(|(k, _)| k % step == 0).map(|(_, q)| *q).collect();
                    let n = pts.len() as f64;
                    probes.push(pts.iter().fold([0.0, 0.0], |s, q| [s[0] + q[0] / n, s[1] + q[1] / n]));
                    let back: Vec<Value> = probes
                        .iter()
                        .map(|q| match (p.back)(*q) {
                            Some(b) => jv::obj(vec![("p", jv::pt2(b.p)), ("lam", jv::num(b.lam))]),
                            None => Value::Null,
                        })
                        .collect();
                    jv::obj(vec![
                        ("step", jv::num(p.step)),
                        ("rule", p.rule.into()),
                        ("shadow", sum_sh(&p.shadow)),
                        ("back", Value::Array(back)),
                    ])
                })
                .collect();
            let es: Vec<Value> = edges.iter().map(|e| jv::obj(vec![("a", jv::pt2(e.a)), ("b", jv::pt2(e.b))])).collect();
            jv::obj(vec![("patches", Value::Array(ps)), ("edges", Value::Array(es))])
        }
        _ => return None,
    })
}

#[test]
fn patches_and_curved_shadows() {
    let (n, bad) = replay(DATA, &run);
    assert!(bad.is_empty(), "{} of {n} cases differ:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    assert!(n > 100);
}
