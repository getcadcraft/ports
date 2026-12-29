// Oracle test for mep_write::plan_layout / plan_run (planLayout of mep-model.js 0.17.0) on the cases of the layout oracle (the JavaScript's
// layoutFit through `planLayout`: the runs' catalogue mark, the fall-back to the run's own sizes where a leg is too short for the fittings
// table, and the refusal): expected values come from the JavaScript (node tests/fp19f3_layout_oracle.mjs tests/data/fp19f3_layout_oracle.json
// <bimcraft-0.17.0 folder>, the cases without a spooled run, where planLayout is layoutFit), never from the Rust.
mod fp19f_common;
use std::collections::HashSet;

use cc_bim::mep_layout::{LayoutPart, LayoutResult};
use cc_bim::mep_model::{Run, RunEnd, RunValve};
use cc_bim::mep_write::{plan_layout, plan_run};
use cc_bim::pipe_specs::SpecRegistry;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f3_layout_oracle.json");

fn s(v: &J) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
fn run_of(j: &J) -> Run {
    let pts: Vec<[f64; 3]> = j["points"].as_array().map(|a| a.iter().map(|p| [f(&p[0]), f(&p[1]), f(&p[2])]).collect()).unwrap_or_default();
    let end = |i: usize| j["ends"][i].as_bool().unwrap_or(false).then(|| RunEnd { eq: "EQ".into(), port: "p".into() });
    Run {
        id: 0.0,
        guid: s(&j["guid"]),
        storey: None,
        kind: s(&j["kind"]),
        system: s(&j["system"]),
        points: pts,
        mat: s(&j["mat"]),
        cls: s(&j["cls"]),
        size: s(&j["size"]),
        shape: s(&j["shape"]),
        flex: false,
        w: f(&j["w"]),
        h: f(&j["h"]),
        slope: f(&j["slope"]),
        flow: 0.0,
        role: "branch".into(),
        junction: j["junction"].as_str().map(str::to_string),
        valves: j["valves"]
            .as_array()
            .map(|a| a.iter().map(|v| RunValve { s: f(&v["s"]), kind: s(&v["kind"]), fam: None, kpa: None }).collect())
            .unwrap_or_default(),
        ends: [end(0), end(1)],
        instruments: Vec::new(),
        instruments_set: false,
        insulation: 0.0,
        spool_max: 0.0,
        line: String::new(),
        open_why: String::new(),
        open_why_set: false,
        field_welds: Vec::new(),
        catalogue: j["catalogue"].as_bool().map(|_| j["catalogue"] == true),
        junction_set: false,
        no_fit: false,
        parts: Vec::new(),
    }
}
fn sec(s: &cc_bim::mep_model::Section) -> J {
    json!({ "label": s.label, "w": s.w, "h": s.h })
}
fn ports(p: &LayoutPart) -> J {
    J::Array(p.ports().iter().map(|q| json!({ "p": q.p, "out": q.out, "flow": q.flow })).collect())
}
fn part(p: &LayoutPart) -> J {
    let mut v = match p {
        LayoutPart::Segment { a, b, d, wd, .. } => json!({ "kind": "segment", "a": a, "b": b, "d": d, "wd": wd }),
        LayoutPart::Bend { b, wd, fit, .. } => {
            json!({ "kind": "bend", "p0": b.p0, "p1": b.p1, "center": b.center, "n": b.n, "th": b.th, "T": b.t,
            "R": b.r, "d1": b.d1, "d2": b.d2, "wd": wd, "fit": fit })
        }
        LayoutPart::Reducer { a, b, d, wd, from, to, fit, .. } => {
            json!({ "kind": "reducer", "a": a, "b": b, "d": d, "wd": wd, "from": sec(from), "to": sec(to), "fit": fit })
        }
        LayoutPart::Valve { a, b, d, wd, valve, .. } => json!({ "kind": "valve", "a": a, "b": b, "d": d, "wd": wd, "valve": valve.kind }),
        LayoutPart::Tee {
            form, angle, ext, down, fix_why, face, double, fit, at, d, bd, m, mb, wd, branch_guid, branch_sec, a, b, ..
        } => {
            let mut t = json!({ "kind": "tee", "form": form, "angle": angle, "at": at, "d": d, "bd": bd, "m": m, "mb": mb, "wd": wd,
                "branchGuid": branch_guid, "branchSec": sec(branch_sec), "a": a, "b": b, "face": face, "ext": ext, "down": down,
                "fixWhy": fix_why, "fit": fit });
            if let (Some(x), Some(o)) = (double, t.as_object_mut()) {
                o.insert("double".into(), json!(true));
                o.insert("bd2".into(), json!(x.bd2));
                o.insert("at2".into(), json!(x.at2));
                o.insert("mb2".into(), json!(x.mb2));
                o.insert("run2".into(), json!(x.run2));
                o.insert("branchSec2".into(), sec(&x.branch_sec2));
                o.insert("angle2".into(), json!(x.angle2));
            }
            t
        }
    };
    if let Some(o) = v.as_object_mut() {
        o.insert("ports".into(), ports(p));
    }
    v
}
fn result(l: &LayoutResult, no_fit: &HashSet<String>, order: &[String]) -> J {
    let runs: Vec<J> = l
        .runs
        .iter()
        .map(|(g, parts)| {
            let why = l.fix_why.iter().find(|(x, _)| x == g).and_then(|(_, w)| w.clone());
            json!({ "guid": g, "fixWhy": why, "parts": parts.iter().map(part).collect::<Vec<_>>() })
        })
        .collect();
    let detail = l.detail.as_ref().map(|d| {
        json!({ "run": d.run, "kind": d.kind, "leg": d.leg, "a": d.a, "b": d.b, "length": d.length, "have": d.have, "need": d.need,
            "fits": d.fits.iter().map(|x| json!({ "kind": x.kind, "at": x.at, "other": x.other, "other2": x.other2, "valve": x.valve })).collect::<Vec<_>>() })
    });
    let nf: Vec<&String> = order.iter().filter(|g| no_fit.contains(*g)).collect();
    json!({ "error": l.error, "detail": detail, "runs": runs, "noFit": nf })
}

#[test]
fn fp19f4_plan_layout_matches_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut reg = SpecRegistry::new();
    let raws: Vec<J> = doc["specs"].as_array().cloned().unwrap_or_default();
    reg.set_model_specs(&raws);
    let mut bad: Vec<String> = Vec::new();
    let mut ran = 0usize;
    let mut fell_back = 0usize;
    for c in doc["cases"].as_array().expect("cases") {
        let runs: Vec<Run> = c["runs"].as_array().map(|a| a.iter().map(run_of).collect()).unwrap_or_default();
        let mut prs: Vec<_> = runs.iter().map(|r| plan_run(r, Some(&reg))).collect();
        let name = c["name"].as_str().unwrap_or("?");
        let (l, refused) = match plan_layout(&mut prs) {
            Ok(l) => (l, None),
            Err(r) => {
                // a refused level: the layout it was refused with is the one the JavaScript's layoutFit returned
                let l = LayoutResult { runs: Vec::new(), fix_why: Vec::new(), error: Some(r.key), detail: r.detail.clone() };
                (l, Some(r.key))
            }
        };
        let no_fit: HashSet<String> = prs.iter().filter(|p| p.run.no_fit).map(|p| p.run.guid.clone()).collect();
        let order: Vec<String> = runs.iter().map(|r| r.guid.clone()).collect();
        let want = &c["out"];
        if let Some(key) = refused {
            // refuseLayout: a leg too short (`mep.err.short`, with its detail) is refused as `mep.err.short.at`
            let want_key = if want["error"] == json!("mep.err.short") && want["detail"].is_object() {
                json!("mep.err.short.at")
            } else {
                want["error"].clone()
            };
            if want_key != json!(key) {
                bad.push(format!("{name}: refused with {key}, JS {}", want["error"]));
            }
            let d = json!(l.detail.as_ref().map(|d| json!({ "run": d.run, "kind": d.kind, "leg": d.leg, "a": d.a, "b": d.b, "length": d.length, "have": d.have, "need": d.need })));
            let mut wd = want["detail"].clone();
            if let Some(o) = wd.as_object_mut() {
                o.remove("fits");
            }
            if let Err(e) = fp19f_common::same(&d, &wd, &format!("{name}.detail")) {
                bad.push(e);
            }
        } else {
            let got = result(&l, &no_fit, &order);
            if let Err(e) = fp19f_common::same(&got, want, name) {
                bad.push(e);
            }
            if want["error"].is_null() && !no_fit.is_empty() {
                fell_back += 1;
            }
        }
        ran += 1;
    }
    assert!(bad.is_empty(), "{} of {ran} differ, first: {:?}", bad.len(), &bad[..bad.len().min(3)]);
    assert!(ran >= 30 && fell_back >= 1, "ran {ran}, fell back {fell_back}");
}
