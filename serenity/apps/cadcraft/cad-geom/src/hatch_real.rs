//! hatch-real.js (CadCraft 0.17.0, 0.12 PLAN2D.6 part 4): brick and timber hatches at real size.
//!
//! The pattern is built from sizes in the DRAWING'S UNITS (a brick 225 long in a millimeter drawing, 8.858 in an inch one), not from a
//! scale factor: the hatch carries the finished lines as `patdef` with pscale 1, plus the sizes in extended data (CADCRAFT_PATREAL) so
//! they can be edited later. Files keep it as an ordinary pattern hatch (the real lines) with the sizes in the xdata.
//!
//! Brick: length and height are the coursing module (the brick plus one joint). joint > 0 draws each brick as an outline with a gap of
//! that width; joint 0 draws single joint lines. Timber: the sequence runs gap, board, gap, board ... across the pattern's lines and
//! repeats (an odd count is repeated twice so gaps and boards keep their roles); a board is drawn by its two edges.
//!
//! [`default_real`], [`clean_real`], [`real_lines`], [`real_name`], [`real_props`], [`real_of`], [`with_real`].
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::entity::{Entity, Geo, Obj, num};
use cc_cad::js;
use serde_json::Value;

pub const REAL_APP: &str = "CADCRAFT_PATREAL";
pub const REAL_KINDS: [&str; 2] = ["brick", "timber"];
pub const BRICK_BONDS: [&str; 4] = ["stretcher", "english", "flemish", "stack"];
/// Standard sizes, mm (module sizes): brick length, height, joint.
pub const DEFAULT_BRICK_MM: [f64; 3] = [225.0, 75.0, 10.0];
/// Standard timber sequence, mm.
pub const DEFAULT_TIMBER_MM: [f64; 4] = [20.0, 50.0, 20.0, 100.0];
const MAX_SEQ: usize = 32;
const MAX_FAMILIES: usize = 64;
const CHUNK: usize = 200;

fn round(v: f64) -> f64 {
    js::round(v * 1e9) / 1e9
}

/// `defaultReal(kind, mmPerUnit)`: the standard sizes in drawing units (`isDefault: true`).
pub fn default_real(kind: &str, mm_per_unit: f64) -> Obj {
    let k = if mm_per_unit > 0.0 { 1.0 / mm_per_unit } else { 1.0 };
    let mut o = Obj::new();
    if kind == "timber" {
        o.insert("kind".into(), "timber".into());
        o.insert("seq".into(), Value::Array(DEFAULT_TIMBER_MM.iter().map(|v| num(round(v * k))).collect()));
    } else {
        o.insert("kind".into(), "brick".into());
        o.insert("bond".into(), "stretcher".into());
        o.insert("length".into(), num(round(DEFAULT_BRICK_MM[0] * k)));
        o.insert("height".into(), num(round(DEFAULT_BRICK_MM[1] * k)));
        o.insert("joint".into(), num(round(DEFAULT_BRICK_MM[2] * k)));
    }
    o.insert("isDefault".into(), true.into());
    o
}

/// `cleanReal(p)`: a validated copy, or None.
pub fn clean_real(p: &Value) -> Option<Obj> {
    let m = p.as_object()?;
    let is_default = js::truthy(m.get("isDefault"));
    let mut out = Obj::new();
    if m.get("kind") == Some(&Value::String("timber".into())) {
        let seq: Vec<f64> = match m.get("seq") {
            Some(Value::Array(a)) => a.iter().map(js::to_number).collect(),
            _ => Vec::new(),
        };
        if seq.len() < 2 || seq.len() > MAX_SEQ || !seq.iter().all(|v| v.is_finite() && *v > 0.0) {
            return None;
        }
        out.insert("kind".into(), "timber".into());
        out.insert("seq".into(), Value::Array(seq.into_iter().map(num).collect()));
    } else {
        if m.get("kind") != Some(&Value::String("brick".into())) {
            return None;
        }
        let g = |k: &str| m.get(k).map_or(f64::NAN, js::to_number);
        let (length, height) = (g("length"), g("height"));
        let joint = {
            let j = g("joint");
            if j.is_nan() { 0.0 } else { j }
        };
        let bond = match m.get("bond") {
            Some(Value::String(b)) if BRICK_BONDS.contains(&b.as_str()) => b.clone(),
            _ => "stretcher".to_string(),
        };
        if !(length > 0.0) || !(height > 0.0) || !length.is_finite() || !height.is_finite() || !joint.is_finite() || joint < 0.0 {
            return None;
        }
        if joint * 2.0 >= js::min(length / 2.0, height) {
            return None; // a joint wider than the brick: nothing left to draw
        }
        out.insert("kind".into(), "brick".into());
        out.insert("bond".into(), bond.into());
        out.insert("length".into(), num(length));
        out.insert("height".into(), num(height));
        out.insert("joint".into(), num(joint));
    }
    if is_default {
        out.insert("isDefault".into(), true.into());
    }
    Some(out)
}

fn line(angle: f64, x: f64, y: f64, dx: f64, dy: f64, dashes: &[f64]) -> Obj {
    let mut o = Obj::new();
    o.insert("angle".into(), num(angle));
    o.insert("x".into(), num(round(x)));
    o.insert("y".into(), num(round(y)));
    o.insert("dx".into(), num(round(dx)));
    o.insert("dy".into(), num(round(dy)));
    o.insert("dashes".into(), Value::Array(dashes.iter().map(|d| num(round(*d))).collect()));
    o
}

/// One brick of a course: where it starts and how long it is.
type Brick = (f64, f64);

/// The bricks of one course type, contiguous from s0 across the pattern's period P (so P = their lengths added).
fn course_types(bond: &str, lm: f64) -> (f64, Vec<Vec<Brick>>) {
    match bond {
        "stack" => (lm, vec![vec![(0.0, lm)]]),
        "flemish" => (1.5 * lm, vec![vec![(0.0, lm), (lm, lm / 2.0)], vec![(lm / 4.0, lm / 2.0), (3.0 * lm / 4.0, lm)]]),
        "english" => (lm, vec![vec![(0.0, lm)], vec![(lm / 4.0, lm / 2.0), (3.0 * lm / 4.0, lm / 2.0)]]),
        _ => (lm, vec![vec![(0.0, lm)], vec![(lm / 2.0, lm)]]), // stretcher: each course half a brick along
    }
}

fn nf(v: &Obj, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

fn brick_lines(p: &Obj) -> Vec<Obj> {
    let bond = p.get("bond").and_then(Value::as_str).unwrap_or("stretcher");
    let (period, types) = course_types(bond, nf(p, "length"));
    let (h, j) = (nf(p, "height"), nf(p, "joint"));
    let n = types.len() as f64;
    let mut lines = Vec::new();
    if !(j > 0.0) {
        lines.push(line(0.0, 0.0, 0.0, 0.0, h, &[])); // one bed joint line per course
        for (ti, bricks) in types.iter().enumerate() {
            for b in bricks {
                let d: Vec<f64> = if n > 1.0 { vec![h, -(n - 1.0) * h] } else { Vec::new() }; // a head joint: this course only
                lines.push(line(90.0, b.0, ti as f64 * h, 0.0, period, &d));
            }
        }
        return lines;
    }
    for (ti, bricks) in types.iter().enumerate() {
        let y0 = ti as f64 * h;
        let dy_all = n * h;
        // the brick tops and bottoms: dashes the length of each brick body with a joint gap between
        let dashes: Vec<f64> = bricks.iter().flat_map(|b| [b.1 - j, -j]).collect();
        let x0 = bricks.first().map_or(0.0, |b| b.0) + j / 2.0;
        lines.push(line(0.0, x0, y0 + j / 2.0, 0.0, dy_all, &dashes));
        lines.push(line(0.0, x0, y0 + h - j / 2.0, 0.0, dy_all, &dashes));
        // the two sides of each head joint, only as tall as the brick body
        for b in bricks {
            for sgn in [-1.0, 1.0] {
                lines.push(line(90.0, b.0 + sgn * j / 2.0, y0 + j / 2.0, 0.0, period, &[h - j, -(n * h - h + j)]));
            }
        }
    }
    lines
}

fn timber_lines(p: &Obj) -> Vec<Obj> {
    let mut seq: Vec<f64> =
        p.get("seq").and_then(Value::as_array).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
    if seq.len() % 2 == 1 {
        let c = seq.clone();
        seq.extend(c);
    }
    let t = seq.iter().fold(0.0, |s, v| s + v);
    let mut lines = Vec::new();
    let mut y = 0.0;
    for (i, v) in seq.iter().enumerate() {
        if i % 2 == 0 {
            y += v;
            continue;
        }
        lines.push(line(0.0, 0.0, y, 0.0, t, &[]));
        lines.push(line(0.0, 0.0, y + v, 0.0, t, &[])); // the two edges of a board
        y += v;
    }
    lines
}

/// `realLines(p)`: the pattern's line families in drawing units, as hatch.js's patdef; None when the sizes make no pattern.
pub fn real_lines(p: &Value) -> Option<Vec<Obj>> {
    let c = clean_real(p)?;
    let lines = if c.get("kind") == Some(&Value::String("timber".into())) { timber_lines(&c) } else { brick_lines(&c) };
    if !lines.is_empty() && lines.len() <= MAX_FAMILIES { Some(lines) } else { None }
}

/// `realName(p)`: "BRICKSTRETCHER" ... or "TIMBER".
pub fn real_name(p: &Value) -> String {
    if p.get("kind") == Some(&Value::String("timber".into())) {
        return "TIMBER".into();
    }
    let bond = match p.get("bond") {
        Some(b) if js::truthy(Some(b)) => js::to_js_string(b),
        _ => "stretcher".into(),
    };
    format!("BRICK{}", bond.to_uppercase())
}

fn pack_xd(p: &Obj) -> Value {
    let text: Vec<u16> = js::json_stringify(&Value::Object(p.clone())).encode_utf16().collect();
    Value::Array(text.chunks(CHUNK).map(|c| Value::Array(vec![1000.into(), Value::String(String::from_utf16_lossy(c))])).collect())
}

/// `realOf(e)`: the sizes a hatch carries, or None.
pub fn real_of(e: &Entity) -> Option<Obj> {
    if !matches!(e.geo, Geo::Hatch(_)) {
        return None;
    }
    let x = e.extra.get("xd")?.get(REAL_APP)?.as_array()?;
    let text: String = x.iter().map(|r| r.get(1).map_or_else(|| "undefined".to_string(), js::to_js_string)).collect();
    clean_real(&serde_json::from_str::<Value>(&text).ok()?)
}

/// `realProps(p)`: the fields that make a hatch of these sizes (`pattern`, `pscale` 1, `pangle` 0, `solid` false, `patdef`, `xd`); None
/// when the sizes make no pattern.
pub fn real_props(p: &Value) -> Option<Obj> {
    let c = clean_real(p)?;
    let lines = real_lines(&Value::Object(c.clone()))?;
    let mut store = c.clone();
    store.shift_remove("isDefault"); // the default mark is for the interface only
    let mut xd = Obj::new();
    xd.insert(REAL_APP.into(), pack_xd(&store));
    let mut o = Obj::new();
    o.insert("pattern".into(), real_name(&Value::Object(c)).into());
    o.insert("pscale".into(), 1.into());
    o.insert("pangle".into(), 0.into());
    o.insert("solid".into(), false.into());
    o.insert("patdef".into(), Value::Array(lines.into_iter().map(Value::Object).collect()));
    o.insert("xd".into(), Value::Object(xd));
    Some(o)
}

/// `withReal(e, p)`: the hatch with its sizes replaced (and its pattern lines worked out again); the hatch as it was when the sizes are
/// not valid.
pub fn with_real(e: &Entity, p: &Value) -> Entity {
    let Some(props) = real_props(p) else { return e.clone() };
    let Geo::Hatch(_) = &e.geo else { return e.clone() };
    let mut out = e.clone();
    let keep_angle = e.extra.get("pangle").filter(|v| js::truthy(Some(v))).cloned().unwrap_or_else(|| 0.into());
    for (k, v) in &props {
        match k.as_str() {
            "solid" => {
                if let Geo::Hatch(h) = &mut out.geo {
                    h.solid = Some(false);
                }
            }
            "xd" => {
                let mut xd = e.extra.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
                if let Some(n) = v.as_object() {
                    for (a, b) in n {
                        xd.insert(a.clone(), b.clone());
                    }
                }
                out.extra.insert("xd".into(), Value::Object(xd));
            }
            _ => {
                out.extra.insert(k.clone(), v.clone());
            }
        }
    }
    out.extra.insert("pangle".into(), keep_angle); // a turned hatch stays turned
    out.extra.shift_remove("patlines");
    out.extra.shift_remove("piso");
    out
}
