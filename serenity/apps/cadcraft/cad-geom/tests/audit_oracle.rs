//! audit.rs (audit.js: auditDoc, fixAudit, auditProblems, degenerate, badNumber; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/audit_oracle.json` was made by `node tests/oracle_js/audit_oracle.mjs <0.17.0 app dir> > tests/data/audit_oracle.json`:
//! five drawings (about 40 kinds of damage in the model, a sheet and four blocks; a clean one; repeated keys and a low next id), each
//! audited, listed as Problems, repaired (all kinds or some, one undo step) and audited again; 35 objects for `degenerate`; 7 values for `badNumber`.

use std::collections::HashSet;

use cc_cad::entity::Entity;
use cc_cad::{Doc, MODEL};
use cc_cad_geom::audit::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{what}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what}: length\n{a}\n{b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(
                x.keys().collect::<std::collections::BTreeSet<_>>(),
                y.keys().collect::<std::collections::BTreeSet<_>>(),
                "{what}: keys\n{a}\n{b}"
            );
            for (k, p) in x {
                same(p, &y[k], &format!("{what}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{what}"),
    }
}

fn finding(f: &Finding) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("kind".into(), json!(f.kind));
    o.insert("fix".into(), json!(f.fix));
    o.insert("where".into(), json!(f.where_));
    o.insert("detail".into(), json!(f.detail));
    if let Some(i) = f.id {
        o.insert("id".into(), json!(i));
    }
    if let Some(i) = f.index {
        o.insert("index".into(), json!(i));
    }
    if let Some(p) = &f.patch {
        let m: serde_json::Map<String, Value> = p
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    match v {
                        Patch::Delete => json!("$undef"),
                        Patch::NewKey => json!("$newkey"),
                        Patch::Set(v) => v.clone(),
                    },
                )
            })
            .collect();
        o.insert("patch".into(), Value::Object(m));
    }
    if let Some(l) = &f.layer_name {
        o.insert("layerName".into(), json!(l));
    }
    if let Some(n) = f.next_id {
        o.insert("nextId".into(), json!(n));
    }
    Value::Object(o)
}
fn counts(c: &[(&str, usize)]) -> Value {
    Value::Object(c.iter().map(|(k, n)| ((*k).to_string(), json!(n))).collect())
}
fn problems(doc: &Doc, skip: bool) -> Value {
    let say = |k: &str, n: Option<usize>| n.map_or_else(|| k.to_string(), |n| format!("{k}:{n}"));
    let sk = |e: Option<&Value>| e.and_then(|v| v.get("type")).and_then(Value::as_str) == Some("line");
    let list = if skip { audit_problems(doc, &say, Some(&sk)) } else { audit_problems(doc, &say, None) };
    Value::Array(
        list.iter()
            .map(|p| {
                json!({ "code": p.code, "severity": p.severity, "msg": { "key": p.key, "vars": { "n": p.n } }, "text": p.text,
                        "about": p.about.iter().map(|(k, i)| json!({ "kind": k, "id": i })).collect::<Vec<_>>(),
                        "source": { "name": "cadcraft.audit" }, "fixes": [{ "id": "audit", "action": p.fix_action, "args": { "kind": p.fix_kind }, "text": p.fix_text }] })
            })
            .collect(),
    )
}
fn dump(d: &Doc, orig: &HashSet<String>) -> Value {
    let ents = |list: Vec<&Entity>| list.iter().map(|e| e.to_value()).collect::<Vec<_>>();
    let v = json!({
        "model": ents(d.model().collect()),
        "layouts": d.layouts.iter().map(|l| json!({ "name": l.name, "ents": ents(d.space_entities(l.space).collect()) })).collect::<Vec<_>>(),
        "blocks": d.blocks.values().map(|b| json!({ "name": b.name, "ents": ents(b.entities.iter().collect()) })).collect::<Vec<_>>(),
        "layers": d.layers.values().map(|l| {
            let mut o = serde_json::Map::new();
            o.insert("name".into(), json!(l.name));
            o.insert("color".into(), l.color.to_value());
            o.insert("on".into(), json!(l.on));
            o.insert("frozen".into(), json!(l.frozen));
            o.insert("locked".into(), json!(l.locked));
            o.insert("plot".into(), json!(l.plot));
            if let Some(t) = &l.linetype { o.insert("linetype".into(), json!(t)); }
            if let Some(t) = l.lineweight { o.insert("lineweight".into(), json!(t)); }
            Value::Object(o)
        }).collect::<Vec<_>>(),
    });
    mask(v, orig)
}
fn mask(v: Value, orig: &HashSet<String>) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.into_iter()
                .filter(|(k, x)| !(k == "key" && x.as_str().is_some_and(|s| !orig.contains(s))))
                .map(|(k, x)| (k, mask(x, orig)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(|x| mask(x, orig)).collect()),
        x => x,
    }
}

#[test]
fn audit_against_the_javascript() {
    let w: Value = serde_json::from_str(include_str!("data/audit_oracle.json")).unwrap();
    for c in w["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut d = Doc::new();
        d.load(&c["doc"]);
        for m in c["mut"].as_array().unwrap() {
            let id = m["id"].as_u64().unwrap();
            let mut v = d.get(id).unwrap().to_value();
            for (k, x) in m["set"].as_object().unwrap() {
                let x = match x.as_str() {
                    Some("NaN") => json!("$NaN"),
                    Some("Inf") => json!("$Inf"),
                    _ => x.clone(),
                };
                v[k.as_str()] = x;
            }
            d.change("mut", |d| d.replace_in(id, Entity::from_value(&v), MODEL).map(|_| ())).unwrap();
        }
        d.undo_stack.clear();
        if let Some(n) = c["nextId"].as_u64() {
            d.next_id = n;
        }
        let orig: HashSet<String> =
            c["mut"].as_array().unwrap().iter().filter_map(|m| m["set"]["key"].as_str().map(str::to_string)).collect();
        let r = audit_doc(&d);
        let rep = &c["report"];
        same(&Value::Array(r.findings.iter().map(finding).collect()), &rep["findings"], &format!("{name} findings"));
        same(&counts(&r.counts), &rep["counts"], &format!("{name} counts"));
        assert_eq!(
            (r.total, r.checked),
            (rep["total"].as_u64().unwrap() as usize, rep["checked"].as_u64().unwrap() as usize),
            "{name} totals"
        );
        same(&problems(&d, false), &c["problems"], &format!("{name} problems"));
        same(&problems(&d, true), &c["skipProblems"], &format!("{name} problems with skip"));
        let kinds: Option<Vec<String>> = c["kinds"].as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(str::to_string)).collect());
        let kinds_ref: Option<Vec<&str>> = kinds.as_ref().map(|k| k.iter().map(String::as_str).collect());
        let depth = d.undo_stack.len();
        let fx = fix_audit(&mut d, "AUDIT", kinds_ref.as_deref(), &mut || "nNEWKEY0000".to_string()).unwrap();
        same(
            &json!({ "fixed": counts(&fx.fixed), "removed": fx.removed, "repaired": fx.repaired, "total": fx.total }),
            &c["fix"],
            &format!("{name} fix"),
        );
        assert_eq!(d.undo_stack.len() - depth, c["undoAdded"].as_u64().unwrap() as usize, "{name} undo steps");
        same(&dump(&d, &orig), &c["after"], &format!("{name} after"));
        let a = audit_doc(&d);
        same(&counts(&a.counts), &c["afterCounts"], &format!("{name} counts after"));
        assert_eq!(a.total as u64, c["afterTotal"].as_u64().unwrap(), "{name} total after");
    }
}

#[test]
fn degenerate_and_bad_numbers() {
    let w: Value = serde_json::from_str(include_str!("data/audit_oracle.json")).unwrap();
    for c in w["degenerate"].as_array().unwrap() {
        assert_eq!(degenerate(&c["e"]), c["r"].as_str(), "{}", c["e"]);
    }
    for c in w["badNumber"].as_array().unwrap() {
        assert_eq!(bad_number(&c["v"], "", 0, true).as_deref(), c["r"].as_str(), "{}", c["v"]);
    }
}
