//! ifc-edit.js's change list against the JavaScript: `tests/data/ifc_edit_oracle.json` (made by `tests/ifc_edit_oracle.mjs`,
//! which runs the 0.16.0 JavaScript under node on the wall-adopt fixture): step numbers, the saved state (`dirty`,
//! `unsavedSteps`), groups, coalescing, folding, the exploded-view lock and the pin refusal. After every action the whole
//! change list and redo list (kind, label, verb, number, maker, coalesce key, children) and the wall's name are compared.

use cc_bim::draw::editor::{By, Change, Coalesce, Editor, ModelOpts};
use cc_bim::draw::ops::Op;
use cc_bim::draw::writer::Journal;
use cc_bim::wapi::P;
use serde_json::{Value as J, json};
use std::sync::Arc;

fn load(name: &str) -> J {
    let p = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn sum(c: &Change) -> J {
    let attr = matches!(c, Change::Attr { .. });
    let (old, value) = match c {
        Change::Attr { old, value, .. } => (old.as_ref().map(P::string), value.clone()),
        _ => (None, None),
    };
    let label = c.label();
    json!({
        "kind": c.kind(),
        "label": if attr { J::Null } else { json!(label) },
        "verb": c.verb(),
        "serial": c.serial(),
        "by": c.by().map_or(J::Null, |b| { let mut o = json!({"kind": b.kind, "name": b.name}); if let Some(i) = &b.id { o["id"] = json!(i); } o }),
        "coalesce": c.coalesce_key(),
        "id": if attr { json!(c.id().map(|i| i as u64)) } else { J::Null },
        "value": if attr { json!(value) } else { J::Null },
        "old": if attr { json!(old) } else { J::Null },
        "children": if matches!(c, Change::Group { .. }) { J::Array(c.children().iter().map(sum).collect()) } else { J::Null },
    })
}
fn state(ed: &Editor) -> J {
    json!({
        "changes": ed.changes.iter().map(sum).collect::<Vec<_>>(), "undone": ed.undone.iter().map(sum).collect::<Vec<_>>(),
        "dirty": ed.dirty(), "unsavedSteps": ed.unsaved_steps(), "savedTop": ed.saved_top(), "canRedo": ed.can_redo(), "serial": ed.serial(),
    })
}
/// The journal join of the oracle script (`created` joined, `before` of the first kept): the same as the writer's own.
fn join(a: Journal, b: Journal) -> Journal {
    Journal::merge(a, b)
}
fn noop() -> Op {
    Op::Seq { ops: Vec::new(), keep_first: false }
}

#[test]
fn the_change_list_matches_the_javascript() {
    let d = load("ifc_edit_oracle.json");
    let tops = load("wall_adopt_oracle.json")["texts"]["tops"].as_str().unwrap().to_string();
    let wa = d["wall"].as_f64().unwrap();
    let end = "ENDSEC;\nEND-ISO";
    let pinned = tops.replacen(
        end,
        &format!(
            "#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#{wa}),#90001);\n{end}"
        ),
        1,
    );
    for sc in d["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap();
        let text = if sc["text"] == "pinned" { pinned.clone() } else { tops.clone() };
        let mut ed = Editor::open(Arc::from(text.into_bytes().into_boxed_slice()), 1).unwrap();
        for (i, st) in sc["steps"].as_array().unwrap().iter().enumerate() {
            let a = &st["a"];
            let what = format!("{name} step {i} {a}");
            let now = a["now"].as_f64().unwrap_or(0.0);
            let mut threw: Option<String> = None;
            let mut ret = J::Null;
            match a["a"].as_str().unwrap() {
                "attr" => match ed.set_attribute(a["id"].as_f64().unwrap(), a["attr"].as_str().unwrap(), a["value"].as_str(), true) {
                    Ok(b) => ret = json!(b),
                    Err(e) => threw = Some(e.0),
                },
                "model" => {
                    let o = ModelOpts {
                        coalesce: a.get("coalesce").filter(|c| c.is_object()).map(|c| Coalesce {
                            key: c["key"].as_str().unwrap().to_string(),
                            ms: c.get("ms").and_then(J::as_f64),
                            merge: join,
                        }),
                        by: a.get("by").filter(|b| b.is_object()).map(|b| By {
                            kind: b["kind"].as_str().unwrap().to_string(),
                            id: b.get("id").and_then(J::as_str).map(str::to_string),
                            name: b["name"].as_str().unwrap().to_string(),
                        }),
                        keep_lock: a["keepLock"].as_bool().unwrap_or(false),
                    };
                    match ed.model_change_with(noop(), a["label"].as_str().unwrap(), a["verb"].as_str().unwrap_or(""), &o, now) {
                        Ok(_) => ret = json!(true),
                        Err(e) => threw = Some(e.0),
                    }
                }
                "undo" => ret = json!(ed.undo().unwrap().map(|c| c.kind().to_string())),
                "redo" => ret = json!(ed.redo().unwrap().map(|c| c.kind().to_string())),
                "group" => {
                    ret = json!(ed.group(a["mark"].as_u64().unwrap() as usize, a["label"].as_str().unwrap()).map(|c| c.kind().to_string()))
                }
                "fold" => ret = json!(ed.fold_last(join)),
                "saved" => ed.mark_saved(),
                "lock" => ed.lock = a["text"].as_str().map(str::to_string),
                "remove" => {
                    let ids: Vec<f64> = a["ids"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                    match ed.remove_elements(&ids, "") {
                        Ok(r) => ret = json!(r.removed),
                        Err(e) => threw = Some(e.0),
                    }
                }
                other => panic!("unknown action {other}"),
            }
            assert_eq!(threw.as_deref(), st["threw"].as_str(), "{what}: threw");
            assert_eq!(ret, st["ret"], "{what}: returned");
            assert_eq!(state(&ed), st["state"], "{what}: state");
            if !st["names"].is_null() {
                let l = ed.api.line(wa).unwrap().unwrap();
                let n = match l.a("Name") {
                    cc_bim::wapi::JV::Null => J::Null,
                    v => json!(v.val().string()),
                };
                assert_eq!(n, st["names"], "{what}: wall name");
            }
        }
    }
}
