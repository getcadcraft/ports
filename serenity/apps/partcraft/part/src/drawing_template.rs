//! drawing-template.js (0.15 MW.663): a drawing's look kept under a name, to apply to another drawing or start one from (DOM-free):
//! the record, applying it, the browser list, the file (`.pctemplate.json`) and a border read from an SVG file or from a DWG / DXF
//! drawing.
//!
//! `template { name, sheet, portrait, settings, title, margins?, border?, revTable? }`: `settings` are the drawing's own keys in
//! [`SETTING_KEYS`], `title` the title block cells in [`TITLE_KEYS`], `border` a [`crate::drawing_border`] record. Every record is
//! checked by the part file's own reader ([`crate::part::read_drawing`]).
//!
//! Not ported: nothing of the file. [`border_from_svg`] takes what `readSvg` (sketch-svg.js) read, as JSON, because PartCraft's own SVG
//! reader is not in this crate; [`border_from_model`] takes the DWG / DXF model as JSON (the `cc-io-dwg` reader's own output shape).
//! `cleanDxfText` / `cleanMtext` (strokefont.js) are copied here because their Rust home (`cc-io-m3d`) sits in a higher layer.

use crate::drawing_border::{FIELDS, MAX_BORDER_SEGS, MAX_BORDER_TEXTS, MAX_BORDER_WORDS, read_border, same_shape};
use crate::i18n::{F, t};
use crate::{js, jv, part};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::f64::consts::PI;

/// `SETTING_KEYS`.
pub const SETTING_KEYS: [&str; 15] = [
    "projection",
    "standard",
    "lineGroup",
    "font",
    "language",
    "textHeight",
    "labelHeight",
    "lineColors",
    "colors",
    "units",
    "tangent",
    "centers",
    "autoTable",
    "dimEnd",
    "leaderEnd",
];
/// `TITLE_KEYS`.
pub const TITLE_KEYS: [&str; 6] = ["company", "drawnBy", "checkedBy", "approvedBy", "tolerance", "finish"];
/// `STORE_KEY`.
pub const STORE_KEY: &str = "partcraft.drawingTemplates";
/// `FILE_EXT`.
pub const FILE_EXT: &str = ".pctemplate.json";
/// `FILE_VERSION`.
pub const FILE_VERSION: f64 = 1.0;
/// `MAX_TEMPLATES`.
pub const MAX_TEMPLATES: usize = 40;
/// `MAX_NAME`.
pub const MAX_NAME: usize = 60;
/// `MAX_BYTES` (sketch-svg.js): the longest SVG text a border is read from.
pub const MAX_BYTES: usize = 20 * 1024 * 1024;
/// `MAX_CAD_ENTITIES`.
pub const MAX_CAD_ENTITIES: i64 = 100_000;

/// `cleanName(s)`: no control characters, trimmed, at most 60 characters.
pub fn clean_name(s: Option<&Value>) -> String {
    js::slice16(js::trim(&js::strip_ctrl_c1(&js::str_of(s))), MAX_NAME)
}

fn is_objish(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_) | Value::Array(_)))
}
fn defined(v: Option<&Value>) -> bool {
    v.is_some()
}
fn non_nullish(v: Option<&Value>) -> bool {
    !jv::nullish(v)
}

/// `readTemplate(raw)`: a clean template from anything (storage, a file), or None.
pub fn read_template(raw: &Value) -> Option<Value> {
    if !is_objish(Some(raw)) {
        return None;
    }
    let name = clean_name(raw.get("name"));
    if name.is_empty() {
        return None;
    }
    let s = raw.get("settings").filter(|x| is_objish(Some(x)));
    let tt = raw.get("title").filter(|x| is_objish(Some(x)));
    let mut d = jv::obj(vec![("section", Value::Null), ("detail", Value::Null), ("notes", Value::Array(Vec::new()))]);
    for k in SETTING_KEYS {
        if let Some(v) = s.and_then(|s| s.get(k)).filter(|v| non_nullish(Some(v))) {
            jv::set(&mut d, k, v.clone());
        }
    }
    let mut title = jv::obj(vec![]);
    for k in TITLE_KEYS {
        if let Some(v) = tt.and_then(|t| t.get(k)).filter(|v| v.is_string()) {
            jv::set(&mut title, k, v.clone());
        }
    }
    if let Some(l) = tt.and_then(|t| t.get("logo")).filter(|l| is_objish(Some(l))) {
        jv::set(&mut title, "logo", l.clone());
    }
    jv::set(&mut d, "title", title);
    if let Some(v) = raw.get("sheet") {
        jv::set(&mut d, "sheet", v.clone());
    }
    if jv::truthy(raw.get("portrait")) {
        jv::set(&mut d, "portrait", Value::Bool(true));
    }
    for k in ["margins", "border", "revTable"] {
        if jv::truthy(raw.get(k)) {
            jv::set(&mut d, k, raw.get(k).cloned().unwrap_or(Value::Null));
        }
    }
    let r = part::read_drawing(Some(&d)).ok()?;
    let mut settings = jv::obj(vec![]);
    for k in SETTING_KEYS {
        if let Some(v) = r.get(k) {
            jv::set(&mut settings, k, v.clone());
        }
    }
    let sheet = if jv::truthy(r.get("sheet")) { r.get("sheet").cloned().unwrap_or(Value::Null) } else { Value::String("a3".into()) };
    let title = if jv::truthy(r.get("title")) { r.get("title").cloned().unwrap_or(Value::Null) } else { jv::obj(vec![]) };
    let mut out = jv::obj(vec![
        ("name", Value::String(name)),
        ("sheet", sheet),
        ("portrait", Value::Bool(jv::truthy(r.get("portrait")))),
        ("settings", settings),
        ("title", title),
    ]);
    for k in ["margins", "border", "revTable"] {
        if jv::truthy(r.get(k)) {
            jv::set(&mut out, k, r.get(k).cloned().unwrap_or(Value::Null));
        }
    }
    Some(out)
}

/// `fromDrawing(d, name)`: the template this drawing makes, under `name`.
pub fn from_drawing(d: &Value, name: &str) -> Option<Value> {
    let mut raw = jv::obj(vec![("name", Value::String(name.into()))]);
    jv::set(
        &mut raw,
        "sheet",
        if jv::truthy(d.get("sheet")) { d.get("sheet").cloned().unwrap_or(Value::Null) } else { Value::String("a3".into()) },
    );
    jv::set(&mut raw, "portrait", Value::Bool(jv::truthy(d.get("portrait"))));
    jv::set(&mut raw, "settings", d.clone());
    jv::set(&mut raw, "title", if jv::truthy(d.get("title")) { d.get("title").cloned().unwrap_or(Value::Null) } else { jv::obj(vec![]) });
    for k in ["border", "revTable", "margins"] {
        if let Some(v) = d.get(k) {
            jv::set(&mut raw, k, v.clone());
        }
    }
    read_template(&raw)
}

/// `applyTemplate(d, tpl)`: put a template's look on drawing `d` (changed in place). Settings and border are replaced; title cells
/// it has are filled.
pub fn apply_template(d: &mut Value, tpl: &Value) {
    let settings = tpl.get("settings");
    for k in SETTING_KEYS {
        let own = settings.and_then(|s| s.get(k));
        if k == "autoTable" && own.is_none() {
            continue;
        }
        jv::del(d, k);
        if let Some(v) = own {
            jv::set(d, k, v.clone());
        }
    }
    if jv::is_str(tpl.get("sheet"), "a3") {
        jv::del(d, "sheet");
    } else if let Some(s) = tpl.get("sheet") {
        jv::set(d, "sheet", s.clone());
    } else {
        jv::del(d, "sheet");
    }
    if jv::truthy(tpl.get("portrait")) {
        jv::set(d, "portrait", Value::Bool(true));
    } else {
        jv::del(d, "portrait");
    }
    if jv::truthy(tpl.get("margins")) {
        jv::set(d, "margins", tpl.get("margins").cloned().unwrap_or(Value::Null));
    } else {
        jv::del(d, "margins");
    }
    if let Some(tt) = tpl.get("title").and_then(Value::as_object).filter(|o| !o.is_empty()) {
        let mut merged: Map<String, Value> = match d.get("title") {
            Some(Value::Object(o)) if jv::truthy(d.get("title")) => o.clone(),
            _ => Map::new(),
        };
        for (k, v) in tt {
            merged.insert(k.clone(), v.clone());
        }
        jv::set(d, "title", Value::Object(merged));
    }
    if jv::truthy(tpl.get("border")) {
        jv::set(d, "border", tpl.get("border").cloned().unwrap_or(Value::Null));
    } else {
        jv::del(d, "border");
    }
    if jv::truthy(tpl.get("revTable")) {
        jv::set(d, "revTable", tpl.get("revTable").cloned().unwrap_or(Value::Null));
    }
}

/// `newFromTemplate(d, tpl)`: `d` started again from a template (in place): views, dimensions, notes and added sheets go; title
/// block and revisions stay.
pub fn new_from_template(d: &mut Value, tpl: &Value) {
    let keep: Vec<(&str, Value)> =
        ["title", "revisions", "revTable", "status"].iter().filter_map(|k| d.get(*k).map(|v| (*k, v.clone()))).collect();
    let mut fresh =
        jv::obj(vec![("section", Value::Null), ("detail", Value::Null), ("notes", Value::Array(Vec::new())), ("rings", Value::Bool(true))]);
    for (k, v) in keep {
        jv::set(&mut fresh, k, v);
    }
    *d = fresh;
    apply_template(d, tpl);
}

/// `d[k]?.length` is truthy: a non-empty array or string.
fn has_length(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Object(o)) => jv::truthy(o.get("length")),
        _ => false,
    }
}

/// `hasWork(d)`: does the drawing hold anything that starting again would remove?
pub fn has_work(d: &Value) -> bool {
    if !jv::truthy(Some(d)) {
        return false;
    }
    jv::truthy(d.get("section"))
        || jv::truthy(d.get("detail"))
        || jv::truthy(d.get("scale"))
        || ["notes", "views", "dims", "marks", "items", "ordinates", "sheets", "breaks", "breakouts"].iter().any(|k| has_length(d.get(k)))
        || (jv::truthy(d.get("layout"))
            && match d.get("layout") {
                Some(Value::Object(o)) => !o.is_empty(),
                Some(Value::Array(a)) => !a.is_empty(),
                Some(Value::String(s)) => !s.is_empty(),
                _ => false,
            })
}

/// `readList(raw)`: the browser list, each template checked, at most 40, a name once.
pub fn read_list(raw: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for r in jv::arr(Some(raw)).iter().take(MAX_TEMPLATES) {
        if let Some(tpl) = read_template(r)
            && !out.iter().any(|q| q.get("name") == tpl.get("name"))
        {
            out.push(tpl);
        }
    }
    out
}

/// The browser's local storage, as far as the templates use it.
pub trait Storage {
    /// `getItem(key)`.
    fn get_item(&self, key: &str) -> Option<String>;
    /// `setItem(key, value)`; false when it is full or refused.
    fn set_item(&mut self, key: &str, value: &str) -> bool;
}

/// `loadUser(storage)`.
pub fn load_user(storage: Option<&dyn Storage>) -> Vec<Value> {
    let text = storage.and_then(|s| s.get_item(STORE_KEY)).filter(|s| !s.is_empty()).unwrap_or_else(|| "[]".into());
    match jv::parse(&text) {
        Some(v) => read_list(&v),
        None => Vec::new(),
    }
}
/// `saveUser(list, storage)`: false when there is no storage or it refuses (this visit keeps the list).
pub fn save_user(list: &[Value], storage: Option<&mut dyn Storage>) -> bool {
    match storage {
        Some(s) => s.set_item(STORE_KEY, &jv::stringify(&Value::Array(list.to_vec()))),
        None => false,
    }
}

/// `toFileText(list)`.
pub fn to_file_text(list: &[Value]) -> String {
    let v = jv::obj(vec![
        ("app", Value::String("PartCraft".into())),
        ("kind", Value::String("drawing-templates".into())),
        ("version", jv::num(FILE_VERSION)),
        ("templates", Value::Array(list.to_vec())),
    ]);
    jv::stringify_pretty(&v, 1)
}

/// `readFileText(text)`: the templates of a `.pctemplate.json` file; an error with the catalog's words when it is none.
pub fn read_file_text(text: &str) -> Result<Vec<Value>, String> {
    let bad = || t("draw.template.err.file", &[]);
    let Some(j) = jv::parse(text) else { return Err(bad()) };
    if !jv::truthy(Some(&j))
        || !jv::is_str(j.get("kind"), "drawing-templates")
        || !jv::is_str(j.get("app"), "PartCraft")
        || !j.get("templates").is_some_and(Value::is_array)
    {
        return Err(bad());
    }
    let v = j.get("version").map_or(f64::NAN, crate::pattern_skip::to_number);
    if !(v >= 1.0 && v <= FILE_VERSION) {
        return Err(t("draw.template.err.version", &[]));
    }
    let list = read_list(j.get("templates").unwrap_or(&Value::Null));
    if list.is_empty() {
        return Err(bad());
    }
    Ok(list)
}

// ---------------------------------------------------------------- a border from an SVG file
fn r6(v: f64) -> f64 {
    js::round(v * 1e6) / 1e6
}
/// A stroke at least this wide (mm on the sheet) takes the border pen.
const HEAVY: f64 = 0.4;

fn pt(p: Option<&Value>, i: usize) -> f64 {
    p.and_then(|p| p.get(i)).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN)
}

/// `points(q)`: the points of one curve of `readSvg` (line, Bezier, ellipse piece).
fn points(q: &Value) -> Vec<[f64; 2]> {
    let xy = |p: Option<&Value>| [pt(p, 0), pt(p, 1)];
    match jv::s(q, "k") {
        "line" => vec![xy(q.get("a")), xy(q.get("b"))],
        "bez" => {
            let ctrl: Vec<[f64; 2]> = jv::arr(q.get("P")).iter().map(|p| xy(Some(p))).collect();
            (0..25)
                .map(|i| {
                    let s = f64::from(i) / 24.0;
                    let mut p = ctrl.clone();
                    while p.len() > 1 {
                        p = p.iter().skip(1).zip(p.iter()).map(|(b, a)| [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]).collect();
                    }
                    p.first().copied().unwrap_or([f64::NAN, f64::NAN])
                })
                .collect()
        }
        _ => {
            let (t0, t1) = (jv::n(q, "t0"), jv::n(q, "t1"));
            let n = js::max(2.0, ((t1 - t0) / (PI / 36.0) - 1e-9).ceil());
            let (c, u, v) = (q.get("c"), q.get("u"), q.get("v"));
            (0..=js::count(n, 100_000))
                .map(|i| {
                    let a = t0 + (t1 - t0) * js::f(i) / n;
                    [pt(c, 0) + pt(u, 0) * js::cos(a) + pt(v, 0) * js::sin(a), pt(c, 1) + pt(u, 1) * js::cos(a) + pt(v, 1) * js::sin(a)]
                })
                .collect()
        }
    }
}

/// `borderFromSvg(text, W, H, name)` over what `readSvg` read (`svg`, as JSON: `page {w, h}`, `origin`, `strokes [{w, from, to}]`,
/// `curves`, `texts`, `textSkipped`, `skipped`, `fontsNamed` as an array); `text_len` is the file's length in characters. → `{ border,
/// left: { pictures, words, fonts } }`; an error when the file is too big, has no page size, or its shape differs by more than 2 %.
pub fn border_from_svg(text_len: usize, svg: &Value, big_w: f64, big_h: f64, name: &str) -> Result<Value, String> {
    if text_len > MAX_BYTES {
        return Err(t("draw.border.err.big", &[]));
    }
    let page = svg.get("page").filter(|p| jv::truthy(Some(p)));
    let Some(page) = page else { return Err(t("draw.border.err.no_page", &[])) };
    let (pw, ph) = (jv::n(page, "w"), jv::n(page, "h"));
    if !same_shape(pw, ph, big_w, big_h) {
        let f1 = |x: f64| F::N(js::fixed_num(x, 1));
        return Err(t("draw.border.err.shape", &[("w", f1(pw)), ("h", f1(ph)), ("W", f1(big_w)), ("H", f1(big_h))]));
    }
    let (kx, ky) = (big_w / pw, big_h / ph);
    let k = js::min(kx, ky);
    let (o0, o1) = (pt(svg.get("origin"), 0), pt(svg.get("origin"), 1));
    let xx = |x: f64| r6((x + o0) * kx);
    let yy = |y: f64| r6((y + o1 + ph) * ky);
    let mut wide = std::collections::HashSet::new();
    for s in jv::arr(svg.get("strokes")) {
        if jv::n(s, "w") * k >= HEAVY {
            let (from, to) = (jv::n(s, "from"), jv::n(s, "to"));
            let mut i = from;
            while i < to && wide.len() < 100_000_000 {
                wide.insert(js::i64_of(i));
                i += 1.0;
            }
        }
    }
    let mut lines: Vec<Value> = Vec::new();
    for (i, q) in jv::arr(svg.get("curves")).iter().enumerate() {
        let p = points(q);
        for j in 1..p.len() {
            if lines.len() >= MAX_BORDER_SEGS {
                return Err(t("draw.border.err.lines", &[("max", F::N(js::f(MAX_BORDER_SEGS)))]));
            }
            let (a, b) = (p.get(j - 1).copied().unwrap_or([f64::NAN; 2]), p.get(j).copied().unwrap_or([f64::NAN; 2]));
            let heavy = wide.contains(&i64::try_from(i).unwrap_or(-1));
            lines.push(Value::Array(vec![
                jv::num(xx(a[0])),
                jv::num(yy(a[1])),
                jv::num(xx(b[0])),
                jv::num(yy(b[1])),
                jv::num(if heavy { 1.0 } else { 0.0 }),
            ]));
        }
    }
    let all_texts = jv::arr(svg.get("texts"));
    let texts: Vec<Value> = all_texts
        .iter()
        .take(MAX_BORDER_TEXTS)
        .map(|q| {
            let mut o = jv::obj(vec![
                ("x", jv::num(xx(jv::n(q, "x")))),
                ("y", jv::num(yy(jv::n(q, "y")))),
                ("size", jv::num(r6(jv::n(q, "em") * k))),
                ("text", q.get("text").cloned().unwrap_or(Value::Null)),
                (
                    "anchor",
                    Value::String(
                        match jv::s(q, "align") {
                            "center" => "middle",
                            "right" => "end",
                            _ => "start",
                        }
                        .into(),
                    ),
                ),
            ]);
            if jv::truthy(q.get("bold")) {
                jv::set(&mut o, "bold", Value::Bool(true));
            }
            if js::abs(jv::n(q, "angle")) > 1e-9 {
                jv::set(&mut o, "rot", jv::num(r6(jv::n(q, "angle"))));
            }
            o
        })
        .collect();
    let border = read_border(&jv::obj(vec![
        ("name", Value::String(name.into())),
        ("w", jv::num(big_w)),
        ("h", jv::num(big_h)),
        ("lines", Value::Array(lines)),
        ("texts", Value::Array(texts)),
    ]));
    let Some(border) = border else { return Err(t("draw.border.err.empty", &[])) };
    let skipped_words: f64 = svg
        .get("textSkipped")
        .and_then(Value::as_object)
        .map_or(0.0, |o| o.values().map(|v| jv::n(&jv::obj(vec![("n", v.clone())]), "n")).sum());
    let words = skipped_words + js::max(0.0, js::f(all_texts.len()) - js::f(MAX_BORDER_TEXTS));
    let pictures = if jv::truthy(svg.get("skipped").and_then(|s| s.get("image"))) {
        jv::n(svg.get("skipped").unwrap_or(&Value::Null), "image")
    } else {
        0.0
    };
    Ok(jv::obj(vec![
        ("border", border),
        (
            "left",
            jv::obj(vec![
                ("pictures", jv::num(pictures)),
                ("words", jv::num(words)),
                ("fonts", svg.get("fontsNamed").cloned().unwrap_or(Value::Null)),
            ]),
        ),
    ]))
}

// ---------------------------------------------------------------- a border from a DWG or DXF drawing (0.15 MW.749)
/// `$INSUNITS` → millimeters per unit (index 0 is "no unit").
const CAD_UNIT_MM: [Option<f64>; 17] = [
    None,
    Some(25.4),
    Some(304.8),
    Some(1609344.0),
    Some(1.0),
    Some(10.0),
    Some(1000.0),
    Some(1e6),
    Some(25.4e-6),
    Some(0.0254),
    Some(914.4),
    Some(1e-7),
    Some(1e-6),
    Some(0.001),
    Some(100.0),
    Some(1e4),
    Some(1e5),
];
/// Cap height of the sheet font as a part of its size: a drawing's text height is the cap height.
const CAP: f64 = 0.718;
/// mm left round a border that has to be scaled.
const CAD_MARGIN: f64 = 10.0;
const TAU: f64 = 2.0 * PI;

type M6 = [f64; 6];
/// `mulM(m, n)`.
pub fn mul_m(m: &M6, n: &M6) -> M6 {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}
/// `apM(m, x, y)`.
pub fn ap_m(m: &M6, x: f64, y: f64) -> [f64; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}
/// `isFrame(e)`: an entity that is drawn and is not a viewport.
pub fn is_frame(e: &Value) -> bool {
    !jv::truthy(e.get("invisible")) && !jv::is_str(e.get("type"), "VIEWPORT")
}

fn flag(v: Option<&Value>, mask: i64) -> bool {
    jv::as_num(v).is_some_and(|x| x.is_finite() && (js::i64_of(x) & mask) != 0)
}
fn or0(v: Option<&Value>) -> f64 {
    match jv::as_num(v) {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => 0.0,
    }
}
fn starts_ci(name: &Value, prefix: &str) -> bool {
    js::lower(&js::string_of(Some(name))).starts_with(prefix)
}

/// `cadSpace(model)`: the space the border is read from: the layout that holds drawing things (a title block usually lives there),
/// else model → (the block, the layout JSON or None).
pub fn cad_space(model: &Value) -> (Option<&Value>, Option<Value>) {
    let blocks = jv::arr(model.get("blocks"));
    let mut best: Option<(&Value, usize)> = None;
    for b in blocks.iter().filter(|b| starts_ci(b.get("name").unwrap_or(&Value::Null), "*paper_space")) {
        let es = jv::arr(b.get("entities"));
        let n = es.iter().filter(|e| is_frame(e)).count();
        let solid = es.iter().any(|e| is_frame(e) && jv::is_str(e.get("type"), "INSERT"));
        if (solid || n >= 4) && best.is_none_or(|(_, m)| n > m) {
            best = Some((b, n));
        }
    }
    if let Some((b, _)) = best {
        let rec = b.get("record");
        let layout = jv::arr(model.get("layouts"))
            .iter()
            .find(|l| jv::strict_eq(l.get("block"), rec))
            .cloned()
            .unwrap_or_else(|| jv::obj(vec![("name", b.get("name").cloned().unwrap_or(Value::Null))]));
        return (Some(b), Some(layout));
    }
    (blocks.iter().find(|b| js::lower(&js::string_of(b.get("name"))) == "*model_space"), None)
}

struct Seg {
    a: [f64; 2],
    b: [f64; 2],
    heavy: bool,
    width: f64,
}
struct Arc {
    m: M6,
    c: [f64; 2],
    r: f64,
    a0: f64,
    sweep: f64,
    heavy: bool,
    width: f64,
}
struct Word {
    x: f64,
    y: f64,
    h: f64,
    rot: f64,
    text: String,
    anchor: &'static str,
}
#[derive(Clone)]
struct Ctx {
    depth: i64,
    layer: Option<String>,
    weight: f64,
}

/// `arcPoints(q, n)`: flatten an arc or ellipse piece (block coordinates), then through `m`.
fn arc_points(q: &Arc, n: f64) -> Vec<[f64; 2]> {
    (0..=js::count(n, 1_000_000))
        .map(|i| {
            let a = q.a0 + q.sweep * js::f(i) / n;
            ap_m(&q.m, q.c[0] + q.r * js::cos(a), q.c[1] + q.r * js::sin(a))
        })
        .collect()
}

/// `cleanDxfText(s)` (strokefont.js): %%nnn (a character code), %%d °, %%p ±, %%c Ø, %%% %, %%u / %%o dropped.
pub fn clean_dxf_text(s: &str) -> String {
    if !s.contains("%%") {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let mut last = 0usize;
    while i < b.len() {
        if b.get(i) == Some(&b'%') && b.get(i.saturating_add(1)) == Some(&b'%') {
            let c0 = b.get(i.saturating_add(2)).copied();
            let three = b.get(i.saturating_add(2)..i.saturating_add(5));
            let rep: Option<(String, usize)> = if let Some(d) = three.filter(|d| d.iter().all(u8::is_ascii_digit)) {
                let n = d.iter().fold(0u32, |a, &c| a.saturating_mul(10).saturating_add(u32::from(c.saturating_sub(b'0'))));
                Some((char::from_u32(n).unwrap_or('\u{FFFD}').to_string(), 5))
            } else {
                match c0 {
                    Some(b'd' | b'D') => Some(("°".into(), 3)),
                    Some(b'p' | b'P') => Some(("±".into(), 3)),
                    Some(b'c' | b'C') => Some(("Ø".into(), 3)),
                    Some(b'%') => Some(("%".into(), 3)),
                    Some(b'u' | b'U' | b'o' | b'O') => Some((String::new(), 3)),
                    _ => None,
                }
            };
            if let Some((r, n)) = rep {
                out.push_str(s.get(last..i).unwrap_or(""));
                out.push_str(&r);
                i = i.saturating_add(n);
                last = i;
                continue;
            }
        }
        i = i.saturating_add(1);
    }
    out.push_str(s.get(last..).unwrap_or(""));
    out
}

fn replace_all(s: &str, mut at: impl FnMut(&str, usize) -> Option<(String, usize)>) -> String {
    let mut out = String::with_capacity(s.len());
    let (mut i, mut last) = (0usize, 0usize);
    while i < s.len() {
        if !s.is_char_boundary(i) {
            i = i.saturating_add(1);
            continue;
        }
        if let Some((r, n)) = at(s, i) {
            out.push_str(s.get(last..i).unwrap_or(""));
            out.push_str(&r);
            i = i.saturating_add(n.max(1));
            last = i;
        } else {
            i = i.saturating_add(1);
        }
    }
    out.push_str(s.get(last..).unwrap_or(""));
    out
}

/// `cleanMtext(s)` (strokefont.js): MTEXT value → plain text with "\n" between lines.
pub fn clean_mtext(s: &str) -> String {
    let t1 = if s.contains("\\U+") {
        let mut units: Vec<u16> = Vec::with_capacity(s.len());
        let b = s.as_bytes();
        let (mut i, mut last) = (0usize, 0usize);
        while i < b.len() {
            if b.get(i..i.saturating_add(3)) == Some(b"\\U+")
                && let Some(h) = b.get(i.saturating_add(3)..i.saturating_add(7)).filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            {
                units.extend(s.get(last..i).unwrap_or("").encode_utf16());
                let v = h.iter().fold(0u16, |a, &c| {
                    a.wrapping_mul(16).wrapping_add(u16::try_from(char::from(c).to_digit(16).unwrap_or(0)).unwrap_or(0))
                });
                units.push(v);
                i = i.saturating_add(7);
                last = i;
                continue;
            }
            i = i.saturating_add(1);
        }
        units.extend(s.get(last..).unwrap_or("").encode_utf16());
        String::from_utf16_lossy(&units)
    } else {
        s.to_string()
    };
    let t2 = replace_all(&t1, |s, i| {
        let rest = s.get(i..)?.strip_prefix("\\S")?;
        let semi = rest.find(';')?;
        let k = rest.get(..semi)?.find(['^', '/', '#'])?;
        Some((format!("{}/{}", rest.get(..k)?, rest.get(k.saturating_add(1)..semi)?), semi.saturating_add(3)))
    });
    let t3 = replace_all(&t2, |s, i| {
        let rest = s.get(i..)?;
        let mut ch = rest.chars();
        if ch.next()? != '\\' {
            return None;
        }
        let code = ch.next()?;
        if !"fFcCHhWwTtQqAapP".contains(code) {
            return None;
        }
        let body = rest.get(2..)?;
        let stop = body.find([';', '\\'])?;
        if body.as_bytes().get(stop) != Some(&b';') {
            return None;
        }
        let m = rest.get(..stop.saturating_add(3))?;
        Some((if m == "\\P;" { "\n".into() } else { String::new() }, m.len()))
    });
    let t4 = t3.replace("\\P", "\n").replace("\\~", " ");
    let t5 = replace_all(&t4, |s, i| {
        let rest = s.get(i..)?;
        let mut ch = rest.chars();
        if ch.next()? != '\\' {
            return None;
        }
        let c = ch.next()?;
        "LlOoKkNX".contains(c).then(|| (String::new(), 2))
    });
    let t6 = t5.replace("\\\\", "\u{1}").replace("\\{", "\u{2}").replace("\\}", "\u{3}");
    let t7: String = t6.chars().filter(|&c| c != '{' && c != '}').collect();
    let t8 = t7.replace('\u{1}', "\\").replace('\u{2}', "{").replace('\u{3}', "}");
    clean_dxf_text(&t8)
}

/// `value.replace(FIELD_RE, '\\{$1\\}')` with `FIELD_RE = (?<!\\)\{(FIELDS|(?:prop|param):[^{}\\;]*)\}`: a field name keeps its braces
/// through `cleanMtext`.
fn protect_fields(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let (mut i, mut last) = (0usize, 0usize);
    while i < s.len() {
        if !s.is_char_boundary(i) {
            i = i.saturating_add(1);
            continue;
        }
        let rest = s.get(i..).unwrap_or("");
        let prev_slash = s.get(..i).is_some_and(|p| p.ends_with('\\'));
        let hit = if prev_slash {
            None
        } else {
            rest.strip_prefix('{').and_then(|r| {
                if let Some(f) = FIELDS.iter().find(|f| r.strip_prefix(**f).is_some_and(|x| x.starts_with('}'))) {
                    return Some(f.len());
                }
                let tail = ["prop:", "param:"].iter().find_map(|p| r.strip_prefix(p).map(|t| (p.len(), t)))?;
                let m = tail.1.bytes().take_while(|c| !matches!(*c, b'{' | b'}' | b'\\' | b';')).count();
                (tail.1.as_bytes().get(m) == Some(&b'}')).then(|| tail.0.saturating_add(m))
            })
        };
        if let Some(n) = hit {
            out.push_str(s.get(last..i).unwrap_or(""));
            out.push_str("\\{");
            out.push_str(rest.get(1..n.saturating_add(1)).unwrap_or(""));
            out.push_str("\\}");
            i = i.saturating_add(n).saturating_add(2);
            last = i;
        } else {
            i = i.saturating_add(1);
        }
    }
    out.push_str(s.get(last..).unwrap_or(""));
    out
}

struct Walker<'a> {
    blocks: HashMap<String, &'a Value>,
    layers: HashMap<String, &'a Value>,
    styles: HashMap<String, &'a Value>,
    fonts: Vec<String>,
    lines: Vec<Seg>,
    arcs: Vec<Arc>,
    texts: Vec<Word>,
    budget: i64,
    segs: usize,
    hatch: f64,
    picture: f64,
    dimension: f64,
    fill: f64,
    viewport: f64,
    hidden: f64,
    tilted: f64,
    words: f64,
    other: Map<String, Value>,
}

fn too_many() -> String {
    t("draw.border.err.cad_lines", &[("max", F::N(js::f(MAX_BORDER_SEGS)))])
}
fn too_many_entities() -> String {
    t("draw.border.err.cad_entities", &[("max", F::N(100_000.0))])
}
fn xy(v: Option<&Value>) -> [f64; 2] {
    [v.map_or(f64::NAN, |v| jv::n(v, "x")), v.map_or(f64::NAN, |v| jv::n(v, "y"))]
}
fn dir_size(m: &M6, dx: f64, dy: f64, h: f64) -> (f64, f64) {
    let d = [m[0] * dx + m[2] * dy, m[1] * dx + m[3] * dy];
    let upv = [-m[0] * dy + m[2] * dx, -m[1] * dy + m[3] * dx];
    let len = js::hypot2(d[0], d[1]);
    (h * js::abs(d[0] * upv[1] - d[1] * upv[0]) / (if len == 0.0 || len.is_nan() { 1.0 } else { len }), js::atan2(d[1], d[0]))
}

impl<'a> Walker<'a> {
    fn add_text(&mut self, q: Word) -> Result<(), String> {
        if self.texts.len() >= MAX_BORDER_TEXTS {
            return Err(t("draw.border.err.cad_texts", &[("max", F::N(js::f(MAX_BORDER_TEXTS)))]));
        }
        self.texts.push(q);
        Ok(())
    }
    fn line(&mut self, m: &M6, a: [f64; 2], b: [f64; 2], heavy: bool, width: f64) -> Result<(), String> {
        let (p, q) = (ap_m(m, a[0], a[1]), ap_m(m, b[0], b[1]));
        if js::hypot2(q[0] - p[0], q[1] - p[1]) < 1e-9 {
            return Ok(());
        }
        self.segs = self.segs.saturating_add(1);
        if self.segs > MAX_BORDER_SEGS {
            return Err(too_many());
        }
        self.lines.push(Seg { a: p, b: q, heavy, width });
        Ok(())
    }
    fn arc(&mut self, m: &M6, c: [f64; 2], r: f64, a0: f64, sweep: f64, heavy: bool, width: f64) -> Result<(), String> {
        if !(r > 0.0) || !(sweep > 0.0) {
            return Ok(());
        }
        if self.arcs.len() >= MAX_BORDER_SEGS {
            return Err(too_many());
        }
        self.arcs.push(Arc { m: *m, c, r, a0, sweep, heavy, width });
        Ok(())
    }
    fn weight(&self, e: &Value, ctx: &Ctx) -> f64 {
        let w = if jv::nullish(e.get("lineweight")) { -1.0 } else { jv::as_num(e.get("lineweight")).unwrap_or(f64::NAN) };
        if w == -2.0 {
            return ctx.weight;
        }
        if w == -1.0 {
            let layer = layer_of(e, ctx);
            let l = layer.as_ref().and_then(|l| self.layers.get(l));
            return l
                .and_then(|l| l.get("lineweight"))
                .filter(|v| !jv::nullish(Some(v)))
                .map_or(-3.0, |v| jv::as_num(Some(v)).unwrap_or(f64::NAN));
        }
        w
    }
    fn note_font(&mut self, e: &Value) {
        let style = e.get("style").map(|s| js::string_of(Some(s)));
        if let Some(f) = style.and_then(|s| self.styles.get(&s).and_then(|s| s.get("font"))).filter(|f| jv::truthy(Some(f))) {
            let f = js::str_of(Some(f));
            if !self.fonts.contains(&f) {
                self.fonts.push(f);
            }
        }
    }
    /// A TEXT, ATTRIB or ATTDEF. `value` is what it shows.
    fn word(&mut self, e: &Value, m: &M6, value: &str) -> Result<(), String> {
        let h = jv::n(e, "height");
        let rot = or0(e.get("rotation"));
        let clean = clean_dxf_text(value);
        if js::trim(&clean).is_empty() {
            return Ok(());
        }
        if !(h > 0.0) {
            self.words += 1.0;
            return Ok(());
        }
        let (h_a, v_a) = (or0(e.get("hAlign")), or0(e.get("vAlign")));
        let aligned = (h_a != 0.0 || v_a != 0.0) && h_a != 3.0 && h_a != 5.0 && jv::truthy(e.get("align"));
        let at = xy(if aligned { e.get("align") } else { e.get("insert") });
        let down = if h_a == 4.0 || v_a == 2.0 {
            0.5
        } else if v_a == 3.0 {
            1.0
        } else if v_a == 1.0 {
            -0.25
        } else {
            0.0
        };
        let (dx, dy) = (js::cos(rot), js::sin(rot));
        let p = ap_m(m, at[0] + dy * h * down, at[1] - dx * h * down);
        let (size, a) = dir_size(m, dx, dy, h);
        let anchor = if h_a == 1.0 || h_a == 4.0 {
            "middle"
        } else if h_a == 2.0 {
            "end"
        } else {
            "start"
        };
        self.add_text(Word { x: p[0], y: p[1], h: size, rot: a, text: clean, anchor })?;
        self.note_font(e);
        Ok(())
    }
    fn mtext(&mut self, e: &Value, m: &M6) -> Result<(), String> {
        let h = jv::n(e, "height");
        let raw = clean_mtext(&protect_fields(&js::str_of(e.get("value"))));
        if js::trim(&raw).is_empty() {
            return Ok(());
        }
        if !(h > 0.0) {
            self.words += 1.0;
            return Ok(());
        }
        let x = if jv::truthy(e.get("xAxis")) { xy(e.get("xAxis")) } else { [1.0, 0.0] };
        let len = js::hypot2(x[0], x[1]);
        let len = if len == 0.0 || len.is_nan() { 1.0 } else { len };
        let (dx, dy) = (x[0] / len, x[1] / len);
        let width = jv::n(e, "width");
        let per = if width > 0.0 { js::max(1.0, (width / (h / CAP * 0.5)).floor()) } else { f64::INFINITY };
        let mut rows: Vec<String> = Vec::new();
        for para in raw.split('\n') {
            if js::f(js::len16(para)) <= per * 1.15 {
                rows.push(para.to_string());
                continue;
            }
            let mut row = String::new();
            for w in para.split(' ') {
                if !row.is_empty() && js::f(js::len16(&format!("{row} {w}"))) > per {
                    rows.push(std::mem::take(&mut row));
                    row = w.to_string();
                } else if row.is_empty() {
                    row = w.to_string();
                } else {
                    row = format!("{row} {w}");
                }
            }
            rows.push(row);
        }
        let step = h * 5.0 / 3.0 * (if or0(e.get("lineSpacing")) == 0.0 { 1.0 } else { or0(e.get("lineSpacing")) });
        let total = h + step * (js::f(rows.len()) - 1.0);
        let attach = if or0(e.get("attach")) == 0.0 { 1.0 } else { or0(e.get("attach")) };
        let col = (attach - 1.0) % 3.0;
        let band = ((attach - 1.0) / 3.0).floor();
        let first = if band == 0.0 {
            -h
        } else if band == 1.0 {
            total / 2.0 - h
        } else {
            total - h
        };
        let (size, a) = dir_size(m, dx, dy, h);
        let ins = xy(e.get("insert"));
        for (i, text) in rows.into_iter().enumerate() {
            if js::trim(&text).is_empty() {
                continue;
            }
            let up = first - step * js::f(i);
            let p = ap_m(m, ins[0] - dy * up, ins[1] + dx * up);
            let anchor = if col == 1.0 {
                "middle"
            } else if col == 2.0 {
                "end"
            } else {
                "start"
            };
            self.add_text(Word { x: p[0], y: p[1], h: size, rot: a, text, anchor })?;
        }
        self.note_font(e);
        Ok(())
    }
    /// An attribute's words: a tag that names a title block field is filled from the drawing, else its own value.
    fn attribute(&mut self, e: &Value, m: &M6) -> Result<(), String> {
        let raw = if jv::truthy(e.get("tag")) { js::str_of(e.get("tag")) } else { String::new() };
        let lowered = js::lower(js::trim(&raw));
        let mut tag = String::new();
        let mut in_run = false;
        for c in lowered.chars() {
            if c == ' ' || c == '-' {
                if !in_run {
                    tag.push('_');
                }
                in_run = true;
            } else {
                in_run = false;
                tag.push(c);
            }
        }
        let value = if FIELDS.contains(&tag.as_str()) {
            format!("{{{tag}}}")
        } else if jv::truthy(e.get("value")) {
            js::str_of(e.get("value"))
        } else if let Some(v) = e.get("mtext").and_then(|m| m.get("value")).filter(|v| jv::truthy(Some(v))) {
            js::str_of(Some(v))
        } else {
            String::new()
        };
        self.word(e, m, &value)
    }

    fn walk(&mut self, entities: &[&'a Value], tm: &M6, ctx: &Ctx) -> Result<(), String> {
        for &e in entities {
            self.budget = self.budget.saturating_sub(1);
            if self.budget < 0 {
                return Err(too_many_entities());
            }
            if jv::truthy(e.get("invisible")) {
                continue;
            }
            let layer = layer_of(e, ctx);
            let ty = js::str_of(e.get("type"));
            let l = layer.as_ref().and_then(|l| self.layers.get(l)).copied();
            let is_insert = ty == "INSERT" || ty == "MINSERT";
            if let Some(l) = l
                && (jv::truthy(l.get("frozen")) || (!is_insert && (jv::truthy(l.get("off")) || l.get("plot") == Some(&Value::Bool(false)))))
            {
                if ty != "VIEWPORT" {
                    self.hidden += 1.0;
                }
                continue;
            }
            let ex = e.get("extrusion").filter(|x| jv::truthy(Some(x)));
            let flat = ex.is_none_or(|x| js::abs(jv::n(x, "x")) < 1e-9 && js::abs(jv::n(x, "y")) < 1e-9);
            let mirror = ex.is_some_and(|x| flat && jv::n(x, "z") < 0.0) && !["LINE", "MTEXT", "SPLINE", "ELLIPSE"].contains(&ty.as_str());
            let mm = if mirror { mul_m(tm, &[-1.0, 0.0, 0.0, 1.0, 0.0, 0.0]) } else { *tm };
            if !flat && ty != "LINE" {
                self.tilted += 1.0;
                continue;
            }
            let lw = self.weight(e, ctx);
            let heavy = lw >= HEAVY * 100.0;
            if is_insert {
                let b = self.blocks.get(&js::upper(&js::string_of(e.get("block")))).copied();
                let Some(b) = b.filter(|b| ctx.depth < 8 && !flag(b.get("flags"), 4)) else {
                    bump(&mut self.other, "INSERT");
                    continue;
                };
                let sc = |k: &str| {
                    e.get("scale")
                        .and_then(|s| s.get(k))
                        .filter(|v| !jv::nullish(Some(v)))
                        .map_or(1.0, |v| jv::as_num(Some(v)).unwrap_or(f64::NAN))
                };
                let (sx, sy) = (sc("x"), sc("y"));
                let rot = or0(e.get("rotation"));
                let (c, s) = (js::cos(rot), js::sin(rot));
                let base = if jv::truthy(b.get("base")) { xy(b.get("base")) } else { [0.0, 0.0] };
                let multi = ty == "MINSERT";
                let cols = if multi { js::max(1.0, jv::n(e, "cols")) } else { 1.0 };
                let rows = if multi { js::max(1.0, jv::n(e, "rows")) } else { 1.0 };
                let ins = xy(e.get("insert"));
                let mut r = 0.0;
                while r < rows {
                    let mut q = 0.0;
                    while q < cols {
                        self.budget = self.budget.saturating_sub(1);
                        if self.budget < 0 {
                            return Err(too_many_entities());
                        }
                        let (ox, oy) = (q * or0(e.get("colSpacing")), r * or0(e.get("rowSpacing")));
                        let mut own: M6 = [c * sx, s * sx, -s * sy, c * sy, 0.0, 0.0];
                        own[4] = ins[0] + c * ox - s * oy - (own[0] * base[0] + own[2] * base[1]);
                        own[5] = ins[1] + s * ox + c * oy - (own[1] * base[0] + own[3] * base[1]);
                        let inner: Vec<&'a Value> = jv::arr(b.get("entities"))
                            .iter()
                            .filter(|q2| !jv::is_str(q2.get("type"), "ATTDEF") || flag(q2.get("flags"), 2))
                            .collect();
                        let sub = Ctx { depth: ctx.depth.saturating_add(1), layer: layer.clone(), weight: lw };
                        self.walk(&inner, &mul_m(&mm, &own), &sub)?;
                        q += 1.0;
                    }
                    r += 1.0;
                }
                for a in jv::arr(e.get("attribs")) {
                    if !jv::truthy(a.get("invisible")) && !flag(a.get("flags"), 1) {
                        self.attribute(a, tm)?;
                    }
                }
                continue;
            }
            match ty.as_str() {
                "LINE" => self.line(tm, xy(e.get("start")), xy(e.get("end")), heavy, 0.0)?,
                "CIRCLE" => self.arc(&mm, xy(e.get("center")), jv::n(e, "radius"), 0.0, TAU, heavy, 0.0)?,
                "ARC" => {
                    let mut sweep = (jv::n(e, "endAngle") - jv::n(e, "startAngle")) % TAU;
                    if sweep <= 0.0 {
                        sweep += TAU;
                    }
                    self.arc(&mm, xy(e.get("center")), jv::n(e, "radius"), jv::n(e, "startAngle"), sweep, heavy, 0.0)?;
                }
                "LWPOLYLINE" | "POLYLINE_2D" | "POLYLINE_3D" => {
                    let vs = jv::arr(e.get("vertices"));
                    let n = if jv::truthy(e.get("closed")) { vs.len() } else { vs.len().saturating_sub(1) };
                    for i in 0..n {
                        let (Some(a), Some(b)) = (vs.get(i), vs.get(js::rem(i.saturating_add(1), vs.len()))) else { break };
                        let width = js::max(js::max(or0(e.get("constantWidth")), or0(a.get("startWidth"))), or0(a.get("endWidth")));
                        let bulge = if ty == "POLYLINE_3D" { 0.0 } else { or0(a.get("bulge")) };
                        let (ax, ay, bx, by) = (jv::n(a, "x"), jv::n(a, "y"), jv::n(b, "x"), jv::n(b, "y"));
                        let d = js::hypot2(bx - ax, by - ay);
                        if js::abs(bulge) < 1e-9 || d < 1e-12 {
                            self.line(&mm, [ax, ay], [bx, by], heavy, width)?;
                            continue;
                        }
                        let off = (1.0 - bulge * bulge) / (4.0 * bulge);
                        let c = [(ax + bx) / 2.0 - (by - ay) * off, (ay + by) / 2.0 + (bx - ax) * off];
                        let from = if bulge > 0.0 { [ax, ay] } else { [bx, by] };
                        self.arc(
                            &mm,
                            c,
                            d * (1.0 + bulge * bulge) / (4.0 * js::abs(bulge)),
                            js::atan2(from[1] - c[1], from[0] - c[0]),
                            4.0 * js::atan(js::abs(bulge)),
                            heavy,
                            width,
                        )?;
                    }
                }
                "TEXT" => self.word(e, &mm, &js::str_of(e.get("value")))?,
                "ATTRIB" => self.attribute(e, &mm)?,
                "ATTDEF" => {
                    if ctx.depth != 0 {
                        self.word(e, &mm, &js::str_of(e.get("value")))?;
                    } else {
                        self.attribute(e, &mm)?;
                    }
                }
                "MTEXT" => self.mtext(e, tm)?,
                "HATCH" => self.hatch += 1.0,
                "IMAGE" | "OLE2FRAME" | "PDFUNDERLAY" => self.picture += 1.0,
                "SOLID" | "TRACE" | "WIPEOUT" => self.fill += 1.0,
                "VIEWPORT" => {
                    if jv::as_num(e.get("id")) != Some(1.0) {
                        self.viewport += 1.0;
                    }
                }
                "POINT" => {}
                other => {
                    if other.starts_with("DIMENSION") || other == "ARC_DIMENSION" {
                        self.dimension += 1.0;
                    } else {
                        let name = if other == "UNKNOWN" && jv::truthy(e.get("dxfName")) {
                            js::str_of(e.get("dxfName"))
                        } else {
                            other.to_string()
                        };
                        bump(&mut self.other, &name);
                    }
                }
            }
        }
        Ok(())
    }
}

fn bump(o: &mut Map<String, Value>, k: &str) {
    let n = o.get(k).and_then(Value::as_f64).unwrap_or(0.0) + 1.0;
    o.insert(k.to_string(), jv::num(n));
}
/// `e.layer === '0' && ctx.layer ? ctx.layer : e.layer`.
fn layer_of(e: &Value, ctx: &Ctx) -> Option<String> {
    match e.get("layer") {
        Some(Value::String(s)) if s == "0" && ctx.layer.as_ref().is_some_and(|l| !l.is_empty()) => ctx.layer.clone(),
        Some(Value::String(s)) => Some(s.clone()),
        Some(v) if !v.is_null() => Some(js::string_of(Some(v))),
        _ => None,
    }
}

/// `borderFromModel(model, W, H, name)`: the border a drawing (a DWG or DXF model as JSON: `blocks`, `layouts`, `header`, `tables`)
/// makes on a W × H sheet (mm) → `{ border, scale, centred, unitless, layout, left: { hatch, picture, dimension, fill, viewport,
/// hidden, tilted, words, other: { TYPE: n }, fonts: [] } }`. Real size when the drawing fits the sheet, else scaled to it with a
/// 10 mm margin. An error over the limits or when nothing can be used.
pub fn border_from_model(model: &Value, big_w: f64, big_h: f64, name: &str) -> Result<Value, String> {
    if !model.get("blocks").is_some_and(Value::is_array) {
        return Err(t("draw.border.err.cad_empty", &[]));
    }
    let (block, layout) = cad_space(model);
    let units = jv::as_num(model.get("header").and_then(|h| h.get("INSUNITS")))
        .filter(|x| *x != 0.0 && !x.is_nan())
        .and_then(|x| usize::try_from(js::i64_of(x)).ok().filter(|_| x == x.trunc()))
        .and_then(|i| CAD_UNIT_MM.get(i).copied().flatten());
    let paper = layout.as_ref().and_then(|l| l.get("paper")).filter(|p| jv::truthy(Some(p)));
    let unit: Option<f64> = units.or_else(|| {
        paper.filter(|p| jv::n(p, "w") > 0.0).map(|p| {
            if jv::n(p, "units") == 1.0 {
                1.0
            } else if jv::n(p, "units") == 0.0 {
                25.4
            } else {
                1.0
            }
        })
    });
    let k = unit.unwrap_or(1.0);
    let mut w = Walker {
        blocks: HashMap::new(),
        layers: HashMap::new(),
        styles: HashMap::new(),
        fonts: Vec::new(),
        lines: Vec::new(),
        arcs: Vec::new(),
        texts: Vec::new(),
        budget: MAX_CAD_ENTITIES,
        segs: 0,
        hatch: 0.0,
        picture: 0.0,
        dimension: 0.0,
        fill: 0.0,
        viewport: 0.0,
        hidden: 0.0,
        tilted: 0.0,
        words: 0.0,
        other: Map::new(),
    };
    for b in jv::arr(model.get("blocks")) {
        w.blocks.insert(js::upper(&js::string_of(b.get("name"))), b);
    }
    let tables = model.get("tables");
    for l in jv::arr(tables.and_then(|t| t.get("layers"))) {
        w.layers.insert(js::string_of(l.get("name")), l);
    }
    for s in jv::arr(tables.and_then(|t| t.get("styles"))) {
        w.styles.insert(js::string_of(s.get("name")), s);
    }
    if let Some(b) = block {
        let es: Vec<&Value> = jv::arr(b.get("entities")).iter().collect();
        w.walk(&es, &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &Ctx { depth: 0, layer: None, weight: -3.0 })?;
    }

    // ---- the size: extents in millimeters, then real size when it fits the sheet, else fitted
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut grow = |p: [f64; 2]| {
        if p[0].is_finite() && p[1].is_finite() {
            x0 = js::min(x0, p[0] * k);
            y0 = js::min(y0, p[1] * k);
            x1 = js::max(x1, p[0] * k);
            y1 = js::max(y1, p[1] * k);
        }
    };
    for g in &w.lines {
        grow(g.a);
        grow(g.b);
    }
    for q in &w.arcs {
        for p in arc_points(q, js::max(2.0, (q.sweep / (PI / 36.0)).ceil())) {
            grow(p);
        }
    }
    for q in &w.texts {
        grow([q.x, q.y]);
        grow([q.x, q.y + q.h]);
    }
    if !(x1 >= x0) {
        return Err(t("draw.border.err.cad_empty", &[]));
    }
    let (ew, eh) = (x1 - x0, y1 - y0);
    let as_is = ew <= big_w + 0.5 && eh <= big_h + 0.5 && (unit.is_some() || ew >= big_w / 2.0 || eh >= big_h / 2.0);
    let fit = js::min(
        if ew > 0.0 { (big_w - 2.0 * CAD_MARGIN) / ew } else { f64::INFINITY },
        if eh > 0.0 { (big_h - 2.0 * CAD_MARGIN) / eh } else { f64::INFINITY },
    );
    let scale = if as_is || !fit.is_finite() { 1.0 } else { fit };
    let keep_place = scale == 1.0
        && x0 >= -0.5
        && y0 >= -0.5
        && x1 <= big_w + 0.5
        && y1 <= big_h + 0.5
        && ((x0 > 0.5 && y0 > 0.5) || (ew > big_w - 1.0 && eh > big_h - 1.0));
    let ox = if keep_place { 0.0 } else { (big_w - ew * scale) / 2.0 - x0 * scale };
    let oy = if keep_place { 0.0 } else { (big_h - eh * scale) / 2.0 - y0 * scale };
    let s = k * scale;
    let xx = |x: f64| r6(x * s + ox);
    let yy = |y: f64| r6(y * s + oy);

    let mut out: Vec<Value> = Vec::new();
    let mut put = |a: [f64; 2], b: [f64; 2], heavy: bool, width: f64| -> Result<(), String> {
        let wide = width > 0.0 && width * s >= HEAVY;
        if out.len() >= MAX_BORDER_SEGS {
            return Err(too_many());
        }
        out.push(Value::Array(vec![
            jv::num(xx(a[0])),
            jv::num(yy(a[1])),
            jv::num(xx(b[0])),
            jv::num(yy(b[1])),
            jv::num(if heavy || wide { 1.0 } else { 0.0 }),
        ]));
        Ok(())
    };
    for g in &w.lines {
        put(g.a, g.b, g.heavy, g.width)?;
    }
    for q in &w.arcs {
        let r = q.r * js::max(js::hypot2(q.m[0], q.m[1]), js::hypot2(q.m[2], q.m[3])) * s;
        let step = js::min(PI / 8.0, 2.0 * js::acos(js::max(0.0, 1.0 - 0.02 / r)));
        let p = arc_points(q, js::max(1.0, js::min(720.0, (q.sweep / step - 1e-9).ceil())));
        for i in 1..p.len() {
            if let (Some(a), Some(b)) = (p.get(i - 1), p.get(i)) {
                put(*a, *b, q.heavy, q.width)?;
            }
        }
    }
    let mut words: Vec<Value> = Vec::new();
    let mut skipped_words = 0.0;
    for q in &w.texts {
        let size = r6(q.h * s / CAP);
        let (x, y, rot) = (xx(q.x), yy(q.y), r6(q.rot * 180.0 / PI));
        if !(size >= 0.1 && size <= 500.0) {
            skipped_words += 1.0;
            continue;
        }
        let mut o = jv::obj(vec![
            ("x", jv::num(x)),
            ("y", jv::num(y)),
            ("size", jv::num(size)),
            ("text", Value::String(js::slice16(&q.text, MAX_BORDER_WORDS))),
            ("anchor", Value::String(q.anchor.into())),
        ]);
        if js::abs(rot) > 1e-6 {
            jv::set(&mut o, "rot", jv::num(rot));
        }
        words.push(o);
    }
    let border = read_border(&jv::obj(vec![
        ("name", Value::String(name.into())),
        ("w", jv::num(big_w)),
        ("h", jv::num(big_h)),
        ("lines", Value::Array(out)),
        ("texts", Value::Array(words)),
    ]));
    let Some(border) = border else { return Err(t("draw.border.err.cad_empty", &[])) };
    let mut fonts = w.fonts.clone();
    fonts.sort_by(|a, b| js::cmp16(a, b));
    let left = jv::obj(vec![
        ("hatch", jv::num(w.hatch)),
        ("picture", jv::num(w.picture)),
        ("dimension", jv::num(w.dimension)),
        ("fill", jv::num(w.fill)),
        ("viewport", jv::num(w.viewport)),
        ("hidden", jv::num(w.hidden)),
        ("tilted", jv::num(w.tilted)),
        ("words", jv::num(w.words + skipped_words)),
        ("other", Value::Object(w.other.clone())),
        ("fonts", jv::strs(&fonts)),
    ]);
    Ok(jv::obj(vec![
        ("border", border),
        ("scale", jv::num(scale)),
        ("centred", Value::Bool(!keep_place)),
        ("unitless", Value::Bool(unit.is_none())),
        (
            "layout",
            Value::String(
                layout
                    .as_ref()
                    .and_then(|l| l.get("name"))
                    .filter(|n| jv::truthy(Some(n)))
                    .map(|n| js::str_of(Some(n)))
                    .unwrap_or_default(),
            ),
        ),
        ("left", left),
    ]))
}
