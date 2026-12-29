//! Reactors through the engine: the interpreter's `vlr-` functions with the engine's react-watch (MW.789).

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::geom::Bounds;
use cc_engine::lisp::AppFile;
use cc_engine::{Engine, Host, Lang};
use cc_geom::P2;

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
fn count(eng: &Engine) -> usize {
    eng.doc().entities().count()
}

// Reactors (lisp/reactors.js + react-watch.js, MW.789): the callbacks run after a command, in the order react-watch.js `after`
// builds the events (commandWillStart, one event per changed object, then commandEnded), and inside that command's undo step.
#[test]
fn reactors_hear_a_command_and_its_objects() {
    let (mut eng, log) = engine();
    load(
        &mut eng,
        "(defun cs (r p) (princ (strcat \"<start \" (car p) \">\"))) \
         (defun ce (r p) (princ (strcat \"<end \" (car p) \">\"))) \
         (defun oa (r p) (princ \"<added>\")) \
         (defun c:RX () (vlr-command-reactor nil '((:vlr-commandWillStart . cs) (:vlr-commandEnded . ce))) (vlr-acdb-reactor nil '((:vlr-objectAppended . oa))) (princ))",
    );
    eng.text("RX");
    let n = log.borrow().printed.len();
    eng.text("CIRCLE");
    eng.text("0,0");
    eng.text("2");
    assert!(!eng.busy());
    let out: String = log.borrow().printed[n..].concat();
    let (a, b, c) = (out.find("<start CIRCLE>"), out.find("<added>"), out.find("<end CIRCLE>"));
    assert!(a.is_some() && b.is_some() && c.is_some(), "{out}");
    assert!(a < b && b < c, "{out}");
    assert_eq!(count(&eng), 1);
    // the callbacks' work is the command's own step: one Undo takes the circle
    let n = log.borrow().printed.len();
    eng.run("U");
    assert_eq!(count(&eng), 0);
    assert!(!log.borrow().printed[n..].concat().contains("<end"), "Undo reports nothing");
}
