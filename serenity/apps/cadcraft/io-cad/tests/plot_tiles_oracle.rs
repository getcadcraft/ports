//! plot_tiles.rs (plot-tiles.js; CadCraft 0.17.0) against the JavaScript. `tests/data/plot_tiles_oracle.json`: `node pt_oracle.mjs`
//! (real drawings loaded in the app's own Doc; paperBox, tilePlan, listItems, tileSheets and tileLists on them: scales, units,
//! portrait, overlap, skipEmpty, custom papers; a scale that is not a number above 0 is refused). Expected values are what the
//! JavaScript returned. A display list is compared by counts and the sum of its coordinates, the marks view in full.
mod h3common;
use cc_cad::Doc;
use cc_cad_geom::geom::{Bounds, K, Prim};
use cc_cad_geom::plot_tile_grid::{Margins, PageWords, PaperBox, TileItem};
use cc_io_cad::plot::{DisplayList, ListView};
use cc_io_cad::plot_tiles::*;
use h3common::{fl, same};
use serde_json::{Value, json};

fn mg(v: &Value) -> Option<Margins> {
    v.as_object().map(|m| Margins { left: fl(&m["left"]), bottom: fl(&m["bottom"]), right: fl(&m["right"]), top: fl(&m["top"]) })
}
fn spec(v: &Value) -> PaperSpec<'_> {
    match v {
        Value::String(s) => PaperSpec::Key(s),
        _ => PaperSpec::Custom { w: fl(&v["w"]), h: fl(&v["h"]), unit: v["unit"].as_str(), margins: mg(&v["margins"]) },
    }
}
fn pbj(p: &PaperBox) -> Value {
    json!({"W": p.w, "H": p.h, "ml": p.ml, "mb": p.mb, "mr": p.mr, "mt": p.mt, "pw": p.pw, "ph": p.ph})
}
fn page_json(p: &cc_cad_geom::plot_tile_grid::Page) -> Value {
    json!({"col": p.col, "row": p.row, "label": p.label, "box": {"x0": p.bx.x0, "y0": p.bx.y0, "x1": p.bx.x1, "y1": p.bx.y1}, "empty": p.empty})
}
fn grid_json(g: &cc_cad_geom::plot_tile_grid::Grid) -> Value {
    json!({"cols": g.cols, "rows": g.rows, "count": g.count, "overlap": g.overlap, "paper": pbj(&g.paper), "area": {"w": g.area.0, "h": g.area.1},
        "pages": g.pages.iter().take(40).map(page_json).collect::<Vec<_>>(), "kept": g.kept.iter().take(40).map(page_json).collect::<Vec<_>>(),
        "xs": g.xs, "ys": g.ys, "tooMany": g.too_many, "step": {"x": g.step.0, "y": g.step.1}, "np": g.pages.len(), "nk": g.kept.len()})
}
fn sum_list(l: &DisplayList) -> Value {
    let (mut n_p, mut sum, mut n_s, mut n_f, mut n_t, mut n_pt, mut n_pic) = (0, 0.0, 0, 0, 0, 0, 0);
    for v in &l.views {
        n_s += v.strokes.len();
        for s in &v.strokes {
            for q in &s.prims {
                n_p += 1;
                sum += if q.k == K::L { q.x1 + q.y1 + q.x2 + q.y2 } else { q.cx + q.cy + q.r + q.a0 + q.a1 };
            }
        }
        n_f += v.fills.len();
        n_t += v.texts.len();
        n_pt += v.points.len();
        n_pic += v.pictures.len();
    }
    json!({"views": l.views.len(), "nS": n_s, "nP": n_p, "sum": sum, "nF": n_f, "nT": n_t, "nPt": n_pt, "nPic": n_pic})
}
fn prim_json(q: &Prim) -> Value {
    match q.k {
        K::L => json!({"k": "L", "x1": q.x1, "y1": q.y1, "x2": q.x2, "y2": q.y2}),
        K::A => json!({"k": "A", "cx": q.cx, "cy": q.cy, "r": q.r, "a0": q.a0, "a1": q.a1}),
    }
}
fn view_json(v: &ListView) -> Value {
    json!({"clip": null, "pictures": [], "masks": [], "points": [],
        "fills": v.fills.iter().map(|f| json!({"color": f.color, "loops": f.loops, "alpha": f.alpha})).collect::<Vec<_>>(),
        "strokes": v.strokes.iter().map(|s| json!({"color": s.color, "lw": s.lw, "alpha": s.alpha, "prims": s.prims.iter().map(prim_json).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "texts": v.texts.iter().map(|t| json!({"color": t.color, "alpha": t.alpha, "e": t.e.to_value()})).collect::<Vec<_>>()})
}
fn item_json(i: &TileItem) -> Value {
    match *i {
        TileItem::Seg { x1, y1, x2, y2 } => json!({"x1": x1, "y1": y1, "x2": x2, "y2": y2}),
        TileItem::Box { x0, y0, x1, y1 } => json!({"x0": x0, "y0": y0, "x1": x1, "y1": y1}),
    }
}

#[test]
fn plot_tiles_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/plot_tiles_oracle.json")).unwrap();
    for c in d["paperBox"].as_array().unwrap() {
        let got = paper_box(&spec(&c["paper"]), c["portrait"].as_bool().unwrap(), mg(&c["mg"]));
        same(&pbj(&got), &c["out"], &format!("paperBox {}", c["paper"]));
    }
    for c in d["errors"].as_array().unwrap() {
        let n = if c["n"] == json!("undef") || c["n"] == json!("x") { f64::NAN } else { fl(&c["n"]) };
        let doc = Doc::new();
        let o = TileOpts { area: Bounds { min_x: 0.0, min_y: 0.0, max_x: 10.0, max_y: 10.0 }, n, ..TileOpts::default() };
        assert_eq!(tile_plan(&doc, &o, true).err().as_deref(), c["msg"].as_str());
    }
    let page_fn = |l: &str, k: usize, n: usize| format!("{l}:{k}:{n}");
    for c in d["plans"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut doc = Doc::new();
        doc.load(&json!({"entities": c["ents"], "meta": c["meta"]}));
        let o = &c["o"];
        let a = &o["area"];
        let opts = TileOpts {
            area: Bounds { min_x: fl(&a["minX"]), min_y: fl(&a["minY"]), max_x: fl(&a["maxX"]), max_y: fl(&a["maxY"]) },
            paper: spec(&o["paper"]),
            portrait: o["portrait"].as_bool().unwrap_or(false),
            n: fl(&o["n"]),
            margins: mg(&o["margins"]),
            overlap: o.get("overlap").map_or(cc_cad_geom::plot_tile_grid::DEFAULT_OVERLAP, fl),
            skip_empty: o["skipEmpty"].as_bool().unwrap_or(false),
        };
        let plan = tile_plan(&doc, &opts, true).unwrap();
        let p = &c["plan"];
        let got = json!({"s": plan.s, "n": plan.n, "area": {"minX": plan.area.min_x, "minY": plan.area.min_y, "maxX": plan.area.max_x, "maxY": plan.area.max_y},
            "mm": {"w": plan.mm.0, "h": plan.mm.1}, "grid": grid_json(&plan.grid), "paper": pbj(&plan.paper), "name": plan.name, "whole": sum_list(&plan.whole)});
        same(&got, p, &format!("{name}: plan"));
        let (items, unknown) = list_items(&plan.whole);
        same(&Value::Array(items.iter().map(item_json).collect()), &c["items"], &format!("{name}: items"));
        assert_eq!(json!(unknown), c["unknown"], "{name}: unknown");
        let sheets = if plan.grid.too_many { Vec::new() } else { tile_sheets(&doc, &plan) };
        let got: Vec<Value> = sheets
            .iter()
            .map(|s| {
                let v = &s.sheet.views[0];
                json!({"w": s.sheet.w, "h": s.sheet.h, "name": s.sheet.name,
                    "view": {"cloud": false, "clip": v.clip.as_ref().map(|c| c.iter().map(|q| json!({"x": q.x, "y": q.y})).collect::<Vec<_>>()), "m": v.m, "n": v.entities.len()},
                    "page": page_json(&s.page)})
            })
            .collect();
        same(&Value::Array(got), &c["sheets"], &format!("{name}: sheets"));
        let words = MarkWords {
            page: c["words"].as_bool().unwrap().then_some(&page_fn as &PageWords),
            ruler: c["words"].as_bool().unwrap().then_some("R"),
        };
        let (lists, names, _) = tile_lists(&doc, &opts, true, &words).unwrap();
        let l = &c["lists"];
        assert_eq!(json!(lists.len()), l["n"], "{name}: lists");
        assert_eq!(json!(names), l["names"], "{name}: names");
        same(&Value::Array(lists.iter().map(sum_list).collect()), &l["sums"], &format!("{name}: sums"));
        let marks: Vec<Value> = lists.iter().take(3).map(|x| view_json(x.views.last().unwrap())).collect();
        same(&Value::Array(marks), &l["marks"], &format!("{name}: marks"));
    }
}
