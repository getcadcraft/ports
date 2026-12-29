//! wall-stack.js (stacked walls, MW.823: the rules, no IFC) and the pure and file-writing parts of wall-stack-model.js: the stack types
//! kept in the project, the mark on each step's wall, the changes of their own (mark, save/delete a type, unstack, retype) and the
//! helpers that pick whole stacks.
//!
//! `wholeStacks` and `stepGroups` of wall-stack.js are in `wall_model.rs` and `wall_outlines.rs`.
//!
//! Not here: `stackSnapshot`, `keepStacks`, `stackHost`, `stackMoveOpening`, `carryStacks` (see the ledger: they stand on model-ops.js
//! `op`, the 0.17 `updateWall`, `afterWallMove`, `settle` and the 0.17 `readOpenings`).

use std::collections::HashMap;

use cc_io_ifc::model::Id;
use serde_json::{Map, Value as J};

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2};
use crate::draw::tr::t;
use crate::draw::wall_assemblies::{read_assemblies, vp};
use crate::draw::wall_model::{ModelWall, STACK_PSET, StackMark, read_model_walls, type_layers};
use crate::draw::writer::{W, row};
use crate::wapi::P;

pub const ALIGNS: [&str; 3] = ["center", "exterior", "interior"];
pub const STEPS_MAX: usize = 12;
pub const TYPES_MAX: usize = 100;
/// The least a step may be (mm).
pub const STEP_MIN: f64 = 10.0;
pub const NAME_MAX: usize = 60;
pub const TYPES_PSET: &str = "CadCraft_WallStackTypes";

/// The English words of the `stack.err.*` keys (lang/en.json of 0.17.0), for a catalog that has not got them yet.
const WORDS: [(&str, &str); 14] = [
    ("stack.err.joint", "A door, window or niche cannot cross the joint between two steps of a stacked wall. Keep it within one step."),
    ("stack.err.walltype", "The stacked wall type {name} names a wall type that this project does not have."),
    ("stack.err.notype", "That stacked wall type is not in this project."),
    ("stack.err.project", "This model has no project record to keep stacked wall types in."),
    ("stack.err.many", "This project has as many stacked wall types as it can keep."),
    ("stack.err.bad", "Give the stacked wall type a name and two to twelve steps, with a height for every step below the top one."),
    ("stack.err.name", "Another stacked wall type has this name."),
    ("stack.err.used", "Walls in this model use this type. Delete or unstack them first."),
    ("stack.err.none", "Pick a stacked wall first."),
    ("stack.err.type", "The stacked wall type ({name}) sets the wall type of each step. Change the stack type, or Unstack first."),
    ("stack.err.height", "The stacked wall type ({name}) sets this height. Change the stack type, or Unstack first."),
    ("stack.err.taper", "A step of a stacked wall cannot have two thicknesses. Unstack first."),
    ("stack.err.short", "The wall is too low for the stacked wall type {name}: the lower steps leave nothing for the top one."),
    ("stack.err.opens", "A step that would be removed from {name} holds a door, window or niche. Delete or move it first."),
];
fn word(key: &str, fill: &[(&str, &str)]) -> String {
    let got = t(key, fill);
    if got != key {
        return got;
    }
    match WORDS.iter().find(|(k, _)| *k == key) {
        Some((_, v)) => fill.iter().fold((*v).to_string(), |s, (k, val)| s.replace(&format!("{{{k}}}"), val)),
        None => got,
    }
}
fn fail<T>(key: &str, fill: &[(&str, &str)]) -> R<T> {
    Err(JsErr(word(key, fill)))
}
/// `fail(key, fill)` for the callers that keep stacks through a change.
pub(crate) fn fail_with<T>(key: &str, fill: &[(&str, &str)]) -> R<T> {
    fail(key, fill)
}

/// JS `\s`
fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}
/// `s.replace(/\s+/g, ' ')`
fn squeeze(s: &str) -> String {
    let mut out = String::new();
    let mut in_space = false;
    for c in s.chars() {
        if is_space(c) {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}
/// `String(v ?? '')`
fn text(v: Option<&J>) -> String {
    match v {
        None | Some(J::Null) => String::new(),
        Some(v) => vp(v).string(),
    }
}

/// A stack type as it may be kept.
#[derive(Clone, Debug, PartialEq)]
pub struct StackType {
    pub id: String,
    pub name: String,
    pub align: String,
    /// (typeKey, height): None = the step takes the rest
    pub steps: Vec<(String, Option<f64>)>,
}
impl StackType {
    pub fn to_json(&self) -> J {
        let mut o = Map::new();
        o.insert("id".into(), J::from(self.id.as_str()));
        o.insert("name".into(), J::from(self.name.as_str()));
        o.insert("align".into(), J::from(self.align.as_str()));
        let steps = self
            .steps
            .iter()
            .map(|(k, h)| {
                let mut s = Map::new();
                s.insert("typeKey".into(), J::from(k.as_str()));
                s.insert("height".into(), h.map_or(J::Null, crate::js::jn));
                J::Object(s)
            })
            .collect();
        o.insert("steps".into(), J::Array(steps));
        J::Object(o)
    }
}

/// `cleanStackType(t)`: a stack type as it may be kept, or None
pub fn clean_stack_type(input: &J) -> Option<StackType> {
    let o = input.as_object()?;
    let steps_in = o.get("steps")?.as_array()?;
    let name = crate::js::slice16(crate::js::trim(&squeeze(&text(o.get("name")))), NAME_MAX);
    let id = crate::js::trim(&text(o.get("id"))).to_string();
    if name.is_empty() || id.is_empty() || steps_in.len() < 2 || steps_in.len() > STEPS_MAX {
        return None;
    }
    let mut steps = Vec::new();
    for (i, s) in steps_in.iter().enumerate() {
        let top = i == steps_in.len() - 1;
        let so = s.as_object();
        let type_key = crate::js::trim(&text(so.and_then(|m| m.get("typeKey")))).to_string();
        if type_key.is_empty() {
            return None;
        }
        let raw = so.and_then(|m| m.get("height"));
        let height = match raw {
            None | Some(J::Null) => None,
            Some(J::String(t)) if t.is_empty() => None,
            Some(v) => Some(vp(v).number()),
        };
        if height.is_none() && !top {
            return None;
        }
        if let Some(h) = height
            && !(h.is_finite() && h >= STEP_MIN && h <= 1e6)
        {
            return None;
        }
        steps.push((type_key, height));
    }
    let align = match o.get("align") {
        Some(J::String(a)) if ALIGNS.contains(&a.as_str()) => a.clone(),
        _ => "center".to_string(),
    };
    Some(StackType { id, name, align, steps })
}

/// `stepOffsets(align, thick, extSide)`: how far each step's centre line is from the lowest step's, to the wall's left (mm)
pub fn step_offsets(align: &str, thick: &[f64], ext_side: &str) -> Vec<f64> {
    let side = if ext_side == "right" { -1.0 } else { 1.0 };
    let sign = side
        * if align == "exterior" {
            1.0
        } else if align == "interior" {
            -1.0
        } else {
            0.0
        };
    let first = thick.first().copied().unwrap_or(f64::NAN);
    thick
        .iter()
        .map(|t| {
            let v = sign * (first - t) / 2.0;
            if v == 0.0 || v.is_nan() { 0.0 } else { v }
        })
        .collect()
}

/// `stepBands(steps, { offset, total })`: where each step stands, as (baseOffset, height), or None when the lower steps leave nothing
pub fn step_bands(heights: &[Option<f64>], offset: f64, total: f64) -> Option<Vec<(f64, f64)>> {
    let mut out = Vec::new();
    let mut z = 0.0;
    for h in heights {
        let h = h.unwrap_or(total - z);
        if !(h >= STEP_MIN - 1e-6) {
            return None;
        }
        out.push((offset + z, h));
        z += h;
    }
    Some(out)
}

/// `stepFor(heights, sill, height)`: the step a door or window goes into: (k, sill from that step's base), or None
pub fn step_for(heights: &[f64], sill: f64, height: f64) -> Option<(usize, f64)> {
    let mut z = 0.0;
    for (k, h) in heights.iter().enumerate() {
        if sill >= z - 0.5 && sill + height <= z + h + 0.5 {
            return Some((k, m::max(0.0, sill - z)));
        }
        z += h;
    }
    None
}

/// `offsetLine(a, b, bulge, off)`: a wall's line moved `off` mm to its left (an arc stays concentric)
pub fn offset_line(a: V2, b: V2, bulge: f64, off: f64) -> (V2, V2) {
    if off == 0.0 || off.is_nan() {
        return (a, b);
    }
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = m::hypot(dx, dy);
    let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
    let u = [dx / l, dy / l];
    let bulge = if bulge != 0.0 && !bulge.is_nan() { bulge } else { 0.0 };
    let half = 2.0 * m::atan(bulge);
    let mv = |p: V2, ang: f64| {
        let (c, s) = (m::cos(ang), m::sin(ang));
        let (tx, ty) = (u[0] * c - u[1] * s, u[0] * s + u[1] * c);
        [p[0] - ty * off, p[1] + tx * off]
    };
    (mv(a, -half), mv(b, half))
}

/// `crossing(p, q)`: where the two straight lines cross, or None when they are parallel
pub fn crossing(p: (V2, V2), q: (V2, V2)) -> Option<V2> {
    let u = [p.1[0] - p.0[0], p.1[1] - p.0[1]];
    let v = [q.1[0] - q.0[0], q.1[1] - q.0[1]];
    let c = u[0] * v[1] - u[1] * v[0];
    let scale = m::hypot(u[0], u[1]) * m::hypot(v[0], v[1]);
    let scale = if scale != 0.0 && !scale.is_nan() { scale } else { 1.0 };
    if c.abs() < 1e-9 * scale {
        return None;
    }
    let s = ((q.0[0] - p.0[0]) * v[1] - (q.0[1] - p.0[1]) * v[0]) / c;
    Some([p.0[0] + u[0] * s, p.0[1] + u[1] * s])
}

/// One stack as `joinStacks` takes it: the base wall's line and the centre line of every step.
#[derive(Clone, Debug, PartialEq)]
pub struct StackLines {
    pub storey: Option<f64>,
    pub a: V2,
    pub b: V2,
    pub bulge: f64,
    pub lines: Vec<(V2, V2)>,
    pub thick: Vec<f64>,
}

/// `joinStacks(stacks, tol)`: corners and T's between stacks, so step k of one meets step k of the other (`lines` changed in place)
pub fn join_stacks(stacks: &mut [StackLines], tol: f64) {
    let near = |p: V2, q: V2| m::hypot(p[0] - q[0], p[1] - q[1]) <= tol;
    let straight: Vec<usize> = (0..stacks.len()).filter(|&i| !(stacks[i].bulge != 0.0 && !stacks[i].bulge.is_nan())).collect();
    let th0 = |s: &StackLines| s.thick.first().copied().unwrap_or(f64::NAN);
    for &ai in &straight {
        for end in [0usize, 1] {
            let p = if end == 0 { stacks[ai].a } else { stacks[ai].b };
            let corner: Vec<usize> = straight
                .iter()
                .copied()
                .filter(|&bi| bi != ai && stacks[bi].storey == stacks[ai].storey && (near(stacks[bi].a, p) || near(stacks[bi].b, p)))
                .collect();
            if corner.len() == 1 {
                let bi = corner[0];
                let other = if near(stacks[bi].a, p) { 0 } else { 1 };
                let n = stacks[ai].lines.len().min(stacks[bi].lines.len());
                for k in 1..n {
                    let (la, lb) = (stacks[ai].lines[k], stacks[bi].lines[k]);
                    if let Some(x) = crossing(la, lb)
                        && m::hypot(x[0] - p[0], x[1] - p[1]) <= 4.0 * m::max(th0(&stacks[ai]), th0(&stacks[bi]))
                    {
                        if end == 0 {
                            stacks[ai].lines[k].0 = x
                        } else {
                            stacks[ai].lines[k].1 = x
                        }
                        if other == 0 { stacks[bi].lines[k].0 = x } else { stacks[bi].lines[k].1 = x }
                    }
                }
                continue;
            }
            if !corner.is_empty() {
                continue;
            }
            for &bi in &straight {
                if bi == ai || stacks[bi].storey != stacks[ai].storey {
                    continue;
                }
                let (ba, bb) = (stacks[bi].a, stacks[bi].b);
                let u = [bb[0] - ba[0], bb[1] - ba[1]];
                let l = m::hypot(u[0], u[1]);
                let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
                let s = ((p[0] - ba[0]) * u[0] + (p[1] - ba[1]) * u[1]) / l;
                let off = ((p[1] - ba[1]) * u[0] - (p[0] - ba[0]) * u[1]) / l;
                if !(s > tol && s < l - tol && off.abs() <= th0(&stacks[bi]) / 2.0 + tol) {
                    continue;
                }
                for k in 1..stacks[ai].lines.len() {
                    let Some(host) = stacks[bi].lines.get(k.min(stacks[bi].lines.len().saturating_sub(1))).copied() else { continue };
                    let x = if off.abs() <= tol { crossing(stacks[ai].lines[k], host) } else { None };
                    if let Some(x) = x
                        && m::hypot(x[0] - p[0], x[1] - p[1]) <= 4.0 * m::max(th0(&stacks[ai]), th0(&stacks[bi]))
                    {
                        if end == 0 { stacks[ai].lines[k].0 = x } else { stacks[ai].lines[k].1 = x }
                    }
                }
                break;
            }
        }
    }
}

/// `stepsMeet(a, b)`: may two walls be joined, as far as stacks go? (`joinOff.step` of each)
pub fn steps_meet(a: Option<f64>, b: Option<f64>) -> bool {
    if a.is_none() && b.is_none() {
        return true;
    }
    a.unwrap_or(0.0) == b.unwrap_or(0.0)
}

// ------------------------------------------------------------------------------------------------------- wall-stack-model.js

fn project_id(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}

/// `readStackTypes(w)`: the project's stacked wall types (junk in the file is left out, never an error)
pub fn read_stack_types(w: &mut W<'_>) -> R<Vec<StackType>> {
    let Some(pid) = project_id(w) else { return Ok(Vec::new()) };
    let raw = match w.read_pset(pid, TYPES_PSET)? {
        Some(ps) => ps.get("Types").cloned(),
        None => None,
    };
    let Some(raw) = raw.filter(P::truthy) else { return Ok(Vec::new()) };
    let Ok(doc) = serde_json::from_str::<J>(&raw.string()) else { return Ok(Vec::new()) };
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    if let Some(list) = doc.get("types").and_then(J::as_array) {
        for x in list {
            if let Some(ty) = clean_stack_type(x)
                && !seen.contains(&ty.id)
            {
                seen.push(ty.id.clone());
                out.push(ty);
            }
        }
    }
    out.truncate(TYPES_MAX);
    Ok(out)
}
/// `writeStackTypes(w, types)`
pub fn write_stack_types(w: &mut W<'_>, types: &[StackType]) -> R<()> {
    let Some(pid) = project_id(w) else { return fail("stack.err.project", &[]) };
    if types.len() > TYPES_MAX {
        return fail("stack.err.many", &[]);
    }
    let mut doc = Map::new();
    doc.insert("version".into(), J::from(1));
    doc.insert("types".into(), J::Array(types.iter().map(StackType::to_json).collect()));
    let text = crate::libitem::js_stringify(&J::Object(doc));
    w.upsert_pset(pid, TYPES_PSET, &[row("Types", "IFCTEXT", P::s(&text))])?;
    Ok(())
}
/// `addStackTypes(w, raw, typeMap)`: types that came with a paste and are not here yet (same id = kept as this project has it)
pub fn add_stack_types(w: &mut W<'_>, raw: &[J], type_map: &HashMap<String, String>) -> R<()> {
    if raw.is_empty() {
        return Ok(());
    }
    let have = read_stack_types(w)?;
    let mut add: Vec<StackType> = raw.iter().filter_map(clean_stack_type).filter(|t| !have.iter().any(|x| x.id == t.id)).collect();
    for ty in &mut add {
        for s in &mut ty.steps {
            if let Some(to) = type_map.get(&s.0).filter(|v| !v.is_empty()) {
                s.0 = to.clone();
            }
        }
    }
    if !add.is_empty() {
        let mut all = have;
        all.extend(add);
        write_stack_types(w, &all)?;
    }
    Ok(())
}
/// `writeMark(w, wallId, { id, type, k, n })`
pub fn write_mark(w: &mut W<'_>, wall_id: Id, mark: &StackMark) -> R<()> {
    w.upsert_pset(
        wall_id,
        STACK_PSET,
        &[
            row("Stack", "IFCIDENTIFIER", P::s(&mark.id)),
            row("Type", "IFCIDENTIFIER", P::s(&mark.ty)),
            row("Step", "IFCINTEGER", P::Num(mark.k)),
            row("Steps", "IFCINTEGER", P::Num(mark.n)),
        ],
    )?;
    Ok(())
}
fn blank_mark() -> StackMark {
    StackMark { id: String::new(), ty: String::new(), k: 0.0, n: 0.0 }
}

/// `markStacksIn(w, guids, typeId)`: mark walls just drawn as the lowest step of a new stack each
pub fn mark_stacks_in(w: &mut W<'_>, guids: &[String], type_id: &str) -> R<()> {
    if !read_stack_types(w)?.iter().any(|t| t.id == type_id) {
        return fail("stack.err.notype", &[]);
    }
    for g in guids {
        if let Some(id) = w.by_guid(g)? {
            write_mark(w, id, &StackMark { id: g.clone(), ty: type_id.to_string(), k: 0.0, n: 0.0 })?;
        }
    }
    Ok(())
}
/// `saveStackTypeIn(w, input)`: add or change a type
pub fn save_stack_type_in(w: &mut W<'_>, input: &J) -> R<()> {
    let Some(ty) = clean_stack_type(input) else { return fail("stack.err.bad", &[]) };
    let records = read_assemblies(w, "wall")?;
    for s in &ty.steps {
        if type_layers(&s.0, &records).is_none() {
            return fail("stack.err.walltype", &[("name", &ty.name)]);
        }
    }
    let list = read_stack_types(w)?;
    if list.iter().any(|x| x.id != ty.id && x.name.to_lowercase() == ty.name.to_lowercase()) {
        return fail("stack.err.name", &[]);
    }
    let next: Vec<StackType> = if list.iter().any(|x| x.id == ty.id) {
        list.iter().map(|x| if x.id == ty.id { ty.clone() } else { x.clone() }).collect()
    } else {
        list.iter().cloned().chain([ty.clone()]).collect()
    };
    write_stack_types(w, &next)
}
/// `deleteStackTypeIn(w, id)`
pub fn delete_stack_type_in(w: &mut W<'_>, id: &str) -> R<()> {
    let walls = read_model_walls(w, None)?;
    if walls.iter().any(|x| x.stack && x.stack_mark.as_ref().is_some_and(|m| m.ty == id)) {
        return fail("stack.err.used", &[]);
    }
    let rest: Vec<StackType> = read_stack_types(w)?.into_iter().filter(|t| t.id != id).collect();
    write_stack_types(w, &rest)
}
/// The steps of the stacks the walls named belong to.
fn steps_of<'a>(walls: &'a [ModelWall], guids: &[String]) -> Vec<&'a ModelWall> {
    let ids: Vec<&str> = walls
        .iter()
        .filter(|x| x.stack && guids.contains(&x.base.guid))
        .filter_map(|x| x.stack_mark.as_ref().map(|m| m.id.as_str()))
        .collect();
    walls.iter().filter(|x| x.stack && x.stack_mark.as_ref().is_some_and(|m| ids.contains(&m.id.as_str()))).collect()
}
/// `unstackIn(w, guids)`: the walls stay as they are, as plain walls. → (the storeys touched, the wall ids)
pub fn unstack_in(w: &mut W<'_>, guids: &[String]) -> R<(Vec<Option<f64>>, Vec<Id>)> {
    let walls = read_model_walls(w, None)?;
    let list = steps_of(&walls, guids);
    if list.is_empty() {
        return fail("stack.err.none", &[]);
    }
    let mut storeys: Vec<Option<f64>> = Vec::new();
    for x in &list {
        if !storeys.contains(&x.base.storey) {
            storeys.push(x.base.storey);
        }
    }
    for x in &list {
        write_mark(w, x.base.id, &blank_mark())?;
    }
    Ok((storeys, list.iter().map(|x| x.base.id).collect()))
}
/// `retypeStackIn(w, guids, typeId)`: placed stacks take another stack type
pub fn retype_stack_in(w: &mut W<'_>, guids: &[String], type_id: &str) -> R<Vec<Id>> {
    if !read_stack_types(w)?.iter().any(|t| t.id == type_id) {
        return fail("stack.err.notype", &[]);
    }
    let walls = read_model_walls(w, None)?;
    let list = steps_of(&walls, guids);
    if list.is_empty() {
        return fail("stack.err.none", &[]);
    }
    for x in &list {
        if let Some(m) = &x.stack_mark {
            write_mark(w, x.base.id, &StackMark { ty: type_id.to_string(), ..m.clone() })?;
        }
    }
    Ok(list.iter().map(|x| x.base.id).collect())
}
/// `wholeStackGuids(walls, guids)`: every wall of the stacks the picked walls belong to (the picked ones included, in order)
pub fn whole_stack_guids(walls: &[ModelWall], guids: &[String]) -> Vec<String> {
    let mut stacks: Vec<&str> = Vec::new();
    for x in walls.iter().filter(|x| x.stack && guids.contains(&x.base.guid)) {
        if let Some(m) = &x.stack_mark
            && !stacks.contains(&m.id.as_str())
        {
            stacks.push(m.id.as_str());
        }
    }
    if stacks.is_empty() {
        return guids.to_vec();
    }
    let mut out = guids.to_vec();
    out.extend(
        walls
            .iter()
            .filter(|x| x.stack && x.stack_mark.as_ref().is_some_and(|m| stacks.contains(&m.id.as_str())) && !guids.contains(&x.base.guid))
            .map(|x| x.base.guid.clone()),
    );
    out
}
