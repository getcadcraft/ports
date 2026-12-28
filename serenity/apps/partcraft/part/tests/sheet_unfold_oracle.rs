//! sheet-unfold.js of PartCraft 0.17.0 against the JS: `tests/asm_sheet_unfold_oracle.mjs` rebuilt each part under node
//! (real manifold-3d), saved what `flatFromRegen` reads (sheet state, mesh, statuses) with its flat pattern, and ran the pure
//! helpers on chosen and random inputs. Each case is replayed here, numbers at 1e-9 (relative).
//!   node tests/asm_sheet_unfold_oracle.mjs <app dir> tests/data/sheet_unfold_pure.json <manifold.js> pure
//!   node tests/asm_sheet_unfold_oracle.mjs <app dir> tests/data/sheet_unfold_flat<k>.json <manifold.js> flat:<k>:6

mod fp19b;

use cc_part::jv;
use cc_part::sheet_unfold as su;
use cc_part::spline::P2;
use fp19b::replay;
use serde_json::Value;
use std::collections::HashMap;

fn p2(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    [0, 1].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn pts(v: Option<&Value>) -> Vec<P2> {
    jv::arr(v).iter().map(|p| p2(Some(p))).collect()
}
fn pj(p: &[P2]) -> Value {
    Value::Array(p.iter().map(|q| jv::pt2(*q)).collect())
}
fn tri_json(t: &[[P2; 3]]) -> Value {
    Value::Array(t.iter().map(|x| pj(x)).collect())
}
fn tag_json(t: Option<su::Tag>) -> Value {
    match t {
        Some(su::Tag::Circle(c, r)) => jv::obj(vec![("c", jv::pt2(c)), ("r", jv::num(r))]),
        Some(su::Tag::Fit(f)) => jv::obj(vec![("fit", jv::num(f))]),
        None => Value::Null,
    }
}
fn segs_json(s: &[su::Sg]) -> Value {
    Value::Array(s.iter().map(|x| x.to_flat().to_json()).collect())
}
fn ok_area(segs: &[su::Sg], area: f64) -> Value {
    jv::obj(vec![("segs", segs_json(segs)), ("area", jv::num(area))])
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "split" => {
            let (l, r) = su::split(&pts(i.get("poly")), p2(i.get("a")), p2(i.get("b")));
            Value::Array(vec![pj(&l), pj(&r)])
        }
        "lessRects" => {
            let rects: Vec<Vec<P2>> = jv::arr(i.get("rects")).iter().map(|r| pts(Some(r))).collect();
            tri_json(&su::less_rects(&pts(i.get("tri")), &rects))
        }
        "simplify" => pj(&su::simplify(&pts(i.get("pts")), jv::n(i, "tol"))),
        "straightSegs" => segs_json(&su::straight_segs(&pts(i.get("pts")), jv::n(i, "tol"))),
        "insideSpan" => {
            let polys: Vec<Vec<P2>> = jv::arr(i.get("polys")).iter().map(|r| pts(Some(r))).collect();
            match su::inside_span(p2(i.get("p")), p2(i.get("d")), jv::n(i, "lo"), jv::n(i, "hi"), &polys) {
                Some(s) => jv::nums(&s),
                None => Value::Null,
            }
        }
        "overlaps" => {
            let polys: Vec<Vec<P2>> = jv::arr(i.get("polys")).iter().map(|r| pts(Some(r))).collect();
            su::overlaps(&polys, jv::n(i, "m")).into()
        }
        "earClip" => tri_json(&su::ear_clip(&pts(i.get("pts")))),
        "pointStore" => {
            let mut s = su::PointStore::new(jv::n(i, "M"));
            let ids: Vec<Value> = jv::arr(i.get("adds")).iter().map(|p| jv::unum(s.add(p2(Some(p))))).collect();
            jv::obj(vec![("ids", Value::Array(ids)), ("pts", pj(&s.pts))])
        }
        "boundaryPipeline" => {
            let m = jv::n(i, "M");
            let mut store = su::PointStore::new(m);
            let tris: Vec<[usize; 3]> = jv::arr(i.get("tris"))
                .iter()
                .map(|t| {
                    let p = pts(Some(t));
                    [store.add(p[0]), store.add(p[1]), store.add(p[2])]
                })
                .collect();
            let mut tags: HashMap<(usize, usize), su::Tag> = HashMap::new();
            for g in jv::arr(i.get("tags")) {
                let (a, b) = (store.add(p2(g.get("a"))), store.add(p2(g.get("b"))));
                tags.insert((a.min(b), a.max(b)), su::Tag::Circle(p2(g.get("c")), jv::n(g, "r")));
            }
            let edges = su::boundary(&tris, &store, m, &tags);
            let loops = su::chain_loops(&edges, &store.pts);
            let es: Vec<Value> =
                edges.iter().map(|e| jv::obj(vec![("i", jv::unum(e.i)), ("j", jv::unum(e.j)), ("tag", tag_json(e.tag))])).collect();
            let ls: Vec<Value> = loops
                .iter()
                .map(|l| {
                    let (s, a) = su::loop_segs(l, m);
                    jv::obj(vec![("area", jv::num(su::loop_area(l))), ("segs", ok_area(&s, a))])
                })
                .collect();
            jv::obj(vec![("edges", Value::Array(es)), ("loops", Value::Array(ls))])
        }
        "boundaryFit" => {
            let m = jv::n(i, "M");
            let mut store = su::PointStore::new(m);
            let ring: Vec<P2> = (0..40)
                .map(|k| {
                    let a = f64::from(k) / 40.0 * 2.0 * core::f64::consts::PI;
                    [5.0 * a.cos(), 5.0 * a.sin()]
                })
                .collect();
            let mut tris = Vec::new();
            for k in 0..40 {
                tris.push([store.add([0.0, 0.0]), store.add(ring[k]), store.add(ring[(k + 1) % 40])]);
            }
            let mut edges = su::boundary(&tris, &store, m, &HashMap::new());
            for e in &mut edges {
                e.tag = Some(su::Tag::Fit(0.01));
            }
            let loops = su::chain_loops(&edges, &store.pts);
            Value::Array(
                loops
                    .iter()
                    .map(|l| {
                        let (s, a) = su::loop_segs(l, m);
                        jv::obj(vec![("area", jv::num(su::loop_area(l))), ("segs", ok_area(&s, a))])
                    })
                    .collect(),
            )
        }
        "flatFromRegen" => {
            let part = i.get("part")?;
            let regen = i.get("regen")?;
            let found = su::sheet_state(part, regen);
            let fj = match &found {
                Some(f) => jv::obj(vec![
                    ("baseId", f.base.get("id").cloned().unwrap_or(Value::Null)),
                    ("stateT", f.state.and_then(|s| s.get("t").cloned()).unwrap_or(Value::Null)),
                ]),
                None => Value::Null,
            };
            let mut o = jv::obj(vec![("found", fj)]);
            if let Some(st) = found.as_ref().and_then(|f| f.state) {
                let g = su::gussets_flat(st);
                let p = su::bend_forms_flat(st);
                let aux = jv::obj(vec![
                    ("keyPoints", pj(&su::key_points(st))),
                    ("gussets", Value::Array(g.iter().map(|x| jv::obj(vec![("rect", pj(&x.rect)), ("form", x.form.clone())])).collect())),
                    (
                        "pressed",
                        Value::Array(
                            p.iter()
                                .map(|x| {
                                    jv::obj(vec![
                                        ("rect", pj(&x.rect)),
                                        ("fill", Value::Array(x.fill.iter().map(|t| pj(t)).collect())),
                                        ("cuts", Value::Array(x.cuts.clone())),
                                        ("form", x.form.clone()),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                    ("slits", Value::Array(su::slit_lines(part, regen, st))),
                ]);
                jv::set(&mut o, "aux", aux);
            } else {
                jv::set(&mut o, "aux", Value::Null);
            }
            let strict = jv::obj(vec![
                (
                    "rows",
                    Value::Array(vec![jv::obj(vec![
                        ("name", "x".into()),
                        ("r", jv::num(5.0)),
                        ("f", jv::num(30.0)),
                        ("h", jv::num(20.0)),
                    ])]),
                ),
                ("use", jv::num(0.0)),
                ("stock", jv::obj(vec![("w", jv::num(10.0)), ("h", jv::num(10.0))])),
                ("stretch", jv::num(0.0)),
            ]);
            let chk = |lim: Option<&Value>| {
                let mut c = cc_part::sheet_check::check_sheet_metal(part, Some(regen), lim, None);
                let has = jv::truthy(c.get("flat"));
                jv::set(&mut c, "flat", if has { true.into() } else { Value::Null });
                c
            };
            jv::set(&mut o, "check", chk(None));
            jv::set(&mut o, "checkStrict", chk(Some(&strict)));
            match su::flat_from_regen(part, regen) {
                Ok(f) => jv::set(&mut o, "flat", f),
                Err(e) => jv::set(&mut o, "error", e.into()),
            }
            o
        }
        _ => return None,
    })
}

fn go(data: &str) {
    let (n, bad) = replay(data, &run);
    assert!(bad.is_empty(), "{} of {n} cases differ:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    assert!(n > 0);
}

#[test]
fn pure_helpers() {
    go(include_str!("data/sheet_unfold_pure.json"));
}
#[test]
fn flats_0() {
    go(include_str!("data/sheet_unfold_flat0.json"));
}
#[test]
fn flats_1() {
    go(include_str!("data/sheet_unfold_flat1.json"));
}
#[test]
fn flats_2() {
    go(include_str!("data/sheet_unfold_flat2.json"));
}
#[test]
fn flats_3() {
    go(include_str!("data/sheet_unfold_flat3.json"));
}
#[test]
fn flats_4() {
    go(include_str!("data/sheet_unfold_flat4.json"));
}
#[test]
fn flats_5() {
    go(include_str!("data/sheet_unfold_flat5.json"));
}
