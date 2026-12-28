//! plot_tile_grid.rs (plot-tile-grid.js; CadCraft 0.17.0) against the JavaScript. `node ptg_oracle.mjs >
//! cad-geom/tests/data/plot_tile_grid_oracle.json` calls rowLetter, segmentMeetsBox, boxFor, tileGrid and tileMarks on chosen and
//! hostile inputs (huge areas, overlap NaN / negative / larger than the page, items, skipEmpty, unknown). A grid of more than
//! 40 pages is recorded as its counts and first three pages.
mod h3common;
use cc_cad_geom::geom::{K, Prim};
use cc_cad_geom::plot_tile_grid::*;
use h3common::{fl, same};
use serde_json::{Value, json};

fn tbj(b: &TBox) -> Value {
    json!({"x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1})
}
fn pb(v: &Value) -> PaperBox {
    PaperBox {
        w: fl(&v["W"]),
        h: fl(&v["H"]),
        ml: fl(&v["ml"]),
        mb: fl(&v["mb"]),
        mr: fl(&v["mr"]),
        mt: fl(&v["mt"]),
        pw: fl(&v["pw"]),
        ph: fl(&v["ph"]),
    }
}
fn pbj(p: &PaperBox) -> Value {
    json!({"W": p.w, "H": p.h, "ml": p.ml, "mb": p.mb, "mr": p.mr, "mt": p.mt, "pw": p.pw, "ph": p.ph})
}
fn page_json(p: &Page) -> Value {
    json!({"col": p.col, "row": p.row, "label": p.label, "box": tbj(&p.bx), "empty": p.empty})
}
fn trim(g: &Grid) -> Value {
    let cut = |v: &[Page]| -> Vec<Value> { v.iter().take(if g.pages.len() > 40 { 3 } else { usize::MAX }).map(page_json).collect() };
    json!({"cols": g.cols, "rows": g.rows, "count": g.count, "overlap": g.overlap, "paper": pbj(&g.paper), "area": {"w": g.area.0, "h": g.area.1},
        "pages": cut(&g.pages), "kept": cut(&g.kept), "xs": g.xs, "ys": g.ys, "tooMany": g.too_many, "step": {"x": g.step.0, "y": g.step.1},
        "np": g.pages.len(), "nk": g.kept.len()})
}
fn prim_json(q: &Prim) -> Value {
    match q.k {
        K::L => json!({"k": "L", "x1": q.x1, "y1": q.y1, "x2": q.x2, "y2": q.y2}),
        K::A => json!({"k": "A", "cx": q.cx, "cy": q.cy, "r": q.r, "a0": q.a0, "a1": q.a1}),
    }
}
fn items(v: &Value) -> Vec<TileItem> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|i| {
            if i.get("x2").is_some() {
                TileItem::Seg { x1: fl(&i["x1"]), y1: fl(&i["y1"]), x2: fl(&i["x2"]), y2: fl(&i["y2"]) }
            } else {
                TileItem::Box { x0: fl(&i["x0"]), y0: fl(&i["y0"]), x1: fl(&i["x1"]), y1: fl(&i["y1"]) }
            }
        })
        .collect()
}

#[test]
fn plot_tile_grid_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/plot_tile_grid_oracle.json")).unwrap();
    same(&json!([MAX_PAGES, DEFAULT_OVERLAP, TILE_MARGIN]), &d["consts"], "consts");
    for l in d["letters"].as_array().unwrap() {
        assert_eq!(json!(row_letter(fl(&l[0]))), l[1]);
    }
    let b = TBox { x0: 0.0, y0: 0.0, x1: 10.0, y1: 10.0 };
    for s in d["seg"].as_array().unwrap() {
        let v: Vec<f64> = s["s"].as_array().unwrap().iter().map(fl).collect();
        assert_eq!(json!(segment_meets_box(v[0], v[1], v[2], v[3], &b)), s["out"], "seg {s}");
    }
    for c in d["boxes"].as_array().unwrap() {
        let mg = c["mg"].as_object().map_or_else(Margins::default, |m| Margins {
            left: fl(&m["left"]),
            bottom: fl(&m["bottom"]),
            right: fl(&m["right"]),
            top: fl(&m["top"]),
        });
        same(&pbj(&box_for(fl(&c["W"]), fl(&c["H"]), mg)), &c["out"], "boxFor");
    }
    let mut grids: Vec<Grid> = Vec::new();
    for (n, c) in d["grids"].as_array().unwrap().iter().enumerate() {
        let o = &c["o"];
        let its = o.get("itemsData").filter(|v| !v.is_null()).map(items);
        let opts = GridOpts {
            overlap: o.get("overlap").map_or(DEFAULT_OVERLAP, fl),
            skip_empty: o["skipEmpty"].as_bool().unwrap_or(false),
            items: its.as_deref(),
            unknown: o["unknown"].as_bool().unwrap_or(false),
        };
        let g = tile_grid((fl(&c["area"]["w"]), fl(&c["area"]["h"])), &pb(&c["paper"]), &opts);
        same(&trim(&g), &c["out"], &format!("grid {n}"));
        grids.push(g);
    }
    let mut n_marks = 0;
    for m in d["marks"].as_array().unwrap() {
        n_marks += 1;
        let g = &grids[m["grid"].as_u64().unwrap() as usize];
        let idx = m["idx"].as_u64().unwrap() as usize;
        let page = &g.kept[idx];
        let page_fn = |l: &str, k: usize, n: usize| format!("{l}/{k}/{n}");
        let w = m["words"].as_u64().unwrap();
        let o = MarkOpts {
            index: idx,
            page: (w == 1).then_some(&page_fn as &PageWords),
            ruler: if w == 1 {
                Some("50 mm")
            } else if w == 2 {
                Some("")
            } else {
                None
            },
        };
        let v = tile_marks(page, g, &o);
        let got = json!({
            "fills": v.fills.iter().map(|f| json!({"color": "#000000", "loops": f, "alpha": 1})).collect::<Vec<_>>(),
            "strokes": v.strokes.iter().map(|s| json!({"color": "#000000", "lw": s.lw, "alpha": 1, "prims": s.prims.iter().map(prim_json).collect::<Vec<_>>()})).collect::<Vec<_>>(),
            "texts": v.texts.iter().map(|t| json!({"color": "#000000", "alpha": 1, "e": {"type": "text", "layer": "0", "color": null, "x": t.x, "y": t.y, "h": t.h, "rot": 0, "ha": "left", "va": "baseline", "wf": 1, "s": t.s}})).collect::<Vec<_>>(),
            "clip": null, "pictures": [], "masks": [], "points": []
        });
        same(&got, &m["out"], &format!("marks {} {}", m["grid"], idx));
    }
    assert!(n_marks > 10);
}
