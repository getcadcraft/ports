//! `cleanBcfGuid` of model.js and `bcfMovedOn` of slip.js (0.17.0) against the JS run under Node. The fresh ids are random in the JS: the data says "@new" for a reply
//! whose id was replaced. Oracle: `MP_APP=<MarkupCraft 0.17.0 app folder> node tests/oracle_js/o_bcf_moved.mjs tests/data/bcf_moved_017_oracle.json`.

use cc_markup::bcf_moved::{bcf_moved_on, clean_bcf_guid};
use cc_markup::model::Reply;
use serde_json::Value;

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn id_of(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}
fn reply(v: &Value) -> Reply {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Reply { id: id_of(&v["id"]), author: s("author"), date: s("date"), text: s("text"), kind: s("kind"), status: s("status"), photo: None }
}

#[test]
fn guids_and_moving_on() {
    let o: Value = serde_json::from_str(include_str!("data/bcf_moved_017_oracle.json")).expect("oracle");
    let mut strings = 0;
    for c in list(&o["clean"]) {
        if let Some(v) = c[0].as_str().filter(|v| *v != "@undef") {
            assert_eq!(clean_bcf_guid(v).as_deref(), c[1].as_str(), "clean {v:?}");
            strings += 1;
        }
    }
    assert_eq!(strings, 11);
    let mut moved = 0;
    for m in list(&o["moved"]) {
        let name = m["name"].as_str().unwrap_or("");
        let replies: Vec<Reply> = list(&m["replies"]).iter().map(reply).collect();
        let mut n = 0;
        let got = bcf_moved_on(m["bcfGuid"].as_str(), &replies, &mut || {
            n += 1;
            format!("@new{n}")
        });
        match (&m["r"], got) {
            (Value::Null, None) => {}
            (want, Some(g)) => {
                moved += 1;
                assert!(want["bcfGuid"].is_null(), "{name}");
                let w = list(&want["replies"]);
                assert_eq!(g.replies.len(), w.len(), "{name}");
                for (x, y) in g.replies.iter().zip(&w) {
                    let fresh = y["id"] == "@new";
                    assert_eq!(x.id.starts_with("@new"), fresh, "{name}: {}", x.id);
                    if !fresh {
                        assert_eq!(x, &reply(y), "{name}");
                    }
                    assert_eq!(
                        (&x.author, &x.text),
                        (&y["author"].as_str().unwrap_or("").to_string(), &y["text"].as_str().unwrap_or("").to_string()),
                        "{name}"
                    );
                }
            }
            (w, g) => panic!("{name}: {w} vs {g:?}"),
        }
    }
    assert_eq!(moved, 4);
}
