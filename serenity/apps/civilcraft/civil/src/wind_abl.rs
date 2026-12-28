//! wind/abl.js (0.17.0): the atmospheric boundary layer and the wind climate. The log and power laws, the roughness classes
//! (Davenport-Wieringa, metres), carrying a weather-station speed to a site, and the wind rose of an hourly wind record.

use crate::js::{self, round};

/// `ROUGHNESS`: named roughness lengths in metres.
pub const ROUGHNESS: [(&str, f64); 6] =
    [("sea", 0.0002), ("open", 0.03), ("farmland", 0.1), ("suburban", 0.5), ("urban", 1.0), ("dense", 2.0)];

/// The message of the error `logProfile` throws.
pub const LOG_PROFILE_ERROR: &str = "z0 must be positive and below the reference height";

/// `logProfile(z, z0, uRef, zRef)`: the speed at height `z` over ground of roughness `z0` (log law, zero at and below `z0`);
/// the error is the JS's thrown message. `zRef` is 10 in the JS when not given.
pub fn log_profile(z: f64, z0: f64, u_ref: f64, z_ref: f64) -> Result<f64, &'static str> {
    if !(z0 > 0.0) || !(z_ref > z0) {
        return Err(LOG_PROFILE_ERROR);
    }
    Ok(if z <= z0 { 0.0 } else { u_ref * (z / z0).ln() / (z_ref / z0).ln() })
}
/// `powerProfile(z, alpha, uRef, zRef)`.
pub fn power_profile(z: f64, alpha: f64, u_ref: f64, z_ref: f64) -> f64 {
    if z <= 0.0 { 0.0 } else { u_ref * js::pow(z / z_ref, alpha) }
}
/// `metToSite(u10Met, { z0Met, z0Site, zg })`: the speed at 10 m over the site: the weather-station speed is carried up to the
/// gradient height `zg` over the station's roughness and brought back down over the site's (log law both ways). The JS
/// defaults are 0.03, 0.5 and 300.
pub fn met_to_site(u10_met: f64, z0_met: f64, z0_site: f64, zg: f64) -> f64 {
    u10_met * ((zg / z0_met).ln() / (10.0 / z0_met).ln()) * ((10.0 / z0_site).ln() / (zg / z0_site).ln())
}
/// `sectorOf(deg, n)`: the index of the wind-direction sector (sector k is centred on k * 360/n degrees, the direction the
/// wind blows from, clockwise from north).
pub fn sector_of(deg: f64, n: f64) -> f64 {
    let a = ((deg % 360.0) + 360.0) % 360.0;
    round(a / (360.0 / n)) % n
}

/// One hour of a wind record: speed and direction (None when missing).
#[derive(Clone, Copy, Debug)]
pub struct Hour {
    pub ws: Option<f64>,
    pub wd: Option<f64>,
}
/// A wind rose.
#[derive(Clone, Debug)]
pub struct Rose {
    pub n: usize,
    pub calm: usize,
    /// `(sector, u)` per hour; sector -1 for a calm hour.
    pub speeds: Vec<(i64, f64)>,
    pub freq: Vec<f64>,
}
/// `windRose(epw, n)`: hours with missing values or speed under 0.5 m/s are calm and carry no sector.
pub fn wind_rose(hours: &[Hour], n: usize) -> Rose {
    let mut speeds = Vec::new();
    let mut freq = vec![0.0; n];
    let mut calm = 0;
    for h in hours {
        match (h.ws, h.wd) {
            (Some(ws), Some(wd)) if !(ws < 0.5) => {
                let s = sector_of(wd, n as f64);
                if s >= 0.0 && (s as usize) < n {
                    freq[s as usize] += 1.0;
                }
                speeds.push((s as i64, ws));
            }
            _ => {
                calm += 1;
                speeds.push((-1, h.ws.unwrap_or(0.0)));
            }
        }
    }
    let total = hours.len() as f64;
    Rose { n, calm, speeds, freq: freq.into_iter().map(|c| c / total).collect() }
}
