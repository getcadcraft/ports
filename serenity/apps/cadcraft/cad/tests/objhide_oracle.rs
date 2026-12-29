//! objhide.rs and `Doc::visible` (objhide.js, doc.js; CadCraft 0.17.0) against the JavaScript. `tests/data/objhide_oracle.json` was made
//! by `node objhide_oracle.mjs > objhide_oracle.json`: four scripts of hide / isolate / show / unhide / count / erase / space changes;
//! after each step the hidden set, the version, the events and `visible` of every object of the open space are compared.

use cc_cad::Doc;
use cc_cad::doc::DocEvent;
use cc_cad::objhide::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/objhide_oracle.json");

fn ids(v: &Value) -> Vec<u64> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default()
}

#[test]
fn hiding_matches_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let mut steps = 0;
    for (name, rec) in o["scripts"].as_object().unwrap() {
        let mut d = Doc::new();
        d.load(&o["src"]);
        let mut ev = 0usize;
        for (i, st) in rec.as_array().unwrap().iter().enumerate() {
            let w = format!("{name} step {i} {} {}", st["op"], st["ids"]);
            let list = ids(&st["ids"]);
            let r: Option<usize> = match st["op"].as_str().unwrap() {
                "hide" => Some(hide_objects(&mut d, &list)),
                "isolate" => Some(isolate_objects(&mut d, &list)),
                "show" => Some(show_objects(&mut d, &list)),
                "unhide" => Some(unhide_all(&mut d)),
                "count" => Some(hidden_count(&mut d)),
                "erase" => {
                    d.change("x", |d| {
                        for &i in &list {
                            d.remove(i)?;
                        }
                        Ok(())
                    })
                    .unwrap();
                    None
                }
                "layout" => {
                    d.set_space(Some("Sheet"));
                    None
                }
                _ => {
                    d.set_space(None);
                    None
                }
            };
            ev += d.drain_events().iter().filter(|e| **e == DocEvent::OrsHidden).count();
            assert_eq!(r.map_or(Value::Null, |n| json!(n)), st["r"], "{w}: result");
            let mut hidden: Vec<u64> = d.ors_hidden.iter().flatten().copied().collect();
            hidden.sort_unstable();
            let want = if d.ors_hidden.is_some() { json!(hidden) } else { Value::Null };
            assert_eq!(want, st["hidden"], "{w}: hidden");
            assert_eq!(json!(d.ors_hidden_version), st["ver"], "{w}: version");
            assert_eq!(json!(ev), st["ev"], "{w}: events");
            let vis: Vec<Value> = d.entities().map(|e| json!([e.id, d.visible(e)])).collect();
            assert_eq!(Value::Array(vis), st["vis"], "{w}: visible");
            let mvis: Vec<Value> = d.model().map(|e| json!([e.id, d.visible(e)])).collect();
            assert_eq!(Value::Array(mvis), st["mvis"], "{w}: model visible");
            steps += 1;
        }
    }
    assert!(steps > 40);
}
