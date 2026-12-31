//! tji-table.js (BimCraft 0.17.0, GH.3-E): a joist maker's span table that the person loads, and the series and depth it picks from a
//! span. No DOM. BimCraft carries no numbers of its own: the person loads the table (JSON `cadcraft-tji-table`, or the CSV form) and
//! the layout is preliminary guidance from it. `parse_tji_table` reads either form (the table in mm, spans in mm), `pick_tji` picks the
//! smallest depth whose listed span reaches a span, `tji_max_span`, `tji_assumptions`, `tji_statement` print what was assumed;
//! `ActiveTji` is the table in force.
//!
//! One difference from the JavaScript: two rows of one depth are put in order by `localeCompare` without digit runs counted as numbers
//! (the crate's collation counts them), which differs only for series names whose digits differ in length.

use regex::Regex;
use serde_json::{Map, Value as J};

use crate::js::{self, lower, num_str, str_num, to_fixed};
use crate::jsv::{self, jnum, jobj, jstr};

const IN: f64 = 25.4;
const FT: f64 = 304.8;

/// `{ key, fill }`: a word's key and what goes into it.
#[derive(Clone, Debug, PartialEq)]
pub struct TjiErr {
    pub key: String,
    pub fill: Vec<(String, String)>,
}

fn bad(key: &str, fill: &[(&str, String)]) -> TjiErr {
    TjiErr { key: key.to_string(), fill: fill.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect() }
}

impl TjiErr {
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        for (k, v) in &self.fill {
            m.insert(k.clone(), jstr(v));
        }
        jobj(vec![("key", jstr(&self.key)), ("fill", J::Object(m))])
    }
}

/// `num(v)`: a number as it is, a non-blank string through `Number`, anything else NaN.
fn num(v: Option<&J>) -> f64 {
    match v {
        Some(J::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(J::String(s)) if !js::trim(s).is_empty() => str_num(s),
        _ => f64::NAN,
    }
}

/// `String(v ?? '').trim()`.
fn text(v: Option<&J>) -> String {
    js::trim(&jsv::sval(v)).to_string()
}

/// "15-6" = 15 ft 6 in; "15-6 1/2" too; a plain number is feet (imperial) or metres (metric). → mm, or NaN.
pub fn span_mm(v: Option<&J>, metric: bool) -> f64 {
    if metric {
        let n = num(v);
        return if n > 0.0 { n * 1000.0 } else { f64::NAN };
    }
    if let Some(J::Number(x)) = v {
        let x = x.as_f64().unwrap_or(f64::NAN);
        return if x > 0.0 { x * FT } else { f64::NAN };
    }
    let s = text(v);
    if let Ok(re) = Regex::new(r"^([0-9]+)\s*-\s*([0-9]+(?:\.[0-9]+)?)(?:\s+([0-9]+)/([0-9]+))?$") {
        if let Some(m) = re.captures(&s) {
            let g = |i: usize| m.get(i).map_or(f64::NAN, |x| str_num(x.as_str()));
            let frac = if m.get(3).is_some() { g(3) / g(4) } else { 0.0 };
            return g(1) * FT + (g(2) + frac) * IN;
        }
    }
    let n = str_num(&s);
    if n > 0.0 { n * FT } else { f64::NAN }
}

fn jn(x: f64) -> J {
    jnum(x)
}

/// The CSV form as the object the JSON form is.
fn csv_to_object(text: &str) -> J {
    let mut o = Map::new();
    o.insert("format".into(), jstr("cadcraft-tji-table"));
    o.insert("version".into(), J::from(1));
    let mut cases: Vec<J> = Vec::new();
    let mut rows: Vec<J> = Vec::new();
    let mut by_key: Vec<String> = Vec::new();
    let mut head: Option<Vec<String>> = None;
    for raw in text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        let line = js::trim(raw);
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            // `/^#\s*([a-z]+)\s*=\s*(.*)$/i`: `.` does not match a line terminator
            let r = js::trim_start(rest);
            let kend = r.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(r.len());
            if kend == 0 {
                continue;
            }
            let after = js::trim_start(r.get(kend..).unwrap_or(""));
            let Some(v) = after.strip_prefix('=') else { continue };
            let v = js::trim_start(v);
            if v.contains(['\u{2028}', '\u{2029}']) {
                continue;
            }
            let k = lower(r.get(..kend).unwrap_or(""));
            let v = js::trim(v).to_string();
            if k == "case" {
                let parts: Vec<String> = v.split(';').map(|x| js::trim(x).to_string()).collect();
                let p = |i: usize| parts.get(i).cloned();
                let mut c = Map::new();
                if let Some(id) = p(0) {
                    c.insert("id".into(), jstr(&id));
                }
                c.insert("live".into(), jn(num(p(1).map(J::String).as_ref())));
                c.insert("dead".into(), jn(num(p(2).map(J::String).as_ref())));
                if let Some(d) = p(3) {
                    c.insert("deflection".into(), jstr(&d));
                }
                c.insert("bearing".into(), jn(num(p(4).map(J::String).as_ref())));
                cases.push(J::Object(c));
            } else if k == "example" {
                let l = lower(&v);
                o.insert("example".into(), J::Bool(l == "1" || l == "true" || l == "yes"));
            } else {
                o.insert(k, jstr(&v));
            }
            continue;
        }
        let cells: Vec<String> = line.split(',').map(|c| js::trim(c).to_string()).collect();
        let Some(h) = &head else {
            head = Some(cells.iter().map(|c| lower(c)).collect());
            continue;
        };
        // `Object.fromEntries(head.map((h, i) => [h, cells[i]]))`: a later column of the same name wins
        let mut r: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for (i, name) in h.iter().enumerate() {
            if let Some(c) = cells.get(i) {
                r.insert(name.clone(), c.clone());
            } else {
                r.remove(name);
            }
        }
        let g = |k: &str| r.get(k).cloned();
        let key = format!("{}|{}", g("series").unwrap_or_else(|| "undefined".into()), g("depth").unwrap_or_else(|| "undefined".into()));
        let at = match by_key.iter().position(|k| *k == key) {
            Some(i) => i,
            None => {
                by_key.push(key);
                let mut row = Map::new();
                if let Some(s) = g("series") {
                    row.insert("series".into(), jstr(&s));
                }
                if let Some(d) = g("depth") {
                    row.insert("depth".into(), jstr(&d));
                }
                row.insert("spans".into(), J::Object(Map::new()));
                rows.push(J::Object(row));
                rows.len() - 1
            }
        };
        let case = g("case").unwrap_or_else(|| "undefined".into());
        let spacing = g("spacing").unwrap_or_else(|| "undefined".into());
        if let Some(J::Object(row)) = rows.get_mut(at) {
            if let Some(J::Object(spans)) = row.get_mut("spans") {
                let entry = spans.entry(case).or_insert_with(|| J::Object(Map::new()));
                if let J::Object(by_sp) = entry {
                    match g("span") {
                        Some(v) => {
                            by_sp.insert(spacing, jstr(&v));
                        }
                        None => {
                            // the span is `undefined`: the key exists, and `Object.entries` still lists it
                            by_sp.insert(spacing, J::Null);
                        }
                    }
                }
            }
        }
    }
    o.insert("cases".into(), J::Array(cases));
    o.insert("rows".into(), J::Array(rows));
    J::Object(o)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub id: String,
    pub live: f64,
    pub dead: f64,
    pub deflection: String,
    pub bearing: Option<f64>,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub spacing: f64,
    pub max: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub series: String,
    pub depth: f64,
    pub label: String,
    /// case id → spans, in the order the cases were listed in the row
    pub spans: Vec<(String, Vec<Span>)>,
}

impl Row {
    fn spans_of(&self, case: &str) -> &[Span] {
        self.spans.iter().find(|(k, _)| k == case).map_or(&[][..], |x| x.1.as_slice())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub manufacturer: String,
    pub product: String,
    pub edition: String,
    pub source: String,
    pub metric: bool,
    pub example: bool,
    pub cases: Vec<Case>,
    pub rows: Vec<Row>,
    pub id: String,
}

impl Table {
    /// The table as JSON (the `spans` Map of each row as `[[case, [{ spacing, max }]]]`).
    pub fn to_json(&self) -> J {
        let cases: Vec<J> = self
            .cases
            .iter()
            .map(|c| {
                jobj(vec![
                    ("id", jstr(&c.id)),
                    ("live", jn(c.live)),
                    ("dead", jn(c.dead)),
                    ("deflection", jstr(&c.deflection)),
                    ("bearing", c.bearing.map_or(J::Null, jn)),
                    ("note", jstr(&c.note)),
                ])
            })
            .collect();
        let rows: Vec<J> = self
            .rows
            .iter()
            .map(|r| {
                let spans: Vec<J> = r
                    .spans
                    .iter()
                    .map(|(k, l)| {
                        J::Array(vec![
                            jstr(k),
                            J::Array(l.iter().map(|s| jobj(vec![("spacing", jn(s.spacing)), ("max", jn(s.max))])).collect()),
                        ])
                    })
                    .collect();
                jobj(vec![("series", jstr(&r.series)), ("depth", jn(r.depth)), ("label", jstr(&r.label)), ("spans", J::Array(spans))])
            })
            .collect();
        jobj(vec![
            ("manufacturer", jstr(&self.manufacturer)),
            ("product", jstr(&self.product)),
            ("edition", jstr(&self.edition)),
            ("source", jstr(&self.source)),
            ("metric", J::Bool(self.metric)),
            ("example", J::Bool(self.example)),
            ("cases", J::Array(cases)),
            ("rows", J::Array(rows)),
            ("id", jstr(&self.id)),
        ])
    }
}

/// The entries of a JSON object the way `Object.entries` lists them (index-like keys first).
fn entries(v: Option<&J>) -> Vec<(String, J)> {
    match v {
        Some(J::Object(m)) => jsv::js_keys(m).into_iter().filter_map(|k| m.get(k).map(|x| (k.clone(), x.clone()))).collect(),
        _ => Vec::new(),
    }
}

/// `parseTjiTable(text | object)` → the table, or the errors. A string is JSON when it starts with `{`, else the CSV form.
pub fn parse_tji_table(input: &J) -> Result<Table, Vec<TjiErr>> {
    let parsed;
    let o: &J = match input {
        J::String(s) => {
            let t = js::trim(s);
            if t.starts_with('{') {
                match serde_json::from_str::<J>(t) {
                    Ok(v) => {
                        parsed = v;
                    }
                    Err(_) => return Err(vec![bad("tji.err.parse", &[])]),
                }
            } else {
                parsed = csv_to_object(t);
            }
            &parsed
        }
        other => other,
    };
    let mut errors: Vec<TjiErr> = Vec::new();
    if !o.is_object() || o.get("format").and_then(J::as_str) != Some("cadcraft-tji-table") {
        return Err(vec![bad("tji.err.format", &[])]);
    }
    let version = o.get("version");
    if !matches!(version, Some(J::Number(n)) if n.as_f64() == Some(1.0)) {
        errors.push(bad("tji.err.version", &[("v", jsv::sstr(version))]));
    }
    for k in ["manufacturer", "edition", "source"] {
        if text(o.get(k)).is_empty() {
            errors.push(bad("tji.err.field", &[("field", k.to_string())]));
        }
    }
    let units = o.get("units").and_then(J::as_str);
    let metric = units == Some("metric");
    if units != Some("metric") && units != Some("imperial") {
        errors.push(bad("tji.err.units", &[]));
    }
    let u = if metric { 1.0 } else { IN };
    let mut cases: Vec<Case> = Vec::new();
    for c in o.get("cases").and_then(J::as_array).map(Vec::as_slice).unwrap_or(&[]) {
        let id = text(jsv::get(c, "id"));
        if id.is_empty() || cases.iter().any(|x| x.id == id) {
            errors.push(bad("tji.err.case", &[("id", id)]));
            continue;
        }
        let b = num(jsv::get(c, "bearing"));
        cases.push(Case {
            id,
            live: num(jsv::get(c, "live")),
            dead: num(jsv::get(c, "dead")),
            deflection: text(jsv::get(c, "deflection")),
            bearing: if b.is_finite() { Some(b * u) } else { None },
            note: jsv::sval(jsv::get(c, "note")),
        });
    }
    if cases.is_empty() {
        errors.push(bad("tji.err.nocases", &[]));
    }
    let mut rows: Vec<Row> = Vec::new();
    for r in o.get("rows").and_then(J::as_array).map(Vec::as_slice).unwrap_or(&[]) {
        let series = text(jsv::get(r, "series"));
        let depth = num(jsv::get(r, "depth")) * u;
        if series.is_empty() || !(depth > 0.0) {
            errors.push(bad("tji.err.row", &[("series", if series.is_empty() { "?".into() } else { series })]));
            continue;
        }
        let mut spans: Vec<(String, Vec<Span>)> = Vec::new();
        let by_case = match jsv::get(r, "spans") {
            Some(v) if jsv::truthy(Some(v)) => entries(Some(v)),
            _ => Vec::new(),
        };
        for (cid, by_sp) in by_case {
            if !cases.iter().any(|c| c.id == cid) {
                errors.push(bad("tji.err.case", &[("id", cid)]));
                continue;
            }
            let mut list: Vec<Span> = Vec::new();
            let sp_entries = if jsv::truthy(Some(&by_sp)) { entries(Some(&by_sp)) } else { Vec::new() };
            for (sp, v) in sp_entries {
                let spacing = str_num_key(&sp) * u;
                let max = span_mm(Some(&v), metric);
                if !(spacing > 0.0) || !(max > 0.0) {
                    errors.push(bad("tji.err.span", &[("series", series.clone()), ("case", cid.clone()), ("spacing", sp)]));
                    continue;
                }
                list.push(Span { spacing, max });
            }
            if !list.is_empty() {
                list.sort_by(|a, b| js::num_cmp(a.spacing, b.spacing));
                match spans.iter_mut().find(|(k, _)| *k == cid) {
                    Some(slot) => slot.1 = list,
                    None => spans.push((cid, list)),
                }
            }
        }
        if spans.is_empty() {
            errors.push(bad("tji.err.row", &[("series", series)]));
            continue;
        }
        rows.push(Row { series, depth, label: text(jsv::get(r, "label")), spans });
    }
    if rows.is_empty() {
        errors.push(bad("tji.err.norows", &[]));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    rows.sort_by(|a, b| js::sign_ord(a.depth - b.depth).then_with(|| js::locale_cmp_plain(&a.series, &b.series)));
    let id = ["manufacturer", "product", "edition"].iter().map(|k| text(o.get(*k))).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    Ok(Table {
        manufacturer: text(o.get("manufacturer")),
        product: text(o.get("product")),
        edition: text(o.get("edition")),
        source: text(o.get("source")),
        metric,
        example: o.get("example") == Some(&J::Bool(true)),
        cases,
        rows,
        id,
    })
}

/// `num(sp)` of an object key (a string): `Number(key)`, NaN for a blank.
fn str_num_key(s: &str) -> f64 {
    if js::trim(s).is_empty() { f64::NAN } else { str_num(s) }
}

/// `depthWord(mm, metric)`.
pub fn depth_word(mm: f64, metric: bool) -> String {
    if metric { format!("{} mm", num_str(js::round(mm))) } else { format!("{} in", num_str(js::round(mm / IN * 1000.0) / 1000.0)) }
}

/// A listed spacing column serves a requested spacing equal to it or up to 2% closer: never a wider one.
pub fn spacing_fits(listed: f64, want: f64) -> bool {
    want <= listed * 1.005 && want >= listed * 0.98
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub series: String,
    pub depth: f64,
    pub size: String,
    pub max: f64,
    pub spacing: f64,
    pub case_id: String,
}

fn case_of<'a>(t: &'a Table, case_id: &str) -> Option<&'a Case> {
    t.cases.iter().find(|c| c.id == case_id).or_else(|| t.cases.first())
}

fn row_size(r: &Row, metric: bool) -> String {
    if r.label.is_empty() { format!("{} {}", r.series, depth_word(r.depth, metric)) } else { r.label.clone() }
}

/// `pickTji(table, { span, spacing, caseId })`: the smallest depth (then the shortest-reaching series at that depth) whose listed
/// maximum clear span, for this case and this on-centre spacing, reaches `span` (mm). Refuses, with a key, a case or spacing the table
/// does not list and a span beyond every row.
pub fn pick_tji(table: Option<&Table>, span: f64, spacing: f64, case_id: &str) -> Result<Pick, TjiErr> {
    let Some(t) = table else { return Err(bad("tji.err.none", &[])) };
    let Some(cs) = case_of(t, case_id) else { return Err(bad("tji.err.none", &[])) };
    let near = |a: f64| spacing_fits(a, spacing);
    let mut listed: Vec<f64> = Vec::new();
    for r in &t.rows {
        for x in r.spans_of(&cs.id) {
            if !listed.contains(&x.spacing) {
                listed.push(x.spacing);
            }
        }
    }
    listed.sort_by(|a, b| js::num_cmp(*a, *b));
    if !listed.iter().any(|x| near(*x)) {
        return Err(bad(
            "tji.err.spacing",
            &[
                ("spacing", depth_word(spacing, t.metric)),
                ("list", listed.iter().map(|x| depth_word(*x, t.metric)).collect::<Vec<_>>().join(", ")),
                ("table", t.id.clone()),
            ],
        ));
    }
    let mut cands: Vec<(&Row, f64)> = Vec::new();
    for r in &t.rows {
        if let Some(hit) = r.spans_of(&cs.id).iter().find(|x| near(x.spacing)) {
            cands.push((r, hit.max));
        }
    }
    cands.sort_by(|a, b| js::sign_ord(a.0.depth - b.0.depth).then_with(|| js::sign_ord(a.1 - b.1)));
    let top = cands.iter().fold(0.0, |m: f64, c| if m.is_nan() || c.1.is_nan() { f64::NAN } else { m.max(c.1) });
    let Some(pick) = cands.iter().find(|c| c.1 + 1e-6 >= span) else {
        return Err(bad(
            "tji.err.beyond",
            &[
                ("span", format!("{} ft / {} m", to_fixed(span / FT, 1), to_fixed(span / 1000.0, 2))),
                ("max", format!("{} ft / {} m", to_fixed(top / FT, 1), to_fixed(top / 1000.0, 2))),
                ("table", t.id.clone()),
            ],
        ));
    };
    Ok(Pick {
        series: pick.0.series.clone(),
        depth: pick.0.depth,
        size: row_size(pick.0, t.metric),
        max: pick.1,
        spacing,
        case_id: cs.id.clone(),
    })
}

/// `tjiMaxSpan(table, size, spacing, caseId)`: the listed maximum clear span (mm) of the row a framing named by its size label, at this
/// spacing and case → (span, case); None = not in the table.
pub fn tji_max_span<'a>(table: Option<&'a Table>, size: &str, spacing: f64, case_id: &str) -> Option<(f64, &'a Case)> {
    let t = table?;
    let cs = case_of(t, case_id)?;
    let r = t.rows.iter().find(|x| row_size(x, t.metric) == size)?;
    let hit = r.spans_of(&cs.id).iter().find(|x| spacing_fits(x.spacing, spacing))?;
    Some((hit.max, cs))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assumptions {
    pub case_id: String,
    pub live: f64,
    pub dead: f64,
    pub deflection: String,
    pub bearing: Option<f64>,
    pub metric: bool,
    pub source: String,
    pub manufacturer: String,
    pub product: String,
    pub edition: String,
    pub example: bool,
    pub table: String,
}

impl Assumptions {
    pub fn to_json(&self) -> J {
        jobj(vec![
            ("caseId", jstr(&self.case_id)),
            ("live", jn(self.live)),
            ("dead", jn(self.dead)),
            ("deflection", jstr(&self.deflection)),
            ("bearing", self.bearing.map_or(J::Null, jn)),
            ("metric", J::Bool(self.metric)),
            ("source", jstr(&self.source)),
            ("manufacturer", jstr(&self.manufacturer)),
            ("product", jstr(&self.product)),
            ("edition", jstr(&self.edition)),
            ("example", J::Bool(self.example)),
            ("table", jstr(&self.table)),
        ])
    }
}

/// `tjiAssumptions(table, caseId)`.
pub fn tji_assumptions(t: &Table, case_id: &str) -> Option<Assumptions> {
    let c = case_of(t, case_id)?;
    Some(Assumptions {
        case_id: c.id.clone(),
        live: c.live,
        dead: c.dead,
        deflection: c.deflection.clone(),
        bearing: c.bearing,
        metric: t.metric,
        source: t.source.clone(),
        manufacturer: t.manufacturer.clone(),
        product: t.product.clone(),
        edition: t.edition.clone(),
        example: t.example,
        table: t.id.clone(),
    })
}

/// `tjiStatement(table, caseId, t)`: the assumption lines for the drawing, schedule and Problems report. `t(key, fill)` writes a word; a
/// missing value is said, never filled in. Always ends with the plain statement.
pub fn tji_statement(table: &Table, case_id: &str, t: &dyn Fn(&str, Option<&J>) -> String) -> Vec<String> {
    let Some(a) = tji_assumptions(table, case_id) else { return Vec::new() };
    let unit = if a.metric { "kPa" } else { "psf" };
    let val = |v: f64, u: &str| if v.is_finite() { format!("{} {u}", num_str(v)) } else { t("tji.unstated", None) };
    let bearing = match a.bearing {
        Some(b) if b.is_finite() => {
            if a.metric {
                format!("{} mm", num_str(js::round(b)))
            } else {
                format!("{} in", num_str(js::round(b / IN * 1000.0) / 1000.0))
            }
        }
        _ => t("tji.unstated", None),
    };
    let mut out = Vec::new();
    if a.example {
        out.push(t("tji.example", None));
    }
    let defl = if a.deflection.is_empty() { t("tji.unstated", None) } else { a.deflection.clone() };
    let fill = jobj(vec![
        ("live", jstr(&val(a.live, unit))),
        ("dead", jstr(&val(a.dead, unit))),
        ("defl", jstr(&defl)),
        ("bearing", jstr(&bearing)),
    ]);
    out.push(t("tji.line.loads", Some(&fill)));
    out.push(t("tji.line.source", Some(&jobj(vec![("table", jstr(&a.table)), ("source", jstr(&a.source))]))));
    out.push(t("tji.statement", None));
    out
}

/// The table in force (the person's): `set_active_tji`, `active_tji`, `on_active_tji`, `active_tji_key`.
#[derive(Default)]
pub struct ActiveTji {
    active: Option<(Table, String)>,
    listeners: Vec<(u64, Box<dyn Fn(Option<(&Table, &str)>)>)>,
    next: u64,
}

impl ActiveTji {
    pub fn new() -> ActiveTji {
        ActiveTji::default()
    }
    /// `setActiveTji(table, caseId)`: no table clears it; no case id takes the table's first case. Every listener is told.
    pub fn set_active_tji(&mut self, table: Option<Table>, case_id: Option<&str>) {
        self.active = table.and_then(|t| {
            let c = match case_id {
                Some(c) if !c.is_empty() => c.to_string(),
                _ => t.cases.first()?.id.clone(),
            };
            Some((t, c))
        });
        for (_, f) in &self.listeners {
            f(self.active.as_ref().map(|(t, c)| (t, c.as_str())));
        }
    }
    pub fn active_tji(&self) -> Option<(&Table, &str)> {
        self.active.as_ref().map(|(t, c)| (t, c.as_str()))
    }
    /// `onActiveTji(fn)` → the handle `off_active_tji` takes.
    pub fn on_active_tji(&mut self, f: Box<dyn Fn(Option<(&Table, &str)>)>) -> u64 {
        self.next += 1;
        self.listeners.push((self.next, f));
        self.next
    }
    pub fn off_active_tji(&mut self, handle: u64) -> bool {
        let n = self.listeners.len();
        self.listeners.retain(|(h, _)| *h != handle);
        self.listeners.len() != n
    }
    /// `activeTjiKey()`: changes when the table or case in force changes ('' when none).
    pub fn active_tji_key(&self) -> String {
        match &self.active {
            Some((t, c)) => format!("{}|{}|{}|{}", t.id, t.edition, c, t.rows.len()),
            None => String::new(),
        }
    }
}
