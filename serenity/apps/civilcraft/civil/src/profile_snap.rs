//! profile-snap.js (0.17.0): what a click in the profile view snaps to, and the slope arithmetic for the PVI table. Pure
//! functions. Stations never move when a slope is set; a locked PVI is never moved.

use cc_cad::js::hypot;

/// A ground sample along the alignment: station and height (None = no ground).
#[derive(Clone, Copy, Debug)]
pub struct Eg {
    pub sta: f64,
    pub z: Option<f64>,
}
/// A point of vertical intersection.
#[derive(Clone, Copy, Debug)]
pub struct Pvi {
    pub sta: f64,
    pub z: f64,
    pub locked: bool,
}
/// A point a click can take: station, height, kind (`pvi`, `ground`, `station`, `groundline`) and label.
#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub sta: f64,
    pub z: f64,
    pub kind: &'static str,
    pub label: String,
}

/// `snapCandidates({ eg, pvis, skip })`: the points a click can take (`skip` is a PVI index to leave out, or None).
pub fn snap_candidates(eg: &[Eg], pvis: &[Pvi], skip: Option<usize>) -> Vec<Snap> {
    let mut out = Vec::new();
    for (i, v) in pvis.iter().enumerate() {
        if Some(i) != skip {
            out.push(Snap { sta: v.sta, z: v.z, kind: "pvi", label: format!("PVI {}", i + 1) });
        }
    }
    for p in eg {
        if let Some(z) = p.z.filter(|z| z.is_finite()) {
            out.push(Snap { sta: p.sta, z, kind: "ground", label: String::new() });
        }
    }
    out
}

/// `groundZ(eg, sta)`: the ground height at a station by interpolation, None outside the samples or over a gap.
pub fn ground_z(eg: &[Eg], sta: f64) -> Option<f64> {
    for i in 1..eg.len() {
        if sta <= eg[i].sta {
            let (a, b) = (eg[i - 1], eg[i]);
            let (az, bz) = (a.z?, b.z?);
            if sta < a.sta {
                return None;
            }
            return Some(az + ((bz - az) * (sta - a.sta)) / cc_cad::js::max(b.sta - a.sta, 1e-12));
        }
    }
    None
}

/// The words a snap carries (the JS `labels`; empty text where not given).
#[derive(Clone, Debug, Default)]
pub struct Labels {
    pub pvi: Option<String>,
    pub ground: Option<String>,
    pub station: Option<String>,
    pub groundline: Option<String>,
}

/// `snapProfile(sx, sy, { toScreen, toData, eg, pvis, skip, px, labels })`: what the pointer at screen `(sx, sy)` snaps to, or
/// None. `px` is the reach in screen pixels (10 in the JS); `to_screen(sta, z)` gives `(x, y)` and `to_data(x, y)` gives
/// `(sta, z)`.
pub fn snap_profile(
    sx: f64,
    sy: f64,
    to_screen: &dyn Fn(f64, f64) -> (f64, f64),
    to_data: &dyn Fn(f64, f64) -> (f64, f64),
    eg: &[Eg],
    pvis: &[Pvi],
    skip: Option<usize>,
    px: f64,
    labels: &Labels,
) -> Option<Snap> {
    let mut best: Option<Snap> = None;
    let mut bd = px;
    for c in snap_candidates(eg, pvis, skip) {
        let s = to_screen(c.sta, c.z);
        let d = hypot(s.0 - sx, s.1 - sy);
        if d < bd {
            bd = d;
            let label = if c.kind == "pvi" {
                format!("{}{}", labels.pvi.as_deref().unwrap_or("PVI"), c.label.chars().skip(3).collect::<String>())
            } else {
                labels.ground.clone().unwrap_or_default()
            };
            best = Some(Snap { label, ..c });
        }
    }
    if best.is_some() {
        return best;
    }
    let d = to_data(sx, sy);
    let mut bx = px;
    let mut st: Option<Snap> = None;
    for (i, v) in pvis.iter().enumerate() {
        if Some(i) == skip {
            continue;
        }
        let dx = (to_screen(v.sta, d.1).0 - sx).abs();
        if dx < bx {
            bx = dx;
            st = Some(Snap { sta: v.sta, z: d.1, kind: "station", label: labels.station.clone().unwrap_or_default() });
        }
    }
    if st.is_some() {
        return st;
    }
    let gz = ground_z(eg, d.0)?;
    if (to_screen(d.0, gz).1 - sy).abs() < px {
        return Some(Snap { sta: d.0, z: gz, kind: "groundline", label: labels.groundline.clone().unwrap_or_default() });
    }
    None
}

/// `slopeOut(pvis, i)`: the grade (rise over run, a fraction) of the tangent from PVI `i` to PVI `i + 1`, None on the last.
pub fn slope_out(pvis: &[Pvi], i: usize) -> Option<f64> {
    let (a, b) = (pvis.get(i)?, pvis.get(i + 1)?);
    if !(b.sta > a.sta) {
        return None;
    }
    Some((b.z - a.z) / (b.sta - a.sta))
}

/// The outcome of [`set_slope`].
#[derive(Clone, Debug, PartialEq)]
pub struct SlopeResult {
    pub ok: bool,
    pub moved: i64,
    pub message: Option<&'static str>,
}
/// `setSlope(pvis, i, g)`: changes `pvis[i + 1].z` (or `pvis[i].z` when that one is locked) to give the grade `g`; the
/// stations never move; a locked PVI is never moved; both locked = refused.
pub fn set_slope(pvis: &mut [Pvi], i: usize, g: f64) -> SlopeResult {
    let bad = SlopeResult { ok: false, moved: -1, message: Some("bad") };
    let (Some(a), Some(b)) = (pvis.get(i).copied(), pvis.get(i + 1).copied()) else { return bad };
    if !g.is_finite() || !(b.sta > a.sta) {
        return bad;
    }
    let dz = g * (b.sta - a.sta);
    let r2 = |x: f64| crate::js::str_to_number(&cc_cad::js::to_fixed(x, 2));
    if !b.locked {
        pvis[i + 1].z = r2(a.z + dz);
        return SlopeResult { ok: true, moved: i as i64 + 1, message: None };
    }
    if !a.locked {
        pvis[i].z = r2(b.z - dz);
        return SlopeResult { ok: true, moved: i as i64, message: None };
    }
    SlopeResult { ok: false, moved: -1, message: Some("locked") }
}
