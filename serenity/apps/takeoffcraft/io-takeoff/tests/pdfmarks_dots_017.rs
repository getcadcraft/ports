//! The count dots of the marked PDF (pdfmarks.js of TakeoffCraft 0.17.0): drawn at the screen's size on paper (`markerPdfRadius`), smaller on a page whose
//! dots would touch (`pageMarkerRadius`), where 0.16 drew every dot at 3.5 line widths. The radii come from cc-takeoff's countmarker (checked against countmarker.js
//! there); this checks the PDF carries them: the dot's first operator `x+r y m` is looked for in the page's content. (pdf-lib is not available under Node here, so
//! the JS cannot write a PDF to compare byte for byte; a page with a `UserUnit` is not covered.)

mod common;
use common::*;

use cc_io_takeoff::pdfmarks::{pdf_with_marks, pdf_with_marks_017};
use cc_io_takeoff::pdfread;
use cc_io_takeoff::pdfw::number_to_string;
use cc_takeoff::countmarker::{marker_pdf_radius, page_marker_radius};
use cc_takeoff::model::{self, Takeoff};
use serde_json::json;

fn has(bytes: &[u8], x: f64, y: f64) -> bool {
    let want = format!("{} {} m\n", number_to_string(x), number_to_string(y));
    bytes.windows(want.len()).any(|w| w == want.as_bytes())
}
fn takeoff(at: &[[f64; 2]]) -> (Vec<u8>, Takeoff) {
    let bytes = pdf(&[Page::new(612.0, 792.0, "")], "", &[]);
    let doc = pdfread::open(&bytes).expect("pdf");
    let mut t = Takeoff::default();
    t.add_file(&o(json!({ "hash": doc.hash, "name": "dots.pdf", "size": doc.size, "pages": 1 })));
    let sk = model::sheet_key(&doc.hash, 0.0);
    t.set_scale(&sk, &json!({ "method": "preset", "preset": "a1/4", "ftPerUnit": 1.0 / 18.0, "label": "1/4\"", "cal": null }), None)
        .expect("scale");
    let doors = item(&mut t, json!({ "name": "Doors", "type": "count", "mat": rate("850") }));
    for p in at {
        mark(&mut t, json!({ "item": doors, "sheet": sk, "pts": [{ "x": p[0], "y": p[1] }] }));
    }
    (bytes, t)
}

#[test]
fn dots_at_the_size_of_the_set_or_smaller_where_they_touch() {
    let spread = [[100.0, 100.0], [300.0, 500.0], [500.0, 200.0]];
    let (bytes, t) = takeoff(&spread);
    let hash = pdfread::open(&bytes).expect("pdf").hash;
    for k in ["xsmall", "small", "large"] {
        let r = page_marker_radius(k, &spread, 1.0);
        assert!((r - marker_pdf_radius(k, 1.0)).abs() < 1e-12, "far apart: the set's size");
        let out = pdf_with_marks_017(&bytes, &hash, &t.state, true, Some(k)).expect("marked");
        assert!(spread.iter().all(|p| has(&out.bytes, p[0] + r, p[1])), "{k}: {r}");
    }
    // no key: the medium size, the screen's 6 px
    let r = page_marker_radius("medium", &spread, 1.0);
    let out = pdf_with_marks_017(&bytes, &hash, &t.state, true, None).expect("marked");
    assert!(has(&out.bytes, 100.0 + r, 100.0));
    // dots that would touch: smaller than the set's size
    let dense = [[100.0, 100.0], [102.0, 100.0], [104.0, 101.0], [300.0, 300.0]];
    let (bytes, t) = takeoff(&dense);
    let hash = pdfread::open(&bytes).expect("pdf").hash;
    let r = page_marker_radius("large", &dense, 1.0);
    assert!(r < marker_pdf_radius("large", 1.0) - 1e-9, "{r}");
    let out = pdf_with_marks_017(&bytes, &hash, &t.state, true, Some("large")).expect("marked");
    assert!(dense.iter().all(|p| has(&out.bytes, p[0] + r, p[1])), "{r}");
    // 0.16's function still draws a share of the page: 3.5 line widths (1.02 here)
    let old = pdf_with_marks(&bytes, &hash, &t.state, true).expect("marked");
    let lw = 612.0f64 / 600.0;
    assert!(has(&old.bytes, 100.0 + lw * 3.5, 100.0) && !has(&old.bytes, 100.0 + r, 100.0));
}
