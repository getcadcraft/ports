//! cam-posts-builtin.js against the JS (`tests/cam_posts_builtin_a2_oracle.mjs`): the six post texts, `canned`, `postCopy`,
//! `blankPost` and `samplePostProgram`, byte for byte; every built-in post also parses.

mod a2_common;
use a2_common::replay;
use cc_part::cam_postdef::parse_post;
use cc_part::cam_posts_builtin as b;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_posts_builtin_a2_oracle.json");

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    Ok(match f {
        "builtin" => {
            let mut o = jv::obj(vec![]);
            for k in b::BUILTIN_KINDS {
                jv::set(&mut o, k, b::builtin_post(k).unwrap_or("").into());
            }
            o
        }
        "canned" => b::canned(jv::truthy(i.get("w")), jv::truthy(i.get("l"))).into(),
        "postCopy" => b::post_copy(jv::s(i, "kind"), jv::s(i, "id"), jv::s(i, "name"))?.into(),
        "blankPost" => b::blank_post(jv::s(i, "id"), jv::s(i, "name")).into(),
        "samplePostProgram" => b::sample_post_program(),
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn builtin_posts_match_the_js() {
    let (n, bad) = replay(DATA, &|f, i| match answer(f, i) {
        // the JS throws a plain Error for an unknown post
        Err(e) if e.starts_with("postCopy") => Err(e),
        other => other,
    });
    assert!(n > 40, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
    for k in b::BUILTIN_KINDS {
        assert!(parse_post(b::builtin_post(k).unwrap_or("")).is_ok(), "{k} does not parse");
    }
}
