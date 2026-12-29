//! blockplace.js (0.17.0): where each block reference puts a block's 3D content: one rule for the 3D faces that come in from
//! blocks and for the solids kept in blocks (acis-cad.js). Entities and blocks are JSON objects as a drawing file holds them.
//!
//! [`walk_refs`] visits one item per reference, nested ones included: the 2D affine `[a b c d e f]` from the block's coordinates
//! to model space, the height the reference puts the block's z = 0 at and its Z scale, the layer that layer "0" inside the
//! block stands for, every layer on the way down, and the colour that ByBlock means inside. A reference to a block that holds
//! nothing wanted (`has`) is not walked; `skip` leaves a model-space reference out (hidden objects).

use crate::geom2d::affine_mul;
use crate::jsmath::JsMath;
use cc_cad::js;
use serde_json::Value;
use std::collections::HashMap;

/// References nested deeper (or a block that holds itself) stop here.
pub const MAX_DEPTH: usize = 16;

/// The colour that ByBlock means inside a reference.
#[derive(Clone, Debug, PartialEq)]
pub enum By {
    /// that layer's colour
    Layer(String),
    /// this colour as the file gives it
    Color(Value),
}

/// One reference of the walk.
#[derive(Clone, Debug)]
pub struct Placed<'a> {
    pub r#ref: &'a Value,
    pub block: &'a Value,
    pub m: [f64; 6],
    pub z: f64,
    pub zs: f64,
    pub layer: String,
    pub layers: Vec<String>,
    pub by: Option<By>,
}

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}
fn fin(v: Option<&Value>) -> Option<f64> {
    num(v).filter(|x| x.is_finite())
}
/// `x || 0` for a number-or-absent value.
fn or0(v: Option<&Value>) -> f64 {
    match num(v) {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => 0.0,
    }
}

/// `insertMatrix2(e, b)`: 2D affine of a block reference.
pub fn insert_matrix2(e: &Value, b: &Value) -> [f64; 6] {
    let rot = or0(e.get("rot"));
    let (c, s) = (rot.jcos(), rot.jsin());
    let sx = num(e.get("sx")).unwrap_or(1.0);
    let sy = num(e.get("sy")).unwrap_or(1.0);
    let base = b.get("base");
    let bx = or0(base.and_then(|x| x.get("x")));
    let by = or0(base.and_then(|x| x.get("y")));
    let (a, bb, cc, d) = (c * sx, s * sx, -s * sy, c * sy);
    [a, bb, cc, d, or0(e.get("x")) - (a * bx + cc * by), or0(e.get("y")) - (bb * bx + d * by)]
}

fn is_insert(e: &Value) -> bool {
    e.get("type").and_then(Value::as_str) == Some("insert")
}
fn entities_of(b: &Value) -> &[Value] {
    b.get("entities").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// `leadsTo(blockOf, has)`: a test: does this block, or a block it references, hold something wanted? (memo by block name)
struct Leads<'a> {
    block_of: &'a dyn Fn(&str) -> Option<&'a Value>,
    has: &'a dyn Fn(&Value) -> bool,
    memo: HashMap<*const Value, bool>,
}
impl<'a> Leads<'a> {
    fn test(&mut self, b: &'a Value, depth: usize) -> bool {
        let key = b as *const Value;
        if let Some(k) = self.memo.get(&key) {
            return *k;
        }
        if depth > MAX_DEPTH {
            return false;
        }
        self.memo.insert(key, false);
        let mut r = (self.has)(b);
        if !r {
            for e in entities_of(b) {
                if !is_insert(e) {
                    continue;
                }
                let name = match e.get("block") {
                    Some(Value::String(s)) => s.as_str(),
                    _ => continue,
                };
                if let Some(c) = (self.block_of)(name)
                    && self.test(c, depth + 1)
                {
                    r = true;
                    break;
                }
            }
        }
        self.memo.insert(key, r);
        r
    }
}

struct At {
    m: [f64; 6],
    z: f64,
    zs: f64,
    layer: Option<String>,
    layers: Vec<String>,
    by: Option<By>,
}

/// `walkRefs(entities, blockOf, { has, skip })`: calls `visit` for each reference (nested ones included) in the order the
/// JavaScript generator yields them; `visit` returns false to stop the walk (the generator's `break`).
pub fn walk_refs<'a>(
    entities: &'a [Value],
    block_of: &'a dyn Fn(&str) -> Option<&'a Value>,
    has: Option<&'a dyn Fn(&Value) -> bool>,
    skip: Option<&dyn Fn(&Value) -> bool>,
    visit: &mut dyn FnMut(&Placed<'a>) -> bool,
) {
    let mut leads = has.map(|h| Leads { block_of, has: h, memo: HashMap::new() });
    let root = At { m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], z: 0.0, zs: 1.0, layer: None, layers: Vec::new(), by: None };
    walk(entities, &root, 0, block_of, &mut leads, skip, visit);
}

fn walk<'a>(
    list: &'a [Value],
    at: &At,
    depth: usize,
    block_of: &'a dyn Fn(&str) -> Option<&'a Value>,
    leads: &mut Option<Leads<'a>>,
    skip: Option<&dyn Fn(&Value) -> bool>,
    visit: &mut dyn FnMut(&Placed<'a>) -> bool,
) -> bool {
    if depth > MAX_DEPTH {
        return true;
    }
    for e in list {
        if !is_insert(e) {
            continue;
        }
        if depth == 0 && skip.is_some_and(|s| s(e)) {
            continue;
        }
        let name = match e.get("block") {
            Some(Value::String(s)) => s.as_str(),
            _ => continue,
        };
        let Some(b) = block_of(name) else { continue };
        if let Some(l) = leads.as_mut()
            && !l.test(b, 0)
        {
            continue;
        }
        let m = affine_mul(at.m, insert_matrix2(e, b));
        let sz = fin(e.get("sz")).filter(|v| *v != 0.0).unwrap_or(1.0);
        let zs = at.zs * sz;
        let z = at.z + at.zs * fin(e.get("z")).unwrap_or(0.0) - zs * fin(b.get("base").and_then(|x| x.get("z"))).unwrap_or(0.0);
        let own = match e.get("layer") {
            Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
            _ => "0".to_string(),
        };
        let layer = match &at.layer {
            Some(l) if own == "0" && !l.is_empty() => l.clone(),
            _ => own,
        };
        let layers = if at.layers.contains(&layer) {
            at.layers.clone()
        } else {
            let mut v = at.layers.clone();
            v.push(layer.clone());
            v
        };
        let by = match e.get("color") {
            Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Some(at.by.clone().unwrap_or(By::Color(Value::from(7)))),
            None | Some(Value::Null) => Some(By::Layer(layer.clone())),
            Some(Value::Number(n)) if n.as_f64() == Some(256.0) => Some(By::Layer(layer.clone())),
            Some(c) => Some(By::Color(c.clone())),
        };
        let here = Placed { r#ref: e, block: b, m, z, zs, layer: layer.clone(), layers: layers.clone(), by: by.clone() };
        if !visit(&here) {
            return false;
        }
        let inner = At { m, z, zs, layer: Some(layer), layers, by };
        if !walk(entities_of(b), &inner, depth + 1, block_of, leads, skip, visit) {
            return false;
        }
    }
    true
}
