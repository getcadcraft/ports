// Oracle test for mep_model_pure (the pure part of mep-model.js and mep/fittings-catalog.js): the expected values come from
// the JavaScript (node tests/fp19f2_d_oracle.mjs tests/data/fp19f2_d_oracle.json <bimcraft-0.17.0 folder> <scratch dir>), never from the Rust.
mod fp19f_common;
use std::collections::HashMap;

use cc_bim::jsv::{get, jnum, jstr, num, sval};
use cc_bim::mep_model::{Run, RunEnd};
use cc_bim::mep_model_pure as mp;
use cc_bim::pipe_specs::SpecRegistry;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f2_d_oracle.json");

fn some(v: Option<&J>) -> Option<&J> {
    v.filter(|x| !x.is_null())
}
fn nf(v: Option<&J>) -> f64 {
    match v {
        None | Some(J::Null) => f64::NAN,
        other => num(other),
    }
}
fn s(v: Option<&J>) -> String {
    match v {
        Some(J::String(x)) => x.clone(),
        None | Some(J::Null) => String::new(),
        other => sval(other),
    }
}
fn run_of(j: &J) -> Run {
    let pts: Vec<[f64; 3]> = j
        .get("points")
        .and_then(J::as_array)
        .map(|a| a.iter().map(|p| [num(p.get(0)), num(p.get(1)), num(p.get(2))]).collect())
        .unwrap_or_default();
    let end =
        |i: usize| -> Option<RunEnd> { some(j.get("ends").and_then(|e| e.get(i))).map(|_| RunEnd { eq: "e".into(), port: "p".into() }) };
    Run {
        id: 0.0,
        guid: s(j.get("guid")),
        storey: None,
        kind: "pipe".into(),
        system: s(j.get("system")),
        points: pts,
        mat: String::new(),
        cls: String::new(),
        size: String::new(),
        shape: String::new(),
        flex: false,
        w: 0.0,
        h: 0.0,
        slope: num(j.get("slope")),
        flow: 0.0,
        role: String::new(),
        junction: None,
        valves: vec![],
        ends: [end(0), end(1)],
        instruments: vec![],
        instruments_set: false,
        insulation: 0.0,
        spool_max: 0.0,
        line: String::new(),
        open_why: String::new(),
        open_why_set: false,
        field_welds: vec![],
        catalogue: None,
        junction_set: false,
        no_fit: false,
        parts: vec![],
    }
}
fn jp3(p: [f64; 3]) -> J {
    json!([jnum(p[0]), jnum(p[1]), jnum(p[2])])
}
fn opt(v: Option<J>) -> J {
    v.unwrap_or(J::Null)
}
fn str_of(v: Option<&J>) -> &str {
    v.and_then(J::as_str).unwrap_or("")
}

fn run(doc: &J, name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    let a1 = a.get(1);
    let a2 = a.get(2);
    let a3 = a.get(3);
    let a4 = a.get(4);
    // the specs of the oracle, by id (as `specOfMaterial` finds them)
    let spec_of = |mat: &str| -> Option<J> { mat.strip_prefix("spec:").and_then(|id| doc["fixtures"]["specs"].get(id)).cloned() };
    Some(match name {
        "okMatChange" => jstr(mp::ok_mat_change(a0)),
        "okIndirect" => jstr(mp::ok_indirect(a0)),
        "okLeg" => jstr(mp::ok_leg(a0)),
        "okCoupling" => jstr(&mp::ok_coupling(a0)),
        "fixtureSweep" => jnum(mp::fixture_sweep(num(a0), num(a1))),
        "runEnds" => {
            let e = mp::run_ends(a0?);
            json!([jp3(e[0]), jp3(e[1])])
        }
        "runLen" => jnum(mp::run_len(a0?)),
        "runWordKey" => jstr(mp::run_word_key(a0?)),
        "carrierOf" => match a0.filter(|x| x.is_object()) {
            Some(r) => mp::carrier_of(r).map_or(J::Null, jstr),
            None => J::Null,
        },
        "doubleKey" => jstr(mp::double_key(a0.and_then(J::as_str), a1.and_then(J::as_str).unwrap_or("undefined"))),
        "systemColor" => {
            let look: HashMap<String, Option<String>> = a0
                .and_then(J::as_object)
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string))).collect())
                .unwrap_or_default();
            mp::system_color(&look, str_of(a1), str_of(a2)).map_or(J::Null, |c| jstr(&c))
        }
        "inlineLossOf" => mp::inline_loss_of(some(a0)),
        "CARRIER_CLASS" => mp::carrier_class(str_of(a0)),
        "nps" => opt(mp::nps(&sval(a0)).map(jnum)),
        "flange" => opt(mp::flange(&sval(a0), some(a1).map_or(150.0, |c| num(Some(c))))),
        "elbow" => opt(mp::elbow(&sval(a0), num(a1), str_of(a2))),
        "tee" => match (a0.and_then(J::as_str), a1.and_then(J::as_str)) {
            (Some(x), Some(y)) => opt(mp::tee(x, y)),
            _ => J::Null,
        },
        "reducer" => match (a0.and_then(J::as_str), a1.and_then(J::as_str)) {
            (Some(x), Some(y)) => opt(mp::reducer(x, y)),
            _ => J::Null,
        },
        "hasFittings" => J::Bool(mp::has_fittings(a0)),
        "specElbow" => opt(mp::spec_elbow(a0?, a1)),
        "specTee" => opt(mp::spec_tee(a0?, a1, a2)),
        "specReducer" => opt(mp::spec_reducer(a0?, a1, a2)),
        "catalogSize" => mp::catalog_size(a0?).map_or(J::Null, |x| jstr(&x)),
        "sameSpec" => J::Bool(mp::same_spec(a0?, a1?)),
        "reducerFit" => opt(mp::reducer_fit(a0?, a1?, &spec_of)),
        "teeFit" => opt(mp::tee_fit(a0?, a1?, a2.and_then(J::as_bool).unwrap_or(false), &spec_of)),
        "condensateTees" => {
            let runs: Vec<Run> = a0?.as_array()?.iter().map(run_of).collect();
            J::Array(mp::condensate_tees(&runs).iter().map(|(b, m)| json!([b, m])).collect())
        }
        "reseatTees" => {
            let mut runs: Vec<Run> = a0?.as_array()?.iter().map(run_of).collect();
            let tees = mp::condensate_tees(&runs);
            let ch = mp::reseat_tees(&mut runs, &tees);
            json!({ "changed": ch, "slopes": runs.iter().map(|r| jnum(r.slope)).collect::<Vec<_>>() })
        }
        "zUnder" => {
            let r = run_of(a0?);
            let q = a1?.as_array()?;
            let tol = if a2.and_then(J::as_str) == Some("inf") { f64::INFINITY } else { num(a2) };
            mp::z_under(&r, [num(q.first()), num(q.get(1)), num(q.get(2))], tol).map_or(J::Null, jnum)
        }
        "pipeForFlow" => {
            let mut reg = SpecRegistry::new();
            let raw: Vec<J> = doc["fixtures"]["raw"].as_array().cloned().unwrap_or_default();
            reg.set_model_specs(&raw);
            opt(mp::pipe_for_flow(str_of(a0), str_of(a1), nf(a2), nf(a3), str_of(a4), Some(&reg)))
        }
        "ductForFlow" => {
            let o = a0?;
            let u = some(get(o, "u")).map_or("in".to_string(), |x| sval(Some(x)));
            let h = some(get(o, "h")).map(|x| num(Some(x)));
            opt(mp::duct_for_flow(
                nf(get(o, "q")),
                nf(get(o, "rate")),
                &sval(get(o, "shape")),
                h,
                &u,
                get(o, "flex").and_then(J::as_bool).unwrap_or(false),
            ))
        }
        "ductLoss" => opt(mp::duct_loss(a0?, str_of(a1))),
        _ => return None,
    })
}

#[test]
fn fp19f2_d_mep_model_pure() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let args: Vec<J> = c["args"].as_array().cloned().unwrap_or_default();
        match run(&doc, f, &args) {
            None => bad.push(format!("case {i}: no Rust function for {f}")),
            Some(got) => {
                ran += 1;
                if let Err(e) = fp19f_common::same(&c["out"], &got, &format!("{f}#{i}")) {
                    let a = serde_json::to_string(&args).unwrap_or_default();
                    bad.push(format!("{e}\n    args {}", a.chars().take(300).collect::<String>()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), ran, bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(ran > 2000);
}
