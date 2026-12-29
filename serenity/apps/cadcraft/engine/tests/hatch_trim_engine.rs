//! TRIM on a hatch through the engine (hatch-trim.js `trimHatchAt`, commands.js `trim`: CadCraft 0.17.0).

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::geom::Bounds;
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
        Some(1)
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
#[test]
fn trim_cuts_a_hatch_at_the_pick() {
    let (mut eng, log) = engine();
    eng.doc_mut().load(&serde_json::json!({
        "entities": [
            { "type": "hatch", "loops": [[0, 0, 10, 0, 10, 10, 0, 10]] },
            { "type": "line", "x1": 5, "y1": -1, "x2": 5, "y2": 11 },
        ],
    }));
    eng.run("TRIM");
    eng.click(P2::new(2.0, 5.0), None, P2::new(2.0, 5.0));
    let done = log.borrow().printed.iter().any(|l| l.contains("hatchtrim.done"));
    assert!(done, "{:?}", log.borrow().printed);
    let loops = eng.doc().get(1).map(|e| e.to_value()["loops"].clone());
    assert_eq!(loops, Some(serde_json::json!([[5, 0, 10, 0, 10, 10, 5, 10]])));
}
