//! Every builtin the 0.17.0 interpreter has after `createLisp()` is bound in `cc_lisp::new_lisp`.
//! `tests/data/builtin_names_oracle.json` was made by `node builtin_names_oracle.mjs <0.17.0 app dir> > data/builtin_names_oracle.json`
//! (all `Builtin` values of the interpreter's globals, with no drawing side).

use std::rc::Rc;

#[test]
fn every_builtin_of_the_reference_is_bound() {
    let o: serde_json::Value = serde_json::from_str(include_str!("data/builtin_names_oracle.json")).unwrap();
    let l = cc_lisp::new_lisp(None, Rc::new(|_: &str| {}));
    let have: std::collections::HashSet<String> = l.bound_symbols().into_iter().map(|s| l.name(s).to_uppercase()).collect();
    let missing: Vec<&str> = o["names"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).filter(|n| !have.contains(*n)).collect();
    // reactors.js (the vlr- functions, MW.789) is ported (src/reactors.rs): nothing is missing.
    assert!(missing.is_empty(), "builtins of the reference that the Rust interpreter does not bind: {missing:?}");
}
