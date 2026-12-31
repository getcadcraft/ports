//! expr17.rs (expr.js 0.17.0: the full expression language with lookup()) against the JavaScript, case by case: the parse (error text
//! and position, the names used, the tree), the value, `literal`, `format_number`, `rename_in`, `rename_in_lookups`.
//! Expected values come from the JavaScript, in data/expr17_oracle.json:
//!   node tests/expr17_oracle.mjs tests/data/expr17_oracle.json <bimcraft-0.17.0 release folder>
use cc_bim::expr17::{self as x, Ast, Opts};
use serde_json::{Value as J, json};

fn close(a: &J, b: &J) -> bool {
    match (a, b) {
        (J::Number(p), J::Number(q)) => {
            let (p, q) = (p.as_f64().unwrap_or(f64::NAN), q.as_f64().unwrap_or(f64::NAN));
            (p - q).abs() <= 1e-9 * p.abs().max(q.abs()).max(1.0)
        }
        (J::Array(p), J::Array(q)) => p.len() == q.len() && p.iter().zip(q).all(|(a, b)| close(a, b)),
        (J::Object(p), J::Object(q)) => p.len() == q.len() && p.iter().all(|(k, v)| q.get(k).is_some_and(|w| close(v, w))),
        _ => a == b,
    }
}
fn num(v: f64) -> J {
    if v.is_finite() {
        json!(v)
    } else {
        let t = if v.is_nan() {
            "NaN"
        } else if v > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        };
        json!({ "nonfinite": t })
    }
}
fn shape(n: &Ast) -> J {
    match n {
        Ast::Num { v, name } => {
            let mut o = json!({ "k": "num", "v": num(*v) });
            if let (Some(nm), Some(m)) = (name, o.as_object_mut()) {
                m.insert("name".into(), json!(nm));
            }
            o
        }
        Ast::Var { name, pos } => json!({ "k": "var", "name": name, "pos": pos }),
        Ast::Neg(a) => json!({ "k": "neg", "a": shape(a) }),
        Ast::Not(a) => json!({ "k": "not", "a": shape(a) }),
        Ast::Logic { op, a, b } => json!({ "k": "logic", "op": op, "a": shape(a), "b": shape(b) }),
        Ast::Cmp { op, a, b } => json!({ "k": "cmp", "op": op, "a": shape(a), "b": shape(b) }),
        Ast::Bin { op, a, b, pos } => {
            let mut o = json!({ "k": "bin", "op": op, "a": shape(a), "b": shape(b) });
            if let (Some(p), Some(m)) = (pos, o.as_object_mut()) {
                m.insert("pos".into(), json!(p));
            }
            o
        }
        Ast::Call { name, args, pos } => {
            json!({ "k": "call", "name": name, "args": args.iter().map(shape).collect::<Vec<_>>(), "pos": pos })
        }
        Ast::Str { v, pos, len } => json!({ "k": "str", "v": v, "pos": pos, "len": len }),
        Ast::Lookup { table, column, keys, pos } => {
            json!({ "k": "lookup", "table": shape(table), "column": shape(column), "keys": keys.iter().map(shape).collect::<Vec<_>>(), "pos": pos })
        }
    }
}

struct Vals(Vec<(String, f64)>);
impl x::Values for Vals {
    fn get(&self, name: &str) -> Option<f64> {
        self.0.iter().find(|(k, _)| k == name).map(|(_, v)| *v)
    }
}

#[test]
fn the_expression_language_matches_the_javascript() {
    let o: J = serde_json::from_str(include_str!("data/expr17_oracle.json")).expect("oracle json");
    let vals = Vals(o["vals"].as_object().expect("vals").iter().map(|(k, v)| (k.clone(), v.as_f64().unwrap_or(f64::NAN))).collect());
    let words: Vec<String> = o["words"].as_array().expect("words").iter().filter_map(|w| w.as_str().map(String::from)).collect();
    let cases = o["cases"].as_array().expect("cases");
    assert!(cases.len() > 300);
    let mut lookups_seen = 0;
    for c in cases {
        let src = c["src"].as_str().expect("src");
        let names: Option<Vec<String>> = c["names"].as_array().map(|a| a.iter().filter_map(|w| w.as_str().map(String::from)).collect());
        let opts = if c["lookup"] == json!(true) { Opts::lookup(words.clone()) } else { Opts::default() };
        let why = format!("{src:?} lookup={}", c["lookup"]);
        let r = x::parse_with(src, names.as_deref(), &opts);
        if let Some(e) = c.get("err") {
            let er = r.expect_err(&why);
            assert_eq!(json!(er.message), *e, "{why}");
            assert_eq!(er.pos.map_or(J::Null, |p| json!(p)), c["pos"], "{why}");
            continue;
        }
        let p = r.unwrap_or_else(|e| panic!("{why}: {e:?}"));
        assert_eq!(json!(p.uses), c["uses"], "{why}");
        assert!(close(&shape(&p.ast), &c["ast"]), "{why}: {} vs {}", shape(&p.ast), c["ast"]);
        let lk = |n: &Ast, ev: &dyn Fn(&Ast) -> Result<f64, x::ExprError>| -> Result<f64, x::ExprError> {
            let Ast::Lookup { keys, .. } = n else { return Ok(0.0) };
            let mut s = 100.0;
            for k in keys {
                s += match k {
                    Ast::Str { v, .. } => v.encode_utf16().count() as f64,
                    Ast::Var { .. } => 1000.0,
                    other => ev(other)?,
                };
            }
            Ok(s)
        };
        let v = if opts.lookup { x::evaluate_with(&p.ast, &vals, Some(&lk)) } else { x::evaluate(&p.ast, &vals) };
        match (v, c.get("value"), c.get("eerr")) {
            (Ok(v), Some(w), _) => assert!(close(&num(v), w), "{why}: {v} vs {w}"),
            (Err(e), _, Some(m)) => {
                assert_eq!(json!(e.message), *m, "{why}");
                assert_eq!(e.pos.map_or(J::Null, |p| json!(p)), c["epos"], "{why}");
            }
            (r, w, e) => panic!("{why}: {r:?} vs {w:?} {e:?}"),
        }
        if opts.lookup {
            let got: Vec<J> = x::lookups_in(&p.ast)
                .iter()
                .filter_map(|n| match n {
                    Ast::Lookup { table, column, keys, .. } => match (&**table, &**column) {
                        (Ast::Str { v: t, .. }, Ast::Str { v: cc, .. }) => Some(json!([t, cc, keys.len()])),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            assert_eq!(json!(got), c["lookups"], "{why}");
            lookups_seen += got.len();
        }
    }
    assert!(lookups_seen > 20);
}

#[test]
fn literal_format_and_renames_match_the_javascript() {
    let o: J = serde_json::from_str(include_str!("data/expr17_oracle.json")).expect("oracle json");
    for r in o["lit"].as_array().expect("lit") {
        let got = x::literal(r[0].as_str().expect("src"));
        assert!(close(&got.map_or(J::Null, |v| json!(v)), &r[1]), "literal {}", r[0]);
    }
    for r in o["fmt"].as_array().expect("fmt") {
        let v = match &r[0] {
            J::String(s) => match s.as_str() {
                "NaN" => f64::NAN,
                "Infinity" => f64::INFINITY,
                _ => f64::NEG_INFINITY,
            },
            n => n.as_f64().expect("number"),
        };
        assert_eq!(json!(x::format_number(v)), r[1], "format_number {}", r[0]);
    }
    for r in o["ren"].as_array().expect("ren") {
        assert_eq!(
            json!(x::rename_in(r[0].as_str().expect("s"), r[1].as_str().expect("f"), r[2].as_str().expect("t"))),
            r[3],
            "rename_in {}",
            r[0]
        );
    }
    for r in o["renl"].as_array().expect("renl") {
        let col = r[2].as_str();
        assert_eq!(
            json!(x::rename_in_lookups(r[0].as_str().expect("s"), r[1].as_str().expect("t"), col, r[3].as_str().expect("to"))),
            r[4],
            "rename_in_lookups {}",
            r[0]
        );
    }
}
