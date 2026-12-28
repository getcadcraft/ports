//! The pure part of mep-model.js (BimCraft 0.17.0) that the layout and the editing commands stand on: the cleaners of a
//! run's stored fields, the fixture sweep and the ends of a tee's run part, the fittings-table choice of a reducer or tee
//! (`reducerFit`, `teeFit`: a spec's table, the ASME B16.9 catalogue, or "from the run"), the condensate branch re-seating,
//! the in-line loss, and the sizing helpers `pipeForFlow`, `ductForFlow`, `ductLoss`. Specs, runs and parts are the JSON
//! the JavaScript uses (a fit is read from a spec's `sizes` / `pairs`), so the numbers come out as written in the file.
//!
//! The ASME B16.9 / B16.5 tables of `mep/fittings-catalog.js` (`nps`, `elbow`, `tee`, `reducer`, `flange`) are here too:
//! they are what `reducerFit` / `teeFit` read.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::HashMap;

use serde_json::{Value as J, json};

use crate::js::{self, round, trim};
use crate::jsv::{get, get_o, jnum, num, sval, truthy};
use crate::mep_layout::run_vertices;
use crate::mep_model::{Run, system_drain};
use crate::mep_pipes::{pipe_size, sizes_for};
use crate::mep_sizing::{SizeRequest, section_loss, size_section};
use crate::pipe_specs::SpecRegistry;

const IN: f64 = 25.4;
/// m³/s per US gallon a minute
const GPM: f64 = 3.785411784 / 60.0 / 1000.0;

fn seq(a: Option<&J>, b: Option<&J>) -> bool {
    match (a, b) {
        (Some(J::Number(x)), Some(J::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(x), Some(y)) => x == y,
        (None, None) => true,
        _ => false,
    }
}
fn is_str(v: Option<&J>, s: &str) -> bool {
    v.and_then(J::as_str) == Some(s)
}
fn p3(v: Option<&J>) -> [f64; 3] {
    let a = v.and_then(J::as_array).map_or(&[][..], Vec::as_slice);
    [num(a.first()), num(a.get(1)), num(a.get(2))]
}
// ------------------------------------------------------------------------------------------------ stored fields
/// `okMatChange(v)`.
pub fn ok_mat_change(v: Option<&J>) -> &'static str {
    ["first", "second", "both"].iter().find(|k| is_str(v, k)).copied().unwrap_or("")
}
/// `okIndirect(v)`.
pub fn ok_indirect(v: Option<&J>) -> &'static str {
    ok_mat_change(v)
}
/// `okCoupling(v)`: control characters out, trimmed, at most 80 characters (code points).
pub fn ok_coupling(v: Option<&J>) -> String {
    let s: String = sval(v).chars().filter(|c| !matches!(*c as u32, 0..=0x1f | 0x7f..=0x9f)).collect();
    let cut: String = trim(&s).chars().take(80).collect();
    trim(&cut).to_string()
}
/// `okLeg(v)`.
pub fn ok_leg(v: Option<&J>) -> &'static str {
    if is_str(v, "flow") {
        "flow"
    } else if is_str(v, "return") {
        "return"
    } else {
        ""
    }
}
/// `fixtureSweep(branchDiameter, centerToEnd)`.
pub fn fixture_sweep(branch_diameter: f64, center_to_end: f64) -> f64 {
    js::max(0.0, js::min(branch_diameter, center_to_end))
}
/// `runEnds(p)`: the two ends of a tee's run part (`p`: `{ at, d, m, down, ext }`).
pub fn run_ends(p: &J) -> [[f64; 3]; 2] {
    let (at, d, m) = (p3(get(p, "at")), p3(get(p, "d")), num(get(p, "m")));
    let down = num(get(p, "down"));
    let ext = num(get(p, "ext"));
    let a = m + if down < 0.0 { ext } else { 0.0 };
    let b = m + if down > 0.0 { ext } else { 0.0 };
    [[at[0] - d[0] * a, at[1] - d[1] * a, at[2] - d[2] * a], [at[0] + d[0] * b, at[1] + d[1] * b, at[2] + d[2] * b]]
}
/// `runLen(p)`.
pub fn run_len(p: &J) -> f64 {
    let ext = get(p, "ext");
    2.0 * num(get(p, "m")) + if truthy(ext) { num(ext) } else { 0.0 }
}
/// `carrierOf(r)`.
pub fn carrier_of(r: &J) -> Option<&'static str> {
    if !is_str(get_o(Some(r), "kind"), "duct") {
        return None;
    }
    if is_str(get(r, "system"), "tray") {
        Some("tray")
    } else if is_str(get(r, "system"), "conduit") {
        Some("conduit")
    } else {
        None
    }
}
/// `runWordKey(r)`: the words key for a run of this kind and system.
pub fn run_word_key(r: &J) -> &'static str {
    if !is_str(get(r, "kind"), "duct") {
        "mep.run.pipe"
    } else if carrier_of(r) == Some("tray") {
        "mep.run.tray"
    } else {
        "mep.run.duct"
    }
}
/// `doubleKey(form, system)`.
pub fn double_key(form: Option<&str>, system: &str) -> &'static str {
    match form {
        Some("wye") => "wye2",
        Some("fixture") => "fix2",
        _ => {
            if system_drain(system) || system == "vent" {
                "tee2.drain"
            } else {
                "tee2"
            }
        }
    }
}
/// `systemColor(kind, key)`: the colour a system is shown in, from the `SYSTEM_LOOK` table (`"kind:key"` → colour).
pub fn system_color(look: &HashMap<String, Option<String>>, kind: &str, key: &str) -> Option<String> {
    look.get(&format!("{kind}:{key}")).cloned().flatten().filter(|c| !c.is_empty())
}
/// `inlineLossOf(v)`: a typed loss coefficient (`lossK`) or pressure in Pa (`lossPa`, which wins), else none.
pub fn inline_loss_of(v: Option<&J>) -> J {
    let one = |x: Option<&J>, hi: f64| -> Option<f64> {
        let ok = match x {
            None | Some(J::Null) => false,
            Some(J::String(s)) if s.is_empty() => false,
            _ => true,
        };
        let n = num(x);
        if ok && n.is_finite() && n >= 0.0 && n <= hi { Some(js::round(n * 1e6) / 1e6) } else { None }
    };
    let pa = one(get_o(v, "lossPa"), 1e5);
    let k = one(get_o(v, "lossK"), 1000.0);
    match (pa, k) {
        (Some(p), _) => json!({ "lossPa": jnum(p) }),
        (None, Some(k)) => json!({ "lossK": jnum(k) }),
        _ => json!({}),
    }
}
/// `CARRIER_CLASS(pre)`: the IFC classes of a cable tray's or conduit's parts.
pub fn carrier_class(pre: &str) -> J {
    json!({
        "segment": ["IFCCABLECARRIERSEGMENT", pre, "IFCCABLECARRIERSEGMENTTYPE"],
        "bend": ["IFCCABLECARRIERFITTING", "BEND", "IFCCABLECARRIERFITTINGTYPE"],
        "tee": ["IFCCABLECARRIERFITTING", "JUNCTION", "IFCCABLECARRIERFITTINGTYPE"],
        "reducer": ["IFCCABLECARRIERFITTING", "TRANSITION", "IFCCABLECARRIERFITTINGTYPE"],
    })
}

// ------------------------------------------------------------------------------------------------ the ASME catalogue
const NPS_LIST: [&str; 15] = ["1/2", "3/4", "1", "1-1/4", "1-1/2", "2", "2-1/2", "3", "3-1/2", "4", "5", "6", "8", "10", "12"];
const NPS_NUM: [f64; 15] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0];
const TEE_M: [f64; 15] = [1.0, 1.125, 1.5, 1.875, 2.25, 2.5, 3.0, 3.375, 3.75, 4.125, 4.875, 5.625, 7.0, 8.5, 10.0];
/// reducer H by the larger NPS (inches); 1/2 has none
const RED_H: [Option<f64>; 15] = [
    None,
    Some(2.0),
    Some(2.0),
    Some(2.0),
    Some(2.5),
    Some(3.0),
    Some(3.5),
    Some(3.5),
    Some(4.0),
    Some(4.0),
    Some(5.0),
    Some(5.5),
    Some(6.0),
    Some(7.0),
    Some(8.0),
];
/// B16.5 class 150 weld neck: O, C, Y (mm), bolts, bolt diameter (in)
const FL150: [(f64, f64, f64, u32, &str); 14] = [
    (89.0, 11.2, 48.0, 4, "1/2"),
    (98.0, 12.7, 52.0, 4, "1/2"),
    (108.0, 14.3, 56.0, 4, "1/2"),
    (117.0, 15.7, 57.0, 4, "1/2"),
    (127.0, 17.5, 62.0, 4, "1/2"),
    (152.0, 19.1, 64.0, 4, "5/8"),
    (178.0, 22.4, 70.0, 4, "5/8"),
    (191.0, 23.9, 70.0, 4, "5/8"),
    (229.0, 23.9, 76.0, 8, "5/8"),
    (254.0, 23.9, 89.0, 8, "3/4"),
    (279.0, 25.4, 89.0, 8, "3/4"),
    (343.0, 28.4, 102.0, 8, "3/4"),
    (406.0, 30.2, 102.0, 12, "7/8"),
    (483.0, 31.8, 114.0, 12, "7/8"),
];
const FL_SIZES: [&str; 14] = ["1/2", "3/4", "1", "1-1/4", "1-1/2", "2", "2-1/2", "3", "4", "5", "6", "8", "10", "12"];
fn idx(s: &str) -> Option<usize> {
    NPS_LIST.iter().position(|x| *x == s)
}
fn mm(inch: f64) -> f64 {
    round(inch * IN)
}
/// `nps(s)`: the nominal pipe size as a number of inches, or None.
pub fn nps(s: &str) -> Option<f64> {
    idx(s).map(|i| NPS_NUM[i])
}
/// `elbow(size, { angle, radius })`: `{ A, angle, radius }` or None.
pub fn elbow(size: &str, angle: f64, radius: &str) -> Option<J> {
    let n = nps(size)?;
    let a = if angle == 90.0 && radius == "long" {
        mm(1.5 * n)
    } else if angle == 90.0 && radius == "short" {
        if n >= 1.5 { mm(n) } else { return None }
    } else if angle == 45.0 && radius == "long" {
        mm(0.625 * n)
    } else {
        return None;
    };
    Some(json!({ "A": jnum(a), "angle": jnum(angle), "radius": radius }))
}
/// `tee(run, branch)`: `{ C, M, reducing }` or None.
pub fn tee(run: &str, branch: &str) -> Option<J> {
    let (nr, nb) = (nps(run)?, nps(branch)?);
    if nb > nr {
        return None;
    }
    let m = mm(TEE_M[idx(run)?]);
    Some(json!({ "C": jnum(m), "M": jnum(m), "reducing": nb < nr }))
}
/// `reducer(big, small)`: `{ H, concentric, eccentric }` or None.
pub fn reducer(big: &str, small: &str) -> Option<J> {
    let (nb, ns) = (nps(big)?, nps(small)?);
    if ns >= nb {
        return None;
    }
    let h = RED_H[idx(big)?]?;
    if idx(big)? as i64 - idx(small)? as i64 > 5 {
        return None;
    }
    Some(json!({ "H": jnum(mm(h)), "concentric": true, "eccentric": true }))
}
/// `flange(size, cls)`: the class 150 weld neck flange `{ O, C, Y, bolts, boltIn }` or None.
pub fn flange(size: &str, cls: f64) -> Option<J> {
    let i = FL_SIZES.iter().position(|x| *x == size)?;
    if cls != 150.0 {
        return None;
    }
    let r = FL150[i];
    Some(json!({ "O": jnum(r.0), "C": jnum(r.1), "Y": jnum(r.2), "bolts": r.3, "boltIn": r.4 }))
}

// ------------------------------------------------------------------------------------------------ a spec's fittings table
const FIT_KEYS: [&str; 3] = ["e90", "teeRun", "teeBranch"];
fn size_of<'a>(spec: &'a J, name: Option<&J>) -> Option<&'a J> {
    let n = sval(name);
    get(spec, "sizes")?.as_array()?.iter().find(|s| get(s, "name").and_then(J::as_str) == Some(n.as_str()))
}
fn pair_of<'a>(spec: &'a J, a: Option<&J>, b: Option<&J>) -> Option<&'a J> {
    get(spec, "pairs")?
        .as_array()?
        .iter()
        .find(|p| (seq(get(p, "from"), a) && seq(get(p, "to"), b)) || (seq(get(p, "from"), b) && seq(get(p, "to"), a)))
}
/// pipe-specs.js `hasFittings(spec)`: whether the spec has a fittings table at all.
pub fn has_fittings(spec: Option<&J>) -> bool {
    let Some(s) = spec.filter(|s| !s.is_null()) else { return false };
    if get(s, "pairs").and_then(J::as_array).is_some_and(|p| !p.is_empty()) {
        return true;
    }
    get(s, "sizes").and_then(J::as_array).is_some_and(|z| z.iter().any(|x| FIT_KEYS.iter().any(|k| get(x, k).is_some())))
}
/// `specElbow(spec, size)`: the 90 degree elbow's centre-to-end (mm), or None.
pub fn spec_elbow(spec: &J, size: Option<&J>) -> Option<J> {
    get(size_of(spec, size)?, "e90").filter(|v| !v.is_null()).cloned()
}
/// `specTee(spec, host, branch)`: `{ run, branch }` centre-to-ends (mm), or None.
pub fn spec_tee(spec: &J, host: Option<&J>, branch: Option<&J>) -> Option<J> {
    if seq(host, branch) {
        let s = size_of(spec, host)?;
        return (num(get(s, "teeRun")) > 0.0 && num(get(s, "teeBranch")) > 0.0)
            .then(|| json!({ "run": get(s, "teeRun"), "branch": get(s, "teeBranch") }));
    }
    let p = pair_of(spec, host, branch)?;
    let (h, b) = (size_of(spec, host)?, size_of(spec, branch)?);
    (num(get(p, "run")) > 0.0 && num(get(p, "branch")) > 0.0 && num(get(b, "od")) <= num(get(h, "od")))
        .then(|| json!({ "run": get(p, "run"), "branch": get(p, "branch") }))
}
/// `specReducer(spec, a, b)`: a reducer's length (mm) from the table, or None.
pub fn spec_reducer(spec: &J, a: Option<&J>, b: Option<&J>) -> Option<J> {
    get(pair_of(spec, a, b)?, "length").filter(|v| !v.is_null()).cloned()
}

/// `tableOf(r)`: the spec of a pipe run when it has a fittings table. `spec_of` is `specOfMaterial`.
fn table_of(r: &J, spec_of: &dyn Fn(&str) -> Option<J>) -> Option<J> {
    if !is_str(get(r, "kind"), "pipe") {
        return None;
    }
    let s = spec_of(&sval(get(r, "mat")))?;
    has_fittings(Some(&s)).then_some(s)
}
fn sec_p(r: &J) -> Option<&J> {
    get(get(r, "sec")?, "p")
}
/// `sameSpec(a, b)`.
pub fn same_spec(a: &J, b: &J) -> bool {
    let sa = get_o(sec_p(a), "spec");
    truthy(sa) && seq(sa, get_o(sec_p(b), "spec"))
}
/// `catalogSize(r)`: a steel run marked to draw its fittings at the catalogue's lengths, its nominal size.
pub fn catalog_size(r: &J) -> Option<String> {
    let ok = is_str(get(r, "kind"), "pipe")
        && is_str(get(r, "mat"), "steel")
        && !truthy(get(r, "noFit"))
        && !truthy(get_o(sec_p(r), "spec"))
        && nps(&sval(get(r, "size"))).is_some();
    ok.then(|| sval(get(r, "size")))
}
fn by_run() -> J {
    json!({ "by": "run" })
}
/// `reducerFit(a, b)`: how a reducer between two runs is sized, or None (no table, no catalogue).
pub fn reducer_fit(a: &J, b: &J, spec_of: &dyn Fn(&str) -> Option<J>) -> Option<J> {
    let spec = table_of(a, spec_of).or_else(|| table_of(b, spec_of));
    let Some(spec) = spec else {
        let (x, y) = (catalog_size(a), catalog_size(b));
        if !(truthy(get(a, "catalogue")) || truthy(get(b, "catalogue"))) {
            return None;
        }
        let (Some(x), Some(y)) = (x, y) else { return Some(by_run()) };
        let c = if nps(&x) > nps(&y) { reducer(&x, &y) } else { reducer(&y, &x) };
        return Some(c.map_or_else(by_run, |c| json!({ "by": "catalogue", "length": get(&c, "H") })));
    };
    let len = if !truthy(get(a, "noFit")) && !truthy(get(b, "noFit")) && same_spec(a, b) {
        spec_reducer(&spec, get_o(sec_p(a), "size"), get_o(sec_p(b), "size"))
    } else {
        None
    };
    Some(match len.filter(|l| truthy(Some(l))) {
        Some(l) => json!({ "by": "spec", "length": l }),
        None => by_run(),
    })
}
/// `teeFit(host, branch, wye)`.
pub fn tee_fit(host: &J, branch: &J, wye: bool, spec_of: &dyn Fn(&str) -> Option<J>) -> Option<J> {
    let spec = table_of(host, spec_of).or_else(|| table_of(branch, spec_of));
    let Some(spec) = spec else {
        if !truthy(get(host, "catalogue")) {
            return None;
        }
        let (x, y) = (catalog_size(host), catalog_size(branch));
        let t = match (x, y) {
            (Some(x), Some(y)) if !wye => tee(&x, &y),
            _ => None,
        };
        return Some(t.map_or_else(by_run, |t| json!({ "by": "catalogue", "run": get(&t, "C"), "branch": get(&t, "M") })));
    };
    let c = if !wye && !truthy(get(host, "noFit")) && !truthy(get(branch, "noFit")) && same_spec(host, branch) {
        spec_tee(&spec, get_o(sec_p(host), "size"), get_o(sec_p(branch), "size"))
    } else {
        None
    };
    Some(match c {
        Some(c) => json!({ "by": "spec", "run": get(&c, "run"), "branch": get(&c, "branch") }),
        None => by_run(),
    })
}

// ------------------------------------------------------------------------------------------------ condensate branches
/// `zUnder(run, q, tol)`: the height of a run as drawn under the plan point of `q`, None when `q` is not on it.
pub fn z_under(run: &Run, q: [f64; 3], tol: f64) -> Option<f64> {
    let v = run_vertices(run);
    for w in v.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        if l2 < 1.0 {
            continue;
        }
        let t = ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2;
        if t < -1e-6 || t > 1.0 + 1e-6 || (a[0] + dx * t - q[0]).hypot(a[1] + dy * t - q[1]) > 1.0 {
            continue;
        }
        let z = a[2] + (b[2] - a[2]) * t;
        if (z - q[2]).abs() <= tol {
            return Some(z);
        }
    }
    None
}
/// `condensateTees(runs)`: `(branch, main)` as indexes into `runs`: where a condensate branch ends on another condensate run.
pub fn condensate_tees(runs: &[Run]) -> Vec<(usize, usize)> {
    let cond: Vec<usize> = (0..runs.len()).filter(|i| runs[*i].system == "cond" && runs[*i].slope > 0.0).collect();
    let mut out = Vec::new();
    for &b in &cond {
        if runs[b].ends[1].is_some() {
            continue;
        }
        let Some(q) = run_vertices(&runs[b]).last().copied() else { continue };
        if let Some(m) = cond.iter().copied().find(|m| *m != b && z_under(&runs[*m], q, 1.0).is_some()) {
            out.push((b, m));
        }
    }
    out
}
/// `reseatTees(tees)`: each branch takes the slope that still meets its main (three passes); the indexes of the runs changed.
pub fn reseat_tees(runs: &mut [Run], tees: &[(usize, usize)]) -> Vec<usize> {
    let mut changed: Vec<usize> = Vec::new();
    for _ in 0..3 {
        for &(b, m) in tees {
            let Some(end) = runs[b].points.last().copied() else { continue };
            let z = z_under(&runs[m], [end[0], end[1], 0.0], f64::INFINITY);
            let pts = &runs[b].points;
            let flat: f64 = (1..pts.len()).fold(0.0, |s, i| s + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]));
            let slope = match z {
                Some(z) if flat != 0.0 => Some((end[2] - z) / flat),
                _ => None,
            };
            if let Some(s) = slope
                && s > 0.0
                && (s - runs[b].slope).abs() > 1e-9
            {
                runs[b].slope = s;
                if !changed.contains(&b) {
                    changed.push(b);
                }
            }
        }
    }
    changed
}

// ------------------------------------------------------------------------------------------------ sizing helpers
/// `pipeForFlow(mat, cls, q, vmax, u)`: the smallest pipe whose flow velocity stays at or under `vmax`:
/// `{ size, v, id }` (q in gpm or L/s, vmax in ft/s or m/s; `id` in mm).
pub fn pipe_for_flow(mat: &str, cls: &str, q: f64, vmax: f64, u: &str, reg: Option<&SpecRegistry>) -> Option<J> {
    let inch = u == "in";
    let big_q = q * if inch { GPM } else { 0.001 };
    let vm = vmax * if inch { 0.3048 } else { 1.0 };
    if !(big_q > 0.0) || !(vm > 0.0) {
        return None;
    }
    for size in sizes_for(mat, cls, reg) {
        let Some(p) = pipe_size(mat, cls, &size, reg) else { continue };
        let d = p.id * 0.0254;
        let v = big_q / (std::f64::consts::PI * d * d / 4.0);
        if v <= vm + 1e-12 {
            return Some(json!({ "size": size, "v": jnum(v / if inch { 0.3048 } else { 1.0 }), "id": jnum(p.id * IN) }));
        }
    }
    None
}
/// `ductForFlow({ q, rate, shape, h, u, flex })`: a duct sized by equal friction, in mm: `{ w, h, v, rate, note }`.
pub fn duct_for_flow(q: f64, rate: f64, shape: &str, h: Option<f64>, u: &str, flex: bool) -> Option<J> {
    let inch = u == "in";
    let hh = h.filter(|x| *x != 0.0 && !x.is_nan()).map(|x| if inch { x / IN } else { x });
    let req = SizeRequest {
        q,
        rate,
        shape: shape.to_string(),
        h: hh,
        unit: u.to_string(),
        mat: if flex { "flex" } else { "galv" }.to_string(),
        ..SizeRequest::default()
    };
    let s = size_section(&req)?;
    let k = if inch { IN } else { 1.0 };
    Some(json!({ "w": jnum(s.w * k), "h": jnum(s.h * k), "v": jnum(s.v), "rate": jnum(s.rate), "note": s.note }))
}
/// `ductLoss(r, u)`: friction rate and velocity of a duct run as drawn (typed units).
pub fn duct_loss(r: &J, u: &str) -> Option<J> {
    if !is_str(get(r, "kind"), "duct") || !(num(get(r, "flow")) > 0.0) {
        return None;
    }
    let k = if u == "in" { IN } else { 1.0 };
    let shape = sval(get(r, "shape"));
    let mat = if truthy(get(r, "flex")) && shape == "round" { "flex" } else { "galv" };
    let (w, h) = (num(get(r, "w")), num(get(r, "h")));
    let l = section_loss(num(get(r, "flow")), &shape, w / k, (if shape == "round" { w } else { h }) / k, u, mat);
    Some(json!({ "rate": jnum(l.rate), "V": jnum(l.v), "Re": jnum(l.re), "f": jnum(l.f), "de": jnum(l.de) }))
}
