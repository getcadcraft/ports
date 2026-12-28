//! The representation sub-contexts the writer makes when a file lacks them (`ifc-place.js contexts()`): the identifier and
//! the type, then four derived attributes, then the parent, the scale, the view and the user view. A file with no FootPrint
//! used to get the six values in the first six places. `tests/data/writer_subcontext_oracle.json` is made by
//! `tests/writer_subcontext_oracle.mjs` (the 0.17.0 JavaScript under node).

mod common_e;

use cc_bim::draw::writer::W;
use common_e::{load, run_op};
use serde_json::json;

#[test]
fn missing_sub_contexts_are_written_as_the_javascript_writes_them() {
    let d = load("writer_subcontext_oracle.json");
    let text = d["text"].as_str().unwrap().to_string();
    for op in d["ops"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap();
        let key = op["key"].as_str().unwrap_or("").to_string();
        run_op(text.clone(), op, |w: &mut W<'_>| match name {
            "ctx-foot-twice" => {
                let a = w.ctx_of("foot")?;
                let b = w.ctx_of("foot")?;
                Ok(json!({ "a": a, "b": b }))
            }
            _ => Ok(json!({ "ctx": w.ctx_of(&key)? })),
        });
    }
}
