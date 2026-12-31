//! pattern-values.js (0.15 MW.783): sizes per copy of a Point pattern (DOM-free). `pointpattern` gains
//! `values: { "<copy number>": { "<seed id>.<field>": "<number, name or formula>" } }`; a blank cell is not stored and keeps the seed's
//! value. For a copy with values the seed is evaluated again with those values (the kernels do that with their own feature evaluators)
//! and the new solid is moved to the copy's place. On features (JSON objects).
//!
//! A cell's refusal is the text `valueProblem` / the expression parser makes (the catalog's words); a [`Say`] is a message the JS words
//! with `t()`.

use crate::expr;
use crate::js;
use crate::jv;
use crate::omap::OMap;
use crate::params::{self, Params, Target};
use crate::params_part::{self, Field};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// `CELL_MAX`.
pub const CELL_MAX: usize = 200;

/// `usesPatternValues(part)`.
pub fn uses_pattern_values(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "pointpattern") && jv::truthy(f.get("values")))
}

/// `/^([A-Za-z0-9_-]{1,40})\.([A-Za-z][A-Za-z0-9]{0,30})$/`.
fn key_ok(k: &str) -> bool {
    let Some((a, b)) = k.split_once('.') else { return false };
    let first = !a.is_empty() && a.len() <= 40 && a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
    let mut bs = b.bytes();
    let second = bs.next().is_some_and(|c| c.is_ascii_alphabetic()) && b.len() <= 31 && bs.all(|c| c.is_ascii_alphanumeric());
    first && second
}

/// JS `Object.keys(o)` order: array-index keys ascending, then the others as inserted.
pub fn js_keys(o: &Map<String, Value>) -> Vec<&String> {
    let idx = |k: &str| -> Option<u64> {
        let n: u64 = k.parse().ok()?;
        (k == n.to_string() && n < u64::from(u32::MAX)).then_some(n)
    };
    let mut ints: Vec<(u64, &String)> = o.keys().filter_map(|k| idx(k).map(|n| (n, k))).collect();
    ints.sort_by_key(|x| x.0);
    let mut out: Vec<&String> = ints.into_iter().map(|x| x.1).collect();
    out.extend(o.keys().filter(|k| idx(k).is_none()));
    out
}

/// `cleanValues(raw)`: the values map as the file keeps it (blank cells and empty rows left out), or `None` when there is nothing.
pub fn clean_values(raw: Option<&Value>) -> Option<Value> {
    let Some(Value::Object(o)) = raw else { return None };
    let mut ns: Vec<f64> = o.keys().map(|k| js::str_num(k)).filter(|n| js::is_integer(*n) && *n >= 1.0 && *n <= 100_000.0).collect();
    ns.sort_by(f64::total_cmp);
    let mut out = Map::new();
    for n in ns {
        let key = js::num_str(n);
        let Some(Value::Object(row)) = o.get(&key) else { continue };
        let mut kept = Map::new();
        for k in js_keys(row) {
            let s = match row.get(k) {
                Some(Value::String(t)) => js::trim(t).to_string(),
                Some(Value::Number(x)) if x.as_f64().is_some_and(f64::is_finite) => expr::format_number(x.as_f64().unwrap_or(0.0)),
                _ => String::new(),
            };
            if key_ok(k) && !s.is_empty() && js::len16(&s) <= CELL_MAX {
                kept.insert(k.clone(), Value::String(s));
            }
        }
        if !kept.is_empty() {
            out.insert(key, Value::Object(kept));
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

/// `fieldsOf(seed)`: the sizes of a seed feature a copy may have of its own, as it is set now.
pub fn fields_of_seed(seed: Option<&Value>) -> Vec<&'static str> {
    let Some(seed) = seed else { return Vec::new() };
    let kind = |k: &str| jv::is_str(seed.get("kind"), k);
    match seed.get("type").and_then(Value::as_str) {
        Some("hole") => ["d", "depth", "cboreD", "cboreDepth", "csinkD"]
            .into_iter()
            .filter(|k| match *k {
                "d" => !kind("tapped"),
                "depth" => !jv::truthy(seed.get("through")),
                "csinkD" => kind("csink"),
                _ => kind("cbore"),
            })
            .collect(),
        Some("extrude") => {
            if !jv::truthy(seed.get("end")) || kind_of(seed, "end", "blind") || kind_of(seed, "end", "mid") {
                vec!["depth"]
            } else {
                Vec::new()
            }
        }
        Some("revolve") => {
            if jv::truthy(seed.get("end")) {
                Vec::new()
            } else {
                vec!["angle"]
            }
        }
        _ => Vec::new(),
    }
}
fn kind_of(v: &Value, k: &str, s: &str) -> bool {
    jv::is_str(v.get(k), s)
}

/// A column of the table (`valueColumns`).
#[derive(Clone, Debug)]
pub struct Column {
    /// `<seed id>.<field>`.
    pub key: String,
    /// The seed feature.
    pub seed: Value,
    /// The field.
    pub field: &'static str,
    /// The field's spec.
    pub spec: &'static Field,
    /// Its label now.
    pub label: String,
    /// Its kind.
    pub kind: &'static str,
    /// The seed's own value.
    pub base: f64,
}

/// `valueColumns(part, f)`: the table's columns in the order of the pattern's seeds.
pub fn value_columns(part: &Value, f: &Value) -> Vec<Column> {
    let mut out = Vec::new();
    for id in jv::arr(f.get("seeds")) {
        let seed = jv::arr(part.get("features")).iter().find(|x| jv::strict_eq(x.get("id"), Some(id)));
        let ty = seed.and_then(|s| s.get("type")).and_then(Value::as_str).unwrap_or("");
        for field in fields_of_seed(seed) {
            let spec = params_part::fields_of(ty).into_iter().find(|s| s.field == field);
            let (Some(spec), Some(seed)) = (spec, seed) else { continue };
            let Some(base) = seed.get(field).and_then(Value::as_f64).filter(|b| b.is_finite()) else { continue };
            out.push(Column {
                key: format!("{}.{}", js::str_of(seed.get("id")), field),
                seed: seed.clone(),
                field,
                spec,
                label: params_part::label(spec),
                kind: spec.kind,
                base,
            });
        }
    }
    out
}

/// `variableValues(part)`: the evaluated parameters (empty when the part has none).
pub fn variable_values(part: &Value) -> OMap<f64> {
    match part.get("params").filter(|p| jv::truthy(Some(p))) {
        Some(p) => params::evaluate_vars(&Params::from_json(p), None).values,
        None => OMap::new(),
    }
}

/// `cellValue(text, spec, vars)`: one cell to a value, or the problem's words.
pub fn cell_value(text: &str, spec: &Field, vars: &OMap<f64>) -> Result<f64, String> {
    let (v, _) = expr::compute(text, vars).map_err(|e| e.message)?;
    let tg = Target {
        key: String::new(),
        label: params_part::label(spec),
        kind: spec.kind,
        min: spec.min,
        max: spec.max,
        integer: spec.integer,
        feature: String::new(),
        field: Some(spec.field.to_string()),
        constraint: None,
        dim: None,
    };
    match params::value_problem(&tg, v) {
        Some(bad) => Err(bad),
        None => Ok(v),
    }
}

/// What [`copy_plan`] answers.
#[derive(Debug, Clone, Default)]
pub struct CopyPlan {
    /// The seeds with this copy's sizes, by seed id, in order.
    pub clones: Vec<(String, Value)>,
    /// `<seed name> <label>: <problem>`.
    pub errors: Vec<String>,
    /// Stored sizes the seeds do not use as they are set now.
    pub unused: Vec<String>,
}

/// `copyPlan(part, f, n, vars)`: copy `n` of pattern `f`.
pub fn copy_plan(part: &Value, f: &Value, n: f64, vars: &OMap<f64>) -> CopyPlan {
    let mut plan = CopyPlan::default();
    let Some(Value::Object(row)) = f.get("values").and_then(|v| v.get(js::num_str(n))) else { return plan };
    let cols: Vec<Column> = value_columns(part, f);
    for key in js_keys(row) {
        let Some(c) = cols.iter().rev().find(|c| &c.key == key) else {
            plan.unused.push(key.clone());
            continue;
        };
        let text = js::str_of(row.get(key));
        match cell_value(&text, c.spec, vars) {
            Err(e) => plan.errors.push(format!("{} {}: {e}", js::str_of(c.seed.get("name")), c.label)),
            Ok(v) => {
                let id = js::str_of(c.seed.get("id"));
                if !plan.clones.iter().any(|x| x.0 == id) {
                    plan.clones.push((id.clone(), c.seed.clone()));
                }
                if let Some(x) = plan.clones.iter_mut().find(|x| x.0 == id) {
                    jv::set(&mut x.1, c.field, jv::num(v));
                }
            }
        }
    }
    plan
}

/// The evaluators' notes by name (`ctx.holeAxes`, `ctx.threads`, ...), each a map by feature id.
pub type Notes = BTreeMap<String, BTreeMap<String, Value>>;
/// `holdNotes(ctx, id)` first half: what the notes held for `id` (the map's name, the value when it had one).
pub fn hold_notes(ctx: &Notes, id: &str) -> Vec<(String, Option<Value>)> {
    ["holeAxes", "threads", "candidates", "axes", "frames"]
        .iter()
        .filter_map(|k| ctx.get(*k).map(|m| ((*k).to_string(), m.get(id).cloned())))
        .collect()
}
/// `holdNotes(ctx, id)` second half (the returned function): put the held values back, or remove what the rebuild added.
pub fn restore_notes(ctx: &mut Notes, held: &[(String, Option<Value>)], id: &str) {
    for (name, had) in held {
        if let Some(m) = ctx.get_mut(name) {
            match had {
                Some(v) => {
                    m.insert(id.to_string(), v.clone());
                }
                None => {
                    m.remove(id);
                }
            }
        }
    }
}

/// `copiesFailed(bad)`: the words for the copies that could not be built, every one named by its number. `t` words a key.
pub fn copies_failed(bad: &[(f64, String)], t: &dyn Fn(&str, &[(&str, String)]) -> String) -> String {
    bad.iter().map(|(n, e)| t("patternvals.err.copy", &[("n", js::num_str(*n)), ("error", e.clone())])).collect::<Vec<_>>().join(" ")
}

/// `valuesKey(part, f)`: what the pattern resolves to just now, for the rebuild's checkpoints.
pub fn values_key(part: &Value, f: &Value) -> String {
    let Some(Value::Object(vals)) = f.get("values").filter(|v| jv::truthy(Some(v))) else { return String::new() };
    let vars = variable_values(part);
    js_keys(vals)
        .into_iter()
        .map(|n| {
            let Some(Value::Object(row)) = vals.get(n) else { return String::new() };
            js_keys(row)
                .into_iter()
                .map(|k| match expr::compute(&js::str_of(row.get(k)), &vars) {
                    Ok((v, _)) => js::num_str(v),
                    Err(_) => "!".to_string(),
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// `renameInValues(features, from, to)`: a parameter renamed (or written out as its value) in every cell.
pub fn rename_in_values(features: &mut [Value], from: &str, to: &str) {
    for f in features.iter_mut() {
        let ty = f.get("type").and_then(Value::as_str).unwrap_or("").to_string();
        if ty == "qrcode" || ty == "braille" {
            let text = js::str_of(f.get("text"));
            let repl = if to.starts_with('(') {
                to.chars().skip(1).collect::<Vec<_>>().iter().rev().skip(1).rev().collect::<String>()
            } else {
                format!("{{{to}}}")
            };
            jv::set(f, "text", Value::String(text.split(&format!("{{{from}}}")).collect::<Vec<_>>().join(&repl)));
            continue;
        }
        if ty != "pointpattern" {
            continue;
        }
        let Some(Value::Object(vals)) = f.get_mut("values") else { continue };
        for row in vals.values_mut() {
            if let Value::Object(r) = row {
                for v in r.values_mut() {
                    *v = Value::String(expr::rename_in(&js::str_of(Some(v)), from, to));
                }
            }
        }
    }
}

/// `namesInValues(f)`: the parameter names a pattern's cells use.
pub fn names_in_values(f: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(Value::Object(vals)) = f.get("values") {
        for n in js_keys(vals) {
            if let Some(Value::Object(row)) = vals.get(n) {
                for k in js_keys(row) {
                    if let Ok(p) = expr::parse(&js::str_of(row.get(k)), None) {
                        for u in p.uses {
                            if !out.contains(&u) {
                                out.push(u);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// `parseBlock(text, names)`: text copied from a spreadsheet to rows of cells. Cells are split at tabs, else at semicolons, else at commas
/// (not inside a formula with brackets). A first line with nothing that reads as a number or a formula of the part's names is a heading.
pub fn parse_block(text: &str, names: &[String]) -> Vec<Vec<String>> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let t = t.trim_end_matches(['\r', '\n']);
    let lines: Vec<&str> = split_lines_any(t);
    let all = lines.join("\n");
    let sep = if all.contains('\t') {
        Some('\t')
    } else if all.contains(';') {
        Some(';')
    } else if all.contains(',') && !all.contains('(') {
        Some(',')
    } else {
        None
    };
    let mut rows: Vec<Vec<String>> = lines
        .iter()
        .map(|l| match sep {
            Some(s) => split_csv_sep(l, s),
            None => vec![(*l).to_string()],
        })
        .map(|r| r.into_iter().map(|c| js::trim(&c).to_string()).collect())
        .collect();
    if rows.len() > 1
        && rows[0].iter().any(|c| !c.is_empty())
        && rows[0].iter().all(|c| c.is_empty() || expr::parse(c, Some(names)).is_err())
    {
        rows.remove(0);
    }
    rows
}
/// `s.split(/\r\n|\r|\n/)`.
fn split_lines_any(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let (mut start, mut i) = (0, 0);
    while i < b.len() {
        if b[i] == b'\r' || b[i] == b'\n' {
            out.push(&s[start..i]);
            if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}
/// `splitCsv(line, sep)` with one separator.
fn split_csv_sep(line: &str, sep: char) -> Vec<String> {
    let (mut out, mut cur, mut q) = (Vec::new(), String::new(), false);
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if q {
            if c == '"' && chars.get(i + 1) == Some(&'"') {
                cur.push('"');
                i += 1;
            } else if c == '"' {
                q = false;
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            q = true;
        } else if c == sep {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        i += 1;
    }
    out.push(cur);
    out
}
