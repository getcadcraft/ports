//! dyn-values.js (CadCraft 0.17.0): changing the values of a dynamic block reference read from a file. The file's parameters and
//! actions (dyn-eval.js) run on the definition's objects; a reference keeps its own copy of the block (a "*B" block), changing a
//! value makes (or finds) the copy that shows the new values and moves the reference to it, in one undo step.
//!
//! Not ported: `dynGripHook` (registers the grip functions with geom.js's hook table, which is UI glue; `dyn_grip_to` is its
//! `gripMove`). The JS caches a definition's model per `doc.dynSrc.objects`; this reads it again each call (same result).
//! Objects are compared as JSON values, not as strings: two objects that differ only in the order of their keys are the same.

use cc_cad::entity::{Entity, Geo, Obj};
use cc_cad::{Block, Doc, js};
use cc_cad_geom::dyn_eval::{DynModel, Spec, array_counts, eval_dyn, fit_distance, lookup_values, model_spec, ref_values_for, values_of};
use cc_cad_geom::geom::{insert_matrix, m_apply, m_inverse};
use cc_cad_geom::jsmath::JsMath;
use cc_geom::P2;
use cc_io_dwg::value::Obj as DObj;
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::dyn_eval_read::read_dyn_model;
use crate::jsv::from_json;

/// What the file's graph says about one definition.
pub struct DynM {
    pub model: DynModel,
    pub spec: Spec,
}

fn nf(o: &Obj, k: &str) -> f64 {
    js::to_number_opt(o.get(k))
}
fn s_of(o: &Obj, k: &str) -> String {
    o.get(k).map(js::to_js_string).unwrap_or_default()
}
fn dyn_of(b: &Block) -> Option<&Obj> {
    b.dyn_.as_ref().and_then(Value::as_object)
}
fn values_of_ref(e: &Entity) -> Vec<Value> {
    e.extra.get("dyn").and_then(|d| d.get("values")).and_then(Value::as_array).cloned().unwrap_or_default()
}
fn has_record(e: &Entity, node: f64) -> bool {
    values_of_ref(e).iter().any(|x| x.get("node").is_some_and(|n| js::to_number_opt(Some(n)) == node && n.is_number()))
}

/// `dynModelOf(doc, def)`: the file's model of one definition block (None: nothing here this reads).
pub fn dyn_model_of(doc: &Doc, def: &Block) -> Option<DynM> {
    let d = dyn_of(def)?;
    if !js::truthy(d.get("def")) || !js::truthy(d.get("x")) {
        return None;
    }
    let objs = doc.dyn_src.as_ref()?.get("objects")?.as_array()?;
    let mut list: Vec<DObj> = Vec::with_capacity(objs.len());
    for o in objs {
        match o {
            Value::Null => return None,
            other => list.push(from_json(other).as_obj().cloned().unwrap_or_default()),
        }
    }
    let x = from_json(d.get("x")?);
    let model = read_dyn_model(&list, Some(&x))?;
    let mut hi: HashMap<String, i64> = HashMap::new();
    if let Some(h) = d.get("h").and_then(Value::as_array) {
        for (i, v) in h.iter().enumerate() {
            hi.insert(js::to_js_string(v), i64::try_from(i).unwrap_or(0));
        }
    }
    let spec = model_spec(&model.model, &hi);
    (!spec.vars.is_empty() && !spec.acts.is_empty()).then_some(DynM { model: model.model, spec })
}

fn def_of<'a>(doc: &'a Doc, e: &Entity) -> Option<&'a Block> {
    let Geo::Insert(i) = &e.geo else { return None };
    let b = doc.blocks.get(&i.block)?;
    let d = dyn_of(b)?;
    if js::truthy(d.get("def")) { Some(b) } else { doc.blocks.get(&s_of(d, "of")) }
}

/// `dynRefParams(doc, ref)`: what Properties shows and sets for one reference.
pub fn dyn_ref_params(doc: &Doc, e: &Entity) -> Option<Vec<Value>> {
    let def = def_of(doc, e)?;
    let m = dyn_model_of(doc, def)?;
    let vals = values_of(&m.model, &m.spec, &values_of_ref(e));
    let mut out: Vec<Value> = Vec::new();
    for v in &m.spec.vars {
        let role = s_of(v, "role");
        let param = nf(v, "param");
        if ["S", "XS", "YS"].contains(&role.as_str()) || ((role == "PD" || role == "PA") && !has_record(e, param)) {
            continue;
        }
        let p = m.model.param(param);
        let label = match v.get("label") {
            Some(l) if js::truthy(Some(l)) => l.clone(),
            _ => p.and_then(|p| p.get("name")).cloned().unwrap_or(Value::Null),
        };
        let name = s_of(v, "name");
        let mut o = Obj::new();
        o.insert("var".into(), json!(name));
        o.insert("node".into(), json!(param));
        o.insert("role".into(), json!(role));
        o.insert("label".into(), label);
        o.insert("value".into(), vals.get(&name).map_or(Value::Null, |x| json!(x)));
        o.insert("def".into(), v.get("def").cloned().unwrap_or(Value::Null));
        if v.contains_key("min") {
            o.insert("min".into(), v.get("min").cloned().unwrap_or(Value::Null));
            o.insert("max".into(), v.get("max").cloned().unwrap_or(Value::Null));
        }
        if js::truthy(v.get("step")) {
            o.insert("step".into(), v.get("step").cloned().unwrap_or(Value::Null));
        }
        if let Some(l) = v.get("list") {
            o.insert("list".into(), l.clone());
        }
        out.push(Value::Object(o));
    }
    for c in array_counts(&m.model, &vals) {
        for (pre, label, n, key) in [("NC", "cols", c.cols, "props.dyn.array.cols"), ("NR", "rows", c.rows, "props.dyn.array.rows")] {
            out.push(json!({ "var": format!("{pre}{}", js::num_to_string(c.node)), "node": c.node, "role": "RO", "label": label, "text": js::num_to_string(n), "rowKey": key }));
        }
    }
    let lk = lookup_values(&m.model, &vals);
    for v in values_of_ref(e) {
        if v.get("kind").and_then(Value::as_str) == Some("lookup")
            && let Some(s) = v.get("string").and_then(Value::as_str)
        {
            let node = js::to_number_opt(v.get("node"));
            let p = m.model.param(node);
            let label = p.and_then(|p| p.get("name")).filter(|n| js::truthy(Some(n))).cloned().unwrap_or(json!(""));
            let text = lk.iter().find(|x| x.0 == node).map_or_else(|| s.to_string(), |x| x.1.clone());
            out.push(json!({ "var": format!("L{}", js::num_to_string(node)), "node": v.get("node").cloned().unwrap_or(Value::Null), "role": "RO", "label": label, "text": text }));
        }
    }
    Some(out)
}

/// `plain(x)`: the object without its ids and keys, for comparing.
fn strip(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(k, _)| k.as_str() != "id" && k.as_str() != "key").map(|(k, x)| (k.clone(), strip(x))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(strip).collect()),
        o => o.clone(),
    }
}
fn same_geometry(a: &[Vec<Value>], b: &[Vec<Value>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| strip(&Value::Array(x.clone())) == strip(&Value::Array(y.clone())))
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * js::max_of([1.0, a.abs(), b.abs()])
}
fn same_defs(a: Option<&Vec<Value>>, b: &[Value]) -> bool {
    let a: &[Value] = a.map_or(&[], Vec::as_slice);
    let n = |v: &Value, k: &str| js::to_number_opt(v.get(k));
    let r = |v: &Value| if js::truthy(v.get("rot")) { n(v, "rot") } else { 0.0 };
    a.len() == b.len() && a.iter().zip(b).all(|(d, e)| near(n(d, "x"), n(e, "x")) && near(n(d, "y"), n(e, "y")) && near(r(d), r(e)))
}

/// `usedBlocks(doc)`: every reference's block name.
fn used_blocks(doc: &Doc) -> std::collections::HashSet<String> {
    let mut used = std::collections::HashSet::new();
    let mut add = |e: &Entity| {
        if let Geo::Insert(i) = &e.geo {
            used.insert(i.block.clone());
        }
    };
    doc.every_entity().for_each(&mut add);
    for b in doc.blocks.values() {
        b.entities.iter().for_each(&mut add);
    }
    used
}
/// `purgeDynPreviews(doc)`: blocks made while a grip was dragged (never in a file) and no reference uses any more are dropped.
pub fn purge_dyn_previews(doc: &mut Doc) {
    let dead: Vec<String> =
        doc.blocks.values().filter(|b| dyn_of(b).is_some_and(|d| js::truthy(d.get("preview")))).map(|b| b.name.clone()).collect();
    if dead.is_empty() {
        return;
    }
    let used = used_blocks(doc);
    for n in dead {
        if !used.contains(&n) {
            doc.blocks.remove(&n);
        }
    }
}

fn parts_json(all: &[Vec<Entity>]) -> Vec<Vec<Value>> {
    all.iter().map(|l| l.iter().map(Entity::to_value).collect()).collect()
}
fn flat(all: &[Vec<Value>]) -> Value {
    Value::Array(all.iter().flatten().cloned().collect())
}
fn truthy_list(v: Option<&Value>) -> Vec<Value> {
    v.and_then(Value::as_array).cloned().unwrap_or_default()
}

/// `copyFor(doc, B, def, all, defs, preview)`: the block that shows `all` / `defs` for a reference whose block is `B` (an existing copy
/// of the definition that matches object for object, else a new "*B..." block) → its name. Inside a change the new block is undoable;
/// outside (a grip being dragged) it is a preview block.
fn copy_for(doc: &mut Doc, b: &Block, def: &Block, all: &[Vec<Value>], defs: &[Value], preview: bool) -> Option<String> {
    let bd = dyn_of(b)?.clone();
    let dd = dyn_of(def)?.clone();
    let shown_b = truthy_list(bd.get("shown"));
    let shown_d = truthy_list(dd.get("shown"));
    let shown = if shown_b.len() == shown_d.len() { shown_b } else { shown_d };
    let mut found: Option<String> = None;
    for x in doc.blocks.values() {
        let Some(xd) = dyn_of(x) else { continue };
        if js::truthy(xd.get("preview")) || !(x.name == def.name || s_of(xd, "of") == def.name) {
            continue;
        }
        let Some(gx) = crate::dyn_blocks::dyn_entities(x) else { continue };
        let xs = truthy_list(xd.get("shown"));
        if xs.len() == shown.len()
            && xs.iter().zip(&shown).all(|(a, b)| a == b)
            && same_geometry(&gx, all)
            && same_defs(x.attdefs.as_ref(), defs)
        {
            found = Some(x.name.clone());
            break;
        }
        if xs.len() != shown.len()
            && xs.iter().all(|v| js::truthy(Some(v)))
            && shown.iter().all(|v| js::truthy(Some(v)))
            && strip(&flat(&gx)) == strip(&flat(all))
            && same_defs(x.attdefs.as_ref(), defs)
        {
            found = Some(x.name.clone());
            break;
        }
    }
    if found.is_some() {
        return found;
    }
    if !preview {
        purge_dyn_previews(doc);
    }
    let mut n = 1u64;
    let used: std::collections::HashSet<String> = doc.blocks.keys().map(|k| k.to_uppercase()).collect();
    while used.contains(&format!("*B{n}")) {
        n = n.saturating_add(1);
    }
    let name = format!("*B{n}");
    let strip_ids: Vec<Vec<Value>> = all
        .iter()
        .map(|l| {
            l.iter()
                .map(|e| {
                    let mut c = e.clone();
                    if let Some(o) = c.as_object_mut() {
                        o.remove("id");
                    }
                    c
                })
                .collect()
        })
        .collect();
    let entities: Vec<Value> = strip_ids
        .iter()
        .enumerate()
        .filter(|(i, _)| shown.get(*i).is_some_and(|s| js::truthy(Some(s))))
        .flat_map(|(_, l)| l.clone())
        .collect();
    let mut made = Obj::new();
    made.insert("name".into(), json!(name));
    made.insert("base".into(), json!({ "x": b.base.x, "y": b.base.y }));
    made.insert("entities".into(), Value::Array(entities));
    if !defs.is_empty() {
        made.insert("attdefs".into(), Value::Array(defs.to_vec()));
    }
    let mut dy = Obj::new();
    dy.insert("of".into(), json!(def.name));
    dy.insert("made".into(), json!(true));
    dy.insert("h".into(), json!([]));
    dy.insert("shown".into(), Value::Array(shown));
    dy.insert("all".into(), Value::Array(strip_ids.into_iter().map(Value::Array).collect()));
    dy.insert("ad".into(), Value::Array(truthy_list(bd.get("ad"))));
    if preview {
        dy.insert("preview".into(), json!(true));
    }
    made.insert("dyn".into(), Value::Object(dy));
    let blk = Block::from_value(&Value::Object(made));
    if doc.in_change() && !preview {
        doc.define_block(&blk).ok()?;
    } else {
        // outside a change: the block is only registered (a preview); a later commit asks again inside its change and gets a real one
        doc.blocks.insert(blk.name.clone(), blk);
    }
    Some(name)
}

/// What `plan` returns.
struct Plan {
    def: Block,
    block: Block,
    m: DynM,
    vals: HashMap<String, f64>,
    all: Vec<Vec<Value>>,
    defs: Vec<Value>,
    moved: bool,
}

/// `plan(doc, ref, changes)`: the reference's values after `changes` (value sets applied), the geometry they give; nothing is changed.
fn plan(doc: &Doc, e: &Entity, changes: &[(String, f64)]) -> Result<Plan, &'static str> {
    let def = def_of(doc, e).ok_or("not-dynamic")?;
    let m = dyn_model_of(doc, def).ok_or("not-dynamic")?;
    let Geo::Insert(ins) = &e.geo else { return Err("not-dynamic") };
    let b = doc.blocks.get(&ins.block).ok_or("changed")?;
    if crate::dyn_blocks::dyn_entities(b).is_none() {
        return Err("changed");
    }
    let mut vals = values_of(&m.model, &m.spec, &values_of_ref(e));
    let mut moved = false;
    for (name, raw) in changes {
        let v = m.spec.vars.iter().find(|x| s_of(x, "name") == *name).ok_or("no-value")?;
        if !raw.is_finite() {
            return Err("no-value");
        }
        let role = s_of(v, "role");
        let param = nf(v, "param");
        let mut x = *raw;
        if role == "D" {
            x = fit_distance(x, m.model.param(param));
        } else if role == "F" {
            x = if *raw != 0.0 { 1.0 } else { 0.0 };
        } else if (role == "PD" || role == "PA") && !has_record(e, param) {
            return Err("no-value");
        } else if role == "PD" {
            let dset = m.model.param(param).and_then(|p| p.get("dset")).and_then(Value::as_object).cloned().unwrap_or_default();
            x = js::max(1e-6, fit_distance(x, Some(&dset)));
        } else if role == "XD" || role == "YD" {
            x = js::max(0.0, x);
        } else if role == "A" || role == "PA" {
            x = ((x % 360.0) + 360.0) % 360.0;
        }
        if !near(vals.get(name).copied().unwrap_or(f64::NAN), x) {
            moved = true;
        }
        vals.insert(name.clone(), x);
    }
    let dd = dyn_of(def).ok_or("not-dynamic")?;
    let ent_list = |v: &Value| -> Vec<Entity> { v.as_array().map(|a| a.iter().map(Entity::from_value).collect()).unwrap_or_default() };
    let all: Vec<Vec<Entity>> = truthy_list(dd.get("all")).iter().map(ent_list).collect();
    let defs_in: Vec<Entity> = def.attdefs.as_ref().map(|a| a.iter().map(Entity::from_value).collect()).unwrap_or_default();
    let ad: Vec<i64> = truthy_list(dd.get("ad")).iter().filter_map(Value::as_i64).collect();
    let lock: Vec<i64> = truthy_list(dd.get("lock")).iter().filter_map(Value::as_i64).collect();
    let out = eval_dyn(&m.spec, &all, &defs_in, &ad, &vals, &lock);
    Ok(Plan {
        def: def.clone(),
        block: b.clone(),
        m,
        vals,
        all: parts_json(&out.all),
        defs: out.defs.iter().map(Entity::to_value).collect(),
        moved,
    })
}

/// What `setDynValues` returns.
#[derive(Clone, Debug, PartialEq)]
pub enum SetDyn {
    /// `{ ok: true, block, same? }`
    Ok { block: String, same: bool },
    /// `{ error }`
    Err(String),
}

fn with_values(e: &Entity, block: &str, values: Vec<Value>) -> Entity {
    let mut c = e.clone();
    if let Geo::Insert(i) = &mut c.geo {
        i.block = block.to_string();
    }
    let mut d = e.extra.get("dyn").and_then(Value::as_object).cloned().unwrap_or_default();
    d.insert("values".into(), Value::Array(values));
    c.extra.insert("dyn".into(), Value::Object(d));
    c
}

/// `setDynValues(doc, id, changes)`: the reference moves to the copy that shows the new values, one undo step.
pub fn set_dyn_values(doc: &mut Doc, id: u64, changes: &[(String, f64)]) -> SetDyn {
    let Some(e) = doc.get(id).cloned() else { return SetDyn::Err("not-dynamic".into()) };
    if !matches!(e.geo, Geo::Insert(_)) {
        return SetDyn::Err("not-dynamic".into());
    }
    let p = match plan(doc, &e, changes) {
        Ok(p) => p,
        Err(er) => return SetDyn::Err(er.into()),
    };
    if !p.moved {
        let Geo::Insert(i) = &e.geo else { return SetDyn::Err("not-dynamic".into()) };
        return SetDyn::Ok { block: i.block.clone(), same: true };
    }
    let old = values_of_ref(&e);
    let r = doc.change("DYNAMIC VALUES", |d| {
        let name = copy_for(d, &p.block, &p.def, &p.all, &p.defs, false).ok_or_else(|| cc_cad::DocError::Failed("copy".into()))?;
        let values = ref_values_for(&p.m.model, &p.m.spec, &p.vals, &old);
        d.update(id, with_values(&e, &name, values))?;
        Ok(name)
    });
    match r {
        Ok(block) => SetDyn::Ok { block, same: false },
        Err(er) => SetDyn::Err(er.to_string()),
    }
}

/// `dynFlip(doc, id, node)`: `setDynValues` for a flip parameter.
pub fn dyn_flip(doc: &mut Doc, id: u64, node: f64) -> SetDyn {
    let r = doc.get(id).and_then(|e| dyn_ref_params(doc, e)).and_then(|ps| {
        ps.into_iter().find(|x| x.get("role").and_then(Value::as_str) == Some("F") && js::to_number_opt(x.get("node")) == node)
    });
    match r {
        Some(r) => {
            let var = r.get("var").and_then(Value::as_str).unwrap_or("").to_string();
            let val = if js::truthy(r.get("value")) { 0.0 } else { 1.0 };
            set_dyn_values(doc, id, &[(var, val)])
        }
        None => SetDyn::Err("no-value".into()),
    }
}

/// `unturn(M, vals, node, p)`: a point of the saved (turned) frame back into the definition's: the flips that turn this parameter, undone.
fn unturn(m: &DynM, vals: &HashMap<String, f64>, node: f64, p: (f64, f64)) -> (f64, f64) {
    let h = m.model.param(node).and_then(|q| q.get("handle")).cloned().unwrap_or(Value::Null);
    let hs = js::to_js_string(&h);
    let mut q = p;
    for f in m.spec.flips.iter().rev() {
        let on = vals.get(&format!("F{}", js::num_to_string(nf(f, "param")))) == Some(&1.0);
        let inc = f.get("sel").and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| js::to_js_string(x) == hs));
        if on && inc {
            let (x0, y0) = (nf(f, "x0"), nf(f, "y0"));
            let (dx, dy) = (nf(f, "x1") - x0, nf(f, "y1") - y0);
            let l2 = dx * dx + dy * dy;
            let (a, b) = ((dx * dx - dy * dy) / l2, 2.0 * dx * dy / l2);
            q = (x0 + a * (q.0 - x0) + b * (q.1 - y0), y0 + b * (q.0 - x0) - a * (q.1 - y0));
        }
    }
    q
}

/// `dynGripActions(doc, ref)`: the grips of a reference that act: linear ends (drag), points (drag), flips (click).
pub fn dyn_grip_actions(doc: &Doc, e: &Entity) -> Vec<String> {
    let Some(def) = def_of(doc, e) else { return Vec::new() };
    let Some(m) = dyn_model_of(doc, def) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    for p in &m.model.params {
        let node = nf(p, "node");
        let n = js::num_to_string(node);
        let has_var = m.spec.vars.iter().any(|v| nf(v, "param") == node);
        match s_of(p, "kind").as_str() {
            "linear" if has_var => {
                add(format!("dyn:{n}:p1"));
                add(format!("dyn:{n}:p2"));
            }
            "point" if has_var => add(format!("dyn:{n}:pt")),
            "flip" if has_var => add(format!("dyn:{n}:flip")),
            "rotation" if has_var => add(format!("dyn:{n}:p2")),
            "xy" if has_var => {
                add(format!("dyn:{n}:p1"));
                add(format!("dyn:{n}:p2"));
            }
            "polar" if has_var && has_record(e, node) => add(format!("dyn:{n}:p1")),
            _ => {}
        }
    }
    out
}

fn parse_key(key: &str) -> Option<(f64, &str)> {
    let rest = key.strip_prefix("dyn:")?;
    let (n, part) = rest.split_once(':')?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) || !["p1", "p2", "pt"].contains(&part) {
        return None;
    }
    Some((n.parse::<f64>().ok()?, part))
}

/// `dynGripTo(doc, ref, key, to)`: the reference with the grip `key` put at the world point `to` (a preview block while dragging, a real
/// one inside a change); None when the grip does nothing there.
pub fn dyn_grip_to(doc: &mut Doc, e: &Entity, key: &str, to: P2) -> Option<Entity> {
    let (node, part) = parse_key(key)?;
    let (m, def_name, inv) = {
        let def = def_of(doc, e)?;
        let m = dyn_model_of(doc, def)?;
        let Geo::Insert(ins) = &e.geo else { return None };
        let blk = doc.blocks.get(&ins.block)?;
        (m, def.name.clone(), m_inverse(&insert_matrix(ins, blk))?)
    };
    let _ = def_name;
    let p = m.model.param(node)?.clone();
    let vals = values_of(&m.model, &m.spec, &values_of_ref(e));
    let w = m_apply(&inv, to);
    let t = unturn(&m, &vals, node, (w.x, w.y));
    let n = js::num_to_string(node);
    let g = |k: &str| vals.get(k).copied().unwrap_or(f64::NAN);
    let pt = |k: &str| -> (f64, f64) {
        let o = p.get(k).and_then(Value::as_object);
        (o.map_or(f64::NAN, |o| nf(o, "x")), o.map_or(f64::NAN, |o| nf(o, "y")))
    };
    let kind = s_of(&p, "kind");
    let mut changes: Vec<(String, f64)> = Vec::new();
    if part == "pt" && kind == "point" {
        changes.push((format!("X{n}"), t.0));
        changes.push((format!("Y{n}"), t.1));
    } else if kind == "linear" {
        let u = p.get("u").and_then(Value::as_object).cloned().unwrap_or_default();
        let (ux, uy) = (nf(&u, "x"), nf(&u, "y"));
        let p1 = pt("p1");
        let (s, d) = (g(&format!("S{n}")), g(&format!("D{n}")));
        let base = (p1.0 + s * ux, p1.1 + s * uy);
        if part == "p2" {
            changes.push((format!("D{n}"), (t.0 - base.0) * ux + (t.1 - base.1) * uy));
        } else {
            // the base end moves, the far end stays: the distance takes up what the base gave
            let s2 = (t.0 - p1.0) * ux + (t.1 - p1.1) * uy;
            let d2 = fit_distance(d - (s2 - s), Some(&p));
            changes.push((format!("S{n}"), s + d - d2));
            changes.push((format!("D{n}"), d2));
        }
    } else if kind == "rotation" && part == "p2" {
        let p1 = pt("p1");
        changes.push((format!("A{n}"), ((t.1 - p1.1).jatan2(t.0 - p1.0) * 180.0 / std::f64::consts::PI + 360.0) % 360.0));
    } else if kind == "xy" {
        let p1 = pt("p1");
        let (sx, sy) = (nf(&p, "sx"), nf(&p, "sy"));
        let b = (p1.0 + g(&format!("XS{n}")), p1.1 + g(&format!("YS{n}")));
        let en = (b.0 + sx * g(&format!("XD{n}")), b.1 + sy * g(&format!("YD{n}")));
        if part == "p2" {
            changes.push((format!("XD{n}"), sx * (t.0 - b.0)));
            changes.push((format!("YD{n}"), sy * (t.1 - b.1)));
        } else if part == "p1" {
            changes.push((format!("XS{n}"), t.0 - p1.0));
            changes.push((format!("YS{n}"), t.1 - p1.1));
            changes.push((format!("XD{n}"), sx * (en.0 - t.0)));
            changes.push((format!("YD{n}"), sy * (en.1 - t.1)));
        } else {
            return None;
        }
    } else if kind == "polar" && part == "p1" {
        let rec =
            values_of_ref(e).into_iter().find(|x| js::to_number_opt(x.get("node")) == node && x.get("node").is_some_and(Value::is_number));
        let p2 = rec.as_ref().and_then(|r| r.get("p2")).filter(|v| js::truthy(Some(v)))?;
        let (ex, ey) = (js::to_number_opt(p2.get("x")), js::to_number_opt(p2.get("y")));
        changes.push((format!("PD{n}"), js::hypot(ex - t.0, ey - t.1)));
        changes.push((format!("PA{n}"), ((ey - t.1).jatan2(ex - t.0) * 180.0 / std::f64::consts::PI + 360.0) % 360.0));
    } else {
        return None;
    }
    let pl = plan(doc, e, &changes).ok()?;
    if !pl.moved {
        return None;
    }
    let name = copy_for(doc, &pl.block, &pl.def, &pl.all, &pl.defs, !doc.in_change())?;
    let values = ref_values_for(&pl.m.model, &pl.m.spec, &pl.vals, &values_of_ref(e));
    Some(with_values(e, &name, values))
}
