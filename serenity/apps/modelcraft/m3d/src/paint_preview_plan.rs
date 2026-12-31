//! paint-preview-plan.js (0.17.0): what a colour preview on the selection has to draw. Pure: it reads the model and writes nothing.
//! `paintPreviewPlan(model, path, sel, c, max)` → what to draw, `Over(n)` above the size limit, or None.
//!
//! The JS counts a mesh definition's `shown` mesh (the mesh with its modifiers, which the page's hooks make); here that is its mesh, as it is in the JS
//! wherever no page hook makes the modified one.

use crate::model::Model;
use crate::model_extra::whole_scope;
use crate::ops::Sel;
use std::collections::HashMap;

/// Above this many faces no preview is shown (the click still paints). Building 20,000 faces takes well under a second.
pub const PREVIEW_MAX_FACES: f64 = 20000.0;

/// A placement on the way down to the open context.
#[derive(Clone, Debug, PartialEq)]
pub struct ChainLink {
    pub def: String,
    pub color: Option<String>,
}

/// What a preview draws.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewPlan {
    pub c: Option<String>,
    pub def: String,
    pub chain: Vec<ChainLink>,
    /// the colour a face with none of its own takes where the context is
    pub dflt: Option<String>,
    pub faces: Vec<f64>,
    pub insts: Vec<f64>,
    /// the definitions whose own face colours the click takes
    pub own: Vec<String>,
    pub n: f64,
}

/// The two answers of a plan: over the limit with this many faces, or what to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum Preview {
    Over(f64),
    Plan(PreviewPlan),
}

fn count(model: &Model, id: &str, depth: u32, max: f64, counted: &mut HashMap<String, f64>) -> f64 {
    if let Some(n) = counted.get(id) {
        return *n;
    }
    let Some(d) = model.def(id) else { return 0.0 };
    let mut n = d.mesh.as_ref().map_or(d.faces.len() as f64, |m| m.face_count() as f64);
    if depth < 32 {
        for inst in d.insts.values() {
            if model.def(&inst.def).is_some() && !inst.hidden && n <= max {
                n += count(model, &inst.def, depth + 1, max, counted);
            }
        }
    }
    counted.insert(id.to_string(), n);
    n
}

/// `paintPreviewPlan(model, path, sel, c, max)`.
pub fn paint_preview_plan(model: &Model, path: &[f64], sel: &[Sel], c: Option<&str>, max: f64) -> Option<Preview> {
    let ctx = model.context(path)?;
    let def = model.def(&ctx.def)?;
    let faces: Vec<f64> = sel.iter().filter(|x| x.t == "f" && def.faces.get(x.id).is_some()).map(|x| x.id).collect();
    let insts: Vec<f64> = sel.iter().filter(|x| x.t == "i" && def.insts.get(x.id).is_some()).map(|x| x.id).collect();
    if faces.is_empty() && insts.is_empty() {
        return None;
    }
    // the placements down to the open context, and the colour a face with none of its own takes there
    let mut chain = Vec::new();
    let mut d = model.def("root")?;
    let mut dflt: Option<String> = None;
    for &iid in path {
        let inst = d.insts.get(iid)?;
        chain.push(ChainLink { def: inst.def.clone(), color: inst.color.clone() });
        if let Some(col) = inst.color.as_deref().filter(|c| !c.is_empty()) {
            dflt = Some(col.to_string());
        }
        d = model.def(&inst.def)?;
    }
    let own = whole_scope(model, def, &insts); // the same shapes the click takes their own face colours from
    let mut counted: HashMap<String, f64> = HashMap::new();
    let mut n = faces.len() as f64;
    for &iid in &insts {
        if let Some(inst) = def.insts.get(iid) {
            if model.def(&inst.def).is_some() {
                n += count(model, &inst.def, 0, max, &mut counted);
            }
            if n > max {
                return Some(Preview::Over(n));
            }
        }
    }
    if n > max {
        return Some(Preview::Over(n));
    }
    Some(Preview::Plan(PreviewPlan {
        c: c.filter(|c| !c.is_empty()).map(str::to_string),
        def: def.id.clone(),
        chain,
        dflt,
        faces,
        insts,
        own,
        n,
    }))
}
