//! tji-table.js (BimCraft 0.17.0) against the JavaScript, on made-up tables (not a maker's numbers) kept in the oracle file
//! data/fp22_b2_tji_oracle.json:
//!   node tests/fp22_b2_tji_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::jsv::jstr;
use cc_bim::tji_table as tj;
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::rc::Rc;

const DOC: &str = include_str!("data/fp22_b2_tji_oracle.json");

fn table_of(doc: &J, name: &J) -> Option<tj::Table> {
    let n = name.as_str()?;
    tj::parse_tji_table(doc["tables"].get(n)?).ok()
}
fn errs(e: &[tj::TjiErr]) -> J {
    J::Array(e.iter().map(tj::TjiErr::to_json).collect())
}
fn word(k: &str, f: Option<&J>) -> String {
    format!("{k}{}", f.map_or(String::new(), |x| serde_json::to_string(x).unwrap_or_default()))
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    Some(Ok(match f {
        "parseTjiTable" => {
            let input = doc["tables"].get(a0.as_str()?)?;
            match tj::parse_tji_table(input) {
                Ok(t) => json!({ "ok": true, "table": t.to_json() }),
                Err(e) => json!({ "ok": false, "errors": errs(&e) }),
            }
        }
        "pickTji" => {
            let t = table_of(doc, &a0);
            let g = |k: &str| a1.get(k).and_then(J::as_f64).unwrap_or(f64::NAN);
            match tj::pick_tji(t.as_ref(), g("span"), g("spacing"), a1.get("caseId").and_then(J::as_str).unwrap_or("\u{0}none")) {
                Ok(p) => {
                    json!({ "ok": true, "series": p.series, "depth": p.depth, "size": p.size, "max": p.max, "spacing": p.spacing, "caseId": p.case_id })
                }
                Err(e) => e.to_json(),
            }
        }
        "tjiMaxSpan" => {
            let t = table_of(doc, &a0);
            let r = tj::tji_max_span(
                t.as_ref(),
                a1.as_str().unwrap_or(""),
                a.get(2)?.as_f64()?,
                a.get(3).and_then(J::as_str).unwrap_or("\u{0}none"),
            );
            match r {
                Some((span, c)) => {
                    json!({ "span": span, "case": { "id": c.id, "live": c.live, "dead": c.dead, "deflection": c.deflection, "bearing": c.bearing, "note": c.note } })
                }
                None => J::Null,
            }
        }
        "tjiAssumptions" => tj::tji_assumptions(&table_of(doc, &a0)?, a1.as_str().unwrap_or("\u{0}none"))?.to_json(),
        "tjiStatement" => {
            let t = table_of(doc, &a0)?;
            let w = |k: &str, f: Option<&J>| word(k, f);
            json!(tj::tji_statement(&t, a1.as_str().unwrap_or("\u{0}none"), &w))
        }
        "active" => {
            let mut s = tj::ActiveTji::new();
            let seen: Rc<RefCell<Vec<J>>> = Rc::new(RefCell::new(Vec::new()));
            let sink = Rc::clone(&seen);
            let h = s.on_active_tji(Box::new(move |a| sink.borrow_mut().push(a.map_or(J::Null, |(_, c)| jstr(c)))));
            let mut log = vec![J::Null, jstr(&s.active_tji_key())];
            let state = |s: &tj::ActiveTji, seen: &Rc<RefCell<Vec<J>>>| {
                let a = s.active_tji();
                json!({ "case": a.map(|x| x.1), "id": a.map(|x| x.0.id.clone()), "key": s.active_tji_key(), "seen": *seen.borrow() })
            };
            let mut handle = Some(h);
            for o in a0.as_array().cloned().unwrap_or_default() {
                match o["op"].as_str().unwrap_or("") {
                    "set" => {
                        let t = o.get("table").and_then(|n| table_of(doc, n));
                        s.set_active_tji(t, o.get("c").and_then(J::as_str));
                    }
                    "off" => {
                        if let Some(h) = handle.take() {
                            s.off_active_tji(h);
                        }
                    }
                    _ => return None,
                }
                log.push(state(&s, &seen));
            }
            J::Array(log)
        }
        _ => return None,
    }))
}

#[test]
fn tji_tables_match_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 480, &run);
    assert!(bad.is_empty(), "{} failures, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
