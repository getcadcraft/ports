//! tray.js (0.16 MW.1728, 0.17.0): the Printed hardware kind Insert tray, DOM-free: its tables, which numbers Properties lists, the refusals of
//! its own numbers and the reader of a file's tray. The geometry (tray-mesh.js), the English text table `TRAY_EN` (UI words) and the kind's entry
//! in hardware.rs are not part of this module.

use crate::jv;
use serde_json::{Value, json};

/// `TRAY_NOTCHES`.
pub const TRAY_NOTCHES: [&str; 2] = ["none", "two"];
/// `TRAY_CELLS_MAX`.
pub const TRAY_CELLS_MAX: f64 = 12.0;
/// `TRAY_NUMBERS`.
pub const TRAY_NUMBERS: [&str; 10] = ["clearance", "trFloor", "wall", "trHigh", "trRest", "trL", "trW", "trDiv", "trNotchW", "gap"];
/// `TRAY_ZERO_OK`.
pub const TRAY_ZERO_OK: [&str; 4] = ["clearance", "trHigh", "trRest", "gap"];
/// `TRAY_COUNTS`.
pub const TRAY_COUNTS: [&str; 2] = ["trL", "trW"];

/// `TRAY_DEFAULTS`.
pub fn tray_defaults() -> Value {
    json!({"op": "add", "trFor": "", "trRim": null, "trRimAt": null, "clearance": 0.2, "trFloor": 0.8, "wall": 1.2, "trHigh": 0, "trRest": 0, "trL": 1, "trW": 1,
        "trDiv": 1.2, "trNotch": "none", "trNotchW": 20, "trShow": false, "gap": 10})
}
/// `x | 0` for a value of a file (a number, a numeric text, null or nothing).
fn to_int32(v: Option<&Value>) -> i32 {
    let x = match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => crate::js::str_num(s),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        _ => 0.0,
    };
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u32) as i32
}
/// `trayShows(f, k)`: whether Properties lists a tray number now.
pub fn tray_shows(f: &Value, k: &str) -> bool {
    match k {
        "trDiv" => to_int32(f.get("trL")) > 1 || to_int32(f.get("trW")) > 1,
        "trNotchW" => jv::is_str(f.get("trNotch"), "two"),
        "gap" => !matches!(f.get("trShow"), Some(Value::Bool(true))),
        _ => true,
    }
}
/// `isTraySource(g)`: whether a step is a box the tray can be made for (by its type).
pub fn is_tray_source(g: Option<&Value>) -> bool {
    let Some(g) = g.filter(|g| jv::truthy(Some(g))) else { return false };
    let ty = g.get("type");
    (jv::is_str(ty, "hardware")
        && (jv::is_str(g.get("kind"), "openbox") || jv::is_str(g.get("kind"), "drawerbox"))
        && !jv::is_str(g.get("op"), "cut"))
        || (jv::is_str(ty, "boxlid") && jv::is_str(g.get("mode"), "sizes"))
}
/// `trayProblem(f)`: the message key and its values when the numbers themselves are wrong, else none.
pub fn tray_problem(f: &Value) -> Option<(&'static str, Value)> {
    let pos = |k: &str| jv::as_num(f.get(k)).is_some_and(|v| v.is_finite() && v > 0.0);
    let nn = |k: &str| jv::as_num(f.get(k)).is_some_and(|v| v.is_finite() && v >= 0.0);
    if !TRAY_NOTCHES.iter().any(|n| jv::is_str(f.get("trNotch"), n)) {
        return Some(("hardware.err.kind", Value::Null));
    }
    if !(pos("trFloor") && pos("wall") && pos("trDiv") && pos("trNotchW") && nn("clearance") && nn("trHigh") && nn("trRest") && nn("gap")) {
        return Some(("hardware.err.tray_positive", Value::Null));
    }
    for k in TRAY_COUNTS {
        if !jv::int(f.get(k)).is_some_and(|n| (1.0..=TRAY_CELLS_MAX).contains(&n)) {
            return Some(("hardware.err.tray_count", json!({"max": TRAY_CELLS_MAX})));
        }
    }
    let tr_for = f.get("trFor");
    if !jv::is_str(tr_for, "rim") && !jv::truthy(tr_for) {
        return Some(("hardware.err.tray_no_box", Value::Null));
    }
    if jv::is_str(tr_for, "rim") && !f.get("trRim").is_some_and(|r| jv::truthy(r.get("name"))) {
        return Some(("hardware.err.tray_no_box", Value::Null));
    }
    None
}
fn point(p: Option<&Value>) -> bool {
    jv::as_arr(p).is_some_and(|a| a.len() == 3 && a.iter().all(|v| jv::finite(Some(v)).is_some_and(|x| x.abs() <= 1e9)))
}
/// `readTray(f, out, need, num)`: read a file's tray into `out` (untrusted input). `num(v)` = a finite size in range; `None` where the JS's
/// `need(ok)` throws.
pub fn read_tray(f: &Value, out: &mut Value, num: &dyn Fn(Option<&Value>) -> bool) -> Option<()> {
    let need = |ok: bool| ok.then_some(());
    for k in TRAY_NUMBERS {
        need(f.get(k).is_none() || num(f.get(k)))?;
    }
    let tr_for = f.get("trFor");
    need(tr_for.is_none() || tr_for.and_then(Value::as_str).is_some_and(|s| crate::js::len16(s) <= 60))?;
    need(f.get("trNotch").is_none() || TRAY_NOTCHES.iter().any(|n| jv::is_str(f.get("trNotch"), n)))?;
    need(f.get("trShow").is_none() || matches!(f.get("trShow"), Some(Value::Bool(_))))?;
    let rim = f.get("trRim").filter(|r| !r.is_null());
    need(rim.is_none_or(|r| {
        r.is_object()
            && r.get("name").and_then(Value::as_str).is_some_and(|n| !n.is_empty() && crate::js::len16(n) <= 200)
            && point(r.get("at"))
    }))?;
    let rim_at = f.get("trRimAt").filter(|r| !r.is_null());
    need(rim_at.is_none() || point(rim_at))?;
    let defaults = tray_defaults();
    for k in TRAY_NUMBERS.iter().copied().chain(["trFor", "trNotch", "trShow"]) {
        jv::set(out, k, f.get(k).cloned().unwrap_or_else(|| defaults[k].clone()));
    }
    jv::set(out, "trRim", rim.filter(|r| jv::truthy(Some(r))).map_or(Value::Null, |r| json!({"name": r["name"], "at": r["at"]})));
    jv::set(out, "trRimAt", f.get("trRimAt").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or(Value::Null));
    Some(())
}
/// `usesTray(part)`: an older PartCraft does not know the kind.
pub fn uses_tray(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "hardware") && jv::is_str(f.get("kind"), "tray"))
}
