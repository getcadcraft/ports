//! cmd/stdlib_cmd.rs (stdlib.js `installStandard`: STEELMEMBER and PARTSLIST, CadCraft 0.17.0) against the JavaScript.
//! `tests/data/stdlib_cmd_oracle.json` was made by `node tests/stdlib_cmd_oracle.mjs <0.17.0 app dir> > tests/data/stdlib_cmd_oracle.json`: the
//! same lines typed into the JavaScript Engine over a stub host (no catalog: the printed lines are the catalog keys), the objects drawn and the
//! solids made read back. Numbers are compared to 1e-9 (relative).

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_engine::{Engine, Host, Lang};
use cc_geom::P2;
use serde_json::{Value, json};

struct Stub(Rc<RefCell<Vec<String>>>);
impl Host for Stub {
    fn print(&mut self, s: &str) {
        self.0.borrow_mut().push(s.into());
    }
    fn prompt(&mut self, _: &str) {}
    fn cursor(&self) -> Option<P2> {
        Some(P2::new(0.0, 0.0))
    }
    fn selection(&self) -> Vec<u64> {
        Vec::new()
    }
    fn set_selection(&mut self, _: &[u64]) {}
    fn pick_at(&self, _: &Doc, _: P2) -> Option<u64> {
        None
    }
    fn pick_window(&self, _: &Doc, _: &cc_cad_geom::geom::Bounds, _: bool) -> Vec<u64> {
        Vec::new()
    }
    fn preview(&mut self, _: Vec<Entity>) {}
    fn zoom_extents(&mut self) {}
    fn zoom_window(&mut self, _: P2, _: P2, _: bool) {}
}

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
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
                if let Some(q) = y.get(k) {
                    same(p, q, &format!("{path}.{k}"));
                }
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

fn part(x: f64, ty: &str, std: &str, size: &str, len: &str, mat: &str, kg: f64) -> Value {
    json!({ "type": "insert", "block": "B", "layer": "0", "x": x, "y": 0, "sx": 1, "sy": 1, "rot": 0,
        "attrs": { "CC-PART-TYPE": ty, "CC-PART-STD": std, "CC-PART-SIZE": size, "CC-PART-LENGTH": len, "CC-PART-MATERIAL": mat, "CC-WEIGHT-KG": kg } })
}
fn with_parts() -> Doc {
    let mut d = Doc::new();
    d.load(&json!({ "layers": [{ "name": "0", "color": 7 }], "blocks": [{ "name": "B", "entities": [] }], "entities": [
        part(0.0, "Hex head screw", "ISO 4017", "M10 × 30", "30", "Steel", 0.025), part(20.0, "Hex head screw", "ISO 4017", "M10 × 30", "30", "Steel", 0.025),
        part(40.0, "Hex nut", "ISO 4032", "M10", "", "Steel", 0.01), part(60.0, "W shape", "AISC", "W12x26", "3000", "A992", 120.0)] }));
    d
}

fn run(doc: Doc, lines: &[&str]) -> (Engine, Vec<String>) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut eng = Engine::new(doc, Box::new(Stub(Rc::clone(&log))), Lang::new(&json!({})));
    for l in lines {
        eng.text(l);
    }
    let printed = log.borrow().clone();
    (eng, printed)
}

fn solids(eng: &Engine) -> Value {
    let m = cc_io_cad::m3dmodel::model_of(&eng.doc(), "");
    let mut out = Vec::new();
    if let Some(root) = m.root() {
        for (_, inst) in root.insts.iter() {
            let Some(d) = m.defs.get(&inst.def) else { continue };
            let i = cc_m3d::solids::solid_info(d);
            let Some(b) = m.bbox(&inst.def, &inst.m) else { continue };
            out.push(json!({ "name": d.name, "closed": i.closed, "volume": i.volume.map(f64::abs), "faces": i.faces, "min": b.min, "max": b.max }));
        }
    }
    Value::Array(out)
}

fn ents(eng: &Engine, from: usize) -> Value {
    Value::Array(
        eng.doc()
            .all()
            .iter()
            .skip(from)
            .map(|e| {
                let mut v = e.to_value();
                if let Some(o) = v.as_object_mut() {
                    o.remove("id");
                    o.remove("key");
                }
                v
            })
            .collect(),
    )
}

#[test]
fn partslist_like_the_javascript() {
    let w: Value = serde_json::from_str(include_str!("data/stdlib_cmd_oracle.json")).unwrap();
    let (_, log) = run(Doc::new(), &["PARTSLIST"]);
    assert_eq!(json!(log), w["parts_none"]["log"]);
    for (name, lines, th) in [
        ("parts_default", vec!["PARTSLIST", "0,-500", ""], None),
        ("parts_height", vec!["PARTSLIST", "10,-20", "4"], None),
        ("parts_cancel", vec!["PARTSLIST", ""], None),
        ("parts_texth", vec!["PARTSLIST", "0,0", ""], Some(5.0)),
    ] {
        let mut d = with_parts();
        if let Some(h) = th {
            d.current.text_height = h;
        }
        let (u0, n0) = (d.undo_stack.len(), d.count());
        let (eng, log) = run(d, &lines);
        assert_eq!(json!(log), w[name]["log"], "{name} log");
        assert_eq!(eng.doc().undo_stack.len() - u0, w[name]["steps"].as_u64().unwrap() as usize, "{name} steps");
        assert_eq!(eng.doc().count() - n0, w[name]["added"].as_u64().unwrap() as usize, "{name} added");
        same(&ents(&eng, n0), &w[name]["ents"], name);
    }
    let mut d = with_parts();
    d.meta.insert("units".into(), json!("inches"));
    d.meta.insert("lunits".into(), json!(4));
    let (eng, log) = run(d, &["PARTSLIST", "0,0", ""]);
    assert_eq!(json!(log), w["parts_units"]["log"]);
    same(&ents(&eng, 4), &w["parts_units"]["ents"], "parts_units");
}

#[test]
fn steelmember_like_the_javascript() {
    let w: Value = serde_json::from_str(include_str!("data/stdlib_cmd_oracle.json")).unwrap();
    for (name, lines, inches) in [
        ("beam", vec!["STEELMEMBER", "W12x26", "0,0", "6000,0"], false),
        ("beam_inches", vec!["STEELMEMBER", "W12x26", "0,0", "240,0"], true),
        ("beam_diagonal", vec!["STEELMEMBER", "w8x10", "10,20", "3010,4020"], false),
        ("column", vec!["STEELMEMBER", "HSS6x6x1/4", "C", "1000,1000", "3000"], false),
        ("column_zero", vec!["STEELMEMBER", "W12x26", "C", "0,0", "0"], false),
        ("unknown", vec!["STEELMEMBER", "W99x1"], false),
        ("remembered", vec!["STEELMEMBER", "HSS6x6x1/4", "0,0", "1000,0", "STEELMEMBER", "", "0,500", "1000,500"], false),
        ("start_cancel", vec!["STEELMEMBER", "W12x26", ""], false),
    ] {
        let mut d = Doc::new();
        if inches {
            d.meta.insert("units".into(), json!("inches"));
        }
        let u0 = d.undo_stack.len();
        let (eng, log) = run(d, &lines);
        assert_eq!(json!(log), w[name]["log"], "{name} log");
        assert_eq!(eng.doc().undo_stack.len() - u0, w[name]["steps"].as_u64().unwrap() as usize, "{name} steps");
        same(&solids(&eng), &w[name]["solids"], name);
    }
}
