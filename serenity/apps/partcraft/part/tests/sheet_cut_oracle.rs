//! The pure helpers of sheet-flatcut.js and sheet-projcut.js of PartCraft 0.17.0 against the JS:
//! `tests/asm_sheet_cut_oracle.mjs` ran them under node (real manifold-3d wasm for the region) and saved every answer in
//! `tests/data/sheet_cut_oracle.json`; each case is replayed here and compared, numbers at 1e-9 (relative).

mod fp19b;

use cc_part::jv;
use cc_part::sheet_flatcut as fc;
use cc_part::sheet_projcut as pc;
use cc_part::spline::P2;
use fp19b::replay;
use serde_json::Value;

const DATA: &str = include_str!("data/sheet_cut_oracle.json");

fn p2(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    [0, 1].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [0, 1, 2].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn pts(v: Option<&Value>) -> Vec<P2> {
    jv::arr(v).iter().map(|p| p2(Some(p))).collect()
}
fn pts_json(l: &[P2]) -> Value {
    Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())
}
fn circ(v: &Value) -> (P2, f64) {
    (p2(v.get("c")), jv::n(v, "r"))
}
fn flat_cuts(v: Option<&Value>) -> Vec<fc::FlatCut> {
    jv::arr(v)
        .iter()
        .map(|c| fc::FlatCut {
            corners: pts(c.get("corners")),
            circles: jv::arr(c.get("circles")).iter().map(circ).collect(),
            lines: jv::arr(c.get("lines"))
                .iter()
                .map(|l| (p2(l.as_array().and_then(|a| a.first())), p2(l.as_array().and_then(|a| a.get(1)))))
                .collect(),
        })
        .collect()
}
fn band(v: Option<&Value>) -> pc::Band {
    let s = v.unwrap_or(&Value::Null);
    pc::Band {
        o: p3(s.get("O")),
        a: p3(s.get("A")),
        e1: p3(s.get("e1")),
        e2: p3(s.get("e2")),
        z0: jv::n(s, "z0"),
        z1: jv::n(s, "z1"),
        r0: jv::n(s, "r0"),
        r1: jv::n(s, "r1"),
    }
}
fn drawn_json(d: &fc::Drawn) -> Value {
    jv::obj(vec![
        ("loops", Value::Array(d.loops.iter().map(|l| pts_json(l)).collect())),
        ("circles", Value::Array(d.circles.iter().map(|(c, r)| jv::obj(vec![("c", jv::pt2(*c)), ("r", jv::num(*r))])).collect())),
        ("lines", Value::Array(d.lines.iter().map(|(a, b)| Value::Array(vec![jv::pt2(*a), jv::pt2(*b)])).collect())),
        ("corners", pts_json(&d.corners)),
    ])
}
fn failed(m: String) -> Value {
    jv::obj(vec![("error", format!("fail:{m}").into())])
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "wallPoint" => jv::pt3(fc::wall_point(i.get("pc")?, jv::n(i, "th"), jv::n(i, "phi"), jv::n(i, "y"), jv::n(i, "h"))),
        "finenessR" => jv::num(fc::fineness(jv::n(i, "r"))),
        "flatPieces" => Value::Array(fc::flat_pieces(i)),
        "drawn" => match fc::drawn(i.get("sk")?) {
            Ok(d) => drawn_json(&d),
            Err(m) => failed(m),
        },
        "region" => match fc::drawn(i.get("sk")?) {
            Ok(d) => {
                let cs = fc::region(&d.loops)?;
                let (lo, hi) = cs.bounds();
                jv::obj(vec![
                    ("area", jv::num(cs.area())),
                    ("min", jv::nums(&lo)),
                    ("max", jv::nums(&hi)),
                    ("verts", jv::unum(cs.num_vert())),
                    ("empty", cs.is_empty().into()),
                ])
            }
            Err(m) => failed(m),
        },
        "divided" => pts_json(&fc::divided(&pts(i.get("lp")), jv::n(i, "max"))),
        "divided2" => pts_json(&pc::divided(&pts(i.get("lp")), jv::n(i, "max"))),
        "area2" => jv::num(pc::area2(&pts(i.get("lp")))),
        "ccw" => pts_json(&pc::ccw(&pts(i.get("lp")))),
        "ccwProbe" => {
            let mut l = pts(i.get("lp"));
            l.push([3.0, 3.0]);
            l.push([4.0, 4.0]);
            jv::pt2(pc::ccw_probe(&l))
        }
        "pointIn" => pc::point_in(&pts(i.get("lp")), p2(i.get("p"))).into(),
        "coverage" => {
            let tris: Vec<Vec<[f64; 3]>> =
                jv::arr(i.get("tris")).iter().map(|t| jv::arr(Some(t)).iter().map(|p| p3(Some(p))).collect()).collect();
            let (step, gaps) = fc::coverage(&tris, &|p| p[1].atan2(p[0]));
            jv::obj(vec![("step", jv::num(step)), ("gaps", Value::Array(gaps.iter().map(|g| jv::nums(g)).collect()))])
        }
        "snapToCutsP" => jv::pt2(fc::snap_to_cuts(&flat_cuts(i.get("flatCuts")), p2(i.get("p")), jv::n(i, "tol"))),
        "cutCircle" => match fc::cut_circle(&flat_cuts(i.get("flatCuts")), p2(i.get("a")), p2(i.get("b"))) {
            None => Value::Null,
            Some((c, r)) => jv::obj(vec![("c", jv::pt2(c)), ("r", jv::num(r))]),
        },
        "fitRun" => Value::Array(pc::fit_run(&pts(i.get("pts")), jv::n(i, "tol")).iter().map(pc::Fit::to_json).collect()),
        "snapToProjected" => {
            let segs: Option<Vec<(P2, P2)>> = i.get("segs").filter(|v| !v.is_null()).map(|v| {
                jv::arr(Some(v))
                    .iter()
                    .map(|s| (p2(s.as_array().and_then(|a| a.first())), p2(s.as_array().and_then(|a| a.get(1)))))
                    .collect()
            });
            jv::pt2(pc::snap_to_projected(segs.as_deref(), p2(i.get("p")), jv::n(i, "tol")))
        }
        "onProjected" => {
            let cuts: Vec<pc::ProjCut> = jv::arr(i.get("proj"))
                .iter()
                .map(|c| pc::ProjCut {
                    proj: jv::is_true(c.get("proj")),
                    loops: jv::arr(c.get("loops")).iter().map(|l| pts(Some(l))).collect(),
                    tol: jv::n(c, "tol"),
                })
                .collect();
            match pc::on_projected(&cuts, p2(i.get("a")), p2(i.get("b")), jv::n(i, "tol")) {
                None => Value::Null,
                Some(t) => jv::obj(vec![("fit", jv::num(t))]),
            }
        }
        "bendBand" => pc::bend_band(i.get("pc")?, jv::n(i, "th"), jv::n(i, "h")).to_json(),
        "rollBands" => {
            Value::Array(pc::roll_bands(i.get("pc")?).iter().map(|b| jv::obj(vec![("y0", jv::num(b[0])), ("y1", jv::num(b[1]))])).collect())
        }
        "rollBand" => {
            let b = i.get("b")?;
            pc::roll_band(i.get("pc")?, jv::n(i, "th"), jv::n(i, "h"), [jv::n(b, "y0"), jv::n(b, "y1")]).to_json()
        }
        "rollRadius" => jv::num(pc::roll_radius(i.get("pc")?)),
        "bandPoint" => jv::pt3(pc::band_point(&band(i.get("S")), jv::n(i, "th"), jv::n(i, "tau"))),
        "silhouettes" => jv::nums(&pc::silhouettes(&band(i.get("S")), p3(i.get("d")), jv::n(i, "a"), jv::n(i, "b"))),
        "edgeOnAt" => pc::edge_on_at(&band(i.get("S")), p3(i.get("d")), jv::n(i, "th")).into(),
        "hitBand" => match pc::hit_band(&band(i.get("S")), p3(i.get("q")), p3(i.get("d")), jv::n(i, "a"), jv::n(i, "b")) {
            None => Value::Null,
            Some(h) => jv::obj(vec![("th", jv::num(h.th)), ("tau", jv::num(h.tau)), ("lam", jv::num(h.lam)), ("off", jv::num(h.off))]),
        },
        "flipSign" => jv::num(pc::flip_sign(&*map_of(jv::s(i, "k")))),
        "paramSense" => {
            let f = map_of(jv::s(i, "k"));
            jv::num(pc::param_sense(&|q| Some(f(q)), &pts(i.get("lp"))))
        }
        "paramSenseMiss" => {
            let f = map_of(jv::s(i, "k"));
            jv::num(pc::param_sense(&|q| if q[0] > 1.0 { None } else { Some(f(q)) }, &pts(i.get("lp"))))
        }
        _ => return None,
    })
}

fn map_of(k: &str) -> Box<dyn Fn(P2) -> P2> {
    match k {
        "keep" => Box::new(|q| [q[0] * 2.0, q[1] + 1.0]),
        "mirror" => Box::new(|q| [-q[0], q[1]]),
        "rot" => Box::new(|q| [q[1], q[0]]),
        "shear" => Box::new(|q| [q[0] + q[1], q[1]]),
        _ => Box::new(|q| [q[0].cos() * (3.0 + q[1]), q[0].sin() * (3.0 + q[1])]),
    }
}

#[test]
fn sheet_cut_helpers_match_the_js() {
    let (seen, bad) = replay(DATA, &run);
    assert!(bad.is_empty(), "{} of {seen} cases differ, first: {:?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
    assert!(seen > 700, "only {seen} cases");
}
