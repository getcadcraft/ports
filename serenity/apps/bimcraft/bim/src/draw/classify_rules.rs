//! classify/classify.js (0.10 BK.94): classification codes on elements and types, host-free. The three systems ([`SYSTEMS`]), [`system_of`],
//! [`code_looks_right`], [`effective`], the code-list packs ([`read_pack`], [`pack_from_csv`], [`pack_to_csv`], [`PackIndex`]) and the default
//! codes by class ([`read_defaults`], [`default_for`]). `cleanCode` / `cleanTitle` and `SYSTEM_IDS` are in type_pack_read.rs.
//!
//! The regular expressions of the JavaScript are written out as matchers here (the crate takes no regex library).

use serde_json::{Map, Value as J, json};

use crate::draw::type_pack::text as strip_text;
use crate::draw::type_pack_read::{SYSTEM_IDS, clean_code, clean_title};
use crate::js::{slice16, trim};
use crate::jsv::{get, js_keys, sval, truthy};

/// One classification system.
#[derive(Clone, Copy, Debug)]
pub struct System {
    pub id: &'static str,
    pub name: &'static str,
    pub ifc_name: &'static str,
    pub publisher: &'static str,
    pub url: &'static str,
    pub bundled: bool,
    pub licence: &'static str,
    pub example: &'static str,
}
/// `SYSTEMS`
pub const SYSTEMS: [System; 3] = [
    System {
        id: "uniclass",
        name: "Uniclass",
        ifc_name: "Uniclass 2015",
        publisher: "NBS",
        url: "https://uniclass.thenbs.com/",
        bundled: true,
        licence: "CC BY-ND 4.0",
        example: "EF_25_10",
    },
    System {
        id: "omniclass",
        name: "OmniClass",
        ifc_name: "OmniClass",
        publisher: "Construction Specifications Institute (CSI)",
        url: "https://www.csiresources.org/standards/omniclass",
        bundled: false,
        licence: "All rights reserved; a license from the publisher is needed to pass the tables on",
        example: "21-02 20 10",
    },
    System {
        id: "uniformat",
        name: "UniFormat",
        ifc_name: "UniFormat",
        publisher: "Construction Specifications Institute (CSI) and Construction Specifications Canada (CSC)",
        url: "https://www.csiresources.org/standards/uniformat",
        bundled: false,
        licence: "All rights reserved; a license from the publisher is needed to pass the table on",
        example: "B2010",
    },
];
/// `systemById(id)`
pub fn system_by_id(id: &str) -> Option<&'static System> {
    SYSTEMS.iter().find(|s| s.id == id)
}

/// `systemOf(name)`: the system a classification's name in a file means ('Uniclass 2015' → 'uniclass'), else None.
pub fn system_of(name: &str) -> Option<&'static str> {
    let n: String = name.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect();
    if n.is_empty() {
        None
    } else if n.contains("uniclass") {
        Some("uniclass")
    } else if n.contains("omniclass") || n.starts_with("occs") {
        Some("omniclass")
    } else if n.contains("uniformat") {
        Some("uniformat")
    } else {
        None
    }
}

fn digits(c: &[char], i: usize, n: usize) -> bool {
    i + n <= c.len() && c[i..i + n].iter().all(char::is_ascii_digit)
}
/// `new RegExp(system.pattern).test(code)` for the three patterns
fn pattern_matches(system: &str, code: &str) -> bool {
    let c: Vec<char> = code.chars().collect();
    match system {
        // ^[A-Z][A-Za-z](_\d{2}){0,4}$
        "uniclass" => {
            if c.len() < 2 || !c[0].is_ascii_uppercase() || !c[1].is_ascii_alphabetic() {
                return false;
            }
            let rest = &c[2..];
            rest.len().is_multiple_of(3)
                && rest.len() / 3 <= 4
                && rest.chunks(3).all(|g| g[0] == '_' && g[1].is_ascii_digit() && g[2].is_ascii_digit())
        }
        // ^\d{2}-\d{2}( \d{2}){1,5}$
        "omniclass" => {
            if !(digits(&c, 0, 2) && c.get(2) == Some(&'-') && digits(&c, 3, 2)) {
                return false;
            }
            let rest = &c[5..];
            rest.len().is_multiple_of(3)
                && (3..=15).contains(&rest.len())
                && rest.chunks(3).all(|g| g[0] == ' ' && g[1].is_ascii_digit() && g[2].is_ascii_digit())
        }
        // ^[A-Z](\d{2}|\d{4}|\d{4}[.\d]{0,6})?$
        "uniformat" => {
            if c.is_empty() || !c[0].is_ascii_uppercase() {
                return false;
            }
            let rest = &c[1..];
            match rest.len() {
                0 | 2 => rest.iter().all(char::is_ascii_digit),
                n if n >= 4 => {
                    rest[..4].iter().all(char::is_ascii_digit) && n - 4 <= 6 && rest[4..].iter().all(|x| *x == '.' || x.is_ascii_digit())
                }
                _ => false,
            }
        }
        _ => true,
    }
}
/// `codeLooksRight(system, code)`: a soft check for a hint (a code is never refused for its shape)
pub fn code_looks_right(system: &str, code: &str) -> bool {
    match system_by_id(system) {
        Some(_) if !code.is_empty() => pattern_matches(system, code),
        _ => true,
    }
}

/// One code with its title.
#[derive(Clone, Debug, PartialEq)]
pub struct Coded {
    pub code: String,
    pub title: String,
}
/// One effective code: where it comes from (`element` | `type` | `default`).
#[derive(Clone, Debug, PartialEq)]
pub struct Effective {
    pub code: String,
    pub title: String,
    pub from: &'static str,
}
/// `{ [system]: { code, title } }` in the order the keys were added
pub type ByCode = Vec<(String, Coded)>;
fn find<'a>(m: &'a ByCode, k: &str) -> Option<&'a Coded> {
    m.iter().find(|(s, _)| s == k).map(|(_, v)| v)
}
/// `effective(own, type, fallback)`: the element's own code wins, then its type's, then the default.
pub fn effective(own: &ByCode, ty: &ByCode, fallback: &ByCode) -> Vec<(String, Effective)> {
    let mut keys: Vec<&str> = Vec::new();
    for m in [fallback, ty, own] {
        for (k, _) in m {
            if !keys.contains(&k.as_str()) {
                keys.push(k);
            }
        }
    }
    let mut out = Vec::new();
    for sys in keys {
        let pick = [("element", find(own, sys)), ("type", find(ty, sys)), ("default", find(fallback, sys))]
            .into_iter()
            .find_map(|(f, c)| c.filter(|c| !c.code.is_empty()).map(|c| (f, c)));
        if let Some((from, c)) = pick {
            out.push((sys.to_string(), Effective { code: c.code.clone(), title: c.title.clone(), from }));
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ packs
pub const PACK_FORMAT: &str = "cadcraft-classification-pack";
pub const PACK_ROWS: usize = 60000;
pub const PACK_BYTES: usize = 6 * 1024 * 1024;

fn is_js_ws(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}
/// `/<\s*\/?\s*[a-z!]/i.test(s)`
fn markup(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    for (i, ch) in c.iter().enumerate() {
        if *ch != '<' {
            continue;
        }
        let mut j = i + 1;
        while j < c.len() && is_js_ws(c[j]) {
            j += 1;
        }
        if c.get(j) == Some(&'/') {
            j += 1;
            while j < c.len() && is_js_ws(c[j]) {
                j += 1;
            }
        }
        if c.get(j).is_some_and(|x| x.is_ascii_alphabetic() || *x == '!') {
            return true;
        }
    }
    false
}
/// `slug(s)`
fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    slice16(&out, 60)
}
fn strip(v: Option<&J>, n: usize) -> String {
    strip_text(&sval(v), n)
}

/// What `readPack` / `packFromCsv` give.
#[derive(Clone, Debug)]
pub struct PackRead {
    pub ok: bool,
    pub pack: Option<J>,
    pub error: Option<&'static str>,
    pub code: Option<String>,
    pub columns: Option<(usize, usize, bool)>,
    pub skipped: Option<usize>,
}
impl PackRead {
    fn fail(error: &'static str) -> PackRead {
        PackRead { ok: false, pack: None, error: Some(error), code: None, columns: None, skipped: None }
    }
    pub fn to_json(&self) -> J {
        let mut o = Map::new();
        o.insert("ok".into(), J::Bool(self.ok));
        if let Some(p) = &self.pack {
            o.insert("pack".into(), p.clone());
        }
        if let Some(e) = self.error {
            o.insert("error".into(), json!(e));
        }
        if let Some(c) = &self.code {
            o.insert("code".into(), json!(c));
        }
        if let Some((c, t, h)) = self.columns {
            o.insert("columns".into(), json!({ "code": c, "title": t, "header": h }));
        }
        if let Some(s) = self.skipped {
            o.insert("skipped".into(), json!(s));
        }
        J::Object(o)
    }
}
/// `readPack(text)`
pub fn read_pack_text(input: &str) -> PackRead {
    if crate::js::len16(input) > PACK_BYTES {
        return PackRead::fail("big");
    }
    match serde_json::from_str::<J>(input.strip_prefix('\u{feff}').unwrap_or(input)) {
        Ok(j) => read_pack(&j),
        Err(_) => PackRead::fail("json"),
    }
}
/// `readPack(object)`: checked and cleaned (at most 60 000 rows, no markup, no duplicate codes)
pub fn read_pack(j: &J) -> PackRead {
    if !j.is_object() || get(j, "format").and_then(J::as_str) != Some(PACK_FORMAT) || get(j, "version").and_then(J::as_f64) != Some(1.0) {
        return PackRead::fail("format");
    }
    let Some(system) = get(j, "system").and_then(J::as_str).filter(|s| SYSTEM_IDS.contains(s)) else { return PackRead::fail("system") };
    let Some(list) = get(j, "rows").and_then(J::as_array) else { return PackRead::fail("rows") };
    if list.len() > PACK_ROWS {
        return PackRead::fail("many");
    }
    let src = get(j, "source").filter(|s| s.is_object() || s.is_array());
    let mut source = Map::new();
    for k in ["name", "url", "api", "licence", "licence_name", "licence_url", "published", "fetched", "changes", "newer"] {
        let v = src.and_then(|s| get(s, k));
        if v.is_some_and(|v| !v.is_null() && v.as_str() != Some("")) {
            source.insert(k.into(), json!(strip(v, 400)));
        }
    }
    let has = |k: &str| source.get(k).and_then(J::as_str).is_some_and(|s| !s.is_empty());
    if !has("name") && !has("url") {
        return PackRead::fail("source"); // a pack says where its table comes from
    }
    let mut rows: Vec<J> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for r in list {
        let Some(a) = r.as_array().filter(|a| a.len() >= 2) else { return PackRead::fail("row") };
        let code = clean_code(a.first());
        let title = clean_title(a.get(1));
        if code.is_empty() || markup(&code) || markup(&title) {
            return PackRead::fail("row");
        }
        if seen.contains(&code) {
            let mut p = PackRead::fail("twice");
            p.code = Some(code);
            return p;
        }
        seen.push(code.clone());
        rows.push(json!([code, title]));
    }
    if rows.is_empty() {
        return PackRead::fail("rows");
    }
    let nm = strip(get(j, "name"), 160);
    let name = if nm.is_empty() { system_by_id(system).map_or("", |s| s.name).to_string() } else { nm };
    let idv = if truthy(get(j, "id")) { sval(get(j, "id")) } else { name.clone() };
    let id = slug(&idv);
    let mut pack = Map::new();
    pack.insert("format".into(), json!(PACK_FORMAT));
    pack.insert("version".into(), json!(1));
    pack.insert("system".into(), json!(system));
    pack.insert("id".into(), json!(if id.is_empty() { "pack".to_string() } else { id }));
    pack.insert("name".into(), json!(name));
    pack.insert("edition".into(), json!(strip(get(j, "edition"), 80)));
    pack.insert("publisher".into(), json!(strip(get(j, "publisher"), 160)));
    if truthy(get(j, "table")) {
        pack.insert("table".into(), json!(strip(get(j, "table"), 20)));
    }
    pack.insert("source".into(), J::Object(source));
    if truthy(get(j, "attribution")) {
        pack.insert("attribution".into(), json!(strip(get(j, "attribution"), 400)));
    }
    pack.insert("redistributable".into(), json!(get(j, "redistributable") == Some(&J::Bool(true))));
    pack.insert("verified".into(), json!(get(j, "verified") == Some(&J::Bool(true))));
    pack.insert("rows".into(), J::Array(rows));
    PackRead { ok: true, pack: Some(J::Object(pack)), error: None, code: None, columns: None, skipped: None }
}

/// `csvRows(text)`: RFC 4180 rows; a quoted cell may hold commas, quotes ("") and line breaks. Separator: comma, semicolon or tab (the one the first line uses most).
pub fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let s = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first: &str = s.split(['\r', '\n']).next().unwrap_or("");
    let count = |ch: char| first.matches(ch).count();
    let sep = if count('\t') > count(',') && count('\t') >= count(';') {
        '\t'
    } else if count(';') > count(',') {
        ';'
    } else {
        ','
    };
    let c: Vec<char> = s.chars().collect();
    let blank = |r: &Vec<String>| r.iter().all(|x| trim(x).is_empty());
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut q = false;
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if q {
            if ch == '"' {
                if c.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    q = false;
                }
            } else {
                cell.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == '"' && cell.is_empty() {
            q = true;
        } else if ch == sep {
            row.push(std::mem::take(&mut cell));
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && c.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut cell));
            if !blank(&row) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            cell.push(ch);
        }
        i += 1;
    }
    row.push(cell);
    if !blank(&row) {
        rows.push(row);
    }
    rows
}
fn code_head(x: &str) -> bool {
    let l = trim(x).to_lowercase();
    matches!(
        l.as_str(),
        "code"
            | "number"
            | "no"
            | "no."
            | "identifier"
            | "id"
            | "item reference"
            | "itemreference"
            | "classification code"
            | "classificationcode"
            | "omniclass number"
            | "omniclassnumber"
            | "uniformat code"
            | "uniformatcode"
    )
}
fn title_head(x: &str) -> bool {
    let l = trim(x).to_lowercase();
    if matches!(l.as_str(), "title" | "name" | "description" | "omniclass title" | "omniclasstitle" | "uniformat title" | "uniformattitle")
    {
        return true;
    }
    l.strip_prefix("level ").and_then(|r| r.strip_suffix(" title")).is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
}
/// `unguard(s)`: a leading ' put before = + - @ comes off
fn unguard(s: &str) -> &str {
    let mut it = s.chars();
    match (it.next(), it.next()) {
        (Some('\''), Some('=' | '+' | '-' | '@')) => &s[1..],
        _ => s,
    }
}
/// `packFromCsv(text, { system, name, edition, source, licence })`: an office's own table
pub fn pack_from_csv(text: &str, system: &str, name: &str, edition: &str, source: &str, licence: &str) -> PackRead {
    let Some(sys) = system_by_id(system) else { return PackRead::fail("system") };
    if crate::js::len16(text) > PACK_BYTES {
        return PackRead::fail("big");
    }
    let all = csv_rows(text);
    if all.is_empty() {
        return PackRead::fail("rows");
    }
    // a header within the first 12 rows (published tables often open with a title and a date)
    let mut head: Option<usize> = None;
    let (mut ci, mut ti) = (0usize, 1usize);
    for (i, r) in all.iter().enumerate().take(12) {
        if head.is_some() {
            break;
        }
        let c = r.iter().position(|x| code_head(x));
        let t = r.iter().enumerate().position(|(k, x)| Some(k) != c && title_head(x));
        if let (Some(c), Some(t)) = (c, t) {
            head = Some(i);
            ci = c;
            ti = t;
        }
    }
    let mut rows: Vec<J> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut skipped = 0usize;
    let start = head.map_or(0, |h| h + 1);
    for r in all.iter().skip(start) {
        let cell = |k: usize| r.get(k).map(|x| trim(x).to_string()).unwrap_or_default();
        let code = clean_code(Some(&json!(unguard(&cell(ci)))));
        let title = clean_title(Some(&json!(unguard(&cell(ti)))));
        if code.is_empty() || seen.contains(&code) || markup(&code) || markup(&title) {
            skipped += 1;
            continue;
        }
        seen.push(code.clone());
        rows.push(json!([code, title]));
        if rows.len() > PACK_ROWS {
            return PackRead::fail("many");
        }
    }
    if rows.is_empty() {
        return PackRead::fail("rows");
    }
    let nm = strip_text(name, 160);
    let sl = slug(name);
    let src = strip_text(source, 200);
    let lic = strip_text(licence, 200);
    let r = read_pack(&json!({
        "format": PACK_FORMAT, "version": 1, "system": system,
        "id": format!("own-{}-{}", system, if sl.is_empty() { "table".to_string() } else { sl }),
        "name": if nm.is_empty() { format!("{} (your table)", sys.name) } else { nm },
        "edition": edition, "publisher": sys.publisher,
        "source": { "name": if src.is_empty() { "Your own file".to_string() } else { src }, "licence": if lic.is_empty() { "Your own license from the publisher".to_string() } else { lic } },
        "redistributable": false, "verified": false, "rows": rows,
    }));
    if r.ok { PackRead { columns: Some((ci, ti, head.is_some())), skipped: Some(skipped), ..r } } else { r }
}
/// `packToCsv(pack)`: code,title rows (BOM, CRLF; a cell that looks like a formula gets a leading ')
pub fn pack_to_csv(pack: &J) -> String {
    let cell = |v: &J| {
        let mut s = sval(Some(v));
        if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
            s.insert(0, '\'');
        }
        if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    let mut lines = vec!["Code,Title".to_string()];
    for r in get(pack, "rows").and_then(J::as_array).into_iter().flatten() {
        let cells: Vec<String> = r.as_array().map(|a| a.iter().map(&cell).collect()).unwrap_or_default();
        lines.push(cells.join(","));
    }
    format!("\u{feff}{}\r\n", lines.join("\r\n"))
}

/// One row of a pack index.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexRow {
    pub code: String,
    pub title: String,
    pub pack: String,
}
/// `packIndex(packs)`: codes looked up across the loaded packs (several packs of one system are read as one list; the first pack that has a code names it).
#[derive(Default)]
pub struct PackIndex {
    systems: Vec<(String, Vec<IndexRow>)>,
}
impl PackIndex {
    pub fn new(packs: &[J]) -> PackIndex {
        let mut ix = PackIndex::default();
        for p in packs {
            let Some(rows) = get(p, "rows").and_then(J::as_array) else { continue };
            let sys = sval(get(p, "system"));
            let pos = match ix.systems.iter().position(|(s, _)| *s == sys) {
                Some(i) => i,
                None => {
                    ix.systems.push((sys, Vec::new()));
                    ix.systems.len() - 1
                }
            };
            let id = sval(get(p, "id"));
            for r in rows {
                let (code, title) = (sval(r.get(0)), sval(r.get(1)));
                let k = code.to_lowercase();
                if !ix.systems[pos].1.iter().any(|x| x.code.to_lowercase() == k) {
                    ix.systems[pos].1.push(IndexRow { code, title, pack: id.clone() });
                }
            }
        }
        ix
    }
    fn list(&self, system: &str) -> Option<&Vec<IndexRow>> {
        self.systems.iter().find(|(s, _)| s == system).map(|(_, l)| l)
    }
    pub fn has(&self, system: &str) -> bool {
        self.list(system).is_some()
    }
    pub fn count(&self, system: &str) -> usize {
        self.list(system).map_or(0, Vec::len)
    }
    pub fn find(&self, system: &str, code: &str) -> Option<&IndexRow> {
        let k = trim(code).to_lowercase();
        self.list(system)?.iter().find(|r| r.code.to_lowercase() == k)
    }
    pub fn search(&self, system: &str, text: &str, limit: usize) -> Vec<IndexRow> {
        let q = trim(text).to_lowercase();
        let Some(list) = self.list(system) else { return Vec::new() };
        if q.is_empty() {
            return Vec::new();
        }
        let words: Vec<&str> = q.split(is_js_ws).filter(|w| !w.is_empty()).collect();
        let (mut starts, mut rest) = (Vec::new(), Vec::new());
        for r in list {
            let c = r.code.to_lowercase();
            if c.starts_with(&q) {
                starts.push(r.clone());
            } else {
                let hay = format!("{} {}", c, r.title.to_lowercase());
                if words.iter().all(|w| hay.contains(w)) {
                    rest.push(r.clone());
                }
            }
            if starts.len() >= limit {
                break;
            }
        }
        starts.extend(rest);
        starts.truncate(limit);
        starts
    }
}

// ------------------------------------------------------------------------------------------------ default codes by class
pub const DEFAULTS_FORMAT: &str = "cadcraft-classification-defaults";
/// `/^Ifc[A-Za-z]+(\.[A-Z_]+)?$/.test(k)`
pub fn class_key(k: &str) -> bool {
    let Some(r) = k.strip_prefix("Ifc") else { return false };
    let (name, pre) = match r.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (r, None),
    };
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphabetic())
        && pre.is_none_or(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_uppercase() || c == '_'))
}
/// `readDefaults(j)`: the cleaned defaults record, or None
pub fn read_defaults(j: &J) -> Option<J> {
    if !j.is_object() || get(j, "format").and_then(J::as_str) != Some(DEFAULTS_FORMAT) || get(j, "version").and_then(J::as_f64) != Some(1.0)
    {
        return None;
    }
    let system = get(j, "system").and_then(J::as_str).filter(|s| SYSTEM_IDS.contains(s))?;
    let cl = get(j, "classes").filter(|c| c.is_object() || c.is_array())?;
    let mut classes = Map::new();
    if let J::Object(m) = cl {
        for k in js_keys(m) {
            let code = clean_code(m.get(k));
            if class_key(k) && !code.is_empty() {
                classes.insert(k.clone(), json!(code));
            }
        }
    }
    Some(
        json!({ "format": DEFAULTS_FORMAT, "version": 1, "system": system, "pack": strip(get(j, "pack"), 60), "verified": get(j, "verified") == Some(&J::Bool(true)), "note": strip(get(j, "note"), 400), "classes": classes }),
    )
}
/// `defaultFor(defaults, cls, predefined)`: 'IfcSlab' + 'ROOF' → the code for 'IfcSlab.ROOF', else for 'IfcSlab' (a StandardCase reads as its class), else None.
pub fn default_for(defaults: &J, cls: &str, predefined: &str) -> Option<String> {
    let classes = get(defaults, "classes")?;
    let c = cls.strip_suffix("StandardCase").or_else(|| cls.strip_suffix("ElementedCase")).unwrap_or(cls);
    let pick = |k: &str| get(classes, k).filter(|v| truthy(Some(v))).map(|v| sval(Some(v)));
    pick(&format!("{}.{}", c, predefined.to_uppercase())).or_else(|| pick(c))
}
