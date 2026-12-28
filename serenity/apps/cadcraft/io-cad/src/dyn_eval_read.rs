//! dyn-eval.js, the reading side (0.12 DB.7, DB.8): a dynamic block's evaluation graph, parameters and actions decoded from the
//! raw bits of the file's objects. Every layout is a `Spec gap:` found by experiment on AutoCAD's own saves (see dyn-eval.js).
//! The model goes to cc-cad-geom's `dyn_eval` (the part that runs it).
//!
//! `read_dyn_model(objects, ext_dict)` → the model, or None when the graph is missing or does not decode (the JS wraps all of it
//! in one try).

use cc_cad_geom::dyn_eval::DynModel;
use cc_cad_geom::jsmath::JsMath;
use cc_io_dwg::bits::{BitReader, Codepage, DwgError, Res, err};
use cc_io_dwg::objects::string_stream_start;
use cc_io_dwg::util::{to_u32, to_usize, unb64};
use cc_io_dwg::value::{Obj, V};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

use crate::dyn_blocks::hex_key;

const LIM_NODES: i32 = 5000;
const LIM_EDGES: i32 = 50000;
const LIM_LIST: i32 = 100_000;
const LIM_NAME: usize = 80;
const LIM_STRS: usize = 8300;

fn fin(v: f64) -> bool {
    v.is_finite()
}
/// `clean(s)`: control characters dropped, at most 80 UTF-16 units.
fn clean(s: &str) -> String {
    let t: String = s.chars().filter(|c| u32::from(*c) > 0x1f).collect();
    crate::text::slice16(&t, 0, LIM_NAME)
}
fn count(n: i32, max: i32) -> Res<i32> {
    if n < 0 || n > max { err(format!("count {n}")) } else { Ok(n) }
}
/// A JSON number (NaN and the infinities become null, as JSON.stringify does).
fn num(x: f64) -> Value {
    serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
}
fn xyz(a: [f64; 3]) -> (f64, f64) {
    (a[0], a[1])
}
fn pt(x: f64, y: f64) -> Value {
    json!({ "x": num(x), "y": num(y) })
}

/// A reader on a raw object's data bits (R2007+ strings from the string stream), as dynblock-read.js.
struct Raw {
    buf: Vec<u8>,
    ver: u32,
    n: usize,
}
impl Raw {
    fn of(raw: &Obj) -> Raw {
        let buf = unb64(raw.str("data").unwrap_or(""));
        let ver = match raw.get("ver") {
            Some(V::Num(v)) if *v != 0.0 && !v.is_nan() => to_u32(*v),
            _ => 15,
        };
        let n = match raw.get("n") {
            Some(V::Num(v)) => to_usize(*v),
            _ => buf.len().saturating_mul(8),
        };
        Raw { buf, ver, n }
    }
    fn reader(&self) -> BitReader<'_> {
        let mut r = BitReader::range(&self.buf, self.ver, Codepage::latin1(), 0, self.n);
        if self.ver >= 21 {
            match string_stream_start(&self.buf, self.n, 0) {
                Some((s, e)) => {
                    r.set_str(s, e);
                    r.end = s;
                }
                None => {
                    r.set_str(self.n, self.n);
                    r.end = self.n.saturating_sub(1);
                }
            }
        }
        r
    }
    /// The element header (BL x4, then its name) and every string after it: [name, string...]; and the reader after the header.
    fn head(&self) -> Res<(BitReader<'_>, Vec<String>)> {
        let mut r = self.reader();
        let mut strs: Vec<String> = Vec::new();
        let go = |r: &mut BitReader<'_>, strs: &mut Vec<String>| -> Res<()> {
            r.bl()?;
            r.bl()?;
            r.bl()?;
            r.bl()?;
            strs.push(clean(&r.tv()?));
            if let Some((p, e)) = r.str_pos {
                let mut s = BitReader::range(&self.buf, self.ver, Codepage::latin1(), p, e);
                while s.end.saturating_sub(s.pos) > 16 && strs.len() < LIM_STRS {
                    strs.push(clean(&s.tu()?));
                }
            }
            Ok(())
        };
        let _ = go(&mut r, &mut strs); // the strings end
        let mut y = self.reader();
        y.bl()?;
        y.bl()?;
        y.bl()?;
        y.bl()?;
        y.tv()?;
        Ok((y, strs))
    }
}

type Tail = (f64, f64, f64, Vec<f64>);

/// The linear parameter's value set: its last fields, BD min, BD max, BD increment, BL n, n BD (found from the end; one parse fits).
fn linear_tail(buf: &[u8], ver: u32, end: usize) -> Option<Value> {
    for back in 8..=700usize {
        // a start before the first bit cannot be read
        let Some(start) = end.checked_sub(back) else { break };
        let mut r = BitReader::range(buf, ver, Codepage::latin1(), start, end);
        let go = |r: &mut BitReader<'_>| -> Res<Option<Tail>> {
            let (min, max, inc, n) = (r.bd()?, r.bd()?, r.bd()?, r.bl()?);
            if !(0..=64).contains(&n) {
                return Ok(None);
            }
            let mut list = Vec::new();
            for _ in 0..n {
                list.push(r.bd()?);
            }
            Ok(Some((min, max, inc, list)))
        };
        let Ok(Some((min, max, inc, list))) = go(&mut r) else { continue };
        if r.pos != end {
            continue;
        }
        let all = [min, max, inc].into_iter().chain(list.iter().copied());
        if !all.into_iter().all(|v| fin(v) && (v == 0.0 || (v.abs() > 1e-6 && v.abs() < 1e7))) {
            continue;
        }
        if max < min || inc < 0.0 {
            continue;
        }
        return Some(
            json!({ "min": num(min), "max": num(max), "inc": num(inc), "list": list.iter().map(|x| num(*x)).collect::<Vec<_>>() }),
        );
    }
    None
}

/// A value set at the end of a parameter (DB.8): BD min, BD max, BD increment, BL n, n BD.
fn value_set(r: &mut BitReader<'_>) -> Res<Value> {
    let (min, max, inc) = (r.bd()?, r.bd()?, r.bd()?);
    let n = count(r.bl()?, 64)?;
    let mut list = Vec::new();
    for _ in 0..n {
        list.push(r.bd()?);
    }
    if ![min, max, inc].iter().chain(list.iter()).all(|v| fin(*v)) || inc < 0.0 {
        return err("value set");
    }
    Ok(json!({ "min": num(min), "max": num(max), "inc": num(inc), "list": list.iter().map(|x| num(*x)).collect::<Vec<_>>() }))
}
/// What every two-point parameter holds after its two points: four lists (BL n, n BL), four BL and one more BL.
fn two_pt_block(r: &mut BitReader<'_>) -> Res<()> {
    for _ in 0..4 {
        let n = count(r.bl()?, 64)?;
        for _ in 0..n {
            r.bl()?;
        }
    }
    for _ in 0..5 {
        r.bl()?;
    }
    Ok(())
}
fn deg360(rad: f64) -> f64 {
    cc_cad_geom::dyn_eval::deg360(rad)
}
fn merge(mut a: Map<String, Value>, b: Value) -> Value {
    if let Value::Object(m) = b {
        for (k, v) in m {
            a.insert(k, v);
        }
    }
    Value::Object(a)
}
fn s_at(strs: &[String], i: usize) -> Option<&String> {
    strs.get(i)
}
fn starts_x(s: Option<&String>, c: char) -> bool {
    s.is_some_and(|s| s.trim_start().chars().next().is_some_and(|f| f.to_lowercase().next() == Some(c)))
}

fn handle_of(o: &Obj) -> String {
    hex_key(o.get("handle"))
}
fn raw_ver(raw: &Obj) -> Option<f64> {
    raw.num("ver")
}

fn read_param(o: &Obj, ty: &str, node: i32) -> Res<Option<Value>> {
    let kind = match ty {
        "BLOCKLINEARPARAMETER" => "linear",
        "BLOCKPOINTPARAMETER" => "point",
        "BLOCKBASEPOINTPARAMETER" => "basepoint",
        "BLOCKFLIPPARAMETER" => "flip",
        "BLOCKROTATIONPARAMETER" => "rotation",
        "BLOCKXYPARAMETER" => "xy",
        "BLOCKPOLARPARAMETER" => "polar",
        "BLOCKLOOKUPPARAMETER" => "lookup",
        _ => return Ok(None),
    };
    let Some(rawo) = o.obj("raw") else { return Ok(None) };
    if raw_ver(rawo).is_some_and(|v| v < 21.0) {
        return Ok(None); // the layouts were found in AutoCAD 2007-format files and later
    }
    let raw = Raw::of(rawo);
    let (mut r, strs) = raw.head()?;
    r.b()?;
    r.b()?;
    r.bs()?;
    r.bs()?;
    r.bs()?;
    r.bs()?;
    let a = r.bd3_raw()?;
    let last = strs.last().map_or_else(String::new, |s| clean(s));
    let hd = hex_key(o.get("handle"));
    if kind == "point" || kind == "basepoint" {
        return Ok(if fin(a[0]) && fin(a[1]) {
            Some(json!({ "node": node, "kind": kind, "handle": hd, "name": last, "pos": pt(a[0], a[1]) }))
        } else {
            None
        });
    }
    if kind == "lookup" {
        r.bl()?;
        r.bs()?;
        let grip = r.bs()?;
        let action = r.bl()?;
        if r.end != r.pos || !fin(a[0]) || !fin(a[1]) {
            return Ok(None);
        }
        let name = clean(s_at(&strs, 1).or(strs.first()).map_or("", |s| s.as_str()));
        return Ok(Some(
            json!({ "node": node, "kind": kind, "handle": hd, "name": name, "pos": pt(a[0], a[1]), "grip": grip, "action": action }),
        ));
    }
    let b = r.bd3_raw()?;
    if ![a[0], a[1], b[0], b[1]].iter().all(|v| fin(*v)) {
        return Ok(None);
    }
    let (a, b) = (xyz(a), xyz(b));
    let base = json!({ "node": node, "kind": kind, "handle": hd, "p1": pt(a.0, a.1), "p2": pt(b.0, b.1) });
    let base_m = base.as_object().cloned().unwrap_or_default();
    let name0 = clean(strs.first().map_or("", |s| s.as_str()));
    if kind == "flip" {
        return Ok(Some(merge(base_m, json!({ "name": name0 }))));
    }
    let l0 = cc_cad::js::hypot(b.0 - a.0, b.1 - a.1);
    if kind == "linear" {
        if !(l0 > 1e-12) {
            return Ok(None);
        }
        let tail = linear_tail(&raw.buf, raw.ver, r.end).unwrap_or_else(|| json!({ "min": 0, "max": 0, "inc": 0, "list": [] }));
        let m = merge(base_m, json!({ "name": last, "L0": num(l0), "u": pt((b.0 - a.0) / l0, (b.1 - a.1) / l0) }));
        return Ok(Some(merge(m.as_object().cloned().unwrap_or_default(), tail)));
    }
    two_pt_block(&mut r)?;
    if kind == "rotation" {
        let rf = r.bd3_raw()?;
        r.bd()?;
        r.bl()?;
        let set = value_set(&mut r)?;
        if r.end != r.pos || !(l0 > 1e-12) || !fin(rf[0]) || !fin(rf[1]) {
            return Ok(None);
        }
        let name = clean(s_at(&strs, 3).or(strs.first()).map_or("", |s| s.as_str()));
        let m = merge(
            base_m,
            json!({ "name": name, "L0": num(l0), "A0": num(deg360((b.1 - a.1).jatan2(b.0 - a.0))), "ref": pt(rf[0], rf[1]) }),
        );
        return Ok(Some(merge(m.as_object().cloned().unwrap_or_default(), set)));
    }
    if kind == "xy" {
        r.bd()?;
        r.bd()?;
        r.bl()?;
        let set_a = value_set(&mut r)?;
        r.bl()?;
        let set_b = value_set(&mut r)?;
        if r.end != r.pos {
            return Ok(None);
        }
        let (s9, s10) = (s_at(&strs, 9), s_at(&strs, 10));
        let xl = [s10, s9].into_iter().find(|x| starts_x(*x, 'x')).unwrap_or(s10);
        let yl = [s9, s10].into_iter().find(|x| starts_x(*x, 'y')).unwrap_or(s9);
        return Ok(Some(merge(
            base_m,
            json!({ "name": name0, "xLabel": clean(xl.map_or("", |s| s.as_str())), "yLabel": clean(yl.map_or("", |s| s.as_str())),
                    "sx": if b.0 - a.0 < 0.0 { -1 } else { 1 }, "sy": if b.1 - a.1 < 0.0 { -1 } else { 1 }, "setA": set_a, "setB": set_b }),
        )));
    }
    // polar
    r.bd()?;
    r.bl()?;
    let dset = value_set(&mut r)?;
    r.bl()?;
    let aset = value_set(&mut r)?;
    if r.end != r.pos || !(l0 > 1e-12) {
        return Ok(None);
    }
    let ang = deg360((b.1 - a.1).jatan2(b.0 - a.0));
    Ok(Some(merge(
        base_m,
        json!({ "name": name0, "dLabel": clean(s_at(&strs, 5).map_or("", |s| s.as_str())), "aLabel": clean(s_at(&strs, 7).map_or("", |s| s.as_str())),
                "D0": num(l0), "A0": num(ang), "dset": dset, "aset": aset }),
    )))
}

fn frame_of(f: &[f64; 4]) -> Value {
    json!([num(f[0].min(f[2])), num(f[1].min(f[3])), num(f[0].max(f[2])), num(f[1].max(f[3]))])
}
fn rd4(r: &mut BitReader<'_>) -> Res<[f64; 4]> {
    Ok([r.rd()?, r.rd()?, r.rd()?, r.rd()?])
}
fn prop_of(strs: &[String]) -> &'static str {
    if strs.get(1).is_some_and(|s| s.starts_with("Base")) { "Base" } else { "End" }
}

fn read_action(o: &Obj, ty: &str, node: i32) -> Res<Option<Value>> {
    let kind = match ty {
        "BLOCKSTRETCHACTION" => "stretch",
        "BLOCKMOVEACTION" => "move",
        "BLOCKSCALEACTION" => "scale",
        "BLOCKFLIPACTION" => "flip",
        "BLOCKROTATEACTION" => "rotate",
        "BLOCKARRAYACTION" => "array",
        "BLOCKPOLARSTRETCHACTION" => "polarstretch",
        "BLOCKLOOKUPACTION" => "lookup",
        _ => return Ok(None),
    };
    let Some(rawo) = o.obj("raw") else { return Ok(None) };
    if raw_ver(rawo).is_some_and(|v| v < 21.0) {
        return Ok(None);
    }
    let raw = Raw::of(rawo);
    let (mut r, strs) = raw.head()?;
    r.b()?;
    r.b()?;
    r.bs()?;
    r.bs()?;
    r.bs()?;
    let loc = r.bd3_raw()?;
    let hs: Vec<String> = rawo.arr("h").map(|a| a.iter().map(|p| hex_key(p.as_arr().and_then(|x| x.get(1)))).collect()).unwrap_or_default();
    let mut a = Map::new();
    let name = strs.first().cloned().unwrap_or_default();
    let props: Vec<Value> = strs.iter().map(|s| Value::from(s.clone())).collect();
    let jl = |v: &[String]| Value::Array(v.iter().map(|s| Value::from(s.clone())).collect());
    a.insert("node".into(), json!(node));
    a.insert("kind".into(), json!(kind));
    a.insert("handle".into(), json!(handle_of(o)));
    a.insert("name".into(), json!(name));
    a.insert("props".into(), Value::Array(props));
    a.insert("loc".into(), pt(loc[0], loc[1]));
    a.insert("sel".into(), jl(&hs));
    a.insert("params".into(), json!([]));
    let usz = |n: i32| usize::try_from(n).unwrap_or(0);
    match kind {
        "stretch" => {
            let nsel = count(r.bl()?, LIM_LIST)?;
            r.bl()?;
            r.bl()?;
            r.bl()?;
            let np = count(r.bl()?, 16)?;
            if np != 2 || hs.len() != usz(nsel).saturating_mul(2) {
                return err("stretch layout");
            }
            let f = rd4(&mut r)?;
            if !f.iter().all(|v| fin(*v)) {
                return err("frame");
            }
            let n = count(r.bl()?, LIM_LIST)?;
            let mut verts: Vec<Value> = Vec::new();
            for _ in 0..n {
                let k = count(r.bl()?, 100_000)?;
                let mut v = Vec::new();
                for _ in 0..k {
                    v.push(json!(r.bl()?));
                }
                verts.push(Value::Array(v));
            }
            r.bl()?;
            let (mult, ang) = (r.bd()?, r.bd()?);
            if !fin(mult) || !fin(ang) {
                return err("multiplier");
            }
            a.insert("frame".into(), frame_of(&f));
            a.insert("sel".into(), jl(hs.get(usz(nsel)..).unwrap_or(&[])));
            a.insert("verts".into(), Value::Array(verts));
            a.insert("mult".into(), num(mult));
            a.insert("angle".into(), num(ang));
            a.insert("prop".into(), json!(prop_of(&strs)));
        }
        "rotate" => {
            let nsel = count(r.bl()?, LIM_LIST)?;
            if hs.len() != usz(nsel) {
                return err("rotate layout");
            }
        }
        "array" => {
            let nsel = count(r.bl()?, LIM_LIST)?;
            r.bl()?;
            for _ in 0..4 {
                r.bl()?;
            }
            let (row_d, col_d) = (r.bd()?, r.bd()?);
            if hs.len() != usz(nsel) || r.end != r.pos || !(row_d > 0.0) || !(col_d > 0.0) || !fin(row_d) || !fin(col_d) {
                return err("array layout");
            }
            a.insert("rowD".into(), num(row_d));
            a.insert("colD".into(), num(col_d));
        }
        "polarstretch" => {
            let nsel = count(r.bl()?, LIM_LIST)?;
            r.bl()?;
            for _ in 0..6 {
                r.bl()?;
            }
            let np = count(r.bl()?, 16)?;
            if np != 2 || hs.len() < usz(nsel) {
                return err("polar stretch layout");
            }
            let f = rd4(&mut r)?;
            for _ in 0..5 {
                r.bl()?;
            }
            let (mult, ang) = (r.bd()?, r.bd()?);
            r.bd()?;
            if !f.iter().all(|v| fin(*v)) || !fin(mult) || !fin(ang) || r.end != r.pos {
                return err("polar stretch layout");
            }
            a.insert("frame".into(), frame_of(&f));
            a.insert("selAll".into(), jl(hs.get(..usz(nsel)).unwrap_or(&[])));
            a.insert("sel".into(), jl(hs.get(usz(nsel)..).unwrap_or(&[])));
            a.insert("mult".into(), num(mult));
            a.insert("angle".into(), num(ang));
            a.insert("prop".into(), json!(prop_of(&strs)));
        }
        "lookup" => {
            count(r.bl()?, 0)?;
            r.bl()?;
            let rows = count(r.bl()?, 500)?;
            let nc = count(r.bl()?, 16)?;
            let mut cols: Vec<Map<String, Value>> = Vec::new();
            for _ in 0..nc {
                let node = r.bl()?;
                let ty = r.bl()?;
                r.bl()?;
                r.b()?;
                r.b()?;
                let mut c = Map::new();
                c.insert("node".into(), json!(node));
                c.insert("text".into(), json!(ty == 1));
                cols.push(c);
            }
            r.b()?;
            let (rows_u, nc_u) = (usz(rows), usz(nc));
            let cell_end = rows_u.saturating_mul(nc_u).saturating_add(1);
            if r.end != r.pos || strs.len() != cell_end.saturating_add(nc_u.saturating_mul(2)) {
                return err("lookup layout");
            }
            let cells = strs.get(1..cell_end).unwrap_or(&[]);
            for (i, c) in cols.iter_mut().enumerate() {
                c.insert("label".into(), json!(strs.get(cell_end.saturating_add(i.saturating_mul(2)))));
                c.insert("prop".into(), json!(strs.get(cell_end.saturating_add(i.saturating_mul(2)).saturating_add(1))));
            }
            a.insert(
                "table".into(),
                json!({ "rows": rows, "cols": cols.into_iter().map(Value::Object).collect::<Vec<_>>(), "cells": cells }),
            );
        }
        _ => {}
    }
    Ok(Some(Value::Object(a)))
}

/// One node of the graph.
#[derive(Clone, Debug)]
pub struct Node {
    pub i: usize,
    pub id: i32,
    pub handle: String,
    pub ty: String,
}
/// One edge of the graph.
#[derive(Clone, Debug)]
pub struct Edge {
    pub from: i32,
    pub to: i32,
    pub ty: i32,
}
/// What `readDynModel` returns.
#[derive(Clone, Debug)]
pub struct ReadModel {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub model: DynModel,
}

fn is_match(ty: &str, tail: &str) -> bool {
    ty.starts_with("BLOCK") && ty.ends_with(tail) && ty.len() >= tail.len().saturating_add(5)
}

/// `readDynModel(objects, extDict)`: a definition's graph, parameters and actions from the file's objects and its extension dictionary.
pub fn read_dyn_model(objects: &[Obj], ext_dict: Option<&V>) -> Option<ReadModel> {
    read_inner(objects, ext_dict).ok().flatten()
}

fn read_inner(objects: &[Obj], ext_dict: Option<&V>) -> Result<Option<ReadModel>, DwgError> {
    let mut by: HashMap<String, &Obj> = HashMap::new();
    for o in objects {
        by.insert(hex_key(o.get("handle")), o);
    }
    let dict = |h: String| -> Option<&Obj> { by.get(&h).and_then(|o| o.obj("entries")) };
    let Some(g) = by.get(&hex_key(dict(hex_key(ext_dict)).and_then(|d| d.get("ACAD_ENHANCEDBLOCK")))) else { return Ok(None) };
    let Some(graw) = g.obj("raw") else { return Ok(None) };
    let refs: Vec<String> =
        graw.arr("h").map(|a| a.iter().map(|p| hex_key(p.as_arr().and_then(|x| x.get(1)))).collect()).unwrap_or_default();
    let raw = Raw::of(graw);
    let mut r = raw.reader();
    r.bl()?;
    r.bl()?;
    let n = count(r.bl()?, LIM_NODES)?;
    let mut nodes: Vec<Node> = Vec::new();
    let mut objs: Vec<Option<&Obj>> = Vec::new();
    for i in 0..usize::try_from(n).unwrap_or(0) {
        let idx = r.bl()?;
        r.bl()?;
        let id = r.bl()?;
        for _ in 0..4 {
            r.bl()?;
        }
        let handle = usize::try_from(idx).ok().and_then(|k| refs.get(k)).cloned().unwrap_or_default();
        let o = by.get(&handle).copied();
        nodes.push(Node { i, id, handle, ty: o.and_then(|o| o.str("type")).unwrap_or("").to_string() });
        objs.push(o);
    }
    let ne = count(r.bl()?, LIM_EDGES)?;
    let mut edges: Vec<Edge> = Vec::new();
    for _ in 0..ne {
        r.bl()?;
        r.bl()?;
        let ty = r.bl()?;
        let from = r.bl()?;
        let to = r.bl()?;
        for _ in 0..5 {
            r.bl()?;
        }
        edges.push(Edge { from, to, ty });
    }
    let mut params: Vec<Map<String, Value>> = Vec::new();
    let mut param_ids: Vec<i32> = Vec::new();
    let mut acts: Vec<Map<String, Value>> = Vec::new();
    for (nd, o) in nodes.iter().zip(&objs) {
        let Some(o) = o else { continue };
        let other = |undecoded: bool| {
            let mut m = Map::new();
            m.insert("node".into(), json!(nd.id));
            m.insert("kind".into(), json!("other"));
            m.insert("handle".into(), json!(handle_of(o)));
            m.insert("params".into(), json!([]));
            m.insert("sel".into(), json!([]));
            if undecoded {
                m.insert("undecoded".into(), json!(true));
            }
            m
        };
        if is_match(&nd.ty, "PARAMETER") {
            match read_param(o, &nd.ty, nd.id) {
                Ok(Some(Value::Object(p))) => {
                    if let Some(at) = param_ids.iter().position(|x| *x == nd.id) {
                        if let Some(slot) = params.get_mut(at) {
                            *slot = p;
                        }
                    } else {
                        param_ids.push(nd.id);
                        params.push(p);
                    }
                }
                Ok(_) => {}
                Err(_) => acts.push(other(true)), // the JS catch covers parameters too
            }
        } else if is_match(&nd.ty, "ACTION") {
            match read_action(o, &nd.ty, nd.id) {
                Ok(Some(Value::Object(a))) => acts.push(a),
                Ok(_) => acts.push(other(false)),
                Err(_) => acts.push(other(true)),
            }
        }
    }
    for a in &mut acts {
        let anode = a.get("node").and_then(Value::as_i64).unwrap_or(0);
        let at = nodes.iter().position(|x| i64::from(x.id) == anode);
        let list: Vec<Value> = edges
            .iter()
            .filter(|e| {
                let to = usize::try_from(e.to).ok();
                let from = usize::try_from(e.from).ok().and_then(|f| nodes.get(f));
                to.is_some() && to == at && from.is_some_and(|f| param_ids.contains(&f.id))
            })
            .filter_map(|e| usize::try_from(e.from).ok().and_then(|f| nodes.get(f)).map(|f| json!(f.id)))
            .collect();
        a.insert("params".into(), Value::Array(list));
    }
    let model = DynModel { params, acts };
    Ok(Some(ReadModel { nodes, edges, model }))
}

/// The model as the JavaScript's `{ params: Map(id -> P), acts }` printed as `{ params: [P...], acts }` plus nodes and edges.
pub fn model_to_value(m: &ReadModel) -> Value {
    json!({
        "nodes": m.nodes.iter().map(|n| json!({ "i": n.i, "id": n.id, "handle": n.handle, "type": n.ty })).collect::<Vec<_>>(),
        "edges": m.edges.iter().map(|e| json!({ "from": e.from, "to": e.to, "type": e.ty })).collect::<Vec<_>>(),
        "params": m.model.params.iter().map(|p| Value::Object(p.clone())).collect::<Vec<_>>(),
        "acts": m.model.acts.iter().map(|p| Value::Object(p.clone())).collect::<Vec<_>>(),
    })
}
