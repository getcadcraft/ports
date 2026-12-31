//! ramp-rules.js and model-tabs.js (BimCraft 0.17.0) against the JavaScript. Expected values are recorded by the Node oracle in
//! data/fp22_b2_ramps_oracle.json:
//!   node tests/fp22_b2_ramps_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::jsv::{jnum, jstr, num, truthy};
use cc_bim::model_tabs as mt;
use cc_bim::ramp_rules as rr;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b2_ramps_oracle.json");

fn layout(v: &J) -> Option<rr::Layout> {
    if !truthy(Some(v)) {
        return None;
    }
    let pieces = v.get("pieces").and_then(J::as_array).map(|a| {
        a.iter()
            .map(|p| rr::Piece {
                kind: p["kind"].as_str().unwrap_or("").into(),
                z0: num(p.get("z0")),
                z1: num(p.get("z1")),
                s0: num(p.get("s0")),
                s1: num(p.get("s1")),
            })
            .collect()
    });
    Some(rr::Layout {
        error: truthy(v.get("error")),
        curve: truthy(v.get("curve")),
        slope: num(v.get("slope")),
        pieces: pieces.unwrap_or_default(),
    })
}
fn checks(c: &[rr::Check]) -> J {
    J::Array(c.iter().map(rr::Check::to_json).collect())
}
fn values_of(v: &J) -> rr::RuleValues {
    let g = |k: &str| num(v.get(k));
    rr::RuleValues {
        slope: g("slope"),
        flight_rise: g("flightRise"),
        landing: g("landing"),
        width: g("width"),
        handrail_rise: g("handrailRise"),
        handrail_length: g("handrailLength"),
        edge: g("edge"),
    }
}
fn strings(v: &J) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}
fn tab_j(t: &mt::Tab) -> J {
    let id = if t.id.starts_with("tab-") { "NEW" } else { t.id.as_str() };
    json!({ "id": id, "name": t.name, "from": t.from, "parked": null, "renamed": t.renamed })
}
fn state(s: &mt::TabSet) -> J {
    json!({ "tabs": s.tabs.iter().map(tab_j).collect::<Vec<_>>(), "front": s.front_id, "size": s.size(), "full": s.full() })
}

fn run(f: &str, a: &[J]) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let rise = a.get(2).and_then(J::as_f64).unwrap_or(0.0);
    Some(Ok(match f {
        "RULE_SETS" => json!({
            "sets": rr::RULE_SETS.iter().map(|s| {
                let mut o = json!({ "id": s.id, "nameKey": s.name_key, "values": s.values.to_json(), "sourceKey": s.source_key });
                if s.own { o["own"] = J::Bool(true); }
                o
            }).collect::<Vec<_>>(),
            "own": rr::OWN_START.to_json(),
            "drive": { "slope": rr::DRIVE_START_SLOPE, "driveMax": rr::DRIVE_START_DRIVE_MAX, "easing": rr::DRIVE_START_EASING },
            "kinds": rr::KINDS, "fields": rr::RULE_FIELDS,
        }),
        "isKind" => J::Bool(a0.as_str().is_some_and(rr::is_kind)),
        "ruleSetOf" => {
            let s = rr::rule_set_of(a0.as_str().unwrap_or(""));
            let mut o = json!({ "id": s.id, "nameKey": s.name_key, "values": s.values.to_json(), "sourceKey": s.source_key });
            if s.own {
                o["own"] = J::Bool(true);
            }
            o
        }
        "rulesFor" => rr::rules_for(&a0).to_json(),
        "handrailsNeeded" => J::Bool(rr::handrails_needed(&values_of(&a0), num(a.get(1)), num(a.get(2)))),
        "rampChecks" => checks(&rr::ramp_checks(&a0, layout(&a1).as_ref(), rise)),
        "failedChecks" => checks(&rr::failed_checks(&a0, layout(&a1).as_ref(), rise)),
        "rampVerdict" => {
            let (ok, rules, failed) = rr::ramp_verdict(&a0, layout(&a1).as_ref(), rise);
            json!({ "ok": ok, "rules": checks(&rules), "failed": checks(&failed) })
        }
        "copyName" => {
            let word = a.get(2).and_then(J::as_str).unwrap_or("copy");
            jstr(&mt::copy_name(a0.as_str().unwrap_or(""), &strings(&a1), word))
        }
        "TabSet" => {
            let mut s = mt::TabSet::new();
            let mut log = Vec::new();
            let mut n = 0;
            for o in a0.as_array().cloned().unwrap_or_default() {
                let id = o["id"].as_str().unwrap_or("");
                let r = match o["op"].as_str().unwrap_or("") {
                    "add" => {
                        let arg = &o["arg"];
                        let mut mk = || {
                            n += 1;
                            format!("tab-{n}")
                        };
                        s.add(arg["id"].as_str(), arg["name"].as_str().unwrap_or(""), arg["from"].as_str(), &mut mk).map_or(J::Null, tab_j)
                    }
                    "rename" => J::Bool(s.rename(id, o["name"].as_str().unwrap_or(""))),
                    "move" => J::Bool(s.move_tab(id, o["to"].as_f64().unwrap_or(f64::NAN))),
                    "remove" => s.remove(id).map_or(J::Null, |t| jstr(&t.id)),
                    "front" => {
                        s.front_id = Some(id.to_string());
                        s.front().map_or(J::Null, |t| jstr(&t.id))
                    }
                    "get" => s.get(id).map_or(J::Null, |t| jstr(&t.id)),
                    _ => return None,
                };
                log.push(json!({ "r": r, "state": state(&s) }));
            }
            J::Array(log)
        }
        "recoveryOrder" => J::Array(mt::recovery_order(&a0.as_array().cloned().unwrap_or_default(), &a1)),
        "sameFile" => J::Bool(mt::same_file(&a0, &a1)),
        "compareTables" => mt::compare_tables(&a0, &a1),
        _ => return None,
    }))
}

#[test]
fn ramp_rules_and_tabs_match_the_javascript() {
    let _ = jnum(0.0);
    let bad = fp22_b2_common::check(DOC, 560, &run);
    assert!(bad.is_empty(), "{} failures, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
