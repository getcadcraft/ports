//! view-copies.js (BimCraft 0.17.0): readCopies, copyRoot, annotationKey, canDepend, isCopySource, projectedKind. Expected values come from
//! the JavaScript, recorded in data/fp20_b2_copies_oracle.json by:
//!   node tests/fp20_b2_copies_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
//! The model text in it is the adoption fixture with 24 records written into CadCraft_CalloutViews by the JavaScript's own writer.
mod common_e;
use std::collections::HashSet;

use cc_bim::draw::writer::W;
use cc_bim::view_copies as vc;
use common_e::{close, load, open};
use serde_json::{Value as J, json};

fn set(v: &J) -> HashSet<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

#[test]
fn copies_are_read_and_followed_as_in_the_javascript() {
    let d = load("fp20_b2_copies_oracle.json");
    let mut api = open(d["text"].as_str().unwrap().to_string());
    let mut w = W::new(&mut api).unwrap();
    let copies = vc::read_copies(&mut w).unwrap();
    close(&J::Array(copies.clone()), &d["copies"], "readCopies");
    assert_eq!(copies.len(), 13);
    let callouts = d["callouts"].as_array().unwrap();
    let (levels, secs) = (set(&d["levels"]), set(&d["secs"]));
    let mut found = 0;
    for r in d["roots"].as_array().unwrap() {
        let id = r["id"].as_str().unwrap();
        let got = |l: &HashSet<String>, s: Option<&HashSet<String>>| vc::copy_root(&copies, callouts, id, l, s).unwrap_or(J::Null);
        found += usize::from(!got(&levels, None).is_null());
        close(&got(&levels, None), &r["any"], &format!("copyRoot {id}"));
        close(&got(&levels, Some(&secs)), &r["sec"], &format!("copyRoot sections {id}"));
        close(&got(&HashSet::new(), None), &r["nolevels"], &format!("copyRoot no levels {id}"));
    }
    assert!(found >= 6, "{found}");
    for k in d["keys"].as_array().unwrap() {
        assert_eq!(json!(vc::annotation_key(&copies, k["id"].as_str().unwrap())), k["v"], "annotationKey {}", k["id"]);
    }
}

#[test]
fn views_are_told_apart_as_in_the_javascript() {
    let d = load("fp20_b2_copies_oracle.json");
    let copies = d["copies"].as_array().unwrap();
    for c in d["depend"].as_array().unwrap() {
        assert_eq!(json!(vc::can_depend(c["key"].as_str().unwrap(), copies)), c["v"], "canDepend {}", c["key"]);
    }
    for c in d["src"].as_array().unwrap() {
        let k = c["key"].as_str().unwrap();
        assert_eq!(json!(vc::is_copy_source(k)), c["copy"], "isCopySource {k:?}");
        assert_eq!(json!(vc::projected_kind(k)), c["projected"], "projectedKind {k:?}");
    }
}
