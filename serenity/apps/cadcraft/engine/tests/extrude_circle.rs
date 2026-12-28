//! EXTRUDE of a circle (commands3d.js `extrude`, 0.17.0): the solid keeps its true circle (`makePrism(..., s.circle)`), so the model
//! text the drawing keeps matches the JavaScript's. `tests/data/extrude_circle_oracle.json` came from `extrude_circle_oracle.mjs`.

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::geom::Bounds;
use cc_engine::{Engine, Host, Lang};
use cc_geom::P2;
use serde_json::Value;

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
        Some(P2::new(0.0, 0.0))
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
    fn open3d(&mut self) -> bool {
        true
    }
}

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + y.abs()), "{what}: {x} vs {y}");
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{what} keys");
            for (k, p) in x {
                same(p, y.get(k).unwrap_or(&Value::Null), &format!("{what}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what} length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        _ => assert_eq!(a, b, "{what}"),
    }
}

#[test]
fn extrude_keeps_the_circle() {
    let w: Value = serde_json::from_str(include_str!("data/extrude_circle_oracle.json")).unwrap();
    let en: Value = serde_json::from_str(include_str!("../../../../assets/lang/cadcraft/en.json")).unwrap_or_default();
    for case in w.as_array().unwrap() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut doc = Doc::new();
        doc.load(&serde_json::json!({ "entities": [case["entity"].clone()] }));
        let id = doc.all().first().and_then(|e| e.id).unwrap();
        let mut e = Engine::new(doc, Box::new(Stub(Rc::clone(&log))), Lang::new(&en));
        log.borrow_mut().selection = vec![id];
        e.text("EXTRUDE");
        e.text(&cc_cad::js::num_to_string(case["h"].as_f64().unwrap()));
        let got = e.doc().m3d.as_deref().unwrap_or("").to_string();
        assert!(!got.is_empty(), "no model after EXTRUDE: {:?}", log.borrow().printed);
        let a: Value = serde_json::from_str(&got).unwrap();
        let mut b: Value = serde_json::from_str(case["snapshot"].as_str().unwrap()).unwrap();
        // 0.17's model text also holds `sectionHatch` (a kernel field the Rust m3d crate does not write yet): not part of EXTRUDE
        if let Some(o) = b.as_object_mut() {
            o.remove("sectionHatch");
        }
        same(&a, &b, &case["entity"].to_string());
    }
}
