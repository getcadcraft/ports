//! The 0.14.0 forward-port, slice T5 (layouts, viewports and wipeouts), driven end to end as the reference's own
//! tests drive it: a stub host, typed lines and clicks. The words are the real catalog files, merged in the order the
//! window lays them (0.5's `en.json`, then `0.12.1/en.json`, then `0.14.0/en.json`).
//!
//! Where the expected lines and objects come from is said at each test: the reference's tests
//! (`tests/bin/test-cadcraft.mjs`, `tests/tools/cadcraft-test/vphide.mjs`, `test-vplayer-ovr.mjs`) or the 0.14.0
//! module run under node with the same input.

#![recursion_limit = "1024"]

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::entity::{Entity, Geo};
use cc_cad::{Doc, SpaceId};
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
    /// the rubber band handed over last
    preview: Vec<Entity>,
    /// the window works on the model through viewports (`host.enterViewport`)
    viewports: bool,
    entered: Option<(SpaceId, u64)>,
    /// `enterViewport` / `leaveViewport` calls, in order
    calls: Vec<String>,
    now: Option<f64>,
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
    fn preview(&mut self, ents: Vec<Entity>) {
        self.0.borrow_mut().preview = ents;
    }
    fn zoom_extents(&mut self) {}
    fn zoom_window(&mut self, _a: P2, _b: P2, _exact: bool) {}
    fn now_ms(&self) -> Option<f64> {
        self.0.borrow().now
    }
    fn has_viewports(&self) -> bool {
        self.0.borrow().viewports
    }
    fn viewport_entered(&self) -> Option<(SpaceId, u64)> {
        self.0.borrow().entered
    }
    fn viewport_at(&self, doc: &Doc, p: P2) -> Option<u64> {
        doc.entities()
            .find(|e| match &e.geo {
                Geo::Viewport(v) => (p.x - v.x).abs() <= v.w / 2.0 && (p.y - v.y).abs() <= v.h / 2.0,
                _ => false,
            })
            .and_then(|e| e.id)
    }
    fn enter_viewport(&mut self, space: SpaceId, id: u64) {
        let mut l = self.0.borrow_mut();
        l.entered = Some((space, id));
        l.calls.push(format!("enter {id}"));
    }
    fn leave_viewport(&mut self) {
        let mut l = self.0.borrow_mut();
        l.entered = None;
        l.calls.push("leave".into());
    }
    /// view.js `pickHidden`: the nearest object the entered viewport hides, within the pick distance.
    fn pick_hidden_at(&self, doc: &Doc, p: P2) -> Option<u64> {
        let (space, id) = self.0.borrow().entered?;
        let hid = cc_cad::vphide::hidden_set(doc.space_map(space)?.get(&id)?)?;
        let mut best = None;
        let mut bd = 0.5;
        for e in doc.entities() {
            if !e.extra.get("key").and_then(Value::as_str).is_some_and(|k| hid.contains(k)) {
                continue;
            }
            let d = dist_to_entity(e, p, Some(&doc.blocks));
            if d <= bd {
                bd = d;
                best = e.id;
            }
        }
        best
    }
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
        let log = Rc::new(RefCell::new(Log { cursor: Some(P2::new(0.0, 0.0)), ..Log::default() }));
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
    fn count(&self) -> usize {
        self.eng.doc().count()
    }
    fn all(&self) -> Vec<Value> {
        self.eng.doc().all().iter().map(Entity::to_value).collect()
    }
    fn printed(&self) -> Vec<String> {
        self.log.borrow().printed.clone()
    }
    fn said(&self, s: &str) -> bool {
        self.log.borrow().printed.iter().any(|p| p == s)
    }
    /// The last line printed.
    fn last(&self) -> String {
        self.log.borrow().printed.last().cloned().unwrap_or_default()
    }
    fn prompt(&self) -> String {
        self.log.borrow().last_prompt.clone()
    }
    fn undo_depth(&self) -> usize {
        self.eng.doc().undo_stack.len()
    }
    fn undo_labels(&self) -> Vec<String> {
        self.eng.doc().undo_stack.iter().map(|s| s.label.clone()).collect()
    }
    fn meta(&self, k: &str) -> Option<Value> {
        self.eng.doc().meta.get(k).cloned()
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12
}

// ---------------------------------------------------------------------------------------------------- WIPEOUT

/// WIPEOUT by corners. Expected values: 0.14.0's `wipeout-cmd.js` run under node with the reference's stub host and
/// these typed lines (prompts, the object made, the history lines, one undo step called WIPEOUT).
#[test]
fn wipeout_by_corners_makes_a_closed_polyline_marked_wipeout() {
    let mut h = H::new();
    h.ty(&["WIPEOUT"]);
    assert_eq!(h.prompt(), "First corner of the wipeout [Polyline/Frames]:");
    h.ty(&["0,0"]);
    assert_eq!(h.prompt(), "Next corner (Enter to finish):");
    // the same point twice is one corner
    h.ty(&["10,0", "10,0", "10,5", "0,5", ""]);
    assert_eq!(
        h.all(),
        vec![json!({"type": "poly", "id": 1, "layer": "0", "color": null, "closed": true, "wipeout": true,
            "pts": [{"x": 0, "y": 0, "b": 0}, {"x": 10, "y": 0, "b": 0}, {"x": 10, "y": 5, "b": 0}, {"x": 0, "y": 5, "b": 0}]})]
    );
    assert_eq!(h.printed(), ["Command: WIPEOUT", "Wipeout made with 4 corners."]);
    assert_eq!(h.undo_labels(), ["WIPEOUT"]);
    assert!(h.eng.running().is_none());
    h.eng.doc_mut().undo();
    assert_eq!(h.count(), 0, "undo takes the wipeout back");
}

/// Fewer than three corners is refused with the reference's line, Enter at the first corner ends the command, and the
/// alias is WIPE (node, as above).
#[test]
fn wipeout_needs_three_corners() {
    let mut h = H::new();
    h.ty(&["WIPE", "0,0", "5,5", ""]);
    assert_eq!(h.printed(), ["Command: WIPEOUT", "A wipeout needs at least three corners."]);
    assert_eq!((h.count(), h.undo_depth()), (0, 0));
    h.ty(&["WIPEOUT", ""]);
    assert_eq!(h.last(), "*Cancel*");
    assert!(h.eng.running().is_none());
}

/// The corners can be clicked; the rubber band is the outline so far to the cursor, closed once it has two corners;
/// the new object takes the current colour, linetype and lineweight (node, as above).
#[test]
fn wipeout_previews_its_outline_and_takes_the_current_properties() {
    let mut h = H::new();
    {
        let mut d = h.eng.doc_mut();
        d.current.color = cc_cad::Color::Num(1.0);
        d.current.linetype = Some("DASHED".into());
        d.current.lineweight = Some(0.5);
    }
    h.ty(&["WIPEOUT"]);
    h.log.borrow_mut().cursor = Some(P2::new(3.0, 3.0));
    for (x, y) in [(0.0, 0.0), (0.0, 0.0), (6.0, 0.0), (6.0, 6.0)] {
        h.click(x, y);
    }
    let band: Vec<Value> = h.eng.preview(P2::new(3.0, 3.0)).iter().map(Entity::to_value).collect();
    assert_eq!(
        band,
        vec![json!({"type": "poly", "closed": true,
            "pts": [{"x": 0, "y": 0, "b": 0}, {"x": 6, "y": 0, "b": 0}, {"x": 6, "y": 6, "b": 0}, {"x": 3, "y": 3, "b": 0}]})]
    );
    h.ty(&[""]);
    assert_eq!(
        h.all(),
        vec![json!({"type": "poly", "id": 1, "layer": "0", "color": 1, "closed": true,
            "pts": [{"x": 0, "y": 0, "b": 0}, {"x": 6, "y": 0, "b": 0}, {"x": 6, "y": 6, "b": 0}],
            "lt": "DASHED", "lw": 0.5, "wipeout": true})]
    );
    assert!(h.said("Wipeout made with 3 corners."), "{:?}", h.printed());
}

/// WIPEOUT Frames: the drawing's setting, one undo step, Enter keeps it, and the default is stored as null (node, as
/// above: the prompt lines, the history lines and `meta.wipeframe` after each answer).
#[test]
fn wipeout_frames_sets_the_drawings_frame_setting() {
    let mut h = H::new();
    h.ty(&["WIPEOUT", "F"]);
    assert_eq!(h.prompt(), "Frames (Shown and plotted) [Shown and plotted (P)/Shown only/Hidden] <P>:");
    h.ty(&["H"]);
    assert_eq!(h.printed(), ["Command: WIPEOUT", "Wipeout frames: Hidden. Saved with the drawing."]);
    assert_eq!((h.meta("wipeframe"), h.undo_labels()), (Some(json!(0)), vec!["WIPEOUT".to_string()]));
    assert!(h.eng.running().is_none());
    // Enter keeps what it is, and says so; no undo step
    h.ty(&["WIPEOUT", "F"]);
    assert_eq!(h.prompt(), "Frames (Hidden) [Shown and plotted (P)/Shown only/Hidden] <H>:");
    h.ty(&[""]);
    assert_eq!(h.last(), "Wipeout frames are already: Hidden.");
    assert_eq!(h.undo_depth(), 1);
    // the options by their words
    h.ty(&["WIPEOUT", "Frames", "S"]);
    assert_eq!(h.last(), "Wipeout frames: Shown only. Saved with the drawing.");
    assert_eq!((h.meta("wipeframe"), h.undo_depth()), (Some(json!(2)), 2));
    h.ty(&["WIPEOUT", "F", "P"]);
    assert_eq!(h.last(), "Wipeout frames: Shown and plotted. Saved with the drawing.");
    assert_eq!((h.meta("wipeframe"), h.undo_depth()), (Some(Value::Null), 3));
    h.ty(&["WIPEOUT", "F", "Shown only"]);
    assert_eq!(h.meta("wipeframe"), Some(json!(2)));
    // undo brings the setting back
    h.eng.doc_mut().undo();
    assert_eq!(h.meta("wipeframe"), Some(Value::Null));
    // an answer that is no option asks again
    h.ty(&["WIPEOUT", "F", "zz"]);
    assert!(h.said("Invalid option keyword."), "{:?}", h.printed());
    assert_eq!(h.eng.running(), Some("WIPEOUT"));
    h.eng.escape();
}

fn polylines() -> Value {
    json!({
        "layers": [{"name": "0"}, {"name": "A", "color": 3}, {"name": "LOCK", "locked": true}],
        "entities": [
            // closed, with an arc side
            {"type": "poly", "layer": "A", "color": 5, "closed": true, "lt": "DASHED",
             "pts": [{"x": 0, "y": 0, "b": 0}, {"x": 10, "y": 0, "b": 1}, {"x": 10, "y": 10, "b": 0}, {"x": 0, "y": 10, "b": 0}]},
            // open
            {"type": "poly", "layer": "A", "closed": false, "pts": [{"x": 20, "y": 0}, {"x": 30, "y": 0}, {"x": 30, "y": 10}]},
            // open, ending where it starts
            {"type": "poly", "layer": "0", "closed": false, "pts": [{"x": 40, "y": 0}, {"x": 50, "y": 0}, {"x": 50, "y": 10}, {"x": 40, "y": 0}]},
            {"type": "line", "layer": "0", "x1": 60, "y1": 0, "x2": 70, "y2": 0},
            {"type": "poly", "layer": "LOCK", "closed": true, "pts": [{"x": 80, "y": 0}, {"x": 90, "y": 0}, {"x": 90, "y": 10}]},
            // two corners only
            {"type": "poly", "layer": "0", "closed": true, "pts": [{"x": 100, "y": 0}, {"x": 110, "y": 0}]}
        ]
    })
}

/// WIPEOUT Polyline: what is not a closed polyline is refused and asked again; a closed one becomes a wipeout on its
/// layer and in its colour (not its linetype), its arc in short straight sides, and is erased or kept: one undo step
/// (node, as above, on the same six objects).
#[test]
fn wipeout_from_a_closed_polyline() {
    let refused = "That is not a closed polyline. Pick a closed polyline, or press Escape.";
    let mut h = H::load(polylines());
    h.ty(&["WIPEOUT", "P"]);
    assert_eq!(h.prompt(), "Select a closed polyline:");
    // a line, an open polyline, one on a locked layer, one with two corners
    for x in [65.0, 25.0, 85.0, 105.0] {
        let before = h.printed().len();
        h.click(x, 0.0);
        assert_eq!(h.printed().len(), before + 1, "one line for the object at {x}");
        assert_eq!(h.last(), refused, "the object at {x}");
        assert_eq!(h.prompt(), "Select a closed polyline:");
    }
    h.click(5.0, 0.0);
    assert_eq!(h.prompt(), "Erase the polyline? [Yes/No] <Y>:");
    h.ty(&[""]);
    assert_eq!(h.last(), "Wipeout made with 27 corners.");
    assert_eq!((h.count(), h.undo_labels()), (6, vec!["WIPEOUT".to_string()]));
    assert!(h.eng.running().is_none());
    let all = h.all();
    let w = all.iter().find(|e| e["wipeout"] == json!(true)).expect("the wipeout");
    assert_eq!(
        (w["id"].clone(), w["layer"].clone(), w["color"].clone(), w["closed"].clone()),
        (json!(7), json!("A"), json!(5), json!(true))
    );
    assert!(w.get("lt").is_none(), "the polyline's linetype is not carried over: {w}");
    let pts = w["pts"].as_array().expect("corners");
    assert_eq!(pts.len(), 27);
    assert!(pts.iter().all(|p| p["b"] == json!(0)), "straight sides only");
    assert_eq!((pts[0]["x"].as_f64(), pts[1]["x"].as_f64()), (Some(0.0), Some(10.0)));
    let (x, y) = (pts[2]["x"].as_f64().expect("x"), pts[2]["y"].as_f64().expect("y"));
    assert!(close(x, 10.652_630_961_100_26) && close(y, 0.042_775_693_130_947_98), "{x} {y}");
    assert!(!all.iter().any(|e| e["id"] == json!(1)), "the polyline is erased");
    // one undo step takes the wipeout away and brings the polyline back
    // (which objects, not their order: this tree puts an erased object back last, the reference where it sat)
    h.eng.doc_mut().undo();
    let mut back: Vec<u64> = h.all().iter().filter_map(|e| e["id"].as_u64()).collect();
    back.sort_unstable();
    assert_eq!(back, [1, 2, 3, 4, 5, 6]);

    // No keeps the polyline
    h.ty(&["WIPEOUT", "P"]);
    h.click(5.0, 0.0);
    h.ty(&["N"]);
    assert_eq!(h.last(), "Wipeout made with 27 corners.");
    assert_eq!(h.count(), 7);
    let kept = h.all();
    let made = kept.last().expect("the new one");
    assert_eq!(
        (made["id"].clone(), made["wipeout"].clone(), made["layer"].clone(), made["color"].clone()),
        (json!(8), json!(true), json!("A"), json!(5))
    );
    assert!(kept.iter().any(|e| e["id"] == json!(1)));

    // an open polyline that ends where it starts: its last point is not a corner twice
    h.ty(&["WIPEOUT", "P"]);
    h.click(45.0, 0.0);
    h.ty(&["Y"]);
    assert_eq!(h.last(), "Wipeout made with 3 corners.");
    assert_eq!(
        h.all().last().cloned(),
        Some(json!({"type": "poly", "id": 9, "layer": "0", "color": null, "closed": true, "wipeout": true,
            "pts": [{"x": 40, "y": 0, "b": 0}, {"x": 50, "y": 0, "b": 0}, {"x": 50, "y": 10, "b": 0}]}))
    );
    // a wipeout is not turned into one again; Enter ends the command
    h.ty(&["WIPEOUT", "P"]);
    h.click(45.0, 0.0);
    assert_eq!(h.last(), refused);
    assert_eq!(h.eng.running(), Some("WIPEOUT"));
    h.ty(&[""]);
    assert_eq!(h.last(), "*Cancel*");
    assert!(h.eng.running().is_none());
}

/// The registry has the reference's names (`commandRegistry.add('WIPEOUT', ['WIPE'], …)`).
#[test]
fn wipeout_is_registered_with_its_alias() {
    assert_eq!(cc_engine::cmd::lookup("wipe").map(|c| c.name), Some("WIPEOUT"));
    let d = cc_engine::cmd::lookup("WIPEOUT").expect("WIPEOUT");
    assert!(!d.no_repeat && !d.keep_selection);
}

// ---------------------------------------------------------------------------------------------------- VPHIDE, VPSHOW

/// Four lines and one on a locked layer in the model (ids 1 to 5), and a sheet with one or two viewports (ids 6, 7):
/// the drawing the reference was run on.
fn sheet_with_viewports(two: bool) -> H {
    let mut vps = vec![json!({"type": "viewport", "layer": "0", "x": 100, "y": 150, "w": 150, "h": 150, "cx": 5, "cy": 2, "s": 5})];
    if two {
        vps.push(json!({"type": "viewport", "layer": "0", "x": 300, "y": 150, "w": 150, "h": 150, "cx": 5, "cy": 2, "s": 5}));
    }
    let mut ents: Vec<Value> = (0..4).map(|y| json!({"type": "line", "layer": "0", "x1": 0, "y1": y, "x2": 10, "y2": y})).collect();
    ents.push(json!({"type": "line", "layer": "LOCK", "x1": 0, "y1": 9, "x2": 10, "y2": 9}));
    let h = H::load(json!({
        "layers": [{"name": "0"}, {"name": "LOCK", "locked": true}],
        "entities": ents,
        "layouts": [{"name": "A-101", "paper": {"w": 420, "h": 297, "unit": "mm", "x0": 0, "y0": 0}, "entities": vps}]
    }));
    h.log.borrow_mut().viewports = true;
    h
}
impl H {
    fn sheet(&self) -> SpaceId {
        self.eng.doc().layouts.first().map(|l| l.space).expect("a sheet")
    }
    fn open_sheet(&self) {
        let s = self.sheet();
        self.eng.doc_mut().set_space_id(s);
    }
    /// The sheet's viewports, in order.
    fn vps(&self) -> Vec<Entity> {
        let d = self.eng.doc();
        d.space_entities(self.sheet()).filter(|e| matches!(e.geo, Geo::Viewport(_))).cloned().collect()
    }
    /// How many objects each viewport hides.
    fn hid(&self) -> Vec<usize> {
        self.vps().iter().map(cc_cad::vphide::hidden_count).collect()
    }
    fn calls(&self) -> Vec<String> {
        self.log.borrow().calls.clone()
    }
    /// PSPACE as the window does it: the host leaves the viewport and the sheet opens again.
    fn leave(&self) {
        self.log.borrow_mut().entered = None;
        self.open_sheet();
    }
    /// The model objects' keys (None: no key).
    fn keys(&self) -> Vec<Option<String>> {
        self.eng.doc().model().map(|e| e.extra.get("key").and_then(Value::as_str).map(str::to_string)).collect()
    }
}

/// VPHIDE from the sheet: it asks which viewport, enters it, hides what is picked in that viewport only, in one undo
/// step. Expected values: 0.14.0's `vphide-cmd.js` run under node on this drawing with these clicks and typed lines
/// (the reference's host leaves the drawing on the model when a viewport is entered, as the command does here).
#[test]
fn vphide_hides_picked_objects_in_one_viewport() {
    let mut h = sheet_with_viewports(true);
    assert_eq!(h.vps().iter().map(|v| v.id).collect::<Vec<_>>(), [Some(6), Some(7)]);
    // in the model, with no viewport entered: it says where it works
    h.ty(&["VPHIDE"]);
    assert_eq!(h.printed(), ["Command: VPHIDE", "Open a sheet first: Hide in viewport works on one viewport of a sheet."]);
    assert!(h.eng.running().is_none());
    h.open_sheet();
    h.ty(&["VPHIDE"]);
    assert_eq!(h.prompt(), "Click inside the viewport to work in:");
    h.click(0.0, 0.0);
    assert_eq!(h.last(), "That point is not inside a viewport.");
    assert_eq!(h.prompt(), "Click inside the viewport to work in:");
    h.click(100.0, 150.0);
    assert_eq!(h.calls(), ["enter 6"]);
    assert_eq!(h.prompt(), "Select objects to hide in this viewport:");
    assert!(h.eng.doc().in_model(), "the model is open through the viewport");
    h.click(5.0, 0.0);
    h.click(5.0, 2.0);
    h.ty(&[""]);
    assert_eq!(h.last(), "Hid 2 objects in this viewport (2 hidden here). The model and the other viewports still show them.");
    assert_eq!(h.hid(), [2, 0], "the list is on that viewport only");
    assert_eq!(h.undo_labels(), ["VPHIDE"], "one undo step");
    assert!(h.eng.running().is_none() && h.eng.doc().in_model() && h.log.borrow().selection.is_empty());
    // the two objects got keys of the reference's form in that step; the others have none
    let keys = h.keys();
    let is_new = |k: &Option<String>| k.as_ref().is_some_and(|k| k.len() == 11 && k.starts_with('n') && cc_cad::filekeys::valid_key(k));
    assert!(is_new(&keys[0]) && is_new(&keys[2]) && keys[0] != keys[2], "{keys:?}");
    assert_eq!((&keys[1], &keys[3], &keys[4]), (&None, &None, &None));
    assert_eq!(h.eng.doc().count(), 5, "the model still holds every object");
    // and the sheet plots that way: the first viewport draws three of the five lines, the second all of them (the
    // reference's own check, `vphide.mjs` "plot: viewport A draws 2 lines, B draws 4", on its four lines)
    {
        let d = h.eng.doc();
        let sheet = cc_io_cad::plot::layout_sheet(&d, d.layouts.first().expect("the sheet"));
        let list = cc_io_cad::plot::display_list(&d, &sheet, false);
        let lines: Vec<usize> = list.views.iter().take(2).map(|v| v.strokes.iter().map(|s| s.prims.len()).sum()).collect();
        assert_eq!(lines, [3, 5]);
    }

    // what is hidden there already: it says so, and nothing changes
    h.ty(&["VPHIDE"]);
    h.click(5.0, 0.0);
    h.ty(&[""]);
    assert_eq!(h.last(), "Those objects are already hidden in this viewport.");
    assert_eq!((h.hid(), h.undo_depth()), (vec![2, 0], 1));
    // nothing picked: nothing said
    let n = h.printed().len();
    h.ty(&["VPHIDE", ""]);
    assert_eq!(h.printed()[n..], ["Command: VPHIDE".to_string()]);
    assert!(h.eng.running().is_none());

    // an object on a locked layer cannot be hidden
    h.ty(&["VPHIDE"]);
    h.click(5.0, 9.0);
    h.ty(&[""]);
    assert_eq!(h.last(), "That object cannot be changed.", "{:?}", h.printed());
    assert_eq!((h.hid(), h.undo_depth()), (vec![2, 0], 1));

    // undo takes the list and the keys back; redo hides again
    h.eng.doc_mut().undo();
    assert_eq!(h.hid(), [0, 0]);
    assert!(h.keys().iter().all(Option::is_none), "undo takes the keys back too");
    h.eng.doc_mut().redo();
    assert_eq!((h.hid(), h.keys()), (vec![2, 0], keys.clone()));

    // back on the sheet, with the other viewport selected: that one is entered, and ALL hides every object that can
    // be changed (the line on the locked layer is not among them)
    h.leave();
    h.log.borrow_mut().calls.clear();
    h.log.borrow_mut().selection = vec![7];
    h.ty(&["VPHIDE"]);
    assert_eq!(h.calls(), ["enter 7"]);
    assert_eq!(h.prompt(), "Select objects to hide in this viewport:");
    assert!(h.log.borrow().selection.is_empty(), "the viewport is not what gets hidden");
    h.ty(&["ALL", ""]);
    assert_eq!(h.last(), "Hid 4 objects in this viewport (4 hidden here). The model and the other viewports still show them.");
    assert_eq!(h.hid(), [2, 4]);
    // the first two kept the keys they had
    assert_eq!((&h.keys()[0], &h.keys()[2]), (&keys[0], &keys[2]));
}

/// VPSHOW: a hidden object picked comes back, All brings back every one, Enter ends; the hidden objects are the
/// rubber band while it asks. Expected values: node, as above.
#[test]
fn vpshow_brings_hidden_objects_back() {
    let mut h = sheet_with_viewports(true);
    h.open_sheet();
    h.ty(&["VPHIDE"]);
    h.click(100.0, 150.0);
    h.click(5.0, 0.0);
    h.click(5.0, 2.0);
    h.ty(&[""]);
    assert_eq!(h.hid(), [2, 0]);

    h.ty(&["VPSHOW"]);
    assert_eq!(h.prompt(), "Pick a hidden object to show again (drawn pale), All for every one, Enter when done [All]:");
    // pale while you choose: the two hidden lines, marked as ghosts
    let band = h.eng.preview(P2::new(0.0, 0.0));
    assert_eq!(
        band.iter().map(|e| (e.id, e.extra.get("ghost").cloned())).collect::<Vec<_>>(),
        [(Some(1), Some(json!(true))), (Some(3), Some(json!(true)))]
    );
    // a click on nothing hidden changes nothing and says nothing
    let n = h.printed().len();
    h.click(50.0, 50.0);
    assert_eq!((h.printed().len(), h.hid(), h.eng.running()), (n, vec![2, 0], Some("VPSHOW")));
    // a line that is not hidden is not picked either
    h.click(5.0, 1.0);
    assert_eq!(h.hid(), [2, 0]);
    h.click(5.0, 0.0);
    assert_eq!((h.printed().len(), h.hid(), h.eng.running()), (n, vec![1, 0], Some("VPSHOW")));
    h.ty(&[""]);
    assert_eq!(h.last(), "Showed 1 object again in this viewport (1 still hidden).");
    assert_eq!(h.undo_labels(), ["VPHIDE", "VPSHOW"]);
    assert!(h.eng.preview(P2::new(0.0, 0.0)).is_empty(), "the rubber band is gone");

    h.ty(&["VPHIDE"]);
    h.click(5.0, 0.0);
    h.click(5.0, 1.0);
    h.ty(&[""]);
    assert_eq!(h.last(), "Hid 2 objects in this viewport (3 hidden here). The model and the other viewports still show them.");
    h.ty(&["VPSHOW", "A"]);
    assert_eq!(h.last(), "Showed 3 objects again in this viewport (0 still hidden).");
    assert_eq!(h.hid(), [0, 0]);
    assert!(!h.vps()[0].extra.contains_key("hid"), "the list goes with its last key");
    assert_eq!(h.undo_labels(), ["VPHIDE", "VPSHOW", "VPHIDE", "VPSHOW"]);
    h.ty(&["VPSHOW"]);
    assert_eq!(h.last(), "This viewport hides no objects.");
    assert!(h.eng.running().is_none());
    // undo the All: three hidden again; picking the last one ends the command by itself
    h.eng.doc_mut().undo();
    assert_eq!(h.hid(), [3, 0]);
    h.ty(&["VPSHOW"]);
    for y in [0.0, 1.0, 2.0] {
        h.click(5.0, y);
    }
    assert_eq!(h.last(), "Showed 3 objects again in this viewport (0 still hidden).");
    assert!(h.eng.running().is_none());
    assert_eq!(h.hid(), [0, 0]);
}

/// The viewport to work in: the only one is entered without asking; a sheet whose viewports are off, or a window
/// that cannot enter one, gets the reference's lines (node, as above).
#[test]
fn vphide_and_vpshow_say_why_they_cannot_work() {
    let mut h = sheet_with_viewports(false);
    h.open_sheet();
    h.ty(&["VPSHOW"]);
    assert_eq!(h.calls(), ["enter 6"]);
    assert_eq!(h.last(), "This viewport hides no objects.");
    assert!(h.eng.running().is_none() && h.eng.doc().in_model());
    h.leave();
    h.ty(&["VPH"]);
    assert_eq!(h.prompt(), "Select objects to hide in this viewport:");
    assert_eq!(h.eng.running(), Some("VPHIDE"));
    h.eng.escape();
    // the viewport turned off
    h.leave();
    {
        let sheet = h.sheet();
        let mut d = h.eng.doc_mut();
        let mut v = d.space_map(sheet).and_then(|m| m.get(&6)).cloned().expect("the viewport");
        v.extra.insert("on".into(), json!(false));
        d.change("off", |d| d.replace_in(6, v, sheet)).expect("turned off");
    }
    h.ty(&["VPHIDE"]);
    assert_eq!(h.last(), "This sheet has no viewport to work in.");
    assert!(h.eng.running().is_none());
    // a window that has no viewports to enter
    h.log.borrow_mut().viewports = false;
    for name in ["VPHIDE", "VPS"] {
        h.ty(&[name]);
        assert_eq!(h.last(), "Open a sheet first: Hide in viewport works on one viewport of a sheet.", "{name}");
    }
    // the reference's names, and Enter does not repeat them
    for (typed, name) in [("VPHIDE", "VPHIDE"), ("vph", "VPHIDE"), ("VPSHOW", "VPSHOW"), ("vps", "VPSHOW")] {
        let d = cc_engine::cmd::lookup(typed).expect(typed);
        assert_eq!((d.name, d.no_repeat, d.keep_selection), (name, true, false));
    }
}

// ---------------------------------------------------------------------------------------------------- VPLAYER overrides

/// The drawing of the reference's `test-vplayer-ovr.mjs`: FURN red continuous 0.5, A-WALL, DASHY dashed, two lines on
/// FURN, and the sheet S1 open with two viewports (ids 3 and 4).
fn two_viewports() -> H {
    let h = H::load(json!({
        "layers": [
            {"name": "0"},
            {"name": "FURN", "color": 1, "linetype": "Continuous", "lineweight": 0.5},
            {"name": "A-WALL", "color": 3},
            {"name": "DASHY", "color": 4, "linetype": "DASHED"}
        ],
        "entities": [
            {"type": "line", "layer": "FURN", "x1": 0, "y1": 0, "x2": 100, "y2": 0},
            {"type": "line", "layer": "FURN", "color": 5, "x1": 0, "y1": 10, "x2": 100, "y2": 10}
        ],
        "layouts": [{"name": "S1", "paper": {"x0": 0, "y0": 0, "w": 297, "h": 210}, "entities": [
            {"type": "viewport", "layer": "0", "x": 20, "y": 40, "w": 100, "h": 80, "cx": 50, "cy": 5, "s": 0.8},
            {"type": "viewport", "layer": "0", "x": 160, "y": 40, "w": 100, "h": 80, "cx": 50, "cy": 5, "s": 0.8}
        ]}]
    }));
    h.open_sheet();
    h
}
impl H {
    /// Each viewport's overrides (`vp.lov`; null = none).
    fn lov(&self) -> Vec<Value> {
        self.vps().iter().map(|v| v.extra.get("lov").cloned().unwrap_or(Value::Null)).collect()
    }
    /// Each viewport's frozen layers (`vp.frz`; null = none).
    fn frz(&self) -> Vec<Value> {
        self.vps().iter().map(|v| v.extra.get("frz").cloned().unwrap_or(Value::Null)).collect()
    }
    /// VPLAYER with these viewports selected and these answers → the lines it printed (after the echo).
    fn vplayer(&mut self, selected: &[u64], answers: &[&str]) -> Vec<String> {
        self.log.borrow_mut().selection = selected.to_vec();
        let n = self.printed().len();
        self.ty(&["VPLAYER"]);
        self.ty(answers);
        if self.eng.running().is_some() {
            self.eng.escape();
        }
        self.printed().split_off(n + 1)
    }
}

/// VPLAYER Color, Linetype, LWeight, TRansparency, `?` and Reset: the cases of the reference's `test-vplayer-ovr.mjs`
/// ("VPLAYER's options"), in its order, with its expected `lov`; the history lines and prompts are 0.14.0's
/// `commands.js` run under node with the same answers.
#[test]
fn vplayer_gives_layers_a_look_of_their_own_in_some_viewports() {
    let mut h = two_viewports();
    assert_eq!(h.vps().iter().map(|v| v.id).collect::<Vec<_>>(), [Some(3), Some(4)]);
    let u0 = h.undo_depth();
    h.ty(&["VPLAYER"]);
    assert_eq!(h.prompt(), "Enter an option [?/Freeze/Thaw/Reset/Vpvisdflt/Color/Linetype/LWeight/TRansparency]:");
    h.ty(&["C"]);
    assert_eq!(h.prompt(), "Enter the color in the viewports (1 to 255, a name, #rrggbb or r,g,b):");
    h.ty(&["8"]);
    assert_eq!(h.prompt(), "Enter layer name(s) to change (commas between, * and ? as wildcards):");
    h.ty(&["FURN,A-*"]);
    assert_eq!(h.prompt(), "Apply to viewports [All/Select/Current] <Current>:");
    h.ty(&["A", ""]);
    assert_eq!(h.last(), "2 layers changed in 2 viewports.");
    let both = json!({"FURN": {"color": 8}, "A-WALL": {"color": 8}});
    assert_eq!(h.lov(), [both.clone(), both.clone()], "VPLAYER C, wildcards, All: both viewports");
    assert_eq!(h.undo_depth(), u0 + 1, "one undo step");

    // Reset clears the current viewport only, and says how many
    let said = h.vplayer(&[3], &["R", "FURN", "C", ""]);
    assert_eq!(said, ["1 layers reset to their default in 1 viewports.", "Layer overrides cleared: 1."]);
    assert_eq!(h.lov(), [json!({"A-WALL": {"color": 8}}), both.clone()]);
    h.eng.doc_mut().undo();
    assert_eq!(h.lov(), [both.clone(), both], "undo brings it back");
    h.eng.doc_mut().undo();
    assert_eq!(h.lov(), [Value::Null, Value::Null], "undo again: none");

    // a linetype that is not loaded is refused, naming LINETYPE; ? lists the loaded ones
    let said = h.vplayer(&[3], &["L", "nosuch", "", ""]);
    assert_eq!(said, ["Linetype \"nosuch\" is not loaded. LINETYPE ? lists the loaded ones."]);
    assert_eq!(h.lov(), [Value::Null, Value::Null]);
    let said = h.vplayer(&[3], &["L", "?", "", ""]);
    assert_eq!(
        said,
        [
            "Continuous, DASHED, DASHED2, DASHEDX2, HIDDEN, HIDDEN2, HIDDENX2, CENTER, CENTER2, CENTERX2, PHANTOM, PHANTOM2, PHANTOMX2, DOT, \
          DOT2, DOTX2, DASHDOT, DASHDOT2, DASHDOTX2, BORDER, BORDER2, BORDERX2, DIVIDE, DIVIDE2, DIVIDEX2"
        ]
    );

    // Linetype, LWeight, TRansparency on the selected one
    let said = h.vplayer(&[4], &["L", "dashed", "FURN", "C", "LW", "0.13", "FURN", "C", "TR", "50", "FURN", "C", ""]);
    assert_eq!(said, ["1 layers changed in 1 viewports."; 3]);
    assert_eq!(h.lov(), [Value::Null, json!({"FURN": {"lt": "DASHED", "lw": 0.13, "tr": 50}})]);
    // ? lists them
    let said = h.vplayer(&[4], &["?", ""]);
    assert_eq!(
        said,
        [
            "No layer is frozen in this viewport.",
            "Layer overrides in this viewport:",
            "  FURN: linetype DASHED, lineweight 0.13 mm, transparency 50 %"
        ]
    );
    let said = h.vplayer(&[3], &["?", ""]);
    assert_eq!(said, ["No layer is frozen in this viewport.", "No layer has an override in this viewport."]);
    // transparency 0 takes it off
    let said = h.vplayer(&[4], &["TR", "0", "FURN", "C", ""]);
    assert_eq!(said, ["Override taken off 1 layers in 1 viewports."]);
    assert_eq!(h.lov(), [Value::Null, json!({"FURN": {"lt": "DASHED", "lw": 0.13}})]);
    // Reset thaws, clears and says how many
    let said = h.vplayer(&[4], &["F", "FURN", "C", "R", "FURN", "C", ""]);
    assert_eq!(said, ["1 layers frozen in 1 viewports.", "1 layers reset to their default in 1 viewports.", "Layer overrides cleared: 2."]);
    assert_eq!((h.lov(), h.frz()), (vec![Value::Null, Value::Null], vec![Value::Null, Value::Null]));
}

/// What VPLAYER refuses, and how it lists: values that are not ones (each asked again, Enter goes back to the
/// options), no layer by that name, no viewport to work on; a true colour, the options by their words, and the list
/// in the order of layer names (node, as above).
#[test]
fn vplayer_refuses_what_is_not_a_value_and_lists_by_layer_name() {
    let mut h = two_viewports();
    let long = "x".repeat(70);
    let said = h.vplayer(&[4], &["C", "bylayer", "300", "red", "FURN", "", "LW", "9", "", "TR", "91", &long, ""]);
    assert_eq!(
        said,
        [
            "\"bylayer\" is not a color: type 1 to 255, a color name, #rrggbb or r,g,b.".to_string(),
            "\"300\" is not a color: type 1 to 255, a color name, #rrggbb or r,g,b.".to_string(),
            "1 layers changed in 1 viewports.".to_string(),
            "\"9\" is not a lineweight: type 0 to 2.11 (mm).".to_string(),
            "\"91\" is not a transparency: type 0 to 90.".to_string(),
            format!("\"{}\" is not a transparency: type 0 to 90.", "x".repeat(60)),
            "*Cancel*".to_string(),
        ]
    );
    assert_eq!(h.lov(), [Value::Null, json!({"FURN": {"color": 1}})]);
    // no layer by that name; then no viewport selected and Current asked for
    let said = h.vplayer(&[], &["C", "2", "zz*", "C", "2", "FURN", "C", ""]);
    assert_eq!(said, ["No layer matches \"zz*\".", "No viewport to work on: select one, or pick All or Select."]);
    assert_eq!(h.lov(), [Value::Null, json!({"FURN": {"color": 1}})]);
    // the options by their words, a true colour on every layer, and the list
    let mut h = two_viewports();
    let said = h.vplayer(
        &[3],
        &[
            "C",
            "10,20,30",
            "*",
            "A",
            "LWeight",
            "0.2",
            "furn",
            "All",
            "TRansparency",
            "15",
            "furn",
            "All",
            "Linetype",
            "hidden",
            "furn",
            "A",
            "?",
            "",
        ],
    );
    assert_eq!(
        said,
        [
            "4 layers changed in 2 viewports.",
            "1 layers changed in 2 viewports.",
            "1 layers changed in 2 viewports.",
            "1 layers changed in 2 viewports.",
            "No layer is frozen in this viewport.",
            "Layer overrides in this viewport:",
            "  0: color #0a141e",
            "  A-WALL: color #0a141e",
            "  DASHY: color #0a141e",
            "  FURN: color #0a141e, linetype HIDDEN, lineweight 0.20 mm, transparency 15 %"
        ]
    );
    let all = json!({"0": {"color": "#0a141e"}, "FURN": {"color": "#0a141e", "lw": 0.2, "tr": 15, "lt": "HIDDEN"},
        "A-WALL": {"color": "#0a141e"}, "DASHY": {"color": "#0a141e"}});
    assert_eq!(h.lov(), [all.clone(), all]);
    // Select: pick the viewports' borders, Enter when done
    let mut h = two_viewports();
    h.log.borrow_mut().selection.clear();
    h.ty(&["VPLAYER", "C", "#10AAff", "dashy", "S"]);
    assert_eq!(h.prompt(), "Select a viewport (Enter when done):");
    h.click(210.0, 40.0); // the right edge of the second viewport
    h.ty(&["", ""]);
    assert_eq!(h.last(), "1 layers changed in 1 viewports.");
    assert_eq!(h.lov(), [Value::Null, json!({"DASHY": {"color": "#10aaff"}})]);
}

/// A renamed layer keeps its override (doc.js `setLayer`, MW.198; the reference's `test-vplayer-ovr.mjs`), and the
/// walk draws the model as that viewport shows it.
#[test]
fn a_renamed_layer_keeps_its_override() {
    let mut h = two_viewports();
    h.vplayer(&[3], &["C", "8", "FURN", "C", "L", "hidden", "A-WALL", "C", ""]);
    assert_eq!(h.lov(), [json!({"FURN": {"color": 8}, "A-WALL": {"lt": "HIDDEN"}}), Value::Null]);
    let patch = json!({"name": "FURNITURE"}).as_object().cloned().expect("a patch");
    h.eng.doc_mut().set_layer("FURN", &patch, false).expect("renamed");
    assert_eq!(h.lov(), [json!({"FURNITURE": {"color": 8}, "A-WALL": {"lt": "HIDDEN"}}), Value::Null]);
    assert_eq!(
        serde_json::to_string(&h.lov()[0]).expect("json"),
        r#"{"FURNITURE":{"color":8},"A-WALL":{"lt":"HIDDEN"}}"#,
        "the record stays in its place"
    );
    // through the first viewport the by-layer line on that layer draws in colour 8; through the second, in the layer's own
    let colors = |vp: &Entity| {
        let d = h.eng.doc();
        let set = cc_cad_geom::walk::frozen_set(vp);
        let mut rec = cc_cad_geom::walk::Recorder::default();
        let model: Vec<&Entity> = d.model().collect();
        cc_cad_geom::walk::walk(&d, &model, &mut rec, &cc_cad_geom::walk::WalkOpts { frozen: set.as_ref(), ..Default::default() });
        rec.calls.iter().filter(|c| c["op"] == "stroke").map(|c| c["color"].clone()).collect::<Vec<_>>()
    };
    let vps = h.vps();
    let (first, second) = (colors(&vps[0]), colors(&vps[1]));
    assert_ne!(first[0], second[0], "the by-layer line: {first:?} {second:?}");
    assert_eq!(first[1], second[1], "the line with a colour of its own: {first:?} {second:?}");
    h.eng.doc_mut().undo();
    assert_eq!(h.lov(), [json!({"FURN": {"color": 8}, "A-WALL": {"lt": "HIDDEN"}}), Value::Null], "undo: the old name");
}

// ---------------------------------------------------------------------------------------------------- MODEL, NEWLAYOUT

/// NEWLAYOUT makes a sheet at once and opens it; MODEL opens the model and is not an edit. The reference's own case
/// (`tests/bin/test-cadcraft.mjs`, "LAYOUT with options": `NEWLAYOUT (the New sheet buttons) makes a sheet at once`,
/// `MODEL opens the model`); the lines, the undo labels and what Enter repeats are 0.14.0's `commands.js` under node.
#[test]
fn newlayout_makes_a_sheet_at_once_and_model_opens_the_model() {
    let mut h = H::load(json!({"meta": {"units": "millimeters"}}));
    h.log.borrow_mut().now = Some(1_760_918_400_000.0);
    h.ty(&["REC", "0,0", "100,50"]);
    // in the model already: it says so all the same, and nothing is undone by it
    h.ty(&["MODEL"]);
    assert_eq!(h.printed()[h.printed().len() - 2..], ["Command: MODEL".to_string(), "The model is open.".to_string()]);
    assert!(h.eng.doc().in_model());
    assert_eq!(h.undo_labels(), ["RECTANG"]);

    h.ty(&["NEWLAYOUT"]);
    assert_eq!(
        h.printed()[h.printed().len() - 2..],
        [
            "Command: NEWLAYOUT".to_string(),
            "New sheet \"Layout1\" on ISO A3 (420 × 297 mm), with a title block and a viewport onto the model. Plot it with PLOT."
                .to_string()
        ]
    );
    assert_eq!(h.eng.doc().layouts.len(), 1);
    assert_eq!(h.eng.doc().layout().map(|l| l.name.clone()), Some("Layout1".to_string()), "the new sheet is open");
    assert_eq!(h.undo_labels(), ["RECTANG", "NEWLAYOUT"], "one undo step, under the command's name");
    assert!(h.eng.running().is_none());
    h.ty(&["NEWLAYOUT"]);
    assert_eq!(
        h.last(),
        "New sheet \"Layout2\" on ISO A3 (420 × 297 mm), with a title block and a viewport onto the model. Plot it with PLOT."
    );
    assert_eq!(h.eng.doc().layouts.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Layout1", "Layout2"]);
    assert_eq!(h.eng.doc().layout().map(|l| l.name.clone()), Some("Layout2".to_string()));
    // the sheet has its viewport onto the model
    assert!(h.eng.doc().entities().any(|e| matches!(e.geo, Geo::Viewport(_))));

    let depth = h.undo_depth();
    h.ty(&["MODEL"]);
    assert_eq!(h.last(), "The model is open.");
    assert!(h.eng.doc().in_model());
    assert_eq!((h.eng.doc().layouts.len(), h.undo_depth()), (2, depth), "MODEL opens the model: not an edit");
    // Enter does not repeat MODEL or NEWLAYOUT: it repeats the drawing command before them
    h.ty(&[""]);
    assert_eq!(h.eng.running(), Some("RECTANG"));
    h.eng.escape();
    // undo takes the last sheet back
    h.eng.doc_mut().undo();
    assert_eq!(h.eng.doc().layouts.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Layout1"]);
}

/// MODEL from inside a viewport leaves it first (node, as above: `leaveViewport`, then the model).
#[test]
fn model_leaves_an_entered_viewport_first() {
    let mut h = sheet_with_viewports(false);
    h.open_sheet();
    h.ty(&["MSPACE"]);
    assert_eq!(h.calls(), ["enter 6"]);
    h.ty(&["MODEL"]);
    assert_eq!(h.calls(), ["enter 6", "leave"]);
    assert_eq!(h.last(), "The model is open.");
    assert!(h.eng.doc().in_model() && h.log.borrow().entered.is_none());
    // from the sheet itself, with nothing entered: no leave, the model opens
    h.open_sheet();
    h.ty(&["MODEL"]);
    assert_eq!(h.calls(), ["enter 6", "leave"]);
    assert!(h.eng.doc().in_model());
}

/// The reference's names: MODEL and NEWLAYOUT are commands of their own, neither repeats on Enter, and LAYOUT keeps LO.
#[test]
fn model_and_newlayout_are_registered_as_the_reference_has_them() {
    for (typed, name) in [("MODEL", "MODEL"), ("newlayout", "NEWLAYOUT"), ("LAYOUT", "LAYOUT"), ("LO", "LAYOUT")] {
        let d = cc_engine::cmd::lookup(typed).expect(typed);
        assert_eq!((d.name, d.no_repeat, d.keep_selection), (name, true, false));
    }
    assert!(cc_engine::cmd::lookup("NEWLAYOUT").expect("NEWLAYOUT").aliases.is_empty());
    assert_eq!(cc_engine::cmd::lookup("LAYOUT").expect("LAYOUT").aliases, ["LO"]);
}

// ---------------------------------------------------------------------------------------------------- the space switch

/// The MODEL / PAPER switch of the status bar (`space-toggle.js`): its words are in the catalog the window prints
/// from (0.14.0's `en.json`: `status.space.*`).
#[test]
fn the_space_switch_has_its_words() {
    use cc_cad::spacetoggle::Space;
    let l = lang();
    assert_eq!((l.s(Space::Model.label_key()), l.s(Space::Paper.label_key())), ("MODEL".to_string(), "PAPER".to_string()));
    assert_eq!(l.s(Space::Model.title_key()), "The model is open through a viewport: click to go back to the sheet (PSPACE)");
    assert_eq!(l.s(Space::Paper.title_key()), "You are on the sheet: click to work in the model through a viewport (MSPACE)");
}
