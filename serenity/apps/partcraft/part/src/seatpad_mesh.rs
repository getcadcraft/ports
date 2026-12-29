//! seatpad-mesh.js (0.17.0): the mesh kernel's Seating pad (a kind of Printed hardware; the data and the rules are in `seatpad`).
//! `seatpad_tools(f, ctx)` → the feature result of FEATURES.hardware for a pad:
//!   1. the wall point: the line through `wallAt` along `wallDir` meets the part as it is now; the nearest hit whose face looks out is the point A;
//!   2. the facing n: square to the wall (a plane fitted to four rays round A), or a base plane's or a world axis's normal turned to look out;
//!   3. rays along n under the footprint (grown by the draft and the foot) find the wall's height at each place; a place with no wall refuses;
//!   4. Add: the column from `height` down to the overlap below the lowest wall point, round: one revolved outline, rectangle: a tapered extrusion;
//!      the typed hole is cut from the pad alone. Cut: a straight prism from `sink` below A to past the highest wall point.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{Ctx, FR, Out, Tool};
use crate::seatpad::{
    FOOT_GAP, SEAT_FLOOR, SEAT_OVERLAP, bumper_facts, line_hits, seat_effective, seat_grown, seat_half, seat_samples, seatpad_problem,
};
use crate::vec as v;
use cc_manifold::{CrossSection, FillRule, Manifold, Status};
use serde_json::{Value, json};

type P2 = [f64; 2];
fn r6(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn pt3(a: [f64; 3]) -> Value {
    json!(a.map(|x| jv::num(r6(x))))
}
fn vec3(f: &Value, k: &str) -> [f64; 3] {
    let a = jv::arr(f.get(k));
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// The words of a message: the catalog text for a key and its values.
pub type Say<'a> = &'a dyn Fn(&str, &[(&str, F)]) -> String;

/// `seatpadTools(f, ctx, lib)`, the messages worded by the catalog.
pub fn seatpad_tools(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    seatpad_tools_with(f, ctx, &t)
}
/// `seatpadTools` with the wording of messages given (the oracle runs the JS with no catalog, so a message is its key).
pub fn seatpad_tools_with(f0: &Value, ctx: &mut Ctx, say: Say) -> FR<Out> {
    if let Some(prob) = seatpad_problem(f0) {
        let key = prob.get(0).and_then(Value::as_str).unwrap_or("").to_string();
        let vars: Vec<(String, F)> = prob
            .get(1)
            .and_then(Value::as_object)
            .map(|o| {
                o.iter().map(|(k, x)| (k.clone(), if let Some(n) = x.as_f64() { F::N(n) } else { F::S(js::string_of(Some(x))) })).collect()
            })
            .unwrap_or_default();
        let vs: Vec<(&str, F)> = vars.iter().map(|(k, x)| (k.as_str(), x.clone())).collect();
        return Err(say(&key, &vs));
    }
    let bumper = bumper_facts(f0);
    let printed = bumper.is_some() && jv::is_true(f0.get("printedPad"));
    let f = seat_effective(f0);
    let n_ = |k: &str| jv::n(&f, k);
    let Some(body) = ctx.body.clone().filter(|b| !b.is_empty()) else { return Err(say("hardware.err.seat_nowall", &[])) };
    let gm = body.get_mesh();
    let np = gm.num_prop as usize;
    let nv = gm.vert_properties.len() / np.max(1);
    let mut p = vec![0.0; nv * 3];
    for i in 0..nv {
        for k in 0..3 {
            p[i * 3 + k] = f64::from(gm.vert_properties[i * np + k]);
        }
    }
    let idx: Vec<usize> = gm.tri_verts.iter().map(|&i| i as usize).collect();
    let part_res = jv::as_num(ctx.part.get("resolution")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(64.0);
    let res = js::max(8.0, js::min(720.0, js::round(part_res))) as usize;
    let add = jv::s(&f, "op") != "cut";
    let at = |o: [f64; 3], d: [f64; 3], s: f64| [o[0] + d[0] * s, o[1] + d[1] * s, o[2] + d[2] * s];

    // 1. the wall point
    let wall_at = vec3(&f, "wallAt");
    let d = v::norm(vec3(&f, "wallDir"));
    let mut hits = line_hits(&p, &idx, wall_at, d);
    hits.retain(|h| h.up);
    hits.sort_by(|a, b| js::abs(a.t).partial_cmp(&js::abs(b.t)).unwrap_or(std::cmp::Ordering::Equal));
    let Some(first) = hits.first().copied() else { return Err(say("hardware.err.seat_nowall", &[])) };
    let a_pt = at(wall_at, d, first.t);
    let half = seat_half(&f);
    let min_half = js::min(half[0], half[1]);

    // 2. the facing
    let facing = jv::s(&f, "facing");
    let mut n: [f64; 3];
    if facing == "plane" || facing == "axis" {
        n = if facing == "plane" {
            v::base_plane(jv::s(&f, "facePlane")).map_or([f64::NAN; 3], |fr| fr.n)
        } else {
            match jv::s(&f, "faceAxis") {
                "x" => [1.0, 0.0, 0.0],
                "y" => [0.0, 1.0, 0.0],
                _ => [0.0, 0.0, 1.0],
            }
        };
        if v::dot(n, d) < 0.0 {
            n = v::mul(n, -1.0);
        }
        if v::dot(n, d) < 0.2 {
            return Err(say("hardware.err.seat_facing", &[]));
        }
    } else {
        n = first.n;
        let e1 = v::norm(v::cross(d, if js::abs(d[0]) < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
        let e2 = v::cross(d, e1);
        let r = js::max(0.05, 0.5 * min_half);
        let near = |o: [f64; 3]| -> Option<[f64; 3]> {
            let mut hs = line_hits(&p, &idx, o, d);
            hs.retain(|x| x.up);
            hs.sort_by(|a, b| js::abs(a.t).partial_cmp(&js::abs(b.t)).unwrap_or(std::cmp::Ordering::Equal));
            hs.first().filter(|h| js::abs(h.t) < 3.0 * r + 1.0).map(|h| at(o, d, h.t))
        };
        let q = [near(at(a_pt, e1, r)), near(at(a_pt, e1, -r)), near(at(a_pt, e2, r)), near(at(a_pt, e2, -r))];
        if let [Some(q0), Some(q1), Some(q2), Some(q3)] = q {
            let c = v::cross(v::sub(q0, q1), v::sub(q2, q3));
            if v::len(c) > 1e-9 {
                n = v::norm(c);
            }
        }
        if v::dot(n, d) < 0.0 {
            n = v::mul(n, -1.0);
        }
    }
    let fr0 = v::frame_for(n, a_pt);
    let ang = jv::as_num(f.get("angle")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0) * std::f64::consts::PI / 180.0;
    let x = v::add(v::mul(fr0.x, js::cos(ang)), v::mul(fr0.y, js::sin(ang)));
    let y = v::cross(n, x);
    let frame = v::Frame { o: a_pt, x, y, n };

    // 3. the wall under the footprint
    struct Wall {
        z: f64,
        inner: Option<f64>,
    }
    let wall_probe = |u: f64, vv: f64, win: f64| -> Option<Wall> {
        let q = v::add(a_pt, v::add(v::mul(x, u), v::mul(y, vv)));
        let hs: Vec<_> = line_hits(&p, &idx, q, n).into_iter().filter(|h| js::abs(h.t) <= win).collect();
        let ups: Vec<_> = hs.iter().filter(|h| h.up).collect();
        let top = ups.last()?;
        let below: Vec<_> = hs.iter().filter(|h| !h.up && h.t < top.t - 1e-6).collect();
        Some(Wall { z: top.t, inner: below.last().map(|h| h.t) })
    };
    let h_top = if add { n_("height") } else { 0.0 };
    let mut zb = -1.0;
    let mut probes: Vec<(f64, f64, Wall)> = Vec::new();
    let shape = jv::s(&f, "shape").to_string();
    for _ in 0..6 {
        let [rx, ry] = if add { seat_grown(&f, h_top - zb) } else { half };
        let win = 2.0 * js::hypot2(rx, ry) + h_top + 5.0;
        let mut list = Vec::new();
        for [u, vv] in seat_samples(&shape, rx, ry) {
            match wall_probe(u, vv, win) {
                Some(w) => list.push((u, vv, w)),
                None => return Err(say("hardware.err.seat_partial", &[])),
            }
        }
        probes = list;
        let nb = probes.iter().fold(f64::INFINITY, |m, q| js::min(m, q.2.z)) - SEAT_OVERLAP;
        let done = js::abs(nb - zb) < 1e-6;
        zb = nb;
        if done {
            break;
        }
    }
    let zmax = probes.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q.2.z));
    let zmin = probes.iter().fold(f64::INFINITY, |m, q| js::min(m, q.2.z));
    let ring = &probes[probes.len().saturating_sub(16)..];
    let zf = if shape == "round" { ring.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q.2.z)) } else { 0.0 };
    let mut info = json!({"seat": {"at": pt3(a_pt), "n": pt3(n), "low": jv::num(r6(zmin)), "high": jv::num(r6(zmax)),
        "top": if add { jv::num(r6(h_top)) } else { Value::Null }, "bottom": jv::num(r6(zb))}});

    let circle = |r: f64| -> Vec<P2> {
        (0..res)
            .map(|i| {
                [
                    r * js::cos(2.0 * std::f64::consts::PI * i as f64 / res as f64),
                    r * js::sin(2.0 * std::f64::consts::PI * i as f64 / res as f64),
                ]
            })
            .collect()
    };
    let poly = |loops: Vec<Vec<P2>>| CrossSection::new(&loops, FillRule::Positive);
    let rect = |hx: f64, hy: f64| -> Vec<P2> { vec![[-hx, -hy], [hx, -hy], [hx, hy], [-hx, hy]] };
    let mut warns: Vec<String> = Vec::new();
    let m: Manifold =
        if add {
            if h_top <= zmax + 1e-3 {
                return Err(say("hardware.err.seat_low", &[("need", F::N(r6(zmax))), ("have", F::N(r6(h_top)))]));
            }
            let tg = js::tan(n_("draft") * std::f64::consts::PI / 180.0);
            let foot = jv::as_num(f.get("fillet")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
            let mut body_m: Manifold;
            if shape == "round" {
                if foot > 0.0 && h_top < zf + foot + 1e-3 {
                    return Err(say("hardware.err.seat_foot_high", &[("need", F::N(r6(zf + foot))), ("have", F::N(r6(h_top)))]));
                }
                let r0 = n_("size") / 2.0;
                let rs = |z: f64| r0 + (h_top - z) * tg;
                let pts: Vec<P2> = if foot > 0.0 {
                    let cx = rs(zf + foot) + foot;
                    let cy = zf + foot;
                    let n2 = js::max(6.0, js::round(res as f64 / 4.0)) as usize;
                    let mut pts = vec![[0.0, zb], [cx, zb]];
                    for i in 0..=n2 {
                        let b = 1.5 * std::f64::consts::PI - (std::f64::consts::PI / 2.0) * i as f64 / n2 as f64;
                        pts.push([cx + foot * js::cos(b), cy + foot * js::sin(b)]);
                    }
                    pts.push([r0, h_top]);
                    pts.push([0.0, h_top]);
                    pts
                } else {
                    vec![[0.0, zb], [rs(zb), zb], [r0, h_top], [0.0, h_top]]
                };
                body_m = Manifold::revolve(&poly(vec![pts]).to_polygons(), res as i32, 360.0);
            } else {
                let bx = half[0] + (h_top - zb) * tg;
                let by = half[1] + (h_top - zb) * tg;
                body_m = Manifold::extrude(&poly(vec![rect(bx, by)]).to_polygons(), h_top - zb, 0, 0.0, [half[0] / bx, half[1] / by])
                    .translate([0.0, 0.0, zb]);
            }
            if jv::s(&f, "holeMode") == "typed" {
                let want = n_("depth");
                let dep = if want > 0.0 { js::min(want, h_top - zb) } else { h_top - zb };
                let hole = Manifold::extrude(&poly(vec![circle(n_("hole") / 2.0)]).to_polygons(), dep + 1e-3, 0, 0.0, [1.0, 1.0])
                    .translate([0.0, 0.0, h_top - dep]);
                body_m = body_m.subtract(&hole);
            }
            let poke = probes.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q.2.inner.map_or(0.0, |i| i - zb)));
            if poke > 1e-6 {
                warns.push(say("hardware.warn.seat_through", &[("over", F::S(js::num_str(r6(poke))))]));
            }
            body_m
        } else {
            let top = zmax + 1.0;
            let low = -n_("sink");
            if bumper.is_some() {
                let inner: Vec<f64> = probes.iter().filter_map(|q| q.2.inner).collect();
                if let Some(mx) = inner.iter().copied().reduce(js::max) {
                    if mx > low - SEAT_FLOOR {
                        return Err(say(
                            "hardware.err.seat_floor",
                            &[("wall", F::S(js::num_str(r6(-mx)))), ("depth", F::S(js::num_str(r6(n_("sink")))))],
                        ));
                    }
                }
            }
            let loops = if shape == "round" { vec![circle(n_("size") / 2.0)] } else { vec![rect(half[0], half[1])] };
            Manifold::extrude(&poly(loops).to_polygons(), top - low, 0, 0.0, [1.0, 1.0]).translate([0.0, 0.0, low])
        };
    if m.status() != Status::NoError || m.is_empty() {
        return Err(say("hardware.err.not_solid", &[]));
    }
    let placed = crate::kernel::xf(&m, &v::frame_matrix(&frame));
    if placed.status() != Status::NoError || placed.is_empty() {
        return Err(say("hardware.err.not_solid", &[]));
    }
    let placed = ctx.t(placed);
    let mut tools = vec![Tool { m: placed, op: if add { "add" } else { "cut" }.to_string(), surfs: Some(json!([])) }];
    if let Some(b) = &bumper {
        jv::set(&mut info, "bumper", b.clone());
    }
    if printed {
        let Some(b) = &bumper else { return Err(say("hardware.err.not_solid", &[])) };
        let (bmin, bmax) = body.bounding_box();
        let (bd, bh) = (jv::n(b, "d"), jv::n(b, "h"));
        let h = bd / 2.0;
        let at2 = [bmax[0] + FOOT_GAP + h, bmin[1], (bmin[2] + bmax[2]) / 2.0];
        let loops = if jv::s(b, "shape") == "square" { vec![rect(h, h)] } else { vec![circle(h)] };
        let foot = Manifold::extrude(&poly(loops).to_polygons(), bh, 0, 0.0, [1.0, 1.0]).rotate(-90.0, 0.0, 0.0).translate(at2);
        tools.push(Tool { m: ctx.t(foot), op: "add".to_string(), surfs: Some(json!([])) });
        jv::set(&mut info, "foot", json!({"at": pt3(at2), "d": jv::num(bd), "h": jv::num(bh)}));
    }
    let fid = jv::s(f0, "id").to_string();
    ctx.candidates.set(&fid, Vec::new());
    let mut out = Out { tools: Some(tools), info: Some(info), ..Out::default() };
    if !warns.is_empty() {
        out.warning = Some(warns.join(" "));
    }
    Ok(out)
}
