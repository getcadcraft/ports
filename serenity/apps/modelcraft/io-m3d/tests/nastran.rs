//! nastran/index.js (`number`, `cards`, `readBdf`, `real`, `writeBdf`, `surfaceGroups`) and io/nastran-io.js (`importBdf`,
//! `exportBdf`) against the JavaScript's own results.
//!
//! The oracle: `tests/data/nastran_oracle.json`, written by `node gen-nas.mjs` (a script that imports
//! `modelcraft-0.16.0/app/nastran/index.js` and `io/nastran-io.js` and runs them): 28 bulk data texts (small, large, free field,
//! tabs, CR / CRLF lines, a continuation, reals as `1.5-3` and `1.D+2`, repeated and zero ids, unknown cards with odd names,
//! `BEGIN BULK` in odd places, midside nodes complete and incomplete on CTETRA / CPENTA / CHEXA, shells with midside nodes,
//! 49 / 51 / 60 solids (the one-body-each and outer-face paths, some numbered inside out), 120 tetrahedra) and bytes (NUL, a
//! byte order mark, a bad UTF-8 byte), 33 strings for `number`, 196 reals at four widths (zero, ties, tiny, huge, NaN), 23
//! writer inputs, 18 read-then-write round trips, imports and exports of models (boxes, a mirrored placement, pentagon /
//! hexagon / L faces cut by earcut, repeated points, slivers, a box 1e-10 in size, imported files placed again).
//! Errors compare by their text (the JavaScript throws the catalog key with its fills; the page shows `t(key, fills)`).

use cc_io_m3d::nastran::{
    BdfOut, Format, Material, OutElement, Prop, cards, number, read_bdf, read_bdf_text, real, surface_groups, write_bdf,
};
use cc_io_m3d::nastran_io::{export_bdf, import_bdf};
use cc_m3d::Model;
use serde_json::{Map, Value, json};

mod common;
use common::{mesh_summary, same};

const ORACLE: &str = include_str!("data/nastran_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).expect("oracle")
}

/// A number the oracle wrote: a number, or "NaN" / "Infinity" / "-Infinity" as text.
fn fnum(v: &Value) -> f64 {
    match v {
        Value::String(s) => match s.as_str() {
            "NaN" | "Inf" => {
                if s == "Inf" {
                    f64::INFINITY
                } else {
                    f64::NAN
                }
            }
            "Infinity" => f64::INFINITY,
            "-Infinity" | "-Inf" => f64::NEG_INFINITY,
            _ => f64::NAN,
        },
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}

fn obj(v: &[(String, f64)]) -> Value {
    let mut m = Map::new();
    for (k, n) in v {
        m.insert(k.clone(), json!(n));
    }
    Value::Object(m)
}

fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, |v| if v.is_nan() { json!("NaN") } else { json!(v) })
}

fn bdf_json(b: &cc_io_m3d::nastran::Bdf) -> Value {
    json!({
        "ids": b.ids, "xyz": b.xyz,
        "elements": b.elements.iter().map(|e| json!({"type": e.typ, "eid": e.eid, "pid": e.pid, "g": e.g})).collect::<Vec<_>>(),
        "props": b.props.iter().map(|p| json!({"card": p.card, "pid": p.pid, "mid": opt(p.mid), "t": opt(p.t)})).collect::<Vec<_>>(),
        "counts": obj(&b.counts), "skipped": obj(&b.skipped), "bad": b.bad, "coordSystems": b.coord_systems,
    })
}

/// `{ ok }` / `{ err }` of the oracle against ours; the error code the oracle also keeps is not compared.
fn check(label: &str, want: &Value, got: Result<Value, String>) {
    let w = if let Some(e) = want.get("err") { json!({"err": e}) } else { json!({"ok": want["ok"]}) };
    let g = match got {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"err": e}),
    };
    if let Err(e) = same(&w, &g, label) {
        panic!("{e}");
    }
}

fn file_bytes(f: &Value) -> Vec<u8> {
    match f["text"].as_str() {
        Some(t) => t.as_bytes().to_vec(),
        None => common::unhex(f["hex"].as_str().expect("hex")),
    }
}

#[test]
fn number_matches() {
    for c in oracle()["out"]["number"].as_array().expect("number") {
        let got = number(c["s"].as_str().expect("s"), c["dflt"].as_f64().expect("dflt"));
        let want = match &c["r"] {
            Value::String(s) if s == "NaN" => f64::NAN,
            Value::String(_) => f64::INFINITY,
            x => x.as_f64().expect("n"),
        };
        assert!(got == want || (got.is_nan() && want.is_nan()), "number({:?}) = {got}, want {want}", c["s"]);
    }
}

#[test]
fn cards_match() {
    let o = oracle();
    let texts: std::collections::HashMap<&str, &str> =
        o["files"].as_array().expect("files").iter().map(|f| (f["name"].as_str().expect("n"), f["text"].as_str().expect("t"))).collect();
    for c in o["out"]["cards"].as_array().expect("cards") {
        let name = c["name"].as_str().expect("name");
        let mut got = Vec::new();
        cards(texts[name], &mut |k| {
            got.push(json!({"name": k.name, "fields": k.fields}));
            Ok(())
        })
        .expect("cards");
        if let Err(e) = same(&c["ok"], &Value::Array(got), name) {
            panic!("{e}");
        }
    }
}

#[test]
fn read_bdf_matches() {
    let o = oracle();
    let mut files: Vec<Value> = o["files"].as_array().expect("files").clone();
    files.extend(o["bin"].as_array().expect("bin").iter().cloned());
    for c in o["out"]["read"].as_array().expect("read") {
        let name = c["name"].as_str().expect("name");
        let f = files.iter().find(|f| f["name"] == c["name"]).expect("file");
        check(name, &c["r"], read_bdf(&file_bytes(f)).map(|b| bdf_json(&b)).map_err(|e| e.to_string()));
    }
    for c in o["out"]["readStr"].as_array().expect("readStr") {
        let name = c["name"].as_str().expect("name");
        let f = files.iter().find(|f| f["name"] == c["name"]).expect("file");
        check(name, &c["r"], read_bdf_text(f["text"].as_str().expect("t")).map(|b| bdf_json(&b)).map_err(|e| e.to_string()));
    }
}

#[test]
fn surface_groups_match() {
    let o = oracle();
    for c in o["out"]["groups"].as_array().expect("groups") {
        let name = c["name"].as_str().expect("name");
        let f = o["files"].as_array().expect("files").iter().find(|f| f["name"] == c["name"]).expect("file");
        let b = read_bdf_text(f["text"].as_str().expect("t")).expect("read");
        let sep = c["separate"].as_u64().map_or(50, |n| n as usize);
        let got: Vec<Value> = surface_groups(&b, sep)
            .iter()
            .map(|g| json!({"pid": g.pid, "solid": g.solid, "type": g.typ, "eid": opt(g.eid), "faces": g.faces}))
            .collect();
        if let Err(e) = same(&c["r"]["ok"], &Value::Array(got), &format!("{name} sep {sep}")) {
            panic!("{e}");
        }
    }
}

#[test]
fn real_matches() {
    for c in oracle()["out"]["real"].as_array().expect("real") {
        let v = fnum(&c["v"]);
        let w = c["w"].as_u64().expect("w") as usize;
        let got = real(v, w).map(Value::from).map_err(|e| e.to_string());
        if let Some(e) = c["r"]["err"].as_str().filter(|e| e.starts_with("Cannot read")) {
            // the JavaScript's TypeError: no candidate was kept when two tied
            assert!(got.is_err(), "real({v}, {w}): {e} vs {got:?}");
            continue;
        }
        let want = if c["r"].get("err").is_some() { c["r"].clone() } else { json!({"ok": c["r"]["ok"]}) };
        if want["ok"].is_null() && want.get("ok").is_some() {
            // the JavaScript returns null where nothing fits; the Rust text is "null", as a small field prints it
            assert_eq!(got.as_ref().ok().and_then(Value::as_str), Some("null"), "real({v}, {w})");
            continue;
        }
        check(&format!("real({v}, {w})"), &want, got);
    }
}

fn out_of(m: &Value) -> BdfOut {
    let fl = |v: &Value| v.as_array().map(|a| a.iter().map(fnum).collect::<Vec<f64>>()).unwrap_or_default();
    BdfOut {
        xyz: fl(&m["xyz"]),
        ids: m.get("ids").map(fl),
        elements: m["elements"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|e| OutElement {
                        typ: e["type"].as_str().map(str::to_string),
                        eid: e.get("eid").map(fnum),
                        pid: e.get("pid").map(fnum),
                        g: e["g"].as_array().expect("g").iter().map(|x| x.as_u64().expect("i") as usize).collect(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        props: m["props"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|p| Prop {
                        card: p["card"].as_str().expect("card").into(),
                        pid: fnum(&p["pid"]),
                        mid: p["mid"].as_f64(),
                        t: p["t"].as_f64(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        materials: m["materials"]
            .as_array()
            .map(|a| {
                a.iter().map(|x| Material { mid: fnum(&x["mid"]), e: fnum(&x["E"]), nu: fnum(&x["nu"]), rho: fnum(&x["rho"]) }).collect()
            })
            .unwrap_or_default(),
        comments: m["comments"].as_array().map(|a| a.iter().map(|x| x.as_str().expect("c").to_string()).collect()).unwrap_or_default(),
    }
}

fn format_of(s: Option<&str>) -> Format {
    match s {
        Some("small") => Format::Small,
        Some("free") => Format::Free,
        _ => Format::Large,
    }
}

#[test]
fn write_bdf_matches() {
    let o = oracle();
    for c in o["out"]["write"].as_array().expect("write") {
        let name = c["name"].as_str().expect("name");
        let fmt = format_of(c["opt"]["format"].as_str());
        check(name, &c["r"], write_bdf(&out_of(&c["model"]), fmt).map(Value::from).map_err(|e| e.to_string()));
    }
    for c in o["out"]["roundtrip"].as_array().expect("roundtrip") {
        let label = format!("{} {}", c["name"], c["format"]);
        let f = o["files"].as_array().expect("files").iter().find(|f| f["name"] == c["name"]).expect("file");
        let got = read_bdf_text(f["text"].as_str().expect("t"))
            .and_then(|b| {
                let m = BdfOut {
                    xyz: b.xyz.clone(),
                    ids: Some(b.ids.clone()),
                    elements: b
                        .elements
                        .iter()
                        .map(|e| OutElement { typ: Some(e.typ.clone()), eid: Some(e.eid), pid: Some(e.pid), g: e.g.clone() })
                        .collect(),
                    props: b.props.clone(),
                    ..BdfOut::default()
                };
                write_bdf(&m, format_of(c["format"].as_str()))
            })
            .map(Value::from)
            .map_err(|e| e.to_string());
        check(&label, &c["r"], got);
    }
}

#[test]
fn import_bdf_matches() {
    let o = oracle();
    let mut files: Vec<Value> = o["files"].as_array().expect("files").clone();
    files.extend(o["bin"].as_array().expect("bin").iter().cloned());
    for c in o["out"]["imp"].as_array().expect("imp") {
        let f = files.iter().find(|f| f["name"] == c["name"]).expect("file");
        let nm = c["nm"].as_str().expect("nm");
        let mut model = Model::new();
        let got = import_bdf(&mut model, &file_bytes(f), nm).map_err(|e| e.to_string()).map(|r| {
            let d = model.def(&r.def).expect("def");
            let insts: Vec<Value> = d
                .insts
                .iter()
                .map(|(_, i)| {
                    let sd = model.def(&i.def).expect("sub");
                    json!({"name": sd.name, "kind": sd.kind, "mesh": sd.mesh.as_ref().map_or(Value::Null, mesh_summary)})
                })
                .collect();
            json!({"name": d.name, "kind": d.kind, "insts": insts, "report": Value::Object(r.report)})
        });
        check(&format!("{} / {nm:.10}", c["name"]), &c["r"], got);
    }
}

#[test]
fn export_bdf_matches() {
    let o = oracle();
    for c in o["out"]["exp"].as_array().expect("exp") {
        let name = c["name"].as_str().expect("name");
        let mut m = Model::new();
        m.load(&o["models"][name], false).expect("load");
        let got = export_bdf(&m).map_err(|e| e.to_string()).map(|x| match x {
            None => Value::Null,
            Some((text, nodes, elements)) => json!({"text": text, "report": {"nodes": nodes, "elements": elements}}),
        });
        check(name, &c["r"], got);
    }
}
