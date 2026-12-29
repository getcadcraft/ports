//! io/step/read.js `records(bytes, ix)` (0.17.0): a reader of entity records on top of part21: `get(id)`, `ref`, `part`, `num`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::step_part21::{Part, StepIndex, V, parse_complex, parse_params};

/// `{ type, params }` for a simple instance, `{ type: '', parts }` for a complex one.
#[derive(Debug)]
pub enum Ent {
    Simple { ty: String, params: Vec<V> },
    Complex { parts: Vec<Part> },
}

/// A sub-record: the parameters of a (part of an) entity of one type.
pub type Params<'a> = &'a [V];

const NULL: V = V::Null;

impl Ent {
    /// `e.type` ("" for a complex instance).
    pub fn ty(&self) -> &str {
        match self {
            Ent::Simple { ty, .. } => ty,
            Ent::Complex { .. } => "",
        }
    }
    /// `e.params` (empty for a complex instance, where the JavaScript has none).
    pub fn params(&self) -> &[V] {
        match self {
            Ent::Simple { params, .. } => params,
            Ent::Complex { .. } => &[],
        }
    }
    /// `e.params[i]` (`undefined` and `$` are both `Null`).
    pub fn p(&self, i: usize) -> &V {
        self.params().get(i).unwrap_or(&NULL)
    }
    pub fn is(&self, ty: &str) -> bool {
        self.ty() == ty
    }
    /// `part(e, type)`: the parameters of that type (a complex instance's part, or the entity itself).
    pub fn part(&self, ty: &str) -> Option<&[V]> {
        match self {
            Ent::Complex { parts } => parts.iter().find(|p| p.ty == ty).map(|p| p.params.as_slice()),
            Ent::Simple { ty: t, params } => (t == ty).then_some(params.as_slice()),
        }
    }
    pub fn has(&self, ty: &str) -> bool {
        self.part(ty).is_some()
    }
    /// A complex instance's part types.
    pub fn part_types(&self) -> Vec<&str> {
        match self {
            Ent::Complex { parts } => parts.iter().map(|p| p.ty.as_str()).collect(),
            Ent::Simple { .. } => Vec::new(),
        }
    }
}

/// `p[i]` of a parameter list.
pub fn at(p: &[V], i: usize) -> &V {
    p.get(i).unwrap_or(&NULL)
}

/// `num(x)`: a finite number, or the `value` of a typed value, else NaN.
pub fn num(x: &V) -> f64 {
    match x {
        V::Num(n) if n.is_finite() => *n,
        V::Typed(_, v) => match **v {
            V::Num(n) => n,
            _ => f64::NAN,
        },
        _ => f64::NAN,
    }
}

/// The records of a file, parsed on demand and kept.
pub struct Records<'a> {
    bytes: &'a [u8],
    ix: &'a StepIndex,
    rec: HashMap<i64, usize>,
    cache: RefCell<HashMap<i64, Option<Rc<Ent>>>>,
}

impl<'a> Records<'a> {
    pub fn new(bytes: &'a [u8], ix: &'a StepIndex) -> Self {
        let mut rec = HashMap::new();
        for i in 0..ix.count {
            rec.insert(i64::from(ix.ids[i]), i);
        }
        Records { bytes, ix, rec, cache: RefCell::new(HashMap::new()) }
    }

    /// `get(id)`: the record of instance `id`, or `None` (not there, or damaged).
    pub fn get(&self, id: Option<i64>) -> Option<Rc<Ent>> {
        let id = id?;
        if let Some(v) = self.cache.borrow().get(&id) {
            return v.clone();
        }
        let v = self.rec.get(&id).and_then(|&i| {
            let ty = self.ix.type_name(i);
            if !ty.is_empty() {
                parse_params(self.bytes, self.ix.starts[i], self.ix.ends[i])
                    .ok()
                    .map(|params| Rc::new(Ent::Simple { ty: ty.to_string(), params }))
            } else {
                parse_complex(self.bytes, self.ix.starts[i], self.ix.ends[i]).ok().map(|parts| Rc::new(Ent::Complex { parts }))
            }
        });
        self.cache.borrow_mut().insert(id, v.clone());
        v
    }

    /// `get(ref(x))`.
    pub fn deref(&self, x: &V) -> Option<Rc<Ent>> {
        self.get(x.as_ref())
    }
}
