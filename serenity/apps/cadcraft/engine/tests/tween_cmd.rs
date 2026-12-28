//! TWEEN (`tween-cmd.js`, CadCraft 0.17.0) through the command line against the JavaScript. `tests/data/tween_cmd_oracle.json`:
//! `node twc_oracle.mjs` runs the real command (`commands.js` `lookup('TWEEN').fn`) with scripted answers on a drawing of lines, an
//! arc, a circle and a text: the objects it added, what it printed (catalog keys, the catalog being empty), the prompts' defaults and
//! options, and a second run on the same session (what it kept). Expected values are the JavaScript's.
use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad_geom::geom::Bounds;
use cc_cad_geom::pick::{dist_to_entity, in_window};
use cc_engine::{Engine, Host, Lang};
use cc_geom::P2;
use serde_json::{Value, json};

#[derive(Default)]
struct Log {
    printed: Vec<String>,
    prompts: Vec<String>,
    selection: Vec<u64>,
}
struct Stub(Rc<RefCell<Log>>);
impl Host for Stub {
    fn print(&mut self, s: &str) {
        self.0.borrow_mut().printed.push(s.into());
    }
    fn prompt(&mut self, s: &str) {
        self.0.borrow_mut().prompts.push(s.into());
    }
    fn cursor(&self) -> Option<P2> {
        Some(P2::new(0.0, 0.0))
    }
    fn shift(&self) -> bool {
        false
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
    fn preview(&mut self, _ents: Vec<cc_cad::entity::Entity>) {}
    fn zoom_extents(&mut self) {}
    fn zoom_window(&mut self, _a: P2, _b: P2, _exact: bool) {}
}

/// A point on each object of the drawing, by id.
fn on(id: u64) -> P2 {
    match id {
        1 => P2::new(5.0, 0.0),
        2 => P2::new(5.0, 12.0),
        3 => P2::new(5.0, 21.0),
        4 => P2::new(30.0 + 5.0 * 0.75_f64.cos(), 5.0 * 0.75_f64.sin()),
        5 => P2::new(60.0, 60.0),
        _ => P2::new(36.0, 40.0),
    }
}

fn strip(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("id");
        o.remove("key");
    }
    v
}
fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

/// One run of TWEEN on the engine: the steps typed or clicked; what it printed with `tween.` keys and the objects added.
fn run(eng: &mut Engine, log: &Rc<RefCell<Log>>, steps: &[Value], have: usize) -> (Vec<String>, Vec<Value>) {
    log.borrow_mut().printed.clear();
    eng.text("TWEEN");
    for s in steps {
        let (kind, arg) = (s[0].as_str().unwrap(), &s[1]);
        if kind == "pick" {
            let p = on(arg.as_u64().unwrap());
            eng.click(p, None, p);
        } else {
            eng.text(arg.as_str().unwrap());
        }
    }
    let printed = log.borrow().printed.iter().filter(|p| p.starts_with("tween.")).cloned().collect();
    let all = eng.doc().all();
    (printed, all.iter().skip(have).map(|e| strip(e.to_value())).collect())
}

#[test]
fn tween_command_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/tween_cmd_oracle.json")).unwrap();
    for sc in d["out"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap();
        let mut doc = Doc::new();
        doc.load(&d["drawing"]);
        let have = doc.count();
        let log = Rc::new(RefCell::new(Log::default()));
        let mut eng = Engine::new(doc, Box::new(Stub(Rc::clone(&log))), Lang::new(&Value::Null));
        let (printed, ents) = run(&mut eng, &log, sc["steps"].as_array().unwrap(), have);
        assert_eq!(
            json!(printed),
            sc["r1"]["printed"].as_array().map(|a| json!(a.iter().map(|s| s.as_str().unwrap().to_string()).collect::<Vec<_>>())).unwrap(),
            "{name} printed"
        );
        same(&json!(ents), &sc["ents"], &format!("{name} added"));
        // a second run, answering Enter to the count: the last count, rule, refit and tolerance are the defaults
        let second = [json!(["pick", 1]), json!(["pick", 2]), json!(["type", ""])];
        let (printed2, ents2) = run(&mut eng, &log, &second, have + ents.len());
        assert_eq!(printed2.len(), sc["r2"]["printed"].as_array().unwrap().len(), "{name} printed (second run)");
        same(&json!(ents2), &sc["ents2"], &format!("{name} added (second run)"));
        let undo: Vec<String> = eng.doc().undo_stack.iter().map(|s| s.label.clone()).collect();
        assert_eq!(json!(undo), sc["undo"], "{name} undo labels");
    }
}
