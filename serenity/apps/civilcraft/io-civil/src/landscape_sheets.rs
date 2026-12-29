//! landscape/sheets.js (0.7 LD.6): the Landscape workspace's sheets on CivilCraft's own plan sheet ([`crate::plot::plan_sheet`]):
//! planting, grading and irrigation plans each with a legend column on the right, the details sheet (each wall's section, each
//! paving's build-up, each flight of steps in profile, drawn from numbers) and the worksheet tables (`tableLayout` of
//! worksheet.js, ported here too).
//!
//! What the JS gets from other modules is passed in: the words (`t`: the app's catalog; a test can pass one that returns the
//! key), the plant's own symbol (`symbolPlan`, plants.js) as a [`LegendEnv`] and the number formats (`o.fmt`) as [`Fmt`].

use crate::plot::{Ext, MARGIN, PText, Scale, Sheet, Stroke, TITLE_H, orient, paper_by, plan_sheet, rgb_of};
use cc_civil::i18n::F;
use cc_civil::js::{arr, len16, max, min, numf, slice16_range, string_of, to_js_string};
use serde_json::Value;
use std::f64::consts::PI;

/// `SHEET_KINDS`.
pub const SHEET_KINDS: [&str; 6] = ["planting", "grading", "irrigation", "details", "sections", "worksheets"];
/// `SHEET_LAYERS[kind]`: which layers each plan shows (prefixes).
pub fn sheet_layers(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "planting" => Some(&["C-TOPO-", "V-PROP", "L-PLNT-", "L-HARD-"]),
        "grading" => Some(&["C-TOPO-", "C-GRAD-", "L-GRAD-", "L-HARD-", "V-PROP"]),
        "irrigation" => Some(&["C-TOPO-MAJR", "L-IRRG-", "L-HARD-", "L-PLNT-BEDS", "L-PLNT-HDGE"]),
        _ => None,
    }
}
const LEGEND_W: f64 = 78.0;
const INK: &str = "#000000";

/// The app's words: `t(key, fills)`.
pub type Words<'a> = &'a dyn Fn(&str, &[(&str, F)]) -> String;
/// What the sheets take from the plants module: the entities of a plant's mature symbol drawn 7 mm across (`symbolPlan(sp, {
/// which: 'mature', scale: 7 / sizeOf(sp, 'mature').s }).entities`), `None` when the plant is not known.
pub trait LegendEnv {
    fn plant_symbol(&self, key: &str) -> Option<Vec<Value>>;
}
/// `o.fmt`: the number formats of the caller.
pub struct Fmt<'a> {
    pub len: &'a dyn Fn(f64) -> String,
    pub flow: &'a dyn Fn(f64) -> String,
    pub press: &'a dyn Fn(f64) -> String,
    pub lvl: &'a dyn Fn(f64) -> String,
    pub thick: &'a dyn Fn(f64) -> String,
}
/// The options of `landscapeSheets(scene, o)`.
pub struct LsOpts<'a> {
    pub kinds: Vec<String>,
    pub extents: Ext,
    pub paper: String,
    pub landscape: bool,
    pub scale: Scale,
    pub units: String,
    pub title: String,
    pub notes: Vec<String>,
    /// `plants`: `{ rows, index }` — only the rows matter here (key, botanical, name, container, qty)
    pub plants: Value,
    /// `irrigation`: `{ zones, bom: { heads, pipes, valves } }`
    pub irrigation: Value,
    /// `details`: `{ walls, pavings, steps }`
    pub details: Value,
    /// `worksheets`: `[{ ws: { name }, res: { head, body, totals } }]`
    pub worksheets: Vec<Value>,
    /// `sectionSheets`: drawn by section-ls.js
    pub section_sheets: Vec<Sheet>,
    pub fmt: Fmt<'a>,
    /// the clock the sheets are stamped with (see `plan_sheet`)
    pub made_ms: f64,
}

fn rgb(aci: i64) -> String {
    rgb_of(aci).unwrap_or(INK).to_string()
}
fn txt(sh: &mut Sheet, x: f64, y: f64, text: &str, h: f64, align: &str) {
    sh.chrome_texts.push(PText {
        color: INK.into(),
        x,
        y,
        h,
        rot: 0.0,
        text: slice16_range(text, 0, Some(80)),
        align: align.into(),
        middle: None,
    });
}
fn line(sh: &mut Sheet, pts: Vec<(f64, f64)>, w: f64, color: &str, closed: bool) {
    sh.chrome.push(Stroke { color: color.into(), width: w, pts, closed: Some(closed), arc: None, dash: None });
}
#[allow(clippy::too_many_arguments)]
fn arc(sh: &mut Sheet, x: f64, y: f64, r: f64, a0: f64, a1: f64, color: &str, w: f64) {
    sh.chrome.push(Stroke { color: color.into(), width: w, pts: Vec::new(), closed: None, arc: Some((x, y, r, a0, a1)), dash: None });
}
fn n_of(v: &Value, k: &str) -> f64 {
    numf(v.get(k))
}
fn n_in(v: &Value, a: &str, b: &str) -> f64 {
    v.get(a).map_or(f64::NAN, |x| numf(x.get(b)))
}
fn clip(sh: &Sheet) -> (f64, f64, f64, f64) {
    sh.single.clip
}

/// `hiddenFor(kind, scene)`: the layers that do not start with one of the kind's prefixes.
pub fn hidden_for(kind: &str, layers: &[String]) -> Vec<String> {
    let keep = sheet_layers(kind).unwrap_or(&[]);
    layers.iter().filter(|n| !keep.iter().any(|p| n.starts_with(p))).cloned().collect()
}

/// The legend column: left x, right x and the top y.
#[derive(Clone, Copy, Debug)]
pub struct Col {
    pub x0: f64,
    pub x1: f64,
    pub y: f64,
}

/// `planWithLegend(scene, kind, o)`: a plan sheet with the legend column: the extents are widened so the plan sits left of the column.
pub fn plan_with_legend(items: &[Value], layers: &[String], kind: &str, o: &LsOpts, t: Words) -> (Sheet, Col) {
    let s = o.scale.mm_per_unit;
    let ext = Ext { max_x: o.extents.max_x + LEGEND_W / s, ..o.extents };
    let title = t(&format!("ls.sh.title.{kind}"), &[("name", F::from(o.title.as_str()))]);
    let mut sh = plan_sheet(
        items,
        &ext,
        &o.paper,
        o.landscape,
        &o.scale,
        Some(&title),
        &o.units,
        &o.notes,
        &hidden_for(kind, layers),
        &[],
        o.made_ms,
    );
    let x0 = sh.single.clip.2 - LEGEND_W;
    sh.single.clip.2 = x0;
    let (cy0, cy1) = (sh.single.clip.1, sh.single.clip.3);
    line(&mut sh, vec![(x0, cy0), (x0, cy1)], 0.35, INK, false);
    // JS: chrome stroke without `closed` (a plain {color,width,pts}); drop the flag again
    if let Some(l) = sh.chrome.last_mut() {
        l.closed = None;
    }
    (sh, Col { x0: x0 + 3.0, x1: x0 + LEGEND_W - 3.0, y: cy1 - 30.0 })
}

/// `plantingLegend(sh, col, plants, units)`: the plant schedule with each plant's symbol.
pub fn planting_legend(sh: &mut Sheet, col: &Col, plants: &Value, env: &dyn LegendEnv, t: Words) {
    let mut y = col.y;
    txt(sh, col.x0, y, &t("ls.sh.legend.plants", &[]), 3.0, "left");
    y -= 6.0;
    txt(sh, col.x0 + 12.0, y, &t("ls.sch.name", &[]), 1.8, "left");
    txt(sh, col.x1, y, &t("ls.sch.qty", &[]), 1.8, "right");
    y -= 2.0;
    line(sh, vec![(col.x0, y), (col.x1, y)], 0.25, INK, false);
    y -= 5.0;
    let rows = arr(plants.get("rows"));
    for r in rows {
        if y < clip(sh).1 + 8.0 {
            txt(sh, col.x0, y, &t("ls.sh.more", &[("n", F::from(rows.len() as f64))]), 1.8, "left");
            break;
        }
        if let Some(ents) = env.plant_symbol(&string_of(r.get("key"))) {
            let (cx, cy) = (col.x0 + 4.5, y + 1.0);
            let color = rgb(3);
            for e in &ents {
                match e.get("type").and_then(Value::as_str) {
                    Some("circle") => arc(sh, cx + n_of(e, "x"), cy + n_of(e, "y"), n_of(e, "r"), 0.0, 2.0 * PI, &color, 0.18),
                    Some("line") => line(
                        sh,
                        vec![(cx + n_of(e, "x1"), cy + n_of(e, "y1")), (cx + n_of(e, "x2"), cy + n_of(e, "y2"))],
                        0.13,
                        &color,
                        false,
                    ),
                    Some("poly") => {
                        let pts = arr(e.get("pts")).iter().map(|p| (cx + numf(p.get(0)), cy + numf(p.get(1)))).collect();
                        line(sh, pts, 0.13, &color, cc_civil::js::truthy(e.get("closed")));
                    }
                    Some("arc") => arc(
                        sh,
                        cx + n_of(e, "x"),
                        cy + n_of(e, "y"),
                        n_of(e, "r"),
                        (n_of(e, "a0") * PI) / 180.0,
                        (n_of(e, "a1") * PI) / 180.0,
                        &color,
                        0.18,
                    ),
                    _ => {}
                }
            }
        }
        txt(sh, col.x0 + 12.0, y + 1.5, &string_of(r.get("botanical")), 2.0, "left");
        let container = r.get("container");
        let name = string_of(r.get("name"))
            + &if cc_civil::js::truthy(container) { format!(" · {}", string_of(container)) } else { String::new() };
        txt(sh, col.x0 + 12.0, y - 1.5, &name, 1.6, "left");
        txt(sh, col.x1, y, &string_of(r.get("qty")), 2.2, "right");
        y -= 9.0;
    }
    line(sh, vec![(col.x0, y + 4.0), (col.x1, y + 4.0)], 0.25, INK, false);
    txt(sh, col.x0, y, &t("ls.sch.total", &[]), 2.2, "left");
    // reduce((a, r) => a + r.qty, 0): a number plus the quantities (text when a quantity is text)
    let mut total = Value::from(0);
    for r in rows {
        total = js_add(&total, r.get("qty"));
    }
    txt(sh, col.x1, y, &to_js_string(&total), 2.2, "right");
}
fn js_add(a: &Value, b: Option<&Value>) -> Value {
    match (a, b) {
        (Value::Number(x), Some(Value::Number(y))) => cc_civil::js::jnum(x.as_f64().unwrap_or(f64::NAN) + y.as_f64().unwrap_or(f64::NAN)),
        (Value::Number(x), None) => cc_civil::js::jnum(x.as_f64().map_or(f64::NAN, |_| f64::NAN)),
        (a, b) => Value::String(to_js_string(a) + &string_of(b)),
    }
}

/// `gradingLegend(sh, col, units)`: what the marks mean.
pub fn grading_legend(sh: &mut Sheet, col: &Col, units: &str, t: Words) {
    let mut y = col.y;
    txt(sh, col.x0, y, &t("ls.sh.legend.grading", &[]), 3.0, "left");
    y -= 7.0;
    let x = col.x0;
    macro_rules! row {
        ($draw:expr, $key:expr) => {{
            let yy = y + 1.0;
            #[allow(clippy::redundant_closure_call)]
            ($draw)(&mut *sh, x, yy);
            txt(sh, col.x0 + 14.0, y, &t($key, &[]), 2.0, "left");
            y -= 7.0;
        }};
    }
    row!(|sh: &mut Sheet, x: f64, yy: f64| line(sh, vec![(x, yy), (x + 10.0, yy)], 0.35, INK, false), "ls.sh.g.major");
    row!(|sh: &mut Sheet, x: f64, yy: f64| line(sh, vec![(x, yy), (x + 10.0, yy)], 0.13, INK, false), "ls.sh.g.minor");
    row!(
        |sh: &mut Sheet, x: f64, yy: f64| {
            line(sh, vec![(x + 3.0, yy - 1.5), (x + 6.0, yy + 1.5)], 0.18, &rgb(6), false);
            line(sh, vec![(x + 3.0, yy + 1.5), (x + 6.0, yy - 1.5)], 0.18, &rgb(6), false);
        },
        "ls.sh.g.spot"
    );
    row!(
        |sh: &mut Sheet, x: f64, yy: f64| {
            line(sh, vec![(x, yy), (x + 10.0, yy)], 0.18, &rgb(4), false);
            line(sh, vec![(x + 7.5, yy + 1.2), (x + 10.0, yy), (x + 7.5, yy - 1.2)], 0.18, &rgb(4), false);
        },
        "ls.sh.g.flow"
    );
    row!(
        |sh: &mut Sheet, x: f64, yy: f64| line(sh, vec![(x, yy - 2.0), (x + 10.0, yy - 2.0), (x + 5.0, yy + 2.0)], 0.18, &rgb(1), true),
        "ls.sh.g.steep"
    );
    row!(|sh: &mut Sheet, x: f64, yy: f64| arc(sh, x + 5.0, yy, 2.5, 0.0, 2.0 * PI, &rgb(4), 0.18), "ls.sh.g.pond");
    txt(sh, col.x0, y, &t("ls.sh.g.units", &[("u", F::from(if units == "m" { "m" } else { "ft" }))]), 1.8, "left");
}

/// `irrigationLegend(sh, col, irr, units, fmt)`: heads by type with their symbol, pipes by size, valves and the zone table.
pub fn irrigation_legend(sh: &mut Sheet, col: &Col, irr: &Value, fmt: &Fmt, t: Words) {
    let mut y = col.y;
    txt(sh, col.x0, y, &t("ls.sh.legend.irrigation", &[]), 3.0, "left");
    y -= 6.0;
    let bom = irr.get("bom").cloned().unwrap_or(Value::Null);
    let generic: Vec<String> = cc_civil::landscape_irrigation::generic_heads().into_iter().map(|h| h.key).collect();
    for h in arr(bom.get("heads")) {
        if y < clip(sh).1 + 40.0 {
            break;
        }
        let a1 = (n_of(h, "arc") * PI) / 180.0;
        arc(sh, col.x0 + 4.0, y + 1.0, 3.0, 0.0, a1, &rgb(4), 0.18);
        arc(sh, col.x0 + 4.0, y + 1.0, 0.6, 0.0, 2.0 * PI, &rgb(5), 0.18);
        let ty = string_of(h.get("type"));
        let name = if generic.contains(&ty) { t(&format!("ls.i.h.{ty}"), &[]) } else { string_of(h.get("name")) };
        txt(sh, col.x0 + 10.0, y, &format!("{} {}°", name, string_of(h.get("arc"))), 1.8, "left");
        txt(sh, col.x1, y, &string_of(h.get("n")), 2.0, "right");
        y -= 7.0;
    }
    for p in arr(bom.get("pipes")) {
        line(sh, vec![(col.x0, y + 1.0), (col.x0 + 8.0, y + 1.0)], 0.25, &rgb(5), false);
        txt(sh, col.x0 + 10.0, y, &string_of(p.get("label")), 1.8, "left");
        txt(sh, col.x1, y, &(fmt.len)(n_of(p, "m")), 1.8, "right");
        y -= 5.0;
    }
    line(sh, vec![(col.x0 + 2.0, y - 1.0), (col.x0 + 6.0, y - 1.0), (col.x0 + 6.0, y + 3.0), (col.x0 + 2.0, y + 3.0)], 0.25, &rgb(5), true);
    txt(sh, col.x0 + 10.0, y, &t("ls.sh.i.valves", &[("n", F::from(n_of(&bom, "valves")))]), 1.8, "left");
    y -= 8.0;
    txt(sh, col.x0, y, &t("ls.sh.i.zones", &[]), 2.4, "left");
    y -= 5.0;
    for z in arr(irr.get("zones")) {
        if y < clip(sh).1 + 12.0 {
            break;
        }
        txt(sh, col.x0, y, &string_of(z.get("name")), 1.8, "left");
        txt(sh, col.x1, y, &format!("{} · {}", (fmt.flow)(n_of(z, "flow")), (fmt.press)(n_of(z, "pressureNeed"))), 1.8, "right");
        y -= 4.5;
    }
    let y0 = clip(sh).1;
    txt(sh, col.x0, y0 + 4.0, &t("ls.i.aid", &[]), 1.5, "left");
}

// ---------------------------------------------------------------------------------------------------------------- worksheet tables
/// A stroke of a table: its points and width.
#[derive(Clone, Debug)]
pub struct TStroke {
    pub pts: Vec<(f64, f64)>,
    pub w: f64,
}
/// A text of a table.
#[derive(Clone, Debug)]
pub struct TText {
    pub x: f64,
    pub y: f64,
    pub h: f64,
    pub text: String,
    pub align: String,
    pub bold: bool,
}
/// What `tableLayout` gives.
#[derive(Clone, Debug)]
pub struct TableLayout {
    pub strokes: Vec<TStroke>,
    pub texts: Vec<TText>,
    pub height: f64,
    pub rows: usize,
}
fn fin(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    }
}
/// `tableLayout(res, { x0, y1, width, rowH, textH, maxRows, totalLabel })` of worksheet.js: the table in paper mm, a ruled grid, the
/// head bold-ruled, numbers right-aligned. `res` = `{ head, body: [{ kind, cells }], totals }`.
#[allow(clippy::too_many_arguments)]
pub fn table_layout(res: &Value, x0: f64, y1: f64, width: f64, row_h: f64, text_h: f64, max_rows: usize, total_label: &str) -> TableLayout {
    let head = arr(res.get("head"));
    let mut all: Vec<(String, Vec<Value>)> = vec![("head".into(), head.to_vec())];
    for b in arr(res.get("body")) {
        all.push((string_of(b.get("kind")), arr(b.get("cells")).to_vec()));
    }
    if let Some(tot) = res.get("totals").filter(|v| cc_civil::js::truthy(Some(v))) {
        let cells = arr(Some(tot))
            .iter()
            .enumerate()
            .map(|(i, v)| if i == 0 && v == &Value::String(String::new()) { Value::String(total_label.to_string()) } else { v.clone() })
            .collect();
        all.push(("total".into(), cells));
    }
    all.truncate(max_rows);
    let n = head.len();
    let cell_text = |r: &(String, Vec<Value>), i: usize| match r.1.get(i) {
        None | Some(Value::Null) => String::new(),
        Some(v) => to_js_string(v),
    };
    let w: Vec<f64> = (0..n)
        .map(|i| {
            let mut m = len16(&to_js_string(&head[i])) as f64;
            for r in all.iter().take(200) {
                m = max(m, len16(&cell_text(r, i)) as f64);
            }
            max(m, 3.0)
        })
        .collect();
    let s: f64 = w.iter().sum();
    let sum = if s != 0.0 { s } else { 1.0 };
    let cw: Vec<f64> = w.iter().map(|x| (x / sum) * width).collect();
    let (mut strokes, mut texts) = (Vec::new(), Vec::new());
    let mut y = y1;
    for r in &all {
        let mut x = x0;
        #[allow(clippy::needless_range_loop)]
        for i in 0..n {
            let v = r.1.get(i);
            let numeric = fin(v);
            let text = match numeric {
                Some(f) => cc_civil::js::num_to_string(cc_civil::js::round(f * 1e6) / 1e6),
                None => cell_text(r, i),
            };
            let fits = max(1.0, (cw[i] / (text_h * 0.55)).floor()) as usize;
            let shown = if len16(&text) > fits {
                format!("{}…", slice16_range(&text, 0, Some(i64::try_from(fits).unwrap_or(i64::MAX) - 1)))
            } else {
                text
            };
            texts.push(TText {
                x: if numeric.is_some() { x + cw[i] - 1.0 } else { x + 1.0 },
                y: y - row_h + (row_h - text_h) / 2.0 + 0.2,
                h: text_h,
                text: shown,
                align: if numeric.is_some() { "right" } else { "left" }.into(),
                bold: r.0 != "row",
            });
            x += cw[i];
        }
        strokes.push(TStroke {
            pts: vec![(x0, y - row_h), (x0 + width, y - row_h)],
            w: if r.0 == "head" || r.0 == "total" { 0.35 } else { 0.13 },
        });
        y -= row_h;
    }
    strokes.push(TStroke { pts: vec![(x0, y1), (x0 + width, y1)], w: 0.35 });
    let mut x = x0;
    for i in 0..=n {
        strokes.push(TStroke { pts: vec![(x, y1), (x, y)], w: if i == 0 || i == n { 0.35 } else { 0.13 } });
        x += cw.get(i).copied().unwrap_or(0.0);
    }
    TableLayout { strokes, texts, height: y1 - y, rows: all.len() }
}

// ---------------------------------------------------------------------------------------------------------------- details / worksheets
fn blank_sheet(o: &LsOpts, title: &str) -> Sheet {
    plan_sheet(
        &[],
        &Ext { min_x: 0.0, min_y: 0.0, max_x: 1.0, max_y: 1.0 },
        &o.paper,
        o.landscape,
        &o.scale,
        Some(title),
        &o.units,
        &[],
        &[],
        &[],
        o.made_ms,
    )
}
fn strip_to_title(sh: &mut Sheet, line2: &str) {
    sh.chrome.truncate(2);
    let mut tt = Vec::new();
    for (i, x) in sh.chrome_texts.iter().enumerate().take(3) {
        let mut x = x.clone();
        if i == 1 {
            x.text = line2.to_string();
        }
        tt.push(x);
    }
    sh.chrome_texts = tt;
}

/// `detailsSheet(o)`: each wall's section at its tallest point, each paving's build-up, each flight of steps in profile.
pub fn details_sheet(o: &LsOpts, t: Words) -> Sheet {
    let mut sh = blank_sheet(o, &t("ls.sh.title.details", &[("name", F::from(o.title.as_str()))]));
    strip_to_title(&mut sh, &t("ls.sh.d.asnoted", &[]));
    let (pw, ph) = orient(&paper_by(&o.paper), o.landscape);
    let (bx0, by1) = (MARGIN + 6.0, ph - MARGIN - 6.0);
    let per = if o.units == "m" { 1000.0 } else { 304.8 };
    let m_or_ft = if o.units == "m" { 1.0 } else { 3.28 };
    let mut items: Vec<(&str, &Value)> = Vec::new();
    for w in arr(o.details.get("walls")) {
        items.push(("wall", w));
    }
    for p in arr(o.details.get("pavings")) {
        items.push(("paving", p));
    }
    for s in arr(o.details.get("steps")) {
        items.push(("steps", s));
    }
    let (cell_w, cell_h) = (120.0, 90.0);
    let cols = max(1.0, ((pw - 2.0 * MARGIN - 12.0) / cell_w).floor());
    let rows = max(1.0, ((ph - 2.0 * MARGIN - TITLE_H - 12.0) / cell_h).floor());
    let take = (cols * rows) as usize;
    let draw_in = |w: f64, h: f64| -> (f64, String) {
        let sc = min((cell_w - 20.0) / w, (cell_h - 28.0) / h);
        let s_std = [5.0, 10.0, 20.0, 25.0, 50.0, 100.0].into_iter().find(|n| 1.0 / n <= sc / per).unwrap_or(100.0);
        (per / s_std, format!("1:{}", cc_civil::js::num_to_string(s_std)))
    };
    for (i, (kind, d)) in items.iter().take(take).enumerate() {
        let cx0 = bx0 + (i as f64 % cols) * cell_w;
        let cy1 = by1 - (i as f64 / cols).floor() * cell_h;
        match *kind {
            "wall" => {
                let stations = arr(d.get("layout").and_then(|l| l.get("stations")));
                let mut it = stations.iter();
                let Some(mut st) = it.next() else { continue };
                for b in it {
                    if n_of(b, "height") > n_of(st, "height") {
                        st = b;
                    }
                }
                let w = d.get("wall").cloned().unwrap_or(Value::Null);
                let (top, footing, ground, height) = (n_of(st, "top"), n_of(st, "footing"), n_of(st, "ground"), n_of(st, "height"));
                let h = top - footing;
                let ww = n_in(&w, "footing", "width") * 2.2;
                let (k, label) = draw_in(ww, h + 0.3 * h);
                let (bx, by) = (cx0 + cell_w / 2.0, cy1 - cell_h + 18.0);
                let z = |v: f64| by + (v - footing) * k;
                let half = (n_of(&w, "thickness") / 2.0) * k;
                let fw = (n_in(&w, "footing", "width") / 2.0) * k;
                let ft = min(n_in(&w, "footing", "depth") * 0.6, 0.3 * m_or_ft) * k;
                let bat = ((n_of(&w, "batter") * PI) / 180.0).tan() * (top - footing) * k;
                line(
                    &mut sh,
                    vec![(bx - fw, z(footing) - ft), (bx + fw, z(footing) - ft), (bx + fw, z(footing)), (bx - fw, z(footing))],
                    0.35,
                    INK,
                    true,
                );
                line(
                    &mut sh,
                    vec![(bx - half, z(footing)), (bx + half, z(footing)), (bx + half - bat, z(top)), (bx - half - bat, z(top))],
                    0.5,
                    INK,
                    true,
                );
                let co = n_in(&w, "coping", "overhang") * k;
                let ct = n_in(&w, "coping", "thickness") * k;
                if ct > 0.0 {
                    line(
                        &mut sh,
                        vec![
                            (bx - half - bat - co, z(top)),
                            (bx + half - bat + co, z(top)),
                            (bx + half - bat + co, z(top) + ct),
                            (bx - half - bat - co, z(top) + ct),
                        ],
                        0.35,
                        INK,
                        true,
                    );
                }
                let retaining = w.get("wall").and_then(Value::as_str) == Some("retaining");
                let drain = n_of(&w, "drain");
                if retaining && drain > 0.0 {
                    line(
                        &mut sh,
                        vec![
                            (bx + half, z(footing)),
                            (bx + half + drain * k, z(footing)),
                            (bx + half + drain * k - bat, z(top) - 0.1 * k),
                            (bx + half - bat, z(top) - 0.1 * k),
                        ],
                        0.18,
                        &rgb(8),
                        true,
                    );
                }
                line(&mut sh, vec![(cx0 + 6.0, z(ground)), (bx - half, z(ground))], 0.35, &rgb(8), false);
                let dr = if cc_civil::js::truthy(w.get("drain")) { drain } else { 0.0 };
                let zr = z(if retaining { top - 0.1 * m_or_ft } else { ground });
                line(&mut sh, vec![(bx + half + dr * k, zr), (cx0 + cell_w - 6.0, zr)], 0.35, &rgb(8), false);
                txt(
                    &mut sh,
                    cx0 + 6.0,
                    cy1 - 4.0,
                    &t("ls.sh.d.wall", &[("name", F::from(string_of(w.get("name")).as_str()))]),
                    2.6,
                    "left",
                );
                txt(
                    &mut sh,
                    cx0 + 6.0,
                    cy1 - 8.0,
                    &t("ls.sh.d.wallsub", &[("h", F::from((o.fmt.lvl)(height).as_str())), ("scale", F::from(label.as_str()))]),
                    1.8,
                    "left",
                );
                txt(
                    &mut sh,
                    bx + half + 2.0,
                    z(top),
                    &t("ls.h.tw.bw", &[("tw", F::from((o.fmt.lvl)(top).as_str())), ("bw", F::from((o.fmt.lvl)(ground).as_str()))]),
                    1.6,
                    "left",
                );
            }
            "paving" => {
                let layers = arr(d.get("layers"));
                let th = layers.iter().fold(0.0, |a, l| a + n_of(l, "thickness"));
                let (k, label) = draw_in(th * 4.0, th * 1.3);
                let (mut y, x0, x1) = (cy1 - 20.0, cx0 + 10.0, cx0 + cell_w - 40.0);
                for l in layers {
                    let h = n_of(l, "thickness") * k;
                    line(&mut sh, vec![(x0, y), (x1, y), (x1, y - h), (x0, y - h)], 0.25, INK, true);
                    txt(
                        &mut sh,
                        x1 + 3.0,
                        y - h / 2.0 - 0.8,
                        &format!("{} {}", string_of(l.get("name")), (o.fmt.thick)(n_of(l, "thickness"))),
                        1.8,
                        "left",
                    );
                    y -= h;
                }
                txt(
                    &mut sh,
                    cx0 + 6.0,
                    cy1 - 4.0,
                    &t("ls.sh.d.paving", &[("name", F::from(string_of(d.get("name")).as_str()))]),
                    2.6,
                    "left",
                );
                txt(&mut sh, cx0 + 6.0, cy1 - 8.0, &t("ls.sh.d.scale", &[("scale", F::from(label.as_str()))]), 1.8, "left");
            }
            _ => {
                let s = d.get("layout").cloned().unwrap_or(Value::Null);
                let n = n_of(&s, "n");
                if !cc_civil::js::truthy(s.get("n")) {
                    continue;
                }
                let (run, going, hh, riser) = (n_of(&s, "run"), n_of(&s, "going"), n_of(&s, "H"), n_of(&s, "riser"));
                let (k, label) = draw_in(run + going, hh * 1.2);
                let (bx, by) = (cx0 + 10.0, cy1 - cell_h + 14.0);
                let mut pts = vec![(bx, by)];
                let mut idx = 1.0;
                while idx <= n {
                    let xi = bx + (idx - 1.0) * going * k;
                    pts.push((xi, by + idx * riser * k));
                    if idx < n {
                        pts.push((xi + going * k, by + idx * riser * k));
                    }
                    idx += 1.0;
                }
                let last = pts[pts.len() - 1];
                pts.push((last.0 + going * k, last.1));
                line(&mut sh, pts, 0.5, INK, false);
                let name = d.get("steps").map_or_else(|| "undefined".to_string(), |x| string_of(x.get("name")));
                txt(&mut sh, cx0 + 6.0, cy1 - 4.0, &t("ls.sh.d.steps", &[("name", F::from(name.as_str()))]), 2.6, "left");
                let lab = t(
                    "ls.h.steps.label",
                    &[("n", F::from(n)), ("r", F::from((o.fmt.lvl)(riser).as_str())), ("g", F::from((o.fmt.lvl)(going).as_str()))],
                );
                txt(&mut sh, cx0 + 6.0, cy1 - 8.0, &format!("{lab}   {label}"), 1.8, "left");
            }
        }
        line(
            &mut sh,
            vec![(cx0, cy1), (cx0 + cell_w - 4.0, cy1), (cx0 + cell_w - 4.0, cy1 - cell_h + 4.0), (cx0, cy1 - cell_h + 4.0)],
            0.13,
            &rgb(8),
            true,
        );
    }
    if items.is_empty() {
        txt(&mut sh, MARGIN + 10.0, ph / 2.0, &t("ls.sh.d.none", &[]), 3.0, "left");
    }
    sh
}

/// `worksheetSheets(o)`: the worksheets marked "On the sheets", as ruled tables (as many sheets as they need).
pub fn worksheet_sheets(o: &LsOpts, t: Words) -> Vec<Sheet> {
    let mut out: Vec<Sheet> = Vec::new();
    let (pw, ph) = orient(&paper_by(&o.paper), o.landscape);
    let width = pw - 2.0 * MARGIN - 12.0;
    let mut y;
    let fresh = |out: &mut Vec<Sheet>| -> f64 {
        let mut sh = blank_sheet(o, &t("ls.sh.title.worksheets", &[("name", F::from(o.title.as_str()))]));
        strip_to_title(&mut sh, "");
        out.push(sh);
        ph - MARGIN - 8.0
    };
    y = fresh(&mut out);
    for w in &o.worksheets {
        let res = w.get("res").cloned().unwrap_or(Value::Null);
        let ws_name = w.get("ws").map_or_else(|| "undefined".to_string(), |x| string_of(x.get("name")));
        let rows_all = arr(res.get("body")).to_vec();
        let mut start = 0usize;
        loop {
            let room = ((y - (MARGIN + TITLE_H + 6.0) - 8.0) / 5.0).floor() - 2.0;
            if room < 3.0 {
                y = fresh(&mut out);
                // `continue` in a do...while goes to the test
                if start < rows_all.len() {
                    continue;
                }
                break;
            }
            let room = room as usize;
            let mut part = res.clone();
            if let Some(m) = part.as_object_mut() {
                m.insert("body".into(), Value::Array(rows_all.iter().skip(start).take(room).cloned().collect()));
                if start + room < rows_all.len() {
                    m.insert("totals".into(), Value::Null);
                }
            }
            let Some(sh) = out.last_mut() else { break };
            let name = ws_name.clone() + &if start > 0 { format!(" {}", t("ls.sh.cont", &[])) } else { String::new() };
            txt(sh, MARGIN + 6.0, y, &name, 3.0, "left");
            let lay = table_layout(&part, MARGIN + 6.0, y - 3.0, width, 5.0, 1.8, 1000, &t("ls.st.total", &[]));
            for s in &lay.strokes {
                line(sh, s.pts.clone(), s.w, INK, false);
            }
            for x in &lay.texts {
                txt(sh, x.x, x.y, &x.text, x.h, &x.align);
            }
            y -= lay.height + 12.0;
            start += room;
            if start < rows_all.len() {
                y = fresh(&mut out);
            }
            if start >= rows_all.len() {
                break;
            }
        }
    }
    if o.worksheets.is_empty()
        && let Some(sh) = out.last_mut()
    {
        txt(sh, MARGIN + 10.0, ph / 2.0, &t("ls.sh.w.none", &[]), 3.0, "left");
    }
    out
}

/// `landscapeSheets(scene, o)`: the sheets of the kinds asked for, in order (a kind this does not know is skipped). `layers` are
/// the scene's layer names, `items` its drawn items.
pub fn landscape_sheets(items: &[Value], layers: &[String], o: &LsOpts, env: &dyn LegendEnv, t: Words) -> Vec<Sheet> {
    let mut out = Vec::new();
    for kind in &o.kinds {
        match kind.as_str() {
            "details" => out.push(details_sheet(o, t)),
            "worksheets" => out.extend(worksheet_sheets(o, t)),
            "sections" => out.extend(o.section_sheets.iter().cloned()),
            k if sheet_layers(k).is_some() => {
                let (mut sh, col) = plan_with_legend(items, layers, k, o, t);
                match k {
                    "planting" => planting_legend(&mut sh, &col, &o.plants, env, t),
                    "grading" => grading_legend(&mut sh, &col, &o.units, t),
                    _ => irrigation_legend(&mut sh, &col, &o.irrigation, &o.fmt, t),
                }
                out.push(sh);
            }
            _ => {}
        }
    }
    out
}
