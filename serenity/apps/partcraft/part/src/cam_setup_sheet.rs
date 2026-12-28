//! cam-setup-sheet.js — the page the operator reads at the machine (0.17.0): the stand-alone helpers `wholeSeconds`,
//! `margins`, `escapeHtml` and `timeWords`. `sheetData` and `sheetHtml` stand on the program results and the part-units
//! module and are not here.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

/// `wholeSeconds(list, total)`: times in whole seconds that add up to the rounded total (the largest remainders are rounded up).
pub fn whole_seconds(list: &[f64], total: Option<f64>) -> Vec<f64> {
    let total = total.unwrap_or_else(|| list.iter().fold(0.0, |a, b| a + b));
    let mut out: Vec<f64> = list.iter().map(|v| v.floor()).collect();
    let mut left = js::round(total) - out.iter().fold(0.0, |a, b| a + b);
    let mut order: Vec<(f64, usize)> = list.iter().enumerate().map(|(i, v)| (v - out[i], i)).collect();
    order.sort_by(|a, b| {
        let d = b.0 - a.0;
        if d != 0.0 && !d.is_nan() {
            return if d < 0.0 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        a.1.cmp(&b.1)
    });
    let mut k = 0;
    while left > 0.0 && !order.is_empty() {
        out[order[k % order.len()].1] += 1.0;
        k += 1;
        left -= 1.0;
    }
    out
}

/// `margins(stock, box)`: the stock around the part box (`above`, `below`, `xLo`, `xHi`, `yLo`, `yHi`), None without either.
pub fn margins(stock: Option<&Value>, box_: Option<&Value>) -> Option<Value> {
    let (stock, b) = (stock.filter(|v| !v.is_null())?, box_.filter(|v| !v.is_null())?);
    let g = |v: &Value, w: &str, k: usize| jv::as_num(jv::arr(v.get(w)).get(k)).unwrap_or(f64::NAN);
    Some(jv::obj(vec![
        ("above", jv::num(g(stock, "max", 2) - g(b, "max", 2))),
        ("below", jv::num(g(b, "min", 2) - g(stock, "min", 2))),
        ("xLo", jv::num(g(b, "min", 0) - g(stock, "min", 0))),
        ("xHi", jv::num(g(stock, "max", 0) - g(b, "max", 0))),
        ("yLo", jv::num(g(b, "min", 1) - g(stock, "min", 1))),
        ("yHi", jv::num(g(stock, "max", 1) - g(b, "max", 1))),
    ]))
}

/// `escapeHtml(s)`: `& < > " '` as entities.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// `timeWords(s)`: seconds as "H h M min" from an hour on, else "M min S s".
pub fn time_words(s: f64) -> String {
    let m = (s / 60.0).floor();
    let r = js::round(s - m * 60.0);
    if m >= 60.0 {
        t("mfg.time.h_min", &[("h", F::from((m / 60.0).floor())), ("m", F::from(m % 60.0))])
    } else {
        t("mfg.time.min_s", &[("m", F::from(m)), ("s", F::from(r))])
    }
}

// ---------------------------------------------------------------- the data

use crate::cam::{op_type_label, origin_label, pin_dia_of, pin_twin};
use crate::cam_fixtures::{FIXTURE_SIZES, fixture_name, size_key};
use crate::cam_paths::{seg_points, segments};
use crate::cam_tools::{describe_tool, kind_label};
use crate::drawing_units::{Units, read_units};
use crate::part_units as pu;

fn is_num(v: Option<&Value>) -> Option<f64> {
    jv::finite(v)
}

fn nul(v: Option<&Value>) -> Value {
    v.cloned().unwrap_or(Value::Null)
}

fn p_err(e: crate::cam_paths::PathError) -> String {
    format!("{e:?}")
}

/// Lowest and highest X Y Z of the moves as posted → `{min, max}`, or null. Tilted paths are in frames of their own and are
/// left out.
fn extents(paths: &[Value]) -> Result<Value, String> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let flat: Vec<Value> = paths.iter().filter(|p| !jv::truthy(p.get("frame").and_then(|f| f.get("Q")))).cloned().collect();
    for s in segments(&flat, None).map_err(p_err)? {
        for q in seg_points(&s, 0.01).map_err(p_err)? {
            for k in 0..3 {
                let v = jv::as_num(q.get(k)).unwrap_or(f64::NAN);
                if v < min[k] {
                    min[k] = v;
                }
                if v > max[k] {
                    max[k] = v;
                }
            }
        }
    }
    Ok(if min[0].is_finite() { jv::obj(vec![("min", jv::nums(&min)), ("max", jv::nums(&max))]) } else { Value::Null })
}

fn third(v: &Value, k: &str, i: usize) -> f64 {
    jv::as_num(jv::arr(v.get(k)).get(i)).unwrap_or(f64::NAN)
}

/// `sheetData(study, result, opts)`: the operator's page as plain data (lengths in mm, feeds in mm/min, times in s).
/// `tool_name` is `opts.toolName` (the tool's name, else `describeTool`).
pub fn sheet_data(study: &Value, result: &Value, opts: &Value, tool_name: Option<&dyn Fn(&Value) -> String>) -> Result<Value, String> {
    let s_setup = study.get("setup").cloned().unwrap_or(Value::Null);
    let setup = if jv::truthy(opts.get("setupNow")) { opts["setupNow"].clone() } else { s_setup.clone() };
    let stock = result.get("stock").cloned().unwrap_or(Value::Null);
    let all_paths: Vec<Value> = jv::arr(result.get("paths")).to_vec();
    let written: Vec<Value> = all_paths
        .iter()
        .filter(|p| {
            !jv::truthy(p.get("suppressed"))
                && !jv::truthy(p.get("error"))
                && (!jv::arr(p.get("moves")).is_empty() || (jv::s(p, "kind") == "manual" && !jv::arr(p.get("lines")).is_empty()))
        })
        .cloned()
        .collect();
    let sd = s_setup.get("sides").filter(|v| jv::truthy(Some(v))).cloned();
    let sided = sd.is_some();
    let flagged: Vec<String> = jv::arr(opts.get("flagged")).iter().map(|v| js::str_of(Some(v))).collect();
    let default_name = |x: &Value| if jv::truthy(x.get("name")) { js::str_of(x.get("name")) } else { describe_tool(x) };
    let tname = |x: &Value| match tool_name {
        Some(f) => f(x),
        None => default_name(x),
    };
    let tool_of = |p: &Value| -> Option<Value> {
        if jv::s(p, "kind") == "manual" { None } else { p.get("tool").filter(|v| jv::truthy(Some(v))).cloned() }
    };
    let id_of = |v: Option<&Value>| js::string_of(v);

    // time of each operation, the tool change before it included, as cam-sim.js counts them
    let change = jv::as_num(s_setup.get("machine").and_then(|m| m.get("toolChange"))).filter(|v| *v != 0.0).unwrap_or(0.0);
    let per_op = result.get("time").and_then(|t| t.get("perOp"));
    let mut extra: Vec<(String, f64)> = Vec::new();
    let mut prev: Option<String> = None;
    let mut changes = 0.0;
    let mut changes_a = 0.0;
    let mut changes_b = 0.0;
    for p in &written {
        if jv::arr(p.get("moves")).is_empty() || !jv::truthy(p.get("tool")) {
            continue;
        }
        let tid = id_of(p["tool"].get("id"));
        if prev.as_deref() == Some(tid.as_str()) {
            continue;
        }
        if prev.is_some() {
            changes += 1.0;
            let oid = id_of(p.get("op").and_then(|o| o.get("id")));
            if p.get("op").is_some_and(|o| jv::s(o, "side") == "b") {
                changes_b += 1.0;
            } else {
                changes_a += 1.0;
            }
            match extra.iter_mut().find(|(k, _)| *k == oid) {
                Some(e) => e.1 += change,
                None => extra.push((oid, change)),
            }
        }
        prev = Some(tid);
    }

    let side_keys: Vec<Option<&str>> = if sided { vec![Some("a"), Some("b")] } else { vec![None] };
    let mut sides_out: Vec<Value> = Vec::new();
    for side in side_keys {
        let mine: Vec<Value> = written
            .iter()
            .filter(|p| match side {
                None => true,
                Some(sd) => (if p.get("op").is_some_and(|o| jv::s(o, "side") == "b") { "b" } else { "a" }) == sd,
            })
            .cloned()
            .collect();
        // one row for an operation cut at more places
        let mut by_op: Vec<(String, Vec<Value>)> = Vec::new();
        for p in &mine {
            let id = id_of(p.get("op").and_then(|o| o.get("id")));
            match by_op.iter_mut().find(|(k, _)| *k == id) {
                Some(e) => e.1.push(p.clone()),
                None => by_op.push((id, vec![p.clone()])),
            }
        }
        let mut tools: Vec<Value> = Vec::new();
        let mut ops: Vec<Value> = Vec::new();
        for (i, (_, list)) in by_op.iter().enumerate() {
            let p = &list[0];
            let op = p.get("op").cloned().unwrap_or(Value::Null);
            let tool = tool_of(p);
            let sp = p.get("speeds").filter(|v| jv::truthy(Some(v)));
            let prm = op.get("params").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| jv::obj(vec![]));
            if let Some(tool) = &tool {
                let pos = tools.iter().position(|x| jv::strict_eq(x.get("id"), tool.get("id")));
                let idx = match pos {
                    Some(k) => k,
                    None => {
                        let kind = jv::s(tool, "kind");
                        let corner = if kind == "bull" || kind == "turn" || kind == "groove" {
                            nul(tool.get("cornerR"))
                        } else if kind == "ball" {
                            jv::num(jv::n(tool, "d") / 2.0)
                        } else {
                            jv::num(0.0)
                        };
                        let holder = tool.get("holder").filter(|v| jv::truthy(Some(v)));
                        tools.push(jv::obj(vec![
                            ("id", nul(tool.get("id"))),
                            ("number", nul(tool.get("number"))),
                            ("name", tname(tool).into()),
                            ("kind", if kind_known(kind) { kind_label(kind) } else { kind.to_string() }.into()),
                            ("d", nul(tool.get("d"))),
                            ("cornerR", corner),
                            ("flutes", nul(tool.get("flutes"))),
                            ("stickout", holder.map_or(Value::Null, |h| nul(h.get("stickout")))),
                            (
                                "holder",
                                holder.map_or(Value::Null, |h| if jv::truthy(h.get("name")) { nul(h.get("name")) } else { "".into() }),
                            ),
                            ("ops", Value::Array(vec![])),
                        ]));
                        tools.len() - 1
                    }
                };
                if let Some(Value::Array(a)) = tools[idx].get_mut("ops") {
                    a.push(jv::num((i + 1) as f64));
                }
            }
            let ext = extents(list)?;
            let info = p.get("info").filter(|v| jv::truthy(Some(v)));
            let inf = |k: &str| info.and_then(|i| i.get(k));
            let even = jv::s(&prm, "clearing") == "even";
            let over = if even {
                nul(inf("evenWidth"))
            } else if let (Some(so), Some(t)) = (is_num(prm.get("stepover")), &tool) {
                jv::num(so * jv::n(t, "d"))
            } else if let (Some(en), Some(t)) = (is_num(prm.get("engagement")), &tool) {
                jv::num(en * jv::n(t, "d"))
            } else {
                Value::Null
            };
            let manual = jv::s(p, "kind") == "manual";
            let lathe = sp.is_some_and(|s| jv::truthy(s.get("lathe")));
            let probe = sp.is_some_and(|s| jv::truthy(s.get("probe")));
            let stepdown = if manual || inf("chamferDepth").is_some() {
                Value::Null
            } else if even {
                nul(inf("deepStep"))
            } else if let Some(sdn) = is_num(prm.get("stepdown")) {
                jv::num(sdn)
            } else if let (Some(pk), true) =
                (is_num(prm.get("peck")), jv::s(&prm, "cycle") == "peck" || jv::s(&prm, "cycle") == "chipbreak")
            {
                jv::num(pk)
            } else {
                Value::Null
            };
            let deepest = if ext.is_null() {
                let segs = segments(list, None).map_err(p_err)?;
                let mut all: Vec<f64> = Vec::new();
                for s in &segs {
                    all.push(third(s, "a", 2));
                    all.push(third(s, "b", 2));
                }
                if all.is_empty() { Value::Null } else { jv::num(all.iter().fold(f64::INFINITY, |a, b| js::min(a, *b))) }
            } else {
                jv::num(third(&ext, "min", 2))
            };
            let seconds = per_op
                .and_then(|po| po.get(id_of(op.get("id"))))
                .and_then(|v| jv::as_num(Some(v)))
                .filter(|v| *v != 0.0 && !v.is_nan())
                .unwrap_or(0.0)
                + extra.iter().find(|(k, _)| *k == id_of(op.get("id"))).map_or(0.0, |e| e.1);
            let in_flagged = flagged.contains(&id_of(op.get("id")));
            let warn = in_flagged
                || list.iter().any(|x| !jv::arr(x.get("warnings")).is_empty() || jv::truthy(x.get("sim").and_then(|s| s.get("gouges"))));
            let mut uniq: Vec<Value> = Vec::new();
            for x in list {
                for w in jv::arr(x.get("warnings")) {
                    if !uniq.iter().any(|u| jv::strict_eq(Some(u), Some(w))) {
                        uniq.push(w.clone());
                    }
                }
            }
            let order = inf("order").filter(|o| jv::truthy(Some(o)) && o.as_str() != Some("near")).cloned();
            ops.push(jv::obj(vec![
                ("n", jv::num((i + 1) as f64)),
                ("id", nul(op.get("id"))),
                ("name", nul(op.get("name"))),
                ("kind", op_type_label(jv::s(&op, "type")).unwrap_or_else(|| js::str_of(op.get("type"))).into()),
                (
                    "manual",
                    if manual {
                        let l = if jv::truthy(p.get("lines")) { jv::arr(p.get("lines")).len() } else { jv::arr(op.get("lines")).len() };
                        jv::unum(l)
                    } else {
                        Value::Null
                    },
                ),
                ("tool", tool.as_ref().map_or(Value::Null, |t| nul(t.get("number")))),
                ("rpm", if sp.is_some() && !probe && !lathe { nul(sp.and_then(|s| s.get("rpm"))) } else { Value::Null }),
                (
                    "css",
                    if lathe && !jv::nullish(sp.and_then(|s| s.get("css"))) { nul(sp.and_then(|s| s.get("css"))) } else { Value::Null },
                ),
                (
                    "latheRpm",
                    if lathe && jv::nullish(sp.and_then(|s| s.get("css"))) { nul(sp.and_then(|s| s.get("rpm"))) } else { Value::Null },
                ),
                ("feed", sp.map_or(Value::Null, |s| nul(s.get("feed")))),
                ("perRev", Value::Bool(lathe)),
                ("plunge", if sp.is_some() && !probe && !lathe { nul(sp.and_then(|s| s.get("plunge"))) } else { Value::Null }),
                ("stepdown", stepdown),
                ("cycle", if jv::truthy(inf("cycle")) { nul(inf("cycle")) } else { Value::Null }),
                ("pitch", nul(inf("pitch"))),
                ("order", order.unwrap_or(Value::Null)),
                ("chamferDia", if inf("chamferDepth").is_some() { nul(prm.get("chamferDia")) } else { Value::Null }),
                ("stepover", if manual { Value::Null } else { over }),
                ("deepest", deepest),
                ("tilted", Value::Bool(list.iter().any(|x| jv::truthy(x.get("frame").and_then(|f| f.get("Q")))))),
                ("coolant", if manual || jv::s(p, "kind") == "probe" { Value::Null } else { nul(setup.get("coolant")) }),
                ("seconds", jv::num(seconds)),
                ("warn", Value::Bool(warn)),
                ("warnings", Value::Array(uniq)),
            ]));
        }
        let secs: Vec<f64> = ops.iter().map(|o| jv::n(o, "seconds")).collect();
        let sum = secs.iter().fold(0.0, |a, b| a + b);
        let time = result.get("time");
        let total = match side {
            Some(sd) => is_num(time.and_then(|t| t.get("sides")).and_then(|s| s.get(sd))).unwrap_or(sum),
            None => is_num(time.and_then(|t| t.get("seconds"))).unwrap_or(sum),
        };
        let whole = whole_seconds(&secs, Some(total));
        for (o, w) in ops.iter_mut().zip(whole) {
            jv::set(o, "seconds", jv::num(w));
        }
        let plain = match side {
            Some(sd) => time.and_then(|t| t.get("plainSides")).and_then(|s| s.get(sd)),
            None => time.and_then(|t| t.get("plain")),
        };
        let mut totals = jv::obj(vec![("seconds", jv::num(js::round(total)))]);
        if jv::truthy(plain) {
            jv::set(&mut totals, "plain", jv::num(js::round(jv::as_num(plain).unwrap_or(f64::NAN))));
        }
        jv::set(
            &mut totals,
            "toolChanges",
            jv::num(match side {
                Some("b") => changes_b,
                Some(_) => changes_a,
                None => changes,
            }),
        );
        jv::set(&mut totals, "extents", extents(&mine)?);
        sides_out.push(jv::obj(vec![
            ("side", side.map_or(Value::Null, |s| s.into())),
            ("tools", Value::Array(tools)),
            ("ops", Value::Array(ops)),
            ("totals", totals),
        ]));
    }

    let mut pins = Value::Null;
    if let Some(sdv) = sd.as_ref().filter(|s| !jv::arr(s.get("pins")).is_empty()) {
        let tool = jv::arr(study.get("tools")).iter().find(|x| jv::strict_eq(x.get("id"), sdv.get("pinTool")));
        let model = jv::obj(vec![("stock0", stock.clone())]);
        let at: Vec<Value> = jv::arr(sdv.get("pins"))
            .iter()
            .map(|p| {
                let pt =
                    [jv::as_num(jv::arr(Some(p)).first()).unwrap_or(f64::NAN), jv::as_num(jv::arr(Some(p)).get(1)).unwrap_or(f64::NAN)];
                pin_twin(&model, sdv, &pt).unwrap_or_else(|| p.clone())
            })
            .collect();
        let depth = if jv::nullish(sdv.get("pinDepth")) { jv::num(6.0) } else { nul(sdv.get("pinDepth")) };
        pins = jv::obj(vec![("d", jv::num(pin_dia_of(sdv, tool))), ("depth", depth), ("at", Value::Array(at))]);
    }

    let cyl = jv::s(&stock, "kind") == "cylinder";
    let size: Vec<f64> = (0..3).map(|k| third(&stock, "max", k) - third(&stock, "min", k)).collect();
    let left_out: Vec<Value> = all_paths
        .iter()
        .filter(|p| jv::truthy(p.get("error")) && !jv::truthy(p.get("suppressed")))
        .map(|p| nul(p.get("op").and_then(|o| o.get("name"))))
        .collect();
    let mut fixtures: Vec<Value> = Vec::new();
    for f in jv::arr(setup.get("fixtures")) {
        let o = result.get("origin").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| jv::nums(&[0.0, 0.0, 0.0]));
        let kind = jv::s(f, "kind");
        let sizes = FIXTURE_SIZES.iter().find(|(k, _)| *k == kind).ok_or_else(|| "FIXTURE_SIZES[f.kind] is not iterable".to_string())?.1;
        fixtures.push(jv::obj(vec![
            ("name", fixture_name(f).into()),
            ("kind", nul(f.get("kind"))),
            ("x", jv::num(jv::n(f, "x") - third(&jv::obj(vec![("o", o.clone())]), "o", 0))),
            ("y", jv::num(jv::n(f, "y") - third(&jv::obj(vec![("o", o.clone())]), "o", 1))),
            ("z", jv::num(jv::n(f, "z") - third(&jv::obj(vec![("o", o.clone())]), "o", 2))),
            ("turn", nul(f.get("turn"))),
            ("sizes", Value::Array(sizes.iter().map(|(k, ..)| Value::Array(vec![(*k).into(), nul(f.get(*k))])).collect())),
        ]));
    }
    let note_src = if !jv::nullish(opts.get("note")) {
        opts.get("note")
    } else if !jv::nullish(setup.get("note")) {
        setup.get("note")
    } else {
        None
    };
    Ok(jv::obj(vec![
        ("part", if jv::truthy(opts.get("partName")) { js::str_of(opts.get("partName")) } else { String::new() }.into()),
        ("date", if jv::truthy(opts.get("date")) { js::str_of(opts.get("date")) } else { String::new() }.into()),
        ("units", if jv::truthy(opts.get("units")) { nul(opts.get("units")) } else { Value::Null }),
        ("control", if jv::truthy(opts.get("control")) { nul(opts.get("control")) } else { "".into() }),
        ("machine", if jv::truthy(opts.get("machine")) { nul(opts.get("machine")) } else { "".into() }),
        ("material", if jv::truthy(opts.get("material")) { nul(opts.get("material")) } else { "".into() }),
        ("program", nul(setup.get("program"))),
        (
            "stock",
            jv::obj(vec![
                ("kind", if cyl { "cylinder" } else { "box" }.into()),
                ("d", if cyl { jv::num(2.0 * jv::n(&stock, "r")) } else { Value::Null }),
                ("size", jv::nums(&size)),
                ("margins", margins(Some(&stock), result.get("partBox")).unwrap_or(Value::Null)),
            ]),
        ),
        ("origin", origin_label(jv::s(&s_setup, "origin")).into()),
        ("offset", "G54".into()),
        ("note", js::str_of(note_src).into()),
        ("stale", Value::Bool(jv::truthy(opts.get("stale")))),
        ("findings", Value::Array(jv::arr(opts.get("findings")).iter().map(|v| Value::String(js::str_of(Some(v)))).collect())),
        ("leftOut", Value::Array(left_out)),
        ("turnAbout", sd.as_ref().map_or(Value::Null, |s| js::str_of(s.get("about")).to_uppercase().into())),
        ("pins", pins),
        ("sides", Value::Array(sides_out)),
        ("fixtures", Value::Array(fixtures)),
    ]))
}

fn kind_known(kind: &str) -> bool {
    crate::cam_tools::KINDS.iter().any(|(k, ..)| *k == kind)
}

// ---------------------------------------------------------------- the page

const CSS: &str = r#"
:root{color-scheme:light}
@page{margin:9mm}
*{box-sizing:border-box}
body{margin:0;padding:12px;background:#fff;color:#111;font:9.5pt/1.3 system-ui,-apple-system,"Segoe UI",Roboto,Arial,sans-serif}
.page{max-width:190mm;margin:0 auto}
.page+.page{break-before:page;page-break-before:always;margin-top:12mm}
h1{font-size:15pt;margin:0 0 1mm;overflow-wrap:anywhere}
h2{font-size:10pt;margin:3mm 0 1mm;border-bottom:1px solid #111}
p{margin:1mm 0}
.sub{color:#444}
.alert{border:2px solid #111;padding:1.5mm 2mm;margin:2mm 0;font-weight:600;break-inside:avoid}
.alert ul{margin:1mm 0 0;padding-inline-start:5mm}
.note{border:1px solid #111;padding:1.5mm 2mm;margin:2mm 0;white-space:pre-wrap;overflow-wrap:anywhere}
dl{display:grid;grid-template-columns:max-content 1fr;gap:.3mm 4mm;margin:2mm 0}
dt{font-weight:600}dd{margin:0;overflow-wrap:anywhere}
.pics{display:flex;gap:3mm;margin:2mm 0;break-inside:avoid}
figure{margin:0;flex:1;min-width:0;text-align:center}
figure img{max-width:100%;max-height:58mm;object-fit:contain;border:1px solid #bbb}
figcaption{font-size:8pt;color:#444}
table{width:100%;border-collapse:collapse;font-size:8pt}
th,td{border:1px solid #999;padding:.6mm 1mm;text-align:start;vertical-align:top;overflow-wrap:anywhere}
th{background:#eee;font-weight:600;overflow-wrap:normal}
thead{display:table-header-group}
tr{break-inside:avoid}
.r{text-align:end;white-space:nowrap}
.bar{display:flex;gap:4mm;align-items:center;justify-content:center;margin:0 0 4mm}
.bar button,.bar a{font:inherit;padding:1.5mm 4mm;border:1px solid #111;border-radius:2px;background:#fff;color:#111;text-decoration:none;cursor:pointer}
@media print{.bar{display:none}body{padding:0}.page+.page{margin-top:0}}
"#;

/// One picture of the page: its `data:image/png;base64,` source and caption.
pub struct Picture {
    pub src: String,
    pub caption: String,
}

fn png_src(s: &str) -> bool {
    s.strip_prefix("data:image/png;base64,")
        .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'='))
}

/// `sheetHtml(data, {pictures})`: one self-contained HTML text (no script, no outside link).
pub fn sheet_html(data: &Value, pictures: &[Picture]) -> String {
    let units: Option<Units> = data.get("units").filter(|v| jv::truthy(Some(v))).and_then(|v| read_units(Some(v)));
    let u = units.as_ref();
    let tt = |k: &str| t(k, &[]);
    let e = |s: &str| escape_html(s);
    let ev = |v: Option<&Value>| escape_html(&js::str_of(v));
    let len = |v: Option<&Value>| -> String {
        match is_num(v) {
            Some(x) => pu::num(js::fixed_num(x, 3), "len", u, 3),
            None => "–".to_string(),
        }
    };
    let lu = if pu::is_mm(u) {
        "mm".to_string()
    } else if u.is_some_and(|x| x.unit == "ftin") {
        "in".to_string()
    } else {
        pu::mark_of(u)
    };
    let fu = if pu::is_imperial(u) { "in" } else { "mm" };
    let ll = |v: Option<&Value>| -> String { if is_num(v).is_some() { format!("{} {}", len(v), lu) } else { "–".to_string() } };
    let feed = |v: Option<&Value>, dp: usize| -> String {
        match is_num(v) {
            Some(x) => pu::num(x, "feed", u, dp),
            None => "–".to_string(),
        }
    };
    let th = |key: &str, unit: &str| {
        format!("<th>{}{}</th>", e(&tt(key)), if unit.is_empty() { String::new() } else { format!(" ({})", e(unit)) })
    };
    let row = |k: &str, v: &str, id: &str| format!("<dt>{}</dt><dd data-s=\"{}\">{}</dd>", e(k), id, v);
    let sv = |v: &Value, k: &str| ev(v.get(k));
    let stock = data.get("stock").cloned().unwrap_or(Value::Null);
    let sizes_of = |v: &Value| -> Vec<Value> { jv::arr(v.get("size")).to_vec() };

    let stock_words = || -> String {
        let size = sizes_of(&stock);
        if jv::s(&stock, "kind") == "cylinder" {
            format!("⌀{} × {} {}", e(&len(stock.get("d"))), e(&len(size.get(2))), e(&lu))
        } else {
            format!("{} {}", size.iter().map(|v| e(&len(Some(v)))).collect::<Vec<_>>().join(" × "), e(&lu))
        }
    };
    let margin_words = || -> String {
        let Some(m) = stock.get("margins").filter(|v| jv::truthy(Some(v))) else { return String::new() };
        let g = |k: &str| jv::as_num(m.get(k)).unwrap_or(f64::NAN);
        let sides = [g("xLo"), g("xHi"), g("yLo"), g("yHi")];
        let even = sides.iter().all(|v| (v - sides[0]).abs() < 0.0005);
        let around = if even {
            ll(m.get("xLo"))
        } else {
            format!("X {} / {}, Y {} / {} {}", len(m.get("xLo")), len(m.get("xHi")), len(m.get("yLo")), len(m.get("yHi")), lu)
        };
        e(&t("mfg.sheet.margins", &[("above", F::S(ll(m.get("above")))), ("around", F::S(around)), ("below", F::S(ll(m.get("below"))))]))
    };
    let xyz = |p: &[Value]| format!("X {}  Y {}  Z {}", len(p.first()), len(p.get(1)), len(p.get(2)));
    let seq = |n: f64| js::num_str(n);

    let page = |sd: &Value, i: usize| -> String {
        let side = jv::as_str(sd.get("side")).unwrap_or("");
        let two = jv::truthy(sd.get("side"));
        let mut out: Vec<String> = vec!["<section class=\"page\" data-s=\"page\">".to_string()];
        out.push(format!(
            "<h1 data-s=\"title\">{}</h1><p class=\"sub\">{}{} · {}</p>",
            sv(data, "part"),
            e(&tt("mfg.sheet.title")),
            if two { format!(" · {}", e(&tt(if side == "b" { "mfg.sides.b" } else { "mfg.sides.a" }))) } else { String::new() },
            sv(data, "date")
        ));
        if jv::truthy(data.get("stale")) {
            out.push(format!("<div class=\"alert\" data-s=\"stale\">{}</div>", e(&tt("mfg.sheet.stale"))));
        }
        let findings = jv::arr(data.get("findings"));
        let left_out = jv::arr(data.get("leftOut"));
        if i == 0 && (!findings.is_empty() || !left_out.is_empty()) {
            let mut h = format!("<div class=\"alert\" data-s=\"findings\">{}<ul>", e(&tt("mfg.sheet.findings")));
            for f in findings {
                h.push_str(&format!("<li>{}</li>", ev(Some(f))));
            }
            if !left_out.is_empty() {
                let names: Vec<String> = left_out.iter().map(|v| js::str_of(Some(v))).collect();
                h.push_str(&format!(
                    "<li>{}</li>",
                    e(&t("mfg.post.left_out", &[("n", F::from(left_out.len() as f64)), ("names", F::S(names.join(", ")))]))
                ));
            }
            h.push_str("</ul></div>");
            out.push(h);
        }
        if side == "b" {
            out.push(format!(
                "<div class=\"alert\" data-s=\"turn\">{}</div>",
                e(&t("mfg.sides.turn_comment", &[("axis", F::S(js::str_of(data.get("turnAbout"))))]))
            ));
        }
        if jv::truthy(data.get("note")) {
            out.push(format!(
                "<div class=\"note\" data-s=\"note\"><strong>{}</strong><br>{}</div>",
                e(&tt("mfg.sheet.note")),
                sv(data, "note")
            ));
        }
        let m = margin_words();
        let mut dl = String::from("<dl>");
        dl.push_str(&row(&tt("mfg.stock"), &(stock_words() + &if m.is_empty() { String::new() } else { format!("<br>{m}") }), "stock"));
        dl.push_str(&row(&tt("mfg.sheet.origin"), &format!("{} ({})", sv(data, "origin"), sv(data, "offset")), "origin"));
        if jv::truthy(data.get("material")) {
            dl.push_str(&row(&tt("mfg.setup.material"), &sv(data, "material"), "material"));
        }
        if jv::truthy(data.get("machine")) {
            dl.push_str(&row(&tt("mfg.machine"), &sv(data, "machine"), "machine"));
        }
        dl.push_str(&row(
            &tt("mfg.control"),
            &format!("{} · {} {}", sv(data, "control"), e(&tt("mfg.setup.program")), sv(data, "program")),
            "control",
        ));
        dl.push_str("</dl>");
        out.push(dl);
        if i == 0 && !pictures.is_empty() {
            let figs: String = pictures
                .iter()
                .filter(|p| png_src(&p.src))
                .map(|p| format!("<figure><img alt=\"{c}\" src=\"{}\"><figcaption>{c}</figcaption></figure>", p.src, c = e(&p.caption)))
                .collect();
            out.push(format!("<div class=\"pics\">{figs}</div>"));
        }
        let pins = data.get("pins").filter(|v| jv::truthy(Some(v)));
        if let (true, Some(pins)) = (side == "b", pins) {
            let mut h = format!(
                "<h2>{}</h2><p data-s=\"pinsize\">{}</p><table data-s=\"pins\"><thead><tr><th>#</th><th>X ({lu})</th><th>Y ({lu})</th></tr></thead><tbody>",
                e(&tt("mfg.sheet.pins")),
                e(&t("mfg.sheet.pin_size", &[("d", F::S(ll(pins.get("d")))), ("depth", F::S(ll(pins.get("depth"))))])),
                lu = e(&lu)
            );
            for (k, p) in jv::arr(pins.get("at")).iter().enumerate() {
                let pa = jv::arr(Some(p));
                h.push_str(&format!(
                    "<tr><td>{}</td><td class=\"r\">{}</td><td class=\"r\">{}</td></tr>",
                    k + 1,
                    e(&len(pa.first())),
                    e(&len(pa.get(1)))
                ));
            }
            h.push_str("</tbody></table>");
            out.push(h);
        }
        let fixtures = jv::arr(data.get("fixtures"));
        if i == 0 && !fixtures.is_empty() {
            let mut h = format!(
                "<h2>{}</h2><table data-s=\"fixtures\"><thead><tr>{}{}{}{}</tr></thead><tbody>",
                e(&tt("mfg.fix.title")),
                th("mfg.fix.name", ""),
                th("mfg.sheet.kind", ""),
                th("mfg.sheet.fix_place", &lu),
                th("mfg.sheet.fix_sizes", &lu)
            );
            for x in fixtures {
                let place = xyz(&[nul(x.get("x")), nul(x.get("y")), nul(x.get("z"))]);
                let turn = if jv::truthy(x.get("turn")) {
                    e(&format!(" · {} {}°", tt("mfg.fix.turn"), js::num_str(js::fixed_num(jv::n(x, "turn"), 3))))
                } else {
                    String::new()
                };
                let sizes: Vec<String> = jv::arr(x.get("sizes"))
                    .iter()
                    .map(|kv| {
                        let kv = jv::arr(Some(kv));
                        e(&format!("{} {}", tt(&size_key(&js::str_of(kv.first()))), len(kv.get(1))))
                    })
                    .collect();
                h.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td data-s=\"place\">{}{}</td><td data-s=\"sizes\">{}</td></tr>",
                    sv(x, "name"),
                    e(&tt(&format!("mfg.fix.kind.{}", js::str_of(x.get("kind"))))),
                    e(&place),
                    turn,
                    sizes.join(", ")
                ));
            }
            h.push_str("</tbody></table>");
            out.push(h);
        }
        let tools = jv::arr(sd.get("tools"));
        let mut h = format!(
            "<h2>{}</h2><table data-s=\"tools\"><thead><tr>{}{}{}{}{}{}{}{}{}</tr></thead><tbody>",
            e(&tt("mfg.tab.tools")),
            th("mfg.sheet.tool_no", ""),
            th("mfg.sheet.tool_name", ""),
            th("mfg.sheet.kind", ""),
            th("mfg.sheet.diameter", &lu),
            th("mfg.sheet.corner", &lu),
            th("mfg.sheet.flutes", ""),
            th("mfg.sheet.stickout", &lu),
            th("mfg.sheet.holder", ""),
            th("mfg.sheet.used_by", "")
        );
        for x in tools {
            let holder = if x.get("holder").is_some_and(Value::is_null) {
                "–".to_string()
            } else if jv::truthy(x.get("holder")) {
                sv(x, "holder")
            } else {
                e(&tt("mfg.sheet.holder_unnamed"))
            };
            let used: Vec<String> = jv::arr(x.get("ops")).iter().map(|v| js::str_of(Some(v))).collect();
            h.push_str(&format!(
                "<tr data-tool=\"{n}\"><td>T{n}</td><td>{}</td><td>{}</td><td class=\"r\" data-s=\"d\">{}</td><td class=\"r\">{}</td><td class=\"r\">{}</td><td class=\"r\">{}</td><td>{}</td><td>{}</td></tr>",
                sv(x, "name"),
                sv(x, "kind"),
                e(&len(x.get("d"))),
                if jv::truthy(x.get("cornerR")) { e(&len(x.get("cornerR"))) } else { "–".to_string() },
                sv(x, "flutes"),
                if x.get("stickout").is_some_and(Value::is_null) { "–".to_string() } else { e(&len(x.get("stickout"))) },
                holder,
                e(&used.join(", ")),
                n = sv(x, "number")
            ));
        }
        h.push_str("</tbody></table>");
        out.push(h);
        let ops = jv::arr(sd.get("ops"));
        let mut h = format!(
            "<h2>{}</h2><table data-s=\"ops\"><thead><tr><th>#</th>{}{}{}{}{}{}{}{}{}{}</tr></thead><tbody>",
            e(&tt("mfg.tb.ops")),
            th("mfg.sheet.operation", ""),
            th("mfg.sheet.tool_no", ""),
            th("mfg.sheet.rpm", ""),
            th("mfg.feed", &format!("{fu}/min")),
            th("mfg.plunge", &format!("{fu}/min")),
            th("mfg.sheet.stepdown", &lu),
            th("mfg.sheet.stepover", &lu),
            th("mfg.sheet.deepest", &lu),
            th("mfg.setup.coolant", ""),
            th("mfg.op.time", "")
        );
        for o in ops {
            let mut head = format!(
                "<td>{}{}</td><td><span data-s=\"name\">{}</span><br><span class=\"sub\">{}</span>",
                sv(o, "n"),
                if jv::truthy(o.get("warn")) {
                    format!(" <strong data-s=\"warn\" title=\"{}\">⚠</strong>", e(&tt("mfg.sheet.warn")))
                } else {
                    String::new()
                },
                sv(o, "name"),
                sv(o, "kind")
            );
            if jv::truthy(o.get("order")) {
                head.push_str(&format!(
                    "<br><span class=\"sub\" data-s=\"order\">{}</span>",
                    e(&t("mfg.sheet.order", &[("order", F::S(tt(&format!("mfg.choice.order.{}", js::str_of(o.get("order"))))))]))
                ));
            }
            if jv::truthy(o.get("cycle")) {
                head.push_str(&format!(
                    "<br><span class=\"sub\" data-s=\"cycle\">{}{}</span>",
                    e(&tt(&format!("mfg.choice.cycle.{}", js::str_of(o.get("cycle"))))),
                    if jv::truthy(o.get("pitch")) {
                        format!(" · {}", e(&t("mfg.sheet.pitch", &[("pitch", F::S(ll(o.get("pitch"))))])))
                    } else {
                        String::new()
                    }
                ));
            }
            if jv::truthy(o.get("chamferDia")) {
                head.push_str(&format!(
                    "<br><span class=\"sub\" data-s=\"chamfer\">{}</span>",
                    e(&t("mfg.sheet.chamfer", &[("dia", F::S(ll(o.get("chamferDia"))))]))
                ));
            }
            head.push_str("</td>");
            let secs = jv::n(o, "seconds");
            if !o.get("manual").is_some_and(Value::is_null) {
                h.push_str(&format!(
                    "<tr data-op>{head}<td colspan=\"8\">{}</td><td class=\"r\" data-s=\"time\">{}</td></tr>",
                    e(&t("mfg.sheet.own_lines", &[("n", F::from(jv::n(o, "manual")))])),
                    e(&time_words(secs))
                ));
                continue;
            }
            let rpm = if !o.get("rpm").is_some_and(Value::is_null) {
                sv(o, "rpm")
            } else if !o.get("latheRpm").is_some_and(Value::is_null) {
                sv(o, "latheRpm")
            } else if !o.get("css").is_some_and(Value::is_null) {
                e(&pu::sentence(&format!("{} m/min", js::str_of(o.get("css"))), u))
            } else {
                "–".to_string()
            };
            let f = if jv::truthy(o.get("perRev")) {
                format!("{} {}/{}", e(&feed(o.get("feed"), 3)), e(fu), e(&tt("mfg.sheet.rev")))
            } else {
                e(&feed(o.get("feed"), 1))
            };
            let cool = match o.get("coolant") {
                Some(Value::Null) | None => "–".to_string(),
                Some(c) => e(&tt(match c.as_str() {
                    Some("off") => "mfg.setup.coolant_off",
                    Some("mist") => "mfg.setup.mist",
                    _ => "mfg.setup.flood",
                })),
            };
            h.push_str(&format!(
                "<tr data-op>{head}<td>{}</td><td class=\"r\" data-s=\"rpm\">{rpm}</td><td class=\"r\" data-s=\"feed\">{f}</td><td class=\"r\" data-s=\"plunge\">{}</td><td class=\"r\">{}</td><td class=\"r\">{}</td><td class=\"r\" data-s=\"deepest\">{}{}</td><td>{cool}</td><td class=\"r\" data-s=\"time\" data-seconds=\"{}\">{}</td></tr>",
                if o.get("tool").is_some_and(Value::is_null) { "–".to_string() } else { format!("T{}", sv(o, "tool")) },
                e(&feed(o.get("plunge"), 1)),
                e(&len(o.get("stepdown"))),
                e(&len(o.get("stepover"))),
                e(&len(o.get("deepest"))),
                if jv::truthy(o.get("tilted")) { " *" } else { "" },
                seq(secs),
                e(&time_words(secs))
            ));
        }
        h.push_str("</tbody></table>");
        out.push(h);
        if ops.iter().any(|o| jv::truthy(o.get("tilted"))) {
            out.push(format!("<p class=\"sub\">* {}</p>", e(&tt("mfg.sheet.tilted"))));
        }
        let warned: Vec<&Value> = ops.iter().filter(|o| !jv::arr(o.get("warnings")).is_empty()).collect();
        if !warned.is_empty() {
            let lines: Vec<String> = warned
                .iter()
                .take(6)
                .map(|o| {
                    let w: Vec<String> = jv::arr(o.get("warnings")).iter().take(2).map(|v| js::str_of(Some(v))).collect();
                    format!("⚠ {}: {}", sv(o, "n"), e(&w.join(" ")))
                })
                .collect();
            out.push(format!("<p class=\"sub\" data-s=\"warnings\">{}</p>", lines.join("<br>")));
        }
        let tot = sd.get("totals").unwrap_or(&Value::Null);
        let ext = tot.get("extents").filter(|v| jv::truthy(Some(v)));
        let tsec = jv::n(tot, "seconds");
        let time_txt = if jv::truthy(tot.get("plain")) {
            t("mfg.time.both", &[("time", F::S(time_words(tsec))), ("plain", F::S(time_words(jv::n(tot, "plain"))))])
        } else {
            time_words(tsec)
        };
        let mut dl = String::from("<dl>");
        dl.push_str(&row(
            &tt(if two { if side == "b" { "mfg.sides.time_b" } else { "mfg.sides.time_a" } } else { "mfg.sim.cycle" }),
            &format!("<strong>{}</strong> <span class=\"sub\">{}</span>", e(&time_txt), e(&tt("mfg.sheet.time_note"))),
            "total",
        ));
        dl.push_str(&row(&tt("mfg.sim.tool_changes"), &ev(tot.get("toolChanges")), "changes"));
        if let Some(x) = ext {
            let mn = jv::arr(x.get("min"));
            let mx = jv::arr(x.get("max"));
            dl.push_str(&row(&tt("mfg.sheet.deepest"), &e(&ll(mn.get(2))), "totaldeep"));
            dl.push_str(&row(&tt("mfg.sheet.lowest"), &e(&format!("{} {}", xyz(mn), lu)), "lowest"));
            dl.push_str(&row(&tt("mfg.sheet.highest"), &e(&format!("{} {}", xyz(mx), lu)), "highest"));
        }
        dl.push_str("</dl>");
        out.push(dl);
        out.push("</section>".to_string());
        out.concat()
    };

    let lang = crate::i18n::locale();
    let body: String = jv::arr(data.get("sides")).iter().enumerate().map(|(i, sd)| page(sd, i)).collect();
    format!(
        "<!doctype html>\n<html lang=\"{}\" dir=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{}</style></head><body>{}</body></html>\n",
        e(&lang),
        if crate::i18n::is_rtl(&lang) { "rtl" } else { "ltr" },
        e(&format!("{} {}", js::str_of(data.get("part")), tt("mfg.sheet.title"))),
        CSS,
        body
    )
}
