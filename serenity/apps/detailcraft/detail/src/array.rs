//! array.js — copies of a selection at equal steps, in one undo step.
//!
//!   `array_xfs(n, step)`        the n transforms of the copies: step { d: [dx, dy, dz] } (in a line, copy k moved k·d) or
//!                               { center: [cx, cy], deg } (turning in plan, copy k turned k·deg about the vertical through center)
//!   `array_into(tx, clip, xfs)` inside `Model::change`: the clip pasted once per transform and sent through it (connections come with
//!                               their members, as with Copy and paste); returns { refs, members, footings, stairs, copies }
//!
//! The original stays where it is; it is not one of the n.

use crate::clipboard::paste_into;
use crate::js::{hypot_n, to_number};
use crate::model::Tx;
use crate::transform::{Xf, move_xf, rotate_xf, transform_refs};
use serde_json::{Value, json};

/// Copies in one array.
pub const ARRAY_MAX: f64 = 100.0;
/// Copies × things in the selection.
pub const ARRAY_MAX_PARTS: f64 = 5000.0;

/// `arrayXfs(n, step)`: errors are the JS ones ("bad-count", "bad-step", "bad-angle", and "bad-offset" from the transform).
pub fn array_xfs(n: &Value, step: &Value) -> Result<Vec<Xf>, String> {
    let k = to_number(n);
    if !(k.is_finite() && k.fract() == 0.0) || k < 1.0 || k > ARRAY_MAX {
        return Err("bad-count".into());
    }
    let count = k as usize;
    let mut out = Vec::new();
    let truthy = |key: &str| step.get(key).is_some_and(|v| crate::js::truthy(Some(v)));
    if truthy("d") {
        let d: Vec<f64> = step.get("d").and_then(Value::as_array).ok_or_else(|| "bad-step".to_string())?.iter().map(to_number).collect();
        if d.len() != 3 || d.iter().any(|x| !x.is_finite()) || hypot_n(&d) < 1.0 {
            return Err("bad-step".into());
        }
        for i in 1..=count {
            let f = i as f64;
            out.push(move_xf([Some(&json!(d[0] * f)), Some(&json!(d[1] * f)), Some(&json!(d[2] * f))])?);
        }
    } else if truthy("center") {
        let deg = to_number(step.get("deg").unwrap_or(&Value::Null));
        let deg = if step.get("deg").is_none() { f64::NAN } else { deg };
        if !deg.is_finite() || deg.abs() < 0.01 || (deg * k).abs() >= 360.0 - 1e-6 {
            return Err("bad-angle".into());
        }
        let center = step.get("center").and_then(Value::as_array).cloned().unwrap_or_default();
        for i in 1..=count {
            out.push(rotate_xf(&center, Some(&json!(deg * i as f64)))?);
        }
    } else {
        return Err("bad-step".into());
    }
    Ok(out)
}
/// `arrayInto(tx, clip, xfs)`.
pub fn array_into(tx: &mut Tx, clip: &Value, xfs: &[Xf]) -> Result<Value, String> {
    let mut refs: Vec<Value> = Vec::new();
    let (mut members, mut footings, mut stairs) = (0.0, 0.0, 0.0);
    for xf in xfs {
        let p = paste_into(tx, clip, Some(&json!([0, 0, 0])))?;
        let pr: Vec<Value> = p.get("refs").and_then(Value::as_array).cloned().unwrap_or_default();
        let st = tx.s.clone();
        let x = transform_refs(tx, &st, &pr, xf)?;
        refs.extend(pr);
        let f = |k: &str| x.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        members += f("members");
        footings += f("footings");
        stairs += f("stairs");
    }
    Ok(json!({ "refs": refs, "members": members, "footings": footings, "stairs": stairs, "copies": xfs.len() }))
}
