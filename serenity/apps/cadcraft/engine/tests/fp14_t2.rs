//! The 0.14.0 forward-port, slice T2 (layers), driven end to end the way `commands.rs` drives the 0.5 commands: a stub
//! host, typed lines, the real catalog (`assets/lang/cadcraft/en.json`, then `0.12.1/en.json`, then `0.14.0/en.json`).
//! Where a case comes from is said at each test: the reference's own tests (`tests/bin/test-cadcraft.mjs`,
//! `tests/tools/cadcraft-test/laytrans.mjs`) or the 0.14.0 module run under node on the same drawing.

#![recursion_limit = "1024"]

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::geom::Bounds;
use cc_cad_geom::pick::{dist_to_entity, in_window};
use cc_engine::{Engine, Host, Lang, Pick, PickedDrawing, PickedFile};
use cc_geom::P2;
use serde_json::{Value, json};

#[derive(Default)]
struct Log {
    printed: Vec<String>,
    last_prompt: String,
    selection: Vec<u64>,
    /// the Translate layers window: has the host one, and how often it was opened
    lt_window: bool,
    lt_opened: u32,
    /// the Layer walk window, and the layers LAYWALKSEL marked in it
    lw_window: bool,
    lw_opened: u32,
    lw_marked: Vec<Vec<String>>,
    /// the Linetype manager: has the host one, and how often it was opened
    lt_manager: bool,
    lt_manager_opened: u32,
    /// the drawing the file picker gives (None: the host opens no files)
    drawing: Option<(String, Value)>,
    /// the picture the file picker gives
    picture: Option<(String, Vec<u8>)>,
    /// the text file the picker gives (None: the host picks no text files)
    text_file: Option<(String, Vec<u8>)>,
    /// the files handed to the person (None: the host cannot)
    blobs: Option<Vec<(String, Vec<u8>, String)>>,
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
    fn lay_trans(&mut self) -> bool {
        let mut l = self.0.borrow_mut();
        l.lt_opened += 1;
        l.lt_window
    }
    fn layer_walk(&mut self) -> bool {
        let mut l = self.0.borrow_mut();
        l.lw_opened += 1;
        l.lw_window
    }
    fn layer_walk_mark(&mut self, layers: &[String]) {
        self.0.borrow_mut().lw_marked.push(layers.to_vec());
    }
    fn linetype_manager(&mut self) -> bool {
        let mut l = self.0.borrow_mut();
        l.lt_manager_opened += 1;
        l.lt_manager
    }
    fn can_pick_files(&self) -> bool {
        let l = self.0.borrow();
        l.drawing.is_some() || l.picture.is_some()
    }
    fn pick_pictures(&mut self, _multiple: bool) -> Pick<Vec<PickedFile>> {
        match &self.0.borrow().picture {
            Some((name, bytes)) => Pick::Now(vec![PickedFile { name: name.clone(), bytes: bytes.clone() }]),
            None => Pick::Unsupported,
        }
    }
    fn pick_drawing(&mut self) -> Pick<Option<PickedDrawing>> {
        match &self.0.borrow().drawing {
            Some((name, v)) => Pick::Now(Some(PickedDrawing::from_value(name, v))),
            None => Pick::Unsupported,
        }
    }
    fn has_getfiled(&self) -> bool {
        self.0.borrow().text_file.is_some()
    }
    fn pick_text_file(&mut self, _title: &str, _accept: &str) -> Pick<Option<PickedFile>> {
        match &self.0.borrow().text_file {
            Some((name, bytes)) => Pick::Now(Some(PickedFile { name: name.clone(), bytes: bytes.clone() })),
            None => Pick::Unsupported,
        }
    }
    fn can_save_blob(&self) -> bool {
        self.0.borrow().blobs.is_some()
    }
    fn save_blob(&mut self, name: &str, data: &[u8], mime: &str) {
        if let Some(b) = self.0.borrow_mut().blobs.as_mut() {
            b.push((name.to_string(), data.to_vec(), mime.to_string()));
        }
    }
}

/// The real catalog: the 0.5 file, then what 0.12.1 added, then what 0.14.0 added.
fn lang() -> Lang {
    let mut all = serde_json::Map::new();
    for text in [
        include_str!("../../../../assets/lang/cadcraft/en.json"),
        include_str!("../../../../assets/lang/cadcraft/0.12.1/en.json"),
        include_str!("../../../../assets/lang/cadcraft/0.14.0/en.json"),
    ] {
        let v: Value = serde_json::from_str(text).expect("a catalog");
        for (k, s) in v.as_object().expect("a catalog is an object") {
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
    fn printed(&self) -> Vec<String> {
        self.log.borrow().printed.clone()
    }
    fn said(&self, s: &str) -> bool {
        self.log.borrow().printed.iter().any(|p| p == s)
    }
    /// What was printed since `from` (an index into the log), without the "Command: NAME" echoes.
    fn since(&self, from: usize) -> Vec<String> {
        self.log.borrow().printed.iter().skip(from).filter(|l| !l.starts_with("Command: ")).cloned().collect()
    }
    fn mark(&self) -> usize {
        self.log.borrow().printed.len()
    }
    fn prompt(&self) -> String {
        self.log.borrow().last_prompt.clone()
    }
    fn undo_depth(&self) -> usize {
        self.eng.doc().undo_stack.len()
    }
    fn layer_names(&self) -> Vec<String> {
        self.eng.doc().layers.keys().cloned().collect()
    }
    fn layer_of(&self, id: u64) -> String {
        self.eng.doc().space_map(cc_cad::MODEL).and_then(|m| m.get(&id)).and_then(|e| e.layer.clone()).unwrap_or_default()
    }
}

// --------------------------------------------------------------------------------------------------- LAYTRANS (FP14.20)

fn line(layer: &str, y: i32) -> Value {
    json!({"type": "line", "layer": layer, "x1": 0, "y1": y, "x2": 10, "y2": y})
}

/// The drawing of the reference's own LAYTRANS test (`tests/tools/cadcraft-test/laytrans.mjs`, `sample()`); the ids are
/// the ones `load` gives: model 1..=7 (the lines on WALLS, S-WALL, DIMS, FURN, KEEP and 0, then the insert), sheet 8, 9.
fn laytrans_sample() -> Value {
    json!({
        "layers": [
            {"name": "WALLS", "color": 1, "linetype": "Continuous"},
            {"name": "S-WALL", "color": 2, "linetype": "Continuous"},
            {"name": "DIMS", "color": 3, "linetype": "DASHED"},
            {"name": "FURN", "color": 4, "linetype": "Continuous"},
            {"name": "KEEP", "color": 5, "linetype": "Continuous"}
        ],
        "entities": [
            line("WALLS", 0), line("S-WALL", 1), line("DIMS", 2), line("FURN", 3), line("KEEP", 4), line("0", 5),
            {"type": "insert", "layer": "FURN", "block": "B", "x": 0, "y": 0, "sx": 1, "sy": 1, "rot": 0}
        ],
        "blocks": [{"name": "B", "base": {"x": 0, "y": 0}, "entities": [line("WALLS", 0), line("0", 1)]}],
        "layouts": [{"name": "A-1", "paper": {"w": 420, "h": 297, "unit": "mm", "x0": 0, "y0": 0}, "entities": [
            line("DIMS", 9),
            {"type": "viewport", "layer": "0", "x": 100, "y": 100, "w": 100, "h": 100, "cx": 0, "cy": 0, "s": 1,
             "frz": ["WALLS", "KEEP"], "lov": {"WALLS": {"color": 2}, "FURN": {"color": 3}}}
        ]}]
    })
}

/// A standard as a drawing the person picks: three layers, and the two that are never part of a standard.
fn standard_drawing() -> Value {
    json!({"layers": [
        {"name": "A-WALL", "color": 30, "linetype": "DASHED", "lineweight": 0.35},
        {"name": "A-ANNO-DIMS", "color": "#00ff00", "linetype": "Continuous", "lineweight": 0.18},
        {"name": "furn", "color": 8},
        {"name": "0"}, {"name": "Defpoints"}
    ]})
}

/// The map file the reference's `mapFile` writes for the four pairs and that standard (run under node).
const MAP_TEXT: &str = "{\n \"format\": \"cadcraft-laytrans\",\n \"version\": 1,\n \"pairs\": [\n  {\n   \"from\": \"FURN\",\n   \"to\": \"furn\"\n  },\n  {\n   \"from\": \"WALLS\",\n   \"to\": \"A-WALL\"\n  },\n  {\n   \"from\": \"S-WALL\",\n   \"to\": \"A-WALL\"\n  },\n  {\n   \"from\": \"DIMS\",\n   \"to\": \"A-ANNO-DIMS\"\n  }\n ],\n \"standard\": [\n  {\n   \"name\": \"A-WALL\",\n   \"color\": 30,\n   \"linetype\": \"DASHED\",\n   \"lineweight\": 0.35\n  },\n  {\n   \"name\": \"A-ANNO-DIMS\",\n   \"color\": \"#00ff00\",\n   \"linetype\": \"Continuous\",\n   \"lineweight\": 0.18\n  },\n  {\n   \"name\": \"furn\",\n   \"color\": 8,\n   \"linetype\": \"Continuous\",\n   \"lineweight\": -3\n  }\n ]\n}";

/// -LAYTRANS with a standard from a drawing: equal names pair by themselves, the rest by hand, the map is saved, and
/// Translate is one undo step. The pairs, the counts in the "Translated" line, the map's text and the layer table
/// afterwards are what 0.14.0's `autoPair`, `mapFile` and `translate` give for this drawing under node; the lines'
/// words are the catalog's.
#[test]
fn laytrans_pairs_saves_the_map_and_translates_in_one_undo_step() {
    let mut h = H::load(laytrans_sample());
    {
        let mut l = h.log.borrow_mut();
        l.drawing = Some(("std.dwg".into(), standard_drawing()));
        l.blobs = Some(Vec::new());
    }
    let depth = h.undo_depth();
    h.ty(&["-LAYTRANS"]);
    let menu = h.prompt();
    for word in
        ["Translate layers", "Pair", "Pair equal names (E)", "Unpair", "Standard from a drawing…", "Save map… (M)", "Translate", "Close"]
    {
        assert!(menu.contains(word), "{word:?} is not in {menu:?}");
    }
    assert!(!menu.contains("Load map"), "this host picks no text file, so the option is not offered: {menu:?}");
    h.ty(&["S"]);
    assert!(h.said("Standard from std.dwg: 3 layers."), "{:?}", h.printed());
    h.ty(&["E"]);
    assert!(h.said("  FURN  \u{2192}  furn"), "{:?}", h.printed());
    h.ty(&["P", "walls", "A-WALL", "P", "S-WALL", "A-WALL", "P", "DIMS", " A-ANNO-DIMS "]);
    assert_eq!(h.prompt().split(" [").next(), Some("Translate layers"), "back at the menu after a pair");
    let from = h.mark();
    h.ty(&["?"]);
    assert_eq!(
        h.since(from),
        [
            "Standard: std.dwg",
            "Layers in this drawing",
            "  KEEP  (1 object)",
            "Layers of your standard",
            "  A-WALL",
            "  A-ANNO-DIMS",
            "  furn",
            "Pairs (drawing layer to standard layer)",
            "  FURN  \u{2192}  furn",
            "  WALLS  \u{2192}  A-WALL",
            "  S-WALL  \u{2192}  A-WALL",
            "  DIMS  \u{2192}  A-ANNO-DIMS",
        ]
    );
    h.ty(&["M"]);
    assert!(h.said("Map saved: 4 pairs."), "{:?}", h.printed());
    {
        let l = h.log.borrow();
        let blobs = l.blobs.as_ref().expect("the host takes files");
        assert_eq!(blobs.len(), 1);
        assert_eq!((blobs[0].0.as_str(), blobs[0].2.as_str()), ("layer-map.laymap.json", "application/json"));
        assert_eq!(String::from_utf8_lossy(&blobs[0].1), MAP_TEXT);
    }
    h.ty(&["T"]);
    assert!(h.said("Translated 4 layers: 5 objects moved, 2 new layers made from the standard."), "{:?}", h.printed());
    assert_eq!(h.layer_names(), ["0", "furn", "KEEP", "A-WALL", "A-ANNO-DIMS"]);
    assert_eq!(
        (h.layer_of(1), h.layer_of(2), h.layer_of(3), h.layer_of(4)),
        ("A-WALL".into(), "A-WALL".into(), "A-ANNO-DIMS".into(), "furn".into())
    );
    {
        let d = h.eng.doc();
        let a = d.layers.get("A-WALL").expect("made from the standard");
        assert_eq!((a.color.to_value(), a.linetype.as_deref(), a.lineweight), (json!(30), Some("DASHED"), Some(0.35)));
        assert_eq!(d.layers.get("furn").expect("renamed").color.to_value(), json!(4), "a renamed layer keeps its own look");
        let vp = d.space_map(d.layouts[0].space).and_then(|m| m.get(&9)).cloned().expect("the viewport");
        assert_eq!(vp.extra.get("frz"), Some(&json!(["A-WALL", "KEEP"])));
        assert_eq!(vp.extra.get("lov"), Some(&json!({"A-WALL": {"color": 2}, "furn": {"color": 3}})));
    }
    // the pairs are used up: Translate again has nothing to do, and Enter closes
    h.ty(&["T"]);
    assert!(h.said("Nothing to translate yet: pair at least one layer."), "{:?}", h.printed());
    h.ty(&[""]);
    assert!(h.eng.running().is_none(), "Enter at the menu closes");
    assert_eq!(h.undo_depth(), depth + 1, "one undo step");
    h.ty(&["U"]);
    assert_eq!(h.layer_names(), ["0", "WALLS", "S-WALL", "DIMS", "FURN", "KEEP"], "undo puts every layer back");
    assert_eq!(h.layer_of(1), "WALLS");
}

/// A saved map is loaded for the next drawing: pairs for layers the drawing has, the rest counted, the map's
/// standard taken; another file is refused. The lines are the catalog's, the numbers the reference's rule (a pair is
/// left out when the drawing has no such layer in any capitals).
#[test]
fn laytrans_loads_a_saved_map_and_refuses_another_file() {
    let mut h = H::load(json!({
        "layers": [{"name": "walls", "color": 1}, {"name": "DIMS", "color": 3}, {"name": "Other", "color": 6}],
        "entities": [line("walls", 0), line("DIMS", 1), line("Other", 2)]
    }));
    h.log.borrow_mut().text_file = Some(("office.laymap.json".into(), format!("\u{feff}{MAP_TEXT}").into_bytes()));
    h.ty(&["-LAYTRANS"]);
    assert!(h.prompt().contains("Load map…"), "{:?}", h.prompt());
    assert!(!h.prompt().contains("Save map") && !h.prompt().contains("Standard from"), "{:?}", h.prompt());
    h.ty(&["L"]);
    assert!(h.said("Map loaded: 2 pairs, 2 left out for layers this drawing does not have."), "{:?}", h.printed());
    let from = h.mark();
    h.ty(&["?"]);
    let listed = h.since(from);
    assert_eq!(listed[0], "Standard: office.laymap.json");
    assert!(listed.contains(&"  walls  \u{2192}  A-WALL".to_string()), "the drawing's own spelling of the layer: {listed:?}");
    h.ty(&["T", ""]);
    assert!(h.said("Translated 2 layers: 2 objects moved, 2 new layers made from the standard."), "{:?}", h.printed());
    assert_eq!(h.layer_names(), ["0", "Other", "A-WALL", "A-ANNO-DIMS"]);
    assert_eq!(h.eng.doc().layers.get("A-WALL").expect("made").linetype.as_deref(), Some("DASHED"));

    // not a map: a JSON of another shape, and bytes that are no JSON at all
    for bytes in [b"{\"format\":\"other\",\"version\":1}".to_vec(), vec![0xff, 0xfe, 0x00, b'{'], Vec::new()] {
        h.log.borrow_mut().text_file = Some(("x.json".into(), bytes));
        let from = h.mark();
        h.ty(&["-LAYTRANS", "L", ""]);
        assert_eq!(h.since(from), ["That is not a layer map file."]);
    }
}

/// What Translate refuses or leaves out, with the catalog's lines (the cases of laytrans.mjs "what is refused or
/// skipped"; the counts are the reference's `translate` under node).
#[test]
fn laytrans_says_what_it_refuses_and_what_it_leaves_out() {
    let mut h = H::load(laytrans_sample());
    let depth = h.undo_depth();
    // a layer that is a target and is also translated
    h.ty(&["-LAYTRANS", "P", "WALLS", "S-WALL", "P", "S-WALL", "FURN", "T"]);
    assert!(h.said("Layer FURN is a target of one pair and is also translated by another. Pair each layer once."), "{:?}", h.printed());
    assert_eq!(h.undo_depth(), depth, "nothing changed");
    // a second pair for a layer takes the first one's place; Unpair takes a pair away
    h.ty(&["P", "walls", "A-WALL", "U", "s-wall"]);
    let from = h.mark();
    h.ty(&["?"]);
    let listed = h.since(from);
    assert_eq!(listed.last().map(String::as_str), Some("  WALLS  \u{2192}  A-WALL"), "{listed:?}");
    assert!(!listed.iter().any(|l| l.contains("S-WALL  \u{2192}")), "{listed:?}");
    // a layer the drawing does not have is not paired
    h.ty(&["P", "NOPE"]);
    assert!(h.said("There is no layer called NOPE."), "{:?}", h.printed());
    h.ty(&["U", "WALLS", "P", "KEEP", "K2", "P", "0", "Z", "T", "C"]);
    assert!(
        h.said(
            "Translated 1 layers: 1 objects moved, 1 new layers made from the standard. 1 pairs were left out: layer 0 and Defpoints cannot be translated, and a layer paired with itself, repeated or missing is skipped."
        ),
        "{:?}",
        h.printed()
    );
    assert!(h.eng.running().is_none(), "Close ends the command");
    let d = h.eng.doc();
    let k2 = d.layers.get("K2").expect("made");
    assert_eq!((k2.color.to_value(), k2.linetype.as_deref()), (json!(5), Some("Continuous")), "the source layer's look");
    assert_eq!(d.undo_stack.len(), depth + 1);
}

/// LAYTRANS itself (alias LTR): the host's window when it has one; without one the reference prints its help line,
/// and here the prompts follow it.
#[test]
fn laytrans_opens_the_window_or_asks_on_the_command_line() {
    let mut h = H::load(laytrans_sample());
    h.log.borrow_mut().lt_window = true;
    let from = h.mark();
    h.ty(&["LAYTRANS"]);
    assert_eq!(h.log.borrow().lt_opened, 1);
    assert!(h.since(from).is_empty() && h.eng.running().is_none(), "the window does the work: {:?}", h.printed());
    h.log.borrow_mut().lt_window = false;
    let from = h.mark();
    h.ty(&["LTR"]);
    assert_eq!(
        h.since(from),
        ["Translate the layers of a drawing to a standard: pair them, or load a saved map; objects move, emptied layers go"]
    );
    assert_eq!(h.eng.running(), Some("LAYTRANS"));
    assert!(h.prompt().starts_with("Translate layers ["), "{:?}", h.prompt());
    // with this drawing's own layers as the standard, equal names are the layers themselves: nothing to translate
    h.ty(&["D"]);
    assert!(h.said("Standard: the layers of this drawing"), "{:?}", h.printed());
    h.ty(&["E", "T", ""]);
    assert!(h.said("Nothing to translate yet: pair at least one layer."), "{:?}", h.printed());
    // -LAYTRANS never opens the window
    h.log.borrow_mut().lt_window = true;
    h.ty(&["-LAYTRANS"]);
    assert_eq!(h.log.borrow().lt_opened, 2, "only LAYTRANS and LTR asked for the window");
    assert_eq!(h.eng.running(), Some("-LAYTRANS"));
}

// ---------------------------------------------------------------------------------------- LAYWALK, LAYWALKSEL (FP14.21)

/// The drawing the reference's test has when it reaches LAYWALK (test-cadcraft.mjs, "MW.24 LAYWALK"), with a sheet.
fn laywalk_sample() -> Value {
    json!({
        "layers": [{"name": "Walls"}, {"name": "Doors"}, {"name": "Notes"}, {"name": "Empty1"}, {"name": "Used"}],
        "entities": [
            {"type": "line", "layer": "Walls", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
            {"type": "line", "layer": "Doors", "x1": 0, "y1": 5, "x2": 10, "y2": 5},
            {"type": "line", "layer": "Notes", "x1": 0, "y1": 9, "x2": 10, "y2": 9}
        ],
        "blocks": [
            {"name": "B", "base": {"x": 0, "y": 0}, "entities": [{"type": "line", "layer": "Walls", "x1": 0, "y1": 0, "x2": 1, "y2": 0}]},
            {"name": "B2", "base": {"x": 0, "y": 0}, "entities": [{"type": "line", "layer": "Used", "x1": 0, "y1": 0, "x2": 1, "y2": 0}]}
        ],
        "layouts": [{"name": "S", "paper": {"w": 420, "h": 297, "unit": "mm"}, "entities": [{"type": "line", "layer": "Notes", "x1": 0, "y1": 0, "x2": 5, "y2": 5}]}]
    })
}

/// test-cadcraft.mjs: "LAYWALK without a window prints the counts and changes nothing". The six lines are what
/// 0.14.0's LAYWALK printed for this drawing under node (a stub host with no `layerWalk`).
#[test]
fn laywalk_without_a_window_lists_the_layers_and_changes_nothing() {
    let mut h = H::load(laywalk_sample());
    let depth = h.undo_depth();
    let from = h.mark();
    h.ty(&["LAYWALK"]);
    assert_eq!(
        h.since(from),
        [
            "  0  0 objects \u{b7} 0 in blocks \u{b7} 0 on sheets",
            "  Walls  1 objects \u{b7} 1 in blocks \u{b7} 0 on sheets",
            "  Doors  1 objects \u{b7} 0 in blocks \u{b7} 0 on sheets",
            "  Notes  1 objects \u{b7} 0 in blocks \u{b7} 1 on sheets",
            "  Empty1  0 objects \u{b7} 0 in blocks \u{b7} 0 on sheets  empty",
            "  Used  0 objects \u{b7} 1 in blocks \u{b7} 0 on sheets",
        ]
    );
    assert_eq!(h.undo_depth(), depth);
    assert!(h.eng.running().is_none());
    assert_eq!(h.log.borrow().lw_opened, 1, "the host was asked for its window first");
    // with a window the command only opens it
    h.log.borrow_mut().lw_window = true;
    let from = h.mark();
    h.ty(&["LAYWALK"]);
    assert!(h.since(from).is_empty(), "{:?}", h.since(from));
    assert_eq!(h.log.borrow().lw_opened, 2);
}

/// LAYWALKSEL (laywalk.js read as source): the layers of the picked objects, each once, are marked in the window, and
/// the catalog's line counts them. Nothing picked: nothing said.
#[test]
fn laywalksel_marks_the_layers_of_the_picked_objects() {
    let mut h = H::load(laywalk_sample());
    h.ty(&["LAYWALKSEL"]);
    assert_eq!(h.prompt(), "Select objects: their layers are marked in the Layer walk window:");
    assert!(h.eng.click(P2::new(5.0, 0.0), None, P2::new(5.0, 0.0)), "the line on Walls");
    assert!(h.eng.click(P2::new(5.0, 5.0), None, P2::new(5.0, 5.0)), "the line on Doors");
    h.ty(&[""]);
    assert_eq!(h.log.borrow().lw_marked, vec![vec!["Walls".to_string(), "Doors".to_string()]]);
    assert!(h.said("2 layers marked in the Layer walk window."), "{:?}", h.printed());
    // nothing picked
    let from = h.mark();
    h.ty(&["LAYWALKSEL", ""]);
    assert!(h.since(from).is_empty(), "{:?}", h.since(from));
    assert_eq!(h.log.borrow().lw_marked.len(), 1);
    // objects selected beforehand are taken as they are
    h.log.borrow_mut().selection = vec![1, 3];
    h.ty(&["LAYWALKSEL"]);
    assert_eq!(h.log.borrow().lw_marked.last(), Some(&vec!["Walls".to_string(), "Notes".to_string()]));
}

// ------------------------------------------------------------------------------------------------- KINDLAYER (FP14.22)

fn set_kinds(h: &H, table: Value) {
    let mut patch = cc_cad::Obj::new();
    patch.insert("kindLayers".into(), table);
    h.eng.doc_mut().change("t", |d| d.set_meta(&patch)).expect("set");
}
/// The layer of the last object of a type in the open space.
fn last_layer(h: &H, typ: &str) -> Option<String> {
    h.eng.doc().entities().filter(|e| e.typ() == typ).last().and_then(|e| e.layer.clone())
}

/// test-cadcraft.mjs, "A layer for each kind of new object (MW.71; kind-layers.js)", the cases whose commands this tree
/// has: no table, the table, the layer made once with the table's look, leader, revision cloud, text, copy, back to the
/// current layer, undo. Typed as the reference's test types them.
#[test]
fn new_objects_go_on_the_layer_of_their_kind() {
    let mut h = H::load(json!({}));
    // no table: everything on the current layer, as before
    h.ty(&["L", "0,0", "10,0", ""]);
    h.ty(&["DIMALIGNED", "0,0", "10,0", "5,5"]);
    assert_eq!((last_layer(&h, "line").as_deref(), last_layer(&h, "dim").as_deref()), (Some("0"), Some("0")));
    // the table: typed names, layer made once, with the look the table holds
    set_kinds(
        &h,
        json!({"dimension": {"layer": "A-DIMS", "color": 3}, "hatch": {"layer": "A-HATCH"}, "leader": {"layer": "A-LDR"},
               "text": {"layer": "A-TEXT"}, "cloud": {"layer": "A-CLOUD"}, "centermark": {"layer": "A-CM"}, "centerline": {"layer": "A-CL"}}),
    );
    assert!(!h.eng.doc().layers.contains_key("A-DIMS"), "the table alone does not make the layer");
    h.ty(&["L", "0,20", "10,20", ""]);
    assert_eq!(last_layer(&h, "line").as_deref(), Some("0"), "a line stays on the current layer");
    h.ty(&["DIMALIGNED", "0,0", "10,0", "5,5"]);
    assert_eq!(last_layer(&h, "dim").as_deref(), Some("A-DIMS"));
    assert_eq!(h.eng.doc().layers.get("A-DIMS").map(|l| l.color.to_value()), Some(json!(3)), "layer made with the table's colour");
    assert_eq!(h.eng.doc().current.layer, "0", "the current layer is still 0");
    h.ty(&["DIMALIGNED", "0,0", "20,0", "5,5"]);
    assert_eq!(h.layer_names().iter().filter(|n| *n == "A-DIMS").count(), 1, "the layer is made only once");
    h.ty(&["MLD", "0,0", "20,10", "TYPICAL", ""]);
    assert_eq!(last_layer(&h, "mleader").as_deref(), Some("A-LDR"), "leader on its layer");
    h.ty(&["REVCLOUD", "A", "5", "0,0", "20,10"]);
    assert_eq!(last_layer(&h, "poly").as_deref(), Some("A-CLOUD"), "revision cloud on its layer");
    // copy keeps the layer
    h.ty(&["CO", "ALL", "", "0,0", "100,0", ""]);
    let dims: Vec<String> = h.eng.doc().entities().filter(|e| e.typ() == "dim").filter_map(|e| e.layer.clone()).collect();
    assert_eq!(dims.iter().filter(|l| *l == "A-DIMS").count(), 4, "copied dimensions stay on A-DIMS: {dims:?}");
    assert_eq!(dims.iter().filter(|l| *l == "0").count(), 2, "and the first one's copy on 0: {dims:?}");
    // back to the current layer
    set_kinds(&h, Value::Null);
    h.ty(&["DIMALIGNED", "0,0", "30,0", "5,5"]);
    assert_eq!(last_layer(&h, "dim").as_deref(), Some("0"), "Current layer again: the next dimension is on 0");
    // undo of a dimension: the dimension goes, the layer stays
    set_kinds(&h, json!({"dimension": {"layer": "A-D2"}}));
    let n0 = h.eng.doc().count();
    h.ty(&["DIMALIGNED", "0,0", "40,0", "5,5"]);
    assert_eq!(last_layer(&h, "dim").as_deref(), Some("A-D2"));
    h.eng.doc_mut().undo();
    assert!(
        h.eng.doc().count() == n0 && h.eng.doc().layers.contains_key("A-D2"),
        "undo removes the dimension; the layer made for it stays"
    );
}

/// test-cadcraft.mjs: "hatch on A-HATCH", and the kinds the reference's test reaches through other doors: a text, an
/// attribute definition (a text of no kind: commands.js `ent`, read as source), a viewport, a linked drawing, a picture.
#[test]
fn hatches_texts_viewports_and_linked_drawings_take_their_kind_s_layer() {
    let mut h = H::load(json!({}));
    set_kinds(
        &h,
        json!({"hatch": {"layer": "A-HATCH"}, "text": {"layer": "A-TEXT"}, "xref": {"layer": "XR"}, "picture": {"layer": "IMG"}}),
    );
    h.ty(&["REC", "0,0", "10,10"]);
    h.ty(&["H", "5,5", ""]);
    assert_eq!(last_layer(&h, "hatch").as_deref(), Some("A-HATCH"));
    assert_eq!(last_layer(&h, "poly").as_deref(), Some("0"), "the rectangle is of no kind");
    h.ty(&["TEXT", "0,20", "2.5", "0", "note", ""]);
    assert_eq!(last_layer(&h, "text").as_deref(), Some("A-TEXT"), "{:?}", h.printed());
    let texts = h.eng.doc().entities().filter(|e| e.typ() == "text").count();
    h.ty(&["ATTDEF", "", "TAG", "Prompt", "def", "0,30", "2.5", "0"]);
    {
        let d = h.eng.doc();
        let att: Vec<_> = d.entities().filter(|e| e.typ() == "text" && e.extra.contains_key("attdef")).collect();
        assert_eq!((d.entities().filter(|e| e.typ() == "text").count(), att.len()), (texts + 1, 1), "{:?}", h.printed());
        assert_eq!(att[0].layer.as_deref(), Some("0"), "an attribute definition stays on the current layer");
    }
    // a linked drawing's reference
    h.log.borrow_mut().drawing = Some(("plan.dxf".into(), json!({"entities": [line("0", 0)]})));
    h.ty(&["XATTACH", "0,0"]);
    assert_eq!(last_layer(&h, "insert").as_deref(), Some("XR"), "{:?}", h.printed());
    // a picture: the start of a PNG file is all the attach reads (its size, 4 by 3)
    let mut png = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 4, 0, 0, 0, 3];
    png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    {
        let mut l = h.log.borrow_mut();
        l.drawing = None;
        l.picture = Some(("photo.png".into(), png));
    }
    h.ty(&["IMAGEATTACH", "50,50", "", ""]);
    assert!(h.eng.running().is_none(), "{:?}", h.printed());
    assert_eq!(last_layer(&h, "insert").as_deref(), Some("IMG"), "{:?}", h.printed());
    assert_eq!(h.eng.doc().entities().filter(|e| e.typ() == "insert").count(), 2);

    // MVIEW: the table wins over the old default layer, and the layer made for viewports does not print
    let sheet = json!({"layouts": [{"name": "A-1", "paper": {"w": 420, "h": 297, "unit": "mm", "x0": 0, "y0": 0}, "entities": []}]});
    let mut h = H::load(sheet.clone());
    h.eng.doc_mut().set_space(Some("A-1"));
    h.ty(&["MVIEW", "10,10", "110,110"]);
    assert_eq!(last_layer(&h, "viewport").as_deref(), Some("Viewports"), "no table: the kind's old default; {:?}", h.printed());
    let mut h = H::load(sheet);
    h.eng.doc_mut().set_space(Some("A-1"));
    set_kinds(&h, json!({"viewport": {"layer": "VP-NOPRINT", "plot": false}}));
    h.ty(&["MVIEW", "10,10", "110,110"]);
    assert_eq!(last_layer(&h, "viewport").as_deref(), Some("VP-NOPRINT"));
    let d = h.eng.doc();
    assert!(!d.layers.get("VP-NOPRINT").expect("made").plot, "the layer made for viewports does not print");
    assert!(!d.layers.contains_key("Viewports"), "the old default layer is not made beside it");
}

/// KINDLAYER (dims-ors-cmd.js read as source): the table is listed, a kind is asked for by its word (the option's own
/// letters are the whole word, as in the reference: `DImension`), then its layer; one undo step. The lines are the
/// catalog's `kindlayers.*` filled as the command fills them. The reference's command line also takes a short form
/// nobody defined (`DI`, optionkeys.js `guessOption`); this tree's command line has no such rule yet, so the word is
/// typed in full here, as a script types it there.
#[test]
fn kindlayer_lists_the_table_and_sets_one_kind() {
    let mut h = H::load(json!({}));
    let depth = h.undo_depth();
    let from = h.mark();
    h.ty(&["KINDLAYER"]);
    assert_eq!(
        h.since(from),
        [
            "Dimensions: Current layer",
            "Leaders: Current layer",
            "Text: Current layer",
            "Tables: Current layer",
            "Hatches: Current layer",
            "Revision clouds: Current layer",
            "Layout viewports: Current layer",
            "Center marks: Current layer",
            "Centerlines: Current layer",
            "Images: Current layer",
            "External references: Current layer",
        ]
    );
    // (the command line shows an option's letters beside its word only when the word does not begin with them)
    assert_eq!(
        h.prompt(),
        "Kind to change [Dimensions/Leaders/Text/Tables/Hatches/Revision clouds (CLoud)/Layout viewports (VIewport)/Center marks (CEntermark)/Centerlines/Images (PIcture)/External references (XRef)]:"
    );
    h.ty(&["dimension"]);
    assert_eq!(h.prompt(), "Layer for new objects of this kind (empty: current layer):");
    h.ty(&[" A-DIMS "]);
    assert!(h.said("New Dimensions go on A-DIMS."), "{:?}", h.printed());
    assert!(h.eng.running().is_none());
    assert_eq!(h.undo_depth(), depth + 1, "one undo step");
    assert_eq!(h.eng.doc().meta.get("kindLayers"), Some(&json!({"dimension": {"layer": "A-DIMS"}})));
    // the table is used at once
    h.ty(&["DIMALIGNED", "0,0", "10,0", "5,5"]);
    assert_eq!(last_layer(&h, "dim").as_deref(), Some("A-DIMS"));
    // a name a file would refuse changes nothing; the kind's word in full is taken too, and the alias
    let depth = h.undo_depth();
    h.ty(&["LAYERBYKIND", "hatch", "a/b"]);
    assert!(h.said("That layer name cannot be used."), "{:?}", h.printed());
    assert_eq!(h.undo_depth(), depth);
    // the next listing shows the layer; Enter at the layer prompt keeps the layer shown as the default
    let from = h.mark();
    h.ty(&["KINDLAYER", "Dimensions"]);
    assert_eq!(h.since(from)[0], "Dimensions: A-DIMS");
    assert_eq!(h.prompt(), "Layer for new objects of this kind (empty: current layer) <A-DIMS>:");
    h.ty(&[""]);
    assert!(h.since(from).contains(&"New Dimensions go on A-DIMS.".to_string()), "{:?}", h.since(from));
    // a blank answer puts the kind back on the current layer
    h.ty(&["KINDLAYER", "DIMENSION", " "]);
    assert!(h.said("New Dimensions go on Current layer."), "{:?}", h.printed());
    assert!(h.eng.doc().meta.get("kindLayers").is_none_or(Value::is_null), "the last kind cleared: no table");
    // Enter at the kind prompt ends the command and changes nothing
    let depth = h.undo_depth();
    h.ty(&["KINDLAYER", ""]);
    assert!(h.eng.running().is_none() && h.undo_depth() == depth);
    // a kind whose layer is "not printed" keeps that when the layer is renamed here
    set_kinds(&h, json!({"viewport": {"layer": "V", "plot": false}}));
    h.ty(&["KINDLAYER", "viewport", "V2"]);
    assert_eq!(h.eng.doc().meta.get("kindLayers"), Some(&json!({"viewport": {"layer": "V2", "plot": false}})));
}

/// test-cadcraft.mjs: "round trips of the table: DXF R12, DXF 2000, DWG 2000–2018" and "a drawing with no table writes
/// no record and reads back with none". The table is the reference test's.
#[test]
fn the_kind_table_travels_in_dxf_and_dwg() {
    let table = json!({
        "dimension": {"layer": "A-DIMS", "color": 3, "lt": "DASHED"}, "hatch": {"layer": "A-HATCH"},
        "viewport": {"layer": "Vp \u{fc}n\u{ef}", "plot": false}, "xref": {"layer": "XR"}, "picture": {"layer": "IMG"},
        "centermark": {"layer": "CM"}
    });
    let want = Value::Object(cc_cad::kindlayers::clean_kind_layers(&table).expect("a table"));
    let load = |v: &Value| {
        let mut d = Doc::new();
        d.load(v);
        d
    };
    let mut src = load(&json!({"entities": [{"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 5, "y2": 5}]}));
    let mut patch = cc_cad::Obj::new();
    patch.insert("kindLayers".into(), table);
    src.change("t", |d| d.set_meta(&patch)).expect("set");
    let dwg = |d: &Doc, v: &str| {
        let opts = cc_io_cad::dwg_save::SaveOpts {
            version: v.into(),
            created_ms: Some(1_791_720_000_000.0),
            guid_sequence: true,
            ..cc_io_cad::dwg_save::SaveOpts::default()
        };
        let s = cc_io_cad::dwg_save::save_dwg(d, &opts).expect("saves");
        let tag = String::from_utf8_lossy(&s.bytes[..6]).into_owned();
        let m = cc_io_dwg::read_dwg(&s.bytes, &cc_io_dwg::ReadOpts::default());
        cc_io_cad::import_dwg(&m, &tag).expect("reads back")
    };
    let mut files: Vec<(String, Value)> = Vec::new();
    for (label, text) in [
        ("DXF R12", cc_io_cad::dxf_write::write_dxf(&src).expect("R12 saves").0),
        ("DXF 2000", cc_io_cad::dxf2000::write_dxf2000(&src).expect("2000 saves").0),
    ] {
        assert!(text.contains("CADCRAFT_KINDLAYERS"), "{label}: the block was not written");
        files.push((label.to_string(), cc_io_cad::dxf_read::read_dxf(&text).expect("reads back")));
    }
    for (key, _) in cc_io_cad::dwg_save::DWG_VERSIONS {
        files.push((format!("DWG {key}"), dwg(&src, key)));
    }
    assert_eq!(files.len(), 8);
    for (label, input) in &files {
        let back = load(input);
        assert_eq!(back.meta.get("kindLayers"), Some(&want), "{label}: the table comes back as set");
        assert_eq!(back.count(), 1, "{label}: the drawing itself is unchanged");
    }
    // no table: no record
    let none = load(&json!({"entities": [{"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1}]}));
    let text = cc_io_cad::dxf2000::write_dxf2000(&none).expect("2000 saves").0;
    assert!(!text.contains("CADCRAFT_KINDLAYERS"));
    assert!(!load(&cc_io_cad::dxf_read::read_dxf(&text).expect("reads back")).meta.contains_key("kindLayers"));
    assert!(!load(&dwg(&none, "2018")).meta.contains_key("kindLayers"));
}

// ------------------------------------------------------------------------------------------------- -LINETYPE (FP14.24)

/// -LINETYPE (layertools.js `linetypePrompts`, read as source; test-cadcraft.mjs runs it as `LINETYPE`, `center`): the
/// linetype new objects get, asked on the command line; LINETYPE itself is the Linetype manager's where the host has
/// one (0.14.0, MW.316). The lines are the catalog's.
#[test]
fn linetype_asks_on_the_command_line_and_opens_the_manager_where_there_is_one() {
    let mut h = H::load(json!({}));
    h.ty(&["-LINETYPE"]);
    assert_eq!(h.prompt(), "Enter linetype for new objects (ByLayer, ByBlock, a name, ? to list) <ByLayer>:");
    assert_eq!(h.log.borrow().lt_manager_opened, 0, "-LINETYPE never asks for the manager");
    let from = h.mark();
    h.ty(&["?"]);
    let list = h.since(from).join("");
    assert!(
        list.starts_with("ByLayer, ByBlock, Continuous, DASHED, DASHED2, DASHEDX2, HIDDEN, ")
            && list.ends_with(", DIVIDE, DIVIDE2, DIVIDEX2"),
        "{list}"
    );
    h.ty(&["nope"]);
    assert!(h.said("There is no linetype called nope. Type ? for the list."), "{:?}", h.printed());
    h.ty(&["center"]);
    assert!(h.said("New objects get the linetype CENTER."), "{:?}", h.printed());
    assert_eq!(h.eng.doc().current.linetype.as_deref(), Some("CENTER"));
    assert!(h.eng.running().is_none());
    h.ty(&["L", "0,0", "10,0", ""]);
    assert_eq!(h.eng.doc().entities().last().and_then(|e| e.lt.clone()), Some(Some("CENTER".to_string())), "a new line takes it");
    // LINETYPE: the typed prompts where there is no manager …
    h.ty(&["LINETYPE"]);
    assert_eq!(h.log.borrow().lt_manager_opened, 1);
    assert_eq!(h.prompt(), "Enter linetype for new objects (ByLayer, ByBlock, a name, ? to list) <CENTER>:");
    h.ty(&["bylayer"]);
    assert!(h.said("New objects get the linetype ByLayer."), "{:?}", h.printed());
    assert_eq!(h.eng.doc().current.linetype, None);
    // … and the manager where there is one, while -LINETYPE still asks
    h.log.borrow_mut().lt_manager = true;
    let from = h.mark();
    h.ty(&["LINETYPE"]);
    assert!(h.eng.running().is_none() && h.since(from).is_empty(), "the manager does the work");
    assert_eq!(h.log.borrow().lt_manager_opened, 2);
    h.ty(&["-LINETYPE"]);
    assert_eq!(h.eng.running(), Some("-LINETYPE"));
    assert_eq!(h.log.borrow().lt_manager_opened, 2);
    h.ty(&["byblock"]);
    assert_eq!(h.eng.doc().current.linetype.as_deref(), Some("ByBlock"));
}

// ------------------------------------------------------------------------------- layer filters inside filters (FP14.25)

/// The drawing of the reference's test of filters inside filters (`tests/tools/cadcraft-test/laytrans.mjs`).
fn filters_sample() -> Value {
    json!({"layers": [
        {"name": "A-WALL", "color": 1, "on": true}, {"name": "A-WALL-FIRE", "color": 1, "on": true}, {"name": "A-DOOR", "color": 2, "on": true},
        {"name": "S-BEAM", "color": 1, "on": true}, {"name": "A-WALL-OFF", "color": 1, "on": false}
    ]})
}

/// -LAYERFILTER with 0.14.0's filters inside filters: Inside puts a filter inside another, the list is the tree with
/// each filter's count of the layers that pass its rule and every rule above it, Match prints those layers, and what
/// the reference refuses is refused with the catalog's line. The counts and the layers are the reference's
/// `filterTree` and `matchingLayers` for the same filters under node; the command itself is this tree's own (the
/// reference's filters are worked from its Layers panel).
#[test]
fn layerfilter_puts_a_filter_inside_another() {
    let mut h = H::load(filters_sample());
    // name, pattern, colour, linetype, on, frozen, locked, plot: Save asks what it always asked
    h.ty(&["-LAYERFILTER", "S", "Arch", "A-*", "", "", "", "", "", ""]);
    h.ty(&["-LAYERFILTER", "S", "Red", "", "1", "", "", "", "", ""]);
    h.ty(&["-LAYERFILTER", "S", "Deep", "*FIRE", "", "", "", "", "", ""]);
    h.ty(&["-LAYERFILTER", "S", "On", "", "", "", "Y", "", "", ""]);
    assert!(h.eng.running().is_none(), "Save ends after its eight answers");
    let depth = h.undo_depth();
    h.ty(&["-LAYERFILTER", "I", "red"]);
    assert_eq!(h.prompt(), "Inside filter <Top level>:");
    let from = h.mark();
    h.ty(&["arch"]);
    assert_eq!(h.undo_depth(), depth + 1, "one undo step");
    // the list after the move: Red under Arch
    assert_eq!(
        h.since(from),
        ["Arch: 4 of 6 layers match", "  Red: 3 of 6 layers match", "Deep: 1 of 6 layers match", "On: 5 of 6 layers match"]
    );
    h.ty(&["-LAYERFILTER", "I", "Deep", "Red"]);
    let from = h.mark();
    h.ty(&["-LAYERFILTER", "?"]);
    let tree = ["Arch: 4 of 6 layers match", "  Red: 3 of 6 layers match", "    Deep: 1 of 6 layers match", "On: 5 of 6 layers match"];
    assert_eq!(h.since(from), [tree, tree].concat(), "the command lists the filters when it starts, and ? lists them again");
    // Match: the layers that pass the filter's own rule and every rule above it
    let from = h.mark();
    h.ty(&["-LAYERFILTER", "M", "Red"]);
    assert_eq!(h.since(from)[4..], ["A-WALL", "A-WALL-FIRE", "A-WALL-OFF"]);
    // what is refused: inside itself, inside one of its own filters, inside a filter that is not there
    let depth = h.undo_depth();
    for (name, parent) in [("Arch", "Deep"), ("Red", "red"), ("Red", "Nope")] {
        let from = h.mark();
        h.ty(&["-LAYERFILTER", "I", name, parent]);
        assert_eq!(h.since(from)[4..], ["A filter cannot be inside itself or inside one of its own filters."], "{name} inside {parent}");
    }
    assert_eq!(h.undo_depth(), depth, "a refusal changes nothing");
    // Save again keeps the filter where it is; Enter at Inside moves it to the top
    h.ty(&["-LAYERFILTER", "S", "red", "", "1", "", "", "", "", ""]);
    assert_eq!(cc_cad::layerfilters::parent_of(&h.eng.doc(), "Red").as_deref(), Some("Arch"));
    h.ty(&["-LAYERFILTER", "I", "Deep", ""]);
    assert_eq!(cc_cad::layerfilters::parent_of(&h.eng.doc(), "Deep"), None);
    h.ty(&["U"]);
    assert_eq!(cc_cad::layerfilters::parent_of(&h.eng.doc(), "Deep").as_deref(), Some("Red"), "undo puts it back inside");
    // deleting a filter moves the filters inside it up one level
    h.ty(&["-LAYERFILTER", "D", "Red"]);
    assert_eq!(cc_cad::layerfilters::parent_of(&h.eng.doc(), "Deep").as_deref(), Some("Arch"));
}

/// laytrans.mjs: "DXF 2000: the nesting comes back" and "DWG 2018: …" (here every version this tree writes): the
/// filters travel with their parents, and a file's parents are cleaned when they are read.
#[test]
fn nested_filters_travel_in_dxf_and_dwg() {
    use cc_cad::layerfilters::{Inside, clean_rule, matching_named, parent_of, save, save_in};
    let load = |v: &Value| {
        let mut d = Doc::new();
        d.load(v);
        d
    };
    let mut d = load(&filters_sample());
    d.change("LAYER FILTER", |d| {
        save(d, "Arch", &clean_rule(&json!({"pattern": "A-*"}))).expect("saved");
        save_in(d, "On", &clean_rule(&json!({"on": true})), Inside::Filter("Arch")).expect("saved");
        Ok(())
    })
    .expect("a change");
    let mut files: Vec<(String, Value)> = vec![
        ("DXF R12".into(), cc_io_cad::dxf_read::read_dxf(&cc_io_cad::dxf_write::write_dxf(&d).expect("R12 saves").0).expect("reads back")),
        (
            "DXF 2000".into(),
            cc_io_cad::dxf_read::read_dxf(&cc_io_cad::dxf2000::write_dxf2000(&d).expect("2000 saves").0).expect("reads back"),
        ),
    ];
    for (key, _) in cc_io_cad::dwg_save::DWG_VERSIONS {
        let opts = cc_io_cad::dwg_save::SaveOpts {
            version: key.into(),
            created_ms: Some(1_791_720_000_000.0),
            guid_sequence: true,
            ..cc_io_cad::dwg_save::SaveOpts::default()
        };
        let s = cc_io_cad::dwg_save::save_dwg(&d, &opts).expect("saves");
        let tag = String::from_utf8_lossy(&s.bytes[..6]).into_owned();
        let m = cc_io_dwg::read_dwg(&s.bytes, &cc_io_dwg::ReadOpts::default());
        files.push((format!("DWG {key}"), cc_io_cad::import_dwg(&m, &tag).expect("reads back")));
    }
    assert_eq!(files.len(), 8);
    for (label, input) in &files {
        let b = load(input);
        assert_eq!(parent_of(&b, "On").as_deref(), Some("Arch"), "{label}: the nesting comes back");
        let mut m = matching_named(&b, "On");
        m.sort();
        assert_eq!(m, ["A-DOOR", "A-WALL", "A-WALL-FIRE"], "{label}");
    }
}
