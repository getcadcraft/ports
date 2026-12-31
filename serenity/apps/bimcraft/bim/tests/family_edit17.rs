//! family-edit.js 0.17.0 editor moves (family_edit17.rs and the forms `family_edit::add_solid` hands over): size tables and lookups, shared
//! parameters, thin forms, family points and loft sections. Each case is a recipe, the function and its arguments; the expected answer is
//! what the JavaScript returns (`ok`, the family or the error, the new id, the section picked), in data/family_edit17_oracle.json:
//!   node tests/family_edit17_oracle.mjs tests/data/family_edit17_oracle.json <bimcraft-0.17.0 release folder>
use cc_bim::family_edit::{EditResult, add_solid};
use cc_bim::family_edit17 as e;
use cc_bim::family_model::{Family, read_family};
use serde_json::{Map, Value as J, json};

fn close(a: &J, b: &J) -> bool {
    match (a, b) {
        (J::Number(p), J::Number(q)) => {
            let (p, q) = (p.as_f64().unwrap_or(f64::NAN), q.as_f64().unwrap_or(f64::NAN));
            (p - q).abs() <= 1e-9 * p.abs().max(q.abs()).max(1.0)
        }
        (J::Array(p), J::Array(q)) => p.len() == q.len() && p.iter().zip(q).all(|(a, b)| close(a, b)),
        (J::Object(p), J::Object(q)) => p.len() == q.len() && p.iter().all(|(k, v)| q.get(k).is_some_and(|w| close(v, w))),
        _ => a == b,
    }
}
fn s(a: &[J], i: usize) -> String {
    a.get(i).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default()
}
fn n(a: &[J], i: usize) -> usize {
    a.get(i).and_then(J::as_u64).and_then(|v| usize::try_from(v).ok()).unwrap_or(usize::MAX)
}
fn strings(v: Option<&J>) -> Option<Vec<String>> {
    v.and_then(J::as_array).map(|a| a.iter().map(|x| x.as_str().unwrap_or_default().to_string()).collect())
}

/// What the Rust side answers, shaped like the oracle's `out`.
fn shown(fam: &Family, f: &str, a: &[J]) -> J {
    let res = |r: EditResult, extra: Option<J>| -> J {
        let mut m = Map::new();
        m.insert("ok".into(), J::Bool(r.ok));
        if r.ok {
            m.insert("fam".into(), r.fam.as_ref().map_or(J::Null, Family::to_json));
        } else {
            m.insert("error".into(), r.error.as_ref().map_or(J::Null, |e| e.to_json()));
        }
        if let Some(i) = r.id {
            m.insert("id".into(), J::String(i));
        }
        if let Some(x) = extra {
            m.insert("extra".into(), x);
        }
        J::Object(m)
    };
    let sec = |r: e::SectionResult| -> J {
        let mut j = res(r.result, None);
        if let (Some(k), Some(o)) = (r.sec, j.as_object_mut()) {
            o.insert("sec".into(), json!(k));
        }
        j
    };
    match f {
        "setLookup" => res(e::set_lookup(fam, &s(a, 0), a.get(1)), None),
        "makeParams" => {
            let keys = strings(a.get(1));
            let m = e::make_params(fam, &s(a, 0), keys.as_deref());
            let ok = m.result.ok;
            let mut j = res(m.result, None);
            if let (true, Some(o)) = (ok, j.as_object_mut()) {
                o.insert("made".into(), J::Array(m.made.iter().map(|(c, k)| json!({ "column": c, "key": k })).collect()));
                o.insert("left".into(), J::Array(m.left.iter().map(|(c, w)| json!({ "column": c, "why": w })).collect()));
            }
            j
        }
        "freeTableName" => json!({ "ok": true, "fam": null, "extra": e::free_table_name(fam, &s(a, 0)) }),
        "putTable" => res(e::put_table(fam, &a[0], a.get(1).and_then(J::as_str)), None),
        "renameTable" => res(e::rename_table(fam, &s(a, 0), &s(a, 1)), None),
        "removeTable" => res(e::remove_table(fam, &s(a, 0)), None),
        "renameColumn" => res(e::rename_column(fam, &s(a, 0), &s(a, 1), &a[2]), None),
        "addColumn" => res(e::add_column(fam, &s(a, 0), &s(a, 1), a.get(2).and_then(J::as_str).unwrap_or("words")), None),
        "removeColumn" => res(e::remove_column(fam, &s(a, 0), &s(a, 1)), None),
        "setColumnKind" => res(e::set_column_kind(fam, &s(a, 0), &s(a, 1), &s(a, 2), &s(a, 3)), None),
        "setCell" => res(e::set_cell(fam, &s(a, 0), n(a, 1), n(a, 2), &a[3]), None),
        "addRow" => res(e::add_row(fam, &s(a, 0)), None),
        "removeRow" => res(e::remove_row(fam, &s(a, 0), n(a, 1)), None),
        "addSharedParam" => res(e::add_shared_param(fam, &a[0]), None),
        "setThin" => res(e::set_thin(fam, &s(a, 0), a.get(1).filter(|p| !p.is_null())), None),
        "addSection" => sec(e::add_section(fam, &s(a, 0), n(a, 1))),
        "removeSection" => sec(e::remove_section(fam, &s(a, 0), n(a, 1))),
        "setSectionAt" => sec(e::set_section_at(fam, &s(a, 0), n(a, 1), &a[2])),
        "addFamPoint" => res(e::add_fam_point(fam), None),
        "addSolid" => res(add_solid(fam, &s(a, 0)), None),
        "setFamPoint" => {
            let o = a.get(1).cloned().unwrap_or(J::Null);
            let name = o.get("name").and_then(J::as_str);
            let at = o
                .get("at")
                .and_then(J::as_array)
                .map(|v| [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0), v[2].as_f64().unwrap_or(0.0)]);
            res(e::set_fam_point(fam, n(a, 0), name, at.as_ref()), None)
        }
        "pointUsed" => json!({ "ok": true, "fam": null, "extra": e::point_used(fam, a[0].as_i64().unwrap_or(0)) }),
        "removeFamPoint" => res(e::remove_fam_point(fam, n(a, 0)), None),
        "moveFamPoint" => res(e::move_fam_point(fam, n(a, 0), a[1].as_i64().unwrap_or(0)), None),
        other => panic!("unknown function {other}"),
    }
}

#[test]
fn the_editor_moves_match_the_javascript() {
    let o: J = serde_json::from_str(include_str!("data/family_edit17_oracle.json")).expect("oracle json");
    let cases = o["cases"].as_array().expect("cases");
    assert!(cases.len() > 120);
    let mut bad: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap_or("?");
        let fam = read_family(&c["recipe"]).family.unwrap_or_else(|| panic!("{name}: the recipe reads"));
        let args = c["args"].as_array().cloned().unwrap_or_default();
        let got = shown(&fam, c["fn"].as_str().unwrap_or(""), &args);
        let mut want = c["out"].clone();
        if want["extra"].is_null() {
            if let Some(m) = want.as_object_mut() {
                m.remove("extra");
            }
        }
        if want["ok"] == J::Bool(true) && want.get("fam").is_some_and(J::is_null) {
            if let Some(m) = want.as_object_mut() {
                m.insert("fam".into(), J::Null);
            }
        }
        if !close(&got, &want) {
            bad.push(format!("{name}:\n  rust {got}\n  js   {want}"));
        }
    }
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
}
