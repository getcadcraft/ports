//! nurbs/heal.js — MW.1187: heal exact faces and wires with a report that says what was fixed. DOM-free; errors are codes.
//! `heal_wires` (pieces closed and turned into loops), `heal_faces` (close and turn edge loops → drop edges under `sliver` →
//! sew within `join` → turn faces against the shell's majority → topology of a closed shell → check again) and `heal_solid` (the
//! same on a solid of a patch set). The input is never changed; a refused repair returns the items as they came. Ported from
//! `modelcraft-v0.17.0/app/nurbs/heal.js`: also its helpers `new_ell` (`newell`), `uv_loops`, `tiny_edges`, `narrow`, `collapse`,
//! `free_edges_of`, `big_size`, `empty_report`.

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::nurbs_brep::{self as br, Brep, Item};
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_doc::Doc;
use crate::nurbs_solid::{self as so, AddFacesOpts, NewFace, Sew, SewFace, SewOpts};
use crate::nurbs_step as st;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar, Trim};

type P3 = [f64; 3];

/// What `readStep` sews with today (`solid.TOL`).
pub const AUTO_JOIN: f64 = 0.05;
/// The largest joining distance: this share of the largest size.
pub const JOIN_SHARE: f64 = 0.01;
/// The refusal codes.
pub const CODES: [&str; 4] = ["half", "invalid", "join", "args"];
const MAX_ITEMS: usize = 100000;

fn dist(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
fn lerp(a: P3, b: P3, k: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

// ------------------------------------------------------------------------------------------------ wires

/// A curve of an outline: a polyline as given, or a NURBS curve (sampled at 33 points, its ends exact).
#[derive(Clone, Debug)]
pub enum Piece {
    Poly(Vec<P3>),
    Curve(Curve),
}

fn points_of(p: &Piece) -> Vec<P3> {
    match p {
        Piece::Poly(v) => v.clone(),
        Piece::Curve(cv) => {
            let (a, b) = c::domain(cv);
            (0..=32).map(|i| c::point(cv, a + (b - a) * i as f64 / 32.0)).collect()
        }
    }
}

/// A gap between two ends that were not joined.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub a: P3,
    pub b: P3,
    pub dist: f64,
}

/// The report of `healWires`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WireReport {
    pub joined: usize,
    pub reversed: usize,
    pub closed: usize,
    pub gaps: Vec<Gap>,
}

/// A closed loop: its points (the closing point left out) and the gap that was closed.
#[derive(Clone, Debug, PartialEq)]
pub struct WireLoop {
    pub points: Vec<P3>,
    pub gap: f64,
}

/// A chain that did not close.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenWire {
    pub points: Vec<P3>,
    pub a: P3,
    pub b: P3,
    pub dist: f64,
}

/// What `healWires` returns (`code` is `Some("args")` for a refused call).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wires {
    pub loops: Vec<WireLoop>,
    pub open: Vec<OpenWire>,
    pub report: WireReport,
    pub code: Option<&'static str>,
}

/// `healWires(curves, {join})`: pieces joined end to end within `join` into closed loops (reversing pieces as needed).
pub fn heal_wires(curves: &[Piece], join: f64) -> Wires {
    let mut report = WireReport::default();
    if curves.len() > MAX_ITEMS || !(join >= 0.0) {
        return Wires { loops: Vec::new(), open: Vec::new(), report, code: Some("args") };
    }
    let mut segs: Vec<Vec<P3>> = Vec::new();
    for cv in curves {
        let p = points_of(cv);
        if p.len() >= 2 && p.iter().all(|q| q.iter().all(|x| x.is_finite())) {
            segs.push(p);
        }
    }
    let mut used = vec![false; segs.len()];
    let mut loops = Vec::new();
    let mut open: Vec<OpenWire> = Vec::new();
    let end = |sg: &Vec<P3>, which: usize| -> P3 { if which == 1 { sg[sg.len() - 1] } else { sg[0] } };
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut chain = segs[i].clone();
        for at_tail in [true, false] {
            loop {
                let tip = if at_tail { chain[chain.len() - 1] } else { chain[0] };
                let mut best: Option<(usize, usize, f64)> = None;
                for (j, sg) in segs.iter().enumerate() {
                    if used[j] {
                        continue;
                    }
                    for which in [0usize, 1] {
                        let d = dist(tip, end(sg, which));
                        if d <= join && best.is_none_or(|b| d < b.2) {
                            best = Some((j, which, d));
                        }
                    }
                }
                let Some((bj, bw, _)) = best else { break };
                used[bj] = true;
                let mut sg = segs[bj].clone();
                let need_reverse = if at_tail { bw == 1 } else { bw == 0 };
                if need_reverse {
                    sg.reverse();
                    report.reversed += 1;
                }
                if at_tail {
                    let mid = lerp(tip, sg[0], 0.5);
                    let n = chain.len();
                    chain[n - 1] = mid;
                    chain.extend_from_slice(&sg[1..]);
                } else {
                    let mid = lerp(tip, sg[sg.len() - 1], 0.5);
                    chain[0] = mid;
                    let mut nc: Vec<P3> = sg[..sg.len() - 1].to_vec();
                    nc.extend_from_slice(&chain);
                    chain = nc;
                }
                report.joined += 1;
            }
        }
        let d = dist(chain[0], chain[chain.len() - 1]);
        if chain.len() >= 3 && d <= join {
            let mid = lerp(chain[0], chain[chain.len() - 1], 0.5);
            chain.pop();
            chain[0] = mid;
            report.joined += 1;
            report.closed += 1;
            loops.push(WireLoop { points: chain, gap: d });
        } else {
            let (a, b) = (chain[0], chain[chain.len() - 1]);
            open.push(OpenWire { points: chain, a, b, dist: d });
        }
    }
    report.gaps = open.iter().map(|o| Gap { a: o.a, b: o.b, dist: o.dist }).collect();
    Wires { loops, open, report, code: None }
}

// ------------------------------------------------------------------------------------------------ helpers

/// `newell(P)`: the (doubled) area vector of a polygon.
pub fn newell(p: &[P3]) -> P3 {
    let mut n = [0.0; 3];
    for i in 0..p.len() {
        let a = p[i];
        let b = p[(i + 1) % p.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// A face given to `heal_faces`: a surface, its trim, an outline of pieces that may not meet (optional), a name and old names.
#[derive(Clone, Debug)]
pub struct HealItem {
    pub surface: Surface,
    pub trim: Option<Trim>,
    pub outline: Option<Vec<Piece>>,
    pub name: Option<String>,
    pub aka: Vec<String>,
}

impl HealItem {
    pub fn new(surface: Surface, trim: Option<Trim>) -> HealItem {
        HealItem { surface, trim, outline: None, name: None, aka: Vec::new() }
    }
    fn exact(&self) -> Item {
        Item { surface: self.surface.clone(), trim: self.trim.clone() }
    }
}

/// `uvLoops(it)`: the outer loop (the whole patch when there is none) and the holes.
pub fn uv_loops(it: &HealItem) -> Vec<Vec<[f64; 2]>> {
    let sf = &it.surface;
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let mut out = vec![match it.trim.as_ref().and_then(|t| t.outer.as_ref()) {
        Some(o) => o.clone(),
        None => vec![[ua, va], [ub, va], [ub, vb], [ua, vb]],
    }];
    if let Some(t) = &it.trim {
        out.extend(t.holes.iter().cloned());
    }
    out
}

/// `tinyEdges(items, sliver)`: edges of every face's bounds shorter than `sliver`, one per place (the two faces of an edge count it once).
pub fn tiny_edges(items: &[HealItem], sliver: f64) -> usize {
    let mut seen: HashSet<String> = HashSet::new();
    if !(sliver > 0.0) {
        return 0;
    }
    let cell = js::max(sliver, 1e-12);
    for it in items {
        for l in uv_loops(it) {
            for i in 0..l.len() {
                let a = l[i];
                let b = l[(i + 1) % l.len()];
                let pa = s::point(&it.surface, a[0], a[1]);
                let pb = s::point(&it.surface, b[0], b[1]);
                let len = dist(pa, pb);
                if len >= sliver || len <= 1e-9 * js::max(1.0, sliver) {
                    continue;
                }
                let m = lerp(pa, pb, 0.5);
                let key: Vec<String> = m.iter().map(|x| js::num_str(js::round(x / cell))).collect();
                seen.insert(key.join(","));
            }
        }
    }
    seen.len()
}

/// `narrow(it, sliver)`: whether a face is narrower than `sliver` (area ÷ half the perimeter, in space).
pub fn narrow(it: &HealItem, sliver: f64) -> bool {
    let l = &uv_loops(it)[0];
    let p: Vec<P3> = l.iter().map(|q| s::point(&it.surface, q[0], q[1])).collect();
    let mut per = 0.0;
    for i in 0..p.len() {
        per += dist(p[i], p[(i + 1) % p.len()]);
    }
    let nw = newell(&p);
    let area = (nw[0] * nw[0] + nw[1] * nw[1] + nw[2] * nw[2]).sqrt() / 2.0;
    !(per > 0.0) || area * 2.0 / per <= sliver
}

/// `collapse(it, sliver)`: consecutive bound points closer than `sliver` in space become one (their middle).
pub fn collapse(it: &HealItem, sliver: f64) -> HealItem {
    let sf = &it.surface;
    let one = |l: &Vec<[f64; 2]>| -> Vec<[f64; 2]> {
        let mut out = l.clone();
        for _ in 0..8 {
            let mut hit = false;
            let mut i = 0;
            while i < out.len() && out.len() > 3 {
                let j = (i + 1) % out.len();
                if dist(s::point(sf, out[i][0], out[i][1]), s::point(sf, out[j][0], out[j][1])) < sliver {
                    let m = [(out[i][0] + out[j][0]) / 2.0, (out[i][1] + out[j][1]) / 2.0];
                    if j == 0 {
                        out[i] = m;
                        out.remove(0);
                    } else {
                        out[i] = m;
                        out.remove(j);
                    }
                    hit = true;
                    break;
                }
                i += 1;
            }
            if !hit {
                break;
            }
        }
        out
    };
    let loops = uv_loops(it);
    let outer = one(&loops[0]);
    let holes: Vec<Vec<[f64; 2]>> = loops[1..].iter().map(one).collect();
    HealItem { trim: Some(Trim { outer: Some(outer), holes }), ..it.clone() }
}

/// A free edge of a sewn mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct FreeEdge {
    pub a: P3,
    pub b: P3,
}

/// `freeEdgesOf(sw)`: the edges that only one triangle has.
pub fn free_edges_of(sw: &Sew) -> Vec<FreeEdge> {
    let mut order: Vec<(u32, u32)> = Vec::new();
    let mut cnt: HashMap<(u32, u32), (usize, u32, u32)> = HashMap::new();
    for tt in 0..sw.triangles {
        for k in 0..3 {
            let a = sw.tris[tt * 3 + k];
            let b = sw.tris[tt * 3 + (k + 1) % 3];
            let key = (a.min(b), a.max(b));
            match cnt.get_mut(&key) {
                Some(e) => e.0 += 1,
                None => {
                    cnt.insert(key, (1, a, b));
                    order.push(key);
                }
            }
        }
    }
    let pt = |i: u32| -> P3 {
        let i = i as usize;
        [sw.positions[i * 3], sw.positions[i * 3 + 1], sw.positions[i * 3 + 2]]
    };
    order.iter().filter_map(|k| cnt.get(k)).filter(|e| e.0 == 1).map(|e| FreeEdge { a: pt(e.1), b: pt(e.2) }).collect()
}

/// `bigSize(items)`: the largest surface size.
pub fn big_size(items: &[HealItem]) -> f64 {
    items.iter().fold(1e-9, |m, it| js::max(m, s::size(&it.surface)))
}

// ------------------------------------------------------------------------------------------------ faces

/// The report of `healFaces` (the JS `emptyReport()` and what the steps add).
#[derive(Clone, Debug, PartialEq)]
pub struct HealReport {
    pub loops_closed: usize,
    pub loops_turned: usize,
    pub faces_turned: usize,
    pub shells_turned: usize,
    pub small_edges: usize,
    pub faces_dropped: usize,
    pub sewn: usize,
    pub shells_closed: usize,
    pub free_before: usize,
    pub free_after: usize,
    pub valid_before: bool,
    pub valid_after: bool,
    pub volume_before: Option<f64>,
    pub volume_after: Option<f64>,
    pub join_dist: f64,
    pub method: Option<&'static str>,
    pub free_edges: Vec<FreeEdge>,
    /// `why` (the code of a refused sew, or `orientation`).
    pub why: Option<String>,
    /// `limit` of a refused joining distance.
    pub limit: Option<f64>,
    /// `openLoops` (set only when an outline did not close).
    pub open_loops: Option<usize>,
    /// `gaps` (set only when an outline did not close).
    pub gaps: Option<Vec<Gap>>,
}

/// `emptyReport()`.
pub fn empty_report() -> HealReport {
    HealReport {
        loops_closed: 0,
        loops_turned: 0,
        faces_turned: 0,
        shells_turned: 0,
        small_edges: 0,
        faces_dropped: 0,
        sewn: 0,
        shells_closed: 0,
        free_before: 0,
        free_after: 0,
        valid_before: false,
        valid_after: false,
        volume_before: None,
        volume_after: None,
        join_dist: 0.0,
        method: None,
        free_edges: Vec::new(),
        why: None,
        limit: None,
        open_loops: None,
        gaps: None,
    }
}

/// The options of `healFaces`.
#[derive(Clone, Debug)]
pub struct HealOpts<'a> {
    pub join: Option<f64>,
    pub sliver: f64,
    pub flip: bool,
    pub close_loops: bool,
    pub tol: Option<f64>,
    pub brep: Option<&'a Brep>,
}

impl Default for HealOpts<'_> {
    fn default() -> Self {
        HealOpts { join: None, sliver: 0.0, flip: true, close_loops: true, tol: None, brep: None }
    }
}

/// What `healFaces` returns: `ok` (or the refusal `code`), the items, the topology of a closed result, the report.
#[derive(Clone, Debug)]
pub struct Healed {
    pub ok: bool,
    pub code: Option<&'static str>,
    pub items: Vec<HealItem>,
    /// True where the JS hands back the very array it was given (`r.items === its`).
    pub items_same: bool,
    pub brep: Option<Brep>,
    pub closed: bool,
    pub method: Option<&'static str>,
    pub report: HealReport,
}

fn refuse(code: &'static str, items: &[HealItem], report: HealReport) -> Healed {
    Healed { ok: false, code: Some(code), items: items.to_vec(), items_same: true, brep: None, closed: false, method: None, report }
}

fn sew_faces(items: &[HealItem]) -> Vec<SewFace> {
    items.iter().enumerate().map(|(k, it)| SewFace { item: it.exact(), id: format!("f{k}"), open_at: None }).collect()
}

fn method_of(b: &Brep) -> &'static str {
    if br::not_analytic(b).is_some() { "surface" } else { "exact" }
}

/// `healFaces(items, opts)`.
pub fn heal_faces(items: &[HealItem], o: &HealOpts) -> Healed {
    let mut rep = empty_report();
    let tol = o.tol.unwrap_or(so::TOL);
    let join = o.join;
    let sliver = o.sliver;
    if items.is_empty() || items.len() > MAX_ITEMS || !(sliver >= 0.0) || join.is_some_and(|j| !(j >= 0.0)) {
        return refuse("args", items, rep);
    }
    let input = items;
    let size = big_size(items);
    let limit = size * JOIN_SHARE;
    let jd = join.unwrap_or_else(|| js::min(AUTO_JOIN, limit));
    rep.join_dist = jd;
    if jd > limit * (1.0 + 1e-9) {
        rep.limit = Some(limit);
        return refuse("join", input, rep);
    }
    let tiny = js::max(1e-9, 1e-7 * size);
    let has_outline = input.iter().any(|it| it.outline.is_some());
    if let Some(b) = o.brep
        && !has_outline
        && b.faces.len() == input.len()
        && br::check(b).ok
    {
        let vol = br::measure(b).ok().map(|m| m.volume).filter(|v| v.is_finite());
        let m = method_of(b);
        rep.free_before = 0;
        rep.free_after = 0;
        rep.valid_before = true;
        rep.valid_after = true;
        rep.volume_before = vol;
        rep.volume_after = vol;
        rep.method = Some(m);
        return Healed {
            ok: true,
            code: None,
            items: input.to_vec(),
            items_same: true,
            brep: Some(b.clone()),
            closed: true,
            method: Some(m),
            report: rep,
        };
    }
    let before = match so::sew(&sew_faces(input), &SewOpts { tol, weld: Some(tiny), gap: Some(tiny), brep: None }) {
        Ok(b) => b,
        Err(e) => {
            rep.why = Some(e.code.to_string());
            return refuse("invalid", input, rep);
        }
    };
    rep.free_before = before.open_edges + before.non_manifold;
    rep.volume_before = if before.closed { Some(before.volume) } else { None };
    let turned_before = before.flipped.iter().filter(|x| **x).count();
    rep.valid_before = before.closed && turned_before == 0 && !has_outline;
    let small_before = tiny_edges(input, sliver);

    // 1. edge loops of faces given by their outline pieces
    let mut work: Vec<HealItem> = input.to_vec();
    if o.close_loops {
        work = work
            .into_iter()
            .map(|it| {
                let Some(outline) = it.outline.clone() else { return it };
                let w = heal_wires(&outline, js::max(jd, tiny));
                if w.loops.is_empty() {
                    rep.open_loops = Some(rep.open_loops.unwrap_or(0) + w.open.len());
                    let mut g = rep.gaps.take().unwrap_or_default();
                    g.extend(w.report.gaps.iter().cloned());
                    rep.gaps = Some(g);
                    return HealItem { outline: None, ..it };
                }
                let mut pts = w.loops[0].points.clone();
                if w.loops[0].gap > tiny {
                    rep.loops_closed += 1;
                }
                let sf = &it.surface;
                let (ua, ub) = s::domain_u(sf);
                let (va, vb) = s::domain_v(sf);
                let nrm = s::normal(sf, (ua + ub) / 2.0, (va + vb) / 2.0);
                let nw = newell(&pts);
                if nw[0] * nrm[0] + nw[1] * nrm[1] + nw[2] * nrm[2] < 0.0 {
                    pts.reverse();
                    rep.loops_turned += 1;
                }
                let uv: Vec<[f64; 2]> = pts
                    .iter()
                    .map(|p| {
                        let cp = s::closest_point(sf, *p, None);
                        [cp.0, cp.1]
                    })
                    .collect();
                match t::add_loop(sf, None, &uv, false) {
                    Ok(trim) => HealItem { outline: None, trim: Some(trim), ..it },
                    Err(_) => HealItem { outline: None, ..it },
                }
            })
            .collect();
    }
    // 2. tiny edges and slivers
    if sliver > 0.0 {
        work = work.iter().map(|it| collapse(it, sliver)).filter(|it| !narrow(it, sliver)).collect();
        rep.faces_dropped = input.len() - work.len();
        rep.small_edges = small_before.saturating_sub(tiny_edges(&work, sliver));
    }
    // 3. sew within the joining distance
    let tol_s = js::max(tol, 4.0 * jd);
    let wj = if jd > 0.0 { jd } else { tiny };
    let sw = match so::sew(&sew_faces(&work), &SewOpts { tol: tol_s, weld: Some(wj), gap: Some(wj), brep: None }) {
        Ok(x) => x,
        Err(e) => {
            rep.why = Some(e.code.to_string());
            return refuse("invalid", input, rep);
        }
    };
    rep.free_after = sw.open_edges + sw.non_manifold + usize::from(!sw.orientable);
    if sw.closed {
        let flipped = sw.flipped.iter().filter(|x| **x).count();
        let nf = sw.flipped.len();
        if flipped * 2 > nf {
            rep.shells_turned = 1;
            rep.faces_turned = nf - flipped;
        } else {
            rep.faces_turned = flipped;
        }
    }
    rep.sewn = rep.free_before.saturating_sub(rep.free_after);
    rep.free_edges = if sw.closed { Vec::new() } else { free_edges_of(&sw) };
    if !o.flip && (rep.faces_turned > 0 || rep.shells_turned > 0) {
        rep.faces_turned = 0;
        rep.shells_turned = 0;
        rep.free_after = rep.free_before;
        rep.why = Some("orientation".into());
        return Healed {
            ok: true,
            code: None,
            items: input.to_vec(),
            items_same: true,
            brep: None,
            closed: false,
            method: None,
            report: rep,
        };
    }
    if !sw.closed {
        rep.valid_after = false;
        rep.volume_after = None;
        if rep.free_after > rep.free_before && before.closed {
            return refuse("invalid", input, rep);
        }
        return Healed { ok: true, code: None, items: work, items_same: false, brep: None, closed: false, method: None, report: rep };
    }
    rep.volume_after = Some(sw.volume);
    if !(sw.volume > 0.0) {
        return refuse("invalid", input, rep);
    }
    if let Some(vb) = rep.volume_before
        && sw.volume < vb / 2.0
    {
        return refuse("half", input, rep);
    }
    if !before.closed {
        rep.shells_closed = 1;
    }
    // 4. topology of the closed shell
    let same = rep.valid_before && sliver == 0.0 && work.len() == input.len();
    if same
        && let Some(b) = o.brep
        && br::check(b).ok
    {
        rep.valid_after = true;
        return Healed {
            ok: true,
            code: None,
            items: input.to_vec(),
            items_same: true,
            brep: Some(b.clone()),
            closed: true,
            method: Some(method_of(b)),
            report: rep,
        };
    }
    let work_items: Vec<Item> = work.iter().map(|w| w.exact()).collect();
    let sh = st::shell_of(&work_items, tol_s).ok();
    let mut r = None;
    if let Some(sh) = &sh {
        let sz = big_size(&work);
        r = br::from_shell(&sh.shell, 1e-9 * sz, js::max(tol_s, 1e-6 * sz));
    }
    let Some(r) = r.filter(|r| br::check(&r.brep).ok) else { return refuse("invalid", input, rep) };
    rep.valid_after = true;
    let mut b = br::with_sig(&r.brep, &work_items);
    b.tol = Some(tol_s);
    let method = if r.fitted > 0 || br::not_analytic(&r.brep).is_some() { "surface" } else { "exact" };
    rep.method = Some(method);
    Healed { ok: true, code: None, items: work, items_same: false, brep: Some(b), closed: true, method: Some(method), report: rep }
}

// ------------------------------------------------------------------------------------------------ a solid of a patch set

/// What `healSolid` returns: the `healFaces` result, the document and the solid id (new ones when the solid was rebuilt).
#[derive(Clone, Debug)]
pub struct HealedSolid {
    pub healed: Healed,
    pub doc: Doc,
    pub id: String,
    /// `changed` (`None` for a refused repair, as the JS leaves the key out).
    pub changed: Option<bool>,
}

/// `healSolid(doc, id, opts)`: `heal_faces` on a solid's faces; a closed result is a new solid (new face ids) in the doc, the old
/// solid and faces gone. `Err` is the JS throw (`nurbs.err.no_solid`, or what the document edit refuses).
pub fn heal_solid(doc: &Doc, id: &str, o: &HealOpts) -> Result<HealedSolid, Fail> {
    let b = so::solid(doc, id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", FailVar::Text(id.to_string()))]))?;
    let its: Vec<HealItem> = so::faces_of(doc, id)?
        .iter()
        .filter_map(|it| {
            it.surface().map(|sf| HealItem {
                surface: sf.clone(),
                trim: it.trim.clone(),
                outline: None,
                name: Some(it.name.clone()),
                aka: it.aka.clone(),
            })
        })
        .collect();
    let opts = HealOpts { brep: so::topology_of(doc, id), ..o.clone() };
    let r = heal_faces(&its, &opts);
    if !r.ok {
        return Ok(HealedSolid { healed: r, doc: doc.clone(), id: id.to_string(), changed: None });
    }
    let rp = &r.report;
    let same = r.items_same
        || (rp.faces_turned == 0
            && rp.shells_turned == 0
            && rp.sewn == 0
            && rp.small_edges == 0
            && rp.faces_dropped == 0
            && rp.loops_closed == 0
            && rp.loops_turned == 0
            && rp.valid_before);
    if same || !r.closed {
        return Ok(HealedSolid { healed: r, doc: doc.clone(), id: id.to_string(), changed: Some(false) });
    }
    let j = js::max(rp.join_dist, 1e-9);
    let tol_s = js::max(js::or(o.tol.unwrap_or(f64::NAN), so::TOL), 4.0 * j);
    let d0 = so::remove_solid(doc, id, true)?;
    let list: Vec<NewFace> = r
        .items
        .iter()
        .map(|it| NewFace { surface: it.surface.clone(), trim: it.trim.clone(), name: it.name.clone(), aka: it.aka.clone() })
        .collect();
    let (nd, nid, _) =
        so::add_faces(&d0, &list, &b.name, tol_s, &AddFacesOpts { topology: true, weld: Some(j), gap: Some(j), ..Default::default() })?;
    Ok(HealedSolid { healed: r, doc: nd, id: nid, changed: Some(true) })
}
