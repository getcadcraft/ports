//! cs-lex.js (0.17.0) against the JS: `tests/cs_lex_oracle.mjs` saved every answer.
//!   node tests/cs_lex_oracle.mjs <app dir> tests/data/cs_lex_oracle.json

mod fp19b;

use cc_part::cs_lex as L;
use cc_part::jv;
use fp19b::replay;
use serde_json::Value;

const DATA: &str = include_str!("data/cs_lex_oracle.json");

fn tok(t: &L::Token) -> Value {
    let value = match &t.value {
        L::TokValue::Num(x) => jv::num(*x),
        L::TokValue::Text(s) => s.as_str().into(),
        L::TokValue::Null => Value::Null,
    };
    let mut o = vec![
        ("type", Value::from(t.kind.name())),
        ("value", value),
        ("line", jv::unum(t.line)),
        ("col", jv::unum(t.col)),
        ("space", Value::Bool(t.space)),
    ];
    if t.auto {
        o.push(("auto", Value::Bool(true)));
    }
    jv::obj(o)
}

fn lexed(src: &str, file: Option<&str>) -> Result<Vec<L::Token>, Value> {
    L::lex(src, file).map_err(|e| {
        jv::obj(vec![
            ("err", e.message.into()),
            ("line", jv::unum(e.line)),
            ("col", jv::unum(e.col)),
            ("file", e.file.map_or(Value::Null, Value::String)),
        ])
    })
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "lex" => {
            let file = i.get("file").and_then(Value::as_str);
            // the JS call `lex(s, '')` passes the empty string; `lex(s)` passes null
            match lexed(jv::s(i, "src"), file) {
                Ok(t) => jv::obj(vec![("toks", Value::Array(t.iter().map(tok).collect()))]),
                Err(e) => e,
            }
        }
        "lexCount" => {
            let big: String = (0..300).map(|k| format!("v{k} = [{k} {} -{k}]; % c\n", k + 1)).collect();
            let t = L::lex(&big, None).ok()?;
            jv::obj(vec![
                ("n", jv::unum(t.len())),
                ("last", tok(t.last()?)),
                ("mid", tok(t.get(1000)?)),
                ("autos", jv::unum(t.iter().filter(|x| x.auto).count())),
            ])
        }
        _ => return None,
    })
}

#[test]
fn cs_lex_matches_js() {
    let (seen, bad) = replay(DATA, &|f, i| run(f, i));
    assert!(bad.is_empty(), "{} of {seen} mismatches:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(seen > 180);
}
