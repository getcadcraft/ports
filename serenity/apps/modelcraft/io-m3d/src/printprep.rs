//! printprep.js — print prep on top of the 3D-print check (0.6 LC.21): printer bed sizes, the typed-size check and the
//! plain-words verdict of a print3d report. The parts that read the model (`printedDefs`, `partsToFix`, `fixParts`) are
//! in [`parts_to_fix`] and [`fix_parts`] at the end of this file.

use serde_json::Value;

/// `BEDS`: key → [x, y, z] mm (sizes only), in the JS key order.
pub const BEDS: [(&str, [f64; 3]); 4] =
    [("180", [180.0, 180.0, 180.0]), ("220", [220.0, 220.0, 250.0]), ("256", [256.0, 256.0, 256.0]), ("300", [300.0, 300.0, 400.0])];

/// `okBed(v)`: is v a usable typed size: three numbers, mm, each 10–5000.
pub fn ok_bed(v: &[f64]) -> bool {
    v.len() == 3 && v.iter().all(|n| n.is_finite() && *n >= 10.0 && *n <= 5000.0)
}

/// `bedSize(key, own)`: the bed for a key ('' or unknown = None: the size is not checked; "custom" = `own`).
pub fn bed_size(key: &str, own: Option<&[f64]>) -> Option<[f64; 3]> {
    if key == "custom" {
        return own.filter(|o| ok_bed(o)).map(|o| [o[0], o[1], o[2]]);
    }
    BEDS.iter().find(|(k, _)| *k == key).map(|(_, b)| *b)
}

const FIX_ORDER: [&str; 6] = ["empty", "open", "nonmanifold", "flipped", "inverted", "selfintersect"];
const LOOK_ORDER: [&str; 8] = ["tiny", "bed", "nobase", "overhang", "overlap", "touch", "degenerate", "unchecked"];

/// One row of the plain report: what is wrong (`level` "fix" | "look") and how many.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: String,
    pub level: &'static str,
    pub n: f64,
    pub share: Option<f64>,
    pub angle: Option<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Plain {
    /// "empty" | "ready" | "fix" | "look"
    pub verdict: &'static str,
    pub fix: usize,
    pub look: usize,
    pub rows: Vec<Row>,
}

fn n_of(v: &Value) -> f64 {
    // `p.n || 0`
    v.get("n").and_then(Value::as_f64).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0)
}
fn kind_of(v: &Value) -> String {
    v.get("kind").and_then(Value::as_str).unwrap_or("").to_string()
}
fn rank(order: &[&str], k: &str) -> isize {
    order.iter().position(|o| *o == k).map_or(-1, |i| i as isize)
}

/// `plainReport(rep)`: a print3d report (its `problems` and `warnings` lists) → the verdict and rows, what stops a print
/// first ('fix'), then what to look at ('look').
pub fn plain_report(rep: &Value) -> Plain {
    let list = |k: &str| rep.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut fix: Vec<Row> =
        list("problems").iter().map(|p| Row { kind: kind_of(p), level: "fix", n: n_of(p), share: None, angle: None }).collect();
    let mut look: Vec<Row> = list("warnings")
        .iter()
        .map(|w| Row {
            kind: kind_of(w),
            level: "look",
            n: n_of(w),
            share: w.get("share").and_then(Value::as_f64),
            angle: w.get("angle").and_then(Value::as_f64),
        })
        .collect();
    // `Array.sort` is stable
    fix.sort_by_key(|r| rank(&FIX_ORDER, &r.kind));
    look.sort_by_key(|r| rank(&LOOK_ORDER, &r.kind));
    let empty = fix.iter().any(|r| r.kind == "empty");
    let verdict = if empty {
        "empty"
    } else if !fix.is_empty() {
        "fix"
    } else if !look.is_empty() {
        "look"
    } else {
        "ready"
    };
    let (nfix, nlook) = (fix.len(), look.len());
    let rows = if empty { fix } else { fix.into_iter().chain(look).collect() };
    Plain { verdict, fix: if empty { 0 } else { nfix }, look: nlook, rows }
}

// ---------------------------------------------------------------- the parts that read and fix the model

use cc_m3d::solids::{fix_solid, solid_problems};
use cc_m3d::vec::IDENT;
use cc_m3d::{Model, Sel};

/// A definition what prints is made of, with where it is first placed.
#[derive(Clone, Debug, PartialEq)]
pub struct Printed {
    pub def_id: String,
    pub path: Vec<f64>,
}

/// `printedDefs(model, {path, sel})`: the definitions what prints is made of (the same choice as print-mc.js), once
/// each, at their first placement.
pub fn printed_defs(model: &Model, path: &[f64], sel: &[Sel]) -> Vec<Printed> {
    let Some(ctx) = model.context(path).or_else(|| model.context(&[])) else { return Vec::new() };
    let Some(cdef) = model.def(&ctx.def) else { return Vec::new() };
    let mut out: Vec<Printed> = Vec::new();
    let mut visit = |def: &str, p: &[f64], out: &mut Vec<Printed>| {
        model.walk_shown(def, &IDENT, &mut |d, _m, sub, _c| {
            if !out.iter().any(|o| o.def_id == d.id) {
                let mut full = p.to_vec();
                full.extend_from_slice(sub);
                out.push(Printed { def_id: d.id.clone(), path: full });
            }
            true
        });
    };
    let insts: Vec<f64> = sel.iter().filter(|s| s.is("i") && cdef.insts.has(s.id)).map(|s| s.id).collect();
    let faces = sel.iter().any(|s| s.is("f") && cdef.faces.has(s.id));
    if !insts.is_empty() || faces {
        let off = model.hidden_tags();
        let base: Vec<f64> = if model.context(path).is_some() { path.to_vec() } else { Vec::new() };
        for id in insts {
            let Some(inst) = cdef.insts.get(id) else { continue };
            if model.def(&inst.def).is_some() && !inst.hidden && !inst.tag.as_deref().is_some_and(|t| !t.is_empty() && off.contains(t)) {
                let mut p = base.clone();
                p.push(id);
                visit(&inst.def, &p, &mut out);
            }
        }
        if faces && !out.iter().any(|o| o.def_id == cdef.id) {
            out.push(Printed { def_id: cdef.id.clone(), path: base });
        }
    } else if let Some(root) = model.root() {
        let id = root.id.clone();
        visit(&id, &[], &mut out);
    }
    out
}

/// A definition with something wrong in its own geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct PartRow {
    pub path: Vec<f64>,
    pub def_id: String,
    pub name: Option<String>,
    pub holes: f64,
    pub extra: f64,
    pub stray: f64,
    pub inner: f64,
    pub flipped: f64,
    pub fixable: bool,
}

/// `partsToFix(model, {path, sel}, rep)`: turned faces count only when the check found faces facing the wrong way (a hollow
/// inside a part is meant to face in); `rep` None counts them always.
pub fn parts_to_fix(model: &Model, path: &[f64], sel: &[Sel], rep: Option<&Value>) -> Vec<PartRow> {
    let turned = match rep {
        None => true,
        Some(r) => r
            .get("problems")
            .and_then(Value::as_array)
            .is_some_and(|a| a.iter().any(|p| matches!(p.get("kind").and_then(Value::as_str), Some("flipped" | "inverted")))),
    };
    let mut parts = Vec::new();
    for pd in printed_defs(model, path, sel) {
        let Some(def) = model.def(&pd.def_id) else { continue };
        if def.faces.is_empty() {
            continue;
        }
        let p = solid_problems(def);
        let row = PartRow {
            path: pd.path,
            def_id: def.id.clone(),
            name: if def.kind == "root" || def.name.is_empty() { None } else { Some(def.name.clone()) },
            holes: p.holes.len() as f64,
            extra: p.extra.len() as f64,
            stray: p.stray.len() as f64,
            inner: p.inner.len() as f64,
            flipped: if turned { p.flipped.len() as f64 } else { 0.0 },
            fixable: false,
        };
        let fixable = row.holes + row.inner + row.flipped + row.stray > 0.0;
        // stray edges alone don't spoil a print (print3d.js only sees faces); they are cleaned up with the rest
        if row.holes + row.extra + row.inner + row.flipped != 0.0 {
            parts.push(PartRow { fixable, ..row });
        }
    }
    parts
}

/// What `fixParts` fixed, in all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FixedSum {
    pub stray: f64,
    pub inner: f64,
    pub flipped: f64,
    pub holes: f64,
}

/// `fixParts(model, parts, label)`: `fix_solid` on each definition once, as ONE undo step.
pub fn fix_parts(model: &mut Model, parts: &[PartRow], label: &str) -> FixedSum {
    let mut sum = FixedSum::default();
    let mut ids: Vec<String> = Vec::new();
    for p in parts {
        if !ids.contains(&p.def_id) {
            ids.push(p.def_id.clone());
        }
    }
    if ids.is_empty() {
        return sum;
    }
    let _ = model.change(label, |m| {
        for id in &ids {
            let Some(d) = m.defs.get_mut(id) else { continue };
            let r = fix_solid(d);
            sum.stray += r.stray;
            sum.inner += r.inner;
            sum.flipped += r.flipped;
            sum.holes += r.holes;
        }
        Ok(())
    });
    sum
}
