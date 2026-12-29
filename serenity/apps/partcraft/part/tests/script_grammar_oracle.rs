//! script-grammar.js (0.17.0) against the JS: `tests/script_grammar_oracle.mjs` saved every answer.
//!   node tests/script_grammar_oracle.mjs <app dir> tests/data/script_grammar_oracle.json

mod fp19b;

use cc_part::jv;
use cc_part::script_grammar as G;
use fp19b::replay;
use serde_json::Value;

const DATA: &str = include_str!("data/script_grammar_oracle.json");

/// What `scriptFromJson` is given: the saved answer, or the long list `{ many: n }` of one-line statements.
fn answer(i: &Value) -> Value {
    if let Some(n) = i.get("many").and_then(Value::as_u64) {
        let st = jv::obj(vec![("kind", "kernel".into()), ("name", "exact".into())]);
        return Value::Array(vec![st; n as usize]);
    }
    if i.as_str() == Some("$undef") { Value::Null } else { i.clone() }
}

#[test]
fn script_grammar_matches_js() {
    let g = G::script_grammar();
    let schema_text = jv::stringify_pretty(&g.schema, 2) + "\n";
    let (seen, bad) = replay(DATA, &|f, i| {
        Some(match f {
            "gbnf" => g.gbnf.clone().into(),
            "schemaText" => schema_text.clone().into(),
            "version" => jv::num(g.version),
            "files" => {
                let files = G::grammar_files();
                Value::Array(
                    files
                        .iter()
                        .map(|x| {
                            let holds = if x.text == g.gbnf {
                                "gbnf"
                            } else if x.text == schema_text {
                                "schemaText"
                            } else {
                                "other"
                            };
                            jv::obj(vec![("name", x.name.into()), ("type", x.media.into()), ("holds", holds.into())])
                        })
                        .collect(),
                )
            }
            "lists" => jv::obj(vec![
                ("features", jv::strs(&G::GRAMMAR_FEATURES)),
                ("top", jv::strs(&G::GRAMMAR_TOP)),
                ("entities", jv::strs(&G::GRAMMAR_ENTITIES)),
                ("sketch", jv::strs(&G::GRAMMAR_SKETCH_WORDS)),
                ("relations", jv::strs(&G::GRAMMAR_RELATIONS)),
                ("dimensions", jv::strs(&G::GRAMMAR_DIMENSIONS)),
            ]),
            "scriptFromJson" => match G::script_from_json(&answer(i)) {
                Ok(t) if i.get("many").is_some() => jv::unum(t.len()),
                Ok(t) => t.into(),
                Err(e) => jv::obj(vec![("error", e.into())]),
            },
            "scriptFromJsonSyntax" => match G::script_from_json(&answer(i)) {
                Err(e) if e.starts_with("SyntaxError") => "SyntaxError".into(),
                _ => "no error".into(),
            },
            _ => return None,
        })
    });
    assert!(
        bad.is_empty(),
        "{} of {seen} mismatches:\n{}",
        bad.len(),
        bad.iter().take(10).map(|s| s.chars().take(300).collect::<String>()).collect::<Vec<_>>().join("\n")
    );
    assert!(seen >= 5);
}
