//! The operation context graph of cam-paths.js / cam-worker.js (0.17.0): what every `opXxx(op, ctx, P)` reads and writes.
//!
//! | JS | here |
//! |---|---|
//! | `ctx.model` / `ctx.mainModel` | [`Ctx::model`] / [`Ctx::main_model`]: [`crate::cam_model::Model`] (the part in the work frame, with its height queries, face loops, holes) |
//! | `ctx.sim` (`simNow`, `ctx.stockAt`, `hasSim`, `simCell`) | [`Ctx::sim`]: the stock simulation ([`crate::cam_zmap::Sim`]) behind [`StockQuery`]; [`Ctx::stock_at`] |
//! | `ctx.shared` | [`Shared`]: what operations leave for a later one (tabs, kept middles, the lathe's stock, drawn shapes) |
//! | `ctx.info` | [`Ctx::info`]: the op's `info` object (JSON), written with [`Ctx::info_add`], [`Ctx::info_set`], [`Ctx::info_push`] |
//! | `ctx.sketches` | [`Ctx::sketches`]: the regen's sketches (`{id, sketch, frame}`) |
//! | `ctx.warn(msg, fix)` | [`Ctx::warn`] (warnings and the fixes that point at them) |
//! | `ctx.said` / `warnOnce` | [`Ctx::warn_once`] |
//! | `ctx.sp`, `ctx.tool`, `ctx.op`, `ctx.setup`, `ctx.study` | plain JSON fields |
//! | `ctx.pathKind`, `ctx.frame`, `ctx.tip`, `ctx.breaks`, `ctx.noSim`, `ctx.simResult` | [`Ctx::path_kind`] ... : what an operation hands back to the program |

use crate::cam_model::Model;
use crate::cam_paths::PathError;
use crate::cam_zmap::Sim;
use crate::jv;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

impl From<PathError> for String {
    /// The JS throws a TypeError where the recorder has no position yet; the other refusals have no JS text.
    fn from(e: PathError) -> String {
        match e {
            PathError::NoPosition => "Cannot read properties of null (reading '0')".to_string(),
            PathError::TooMany => "Invalid array length".to_string(),
            PathError::Empty => "Cannot read properties of undefined (reading 's')".to_string(),
            PathError::NoOp => "Cannot read properties of undefined (reading 'id')".to_string(),
        }
    }
}

/// What `ctx.stockAt(x, y, r)` and `ctx.simCell` read of the stock simulation.
pub trait StockQuery {
    /// `maxIn(x, y, r)`: the highest stock within r of (x, y).
    fn max_in(&self, x: f64, y: f64, r: f64) -> f64;
    /// `cell`: the simulation's grid step.
    fn cell(&self) -> f64;
}

impl StockQuery for Sim {
    fn max_in(&self, x: f64, y: f64, r: f64) -> f64 {
        Sim::max_in(self, x, y, r)
    }
    fn cell(&self) -> f64 {
        self.cell
    }
}

/// `ctx.shared`: what one operation leaves for another.
#[derive(Debug, Default, Clone)]
pub struct Shared {
    /// `shared.tabs`: op id -> the tab points the contour left (`{c, t?, tw?, base?, peak?}`)
    pub tabs: HashMap<String, Vec<Value>>,
    /// `shared.kept`: op id -> the kept middles' tabs (`{c, top, reach, t?, tw?, base?, peak?}`)
    pub kept: HashMap<String, Vec<Value>>,
    /// `shared.lathe`: the turned stock, once a turning operation made it
    pub lathe: Option<Value>,
    /// the lathe's own state behind `shared.lathe` (the turned stock model, the spun profile, the drops)
    pub lathe_state: Option<crate::cam_turn::LatheState>,
    /// anything else an operation module keeps (`shared.xxx`), by name
    pub extra: HashMap<String, Value>,
}

/// `ctx`: everything an operation reads and writes while it makes its path.
pub struct Ctx {
    pub model: Rc<Model>,
    pub main_model: Rc<Model>,
    pub tool: Value,
    pub sp: Value,
    pub op: Value,
    pub two_sided: bool,
    /// `ctx.clampZ`: the lowest height above the fixtures (work frame), when the setup keeps its moves above them
    pub clamp_z: Option<f64>,
    pub info: Value,
    pub warnings: Vec<String>,
    /// `{at: index of the warning, fix}`
    pub fixes: Vec<Value>,
    pub setup: Value,
    pub shared: Shared,
    pub cell3d: f64,
    pub study: Value,
    pub sketches: Vec<Value>,
    pub sim: Option<Rc<RefCell<dyn StockQuery>>>,
    said: Vec<String>,
    pub progress: Option<Rc<dyn Fn(f64)>>,
    pub path_kind: Option<String>,
    pub frame: Option<Value>,
    pub tip: Option<Value>,
    pub breaks: Option<Value>,
    pub no_sim: bool,
    pub sim_result: Option<Value>,
}

impl Ctx {
    /// A context for one operation (`generateProgram` builds it per operation).
    pub fn new(model: Rc<Model>, main_model: Rc<Model>, tool: Value, sp: Value, op: Value, study: Value) -> Ctx {
        let setup = study.get("setup").cloned().unwrap_or(Value::Null);
        Ctx {
            model,
            main_model,
            tool,
            sp,
            op,
            two_sided: false,
            clamp_z: None,
            info: jv::obj(vec![]),
            warnings: Vec::new(),
            fixes: Vec::new(),
            setup,
            shared: Shared::default(),
            cell3d: 0.0,
            study,
            sketches: Vec::new(),
            sim: None,
            said: Vec::new(),
            progress: None,
            path_kind: None,
            frame: None,
            tip: None,
            breaks: None,
            no_sim: false,
            sim_result: None,
        }
    }
    /// `ctx.warn(msg, fix)`.
    pub fn warn(&mut self, msg: String, fix: Option<Value>) {
        self.warnings.push(msg);
        if let Some(f) = fix {
            let at = self.warnings.len() - 1;
            self.fixes.push(jv::obj(vec![("at", jv::unum(at)), ("fix", f)]));
        }
    }
    /// `warnOnce(ctx, msg)`.
    pub fn warn_once(&mut self, msg: String) {
        if !self.said.contains(&msg) {
            self.said.push(msg.clone());
            self.warn(msg, None);
        }
    }
    /// `ctx.hasSim`.
    pub fn has_sim(&self) -> bool {
        self.sim.is_some()
    }
    /// `ctx.simCell`.
    pub fn sim_cell(&self) -> f64 {
        self.sim.as_ref().map_or(0.0, |s| s.borrow().cell())
    }
    /// `ctx.stockAt(x, y, r)`: the stock left there (the stock's top when there is no simulation).
    pub fn stock_at(&self, x: f64, y: f64, r: f64) -> f64 {
        match &self.sim {
            Some(s) => s.borrow().max_in(x, y, r),
            None => self.model.stock.max[2],
        }
    }
    /// `lifted(ctx, z)`: z, lifted to clear the fixtures when the setup asks for it.
    pub fn lifted(&self, z: f64) -> f64 {
        match self.clamp_z {
            Some(c) => crate::js::max(z, c),
            None => z,
        }
    }
    /// `endZ(ctx, p)`: the height the tool returns to when an operation ends.
    pub fn end_z(&self, p: &Value) -> f64 {
        self.lifted(self.model.stock.max[2] + jv::n(p, "clearance"))
    }
    /// `ctx.info[key] = (ctx.info[key] || 0) + d`.
    pub fn info_add(&mut self, key: &str, d: f64) {
        let v = if jv::truthy(self.info.get(key)) { jv::n(&self.info, key) } else { 0.0 };
        jv::set(&mut self.info, key, jv::num(v + d));
    }
    /// `ctx.info[key] = v`.
    pub fn info_set(&mut self, key: &str, v: Value) {
        jv::set(&mut self.info, key, v);
    }
    /// `(ctx.info[key] ||= []).push(v)`.
    pub fn info_push(&mut self, key: &str, v: Value) {
        if !matches!(self.info.get(key), Some(Value::Array(_))) {
            jv::set(&mut self.info, key, Value::Array(Vec::new()));
        }
        if let Some(Value::Array(a)) = self.info.get_mut(key) {
            a.push(v);
        }
    }
    /// `ctx.info[key] = Math.max(ctx.info[key] || 0, v)`.
    pub fn info_max(&mut self, key: &str, v: f64) {
        let cur = if jv::truthy(self.info.get(key)) { jv::n(&self.info, key) } else { 0.0 };
        jv::set(&mut self.info, key, jv::num(crate::js::max(cur, v)));
    }
}

/// The operation functions: `opXxx(op, ctx, P)`; an error is the JS's thrown message.
pub type OpFn = fn(&Value, &mut Ctx, &mut crate::cam_paths::Path) -> Result<(), String>;
