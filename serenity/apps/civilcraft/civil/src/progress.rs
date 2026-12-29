//! progress.js (0.17.0, 0.8 EG.39): progress from drone flights and scans — surveys of the site made on different dates compared with the
//! ground as it was and the design: how much of the earthwork is done, what is over-dug or over-filled, what stands where it should not
//! (stockpiles), how many cells are within the tolerance of the design, and when the work finishes at the pace so far.
//!
//! Per cell E = existing ground, D = design, A = the as-built survey; the planned change p = D − E: a cut cell has p < −tol, a fill cell p > tol,
//! the rest are level. Cut done = clamp(E − A, 0, E − D) on a cut cell, fill done = clamp(A − E, 0, D − E) on a fill cell; percent complete =
//! (cut done + fill done) / (planned cut + planned fill) by volume.
//!
//! A date is the text the JavaScript reads with `Date.parse`: here `YYYY-MM-DD` and `YYYY-MM-DDTHH:MM[:SS[.fff]]Z` (UTC); anything else is
//! not a date (NaN), where the JavaScript would also read some other spellings.

use serde_json::{Map, Value, json};

use crate::geo::P2;
use crate::js::{JsMath, jnum};
use crate::tin::Surface;

const DAY: f64 = 86_400_000.0;

/// `Date.parse` of an ISO date or date-time in UTC (NaN otherwise).
pub fn parse_date_ms(s: &str) -> f64 {
    let b = s.trim().as_bytes();
    let num = |from: usize, len: usize| -> Option<f64> {
        let part = b.get(from..from + len)?;
        part.iter().all(u8::is_ascii_digit).then(|| std::str::from_utf8(part).ok()?.parse::<f64>().ok())?
    };
    let (Some(y), Some(mo), Some(d)) = (num(0, 4), num(5, 2), num(8, 2)) else { return f64::NAN };
    if b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') || !(1.0..=12.0).contains(&mo) || !(1.0..=31.0).contains(&d) {
        return f64::NAN;
    }
    // days from civil (Howard Hinnant)
    let (yy, m) = if mo <= 2.0 { (y - 1.0, mo + 9.0) } else { (y, mo - 3.0) };
    let era = (yy / 400.0).floor();
    let yoe = yy - era * 400.0;
    let doy = ((153.0 * m + 2.0) / 5.0).floor() + d - 1.0;
    let doe = yoe * 365.0 + (yoe / 4.0).floor() - (yoe / 100.0).floor() + doy;
    let days = era * 146_097.0 + doe - 719_468.0;
    let mut t = days * DAY;
    match b.get(10) {
        None => {}
        Some(b'T') => {
            let (Some(h), Some(mi)) = (num(11, 2), num(14, 2)) else { return f64::NAN };
            t += h * 3_600_000.0 + mi * 60_000.0;
            let mut at = 16;
            if b.get(at) == Some(&b':') {
                let Some(sec) = num(at + 1, 2) else { return f64::NAN };
                t += sec * 1000.0;
                at += 3;
                if b.get(at) == Some(&b'.') {
                    let frac: String = b.iter().skip(at + 1).take_while(|c| c.is_ascii_digit()).map(|c| char::from(*c)).collect();
                    let n = frac.len();
                    let v: f64 = format!("0.{frac}").parse().unwrap_or(0.0);
                    t += (v * 1000.0).floor();
                    at += 1 + n;
                }
            }
            if b.get(at) != Some(&b'Z') || b.len() != at + 1 {
                return f64::NAN;
            }
        }
        Some(_) => return f64::NAN,
    }
    t
}

/// `new Date(t).toISOString().slice(0, 10)`.
pub fn iso_day(t: f64) -> String {
    let z = (t / DAY).floor() + 719_468.0;
    let era = (z / 146_097.0).floor();
    let doe = z - era * 146_097.0;
    let yoe = ((doe - (doe / 1460.0).floor() + (doe / 36_524.0).floor() - (doe / 146_096.0).floor()) / 365.0).floor();
    let y = yoe + era * 400.0;
    let doy = doe - (365.0 * yoe + (yoe / 4.0).floor() - (yoe / 100.0).floor());
    let mp = ((5.0 * doy + 2.0) / 153.0).floor();
    let d = doy - ((153.0 * mp + 2.0) / 5.0).floor() + 1.0;
    let m = if mp < 10.0 { mp + 3.0 } else { mp - 9.0 };
    let y = if m <= 2.0 { y + 1.0 } else { y };
    format!("{:04}-{:02}-{:02}", y as i64, m as i64, d as i64)
}

/// `scheduleAt(schedule, date)`: the planned percent on a date, interpolated; `schedule` = `(date, pct)` rows.
pub fn schedule_at(schedule: &[(String, f64)], date: &str) -> Option<f64> {
    let mut s: Vec<(f64, f64)> = schedule.iter().map(|(d, p)| (parse_date_ms(d), *p)).collect();
    s.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let t = parse_date_ms(date);
    let (first, last) = (s.first()?, s.last()?);
    if t <= first.0 {
        return Some(first.1);
    }
    if t >= last.0 {
        return Some(last.1);
    }
    for i in 1..s.len() {
        let (a, b) = (s.get(i - 1)?, s.get(i)?);
        if t <= b.0 {
            return Some(a.1 + ((b.1 - a.1) * (t - a.0)) / (b.0 - a.0));
        }
    }
    None
}

/// One row of the series.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub date: String,
    pub label: String,
    pub cut_done: f64,
    pub fill_done: f64,
    pub over_cut: f64,
    pub over_fill: f64,
    pub stockpile: f64,
    pub dig: f64,
    pub within: f64,
    pub covered: f64,
    pub remaining_cut: f64,
    pub remaining_fill: f64,
    pub pct: f64,
    pub scheduled: Option<f64>,
    pub ahead: Option<f64>,
}
impl Row {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (k, v) in [
            ("cutDone", self.cut_done),
            ("fillDone", self.fill_done),
            ("overCut", self.over_cut),
            ("overFill", self.over_fill),
            ("stockpile", self.stockpile),
            ("dig", self.dig),
            ("within", self.within),
            ("covered", self.covered),
            ("remainingCut", self.remaining_cut),
            ("remainingFill", self.remaining_fill),
            ("pct", self.pct),
        ] {
            m.insert(k.into(), jnum(v));
        }
        let mut out = Map::new();
        out.insert("date".into(), json!(self.date));
        out.insert("label".into(), json!(self.label));
        out.extend(m);
        if let (Some(s), Some(a)) = (self.scheduled, self.ahead) {
            out.insert("scheduled".into(), jnum(s));
            out.insert("ahead".into(), jnum(a));
        }
        Value::Object(out)
    }
}

/// `forecast(series, { last = 3 })`: a straight line through the last points; `None` when it is not rising. → `(date, perDay)`.
pub fn forecast(series: &[Row], last: usize) -> Option<(String, f64)> {
    let all: Vec<(f64, f64)> = series.iter().filter(|s| s.pct.is_finite()).map(|s| (parse_date_ms(&s.date), s.pct)).collect();
    let pts = &all[all.len().saturating_sub(last)..];
    if pts.len() < 2 {
        return None;
    }
    let n = pts.len() as f64;
    let mt = pts.iter().map(|q| q.0).sum::<f64>() / n;
    let mp = pts.iter().map(|q| q.1).sum::<f64>() / n;
    let (mut num, mut den) = (0.0, 0.0);
    for q in pts {
        num += (q.0 - mt) * (q.1 - mp);
        den += (q.0 - mt).jpow(2.0);
    }
    if !(den > 0.0) {
        return None;
    }
    let slope = num / den;
    if !(slope > 0.0) {
        return None;
    }
    let (lt, lp) = *pts.last()?;
    let t_end = lt + (100.0 - lp) / slope;
    Some((iso_day(t_end.max(lt)), slope * DAY))
}

/// A survey: its date (an ISO text), label and surface.
pub struct Survey<'a> {
    pub date: String,
    pub label: String,
    pub surface: &'a Surface,
}

/// The options of `progressGrid`.
pub struct Opts {
    /// `region`: one polygon or several
    pub region: Option<Vec<Vec<P2>>>,
    pub cell: Option<f64>,
    pub tol: f64,
    pub max_cells: f64,
    pub schedule: Vec<(String, f64)>,
}
impl Default for Opts {
    fn default() -> Opts {
        Opts { region: None, cell: None, tol: 0.05, max_cells: 4e6, schedule: Vec::new() }
    }
}

/// `progressGrid`'s result.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub cell: f64,
    pub area: f64,
    pub cells: usize,
    pub cut: f64,
    pub fill: f64,
    pub total: f64,
    pub series: Vec<Row>,
    /// the last survey's cells `[x, y, plan, now, dz]`
    pub map: Vec<[f64; 5]>,
    pub forecast: Option<(String, f64)>,
}
impl Progress {
    pub fn to_json(&self) -> Value {
        json!({
            "cell": jnum(self.cell), "area": jnum(self.area), "cells": self.cells,
            "planned": { "cut": jnum(self.cut), "fill": jnum(self.fill), "total": jnum(self.total) },
            "series": self.series.iter().map(Row::to_json).collect::<Vec<_>>(),
            "map": { "cells": self.map.iter().map(|c| json!({ "x": jnum(c[0]), "y": jnum(c[1]), "plan": jnum(c[2]), "now": jnum(c[3]), "dz": jnum(c[4]) })).collect::<Vec<_>>() },
            "forecast": self.forecast.as_ref().map(|(d, p)| json!({ "date": d, "perDay": jnum(*p), "estimate": true })),
        })
    }
}

fn in_poly(poly: &[P2], x: f64, y: f64) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        if let (Some(p), Some(q)) = (poly.get(i), poly.get(j))
            && ((p.y > y) != (q.y > y))
            && x < ((q.x - p.x) * (y - p.y)) / (q.y - p.y) + p.x
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// `progressGrid({ existing, design, surveys, region, cell, tol, maxCells, schedule })`.
pub fn progress_grid(existing: &Surface, design: &Surface, surveys: &[Survey], o: &Opts) -> Progress {
    let (b0, b1) = (existing.stats().bounds, design.stats().bounds);
    let mut b = (b0.min_x.max(b1.min_x), b0.min_y.max(b1.min_y), b0.max_x.min(b1.max_x), b0.max_y.min(b1.max_y));
    let regions: Option<Vec<&Vec<P2>>> = o.region.as_ref().map(|r| r.iter().collect());
    if let Some(rs) = regions.as_ref().filter(|r| !r.is_empty()) {
        let mut r = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in rs.iter().flat_map(|poly| poly.iter()) {
            r = (r.0.min(p.x), r.1.min(p.y), r.2.max(p.x), r.3.max(p.y));
        }
        b = (b.0.max(r.0), b.1.max(r.1), b.2.min(r.2), b.3.min(r.3));
    }
    let (w, h) = (b.2 - b.0, b.3 - b.1);
    let mut out = Progress::default();
    if !(w > 0.0 && h > 0.0) {
        return out;
    }
    let mut c = match o.cell {
        Some(c) if c > 0.0 => c,
        _ => ((w * h) / 40_000.0).sqrt(),
    };
    while (w / c) * (h / c) > o.max_cells {
        c *= 2.0;
    }
    out.cell = c;
    let nx = (w / c).round().max(1.0);
    let ny = (h / c).round().max(1.0);
    let (cx, cy) = (w / nx, h / ny);
    let a_cell = cx * cy;
    let tol = o.tol;
    let mut base: Vec<(f64, f64, f64, f64)> = Vec::new();
    for j in 0..ny as usize {
        for i in 0..nx as usize {
            let x = b.0 + (i as f64 + 0.5) * cx;
            let y = b.1 + (j as f64 + 0.5) * cy;
            if let Some(rs) = &regions
                && !rs.iter().any(|poly| in_poly(poly, x, y))
            {
                continue;
            }
            let (Some(e), Some(d)) = (existing.elevation_at(x, y, 1e-9), design.elevation_at(x, y, 1e-9)) else { continue };
            base.push((x, y, e, d));
        }
    }
    out.cells = base.len();
    out.area = base.len() as f64 * a_cell;
    for q in &base {
        let p = q.3 - q.2;
        if p < -tol {
            out.cut += -p * a_cell;
        } else if p > tol {
            out.fill += p * a_cell;
        }
    }
    out.total = out.cut + out.fill;
    let mut sorted: Vec<&Survey> = surveys.iter().collect();
    sorted.sort_by(|p, q| parse_date_ms(&p.date).partial_cmp(&parse_date_ms(&q.date)).unwrap_or(std::cmp::Ordering::Equal));
    for sv in sorted {
        let mut row = Row { date: sv.date.clone(), label: sv.label.clone(), ..Row::default() };
        let (mut n, mut within) = (0usize, 0usize);
        let mut cells = Vec::new();
        for q in &base {
            let Some(a) = sv.surface.elevation_at(q.0, q.1, 1e-9).filter(|a| a.is_finite()) else { continue };
            n += 1;
            let (e, d) = (q.2, q.3);
            let p = d - e;
            let now = a - d;
            if now.abs() <= tol {
                within += 1;
            }
            if p < -tol {
                row.cut_done += (e - a).max(0.0).min(e - d) * a_cell;
                if a < d - tol {
                    row.over_cut += (d - a) * a_cell;
                }
            } else if p > tol {
                row.fill_done += (a - e).max(0.0).min(d - e) * a_cell;
                if a > d + tol {
                    row.over_fill += (a - d) * a_cell;
                }
            } else if a > e + tol {
                row.stockpile += (a - e) * a_cell;
            } else if a < e - tol {
                row.dig += (e - a) * a_cell;
            }
            cells.push([q.0, q.1, p, now, a - e]);
        }
        row.covered = if base.is_empty() { 0.0 } else { n as f64 / base.len() as f64 };
        row.within = if n > 0 { within as f64 / n as f64 } else { 0.0 };
        row.remaining_cut = (out.cut - row.cut_done).max(0.0);
        row.remaining_fill = (out.fill - row.fill_done).max(0.0);
        row.pct = if out.total > 0.0 { (100.0 * (row.cut_done + row.fill_done)) / out.total } else { 0.0 };
        if let Some(sch) = schedule_at(&o.schedule, &row.date) {
            row.scheduled = Some(sch);
            row.ahead = Some(row.pct - sch);
        }
        out.series.push(row);
        out.map = cells;
    }
    out.forecast = forecast(&out.series, 3);
    out
}

/// `cleanProgress(list)`: the survey rows kept in the project file (numbers only, cleaned on load).
pub fn clean_progress(list: Option<&Value>) -> Vec<Value> {
    let fin = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|x| x.is_finite());
    let mut rows: Vec<Value> = crate::js::arr(list)
        .iter()
        .take(400)
        .filter_map(|r| {
            let o = r.as_object()?;
            let date = crate::js::to_js_string(o.get("date")?);
            let b = date.as_bytes();
            let ok = b.len() == 10
                && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() });
            if !ok {
                return None;
            }
            let n = |k: &str, hi: f64| fin(o.get(k)).filter(|v| *v >= 0.0 && *v < hi).unwrap_or(0.0);
            let label: String = crate::js::string_or_empty(o.get("label")).chars().map(|c| if (c as u32) < 32 || c as u32 == 127 { ' ' } else { c }).collect();
            let label = crate::js::slice16(crate::js::trim(&label), 80);
            let big = 1e15;
            Some(json!({
                "date": date, "label": label, "pct": jnum(n("pct", 1000.0)), "cutDone": jnum(n("cutDone", big)), "fillDone": jnum(n("fillDone", big)),
                "remainingCut": jnum(n("remainingCut", big)), "remainingFill": jnum(n("remainingFill", big)), "overCut": jnum(n("overCut", big)),
                "overFill": jnum(n("overFill", big)), "stockpile": jnum(n("stockpile", big)), "dig": jnum(n("dig", big)),
                "within": jnum(n("within", 2.0)), "covered": jnum(n("covered", 2.0)),
            }))
        })
        .collect();
    rows.sort_by(|a, b| a["date"].as_str().unwrap_or("").cmp(b["date"].as_str().unwrap_or("")));
    rows
}
