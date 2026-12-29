//! (XDSIZE …) of cc-lisp against the JavaScript (app/lisp/cadfns.js, CadCraft 0.17.0). `tests/data/xdsize_oracle.json` was made by
//! `node xdsize_oracle.mjs > xdsize_oracle.json`: lists of every shape, bad lists and a wrong number of arguments.

use std::cell::RefCell;
use std::rc::Rc;

use cc_lisp::value::lstr;
use serde_json::Value;

const ORACLE: &str = include_str!("data/xdsize_oracle.json");

#[test]
fn xdsize_matches_the_javascript() {
    let cases: Vec<Value> = serde_json::from_str(ORACLE).unwrap();
    for c in &cases {
        let src = c["src"].as_str().unwrap();
        let out = Rc::new(RefCell::new(String::new()));
        let o = Rc::clone(&out);
        let mut l = cc_lisp::new_lisp(None, Rc::new(move |s: &str| o.borrow_mut().push_str(s)));
        let r = cc_lisp::block_on(l.eval_text(&lstr(src))).expect("no host: one poll finishes");
        assert_eq!(r.ok, c["ok"].as_bool().unwrap(), "{src}");
        if r.ok {
            assert_eq!(l.show(&r.value, true), c["value"].as_str().unwrap(), "{src}");
        }
        // the JavaScript prints "; error: …" through `out`; the port's printed text for an error is checked as a whole
        assert_eq!(out.borrow().trim_end(), c["printed"].as_str().unwrap().trim_end(), "{src}");
    }
}
