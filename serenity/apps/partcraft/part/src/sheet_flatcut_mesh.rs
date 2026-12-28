//! sheet-flatcut.js — 0.16 MW.1523: a round shell taken as sheet metal ([`convert_round`]), a region of a parameter plane made a
//! solid and bent onto a wall ([`wrapped`]) and `FEATURES.sheetflatcut` ([`sheet_flatcut`]): cuts drawn on the flat pattern and
//! wrapped back onto the sheet.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, BodyFaces, Ctx, FR, H, Out, Tool};
use crate::sheet_flatcut as fc;
use crate::sheet_mesh::{Edit, allowance, join_warnings, state_for_ctx};
use crate::sheet_rip_mesh::SolidFaces;
use crate::sheet_roll::{self as sr, Piece, RollPiece};
use crate::sheet_roll_mesh::{g_json, other_json};
use crate::spline::P2;
use crate::vec::{self as v, V3};
use cc_manifold::{CrossSection, FillRule, JoinType, Manifold};
use serde_json::Value;
use std::cell::RefCell;

const TAU: f64 = core::f64::consts::TAU;

fn n4(x: f64) -> F {
    F::N(js::fixed_num(x, 4))
}

fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

fn say<T>(r: Result<T, sr::RollErr>) -> FR<T> {
    r.map_err(|e| {
        let vars: Vec<(&str, F)> = e.params.iter().map(|(k, x)| (k.as_str(), x.clone())).collect();
        t(&format!("sheet.roll.err.{}", e.code), &vars)
    })
}

/// `wrapped(ctx, cs, h0, h1, len, map)`: a region of a parameter plane (loops in u, v), made a solid from depth `h0` to `h1`
/// and bent onto the wall by `map(u, v, h)`. The mesh is divided finely enough (edges up to `len`) to follow the curve. `None`
/// when the region is empty.
pub fn wrapped(ctx: &mut Ctx, cs: &CrossSection, h0: f64, h1: f64, len: f64, map: &dyn Fn(f64, f64, f64) -> V3) -> Option<H> {
    if cs.is_empty() {
        return None;
    }
    let (mn, mx) = cs.bounds();
    let (u, w, h, e) = ((mn[0] + mx[0]) / 2.0, (mn[1] + mx[1]) / 2.0, (h0 + h1) / 2.0, 1e-3);
    let d = |a: V3, b: V3| v::sub(map(b[0], b[1], b[2]), map(a[0], a[1], a[2]));
    let mirrored =
        v::dot(v::cross(d([u - e, w, h], [u + e, w, h]), d([u, w - e, h], [u, w + e, h])), d([u, w, h - e], [u, w, h + e])) < 0.0;
    let flat = if mirrored { cs.mirror([1.0, 0.0]) } else { cs.clone() };
    let straight = kernel::cs_extrude(&flat, h1 - h0, 0, 0.0, [1.0, 1.0]);
    let fine = straight.refine_to_length(len);
    let out = fine.warp(&|p: [f64; 3]| map(if mirrored { -p[0] } else { p[0] }, p[1], p[2] + h0));
    Some(ctx.t(out))
}

/// The face of a round shell as `convertRound` reads it.
struct Round {
    gi: usize,
    c: f64,
    nr: f64,
    lo: f64,
    hi: f64,
}

/// What `coverage` says of a set of triangles about an axis: the mesh step and the arcs left open.
fn coverage_of(tris: &[Vec<V3>], angle_of: &dyn Fn(V3) -> f64) -> (f64, Vec<[f64; 2]>) {
    fc::coverage(tris, angle_of)
}

/// `convertRound(f, ctx, lib, { B, solid, i0, st, warnings })`: `f.face` is a cylinder or cone of the body. The roll piece is
/// added to `ed`; the tools (a slot where a closed tube is ripped with a gap) and the roll's info come back.
pub fn convert_round(
    f: &Value,
    ctx: &mut Ctx,
    ed: &mut Edit,
    warnings: &mut Vec<String>,
    b: &BodyFaces,
    sf: &SolidFaces,
    i0: usize,
) -> FR<(Vec<Tool>, Value)> {
    let faces = &b.named.faces;
    let Some(face) = faces.get(i0) else { return Err(t("sheet.convert.err.gone", &[])) };
    if face.ty != "cylinder" && face.ty != "cone" {
        return Err(t("sheet.convert.err.round_kind", &[]));
    }
    let is_cyl = face.ty == "cylinder";
    let surf_k = |g: &crate::meshfaces::FaceRec| if g.ty == "cone" { jv::n(g.surf.as_ref().unwrap_or(&Value::Null), "k") } else { 0.0 };
    let surf_r = |g: &crate::meshfaces::FaceRec| g.r.unwrap_or_else(|| jv::n(g.surf.as_ref().unwrap_or(&Value::Null), "r"));
    let axis_of = |g: &crate::meshfaces::FaceRec| g.axis.unwrap_or(crate::meshfaces::Axis { o: [f64::NAN; 3], d: [f64::NAN; 3] });
    let d = v::norm(axis_of(face).d);
    let o = axis_of(face).o;
    let k = surf_k(face);
    let size = js::max(1.0, js::max_of(sf.verts_of(i0).iter().map(|p| v::len(v::sub(*p, o)))));
    let tol = 2e-4 * js::max(1.0, size / 100.0);
    let e1 = v::frame_for(d, o).x;
    let e2 = v::cross(d, e1);
    let h_of = |p: V3| v::dot(v::sub(p, o), d);
    let radial = |p: V3| {
        let q = v::sub(p, o);
        v::sub(q, v::mul(d, v::dot(q, d)))
    };
    let angle_of = |p: V3| {
        let r = radial(p);
        js::atan2(v::dot(r, e2), v::dot(r, e1))
    };
    // A face round the same axis: its radius at h = 0, +1 outward, its extent along the axis; none when it is not one.
    let read = |gi: usize| -> Option<Round> {
        let g = faces.get(gi)?;
        if g.ty != face.ty || (v::dot(v::norm(axis_of(g).d), d).abs() - 1.0).abs() > 1e-6 {
            return None;
        }
        if v::len(radial(axis_of(g).o)) > js::max(tol, 2e-3) {
            return None;
        }
        let c = if is_cyl {
            surf_r(g)
        } else {
            if v::dot(v::norm(axis_of(g).d), d) < 0.0 || (surf_k(g) - k).abs() > 1e-4 * js::max(1.0, k) {
                return None;
            }
            -k * h_of(axis_of(g).o)
        };
        let mut sense = 0.0;
        for q in sf.tris_of.get(gi).map(Vec::as_slice).unwrap_or_default() {
            let [a, bb, e] = sf.corners(*q);
            let m = v::mul(v::add(v::add(a, bb), e), 1.0 / 3.0);
            sense += v::dot(v::cross(v::sub(bb, a), v::sub(e, a)), radial(m));
        }
        let hs: Vec<f64> = sf.verts_of(gi).into_iter().map(h_of).collect();
        Some(Round {
            gi,
            c,
            nr: if sense < 0.0 { -1.0 } else { 1.0 },
            lo: js::min_of(hs.iter().copied()),
            hi: js::max_of(hs.iter().copied()),
        })
    };
    let me = read(i0).ok_or_else(|| t("sheet.convert.err.round_kind", &[]))?;
    let round: Vec<Round> = (0..faces.len()).filter_map(read).collect();
    let mine: Vec<&Round> = round.iter().filter(|g| (g.c - me.c).abs() <= tol && g.nr == me.nr).collect();
    let lo = js::min_of(mine.iter().map(|g| g.lo));
    let hi = js::max_of(mine.iter().map(|g| g.hi));
    // the other side of the wall: round the same axis, facing the other way, on the material side
    let others: Vec<&Round> =
        round.iter().filter(|g| g.nr == -me.nr && (me.c - g.c) * me.nr > tol && js::min(g.hi, hi) - js::max(g.lo, lo) > tol).collect();
    if others.is_empty() {
        let off = faces.iter().enumerate().any(|(gi, g)| {
            gi != i0
                && g.ty == face.ty
                && v::dot(v::norm(axis_of(g).d), d).abs() > 0.99
                && v::len(radial(axis_of(g).o)) > js::max(tol, 2e-3)
                && {
                    let half = js::abs(if me.c == 0.0 || me.c.is_nan() { size } else { me.c }) / 2.0;
                    v::len(radial(axis_of(g).o)) < half
                }
        });
        return Err(t(if off { "sheet.convert.err.varies" } else { "sheet.convert.err.no_thickness" }, &[]));
    }
    let mut near = others[0];
    for g in others.iter().skip(1) {
        if (g.c - me.c).abs() < (near.c - me.c).abs() {
            near = g;
        }
    }
    let cos_a = 1.0 / js::sqrt(1.0 + k * k);
    let mut th = (me.c - near.c).abs() * cos_a;
    th = if (th - js::round(th * 1e4) / 1e4).abs() < 2e-5 { js::round(th * 1e4) / 1e4 } else { th };
    let uneven =
        others.iter().any(|g| ((me.c - g.c).abs() * cos_a - th).abs() > 2e-4 * js::max(1.0, th) && (me.c - g.c).abs() * cos_a < 4.0 * th);
    if uneven {
        return Err(t("sheet.convert.err.varies", &[]));
    }
    // a round face that runs on into flat walls is a bend of a bent sheet, which is read from one of its flat faces
    if is_cyl {
        let key = |p: &V3| p.iter().map(|x| js::to_fixed(*x, 4)).collect::<Vec<_>>().join(",");
        let own: std::collections::HashSet<String> = mine.iter().flat_map(|g| sf.verts_of(g.gi)).map(|p| key(&p)).collect();
        let tangent = faces.iter().enumerate().any(|(hi2, h)| {
            h.ty == "plane" && {
                let hn = h.n.unwrap_or([f64::NAN; 3]);
                let ho = h.o.unwrap_or([f64::NAN; 3]);
                v::dot(v::norm(hn), d).abs() < 1e-4
                    && (v::dot(v::sub(ho, o), v::norm(hn)).abs() - me.c).abs() <= tol
                    && sf.verts_of(hi2).iter().filter(|p| own.contains(&key(p))).count() >= 2
            }
        });
        if tangent {
            return Err(t("sheet.convert.err.flat", &[]));
        }
    }
    let len_l = hi - lo;
    let (x0, x1) = (me.c + k * lo, me.c + k * hi);
    // the inner face's least radius: a shell closed up to a cone's tip has no room there
    let inner = js::min(x0, x1) - if me.nr > 0.0 { th * cos_a } else { 0.0 };
    if !(inner >= th - tol) {
        return Err(t("sheet.convert.err.tip", &[("r", n4(th))]));
    }
    jv::set(&mut ed.st, "t", jv::num(th));

    // the angle the wall covers
    let tris_of = |gs: &[&Round]| -> Vec<Vec<V3>> {
        gs.iter()
            .flat_map(|g| sf.tris_of.get(g.gi).map(Vec::as_slice).unwrap_or_default().iter().map(|q| sf.corners(*q).to_vec()))
            .collect()
    };
    let mine_tris = tris_of(&mine);
    let both: Vec<&Round> = mine.iter().chain(others.iter()).copied().collect();
    let face_tris = tris_of(&both);
    let cov = coverage_of(&mine_tris, &angle_of);
    let step = js::max(js::max(cov.0, coverage_of(&face_tris, &angle_of).0), TAU / 2000.0);
    if cov.1.len() > 1 {
        return Err(t("sheet.convert.err.two_openings", &[]));
    }
    let closed = cov.1.is_empty();
    let gap = if closed {
        let g = jv::n(f, "gap");
        js::max(0.0, if g.is_nan() { 0.0 } else { g })
    } else {
        0.0
    };
    let (a, bb, side) = ([x0, 0.0], [x1, len_l], if me.nr > 0.0 { 1.0 } else { -1.0 });
    let axis0 = v::add(o, v::mul(d, lo));
    let res = ctx.resolution_or64();
    let st_snap = ed.st.clone();
    let warn = RefCell::new(std::mem::take(warnings));
    let allow = |theta: f64, r: f64| allowance(&st_snap, theta, r, &mut warn.borrow_mut(), None);
    let hyp = js::hypot2(x1 - x0, len_l);
    let line = Piece { a, b: bb, d: [(x1 - x0) / hyp, len_l / hyp], len: hyp, ..Piece::default() };
    let made = (|| -> FR<(sr::Section, sr::Unroll, f64, f64)> {
        let sec = say(sr::thick_section(&[line], side, th, jv::n(&st_snap, "k"), &allow, res))?;
        let unroll = |theta: f64| say(sr::unroll_of(&sec, "middle", f64::NAN, f64::NAN, theta, th, &allow));
        let mut phi = if closed { TAU } else { TAU - cov.1.first().map_or(0.0, |g| g[1] - g[0]) };
        let mut un = unroll(phi)?;
        let mut slot = 0.0;
        if gap > 0.0 {
            if !(gap < core::f64::consts::PI * un.r) {
                return Err(t("sheet.roll.err.gap", &[("gap", n4(gap))]));
            }
            slot = gap / un.r;
            phi = TAU - slot;
            un = unroll(phi)?;
        }
        Ok((sec, un, phi, slot))
    })();
    *warnings = warn.into_inner();
    let (sec, un, phi, slot) = made?;
    // which way round: the flat is face A seen from outside it, and a cone's sector runs counter-clockwise from +X
    let t0 = [(x1 - x0) / hyp, len_l / hyp];
    let nl = [t0[1] * side, -t0[0] * side]; // face A's outward normal in the meridian plane: away from the other face
    let at = |er: V3| {
        let et = v::cross(d, er);
        let tan0 = v::add(v::mul(er, t0[0]), v::mul(d, t0[1]));
        let n_a = v::add(v::mul(er, nl[0]), v::mul(d, nl[1]));
        let s = js::sign(v::dot(v::cross(et, tan0), n_a));
        if s == 0.0 || s.is_nan() { 1.0 } else { s }
    };
    let way = if at(e1) == if un.kind == "cone" { -1.0 } else { 1.0 } { 1.0 } else { -1.0 };
    let rip = if closed {
        match f.get("rip") {
            Some(Value::Array(_)) if v::len(radial(v3(f.get("rip")))) > tol => angle_of(v3(f.get("rip"))),
            _ => 0.0,
        }
    } else {
        0.0
    };
    let gap0 = cov.1.first().copied().unwrap_or([0.0, 0.0]);
    let start = if closed {
        rip + way * slot / 2.0
    } else if way > 0.0 {
        gap0[1]
    } else {
        gap0[0]
    };
    let er = v::add(v::mul(e1, js::cos(start)), v::mul(e2, js::sin(start)));
    let et = v::mul(v::cross(d, er), way);
    let nseg = js::max(1.0, (phi / step + 1e-6).floor());
    let cuts: Vec<Value> = sec
        .pieces
        .iter()
        .map(|p| {
            jv::obj(vec![
                ("a", p.a.to_json("travel")),
                ("b", other_json(&p.b)),
                ("s0", jv::num(p.s0)),
                ("len", jv::num(p.len)),
                ("corner", false.into()),
                ("theta", jv::num(p.theta)),
                ("ri", p.ri.map_or(Value::Null, jv::num)),
                ("al", p.al.clone().unwrap_or(Value::Null)),
            ])
        })
        .collect();
    let frame = if un.kind == "cone" {
        jv::obj(vec![("fo", jv::pt2([0.0, 0.0])), ("turn", jv::num(1.0))])
    } else {
        jv::obj(vec![
            ("fo", jv::pt2([0.0, 0.0])),
            ("across", jv::pt2([1.0, 0.0])),
            ("along", jv::pt2([0.0, 1.0])),
            ("y0", jv::num(0.0)),
            ("yd", jv::num(1.0)),
        ])
    };
    let mut piece = jv::obj(vec![
        ("k", "roll".into()),
        ("parent", Value::Null),
        ("g", g_json(&sr::RollG { o: axis0, a: d, er, et })),
        ("phi", jv::num(phi)),
        ("nseg", jv::num(nseg)),
        ("side", jv::num(side)),
        ("aDrawn", true.into()),
        ("aUp", true.into()),
        ("un", un.to_json()),
        ("total", jv::num(sec.total)),
        ("fid", f.get("id").cloned().unwrap_or(Value::Null)),
        ("name", f.get("name").cloned().unwrap_or(Value::Null)),
        ("frame", frame),
        ("cuts", Value::Array(cuts)),
        ("r", ed.st.get("r").cloned().unwrap_or(Value::Null)),
        ("ends", Value::Array(Vec::new())),
        ("size", jv::num(js::max(x0, x1) + len_l)),
        ("rollR", jv::num(inner / cos_a)),
    ]);
    if closed {
        jv::set(&mut piece, "tube", true.into());
        if !(gap > 0.0) {
            jv::set(&mut piece, "closed", true.into());
        }
    }
    let stored = ed.add(&piece);
    let mut tools: Vec<Tool> = Vec::new();
    if slot > 0.0 {
        let rr = js::max(x0, x1);
        let m = th + 1.0;
        let cs = CrossSection::square([slot * rr, sec.total + 2.0 * m], false).translate([-slot * rr, -m]);
        let sag = rr * (1.0 - js::cos(step / 2.0));
        let hm = js::max(0.2 * th, 2.0 * sag + 0.05);
        let cut = wrapped(ctx, &cs, -hm, th + hm, fc::fineness(js::min(x0, x1)), &|u, w, h| fc::wall_point(&stored, th, u / rr, w, h));
        if let Some(cut) = cut {
            let mut s = kernel::surf_other(&format!("{}.rip", js::str_of(f.get("id"))));
            jv::set(&mut s, "hold", true.into());
            tools.push(Tool { m: cut, op: "cut".into(), surfs: Some(Value::Array(vec![s])) });
        }
    }
    let mut info = jv::obj(vec![
        ("kind", un.kind.as_str().into()),
        ("t", jv::num(th)),
        ("closed", closed.into()),
        ("angle", jv::num(js::fixed_num(phi * 180.0 / core::f64::consts::PI, 4))),
    ]);
    if un.kind == "cone" {
        jv::set(&mut info, "r1", jv::num(js::fixed_num(un.s1, 4)));
        jv::set(&mut info, "r2", jv::num(js::fixed_num(un.s2, 4)));
        jv::set(&mut info, "sector", jv::num(js::fixed_num(phi * un.sin_a * 180.0 / core::f64::consts::PI, 4)));
    } else {
        jv::set(&mut info, "width", jv::num(js::fixed_num(phi * un.r, 4)));
        jv::set(&mut info, "length", jv::num(js::fixed_num(sec.total, 4)));
    }
    Ok((tools, info))
}

// ---------------------------------------------------------------- cut on the flat

fn p2s(a: &[P2]) -> Value {
    Value::Array(a.iter().map(|p| jv::pt2(*p)).collect())
}

fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// `FEATURES.sheetflatcut`: the closed loops of a sketch are read as flat pattern coordinates of one piece, mapped onto its wall
/// and cut through the thickness along the wall's normal.
pub fn sheet_flatcut(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    if !jv::truthy(f.get("sketch")) {
        return Err(t("sheet.flatcut.err.empty", &[]));
    }
    let base = state_for_ctx(ctx, f)?;
    let mut ed = crate::sheet_mesh::edit(&base, f);
    let th = jv::n(&ed.st, "t");
    let pieces = jv::arr(ed.st.get("pieces")).to_vec();
    let pc: Option<Value> = if jv::truthy(f.get("piece")) {
        pieces.iter().find(|p| jv::strict_eq(p.get("id"), f.get("piece")) && (jv::s(p, "k") == "roll" || jv::s(p, "k") == "panel")).cloned()
    } else {
        fc::flat_pieces(&ed.st).into_iter().next()
    };
    let Some(pc) = pc else { return Err(t("sheet.flatcut.err.piece", &[])) };
    if ctx.body.is_none() {
        return Err(t("sheet.flatcut.err.empty", &[]));
    }
    let (_, sk, _) = kernel::sketch_of(ctx, &js::str_of(f.get("sketch")))?;
    let cut = fc::drawn(&sk)?;
    let loops: Vec<Vec<P2>> = cut.loops.iter().map(|l| fc::divided(l, 1.0)).collect();
    let tool: Option<H> = if jv::s(&pc, "k") == "roll" {
        let radii: Vec<f64> = jv::arr(pc.get("cuts"))
            .iter()
            .flat_map(|c| [c.get("a"), c.get("b")])
            .flat_map(|s| {
                let s = s.unwrap_or(&Value::Null);
                let pt = |k: &str, i: usize| jv::as_num(jv::arr(s.get(k)).get(i)).unwrap_or(f64::NAN);
                if jv::s(s, "type") == "line" {
                    vec![pt("a", 0), pt("b", 0)]
                } else {
                    vec![pt("c", 0) + jv::n(s, "r"), pt("c", 0) - jv::n(s, "r")]
                }
            })
            .collect();
        let rr = js::max_of(radii.iter().copied());
        let rmin = js::max(th, js::min_of(radii.iter().copied()));
        let phi_pc = jv::n(&pc, "phi");
        let open = TAU - phi_pc;
        let rp = RollPiece::from_json(&pc);
        let param: Vec<Vec<P2>> = loops.iter().map(|l| l.iter().map(|p| sr::roll_unflat(&rp, *p)).collect()).collect();
        if jv::truthy(pc.get("tube")) {
            let slack = 1e-7;
            if param.iter().any(|l| l.iter().any(|q| q[0] < -slack || q[0] > phi_pc + slack)) {
                return Err(t("sheet.flatcut.err.seam", &[]));
            }
        }
        // trimmed to the piece's own angle and length, with a little over so that the cut goes clean through an edge
        let over = js::max(0.0, js::min(0.5 / rr, open / 3.0));
        let m = th + 0.5;
        let total = jv::n(&pc, "total");
        let domain = CrossSection::square([(phi_pc + 2.0 * over) * rr, total + 2.0 * m], false).translate([-over * rr, -m]);
        let scaled: Vec<Vec<P2>> = param.iter().map(|l| l.iter().map(|q| [q[0] * rr, q[1]]).collect()).collect();
        let Some(reg) = fc::region(&scaled) else { return Err(t("sheet.flatcut.err.off", &[])) };
        let cs = reg.intersect(&domain);
        let sag = rr * (1.0 - js::cos(phi_pc / jv::n(&pc, "nseg") / 2.0));
        let hm = js::max(0.2 * th, 2.0 * sag + 0.05);
        wrapped(ctx, &cs, -hm, th + hm, fc::fineness(rmin), &|u, w, h| fc::wall_point(&pc, th, u / rr, w, h))
    } else {
        let flat = pc.get("flat").cloned().unwrap_or(Value::Null);
        let p2 = |k: &str| {
            let a = jv::arr(flat.get(k));
            [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
        };
        let (fo, fx, fy) = (p2("fo"), p2("fx"), p2("fy"));
        let local: Vec<Vec<P2>> = loops
            .iter()
            .map(|l| {
                l.iter()
                    .map(|p| {
                        let q = [p[0] - fo[0], p[1] - fo[1]];
                        [dot2(q, fx), dot2(q, fy)]
                    })
                    .collect()
            })
            .collect();
        let rg: Vec<Vec<P2>> = jv::arr(pc.get("region"))
            .iter()
            .map(|l| {
                jv::arr(Some(l))
                    .iter()
                    .map(|q| {
                        [jv::as_num(jv::arr(Some(q)).first()).unwrap_or(f64::NAN), jv::as_num(jv::arr(Some(q)).get(1)).unwrap_or(f64::NAN)]
                    })
                    .collect()
            })
            .collect();
        let own = CrossSection::new(&rg, FillRule::EvenOdd).offset(0.05, JoinType::Miter, 2.0, 0);
        let Some(reg) = fc::region(&local) else { return Err(t("sheet.flatcut.err.off", &[])) };
        let cs = reg.intersect(&own);
        let hm = 0.2 * th;
        let (po, px, py, pn) = (v3(pc.get("o")), v3(pc.get("x")), v3(pc.get("y")), v3(pc.get("nB")));
        wrapped(ctx, &cs, -hm, th + hm, 1e6, &|a, b, h| v::add(po, v::add(v::mul(px, a), v::add(v::mul(py, b), v::mul(pn, h)))))
    };
    let Some(tool) = tool.filter(|x| !x.is_empty()) else { return Err(t("sheet.flatcut.err.off", &[])) };
    let before = ctx.body.clone().ok_or_else(|| t("sheet.flatcut.err.empty", &[]))?;
    let after: Manifold = before.subtract(&tool);
    if !(before.volume() - after.volume() > 1e-9 * js::max(1.0, before.volume())) {
        return Err(t("sheet.flatcut.err.off", &[]));
    }
    if after.decompose_count() > before.decompose_count() {
        return Err(t("sheet.flatcut.err.apart", &[]));
    }
    let mut cuts = jv::arr(ed.st.get("flatCuts")).to_vec();
    cuts.push(jv::obj(vec![
        ("piece", pc.get("id").cloned().unwrap_or(Value::Null)),
        ("fid", f.get("id").cloned().unwrap_or(Value::Null)),
        ("circles", Value::Array(cut.circles.iter().map(|(c, r)| jv::obj(vec![("c", jv::pt2(*c)), ("r", jv::num(*r))])).collect())),
        ("lines", Value::Array(cut.lines.iter().map(|(a, b)| Value::Array(vec![jv::pt2(*a), jv::pt2(*b)])).collect())),
        ("corners", p2s(&cut.corners)),
    ]));
    jv::set(&mut ed.st, "flatCuts", Value::Array(cuts));
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    let warning = join_warnings(&[]);
    let mut s = kernel::surf_other(&format!("{}.cut", js::str_of(f.get("id"))));
    jv::set(&mut s, "hold", true.into());
    let name = if jv::truthy(pc.get("name")) {
        pc.get("name").cloned().unwrap_or(Value::Null)
    } else {
        pc.get("id").cloned().unwrap_or(Value::Null)
    };
    let info = jv::obj(vec![("flatcut", jv::obj(vec![("loops", jv::unum(cut.loops.len())), ("piece", name)]))]);
    Ok(Out {
        tools: Some(vec![Tool { m: tool, op: "cut".into(), surfs: Some(Value::Array(vec![s])) }]),
        warning,
        info: Some(info),
        ..Out::default()
    })
}
