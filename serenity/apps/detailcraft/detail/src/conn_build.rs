//! connections.js, 0.17.0: the builders that came with clip angles, seated beams and moment connections, and the parts the other builders
//! now share with them: the support a beam end bears on (a column's flange or web, or a girder's web), the copes that let a beam past a girder's
//! flanges, flange grooves, a haunch under an end plate, and the plate in a tube's end. The end plate and the shear tab of 0.17 are here too
//! (`build_end_plate_017`, `build_shear_tab_017`); `connections.rs` keeps the 0.16 ones for the callers that still read that release.

use crate::bolt_limits::{en_edge, en_min};
use crate::conn_rules::{column_face, groove_of, groove_problems, square_to};
use crate::connections::{
    Bolt, Draft, Drafts, MAX_N, Made, MemberBevel, MemberCut, PlateDraft, Setback, TOL, WHole, Weld, WeldX, ceil5, column_stiffeners, fail,
    fs, is_vertical, num1, uniq,
};
use crate::geom::{V3, add, cross, dot, frame, len, mul, norm, sub};
use crate::i18n::{F, t, t0};
use crate::js::{Obj, atan2, max, min, round, sign};
use crate::profiles::{P, get_profile_str, plate_name as pl};
use crate::state::{Conn, Cut};
use serde_json::{Value, json};
use std::f64::consts::PI;

/// A setting as the builder reads it: the connection's own, else the kind's default (the JS spreads the defaults under an end plate's
/// params; the other kinds have every setting but the ones left out while at their default, and those defaults are 0), else 0.
fn pn(c: &Conn, k: &str) -> f64 {
    let v = c.p(k);
    if !v.is_nan() {
        return v;
    }
    crate::connections::defaults_ref(&c.kind)
        .and_then(|d| d.get(k))
        .and_then(Value::as_f64)
        .or_else(|| crate::state::extra_params(&c.kind).iter().find(|(x, _, _)| *x == k).and_then(|(_, d, _)| d.as_f64()))
        .unwrap_or(0.0)
}
/// A truthy-or-zero: `p.k || 0`.
fn z(v: f64) -> f64 {
    if v.is_nan() { 0.0 } else { v }
}
fn big(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}
fn pj(a: V3) -> Value {
    json!([a[0], a[1], a[2]])
}
fn v2(p: &[[f64; 3]]) -> Value {
    Value::Array(p.iter().map(|q| json!([q[0] + 0.0, q[1] + 0.0, q[2] + 0.0])).collect())
}

/// The part of the girder a beam end meets: how far its flanges reach (`half`), its clear height between the flanges' fillets `[lo, hi]` from the
/// beam's center line, and whether the beam's flanges would run into them.
#[derive(Clone, Copy, Debug)]
pub struct Girder {
    pub half: f64,
    pub lo: f64,
    pub hi: f64,
    pub r: f64,
    pub hit_top: bool,
    pub hit_bottom: bool,
}
/// What `supportFace` gives: the face's outward normal, its distance from the reference line, whether it is a web, and the girder if it is one.
#[derive(Clone, Copy, Debug)]
pub struct Support {
    pub n: V3,
    pub off: f64,
    pub on_web: bool,
    pub girder: Option<Girder>,
}

/// `supportFace(conn, B, C, dir)`: the face a beam end bears on. A column's flange or web; a girder's web, with how far its flanges reach and its
/// clear height there. Err: the key of what is wrong.
pub fn support_face(conn: &Conn, b: &Draft, c: &Draft, dir: V3) -> Result<Support, &'static str> {
    let n0 = b.m.at(&conn.end);
    let (fc, cp) = (&c.frame, &c.profile);
    let away_h = norm([dir[0], dir[1], 0.0]);
    if len(away_h) < 0.5 {
        return Err("conn.err.st-vertical-beam");
    }
    if c.m.kind == "beam" {
        if fc.x[2].abs() > 0.02 || fc.v[2].abs() < 0.9998 {
            return Err("conn.err.gd-level");
        }
        let k = dot(sub(n0, fc.o), fc.x);
        let off = sub(n0, add(fc.o, mul(fc.x, k)));
        if crate::js::hypot(off[0], off[1]) > TOL || k < 0.0 || k > fc.len {
            return Err("conn.err.gd-off");
        }
        let sg = sign(dot(away_h, fc.u));
        let n = mul(fc.u, if sg == 0.0 || sg.is_nan() { 1.0 } else { sg });
        let mid = fc.o[2] + fc.x[2] * k + c.voff * fc.v[2] - (n0[2] + b.voff * b.frame.v[2]);
        let r = if big(cp.r()) { cp.r() } else { 10.0 };
        let (top, bottom, h) = (mid + cp.d() / 2.0, mid - cp.d() / 2.0, b.profile.depth / 2.0);
        if -h > top - cp.tf() || h < bottom + cp.tf() {
            return Err("conn.err.gd-height");
        }
        return Ok(Support {
            n,
            off: cp.tw() / 2.0,
            on_web: true,
            girder: Some(Girder {
                half: cp.bf() / 2.0,
                lo: bottom + cp.tf() + r,
                hi: top - cp.tf() - r,
                r,
                hit_top: h > top - cp.tf() - 5.0,
                hit_bottom: -h < bottom + cp.tf() + 5.0,
            }),
        });
    }
    if !is_vertical(&c.m) {
        return Err("conn.err.column-not-vertical");
    }
    let z0 = min(c.m.start[2], c.m.end[2]);
    let z1 = max(c.m.start[2], c.m.end[2]);
    if (n0[0] - c.m.start[0]).abs() > TOL || (n0[1] - c.m.start[1]).abs() > TOL || n0[2] < z0 - TOL || n0[2] > z1 + TOL {
        return Err("conn.err.beam-off-column");
    }
    let (dv, du) = (dot(away_h, fc.v), dot(away_h, fc.u));
    let on_web = du.abs() > dv.abs();
    Ok(Support {
        n: if on_web { mul(fc.u, sign(du)) } else { mul(fc.v, sign(dv)) },
        off: if on_web { cp.tw() / 2.0 } else { cp.d() / 2.0 },
        on_web,
        girder: None,
    })
}

/// What `copesAt` gives: the copes and what is left of the beam's web, from its center line.
pub struct Copes {
    pub cuts: Vec<Cut>,
    pub lo: f64,
    pub hi: f64,
}
/// `copesAt(conn, B, S, dir, stop, gap)`: the copes that let a beam past its girder's flanges. `stop`: where the beam ends, along it.
pub fn copes_at(conn: &Conn, b: &Draft, sp: &Support, dir: V3, stop: f64, gap: f64) -> Copes {
    let bp = &b.profile;
    let Some(g) = sp.girder else { return Copes { cuts: vec![], lo: f64::NAN, hi: f64::NAN } };
    let h = bp.depth / 2.0;
    let cos_a = dot(dir, sp.n);
    let edge = crate::js::max_of([-1.0, 1.0].map(|sg| (g.half + gap - dot(mul(b.frame.u, sg * bp.width / 2.0), sp.n)) / cos_a));
    let mut lo = -h + bp.tf() + bp.r_or0();
    let mut hi = h - bp.tf() - bp.r_or0();
    let mut cuts = Vec::new();
    let length = ceil5(edge - stop);
    let cope =
        |side: &str, depth: f64| Cut { kind: "cope".into(), end: conn.end.clone(), side: side.into(), length, depth, ..Cut::default() };
    if g.hit_top {
        let depth = ceil5(h - g.hi);
        cuts.push(cope("top", depth));
        hi = h - depth;
    }
    if g.hit_bottom {
        let depth = ceil5(g.lo + h);
        cuts.push(cope("bottom", depth));
        lo = -h + depth;
    }
    Copes { cuts, lo, hi }
}

fn weld_of(w: &Value, conn: &Conn, between: [String; 2], length: f64, wh: String) -> Weld {
    let kind = if w.get("kind").and_then(Value::as_str) == Some("pjp") { "pjp" } else { "cjp" };
    Weld {
        conn: Some(conn.id.clone()),
        stair: None,
        kind,
        size: w.get("size").and_then(Value::as_f64).unwrap_or(0.0),
        between,
        length,
        r#where: wh,
        all_round: false,
        open: false,
        both: false,
        groove: w.get("groove").cloned(),
        pending: w.get("pending").and_then(Value::as_bool).unwrap_or(false),
        x: WeldX::default(),
    }
}
fn fillet(conn: &Conn, size: f64, between: [String; 2], length: f64, wh: String) -> Weld {
    Weld {
        conn: Some(conn.id.clone()),
        stair: None,
        kind: "fillet",
        size,
        between,
        length,
        r#where: wh,
        all_round: false,
        open: false,
        both: false,
        groove: None,
        pending: false,
        x: WeldX::default(),
    }
}
fn plate_draft(
    key: String,
    role: String,
    profile_name: String,
    material: String,
    start: V3,
    end: V3,
    rotation: f64,
    attach: Option<String>,
) -> PlateDraft {
    PlateDraft {
        key,
        role,
        profile_name,
        material,
        start,
        end,
        rotation,
        attach_to: attach,
        loose: false,
        outline: None,
        preps: Vec::new(),
        kind: None,
    }
}

/// What `flangeGrooves` gives: the welds, and how the member's end is cut.
pub struct Grooves {
    pub welds: Vec<Weld>,
    pub bevel: Value,
}
/// `flangeGrooves(conn, p, member, plateKey, prof, out, where, problems)`: an I member's end welded to a plate with a groove at each flange and
/// fillets on the web, in place of the fillet all round. `out(sg)`: the way a flange's bevel opens, away from the member's middle.
#[allow(clippy::too_many_arguments)]
pub fn flange_grooves(
    conn: &Conn,
    p: &Value,
    member: &str,
    plate_key: &str,
    prof: &P,
    out: &dyn Fn(f64) -> V3,
    wh: &str,
    problems: &mut Vec<String>,
) -> Grooves {
    let g = groove_of(p, "f", prof.tf());
    let between = [member.to_string(), plate_key.to_string()];
    groove_problems(p, "f", &g, prof.tf(), problems);
    let mut bevel = json!({ "kind": g.weld["kind"], "angle": g.bevel, "depth": g.depth });
    if g.dbl {
        bevel["double"] = json!(true);
    }
    let mut welds = Vec::new();
    for sg in [1.0, -1.0] {
        let mut w = weld_of(&g.weld, conn, between.clone(), prof.bf(), t0(wh));
        w.x.open_dir = Some(out(sg));
        w.x.zone = Some(sg);
        welds.push(w);
    }
    let wsize = z(pn(conn, "weld"));
    let mut web = fillet(conn, pn(conn, "weld"), between, 2.0 * (prof.d() - 2.0 * prof.tf()), t0("conn.weld.f-web"));
    web.both = true;
    web.x.zone = Some(0.0);
    if wsize == 0.0 {
        web.pending = true;
    }
    welds.push(web);
    Grooves { welds, bevel }
}

/// `haunch(conn, p, bp, hD, plateKey, at, s0, across, problems)`: a haunch under a beam's end at its end plate: a sloped flange, its outer face from the
/// plate's foot (haunchD under the bottom flange) to the bottom flange haunchL out, and a triangular web in the beam's web plane, under the flange
/// and the plate. `at(s, u, v)`: s along the beam from the column's axis, u across, v up from the beam's middle; `s0` where the plate's face is.
#[allow(clippy::too_many_arguments)]
pub fn haunch(
    conn: &Conn,
    bp: &P,
    h_d: f64,
    plate_key: &str,
    at: &dyn Fn(f64, f64, f64) -> V3,
    s0: f64,
    across: V3,
    problems: &mut Vec<String>,
) -> (Vec<PlateDraft>, Vec<Weld>) {
    let p = |k: &str| pn(conn, k);
    let h_l = if p("haunchL") > 0.0 { p("haunchL") } else { 2.0 * h_d };
    let tf = p("haunchTf");
    let bf = if p("haunchBf") > 0.0 { p("haunchBf") } else { bp.bf() };
    let d2 = bp.d() / 2.0;
    let l = crate::js::hypot(h_l, h_d);
    let n = [-h_d / l, h_l / l];
    let e = [h_l / l, h_d / l];
    let outer = |q: f64| [s0 + q * e[0], -d2 - h_d + q * e[1]];
    let q0 = tf * h_d / h_l;
    let q1 = l - tf * h_l / h_d;
    let mid = |q: f64| {
        let o = outer(q);
        [o[0] + n[0] * tf / 2.0, o[1] + n[1] * tf / 2.0]
    };
    let (fa, fb) = (mid(q0), mid(q1));
    let (fs_, fe) = (at(fa[0], 0.0, fa[1]), at(fb[0], 0.0, fb[1]));
    let ff = frame(fs_, fe, 0.0);
    let grade = conn.ps("plateGrade", "A36");
    let flange = plate_draft(
        format!("{}.hfl", conn.id),
        t0("conn.role.haunch-flange"),
        pl(tf, bf),
        grade.clone(),
        fs_,
        fe,
        atan2(dot(across, ff.v), dot(across, ff.u)) * 180.0 / PI,
        conn.beam.clone(),
    );
    let foot = -h_d + tf * l / h_l;
    let tip = h_l - tf * l / h_d;
    let vm = -d2 - h_d / 2.0;
    let (ws, we) = (at(s0, 0.0, vm), at(s0 + h_l, 0.0, vm));
    let wf = frame(ws, we, 0.0);
    let up = [0.0, 0.0, 1.0];
    let mut web = plate_draft(
        format!("{}.hweb", conn.id),
        t0("conn.role.haunch-web"),
        pl(p("haunchTw"), h_d),
        grade,
        ws,
        we,
        atan2(dot(up, wf.v), dot(up, wf.u)) * 180.0 / PI,
        conn.beam.clone(),
    );
    web.outline = Some(json!({ "pts": v2(&[[0.0, h_d / 2.0, 0.0], [tip, h_d / 2.0, 0.0], [0.0, foot + h_d / 2.0, 0.0]]) }));
    let beam = conn.beam.clone().unwrap_or_default();
    let (wk, fk, pk) = (web.key.clone(), flange.key.clone(), plate_key.to_string());
    let mk = |a: &str, b: &str, length: f64, wh: &str| {
        let mut w = fillet(conn, p("weld"), [a.to_string(), b.to_string()], length, t0(wh));
        w.both = true;
        w
    };
    let welds = vec![
        mk(&beam, &wk, 2.0 * tip, "conn.weld.haunch-web"),
        mk(&wk, &fk, 2.0 * crate::js::hypot(tip, h_d - tf * l / h_l), "conn.weld.haunch-web"),
        mk(&wk, &pk, 2.0 * (h_d - tf * l / h_l), "conn.weld.haunch-web"),
        mk(&fk, &pk, 2.0 * bf, "conn.weld.haunch-flange"),
        mk(&beam, &fk, 2.0 * bf, "conn.weld.haunch-flange"),
    ];
    if h_d > h_l {
        problems.push(t("conn.warn.haunch-steep", &[("d", fs(h_d)), ("l", fs(h_l))]));
    }
    if bf > bp.bf() + 1e-6 {
        problems.push(t("conn.warn.haunch-wide", &[("b", fs(bf)), ("bf", fs(bp.bf()))]));
    }
    (vec![flange, web], welds)
}

/// `buildEndPlate(conn, ctx)` of 0.17: a haunch under the beam, the rows in two halves round the flanges (`mid`), the bolts' length (`boltL`), a
/// groove weld at each flange of the beam (`fJoint`), the bolt limits of the code in force.
pub fn build_end_plate_017(conn: &Conn, parts: &Drafts) -> Made {
    let (Some(bb), Some(cc)) = (parts.get(conn.beam.as_deref()), parts.get(conn.column.as_deref())) else {
        return fail(vec![t0("conn.err.part-missing")]);
    };
    let p = |k: &str| pn(conn, k);
    if bb.profile.kind != "I" {
        return fail(vec![t0("conn.err.ep-beam-i")]);
    }
    if cc.profile.kind != "I" {
        return fail(vec![t0("conn.err.ep-column-i")]);
    }
    if !is_vertical(&cc.m) {
        return fail(vec![t0("conn.err.column-not-vertical")]);
    }
    let n = bb.m.at(&conn.end);
    let o = if conn.end == "start" { bb.m.end } else { bb.m.start };
    let z0 = min(cc.m.start[2], cc.m.end[2]);
    let z1 = max(cc.m.start[2], cc.m.end[2]);
    if (n[0] - cc.m.start[0]).abs() > TOL || (n[1] - cc.m.start[1]).abs() > TOL || n[2] < z0 - TOL || n[2] > z1 + TOL {
        return fail(vec![t0("conn.err.beam-off-column")]);
    }
    if (n[2] - o[2]).abs() > TOL {
        return fail(vec![t0("conn.err.ep-level-only")]);
    }
    if (bb.frame.v[2] - 1.0).abs() > 1e-6 {
        return fail(vec![t0("conn.err.ep-upright")]);
    }
    let beam_away = norm([o[0] - n[0], o[1] - n[1], 0.0]);
    let fc = &cc.frame;
    let dv_b = dot(beam_away, fc.v);
    let du_b = dot(beam_away, fc.u);
    let on_web = du_b.abs() > dv_b.abs();
    let away = if on_web { mul(fc.u, sign(du_b)) } else { mul(fc.v, sign(dv_b)) };
    let dv = dot(away, fc.v);
    let cos_a = dot(beam_away, away);
    if cos_a < 0.5 {
        return fail(vec![t0("conn.err.st-too-skewed")]);
    }
    let square = cos_a > 0.9999;
    let mut problems = Vec::new();
    let (bp, cp) = (&bb.profile, &cc.profile);
    let face_off = if on_web { cp.tw() / 2.0 } else { cp.d() / 2.0 };
    let dd = bp.d();
    let beam_top = n[2] + bb.voff + dd / 2.0;
    let h_d = if p("haunchD") > 0.0 && square { p("haunchD") } else { 0.0 };
    let ext_b = if h_d != 0.0 { max(p("extBottom"), h_d) } else { p("extBottom") };
    if p("haunchD") > 0.0 && h_d == 0.0 {
        problems.push(t0("conn.warn.haunch-level"));
    }
    let hp = dd + p("extTop") + ext_b;
    let z_bot = beam_top - dd - ext_b;
    let z_top = beam_top + p("extTop");
    let ctr = add(n, mul(away, face_off + p("tp") / 2.0));
    let rot = atan2(away[1], away[0]) * 180.0 / PI;
    let plate = plate_draft(
        format!("{}.plate", conn.id),
        t0("conn.role.endplate"),
        pl(p("tp"), p("width")),
        conn.ps("plateGrade", "A36"),
        [ctr[0], ctr[1], z_bot],
        [ctr[0], ctr[1], z_top],
        rot,
        conn.beam.clone(),
    );
    let w = norm([away[1], -away[0], 0.0]);
    let zc = (z_bot + z_top) / 2.0;
    let rows = max(1.0, round(p("rows")));
    let split = p("mid") > 0.0 && rows % 2.0 == 0.0;
    let half = rows / 2.0;
    let span = if split { p("mid") + (rows - 2.0) * p("pitch") } else { (rows - 1.0) * p("pitch") };
    let high = |i: f64| {
        if split {
            if i < half { p("mid") / 2.0 + (half - 1.0 - i) * p("pitch") } else { -p("mid") / 2.0 - (i - half) * p("pitch") }
        } else {
            ((rows - 1.0) / 2.0 - i) * p("pitch")
        }
    };
    let (mut holes, mut bolts) = (Vec::new(), Vec::new());
    let face_name = if on_web {
        "web"
    } else if dv > 0.0 {
        "top"
    } else {
        "bottom"
    };
    let flange_face = add(n, mul(away, face_off));
    let grip = p("tp") + if on_web { cp.tw() } else { cp.tf() };
    let bolt_len = if big(p("boltL")) { p("boltL") } else { ceil5(grip + p("allowance")) };
    let col = conn.column.clone().unwrap_or_default();
    let mut i = 0.0;
    while i < rows && i < MAX_N {
        let zz = zc + high(i);
        for sgn in [1.0, -1.0] {
            let on_face = [flange_face[0] + w[0] * sgn * p("gauge") / 2.0, flange_face[1] + w[1] * sgn * p("gauge") / 2.0, zz];
            holes.push(WHole {
                target: plate.key.clone(),
                world: add(on_face, mul(away, p("tp") / 2.0)),
                face: "plate",
                d: p("hole"),
                slot: None,
                wall: None,
            });
            holes.push(WHole { target: col.clone(), world: on_face, face: face_name, d: p("hole"), slot: None, wall: None });
            bolts.push(Bolt {
                conn: Some(conn.id.clone()),
                loose: None,
                d: p("boltD"),
                length: bolt_len,
                grip,
                grade: conn.pv("grade"),
                head: add(on_face, mul(away, p("tp"))),
                axis: mul(away, -1.0),
                kind: "BOLT".into(),
                phase: f64::NAN,
                also: None,
                shop: false,
            });
        }
        i += 1.0;
    }
    let d0 = p("hole");
    let e1 = (hp - span) / 2.0;
    let e2 = (p("width") - p("gauge")) / 2.0;
    if e1 < en_edge(1.2, p("boltD"), d0) {
        problems.push(t("conn.warn.e1", &[("e", fs(e1)), ("min", fs(1.2 * d0))]));
    }
    if e2 < en_edge(1.2, p("boltD"), d0) {
        problems.push(t("conn.warn.e2", &[("e", fs(e2)), ("min", fs(1.2 * d0))]));
    }
    if p("mid") > 0.0 && !split {
        problems.push(t0("conn.warn.ep-odd"));
    }
    if split && p("mid") < en_min(2.2, d0) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("mid"))), ("min", fs(2.2 * d0))]));
    }
    if rows > (if split { 2.0 } else { 1.0 }) && p("pitch") < en_min(2.2, d0) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("pitch"))), ("min", fs(2.2 * d0))]));
    }
    if p("gauge") < en_min(2.4, d0) {
        problems.push(t("conn.warn.gauge", &[("gauge", fs(p("gauge"))), ("min", fs(2.4 * d0))]));
    }
    if on_web {
        let clear = cp.d() - 2.0 * cp.tf() - 2.0 * cp.r();
        if p("width") > clear + 1e-6 {
            problems.push(t("conn.warn.web-plate-wide", &[("w", fs(p("width"))), ("clear", fs(clear))]));
        }
        if bp.bf() > cp.d() - 2.0 * cp.tf() + 1e-6 {
            problems.push(t("conn.warn.web-beam-wide", &[("bf", fs(bp.bf())), ("clear", fs(cp.d() - 2.0 * cp.tf()))]));
        }
    } else {
        if p("gauge") / 2.0 - d0 / 2.0 < cp.tw() / 2.0 + cp.r() {
            problems.push(t0("conn.warn.holes-web"));
        }
        if p("gauge") / 2.0 + d0 / 2.0 > cp.bf() / 2.0 {
            problems.push(t0("conn.warn.holes-off-flange"));
        }
        if p("width") > cp.bf() + 1e-6 {
            problems.push(t0("conn.warn.plate-wide"));
        }
    }
    let mut i = 0.0;
    while i < rows && i < MAX_N {
        let zz = zc + high(i);
        let in_beam = zz > beam_top - bp.d() && zz < beam_top;
        if in_beam && ((zz - (beam_top - bp.d() / 2.0)).abs() + d0 / 2.0 > bp.d() / 2.0 - bp.tf() - p("weld")) {
            problems.push(t("conn.warn.row-near-flange", &[("row", F::N(i + 1.0))]));
        }
        if in_beam && p("gauge") / 2.0 - d0 / 2.0 < bp.tw() / 2.0 + p("weld") {
            problems.push(t0("conn.warn.gauge-tight"));
        }
        i += 1.0;
    }
    let beam = conn.beam.clone().unwrap_or_default();
    let pv = conn.params.to_value();
    let fj = z(pn(conn, "fJoint"));
    let g = if fj == 1.0 || fj == 2.0 {
        Some(flange_grooves(conn, &pv, &beam, &plate.key, bp, &|sg| [0.0, 0.0, sg], "conn.weld.ep-flange", &mut problems))
    } else {
        None
    };
    let mut plates = vec![plate.clone()];
    let mut welds = match &g {
        Some(g) => g.welds.clone(),
        None => {
            let mut w = fillet(conn, p("weld"), [beam.clone(), plate.key.clone()], bp.perimeter, t0("conn.weld.beam-end"));
            w.all_round = true;
            vec![w]
        }
    };
    let cst_sides = p("cstSides");
    if cst_sides.is_finite() && cst_sides != 0.0 {
        if on_web {
            problems.push(t0("conn.warn.cst-web"));
        } else {
            let (cs_p, cs_w) = column_stiffeners(conn, &p, bb, cc, beam_top, &mut problems);
            plates.extend(cs_p);
            welds.extend(cs_w);
        }
    }
    if h_d != 0.0 {
        let at = |s: f64, u: f64, v: f64| [n[0] + away[0] * s + w[0] * u, n[1] + away[1] * s + w[1] * u, beam_top - dd / 2.0 + v];
        let (hp_, hw) = haunch(conn, bp, h_d, &plate.key, &at, face_off + p("tp"), w, &mut problems);
        plates.extend(hp_);
        welds.extend(hw);
    }
    if !square {
        let spread = bp.bf() / cos_a;
        if spread > p("width") + 1e-6 {
            problems.push(t("conn.warn.ep-skew-wide", &[("w", fs(p("width"))), ("need", fs(spread))]));
        }
        if p("gauge") / 2.0 - d0 / 2.0 < bp.tw() / (2.0 * cos_a) + p("weld") {
            problems.push(t0("conn.warn.gauge-tight"));
        }
    }
    let skew_deg = crate::js::acos(min(1.0, cos_a)) * 180.0 / PI;
    let mut made = Made {
        built: true,
        setbacks: if square { vec![Setback { member: beam.clone(), end: conn.end.clone(), by: face_off + p("tp") }] } else { vec![] },
        planes: if square {
            vec![]
        } else {
            vec![crate::connections::Plane {
                member: beam.clone(),
                end: conn.end.clone(),
                n: mul(away, -1.0),
                p: add(n, mul(away, face_off + p("tp"))),
            }]
        },
        plates,
        holes,
        bolts,
        welds,
        problems: uniq(problems),
        info: Some(Obj::new().set("face", if on_web { "web" } else { "flange" }).set("skew", skew_deg).done()),
        cuts: vec![],
        bevels: vec![],
    };
    if let Some(g) = g {
        made.bevels.push(MemberBevel { member: beam, end: conn.end.clone(), groove: g.bevel });
    }
    made
}

fn sg_or1(x: f64) -> f64 {
    let s_ = sign(x);
    if s_ == 0.0 || s_.is_nan() { 1.0 } else { s_ }
}
/// `reverseLoop(loop)`: the loop run the other way; an edge's bulge changes sign with it, and a point has a third number only where the bulge is not 0.
fn reverse_loop(pts: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = pts.len();
    (0..n)
        .filter_map(|j| {
            let p = pts.get((n - j) % n)?;
            let k = pts.get((n + n - j - 1) % n).and_then(|q| q.get(2)).copied().unwrap_or(0.0);
            Some(if k != 0.0 { vec![p[0], p[1], -k] } else { vec![p[0], p[1]] })
        })
        .collect()
}
fn loop_json(pts: &[Vec<f64>]) -> Value {
    Value::Array(pts.iter().map(|q| Value::Array(q.iter().map(|x| json!(x + 0.0)).collect())).collect())
}
/// A shaped plate's outline from its points `[x, y, bulge]`, those that run less than 0.05 mm dropped, in the plate's own axes `[x, sg·(y − W/2), sg·bulge]`;
/// turned over (`reverseLoop`) when the plate's own v runs against.
fn plate_loop(pts: &[[f64; 3]], sg: f64, w: f64) -> Value {
    let n = pts.len();
    let own: Vec<Vec<f64>> = pts
        .iter()
        .enumerate()
        .filter(|(i, c)| {
            let d = pts.get((i + 1) % n).copied().unwrap_or(**c);
            crate::js::hypot(c[0] - d[0], c[1] - d[1]) > 0.05
        })
        .map(|(_, c)| vec![c[0], sg * (c[1] - w / 2.0), sg * c[2]])
        .collect();
    let own = if sg > 0.0 { own } else { reverse_loop(&own) };
    json!({ "pts": loop_json(&own) })
}

/// `buildShearTab(conn, ctx)` of 0.17: at a girder's web as well as a column's (coped, reaching out past the girder's flange, or filling it between
/// its flanges), the plate on either side of the web (`flip`), set higher or lower than its bolts (`lift`), slotted holes (`slot`), the bolts' length
/// (`boltL`), and the part of a moment connection that is a shear tab.
pub fn build_shear_tab_017(conn: &Conn, parts: &Drafts) -> Made {
    let (Some(bb), Some(cc)) = (parts.get(conn.beam.as_deref()), parts.get(conn.column.as_deref())) else {
        return fail(vec![t0("conn.err.part-missing")]);
    };
    let p = |k: &str| pn(conn, k);
    if bb.profile.kind != "I" && bb.profile.kind != "C" {
        return fail(vec![t0("conn.err.st-beam")]);
    }
    if cc.profile.kind != "I" {
        return fail(vec![t0("conn.err.st-column-i")]);
    }
    let moment = conn.kind == "moment";
    let to_girder = cc.m.kind == "beam" && !moment;
    if !to_girder && !is_vertical(&cc.m) {
        return fail(vec![t0("conn.err.column-not-vertical")]);
    }
    let n0 = bb.m.at(&conn.end);
    let o = if conn.end == "start" { bb.m.end } else { bb.m.start };
    let z0 = min(cc.m.start[2], cc.m.end[2]);
    let z1 = max(cc.m.start[2], cc.m.end[2]);
    if !to_girder && ((n0[0] - cc.m.start[0]).abs() > TOL || (n0[1] - cc.m.start[1]).abs() > TOL || n0[2] < z0 - TOL || n0[2] > z1 + TOL) {
        return fail(vec![t0("conn.err.beam-off-column")]);
    }
    let dir = norm(sub(o, n0));
    let away_h = norm([dir[0], dir[1], 0.0]);
    if len(away_h) < 0.5 {
        return fail(vec![t0("conn.err.st-vertical-beam")]);
    }
    let (bp, cp) = (&bb.profile, &cc.profile);
    let sup = if to_girder {
        match support_face(conn, bb, cc, dir) {
            Ok(x) => Some(x),
            Err(k) => return fail(vec![t0(k)]),
        }
    } else {
        None
    };
    let gd = sup.and_then(|x| x.girder);
    let (n, on_web, face_off) = match sup {
        Some(x) => (x.n, x.on_web, x.off),
        None => {
            let f = column_face(&cc.frame, cp.d(), cp.tw(), away_h, if moment { cc.voff } else { 0.0 });
            (f.n, f.on_web, f.off)
        }
    };
    let cos_a = dot(dir, n);
    if cos_a < 0.5 {
        return fail(vec![t0("conn.err.st-too-skewed")]);
    }
    let mut problems: Vec<String> = Vec::new();
    let level = dir[2].abs() < 1e-3 && bb.frame.v[2] > 0.9998;
    let plan = dot(away_h, n) > 0.9999;
    let in_way = gd.is_some_and(|g| g.hit_top || g.hit_bottom);
    let coped = in_way && p("girder") == 1.0;
    if coped && !level {
        return fail(vec![t0("conn.err.gd-cope-level")]);
    }
    let out = if gd.is_some() { 0.0 } else { p("out") };
    let reach = if gd.is_some() { in_way && !coped } else { on_web && out > 0.0 };
    let stop_off = if reach { cp.bf() / 2.0 } else { face_off };
    let plumb = p("plumb") == 1.0 && !level && plan && bb.frame.u[2].abs() < 1e-3;
    let rise = dir[2] / cos_a;
    let (uu, vv) = (bb.frame.u, bb.frame.v);
    let (w2, d2) = (bp.width / 2.0, bp.depth / 2.0);
    let mut setback = 0.0;
    let mut far = f64::INFINITY;
    for [u, v] in [[-w2, -d2], [w2, -d2], [w2, d2], [-w2, d2]] {
        let off = dot(add(mul(uu, u), mul(vv, v + bb.voff)), n);
        setback = max(setback, ((if out == 2.0 { face_off } else { stop_off }) + p("gap") - off) / cos_a);
        far = min(far, (stop_off + p("gap") - off) / cos_a);
    }
    if reach && out == 2.0 {
        setback = max(setback, far);
    }
    let at = |s: f64, u: f64, v: f64| add(n0, add(mul(dir, s), add(mul(uu, u), mul(vv, v + bb.voff))));
    let up = |h: f64, u: f64, zz: f64| {
        let q = add(n0, add(mul(n, h), mul(uu, u)));
        [q[0], q[1], n0[2] + bb.voff * vv[2] + (h - bb.voff * dot(vv, n)) * rise + zz]
    };
    let sd = if p("flip") == 1.0 && bp.kind != "C" { -1.0 } else { 1.0 };
    let u_web = if bp.kind == "C" { -bp.bf() / 2.0 + bp.tw() } else { sd * bp.tw() / 2.0 };
    let u_mid = u_web + sd * p("tp") / 2.0;
    let mut s_face = 0.0;
    for u in [u_web, u_web + sd * p("tp")] {
        s_face = max(s_face, (face_off - dot(mul(uu, u), n)) / cos_a);
    }
    let rows = max(1.0, round(p("rows")));
    let cope = if coped { sup.map(|sp| copes_at(conn, bb, &sp, dir, setback, p("gap"))) } else { None };
    let vc = p("ev") + cope.as_ref().map_or(0.0, |c| (c.lo + c.hi) / 2.0);
    let len_ = (rows - 1.0) * p("pitch") + 2.0 * p("edge");
    let vt = vc + z(p("lift"));
    let ext = if reach { (cp.bf() / 2.0 - face_off) / (if plumb { 1.0 } else { cos_a }) } else { 0.0 };
    let ww = if big(ext) { round((p("width") + ext) * 10.0) / 10.0 } else { p("width") };
    let s_mid = s_face + ww / 2.0;
    let s_bolt = s_face + ext + p("eh");
    let tall = gd.is_none() && reach && p("baseH") > 2.0 * vt.abs() + len_ && (level || plumb) && plan;
    if gd.is_none() && reach && p("baseH") > 0.0 && !tall {
        problems.push(t0("conn.warn.st-base"));
    }
    let full = gd.is_some() && p("full") == 1.0 && level && cos_a > 0.9999;
    let (g_lo, g_hi) = gd.map_or((0.0, 0.0), |g| (g.lo - g.r, g.hi + g.r));
    if gd.is_some() && p("full") == 1.0 && !full {
        problems.push(t0("conn.warn.gd-full-square"));
    }
    let base = if full { min(ww, gd.map_or(0.0, |g| g.half) - face_off) } else { 0.0 };
    let clip = if full { min((gd.map_or(0.0, |g| g.r) + 5.0).ceil(), base / 2.0) } else { 0.0 };
    let p_lo = if full {
        g_lo
    } else if tall {
        -p("baseH") / 2.0
    } else {
        vt - len_ / 2.0
    };
    let p_hi = if full {
        g_hi
    } else if tall {
        p("baseH") / 2.0
    } else {
        vt + len_ / 2.0
    };
    let mut c0 = if plumb { up(face_off + ww / 2.0, u_mid, p_lo) } else { at(s_mid, u_mid, p_lo) };
    let mut c1 = if plumb { up(face_off + ww / 2.0, u_mid, p_hi) } else { at(s_mid, u_mid, p_hi) };
    let f0 = frame(c0, c1, 0.0);
    let rot = atan2(-dot(uu, f0.u), dot(uu, f0.v)) * 180.0 / PI;
    let mut plate = plate_draft(
        format!("{}.plate", conn.id),
        t0("conn.role.sheartab"),
        pl(p("tp"), ww),
        conn.ps("plateGrade", "A36"),
        c0,
        c1,
        rot,
        conn.column.clone(),
    );
    if full {
        let sg = sg_or1(dot(frame(c0, c1, rot).u, dir));
        let r = 10.0;
        let h = p_hi - p_lo;
        let a = vt - len_ / 2.0 - p_lo;
        let zq = a + len_;
        let b1 = round(base * 10.0) / 10.0;
        let mut pts: Vec<[f64; 3]> = vec![[clip, 0.0, 0.0], [h - clip, 0.0, 0.0], [h, clip, 0.0], [h, b1, 0.0]];
        if ww > b1 + 1.0 {
            let q = (PI / 8.0).tan();
            if zq < h - r - 1.0 {
                pts.push([zq + r, b1, -q]);
                pts.push([zq, b1 + r, 0.0]);
            } else {
                pts.push([zq, b1, 0.0]);
            }
            pts.push([zq, ww, 0.0]);
            pts.push([a, ww, 0.0]);
            if a > r + 1.0 {
                pts.push([a, b1 + r, -q]);
                pts.push([a - r, b1, 0.0]);
            } else {
                pts.push([a, b1, 0.0]);
            }
        }
        pts.push([0.0, b1, 0.0]);
        pts.push([0.0, clip, 0.0]);
        plate.outline = Some(plate_loop(&pts, sg, ww));
    } else if tall || plumb {
        let sg = sg_or1(dot(frame(c0, c1, rot).u, dir));
        let r = z(p("neckR"));
        let h = p_hi - p_lo;
        let a = vt - len_ / 2.0 - p_lo;
        let zq = a + len_;
        let wide = if tall { min(ww, if big(p("baseW")) { p("baseW") } else { cp.bf() / 2.0 - face_off }) } else { ww };
        let mut pts: Vec<[f64; 3]> = vec![[0.0, 0.0, 0.0], [h, 0.0, 0.0], [h, wide, 0.0]];
        if ww > wide + 1.0 {
            let q = (PI / 8.0).tan();
            if r != 0.0 && zq < h - r - 1.0 {
                pts.push([zq + r, wide, -q]);
                pts.push([zq, wide + r, 0.0]);
            } else {
                pts.push([zq, wide, 0.0]);
            }
            pts.push([zq, ww, 0.0]);
            pts.push([a, ww, 0.0]);
            if r != 0.0 && a > r + 1.0 {
                pts.push([a, wide + r, -q]);
                pts.push([a - r, wide, 0.0]);
            } else {
                pts.push([a, wide, 0.0]);
            }
        }
        pts.push([0.0, wide, 0.0]);
        if plumb {
            for q in pts.iter_mut() {
                q[0] += rise * (q[1] - ww / 2.0);
            }
            let lo = crate::js::min_of(pts.iter().map(|q| q[0]));
            let hi = crate::js::max_of(pts.iter().map(|q| q[0]));
            for q in pts.iter_mut() {
                q[0] -= lo;
            }
            c1 = add(c0, [0.0, 0.0, hi]);
            plate.end = c1;
            c0 = add(c0, [0.0, 0.0, lo]);
            plate.start = c0;
        }
        plate.outline = Some(plate_loop(&pts, sg, ww));
    }
    let _ = (c0, c1);
    let (mut holes, mut bolts) = (Vec::new(), Vec::new());
    let run = max(0.0, z(p("slot")) - p("hole"));
    let grip = p("tp") + bp.tw();
    let bolt_len = if big(p("boltL")) { p("boltL") } else { ceil5(grip + p("allowance")) };
    let mut nearest = f64::INFINITY;
    let beam = conn.beam.clone().unwrap_or_default();
    let mut i = 0.0;
    while i < rows && i < MAX_N {
        let v = vc + ((rows - 1.0) / 2.0 - i) * p("pitch");
        let on = |u: f64| if plumb { up(face_off + ext + p("eh"), u, v) } else { at(s_bolt, u, v) };
        if plumb {
            nearest = min(nearest, dot(sub(on(0.0), n0), dir));
        }
        holes.push(WHole {
            target: beam.clone(),
            world: on(u_web - sd * bp.tw() / 2.0),
            face: "web",
            d: p("hole"),
            slot: None,
            wall: None,
        });
        let slot = if big(run) {
            Some((run, if p("slotUp") != 0.0 && !p("slotUp").is_nan() { if plumb { [0.0, 0.0, 1.0] } else { bb.frame.v } } else { dir }))
        } else {
            None
        };
        holes.push(WHole { target: plate.key.clone(), world: on(u_mid), face: "plate", d: p("hole"), slot, wall: None });
        bolts.push(Bolt {
            conn: Some(conn.id.clone()),
            loose: None,
            d: p("boltD"),
            length: bolt_len,
            grip,
            grade: conn.pv("grade"),
            head: on(u_web + sd * p("tp")),
            axis: mul(uu, -sd),
            kind: "BOLT".into(),
            phase: f64::NAN,
            also: None,
            shop: false,
        });
        i += 1.0;
    }
    let d0 = p("hole");
    let e1 = p("edge") - z(p("lift")).abs();
    if e1 < en_edge(1.2, p("boltD"), d0) {
        problems.push(t("conn.warn.e1", &[("e", fs(e1)), ("min", fs(1.2 * d0))]));
    }
    if p("width") - p("eh") < en_edge(1.2, p("boltD"), d0) {
        problems.push(t("conn.warn.st-e2", &[("e", fs(p("width") - p("eh"))), ("min", fs(1.2 * d0))]));
    }
    if big(run) {
        let slot_up = p("slotUp") != 0.0 && !p("slotUp").is_nan();
        let e4 = p("width") - p("eh") - if slot_up { 0.0 } else { run / 2.0 };
        let e3 = e1 - if slot_up { run / 2.0 } else { 0.0 };
        if slot_up && rows > 1.0 && p("pitch") <= p("slot") {
            problems.push(t("conn.warn.slot-meet", &[("l", fs(p("slot"))), ("pitch", fs(p("pitch")))]));
        }
        if min(e4, e3) < en_min(1.5, d0) {
            problems.push(t("conn.warn.slot-edge", &[("e", fs(min(e4, e3))), ("min", fs(1.5 * d0))]));
        }
        if p("slot") > 2.5 * p("boltD") + 1e-6 {
            problems.push(t("conn.warn.slot-long", &[("l", fs(p("slot"))), ("max", fs(2.5 * p("boltD")))]));
        }
    } else if big(p("slot")) {
        problems.push(t("conn.warn.slot-short", &[("l", fs(p("slot"))), ("d", fs(p("hole")))]));
    }
    if rows > 1.0 && p("pitch") < en_min(2.2, d0) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("pitch"))), ("min", fs(2.2 * d0))]));
    }
    let w_lo = cope.as_ref().map_or(-bp.depth / 2.0 + bp.tf() + bp.r_or0(), |c| c.lo);
    let w_hi = cope.as_ref().map_or(-w_lo, |c| c.hi);
    let clear_depth = w_hi - w_lo;
    if let Some(g) = gd {
        if !full && (vt + len_ / 2.0 > g.hi + 1e-6 || vt - len_ / 2.0 < g.lo - 1e-6) {
            problems.push(t("conn.warn.gd-tab-fit", &[("l", fs(len_)), ("clear", fs(g.hi - g.lo))]));
        }
        if full && (vt + len_ / 2.0 > g_hi + 1e-6 || vt - len_ / 2.0 < g_lo - 1e-6) {
            problems.push(t("conn.warn.gd-tab-fit", &[("l", fs(len_)), ("clear", fs(g_hi - g_lo))]));
        }
    }
    if vt + len_ / 2.0 > w_hi + 1e-6 || vt - len_ / 2.0 < w_lo - 1e-6 {
        problems.push(t("conn.warn.st-tab-deep", &[("l", fs(len_)), ("clear", fs(clear_depth))]));
    }
    if out == 2.0 && tall && plumb && p("baseH") / 2.0 * cos_a > clear_depth / 2.0 {
        problems.push(t("conn.warn.st-base-fillet", &[("h", fs(p("baseH"))), ("max", fs((clear_depth / cos_a).floor()))]));
    }
    let e_beam = if plumb { nearest - setback } else { p("eh") - setback + s_face + ext };
    if e_beam < 1.5 * d0 {
        problems.push(t("conn.warn.st-beam-edge", &[("e", fs(e_beam))]));
    }
    if on_web && gd.is_none() && !reach && bp.bf() > cp.d() - 2.0 * cp.tf() + 1e-6 {
        problems.push(t("conn.warn.web-beam-wide", &[("bf", fs(bp.bf())), ("clear", fs(cp.d() - 2.0 * cp.tf()))]));
    }
    if !on_web && p("tp") > cp.bf() {
        problems.push(t0("conn.warn.plate-wide"));
    }
    let skew = crate::js::acos(min(1.0, dot(away_h, n))) * 180.0 / PI;
    let slope = crate::js::asin(min(1.0, dir[2].abs())) * 180.0 / PI;
    let mut info = Obj::new().set("face", if on_web { "web" } else { "flange" }).set("skew", skew).set("slope", slope);
    if gd.is_some() {
        info = info.set(
            "girder",
            if coped {
                "coped"
            } else if reach {
                "reach"
            } else {
                "clear"
            },
        );
    }
    let colid = conn.column.clone().unwrap_or_default();
    let mut weld = fillet(
        conn,
        p("weld"),
        [colid, plate.key.clone()],
        if full { 2.0 * (p_hi - p_lo - 2.0 * clip) + 4.0 * (base - clip) } else { 2.0 * (p_hi - p_lo) },
        t0("conn.weld.tab"),
    );
    if moment {
        weld.both = true;
        weld.x.moment = true;
        if !big(p("weld")) {
            weld.pending = true;
        }
    }
    Made {
        built: true,
        setbacks: vec![Setback { member: beam.clone(), end: conn.end.clone(), by: setback }],
        planes: vec![],
        cuts: cope.map_or_else(Vec::new, |c| c.cuts.into_iter().map(|cut| MemberCut { member: beam.clone(), cut }).collect()),
        plates: vec![plate],
        holes,
        bolts,
        welds: vec![weld],
        problems: uniq(problems),
        info: Some(info.done()),
        bevels: vec![],
    }
}

/// `String(p.k)` as a name read from a setting: `undefined` when it is not there.
fn name_of(c: &Conn, k: &str) -> String {
    if c.params.get(k).is_some() { c.pv(k) } else { "undefined".to_string() }
}
fn angle_of(name: &str) -> Option<P> {
    get_profile_str(name, &[]).filter(|a| a.kind == "L")
}
fn truthy_n(v: f64) -> bool {
    big(v)
}
fn notes(w: &[crate::notes::Note], problems: &mut Vec<String>) {
    for n in w {
        problems.push(n.text());
    }
}

/// `buildClipAngles(conn, ctx)`: one or two angles along the beam web, one leg on the web and the other on the column face (or a girder's web). Both angles
/// of a pair are the same piece: the second is the first turned half round about the beam's axis. A seated connection (`seat` 1) is [`build_seat`].
pub fn build_clip_angles(conn: &Conn, parts: &Drafts) -> Made {
    let (Some(bb), Some(cc)) = (parts.get(conn.beam.as_deref()), parts.get(conn.column.as_deref())) else {
        return fail(vec![t0("conn.err.part-missing")]);
    };
    let p = |k: &str| pn(conn, k);
    if bb.profile.kind != "I" {
        return fail(vec![t0("conn.err.ca-beam-i")]);
    }
    if cc.profile.kind != "I" {
        return fail(vec![t0("conn.err.ca-column-i")]);
    }
    if p("seat") == 1.0 {
        return build_seat(conn, bb, cc);
    }
    let Some(a) = angle_of(&name_of(conn, "angle")) else {
        return fail(vec![t("conn.err.ca-angle", &[("name", F::S(name_of(conn, "angle")))])]);
    };
    let n0 = bb.m.at(&conn.end);
    let o = if conn.end == "start" { bb.m.end } else { bb.m.start };
    let dir = norm(sub(o, n0));
    let sp = match support_face(conn, bb, cc, dir) {
        Ok(x) => x,
        Err(k) => return fail(vec![t0(k)]),
    };
    let (bp, cp) = (&bb.profile, &cc.profile);
    let vv = bb.frame.v;
    let (on_web, gd) = (sp.on_web, sp.girder);
    let n = sp.n;
    let cos_a = dot(dir, n);
    let level = (n0[2] - o[2]).abs() <= TOL;
    let rise = if level { 0.0 } else { dir[2] / cos_a };
    if dot(norm([dir[0], dir[1], 0.0]), n) < 0.9999 || bb.frame.u[2].abs() > 1e-6 || vv[2] < 0.5 {
        return fail(vec![t0("conn.err.ca-square")]);
    }
    let in_way = gd.is_some_and(|g| g.hit_top || g.hit_bottom);
    if !level && in_way {
        return fail(vec![t0("conn.err.gd-cope-level")]);
    }
    let face = sp.off;
    let face_name = if on_web {
        "web"
    } else if dot(dir, cc.frame.v) > 0.0 {
        "top"
    } else {
        "bottom"
    };
    let t_col = if on_web { cp.tw() } else { cp.tf() };
    let cope = if in_way { Some(copes_at(conn, bb, &sp, dir, face + p("gap"), p("gap"))) } else { None };
    let w_lo = cope.as_ref().map_or(-bp.d() / 2.0 + bp.tf() + bp.r_or0(), |c| c.lo);
    let w_hi = cope.as_ref().map_or(-w_lo, |c| c.hi);
    let ev = p("ev") + if cope.is_some() { (w_lo + w_hi) / 2.0 } else { 0.0 };
    let zc = n0[2] + bb.voff * vv[2] + (face + p("gWeb") - bb.voff * dot(vv, n)) * rise;
    let at = |h: f64, u: f64, zz: f64| {
        let q = add(n0, add(mul(n, h), mul(bb.frame.u, u)));
        [q[0], q[1], zc + zz]
    };
    let long = a.h.unwrap_or_else(|| a.b());
    let on_beam = if truthy_n(p("legs")) { a.b() } else { long };
    let on_col = if truthy_n(p("legs")) { long } else { a.b() };
    let w2 = bp.tw() / 2.0;
    let sides: Vec<f64> = if p("sides") == 1.0 { vec![1.0] } else { vec![1.0, -1.0] };
    let rows = max(1.0, round(p("rows")));
    let l = (rows - 1.0) * p("pitch") + 2.0 * p("edge");
    let nrows = if rows.is_finite() && rows < MAX_N { rows as usize } else { 0 };
    let vs: Vec<f64> = (0..nrows).map(|i| ev + ((rows - 1.0) / 2.0 - i as f64) * p("pitch")).collect();
    let (mut plates, mut holes, mut bolts, mut welds, mut problems) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::<String>::new());
    let slot_up = truthy_n(p("slotUp"));
    let sl = crate::slot::slot_check(
        if truthy_n(p("colWeld")) { 0.0 } else { p("slotCol") },
        p("hole"),
        p("boltD"),
        if slot_up { p("edge") } else { on_col - p("gCol") },
        if slot_up { on_col - p("gCol") } else { p("edge") },
        &num1,
    );
    if big(sl.run) && slot_up && rows > 1.0 && p("pitch") <= p("slotCol") {
        problems.push(t("conn.warn.slot-meet", &[("l", fs(p("slotCol"))), ("pitch", fs(p("pitch")))]));
    }
    notes(&sl.warn, &mut problems);
    let beam = conn.beam.clone().unwrap_or_default();
    let colid = conn.column.clone().unwrap_or_default();
    let legs = truthy_n(p("legs"));
    let web_weld = truthy_n(p("webWeld"));
    let col_weld = truthy_n(p("colWeld"));
    let grade = conn.pv("grade");
    for (i, &sg) in sides.iter().enumerate() {
        let key = format!("{}.angle{}", conn.id, i + 1);
        let out = mul(bb.frame.u, sg);
        let (u, v) = if legs { (n, out) } else { (out, n) };
        let x = cross(u, v);
        let c = at(face + on_beam / 2.0, sg * (w2 + on_col / 2.0), ev);
        let (start, end) = (sub(c, mul(x, l / 2.0)), add(c, mul(x, l / 2.0)));
        let f0 = frame(start, end, 0.0);
        let mut pd = plate_draft(
            key.clone(),
            t0("conn.role.clipangle"),
            a.name.clone(),
            conn.ps("plateGrade", "A36"),
            start,
            end,
            atan2(dot(u, f0.v), dot(u, f0.u)) * 180.0 / PI,
            conn.beam.clone(),
        );
        pd.kind = Some(("angle", "IfcMember"));
        plates.push(pd);
        for &zz in &vs {
            if !web_weld {
                holes.push(WHole {
                    target: key.clone(),
                    world: at(face + p("gWeb"), sg * (w2 + a.t() / 2.0), zz),
                    face: if legs { "bottom" } else { "web" },
                    d: p("hole"),
                    slot: None,
                    wall: None,
                });
            }
            if col_weld {
                continue;
            }
            let s0 = sg * (w2 + p("gCol"));
            let slot = if big(sl.run) { Some((sl.run, if slot_up { [0.0, 0.0, 1.0] } else { bb.frame.u })) } else { None };
            holes.push(WHole {
                target: key.clone(),
                world: at(face + a.t() / 2.0, s0, zz),
                face: if legs { "web" } else { "bottom" },
                d: p("hole"),
                slot,
                wall: None,
            });
            holes.push(WHole { target: colid.clone(), world: at(face, s0, zz), face: face_name, d: p("hole"), slot: None, wall: None });
            let grip = a.t() + t_col;
            bolts.push(Bolt {
                conn: Some(conn.id.clone()),
                loose: None,
                d: p("boltD"),
                length: ceil5(grip + p("allowance")),
                grip,
                grade: grade.clone(),
                head: at(face + a.t(), s0, zz),
                axis: mul(n, -1.0),
                kind: "BOLT".into(),
                phase: f64::NAN,
                also: None,
                shop: false,
            });
        }
        if web_weld {
            welds.push(fillet(conn, p("weld"), [beam.clone(), key.clone()], l + 2.0 * (on_beam - p("gap")), t0("conn.weld.clipangle")));
        }
        if col_weld {
            let mut w = fillet(conn, p("weld"), [colid.clone(), key.clone()], l, t0("conn.weld.clipangle-site"));
            w.x.site = true;
            w.x.toe = Some(at(face, sg * (w2 + on_col), ev));
            w.x.edge = Some(a.t());
            w.x.face = Some(t_col);
            welds.push(w);
        }
    }
    if !web_weld {
        for &zz in &vs {
            let grip = bp.tw() + a.t() * sides.len() as f64;
            holes.push(WHole {
                target: beam.clone(),
                world: at(face + p("gWeb"), 0.0, zz),
                face: "web",
                d: p("hole"),
                slot: None,
                wall: None,
            });
            bolts.push(Bolt {
                conn: Some(conn.id.clone()),
                loose: None,
                d: p("boltD"),
                length: ceil5(grip + p("allowance")),
                grip,
                grade: grade.clone(),
                head: at(face + p("gWeb"), w2 + a.t(), zz),
                axis: mul(bb.frame.u, -1.0),
                kind: "BOLT".into(),
                phase: f64::NAN,
                also: None,
                shop: true,
            });
        }
    }
    let d0 = p("hole");
    let low = |e: f64, code: &str, problems: &mut Vec<String>| {
        if e < en_edge(1.2, p("boltD"), d0) {
            problems.push(t(code, &[("e", fs(e)), ("min", fs(1.2 * d0))]));
        }
    };
    if !web_weld || !col_weld {
        low(p("edge"), "conn.warn.e1", &mut problems);
    }
    if !col_weld {
        low(on_col - p("gCol"), "conn.warn.ca-col-edge", &mut problems);
    }
    if !web_weld {
        low(on_beam - p("gWeb"), "conn.warn.ca-web-edge", &mut problems);
        low(p("gWeb") - p("gap"), "conn.warn.st-beam-edge", &mut problems);
    }
    if (!web_weld || !col_weld) && rows > 1.0 && p("pitch") < en_min(2.2, d0) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("pitch"))), ("min", fs(2.2 * d0))]));
    }
    let cos_s = vv[2];
    let ride = rise.abs() * max(on_beam - p("gWeb"), p("gWeb"));
    let clear = (w_hi - w_lo) / cos_s;
    let half = w2 + p("gCol");
    if let Some(g) = gd
        && (ev + l / 2.0 > g.hi + 1e-6 || ev - l / 2.0 < g.lo - 1e-6)
    {
        problems.push(t("conn.warn.gd-tab-fit", &[("l", fs(l)), ("clear", fs(g.hi - g.lo))]));
    }
    if ev + l / 2.0 + ride > w_hi / cos_s + 1e-6 || ev - l / 2.0 - ride < w_lo / cos_s - 1e-6 {
        problems.push(t("conn.warn.ca-deep", &[("l", fs(l)), ("clear", fs(clear))]));
    }
    for (g, on) in [(p("gCol") - sl.run / 2.0, !col_weld), (p("gWeb"), !web_weld)] {
        if on && g - 0.85 * p("boltD") < 2.0 * a.t() {
            problems.push(t("conn.warn.ca-heel", &[("g", fs(g)), ("min", fs(2.0 * a.t() + 0.85 * p("boltD")))]));
        }
    }
    if gd.is_some() {
        // the girder's web is as wide as it is long: room to the sides is its own business
    } else if on_web {
        let room = cp.d() - 2.0 * cp.tf() - 2.0 * cp.r_or0();
        let need = 2.0 * (w2 + on_col);
        if need > room + 1e-6 {
            problems.push(t("conn.warn.ca-wide", &[("w", fs(need)), ("clear", fs(room))]));
        } else if col_weld && 2.0 * (w2 + on_col + p("weld")) > room + 1e-6 {
            problems.push(t("conn.warn.ca-weld-wide", &[("w", fs(2.0 * (w2 + on_col + p("weld")))), ("clear", fs(room))]));
        }
        if bp.bf() > cp.d() - 2.0 * cp.tf() + 1e-6 {
            problems.push(t("conn.warn.web-beam-wide", &[("bf", fs(bp.bf())), ("clear", fs(cp.d() - 2.0 * cp.tf()))]));
        }
    } else if col_weld {
        if 2.0 * (w2 + on_col + p("weld")) > cp.bf() + 1e-6 {
            problems.push(t("conn.warn.ca-weld-flange", &[("w", fs(2.0 * (w2 + on_col + p("weld")))), ("bf", fs(cp.bf()))]));
        }
    } else {
        if half - d0 / 2.0 < cp.tw() / 2.0 + cp.r_or0() {
            problems.push(t0("conn.warn.holes-web"));
        }
        if cp.bf() / 2.0 - half < en_edge(1.2, p("boltD"), d0) {
            problems.push(t("conn.warn.ca-flange-edge", &[("e", fs(cp.bf() / 2.0 - half)), ("min", fs(1.2 * d0))]));
        }
    }
    let mut setback = face + p("gap");
    if !level {
        let mut far = f64::INFINITY;
        setback = 0.0;
        for [cu, cv] in [
            [-bp.width / 2.0, -bp.depth / 2.0],
            [bp.width / 2.0, -bp.depth / 2.0],
            [bp.width / 2.0, bp.depth / 2.0],
            [-bp.width / 2.0, bp.depth / 2.0],
        ] {
            let by = (face + p("gap") - dot(add(mul(bb.frame.u, cu), mul(vv, cv + bb.voff)), n)) / cos_a;
            setback = max(setback, by);
            far = min(far, by);
        }
        if bb.m.cuts.iter().any(|c| c.kind == "plumb" && c.end == conn.end) {
            setback = far;
        } else if !web_weld && crate::js::min_of(vs.iter().map(|&zz| dot(sub(at(face + p("gWeb"), 0.0, zz), n0), dir))) - setback < 1.2 * d0
        {
            problems.push(t0("conn.warn.ca-slope-edge"));
        }
    }
    if col_weld && gd.is_none() {
        let mid = zc + ev;
        let z0 = min(cc.m.start[2], cc.m.end[2]);
        let z1 = max(cc.m.start[2], cc.m.end[2]);
        if mid + l / 2.0 > z1 + TOL || mid - l / 2.0 < z0 - TOL {
            problems.push(t0("conn.warn.ca-weld-off"));
        }
    }
    if col_weld && l < 4.0 * p("weld") - 1e-6 {
        problems.push(t("conn.warn.ca-weld-short", &[("l", fs(l)), ("w", fs(p("weld"))), ("min", fs(4.0 * p("weld")))]));
    }
    let mut info = Obj::new().set("face", if on_web { "web" } else { "flange" }).set("skew", 0.0);
    if !level {
        info = info.set("slope", atan2(dir[2], crate::js::hypot(dir[0], dir[1])) * 180.0 / PI);
    }
    if gd.is_some() {
        info = info.set("girder", if cope.is_some() { "coped" } else { "clear" });
    }
    Made {
        built: true,
        setbacks: vec![Setback { member: beam.clone(), end: conn.end.clone(), by: setback }],
        planes: vec![],
        cuts: cope.map_or_else(Vec::new, |c| c.cuts.into_iter().map(|cut| MemberCut { member: beam.clone(), cut }).collect()),
        plates,
        holes,
        bolts,
        welds,
        problems: uniq(problems),
        info: Some(info.done()),
        bevels: vec![],
    }
}

/// `buildSeat(conn, p, B, C)`: a seated beam: a seat angle under the bottom flange and a top angle on the top flange, each bolted to the column and the beam.
pub fn build_seat(conn: &Conn, bb: &Draft, cc: &Draft) -> Made {
    let p = |k: &str| pn(conn, k);
    let (sa, ta) = (angle_of(&name_of(conn, "seatAngle")), angle_of(&name_of(conn, "topAngle")));
    let (Some(sa), Some(ta)) = (sa, ta) else {
        let nm = if angle_of(&name_of(conn, "seatAngle")).is_none() { name_of(conn, "seatAngle") } else { name_of(conn, "topAngle") };
        return fail(vec![t("conn.err.ca-angle", &[("name", F::S(nm))])]);
    };
    let n0 = bb.m.at(&conn.end);
    let o = if conn.end == "start" { bb.m.end } else { bb.m.start };
    let dir = norm(sub(o, n0));
    let sp = match support_face(conn, bb, cc, dir) {
        Ok(x) => x,
        Err(k) => return fail(vec![t0(k)]),
    };
    if sp.girder.is_some() {
        return fail(vec![t0("conn.err.seat-girder")]);
    }
    let (bp, cp) = (&bb.profile, &cc.profile);
    let (vv, uu) = (bb.frame.v, bb.frame.u);
    let on_web = sp.on_web;
    if (n0[2] - o[2]).abs() > TOL || dot(dir, sp.n) < 0.9999 || (vv[2] - 1.0).abs() > 1e-6 {
        return fail(vec![t0("conn.err.ca-square")]);
    }
    let face = sp.off;
    let face_name = if on_web {
        "web"
    } else if dot(dir, cc.frame.v) > 0.0 {
        "top"
    } else {
        "bottom"
    };
    let t_col = if on_web { cp.tw() } else { cp.tf() };
    let at = |s: f64, u: f64, v: f64| add(n0, add(mul(dir, s), add(mul(uu, u), mul(vv, v + bb.voff))));
    let d2 = bp.d() / 2.0;
    let d0 = p("hole");
    let g = p("seatG");
    let rows = if p("seatRows") == 2.0 { 2.0 } else { 1.0 };
    let g_b = (min(p("seatGauge"), bp.bf() - 3.0 * d0) / 5.0).floor() * 5.0;
    let (mut plates, mut holes, mut bolts, mut welds, mut problems) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::<String>::new());
    let beam = conn.beam.clone().unwrap_or_default();
    let colid = conn.column.clone().unwrap_or_default();
    let grade = conn.pv("grade");
    let bolt_len = |grip: f64| if big(p("boltL")) { p("boltL") } else { ceil5(grip + p("allowance")) };
    let mut push_bolt = |head: V3, axis: V3, grip: f64, shop: bool| {
        bolts.push(Bolt {
            conn: Some(conn.id.clone()),
            loose: None,
            d: p("boltD"),
            length: bolt_len(grip),
            grip,
            grade: grade.clone(),
            head,
            axis,
            kind: "BOLT".into(),
            phase: f64::NAN,
            also: None,
            shop,
        });
    };
    for (sg, a, len_, name) in [(-1.0, &sa, p("seatLen"), "seat"), (1.0, &ta, p("topLen"), "top")] {
        let key = format!("{}.{}", conn.id, name);
        let long = a.h.unwrap_or_else(|| a.b());
        let short = a.b();
        let (v, u) = (mul(vv, sg), dir);
        let x = cross(u, v);
        let c = at(face + short / 2.0, 0.0, sg * (d2 + long / 2.0));
        let (start, end) = (sub(c, mul(x, len_ / 2.0)), add(c, mul(x, len_ / 2.0)));
        let f0 = frame(start, end, 0.0);
        let mut pd = plate_draft(
            key.clone(),
            t0(if sg < 0.0 { "conn.role.seat" } else { "conn.role.top-angle" }),
            a.name.clone(),
            conn.ps("plateGrade", "A36"),
            start,
            end,
            atan2(dot(u, f0.v), dot(u, f0.u)) * 180.0 / PI,
            conn.column.clone(),
        );
        pd.kind = Some(("angle", "IfcMember"));
        plates.push(pd);
        let across = if sg < 0.0 { p("seatGauge") } else { g_b };
        let nr = if sg < 0.0 { rows } else { 1.0 };
        let mut r = 0.0;
        while r < nr {
            for e in [-1.0, 1.0] {
                let zz = sg * (d2 + g + r * p("pitch"));
                let w = e * across / 2.0;
                holes.push(WHole { target: key.clone(), world: at(face + a.t() / 2.0, w, zz), face: "web", d: d0, slot: None, wall: None });
                holes.push(WHole { target: colid.clone(), world: at(face, w, zz), face: face_name, d: d0, slot: None, wall: None });
                push_bolt(at(face + a.t(), w, zz), mul(dir, -1.0), a.t() + t_col, false);
            }
            r += 1.0;
        }
        let sl = crate::slot::slot_check(p("slotSeat"), d0, p("boltD"), short - g, (len_ - g_b) / 2.0, &num1);
        notes(&sl.warn, &mut problems);
        for e in [-1.0, 1.0] {
            let s0 = face + g;
            let w = e * g_b / 2.0;
            let slot = if big(sl.run) { Some((sl.run, dir)) } else { None };
            holes.push(WHole { target: key.clone(), world: at(s0, w, sg * (d2 + a.t() / 2.0)), face: "bottom", d: d0, slot, wall: None });
            holes.push(WHole {
                target: beam.clone(),
                world: at(s0, w, sg * (d2 - bp.tf() / 2.0)),
                face: if sg < 0.0 { "bottom" } else { "top" },
                d: d0,
                slot: None,
                wall: None,
            });
            push_bolt(at(s0, w, sg * (d2 + a.t())), mul(vv, -sg), a.t() + bp.tf(), false);
        }
        let word = t0(if sg < 0.0 { "conn.role.seat" } else { "conn.role.top-angle" }).to_lowercase();
        let mut low = |e: f64| {
            if e < 1.2 * d0 {
                problems.push(t("conn.warn.seat-edge", &[("what", F::S(word.clone())), ("e", fs(e)), ("min", fs(1.2 * d0))]));
            }
        };
        low(long - g - (nr - 1.0) * p("pitch"));
        low(short - g);
        low((len_ - max(across, g_b)) / 2.0);
        if g - sl.run / 2.0 - 0.85 * p("boltD") < 2.0 * a.t() {
            problems.push(t("conn.warn.ca-heel", &[("g", fs(g - sl.run / 2.0)), ("min", fs(2.0 * a.t() + 0.85 * p("boltD")))]));
        }
        if sg < 0.0 && p("seatStiff") == 1.0 {
            let t_s = p("seatStT");
            let w_ = (short - a.t() + 1e-6).floor();
            let h_ = (long - a.t() + 1e-6).floor();
            let c_ = max(10.0, ceil5(a.t()));
            let f = 10.0;
            let vm = -(d2 + a.t() + h_ / 2.0);
            if !(t_s > 0.0) || w_ < c_ + f + 5.0 || h_ < c_ + f + 5.0 {
                problems.push(t0("conn.warn.seat-stiff-small"));
            } else {
                let ws = at(face + a.t(), 0.0, vm);
                let we = at(face + a.t() + w_, 0.0, vm);
                let wf = frame(ws, we, 0.0);
                let sk = format!("{}.sst", conn.id);
                let mut pd = plate_draft(
                    sk.clone(),
                    t0("conn.role.seat-stiff"),
                    pl(t_s, h_),
                    conn.ps("plateGrade", "A36"),
                    ws,
                    we,
                    atan2(dot(vv, wf.v), dot(vv, wf.u)) * 180.0 / PI,
                    conn.column.clone(),
                );
                pd.outline = Some(json!({ "pts": v2(&[
                    [0.0, h_ / 2.0 - c_, 0.0], [c_, h_ / 2.0, 0.0], [w_, h_ / 2.0, 0.0], [w_, h_ / 2.0 - f, 0.0], [f, -h_ / 2.0, 0.0], [0.0, -h_ / 2.0, 0.0]
                ]) }));
                plates.push(pd);
                let mut wd =
                    fillet(conn, p("seatStWeld"), [key.clone(), sk], 2.0 * (w_ - c_) + 2.0 * (h_ - c_), t0("conn.weld.seat-stiff"));
                wd.both = true;
                welds.push(wd);
                if p("seatStWeld") > t_s + 1e-6 {
                    problems.push(t("conn.warn.cst-weld", &[("weld", fs(p("seatStWeld"))), ("t", fs(t_s))]));
                }
                if min(across, g_b) / 2.0 - 1.1 * p("boltD") < t_s / 2.0 + p("seatStWeld") - 1e-6 {
                    problems.push(t("conn.warn.seat-stiff-bolts", &[("g", fs(min(across, g_b))), ("t", fs(t_s))]));
                }
            }
        }
    }
    if p("seatG") - p("gap") < 1.2 * d0 {
        problems.push(t0("conn.warn.st-beam-edge"));
    }
    if g_b < 2.4 * d0 || (bp.bf() - g_b) / 2.0 < 1.2 * d0 {
        problems.push(t("conn.warn.seat-flange", &[("g", fs(g_b)), ("bf", fs(bp.bf()))]));
    }
    if on_web {
        let room = cp.d() - 2.0 * cp.tf() - 2.0 * cp.r_or0();
        if max(p("seatLen"), p("topLen")) > room + 1e-6 {
            problems.push(t("conn.warn.ca-wide", &[("w", fs(max(p("seatLen"), p("topLen")))), ("clear", fs(room))]));
        }
    } else if (cp.bf() - p("seatGauge")) / 2.0 < 1.2 * d0 || p("seatGauge") / 2.0 - d0 / 2.0 < cp.tw() / 2.0 + cp.r_or0() {
        problems.push(t("conn.warn.seat-col", &[("g", fs(p("seatGauge"))), ("bf", fs(cp.bf()))]));
    }
    Made {
        built: true,
        setbacks: vec![Setback { member: beam, end: conn.end.clone(), by: face + p("gap") }],
        planes: vec![],
        cuts: vec![],
        plates,
        holes,
        bolts,
        welds,
        problems: uniq(problems),
        info: Some(
            Obj::new()
                .set("face", if on_web { "web" } else { "flange" })
                .set("skew", 0.0)
                .set("seat", true)
                .set("stiffened", p("seatStiff") == 1.0)
                .done(),
        ),
        bevels: vec![],
    }
}

/// `buildMoment(conn, ctx)`: the beam's two flanges bolted to plates that are shop-welded to the column (fillets, or a groove), its web to a shear tab
/// ([`build_shear_tab_017`]). The beam can slope; in plan it is square to the column.
pub fn build_moment(conn: &Conn, parts: &Drafts) -> Made {
    let (Some(bb), Some(cc)) = (parts.get(conn.beam.as_deref()), parts.get(conn.column.as_deref())) else {
        return fail(vec![t0("conn.err.part-missing")]);
    };
    let p = |k: &str| pn(conn, k);
    if bb.profile.kind != "I" || cc.profile.kind != "I" {
        return fail(vec![t0("conn.err.mo-kind")]);
    }
    let tab = build_shear_tab_017(conn, parts);
    if !tab.built {
        return tab;
    }
    let n0 = bb.m.at(&conn.end);
    let dir = norm(sub(if conn.end == "start" { bb.m.end } else { bb.m.start }, n0));
    let plan = norm([dir[0], dir[1], 0.0]);
    let (bp, cp) = (&bb.profile, &cc.profile);
    let sface = column_face(&cc.frame, cp.d(), cp.tw(), plan, cc.voff);
    let cos = dot(dir, sface.n);
    let (uu, vv) = (bb.frame.u, bb.frame.v);
    if sface.on_web && big(cc.voff) {
        return fail(vec![t0("conn.err.mo-beside")]);
    }
    if cos < 0.866 || dot(plan, sface.n) < 0.9999 || uu[2].abs() > 1e-3 || vv[2] < 0.0 {
        return fail(vec![t0("conn.err.mo-square")]);
    }
    let at = |s: f64, u: f64, v: f64| add(n0, add(mul(dir, s), add(mul(uu, u), mul(vv, v + bb.voff))));
    let pv = conn.params.to_value();
    let g = groove_of(&pv, "fp", p("fpT"));
    let root = g.root;
    let grooved = g.cjp || g.pjp;
    let tips = cp.bf() / 2.0 - sface.off;
    let clear = cp.d() - 2.0 * cp.tf();
    let ww = if sface.on_web { ((clear - 2.0 * root) * 10.0 + 1e-6).floor() / 10.0 } else { p("fpW") };
    let clip = if sface.on_web { min(if big(p("fpClip")) { p("fpClip") } else { (cp.r_or0() + 5.0).ceil() }, tips - 1.0) } else { 0.0 };
    let lean = dot(vv, sface.n);
    let starts = |sg: f64| (sface.off + root + p("fpT") / 2.0 * lean.abs() - (sg * (bp.d() + p("fpT")) / 2.0 + bb.voff) * lean) / cos;
    let rows = max(1.0, round(p("fpRows")));
    let setback0 = tab.setbacks.first().map_or(f64::NAN, |s| s.by);
    let first = setback0 - min(starts(1.0), starts(-1.0)) + p("fpFirst");
    let l = root + first + (rows - 1.0) * p("fpPitch") + p("fpEdge");
    if sface.on_web && l < tips + 1.0 {
        return fail(vec![t0("conn.err.mo-short")]);
    }
    let mut problems = tab.problems.clone();
    let mut plates = tab.plates.clone();
    let mut holes = tab.holes.clone();
    let mut bolts = tab.bolts.clone();
    let mut welds = tab.welds.clone();
    let w = min(p("fpW"), ww) / 2.0;
    let h = ww / 2.0;
    let grip = p("fpT") + bp.tf();
    let length = if big(p("fpL")) { p("fpL") } else { ceil5(grip + p("allowance")) };
    let d2 = bp.d() / 2.0;
    let colid = conn.column.clone().unwrap_or_default();
    let beam = conn.beam.clone().unwrap_or_default();
    let nrows = if rows.is_finite() && rows < MAX_N { rows as usize } else { 0 };
    for sg in [1.0, -1.0] {
        let key = format!("{}{}", conn.id, if sg > 0.0 { ".top" } else { ".bottom" });
        let v = sg * (d2 + p("fpT") / 2.0);
        let s0 = starts(sg);
        let (c0, c1) = (at(s0, 0.0, v), at(s0 + l - root, 0.0, v));
        let f0 = frame(c0, c1, 0.0);
        let mut pd = plate_draft(
            key.clone(),
            t0(if sg > 0.0 { "conn.role.mo-top" } else { "conn.role.mo-bottom" }),
            pl(p("fpT"), ww),
            conn.ps("plateGrade", "A36"),
            c0,
            c1,
            atan2(-dot(vv, f0.u), dot(vv, f0.v)) * 180.0 / PI,
            conn.column.clone(),
        );
        if sface.on_web {
            pd.outline = Some(json!({ "pts": [
                [0.0, clip - h], [clip, -h], [tips - root, -h], [l - root, -w],
                [l - root, w], [tips - root, h], [clip, h], [0.0, h - clip]
            ] }));
        }
        if big(g.bevel) && (g.cjp || big(g.depth)) {
            let edges: &[f64] = if sface.on_web { &[1.0, 5.0, 7.0] } else { &[3.0] };
            pd.preps = edges
                .iter()
                .enumerate()
                .map(|(i, &edge)| {
                    json!({ "id": format!("g{}", i + 1), "edge": edge, "type": if g.dbl { "double-bevel" } else { "bevel" }, "angle": g.bevel,
                        "land": g.land, "gap": root, "side": if sg > 0.0 { "near" } else { "far" } })
                })
                .collect();
        }
        plates.push(pd);
        for i in 0..nrows {
            for e in [1.0, -1.0] {
                let s = s0 + first + i as f64 * p("fpPitch");
                let u = e * p("fpGauge") / 2.0;
                holes.push(WHole { target: key.clone(), world: at(s, u, v), face: "plate", d: p("fpHole"), slot: None, wall: None });
                holes.push(WHole {
                    target: beam.clone(),
                    world: at(s, u, sg * (d2 - bp.tf() / 2.0)),
                    face: if sg > 0.0 { "top" } else { "bottom" },
                    d: p("fpHole"),
                    slot: None,
                    wall: None,
                });
                bolts.push(Bolt {
                    conn: Some(conn.id.clone()),
                    loose: None,
                    d: p("fpD"),
                    length,
                    grip,
                    grade: conn.pv("fpGrade"),
                    head: at(s, u, sg * (d2 + p("fpT"))),
                    axis: mul(vv, -sg),
                    kind: "BOLT".into(),
                    phase: f64::NAN,
                    also: None,
                    shop: false,
                });
            }
        }
        let along = if sface.on_web { ww - 2.0 * clip + 2.0 * (tips - root - clip) } else { ww };
        let between = [colid.clone(), key.clone()];
        if grooved {
            let mut wd = weld_of(&g.weld, conn, between, along, t0(if sface.on_web { "conn.weld.mo-web-cjp" } else { "conn.weld.mo-cjp" }));
            wd.x.moment = true;
            wd.x.open_dir = Some(mul(vv, sg));
            welds.push(wd);
        } else {
            let mut wd =
                fillet(conn, p("fpWeld"), between, 2.0 * along, t0(if sface.on_web { "conn.weld.mo-web" } else { "conn.weld.mo" }));
            wd.x.moment = true;
            wd.both = true;
            if !big(p("fpWeld")) {
                wd.pending = true;
            }
            welds.push(wd);
        }
    }
    let d0 = p("fpHole");
    let low = |e: f64, code: &str, problems: &mut Vec<String>| {
        if e < en_edge(1.2, p("fpD"), d0) {
            problems.push(t(code, &[("e", fs(e)), ("min", fs(1.2 * d0))]));
        }
    };
    low(p("fpEdge"), "conn.warn.mo-end", &mut problems);
    low(p("fpFirst"), "conn.warn.mo-beam-end", &mut problems);
    low((p("fpW") - p("fpGauge")) / 2.0, "conn.warn.mo-side", &mut problems);
    low((bp.bf() - p("fpGauge")) / 2.0, "conn.warn.mo-flange", &mut problems);
    if rows > 1.0 && p("fpPitch") < en_min(2.2, d0) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("fpPitch"))), ("min", fs(2.2 * d0))]));
    }
    if p("fpGauge") / 2.0 - 0.85 * p("fpD") < bp.tw() / 2.0 + bp.r_or0() {
        problems.push(t("conn.warn.mo-gauge", &[("g", fs(p("fpGauge")))]));
    }
    if !sface.on_web && p("fpW") > cp.bf() + 1e-6 {
        problems.push(t0("conn.warn.plate-wide"));
    }
    if sface.on_web && p("fpW") > ww {
        problems.push(t("conn.warn.web-plate-wide", &[("w", fs(p("fpW"))), ("clear", fs(ww))]));
    }
    groove_problems(&pv, "fp", &g, p("fpT"), &mut problems);
    let tab_high = max(
        (max(1.0, round(p("rows"))) - 1.0) * p("pitch") / 2.0 + p("edge") + (p("ev") + p("lift")).abs(),
        if p("out") > 0.0 && sface.on_web { p("baseH") / 2.0 } else { 0.0 },
    );
    let wedge = p("fpT") * lean.abs() / cos;
    if wedge > 5.0 {
        problems.push(t("conn.warn.mo-wedge", &[("gap", fs(wedge))]));
    }
    if tab_high > (d2 - 1.0) / cos {
        problems.push(t0("conn.warn.mo-tab"));
    }
    Made { plates, holes, bolts, welds, problems: uniq(problems), ..tab }
}

/// `clipHalf(ring, side)`: the part of a polygon where `side(point)` is not negative.
pub fn clip_half(ring: &[[f64; 2]], side: &dyn Fn([f64; 2]) -> f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let n = ring.len();
    for (i, a) in ring.iter().enumerate() {
        let Some(b) = ring.get((i + 1) % n) else { continue };
        let (pp, q) = (side(*a), side(*b));
        if pp >= 0.0 {
            out.push(*a);
        }
        if pp * q < 0.0 {
            out.push([a[0] + (b[0] - a[0]) * pp / (pp - q), a[1] + (b[1] - a[1]) * pp / (pp - q)]);
        }
    }
    out
}

/// What `tubePlate` gives: the rows and columns of the plate in a tube's end, the least width that goes through both walls with a weld outside them,
/// its width, and how far it stands out of the tube.
#[derive(Clone, Copy, Debug)]
pub struct TubePlate {
    pub rows: f64,
    pub cols: f64,
    pub least: f64,
    pub w: f64,
    pub ahead: f64,
}
/// `tubePlate(p, B, across)`: the plate in a tube's end: its rows and columns, how far it stands out of the tube, its width, and the least that goes
/// through both walls with a weld outside them.
pub fn tube_plate(conn: &Conn, b: &Draft, across: V3) -> TubePlate {
    let p = |k: &str| pn(conn, k);
    let rows = max(1.0, round(p("bolts")));
    let cols = max(1.0, round(p("tubeCols")));
    let tube_b = if dot(b.frame.u, across).abs() > 0.7 { b.profile.width } else { b.profile.depth };
    let least = tube_b + 2.0 * p("tubeWeld");
    TubePlate {
        rows,
        cols,
        least,
        w: if big(p("tubeW")) { p("tubeW") } else { max((cols - 1.0) * p("tubeGauge") + 2.0 * p("braceEdge"), ceil5(least)) },
        ahead: p("braceEdge") + (rows - 1.0) * p("bracePitch") + p("tubeEnd"),
    }
}

/// What `boltTubePlate` makes: the plate, its holes and bolts, what it warns of, its weld.
pub struct TubeMade {
    pub plate: PlateDraft,
    pub holes: Vec<WHole>,
    pub bolts: Vec<Bolt>,
    pub problems: Vec<String>,
    pub weld: Weld,
}
/// `boltTubePlate(conn, p, tb, { at, across, n, tg, target })`: that plate, its weld and its bolts. `at(x)`: the brace's axis, x from the tube's end into it;
/// `across`: in the gusset's plane, square to the brace; `n`: from the plate to the gusset; `tg`: the gusset's thickness, `target` its id.
pub fn bolt_tube_plate(conn: &Conn, tb: &TubePlate, at: &dyn Fn(f64) -> V3, across: V3, n: V3, tg: f64, target: &str) -> TubeMade {
    let p = |k: &str| pn(conn, k);
    let key = format!("{}.plate", conn.id);
    let (c0, c1) = (at(-tb.ahead), at(p("lap")));
    let f0 = frame(c0, c1, 0.0);
    let grip = tg + p("tubeT");
    let plate = plate_draft(
        key.clone(),
        t0("conn.role.tube-plate"),
        pl(p("tubeT"), round(tb.w * 100.0) / 100.0),
        conn.ps("plateGrade", "A36"),
        c0,
        c1,
        atan2(-dot(n, f0.u), dot(n, f0.v)) * 180.0 / PI,
        conn.brace.clone(),
    );
    let (mut holes, mut bolts, mut problems) = (Vec::new(), Vec::new(), Vec::new());
    let rows = if tb.rows.is_finite() && tb.rows < MAX_N { tb.rows as usize } else { 0 };
    let cols = if tb.cols.is_finite() && tb.cols < MAX_N { tb.cols as usize } else { 0 };
    for i in 0..rows {
        for k in 0..cols {
            let q = add(at(-p("tubeEnd") - i as f64 * p("bracePitch")), mul(across, (k as f64 - (tb.cols - 1.0) / 2.0) * p("tubeGauge")));
            holes.push(WHole { target: key.clone(), world: q, face: "plate", d: p("hole"), slot: None, wall: None });
            holes.push(WHole {
                target: target.to_string(),
                world: add(q, mul(n, grip / 2.0)),
                face: "plate",
                d: p("hole"),
                slot: None,
                wall: None,
            });
            bolts.push(Bolt {
                conn: Some(conn.id.clone()),
                loose: None,
                d: p("boltD"),
                length: ceil5(grip + p("allowance")),
                grip,
                grade: conn.pv("grade"),
                head: add(q, mul(n, p("tubeT") / 2.0 + tg)),
                axis: mul(n, -1.0),
                kind: "BOLT".into(),
                phase: f64::NAN,
                also: None,
                shop: false,
            });
        }
    }
    let e = min(p("braceEdge"), (tb.w - (tb.cols - 1.0) * p("tubeGauge")) / 2.0);
    if e < en_edge(1.2, p("boltD"), p("hole")) {
        problems.push(t("conn.warn.gu-edge", &[("e", fs(max(0.0, e))), ("min", fs(1.2 * p("hole")))]));
    }
    if tb.rows > 1.0 && p("bracePitch") < en_min(2.2, p("hole")) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("bracePitch"))), ("min", fs(2.2 * p("hole")))]));
    }
    if tb.cols > 1.0 && p("tubeGauge") < en_min(2.4, p("hole")) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("tubeGauge"))), ("min", fs(2.4 * p("hole")))]));
    }
    if tb.w < tb.least - 1e-6 {
        problems.push(t("conn.warn.gu-tube-narrow", &[("w", fs(tb.w)), ("min", fs(tb.least))]));
    }
    let brace = conn.brace.clone().unwrap_or_default();
    let mut weld = fillet(conn, p("tubeWeld"), [brace, key], 4.0 * p("lap"), t0("conn.weld.tube-plate"));
    weld.x.slot = Some((p("tubeT"), p("lap")));
    TubeMade { plate, holes, bolts, problems, weld }
}

/// `buildOnPlate(conn, p, B, S)`: a tube's plate bolted to a plate that is already in the model (one that came with it, or one that two braces share).
/// The brace stays as long as it is.
pub fn build_on_plate(conn: &Conn, bb: &Draft, ss: &Draft) -> Made {
    let p = |k: &str| pn(conn, k);
    let n_s = ss.frame.v;
    let d = norm(sub(if conn.end == "start" { bb.m.end } else { bb.m.start }, bb.m.at(&conn.end)));
    let axis = add(bb.m.at(&conn.end), mul(bb.frame.v, bb.voff));
    let mid = add(ss.frame.o, mul(n_s, ss.voff));
    let off = dot(sub(axis, mid), n_s);
    let n = mul(n_s, if off > 0.0 { -1.0 } else { 1.0 });
    let beside = (p("tubeT") + ss.profile.t()) / 2.0;
    if dot(d, n_s).abs() > 1e-3 || !square_to(&bb.profile.kind, &bb.frame, n_s) || (off.abs() - beside).abs() > TOL {
        return fail(vec![t("conn.err.gu-plate-face", &[("off", fs(beside))])]);
    }
    let across = cross(n_s, d);
    let tb = tube_plate(conn, bb, across);
    let mut problems: Vec<String> = Vec::new();
    let support = conn.support.clone().unwrap_or_default();
    let made = bolt_tube_plate(conn, &tb, &|x| add(axis, mul(d, x)), across, n, ss.profile.t(), &support);
    // the plate's own form, holes left out: how far each bolt is from its edge (under 0: beside it)
    let outline = ss.m.outline.clone().unwrap_or_else(|| crate::plate_shape::rect_outline(ss.frame.len, ss.profile.b()));
    let ring = crate::plate_shape::tessellate_loop(outline.get("pts").unwrap_or(&Value::Null), 7.5);
    let min_e = 1.2 * p("hole");
    let floor = en_edge(1.2, p("boltD"), p("hole"));
    let m_ = ring.len();
    let edge = crate::js::min_of(made.holes.iter().filter(|h| h.target == support).map(|h| {
        let g = sub(h.world, ss.frame.o);
        let q = [dot(g, ss.frame.x), dot(g, ss.frame.u)];
        let near = crate::js::min_of(ring.iter().enumerate().map(|(i, a)| {
            let b = ring.get((i + 1) % m_).copied().unwrap_or(*a);
            crate::connections::seg_dist([q[0], q[1], 0.0], [a[0], a[1], 0.0], [b[0], b[1], 0.0])
        }));
        if crate::plate_shape::in_polygon(q, &ring) { near } else { -near }
    }));
    if edge < floor {
        problems.push(t("conn.warn.gu-edge", &[("e", fs(max(0.0, edge))), ("min", fs(min_e))]));
    }
    // the gusset has to stop where the tube starts: what of it goes on, as wide as the tube, runs into the tube's end
    let half = (tb.least - 2.0 * p("tubeWeld")) / 2.0;
    let to = |c: [f64; 2]| {
        let g = sub(add(mid, add(mul(ss.frame.x, c[0]), mul(ss.frame.u, c[1]))), axis);
        [dot(g, d), dot(g, across)]
    };
    let pts: Vec<[f64; 2]> = ring.iter().map(|c| to(*c)).collect();
    let cut = clip_half(&clip_half(&pts, &|c| half - c[1]), &|c| half + c[1]);
    let past = max(0.0, crate::js::max_of(cut.iter().map(|c| c[0])));
    if past > TOL {
        problems.push(t("conn.warn.gu-plate-tube", &[("e", fs(past))]));
    }
    let mut all = made.problems.clone();
    all.extend(problems);
    Made {
        built: true,
        setbacks: vec![],
        planes: vec![],
        cuts: vec![],
        plates: vec![made.plate],
        holes: made.holes,
        bolts: made.bolts,
        welds: vec![made.weld],
        problems: uniq(all),
        info: Some(Obj::new().set("mode", "plate").set("setback", 0.0).done()),
        bevels: vec![],
    }
}

#[derive(Clone, Copy, PartialEq)]
enum GMode {
    Plate,
    Knife,
    Bolt,
}
/// `buildGusset(conn, ctx)` of 0.17: a brace end at a column or beam: a gusset plate shop-welded to that support, in the plane of the brace and the support's
/// axis; an angle or a flat bar bolted to it, a tube slotted over it and welded (knife plate), or (`tube` 1) a plate in the tube's end bolted to it, the
/// gusset being a plate of the model's own (`build_on_plate`). `conns`: the model's connections, for a base plate under the support.
pub fn build_gusset_017(conn: &Conn, parts: &Drafts, conns: &[Conn]) -> Made {
    let (Some(bb), Some(ss)) = (parts.get(conn.brace.as_deref()), parts.get(conn.support.as_deref())) else {
        return fail(vec![t0("conn.err.part-missing")]);
    };
    let p = |k: &str| pn(conn, k);
    let bp = &bb.profile;
    let kind = bp.kind.as_str();
    if !["L", "PL", "RHS", "CHS"].contains(&kind) {
        return fail(vec![t0("conn.err.gu-brace")]);
    }
    let bolted = p("tube") == 1.0 && (kind == "RHS" || kind == "CHS");
    if bolted && (p("tubeT") < 1.0 || p("lap") < 1.0 || (big(p("tubeW")) && p("tubeW") < 1.0)) {
        return fail(vec![t0("conn.err.gu-tube-size")]);
    }
    if bolted && ss.m.kind == "plate" {
        return build_on_plate(conn, bb, ss);
    }
    let n0 = bb.m.at(&conn.end);
    if crate::connections::seg_dist(n0, ss.m.start, ss.m.end) > TOL {
        return fail(vec![t0("conn.err.gu-off")]);
    }
    let d = norm(sub(if conn.end == "start" { bb.m.end } else { bb.m.start }, n0));
    let sx = ss.frame.x;
    let cr = cross(d, sx);
    if len(cr) < 0.2 {
        return fail(vec![t0("conn.err.gu-along")]);
    }
    let n_p = norm(cr);
    let mut wv = norm(cross(n_p, sx));
    if dot(wv, d) < 0.0 {
        wv = mul(wv, -1.0);
    }
    let (uu, vv, bv) = (bb.frame.u, bb.frame.v, bb.voff);
    let mut problems: Vec<String> = Vec::new();
    let tg = p("tp");
    let mut o = 0.0;
    let mut hole: Option<(&'static str, f64, f64)> = None;
    let mut leg_t = 0.0;
    let at = |s_: f64, u: f64, v: f64| add(n0, add(mul(d, s_), add(mul(uu, u), mul(vv, v + bv))));
    let across = cross(n_p, d);
    let tb = if bolted { Some(tube_plate(conn, bb, across)) } else { None };
    let side_n = if big(p("tubeSide")) { -1.0 } else { 1.0 };
    let mode;
    if let Some(tbp) = &tb {
        let _ = tbp;
        if !square_to(kind, &bb.frame, n_p) {
            return fail(vec![t0("conn.err.gu-tube-turn")]);
        }
        mode = GMode::Plate;
        o = dot(vv, n_p) * bv + side_n * (tg + p("tubeT")) / 2.0;
    } else if kind == "RHS" || kind == "CHS" {
        mode = GMode::Knife;
    } else if kind == "PL" {
        if dot(vv, n_p).abs() < 0.99 {
            return fail(vec![t0("conn.err.gu-turn")]);
        }
        mode = GMode::Bolt;
        leg_t = bp.t();
        o = dot(vv, n_p) * (-bp.t() / 2.0 + bv - tg / 2.0);
        hole = Some(("plate", z(p("braceGauge")), 0.0));
    } else {
        let leg1 = dot(vv, n_p).abs() > 0.99;
        let leg2 = dot(uu, n_p).abs() > 0.99;
        if !leg1 && !leg2 {
            return fail(vec![t0("conn.err.gu-turn")]);
        }
        mode = GMode::Bolt;
        leg_t = bp.t();
        let g = if big(p("braceGauge")) { p("braceGauge") } else { bp.b() / 2.0 };
        let h = bp.b() / 2.0;
        if leg1 {
            o = dot(vv, n_p) * (-h + bv - tg / 2.0);
            hole = Some(("bottom", -h + g, -h + bp.t() / 2.0));
        } else {
            o = dot(uu, n_p) * (-h - tg / 2.0) + dot(vv, n_p) * bv;
            hole = Some(("web", -h + bp.t() / 2.0, -h + g));
        }
        if bp.b() - g < en_edge(1.2, p("boltD"), p("hole")) {
            problems.push(t("conn.warn.gu-toe", &[("e", fs(bp.b() - g)), ("min", fs(1.2 * p("hole")))]));
        }
        if g - p("hole") / 2.0 < bp.t() {
            problems.push(t0("conn.warn.gu-heel"));
        }
    }
    // cut back: the brace's end corners clear of every member at the joint (beside it, or past its end) and of a base plate
    let (w2, h2) = (bp.width / 2.0, bp.depth / 2.0);
    let mut corners: Vec<V3> =
        [[-w2, -h2], [w2, -h2], [w2, h2], [-w2, h2]].iter().map(|[u, v]| add(mul(uu, *u), mul(vv, v + bv))).collect();
    if let Some(tbp) = &tb {
        for sg in [-1.0, 1.0] {
            corners.push(add(mul(vv, bv), add(mul(across, sg * tbp.w / 2.0), mul(d, -tbp.ahead))));
        }
    }
    let others: Vec<&Draft> =
        parts.list.iter().filter(|x| x.m.id != bb.m.id && crate::connections::seg_dist(n0, x.m.start, x.m.end) <= TOL).collect();
    let mut setback = 0.0;
    let need = |nn: V3, off: f64| -> f64 {
        let dn = dot(d, nn);
        if dn < 0.05 {
            return f64::INFINITY;
        }
        max(0.0, crate::js::max_of(corners.iter().map(|c| (off + p("braceGap") - dot(*c, nn)) / dn)))
    };
    for x in &others {
        let xa = x.frame.x;
        let nl = sub(d, mul(xa, dot(d, xa)));
        let xc: Vec<V3> = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
            .iter()
            .map(|[a, b]| add(mul(x.frame.u, a * x.profile.width / 2.0), mul(x.frame.v, b * x.profile.depth / 2.0 + x.voff)))
            .collect();
        let mut s_x = f64::INFINITY;
        if len(nl) > 1e-6 {
            let nn = norm(nl);
            s_x = need(nn, crate::js::max_of(xc.iter().map(|c| dot(*c, nn))));
        }
        for e in ["start", "end"] {
            if len(sub(x.m.at(e), n0)) > TOL {
                continue;
            }
            let ax = if e == "end" { xa } else { mul(xa, -1.0) };
            s_x = min(s_x, need(ax, 0.0));
        }
        if s_x.is_finite() {
            setback = max(setback, s_x);
        }
    }
    let base = conns.iter().find(|c| c.kind == "baseplate" && c.column.as_deref() == Some(ss.m.id.as_str()));
    let s_bottom = if ss.m.start[2] <= ss.m.end[2] { "start" } else { "end" };
    let on_base = base.filter(|_| len(sub(ss.m.at(s_bottom), n0)) <= TOL);
    let base_tp = base.map_or(f64::NAN, |c| pn(c, "tp"));
    if on_base.is_some() {
        setback = max(setback, need([0.0, 0.0, 1.0], base_tp));
    }
    let brace = conn.brace.clone().unwrap_or_default();
    let supp = conn.support.clone().unwrap_or_default();
    let setbacks = vec![Setback { member: brace.clone(), end: conn.end.clone(), by: setback }];
    // in the gusset's own coordinates: a along the support, w across (from the support's axis)
    let gc = |q: V3| [dot(sub(q, n0), sx), dot(sub(q, n0), wv)];
    let on_plane = |q: V3| add(q, mul(n_p, o - dot(sub(q, n0), n_p)));
    let (mut plates, mut holes, mut bolts, mut welds) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let gkey = format!("{}.gusset", conn.id);
    let grade = conn.pv("grade");
    if let Some(tbp) = &tb {
        let made = bolt_tube_plate(conn, tbp, &|x| at(setback + x, 0.0, 0.0), across, mul(n_p, side_n), tg, &gkey);
        plates.push(made.plate);
        for h in &made.holes {
            if h.target == gkey {
                pts.push(gc(h.world));
            }
        }
        holes.extend(made.holes);
        bolts.extend(made.bolts);
        welds.push(made.weld);
        problems.extend(made.problems);
        if p("tubeEnd") < en_edge(1.2, p("boltD"), p("hole")) {
            problems.push(t("conn.warn.gu-edge", &[("e", fs(p("tubeEnd"))), ("min", fs(1.2 * p("hole")))]));
        }
    } else if mode == GMode::Bolt {
        let nb = max(1.0, round(p("bolts")));
        let hl = hole.unwrap_or(("plate", 0.0, 0.0));
        let sg = sign(o - dot(sub(at(0.0, hl.1, hl.2), n0), n_p));
        let away = if sg == 0.0 || sg.is_nan() { 1.0 } else { sg };
        let grip = leg_t + tg;
        let bl = ceil5(grip + p("allowance"));
        let mut k = 0.0;
        while k < nb && k < MAX_N {
            let s_k = setback + p("braceEdge") + k * p("bracePitch");
            let pp = at(s_k, hl.1, hl.2);
            let q = on_plane(pp);
            holes.push(WHole { target: brace.clone(), world: pp, face: hl.0, d: p("hole"), slot: None, wall: None });
            holes.push(WHole { target: gkey.clone(), world: q, face: "plate", d: p("hole"), slot: None, wall: None });
            bolts.push(Bolt {
                conn: Some(conn.id.clone()),
                loose: None,
                d: p("boltD"),
                length: bl,
                grip,
                grade: grade.clone(),
                head: add(q, mul(n_p, -away * (tg / 2.0 + leg_t))),
                axis: mul(n_p, away),
                kind: "BOLT".into(),
                phase: f64::NAN,
                also: None,
                shop: false,
            });
            pts.push(gc(q));
            k += 1.0;
        }
        if p("braceEdge") < en_edge(1.2, p("boltD"), p("hole")) {
            problems.push(t("conn.warn.e1", &[("e", fs(p("braceEdge"))), ("min", fs(1.2 * p("hole")))]));
        }
        if nb > 1.0 && p("bracePitch") < en_min(2.2, p("hole")) {
            problems.push(t("conn.warn.pitch", &[("pitch", fs(p("bracePitch"))), ("min", fs(2.2 * p("hole")))]));
        }
    } else {
        for s_ in [setback, setback + p("lap")] {
            for c in &corners {
                pts.push(gc(on_plane(add(add(n0, mul(d, s_)), *c))));
            }
        }
        welds.push(fillet(conn, p("weld"), [brace.clone(), gkey.clone()], 4.0 * p("lap"), t0("conn.weld.knife")));
    }
    // the plate: from the support's face out past the bolts (or the lap), along the support as far as they need
    let sc: Vec<V3> = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
        .iter()
        .map(|[a, b]| add(mul(ss.frame.u, a * ss.profile.width / 2.0), mul(ss.frame.v, b * ss.profile.depth / 2.0 + ss.voff)))
        .collect();
    let w0 = crate::js::max_of(sc.iter().map(|c| dot(*c, wv)));
    let mg = if mode != GMode::Knife { p("braceEdge") } else { 2.0 * p("weld") + 10.0 };
    let mut a0 = crate::js::min_of(pts.iter().map(|q| q[0])) - mg;
    let mut a1 = crate::js::max_of(pts.iter().map(|q| q[0])) + mg;
    let w1 = crate::js::max_of(pts.iter().map(|q| q[1])) + mg;
    let need0 = crate::js::min_of(pts.iter().map(|q| q[0]));
    let need1 = crate::js::max_of(pts.iter().map(|q| q[0]));
    let s_a = [dot(sub(ss.m.start, n0), sx), dot(sub(ss.m.end, n0), sx)];
    let mut lo = min(s_a[0], s_a[1]);
    let mut hi = max(s_a[0], s_a[1]);
    if on_base.is_some() {
        if s_bottom == "start" {
            lo = max(lo, dot(sub(ss.m.start, n0), sx) + base_tp);
        } else {
            hi = min(hi, dot(sub(ss.m.end, n0), sx) - base_tp);
        }
    }
    for x in &others {
        if x.m.id == ss.m.id || dot(x.frame.x, wv).abs() < 0.5 {
            continue;
        }
        let xs: Vec<f64> = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
            .iter()
            .map(|[a, b]| {
                dot(
                    add(
                        add(sub(x.m.start, n0), mul(x.frame.u, a * x.profile.width / 2.0)),
                        mul(x.frame.v, b * x.profile.depth / 2.0 + x.voff),
                    ),
                    sx,
                )
            })
            .collect();
        let (xlo, xhi) = (crate::js::min_of(xs.iter().copied()), crate::js::max_of(xs.iter().copied()));
        if need1 <= xlo {
            hi = min(hi, xlo);
        } else if need0 >= xhi {
            lo = max(lo, xhi);
        }
    }
    if on_base.is_some() && s_bottom == "start" && dot(d, sx) > 0.0 {
        a0 = lo;
    }
    if on_base.is_some() && s_bottom == "end" && dot(d, sx) < 0.0 {
        a1 = hi;
    }
    a0 = max(a0, lo);
    a1 = min(a1, hi);
    let room = if mode != GMode::Knife { min(p("braceEdge"), 1.2 * p("hole")) } else { p("weld") };
    if a0 > need0 - room + 1e-6 || a1 < need1 + room - 1e-6 || a1 - a0 < 20.0 {
        problems.push(t0("conn.warn.gu-fit"));
    }
    if a1 - a0 < 20.0 {
        problems.push(t0("conn.err.gu-room"));
        return fail(problems);
    }
    // a gusset beside a tube's plate stops short of the tube: its corner is cut square to the brace
    let mut ring: Option<Vec<[f64; 2]>> = None;
    let mut top = w1;
    let mut foot = a1 - a0;
    if tb.is_some() {
        let (da, dw) = (dot(d, sx), dot(d, wv));
        let lim = setback - p("tubeEnd") + min(p("braceEdge"), p("tubeEnd"));
        let r = clip_half(&[[a0, w0], [a1, w0], [a1, w1], [a0, w1]], &|q| lim - q[0] * da - q[1] * dw);
        let on: Vec<f64> = r.iter().filter(|q| (q[1] - w0).abs() < 0.01).map(|q| q[0]).collect();
        foot = if on.len() > 1 { crate::js::max_of(on.iter().copied()) - crate::js::min_of(on.iter().copied()) } else { 0.0 };
        if foot < 20.0 {
            problems.push(t0("conn.err.gu-room"));
            return fail(problems);
        }
        a0 = crate::js::min_of(r.iter().map(|q| q[0]));
        a1 = crate::js::max_of(r.iter().map(|q| q[0]));
        top = crate::js::max_of(r.iter().map(|q| q[1]));
        ring = Some(r);
    }
    let wm = (w0 + top) / 2.0;
    let qa = |a: f64| add(n0, add(mul(n_p, o), add(mul(sx, a), mul(wv, wm))));
    let (c0, c1) = (qa(a0), qa(a1));
    let f0 = frame(c0, c1, 0.0);
    let rot = atan2(dot(wv, f0.v), dot(wv, f0.u)) * 180.0 / PI;
    let outline = ring.map(|r| {
        let turn = sg_or1(dot(frame(c0, c1, rot).u, wv));
        let l: Vec<Vec<f64>> = r.iter().map(|[a, w]| vec![a - a0, turn * (w - wm)]).collect();
        json!({ "pts": loop_json(&if turn > 0.0 { l } else { reverse_loop(&l) }) })
    });
    let profile_name =
        if outline.is_some() { pl(tg, round((top - w0) * 100.0) / 100.0) } else { format!("PL{}x{}", num1(tg), num1(round(w1 - w0))) };
    let mut gp =
        plate_draft(gkey.clone(), t0("conn.role.gusset"), profile_name, conn.ps("plateGrade", "A36"), c0, c1, rot, conn.support.clone());
    gp.outline = outline;
    plates.push(gp);
    welds.insert(0, fillet(conn, p("weld"), [supp, gkey], 2.0 * foot, t0("conn.weld.gusset")));
    let mode_s = match mode {
        GMode::Plate => "plate",
        GMode::Knife => "knife",
        GMode::Bolt => "bolt",
    };
    Made {
        built: true,
        setbacks,
        planes: vec![],
        cuts: vec![],
        plates,
        holes,
        bolts,
        welds,
        problems: uniq(problems),
        info: Some(Obj::new().set("mode", mode_s).set("setback", setback).done()),
        bevels: vec![],
    }
}

/// `buildPurlinCleat(conn, { parts })` (purlin.js, 0.17): a purlin that runs over a beam, held by a plate shop-welded to the beam's top and bolted to
/// the purlin's side. The plate belongs to the beam; the purlin only has holes. It stands on the beam's top flange, square to it on a slope too, flat
/// against the purlin's side: the downhill side, where the purlin leans on it, unless `side` says the other (a channel: its back).
/// `purlin`: the member the cleat holds (the connection's `support` is the beam under it).
pub fn build_purlin_cleat(conn: &Conn, purlin: &str, parts: &Drafts) -> Made {
    use crate::purlin::{Over, crossing_of};
    let (Some(pd), Some(sd)) = (parts.get(Some(purlin)), parts.get(conn.support.as_deref())) else {
        return fail(vec![t0("conn.err.part-missing")]);
    };
    let p = |k: &str| conn.p(k);
    let (pp, sp) = (&pd.profile, &sd.profile);
    if pp.kind != "RHS" && pp.kind != "C" {
        return fail(vec![t0("conn.err.pu-kind")]);
    }
    if !matches!(sp.kind.as_str(), "I" | "RHS" | "C") {
        return fail(vec![t0("conn.err.pu-support")]);
    }
    let Some(c) =
        crossing_of(&Over { profile: pp, frame: &pd.frame, voff: pd.voff }, &Over { profile: sp, frame: &sd.frame, voff: sd.voff })
    else {
        return fail(vec![t0("conn.err.pu-off")]);
    };
    if c.turn.abs() > 2.0 {
        let rot = (((pd.m.rotation + c.turn + 180.0) % 360.0) + 360.0) % 360.0 - 180.0;
        return fail(vec![t("conn.err.pu-turn", &[("deg", fs(c.turn.abs())), ("rot", fs(rot))])]);
    }
    let mut problems: Vec<String> = Vec::new();
    let tube = pp.kind == "RHS";
    let (x, up) = (pd.frame.x, c.up);
    // along the beam, downhill
    let down = mul(sd.frame.x, if sd.frame.x[2] > 1e-6 { -1.0 } else { 1.0 });
    let w = if !tube {
        mul(pd.frame.u, -1.0)
    } else {
        mul(pd.frame.u, (if dot(pd.frame.u, down) >= 0.0 { 1.0 } else { -1.0 }) * (if big(p("side")) { -1.0 } else { 1.0 }))
    };
    // on the beam's top, under the purlin's middle
    let base = add(c.q, mul(up, -(c.gap + pp.depth / 2.0)));
    let at = |along: f64, out: f64, high: f64| add(base, add(mul(x, along), add(mul(w, out), mul(up, high))));
    let face = pp.width / 2.0;
    let rows = crate::js::max(1.0, round(p("rows")));
    let cols = crate::js::max(1.0, round(p("cols")));
    let c0 = at(0.0, face + p("tp") / 2.0, 0.0);
    let c1 = at(0.0, face + p("tp") / 2.0, p("height"));
    let f0 = frame(c0, c1, 0.0);
    let key = format!("{}.plate", conn.id);
    let plate = PlateDraft {
        key: key.clone(),
        role: t0("conn.role.purlin"),
        profile_name: format!("PL{}x{}", num1(p("tp")), num1(p("width"))),
        material: {
            let g = conn.ps("plateGrade", "");
            if g.is_empty() { "A36".into() } else { g }
        },
        start: c0,
        end: c1,
        rotation: atan2(-dot(w, f0.u), dot(w, f0.v)) * 180.0 / PI,
        attach_to: conn.support.clone(),
        loose: false,
        outline: None,
        preps: vec![],
        kind: None,
    };
    let wall = if tube { pp.t.unwrap_or(f64::NAN) } else { pp.tw.unwrap_or(f64::NAN) };
    let through = tube && p("walls") != 0.0;
    let grip = p("tp") + if through { pp.b.unwrap_or(f64::NAN) } else { wall };
    let length = ceil5(grip + p("allowance"));
    let slot_edge = p("width") / 2.0 - (cols - 1.0) / 2.0 * p("gauge");
    let sl = crate::slot::slot_check(
        p("slotPu"),
        p("hole"),
        p("boltD"),
        slot_edge,
        min(p("height") - p("edge") - (rows - 1.0) * p("pitch"), p("edge")),
        &num1,
    );
    for q in &sl.warn {
        problems.push(q.text());
    }
    let (mut holes, mut bolts): (Vec<WHole>, Vec<Bolt>) = (Vec::new(), Vec::new());
    let us: Vec<f64> = (0..cols as usize).map(|i| ((cols - 1.0) / 2.0 - i as f64) * p("gauge")).collect();
    for i in 0..rows as usize {
        for &a in &us {
            let high = p("edge") + i as f64 * p("pitch");
            holes.push(WHole {
                target: key.clone(),
                world: at(a, face + p("tp") / 2.0, high),
                face: "plate",
                d: p("hole"),
                slot: if big(sl.run) { Some((sl.run, x)) } else { None },
                wall: None,
            });
            holes.push(WHole {
                target: purlin.to_string(),
                world: at(a, if through { 0.0 } else { face - wall / 2.0 }, high),
                face: "web",
                d: p("hole"),
                slot: None,
                wall: if tube && !through { Some(w) } else { None },
            });
            bolts.push(Bolt {
                conn: Some(conn.id.clone()),
                loose: None,
                d: p("boltD"),
                length,
                grip,
                grade: conn.pv("grade"),
                head: at(a, face + p("tp"), high),
                axis: mul(w, -1.0),
                kind: "BOLT".into(),
                phase: f64::NAN,
                also: None,
                shop: false,
            });
        }
    }
    // checks (warnings; EN 1993-1-8 Table 3.3 minimums as for the other connections)
    let d0 = p("hole");
    let last = p("edge") + (rows - 1.0) * p("pitch");
    let reach = (cols - 1.0) / 2.0 * p("gauge");
    let e2 = p("width") / 2.0 - reach;
    let e1 = min(p("height") - last, p("edge") - c.gap);
    if e1 < en_edge(1.2, p("boltD"), d0) {
        problems.push(t("conn.warn.e1", &[("e", fs(e1)), ("min", fs(1.2 * d0))]));
    }
    if e2 < en_edge(1.2, p("boltD"), d0) {
        problems.push(t("conn.warn.pu-side", &[("e", fs(e2)), ("min", fs(1.2 * d0))]));
    }
    if rows > 1.0 && p("pitch") < en_min(2.2, d0) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("pitch"))), ("min", fs(2.2 * d0))]));
    }
    if cols > 1.0 && p("gauge") - sl.run < en_min(2.2, d0) {
        problems.push(t("conn.warn.pitch", &[("pitch", fs(p("gauge") - sl.run)), ("min", fs(2.2 * d0))]));
    }
    // the flat of the purlin's side
    let flat = if tube { pp.ro.unwrap_or(0.0) } else { pp.tf.unwrap_or(f64::NAN) + pp.r.unwrap_or(0.0) };
    if p("edge") - c.gap - d0 / 2.0 < flat || last - c.gap + d0 / 2.0 > pp.depth - flat {
        problems.push(t("conn.warn.pu-flat", &[("lo", fs(flat)), ("hi", fs(pp.depth - flat))]));
    }
    if c.gap > 3.0 {
        problems.push(t("conn.warn.pu-gap", &[("gap", fs(c.gap))]));
    }
    if p("width") * dot(x, sd.frame.u).abs() > sp.width + 1e-6 {
        problems.push(t("conn.warn.pu-wide", &[("w", fs(p("width"))), ("b", fs(sp.width))]));
    }
    if min(c.s, pd.frame.len - c.s) < reach + 1.2 * d0 {
        problems.push(t("conn.warn.pu-end", &[("e", fs(max(0.0, min(c.s, pd.frame.len - c.s) - reach)))]));
    }
    let weld = Weld {
        conn: Some(conn.id.clone()),
        stair: None,
        kind: "fillet",
        size: p("weld"),
        between: [conn.support.clone().unwrap_or_default(), key],
        length: 2.0 * p("width"),
        r#where: t0("conn.weld.purlin"),
        all_round: false,
        open: false,
        both: false,
        groove: None,
        pending: false,
        x: WeldX::default(),
    };
    Made {
        built: true,
        setbacks: vec![],
        planes: vec![],
        plates: vec![plate],
        holes,
        bolts,
        welds: vec![weld],
        problems: uniq(problems),
        info: Some(
            Obj::new().set("face", "top").set("gap", c.gap).set("slope", f64::asin(sd.frame.x[2].abs().min(1.0)) * 180.0 / PI).done(),
        ),
        cuts: vec![],
        bevels: vec![],
    }
}
