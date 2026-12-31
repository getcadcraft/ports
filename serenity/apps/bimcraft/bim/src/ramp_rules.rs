//! ramp-rules.js (BimCraft 0.17.0, MW.344): the rule sets a ramp is checked against, and the two ramp kinds. No DOM, no model: pure
//! data and checks. Every figure is a planning value to check against the code that applies where you build; the source of each set is
//! worded in the lang file (`source_key`). `rampLayout`'s result is read through [`Layout`] (a flat list of pieces).

use serde_json::Value as J;

use crate::jsv;

const IN: f64 = 25.4;

/// The seven figures of a rule set (mm, except `slope`: run per 1 of rise).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuleValues {
    pub slope: f64,
    pub flight_rise: f64,
    pub landing: f64,
    pub width: f64,
    pub handrail_rise: f64,
    pub handrail_length: f64,
    pub edge: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct RuleSet {
    pub id: &'static str,
    pub name_key: &'static str,
    pub own: bool,
    pub values: RuleValues,
    pub source_key: &'static str,
}

const US: RuleValues = RuleValues {
    slope: 12.0,
    flight_rise: 30.0 * IN,
    landing: 60.0 * IN,
    width: 36.0 * IN,
    handrail_rise: 6.0 * IN,
    handrail_length: 0.0,
    edge: 2.0 * IN,
};
const INTL: RuleValues =
    RuleValues { slope: 12.0, flight_rise: 500.0, landing: 1200.0, width: 1000.0, handrail_rise: 150.0, handrail_length: 0.0, edge: 100.0 };

pub const RULE_SETS: [RuleSet; 3] = [
    RuleSet { id: "us", name_key: "model.ramp.rules.us", own: false, values: US, source_key: "model.ramp.rules.source.us" },
    RuleSet { id: "intl", name_key: "model.ramp.rules.intl", own: false, values: INTL, source_key: "model.ramp.rules.source.intl" },
    RuleSet { id: "own", name_key: "model.ramp.rules.own", own: true, values: US, source_key: "model.ramp.rules.source.own" },
];
/// The values "Your own" starts from: the first set.
pub const OWN_START: RuleValues = US;
pub const KINDS: [&str; 2] = ["wheelchair", "driveway"];
/// `DRIVE_START`: run per rise; easing length at each end, mm.
pub const DRIVE_START_SLOPE: f64 = 8.0;
pub const DRIVE_START_DRIVE_MAX: f64 = 8.0;
pub const DRIVE_START_EASING: f64 = 1000.0;
pub const RULE_FIELDS: [&str; 7] = ["slope", "flightRise", "landing", "width", "handrailRise", "handrailLength", "edge"];

pub fn is_kind(k: &str) -> bool {
    KINDS.contains(&k)
}

/// `ruleSetOf(id)`: the named set, the first when the id is none of them.
pub fn rule_set_of(id: &str) -> RuleSet {
    RULE_SETS.iter().find(|s| s.id == id).copied().unwrap_or(RULE_SETS[0])
}

fn field_mut<'a>(v: &'a mut RuleValues, k: &str) -> Option<&'a mut f64> {
    Some(match k {
        "slope" => &mut v.slope,
        "flightRise" => &mut v.flight_rise,
        "landing" => &mut v.landing,
        "width" => &mut v.width,
        "handrailRise" => &mut v.handrail_rise,
        "handrailLength" => &mut v.handrail_length,
        "edge" => &mut v.edge,
        _ => return None,
    })
}

impl RuleValues {
    pub fn to_json(&self) -> J {
        serde_json::json!({ "slope": self.slope, "flightRise": self.flight_rise, "landing": self.landing, "width": self.width,
            "handrailRise": self.handrail_rise, "handrailLength": self.handrail_length, "edge": self.edge })
    }
}

/// `rulesFor(spec)`: the values a ramp is checked against: its own set (`spec.own`) for "own", else the named set; the first set when
/// none is named. `spec` is the ramp's record (`ruleSet`, `own`).
pub fn rules_for(spec: &J) -> RuleValues {
    let id = if jsv::truthy(jsv::get(spec, "ruleSet")) { jsv::sval(jsv::get(spec, "ruleSet")) } else { "us".to_string() };
    if id == "own" {
        let mut o = OWN_START;
        let src = jsv::get(spec, "own");
        for k in RULE_FIELDS {
            let v = jsv::get_o(src, k);
            let n = jsv::num(v);
            // `Number.isFinite(Number(src[k])) && src[k] !== null && src[k] !== ''`
            if n.is_finite() && v.is_some_and(|x| !x.is_null() && x.as_str() != Some("")) {
                if let Some(slot) = field_mut(&mut o, k) {
                    *slot = n;
                }
            }
        }
        return o;
    }
    rule_set_of(&id).values
}

/// `handrailsNeeded(values, rise, run)`.
pub fn handrails_needed(v: &RuleValues, rise: f64, run: f64) -> bool {
    rise > v.handrail_rise + 1e-9 || (v.handrail_length > 0.0 && run > v.handrail_length + 1e-9)
}

/// One piece of a ramp layout: `kind` 'flight' or 'landing', its rise (z0 to z1) and its run along the ramp (s0 to s1).
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub kind: String,
    pub z0: f64,
    pub z1: f64,
    pub s0: f64,
    pub s1: f64,
}

/// What `rampLayout` returned, as far as the checks read it.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub error: bool,
    pub curve: bool,
    pub slope: f64,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub rule: &'static str,
    pub measured: f64,
    pub allowed: f64,
    /// `ratio` or `mm`
    pub unit: &'static str,
    pub ok: bool,
}

impl Check {
    pub fn to_json(&self) -> J {
        serde_json::json!({ "rule": self.rule, "measured": jsv::jnum(self.measured), "allowed": jsv::jnum(self.allowed), "unit": self.unit, "ok": self.ok })
    }
}

const E: f64 = 1e-6;

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// `rampChecks(spec, L, rise)`: each rule of the ramp's rule set measured against the layout and the total rise. Slope is run per rise:
/// a smaller number is steeper, so "ok" means measured >= allowed. `spec` holds `kind`, `driveMax`, `width`, `ruleSet`, `own`.
pub fn ramp_checks(spec: &J, l: Option<&Layout>, _rise: f64) -> Vec<Check> {
    let mut out = Vec::new();
    let Some(l) = l else { return out };
    if l.error || l.curve {
        return out;
    }
    let kind = match jsv::get(spec, "kind").and_then(J::as_str) {
        Some(k) if is_kind(k) => k,
        _ => "",
    };
    if kind == "driveway" {
        let dm = jsv::num(jsv::get(spec, "driveMax"));
        let lim = if dm > 0.0 { dm } else { DRIVE_START_DRIVE_MAX };
        out.push(Check { rule: "slope", measured: l.slope, allowed: lim, unit: "ratio", ok: l.slope >= lim - E });
        return out;
    }
    let v = rules_for(spec);
    out.push(Check { rule: "slope", measured: l.slope, allowed: v.slope, unit: "ratio", ok: l.slope >= v.slope - E });
    if kind != "wheelchair" {
        return out;
    }
    let flights = l.pieces.iter().filter(|p| p.kind == "flight");
    let lands: Vec<&Piece> = l.pieces.iter().filter(|p| p.kind == "landing").collect();
    // `Math.max(0, ...rises)`
    let tall = flights.fold(0.0, |m, p| js_max(m, p.z1 - p.z0));
    out.push(Check { rule: "flight_rise", measured: tall, allowed: v.flight_rise, unit: "mm", ok: tall <= v.flight_rise + 0.5 });
    if !lands.is_empty() {
        let sh = lands.iter().fold(f64::INFINITY, |m, p| js_min(m, p.s1 - p.s0));
        out.push(Check { rule: "landing", measured: sh, allowed: v.landing, unit: "mm", ok: sh >= v.landing - 0.5 });
    }
    let w = jsv::num(jsv::get(spec, "width"));
    out.push(Check { rule: "width", measured: w, allowed: v.width, unit: "mm", ok: w >= v.width - 0.5 });
    out
}

/// `failedChecks(spec, L, rise)`: only the broken ones.
pub fn failed_checks(spec: &J, l: Option<&Layout>, rise: f64) -> Vec<Check> {
    ramp_checks(spec, l, rise).into_iter().filter(|c| !c.ok).collect()
}

/// `rampVerdict(spec, L, rise)` → (ok, all rules, failed).
pub fn ramp_verdict(spec: &J, l: Option<&Layout>, rise: f64) -> (bool, Vec<Check>, Vec<Check>) {
    let rules = ramp_checks(spec, l, rise);
    let failed: Vec<Check> = rules.iter().filter(|c| !c.ok).cloned().collect();
    (failed.is_empty(), rules, failed)
}
