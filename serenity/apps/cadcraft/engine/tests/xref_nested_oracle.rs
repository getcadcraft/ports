//! xref_nested.rs (xref-nested.js; CadCraft 0.17.0) against the JavaScript. `tests/data/xref_nested_oracle.json` was made by
//! `node tests/xref_nested_oracle.mjs <0.17.0 app dir> > tests/data/xref_nested_oracle.json`: eight expansions, thirteen link loads
//! (nested, missing, circles, depth, overlay, by path, refused), a load that asks for files, nine repairs from a folder, set_kind and
//! mark_missing steps, the pure helpers, and every column of the panel's sort in both directions.

use std::collections::HashMap;

use cc_cad::{Block, Doc};
use cc_engine::cmd::xref::attach_xref;
use cc_engine::cmd::xref_nested::*;
use cc_engine::lang::Lang;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{what}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what}: length\n{a}\n{b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(
                x.keys().collect::<std::collections::BTreeSet<_>>(),
                y.keys().collect::<std::collections::BTreeSet<_>>(),
                "{what}: keys\n{a}\n{b}"
            );
            for (k, p) in x {
                same(p, &y[k], &format!("{what}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{what}"),
    }
}

fn lang() -> Lang {
    Lang::new(&json!({ "xref.units": "{a}>{b}x{scale}" }))
}
fn way_of(v: &Value) -> WayEntry {
    WayEntry {
        file_name: v["fileName"].as_str().unwrap_or("").to_string(),
        path: v["path"].as_str().map(str::to_string),
        link_name: v["linkName"].as_str().map(str::to_string),
    }
}
struct World {
    files: Value,
}
impl World {
    fn entry(&self, name: &str, path: Option<&str>) -> Entry {
        Entry { drawing: self.files[name].clone(), file_name: name.to_string(), path: path.map(str::to_string), ifc: None }
    }
    /// pool(names): file key → entry with the path /lib/<name>
    fn pool(&self, names: &Value) -> HashMap<String, Entry> {
        names
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).map(|n| (file_key(n), self.entry(n, Some(&format!("/lib/{n}"))))).collect())
            .unwrap_or_default()
    }
}
fn node_json(n: &Node) -> Value {
    json!({ "name": n.name, "short": n.short, "top": n.top, "level": n.level, "overlay": n.overlay, "state": n.state, "unused": n.unused, "path": n.path,
            "found": n.found, "refs": n.refs, "children": n.children.iter().map(node_json).collect::<Vec<_>>() })
}
fn tree_json(d: &Doc) -> Value {
    Value::Array(xref_tree(d).iter().map(node_json).collect())
}
fn dump(d: &Doc) -> Value {
    json!({
        "blocks": d.blocks.values().map(|b| json!({ "name": b.name, "base": { "x": b.base.x, "y": b.base.y }, "xref": b.xref.clone().unwrap_or(Value::Null),
            "ents": b.entities.iter().map(|e| { let v = e.to_value(); json!([v["type"], v["layer"], v.get("block").cloned().unwrap_or(Value::Null)]) }).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        "layers": d.layers.keys().collect::<Vec<_>>(),
        "undo": d.undo_stack.len(),
    })
}
fn host(ents: &Value, source: &str) -> Doc {
    let mut d = Doc::new();
    d.load(&json!({ "layers": [{ "name": "0", "color": 7 }], "entities": ents, "meta": { "source": source } }));
    d
}
fn missing_json(m: &[MissingLink]) -> Value {
    Value::Array(
        m.iter()
            .map(|m| {
                let mut o = json!({ "name": m.name, "path": m.path });
                if let Some(i) = &m.ifc {
                    o["ifc"] = i.clone();
                }
                o
            })
            .collect(),
    )
}
fn loaded_json(r: &Loaded) -> Value {
    if let Some(c) = &r.refused {
        return json!({ "refused": c, "circles": [], "missing": [], "deep": [] });
    }
    let a = r.attached.as_ref().unwrap();
    json!({ "name": a.name, "scale": a.scale, "note": a.note, "layers": a.layers, "blocks": a.blocks, "circles": r.circles, "missing": missing_json(&r.missing), "deep": r.deep })
}
fn t(k: &str, v: &[(&str, String)]) -> String {
    // the reference's test words: the key and its variables as JSON, in the order the call gives them
    let o: serde_json::Map<String, Value> = v
        .iter()
        .map(|(a, b)| {
            (
                (*a).to_string(),
                match *a {
                    "max" => json!(b.parse::<u64>().unwrap_or(0)),
                    _ => json!(b),
                },
            )
        })
        .collect();
    format!("{k} {}", Value::Object(o))
}

#[test]
fn expansions() {
    let w: Value = serde_json::from_str(include_str!("data/xref_nested_oracle.json")).unwrap();
    let world = World { files: w["files"].clone() };
    for c in w["expand"].as_array().unwrap() {
        let chain: Vec<WayEntry> = c["chain"].as_array().unwrap().iter().map(way_of).collect();
        let pool = world.pool(&c["pool"]);
        let mut find = |p: &str, _w: Option<&WayEntry>, _i: Option<&Value>| pool.get(&file_key(p)).cloned();
        let has_find = !c["pool"].is_null();
        let r = expand_links(
            &world.files[c["drawing"].as_str().unwrap()],
            &chain,
            c["base"].as_u64().unwrap() as usize,
            if has_find { Some(&mut find) } else { None },
            c["byName"].as_bool().unwrap(),
        );
        let got = json!({ "circles": r.circles, "missing": missing_json(&r.missing), "deep": r.deep, "drawing": r.drawing });
        same(&got, &c["r"], &format!("expand {}", c["name"]));
    }
}

#[test]
fn loads_and_trees() {
    let w: Value = serde_json::from_str(include_str!("data/xref_nested_oracle.json")).unwrap();
    let world = World { files: w["files"].clone() };
    let lg = lang();
    for c in w["loads"].as_array().unwrap() {
        let label = c["label"].as_str().unwrap();
        let mut d = host(&c["ents"], c["source"].as_str().unwrap());
        let got: Value = if label == "three loads" {
            let all = json!(["Plan.dxf", "Survey.dxf", "Site.dxf", "Over.dxf"]);
            let mut out = Vec::new();
            for (name, pool) in [(None, all.clone()), (None, json!(["Plan.dxf", "Survey.dxf"])), (Some("Plan"), all)] {
                let p = world.pool(&pool);
                let mut find = |path: &str, _w: Option<&WayEntry>, _i: Option<&Value>| p.get(&file_key(path)).cloned();
                let o = LoadOpts { find: Some(&mut find), by_name: true, ..LoadOpts::default() };
                out.push(loaded_json(&load_link(&mut d, name, &world.entry("Plan.dxf", None), o, &lg).unwrap()));
            }
            Value::Array(out)
        } else {
            let o = &c["opts"];
            let pool = world.pool(&o["pool"]);
            let mut find = |path: &str, _w: Option<&WayEntry>, _i: Option<&Value>| pool.get(&file_key(path)).cloned();
            let lo = LoadOpts {
                find: if o["pool"].is_null() { None } else { Some(&mut find) },
                by_name: o["byName"].as_bool().unwrap_or(false),
                host_path: o["hostPath"].as_str().map(str::to_string),
                save_path: o["savePath"].as_str().map(str::to_string),
                overlay: o["overlay"].as_bool(),
                change: None,
            };
            let r = load_link(&mut d, c["name"].as_str(), &world.entry(c["entry"].as_str().unwrap(), c["entryPath"].as_str()), lo, &lg)
                .unwrap();
            same(&json!(nested_lines(&r, &t)), &c["lines"], &format!("{label} lines"));
            loaded_json(&r)
        };
        same(&got, &c["r"], &format!("{label} result"));
        same(&dump(&d), &c["dump"], &format!("{label} dump"));
        same(&tree_json(&d), &c["tree"], &format!("{label} tree"));
    }
}

#[test]
fn asking_for_files() {
    let w: Value = serde_json::from_str(include_str!("data/xref_nested_oracle.json")).unwrap();
    let world = World { files: w["files"].clone() };
    let lg = lang();
    let entry = world.entry("Plan.dxf", None);
    for (key, gives) in [("asking", true), ("asking2", false)] {
        let c = &w[key];
        let mut d = host(&json!([]), "Host.dxf");
        let mut rounds: Vec<Value> = Vec::new();
        let mut sources: HashMap<String, Entry> = HashMap::new();
        let mut ask = |missing: &[MissingLink]| -> Vec<Entry> {
            rounds.push(missing_json(missing));
            if !gives {
                return Vec::new();
            }
            match rounds.len() {
                1 => vec![world.entry("Survey.dxf", None), world.entry("Over.dxf", None)],
                2 => vec![Entry { file_name: "site.dxf".into(), ..world.entry("Site.dxf", None) }],
                _ => Vec::new(),
            }
        };
        let r =
            load_asking(&mut d, None, &entry, &AskOpts { by_name: true, ..AskOpts::default() }, Some(&mut ask), &mut sources, &lg).unwrap();
        same(&loaded_json(&r), &c["r"], key);
        same(&Value::Array(rounds), &c["rounds"], &format!("{key} rounds"));
        same(&dump(&d), &c["dump"], &format!("{key} dump"));
        same(&tree_json(&d), &c["tree"], &format!("{key} tree"));
        if gives {
            let mut k: Vec<&String> = sources.keys().collect();
            k.sort();
            assert_eq!(json!(k), c["sources"]);
        }
    }
}

#[test]
fn repairs() {
    let w: Value = serde_json::from_str(include_str!("data/xref_nested_oracle.json")).unwrap();
    let world = World { files: w["files"].clone() };
    let lg = lang();
    for c in w["repair"].as_array().unwrap() {
        let label = c["label"].as_str().unwrap();
        let mut d = host(&json!([]), "Host.dxf");
        let all = json!(["Plan.dxf", "Survey.dxf", "Site.dxf", "Over.dxf"]);
        let pool = world.pool(&if c["setup"] == "missingSite" { json!(["Plan.dxf", "Survey.dxf"]) } else { all });
        {
            let mut find = |p: &str, _w: Option<&WayEntry>, _i: Option<&Value>| pool.get(&file_key(p)).cloned();
            let o = LoadOpts { find: Some(&mut find), by_name: true, ..LoadOpts::default() };
            load_link(&mut d, None, &world.entry("Plan.dxf", None), o, &lg).unwrap();
        }
        if c["setup"] == "unloaded" {
            let b = d.blocks.get("Plan").unwrap().clone();
            d.change("XREF", |d| {
                d.define_block_owned(Block {
                    entities: Default::default(),
                    xref: Some(json!({ "path": "sub/Plan.dxf", "loaded": false })),
                    ..b
                })
            })
            .unwrap();
        }
        same(&tree_json(&d), &c["before"], &format!("{label} before"));
        let paths: Vec<String> = c["paths"].as_array().unwrap().iter().filter_map(|p| p.as_str().map(str::to_string)).collect();
        let mut reads: Vec<String> = Vec::new();
        let mut sources: HashMap<String, Entry> = HashMap::new();
        if c["withSrc"] == true {
            sources.insert("Plan".into(), world.entry("Plan.dxf", None));
        }
        let mut read = |p: &str, _i: Option<&Value>| -> Option<(Value, String)> {
            reads.push(p.to_string());
            let k = file_key(p);
            w["files"].as_object()?.iter().find(|(f, _)| file_key(f) == k).map(|(f, v)| (v.clone(), f.clone()))
        };
        let r = repair_from_files(
            &mut d,
            &paths,
            &mut read,
            &|p| format!("saved:{p}"),
            &|p| format!("full:{p}"),
            &mut sources,
            true,
            None,
            &lg,
        )
        .unwrap();
        same(&json!({ "repaired": r.repaired, "total": r.total, "circles": r.circles }), &c["r"], &format!("{label} result"));
        same(&json!(reads), &c["reads"], &format!("{label} reads"));
        same(&tree_json(&d), &c["after"], &format!("{label} after"));
        same(&dump(&d), &c["dump"], &format!("{label} dump"));
        let mut k: Vec<&String> = sources.keys().collect();
        k.sort();
        assert_eq!(json!(k), c["sources"], "{label} sources");
    }
}

#[test]
fn kinds_and_marks() {
    let w: Value = serde_json::from_str(include_str!("data/xref_nested_oracle.json")).unwrap();
    let world = World { files: w["files"].clone() };
    let lg = lang();
    let mut d = host(&json!([]), "Host.dxf");
    let pool = world.pool(&json!(["Plan.dxf", "Survey.dxf", "Site.dxf", "Over.dxf"]));
    let mut find = |p: &str, _w: Option<&WayEntry>, _i: Option<&Value>| pool.get(&file_key(p)).cloned();
    load_link(&mut d, None, &world.entry("Plan.dxf", None), LoadOpts { find: Some(&mut find), by_name: true, ..LoadOpts::default() }, &lg)
        .unwrap();
    for s in w["kinds"]["steps"].as_array().unwrap() {
        let name = s["name"].as_str().unwrap();
        let r = set_kind(&mut d, name, s["ov"].as_bool().unwrap()).unwrap();
        assert_eq!(json!(r), s["r"], "set_kind {name}");
        same(&d.blocks.get(name).and_then(|b| b.xref.clone()).unwrap_or(Value::Null), &s["b"], "xref record");
        assert_eq!(json!(d.undo_stack.len()), s["undo"]);
    }
    for n in ["Plan", "Plan", "Nope", "Door"] {
        mark_missing(&mut d, n).unwrap();
    }
    same(&dump(&d), &w["kinds"]["dump"], "kinds dump");
    same(&tree_json(&d), &w["kinds"]["tree"], "kinds tree");
}

#[test]
fn pure_helpers() {
    let w: Value = serde_json::from_str(include_str!("data/xref_nested_oracle.json")).unwrap();
    for c in w["pure"]["fileKey"].as_array().unwrap() {
        assert_eq!(file_key(c[0].as_str().unwrap_or("")), c[1].as_str().unwrap());
    }
    for c in w["pure"]["keptPath"].as_array().unwrap() {
        assert_eq!(kept_path(c[0].as_str(), c[1].as_str().unwrap()), c[2].as_str().unwrap());
    }
    for c in w["pure"]["bestFile"].as_array().unwrap() {
        let p: Vec<String> = c[0].as_array().unwrap().iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        assert_eq!(best_file(&p, c[1].as_str().unwrap()).as_deref(), c[2].as_str(), "{c}");
    }
    for c in w["pure"]["hostEntry"].as_array().unwrap() {
        let mut d = Doc::new();
        d.meta.insert("source".into(), c[0].clone());
        let got: Vec<Value> = host_entry(&d, c[1].as_str())
            .iter()
            .map(|e| {
                let mut o = json!({ "fileName": e.file_name });
                if let Some(p) = &e.path {
                    o["path"] = json!(p);
                }
                o
            })
            .collect();
        same(&json!(got), &c[2], "hostEntry");
    }
}

#[test]
fn sorting_every_column() {
    let w: Value = serde_json::from_str(include_str!("data/xref_nested_oracle.json")).unwrap();
    let world = World { files: w["files"].clone() };
    let lg = lang();
    let mut d = host(&json!([{ "type": "insert", "layer": "0", "x": 0, "y": 0, "block": "Plan|Survey" }]), "Host.dxf");
    for (n, names) in [("Plan.dxf", json!(["Plan.dxf", "Survey.dxf", "Site.dxf", "Over.dxf"])), ("A.dxf", json!(["A.dxf", "B.dxf"]))] {
        let pool = world.pool(&names);
        let mut find = |p: &str, _w: Option<&WayEntry>, _i: Option<&Value>| pool.get(&file_key(p)).cloned();
        load_link(&mut d, None, &world.entry(n, None), LoadOpts { find: Some(&mut find), by_name: true, ..LoadOpts::default() }, &lg)
            .unwrap();
    }
    load_link(&mut d, None, &world.entry("Over.dxf", None), LoadOpts { by_name: true, ..LoadOpts::default() }, &lg).unwrap();
    let tree = xref_tree(&d);
    let rows = flat_tree(&tree);
    same(&json!(rows.iter().map(|r| node_json(r)).collect::<Vec<_>>()), &w["sort"]["rows"], "rows");
    for c in w["sort"]["sorted"].as_array().unwrap() {
        let col = c["c"].as_str().unwrap();
        let text = |n: &Node, col: &str| format!("{col}:{}", n.level % 2);
        let got: Vec<&str> = sort_rows(&rows, col, c["d"].as_i64().unwrap() as i32, Some(&text)).iter().map(|n| n.name.as_str()).collect();
        assert_eq!(json!(got), c["r"], "sort {col} {}", c["d"]);
    }
}

#[test]
fn old_attach_is_unchanged() {
    // attach_xref (0.16 form) still names layers and parts the same way after the 0.17.0 options were added
    let mut d = Doc::new();
    let src = cc_engine::cmd::xref::XSource::from_value(
        &json!({ "layers": [{ "name": "0" }, { "name": "W" }], "entities": [{ "type": "line", "layer": "W", "x1": 0, "y1": 0, "x2": 1, "y2": 0 }] }),
    );
    let r = d.change("XATTACH", |d| attach_xref(d, src, "C:\\x\\Plan.dwg", None, &lang())).unwrap();
    assert_eq!((r.name.as_str(), r.layers, r.blocks), ("Plan", 1, 0));
    assert_eq!(d.blocks.get("Plan").and_then(|b| b.xref.clone()), Some(json!({ "path": "C:\\x\\Plan.dwg", "loaded": true })));
}
