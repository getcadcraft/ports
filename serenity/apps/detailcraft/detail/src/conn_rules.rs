//! connections.js, the parts that decide things without drawing anything: which beam ends meet a girder's web (`findGirderJoints`,
//! `findBeamEnds`, `similarJoints` with the girder's rise), which settings a connection's weld, haunch, seat or tube hides
//! (`weldHides`, `haunchHides`, `seatHides`, `gussetHides`), which settings are left out of a saved connection (`slimParams`), how a weld is
//! named and told (`weldKey`, `weldSays`), the gussets to add for some members (`gussetsFor`), the groove a weld's settings give and what
//! is wrong with it (`grooveOf`, `grooveProblems`) and the column face a beam looks at (`columnFace`).

use crate::connections::{find_joints, free_brace_ends, num1};
use crate::geom::{Frame, V3, add, dot, len, mul, norm, sub};
use crate::i18n::{F, t, t0};
use crate::js::{round, sign};
use crate::prep::{ANGLE_RANGE, GAP_MAX};
use crate::profiles::get_profile_str;
use crate::state::{Conn, Mem};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

const TOL: f64 = 1.0;

fn seg_dist(p: V3, a: V3, b: V3) -> f64 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let k = if l2 > 0.0 { (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    len(sub(p, add(a, mul(ab, k))))
}

/// `membersAt(members, P, skip)`: the members (other than `skip`) whose reference line passes within 1 mm of P.
pub fn members_at<'a>(ms: &'a [Mem], p: V3, skip: &str) -> Vec<&'a Mem> {
    ms.iter().filter(|m| m.id != skip && seg_dist(p, m.start, m.end) <= TOL).collect()
}

/// A beam end at a column or at a girder's web.
#[derive(Clone, Debug)]
pub struct BeamEnd {
    pub beam: String,
    pub end: &'static str,
    pub column: String,
    pub face: &'static str,
    pub girder: bool,
    pub away: V3,
}

/// `findGirderJoints(state, ids)`: where a beam end lands on another beam's line, between its ends, close enough in height to frame into its web.
pub fn find_girder_joints(ms: &[Mem], custom: &[Value], ids: Option<&[String]>) -> Vec<BeamEnd> {
    const CELL: f64 = 2000.0;
    let key = |x: f64, y: f64| ((x / CELL).floor() as i64, (y / CELL).floor() as i64);
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (gi, g) in ms.iter().enumerate() {
        let d = sub(g.end, g.start);
        let l = len(d);
        let is_i = get_profile_str(&g.profile, custom).is_some_and(|p| p.kind == "I");
        if g.kind != "beam" || l < 300.0 || d[2].abs() > 0.02 * l || !is_i {
            continue;
        }
        let n = (l / (CELL / 2.0)).ceil() as i64;
        let mut seen: HashSet<(i64, i64)> = HashSet::new();
        for i in 0..=n {
            let k = key(g.start[0] + d[0] * i as f64 / n as f64, g.start[1] + d[1] * i as f64 / n as f64);
            if seen.insert(k) {
                at.entry(k).or_default().push(gi);
            }
        }
    }
    let cols: HashSet<String> = find_joints(ms).iter().map(|j| format!("{}:{}", j.beam, j.end)).collect();
    let mut out = Vec::new();
    for (bi, b) in ms.iter().enumerate() {
        if b.kind != "beam" || ids.is_some_and(|ids| !ids.contains(&b.id)) {
            continue;
        }
        for end in ["start", "end"] {
            if cols.contains(&format!("{}:{end}", b.id)) {
                continue;
            }
            let n = b.at(end);
            let o = if end == "start" { b.end } else { b.start };
            let away = norm([o[0] - n[0], o[1] - n[1], 0.0]);
            if len(away) < 0.5 {
                continue;
            }
            let mut near: Vec<usize> = Vec::new();
            for i in [-1.0, 0.0, 1.0] {
                for j in [-1.0, 0.0, 1.0] {
                    if let Some(l) = at.get(&key(n[0] + i * CELL, n[1] + j * CELL)) {
                        for g in l {
                            if !near.contains(g) {
                                near.push(*g);
                            }
                        }
                    }
                }
            }
            for gi in near {
                let Some(g) = ms.get(gi) else { continue };
                if gi == bi {
                    continue;
                }
                let d = sub(g.end, g.start);
                let l = len(d);
                let x = mul(d, 1.0 / l);
                let k = dot(sub(n, g.start), x);
                let off = sub(n, add(g.start, mul(x, k)));
                let gd = get_profile_str(&g.profile, custom).and_then(|p| p.d).unwrap_or(f64::NAN);
                if off[0].hypot(off[1]) > TOL || k < 100.0 || k > l - 100.0 || off[2].abs() > gd {
                    continue;
                }
                let square = dot(away, x).abs();
                if square > 0.866 {
                    continue;
                }
                out.push(BeamEnd {
                    beam: b.id.clone(),
                    end,
                    column: g.id.clone(),
                    face: if square < 0.015 { "web" } else { "skew" },
                    girder: true,
                    away,
                });
                break;
            }
        }
    }
    out
}

/// `findBeamEnds(state, ids)`: every beam end that meets a column or a girder.
pub fn find_beam_ends(ms: &[Mem], custom: &[Value], ids: Option<&[String]>) -> Vec<BeamEnd> {
    let mut out: Vec<BeamEnd> = find_joints(ms)
        .into_iter()
        .filter(|j| ids.is_none_or(|ids| ids.contains(&j.beam)))
        .map(|j| BeamEnd { beam: j.beam, end: j.end, column: j.column, face: j.face, girder: false, away: j.away })
        .collect();
    out.extend(find_girder_joints(ms, custom, ids));
    out
}

/// `rise(b, end, g)`: how a beam sits against its girder, for telling like joints: both positions and the height between their lines.
pub fn rise(b: &Mem, end: &str, g: &Mem) -> String {
    format!("{},{},{}", b.position.as_str(), g.position.as_str(), crate::js::num_to_string(round(b.at(end)[2] - g.start[2])))
}

/// `similarJoints(state, conn)` as 0.17 has it: beam ends like the given connection's (same beam profile, support profile, face and, at a girder, the
/// same positions and rise) that have no connection yet. `kind`: the connection's type; an end plate looks at columns only.
pub fn similar_beam_ends(ms: &[Mem], cs: &[Conn], custom: &[Value], kind: &str, beam: Option<&str>, end: &str) -> Vec<BeamEnd> {
    let by: HashMap<&str, &Mem> = ms.iter().map(|m| (m.id.as_str(), m)).collect();
    let joints: Vec<BeamEnd> = if kind == "endplate" {
        find_beam_ends(ms, custom, None).into_iter().filter(|j| !j.girder).collect()
    } else {
        find_beam_ends(ms, custom, None)
    };
    let Some(src) = joints.iter().find(|j| Some(j.beam.as_str()) == beam && j.end == end) else { return vec![] };
    let key = |j: &BeamEnd| {
        let p = |id: &str| by.get(id).map_or_else(|| "undefined".to_string(), |m| crate::js::upper(&m.profile));
        let r = match (j.girder, by.get(j.beam.as_str()), by.get(j.column.as_str())) {
            (true, Some(b), Some(g)) => format!("|{}", rise(b, j.end, g)),
            _ => String::new(),
        };
        format!("{}|{}|{}{}", p(&j.beam), p(&j.column), j.face, r)
    };
    let k = key(src);
    let taken: HashSet<String> = cs
        .iter()
        .filter(|c| matches!(c.kind.as_str(), "endplate" | "sheartab" | "clipangle" | "moment"))
        .map(|c| format!("{}:{}", c.beam.as_deref().unwrap_or("undefined"), c.end))
        .collect();
    joints.iter().filter(|j| key(j) == k && !taken.contains(&format!("{}:{}", j.beam, j.end))).cloned().collect()
}

// ---------------------------------------------------------------------------------------------------------------
// names and settings

/// `Number(p[k])` as a comparison sees it: a number as it is, text read as a number, `null` 0, nothing NaN.
fn n(p: &Value, k: &str) -> f64 {
    match p.get(k) {
        Some(Value::Number(x)) => x.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(t)) => {
            let t = t.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().ok().filter(|_| !t.contains(['n', 'N', '_'])).unwrap_or(f64::NAN) }
        }
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        _ => f64::NAN,
    }
}
fn is(p: &Value, k: &str, v: f64) -> bool {
    p.get(k).and_then(Value::as_f64) == Some(v)
}
fn str_of(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

/// `weldKey(w)`: which of a weld's texts on the page says it.
pub fn weld_key(w: &Value) -> String {
    let kind = w.get("kind").and_then(Value::as_str).unwrap_or("");
    let pending = crate::js::truthy(w.get("pending"));
    let mut s = String::from(match kind {
        "cjp" => ".cjp",
        "pjp" => ".pjp",
        _ => "",
    });
    if pending {
        s.push_str(if kind == "pjp" { "-pending" } else { ".pending" });
    }
    s
}
/// `weldSays(w)`: the numbers in a weld's text.
pub fn weld_says(w: &Value) -> Value {
    let g = |k: &str| w.get("groove").and_then(|g| g.get(k)).and_then(Value::as_f64).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
    json!({ "size": w.get("size").cloned().unwrap_or(Value::Null), "s": num1(g("depth")), "e": num1(g("throat")),
        "where": str_of(w, "where").to_lowercase() })
}
/// `connKind(c)`: a connection's type, or `seat` for clip angles made as a seated connection.
pub fn conn_kind(c: &Value) -> Option<String> {
    let ty = c.get("type").and_then(Value::as_str)?;
    Some(if ty == "clipangle" && c.get("params").is_some_and(|p| is(p, "seat", 1.0)) { "seat".to_string() } else { ty.to_string() })
}
/// `haunchHides(p, k)`: an end plate's haunch settings say nothing while it has none.
pub fn haunch_hides(p: &Value, k: &str) -> bool {
    k.starts_with("haunch") && k != "haunchD" && !(n(p, "haunchD") > 0.0)
}
/// `weldHides(p, k, pre)`: settings that say nothing for the weld chosen (`pre` is `fp` or `f`).
pub fn weld_hides(p: &Value, k: &str, pre: &str) -> bool {
    let kk = |s: &str| format!("{pre}{s}");
    let w = if pre == "fp" { Some("fpWeld".to_string()) } else { None };
    let names =
        [w.clone(), Some(kk("Bevel")), Some(kk("Root")), Some(kk("Back")), Some(kk("Depth")), Some(kk("Throat")), Some(kk("Double"))];
    if !names.iter().any(|x| x.as_deref() == Some(k)) {
        return false;
    }
    let is_w = w.as_deref() == Some(k);
    let j = n(p, &kk("Joint"));
    let beveled = n(p, &kk("Bevel")) > 0.0;
    let dbl = beveled && is(p, &kk("Double"), 1.0);
    if j == 1.0 {
        return is_w
            || k == kk("Depth")
            || k == kk("Throat")
            || (!beveled && (k == kk("Root") || k == kk("Back") || k == kk("Double")))
            || (dbl && k == kk("Back"));
    }
    if j == 2.0 {
        return is_w || k == kk("Back") || (!beveled && k == kk("Double"));
    }
    !is_w
}
const SEAT_KEYS: [&str; 11] =
    ["seatAngle", "seatLen", "seatRows", "seatGauge", "seatG", "topAngle", "topLen", "seatStiff", "seatStT", "seatStWeld", "slotSeat"];
const WEB_ANGLE_KEYS: [&str; 14] =
    ["slotUp", "angle", "sides", "legs", "rows", "pitch", "edge", "ev", "gWeb", "gCol", "webWeld", "colWeld", "weld", "slotCol"];
/// `seatHides(p, k)`: a seated connection's settings and the web angles' settings: the properties show only the ones that apply.
pub fn seat_hides(p: &Value, k: &str) -> bool {
    if is(p, "seat", 1.0) {
        (WEB_ANGLE_KEYS.contains(&k) && !(k == "pitch" && is(p, "seatRows", 2.0)))
            || ((k == "seatStT" || k == "seatStWeld") && !is(p, "seatStiff", 1.0))
    } else {
        SEAT_KEYS.contains(&k)
    }
}
/// `gussetHides(p, k, kind, onPlate)`: a gusset's settings for a bolted tube that say nothing for this brace.
pub fn gusset_hides(p: &Value, k: &str, kind: &str, on_plate: bool) -> bool {
    let tube = kind == "RHS" || kind == "CHS";
    let bolted = tube && is(p, "tube", 1.0);
    if k == "tube" {
        return !tube || (bolted && on_plate);
    }
    if k.starts_with("tube") {
        return !bolted || (on_plate && k == "tubeSide");
    }
    bolted && (k == "braceGauge" || (on_plate && ["tp", "weld", "braceGap"].contains(&k)))
}

/// `slimParams(type, params)`: the settings added after 0.16 that are at their default are taken out (in place), so a model made before them
/// gives the same file.
pub fn slim_params(kind: &str, params: &mut Map<String, Value>) {
    let (unwritten, defaults): (&[&str], Value) = match kind {
        "endplate" => {
            (unwritten(kind), json!({ "mid": 0, "boltL": 0, "haunchD": 0, "haunchL": 600, "haunchTw": 10, "haunchTf": 12, "haunchBf": 0 }))
        }
        "sheartab" => (unwritten(kind), json!({ "girder": 0, "full": 0, "lift": 0, "flip": 0, "boltL": 0, "slot": 0, "slotUp": 0 })),
        _ => return,
    };
    let keep_haunch = params.get("haunchD").and_then(Value::as_f64).is_some_and(|d| d > 0.0);
    // order kept: `delete` in JS leaves the other keys where they are (a Map's `remove` here moves the last one into the gap)
    params.retain(|k, v| {
        let drop = unwritten.contains(&k.as_str())
            && !(k.starts_with("haunch") && k != "haunchD" && keep_haunch)
            && v.as_f64().is_some()
            && defaults.get(k).and_then(Value::as_f64) == v.as_f64();
        !drop
    });
}

/// The least a number setting of a connection may be: 0, except the signed ones (`SIGNED_KEYS`: `ev`, `lift`) of a shear tab or a moment connection.
pub fn param_min(kind: &str, k: &str) -> f64 {
    if (kind == "moment" || kind == "sheartab") && (k == "ev" || k == "lift") { -10000.0 } else { 0.0 }
}
/// `UNWRITTEN[type]`: the settings added after 0.16, kept out of a connection while they are at their default.
pub fn unwritten(kind: &str) -> &'static [&'static str] {
    match kind {
        "endplate" => &["mid", "boltL", "haunchD", "haunchL", "haunchTw", "haunchTf", "haunchBf"],
        "sheartab" => &["girder", "full", "lift", "flip", "boltL", "slot", "slotUp"],
        _ => &[],
    }
}

/// `gussetsFor(state, ids)`: the gussets to add for the given members: one plate and only tube braces with it = each brace's nearer end bolted to that
/// plate (a gusset that is not there yet); else one at every free brace end.
pub fn gussets_for(ms: &[Mem], cs: &[Conn], custom: &[Value], ids: &[String]) -> Vec<Value> {
    let list: Vec<&Mem> = ms.iter().filter(|m| ids.contains(&m.id)).collect();
    let plates: Vec<&&Mem> = list.iter().filter(|m| m.kind == "plate").collect();
    let braces: Vec<&&Mem> = list.iter().filter(|m| !plates.first().is_some_and(|p| std::ptr::eq(**p, **m))).collect();
    let tube = |m: &Mem| m.kind == "brace" && get_profile_str(&m.profile, custom).is_some_and(|p| p.kind == "RHS" || p.kind == "CHS");
    let (Some(pl), true) = (plates.first(), plates.len() == 1 && !braces.is_empty() && braces.iter().all(|m| tube(m))) else {
        return free_brace_ends(ms, cs, Some(ids))
            .into_iter()
            .map(|j| json!({ "type": "gusset", "brace": j.brace, "end": j.end, "support": j.support }))
            .collect();
    };
    let taken: HashSet<String> =
        cs.iter().filter(|c| c.kind == "gusset").map(|c| format!("{}:{}", c.brace.as_deref().unwrap_or("undefined"), c.end)).collect();
    braces
        .iter()
        .map(|b| {
            let end = if seg_dist(b.start, pl.start, pl.end) <= seg_dist(b.end, pl.start, pl.end) { "start" } else { "end" };
            (b.id.clone(), end, json!({ "type": "gusset", "brace": b.id, "end": end, "support": pl.id, "params": { "tube": 1 } }))
        })
        .filter(|(id, end, _)| !taken.contains(&format!("{id}:{end}")))
        .map(|(_, _, v)| v)
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// grooves

/// What `grooveOf` gives.
#[derive(Clone, Debug)]
pub struct Groove {
    pub cjp: bool,
    pub pjp: bool,
    pub bevel: f64,
    pub dbl: bool,
    pub root: f64,
    pub depth: f64,
    pub throat: f64,
    pub land: f64,
    pub lim: f64,
    /// what a weld record says of it
    pub weld: Value,
}
fn k_of(p: &Value, pre: &str, name: &str) -> f64 {
    let v = n(p, &format!("{pre}{name}"));
    if v.is_nan() { 0.0 } else { v }
}
/// `grooveOf(p, pre, T)`: the groove the settings give (prefix `pre` as in `weld_hides`) on an edge T thick.
pub fn groove_of(p: &Value, pre: &str, t_: f64) -> Groove {
    let k = |s: &str| k_of(p, pre, s);
    let cjp = k("Joint") == 1.0;
    let pjp = k("Joint") == 2.0;
    let bevel = if (cjp || pjp) && k("Bevel") > 0.0 { k("Bevel").clamp(ANGLE_RANGE[0], ANGLE_RANGE[1]) } else { 0.0 };
    let dbl = bevel != 0.0 && k("Double") == 1.0;
    let root = if bevel != 0.0 { k("Root").min(GAP_MAX) } else { 0.0 };
    let lim = if dbl { t_ / 2.0 } else { t_ };
    let depth = if pjp && k("Depth") < lim { k("Depth") } else { 0.0 };
    let throat = if pjp { k("Throat") } else { 0.0 };
    let land = if pjp { round((t_ - if dbl { 2.0 } else { 1.0 } * depth) * 100.0) / 100.0 } else { 0.0 };
    let groove = if pjp {
        let mut g = json!({ "angle": bevel, "root": root, "depth": depth, "throat": throat });
        if dbl {
            g["double"] = json!(true);
        }
        Some(g)
    } else if bevel != 0.0 {
        Some(if dbl {
            json!({ "angle": bevel, "root": root, "double": true })
        } else {
            json!({ "angle": bevel, "root": root, "bar": k("Back") == 1.0 })
        })
    } else {
        None
    };
    let mut weld = json!({ "kind": if pjp { "pjp" } else { "cjp" }, "size": throat });
    if let Some(g) = groove {
        weld["groove"] = g;
    }
    if pjp && !(bevel != 0.0 && depth != 0.0 && throat != 0.0) {
        weld["pending"] = json!(true);
    }
    Groove { cjp, pjp, bevel, dbl, root, depth, throat, land, lim, weld }
}
/// `grooveProblems(p, pre, g, T, problems)`: warnings for a groove's settings.
pub fn groove_problems(p: &Value, pre: &str, g: &Groove, t_: f64, problems: &mut Vec<String>) {
    let k = |s: &str| k_of(p, pre, s);
    let s = |v: f64| F::S(num1(v));
    if g.pjp && k("Depth") >= g.lim {
        problems.push(if g.dbl {
            t("conn.warn.pjp-deep-double", &[("s", s(k("Depth"))), ("t", s(g.lim))])
        } else {
            t(if pre == "fp" { "conn.warn.mo-pjp-deep" } else { "conn.warn.f-pjp-deep" }, &[("s", s(k("Depth"))), ("t", s(t_))])
        });
    }
    if g.pjp && g.depth != 0.0 && g.throat > g.depth {
        problems.push(t("conn.warn.mo-pjp-throat", &[("e", s(g.throat)), ("s", s(g.depth))]));
    }
    if (g.cjp || g.pjp) && k("Bevel") > 0.0 && k("Bevel") != g.bevel {
        problems.push(t("conn.warn.mo-bevel", &[("a", F::N(ANGLE_RANGE[0])), ("b", F::N(ANGLE_RANGE[1]))]));
    }
    if g.bevel != 0.0 && !g.dbl && g.cjp && k("Back") == 1.0 && !(g.root > 0.0) {
        problems.push(t0("conn.warn.mo-root"));
    }
}

// ---------------------------------------------------------------------------------------------------------------
// column faces

/// What `columnFace` gives.
#[derive(Clone, Copy, Debug)]
pub struct ColumnFace {
    /// its outward normal
    pub n: V3,
    /// from the column's line
    pub off: f64,
    pub on_web: bool,
}
/// `columnFace(C, awayH, voff)`: the column's flange or web that `away_h` (level) points at. `d`, `tw`: its section's depth and web thickness.
pub fn column_face(fc: &Frame, d: f64, tw: f64, away_h: V3, voff: f64) -> ColumnFace {
    let dv = dot(away_h, fc.v);
    let du = dot(away_h, fc.u);
    let on_web = du.abs() > dv.abs();
    let sg = sign(if on_web { du } else { dv });
    ColumnFace { n: mul(if on_web { fc.u } else { fc.v }, sg), off: if on_web { tw / 2.0 } else { d / 2.0 + sg * voff }, on_web }
}
/// `squareTo(B, n)`: is the member square to the direction n (a round tube always is).
pub fn square_to(kind: &str, fc: &Frame, n: V3) -> bool {
    kind == "CHS" || dot(fc.u, n).abs() > 0.999 || dot(fc.v, n).abs() > 0.999
}
