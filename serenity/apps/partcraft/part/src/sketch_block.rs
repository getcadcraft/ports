//! sketch-block.js (0.17.0) — sketch blocks (0.14 MW.334): a piece of sketch geometry kept once under a name and placed many
//! times. `part.sketchBlocks` is the one list of definitions; a sketch holds `blocks` (instances) and `blockDefs` (a copy of the
//! definitions its instances use). Every function works on the part's JSON, as the JS does; the ones that change a sketch take
//! `&mut Value`.

use crate::i18n::t;
use crate::{js, jv};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

pub const FILE_FORMAT: &str = "partcraft-sketch-block";
pub const FILE_VERSION: f64 = 1.0;
pub const MAX_BLOCKS: usize = 200;
pub const MAX_ENTITIES: usize = 2000;
pub const BLOCK_TYPES: [&str; 5] = ["point", "line", "circle", "arc", "spline"];
pub const PART_VERSION: f64 = 52.0;

const POINT_KEYS: [&str; 8] = ["p1", "p2", "c", "s", "e", "m", "p0", "a"];

fn num(v: Option<&Value>) -> bool {
    v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x.abs() < 1e9)
}
fn plain_id(s: &str) -> bool {
    let mut it = s.chars();
    let ok0 = it.next().is_some_and(|c| c.is_ascii_alphabetic());
    ok0 && s.chars().count() <= 41 && it.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':' || c == '-')
}
fn is_id(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(plain_id)
}
fn s_of(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}

/// The point ids an entity is built on (`refsOf`).
fn refs_of(e: &Value) -> Vec<String> {
    match e.get("type").and_then(Value::as_str) {
        Some("spline") => jv::arr(e.get("pts")).iter().map(|x| js::str_of(Some(x))).collect(),
        Some("point") => Vec::new(),
        _ => POINT_KEYS.iter().filter_map(|k| e.get(*k).filter(|v| jv::truthy(Some(v))).map(|v| js::str_of(Some(v)))).collect::<Vec<_>>(),
    }
}

/// `isCopyId(id)`: is this id a part of a placed copy (`k1:l3`)?
pub fn is_copy_id(id: &Value) -> bool {
    id.as_str().is_some_and(|s| s.contains(':'))
}
/// `instOfId(sk, id)`.
pub fn inst_of_id<'a>(sk: &'a Value, id: &Value) -> Option<&'a Value> {
    let s = id.as_str().filter(|s| s.contains(':'))?;
    let head = &s[..s.find(':').unwrap_or(s.len())];
    jv::arr(sk.get("blocks")).iter().find(|i| s_of(i.get("id")) == Some(head))
}
/// `hasBlocks(sk)`.
pub fn has_blocks(sk: &Value) -> bool {
    sk.get("blocks").and_then(Value::as_array).is_some_and(|a| !a.is_empty())
}
/// `defOf(sk, id)`.
pub fn def_of<'a>(sk: &'a Value, id: &str) -> Option<&'a Value> {
    jv::arr(sk.get("blockDefs")).iter().find(|d| s_of(d.get("id")) == Some(id))
}

/// `placer(def, at, angle, scale)`: a function from the definition's point to the sketch's.
pub fn placer(def: &Value, at: [f64; 2], angle: f64, scale: f64) -> impl Fn([f64; 2]) -> [f64; 2] {
    let a = angle * std::f64::consts::PI / 180.0;
    let (c, s) = (js::cos(a), js::sin(a));
    let base = [
        jv::as_num(def.get("base").and_then(|b| b.get(0))).unwrap_or(f64::NAN),
        jv::as_num(def.get("base").and_then(|b| b.get(1))).unwrap_or(f64::NAN),
    ];
    move |[x, y]| {
        let (dx, dy) = ((x - base[0]) * scale, (y - base[1]) * scale);
        [at[0] + c * dx - s * dy, at[1] + s * dx + c * dy]
    }
}
fn angle_of(inst: &Value) -> f64 {
    match inst.get("angle") {
        Some(v) if jv::truthy(Some(v)) => jv::as_num(Some(v)).unwrap_or(f64::NAN),
        _ => 0.0,
    }
}
fn scale_of(inst: &Value) -> f64 {
    jv::as_num(inst.get("scale")).unwrap_or(f64::NAN)
}
fn at_point<'a>(sk: &'a Value, inst: &Value) -> Option<&'a Value> {
    jv::arr(sk.get("entities")).iter().find(|e| e.get("id") == inst.get("at") && jv::is_str(e.get("type"), "point"))
}
fn xy(e: &Value) -> [f64; 2] {
    [jv::as_num(e.get("x")).unwrap_or(f64::NAN), jv::as_num(e.get("y")).unwrap_or(f64::NAN)]
}

fn construction(e: &Value, o: &mut Value) {
    if jv::truthy(e.get("construction")) {
        jv::set(o, "construction", true.into());
    }
}

/// `instanceEntities(sk, inst)`: the instance's own geometry as sketch entities with the stable ids `k1:l3`.
pub fn instance_entities(sk: &Value, inst: &Value) -> Vec<Value> {
    let Some(def) = def_of(sk, &js::str_of(inst.get("block"))) else { return Vec::new() };
    let Some(at) = at_point(sk, inst) else { return Vec::new() };
    let put = placer(def, xy(at), angle_of(inst), scale_of(inst));
    let iid = js::str_of(inst.get("id"));
    let nm = |id: Option<&Value>| format!("{iid}:{}", js::str_of(id));
    let mut out = Vec::new();
    for e in jv::arr(def.get("entities")) {
        match e.get("type").and_then(Value::as_str) {
            Some("point") => {
                let [x, y] = put(xy(e));
                let mut o = json!({"id": nm(e.get("id")), "type": "point", "x": jv::num(x), "y": jv::num(y), "derived": iid});
                construction(e, &mut o);
                out.push(o);
            }
            Some("line") => {
                let mut o = json!({"id": nm(e.get("id")), "type": "line", "p1": nm(e.get("p1")), "p2": nm(e.get("p2")), "derived": iid});
                construction(e, &mut o);
                out.push(o);
            }
            Some("circle") => {
                let mut o = json!({"id": nm(e.get("id")), "type": "circle", "c": nm(e.get("c")), "r": jv::num(jv::n(e, "r") * scale_of(inst)), "derived": iid});
                construction(e, &mut o);
                out.push(o);
            }
            Some("arc") => {
                let mut o = json!({"id": nm(e.get("id")), "type": "arc", "c": nm(e.get("c")), "s": nm(e.get("s")), "e": nm(e.get("e")), "derived": iid});
                construction(e, &mut o);
                out.push(o);
            }
            Some("spline") => {
                let mut o = e.clone();
                jv::set(&mut o, "id", nm(e.get("id")).into());
                jv::set(&mut o, "pts", Value::Array(jv::arr(e.get("pts")).iter().map(|p| nm(Some(p)).into()).collect()));
                jv::set(&mut o, "derived", iid.clone().into());
                let turn = angle_of(inst) * std::f64::consts::PI / 180.0;
                for k in ["a0", "a1"] {
                    if let Some(x) = e.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()) {
                        jv::set(&mut o, k, jv::num(js::atan2(js::sin(x + turn), js::cos(x + turn))));
                    }
                }
                out.push(o);
            }
            _ => {}
        }
    }
    out
}

fn scaled(loops: &Value, k: f64) -> Value {
    if k == 1.0 {
        return loops.clone();
    }
    Value::Array(
        jv::arr(Some(loops))
            .iter()
            .map(|l| Value::Array(jv::arr(Some(l)).iter().map(|v| jv::num(jv::as_num(Some(v)).unwrap_or(f64::NAN) * k)).collect()))
            .collect(),
    )
}

/// `instanceTexts(sk, inst)`: the instance's texts as sketch text records with the ids `k1:t3`: placed, turned and scaled.
pub fn instance_texts(sk: &Value, inst: &Value) -> Vec<Value> {
    let Some(def) = def_of(sk, &js::str_of(inst.get("block"))) else { return Vec::new() };
    let Some(at) = at_point(sk, inst) else { return Vec::new() };
    if !jv::truthy(def.get("texts")) {
        return Vec::new();
    }
    let put = placer(def, xy(at), angle_of(inst), scale_of(inst));
    let sc = scale_of(inst);
    let iid = js::str_of(inst.get("id"));
    jv::arr(def.get("texts"))
        .iter()
        .map(|r| {
            let [x, y] = put(xy(r));
            let mut o = r.clone();
            jv::set(&mut o, "id", format!("{iid}:{}", js::str_of(r.get("id"))).into());
            jv::set(&mut o, "x", jv::num(x));
            jv::set(&mut o, "y", jv::num(y));
            let ra = if jv::truthy(r.get("angle")) { jv::n(r, "angle") } else { 0.0 };
            jv::set(&mut o, "angle", jv::num(ra + angle_of(inst)));
            jv::set(&mut o, "size", jv::num(jv::n(r, "size") * sc));
            jv::set(&mut o, "loops", scaled(&r.get("loops").filter(|l| jv::truthy(Some(l))).cloned().unwrap_or_else(|| json!([])), sc));
            jv::set(&mut o, "derived", iid.clone().into());
            if jv::truthy(r.get("strokes")) {
                jv::set(&mut o, "strokes", scaled(&r["strokes"], sc));
            }
            if jv::truthy(o.get("path")) {
                for k in ["path", "glyphs", "placed"] {
                    jv::del(&mut o, k);
                }
            }
            if let Some(st) = r.get("stencil").filter(|s| jv::truthy(Some(s))) {
                let mut s2 = st.clone();
                jv::set(&mut s2, "width", jv::num(jv::n(st, "width") * sc));
                if st.get("height").is_some_and(|h| !h.is_null()) {
                    jv::set(&mut s2, "height", jv::num(jv::n(st, "height") * sc));
                }
                jv::set(&mut o, "stencil", s2);
            }
            o
        })
        .collect()
}

/// `derivedById(sk, id)`: one derived entity by its id.
pub fn derived_by_id(sk: &Value, id: &Value) -> Option<Value> {
    let inst = inst_of_id(sk, id)?;
    instance_entities(sk, inst).into_iter().find(|e| e.get("id") == Some(id))
}
/// `derived(sk)`: all derived geometry of the sketch.
pub fn derived(sk: &Value) -> Vec<Value> {
    if has_blocks(sk) { jv::arr(sk.get("blocks")).iter().flat_map(|i| instance_entities(sk, i)).collect() } else { Vec::new() }
}

/// `withDerived(sk)`: a copy of the sketch with the instances' geometry added as plain entities (for profile finding); the
/// sketch itself (a clone) when it has none.
pub fn with_derived(sk: &Value) -> Value {
    if !has_blocks(sk) {
        return sk.clone();
    }
    let texts: Vec<Value> = jv::arr(sk.get("blocks")).iter().flat_map(|i| instance_texts(sk, i)).collect();
    let mut o = sk.clone();
    let mut ents: Vec<Value> = jv::arr(sk.get("entities")).to_vec();
    ents.extend(derived(sk));
    jv::set(&mut o, "entities", Value::Array(ents));
    if !texts.is_empty() || jv::truthy(sk.get("texts")) {
        let mut all: Vec<Value> = jv::arr(sk.get("texts")).to_vec();
        all.extend(texts);
        jv::set(&mut o, "texts", Value::Array(all));
    }
    jv::set(&mut o, "blocks", json!([]));
    o
}

/// `counts(sketches)`: how many instances use each block → `{ id: count }`.
pub fn counts(sketches: &[Value]) -> Value {
    let mut n: Map<String, Value> = Map::new();
    for sk in sketches {
        for i in jv::arr(sk.get("blocks")) {
            let k = js::str_of(i.get("block"));
            let c = n.get(&k).and_then(Value::as_f64).unwrap_or(0.0) + 1.0;
            n.insert(k, jv::num(c));
        }
    }
    Value::Object(n)
}

fn uniq(list: &[Value], prefix: &str, seq: usize) -> String {
    let mut n = seq;
    while list.iter().any(|x| s_of(x.get("id")) == Some(format!("{prefix}{n}").as_str())) {
        n += 1;
    }
    format!("{prefix}{n}")
}
/// `freeId(list)`: an id no block uses.
pub fn free_id(list: &[Value]) -> String {
    uniq(list, "B", list.len() + 1)
}
/// `freeName(list, want)`: a name nobody else in the list uses.
pub fn free_name(list: &[Value], want: &str) -> String {
    let mut n = 2;
    let mut nm = want.to_string();
    while list.iter().any(|b| s_of(b.get("name")) == Some(nm.as_str())) {
        nm = format!("{want} {n}");
        n += 1;
    }
    nm
}

fn seq_take(sk: &mut Value) -> f64 {
    let s = jv::n(sk, "seq");
    jv::set(sk, "seq", jv::num(s + 1.0));
    s
}
fn push(o: &mut Value, k: &str, v: Value) {
    if !o.get(k).is_some_and(Value::is_array) {
        jv::set(o, k, json!([]));
    }
    if let Some(a) = o.get_mut(k).and_then(Value::as_array_mut) {
        a.push(v);
    }
}

/// What `makeBlock` / `insertBlock` / `explode` answer: the new definition and instance, or the message.
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    Error(String),
    Block { block: Value, instance: Value, dropped_outer: usize },
}

/// `makeBlock(sk, blocks, ids, name, baseXY, removeEntities)`: the selected entities become a definition in `blocks` and ONE
/// instance in `sk`, at the base point's place. `remove` is the sketch editor's `removeEntities(sk, ids)`.
pub fn make_block(
    sk: &mut Value,
    blocks: &mut Vec<Value>,
    ids: &[String],
    name: &Value,
    base_xy: Option<&Value>,
    remove: &dyn Fn(&mut Value, &[String]),
) -> Made {
    let sel: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let in_sel = |e: &Value| s_of(e.get("id")).is_some_and(|i| sel.contains(i));
    let picked: Vec<Value> = jv::arr(sk.get("entities"))
        .iter()
        .filter(|e| in_sel(e) && !jv::is_str(e.get("type"), "point") && BLOCK_TYPES.iter().any(|b| jv::is_str(e.get("type"), b)))
        .cloned()
        .collect();
    let words: Vec<Value> = jv::arr(sk.get("texts")).iter().filter(|r| in_sel(r)).cloned().collect();
    if picked.is_empty() && words.is_empty() {
        return Made::Error(t("model.block.nothing", &[]));
    }
    if jv::arr(sk.get("entities"))
        .iter()
        .any(|e| in_sel(e) && !jv::is_str(e.get("type"), "point") && !BLOCK_TYPES.iter().any(|b| jv::is_str(e.get("type"), b)))
    {
        return Made::Error(t("model.block.holds", &[]));
    }
    if blocks.len() >= MAX_BLOCKS {
        return Made::Error(t("model.block.too_many", &[]));
    }
    let mut pts: Vec<String> = Vec::new();
    let mut pset: HashSet<String> = HashSet::new();
    for e in &picked {
        for p in refs_of(e) {
            if pset.insert(p.clone()) {
                pts.push(p);
            }
        }
    }
    if pset.contains("O") {
        return Made::Error(t("model.block.origin", &[]));
    }
    for e in jv::arr(sk.get("entities")) {
        if !jv::is_str(e.get("type"), "point") && !in_sel(e) && refs_of(e).iter().any(|p| pset.contains(p)) {
            return Made::Error(t("model.block.shared_point", &[]));
        }
    }
    let ent_by = |id: &str| jv::arr(sk.get("entities")).iter().find(|e| s_of(e.get("id")) == Some(id)).cloned();
    let mut ents: Vec<Value> = pts.iter().map(|id| ent_by(id).unwrap_or(Value::Null)).collect();
    ents.extend(picked.iter().cloned());
    let base: [f64; 2] = match base_xy.and_then(Value::as_array).filter(|b| b.iter().all(|v| num(Some(v)))) {
        Some(b) if !b.is_empty() => [jv::as_num(b.first()).unwrap_or(f64::NAN), jv::as_num(b.get(1)).unwrap_or(f64::NAN)],
        _ => match ents.first() {
            Some(f) => xy(f),
            None => xy(&words[0]),
        },
    };
    let picked_ids: HashSet<String> = picked.iter().map(|e| js::str_of(e.get("id"))).collect();
    let covers = |c: &Value| {
        jv::arr(c.get("refs")).iter().all(|r| {
            let r = js::str_of(Some(r));
            pset.contains(&r) || picked_ids.contains(&r)
        })
    };
    let inner: Vec<Value> = jv::arr(sk.get("constraints")).iter().filter(|c| covers(c)).cloned().collect();
    let inner_ids: HashSet<String> = inner.iter().map(|c| js::str_of(c.get("id"))).collect();
    let outer: Vec<Value> = jv::arr(sk.get("constraints"))
        .iter()
        .filter(|c| {
            !inner_ids.contains(&js::str_of(c.get("id")))
                && jv::arr(c.get("refs")).iter().any(|r| {
                    let r = js::str_of(Some(r));
                    pset.contains(&r) || picked_ids.contains(&r)
                })
        })
        .cloned()
        .collect();
    let want = if jv::truthy(Some(name)) { js::trim(&js::str_of(Some(name))).to_string() } else { String::new() };
    let nm0 = if want.is_empty() { free_name(blocks, &t("model.block.default_name", &[])) } else { js::slice16(&want, 60) };
    let mut def = json!({"id": uniq(blocks, "B", blocks.len() + 1), "name": nm0, "base": [jv::num(base[0]), jv::num(base[1])], "seq": sk.get("seq").cloned().unwrap_or(Value::Null),
        "entities": ents, "constraints": inner});
    if let Some(es) = def.get_mut("entities").and_then(Value::as_array_mut) {
        for e in es {
            for k in ["blend", "formula", "proj"] {
                jv::del(e, k);
            }
            if e.get("src").and_then(|s| s.get("sketch")).is_some_and(|x| jv::truthy(Some(x))) {
                jv::del(e, "src");
            }
        }
    }
    if !words.is_empty() {
        jv::set(&mut def, "texts", Value::Array(words.clone()));
    }
    let final_name = free_name(blocks, &js::str_of(def.get("name")));
    jv::set(&mut def, "name", final_name.into());
    let mut gone: Vec<String> = pts.clone();
    gone.extend(picked.iter().map(|e| js::str_of(e.get("id"))));
    gone.extend(words.iter().map(|r| js::str_of(r.get("id"))));
    remove(sk, &gone);
    let outer_ids: HashSet<String> = outer.iter().map(|c| js::str_of(c.get("id"))).collect();
    let kept: Vec<Value> =
        jv::arr(sk.get("constraints")).iter().filter(|c| !outer_ids.contains(&js::str_of(c.get("id")))).cloned().collect();
    jv::set(sk, "constraints", Value::Array(kept));
    let at_id = format!("p{}", js::num_str(seq_take(sk)));
    push(sk, "entities", json!({"id": at_id, "type": "point", "x": jv::num(base[0]), "y": jv::num(base[1])}));
    let inst = json!({"id": format!("k{}", js::num_str(seq_take(sk))), "block": def["id"], "at": at_id, "angle": 0, "scale": 1});
    push(sk, "blocks", inst.clone());
    blocks.push(def.clone());
    sync_defs(sk, blocks);
    Made::Block { block: def, instance: inst, dropped_outer: outer.len() }
}

/// `insertBlock(sk, blocks, blockId, xy, angle, scale)`: place one more instance.
pub fn insert_block(sk: &mut Value, blocks: &[Value], block_id: &str, at: &[Value], angle: f64, scale: f64) -> Made {
    if !blocks.iter().any(|b| s_of(b.get("id")) == Some(block_id)) {
        return Made::Error(t("model.block.missing", &[]));
    }
    if !(scale > 0.0) || !num(Some(&jv::num(scale))) || !num(Some(&jv::num(angle))) || !at.iter().all(|v| num(Some(v))) {
        return Made::Error(t("model.block.bad_place", &[]));
    }
    let at_id = format!("p{}", js::num_str(seq_take(sk)));
    push(
        sk,
        "entities",
        json!({"id": at_id, "type": "point", "x": at.first().cloned().unwrap_or(Value::Null), "y": at.get(1).cloned().unwrap_or(Value::Null)}),
    );
    let inst = json!({"id": format!("k{}", js::num_str(seq_take(sk))), "block": block_id, "at": at_id, "angle": jv::num(angle), "scale": jv::num(scale)});
    push(sk, "blocks", inst.clone());
    sync_defs(sk, blocks);
    Made::Block { block: Value::Null, instance: inst, dropped_outer: 0 }
}

/// `syncDefs(sk, blocks)`: copy into `sk.blockDefs` the definitions its instances use; the sketch holds none when it has no instance.
pub fn sync_defs(sk: &mut Value, blocks: &[Value]) {
    let used: HashSet<String> = jv::arr(sk.get("blocks")).iter().map(|i| js::str_of(i.get("block"))).collect();
    let defs: Vec<Value> = blocks.iter().filter(|b| used.contains(&js::str_of(b.get("id")))).cloned().collect();
    if defs.is_empty() {
        jv::del(sk, "blockDefs");
    } else {
        jv::set(sk, "blockDefs", Value::Array(defs));
    }
    if jv::arr(sk.get("blocks")).is_empty() {
        jv::del(sk, "blocks");
    }
}

/// `explode(sk, instId)`: the instance becomes plain entities at their solved places (new ids from the sketch's counter) →
/// `Ok(entities made)` or the message.
pub fn explode(sk: &mut Value, inst_id: &str) -> Result<usize, String> {
    let Some(inst) = jv::arr(sk.get("blocks")).iter().find(|i| s_of(i.get("id")) == Some(inst_id)).cloned() else {
        return Err(t("model.block.missing", &[]));
    };
    let ents = instance_entities(sk, &inst);
    let mut map: Vec<(String, String)> = Vec::new();
    for e in &ents {
        let ty = e.get("type").and_then(Value::as_str).unwrap_or("");
        let p = match ty {
            "point" => 'p',
            "line" => 'l',
            "circle" => 'c',
            "spline" => 's',
            _ => 'a',
        };
        map.push((js::str_of(e.get("id")), format!("{p}{}", js::num_str(seq_take(sk)))));
    }
    let lookup = |id: &str| map.iter().find(|(k, _)| k == id).map(|(_, v)| v.clone());
    let words = instance_texts(sk, &inst);
    let def = def_of(sk, &js::str_of(inst.get("block"))).cloned();
    for e in &ents {
        let mut o = e.clone();
        jv::set(&mut o, "id", lookup(&js::str_of(e.get("id"))).map_or(Value::Null, Into::into));
        jv::del(&mut o, "derived");
        for k in ["p1", "p2", "c", "s", "e"] {
            if jv::truthy(o.get(k)) {
                let v = lookup(&js::str_of(o.get(k))).map_or(Value::Null, Into::into);
                jv::set(&mut o, k, v);
            }
        }
        if let Some(p) = o.get("pts").and_then(Value::as_array).cloned() {
            jv::set(&mut o, "pts", Value::Array(p.iter().map(|x| lookup(&js::str_of(Some(x))).map_or(Value::Null, Into::into)).collect()));
        }
        push(sk, "entities", o);
    }
    for r in &words {
        let mut o = r.clone();
        jv::del(&mut o, "derived");
        jv::set(&mut o, "id", format!("t{}", js::num_str(seq_take(sk))).into());
        push(sk, "texts", o);
    }
    if let Some(cs) = sk.get_mut("constraints").and_then(Value::as_array_mut) {
        for c in cs {
            if let Some(refs) = c.get("refs").and_then(Value::as_array).cloned() {
                let nr: Vec<Value> = refs.iter().map(|r| lookup(&js::str_of(Some(r))).map_or_else(|| r.clone(), Into::into)).collect();
                jv::set(c, "refs", Value::Array(nr));
            }
        }
    }
    if let Some(def) = def {
        let scale = scale_of(&inst);
        for c in jv::arr(def.get("constraints")) {
            let refs: Vec<Option<String>> =
                jv::arr(c.get("refs")).iter().map(|r| lookup(&format!("{inst_id}:{}", js::str_of(Some(r))))).collect();
            if refs.iter().any(Option::is_none) {
                continue;
            }
            let mut k = c.clone();
            jv::set(&mut k, "id", format!("r{}", js::num_str(seq_take(sk))).into());
            jv::set(&mut k, "refs", Value::Array(refs.into_iter().map(|r| r.map_or(Value::Null, Into::into)).collect()));
            let ty = js::str_of(c.get("type"));
            if c.get("value").is_some_and(Value::is_number)
                && ["distance", "hdistance", "vdistance", "radius", "diameter", "arclength", "major", "minor"].contains(&ty.as_str())
            {
                jv::set(&mut k, "value", jv::num(jv::n(c, "value") * scale));
            }
            jv::del(&mut k, "off");
            jv::del(&mut k, "at");
            if ["hdistance", "vdistance", "angle", "fix", "horizontal", "vertical"].contains(&ty.as_str()) {
                continue;
            }
            push(sk, "constraints", k);
        }
    }
    let rest: Vec<Value> = jv::arr(sk.get("blocks")).iter().filter(|i| s_of(i.get("id")) != Some(inst_id)).cloned().collect();
    jv::set(sk, "blocks", Value::Array(rest));
    let keep_at = |e: &Value| {
        s_of(e.get("id")) != s_of(inst.get("at"))
            || jv::arr(sk.get("constraints")).iter().any(|c| jv::arr(c.get("refs")).iter().any(|r| Some(r) == e.get("id")))
    };
    let kept: Vec<Value> = jv::arr(sk.get("entities")).iter().filter(|e| keep_at(e)).cloned().collect();
    jv::set(sk, "entities", Value::Array(kept));
    if jv::arr(sk.get("blocks")).is_empty() {
        jv::del(sk, "blocks");
        jv::del(sk, "blockDefs");
    }
    Ok(ents.len() + words.len())
}

/// `removeInstance(sk, instId)`: delete an instance and its base point.
pub fn remove_instance(sk: &mut Value, inst_id: &str) -> bool {
    let Some(inst) = jv::arr(sk.get("blocks")).iter().find(|i| s_of(i.get("id")) == Some(inst_id)).cloned() else { return false };
    let rest: Vec<Value> = jv::arr(sk.get("blocks")).iter().filter(|i| s_of(i.get("id")) != Some(inst_id)).cloned().collect();
    jv::set(sk, "blocks", Value::Array(rest));
    let pref = format!("{inst_id}:");
    let cons: Vec<Value> = jv::arr(sk.get("constraints"))
        .iter()
        .filter(|c| !jv::arr(c.get("refs")).iter().any(|r| Some(r) == inst.get("at") || js::str_of(Some(r)).starts_with(&pref)))
        .cloned()
        .collect();
    jv::set(sk, "constraints", Value::Array(cons));
    let ents: Vec<Value> = jv::arr(sk.get("entities")).iter().filter(|e| e.get("id") != inst.get("at")).cloned().collect();
    jv::set(sk, "entities", Value::Array(ents));
    if jv::arr(sk.get("blocks")).is_empty() {
        jv::del(sk, "blocks");
        jv::del(sk, "blockDefs");
    }
    true
}

/// `dropLost(sk)`: drop relations and dimensions that name derived ids which no longer exist; → the dropped ones.
pub fn drop_lost(sk: &mut Value) -> Vec<Value> {
    let have: HashSet<String> = derived(sk).iter().map(|e| js::str_of(e.get("id"))).collect();
    let (lost, kept): (Vec<Value>, Vec<Value>) = jv::arr(sk.get("constraints"))
        .iter()
        .cloned()
        .partition(|c| jv::arr(c.get("refs")).iter().any(|r| is_copy_id(r) && !have.contains(&js::str_of(Some(r)))));
    if !lost.is_empty() {
        jv::set(sk, "constraints", Value::Array(kept));
    }
    lost
}

/// `writeBack(blocks, blockId, edited, sketches)`: replace a definition's geometry (the edited sketch's entities and relations)
/// → `{ lost, dropped: [(sketch index, relation)] }` or the message.
pub fn write_back(
    blocks: &mut [Value],
    block_id: &str,
    edited: &Value,
    sketches: &mut [Value],
) -> Result<(usize, Vec<(usize, Value)>), String> {
    let Some(pos) = blocks.iter().position(|b| s_of(b.get("id")) == Some(block_id)) else { return Err(t("model.block.missing", &[])) };
    {
        let def = &mut blocks[pos];
        let mut ents: Vec<Value> =
            jv::arr(edited.get("entities")).iter().filter(|e| BLOCK_TYPES.iter().any(|b| jv::is_str(e.get("type"), b))).cloned().collect();
        for e in &mut ents {
            for k in ["blend", "formula", "proj"] {
                jv::del(e, k);
            }
            if e.get("src").and_then(|s| s.get("sketch")).is_some_and(|x| jv::truthy(Some(x))) {
                jv::del(e, "src");
            }
        }
        jv::set(def, "entities", Value::Array(ents));
        jv::set(def, "constraints", edited.get("constraints").cloned().unwrap_or(Value::Null));
        if jv::arr(edited.get("texts")).is_empty() {
            jv::del(def, "texts");
        } else {
            jv::set(def, "texts", edited["texts"].clone());
        }
        jv::set(def, "seq", edited.get("seq").cloned().unwrap_or(Value::Null));
    }
    let mut dropped = Vec::new();
    for (at, sk) in sketches.iter_mut().enumerate() {
        if has_blocks(sk) {
            sync_defs(sk, blocks);
            for c in drop_lost(sk) {
                dropped.push((at, c));
            }
        }
    }
    Ok((dropped.len(), dropped))
}

/// `definitionSketch(def)`: the definition alone as a sketch, for Edit block.
pub fn definition_sketch(def: &Value) -> Value {
    let seq = if jv::truthy(def.get("seq")) { def["seq"].clone() } else { json!(1) };
    let mut o = json!({"seq": seq, "entities": def.get("entities").cloned().unwrap_or(Value::Null), "constraints": def.get("constraints").filter(|c| jv::truthy(Some(c))).cloned().unwrap_or_else(|| json!([]))});
    if let Some(t) = def.get("texts").filter(|t| jv::truthy(Some(t))) {
        jv::set(&mut o, "texts", t.clone());
    }
    o
}

// ---------------------------------------------------------------- file data (untrusted)

fn bad(key: &str) -> String {
    t(key, &[])
}

/// `readDef(d, ids)`.
fn read_def(d: &Value, ids: &mut HashSet<String>) -> Result<Value, String> {
    let id = d.get("id").and_then(Value::as_str).filter(|s| plain_id(s) && !ids.contains(*s)).map(str::to_string);
    let Some(id) = id.filter(|_| d.is_object()) else { return Err(bad("model.block.file.bad_id")) };
    ids.insert(id.clone());
    let base_ok = d.get("base").and_then(Value::as_array).is_some_and(|b| b.len() == 2 && b.iter().all(|v| num(Some(v))));
    let ents_in = d.get("entities").and_then(Value::as_array).filter(|a| a.len() <= MAX_ENTITIES);
    let (true, Some(ents_in)) = (base_ok, ents_in) else { return Err(bad("model.block.file.bad_block")) };
    let mut eid: HashSet<String> = HashSet::new();
    let mut ents: Vec<Value> = Vec::new();
    let mut curves: Vec<Value> = Vec::new();
    for e in ents_in {
        let Some(eidv) = e.get("id").and_then(Value::as_str).filter(|s| plain_id(s) && !eid.contains(*s)) else {
            return Err(bad("model.block.file.bad_block"));
        };
        eid.insert(eidv.to_string());
        let ty = e.get("type").and_then(Value::as_str).unwrap_or("");
        if ty == "spline" {
            let mut c = e.clone();
            for k in ["blend", "formula", "proj"] {
                jv::del(&mut c, k);
            }
            curves.push(c);
            continue;
        }
        let k = e.get("construction") == Some(&Value::Bool(true));
        let mut o = Map::new();
        o.insert("id".into(), eidv.into());
        o.insert("type".into(), ty.into());
        let str_f = |k: &str| e.get(k).filter(|v| v.is_string()).cloned();
        match ty {
            "point" if num(e.get("x")) && num(e.get("y")) => {
                o.insert("x".into(), e["x"].clone());
                o.insert("y".into(), e["y"].clone());
            }
            "line" if str_f("p1").is_some() && str_f("p2").is_some() => {
                o.insert("p1".into(), e["p1"].clone());
                o.insert("p2".into(), e["p2"].clone());
            }
            "circle" if str_f("c").is_some() && num(e.get("r")) && e["r"].as_f64().is_some_and(|r| r > 0.0) => {
                o.insert("c".into(), e["c"].clone());
                o.insert("r".into(), e["r"].clone());
            }
            "arc" if str_f("c").is_some() && str_f("s").is_some() && str_f("e").is_some() => {
                for key in ["c", "s", "e"] {
                    o.insert(key.into(), e[key].clone());
                }
            }
            _ => return Err(bad("model.block.file.bad_block")),
        }
        if k {
            o.insert("construction".into(), true.into());
        }
        ents.push(Value::Object(o));
    }
    let is_pt = |id: &Value| ents.iter().any(|e| e.get("id") == Some(id) && jv::is_str(e.get("type"), "point"));
    for e in &ents {
        for key in ["p1", "p2", "c", "s", "e"] {
            if let Some(v) = e.get(key)
                && !is_pt(v)
            {
                return Err(bad("model.block.file.bad_block"));
            }
        }
    }
    let mut texts: Vec<Value> = Vec::new();
    if !curves.is_empty() || d.get("texts").is_some_and(|x| !x.is_null()) {
        let mut all: Vec<Value> = ents.iter().filter(|e| jv::is_str(e.get("type"), "point")).cloned().collect();
        all.extend(curves.iter().cloned());
        let mut raw = json!({"seq": 1, "entities": all, "constraints": []});
        if let Some(tx) = d.get("texts").filter(|x| jv::truthy(Some(x))) {
            jv::set(&mut raw, "texts", tx.clone());
        }
        let got = crate::sketch::read_sketch(Some(&raw))?;
        ents.extend(jv::arr(got.get("entities")).iter().filter(|e| jv::is_str(e.get("type"), "spline")).cloned());
        texts = jv::arr(got.get("texts")).to_vec();
        if texts.iter().any(|r| eid.contains(&js::str_of(r.get("id")))) {
            return Err(bad("model.block.file.bad_block"));
        }
    }
    let mut cons: Vec<Value> = Vec::new();
    for c in jv::arr(d.get("constraints")).iter().take(5000) {
        let refs = c.get("refs").and_then(Value::as_array);
        if c.get("id").is_some_and(Value::is_string)
            && c.get("type").is_some_and(Value::is_string)
            && let Some(refs) = refs.filter(|r| r.iter().all(|x| eid.contains(&js::str_of(Some(x)))))
        {
            let mut o = Map::new();
            o.insert("id".into(), c["id"].clone());
            o.insert("type".into(), c["type"].clone());
            o.insert("refs".into(), Value::Array(refs.clone()));
            if num(c.get("value")) {
                o.insert("value".into(), c["value"].clone());
            }
            if c.get("value").and_then(Value::as_array).is_some_and(|a| a.iter().all(|x| num(Some(x)))) {
                o.insert("value".into(), c["value"].clone());
            }
            if let Some(sg) = c.get("sign").and_then(Value::as_f64).filter(|s| *s == 1.0 || *s == -1.0) {
                o.insert("sign".into(), jv::num(sg));
            }
            if c.get("side").and_then(Value::as_array).is_some_and(|s| {
                s.len() == refs.len() && s.iter().all(|x| x.as_str().is_some_and(|y| ["center", "near", "far"].contains(&y)))
            }) {
                o.insert("side".into(), c["side"].clone());
            }
            if c.get("over").and_then(Value::as_f64) == Some(-1.0) {
                o.insert("over".into(), json!(-1));
            }
            cons.push(Value::Object(o));
        }
    }
    let name = d
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !js::trim(s).is_empty())
        .map_or_else(|| id.clone(), |s| js::slice16(js::trim(s), 60));
    let seq = d.get("seq").and_then(Value::as_f64).filter(|s| s.fract() == 0.0 && *s > 0.0).map_or(json!(1), jv::num);
    let mut out = json!({"id": id, "name": name, "base": [d["base"][0].clone(), d["base"][1].clone()], "seq": seq, "entities": ents, "constraints": cons});
    if !texts.is_empty() {
        jv::set(&mut out, "texts", Value::Array(texts));
    }
    Ok(out)
}

/// `readBlocks(raw)`: the part's block list from untrusted data.
pub fn read_blocks(raw: Option<&Value>) -> Result<Vec<Value>, String> {
    let Some(raw) = raw.filter(|r| !r.is_null()) else { return Ok(Vec::new()) };
    let Some(a) = raw.as_array().filter(|a| a.len() <= MAX_BLOCKS) else { return Err(bad("model.block.file.bad_block")) };
    let mut ids = HashSet::new();
    a.iter().map(|d| read_def(d, &mut ids)).collect()
}

/// `readInstances(sk, raw, blocks)`: a sketch's instances from untrusted data; `sk` already holds its points.
pub fn read_instances(sk: &mut Value, raw: Option<&Value>, blocks: &[Value]) -> Result<(), String> {
    let Some(raw) = raw.and_then(Value::as_array).filter(|a| !a.is_empty()) else { return Ok(()) };
    let mut out: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = jv::arr(sk.get("entities")).iter().map(|e| js::str_of(e.get("id"))).collect();
    for i in raw.iter().take(5000) {
        let err = || Err(bad("model.block.file.bad_instance"));
        let Some(id) = i.get("id").and_then(Value::as_str).filter(|s| plain_id(s) && !seen.contains(*s)) else { return err() };
        if !blocks.iter().any(|b| b.get("id") == i.get("block")) {
            return err();
        }
        if !jv::arr(sk.get("entities")).iter().any(|e| e.get("id") == i.get("at") && jv::is_str(e.get("type"), "point")) {
            return err();
        }
        let angle = i.get("angle").filter(|a| !a.is_null());
        let scale = i.get("scale").filter(|a| !a.is_null());
        if !angle.is_none_or(|a| num(Some(a))) || !scale.is_none_or(|s| num(Some(s)) && s.as_f64().is_some_and(|x| x > 0.0)) {
            return err();
        }
        seen.insert(id.to_string());
        out.push(json!({"id": id, "block": i["block"].clone(), "at": i["at"].clone(), "angle": angle.cloned().unwrap_or(json!(0)), "scale": scale.cloned().unwrap_or(json!(1))}));
        let b = id.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_lowercase() && b[1..].iter().all(u8::is_ascii_digit) {
            let n = id[1..].parse::<f64>().unwrap_or(f64::NAN) + 1.0;
            let cur = jv::n(sk, "seq");
            jv::set(sk, "seq", jv::num(js::max(cur, n)));
        }
    }
    jv::set(sk, "blocks", Value::Array(out));
    sync_defs(sk, blocks);
    Ok(())
}

/// `usesBlockParts(part)`: a block holds a spline or text, or a sketch dimensions a part of a copy.
pub fn uses_block_parts(part: &Value) -> bool {
    jv::arr(part.get("sketchBlocks"))
        .iter()
        .any(|d| !jv::arr(d.get("texts")).is_empty() || jv::arr(d.get("entities")).iter().any(|e| jv::is_str(e.get("type"), "spline")))
        || jv::arr(part.get("features")).iter().any(|f| {
            jv::is_str(f.get("type"), "sketch")
                && f.get("sketch").is_some_and(|s| {
                    !jv::arr(s.get("blocks")).is_empty()
                        && jv::arr(s.get("constraints")).iter().any(|c| jv::arr(c.get("refs")).iter().any(is_copy_id))
                })
        })
}

/// `blockToFile(def)`.
pub fn block_to_file(def: &Value) -> Value {
    json!({"format": FILE_FORMAT, "version": FILE_VERSION, "app": "PartCraft", "block": def})
}
/// `blockFromFile(raw)`.
pub fn block_from_file(raw: &Value) -> Result<Value, String> {
    if raw.get("format").and_then(Value::as_str) != Some(FILE_FORMAT) {
        return Err(bad("model.block.file.not_block"));
    }
    match raw.get("version").and_then(Value::as_f64) {
        Some(v) if v.fract() == 0.0 && v <= FILE_VERSION => {}
        _ => return Err(bad("model.block.file.newer")),
    }
    read_def(raw.get("block").unwrap_or(&Value::Null), &mut HashSet::new())
}
