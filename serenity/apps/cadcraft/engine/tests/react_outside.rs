//! `Engine::react_outside` listening to the drawing (react-watch.js `doc.on`): a change made with no command running reaches the reactors.
use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::geom::Bounds;
use cc_engine::lisp::AppFile;
use cc_engine::{Engine, Host, Lang};
use cc_geom::P2;
use serde_json::json;

#[derive(Default)]
struct Log {
    printed: Vec<String>,
    selection: Vec<u64>,
}
struct Stub(Rc<RefCell<Log>>);
impl Host for Stub {
    fn print(&mut self, s: &str) {
        self.0.borrow_mut().printed.push(s.into());
    }
    fn prompt(&mut self, _s: &str) {}
    fn cursor(&self) -> Option<P2> {
        None
    }
    fn selection(&self) -> Vec<u64> {
        self.0.borrow().selection.clone()
    }
    fn set_selection(&mut self, ids: &[u64]) {
        self.0.borrow_mut().selection = ids.to_vec();
    }
    fn pick_at(&self, _doc: &Doc, _p: P2) -> Option<u64> {
        None
    }
    fn pick_window(&self, _doc: &Doc, _w: &Bounds, _crossing: bool) -> Vec<u64> {
        Vec::new()
    }
    fn preview(&mut self, _ents: Vec<Entity>) {}
    fn zoom_extents(&mut self) {}
    fn zoom_window(&mut self, _a: P2, _b: P2, _exact: bool) {}
}

fn engine() -> (Engine, Rc<RefCell<Log>>) {
    let log = Rc::new(RefCell::new(Log::default()));
    (Engine::new(Doc::new(), Box::new(Stub(Rc::clone(&log))), Lang::default()), log)
}
fn load(eng: &mut Engine, text: &str) {
    eng.lisp_load(vec![AppFile { name: "t.lsp".into(), text: text.into(), kind: "lsp".into() }], "APPLOAD");
}

// react-watch.js `doc.on`: a change made with no command running (a grip drag, the properties panel) reaches the reactors through the drawing's
// event subscription; with no change, and for a drawing that was opened, nothing is told.
#[test]
fn a_change_with_no_command_running_is_told_to_the_reactors() {
    let (mut eng, log) = engine();
    load(&mut eng, "(defun oa (r p) (princ \"<added>\")) (defun c:RX () (vlr-acdb-reactor nil '((:vlr-objectAppended . oa))) (princ))");
    eng.text("RX");
    assert!(!eng.react_outside(), "nothing happened yet");
    let n = log.borrow().printed.len();
    eng.doc_mut()
        .change("GRIP", |d| d.add(Entity::from_value(&json!({ "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 1 }))).map(|_| ()))
        .unwrap();
    assert!(eng.react_outside(), "a change outside any command");
    while eng.busy() {
        eng.pump();
    }
    assert!(log.borrow().printed[n..].concat().contains("<added>"), "{:?}", &log.borrow().printed[n..]);
    assert!(!eng.react_outside(), "the same change is not told twice");
    // a drawing opened is not a change to tell
    let n = log.borrow().printed.len();
    eng.doc_mut().load(&json!({ "layers": [{ "name": "0", "color": 7 }], "entities": [{ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 5, "y2": 5 }] }));
    assert!(!eng.react_outside());
    assert!(!log.borrow().printed[n..].concat().contains("<added>"));
    // pump() listens too
    eng.doc_mut()
        .change("GRIP", |d| d.add(Entity::from_value(&json!({ "type": "line", "x1": 0, "y1": 0, "x2": 2, "y2": 2 }))).map(|_| ()))
        .unwrap();
    let n = log.borrow().printed.len();
    eng.pump();
    while eng.busy() {
        eng.pump();
    }
    assert!(log.borrow().printed[n..].concat().contains("<added>"));
}
