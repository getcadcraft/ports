//! nest.js — cut-list nesting (0.4 D24): the linear parts cut from stock bars, first-fit decreasing per profile and
//! material, each bar then shrunk to the shortest stock length its cuts still fit; kerf, end trim, drops kept or
//! scrapped; `piecesFromMarks`, `cutListTables`.

use crate::i18n::t0;
use crate::js::{Obj, locale_compare_num, max, num_to_string, round, to_fixed, upper};
use crate::marks::Marks;
use serde_json::Value;

/// A piece to cut.
#[derive(Clone, Debug)]
pub struct Piece {
    pub mark: String,
    pub profile: String,
    pub material: String,
    pub length: f64,
    pub count: f64,
}
/// One cut on a bar.
#[derive(Clone, Debug)]
pub struct CutP {
    pub mark: String,
    pub length: f64,
}
/// A stock bar.
#[derive(Clone, Debug)]
pub struct Bar {
    pub stock: f64,
    pub cuts: Vec<CutP>,
    pub used: f64,
    pub drop: f64,
    pub scrap: bool,
}
/// A profile's nesting.
#[derive(Clone, Debug)]
pub struct Group {
    pub profile: String,
    pub material: String,
    pub bars: Vec<Bar>,
    pub pieces: f64,
    /// cuts that are one piece of a spliced member (none: this nesting does not splice)
    pub splices: f64,
    pub bought: f64,
    pub used: f64,
    pub waste: f64,
    pub too_long: Vec<String>,
    pub stock: Vec<(f64, usize)>,
}
/// `nestBars(...)`.
#[derive(Clone, Debug)]
pub struct Nest {
    pub groups: Vec<Group>,
    pub bars: usize,
    pub splices: f64,
    pub bought: f64,
    pub used: f64,
    pub waste: f64,
}
/// Stock lengths: one list for all, or per profile (upper-case name, `*` = the rest).
pub enum Stock {
    All(Vec<f64>),
    Per(Vec<(String, Vec<f64>)>),
}

/// `squeeze(s)`: upper case, no white space.
fn squeeze(s: &str) -> String {
    upper(s).chars().filter(|c| !is_js_space(*c)).collect()
}
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}
/// `stockFor(stock, profile)`: the stock lengths of a profile: its own name's, else those of the longest name ending in * that it starts
/// with ("W16*" before "W*" before "*").
pub fn stock_for(stock: &Stock, profile: &str) -> Vec<f64> {
    let m = match stock {
        Stock::All(v) => return v.clone(),
        Stock::Per(m) => m,
    };
    let p = squeeze(profile);
    // new Map(entries): a name given twice keeps its first place and its last value
    let mut by: Vec<(String, &Vec<f64>)> = Vec::new();
    for (k, v) in m {
        let k = squeeze(k);
        match by.iter_mut().find(|(b, _)| *b == k) {
            Some(e) => e.1 = v,
            None => by.push((k, v)),
        }
    }
    if let Some((_, v)) = by.iter().find(|(k, _)| *k == p) {
        return (*v).clone();
    }
    // the longest wildcard name (by UTF-16 length) that fits; the first of equals
    let mut best: Option<&(String, &Vec<f64>)> = None;
    for e in &by {
        let k = &e.0;
        if let Some(pre) = k.strip_suffix('*')
            && p.starts_with(pre)
            && best.is_none_or(|b| k.encode_utf16().count() > b.0.encode_utf16().count())
        {
            best = Some(e);
        }
    }
    best.map_or_else(|| vec![12000.0], |e| e.1.clone())
}
/// A key as a JS object orders it: whole numbers (as written, below 2^32 - 1) first, ascending; then the rest as they were added.
fn array_index(k: &str) -> Option<u32> {
    let ok = !k.is_empty() && k.bytes().all(|c| c.is_ascii_digit()) && (k == "0" || !k.starts_with('0'));
    ok.then(|| k.parse::<u32>().ok().filter(|v| *v != u32::MAX)).flatten()
}
/// `readStockBy(text)`: "W* C*: 12000; HSS6x6x1/4: 6000 9000" -> { by: { "W*": [12000], "C*": [12000], "HSS6X6X1/4": [6000, 9000] }, bad: [what
/// could not be read] }. Lengths 100 to 30000 mm, up to eight a rule, as the stock lengths of every other profile.
pub fn read_stock_by(text: &str) -> (Vec<(String, Vec<f64>)>, Vec<String>) {
    let split_ws =
        |s: &str| -> Vec<String> { s.split(|c: char| is_js_space(c) || c == ',').filter(|p| !p.is_empty()).map(str::to_string).collect() };
    let mut by: Vec<(String, Vec<f64>)> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    for rule in text.split([';', '\n']).map(crate::js::trim).filter(|r| !r.is_empty()) {
        let mut parts = rule.split(':');
        let names = parts.next().unwrap_or("");
        let lengths = parts.next();
        let more = parts.next().is_some();
        let ns = split_ws(&upper(names));
        let ls: Vec<f64> = split_ws(lengths.unwrap_or("")).iter().map(|v| crate::js::str_to_number(v)).collect();
        if more || ns.is_empty() || ls.is_empty() || ls.len() > 8 || !ls.iter().all(|v| *v >= 100.0 && *v <= 30000.0) {
            bad.push(rule.to_string());
            continue;
        }
        for n in ns {
            match by.iter_mut().find(|(k, _)| *k == n) {
                Some(e) => e.1 = ls.clone(),
                None => by.push((n, ls.clone())),
            }
        }
    }
    let mut ordered: Vec<(String, Vec<f64>)> = by.iter().filter(|(k, _)| array_index(k).is_some()).cloned().collect();
    ordered.sort_by_key(|(k, _)| array_index(k));
    ordered.extend(by.into_iter().filter(|(k, _)| array_index(k).is_none()));
    (ordered, bad)
}
fn sum(a: impl IntoIterator<Item = f64>) -> f64 {
    a.into_iter().fold(0.0, |s, v| s + v)
}
/// `barNeed(cuts, kerf, trim)`.
pub fn bar_need(cuts: &[f64], kerf: f64, trim: f64) -> f64 {
    trim + sum(cuts.iter().copied()) + kerf * cuts.len() as f64
}

/// Bars per group are capped (the JS has no cap; 1e6 pieces of one profile is far past any model).
const MAX_ITEMS: f64 = 1_000_000.0;

pub fn nest_bars(pieces: &[Piece], stock: &Stock, kerf: f64, trim: f64, keep: f64) -> Nest {
    struct G {
        profile: String,
        material: String,
        items: Vec<CutP>,
    }
    let mut by: Vec<(String, G)> = Vec::new();
    let mut total = 0.0;
    for p in pieces {
        if !(p.length > 0.0) || !(p.count > 0.0) {
            continue;
        }
        let k = format!("{}|{}", upper(&p.profile), upper(&p.material));
        let i = match by.iter().position(|(kk, _)| *kk == k) {
            Some(i) => i,
            None => {
                by.push((k, G { profile: p.profile.clone(), material: p.material.clone(), items: vec![] }));
                by.len().saturating_sub(1)
            }
        };
        let mut c = 0.0;
        while c < p.count && total < MAX_ITEMS {
            if let Some((_, g)) = by.get_mut(i) {
                g.items.push(CutP { mark: p.mark.clone(), length: round(p.length * 10.0) / 10.0 });
            }
            c += 1.0;
            total += 1.0;
        }
    }
    let mut groups = Vec::new();
    for (_, mut g) in by {
        let mut lengths: Vec<f64> = stock_for(stock, &g.profile);
        lengths.retain(|v| *v > 0.0);
        lengths.sort_by(|a, b| crate::js::ord(a - b));
        let mx = lengths.last().copied().unwrap_or(f64::NAN);
        g.items.sort_by(|a, b| {
            let c = b.length - a.length;
            crate::js::ord(if c == 0.0 || c.is_nan() { locale_compare_num(&a.mark, &b.mark) } else { c })
        });
        let mut bars: Vec<Bar> = Vec::new();
        let mut too_long = Vec::new();
        for it in &g.items {
            if bar_need(&[it.length], kerf, trim) - kerf > mx {
                too_long.push(it.mark.clone());
                continue;
            }
            let fit = bars.iter().position(|b| {
                let mut cs: Vec<f64> = b.cuts.iter().map(|c| c.length).collect();
                cs.push(it.length);
                bar_need(&cs, kerf, trim) <= b.stock + kerf
            });
            let i = match fit {
                Some(i) => i,
                None => {
                    bars.push(Bar { stock: mx, cuts: vec![], used: 0.0, drop: 0.0, scrap: false });
                    bars.len().saturating_sub(1)
                }
            };
            if let Some(b) = bars.get_mut(i) {
                b.cuts.push(it.clone());
            }
        }
        for b in &mut bars {
            let cs: Vec<f64> = b.cuts.iter().map(|c| c.length).collect();
            let need = bar_need(&cs, kerf, trim);
            b.stock = lengths.iter().copied().find(|l| need <= l + kerf).filter(|l| *l != 0.0).unwrap_or(b.stock);
            b.used = sum(cs.iter().copied());
            let kerfs = kerf * b.cuts.len() as f64;
            b.drop = max(0.0, round((b.stock - trim - b.used - kerfs) * 10.0) / 10.0);
            if b.drop < 0.05 {
                b.drop = 0.0;
            }
            b.scrap = b.drop < keep;
        }
        let bought = sum(bars.iter().map(|b| b.stock));
        let used = sum(bars.iter().map(|b| b.used));
        let stock_count: Vec<(f64, usize)> = lengths.iter().map(|&l| (l, bars.iter().filter(|b| b.stock == l).count())).collect();
        let pieces_n = g.items.len() as f64 - too_long.len() as f64;
        groups.push(Group {
            profile: g.profile,
            material: g.material,
            bars,
            pieces: pieces_n,
            splices: 0.0,
            bought,
            used,
            waste: if bought != 0.0 && !bought.is_nan() { 1.0 - used / bought } else { 0.0 },
            too_long,
            stock: stock_count,
        });
    }
    groups.sort_by(|a, b| crate::js::ord(locale_compare_num(&a.profile, &b.profile)));
    let bought = sum(groups.iter().map(|g| g.bought));
    let used = sum(groups.iter().map(|g| g.used));
    let bars = groups.iter().fold(0usize, |s, g| s.saturating_add(g.bars.len()));
    Nest { groups, bars, splices: 0.0, bought, used, waste: if bought != 0.0 && !bought.is_nan() { 1.0 - used / bought } else { 0.0 } }
}

/// `piecesFromMarks(marks)`.
pub fn pieces_from_marks(marks: &Marks) -> Vec<Piece> {
    marks
        .parts
        .iter()
        .filter(|p| p.kind != "plate")
        .map(|p| Piece {
            mark: p.mark.clone(),
            profile: p.profile.clone(),
            material: p.material.clone(),
            length: p.length,
            count: p.count as f64,
        })
        .collect()
}

/// `{ L: n }` of a group's stock counts as the JS object (integer keys in ascending order, the rest after).
fn stock_obj(st: &[(f64, usize)]) -> Value {
    let mut o = serde_json::Map::new();
    for (l, n) in st {
        o.insert(num_to_string(*l), Value::from(*n));
    }
    Value::Object(o)
}
/// The JSON of a nesting.
pub fn nest_json(r: &Nest) -> Value {
    let groups: Vec<Value> = r
        .groups
        .iter()
        .map(|g| {
            let bars: Vec<Value> = g
                .bars
                .iter()
                .map(|b| {
                    // an empty stock list leaves the bars' stock undefined (NaN never comes from the list: it keeps v > 0)
                    let o = if b.stock.is_nan() { Obj::new() } else { Obj::new().set("stock", b.stock) };
                    o.set(
                        "cuts",
                        Value::Array(
                            b.cuts.iter().map(|c| Obj::new().set("mark", c.mark.as_str()).set("length", c.length).done()).collect(),
                        ),
                    )
                    .set("used", b.used)
                    .set("drop", b.drop)
                    .set("scrap", b.scrap)
                    .done()
                })
                .collect();
            Obj::new()
                .set("profile", g.profile.as_str())
                .set("material", g.material.as_str())
                .set("bars", Value::Array(bars))
                .set("pieces", g.pieces)
                .set("splices", g.splices)
                .set("bought", g.bought)
                .set("used", g.used)
                .set("waste", g.waste)
                .set("tooLong", g.too_long.clone())
                .set("stock", stock_obj(&g.stock))
                .done()
        })
        .collect();
    Obj::new()
        .set("groups", Value::Array(groups))
        .set(
            "totals",
            Obj::new()
                .set("bars", r.bars)
                .set("splices", r.splices)
                .set("bought", r.bought)
                .set("used", r.used)
                .set("waste", r.waste)
                .done(),
        )
        .done()
}

/// `cutListTables(res)` → (summary, bars).
pub fn cut_list_tables(res: &Nest) -> (Vec<Vec<String>>, Vec<Vec<String>>) {
    let m = |v: f64| to_fixed(v / 1000.0, 2);
    let pc = |v: f64| to_fixed(v * 100.0, 1);
    let mut summary = vec![
        ["profile", "material", "pieces", "bars", "bought", "used", "waste", "too-long"]
            .iter()
            .map(|k| t0(&format!("nest.col.{k}")))
            .collect::<Vec<_>>(),
    ];
    let mut bars =
        vec![["profile", "bar", "stock", "cuts", "drop", "keep"].iter().map(|k| t0(&format!("nest.col.{k}"))).collect::<Vec<_>>()];
    for g in &res.groups {
        // Object.entries of the stock counts: integer-like keys ascending first (stock lengths are integers in practice)
        let mut ent: Vec<(String, f64, usize)> = g.stock.iter().map(|(l, n)| (num_to_string(*l), *l, *n)).collect();
        js_key_order(&mut ent);
        let mut ent: Vec<&(String, f64, usize)> = ent.iter().filter(|e| e.2 > 0).collect();
        ent.sort_by(|a, b| crate::js::ord(crate::js::str_to_number(&b.0) - crate::js::str_to_number(&a.0)));
        let buy = ent.iter().map(|(l, _, n)| format!("{n} × {l}")).collect::<Vec<_>>().join(", ");
        summary.push(vec![
            g.profile.clone(),
            g.material.clone(),
            num_to_string(g.pieces),
            buy,
            m(g.bought),
            m(g.used),
            pc(g.waste),
            g.too_long.join(" "),
        ]);
        for (i, b) in g.bars.iter().enumerate() {
            bars.push(vec![
                g.profile.clone(),
                i.saturating_add(1).to_string(),
                if b.stock.is_nan() { "undefined".to_string() } else { num_to_string(b.stock) },
                b.cuts.iter().map(|c| format!("{} {}", c.mark, num_to_string(round(c.length)))).collect::<Vec<_>>().join(" + "),
                num_to_string(round(b.drop)),
                if b.scrap { t0("nest.scrap") } else { t0("nest.kept") },
            ]);
        }
    }
    summary.push(vec![
        t0("nest.total"),
        String::new(),
        num_to_string(sum(res.groups.iter().map(|g| g.pieces))),
        res.bars.to_string(),
        m(res.bought),
        m(res.used),
        pc(res.waste),
        String::new(),
    ]);
    (summary, bars)
}

/// The key order a JS object gives its keys: array indices (canonical integers below 2³²−1) ascending, then the rest in
/// insertion order; a later duplicate key keeps the first place.
fn js_key_order(ent: &mut Vec<(String, f64, usize)>) {
    let mut seen: Vec<(String, f64, usize)> = Vec::new();
    for e in ent.drain(..) {
        if let Some(s) = seen.iter_mut().find(|x| x.0 == e.0) {
            s.2 = e.2;
        } else {
            seen.push(e);
        }
    }
    let is_index = |k: &str| k.parse::<u64>().is_ok_and(|n| n < 4_294_967_295 && n.to_string() == k);
    let (mut idx, rest): (Vec<_>, Vec<_>) = seen.into_iter().partition(|e| is_index(&e.0));
    idx.sort_by_key(|e| e.0.parse::<u64>().unwrap_or(0));
    idx.extend(rest);
    *ent = idx;
}

/// One cut of a nested bar as `spliceList` reads it: a piece of a spliced member says which member (`of`), which piece (`seg`) and
/// where the piece starts on the member (`at`, mm).
#[derive(Clone, Debug, PartialEq)]
pub struct SplicedCut {
    pub mark: String,
    pub length: f64,
    pub of: Option<String>,
    pub seg: f64,
    pub at: f64,
}

/// A spliced member of a cut list: `{ mark, length, at, count }`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpliceRow {
    pub mark: String,
    pub length: f64,
    pub at: Vec<f64>,
    pub count: f64,
}

/// `spliceList(res)`: the spliced members of a nested cut list, like ones together. `groups` is every profile group's bars' cuts.
pub fn splice_list(groups: &[Vec<Vec<SplicedCut>>]) -> Vec<SpliceRow> {
    let mut by: Vec<(String, Vec<&SplicedCut>)> = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        for b in g {
            for c in b {
                if let Some(of) = c.of.as_ref().filter(|o| !o.is_empty()) {
                    let k = format!("{gi}|{of}");
                    match by.iter_mut().find(|(x, _)| *x == k) {
                        Some(e) => e.1.push(c),
                        None => by.push((k, vec![c])),
                    }
                }
            }
        }
    }
    let mut out: Vec<(String, SpliceRow)> = Vec::new();
    for (_, mut segs) in by {
        segs.sort_by(|a, b| crate::js::ord(a.seg - b.seg));
        let Some(first) = segs.first() else { continue };
        let at: Vec<f64> = segs.iter().skip(1).map(|c| round(c.at * 10.0) / 10.0).collect();
        let k = format!("{}|{}", first.mark, at.iter().map(|v| num_to_string(*v)).collect::<Vec<_>>().join(","));
        match out.iter_mut().find(|(x, _)| *x == k) {
            Some(e) => e.1.count += 1.0,
            None => out.push((k, SpliceRow { mark: first.mark.clone(), length: sum(segs.iter().map(|c| c.length)), at, count: 1.0 })),
        }
    }
    let mut rows: Vec<SpliceRow> = out.into_iter().map(|(_, r)| r).collect();
    rows.sort_by(|a, b| {
        let c = crate::js::locale_compare_num(&a.mark, &b.mark);
        let o = if c != 0.0 { c } else { a.at.first().copied().unwrap_or(f64::NAN) - b.at.first().copied().unwrap_or(f64::NAN) };
        crate::js::ord(o)
    });
    rows
}

/// The splice tables of `cutListTables` (header first; `[]` when nothing is spliced).
pub fn splice_table(groups: &[Vec<Vec<SplicedCut>>]) -> Vec<Vec<String>> {
    let list = splice_list(groups);
    if list.is_empty() {
        return Vec::new();
    }
    let mut out = vec![["mark", "length", "at", "count"].iter().map(|k| t0(&format!("nest.splice.{k}"))).collect::<Vec<_>>()];
    for r in &list {
        out.push(vec![
            r.mark.clone(),
            num_to_string(round(r.length)),
            r.at.iter().map(|v| num_to_string(round(*v))).collect::<Vec<_>>().join(", "),
            num_to_string(r.count),
        ]);
    }
    out.push(vec![t0("nest.total"), String::new(), String::new(), num_to_string(sum(list.iter().map(|r| r.count * r.at.len() as f64)))]);
    out
}

/// One plate mark of the plate cut table: what `plateCutTable` reads of the mark's row and its first part.
#[derive(Clone, Debug)]
pub struct PlateRow<'a> {
    pub mark: String,
    pub count: f64,
    /// the plate's thickness (`profile.t`) and width (`profile.b`)
    pub t: Option<f64>,
    pub b: Option<f64>,
    pub material: String,
    pub length: f64,
    pub outline: Option<&'a Value>,
    pub weight: f64,
}

/// The plate marks of the marks: what `plateCutTable` and `plateSheetTable` read of each mark's row and its first part.
pub fn plate_rows_of<'a>(built: &'a crate::build::Built, marks: &'a Marks) -> Vec<PlateRow<'a>> {
    marks
        .parts
        .iter()
        .filter(|p| p.kind == "plate")
        .filter_map(|p| p.ids.first().and_then(|id| built.get(id)).filter(|b| b.profile.kind == "PL").map(|b| (p, b)))
        .map(|(r, p)| PlateRow {
            mark: r.mark.clone(),
            count: r.count as f64,
            t: p.profile.t,
            b: p.profile.b,
            material: p.material.to_string(),
            length: p.length,
            outline: p.outline.as_ref(),
            weight: p.weight,
        })
        .collect()
}
/// `plateCutTable(built, marks)` (FX.852): the plates to cut, one row per plate mark (header first, total last).
pub fn plate_cut_table(built: &crate::build::Built, marks: &Marks) -> Vec<Vec<String>> {
    plate_rows_table(&plate_rows_of(built, marks))
}
/// `plateSheetTable(built, marks, { sheet, kerf, trim })` (FX.1358): see `plate_sheet_rows_table`.
pub fn plate_sheet_table(
    built: &crate::build::Built,
    marks: &Marks,
    sheet: [f64; 2],
    kerf: f64,
    trim: f64,
) -> (Vec<Vec<String>>, Vec<String>, usize) {
    plate_sheet_rows_table(&plate_rows_of(built, marks), sheet, kerf, trim)
}

/// The table `plateCutTable` makes of its rows: thickness, material, the blank (the plate's box) and the true face area and weight.
/// Plates are not nested: empty when there are none.
pub fn plate_rows_table(rows: &[PlateRow]) -> Vec<Vec<String>> {
    if rows.is_empty() {
        return Vec::new();
    }
    let (mut count, mut area, mut weight) = (0.0, 0.0, 0.0);
    let mut out: Vec<Vec<String>> = vec![
        ["mark", "thickness", "material", "length", "width", "shape", "count", "area", "each", "total"]
            .iter()
            .map(|k| t0(&format!("nest.plate.{k}")))
            .collect(),
    ];
    for r in rows {
        let w = r.b.unwrap_or(f64::NAN);
        let a = (match r.outline {
            Some(o) => crate::plate_shape::outline_area(o),
            None => r.length * w,
        }) / 1e6;
        count += r.count;
        area += a * r.count;
        weight += r.weight * r.count;
        out.push(vec![
            r.mark.clone(),
            r.t.map_or_else(|| "undefined".to_string(), num_to_string),
            r.material.clone(),
            num_to_string(round(r.length)),
            num_to_string(round(w)),
            t0(if r.outline.is_some() { "nest.plate.shaped" } else { "nest.plate.rect" }),
            num_to_string(r.count),
            to_fixed(a, 4),
            to_fixed(r.weight, 2),
            to_fixed(r.weight * r.count, 2),
        ]);
    }
    out.push(vec![
        t0("nest.total"),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        num_to_string(count),
        to_fixed(area, 4),
        String::new(),
        to_fixed(weight, 2),
    ]);
    out
}

/// `plateSheetTable(built, marks, { sheet, kerf, trim })` (FX.1358) from the plate rows of the marks (`plate_cut_table` makes them): the
/// plates laid out on sheets. Returns the table (header first, empty when nothing is laid out), the marks too big for the sheet and the
/// number of sheets.
pub fn plate_sheet_rows_table(rows: &[PlateRow], sheet: [f64; 2], kerf: f64, trim: f64) -> (Vec<Vec<String>>, Vec<String>, usize) {
    use crate::nest_sheet::{SheetPlate, nest_sheets};
    use crate::sheet_units::{head_text, len_text, size_text};
    let plates: Vec<SheetPlate> = rows
        .iter()
        .map(|r| SheetPlate {
            mark: r.mark.clone(),
            thickness: r.t.unwrap_or(f64::NAN),
            material: r.material.clone(),
            w: r.length,
            h: r.b.unwrap_or(f64::NAN),
            count: r.count,
        })
        .collect();
    let res = nest_sheets(&plates, sheet, kerf, trim);
    if res.sheets.is_empty() {
        return (Vec::new(), res.too_big, 0);
    }
    let st = |v: f64| size_text(v, &num_to_string(v));
    let mut out: Vec<Vec<String>> = vec![
        ["no", "thickness", "material", "size", "pieces", "used", "layout"]
            .iter()
            .map(|k| head_text(&t0(&format!("nest.sheet.{k}"))))
            .collect(),
    ];
    for (i, s) in res.sheets.iter().enumerate() {
        let layout: Vec<String> = s
            .items
            .iter()
            .map(|p| {
                format!(
                    "{} @ {},{}{}",
                    p.mark,
                    crate::sheet_units::len_text(p.x),
                    len_text(p.y),
                    if p.turned { format!(" {}", t0("nest.sheet.turned")) } else { String::new() }
                )
            })
            .collect();
        out.push(vec![
            (i + 1).to_string(),
            st(s.thickness),
            s.material.clone(),
            format!("{} x {}", st(s.w), st(s.h)),
            s.items.len().to_string(),
            to_fixed(s.used * 100.0, 1),
            layout.join("; "),
        ]);
    }
    let n = res.sheets.len();
    (out, res.too_big, n)
}
