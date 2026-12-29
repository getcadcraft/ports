//! frame/frame-panel.js — the logic the frame analysis panel keeps apart from its widgets: a starting analysis, the check
//! of untrusted analysis settings (`cleanAnalysis`, with `cleanLoads` of frame-loads-panel.js, `cleanDyn` of
//! frame-dynamics-panel.js and `normalLocks` of frame-analytical.js, which it calls), the end and foot rules of members, and
//! the round steps of a drag. The panel itself (`framePanel(host)`) is page code and is not here.
//!
//! The code is shared with PartCraft and lives in `cc_cad::frame_panel`; this module keeps the functions that need DetailCraft's own
//! `cleanDesign` / `cleanConcrete` and re-exports the rest under the names it always had.

use serde_json::{Value, json};

use crate::frame_concrete::clean_concrete;
use crate::frame_design::clean_design;

pub use cc_cad::frame_panel::{
    ACTIONS, DIRS, LOCK_TOL, MODES, SNAP_IMPERIAL, SNAP_METRIC, SPEED_UNITS, clean_dyn, clean_loads, default_loads, dir_key, end_kind,
    end_shared, foot_kind, foot_of, foot_shared, foot_spring, normal_locks, set_ends, set_feet, set_feet_spring, snap_along, snap_step,
};

/// `defaultAnalysis(t)`: Dead (own weight), Live, Dead + Live; bases fixed, beam ends rigid, braces pinned.
pub fn default_analysis(t: &dyn Fn(&str) -> String) -> Value {
    json!({
        "bases": "fixed", "beamEnds": "rigid", "braces": "pinned",
        "cases": [
            { "id": "D", "name": t("frame.case.dead"), "kind": "dead", "selfWeight": 1, "loads": [] },
            { "id": "L", "name": t("frame.case.live"), "kind": "live", "selfWeight": 0, "loads": [] }
        ],
        "combos": [{ "id": "C1", "name": t("frame.case.dl"), "factors": [{ "case": "D", "f": 1 }, { "case": "L", "f": 1 }] }],
        "supports": [], "ends": [], "design": clean_design(None)
    })
}

/// `cleanAnalysis(a)`: untrusted analysis settings (a model file, an IFC property, the clipboard) → clean, or `None`.
pub fn clean_analysis(a: &Value) -> Option<Value> {
    let design = |v: Option<&Value>| clean_design(v);
    let cleaners = cc_cad::frame_panel::Cleaners { design: &design, concrete: &clean_concrete, loads: &clean_loads, dynamics: &clean_dyn };
    cc_cad::frame_panel::clean_analysis(a, &cleaners)
}

/// `seismicFactors(a)`: the seismic numbers every "make combinations" button of the panel uses: SDS from the site values, else the
/// Seismic block's; rho from the site block. `{ SDS, rho }`.
pub fn seismic_factors(a: Option<&Value>) -> Value {
    let loads = clean_loads(a.and_then(|a| a.get("loads"))).or_else(|| clean_loads(Some(&json!({}))));
    let site = loads.as_ref().and_then(|l| l.get("site")).cloned().unwrap_or(Value::Null);
    let g = |k: &str| site.get(k).cloned().unwrap_or(Value::Null);
    let p = if site.get("edition").and_then(Value::as_str) == Some("7-22") {
        json!({ "edition": "7-22", "SMS": g("SMS"), "SM1": g("SM1") })
    } else {
        json!({ "edition": "7-16", "Ss": g("Ss"), "S1": g("S1"), "siteClass": g("siteClass"), "d1exception": g("d1exception") })
    };
    let v = crate::seismic_asce7::design_values(&p);
    let sds = v.get("SDS").and_then(Value::as_f64).filter(|x| v.get("error").is_none() && *x > 0.0);
    let sds = sds.unwrap_or_else(|| {
        clean_concrete(a.and_then(|a| a.get("concrete")))
            .and_then(|c| c.get("seismic").and_then(|s| s.get("SDS")).and_then(Value::as_f64))
            .filter(|x| *x != 0.0 && !x.is_nan())
            .unwrap_or(0.0)
    });
    json!({ "SDS": sds, "rho": g("rho") })
}
