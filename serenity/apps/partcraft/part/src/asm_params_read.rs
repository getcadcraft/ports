//! asm-params-read.js (0.17.0) — what an assembly file holds for its own parameter link and formulas (untrusted data):
//! `asm.shared` (the assembly's own linked file, a kept copy), `asm.follow` (linked files followed as they change),
//! `joint.expr` and `pattern.expr` (formulas behind a joint's values and a pattern's count and spacing). Also params.js
//! `cleanShared`, which `readAsmLink` stands on.

use crate::expr;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::params::{LIMIT_EXPR, LIMIT_NOTE, LIMIT_VARS, Params, Var, name_problem};
use serde_json::Value;

pub const JOINT_KEYS: [&str; 4] = ["offset", "angle", "ox", "oy"];
pub const PATTERN_KEYS: [&str; 2] = ["count", "spacing"];

/// `cleanExpr(raw, keys)`: an untrusted `expr` block → a clean copy with the known keys, or None.
pub fn clean_expr(raw: Option<&Value>, keys: &[&str]) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object())?;
    let mut out = jv::obj(vec![]);
    let mut any = false;
    for k in keys {
        if let Some(Value::String(s)) = raw.get(*k) {
            let s = js::trim(s);
            if !s.is_empty() && js::len16(s) <= LIMIT_EXPR {
                jv::set(&mut out, k, s.into());
                any = true;
            }
        }
    }
    any.then_some(out)
}

/// params.js `cleanShared(raw)`: a linked parameter file's kept copy (Err in words).
pub fn clean_shared(raw: Option<&Value>) -> Result<Value, String> {
    let vars = raw.and_then(|r| r.get("vars")).and_then(Value::as_array).filter(|a| a.len() <= LIMIT_VARS);
    let (Some(raw), Some(vars)) = (raw.filter(|r| r.is_object()), vars) else { return Err(t("param.parameter_list_file_bad", &[])) };
    let mut seen = Params::default();
    for v in vars {
        if !v.is_object() {
            return Err(t("param.parameter_file_bad", &[]));
        }
        if let Some(bad) = name_problem(v.get("name"), Some(&seen), None) {
            return Err(t("param.parameter", &[("name", F::S(js::text(v.get("name"), 40))), ("bad", F::S(bad))]));
        }
        let ex = match v.get("expr") {
            Some(Value::String(e)) if js::len16(e) <= LIMIT_EXPR && expr::parses(e) => e.clone(),
            _ => return Err(t("param.parameter_value_not_valid", &[("name", F::S(js::string_of(v.get("name"))))])),
        };
        let note = if jv::truthy(v.get("note")) { Some(js::text(v.get("note"), LIMIT_NOTE)) } else { None };
        seen.vars.push(Var { name: js::string_of(v.get("name")), expr: ex, note, ..Var::default() });
    }
    let id = match raw.get("id") {
        Some(Value::String(s)) if (6..=32).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) => {
            s.clone()
        }
        _ => "shared".to_string(),
    };
    Ok(jv::obj(vec![
        ("id", id.into()),
        ("name", js::text(raw.get("name"), 200).into()),
        ("hash", js::text(raw.get("hash"), 40).into()),
        ("readAt", js::text(raw.get("readAt"), 40).into()),
        ("vars", seen.to_json().get("vars").cloned().unwrap_or(Value::Null)),
    ]))
}

/// `readAsmLink(raw, asm)`: the assembly's own link and followed files from the raw file into `asm` (a broken link is an Err, as in
/// a part).
pub fn read_asm_link(raw: &Value, asm: &mut Value) -> Result<(), String> {
    if !jv::nullish(raw.get("shared")) {
        let s = clean_shared(raw.get("shared"))?;
        jv::set(asm, "shared", s);
    }
    if let Some(list) = raw.get("follow").and_then(Value::as_array) {
        let mut out: Vec<Value> = Vec::new();
        for x in list {
            if let Value::String(s) = x
                && js::len16(s) <= 200
                && !out.iter().any(|y| y == x)
            {
                out.push(x.clone());
            }
        }
        out.truncate(100);
        if !out.is_empty() {
            jv::set(asm, "follow", Value::Array(out));
        }
    }
    Ok(())
}

/// `usesAsmParams(asm)`: does the assembly hold anything an older reader would drop on saving?
pub fn uses_asm_params(asm: &Value) -> bool {
    jv::truthy(asm.get("shared"))
        || jv::arr(asm.get("joints")).iter().any(|j| jv::truthy(j.get("expr")))
        || jv::arr(asm.get("patterns")).iter().any(|p| jv::truthy(p.get("expr")))
}

/// `formulaHold(asm, hold)`: the joint values a formula gives, added to a loop solve's held set ("jid.key"), so the solver leaves
/// them alone. The set is kept in insertion order; None in, and no formula, is None out.
pub fn formula_hold(asm: &Value, hold: Option<&[String]>) -> Option<Vec<String>> {
    let mut out: Option<Vec<String>> = hold.map(<[String]>::to_vec);
    let mut copied = false;
    for j in jv::arr(asm.get("joints")) {
        let Some(ex) = j.get("expr").filter(|e| jv::truthy(Some(e))) else { continue };
        if jv::truthy(j.get("sub")) {
            continue;
        }
        if !copied {
            out = Some(hold.map(<[String]>::to_vec).unwrap_or_default());
            copied = true;
        }
        let id = js::string_of(j.get("id"));
        if let (Some(o), Some(m)) = (out.as_mut(), ex.as_object()) {
            for k in m.keys() {
                let key = format!("{id}.{k}");
                if !o.contains(&key) {
                    o.push(key);
                }
            }
        }
    }
    out
}
