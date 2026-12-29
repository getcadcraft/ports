//! plot-tiles.js (CadCraft 0.17.0, MW.61): a drawing plotted at full size over several pages. The grid, the marks and their
//! limits are in `cc_cad_geom::plot_tile_grid` (plot-tile-grid.js); this file turns a drawing into pages.
//!
//! [`tile_grid`] the page grid, [`tile_plan`] the area at its scale and the grid, [`tile_sheets`] one sheet per kept page in the
//! shape [`display_list`] takes, [`tile_lists`] the display lists of every page with the marks on top. Millimetres throughout.
//!
//! Marks (a view of the JavaScript with no `layer` of its own) are given layer `0`, as the drawing's own default layer is.
//! The Rust display list holds no point cloud and no shared-block references, so those two JavaScript reasons for calling a list
//! "unknown" (`v.cloud`, `v.refs`) never occur; pictures still do.

use cc_cad::Doc;
use cc_cad::entity::{Entity, Geo};
use cc_cad::js;
use cc_cad_geom::geom::{Bounds, K, text_corners};
use cc_cad_geom::jsmath::JsMath;
use cc_cad_geom::plot_tile_grid::{self as grid, DEFAULT_OVERLAP, Grid, GridOpts, Margins, MarkOpts, MarksView, Page, PaperBox, TileItem};
use cc_geom::P2;
use serde_json::json;

use crate::plot::{DisplayList, Fill, ListView, Sheet, SheetView, Stroke, TextItem, display_list, make_paper, s_of, unit_mm};

/// What `paperBox`'s `paper` argument may be.
#[derive(Clone, Debug)]
pub enum PaperSpec<'a> {
    /// a paper key (`""`: `iso-a4`)
    Key(&'a str),
    /// `{ w, h, unit?, margins? }`
    Custom { w: f64, h: f64, unit: Option<&'a str>, margins: Option<Margins> },
    /// an already flat paper box (`pw` defined)
    Flat(PaperBox),
}

/// The flat shape of a paper: `paperBox(paper, portrait, margins)`.
pub fn paper_box(paper: &PaperSpec<'_>, portrait: bool, margins: Option<Margins>) -> PaperBox {
    let (w, h, unit, own) = match paper {
        PaperSpec::Flat(b) => return *b,
        PaperSpec::Custom { w, h, unit, margins } => (*w, *h, unit.map(str::to_string), *margins),
        PaperSpec::Key(k) => {
            let p = make_paper(if k.is_empty() { "iso-a4" } else { k }, portrait);
            (p.w, p.h, Some(p.unit), None)
        }
    };
    let k = match unit.as_deref() {
        Some(u) if !u.is_empty() => unit_mm(u).filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(1.0),
        _ => 1.0,
    };
    grid::box_for(w * k, h * k, margins.or(own).unwrap_or_default())
}

/// `tileGrid(area, paper, opts)`: here `paper` may also be a paper key or a custom paper. `area` = (w, h) in mm.
pub fn tile_grid(area: (f64, f64), paper: &PaperSpec<'_>, opts: &GridOpts<'_>) -> Grid {
    grid::tile_grid(area, &paper_box(paper, false, None), opts)
}

/// What a display list draws, as segments and boxes in sheet mm (arcs as short chords; text and fills as their boxes), and
/// whether some of it could not be measured (a picture).
pub fn list_items(list: &DisplayList) -> (Vec<TileItem>, bool) {
    let mut items: Vec<TileItem> = Vec::new();
    let mut unknown = false;
    let boxed = |items: &mut Vec<TileItem>, pts: &[(f64, f64)]| {
        let x0 = js::min_of(pts.iter().map(|p| p.0));
        let y0 = js::min_of(pts.iter().map(|p| p.1));
        let x1 = js::max_of(pts.iter().map(|p| p.0));
        let y1 = js::max_of(pts.iter().map(|p| p.1));
        items.push(TileItem::Box { x0, y0, x1, y1 });
    };
    for v in &list.views {
        if !v.pictures.is_empty() {
            unknown = true;
        }
        for s in &v.strokes {
            for q in &s.prims {
                if q.k == K::L {
                    items.push(TileItem::Seg { x1: q.x1, y1: q.y1, x2: q.x2, y2: q.y2 });
                    continue;
                }
                let sw = js::min(js::max(q.a1 - q.a0, 0.0), 2.0 * std::f64::consts::PI);
                let sweep = if sw == 0.0 || sw.is_nan() { 2.0 * std::f64::consts::PI } else { sw };
                let n = js::max(4.0, (sweep / (std::f64::consts::PI / 12.0)).ceil());
                let mut px = q.cx + q.r * q.a0.jcos();
                let mut py = q.cy + q.r * q.a0.jsin();
                let mut i = 1.0;
                while i <= n {
                    let a = q.a0 + sweep * i / n;
                    let (x, y) = (q.cx + q.r * a.jcos(), q.cy + q.r * a.jsin());
                    items.push(TileItem::Seg { x1: px, y1: py, x2: x, y2: y });
                    px = x;
                    py = y;
                    i += 1.0;
                }
            }
        }
        for f in &v.fills {
            for l in &f.loops {
                let pts: Vec<(f64, f64)> = l.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).collect();
                if !pts.is_empty() {
                    boxed(&mut items, &pts);
                }
            }
        }
        for p in &v.points {
            items.push(TileItem::Box { x0: p.1, y0: p.2, x1: p.1, y1: p.2 });
        }
        for t in &v.texts {
            if let Geo::Text(tx) = &t.e.geo {
                let c = text_corners(tx);
                let pts: Vec<(f64, f64)> = c.iter().map(|q| (q.x, q.y)).collect();
                boxed(&mut items, &pts);
            }
        }
    }
    (items, unknown)
}

/// `tilePlan`'s options.
#[derive(Clone, Debug)]
pub struct TileOpts<'a> {
    pub area: Bounds,
    pub paper: PaperSpec<'a>,
    pub portrait: bool,
    /// the n of 1:n (a number, not "fit")
    pub n: f64,
    pub margins: Option<Margins>,
    pub overlap: f64,
    pub skip_empty: bool,
}
impl Default for TileOpts<'_> {
    fn default() -> Self {
        TileOpts {
            area: Bounds { min_x: 0.0, min_y: 0.0, max_x: 0.0, max_y: 0.0 },
            paper: PaperSpec::Key("iso-a4"),
            portrait: false,
            n: f64::NAN,
            margins: None,
            overlap: DEFAULT_OVERLAP,
            skip_empty: false,
        }
    }
}
/// The plan: the scale, the area, the grid and the whole drawing at that scale.
pub struct Plan {
    pub s: f64,
    pub n: f64,
    pub area: Bounds,
    /// the area at its scale, mm
    pub mm: (f64, f64),
    pub grid: Grid,
    /// the display list of the whole area at that scale, in mm from its lower left corner
    pub whole: DisplayList,
    pub paper: PaperBox,
    pub name: String,
}

/// `tilePlan(doc, opts, displayOpts)`: the plan for a model area at scale 1:n on pages of `paper`; `mono` is the display list's.
/// Fails when `n` is not a number above 0.
pub fn tile_plan(doc: &Doc, o: &TileOpts<'_>, mono: bool) -> Result<Plan, String> {
    if !(o.n > 0.0) {
        return Err("tile: a scale is needed".to_string());
    }
    let s = s_of(doc, "mm", o.n);
    let pb = paper_box(&o.paper, o.portrait, o.margins);
    let a = &o.area;
    let mm = ((a.max_x - a.min_x) * s, (a.max_y - a.min_y) * s);
    let name = match doc.meta.get("name") {
        Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
        _ => "Drawing1".to_string(),
    };
    let sheet0 = Sheet {
        w: js::max(mm.0, 1e-9),
        h: js::max(mm.1, 1e-9),
        views: vec![SheetView {
            clip: None,
            m: Some([s, 0.0, 0.0, s, -a.min_x * s, -a.min_y * s]),
            entities: doc.model().cloned().collect(),
            frozen: None,
        }],
        name: name.clone(),
        scale: None,
    };
    let whole = display_list(doc, &sheet0, mono);
    let (items, unknown) = list_items(&whole);
    let g = grid::tile_grid(mm, &pb, &GridOpts { overlap: o.overlap, skip_empty: o.skip_empty, items: Some(&items), unknown });
    Ok(Plan { s, n: o.n, area: *a, mm, grid: g, whole, paper: pb, name })
}

/// A sheet of a tiled plot with the page it shows.
pub struct TileSheet {
    pub sheet: Sheet,
    pub page: Page,
}
/// `tileSheets(doc, plan)`: one sheet per kept page, in the shape `display_list` takes: the model's view matrix moved to the
/// page, clipped to the page's box.
pub fn tile_sheets(doc: &Doc, plan: &Plan) -> Vec<TileSheet> {
    let pb = &plan.paper;
    let (s, a) = (plan.s, &plan.area);
    plan.grid
        .kept
        .iter()
        .map(|pg| {
            let b = &pg.bx;
            let (bw, bh) = (b.x1 - b.x0, b.y1 - b.y0);
            let top = pb.h - pb.mt;
            let left = pb.ml;
            let m = [s, 0.0, 0.0, s, left - b.x0 - a.min_x * s, top - b.y1 - a.min_y * s];
            let clip = vec![P2::new(left, top - bh), P2::new(left + bw, top - bh), P2::new(left + bw, top), P2::new(left, top)];
            TileSheet {
                sheet: Sheet {
                    w: pb.w,
                    h: pb.h,
                    views: vec![SheetView { clip: Some(clip), m: Some(m), entities: doc.model().cloned().collect(), frozen: None }],
                    name: pg.label.clone(),
                    scale: None,
                },
                page: pg.clone(),
            }
        })
        .collect()
}

/// A marks view as a display-list view (layer `0`).
pub fn marks_view(m: &MarksView) -> ListView {
    let black = || "#000000".to_string();
    ListView {
        clip: None,
        pictures: Vec::new(),
        fills: m.fills.iter().map(|loops| Fill { color: black(), loops: loops.clone(), alpha: 1.0, layer: "0".into() }).collect(),
        masks: Vec::new(),
        strokes: m
            .strokes
            .iter()
            .map(|s| Stroke { color: black(), lw: s.lw, alpha: 1.0, cap: None, join: None, layer: "0".into(), prims: s.prims.clone() })
            .collect(),
        points: Vec::new(),
        texts: m
            .texts
            .iter()
            .map(|t| TextItem {
                color: black(),
                e: Entity::from_value(&json!({"type": "text", "layer": "0", "color": null, "x": t.x, "y": t.y, "h": t.h, "rot": 0, "ha": "left", "va": "baseline", "wf": 1, "s": t.s})),
                alpha: 1.0,
                layer: "0".into(),
            })
            .collect(),
    }
}

/// `tileLists(doc, opts, displayOpts, markOpts)`: every page as a display list (marks on top), with the names for the PDF.
/// Past the page limit nothing is made (the plan says so in `grid.too_many`).
pub fn tile_lists(doc: &Doc, o: &TileOpts<'_>, mono: bool, words: &MarkWords<'_>) -> Result<(Vec<DisplayList>, Vec<String>, Plan), String> {
    let plan = tile_plan(doc, o, mono)?;
    if plan.grid.too_many {
        return Ok((Vec::new(), Vec::new(), plan));
    }
    let sheets = tile_sheets(doc, &plan);
    let mut lists = Vec::new();
    for (i, sh) in sheets.iter().enumerate() {
        let mut list = display_list(doc, &sh.sheet, mono);
        let marks = grid::tile_marks(&sh.page, &plan.grid, &MarkOpts { index: i, page: words.page, ruler: words.ruler });
        list.views.push(marks_view(&marks));
        lists.push(list);
    }
    let names = sheets.iter().map(|s| s.sheet.name.clone()).collect();
    Ok((lists, names, plan))
}
/// `markOpts.words`.
#[derive(Default)]
pub struct MarkWords<'a> {
    pub page: Option<&'a grid::PageWords>,
    pub ruler: Option<&'a str>,
}
