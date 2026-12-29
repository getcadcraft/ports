//! plan-tables.js — tables placed on the plan: a parcel table, the course table of one parcel, and a point table. The shared
//! schedule layout gives rows of text with no places, so the lines and texts on the plan are laid out here.
//!
//! `state.planTables = [{ id 'tb<n>', kind 'parcels' | 'courses' | 'points', x, y (the top left corner), mm (text height on paper),
//! cols [column ids shown], rows (points: rows per block of columns), source }]`. Records and the project state are JSON, as the
//! JavaScript reads them.

use crate::i18n::{F, t17 as t};
use crate::js::{J, arr, jnum, string_of, to_js_string};
use crate::parcels::{Course, courses, label_length, parcel_area, perimeter, read_corners};
use crate::point_groups::matcher;
use crate::point_table::PointTable;
use crate::re;
use crate::units::{bearing, dms, fixed, grouped, unit_of};
use serde_json::{Map, Value, json};

/// Rows in one table; the rest are counted in a line under it.
pub const MAX_ROWS: usize = 2000;
pub const MAX_TABLES: usize = 100;
/// Points: rows before the next block of columns.
pub const DEF_ROWS: f64 = 40.0;
pub const DEF_MM: f64 = 2.0;
pub const KINDS: [&str; 3] = ["parcels", "courses", "points"];

/// `COLUMNS[kind]`.
pub fn columns(kind: &str) -> &'static [&'static str] {
    match kind {
        "parcels" => &["name", "area", "perim"],
        "courses" => &["no", "bearing", "dist", "radius", "length", "delta"],
        _ => &["n", "y", "x", "z", "d"],
    }
}
/// `LAYER_OF[kind]`.
pub fn layer_of(kind: &str) -> &'static str {
    if kind == "points" { "V-NODE-TABL" } else { "V-PROP-TABL" }
}
fn numeric(id: &str) -> bool {
    matches!(id, "area" | "perim" | "no" | "dist" | "radius" | "length" | "delta" | "y" | "x" | "z")
}
/// `SHAPES[kind]`: an object kind → its list in the project state (None for anything else).
pub fn shapes(kind: &str) -> Option<&'static str> {
    match kind {
        "feature" => Some("features"),
        "parcel" => Some("parcels"),
        "pad" => Some("pads"),
        _ => None,
    }
}
/// What `SHAPES[kind]` finds in JavaScript beyond its own three keys: the names an object inherits (a table record can carry them).
fn inherited(kind: &str) -> bool {
    matches!(
        kind,
        "constructor"
            | "hasOwnProperty"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toLocaleString"
            | "toString"
            | "valueOf"
            | "__defineGetter__"
            | "__defineSetter__"
            | "__lookupGetter__"
            | "__lookupSetter__"
            | "__proto__"
    )
}

fn fin(v: Option<&Value>) -> Option<f64> {
    crate::js::fin(v).filter(|_| matches!(v, Some(Value::Number(_))))
}
/// `shapeOf(state, h)`: the line, parcel or pad a table of corners reads, or None when it is gone.
pub fn shape_of<'a>(state: &'a Value, h: &Value) -> Option<&'a Value> {
    let list = shapes(h.get("kind")?.as_str()?)?;
    arr(state.get(list)).iter().find(|x| x.get("id") == h.get("id") && h.get("id").is_some())
}
/// `pid(v)`: a parcel id (`r` and digits) or None.
fn pid(v: &Value) -> Option<String> {
    let s = to_js_string(v);
    crate::js::test(re!(r"^r\d{1,16}$"), &s).then_some(s)
}
fn clamp(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    match fin(v) {
        Some(x) => crate::js::min(hi, crate::js::max(lo, x)),
        None => d,
    }
}
fn string_js(v: Option<&Value>) -> String {
    string_of(v)
}

/// `cleanPlanTable(o)`: a record (untrusted: the project file) or None.
pub fn clean_plan_table(o: &Value) -> Option<Value> {
    let ob = o.as_object()?;
    let kind = ob.get("kind")?.as_str().filter(|k| KINDS.contains(k))?;
    let (x, y) = (fin(ob.get("x"))?, fin(ob.get("y"))?);
    if x.abs() >= 1e9 || y.abs() >= 1e9 {
        return None;
    }
    let all = columns(kind);
    let cols: Vec<&str> = all
        .iter()
        .copied()
        .filter(|c| match ob.get("cols") {
            Some(Value::Array(a)) => a.iter().any(|v| v.as_str() == Some(c)),
            _ => true,
        })
        .collect();
    let empty = Map::new();
    let s = match ob.get("source") {
        Some(Value::Object(m)) => m,
        Some(Value::Array(_)) => &empty,
        _ => &empty,
    };
    let source = match kind {
        "parcels" => {
            let ids = match s.get("ids") {
                Some(Value::Array(a)) => {
                    let mut seen: Vec<String> = Vec::new();
                    for v in a.iter().take(MAX_ROWS) {
                        if let Some(p) = pid(v)
                            && !seen.contains(&p)
                        {
                            seen.push(p);
                        }
                    }
                    json!(seen)
                }
                _ => Value::Null,
            };
            json!({ "ids": ids })
        }
        "courses" => {
            let p = match s.get("parcel") {
                Some(v) => pid(v)?,
                None => return None,
            };
            json!({ "parcel": p })
        }
        _ => {
            let mode = match s.get("mode").and_then(Value::as_str) {
                Some(m @ ("group" | "sel" | "shape")) => m,
                _ => "all",
            };
            let mut src = Map::new();
            src.insert("mode".into(), json!(mode));
            if mode == "shape" {
                let h = s.get("shape").filter(|h| crate::js::truthy(Some(*h)))?;
                let hk = h.get("kind")?.as_str()?;
                if shapes(hk).is_none() && !inherited(hk) {
                    return None;
                }
                let id = string_js(h.get("id"));
                if !crate::js::test(re!(r"^[a-z]{1,3}\d{1,16}$"), &id) {
                    return None;
                }
                src.insert("shape".into(), json!({ "kind": hk, "id": id }));
            }
            if mode == "group" {
                let g = string_js(s.get("group"));
                if !crate::js::test(re!(r"^pg\d{1,16}$"), &g) {
                    return None;
                }
                src.insert("group".into(), json!(g));
            }
            if mode == "sel" {
                let mut names: Vec<String> = Vec::new();
                if let Some(Value::Array(a)) = s.get("names") {
                    for n in a.iter().take(MAX_ROWS) {
                        let text = match n {
                            Value::Null => String::new(),
                            v => to_js_string(v),
                        };
                        let text = crate::js::slice16(&crate::js::strip_controls(&text, ""), 40);
                        if !text.is_empty() && !names.contains(&text) {
                            names.push(text);
                        }
                    }
                }
                src.insert("names".into(), json!(names));
                if let Some(k) = s.get("skipped").and_then(Value::as_f64).filter(|k| k.fract() == 0.0 && *k > 0.0) {
                    src.insert("skipped".into(), jnum(k));
                }
            }
            Value::Object(src)
        }
    };
    let id = string_js(ob.get("id"));
    let mut rec = Map::new();
    rec.insert("id".into(), if crate::js::test(re!(r"^tb\d{1,16}$"), &id) { json!(id) } else { Value::Null });
    rec.insert("kind".into(), json!(kind));
    rec.insert("x".into(), json!(x));
    rec.insert("y".into(), json!(y));
    rec.insert("mm".into(), json!(clamp(ob.get("mm"), 0.5, 20.0, DEF_MM)));
    let cols = if cols.is_empty() { vec![all[0]] } else { cols };
    rec.insert("cols".into(), json!(cols));
    if kind == "points" {
        rec.insert("rows".into(), json!(crate::js::round(clamp(ob.get("rows"), 1.0, MAX_ROWS as f64, DEF_ROWS))));
    }
    rec.insert("source".into(), source);
    Some(Value::Object(rec))
}

/// `cleanPlanTables(list)`.
pub fn clean_plan_tables(list: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for x in arr(list).iter().take(MAX_TABLES) {
        if let Some(c) = clean_plan_table(x)
            && let Some(id) = c.get("id").filter(|i| !i.is_null())
            && !out.iter().any(|q| q.get("id") == Some(id))
        {
            out.push(c);
        }
    }
    out
}

/// `columnLabel(id, units)`.
pub fn column_label(id: &str, units: &str) -> String {
    let u = if units == "m" { "m" } else { "ft" };
    if id == "perim" {
        return t("ptb.col.perim", &[("u", F::from(u))]);
    }
    t(&format!("ptb.col.{id}"), &[])
}

/// `parcelCell(p, id, units)`: the parcel columns, written as the labels write them.
pub fn parcel_cell(p: &Value, id: &str, units: &str) -> String {
    if id == "name" {
        let members = arr(p.get("members")).len();
        let name = string_of(p.get("name"));
        return if members > 0 { format!("{name} {}", t("pc.joined.n", &[("n", F::from(members))])) } else { name };
    }
    let pts = read_corners(p.get("pts"));
    let u = unit_of(units);
    let ft = units != "m";
    if id == "area" {
        let a = parcel_area(&pts);
        let tail = if ft { format!("{} ac", fixed(a / 43560.0, 3)) } else { format!("{} ha", fixed(a / 10000.0, 4)) };
        return format!("{} {}  {}", grouped(a, 0), u.area, tail);
    }
    fixed(perimeter(&pts), 2)
}
/// `courseCell(c, i, id, units)`: one course: a line has a bearing and a distance, a curve its radius, length and central angle.
pub fn course_cell(c: &Course, i: usize, id: &str, units: &str) -> String {
    if id == "no" {
        return (i + 1).to_string();
    }
    match c {
        Course::Line { dir, dist, .. } => match id {
            "bearing" => bearing(*dir),
            "dist" => label_length(*dist, units),
            _ => String::new(),
        },
        Course::Curve { a, .. } => match id {
            "radius" => label_length(a.r, units),
            "length" => label_length(a.l, units),
            "delta" => dms(a.delta * 180.0 / std::f64::consts::PI),
            _ => String::new(),
        },
    }
}

/// A point of a point table as the table reads it.
#[derive(Clone, Debug)]
pub struct PlanPt {
    pub n: String,
    pub x: f64,
    pub y: f64,
    pub z: Option<f64>,
    pub d: String,
}
/// `pointCell(p, id)`.
pub fn point_cell(p: &PlanPt, id: &str) -> String {
    match id {
        "n" => p.n.clone(),
        "d" => p.d.clone(),
        _ => {
            let v = match id {
                "x" => Some(p.x),
                "y" => Some(p.y),
                "z" => p.z,
                _ => None,
            };
            match v.filter(|v| v.is_finite()) {
                Some(v) => fixed(v, 3),
                None => String::new(),
            }
        }
    }
}

struct Rows {
    points: Vec<PlanPt>,
    more: f64,
    gone: Option<&'static str>,
    shape: Option<String>,
    name: Option<String>,
}
fn plan_pt(p: &crate::points::Pt) -> PlanPt {
    PlanPt { n: p.n.clone(), x: p.x, y: p.y, z: p.z, d: p.d.clone() }
}
/// `pointRows(rec, state, T)`: the first MAX_ROWS points of the source and how many are left out.
fn point_rows(rec: &Value, state: &Value, tbl: &PointTable) -> Rows {
    let s = rec.get("source").unwrap_or(&Value::Null);
    let mode = s.get("mode").and_then(Value::as_str).unwrap_or("all");
    let mut rows = Rows { points: Vec::new(), more: 0.0, gone: None, shape: None, name: None };
    let count = tbl.count();
    if mode == "all" {
        for i in 0..count.min(MAX_ROWS) {
            if let Some(p) = tbl.get(i as i64) {
                rows.points.push(plan_pt(&p));
            }
        }
        rows.more = (count - rows.points.len()) as f64;
        return rows;
    }
    if mode == "shape" {
        let Some(f) = s.get("shape").and_then(|h| shape_of(state, h)) else {
            rows.gone = Some("shape");
            return rows;
        };
        let fpts = arr(f.get("pts"));
        let fz = fin(f.get("z"));
        for (i, p) in fpts.iter().take(MAX_ROWS).enumerate() {
            let z = fin(p.get("z")).or(fz);
            rows.points.push(PlanPt {
                n: (i + 1).to_string(),
                x: crate::js::numf(p.get("x")),
                y: crate::js::numf(p.get("y")),
                z,
                d: String::new(),
            });
        }
        rows.more = (fpts.len() - rows.points.len()) as f64;
        rows.shape = f.get("name").filter(|n| crate::js::truthy(Some(*n))).map(|n| to_js_string(n));
        return rows;
    }
    if mode == "sel" {
        let mut want: Vec<String> = arr(s.get("names")).iter().map(to_js_string).collect();
        for i in 0..count {
            if want.is_empty() {
                break;
            }
            let n = tbl.name(i).unwrap_or_default();
            if let Some(at) = want.iter().position(|w| *w == n) {
                want.remove(at);
                if let Some(p) = tbl.get(i as i64) {
                    rows.points.push(plan_pt(&p));
                }
            }
        }
        rows.more = s.get("skipped").and_then(Value::as_f64).filter(|k| *k != 0.0).unwrap_or(0.0);
        return rows;
    }
    let group = s.get("group");
    let Some(g) = arr(state.get("pointGroups")).iter().find(|x| x.get("id") == group && group.is_some()) else {
        rows.gone = Some("group");
        return rows;
    };
    let m = matcher(g);
    let mut more = 0.0;
    for i in 0..count {
        let Some(p) = tbl.get(i as i64) else { continue };
        if m(&p.j()) {
            if rows.points.len() < MAX_ROWS {
                rows.points.push(plan_pt(&p));
            } else {
                more += 1.0;
            }
        }
    }
    rows.more = more;
    rows.name = g.get("name").filter(|n| crate::js::truthy(Some(*n))).map(|n| to_js_string(n));
    rows
}

/// `tableData(rec, { state, pointTable, units })`: `{ title, cols: [{ id, label, num }], rows: [[text…]…], more, note }`.
pub fn table_data(rec: &Value, state: &Value, point_table: &PointTable, units: &str) -> Value {
    let col_ids: Vec<String> = arr(rec.get("cols")).iter().map(to_js_string).collect();
    let cols: Vec<Value> = col_ids.iter().map(|id| json!({ "id": id, "label": column_label(id, units), "num": numeric(id) })).collect();
    let parcels = arr(state.get("parcels"));
    let kind = rec.get("kind").and_then(Value::as_str).unwrap_or("");
    let source = rec.get("source").unwrap_or(&Value::Null);
    if kind == "parcels" {
        let want: Option<Vec<&Value>> = source.get("ids").and_then(Value::as_array).map(|a| a.iter().collect());
        let list: Vec<&Value> = match &want {
            Some(w) => parcels.iter().filter(|p| w.iter().any(|i| p.get("id") == Some(*i))).collect(),
            None => parcels.iter().collect(),
        };
        let shown: Vec<&&Value> = list.iter().take(MAX_ROWS).collect();
        let more = list.len() - shown.len();
        let rows: Vec<Vec<String>> = shown.iter().map(|p| col_ids.iter().map(|id| parcel_cell(p, id, units)).collect()).collect();
        return json!({ "title": t("ptb.title.parcels", &[]), "cols": cols, "rows": rows, "more": more,
            "note": if more > 0 { t("ptb.more.parcels", &[("n", F::from(more))]) } else { String::new() } });
    }
    if kind == "courses" {
        let want = source.get("parcel");
        let Some(p) = parcels.iter().find(|x| x.get("id") == want && want.is_some()) else {
            return json!({ "title": t("ptb.title.courses.gone", &[]), "cols": cols, "rows": Vec::<Vec<String>>::new(), "more": 0, "note": t("ptb.gone.parcel", &[]) });
        };
        let cs = courses(&read_corners(p.get("pts")));
        let more = cs.len().saturating_sub(MAX_ROWS);
        let rows: Vec<Vec<String>> =
            cs.iter().take(MAX_ROWS).enumerate().map(|(i, c)| col_ids.iter().map(|id| course_cell(c, i, id, units)).collect()).collect();
        return json!({ "title": t("ptb.title.courses", &[("name", F::from(string_of(p.get("name"))))]), "cols": cols, "rows": rows, "more": more,
            "note": if more > 0 { t("ptb.more.courses", &[("n", F::from(more))]) } else { String::new() } });
    }
    let r = point_rows(rec, state, point_table);
    let title = if let Some(n) = &r.name {
        t("ptb.title.group", &[("name", F::from(n.as_str()))])
    } else if let Some(n) = &r.shape {
        t("ptb.title.shape", &[("name", F::from(n.as_str()))])
    } else {
        t("ptb.title.points", &[])
    };
    let note = match (r.gone, r.more > 0.0) {
        (Some("shape"), _) => t("ptb.gone.shape", &[]),
        (Some(_), _) => t("ptb.gone.group", &[]),
        (None, true) => t("ptb.more.points", &[("n", F::from(r.more)), ("count", F::from(grouped(r.more, 0)))]),
        _ => String::new(),
    };
    let rows: Vec<Vec<String>> = r.points.iter().map(|p| col_ids.iter().map(|id| point_cell(p, id)).collect()).collect();
    json!({ "title": title, "cols": cols, "rows": rows, "more": r.more, "note": note })
}

/// `textWidth(s)`: about how wide a text is in the plan's and the PDF's sans-serif, in multiples of its height.
pub fn text_width(s: &str) -> f64 {
    let mut w = 0.0;
    for c in s.chars() {
        w += if " .,:;'!|ijl".contains(c) {
            0.42
        } else if "MW@%".contains(c) {
            1.3
        } else if c.is_ascii_uppercase() {
            0.99
        } else if "\"°fIrt()-".contains(c) {
            0.55
        } else if "mw".contains(c) {
            1.12
        } else {
            0.8
        };
    }
    w
}

/// `layoutPlanTable(rec, data, unitPerMm)`: `{ items (scene items, lines and text), box: { minX, minY, maxX, maxY }, w, h }` (mm on paper).
pub fn layout_plan_table(rec: &Value, data: &Value, unit_per_mm: f64) -> Value {
    let mm = crate::js::numf(rec.get("mm"));
    let kind = rec.get("kind").and_then(Value::as_str).unwrap_or("");
    let layer = layer_of(kind);
    let (row_h, title_h, pad, gap) = (mm * 2.1, mm * 2.6, mm * 0.8, mm * 2.0);
    let data_rows: Vec<Vec<String>> =
        arr(data.get("rows")).iter().map(|r| arr(Some(r)).iter().map(|c| string_of(Some(c))).collect()).collect();
    let data_cols = arr(data.get("cols"));
    let title = string_of(data.get("title"));
    let note = string_of(data.get("note"));
    let has_note = crate::js::truthy(data.get("note"));
    let per = if kind == "points" { crate::js::numf(rec.get("rows")) } else { crate::js::max(1.0, data_rows.len() as f64) };
    let blocks = crate::js::max(1.0, (data_rows.len() as f64 / per).ceil());
    let mut widths: Vec<f64> = Vec::new();
    for (j, c) in data_cols.iter().enumerate() {
        let mut w = text_width(&string_of(c.get("label")));
        for r in &data_rows {
            let x = text_width(r.get(j).map_or("undefined", String::as_str));
            if x > w {
                w = x;
            }
        }
        widths.push(w * mm + 2.0 * pad);
    }
    let mut block_w: f64 = widths.iter().sum();
    let title_w = text_width(&title) * mm * 1.2 + 2.0 * pad;
    let mut total = blocks * block_w + (blocks - 1.0) * gap;
    if title_w > total {
        let add = (title_w - total) / blocks;
        if let Some(l) = widths.last_mut() {
            *l += add;
        }
        block_w += add;
        total = title_w;
    }
    let body_rows = crate::js::min(per, data_rows.len() as f64);
    let h = title_h + row_h * (1.0 + body_rows) + if has_note { row_h } else { 0.0 };
    let (rx, ry) = (crate::js::numf(rec.get("x")), crate::js::numf(rec.get("y")));
    let xf = |v: f64| rx + v * unit_per_mm;
    let yf = |v: f64| ry - v * unit_per_mm;
    let mut items: Vec<Value> = Vec::new();
    let line = |items: &mut Vec<Value>, x0: f64, y0: f64, x1: f64, y1: f64| {
        items.push(json!({ "layer": layer, "kind": "poly", "pts": [{ "x": xf(x0), "y": yf(y0) }, { "x": xf(x1), "y": yf(y1) }] }));
    };
    let text = |items: &mut Vec<Value>, x: f64, y: f64, size: f64, align: &str, s: &str| {
        if !s.is_empty() {
            items.push(json!({ "layer": layer, "kind": "text", "x": xf(x), "y": yf(y), "rot": 0, "mm": size, "align": align, "middle": true, "text": s, "mask": true }));
        }
    };
    items.push(json!({ "layer": layer, "kind": "poly", "closed": true, "pts": [
        { "x": xf(0.0), "y": yf(0.0) }, { "x": xf(total), "y": yf(0.0) }, { "x": xf(total), "y": yf(title_h) }, { "x": xf(0.0), "y": yf(title_h) }] }));
    text(&mut items, total / 2.0, title_h / 2.0, mm * 1.2, "center", &title);
    let nblocks = blocks as usize;
    for b in 0..nblocks {
        let x0 = b as f64 * (block_w + gap);
        let from = ((b as f64) * per) as usize;
        let to = (((b + 1) as f64) * per) as usize;
        let rows: Vec<&Vec<String>> = data_rows.iter().skip(from).take(to.saturating_sub(from)).collect();
        let y1 = title_h + row_h * (1.0 + rows.len() as f64);
        for i in 1..=1 + rows.len() {
            line(&mut items, x0, title_h + i as f64 * row_h, x0 + block_w, title_h + i as f64 * row_h);
        }
        if b > 0 {
            line(&mut items, x0, title_h, x0 + block_w, title_h);
        }
        let mut x = x0;
        line(&mut items, x, title_h, x, y1);
        for (j, c) in data_cols.iter().enumerate() {
            let w = widths.get(j).copied().unwrap_or(f64::NAN);
            let num = crate::js::truthy(c.get("num"));
            let (tx, al) = if num { (x + w - pad, "right") } else { (x + pad, "left") };
            text(&mut items, tx, title_h + row_h / 2.0, mm, al, &string_of(c.get("label")));
            for (i, r) in rows.iter().enumerate() {
                text(&mut items, tx, title_h + row_h * (i as f64 + 1.5), mm, al, r.get(j).map_or("undefined", String::as_str));
            }
            x += w;
            line(&mut items, x, title_h, x, y1);
        }
    }
    if has_note {
        text(&mut items, pad, title_h + row_h * (1.0 + body_rows) + row_h / 2.0, mm, "left", &note);
    }
    json!({ "items": items, "w": total, "h": h, "box": { "minX": xf(0.0), "maxX": xf(total), "minY": yf(h), "maxY": yf(0.0) } })
}
