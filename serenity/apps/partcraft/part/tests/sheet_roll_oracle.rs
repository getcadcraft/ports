//! sheet-roll.js of PartCraft 0.17.0 against the JS: `tests/asm_sheet_roll_oracle.mjs` ran it under node and saved every
//! answer in `tests/data/sheet_roll_oracle.json`; each case is replayed here and compared, numbers at 1e-9 (relative).

mod fp19b;

use cc_part::jv;
use cc_part::sheet_roll as sr;
use cc_part::sheet_roll::{Piece, RollErr};
use cc_part::spline::P2;
use fp19b::replay;
use serde_json::Value;

const DATA: &str = include_str!("data/sheet_roll_oracle.json");

fn err(e: &RollErr) -> Value {
    jv::obj(vec![("error", e.code.as_str().into())])
}
fn pieces(v: Option<&Value>) -> Vec<Piece> {
    jv::arr(v).iter().map(Piece::from_json).collect()
}
fn chain_json(l: &[Piece]) -> Value {
    Value::Array(l.iter().map(|p| p.to_json("chain")).collect())
}
fn p2(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    [0, 1].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [0, 1, 2].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn allow(th: f64) -> impl Fn(f64, f64) -> Value {
    move |theta, ri| jv::obj(vec![("ba", jv::num(theta * (ri + 0.4 * th))), ("deduction", jv::num(0.1 * theta)), ("from", "k".into())])
}
fn plain(p: &Piece, with_angles: bool) -> Value {
    let mut o = jv::obj(vec![("type", if p.arc { "arc" } else { "line" }.into())]);
    if p.arc {
        jv::set(&mut o, "c", jv::pt2(p.c));
        jv::set(&mut o, "r", jv::num(p.r));
    }
    if !(p.arc && !with_angles) {
        jv::set(&mut o, "a", jv::pt2(p.a));
        jv::set(&mut o, "b", jv::pt2(p.b));
    }
    if p.arc {
        jv::set(&mut o, "a0", jv::num(p.a0));
        jv::set(&mut o, "sw", jv::num(p.sw));
    }
    o
}
fn neutral(p: &Piece) -> Value {
    if p.arc {
        jv::obj(vec![("type", "arc".into()), ("c", jv::pt2(p.c)), ("r", jv::num(p.r)), ("a0", jv::num(p.a0)), ("sw", jv::num(p.sw))])
    } else {
        jv::obj(vec![("type", "line".into()), ("a", jv::pt2(p.a)), ("b", jv::pt2(p.b))])
    }
}
fn section_of(i: &Value) -> Result<(Vec<Piece>, sr::Section, f64), RollErr> {
    let (side, r, th) = (jv::n(i, "side"), jv::n(i, "r"), jv::n(i, "th"));
    let drawn = sr::fillet_chain(&pieces(i.get("mer")), side, r, th)?;
    let a = allow(th);
    let sec = sr::thick_section(&drawn, side, th, jv::n(i, "kk"), &a, jv::n(i, "res"))?;
    Ok((drawn, sec, th))
}
fn tri_json(t: Option<sr::RollTri>) -> Value {
    match t {
        None => Value::Null,
        Some(sr::RollTri::One(p)) => Value::Array(p.iter().map(|q| jv::pt2(*q)).collect()),
        Some(sr::RollTri::Many(m)) => {
            jv::obj(vec![("many", Value::Array(m.iter().map(|t| Value::Array(t.iter().map(|q| jv::pt2(*q)).collect())).collect()))])
        }
    }
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "sketchChain" => match sr::sketch_chain(i.get("sk")?) {
            Ok(c) => chain_json(&c),
            Err(e) => err(&e),
        },
        "toMeridian" => match sr::sketch_chain(i.get("sk")?).and_then(|c| sr::to_meridian(&c, p2(i.get("o2")), p2(i.get("d2")))) {
            Ok(c) => chain_json(&c),
            Err(e) => err(&e),
        },
        "defaultSide" => {
            let c = sr::sketch_chain(i.get("sk")?).and_then(|c| sr::to_meridian(&c, p2(i.get("o2")), p2(i.get("d2"))));
            match c {
                Ok(c) => jv::num(sr::default_side(&c)),
                Err(e) => err(&e),
            }
        }
        "filletChain" => match sr::fillet_chain(&pieces(i.get("mer")), jv::n(i, "side"), jv::n(i, "r"), jv::n(i, "th")) {
            Ok(c) => Value::Array(c.iter().map(|p| p.to_json("travel")).collect()),
            Err(e) => err(&e),
        },
        "thickSection" => match section_of(i) {
            Ok((_, s, th)) => {
                let _ = th;
                jv::obj(vec![
                    ("total", jv::num(s.total)),
                    ("minX", jv::num(s.min_x)),
                    ("loop", Value::Array(s.lp.iter().map(|p| jv::pt2(*p)).collect())),
                    (
                        "pieces",
                        Value::Array(
                            s.pieces
                                .iter()
                                .map(|p| {
                                    jv::obj(vec![
                                        ("a", p.a.to_json("travel")),
                                        ("b", plain(&p.b, true)),
                                        ("neutral", neutral(&p.neutral)),
                                        ("len", jv::num(p.len)),
                                        ("s0", jv::num(p.s0)),
                                        ("ri", p.ri.map_or(Value::Null, jv::num)),
                                        ("theta", jv::num(p.theta)),
                                        ("nx", if p.nx.is_nan() { Value::Null } else { jv::num(p.nx) }),
                                        ("corner", p.corner.into()),
                                        ("al", p.al.clone().unwrap_or(Value::Null)),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ])
            }
            Err(e) => err(&e),
        },
        "unrollOf" => match section_of(i) {
            Ok((_, s, th)) => {
                let a = allow(th);
                match sr::unroll_of(&s, jv::s(i, "mode"), jv::n(i, "ur"), jv::n(i, "ul"), jv::n(i, "theta"), th, &a) {
                    Ok(u) => u.to_json(),
                    Err(e) => err(&e),
                }
            }
            Err(e) => err(&e),
        },
        "rollFlat" => jv::pt2(sr::roll_flat(&sr::RollPiece::from_json(i.get("pc")?), jv::n(i, "phi"), jv::n(i, "y"))),
        "rollUnflat" => jv::nums(&sr::roll_unflat(&sr::RollPiece::from_json(i.get("pc")?), p2(i.get("p")))),
        "rollKeyPoints" => Value::Array(sr::roll_key_points(&sr::RollPiece::from_json(i.get("pc")?)).iter().map(|p| jv::pt2(*p)).collect()),
        "rollCircle" => match sr::roll_circle(&sr::RollPiece::from_json(i.get("pc")?), p2(i.get("p")), p2(i.get("q"))) {
            None => Value::Null,
            Some((c, r)) => jv::obj(vec![("c", jv::pt2(c)), ("r", jv::num(r))]),
        },
        "rollSpot" => jv::pt3(sr::roll_spot(i.get("pc")?)),
        "rollMatcher" => {
            let m = sr::roll_matcher(i.get("pc")?, jv::n(i, "th"), jv::n(i, "tol"));
            let ps: Vec<[f64; 3]> = jv::arr(i.get("ps")).iter().map(|p| p3(Some(p))).collect();
            let n = i.get("n").filter(|v| !v.is_null()).map(|v| p3(Some(v)));
            tri_json(m.tri(&ps, n, p3(i.get("cen"))))
        }
        "acrossSeam" => {
            let raw: Vec<P2> = jv::arr(i.get("raw")).iter().map(|p| p2(Some(p))).collect();
            tri_json(Some(sr::across_seam(raw)))
        }
        "rollEnd" | "rollEndNone" => {
            if fname == "rollEndNone" {
                return Some(
                    sr::roll_end(
                        &jv::obj(vec![("t", jv::num(1.0)), ("pieces", Value::Array(vec![jv::obj(vec![("k", "panel".into())])]))]),
                        [0.0; 3],
                        [1.0, 0.0, 0.0],
                        1e-4,
                    )
                    .unwrap_or(Value::Null),
                );
            }
            sr::roll_end(i.get("st")?, p3(i.get("a")), p3(i.get("b")), jv::n(i, "tol")).unwrap_or(Value::Null)
        }
        _ => return None,
    })
}

#[test]
fn sheet_roll_matches_the_js() {
    let (seen, bad) = replay(DATA, &run);
    assert!(bad.is_empty(), "{} of {seen} cases differ, first: {:?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
    assert!(seen > 800, "only {seen} cases");
}
