//! folder-scan.js (BimCraft 0.17.0) against the JavaScript (oracle file data/fp22_b4_folder_oracle.json), run with the time zone UTC:
//!   TZ=UTC node tests/oracle_js/fp22_b4_folder.mjs tests/data <bimcraft-0.17.0 release folder>
//! The JavaScript's two file readers and its words are stand-ins that read the test's own tables; the same stand-ins are written here.
mod fp22_b2_common;
use cc_bim::folder_scan as fs;
use cc_bim::jsv::{jnum, jstr};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_folder_oracle.json");

fn words(key: &str, fills: &[(&str, &str)]) -> String {
    if fills.is_empty() {
        key.to_string()
    } else {
        format!("{key}|{}", fills.iter().map(|(a, b)| format!("{a}={b}")).collect::<Vec<_>>().join(","))
    }
}

fn mk(path: &str) -> J {
    json!({ "path": path, "file": { "id": path, "size": 1000, "lastModified": 1_741_064_767_000.0_f64, "health": "ok", "read": "ok" } })
}

fn scan_case(doc: &J, name: &str) -> Result<J, String> {
    let s = &doc["scen"][name];
    let files: Vec<J> = s["files"].as_array().cloned().unwrap_or_default();
    let skipped: Vec<String> =
        s["skipped"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let infos = s["infos"].clone();
    let check = |e: &J| -> Result<fs::Health, String> {
        match e["file"]["health"].as_str().unwrap_or("") {
            "ok" => Ok(fs::Health { ok: true, ..fs::Health::default() }),
            "truncated" => Ok(fs::Health {
                ok: false,
                code: Some("truncated".into()),
                message: Some("cut off".into()),
                expected_at_least: Some(1234.0),
            }),
            "throw" => Err("boom".into()),
            _ => Ok(fs::Health { ok: false, code: Some("not_ole".into()), message: Some("bad file".into()), expected_at_least: None }),
        }
    };
    let read = |e: &J, _base: &str| -> Result<J, fs::ReadFailure> {
        match e["file"]["read"].as_str().unwrap_or("") {
            "truncated" => Err(fs::ReadFailure { message: "cut short".into(), code: Some("truncated".into()) }),
            "error" => Err(fs::ReadFailure { message: "bad read".into(), code: None }),
            _ => Ok(e["file"]["id"]
                .as_str()
                .and_then(|id| infos.get(id))
                .cloned()
                .unwrap_or_else(|| json!({ "basic": {}, "references": [] }))),
        }
    };
    let reader = fs::Reader { check: &check, read: &read };
    let scan = fs::scan_folder("Proj", &files, &skipped, &reader, &words)?;
    let mut out = scan.to_json();
    let mut labels: Vec<String> = scan.progress.iter().map(|p| p.0.clone()).collect();
    labels.sort();
    out["progress"] = json!({ "total": scan.progress.first().map(|p| p.1), "count": scan.progress.len(), "labels": labels });
    Ok(out)
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    Some(match f {
        "normalizePath" => Ok(fs::normalize_path(a0.as_str()?).map_or(J::Null, |s| jstr(&s))),
        "isBundleName" => Ok(J::Bool(fs::is_bundle_name(a0.as_str()?))),
        "isHousekeepingPath" => Ok(J::Bool(fs::is_housekeeping_path(a0.as_str()?))),
        "housekeepingDir" => Ok(J::Bool(fs::is_housekeeping_dir(a0.as_str()?))),
        "fmtDay" => Ok(jstr(&fs::fmt_day(match a0.as_str() {
            Some("NaN") => f64::NAN,
            Some("Infinity") => f64::INFINITY,
            _ => a0.as_f64()?,
        }))),
        "resolveLink" => {
            let files: Vec<J> = doc["folder1"].as_array()?.iter().filter_map(|p| p.as_str()).map(mk).collect();
            let ix = match fs::index_files(&files) {
                Ok(i) => i,
                Err(e) => return Some(Err(e)),
            };
            let r = doc["refs"].get(a1.as_u64()? as usize)?.clone();
            if r.is_null() {
                return Some(Err("Cannot read properties of null (reading 'path')".into()));
            }
            fs::resolve_link(&r, a0.as_str()?, &ix)
                .map(|x| json!({ "status": x.status, "match": x.matched.map(|m| m["path"].clone()), "how": x.how }))
        }
        "indexFiles" => {
            let files: Vec<J> = if a0 == "dups" {
                let mut b = mk("b/x.rvt");
                b["file"]["size"] = jnum(5.0);
                vec![mk("A/x.rvt"), mk("a/X.rvt"), b]
            } else {
                doc["folder1"].as_array()?.iter().filter_map(|p| p.as_str()).map(mk).collect()
            };
            fs::index_files(&files).map(|i| {
                let j = i.to_json();
                let names: serde_json::Map<String, J> = j["byName"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), J::Array(v.as_array().map(|a| a.iter().map(|f| f["path"].clone()).collect()).unwrap_or_default()))).collect()).unwrap_or_default();
                if a0 == "dups" {
                    json!({ "paths": i.paths.iter().map(|p| { let f = &j["byPath"][p]; json!([p, f["path"], f["file"]["size"]]) }).collect::<Vec<_>>(), "names": names })
                } else {
                    json!({ "paths": i.paths, "names": names })
                }
            })
        }
        "groupModels" => {
            let gm: Vec<String> = doc["gm"].as_array()?.iter().filter_map(|p| p.as_str().map(str::to_string)).collect();
            let sub: Vec<String> = match a0.as_str()? {
                "all" => gm,
                "part0" => gm[..6].to_vec(),
                "part1" => gm[6..12].to_vec(),
                "part2" => gm[12..20].to_vec(),
                "part3" => gm[20..].to_vec(),
                "part4" => vec![],
                _ => return Some(fs::group_models(&[json!({ "file": {} })]).map(|_| J::Null)),
            };
            fs::group_models(&sub.iter().map(|p| mk(p)).collect::<Vec<_>>()).map(|g| J::Array(g.iter().map(fs::Group::to_json).collect()))
        }
        "scanFolder" => scan_case(doc, a0.as_str()?),
        _ => return None,
    })
}

#[test]
fn folder_scan_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 320, &run);
    assert!(
        bad.is_empty(),
        "{} differ, first: {:#?}",
        bad.len(),
        bad.iter().take(5).map(|s| s.chars().take(1200).collect::<String>()).collect::<Vec<_>>()
    );
}
