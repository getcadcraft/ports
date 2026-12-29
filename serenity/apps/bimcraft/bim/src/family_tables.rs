//! family-tables.js (MW.1487, the JavaScript 0.17.0 `app/family-tables.js`): a family's size tables and the lookup that drives a
//! parameter from a row. No DOM. Cells are someone else's text: they are read as a number, a length or a word, never run as a
//! formula.
//!
//! A table is `{ name, columns: [{ key, kind: number | length | words }], rows: [[cell…]…], keys?: [column] }` (length cells in
//! mm, empty = null / ''). `clean_tables` reads untrusted input (limits `TABLE_LIMITS`); `lookup` finds a row; `table_keys` and
//! `formula_lookup` say how a `lookup()` formula reads its table; `table_from_text`, `convert_column`, `table_to_csv`,
//! `types_from_table` and `merge_types` are the editor's moves between tables, text and the table of sizes.
//!
//! The family's parameters reach these functions as [`LookupSpec`]s (the parameters that have a `lookup`) and [`SizeParam`]s (the
//! size parameters); the `lookup()` node of expr.js as a [`LookupNode`]. A cell's length goes through `draw::units::parse_len`.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value as J, json};

use crate::family_csv::{CSV_BYTES, is_plain_number, literal_of, parse_csv};
use crate::js;
use crate::jsv::{jnum, num, one_line, sstr, sval, truthy};

pub const TABLE_TABLES: usize = 20;
pub const TABLE_ROWS: usize = 2000;
pub const TABLE_COLS: usize = 30;
pub const TABLE_CELL: usize = 200;
pub const TABLE_NAME: usize = 80;
pub const TABLE_COL: usize = 40;
pub const TABLE_KEYS: usize = 4;
pub const TABLE_VALUE: f64 = 1e7;
pub const COLUMN_KINDS: [&str; 3] = ["number", "length", "words"];
pub const MATCHES: [&str; 4] = ["exact", "lower", "higher", "between"];

fn text(s: &str, max: usize) -> String {
    one_line(s, max)
}
/// `same(a, b)`: case does not matter
pub fn same(a: &str, b: &str) -> bool {
    js::lower(a) == js::lower(b)
}

/// One column.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub key: String,
    pub kind: String,
}
/// One cell: empty (`null`), a number (a number or length column) or words.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Null,
    Num(f64),
    Word(String),
}
impl Cell {
    pub fn to_json(&self) -> J {
        match self {
            Cell::Null => J::Null,
            Cell::Num(n) => jnum(*n),
            Cell::Word(s) => J::String(s.clone()),
        }
    }
    /// A cell as the JavaScript's `String(v)` would show it (empty for `null`)
    fn show(&self) -> String {
        match self {
            Cell::Null => String::new(),
            Cell::Num(n) => js::num_str(*n),
            Cell::Word(s) => s.clone(),
        }
    }
    fn blank(&self) -> bool {
        match self {
            Cell::Null => true,
            Cell::Word(s) => s.is_empty(),
            Cell::Num(_) => false,
        }
    }
}
/// A size table.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
    pub keys: Option<Vec<String>>,
}
impl Table {
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("name".into(), J::String(self.name.clone()));
        m.insert("columns".into(), J::Array(self.columns.iter().map(|c| json!({ "key": c.key, "kind": c.kind })).collect()));
        m.insert("rows".into(), J::Array(self.rows.iter().map(|r| J::Array(r.iter().map(Cell::to_json).collect())).collect()));
        if let Some(k) = &self.keys {
            m.insert("keys".into(), json!(k));
        }
        J::Object(m)
    }
    fn cell(&self, row: usize, col: usize) -> Cell {
        self.rows.get(row).and_then(|r| r.get(col)).cloned().unwrap_or(Cell::Null)
    }
}
/// `findTable(tables, name)`
pub fn find_table<'a>(tables: &'a [Table], name: &str) -> Option<&'a Table> {
    tables.iter().find(|t| same(&t.name, name))
}
/// `findColumn(table, key)`: the index, or -1
pub fn find_column(table: Option<&Table>, key: &str) -> i64 {
    match table {
        Some(t) => t.columns.iter().position(|c| same(&c.key, key)).map_or(-1, |i| i as i64),
        None => -1,
    }
}
/// `numberCell(v)`: a number within the limit, else `null`
pub fn number_cell(v: Option<&J>) -> Option<f64> {
    match v {
        None | Some(J::Null) => None,
        Some(J::String(s)) if s.is_empty() => None,
        _ => {
            let n = num(v);
            if !n.is_finite() || n.abs() > TABLE_VALUE { None } else { Some(n) }
        }
    }
}
fn cell_of(v: Option<&J>) -> Cell {
    number_cell(v).map_or(Cell::Null, Cell::Num)
}

/// `cleanTables(raw)`: tables from untrusted input
pub fn clean_tables(raw: &J) -> Vec<Table> {
    let mut out: Vec<Table> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    let Some(list) = raw.as_array() else { return out };
    for t in list.iter().take(TABLE_TABLES) {
        if !t.is_object() {
            continue;
        }
        let name = text(&sval(t.get("name")), TABLE_NAME);
        if name.is_empty() || names.contains(&js::lower(&name)) {
            continue;
        }
        let mut columns: Vec<Column> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut from: Vec<usize> = Vec::new();
        if let Some(cols) = t.get("columns").and_then(J::as_array) {
            for (i, c) in cols.iter().take(TABLE_COLS).enumerate() {
                let key = text(&sval(c.get("key")), TABLE_COL);
                if key.is_empty() || seen.contains(&js::lower(&key)) {
                    continue;
                }
                seen.insert(js::lower(&key));
                let kind = c.get("kind").and_then(J::as_str).filter(|k| COLUMN_KINDS.contains(k)).unwrap_or("words");
                columns.push(Column { key, kind: kind.into() });
                from.push(i);
            }
        }
        if columns.is_empty() {
            continue;
        }
        names.insert(js::lower(&name));
        let mut rows = Vec::new();
        if let Some(rs) = t.get("rows").and_then(J::as_array) {
            for r in rs.iter().take(TABLE_ROWS).filter_map(J::as_array) {
                rows.push(
                    columns
                        .iter()
                        .enumerate()
                        .map(
                            |(j, c)| {
                                if c.kind == "words" {
                                    Cell::Word(text(&sval(r.get(from[j])), TABLE_CELL))
                                } else {
                                    cell_of(r.get(from[j]))
                                }
                            },
                        )
                        .collect(),
                );
            }
        }
        let probe = Table { name: String::new(), columns: columns.clone(), rows: vec![], keys: None };
        let mut keys: Vec<String> = Vec::new();
        if let Some(ks) = t.get("keys").and_then(J::as_array) {
            for k in ks.iter().take(TABLE_KEYS) {
                let i = find_column(Some(&probe), &sstr(Some(k)));
                if i >= 0 {
                    let key = columns[i as usize].key.clone();
                    if !key.is_empty() && !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
        }
        out.push(Table { name, columns, rows, keys: if keys.is_empty() { None } else { Some(keys) } });
    }
    out
}

// ======================================================================================================== looking a row up
/// A number as an index key: rounded well below anything a person types.
fn num_key(v: f64) -> String {
    js::num_str(js::round(v * 1e6) / 1e6)
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * f64::max(1.0, f64::max(a.abs(), b.abs()))
}
/// Why a lookup found nothing: `why` (`notable`, `nocolumn`, `empty`, `norow`, `blank`, `above`, `below`, `words`) and its fills.
#[derive(Clone, Debug, PartialEq)]
pub struct LookupMiss {
    pub why: String,
    pub vars: J,
}
/// A row found: its value and its row number.
#[derive(Clone, Debug, PartialEq)]
pub struct LookupHit {
    pub value: Cell,
    pub row: usize,
}
fn no(why: &str, vars: J) -> Result<LookupHit, LookupMiss> {
    Err(LookupMiss { why: why.into(), vars })
}
/// `lookup(table, { read, keys: [{ col, value }], match })`. Every key but the last matches exactly. The last one matches as
/// `matching` says: lower = the row with the largest key not above the value, higher = the smallest not below it, between = a
/// straight line between the two rows around it (never beyond the first or the last row). Words always match exactly. Of two equal
/// rows the first wins.
pub fn lookup(table: Option<&Table>, read: &str, keys: &[(String, J)], matching: &str) -> Result<LookupHit, LookupMiss> {
    let Some(table) = table else { return no("notable", json!({})) };
    let rc = find_column(Some(table), read);
    if rc < 0 {
        return no("nocolumn", json!({ "column": read }));
    }
    let rc = rc as usize;
    let cols: Vec<i64> = keys.iter().map(|k| find_column(Some(table), &k.0)).collect();
    if cols.is_empty() || cols.iter().any(|c| *c < 0) {
        let col = cols.iter().position(|c| *c < 0).and_then(|i| keys.get(i)).map(|k| k.0.clone()).unwrap_or_default();
        return no("nocolumn", json!({ "column": col }));
    }
    let cols: Vec<usize> = cols.into_iter().map(|c| c as usize).collect();
    if table.rows.is_empty() {
        return no("empty", json!({}));
    }
    let is_word = |c: usize| table.columns[c].kind == "words";
    // the key values: words as cleaned text, the others as numbers
    enum Kv {
        W(String),
        N(f64),
    }
    let mut values: Vec<Kv> = Vec::new();
    for (i, k) in keys.iter().enumerate() {
        if is_word(cols[i]) {
            values.push(Kv::W(text(&sval(Some(&k.1)), TABLE_CELL)));
        } else {
            match number_cell(Some(&k.1)) {
                Some(n) => values.push(Kv::N(n)),
                None => return no("norow", json!({})),
            }
        }
    }
    let last = cols.len() - 1;
    let lc = cols[last];
    let sorted = !is_word(lc);
    // the index: exact keys -> rows, the last numeric key sorted
    let mut ix: HashMap<Vec<String>, Vec<(f64, usize)>> = HashMap::new();
    for (n, _) in table.rows.iter().enumerate() {
        if cols.iter().any(|c| table.cell(n, *c).blank()) {
            continue;
        }
        let mut head: Vec<String> = cols[..last]
            .iter()
            .map(|c| match table.cell(n, *c) {
                Cell::Word(s) if is_word(*c) => s,
                Cell::Num(v) => num_key(v),
                other => other.show(),
            })
            .collect();
        let v = match table.cell(n, lc) {
            Cell::Num(v) => v,
            _ => 0.0,
        };
        if !sorted {
            head.push(table.cell(n, lc).show());
        }
        ix.entry(head).or_default().push((v, n));
    }
    if sorted {
        for list in ix.values_mut() {
            list.sort_by(|a, b| js::num_cmp(a.0, b.0).then(a.1.cmp(&b.1)));
        }
    }
    let mut head: Vec<String> = values[..last]
        .iter()
        .map(|v| match v {
            Kv::W(s) => s.clone(),
            Kv::N(n) => num_key(*n),
        })
        .collect();
    let x = match &values[last] {
        Kv::N(n) => *n,
        Kv::W(s) => {
            head.push(s.clone());
            0.0
        }
    };
    let Some(list) = ix.get(&head) else { return no("norow", json!({})) };
    let at = |n: usize| -> Result<LookupHit, LookupMiss> {
        let v = table.cell(n, rc);
        if v.blank() { no("blank", json!({ "column": table.columns[rc].key })) } else { Ok(LookupHit { value: v, row: n }) }
    };
    if !sorted {
        return at(list[0].1);
    }
    let (mut lo, mut hi) = (0usize, list.len());
    while lo < hi {
        let m = (lo + hi) >> 1;
        if list[m].0 < x && !close(list[m].0, x) {
            lo = m + 1;
        } else {
            hi = m;
        }
    }
    if lo < list.len() && close(list[lo].0, x) {
        return at(list[lo].1);
    }
    if matching == "exact" {
        return no("norow", json!({}));
    }
    if matching == "higher" {
        return if lo < list.len() { at(list[lo].1) } else { no("above", json!({})) };
    }
    if matching == "lower" {
        if lo == 0 {
            return no("below", json!({}));
        }
        let mut k = lo - 1;
        while k > 0 && list[k - 1].0 == list[k].0 {
            k -= 1;
        }
        return at(list[k].1);
    }
    if lo == 0 {
        return no("below", json!({}));
    }
    if lo >= list.len() {
        return no("above", json!({}));
    }
    if is_word(rc) {
        return no("words", json!({ "column": table.columns[rc].key }));
    }
    let mut k = lo - 1;
    while k > 0 && list[k - 1].0 == list[k].0 {
        k -= 1;
    }
    let a = at(list[k].1)?;
    let b = at(list[lo].1)?;
    let f = (x - list[k].0) / (list[lo].0 - list[k].0);
    match (a.value, b.value) {
        (Cell::Num(av), Cell::Num(bv)) => Ok(LookupHit { value: Cell::Num(av + (bv - av) * f), row: list[k].1 }),
        _ => no("words", json!({ "column": table.columns[rc].key })),
    }
}

// ======================================================================================================== from a formula
/// A parameter's lookup (`p.lookup`): its table and the `{ col, param }` keys.
#[derive(Clone, Debug, PartialEq)]
pub struct LookupSpec {
    pub table: String,
    pub keys: Vec<(String, String)>,
}
/// `tableKeys(fam, table)`: the columns that pick a row of a table: the most keys any parameter lookup of it uses, else those
/// remembered on it; else `None`.
pub fn table_keys(lookups: &[LookupSpec], table: &Table) -> Option<Vec<String>> {
    let mut best: Option<Vec<String>> = None;
    for p in lookups {
        if same(&p.table, &table.name) && p.keys.len() > best.as_ref().map_or(0, Vec::len) {
            best = Some(p.keys.iter().map(|k| k.0.clone()).collect());
        }
    }
    let best = best.or_else(|| table.keys.clone());
    best.filter(|b| b.iter().all(|k| find_column(Some(table), k) >= 0))
}
/// One key of a `lookup()` call of expr.js: a quoted word, a variable (a parameter) or another expression.
#[derive(Clone, Debug, PartialEq)]
pub enum KeyNode {
    Str(String),
    Var(String),
    Other,
}
/// The `lookup(table, column, key…)` node of expr.js.
#[derive(Clone, Debug, PartialEq)]
pub struct LookupNode {
    pub table: String,
    pub column: String,
    pub keys: Vec<KeyNode>,
}
/// What `formula_lookup` found: the table, the column read, the key columns (their indices), the key nodes and the match.
#[derive(Clone, Debug, PartialEq)]
pub struct FormulaLookup {
    pub table: String,
    pub read: String,
    pub cols: Vec<usize>,
    pub keys: Vec<KeyNode>,
    pub matching: String,
}
/// `formulaLookup(fam, node, isWord)`: how a formula's `lookup()` reads its table, or why it cannot (`Err((key, fill))`)
pub fn formula_lookup(
    tables: &[Table],
    lookups: &[LookupSpec],
    node: &LookupNode,
    is_word: &dyn Fn(&str) -> bool,
) -> Result<FormulaLookup, (String, J)> {
    let no = |why: &str, fill: J| Err((format!("expr.lookup.{why}"), fill));
    let Some(table) = find_table(tables, &node.table) else { return no("table", json!({ "table": node.table })) };
    let rc = find_column(Some(table), &node.column);
    if rc < 0 {
        return no("column", json!({ "table": table.name, "column": node.column }));
    }
    let rc = rc as usize;
    if table.columns[rc].kind == "words" {
        return no("readwords", json!({ "column": table.columns[rc].key }));
    }
    let known = table_keys(lookups, table);
    let mut keys: Vec<KeyNode> = node.keys.clone();
    let mut matching = "exact".to_string();
    let tail = if keys.len() > 1 { keys.last().cloned() } else { None };
    let is_match = matches!(&tail, Some(KeyNode::Str(v)) if MATCHES.contains(&js::lower(v).as_str()));
    let tail_str = matches!(tail, Some(KeyNode::Str(_)));
    let takes_match = match &known {
        Some(k) => keys.len() == k.len() + 1 && tail_str,
        None => is_match,
    };
    if takes_match {
        let Some(KeyNode::Str(v)) = &tail else { return no("match", json!({})) };
        if !is_match {
            return no("match", json!({ "word": v, "matches": MATCHES.join(", ") }));
        }
        matching = js::lower(v);
        keys.pop();
    }
    let fill_keys = json!({ "table": table.name, "keys": known.clone().unwrap_or_default().join(", ") });
    if let Some(k) = &known {
        if keys.len() < k.len() {
            return no("fewkeys", fill_keys);
        }
        if keys.len() > k.len() {
            return no("manykeys", fill_keys);
        }
    }
    if keys.len() > std::cmp::min(TABLE_KEYS, table.columns.len()) {
        let first: Vec<&str> = table.columns.iter().take(TABLE_KEYS).map(|c| c.key.as_str()).collect();
        return no("manykeys", json!({ "table": table.name, "keys": first.join(", ") }));
    }
    let mut cols: Vec<usize> = Vec::new();
    for i in 0..keys.len() {
        let name = match &known {
            Some(k) => k[i].clone(),
            None => table.columns[i].key.clone(),
        };
        let ci = find_column(Some(table), &name);
        if ci < 0 {
            // a key column that is not there cannot be read: the JavaScript would read `undefined.kind`
            return no("column", json!({ "table": table.name, "column": name }));
        }
        cols.push(ci as usize);
    }
    for (i, k) in keys.iter().enumerate() {
        let words = match k {
            KeyNode::Str(_) => true,
            KeyNode::Var(n) => is_word(n),
            KeyNode::Other => false,
        };
        if words != (table.columns[cols[i]].kind == "words") {
            return no(if words { "keynumber" } else { "keywords" }, json!({ "column": table.columns[cols[i]].key }));
        }
    }
    Ok(FormulaLookup { table: table.name.clone(), read: table.columns[rc].key.clone(), cols, keys, matching })
}

// ======================================================================================================== from and to text
/// `/^[-+]?(\d+([.,]\d*)?|[.,]\d+)(e[-+]?\d+)?$/i`
fn is_number_text(s: &str) -> bool {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    if matches!(b.get(i), Some('+' | '-')) {
        i += 1;
    }
    let d0 = i;
    while matches!(b.get(i), Some(c) if c.is_ascii_digit()) {
        i += 1;
    }
    if i > d0 {
        if matches!(b.get(i), Some('.' | ',')) {
            i += 1;
            while matches!(b.get(i), Some(c) if c.is_ascii_digit()) {
                i += 1;
            }
        }
    } else {
        if !matches!(b.get(i), Some('.' | ',')) {
            return false;
        }
        i += 1;
        let f0 = i;
        while matches!(b.get(i), Some(c) if c.is_ascii_digit()) {
            i += 1;
        }
        if i == f0 {
            return false;
        }
    }
    if matches!(b.get(i), Some('e' | 'E')) {
        let mut j = i + 1;
        if matches!(b.get(j), Some('+' | '-')) {
            j += 1;
        }
        let e0 = j;
        while matches!(b.get(j), Some(c) if c.is_ascii_digit()) {
            j += 1;
        }
        if j == e0 {
            return false;
        }
        i = j;
    }
    i == b.len()
}
fn norm(s: &str) -> String {
    js::lower(js::trim(s))
}
/// `point(c)`: a decimal comma ("48,3", "48,3 mm") read as the point: `c.replace(/^([-+]?\d+),(\d+)(?=\s*[a-z"']*$)/i, '$1.$2')`
fn point(c: &str) -> String {
    let b: Vec<char> = c.chars().collect();
    let mut i = 0;
    if matches!(b.first(), Some('+' | '-')) {
        i += 1;
    }
    let d0 = i;
    while matches!(b.get(i), Some(x) if x.is_ascii_digit()) {
        i += 1;
    }
    if i == d0 || b.get(i) != Some(&',') {
        return c.to_string();
    }
    let comma = i;
    i += 1;
    let f0 = i;
    while matches!(b.get(i), Some(x) if x.is_ascii_digit()) {
        i += 1;
    }
    if i == f0 {
        return c.to_string();
    }
    let mut j = i;
    while matches!(b.get(j), Some(x) if x.is_whitespace()) {
        j += 1;
    }
    while matches!(b.get(j), Some(x) if x.is_ascii_alphabetic() || *x == '"' || *x == '\'') {
        j += 1;
    }
    if j != b.len() {
        return c.to_string();
    }
    let mut out: String = b[..comma].iter().collect();
    out.push('.');
    out.extend(b[comma + 1..].iter());
    out
}
/// `pastedValue({ kind: 'length' | 'number' }, t, units)` for the two kinds a table cell has: `None` when it does not read
fn pasted_number(length: bool, t: &str, units: &str) -> Option<f64> {
    let n = if length {
        let v = crate::draw::units::parse_len(t, units);
        if v.is_nan() { None } else { Some(v) }
    } else if is_plain_number(t) {
        Some(js::str_num(&t.replace(',', ".")))
    } else {
        literal_of(t)
    };
    match n {
        Some(n) if n.is_finite() && n.abs() <= TABLE_VALUE => Some(n),
        _ => None,
    }
}
/// A size parameter, as far as the tables read it: key, label and kind.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeParam {
    pub key: String,
    pub label: Option<String>,
    pub kind: String,
}
/// `guessKind(key, cells, i, params, units)`: a column's kind from its name and cells
fn guess_kind(key: &str, cells: &[String], i: usize, params: &[SizeParam], units: &str) -> &'static str {
    let filled: Vec<&String> = cells.iter().filter(|c| !c.is_empty()).collect();
    let p = params.iter().find(|q| norm(&q.key) == norm(key) || q.label.as_ref().is_some_and(|l| !l.is_empty() && norm(l) == norm(key)));
    let lengths = filled.iter().all(|c| pasted_number(true, &point(c), units).is_some());
    if let Some(p) = p {
        if p.kind == "length" && lengths {
            return "length";
        }
    }
    let numbers = filled.iter().all(|c| is_number_text(c));
    if let Some(p) = p {
        if ["number", "integer", "angle", "yesno", "pen"].contains(&p.kind.as_str()) && numbers {
            return "number";
        }
    }
    if numbers {
        return if i > 0 && !filled.is_empty() { "length" } else { "number" };
    }
    if lengths { "length" } else { "words" }
}
/// `readCell(kind, cell, units)`: the cell, or `None` when it does not read (`{ bad: true }`)
fn read_cell(kind: &str, cell: &str, units: &str) -> Option<Cell> {
    if kind == "words" {
        return Some(Cell::Word(text(cell, TABLE_CELL)));
    }
    if cell.is_empty() {
        return Some(Cell::Null);
    }
    pasted_number(kind == "length", &point(cell), units).map(Cell::Num)
}
fn err(key: &str, fill: J) -> J {
    json!({ "key": key, "fill": fill })
}
/// `tableFromText(source, { units, params, name })`: `Ok(table)` or `Err(errors)` (`[{ key, fill }]` as JSON)
pub fn table_from_text(source: &str, units: &str, params: &[SizeParam], name: &str) -> Result<Table, Vec<J>> {
    let refuse = |key: &str, fill: J| Err(vec![err(key, fill)]);
    if js::len16(source) > CSV_BYTES {
        return refuse("fam.err.pastebig", json!({ "n": js::round(CSV_BYTES as f64 / 1024.0) }));
    }
    let (rows0, _) = parse_csv(source, if source.contains('\t') { Some('\t') } else { None });
    let rows: Vec<Vec<String>> = rows0.iter().map(|r| r.iter().map(|c| js::trim(c).to_string()).collect()).collect();
    if rows.is_empty() || !rows[0].iter().any(|c| !c.is_empty()) {
        return refuse("fam.err.pasteempty", json!({}));
    }
    let mut header = rows[0].clone();
    while header.last().is_some_and(String::is_empty) {
        header.pop();
    }
    if header.len() > TABLE_COLS {
        return refuse("fam.err.table.cols", json!({ "n": TABLE_COLS }));
    }
    let body = &rows[1..];
    if body.len() > TABLE_ROWS {
        return refuse("fam.err.table.rows", json!({ "n": TABLE_ROWS }));
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut names: Vec<String> = Vec::new();
    for h in &header {
        let key = text(h, TABLE_COL);
        if key.is_empty() || seen.contains(&js::lower(&key)) {
            return refuse("fam.err.table.header", json!({ "column": key }));
        }
        seen.insert(js::lower(&key));
        names.push(key);
    }
    let columns: Vec<Column> = names
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let cells: Vec<String> = body.iter().map(|r| r.get(i).cloned().unwrap_or_default()).collect();
            Column { key: key.clone(), kind: guess_kind(key, &cells, i, params, units).into() }
        })
        .collect();
    let mut out: Vec<Vec<Cell>> = Vec::new();
    let mut errors: Vec<J> = Vec::new();
    for (k, r) in body.iter().enumerate() {
        let mut row = Vec::new();
        for (i, c) in columns.iter().enumerate() {
            let raw = r.get(i).cloned().unwrap_or_default();
            match read_cell(&c.kind, &raw, units) {
                Some(v) => row.push(v),
                None => {
                    errors.push(err("fam.err.pastevalue", json!({ "line": k + 2, "column": c.key, "value": js::slice16(&raw, 40) })));
                    row.push(Cell::Null);
                }
            }
        }
        out.push(row);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Table { name: text(name, TABLE_NAME), columns, rows: out, keys: None })
}
/// `convertColumn(table, col, kind, units)`: a column read again as another kind (lengths are in the display unit, so 48.3 stays
/// 48.3 of it) → the new table, or `Err((key, fill))`
pub fn convert_column(table: &Table, col: &str, kind: &str, units: &str) -> Result<Table, (String, J)> {
    let i = find_column(Some(table), col);
    if i < 0 || !COLUMN_KINDS.contains(&kind) {
        return Err(("fam.err.table.nocolumn".into(), json!({ "column": col })));
    }
    let i = i as usize;
    let from = table.columns[i].kind.as_str();
    if from == kind {
        return Ok(table.clone());
    }
    let u = crate::draw::units::parse_len("1", units);
    let unit = if u == 0.0 || u.is_nan() { 1.0 } else { u };
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    for (k, r) in table.rows.iter().enumerate() {
        let v = r.get(i).cloned().unwrap_or(Cell::Null);
        let s = match &v {
            Cell::Null => String::new(),
            Cell::Num(n) if from == "length" => js::num_str(js::round(n / unit * 1e9) / 1e9),
            other => other.show(),
        };
        let Some(c) = read_cell(kind, &s, units) else {
            return Err((
                "fam.err.pastevalue".into(),
                json!({ "line": k + 2, "column": table.columns[i].key, "value": js::slice16(&s, 40) }),
            ));
        };
        let mut next = r.clone();
        if i < next.len() {
            next[i] = c;
        }
        rows.push(next);
    }
    let columns = table
        .columns
        .iter()
        .enumerate()
        .map(|(j, c)| if j == i { Column { key: c.key.clone(), kind: kind.into() } } else { c.clone() })
        .collect();
    Ok(Table { name: table.name.clone(), columns, rows, keys: None })
}
/// `/^-?\d+([.]\d+)?([eE][+-]?\d+)?( ?[a-z]+)?$/`
fn is_plain_number_unit(s: &str) -> bool {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    if b.first() == Some(&'-') {
        i += 1;
    }
    let d0 = i;
    while matches!(b.get(i), Some(c) if c.is_ascii_digit()) {
        i += 1;
    }
    if i == d0 {
        return false;
    }
    if b.get(i) == Some(&'.') {
        let mut j = i + 1;
        let f0 = j;
        while matches!(b.get(j), Some(c) if c.is_ascii_digit()) {
            j += 1;
        }
        if j > f0 {
            i = j;
        }
    }
    // the optional exponent and unit: try each way the regex could take them
    let rest: String = b[i..].iter().collect();
    let exp_ok = |r: &str| -> Vec<usize> {
        // the lengths (in chars) the optional exponent could take from the start of `r`
        let rc: Vec<char> = r.chars().collect();
        let mut out = vec![0];
        if matches!(rc.first(), Some('e' | 'E')) {
            let mut j = 1;
            if matches!(rc.get(j), Some('+' | '-')) {
                j += 1;
            }
            let e0 = j;
            while matches!(rc.get(j), Some(c) if c.is_ascii_digit()) {
                j += 1;
            }
            if j > e0 {
                out.push(j);
            }
        }
        out
    };
    let unit_ok = |r: &[char]| -> bool {
        if r.is_empty() {
            return true;
        }
        let mut j = 0;
        if r[0] == ' ' {
            j = 1;
        }
        j < r.len() && r[j..].iter().all(|c| c.is_ascii_lowercase())
    };
    let rc: Vec<char> = rest.chars().collect();
    exp_ok(&rest).iter().any(|n| unit_ok(&rc[*n..]))
}
/// `tableToCsv(table, { delimiter })`: lengths carry their unit, so the file reads the same whatever unit is shown when it is
/// opened; a cell a spreadsheet would run as a formula is kept as text; BOM + CRLF
pub fn table_to_csv(table: &Table, delimiter: &str) -> String {
    let cell = |s0: String| -> String {
        let mut s = s0;
        if s.starts_with(['=', '+', '-', '@', '\t', '\r']) && !is_plain_number_unit(&s) {
            s.insert(0, '\'');
        }
        if s.contains(['"', ',', ';', '\t', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    let mut lines = vec![table.columns.iter().map(|c| cell(c.key.clone())).collect::<Vec<_>>().join(delimiter)];
    for r in &table.rows {
        let row: Vec<String> = table
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let v = r.get(i).cloned().unwrap_or(Cell::Null);
                cell(match &v {
                    Cell::Null => String::new(),
                    Cell::Num(n) if c.kind == "length" => format!("{} mm", js::num_str(*n)),
                    other => other.show(),
                })
            })
            .collect();
        lines.push(row.join(delimiter));
    }
    format!("\u{feff}{}\r\n", lines.join("\r\n"))
}

// ======================================================================================================== types from a table
/// One made type: its name and the parameter values.
#[derive(Clone, Debug, PartialEq)]
pub struct MadeType {
    pub name: String,
    pub values: Map<String, J>,
}
/// `typesFromTable(fam, table, params)`: one type per row, named by the first column. A size parameter is filled from the column
/// of the same name (or label), else from the column that a lookup of this table keys it with. Where the first column repeats
/// (DN in two classes) the rows are named by the cells that pick the row. `lookups` are the family's parameter lookups with the
/// `param` each key drives.
pub fn types_from_table(lookups: &[LookupSpec], table: &Table, params: &[SizeParam]) -> Vec<MadeType> {
    let mut keyed: HashMap<String, String> = HashMap::new();
    for p in lookups {
        if same(&p.table, &table.name) {
            for k in &p.keys {
                keyed.entry(k.1.clone()).or_insert_with(|| k.0.clone());
            }
        }
    }
    let mut from: Vec<(&SizeParam, usize)> = Vec::new();
    for p in params {
        let mut i = table
            .columns
            .iter()
            .position(|c| same(&c.key, &p.key) || p.label.as_ref().is_some_and(|l| !l.is_empty() && same(&c.key, l)))
            .map_or(-1, |i| i as i64);
        if i < 0 {
            if let Some(col) = keyed.get(&p.key) {
                i = find_column(Some(table), col);
            }
        }
        if i >= 0 {
            from.push((p, i as usize));
        }
    }
    let first: Vec<String> = table
        .rows
        .iter()
        .map(|r| js::lower(&text(&r.first().map_or(String::new(), Cell::show), TABLE_NAME)))
        .filter(|s| !s.is_empty())
        .collect();
    let distinct: HashSet<&String> = first.iter().collect();
    let picks: Vec<usize> = if distinct.len() < first.len() {
        table_keys(lookups, table)
            .unwrap_or_default()
            .iter()
            .map(|k| find_column(Some(table), k))
            .filter(|i| *i >= 0)
            .map(|i| i as usize)
            .collect()
    } else {
        vec![]
    };
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for r in &table.rows {
        let idx: Vec<usize> = if picks.len() > 1 { picks.clone() } else { vec![0] };
        let name = text(&idx.iter().map(|i| r.get(*i).map_or(String::new(), Cell::show)).collect::<Vec<_>>().join(" "), TABLE_NAME);
        if name.is_empty() || seen.contains(&js::lower(&name)) {
            continue;
        }
        let mut values = Map::new();
        for (p, i) in &from {
            let v = r.get(*i).cloned().unwrap_or(Cell::Null);
            if v.blank() {
                continue;
            }
            if ["text", "material", "fill"].contains(&p.kind.as_str()) {
                values.insert(p.key.clone(), J::String(v.show()));
            } else {
                let n = match &v {
                    Cell::Num(n) => *n,
                    Cell::Word(s) => js::str_num(s),
                    Cell::Null => f64::NAN,
                };
                if n.is_finite() {
                    values.insert(p.key.clone(), jnum(n));
                }
            }
        }
        seen.insert(js::lower(&name));
        out.push(MadeType { name, values });
    }
    out
}
/// A row of the editor's table of sizes: a JSON object with at least `name` and `values`.
pub type SizeRow = Map<String, J>;
/// What `merge_types` makes.
#[derive(Clone, Debug)]
pub struct Merged {
    pub sizes: Vec<SizeRow>,
    pub added: usize,
    pub updated: usize,
    pub twice: Vec<String>,
}
fn values_of(z: &SizeRow) -> Map<String, J> {
    z.get("values").and_then(J::as_object).cloned().unwrap_or_default()
}
/// `mergeTypes(sizes, made, blank, { key, auto })`: the made types put into the editor's table of sizes: a type of the same name
/// is updated, none is removed. `auto(z)` says a type still has the name it was given by itself, `key(values)` what makes two
/// types the same: such a type with a row's values is that row's type and takes its name. A row that would still copy another
/// type is left out and listed in `twice`.
pub fn merge_types(
    sizes: &[SizeRow],
    made: &[MadeType],
    blank: &Map<String, J>,
    key: Option<&dyn Fn(&Map<String, J>) -> String>,
    auto: &dyn Fn(&SizeRow) -> bool,
) -> Merged {
    let mut out: Vec<SizeRow> = sizes.to_vec();
    for z in out.iter_mut() {
        let v = values_of(z);
        z.insert("values".into(), J::Object(v));
    }
    let mut taken: HashSet<usize> = HashSet::new();
    let mut twice = Vec::new();
    let (mut added, mut updated) = (0, 0);
    for m in made {
        let mut z: Option<usize> = out.iter().position(|x| truthy(x.get("name")) && same(&sval(x.get("name")), &m.name));
        let mut values: Map<String, J> = match z {
            Some(i) => values_of(&out[i]),
            None => blank.clone(),
        };
        for (k, v) in &m.values {
            values.insert(k.clone(), v.clone());
        }
        if let (None, Some(key)) = (z, key) {
            let kv = key(&values);
            z = (0..out.len()).find(|&i| {
                !taken.contains(&i)
                    && auto(&out[i])
                    && !made.iter().any(|y| same(&y.name, &sval(out[i].get("name"))))
                    && key(&values_of(&out[i])) == kv
            });
        }
        if let Some(key) = key {
            let kv = key(&values);
            if (0..out.len()).any(|i| Some(i) != z && key(&values_of(&out[i])) == kv) {
                twice.push(m.name.clone());
                continue;
            }
        }
        match z {
            Some(i) => {
                let mut v = values_of(&out[i]);
                for (k, x) in &m.values {
                    v.insert(k.clone(), x.clone());
                }
                out[i].insert("name".into(), J::String(m.name.clone()));
                out[i].insert("values".into(), J::Object(v));
                updated += 1;
                taken.insert(i);
            }
            None => {
                let mut r = Map::new();
                r.insert("guid".into(), J::Null);
                r.insert("name".into(), J::String(m.name.clone()));
                r.insert("values".into(), J::Object(values));
                r.insert("count".into(), json!(0));
                r.insert("was".into(), J::Null);
                out.push(r);
                added += 1;
                taken.insert(out.len() - 1);
            }
        }
    }
    Merged { sizes: out, added, updated, twice }
}
