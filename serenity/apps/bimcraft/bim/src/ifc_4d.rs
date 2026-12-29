//! ifc-4d.js — lite 4D: a task list from a CSV, and what is built, in progress or not started on a date (0.4 B22;
//! the JavaScript 0.17.0 `app/ifc-4d.js`). Pure: dates are day numbers since 1970-01-01 (UTC), messages are codes the
//! page words. `parse_needs` is the `parseNeeds` of schedule-resources.js, which the Resources column uses (that
//! module's other functions are not in this tree).
//!
//! Deviation: day numbers are whole (`i64`); the JavaScript would also carry a fractional or NaN day that a caller
//! typed in, parse never produces one.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::collections::{BTreeSet, HashMap};

use crate::js::{self, OMap, PV};

const MAX_ROWS: usize = 20000;
pub const SITE_STATES: [&str; 3] = ["notstarted", "started", "done"];

/// The index field a CSV Field names in the built-in list (`FIELDS[low]`).
fn builtin_field(low: &str) -> Option<&'static str> {
    Some(match low {
        "class" | "cls" => "cls",
        "storey" => "storey",
        "name" => "name",
        "type" => "type",
        "material" => "material",
        "tag" => "tag",
        "globalid" | "guid" => "guid",
        "object type" | "objtype" => "objtype",
        "long name" | "longname" => "longname",
        "predefined type" | "predefined" => "predefined",
        _ => return None,
    })
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
fn days_in_month_of(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

/// `parseDay(s)`: `YYYY-MM-DD` (surrounding spaces ignored) to a day number, null for anything else (2026-02-30,
/// years 0000-0099, which `Date.UTC` would move to 19xx).
pub fn parse_day(s: &str) -> Option<i64> {
    let t = js::trim(s);
    let b = t.as_bytes();
    if b.len() != 10 || b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<i64> {
        let part = t.get(r)?;
        if part.bytes().all(|c| c.is_ascii_digit()) { part.parse::<i64>().ok() } else { None }
    };
    let (y, m, d) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    if y < 100 || !(1..=12).contains(&m) || d < 1 || d > days_in_month_of(y, m) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// `dayText(day)`: `new Date(day * 86400000).toISOString().slice(0, 10)`; None where JavaScript throws (an invalid
/// date: NaN or beyond 1e8 days).
pub fn day_text(day: f64) -> Option<String> {
    if !day.is_finite() || (day * 86_400_000.0).abs() > 8.64e15 {
        return None;
    }
    let ms = (day * 86_400_000.0).trunc();
    let dn = (ms / 86_400_000.0).floor() as i64;
    let (y, m, d) = civil_from_days(dn);
    let full = if (0..=9999).contains(&y) {
        format!("{y:04}-{m:02}-{d:02}")
    } else {
        format!("{}{:06}-{m:02}-{d:02}", if y < 0 { '-' } else { '+' }, y.abs())
    };
    Some(full.chars().take(10).collect())
}
fn dt(day: i64) -> String {
    day_text(day as f64).unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq)]
pub struct CsvLine {
    pub cells: Vec<String>,
    pub line: usize,
}

/// `csvRows(text)`: quotes, doubled quotes, CR LF, with the delimiter the header uses; blank rows are dropped.
pub fn csv_rows(text: &str) -> Vec<CsvLine> {
    let src: Vec<char> = text.strip_prefix('\u{feff}').unwrap_or(text).chars().collect();
    let first: String = src.iter().take_while(|c| **c != '\n' && **c != '\r').collect();
    let semi = first.matches(';').count();
    let comma = first.matches(',').count();
    let delim = if semi > comma { ';' } else { ',' };
    let mut rows: Vec<CsvLine> = Vec::new();
    let (mut row, mut cell, mut q, mut line, mut row_line) = (Vec::<String>::new(), String::new(), false, 1usize, 1usize);
    let mut i = 0usize;
    while i < src.len() {
        let c = src[i];
        if q {
            if c == '"' {
                if src.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    q = false;
                }
            } else {
                if c == '\n' {
                    line += 1;
                }
                cell.push(c);
            }
        } else if c == '"' {
            q = true;
        } else if c == delim {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && src.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut cell));
            rows.push(CsvLine { cells: std::mem::take(&mut row), line: row_line });
            line += 1;
            row_line = line;
            if rows.len() > MAX_ROWS {
                break;
            }
        } else {
            cell.push(c);
        }
        i += 1;
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(CsvLine { cells: row, line: row_line });
    }
    rows.into_iter().filter(|r| r.cells.iter().any(|x| !js::trim(x).is_empty())).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    pub name: String,
    pub n: f64,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Needs {
    pub needs: Vec<Need>,
    pub bad: Vec<String>,
}

/// `parseNeeds(cell)` (schedule-resources.js): "Carpenters:2|Crane:1" ("Carpenters" alone means 1); a bad part is returned.
pub fn parse_needs(cell: &str) -> Needs {
    let mut out = Needs::default();
    let key = |s: &str| js::lower(js::trim(s));
    for part in cell.split([';', '|']).map(js::trim).filter(|s| !s.is_empty()) {
        // /^([^:]+?)\s*(?::\s*(\d+))?$/
        let (name, count): (&str, Option<&str>) = match part.find(':') {
            None => (js::trim_end(part), None),
            Some(0) => {
                out.bad.push(part.to_string());
                continue;
            }
            Some(p) => {
                let (a, b) = (part.get(..p).unwrap_or(""), part.get(p + 1..).unwrap_or(""));
                let b = js::trim_start(b);
                if b.is_empty() || !b.bytes().all(|c| c.is_ascii_digit()) {
                    out.bad.push(part.to_string());
                    continue;
                }
                (js::trim_end(a), Some(b))
            }
        };
        if name.is_empty() {
            out.bad.push(part.to_string());
            continue;
        }
        let n = count.map_or(1.0, js::str_num);
        if !(n >= 1.0) || n > 1e6 {
            out.bad.push(part.to_string());
            continue;
        }
        if let Some(h) = out.needs.iter_mut().find(|x| key(&x.name) == key(name)) {
            h.n += n;
        } else {
            out.needs.push(Need { name: js::slice16(js::trim(name), 80), n });
        }
    }
    out
}
/// `needsText(needs)`: "Carpenters:2|Crane:1".
pub fn needs_text(needs: &[Need]) -> String {
    needs.iter().map(|x| format!("{}:{}", x.name, js::num_str(x.n))).collect::<Vec<_>>().join("|")
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskRow {
    pub field: String,
    pub value: String,
    pub line: usize,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Unmatched {
    pub row: TaskRow,
    pub unknown_field: bool,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Task {
    pub name: String,
    pub start: i64,
    pub finish: i64,
    pub stage: String,
    pub package: String,
    pub rows: Vec<TaskRow>,
    pub needs: Option<Vec<Need>>,
    pub keys: Vec<i64>,
    pub unmatched: Vec<Unmatched>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
    pub task: Option<String>,
    pub text: Option<String>,
    pub missing: Vec<String>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parsed {
    pub tasks: Vec<Task>,
    pub errors: Vec<ParseError>,
}
fn perr(line: usize, message: &str, task: Option<&str>) -> ParseError {
    ParseError { line, message: message.to_string(), task: task.map(str::to_string), ..ParseError::default() }
}

/// `parseTasks(text)`: the task list of a CSV and the lines it refused.
pub fn parse_tasks(text: &str) -> Parsed {
    let rows = csv_rows(text);
    let mut errors = Vec::new();
    let Some(first) = rows.first() else {
        return Parsed { tasks: vec![], errors: vec![perr(1, "empty", None)] };
    };
    let head: Vec<String> = first.cells.iter().map(|h| js::lower(js::trim(h))).collect();
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let ci = [
        ("task", col(&["task", "task name", "name"])),
        ("start", col(&["start", "start date"])),
        ("finish", col(&["finish", "end", "finish date", "end date"])),
        ("field", col(&["field", "property"])),
        ("value", col(&["value"])),
    ];
    let missing: Vec<String> = ci.iter().filter(|(_, i)| i.is_none()).map(|(k, _)| (*k).to_string()).collect();
    let (stage_c, pkg_c, needs_c) = (col(&["stage", "phase"]), col(&["package", "work package", "wbs"]), col(&["resources", "needs"]));
    if !missing.is_empty() {
        return Parsed {
            tasks: vec![],
            errors: vec![ParseError { line: first.line, message: "header".into(), missing, ..ParseError::default() }],
        };
    }
    let idx = |k: &str| ci.iter().find(|(n, _)| *n == k).and_then(|(_, i)| *i);
    let mut by_name: OMap<String, Task> = OMap::new();
    for r in rows.iter().skip(1) {
        let g = |k: &str| -> String { idx(k).and_then(|i| r.cells.get(i)).map(|s| js::trim(s).to_string()).unwrap_or_default() };
        let name = js::slice16(&g("task"), 200);
        let (start, finish, field, value) = (parse_day(&g("start")), parse_day(&g("finish")), g("field"), g("value"));
        if name.is_empty() {
            errors.push(perr(r.line, "noname", None));
            continue;
        }
        let (Some(start), Some(finish)) = (start, finish) else {
            errors.push(perr(r.line, "date", Some(&name)));
            continue;
        };
        if finish < start {
            errors.push(perr(r.line, "order", Some(&name)));
            continue;
        }
        let gg = |i: Option<usize>| -> String { i.and_then(|i| r.cells.get(i)).map(|s| js::slice16(js::trim(s), 200)).unwrap_or_default() };
        let (stage, pkg) = (gg(stage_c), gg(pkg_c));
        let t = match by_name.get_mut(&name) {
            None => {
                by_name.set(name.clone(), Task { name: name.clone(), start, finish, stage, package: pkg, ..Task::default() });
                by_name.get_mut(&name)
            }
            Some(t) => {
                if t.start != start || t.finish != finish {
                    errors.push(perr(r.line, "dates-differ", Some(&name)));
                    continue;
                }
                if (!stage.is_empty() && !t.stage.is_empty() && stage != t.stage)
                    || (!pkg.is_empty() && !t.package.is_empty() && pkg != t.package)
                {
                    errors.push(perr(r.line, "group-differs", Some(&name)));
                    continue;
                }
                if t.stage.is_empty() {
                    t.stage = stage;
                }
                if t.package.is_empty() {
                    t.package = pkg;
                }
                Some(t)
            }
        };
        let Some(t) = t else { continue };
        if needs_c.is_some() && t.needs.is_none() {
            let cellv = gg(needs_c);
            if !cellv.is_empty() {
                let nd = parse_needs(&cellv);
                for b in nd.bad {
                    errors.push(ParseError {
                        line: r.line,
                        message: "need".into(),
                        task: Some(name.clone()),
                        text: Some(b),
                        ..ParseError::default()
                    });
                }
                if !nd.needs.is_empty() {
                    t.needs = Some(nd.needs);
                }
            }
        }
        if !field.is_empty() && !value.is_empty() {
            t.rows.push(TaskRow { field: js::slice16(&field, 300), value: js::slice16(&value, 300), line: r.line });
        } else if !field.is_empty() || !value.is_empty() {
            errors.push(perr(r.line, "half", Some(&name)));
        }
    }
    let mut tasks: Vec<Task> = by_name.vals;
    tasks.sort_by(|a, b| a.start.cmp(&b.start).then(a.finish.cmp(&b.finish)).then_with(|| js::locale_cmp_plain(&a.name, &b.name)));
    Parsed { tasks, errors }
}

/// An index field (`{ id, group, label }` of the property index).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IxField {
    pub id: String,
    pub group: String,
    pub label: String,
}
/// The property index as matchTasks reads it: its key base, its fields, and per field the (express id, value) pairs.
#[derive(Debug, Clone, Default)]
pub struct PropIndex {
    pub key_base: i64,
    pub fields: Vec<IxField>,
    pub values: HashMap<String, Vec<(i64, PV)>>,
}

/// `fieldId(ix, name)`: the index field a CSV Field names, or None.
pub fn field_id(ix: &PropIndex, name: &str) -> Option<String> {
    let n = js::trim(name);
    let low = js::lower(n);
    if let Some(f) = builtin_field(&low) {
        return Some(f.to_string());
    }
    if ix.fields.iter().any(|f| f.id == n) {
        return Some(n.to_string());
    }
    ix.fields.iter().find(|f| !f.group.is_empty() && js::lower(&format!("{}.{}", f.group, f.label)) == low).map(|f| f.id.clone())
}

/// `matchTasks(ix, tasks)`: each task with the element keys its rows name and the rows that matched nothing.
pub fn match_tasks(ix: &PropIndex, tasks: &[Task]) -> Vec<Task> {
    let norm = |v: &str| js::lower(js::trim(v));
    let mut cache: HashMap<String, HashMap<String, Vec<i64>>> = HashMap::new();
    tasks
        .iter()
        .map(|t| {
            let mut keys: Vec<i64> = Vec::new();
            let mut unmatched = Vec::new();
            for r in &t.rows {
                let fid = field_id(ix, &r.field);
                let hit: Option<Vec<i64>> = fid.as_ref().and_then(|f| {
                    let m = cache.entry(f.clone()).or_insert_with(|| {
                        let mut m: HashMap<String, Vec<i64>> = HashMap::new();
                        for (id, v) in ix.values.get(f).map(Vec::as_slice).unwrap_or(&[]) {
                            m.entry(norm(&v.text())).or_default().push(ix.key_base + id);
                        }
                        m
                    });
                    m.get(&norm(&r.value)).cloned()
                });
                match hit {
                    Some(h) if !h.is_empty() => {
                        for k in h {
                            if !keys.contains(&k) {
                                keys.push(k);
                            }
                        }
                    }
                    _ => unmatched.push(Unmatched { row: r.clone(), unknown_field: fid.is_none() }),
                }
            }
            Task { keys, unmatched, ..t.clone() }
        })
        .collect()
}

/// `statusAt(matched, day)`: key to 'built' | 'progress' | 'waiting' (elements in no task are absent).
pub fn status_at(matched: &[Task], day: i64) -> OMap<i64, &'static str> {
    let mut all: OMap<i64, [u32; 3]> = OMap::new();
    for t in matched {
        let i = if day > t.finish {
            0
        } else if day >= t.start {
            1
        } else {
            2
        };
        for k in &t.keys {
            if let Some(c) = all.entry(*k, || [0, 0, 0]) {
                c[i] += 1;
            }
        }
    }
    let mut st = OMap::new();
    for (k, c) in all.iter() {
        st.set(
            *k,
            if c[1] > 0 || (c[0] > 0 && c[2] > 0) {
                "progress"
            } else if c[0] > 0 {
                "built"
            } else {
                "waiting"
            },
        );
    }
    st
}

/// `span(matched)`: first start and last finish, None for no tasks.
pub fn span(matched: &[Task]) -> Option<(i64, i64)> {
    if matched.is_empty() {
        return None;
    }
    Some((matched.iter().map(|t| t.start).min()?, matched.iter().map(|t| t.finish).max()?))
}

fn q_cell(s: &str) -> String {
    let danger = s.starts_with(['=', '+', '-', '@', '\t', '\r']);
    if s.contains(['"', ',', ';', '\r', '\n']) || danger {
        format!("\"{}{}\"", if danger { "'" } else { "" }, s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// `templateCsv(storeys, from)`: one task per storey, a week each from `from` (a day number; the caller gives the date,
/// the JavaScript's default is the next Monday after today).
pub fn template_csv(storeys: &[String], from: i64) -> String {
    let mut d = from;
    let mut lines = vec!["Task,Start,Finish,Field,Value".to_string()];
    for s in storeys {
        lines.push([q_cell(s), dt(d), dt(d + 4), "Storey".to_string(), q_cell(s)].join(","));
        d += 7;
    }
    lines.join("\r\n") + "\r\n"
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub key: String,
    pub kind: &'static str,
    pub name: String,
    pub stage: String,
    pub start: i64,
    pub finish: i64,
    pub tasks: usize,
}
pub fn stage_key(stage: &str) -> String {
    format!("s:{stage}")
}
pub fn package_key(stage: &str, pkg: &str) -> String {
    format!("p:{stage}\u{0}{pkg}")
}

/// `groupsOf(tasks)`: stages, each followed by its packages, by first start; packages with no stage after them.
pub fn groups_of(tasks: &[Task]) -> Vec<Group> {
    let mut stages: OMap<String, Group> = OMap::new();
    let mut packages: OMap<String, Group> = OMap::new();
    fn grow(map: &mut OMap<String, Group>, make: Group, t: &Task) {
        let key = make.key.clone();
        let (start, finish) = (t.start, t.finish);
        if let Some(g) = map.entry(key, || Group { start, finish, tasks: 0, ..make }) {
            g.start = g.start.min(t.start);
            g.finish = g.finish.max(t.finish);
            g.tasks += 1;
        }
    }
    for t in tasks {
        if !t.stage.is_empty() {
            grow(
                &mut stages,
                Group {
                    key: stage_key(&t.stage),
                    kind: "stage",
                    name: t.stage.clone(),
                    stage: t.stage.clone(),
                    start: 0,
                    finish: 0,
                    tasks: 0,
                },
                t,
            );
        }
        if !t.package.is_empty() {
            grow(
                &mut packages,
                Group {
                    key: package_key(&t.stage, &t.package),
                    kind: "package",
                    name: t.package.clone(),
                    stage: t.stage.clone(),
                    start: 0,
                    finish: 0,
                    tasks: 0,
                },
                t,
            );
        }
    }
    let by_start =
        |a: &&Group, b: &&Group| a.start.cmp(&b.start).then(a.finish.cmp(&b.finish)).then_with(|| js::locale_cmp_plain(&a.name, &b.name));
    let mut out = Vec::new();
    let mut st: Vec<&Group> = stages.vals.iter().collect();
    st.sort_by(by_start);
    for s in st {
        out.push(s.clone());
        let mut ps: Vec<&Group> = packages.vals.iter().filter(|p| p.stage == s.name).collect();
        ps.sort_by(by_start);
        out.extend(ps.into_iter().cloned());
    }
    let mut rest: Vec<&Group> = packages.vals.iter().filter(|p| p.stage.is_empty()).collect();
    rest.sort_by(by_start);
    out.extend(rest.into_iter().cloned());
    out
}

/// `inGroup(tasks, key)`: the tasks of one group ('' = all).
pub fn in_group<'a>(tasks: &'a [Task], key: &str) -> Vec<&'a Task> {
    if key.is_empty() {
        return tasks.iter().collect();
    }
    if let Some(st) = key.strip_prefix("s:") {
        return tasks.iter().filter(|t| t.stage == st).collect();
    }
    if let Some(rest) = key.strip_prefix("p:") {
        let (st, pkg) = match rest.split_once('\u{0}') {
            Some((a, b)) => (a, b.split('\u{0}').next().unwrap_or("")),
            None => (rest, ""),
        };
        return tasks.iter().filter(|t| t.stage == st && t.package == pkg).collect();
    }
    Vec::new()
}

/// `groupKeys(tasks)`: every element key of those tasks, once.
pub fn group_keys(tasks: &[Task]) -> Vec<i64> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for t in tasks {
        for k in &t.keys {
            if seen.insert(*k) {
                out.push(*k);
            }
        }
    }
    out
}

/// `groupState(tasks, day)`: task counts done, now, todo.
pub fn group_state(tasks: &[Task], day: i64) -> (usize, usize, usize) {
    let mut n = (0, 0, 0);
    for t in tasks {
        if day > t.finish {
            n.0 += 1;
        } else if day >= t.start {
            n.1 += 1;
        } else {
            n.2 += 1;
        }
    }
    n
}

/// A site mark: `{ state, on }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub state: String,
    pub on: i64,
}
/// `recordedAt(marks, day)`: key to 'built' | 'progress' | 'waiting' from the marks dated up to `day`.
pub fn recorded_at(marks: &[(i64, Mark)], day: i64) -> OMap<i64, &'static str> {
    let mut out = OMap::new();
    for (k, m) in marks {
        if !SITE_STATES.contains(&m.state.as_str()) {
            continue;
        }
        out.set(
            *k,
            if m.on <= day && m.state == "done" {
                "built"
            } else if m.on <= day && m.state == "started" {
                "progress"
            } else {
                "waiting"
            },
        );
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompareRow {
    pub name: String,
    pub start: i64,
    pub finish: i64,
    pub n: usize,
    pub done: usize,
    pub behind: usize,
    pub ahead: usize,
    pub flag: &'static str,
    pub days: i64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct CompareTotals {
    pub elements: usize,
    pub outside: usize,
    pub done: usize,
    pub behind: usize,
    pub ahead: usize,
    pub behind_tasks: usize,
    pub ahead_tasks: usize,
    pub pct_count: Option<f64>,
    pub pct_volume: Option<f64>,
}
/// `compare(planned, recorded, tasks, day, { volumes })`: per task and in total, what is behind or ahead of the plan.
/// `planned` is not read by the JavaScript either (it works from the task dates).
pub fn compare(
    recorded: &OMap<i64, &'static str>,
    tasks: &[Task],
    day: i64,
    volumes: Option<&HashMap<i64, f64>>,
) -> (Vec<CompareRow>, CompareTotals) {
    let mut rows = Vec::new();
    let (mut in_task, mut behind_k, mut ahead_k) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut order: Vec<i64> = Vec::new();
    for t in tasks {
        let is_built = day > t.finish;
        let (mut behind, mut ahead, mut done) = (0usize, 0usize, 0usize);
        for k in &t.keys {
            if in_task.insert(*k) {
                order.push(*k);
            }
            let r = recorded.get(k).copied().unwrap_or("waiting");
            if r == "built" {
                done += 1;
            }
            if is_built && r != "built" {
                behind += 1;
                behind_k.insert(*k);
            } else if !is_built && r == "built" {
                ahead += 1;
                ahead_k.insert(*k);
            }
        }
        let flag = if behind > 0 {
            "behind"
        } else if ahead > 0 {
            "ahead"
        } else {
            "ok"
        };
        let days = match flag {
            "behind" => day - t.finish,
            "ahead" => t.finish + 1 - day,
            _ => 0,
        };
        rows.push(CompareRow { name: t.name.clone(), start: t.start, finish: t.finish, n: t.keys.len(), done, behind, ahead, flag, days });
    }
    let mut all = order.clone();
    let mut outside = 0usize;
    for k in &recorded.keys {
        if !in_task.contains(k) {
            all.push(*k);
            outside += 1;
        }
    }
    let (mut done_n, mut vol, mut vol_done, mut vol_known) = (0usize, 0.0f64, 0.0f64, false);
    for k in &all {
        let is_done = recorded.get(k).copied() == Some("built");
        if is_done {
            done_n += 1;
        }
        let v = volumes.and_then(|m| m.get(k).copied()).unwrap_or(f64::NAN);
        if v.is_finite() && v > 0.0 {
            vol_known = true;
            vol += v;
            if is_done {
                vol_done += v;
            }
        }
    }
    let pct = |a: f64, b: f64| if b > 0.0 { Some(js::round(a / b * 1000.0) / 10.0) } else { None };
    let totals = CompareTotals {
        elements: all.len(),
        outside,
        done: done_n,
        behind: behind_k.len(),
        ahead: ahead_k.len(),
        behind_tasks: rows.iter().filter(|r| r.flag == "behind").count(),
        ahead_tasks: rows.iter().filter(|r| r.flag == "ahead").count(),
        pct_count: pct(done_n as f64, all.len() as f64),
        pct_volume: if vol_known { pct(vol_done, vol) } else { None },
    };
    (rows, totals)
}

/// `baselineOf(tasks, day)`: what Keep as baseline stores (name, start, finish per task).
pub fn baseline_of(tasks: &[Task]) -> Vec<(String, i64, i64)> {
    tasks.iter().map(|t| (t.name.clone(), t.start, t.finish)).collect()
}
/// `shiftOf(task, baseline)`: days against the baseline, None when it has no such task.
pub fn shift_of(task: &Task, baseline: &[(String, i64, i64)]) -> Option<(i64, i64)> {
    baseline.iter().find(|b| b.0 == task.name).map(|b| (task.start - b.1, task.finish - b.2))
}
/// `siteCsv(tasks, baseline, rows)`: the site list as CSV text.
pub fn site_csv(tasks: &[Task], baseline: &[(String, i64, i64)], rows: &[CompareRow]) -> String {
    let mut out = vec!["Task,Planned start,Planned finish,Baseline start,Baseline finish,Recorded state,Days behind or ahead".to_string()];
    for t in tasks {
        let b = baseline.iter().find(|x| x.0 == t.name);
        let r = rows.iter().find(|x| x.name == t.name);
        let state = match r {
            None => "",
            Some(r) if r.n > 0 && r.done == r.n => "done",
            Some(r) if r.done > 0 => "started",
            Some(_) => "notstarted",
        };
        let days = match r {
            None => String::new(),
            Some(r) if r.flag == "behind" => format!("{}", -r.days),
            Some(r) if r.flag == "ahead" => format!("{}", r.days),
            Some(_) => "0".to_string(),
        };
        out.push(
            [
                q_cell(&t.name),
                dt(t.start),
                dt(t.finish),
                b.map_or(String::new(), |b| dt(b.1)),
                b.map_or(String::new(), |b| dt(b.2)),
                state.to_string(),
                days,
            ]
            .join(","),
        );
    }
    out.join("\r\n") + "\r\n"
}
