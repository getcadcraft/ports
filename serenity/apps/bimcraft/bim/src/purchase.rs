//! purchase.js (BimCraft 0.17.0, SU.1813 / MW.1044): purchase data on a placed product and the purchase list (a bill of
//! materials with prices). No DOM. The data is the person's: a supplier, part number, unit price, currency, lead time, a
//! link to the product page, the date of the quote and one placement's order. It lives on the element as the property set
//! `CadCraft_Purchase` (every value text) and on a Library object as source attributes `CC-PURCHASE-*`.
//!
//! `clean_purchase`, `is_empty`, `purchase_rows`, `read_purchase`, `to_source_attrs`, `from_source_attrs`, `parse_price`,
//! `parse_lead_days`, `add_days`, `line_matches` and `purchase_list` (the list, its money per currency and its order status).
//! Records are `serde_json` values read the way the JavaScript reads them; the dates are calendar dates in UTC as V8 reads them
//! (a month 1 to 12 and a day 1 to 31 of any month; the day carries over).

use std::cmp::Ordering;

use serde_json::{Map, Value as J};

use crate::js::{self, locale_cmp_plain, num_str, str_num, to_fixed};
use crate::jsv::{self, jnum, jobj, jstr, sval};

pub const PURCHASE_PSET: &str = "CadCraft_Purchase";
pub const ATTR_PREFIX: &str = "CC-PURCHASE-";

/// field, pset property name, IFC type, max length (the order of `PURCHASE_FIELDS`).
pub const PURCHASE_FIELDS: [(&str, &str, &str, usize); 12] = [
    ("supplier", "Supplier", "IFCLABEL", 120),
    ("partNo", "PartNumber", "IFCLABEL", 80),
    ("price", "UnitPrice", "IFCLABEL", 24),
    ("currency", "Currency", "IFCLABEL", 3),
    ("leadDays", "LeadTimeDays", "IFCLABEL", 6),
    ("link", "ProductLink", "IFCTEXT", 500),
    ("quoted", "QuoteDate", "IFCLABEL", 10),
    ("note", "Note", "IFCTEXT", 300),
    ("orderNo", "OrderNumber", "IFCLABEL", 60),
    ("ordered", "OrderDate", "IFCLABEL", 10),
    ("due", "DueDate", "IFCLABEL", 10),
    ("received", "ReceivedDate", "IFCLABEL", 10),
];
/// The order fields of one placement: not part of the product, so never kept with a Library object.
pub const ORDER_FIELDS: [&str; 4] = ["orderNo", "ordered", "due", "received"];

fn is_order_field(k: &str) -> bool {
    ORDER_FIELDS.contains(&k)
}

/// One error of `clean_purchase`: the field and the i18n key.
#[derive(Clone, Debug, PartialEq)]
pub struct PurchaseError {
    pub field: String,
    pub key: String,
}

fn cmp16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `/^\d{4}-\d{2}-\d{2}$/` with V8's reading of the date: (year, month, day) when `Date.parse(v + 'T00:00:00Z')` is a number.
fn date_parts(v: &str) -> Option<(i64, i64, i64)> {
    let b = v.as_bytes();
    if b.len() != 10 || b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    let digits = |s: &[u8]| -> Option<i64> {
        if s.iter().all(u8::is_ascii_digit) {
            let mut n = 0i64;
            for c in s {
                n = n * 10 + i64::from(c - b'0');
            }
            Some(n)
        } else {
            None
        }
    };
    let y = digits(b.get(0..4)?)?;
    let m = digits(b.get(5..7)?)?;
    let d = digits(b.get(8..10)?)?;
    if (1..=12).contains(&m) && (1..=31).contains(&d) { Some((y, m, d)) } else { None }
}

/// Days from 1970-01-01 to the 1st of a month (proleptic Gregorian).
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
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `isDate`: `/^\d{4}-\d{2}-\d{2}$/` and a date V8 can read.
pub fn is_date(v: &str) -> bool {
    date_parts(v).is_some()
}

/// `addDays(date, n)`: 'YYYY-MM-DD' plus whole calendar days (the number is cut to a whole number as `setUTCDate` does) →
/// 'YYYY-MM-DD'. None where the JavaScript throws (an unreadable date, a result outside what a Date holds, a number that is not finite); a year past 9999 is written as `toISOString` does, cut to ten characters.
pub fn add_days(date: &str, n: f64) -> Option<String> {
    let (y, m, d) = date_parts(date)?;
    if !n.is_finite() || n.abs() > 1e9 {
        return None;
    }
    let day = (d as f64 + n).trunc() as i64;
    let days = days_from_civil(y, m, 1) + day - 1;
    // a date outside the range a JavaScript Date holds (±100,000,000 days) is an Invalid Date: `toISOString` throws
    if days.abs() > 100_000_000 {
        return None;
    }
    let (yy, mm, dd) = civil_from_days(days);
    if (0..=9999).contains(&yy) {
        Some(format!("{yy:04}-{mm:02}-{dd:02}"))
    } else {
        // an expanded year ("+010000-01-01T…"): the first ten characters
        let s = format!("{}{:06}-{mm:02}-{dd:02}", if yy < 0 { '-' } else { '+' }, yy.abs());
        Some(s.chars().take(10).collect())
    }
}

/// `text(s, n)`: `String(s ?? '')` with control characters as spaces, trimmed, cut to n UTF-16 units.
fn text(v: Option<&J>, n: usize) -> String {
    let s: String = sval(v).chars().map(|c| if (c as u32) <= 0x1f || c as u32 == 0x7f { ' ' } else { c }).collect();
    js::slice16(js::trim(&s), n)
}

/// A price as typed: "1 234,50", "1,234.50", "$1234.5", "1234" → 1234.5 (two decimals) | None.
pub fn parse_price(s: &str) -> Option<f64> {
    let mut v: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')).collect();
    if v.is_empty() || v == "-" {
        return None;
    }
    let last_dot = v.rfind('.');
    let last_comma = v.rfind(',');
    let commas = v.matches(',').count();
    let dots = v.matches('.').count();
    if let (Some(d), Some(c)) = (last_dot, last_comma) {
        v = if d > c { v.replace(',', "") } else { v.replace('.', "").replacen(',', ".", 1) };
    } else if last_comma.is_some() {
        let tail = v.rsplit(',').next().unwrap_or("");
        let one_or_two = !tail.is_empty() && tail.len() <= 2 && tail.chars().all(|c| c.is_ascii_digit());
        v = if one_or_two && commas == 1 { v.replacen(',', ".", 1) } else { v.replace(',', "") };
    } else if dots > 1 {
        // `/\.(?=.*\.)/g`: every point that has another after it
        let last = last_dot.unwrap_or(0);
        v = v.char_indices().filter(|(i, c)| *c != '.' || *i == last).map(|(_, c)| c).collect();
    }
    let n = str_num(&v);
    if n.is_finite() && (0.0..1e12).contains(&n) { Some(js::round(n * 100.0) / 100.0) } else { None }
}

/// A lead time as typed: "14", "14 days", "2 weeks", "3 wk", "1 month" → whole days | None.
pub fn parse_lead_days(s: &str) -> Option<f64> {
    let t = js::trim(s);
    let b = t.as_bytes();
    let mut i = 0;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let mut j = i;
    if matches!(b.get(j), Some(b'.' | b',')) && b.get(j + 1).is_some_and(u8::is_ascii_digit) {
        j += 1;
        while b.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
        }
    }
    let num_text = t.get(..j)?.replace(',', ".");
    let unit = js::trim_start(t.get(j..)?).to_ascii_lowercase();
    // `to_ascii_lowercase` leaves non-ASCII letters alone, as the non-unicode `i` flag does
    let u = if unit.is_empty() { "d" } else { unit.as_str() };
    if !["d", "day", "days", "w", "wk", "wks", "week", "weeks", "m", "mo", "month", "months"].contains(&u) {
        return None;
    }
    let n = str_num(&num_text);
    let days = if u.starts_with('w') {
        n * 7.0
    } else if u.starts_with('m') {
        n * 30.0
    } else {
        n
    };
    if days.is_finite() && (0.0..=3650.0).contains(&days) { Some(js::round(days)) } else { None }
}

fn is_http_link(v: &str) -> bool {
    // `/^https?:\/\/[^\s<>"]+$/i`
    let low = v.to_ascii_lowercase();
    let rest = match low.strip_prefix("https://").or_else(|| low.strip_prefix("http://")) {
        Some(r) => r,
        None => return false,
    };
    !rest.is_empty() && !rest.chars().any(|c| js_is_ws(c) || matches!(c, '<' | '>' | '"'))
}

fn js_is_ws(c: char) -> bool {
    cc_cad::js::is_ws(c)
}

/// `cleanPurchase(raw)` → (purchase, errors). The purchase holds only the fields that have a value.
pub fn clean_purchase(raw: &J) -> (Map<String, J>, Vec<PurchaseError>) {
    let mut out = Map::new();
    let mut errors = Vec::new();
    let r = if raw.is_object() { Some(raw) } else { None };
    for (k, _, _, max) in PURCHASE_FIELDS {
        let extra = if matches!(k, "price" | "leadDays" | "currency" | "quoted" | "ordered" | "due" | "received") { 20 } else { 0 };
        let v = text(r.and_then(|o| jsv::get(o, k)), max + extra);
        if v.is_empty() {
            continue;
        }
        let mut bad = |key: &str| errors.push(PurchaseError { field: k.to_string(), key: key.to_string() });
        match k {
            "price" => match parse_price(&v) {
                None => bad("purchase.err.price"),
                Some(n) => {
                    out.insert("price".into(), jstr(&to_fixed(n, 2)));
                }
            },
            "leadDays" => match parse_lead_days(&v) {
                None => bad("purchase.err.lead"),
                Some(n) => {
                    out.insert("leadDays".into(), jstr(&num_str(n)));
                }
            },
            "currency" => {
                if v.chars().count() == 3 && v.chars().all(|c| c.is_ascii_alphabetic()) {
                    out.insert("currency".into(), jstr(&v.to_ascii_uppercase()));
                } else {
                    bad("purchase.err.currency");
                }
            }
            "link" => {
                if is_http_link(&v) {
                    out.insert("link".into(), jstr(&v));
                } else {
                    bad("purchase.err.link");
                }
            }
            "quoted" => {
                if is_date(&v) {
                    out.insert("quoted".into(), jstr(&v));
                } else {
                    bad("purchase.err.date");
                }
            }
            "ordered" | "due" | "received" => {
                if is_date(&v) {
                    out.insert(k.to_string(), jstr(&v));
                } else {
                    bad(&format!("purchase.err.{k}"));
                }
            }
            _ => {
                out.insert(k.to_string(), jstr(&v));
            }
        }
    }
    let s = |m: &Map<String, J>, k: &str| m.get(k).and_then(J::as_str).map(str::to_string);
    if let (Some(o), Some(d)) = (s(&out, "ordered"), s(&out, "due")) {
        if cmp16(&d, &o) == Ordering::Less {
            errors.push(PurchaseError { field: "due".into(), key: "purchase.err.dueorder".into() });
            out.shift_remove("due");
        }
    }
    (out, errors)
}

/// `cleanPurchase(raw)` as the JavaScript's `{ purchase, errors }`.
pub fn clean_purchase_json(raw: &J) -> J {
    let (p, e) = clean_purchase(raw);
    jobj(vec![
        ("purchase", J::Object(p)),
        ("errors", J::Array(e.iter().map(|x| jobj(vec![("field", jstr(&x.field)), ("key", jstr(&x.key))])).collect())),
    ])
}

/// `isEmpty(p)`: no purchase, or none of the fields has a value.
pub fn is_empty(p: &J) -> bool {
    !p.is_object() || !PURCHASE_FIELDS.iter().any(|(k, ..)| jsv::truthy(jsv::get(p, k)))
}

/// `purchaseRows(p)`: pset rows [name, type, text], every field (empty text clears it).
pub fn purchase_rows(p: &J) -> Vec<[String; 3]> {
    PURCHASE_FIELDS
        .iter()
        .map(|(k, name, ty, _)| {
            let v = jsv::get(p, k);
            [(*name).to_string(), (*ty).to_string(), if jsv::truthy(v) { sval(v) } else { String::new() }]
        })
        .collect()
}

/// `readPurchase(props)`: props = { Name: value } of the CadCraft_Purchase set → the cleaned purchase, or None.
pub fn read_purchase(props: &J) -> Option<Map<String, J>> {
    if !jsv::truthy(Some(props)) {
        return None;
    }
    let mut raw = Map::new();
    for (k, name, _, _) in PURCHASE_FIELDS {
        if let Some(v) = jsv::get(props, name) {
            if !v.is_null() && v.as_str() != Some("") {
                raw.insert(k.to_string(), v.clone());
            }
        }
    }
    let (p, _) = clean_purchase(&J::Object(raw));
    if is_empty(&J::Object(p.clone())) { None } else { Some(p) }
}

/// `toSourceAttrs(p)`: { 'CC-PURCHASE-…': text } of the product fields (not the order's).
pub fn to_source_attrs(p: &J) -> Map<String, J> {
    let mut out = Map::new();
    for (k, name, _, _) in PURCHASE_FIELDS {
        if is_order_field(k) {
            continue;
        }
        let v = jsv::get(p, k);
        if jsv::truthy(v) {
            out.insert(format!("{ATTR_PREFIX}{}", name.to_uppercase()), jstr(&sval(v)));
        }
    }
    out
}

/// What a maker's file calls these things (IFC property names, COBie columns, spreadsheet headings).
fn aliases(k: &str) -> &'static [&'static str] {
    match k {
        "supplier" => &["supplier", "vendor", "distributor", "seller", "manufacturer.supplier", "cobie.supplier"],
        "partNo" => &[
            "partnumber",
            "partno",
            "articlenumber",
            "articleno",
            "article",
            "ordercode",
            "ordernumber",
            "catalognumber",
            "catalog number",
            "sku",
            "productcode",
            "modelreference",
            "itemnumber.supplier",
        ],
        "price" => &["unitprice", "price", "listprice", "cost", "unitcost", "replacementcost"],
        "currency" => &["currency", "pricecurrency"],
        "leadDays" => &["leadtimedays", "leadtime", "deliverytime", "delivery"],
        "link" => &["productlink", "producturl", "url", "link", "website", "productpage", "datasheeturl"],
        "quoted" => &["quotedate", "pricedate"],
        _ => &[],
    }
}

/// `squash(k)`: lower case, the `cc-purchase-` prefix off, and spaces, `_ . - : /` removed.
fn squash(k: &str) -> String {
    let low = js::lower(k);
    let low = low.strip_prefix("cc-purchase-").unwrap_or(&low).to_string();
    low.chars().filter(|c| !(js_is_ws(*c) || matches!(c, '_' | '.' | '-' | ':' | '/'))).collect()
}

/// `fromSourceAttrs(attrs)`: our own keys first, then the names a maker's file uses for the same things. What does not read
/// cleanly from a maker's file is left out, never guessed.
pub fn from_source_attrs(attrs: &J) -> Option<Map<String, J>> {
    let m = attrs.as_object()?;
    let keys = jsv::js_keys(m);
    let mut ours: Map<String, J> = Map::new();
    let mut theirs: Map<String, J> = Map::new();
    let by_name = |k: &str| m.get(k);
    let nonempty = |v: Option<&J>| v.is_some_and(|x| x.as_str() != Some(""));
    for (k, name, _, _) in PURCHASE_FIELDS {
        if is_order_field(k) {
            continue;
        }
        let v = by_name(&format!("{ATTR_PREFIX}{}", name.to_uppercase()));
        if nonempty(v) {
            if let Some(x) = v {
                ours.insert(k.to_string(), x.clone());
            }
        }
    }
    let mut sq: Vec<(String, &J)> = Vec::new();
    for k in keys {
        if !k.starts_with(ATTR_PREFIX) && !k.starts_with("CC-") {
            // `k.replace(/^.*\./, '')`: what follows the last point
            let tail = k.rsplit_once('.').map_or(k.as_str(), |x| x.1);
            let s = squash(tail);
            if !sq.iter().any(|(q, _)| *q == s) {
                if let Some(v) = m.get(k) {
                    sq.push((s, v));
                }
            }
        }
    }
    for (k, ..) in PURCHASE_FIELDS {
        if is_order_field(k) || jsv::truthy(ours.get(k)) {
            continue;
        }
        for a in aliases(k) {
            let want = squash(a);
            let hit = sq.iter().find(|(q, _)| *q == want).map(|x| x.1);
            if nonempty(hit) {
                if let Some(v) = hit {
                    theirs.insert(k.to_string(), v.clone());
                }
                break;
            }
        }
    }
    // a maker's price with its currency sign in it: "EUR 120", "€120"
    if jsv::truthy(theirs.get("price")) && !jsv::truthy(ours.get("currency")) && !jsv::truthy(theirs.get("currency")) {
        let p = sval(theirs.get("price"));
        let code = three_capitals(&p).or_else(|| {
            if p.contains('€') {
                Some("EUR".to_string())
            } else if p.contains('£') {
                Some("GBP".to_string())
            } else {
                None
            }
        });
        if let Some(c) = code {
            theirs.insert("currency".into(), jstr(&c));
        }
    }
    let mut merged = theirs;
    for (k, v) in ours {
        merged.insert(k, v);
    }
    let mut ok = Map::new();
    for (k, v) in merged {
        let mut one = Map::new();
        one.insert(k.clone(), v.clone());
        if clean_purchase(&J::Object(one)).1.is_empty() {
            ok.insert(k, v);
        }
    }
    let (p, _) = clean_purchase(&J::Object(ok));
    if is_empty(&J::Object(p.clone())) { None } else { Some(p) }
}

/// `/\b([A-Z]{3})\b/.exec(s)[1]`: the first run of exactly three capitals set off by non-word characters.
fn three_capitals(s: &str) -> Option<String> {
    let cs: Vec<char> = s.chars().collect();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut i = 0;
    while i + 3 <= cs.len() {
        let w = cs.get(i..i + 3)?;
        let before = i == 0 || cs.get(i - 1).is_none_or(|c| !word(*c));
        let after = cs.get(i + 3).is_none_or(|c| !word(*c));
        if before && after && w.iter().all(char::is_ascii_uppercase) {
            return Some(w.iter().collect());
        }
        i += 1;
    }
    None
}

// ---------------------------------------------------------------------------------------------- the purchase list

/// One line of the purchase list.
#[derive(Clone, Debug)]
pub struct Line {
    pub name: String,
    pub maker: String,
    pub model: String,
    pub purchase: J,
    pub qty: f64,
    pub ids: Vec<J>,
    pub parts: Vec<(f64, J)>,
    pub no_order: bool,
    pub ordered_qty: f64,
    pub received_qty: f64,
    pub due: String,
    pub orders: Vec<String>,
    pub order_date: String,
    pub state: String,
    pub late: bool,
    pub total: Option<f64>,
}

impl Line {
    pub fn to_json(&self) -> J {
        jobj(vec![
            ("name", jstr(&self.name)),
            ("maker", jstr(&self.maker)),
            ("model", jstr(&self.model)),
            ("purchase", self.purchase.clone()),
            ("qty", jnum(self.qty)),
            ("ids", J::Array(self.ids.clone())),
            ("parts", J::Array(self.parts.iter().map(|(q, p)| jobj(vec![("q", jnum(*q)), ("p", p.clone())])).collect())),
            ("noOrder", J::Bool(self.no_order)),
            ("orderedQty", jnum(self.ordered_qty)),
            ("receivedQty", jnum(self.received_qty)),
            ("due", jstr(&self.due)),
            ("orders", J::Array(self.orders.iter().map(|s| jstr(s)).collect())),
            ("orderDate", jstr(&self.order_date)),
            ("state", jstr(&self.state)),
            ("late", J::Bool(self.late)),
            ("total", self.total.map_or(J::Null, jnum)),
        ])
    }
}

/// `lineMatches(L, show)`: does a line belong under the "show" choice (all | toorder | onorder | late | received)?
pub fn line_matches(l: &Line, show: &str) -> bool {
    match show {
        "" | "all" => true,
        "late" => l.late,
        "toorder" => l.ordered_qty < l.qty,
        "received" => l.received_qty > 0.0,
        "onorder" => l.ordered_qty > l.received_qty,
        _ => true,
    }
}

fn r2(n: f64) -> f64 {
    js::round(n * 100.0) / 100.0
}

fn qty_of(e: &J) -> f64 {
    let q = jsv::num(jsv::get(e, "quantity"));
    if q > 0.0 { q } else { 1.0 }
}

/// A per-currency sum: insertion order kept, as a `Map` does.
#[derive(Default)]
struct Sums(Vec<(String, f64)>);

impl Sums {
    fn add(&mut self, c: &str, v: f64) {
        // `(m.get(c) || 0) + v`: a missing, zero or NaN entry counts as 0
        let cur = self.0.iter().find(|(k, _)| k == c).map(|x| x.1).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
        let n = r2(cur + v);
        match self.0.iter_mut().find(|(k, _)| k == c) {
            Some(slot) => slot.1 = n,
            None => self.0.push((c.to_string(), n)),
        }
    }
    fn get(&self, c: &str) -> f64 {
        self.0.iter().find(|(k, _)| k == c).map_or(f64::NAN, |x| x.1)
    }
    fn to_json(&self) -> J {
        let mut m = Map::new();
        for (k, v) in &self.0 {
            m.insert(k.clone(), jnum(*v));
        }
        J::Object(m)
    }
}

/// The result of `purchaseList`.
#[derive(Clone, Debug)]
pub struct PurchaseList {
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total: Vec<String>,
    pub ids: Vec<Vec<J>>,
    pub lines: Vec<Line>,
    pub currencies: Vec<String>,
    pub totals: J,
    pub lead: Option<f64>,
    pub missing: usize,
    pub status: J,
    pub late: usize,
}

impl PurchaseList {
    pub fn to_json(&self) -> J {
        let strs = |v: &[String]| J::Array(v.iter().map(|s| jstr(s)).collect());
        jobj(vec![
            ("head", strs(&self.head)),
            ("rows", J::Array(self.rows.iter().map(|r| strs(r)).collect())),
            ("total", strs(&self.total)),
            ("ids", J::Array(self.ids.iter().map(|v| J::Array(v.clone())).collect())),
            ("lines", J::Array(self.lines.iter().map(Line::to_json).collect())),
            ("currencies", strs(&self.currencies)),
            ("totals", self.totals.clone()),
            ("lead", self.lead.map_or(J::Null, jnum)),
            ("missing", jnum(self.missing as f64)),
            ("status", self.status.clone()),
            ("late", jnum(self.late as f64)),
        ])
    }
}

/// The options of `purchaseList`: `t(key, params)` words a key, `money(n, currency)` formats an amount (None: the default
/// "EUR 12.50"), `today` is 'YYYY-MM-DD' passed in (never read here), `show` the filter.
pub struct ListOpts<'a> {
    pub t: &'a dyn Fn(&str, Option<&J>) -> String,
    pub money: Option<&'a dyn Fn(f64, &str) -> String>,
    pub today: &'a str,
    pub show: &'a str,
}

fn pstr(p: &J, k: &str) -> String {
    sval(jsv::get(p, k))
}

/// `purchaseList(entries, opts)`: one line per product (name, maker, model, part number, supplier and price the same),
/// quantities summed, line total = quantity × unit price; a total per currency (never added across currencies); the longest lead
/// time; `missing` = lines with no price; per line the ordered and received quantity, the due date, the orders and the state.
pub fn purchase_list(entries: &J, o: &ListOpts<'_>) -> PurchaseList {
    let t = o.t;
    let fmt = |n: f64, cur: &str| -> String {
        match o.money {
            Some(f) => f(n, cur),
            None => format!("{}{}", if cur.is_empty() { String::new() } else { format!("{cur} ") }, to_fixed(n, 2)),
        }
    };
    let empty = J::Object(Map::new());
    let mut order: Vec<String> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let list: &[J] = entries.as_array().map_or(&[], Vec::as_slice);
    for e in list {
        let p0 = jsv::get(e, "purchase");
        let p = if jsv::truthy(p0) { p0.cloned().unwrap_or(J::Null) } else { empty.clone() };
        let name = if jsv::truthy(jsv::get(e, "name")) { sval(jsv::get(e, "name")) } else { String::new() };
        let maker = if jsv::truthy(jsv::get(e, "maker")) { sval(jsv::get(e, "maker")) } else { String::new() };
        let model = if jsv::truthy(jsv::get(e, "model")) { sval(jsv::get(e, "model")) } else { String::new() };
        let part = |k: &str| if jsv::truthy(jsv::get(&p, k)) { pstr(&p, k) } else { String::new() };
        let key =
            [name.clone(), maker.clone(), model.clone(), part("partNo"), part("supplier"), part("price"), part("currency")].join("\u{0}");
        let idx = match order.iter().position(|k| *k == key) {
            Some(i) => i,
            None => {
                order.push(key);
                lines.push(Line {
                    name,
                    maker,
                    model,
                    purchase: p.clone(),
                    qty: 0.0,
                    ids: Vec::new(),
                    parts: Vec::new(),
                    no_order: false,
                    ordered_qty: 0.0,
                    received_qty: 0.0,
                    due: String::new(),
                    orders: Vec::new(),
                    order_date: String::new(),
                    state: String::new(),
                    late: false,
                    total: None,
                });
                lines.len() - 1
            }
        };
        let q = qty_of(e);
        if let Some(l) = lines.get_mut(idx) {
            l.qty += q;
            if let Some(ids) = jsv::get(e, "ids").and_then(J::as_array) {
                l.ids.extend(ids.iter().cloned());
            }
            l.parts.push((q, p));
            let kind = jsv::get(e, "kind").and_then(J::as_str);
            if kind == Some("family") || kind == Some("generic") {
                l.no_order = true;
            }
        }
    }
    let mut all = lines;
    all.sort_by(|a, b| {
        locale_cmp_plain(&a.name, &b.name)
            .then_with(|| locale_cmp_plain(&a.maker, &b.maker))
            .then_with(|| locale_cmp_plain(&a.model, &b.model))
    });
    for l in &mut all {
        l.ordered_qty = 0.0;
        l.received_qty = 0.0;
        l.due = String::new();
        l.orders = Vec::new();
        let mut dates: Vec<String> = Vec::new();
        let mut undated = false;
        for (q, p) in l.parts.clone() {
            let has = |k: &str| jsv::truthy(jsv::get(&p, k));
            if has("ordered") || has("received") {
                l.ordered_qty += q;
            }
            if has("received") {
                l.received_qty += q;
            }
            if has("ordered") {
                let d = pstr(&p, "ordered");
                if !dates.contains(&d) {
                    dates.push(d);
                }
            } else if has("received") {
                undated = true;
            }
            if (has("ordered") || has("received"))
                && !has("received")
                && has("due")
                && (l.due.is_empty() || cmp16(&pstr(&p, "due"), &l.due) == Ordering::Less)
            {
                l.due = pstr(&p, "due");
            }
            if has("orderNo") {
                let n = pstr(&p, "orderNo");
                if !l.orders.contains(&n) {
                    l.orders.push(n);
                }
            }
        }
        l.order_date = match dates.as_slice() {
            [d] if !undated && l.ordered_qty == l.qty => d.clone(),
            _ => String::new(),
        };
        l.state = if l.no_order {
            String::new()
        } else if l.ordered_qty == 0.0 {
            "toorder".into()
        } else if l.received_qty >= l.qty {
            "received".into()
        } else if l.received_qty > 0.0 {
            "partreceived".into()
        } else if l.ordered_qty < l.qty {
            "partordered".into()
        } else {
            "onorder".into()
        };
        l.late = !l.no_order
            && !o.today.is_empty()
            && !l.due.is_empty()
            && cmp16(o.today, &l.due) == Ordering::Greater
            && l.received_qty < l.qty;
    }
    let list: Vec<Line> = all.into_iter().filter(|l| line_matches(l, o.show)).collect();
    let mut list = list;
    let mut totals = Sums::default();
    let (mut s_to, mut s_on, mut s_rec) = (Sums::default(), Sums::default(), Sums::default());
    let mut lead: Option<f64> = None;
    for l in &mut list {
        let price = if jsv::truthy(jsv::get(&l.purchase, "price")) { Some(jsv::num(jsv::get(&l.purchase, "price"))) } else { None };
        l.total = price.map(|p| r2(p * l.qty));
        let d = if jsv::truthy(jsv::get(&l.purchase, "leadDays")) { Some(jsv::num(jsv::get(&l.purchase, "leadDays"))) } else { None };
        if let Some(d) = d {
            if lead.is_none_or(|x| d > x) {
                lead = Some(d);
            }
        }
        let (Some(total), Some(price)) = (l.total, price) else { continue };
        let c = if jsv::truthy(jsv::get(&l.purchase, "currency")) { pstr(&l.purchase, "currency") } else { String::new() };
        totals.add(&c, total);
        if l.no_order {
            s_to.add(&c, total);
            continue;
        }
        let rec = r2(price * l.received_qty);
        let on = r2(price * (l.ordered_qty - l.received_qty));
        s_rec.add(&c, rec);
        s_on.add(&c, on);
        s_to.add(&c, r2(total - rec - on));
    }
    let nof = |n: f64, big: f64| t("purchase.n_of", Some(&jobj(vec![("n", jnum(n)), ("N", jnum(big))])));
    let tk = |k: &str| t(k, None);
    let head: Vec<String> = [
        "item", "maker", "model", "supplier", "partno", "qty", "price", "total", "lead", "link", "order", "ordered", "due", "received",
        "status",
    ]
    .iter()
    .map(|k| tk(&format!("purchase.col.{k}")))
    .collect();
    let rows: Vec<Vec<String>> = list
        .iter()
        .map(|l| {
            let p = &l.purchase;
            let cur = if jsv::truthy(jsv::get(p, "currency")) { pstr(p, "currency") } else { String::new() };
            let has = |k: &str| jsv::truthy(jsv::get(p, k));
            let s = |k: &str| if has(k) { pstr(p, k) } else { String::new() };
            vec![
                l.name.clone(),
                l.maker.clone(),
                l.model.clone(),
                s("supplier"),
                s("partNo"),
                num_str(l.qty),
                if has("price") { fmt(jsv::num(jsv::get(p, "price")), &cur) } else { String::new() },
                l.total.map_or(String::new(), |x| fmt(x, &cur)),
                if has("leadDays") {
                    t("purchase.days", Some(&jobj(vec![("n", jnum(jsv::num(jsv::get(p, "leadDays"))))])))
                } else {
                    String::new()
                },
                s("link"),
                l.orders.join(", "),
                if l.no_order || l.ordered_qty == 0.0 {
                    String::new()
                } else {
                    nof(l.ordered_qty, l.qty) + &if l.order_date.is_empty() { String::new() } else { format!(" ({})", l.order_date) }
                },
                l.due.clone(),
                if l.no_order || l.received_qty == 0.0 { String::new() } else { nof(l.received_qty, l.qty) },
                if l.no_order {
                    String::new()
                } else if l.late {
                    tk("purchase.st.late")
                } else {
                    tk(&format!("purchase.st.{}", l.state))
                },
            ]
        })
        .collect();
    let currencies: Vec<String> = totals.0.iter().map(|x| x.0.clone()).collect();
    let status = jobj(vec![("toorder", s_to.to_json()), ("onorder", s_on.to_json()), ("received", s_rec.to_json())]);
    let total_text = currencies.iter().map(|c| fmt(totals.get(c), c)).collect::<Vec<_>>().join(" + ");
    let missing = list.iter().filter(|l| !jsv::truthy(jsv::get(&l.purchase, "price"))).count();
    let late = list.iter().filter(|l| l.late).count();
    let sum_qty: f64 = list.iter().fold(0.0, |s, l| s + l.qty);
    let mut total_row = vec![
        t("purchase.total.lines", Some(&jobj(vec![("n", jnum(list.len() as f64))]))),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ];
    total_row.push(num_str(sum_qty));
    total_row.push(String::new());
    total_row.push(total_text);
    total_row.push(lead.map_or(String::new(), |n| t("purchase.lead.max", Some(&jobj(vec![("n", jnum(n))])))));
    total_row.extend(std::iter::repeat_n(String::new(), 6));
    PurchaseList {
        head,
        rows,
        total: total_row,
        ids: list.iter().map(|l| l.ids.clone()).collect(),
        currencies,
        totals: totals.to_json(),
        lead,
        missing,
        status,
        late,
        lines: list,
    }
}
