//! hardware.js — the Printed hardware feature's data (DOM-free): the screw table, the field lists and starting values,
//! every kind's refusals (`*Problem`), geometry and closed-form read-outs (`*Facts`), the hinge print check, the file
//! reader and the version tests. The solids are hardware-mesh.js (not ported).
//!
//! Ported kinds: standoff, clip, hinge (separate / in place / click-on / living), knob, bracket, hook, bearing, spline,
//! cable clip, magnet pocket, honeycomb panel, open box (a plain rectangle: no cup, label holder or grip notch), clamp
//! (ring, wall strap, band with tabs) and handle. The kinds that stand on modules the tree lacks (pulley, seat pad,
//! cable channel and chain, fan plates, wall mounts and board parts, NFC pocket, printed spring, and the open box's
//! extras) answer [`Unported`]: their `*Problem`, defaults and file reading are those modules' (pulley.js, seatpad.js,
//! cable-parts.js, fanplate.js, wallmount.js, nfc-pocket.js, spring.js, openbox.js). Their value lists that
//! `readHardware` checks for ANY kind are kept below as copies, marked with their source.
//!
//! Spec gap: JS reads `SCREWS[f.screw]`, so a screw named like an `Object.prototype` member ("constructor") is a
//! truthy non-screw there; here it is simply not a screw. A field that is `null`, a boolean or a numeric string takes
//! part in JS arithmetic by coercion; here it counts as a non-number (NaN, and not finite for `pos` / `nn`).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::readers::{self as rd, Ctx};
use serde_json::Value;

/// A refusal: the message key and its values (the words are `i18n::t(key, ...)`).
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub key: &'static str,
    pub vars: Vec<(&'static str, Value)>,
}
impl Problem {
    /// `[key]` or `[key, { values }]`, as the JS returns it.
    pub fn to_json(&self) -> Value {
        let mut a = vec![Value::String(self.key.to_string())];
        if !self.vars.is_empty() {
            a.push(jv::obj(self.vars.iter().map(|(k, v)| (*k, v.clone())).collect()));
        }
        Value::Array(a)
    }
}
/// A kind (or part of a kind) that stands on a module this tree lacks.
#[derive(Clone, Debug, PartialEq)]
pub struct Unported(pub String);

fn p(key: &'static str) -> Option<Problem> {
    Some(Problem { key, vars: Vec::new() })
}
fn pv(key: &'static str, vars: Vec<(&'static str, f64)>) -> Option<Problem> {
    Some(Problem { key, vars: vars.into_iter().map(|(k, v)| (k, jv::num(v))).collect() })
}
fn pw(key: &'static str, mut vars: Vec<(&'static str, f64)>, extra: Vec<(&'static str, Value)>) -> Option<Problem> {
    let mut o: Vec<(&'static str, Value)> = vars.drain(..).map(|(k, v)| (k, jv::num(v))).collect();
    o.extend(extra);
    Some(Problem { key, vars: o })
}

pub const HARDWARE_KINDS: [&str; 17] = [
    "standoff",
    "clip",
    "hinge",
    "knob",
    "bracket",
    "hook",
    "bearing",
    "plainbearing",
    "pulley",
    "spline",
    "cableclip",
    "magnetpocket",
    "honeypanel",
    "openbox",
    "clamp",
    "handle",
    "seatpad",
];
/// The kinds other modules add to `HARDWARE_KINDS` (wallmount.js, fanplate.js, cable-parts.js, nfc-pocket.js, spring.js).
pub const EXTRA_KINDS: [&str; 20] = [
    "keyhole",
    "cleat",
    "adhesive",
    "zipslot",
    "zipanchor",
    "boardpegs",
    "boardjoiner",
    "boardpanel",
    "slotback",
    "wallpeg",
    "slotpeg",
    "fanmount",
    "fanblank",
    "monitorplate",
    "cablechannel",
    "cablechain",
    "nfcpocket",
    "drawerbox",
    "adapter",
    "tray",
];
/// `HARDWARE_KINDS` as the JS builds it: the sixteen, then wall mounts, fan plates, cable parts, NFC and spring kinds.
pub fn is_hardware_kind(k: &str) -> bool {
    HARDWARE_KINDS.contains(&k) || EXTRA_KINDS.contains(&k) || k == "spring"
}
fn ported_kind(k: &str) -> bool {
    (HARDWARE_KINDS.contains(&k) && !matches!(k, "pulley" | "seatpad"))
        || matches!(k, "slotback" | "wallpeg" | "slotpeg" | "drawerbox" | "adapter" | "tray")
}
pub const CLAMP_PIECES: [f64; 2] = [1.0, 2.0];
pub const CLAMP_STYLES: [&str; 3] = ["ring", "strap", "pclip"];
pub const PCLIP_EAR: f64 = 12.0;
pub const PCLIP_LEAST_THICK: f64 = 0.8;
pub const PCLIP_ROUND_WALL: f64 = 2.0;
/// Pass `STRAP_DEFAULTS` keys with their values.
pub const STRAP_DEFAULTS: [(&str, f64); 4] = [("earLen", 12.0), ("cbore", 0.0), ("cboreD", 0.0), ("cboreDepth", 0.0)];
pub const CLAMP_SCREWS: [f64; 3] = [1.0, 2.0, 3.0];
pub const STANDOFF_DEFAULT_T: f64 = 10.0;
pub const STANDOFF_MIN: f64 = 1.0;
pub const STANDOFF_MAX: f64 = 200.0;
pub const SLOT_BORE_DEFAULTS: [(&str, f64); 3] = [("slotW", 1.2), ("slotPitch", 4.0), ("slotDepth", 2.0)];
pub const SLOT_BORE_MIN_W: f64 = 0.6;
pub const SLOT_BORE_MAX_W: f64 = 5.0;
pub const SLOT_LEAST_FINGER: f64 = 0.8;
pub const HANDLE_MOUNTS: [&str; 2] = ["face", "recess"];
pub const BEARING_RACES: [&str; 2] = ["closed", "open"];
pub const SPLINE_PIECES: [&str; 3] = ["shaft", "hub", "both"];
pub const HARDWARE_OPS: [&str; 3] = ["add", "cut", "new"];
pub const CLIP_BASES: [&str; 2] = ["screw", "flat"];
pub const CELL_TURNS: [f64; 2] = [0.0, 30.0];
pub const HARDWARE_SHAPES: [&str; 2] = ["round", "hex"];
pub const HARDWARE_HOLES: [&str; 4] = ["none", "tap", "clear", "typed"];
pub const HARDWARE_MODES: [&str; 4] = ["separate", "inplace", "clickon", "living"];
pub const HINGE_RELIEFS: [&str; 3] = ["flat", "v", "round"];
pub const KNOB_GRIPS: [&str; 4] = ["round", "fluted", "lobed", "pointer"];
pub const KNOB_EDGES: [&str; 3] = ["none", "chamfer", "round"];
pub const KNOB_SHAFTS: [&str; 3] = ["round", "d", "hex"];
pub const PULLEY_SHAFTS: [&str; 4] = ["round", "d", "hex", "spline"];
pub const KNOB_SCREWS: [&str; 3] = ["none", "tap", "typed"];
pub const BRACKET_MODES: [&str; 2] = ["clear", "typed"];
pub const BRACKET_SHAPES: [&str; 3] = ["plain", "countersunk", "slot"];
pub const BRACKET_GUSSETS: [&str; 3] = ["none", "middle", "edges"];
pub const HOOK_SHAPES: [&str; 2] = ["j", "u"];
/// `HARDWARE_BASE`, `HARDWARE_ICONS` and the label key of the feature.
pub const HARDWARE_LABEL_KEY: &str = "model.feature.hardware";
pub const HARDWARE_BASE_NAME: &str = "Hardware";
pub const HARDWARE_ICON: &str = "tools";
pub const RIB_COUNTS: [f64; 5] = [0.0, 2.0, 3.0, 4.0, 6.0];
pub const CLAMP_LENGTHS: [f64; 17] = [6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0];
pub const CLAMP_LEAST_WALL: f64 = 1.2;
pub const HANDLE_LEAST_CLEARANCE: f64 = 0.1;
pub const HANDLE_LEAST_PIN: f64 = 1.5;
const BIG: f64 = 1e6;

// Value lists `readHardware` checks for any kind, copied from the modules that own them (not ported here).
/// pulley.js `PULLEY_GROOVES`, `PULLEY_FORMS`, `PULLEY_CENTRES`, `PULLEY_COLLARS`, `PULLEY_DRIVE_FITS`, `PULLEY_BELT_FORMS`.
const PULLEY_GROOVES: [&str; 3] = ["v", "round", "teeth"];
const PULLEY_FORMS: [&str; 3] = ["round", "flat", "curved"];
const PULLEY_CENTRES: [&str; 2] = ["bore", "bearing"];
const PULLEY_COLLARS: [&str; 3] = ["none", "one", "both"];
const PULLEY_DRIVE_FITS: [&str; 2] = ["typed", "belt"];
const PULLEY_BELT_FORMS: [&str; 2] = ["teeth", "plain"];
/// pulley.js `PULLEY_NUMBERS`.
const PULLEY_NUMBERS: [&str; 25] = [
    "splineRoot",
    "vTop",
    "vAngle",
    "grooveDepth",
    "ropeD",
    "seatD",
    "seatW",
    "lipW",
    "seatFit",
    "collarD",
    "collarH",
    "beltTeeth",
    "beltPitch",
    "toothR",
    "grooveBottomW",
    "toothAngle",
    "pitchOffset",
    "toothFit",
    "mateTeeth",
    "centreDist",
    "beltT",
    "mateBore",
    "curveR",
    "flankR",
    "tipR",
];
/// wallmount.js `WALLMOUNT_NUMBERS`, `CLEAT_SIDES`, `ZIP_STYLES`, `BEVEL_MIN`, `BEVEL_MAX`.
const WALLMOUNT_NUMBERS: [&str; 37] = [
    "keyD",
    "keyS",
    "travel",
    "lip",
    "pocket",
    "bevel",
    "tieW",
    "tieT",
    "spacing",
    "boardT",
    "wireD",
    "holeEdge",
    "seam",
    "margin",
    "screwSpacing",
    "bossD",
    "standoff",
    "bedW",
    "bedD",
    "slotW",
    "slotH",
    "spacingUp",
    "tongueT",
    "tongueW",
    "turnL",
    "headD",
    "neckD",
    "baseD",
    "flangeT",
    "legT",
    "legL",
    "catchH",
    "pegD",
    "pegLen",
    "pegTilt",
    "lipD",
    "lipT",
];
const CLEAT_SIDES: [&str; 3] = ["both", "wall", "part"];
const ZIP_STYLES: [&str; 2] = ["slots", "bridge"];
const BEVEL_MIN: f64 = 30.0;
const BEVEL_MAX: f64 = 60.0;
/// wallmount.js `PEG_STYLES`, `PEG_MAX_COLUMNS` (the JS value is read from there: 12), `JOIN_STYLES`, `JOIN_MAX_ROWS`, `TURN_DIRS`.
/// seatpad.js `SEAT_*`; `BUMPERS` keys. cable-parts.js `CABLE_FITTINGS`, `CHAIN_MAX_LINKS`. fanplate.js `FAN_SIZES`, `FAN_GRILLES`,
/// `PLATE_SQUARES`, `GUARD_MAX`. nfc-pocket.js `NFC_SIZE_KEYS`, `NFC_SHAPES`, `NFC_MAX_LAYERS`. spring.js `SPRING_FORMS`,
/// `SPRING_MAX`. boardpanel.js `BOARD_HOLE_*`. pulley.js `PULLEY_PROFILES` keys.
const PEG_STYLES: [&str; 3] = ["pegs", "wire", "slots"];
const JOIN_STYLES: [&str; 2] = ["plate", "clip"];
const TURN_DIRS: [&str; 2] = ["down", "up"];
const SEAT_SHAPES: [&str; 2] = ["round", "rect"];
const SEAT_FACINGS: [&str; 3] = ["face", "plane", "axis"];
const SEAT_PLANES: [&str; 3] = ["front", "top", "right"];
const SEAT_AXES: [&str; 3] = ["x", "y", "z"];
const BUMPER_KEYS: [&str; 12] =
    ["r6.4x2", "r8x2.5", "r10x3", "r11.1x5", "r12.7x3.5", "r12.7x6", "r16x8", "r19x4", "r22x10", "s10x3", "s12.7x6", "s20.5x7.5"];
const CABLE_FITTINGS: [&str; 3] = ["straight", "corner", "tee"];
const FAN_SIZES: [f64; 8] = [40.0, 50.0, 60.0, 70.0, 80.0, 92.0, 120.0, 140.0];
const FAN_GRILLES: [&str; 4] = ["round", "rings", "bars", "hex"];
const PLATE_SQUARES: [&str; 3] = ["75", "100", "both"];
const NFC_SIZE_KEYS: [&str; 7] = ["r25", "r30", "r35", "s25", "c25", "c30", "custom"];
const NFC_SHAPES: [&str; 2] = ["round", "square"];
const SPRING_FORMS: [&str; 4] = ["spiral", "serpentine", "leaf", "centering"];
const BOARD_HOLE_MODES: [&str; 2] = ["clear", "typed"];
const BOARD_HOLE_SHAPES: [&str; 2] = ["plain", "countersunk"];
const BOARD_HOLE_KINDS: [&str; 2] = ["round", "slot"];
const PULLEY_PROFILE_KEYS: [&str; 2] = ["c2", "c3"];
const BOX_OUTLINES: [&str; 2] = ["rect", "round"];
const BOX_NUMBERS: [&str; 7] = ["boxD", "boxFlat", "labelW", "labelH", "labelT", "gripW", "gripD"];

/// One ISO metric screw: nominal, clearance hole (ISO 273 medium), tap drill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screw {
    pub d: f64,
    pub clear: f64,
    pub tap: f64,
}
pub const SCREW_NAMES: [&str; 7] = ["M2", "M2.5", "M3", "M4", "M5", "M6", "M8"];
/// `SCREWS[name]`.
pub fn screw(name: &str) -> Option<Screw> {
    let (d, clear, tap) = match name {
        "M2" => (2.0, 2.4, 1.6),
        "M2.5" => (2.5, 2.9, 2.05),
        "M3" => (3.0, 3.4, 2.5),
        "M4" => (4.0, 4.5, 3.3),
        "M5" => (5.0, 5.5, 4.2),
        "M6" => (6.0, 6.6, 5.0),
        "M8" => (8.0, 9.0, 6.8),
        _ => return None,
    };
    Some(Screw { d, clear, tap })
}
/// `NUTS[name]`: hex nut across flats and thickness (mm).
pub fn nut(name: &str) -> Option<(f64, f64)> {
    match name {
        "M3" => Some((5.5, 2.4)),
        "M4" => Some((7.0, 3.2)),
        "M5" => Some((8.0, 4.0)),
        "M6" => Some((10.0, 5.0)),
        "M8" => Some((13.0, 6.5)),
        _ => None,
    }
}
fn screw_of(f: &Value, k: &str) -> Option<Screw> {
    jv::as_str(f.get(k)).and_then(screw)
}

// ---------------------------------------------------------------- small helpers
fn n(f: &Value, k: &str) -> f64 {
    jv::n(f, k)
}
fn pos(v: f64) -> bool {
    v.is_finite() && v > 0.0
}
fn nn(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}
fn r6(v: f64) -> f64 {
    js::prec_num(v, 6)
}
fn rad(d: f64) -> f64 {
    d * std::f64::consts::PI / 180.0
}
fn is_in(f: &Value, k: &str, list: &[&str]) -> bool {
    jv::as_str(f.get(k)).is_some_and(|s| list.contains(&s))
}
fn is_int(v: f64) -> bool {
    js::is_integer(v)
}
fn truthy_f(f: &Value, k: &str) -> bool {
    jv::truthy(f.get(k))
}
fn is_true(f: &Value, k: &str) -> bool {
    jv::is_true(f.get(k))
}
fn pt(a: f64, b: f64) -> Value {
    jv::nums(&[a, b])
}
fn count_of(x: f64) -> usize {
    if x.is_finite() && x > 0.0 { js::count(x, 100_000) } else { 0 }
}

// ---------------------------------------------------------------- field lists
const F_CLAMP: [&str; 15] = [
    "pipe",
    "play",
    "wall",
    "thick",
    "width",
    "gap",
    "clearance",
    "earLen",
    "hole",
    "cboreD",
    "cboreDepth",
    "standoffT",
    "slotW",
    "slotPitch",
    "slotDepth",
];
const F_HANDLE: [&str; 7] = ["width", "gripLen", "bar", "pin", "clearance", "notch", "wall"];
const F_CABLECLIP: [&str; 8] = ["cable", "count", "wall", "mouth", "width", "gap", "baseT", "hole"];
const F_MAGNET: [&str; 7] = ["magnetD", "magnetH", "clearance", "wellD", "wellH", "cover", "wall"];
const F_HONEY: [&str; 7] = ["length", "width", "thick", "cell", "cellWall", "rim", "skin"];
const F_OPENBOX: [&str; 13] =
    ["boxD", "boxFlat", "length", "width", "height", "wall", "radius", "bottom", "labelW", "labelH", "labelT", "gripW", "gripD"];
const F_PLAIN: [&str; 7] = ["bore", "od", "width", "clearance", "ridge", "chamfer", "wall"];
const F_BEARING: [&str; 8] = ["bore", "od", "width", "balls", "ball", "clearance", "chamfer", "wall"];
const F_SPLINE: [&str; 11] = ["root", "teeth", "toothH", "toothW", "length", "clearance", "entry", "hubOd", "hubLen", "gap", "wall"];
const F_STANDOFF: [&str; 15] =
    ["size", "height", "hole", "depth", "wall", "stud", "studH", "flange", "flangeT", "fillet", "ribs", "ribT", "ribH", "ribL", "ribAngle"];
const F_CLIP: [&str; 13] =
    ["length", "width", "thick", "tip", "hook", "lead", "ret", "base", "fillet", "clearance", "wall", "allow", "gap"];
const F_HINGE: [&str; 15] = [
    "length",
    "width",
    "thick",
    "knuckles",
    "knuckle",
    "pin",
    "clearance",
    "snap",
    "strip",
    "stripW",
    "fold",
    "allow",
    "wall",
    "holes",
    "gap",
];
const F_HOOK: [&str; 15] =
    ["plateH", "width", "thick", "radius", "armAt", "reach", "bend", "tipH", "arm", "tip", "lip", "opening", "holes", "hole", "wall"];
const F_BRACKET: [&str; 16] = [
    "legA",
    "legB",
    "width",
    "thick",
    "corner",
    "fillet",
    "holesA",
    "holesB",
    "rows",
    "hole",
    "slot",
    "first",
    "pitch",
    "gussetT",
    "gussetSize",
    "wall",
];
const F_KNOB: [&str; 17] = [
    "size",
    "height",
    "flutes",
    "fluteD",
    "lobes",
    "edgeS",
    "skirt",
    "skirtH",
    "pointW",
    "pointH",
    "bore",
    "flat",
    "boreDepth",
    "clearance",
    "setH",
    "setD",
    "wall",
];

/// `hardwareFields(kind)`: the numeric fields Properties lists for a kind. `Err` for a kind whose list lives in a module
/// this tree lacks; a kind nobody knows gets the standoff's, as in the JS.
pub fn hardware_fields(kind: &str) -> Result<&'static [&'static str], Unported> {
    Ok(match kind {
        "clamp" => &F_CLAMP,
        "handle" => &F_HANDLE,
        "cableclip" => &F_CABLECLIP,
        "magnetpocket" => &F_MAGNET,
        "honeypanel" => &F_HONEY,
        "openbox" => &F_OPENBOX,
        "bearing" => &F_BEARING,
        "spline" => &F_SPLINE,
        "standoff" => &F_STANDOFF,
        "clip" => &F_CLIP,
        "hinge" => &F_HINGE,
        "hook" => &F_HOOK,
        "bracket" => &F_BRACKET,
        "knob" => &F_KNOB,
        "plainbearing" => &F_PLAIN,
        "tray" => &crate::tray::TRAY_NUMBERS,
        "slotback" => &crate::slotback::SLOTBACK_FIELDS,
        "wallpeg" => &crate::slotback::WALLPEG_FIELDS,
        "slotpeg" => &crate::slotpeg::SLOTPEG_FIELDS,
        "drawerbox" => &crate::drawerbox::DRAWER_NUMBERS,
        "adapter" => &crate::adapter::ADAPTER_FIELDS,
        "pulley" | "seatpad" | "cablechannel" | "cablechain" | "nfcpocket" | "spring" => {
            return Err(Unported(format!("hardwareFields({kind}): the list is in another module")));
        }
        k if EXTRA_KINDS.contains(&k) => {
            return Err(Unported(format!("hardwareFields({kind}): the list is in another module")));
        }
        _ => &F_STANDOFF,
    })
}

/// `knobShows(f, k)`.
pub fn knob_shows(f: &Value, k: &str) -> bool {
    let grip = jv::s(f, "grip");
    match k {
        "flutes" => grip == "fluted",
        "fluteD" => grip == "fluted" || grip == "lobed",
        "lobes" => grip == "lobed",
        "pointW" | "pointH" => grip == "pointer",
        "edgeS" => jv::s(f, "edge") != "none",
        "skirtH" => n(f, "skirt") > 0.0,
        "flat" => jv::s(f, "shaft") == "d",
        "setH" => jv::s(f, "setScrew") != "none",
        "setD" => jv::s(f, "setScrew") == "typed",
        _ => true,
    }
}
/// `bracketShows(f, k)`.
pub fn bracket_shows(f: &Value, k: &str) -> bool {
    match k {
        "hole" => jv::s(f, "holeMode") == "typed",
        "slot" => jv::s(f, "holeShape") == "slot",
        "gussetT" | "gussetSize" => jv::s(f, "gusset") != "none",
        "rows" | "first" | "pitch" => n(f, "holesA") > 0.0 || n(f, "holesB") > 0.0,
        _ => true,
    }
}
/// `hookShows(f, k)`.
pub fn hook_shows(f: &Value, k: &str) -> bool {
    match k {
        "hole" => jv::s(f, "holeMode") == "typed",
        "lip" => jv::s(f, "hookShape") != "u",
        _ => true,
    }
}
/// `splineShows(f, k)`.
pub fn spline_shows(f: &Value, k: &str) -> bool {
    let piece = jv::s(f, "piece");
    match k {
        "length" => piece != "hub",
        "hubLen" => piece != "shaft",
        "hubOd" | "wall" => piece != "shaft" && jv::s(f, "op") != "cut",
        "gap" => piece == "both",
        _ => true,
    }
}
/// `cableclipShows(f, k)`.
pub fn cableclip_shows(f: &Value, k: &str) -> bool {
    if k == "hole" { jv::s(f, "baseStyle") == "screw" } else { true }
}
/// `clampShows(f, k)`.
pub fn clamp_shows(f: &Value, k: &str) -> bool {
    let style = jv::s(f, "clampStyle");
    if matches!(k, "slotW" | "slotPitch" | "slotDepth") {
        return style != "strap" && is_true(f, "slots");
    }
    if k == "standoffT" {
        return style == "strap" && is_true(f, "standoff");
    }
    if style == "pclip" {
        return if k == "hole" { jv::s(f, "holeMode") == "typed" } else { !["wall", "clearance", "cboreD", "cboreDepth"].contains(&k) };
    }
    if style != "strap" {
        return !["thick", "earLen", "hole", "cboreD", "cboreDepth"].contains(&k);
    }
    if matches!(k, "wall" | "gap" | "clearance") {
        return false;
    }
    if k == "hole" {
        return jv::s(f, "holeMode") == "typed";
    }
    if k == "cboreD" || k == "cboreDepth" {
        return is_true(f, "cbore");
    }
    true
}
/// `hingeShows(f, k)`.
pub fn hinge_shows(f: &Value, k: &str) -> bool {
    let mode = jv::s(f, "mode");
    let living = mode == "living";
    match k {
        "snap" => mode == "clickon",
        "allow" => mode == "clickon" || living,
        "strip" | "stripW" | "fold" => living,
        "knuckles" | "knuckle" | "pin" | "clearance" | "gap" | "holes" | "wall" => !living,
        _ => true,
    }
}

// ---------------------------------------------------------------- defaults
fn set_all(o: &mut Value, pairs: Vec<(&str, Value)>) {
    for (k, v) in pairs {
        jv::set(o, k, v);
    }
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn sv(x: &str) -> Value {
    Value::String(x.to_string())
}

/// `baseDefaults(kind)`: the shared starting values, in the JS's key order.
fn base_defaults(kind: &str) -> Value {
    let k = kind;
    let kn = |a: &str| k == a;
    let ch = |a: f64, b: f64| if kn("knob") { a } else { b };
    let mut o = jv::obj(Vec::new());
    set_all(
        &mut o,
        vec![
            ("pipe", nv(22.0)),
            ("play", nv(0.3)),
            ("pieces", nv(1.0)),
            ("foot", false.into()),
            ("footScrew", sv("M4")),
            ("gripLen", nv(60.0)),
            ("bar", nv(8.0)),
            ("mount", sv("face")),
            ("notch", nv(8.0)),
            ("cable", nv(5.0)),
            ("count", nv(1.0)),
            ("mouth", nv(0.7)),
            ("baseStyle", sv("screw")),
            ("baseT", nv(2.0)),
            ("magnetD", nv(6.0)),
            ("magnetH", nv(3.0)),
            ("wellD", nv(0.0)),
            ("wellH", nv(0.6)),
            ("cover", nv(0.0)),
            ("cell", nv(8.0)),
            ("cellWall", nv(1.2)),
            ("rim", nv(3.0)),
            ("skin", nv(0.0)),
            ("cellTurn", nv(0.0)),
            ("fitting", sv("straight")),
            ("lid", true.into()),
            ("run", nv(600.0)),
            ("bed", nv(250.0)),
            ("pieceLen", nv(0.0)),
            ("tongue", nv(6.0)),
            ("links", nv(12.0)),
            ("bottom", nv(2.0)),
            ("draft", nv(0.0)),
            ("sink", nv(1.0)),
            ("facing", sv("face")),
            ("facePlane", sv("top")),
            ("faceAxis", sv("z")),
            ("wallAt", Value::Null),
            ("wallDir", Value::Null),
            ("kind", sv(if is_hardware_kind(k) { k } else { "standoff" })),
            ("plane", jv::obj(vec![("kind", sv("base")), ("name", sv("top"))])),
            ("at", pt(0.0, 0.0)),
            ("angle", nv(0.0)),
            ("op", sv("add")),
            ("reverse", false.into()),
            ("gap", nv(10.0)),
            ("wall", nv(1.2)),
            ("shape", sv("hex")),
            ("size", nv(ch(20.0, 8.0))),
            ("height", nv(12.0)),
        ],
    );
    let bh = kn("bracket") || kn("hook");
    set_all(
        &mut o,
        vec![
            ("holeMode", sv(if bh { "clear" } else { "tap" })),
            ("screw", sv(if bh { "M4" } else { "M3" })),
            ("hole", nv(3.0)),
            ("depth", nv(0.0)),
            ("stud", nv(0.0)),
            ("studH", nv(4.0)),
            ("flange", nv(0.0)),
            ("flangeT", nv(2.0)),
            ("fillet", nv(0.0)),
            ("length", nv(if kn("hinge") { 60.0 } else { 20.0 })),
            (
                "width",
                nv(if kn("hinge") || kn("hook") {
                    25.0
                } else if kn("bracket") {
                    20.0
                } else if kn("bearing") {
                    12.0
                } else {
                    6.0
                }),
            ),
            (
                "thick",
                nv(if kn("hook") {
                    4.0
                } else if kn("hinge") || kn("bracket") {
                    3.0
                } else {
                    2.0
                }),
            ),
            ("tip", nv(if kn("hook") { 4.0 } else { 2.0 })),
            ("hook", nv(1.5)),
            ("lead", nv(30.0)),
            ("ret", nv(90.0)),
            ("base", nv(4.0)),
            (
                "clearance",
                nv(if kn("hinge") || kn("bearing") {
                    0.3
                } else if kn("knob") {
                    0.1
                } else {
                    0.2
                }),
            ),
            ("allow", nv(0.0)),
            ("catch", false.into()),
            ("knuckles", nv(5.0)),
            ("knuckle", nv(7.0)),
            ("pin", nv(3.0)),
            ("mode", sv("inplace")),
            ("holes", nv(if kn("hook") { 2.0 } else { 0.0 })),
            ("snap", nv(15.0)),
            ("strip", nv(0.6)),
            ("stripW", nv(3.0)),
            ("relief", sv("v")),
            ("fold", nv(180.0)),
            ("nozzle", nv(0.4)),
            ("layer", nv(0.1)),
            ("overhang", nv(45.0)),
            ("grip", sv("round")),
            ("flutes", nv(12.0)),
            ("fluteD", nv(1.0)),
            ("lobes", nv(6.0)),
            ("edge", sv("none")),
            ("edgeS", nv(1.0)),
            ("skirt", nv(0.0)),
            ("skirtH", nv(2.0)),
            ("pointW", nv(1.5)),
            ("pointH", nv(1.0)),
            ("shaft", sv("round")),
            ("bore", nv(if kn("bearing") { 8.0 } else { 6.0 })),
            ("flat", nv(4.5)),
            ("boreDepth", nv(8.0)),
            ("setScrew", sv("none")),
            ("setH", nv(4.0)),
            ("setD", nv(3.0)),
            ("legA", nv(40.0)),
            ("legB", nv(40.0)),
            ("corner", nv(90.0)),
            ("holesA", nv(2.0)),
            ("holesB", nv(2.0)),
            ("rows", nv(1.0)),
            ("holeShape", sv("plain")),
            ("slot", nv(8.0)),
            ("first", nv(10.0)),
            ("pitch", nv(0.0)),
            ("gusset", sv("none")),
            ("gussetT", nv(3.0)),
            ("gussetSize", nv(0.6)),
            ("plateH", nv(60.0)),
            ("radius", nv(3.0)),
            ("armAt", nv(15.0)),
            ("hookShape", sv("j")),
            ("reach", nv(30.0)),
            ("bend", nv(8.0)),
            ("tipH", nv(20.0)),
            ("arm", nv(6.0)),
            ("lip", nv(0.0)),
            ("opening", nv(5.0)),
            ("od", nv(40.0)),
            ("balls", nv(0.0)),
            ("ball", nv(0.0)),
            ("race", sv("closed")),
            ("chamfer", nv(0.5)),
            ("root", nv(10.0)),
            ("teeth", nv(8.0)),
            ("toothH", nv(1.5)),
            ("toothW", nv(0.0)),
            ("entry", nv(0.5)),
            ("piece", sv("both")),
            ("hubOd", nv(20.0)),
            ("hubLen", nv(12.0)),
        ],
    );
    o
}

/// `HARDWARE_DEFAULTS.hardware(kind)`: `{ ...baseDefaults(kind), ...KIND_DEFAULTS[kind] }`. `Err` for the kinds whose own starting
/// values live in another module (pulley, seat pad's partly: its table is here in the JS but its kind is not ported).
pub fn hardware_defaults(kind: &str) -> Result<Value, Unported> {
    let mut o = base_defaults(kind);
    // the starting values the kinds of 0.16 and 0.17 keep in modules of their own
    let own: Value = match kind {
        "plainbearing" => crate::plainbearing::plain_defaults(),
        "tray" => crate::tray::tray_defaults(),
        "slotback" => crate::slotback::slotback_defaults(),
        "wallpeg" => crate::slotback::wallpeg_defaults(),
        "slotpeg" => crate::slotpeg::slotpeg_defaults(),
        "drawerbox" => crate::drawerbox::drawer_defaults(),
        "adapter" => crate::adapter::adapter_defaults(),
        "pulley" => {
            let mut v = crate::pulley::pulley_defaults();
            jv::set(&mut v, "op", sv("new"));
            v
        }
        "nfcpocket" => crate::nfc_pocket::nfc_defaults(),
        "spring" => crate::spring::spring_defaults(),
        "cablechannel" => jv::obj(vec![
            ("op", sv("new")),
            ("width", nv(20.0)),
            ("height", nv(15.0)),
            ("wall", nv(2.0)),
            ("baseT", nv(2.4)),
            ("baseStyle", sv("screw")),
            ("hole", nv(3.4)),
            ("thick", nv(1.2)),
            ("skirtH", nv(6.0)),
            ("hook", nv(0.6)),
            ("clearance", nv(0.2)),
            ("length", nv(40.0)),
            ("gap", nv(4.0)),
        ]),
        "cablechain" => jv::obj(vec![
            ("op", sv("new")),
            ("width", nv(15.0)),
            ("height", nv(10.0)),
            ("wall", nv(1.6)),
            ("pitch", nv(0.0)),
            ("bend", nv(40.0)),
            ("pin", nv(4.0)),
            ("clearance", nv(0.3)),
            ("layer", nv(0.1)),
        ]),
        "seatpad" => jv::obj(vec![
            ("shape", sv("round")),
            ("size", nv(12.0)),
            ("length", nv(16.0)),
            ("width", nv(12.0)),
            ("height", nv(3.0)),
            ("holeMode", sv("none")),
            ("hole", nv(3.2)),
            ("depth", nv(0.0)),
            ("fillet", nv(0.0)),
            ("wall", nv(1.2)),
        ]),
        k => crate::fanplate::fanplate_defaults(k).or_else(|| crate::wallmount::wallmount_defaults(k)).unwrap_or(Value::Null),
    };
    let own_pairs: Vec<(&str, Value)> =
        own.as_object().map(|m| m.iter().map(|(k, x)| (k.as_str(), x.clone())).collect()).unwrap_or_default();
    set_all(&mut o, own_pairs);
    let over: Vec<(&str, Value)> = match kind {
        "clamp" => vec![("wall", nv(3.0)), ("width", nv(15.0)), ("gap", nv(2.0)), ("screw", sv("M4")), ("clearance", nv(0.2))],
        "handle" => vec![("width", nv(80.0)), ("wall", nv(1.2)), ("clearance", nv(0.3)), ("pin", nv(3.0))],
        "cableclip" => vec![("wall", nv(1.6)), ("width", nv(8.0)), ("gap", nv(1.0)), ("hole", nv(3.4))],
        "magnetpocket" => vec![("op", sv("cut")), ("clearance", nv(0.1)), ("wall", nv(1.2))],
        "honeypanel" => vec![("op", sv("new")), ("length", nv(120.0)), ("width", nv(80.0)), ("thick", nv(6.0))],
        "openbox" => {
            vec![("op", sv("new")), ("length", nv(80.0)), ("width", nv(60.0)), ("height", nv(40.0)), ("wall", nv(2.0)), ("radius", nv(3.0))]
        }
        "standoff" => {
            vec![("ribs", nv(0.0)), ("ribT", nv(1.2)), ("ribH", nv(0.0)), ("ribL", nv(4.0)), ("ribAngle", nv(0.0)), ("ribDraft", nv(0.0))]
        }
        _ => Vec::new(),
    };
    set_all(&mut o, over);
    Ok(o)
}

// ---------------------------------------------------------------- standoff
/// `holeDiameter(f)`: the table's clearance or tap drill for the screw, or the typed one; 0 for none.
pub fn hole_diameter(f: &Value) -> f64 {
    let mode = jv::s(f, "holeMode");
    if mode == "none" {
        return 0.0;
    }
    if mode == "typed" {
        return n(f, "hole");
    }
    match screw_of(f, "screw") {
        Some(s) => {
            if mode == "clear" {
                s.clear
            } else {
                s.tap
            }
        }
        None => f64::NAN,
    }
}

/// `ribHeight(f)`.
pub fn rib_height(f: &Value) -> f64 {
    if n(f, "ribH") > 0.0 { n(f, "ribH") } else { n(f, "height") * 2.0 / 3.0 }
}
/// `ribTopT(f)`: the thickness of a rib at its top (`ribDraft` absent or 0 = straight).
pub fn rib_top_t(f: &Value) -> f64 {
    let d = if jv::truthy(f.get("ribDraft")) { n(f, "ribDraft") } else { 0.0 };
    n(f, "ribT") - 2.0 * rib_height(f) * js::tan(d * std::f64::consts::PI / 180.0)
}

fn standoff_rib_problem(f: &Value, circ: f64) -> Option<Problem> {
    match f.get("ribs") {
        None => return None,
        Some(v) if jv::as_num(Some(v)) == Some(0.0) => return None,
        Some(_) => {}
    }
    let rn = n(f, "ribs");
    if !RIB_COUNTS.contains(&rn) {
        return p("hardware.err.rib_count");
    }
    if !(pos(n(f, "ribT")) && nn(n(f, "ribH")) && pos(n(f, "ribL")) && n(f, "ribAngle").is_finite()) {
        return p("hardware.err.positive");
    }
    let (wall, height) = (n(f, "wall"), n(f, "height"));
    if n(f, "ribT") > wall + 1e-9 {
        return pv("hardware.err.rib_thick", vec![("max", r6(wall)), ("wall", r6(wall))]);
    }
    let h = rib_height(f);
    if h > height + 1e-9 {
        return pv("hardware.err.rib_high", vec![("max", r6(height))]);
    }
    if !(rib_top_t(f) > 1e-6) {
        return pv(
            "hardware.err.rib_draft",
            vec![("draft", r6(n(f, "ribDraft"))), ("max", r6(js::atan(n(f, "ribT") / (2.0 * h)) * 180.0 / std::f64::consts::PI))],
        );
    }
    if n(f, "flange") > 0.0 && circ / 2.0 + n(f, "ribL") > n(f, "flange") / 2.0 + 1e-9 {
        return pv("hardware.err.rib_long", vec![("max", r6(js::max(0.0, n(f, "flange") / 2.0 - circ / 2.0)))]);
    }
    if n(f, "ribT") > circ * std::f64::consts::PI / rn * 0.9 {
        return p("hardware.err.rib_crowd");
    }
    None
}

fn standoff_problem(f: &Value) -> Option<Problem> {
    if !is_in(f, "shape", &HARDWARE_SHAPES) || !is_in(f, "holeMode", &HARDWARE_HOLES) {
        return p("hardware.err.kind");
    }
    let g = |k: &str| n(f, k);
    if !(pos(g("size"))
        && pos(g("height"))
        && nn(g("depth"))
        && nn(g("stud"))
        && nn(g("flange"))
        && nn(g("fillet"))
        && pos(g("studH"))
        && pos(g("flangeT")))
    {
        return p("hardware.err.positive");
    }
    let hd = hole_diameter(f);
    let mode = jv::s(f, "holeMode");
    if mode != "none" && !pos(hd) {
        return p("hardware.err.positive");
    }
    let size = g("size");
    let circ = if jv::s(f, "shape") == "hex" { size * 2.0 / js::sqrt(3.0) } else { size };
    if mode != "none" {
        let room = size - 2.0 * g("wall");
        if hd > room + 1e-9 {
            return pv("hardware.err.hole_wide", vec![("hole", r6(hd)), ("max", r6(js::max(room, 0.0))), ("wall", r6(g("wall")))]);
        }
        if g("depth") > g("height") + 1e-9 {
            return pv("hardware.err.hole_deep", vec![("max", r6(g("height")))]);
        }
    }
    if g("stud") > 0.0 && g("stud") > size - 2.0 * g("wall") + 1e-9 {
        return pv("hardware.err.stud_wide", vec![("max", r6(js::max(size - 2.0 * g("wall"), 0.0)))]);
    }
    if g("flange") > 0.0 {
        if g("flange") <= circ + 1e-9 {
            return pv("hardware.err.flange_small", vec![("min", r6(circ))]);
        }
        if g("flangeT") > g("height") + 1e-9 {
            return pv("hardware.err.flange_thick", vec![("max", r6(g("height")))]);
        }
    }
    if let Some(rp) = standoff_rib_problem(f, circ) {
        return Some(rp);
    }
    if g("fillet") > 0.0 {
        if jv::s(f, "shape") != "round" {
            return p("hardware.err.fillet_round");
        }
        if !(g("flange") > 0.0) {
            return p("hardware.err.fillet_flange");
        }
        if g("fillet") > (g("flange") - size) / 2.0 + 1e-9 {
            return pv("hardware.err.fillet_wide", vec![("max", r6((g("flange") - size) / 2.0))]);
        }
        if g("fillet") > g("height") - g("flangeT") + 1e-9 {
            return pv("hardware.err.fillet_high", vec![("max", r6(g("height") - g("flangeT")))]);
        }
    }
    None
}

/// `standoffFacts(f)`: the closed-form volume of the standoff (mm³).
pub fn standoff_facts(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let hex = jv::s(f, "shape") == "hex";
    let g = |k: &str| n(f, k);
    let body_a = if hex { js::sqrt(3.0) / 2.0 * g("size") * g("size") } else { pi / 4.0 * g("size") * g("size") };
    let mut v = body_a * g("height");
    if g("flange") > 0.0 {
        v += (pi / 4.0 * g("flange") * g("flange") - body_a) * g("flangeT");
    }
    if g("stud") > 0.0 {
        v += pi / 4.0 * g("stud") * g("stud") * g("studH");
    }
    if g("fillet") > 0.0 && !hex && g("flange") > 0.0 {
        let r = g("fillet");
        let a = r * r * (1.0 - pi / 4.0);
        let cx = (r * r * r / 2.0 - pi * r * r / 4.0 * (r - 4.0 * r / (3.0 * pi))) / a;
        v += 2.0 * pi * (g("size") / 2.0 + cx) * a;
    }
    let hd = hole_diameter(f);
    let depth = if g("depth") > 0.0 { js::min(g("depth"), g("height")) } else { g("height") };
    if hd > 0.0 {
        v -= pi / 4.0 * hd * hd * depth;
    }
    jv::obj(vec![
        ("volume", nv(v)),
        ("ribsLeftOut", (g("ribs") > 0.0).into()),
        ("hole", nv(hd)),
        ("across", nv(g("size"))),
        ("circum", nv(if hex { g("size") * 2.0 / js::sqrt(3.0) } else { g("size") })),
        ("height", nv(g("height") + if g("stud") > 0.0 { g("studH") } else { 0.0 })),
    ])
}

// ---------------------------------------------------------------- clip
/// `clipGeometry(f)` with the hook depth given (`hookMax` tries others). { xp, x0, peak, s } and the top face's slope.
#[derive(Clone, Copy, Debug)]
pub struct ClipGeom {
    pub xp: f64,
    pub x0: f64,
    pub peak: f64,
    pub s: f64,
    pub root: f64,
}
impl ClipGeom {
    /// `zTop(x)`.
    pub fn z_top(&self, x: f64) -> f64 {
        self.root + self.s * x
    }
    pub fn to_json(&self) -> Value {
        jv::obj(vec![("xp", nv(self.xp)), ("x0", nv(self.x0)), ("peak", nv(self.peak)), ("s", nv(self.s))])
    }
}
fn clip_geom_with(f: &Value, hook: f64) -> ClipGeom {
    let (lg, tr, tt, y) = (n(f, "length"), n(f, "thick"), n(f, "tip"), hook);
    let s = (tt - tr) / lg;
    let xp = lg - y / js::tan(n(f, "lead") * std::f64::consts::PI / 180.0);
    let x0 = if n(f, "ret") >= 89.999 {
        xp
    } else {
        let k = js::tan(n(f, "ret") * std::f64::consts::PI / 180.0);
        (tt + y - k * xp - tr) / (s - k)
    };
    ClipGeom { xp, x0, peak: tt + y, s, root: tr }
}
/// `clipGeometry(f)`.
pub fn clip_geometry(f: &Value) -> ClipGeom {
    clip_geom_with(f, n(f, "hook"))
}
/// `hookMax(f)`: the longest hook depth that still fits the beam.
fn hook_max(f: &Value) -> f64 {
    let (mut lo, mut hi) = (0.0, n(f, "length") * 4.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if clip_geom_with(f, mid).x0 >= 0.05 * n(f, "length") {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}
/// `taperFactor(q)`.
pub fn taper_factor(q: f64) -> f64 {
    if !(q > 0.0) {
        return f64::INFINITY;
    }
    let a = 1.0 - q;
    if a < 0.05 {
        let nn_ = 2000usize;
        let h = 1.0 / 2000.0;
        let mut s = 0.0;
        let g = |u: f64| js::pow(1.0 - u, 2.0) / js::pow(1.0 - a * u, 3.0);
        for i in 0..=nn_ {
            let w = if i == 0 || i == nn_ {
                1.0
            } else if i % 2 == 1 {
                4.0
            } else {
                2.0
            };
            s += g(js::f(i) * h) * w;
        }
        return 3.0 * s * h / 3.0;
    }
    3.0 * (2.0 * q - q * q / 2.0 - js::ln(q) - 1.5) / js::pow(a, 3.0)
}
/// `clipFacts(f)`.
pub fn clip_facts(f: &Value) -> Value {
    let g = clip_geometry(f);
    let ff = taper_factor(n(f, "tip") / n(f, "thick"));
    let strain = 100.0 * 1.5 * n(f, "thick") * n(f, "hook") / (n(f, "length") * n(f, "length") * ff);
    let span = n(f, "length") - g.x0;
    let over = n(f, "allow") > 0.0 && strain > n(f, "allow");
    jv::obj(vec![
        ("strain", nv(strain)),
        ("deflection", nv(n(f, "hook"))),
        ("factor", nv(ff)),
        ("over", over.into()),
        ("slot", pt(span + 2.0 * n(f, "clearance"), n(f, "width") + 2.0 * n(f, "clearance"))),
        ("hookSpan", nv(span)),
        ("peakX", nv(g.xp)),
        ("x0", nv(g.x0)),
    ])
}
fn clip_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(pos(g("length"))
        && pos(g("width"))
        && pos(g("thick"))
        && pos(g("tip"))
        && pos(g("hook"))
        && nn(g("base"))
        && nn(g("fillet"))
        && nn(g("clearance"))
        && g("allow").is_finite()
        && g("allow") >= 0.0)
    {
        return p("hardware.err.positive");
    }
    if !(g("lead").is_finite() && g("lead") >= 5.0 && g("lead") <= 85.0 && g("ret").is_finite() && g("ret") >= 20.0 && g("ret") <= 90.0) {
        return p("hardware.err.angles");
    }
    if g("tip") > g("thick") + 1e-9 {
        return p("hardware.err.tip");
    }
    let gm = clip_geometry(f);
    if gm.x0 < 0.05 * g("length") - 1e-9 {
        return pv("hardware.err.hook_long", vec![("max", r6(js::max(0.0, hook_max(f))))]);
    }
    if g("fillet") > 0.0 {
        if !(g("base") > 0.0) {
            return p("hardware.err.fillet_block");
        }
        if g("fillet") > g("thick") + 1e-9 {
            return pv("hardware.err.fillet_big", vec![("max", r6(g("thick")))]);
        }
        if g("fillet") > gm.x0 - 1e-9 {
            return pv("hardware.err.hook_long", vec![("max", r6(js::max(0.0, hook_max(f))))]);
        }
    }
    if truthy_f(f, "catch") && !(g("clearance") >= 0.0) {
        return p("hardware.err.positive");
    }
    None
}

// ---------------------------------------------------------------- hinge
/// `hingeFacts(f)`.
pub fn hinge_facts(f: &Value) -> Value {
    let kw = (n(f, "length") - (n(f, "knuckles") - 1.0) * n(f, "clearance")) / n(f, "knuckles");
    jv::obj(vec![
        ("knuckleWidth", nv(kw)),
        ("barrel", nv(n(f, "knuckle") / 2.0)),
        ("bore", nv(n(f, "pin") + 2.0 * n(f, "clearance"))),
        ("pin", nv(n(f, "pin"))),
        ("wallAround", nv((n(f, "knuckle") - n(f, "pin")) / 2.0 - n(f, "clearance"))),
        ("shells", nv(if jv::s(f, "mode") == "separate" { 3.0 } else { 2.0 })),
    ])
}
fn living_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(pos(g("length")) && pos(g("width")) && pos(g("thick")) && pos(g("strip")) && pos(g("stripW")) && pos(g("fold"))) {
        return p("hardware.err.positive");
    }
    if !is_in(f, "relief", &HINGE_RELIEFS) {
        return p("hardware.err.kind");
    }
    if !(g("fold") >= 1.0 && g("fold") <= 360.0) {
        return p("hardware.err.fold");
    }
    if g("strip") >= g("thick") - 1e-9 {
        return pv("hardware.err.strip_thick", vec![("max", r6(g("thick")))]);
    }
    if g("holes") > 0.0 {
        return p("hardware.err.living_holes");
    }
    if jv::s(f, "relief") != "flat" && g("width") <= g("thick") - g("strip") + 1e-9 {
        return p("hardware.err.leaf_narrow");
    }
    None
}
/// `livingFacts(f)`: the living hinge's sizes.
pub fn living_facts(f: &Value) -> Value {
    let th = n(f, "fold") * std::f64::consts::PI / 180.0;
    let radius = n(f, "stripW") / th;
    let strain = 100.0 * n(f, "strip") / (2.0 * radius);
    jv::obj(vec![
        ("radius", nv(radius)),
        ("strain", nv(strain)),
        ("over", (n(f, "allow") > 0.0 && strain > n(f, "allow")).into()),
        ("fold", nv(n(f, "fold"))),
    ])
}
/// `clickonFacts(f)`: the click-on clip's sizes.
pub fn clickon_facts(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let r = n(f, "knuckle") / 2.0;
    let rb = n(f, "pin") / 2.0 + n(f, "clearance");
    let rm = (r + rb) / 2.0;
    let opening = n(f, "pin") * (1.0 - n(f, "snap") / 100.0);
    let lip = js::asin(js::min(1.0, opening / 2.0 / rm));
    let arm = rm * (pi / 2.0 - lip);
    let tt = r - rb;
    let defl = (n(f, "pin") - opening) / 2.0;
    let strain = 100.0 * 1.5 * tt * defl / (arm * arm);
    jv::obj(vec![
        ("opening", nv(opening)),
        ("narrower", nv(n(f, "pin") - opening)),
        ("deflection", nv(defl)),
        ("arm", nv(arm)),
        ("armThick", nv(tt)),
        ("strain", nv(strain)),
        ("over", (n(f, "allow") > 0.0 && strain > n(f, "allow")).into()),
        ("bore", nv(2.0 * rb)),
    ])
}
/// `hingeCheck(f, { least })`: the print check, a list of `{ code, at, size?, min?, what?, angle? }`.
pub fn hinge_check(f: &Value, least: Option<f64>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let g = |k: &str| n(f, k);
    let lines = 2.0 * g("nozzle");
    let gap_min = match least {
        Some(l) if l.is_finite() && l > 0.0 => l,
        _ => 2.0 * g("layer"),
    };
    let mode = jv::s(f, "mode");
    let r = g("knuckle") / 2.0;
    let zc = r;
    let tri = |a: f64, b: f64, c: f64| jv::nums(&[a, b, c]);
    if mode == "living" {
        if g("strip") < lines - 1e-9 {
            out.push(jv::obj(vec![
                ("code", sv("thin")),
                ("at", tri(g("length") / 2.0, 0.0, g("strip"))),
                ("size", nv(g("strip"))),
                ("min", nv(lines)),
                ("what", sv("strip")),
            ]));
        }
        return out;
    }
    let kw = (g("length") - (g("knuckles") - 1.0) * g("clearance")) / g("knuckles");
    let seam = |i: f64| i * (kw + g("clearance")) - g("clearance") / 2.0;
    if g("clearance") < gap_min - 1e-9 {
        out.push(jv::obj(vec![("code", sv("gap")), ("at", tri(seam(1.0), 0.0, zc)), ("size", nv(g("clearance"))), ("min", nv(gap_min))]));
    }
    if g("pin") < lines - 1e-9 {
        out.push(jv::obj(vec![
            ("code", sv("thin")),
            ("at", tri(g("length") / 2.0, 0.0, zc)),
            ("size", nv(g("pin"))),
            ("min", nv(lines)),
            ("what", sv("pin")),
        ]));
    }
    if mode == "clickon" {
        let arm = jv::n(&clickon_facts(f), "armThick");
        if arm < lines - 1e-9 {
            out.push(jv::obj(vec![
                ("code", sv("thin")),
                ("at", tri(kw * 1.5 + g("clearance"), -(r + g("pin") / 2.0 + g("gap")), zc - r)),
                ("size", nv(arm)),
                ("min", nv(lines)),
                ("what", sv("arm")),
            ]));
        }
    }
    if mode == "inplace" && g("clearance") < g("layer") - 1e-9 {
        out.push(jv::obj(vec![
            ("code", sv("touch")),
            ("at", tri(seam(1.0), 0.0, zc)),
            ("size", nv(g("clearance"))),
            ("min", nv(g("layer"))),
        ]));
    }
    let rb = g("pin") / 2.0 + g("clearance");
    let span = 2.0 * rb * js::cos(g("overhang") * std::f64::consts::PI / 180.0);
    if mode != "clickon" && span > 12.0 * g("nozzle") + 1e-9 {
        out.push(jv::obj(vec![
            ("code", sv("steep")),
            ("at", tri(kw / 2.0 + if mode == "separate" { 0.0 } else { kw + g("clearance") }, 0.0, zc + rb)),
            ("size", nv(span)),
            ("min", nv(12.0 * g("nozzle"))),
            ("angle", nv(g("overhang"))),
        ]));
    }
    out
}
fn hinge_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !is_in(f, "mode", &HARDWARE_MODES) {
        return p("hardware.err.kind");
    }
    let mode = jv::s(f, "mode");
    if mode == "living" {
        return living_problem(f);
    }
    if !(pos(g("length")) && pos(g("width")) && pos(g("thick")) && pos(g("knuckle")) && pos(g("pin")) && nn(g("clearance"))) {
        return p("hardware.err.positive");
    }
    if mode == "clickon" && !(g("snap").is_finite() && g("snap") >= 0.0 && g("snap") <= 60.0) {
        return p("hardware.err.snap");
    }
    let kn = g("knuckles");
    if !(is_int(kn) && kn >= 3.0 && kn <= 15.0 && kn % 2.0 == 1.0) {
        return p("hardware.err.knuckles");
    }
    if !(is_int(g("holes")) && g("holes") >= 0.0 && g("holes") <= 12.0) {
        return p("hardware.err.positive");
    }
    if (mode == "inplace" || mode == "clickon") && !(g("clearance") > 0.0) {
        return p("hardware.err.inplace_zero");
    }
    let knw = (g("knuckle") - g("pin")) / 2.0 - g("clearance");
    if knw < g("wall") - 1e-9 {
        return pv("hardware.err.knuckle_thin", vec![("wall", r6(g("wall"))), ("have", r6(js::max(knw, 0.0)))]);
    }
    if g("thick") > g("knuckle") + 1e-9 {
        return pv("hardware.err.leaf_thick", vec![("max", r6(g("knuckle")))]);
    }
    let kw = (g("length") - (kn - 1.0) * g("clearance")) / kn;
    if kw < g("wall") - 1e-9 {
        return pv("hardware.err.knuckle_narrow", vec![("wall", r6(g("wall"))), ("have", r6(js::max(kw, 0.0)))]);
    }
    if g("width") <= g("knuckle") / 2.0 + g("clearance") {
        return p("hardware.err.leaf_narrow");
    }
    if g("holes") > 0.0 {
        let Some(s) = screw_of(f, "screw") else { return p("hardware.err.kind") };
        let dk = 2.0 * s.d;
        let depth = (dk - s.clear) / 2.0;
        if depth > g("thick") - 0.4 + 1e-9 {
            return pv("hardware.err.csk_thin", vec![("min", r6(depth + 0.4))]);
        }
        let room = g("width") - g("knuckle") / 2.0 - g("clearance");
        if dk + 2.0 > room + 1e-9 {
            return p("hardware.err.csk_narrow");
        }
        if g("holes") * (dk + 2.0) > g("length") + 1e-9 {
            return pv("hardware.err.csk_many", vec![("max", (g("length") / (dk + 2.0)).floor())]);
        }
    }
    None
}

// ---------------------------------------------------------------- knob
/// `knobFacts(f)`: the knob's sizes derived from its fields.
pub fn knob_facts(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let g = |k: &str| n(f, k);
    let grip = jv::s(f, "grip");
    let shaft = jv::s(f, "shaft");
    let edge = jv::s(f, "edge");
    let r = g("size") / 2.0;
    let af = g("bore") + 2.0 * g("clearance");
    let bore_r = if shaft == "hex" { af / js::sqrt(3.0) } else { g("bore") / 2.0 + g("clearance") };
    let notch = if grip == "fluted" || grip == "lobed" { g("fluteD") } else { 0.0 };
    let wall = r - bore_r - notch;
    let across = if shaft == "hex" { af } else { g("bore") + 2.0 * g("clearance") };
    let flat_to_far = if shaft == "d" { g("flat") + g("clearance") } else { f64::NAN };
    let set = jv::s(f, "setScrew");
    let sd = if set == "none" {
        0.0
    } else if set == "typed" {
        g("setD")
    } else {
        screw_of(f, "screw").map_or(f64::NAN, |s| s.tap)
    };
    let mut volume = f64::NAN;
    if grip != "fluted" {
        let area = if grip == "lobed" {
            let a = r - g("fluteD") / 2.0;
            let b = g("fluteD") / 2.0;
            pi * (a * a + b * b / 2.0)
        } else {
            pi * r * r
        };
        let mut v = area * g("height");
        if edge != "none" && grip != "lobed" {
            let rr = g("edgeS");
            v -= if edge == "chamfer" {
                2.0 * pi * (r - rr / 3.0) * rr * rr / 2.0
            } else {
                let a = rr * rr * (1.0 - pi / 4.0);
                2.0 * pi * (r - rr + rr * rr * rr / 6.0 / a) * a
            };
        } else if edge != "none" {
            v = f64::NAN;
        }
        if g("skirt") > 0.0 {
            v += pi * (g("skirt") * g("skirt") / 4.0 - r * r) * g("skirtH");
        }
        if grip == "pointer" {
            v += g("pointW") * (r - if edge != "none" { g("edgeS") } else { 0.0 }) * g("pointH");
        }
        let hole = if shaft == "round" {
            pi * bore_r * bore_r
        } else if shaft == "hex" {
            js::sqrt(3.0) / 2.0 * af * af
        } else {
            let rr = bore_r;
            let d = (-g("bore") / 2.0 + g("flat")) - 0.0;
            pi * rr * rr - (rr * rr * js::acos(d / rr) - d * js::sqrt(js::max(rr * rr - d * d, 0.0)))
        };
        v -= hole * g("boreDepth");
        volume = v;
    }
    jv::obj(vec![
        ("volume", nv(volume)),
        ("wall", nv(wall)),
        ("boreR", nv(bore_r)),
        ("across", nv(across)),
        ("flatToFar", nv(flat_to_far)),
        ("setScrewD", nv(sd)),
        ("flutePitch", nv(if grip == "fluted" { pi * g("size") / g("flutes") } else { f64::NAN })),
    ])
}
fn knob_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(is_in(f, "grip", &KNOB_GRIPS)
        && is_in(f, "edge", &KNOB_EDGES)
        && is_in(f, "shaft", &KNOB_SHAFTS)
        && is_in(f, "setScrew", &KNOB_SCREWS))
    {
        return p("hardware.err.kind");
    }
    if !(pos(g("size"))
        && pos(g("height"))
        && pos(g("bore"))
        && pos(g("boreDepth"))
        && nn(g("clearance"))
        && nn(g("skirt"))
        && pos(g("fluteD"))
        && pos(g("edgeS"))
        && pos(g("skirtH"))
        && pos(g("pointW"))
        && pos(g("pointH"))
        && pos(g("flat"))
        && pos(g("setH"))
        && pos(g("setD")))
    {
        return p("hardware.err.positive");
    }
    let grip = jv::s(f, "grip");
    if grip == "fluted" && !(is_int(g("flutes")) && g("flutes") >= 6.0 && g("flutes") <= 60.0) {
        return p("hardware.err.knob_flutes");
    }
    if grip == "lobed" && !(is_int(g("lobes")) && g("lobes") >= 3.0 && g("lobes") <= 8.0) {
        return p("hardware.err.knob_lobes");
    }
    let r = g("size") / 2.0;
    if grip == "fluted" {
        let c = 0.4 * std::f64::consts::PI * g("size") / g("flutes");
        if g("fluteD") > c + 1e-9 {
            return pv("hardware.err.knob_flute_deep", vec![("max", r6(c))]);
        }
    }
    if grip == "lobed" && g("fluteD") > r / 2.0 + 1e-9 {
        return pv("hardware.err.knob_flute_deep", vec![("max", r6(r / 2.0))]);
    }
    if jv::s(f, "edge") != "none" && (g("edgeS") > g("height") / 2.0 + 1e-9 || g("edgeS") > r / 2.0 + 1e-9) {
        return pv("hardware.err.knob_edge", vec![("max", r6(js::min(g("height") / 2.0, r / 2.0)))]);
    }
    if g("skirt") > 0.0 {
        if g("skirt") <= g("size") + 1e-9 {
            return pv("hardware.err.knob_skirt", vec![("min", r6(g("size")))]);
        }
        if g("skirtH") >= g("height") - 1e-9 {
            return pv("hardware.err.knob_skirt_high", vec![("max", r6(g("height")))]);
        }
    }
    if grip == "pointer" && g("pointW") >= r + 1e-9 {
        return pv("hardware.err.knob_point", vec![("max", r6(r))]);
    }
    if jv::s(f, "shaft") == "d" && !(g("flat") < g("bore") - 1e-9 && g("flat") >= g("bore") / 2.0 - 1e-9) {
        return pv("hardware.err.knob_flat", vec![("min", r6(g("bore") / 2.0)), ("max", r6(g("bore")))]);
    }
    let k = knob_facts(f);
    let kw = jv::n(&k, "wall");
    if kw < g("wall") - 1e-9 {
        return pv("hardware.err.knob_wall", vec![("have", r6(js::max(kw, 0.0))), ("wall", r6(g("wall")))]);
    }
    if g("boreDepth") > g("height") - g("wall") + 1e-9 {
        return pv("hardware.err.knob_bore_deep", vec![("max", r6(js::max(g("height") - g("wall"), 0.0)))]);
    }
    if jv::s(f, "setScrew") != "none" {
        if screw_of(f, "screw").is_none() && jv::s(f, "setScrew") == "tap" {
            return p("hardware.err.kind");
        }
        let sd = jv::n(&k, "setScrewD");
        if !(sd > 0.0) {
            return p("hardware.err.positive");
        }
        if g("setH") + sd / 2.0 > g("boreDepth") + 1e-9 {
            return pv("hardware.err.knob_set_high", vec![("max", r6(js::max(g("boreDepth") - sd / 2.0, 0.0)))]);
        }
        if g("setH") - sd / 2.0 < -1e-9 {
            return pv("hardware.err.knob_set_low", vec![("min", r6(sd / 2.0))]);
        }
    }
    None
}

// ---------------------------------------------------------------- bracket
/// `bracketHole(f)`: hd, dk, depth, slot travel, long (end to end along the leg).
#[derive(Clone, Copy, Debug)]
pub struct BracketHole {
    pub hd: f64,
    pub dk: f64,
    pub depth: f64,
    pub slot: f64,
    pub long: f64,
}
impl BracketHole {
    pub fn to_json(&self) -> Value {
        jv::obj(vec![("hd", nv(self.hd)), ("dk", nv(self.dk)), ("depth", nv(self.depth)), ("slot", nv(self.slot)), ("long", nv(self.long))])
    }
}
pub fn bracket_hole(f: &Value) -> BracketHole {
    let s = screw_of(f, "screw");
    let typed = jv::s(f, "holeMode") == "typed";
    let hd = if typed { n(f, "hole") } else { s.map_or(f64::NAN, |s| s.clear) };
    let nom = if typed { n(f, "hole") } else { s.map_or(f64::NAN, |s| s.d) };
    let csk = jv::s(f, "holeShape") == "countersunk";
    let dk = if csk { 2.0 * nom } else { hd };
    let slot = if jv::s(f, "holeShape") == "slot" { n(f, "slot") } else { 0.0 };
    BracketHole { hd, dk, depth: if csk { (dk - hd) / 2.0 } else { 0.0 }, slot, long: slot + dk }
}
/// `bracketGeometry(f)`.
#[derive(Clone, Debug)]
pub struct BracketGeom {
    pub e: f64,
    pub tn: f64,
    pub len_a: f64,
    pub len_b: f64,
    pub k: f64,
    pub hole: BracketHole,
    pub a: Vec<f64>,
    pub b: Vec<f64>,
}
impl BracketGeom {
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("e", nv(self.e)),
            ("tn", nv(self.tn)),
            ("lenA", nv(self.len_a)),
            ("lenB", nv(self.len_b)),
            ("k", nv(self.k)),
            ("hole", self.hole.to_json()),
            ("A", jv::nums(&self.a)),
            ("B", jv::nums(&self.b)),
        ])
    }
}
pub fn bracket_geometry(f: &Value) -> BracketGeom {
    let tn = js::tan(rad(n(f, "corner")) / 2.0);
    let e = n(f, "thick") / tn;
    let h = bracket_hole(f);
    let len_a = n(f, "legA") - e;
    let len_b = n(f, "legB") - e;
    let centres = |nh: f64, len: f64| -> Vec<f64> {
        if !(nh > 0.0) {
            return Vec::new();
        }
        let mut pch = n(f, "pitch");
        if !(pch > 0.0) {
            pch = if nh > 1.0 { (len - h.hd - h.long / 2.0 - n(f, "first")) / (nh - 1.0) } else { 0.0 };
        }
        (0..count_of(nh)).map(|i| n(f, "first") + js::f(i) * pch).collect()
    };
    BracketGeom {
        e,
        tn,
        len_a,
        len_b,
        k: if n(f, "fillet") > 0.0 { n(f, "fillet") / tn } else { 0.0 },
        hole: h,
        a: centres(n(f, "holesA"), len_a),
        b: centres(n(f, "holesB"), len_b),
    }
}
/// `bracketRows(f)`.
pub fn bracket_rows(f: &Value) -> Vec<f64> {
    if n(f, "rows") == 2.0 { vec![n(f, "width") / 4.0, 3.0 * n(f, "width") / 4.0] } else { vec![n(f, "width") / 2.0] }
}
/// `bracketGussetZ(f)`.
pub fn bracket_gusset_z(f: &Value) -> Vec<[f64; 2]> {
    let (w, gt) = (n(f, "width"), n(f, "gussetT"));
    match jv::s(f, "gusset") {
        "middle" => vec![[w / 2.0 - gt / 2.0, w / 2.0 + gt / 2.0]],
        "edges" => vec![[0.0, gt], [w - gt, w]],
        _ => Vec::new(),
    }
}
fn bracket_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(is_in(f, "holeMode", &BRACKET_MODES) && is_in(f, "holeShape", &BRACKET_SHAPES) && is_in(f, "gusset", &BRACKET_GUSSETS)) {
        return p("hardware.err.bracket_choice");
    }
    if !(pos(g("legA"))
        && pos(g("legB"))
        && pos(g("width"))
        && pos(g("thick"))
        && nn(g("fillet"))
        && nn(g("first"))
        && nn(g("pitch"))
        && pos(g("gussetT"))
        && pos(g("slot"))
        && pos(g("hole")))
    {
        return p("hardware.err.positive");
    }
    if !(g("corner").is_finite() && g("corner") >= 45.0 && g("corner") <= 135.0) {
        return p("hardware.err.bracket_corner");
    }
    if !(is_int(g("holesA")) && is_int(g("holesB")) && g("holesA") >= 0.0 && g("holesB") >= 0.0 && g("holesA") <= 6.0 && g("holesB") <= 6.0)
        || !(g("rows") == 1.0 || g("rows") == 2.0)
    {
        return p("hardware.err.bracket_count");
    }
    if !(g("gussetSize").is_finite() && g("gussetSize") >= 0.2 && g("gussetSize") <= 1.0) {
        return p("hardware.err.bracket_gsize");
    }
    let gm = bracket_geometry(f);
    let min_leg = js::min(gm.len_a, gm.len_b);
    if !(min_leg > 1e-9) {
        return pv("hardware.err.bracket_leg", vec![("min", r6(gm.e))]);
    }
    if g("fillet") > 0.0 && g("fillet") > min_leg * gm.tn + 1e-9 {
        return pv("hardware.err.bracket_fillet", vec![("max", r6(min_leg * gm.tn))]);
    }
    let h = gm.hole;
    let n_holes = g("holesA") + g("holesB");
    if n_holes > 0.0 {
        if !(h.hd > 0.0) {
            return p("hardware.err.kind");
        }
        if h.depth > g("thick") - 0.4 + 1e-9 {
            return pv("hardware.err.csk_thin", vec![("min", r6(h.depth + 0.4))]);
        }
        let room = g("width") / g("rows") - 2.0 * g("wall");
        if h.dk > room + 1e-9 {
            return pv(
                "hardware.err.bracket_hole_wide",
                vec![("hole", r6(h.dk)), ("max", r6(js::max(room, 0.0))), ("wall", r6(g("wall")))],
            );
        }
    }
    let legs: [(&str, f64, &Vec<f64>, f64); 2] = [("A", g("holesA"), &gm.a, gm.len_a), ("B", g("holesB"), &gm.b, gm.len_b)];
    for (name, cnt, cs, len) in legs.iter() {
        for i in 0..count_of(*cnt) {
            let c = cs.get(i).copied().unwrap_or(f64::NAN);
            let leg = Value::String((*name).to_string());
            if c - h.long / 2.0 < gm.k - 1e-9 {
                return pw(
                    "hardware.err.bracket_hole_corner",
                    vec![],
                    vec![("leg", leg), ("n", nv(js::f(i) + 1.0)), ("min", nv(r6(gm.k + h.long / 2.0)))],
                );
            }
            if c + h.long / 2.0 > *len + 1e-9 {
                return pw(
                    "hardware.err.bracket_hole_off",
                    vec![],
                    vec![("leg", leg), ("n", nv(js::f(i) + 1.0)), ("max", nv(r6(*len - h.long / 2.0)))],
                );
            }
            if i > 0 && c - cs.get(i - 1).copied().unwrap_or(f64::NAN) < h.long + 1e-3 {
                return pw(
                    "hardware.err.bracket_hole_overlap",
                    vec![],
                    vec![("leg", leg), ("n", nv(js::f(i) + 1.0)), ("min", nv(r6(h.long)))],
                );
            }
        }
    }
    if jv::s(f, "gusset") != "none" {
        let zr = bracket_gusset_z(f);
        let bad = if jv::s(f, "gusset") == "middle" { g("gussetT") >= g("width") - 1e-9 } else { 2.0 * g("gussetT") >= g("width") - 1e-9 };
        if bad {
            let mx = if jv::s(f, "gusset") == "middle" { g("width") } else { g("width") / 2.0 };
            return pv("hardware.err.bracket_gusset_thick", vec![("max", r6(mx))]);
        }
        let s = g("gussetSize") * min_leg;
        let rows = bracket_rows(f);
        for (name, cnt, cs, _) in legs.iter() {
            let cn = count_of(*cnt);
            for i in 0..cn {
                let c = cs.get(i).copied().unwrap_or(f64::NAN);
                if c - h.long / 2.0 >= s - 1e-9 {
                    continue;
                }
                for (r, row) in rows.iter().enumerate() {
                    let (lo, hi) = (row - h.dk / 2.0, row + h.dk / 2.0);
                    if zr.iter().any(|z| lo < z[1] - 1e-9 && hi > z[0] + 1e-9) {
                        return pw(
                            "hardware.err.bracket_gusset_hole",
                            vec![],
                            vec![("leg", Value::String((*name).to_string())), ("n", nv(js::f(r * cn + i + 1)))],
                        );
                    }
                }
            }
        }
    }
    None
}
/// `bracketFacts(f)`: the bracket's read-out and closed-form volume.
pub fn bracket_facts(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let gm = bracket_geometry(f);
    let h = gm.hole;
    let th = rad(n(f, "corner"));
    let t = n(f, "thick");
    let rows = if n(f, "rows") == 2.0 { 2 } else { 1 };
    let mut holes: Vec<Value> = Vec::new();
    for (name, cs) in [("A", &gm.a), ("B", &gm.b)] {
        for r in 0..rows {
            for (i, c) in cs.iter().enumerate() {
                holes.push(jv::obj(vec![
                    ("leg", sv(name)),
                    ("n", nv(js::f(r * cs.len() + i + 1))),
                    ("at", nv(*c)),
                    ("fromCorner", nv(c + gm.e)),
                ]));
            }
        }
    }
    let d = [js::cos(th), js::sin(th)];
    let nin = [js::sin(th), -js::cos(th)];
    let (la, lb) = (n(f, "legA"), n(f, "legB"));
    let pts = [[0.0, 0.0], [la, 0.0], [la, t], [gm.e, t], [lb * d[0] + t * nin[0], lb * d[1] + t * nin[1]], [lb * d[0], lb * d[1]]];
    let mut area = 0.0;
    for (i, a) in pts.iter().enumerate() {
        let q = pts.get((i + 1) % pts.len()).copied().unwrap_or(*a);
        area += a[0] * q[1] - q[0] * a[1];
    }
    area = area.abs() / 2.0;
    if n(f, "fillet") > 0.0 {
        area += n(f, "fillet") * n(f, "fillet") * (1.0 / gm.tn - (pi - th) / 2.0);
    }
    let mut v = area * n(f, "width");
    let s = n(f, "gussetSize") * js::min(gm.len_a, gm.len_b);
    let gus = jv::s(f, "gusset");
    if gus != "none" {
        v += (if n(f, "fillet") > 0.0 { f64::NAN } else { 0.5 * s * s * js::sin(th) })
            * n(f, "gussetT")
            * if gus == "edges" { 2.0 } else { 1.0 };
    }
    let n_h = (n(f, "holesA") + n(f, "holesB")) * if rows == 2 { 2.0 } else { 1.0 };
    if n_h > 0.0 && h.hd > 0.0 {
        let rr = h.dk / 2.0;
        let r = h.hd / 2.0;
        let hh = h.depth;
        let mut one = pi * r * r * t + h.slot * h.hd * t;
        if hh > 0.0 {
            one += pi * hh / 3.0 * (rr * rr + rr * r + r * r) - pi * r * r * hh + h.slot * hh * (rr - r);
        }
        v -= n_h * one;
    }
    jv::obj(vec![
        ("volume", nv(v)),
        ("holes", Value::Array(holes)),
        ("e", nv(gm.e)),
        ("hole", nv(h.hd)),
        ("slotLong", nv(if h.slot > 0.0 { h.slot + h.hd } else { 0.0 })),
        ("outside", jv::nums(&[la, lb, n(f, "width"), t])),
        ("gussetSize", nv(if gus == "none" { 0.0 } else { s })),
    ])
}

// ---------------------------------------------------------------- hook
/// `hookHole(f)`: always countersunk on the front face.
#[derive(Clone, Copy, Debug)]
pub struct HookHole {
    pub hd: f64,
    pub dk: f64,
    pub depth: f64,
}
pub fn hook_hole(f: &Value) -> HookHole {
    let s = screw_of(f, "screw");
    let typed = jv::s(f, "holeMode") == "typed";
    let hd = if typed { n(f, "hole") } else { s.map_or(f64::NAN, |s| s.clear) };
    let nom = if typed { n(f, "hole") } else { s.map_or(f64::NAN, |s| s.d) };
    let dk = 2.0 * nom;
    HookHole { hd, dk, depth: (dk - hd) / 2.0 }
}
/// One piece of the hook's inside path.
#[derive(Clone, Debug)]
pub struct HookSeg {
    pub arc: bool,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub nrm: [f64; 2],
    pub c: [f64; 2],
    pub a0: f64,
    pub a1: f64,
    pub len: f64,
    pub s0: f64,
    pub stub: bool,
}
/// `hookSegments(f)`: the hook's inside path. `thick_at(s)` is the linear taper.
#[derive(Clone, Debug)]
pub struct HookSegs {
    pub segs: Vec<HookSeg>,
    pub s: f64,
    pub y_t: f64,
    pub cx: f64,
    pub u: bool,
    pub top: f64,
    arm: f64,
    tip: f64,
    r_bend: f64,
}
impl HookSegs {
    /// `thickAt(s)`.
    pub fn thick_at(&self, sv_: f64) -> f64 {
        let q = js::min(1.0, js::max(0.0, sv_ / self.s));
        self.arm + (self.tip - self.arm) * if self.u { 1.0 - (2.0 * q - 1.0).abs() } else { q }
    }
    pub fn to_json(&self) -> Value {
        let segs: Vec<Value> = self
            .segs
            .iter()
            .map(|g| {
                if g.arc {
                    jv::obj(vec![
                        ("kind", sv("arc")),
                        ("c", jv::nums(&g.c)),
                        ("R", nv(self.r_bend)),
                        ("a0", nv(g.a0)),
                        ("a1", nv(g.a1)),
                        ("len", nv(g.len)),
                        ("stub", g.stub.into()),
                        ("s0", nv(g.s0)),
                    ])
                } else {
                    jv::obj(vec![
                        ("kind", sv("line")),
                        ("a", jv::nums(&g.a)),
                        ("b", jv::nums(&g.b)),
                        ("n", jv::nums(&g.nrm)),
                        ("len", nv(g.len)),
                        ("stub", g.stub.into()),
                        ("s0", nv(g.s0)),
                    ])
                }
            })
            .collect();
        jv::obj(vec![
            ("segs", Value::Array(segs)),
            ("S", nv(self.s)),
            ("yT", nv(self.y_t)),
            ("cx", nv(self.cx)),
            ("u", self.u.into()),
            ("top", nv(self.top)),
        ])
    }
}
pub fn hook_segments(f: &Value) -> HookSegs {
    let pi = std::f64::consts::PI;
    let (th, r) = (n(f, "thick"), n(f, "bend"));
    let u = jv::s(f, "hookShape") == "u";
    let y_t = n(f, "armAt") + n(f, "arm");
    let cx = n(f, "reach") - r;
    let x0 = th / 2.0;
    let reach = n(f, "reach");
    let tip_h = n(f, "tipH");
    let mut order: Vec<HookSeg> = Vec::new();
    let push_line = |v: &mut Vec<HookSeg>, a: [f64; 2], b: [f64; 2], nr: [f64; 2], stub: bool| {
        v.push(HookSeg {
            arc: false,
            a,
            b,
            nrm: nr,
            c: [0.0; 2],
            a0: 0.0,
            a1: 0.0,
            len: js::hypot2(b[0] - a[0], b[1] - a[1]),
            s0: f64::NAN,
            stub,
        })
    };
    let push_arc = |v: &mut Vec<HookSeg>, c: [f64; 2], a0: f64, a1: f64| {
        v.push(HookSeg { arc: true, a: [0.0; 2], b: [0.0; 2], nrm: [0.0; 2], c, a0, a1, len: r * (a1 - a0), s0: f64::NAN, stub: false })
    };
    push_line(&mut order, [x0, y_t], [th, y_t], [0.0, -1.0], true);
    push_line(&mut order, [th, y_t], [cx, y_t], [0.0, -1.0], false);
    push_arc(&mut order, [cx, y_t + r], -pi / 2.0, 0.0);
    if u {
        let yb = y_t + r;
        let yt = y_t + tip_h - r;
        let ym = (yb + yt) / 2.0;
        push_line(&mut order, [reach, yb], [reach, ym], [1.0, 0.0], false);
        push_line(&mut order, [reach, ym], [reach, yt], [1.0, 0.0], false);
        push_arc(&mut order, [cx, yt], 0.0, pi / 2.0);
        push_line(&mut order, [cx, y_t + tip_h], [th, y_t + tip_h], [0.0, 1.0], false);
        push_line(&mut order, [th, y_t + tip_h], [x0, y_t + tip_h], [0.0, 1.0], true);
    } else {
        push_line(&mut order, [reach, y_t + r], [reach, y_t + tip_h - n(f, "tip") / 2.0], [1.0, 0.0], false);
    }
    let mut s_total = 0.0;
    for g in order.iter_mut().filter(|g| !g.stub) {
        g.s0 = s_total;
        s_total += g.len;
    }
    if let Some(first) = order.first_mut() {
        first.s0 = -th / 2.0;
    }
    if u {
        if let Some(last) = order.last_mut() {
            last.s0 = s_total;
        }
    }
    HookSegs {
        segs: order,
        s: s_total,
        y_t,
        cx,
        u,
        top: if u { y_t + tip_h + n(f, "arm") } else { y_t + tip_h },
        arm: n(f, "arm"),
        tip: n(f, "tip"),
        r_bend: r,
    }
}
/// `hookPoint(g, d)`: the point at distance d along a segment and the outward unit normal there.
fn hook_point(g: &HookSeg, r: f64, d: f64) -> ([f64; 2], [f64; 2]) {
    if !g.arc {
        let q = if g.len > 0.0 { d / g.len } else { 0.0 };
        ([g.a[0] + (g.b[0] - g.a[0]) * q, g.a[1] + (g.b[1] - g.a[1]) * q], g.nrm)
    } else {
        let a = g.a0 + d / r;
        ([g.c[0] + r * js::cos(a), g.c[1] + r * js::sin(a)], [js::cos(a), js::sin(a)])
    }
}
/// The hook's outline and the lip's bump.
#[derive(Clone, Debug)]
pub struct HookOutline {
    pub pts: Vec<[f64; 2]>,
    pub lip: Option<[[f64; 2]; 4]>,
    pub g: HookSegs,
}
/// `hookOutline(f, nArc)`.
pub fn hook_outline(f: &Value, n_arc: f64) -> HookOutline {
    let pi = std::f64::consts::PI;
    let gs = hook_segments(f);
    let mut ins: Vec<[f64; 2]> = Vec::new();
    let mut out: Vec<[f64; 2]> = Vec::new();
    for g in &gs.segs {
        let nn_ = if g.arc { js::max(2.0, js::round(n_arc * (g.a1 - g.a0) / (pi / 2.0))) } else { 1.0 };
        for i in 0..=count_of(nn_) {
            if i == 0 && !ins.is_empty() {
                continue;
            }
            let (q, nr) = hook_point(g, gs.r_bend, g.len * js::f(i) / nn_);
            let tt = gs.thick_at(g.s0 + g.len * js::f(i) / nn_);
            ins.push(q);
            out.push([q[0] + nr[0] * tt, q[1] + nr[1] * tt]);
        }
    }
    let mut pts: Vec<[f64; 2]>;
    if gs.u {
        out.reverse();
        pts = ins;
        pts.extend(out);
    } else {
        let e = ins.last().copied().unwrap_or([f64::NAN, f64::NAN]);
        let r = n(f, "tip") / 2.0;
        let mut cap: Vec<[f64; 2]> = Vec::new();
        let m = 2.0 * js::max(4.0, js::round(n_arc / 2.0));
        let mut i = 1.0;
        while i < m {
            let a = pi - pi * i / m;
            cap.push([e[0] + r + r * js::cos(a), e[1] + r * js::sin(a)]);
            i += 1.0;
        }
        out.reverse();
        pts = ins;
        pts.extend(cap);
        pts.extend(out);
    }
    let mut a_sum = 0.0;
    for (i, a) in pts.iter().enumerate() {
        let q = pts.get((i + 1) % pts.len()).copied().unwrap_or(*a);
        a_sum += a[0] * q[1] - q[0] * a[1];
    }
    if a_sum < 0.0 {
        pts.reverse();
    }
    let mut lip = None;
    if !gs.u && n(f, "lip") > 0.0 {
        let y_e = gs.y_t + n(f, "tipH") - n(f, "tip") / 2.0;
        let ov = 0.5 * js::min(n(f, "arm"), n(f, "tip"));
        let (rc, l) = (n(f, "reach"), n(f, "lip"));
        lip = Some([[rc + ov, y_e], [rc - l, y_e], [rc, y_e - l], [rc + ov, y_e - l]]);
    }
    HookOutline { pts, lip, g: gs }
}
/// `hookHolePlaces(f)`: the hook's holes above (always) and below (holes = 2) the arm.
pub fn hook_hole_places(f: &Value) -> (HookHole, f64, Vec<(f64, &'static str, f64)>) {
    let h = hook_hole(f);
    let m = h.dk / 2.0 + n(f, "wall");
    let mut list = vec![(1.0, "above", n(f, "plateH") - m)];
    if n(f, "holes") == 2.0 {
        list.push((2.0, "below", m));
    }
    (h, m, list)
}
fn hook_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(is_in(f, "hookShape", &HOOK_SHAPES) && is_in(f, "holeMode", &BRACKET_MODES)) {
        return p("hardware.err.hook_choice");
    }
    if !(pos(g("plateH"))
        && pos(g("width"))
        && pos(g("thick"))
        && pos(g("reach"))
        && pos(g("bend"))
        && pos(g("tipH"))
        && pos(g("arm"))
        && pos(g("tip"))
        && nn(g("radius"))
        && nn(g("lip"))
        && nn(g("armAt"))
        && nn(g("opening"))
        && pos(g("hole")))
    {
        return p("hardware.err.positive");
    }
    if !(g("holes") == 1.0 || g("holes") == 2.0) {
        return p("hardware.err.hook_count");
    }
    let u = jv::s(f, "hookShape") == "u";
    let thickest = js::max(g("arm"), g("tip"));
    if g("bend") < thickest / 2.0 - 1e-9 {
        return pv("hardware.err.hook_bend", vec![("min", r6(thickest / 2.0))]);
    }
    if g("reach") < g("thick") + g("bend") - 1e-9 {
        return pv("hardware.err.hook_reach", vec![("min", r6(g("thick") + g("bend")))]);
    }
    let min_tip = if u { 2.0 * g("bend") } else { g("bend") + g("tip") / 2.0 };
    if g("tipH") < min_tip - 1e-9 {
        return pv("hardware.err.hook_tip_low", vec![("min", r6(min_tip))]);
    }
    let opening = g("reach") - g("thick") - if u { 0.0 } else { g("lip") };
    if opening < g("opening") - 1e-9 || !(opening > 0.0) {
        return pv("hardware.err.hook_opening", vec![("have", r6(opening)), ("min", r6(g("opening")))]);
    }
    if !u && g("lip") > g("tipH") - g("tip") / 2.0 - g("bend") + 1e-9 {
        return pv("hardware.err.hook_lip_long", vec![("max", r6(js::max(0.0, g("tipH") - g("tip") / 2.0 - g("bend"))))]);
    }
    let (h, _m, list) = hook_hole_places(f);
    if !(h.hd > 0.0) {
        return p("hardware.err.kind");
    }
    if h.depth > g("thick") - 0.4 + 1e-9 {
        return pv("hardware.err.csk_thin", vec![("min", r6(h.depth + 0.4))]);
    }
    let room = g("width") - 2.0 * g("wall");
    if h.dk > room + 1e-9 {
        return pv("hardware.err.hook_hole_wide", vec![("hole", r6(h.dk)), ("max", r6(js::max(room, 0.0))), ("wall", r6(g("wall")))]);
    }
    if g("radius") > js::min(g("plateH"), g("width")) / 2.0 + 1e-9 {
        return pv("hardware.err.hook_radius", vec![("max", r6(js::min(g("plateH"), g("width")) / 2.0))]);
    }
    let gs = hook_segments(f);
    if u && gs.top > g("plateH") - g("radius") + 1e-9 {
        return pv("hardware.err.hook_tall", vec![("max", r6(js::max(0.0, g("plateH") - g("radius") - g("armAt") - 2.0 * g("arm"))))]);
    }
    if g("armAt") < g("radius") - 1e-9 || g("armAt") + g("arm") > g("plateH") - g("radius") + 1e-9 {
        return pv("hardware.err.hook_corner", vec![("radius", r6(g("radius")))]);
    }
    let need = h.dk + 2.0 * g("wall");
    if g("plateH") < g("armAt") + g("arm") + need - 1e-9 {
        return pv("hardware.err.hook_plate_short", vec![("min", r6(g("armAt") + g("arm") + need))]);
    }
    if g("holes") == 2.0 && g("armAt") < need - 1e-9 {
        return pv("hardware.err.hook_arm_low", vec![("min", r6(need))]);
    }
    for (num_, wh, y) in &list {
        let (lo, hi) = (y - h.dk / 2.0, y + h.dk / 2.0);
        if hi > g("armAt") + 1e-9 && lo < gs.top - 1e-9 {
            let key = if u { "hardware.err.hook_shadow_loop" } else { "hardware.err.hook_shadow_tip" };
            return pw(key, vec![("n", *num_)], vec![("where", sv(wh)), ("min", nv(r6(gs.top + h.dk + g("wall"))))]);
        }
    }
    None
}
/// `hookFacts(f)`: opening, overall size, area and volume.
pub fn hook_facts(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let gs = hook_segments(f);
    let h = hook_hole(f);
    let mut area = n(f, "plateH") * n(f, "thick");
    for g in gs.segs.iter().filter(|g| !g.stub) {
        let t0 = gs.thick_at(g.s0);
        let t1 = gs.thick_at(g.s0 + g.len);
        area += g.len * (t0 + t1) / 2.0;
        if g.arc {
            area += g.len * (t0 * t0 + t0 * t1 + t1 * t1) / 3.0 / (2.0 * n(f, "bend"));
        }
    }
    if !gs.u {
        area += pi * n(f, "tip") * n(f, "tip") / 8.0;
        area += n(f, "lip") * n(f, "lip") / 2.0;
    }
    let arc_end: f64 = gs.segs.iter().filter(|g| !g.stub).take(2).fold(0.0, |a, g| a + g.len);
    let max_x = n(f, "reach") + js::max(gs.thick_at(arc_end), n(f, "tip"));
    let mut v = area * n(f, "width") - 4.0 * (1.0 - pi / 4.0) * n(f, "radius") * n(f, "radius") * n(f, "thick");
    let cnt = if n(f, "holes") == 2.0 { 2.0 } else { 1.0 };
    if h.hd > 0.0 {
        let (r_big, r, d) = (h.dk / 2.0, h.hd / 2.0, h.depth);
        v -= cnt * (pi * r * r * n(f, "thick") + pi * d / 3.0 * (r_big * r_big + r_big * r + r * r) - pi * r * r * d);
    }
    let places: Vec<Value> =
        hook_hole_places(f).2.iter().map(|(k, wh, y)| jv::obj(vec![("n", nv(*k)), ("where", sv(wh)), ("y", nv(*y))])).collect();
    jv::obj(vec![
        ("volume", nv(v)),
        ("area", nv(area)),
        ("opening", nv(n(f, "reach") - n(f, "thick") - if gs.u { 0.0 } else { n(f, "lip") })),
        ("overall", jv::nums(&[max_x, js::max(n(f, "plateH"), gs.top), n(f, "width")])),
        ("top", nv(gs.top)),
        ("holes", Value::Array(places)),
        ("hole", nv(h.hd)),
        ("length", nv(gs.s)),
    ])
}

// ---------------------------------------------------------------- bearing
/// `bearingGeometry(f)`.
#[derive(Clone, Copy, Debug)]
pub struct BearingGeom {
    pub pitch: f64,
    pub ball: f64,
    pub groove: f64,
    pub count: f64,
    pub auto: f64,
    pub ring_gap: f64,
    pub reach: f64,
    pub ring_wall: f64,
    pub side_wall: f64,
    pub between: f64,
    pub under: f64,
}
impl BearingGeom {
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("pitch", nv(self.pitch)),
            ("ball", nv(self.ball)),
            ("groove", nv(self.groove)),
            ("count", nv(self.count)),
            ("auto", nv(self.auto)),
            ("ringGap", nv(self.ring_gap)),
            ("reach", nv(self.reach)),
            ("ringWall", nv(self.ring_wall)),
            ("sideWall", nv(self.side_wall)),
            ("between", nv(self.between)),
            ("under", nv(self.under)),
        ])
    }
}
pub fn bearing_geometry(f: &Value) -> BearingGeom {
    let pi = std::f64::consts::PI;
    let g = |k: &str| n(f, k);
    let pitch = (g("bore") + g("od")) / 4.0;
    let ball = if g("ball") > 0.0 { g("ball") } else { 0.6 * (g("od") - g("bore")) / 2.0 };
    let groove = ball / 2.0 + g("clearance");
    let side = g("width") / 2.0 - g("wall");
    let ring_gap = 2.0
        * js::max(
            js::max(g("clearance"), js::sqrt(js::max(0.0, (groove - side) * (groove + side)))),
            if side > 0.0 { 0.0 } else { groove },
        );
    let reach = js::sqrt(js::max(0.0, (groove - ring_gap / 2.0) * (groove + ring_gap / 2.0)));
    let between = |nb: f64| 2.0 * pitch * js::sin(pi / nb) - ball;
    let mut auto = (pi * 2.0 * pitch / (ball + 2.0 * g("clearance") + 0.2)).floor();
    if !auto.is_finite() || auto < 0.0 {
        auto = 0.0;
    }
    auto = js::min(auto, 200.0);
    while auto >= 3.0 && between(auto) < g("clearance") - 1e-9 {
        auto -= 1.0;
    }
    let count = if g("balls") > 0.0 { g("balls") } else { auto };
    BearingGeom {
        pitch,
        ball,
        groove,
        count,
        auto,
        ring_gap,
        reach,
        ring_wall: pitch - groove - g("bore") / 2.0,
        side_wall: g("width") / 2.0 - reach,
        between: if count > 1.0 { between(count) } else { f64::INFINITY },
        under: (g("width") - ball) / 2.0,
    }
}
fn bearing_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !is_in(f, "race", &BEARING_RACES) {
        return p("hardware.err.bearing_choice");
    }
    if !(pos(g("bore")) && pos(g("od")) && pos(g("width")) && nn(g("ball")) && nn(g("chamfer")) && nn(g("clearance"))) {
        return p("hardware.err.positive");
    }
    if !(g("clearance") > 0.0) {
        return p("hardware.err.bearing_clearance");
    }
    if !(is_int(g("balls")) && g("balls") >= 0.0 && g("balls") <= 200.0) {
        return p("hardware.err.bearing_count");
    }
    if !(g("od") > g("bore")) {
        return pv("hardware.err.bearing_od", vec![("bore", r6(g("bore")))]);
    }
    let gm = bearing_geometry(f);
    if gm.ring_wall < g("wall") - 1e-9 {
        return pv("hardware.err.bearing_wall", vec![("have", r6(js::max(gm.ring_wall, 0.0))), ("wall", r6(g("wall")))]);
    }
    let race = jv::s(f, "race");
    if race == "closed" && gm.ball > g("width") - 2.0 * g("wall") + 1e-9 {
        return pv(
            "hardware.err.bearing_ball_wide",
            vec![("ball", r6(gm.ball)), ("max", r6(js::max(g("width") - 2.0 * g("wall"), 0.0))), ("wall", r6(g("wall")))],
        );
    }
    if race == "open" && gm.ball > g("width") + 1e-9 {
        return pv("hardware.err.bearing_ball_out", vec![("ball", r6(gm.ball)), ("width", r6(g("width")))]);
    }
    if gm.ring_gap > 0.8 * gm.ball + 1e-9 {
        return pv("hardware.err.bearing_held", vec![("gap", r6(gm.ring_gap)), ("ball", r6(gm.ball))]);
    }
    if gm.count < 3.0 {
        return p("hardware.err.bearing_few");
    }
    if gm.between < g("clearance") - 1e-9 {
        return pv("hardware.err.bearing_touch", vec![("n", gm.count), ("max", gm.auto)]);
    }
    let ch_max = js::min(gm.ring_wall, g("width") / 2.0);
    if g("chamfer") > ch_max + 1e-9 {
        return pv("hardware.err.bearing_chamfer", vec![("max", r6(ch_max))]);
    }
    None
}
/// `bearingFacts(f)`: the geometry and the closed-form volumes.
pub fn bearing_facts(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let gm = bearing_geometry(f);
    let (w, rg, a, rp) = (n(f, "width"), gm.groove, gm.ring_gap / 2.0, gm.pitch);
    let seg = rg * rg * js::acos(js::min(1.0, a / rg)) - a * gm.reach;
    let mom = 2.0 / 3.0 * js::pow(gm.reach, 3.0);
    let wall_r = [rp - a, rp + a];
    let open = jv::s(f, "race") == "open";
    let ring = |inner: bool| -> f64 {
        let (r0, r1) = if inner { (n(f, "bore") / 2.0, wall_r[0]) } else { (wall_r[1], n(f, "od") / 2.0) };
        let sg = if inner { -1.0 } else { 1.0 };
        let mut v = pi * (r1 * r1 - r0 * r0) * w;
        let groove_v = 2.0 * pi * (rp * seg + sg * mom);
        if open {
            v -= groove_v / 2.0;
            let (x1, x0) = (rg, a);
            v -= 2.0 * pi * (rp + sg * (x0 + x1) / 2.0) * (x1 - x0) * (w / 2.0);
        } else {
            v -= groove_v;
        }
        let c = n(f, "chamfer");
        let rc = if inner { n(f, "bore") / 2.0 + c / 3.0 } else { n(f, "od") / 2.0 - c / 3.0 };
        v -= 2.0 * (2.0 * pi * rc * c * c / 2.0);
        v
    };
    let inner = ring(true);
    let outer = ring(false);
    let ball_v = pi / 6.0 * js::pow(gm.ball, 3.0);
    let mut o = gm.to_json();
    jv::set(&mut o, "inner", nv(inner));
    jv::set(&mut o, "outer", nv(outer));
    jv::set(&mut o, "ballVolume", nv(ball_v));
    jv::set(&mut o, "volume", nv(inner + outer + gm.count * ball_v));
    o
}

// ---------------------------------------------------------------- spline
/// `splineGeometry(f)`.
pub fn spline_geometry(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let r = n(f, "root") / 2.0;
    let tw = if n(f, "toothW") > 0.0 { n(f, "toothW") } else { pi * n(f, "root") / n(f, "teeth") / 2.0 };
    let c = n(f, "clearance");
    jv::obj(vec![
        ("r", nv(r)),
        ("R", nv(r + n(f, "toothH"))),
        ("width", nv(tw)),
        ("holeRoot", nv(r + c)),
        ("holeTip", nv(r + n(f, "toothH") + c)),
        ("holeWidth", nv(tw + 2.0 * c)),
        ("hubWall", nv(n(f, "hubOd") / 2.0 - (r + n(f, "toothH") + c))),
    ])
}
/// `splineArea(n, r, R, w)`: the root disc and `n` straight-sided teeth of width `w` out to radius `R`.
pub fn spline_area(nt: f64, r: f64, big_r: f64, w: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let h = w / 2.0;
    let ff = |x: f64| h * js::sqrt(js::max(0.0, (x - h) * (x + h))) + x * x * js::asin(js::min(1.0, h / x));
    pi * r * r + nt * (ff(big_r) - ff(r))
}
fn spline_problem(f: &Value) -> Option<Problem> {
    let pi = std::f64::consts::PI;
    let g = |k: &str| n(f, k);
    if !is_in(f, "piece", &SPLINE_PIECES) {
        return p("hardware.err.spline_choice");
    }
    if !(pos(g("root"))
        && pos(g("toothH"))
        && nn(g("toothW"))
        && pos(g("length"))
        && nn(g("clearance"))
        && nn(g("entry"))
        && pos(g("hubOd"))
        && pos(g("hubLen")))
    {
        return p("hardware.err.positive");
    }
    if !(is_int(g("teeth")) && g("teeth") >= 4.0 && g("teeth") <= 40.0) {
        return p("hardware.err.spline_teeth");
    }
    let piece = jv::s(f, "piece");
    if jv::s(f, "op") == "cut" && piece != "hub" {
        return p("hardware.err.spline_cut");
    }
    let gm = spline_geometry(f);
    let (r, width, hole_root, hole_tip, hub_wall) =
        (jv::n(&gm, "r"), jv::n(&gm, "width"), jv::n(&gm, "holeRoot"), jv::n(&gm, "holeTip"), jv::n(&gm, "hubWall"));
    let max_shaft = 2.0 * r * js::sin(pi / g("teeth")) * 0.98;
    let max_hole = 2.0 * hole_root * js::sin(pi / g("teeth")) * 0.98 - 2.0 * g("clearance");
    let max = if piece == "shaft" { max_shaft } else { js::min(max_shaft, max_hole) };
    if width > max + 1e-9 {
        return pv("hardware.err.spline_teeth_wide", vec![("width", r6(width)), ("max", r6(js::max(max, 0.0)))]);
    }
    let len = if piece == "shaft" {
        g("length")
    } else if piece == "hub" {
        g("hubLen")
    } else {
        js::min(g("length"), g("hubLen"))
    };
    let e_max = js::min(g("toothH"), len / 2.0);
    if g("entry") > e_max + 1e-9 {
        return pv("hardware.err.spline_entry", vec![("max", r6(e_max))]);
    }
    if piece != "shaft" && jv::s(f, "op") != "cut" && (hub_wall < g("wall") - 1e-9 || !(hub_wall > g("entry"))) {
        return pv(
            "hardware.err.spline_hub",
            vec![
                ("have", r6(js::max(hub_wall, 0.0))),
                ("wall", r6(g("wall"))),
                ("min", r6(2.0 * (hole_tip + js::max(g("wall"), g("entry") + 0.1)))),
            ],
        );
    }
    None
}
/// `splineFacts(f)`: the closed-form volumes.
pub fn spline_facts(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let gm = spline_geometry(f);
    let (r, big_r, width) = (jv::n(&gm, "r"), jv::n(&gm, "R"), jv::n(&gm, "width"));
    let (hole_root, hole_tip, hole_w) = (jv::n(&gm, "holeRoot"), jv::n(&gm, "holeTip"), jv::n(&gm, "holeWidth"));
    let e = n(f, "entry");
    let nt = n(f, "teeth");
    let full = spline_area(nt, r, big_r, width);
    let mut end = full * e;
    if e > 0.0 {
        let nstep = 64usize;
        let step = e / 64.0;
        let mut s = 0.0;
        for i in 0..=nstep {
            let w = if i == 0 || i == nstep {
                1.0
            } else if i % 2 == 1 {
                4.0
            } else {
                2.0
            };
            s += spline_area(nt, r, big_r - js::f(i) * step, width) * w;
        }
        end = s * step / 3.0;
    }
    let shaft = full * (n(f, "length") - e) + end;
    let hole_area = spline_area(nt, hole_root, hole_tip, hole_w);
    let mouth = if e > 0.0 {
        pi / 3.0 * e * (js::pow(hole_tip + e, 2.0) + (hole_tip + e) * hole_tip + js::pow(hole_tip, 2.0)) - hole_area * e
    } else {
        0.0
    };
    let hole = hole_area * n(f, "hubLen") + mouth;
    let hub = pi * n(f, "hubOd") * n(f, "hubOd") / 4.0 * n(f, "hubLen") - hole;
    let piece = jv::s(f, "piece");
    let mut o = gm;
    jv::set(&mut o, "shaft", nv(shaft));
    jv::set(&mut o, "hub", nv(hub));
    jv::set(&mut o, "hole", nv(hole));
    jv::set(&mut o, "area", nv(full));
    jv::set(&mut o, "holeArea", nv(hole_area));
    jv::set(
        &mut o,
        "volume",
        nv(if piece == "shaft" {
            shaft
        } else if piece == "hub" {
            hub
        } else {
            shaft + hub
        }),
    );
    o
}

// ---------------------------------------------------------------- cable clip, magnet pocket, honeycomb panel, open box
/// `cableclipGeometry(f)`.
pub fn cableclip_geometry(f: &Value) -> Value {
    let g = |k: &str| n(f, k);
    let r = g("cable") / 2.0;
    let big_r = r + g("wall");
    let pitch = 2.0 * big_r + g("gap");
    let cnt = g("count");
    let screw_base = jv::s(f, "baseStyle") == "screw";
    let tab = if screw_base { g("hole") + 2.0 * js::max(g("wall"), 1.5) } else { 0.0 };
    let rings = 2.0 * big_r + (cnt - 1.0) * pitch;
    let length = rings + tab;
    let x0 = -length / 2.0;
    let centres: Vec<f64> = (0..count_of(cnt)).map(|i| x0 + big_r + js::f(i) * pitch).collect();
    jv::obj(vec![
        ("r", nv(r)),
        ("R", nv(big_r)),
        ("pitch", nv(pitch)),
        ("mouth", nv(g("mouth") * g("cable"))),
        ("centres", jv::nums(&centres)),
        ("x0", nv(x0)),
        ("x1", nv(x0 + length)),
        ("length", nv(length)),
        ("tab", nv(tab)),
        ("holeX", if tab > 0.0 { nv(x0 + rings + tab / 2.0) } else { Value::Null }),
        ("zc", nv(g("baseT") + r)),
        ("height", nv(g("baseT") + r + js::sqrt((big_r - g("mouth") * r) * (big_r + g("mouth") * r)))),
    ])
}
fn cableclip_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !is_in(f, "baseStyle", &CLIP_BASES) {
        return p("hardware.err.cableclip_choice");
    }
    if !(pos(g("cable")) && pos(g("width")) && pos(g("baseT")) && nn(g("gap")) && pos(g("hole"))) {
        return p("hardware.err.positive");
    }
    if !(is_int(g("count")) && g("count") >= 1.0 && g("count") <= 6.0) {
        return p("hardware.err.cableclip_count");
    }
    if !(g("mouth").is_finite() && g("mouth") >= 0.3 && g("mouth") <= 0.95) {
        return p("hardware.err.cableclip_mouth");
    }
    if jv::s(f, "baseStyle") == "screw" && g("hole") > g("width") - 2.0 + 1e-9 {
        return pv("hardware.err.cableclip_hole", vec![("max", r6(js::max(g("width") - 2.0, 0.0)))]);
    }
    None
}
/// `cableclipFacts(f)`: the read-out and closed-form volume.
pub fn cableclip_facts(f: &Value) -> Value {
    let pi = std::f64::consts::PI;
    let mut o = cableclip_geometry(f);
    let (r, big_r) = (jv::n(&o, "r"), jv::n(&o, "R"));
    let h = jv::n(&o, "mouth") / 2.0;
    let seg = big_r * big_r * js::acos(r / big_r) - r * js::sqrt((big_r - r) * (big_r + r));
    let ff = |x: f64| h * js::sqrt((x - h) * (x + h)) + x * x * js::asin(h / x);
    let ring = pi * (big_r - r) * (big_r + r) - seg - (ff(big_r) - ff(r));
    let has_hole = !o.get("holeX").is_some_and(Value::is_null);
    let volume = (jv::n(&o, "length") * n(f, "baseT") + n(f, "count") * ring) * n(f, "width")
        - if has_hole { pi / 4.0 * n(f, "hole") * n(f, "hole") * n(f, "baseT") } else { 0.0 };
    jv::set(&mut o, "volume", nv(volume));
    o
}
/// `magnetGeometry(f)`: the pocket's size and depths, its `shape` (a six-sided pocket is `pocket` across its flats) and its
/// `turn` (its own turn plus the step's).
pub fn magnet_geometry(f: &Value) -> Value {
    let pocket = n(f, "magnetD") + n(f, "clearance");
    let well = if n(f, "wellD") > 0.0 { n(f, "wellD") } else { 0.6 * n(f, "magnetD") };
    let well_h = if well > 0.0 { n(f, "wellH") } else { 0.0 };
    jv::obj(vec![
        ("pocket", nv(pocket)),
        ("well", nv(well)),
        ("wellH", nv(well_h)),
        ("top", nv(n(f, "cover"))),
        ("seat", nv(n(f, "cover") + n(f, "magnetH"))),
        ("depth", nv(n(f, "cover") + n(f, "magnetH") + well_h)),
        // 0.16 MW.1552: a six-sided pocket is `pocket` across its flats; `turn` is its own turn plus the step's
        ("shape", (if jv::is_str(f.get("pocketShape"), "hex") { "hex" } else { "round" }).into()),
        ("turn", plus_js(f.get("pocketTurn"), f.get("angle"))),
    ])
}
/// `x || 0` as a number (a NaN is falsy too).
fn or_zero(x: Option<&Value>) -> f64 {
    match x {
        Some(Value::String(s)) if !s.is_empty() && jv::nonfinite(&Value::String(s.clone())).is_none() => js::str_num(s),
        _ => match jv::as_num(x) {
            Some(v) if v != 0.0 && !v.is_nan() => v,
            _ => 0.0,
        },
    }
}
/// `(a || 0) + (b || 0)` as JavaScript adds: a text on either side makes the answer text.
fn plus_js(a: Option<&Value>, b: Option<&Value>) -> Value {
    let text =
        |x: Option<&Value>| matches!(x, Some(Value::String(s)) if !s.is_empty() && jv::nonfinite(&Value::String(s.clone())).is_none());
    if text(a) || text(b) {
        let part = |x: Option<&Value>| if text(x) { js::string_of(x) } else { js::num_str(or_zero(x)) };
        return Value::String(format!("{}{}", part(a), part(b)));
    }
    nv(or_zero(a) + or_zero(b))
}
/// `pocketArea(size, shape)` of magnet-shape.js: the area of a pocket `size` across (flats for a hexagon).
fn pocket_area(size: f64, hex: bool) -> f64 {
    (if hex { 3.0_f64.sqrt() / 2.0 } else { std::f64::consts::PI / 4.0 }) * size * size
}
fn magnet_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(pos(g("magnetD")) && pos(g("magnetH")) && nn(g("clearance")) && nn(g("wellD")) && nn(g("wellH")) && nn(g("cover"))) {
        return p("hardware.err.positive");
    }
    let gm = magnet_geometry(f);
    let (well_h, well, pocket) = (jv::n(&gm, "wellH"), jv::n(&gm, "well"), jv::n(&gm, "pocket"));
    let hex = jv::is_str(gm.get("shape"), "hex");
    if hex && !or_zero(f.get("pocketTurn")).is_finite() {
        return p("hardware.err.positive");
    }
    if well_h > 0.0 && !(well < pocket - 1e-9) {
        return pv(if hex { "hardware.err.magnet_well_hex" } else { "hardware.err.magnet_well" }, vec![("max", r6(pocket))]);
    }
    None
}
/// `wallState(least, min)`: 'through' | 'thin' | 'ok'.
pub fn wall_state(least: f64, min: f64) -> &'static str {
    if least <= 1e-4 {
        "through"
    } else if least < min - 1e-4 {
        "thin"
    } else {
        "ok"
    }
}
/// `magnetFacts(f)`: the pocket's volume as typed (mm3), a hexagon's by its area across flats.
pub fn magnet_facts(f: &Value) -> Value {
    let mut o = magnet_geometry(f);
    let (pocket, well, well_h) = (jv::n(&o, "pocket"), jv::n(&o, "well"), jv::n(&o, "wellH"));
    let volume = if jv::is_str(o.get("shape"), "hex") {
        pocket_area(pocket, true) * n(f, "magnetH") + pocket_area(well, false) * well_h
    } else {
        std::f64::consts::PI / 4.0 * (pocket * pocket * n(f, "magnetH") + well * well * well_h)
    };
    jv::set(&mut o, "volume", nv(volume));
    o
}
fn honey_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(pos(g("length")) && pos(g("width")) && pos(g("thick")) && pos(g("cell")) && pos(g("cellWall")) && pos(g("rim")) && nn(g("skin"))) {
        return p("hardware.err.positive");
    }
    if !CELL_TURNS.contains(&g("cellTurn")) {
        return p("hardware.err.honey_turn");
    }
    if g("skin") >= g("thick") - 1e-9 {
        return pv("hardware.err.honey_skin", vec![("max", r6(g("thick")))]);
    }
    if 2.0 * g("rim") + g("cell") > js::min(g("length"), g("width")) + 1e-9 {
        return p("hardware.err.honey_none");
    }
    None
}
/// `honeyFacts(f, n)`: the volume for `n` whole cells and the share of the solid panel's material.
pub fn honey_facts(f: &Value, cells: f64) -> Value {
    let solid = n(f, "length") * n(f, "width") * n(f, "thick");
    let volume = solid - cells * js::sqrt(3.0) / 2.0 * n(f, "cell") * n(f, "cell") * (n(f, "thick") - n(f, "skin"));
    jv::obj(vec![("volume", nv(volume)), ("share", nv(volume / solid))])
}
/// `openboxGeometry(f)`.
pub fn openbox_geometry(f: &Value) -> Value {
    let half = js::min(n(f, "length"), n(f, "width")) / 2.0;
    let radius = js::min(n(f, "radius"), half);
    jv::obj(vec![
        ("radius", nv(radius)),
        ("limited", (n(f, "radius") > half + 1e-9).into()),
        ("inner", nv(js::max(0.0, radius - n(f, "wall")))),
        ("inLength", nv(n(f, "length") - 2.0 * n(f, "wall"))),
        ("inWidth", nv(n(f, "width") - 2.0 * n(f, "wall"))),
        ("inHeight", nv(n(f, "height") - n(f, "bottom"))),
    ])
}
/// Whether the open box uses what openbox.js adds (a cup, a label holder, a grip notch).
fn openbox_extras(f: &Value) -> bool {
    jv::s(f, "boxShape") == "round" || is_true(f, "labelOn") || is_true(f, "gripOn")
}
fn openbox_problem(f: &Value) -> Result<Option<Problem>, Unported> {
    let extras = || Unported("openboxExtrasProblem: the cup, label holder and grip notch are openbox.js's".into());
    if jv::s(f, "boxShape") == "round" {
        return Err(extras());
    }
    let g = |k: &str| n(f, k);
    if !(pos(g("length")) && pos(g("width")) && pos(g("height")) && nn(g("radius")) && nn(g("bottom"))) {
        return Ok(p("hardware.err.positive"));
    }
    let max = js::min(g("length"), g("width")) / 2.0;
    if g("wall") >= max - 1e-9 {
        return Ok(pv("hardware.err.openbox_wall", vec![("max", r6(max))]));
    }
    if g("bottom") >= g("height") - 1e-9 {
        return Ok(pv("hardware.err.openbox_bottom", vec![("max", r6(g("height")))]));
    }
    // openboxExtrasProblem(f): the outline name is checked first, then the extras (openbox.js's).
    if f.get("boxShape").is_some() && !is_in(f, "boxShape", &BOX_OUTLINES) {
        return Ok(p("hardware.err.kind"));
    }
    if openbox_extras(f) {
        return Err(extras());
    }
    Ok(None)
}
/// `openboxFacts(f)`: the closed-form volume of a plain rectangle box.
pub fn openbox_facts(f: &Value) -> Result<Value, Unported> {
    if openbox_extras(f) {
        return Err(Unported("openboxFacts: the cup, label holder and grip notch are openbox.js's".into()));
    }
    let pi = std::f64::consts::PI;
    let gm = openbox_geometry(f);
    let area = |l: f64, w: f64, r: f64| l * w - (4.0 - pi) * r * r;
    let (radius, inner) = (jv::n(&gm, "radius"), jv::n(&gm, "inner"));
    let v = area(n(f, "length"), n(f, "width"), radius) * n(f, "height")
        - area(jv::n(&gm, "inLength"), jv::n(&gm, "inWidth"), inner) * jv::n(&gm, "inHeight");
    let mut o = gm;
    jv::set(&mut o, "volume", nv(v));
    Ok(o)
}

// ---------------------------------------------------------------- clamp and handle
/// `f.screws || 1`.
fn screws_of(f: &Value) -> f64 {
    if jv::truthy(f.get("screws")) { n(f, "screws") } else { 1.0 }
}
fn usual_length(len: f64) -> f64 {
    CLAMP_LENGTHS.iter().copied().find(|c| *c >= len - 1e-9).unwrap_or_else(|| (len / 10.0).ceil() * 10.0)
}
/// `clampGeometry(f)`.
pub fn clamp_geometry(f: &Value) -> Value {
    let g = |k: &str| n(f, k);
    let ri = (g("pipe") + g("play")) / 2.0;
    let ro = ri + g("wall");
    let nt = jv::as_str(f.get("screw")).and_then(nut);
    let s = screw_of(f, "screw");
    let af = nt.map_or(f64::NAN, |x| x.0 + g("clearance"));
    let rh = af / js::sqrt(3.0);
    let pocket = nt.map_or(f64::NAN, |x| x.1 + g("clearance"));
    let ear_t = pocket + g("wall");
    let xs = ri + g("wall") + rh;
    let xe = xs + rh + g("wall");
    let len = 2.0 * ear_t + if g("pieces") == 1.0 { g("gap") } else { 0.0 };
    let usual = usual_length(len);
    let fs = screw_of(f, "footScrew");
    let dk = fs.map_or(f64::NAN, |x| 2.0 * x.d);
    let tf = fs.map_or(f64::NAN, |x| (dk - x.clear) / 2.0 + g("wall"));
    let cnt = screws_of(f);
    let zs: Vec<f64> = if cnt == 1.0 {
        vec![g("width") / 2.0]
    } else {
        (0..count_of(cnt)).map(|i| g("wall") + af / 2.0 + js::f(i) * (g("width") - 2.0 * g("wall") - af) / (cnt - 1.0)).collect()
    };
    jv::obj(vec![
        ("ri", nv(ri)),
        ("Ro", nv(ro)),
        ("af", nv(af)),
        ("rh", nv(rh)),
        ("pocket", nv(pocket)),
        ("earT", nv(ear_t)),
        ("xs", nv(xs)),
        ("xe", nv(xe)),
        ("hole", nv(s.map_or(f64::NAN, |x| x.clear))),
        ("len", nv(len)),
        ("screwLen", nv(usual)),
        ("dk", nv(dk)),
        ("tf", nv(tf)),
        ("footHalf", nv(ro + 1.5 * dk + g("wall"))),
        ("footHoleAt", nv(ro + dk)),
        ("screws", nv(cnt)),
        ("zs", jv::nums(&zs)),
    ])
}
/// `clampSecond(f)`: the second pipe's ring beside the first; `None` with one pipe. { g, g2, back, apart }.
pub fn clamp_second(f: &Value) -> Option<Value> {
    if !(n(f, "pipe2") > 0.0) {
        return None;
    }
    let g = clamp_geometry(f);
    let mut f2 = f.clone();
    jv::set(&mut f2, "pipe", nv(n(f, "pipe2")));
    let g2 = clamp_geometry(&f2);
    let h = n(f, "gap") / 2.0;
    let back = js::max(jv::n(&g, "ri"), jv::n(&g2, "ri"));
    let nut_t = jv::as_str(f.get("screw")).and_then(nut).map_or(0.0, |x| x.1);
    let apart = if n(f, "pieces") == 1.0 {
        js::max(jv::n(&g, "Ro"), h + jv::n(&g, "earT"))
            + js::max(jv::n(&g2, "Ro"), h + jv::n(&g, "earT"))
            + js::max(n(f, "wall"), nut_t + 1.0)
    } else {
        jv::n(&g, "xs") + jv::n(&g2, "xs")
    };
    Some(jv::obj(vec![("g", g), ("g2", g2), ("back", nv(back)), ("apart", nv(apart))]))
}
/// The strap's own values, `{ ...STRAP_DEFAULTS, ...f's }`.
fn strap_opt(f: &Value, k: &str) -> f64 {
    match f.get(k) {
        Some(v) if !v.is_null() => {
            if let Some(b) = v.as_bool() {
                if b { 1.0 } else { 0.0 }
            } else {
                jv::as_num(Some(v)).unwrap_or(f64::NAN)
            }
        }
        _ => STRAP_DEFAULTS.iter().find(|(kk, _)| *kk == k).map_or(f64::NAN, |x| x.1),
    }
}
/// `strapGeometry(f)`.
pub fn strap_geometry(f: &Value) -> Value {
    let g = |k: &str| n(f, k);
    let ear_len = strap_opt(f, "earLen");
    let cbore = match f.get("cbore") {
        Some(v) if !v.is_null() => v.as_bool() == Some(true),
        _ => false,
    };
    let cbore_d_o = strap_opt(f, "cboreD");
    let cbore_depth_o = strap_opt(f, "cboreDepth");
    let ri = (g("pipe") + g("play")) / 2.0;
    let ro = ri + g("thick");
    let s = screw_of(f, "screw");
    let typed = jv::s(f, "holeMode") == "typed";
    let hole = if typed { g("hole") } else { s.map_or(f64::NAN, |x| x.clear) };
    let cbore_d = if cbore_d_o > 0.0 {
        cbore_d_o
    } else if typed {
        2.0 * g("hole")
    } else {
        s.map_or(f64::NAN, |x| 2.0 * x.d + 0.4)
    };
    let cbore_depth = if cbore_depth_o > 0.0 { cbore_depth_o } else { g("thick") / 2.0 };
    let half = ro + ear_len;
    let hole_at = ro + ear_len / 2.0;
    let head = if cbore { cbore_d } else { hole };
    let two = g("pipe2") > 0.0;
    let ri2 = if two { (g("pipe2") + g("play")) / 2.0 } else { 0.0 };
    let ro2 = if two { ri2 + g("thick") } else { 0.0 };
    let apart = if two { ro + ear_len + ro2 } else { 0.0 };
    let cnt = screws_of(f);
    let e = CLAMP_LEAST_WALL + head / 2.0;
    let zs: Vec<f64> = if cnt == 1.0 {
        vec![g("width") / 2.0]
    } else {
        (0..count_of(cnt)).map(|i| e + js::f(i) * (g("width") - 2.0 * e) / (cnt - 1.0)).collect()
    };
    let holes_x: Vec<f64> = if two { vec![-hole_at, hole_at, apart + ro2 + ear_len / 2.0] } else { vec![-hole_at, hole_at] };
    jv::obj(vec![
        ("ri", nv(ri)),
        ("Ro", nv(ro)),
        ("hole", nv(hole)),
        ("cbore", cbore.into()),
        ("cboreD", nv(cbore_d)),
        ("cboreDepth", nv(cbore_depth)),
        ("earLen", nv(ear_len)),
        ("half", nv(half)),
        ("holeAt", nv(hole_at)),
        ("head", nv(head)),
        ("ri2", nv(ri2)),
        ("Ro2", nv(ro2)),
        ("apart", nv(apart)),
        ("screws", nv(cnt)),
        ("zs", jv::nums(&zs)),
        ("x0", nv(-half)),
        ("x1", nv(if two { apart + ro2 + ear_len } else { half })),
        ("holesX", jv::nums(&holes_x)),
        ("plateT", nv(if is_true(f, "standoff") { g("standoffT") } else { 0.0 })),
    ])
}
/// `slotPlaces(f, ri, Ro)`: the grooves of a slotted bore. { n, pitch, finger, angles, count }.
pub fn slot_places(f: &Value, ri: f64, ro: f64) -> Value {
    let pi = std::f64::consts::PI;
    let w = n(f, "slotW");
    let nn_ = js::max(1.0, js::round(2.0 * pi * ri / n(f, "slotPitch")));
    let pitch = 2.0 * pi * ri / nn_;
    let nut_t = jv::as_str(f.get("screw")).and_then(nut).map_or(0.0, |x| x.1);
    let et = nut_t + n(f, "clearance") + n(f, "wall");
    let two_halves = n(f, "pieces") == 2.0;
    let root = if two_halves { et } else { n(f, "gap") / 2.0 + et };
    let keep = ri * js::asin(js::min(1.0, root / ro)) + 1.5 * w - 1e-9;
    let all: Vec<f64> = (0..count_of(nn_)).map(|k| (js::f(k) + 0.5) * 2.0 * pi / nn_).collect();
    let angles: Vec<f64> = all
        .iter()
        .copied()
        .filter(|a| {
            let from_slit = ri * js::min(*a, 2.0 * pi - *a);
            let from_split = if two_halves { ri * (*a - pi).abs() } else { f64::INFINITY };
            js::min(from_slit, from_split) >= keep
        })
        .collect();
    let count = if two_halves { 2.0 * js::f(angles.iter().filter(|a| **a < pi).count()) } else { js::f(angles.len()) };
    jv::obj(vec![("n", nv(nn_)), ("pitch", nv(pitch)), ("finger", nv(pitch - w)), ("angles", jv::nums(&angles)), ("count", nv(count))])
}
fn strap_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(pos(g("pipe")) && nn(g("play")) && pos(g("width")) && pos(g("thick"))) {
        return p("hardware.err.positive");
    }
    if jv::s(f, "holeMode") != "typed" && jv::as_str(f.get("screw")).and_then(nut).is_none() {
        return p("hardware.err.clamp_screw");
    }
    let gm = strap_geometry(f);
    let gg = |k: &str| jv::n(&gm, k);
    if !(pos(gg("earLen")) && pos(gg("hole"))) {
        return p("hardware.err.positive");
    }
    if g("thick") < CLAMP_LEAST_WALL - 1e-9 {
        return pv("hardware.err.strap_thick", vec![("min", CLAMP_LEAST_WALL)]);
    }
    let cbore = jv::is_true(gm.get("cbore"));
    if cbore && !(gg("cboreD") > gg("hole")) {
        return pv("hardware.err.strap_cbore", vec![("min", r6(gg("hole")))]);
    }
    if cbore && !(gg("cboreDepth") <= g("thick") - 0.6 + 1e-9) {
        return pv("hardware.err.strap_cbore_deep", vec![("max", r6(js::max(0.0, g("thick") - 0.6)))]);
    }
    let need = gg("head") + CLAMP_LEAST_WALL;
    if gg("earLen") < need - 1e-9 {
        return pv("hardware.err.strap_ear", vec![("min", r6(need))]);
    }
    if g("width") < need - 1e-9 {
        return pv("hardware.err.strap_width", vec![("min", r6(need))]);
    }
    let pipe2 = if f.get("pipe2").is_none() || f.get("pipe2").is_some_and(Value::is_null) { 0.0 } else { g("pipe2") };
    let scr = if f.get("screws").is_none() || f.get("screws").is_some_and(Value::is_null) { 1.0 } else { g("screws") };
    if !nn(pipe2) || !CLAMP_SCREWS.contains(&scr) {
        return p("hardware.err.positive");
    }
    let across = gg("screws") * gg("head") + (gg("screws") + 1.0) * CLAMP_LEAST_WALL;
    if gg("screws") > 1.0 && g("width") < across - 1e-9 {
        let name =
            if jv::s(f, "holeMode") == "typed" { format!("{} mm", js::num_str(r6(gg("hole")))) } else { jv::s(f, "screw").to_string() };
        return pw("hardware.err.clamp_screws", vec![("min", r6(across)), ("n", gg("screws"))], vec![("screw", Value::String(name))]);
    }
    if is_true(f, "standoff") && !(g("standoffT") >= STANDOFF_MIN - 1e-9 && g("standoffT") <= STANDOFF_MAX + 1e-9) {
        return pv("hardware.err.standoff_t", vec![("min", STANDOFF_MIN), ("max", STANDOFF_MAX)]);
    }
    None
}
fn slots_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(g("slotW") >= SLOT_BORE_MIN_W - 1e-9 && g("slotW") <= SLOT_BORE_MAX_W + 1e-9) {
        return pv("hardware.err.slot_width", vec![("min", SLOT_BORE_MIN_W), ("max", SLOT_BORE_MAX_W)]);
    }
    if !(pos(g("slotPitch")) && pos(g("slotDepth"))) {
        return p("hardware.err.positive");
    }
    let deep = g("wall") - CLAMP_LEAST_WALL;
    if g("slotDepth") > deep + 1e-9 {
        return pv("hardware.err.slot_deep", vec![("max", r6(js::max(0.0, deep))), ("least", CLAMP_LEAST_WALL)]);
    }
    let pipes: Vec<f64> = if g("pipe2") > 0.0 { vec![g("pipe"), g("pipe2")] } else { vec![g("pipe")] };
    for d in pipes {
        let ri = (d + g("play")) / 2.0;
        let pl = slot_places(f, ri, ri + g("wall"));
        let finger = jv::n(&pl, "finger");
        if finger < SLOT_LEAST_FINGER - 1e-9 {
            return pv("hardware.err.slot_finger", vec![("finger", js::fixed_num(js::max(0.0, finger), 3)), ("min", SLOT_LEAST_FINGER)]);
        }
        if jv::n(&pl, "count") == 0.0 {
            return p("hardware.err.slot_none");
        }
    }
    None
}
/// `pclipStrays(f)`: what a band with tabs does not take.
pub fn pclip_strays(f: &Value) -> bool {
    n(f, "pipe2") > 0.0
        || n(f, "pieces") == 2.0
        || is_true(f, "foot")
        || is_true(f, "standoff")
        || is_true(f, "slots")
        || is_true(f, "cbore")
}
/// `pclipGeometry(f)`: the band with tabs' sizes.
pub fn pclip_geometry(f: &Value) -> Value {
    let g = |k: &str| n(f, k);
    let ri = (g("pipe") + g("play")) / 2.0;
    let ro = ri + g("thick");
    let hole = if jv::s(f, "holeMode") == "typed" { g("hole") } else { screw_of(f, "screw").map_or(f64::NAN, |s| s.clear) };
    let ear_len = if f.get("earLen").is_none() { PCLIP_EAR } else { g("earLen") };
    let y = g("gap") / 2.0 + g("thick");
    let round = g("thick");
    let cnt = screws_of(f);
    let e = CLAMP_LEAST_WALL + hole / 2.0;
    let zs: Vec<f64> = if cnt == 1.0 {
        vec![g("width") / 2.0]
    } else {
        (0..count_of(cnt)).map(|i| e + js::f(i) * (g("width") - 2.0 * e) / (cnt - 1.0)).collect()
    };
    jv::obj(vec![
        ("ri", nv(ri)),
        ("Ro", nv(ro)),
        ("hole", nv(hole)),
        ("earLen", nv(ear_len)),
        ("Y", nv(y)),
        ("round", nv(round)),
        ("cx", nv(js::sqrt(js::pow(ro + round, 2.0) - js::pow(y + round, 2.0)))),
        ("x1", nv(ro + ear_len)),
        ("holeAt", nv(ro + ear_len / 2.0)),
        ("slit", nv(js::max(g("gap"), 0.02))),
        ("screws", nv(cnt)),
        ("zs", jv::nums(&zs)),
    ])
}
fn pclip_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(pos(g("pipe")) && nn(g("play")) && pos(g("width")) && pos(g("thick")) && nn(g("gap"))) {
        return p("hardware.err.positive");
    }
    if pclip_strays(f) {
        return p("hardware.err.pclip_stray");
    }
    if jv::s(f, "holeMode") != "typed" && jv::as_str(f.get("screw")).and_then(nut).is_none() {
        return p("hardware.err.clamp_screw");
    }
    let gm = pclip_geometry(f);
    let gg = |k: &str| jv::n(&gm, k);
    if !(pos(gg("earLen")) && pos(gg("hole"))) {
        return p("hardware.err.positive");
    }
    let scr = if f.get("screws").is_none() || f.get("screws").is_some_and(Value::is_null) { 1.0 } else { g("screws") };
    if !CLAMP_SCREWS.contains(&scr) {
        return p("hardware.err.positive");
    }
    if g("thick") < PCLIP_LEAST_THICK - 1e-9 {
        return pv("hardware.err.pclip_thick", vec![("min", PCLIP_LEAST_THICK)]);
    }
    if g("gap") > g("pipe") / 2.0 + 1e-9 {
        return pv("hardware.err.pclip_gap", vec![("max", r6(g("pipe") / 2.0))]);
    }
    let ear = gg("hole") + 2.0 * PCLIP_ROUND_WALL;
    if gg("earLen") < ear - 1e-9 {
        return pv("hardware.err.pclip_ear", vec![("min", r6(ear))]);
    }
    let need = gg("screws") * gg("hole") + (gg("screws") + 1.0) * CLAMP_LEAST_WALL;
    if g("width") < need - 1e-9 {
        return pv("hardware.err.pclip_width", vec![("min", r6(need))]);
    }
    None
}
fn clamp_problem(f: &Value) -> Option<Problem> {
    let style = jv::s(f, "clampStyle");
    if style == "strap" {
        return strap_problem(f);
    }
    if style == "pclip" {
        return pclip_problem(f);
    }
    let g = |k: &str| n(f, k);
    if !(pos(g("pipe")) && nn(g("play")) && pos(g("width")) && nn(g("clearance"))) {
        return p("hardware.err.positive");
    }
    if jv::as_str(f.get("screw")).and_then(nut).is_none() {
        return p("hardware.err.clamp_screw");
    }
    if !CLAMP_PIECES.contains(&g("pieces")) {
        return p("hardware.err.kind");
    }
    if g("wall") < CLAMP_LEAST_WALL - 1e-9 {
        return pv("hardware.err.clamp_wall", vec![("min", CLAMP_LEAST_WALL)]);
    }
    if !(g("gap") > 0.0) {
        return p("hardware.err.clamp_gap");
    }
    let pipe2 = if f.get("pipe2").is_none() || f.get("pipe2").is_some_and(Value::is_null) { 0.0 } else { g("pipe2") };
    let scr = if f.get("screws").is_none() || f.get("screws").is_some_and(Value::is_null) { 1.0 } else { g("screws") };
    if !nn(pipe2) || !CLAMP_SCREWS.contains(&scr) {
        return p("hardware.err.positive");
    }
    let gm = clamp_geometry(f);
    let nsc = jv::n(&gm, "screws");
    let af = jv::n(&gm, "af");
    let least = nsc * af + (nsc + 1.0) * g("wall");
    if nsc == 1.0 && g("width") < af + 2.0 * g("wall") - 1e-9 {
        return pw("hardware.err.clamp_ears", vec![("min", r6(af + 2.0 * g("wall")))], vec![("screw", sv(jv::s(f, "screw")))]);
    }
    if nsc > 1.0 && g("width") < least - 1e-9 {
        return pw("hardware.err.clamp_screws", vec![("min", r6(least)), ("n", nsc)], vec![("screw", sv(jv::s(f, "screw")))]);
    }
    if truthy_f(f, "foot") {
        if screw_of(f, "footScrew").is_none() || jv::as_str(f.get("footScrew")).and_then(nut).is_none() {
            return p("hardware.err.clamp_screw");
        }
        let dk = jv::n(&gm, "dk");
        if g("width") < dk + 2.0 * g("wall") - 1e-9 {
            return pv("hardware.err.clamp_foot", vec![("min", r6(dk + 2.0 * g("wall")))]);
        }
    }
    if is_true(f, "slots") { slots_problem(f) } else { None }
}
/// `clampFacts(f)`: the note Properties shows.
pub fn clamp_facts(f: &Value) -> Value {
    let style = jv::s(f, "clampStyle");
    if style == "strap" {
        let mut s = strap_geometry(f);
        let (x0, x1, plate) = (jv::n(&s, "x0"), jv::n(&s, "x1"), jv::n(&s, "plateT"));
        let high = plate + js::max(jv::n(&s, "ri") + jv::n(&s, "Ro"), jv::n(&s, "ri2") + jv::n(&s, "Ro2"));
        jv::set(&mut s, "ringId", nv(n(f, "pipe") + n(f, "play")));
        jv::set(&mut s, "long", nv(x1 - x0));
        jv::set(&mut s, "high", nv(high));
        if jv::n(&s, "apart") != 0.0 {
            jv::set(&mut s, "ringId2", nv(n(f, "pipe2") + n(f, "play")));
        }
        let total = js::f(jv::arr(s.get("holesX")).len()) * jv::n(&s, "screws");
        jv::set(&mut s, "total", nv(total));
        return s;
    }
    if style == "pclip" {
        let mut pc = pclip_geometry(f);
        jv::set(&mut pc, "ringId", nv(n(f, "pipe") + n(f, "play")));
        let od = 2.0 * jv::n(&pc, "Ro");
        jv::set(&mut pc, "ringOd", nv(od));
        return pc;
    }
    let mut g = clamp_geometry(f);
    let two = clamp_second(f);
    let bore = if is_true(f, "slots") && n(f, "slotPitch") > 0.0 && n(f, "slotW") > 0.0 {
        Some(slot_places(f, jv::n(&g, "ri"), jv::n(&g, "Ro")))
    } else {
        None
    };
    // a key whose value is `undefined` in the JS is not written (JSON drops it)
    if let Some(v) = f.get("screw") {
        jv::set(&mut g, "screw", v.clone());
    }
    if let Some(x) = jv::as_str(f.get("screw")).and_then(nut) {
        jv::set(&mut g, "nutT", nv(x.1));
    }
    jv::set(&mut g, "ringId", nv(n(f, "pipe") + n(f, "play")));
    let od = 2.0 * jv::n(&g, "Ro");
    jv::set(&mut g, "ringOd", nv(od));
    if let Some(v) = f.get("pieces") {
        jv::set(&mut g, "pieces", v.clone());
    }
    if let Some(b) = bore {
        jv::set(&mut g, "slotCount", nv(jv::n(&b, "count")));
        jv::set(&mut g, "slotSpacing", nv(jv::n(&b, "pitch")));
        let c2 = match &two {
            Some(t2) => {
                let g2 = t2.get("g2").cloned().unwrap_or(Value::Null);
                jv::n(&slot_places(f, jv::n(&g2, "ri"), jv::n(&g2, "Ro")), "count")
            }
            None => 0.0,
        };
        jv::set(&mut g, "slotCount2", nv(c2));
    }
    if let Some(t2) = &two {
        jv::set(&mut g, "ringId2", nv(n(f, "pipe2") + n(f, "play")));
        jv::set(&mut g, "apart", nv(jv::n(t2, "apart")));
        jv::set(&mut g, "total", nv(if n(f, "screws") > 0.0 { n(f, "screws") } else { 1.0 }));
    }
    g
}
/// `handleGeometry(f)`.
pub fn handle_geometry(f: &Value) -> Value {
    let g = |k: &str| n(f, k);
    let c = g("clearance");
    let b = g("bar");
    let d = c + b;
    let z0 = if jv::s(f, "mount") == "recess" { -d } else { 0.0 };
    let w2 = g("width") / 2.0;
    let lug_h = g("wall");
    let lt = b / 2.0 + lug_h;
    let yb = -(lt + c);
    jv::obj(vec![
        ("c", nv(c)),
        ("b", nv(b)),
        ("D", nv(d)),
        ("z0", nv(z0)),
        ("W2", nv(w2)),
        ("zc", nv(z0 + c + b / 2.0)),
        ("lugH", nv(lug_h)),
        ("Lt", nv(lt)),
        ("lugW", nv(0.6 * b)),
        ("yb", nv(yb)),
        ("eyeWall", nv(b / 2.0 - g("pin") / 2.0 - c)),
        ("postX", nv(w2 + b + c)),
        ("outerX", nv(w2 + 2.0 * b + c)),
        ("yMin", nv(yb - b)),
        ("yMax", nv(g("gripLen"))),
        ("upright", nv(z0 + c + b / 2.0 + g("gripLen"))),
    ])
}
fn handle_problem(f: &Value) -> Option<Problem> {
    let g = |k: &str| n(f, k);
    if !(pos(g("width")) && pos(g("gripLen")) && pos(g("bar")) && pos(g("pin")) && nn(g("clearance")) && nn(g("notch"))) {
        return p("hardware.err.positive");
    }
    if !is_in(f, "mount", &HANDLE_MOUNTS) {
        return p("hardware.err.kind");
    }
    if jv::s(f, "op") == "cut" {
        return p("hardware.err.handle_cut");
    }
    if g("clearance") < HANDLE_LEAST_CLEARANCE - 1e-9 {
        return pv("hardware.err.handle_clearance", vec![("min", HANDLE_LEAST_CLEARANCE)]);
    }
    if g("pin") < HANDLE_LEAST_PIN - 1e-9 {
        return pv("hardware.err.handle_pin", vec![("min", HANDLE_LEAST_PIN)]);
    }
    let gm = handle_geometry(f);
    if jv::n(&gm, "eyeWall") < g("wall") - 1e-9 {
        return pv("hardware.err.handle_eye", vec![("min", r6(g("pin") + 2.0 * g("clearance") + 2.0 * g("wall")))]);
    }
    if g("gripLen") < 2.0 * g("bar") {
        return pv("hardware.err.handle_fold", vec![("min", r6(2.0 * g("bar")))]);
    }
    None
}
/// `handleFacts(f)`: overall size folded, height upright, recess depth.
pub fn handle_facts(f: &Value) -> Value {
    let mut g = handle_geometry(f);
    let (b, c, lug_h, d) = (jv::n(&g, "b"), jv::n(&g, "c"), jv::n(&g, "lugH"), jv::n(&g, "D"));
    let (x, y) = (2.0 * jv::n(&g, "outerX"), jv::n(&g, "yMax") - jv::n(&g, "yMin"));
    jv::set(&mut g, "x", nv(x));
    jv::set(&mut g, "y", nv(y));
    jv::set(&mut g, "depth", nv(if jv::s(f, "mount") == "recess" { d } else { 0.0 }));
    jv::set(&mut g, "height", nv(n(f, "gripLen") + b / 2.0 + c + lug_h * 0.0));
    g
}

/// A refusal the modules of the 0.16 kinds answer (`[key, values]`) as a [`Problem`].
fn own_problem(r: Option<(&'static str, Value)>) -> Option<Problem> {
    let (key, vars) = r?;
    let names: [&'static str; 24] = [
        "min", "max", "w", "h", "d", "t", "c", "e", "a", "l", "r", "m", "fit", "wall", "gap", "need", "has", "depth", "end", "size", "deg",
        "thin", "screw", "lo",
    ];
    let mut out: Vec<(&'static str, Value)> = Vec::new();
    if let Some(m) = vars.as_object() {
        for nm in names.iter().copied().chain(["hi", "inner"]) {
            if let Some(x) = m.get(nm) {
                out.push((nm, x.clone()));
            }
        }
    }
    Some(Problem { key, vars: out })
}

// ---------------------------------------------------------------- the refusal of a feature
/// `hardwareProblem(f)`: `[message key, values]` when the sizes cannot make the hardware, else `None`. `Err` for a kind (or a
/// part of the open box) that stands on a module this tree lacks.
pub fn hardware_problem(f: &Value) -> Result<Option<Problem>, Unported> {
    if !is_hardware_kind(jv::s(f, "kind")) {
        return Ok(p("hardware.err.kind"));
    }
    if !pos(n(f, "wall")) || !nn(n(f, "gap")) {
        return Ok(p("hardware.err.positive"));
    }
    let kind = jv::s(f, "kind");
    Ok(match kind {
        "clamp" => clamp_problem(f),
        "handle" => handle_problem(f),
        "cableclip" => cableclip_problem(f),
        "magnetpocket" => magnet_problem(f),
        "honeypanel" => honey_problem(f),
        "openbox" => return openbox_problem(f),
        "knob" => knob_problem(f),
        "bracket" => bracket_problem(f),
        "hook" => hook_problem(f),
        "bearing" => bearing_problem(f),
        "spline" => spline_problem(f),
        "standoff" => standoff_problem(f),
        "clip" => clip_problem(f),
        "hinge" => hinge_problem(f),
        "plainbearing" => own_problem(crate::plainbearing::plain_problem(f)),
        "tray" => own_problem(crate::tray::tray_problem(f)),
        "drawerbox" => own_problem(crate::drawerbox::drawer_problem(f)),
        "adapter" => own_problem(crate::adapter::adapter_problem(f)),
        "slotback" | "wallpeg" | "slotpeg" => {
            if !is_in(f, "op", if kind == "slotback" { &["cut"] } else { &["add", "new"] }) {
                p("hardware.err.mount_op")
            } else {
                own_problem(match kind {
                    "slotback" => crate::slotback::slotback_problem(f),
                    "wallpeg" => crate::slotback::wallpeg_problem(f),
                    _ => crate::slotpeg::slot_peg_problem(f),
                })
            }
        }
        other => return Err(Unported(format!("hardwareProblem({other}): the kind's refusals are in another module"))),
    })
}

// ---------------------------------------------------------------- reading a file
/// Why a hardware could not be read: a file's own fault (the JS throws the text), or a kind this tree cannot build the defaults of.
#[derive(Clone, Debug, PartialEq)]
pub enum ReadError {
    Bad(String),
    Unported(Unported),
}
fn strap_default(k: &str) -> Value {
    match k {
        "earLen" => nv(12.0),
        "cbore" => false.into(),
        _ => nv(0.0),
    }
}
const WALLMOUNT_KINDS_L: [&str; 8] = ["keyhole", "cleat", "adhesive", "zipslot", "zipanchor", "boardpegs", "boardjoiner", "boardpanel"];
const FANPLATE_KINDS_L: [&str; 3] = ["fanmount", "fanblank", "monitorplate"];
const CABLE_KINDS_L: [&str; 2] = ["cablechannel", "cablechain"];

/// `readHardware(f, g, c)`: read one hardware from a file (untrusted); `c` is part.js's reader context. The text of a refusal is the
/// JS's. A kind whose starting values are another module's reads and checks its fields, then answers [`ReadError::Unported`].
pub fn read_hardware(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), ReadError> {
    let name = js::string_of(g.get("name"));
    let need = |ok: bool, key: &str| -> Result<(), ReadError> {
        if ok { Ok(()) } else { Err(ReadError::Bad(t(key, &[("name", F::S(name.clone()))]))) }
    };
    let num = |v: Option<&Value>, lo: f64, hi: f64| jv::finite(v).is_some_and(|x| x >= lo && x <= hi);
    let undef = |k: &str| f.get(k).is_none();
    let opt = |k: &str, lo: f64, hi: f64| undef(k) || num(f.get(k), lo, hi);
    let opt_in = |k: &str, l: &[&str]| undef(k) || is_in(f, k, l);
    let opt_nin = |k: &str, l: &[f64]| undef(k) || jv::as_num(f.get(k)).is_some_and(|x| l.contains(&x));
    let opt_bool = |k: &str| undef(k) || f.get(k).is_some_and(Value::is_boolean);
    let opt_int = |k: &str, lo: f64, hi: f64| undef(k) || jv::int(f.get(k)).is_some_and(|x| x >= lo && x <= hi);
    let kind = jv::s(f, "kind");
    need(is_in(f, "kind", &HARDWARE_KINDS) || is_in(f, "kind", &EXTRA_KINDS) || kind == "spring", "hardware.file.bad.kind")?;
    need(is_in(f, "op", &HARDWARE_OPS), "model.file.bad.the_operation")?;
    if kind == "boardpegs" {
        let k = "hardware.file.bad.boardpegs";
        need(opt_in("pegStyle", &PEG_STYLES), k)?;
        need(opt_bool("lower"), k)?;
        need(opt_int("columns", 1.0, 6.0), k)?;
        for kk in ["holeD", "spacing", "boardT", "clearance", "tipH", "wireD", "width", "wall"] {
            need(opt(kk, 0.0, BIG), k)?;
        }
    }
    if kind == "boardpanel" {
        let k = "hardware.file.bad.boardpanel";
        need(opt_bool("screwHoles"), k)?;
        need(opt_in("holeMode", &BOARD_HOLE_MODES), k)?;
        need(opt_in("holeShape", &BOARD_HOLE_SHAPES), k)?;
        need(undef("screw") || jv::as_str(f.get("screw")).is_some_and(|s| screw(s).is_some()), k)?;
        for kk in [
            "width",
            "height",
            "boardT",
            "holeD",
            "spacing",
            "margin",
            "radius",
            "hole",
            "screwSpacing",
            "bossD",
            "standoff",
            "bedW",
            "bedD",
        ] {
            need(opt(kk, 0.0, BIG), k)?;
        }
    }
    if kind == "boardjoiner" {
        let k = "hardware.file.bad.boardjoiner";
        need(opt_in("joinStyle", &JOIN_STYLES), k)?;
        need(opt_int("rows", 1.0, 6.0), k)?;
        for kk in [
            "holeD",
            "spacing",
            "boardT",
            "clearance",
            "holeEdge",
            "seam",
            "thick",
            "reach",
            "length",
            "wall",
            "slotW",
            "slotH",
            "spacingUp",
        ] {
            need(opt(kk, 0.0, BIG), k)?;
        }
        need(undef("joinFor") || jv::is_str(f.get("joinFor"), "slots"), k)?;
    }
    let at_ok = jv::as_arr(f.get("at")).is_some_and(|a| a.len() == 2 && a.iter().all(|v| num(Some(v), -1e9, 1e9)));
    need(at_ok, "hardware.file.bad.at")?;
    need(opt("angle", -3600.0, 3600.0), "hardware.file.bad.at")?;
    let plane = match rd::read_plane(f.get("plane"), c, true) {
        Ok(pl) => pl,
        Err(e) => {
            return Err(ReadError::Bad(t(
                "hardware.file.bad.plane",
                &[("name", F::S(name.clone())), ("problem", F::S(js::drop_final_dot(&e)))],
            )));
        }
    };
    let defaults = hardware_defaults(kind);
    let size_k = "hardware.file.bad.size";
    let choice_k = "hardware.file.bad.choice";
    need(opt_nin("ribs", &RIB_COUNTS), size_k)?;
    for kk in ["ribT", "ribH", "ribL"] {
        need(opt(kk, 0.0, BIG), size_k)?;
    }
    need(opt("ribAngle", -3600.0, 3600.0), size_k)?;
    for kk in PULLEY_NUMBERS {
        need(opt(kk, 0.0, BIG), if kind == "pulley" { "hardware.file.bad.pulley" } else { size_k })?;
    }
    let pk = "hardware.file.bad.pulley";
    need(opt_in("toothForm", &PULLEY_FORMS), pk)?;
    need(opt_in("groove", &PULLEY_GROOVES), choice_k)?;
    need(opt_in("centre", &PULLEY_CENTRES), choice_k)?;
    need(opt_in("collar", &PULLEY_COLLARS), choice_k)?;
    need(opt("ribDraft", 0.0, 30.0), size_k)?;
    let size_list: Vec<&str> = [
        "size",
        "height",
        "depth",
        "stud",
        "studH",
        "flange",
        "flangeT",
        "fillet",
        "length",
        "width",
        "thick",
        "tip",
        "hook",
        "base",
        "clearance",
        "knuckle",
        "pin",
        "wall",
        "gap",
        "hole",
        "fluteD",
        "edgeS",
        "skirt",
        "skirtH",
        "pointW",
        "pointH",
        "bore",
        "flat",
        "boreDepth",
        "setH",
        "setD",
        "legA",
        "legB",
        "first",
        "pitch",
        "slot",
        "gussetT",
        "plateH",
        "radius",
        "armAt",
        "reach",
        "bend",
        "tipH",
        "arm",
        "lip",
        "opening",
        "od",
        "ball",
        "chamfer",
        "root",
        "toothH",
        "toothW",
        "entry",
        "hubOd",
        "hubLen",
        "cable",
        "baseT",
        "pipe",
        "play",
        "gripLen",
        "bar",
        "notch",
        "magnetD",
        "magnetH",
        "wellD",
        "wellH",
        "cover",
        "cell",
        "cellWall",
        "rim",
        "skin",
        "bottom",
        "run",
        "bed",
        "pieceLen",
        "tongue",
    ]
    .into_iter()
    .chain(WALLMOUNT_NUMBERS)
    .chain(["fanPitch", "holeD", "openD", "rib", "air"])
    .collect();
    for kk in size_list {
        if kk == "standoff" && kind == "clamp" {
            continue;
        }
        need(opt(kk, 0.0, BIG), size_k)?;
    }
    need(opt("lead", 5.0, 85.0), size_k)?;
    need(opt("ret", 20.0, 90.0), size_k)?;
    need(opt("allow", 0.0, 100.0), size_k)?;
    need(opt_int("knuckles", 3.0, 15.0), size_k)?;
    need(opt_int("holes", 0.0, 12.0), size_k)?;
    need(kind != "hook" || undef("holes") || n(f, "holes") == 1.0 || n(f, "holes") == 2.0, size_k)?;
    need(undef("shape") || is_in(f, "shape", if kind == "seatpad" { &SEAT_SHAPES } else { &HARDWARE_SHAPES }), choice_k)?;
    need(opt("draft", 0.0, 30.0), size_k)?;
    need(opt("bevel", BEVEL_MIN, BEVEL_MAX), size_k)?;
    need(opt_in("side", &CLEAT_SIDES), choice_k)?;
    need(opt_in("zipStyle", &ZIP_STYLES), choice_k)?;
    need(opt("sink", 0.0, BIG), size_k)?;
    need(opt_in("facing", &SEAT_FACINGS), choice_k)?;
    need(opt_in("facePlane", &SEAT_PLANES), choice_k)?;
    need(opt_in("faceAxis", &SEAT_AXES), choice_k)?;
    for kk in ["wallAt", "wallDir"] {
        let ok = match f.get(kk) {
            None | Some(Value::Null) => true,
            Some(v) => jv::as_arr(Some(v)).is_some_and(|a| a.len() == 3 && a.iter().all(|x| num(Some(x), -1e9, 1e9))),
        };
        need(ok, "hardware.file.bad.at")?;
    }
    need(opt_in("holeMode", &HARDWARE_HOLES), choice_k)?;
    need(opt_in("mode", &HARDWARE_MODES), choice_k)?;
    need(opt_in("relief", &HINGE_RELIEFS), choice_k)?;
    for kk in ["snap", "strip", "stripW", "nozzle", "layer"] {
        need(opt(kk, 0.0, BIG) || (kk == "strip" && kind == "wallpeg" && f.get(kk).is_some_and(Value::is_boolean)), size_k)?;
    }
    need(opt("ridge", 0.0, BIG), size_k)?;
    need(opt("fold", 1.0, 360.0), size_k)?;
    need(opt("overhang", 1.0, 89.0), size_k)?;
    need(undef("screw") || jv::as_str(f.get("screw")).is_some_and(|s| screw(s).is_some()), choice_k)?;
    need(opt_int("flutes", 6.0, 60.0), size_k)?;
    need(opt_int("lobes", 3.0, 8.0), size_k)?;
    need(opt_in("grip", &KNOB_GRIPS), choice_k)?;
    need(opt_in("edge", &KNOB_EDGES), choice_k)?;
    need(undef("shaft") || is_in(f, "shaft", if kind == "pulley" { &PULLEY_SHAFTS } else { &KNOB_SHAFTS }), choice_k)?;
    need(opt_int("splines", 4.0, 60.0), pk)?;
    need(opt_in("setScrew", &KNOB_SCREWS), choice_k)?;
    need(opt("corner", 45.0, 135.0), size_k)?;
    need(opt("gussetSize", 0.2, 1.0), size_k)?;
    need(opt_int("holesA", 0.0, 6.0), size_k)?;
    need(opt_int("holesB", 0.0, 6.0), size_k)?;
    need(
        undef("rows")
            || n(f, "rows") == 1.0
            || n(f, "rows") == 2.0
            || kind == "boardjoiner"
            || kind == "slotback"
            || (kind == "boardpegs" && matches!(f.get("rows"), Some(Value::Number(_)))),
        size_k,
    )?;
    need(opt_in("holeShape", &BRACKET_SHAPES), choice_k)?;
    need(opt_in("gusset", &BRACKET_GUSSETS), choice_k)?;
    need((kind != "bracket" && kind != "hook") || opt_in("holeMode", &BRACKET_MODES), choice_k)?;
    need(opt_in("hookShape", &HOOK_SHAPES), choice_k)?;
    need(opt_bool("catch"), choice_k)?;
    need(opt_int("balls", 0.0, 200.0), size_k)?;
    need(opt_int("teeth", 4.0, 40.0), size_k)?;
    need(undef("beltTeeth") || jv::int(f.get("beltTeeth")).is_some(), pk)?;
    need(undef("mateTeeth") || jv::int(f.get("mateTeeth")).is_some(), pk)?;
    need(opt_bool("drive"), pk)?;
    need(opt_in("driveFit", &PULLEY_DRIVE_FITS), pk)?;
    need(opt_in("beltForm", &PULLEY_BELT_FORMS), pk)?;
    need(opt_in("race", &BEARING_RACES), choice_k)?;
    need(opt_in("piece", &SPLINE_PIECES), choice_k)?;
    need(opt_int("count", 1.0, if kind == "wallpeg" { 12.0 } else { 6.0 }), size_k)?;
    if kind == "slotback" || kind == "wallpeg" {
        for kk in ["columns", "rows", "count"] {
            need(opt_int(kk, 1.0, 12.0), size_k)?;
        }
        need(
            kind != "wallpeg"
                || ((undef("strip") || f.get("strip").is_some_and(Value::is_boolean))
                    && (undef("screw") || jv::as_str(f.get("screw")).is_some_and(|s| screw(s).is_some()))),
            choice_k,
        )?;
    }
    if kind == "slotpeg" {
        need(
            (undef("legs") || n(f, "legs") == 1.0 || n(f, "legs") == 2.0)
                && opt_in("front", &crate::slotpeg::SLOTPEG_FRONTS)
                && (undef("flatSide") || f.get("flatSide").is_some_and(Value::is_boolean)),
            choice_k,
        )?;
        need(opt("pegTilt", 0.0, 90.0), size_k)?;
    }
    need(opt("mouth", 0.3, 0.95), size_k)?;
    need(opt_in("baseStyle", &CLIP_BASES), choice_k)?;
    need(opt_nin("pieces", &CLAMP_PIECES), choice_k)?;
    need(opt_in("mount", &HANDLE_MOUNTS), choice_k)?;
    need(opt_bool("foot"), choice_k)?;
    need(undef("footScrew") || jv::as_str(f.get("footScrew")).is_some_and(|s| screw(s).is_some()), choice_k)?;
    need(opt_nin("cellTurn", &CELL_TURNS), choice_k)?;
    need(opt_in("fitting", &CABLE_FITTINGS), choice_k)?;
    need(opt_bool("lid"), choice_k)?;
    need(opt_bool("followClearance"), choice_k)?;
    need(opt_int("links", 2.0, 60.0), size_k)?;
    need(opt_nin("frame", &FAN_SIZES), choice_k)?;
    need(opt_in("grille", &FAN_GRILLES), choice_k)?;
    need(opt_in("squares", &PLATE_SQUARES), choice_k)?;
    need(opt_int("guard", 0.0, 6.0), size_k)?;
    need(opt_in("tagSize", &NFC_SIZE_KEYS), choice_k)?;
    need(opt_in("tagShape", &NFC_SHAPES), choice_k)?;
    need(opt_in("spForm", &SPRING_FORMS), choice_k)?;
    for kk in [
        "spStrip", "spTurns", "spGap", "spHub", "spBore", "spTab", "spTabW", "spHole", "spPitch", "spSpan", "spEnd", "spLength",
        "spCamber", "spEye", "spOuter", "spRing", "spCurve", "spMinGap",
    ] {
        need(opt(kk, 0.0, BIG), size_k)?;
    }
    need(opt_int("spBends", 1.0, 60.0), size_k)?;
    need(opt_int("spArms", 2.0, 12.0), size_k)?;
    for kk in ["tagD", "tagT", "headroom", "metalGap"] {
        need(opt(kk, 0.0, BIG), size_k)?;
    }
    need(opt_int("coverLayers", 1.0, 100.0), size_k)?;

    let mut out = jv::obj(vec![
        ("kind", f.get("kind").cloned().unwrap_or(Value::Null)),
        ("plane", plane),
        ("at", Value::Array(jv::arr(f.get("at")).to_vec())),
        (
            "angle",
            match f.get("angle") {
                None | Some(Value::Null) => nv(0.0),
                Some(v) => v.clone(),
            },
        ),
        ("op", if kind == "magnetpocket" || kind == "nfcpocket" { sv("cut") } else { f.get("op").cloned().unwrap_or(Value::Null) }),
        ("reverse", is_true(f, "reverse").into()),
    ]);
    let take_default = |out: &mut Value, k: &str, d: &Value| {
        let v = match f.get(k) {
            None => d.clone(),
            Some(v) => v.clone(),
        };
        jv::set(out, k, v);
    };
    let mut unported: Option<Unported> = None;
    match &defaults {
        Ok(d) => {
            if let Some(m) = d.as_object() {
                for (k, dv) in m {
                    if out.get(k).is_none() {
                        take_default(&mut out, k, dv);
                    }
                }
            }
        }
        Err(e) => unported = Some(e.clone()),
    }
    // 0.15 MW.741: written only when used
    need(opt_bool("corners"), choice_k)?;
    if kind == "magnetpocket" && is_true(f, "corners") {
        need(num(f.get("cornerU"), 1e-6, BIG) && num(f.get("cornerV"), 1e-6, BIG), size_k)?;
        jv::set(&mut out, "corners", true.into());
        jv::set(&mut out, "cornerU", f.get("cornerU").cloned().unwrap_or(Value::Null));
        jv::set(&mut out, "cornerV", f.get("cornerV").cloned().unwrap_or(Value::Null));
    }
    need(opt_in("pocketShape", &["round", "hex"]), choice_k)?;
    need(opt("pocketTurn", -360.0, 360.0), size_k)?;
    if kind == "magnetpocket" && jv::is_str(f.get("pocketShape"), "hex") {
        jv::set(&mut out, "pocketShape", sv("hex"));
        if jv::truthy(f.get("pocketTurn")) {
            jv::set(&mut out, "pocketTurn", f.get("pocketTurn").cloned().unwrap_or(Value::Null));
        }
    }
    need(opt("pipe2", 0.0, BIG), size_k)?;
    need(opt_nin("screws", &CLAMP_SCREWS), size_k)?;
    if kind == "clamp" && n(f, "pipe2") > 0.0 {
        jv::set(&mut out, "pipe2", f.get("pipe2").cloned().unwrap_or(Value::Null));
    }
    if kind == "clamp" && n(f, "screws") > 1.0 {
        jv::set(&mut out, "screws", f.get("screws").cloned().unwrap_or(Value::Null));
    }
    need(opt_in("clampStyle", &CLAMP_STYLES), choice_k)?;
    let style = jv::s(f, "clampStyle");
    if kind == "clamp" && style == "strap" {
        need(opt_bool("cbore"), choice_k)?;
        for kk in ["earLen", "cboreD", "cboreDepth"] {
            need(opt(kk, 0.0, BIG), size_k)?;
        }
        jv::set(&mut out, "clampStyle", sv("strap"));
        for (kk, _) in STRAP_DEFAULTS {
            take_default(&mut out, kk, &strap_default(kk));
        }
    }
    if kind == "clamp" && style == "pclip" {
        need(!pclip_strays(f), "hardware.file.bad.pclip")?;
        need(opt("earLen", 0.0, BIG), size_k)?;
        jv::set(&mut out, "clampStyle", sv("pclip"));
        jv::set(&mut out, "earLen", if undef("earLen") { nv(PCLIP_EAR) } else { f.get("earLen").cloned().unwrap_or(Value::Null) });
    }
    if kind == "clamp" && style == "strap" && f.get("standoff").is_some() && jv::as_num(f.get("standoff")).is_none() {
        need(f.get("standoff").is_some_and(Value::is_boolean), choice_k)?;
        need(opt("standoffT", 0.0, BIG), size_k)?;
        if is_true(f, "standoff") {
            jv::set(&mut out, "standoff", true.into());
            let t_ = match f.get("standoffT") {
                None | Some(Value::Null) => nv(STANDOFF_DEFAULT_T),
                Some(v) => v.clone(),
            };
            jv::set(&mut out, "standoffT", t_);
        }
    }
    if kind == "clamp" && style != "strap" && f.get("slots").is_some() {
        need(f.get("slots").is_some_and(Value::is_boolean), choice_k)?;
        for (kk, _) in SLOT_BORE_DEFAULTS {
            need(opt(kk, 0.0, BIG), size_k)?;
        }
        if is_true(f, "slots") {
            jv::set(&mut out, "slots", true.into());
            for (kk, dv) in SLOT_BORE_DEFAULTS {
                let v = match f.get(kk) {
                    None | Some(Value::Null) => nv(dv),
                    Some(v) => v.clone(),
                };
                jv::set(&mut out, kk, v);
            }
        }
    }
    if kind == "cablechain" && is_true(f, "followClearance") {
        jv::set(&mut out, "followClearance", true.into());
    }
    if kind == "pulley" && jv::s(f, "groove") == "teeth" && jv::s(f, "toothForm") == "curved" {
        need(undef("profile") || jv::is_str(f.get("profile"), "typed") || is_in(f, "profile", &PULLEY_PROFILE_KEYS), pk)?;
    }
    if kind == "seatpad" && !jv::nullish(f.get("bumper")) {
        need(is_in(f, "bumper", &BUMPER_KEYS), choice_k)?;
        need(opt("proud", 0.0, BIG), size_k)?;
        need(opt_bool("printedPad"), choice_k)?;
    }
    // 0.15: slots, tongues and the box's extras are written only when used
    let size = |v: Option<&Value>| num(v, 0.0, BIG);
    need(opt_in("boardHoles", &BOARD_HOLE_KINDS), choice_k)?;
    // a defaults table taken as a `take`: each number is checked
    let take_checked = |out: &mut Value, tbl: &[(&str, Value)]| -> Result<(), ReadError> {
        for (kk, dv) in tbl {
            let v = match f.get(kk) {
                None => dv.clone(),
                Some(v) => v.clone(),
            };
            if dv.is_number() {
                need(size(Some(&v)), size_k)?;
            }
            jv::set(out, kk, v);
        }
        Ok(())
    };
    if kind == "boardpanel" && jv::s(f, "boardHoles") == "slot" {
        take_checked(&mut out, &[("slotW", nv(5.0)), ("slotH", nv(15.0)), ("spacingUp", nv(40.0))])?;
    }
    if kind == "boardjoiner" && jv::s(f, "joinFor") == "slots" {
        take_checked(&mut out, &[("slotW", nv(5.0)), ("slotH", nv(15.0)), ("spacingUp", nv(40.0))])?;
    }
    if kind == "boardpegs" && jv::s(f, "pegStyle") == "slots" {
        take_checked(
            &mut out,
            &[
                ("slotW", nv(5.0)),
                ("slotH", nv(15.0)),
                ("tongueT", nv(4.6)),
                ("tongueW", nv(8.0)),
                ("turnL", nv(6.0)),
                ("turnDir", sv("down")),
                ("spacingUp", nv(40.0)),
            ],
        )?;
        need(jv::as_str(out.get("turnDir")).is_some_and(|s| TURN_DIRS.contains(&s)), choice_k)?;
    }
    if kind == "openbox" {
        // readOpenboxExtras(f, out, choice, size)
        need(undef("boxShape") || is_in(f, "boxShape", &BOX_OUTLINES), choice_k)?;
        for kk in ["labelOn", "gripOn"] {
            need(opt_bool(kk), choice_k)?;
        }
        for kk in BOX_NUMBERS {
            need(undef(kk) || size(f.get(kk)), choice_k)?; // readOpenboxExtras is handed `choice` as its `need`
        }
        let take = |out: &mut Value, tbl: &[(&str, Value)]| {
            for (kk, dv) in tbl {
                let v = match f.get(kk) {
                    None => dv.clone(),
                    Some(v) => v.clone(),
                };
                jv::set(out, kk, v);
            }
        };
        let walls = ["front", "back", "left", "right"];
        if jv::s(f, "boxShape") == "round" {
            jv::set(&mut out, "boxShape", sv("round"));
            take(&mut out, &[("boxD", nv(70.0)), ("boxFlat", nv(50.0))]);
        }
        if is_true(f, "labelOn") {
            jv::set(&mut out, "labelOn", true.into());
            take(&mut out, &[("labelWall", sv("front")), ("labelW", nv(50.0)), ("labelH", nv(20.0)), ("labelT", nv(0.3))]);
            need(jv::as_str(out.get("labelWall")).is_some_and(|s| walls.contains(&s)), choice_k)?;
        }
        if is_true(f, "gripOn") {
            jv::set(&mut out, "gripOn", true.into());
            take(&mut out, &[("gripWall", sv("front")), ("gripW", nv(30.0)), ("gripD", nv(12.0))]);
            need(jv::as_str(out.get("gripWall")).is_some_and(|s| walls.contains(&s)), choice_k)?;
        }
    }
    if kind == "drawerbox" {
        need(crate::drawerbox::read_drawer(f, &mut out, &size).is_some(), choice_k)?;
    }
    if kind == "tray" {
        need(crate::tray::read_tray(f, &mut out, &size).is_some(), choice_k)?;
    }
    if kind == "adapter" {
        need(crate::adapter::read_adapter(f, &mut out, &size).is_some(), "hardware.file.bad.adapter")?;
    }
    if let Some(u) = unported {
        return Err(ReadError::Unported(u));
    }
    if let (Some(go), Some(oo)) = (g.as_object_mut(), out.as_object()) {
        for (k, v) in oo {
            go.insert(k.clone(), v.clone());
        }
    }
    Ok(())
}

/// `hardwareDeps(f, nameFeatures)`: feature ids a hardware depends on (the face it stands on).
pub fn hardware_deps(f: &Value) -> Vec<String> {
    if jv::s(f, "type") != "hardware" {
        return Vec::new();
    }
    let Some(plane) = f.get("plane").filter(|pl| jv::truthy(Some(pl))) else { return Vec::new() };
    let mut d: Vec<String> = Vec::new();
    if jv::is_str(plane.get("kind"), "face") {
        d.push(js::string_of(plane.get("feature")));
        if let Some(nm) = plane.get("name").filter(|x| jv::truthy(Some(x))) {
            for x in crate::re::name_features(&js::string_of(Some(nm))) {
                if !d.iter().any(|y| *y == x) {
                    d.push(x);
                }
            }
        }
    }
    d
}

fn any_hardware(part: &Value, pred: impl Fn(&Value) -> bool) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::s(f, "type") == "hardware" && pred(f))
}
/// `usesHardware(part)`.
pub fn uses_hardware(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::s(f, "type") == "hardware")
}
/// `usesCableParts(part)`.
pub fn uses_cable_parts(part: &Value) -> bool {
    any_hardware(part, |f| CABLE_KINDS_L.contains(&jv::s(f, "kind")))
}
/// `usesBearingSpline(part)`.
pub fn uses_bearing_spline(part: &Value) -> bool {
    any_hardware(part, |f| matches!(jv::s(f, "kind"), "bearing" | "spline"))
}
/// `usesHingeModes(part)`.
pub fn uses_hinge_modes(part: &Value) -> bool {
    any_hardware(part, |f| jv::s(f, "kind") == "hinge" && matches!(jv::s(f, "mode"), "clickon" | "living"))
}
/// `usesHardware187(part)`.
pub fn uses_hardware_187(part: &Value) -> bool {
    any_hardware(part, |f| matches!(jv::s(f, "kind"), "cableclip" | "magnetpocket" | "honeypanel" | "openbox"))
}
/// `usesWallmount(part)`.
pub fn uses_wallmount(part: &Value) -> bool {
    any_hardware(part, |f| WALLMOUNT_KINDS_L.contains(&jv::s(f, "kind")))
}
/// `usesSlotsBoxExtras(part)`.
pub fn uses_slots_box_extras(part: &Value) -> bool {
    any_hardware(part, |f| {
        let k = jv::s(f, "kind");
        (k == "boardpanel" && jv::s(f, "boardHoles") == "slot")
            || (k == "boardpegs" && jv::s(f, "pegStyle") == "slots")
            || (k == "boardjoiner" && jv::s(f, "joinFor") == "slots")
            || (k == "openbox" && (jv::s(f, "boxShape") == "round" || is_true(f, "labelOn") || is_true(f, "gripOn")))
    })
}
/// `usesSeatpad(part)`.
pub fn uses_seatpad(part: &Value) -> bool {
    any_hardware(part, |f| jv::s(f, "kind") == "seatpad")
}
/// `usesFanPlate(part)`.
pub fn uses_fan_plate(part: &Value) -> bool {
    any_hardware(part, |f| FANPLATE_KINDS_L.contains(&jv::s(f, "kind")))
}
/// `usesHardware459(part)`: the pipe clamp and the folding handle.
pub fn uses_hardware_459(part: &Value) -> bool {
    any_hardware(part, |f| matches!(jv::s(f, "kind"), "clamp" | "handle"))
}
/// `usesCornersNutPipes(part)`.
pub fn uses_corners_nut_pipes(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| {
        let ty = jv::s(f, "type");
        let k = jv::s(f, "kind");
        (ty == "hole" && (is_true(f, "corners") || is_true(f, "nutThin") || n(f, "nutSink") > 0.0 || jv::truthy(f.get("nutSlot"))))
            || (ty == "hardware"
                && ((k == "magnetpocket" && is_true(f, "corners")) || (k == "clamp" && (n(f, "pipe2") > 0.0 || n(f, "screws") > 1.0))))
    })
}
/// `usesWallStrap(part)`.
pub fn uses_wall_strap(part: &Value) -> bool {
    any_hardware(part, |f| jv::s(f, "kind") == "clamp" && jv::s(f, "clampStyle") == "strap")
}
/// `usesBandClip(part)`.
pub fn uses_band_clip(part: &Value) -> bool {
    any_hardware(part, |f| jv::s(f, "kind") == "clamp" && jv::s(f, "clampStyle") == "pclip")
}
/// `usesClampPlateSlots(part)`.
pub fn uses_clamp_plate_slots(part: &Value) -> bool {
    any_hardware(part, |f| {
        jv::s(f, "kind") == "clamp"
            && if jv::s(f, "clampStyle") == "strap" {
                is_true(f, "standoff") || n(f, "screws") > 1.0 || n(f, "pipe2") > 0.0
            } else {
                is_true(f, "slots")
            }
    })
}
