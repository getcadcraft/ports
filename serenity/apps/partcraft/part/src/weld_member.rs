//! weldment.js (0.17.0) `memberTools`, `memberFaces` and the cut list: the Structural member feature's solids on the mesh kernel.
//!
//! `member_tools(f, ctx, lib)` lays the members out (nodes, corners, tees), cuts each end (mitre, butt, cope, face), builds
//! the raw members and the plane cuts, fits copes against the members they meet, then asks `slot_frame` (slotted profile) and
//! `joint_plate` (MW.1743) for their solids; caps, end plates and gussets are tools of their own. The JS call order is kept
//! one for one, each `T(...)` as a `ctx.t(...)`. Its answer is `{ tools, count, info }`; the drive-face candidates the JS
//! stores in `ctx.candidates` come back as `candidates` (a list of `{ ref, frame, span }`).
//!
//! `lib` stands in for the JS `lib`: the sketch frames, the sketch features, the planar-face lookup. The CSV of the cut list
//! (`cut_list`, `cut_list_csv`) works on the answer's `info`.

use crate::i18n::{F, t};
use crate::joint_plate;
use crate::js;
use crate::jv;
use crate::kernel::{Ctx, FR, H, Tool, cs_extrude, xf};
use crate::sketch;
use crate::slot_frame;
use crate::slotted::SLOT_FAMILY;
use crate::vec::{self as v, Frame, V3};
use crate::weld_corner_words::cw;
use crate::weld_sections as sec;
use crate::weldment::{self as w, MemberSection, OWN_FAMILY, Profile};
use cc_manifold::{CrossSection, FillRule, JoinType, Manifold};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// What happens at one end of a member (`m.ends[e]`).
#[derive(Clone, Debug, Default)]
pub struct End {
    /// 'free' | 'miter' | 'butt' | 'cope' | 'face'
    pub kind: String,
    /// How far the raw member runs past the node (`end.ext || 0`).
    pub ext: f64,
    /// A plane to keep behind: `(n, off)`.
    pub plane: Option<(V3, f64)>,
    /// The cut direction (`end.cut`).
    pub cut: Option<V3>,
    pub tee: bool,
    pub gap: f64,
    pub plated: bool,
    /// The members (positions in `mem`) a cope fits against.
    pub against: Vec<usize>,
    pub clear: f64,
    pub away: Option<V3>,
}
impl End {
    fn free() -> End {
        End { kind: "free".into(), ..End::default() }
    }
}

/// One member of the frame: the JS `mem` entry.
#[derive(Clone)]
pub struct Mem {
    /// The line's index in `f.segs`.
    pub i: usize,
    pub a: V3,
    pub b: V3,
    pub l: f64,
    pub d: V3,
    /// An end bound to a planar face: `(n, o)`.
    pub face_ends: [Option<(V3, V3)>; 2],
    pub seg_sketch: String,
    pub seg_line: String,
    pub u: V3,
    pub v: V3,
    pub ends: [End; 2],
    pub solid: Option<H>,
    pub env: Option<H>,
    /// `m.tapped`: set by a slotted frame's end fasteners.
    pub tapped: Option<[bool; 2]>,
    /// `m.cross`: positions along the member of the cross holes.
    pub cross: Vec<f64>,
    pub lo: f64,
    pub piece: f64,
}
impl Mem {
    pub fn seg_name(&self) -> String {
        format!("{}:{}", self.seg_sketch, self.seg_line)
    }
}

/// A square butt joint of slotted profile (`nd.butts[k]`).
#[derive(Clone, Debug)]
pub struct Butt {
    pub a: usize,
    pub b: usize,
    pub e_b: usize,
    pub d_in: V3,
    pub d_out: V3,
    pub reach_a: f64,
    pub reach_b: f64,
}

/// A point where line ends meet (`nodes[k]`).
#[derive(Clone, Debug)]
pub struct Node {
    pub p: V3,
    /// `(member position, end)`
    pub ends: Vec<(usize, usize)>,
    pub through: Option<usize>,
    pub butts: Vec<Butt>,
    pub gusset: Option<(V3, V3)>,
}

/// The pieces of the page the builder reads (`lib` of the JS).
pub struct Lib<'a> {
    /// `lib.frames.get(sketchId)`
    pub frame: &'a dyn Fn(&str) -> Option<Frame>,
    /// `lib.sketchOf(sketchId)`: the sketch feature (`name`, `sketch`).
    pub sketch_of: &'a dyn Fn(&str) -> Option<Value>,
    /// `lib.planeOf(ref)`: a planar face `(n, o)`; `None` as a function answers "gone", a missing function (`None`) the same.
    pub plane_of: Option<&'a dyn Fn(&Value) -> Option<(V3, V3)>>,
}

/// What `memberTools` answers.
pub struct MemberOut {
    pub tools: Vec<Tool>,
    pub count: usize,
    pub info: Value,
    /// The slotted frame's drive faces for `ctx.candidates.set(f.id, …)`: `[{ ref: { face: 'side', entity }, frame, span }]`.
    pub candidates: Option<Value>,
}

pub const DRIVE_GAP: f64 = 0.5;
pub const MAX_PANELS: usize = 200;

fn v3j(p: V3) -> Value {
    jv::pt3(p)
}
fn n(x: f64) -> Value {
    jv::num(x)
}
/// `f.x ?? undefined` as a number (a number or nothing).
fn opt_num(x: Option<&Value>) -> Option<f64> {
    match x {
        Some(Value::Number(k)) => k.as_f64(),
        _ => None,
    }
}
fn fnum(f: &Value, k: &str) -> f64 {
    jv::as_num(f.get(k)).unwrap_or(f64::NAN)
}
/// `f[k] || d` for a number-or-string field.
fn s_or(f: &Value, k: &str, d: &str) -> String {
    match f.get(k) {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => d.to_string(),
    }
}
fn r1(x: f64) -> f64 {
    js::round(x * 10.0) / 10.0
}
fn r2(x: f64) -> f64 {
    js::round(x * 100.0) / 100.0
}
fn r3(x: f64) -> f64 {
    js::round(x * 1000.0) / 1000.0
}
fn deg(x: f64) -> f64 {
    x * 180.0 / std::f64::consts::PI
}
fn acos_clamped(c: f64) -> f64 {
    js::acos(js::max(-1.0, js::min(1.0, c)))
}
fn plane_surf(name: &str, nn: V3, o: V3) -> Value {
    json!({"name": name, "type": "plane", "n": v3j(v::norm(nn)), "o": v3j(o)})
}
fn cylinder_surf(name: &str, o: V3, d: V3, r: f64) -> Value {
    json!({"name": name, "type": "cylinder", "axis": {"o": v3j(o), "d": v3j(v::norm(d))}, "r": n(r)})
}
fn max_of(xs: impl IntoIterator<Item = f64>) -> f64 {
    js::max_of(xs)
}
fn min_of(xs: impl IntoIterator<Item = f64>) -> f64 {
    js::min_of(xs)
}
fn polys_cs(loops: &[Vec<[f64; 2]>], rule: FillRule) -> CrossSection {
    CrossSection::new(loops, rule)
}

/// The section's loops of a member's section, with the anchor at (0, 0) (`profileLoops(p, anchor, solid)`).
pub fn profile_loops(p: &MemberSection, anchor: &str, solid: bool) -> Profile {
    let loops: Vec<Vec<[f64; 2]>> = match p {
        MemberSection::Slot(r) => crate::slotted::slot_outline(r, 4.0, solid),
        MemberSection::Own { loops, .. } => loops.clone(),
        MemberSection::Steel(s) => sec::outline(s, 4),
    };
    w::profile_loops_from(&loops, anchor)
}

fn member_frame_of(d: V3, rotate: f64) -> (V3, V3) {
    w::member_frame(d, rotate)
}

/// The settings in force at a corner or a T: its own over the frame's.
struct Settings {
    own: Value,
    refused: Option<&'static str>,
    kind: String,
    gap: f64,
    clear: f64,
}

fn settings_of(f: &Value, key: &str, tee: bool) -> Settings {
    let own = f.get("corners").and_then(|c| c.get(key)).filter(|c| jv::truthy(Some(c))).cloned().unwrap_or_else(|| json!({}));
    let own_type = own.get("type").and_then(Value::as_str).map(str::to_string);
    let refused = if tee && own_type.as_deref() == Some("miter") { Some("miter") } else { None };
    let kind = if refused.is_some() {
        "cope".to_string()
    } else if let Some(ty) = own_type {
        ty
    } else if tee {
        "cope".to_string()
    } else {
        s_or(f, "corner", "miter")
    };
    let gap = opt_num(own.get("gap")).or_else(|| opt_num(f.get("gap"))).unwrap_or(0.0);
    let clear = opt_num(own.get("clear")).or_else(|| opt_num(f.get("clear"))).unwrap_or(0.0);
    Settings { own, refused, kind, gap, clear }
}

fn extent_of(prof: &Profile, m: &Mem, dir: V3) -> f64 {
    max_of(prof.loops[0].iter().map(|&[u, vv]| v::dot(v::add(v::mul(m.u, u), v::mul(m.v, vv)), dir).abs()))
}

fn dir_toward(m: &Mem, e: usize) -> V3 {
    // `e === 1 ? m.d : -m.d`: the direction toward the node at end e
    if e == 1 { m.d } else { v::mul(m.d, -1.0) }
}
fn dir_away(m: &Mem, e: usize) -> V3 {
    // `e === 0 ? m.d : -m.d`
    if e == 0 { m.d } else { v::mul(m.d, -1.0) }
}

/// Build the members. Each member is one tool; caps and gussets are tools of their own.
pub fn member_tools(f: &Value, ctx: &mut Ctx, lib: &Lib) -> FR<MemberOut> {
    let segs: Vec<Value> = jv::arr(f.get("segs")).to_vec();
    if segs.is_empty() {
        return Err(t("weld.err.no_lines", &[]));
    }
    let p = w::section_of(f).ok_or_else(|| t("weld.err.section", &[("section", F::S(js::str_of(f.get("section"))))]))?;
    let slotted = p.family() == SLOT_FAMILY;
    let anchor = s_or(f, "anchor", "c");
    let solid_flag = jv::truthy(f.get("solid"));
    let prof = profile_loops(&p, &anchor, solid_flag);
    let fid = js::str_of(f.get("id"));
    // the lines in the world
    let named: HashSet<String> = if slotted {
        HashSet::new()
    } else {
        f.get("corners")
            .and_then(Value::as_object)
            .map(|o| o.keys().flat_map(|k| k.split('|').map(str::to_string).collect::<Vec<_>>()).collect())
            .unwrap_or_default()
    };
    let mut gone_segs: Vec<usize> = Vec::new();
    let mut mem: Vec<Mem> = Vec::new();
    let rotate = jv::as_num(f.get("rotate")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
    for (i, s) in segs.iter().enumerate() {
        let sk_id = js::str_of(s.get("sketch"));
        let line_id = js::str_of(s.get("line"));
        let frame = (lib.frame)(&sk_id);
        let sf = (lib.sketch_of)(&sk_id);
        let (Some(frame), Some(sf)) = (frame, sf) else { return Err(t("weld.err.sketch_not_built", &[])) };
        let sk = sf.get("sketch").cloned().unwrap_or(Value::Null);
        let ent = sketch::by_id(&sk, &line_id);
        let is_line = ent.as_ref().is_some_and(|e| e.ty() == "line");
        let seg_name = format!("{sk_id}:{line_id}");
        if !is_line && named.contains(&seg_name) {
            gone_segs.push(i);
            continue;
        }
        let name = js::str_of(sf.get("name"));
        let Some(ent) = ent.filter(|_| is_line) else { return Err(t("weld.err.line_gone", &[("sketch", F::S(name))])) };
        let p1 = sketch::pxy(&sk, ent.str("p1"));
        let p2 = sketch::pxy(&sk, ent.str("p2"));
        let mut a = v::to_world(&frame, p1[0], p1[1]);
        let mut b = v::to_world(&frame, p2[0], p2[1]);
        // an end bound to a planar face: the line's end moves to where the line meets that face
        let d0 = v::norm(v::sub(b, a));
        let mut face_ends: [Option<(V3, V3)>; 2] = [None, None];
        for e in 0..2usize {
            let r = if e == 1 { s.get("f1") } else { s.get("f0") };
            let Some(r) = r.filter(|r| jv::truthy(Some(r))) else { continue };
            let fr = lib.plane_of.and_then(|pf| pf(r));
            let Some((fnn, fo)) = fr else { return Err(t("weld.err.face_gone", &[("sketch", F::S(name))])) };
            let nd = v::dot(d0, fnn);
            if nd.abs() < 1e-6 {
                return Err(t("weld.err.face_parallel", &[("sketch", F::S(name))]));
            }
            let hit = v::add(a, v::mul(d0, v::dot(v::sub(fo, a), fnn) / nd));
            if e == 1 {
                b = hit;
            } else {
                a = hit;
            }
            face_ends[e] = Some((fnn, fo));
        }
        let l = v::len(v::sub(b, a));
        if !(l > 1e-6) {
            return Err(t("weld.err.zero_line", &[("sketch", F::S(name))]));
        }
        let d = v::mul(v::sub(b, a), 1.0 / l);
        let (u, vv) = member_frame_of(d, rotate);
        mem.push(Mem {
            i,
            a,
            b,
            l,
            d,
            face_ends,
            seg_sketch: sk_id,
            seg_line: line_id,
            u,
            v: vv,
            ends: [End::free(), End::free()],
            solid: None,
            env: None,
            tapped: None,
            cross: Vec::new(),
            lo: 0.0,
            piece: 0.0,
        });
    }
    if mem.is_empty() {
        return Err(t("weld.err.no_lines", &[]));
    }
    let mut size = 0.0f64;
    for m in &mem {
        size = js::max(js::max(js::max(size, v::len(m.a)), v::len(m.b)), m.l);
    }
    let tol = 1e-6 * js::max(1.0, size);
    // nodes: line ends that meet (within tol)
    let mut nodes: Vec<Node> = Vec::new();
    for (mi, m) in mem.iter().enumerate() {
        for e in 0..2usize {
            let pp = if e == 1 { m.b } else { m.a };
            let at = nodes.iter().position(|nd| v::len(v::sub(nd.p, pp)) <= tol);
            let k = match at {
                Some(k) => k,
                None => {
                    nodes.push(Node { p: pp, ends: Vec::new(), through: None, butts: Vec::new(), gusset: None });
                    nodes.len() - 1
                }
            };
            nodes[k].ends.push((mi, e));
        }
    }
    // a line end on another line's middle: a T
    for nd in nodes.iter_mut() {
        if nd.ends.len() != 1 {
            continue;
        }
        let (mi, _) = nd.ends[0];
        for (oi, o) in mem.iter().enumerate() {
            if oi == mi {
                continue;
            }
            let s = v::dot(v::sub(nd.p, o.a), o.d);
            if s <= tol || s >= o.l - tol {
                continue;
            }
            if v::len(v::sub(v::add(o.a, v::mul(o.d, s)), nd.p)) <= tol {
                nd.through = Some(oi);
                break;
            }
        }
    }
    let rr = prof.r;
    let ext_for = |cos_a: f64| -> f64 {
        let half = acos_clamped(cos_a) / 2.0;
        js::min(50.0 * rr, rr / js::max(js::tan(half), 0.02)) + rr
    };
    let f_corner = s_or(f, "corner", "miter");
    let slot_butt = slotted && f_corner == "butt";
    let mut corners: Vec<Value> = Vec::new();
    let mut used_keys: HashSet<String> = HashSet::new();
    let gussets_on = f.get("gussets").is_some_and(|g| jv::truthy(Some(g)));
    let gussets_size = f.get("gussets").map(|g| fnum(g, "size")).unwrap_or(f64::NAN);

    macro_rules! too_long {
        ($gap:expr, $x:expr, $y:expr) => {
            if $gap > 0.0 && $gap >= js::min($x.l, $y.l) {
                return Err(cw(
                    "mw1727.err.gap_long",
                    &[
                        ("gap", F::N($gap)),
                        ("a", F::N(($x.i + 1) as f64)),
                        ("b", F::N(($y.i + 1) as f64)),
                        ("len", F::N(js::round(js::min($x.l, $y.l) * 10.0) / 10.0)),
                    ],
                ));
            }
        };
    }
    let interior = |a: V3, b: V3| -> f64 { js::round(deg(acos_clamped(v::dot(a, b))) * 100.0) / 100.0 };

    for ni in 0..nodes.len() {
        let nd = nodes[ni].clone();
        if slot_butt && (nd.through.is_some() || nd.ends.len() >= 2) {
            // the through member T and the others
            let (tm, te, others): (usize, i64, Vec<(usize, usize)>) = if let Some(th) = nd.through {
                (th, -1, nd.ends.clone())
            } else {
                let key = slot_frame::node_key(nd.p);
                let pick = f.get("runs").and_then(|r| r.get(key.as_str())).and_then(Value::as_f64);
                let mut ti: Option<usize> = pick.and_then(|pk| nd.ends.iter().position(|x| mem[x.0].i as f64 == pk));
                if ti.is_none() {
                    let mut best = -1.0f64;
                    let mut k0 = 0usize;
                    for (k, x) in nd.ends.iter().enumerate() {
                        let up = mem[x.0].d[1].abs();
                        if up > best + 1e-9 {
                            best = up;
                            k0 = k;
                        }
                    }
                    ti = Some(k0);
                }
                let ti = ti.unwrap_or(0);
                let tt = nd.ends[ti];
                let rest: Vec<(usize, usize)> = nd.ends.iter().enumerate().filter(|(k, _)| *k != ti).map(|(_, x)| *x).collect();
                (tt.0, tt.1 as i64, rest)
            };
            let dt = {
                let m = &mem[tm];
                if te == 1 {
                    m.d
                } else if te == 0 {
                    v::mul(m.d, -1.0)
                } else {
                    m.d
                }
            };
            let mut reach = 0.0f64;
            for o in &others {
                reach = js::max(reach, extent_of(&prof, &mem[o.0], dt));
            }
            if te >= 0 {
                let m = &mut mem[tm];
                m.ends[te as usize] = End {
                    kind: "butt".into(),
                    ext: reach + rr,
                    plane: Some((v::mul(dt, -1.0), -v::dot(dt, nd.p) - reach)),
                    cut: Some(dt),
                    ..End::default()
                };
            }
            let mut butts = Vec::new();
            for o in &others {
                let d_out = dir_away(&mem[o.0], o.1);
                if v::dot(d_out, mem[tm].d).abs() > 1.0 - 1e-9 {
                    return Err(t("weld.err.fold_back", &[]));
                }
                let reach_a = extent_of(&prof, &mem[tm], d_out);
                let reach_b = extent_of(&prof, &mem[o.0], dt);
                mem[o.0].ends[o.1] = End {
                    kind: "butt".into(),
                    ext: 0.0,
                    plane: Some((d_out, v::dot(d_out, nd.p) + reach_a)),
                    cut: Some(d_out),
                    ..End::default()
                };
                butts.push(Butt { a: tm, b: o.0, e_b: o.1, d_in: dt, d_out, reach_a, reach_b });
            }
            nodes[ni].butts = butts;
            continue;
        }
        if let Some(oi) = nd.through {
            let (mi, e) = nd.ends[0];
            let away = dir_away(&mem[mi], e);
            let seg_m = mem[mi].seg_name();
            let seg_o = mem[oi].seg_name();
            let key = w::corner_key_names(&seg_m, &seg_o);
            let s = if slotted {
                Settings { own: json!({}), refused: None, kind: "cope".into(), gap: 0.0, clear: 0.0 }
            } else {
                settings_of(f, &key, true)
            };
            if !slotted {
                too_long!(s.gap, mem[mi], mem[oi]);
                used_keys.insert(key.clone());
                let a_i = mem[mi].i;
                let b_i = mem[oi].i;
                corners.push(corner_json(&key, a_i, b_i, "tee", interior(away, mem[oi].d), &s, Value::from(b_i), nd.p));
            }
            if s.kind == "butt" {
                let off = v::dot(away, nd.p) + extent_of(&prof, &mem[oi], away) + s.gap;
                mem[mi].ends[e] = End {
                    kind: "butt".into(),
                    ext: 0.0,
                    tee: true,
                    gap: s.gap,
                    plane: Some((away, off)),
                    cut: Some(away),
                    ..End::default()
                };
            } else {
                mem[mi].ends[e] = End {
                    kind: "cope".into(),
                    ext: rr + 1e-3,
                    tee: true,
                    against: vec![oi],
                    clear: s.clear,
                    gap: s.gap,
                    away: Some(away),
                    ..End::default()
                };
            }
            continue;
        }
        if nd.ends.len() == 1 {
            continue;
        }
        if nd.ends.len() == 2 {
            let (a_m, a_e) = nd.ends[0];
            let (b_m, b_e) = nd.ends[1];
            let da = dir_toward(&mem[a_m], a_e); // A's direction toward the node
            let db = dir_away(&mem[b_m], b_e); // B's direction away from the node
            if v::dot(da, db) < -1.0 + 1e-9 {
                return Err(t("weld.err.fold_back", &[]));
            }
            let key = w::corner_key_names(&mem[a_m].seg_name(), &mem[b_m].seg_name());
            let s = if slotted {
                Settings { own: json!({}), refused: None, kind: f_corner.clone(), gap: 0.0, clear: 0.0 }
            } else {
                settings_of(f, &key, false)
            };
            let through = s.own.get("through").and_then(Value::as_str).map(str::to_string);
            let swap = through.as_deref() == Some(mem[b_m].seg_name().as_str()) && through.as_deref() != Some(mem[a_m].seg_name().as_str());
            let (x, y) = if swap { ((b_m, b_e), (a_m, a_e)) } else { ((a_m, a_e), (b_m, b_e)) };
            let d_in = dir_toward(&mem[x.0], x.1); // the through member, toward the node
            let d_out = dir_away(&mem[y.0], y.1); // the other one, away from the node
            if !slotted {
                too_long!(s.gap, mem[a_m], mem[b_m]);
                used_keys.insert(key.clone());
                let through_v = if s.kind == "miter" { Value::Null } else { Value::from(mem[x.0].i) };
                corners.push(corner_json(&key, mem[a_m].i, mem[b_m].i, "corner", interior(v::mul(da, -1.0), db), &s, through_v, nd.p));
            }
            if s.kind == "miter" {
                let nn = v::norm(v::add(da, db));
                let ext = ext_for(v::dot(da, db));
                mem[a_m].ends[a_e] = End {
                    kind: "miter".into(),
                    ext,
                    plane: Some((v::mul(nn, -1.0), -v::dot(nn, nd.p) + s.gap / 2.0)),
                    cut: Some(nn),
                    ..End::default()
                };
                mem[b_m].ends[b_e] =
                    End { kind: "miter".into(), ext, plane: Some((nn, v::dot(nn, nd.p) + s.gap / 2.0)), cut: Some(nn), ..End::default() };
            } else if s.kind == "cope" {
                let ey = extent_of(&prof, &mem[y.0], d_in);
                mem[x.0].ends[x.1] = End {
                    kind: "butt".into(),
                    ext: ey + rr,
                    plane: Some((v::mul(d_in, -1.0), -v::dot(d_in, nd.p) - ey)),
                    cut: Some(d_in),
                    ..End::default()
                };
                mem[y.0].ends[y.1] = End {
                    kind: "cope".into(),
                    ext: rr + 1e-3,
                    against: vec![x.0],
                    clear: s.clear,
                    gap: s.gap,
                    away: Some(d_out),
                    ..End::default()
                };
            } else {
                let reach_y = extent_of(&prof, &mem[y.0], d_in);
                let reach_x = extent_of(&prof, &mem[x.0], d_out);
                mem[x.0].ends[x.1] = End {
                    kind: "butt".into(),
                    ext: reach_y + rr,
                    plane: Some((v::mul(d_in, -1.0), -v::dot(d_in, nd.p) - reach_y)),
                    cut: Some(d_in),
                    ..End::default()
                };
                mem[y.0].ends[y.1] = End {
                    kind: "butt".into(),
                    ext: 0.0,
                    plane: Some((d_out, v::dot(d_out, nd.p) + reach_x + s.gap)),
                    cut: Some(d_out),
                    ..End::default()
                };
            }
            if gussets_on && v::dot(da, db).abs() < 1.0 - 1e-6 {
                nodes[ni].gusset = Some((da, db));
                let need = if s.kind == "butt" {
                    extent_of(&prof, &mem[x.0], d_out) + s.gap
                } else if s.kind == "miter" && s.gap > 0.0 {
                    s.gap / 2.0 / js::max(js::sqrt((1.0 + v::dot(da, db)) / 2.0), 0.02)
                } else {
                    0.0
                };
                if s.gap > 0.0 && gussets_size <= need && !corners.is_empty() {
                    if let Some(last) = corners.last_mut() {
                        jv::set(last, "gussetShort", Value::Bool(true));
                    }
                }
            }
            continue;
        }
        // three or more: the first runs square to the far side of the others, the others are cut to fit against it
        let first = nd.ends[0];
        let rest: Vec<(usize, usize)> = nd.ends[1..].to_vec();
        if !slotted {
            let mut names: Vec<String> = nd.ends.iter().map(|x| mem[x.0].seg_name()).collect();
            names.sort_by(|a, b| js::cmp16(a, b));
            let key = names.join("|");
            corners.push(json!({"key": key, "a": mem[first.0].i, "b": mem[rest[0].0].i, "members": nd.ends.iter().map(|x| mem[x.0].i).collect::<Vec<_>>(), "kind": "many", "P": v3j(nd.p)}));
        }
        let d_in = dir_toward(&mem[first.0], first.1);
        let mut reach = 0.0f64;
        for o in &rest {
            let m = &mem[o.0];
            reach =
                js::max(reach, max_of(prof.loops[0].iter().map(|&[u, vv]| v::dot(v::add(v::mul(m.u, u), v::mul(m.v, vv)), d_in).abs())));
        }
        mem[first.0].ends[first.1] = End {
            kind: "butt".into(),
            ext: reach + rr,
            plane: Some((v::mul(d_in, -1.0), -v::dot(d_in, nd.p) - reach)),
            cut: Some(d_in),
            ..End::default()
        };
        for o in &rest {
            mem[o.0].ends[o.1] = End { kind: "cope".into(), ext: rr + 1e-3, against: vec![first.0], ..End::default() };
        }
    }
    // a free end bound to a face is cut flush on that face
    for m in mem.iter_mut() {
        for e in 0..2usize {
            let Some((fnn, _)) = m.face_ends[e] else { continue };
            if m.ends[e].kind != "free" {
                continue;
            }
            let out = if e == 1 { m.d } else { v::mul(m.d, -1.0) };
            let cos_t = v::dot(out, fnn).abs();
            let fo = v::mul(fnn, js::sign(v::dot(out, fnn)));
            let at = if e == 1 { m.b } else { m.a };
            m.ends[e] = End {
                kind: "face".into(),
                ext: js::min(50.0 * rr, rr / js::max(cos_t, 0.02)) + rr,
                plane: Some((v::mul(fo, -1.0), -v::dot(fo, at))),
                cut: Some(fo),
                ..End::default()
            };
        }
    }
    // end plates: which ends get one, their size and holes; a plated end is shortened by the plate's thickness
    struct PlatePlan {
        m: usize,
        e: usize,
        kind: &'static str,
        nd: usize,
        dir: V3,
        origin: V3,
    }
    let mut plate_plan: Vec<PlatePlan> = Vec::new();
    let mut plate_skip: Vec<Value> = Vec::new();
    let mut plate_info: Option<Map<String, Value>> = None;
    struct PlateLoops {
        pw: f64,
        ph: f64,
        cu: f64,
        cv: f64,
        holes: Vec<[f64; 2]>,
        d: f64,
    }
    let mut plate_loops: Option<PlateLoops> = None;
    let pl = f.get("plates").filter(|x| jv::truthy(Some(x)));
    if let Some(pl) = pl {
        if slotted {
            return Err(t("weld.err.plate_slot", &[]));
        }
        let mut lo = [f64::INFINITY, f64::INFINITY];
        let mut hi = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        for &[u, vv] in &prof.loops[0] {
            lo = [js::min(lo[0], u), js::min(lo[1], vv)];
            hi = [js::max(hi[0], u), js::max(hi[1], vv)];
        }
        let cu = (lo[0] + hi[0]) / 2.0;
        let cv = (lo[1] + hi[1]) / 2.0;
        let over = pl.get("over");
        let (pw, ph) = match over {
            Some(Value::Number(o)) => {
                let o = o.as_f64().unwrap_or(f64::NAN);
                (prof.w + 2.0 * o, prof.h + 2.0 * o)
            }
            Some(o) => (fnum(o, "w"), fnum(o, "h")),
            None => (f64::NAN, f64::NAN),
        };
        let pl_t = fnum(pl, "t");
        let mut holes: Vec<[f64; 2]> = Vec::new();
        let hs = pl.get("holes").filter(|x| jv::truthy(Some(x)));
        if let Some(hs) = hs {
            let (h_rows, h_cols, h_d, h_edge) = (fnum(hs, "rows"), fnum(hs, "cols"), fnum(hs, "d"), fnum(hs, "edge"));
            let spots = |cnt: f64, dim: f64, c: f64| -> FR<Vec<f64>> {
                let span = dim - 2.0 * h_edge;
                if h_edge < h_d / 2.0 || span < 0.0 || (cnt > 1.0 && span / (cnt - 1.0) < h_d) {
                    return Err(t(
                        "weld.err.plate_holes",
                        &[
                            ("w", F::N(r2(pw))),
                            ("h", F::N(r2(ph))),
                            ("rows", F::N(h_rows)),
                            ("cols", F::N(h_cols)),
                            ("d", F::N(h_d)),
                            ("edge", F::N(h_edge)),
                        ],
                    ));
                }
                let k = if cnt.is_finite() && cnt >= 0.0 { cnt as usize } else { 0 };
                Ok((0..k).map(|i| if cnt == 1.0 { c } else { c - dim / 2.0 + h_edge + (i as f64 * span) / (cnt - 1.0) }).collect())
            };
            let us = spots(h_cols, pw, cu)?;
            let vs = spots(h_rows, ph, cv)?;
            for &vv in &vs {
                for &u in &us {
                    holes.push([u, vv]);
                }
            }
        }
        let inside = |pt: [f64; 2], lp: &[[f64; 2]]| -> bool {
            let mut c = false;
            let mut b = lp.len().wrapping_sub(1);
            for a in 0..lp.len() {
                let [xa, ya] = lp[a];
                let [xb, yb] = lp[b];
                if (ya > pt[1]) != (yb > pt[1]) && pt[0] < ((xb - xa) * (pt[1] - ya)) / (yb - ya) + xa {
                    c = !c;
                }
                b = a;
            }
            c
        };
        let behind_n = holes.iter().filter(|&&h| inside(h, &prof.loops[0]) && !prof.loops[1..].iter().any(|l| inside(h, l))).count();
        let picked: HashSet<String> =
            jv::arr(pl.get("ends")).iter().map(|x| format!("{}:{}", js::string_of(x.get("seg")), js::string_of(x.get("end")))).collect();
        let where_ = s_or(pl, "where", "free");
        let mut behind = 0usize;
        for mi in 0..mem.len() {
            for e in 0..2usize {
                let nk = nodes.iter().position(|nd| nd.ends.iter().any(|x| x.0 == mi && x.1 == e)).unwrap_or(0);
                let nd = &nodes[nk];
                let kind: &'static str = if nd.ends.len() == 1 && nd.through.is_none() && mem[mi].ends[e].kind == "free" {
                    "free"
                } else if nd.ends.len() == 1 && nd.through.is_some() && mem[mi].ends[e].tee {
                    "tee"
                } else if mem[mi].ends[e].kind == "face" {
                    "face"
                } else {
                    "joint"
                };
                let is_picked = picked.contains(&format!("{}:{}", mem[mi].i, e));
                let want = match where_.as_str() {
                    "free" => kind == "free",
                    "tees" => kind == "tee",
                    "all" => kind == "free" || kind == "tee",
                    _ => is_picked,
                };
                if kind == "free" || kind == "tee" {
                    if !want && !(where_ == "all" && is_picked) {
                        continue;
                    }
                    if kind == "tee" {
                        if let Some(th) = nd.through {
                            if v::dot(mem[mi].d, mem[th].d).abs() > 1e-6 {
                                plate_skip.push(json!({"member": mem[mi].i, "end": e, "why": "tee_angle"}));
                                continue;
                            }
                        }
                    }
                    plate_plan.push(PlatePlan { m: mi, e, kind, nd: nk, dir: [0.0; 3], origin: [0.0; 3] });
                } else if is_picked || where_ == "all" {
                    plate_skip.push(json!({"member": mem[mi].i, "end": e, "why": kind}));
                }
            }
        }
        for qi in 0..plate_plan.len() {
            let (mi, e, kind, nk) = (plate_plan[qi].m, plate_plan[qi].e, plate_plan[qi].kind, plate_plan[qi].nd);
            let (dir, origin);
            if kind == "free" {
                let m = &mem[mi];
                let out = if e == 1 { m.d } else { v::mul(m.d, -1.0) };
                let at = if e == 1 { m.b } else { m.a };
                let plane = (v::mul(out, -1.0), -v::dot(out, at) + pl_t);
                mem[mi].ends[e] = End { kind: "free".into(), plated: true, plane: Some(plane), ..End::default() };
                dir = out;
                origin = v::sub(at, v::mul(out, pl_t));
            } else {
                let away = dir_away(&mem[mi], e);
                let th = nodes[nk].through.unwrap_or(0);
                let reach = extent_of(&prof, &mem[th], away) + mem[mi].ends[e].gap;
                let pn = nodes[nk].p;
                mem[mi].ends[e] = End {
                    kind: "butt".into(),
                    ext: 0.0,
                    plated: true,
                    plane: Some((away, v::dot(away, pn) + reach + pl_t)),
                    cut: Some(away),
                    ..End::default()
                };
                dir = away;
                origin = v::add(pn, v::mul(away, reach));
            }
            plate_plan[qi].dir = dir;
            plate_plan[qi].origin = origin;
            behind += behind_n;
        }
        let items: Vec<Value> = plate_plan
            .iter()
            .map(|q| {
                let hv = hs.map_or(Value::Null, |h| json!({"rows": n(fnum(h, "rows")), "cols": n(fnum(h, "cols")), "d": n(fnum(h, "d"))}));
                json!({"member": mem[q.m].i, "end": q.e, "kind": q.kind, "w": n(pw), "h": n(ph), "t": n(pl_t), "holes": hv})
            })
            .collect();
        let mut pi = Map::new();
        pi.insert("items".into(), Value::Array(items));
        pi.insert("skipped".into(), Value::Array(plate_skip.clone()));
        pi.insert("behind".into(), json!(behind));
        pi.insert("capsOff".into(), Value::Bool(jv::truthy(f.get("caps")) && !plate_plan.is_empty()));
        plate_info = Some(pi);
        plate_loops = Some(PlateLoops { pw, ph, cu, cv, holes, d: hs.map_or(0.0, |h| fnum(h, "d")) });
    }
    // raw members (each run past its ends as far as its end needs), then the plane cuts
    let cs = polys_cs(&prof.loops, FillRule::EvenOdd);
    let cs_outer = polys_cs(&[prof.loops[0].clone()], FillRule::Positive);
    for mi in 0..mem.len() {
        let (e0, e1) = (mem[mi].ends[0].ext, mem[mi].ends[1].ext);
        let m = &mem[mi];
        let start = v::sub(m.a, v::mul(m.d, e0));
        let bm = v::basis_matrix(m.u, m.v, m.d, start);
        let ex = cs_extrude(&cs, m.l + e0 + e1, 0, 0.0, [1.0, 1.0]);
        let ex = ctx.t(ex);
        let mut s = ctx.t(xf(&ex, &bm));
        let ex2 = cs_extrude(&cs_outer, m.l + e0 + e1, 0, 0.0, [1.0, 1.0]);
        let ex2 = ctx.t(ex2);
        let mut env = ctx.t(xf(&ex2, &bm));
        for e in 0..2usize {
            if let Some((pn, off)) = m.ends[e].plane {
                s = ctx.t(s.trim_by_plane(pn, off));
                env = ctx.t(env.trim_by_plane(pn, off));
            }
        }
        mem[mi].solid = Some(s);
        mem[mi].env = Some(env);
    }
    // fits: a member cut against the (plane-cut) members it meets
    for mi in 0..mem.len() {
        for e in 0..2usize {
            let end = mem[mi].ends[e].clone();
            if end.kind != "cope" {
                continue;
            }
            for &oi in &end.against {
                // a clearance grows the other member's outline; a gap takes away the same shape once more, moved along this member
                let env = if end.clear > 0.0 {
                    // grown(o, clear)
                    let o = &mem[oi];
                    let out = cs_outer.offset(end.clear, JoinType::Round, 2.0, 64);
                    let (e0, e1) = (o.ends[0].ext, o.ends[1].ext);
                    let ex = ctx.t(cs_extrude(&out, o.l + e0 + e1, 0, 0.0, [1.0, 1.0]));
                    let mut env = ctx.t(xf(&ex, &v::basis_matrix(o.u, o.v, o.d, v::sub(o.a, v::mul(o.d, e0)))));
                    for q in &o.ends {
                        if let Some((pn, off)) = q.plane {
                            env = ctx.t(env.trim_by_plane(pn, off - end.clear));
                        }
                    }
                    env
                } else {
                    mem[oi].env.clone().ok_or_else(|| t("weld.err.no_lines", &[]))?
                };
                let cur = mem[mi].solid.clone().ok_or_else(|| t("weld.err.no_lines", &[]))?;
                let nsol = ctx.t(cur.subtract(&env));
                mem[mi].solid = Some(nsol);
                if end.gap > 0.0 {
                    let moved = ctx.t(env.translate(v::mul(end.away.unwrap_or([0.0; 3]), end.gap)));
                    let cur = mem[mi].solid.clone().ok_or_else(|| t("weld.err.no_lines", &[]))?;
                    let nsol = ctx.t(cur.subtract(&moved));
                    mem[mi].solid = Some(nsol);
                }
            }
            // the part of the member on the far side of the one it meets goes
            let cur = mem[mi].solid.clone().ok_or_else(|| t("weld.err.no_lines", &[]))?;
            let parts = cur.decompose();
            if parts.len() > 1 {
                let m = &mem[mi];
                let mid = v::add(m.a, v::mul(m.d, m.l / 2.0));
                let mut keep = 0usize;
                let mut best = f64::INFINITY;
                for (k, q) in parts.iter().enumerate() {
                    let (lo, hi) = q.bounding_box();
                    let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
                    let dd = v::len(v::sub(c, mid));
                    if dd < best {
                        best = dd;
                        keep = k;
                    }
                }
                let kept = parts.into_iter().nth(keep);
                if let Some(k) = kept {
                    mem[mi].solid = Some(ctx.t(k));
                }
            } else {
                for q in parts {
                    ctx.t(q);
                }
            }
        }
    }
    // slotted profile: connectors, panels, the hardware count (slot-frame.js); the cross holes are cut into the members here
    let sf = slot_frame::slot_frame(&slot_frame::SlotCtx { f, p: &p, prof: &prof, nodes: &nodes }, &mut mem, ctx)?;
    let mut tools: Vec<Tool> = sf.tools.clone();
    // surfaces of a member: its long flat sides, its cut ends
    let arcs = w::section_arcs(&prof.loops);
    let side_surfs = |m: &Mem| -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        let big = 0.1 * js::max(prof.w, prof.h);
        for (k, c) in arcs.iter().enumerate() {
            out.push(cylinder_surf(
                &format!("{fid}.m{}.round:{k}", m.i),
                v::add(m.a, v::add(v::mul(m.u, c[0]), v::mul(m.v, c[1]))),
                m.d,
                c[2],
            ));
        }
        for lp in &prof.loops {
            for (k, q) in lp.iter().enumerate() {
                let r = lp[(k + 1) % lp.len()];
                if js::hypot2(r[0] - q[0], r[1] - q[1]) < big {
                    continue;
                }
                let tu = [r[0] - q[0], r[1] - q[1]];
                let nn = [tu[1], -tu[0]];
                let nrm = v::norm(v::add(v::mul(m.u, nn[0]), v::mul(m.v, nn[1])));
                let o = v::add(m.a, v::add(v::mul(m.u, q[0]), v::mul(m.v, q[1])));
                out.push(plane_surf(&format!("{fid}.m{}.side:{}", m.i, out.len()), nrm, o));
            }
        }
        for e in 0..2usize {
            let end = &m.ends[e];
            if let Some((pn, off)) = end.plane {
                out.push(plane_surf(&format!("{fid}.m{}.end{e}", m.i), pn, v::mul(pn, off)));
            } else if end.kind == "free" {
                out.push(plane_surf(
                    &format!("{fid}.m{}.end{e}", m.i),
                    if e == 1 { m.d } else { v::mul(m.d, -1.0) },
                    if e == 1 { m.b } else { m.a },
                ));
            }
        }
        out
    };
    for m in &mem {
        let s = m.solid.clone().ok_or_else(|| t("weld.err.no_lines", &[]))?;
        tools.push(Tool { m: s, op: "add".into(), surfs: Some(Value::Array(side_surfs(m))) });
    }
    // caps on free ends: the section's outline, t thick, outside the end
    let mut caps: Vec<(usize, usize)> = Vec::new();
    let caps_t = f.get("caps").filter(|c| jv::truthy(Some(c))).map(|c| fnum(c, "t"));
    if let Some(ct) = caps_t {
        let outer = polys_cs(&[prof.loops[0].clone()], FillRule::Positive);
        for m in &mem {
            for e in 0..2usize {
                if m.ends[e].kind != "free" || m.ends[e].plated {
                    continue;
                }
                let out = if e == 1 { m.d } else { v::mul(m.d, -1.0) };
                let at = if e == 1 { m.b } else { m.a };
                let ex = ctx.t(cs_extrude(&outer, ct, 0, 0.0, [1.0, 1.0]));
                let plate = ctx.t(xf(&ex, &v::basis_matrix(m.u, m.v, out, at)));
                tools.push(Tool {
                    m: plate,
                    op: "add".into(),
                    surfs: Some(json!([plane_surf(&format!("{fid}.cap{}:{e}", m.i), out, v::add(at, v::mul(out, ct)))])),
                });
                caps.push((m.i, e));
            }
        }
    }
    // end plates: the rectangle (EvenOdd: its holes are loops inside it), t thick, drilled through
    if let (Some(_), Some(pls)) = (plate_info.as_ref(), plate_loops.as_ref()) {
        let pl_t = f.get("plates").map(|x| fnum(x, "t")).unwrap_or(f64::NAN);
        let mut loops: Vec<Vec<[f64; 2]>> = vec![vec![
            [pls.cu - pls.pw / 2.0, pls.cv - pls.ph / 2.0],
            [pls.cu + pls.pw / 2.0, pls.cv - pls.ph / 2.0],
            [pls.cu + pls.pw / 2.0, pls.cv + pls.ph / 2.0],
            [pls.cu - pls.pw / 2.0, pls.cv + pls.ph / 2.0],
        ]];
        for &[hu, hv] in &pls.holes {
            loops.push(
                (0..32)
                    .map(|k| {
                        let a = (2.0 * std::f64::consts::PI * k as f64) / 32.0;
                        [hu + (pls.d / 2.0) * js::cos(a), hv + (pls.d / 2.0) * js::sin(a)]
                    })
                    .collect(),
            );
        }
        let cross = polys_cs(&loops, FillRule::EvenOdd);
        for q in &plate_plan {
            let m = &mem[q.m];
            let ex = ctx.t(cs_extrude(&cross, pl_t, 0, 0.0, [1.0, 1.0]));
            let plate = ctx.t(xf(&ex, &v::basis_matrix(m.u, m.v, q.dir, q.origin)));
            tools.push(Tool {
                m: plate,
                op: "add".into(),
                surfs: Some(json!([plane_surf(&format!("{fid}.plate{}:{}", m.i, q.e), q.dir, v::add(q.origin, v::mul(q.dir, pl_t)))])),
            });
        }
    }
    // gussets: a right triangle in the corner's plane, `size` along each member from the node, centred on that plane
    let mut gussets: Vec<Value> = Vec::new();
    if let Some(g) = f.get("gussets").filter(|g| jv::truthy(Some(g))) {
        let (gs, gt) = (fnum(g, "size"), fnum(g, "t"));
        for nd in &nodes {
            let Some((d_in, d_out)) = nd.gusset else { continue };
            let ng = v::norm(v::cross(d_in, d_out));
            let x = v::mul(d_in, -1.0);
            let y = v::norm(v::cross(ng, x));
            let q2 = [v::dot(v::mul(d_out, gs), x), v::dot(v::mul(d_out, gs), y)];
            let tri = [[0.0, 0.0], [gs, 0.0], q2];
            let area = (tri[1][0] - tri[0][0]) * (tri[2][1] - tri[0][1]) - (tri[2][0] - tri[0][0]) * (tri[1][1] - tri[0][1]);
            let lp: Vec<[f64; 2]> = if area > 0.0 { tri.to_vec() } else { vec![tri[0], tri[2], tri[1]] };
            let c = polys_cs(&[lp], FillRule::Positive);
            let ex = ctx.t(cs_extrude(&c, gt, 0, 0.0, [1.0, 1.0]));
            let gm = ctx.t(xf(&ex, &v::basis_matrix(x, y, ng, v::sub(nd.p, v::mul(ng, gt / 2.0)))));
            tools.push(Tool { m: gm, op: "add".into(), surfs: None });
            gussets.push(json!({"size": n(gs), "t": n(gt), "angle": n(deg(acos_clamped(v::dot(x, d_out))))}));
        }
    }
    // MW.1743: joint plates
    let joint = if f.get("jointPlates").is_some_and(|j| jv::truthy(Some(j))) {
        Some(joint_plate::joint_plates(&joint_plate::JointCtx { f, prof: &prof, nodes: &nodes, tol }, &mem, ctx)?)
    } else {
        None
    };
    if let Some(j) = &joint {
        tools.extend(j.tools.iter().cloned());
    }
    // the cut list: each member's length along its line and its end cuts
    let mut members: Vec<Value> = Vec::new();
    for m in mem.iter_mut() {
        let s = m.solid.clone().ok_or_else(|| t("weld.err.no_lines", &[]))?;
        let gm = s.get_mesh();
        let np = gm.num_prop as usize;
        let pv = &gm.vert_properties;
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut k = 0usize;
        while np > 0 && k + 2 < pv.len() {
            let sv =
                (f64::from(pv[k]) - m.a[0]) * m.d[0] + (f64::from(pv[k + 1]) - m.a[1]) * m.d[1] + (f64::from(pv[k + 2]) - m.a[2]) * m.d[2];
            if sv < lo {
                lo = sv;
            }
            if sv > hi {
                hi = sv;
            }
            k += np;
        }
        m.lo = lo;
        m.piece = hi - lo;
        let tapped = m.tapped.unwrap_or([false, false]);
        let mut cross: Vec<f64> = m.cross.iter().map(|x| js::round((x - lo) * 10.0) / 10.0).collect();
        cross.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let work = json!({"tapped": [tapped[0], tapped[1]], "cross": cross.iter().map(|x| n(*x)).collect::<Vec<_>>()});
        let ang = |e: usize| -> f64 {
            match m.ends[e].cut {
                None => 0.0,
                Some(c) => js::round(deg(js::acos(js::min(1.0, v::dot(c, m.d).abs()))) * 100.0) / 100.0,
            }
        };
        let ends: Vec<Value> = (0..2usize)
            .map(|k| {
                Value::String(
                    if m.ends[k].kind == "cope" {
                        "fit"
                    } else if ang(k) > 0.005 {
                        "angle"
                    } else {
                        "square"
                    }
                    .into(),
                )
            })
            .collect();
        members.push(json!({
            "i": m.i,
            "a": [n(r3(m.a[0])), n(r3(m.a[1])), n(r3(m.a[2]))],
            "b": [n(r3(m.b[0])), n(r3(m.b[1])), n(r3(m.b[2]))],
            "length": n(r1(hi - lo)),
            "angles": [n(ang(0)), n(ang(1))],
            "ends": ends,
            "work": work,
        }));
    }
    // 0.16 MW.1174: slotted profile: the members' long faces can carry a step
    let drive_faces = if slotted { Some(member_faces(&mem, &prof)) } else { None };
    let mut candidates: Option<Value> = None;
    if let Some(df) = &drive_faces {
        let mut list: Vec<Value> = Vec::new();
        for per_member in df {
            for c in per_member {
                for (suffix, off) in [("", 0.0), ("~", DRIVE_GAP)] {
                    let o = v::add(c.o, v::mul(c.n, off));
                    list.push(json!({
                        "ref": {"face": "side", "entity": format!("{}{}", c.entity, suffix)},
                        "frame": {"o": v3j(o), "x": v3j(c.x), "y": v3j(c.y), "n": v3j(c.n)},
                        "span": {"len": n(c.len), "half": n(c.half)},
                    }));
                }
            }
        }
        candidates = Some(Value::Array(list));
    }
    let mut info = Map::new();
    info.insert("section".into(), json!(p.name()));
    info.insert("display".into(), json!(w::member_display(p.name())));
    info.insert("slot".into(), json!(slotted));
    info.insert("joints".into(), sf.joints.clone());
    info.insert("hardware".into(), sf.hardware.clone());
    info.insert("panels".into(), sf.panels.clone());
    info.insert("warnings".into(), sf.warnings.clone());
    info.insert("w".into(), n(prof.w));
    info.insert("h".into(), n(prof.h));
    info.insert("members".into(), Value::Array(members));
    if !slotted {
        info.insert("corners".into(), Value::Array(corners));
        let lost: Vec<Value> = f
            .get("corners")
            .and_then(Value::as_object)
            .map(|o| o.keys().filter(|k| !used_keys.contains(*k)).map(|k| json!(k)).collect())
            .unwrap_or_default();
        info.insert("lostCorners".into(), Value::Array(lost));
        info.insert("goneSegs".into(), json!(gone_segs));
    }
    let caps_json: Vec<Value> = caps
        .iter()
        .map(|&(member, end)| json!({"member": member, "end": end, "t": n(caps_t.unwrap_or(f64::NAN)), "w": n(prof.w), "h": n(prof.h)}))
        .collect();
    info.insert("caps".into(), Value::Array(caps_json));
    info.insert("gussets".into(), Value::Array(gussets));
    if let Some(pi) = plate_info {
        info.insert("plates".into(), Value::Object(pi));
    }
    if let Some(df) = &drive_faces {
        let faces: Vec<Value> = df.iter().map(|per| Value::Array(per.iter().map(|c| c.to_json()).collect())).collect();
        info.insert("drive".into(), json!({"feature": fid, "faces": faces}));
    }
    if let Some(j) = &joint {
        info.insert("jointPlates".into(), j.info.clone());
    }
    Ok(MemberOut { tools, count: mem.len(), info: Value::Object(info), candidates })
}

fn corner_json(key: &str, a: usize, b: usize, kind: &str, angle: f64, s: &Settings, through: Value, p: V3) -> Value {
    let own_keys: Vec<Value> = s.own.as_object().map(|o| o.keys().map(|k| json!(k)).collect()).unwrap_or_default();
    let mut o = Map::new();
    o.insert("key".into(), json!(key));
    o.insert("a".into(), json!(a));
    o.insert("b".into(), json!(b));
    o.insert("kind".into(), json!(kind));
    o.insert("angle".into(), n(angle));
    o.insert("type".into(), json!(s.kind));
    o.insert("through".into(), through);
    o.insert("gap".into(), n(s.gap));
    o.insert("clear".into(), n(s.clear));
    o.insert("own".into(), Value::Array(own_keys));
    o.insert("P".into(), v3j(p));
    if let Some(r) = s.refused {
        o.insert("refused".into(), json!(r));
    }
    Value::Object(o)
}

/// One long face of a member (`memberFaces` entry).
#[derive(Clone, Debug)]
pub struct DriveFace {
    pub dir: &'static str,
    pub entity: String,
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub n: V3,
    pub len: f64,
    pub half: f64,
    pub look: &'static str,
    pub outer: bool,
    pub inner: bool,
}
impl DriveFace {
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("dir".into(), json!(self.dir));
        o.insert("entity".into(), json!(self.entity));
        o.insert("o".into(), v3j(self.o));
        o.insert("x".into(), v3j(self.x));
        o.insert("y".into(), v3j(self.y));
        o.insert("n".into(), v3j(self.n));
        o.insert("span".into(), json!({"len": n(self.len), "half": n(self.half)}));
        o.insert("look".into(), json!(self.look));
        if self.outer {
            o.insert("outer".into(), Value::Bool(true));
        }
        if self.inner {
            o.insert("inner".into(), Value::Bool(true));
        }
        Value::Object(o)
    }
}

/// 0.16 MW.1174: the four long faces of each member: `{ dir, entity, o, x, y, n, look, outer, inner }`.
pub fn member_faces(mem: &[Mem], prof: &Profile) -> Vec<Vec<DriveFace>> {
    let cnt = mem.len() as f64;
    let c: V3 = [0, 1, 2].map(|k| mem.iter().fold(0.0, |s, m| s + m.a[k] + m.b[k]) / (2.0 * cnt));
    mem.iter()
        .map(|m| {
            let mut list: Vec<DriveFace> = [("+u", m.u), ("-u", v::mul(m.u, -1.0)), ("+v", m.v), ("-v", v::mul(m.v, -1.0))]
                .into_iter()
                .map(|(dir, nn)| {
                    let wv = v::cross(nn, m.d);
                    let pts: Vec<V3> = prof.loops[0].iter().map(|&[a, b]| v::add(v::mul(m.u, a), v::mul(m.v, b))).collect();
                    let ext = max_of(pts.iter().map(|q| v::dot(*q, nn)));
                    let hi = max_of(pts.iter().map(|q| v::dot(*q, wv)));
                    let low = min_of(pts.iter().map(|q| v::dot(*q, wv)));
                    let mid = (hi + low) / 2.0;
                    let o = v::add(v::add(m.a, v::mul(m.d, m.lo)), v::add(v::mul(nn, ext), v::mul(wv, mid)));
                    let k = [0usize, 1, 2].into_iter().fold(0usize, |x, y| if nn[y].abs() > nn[x].abs() + 1e-9 { y } else { x });
                    let look = if nn[k] > 0.0 { ["right", "up", "front"][k] } else { ["left", "down", "back"][k] };
                    DriveFace {
                        dir,
                        entity: format!("{}.{}:{}", m.seg_sketch, m.seg_line, dir),
                        o,
                        x: m.d,
                        y: wv,
                        n: nn,
                        len: m.piece,
                        half: (hi - low) / 2.0,
                        look,
                        outer: false,
                        inner: false,
                    }
                })
                .collect();
            let mid = v::add(m.a, v::mul(m.d, m.l / 2.0));
            let away = v::sub(mid, c);
            let out = v::sub(away, v::mul(m.d, v::dot(away, m.d)));
            if v::len(out) > 1e-6 {
                let mut best = 0usize;
                for k in 1..list.len() {
                    if v::dot(list[k].n, out) > v::dot(list[best].n, out) {
                        best = k;
                    }
                }
                list[best].outer = true;
                let bn = list[best].n;
                if let Some(c) = list.iter_mut().find(|c| v::dot(c.n, bn) < -0.999) {
                    c.inner = true;
                }
            }
            list
        })
        .collect()
}

/// `OWN_FAMILY` re-exported for callers that build a section of their own.
pub const OWN: &str = OWN_FAMILY;

// ---- the cut list and its CSV (weldment.js `cutList`, `cutListCsv`)

fn jn(x: Option<&Value>) -> f64 {
    jv::as_num(x).unwrap_or(f64::NAN)
}
fn fixed(x: f64, d: usize) -> String {
    js::to_fixed(x, d)
}
/// `String(v)` of a JSON value for a key (`[...].join('|')` makes `undefined` empty; numbers print as JS prints them).
fn sv(x: Option<&Value>) -> String {
    match x {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::string_of(Some(v)),
    }
}

/// 0.16 MW.1743: whether two listed plates are one piece (either may be turned over): the same thickness, corner radius and outline.
pub fn same_plate(a: &Value, b: &Value) -> bool {
    joint_plate::same_plate(a, b)
}

/// The cut list: identical pieces grouped. → rows `[{ kind, section, length, angles, ends, qty, items }]` (items = member numbers).
pub fn cut_list(info: &Value, drives: &[Value]) -> Vec<Value> {
    if !jv::truthy(Some(info)) {
        return Vec::new();
    }
    let mut keys: Vec<String> = Vec::new();
    let mut rows: Vec<Map<String, Value>> = Vec::new();
    let mut add = |key: String, row: Value, item: Value| {
        if let Some(i) = keys.iter().position(|k| *k == key) {
            let r = &mut rows[i];
            let q = r.get("qty").and_then(Value::as_f64).unwrap_or(0.0) + 1.0;
            r.insert("qty".into(), json!(q));
            if let Some(Value::Array(it)) = r.get_mut("items") {
                it.push(item);
            }
        } else {
            let mut o = row.as_object().cloned().unwrap_or_default();
            o.insert("qty".into(), json!(1));
            o.insert("items".into(), json!([item]));
            keys.push(key);
            rows.push(o);
        }
    };
    let display = js::str_of(info.get("display"));
    let section = js::str_of(info.get("section"));
    for m in jv::arr(info.get("members")) {
        let ang = jv::arr(m.get("angles"));
        let ends = jv::arr(m.get("ends"));
        let (a0f, a1f) = (jn(ang.first()), jn(ang.get(1)));
        let swap = !(a0f <= a1f);
        let (a0, a1) = if !swap { (a0f, a1f) } else { (a1f, a0f) };
        let (k0, k1) =
            if !swap { (js::str_of(ends.first()), js::str_of(ends.get(1))) } else { (js::str_of(ends.get(1)), js::str_of(ends.first())) };
        let wk = m.get("work").cloned().unwrap_or_else(|| json!({"tapped": [false, false], "cross": []}));
        let tp = jv::arr(wk.get("tapped"));
        let tapped = (if jv::truthy(tp.first()) { 1 } else { 0 }) + (if jv::truthy(tp.get(1)) { 1 } else { 0 });
        let cross = jv::arr(wk.get("cross"));
        let len = jn(m.get("length"));
        let key = [
            "m".to_string(),
            section.clone(),
            fixed(len, 1),
            js::num_str(a0),
            js::num_str(a1),
            k0.clone(),
            k1.clone(),
            tapped.to_string(),
            cross.iter().map(|c| js::string_of(Some(c))).collect::<Vec<_>>().join(","),
        ]
        .join("|");
        add(
            key,
            json!({"kind": "member", "section": display, "length": n(len), "angles": [n(a0), n(a1)], "ends": [k0, k1], "tapped": tapped, "cross": cross}),
            json!(jn(m.get("i")) + 1.0),
        );
    }
    for c in jv::arr(info.get("caps")) {
        let key = ["c".to_string(), sv(c.get("t")), fixed(jn(c.get("w")), 1), fixed(jn(c.get("h")), 1)].join("|");
        add(
            key,
            json!({"kind": "cap", "section": "", "length": 0, "t": c.get("t"), "w": c.get("w"), "h": c.get("h")}),
            json!(jn(c.get("member")) + 1.0),
        );
    }
    for q in jv::arr(info.get("plates").and_then(|p| p.get("items"))) {
        let holes = q.get("holes").filter(|h| jv::truthy(Some(h)));
        let hk = holes.map_or(String::new(), |h| format!("{}x{}x{}", sv(h.get("rows")), sv(h.get("cols")), sv(h.get("d"))));
        let key = ["p".to_string(), fixed(jn(q.get("w")), 1), fixed(jn(q.get("h")), 1), sv(q.get("t")), hk].join("|");
        add(
            key,
            json!({"kind": "plate", "section": "", "length": 0, "t": q.get("t"), "w": q.get("w"), "h": q.get("h"), "holes": q.get("holes")}),
            json!(jn(q.get("member")) + 1.0),
        );
    }
    for g in jv::arr(info.get("gussets")) {
        let key = ["g".to_string(), sv(g.get("size")), sv(g.get("t")), fixed(jn(g.get("angle")), 1)].join("|");
        add(
            key,
            json!({"kind": "gusset", "section": "", "length": 0, "t": g.get("t"), "size": g.get("size"), "angle": g.get("angle")}),
            json!(0),
        );
    }
    let mut joints: Vec<Value> = Vec::new(); // MW.1743: joint plates, the equal ones on one line
    for q in jv::arr(info.get("jointPlates").and_then(|p| p.get("items"))) {
        let k = match joints.iter().position(|x| same_plate(x, q)) {
            Some(k) => k,
            None => {
                joints.push(q.clone());
                joints.len() - 1
            }
        };
        let items = jv::arr(q.get("members")).iter().map(|i| js::num_str(jn(Some(i)) + 1.0)).collect::<Vec<_>>().join("+");
        add(
            format!("j{k}"),
            json!({"kind": "joint", "section": "", "length": 0, "t": q.get("t"), "radius": q.get("radius"), "w": q.get("w"), "h": q.get("h"), "area": q.get("area"), "shape": q.get("shape")}),
            json!(items),
        );
    }
    let mut out: Vec<Value> = rows.into_iter().map(Value::Object).collect();
    out.extend(slot_frame::slot_rows(info));
    out.extend(drives.iter().cloned());
    out
}

fn csv_cell(x: &str) -> String {
    let mut s = x.to_string();
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s = format!("'{s}");
    }
    if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}
fn csv_row(cells: &[String]) -> String {
    cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",")
}
fn label(labels: &Value, k: &str) -> String {
    sv(labels.get(k))
}
/// A label written into a template string: a missing one prints "undefined".
fn label_t(labels: &Value, k: &str) -> String {
    match labels.get(k) {
        None => "undefined".to_string(),
        Some(v) => js::string_of(Some(v)),
    }
}

/// CSV of the cut list. `labels`: `{ head: [7 column names], member, cap, gusset, joint, area, square, angle, fit, plate, … }` (the page's words);
/// `drive_size(row)` words a drive row's size (`labels.driveSize`).
pub fn cut_list_csv(rows: &[Value], labels: &Value, drive_size: &dyn Fn(&Value) -> String) -> String {
    let mut out: Vec<String> = Vec::new();
    let head: Vec<String> = jv::arr(labels.get("head")).iter().map(|h| sv(Some(h))).collect();
    out.push(csv_row(&head));
    for (k, r) in rows.iter().enumerate() {
        let num = (k + 1).to_string();
        let kind = js::str_of(r.get("kind"));
        let qty = sv(r.get("qty"));
        if kind == "drive" {
            out.push(csv_row(&[
                num,
                qty,
                label(labels, &format!("drive_{}", js::str_of(r.get("what")))),
                String::new(),
                drive_size(r),
                String::new(),
                String::new(),
            ]));
            continue;
        }
        let what = match kind.as_str() {
            "member" => js::str_of(r.get("section")),
            "cap" => label(labels, "cap"),
            "plate" => label(labels, "plate"),
            "hardware" => label(labels, &format!("hw_{}", js::str_of(r.get("what")))),
            "panel" => String::new(),
            _ => label(labels, "gusset"),
        };
        let fx = |key: &str| fixed(if r.get(key).is_none_or(Value::is_null) { 0.0 } else { jn(r.get(key)) }, 1);
        let size = match kind.as_str() {
            "member" => fixed(jn(r.get("length")), 1),
            "cap" | "panel" | "plate" => format!("{} x {} x {}", fx("w"), fx("h"), sv(r.get("t"))),
            "hardware" => sv(r.get("size")),
            _ => format!("{} x {} x {}", sv(r.get("size")), sv(r.get("size")), sv(r.get("t"))),
        };
        let items: Vec<String> = jv::arr(r.get("items")).iter().filter(|x| jv::truthy(Some(x))).map(|x| sv(Some(x))).collect();
        if kind == "plate" {
            let h = r.get("holes").filter(|h| jv::truthy(Some(h)));
            let holes = h.map_or(String::new(), |h| w::plate_holes(jn(h.get("rows")), jn(h.get("cols")), jn(h.get("d"))));
            out.push(csv_row(&[num, qty, label(labels, "plate"), String::new(), size, holes, items.join(" ")]));
            continue;
        }
        if kind == "joint" {
            let items = jv::arr(r.get("items")).iter().map(|x| sv(Some(x))).collect::<Vec<_>>().join(" ");
            let area = js::num_str(js::round(jn(r.get("area"))));
            out.push(csv_row(&[
                num,
                qty,
                label(labels, "joint"),
                String::new(),
                format!("{} x {} x {}, {} {} mm2", fx("w"), fx("h"), sv(r.get("t")), label_t(labels, "area"), area),
                String::new(),
                items,
            ]));
            continue;
        }
        let mut ends_cell = String::new();
        if kind == "member" {
            let ends = jv::arr(r.get("ends"));
            let ang = jv::arr(r.get("angles"));
            let first = ends
                .iter()
                .enumerate()
                .map(|(i, e)| match e.as_str() {
                    Some("fit") => label(labels, "fit"),
                    Some("angle") => format!("{}\u{b0}", sv(ang.get(i))),
                    _ => label(labels, "square"),
                })
                .collect::<Vec<_>>()
                .join(" / ");
            let tp = jn(r.get("tapped"));
            let cross = jv::arr(r.get("cross"));
            let mut parts = vec![first];
            if tp == 2.0 {
                parts.push(label(labels, "tapped2"));
            } else if tp == 1.0 {
                parts.push(label(labels, "tapped1"));
            }
            if !cross.is_empty() {
                parts.push(format!("{} {}", label_t(labels, "cross"), cross.iter().map(|c| sv(Some(c))).collect::<Vec<_>>().join(" / ")));
            }
            // `[first, ...work]` where work drops empty strings
            let mut keep = vec![parts[0].clone()];
            keep.extend(parts[1..].iter().filter(|s| !s.is_empty()).cloned());
            ends_cell = keep.join("; ");
        }
        out.push(csv_row(&[num, qty, label(labels, &kind), what, size, ends_cell, items.join(" ")]));
    }
    out.join("\n") + "\n"
}

/// The sketch-free summary used by tests: `{ volume, numTri, lo, hi, area }` of a tool's solid.
pub fn solid_summary(m: &Manifold) -> Value {
    let g = m.get_mesh();
    let np = g.num_prop as usize;
    let (p, ix) = (&g.vert_properties, &g.tri_verts);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut i = 0;
    while np > 0 && i + 2 < p.len() {
        for c in 0..3 {
            lo[c] = lo[c].min(f64::from(p[i + c]));
            hi[c] = hi[c].max(f64::from(p[i + c]));
        }
        i += np;
    }
    let mut area = 0.0;
    let mut t = 0;
    while t + 2 < ix.len() {
        let g3 = |k: usize| -> V3 {
            let b = ix[t + k] as usize * np;
            [f64::from(p[b]), f64::from(p[b + 1]), f64::from(p[b + 2])]
        };
        let (a, b, c) = (g3(0), g3(1), g3(2));
        let (u, vv) = (v::sub(b, a), v::sub(c, a));
        area += js::hypot3(u[1] * vv[2] - u[2] * vv[1], u[2] * vv[0] - u[0] * vv[2], u[0] * vv[1] - u[1] * vv[0]) / 2.0;
        t += 3;
    }
    json!({"volume": n(m.volume()), "numTri": m.num_tri(), "lo": [n(lo[0]), n(lo[1]), n(lo[2])], "hi": [n(hi[0]), n(hi[1]), n(hi[2])], "area": n(area)})
}
