//! The drawing tools CadCraft 0.14.0 added (forward-port slice T1), driven end to end through the command line with a
//! stub host: READYOUTLINE / -READYOUTLINE.
//!
//! The reference's own tests (`tests/bin/test-cadcraft*.mjs`) have no case for these commands, so the expected lines
//! and objects here come from running the reference itself under Node: its `Engine` over its `Doc` with the stub host
//! of `test-cadcraft.mjs` (`harness()`), the same lines typed, the printed lines and the drawing read back. Where a
//! value was worked out another way the test says so.
//!
//! The catalog is the real files, laid over each other as the app lays them: the 0.5 words, then 0.12.1's, then
//! 0.14.0's.

#![recursion_limit = "1024"]

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::{Color, Entity, Geo};
use cc_cad_geom::geom::Bounds;
use cc_cad_geom::pick::{dist_to_entity, in_window};
use cc_engine::{Engine, Host, Lang};
use cc_geom::P2;
use serde_json::{Value, json};

#[derive(Default)]
struct Log {
    printed: Vec<String>,
    last_prompt: String,
    cursor: Option<P2>,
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
        self.0.borrow().cursor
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

/// The app's English catalog: `en.json` (0.5), then the words 0.12.1 added, then the words 0.14.0 added.
fn lang() -> Lang {
    let mut all = serde_json::Map::new();
    for text in [
        include_str!("../../../assets/lang/cadcraft/en.json"),
        include_str!("../../../assets/lang/cadcraft/0.12.1/en.json"),
        include_str!("../../../assets/lang/cadcraft/0.14.0/en.json"),
    ] {
        let v: Value = serde_json::from_str(text).expect("a catalog file is JSON");
        for (k, t) in v.as_object().expect("a catalog is an object") {
            all.insert(k.clone(), t.clone());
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
        let log = Rc::new(RefCell::new(Log { cursor: Some(P2::new(0.0, 0.0)), ..Log::default() }));
        let eng = Engine::new(doc, Box::new(Stub(Rc::clone(&log))), lang());
        H { eng, log }
    }
    fn ty(&mut self, lines: &[&str]) {
        for l in lines {
            self.eng.text(l);
        }
    }
    #[allow(dead_code)]
    fn click(&mut self, x: f64, y: f64) -> bool {
        self.eng.click(P2::new(x, y), None, P2::new(x, y))
    }
    fn count(&self) -> usize {
        self.eng.doc().count()
    }
    fn all(&self) -> Vec<Entity> {
        self.eng.doc().all()
    }
    fn printed(&self) -> Vec<String> {
        self.log.borrow().printed.clone()
    }
    #[allow(dead_code)]
    fn said(&self, s: &str) -> bool {
        self.log.borrow().printed.iter().any(|p| p == s)
    }
    fn last(&self) -> String {
        self.log.borrow().printed.last().cloned().unwrap_or_default()
    }
    fn prompt(&self) -> String {
        self.log.borrow().last_prompt.clone()
    }
    #[allow(dead_code)]
    fn sel(&self) -> Vec<u64> {
        self.log.borrow().selection.clone()
    }
    #[allow(dead_code)]
    fn set_sel(&self, ids: &[u64]) {
        self.log.borrow_mut().selection = ids.to_vec();
    }
    fn undo_depth(&self) -> usize {
        self.eng.doc().undo_stack.len()
    }
    fn running(&self) -> bool {
        self.eng.running().is_some()
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9
}

/// A polyline's points as (x, y, bulge), and whether it is closed.
fn poly(e: &Entity) -> (Vec<(f64, f64, f64)>, bool) {
    match &e.geo {
        Geo::Poly(p) => (p.pts.iter().map(|v| (v.x, v.y, v.bulge())).collect(), p.is_closed()),
        other => panic!("not a polyline: {other:?}"),
    }
}

fn same_pts(got: &[(f64, f64, f64)], want: &[(f64, f64, f64)]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert!(near(g.0, w.0) && near(g.1, w.1) && near(g.2, w.2), "point {i}: {g:?} is not {w:?}");
    }
}

// ---------------------------------------------------------------------------------------------------------------
// READYOUTLINE (FP14.10)

/// -READYOUTLINE asks the shape, each size and the corner radius with the reference's words and defaults, then the
/// point; the outline is one closed polyline with exact arcs, made in one undo step.
#[test]
fn readyoutline_draws_a_rounded_star_from_typed_sizes() {
    let mut h = H::new();
    h.ty(&["-READYOUTLINE"]);
    assert_eq!(
        h.prompt(),
        "Shape: Star, Heart, Arrow, Gear, Slot, Cross, Ring or Tag [Star/Heart/Arrow/Gear outline/Slot/Cross/Ring/Tag with hole] <STAR>:"
    );
    h.ty(&["star"]);
    assert_eq!(h.prompt(), "Points <5>:");
    h.ty(&[""]);
    assert_eq!(h.prompt(), "Outer diameter <60>:");
    h.ty(&["60"]);
    assert_eq!(h.prompt(), "Inner diameter <24>:");
    h.ty(&["24"]);
    assert_eq!(h.prompt(), "Corner radius (0 for sharp corners) <0>:");
    h.ty(&["2"]);
    assert_eq!(h.prompt(), "Specify where the outline goes (its center):");
    assert_eq!(h.count(), 0, "nothing is drawn before the point");
    h.ty(&["100,50"]);
    assert!(!h.running());
    assert_eq!(h.printed(), ["Command: -READYOUTLINE", "Drew a star: 57.06339 by 54.27051."]);
    let all = h.all();
    assert_eq!(all.len(), 1);
    let e = &all[0];
    assert_eq!((e.layer.as_deref(), e.color.clone()), (Some("0"), Some(Color::Null)));
    let (pts, closed) = poly(e);
    assert!(closed);
    same_pts(
        &pts,
        &[
            (101.88912623313313, 74.56522540630355, 0.7110907624259759),
            (98.11087376686687, 74.56522540630355, 0.0),
            (93.40352108801405, 61.02277371943663, -0.31369309411777757),
            (91.55514331332246, 59.67984865830328, 0.0),
            (77.2208544136334, 59.3877379353244, 0.7110907624259759),
            (76.05331019251807, 55.79440630707364, 0.0),
            (87.47829513964321, 47.13260015060766, -0.31369309411777757),
            (88.1843126255255, 44.95970175734987, 0.0),
            (84.03258755981017, 31.236715715203683, 0.7110907624259759),
            (87.08925801405861, 29.015914636094717, 0.0),
            (98.8576397111907, 37.20507571430257, -0.3136930941177776),
            (101.14236028880929, 37.20507571430257, 0.0),
            (112.91074198594137, 29.015914636094713, 0.7110907624259759),
            (115.96741244018983, 31.23671571520368, 0.0),
            (111.8156873744745, 44.95970175734986, -0.31369309411777757),
            (112.52170486035679, 47.13260015060765, 0.0),
            (123.94668980748193, 55.794406307073636, 0.7110907624259759),
            (122.7791455863666, 59.387737935324395, 0.0),
            (108.44485668667755, 59.67984865830327, -0.3136930941177775),
            (106.59647891198597, 61.02277371943662, 0.0),
        ],
    );
    assert_eq!(h.undo_depth(), 1, "one undo step");
    h.ty(&["U"]);
    assert_eq!(h.count(), 0);
}

/// The sizes and the radius of each shape are remembered for the window; READYOUTLINE and its alias ROL ask the same
/// questions; a radius that does not fit is refused with the largest that does, and nothing is drawn.
#[test]
fn readyoutline_remembers_the_last_sizes_and_refuses_a_radius_that_does_not_fit() {
    let mut h = H::new();
    h.ty(&["-READYOUTLINE", "star", "", "60", "24", "2", "100,50"]);
    assert_eq!(h.count(), 1);
    h.ty(&["ROL"]);
    assert!(h.prompt().ends_with("<STAR>:"), "{}", h.prompt());
    h.ty(&[""]);
    assert_eq!(h.prompt(), "Points <5>:");
    h.ty(&["6"]);
    assert_eq!(h.prompt(), "Outer diameter <60>:");
    h.ty(&["", ""]);
    assert_eq!(h.prompt(), "Corner radius (0 for sharp corners) <2>:", "the radius typed last time is the default");
    h.ty(&["50"]);
    assert_eq!(
        h.printed(),
        [
            "Command: -READYOUTLINE",
            "Drew a star: 57.06339 by 54.27051.",
            "Command: READYOUTLINE",
            "A corner radius of 50 is too large for this shape. The largest that fits is 4.8821.",
        ]
    );
    assert!(!h.running());
    assert_eq!(h.count(), 1, "a refused shape draws nothing");
    // a refused shape is not remembered: the star still has 5 points
    h.ty(&["READYOUTLINE", ""]);
    assert_eq!(h.prompt(), "Points <5>:");
    h.eng.escape();
    // the shape drawn last is the default the next time
    h.ty(&["-READYOUTLINE", "ring", "60", "40", "10,10"]);
    h.ty(&["-READYOUTLINE"]);
    assert!(h.prompt().ends_with("<RING>:"), "{}", h.prompt());
    h.eng.escape();
}

/// A ring and a tag with a hole are two closed polylines; a slot and a ring have no corners, so no radius is asked.
#[test]
fn readyoutline_draws_a_ring_and_a_tag_with_its_hole() {
    let mut h = H::new();
    h.ty(&["-READYOUTLINE", "ring", "60", "40"]);
    assert_eq!(h.prompt(), "Specify where the outline goes (its center):", "no corner radius for a ring");
    h.ty(&["10,10"]);
    assert_eq!(h.last(), "Drew a ring: 60 by 60.");
    let all = h.all();
    assert_eq!(all.len(), 2);
    let (outer, c0) = poly(&all[0]);
    let (inner, c1) = poly(&all[1]);
    assert!(c0 && c1);
    same_pts(&outer, &[(40.0, 10.0, 1.0), (-20.0, 10.0, 1.0)]);
    same_pts(&inner, &[(30.0, 10.0, 1.0), (-10.0, 10.0, 1.0)]);
    assert_eq!(h.undo_depth(), 1, "both loops in one undo step");
    // a tag from its starting sizes, corners rounded to 1
    h.ty(&["-READYOUTLINE", "tag", "", "", "", "", ""]);
    assert_eq!(h.prompt(), "Corner radius (0 for sharp corners) <0>:");
    h.ty(&["1", "0,0"]);
    assert_eq!(h.last(), "Drew a tag with hole: 80 by 40.");
    let all = h.all();
    assert_eq!(all.len(), 4);
    let (tag, _) = poly(&all[2]);
    let (hole, _) = poly(&all[3]);
    assert_eq!((tag.len(), hole.len()), (12, 2));
    same_pts(&hole, &[(-22.0, 0.0, 1.0), (-30.0, 0.0, 1.0)]);
}

/// The reference's refusals, word for word; and a negative radius is not taken (the radius stays what it was).
#[test]
fn readyoutline_refuses_sizes_that_make_no_shape() {
    let mut h = H::new();
    h.ty(&["-READYOUTLINE", "slot", "20", "20"]);
    assert!(!h.running());
    assert_eq!(h.last(), "The slot must be longer than it is wide.");
    h.ty(&["-READYOUTLINE", "gear", "2.5", "", "", ""]);
    assert_eq!(h.last(), "A whole number of teeth from 3 to 200 is needed.");
    h.ty(&["-READYOUTLINE", "heart", "", "", "99"]);
    assert_eq!(h.last(), "A corner radius of 99 is too large for this shape. The largest that fits is 15.");
    h.ty(&["-READYOUTLINE", "arrow", "100", "50", "100", "20", "0"]);
    assert_eq!(h.last(), "The head must be shorter than the arrow.");
    h.ty(&["-READYOUTLINE", "cross", "-5", "20", "0"]);
    assert_eq!(h.last(), "Every size must be a number above zero.");
    assert_eq!(h.count(), 0);
    h.ty(&["-READYOUTLINE", "HEART", "", "", "-3"]);
    assert_eq!(h.prompt(), "Specify where the outline goes (its center):");
    h.ty(&["5,5"]);
    assert_eq!(h.last(), "Drew a heart: 60 by 54.");
    assert_eq!(h.count(), 1);
    // Enter at the point ends the command with nothing drawn
    h.ty(&["-READYOUTLINE", "slot", "60", "20", ""]);
    assert!(!h.running());
    assert_eq!(h.count(), 1);
}

/// In a drawing in inches the starting sizes are the millimeter ones converted, and the outline goes on the current
/// layer in the current color.
#[test]
fn readyoutline_starts_from_sizes_in_the_drawings_units_on_the_current_layer() {
    let mut h = H::load(json!({ "layers": [{ "name": "0" }, { "name": "CUT", "color": 1 }], "meta": { "units": "inches" } }));
    {
        let mut d = h.eng.doc_mut();
        d.current.layer = "CUT".into();
        d.current.color = Color::Num(3.0);
    }
    h.ty(&["-READYOUTLINE", "cross"]);
    assert_eq!(h.prompt(), "Overall size <2.3622>:");
    h.ty(&["", "", ""]);
    assert_eq!(h.prompt(), "Specify where the outline goes (its center):");
    h.ty(&["1,1"]);
    assert_eq!(h.last(), "Drew a cross: 2.3622 by 2.3622.");
    let all = h.all();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].layer.as_deref(), all[0].color.clone()), (Some("CUT"), Some(Color::Num(3.0))));
    let (pts, closed) = poly(&all[0]);
    assert!(closed);
    same_pts(
        &pts,
        &[
            (1.3937, -0.18110000000000004, 0.0),
            (1.3937, 0.6063000000000001, 0.0),
            (2.1811, 0.6063000000000001, 0.0),
            (2.1811, 1.3937, 0.0),
            (1.3937, 1.3937, 0.0),
            (1.3937, 2.1811, 0.0),
            (0.6063000000000001, 2.1811, 0.0),
            (0.6063000000000001, 1.3937, 0.0),
            (-0.18110000000000004, 1.3937, 0.0),
            (-0.18110000000000004, 0.6063000000000001, 0.0),
            (0.6063000000000001, 0.6063000000000001, 0.0),
            (0.6063000000000001, -0.18110000000000004, 0.0),
        ],
    );
}
