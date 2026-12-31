//! frame-drives.js (0.16 MW.1174, 0.17.0): a belt drive or a pair of gears added on a member of a slotted-profile frame. A drive is an
//! ordinary step of its own after the frame: a Printed hardware pulley with Belt drive on, or a spur Gear with Pair on, as a new body on
//! one of the member's long faces (`weldment.js` names them and gives each a frame whose origin is the piece's start and whose x axis
//! runs along the member, so `at` is `[distance, 0]`). The panel and the dialog are `frame-drives-ui.js` (UI).

use crate::gear::gear_defaults;
use crate::gear_math::gear_problem;
use crate::hardware::{Problem, Unported, hardware_defaults, hardware_problem};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::pulley::{belt_facts, pulley_groove_switch};
use serde_json::{Value, json};

/// Our own starting belt width (mm).
pub const BELT_WIDE: f64 = 6.0;
pub const BELT_START: Drive = Drive { module: f64::NAN, teeth: 20.0, mate_teeth: 20.0, pitch: 2.0, centre: 100.0, width: f64::NAN };
pub const GEAR_START: Drive = Drive { module: 1.0, teeth: 20.0, mate_teeth: 40.0, pitch: f64::NAN, centre: f64::NAN, width: 8.0 };
const EPS: f64 = 1e-6;

/// The numbers of a drive (`NaN` = absent).
#[derive(Clone, Copy, Debug)]
pub struct Drive {
    pub module: f64,
    pub teeth: f64,
    pub mate_teeth: f64,
    pub pitch: f64,
    pub centre: f64,
    pub width: f64,
}

/// `trim(v, 3)`: `String(+Number(v).toFixed(3))`.
fn trim(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}

/// `Number(v)` for the values a drive row holds.
fn number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::String(s)) => js::str_num(s),
        Some(x) => jv::as_num(Some(x)).unwrap_or(f64::NAN),
    }
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = v.and_then(Value::as_array);
    let g = |i: usize| a.and_then(|a| a.get(i)).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn at<'a>(v: Option<&'a Value>, i: usize) -> Option<&'a Value> {
    v.and_then(Value::as_array).and_then(|a| a.get(i))
}

/// `faceList(info, i)`: the faces of member `i` (0-based), the outer one first.
pub fn face_list(info: &Value, i: usize) -> Vec<Value> {
    let mut l: Vec<Value> = at(info.get("drive").and_then(|d| d.get("faces")), i).and_then(Value::as_array).cloned().unwrap_or_default();
    l.sort_by_key(|f| std::cmp::Reverse(jv::truthy(f.get("outer"))));
    l
}

/// How far a drive reaches past its first and second wheel's centre, and the distance between the centres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub centre: f64,
    pub r1: f64,
    pub r2: f64,
}
impl Reach {
    pub fn to_json(&self) -> Value {
        json!({"centre": jv::num(self.centre), "r1": jv::num(self.r1), "r2": jv::num(self.r2)})
    }
}

/// `driveReach(kind, n)`.
pub fn drive_reach(kind: &str, n: &Drive) -> Reach {
    if kind == "gear" {
        return Reach {
            centre: n.module * (n.teeth + n.mate_teeth) / 2.0,
            r1: n.module * (n.teeth + 2.0) / 2.0,
            r2: n.module * (n.mate_teeth + 2.0) / 2.0,
        };
    }
    let r = |z: f64| z * n.pitch / (2.0 * std::f64::consts::PI) + 1.5; // pitch radius and the belt's thickness
    Reach {
        centre: whole_centre(n.teeth, n.mate_teeth, n.pitch, if n.centre.is_nan() { BELT_START.centre } else { n.centre }),
        r1: r(n.teeth),
        r2: r(n.mate_teeth),
    }
}

/// `longestCentre(info, i, distance, r2)`: the longest distance between the centres that fits from `distance` to the member's end (0 when
/// none does).
pub fn longest_centre(info: &Value, i: usize, distance: f64, r2: f64) -> f64 {
    let l = number(at(info.get("members"), i).and_then(|m| m.get("length")));
    let l = if l.is_nan() || l == 0.0 { 0.0 } else { l };
    js::max(0.0, l - distance - r2)
}

/// `wholeCentre(teeth, mateTeeth, pitch, want)`: the distance between the centres a whole belt allows nearest to `want`.
pub fn whole_centre(teeth: f64, mate_teeth: f64, pitch: f64, want: f64) -> f64 {
    let b = belt_facts(
        &json!({"beltTeeth": jv::num(teeth), "mateTeeth": jv::num(mate_teeth), "beltPitch": jv::num(pitch), "centreDist": jv::num(want)}),
    );
    if jv::truthy(Some(&b)) && !jv::truthy(b.get("why")) { jv::as_num(b.get("centre")).unwrap_or(f64::NAN) } else { want }
}

/// `coverAt(info, i, face, from, to)`: whether a joint piece or a panel lies on this face between `from` and `to` (mm from the piece's
/// start). Warning codes.
pub fn cover_at(info: &Value, i: usize, face: &Value, from: f64, to: f64) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mem = at(info.get("members"), i);
    let l = number(mem.and_then(|m| m.get("length")));
    let (d, fo) = (p3(face.get("x")), p3(face.get("o")));
    let along = |p: [f64; 3]| d[0] * (p[0] - fo[0]) + d[1] * (p[1] - fo[1]) + d[2] * (p[2] - fo[2]);
    let meets = |a: f64, b: f64| js::min(to, b) - js::max(from, a) > EPS;
    let sec = {
        let disp = js::str_of(info.get("display"));
        let digits: String = disp.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
        let v = js::str_num(&digits);
        if v.is_nan() || v == 0.0 { 20.0 } else { v }
    };
    let fnorm = p3(face.get("n"));
    let (ma, mb) = (p3(mem.and_then(|m| m.get("a"))), p3(mem.and_then(|m| m.get("b"))));
    for q in jv::arr(info.get("panels")) {
        let has = q.get("members").and_then(Value::as_array).is_some_and(|m| m.iter().any(|x| x.as_f64() == Some(i as f64)));
        if !has {
            continue;
        }
        // the panel fills its bay: it lies on the member's faces that look at its centre, within the slot
        let c = p3(q.get("centre"));
        let toward: f64 = (0..3).fold(0.0, |s, k| s + fnorm[k] * (c[k] - (ma[k] + mb[k]) / 2.0));
        if toward > EPS && meets(0.0, l) {
            out.push("panel");
            break;
        }
    }
    for j in jv::arr(info.get("joints")) {
        let (ja, jb) = (jv::as_num(j.get("a")), jv::as_num(j.get("b")));
        let me = Some(i as f64);
        if (ja != me && jb != me) || jv::is_str(j.get("type"), "none") || jv::is_str(j.get("type"), "hidden") {
            continue;
        }
        let key = js::str_of(j.get("key"));
        let first = key.split('/').next().unwrap_or("");
        let pv: Vec<f64> = first.split(',').map(js::str_num).collect();
        let g = |k: usize| pv.get(k).copied().unwrap_or(f64::NAN);
        let p = [g(0), g(1), g(2)];
        let s = along(p);
        let oi = if ja == me { jb } else { ja };
        let other = oi.and_then(|x| usize::try_from(x as i64).ok()).and_then(|x| at(info.get("members"), x));
        let far = |q: [f64; 3]| js::hypot3(q[0] - p[0], q[1] - p[1], q[2] - p[2]);
        let (oa, ob) = (p3(other.and_then(|m| m.get("a"))), p3(other.and_then(|m| m.get("b"))));
        let end = if far(oa) > far(ob) { oa } else { ob };
        let fe = far(end);
        let toward = (0..3).fold(0.0, |v, k| v + fnorm[k] * (end[k] - p[k])) / if fe.is_nan() || fe == 0.0 { 1.0 } else { fe };
        // a bracket sits in the inside of the corner; an end fastener's screw comes in from the through member's far side
        let covers = if jv::is_str(j.get("type"), "bracket") { toward > 0.9 } else { ja == me && toward < -0.9 };
        if covers && meets(s - 2.5 * sec, s + 2.5 * sec) {
            out.push("connector");
            break;
        }
    }
    out
}

/// `driveSpot(info, i, distance, dir, reach)`: where a drive step goes: member `i` (0-based), `distance` mm from the piece's start, on
/// face `dir` ('+u' ...), reaching `reach` (`driveReach`). `{ plane, at, angle, warnings }` or
/// `{ error: 'no_face' | 'past_end' | 'too_long', length, longest }`.
pub fn drive_spot(info: &Value, i: usize, distance: f64, dir: &str, reach: Option<&Reach>) -> Value {
    let face = at(info.get("drive").and_then(|d| d.get("faces")), i)
        .and_then(Value::as_array)
        .and_then(|l| l.iter().find(|c| jv::is_str(c.get("dir"), dir)));
    let mem = at(info.get("members"), i);
    let (Some(face), Some(mem)) = (face, mem) else { return json!({"error": "no_face"}) };
    let l = number(mem.get("length"));
    if !(distance.is_finite() && distance >= 0.0 && distance <= l + EPS) {
        return json!({"error": "past_end", "length": jv::num(l)});
    }
    if let Some(r) = reach.filter(|r| distance + r.centre + r.r2 > l + EPS) {
        return json!({"error": "too_long", "length": jv::num(l), "longest": jv::num(longest_centre(info, i, distance, r.r2))});
    }
    let feature = info.get("drive").and_then(|d| d.get("feature")).cloned().unwrap_or(Value::Null);
    let to = reach.map_or(distance, |r| distance + r.centre + r.r2);
    let warnings = cover_at(info, i, face, distance - reach.map_or(0.0, |r| r.r1), to);
    json!({
        "plane": {"kind": "face", "feature": feature, "face": "side", "entity": format!("{}~", js::str_of(face.get("entity")))},
        "at": [jv::num(distance), 0], "angle": 0, "warnings": warnings,
    })
}

fn place(g: &mut Value, spot: &Value) {
    jv::set(g, "op", json!("new"));
    jv::set(g, "plane", spot.get("plane").cloned().unwrap_or(Value::Null));
    jv::set(g, "at", spot.get("at").cloned().unwrap_or(Value::Null));
    jv::set(g, "angle", spot.get("angle").cloned().unwrap_or(Value::Null));
}

/// `newBeltDrive(spot, n)`: the props of the pulley step. `Err` when the pulley's starting values are not ported.
pub fn new_belt_drive(spot: &Value, n: &Drive) -> Result<Value, Unported> {
    let mut g = hardware_defaults("pulley")?;
    jv::set(&mut g, "kind", json!("pulley"));
    pulley_groove_switch(&mut g, "teeth");
    let tooth = jv::n(&g, "toothFit");
    jv::set(&mut g, "beltTeeth", jv::num(n.teeth));
    jv::set(&mut g, "mateTeeth", jv::num(n.mate_teeth));
    jv::set(&mut g, "beltPitch", jv::num(n.pitch));
    jv::set(&mut g, "centreDist", jv::num(n.centre));
    jv::set(&mut g, "driveFit", json!("belt"));
    jv::set(&mut g, "drive", json!(true));
    jv::set(&mut g, "width", jv::num(js::fixed_num(BELT_WIDE + 2.0 * tooth, 3)));
    place(&mut g, spot);
    Ok(g)
}

/// `newGearPair(spot, n)`: the props of the gear step.
pub fn new_gear_pair(spot: &Value, n: &Drive) -> Value {
    let mut g = gear_defaults("spur");
    // 0.16 MW.1116: the 0.17.0 starting values also carry the spline count and root; `gear_defaults` is the 0.14 set
    jv::set(&mut g, "splines", json!(25));
    let root = js::fixed_num(0.9 * jv::n(&g, "bore"), 4);
    jv::set(&mut g, "splineRoot", jv::num(root));
    jv::set(&mut g, "module", jv::num(n.module));
    jv::set(&mut g, "teeth", jv::num(n.teeth));
    jv::set(&mut g, "mate", jv::num(n.mate_teeth));
    jv::set(&mut g, "width", jv::num(n.width));
    jv::set(&mut g, "bore", json!(5));
    jv::set(&mut g, "pair", json!(true));
    place(&mut g, spot);
    jv::set(&mut g, "op", json!("add")); // the mesh kernel keeps one solid: the gap keeps them apart from the member
    g
}

fn words(p: &Problem) -> String {
    let vars: Vec<(&str, F)> =
        p.vars.iter().map(|(k, v)| (*k, if let Some(x) = v.as_f64() { F::N(x) } else { F::S(js::str_of(Some(v))) })).collect();
    t(p.key, &vars)
}

/// `driveProblem(kind, props)`: what the step's own check refuses, in words, or an empty string. `Err` for a hardware kind that is not ported.
pub fn drive_problem(kind: &str, props: &Value) -> Result<String, Unported> {
    if kind == "gear" {
        let mut mate = props.clone();
        jv::set(&mut mate, "teeth", props.get("mate").cloned().unwrap_or(Value::Null));
        let bad = gear_problem(props).or_else(|| gear_problem(&mate));
        return Ok(bad.map_or_else(String::new, |p| words(&p)));
    }
    Ok(hardware_problem(props)?.map_or_else(String::new, |p| words(&p)))
}

/// `driveSizeText(r)`: a drive row's sizes in words, for the cut list's table, its CSV and the table on a drawing.
pub fn drive_size_text(r: &Value) -> String {
    let s = r.get("size").cloned().unwrap_or(Value::Null);
    let w = |k: &str, v: String| t(&format!("weld.drive.size.{k}"), &[("v", F::S(v))]);
    let has = |k: &str| s.get(k).is_some();
    let g = |k: &str| s.get(k);
    let mut out: Vec<String> = Vec::new();
    if has("module") {
        out.push(w("module", trim(number(g("module")))));
    }
    if has("teeth") {
        out.push(w("teeth", js::str_of(g("teeth"))));
    }
    if has("starts") {
        out.push(w("starts", js::str_of(g("starts"))));
    }
    if has("od") {
        out.push(w("outside", trim(number(g("od")))));
    }
    if has("pitch") {
        out.push(w("pitch", trim(number(g("pitch")))));
    }
    if has("length") {
        out.push(w("long", js::to_fixed(number(g("length")), 1)));
    }
    if has("width") {
        out.push(w("wide", trim(number(g("width")))));
    }
    if has("bore") {
        out.push(w("bore", trim(number(g("bore")))));
    }
    if has("seat") {
        out.push(w("seat", trim(number(g("seat")))));
    }
    out.retain(|x| !x.is_empty());
    out.join(", ")
}
