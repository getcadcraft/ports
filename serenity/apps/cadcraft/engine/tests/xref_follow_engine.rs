//! xref-session.js `follow` through the engine: an in-place edit of an xref (CadCraft 0.17.0).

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
// xref-session.js `Doc.editHooks.add(follow)`: in an in-place edit of an xref, what a command draws on a layer of the host
// drawing goes into the link's layers in the same undo step.
#[test]
fn a_command_in_a_link_edit_draws_on_the_links_layers() {
    let (mut eng, _log) = engine();
    eng.doc_mut().load(&serde_json::json!({
        "entities": [{ "type": "insert", "block": "Plan", "x": 0, "y": 0, "layer": "0" }],
        "layers": [{ "name": "Plan|Walls", "color": 1 }, { "name": "Foo", "color": 4 }],
        "blocks": [{ "name": "Plan", "base": { "x": 0, "y": 0 }, "xref": { "src": "plan.dwg" },
            "entities": [{ "type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0, "layer": "Plan|Walls" }] }],
    }));
    let opened = cc_io_cad::xref_session::open_link_edit(&mut eng.doc_mut(), 1, "Walls").unwrap();
    assert!(opened.is_some());
    eng.doc_mut()
        .change("LAYER", |d| {
            let mut st = d.layer_state();
            st.current = "Foo".into();
            d.set_layer_state(&st)
        })
        .unwrap();
    eng.run("CIRCLE");
    eng.text("0,0");
    eng.text("2");
    let doc = eng.doc();
    let layers: Vec<Option<String>> = doc.model().filter(|e| e.to_value()["type"] == "circle").map(|e| e.layer.clone()).collect();
    assert_eq!(layers.len(), 1);
    assert!(layers.iter().all(|l| l.as_deref().is_some_and(|l| l.starts_with("Plan|"))), "{layers:?}");
}
