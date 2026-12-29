//! roadstd/roadstd.js (FX.367): check an alignment against a national road standard held as cited data. The data
//! (`roadstd/data-fr.js`: ICTAAL 2015, ICTAVRU 2009, ARP 1994 not entered) is `data/roadstd_standards.json`, the JavaScript's own
//! `STANDARDS` written out; the functions read it as JSON, as the JavaScript reads its objects.
//!
//! Nothing here is a compliance statement: the registered professional decides.

use crate::js::{arr, number, string_of, to_fixed};
use serde_json::{Map, Value, json};
use std::sync::OnceLock;

static STANDARDS: OnceLock<Vec<Value>> = OnceLock::new();

/// `STANDARDS`.
pub fn standards() -> &'static [Value] {
    STANDARDS.get_or_init(|| serde_json::from_str(include_str!("data/roadstd_standards.json")).unwrap_or_default())
}
/// `standardById(id)`.
pub fn standard_by_id(id: &str) -> Option<&'static Value> {
    standards().iter().find(|s| s.get("id").and_then(Value::as_str) == Some(id))
}
/// `categoryOf(std, id)`.
pub fn category_of<'a>(std: &'a Value, id: &str) -> Option<&'a Value> {
    arr(std.get("categories")).iter().find(|c| c.get("id").and_then(Value::as_str) == Some(id))
}
/// `countries()`: each country once, in order.
pub fn countries() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in standards() {
        let c = string_of(s.get("country"));
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// `valueCitation(std, val)`: where a number comes from `{ doc, edition, page, pdf, table?, section }`, or `None`.
pub fn value_citation(std: &Value, val: &Value) -> Option<Value> {
    let key = match val.get("ref") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => crate::js::num_to_string(n.as_f64().unwrap_or(f64::NAN)),
        _ => return None,
    };
    let r = std.get("refs")?.get(&key)?;
    let mut o = Map::new();
    for (to, from) in [("doc", std.get("code")), ("edition", std.get("edition"))] {
        if let Some(v) = from {
            o.insert(to.into(), v.clone());
        }
    }
    for k in ["page", "pdf"] {
        if let Some(v) = r.get(k) {
            o.insert(k.into(), v.clone());
        }
    }
    if let Some(t) = r.get("table").filter(|t| crate::js::truthy(Some(*t))) {
        o.insert("table".into(), t.clone());
    }
    o.insert("section".into(), r.get("section").filter(|s| crate::js::truthy(Some(*s))).cloned().unwrap_or(Value::Null));
    Some(Value::Object(o))
}
/// `statusOf(std)`: `{ key: 'entered' | 'not-entered', date }`.
pub fn status_of(std: &Value) -> Value {
    let entered = std.get("status").and_then(Value::as_str) == Some("entered");
    json!({ "key": if entered { "entered" } else { "not-entered" }, "date": std.get("entered").cloned().unwrap_or(Value::Null) })
}
/// `citeText(c)`.
pub fn cite_text(c: Option<&Value>) -> String {
    let Some(c) = c.filter(|c| crate::js::truthy(Some(*c))) else { return String::new() };
    let mut s = format!("{} {}, p. {}", string_of(c.get("doc")), string_of(c.get("edition")), string_of(c.get("page")));
    if let Some(t) = c.get("table").filter(|t| crate::js::truthy(Some(*t))) {
        s += &format!(", {}", string_of(Some(t)));
    }
    if let Some(t) = c.get("section").filter(|t| crate::js::truthy(Some(*t))) {
        s += &format!(", section {}", string_of(Some(t)));
    }
    s
}

/// `m(val)`: `val.v` when it is a finite number.
fn m(val: Option<&Value>) -> Option<f64> {
    val.and_then(|v| v.get("v")).and_then(Value::as_f64).filter(|x| x.is_finite())
}
/// A `null` read in arithmetic or a comparison.
fn n0(x: Option<f64>) -> f64 {
    x.unwrap_or(0.0)
}

/// `crossfall(std, cat, R)`: the cross-fall at radius R (metres) by the standard's own law: percent, inward positive.
pub fn crossfall(_std: &Value, cat: &Value, r: f64) -> Option<f64> {
    let s = cat.get("superelev").filter(|s| crate::js::truthy(Some(*s)))?;
    if !(r > 0.0) {
        return None;
    }
    let rn = m(cat.get("rn"));
    let rm = if s.get("rmEffective").is_some_and(|v| crate::js::truthy(Some(v))) { m(s.get("rmEffective")) } else { m(cat.get("rm")) };
    let d0 = m(s.get("normal"));
    let (rn, rm, d0) = (rn?, rm?, d0?);
    match s.get("kind").and_then(Value::as_str) {
        Some("inv-r") => {
            if r >= rn {
                return Some(d0);
            }
            let (a, b) = (m(s.get("atRn")), m(s.get("atRm")));
            if r <= rm {
                return b;
            }
            Some(n0(a) + (n0(b) - n0(a)) * (1.0 / r - 1.0 / rn) / (1.0 / rm - 1.0 / rn))
        }
        Some("lin-r") => {
            let rdm = m(cat.get("rdm"));
            let (a, b) = (m(s.get("atRdm")), m(s.get("atRm")));
            if r >= rn {
                return Some(d0);
            }
            if r >= n0(rdm) {
                return a;
            }
            if r <= rm {
                return b;
            }
            Some(n0(a) + (n0(b) - n0(a)) * (n0(rdm) - r) / (n0(rdm) - rm))
        }
        _ => None,
    }
}

/// `minTransitionLength(std, cat, R)`: the shortest transition in metres for an arc of radius R (metres), from the straight at normal
/// cross-fall to the curve.
pub fn min_transition_length(std: &Value, cat: &Value, r: f64) -> Option<f64> {
    let c = cat.get("clothoid").filter(|c| crate::js::truthy(Some(*c)))?;
    if !(r > 0.0) {
        return None;
    }
    let d0 = m(cat.get("superelev").and_then(|s| s.get("normal")))?;
    let d1 = crossfall(std, cat, r)?;
    let dd = (d1 - d0).abs();
    let mut best = f64::NEG_INFINITY;
    for t in arr(c.get("terms")) {
        let k = crate::js::numf(t.get("k"));
        let v = match t.get("form").and_then(Value::as_str) {
            Some("dd") => k * dd,
            Some("r_over") => r / k,
            Some("r_pow") => k * crate::js::pow(r, crate::js::numf(t.get("e"))),
            _ => 0.0,
        };
        best = if best.is_nan() || v.is_nan() {
            f64::NAN
        } else if v > best {
            v
        } else {
            best
        };
    }
    Some(best)
}

#[allow(clippy::too_many_arguments)]
fn find(rule: &str, severity: &str, key: &str, vars: Value, req: Value, found: Value, cite: Option<Value>, extra: Value) -> Value {
    let mut o = Map::new();
    o.insert("rule".into(), json!(rule));
    o.insert("severity".into(), json!(severity));
    o.insert("msg".into(), json!({ "key": key, "vars": vars }));
    o.insert("req".into(), req);
    o.insert("found".into(), found);
    o.insert("cite".into(), json!(cite_text(cite.as_ref())));
    o.insert("citeRef".into(), cite.unwrap_or(Value::Null));
    if let Value::Object(x) = extra {
        for (k, v) in x {
            o.insert(k, v);
        }
    }
    Value::Object(o)
}
fn at_sta(sta: Option<&Value>) -> Value {
    let mut o = Map::new();
    if let Some(s) = sta.filter(|s| !s.is_null()) {
        o.insert("sta".into(), s.clone());
    }
    Value::Object(o)
}
fn unit_val(v: f64, unit: &str) -> Value {
    json!({ "value": crate::js::jnum(v), "unit": unit })
}

struct ArcEl<'a> {
    i: usize,
    r: f64,
    ccw: Option<&'a Value>,
    before: Option<&'a Value>,
    after: Option<&'a Value>,
    sta: Option<&'a Value>,
}

/// `checkAlignment({ std, cat, elements, curves, grades, toM })`: the findings. `cat` is a category id or the category itself;
/// `elements` are alignment.js elements (type line | arc | spiral, with r, len, io, tr, ccw, sta), `curves` profile.js curves
/// (kind, L, R, g1, g2, pvi, i, circ), `grades` profile.js grades (from, to, g). Lengths in the project unit, `to_m` = metres per unit.
pub fn check_alignment(std: &Value, cat: &Value, elements: &[Value], curves: &[Value], grades: &[Value], to_m: f64) -> Vec<Value> {
    let cat_owned;
    let cat = if let Some(id) = cat.as_str() {
        match category_of(std, id) {
            Some(c) => c,
            None => return Vec::new(),
        }
    } else {
        cat_owned = cat.clone();
        &cat_owned
    };
    let mut out: Vec<Value> = Vec::new();
    if !crate::js::truthy(Some(std)) || std.get("status").and_then(Value::as_str) != Some("entered") || !crate::js::truthy(Some(cat)) {
        return out;
    }
    let cit = |val: Option<&Value>| val.and_then(|v| value_citation(std, v));
    let (rm, rn) = (m(cat.get("rm")), m(cat.get("rn")));
    let typ = |e: &Value| e.get("type").and_then(Value::as_str).map(str::to_string);
    let mut arcs: Vec<ArcEl<'_>> = Vec::new();
    for (i, e) in elements.iter().enumerate() {
        if typ(e).as_deref() != Some("arc") {
            continue;
        }
        let pv = if i > 0 { elements.get(i - 1) } else { None };
        let nx = elements.get(i + 1);
        arcs.push(ArcEl {
            i,
            r: crate::js::numf(e.get("r")) * to_m,
            ccw: e.get("ccw"),
            before: pv.filter(|p| typ(p).as_deref() == Some("spiral")),
            after: nx.filter(|p| typ(p).as_deref() == Some("spiral")),
            sta: e.get("sta"),
        });
    }
    let lim = |k: &Value| {
        let base = if k.get("of").and_then(Value::as_str) == Some("rn") { rn } else { rm };
        n0(base) * crate::js::numf(k.get("k"))
    };
    let part_el = |i: usize| json!(format!("el{}", i + 1));
    // 1 minimum radius
    if let Some(rm) = rm {
        for a in &arcs {
            if a.r < rm - 1e-9 {
                out.push(find(
                    "rmin",
                    "warning",
                    "rdstd.rmin",
                    json!({ "r": to_fixed(a.r, 1), "min": rm, "cat": cat.get("id").cloned().unwrap_or(Value::Null) }),
                    json!({ "op": ">=", "value": rm, "unit": "m" }),
                    unit_val(a.r, "m"),
                    cit(cat.get("rm")),
                    json!({ "part": part_el(a.i), "at": at_sta(a.sta) }),
                ));
            }
        }
    }
    // 2 transitions
    if let (Some(c), Some(rn)) = (cat.get("clothoid").filter(|c| crate::js::truthy(Some(*c))), rn) {
        let _ = rn;
        let below = lim(c.get("frame").unwrap_or(&Value::Null));
        for a in &arcs {
            if !(a.r < below - 1e-9) {
                continue;
            }
            let cite = value_citation(std, &json!({ "ref": c.get("ref").cloned().unwrap_or(Value::Null) }));
            let sp = [a.before, a.after];
            if sp[0].is_none() || sp[1].is_none() {
                out.push(find(
                    "nospiral",
                    "warning",
                    "rdstd.nospiral",
                    json!({ "r": to_fixed(a.r, 1), "below": to_fixed(below, 0), "n": if sp[0].is_some() || sp[1].is_some() { 1 } else { 2 } }),
                    json!({ "op": "has", "value": 2, "unit": "transitions" }),
                    json!({ "value": usize::from(sp[0].is_some()) + usize::from(sp[1].is_some()), "unit": "transitions" }),
                    cite.clone(),
                    json!({ "part": part_el(a.i), "at": at_sta(a.sta) }),
                ));
            }
            let need = min_transition_length(std, cat, a.r);
            for s in sp.into_iter().flatten() {
                if s.get("io").and_then(Value::as_str) == Some("cs") {
                    continue;
                }
                let len = crate::js::numf(s.get("len")) * to_m;
                if let Some(need) = need
                    && len < need - 1e-9
                {
                    out.push(find(
                        "spirallen",
                        "warning",
                        "rdstd.spirallen",
                        json!({ "r": to_fixed(a.r, 1), "len": to_fixed(len, 1), "need": to_fixed(need, 1) }),
                        json!({ "op": ">=", "value": need, "unit": "m" }),
                        unit_val(len, "m"),
                        cite.clone(),
                        json!({ "part": part_el(a.i), "at": at_sta(s.get("sta")) }),
                    ));
                }
                if let Some(tr) = s.get("tr").filter(|t| crate::js::truthy(Some(*t)))
                    && tr.as_str() != Some("clothoid")
                {
                    out.push(find(
                        "spiralshape",
                        "note",
                        "rdstd.spiralshape",
                        json!({ "tr": tr }),
                        Value::Null,
                        Value::Null,
                        cite.clone(),
                        json!({ "part": part_el(a.i), "at": at_sta(s.get("sta")) }),
                    ));
                }
            }
        }
    }
    // 3 chaining: successive arcs
    if let (Some(ch), Some(rn)) = (cat.get("chain").filter(|c| crate::js::truthy(Some(*c))), rn) {
        let ratio = ch.get("ratio").unwrap_or(&Value::Null);
        let moderate = crate::js::numf(ratio.get("whenR2Below")) * rn;
        let s_cfg = ch.get("straight").unwrap_or(&Value::Null);
        let flag = |v: &Value, k: &str| crate::js::truthy(v.get(k));
        for k in 0..arcs.len().saturating_sub(1) {
            let (a, b) = (&arcs[k], &arcs[k + 1]);
            if b.r < moderate - 1e-9 {
                let (lhs, rhs) = (a.r, crate::js::numf(ratio.get("k")) * b.r);
                let bad = if ratio.get("op").and_then(Value::as_str) == Some("<=") { lhs > rhs + 1e-9 } else { lhs >= rhs - 1e-9 };
                if bad {
                    out.push(find(
                        "ratio",
                        "warning",
                        "rdstd.ratio",
                        json!({ "r1": to_fixed(a.r, 0), "r2": to_fixed(b.r, 0), "k": ratio.get("k").cloned().unwrap_or(Value::Null), "op": ratio.get("op").cloned().unwrap_or(Value::Null) }),
                        json!({ "op": ratio.get("op").cloned().unwrap_or(Value::Null), "value": rhs, "unit": "m" }),
                        unit_val(lhs, "m"),
                        value_citation(std, &json!({ "ref": ratio.get("ref").cloned().unwrap_or(Value::Null) })),
                        json!({ "part": part_el(b.i), "at": at_sta(b.sta) }),
                    ));
                }
            }
            let both_below = crate::js::numf(s_cfg.get("bothBelow")) * rn;
            let both = a.r < both_below && b.r < both_below;
            if !both {
                continue;
            }
            let mut straight = 0.0;
            let mut between = true;
            for e in elements.iter().take(b.i).skip(a.i + 1) {
                match typ(e).as_deref() {
                    Some("line") => straight += crate::js::numf(e.get("len")) * to_m,
                    Some("spiral") => {}
                    _ => between = false,
                }
            }
            if !between {
                continue;
            }
            let opposite = a.ccw != b.ccw;
            if flag(s_cfg, "sameDirectionOnly") && opposite {
                continue;
            }
            if flag(s_cfg, "exceptOppositeWithClothoids") && opposite && a.after.is_some() && b.before.is_some() {
                continue;
            }
            if flag(s_cfg, "exceptWhenR1LessR2") && a.r < b.r {
                continue;
            }
            let min = crate::js::numf(s_cfg.get("m"));
            if straight < min - 1e-9 {
                out.push(find(
                    "straight",
                    "warning",
                    "rdstd.straight",
                    json!({ "len": to_fixed(straight, 1), "min": s_cfg.get("m").cloned().unwrap_or(Value::Null), "a": a.i + 1, "b": b.i + 1 }),
                    json!({ "op": ">=", "value": s_cfg.get("m").cloned().unwrap_or(Value::Null), "unit": "m" }),
                    unit_val(straight, "m"),
                    value_citation(std, &json!({ "ref": s_cfg.get("ref").cloned().unwrap_or(Value::Null) })),
                    json!({ "part": json!(format!("el{}-{}", a.i + 1, b.i + 1)), "at": at_sta(a.sta) }),
                ));
            }
        }
    }
    // 4 profile
    if let Some(gmax) = m(cat.get("grade")) {
        for g in grades {
            let p = crate::js::numf(g.get("g")).abs() * 100.0;
            if p > gmax + 1e-9 {
                out.push(find(
                    "grade",
                    "warning",
                    "rdstd.grade",
                    json!({ "g": to_fixed(p, 2), "max": gmax }),
                    json!({ "op": "<=", "value": gmax, "unit": "%" }),
                    unit_val(p, "%"),
                    cit(cat.get("grade")),
                    json!({ "part": format!("g{}", to_fixed(crate::js::numf(g.get("from")), 0)), "at": at_sta(g.get("from")) }),
                ));
            }
        }
    }
    for c in curves {
        let nullish = |k: &str| match c.get(k) {
            None | Some(Value::Null) => 0.0,
            v => number(v),
        };
        let (g1, g2) = (nullish("g1"), nullish("g2"));
        let dg = (g2 - g1).abs();
        let big_r = c.get("R");
        let r = if crate::js::truthy(c.get("circ")) || crate::js::truthy(big_r) {
            Some(number(big_r))
        } else if dg > 1e-12 {
            Some(crate::js::numf(c.get("L")) / dg)
        } else {
            None
        };
        let Some(r) = r else { continue };
        let rm_ = r * to_m;
        let kind = c.get("kind").and_then(Value::as_str).unwrap_or("");
        let set = if kind == "crest" { cat.get("crest") } else { cat.get("sag") };
        let Some(set) = set.filter(|s| crate::js::truthy(Some(*s))) else { continue };
        let mn = m(set.get("min"));
        let nm = if set.get("normal").is_some_and(|v| crate::js::truthy(Some(v))) { m(set.get("normal")) } else { None };
        let pvi = crate::js::numf(c.get("i")) + 1.0;
        let part = format!("pvi{}", crate::js::num_to_string(pvi));
        if let Some(mn) = mn.filter(|mn| rm_ < mn - 1e-9) {
            out.push(find(
                kind,
                "warning",
                &format!("rdstd.{kind}"),
                json!({ "r": to_fixed(rm_, 0), "min": mn, "pvi": crate::js::jnum(pvi) }),
                json!({ "op": ">=", "value": mn, "unit": "m" }),
                unit_val(rm_, "m"),
                cit(set.get("min")),
                json!({ "part": part, "at": at_sta(c.get("pvi")) }),
            ));
        } else if let Some(nm) = nm.filter(|nm| rm_ < nm - 1e-9) {
            out.push(find(
                &format!("{kind}n"),
                "note",
                &format!("rdstd.{kind}n"),
                json!({ "r": to_fixed(rm_, 0), "norm": nm, "pvi": crate::js::jnum(pvi) }),
                json!({ "op": ">=", "value": nm, "unit": "m" }),
                unit_val(rm_, "m"),
                cit(set.get("normal")),
                json!({ "part": part, "at": at_sta(c.get("pvi")) }),
            ));
        }
    }
    out
}

/// `listValues(std)`: every entered value of a standard with its citation, flat.
pub fn list_values(std: &Value) -> Vec<Value> {
    let mut rows: Vec<Value> = Vec::new();
    let opt = |o: &mut Map<String, Value>, k: &str, v: Option<&Value>| {
        if let Some(v) = v {
            o.insert(k.into(), v.clone());
        }
    };
    let row = |cat: &Value, name: &str, v: Option<&Value>, unit: Option<Value>, cite: Option<Value>| {
        let mut o = Map::new();
        opt(&mut o, "std", std.get("id"));
        opt(&mut o, "cat", cat.get("id"));
        o.insert("name".into(), json!(name));
        opt(&mut o, "v", v);
        if let Some(u) = unit {
            o.insert("unit".into(), u);
        }
        o.insert("cite".into(), cite.unwrap_or(Value::Null));
        Value::Object(o)
    };
    for c in arr(std.get("categories")) {
        let mut add = |rows: &mut Vec<Value>, name: &str, val: Option<&Value>| {
            if let Some(val) = val.filter(|v| crate::js::truthy(v.get("ref"))) {
                rows.push(row(c, name, val.get("v"), val.get("unit").cloned(), value_citation(std, val)));
            }
        };
        add(&mut rows, "rm", c.get("rm"));
        add(&mut rows, "rdm", c.get("rdm"));
        add(&mut rows, "rn", c.get("rn"));
        if let Some(s) = c.get("superelev").filter(|s| crate::js::truthy(Some(*s))) {
            add(&mut rows, "crossfall.normal", s.get("normal"));
            add(&mut rows, "crossfall.atRn", s.get("atRn"));
            add(&mut rows, "crossfall.atRdm", s.get("atRdm"));
            add(&mut rows, "crossfall.atRm", s.get("atRm"));
            add(&mut rows, "rmEffective", s.get("rmEffective"));
        }
        if let Some(cl) = c.get("clothoid").filter(|s| crate::js::truthy(Some(*s))) {
            let cite = value_citation(std, &json!({ "ref": cl.get("ref").cloned().unwrap_or(Value::Null) }));
            for t in arr(cl.get("terms")) {
                let form = string_of(t.get("form"));
                let unit = if form == "r_pow" { format!("k (exponent {})", string_of(t.get("e"))) } else { "k".to_string() };
                rows.push(row(c, &format!("clothoid.{form}"), t.get("k"), Some(json!(unit)), cite.clone()));
            }
            let fr = cl.get("frame").unwrap_or(&Value::Null);
            rows.push(row(
                c,
                "clothoid.frameBelow",
                fr.get("k"),
                Some(json!(format!("x {}", string_of(fr.get("of"))))),
                value_citation(std, &json!({ "ref": fr.get("ref").cloned().unwrap_or(Value::Null) })),
            ));
        }
        if let Some(ch) = c.get("chain").filter(|s| crate::js::truthy(Some(*s))) {
            let (ra, st) = (ch.get("ratio").unwrap_or(&Value::Null), ch.get("straight").unwrap_or(&Value::Null));
            rows.push(row(
                c,
                "chain.ratio",
                ra.get("k"),
                ra.get("op").cloned(),
                value_citation(std, &json!({ "ref": ra.get("ref").cloned().unwrap_or(Value::Null) })),
            ));
            rows.push(row(
                c,
                "chain.straight",
                st.get("m"),
                Some(json!("m")),
                value_citation(std, &json!({ "ref": st.get("ref").cloned().unwrap_or(Value::Null) })),
            ));
        }
        add(&mut rows, "crest.min", c.get("crest").and_then(|x| x.get("min")));
        add(&mut rows, "crest.normal", c.get("crest").and_then(|x| x.get("normal")));
        add(&mut rows, "sag.min", c.get("sag").and_then(|x| x.get("min")));
        add(&mut rows, "sag.normal", c.get("sag").and_then(|x| x.get("normal")));
        add(&mut rows, "grade", c.get("grade"));
    }
    rows
}
