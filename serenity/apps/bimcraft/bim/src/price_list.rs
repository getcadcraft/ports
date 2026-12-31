//! price-list.js (BimCraft 0.17.0, MW.440): a spreadsheet price list (XLSX, or CSV with comma, semicolon or tab, decimal comma or point) to the
//! price rows of cost5d.js. Nothing here knows a language: the heading and unit words are data (price-list-words.js, copied below).
//!
//! `sniff_delimiter`, `parse_delimited` (quotes, doubled quotes, newlines in quotes), `decimal_of` (the decimal mark of a column, read from its
//! cells), `parse_number`, `guess_columns` (the role of each column: article text unit price chapter waste keywords), `heading_key`, `build_rows`
//! (price rows, rows without a price counted as skipped, invalid rows with a code), `remember_mapping` / `recall_mapping` (a mapping kept in a
//! store such as localStorage) and `unit_of` follow the JavaScript. Cells are text, as a CSV gives them.
//!
//! One difference from the JavaScript: `UNITS[k]` of the JavaScript also finds the properties every object has (`constructor`, `valueof`), so
//! a unit column holding "constructor" is accepted there; here only the nine units of cost5d.js are.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use regex::Regex;
use serde_json::{Map, Value as J};

use crate::cost5d::{clean_price_row, units};
use crate::family_recipe::fold;
use crate::js;
use crate::jsv::{self, jnum, jobj, jstr};

pub const ROLES: [&str; 7] = ["article", "text", "unit", "price", "chapter", "waste", "keywords"];
pub const LIMIT_ROWS: usize = 5000;
pub const LIMIT_COLS: usize = 200;
/// The key a remembered mapping is kept under.
pub const STORE_KEY: &str = "bimcraft.pricelist.maps";

/// `HEADINGS`: the words each role is looked for by (price-list-words.js, copied by a script).
pub const HEADINGS: [(&str, &[&str]); 7] = [
    (
        "article",
        &[
            "article",
            "art",
            "artnr",
            "artikelnummer",
            "artikelnr",
            "item no",
            "item number",
            "code",
            "ref",
            "reference",
            "sku",
            "pos",
            "position",
            "nr",
            "no",
            "numero",
            "codigo",
            "codice",
            "articulo",
            "artikel",
            "referencia",
            "referentie",
        ],
    ),
    (
        "text",
        &[
            "description",
            "text",
            "name",
            "designation",
            "bezeichnung",
            "beschreibung",
            "langtext",
            "kurztext",
            "libelle",
            "descripcion",
            "descrizione",
            "omschrijving",
            "descricao",
            "denominacion",
            "concepto",
            "nom",
            "item",
        ],
    ),
    ("unit", &["unit", "uom", "einheit", "me", "unite", "unidad", "unita", "eenheid", "unidade", "um", "ud"]),
    (
        "price",
        &[
            "price",
            "unit price",
            "rate",
            "cost",
            "preis",
            "einheitspreis",
            "ep",
            "prix",
            "prix unitaire",
            "pu",
            "precio",
            "precio unitario",
            "prezzo",
            "prijs",
            "eenheidsprijs",
            "preco",
            "preco unitario",
            "betrag",
        ],
    ),
    (
        "chapter",
        &[
            "chapter",
            "section",
            "group",
            "category",
            "trade",
            "kapitel",
            "gewerk",
            "titel",
            "chapitre",
            "lot",
            "capitulo",
            "capitolo",
            "hoofdstuk",
            "categoria",
            "grupo",
            "abschnitt",
            "rubrique",
        ],
    ),
    (
        "waste",
        &[
            "waste",
            "allowance",
            "verschnitt",
            "zuschlag",
            "verlust",
            "chute",
            "perte",
            "merma",
            "desperdicio",
            "sfrido",
            "snijverlies",
            "afval",
            "desperdicio",
        ],
    ),
    (
        "keywords",
        &[
            "keywords",
            "keyword",
            "match",
            "material",
            "materials",
            "schlagworte",
            "stichworte",
            "mots cles",
            "palabras clave",
            "parole chiave",
            "trefwoorden",
            "palavras chave",
        ],
    ),
];

/// `UNIT_WORDS`: the spellings of each unit (price-list-words.js, copied by a script).
pub const UNIT_WORDS: [(&str, &[&str]); 9] = [
    ("m3", &["m3", "cbm", "cum", "mc", "m3.", "kubikmeter", "metre cube", "metro cubico"]),
    ("m2", &["m2", "sqm", "qm", "mq", "m2.", "quadratmeter", "metre carre", "metro cuadrado", "metro quadrato"]),
    ("m", &["m", "lm", "lfm", "ml", "mtr", "meter", "metre", "metro", "laufmeter"]),
    ("kg", &["kg", "kilo", "kilogramm", "kilogram"]),
    (
        "item",
        &[
            "ea", "each", "pc", "pcs", "piece", "pieces", "st", "stk", "stck", "stuck", "stuk", "stuks", "u", "ud", "unit", "units", "nr",
            "no", "pz", "pza", "un", "item", "items", "pce", "piece",
        ],
    ),
    ("cy", &["cy", "yd3", "cuyd"]),
    ("cf", &["cf", "ft3", "cuft"]),
    ("sf", &["sf", "ft2", "sqft", "sqf"]),
    ("lf", &["lf", "ft", "lft", "linft"]),
];

/// A store such as localStorage.
pub trait Store {
    fn get_item(&self, key: &str) -> Option<String>;
    fn set_item(&mut self, key: &str, value: &str);
}

/// `parseDelimited(src, delim)`: rows of cells (at most 200 a row; stops past 5050 rows). `delim` None = sniffed.
pub fn parse_delimited(src: &str, delim: Option<char>) -> Vec<Vec<String>> {
    let s = src.strip_prefix('\u{feff}').unwrap_or(src);
    let d = delim.unwrap_or_else(|| sniff_delimiter(s));
    let chars: Vec<char> = s.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    let mut i = 0;
    let blank = |r: &[String]| r.iter().any(|x| !js::trim(x).is_empty());
    while let Some(&c) = chars.get(i) {
        if q {
            if c == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cur.push('"');
                    i += 1;
                } else {
                    q = false;
                }
            } else {
                cur.push(c);
            }
            i += 1;
            continue;
        }
        if c == '"' && cur.is_empty() {
            q = true;
        } else if c == d {
            row.push(std::mem::take(&mut cur));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut cur));
            if blank(&row) {
                rows.push(row.iter().take(LIMIT_COLS).cloned().collect());
            }
            row = Vec::new();
            if rows.len() > LIMIT_ROWS + 50 {
                break;
            }
        } else {
            cur.push(c);
        }
        i += 1;
    }
    row.push(cur);
    if blank(&row) {
        rows.push(row.iter().take(LIMIT_COLS).cloned().collect());
    }
    rows
}

/// `sniffDelimiter(text)`: the delimiter that splits the first lines into the same number of cells (more than one) most consistently.
pub fn sniff_delimiter(text: &str) -> char {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = t.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).filter(|l| !js::trim(l).is_empty()).take(12).collect();
    let mut best = ',';
    let mut best_score = -1.0f64;
    for d in [';', '\t', ','] {
        let counts: Vec<usize> = lines
            .iter()
            .map(|l| {
                let (mut n, mut q) = (0usize, false);
                for c in l.chars() {
                    if c == '"' {
                        q = !q;
                    } else if !q && c == d {
                        n += 1;
                    }
                }
                n
            })
            .collect();
        let first = counts.first().copied().unwrap_or(0);
        if first == 0 {
            continue;
        }
        let score = (counts.iter().filter(|n| **n == first).count() * 100 + first) as f64;
        if score > best_score {
            best = d;
            best_score = score;
        }
    }
    best
}

/// `clean(s)`: only the digits, `.`, `,`, `-` and `+` of a cell.
fn clean(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+')).collect()
}

/// `decimalOf(cells)`: the decimal mark of a column, read from its cells ("1,25" and "1.250,00" → ','; "1.25" → '.').
pub fn decimal_of(cells: &[String]) -> char {
    let (mut comma, mut point) = (0.0f64, 0.0f64);
    for c in cells {
        let t = clean(c);
        if !t.bytes().any(|b| b.is_ascii_digit()) {
            continue;
        }
        let lc = t.rfind(',');
        let lp = t.rfind('.');
        if let (Some(a), Some(b)) = (lc, lp) {
            if a > b {
                comma += 2.0;
            } else {
                point += 2.0;
            }
            continue;
        }
        if let Some(l) = lc {
            let after = t.len() - l - 1;
            if after != 3 || t.find(',') != Some(l) {
                comma += if after == 3 { 0.0 } else { 2.0 };
            } else {
                comma += 0.1;
            }
        }
        if let Some(l) = lp {
            let after = t.len() - l - 1;
            if after != 3 || t.find('.') != Some(l) {
                point += if after == 3 { 0.0 } else { 2.0 };
            } else {
                point += 0.1;
            }
        }
    }
    if comma > point && comma >= 1.0 { ',' } else { '.' }
}

/// `parseNumber(text, dec)`: currency signs and spaces ignored; the other mark is a thousands mark. NaN when it is no number.
pub fn parse_number(text: &str, dec: char) -> f64 {
    let mut t = clean(text);
    if !t.bytes().any(|b| b.is_ascii_digit()) {
        return f64::NAN;
    }
    let other = if dec == ',' { '.' } else { ',' };
    t = t.chars().filter(|c| *c != other).collect();
    if dec == ',' {
        t = t.replacen(',', ".", 1);
    }
    if t.matches('.').count() > 1 {
        return f64::NAN;
    }
    let n = js::str_num(&t);
    if n.is_finite() { n } else { f64::NAN }
}

// ------------------------------------------------------------------------------------------------ the column guess

fn words_of(role: &str) -> &'static [&'static str] {
    HEADINGS.iter().find(|(k, _)| *k == role).map_or(&[], |(_, w)| w)
}

/// `headScore(cell, role)`: 3 when the folded heading is one of the role's words, 2 when it holds one as a whole word, else 0.
pub fn head_score(cell: &str, role: &str) -> u8 {
    let f = fold(cell);
    if f.is_empty() {
        return 0;
    }
    let mut best = 0;
    let padded = format!(" {f} ");
    for w in words_of(role) {
        if f == *w {
            return 3;
        }
        if w.len() > 2 && padded.contains(&format!(" {w} ")) {
            best = 2;
        }
    }
    best
}

/// JavaScript white space, as a character class body.
const WS: &str = r"\t\n\x0b\x0c\r \u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000\ufeff";

/// `isNumeric(c)`: a number with a currency sign or a percent sign about it.
pub fn is_numeric(c: &str) -> bool {
    if !parse_number(c, '.').is_finite() {
        return false;
    }
    match Regex::new(&format!(r"^[{WS}\p{{Sc}}]*[-+]?[0-9.,{WS}]+[{WS}\p{{Sc}}%]*$")) {
        Ok(r) => r.is_match(c),
        Err(_) => false,
    }
}

/// `looksLikeHeader(rows)`: a first row of words that name roles, or words above numbers.
pub fn looks_like_header(rows: &[Vec<String>]) -> bool {
    let empty: Vec<String> = Vec::new();
    let r = rows.first().unwrap_or(&empty);
    if r.iter().any(|c| ROLES.iter().any(|role| head_score(c, role) >= 2)) {
        return true;
    }
    let next = rows.get(1).unwrap_or(&empty);
    !r.is_empty() && !r.iter().any(|c| is_numeric(c) && !js::trim(c).is_empty()) && next.iter().any(|c| is_numeric(c))
}

/// What `guessColumns` finds: `roles` (a role or '' for each column), `first` (the index of the first data row), `header`, `width`.
#[derive(Clone, Debug, PartialEq)]
pub struct Guess {
    pub roles: Vec<String>,
    pub first: usize,
    pub header: bool,
    pub width: usize,
}

impl Guess {
    pub fn to_json(&self) -> J {
        jobj(vec![
            ("roles", J::Array(self.roles.iter().map(|r| jstr(r)).collect())),
            ("first", jnum(self.first as f64)),
            ("header", J::Bool(self.header)),
            ("width", jnum(self.width as f64)),
        ])
    }
}

/// `guessColumns(rows)`: the role of each column, from the headings, then from what is in the columns.
pub fn guess_columns(rows: &[Vec<String>]) -> Guess {
    let width = rows.iter().take(50).map(Vec::len).max().unwrap_or(0);
    let header = !rows.is_empty() && looks_like_header(rows);
    let first = usize::from(header);
    let mut roles: Vec<String> = vec![String::new(); width];
    let mut used: Vec<&str> = Vec::new();
    if header {
        let mut cand: Vec<(u8, usize, usize)> = Vec::new();
        for c in 0..width {
            for (ri, role) in ROLES.iter().enumerate() {
                let s = head_score(rows[0].get(c).map_or("", String::as_str), role);
                if s > 0 {
                    cand.push((s, c, ri));
                }
            }
        }
        cand.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (_, c, ri) in cand {
            let role = ROLES[ri];
            if roles[c].is_empty() && !used.contains(&role) {
                roles[c] = role.to_string();
                used.push(role);
            }
        }
    }
    // what the headings did not settle, from the content
    let body: Vec<&Vec<String>> = rows.iter().skip(first).take(60).collect();
    let col = |c: usize| -> Vec<String> {
        body.iter().map(|r| js::trim(r.get(c).map_or("", String::as_str)).to_string()).filter(|x| !x.is_empty()).collect()
    };
    let free = |roles: &[String]| -> Vec<usize> { (0..width).filter(|c| roles[*c].is_empty()).collect() };
    if !used.contains(&"price") {
        let cands: Vec<usize> = free(&roles)
            .into_iter()
            .filter(|c| {
                let v = col(*c);
                if v.len() < 2 {
                    return false;
                }
                let dec = decimal_of(&v);
                v.iter().filter(|x| is_numeric(x)).count() as f64 >= v.len() as f64 * 0.8
                    && v.iter().filter(|x| ends_with_decimals(&clean_dot(x), dec)).count() as f64 >= v.len() as f64 * 0.5
            })
            .collect();
        if let Some(c) = cands.last() {
            roles[*c] = "price".into();
            used.push("price");
        }
    }
    if !used.contains(&"unit") {
        let known: Vec<usize> = free(&roles)
            .into_iter()
            .filter(|c| {
                let v = col(*c);
                v.len() >= 2 && v.iter().filter(|x| !unit_of(x).is_empty()).count() as f64 >= v.len() as f64 * 0.8
            })
            .collect();
        let repeated: Vec<usize> = free(&roles)
            .into_iter()
            .filter(|c| {
                let v = col(*c);
                if v.len() < 4 || v.iter().any(|x| is_numeric(x)) {
                    return false;
                }
                let distinct: std::collections::HashSet<String> = v.iter().map(|x| fold(x)).collect();
                v.iter().all(|x| js::len16(x) <= 6) && distinct.len() as f64 <= v.len() as f64 / 2.0
            })
            .collect();
        let cands = if known.is_empty() { repeated } else { known };
        if let Some(c) = cands.first() {
            roles[*c] = "unit".into();
            used.push("unit");
        }
    }
    if !used.contains(&"text") {
        let (mut best, mut bc) = (-1.0f64, -1i64);
        for c in free(&roles) {
            let v = col(c);
            if v.len() < 2 || v.iter().filter(|x| is_numeric(x)).count() as f64 > v.len() as f64 / 2.0 {
                continue;
            }
            let avg = v.iter().map(|x| js::len16(x) as f64).sum::<f64>() / v.len() as f64;
            if avg > best {
                best = avg;
                bc = c as i64;
            }
        }
        if bc >= 0 {
            roles[bc as usize] = "text".into();
            used.push("text");
        }
    }
    if !used.contains(&"article") {
        let cands: Vec<usize> = free(&roles)
            .into_iter()
            .filter(|c| {
                let v = col(*c);
                let distinct: std::collections::HashSet<&String> = v.iter().collect();
                v.len() >= 2 && distinct.len() == v.len() && v.iter().all(|x| js::len16(x) <= 24)
            })
            .collect();
        if let Some(c) = cands.first() {
            roles[*c] = "article".into();
            used.push("article");
        }
    }
    Guess { roles, first, header, width }
}

/// `x.replace(/[^\d.,]/g, '')`.
fn clean_dot(x: &str) -> String {
    x.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect()
}
/// `new RegExp('\\d\\' + dec + '\\d{2}$').test(s)`: the text ends in a digit, the mark and two digits.
fn ends_with_decimals(s: &str, dec: char) -> bool {
    let b: Vec<char> = s.chars().collect();
    let n = b.len();
    n >= 4 && b[n - 1].is_ascii_digit() && b[n - 2].is_ascii_digit() && b[n - 3] == dec && b[n - 4].is_ascii_digit()
}

/// `headingKey(rows, first)`: the set of headings (sorted, folded): the mapping is remembered under it.
pub fn heading_key(rows: &[Vec<String>], first: usize) -> String {
    if first == 0 {
        return String::new();
    }
    let mut v: Vec<String> = rows.get(first - 1).map(|r| r.iter().map(|c| fold(c)).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    v.join("|")
}

/// `JSON.stringify` of an object: the integer-like keys first, as JavaScript writes them.
fn stringify_ordered(m: &Map<String, J>) -> String {
    let mut o = Map::new();
    for k in jsv::js_keys(m) {
        if let Some(v) = m.get(k) {
            o.insert(k.clone(), v.clone());
        }
    }
    jsv::stringify(&J::Object(o))
}

/// `rememberMapping(store, key, map)`: keep a mapping `{ roles, first }` under a heading key (50 at most; the oldest goes).
pub fn remember_mapping(store: Option<&mut dyn Store>, key: &str, roles: &[String], first: usize) {
    let Some(store) = store else {
        return;
    };
    if key.is_empty() {
        return;
    }
    let text = store.get_item(STORE_KEY).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
    let Some(J::Object(mut all)) = jsv::parse(&text) else {
        return;
    };
    all.insert(key.to_string(), jobj(vec![("roles", J::Array(roles.iter().map(|r| jstr(r)).collect())), ("first", jnum(first as f64))]));
    let first_key = jsv::js_keys(&all).first().map(|k| (*k).clone());
    if all.len() > 50 {
        if let Some(k) = first_key {
            all.shift_remove(&k);
        }
    }
    store.set_item(STORE_KEY, &stringify_ordered(&all));
}

/// `recallMapping(store, key, width)`: the mapping kept under a heading key, when it fits a list `width` columns wide: `(roles, first)`.
pub fn recall_mapping(store: Option<&dyn Store>, key: &str, width: usize) -> Option<(Vec<String>, usize)> {
    let store = store?;
    if key.is_empty() {
        return None;
    }
    let text = store.get_item(STORE_KEY).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
    let all = jsv::parse(&text)?;
    let m = jsv::get(&all, key)?;
    let J::Array(roles) = jsv::get(m, "roles")? else {
        return None;
    };
    if roles.len() != width {
        return None;
    }
    let mut out = Vec::new();
    for r in roles {
        match r {
            J::String(s) if s.is_empty() || ROLES.contains(&s.as_str()) => out.push(s.clone()),
            _ => return None,
        }
    }
    let f = jsv::num(jsv::get(m, "first"));
    let f = if f.is_nan() || f == 0.0 { 0.0 } else { f };
    Some((out, js::max(0.0, js::min(f, 1000.0)) as usize))
}

// ------------------------------------------------------------------------------------------------ rows

fn unit_map() -> HashMap<String, &'static str> {
    let mut m: HashMap<String, &'static str> = HashMap::new();
    for (u, words) in UNIT_WORDS {
        for w in words {
            let k = fold(w).replace(' ', "");
            m.entry(k).or_insert(u);
        }
    }
    m
}

/// `unitOf(text)`: the unit of cost5d.js a spelling stands for ('' when it is none).
pub fn unit_of(text: &str) -> String {
    let k = fold(&text.replace('\u{b3}', "3").replace('\u{b2}', "2")).replace(' ', "");
    if let Some(u) = unit_map().get(&k) {
        return (*u).to_string();
    }
    if units(&k).is_some() { k } else { String::new() }
}

fn slug(s: &str) -> String {
    js::slice16(&fold(s).replace(' ', "-"), 60)
}

/// `buildRows(rows, { roles, first })`: `(rows, skipped, invalid)`: the price rows, the count of rows without a price, and `{ line, code }`
/// for each row that has a price but cannot be used.
pub fn build_rows(rows: &[Vec<String>], roles: &[String], first: usize) -> (Vec<J>, usize, Vec<J>) {
    let at = |r: &str| roles.iter().position(|x| x == r);
    let cell_of = |row: &[String], r: &str| -> String {
        at(r).map_or(String::new(), |i| js::trim(row.get(i).map_or("", String::as_str)).to_string())
    };
    let body: Vec<&Vec<String>> = rows.iter().skip(first).take(LIMIT_ROWS).collect();
    let mut out: Vec<J> = Vec::new();
    let mut invalid: Vec<J> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut skipped = 0usize;
    let col_cells = |r: &str| -> Vec<String> {
        match at(r) {
            Some(i) => body.iter().map(|row| row.get(i).cloned().unwrap_or_default()).collect(),
            None => Vec::new(),
        }
    };
    let dec = decimal_of(&col_cells("price"));
    let waste_dec = if at("waste").is_some() { decimal_of(&col_cells("waste")) } else { '.' };
    for (i, row) in body.iter().enumerate() {
        let line = first + i + 1;
        let price = parse_number(&cell_of(row, "price"), dec);
        if !(price > 0.0) {
            if row.iter().any(|c| !js::trim(c).is_empty()) {
                skipped += 1;
            }
            continue;
        }
        let text = cell_of(row, "text");
        let article = cell_of(row, "article");
        let kw = cell_of(row, "keywords");
        let match_: Vec<String> = if kw.is_empty() {
            vec![if text.is_empty() { article.clone() } else { text.clone() }]
        } else {
            kw.split(['|', ';', ',']).map(String::from).collect()
        }
        .into_iter()
        .map(|x| js::trim(&x).to_string())
        .filter(|x| !x.is_empty())
        .collect();
        let unit = unit_of(&cell_of(row, "unit"));
        if unit.is_empty() {
            invalid.push(jobj(vec![("line", jnum(line as f64)), ("code", jstr("unit"))]));
            continue;
        }
        let s = slug(if article.is_empty() { &text } else { &article });
        let base = if s.is_empty() { "item".to_string() } else { s };
        let mut id = base.clone();
        let mut n = 2;
        while seen.contains(&id) {
            id = format!("{}-{}", js::slice16(&base, 56), n);
            n += 1;
        }
        let waste_text = cell_of(row, "waste");
        let w = if waste_text.is_empty() { 0.0 } else { parse_number(&waste_text, waste_dec) };
        let raw = jobj(vec![
            ("id", jstr(&id)),
            ("match", J::Array(match_.iter().map(|m| jstr(m)).collect())),
            ("unit", jstr(&unit)),
            ("mat", jnum(price)),
            ("lab", jnum(0.0)),
            ("waste", if w.is_finite() { jnum(w / 100.0) } else { jstr("NaN") }),
            ("name", jstr(&text)),
            ("chapter", jstr(&cell_of(row, "chapter"))),
            ("source", jstr("price list")),
        ]);
        let (row_out, errors) = clean_price_row(&raw);
        match row_out {
            Some(r) => {
                seen.push(id);
                out.push(r.to_json());
            }
            None => invalid.push(jobj(vec![("line", jnum(line as f64)), ("code", jstr(errors.first().map_or("", String::as_str)))])),
        }
    }
    (out, skipped, invalid)
}
