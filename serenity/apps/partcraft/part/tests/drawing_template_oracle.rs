//! drawing-border.js and drawing-template.js (0.17.0) against the JS:
//! `node tests/oracle_js/drawing_template.mjs <partcraft-0.17.0>/app > tests/data/drawing_template_oracle.json`.
//! A message is its catalog key in the JS (i18n is not started there), and in Rust a key the catalog lacks comes back as itself.

mod p1common;

use cc_part::drawing_border as db;
use cc_part::drawing_template as dt;
use cc_part::jv;
use p1common::{report, same};
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/drawing_template_oracle.json");

fn res(r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": e }),
    }
}
fn opt(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}
fn keys(v: &Value) -> Vec<String> {
    v.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
}
fn pos(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

struct Mem(HashMap<String, String>);
impl dt::Storage for Mem {
    fn get_item(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_item(&mut self, key: &str, value: &str) -> bool {
        self.0.insert(key.into(), value.into());
        true
    }
}

#[test]
fn border_and_template() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad: Vec<String> = Vec::new();
    // ---- drawing-border.js
    let mut ok_b = Value::Null;
    for (i, c) in root["border"].as_array().unwrap().iter().enumerate() {
        if let Some(g) = c.get("gen").and_then(Value::as_str) {
            let lines: Vec<Value> = match g {
                "lines6001" => (0..6001).map(|_| json!([0, 0, 1, 1, 0])).collect(),
                "lines6000" => (0..6000).map(|i| json!([i, 0, 1, 1, i % 2])).collect(),
                _ => vec![json!([0, 0, 1, 1, 0])],
            };
            let texts: Vec<Value> =
                if g == "texts201" { (0..201).map(|_| json!({"x": 0, "y": 0, "size": 3, "text": "a"})).collect() } else { vec![] };
            let b = json!({"name": "A3 frame", "w": 420, "h": 297, "lines": lines, "texts": texts});
            let r = db::read_border(&b);
            let n = r.as_ref().map_or(0.0, |r| r["lines"].as_array().map_or(0.0, |a| a.len() as f64));
            let sum = r
                .as_ref()
                .map_or(0.0, |r| r["lines"].as_array().unwrap().iter().map(|g| g[0].as_f64().unwrap() + g[4].as_f64().unwrap()).sum());
            same(
                &json!({"ok": c["ok"], "n": c["n"], "sum": c["sum"]}),
                &json!({"ok": r.is_some(), "n": n, "sum": sum}),
                &format!("border[{i}] {g}"),
                &mut bad,
            );
            continue;
        }
        let got = opt(db::read_border(&c["b"]));
        if i == 0 {
            ok_b = got.clone();
        }
        same(&c["r"], &got, &format!("border[{i}]"), &mut bad);
    }
    let vals = json!({"title": "Bracket", "drawn_by": null, "date": 5});
    for (i, c) in root["fill"].as_array().unwrap().iter().enumerate() {
        let text = c["text"].as_str().unwrap();
        same(&c["plain"], &json!(db::fill_fields(text, &vals, None)), &format!("fill[{i}] plain {text}"), &mut bad);
        let look = |k: &str| match k {
            "param:p" => Some("P!".to_string()),
            "prop:q" => Some(String::new()),
            _ => None,
        };
        same(&c["looked"], &json!(db::fill_fields(text, &vals, Some(&look))), &format!("fill[{i}] looked {text}"), &mut bad);
    }
    for (i, c) in root["place"].as_array().unwrap().iter().enumerate() {
        let (w, h) = (pos(c, "W"), pos(c, "H"));
        if i + 1 == root["place"].as_array().unwrap().len() {
            same(&c["r"], &opt(db::place_border(&Value::Null, w, h, &vals, None)), "place null", &mut bad);
            continue;
        }
        same(&c["same"], &json!(db::same_shape(420.0, 297.0, w, h)), &format!("place[{i}] same"), &mut bad);
        let look = |k: &str| (k == "prop:Mass x").then(|| "M".to_string());
        same(&c["r"], &opt(db::place_border(&ok_b, w, h, &vals, Some(&look))), &format!("place[{i}]"), &mut bad);
    }
    // ---- templates
    // `part::read_drawing` has no `readViewSet` (drawing-model.js, slice P2's): the settings, sheet orientation, margins, border and
    // revision table of a template are checked there in the JS and not here, so the cases that carry any of them are not compared.
    let needs_view_set = |raw: &Value| {
        let o = raw.get("fromDrawing").filter(|d| d.is_object()).unwrap_or(raw);
        o.is_object()
            && (["portrait", "margins", "border", "revTable", "projection", "textHeight", "autoTable", "units"]
                .iter()
                .any(|k| jv::truthy(o.get(*k)))
                || o["settings"].as_object().is_some_and(|s| !s.is_empty()))
    };
    let mut skipped = 0;
    let mut tpls = Vec::new();
    for (i, c) in root["template"].as_array().unwrap().iter().enumerate() {
        if needs_view_set(&c["raw"]) {
            skipped += 1;
            if !c["r"].is_null() {
                tpls.push(c["r"].clone());
            }
            continue;
        }
        let got = if let Some(d) = c["raw"].get("fromDrawing") {
            if d.is_string() { opt(dt::from_drawing(&json!({}), "")) } else { opt(dt::from_drawing(d, "From drawing")) }
        } else {
            opt(dt::read_template(&c["raw"]))
        };
        same(&c["r"], &got, &format!("template[{i}]"), &mut bad);
        if !c["r"].is_null() {
            tpls.push(c["r"].clone());
        }
    }
    for (i, c) in root["apply"].as_array().unwrap().iter().enumerate() {
        let mut d = c["d"].clone();
        dt::apply_template(&mut d, &c["tpl"]);
        same(&c["a"], &d, &format!("apply[{i}]"), &mut bad);
        if keys(&d) != c["keys"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect::<Vec<_>>() {
            bad.push(format!("apply[{i}] key order {:?} != {}", keys(&d), c["keys"]));
        }
    }
    for (i, c) in root["neu"].as_array().unwrap().iter().enumerate() {
        let mut d = c["d"].clone();
        dt::new_from_template(&mut d, &c["tpl"]);
        same(&c["n"], &d, &format!("new[{i}]"), &mut bad);
        if keys(&d) != c["keys"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect::<Vec<_>>() {
            bad.push(format!("new[{i}] key order {:?} != {}", keys(&d), c["keys"]));
        }
    }
    for (i, c) in root["work"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &json!(dt::has_work(&c["d"])), &format!("work[{i}] {}", c["d"]), &mut bad);
    }
    for (i, c) in root["list"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &json!(dt::read_list(&c["raw"])), &format!("list[{i}]"), &mut bad);
    }
    for (i, c) in root["file"].as_array().unwrap().iter().enumerate() {
        let got = res(dt::read_file_text(c["text"].as_str().unwrap()).map(Value::Array));
        same(&c["r"], &got, &format!("file[{i}]"), &mut bad);
    }
    let want = root["file_text"].as_array().unwrap();
    let input = root["file_text_in"].as_array().unwrap();
    same(&want[0], &json!(dt::to_file_text(&[])), "file_text empty", &mut bad);
    same(&want[1], &json!(dt::to_file_text(input)), "file_text list", &mut bad);
    for (i, c) in root["user"].as_array().unwrap().iter().enumerate() {
        let mut m = Mem(HashMap::new());
        for kv in c["init"].as_array().unwrap() {
            m.0.insert(kv[0].as_str().unwrap().into(), kv[1].as_str().unwrap().into());
        }
        same(&c["r"], &json!(dt::load_user(Some(&m))), &format!("user[{i}]"), &mut bad);
    }
    {
        let s = &root["save"];
        let mut m = Mem(HashMap::new());
        let list = s["in"].as_array().unwrap();
        same(&s["ok"], &json!(dt::save_user(list, Some(&mut m))), "save ok", &mut bad);
        same(&s["text"], &json!(m.0.get(dt::STORE_KEY)), "save text", &mut bad);
        same(&s["noStore"], &json!(dt::save_user(list, None)), "save none", &mut bad);
    }
    let c = &root["consts"];
    same(&c["ext"], &json!(dt::FILE_EXT), "ext", &mut bad);
    same(&c["key"], &json!(dt::STORE_KEY), "key", &mut bad);
    same(&c["setting"], &json!(dt::SETTING_KEYS), "setting keys", &mut bad);
    same(&c["title"], &json!(dt::TITLE_KEYS), "title keys", &mut bad);
    same(&c["maxTemplates"], &json!(dt::MAX_TEMPLATES), "max templates", &mut bad);
    same(&c["maxName"], &json!(dt::MAX_NAME), "max name", &mut bad);
    same(&c["maxCad"], &json!(dt::MAX_CAD_ENTITIES), "max cad", &mut bad);
    eprintln!("{skipped} template cases need readViewSet and were not compared");
    report("drawing_template", &bad);
}

#[test]
fn border_from_svg_and_model() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in root["svg"].as_array().unwrap().iter().enumerate() {
        if c.get("r").is_none() {
            continue;
        }
        let name = c["name"].as_str().unwrap();
        let got = res(dt::border_from_svg(
            c["len"].as_u64().unwrap() as usize,
            &root["svgs"][name],
            pos(c, "W"),
            pos(c, "H"),
            &format!("svg {name}"),
        ));
        same(&c["r"], &got, &format!("svg[{i}] {name}"), &mut bad);
    }
    // a file over the limit and a page-less one answer without reading anything
    same(
        &json!({"err": "draw.border.err.big"}),
        &res(dt::border_from_svg(dt::MAX_BYTES + 1, &json!({}), 420.0, 297.0, "")),
        "svg big",
        &mut bad,
    );
    for (i, c) in root["model"].as_array().unwrap().iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let got = res(dt::border_from_model(&root["models"][name], pos(c, "W"), pos(c, "H"), &format!("m {name}")));
        same(&c["r"], &got, &format!("model[{i}] {name} {}", c["W"]), &mut bad);
    }
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| -> Vec<Value> {
        vec![
            json!({"type": "LINE", "layer": "0", "start": {"x": x0, "y": y0}, "end": {"x": x1, "y": y0}}),
            json!({"type": "LINE", "layer": "0", "start": {"x": x1, "y": y0}, "end": {"x": x1, "y": y1}}),
        ]
    };
    let _ = rect;
    for (i, c) in root["gen"].as_array().unwrap().iter().enumerate() {
        let (kind, n) = (c["kind"].as_str().unwrap(), c["n"].as_u64().unwrap() as usize);
        let mut es: Vec<Value> = Vec::new();
        for i in 0..n {
            let j = (i % 400) as f64;
            match kind {
                "lines" => es.push(json!({"type": "LINE", "layer": "0", "start": {"x": j, "y": 0}, "end": {"x": j, "y": 10 + (i % 7)}})),
                "words" => es.push(
                    json!({"type": "TEXT", "layer": "0", "value": format!("t{i}"), "height": 2, "insert": {"x": (i % 300) as f64, "y": 5}}),
                ),
                "entities" => es.push(json!({"type": "POINT", "layer": "0"})),
                "arcs" => es.push(json!({"type": "CIRCLE", "layer": "0", "center": {"x": (i % 300) as f64, "y": 5}, "radius": 1})),
                _ => {}
            }
        }
        if kind == "minsert" {
            es.push(json!({"type": "MINSERT", "layer": "0", "block": "A", "insert": {"x": 0, "y": 0}, "cols": n, "rows": 1, "colSpacing": 1, "rowSpacing": 1}));
        }
        if kind == "entities" {
            es.push(json!({"type": "LINE", "layer": "0", "start": {"x": 0, "y": 0}, "end": {"x": 10, "y": 10}}));
        }
        let m = json!({"header": {"INSUNITS": 4}, "blocks": [{"name": "*Model_Space", "entities": es}, {"name": "A", "entities": [{"type": "LINE", "layer": "0", "start": {"x": 0, "y": 0}, "end": {"x": 1, "y": 1}}]}]});
        let got = match dt::border_from_model(&m, 420.0, 297.0, "gen") {
            Err(e) => json!({"err": e}),
            Ok(r) => {
                let lines = r["border"]["lines"].as_array().unwrap();
                let sum: f64 = lines.iter().map(|g| (0..5).map(|k| g[k].as_f64().unwrap()).sum::<f64>()).sum();
                json!({"ok": {"lines": lines.len(), "texts": r["border"]["texts"].as_array().unwrap().len(), "scale": r["scale"], "left": r["left"], "sum": sum}})
            }
        };
        same(&c["r"], &got, &format!("gen[{i}] {kind} {n}"), &mut bad);
    }
    let _ = jv::num(0.0);
    report("border_from_svg_and_model", &bad);
}
