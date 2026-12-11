//! dims-ors.js DIMBREAK and dimkinds.js `applyExtras` (CadCraft 0.12.1, 1.0 ORS.6): gaps in a dimension's extension
//! and dimension lines where other objects cross them (Auto), between two picked points (Manual), or removed.
//!
//! Since 0.14.0 (MW.208) Auto also opens a gap where a line runs **through a text**: a text of one line or a
//! paragraph, the text of another dimension or of a multileader, and the texts and attribute values inside a block
//! reference. The gap is the stretch inside the text's box plus half a break on each side, and the cuts of one line
//! come back in order with those that overlap or touch joined ([`break_cuts`]).
//!
//! A dimension keeps the breaks in its `brk` record, the reference's shape for field:
//!
//! ```text
//! brk = { auto?: true, gap?, au: [[part index, f0, f1], …], man: [[part index, f0, f1], …] }
//! ```
//!
//! `au` are the automatic gaps (worked out again when things move while `auto`), `man` the ones put by hand; the part
//! index counts the extension / dimension lines and arcs in the order [`crate::dims::dim_raw_parts`] builds them, and
//! `f0` / `f1` are fractions along that part. Auto ones **replace** the automatic gaps a dimension had (and keep its
//! hand cuts); a manual one is added (and keeps an `auto` dimension automatic).
//!
//! The width of a gap is [`break_gap`]: the dimension's own `brk.gap` when it has a positive one, else
//! `1.5 × the style's text height × scale` (3.75 at the defaults).

use core::cmp::Ordering;
#[allow(unused_imports)]
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::dims::dim_raw_parts;
use crate::dimstyle::{full, role};
use crate::geom::{
    Blocks, Bounds, M, Prim, TAU, angle_of, attr_texts, dim_parts, dist, f, insert_matrix, intersect, m_apply, norm_angle, prim_point,
    prims, text_corners,
};
use crate::pick::{entity_bounds, valid_bounds};
use cc_cad::doc::{Doc, DocError, SpaceId};
use cc_cad::entity::{Entity, Geo};
use cc_cad::js;
use cc_geom::P2;

/// A break's width, × the text height (3.75 at the defaults).
pub const BREAK_FACTOR: f64 = 1.5;
/// The roles a break can cut (dimkinds.js `CUT_ROLES`).
pub const CUT_ROLES: [&str; 5] = ["ext1", "ext2", "dim", "dim1", "dim2"];
/// How many dimension × object looks the automatic pass allows in one edit (dims-assoc.js `MAX_WORK`).
pub const MAX_WORK: usize = 4_000_000;
/// How deep texts are looked for inside block references (dims-ors.js `textQuads`: `depth > 16` stops).
pub const TEXT_DEPTH: usize = 16;
/// The most text boxes one Auto pass keeps. Spec gap: the JS has no cap, and blocks inserted inside blocks multiply
/// (as [`crate::geom::MAX_PRIMS`] says of their outlines); no real drawing comes near it.
pub const MAX_TEXT_BOXES: usize = 500_000;

/// One gap: the part it is on and the fractions of that part it spans.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub part: usize,
    pub f0: f64,
    pub f1: f64,
}

fn dim_of(e: &Entity) -> Option<&cc_cad::entity::Dim> {
    if let Geo::Dim(d) = &e.geo { Some(d) } else { None }
}

fn brk_of(e: &Entity) -> Option<&Value> {
    e.extra.get("brk")
}

/// The `gap` a record holds, when it is a positive number the reference would take.
fn gap_of(brk: Option<&Value>) -> Option<&Value> {
    let v = brk?.get("gap")?;
    (js::to_number_opt(Some(v)) > 0.0).then_some(v)
}

/// A break's width for this dimension, in drawing units.
pub fn break_gap(e: &Entity) -> f64 {
    if let Some(g) = gap_of(brk_of(e)) {
        return js::to_number_opt(Some(g));
    }
    let st = dim_of(e).map_or_else(|| full(None), |d| full(d.st.as_ref()));
    BREAK_FACTOR * st.n("txt") * st.or("scale", 1.0)
}

/// The primitive of a part (`{k:'L',…}` or the arc's normalized sweep).
fn part_prim(p: &Entity) -> Option<Prim> {
    match &p.geo {
        Geo::Line(l) => Some(Prim::l(l.x1, l.y1, l.x2, l.y2)),
        Geo::Arc(a) => {
            let a0 = norm_angle(a.a0);
            let mut sw = norm_angle(a.a1 - a.a0);
            if sw < 1e-12 {
                sw = TAU;
            }
            Some(Prim::a(a.cx, a.cy, a.r, a0, a0 + sw))
        }
        _ => None,
    }
}

fn part_len(p: &Prim) -> f64 {
    if p.is_l() { js::hypot(p.x2 - p.x1, p.y2 - p.y1) } else { p.r * (p.a1 - p.a0) }
}

/// `fracOn(p, q)`: where along the part the point lies (a line's squared-length fraction, an arc's swept fraction).
fn frac_on(e: &Entity, pr: &Prim, q: P2) -> f64 {
    if let Geo::Line(l) = &e.geo {
        let (dx, dy) = (l.x2 - l.x1, l.y2 - l.y1);
        let l2 = dx * dx + dy * dy;
        if l2 < 1e-24 {
            return 0.0;
        }
        return ((q.x - l.x1) * dx + (q.y - l.y1) * dy) / l2;
    }
    let sweep = pr.a1 - pr.a0;
    if sweep.abs() < 1e-24 {
        return 0.0;
    }
    norm_angle(angle_of(P2::new(pr.cx, pr.cy), q) - pr.a0) / sweep
}

/// Is this part one DIMBREAK can cut?
pub(crate) fn cuttable(p: &Entity) -> bool {
    matches!(p.geo, Geo::Line(_) | Geo::Arc(_)) && role(p).is_some_and(|r| CUT_ROLES.contains(&r))
}

fn clamp01(x: f64) -> f64 {
    js::max(0.0, js::min(1.0, x))
}

/// A text's box: its four corners in world coordinates and their extent (dims-ors.js `boxed`).
#[derive(Clone, Copy, Debug)]
struct TextBox {
    c: [P2; 4],
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
}

fn boxed(c: [P2; 4]) -> TextBox {
    let [a, b, cc, d] = c;
    TextBox {
        c,
        min_x: js::min(js::min(a.x, b.x), js::min(cc.x, d.x)),
        max_x: js::max(js::max(a.x, b.x), js::max(cc.x, d.x)),
        min_y: js::min(js::min(a.y, b.y), js::min(cc.y, d.y)),
        max_y: js::max(js::max(a.y, b.y), js::max(cc.y, d.y)),
    }
}

/// `place(p)`: a point inside nested block references out to the world, the innermost reference first (the JS nests
/// one closure per reference; the matrices are applied one after another, not multiplied, so the corners are its).
fn place(chain: &[M], q: P2) -> P2 {
    chain.iter().rev().fold(q, |q, m| m_apply(m, q))
}

/// `textQuads(o, blocks, place, depth, out)`: the boxes of the texts an object shows, each as four corners in world
/// coordinates: a text of one line or a paragraph, the text of a dimension or a multileader's note, and text and
/// attribute values inside a block reference (turned, scaled and mirrored with it).
///
/// A block with parameters is read as its own objects, as [`prims`] reads it here (the reference asks `bpParts` for
/// what this one reference shows).
fn text_quads(o: &Entity, blocks: Option<&Blocks>, chain: &mut Vec<M>, depth: usize, out: &mut Vec<TextBox>) {
    if depth > TEXT_DEPTH || out.len() >= MAX_TEXT_BOXES {
        return;
    }
    match &o.geo {
        Geo::Text(t) => {
            if !js::trim(&t.s).is_empty() {
                out.push(boxed(text_corners(t).map(|q| place(chain, q))));
            }
        }
        Geo::Dim(d) => {
            for c in dim_parts(o, d.block.as_deref(), blocks).iter() {
                text_quads(c, blocks, chain, depth.saturating_add(1), out);
            }
        }
        Geo::Mleader(_) => {
            for c in &crate::leader::leader_geometry(o) {
                text_quads(c, blocks, chain, depth.saturating_add(1), out);
            }
        }
        Geo::Insert(ins) => {
            let Some(blk) = blocks.and_then(|b| b.get(&ins.block)) else { return };
            chain.push(insert_matrix(ins, blk));
            for c in blk.entities.iter() {
                text_quads(c, blocks, chain, depth.saturating_add(1), out);
            }
            for t in attr_texts(ins, Some(blk), false) {
                if out.len() >= MAX_TEXT_BOXES {
                    break;
                }
                if let Geo::Text(t) = &t.geo {
                    out.push(boxed(text_corners(t).map(|q| place(chain, q))));
                }
            }
            chain.pop();
        }
        _ => {}
    }
}

/// `a - b` as a sort order that is total, so a sort can never be handed an inconsistent one: a NaN (which the JS
/// comparator leaves wherever it lies) goes after every number.
fn num_order(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

/// `insideQuad(c, q)`: strictly inside a convex quadrilateral, either way round: a line that only runs along an edge
/// is not inside.
fn inside_quad(c: &[P2; 4], q: P2) -> bool {
    let [p0, p1, p2, p3] = *c;
    let mut sg = 0i8;
    for (a, b) in [(p0, p1), (p1, p2), (p2, p3), (p3, p0)] {
        let (ex, ey) = (b.x - a.x, b.y - a.y);
        let l = js::hypot(ex, ey);
        if !(l > 1e-12) {
            return false;
        }
        let h = (ex * (q.y - a.y) - ey * (q.x - a.x)) / l;
        if h.abs() <= 1e-9 * js::max(1.0, l) {
            return false;
        }
        if sg != 0 && (h > 0.0) != (sg > 0) {
            return false;
        }
        sg = if h > 0.0 { 1 } else { -1 };
    }
    true
}

/// `insideRanges(p, pr, box)`: the stretches `[f0, f1]` of a dimension's line or arc that lie inside one text box.
fn inside_ranges(p: &Entity, pr: &Prim, bx: &TextBox) -> Vec<(f64, f64)> {
    let mut fs: Vec<f64> = vec![0.0, 1.0];
    let [p0, p1, p2, p3] = bx.c;
    for (a, b) in [(p0, p1), (p1, p2), (p2, p3), (p3, p0)] {
        for x in intersect(pr, &Prim::l(a.x, a.y, b.x, b.y), false, false) {
            let f = frac_on(p, pr, x);
            if f > 0.0 && f < 1.0 {
                fs.push(f);
            }
        }
    }
    fs.sort_by(|a, b| num_order(*a, *b));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for w in fs.windows(2) {
        let [a, b] = *w else { continue };
        if b - a <= 1e-9 || !inside_quad(&bx.c, prim_point(pr, (a + b) / 2.0)) {
            continue;
        }
        if let Some(last) = out.last_mut()
            && a - last.1 <= 1e-9
        {
            last.1 = b;
        } else {
            out.push((a, b));
        }
    }
    out
}

/// `mergeCuts(cuts)`: one list per line, in order, with gaps that overlap or touch joined. The fractions are rounded
/// to nine places first, as the record keeps them.
fn merge_cuts(cuts: &[Cut]) -> Vec<Cut> {
    let r9 = |x: f64| js::round(x * 1e9) / 1e9;
    let mut r: Vec<Cut> = cuts.iter().map(|c| Cut { part: c.part, f0: r9(c.f0), f1: r9(c.f1) }).collect();
    // `a[0] - b[0] || a[1] - b[1]`; the sort is stable, as the JS one is
    r.sort_by(|a, b| a.part.cmp(&b.part).then(num_order(a.f0, b.f0)));
    let mut out: Vec<Cut> = Vec::new();
    for c in r {
        if let Some(last) = out.last_mut()
            && last.part == c.part
            && c.f0 <= last.f1 + 1e-9
        {
            last.f1 = js::max(last.f1, c.f1);
        } else if c.f1 > c.f0 {
            out.push(c);
        }
    }
    out
}

/// `breakCuts(d, others, blocks, gap)`: where the dimension's cuttable lines cross the other objects and run through
/// their texts, merged per line.
pub fn break_cuts(e: &Entity, others: &[Entity], blocks: Option<&Blocks>) -> Vec<Cut> {
    break_cuts_gap(e, others, blocks, break_gap(e))
}

fn break_cuts_gap(e: &Entity, others: &[Entity], blocks: Option<&Blocks>, gap: f64) -> Vec<Cut> {
    let parts = dim_raw_parts(e);
    let mut obst: Vec<Prim> = Vec::new();
    let mut boxes: Vec<TextBox> = Vec::new();
    let mut chain: Vec<M> = Vec::new();
    for o in others {
        // `o.id === d.id` (two id-less objects count as the same one) and a viewport's outline are not obstacles
        if o.id == e.id || matches!(o.geo, Geo::Viewport(_)) {
            continue;
        }
        for q in prims(o, blocks) {
            if !q.boxed {
                obst.push(q);
            }
        }
        chain.clear();
        text_quads(o, blocks, &mut chain, 0, &mut boxes);
    }
    let mut cuts: Vec<Cut> = Vec::new();
    let mut index = 0usize;
    for p in &parts {
        if !cuttable(p) {
            continue;
        }
        let i = index;
        index = index.saturating_add(1);
        let Some(pr) = part_prim(p) else { continue };
        let l = part_len(&pr);
        if !(l > 1e-12) {
            continue;
        }
        let half = gap / 2.0 / l;
        for q in &obst {
            for x in intersect(&pr, q, false, false) {
                let f = frac_on(p, &pr, x);
                if f < -1e-9 || f > 1.0 + 1e-9 {
                    continue;
                }
                cuts.push(Cut { part: i, f0: js::max(0.0, f - half), f1: js::min(1.0, f + half) });
            }
        }
        // the part's own box (an arc: its whole circle) rules out most texts before any edge is worked out
        let (min_x, max_x, min_y, max_y) = if pr.is_l() {
            (js::min(pr.x1, pr.x2), js::max(pr.x1, pr.x2), js::min(pr.y1, pr.y2), js::max(pr.y1, pr.y2))
        } else {
            (pr.cx - pr.r, pr.cx + pr.r, pr.cy - pr.r, pr.cy + pr.r)
        };
        for b in &boxes {
            if b.min_x > max_x || b.max_x < min_x || b.min_y > max_y || b.max_y < min_y {
                continue;
            }
            for (a, z) in inside_ranges(p, &pr, b) {
                cuts.push(Cut { part: i, f0: js::max(0.0, a - half), f1: js::min(1.0, z + half) });
            }
        }
    }
    merge_cuts(&cuts)
}

/// `manualCut(d, a, b)`: a break between two points, on the dimension's line nearest the first.
pub fn manual_cut(e: &Entity, a: P2, b: P2) -> Option<Cut> {
    let parts = dim_raw_parts(e);
    let mut best: Option<(usize, Prim, usize)> = None;
    let mut bd = f64::INFINITY;
    let mut index = 0usize;
    for (at, p) in parts.iter().enumerate() {
        if !cuttable(p) {
            continue;
        }
        let i = index;
        index = index.saturating_add(1);
        let Some(pr) = part_prim(p) else { continue };
        let q = prim_point(&pr, clamp01(frac_on(p, &pr, a)));
        let dd = dist(q, a);
        if dd < bd {
            bd = dd;
            best = Some((i, pr, at));
        }
    }
    let (i, pr, at) = best?;
    let part = parts.get(at)?;
    let f0 = clamp01(frac_on(part, &pr, a));
    let f1 = clamp01(frac_on(part, &pr, b));
    if (f1 - f0).abs() < 1e-9 {
        return None;
    }
    Some(Cut { part: i, f0: js::min(f0, f1), f1: js::max(f0, f1) })
}

fn cut_value(c: &Cut) -> Value {
    // the part is an integer in the reference's record (JS writes `2`, not `2.0`)
    Value::Array(vec![Value::from(c.part), cc_cad::num(c.f0), cc_cad::num(c.f1)])
}

fn arr(v: Option<&Value>) -> Vec<Value> {
    v.and_then(Value::as_array).cloned().unwrap_or_default()
}

fn brk_shape(e: &Entity) -> Option<&Map<String, Value>> {
    brk_of(e).and_then(Value::as_object)
}

/// `withBreaks(d, cuts, { auto })` → the dimension with these breaks.
///
/// Auto replaces the automatic gaps (keeping the hand ones); a manual break is added, and an auto dimension stays
/// automatic. With no automatic mode and no hand cuts the record is dropped.
pub fn with_breaks(e: &Entity, cuts: &[Cut], auto: bool) -> Entity {
    let b = brk_shape(e);
    let old_auto = b.and_then(|b| b.get("auto")).is_some_and(|v| js::truthy(Some(v)));
    let old_au = arr(b.and_then(|b| b.get("au")));
    let old_man = arr(b.and_then(|b| b.get("man")));
    let mut out = e.clone();
    out.extra.remove("brk");
    if let Geo::Dim(d) = &mut out.geo {
        d.block = None;
    }
    let is_auto = auto || old_auto;
    let au: Vec<Value> = if auto { cuts.iter().map(cut_value).collect() } else { old_au };
    let mut man = old_man;
    if !auto {
        man.extend(cuts.iter().map(cut_value));
    }
    if !is_auto && man.is_empty() {
        return out;
    }
    let mut o = Map::new();
    if is_auto {
        o.insert("auto".into(), Value::Bool(true));
    }
    if let Some(g) = gap_of(brk_of(e)) {
        o.insert("gap".into(), g.clone());
    }
    if !au.is_empty() {
        o.insert("au".into(), Value::Array(au));
    }
    if !man.is_empty() {
        o.insert("man".into(), Value::Array(man));
    }
    out.extra.insert("brk".into(), Value::Object(o));
    out
}

/// `withoutBreaks(d)`.
pub fn without_breaks(e: &Entity) -> Entity {
    let mut out = e.clone();
    out.extra.remove("brk");
    if let Geo::Dim(d) = &mut out.geo {
        d.block = None;
    }
    out
}

fn list_len(v: Option<&Value>) -> usize {
    v.and_then(Value::as_array).map_or(0, Vec::len)
}

/// `breakCount(d)`: how many gaps a dimension has.
pub fn break_count(e: &Entity) -> usize {
    let Some(b) = brk_of(e).filter(|v| js::truthy(Some(v))) else { return 0 };
    list_len(b.get("au")).saturating_add(list_len(b.get("man")))
}

/// Clean cuts → merged `[f0, f1]` ranges per part index (`cutsByPart`). A hostile record is cut to what the reference
/// reads: three numbers, an integer part at least 0, fractions within 0..1.
fn cuts_by_part(brk: &Value) -> BTreeMap<usize, Vec<(f64, f64)>> {
    let mut by: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
    for c in [brk.get("au"), brk.get("man")].into_iter().flatten() {
        let Some(list) = c.as_array() else { continue };
        for cut in list {
            let Some(a) = cut.as_array() else { continue };
            let (Some(part), Some(x), Some(y)) =
                (a.first().and_then(Value::as_f64), a.get(1).and_then(Value::as_f64), a.get(2).and_then(Value::as_f64))
            else {
                continue;
            };
            if !part.is_finite() || part.fract() != 0.0 || !(0.0..=1e6).contains(&part) {
                continue;
            }
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let index = part as usize;
            let f0 = clamp01(js::min(x, y));
            let f1 = clamp01(js::max(x, y));
            if f1 - f0 < 1e-9 {
                continue;
            }
            by.entry(index).or_default().push((f0, f1));
        }
    }
    for list in by.values_mut() {
        list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for r in list.iter().copied() {
            if let Some(last) = merged.last_mut()
                && r.0 <= last.1 + 1e-9
            {
                last.1 = js::max(last.1, r.1);
            } else {
                merged.push(r);
            }
        }
        *list = merged;
    }
    by
}

/// The pieces of a part the kept ranges leave.
fn keep_ranges(cuts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut keep: Vec<(f64, f64)> = Vec::new();
    let mut from = 0.0f64;
    for (f0, f1) in cuts.iter().copied() {
        if f0 - from > 1e-9 {
            keep.push((from, f0));
        }
        from = f1;
    }
    if 1.0 - from > 1e-9 {
        keep.push((from, 1.0));
    }
    keep
}

fn split_part(p: &Entity, cuts: &[(f64, f64)], out: &mut Vec<Entity>) {
    let Some(pr) = part_prim(p) else { return };
    for (f0, f1) in keep_ranges(cuts) {
        let mut q = p.clone();
        match &mut q.geo {
            Geo::Line(l) => {
                let a = P2::new(l.x1 + (l.x2 - l.x1) * f0, l.y1 + (l.y2 - l.y1) * f0);
                let b = P2::new(l.x1 + (l.x2 - l.x1) * f1, l.y1 + (l.y2 - l.y1) * f1);
                (l.x1, l.y1, l.x2, l.y2) = (a.x, a.y, b.x, b.y);
            }
            Geo::Arc(a) => {
                let sweep = pr.a1 - pr.a0;
                a.a0 = norm_angle(pr.a0 + sweep * f0);
                a.a1 = norm_angle(pr.a0 + sweep * f1);
            }
            _ => continue,
        }
        out.push(q);
    }
}

/// `applyExtras`' break half: the raw parts with the dimension's gaps taken out. Called by
/// [`crate::dims::dim_geometry`] before the style is applied, so the part indices are the record's.
pub(crate) fn apply_breaks(e: &Entity, parts: Vec<Entity>) -> Vec<Entity> {
    let Some(brk) = brk_of(e) else { return parts };
    if list_len(brk.get("au")) == 0 && list_len(brk.get("man")) == 0 {
        return parts;
    }
    let by = cuts_by_part(brk);
    if by.is_empty() {
        return parts;
    }
    let mut out: Vec<Entity> = Vec::new();
    let mut index = 0usize;
    for p in parts {
        if !cuttable(&p) {
            out.push(p);
            continue;
        }
        let i = index;
        index = index.saturating_add(1);
        match by.get(&i) {
            Some(cuts) => split_part(&p, cuts, &mut out),
            None => out.push(p),
        }
    }
    out
}

fn is_auto(e: &Entity) -> bool {
    matches!(e.geo, Geo::Dim(_)) && e.extra.get("brk").and_then(|b| b.get("auto")).is_some_and(|v| js::truthy(Some(v)))
}

/// The cached bounding box of one object (dims-assoc.js `boxOf`), `None` when it has no usable bounds.
fn box_of(e: &Entity, cache: &mut BTreeMap<u64, Option<Bounds>>, blocks: &Blocks) -> Option<Bounds> {
    if let Some(id) = e.id {
        if let Some(b) = cache.get(&id) {
            return *b;
        }
        let b = entity_bounds(e, Some(blocks));
        let b = valid_bounds(&b).then_some(b);
        cache.insert(id, b);
        return b;
    }
    let b = entity_bounds(e, Some(blocks));
    valid_bounds(&b).then_some(b)
}

/// The reference compares the cuts it just worked out with the record's (`JSON.stringify(cuts) ===
/// JSON.stringify(d.brk.au || [])`); compared number for number here, so an integral value a file wrote as `2.0` still
/// reads as 2.
fn same_cuts(cuts: &[Cut], au: Option<&Value>) -> bool {
    let list = match au {
        None => return cuts.is_empty(),
        Some(Value::Array(a)) => a,
        Some(_) => return false,
    };
    if list.len() != cuts.len() {
        return false;
    }
    cuts.iter().zip(list).all(|(c, v)| {
        let Some(a) = v.as_array() else { return false };
        a.len() == 3
            && a.first().and_then(Value::as_f64) == Some(f(c.part))
            && a.get(1).and_then(Value::as_f64) == Some(c.f0)
            && a.get(2).and_then(Value::as_f64) == Some(c.f1)
    })
}

fn with_au(brk: Option<&Value>, cuts: &[Cut]) -> Value {
    let mut o = brk.and_then(Value::as_object).cloned().unwrap_or_default();
    if cuts.is_empty() {
        o.shift_remove("au");
    } else {
        o.insert("au".into(), Value::Array(cuts.iter().map(cut_value).collect()));
    }
    Value::Object(o)
}

/// dims-assoc.js `syncMap`'s automatic-break pass: every dimension with `brk.auto` in the space has its gaps worked
/// out again, keeping the record's `gap` and hand cuts, and is updated only when they changed. Runs inside the change,
/// so the new gaps are part of its undo step. The work is capped (`MAX_WORK` dimension × object looks) as the
/// reference caps it.
pub fn refresh_auto_breaks(doc: &mut Doc, space: SpaceId) -> Result<(), DocError> {
    let ents: Vec<Entity> = doc.space_entities(space).cloned().collect();
    let autos: Vec<Entity> = ents.iter().filter(|e| is_auto(e)).cloned().collect();
    if autos.is_empty() {
        return Ok(());
    }
    if autos.len().saturating_mul(ents.len()) > MAX_WORK {
        return Ok(());
    }
    let blocks = doc.blocks.clone();
    let mut boxes: BTreeMap<u64, Option<Bounds>> = BTreeMap::new();
    for d0 in &autos {
        let Some(id) = d0.id else { continue };
        let Some(d) = doc.space_entities(space).find(|e| e.id == Some(id)).cloned() else { continue };
        // the extent of the dimension itself, without its gaps or an imported block (dims-assoc.js `db`)
        let mut clean = d.clone();
        clean.extra.remove("brk");
        if let Geo::Dim(dd) = &mut clean.geo {
            dd.block = None;
        }
        let db = entity_bounds(&clean, Some(&blocks));
        if !valid_bounds(&db) {
            continue;
        }
        let mut near: Vec<Entity> = Vec::new();
        for e in &ents {
            if e.id == Some(id) || matches!(e.geo, Geo::Viewport(_)) || !doc.visible(e) {
                continue;
            }
            let Some(b) = box_of(e, &mut boxes, &blocks) else { continue };
            if b.max_x >= db.min_x && b.min_x <= db.max_x && b.max_y >= db.min_y && b.min_y <= db.max_y {
                near.push(e.clone());
            }
        }
        let cuts = break_cuts(&d, &near, Some(&blocks));
        if same_cuts(&cuts, d.extra.get("brk").and_then(|b| b.get("au"))) {
            continue;
        }
        let mut out = d;
        out.extra.insert("brk".into(), with_au(out.extra.get("brk"), &cuts));
        if let Geo::Dim(dd) = &mut out.geo {
            dd.block = None;
        }
        doc.update_in(id, out, space)?;
    }
    Ok(())
}

/// Install the automatic-break pass on `Doc::change`, beside `dimassoc::install` (the engine does both in
/// `Engine::new`, as `dims-ors-cmd.js` does `installDimAssoc(Doc)` when the dimension commands load).
pub fn install() {
    cc_cad::dimassoc::install_auto_breaks(refresh_auto_breaks);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cc_cad::pt;
    use serde_json::{Map, json};

    fn linear() -> Entity {
        let mut m = Map::new();
        m.insert("type".into(), json!("dim"));
        m.insert("layer".into(), json!("0"));
        m.insert("kind".into(), json!("linear"));
        m.insert("id".into(), json!(1));
        m.insert("p1".into(), pt(P2::new(0.0, 0.0)));
        m.insert("p2".into(), pt(P2::new(100.0, 0.0)));
        m.insert("loc".into(), pt(P2::new(0.0, 20.0)));
        m.insert("rot".into(), json!(0.0));
        m.insert("text".into(), json!(""));
        Entity::from_value(&Value::Object(m))
    }
    fn line(id: u64, x1: f64, y1: f64, x2: f64, y2: f64) -> Entity {
        Entity::from_value(&json!({ "id": id, "type": "line", "layer": "0", "x1": x1, "y1": y1, "x2": x2, "y2": y2 }))
    }
    fn angular() -> Entity {
        Entity::from_value(&json!({
            "id": 1, "type": "dim", "layer": "0", "kind": "angular",
            "c": {"x": 0, "y": 0}, "p1": {"x": 100, "y": 0}, "p2": {"x": 0, "y": 100}, "loc": {"x": 70, "y": 70}, "text": ""
        }))
    }

    #[test]
    fn the_gap_is_the_style_height_or_the_records_own() {
        assert!((break_gap(&linear()) - 3.75).abs() < 1e-12);
        let mut scaled = linear();
        if let Geo::Dim(d) = &mut scaled.geo {
            d.st = json!({ "txt": 4, "scale": 2 }).as_object().cloned();
        }
        assert!((break_gap(&scaled) - 12.0).abs() < 1e-12);
        let mut own = linear();
        own.extra.insert("brk".into(), json!({ "gap": 2.0 }));
        assert!((break_gap(&own) - 2.0).abs() < 1e-12);
        // a gap of 0 is not a positive one: the style's height wins
        own.extra.insert("brk".into(), json!({ "gap": 0.0 }));
        assert!((break_gap(&own) - 3.75).abs() < 1e-12);
    }

    #[test]
    fn an_object_crossing_the_dimension_line_makes_a_gap_half_a_width_each_way() {
        let d = linear();
        let cuts = break_cuts(&d, &[line(2, 50.0, -100.0, 50.0, 100.0)], None);
        // the dimension line is part 2 (ext1, ext2, dim): 0.5 ± 3.75/2/100
        assert_eq!(cuts, vec![Cut { part: 2, f0: 0.48125, f1: 0.51875 }]);
        // the gaps land in the record as the reference writes them
        let with = with_breaks(&d, &cuts, true);
        assert_eq!(with.extra.get("brk"), Some(&json!({ "auto": true, "au": [[2, 0.48125, 0.51875]] })));
        // and the geometry loses that piece of the line
        let parts = crate::dims::dim_geometry(&with);
        let lines: Vec<(f64, f64, f64, f64)> =
            parts.iter().filter_map(|q| if let Geo::Line(l) = &q.geo { Some((l.x1, l.y1, l.x2, l.y2)) } else { None }).collect();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let has = |x1: f64, x2: f64| lines.iter().any(|l| near(l.0, x1) && near(l.2, x2) && near(l.1, 20.0) && near(l.3, 20.0));
        assert!(has(0.0, 48.125), "{lines:?}");
        assert!(has(51.875, 100.0), "{lines:?}");
    }

    #[test]
    fn an_arc_is_cut_by_fractions_of_its_sweep() {
        let a = angular();
        // a radial line crossing the dimension arc at 0.4 rad. The text sits on the arc at the default `atxt` 0, so the
        // reference splits the arc round it: the cut is on the first piece, and its fraction is of that piece.
        let obstacle = line(2, 0.0, 0.0, 200.0 * 0.4f64.cos(), 200.0 * 0.4f64.sin());
        let cuts = break_cuts(&a, &[obstacle], None);
        assert_eq!(cuts.len(), 1);
        assert_eq!(cuts[0].part, 0);
        let parts = dim_raw_parts(&a);
        let first = parts.iter().find(|p| cuttable(p)).expect("a cuttable first part");
        let pr = part_prim(first).expect("an arc");
        let at = prim_point(&pr, (cuts[0].f0 + cuts[0].f1) / 2.0);
        assert!((angle_of(P2::new(0.0, 0.0), at) - 0.4).abs() < 1e-6, "the gap is on the crossing at 0.4 rad");
    }

    #[test]
    fn a_manual_break_is_added_and_an_auto_one_replaces_the_automatic_gaps() {
        let d = linear();
        let one = with_breaks(&d, &[Cut { part: 2, f0: 0.2, f1: 0.3 }], false);
        assert_eq!(one.extra.get("brk"), Some(&json!({ "man": [[2, 0.2, 0.3]] })));
        // auto keeps the hand cuts
        let two = with_breaks(&one, &[Cut { part: 2, f0: 0.6, f1: 0.7 }], true);
        assert_eq!(two.extra.get("brk"), Some(&json!({ "auto": true, "au": [[2, 0.6, 0.7]], "man": [[2, 0.2, 0.3]] })));
        // a second auto replaces the automatic gaps only
        let three = with_breaks(&two, &[Cut { part: 2, f0: 0.1, f1: 0.15 }], true);
        assert_eq!(three.extra.get("brk"), Some(&json!({ "auto": true, "au": [[2, 0.1, 0.15]], "man": [[2, 0.2, 0.3]] })));
        // a manual break on an auto dimension leaves it automatic and keeps the gap
        let mut gapped = linear();
        gapped.extra.insert("brk".into(), json!({ "auto": true, "gap": 2.0, "au": [[2, 0.4, 0.5]] }));
        let four = with_breaks(&gapped, &[Cut { part: 2, f0: 0.6, f1: 0.7 }], false);
        assert_eq!(four.extra.get("brk"), Some(&json!({ "auto": true, "gap": 2.0, "au": [[2, 0.4, 0.5]], "man": [[2, 0.6, 0.7]] })));
        // nothing to record: no record, and an imported block is dropped
        let empty = with_breaks(&d, &[], false);
        assert_eq!(empty.extra.get("brk"), None);
        // remove takes the record and the block away
        assert_eq!(without_breaks(&three).extra.get("brk"), None);
        assert_eq!(break_count(&three), 2);
        assert_eq!(break_count(&d), 0);
    }

    #[test]
    fn a_manual_break_lands_on_the_part_nearest_the_first_point() {
        let d = linear();
        let cut = manual_cut(&d, P2::new(23.0, 20.0), P2::new(27.0, 20.0)).expect("a cut");
        assert_eq!(cut, Cut { part: 2, f0: 0.23, f1: 0.27 });
        // two points at the same place make no break
        assert_eq!(manual_cut(&d, P2::new(23.0, 20.0), P2::new(23.0, 20.0)), None);
        // and the record it makes is the reference's
        let one = with_breaks(&d, &[cut], false);
        assert_eq!(one.extra.get("brk"), Some(&json!({ "man": [[2, 0.23, 0.27]] })));
    }

    #[test]
    fn a_hostile_break_record_is_cut_to_what_the_reference_reads() {
        let mut d = linear();
        // part 1, fractions out of order and outside; part -1, part 2.5, a short array and a text entry are refused;
        // two overlapping cuts on part 2 merge
        d.extra.insert(
            "brk".into(),
            json!({
                "au": [[2, 0.6, 0.5], [-1, 0.1, 0.2], [2.5, 0.1, 0.2], [2, 0.1], [2, "a", 0.2], [2, 0.2, 0.3], [2, 0.3, 0.4]],
                "man": ["x", [0, 0.45, 0.55]]
            }),
        );
        assert_eq!(break_count(&d), 9, "the count is the record's, as the reference counts it");
        let parts = crate::dims::dim_geometry(&d);
        let lines: Vec<(f64, f64, f64, f64)> =
            parts.iter().filter_map(|q| if let Geo::Line(l) = &q.geo { Some((l.x1, l.y1, l.x2, l.y2)) } else { None }).collect();
        // ext1 is part 0: a gap from 0.45 to 0.55 of its 20.625 length
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let ext: Vec<&(f64, f64, f64, f64)> = lines.iter().filter(|l| near(l.0, 0.0) && near(l.2, 0.0)).collect();
        assert_eq!(ext.len(), 2, "the first extension line is cut in two: {lines:?}");
        // the dimension line: 0.2–0.4 merged, and 0.5–0.6
        let dim_line: Vec<&(f64, f64, f64, f64)> = lines.iter().filter(|l| near(l.1, 20.0)).collect();
        assert_eq!(dim_line.len(), 3, "two gaps leave three pieces: {lines:?}");
    }

    // ---- 0.14.0 (MW.208): Auto at text. The expected cuts are 0.14.0's `breakCuts` run under node on these same
    // objects (the scenarios of tests/tools/cadcraft-test/browser-dimbreak-text.mjs, which needs a browser, and more).

    fn centred() -> Entity {
        let mut d = linear();
        if let Geo::Dim(x) = &mut d.geo {
            x.loc = Some(P2::new(50.0, 20.0));
        }
        d
    }
    fn text(id: u64, x: f64, y: f64, h: f64, s: &str) -> Entity {
        Entity::from_value(&json!({ "id": id, "type": "text", "layer": "0", "x": x, "y": y, "h": h, "rot": 0, "s": s }))
    }
    fn tag_reference() -> Value {
        json!({ "type": "insert", "layer": "0", "block": "TAG", "x": 60, "y": 29, "sx": -2, "sy": 2,
                "rot": core::f64::consts::FRAC_PI_2, "attrs": { "NO": "B77" } })
    }
    fn tag_blocks() -> Blocks {
        let mut doc = Doc::new();
        doc.load(&json!({
            "layers": [{ "name": "0" }],
            "blocks": [
                { "name": "TAG", "base": { "x": 0, "y": 0 },
                  "entities": [{ "type": "text", "layer": "0", "x": 0, "y": 0, "h": 2, "s": "IN BLOCK" }],
                  "attdefs": [{ "tag": "NO", "prompt": "Number", "def": "A1", "x": 0, "y": -4, "h": 2 }] },
                { "name": "OUTER", "base": { "x": 0, "y": 0 }, "entities": [tag_reference()] }
            ],
            "entities": []
        }));
        doc.blocks.clone()
    }
    fn cut(part: usize, f0: f64, f1: f64) -> Cut {
        Cut { part, f0, f1 }
    }

    #[test]
    fn a_text_across_the_dimension_line_makes_a_gap_as_wide_as_its_box_plus_half_a_break_each_side() {
        let d = centred();
        let note = text(2, 12.0, 19.0, 2.5, "NOTE ACROSS");
        let cuts = break_cuts(&d, core::slice::from_ref(&note), None);
        assert_eq!(cuts, vec![cut(2, 0.10125, 0.392197075)]);
        // the reference's own check: the hole runs from the box's left − half a break to its right + half a break
        let Geo::Text(t) = &note.geo else { panic!("a text") };
        let c = text_corners(t);
        assert!((c[0].x - 12.0).abs() < 1e-12 && (c[1].x - 37.34470752089136).abs() < 1e-9, "{c:?}");
        let half = break_gap(&d) / 2.0;
        assert!((cuts[0].f0 * 100.0 - (c[0].x - half)).abs() < 1e-6 && (cuts[0].f1 * 100.0 - (c[1].x + half)).abs() < 1e-6);
        // the dimension's own gap width is used for the margin
        let mut own = centred();
        own.extra.insert("brk".into(), json!({ "gap": 1 }));
        assert_eq!(break_cuts(&own, core::slice::from_ref(&note), None), vec![cut(2, 0.115, 0.378447075)]);
        // moved off the line: no gap; a text of blanks makes none either
        assert_eq!(break_cuts(&d, &[text(2, 12.0, 34.0, 2.5, "NOTE ACROSS")], None), vec![]);
        assert_eq!(break_cuts(&d, &[text(2, 12.0, 19.0, 2.5, "   ")], None), vec![]);
        // a line that only runs along the edge of a box is not inside it
        assert_eq!(break_cuts(&d, &[text(2, 12.0, 20.0, 2.5, "ON THE LINE")], None), vec![]);
    }

    #[test]
    fn a_turned_paragraph_across_an_extension_line_cuts_it_where_the_box_crosses() {
        let para = Entity::from_value(&json!({
            "id": 2, "type": "text", "layer": "0", "x": -6, "y": 10, "h": 2, "rot": core::f64::consts::FRAC_PI_6, "ww": 14, "s": "TURNED NOTE"
        }));
        assert_eq!(break_cuts(&centred(), &[para], None), vec![cut(0, 0.344974537, 0.825381949)]);
    }

    #[test]
    fn cuts_come_back_in_order_and_those_that_overlap_are_joined() {
        // a line through the text's gap adds nothing; two lines 1 apart (each ± 1.875) are one gap
        let others = [
            text(2, 12.0, 19.0, 2.5, "NOTE ACROSS"),
            line(3, 20.0, 10.0, 20.0, 30.0),
            line(4, 80.0, 10.0, 80.0, 30.0),
            line(5, 81.0, 10.0, 81.0, 30.0),
        ];
        assert_eq!(break_cuts(&centred(), &others, None), vec![cut(2, 0.10125, 0.392197075), cut(2, 0.78125, 0.82875)]);
        assert_eq!(
            merge_cuts(&[cut(2, 0.5, 0.6), cut(0, 0.2, 0.3), cut(2, 0.1, 0.2), cut(2, 0.2, 0.25), cut(1, 0.4, 0.4)]),
            vec![cut(0, 0.2, 0.3), cut(2, 0.1, 0.25), cut(2, 0.5, 0.6)],
            "sorted by line then start; touching gaps join; an empty one is dropped"
        );
    }

    #[test]
    fn the_text_of_a_multileader_and_of_another_dimension_cut_the_line() {
        let leader = Entity::from_value(&json!({
            "id": 2, "type": "mleader", "layer": "0", "pts": [{ "x": 20, "y": 40 }, { "x": 30, "y": 21 }], "dir": 1, "s": "SEE NOTE 4", "h": 2.5
        }));
        assert_eq!(break_cuts(&centred(), &[leader], None), vec![cut(2, 0.31625, 0.558868384)]);
        // the second dimension's line crosses the first one's line (20 ± 1.875) and runs through its text: one gap
        let first = Entity::from_value(&json!({
            "id": 10, "type": "dim", "layer": "0", "kind": "linear", "p1": { "x": 200, "y": 0 }, "p2": { "x": 240, "y": 0 },
            "loc": { "x": 220, "y": 20 }, "rot": 0, "text": ""
        }));
        let second = Entity::from_value(&json!({
            "id": 11, "type": "dim", "layer": "0", "kind": "linear", "p1": { "x": 250, "y": -10 }, "p2": { "x": 250, "y": 50 },
            "loc": { "x": 220, "y": 12 }, "rot": core::f64::consts::FRAC_PI_2, "text": ""
        }));
        let cuts = break_cuts(&second, &[first, second.clone()], None);
        assert_eq!(cuts, vec![cut(2, 0.46875, 0.583333333)]);
        let with = with_breaks(&second, &cuts, true);
        let dim_line: Vec<(f64, f64)> = crate::dims::dim_geometry(&with)
            .iter()
            .filter(|q| role(q) == Some("dim"))
            .filter_map(|q| if let Geo::Line(l) = &q.geo { Some((l.y1, l.y2)) } else { None })
            .collect();
        assert_eq!(dim_line.len(), 2, "{dim_line:?}");
        assert!((dim_line[0].1 - 18.125).abs() < 1e-9 && (dim_line[1].0 - 24.99999998).abs() < 1e-9, "{dim_line:?}");
    }

    #[test]
    fn texts_and_attribute_values_inside_a_block_reference_cut_the_line_turned_scaled_and_mirrored_with_it() {
        let blocks = tag_blocks();
        let mut reference = Entity::from_value(&tag_reference());
        reference.id = Some(2);
        // the block's text stands on x 56..60 and the attribute's value on x 64..68, both across the line at y = 20:
        // one gap each (their outlines alone, 4 apart, would make two gaps each)
        let want = vec![cut(2, 0.54125, 0.61875), cut(2, 0.62125, 0.69875)];
        assert_eq!(break_cuts(&centred(), &[reference], Some(&blocks)), want);
        // the same reference one block deeper
        let outer = Entity::from_value(&json!({ "id": 2, "type": "insert", "layer": "0", "block": "OUTER", "x": 0, "y": 0 }));
        assert_eq!(break_cuts(&centred(), core::slice::from_ref(&outer), Some(&blocks)), want);
        // and with the outer reference moved and squeezed: each reference places the points of the one inside it
        let moved =
            Entity::from_value(&json!({ "id": 2, "type": "insert", "layer": "0", "block": "OUTER", "x": 10, "y": 0, "sx": 0.5, "sy": 1 }));
        assert_eq!(break_cuts(&centred(), &[moved], Some(&blocks)), vec![cut(2, 0.36125, 0.45875)]);
        // a block the drawing does not have shows nothing
        assert_eq!(break_cuts(&centred(), &[outer], None), vec![]);
    }

    #[test]
    fn an_arc_through_a_text_is_cut_by_the_fractions_inside_the_box() {
        let cuts = break_cuts(&angular(), &[text(2, 88.0, 38.0, 5.0, "ARC")], None);
        assert_eq!(cuts, vec![cut(0, 0.498382967, 0.622295971)]);
    }

    /// Blocks that hold themselves end at the reference's depth instead of running the stack out.
    #[test]
    fn a_block_inside_itself_stops_at_the_depth_limit() {
        let mut doc = Doc::new();
        doc.load(&json!({
            "layers": [{ "name": "0" }],
            "blocks": [{ "name": "LOOP", "base": { "x": 0, "y": 0 }, "entities": [
                { "type": "text", "layer": "0", "x": 12, "y": 19, "h": 2.5, "s": "NOTE ACROSS" },
                { "type": "insert", "layer": "0", "block": "LOOP", "x": 0, "y": 0 },
                { "type": "insert", "layer": "0", "block": "LOOP", "x": 0, "y": 0 }
            ] }],
            "entities": []
        }));
        let reference = Entity::from_value(&json!({ "id": 2, "type": "insert", "layer": "0", "block": "LOOP", "x": 0, "y": 0 }));
        let mut boxes = Vec::new();
        text_quads(&reference, Some(&doc.blocks), &mut Vec::new(), 0, &mut boxes);
        // one text per reference on the way down: depths 1, 3, …, 17 are past the limit of 16 for the text itself
        assert_eq!(boxes.len(), 2usize.pow(16) - 1);
    }

    /// The automatic gaps follow an object that moves, in the same change (dims-assoc.js runs `breakCuts` for every
    /// `brk.auto` dimension on every edit); a hand cut and the automatic mark stay, and the gaps go when nothing
    /// crosses any more.
    #[test]
    fn the_automatic_gaps_follow_a_moved_object() {
        use cc_cad::doc::MODEL;
        let mut doc = Doc::new();
        let dim_id = doc.change("t", |d| d.add(linear())).expect("the dimension").id.expect("an id");
        let line_id = doc.change("t", |d| d.add(line(2, 50.0, -100.0, 50.0, 100.0))).expect("the line").id.expect("an id");
        let d = doc.get(dim_id).cloned().expect("the dimension");
        let cuts = break_cuts(&d, &[doc.get(line_id).cloned().expect("the line")], None);
        let one = with_breaks(&d, &cuts, true);
        let both = with_breaks(&one, &[Cut { part: 2, f0: 0.2, f1: 0.3 }], false);
        doc.change("t", |d| d.update(dim_id, both)).expect("stored");
        assert_eq!(
            doc.get(dim_id).and_then(|e| e.extra.get("brk").cloned()),
            Some(json!({ "auto": true, "au": [[2, 0.48125, 0.51875]], "man": [[2, 0.2, 0.3]] }))
        );
        // the obstacle moves to x = 70: the gap moves with it, in the MOVE's own step
        doc.change("MOVE", |d| {
            let mut l = d.get(line_id).cloned().expect("the line");
            if let Geo::Line(x) = &mut l.geo {
                (x.x1, x.x2) = (70.0, 70.0);
            }
            d.update(line_id, l)?;
            refresh_auto_breaks(d, MODEL)
        })
        .expect("the move");
        assert_eq!(
            doc.get(dim_id).and_then(|e| e.extra.get("brk").cloned()),
            Some(json!({ "auto": true, "au": [[2, 0.68125, 0.71875]], "man": [[2, 0.2, 0.3]] }))
        );
        // out of the dimension's extent: no automatic gap, but the automatic mark and the hand cut stay
        doc.change("MOVE", |d| {
            let mut l = d.get(line_id).cloned().expect("the line");
            if let Geo::Line(x) = &mut l.geo {
                (x.x1, x.x2) = (1000.0, 1000.0);
            }
            d.update(line_id, l)?;
            refresh_auto_breaks(d, MODEL)
        })
        .expect("the move");
        assert_eq!(doc.get(dim_id).and_then(|e| e.extra.get("brk").cloned()), Some(json!({ "auto": true, "man": [[2, 0.2, 0.3]] })));
    }
}
