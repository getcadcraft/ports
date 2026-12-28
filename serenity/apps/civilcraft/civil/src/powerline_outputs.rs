//! powerline/outputs.js (0.17.0): what a power-line study hands on: stringing tables, the support table, material
//! quantities (CSV, the workbook's sheet, TakeoffCraft's quantities file) and the line as GIS features. Everything comes
//! out in the project's units: lengths and heights in m or ft, forces in daN (metres project) or lbf. `analysis` is
//! checks.js `analyzeLine`'s result (a JSON value); `lib` maps a library key to its item.
//!
//! Not ported: `quantitiesXlsx` writes the workbook with `tables/xlsx.js`'s zip writer, which cc-civil does not have;
//! [`quantities_xlsx_sheets`] gives the sheet it hands to that writer. `quantities` takes the underground quantities
//! from [`crate::powerline_underground::trench_quantities`] (the JS lets a test replace that function).

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::i18n::{self, F};
use crate::js::{self, fin, hypot, number, truthy};
use crate::powerline_sag::{force_unit, round, to_force, unit_m};
use crate::powerline_underground as ug;

/// `JUMPER_PCT`: 2 % on top of the catenary lengths for jumpers, dead-end loops and sag-in waste.
pub const JUMPER_PCT: f64 = 2.0;
const CY_M3: f64 = 0.764_554_857_984;
const KIND_ORDER: [&str; 10] =
    ["conductor", "support", "equipment", "cable", "trench", "duct", "excavation", "bedding", "backfill", "joint"];

fn t0(k: &str) -> String {
    i18n::t0(k)
}
fn tn(k: &str, v: &[(&str, F)]) -> String {
    i18n::t(k, v)
}
/// `r(v, d)`: the number rounded to `d` decimals as text, '' when it is not a finite number.
fn r(v: Option<f64>, d: i32) -> String {
    match v {
        Some(x) if x.is_finite() => js::num_to_string(round(x, d)),
        _ => String::new(),
    }
}
fn r2(v: Option<f64>) -> String {
    r(v, 2)
}
fn ff(v: Option<&Value>) -> Option<f64> {
    fin(v)
}
/// `nm(line, i)`: the support's name, else its number.
fn nm(line: Option<&Value>, i: usize) -> String {
    let n = js::arr(line.and_then(|l| l.get("supports"))).get(i).and_then(|s| s.get("name"));
    if truthy(n) { js::string_or_empty(n) } else { (i + 1).to_string() }
}
fn get_item<'a>(lib: &'a HashMap<String, Value>, k: Option<&Value>) -> Option<&'a Value> {
    let k = k.filter(|x| truthy(Some(x)))?;
    lib.get(&js::to_js_string(k))
}
fn some<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
    match a {
        None | Some(Value::Null) => b,
        x => x,
    }
}
fn nullish(v: Option<&Value>) -> Value {
    match v {
        None => Value::Null,
        Some(x) => x.clone(),
    }
}

/// `cell(v)`: one CSV cell (a formula-looking text is quoted with an apostrophe; commas, quotes and breaks wrapped).
pub fn cell(s: &str) -> String {
    let formula = js::js_regex(r"^[=+\-@\t\r]", false);
    let plain = js::js_regex(r"^-?\d+([.,]\d+)?([eE][+-]?\d+)?$", false);
    let mut s = s.to_string();
    if js::test(formula.as_ref(), &s) && !js::test(plain.as_ref(), &s) {
        s = format!("'{s}");
    }
    if s.chars().any(|c| matches!(c, '"' | ',' | '\r' | '\n')) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}
/// `toCsv(rows)`.
pub fn to_csv(rows: &[Vec<String>]) -> String {
    rows.iter().map(|row| row.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n") + "\r\n"
}

/// `catOf(a, spanIndex, caseId)`: the span's catenary in a case (section solved), or None.
pub fn cat_of<'a>(a: Option<&'a Value>, span_index: Option<usize>, case_id: Option<&str>) -> Option<&'a Value> {
    let a = a?;
    let sp = js::arr(a.get("spans")).get(span_index?)?;
    let sec = js::numf(sp.get("section"));
    let s = if sec >= 0.0 { js::arr(a.get("sections")).get(sec as usize)? } else { return None };
    let solve = s.get("solve").filter(|v| v.get("ok") == Some(&Value::Bool(true)))?;
    let k = js::arr(s.get("spans")).iter().position(|x| x.get("i").and_then(Value::as_f64) == span_index.map(|i| i as f64))?;
    let cid = match case_id {
        Some(c) => c.to_string(),
        None => js::string_of(solve.get("ref").and_then(|r| r.get("caseId"))),
    };
    solve.get("cases")?.get(&cid)?.get("spans").and_then(|x| x.as_array()).and_then(|x| x.get(k))
}

fn lu(units: &str) -> &'static str {
    if units == "m" { "m" } else { "ft" }
}

// ----------------------------------------------------------------------------------------------- stringing

/// `stringingRows(analysis, { units })`: one row per section x temperature of the rule set's range.
pub fn stringing_rows(analysis: &Value, units: &str) -> Vec<Value> {
    let um = unit_m(units);
    let mut out = Vec::new();
    for (si, s) in js::arr(analysis.get("sections")).iter().enumerate() {
        for row in js::arr(s.get("stringing")) {
            let spans: Vec<Value> = js::arr(row.get("spans"))
                .iter()
                .enumerate()
                .map(|(k, sp)| {
                    let idx = js::arr(s.get("spans")).get(k).and_then(|x| x.get("i")).cloned().unwrap_or_else(|| js::jnum(k as f64).clone());
                    crate::jo! { "span" => idx, "L" => js::numf(sp.get("L")) / um, "sag" => js::numf(sp.get("sag")) / um, "length" => js::numf(sp.get("length")) / um }
                })
                .collect();
            out.push(crate::jo! {
                "section" => si + 1, "from" => nullish(s.get("from")), "to" => nullish(s.get("to")), "Lr" => ff(s.get("Lr")).map(|l| l / um),
                "temp" => nullish(row.get("temp")), "H" => to_force(js::numf(row.get("H")), units), "Tmax" => to_force(js::numf(row.get("Tmax")), units), "spans" => Value::Array(spans),
            });
        }
    }
    out
}

fn num_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::to_js_string(x),
    }
}

/// `stringingCsv(analysis, line, { units })`: a block per section (title and ruling span, span names, lengths, then
/// temperature, horizontal tension and each span's sag); a blank line between blocks.
pub fn stringing_csv(analysis: &Value, line: Option<&Value>, units: &str) -> String {
    let (lu, fu) = (lu(units), force_unit(units));
    let rows = stringing_rows(analysis, units);
    let mut out: Vec<Vec<String>> = Vec::new();
    for (si, s) in js::arr(analysis.get("sections")).iter().enumerate() {
        let mine: Vec<&Value> = rows.iter().filter(|x| x.get("section").and_then(Value::as_f64) == Some((si + 1) as f64)).collect();
        if mine.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(vec![]);
        }
        let spans = js::arr(mine[0].get("spans"));
        let (from, to) = (s.get("from").and_then(Value::as_f64), s.get("to").and_then(Value::as_f64));
        let nmv = |i: Option<f64>| match i {
            Some(i) if i >= 0.0 => nm(line, i as usize),
            _ => nm(line, usize::MAX),
        };
        out.push(vec![
            tn("pl.out.str.section", &[("n", F::N((si + 1) as f64)), ("from", F::S(nmv(from))), ("to", F::S(nmv(to)))]),
            tn("pl.out.str.ruling", &[("unit", F::S(lu.into()))]),
            r2(ff(mine[0].get("Lr"))),
        ]);
        let span_i = |sp: &Value| sp.get("span").and_then(Value::as_f64).unwrap_or(f64::NAN);
        let mut names = vec![t0("pl.out.str.span"), String::new()];
        names.extend(spans.iter().map(|sp| format!("{} – {}", nmv(Some(span_i(sp))), nmv(Some(span_i(sp) + 1.0)))));
        out.push(names);
        let mut lens = vec![tn("pl.out.str.length", &[("unit", F::S(lu.into()))]), String::new()];
        lens.extend(spans.iter().map(|sp| r2(ff(sp.get("L")))));
        out.push(lens);
        let mut head = vec![t0("pl.out.str.temp"), tn("pl.out.str.h", &[("unit", F::S(fu.into()))])];
        head.extend(spans.iter().map(|_| tn("pl.out.str.sag", &[("unit", F::S(lu.into()))])));
        out.push(head);
        for x in mine {
            let mut row = vec![num_text(x.get("temp")), r(ff(x.get("H")), 1)];
            row.extend(js::arr(x.get("spans")).iter().map(|sp| r2(ff(sp.get("sag")))));
            out.push(row);
        }
    }
    to_csv(&out)
}

// ------------------------------------------------------------------------------------------------ supports

/// `supportRows(analysis, line, lib, { units, cases })`: one row per support.
pub fn support_rows(
    analysis: &Value,
    line: Option<&Value>,
    lib: &HashMap<String, Value>,
    units: &str,
    cases: Option<&Value>,
) -> Vec<Value> {
    let um = unit_m(units);
    let case_name = |id: Option<&Value>| -> String {
        match id {
            None | Some(Value::Null) => String::new(),
            Some(i) => {
                let found = js::arr(cases).iter().find(|c| c.get("id") == Some(i)).and_then(|c| c.get("name"));
                if truthy(found) { js::string_or_empty(found) } else { js::to_js_string(i) }
            }
        }
    };
    let empty = Value::Object(Map::new());
    js::arr(analysis.get("supports"))
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let p = js::arr(line.and_then(|l| l.get("supports"))).get(i).filter(|x| truthy(Some(x))).unwrap_or(&empty);
            let it = get_item(lib, s.get("item"));
            let sug = get_item(lib, s.get("suggest"));
            let ground = nullish(s.get("groundZ"));
            let attach = nullish(s.get("attachZ"));
            let foundation = s.get("foundation").filter(|f| truthy(Some(f)));
            let item_name = match it.and_then(|x| x.get("name")) {
                Some(n) if !n.is_null() => js::string_or_empty(Some(n)),
                _ => if truthy(p.get("support")) { js::string_or_empty(p.get("support")) } else { String::new() },
            };
            crate::jo! {
                "i" => i, "id" => nullish(s.get("id")), "name" => nm(line, i), "role" => nullish(s.get("role")), "item" => item_name, "itemKey" => nullish(s.get("item")),
                "ground" => ground, "attach" => attach,
                "attachH" => match (ff(s.get("attachZ")), ff(s.get("groundZ"))) { (Some(a), Some(g)) => Some(a - g), _ => None },
                "angle" => (match some(analysis.get("angles").and_then(|a| a.get(i)), None) { Some(v) => v.clone(), None => js::jnum(0.0) }),
                "load" => to_force(if truthy(s.get("worstFeq")) { number(s.get("worstFeq")) } else { 0.0 }, units),
                "loadCase" => nullish(s.get("worstCase")), "loadCaseName" => case_name(s.get("worstCase")),
                "nominal" => ff(it.and_then(|x| x.get("nominal_N"))).map(|n| to_force(n, units)), "ok" => nullish(s.get("sizeOk")),
                "suggest" => (match sug.and_then(|x| x.get("name")) { Some(n) if !n.is_null() => js::string_or_empty(Some(n)), _ => String::new() }), "suggestKey" => nullish(s.get("suggest")),
                "fdDepth" => foundation.map(|f| js::numf(f.get("depth_m")) / um), "fdDia" => foundation.map(|f| js::numf(f.get("dia_m")) / um),
                "swing" => nullish(s.get("swing_deg")), "uplift" => truthy(s.get("uplift")), "existing" => truthy(p.get("existing")),
            }
        })
        .collect()
}

/// `supportTableCsv(analysis, line, lib, { units, cases })`.
pub fn support_table_csv(
    analysis: &Value,
    line: Option<&Value>,
    lib: &HashMap<String, Value>,
    units: &str,
    cases: Option<&Value>,
) -> String {
    let (lu, fu) = (lu(units), force_unit(units));
    let u = |k: &str, x: &str| tn(k, &[("unit", F::S(x.into()))]);
    let head = vec![
        t0("pl.out.sup.name"),
        t0("pl.out.sup.role"),
        t0("pl.out.sup.item"),
        u("pl.out.sup.ground", lu),
        u("pl.out.sup.attach", lu),
        u("pl.out.sup.attach_h", lu),
        t0("pl.out.sup.angle"),
        u("pl.out.sup.load", fu),
        t0("pl.out.sup.case"),
        u("pl.out.sup.nominal", fu),
        t0("pl.out.sup.ok"),
        t0("pl.out.sup.suggest"),
        u("pl.out.sup.fd_depth", lu),
        u("pl.out.sup.fd_dia", lu),
        t0("pl.out.sup.swing"),
        t0("pl.out.sup.uplift"),
    ];
    let yes = |v: Option<&Value>| match v {
        Some(Value::Bool(true)) => t0("pl.out.yes"),
        Some(Value::Bool(false)) => t0("pl.out.no"),
        _ => String::new(),
    };
    let mut rows = vec![head];
    for x in support_rows(analysis, line, lib, units, cases) {
        let g = |k: &str| x.get(k);
        let role = js::string_of(g("role"));
        let role_txt = if g("role").is_none_or(Value::is_null) { t0("pl.out.role.undefined") } else { t0(&format!("pl.out.role.{role}")) };
        rows.push(vec![
            js::string_or_empty(g("name")),
            role_txt,
            js::string_or_empty(g("item")),
            r2(ff(g("ground"))),
            r2(ff(g("attach"))),
            r2(ff(g("attachH"))),
            r(ff(g("angle")), 1),
            r(ff(g("load")), 1),
            js::string_or_empty(g("loadCaseName")),
            r(ff(g("nominal")), 1),
            yes(g("ok")),
            js::string_or_empty(g("suggest")),
            r2(ff(g("fdDepth"))),
            r2(ff(g("fdDia"))),
            r(ff(g("swing")), 1),
            if truthy(g("uplift")) { t0("pl.out.yes") } else { String::new() },
        ]);
    }
    to_csv(&rows)
}

// ---------------------------------------------------------------------------------------------- quantities

/// One row of [`quantities`].
#[derive(Clone, Debug)]
pub struct QRow {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub unit: String,
    pub qty: f64,
    pub note: String,
    pub item: Option<String>,
}
impl QRow {
    pub fn to_json(&self) -> Value {
        crate::jo! { "key" => self.key, "name" => self.name, "kind" => self.kind, "unit" => self.unit, "qty" => self.qty, "note" => self.note, "item" => self.item }
    }
}

/// `quantities(state, analyses, lib, { units, groundAt })`: `[{ key, name, kind, unit, qty, note, item }]` (kind =
/// conductor, support, equipment, cable, trench, duct, excavation, bedding, backfill, joint); `analyses` maps a line id
/// to its analysis.
pub fn quantities(state: &Value, analyses: &HashMap<String, Value>, lib: &HashMap<String, Value>, units: &str) -> Vec<QRow> {
    let um = unit_m(units);
    let feet = units != "m";
    let (lu_, vu) = (if feet { "LF" } else { "m" }, if feet { "CY" } else { "m³" });
    let len = |m: f64| m / um;
    let vol = |m3: f64| if feet { m3 / CY_M3 } else { m3 };
    let mut rows: Vec<QRow> = Vec::new();
    fn add<'a>(rows: &'a mut Vec<QRow>, key: &str, kind: &str, name: String, unit: &str, qty: f64, item: Option<String>) -> &'a mut QRow {
        let i = match rows.iter().position(|x| x.key == key) {
            Some(i) => i,
            None => {
                rows.push(QRow { key: key.into(), name, kind: kind.into(), unit: unit.into(), qty: 0.0, note: String::new(), item });
                rows.len() - 1
            }
        };
        rows[i].qty += qty;
        &mut rows[i]
    }
    let item_name = |k: &Value| -> String {
        match get_item(lib, Some(k)).and_then(|i| i.get("name")) {
            Some(n) if truthy(Some(n)) => js::string_or_empty(Some(n)),
            _ => js::to_js_string(k),
        }
    };
    let ks = |v: &Value| js::to_js_string(v);
    let mut existing: Vec<(String, f64)> = Vec::new();
    for line in js::arr(state.get("lines")) {
        let a = line.get("id").and_then(|id| analyses.get(&js::to_js_string(id)));
        let c = get_item(lib, line.get("conductor"));
        if let (Some(c), Some(a)) = (c, a) {
            if !js::arr(a.get("spans")).is_empty() {
                let (mut m, mut est) = (0.0, 0.0);
                for sp in js::arr(a.get("spans")) {
                    let idx = sp.get("i").and_then(Value::as_f64).filter(|x| *x >= 0.0).map(|x| x as usize);
                    match cat_of(Some(a), idx, None) {
                        Some(cat) => m += js::numf(cat.get("length")),
                        None => {
                            m += hypot(js::number_or0(sp.get("L_m")), js::number_or0(sp.get("dz_m")));
                            est += 1.0;
                        }
                    }
                }
                let phases = if truthy(line.get("phases")) { number(line.get("phases")) } else { 1.0 };
                let circuits = if truthy(line.get("circuits")) { number(line.get("circuits")) } else { 1.0 };
                let n = phases * circuits;
                let name = format!("{} ({})", js::string_of(c.get("name")), js::string_of(line.get("name")));
                let x = add(
                    &mut rows,
                    &format!("conductor:{}", js::string_of(line.get("id"))),
                    "conductor",
                    name,
                    lu_,
                    len(m * n * (1.0 + JUMPER_PCT / 100.0)),
                    Some(js::string_of(line.get("conductor"))),
                );
                x.note = tn("pl.out.q.cond_note", &[("phases", F::N(phases)), ("circuits", F::N(circuits)), ("pct", F::N(JUMPER_PCT))]);
                if est > 0.0 {
                    x.note = format!("{} {}", x.note, tn("pl.out.q.chord", &[("n", F::N(est))]));
                }
            }
        }
        for p in js::arr(line.get("supports")) {
            if truthy(p.get("support")) {
                let sk = p.get("support").map(ks).unwrap_or_default();
                if truthy(p.get("existing")) {
                    match existing.iter().position(|e| e.0 == sk) {
                        Some(i) => existing[i].1 += 1.0,
                        None => existing.push((sk, 1.0)),
                    }
                } else {
                    let nmx = item_name(p.get("support").unwrap_or(&Value::Null));
                    add(&mut rows, &format!("support:{sk}"), "support", nmx, "EA", 1.0, Some(sk.clone()));
                }
            }
            for k in js::arr(line.get("equip")).iter().chain(js::arr(p.get("equip")).iter()) {
                let kk = ks(k);
                add(&mut rows, &format!("equip:{kk}"), "equipment", item_name(k), "EA", 1.0, Some(kk.clone()));
            }
        }
    }
    for (k, n) in existing {
        let name = item_name(&Value::String(k.clone()));
        let x = add(&mut rows, &format!("support:{k}"), "support", name, "EA", 0.0, Some(k.clone()));
        x.note = tn("pl.out.q.existing", &[("n", F::N(n))]);
    }
    for e in js::arr(state.get("equipment")) {
        if truthy(e.get("item")) {
            let kk = e.get("item").map(ks).unwrap_or_default();
            add(
                &mut rows,
                &format!("equip:{kk}"),
                "equipment",
                item_name(e.get("item").unwrap_or(&Value::Null)),
                "EA",
                1.0,
                Some(kk.clone()),
            );
        }
    }
    for route in js::arr(state.get("routes")) {
        let q = ug::trench_quantities(route, lib, units);
        let g = |k: &str| js::numf(q.get(k));
        if truthy(route.get("cable")) && g("cable_m") > 0.0 {
            let k = route.get("cable").map(ks).unwrap_or_default();
            add(
                &mut rows,
                &format!("cable:{k}"),
                "cable",
                item_name(route.get("cable").unwrap_or(&Value::Null)),
                lu_,
                len(g("cable_m")),
                Some(k.clone()),
            );
        }
        if truthy(route.get("trench")) && g("trench_m") > 0.0 {
            let k = route.get("trench").map(ks).unwrap_or_default();
            add(
                &mut rows,
                &format!("trench:{k}"),
                "trench",
                item_name(route.get("trench").unwrap_or(&Value::Null)),
                lu_,
                len(g("trench_m")),
                Some(k.clone()),
            );
        }
        if g("duct_m") > 0.0 {
            add(&mut rows, "ug:ducts", "duct", t0("pl.out.q.ducts"), lu_, len(g("duct_m")), None);
        }
        if g("excavation_m3") > 0.0 {
            add(&mut rows, "ug:excavation", "excavation", t0("pl.out.q.excavation"), vu, vol(g("excavation_m3")), None);
        }
        if g("bedding_m3") > 0.0 {
            add(&mut rows, "ug:bedding", "bedding", t0("pl.out.q.bedding"), vu, vol(g("bedding_m3")), None);
        }
        if g("backfill_m3") > 0.0 {
            add(&mut rows, "ug:backfill", "backfill", t0("pl.out.q.backfill"), vu, vol(g("backfill_m3")), None);
        }
        if g("joints") > 0.0 {
            add(&mut rows, "ug:joints", "joint", t0("pl.out.q.joints"), "EA", g("joints"), None);
        }
    }
    let order = |k: &str| KIND_ORDER.iter().position(|x| *x == k).map_or(-1.0, |i| i as f64);
    js::sort_by(&mut rows, |a, b| {
        let c = order(&a.kind) - order(&b.kind);
        if c != 0.0 { c } else { js::locale_compare(&a.name, &b.name) }
    });
    rows
}

fn qty_head() -> Vec<String> {
    vec![t0("pl.out.q.item"), t0("pl.out.q.unit"), t0("pl.out.q.qty"), t0("pl.out.q.note")]
}
/// `qtyHead()`: the header of the quantities table.
pub fn qty_head_row() -> Vec<String> {
    qty_head()
}
/// `quantitiesCsv(rows)`.
pub fn quantities_csv(rows: &[QRow]) -> String {
    let mut all = vec![qty_head()];
    all.extend(rows.iter().map(|x| vec![x.name.clone(), x.unit.clone(), r2(Some(x.qty)), x.note.clone()]));
    to_csv(&all)
}
/// The sheet `quantitiesXlsx` hands to the workbook writer: `{ name, cols, rows, freeze }` and the title.
pub fn quantities_xlsx_sheets(rows: &[QRow]) -> Value {
    let head: Vec<Value> = qty_head().into_iter().map(|h| crate::jo! { "v" => h, "s" => "head" }).collect();
    let mut body: Vec<Value> = vec![Value::Array(head)];
    for x in rows {
        body.push(Value::Array(vec![
            crate::jo! { "v" => x.name, "s" => "text" },
            Value::String(x.unit.clone()),
            crate::jo! { "v" => round(x.qty, 2), "s" => "qty" },
            Value::String(x.note.clone()),
        ]));
    }
    Value::Array(vec![
        crate::jo! { "name" => t0("pl.out.q.sheet"), "cols" => vec![44.0, 8.0, 14.0, 60.0], "rows" => Value::Array(body), "freeze" => 1 },
    ])
}
/// The default title of that workbook.
pub fn quantities_xlsx_title() -> String {
    t0("pl.out.q.title")
}

/// `takeoffQuantities(rows, { project, made })`: TakeoffCraft's `cadcraft-quantities` v1 object (keys `pl:<row key>`).
pub fn takeoff_quantities(rows: &[QRow], project: &str, made: &str) -> Value {
    let re = js::js_regex(r"^[a-z0-9][a-z0-9:._-]{0,79}$", true);
    let items: Vec<Value> = rows
        .iter()
        .map(|x| (js::slice16_range(&format!("pl:{}", x.key), 0, Some(80)), x))
        .map(|(k, x)| (k, js::slice16_range(&x.name, 0, Some(200)), x))
        .map(|(k, n, x)| (k, n, round(x.qty, 2), js::slice16_range(&x.note, 0, Some(400)), x.unit.clone()))
        .filter(|(k, _, q, _, _)| js::test(re.as_ref(), k) && *q >= 0.0)
        .map(|(k, n, q, note, unit)| crate::jo! { "key" => k, "name" => n, "unit" => unit, "qty" => q, "note" => note })
        .collect();
    crate::jo! { "format" => "cadcraft-quantities", "version" => 1, "app" => "CivilCraft", "project" => js::slice16_range(project, 0, Some(200)), "made" => made, "items" => Value::Array(items) }
}

// ----------------------------------------------------------------------------------------------------- GIS

/// A layer of the GIS export: kind, geometry (`pt` or `ln`), label key, fields `(name, type)`.
pub struct GeoLayer {
    pub kind: &'static str,
    pub geom: &'static str,
    pub label: &'static str,
    pub fields: &'static [(&'static str, &'static str)],
}
/// `GEO_LAYERS`.
pub const GEO_LAYERS: [GeoLayer; 6] = [
    GeoLayer {
        kind: "pl_supports",
        geom: "pt",
        label: "pl.out.gis.supports",
        fields: &[
            ("NAME", "text"),
            ("LINE", "text"),
            ("ROLE", "text"),
            ("ITEM", "text"),
            ("HEIGHT", "number"),
            ("GROUND", "number"),
            ("ATTACH", "number"),
            ("LOAD", "number"),
            ("LOAD_UNIT", "text"),
            ("LOAD_CASE", "text"),
            ("NOMINAL", "number"),
            ("OK", "bool"),
            ("EXISTING", "bool"),
        ],
    },
    GeoLayer {
        kind: "pl_spans",
        geom: "ln",
        label: "pl.out.gis.spans",
        fields: &[
            ("NAME", "text"),
            ("LINE", "text"),
            ("SECTION", "number"),
            ("LENGTH", "number"),
            ("SAG_ED", "number"),
            ("SAG_HOT", "number"),
            ("CLEAR_MIN", "number"),
            ("CLEAR_NEED", "number"),
            ("OK", "bool"),
        ],
    },
    GeoLayer {
        kind: "pl_routes",
        geom: "ln",
        label: "pl.out.gis.routes",
        fields: &[("NAME", "text"), ("CABLE", "text"), ("TRENCH", "text"), ("COUNT", "number"), ("LENGTH", "number")],
    },
    GeoLayer {
        kind: "pl_equipment",
        geom: "pt",
        label: "pl.out.gis.equipment",
        fields: &[("NAME", "text"), ("ITEM", "text"), ("TYPE", "text"), ("LOAD_KW", "number"), ("SOURCE", "bool")],
    },
    GeoLayer {
        kind: "pl_obstacles",
        geom: "ln",
        label: "pl.out.gis.obstacles",
        fields: &[("NAME", "text"), ("HEIGHT", "number"), ("RULE", "text"), ("NEED", "number")],
    },
    GeoLayer {
        kind: "pl_obstacle_pts",
        geom: "pt",
        label: "pl.out.gis.obstacle_pts",
        fields: &[("NAME", "text"), ("HEIGHT", "number"), ("RULE", "text"), ("NEED", "number")],
    },
];

fn point(x: f64, y: f64, z: Option<f64>) -> Value {
    match z {
        Some(z) if z.is_finite() => crate::jo! { "type" => "Point", "coordinates" => vec![x, y, z] },
        _ => crate::jo! { "type" => "Point", "coordinates" => vec![x, y] },
    }
}
fn feature(feats: &mut Vec<Value>, kind: &str, geometry: Value, props: Vec<(&str, Value)>) {
    let mut p = Map::new();
    p.insert("kind".into(), kind.into());
    for (k, v) in props {
        p.insert(k.into(), v);
    }
    feats.push(crate::jo! { "type" => "Feature", "geometry" => geometry, "properties" => Value::Object(p) });
}
fn fnum(v: Option<&Value>) -> Value {
    fin(v).map_or(Value::Null, js::jnum)
}

/// `geoFeatures(state, analyses, lib, { units })`: a GeoJSON FeatureCollection in project coordinates; each feature's
/// properties start with `kind` (one of [`GEO_LAYERS`]).
pub fn geo_features(state: &Value, analyses: &HashMap<String, Value>, lib: &HashMap<String, Value>, units: &str) -> Value {
    let um = unit_m(units);
    let mut feats: Vec<Value> = Vec::new();
    let rules = state.get("rules");
    let clearances = js::arr(rules.and_then(|r| r.get("clearances")));
    let need = |id: Option<&Value>| -> Option<Value> {
        let found = clearances.iter().find(|x| x.get("id") == id && id.is_some()).and_then(|x| x.get("min_m"));
        let v = some(found, clearances.first().and_then(|x| x.get("min_m")));
        v.cloned()
    };
    let item_name = |k: Option<&Value>| -> String {
        if !truthy(k) {
            return String::new();
        }
        match get_item(lib, k).and_then(|i| i.get("name")) {
            Some(n) if !n.is_null() => js::string_or_empty(Some(n)),
            _ => js::string_or_empty(k),
        }
    };
    for line in js::arr(state.get("lines")) {
        let a = line.get("id").and_then(|id| analyses.get(&js::to_js_string(id)));
        let ps = js::arr(line.get("supports"));
        let line_name = if truthy(line.get("name")) { nullish(line.get("name")) } else { nullish(line.get("id")) };
        for (i, p) in ps.iter().enumerate() {
            let s = a.and_then(|a| js::arr(a.get("supports")).get(i)).filter(|x| !x.is_null());
            let g = some(some(s.and_then(|s| s.get("groundZ")), p.get("ground")), None);
            let it = get_item(lib, p.get("support"));
            let role = some(some(s.and_then(|s| s.get("role")), a.and_then(|a| js::arr(a.get("roles")).get(i))), p.get("role"));
            let nominal = fin(it.and_then(|x| x.get("nominal_N"))).map(|n| to_force(n, units));
            let load = s.map(|s| to_force(if truthy(s.get("worstFeq")) { number(s.get("worstFeq")) } else { 0.0 }, units));
            feature(
                &mut feats,
                "pl_supports",
                point(js::numf(p.get("x")), js::numf(p.get("y")), fin(g)),
                vec![
                    ("NAME", nm(Some(line), i).into()),
                    ("LINE", line_name.clone()),
                    ("ROLE", role.cloned().unwrap_or_else(|| "auto".into())),
                    ("ITEM", item_name(p.get("support")).into()),
                    ("HEIGHT", fin(s.and_then(|s| s.get("aboveGround_m"))).map_or(Value::Null, |h| js::jnum(h / um))),
                    ("GROUND", fnum(g)),
                    ("ATTACH", fnum(s.and_then(|s| s.get("attachZ")))),
                    ("LOAD", load.map_or(Value::Null, js::jnum)),
                    ("LOAD_UNIT", force_unit(units).into()),
                    ("LOAD_CASE", nullish(s.and_then(|s| s.get("worstCase")))),
                    ("NOMINAL", nominal.map_or(Value::Null, js::jnum)),
                    ("OK", nullish(s.and_then(|s| s.get("sizeOk")))),
                    ("EXISTING", truthy(p.get("existing")).into()),
                ],
            );
        }
        for i in 0..ps.len().saturating_sub(1) {
            let sp = a.and_then(|a| js::arr(a.get("spans")).get(i)).filter(|x| truthy(Some(x)));
            let sa = a.and_then(|a| js::arr(a.get("supports")).get(i));
            let sb = a.and_then(|a| js::arr(a.get("supports")).get(i + 1));
            let (za, zb) = (fin(sa.and_then(|s| s.get("attachZ"))), fin(sb.and_then(|s| s.get("attachZ"))));
            let (px, py, qx, qy) =
                (js::numf(ps[i].get("x")), js::numf(ps[i].get("y")), js::numf(ps[i + 1].get("x")), js::numf(ps[i + 1].get("y")));
            let coords = match (za, zb) {
                (Some(za), Some(zb)) => vec![vec![px, py, za], vec![qx, qy, zb]],
                _ => vec![vec![px, py], vec![qx, qy]],
            };
            let ed = cat_of(a, Some(i), None);
            let hot_case = rules.and_then(|r| r.get("hotCase")).filter(|h| truthy(Some(h)));
            let hot = hot_case.and_then(|h| cat_of(a, Some(i), h.as_str()));
            let cl: Vec<&Value> =
                sp.and_then(|s| s.get("clear")).and_then(Value::as_object).map(|o| o.values().collect()).unwrap_or_default();
            let min_c = if cl.is_empty() {
                None
            } else {
                let mut m = f64::INFINITY;
                for c in &cl {
                    m = js::min(m, number(c.get("min_m")));
                }
                Some(m)
            };
            let ok: Value = if sp.is_some() && (!cl.is_empty() || ed.is_some()) {
                let all_cl = cl.iter().all(|c| truthy(c.get("ok")));
                let all_ob = js::arr(sp.and_then(|s| s.get("obstacles"))).iter().all(|o| truthy(o.get("ok")));
                if !all_cl || !all_ob {
                    false.into()
                } else {
                    let spacing = sp.and_then(|s| s.get("spacing"));
                    if !truthy(spacing) { true.into() } else { nullish(spacing.and_then(|x| x.get("ok"))) }
                }
            } else {
                Value::Null
            };
            let nd = match cl.first().and_then(|c| c.get("need_m")).filter(|v| !v.is_null()) {
                Some(v) => Some(v.clone()),
                None => {
                    let id = if truthy(line.get("clearance")) { line.get("clearance").cloned() } else { Some("ground".into()) };
                    need(id.as_ref())
                }
            };
            let sec = sp.map(|s| js::numf(s.get("section"))).filter(|s| *s >= 0.0).map(|s| s + 1.0);
            let length = match sp {
                Some(s) => js::numf(s.get("L_m")) / um,
                None => hypot(qx - px, qy - py),
            };
            feature(
                &mut feats,
                "pl_spans",
                crate::jo! { "type" => "LineString", "coordinates" => Value::Array(coords.iter().map(|c| js::J::j(c)).collect()) },
                vec![
                    ("NAME", format!("{} – {}", nm(Some(line), i), nm(Some(line), i + 1)).into()),
                    ("LINE", line_name.clone()),
                    ("SECTION", sec.map_or(Value::Null, js::jnum)),
                    ("LENGTH", js::jnum(length)),
                    ("SAG_ED", ed.map_or(Value::Null, |e| js::jnum(js::numf(e.get("sag")) / um))),
                    ("SAG_HOT", hot.map_or(Value::Null, |e| js::jnum(js::numf(e.get("sag")) / um))),
                    ("CLEAR_MIN", min_c.map_or(Value::Null, |m| js::jnum(m / um))),
                    ("CLEAR_NEED", fin(nd.as_ref()).map_or(Value::Null, |n| js::jnum(n / um))),
                    ("OK", ok),
                ],
            );
        }
    }
    for rt in js::arr(state.get("routes")) {
        let pts = js::arr(rt.get("pts"));
        let mut l = 0.0;
        for i in 1..pts.len() {
            l +=
                hypot(js::numf(pts[i].get("x")) - js::numf(pts[i - 1].get("x")), js::numf(pts[i].get("y")) - js::numf(pts[i - 1].get("y")));
        }
        let coords: Vec<Vec<f64>> = pts.iter().map(|q| vec![js::numf(q.get("x")), js::numf(q.get("y"))]).collect();
        let name = if truthy(rt.get("name")) { nullish(rt.get("name")) } else { nullish(rt.get("id")) };
        feature(
            &mut feats,
            "pl_routes",
            crate::jo! { "type" => "LineString", "coordinates" => Value::Array(coords.iter().map(|c| js::J::j(c)).collect()) },
            vec![
                ("NAME", name),
                ("CABLE", item_name(rt.get("cable")).into()),
                ("TRENCH", item_name(rt.get("trench")).into()),
                ("COUNT", some(rt.get("count"), None).cloned().unwrap_or_else(|| js::jnum(1.0))),
                ("LENGTH", js::jnum(l)),
            ],
        );
    }
    for e in js::arr(state.get("equipment")) {
        let name = if truthy(e.get("name")) { nullish(e.get("name")) } else { nullish(e.get("id")) };
        let ty = nullish(get_item(lib, e.get("item")).and_then(|i| i.get("type")));
        feature(
            &mut feats,
            "pl_equipment",
            point(js::numf(e.get("x")), js::numf(e.get("y")), None),
            vec![
                ("NAME", name),
                ("ITEM", item_name(e.get("item")).into()),
                ("TYPE", ty),
                ("LOAD_KW", fnum(e.get("load_kW"))),
                ("SOURCE", truthy(e.get("source")).into()),
            ],
        );
    }
    for o in js::arr(state.get("obstacles")) {
        let nd = need(o.get("clearance"));
        let pts = js::arr(o.get("pts"));
        let name = if truthy(o.get("name")) { nullish(o.get("name")) } else { nullish(o.get("id")) };
        let props = || -> Vec<(&str, Value)> {
            vec![
                ("NAME", name.clone()),
                ("HEIGHT", fnum(o.get("h"))),
                ("RULE", if truthy(o.get("clearance")) { nullish(o.get("clearance")) } else { Value::Null }),
                ("NEED", fin(nd.as_ref()).map_or(Value::Null, |n| js::jnum(n / um))),
            ]
        };
        if pts.len() >= 2 {
            let coords: Vec<Vec<f64>> = pts.iter().map(|q| vec![js::numf(q.get("x")), js::numf(q.get("y"))]).collect();
            feature(
                &mut feats,
                "pl_obstacles",
                crate::jo! { "type" => "LineString", "coordinates" => Value::Array(coords.iter().map(|c| js::J::j(c)).collect()) },
                props(),
            );
        } else if pts.len() == 1 {
            feature(&mut feats, "pl_obstacle_pts", point(js::numf(pts[0].get("x")), js::numf(pts[0].get("y")), None), props());
        }
    }
    crate::jo! { "type" => "FeatureCollection", "features" => Value::Array(feats) }
}

/// `geoGroups(fc, { toGrid })`: gis-export.js `writeExport` groups `[{ key, label, kind, file, geom, hasZ, fields,
/// features: [{ g, p }] }]`, x and y through `to_grid` (the JS default is the identity).
pub fn geo_groups(fc: &Value, to_grid: &dyn Fn(f64, f64) -> (f64, f64)) -> Vec<Value> {
    let mut out = Vec::new();
    for l in &GEO_LAYERS {
        let fs: Vec<&Value> = js::arr(fc.get("features"))
            .iter()
            .filter(|f| f.get("properties").and_then(|p| p.get("kind")).and_then(Value::as_str) == Some(l.kind))
            .collect();
        if fs.is_empty() {
            continue;
        }
        let coords_of = |f: &Value| -> Vec<Vec<f64>> {
            let g = f.get("geometry");
            let is_pt = g.and_then(|g| g.get("type")).and_then(Value::as_str) == Some("Point");
            let c = g.and_then(|g| g.get("coordinates"));
            if is_pt {
                vec![js::arr(c).iter().map(|x| js::numf(Some(x))).collect()]
            } else {
                js::arr(c).iter().map(|p| js::arr(Some(p)).iter().map(|x| js::numf(Some(x))).collect()).collect()
            }
        };
        let has_z = fs.iter().any(|f| coords_of(f).iter().any(|c| c.len() > 2));
        let zf = |c: &[f64]| -> Vec<f64> {
            if has_z { vec![c[0], c[1], if c.get(2).is_some_and(|z| z.is_finite()) { c[2] } else { 0.0 }] } else { vec![c[0], c[1]] }
        };
        let map = |p: &[f64]| -> Vec<f64> {
            let q = to_grid(p[0], p[1]);
            if p.len() > 2 { vec![q.0, q.1, p[2]] } else { vec![q.0, q.1] }
        };
        let features: Vec<Value> = fs
            .iter()
            .map(|f| {
                let cs = coords_of(f);
                let g = if f.get("geometry").and_then(|g| g.get("type")).and_then(Value::as_str) == Some("Point") {
                    crate::jo! { "t" => "pt", "c" => map(&zf(&cs[0])) }
                } else {
                    let part: Vec<Vec<f64>> = cs.iter().map(|c| map(&zf(c))).collect();
                    crate::jo! { "t" => "ln", "c" => Value::Array(vec![Value::Array(part.iter().map(|c| js::J::j(c)).collect())]) }
                };
                let mut p = Map::new();
                for (name, _) in l.fields {
                    let v = f.get("properties").and_then(|pr| pr.get(*name));
                    p.insert((*name).into(), nullish(v));
                }
                crate::jo! { "g" => g, "p" => Value::Object(p) }
            })
            .collect();
        let fields: Vec<Value> = l.fields.iter().map(|(n, ty)| crate::jo! { "name" => *n, "type" => *ty }).collect();
        out.push(crate::jo! { "key" => l.kind, "label" => t0(l.label), "kind" => l.kind, "file" => l.kind, "geom" => l.geom, "hasZ" => has_z, "fields" => Value::Array(fields), "features" => Value::Array(features) });
    }
    out
}
