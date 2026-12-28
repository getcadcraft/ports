//! sheet-loft.js of PartCraft 0.17.0 against the JS: `tests/asm_sheet_loft_oracle.mjs` ran it under node and saved every
//! answer in `tests/data/sheet_loft_oracle.json`; each case is replayed here and compared, numbers at 1e-9 (relative).

mod fp19b;

use cc_part::jv;
use cc_part::sheet_loft as sl;
use cc_part::spline::P2;
use cc_part::vec::Frame;
use fp19b::replay;
use serde_json::Value;

const DATA: &str = include_str!("data/sheet_loft_oracle.json");

fn p2(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    [0, 1].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [0, 1, 2].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
fn err(e: &sl::LoftErr) -> Value {
    jv::obj(vec![("error", e.code.as_str().into())])
}
fn pts2(l: &[P2]) -> Value {
    Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())
}
fn seg_json(g: &sl::Seg, with_r: bool) -> Value {
    let ty = match g.ty {
        sl::SegTy::Line => "line",
        sl::SegTy::Arc => "arc",
        sl::SegTy::Curve => "curve",
    };
    let mut o = jv::obj(vec![("type", ty.into()), ("len", jv::num(g.len))]);
    if with_r {
        jv::set(&mut o, "r", if g.r.is_nan() { Value::Null } else { jv::num(g.r) });
    }
    let fr: &[f64] = if with_r { &[0.0, 0.25, 0.5, 0.8, 1.0] } else { &[0.0, 0.3, 1.0] };
    jv::set(&mut o, "pts", Value::Array(fr.iter().map(|f| jv::pt3(g.at(*f))).collect()));
    o
}
fn profile(sk: &Value, fr: &Value, tol: f64) -> Result<sl::Profile, sl::LoftErr> {
    sl::loft_profile(sk, &Frame::from_json(fr), tol)
}
fn opts_of<'a>(o: &Value, allow: &'a dyn Fn(f64) -> Value, seg_count: &'a dyn Fn(f64) -> f64) -> sl::LoftOpts<'a> {
    let opt = |k: &str| o.get(k).and_then(|v| jv::as_num(Some(v)));
    sl::LoftOpts {
        id: jv::s(o, "id").to_string(),
        tol: jv::n(o, "tol"),
        t: jv::n(o, "t"),
        r: jv::n(o, "r"),
        reverse: jv::is_true(o.get("reverse")),
        formed: jv::is_true(o.get("formed")),
        seam: o.get("seam").filter(|s| !s.is_null()).map(|s| sl::Seam { at: jv::n(s, "at"), gap: jv::n(s, "gap") }),
        start_a: opt("startA"),
        start_b: opt("startB"),
        flip_b: jv::is_true(o.get("flipB")),
        relief: jv::n(o, "relief"),
        allow,
        seg_count,
    }
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "loftProfile" => match profile(i.get("sk")?, i.get("frame")?, jv::n(i, "tol")) {
            Ok(p) => jv::obj(vec![
                ("closed", p.closed.into()),
                ("plane", jv::obj(vec![("o", jv::pt3(p.plane_o)), ("n", jv::pt3(p.plane_n))])),
                ("segs", Value::Array(p.segs.iter().map(|g| seg_json(g, true)).collect())),
            ]),
            Err(e) => err(&e),
        },
        "loftProfileSpline" => {
            match profile(i.get("sk")?, &Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] }.to_json(), 0.2) {
                Ok(p) => {
                    jv::obj(vec![("closed", p.closed.into()), ("segs", Value::Array(p.segs.iter().map(|g| seg_json(g, false)).collect()))])
                }
                Err(e) => err(&e),
            }
        }
        "loftPointAt" => {
            let p =
                profile(i.get("sk")?, &Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] }.to_json(), 0.2)
                    .ok()?;
            jv::pt3(sl::loft_point_at(&p, jv::n(i, "sh")))
        }
        "loftShareOf" => {
            let p =
                profile(i.get("sk")?, &Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] }.to_json(), 0.2)
                    .ok()?;
            let q = p3(i.get("q"));
            jv::num(sl::loft_share_of(&p.segs, [q[0] + 0.001, q[1] - 0.002, q[2] + 0.5]))
        }
        "chordCount" => {
            let p =
                profile(i.get("sk")?, &Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] }.to_json(), 0.2)
                    .ok()?;
            jv::num(sl::chord_count(&p.segs[0], jv::n(i, "f0"), jv::n(i, "f1"), jv::n(i, "tol")))
        }
        "ears" => {
            let poly: Vec<P2> = jv::arr(i.get("poly")).iter().map(|p| p2(Some(p))).collect();
            Value::Array(sl::ears(&poly).iter().map(|t| Value::Array(t.iter().map(|k| jv::unum(*k)).collect())).collect())
        }
        "crossesItself" => {
            let lp: Vec<P2> = jv::arr(i.get("loop")).iter().map(|p| p2(Some(p))).collect();
            sl::crosses_itself(&lp, jv::n(i, "eps")).into()
        }
        "buildLoft" => {
            let (a, b) = match (profile(i.get("ska")?, i.get("fa")?, 0.2), profile(i.get("skb")?, i.get("fb")?, 0.2)) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(e), _) | (_, Err(e)) => return Some(err(&e)),
            };
            let o = i.get("opts")?;
            // the oracle's allowance is fixed: inside radius 2, sheet 1.5
            let allow = move |theta: f64| {
                jv::obj(vec![("ba", jv::num(theta * (2.0 + 0.4 * 1.5))), ("deduction", jv::num(0.1 * theta)), ("from", "k".into())])
            };
            let seg_count = |theta: f64| f64::max(2.0, (theta / 0.2).ceil());
            match sl::build_loft(&a, &b, &opts_of(o, &allow, &seg_count)) {
                Ok(l) => jv::obj(vec![
                    ("panels", Value::Array(l.panels)),
                    ("bends", Value::Array(l.bends)),
                    ("verts", Value::Array(l.verts.iter().map(|p| jv::pt3(*p)).collect())),
                    ("tris", Value::Array(l.tris.iter().map(|t| Value::Array(t.iter().map(|k| jv::unum(*k)).collect())).collect())),
                    ("faceID", Value::Array(l.face_id.iter().map(|k| jv::unum(*k)).collect())),
                    ("surfs", Value::Array(l.surfs)),
                    ("outline", l.outline.map_or(Value::Null, |o| pts2(&o))),
                    ("chords", jv::unum(l.chords)),
                    ("fans", jv::unum(l.fans)),
                    ("reliefs", jv::unum(l.reliefs)),
                    ("closed", l.closed.into()),
                ]),
                Err(e) => err(&e),
            }
        }
        _ => return None,
    })
}

#[test]
fn sheet_loft_matches_the_js() {
    let (seen, bad) = replay(DATA, &run);
    assert!(bad.is_empty(), "{} of {seen} cases differ, first: {:?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
    assert!(seen > 120, "only {seen} cases");
}
