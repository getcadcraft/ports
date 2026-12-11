//! The 0.14.0 forward-port, slice T4 (dimensions), driven end to end as the reference's own tests drive it: a stub
//! host, typed lines and clicks. The words are the real catalog files, merged in the order the window lays them
//! (0.5's `en.json`, then `0.12.1/en.json`, then `0.14.0/en.json`).
//!
//! Where the expected lines and objects come from is said at each test: the reference's tests
//! (`tests/tools/cadcraft-test/browser-dimbreak-text.mjs`, `tests/tools/cadcraft-test/dim-rebuild.mjs`) or the 0.14.0
//! module run under node with the same input.

#![recursion_limit = "1024"]

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::{Entity, Geo};
use cc_cad_geom::dims::dim_geometry;
use cc_cad_geom::geom::{Bounds, text_corners};
use cc_cad_geom::pick::{dist_to_entity, in_window};
use cc_engine::{Engine, Host, Lang};
use cc_geom::P2;
use serde_json::{Value, json};

#[derive(Default)]
struct Log {
    printed: Vec<String>,
    last_prompt: String,
    selection: Vec<u64>,
}

struct Stub(Rc<RefCell<Log>>);

impl Host for Stub {
    fn print(&mut self, s: &str) {
        self.0.borrow_mut().printed.push(s.into());
    }
    fn prompt(&mut self, s: &str) {
        self.0.borrow_mut().last_prompt = s.into();
    }
    fn cursor(&self) -> Option<P2> {
        Some(P2::new(0.0, 0.0))
    }
    fn selection(&self) -> Vec<u64> {
        self.0.borrow().selection.clone()
    }
    fn set_selection(&mut self, ids: &[u64]) {
        self.0.borrow_mut().selection = ids.to_vec();
    }
    fn pick_at(&self, doc: &Doc, p: P2) -> Option<u64> {
        let mut best = None;
        let mut bd = 0.5;
        for e in doc.entities() {
            let d = dist_to_entity(e, p, Some(&doc.blocks));
            if d < bd {
                bd = d;
                best = e.id;
            }
        }
        best
    }
    fn pick_window(&self, doc: &Doc, w: &Bounds, crossing: bool) -> Vec<u64> {
        doc.entities().filter(|e| in_window(e, w, crossing, Some(&doc.blocks))).filter_map(|e| e.id).collect()
    }
    fn preview(&mut self, _ents: Vec<Entity>) {}
    fn zoom_extents(&mut self) {}
    fn zoom_window(&mut self, _a: P2, _b: P2, _exact: bool) {}
}

/// The catalog the window prints from: the three real files, each laid over the one before.
fn lang() -> Lang {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/lang/cadcraft/");
    let mut all = serde_json::Map::new();
    for f in ["en.json", "0.12.1/en.json", "0.14.0/en.json"] {
        let text = std::fs::read_to_string(format!("{dir}{f}")).unwrap_or_else(|e| panic!("{f}: {e}"));
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
        for (k, s) in v.as_object().unwrap_or_else(|| panic!("{f}: not an object")) {
            all.insert(k.clone(), s.clone());
        }
    }
    Lang::new(&Value::Object(all))
}

struct H {
    eng: Engine,
    log: Rc<RefCell<Log>>,
}

impl H {
    fn new() -> H {
        H::with(Doc::new())
    }
    fn load(v: Value) -> H {
        let mut d = Doc::new();
        d.load(&v);
        H::with(d)
    }
    fn with(doc: Doc) -> H {
        let log = Rc::new(RefCell::new(Log::default()));
        let eng = Engine::new(doc, Box::new(Stub(Rc::clone(&log))), lang());
        H { eng, log }
    }
    fn ty(&mut self, lines: &[&str]) {
        for l in lines {
            self.eng.text(l);
        }
    }
    fn click(&mut self, x: f64, y: f64) -> bool {
        self.eng.click(P2::new(x, y), None, P2::new(x, y))
    }
    fn set_sel(&self, ids: &[u64]) {
        self.log.borrow_mut().selection = ids.to_vec();
    }
    fn sel(&self) -> Vec<u64> {
        self.log.borrow().selection.clone()
    }
    fn all(&self) -> Vec<Entity> {
        self.eng.doc().all()
    }
    fn last(&self) -> String {
        self.log.borrow().printed.last().cloned().unwrap_or_default()
    }
    fn prompt(&self) -> String {
        self.log.borrow().last_prompt.clone()
    }
    fn undo_labels(&self) -> Vec<String> {
        self.eng.doc().undo_stack.iter().map(|s| s.label.clone()).collect()
    }
    fn dims(&self) -> Vec<Entity> {
        self.all().into_iter().filter(|e| matches!(e.geo, Geo::Dim(_))).collect()
    }
    fn texts(&self) -> Vec<Entity> {
        self.all().into_iter().filter(|e| matches!(e.geo, Geo::Text(_))).collect()
    }
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

// ---------------------------------------------------------------------------------------------------- DIMBREAK

/// A break is 1.5 × the text height of the default style (browser-dimbreak-text.mjs `GAP`).
const GAP: f64 = 1.5 * 2.5;

/// The lines a dimension draws, by role: (role, x1, y1, x2, y2).
fn dim_lines(d: &Entity) -> Vec<(String, f64, f64, f64, f64)> {
    dim_geometry(d)
        .iter()
        .filter_map(|p| match &p.geo {
            Geo::Line(l) => Some((p.extra.get("role").and_then(Value::as_str).unwrap_or("").to_string(), l.x1, l.y1, l.x2, l.y2)),
            _ => None,
        })
        .collect()
}

/// browser-dimbreak-text.mjs `hole(d)`: the pieces of the horizontal dimension line, and the hole between the first
/// two: (pieces, from, to).
fn hole(d: &Entity) -> (usize, f64, f64) {
    let mut l: Vec<(f64, f64)> = dim_lines(d)
        .into_iter()
        .filter(|p| p.0.starts_with("dim") && (p.2 - p.4).abs() < 1e-6)
        .map(|p| (p.1.min(p.3), p.1.max(p.3)))
        .collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    if l.len() > 1 { (l.len(), l[0].1, l[1].0) } else { (l.len(), f64::NAN, f64::NAN) }
}

fn corners(e: &Entity) -> [P2; 4] {
    match &e.geo {
        Geo::Text(t) => text_corners(t),
        _ => panic!("not a text"),
    }
}

fn brk(d: &Entity) -> Option<Value> {
    d.extra.get("brk").cloned()
}

/// DIMBREAK Auto at a text of one line across the dimension line, the gap closing and opening as the text is moved,
/// and Remove. This is browser-dimbreak-text.mjs sections 1, 4 and 5 (the reference's test, which needs a browser),
/// typed the same way; the record's numbers are 0.14.0's `breakCuts` run under node on the same two objects.
#[test]
fn dimbreak_auto_opens_a_gap_at_a_text_and_follows_it() {
    let mut h = H::new();
    h.ty(&["DIMLINEAR", "0,0", "100,0", "50,20"]);
    h.ty(&["TEXT", "12,19", "2.5", "0", "NOTE ACROSS", ""]);
    assert_eq!((h.dims().len(), h.texts().len()), (1, 1), "a linear dimension and a text are drawn");
    let c = corners(&h.texts()[0]);
    let (t0, t1) = (c.iter().map(|p| p.x).fold(f64::INFINITY, f64::min), c.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max));

    h.ty(&["DIMBREAK"]);
    assert_eq!(h.prompt(), "Select dimensions to add or remove breaks:");
    h.click(80.0, 20.0);
    h.ty(&[""]);
    assert_eq!(h.prompt(), "Break where other objects cross [Auto/Manual/Remove] <A>:");
    h.ty(&[""]);
    assert_eq!(h.last(), "Added 1 breaks to 1 dimensions.");
    let d = h.dims().remove(0);
    assert_eq!(brk(&d), Some(json!({ "auto": true, "au": [[2, 0.10125, 0.392197075]] })));
    let (n, from, to) = hole(&d);
    assert!(
        n == 2 && near(from, t0 - GAP / 2.0, 1e-5) && near(to, t1 + GAP / 2.0, 1e-5),
        "the gap is the text plus half a break on each side: {n} {from} {to}"
    );
    assert_eq!(h.undo_labels().last().map(String::as_str), Some("DIMBREAK"));

    // moved away: the gap closes, in the MOVE's own step; moved back: it opens again
    let text_id = h.texts()[0].id.expect("an id");
    let steps = h.undo_labels().len();
    h.set_sel(&[text_id]);
    h.ty(&["MOVE", "0,0", "0,15"]);
    let d = h.dims().remove(0);
    assert_eq!(brk(&d), Some(json!({ "auto": true })), "moved away: no automatic gap, still automatic");
    assert_eq!(hole(&d).0, 1);
    assert_eq!(h.undo_labels().len(), steps + 1);
    h.set_sel(&[text_id]);
    h.ty(&["MOVE", "0,0", "0,-15"]);
    let d = h.dims().remove(0);
    let (n, from, to) = hole(&d);
    assert!(n == 2 && near(from, t0 - GAP / 2.0, 1e-5) && near(to, t1 + GAP / 2.0, 1e-5), "moved back: the gap opens again");

    // Remove: the lines are whole
    h.ty(&["DBREAK"]);
    h.click(80.0, 20.0);
    h.ty(&["", "R"]);
    assert_eq!(h.last(), "Removed the breaks from 1 dimensions.");
    let d = h.dims().remove(0);
    assert_eq!(brk(&d), None);
    assert_eq!(hole(&d).0, 1);
    assert_eq!(dim_lines(&d).iter().filter(|p| p.0 == "ext1").count(), 1);
}

/// A paragraph turned 30 degrees across an extension line (browser-dimbreak-text.mjs section 2; the paragraph is
/// loaded, where the reference types it into the editor): the extension line has a gap that follows the turned box,
/// and the dimension line keeps its gap at the other text. The record is `breakCuts` under node on these objects.
#[test]
fn dimbreak_auto_cuts_an_extension_line_at_a_turned_paragraph() {
    let mut h = H::load(json!({
        "layers": [{ "name": "0" }],
        "entities": [
            { "id": 1, "type": "dim", "layer": "0", "kind": "linear", "p1": { "x": 0, "y": 0 }, "p2": { "x": 100, "y": 0 },
              "loc": { "x": 50, "y": 20 }, "rot": 0, "text": "" },
            { "id": 2, "type": "text", "layer": "0", "x": 12, "y": 19, "h": 2.5, "rot": 0, "s": "NOTE ACROSS" },
            { "id": 3, "type": "text", "layer": "0", "x": -6, "y": 10, "h": 2, "rot": std::f64::consts::FRAC_PI_6, "ww": 14, "s": "TURNED NOTE" }
        ]
    }));
    h.ty(&["DIMBREAK"]);
    h.click(80.0, 20.0);
    h.ty(&["", "A"]);
    assert_eq!(h.last(), "Added 2 breaks to 1 dimensions.");
    let d = h.dims().remove(0);
    assert_eq!(brk(&d), Some(json!({ "auto": true, "au": [[0, 0.344974537, 0.825381949], [2, 0.10125, 0.392197075]] })));
    // where x = 0 crosses the turned box
    let para = corners(&h.texts()[1]);
    let mut crossings: Vec<f64> = Vec::new();
    for i in 0..4 {
        let (a, b) = (para[i], para[(i + 1) % 4]);
        let f = (0.0 - a.x) / (b.x - a.x);
        if (0.0..=1.0).contains(&f) {
            crossings.push(a.y + (b.y - a.y) * f);
        }
    }
    crossings.sort_by(f64::total_cmp);
    let ext: Vec<_> = dim_lines(&d).into_iter().filter(|p| p.0 == "ext1").collect();
    let mut ys: Vec<f64> = ext.iter().flat_map(|p| [p.2, p.4]).collect();
    ys.sort_by(f64::total_cmp);
    assert!(
        ext.len() == 2
            && crossings.len() == 2
            && near(ys[1], crossings[0] - GAP / 2.0, 1e-5)
            && near(ys[2], crossings[1] + GAP / 2.0, 1e-5),
        "the extension line has a gap that follows the turned box: {ys:?} {crossings:?}"
    );
    assert_eq!(hole(&d).0, 2, "the dimension line keeps its gap");
}

/// The text of one dimension on the line of another (browser-dimbreak-text.mjs section 3, typed the same way): Auto
/// on the second breaks at the first one's line and text, as one gap. The record is `breakCuts` under node.
#[test]
fn dimbreak_auto_breaks_at_another_dimensions_line_and_text() {
    let mut h = H::new();
    h.ty(&["DIMLINEAR", "200,0", "@40,0", "@-20,20"]);
    h.ty(&["DIMLINEAR", "250,-10", "@0,60", "@-30,-38"]);
    let first = h.dims().remove(0);
    let ys: Vec<f64> = dim_geometry(&first)
        .iter()
        .find_map(|p| if let Geo::Text(t) = &p.geo { Some(text_corners(t)) } else { None })
        .expect("the first dimension's text")
        .iter()
        .map(|p| p.y)
        .collect();
    let (lo, hi) = (ys.iter().copied().fold(f64::INFINITY, f64::min), ys.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    h.ty(&["DIMBREAK"]);
    h.click(220.0, 0.0);
    h.ty(&["", ""]);
    assert_eq!(h.last(), "Added 1 breaks to 1 dimensions.");
    let second = h.dims().remove(1);
    assert_eq!(brk(&second), Some(json!({ "auto": true, "au": [[2, 0.46875, 0.583333333]] })));
    let mut vl: Vec<(f64, f64)> = dim_lines(&second)
        .into_iter()
        .filter(|p| p.0.starts_with("dim") && (p.1 - p.3).abs() < 1e-6)
        .map(|p| (p.2.min(p.4), p.2.max(p.4)))
        .collect();
    vl.sort_by(|a, b| a.0.total_cmp(&b.0));
    let covered = !vl.iter().any(|(a, b)| *a < hi + GAP / 2.0 - 1e-5 && *b > lo - GAP / 2.0 + 1e-5);
    assert!(
        covered && vl.iter().any(|(_, b)| near(*b, 20.0 - GAP / 2.0, 1e-5)) && vl.iter().any(|(a, _)| near(*a, hi + GAP / 2.0, 1e-5)),
        "{vl:?} {lo} {hi}"
    );
}

/// The count said is the gaps the record holds, joined (dims-ors-cmd.js `n += (next.brk?.au || []).length`): a line
/// through the text's gap adds none and two lines 1 apart make one; a multileader's note and the text and attribute
/// value inside a block reference cut too; what is on a layer that is off does not. Records: `breakCuts` under node.
#[test]
fn dimbreak_auto_counts_joined_gaps_and_reads_leaders_and_blocks() {
    let dim = json!({ "id": 1, "type": "dim", "layer": "0", "kind": "linear", "p1": { "x": 0, "y": 0 }, "p2": { "x": 100, "y": 0 },
        "loc": { "x": 50, "y": 20 }, "rot": 0, "text": "" });
    let mut h = H::load(json!({
        "layers": [{ "name": "0" }, { "name": "HID", "on": false }],
        "entities": [
            dim.clone(),
            { "id": 2, "type": "text", "layer": "0", "x": 12, "y": 19, "h": 2.5, "rot": 0, "s": "NOTE ACROSS" },
            { "id": 3, "type": "line", "layer": "0", "x1": 20, "y1": 10, "x2": 20, "y2": 30 },
            { "id": 4, "type": "line", "layer": "0", "x1": 80, "y1": 10, "x2": 80, "y2": 30 },
            { "id": 5, "type": "line", "layer": "0", "x1": 81, "y1": 10, "x2": 81, "y2": 30 },
            { "id": 6, "type": "text", "layer": "HID", "x": 50, "y": 19, "h": 2.5, "rot": 0, "s": "HIDDEN" }
        ]
    }));
    h.set_sel(&[1]);
    h.ty(&["DIMBREAK", "A"]);
    assert_eq!(h.last(), "Added 2 breaks to 1 dimensions.");
    assert_eq!(brk(&h.dims()[0]), Some(json!({ "auto": true, "au": [[2, 0.10125, 0.392197075], [2, 0.78125, 0.82875]] })));
    assert_eq!(h.sel(), Vec::<u64>::new(), "the selection is cleared");

    let mut h = H::load(json!({
        "layers": [{ "name": "0" }],
        "blocks": [{ "name": "TAG", "base": { "x": 0, "y": 0 },
            "entities": [{ "type": "text", "layer": "0", "x": 0, "y": 0, "h": 2, "s": "IN BLOCK" }],
            "attdefs": [{ "tag": "NO", "prompt": "Number", "def": "A1", "x": 0, "y": -4, "h": 2 }] }],
        "entities": [
            dim,
            { "id": 2, "type": "mleader", "layer": "0", "pts": [{ "x": 20, "y": 40 }, { "x": 30, "y": 21 }], "dir": 1, "s": "SEE NOTE 4", "h": 2.5 },
            { "id": 3, "type": "insert", "layer": "0", "block": "TAG", "x": 60, "y": 29, "sx": -2, "sy": 2,
              "rot": std::f64::consts::FRAC_PI_2, "attrs": { "NO": "B77" } }
        ]
    }));
    h.set_sel(&[1]);
    h.ty(&["DIMBREAK", "A"]);
    // the note's gap runs into the gap at the block's text; the attribute's value is a gap of its own
    assert_eq!(h.last(), "Added 2 breaks to 1 dimensions.");
    assert_eq!(brk(&h.dims()[0]), Some(json!({ "auto": true, "au": [[2, 0.31625, 0.61875], [2, 0.62125, 0.69875]] })));
}
