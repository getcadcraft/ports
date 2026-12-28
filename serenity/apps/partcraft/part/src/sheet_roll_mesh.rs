//! sheet-roll.js `installSheetRoll` (0.16 MW.1430): `FEATURES.sheetroll`, a contour roll: a drawn section turned about an
//! axis, alone (an axis of its own) or joined to a straight edge of the sheet.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, Ctx, FR, H, Out, Tool};
use crate::sheet_mesh::{
    RMIN, allowance, body_json, edit, need_body, new_state, picked_edge, relief, seg_count, state_for_ctx, store as sheet_store,
    straight_edge, sweep,
};
use crate::sheet_roll::{self as sr, Piece, RollG, RollPiece, Section, Unroll};
use crate::sketch;
use crate::spline::P2;
use crate::vec::{self as v, V3};
use serde_json::Value;
use std::cell::RefCell;

const TAU: f64 = core::f64::consts::TAU;
const DEG: f64 = core::f64::consts::PI / 180.0;

fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cr2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn len2(a: P2) -> f64 {
    js::hypot2(a[0], a[1])
}
fn unit2(a: P2) -> P2 {
    let l = len2(a);
    mul2(a, 1.0 / if l == 0.0 || l.is_nan() { 1.0 } else { l })
}
fn left2(a: P2) -> P2 {
    [-a[1], a[0]]
}
fn mul2(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}
fn n4(x: f64) -> F {
    F::N(js::fixed_num(x, 4))
}
fn sgn(x: f64) -> f64 {
    let s = js::sign(x);
    if s == 0.0 || s.is_nan() { 1.0 } else { s }
}

/// `say(fn)`: a roll error becomes the feature's message.
fn say<T>(r: Result<T, sr::RollErr>) -> FR<T> {
    r.map_err(|e| {
        let vars: Vec<(&str, F)> = e.params.iter().map(|(k, x)| (k.as_str(), x.clone())).collect();
        t(&format!("sheet.roll.err.{}", e.code), &vars)
    })
}

struct Built {
    piece: Value,
    sec: Section,
    un: Unroll,
    phi: f64,
    solid: H,
    surfs: Vec<Value>,
}

struct BuildArgs {
    g: RollG,
    chain: Vec<Piece>,
    side: f64,
    a_drawn: bool,
    left: bool,
    parent: Option<String>,
    joined: bool,
}

/// The other face of a section piece as the JS keeps it: a line `{ type, a, b }`, an arc `{ type, c, r, a, b, a0, sw }`.
pub(crate) fn other_json(p: &Piece) -> Value {
    if p.arc {
        jv::obj(vec![
            ("type", "arc".into()),
            ("c", jv::pt2(p.c)),
            ("r", jv::num(p.r)),
            ("a", jv::pt2(p.a)),
            ("b", jv::pt2(p.b)),
            ("a0", jv::num(p.a0)),
            ("sw", jv::num(p.sw)),
        ])
    } else {
        jv::obj(vec![("type", "line".into()), ("a", jv::pt2(p.a)), ("b", jv::pt2(p.b))])
    }
}

pub(crate) fn g_json(g: &RollG) -> Value {
    jv::obj(vec![("o", jv::pt3(g.o)), ("a", jv::pt3(g.a)), ("er", jv::pt3(g.er)), ("et", jv::pt3(g.et))])
}

/// `build(ctx, f, st, o)`: the sheet piece of a section turned round an axis, its solid and its face names.
fn build(ctx: &mut Ctx, f: &Value, st: &Value, o: &BuildArgs, warnings: &mut Vec<String>) -> FR<Built> {
    let g = o.g;
    let th = jv::n(st, "t");
    let r3 = js::max(jv::n(st, "r"), RMIN * th);
    let res = ctx.resolution_or64();
    let angle = jv::n(f, "angle");
    let full = angle >= 360.0 - 1e-9;
    let gap = jv::n(f, "gap");
    if full && !(gap > 0.0) {
        return Err(t("sheet.roll.err.no_gap", &[]));
    }
    let warn = RefCell::new(std::mem::take(warnings));
    let st_ref = st.clone();
    let allow = |theta: f64, r: f64| allowance(&st_ref, theta, r, &mut warn.borrow_mut(), None);
    let result = (|| -> FR<(Section, Unroll, f64)> {
        let drawn = say(sr::fillet_chain(&o.chain, o.side, r3, th))?;
        let sec = say(sr::thick_section(&drawn, o.side, th, jv::n(st, "k"), &allow, res))?;
        let mode = js::str_of(f.get("unroll"));
        let unroll = |theta: f64| say(sr::unroll_of(&sec, &mode, jv::n(f, "unrollR"), jv::n(f, "unrollL"), theta, th, &allow));
        let mut phi = angle * DEG;
        let mut un = unroll(phi)?;
        if full {
            // the seam gap, at the neutral layer the flat is measured on
            if !(gap < core::f64::consts::PI * un.r) {
                return Err(t("sheet.roll.err.gap", &[("gap", n4(gap))]));
            }
            phi = TAU - gap / un.r;
            un = unroll(phi)?;
        }
        Ok((sec, un, phi))
    })();
    *warnings = warn.into_inner();
    let (sec, un, phi) = result?;
    let nseg = seg_count(phi, res);
    let eps = 2e-5 * js::max(1.0, th);
    let last_x = sec.lp.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    let back = if o.joined { eps } else { 0.0 };
    let steps = nseg + if back != 0.0 { 1.0 } else { 0.0 };
    let map = |x: f64, y: f64, i: f64| -> V3 {
        let k = i - if back != 0.0 { 1.0 } else { 0.0 };
        if k < 0.0 {
            return v::add(sr::space(&g, 0.0, x, y), v::mul(g.et, -back));
        }
        sr::space(&g, phi * k / nseg, x, y)
    };
    let solid = sweep(ctx, &sec.lp, steps, &map, o.left)?;

    // the faces, by name
    let fid = js::str_of(f.get("id"));
    let nm = |k: &str| format!("{fid}.side:{k}");
    let on_axis = |y: f64| v::add(g.o, v::mul(g.a, y));
    let surf_of = |name: &str, s: &Piece| -> Value {
        if s.arc {
            return kernel::surf_torus(name, on_axis(s.c[1]), g.a, js::abs(s.c[0]), s.r);
        }
        if js::abs(s.b[0] - s.a[0]) <= 1e-9 {
            return kernel::surf_cylinder(name, g.o, g.a, s.a[0]);
        }
        if js::abs(s.b[1] - s.a[1]) <= 1e-9 {
            return kernel::surf_plane(name, g.a, on_axis(s.a[1]));
        }
        let slope = (s.b[0] - s.a[0]) / (s.b[1] - s.a[1]);
        let ya = s.a[1] - s.a[0] / slope;
        kernel::surf_cone(name, on_axis(ya), if slope > 0.0 { g.a } else { v::mul(g.a, -1.0) }, js::abs(slope))
    };
    let mut surfs: Vec<Value> = Vec::new();
    for (i, p) in sec.pieces.iter().enumerate() {
        let (first, second) = if o.a_drawn { ("in", "out") } else { ("out", "in") };
        surfs.push(surf_of(&nm(&format!("{first}{i}")), &p.a));
        surfs.push(surf_of(&nm(&format!("{second}{i}")), &p.b));
    }
    if let (Some(p0), Some(p1)) = (sec.pieces.first(), sec.pieces.last()) {
        let line = |a: P2, b: P2| Piece { a, b, ..Piece::default() };
        surfs.push(surf_of(&nm("edge0"), &line(p0.a.a, p0.b.a)));
        surfs.push(surf_of(&nm("edge1"), &line(p1.a.b, p1.b.b)));
    }
    let (_, et0) = sr::spin(&g, 0.0);
    let (_, et1) = sr::spin(&g, phi);
    surfs.push(kernel::surf_plane(&format!("{fid}.start"), et0, g.o));
    surfs.push(kernel::surf_plane(&format!("{fid}.end"), et1, g.o));

    let cuts: Vec<Value> = sec
        .pieces
        .iter()
        .map(|p| {
            jv::obj(vec![
                ("a", p.a.to_json("travel")),
                ("b", other_json(&p.b)),
                ("s0", jv::num(p.s0)),
                ("len", jv::num(p.len)),
                ("corner", p.corner.into()),
                ("theta", jv::num(p.theta)),
                ("ri", p.ri.map_or(Value::Null, jv::num)),
                ("al", p.al.clone().unwrap_or(Value::Null)),
            ])
        })
        .collect();
    let max_abs_y = sec.lp.iter().map(|p| js::abs(p[1])).fold(f64::NEG_INFINITY, f64::max);
    let mut roll_r = f64::INFINITY;
    for p in &sec.pieces {
        if !p.a.arc {
            if p.nx > 1e-9 {
                for q in [p.a.a, p.a.b, p.b.a, p.b.b] {
                    roll_r = js::min(roll_r, q[0] / p.nx);
                }
            }
        } else if !p.corner {
            roll_r = js::min(roll_r, p.ri.unwrap_or(f64::NAN));
        }
    }
    let piece = jv::obj(vec![
        ("k", "roll".into()),
        ("parent", o.parent.clone().map_or(Value::Null, Value::String)),
        ("g", g_json(&g)),
        ("phi", jv::num(phi)),
        ("nseg", jv::num(nseg)),
        ("side", jv::num(o.side)),
        ("aDrawn", o.a_drawn.into()),
        ("un", un.to_json()),
        ("total", jv::num(sec.total)),
        ("frame", Value::Null),
        ("fid", f.get("id").cloned().unwrap_or(Value::Null)),
        ("name", f.get("name").cloned().unwrap_or(Value::Null)),
        ("cuts", Value::Array(cuts)),
        ("r", st.get("r").cloned().unwrap_or(Value::Null)),
        ("ends", Value::Array(Vec::new())),
        ("size", jv::num(last_x + max_abs_y)),
        ("rollR", jv::num(roll_r)),
    ]);
    Ok(Built { piece, sec, un, phi, solid, surfs })
}

/// `endWalls(st, piece, sec, atStart)`: the straight stretches of face A at the two ends, as walls a flange or a hem can take.
fn end_walls(ed: &mut crate::sheet_mesh::Edit, stored: &Value, sec: &Section, at_start: bool) {
    let g = RollG::from_json(stored.get("g").unwrap_or(&Value::Null));
    let rp = RollPiece::from_json(stored);
    let phi_end = jv::n(stored, "phi");
    let a_drawn = jv::truthy(stored.get("aDrawn"));
    let id = js::str_of(stored.get("id"));
    let a_up = stored.get("aUp").cloned().unwrap_or(Value::Null);
    let mut ends: Vec<Value> = Vec::new();
    let mut runs: Vec<(f64, f64)> = Vec::new();
    if at_start {
        runs.push((0.0, -1.0));
    }
    runs.push((phi_end, 1.0));
    for (phi, sense) in runs {
        let (er, et) = sr::spin(&g, phi);
        for (i, p) in sec.pieces.iter().enumerate() {
            if p.a.arc {
                continue;
            }
            let (face, other) = if a_drawn { (&p.a, &p.b) } else { (&p.b, &p.a) };
            let p0 = sr::space(&g, phi, face.a[0], face.a[1]);
            let p1 = sr::space(&g, phi, face.b[0], face.b[1]);
            let u = v::mul(et, sense);
            let n2 = unit2(left2(sub2(face.b, face.a)));
            let s = sgn(dot2(sub2(face.a, other.a), n2));
            let vv = v::norm(v::add(v::mul(er, n2[0] * s), v::mul(g.a, n2[1] * s)));
            let x = v::norm(v::sub(p1, p0));
            let nb = v::mul(vv, -1.0);
            let y = u;
            let o0 = sr::roll_flat(&rp, phi, p.s0);
            let o1 = sr::roll_flat(&rp, phi, p.s0 + p.len);
            let past = sr::roll_flat(&rp, phi + sense * 1e-4, p.s0);
            let fx = unit2(sub2(o1, o0));
            let fy = unit2(sub2(past, o0));
            ends.push(jv::obj(vec![
                ("p0", jv::pt3(p0)),
                ("p1", jv::pt3(p1)),
                ("u", jv::pt3(u)),
                ("v", jv::pt3(vv)),
                (
                    "panel",
                    jv::obj(vec![
                        ("id", format!("{id}:w{i}{}", if sense > 0.0 { "e" } else { "s" }).into()),
                        ("k", "wall".into()),
                        ("o", jv::pt3(p0)),
                        ("x", jv::pt3(x)),
                        ("y", jv::pt3(y)),
                        ("nB", jv::pt3(nb)),
                        ("flat", jv::obj(vec![("fo", jv::pt2(o0)), ("fx", jv::pt2(fx)), ("fy", jv::pt2(fy))])),
                        ("aUp", a_up.clone()),
                    ]),
                ),
            ]));
        }
    }
    if let Some(Value::Array(pieces)) = ed.st.get_mut("pieces") {
        if let Some(last) = pieces.iter_mut().find(|p| jv::is_str(p.get("id"), &id)) {
            jv::set(last, "ends", Value::Array(ends));
        }
    }
}

fn roll_info(b: &Built) -> Value {
    jv::obj(vec![(
        "roll",
        jv::obj(vec![
            ("kind", b.un.kind.as_str().into()),
            ("angle", jv::num(b.phi / DEG)),
            ("radius", jv::num(b.un.mark_r)),
            ("unrolled", if b.un.kind == "cone" { Value::Null } else { jv::num(b.phi * b.un.r) }),
            ("developed", jv::num(b.sec.total)),
            ("stretch", jv::num(b.un.stretch)),
            ("shrink", jv::num(b.un.shrink)),
            ("corners", jv::unum(b.sec.pieces.iter().filter(|p| p.corner).count())),
        ]),
    )])
}

/// `axisOf(ctx, f, sk, frame)`: the axis of a roll that stands alone: a centre line of its sketch, a reference axis, or a
/// straight edge → `(o, d)` in space.
fn axis_of(ctx: &mut Ctx, f: &Value, sk: &Value, frame: &v::Frame) -> FR<(V3, V3)> {
    let axis = f.get("axis").filter(|x| !x.is_null());
    let Some(axis) = axis else {
        let l = sketch::entities(sk).iter().find(|e| jv::is_str(e.get("type"), "line") && jv::truthy(e.get("construction")));
        let Some(l) = l else { return Err(t("sheet.roll.err.axis", &[])) };
        let pt = |k: &str| {
            let p = sketch::point_xy(sk, &js::str_of(l.get(k))).unwrap_or([f64::NAN; 2]);
            v::to_world(frame, p[0], p[1])
        };
        let (a, b) = (pt("p1"), pt("p2"));
        return Ok((a, v::norm(v::sub(b, a))));
    };
    if jv::is_str(axis.get("kind"), "edge") {
        let b = need_body(ctx)?;
        let hit = crate::sheet_mesh::find_edge(&b.named.edges, axis.get("edge").unwrap_or(&Value::Null))
            .and_then(|i| b.named.edges.get(i).cloned());
        let Some(er) = hit else { return Err(t("sheet.roll.err.axis_gone", &[])) };
        if er.ty != "line" {
            return Err(t("sheet.roll.err.axis_straight", &[]));
        }
        return Ok((er.a, v::norm(v::sub(er.b, er.a))));
    }
    kernel::resolve_dir(axis, ctx)
}

/// `FEATURES.sheetroll`.
pub fn sheet_roll(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    if jv::truthy(f.get("edge")) { joined(f, ctx) } else { alone(f, ctx) }
}

fn alone(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    if !jv::truthy(f.get("sketch")) {
        return Err(t("sheet.roll.err.pick", &[]));
    }
    let (sk, frame) = {
        let (_, sk, frame) = kernel::sketch_of(ctx, &js::str_of(f.get("sketch")))?;
        (sk, frame)
    };
    let own = f.get("t").is_some();
    let base = if own { new_state(f, "bent", f) } else { state_for_ctx(ctx, f)? };
    let mut ed = edit(&base, f);
    let chain0 = say(sr::sketch_chain(&sk))?;
    let (axis_o, axis_d) = axis_of(ctx, f, &sk, &frame)?;
    // the axis lies in the sketch's plane
    let size = chain0.iter().flat_map(|p| [len2(p.a), len2(p.b)]).fold(1.0, f64::max);
    if js::abs(v::dot(axis_d, frame.n)) > 1e-6 || js::abs(v::dot(v::sub(axis_o, frame.o), frame.n)) > 1e-5 * size {
        return Err(t("sheet.roll.err.axis_plane", &[]));
    }
    let o2 = v::to_plane(&frame, axis_o);
    let d2 = [v::dot(axis_d, frame.x), v::dot(axis_d, frame.y)];
    let chain = say(sr::to_meridian(&chain0, o2, d2))?;
    // the frame of the turn: er from the axis towards the profile, a along it
    let a = v::norm(axis_d);
    let d = unit2(d2);
    let first_a = chain0.first().map_or([f64::NAN; 2], |p| p.a);
    let sample = sub2(first_a, o2);
    let sg = if cr2(d, sample) > 0.0 { 1.0 } else { -1.0 };
    let er = v::norm(v::add(v::mul(frame.x, -d[1] * sg), v::mul(frame.y, d[0] * sg)));
    let et = v::mul(v::cross(a, er), if jv::truthy(f.get("flip")) { -1.0 } else { 1.0 });
    let o = v::add(axis_o, v::mul(a, -v::dot(v::sub(axis_o, frame.o), a))); // the foot of the sketch origin on the axis
    let shift = v::dot(v::sub(o, axis_o), a);
    let moved: Vec<Piece> = chain
        .iter()
        .map(|p| {
            let mut q = p.clone();
            q.a = [p.a[0], p.a[1] - shift];
            q.b = [p.b[0], p.b[1] - shift];
            q.c = [p.c[0], p.c[1] - shift];
            q.mid = p.mid.map(|m| [m[0], m[1] - shift]);
            q
        })
        .collect();
    let side = sr::default_side(&moved) * if jv::truthy(f.get("reverse")) { -1.0 } else { 1.0 };
    let left = v::dot(v::cross(er, a), et) < 0.0; // (x, y, turn) left-handed: the sweep turns the section round
    let mut warnings: Vec<String> = Vec::new();
    // beside what the sheet already has in the flat
    let mut beside = 0.0f64;
    for p in jv::arr(ed.st.get("pieces")) {
        if jv::is_str(p.get("k"), "panel") && jv::truthy(p.get("region")) {
            let fl = p.get("flat");
            let pt = |k: &str| {
                let a = jv::arr(fl.and_then(|f| f.get(k)));
                [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
            };
            let (fo, fx, fy) = (pt("fo"), pt("fx"), pt("fy"));
            for l in jv::arr(p.get("region")) {
                for q in jv::arr(Some(l)) {
                    let qa = jv::arr(Some(q));
                    let (u, w) = (jv::as_num(qa.first()).unwrap_or(f64::NAN), jv::as_num(qa.get(1)).unwrap_or(f64::NAN));
                    beside = js::max(beside, fo[0] + u * fx[0] + w * fy[0] + 10.0);
                }
            }
        }
        if jv::is_str(p.get("k"), "roll") {
            for q in sr::roll_key_points(&RollPiece::from_json(p)) {
                beside = js::max(beside, q[0] + 10.0);
            }
        }
    }
    let st = ed.st.clone();
    let args = BuildArgs { g: RollG { o, a, er, et }, chain: moved, side, a_drawn: true, left, parent: None, joined: false };
    let made = build(ctx, f, &st, &args, &mut warnings)?;
    let mut piece = made.piece.clone();
    jv::set(&mut piece, "aUp", true.into());
    // seen from face A the pattern is not mirrored: (turn, developed) has the handedness of (et, the travel direction) there
    let first = &made.sec.pieces[0];
    let t0 = sr::dir_at(&first.a, 0.0);
    let tan0 = v::add(v::mul(er, t0[0]), v::mul(a, t0[1]));
    let nl = mul2(left2(t0), -side);
    let n_a = v::add(v::mul(er, nl[0]), v::mul(a, nl[1]));
    let m = if v::dot(v::cross(et, tan0), n_a) >= 0.0 { 1.0 } else { -1.0 };
    let frame_json = if made.un.kind == "cone" {
        let turn = -m * sgn(made.un.s2 - made.un.s1);
        let rr = js::max(js::abs(made.un.s1), js::abs(made.un.s2));
        jv::obj(vec![("fo", jv::pt2([if beside != 0.0 { beside + rr } else { 0.0 }, 0.0])), ("turn", jv::num(turn))])
    } else {
        jv::obj(vec![
            ("fo", jv::pt2([beside, 0.0])),
            ("across", jv::pt2([1.0, 0.0])),
            ("along", jv::pt2([0.0, 1.0])),
            ("y0", jv::num(0.0)),
            ("yd", jv::num(m)),
        ])
    };
    jv::set(&mut piece, "frame", frame_json);
    let stored = ed.add(&piece);
    end_walls(&mut ed, &stored, &made.sec, true);
    if own {
        jv::set(&mut ed.st, "kind", "bent".into());
    }
    let warning = sheet_store(&mut std::collections::HashMap::new(), f, &ed, &warnings);
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    Ok(Out {
        tools: Some(vec![Tool { m: made.solid.clone(), op: "add".into(), surfs: Some(Value::Array(made.surfs.clone())) }]),
        warning,
        info: Some(roll_info(&made)),
        ..Out::default()
    })
}

/// Joined to a straight edge: the edge's end face is the start of the roll; the axis stands `radius` out on the picked side.
fn joined(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let base = state_for_ctx(ctx, f)?;
    let mut ed = edit(&base, f);
    let b = need_body(ctx)?;
    let er = picked_edge(ctx.part, &b.named.edges, f.get("edge"))?;
    if er.ty != "line" {
        return Err(t("sheet.err.straight", &[]));
    }
    let edg = straight_edge(&ed.st, &body_json(&b), &er.to_json(), jv::truthy(f.get("flip")))?;
    let th = jv::n(&ed.st, "t");
    let rad = jv::n(f, "radius");
    if !(rad > 1e-9) {
        return Err(t("sheet.roll.err.radius", &[]));
    }
    let (aa, e, u, vv) = (v3(edg.get("A")), v3(edg.get("e")), v3(edg.get("u")), v3(edg.get("v")));
    let panel = edg.get("panel").cloned().unwrap_or(Value::Null);
    let ed_len = jv::n(&edg, "len");
    let g = RollG { o: v::add(aa, v::mul(vv, rad)), a: e, er: v::mul(vv, -1.0), et: u };
    // the section, x from the axis (the edge's face at `rad`, the other face at rad + t), y along the edge from A
    let mut chain: Vec<Piece>;
    let (mut o0, mut o1) = (0.0, 0.0);
    if jv::truthy(f.get("sketch")) {
        let (sk, frame) = {
            let (_, sk, frame) = kernel::sketch_of(ctx, &js::str_of(f.get("sketch")))?;
            (sk, frame)
        };
        let tol = 1e-4 * js::max(1.0, ed_len);
        let pts = say(sr::sketch_chain(&sk))?;
        let to = |q: P2| -> FR<P2> {
            let d = v::sub(v::to_world(&frame, q[0], q[1]), aa);
            if js::abs(v::dot(d, u)) > tol {
                return Err(t("sheet.roll.err.sketch_plane", &[]));
            }
            Ok([rad - v::dot(d, vv), v::dot(d, e)])
        };
        let mut mapped: Vec<Piece> = Vec::new();
        for p in &pts {
            let mut q = p.clone();
            q.a = to(p.a)?;
            q.b = to(p.b)?;
            if p.arc {
                q.c = to(p.c)?;
                q.mid = match p.mid {
                    Some(m) => Some(to(m)?),
                    None => None,
                };
            }
            mapped.push(q);
        }
        chain = mapped;
        // its first line lies in the sheet at the edge: along it, on one of the two faces
        let on_sheet = |p: &Piece| {
            !p.arc
                && js::abs(p.a[0] - p.b[0]) <= tol
                && (js::abs(p.a[0] - rad) <= tol || js::abs(p.a[0] - rad - th) <= tol)
                && js::min(p.a[1], p.b[1]) >= -tol
                && js::max(p.a[1], p.b[1]) <= ed_len + tol
        };
        if !chain.first().is_some_and(on_sheet) {
            let rev: Vec<Piece> = chain
                .iter()
                .rev()
                .map(|p| {
                    let mut q = p.clone();
                    q.a = p.b;
                    q.b = p.a;
                    q
                })
                .collect();
            if !rev.first().is_some_and(on_sheet) {
                return Err(t("sheet.roll.err.first_line", &[]));
            }
            chain = rev;
        }
        if chain.iter().any(|p| js::min(p.a[0], p.b[0]) <= 1e-6) {
            return Err(t("sheet.roll.err.crosses", &[]));
        }
    } else {
        let offs = jv::arr(f.get("offsets"));
        o0 = jv::as_num(offs.first()).unwrap_or(f64::NAN);
        o1 = jv::as_num(offs.get(1)).unwrap_or(f64::NAN);
        if !(ed_len - o0 - o1 > 1e-6) {
            return Err(t("sheet.err.offsets", &[("len", n4(ed_len))]));
        }
        chain = vec![Piece { a: [rad, o0], b: [rad, ed_len - o1], ..Piece::default() }];
    }
    // the drawn face starts in one face of the sheet; the thickness goes into the sheet's own
    let first = chain[0].clone();
    let dy = sgn(first.b[1] - first.a[1]);
    let on_v = js::abs(first.a[0] - rad) <= 1e-3;
    let side = (if on_v { 1.0 } else { -1.0 }) * -dy; // left of +y is -x
    let a_is_v = v::dot(vv, v3(panel.get("nB"))) < 0.0; // face A is the picked face
    let a_drawn = a_is_v == on_v;
    let mut warnings: Vec<String> = Vec::new();
    let left = v::dot(v::cross(g.er, g.a), g.et) < 0.0;
    let st = ed.st.clone();
    let args = BuildArgs { g, chain, side, a_drawn, left, parent: Some(js::str_of(panel.get("id"))), joined: true };
    let made = build(ctx, f, &st, &args, &mut warnings)?;
    let mut piece = made.piece.clone();
    let (po, px, py) = (v3(panel.get("o")), v3(panel.get("x")), v3(panel.get("y")));
    let fl = panel.get("flat");
    let ptf = |k: &str| {
        let a = jv::arr(fl.and_then(|f| f.get(k)));
        [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
    };
    let (pfo, pfx, pfy) = (ptf("fo"), ptf("fx"), ptf("fy"));
    let flat_at = |p: V3| -> P2 {
        let d = v::sub(p, po);
        let (x, y) = (v::dot(d, px), v::dot(d, py));
        [pfo[0] + x * pfx[0] + y * pfy[0], pfo[1] + x * pfx[1] + y * pfy[1]]
    };
    let lin_of = |d: V3| -> P2 {
        let (x, y) = (v::dot(d, px), v::dot(d, py));
        [x * pfx[0] + y * pfy[0], x * pfx[1] + y * pfy[1]]
    };
    let sa = if a_is_v { aa } else { v::sub(aa, v::mul(vv, th)) };
    jv::set(&mut piece, "aUp", panel.get("aUp").cloned().unwrap_or(Value::Null));
    jv::set(
        &mut piece,
        "frame",
        jv::obj(vec![
            ("fo", jv::pt2(flat_at(sa))),
            ("across", jv::pt2(lin_of(u))),
            ("along", jv::pt2(lin_of(e))),
            ("y0", jv::num(first.a[1])),
            ("yd", jv::num(dy)),
        ]),
    );
    let stored = ed.add(&piece);
    end_walls(&mut ed, &stored, &made.sec, false);
    let mut tools: Vec<Tool> = Vec::new();
    if !jv::truthy(f.get("sketch")) && jv::is_str(f.get("relief"), "rect") {
        let w = jv::n(f, "reliefWidth");
        let sr_ = jv::n(&ed.st, "r");
        if o0 > 1e-9 {
            tools.extend(relief(ctx, f, &ed.st, &edg, js::max(0.0, o0 - w), o0, sr_, 0));
        }
        if o1 > 1e-9 {
            tools.extend(relief(ctx, f, &ed.st, &edg, ed_len - o1, js::min(ed_len, ed_len - o1 + w), sr_, 1));
        }
    }
    let warning = sheet_store(&mut std::collections::HashMap::new(), f, &ed, &warnings);
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    tools.push(Tool { m: made.solid.clone(), op: "add".into(), surfs: Some(Value::Array(made.surfs.clone())) });
    let mut info = roll_info(&made);
    jv::set(&mut info, "edgeLen", jv::num(ed_len));
    Ok(Out { tools: Some(tools), warning, info: Some(info), ..Out::default() })
}
