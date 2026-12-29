//! lisp_curve.rs (lisp/curve.js, CadCraft 0.17.0) against the JavaScript. `tests/data/lisp_curve_oracle.json` was made by
//! `node lisp_curve_oracle.mjs <0.17.0 app dir> > data/lisp_curve_oracle.json`; inputs and expected results both come from it.
use cc_cad_geom::lisp_curve::*;
use serde_json::Value;

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())), "{what}: {a} vs {b}");
}

#[test]
fn lisp_curve_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/lisp_curve_oracle.json")).unwrap();
    let ents = all["ents"].as_object().unwrap();
    let mut n = 0;
    for c in all["cases"].as_array().unwrap() {
        let (name, op) = (c["name"].as_str().unwrap(), c["op"].as_str().unwrap());
        let args = c["args"].as_array().unwrap();
        let e = ents[name].as_object().unwrap();
        let what = format!("{name} {op} {}", c["args"]);
        let got = curve_call(e, op, args);
        let want = &c["out"];
        match (&got, want) {
            (Answer::Nil, Value::Null) => {}
            (Answer::Bool(b), Value::Bool(w)) => assert_eq!(b, w, "{what}"),
            (Answer::Num(x), Value::Number(w)) => close(*x, w.as_f64().unwrap(), &what),
            (Answer::Point(p), Value::Array(w)) => {
                assert_eq!(w.len(), 3, "{what}");
                for (i, q) in p.iter().enumerate() {
                    close(*q, w[i].as_f64().unwrap(), &format!("{what} [{i}]"));
                }
            }
            (Answer::Error(m), Value::Object(w)) => assert_eq!(*m, w["error"].as_str().unwrap(), "{what}"),
            // a non-finite number the oracle wrote as text
            (Answer::Num(x), Value::String(w)) => assert_eq!(x.is_nan(), w == "NaN", "{what}: {x} vs {w}"),
            _ => panic!("{what}: got {got:?} want {want}"),
        }
        n += 1;
    }
    assert!(n > 3000);
}
