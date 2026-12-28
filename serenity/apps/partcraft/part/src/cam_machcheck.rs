//! cam-machcheck.js (0.17.0): the travel check of PartCraft's named machines (DOM-free). Machine coordinates run from 0 to the
//! travel on each axis; a work-frame point p is at p + [`machine_place`]. Limits: the tool tip's work-frame position against the
//! travel (a rotary table moves the part too: not modelled); a lathe path is not checked. `seg` is the index of the first
//! offending move in `segments(paths with moves)`: the view marks it.

use crate::cam_fixes::{feed_fix, pocket_fix};
use crate::cam_kin::{mul_mv, solve_angles};
use crate::cam_machlib::work_origin_at;
use crate::cam_machview::machine_shapes;
use crate::cam_paths::{PathError, seg_points, segments};
use crate::js;
use crate::jv;
use serde_json::Value;

type V3 = [f64; 3];

fn v3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn mat(v: Option<&Value>) -> [[f64; 3]; 3] {
    let a = jv::arr(v);
    let row = |i: usize| v3(a.get(i));
    [row(0), row(1), row(2)]
}
fn live(paths: &[Value]) -> Vec<Value> {
    paths.iter().filter(|p| jv::truthy(p.get("moves")) && !jv::arr(p.get("moves")).is_empty()).cloned().collect()
}

/// `kindOfPath(live, id)`: the kind of the path of operation `id` (None when there is none, or it has no kind).
pub fn kind_of_path(live: &[Value], id: Option<&Value>) -> Option<Value> {
    let p = live.iter().find(|x| jv::strict_eq(x.get("op").and_then(|o| o.get("id")), id))?;
    p.get("kind").cloned()
}

/// `fixOf(f)`: `{fix: f}`, or nothing.
pub fn fix_of(f: Option<Value>) -> Vec<(&'static str, Value)> {
    match f {
        Some(v) if jv::truthy(Some(&v)) => vec![("fix", v)],
        _ => vec![],
    }
}

fn perr(e: PathError) -> String {
    format!("{e:?}")
}

fn frame_point(fr: Option<&Value>, p0: V3) -> V3 {
    let Some(fr) = fr.filter(|f| jv::truthy(Some(f))) else { return p0 };
    if jv::truthy(fr.get("Q")) {
        return mul_mv(mat(fr.get("Q")), p0);
    }
    if jv::truthy(fr.get("o")) {
        let o = v3(fr.get("o"));
        return [p0[0] + o[0], p0[1] + o[1], p0[2] + o[2]];
    }
    p0
}

/// `machinePlace(paths, setup, stock)`: where the work frame sits on the machine, per axis: the typed work origin, and for an axis
/// not typed the stock centred on the table (X, Y) and the program's highest point (clearance planes included) at the top of Z.
/// A machine point is a work-frame point plus this. None with no machine.
pub fn machine_place(paths: &[Value], setup: &Value, stock: Option<&Value>) -> Result<Option<V3>, String> {
    let mc = setup.get("machine").filter(|m| jv::truthy(Some(m)));
    let Some(def) = mc.and_then(|m| m.get("def")).filter(|d| jv::truthy(Some(d))) else { return Ok(None) };
    let atv = work_origin_at(Some(def), mc);
    let live = live(paths);
    let travel = v3(def.get("travel"));
    let mut at: [Option<f64>; 3] = [None; 3];
    for (k, slot) in at.iter_mut().enumerate() {
        *slot = jv::arr(Some(&atv)).get(k).and_then(|v| jv::as_num(Some(v))).filter(|x| !x.is_nan());
    }
    let (smin, smax) = stock.map_or((Value::Null, Value::Null), |s| {
        (s.get("min").cloned().unwrap_or(Value::Null), s.get("max").cloned().unwrap_or(Value::Null))
    });
    for k in 0..2 {
        if at[k].is_none() {
            let mid =
                if jv::truthy(Some(&smin)) && jv::truthy(Some(&smax)) { (v3(Some(&smin))[k] + v3(Some(&smax))[k]) / 2.0 } else { 0.0 };
            at[k] = Some(travel[k] / 2.0 - mid);
        }
    }
    if at[2].is_none() {
        let mut hi = 0.0;
        for s in segments(&live, None).map_err(perr)? {
            if kind_of_path(&live, s.get("op")).and_then(|k| k.as_str().map(str::to_string)).as_deref() == Some("lathe") {
                continue;
            }
            for q in seg_points(&s, 0.5).map_err(perr)? {
                let p = frame_point(s.get("fr").filter(|f| jv::truthy(f.get("Q"))), v3(Some(&q)));
                hi = js::max(hi, p[2]);
            }
        }
        at[2] = Some(travel[2] - hi);
    }
    Ok(Some([at[0].unwrap_or(f64::NAN), at[1].unwrap_or(f64::NAN), at[2].unwrap_or(f64::NAN)]))
}

fn first_seg(segs: &[Value], op: Option<&Value>) -> f64 {
    segs.iter().position(|s| jv::strict_eq(s.get("op"), op)).map_or(0.0, |i| i as f64)
}

struct Worst {
    key: String,
    rec: Value,
}

/// `travelCheck(paths, setup, stock, fixtures)`: where a program leaves the machine, `[{kind: 'travel' | 'rotary' | 'pockets' |
/// 'rpm' | 'feed' | 'table', op, seg, ...}]`; `[]` with no machine chosen. `fixtures`: `[{name, min, max}]` in the work frame.
pub fn travel_check(paths: &[Value], setup: &Value, stock: Option<&Value>, fixtures: &[Value]) -> Result<Vec<Value>, String> {
    let mc = setup.get("machine").filter(|m| jv::truthy(Some(m)));
    let Some(def) = mc.and_then(|m| m.get("def")).filter(|d| jv::truthy(Some(d))) else { return Ok(vec![]) };
    let mut out: Vec<Value> = Vec::new();
    let live = live(paths);
    let segs = segments(&live, None).map_err(perr)?;
    let at = machine_place(paths, setup, stock)?.unwrap_or([f64::NAN; 3]);
    let travel = v3(def.get("travel"));
    let mut worst: Vec<Worst> = Vec::new();
    let mut rot_seen: Vec<String> = Vec::new();
    let kin = jv::obj(vec![
        (
            "kin",
            if jv::truthy(mc.and_then(|m| m.get("kin"))) {
                mc.and_then(|m| m.get("kin")).cloned().unwrap_or(Value::Null)
            } else {
                "none".into()
            },
        ),
        (
            "rotaryIn",
            if jv::truthy(mc.and_then(|m| m.get("rotaryIn"))) {
                mc.and_then(|m| m.get("rotaryIn")).cloned().unwrap_or(Value::Null)
            } else {
                "table".into()
            },
        ),
        ("tiltMax", jv::num(360.0)),
    ]);
    for (i, s) in segs.iter().enumerate() {
        let sop = s.get("op");
        if kind_of_path(&live, sop).and_then(|k| k.as_str().map(str::to_string)).as_deref() == Some("lathe") {
            continue;
        }
        let fr = s.get("fr");
        let mut pts: Vec<Value> = Vec::new();
        if i == 0 {
            pts.push(s.get("a").cloned().unwrap_or(Value::Null));
        }
        pts.extend(seg_points(s, 0.5).map_err(perr)?);
        for p0 in &pts {
            let p = frame_point(fr, v3(Some(p0)));
            for k in 0..3 {
                let m = p[k] + at[k];
                let ax = ["X", "Y", "Z"][k];
                let (side, by) = if m < -1e-6 {
                    ("min", -m)
                } else if m > travel[k] + 1e-6 {
                    ("max", m - travel[k])
                } else {
                    continue;
                };
                let key = format!("{}{ax}{side}", js::str_of(sop));
                match worst.iter_mut().find(|w| w.key == key) {
                    None => {
                        let order = worst.len();
                        worst.push(Worst {
                            key,
                            rec: jv::obj(vec![
                                ("kind", "travel".into()),
                                ("op", sop.cloned().unwrap_or(Value::Null)),
                                ("axis", ax.into()),
                                ("side", side.into()),
                                ("by", jv::num(by)),
                                ("seg", jv::num(i as f64)),
                                ("order", jv::num(order as f64)),
                            ]),
                        });
                    }
                    Some(w) => {
                        if by > jv::n(&w.rec, "by") {
                            jv::set(&mut w.rec, "by", jv::num(by));
                        }
                    }
                }
            }
        }
        // rotary angles of a leaning tool
        let dir: Option<V3> = if jv::truthy(s.get("ta")) {
            Some(v3(s.get("ta")))
        } else if fr.is_some_and(|f| jv::truthy(f.get("Q"))) {
            Some(mul_mv(mat(fr.and_then(|f| f.get("Q"))), [0.0, 0.0, 1.0]))
        } else {
            None
        };
        let Some(dir) = dir else { continue };
        if jv::s(&kin, "kin") == "none" {
            continue;
        }
        let ck = format!("{}:{}", js::str_of(sop), dir.iter().map(|v| js::to_fixed(*v, 4)).collect::<Vec<_>>().join(","));
        if rot_seen.contains(&ck) {
            continue;
        }
        rot_seen.push(ck);
        let Ok(ang) = solve_angles(&kin, dir, None) else { continue };
        for a in ["a", "b", "c"] {
            let v = ang.get(a).and_then(|x| jv::as_num(Some(x)));
            let lim = def.get("rotary").and_then(|r| r.get(a)).filter(|l| jv::truthy(Some(l)));
            let (Some(v), Some(l)) = (v, lim) else { continue };
            let (l0, l1) =
                (jv::as_num(jv::arr(Some(l)).first()).unwrap_or(f64::NAN), jv::as_num(jv::arr(Some(l)).get(1)).unwrap_or(f64::NAN));
            let (lo, hi) = (v < l0 - 1e-6, v > l1 + 1e-6);
            if !lo && !hi {
                continue;
            }
            let side = if lo { "min" } else { "max" };
            let key = format!("{}rot{a}{side}", js::str_of(sop));
            let by = if lo { l0 - v } else { v - l1 };
            match worst.iter_mut().find(|w| w.key == key) {
                None => {
                    let order = worst.len();
                    worst.push(Worst {
                        key,
                        rec: jv::obj(vec![
                            ("kind", "rotary".into()),
                            ("op", sop.cloned().unwrap_or(Value::Null)),
                            ("axis", js::upper(a).into()),
                            ("side", side.into()),
                            ("by", jv::num(by)),
                            ("angle", jv::num(v)),
                            ("seg", jv::num(i as f64)),
                            ("order", jv::num(order as f64)),
                        ]),
                    });
                }
                Some(w) => {
                    if by > jv::n(&w.rec, "by") {
                        jv::set(&mut w.rec, "by", jv::num(by));
                        jv::set(&mut w.rec, "angle", jv::num(v));
                    }
                }
            }
        }
    }
    worst.sort_by(|a, b| jv::n(&a.rec, "order").partial_cmp(&jv::n(&b.rec, "order")).unwrap_or(std::cmp::Ordering::Equal));
    for mut w in worst {
        jv::del(&mut w.rec, "order");
        out.push(w.rec);
    }
    // tools above the pockets, spindle held at the maximum
    let mut seen_tool: Vec<Value> = Vec::new();
    let pockets = jv::as_num(def.get("pockets")).unwrap_or(f64::NAN);
    for p in &live {
        if jv::truthy(p.get("copy")) {
            continue;
        }
        let opid = p.get("op").and_then(|o| o.get("id")).cloned().unwrap_or(Value::Null);
        let tool = p.get("tool").filter(|t| jv::truthy(Some(t)));
        if pockets > 0.0
            && tool.is_some_and(|t| jv::n(t, "number") > pockets)
            && !seen_tool.iter().any(|x| jv::strict_eq(Some(x), Some(&opid)))
        {
            seen_tool.push(opid.clone());
            let mut rec = vec![
                ("kind", Value::from("pockets")),
                ("op", opid.clone()),
                ("tool", tool.and_then(|t| t.get("number").cloned()).unwrap_or(Value::Null)),
                ("pockets", jv::num(pockets)),
                ("seg", jv::num(first_seg(&segs, p.get("op").and_then(|o| o.get("id"))))),
            ];
            rec.extend(fix_of(pocket_fix(p, pockets)));
            out.push(jv::obj(rec));
        }
        let sp = p.get("speeds").filter(|s| jv::truthy(Some(s)));
        if sp.is_some_and(|s| jv::is_str(s.get("clamped"), "max")) {
            out.push(jv::obj(vec![
                ("kind", "rpm".into()),
                ("op", opid.clone()),
                ("rpm", sp.and_then(|s| s.get("rpm").cloned()).unwrap_or(Value::Null)),
                ("seg", jv::num(first_seg(&segs, Some(&opid)))),
            ]));
        }
        let feed_max = jv::as_num(def.get("feedMax")).unwrap_or(0.0);
        if let Some(s) = sp {
            if feed_max != 0.0 && !feed_max.is_nan() && jv::n(s, "feed") > js::max(feed_max, 0.0) + 1e-6 {
                let mut rec = vec![
                    ("kind", Value::from("feed")),
                    ("op", opid.clone()),
                    ("feed", s.get("feed").cloned().unwrap_or(Value::Null)),
                    ("max", jv::num(feed_max)),
                    ("seg", jv::num(first_seg(&segs, Some(&opid)))),
                ];
                rec.extend(fix_of(feed_fix(p, feed_max)));
                out.push(jv::obj(rec));
            }
        }
    }
    if let Some(sh) = machine_shapes(Some(def), Some(at), stock, fixtures) {
        for o in sh.over {
            out.push(jv::obj(vec![
                ("kind", "table".into()),
                ("what", o.what.into()),
                ("side", o.side.into()),
                ("by", jv::num(o.by)),
                ("seg", jv::num(0.0)),
            ]));
        }
    }
    Ok(out)
}
