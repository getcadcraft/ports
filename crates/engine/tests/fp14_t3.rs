//! The 0.14.0 forward-port, slice T3: named selection sets (`SELECTIONSET`, `-SELECTIONSET`), a saved Quick select
//! filter by name (`-QSELECT`, and `Q` at "Select objects") and the geometry clean-up (`CLEANUP`), driven end to end
//! through a stub host with the real catalog (the 0.5 words, then 0.12.1's, then 0.14.0's).
//!
//! CadCraft 0.14.0 ships no tests for these modules (`selsets*.js`, `geomclean*.js`), so every expected line and number
//! here was measured by running the reference's own modules under node on the same drawing and the same typed lines;
//! each test says which. Where this port leaves an option out (see `cmd/selsets.rs`), the prompt differs by exactly
//! those words and the test says so.

#![recursion_limit = "1024"]

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::{Entity, Geo};
use cc_cad::selsets;
use cc_cad_geom::geom::Bounds;
use cc_cad_geom::pick::{dist_to_entity, in_window};
use cc_engine::{Engine, Host, Lang};
use cc_geom::P2;
use serde_json::{Value, json};

#[derive(Default)]
struct Log {
    printed: Vec<String>,
    last_prompt: String,
    selection: Vec<u64>,
    /// the host has a Selection sets panel, and how often it was asked for
    panel: bool,
    panel_calls: u32,
    /// what `reveal_objects` was handed
    revealed: Vec<Vec<u64>>,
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
    fn selection_sets_panel(&mut self) -> bool {
        let mut l = self.0.borrow_mut();
        l.panel_calls += 1;
        l.panel
    }
    fn reveal_objects(&mut self, ids: &[u64]) {
        self.0.borrow_mut().revealed.push(ids.to_vec());
    }
}

/// The real catalog: `assets/lang/cadcraft/en.json`, then 0.12.1's words, then 0.14.0's.
fn lang() -> Lang {
    let mut all = serde_json::Map::new();
    for text in [
        include_str!("../../../assets/lang/cadcraft/en.json"),
        include_str!("../../../assets/lang/cadcraft/0.12.1/en.json"),
        include_str!("../../../assets/lang/cadcraft/0.14.0/en.json"),
    ] {
        let v: Value = serde_json::from_str(text).expect("a catalog");
        for (k, v) in v.as_object().expect("an object") {
            all.insert(k.clone(), v.clone());
        }
    }
    Lang::new(&Value::Object(all))
}

struct H {
    eng: Engine,
    log: Rc<RefCell<Log>>,
}

impl H {
    fn load(v: Value) -> H {
        let mut d = Doc::new();
        d.load(&v);
        let log = Rc::new(RefCell::new(Log::default()));
        let eng = Engine::new(d, Box::new(Stub(Rc::clone(&log))), lang());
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
    fn printed(&self) -> Vec<String> {
        self.log.borrow().printed.clone()
    }
    /// What was printed since the last call (the echo of each command included).
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.log.borrow_mut().printed)
    }
    fn prompt(&self) -> String {
        self.log.borrow().last_prompt.clone()
    }
    fn sel(&self) -> Vec<u64> {
        self.log.borrow().selection.clone()
    }
    fn set_sel(&self, ids: &[u64]) {
        self.log.borrow_mut().selection = ids.to_vec();
    }
    fn undo_depth(&self) -> usize {
        self.eng.doc().undo_stack.len()
    }
    fn count(&self) -> usize {
        self.eng.doc().count()
    }
    fn sets(&self) -> Vec<(String, Vec<u64>)> {
        selsets::list_sets(&self.eng.doc()).into_iter().map(|s| (s.name, s.ids)).collect()
    }
    /// Put an object on a layer (made with these flags when it is new).
    fn on_layer(&self, id: u64, layer: &str, flags: Value) {
        let mut d = self.eng.doc_mut();
        d.set_layer(layer, flags.as_object().expect("flags"), false).expect("the layer");
        let mut e = d.get(id).cloned().expect("the object");
        e.layer = Some(layer.into());
        d.change("TEST", |d| d.update(id, e)).expect("moved");
    }
}

fn set(name: &str, ids: &[u64]) -> (String, Vec<u64>) {
    (name.to_string(), ids.to_vec())
}

/// The prompt of -SELECTIONSET. The reference's reads `…/RemoveFrom (RF)/Hide/SHow/Isolate/End/ReVeal (RV)/…`: the
/// four options this port leaves out (they need objects hidden for the session) are the only difference.
const SETS_PROMPT: &str = "Selection sets [Save/SElect/Add/Remove/AddTo (AT)/RemoveFrom (RF)/ReVeal (RV)/REName/Delete/?] <?>:";

/// Five lines y = 0..4 from x = 0 to 10 + y (objects 1 to 5), a circle (6) and a text (7).
fn sets_drawing() -> H {
    let mut ents: Vec<Value> = (0..5).map(|i| json!({"type": "line", "layer": "0", "x1": 0, "y1": i, "x2": 10 + i, "y2": i})).collect();
    ents.push(json!({"type": "circle", "layer": "0", "cx": 50, "cy": 50, "r": 2}));
    ents.push(json!({"type": "text", "layer": "0", "x": 0, "y": 20, "h": 2.5, "s": "Kitchen", "rot": 0}));
    H::load(json!({"layers": [{"name": "0"}], "entities": ents}))
}

// ------------------------------------------------------------------------------------------- SELECTIONSET (FP14.31)

/// The list, Save with a selection made before, and the four spellings of the command. Lines measured with the
/// reference (`-SELECTIONSET`, `-NAMEDSEL`, `SELECTIONSET`, `NAMEDSEL` on a host without the panel).
#[test]
fn selectionset_lists_saves_and_answers_to_its_four_names() {
    let mut h = sets_drawing();
    h.ty(&["-SELECTIONSET"]);
    assert_eq!(h.prompt(), SETS_PROMPT);
    h.ty(&[""]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "This drawing has no selection sets yet."]);
    assert_eq!(h.undo_depth(), 0);
    h.set_sel(&[1, 2]);
    h.ty(&["-SELECTIONSET", "S"]);
    assert_eq!(h.prompt(), "Name of the set:");
    h.ty(&[" Walls "]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "2 found", "Set \"Walls\" saved with 2 objects."]);
    assert_eq!(h.sets(), [set("Walls", &[1, 2])]);
    assert_eq!(h.undo_depth(), 1, "saving is one undo step");
    assert_eq!(h.sel(), [1, 2], "the selection stays");
    h.ty(&["-SELECTIONSET", "?"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "  Walls: 2"]);
    // -NAMEDSEL loses its dash before the aliases are tried, in the reference too: it is SELECTIONSET
    for (typed, echo) in
        [("-NAMEDSEL", "Command: SELECTIONSET"), ("SELECTIONSET", "Command: SELECTIONSET"), ("NAMEDSEL", "Command: SELECTIONSET")]
    {
        h.ty(&[typed]);
        assert_eq!(h.prompt(), SETS_PROMPT);
        h.ty(&[""]);
        assert_eq!(h.take(), [echo, "  Walls: 2"], "{typed}");
    }
    assert_eq!(h.log.borrow().panel_calls, 3, "SELECTIONSET asks the host for its panel first");
    // undo takes the set away, redo brings it back
    h.ty(&["U"]);
    assert!(h.sets().is_empty());
    h.ty(&["REDO"]);
    assert_eq!(h.sets(), [set("Walls", &[1, 2])]);
}

/// With a panel SELECTIONSET hands over to it and asks nothing; -SELECTIONSET still asks.
#[test]
fn selectionset_opens_the_panel_when_the_host_has_one() {
    let mut h = sets_drawing();
    h.log.borrow_mut().panel = true;
    h.ty(&["SELECTIONSET"]);
    assert_eq!(h.take(), ["Command: SELECTIONSET"]);
    assert_eq!(h.log.borrow().panel_calls, 1);
    assert!(!h.eng.busy(), "the panel does the work: the command has ended");
    h.ty(&["-SELECTIONSET"]);
    assert_eq!(h.prompt(), SETS_PROMPT);
    assert_eq!(h.log.borrow().panel_calls, 1, "the command-line form never asks for the panel");
    h.eng.escape();
}

/// Save by picking at the prompt, the two ways nothing is saved, and the singular. Measured with the reference.
#[test]
fn selectionset_save_asks_for_objects_and_a_name() {
    let mut h = sets_drawing();
    h.ty(&["-SELECTIONSET", "Save"]);
    assert_eq!(h.prompt(), "Select objects for the set:");
    assert!(h.click(5.0, 0.0) && h.click(5.0, 1.0));
    h.ty(&["", "Doors"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Set \"Doors\" saved with 2 objects."]);
    assert_eq!(h.sets(), [set("Doors", &[1, 2])]);
    assert_eq!(h.sel(), [1, 2]);
    // Enter with nothing picked: the command ends without a word
    let mut h = sets_drawing();
    h.ty(&["-SELECTIONSET", "S", ""]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET"]);
    assert!(!h.eng.busy());
    // objects but no name: nothing is saved
    h.ty(&["-SELECTIONSET", "S"]);
    assert!(h.click(5.0, 0.0));
    h.ty(&["", "  "]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET"]);
    assert!(h.sets().is_empty() && h.undo_depth() == 0 && !h.eng.busy());
    h.set_sel(&[3]);
    h.ty(&["-SELECTIONSET", "S", "One"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "1 found", "Set \"One\" saved with 1 object."]);
}

/// SElect, Add and Remove change the selection, never the set. Measured with the reference.
#[test]
fn selectionset_select_add_and_remove_change_the_selection() {
    let mut h = sets_drawing();
    h.set_sel(&[1, 2, 6]);
    h.ty(&["-SELECTIONSET", "S", "Walls"]);
    h.take();
    h.set_sel(&[]);
    h.ty(&["-SELECTIONSET", "SE"]);
    assert_eq!(h.prompt(), "Name of the set:");
    h.ty(&["walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Set \"Walls\": 3 objects selected."]);
    assert_eq!(h.sel(), [1, 2, 6]);
    h.set_sel(&[7]);
    h.ty(&["-SELECTIONSET", "A", "WALLS"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Added \"Walls\": 4 objects selected."]);
    assert_eq!(h.sel(), [7, 1, 2, 6]);
    h.ty(&["-SELECTIONSET", "R", "Walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Removed \"Walls\": 1 object selected."]);
    assert_eq!(h.sel(), [7]);
    h.ty(&["-SELECTIONSET", "SE", "nope"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "There is no set called \"nope\"."]);
    h.ty(&["-SELECTIONSET", "SE", ""]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET"]);
    assert_eq!(h.sets(), [set("Walls", &[1, 2, 6])]);
    assert_eq!(h.undo_depth(), 1, "only the save changed the drawing");
}

/// Members on a layer that is off or locked are left out of the selection and counted; ReVeal says why and hands
/// them to the host. Measured with the reference (which has no `revealObjects` under node either: the lines are the
/// same).
#[test]
fn selectionset_leaves_out_and_reveals_members_that_cannot_be_picked() {
    let mut h = sets_drawing();
    h.set_sel(&[1, 2, 3, 6]);
    h.ty(&["-SELECTIONSET", "S", "Mix"]);
    h.on_layer(1, "Off", json!({"on": false}));
    h.on_layer(2, "Locked", json!({"locked": true}));
    h.take();
    let left_out = "2 members cannot be selected here (hidden, off, frozen, locked or on another sheet). Reveal shows which.";
    h.set_sel(&[]);
    h.ty(&["-SELECTIONSET", "SE", "Mix"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Set \"Mix\": 2 objects selected.", left_out]);
    assert_eq!(h.sel(), [3, 6]);
    h.set_sel(&[7]);
    h.ty(&["-SELECTIONSET", "A", "Mix"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Added \"Mix\": 3 objects selected.", left_out]);
    // Remove takes every member out of the selection, the ones that cannot be picked too, and says nothing more
    h.set_sel(&[1, 2, 3, 7]);
    h.ty(&["-SELECTIONSET", "R", "Mix"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Removed \"Mix\": 1 object selected."]);
    assert_eq!(h.sel(), [7]);
    for typed in ["RV", "ReVeal"] {
        h.ty(&["-SELECTIONSET", typed, "mix"]);
        assert_eq!(h.take(), ["Command: -SELECTIONSET", "Revealed in \"Mix\": hidden 0, on layers off or frozen 1, on locked layers 1."]);
    }
    assert_eq!(h.log.borrow().revealed, [vec![1, 2], vec![1, 2]], "the host is handed the objects: off, then locked");
    // nothing out of reach
    let mut h = sets_drawing();
    h.set_sel(&[1]);
    h.ty(&["-SELECTIONSET", "S", "One", "-SELECTIONSET", "RV", "One"]);
    assert!(h.printed().ends_with(&["Every object of \"One\" here can be seen and picked.".to_string()]), "{:?}", h.printed());
    assert!(h.log.borrow().revealed.is_empty());
}

/// AddTo and RemoveFrom change the set itself, one undo step each. Measured with the reference.
#[test]
fn selectionset_addto_and_removefrom_change_the_set() {
    let mut h = sets_drawing();
    h.set_sel(&[1]);
    h.ty(&["-SELECTIONSET", "S", "Walls"]);
    h.take();
    h.set_sel(&[1, 2, 3]);
    h.ty(&["-SELECTIONSET", "AT", "walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "\"Walls\": 2 objects added, 3 in the set."]);
    h.set_sel(&[4]);
    h.ty(&["-SELECTIONSET", "AddTo", "walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "\"Walls\": 1 object added, 4 in the set."]);
    h.set_sel(&[2, 5]);
    h.ty(&["-SELECTIONSET", "RF", "walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "\"Walls\": 1 object taken out, 3 left in the set."]);
    assert_eq!(h.undo_depth(), 4);
    h.set_sel(&[2]);
    h.ty(&["-SELECTIONSET", "RemoveFrom", "walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "\"Walls\": 0 objects taken out, 3 left in the set."]);
    assert_eq!(h.undo_depth(), 4, "taking nothing out is no undo step");
    h.set_sel(&[]);
    h.ty(&["-SELECTIONSET", "AT", "walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Nothing is selected. Select objects first."]);
    h.set_sel(&[1]);
    h.ty(&["-SELECTIONSET", "AT", "nope"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "There is no set called \"nope\"."]);
    assert_eq!(h.sets(), [set("Walls", &[1, 3, 4])]);
    assert_eq!(h.sel(), [1], "the selection is left as it was");
    h.ty(&["U"]);
    assert_eq!(h.sets(), [set("Walls", &[1, 2, 3, 4])], "undo puts the object back in the set");
}

/// REName and Delete, with every refusal. Measured with the reference (it prints the name as typed in "is now").
#[test]
fn selectionset_renames_and_deletes() {
    let mut h = sets_drawing();
    h.set_sel(&[1, 2]);
    h.ty(&["-SELECTIONSET", "S", "Walls"]);
    h.set_sel(&[3]);
    h.ty(&["-SELECTIONSET", "S", "Doors"]);
    h.take();
    h.ty(&["-SELECTIONSET", "REN", "walls"]);
    assert_eq!(h.prompt(), "New name:");
    h.ty(&["Outer walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "\"walls\" is now \"Outer walls\"."]);
    h.ty(&["-SELECTIONSET", "REName", "Outer walls", "doors"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Not renamed: \"doors\" is empty or already used."]);
    h.ty(&["-SELECTIONSET", "REN", "Outer walls", ""]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Not renamed: \"\" is empty or already used."]);
    h.ty(&["-SELECTIONSET", "REN", "nope", "x"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Not renamed: \"x\" is empty or already used."]);
    h.ty(&["-SELECTIONSET", "REN", ""]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET"]);
    assert_eq!(h.sets(), [set("Outer walls", &[1, 2]), set("Doors", &[3])]);
    assert_eq!(h.undo_depth(), 3);
    h.ty(&["-SELECTIONSET", "D", "doors"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Set \"Doors\" deleted. Its objects stay."]);
    h.ty(&["-SELECTIONSET", "Delete", "doors"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "There is no set called \"doors\"."]);
    h.ty(&["-SELECTIONSET", "?"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "  Outer walls: 2"]);
    assert_eq!(h.count(), 7, "the objects stay");
    h.ty(&["U", "-SELECTIONSET", "?"]);
    assert!(h.printed().ends_with(&["  Outer walls: 2".to_string(), "  Doors: 1".to_string()]), "{:?}", h.printed());
}

/// A set whose members are all in another space is listed, deleted, but not selected or revealed from here. Measured
/// with the reference (a sheet made and opened after the save).
#[test]
fn selectionset_says_when_the_members_are_on_another_sheet() {
    let mut h = sets_drawing();
    h.set_sel(&[1, 2]);
    h.ty(&["-SELECTIONSET", "S", "Walls"]);
    {
        let mut d = h.eng.doc_mut();
        let space = d.new_space();
        let paper = json!({"w": 420, "h": 297, "unit": "mm", "x0": 0, "y0": 0}).as_object().cloned().expect("paper");
        d.change("LAYOUT", |d| d.set_layouts(vec![cc_cad::Layout { name: "Sheet 1".into(), paper, space }])).expect("a sheet");
        d.set_space(Some("Sheet 1"));
    }
    h.take();
    h.ty(&["-SELECTIONSET", "?"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "  Walls: 2"]);
    let elsewhere = "The objects of \"Walls\" are on another sheet or in the model. Switch there first.";
    for option in ["SE", "RV"] {
        h.ty(&["-SELECTIONSET", option, "Walls"]);
        assert_eq!(h.take(), ["Command: -SELECTIONSET", elsewhere], "{option}");
    }
    h.ty(&["-SELECTIONSET", "D", "Walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Set \"Walls\" deleted. Its objects stay."]);
    assert!(h.sets().is_empty());
}

/// A set emptied with RemoveFrom stays, selects nothing and has nothing to reveal. Measured with the reference.
#[test]
fn selectionset_keeps_a_set_that_has_no_members_left() {
    let mut h = sets_drawing();
    h.set_sel(&[1]);
    h.ty(&["-SELECTIONSET", "S", "Walls"]);
    h.set_sel(&[1]);
    h.ty(&["-SELECTIONSET", "RF", "Walls"]);
    assert!(h.printed().ends_with(&["\"Walls\": 1 object taken out, 0 left in the set.".to_string()]), "{:?}", h.printed());
    h.take();
    h.set_sel(&[2]);
    h.ty(&["-SELECTIONSET", "SE", "Walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Set \"Walls\": 0 objects selected."]);
    assert!(h.sel().is_empty());
    h.set_sel(&[2]);
    h.ty(&["-SELECTIONSET", "A", "Walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Added \"Walls\": 1 object selected."]);
    h.ty(&["-SELECTIONSET", "RV", "Walls"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "Every object of \"Walls\" here can be seen and picked."]);
    h.ty(&["-SELECTIONSET", "?"]);
    assert_eq!(h.take(), ["Command: -SELECTIONSET", "  Walls: 0"]);
}

/// An option the command does not have is refused at the prompt, and Esc ends it with nothing changed. The four the
/// reference has and this port leaves out are refused the same way.
#[test]
fn selectionset_refuses_an_option_it_does_not_have() {
    let mut h = sets_drawing();
    for typed in ["ZZ", "H", "SH", "I", "E", "Hide", "Isolate"] {
        h.ty(&["-SELECTIONSET", typed]);
        assert!(h.printed().ends_with(&["Invalid option keyword.".to_string()]), "{typed}: {:?}", h.printed());
        assert_eq!(h.prompt(), SETS_PROMPT, "{typed}: the question is asked again");
        h.eng.escape();
    }
    assert!(h.sets().is_empty() && h.undo_depth() == 0);
}

/// Copies do not join: COPY leaves the set at one member, MOVE keeps the member. Measured with the reference
/// (`COPY`, base 0,0, second point 0,30; then `MOVE` to 0,40; the list after each).
#[test]
fn a_copy_of_a_member_does_not_join_the_set() {
    let mut h = sets_drawing();
    h.set_sel(&[1]);
    h.ty(&["-SELECTIONSET", "S", "Walls"]);
    h.set_sel(&[1]);
    h.ty(&["COPY", "0,0", "0,30", ""]);
    assert_eq!(h.count(), 8, "the copy was made");
    assert_eq!(h.sets(), [set("Walls", &[1])]);
    assert_eq!(h.eng.doc().get(8).map(selsets::sets_of), Some(Vec::new()), "and it carries no set name");
    h.set_sel(&[1]);
    h.ty(&["MOVE", "0,0", "0,40"]);
    assert_eq!(h.sets(), [set("Walls", &[1])]);
    let moved = h.eng.doc().get(1).and_then(|e| if let Geo::Line(l) = &e.geo { Some(l.y1) } else { None });
    assert_eq!(moved, Some(40.0));
    assert_eq!(h.undo_depth(), 3, "save, copy, move");
}

// ---------------------------------------------------------------------- -QSELECT and Q at "Select objects" (FP14.32)

const FILTER_PROMPT: &str = "Name of the saved filter (? lists them):";

/// Five lines of length 2, 4, 6, 8 and 10 (objects 1 to 5, the last on a locked layer), a circle (6) and a text on
/// layer Notes (7); with `filters`, the five saved filters the reference was given (`saveFilter`).
fn filters_drawing(filters: bool) -> H {
    let mut ents: Vec<Value> = (0..5)
        .map(|i| json!({"type": "line", "layer": if i == 4 { "Locked" } else { "0" }, "x1": 0, "y1": i, "x2": 2 + 2 * i, "y2": i}))
        .collect();
    ents.push(json!({"type": "circle", "layer": "0", "cx": 50, "cy": 50, "r": 2}));
    ents.push(json!({"type": "text", "layer": "Notes", "x": 0, "y": 20, "h": 2.5, "s": "Kitchen", "rot": 0}));
    let saved = json!([
        {"name": "Long lines", "type": "line", "prop": "length", "op": ">", "value": 5},
        {"name": "Notes", "type": "any", "prop": "layer", "op": "=", "value": "notes"},
        {"name": "Short in selection", "apply": "sel", "type": "line", "prop": "length", "op": "<", "value": 5},
        {"name": "Not lines", "type": "line", "op": "all", "exclude": true},
        {"name": "K text", "type": "text", "prop": "contents", "op": "*", "value": "k*"}
    ]);
    H::load(json!({
        "layers": [{"name": "0"}, {"name": "Notes"}, {"name": "Locked", "locked": true}],
        "entities": ents,
        "meta": if filters { json!({ "selFilters": saved }) } else { json!({}) }
    }))
}

/// -QSELECT lists the saved filters, refuses a name it does not know and runs one; Enter ends it with the selection as
/// it was. Measured with the reference.
#[test]
fn qselect_line_runs_a_saved_filter_by_name() {
    let mut h = filters_drawing(true);
    h.ty(&["-QSELECT"]);
    assert_eq!(h.prompt(), FILTER_PROMPT);
    h.ty(&["?"]);
    assert_eq!(h.take(), ["Command: -QSELECT", "  Long lines", "  Notes", "  Short in selection", "  Not lines", "  K text"]);
    h.ty(&["nope"]);
    assert_eq!(h.take(), ["There is no saved filter called \"nope\"."]);
    assert_eq!(h.prompt(), FILTER_PROMPT, "it asks again");
    h.ty(&[" long LINES "]);
    assert_eq!(h.take(), ["2 objects selected."]);
    assert_eq!(h.sel(), [3, 4], "the locked line, longer still, cannot be selected");
    assert!(!h.eng.busy());
    assert_eq!(h.undo_depth(), 0, "selecting is not an edit");
    // Enter ends it; so does Enter after a name it does not know: the selection stays
    h.set_sel(&[1]);
    h.ty(&["-QSELECT", ""]);
    assert_eq!((h.take(), h.sel()), (vec!["Command: -QSELECT".to_string()], vec![1]));
    h.set_sel(&[2]);
    h.ty(&["-QSELECT", "zzz", ""]);
    assert_eq!(h.take(), ["Command: -QSELECT", "There is no saved filter called \"zzz\"."]);
    assert_eq!(h.sel(), [2]);
}

/// The rule's own switches are honoured: a layer compared without case, "inside the selection", exclude, a wildcard.
/// Measured with the reference.
#[test]
fn qselect_line_runs_the_rule_as_it_was_saved() {
    let mut h = filters_drawing(true);
    h.ty(&["-QSELECT", "notes"]);
    assert_eq!(h.take(), ["Command: -QSELECT", "1 object selected."]);
    assert_eq!(h.sel(), [7]);
    // saved for "the selection": it looks only inside what is selected when the command starts
    h.set_sel(&[1, 3, 6]);
    h.ty(&["-QSELECT", "Short in selection"]);
    assert_eq!(h.take(), ["Command: -QSELECT", "1 object selected."]);
    assert_eq!(h.sel(), [1]);
    h.set_sel(&[]);
    h.ty(&["-QSELECT", "Short in selection"]);
    assert_eq!(h.take(), ["Command: -QSELECT", "Nothing matches."]);
    assert!(h.sel().is_empty());
    h.ty(&["-QSELECT", "not lines"]);
    assert_eq!(h.take(), ["Command: -QSELECT", "2 objects selected."]);
    assert_eq!(h.sel(), [6, 7]);
    h.ty(&["-QSELECT", "k text"]);
    assert_eq!(h.take(), ["Command: -QSELECT", "1 object selected."]);
    assert_eq!(h.sel(), [7]);
}

/// Without a saved filter -QSELECT says so and ends. `-QS` is QSELECT in the reference too (the dash goes before the
/// aliases are tried), so it asks Quick select's own first question. Measured with the reference.
#[test]
fn qselect_line_needs_a_saved_filter_and_its_alias_is_quick_select() {
    let mut h = filters_drawing(false);
    h.ty(&["-QSELECT"]);
    assert_eq!(h.take(), ["Command: -QSELECT", "This drawing has no saved filters yet. Save one in Quick select (QS)."]);
    assert!(!h.eng.busy());
    h.ty(&["-QS"]);
    assert_eq!(h.take(), ["Command: QSELECT"]);
    assert_eq!(h.prompt(), "Enter object type (Any, Line, Circle, Text) <Any>:");
    h.eng.escape();
}

/// Q at "Select objects": the filter's matches join what the command is collecting, or leave it while removing.
/// Measured with the reference (ERASE).
#[test]
fn q_at_select_objects_takes_a_saved_filter() {
    let mut h = filters_drawing(true);
    h.ty(&["ERASE", "Q"]);
    assert_eq!(h.prompt(), FILTER_PROMPT);
    h.ty(&["long lines"]);
    assert_eq!(h.prompt(), "Select objects:", "back at the command's own prompt");
    h.ty(&[""]);
    assert_eq!(h.take(), ["Command: ERASE", "2 found", "2 erased"]);
    assert_eq!(h.count(), 5);
    assert_eq!(h.undo_depth(), 1);
    // removing: ALL takes the six that can be selected, the filter's two leave again
    let mut h = filters_drawing(true);
    h.ty(&["ERASE", "ALL", "R", "Q", "long lines"]);
    assert_eq!(h.prompt(), "Remove objects:");
    h.ty(&[""]);
    assert_eq!(h.take(), ["Command: ERASE", "6 found", "2 removed", "4 erased"]);
    assert_eq!(h.count(), 3);
    // the word in full, any case
    let mut h = filters_drawing(true);
    h.ty(&["ERASE", "qsel", "notes", ""]);
    assert_eq!(h.take(), ["Command: ERASE", "1 found", "1 erased"]);
    assert_eq!(h.count(), 6);
}

/// A filter saved for "the selection" looks inside what the prompt holds so far. Measured with the reference: lines 1
/// and 3 picked, the filter finds line 1 (already there: 0 found), and removing takes it out.
#[test]
fn q_at_select_objects_looks_inside_what_the_prompt_holds() {
    let mut h = filters_drawing(true);
    h.ty(&["ERASE"]);
    assert!(h.click(1.0, 0.0) && h.click(1.0, 2.0));
    h.ty(&["Q", "Short in selection"]);
    assert_eq!(h.take(), ["Command: ERASE", "0 found"]);
    h.ty(&["R", "Q", "short in selection", ""]);
    assert_eq!(h.take(), ["1 removed", "1 erased"]);
    let left: Vec<u64> = h.eng.doc().entities().filter_map(|e| e.id).collect();
    assert_eq!(left, [1, 2, 4, 5, 6, 7], "line 3 was erased, line 1 was taken out first");
    // nothing collected yet: nothing to look inside
    let mut h = filters_drawing(true);
    h.ty(&["ERASE", "Q", "Short in selection"]);
    assert_eq!(h.take(), ["Command: ERASE", "0 found"]);
    h.eng.escape();
}

/// What Q says when it has nothing to do, and the line `?` adds for it. Measured with the reference, which prints
/// one more line between the two (`sel.help.poly`: that key is in none of this tree's catalogs).
#[test]
fn q_at_select_objects_says_when_it_cannot_run() {
    let mut h = filters_drawing(true);
    h.ty(&["ERASE", "Q", "nope"]);
    assert_eq!(h.take(), ["Command: ERASE", "There is no saved filter called \"nope\"."]);
    assert_eq!(h.prompt(), "Select objects:");
    h.ty(&["Q", ""]);
    assert!(h.take().is_empty(), "Enter at the name: nothing taken, nothing said");
    assert_eq!(h.prompt(), "Select objects:");
    h.ty(&["?"]);
    let help = h.take();
    assert_eq!(help.len(), 2, "{help:?}");
    assert!(help.first().is_some_and(|l| l.starts_with("Click objects or drag a window, then press Enter.")), "{help:?}");
    assert_eq!(
        help.get(1).map(String::as_str),
        Some("Q: Quick select. Run a rule or a saved filter; the matches join what the command is collecting.")
    );
    h.eng.escape();
    assert_eq!(h.count(), 7);
    let mut h = filters_drawing(false);
    h.ty(&["ERASE", "Q"]);
    assert_eq!(h.take(), ["Command: ERASE", "This drawing has no saved filters yet. Save one in Quick select (QS)."]);
    assert_eq!(h.prompt(), "Select objects:");
    h.eng.escape();
}
