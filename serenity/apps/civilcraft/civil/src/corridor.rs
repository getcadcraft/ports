//! corridor.js — one symmetric assembly (lane + cross slope, shoulder + slope, cut/fill side slopes) swept along an
//! alignment and its design profile; 0.4 V18 superelevation rotates the lanes through the curves.

use crate::alignment::Alignment;
use crate::geo::P3;
use crate::grading::{Patch, cast_slope, self_crosses};
use crate::i18n::t;
use crate::js::{J, JsMath, Obj, arr, hypot, max, min, round_fixed, string_of, truthy};
use crate::profile::Profile;
use crate::superelev::{Plan, Super, key_stations as super_stations, slopes_at, super_plan};
use crate::tin::{Breakline, Surface};
use crate::tr;
use serde_json::{Value, json};

/// The assembly.
#[derive(Clone, Debug, PartialEq)]
pub struct Assembly {
    pub lane: f64,
    pub lane_slope: f64,
    pub shoulder: f64,
    pub shoulder_slope: f64,
    pub cut: f64,
    pub fill: f64,
    pub step: f64,
    pub on: Option<bool>,
    pub sup: Option<Super>,
    /// templates.js: the templates by id, the regions by station, the section grid and its extra stations, and the part of the alignment
    pub templates: std::collections::HashMap<String, Value>,
    pub regions: Vec<Value>,
    pub station_step: Option<f64>,
    pub extra_stations: Vec<f64>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    /// `corridor.pc` (the super-elevation rates), cleaned
    pub pc: Option<Value>,
    /// `corridor.named` (0.11 SU.1941): the named values by station, kept only with regions
    pub named: Vec<Value>,
    /// `corridor.noEnd` (0.13.2 #2564): a side that stops at the outer edge of the pavement (no daylight)
    pub no_end_l: bool,
    pub no_end_r: bool,
    /// the project's length unit (the `noEnd` edge epsilon: 0.003 m / 0.01 ft)
    pub units: String,
    /// `corridor.parts` (0.7 D7.35): the assembly's side parts `{ L, R }`, cleaned
    pub parts: Option<Value>,
    /// `corridor.targets` (0.6 WL.25): the cleaned side targets; the project adds each one's resolved `line`
    pub targets: Vec<Value>,
    /// the project's alignments / profiles / offset alignments for the point-control sources (set by the project)
    pub ctl_env: Option<std::sync::Arc<CtlEnv>>,
    /// `corridor.ranges` (s-3311): the station-to-station point controls of a feature template, rows
    /// `{ code, from, to, off, off2?, line?, z?, src? }` (a row with `src` carries `line`, the 3D points of its source)
    pub ranges: Vec<Value>,
    /// `corridor.rail` (0.7.1 71.26, rail.js): with `on`, the corridor is a track (ballast, sub-ballast, cant) and not a road
    pub rail: Option<Value>,
}
/// The control sources of a corridor: its own alignment id, every alignment with its design profile, and the built
/// offset alignments (id, name, parent alignment id).
pub struct CtlEnv {
    pub alignment_id: String,
    pub alignments: Vec<(String, String, Alignment, Option<Profile>)>,
    pub offsets: Vec<(String, String, String, crate::offset_alignment::OffsetAlignment)>,
}
impl std::fmt::Debug for CtlEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CtlEnv")
            .field("alignment_id", &self.alignment_id)
            .field("alignments", &self.alignments.len())
            .field("offsets", &self.offsets.len())
            .finish()
    }
}
impl PartialEq for CtlEnv {
    fn eq(&self, o: &Self) -> bool {
        self.alignment_id == o.alignment_id && self.alignments.len() == o.alignments.len() && self.offsets.len() == o.offsets.len()
    }
}
impl J for Assembly {
    fn j(&self) -> Value {
        let mut o = Obj::new();
        if let Some(on) = self.on {
            o = o.set("on", on);
        }
        o.set("lane", self.lane)
            .set("laneSlope", self.lane_slope)
            .set("shoulder", self.shoulder)
            .set("shoulderSlope", self.shoulder_slope)
            .set("cut", self.cut)
            .set("fill", self.fill)
            .set("step", self.step)
            .opt("super", self.sup.as_ref())
            .done()
    }
}

/// `defaultAssembly(units)`.
pub fn default_assembly(units: &str) -> Assembly {
    if units == "m" {
        Assembly {
            lane: 3.6,
            lane_slope: 0.02,
            shoulder: 1.2,
            shoulder_slope: 0.04,
            cut: 2.0,
            fill: 3.0,
            step: 5.0,
            on: None,
            sup: None,
            templates: Default::default(),
            regions: Vec::new(),
            station_step: None,
            extra_stations: Vec::new(),
            from: None,
            to: None,
            pc: None,
            named: Vec::new(),
            no_end_l: false,
            no_end_r: false,
            units: "m".into(),
            parts: None,
            targets: Vec::new(),
            ctl_env: None,
            ranges: Vec::new(),
            rail: None,
        }
    } else {
        Assembly {
            lane: 12.0,
            lane_slope: 0.02,
            shoulder: 4.0,
            shoulder_slope: 0.04,
            cut: 2.0,
            fill: 3.0,
            step: 10.0,
            on: None,
            sup: None,
            templates: Default::default(),
            regions: Vec::new(),
            station_step: None,
            extra_stations: Vec::new(),
            from: None,
            to: None,
            pc: None,
            named: Vec::new(),
            no_end_l: false,
            no_end_r: false,
            units: "ft".into(),
            parts: None,
            targets: Vec::new(),
            ctl_env: None,
            ranges: Vec::new(),
            rail: None,
        }
    }
}

/// `edgeEnd(last, ux, uy, eps)` (0.13.2 #2564): the daylight of a side with no end condition: a hair (`eps`) outside the last point, at
/// the same height, so the surface has no zero-width step.
pub fn edge_end(last: &CP, ux: f64, uy: f64, eps: f64) -> CP {
    CP {
        part: None,
        layers: None,
        ctl: None,
        x: last.x + ux * eps,
        y: last.y + uy * eps,
        z: last.z,
        kind: Some("flat"),
        code: Some("DL".into()),
    }
}

/// What a use's point control gives for a template point: the controlled `(o?, z?, mark)`.
pub type ControlOut = Option<(Option<f64>, Option<f64>, String)>;

/// `rangeControl(rows, s, before)` (s-3311) for one template point `q` at the section `(sta, p, ux, uy)`: the station-to-station point
/// controls of a feature template. A row that covers the station places the template point `code`: `off` out from the line the template
/// runs on (changing evenly to `off2` at `to`), or where the section, square to that line, crosses `line` (3D points); `z` takes that
/// line's elevation too. Outside its stations, or where the section does not reach the line, `was` (what `before` gave) stands. The last
/// row that covers a station wins.
#[allow(clippy::too_many_arguments)]
pub fn range_control(rows: &[Value], sta: f64, px: f64, py: f64, ux: f64, uy: f64, q: &Value, was: ControlOut) -> ControlOut {
    let code = q.get("code").and_then(Value::as_str).unwrap_or("");
    let num = |r: &Value, k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    for r in rows.iter().rev() {
        if r.get("code").and_then(Value::as_str) != Some(code) || sta < num(r, "from") - 1e-6 || sta > num(r, "to") + 1e-6 {
            continue;
        }
        let (was_o, was_z) = (was.as_ref().and_then(|w| w.0), was.as_ref().and_then(|w| w.1));
        let _ = was_o;
        if crate::js::truthy(r.get("src")) {
            let line = r.get("line").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
            // an earlier row that also covers this station may reach (two elements that meet end to end)
            let Some(h) = crate::corridor_parts::section_hit(px, py, ux, uy, line) else { continue };
            let z = if crate::js::truthy(r.get("z")) && h.1.is_finite() { Some(h.1) } else { was_z };
            return Some((Some(h.0), z, "a".into()));
        }
        let (from, to, off) = (num(r, "from"), num(r, "to"), num(r, "off"));
        let off2 = r.get("off2").and_then(Value::as_f64).unwrap_or(off);
        let u = if to > from { crate::js::min(1.0, crate::js::max(0.0, (sta - from) / (to - from))) } else { 0.0 };
        return Some((Some(off + (off2 - off) * u), was_z, "a".into()));
    }
    was
}

/// A corridor point with the daylight kind on the outer one.
#[derive(Clone, Debug)]
pub struct CP {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub kind: Option<&'static str>,
    pub code: Option<String>,
    /// 0.7.1 71.24: the part whose courses end at this point (lane, shoulder, gutter, strip, walk) and those courses
    pub part: Option<String>,
    pub layers: Option<Vec<Value>>,
    /// 0.13 WB.10: the mark of the point control that placed this point ('a' for a feature template's station-to-station control)
    pub ctl: Option<String>,
}
impl J for CP {
    fn j(&self) -> Value {
        Obj::new()
            .set("x", self.x)
            .set("y", self.y)
            .set("z", self.z)
            .opt("kind", self.kind)
            .opt("code", self.code.as_deref())
            .opt("part", self.part.as_deref())
            .opt("layers", self.layers.clone())
            .opt("ctl", self.ctl.as_deref())
            .done()
    }
}
/// One section: station, (super slopes), left and right [cl, eop, sh, dl].
#[derive(Clone, Debug)]
pub struct Section {
    pub sta: f64,
    pub slopes: Option<(f64, f64)>,
    pub l: Vec<CP>,
    pub r: Vec<CP>,
    pub comps: Option<Value>,
    pub region: Option<usize>,
    /// the template path's `sec.L` / `sec.R` quadruple parts (JS: `[cl, eop, sh, dl]`): where the pavement ends and the point before the daylight
    pub eop: [Option<CP>; 2],
    pub sh: [Option<CP>; 2],
    /// `sec.track` (0.7.1 71.26): `{ E, hL, hR, shape, p, r, z0 }` of a track section
    pub track: Option<Value>,
}
impl J for Section {
    fn j(&self) -> Value {
        Obj::new()
            .set("sta", self.sta)
            .opt("slopes", self.slopes.map(|(l, r)| crate::jo! { "L" => l, "R" => r }))
            .set("L", &self.l)
            .set("R", &self.r)
            .opt("comps", self.comps.as_ref())
            .opt("region", self.region)
            .opt("track", self.track.as_ref())
            .done()
    }
}

impl Section {
    /// The section as the 3D view reads it (corridor.js `sec`): `L` / `R` are `[cl, eop, sh, dl]`, and `det` = `{ L, R }` holds every
    /// point of a side when the corridor is built from templates or parts (a plain one has none).
    pub fn site_json(&self) -> Value {
        let detailed = self.l.get(1).is_some_and(|q| q.code.is_some()) || self.r.get(1).is_some_and(|q| q.code.is_some());
        let quad = |side: &[CP], k: usize| -> Value {
            if !detailed {
                return side.j();
            }
            let pick = |o: &Option<CP>, at: Option<&CP>| o.clone().or_else(|| at.cloned());
            let last = side.last();
            let q = [
                side.first().cloned(),
                pick(&self.eop[k], side.get(1)),
                pick(&self.sh[k], side.len().checked_sub(2).and_then(|i| side.get(i))),
                last.cloned(),
            ];
            Value::Array(q.iter().flatten().map(J::j).collect())
        };
        let mut o = Obj::new().set("sta", self.sta).opt("slopes", self.slopes.map(|(l, r)| crate::jo! { "L" => l, "R" => r }));
        o = o.set("L", quad(&self.l, 0)).set("R", quad(&self.r, 1));
        if detailed {
            o = o.set("det", crate::jo! { "L" => &self.l, "R" => &self.r });
        }
        o.opt("comps", self.comps.as_ref()).opt("region", self.region).opt("track", self.track.as_ref()).done()
    }
}

impl Info {
    /// `info.rail.at(sta)` (0.7.1 71.26): that station's track shape in absolute z, `{ z0, E, shape }`; None without a track or a profile
    /// elevation there.
    pub fn rail_at(&self, profile: &Profile, sta: f64) -> Option<Value> {
        let r = self.rail.as_ref()?;
        let z0 = profile.elevation_at(sta)?;
        let h = crate::rail::cant_at(r.get("plan")?, sta);
        let hn = |k: &str| h.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let units = r.get("units").and_then(Value::as_str).unwrap_or("ft");
        Some(
            json!({ "z0": z0, "E": h.get("E").cloned().unwrap_or(Value::Null), "shape": crate::rail::track_shape(r.get("rail")?, hn("L"), hn("R"), units) }),
        )
    }
}

/// The corridor's feature lines (CL, EOP_L, SH_L, DL_L, EOP_R, SH_R, DL_R).
pub const LINE_NAMES: [&str; 7] = ["CL", "EOP_L", "SH_L", "DL_L", "EOP_R", "SH_R", "DL_R"];

/// `info` of a corridor patch.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub sections: Vec<Section>,
    /// in LINE_NAMES order (empty when the patch failed)
    pub lines: Vec<(String, Vec<CP>)>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub assembly: Option<Assembly>,
    pub sup: Option<Plan>,
    pub full: bool,
    pub components: Vec<Value>,
    /// the point-control log rows (`info.controls`), when any control ran
    pub controls: Option<Vec<Value>>,
    /// `info.targets`: each WL.25 target with its counts (`found`, `of`, `missing`, `noz`)
    pub targets: Option<Vec<Value>>,
    /// `info.courses` (0.7.1 71.24): each part with courses, its inner and outer top edge at every section
    pub courses: Option<Vec<Value>>,
    /// `info.rail` (0.7.1 71.26): `{ plan, rail, units, quantities }` of a track corridor (the JS `at(sta)` is [`Info::rail_at`])
    pub rail: Option<Value>,
}
impl J for Info {
    fn j(&self) -> Value {
        let mut lines = serde_json::Map::new();
        for (k, v) in &self.lines {
            lines.insert(k.clone(), v.j());
        }
        let o = Obj::new().set("sections", &self.sections).set("lines", Value::Object(lines)).set("components", &self.components);
        let o =
            if self.full { o.set("from", self.from).set("to", self.to).set("assembly", &self.assembly).set("super", &self.sup) } else { o };
        let o = o.opt("targets", self.targets.clone());
        let o = o.opt("courses", self.courses.clone());
        let o = o.opt("rail", self.rail.clone());
        match &self.controls {
            Some(c) => o.set("controls", c).done(),
            None => o.done(),
        }
    }
}

/// corridorPatch's result, with the typed info kept for the project (sections use `lines`).
pub struct CorridorPatch {
    pub patch: Patch,
    pub info: Info,
}

fn empty(msg: String) -> CorridorPatch {
    let info = Info::default();
    CorridorPatch {
        patch: Patch { problems: vec![msg], region: None, points: Vec::new(), breaklines: Vec::new(), info: info.j(), ..Patch::default() },
        info,
    }
}

/// One WL.25 target and its counts across the sections (`found`, `of`, `missing`, `noz`).
struct TgState {
    g: Value,
    found: u64,
    of: u64,
    missing: bool,
    noz: u64,
}

/// `tgOf(side, what, part)`: the first target for that side / kind / point with a line of at least two points.
fn tg_of(tgs: &[TgState], side: &str, what: &str, part: &str) -> Option<usize> {
    tgs.iter().position(|t| {
        t.g.get("side").and_then(Value::as_str) == Some(side)
            && t.g.get("what").and_then(Value::as_str) == Some(what)
            && t.g.get("part").and_then(Value::as_str) == Some(part)
            && t.g.get("line").and_then(Value::as_array).is_some_and(|l| l.len() >= 2)
    })
}

/// `hitOf(g, p, ux, uy)`: count the ask (`of`), cross the ray with the target's line; an elevation target on a line
/// with no elevation here is a miss counted in `noz`; a hit counts in `found`.
fn tg_hit(tgs: &mut [TgState], idx: Option<usize>, px: f64, py: f64, ux: f64, uy: f64) -> Option<(f64, f64)> {
    let i = idx?;
    let t = tgs.get_mut(i)?;
    t.of += 1;
    let what = t.g.get("what").and_then(Value::as_str).unwrap_or("").to_string();
    let line = t.g.get("line").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut h = crate::corridor_parts::section_hit(px, py, ux, uy, &line);
    if let Some((_, z)) = h
        && what == "elev"
        && !z.is_finite()
    {
        h = None;
        t.noz += 1;
    }
    if h.is_some() {
        t.found += 1;
    }
    h
}

/// `corridorPatch(surface, alignment, profile, asm)`: `asm` is `{ ...defaultAssembly(), ...asm }` already.
pub fn corridor_patch(surface: &Surface, alignment: Option<&Alignment>, profile: Option<&Profile>, a: &Assembly) -> CorridorPatch {
    let mut problems = Vec::new();
    let Some(alignment) = alignment.filter(|a| a.ok()) else { return empty(t("corr.err.al", &[])) };
    let Some(profile) = profile.filter(|p| p.ok()) else { return empty(t("corr.err.prof", &[])) };
    if !(a.cut > 0.0 && a.fill > 0.0) {
        return empty(t("corr.err.slopes", &[]));
    }
    let rail_on = a.rail.as_ref().and_then(|r| r.get("on")).is_some_and(|v| truthy(Some(v))); // 0.7.1 71.26
    let tpl_on = !rail_on && !a.regions.is_empty() && !a.templates.is_empty();
    let custom = !rail_on
        && !tpl_on
        && a.parts.as_ref().and_then(Value::as_object).is_some_and(|p| !arr(p.get("L")).is_empty() || !arr(p.get("R")).is_empty());
    let asm_j = serde_json::json!({ "parts": a.parts.clone().unwrap_or(Value::Null), "laneSlope": a.lane_slope, "lane": a.lane });
    let nc = if custom { crate::corridor_parts::nc_of(Some(&asm_j)) } else { a.lane_slope };
    let mut from = max(alignment.start, profile.start);
    let mut to = min(alignment.end, profile.end);
    if let Some(f) = a.from.filter(|f| f.is_finite()) {
        from = max(from, f);
    }
    if let Some(t) = a.to.filter(|t| t.is_finite()) {
        to = min(to, t);
    }
    if tpl_on && let Some(f) = a.regions.first().and_then(|r| r.get("from")).and_then(Value::as_f64) {
        from = max(from, f);
    }
    if !(to - from > 1e-6) {
        return empty(t("corr.err.overlap", &[]));
    }
    // stations: every step, the ends, the curve ends and the vertical curve ends
    let mut st: Vec<f64> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |v: f64, st: &mut Vec<f64>| {
        let k = if v == 0.0 {
            0
        } else if v.is_nan() {
            1
        } else {
            v.to_bits()
        };
        if seen.insert(k) {
            st.push(v);
        }
    };
    add(from, &mut st);
    add(to, &mut st);
    let step = if a.step > 0.0 { a.step } else { 10.0 };
    let grid_step = a.station_step.filter(|x| *x > 0.0).unwrap_or(step);
    let mut s = (from / grid_step).ceil() * grid_step;
    let mut guard = 0u64;
    while s < to && guard < 10_000_000 {
        add(round_fixed(s, 6), &mut st);
        s += grid_step;
        guard = guard.saturating_add(1);
    }
    for (k, _) in alignment.key_stations() {
        if k > from && k < to {
            add(k, &mut st);
        }
    }
    for c in &profile.curves {
        for s in [c.bvc, c.evc] {
            if s > from && s < to {
                add(s, &mut st);
            }
        }
    }
    if !a.extra_stations.is_empty() {
        // 0.13.2 #2598 (0.17: the project's unit decides): a station of the grid closer than `tol` to a named one is that one
        let tol = if a.units == "m" { 0.003 } else { 0.01 };
        let mut extras: Vec<f64> = Vec::new();
        for &es in &a.extra_stations {
            if es.is_finite() && es > from + tol && es < to - tol {
                let r = round_fixed(es, 6);
                if !extras.iter().any(|x: &f64| (*x - r).abs() < tol) {
                    extras.push(r);
                }
            }
        }
        for &es in &extras {
            st.retain(|x| *x == from || *x == to || (x - es).abs() >= tol);
        }
        for &es in &extras {
            if !st.iter().any(|x| (*x - es).abs() < 1e-12) {
                st.push(es);
            }
        }
    }
    if tpl_on {
        for r in &a.regions {
            if let Some(rf) = r.get("from").and_then(Value::as_f64)
                && rf > from
                && rf < to
            {
                add(rf, &mut st);
                let e = min(step * 0.01, 0.3);
                if rf - e > from {
                    add(round_fixed(rf - e, 6), &mut st);
                }
            }
        }
        // 0.11 SU.1941: a named value's row ends are sections
        for n in &a.named {
            for r in arr(n.get("rows")) {
                for key in ["sta0", "sta1"] {
                    if let Some(q) = r.get(key).and_then(Value::as_f64)
                        && q > from
                        && q < to
                    {
                        add(q, &mut st);
                    }
                }
            }
        }
    }
    let rp: Option<Value> = if rail_on {
        let rl = a.rail.clone().unwrap_or(Value::Null);
        let num = |k: &str| rl.get(k).and_then(Value::as_f64);
        let txt = |k: &str| rl.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        Some(crate::rail::cant_plan(alignment, &rl, num("speed"), num("minSpeed"), &a.units, &txt("id"), &txt("name")))
    } else {
        None
    };
    if let Some(rp) = &rp {
        for s in arr(rp.get("stations")).iter().filter_map(Value::as_f64) {
            if s > from && s < to {
                add(round_fixed(s, 6), &mut st);
            }
        }
    }
    let sp = match &a.sup {
        Some(sup) if sup.on && !rail_on => {
            Some(super_plan(alignment, Some(sup), nc, if custom { crate::corridor_parts::lane_run_width(Some(&asm_j)) } else { a.lane }))
        }
        _ => None,
    };
    if let Some(sp) = &sp {
        for s in super_stations(sp) {
            if s > from && s < to {
                add(round_fixed(s, 6), &mut st);
            }
        }
        problems.extend(sp.problems.iter().cloned());
    }
    crate::js::sort_by(&mut st, |x, y| x - y);
    let mut stations: Vec<f64> = Vec::new();
    for (i, &s) in st.iter().enumerate() {
        if i == 0 || st.get(i - 1).is_some_and(|&p| s - p > 1e-6) {
            stations.push(s);
        }
    }

    let sb = surface.bounds();
    let far = 2.0 * hypot(sb.max_x - sb.min_x, sb.max_y - sb.min_y);
    let log = std::cell::RefCell::new(Vec::<crate::point_controls::LogEntry>::new());
    let mut sections: Vec<Section> = Vec::new();
    let mut off = 0usize;
    let eps = if a.units == "m" { 0.003 } else { 0.01 };
    // 0.6 WL.25: the targets, each with its counts (a target without a line is a note, not a problem)
    let mut tgs: Vec<TgState> = a
        .targets
        .iter()
        .filter(|g| {
            g.get("side").and_then(Value::as_str).is_some_and(|s| crate::corridor_parts::TARGET_SIDES.contains(&s))
                && g.get("what").and_then(Value::as_str).is_some_and(|s| crate::corridor_parts::TARGET_WHAT.contains(&s))
                && g.get("part").and_then(Value::as_str).is_some_and(|s| crate::corridor_parts::TARGET_PARTS.contains(&s))
        })
        .map(|g| {
            let missing = g.get("line").and_then(Value::as_array).is_none_or(|l| l.len() < 2);
            TgState { g: g.clone(), found: 0, of: 0, missing, noz: 0 }
        })
        .collect();
    for &sta in &stations {
        let Some(p) = alignment.point_at(sta) else { continue };
        let Some(z0) = profile.elevation_at(sta) else { continue };
        let rx = p.dir.jsin();
        let ry = -p.dir.jcos(); // to the right
        let sl = match &sp {
            Some(sp) => slopes_at(sp, sta, nc),
            None => (nc, nc),
        };
        if let (Some(rp), Some(rl)) = (&rp, &a.rail) {
            // 0.7.1 71.26: the track's ballast top at this station's cant, then the daylight from the cess edge
            let h = crate::rail::cant_at(rp, sta);
            let hn = |k: &str| h.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            let shape = crate::rail::track_shape(rl, hn("L"), hn("R"), &a.units);
            let mut sides: [Vec<CP>; 2] = [Vec::new(), Vec::new()];
            let mut eop: [Option<CP>; 2] = [None, None];
            let mut sh: [Option<CP>; 2] = [None, None];
            for (k, sx) in [(0usize, -1.0f64), (1usize, 1.0f64)] {
                let ux = rx * sx;
                let uy = ry * sx;
                let side_name = if k == 0 { "L" } else { "R" };
                let mut det: Vec<CP> = arr(shape.get("top").and_then(|t| t.get(side_name)))
                    .iter()
                    .map(|q| {
                        let o = q.get("o").and_then(Value::as_f64).unwrap_or(f64::NAN);
                        let z = q.get("z").and_then(Value::as_f64).unwrap_or(f64::NAN);
                        CP {
                            part: None,
                            layers: None,
                            ctl: None,
                            x: p.x + rx * o,
                            y: p.y + ry * o,
                            z: z0 + z,
                            kind: None,
                            code: q.get("code").and_then(Value::as_str).map(str::to_string),
                        }
                    })
                    .collect();
                let Some(last) = det.last().cloned() else { continue };
                let r = cast_slope(surface, crate::geo::p2(last.x, last.y), ux, uy, last.z, a.cut, a.fill, 1.0, max(0.1, step / 20.0), far);
                if r.kind == "off" {
                    off += 1;
                }
                if let Some(e) = eop.get_mut(k) {
                    *e = det.iter().find(|q| q.code.as_deref() == Some("BSH")).cloned();
                }
                if let Some(h) = sh.get_mut(k) {
                    *h = Some(last);
                }
                det.push(CP { part: None, layers: None, ctl: None, x: r.x, y: r.y, z: r.z, kind: Some(r.kind), code: Some("DL".into()) });
                if let Some(side) = sides.get_mut(k) {
                    *side = det;
                }
            }
            let [l, r] = sides;
            let track = json!({
                "E": h.get("E").cloned().unwrap_or(Value::Null), "hL": hn("L"), "hR": hn("R"), "shape": shape,
                "p": { "x": p.x, "y": p.y }, "r": { "x": rx, "y": ry }, "z0": z0
            });
            sections.push(Section { sta, slopes: sp.as_ref().map(|_| sl), l, r, comps: None, region: None, eop, sh, track: Some(track) });
            continue;
        }
        if tpl_on {
            let ri = usize::try_from(crate::templates::region_at(&a.regions, sta).max(0)).unwrap_or(0);
            let reg = a.regions.get(ri).cloned().unwrap_or(Value::Null);
            let mut l: Vec<CP> = Vec::new();
            let mut r: Vec<CP> = Vec::new();
            let mut comps = serde_json::Map::new();
            let mut eop: [Option<CP>; 2] = [None, None];
            let mut sh: [Option<CP>; 2] = [None, None];
            for (k, sx) in [(0usize, -1.0f64), (1usize, 1.0f64)] {
                let ux = rx * sx;
                let uy = ry * sx;
                let side_name = if k == 0 { "L" } else { "R" };
                let side_def = reg.get(side_name).cloned().unwrap_or(Value::Null);
                let w = walk_templates_side(&side_def, p.x, p.y, ux, uy, sx, z0, a, surface, &a.templates, step, far, eps, sta, ri, &log);
                if w.dl.kind == Some("off") {
                    off += 1;
                }
                comps.insert(side_name.into(), Value::Array(w.comps));
                if let (Some(e), Some(h)) = (eop.get_mut(k), sh.get_mut(k)) {
                    *e = Some(w.eop.clone());
                    *h = Some(w.sh.clone());
                }
                if k == 0 {
                    l = w.det;
                } else {
                    r = w.det;
                }
            }
            sections.push(Section {
                sta,
                slopes: sp.as_ref().map(|_| sl),
                l,
                r,
                comps: Some(Value::Object(comps)),
                region: Some(ri),
                eop,
                sh,
                track: None,
            });
            continue;
        }
        if custom {
            // 0.7 D7.35: the parts of this side
            let mut sides: [Vec<CP>; 2] = [Vec::new(), Vec::new()];
            for (k, sx) in [(0usize, -1.0f64), (1usize, 1.0f64)] {
                let ux = rx * sx;
                let uy = ry * sx;
                let cl = CP { part: None, layers: None, ctl: None, x: p.x, y: p.y, z: z0, kind: None, code: Some("CL".into()) };
                let side_name = if k == 0 { "L" } else { "R" };
                let side_parts: Vec<Value> = match a.parts.as_ref().and_then(|pp| pp.get(side_name)) {
                    Some(v) if !arr(Some(v)).is_empty() => arr(Some(v)).to_vec(),
                    _ => crate::corridor_parts::preset_parts("rural", if a.units == "m" { "m" } else { "ft" }),
                };
                let dsl = if k == 0 { sl.0 } else { sl.1 } - nc;
                let no_end = if k == 0 { a.no_end_l } else { a.no_end_r };
                let wi = tg_of(&tgs, side_name, "width", "eop");
                let h_w_eop = tg_hit(&mut tgs, wi, p.x, p.y, ux, uy);
                let ei = tg_of(&tgs, side_name, "elev", "eop");
                let h_e_eop = tg_hit(&mut tgs, ei, p.x, p.y, ux, uy);
                let wsi = tg_of(&tgs, side_name, "width", "sh");
                let h_w_sh = tg_hit(&mut tgs, wsi, p.x, p.y, ux, uy);
                let esi = tg_of(&tgs, side_name, "elev", "sh");
                let h_e_sh = tg_hit(&mut tgs, esi, p.x, p.y, ux, uy);
                let hits = SideHits { w_eop: h_w_eop, e_eop: h_e_eop, w_sh: h_w_sh, e_sh: h_e_sh };
                let w = walk_side(&side_parts, p.x, p.y, ux, uy, z0, &cl, dsl, a, surface, step, far, eps, no_end, &hits);
                if w.dl.kind == Some("off") {
                    off += 1;
                }
                if let Some(side) = sides.get_mut(k) {
                    *side = w.det;
                }
            }
            let [l, r] = sides;
            sections.push(Section {
                sta,
                slopes: sp.as_ref().map(|_| sl),
                l,
                r,
                comps: None,
                region: None,
                eop: [None, None],
                sh: [None, None],
                track: None,
            });
            continue;
        }
        let mut sides: [Vec<CP>; 2] = [Vec::new(), Vec::new()];
        for (k, sx) in [(0usize, -1.0f64), (1usize, 1.0f64)] {
            let ux = rx * sx;
            let uy = ry * sx;
            let cl = CP { part: None, layers: None, ctl: None, x: p.x, y: p.y, z: z0, kind: None, code: None };
            let side_name = if k == 0 { "L" } else { "R" };
            let wi = tg_of(&tgs, side_name, "width", "eop");
            let h_w_eop = tg_hit(&mut tgs, wi, p.x, p.y, ux, uy);
            let ei = tg_of(&tgs, side_name, "elev", "eop");
            let h_e_eop = tg_hit(&mut tgs, ei, p.x, p.y, ux, uy);
            let wsi = tg_of(&tgs, side_name, "width", "sh");
            let h_w_sh = tg_hit(&mut tgs, wsi, p.x, p.y, ux, uy);
            let esi = tg_of(&tgs, side_name, "elev", "sh");
            let h_e_sh = tg_hit(&mut tgs, esi, p.x, p.y, ux, uy);
            let sl_side = if k == 0 { sl.0 } else { sl.1 };
            let lane_w = h_w_eop.map_or(a.lane, |(t, _)| t);
            let eop_z = h_e_eop.map_or(z0 - lane_w * sl_side, |(_, z)| z);
            let ls = if lane_w > 1e-9 { (z0 - eop_z) / lane_w } else { sl_side };
            let ss = if ls > a.shoulder_slope { ls } else { a.shoulder_slope }; // the low side's shoulder no flatter than its lane
            let eop =
                CP { part: None, layers: None, ctl: None, x: p.x + ux * lane_w, y: p.y + uy * lane_w, z: eop_z, kind: None, code: None };
            let sh_w = h_w_sh.map_or(a.shoulder, |(t, _)| max(0.0, t - lane_w));
            let sh = CP {
                part: None,
                layers: None,
                ctl: None,
                x: eop.x + ux * sh_w,
                y: eop.y + uy * sh_w,
                z: h_e_sh.map_or(eop.z - sh_w * ss, |(_, z)| z),
                kind: None,
                code: None,
            };
            let no_end = if k == 0 { a.no_end_l } else { a.no_end_r };
            // 0.13.2 #2564: no end condition = the side stops at the outer edge of the pavement
            let dl = if no_end {
                CP { part: None, layers: None, ctl: None, x: sh.x + ux * eps, y: sh.y + uy * eps, z: sh.z, kind: Some("flat"), code: None }
            } else {
                let r = cast_slope(surface, crate::geo::p2(sh.x, sh.y), ux, uy, sh.z, a.cut, a.fill, 1.0, max(0.1, step / 20.0), far);
                if r.kind == "off" {
                    off += 1;
                }
                CP { part: None, layers: None, ctl: None, x: r.x, y: r.y, z: r.z, kind: Some(r.kind), code: None }
            };
            if let Some(side) = sides.get_mut(k) {
                *side = vec![cl, eop, sh, dl];
            }
        }
        let [l, r] = sides;
        sections.push(Section {
            sta,
            slopes: sp.as_ref().map(|_| sl),
            l,
            r,
            comps: None,
            region: None,
            eop: [None, None],
            sh: [None, None],
            track: None,
        });
    }
    if sections.len() < 2 {
        return empty(t("corr.err.two", &[]));
    }
    if off > 0 {
        problems.push(tr!("corr.off", n = off));
    }
    let cp0 = CP { part: None, layers: None, ctl: None, x: f64::NAN, y: f64::NAN, z: f64::NAN, kind: None, code: None };
    let line = |left: bool, k: usize| -> Vec<CP> {
        sections.iter().map(|s| (if left { &s.l } else { &s.r }).get(k).cloned().unwrap_or_else(|| cp0.clone())).collect()
    };
    let lines: Vec<(String, Vec<CP>)> = if tpl_on || rail_on {
        // 0.9 SU.1110: the corridor's seven lines, then a line for every code; a code that stops and starts again (another region) gets one
        // line per run
        let pick = |left: bool, which: u8| -> Vec<CP> {
            sections
                .iter()
                .map(|s| {
                    let k = usize::from(!left);
                    let q = match which {
                        1 => s.eop.get(k).cloned().flatten(),
                        2 => s.sh.get(k).cloned().flatten(),
                        _ => (if left { &s.l } else { &s.r }).last().cloned(),
                    };
                    q.unwrap_or_else(|| cp0.clone())
                })
                .collect()
        };
        let mut ls: Vec<(String, Vec<CP>)> = vec![
            ("CL".into(), line(true, 0)),
            ("EOP_L".into(), pick(true, 1)),
            ("SH_L".into(), pick(true, 2)),
            ("DL_L".into(), pick(true, 3)),
            ("EOP_R".into(), pick(false, 1)),
            ("SH_R".into(), pick(false, 2)),
            ("DL_R".into(), pick(false, 3)),
        ];
        for (side_name, left) in [("L", true), ("R", false)] {
            if rail_on {
                // 0.7.1 71.26: a line for every other code of the first section (SLP_L, BSH_R, BTOE_L, CESS_R …)
                let first = sections.first().map(|s| if left { &s.l } else { &s.r });
                let mut codes: Vec<String> = Vec::new();
                for q in first.into_iter().flatten() {
                    if let Some(cd) = q.code.as_deref().filter(|cd| *cd != "DL" && *cd != "EOP")
                        && !codes.iter().any(|x| x == cd)
                    {
                        codes.push(cd.to_string());
                    }
                }
                for cd in codes {
                    let key = format!("{cd}_{side_name}");
                    if ls.iter().any(|(k, _)| k == &key) {
                        continue;
                    }
                    let pts: Vec<CP> = sections
                        .iter()
                        .filter_map(|s| (if left { &s.l } else { &s.r }).iter().find(|q| q.code.as_deref() == Some(cd.as_str())).cloned())
                        .collect();
                    ls.push((key, pts));
                }
                continue;
            }
            let mut codes: Vec<String> = Vec::new();
            for sec in &sections {
                for q in if left { &sec.l } else { &sec.r } {
                    if let Some(cd) = q.code.as_deref().filter(|cd| !cd.is_empty() && *cd != "DL" && *cd != "CL")
                        && !codes.iter().any(|x| x == cd)
                    {
                        codes.push(cd.to_string());
                    }
                }
            }
            for cd in codes {
                let mut run: Vec<CP> = Vec::new();
                let mut n = 0usize;
                let mut flush = |run: &mut Vec<CP>, n: &mut usize, ls: &mut Vec<(String, Vec<CP>)>| {
                    if run.len() >= 2 {
                        *n += 1;
                        let key = format!("{cd}_{side_name}{}", if *n > 1 { format!(".{n}") } else { String::new() });
                        if !ls.iter().any(|(k, _)| k == &key) {
                            ls.push((key, std::mem::take(run)));
                        }
                    }
                    run.clear();
                };
                for s in &sections {
                    let v = if left { &s.l } else { &s.r };
                    match v.iter().find(|x| x.code.as_deref() == Some(cd.as_str())) {
                        Some(q) => run.push(q.clone()),
                        None => flush(&mut run, &mut n, &mut ls),
                    }
                }
                flush(&mut run, &mut n, &mut ls);
            }
        }
        ls
    } else if custom {
        // 0.7 D7.35: a line for every other code (FL_L, TOC_R, WALK_L …)
        let dl_line = |left: bool| -> Vec<CP> {
            sections.iter().map(|s| (if left { &s.l } else { &s.r }).last().cloned().unwrap_or_else(|| cp0.clone())).collect()
        };
        let sh_line = |left: bool| -> Vec<CP> {
            sections
                .iter()
                .map(|s| {
                    let v = if left { &s.l } else { &s.r };
                    v.len().checked_sub(2).and_then(|i| v.get(i).cloned()).unwrap_or_else(|| cp0.clone())
                })
                .collect()
        };
        let eop_line = |left: bool| -> Vec<CP> {
            sections
                .iter()
                .map(|s| {
                    let v = if left { &s.l } else { &s.r };
                    v.iter()
                        .find(|q| q.code.as_deref() == Some("EOP"))
                        .cloned()
                        .unwrap_or_else(|| v.first().cloned().unwrap_or_else(|| cp0.clone()))
                })
                .collect()
        };
        let mut ls: Vec<(String, Vec<CP>)> = vec![
            ("CL".into(), line(true, 0)),
            ("EOP_L".into(), eop_line(true)),
            ("SH_L".into(), sh_line(true)),
            ("DL_L".into(), dl_line(true)),
            ("EOP_R".into(), eop_line(false)),
            ("SH_R".into(), sh_line(false)),
            ("DL_R".into(), dl_line(false)),
        ];
        for (side_name, left) in [("L", true), ("R", false)] {
            let mut codes: Vec<String> = Vec::new();
            if let Some(first) = sections.first() {
                let v = if left { &first.l } else { &first.r };
                for q in v {
                    if let Some(cd) = q.code.as_deref().filter(|cd| *cd != "DL" && *cd != "EOP")
                        && !codes.iter().any(|x| x == cd)
                    {
                        codes.push(cd.to_string());
                    }
                }
            }
            for cd in codes {
                let key = format!("{cd}_{side_name}");
                if ls.iter().any(|(k, _)| k == &key) {
                    continue;
                }
                let pts: Vec<CP> = sections
                    .iter()
                    .filter_map(|s| {
                        let v = if left { &s.l } else { &s.r };
                        v.iter().find(|q| q.code.as_deref() == Some(cd.as_str())).cloned()
                    })
                    .collect();
                ls.push((key, pts));
            }
        }
        ls
    } else {
        vec![
            ("CL".into(), line(true, 0)),
            ("EOP_L".into(), line(true, 1)),
            ("SH_L".into(), line(true, 2)),
            ("DL_L".into(), line(true, 3)),
            ("EOP_R".into(), line(false, 1)),
            ("SH_R".into(), line(false, 2)),
            ("DL_R".into(), line(false, 3)),
        ]
    };
    let outer_pts = |left: bool| -> Vec<CP> {
        sections
            .iter()
            .map(|s| {
                let side = if left { &s.l } else { &s.r };
                side.last().cloned().unwrap_or_else(|| cp0.clone())
            })
            .collect()
    };
    let mut region: Vec<P3> = outer_pts(true).iter().map(|q| P3 { x: q.x, y: q.y, z: q.z }).collect();
    region.extend(outer_pts(false).iter().rev().map(|q| P3 { x: q.x, y: q.y, z: q.z }));
    // neighbouring sections must not cross (they do on the inside of a curve tighter than the corridor)
    let mut crossing = false;
    'outer: for w in sections.windows(2) {
        let [sa, sb] = w else { continue };
        for left in [true, false] {
            let (a1, b1) = if left { (&sa.l, &sb.l) } else { (&sa.r, &sb.r) };
            let (Some(a0), Some(a3), Some(b0), Some(b3)) = (a1.first(), a1.last(), b1.first(), b1.last()) else { continue };
            if crate::grading::proper_cross((a0.x, a0.y), (a3.x, a3.y), (b0.x, b0.y), (b3.x, b3.y)) {
                crossing = true;
                break 'outer;
            }
        }
    }
    if crossing || (problems.is_empty() && self_crosses(&region)) {
        problems.push(t("corr.cross", &[]));
    }
    let mut points = Vec::new();
    for s in &sections {
        for q in &s.l {
            points.push(P3 { x: q.x, y: q.y, z: q.z });
        }
        for q in s.r.iter().skip(1) {
            points.push(P3 { x: q.x, y: q.y, z: q.z });
        }
    }
    let mut breaklines: Vec<Breakline> = lines
        .iter()
        .map(|(name, pts)| Breakline {
            name: name.clone(),
            pts: pts.iter().map(|q| P3 { x: q.x, y: q.y, z: q.z }).collect(),
            from_group: false,
            terrain_support: false,
        })
        .collect();
    // every section across (so the triangles follow the sections, and the ends close the corridor)
    for s in &sections {
        let mut pts: Vec<P3> = s.l.iter().rev().map(|q| P3 { x: q.x, y: q.y, z: q.z }).collect();
        pts.extend(s.r.iter().skip(1).map(|q| P3 { x: q.x, y: q.y, z: q.z }));
        breaklines.push(Breakline { name: "section".into(), pts, from_group: false, terrain_support: false });
    }
    let components = if tpl_on { component_quantities(&sections) } else { Vec::new() };
    let controls = if log.borrow().is_empty() { None } else { Some(crate::point_controls::log_rows(&log.borrow())) };
    // 0.7.1 71.24: each part with courses, its inner and outer top edge at every section
    let mut courses: Vec<Value> = Vec::new();
    if custom {
        for (side_name, left) in [("L", true), ("R", false)] {
            let Some(det0) = sections.first().map(|s| if left { &s.l } else { &s.r }) else { continue };
            for (k, q) in det0.iter().enumerate() {
                if k == 0 || q.layers.is_none() {
                    continue;
                }
                let Some(inner) = det0.get(k - 1).and_then(|i| i.code.clone()) else { continue };
                let mut edges: Vec<Value> = Vec::new();
                for sc in &sections {
                    let d = if left { &sc.l } else { &sc.r };
                    let o = d.iter().find(|x| x.code == q.code);
                    let i = d.iter().find(|x| x.code.as_deref() == Some(inner.as_str()));
                    if let (Some(o), Some(i)) = (o, i) {
                        edges.push(json!({
                            "sta": crate::js::jnum(sc.sta),
                            "i": { "x": crate::js::jnum(i.x), "y": crate::js::jnum(i.y), "z": crate::js::jnum(i.z) },
                            "o": { "x": crate::js::jnum(o.x), "y": crate::js::jnum(o.y), "z": crate::js::jnum(o.z) }
                        }));
                    }
                }
                if edges.len() >= 2 {
                    courses.push(json!({ "side": side_name, "code": q.code, "part": q.part, "layers": q.layers, "edges": edges }));
                }
            }
        }
    }
    let tg_info: Vec<Value> = tgs
        .iter()
        .map(|t| {
            let mut o = t.g.as_object().cloned().unwrap_or_default();
            o.remove("line");
            o.insert("missing".into(), Value::Bool(t.missing));
            o.insert("found".into(), Value::from(t.found));
            o.insert("of".into(), Value::from(t.of));
            if t.noz > 0 {
                o.insert("noz".into(), Value::from(t.noz));
            }
            Value::Object(o)
        })
        .collect();
    let rail = match (&rp, &a.rail) {
        (Some(rp), Some(rl)) => {
            let secs: Vec<Value> = sections.iter().map(Section::site_json).collect();
            Some(
                json!({ "plan": rp, "rail": rl, "units": a.units, "quantities": crate::rail::track_quantities(Some(&Value::Array(secs)), Some(rl), &a.units) }),
            )
        }
        _ => None,
    };
    let info = Info {
        sections,
        lines,
        from: Some(from),
        to: Some(to),
        assembly: Some(a.clone()),
        sup: sp,
        full: true,
        components,
        controls,
        targets: Some(tg_info),
        courses: Some(courses),
        rail,
    };
    CorridorPatch { patch: Patch { problems, region: Some(region), points, breaklines, info: info.j(), ..Patch::default() }, info }
}

/// `{ ...defaultAssembly(units), ...asm }` from a corridor object (trusted / cleaned).
pub fn read_assembly(v: &Value, units: &str) -> Assembly {
    let d = default_assembly(units);
    let n = |k: &str, dv: f64| v.get(k).map_or(dv, |x| crate::js::numf(Some(x)));
    let ids: Vec<String> = read_templates(v.get("templates"), units).keys().cloned().collect();
    let regions = crate::templates::clean_regions(v.get("regions"), &ids).map(|r| arr(Some(&r)).to_vec()).unwrap_or_default();
    let named = if regions.is_empty() {
        Vec::new()
    } else {
        crate::templates::clean_named(v.get("named")).map(|x| arr(Some(&x)).to_vec()).unwrap_or_default()
    };
    let no_end = v.get("noEnd").filter(|x| x.is_object());
    Assembly {
        lane: n("lane", d.lane),
        lane_slope: n("laneSlope", d.lane_slope),
        shoulder: n("shoulder", d.shoulder),
        shoulder_slope: n("shoulderSlope", d.shoulder_slope),
        cut: n("cut", d.cut),
        fill: n("fill", d.fill),
        step: n("step", d.step),
        on: v.get("on").and_then(Value::as_bool),
        sup: v.get("super").filter(|s| s.is_object()).map(crate::superelev::read_super),
        templates: read_templates(v.get("templates"), units),
        regions,
        station_step: v.get("stationStep").and_then(Value::as_f64).filter(|x| *x > 0.0),
        extra_stations: arr(v.get("extraStations")).iter().filter_map(Value::as_f64).filter(|x| x.is_finite()).collect(),
        from: v.get("from").and_then(Value::as_f64).filter(|x| x.is_finite()),
        to: v.get("to").and_then(Value::as_f64).filter(|x| x.is_finite()),
        pc: crate::point_controls::clean_pc(v.get("pc")),
        named,
        no_end_l: no_end.and_then(|x| x.get("L")) == Some(&Value::Bool(true)),
        no_end_r: no_end.and_then(|x| x.get("R")) == Some(&Value::Bool(true)),
        units: d.units,
        parts: crate::corridor_parts::clean_sides(v.get("parts"), units),
        targets: crate::corridor_parts::clean_targets(v.get("targets")),
        ctl_env: None,
        ranges: arr(v.get("ranges")).to_vec(),
        rail: v.get("rail").filter(|r| r.is_object()).cloned(),
    }
}

/// The templates of a corridor: an array of template records (or a map of id → template).
pub fn read_templates(v: Option<&Value>, units: &str) -> std::collections::HashMap<String, Value> {
    let mut out = std::collections::HashMap::new();
    let mut push = |t: &Value| {
        if let Some(c) = crate::templates::clean_template(Some(t), units)
            && let Some(id) = c.get("id").and_then(Value::as_str)
        {
            out.insert(id.to_string(), c);
        }
    };
    if let Some(a) = v.and_then(Value::as_array) {
        for t in a {
            push(t);
        }
    } else if let Some(o) = v.and_then(Value::as_object) {
        for (id, t) in o {
            let mut t = t.clone();
            if let Some(m) = t.as_object_mut() {
                m.entry("id".to_string()).or_insert_with(|| Value::String(id.clone()));
            }
            push(&t);
        }
    }
    out
}

struct WalkTpl {
    det: Vec<CP>,
    dl: CP,
    comps: Vec<Value>,
    /// where the pavement ends (the last point of the last use before the end condition) and the point before the daylight
    eop: CP,
    sh: CP,
}

/// The next code in a side: the base name, then base2, base3 for repeats (as the JS `code(base)`).
fn next_code(seen: &mut std::collections::HashMap<String, usize>, base: &str) -> String {
    let n = seen.entry(base.to_string()).or_insert(0);
    *n += 1;
    if *n > 1 { format!("{base}{n}") } else { base.to_string() }
}

/// The WL.25 hits of one side at one section: the section-line crossing `(t, z)` for the edge of pavement and the
/// shoulder, each a width or an elevation target (`None` when no target or no crossing).
#[derive(Clone, Copy, Default)]
struct SideHits {
    w_eop: Option<(f64, f64)>,
    e_eop: Option<(f64, f64)>,
    w_sh: Option<(f64, f64)>,
    e_sh: Option<(f64, f64)>,
}

/// corridor.js `walkSide`: one side of one section from its parts (0.7 D7.35). `det` = the centreline and every part
/// edge out, `dl` = the daylight (or the edge point for a `noEnd` side). The side's WL.25 hits move the lane run's end
/// (its width and elevation) and the last part with a width (the shoulder).
#[allow(clippy::too_many_arguments)]
fn walk_side(
    parts: &[Value],
    px: f64,
    py: f64,
    ux: f64,
    uy: f64,
    z0: f64,
    cl: &CP,
    dsl: f64,
    a: &Assembly,
    surface: &Surface,
    step: f64,
    far: f64,
    eps: f64,
    no_end: bool,
    hits: &SideHits,
) -> WalkTpl {
    let ty_of = |q: &&Value| q.get("type").and_then(Value::as_str).unwrap_or("").to_string();
    let day = parts.iter().find(|q| ty_of(q) == "daylight");
    let body: Vec<&Value> = parts.iter().filter(|q| ty_of(q) != "daylight").collect();
    let mut run = 0usize;
    while run < body.len() && ty_of(&body[run]) == "lane" {
        run += 1;
    }
    let mut lw: Option<usize> = None;
    for (i, q) in body.iter().enumerate() {
        if ty_of(q) != "curb" && q.get("w").and_then(Value::as_f64).is_some_and(|w| w > 1e-9) {
            lw = Some(i);
        }
    }
    let mut det = vec![cl.clone()];
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut t = 0.0f64;
    let mut z = z0;
    let mut prev: Option<f64> = None;
    for (i, q) in body.iter().enumerate() {
        let ty = ty_of(q);
        let f = |k: &str| q.get(k).and_then(Value::as_f64);
        if ty == "curb" {
            let h = f("h").unwrap_or(0.0);
            let w = f("w").unwrap_or(0.0);
            let drop = f("drop").unwrap_or(0.0);
            t += eps;
            z += h;
            let cd = next_code(&mut seen, "TOC");
            det.push(CP { part: None, layers: None, ctl: None, x: px + ux * t, y: py + uy * t, z, kind: None, code: Some(cd) });
            t += w;
            let cd = next_code(&mut seen, "BOC");
            det.push(CP { part: None, layers: None, ctl: None, x: px + ux * t, y: py + uy * t, z, kind: None, code: Some(cd) });
            if drop > 0.0 {
                t += eps;
                z -= drop;
                let cd = next_code(&mut seen, "BC");
                det.push(CP { part: None, layers: None, ctl: None, x: px + ux * t, y: py + uy * t, z, kind: None, code: Some(cd) });
            }
            continue;
        }
        let mut w = f("w").unwrap_or(f64::NAN);
        if let Some((wt, _)) = hits.w_eop
            && run > 0
            && i + 1 == run
        {
            w = max(0.0, wt - t);
        }
        if let Some((wt, _)) = hits.w_sh
            && lw == Some(i)
        {
            w = max(0.0, wt - t);
        }
        if !(w > 1e-9) {
            continue;
        }
        let mut slope = f("slope").unwrap_or(f64::NAN);
        if ty == "lane" {
            slope += dsl;
        } else if ty == "shoulder"
            && i == run
            && let Some(pv) = prev
        {
            slope = if pv > slope { pv } else { slope };
        }
        if ty == "lane"
            && let Some((_, hz)) = hits.e_eop
            && run > 0
            && i + 1 == run
        {
            // the edge of pavement takes the line's elevation: every lane in the run falls at the one slope that gets there
            let total = t + w;
            slope = if total > 1e-9 { (z0 - hz) / total } else { slope };
            z = z0 - t * slope;
            for d in det.iter_mut() {
                if let Some(cd) = d.code.as_deref()
                    && cd.starts_with("LANE")
                {
                    d.z = z0 - hypot(d.x - px, d.y - py) * slope;
                }
            }
        }
        t += w;
        z -= w * slope;
        let cd = if ty == "lane" {
            if i + 1 == run { "EOP".to_string() } else { next_code(&mut seen, "LANE") }
        } else {
            next_code(&mut seen, crate::corridor_parts::part_code(&ty).unwrap_or("P"))
        };
        det.push(CP { part: None, layers: None, ctl: None, x: px + ux * t, y: py + uy * t, z, kind: None, code: Some(cd) });
        // 0.7.1 71.24: the courses under the stretch that ends here
        if let Some(ls) = q.get("layers").and_then(Value::as_array).filter(|l| !l.is_empty())
            && let Some(last) = det.last_mut()
        {
            last.part = Some(ty.clone());
            last.layers = Some(ls.to_vec());
        }
        if ty == "lane" {
            prev = Some(slope);
        }
        if let Some((_, hz)) = hits.e_sh
            && lw == Some(i)
        {
            z = hz;
            if let Some(last) = det.last_mut() {
                last.z = z;
            }
        }
    }
    let sh = det.last().cloned().unwrap_or_else(|| cl.clone());
    let dl = if no_end {
        edge_end(&sh, ux, uy, eps)
    } else {
        let day_cut = day.and_then(|q| q.get("cut")).and_then(Value::as_f64).filter(|x| *x != 0.0).unwrap_or(a.cut);
        let day_fill = day.and_then(|q| q.get("fill")).and_then(Value::as_f64).filter(|x| *x != 0.0).unwrap_or(a.fill);
        let r = cast_slope(surface, crate::geo::p2(sh.x, sh.y), ux, uy, sh.z, day_cut, day_fill, 1.0, max(0.1, step / 20.0), far);
        CP { part: None, layers: None, ctl: None, x: r.x, y: r.y, z: r.z, kind: Some(r.kind), code: Some("DL".into()) }
    };
    det.push(dl.clone());
    let eop = det.iter().find(|q| q.code.as_deref() == Some("EOP")).cloned().unwrap_or_else(|| cl.clone());
    let sh = det.len().checked_sub(2).and_then(|i| det.get(i).cloned()).unwrap_or_else(|| cl.clone());
    WalkTpl { det, dl, comps: Vec::new(), eop, sh }
}

#[allow(clippy::too_many_arguments)]
fn walk_templates_side(
    side_def: &Value,
    px: f64,
    py: f64,
    ux: f64,
    uy: f64,
    sx: f64,
    z0: f64,
    a: &Assembly,
    surface: &Surface,
    templates: &std::collections::HashMap<String, Value>,
    step: f64,
    far: f64,
    eps: f64,
    sta: f64,
    ri: usize,
    log: &std::cell::RefCell<Vec<crate::point_controls::LogEntry>>,
) -> WalkTpl {
    let cl = CP { part: None, layers: None, ctl: None, x: px, y: py, z: z0, kind: None, code: Some("CL".into()) };
    let mut det = vec![cl.clone()];
    let mut comps: Vec<Value> = Vec::new();
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let cl_keep = cl.clone();
    let mut dl: Option<CP> = None;
    let mut eop = cl.clone();
    let mut base_o = 0.0f64;
    let mut base_z = z0;
    let mut last_o = 0.0f64;
    let mut uses: Vec<(Value, bool, usize)> = Vec::new();
    for (k, u) in arr(side_def.get("uses")).iter().enumerate() {
        uses.push((u.clone(), false, k));
    }
    if let Some(e) = side_def.get("end").filter(|e| e.is_object()) {
        let k = uses.len();
        uses.push((e.clone(), true, k));
    }
    let mut tpl_miss: Vec<String> = Vec::new();
    let ground = |o: f64| -> Option<f64> {
        let (x, y) = (px + ux * o, py + uy * o);
        surface.elevation_at(x, y, 1e-6).filter(|z| z.is_finite())
    };
    let cast = |bo: f64, bz: f64, cut: f64, fill: f64| -> String {
        let (x, y) = (px + ux * bo, py + uy * bo);
        let r = cast_slope(surface, crate::geo::p2(x, y), ux, uy, bz, cut, fill, 1.0, max(0.1, step / 20.0), far);
        r.kind.to_string()
    };
    for (u, end, k) in &uses {
        if dl.is_some() {
            break;
        }
        let tpl_id = u.get("tpl").and_then(Value::as_str).unwrap_or("");
        let Some(tpl) = templates.get(tpl_id) else {
            if !tpl_miss.iter().any(|x| x == tpl_id) {
                tpl_miss.push(tpl_id.to_string());
            }
            continue;
        };
        // 0.11 SU.1941: the corridor's named values at this station win over the use's fixed params
        let named = (!a.named.is_empty()).then(|| crate::templates::named_at(&a.named, sta));
        let params = match &named {
            Some(nm) => {
                let mut m = u.get("params").and_then(Value::as_object).cloned().unwrap_or_default();
                if let Some(no) = nm.as_object() {
                    for (k, v) in no {
                        m.insert(k.clone(), v.clone());
                    }
                }
                Value::Object(m)
            }
            None => u.get("params").cloned().unwrap_or(Value::Null),
        };
        let origin = (base_o, base_z);
        let mut cast_out = (0.0, 0.0, String::new());
        let cast_fn = |bo: f64, bz: f64, cut: f64, fill: f64| -> (f64, f64, String) {
            let (x, y) = (px + ux * bo, py + uy * bo);
            let r = cast_slope(surface, crate::geo::p2(x, y), ux, uy, bz, cut, fill, 1.0, max(0.1, step / 20.0), far);
            let d = (r.x - x) * ux + (r.y - y) * uy;
            (bo + d, r.z, r.kind.to_string())
        };
        let _ = (&mut cast_out, &cast);
        // 0.13 WB.10: the use's point controls (point-controls.js) on this side of this section
        let resolved = match (a.ctl_env.as_deref(), crate::point_controls::clean_ctl(u.get("ctl"))) {
            (Some(env), Some(ctl)) => crate::point_controls::resolve_ctl(Some(&ctl), &env.alignment_id, &|id| {
                if id.starts_with("oa") {
                    env.offsets
                        .iter()
                        .find(|(i, _, _, _)| i == id)
                        .map(|(_, n, _, oa)| crate::point_controls::Source::Offset { name: n.clone(), oa: oa.clone() })
                } else {
                    env.alignments.iter().find(|(i, _, _, _)| i == id).map(|(_, n, al, pr)| crate::point_controls::Source::Line {
                        kind: "alignment",
                        name: n.clone(),
                        al: al.clone(),
                        prof: pr.clone(),
                    })
                }
            }),
            _ => Vec::new(),
        };
        let rates = a.pc.as_ref();
        let right_x = ux * sx;
        let right_y = uy * sx;
        let sec = crate::point_controls::Sec {
            sta,
            px,
            py,
            dir: right_x.atan2(-right_y),
            rx: right_x,
            ry: right_y,
            sx,
            z0,
            side: if sx < 0.0 { "L" } else { "R" },
            region: i64::try_from(ri).unwrap_or(0),
            use_: i64::try_from(*k).unwrap_or(0),
        };
        let tpl_id_c = tpl_id.to_string();
        let hook = |q: &Value, o: f64, _z: f64, pts: &serde_json::Map<String, Value>| -> Option<(Option<f64>, Option<f64>, String)> {
            let code = q.get("code").and_then(Value::as_str).unwrap_or("").to_string();
            let kind = q.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
            let mut pm: std::collections::HashMap<String, (f64, Option<f64>)> = std::collections::HashMap::new();
            for (kk, vv) in pts {
                let oo = vv.get("o").and_then(Value::as_f64).unwrap_or(0.0);
                let zz = vv.get("z").and_then(Value::as_f64);
                pm.insert(kk.clone(), (oo, zz));
            }
            let mut lg = log.borrow_mut();
            let mut c = crate::point_controls::Control { resolved: &resolved, rates, sec, log: &mut lg, tpl_id: tpl_id_c.clone() };
            let out = c.eval(&crate::point_controls::ControlPoint { code, kind }, o, &pm)?;
            Some((
                out.get("o").and_then(Value::as_f64),
                out.get("z").and_then(Value::as_f64),
                out.get("mark").and_then(Value::as_str).unwrap_or("").to_string(),
            ))
        };
        // s-3311: station-to-station point controls of a feature template wrap the use's own controls (not for the end condition)
        let ranged = |q: &Value, o: f64, z: f64, pts: &serde_json::Map<String, Value>| -> ControlOut {
            let was = if resolved.is_empty() { None } else { hook(q, o, z, pts) };
            range_control(&a.ranges, sta, px, py, ux, uy, q, was)
        };
        let control: Option<crate::templates::ControlHook<'_>> = if !a.ranges.is_empty() && !*end {
            Some(&ranged)
        } else if resolved.is_empty() {
            None
        } else {
            Some(&hook)
        };
        // 0.6 WL.25: a use's resolved target lines move its template points (`u.lines`, from its `targets`)
        let lines_obj = u.get("lines").and_then(Value::as_object).cloned().unwrap_or_default();
        let hit_fn = |code: &str, what: &str| -> Option<(Option<f64>, Option<f64>)> {
            let line = lines_obj.get(code)?.as_array()?;
            if line.len() < 2 {
                return None;
            }
            let h = crate::corridor_parts::section_hit(px, py, ux, uy, line)?;
            if what == "width" {
                Some((Some(h.0), None))
            } else if h.1.is_finite() {
                Some((None, Some(h.1)))
            } else {
                None
            }
        };
        let hit: Option<crate::templates::Hit<'_>> = Some(&hit_fn);
        let r = crate::templates::eval_template(
            tpl,
            if params.is_object() { Some(&params) } else { None },
            origin.0,
            origin.1,
            Some(&ground),
            Some(&cast_fn),
            hit,
            control,
        );
        // s-3311 (2026-12-26): "no end condition" also takes off a template's OWN tie to the ground (a side slope, a to-the-ground point or
        // a wall at its end), as templates are usually drawn
        let (mut top, mut ends, mut comp, mut attach) = (r.top.clone(), r.end, r.comps.clone(), r.attach.clone());
        if side_def.get("noEnd") == Some(&Value::Bool(true)) && ends {
            let mut tie: Vec<String> = Vec::new();
            for q in arr(tpl.get("points")) {
                if matches!(q.get("kind").and_then(Value::as_str), Some("daylight" | "ground" | "wall")) {
                    let c = q.get("code").and_then(Value::as_str).unwrap_or("");
                    tie.push(c.to_string());
                    tie.push(format!("{c}_I"));
                }
            }
            while top.last().is_some_and(|q| tie.iter().any(|t| Some(t.as_str()) == q.get("code").and_then(Value::as_str))) {
                top.pop();
            }
            comp.retain(|cp| !(truthy(cp.get("wall")) && tie.contains(&string_of(cp.get("wall")))));
            attach = top.last().cloned().unwrap_or_else(|| json!({ "o": base_o, "z": base_z }));
            ends = false;
        }
        for q in &top {
            let qo = q.get("o").and_then(Value::as_f64).unwrap_or(f64::NAN);
            let qz = q.get("z").and_then(Value::as_f64).unwrap_or(f64::NAN);
            let o = qo.max(last_o + eps);
            last_o = o;
            let code0 = q.get("code").and_then(Value::as_str).unwrap_or("P").to_string();
            let n = seen.entry(code0.clone()).or_insert(0);
            *n += 1;
            let code = if *n > 1 { format!("{code0}{n}") } else { code0 };
            let off = q.get("kind").and_then(Value::as_str) == Some("off");
            det.push(CP {
                part: None,
                layers: None,
                ctl: None,
                x: px + ux * o,
                y: py + uy * o,
                z: qz,
                kind: off.then_some("off"),
                code: Some(code),
            });
            if let Some(m) = q.get("ctl").and_then(Value::as_str).filter(|m| !m.is_empty())
                && let Some(l) = det.last_mut()
            {
                l.ctl = Some(m.to_string());
            }
        }
        for cp in &comp {
            let key = format!(
                "{}:{}:{}",
                if *end { "E".to_string() } else { format!("P{k}") },
                tpl_id,
                cp.get("k").and_then(Value::as_f64).unwrap_or(0.0)
            );
            let mut o = serde_json::Map::new();
            o.insert("key".into(), Value::String(key));
            o.insert("use".into(), Value::from(*k));
            o.insert("end".into(), Value::Bool(*end));
            o.insert("tpl".into(), Value::String(tpl_id.to_string()));
            for f in ["name", "material", "kind", "poly", "area"] {
                if let Some(v) = cp.get(f) {
                    o.insert(f.into(), v.clone());
                }
            }
            if cp.get("wall").is_some() {
                o.insert("wall".into(), Value::Bool(true));
                if let Some(h) = cp.get("h") {
                    o.insert("h".into(), h.clone());
                }
            }
            comps.push(Value::Object(o));
        }
        if ends {
            if let Some(lastd) = det.last().cloned() {
                let mut d = lastd;
                d.code = Some("DL".into());
                let lk = top.last().and_then(|t| t.get("kind")).and_then(Value::as_str);
                d.kind = if lk == Some("off") {
                    Some("off")
                } else if d.z > base_z + 1e-9 {
                    Some("cut")
                } else if d.z < base_z - 1e-9 {
                    Some("fill")
                } else {
                    Some("flat")
                };
                if let Some(l) = det.last_mut() {
                    *l = d.clone();
                }
                dl = Some(d);
            }
            break;
        }
        let ao = attach.get("o").and_then(Value::as_f64).unwrap_or(base_o);
        let az = attach.get("z").and_then(Value::as_f64).unwrap_or(base_z);
        base_o = ao;
        base_z = az;
        if !*end && let Some(l) = det.last() {
            eop = l.clone();
        }
    }
    let dl = match dl {
        Some(d) => d,
        None => {
            let sh0 = det.last().cloned().unwrap_or_else(|| cl.clone());
            if side_def.get("noEnd") == Some(&Value::Bool(true)) {
                let d = edge_end(&sh0, ux, uy, eps);
                det.push(d.clone());
                d
            } else {
                let r = cast_slope(surface, crate::geo::p2(sh0.x, sh0.y), ux, uy, sh0.z, a.cut, a.fill, 1.0, max(0.1, step / 20.0), far);
                let d = CP { part: None, layers: None, ctl: None, x: r.x, y: r.y, z: r.z, kind: Some(r.kind), code: Some("DL".into()) };
                det.push(d.clone());
                d
            }
        }
    };
    let _ = (sta, ri, cl_keep);
    let sh = if det.len() >= 2 { det.get(det.len() - 2).cloned().unwrap_or_else(|| cl.clone()) } else { cl.clone() };
    WalkTpl { det, dl, comps, eop, sh }
}

fn component_quantities(sections: &[Section]) -> Vec<Value> {
    let mut out: std::collections::HashMap<String, Value> = std::collections::HashMap::new();
    for i in 1..sections.len() {
        let (Some(a), Some(b)) = (sections.get(i - 1), sections.get(i)) else { continue };
        let l = b.sta - a.sta;
        if !(l > 0.0) {
            continue;
        }
        for side in ["L", "R"] {
            let av = arr(a.comps.as_ref().and_then(|c| c.get(side))).to_vec();
            let bv = arr(b.comps.as_ref().and_then(|c| c.get(side))).to_vec();
            let mut keys: Vec<String> = Vec::new();
            for c in av.iter().chain(bv.iter()) {
                let k = c.get("key").and_then(Value::as_str).unwrap_or("").to_string();
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
            for key in keys {
                let ca = av.iter().find(|c| c.get("key").and_then(Value::as_str) == Some(key.as_str()));
                let cb = bv.iter().find(|c| c.get("key").and_then(Value::as_str) == Some(key.as_str()));
                let Some(cc) = ca.or(cb) else { continue };
                let id = format!("{side}|{}|{key}", a.region.unwrap_or(0));
                let entry = out.entry(id).or_insert_with(|| {
                    let mut o = serde_json::Map::new();
                    o.insert("side".into(), Value::String(side.into()));
                    o.insert("region".into(), Value::from(a.region.unwrap_or(0)));
                    o.insert("key".into(), Value::String(key.clone()));
                    for f in ["tpl", "name", "material", "kind"] {
                        o.insert(f.into(), cc.get(f).cloned().unwrap_or(Value::Null));
                    }
                    o.insert("from".into(), crate::js::jnum(a.sta));
                    o.insert("to".into(), crate::js::jnum(b.sta));
                    o.insert("length".into(), crate::js::jnum(0.0));
                    o.insert("volume".into(), crate::js::jnum(0.0));
                    if cc.get("wall").is_some() {
                        o.insert("wall".into(), Value::Bool(true));
                        o.insert("maxH".into(), crate::js::jnum(0.0));
                    }
                    Value::Object(o)
                });
                let area = |c: Option<&Value>| c.and_then(|x| x.get("area")).and_then(Value::as_f64).unwrap_or(0.0);
                let vol = (area(ca) + area(cb)) / 2.0 * l;
                let prev_v = entry.get("volume").and_then(Value::as_f64).unwrap_or(0.0);
                let from_s = entry.get("from").and_then(Value::as_f64).unwrap_or(a.sta);
                if let Some(m) = entry.as_object_mut() {
                    m.insert("volume".into(), crate::js::jnum(prev_v + vol));
                    m.insert("to".into(), crate::js::jnum(b.sta));
                    m.insert("length".into(), crate::js::jnum(b.sta - from_s));
                    if m.contains_key("maxH") {
                        let mh = |c: Option<&Value>| c.and_then(|x| x.get("h")).and_then(Value::as_f64).unwrap_or(0.0);
                        let prev = m.get("maxH").and_then(Value::as_f64).unwrap_or(0.0);
                        m.insert("maxH".into(), crate::js::jnum(prev.max(mh(ca)).max(mh(cb))));
                    }
                }
            }
        }
    }
    out.into_values().collect()
}
