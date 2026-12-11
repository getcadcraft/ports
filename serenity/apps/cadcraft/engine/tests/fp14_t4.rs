//! The 0.14.0 forward-port, slice T4 (dimensions), driven end to end as the reference's own tests drive it: a stub
//! host, typed lines and clicks. The words are the real catalog files, merged in the order the window lays them
//! (0.5's `en.json`, then `0.12.1/en.json`, then `0.14.0/en.json`).
//!
//! Where the expected lines and objects come from is said at each test: the reference's tests
//! (`tests/tools/cadcraft-test/browser-dimbreak-text.mjs`, `tests/tools/cadcraft-test/dim-rebuild.mjs`) or the 0.14.0
//! module run under node with the same input.

#![recursion_limit = "1024"]

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::{Entity, Geo};
use cc_cad_geom::corners::explode_entity;
use cc_cad_geom::dims::{dim_geometry, dim_text};
use cc_cad_geom::geom::{Bounds, text_corners};
use cc_cad_geom::jsmath::JsMath;
use cc_cad_geom::pick::{dist_to_entity, in_window};
use cc_engine::cmd::dimrebuild::{Applied, Apply, Pieces, apply_rebuild, keeps_text, pieces_layer, scan_loose};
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
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../assets/lang/cadcraft/");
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
    /// The lines printed since the last `Command: …` line.
    fn since_command(&self) -> Vec<String> {
        let p = self.log.borrow().printed.clone();
        let from = p.iter().rposition(|l| l.starts_with("Command: ")).map_or(0, |i| i + 1);
        p[from..].to_vec()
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

// ---------------------------------------------------------------------------------------------------- DIMREBUILD

/// The reference's seed (`dim-rebuild.mjs` `fill`): linear dimensions of these lengths, 40 apart, exploded into the
/// drawing as loose lines, heads and numbers; `wrong` makes the second one's number 999.
fn seed(doc: &mut Doc, lfac: f64, wrong: bool, st: Value, lens: &[f64], layer: &str) {
    doc.change("seed", |d| {
        for (i, len) in lens.iter().enumerate() {
            let y = i as f64 * 40.0;
            let mut style = st.as_object().cloned().unwrap_or_default();
            style.insert("lfac".into(), json!(lfac));
            let dim = Entity::from_value(&json!({
                "type": "dim", "kind": "linear", "layer": layer, "color": null, "text": "", "st": style,
                "p1": { "x": 0, "y": y }, "p2": { "x": len, "y": y }, "loc": { "x": len / 2.0, "y": y + 12.0 }, "rot": 0
            }));
            for mut e in explode_entity(&dim, None).expect("a dimension explodes") {
                if wrong
                    && i == 1
                    && let Geo::Text(t) = &mut e.geo
                {
                    t.s = "999".into();
                }
                e.id = None;
                d.add(e)?;
            }
        }
        Ok(())
    })
    .expect("seeded");
}

fn seeded(lfac: f64, wrong: bool) -> H {
    let mut doc = Doc::new();
    seed(&mut doc, lfac, wrong, json!({}), &[100.0, 60.0, 80.0], "0");
    H::with(doc)
}

/// A hand-made dimension with no extension lines: a line, a head at each end, a number above its middle.
fn hand_made(doc: &mut Doc, extra: &[Value]) {
    doc.change("seed", |d| {
        d.add(Entity::from_value(&json!({ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 40, "y2": 0 })))?;
        for (x, ang) in [(0.0f64, std::f64::consts::PI), (40.0, 0.0)] {
            let s = 2.5;
            let b = (x - ang.cos() * s, -ang.sin() * s);
            let n = (-ang.sin() * s / 6.0, ang.cos() * s / 6.0);
            d.add(Entity::from_value(&json!({ "type": "hatch", "layer": "0", "solid": true,
                "loops": [[x, 0, b.0 + n.0, b.1 + n.1, b.0 - n.0, b.1 - n.1, x, 0]] })))?;
        }
        d.add(Entity::from_value(
            &json!({ "type": "text", "layer": "0", "s": "40", "x": 20, "y": 2, "h": 2.5, "rot": 0, "ha": "center", "va": "middle" }),
        ))?;
        for v in extra {
            d.add(Entity::from_value(v))?;
        }
        Ok(())
    })
    .expect("seeded");
}

/// (id, type, layer) of everything that is not a dimension.
fn others(h: &H) -> Vec<(u64, String, String)> {
    h.all()
        .iter()
        .filter(|e| !matches!(e.geo, Geo::Dim(_)))
        .map(|e| {
            let v = e.to_value();
            (e.id.unwrap_or(0), v["type"].as_str().unwrap_or("").to_string(), e.layer.clone().unwrap_or_default())
        })
        .collect()
}
fn other_ids(h: &H) -> Vec<u64> {
    others(h).into_iter().map(|o| o.0).collect()
}
fn layers(h: &H) -> Vec<(String, bool)> {
    h.eng.doc().layers.values().map(|l| (l.name.clone(), l.on)).collect()
}
fn dim_values(h: &H) -> Vec<Value> {
    h.dims().iter().map(Entity::to_value).collect()
}

/// The prompt, as the reference prints it under node too: the catalog's text ends in "[All]" and the option list is
/// added after it (a list written into a text is dropped only when it has a "/" in it, and this one has one option).
const ASK: &str = "All without doubts, or Enter to leave the drawing as it is [All] [All]:";
/// The current dimension settings of a new drawing, as the reference's new dimensions carry them.
fn default_st() -> Value {
    json!({ "txt": 2.5, "asz": 2.5, "exe": 1.25, "exo": 0.625, "gap": 0.625, "dli": 3.75, "dec": 2, "adec": 0, "scale": 1, "tad": 1, "zin": 8 })
}

/// DIMREBUILD, then A: one wrong number of three (the reference's command check, `dim-rebuild.mjs`). The lines, the
/// dimensions made and what is left are 0.14.0's `dim-rebuild-cmd.js` run under node with the reference's stub host
/// on the same seed.
#[test]
fn dimrebuild_lists_the_finds_and_all_takes_those_without_a_doubt() {
    let mut h = seeded(1.0, true);
    assert_eq!(h.all().len(), 18);
    let cmd = h.eng.lookup("DIMRB").expect("DIMRB is a command");
    assert_eq!((cmd.name, cmd.aliases, cmd.no_repeat, cmd.keep_selection), ("DIMREBUILD", &["DIMRB"][..], true, true));
    h.ty(&["DIMREBUILD"]);
    assert_eq!(
        h.since_command(),
        [
            "3 found (3 linear), 1 doubtful.",
            "  1. Linear \u{b7} 80 \u{b7} measured 80",
            "  2. Linear \u{b7} 999 \u{b7} measured 60 \u{b7} the number does not fit the drawn size",
            "  3. Linear \u{b7} 100 \u{b7} measured 100"
        ]
    );
    assert_eq!(h.prompt(), ASK);
    assert_eq!((h.undo_labels(), h.all().len()), (vec!["seed".to_string()], 18), "listing changes nothing");
    h.ty(&["A"]);
    assert_eq!(h.last(), "2 dimensions made. 12 loose pieces deleted.");
    assert!(h.eng.running().is_none());
    assert_eq!(h.undo_labels(), ["seed", "DIMREBUILD"]);
    // the dimensions measure again (no text of their own); the origin is where the extension line pointed
    assert_eq!(
        dim_values(&h),
        vec![
            json!({ "type": "dim", "id": 19, "kind": "linear", "layer": "0", "color": null, "st": default_st(), "text": "", "rot": 0,
                "p1": { "x": 4.0372971400462194e-17, "y": 80 }, "p2": { "x": 80, "y": 80 }, "loc": { "x": 40, "y": 92 } }),
            json!({ "type": "dim", "id": 20, "kind": "linear", "layer": "0", "color": null, "st": default_st(), "text": "", "rot": 0,
                "p1": { "x": 4.0372971400462194e-17, "y": 0 }, "p2": { "x": 100, "y": 0 }, "loc": { "x": 50, "y": 12 } }),
        ]
    );
    // the doubtful one keeps all its pieces
    assert_eq!(other_ids(&h), [7, 8, 9, 10, 11, 12]);
    // one Undo brings all the pieces back
    h.eng.doc_mut().undo();
    assert_eq!((h.all().len(), h.dims().len()), (18, 0));

    // Enter leaves the drawing as it is
    h.ty(&["DIMRB"]);
    assert_eq!(h.prompt(), ASK);
    h.ty(&[""]);
    assert!(h.eng.running().is_none());
    assert_eq!((h.undo_labels(), h.all().len(), h.since_command().len()), (vec!["seed".to_string()], 18, 4));
    // a word that is not the option keeps the question open; Enter then leaves
    h.ty(&["DIMRB", "x"]);
    assert_eq!((h.prompt(), h.eng.running()), (ASK.to_string(), Some("DIMREBUILD")));
    h.ty(&[""]);
    assert!(h.eng.running().is_none());
    assert_eq!(h.all().len(), 18);
}

/// Numbers ten times the lengths: said, and the new dimensions carry the factor so they read as before; a second
/// run finds nothing (node, as above; the readings 1000, 600, 800 are the reference test's).
#[test]
fn dimrebuild_says_the_scale_and_the_new_dimensions_read_as_before() {
    let mut h = seeded(10.0, false);
    h.ty(&["DIMREBUILD"]);
    assert_eq!(
        h.since_command(),
        [
            "3 found (3 linear), 0 doubtful.",
            "The numbers are 10 \u{d7} the drawn lengths. The new dimensions carry that as their length factor, so they read as before; the drawing is not scaled.",
            "  1. Linear \u{b7} 800 \u{b7} measured 80",
            "  2. Linear \u{b7} 600 \u{b7} measured 60",
            "  3. Linear \u{b7} 1000 \u{b7} measured 100"
        ]
    );
    h.ty(&["A"]);
    assert_eq!(h.last(), "3 dimensions made. 18 loose pieces deleted.");
    let mut st = default_st();
    st["lfac"] = json!(10);
    let dims = h.dims();
    assert_eq!(dims.iter().map(|d| d.to_value()["st"].clone()).collect::<Vec<_>>(), vec![st.clone(), st.clone(), st]);
    assert_eq!(dims.iter().map(dim_text).collect::<Vec<_>>(), ["800", "600", "1000"]);
    assert_eq!((dims.iter().map(|d| d.id).collect::<Vec<_>>(), h.all().len()), (vec![Some(19), Some(20), Some(21)], 3));
    h.ty(&["DIMREBUILD"]);
    assert_eq!(h.since_command(), ["No dimensions found in loose pieces (3 objects looked at)."]);
    assert!(h.eng.running().is_none(), "nothing found: no question");
}

/// With a selection only that is looked at (an id that is gone is passed over), and the selection is kept until the
/// dimensions are made; a find with a piece on a locked layer is left alone and said (node, as above).
#[test]
fn dimrebuild_looks_at_the_selection_and_leaves_locked_pieces() {
    let mut h = seeded(1.0, false);
    h.set_sel(&[1, 2, 3, 4, 5, 6, 999]);
    h.ty(&["DIMREBUILD"]);
    assert_eq!(h.since_command(), ["1 found (1 linear), 0 doubtful.", "  1. Linear \u{b7} 100 \u{b7} measured 100"]);
    assert_eq!(h.sel(), [1, 2, 3, 4, 5, 6, 999], "the selection is kept while it asks");
    h.ty(&["A"]);
    assert_eq!(h.last(), "1 dimensions made. 6 loose pieces deleted.");
    assert_eq!((h.sel(), other_ids(&h)), (vec![], (7..=18).collect::<Vec<u64>>()));
    assert_eq!(h.dims().iter().map(|d| d.id).collect::<Vec<_>>(), [Some(19)]);

    let mut h = seeded(1.0, false);
    {
        let mut d = h.eng.doc_mut();
        d.change("x", |d| {
            d.add_layer(&json!({ "name": "LOCKED", "locked": true }));
            let mut e = d.get(12).cloned().expect("the number 60");
            e.layer = Some("LOCKED".into());
            d.update(12, e)?;
            Ok(())
        })
        .expect("moved to the locked layer");
    }
    h.ty(&["DIMREBUILD"]);
    assert_eq!(
        h.since_command(),
        [
            "3 found (3 linear), 0 doubtful.",
            "  1. Linear \u{b7} 80 \u{b7} measured 80",
            "  2. Linear \u{b7} 60 \u{b7} measured 60",
            "  3. Linear \u{b7} 100 \u{b7} measured 100"
        ]
    );
    h.ty(&["A"]);
    assert_eq!(h.last(), "2 dimensions made. 12 loose pieces deleted. 1 left alone: a piece is on a locked layer.");
    assert_eq!(other_ids(&h), [7, 8, 9, 10, 11, 12]);
    assert_eq!(h.undo_labels(), ["seed", "x", "DIMREBUILD"]);
}

/// Old numbers four times the style's height are said; a decimal comma goes into the new dimension's settings, and
/// the decimals of the old number where the style would write another number (100,3 for a drawn 100.25) (node).
#[test]
fn dimrebuild_says_the_text_size_and_keeps_the_comma_and_the_decimals() {
    let mut doc = Doc::new();
    seed(&mut doc, 1.0, false, json!({ "txt": 10, "asz": 8, "dsep": ",", "dec": 1 }), &[100.25, 60.5, 80.0], "0");
    let mut h = H::with(doc);
    h.ty(&["DIMREBUILD"]);
    assert_eq!(
        h.since_command(),
        [
            "3 found (3 linear), 0 doubtful.",
            "The old numbers are 10 high; this style writes them 2.5 high. For the old size pick or make a style that fits.",
            "  1. Linear \u{b7} 80 \u{b7} measured 80",
            "  2. Linear \u{b7} 60,5 \u{b7} measured 60.5",
            "  3. Linear \u{b7} 100,3 \u{b7} measured 100.25"
        ]
    );
    h.ty(&["A"]);
    assert_eq!(h.last(), "3 dimensions made. 18 loose pieces deleted.");
    let (plain, mut comma, mut one) = (default_st(), default_st(), default_st());
    comma["dsep"] = json!(",");
    one["dsep"] = json!(",");
    one["dec"] = json!(1);
    let dims = h.dims();
    assert_eq!(dims.iter().map(|d| d.to_value()["st"].clone()).collect::<Vec<_>>(), vec![plain, comma, one]);
    assert_eq!(dims.iter().map(dim_text).collect::<Vec<_>>(), ["80", "60,5", "100,3"], "they read as the old numbers did");
}

/// Only doubts: All makes nothing and there is no undo step. Nothing at all: one line, and no question (node).
#[test]
fn dimrebuild_makes_nothing_of_doubts_or_of_nothing() {
    let mut doc = Doc::new();
    hand_made(&mut doc, &[]);
    let mut h = H::with(doc);
    h.ty(&["DIMREBUILD"]);
    assert_eq!(
        h.since_command(),
        ["1 found (1 linear), 1 doubtful.", "  1. Linear \u{b7} 40 \u{b7} measured 40 \u{b7} no extension lines"]
    );
    h.ty(&["A"]);
    assert_eq!(h.last(), "0 dimensions made.");
    assert_eq!((h.undo_labels(), h.all().len(), h.dims().len()), (vec!["seed".to_string()], 4, 0));

    let mut doc = Doc::new();
    doc.change("seed", |d| d.add(Entity::from_value(&json!({ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 40, "y2": 0 }))))
        .expect("a line");
    let mut h = H::with(doc);
    h.ty(&["DIMREBUILD"]);
    assert_eq!(h.since_command(), ["No dimensions found in loose pieces (1 objects looked at)."]);
    assert!(h.eng.running().is_none());
    // what is on a layer that is off is not looked at
    let mut doc = Doc::new();
    hand_made(&mut doc, &[]);
    doc.change("off", |d| {
        d.add_layer(&json!({ "name": "0", "on": false }));
        Ok(())
    })
    .expect("layer 0 off");
    let mut h = H::with(doc);
    h.ty(&["DIMREBUILD"]);
    assert_eq!(h.since_command(), ["No dimensions found in loose pieces (0 objects looked at)."]);
}

/// A circle with its radius and its diameter, exploded on layer PDF-TEXT, and a linear dimension whose number was
/// given an R, exploded on `linear_layer` (the angles through `Math.cos` / `Math.sin`, as node made the same sheet).
fn radial_sheet(linear_layer: &str) -> Doc {
    let mut doc = Doc::new();
    doc.change("seed", |d| {
        let c = (40.0f64, 20.0f64);
        d.add(Entity::from_value(&json!({ "type": "circle", "layer": "0", "cx": c.0, "cy": c.1, "r": 15 })))?;
        for (kind, u) in [("radius", 0.5f64), ("diameter", 2.5f64)] {
            let dim = Entity::from_value(&json!({
                "type": "dim", "kind": kind, "layer": "PDF-TEXT", "color": null, "text": "", "c": { "x": c.0, "y": c.1 },
                "p1": { "x": c.0 + 15.0 * u.jcos(), "y": c.1 + 15.0 * u.jsin() }, "loc": { "x": c.0 + 30.0 * u.jcos(), "y": c.1 + 30.0 * u.jsin() }
            }));
            for mut e in explode_entity(&dim, None).expect("a dimension explodes") {
                e.id = None;
                d.add(e)?;
            }
        }
        let dim = Entity::from_value(&json!({
            "type": "dim", "kind": "linear", "layer": linear_layer, "color": null, "text": "",
            "p1": { "x": 0, "y": 100 }, "p2": { "x": 33.333, "y": 100 }, "loc": { "x": 15, "y": 112 }, "rot": 0
        }));
        for mut e in explode_entity(&dim, None).expect("a dimension explodes") {
            if let Geo::Text(t) = &mut e.geo {
                t.s = format!("R{}", t.s);
            }
            e.id = None;
            d.add(e)?;
        }
        Ok(())
    })
    .expect("seeded");
    doc
}

/// A sheet with a circle: its radius and diameter come back, and a linear one whose number has an R keeps the number
/// as typed. The new dimensions take the current layer, colour, linetype and lineweight (node, as above).
#[test]
fn dimrebuild_makes_radius_and_diameter_and_takes_the_current_properties() {
    let mut doc = radial_sheet("A-FILL");
    doc.add_layer(&json!({ "name": "NOTES" }));
    doc.current.layer = "NOTES".into();
    doc.current.color = cc_cad::Color::Num(1.0);
    doc.current.linetype = Some("DASHED".into());
    doc.current.lineweight = Some(0.5);
    let mut h = H::with(doc);
    h.ty(&["DIMREBUILD"]);
    assert_eq!(
        h.since_command(),
        [
            "3 found (1 linear, 1 radius, 1 diameter), 0 doubtful.",
            "  1. Linear \u{b7} R33.33 \u{b7} measured 33.333",
            "  2. Diameter \u{b7} \u{2300}30 \u{b7} measured 30",
            "  3. Radius \u{b7} R15 \u{b7} measured 15"
        ]
    );
    h.ty(&["A"]);
    assert_eq!(h.last(), "3 dimensions made. 18 loose pieces deleted.");
    let own = json!({ "layer": "NOTES", "color": 1, "lt": "DASHED", "lw": 0.5, "st": default_st() });
    let with = |v: Value| {
        let mut o = own.as_object().cloned().expect("an object");
        o.extend(v.as_object().cloned().expect("an object"));
        Value::Object(o)
    };
    assert_eq!(
        dim_values(&h),
        vec![
            with(json!({ "type": "dim", "id": 20, "kind": "linear", "text": "R33.33", "rot": 0,
                "p1": { "x": 4.0372971400462194e-17, "y": 100 }, "p2": { "x": 33.333, "y": 100 }, "loc": { "x": 16.6665, "y": 112 } })),
            with(json!({ "type": "dim", "id": 21, "kind": "diameter", "text": "", "c": { "x": 40, "y": 20 },
                "p1": { "x": 27.982845766795997, "y": 28.977082161559345 }, "loc": { "x": 15.965691533591992, "y": 37.95416432311869 } })),
            with(json!({ "type": "dim", "id": 22, "kind": "radius", "text": "", "c": { "x": 40, "y": 20 },
                "p1": { "x": 53.16373842835559, "y": 27.191383079063044 }, "loc": { "x": 66.32747685671119, "y": 34.38276615812609 } })),
        ]
    );
    assert_eq!(h.dims().iter().map(dim_text).collect::<Vec<_>>(), ["R33.33", "\u{2300}30", "R15"]);
    assert_eq!(others(&h), [(1, "circle".to_string(), "0".to_string())], "the circle is not a piece");
}

fn apply(h: &H, picked: &[usize], layer: Option<&str>, pieces: Pieces) -> (cc_cad_geom::dimrebuild::Found, Applied) {
    let found = scan_loose(&h.eng.doc(), None);
    let opts = Apply { layer: layer.map(str::to_string), scale: found.scale, pieces, suffix: "pieces".into() };
    let done = apply_rebuild(&mut h.eng.doc_mut(), &found, &picked.iter().copied().collect::<BTreeSet<_>>(), &opts).expect("applied");
    (found, done)
}
/// (id, kind, layer, text, what it reads) of each dimension.
fn dim_rows(h: &H) -> Vec<(u64, String, String, String, String)> {
    h.dims()
        .iter()
        .map(|d| {
            let v = d.to_value();
            let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
            (d.id.unwrap_or(0), s("kind"), s("layer"), s("text"), dim_text(d))
        })
        .collect()
}

/// `applyRebuild`, as the window will call it (the reference's checks in `dim-rebuild.mjs`, and node on the same
/// seeds): a ticked find with a wrong number keeps the number as its text; the pieces can move to a layer of their
/// own that is off, named after their layer; an unticked find keeps what it is made of, even what it shares with a
/// ticked one; Undo puts the pieces and the layers back.
#[test]
fn apply_rebuild_takes_the_ticked_finds_and_moves_or_deletes_their_pieces() {
    let h = seeded(1.0, true);
    let (found, done) = apply(&h, &[0, 1, 2], None, Pieces::Delete);
    assert_eq!(found.finds.iter().position(|f| f.doubt.is_some()), Some(1), "one wrong number of three");
    assert_eq!(done, Applied { made: vec![19, 20, 21], locked: 0, removed: 18, moved: 0 });
    let row = |id: u64, text: &str, reads: &str| (id, "linear".to_string(), "0".to_string(), text.to_string(), reads.to_string());
    assert_eq!(dim_rows(&h), [row(19, "", "80"), row(20, "999", "999"), row(21, "", "100")], "ticked, the wrong one keeps 999 as its text");
    assert_eq!(h.all().len(), 3);

    let h = seeded(10.0, false);
    let (found, done) = apply(&h, &[0, 1, 2], None, Pieces::Move);
    assert_eq!(found.scale, Some(10.0));
    assert_eq!(done, Applied { made: vec![19, 20, 21], locked: 0, removed: 0, moved: 18 });
    assert_eq!(dim_rows(&h), [row(19, "", "800"), row(20, "", "600"), row(21, "", "1000")]);
    assert_eq!(layers(&h), [("0".to_string(), true), ("0 pieces".to_string(), false)], "the pieces are on a layer of their own, off");
    assert!(others(&h).iter().all(|o| o.2 == "0 pieces") && others(&h).len() == 18);
    assert_eq!(scan_loose(&h.eng.doc(), None).finds.len(), 0, "a second run finds nothing");
    h.eng.doc_mut().undo();
    assert_eq!(layers(&h), [("0".to_string(), true)]);
    assert!(h.all().iter().all(|e| e.layer.as_deref() == Some("0")) && h.all().len() == 18, "Undo puts the pieces and the layers back");

    // the linear one and the radius ticked, the diameter not: the centre cross both circles' dimensions share stays
    let h = H::with(radial_sheet("A-fill"));
    let found = scan_loose(&h.eng.doc(), None);
    assert_eq!(
        found.finds.iter().map(|f| (f.text.as_str(), pieces_layer(f, "pieces"), keeps_text(f, 1.0))).collect::<Vec<_>>(),
        [
            ("R33.33", "A pieces".to_string(), true),
            ("\u{2300}30", "PDF pieces".to_string(), false),
            ("R15", "PDF pieces".to_string(), false)
        ]
    );
    let (_, done) = apply(&h, &[0, 2], Some("DIMS"), Pieces::Move);
    assert_eq!(done, Applied { made: vec![20, 21], locked: 0, removed: 0, moved: 10 });
    let on = |l: &str| (l.to_string(), true);
    assert_eq!(
        layers(&h),
        [on("0"), on("PDF-TEXT"), on("A-fill"), on("DIMS"), ("A pieces".to_string(), false), ("PDF pieces".to_string(), false)]
    );
    assert_eq!(
        dim_rows(&h),
        [
            (20, "linear".to_string(), "DIMS".to_string(), "R33.33".to_string(), "R33.33".to_string()),
            (21, "radius".to_string(), "DIMS".to_string(), String::new(), "R15".to_string())
        ]
    );
    let lay = |ids: std::ops::RangeInclusive<u64>, l: &str| ids.map(|i| (i, l.to_string())).collect::<Vec<_>>();
    let mut want = vec![(1, "0".to_string())];
    want.extend(lay(2..=3, "PDF-TEXT"));
    want.extend(lay(4..=7, "PDF pieces"));
    want.extend(lay(8..=13, "PDF-TEXT"));
    want.extend(lay(14..=19, "A pieces"));
    assert_eq!(others(&h).into_iter().map(|o| (o.0, o.2)).collect::<Vec<_>>(), want);
    assert_eq!(scan_loose(&h.eng.doc(), None).finds.iter().map(|f| f.text.clone()).collect::<Vec<_>>(), ["\u{2300}30"]);
    h.eng.doc_mut().undo();
    // the layer made for the new dimensions is not part of the step, as in the reference
    assert_eq!(layers(&h), [on("0"), on("PDF-TEXT"), on("A-fill"), on("DIMS")]);
    assert_eq!((h.dims().len(), h.all().len()), (0, 19));

    // a second number by the same line, not ticked, keeps just itself
    let mut doc = Doc::new();
    hand_made(
        &mut doc,
        &[json!({ "type": "text", "layer": "0", "s": "7", "x": 20.4, "y": 2.6, "h": 2.5, "rot": 0, "ha": "center", "va": "middle" })],
    );
    let h = H::with(doc);
    let (found, done) = apply(&h, &[0], None, Pieces::Delete);
    assert_eq!(
        found.finds.iter().map(|f| (f.text.as_str(), f.pieces.clone())).collect::<Vec<_>>(),
        [("40", [4, 1, 2, 3].map(Some).to_vec()), ("7", [5, 1, 2, 3].map(Some).to_vec())]
    );
    assert_eq!(done, Applied { made: vec![6], locked: 0, removed: 4, moved: 0 });
    assert_eq!((dim_rows(&h).len(), other_ids(&h)), (1, vec![5]));
}
