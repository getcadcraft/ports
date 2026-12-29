//! drawing-content.js (0.17.0, command CONTENT): what another drawing holds, and bringing ticked items into this one: the
//! name rules, the fills the other drawing's hatches carry (patterns and gradients: [`fills_of`]), their scale and the
//! bring-in of ticked fills ([`take_fills`]), the picture-byte test and the block-loop check.
//!
//! `src` is the other drawing as the app's readers give it (doc.load's input), as a JSON value: data from outside.
//! Names are ordered as JS `localeCompare(…, { numeric: true })` orders ASCII names ([`locale_numeric_cmp`]).
//! Not here: the picture, material and table readers, `list_content`, `bring_in` (they stand on the materials, text-style,
//! dimension-style and multileader-style tables of a document that this tree does not have in one place), `follow_undo`
//! (watches the document's events) and the panel.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::hatch_gradient::{GRAD_APP, Gradient, clean_gradient, to_json};
use crate::hatch_real::{clean_real, real_lines, real_of};
use cc_cad::doc::Doc;
use cc_cad::entity::{Entity, Geo, Obj};
use cc_cad::i18n::Catalog;
use cc_cad::js;
use serde_json::{Map, Value, json};

pub const LIST_CAP: usize = 5000;
pub const MAX_GRADS: usize = 50;
const MAX_FILL_ROWS: usize = LIST_CAP;
const MAX_LINES: usize = 64;
const MAX_DASHES: usize = 32;
/// The kinds of table items, and of fills.
pub const KINDS: [&str; 6] = ["blocks", "layers", "linetypes", "textStyles", "dimStyles", "mleaderStyles"];
pub const FILLS: [&str; 2] = ["hatches", "gradients"];

/// The names of the patterns built in (hatch.js `PATTERNS`, 0.17.0): the file only repeats their lines.
pub const BUILTIN_PATTERNS: [&str; 30] = [
    "ANSI31",
    "ANSI32",
    "ANSI33",
    "ANSI34",
    "ANSI35",
    "ANSI36",
    "ANSI37",
    "ANSI38",
    "LINE",
    "NET",
    "NET3",
    "DASH",
    "SQUARE",
    "BRICK",
    "DOTS",
    "EARTH",
    "GRASS",
    "GRAVEL",
    "PLANTING",
    "MULCH",
    "BARK",
    "RUNBOND12",
    "RUNBOND13",
    "STACKBOND",
    "BASKETWEAVE",
    "HERRINGBONE",
    "ASHLAR",
    "FLAGSTONE",
    "SETTS",
    "HEXAGON",
];

/// `low(s)`
pub fn low(s: &str) -> String {
    s.to_lowercase()
}
/// `goodName(n)`: a non-empty text of at most 255 UTF-16 units.
pub fn good_name(n: &str) -> bool {
    !n.is_empty() && n.encode_utf16().count() <= 255
}
/// `isSystemBlock(n)`: `*…` and `CCLAYOUT_<digits>`.
pub fn is_system_block(n: &str) -> bool {
    if n.starts_with('*') {
        return true;
    }
    let u = n.to_ascii_uppercase();
    match u.strip_prefix("CCLAYOUT_") {
        Some(d) => !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}
/// `isSystemLayer(n)`: "0" and DEFPOINTS.
pub fn is_system_layer(n: &str) -> bool {
    n == "0" || low(n) == "defpoints"
}
/// `isBuiltLinetype(n)`: CONTINUOUS, BYLAYER, BYBLOCK (any case).
pub fn is_built_linetype(n: &str) -> bool {
    matches!(low(n).as_str(), "continuous" | "bylayer" | "byblock") && n.is_ascii()
}
/// `findKey(map, name)`: the key of the map that is the name, exactly or but for case (the first in the map's order).
pub fn find_key<'a>(keys: impl IntoIterator<Item = &'a String>, name: &str) -> Option<&'a String> {
    let keys: Vec<&String> = keys.into_iter().collect();
    if let Some(k) = keys.iter().find(|k| k.as_str() == name) {
        return Some(*k);
    }
    let l = low(name);
    keys.into_iter().find(|k| low(k) == l)
}

/// `sameBytes(a, b)` for the two byte lists (the same record is `a === b` in the JavaScript: the caller's test).
pub fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    !a.is_empty() && a == b
}

/// The order of `a.localeCompare(b, undefined, { numeric: true })` for ASCII names: digit runs by value, letters without
/// regard to case (a lowercase letter before the same capital on a tie), other signs before digits before letters.
pub fn locale_numeric_cmp(a: &str, b: &str) -> core::cmp::Ordering {
    use core::cmp::Ordering;
    fn rank(c: char) -> u8 {
        if c.is_ascii_digit() {
            1
        } else if c.is_alphabetic() {
            2
        } else {
            0
        }
    }
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (mut i, mut j) = (0, 0);
    let mut tie = Ordering::Equal;
    while i < x.len() && j < y.len() {
        let (p, q) = (x[i], y[j]);
        if p.is_ascii_digit() && q.is_ascii_digit() {
            let si = i;
            while i < x.len() && x[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < y.len() && y[j].is_ascii_digit() {
                j += 1;
            }
            let da: String = x[si..i].iter().collect::<String>().trim_start_matches('0').to_string();
            let db: String = y[sj..j].iter().collect::<String>().trim_start_matches('0').to_string();
            let c = da.len().cmp(&db.len()).then_with(|| da.cmp(&db));
            if c != Ordering::Equal {
                return c;
            }
            continue;
        }
        let (lp, lq) = (p.to_lowercase().next().unwrap_or(p), q.to_lowercase().next().unwrap_or(q));
        if lp != lq {
            let (rp, rq) = (rank(p), rank(q));
            return rp.cmp(&rq).then(lp.cmp(&lq));
        }
        if tie == Ordering::Equal && p != q {
            tie = if p.is_lowercase() { Ordering::Less } else { Ordering::Greater };
        }
        i += 1;
        j += 1;
    }
    (x.len() - i).cmp(&(y.len() - j)).then(tie)
}

fn arr(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}
/// The object lists of a drawing: model space, each sheet, inside blocks.
fn entity_lists(src: &Value) -> Vec<&[Value]> {
    let mut lists: Vec<&[Value]> = vec![arr(src.get("entities"))];
    for l in arr(src.get("layouts")) {
        lists.push(arr(l.get("entities")));
    }
    for b in arr(src.get("blocks")) {
        lists.push(arr(b.get("entities")));
    }
    lists
}

/// `hatchesOf(src)`: every hatch of the other drawing: model space, each sheet, inside blocks.
pub fn hatches_of(src: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    for list in entity_lists(src) {
        for e in list {
            if e.get("type").and_then(Value::as_str) == Some("hatch") {
                out.push(e);
            }
        }
    }
    out
}

/// `refsIn(src)`: the references of model space, then the sheets, then blocks.
pub fn refs_in(src: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    for list in entity_lists(src) {
        for e in list {
            if e.get("type").and_then(Value::as_str) == Some("insert") && js::truthy(e.get("block")) {
                out.push(e);
            }
        }
    }
    out
}

/// `gradKey(g)`: the gradient as its stored JSON.
pub fn grad_key(g: &Gradient) -> String {
    to_json(g)
}

/// `gradientName(g)`: a gradient's name when the file gives none: its kind and colors (`content.grad.stops` and
/// `gradient.name.<kind>` from the catalog).
pub fn gradient_name(cat: &Catalog, g: &Gradient) -> String {
    let cols = match &g.s {
        Some(s) if !s.is_empty() => {
            format!("{} {}-{}", cat.t("content.grad.stops", &[("n", s.len().to_string())]), s[0].color, s[s.len() - 1].color)
        }
        _ => {
            if g.o != 0 {
                g.c1.clone()
            } else {
                format!("{}-{}", g.c1, g.c2)
            }
        }
    };
    format!("{} {}", cat.t(&format!("gradient.name.{}", low(&g.n)), &[]), cols)
}

/// A hatch pattern line as the pattern editor keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct PatLine {
    pub angle: f64,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub dashes: Vec<f64>,
}

fn num_of(v: Option<&Value>) -> f64 {
    let s = match v {
        None => String::new(),
        Some(Value::Null) => String::new(),
        Some(x) => js::to_js_string(x),
    };
    let t = js::trim(&s);
    if t.is_empty() { f64::NAN } else { js::str_to_number(t) }
}

/// A failed row of the editor's table: the row (0-based) and the field.
#[derive(Clone, Debug, PartialEq)]
pub struct RowError {
    pub row: usize,
    pub field: &'static str,
}

/// `linesToRows(lines)` for lines as JSON objects: `dashes` becomes one text "5, -2.5".
pub fn lines_to_rows(lines: &[Value]) -> Vec<Value> {
    lines
        .iter()
        .map(|f| {
            let dashes = match f.get("dashes") {
                Some(Value::Array(a)) => {
                    a.iter().map(|x| if x.is_null() { String::new() } else { js::to_js_string(x) }).collect::<Vec<_>>().join(", ")
                }
                _ => String::new(),
            };
            json!({"angle": f.get("angle").cloned().unwrap_or(Value::Null), "x": f.get("x").cloned().unwrap_or(Value::Null),
                "y": f.get("y").cloned().unwrap_or(Value::Null), "dx": f.get("dx").cloned().unwrap_or(Value::Null),
                "dy": f.get("dy").cloned().unwrap_or(Value::Null), "dashes": dashes})
        })
        .collect()
}

/// `cleanLines(rows)` (hatch-lib.js): the editor's rows (text or numbers) → lines; errors name the 0-based row.
pub fn clean_lines(rows: &[Value]) -> (Vec<PatLine>, Vec<RowError>) {
    let mut lines = Vec::new();
    let mut errors = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let f = [num_of(r.get("angle")), num_of(r.get("x")), num_of(r.get("y")), num_of(r.get("dx")), num_of(r.get("dy"))];
        let names = ["angle", "x", "y", "dx", "dy"];
        let mut bad = false;
        for (k, v) in f.iter().enumerate() {
            if !v.is_finite() {
                errors.push(RowError { row: i, field: names[k] });
                bad = true;
            }
        }
        if !bad && !(f[4].abs() > 1e-12) {
            errors.push(RowError { row: i, field: "dy" });
            bad = true;
        }
        let text = match r.get("dashes") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(a)) => {
                a.iter().map(|x| if x.is_null() { String::new() } else { js::to_js_string(x) }).collect::<Vec<_>>().join(",")
            }
            _ => String::new(),
        };
        let dashes: Vec<f64> = if js::trim(&text).is_empty() {
            Vec::new()
        } else {
            text.split(|c: char| js::is_ws(c) || c == ',' || c == ';').filter(|s| !s.is_empty()).map(js::str_to_number).collect()
        };
        if !dashes.iter().all(|d| d.is_finite()) || dashes.len() > MAX_DASHES {
            errors.push(RowError { row: i, field: "dashes" });
            bad = true;
        }
        if !bad {
            lines.push(PatLine { angle: f[0], x: f[1], y: f[2], dx: f[3], dy: f[4], dashes });
        }
    }
    if lines.len() > MAX_LINES {
        errors.push(RowError { row: MAX_LINES, field: "count" });
        lines.truncate(MAX_LINES);
    }
    (lines, errors)
}

fn r9(v: f64) -> f64 {
    js::round(v * 1e9) / 1e9
}

/// `gradOf(e)` for a hatch given as JSON: the gradient its extended data carries, or None.
pub fn grad_of_value(e: &Value) -> Option<Gradient> {
    if e.get("type").and_then(Value::as_str) != Some("hatch") {
        return None;
    }
    let x = e.get("xd")?.get(GRAD_APP)?.as_array()?;
    if x.is_empty() {
        return None;
    }
    let text: String = x.iter().map(|r| r.get(1).filter(|v| !v.is_null()).map(js::to_js_string).unwrap_or_default()).collect();
    clean_gradient(&serde_json::from_str::<Value>(&text).ok()?)
}

/// What a hatch carries of its pattern: the lines (as JSON rows) and the real-size sizes.
fn carried(e: &Value) -> Option<(Vec<Value>, Option<Obj>)> {
    let ent = Entity::from_value(e);
    if matches!(ent.geo, Geo::Hatch(_))
        && let Some(real) = real_of(&ent)
    {
        let fams = real_lines(&Value::Object(real.clone()))?;
        return Some((fams.into_iter().map(Value::Object).collect(), Some(real)));
    }
    for k in ["patdef", "patlines"] {
        if let Some(a) = e.get(k).and_then(Value::as_array)
            && !a.is_empty()
        {
            return Some((a.clone(), None));
        }
    }
    None
}

fn sig(lines: &[Value]) -> String {
    let rows: Vec<Value> = lines
        .iter()
        .map(|f| {
            Value::Array(
                ["angle", "x", "y", "dx", "dy", "dashes"]
                    .iter()
                    .map(|k| match f.get(*k) {
                        Some(Value::Array(a)) => {
                            Value::Array(a.iter().map(|v| v.as_f64().map(|x| json!(r9(x))).unwrap_or_else(|| v.clone())).collect())
                        }
                        Some(Value::Number(n)) => n.as_f64().map(|x| json!(r9(x))).unwrap_or(Value::Null),
                        Some(v) => v.clone(),
                        None => Value::Null,
                    })
                    .collect(),
            )
        })
        .collect();
    js::json_stringify(&Value::Array(rows))
}

/// One hatch pattern the other drawing carries.
#[derive(Clone, Debug, PartialEq)]
pub struct HatchRow {
    pub name: String,
    pub description: String,
    pub uses: usize,
    pub usable: bool,
    pub lines: Vec<PatLine>,
    pub real: Option<Obj>,
    /// "lines", "dashes" or "values" when it is not usable
    pub why: Option<&'static str>,
    pub differs: bool,
}

/// One gradient the other drawing carries.
#[derive(Clone, Debug, PartialEq)]
pub struct GradRow {
    pub key: String,
    pub name: String,
    pub gradient: Gradient,
    pub uses: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fills {
    pub hatches: Vec<HatchRow>,
    pub gradients: Vec<GradRow>,
}

struct Pat {
    name: String,
    sig: String,
    fams: Vec<Value>,
    real: Option<Obj>,
    uses: usize,
    differs: bool,
}

/// `fillsOf(src)`: the patterns (not those built in here) and gradients the other drawing's hatches carry.
pub fn fills_of(src: &Value, cat: &Catalog) -> Fills {
    let mut pats: Vec<Pat> = Vec::new();
    let mut grads: Vec<GradRow> = Vec::new();
    for e in hatches_of(src) {
        if let Some(g) = grad_of_value(e) {
            let key = grad_key(&g);
            if let Some(cur) = grads.iter_mut().find(|r| r.key == key) {
                cur.uses += 1;
            } else if grads.len() < MAX_FILL_ROWS {
                grads.push(GradRow { name: gradient_name(cat, &g), key, gradient: g, uses: 1 });
            }
            continue;
        }
        if js::truthy(e.get("solid")) {
            continue;
        }
        let name = match e.get("pattern") {
            Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
            _ => String::new(),
        }
        .to_uppercase();
        if !good_name(&name) || name == "SOLID" || name == "GRADIENT" {
            continue;
        }
        let Some((fams, real)) = carried(e) else { continue };
        if BUILTIN_PATTERNS.contains(&name.as_str()) {
            continue;
        }
        let s = sig(&fams);
        if let Some(cur) = pats.iter_mut().find(|p| p.name == name) {
            cur.uses += 1;
            if cur.sig != s {
                cur.differs = true;
            }
            continue;
        }
        if pats.len() >= MAX_FILL_ROWS {
            continue;
        }
        pats.push(Pat { name, sig: s, fams, real, uses: 1, differs: false });
    }
    pats.sort_by(|a, b| locale_numeric_cmp(&a.name, &b.name));
    let hatches = pats
        .into_iter()
        .map(|p| {
            let rows = lines_to_rows(&p.fams);
            let (lines, errors) = clean_lines(&rows);
            let bad = errors.first();
            let mut out = HatchRow {
                name: p.name,
                description: String::new(),
                uses: p.uses,
                usable: bad.is_none(),
                lines: Vec::new(),
                real: None,
                why: None,
                differs: p.differs,
            };
            match bad {
                None => {
                    out.lines = lines
                        .iter()
                        .map(|f| PatLine {
                            angle: r9(f.angle),
                            x: r9(f.x),
                            y: r9(f.y),
                            dx: r9(f.dx),
                            dy: r9(f.dy),
                            dashes: f.dashes.iter().map(|d| r9(*d)).collect(),
                        })
                        .collect();
                    out.real = p.real;
                }
                Some(b) => {
                    out.why = Some(if b.field == "count" {
                        "lines"
                    } else if b.field == "dashes" {
                        "dashes"
                    } else {
                        "values"
                    })
                }
            }
            out
        })
        .collect();
    grads.sort_by(|a, b| locale_numeric_cmp(&a.name, &b.name));
    Fills { hatches, gradients: grads }
}

/// `fillScale(src, mmPerUnit)`: the factor for a pattern's sizes: the other drawing's unit over this drawing's (1 when the
/// file states no units).
pub fn fill_scale(src: &Value, mm_per_unit: f64) -> f64 {
    let meta = src.get("meta");
    let units = meta.and_then(|m| m.get("units"));
    let sm = match units {
        Some(u) if js::truthy(Some(u)) => {
            let lunits = meta.and_then(|m| m.get("lunits")).filter(|v| !v.is_null()).map(js::to_number).unwrap_or(2.0);
            crate::units::mm_per_drawing_unit(lunits, &js::to_js_string(u)).unwrap_or(0.0)
        }
        _ => 0.0,
    };
    let k = if sm > 0.0 && mm_per_unit > 0.0 { sm / mm_per_unit } else { 1.0 };
    if k.is_finite() && k > 0.0 { k } else { 1.0 }
}

/// An insertion-ordered map of names (what a person's patterns and gradients are kept in).
#[derive(Clone, Debug, PartialEq)]
pub struct NamedMap<V> {
    pub items: Vec<(String, V)>,
}
impl<V> Default for NamedMap<V> {
    fn default() -> Self {
        NamedMap { items: Vec::new() }
    }
}
impl<V> NamedMap<V> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    /// `findKey(map, name)`
    pub fn key_of(&self, name: &str) -> Option<String> {
        find_key(self.items.iter().map(|(k, _)| k), name).cloned()
    }
    /// `map.set(key, v)`: replaces in place or appends.
    pub fn set(&mut self, key: &str, v: V) {
        match self.items.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = v,
            None => self.items.push((key.to_string(), v)),
        }
    }
    pub fn get(&self, key: &str) -> Option<&V> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

/// What a person's pattern list keeps: the description, the lines, the real-size sizes.
#[derive(Clone, Debug, PartialEq)]
pub struct FillValue {
    pub description: String,
    pub lines: Vec<PatLine>,
    /// Some(None): the key is there with no value (the sizes did not clean)
    pub real: Option<Option<Obj>>,
}

/// What was done with one item.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: &'static str,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Taken {
    pub added: Vec<Item>,
    pub kept: Vec<Item>,
    pub replaced: Vec<Item>,
    /// (name, why)
    pub unusable: Vec<(String, &'static str)>,
    pub scale: f64,
    pub full: Vec<Item>,
}

/// The options of [`take_fills`].
#[derive(Debug)]
pub struct TakeOpts<'a> {
    pub mm_per_unit: f64,
    pub replace: bool,
    pub mine: Option<&'a mut NamedMap<FillValue>>,
    pub file_lib: Option<&'a mut NamedMap<FillValue>>,
    pub grads: Option<&'a mut NamedMap<Gradient>>,
    pub keep_mine: bool,
    pub max_mine: usize,
    pub max_grads: usize,
}
impl Default for TakeOpts<'_> {
    fn default() -> Self {
        TakeOpts {
            mm_per_unit: 1.0,
            replace: false,
            mine: None,
            file_lib: None,
            grads: None,
            keep_mine: false,
            max_mine: 200,
            max_grads: MAX_GRADS,
        }
    }
}

fn scale_real(r: &Obj, kn: f64) -> Option<Obj> {
    let mut c = r.clone();
    let mul = |c: &mut Obj, k: &str| {
        let v = r.get(k).map(js::to_number).unwrap_or(f64::NAN) * kn;
        c.insert(k.to_string(), serde_json::Number::from_f64(v).map(Value::Number).unwrap_or(Value::Null));
    };
    if r.get("kind").and_then(Value::as_str) == Some("timber") {
        let seq: Vec<Value> = {
            let a = r.get("seq").and_then(Value::as_array)?;
            a.iter().map(|v| serde_json::Number::from_f64(js::to_number(v) * kn).map(Value::Number).unwrap_or(Value::Null)).collect()
        };
        c.insert("seq".into(), Value::Array(seq));
    } else {
        mul(&mut c, "length");
        mul(&mut c, "height");
        mul(&mut c, "joint");
    }
    clean_real(&Value::Object(c))
}

/// `takeFills(picks, { src, mmPerUnit, replace, mine, fileLib, grads, keepMine, maxMine, maxGrads })`: bring ticked hatch
/// patterns (by name) and gradients (by key) into the maps a person's fills live in. Sizes are scaled by (other unit / this unit).
pub fn take_fills(hatches: &[String], gradients: &[String], src: &Value, cat: &Catalog, o: TakeOpts<'_>) -> Taken {
    let TakeOpts { mm_per_unit, replace, mut mine, mut file_lib, mut grads, keep_mine, max_mine, max_grads } = o;
    let mut out = Taken { scale: 1.0, ..Taken::default() };
    let list = fills_of(src, cat);
    out.scale = fill_scale(src, mm_per_unit);
    let kn = out.scale;
    for name in hatches {
        let Some(p) = list.hatches.iter().find(|h| &h.name == name) else { continue };
        if !p.usable {
            out.unusable.push((name.clone(), p.why.unwrap_or("values")));
            continue;
        }
        let lines: Vec<PatLine> = p
            .lines
            .iter()
            .map(|f| PatLine {
                angle: f.angle,
                x: r9(f.x * kn),
                y: r9(f.y * kn),
                dx: r9(f.dx * kn),
                dy: r9(f.dy * kn),
                dashes: f.dashes.iter().map(|d| r9(d * kn)).collect(),
            })
            .collect();
        let value = FillValue { description: p.description.clone(), lines, real: p.real.as_ref().map(|r| scale_real(r, kn)) };
        let in_mine = mine.as_ref().and_then(|m| m.key_of(name));
        let in_lib = file_lib.as_ref().and_then(|m| m.key_of(name));
        let has = if keep_mine { in_mine.is_some() } else { in_lib.is_some() || in_mine.is_some() };
        if has && !replace {
            out.kept.push(Item { kind: "hatches", name: name.clone() });
            continue;
        }
        if keep_mine && let Some(m) = mine.as_mut() {
            if in_mine.is_none() && m.len() >= max_mine {
                out.full.push(Item { kind: "hatches", name: name.clone() });
                continue;
            }
            m.set(in_mine.as_deref().unwrap_or(name), value.clone());
        }
        if let Some(l) = file_lib.as_mut() {
            l.set(in_lib.as_deref().unwrap_or(name), value);
        }
        let it = Item { kind: "hatches", name: name.clone() };
        if has { out.replaced.push(it) } else { out.added.push(it) }
    }
    for key in gradients {
        let Some(g) = list.gradients.iter().find(|x| &x.key == key) else { continue };
        let Some(grads) = grads.as_mut() else { continue };
        let Some(cg) = clean_gradient(&serde_json::from_str::<Value>(&to_json(&g.gradient)).unwrap_or(Value::Null)) else { continue };
        let at = grads.key_of(&g.name);
        let same = grads.items.iter().any(|(_, v)| grad_key(v) == grad_key(&cg));
        if (at.is_some() || same) && !replace {
            out.kept.push(Item { kind: "gradients", name: g.name.clone() });
            continue;
        }
        if at.is_none() && grads.len() >= max_grads {
            out.full.push(Item { kind: "gradients", name: g.name.clone() });
            continue;
        }
        grads.set(at.as_deref().unwrap_or(&g.name), cg);
        let it = Item { kind: "gradients", name: g.name.clone() };
        if at.is_some() { out.replaced.push(it) } else { out.added.push(it) }
    }
    out
}

/// `checkNoLoop(doc, root)`: a definition that would hold itself (a kept inner block that names the outer one) refuses the
/// whole bring-in. → Err(root) (the JavaScript throws `content.loop` with `block` = root).
pub fn check_no_loop(doc: &Doc, root: &str) -> Result<(), String> {
    fn walk(doc: &Doc, name: &str, root: &str, seen: &mut std::collections::HashSet<String>) -> Result<(), String> {
        let Some(b) = doc.blocks.get(&name.to_string()) else { return Ok(()) };
        for e in b.entities.iter() {
            let Geo::Insert(i) = &e.geo else { continue };
            if i.block.is_empty() {
                continue;
            }
            if i.block == root {
                return Err(root.to_string());
            }
            if seen.insert(i.block.clone()) {
                walk(doc, &i.block, root, seen)?;
            }
        }
        Ok(())
    }
    walk(doc, root, root, &mut std::collections::HashSet::new())
}

/// The empty object (for a caller that builds a source by hand).
pub fn empty_src() -> Value {
    Value::Object(Map::new())
}
