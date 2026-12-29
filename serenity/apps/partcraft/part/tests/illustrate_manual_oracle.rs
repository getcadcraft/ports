//! illustrate/manual.js (0.17.0) against the JS: `tests/illustrate_manual_oracle.mjs` built, wrote and read manuals (every refusal)
//! and edited their views; results not given in full are a digest (FNV-1a of the manual's JSON text).
//!   node tests/illustrate_manual_oracle.mjs <app dir> tests/data/illustrate_manual_oracle.json

mod fp19b;

use cc_part::illustrate_manual as IM;
use cc_part::jv;
use fp19b::replay;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/illustrate_manual_oracle.json");

fn cam() -> Value {
    serde_json::json!({"type": "ortho", "pos": [10, 20, 30], "target": [0, 0, 0], "up": [0, 2, 0], "height": 40, "fov": 50})
}
fn view(id: &str) -> Value {
    serde_json::json!({"id": id, "name": format!("V {id}"), "camera": cam()})
}
fn chain(n: usize) -> Value {
    Value::Array((0..n).map(|i| serde_json::json!({"id": format!("c{i}"), "name": format!("C{i}"), "parent": if i > 0 { Value::String(format!("c{}", i - 1)) } else { Value::Null }})).collect())
}
fn expand(v: &Value) -> Value {
    if let Some(r) = v.get("$repeat") {
        let ch = r[0].as_str().unwrap_or("");
        let n = r[1].as_u64().unwrap_or(0) as usize;
        return Value::String(format!("{}{}", jv::s(v, "prefix"), ch.repeat(n)));
    }
    if let Some(g) = v.get("$gen").and_then(Value::as_str) {
        return match g {
            "views201" => Value::Array((0..201).map(|i| view(&format!("v{i}"))).collect()),
            "ann5001" => Value::Array((0..5001).map(|_| serde_json::json!({})).collect()),
            "chain33" => chain(33),
            _ => chain(34),
        };
    }
    v.clone()
}
fn apply_ops(raw: &mut Value, ops: &[Value]) {
    for op in ops {
        let Some(items) = op.as_array() else { continue };
        let Some((val, path)) = items.split_last() else { continue };
        let Some((last, parents)) = path.split_last() else { continue };
        let val = expand(val);
        let mut at = &mut *raw;
        for k in parents {
            let next = match k {
                Value::String(s) => at.get_mut(s.as_str()),
                Value::Number(n) => at.get_mut(n.as_u64().unwrap_or(0) as usize),
                _ => None,
            };
            let Some(n) = next else { return };
            at = n;
        }
        let del = val.as_str() == Some("$delete");
        match (last, at) {
            (Value::String(k), Value::Object(m)) => {
                if del {
                    m.shift_remove(k.as_str());
                } else {
                    m.insert(k.clone(), val);
                }
            }
            (Value::Number(n), Value::Array(a)) => {
                let i = n.as_u64().unwrap_or(0) as usize;
                if del {
                    if i < a.len() {
                        a.remove(i);
                    }
                } else if i < a.len() {
                    a[i] = val;
                } else {
                    a.push(val);
                }
            }
            _ => {}
        }
    }
}

fn fnv(s: &str) -> f64 {
    let mut h: u32 = 0x811c_9dc5;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    f64::from(h)
}
fn meshes_out(meshes: &HashMap<String, IM::Mesh>) -> Value {
    let mut o = jv::obj(vec![]);
    for (k, v) in meshes {
        let ps: f64 = v.positions.iter().enumerate().fold(0.0, |a, (i, b)| a + f64::from(*b) * (1 + (i % 7)) as f64);
        let is: f64 = v.indices.iter().enumerate().fold(0.0, |a, (i, b)| a + f64::from(*b) * (1 + (i % 5)) as f64);
        jv::set(
            &mut o,
            k,
            jv::obj(vec![("np", jv::unum(v.positions.len())), ("ni", jv::unum(v.indices.len())), ("ps", jv::num(ps)), ("is", jv::num(is))]),
        );
    }
    o
}
fn manual_out(r: &IM::Manual, full: bool) -> Value {
    if full {
        jv::obj(vec![("m", r.m.clone()), ("meshes", meshes_out(&r.meshes))])
    } else {
        jv::obj(vec![
            ("hash", jv::num(fnv(&jv::stringify(&r.m)))),
            ("keys", jv::unum(r.m.as_object().map_or(0, |o| o.len()))),
            ("meshes", meshes_out(&r.meshes)),
        ])
    }
}
fn caught(r: Result<Value, IM::ManualError>) -> Value {
    match r {
        Ok(v) => jv::obj(vec![("ok", v)]),
        Err(e) => jv::obj(vec![("err", e.message.into()), ("code", e.code.map_or(Value::Null, Value::String)), ("name", e.name.into())]),
    }
}
fn caught_s(r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => jv::obj(vec![("ok", v)]),
        Err(e) => {
            let name = if e.starts_with("Cannot read") {
                "TypeError"
            } else if e == "Invalid time value" {
                "RangeError"
            } else {
                "Error"
            };
            jv::obj(vec![("err", e.into()), ("code", Value::Null), ("name", name.into())])
        }
    }
}
fn thrown(msg: &str) -> IM::ManualError {
    IM::ManualError { code: None, message: msg.to_string(), name: "Error".to_string() }
}

fn run_readers<T>(readers_on: bool, f: impl FnOnce(&IM::Readers) -> T) -> T {
    let ann = |a: &Value, ctx: &mut IM::AnnCtx| -> Result<Value, IM::ManualError> {
        if jv::truthy(a.get("bad")) {
            return Err(thrown("annotation said no"));
        }
        if let Some(i) = a.get("inst") {
            if !i.as_str().is_some_and(|s| ctx.inst_ids.contains(s)) {
                return Err(IM::ManualError::new("bad_annotation", "no such part".to_string()));
            }
        }
        let id = (ctx.take_id)(a.get("id").unwrap_or(&Value::Null))?;
        Ok(jv::obj(vec![
            ("id", id.into()),
            ("text", cc_part::js::str_of(a.get("text")).into()),
            ("inst", a.get("inst").filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null)),
            ("views", jv::unum(ctx.view_ids.len())),
            ("parts", jv::unum(ctx.parts.as_object().map_or(0, |o| o.len()))),
        ]))
    };
    let look = |l: &Value, ids: &HashSet<String>| -> Result<Value, IM::ManualError> {
        if jv::truthy(l.get("bad")) {
            return Err(thrown("bad look"));
        }
        let mut o = l.clone();
        jv::set(&mut o, "n", jv::unum(ids.len()));
        Ok(o)
    };
    let table = |tb: &Value| -> Result<Value, IM::ManualError> {
        if jv::truthy(tb.get("bad")) {
            return Err(thrown("bad table"));
        }
        Ok(jv::obj(vec![("rows", tb.get("rows").filter(|x| !x.is_null()).cloned().unwrap_or_else(|| jv::num(0.0)))]))
    };
    let ins = |i: &Value, views: &HashSet<String>| -> Result<Value, IM::ManualError> {
        if jv::truthy(i.get("manual")) {
            return Err(IM::ManualError::new("zz", "manual error".to_string()));
        }
        if jv::truthy(i.get("bad")) {
            return Err(thrown("x"));
        }
        let mut v: Vec<&String> = views.iter().collect();
        v.sort();
        Ok(jv::obj(vec![
            ("steps", i.get("steps").filter(|x| !x.is_null()).cloned().unwrap_or_else(|| Value::Array(vec![]))),
            ("views", jv::strs(&v)),
        ]))
    };
    let anim = |raw: &Value, ids: &HashSet<String>| -> Result<Vec<(String, Value)>, IM::ManualError> {
        let a = raw.get("anim");
        if jv::truthy(a.and_then(|x| x.get("bad"))) {
            return Err(thrown("bad"));
        }
        if jv::truthy(a.and_then(|x| x.get("manual"))) {
            return Err(IM::ManualError::new("qq", "anim manual".to_string()));
        }
        Ok(vec![
            ("anim".to_string(), a.filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null)),
            ("animIds".to_string(), raw.get("animIds").filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null)),
            ("animN".to_string(), jv::unum(ids.len())),
        ])
    };
    let rd = if readers_on {
        IM::Readers { annotation: Some(&ann), look: Some(&look), table: Some(&table), instructions: Some(&ins), anim: Some(&anim) }
    } else {
        IM::Readers::none()
    };
    f(&rd)
}

fn arr_f(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn v3(v: Option<&Value>) -> [f64; 3] {
    let a = arr_f(v);
    [0, 1, 2].map(|k| a.get(k).copied().unwrap_or(f64::NAN))
}
fn strs_of(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().map(|x| cc_part::js::str_of(Some(x))).collect()
}
fn box_out(b: Option<IM::Box3>) -> Value {
    b.map_or(Value::Null, |b| jv::obj(vec![("min", jv::pt3(b.min)), ("max", jv::pt3(b.max))]))
}
fn offsets_out(m: HashMap<String, [f64; 3]>) -> Value {
    let mut o = jv::obj(vec![]);
    for (k, v) in m {
        jv::set(&mut o, &k, jv::pt3(v));
    }
    o
}
fn decode64(s: &str) -> Vec<u8> {
    IM::b64decode(s).unwrap_or_default()
}

struct Ctx {
    built: IM::Manual,
    base: IM::Manual,
    base_text: String,
}

fn run(f: &str, i: &Value, c: &Ctx) -> Option<Value> {
    let m = &c.base.m;
    let views = jv::arr(m.get("views")).to_vec();
    let full = jv::truthy(i.get("full"));
    let readers = jv::truthy(i.get("readers"));
    let raw_of = |ops: &Value| -> Value {
        let mut raw = jv::parse(&c.base_text).unwrap_or(Value::Null);
        apply_ops(&mut raw, jv::arr(Some(ops)));
        raw
    };
    Some(match f {
        "baseText" => Value::Null,
        "base" => manual_out(&build_base(i.get("opts")?)?, true),
        "b64encode" => IM::b64encode(&arr_f(i.get("bytes")).iter().map(|x| *x as u8).collect::<Vec<_>>()).into(),
        "b64decode" => i
            .get("s")
            .and_then(Value::as_str)
            .and_then(IM::b64decode)
            .map_or(Value::Null, |b| Value::Array(b.iter().map(|x| jv::unum(usize::from(*x))).collect())),
        "encodeMesh" => {
            let mesh = IM::Mesh {
                positions: arr_f(i.get("positions")).iter().map(|x| *x as f32).collect(),
                indices: arr_f(i.get("indices")).iter().map(|x| *x as u32).collect(),
            };
            IM::encode_mesh(&mesh)
        }
        "decodeMesh" => {
            let mut b = IM::Budget { verts: jv::n(i, "verts") as usize };
            caught(IM::decode_mesh(i.get("raw"), &mut b).map(|r| {
                jv::obj(vec![
                    ("positions", Value::Array(r.positions.iter().map(|x| jv::num(f64::from(*x))).collect())),
                    ("indices", Value::Array(r.indices.iter().map(|x| jv::num(f64::from(*x))).collect())),
                    ("verts", jv::unum(b.verts)),
                ])
            }))
        }
        "newManual" => caught_s(new_manual_of(i.get("opts")?).map(|r| manual_out(&r, true))),
        "toJSON" => {
            if jv::truthy(i.get("missing")) {
                let mut meshes = c.built.meshes.clone();
                meshes.remove("p2");
                return Some(caught_s(IM::to_json(&c.built.m, &meshes).map(Value::String)));
            }
            IM::to_json(&c.built.m, &c.built.meshes).ok()?.into()
        }
        "readManualObject" => {
            let raw = raw_of(i.get("ops")?);
            run_readers(readers, |rd| caught(IM::read_manual_object(&raw, rd).map(|r| manual_out(&r, full))))
        }
        "readManual" => {
            let kind = jv::s(i, "as");
            let owned: Vec<u8>;
            let text: String;
            let input = match kind {
                "text" => {
                    text = match i.get("text").and_then(Value::as_str) {
                        Some(t) => t.to_string(),
                        None => jv::stringify(&raw_of(i.get("ops")?)),
                    };
                    IM::Input::Text(&text)
                }
                "bytes" | "buffer" => {
                    owned = decode64(jv::s(i, "b64"));
                    IM::Input::Bytes(&owned)
                }
                _ => return Some(caught(Err(IM::ManualError::new("not_json", cc_part::i18n::t("illustrate.file.not_json", &[]))))),
            };
            run_readers(readers, |rd| caught(IM::read_manual(&input, rd).map(|r| manual_out(&r, full))))
        }
        "explodeOffsets" => {
            let ex = if i.get("ex").is_some_and(Value::is_null) { None } else { m.get("explodes").and_then(|e| e.get(0)) };
            let t = if i.get("t").is_some() { jv::n(i, "t") } else { 1.0 };
            offsets_out(IM::explode_offsets(ex, t))
        }
        "worldOf" => {
            let v = i.get("view");
            let w = IM::world_of(m, v);
            let mut o = jv::obj(vec![]);
            for (k, mat) in w {
                jv::set(&mut o, &k, jv::nums(&mat));
            }
            o
        }
        "instState" => IM::inst_state(i.get("view").filter(|v| !v.is_null()), jv::s(i, "id")),
        "shownInstances" => {
            Value::Array(IM::shown_instances(m, i.get("view")).iter().map(|x| x.get("id").cloned().unwrap_or(Value::Null)).collect())
        }
        "sceneBox" => {
            if jv::truthy(i.get("nomesh")) {
                return Some(box_out(IM::scene_box(m, &HashMap::new(), None, None)));
            }
            let ids = i.get("ids").filter(|x| !x.is_null()).map(|x| strs_of(Some(x)));
            box_out(IM::scene_box(m, &c.base.meshes, i.get("view").filter(|v| !v.is_null()), ids.as_deref()))
        }
        "sameParts" => jv::strs(&IM::same_parts(m, &strs_of(i.get("ids")))),
        "instancesIn" => jv::strs(&IM::instances_in(m, jv::s(i, "g"))),
        "treeRows" => {
            if jv::truthy(i.get("deep")) {
                let mut mm = m.clone();
                if let Some(g) = mm.get_mut("groups").and_then(Value::as_array_mut) {
                    g.push(serde_json::json!({"id": "g3", "name": "Deep", "parent": "g2"}));
                }
                if let Some(x) = mm.get_mut("instances").and_then(|x| x.get_mut(2)) {
                    jv::set(x, "group", "g3".into());
                }
                return Some(Value::Array(IM::tree_rows(&mm)));
            }
            Value::Array(IM::tree_rows(m))
        }
        "defaultCamera" => {
            let b = i.get("box").filter(|b| !b.is_null()).map(|b| IM::Box3 { min: v3(b.get("min")), max: v3(b.get("max")) });
            let dir = i.get("dir").filter(|d| !d.is_null()).map_or([1.0, 0.8, 1.0], |d| v3(Some(d)));
            IM::default_camera(b, dir, i.get("type").and_then(Value::as_str).unwrap_or("ortho"))
        }
        "readCamera" => caught(IM::read_camera(i.get("c"))),
        "sceneOf" => IM::scene_of(&views[jv::n(i, "i") as usize]),
        "blankScene" => {
            if jv::truthy(i.get("bad")) {
                return Some(caught(IM::blank_scene(Some(&serde_json::json!({})))));
            }
            IM::blank_scene(Some(&cam())).ok()?
        }
        "setInstState" => {
            let mut v = views[1].clone();
            IM::set_inst_state(&mut v, &strs_of(i.get("ids")), i.get("patch")?);
            v.get("insts").cloned().unwrap_or(Value::Null)
        }
        "isolate" => {
            let mut v = views[if jv::arr(i.get("ids")).is_empty() { 0 } else { 1 }].clone();
            IM::isolate(m, &mut v, &strs_of(i.get("ids")));
            v.get("insts").cloned().unwrap_or(Value::Null)
        }
        "showAll" => {
            let mut v = views[1].clone();
            IM::show_all(m, &mut v);
            v.get("insts").cloned().unwrap_or(Value::Null)
        }
        "moveInstances" => {
            let mut v = views[1].clone();
            IM::move_instances(&mut v, &strs_of(i.get("ids")), v3(i.get("d")));
            v.get("moves").cloned().unwrap_or(Value::Null)
        }
        "meshStats" => {
            let r = IM::mesh_stats(&IM::Mesh {
                positions: arr_f(i.get("positions")).iter().map(|x| *x as f32).collect(),
                indices: arr_f(i.get("indices")).iter().map(|x| *x as u32).collect(),
            });
            jv::obj(vec![("volume", jv::num(r.volume)), ("area", jv::num(r.area))])
        }
        "edit" => edit(i, c),
        "Doc" => doc_script(c),
        _ => return None,
    })
}

/// The base manual as the oracle builds it: `newManual`, two views through `addView`, one of them given an explode, moves and looks.
fn build_base(o: &Value) -> Option<IM::Manual> {
    let mut mm = new_manual_of(o).ok()?;
    let bx = IM::scene_box(&mm.m, &mm.meshes, None, None);
    IM::add_view(&mut mm.m, Some(&"Front".into()), Some(&IM::default_camera(bx, [0.0, 0.0, 1.0], "ortho")), None).ok()?;
    IM::add_view(&mut mm.m, Some(&"Exploded".into()), Some(&IM::default_camera(bx, [1.0, 0.8, 1.0], "persp")), None).ok()?;
    if let Some(v2) = mm.m.get_mut("views").and_then(|v| v.get_mut(1)) {
        jv::set(v2, "explode", serde_json::json!({"ref": "e1", "t": 0.5}));
        jv::set(v2, "moves", serde_json::json!({"i3": [0, 0, 10]}));
        jv::set(v2, "insts", serde_json::json!({"i2": {"hide": true}, "i4": {"opacity": 0.5, "color": "#ff0000"}}));
    }
    jv::set(&mut mm.m, "balloons", serde_json::json!({"next": 3, "items": {"p1": 1, "p2": 2}}));
    Some(mm)
}

fn new_manual_of(o: &Value) -> Result<IM::Manual, String> {
    let empty = serde_json::json!({});
    let none: Vec<Value> = vec![];
    let created = o.get("created").cloned().unwrap_or(Value::Null);
    let opts = IM::NewManual {
        name: o.get("name"),
        source: o.get("source"),
        parts: o.get("parts"),
        instances: o.get("instances").and_then(Value::as_array).map_or(&none, |a| a),
        groups: o.get("groups").and_then(Value::as_array).map_or(&none, |a| a),
        explodes: o.get("explodes").and_then(Value::as_array).map_or(&none, |a| a),
        created: if o.get("created").is_some() { &created } else { &empty },
    };
    // `created` absent would be "now" in the JS; every case gives one
    let r = IM::new_manual(&opts)?;
    Ok(r)
}

fn edit(i: &Value, c: &Ctx) -> Value {
    let mut m = c.base.m.clone();
    let name = jv::s(i, "name");
    let sc1 = serde_json::json!({"camera": {"type": "ortho", "pos": [10, 20, 30], "target": [0, 0, 0], "up": [0, 0, 5], "height": 40, "fov": 50}, "explode": {"ref": "e1", "t": 0.2}, "moves": {"i1": [1, 0, 0]}, "insts": {"i2": {"hide": true}}, "look": {"s": 1}, "table": {"rows": 1}, "annots": ["a1"], "thumb": "data:image/png;base64,AAAA"});
    let r: Result<Value, IM::ManualError> = (|| {
        let some = |v: Value| -> Result<Value, IM::ManualError> { Ok(v) };
        let first = jv::arr(m.get("views")).first().cloned();
        let second = jv::arr(m.get("views")).get(1).cloned();
        match name {
            "addView default" => IM::add_view(&mut m, None, None, None),
            "addView named" => IM::add_view(&mut m, Some(&"  My   view ".into()), Some(&cam()), None),
            "addView bad camera" => {
                let mut bad = cam();
                jv::set(&mut bad, "type", "x".into());
                IM::add_view(&mut m, Some(&"x".into()), Some(&bad), None)
            }
            "addView blank name" => IM::add_view(&mut m, Some(&"   ".into()), None, None),
            "addView from first" => IM::add_view(&mut m, Some(&"copy".into()), None, first.as_ref()),
            "addView from second" => IM::add_view(&mut m, None, None, second.as_ref()),
            "addView from missing" => IM::add_view(&mut m, None, None, Some(&serde_json::json!({"id": "zz", "camera": cam()}))),
            "addView full" | "addView full 200" => {
                for _ in 0..198 {
                    IM::add_view(&mut m, None, None, None)?;
                }
                if name == "addView full" {
                    IM::add_view(&mut m, None, None, None)
                } else {
                    IM::add_view(&mut m, None, None, None)?;
                    IM::add_view(&mut m, None, None, None).map(|v| v.get("id").cloned().unwrap_or(Value::Null))
                }
            }
            "duplicate" => IM::duplicate_view(&mut m, "v1").map(|v| v.unwrap_or(Value::Null)),
            "duplicate 2" => IM::duplicate_view(&mut m, "v2").map(|v| v.unwrap_or(Value::Null)),
            "duplicate missing" => IM::duplicate_view(&mut m, "zz").map(|v| v.unwrap_or(Value::Null)),
            "duplicate longname" => {
                if let Some(v) = m.get_mut("views").and_then(|v| v.get_mut(0)) {
                    jv::set(v, "name", "n".repeat(120).into());
                }
                IM::duplicate_view(&mut m, "v1").map(|v| v.unwrap_or(Value::Null))
            }
            "remove" => some(IM::remove_view(&mut m, "v1").into()),
            "remove missing" => some(IM::remove_view(&mut m, "zz").into()),
            "remove with instructions" => {
                jv::set(&mut m, "instructions", serde_json::json!({"steps": [{"view": "v1"}, {"view": "v2"}, {"view": "v1"}]}));
                some(IM::remove_view(&mut m, "v1").into())
            }
            n if n.starts_with("move ") && n != "move missing" => {
                IM::add_view(&mut m, None, None, None)?;
                some(IM::move_view(&mut m, "v1", jv::n(i, "to")).into())
            }
            "move missing" => some(IM::move_view(&mut m, "zz", 0.0).into()),
            "rename" => some(IM::rename_view(&mut m, "v1", Some(&"  New   name ".into())).into()),
            "rename blank" => some(IM::rename_view(&mut m, "v1", Some(&"  ".into())).into()),
            "rename missing" => some(IM::rename_view(&mut m, "zz", Some(&"x".into())).into()),
            "rename long" => some(IM::rename_view(&mut m, "v1", Some(&"z".repeat(150).into())).into()),
            "update" => IM::update_view(&mut m, "v2", &sc1).map(Value::Bool),
            "update minimal" => IM::update_view(&mut m, "v2", &serde_json::json!({"camera": cam()})).map(Value::Bool),
            "update bad camera" => IM::update_view(&mut m, "v2", &serde_json::json!({"camera": null})).map(Value::Bool),
            "update missing" => IM::update_view(&mut m, "zz", &sc1).map(Value::Bool),
            "update no thumb" => {
                let mut s = sc1.clone();
                jv::del(&mut s, "thumb");
                jv::set(&mut s, "explode", Value::Null);
                IM::update_view(&mut m, "v1", &s).map(Value::Bool)
            }
            _ => return Err(IM::ManualError::other("unknown case")),
        }
    })();
    caught(r.map(|ret| {
        jv::obj(vec![
            ("ret", ret),
            ("views", m.get("views").cloned().unwrap_or(Value::Null)),
            ("seq", m.get("seq").cloned().unwrap_or(Value::Null)),
            ("instructions", m.get("instructions").cloned().unwrap_or(Value::Null)),
        ])
    }))
}

fn doc_script(c: &Ctx) -> Value {
    let mut d = IM::Doc::new(IM::Manual { m: c.base.m.clone(), meshes: c.base.meshes.clone() }, 3);
    let mut log: Vec<Value> = Vec::new();
    let st = |d: &IM::Doc| {
        jv::obj(vec![
            ("canUndo", d.can_undo().into()),
            ("canRedo", d.can_redo().into()),
            ("undo", d.undo_label().into()),
            ("redo", d.redo_label().into()),
            ("dirty", d.dirty.into()),
            ("views", Value::Array(jv::arr(d.m.get("views")).iter().map(|v| v.get("id").cloned().unwrap_or(Value::Null)).collect())),
            ("seq", d.m.get("seq").cloned().unwrap_or(Value::Null)),
        ])
    };
    let named = |n: &str| Some(Value::String(n.to_string()));
    log.push(st(&d));
    let _ = d.edit("add one", |m| IM::add_view(m, named("one").as_ref(), None, None));
    log.push(st(&d));
    let _ = d.edit("add two", |m| IM::add_view(m, named("two").as_ref(), None, None));
    log.push(st(&d));
    let r: Result<(), String> = d.edit("boom", |m| {
        let _ = IM::add_view(m, named("three").as_ref(), None, None);
        Err("nope".to_string())
    });
    if let Err(e) = r {
        log.push(jv::obj(vec![("threw", e.into())]));
    }
    log.push(st(&d));
    let _ = d.edit("rename", |m| Ok::<bool, String>(IM::rename_view(m, "v1", Some(&"First".into()))));
    log.push(st(&d));
    let _ = d.edit("remove", |m| Ok::<bool, String>(IM::remove_view(m, "v2")));
    log.push(st(&d));
    let lab = |o: Option<String>| o.map_or(Value::Null, Value::String);
    log.push(jv::obj(vec![("undone", lab(d.undo()))]));
    log.push(st(&d));
    log.push(jv::obj(vec![("undone", lab(d.undo()))]));
    log.push(st(&d));
    log.push(jv::obj(vec![("redone", lab(d.redo()))]));
    log.push(st(&d));
    let _ = d.edit("after redo", |m| IM::add_view(m, named("x").as_ref(), None, None));
    log.push(st(&d));
    log.push(jv::obj(vec![("redone", lab(d.redo()))]));
    let (u1, u2, u3, u4) = (d.undo(), d.undo(), d.undo(), d.undo());
    log.push(jv::obj(vec![("u1", lab(u1)), ("u2", lab(u2)), ("u3", lab(u3)), ("u4", lab(u4))]));
    log.push(st(&d));
    log.push(jv::obj(vec![
        ("view", d.view("v1").map_or(Value::Null, |v| v.get("name").cloned().unwrap_or(Value::Null))),
        ("none", d.view("zz").unwrap_or(Value::Null)),
    ]));
    log.push(jv::obj(vec![("json", jv::unum(d.to_json().map_or(0, |s| s.chars().map(char::len_utf16).sum())))]));
    Value::Array(log)
}

#[test]
fn illustrate_manual_matches_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let mut base_text = String::new();
    for c in &cases {
        if jv::s(c, "fn") == "baseText" {
            base_text = c.get("input").map(|i| jv::s(i, "text").to_string()).unwrap_or_default();
        }
    }
    let base = IM::read_manual(&IM::Input::Text(&base_text), &IM::Readers::none())
        .map_err(|e| e.message)
        .unwrap_or_else(|e| panic!("base manual: {e}"));
    let opts = cases
        .iter()
        .find(|c| jv::s(c, "fn") == "base")
        .and_then(|c| c.get("input"))
        .and_then(|i| i.get("opts"))
        .cloned()
        .unwrap_or(Value::Null);
    let built = build_base(&fp19b::dec(&opts)).unwrap_or_else(|| panic!("base manual not built"));
    let ctx = Ctx { built, base, base_text };
    let (seen, bad) = replay(DATA, &|f, i| run(f, i, &ctx));
    assert!(bad.is_empty(), "{} of {seen} mismatches:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
    assert!(seen > 500);
}
