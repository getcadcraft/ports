//! classify/classify.js and classify-model.js 0.17 (draw/classify_rules.rs, draw/classify_model.rs) against the JavaScript: the pure rules (systemOf,
//! cleanCode, codeLooksRight, effective, readPack, csvRows, packFromCsv, packToCsv, packIndex, readDefaults, defaultFor, cleanRecord) as a list of
//! calls, and the IFC side (the project record, setCode, codesOf, effectiveCodes, syncClassDefaults, the data dictionary's entries, anyByGuid) as
//! scenarios that run their steps in ONE change on a copy of a base model and compare what every step returned or threw and every line changed.
//! Expected values come from the JavaScript, in data/classify_oracle.json:
//!   node tests/classify_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::classify_model as cm;
use cc_bim::draw::classify_rules as cr;
use cc_bim::draw::writer::W;
use cc_bim::jsv::{get, sval};
use common_e::{close, load, run_op};
use serde_json::{Value as J, json};

fn by_code(v: Option<&J>) -> cr::ByCode {
    let mut out = Vec::new();
    if let Some(J::Object(m)) = v {
        for (k, e) in m {
            let t = |n: &str| get(e, n).filter(|x| cc_bim::jsv::truthy(Some(x))).map(|x| sval(Some(x))).unwrap_or_default();
            out.push((k.clone(), cr::Coded { code: t("code"), title: t("title") }));
        }
    }
    out
}
fn coded(c: &ByCodeRef) -> J {
    J::Object(c.iter().map(|(k, v)| (k.clone(), json!({ "code": v.code, "title": v.title }))).collect())
}
type ByCodeRef = [(String, cr::Coded)];
fn eff(e: &[(String, cr::Effective)]) -> J {
    J::Object(e.iter().map(|(k, v)| (k.clone(), json!({ "code": v.code, "title": v.title, "from": v.from }))).collect())
}
fn expand(a: &J) -> J {
    if let Some(r) = a.get("$repeat") {
        return json!(r[0].as_str().unwrap().repeat(r[1].as_u64().unwrap() as usize));
    }
    if let Some(n) = a.get("$csv") {
        let rows: Vec<String> = (0..n.as_u64().unwrap()).map(|i| format!("C{i},t")).collect();
        return json!(format!("Code,Title\n{}", rows.join("\n")));
    }
    a.clone()
}
fn opt_s(o: &J, k: &str) -> String {
    o.get(k).and_then(J::as_str).unwrap_or("").to_string()
}
fn row_j(r: &cr::IndexRow) -> J {
    json!({ "code": r.code, "title": r.title, "pack": r.pack })
}
fn pure(d: &J, p: &J) -> Result<J, String> {
    let a: Vec<J> = p["args"].as_array().unwrap().iter().map(expand).collect();
    let s = |i: usize| a.get(i).and_then(J::as_str).unwrap_or("").to_string();
    let fnm = p["fn"].as_str().unwrap();
    Ok(match fnm {
        "systemOf" => json!(cr::system_of(&sval(a.first()))),
        "cleanCode" => json!(cc_bim::draw::type_pack_read::clean_code(a.first())),
        "cleanTitle" => json!(cc_bim::draw::type_pack_read::clean_title(a.first())),
        "codeLooksRight" => json!(cr::code_looks_right(&s(0), &s(1))),
        "effective" => eff(&cr::effective(&by_code(a.first()), &by_code(a.get(1)), &by_code(a.get(2)))),
        "readPack" => match a.first() {
            Some(J::String(t)) => cr::read_pack_text(t).to_json(),
            Some(j) => cr::read_pack(j).to_json(),
            None => cr::read_pack(&J::Null).to_json(),
        },
        "csvRows" => json!(cr::csv_rows(&s(0))),
        "packFromCsv" => {
            let o = &a[1];
            let r = cr::pack_from_csv(
                &s(0),
                &opt_s(o, "system"),
                &opt_s(o, "name"),
                &opt_s(o, "edition"),
                &opt_s(o, "source"),
                &opt_s(o, "licence"),
            );
            if a[0].as_str().is_some_and(|t| t.len() > 100_000) && r.ok {
                // the two long tables: only the count and what was skipped are recorded
                json!({ "ok": r.ok, "n": r.pack.as_ref().and_then(|p| p["rows"].as_array()).map(Vec::len), "skipped": r.skipped })
            } else {
                r.to_json()
            }
        }
        "packToCsv" => json!(cr::pack_to_csv(&a[0])),
        "readDefaults" => cr::read_defaults(&a[0]).unwrap_or(J::Null),
        "defaultFor" => json!(cr::default_for(&a[0], &sval(a.get(1)), &sval(a.get(2)))),
        "cleanRecord" => cm::clean_record(Some(&a[0])),
        f if f.starts_with("index.") => {
            let ix = cr::PackIndex::new(d["idxPacks"].as_array().unwrap());
            match &f[6..] {
                "has" => json!(ix.has(&s(0))),
                "count" => json!(ix.count(&s(0))),
                "find" => ix.find(&s(0), &sval(a.get(1))).map_or(J::Null, row_j),
                "search" => J::Array(ix.search(&s(0), &sval(a.get(1)), a[2].as_u64().unwrap() as usize).iter().map(row_j).collect()),
                o => return Err(format!("index.{o}")),
            }
        }
        other => return Err(other.to_string()),
    })
}

#[test]
fn classification_rules_match_the_javascript() {
    let d = load("classify_oracle.json");
    let mut n = 0;
    for (i, p) in d["pure"].as_array().unwrap().iter().enumerate() {
        let want = &p["out"];
        let tag = format!("{}#{i}", p["fn"].as_str().unwrap());
        match (pure(&d, p), want.get("ok")) {
            (Ok(got), Some(w)) => {
                // the long tables are recorded as counts
                if p["args"][0].get("$csv").is_some() && got.get("n").is_some() {
                    assert_eq!(got["ok"], w["ok"], "{tag}");
                    assert_eq!(got["n"], w["n"], "{tag}");
                    assert_eq!(got["skipped"], w["skipped"], "{tag}");
                } else {
                    close(&got, w, &tag);
                }
            }
            (r, w) => panic!("{tag}: {r:?} vs {w:?}"),
        }
        n += 1;
    }
    assert!(n > 150);
}

fn rows_j(ix: &cm::ClassIndex) -> J {
    let row = |r: &cm::CodeRef| json!({ "system": r.system, "systemName": r.system_name, "code": r.code, "title": r.title, "rel": r.rel, "ref": r.reference, "isDefault": r.is_default, "edition": r.edition, "location": r.location });
    json!({ "byObject": ix.by_object.iter().map(|(id, rows)| json!([id, rows.iter().map(row).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "typeOf": ix.type_of.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>() })
}
fn other_j(o: &[cm::OtherCode]) -> J {
    J::Array(o.iter().map(|x| json!({ "systemName": x.system_name, "code": x.code, "title": x.title, "edition": x.edition, "location": x.location, "from": x.from })).collect())
}

struct Targets {
    walls: Vec<String>,
    types: Vec<String>,
    spaces: Vec<String>,
}
fn step(w: &mut W<'_>, s: &J, t: &Targets, any: &mut cm::AnyByGuid) -> Result<J, JsErr> {
    let mut tid = |w: &mut W<'_>, k: &str| -> Result<Option<cc_io_ifc::model::Id>, JsErr> {
        let n: usize = k[1..].parse().unwrap_or(0);
        let g = match &k[..1] {
            "w" => t.walls.get(n),
            "t" => t.types.get(n),
            _ => t.spaces.get(n),
        };
        match g {
            Some(g) => any.get(w, g),
            None => Ok(None),
        }
    };
    let txt = |k: &str| s.get(k).and_then(J::as_str).unwrap_or("").to_string();
    Ok(match s["fn"].as_str().unwrap_or("") {
        "readRec" => cm::read_project_classification(w)?,
        "writeRec" => cm::write_project_classification(w, &s["rec"])?,
        "index" => rows_j(&cm::classification_index(w)),
        "codes" => {
            let id = tid(w, s["t"].as_str().unwrap())?.ok_or_else(|| JsErr("no target".into()))?;
            let c = cm::codes_of(&cm::classification_index(w), id);
            json!({ "own": coded(&c.own), "type": coded(&c.ty), "fallback": coded(&c.fallback), "effective": eff(&c.effective), "typeId": c.type_id, "others": other_j(&c.others), "linked": other_j(&c.linked) })
        }
        "setCode" => {
            let id = tid(w, s["t"].as_str().unwrap())?.ok_or_else(|| JsErr("no target".into()))?;
            let ix = if s["fresh"].as_bool() == Some(true) { Some(cm::classification_index(w)) } else { None };
            json!(cm::set_code(
                w,
                id,
                &txt("system"),
                &txt("code"),
                &txt("title"),
                s["isDefault"].as_bool() == Some(true),
                ix.as_ref(),
                &txt("edition")
            )?)
        }
        "sync" => json!(cm::sync_class_defaults(w)?),
        "effective" => J::Array(
            cm::effective_codes(w, &txt("system"))
                .iter()
                .map(|(id, e)| json!([id, { "code": e.code, "title": e.title, "from": e.from }]))
                .collect(),
        ),
        "dictNames" => json!(cm::dictionary_names(&cm::classification_index(w))),
        "dictCodes" => J::Array(
            cm::dictionary_codes(&cm::classification_index(w), &txt("name"))
                .iter()
                .map(|(id, e)| json!([id, { "code": e.code, "title": e.title, "from": e.from }]))
                .collect(),
        ),
        "setDict" => {
            let id = tid(w, s["t"].as_str().unwrap())?.ok_or_else(|| JsErr("no target".into()))?;
            json!(cm::set_dictionary_code(w, id, &s["dict"], &s["entry"], None)?)
        }
        "any" => {
            let g = match (s.get("guid"), s.get("t")) {
                (Some(J::String(g)), _) => Some(g.clone()),
                (_, Some(J::String(k))) => tid(w, k)?.map(|i| w.guid_of(i).ok().flatten().unwrap_or_default()),
                _ => None,
            };
            match g {
                Some(g) => any.get(w, &g)?.and_then(|i| w.guid_of(i).ok().flatten()).map_or(J::Null, |x| json!(x)),
                None => J::Null,
            }
        }
        other => panic!("unknown step {other}"),
    })
}

#[test]
fn classification_in_the_model_matches_the_javascript() {
    let d = load("classify_oracle.json");
    let bases = load("wall_write_bases_oracle.json");
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap().to_string();
        let base = sc["base"].as_str().unwrap();
        let mut text = bases["info"][base]["text"].as_str().unwrap().to_string();
        if name == "ifc2x3" {
            text = text.replace("FILE_SCHEMA(('IFC4'))", "FILE_SCHEMA(('IFC2X3'))");
        }
        let steps = sc["steps"].as_array().unwrap().clone();
        let want = sc["op"]["result"]["results"].clone();
        run_op(text, &sc["op"], move |w| {
            let guids = |w: &mut W<'_>, cls: &str| -> Vec<String> {
                w.api.ids(cls, false).into_iter().filter_map(|i| w.guid_of(i).ok().flatten()).collect()
            };
            let t = Targets { walls: guids(w, "IFCWALL"), types: guids(w, "IFCWALLTYPE"), spaces: guids(w, "IFCSPACE") };
            let mut any = cm::AnyByGuid::default();
            let mut results: Vec<J> = Vec::new();
            for s in &steps {
                let r = match step(w, s, &t, &mut any) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                };
                results.push(r);
            }
            for (i, r) in results.iter().enumerate() {
                close(r, &want[i], &format!("{name}: step {i} ({})", steps[i]["fn"]));
            }
            Ok(json!({ "results": results }))
        });
        n += 1;
    }
    assert!(n >= 10);
}
