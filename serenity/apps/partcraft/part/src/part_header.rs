//! The header keys of a part file that `read_part` did not read: `imported` (history-imported.js `readImported`), `openReport`
//! (open-report.js `readReportObject`), `pmi` (part-pmi.js `cleanPmi`), `plateCheck` of an extrude, the Wall rule and `followWall`
//! (wall-rule.js), the kernel the part names, `meshOk`, `designKind`, and the two registries a file carries with it: `ownForms`
//! (checked through a fresh [`crate::sheet_forms_own::OwnForms`]) and `threadSizes` (checked through a hook the thread-sizes port
//! installs with [`set_thread_sizes_hook`]; with none installed the key is passed over, as an older reader does).

use crate::js;
use crate::jv;
use crate::sketch;
use serde_json::{Map, Value};
use std::sync::OnceLock;

/// The kernels a part names (`KERNEL_CHOICES`).
pub const KERNEL_CHOICES: [&str; 2] = ["exact", "mesh"];
pub const MAX_STEPS: usize = 5000;
pub const MAX_SKETCHES: usize = 500;
const MAX_STORED_POINTS: f64 = 60000.0;
const LEVELS: [&str; 3] = ["error", "warning", "note"];
const MAX_TEXT: usize = 300;
const MAX_ITEMS: usize = 500;

/// A check of a file's `threadSizes` (thread-sizes.js `adoptPartSizes`): the refusal in words when damaged.
pub type SizesHook = fn(Option<&Value>) -> Result<(), String>;
static SIZES: OnceLock<SizesHook> = OnceLock::new();
/// Install the check of `threadSizes` (once). Returns false when one is installed already.
pub fn set_thread_sizes_hook(h: SizesHook) -> bool {
    SIZES.set(h).is_ok()
}

fn word(v: Option<&Value>, n: usize) -> String {
    let s: String = js::str_of(v).chars().map(|c| if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c }).collect();
    js::slice16(&s, n)
}
/// open-report.js `clean`: controls and angle brackets to a space, runs of white space to one, trimmed, cut.
fn clean(v: Option<&Value>, n: usize) -> String {
    let s: String = js::str_of(v).chars().map(|c| if c <= '\u{1f}' || c == '\u{7f}' || c == '<' || c == '>' { ' ' } else { c }).collect();
    let is_ws = |c: char| c.is_whitespace() || c == '\u{feff}';
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        if is_ws(c) {
            gap = true;
        } else {
            if gap {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    // the JS collapses runs to one space and then trims: a leading or trailing run is dropped
    let out = out.trim_start_matches(' ').to_string();
    js::slice16(out.trim_end_matches(' '), n)
}

// ---------------------------------------------------------------- history-imported.js

/// `readImported(raw)`: a clean copy of the history another program's file stores, or `None`.
pub fn read_imported(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| jv::truthy(Some(r)))?;
    let steps = raw.get("steps").and_then(Value::as_array)?;
    let sketches_in = raw.get("sketches").and_then(Value::as_array)?;
    if !jv::is_str(raw.get("from"), "sldprt") {
        return None;
    }
    let nums = |a: Option<&Value>| {
        jv::as_arr(a).is_some_and(|a| a.len() == 3 && a.iter().all(|v| jv::finite(Some(v)).is_some_and(|x| x.abs() < 1e9)))
    };
    let mut sketches: Vec<Value> = Vec::new();
    let mut moved: Vec<(usize, usize)> = Vec::new();
    for (i, s) in sketches_in.iter().take(MAX_SKETCHES).enumerate() {
        let p = s.get("plane");
        let kind = p.and_then(|p| p.get("kind")).and_then(Value::as_str);
        let name = p.and_then(|p| p.get("name")).and_then(Value::as_str);
        let plane = if kind == Some("base") && name.is_some_and(|n| crate::vec::base_plane(n).is_some()) {
            jv::obj(vec![("kind", "base".into()), ("name", name.unwrap_or("").into())])
        } else if kind == Some("fixed")
            && nums(p.and_then(|p| p.get("o")))
            && nums(p.and_then(|p| p.get("n")))
            && p.and_then(|p| p.get("n"))
                .is_some_and(|n| js::hypot(&jv::arr(Some(n)).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect::<Vec<_>>()) > 1e-9)
        {
            let cp = |k: &str| Value::Array(jv::arr(p.and_then(|p| p.get(k))).to_vec());
            jv::obj(vec![("kind", "fixed".into()), ("o", cp("o")), ("n", cp("n"))])
        } else {
            continue;
        };
        // a damaged sketch is left out; its step stays
        if let Ok(sk) = sketch::read_sketch(s.get("sketch")) {
            sketches.push(jv::obj(vec![("name", word(s.get("name"), 120).into()), ("plane", plane), ("sketch", sk)]));
            moved.push((i, sketches.len().saturating_sub(1)));
        }
    }
    let steps: Vec<Value> = steps
        .iter()
        .take(MAX_STEPS)
        .filter(|s| jv::truthy(Some(s)) && (s.is_object() || s.is_array()))
        .map(|s| {
            let dims: Vec<Value> = match s.get("dims").and_then(Value::as_array) {
                Some(d) => d.iter().take(200).map(|x| Value::String(word(Some(x), 130))).collect(),
                None => Vec::new(),
            };
            let at = jv::int(s.get("sketch")).and_then(|n| moved.iter().find(|(i, _)| (*i as f64) == n).map(|(_, k)| *k));
            jv::obj(vec![
                ("name", word(s.get("name"), 120).into()),
                ("type", word(s.get("type"), 80).into()),
                ("dims", Value::Array(dims)),
                ("sketch", at.map_or(Value::Null, jv::unum)),
            ])
        })
        .collect();
    if steps.is_empty() {
        return None;
    }
    Some(jv::obj(vec![("from", "sldprt".into()), ("steps", Value::Array(steps)), ("sketches", Value::Array(sketches))]))
}

// ---------------------------------------------------------------- open-report.js

fn plus(v: Option<&Value>) -> f64 {
    let n = match v {
        Some(Value::Array(a)) if a.len() > 1 => f64::NAN,
        Some(x) => cc_cad::js::to_number(x),
        None => f64::NAN,
    };
    if n.is_nan() { 0.0 } else { n }
}
fn add_item(items: &mut Vec<Value>, level: Option<&Value>, code: Option<&Value>, text: Option<&Value>, wh: Option<&Value>) {
    if items.len() >= MAX_ITEMS {
        return;
    }
    let level = level.and_then(Value::as_str).filter(|l| LEVELS.contains(l)).unwrap_or("note");
    let mut it = jv::obj(vec![("level", level.into()), ("code", clean(code, 80).into()), ("text", clean(text, MAX_TEXT).into())]);
    if let Some(w) = wh.filter(|w| w.is_object() || w.is_array()) {
        let p = |k: &str| jv::num(plus(w.get(k)));
        jv::set(&mut it, "where", jv::obj(vec![("x", p("x")), ("y", p("y")), ("z", p("z"))]));
    }
    items.push(it);
}

/// `readReportObject(o)`: a report read back from a part file (shape checked, strings cut), or `None`. `Err` is the TypeError the
/// JavaScript throws for an item that is `null`.
pub fn read_report_object(o: Option<&Value>) -> Result<Option<Value>, String> {
    let Some(o) = o.filter(|o| o.is_object() || o.is_array()) else { return Ok(None) };
    let size = match o.get("size") {
        Some(Value::Number(n)) if n.as_f64().is_some_and(|x| x.is_finite() && x >= 0.0) => o.get("size").cloned().unwrap_or(Value::Null),
        _ => jv::num(0.0),
    };
    let unit = if jv::truthy(o.get("unit")) { Value::String(clean(o.get("unit"), 10)) } else { Value::Null };
    let (mut level, mut tested) = (String::new(), String::new());
    if o.get("level").and_then(Value::as_str).is_some_and(|l| ["bodies", "names", "colors"].contains(&l))
        && o.get("tested").and_then(Value::as_str).is_some_and(|l| ["good", "partial", "early"].contains(&l))
    {
        level = jv::s(o, "level").to_string();
        tested = jv::s(o, "tested").to_string();
    }
    let mut counts = Map::new();
    let entries: Vec<(String, Value)> = match o.get("counts") {
        Some(Value::Object(m)) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Some(Value::Array(a)) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        _ => Vec::new(),
    };
    for (k, v) in entries {
        if jv::finite(Some(&v)).is_some() {
            counts.insert(clean(Some(&Value::String(k)), 40), v);
        }
    }
    let mut items: Vec<Value> = Vec::new();
    for i in jv::arr(o.get("items")) {
        if i.is_null() {
            return Err("Cannot read properties of null (reading 'level')".into());
        }
        add_item(&mut items, i.get("level"), i.get("code"), i.get("text"), i.get("where"));
    }
    let c = o.get("check").filter(|c| jv::truthy(Some(c)));
    let cn = |k: &str| {
        let n = plus(c.and_then(|c| c.get(k)));
        jv::num(n)
    };
    let boxv = c
        .and_then(|c| c.get("box"))
        .filter(|b| b.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(|x| jv::finite(Some(x)).is_some())));
    let mut check = jv::obj(vec![
        ("closed", cn("closed")),
        ("open", cn("open")),
        ("openEdges", cn("openEdges")),
        ("flipped", cn("flipped")),
        ("box", boxv.cloned().unwrap_or(Value::Null)),
    ]);
    if c.is_some_and(|c| jv::is_true(c.get("none"))) {
        jv::set(&mut check, "none", true.into());
    }
    Ok(Some(jv::obj(vec![
        ("format", clean(o.get("format"), 40).into()),
        ("version", clean(o.get("version"), 60).into()),
        ("name", clean(o.get("name"), 200).into()),
        ("size", size),
        ("unit", unit),
        ("level", level.into()),
        ("tested", tested.into()),
        ("counts", Value::Object(counts)),
        ("items", Value::Array(items)),
        ("check", check),
    ])))
}

// ---------------------------------------------------------------- part-pmi.js

const PMI_CODES: [&str; 12] =
    ["nofit", "gtol", "datum", "sw_plain", "no_face", "letter", "refused", "too_many_lines", "no_value", "no_lines", "unread", "sw_unread"];
fn ctrl_to_space(s: &str, n: usize) -> String {
    let t: String = s.chars().map(|c| if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c }).collect();
    js::slice16(&t, n)
}
/// `cleanPmi(raw)`: the stored callouts, checked (a file is untrusted), or `None`.
pub fn clean_pmi(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object() || r.is_array())?;
    let mut points = 0.0;
    let mut drawn: Vec<Value> = Vec::new();
    for c in jv::arr(raw.get("drawn")).iter().take(2000) {
        let mut strokes: Vec<Value> = Vec::new();
        for s in jv::arr(c.get("strokes")) {
            let Some(a) = s.as_array() else { continue };
            if a.len() < 6 || a.len() % 3 != 0 || !a.iter().all(|v| jv::finite(Some(v)).is_some_and(|x| x.abs() <= 1e7)) {
                continue;
            }
            let add = (a.len() / 3) as f64;
            if points + add > MAX_STORED_POINTS {
                break;
            }
            points += add;
            strokes.push(s.clone());
        }
        if !strokes.is_empty() {
            drawn.push(jv::obj(vec![
                ("name", ctrl_to_space(&js::str_of(c.get("name")), 60).into()),
                ("meaning", jv::truthy(c.get("meaning")).into()),
                ("strokes", Value::Array(strokes)),
            ]));
        }
    }
    let left: Vec<Value> = jv::arr(raw.get("left"))
        .iter()
        .filter(|x| {
            jv::truthy(Some(x))
                && x.get("code").and_then(Value::as_str).is_some_and(|c| PMI_CODES.contains(&c))
                && jv::int(x.get("n")).is_some_and(|n| n > 0.0)
        })
        .map(|x| jv::obj(vec![("code", x.get("code").cloned().unwrap_or(Value::Null)), ("n", x.get("n").cloned().unwrap_or(Value::Null))]))
        .collect();
    let list: Vec<Value> =
        jv::arr(raw.get("list")).iter().take(500).filter_map(Value::as_str).map(|x| Value::String(ctrl_to_space(x, 80))).collect();
    if drawn.is_empty() && left.is_empty() && list.is_empty() && !jv::truthy(raw.get("source")) {
        return None;
    }
    let source = if jv::truthy(raw.get("source")) { js::slice16(&js::str_of(raw.get("source")), 30) } else { String::new() };
    let mut out = jv::obj(vec![("source", source.into()), ("drawn", Value::Array(drawn))]);
    if !list.is_empty() {
        jv::set(&mut out, "list", Value::Array(list));
    }
    jv::set(&mut out, "left", Value::Array(left));
    if jv::is_true(raw.get("hidden")) {
        jv::set(&mut out, "hidden", true.into());
    }
    if jv::is_true(raw.get("all")) {
        jv::set(&mut out, "all", true.into());
    }
    Some(out)
}

// ---------------------------------------------------------------- the header

/// The header keys of a part file after `readInfo` and `resolution`: kernel, meshOk, designKind, imported, openReport, pmi, and the two
/// registries a file carries (`ownForms`, `threadSizes`), which are checked and may refuse the file. `Err` is the refusal.
pub fn read_header(j: &Value, part: &mut Value) -> Result<(), String> {
    crate::asm_read17::read_info(Some(j), part);
    if let Some(k) = j.get("kernel").and_then(Value::as_str).filter(|k| KERNEL_CHOICES.contains(k)) {
        jv::set(part, "kernel", k.into());
    }
    if let Some(b) = j.get("meshOk").and_then(Value::as_bool) {
        jv::set(part, "meshOk", b.into());
    }
    if jv::is_str(j.get("designKind"), "both") {
        jv::set(part, "designKind", "both".into());
    }
    if let Some(h) = j.get("imported").filter(|v| jv::truthy(Some(v))).and_then(|v| read_imported(Some(v))) {
        jv::set(part, "imported", h);
    }
    if let Some(rep) = j.get("openReport").filter(|v| jv::truthy(Some(v))) {
        if let Some(r) = read_report_object(Some(rep))? {
            jv::set(part, "openReport", r);
        }
    }
    if let Some(p) = j.get("pmi").filter(|v| jv::truthy(Some(v))).and_then(|v| clean_pmi(Some(v))) {
        jv::set(part, "pmi", p);
    }
    Ok(())
}

/// The two registries a file carries, read before its steps (`adoptPartForms(j.ownForms)`, `adoptPartSizes(j.threadSizes)`).
pub fn check_registries(j: &Value) -> Result<(), String> {
    crate::sheet_forms_own::OwnForms::default().adopt_part_forms(j.get("ownForms"))?;
    if let Some(h) = SIZES.get() {
        h(j.get("threadSizes"))?;
    }
    Ok(())
}

/// An extrude's `plateCheck`: how far a plate read from a file stands from it.
pub fn read_plate_check(f: &Value) -> Option<Value> {
    let pc = f.get("plateCheck").filter(|p| p.is_object() || p.is_array())?;
    let mut o = Map::new();
    for k in ["max", "mean", "volumeDiff", "noise"] {
        o.insert(
            k.to_string(),
            match jv::finite(pc.get(k)) {
                Some(_) => pc.get(k).cloned().unwrap_or(Value::Null),
                None => Value::Null,
            },
        );
    }
    Some(Value::Object(o))
}

/// part.js `picture`: a step's picture parameters name.
pub fn picture_ok(f: &Value, ty: &str) -> Option<Value> {
    let p = f.get("picture").and_then(Value::as_str)?;
    let mut cs = p.chars();
    let ok = cs.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && p.len() <= 40
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_');
    (ok && ["extrude", "emboss"].contains(&ty)).then(|| Value::String(p.to_string()))
}

// ---------------------------------------------------------------- configs.js: a row's `texts` (0.16 MW.1149)

const WORD_MAX: usize = 200;
/// A configuration row's `texts` (`{ <word or choice name>: string }`) checked against the part's text variables (`vars`, the part
/// file's own `params.vars`: `kind` 'word' or 'choice', and a choice's `choices`). `Ok(None)` when the row has none.
pub fn read_row_texts(r: &Value, name: &str, vars: &[Value]) -> Result<Option<Value>, String> {
    use crate::i18n::{F, t};
    let values_err = || t("configs.err.values", &[("name", F::S(name.to_string()))]);
    let Some(texts) = r.get("texts") else { return Ok(None) };
    let Some(m) = texts.as_object().filter(|_| jv::truthy(Some(texts))) else { return Err(values_err()) };
    let mut out = Map::new();
    for (k, v) in m {
        let w = vars.iter().find(|x| jv::is_str(x.get("name"), k));
        let Some(w) = w.filter(|w| jv::is_str(w.get("kind"), "word") || jv::is_str(w.get("kind"), "choice")) else {
            return Err(t("configs.err.unknown", &[("name", F::S(name.to_string())), ("param", F::S(js::slice16(k, 40)))]));
        };
        let Some(s) = v.as_str() else { return Err(format!("{name}: {}", values_err())) };
        let text = if jv::is_str(w.get("kind"), "choice") {
            if !jv::arr(w.get("choices")).iter().any(|c| c.as_str() == Some(s)) {
                let said =
                    t("param.choice_not_listed", &[("name", F::S(js::str_of(w.get("name")))), ("value", F::S(js::text(Some(v), 40)))]);
                return Err(format!("{name}: {said}"));
            }
            s.to_string()
        } else {
            let c = js::strip_ctrl(s);
            if js::len16(&c) > WORD_MAX {
                return Err(format!("{name}: {}", t("param.word_too_long", &[("max", F::N(WORD_MAX as f64))])));
            }
            c
        };
        out.insert(k.clone(), Value::String(text));
    }
    Ok(if out.is_empty() { None } else { Some(Value::Object(out)) })
}
