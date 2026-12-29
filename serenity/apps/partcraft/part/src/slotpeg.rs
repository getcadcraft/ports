//! slotpeg.js (0.16 MW.1591, 0.17.0): the Slot peg, a kind of Printed hardware, DOM-free: sizes, rules and the refusals of its numbers. A plug that is
//! pushed into ONE slot of a slotted board and stays when things are lifted off it. Millimetres, 64-bit; our own starting sizes, not a standard.
//! The solid (slotpeg-mesh.js, Manifold) and the English text table `SLOTPEG_EN` (UI words) are not ported here.

use crate::js;
use crate::jv;
use serde_json::{Value, json};
use std::f64::consts::PI;

/// `SLOTPEG_FRONTS`.
pub const SLOTPEG_FRONTS: [&str; 3] = ["peg", "hook", "none"];
pub const LEG_MIN: f64 = 0.8;
pub const BOARD_MIN: f64 = 1.0;
pub const BOARD_MAX: f64 = 30.0;
pub const FLANGE_MIN: f64 = 0.8;
pub const LAND: f64 = 0.3;
/// `LEAD_DEG`: the slope that pushes a leg in.
pub const LEAD_DEG: f64 = 35.0;
/// `SLOTPEG_FIELDS`.
pub const SLOTPEG_FIELDS: [&str; 19] = [
    "slotW",
    "slotH",
    "boardT",
    "clearance",
    "legT",
    "legL",
    "catchH",
    "allow",
    "margin",
    "flangeT",
    "pegD",
    "pegLen",
    "pegTilt",
    "lipD",
    "lipT",
    "reach",
    "tipH",
    "arm",
    "width",
];
/// `SLOTPEG_NUMBERS`: the reader's other keys are already in its list.
pub const SLOTPEG_NUMBERS: [&str; 9] = ["flangeT", "legT", "legL", "catchH", "pegD", "pegLen", "pegTilt", "lipD", "lipT"];

/// `SLOTPEG_DEFAULTS`.
pub fn slotpeg_defaults() -> Value {
    json!({"op": "new", "slotW": 5, "slotH": 15, "boardT": 5, "clearance": 0.4, "margin": 2, "flangeT": 2, "legs": 2, "legT": 1.2, "legL": 10, "catchH": 0.8,
        "allow": 2.5, "front": "peg", "pegD": 6, "pegLen": 20, "pegTilt": 10, "lipD": 9, "lipT": 2, "reach": 12, "tipH": 8, "arm": 3, "width": 6, "flatSide": true})
}
fn f(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn r6(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn n6(x: f64) -> Value {
    jv::num(r6(x))
}
fn up(x: f64) -> f64 {
    r6(((x * 100.0 - 1e-6).ceil()) / 100.0)
}
fn down(x: f64) -> f64 {
    r6(((x * 100.0 + 1e-6).floor()) / 100.0)
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

/// `slotPegGeometry(f)`: the sizes (see the JS for what each is).
#[derive(Clone, Copy, Debug)]
pub struct SlotPegGeom {
    pub bw: f64,
    pub bl: f64,
    pub rb: f64,
    pub sc: f64,
    pub hs: f64,
    pub lw: f64,
    pub out: f64,
    pub tip: f64,
    pub over: f64,
    pub run: f64,
    pub deflect: f64,
    pub catches: f64,
    pub strain: f64,
    pub allow: f64,
    pub strain_over: bool,
    pub stem: f64,
    pub gap: f64,
    pub flange: f64,
    pub play: f64,
    pub catch_at: f64,
    pub bar: f64,
    pub body_end: f64,
    pub length: f64,
    pub max_t: f64,
    pub min_l: f64,
}
impl SlotPegGeom {
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("bw", jv::num(self.bw)),
            ("bl", jv::num(self.bl)),
            ("rb", jv::num(self.rb)),
            ("sc", jv::num(self.sc)),
            ("hs", jv::num(self.hs)),
            ("lw", jv::num(self.lw)),
            ("out", jv::num(self.out)),
            ("tip", jv::num(self.tip)),
            ("over", jv::num(self.over)),
            ("run", jv::num(self.run)),
            ("deflect", jv::num(self.deflect)),
            ("catches", jv::num(self.catches)),
            ("strain", jv::num(self.strain)),
            ("allow", jv::num(self.allow)),
            ("strainOver", Value::Bool(self.strain_over)),
            ("stem", jv::num(self.stem)),
            ("gap", jv::num(self.gap)),
            ("F", jv::num(self.flange)),
            ("play", jv::num(self.play)),
            ("catchAt", jv::num(self.catch_at)),
            ("bar", jv::num(self.bar)),
            ("bodyEnd", jv::num(self.body_end)),
            ("length", jv::num(self.length)),
            ("maxT", jv::num(self.max_t)),
            ("minL", jv::num(self.min_l)),
        ])
    }
}
pub fn slot_peg_geometry(v: &Value) -> SlotPegGeom {
    let g = f(v, "clearance");
    let (slot_w, slot_h) = (f(v, "slotW"), f(v, "slotH"));
    let (leg_t, leg_l, catch_h) = (f(v, "legT"), f(v, "legL"), f(v, "catchH"));
    let bw = slot_w - g;
    let bl = slot_h - g;
    let rb = bw / 2.0;
    let sc = js::max(0.0, (slot_h - slot_w) / 2.0);
    let hs = bl / 2.0;
    let r = slot_w / 2.0;
    let lw = 0.7 * bw;
    let out = sc + js::max(0.0, rb * rb - lw * lw / 4.0).sqrt();
    let tip = hs + catch_h;
    let over = tip - out;
    let run = over / (LEAD_DEG * PI / 180.0).tan();
    let deflect = tip - (sc + js::max(0.0, r * r - lw * lw / 4.0).sqrt());
    let catches = tip - slot_h / 2.0;
    let strain = 100.0 * 1.5 * leg_t * deflect / (leg_l * leg_l);
    let a = f(v, "allow");
    let allow = if a > 0.0 { a } else { 0.0 };
    let strain_over = allow > 0.0 && strain > allow + 1e-9;
    let stem = js::min(1.5, out - leg_t - deflect - 0.3);
    let gap = out - leg_t - stem;
    let flange = if jv::is_str(v.get("op"), "add") { 0.0 } else { f(v, "flangeT") };
    let play = js::max(g, 0.4);
    let board_t = f(v, "boardT");
    let catch_at = flange + board_t + play;
    let bar = js::max(1.6, leg_t);
    let on = allow > 0.0 && deflect > 0.0;
    SlotPegGeom {
        bw,
        bl,
        rb,
        sc,
        hs,
        lw,
        out,
        tip,
        over,
        run,
        deflect,
        catches,
        strain,
        allow,
        strain_over,
        stem,
        gap,
        flange,
        play,
        catch_at,
        bar,
        body_end: flange + board_t,
        length: catch_at + leg_l + bar,
        max_t: if on { allow * leg_l * leg_l / (150.0 * deflect) } else { f64::NAN },
        min_l: if on { (150.0 * leg_t * deflect / allow).sqrt() } else { f64::NAN },
    }
}

fn p(k: &'static str, vars: Value) -> Option<(&'static str, Value)> {
    Some((k, vars))
}
/// `slotPegProblem(f, pos, nn)`: the message key and its values when the sizes cannot make the piece, else none.
pub fn slot_peg_problem(v: &Value) -> Option<(&'static str, Value)> {
    let legs = f(v, "legs");
    let front_ok = jv::as_str(v.get("front")).is_some_and(|s| SLOTPEG_FRONTS.contains(&s));
    if !front_ok || !(legs == 1.0 || legs == 2.0) || !matches!(v.get("flatSide"), Some(Value::Bool(_))) {
        return p("hardware.err.kind", Value::Null);
    }
    let (slot_w, slot_h, board_t, leg_t, leg_l, catch_h) =
        (f(v, "slotW"), f(v, "slotH"), f(v, "boardT"), f(v, "legT"), f(v, "legL"), f(v, "catchH"));
    let (clearance, allow) = (f(v, "clearance"), f(v, "allow"));
    if !(pos(slot_w)
        && pos(slot_h)
        && pos(board_t)
        && pos(leg_t)
        && pos(leg_l)
        && pos(catch_h)
        && clearance.is_finite()
        && allow.is_finite()
        && allow >= 0.0)
    {
        return p("hardware.err.positive", Value::Null);
    }
    let add = jv::is_str(v.get("op"), "add");
    let (margin, flange_t) = (f(v, "margin"), f(v, "flangeT"));
    if !add && !(pos(margin) && pos(flange_t)) {
        return p("hardware.err.positive", Value::Null);
    }
    if !(clearance > 0.0) {
        return p("hardware.err.slotpeg_fit", Value::Null);
    }
    if slot_h < slot_w - 1e-9 {
        return p("hardware.err.slotpeg_slot", json!({"w": n6(slot_w), "h": n6(slot_h)}));
    }
    if slot_w - clearance < 2.0 - 1e-9 {
        return p("hardware.err.slotpeg_narrow", json!({"d": n6(js::max(0.0, slot_w - clearance))}));
    }
    if board_t < BOARD_MIN - 1e-9 || board_t > BOARD_MAX + 1e-9 {
        return p("hardware.err.slotpeg_board", json!({"t": n6(board_t), "min": BOARD_MIN, "max": BOARD_MAX}));
    }
    if leg_t < LEG_MIN - 1e-9 {
        return p("hardware.err.slotpeg_thin", json!({"t": n6(leg_t), "min": LEG_MIN}));
    }
    let k = slot_peg_geometry(v);
    if !(k.catches > clearance + 1e-9) {
        let e = js::to_fixed(js::max(0.0, k.catches), 2).parse::<f64>().unwrap_or(f64::NAN);
        return p(
            "hardware.err.slotpeg_shallow",
            json!({"c": n6(catch_h), "e": n6(e), "fit": n6(clearance), "min": jv::num(up(1.5 * clearance + 0.01))}),
        );
    }
    if k.over > k.lw - 0.8 + 1e-9 {
        return p("hardware.err.slotpeg_tall", json!({"max": jv::num(down(k.lw - 0.8 - (k.hs - k.out)))}));
    }
    if leg_l < LAND + k.run + 1.0 - 1e-9 {
        return p("hardware.err.slotpeg_short", json!({"min": jv::num(up(LAND + k.run + 1.0))}));
    }
    if k.stem < 0.8 - 1e-9 {
        return p("hardware.err.slotpeg_room", json!({"t": n6(leg_t), "max": jv::num(down(js::max(0.0, k.out - k.deflect - 0.3 - 0.8)))}));
    }
    if k.strain_over {
        let key = if down(k.max_t) >= LEG_MIN { "hardware.err.slotpeg_strain" } else { "hardware.err.slotpeg_strain_long" };
        let e = js::to_fixed(k.strain, 2).parse::<f64>().unwrap_or(f64::NAN);
        return p(key, json!({"e": n6(e), "a": n6(allow), "l": jv::num(up(k.min_l)), "t": jv::num(down(k.max_t)), "min": LEG_MIN}));
    }
    if !add {
        if margin < FLANGE_MIN - 1e-9 {
            return p("hardware.err.slotpeg_flange", json!({"m": n6(margin), "min": FLANGE_MIN}));
        }
        if flange_t < FLANGE_MIN - 1e-9 {
            return p("hardware.err.slotpeg_flangethin", json!({"min": FLANGE_MIN}));
        }
    } else if !jv::is_str(v.get("front"), "none") {
        return p("hardware.err.slotpeg_addfront", Value::Null);
    }
    if jv::is_str(v.get("front"), "peg") {
        let (peg_d, peg_len, tilt, lip_d, lip_t) = (f(v, "pegD"), f(v, "pegLen"), f(v, "pegTilt"), f(v, "lipD"), f(v, "lipT"));
        if !(pos(peg_d) && pos(peg_len) && nn(tilt) && pos(lip_d) && pos(lip_t)) {
            return p("hardware.err.positive", Value::Null);
        }
        if peg_d < 2.0 - 1e-9 {
            return p("hardware.err.slotpeg_pegthin", Value::Null);
        }
        if lip_d < peg_d - 1e-9 {
            return p("hardware.err.slotpeg_lip", json!({"min": n6(peg_d)}));
        }
        if tilt > 30.0 + 1e-9 || (peg_d / 2.0) * (tilt * PI / 180.0).sin() > flange_t / 2.0 - 0.05 {
            let a = js::min(1.0, (flange_t / 2.0 - 0.05) / (peg_d / 2.0)).asin() * 180.0 / PI;
            return p("hardware.err.slotpeg_tilt", json!({"max": jv::num(down(js::min(30.0, a)))}));
        }
    }
    if jv::is_str(v.get("front"), "hook") {
        let (reach, tip_h, arm, width) = (f(v, "reach"), f(v, "tipH"), f(v, "arm"), f(v, "width"));
        if !(pos(reach) && pos(tip_h) && pos(arm) && pos(width)) {
            return p("hardware.err.positive", Value::Null);
        }
        if arm < 1.2 - 1e-9 || width < 2.0 - 1e-9 {
            return p("hardware.err.slotpeg_hookthin", Value::Null);
        }
    }
    None
}

/// `slotPegShows(f, k)`: whether Properties lists a number field now.
pub fn slot_peg_shows(v: &Value, k: &str) -> bool {
    if !SLOTPEG_FIELDS.contains(&k) {
        return false;
    }
    if ["pegD", "pegLen", "pegTilt", "lipD", "lipT"].contains(&k) {
        return jv::is_str(v.get("front"), "peg");
    }
    if ["reach", "tipH", "arm", "width"].contains(&k) {
        return jv::is_str(v.get("front"), "hook");
    }
    if k == "margin" || k == "flangeT" {
        return !jv::is_str(v.get("op"), "add");
    }
    true
}
