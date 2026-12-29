//! cable-parts.js (0.17.0): the data of two Printed hardware kinds, the cable channel and the cable chain (DOM-free; millimetres, 64-bit): the
//! channel's plan, arms and span, the lid's snap estimate, the chain's end brackets, sizes and rolling pose, and the refusals. The solids are
//! `cable-parts-mesh.js`.

use crate::cable_path;
use crate::hardware::screw;
use crate::js;
use crate::jv;
use serde_json::{Value, json};

pub const CABLE_FITTINGS: [&str; 4] = ["straight", "corner", "tee", "path"];
pub const CABLE_KINDS: [&str; 2] = ["cablechannel", "cablechain"];
pub const CHANNEL_LEAST_LEFT: f64 = 0.8;
pub const CHANNEL_MAX_PIECES: f64 = 40.0;
pub const CHAIN_LEAST_WALL: f64 = 1.2;
pub const CHAIN_LEAST_PIN: f64 = 2.0;
pub const CHAIN_MAX_LINKS: f64 = 60.0;
pub const CHAIN_ENDS: [&str; 4] = ["none", "both", "fixed", "moving"];
pub const CHAIN_END_SCREWS: [&str; 2] = ["M3", "M4"];
pub const CHAIN_END_SIDE: f64 = 0.5;
pub const CHAIN_END_SKIN: f64 = 0.3;
pub const CHAIN_END_UNDER: f64 = 0.8;

/// `CHAIN_END_DEFAULTS`.
pub fn chain_end_defaults() -> Value {
    json!({"endScrew": "M3", "endLen": 0, "endCover": false, "coverT": 1.6})
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn r6(x: f64) -> Value {
    jv::num(js::prec_num(x, 6))
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}
fn e(k: &str, v: Option<Value>) -> Option<Value> {
    Some(v.map_or_else(|| json!([k]), |v| json!([k, v])))
}

/// `chainEnded(f)`.
pub fn chain_ended(f: &Value) -> bool {
    let ends = jv::s(f, "ends");
    CHAIN_ENDS.contains(&ends) && ends != "none"
}

/// `endFacts(f, SCREWS)`'s answer.
#[derive(Clone, Debug)]
pub struct EndFacts {
    pub n: f64,
    pub fixed: bool,
    pub moving: bool,
    pub cover: bool,
    pub screw: String,
    pub dk: f64,
    pub depth: f64,
    pub hole: f64,
    pub l: f64,
    pub auto: f64,
    pub step: f64,
    pub yh: f64,
    pub u1: f64,
    pub u2: f64,
    pub across: f64,
    pub along: f64,
    pub least_width: f64,
    pub least_wall: f64,
    pub under: f64,
    pub z0: f64,
    pub z_roof: f64,
    pub u_stop: f64,
    pub top: f64,
    pub rail_gap: f64,
    pub cover_w: f64,
    pub cover_l: f64,
    pub cover_t: f64,
}
impl EndFacts {
    pub fn to_json(&self) -> Value {
        json!({"n": self.n, "fixed": self.fixed, "moving": self.moving, "cover": self.cover, "screw": self.screw, "dk": nv(self.dk), "depth": nv(self.depth), "hole": nv(self.hole),
            "L": nv(self.l), "auto": nv(self.auto), "step": nv(self.step), "yh": nv(self.yh), "u1": nv(self.u1), "u2": nv(self.u2), "across": nv(self.across), "along": nv(self.along),
            "leastWidth": nv(self.least_width), "leastWall": nv(self.least_wall), "under": nv(self.under), "z0": nv(self.z0), "zRoof": nv(self.z_roof), "uStop": nv(self.u_stop),
            "top": nv(self.top), "railGap": nv(self.rail_gap), "coverW": nv(self.cover_w), "coverL": nv(self.cover_l), "coverT": nv(self.cover_t)})
    }
}
/// `endFacts(f, screws)`: the end brackets' sizes (mm), or none without brackets (or for a screw the table lacks, where the JS throws).
pub fn end_facts(f: &Value) -> Option<EndFacts> {
    if !chain_ended(f) {
        return None;
    }
    let s = screw(jv::s(f, "endScrew"))?;
    let (c, h) = (n(f, "clearance"), n(f, "height") + 2.0 * n(f, "wall"));
    let wall = n(f, "wall");
    let rr = h / 2.0;
    let dk = 2.0 * s.d;
    let depth = (dk - s.clear) / 2.0;
    let step = rr + c;
    let auto = step + 2.0 * dk + CHAIN_LEAST_WALL + 2.0 * CHAIN_END_SIDE;
    let l = if n(f, "endLen") > 0.0 { n(f, "endLen") } else { auto };
    let yh = n(f, "width") / 2.0 - CHAIN_END_SIDE - dk / 2.0;
    let u1 = step + CHAIN_END_SIDE + dk / 2.0;
    let u2 = l - CHAIN_END_SIDE - dk / 2.0;
    let t = n(f, "coverT");
    let under = c + CHAIN_END_UNDER;
    let z0 = h - wall - c;
    let z_roof = z0 + t + c * (1.0 + std::f64::consts::SQRT_2);
    let u_stop = step + CHAIN_LEAST_WALL;
    let cover = jv::is_true(f.get("endCover"));
    let ends = jv::s(f, "ends");
    Some(EndFacts {
        n: if ends == "both" { 2.0 } else { 1.0 },
        fixed: ends != "moving",
        moving: ends != "fixed",
        cover,
        screw: jv::s(f, "endScrew").to_string(),
        dk,
        depth,
        hole: s.clear,
        l,
        auto,
        step,
        yh,
        u1,
        u2,
        across: 2.0 * yh,
        along: u2 - u1,
        least_width: 2.0 * dk + CHAIN_LEAST_WALL + 2.0 * CHAIN_END_SIDE,
        least_wall: depth + CHAIN_END_SKIN,
        under,
        z0,
        z_roof,
        u_stop,
        top: if cover { js::max(h, z_roof + CHAIN_LEAST_WALL) } else { h },
        rail_gap: n(f, "width") + 2.0 * under,
        cover_w: n(f, "width") + 2.0 * under - 2.0 * c,
        cover_l: l - u_stop - c,
        cover_t: t,
    })
}

/// `channelPlan(f)`'s answer: the channel's derived sizes.
#[derive(Clone, Copy, Debug)]
pub struct ChannelPlan {
    pub wo: f64,
    pub top: f64,
    pub tw: f64,
    pub tf: f64,
    pub e: f64,
    pub hw_i: f64,
    pub hw_o: f64,
    pub l_max: f64,
    pub n: f64,
    pub l: f64,
    pub min_straight: f64,
    pub min_arm: f64,
}
impl ChannelPlan {
    pub fn to_json(&self) -> Value {
        json!({"Wo": nv(self.wo), "top": nv(self.top), "tw": nv(self.tw), "tf": nv(self.tf), "e": nv(self.e), "hwI": nv(self.hw_i), "hwO": nv(self.hw_o), "Lmax": nv(self.l_max),
            "n": nv(self.n), "L": nv(self.l), "minStraight": nv(self.min_straight), "minArm": nv(self.min_arm)})
    }
    /// From the JS object (the keys `to_json` writes).
    pub fn from_json(v: &Value) -> ChannelPlan {
        ChannelPlan {
            wo: n(v, "Wo"),
            top: n(v, "top"),
            tw: n(v, "tw"),
            tf: n(v, "tf"),
            e: n(v, "e"),
            hw_i: n(v, "hwI"),
            hw_o: n(v, "hwO"),
            l_max: n(v, "Lmax"),
            n: n(v, "n"),
            l: n(v, "L"),
            min_straight: n(v, "minStraight"),
            min_arm: n(v, "minArm"),
        }
    }
}
/// `channelPlan(f)`: n pieces of length L for a straight run (the tongue sticks out past L, so L + tongue fits the bed).
pub fn channel_plan(f: &Value) -> ChannelPlan {
    let wo = n(f, "width") + 2.0 * n(f, "wall");
    let top = n(f, "baseT") + n(f, "height");
    let (tw, tf, c) = (n(f, "wall") / 2.0, n(f, "baseT") / 2.0, n(f, "clearance"));
    let ee = n(f, "tongue") + c + 1.0;
    let hw_i = wo / 2.0 + c;
    let hw_o = hw_i + n(f, "thick");
    let min_straight = 2.0 * ee + if jv::s(f, "baseStyle") == "screw" { 2.0 * n(f, "hole") + 4.0 } else { 5.0 };
    let straight = jv::s(f, "fitting") == "straight";
    let l_max = js::min(n(f, "bed") - n(f, "tongue"), if n(f, "pieceLen") > 0.0 { n(f, "pieceLen") } else { f64::INFINITY });
    let cnt = if straight { js::max(1.0, (n(f, "run") / l_max - 1e-9).ceil()) } else { 1.0 };
    ChannelPlan {
        wo,
        top,
        tw,
        tf,
        e: ee,
        hw_i,
        hw_o,
        l_max,
        n: cnt,
        l: if straight { n(f, "run") / cnt } else { n(f, "length") },
        min_straight,
        min_arm: hw_o + ee + 3.0,
    }
}
/// `channelArms(f, p)`: the arms of one piece in plan: direction (°), length from the centre, and which end it has.
pub fn channel_arms(f: &Value, p: &ChannelPlan) -> Value {
    let len = n(f, "length");
    match jv::s(f, "fitting") {
        "corner" => json!([{"dir": 180, "len": nv(len), "end": "socket"}, {"dir": 90, "len": nv(len), "end": "tongue"}]),
        "tee" => {
            json!([{"dir": 180, "len": nv(len), "end": "socket"}, {"dir": 0, "len": nv(len), "end": "tongue"}, {"dir": 90, "len": nv(len), "end": "tongue"}])
        }
        _ => json!([{"dir": 180, "len": nv(p.l / 2.0), "end": "socket"}, {"dir": 0, "len": nv(p.l / 2.0), "end": "tongue"}]),
    }
}
/// `channelSpan(f, p)`: the longest side of a corner or tee piece as it lies on the bed.
pub fn channel_span(f: &Value, p: &ChannelPlan) -> f64 {
    let x = if jv::s(f, "fitting") == "tee" { 2.0 * n(f, "length") + n(f, "tongue") } else { n(f, "length") + p.wo / 2.0 };
    js::max(x, n(f, "length") + p.wo / 2.0 + n(f, "tongue"))
}
/// `lidFacts(f)`: the lid's snap, a first estimate from the textbook cantilever.
pub fn lid_facts(f: &Value) -> Value {
    let y = n(f, "hook") - n(f, "clearance");
    let len = n(f, "skirtH") - n(f, "hook");
    let strain = 100.0 * 1.5 * n(f, "thick") * y / (len * len);
    json!({"deflection": nv(y), "beam": nv(len), "strain": nv(strain), "over": n(f, "allow") > 0.0 && strain > n(f, "allow")})
}

/// `channelProblem(f, pos, nn)`: `[message key, values?]` or none.
pub fn channel_problem(f: &Value) -> Option<Value> {
    let fitting = jv::s(f, "fitting");
    let straight = fitting == "straight";
    let path = fitting == "path";
    if path && f.get("pathLid").is_some() && !cable_path::PATH_PLACES.contains(&jv::s(f, "pathLid")) {
        return e("hardware.err.cable_choice", None);
    }
    let base = jv::s(f, "baseStyle");
    if !CABLE_FITTINGS.contains(&fitting) || (base != "screw" && base != "flat") {
        return e("hardware.err.cable_choice", None);
    }
    let (clearance, hook, wall) = (n(f, "clearance"), n(f, "hook"), n(f, "wall"));
    if !(pos(n(f, "width"))
        && pos(n(f, "height"))
        && pos(wall)
        && pos(n(f, "baseT"))
        && pos(n(f, "thick"))
        && pos(hook)
        && pos(n(f, "skirtH"))
        && pos(n(f, "tongue"))
        && pos(n(f, "bed"))
        && pos(n(f, "hole"))
        && nn(clearance)
        && nn(n(f, "gap"))
        && nn(n(f, "allow")))
    {
        return e("hardware.err.positive", None);
    }
    let bad_len = if straight || path { !((path || pos(n(f, "run"))) && nn(n(f, "pieceLen"))) } else { !pos(n(f, "length")) };
    if bad_len {
        return e("hardware.err.positive", None);
    }
    if !(hook > clearance + 1e-9) {
        return e("hardware.err.cable_bead", Some(json!({"min": r6(clearance)})));
    }
    let wall_min = js::max(hook + CHANNEL_LEAST_LEFT, 2.0 * (clearance + CHANNEL_LEAST_LEFT));
    if wall < wall_min - 1e-9 {
        return e("hardware.err.cable_wall", Some(json!({"min": r6(wall_min)})));
    }
    let base_min = 2.0 * (clearance + 0.6);
    if n(f, "baseT") < base_min - 1e-9 {
        return e("hardware.err.cable_base", Some(json!({"min": r6(base_min)})));
    }
    let skirt = n(f, "skirtH");
    if skirt < 2.0 * hook + 1.0 - 1e-9 {
        return e("hardware.err.cable_skirt_short", Some(json!({"min": r6(2.0 * hook + 1.0)})));
    }
    if skirt > n(f, "height") - clearance - 0.4 + 1e-9 {
        return e("hardware.err.cable_skirt_long", Some(json!({"max": r6(js::max(0.0, n(f, "height") - clearance - 0.4))})));
    }
    if base == "screw" && n(f, "hole") > n(f, "width") - 2.0 + 1e-9 {
        return e("hardware.err.cable_hole", Some(json!({"max": r6(js::max(0.0, n(f, "width") - 2.0))})));
    }
    let p = channel_plan(f);
    if path {
        return cable_path::path_problem(f, &p);
    }
    if straight {
        if p.l_max < p.min_straight - 1e-9 {
            return e("hardware.err.cable_short", Some(json!({"min": r6(p.min_straight)})));
        }
        if p.n > CHANNEL_MAX_PIECES {
            return e("hardware.err.cable_many", Some(json!({"max": CHANNEL_MAX_PIECES})));
        }
        if p.l < p.min_straight - 1e-9 {
            return e("hardware.err.cable_short", Some(json!({"min": r6(p.min_straight)})));
        }
    } else {
        let min = p.min_arm + if base == "screw" { n(f, "hole") } else { 0.0 };
        if n(f, "length") < min - 1e-9 {
            return e("hardware.err.cable_short", Some(json!({"min": r6(min)})));
        }
        let span = channel_span(f, &p);
        if span > n(f, "bed") + 1e-9 {
            return e("hardware.err.cable_big", Some(json!({"size": r6(span), "bed": r6(n(f, "bed"))})));
        }
    }
    None
}

/// `chainFacts(f, screws)`'s answer.
#[derive(Clone, Copy, Debug)]
pub struct ChainFacts {
    pub ho: f64,
    pub pitch: f64,
    pub min_pitch: f64,
    pub length: f64,
    pub width: f64,
    pub turn: f64,
    pub turn_rad: f64,
    pub roll_max: f64,
    pub pin_max: f64,
}
impl ChainFacts {
    pub fn to_json(&self) -> Value {
        json!({"Ho": nv(self.ho), "pitch": nv(self.pitch), "minPitch": nv(self.min_pitch), "length": nv(self.length), "width": nv(self.width), "turn": nv(self.turn),
            "turnRad": nv(self.turn_rad), "rollMax": nv(self.roll_max), "pinMax": nv(self.pin_max)})
    }
}
/// `chainFacts(f, screws)`: the chain's derived sizes. `with_screws` is whether the JS caller passed the screw table (the end brackets then count).
pub fn chain_facts(f: &Value, with_screws: bool) -> ChainFacts {
    let ho = n(f, "height") + 2.0 * n(f, "wall");
    let c = n(f, "clearance");
    let pitch = if n(f, "pitch") > 0.0 { n(f, "pitch") } else { ho + 2.0 * c + js::max(4.0, 2.0 * n(f, "wall")) };
    let turn = 2.0 * js::asin(js::min(1.0, pitch / (2.0 * n(f, "bend"))));
    let ef = if with_screws { end_facts(f) } else { None };
    let fixed = ef.as_ref().map_or(ho / 2.0, |x| if x.fixed { x.l } else { ho / 2.0 });
    let moving = ef.as_ref().map_or(ho / 2.0, |x| if x.moving { x.l } else { ho / 2.0 });
    ChainFacts {
        ho,
        pitch,
        min_pitch: ho + 2.0 * c + n(f, "wall"),
        length: n(f, "links") * pitch + fixed + moving,
        width: n(f, "width") + 4.0 * n(f, "wall") + 2.0 * c,
        turn: turn * 180.0 / std::f64::consts::PI,
        turn_rad: turn,
        roll_max: (n(f, "links") - 1.0) * pitch,
        pin_max: ho - 2.0 * c - 2.0 * n(f, "wall"),
    }
}
/// `chainPose(f, s)`: the links' pin places in the side plane when the bend starts `s` mm along the chain, `{ x, y, a }` each.
pub fn chain_pose(f: &Value, s: f64) -> Vec<[f64; 3]> {
    let fa = chain_facts(f, false);
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    let links = n(f, "links");
    let mut k = 0.0;
    while k < links && out.len() < 1_000_000 {
        let a = js::min(std::f64::consts::PI, fa.turn_rad * js::max(0.0, k - s / fa.pitch));
        out.push([x, y, a]);
        x += fa.pitch * js::cos(a);
        y += fa.pitch * js::sin(a);
        k += 1.0;
    }
    out
}

/// `chainProblem(f, pos, nn, screws)`: `[message key, values?]` or none.
pub fn chain_problem(f: &Value) -> Option<Value> {
    let (wall, clearance) = (n(f, "wall"), n(f, "clearance"));
    if !(pos(n(f, "width"))
        && pos(n(f, "height"))
        && pos(wall)
        && pos(clearance)
        && pos(n(f, "bend"))
        && pos(n(f, "pin"))
        && pos(n(f, "layer"))
        && nn(n(f, "pitch")))
    {
        return e("hardware.err.positive", None);
    }
    let links = n(f, "links");
    if !(js::is_integer(links) && links >= 2.0 && links <= CHAIN_MAX_LINKS) {
        return e("hardware.err.chain_links", Some(json!({"max": CHAIN_MAX_LINKS})));
    }
    if wall < CHAIN_LEAST_WALL - 1e-9 {
        return e("hardware.err.chain_wall", Some(json!({"min": CHAIN_LEAST_WALL})));
    }
    if clearance < 2.0 * n(f, "layer") - 1e-9 {
        return e("hardware.err.chain_clearance", Some(json!({"min": r6(2.0 * n(f, "layer"))})));
    }
    let fa = chain_facts(f, false);
    if n(f, "pin") < CHAIN_LEAST_PIN - 1e-9 || n(f, "pin") > fa.pin_max + 1e-9 {
        return e("hardware.err.chain_pin", Some(json!({"min": CHAIN_LEAST_PIN, "max": r6(fa.pin_max)})));
    }
    if fa.pitch < fa.min_pitch - 1e-9 {
        return e("hardware.err.chain_pitch", Some(json!({"min": r6(fa.min_pitch)})));
    }
    let bend_min = js::max(fa.pitch, fa.ho);
    if n(f, "bend") < bend_min - 1e-9 {
        return e("hardware.err.chain_bend", Some(json!({"min": r6(bend_min)})));
    }
    if f.get("ends").is_none() || jv::s(f, "ends") == "none" {
        return None;
    }
    if !CHAIN_ENDS.contains(&jv::s(f, "ends")) || !CHAIN_END_SCREWS.contains(&jv::s(f, "endScrew")) {
        return e("hardware.err.chain_end_choice", None);
    }
    if !(nn(n(f, "endLen")) && pos(n(f, "coverT"))) {
        return e("hardware.err.positive", None);
    }
    let ef = end_facts(f)?;
    if n(f, "width") < ef.least_width - 1e-9 {
        return e("hardware.err.chain_end_width", Some(json!({"screw": ef.screw, "min": r6(ef.least_width)})));
    }
    if wall < ef.least_wall - 1e-9 {
        return e("hardware.err.chain_end_floor", Some(json!({"screw": ef.screw, "min": r6(ef.least_wall)})));
    }
    if ef.cover && n(f, "coverT") < CHAIN_LEAST_WALL - 1e-9 {
        return e("hardware.err.chain_end_lip", Some(json!({"min": CHAIN_LEAST_WALL})));
    }
    if n(f, "endLen") > 0.0 && n(f, "endLen") < ef.auto - 1e-9 {
        return e("hardware.err.chain_end_length", Some(json!({"min": r6(ef.auto)})));
    }
    None
}

/// `cableShows(f, k)`: whether Properties lists a number of the two cable kinds now.
pub fn cable_shows(f: &Value, k: &str) -> bool {
    if k == "endLen" {
        return chain_ended(f);
    }
    if k == "coverT" {
        return chain_ended(f) && jv::is_true(f.get("endCover"));
    }
    if jv::s(f, "kind") != "cablechannel" {
        return true;
    }
    let fitting = jv::s(f, "fitting");
    match k {
        "run" | "bed" | "pieceLen" => fitting == "straight" || k == "bed" || (k == "pieceLen" && fitting == "path"),
        "length" => fitting == "corner" || fitting == "tee",
        "hole" => jv::s(f, "baseStyle") == "screw",
        "thick" | "skirtH" | "hook" | "allow" => !matches!(f.get("lid"), Some(Value::Bool(false))),
        _ => true,
    }
}
