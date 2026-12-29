//! collector.js (0.8 EG.11): raw data collector files in — total-station field books read into setups and shots, reduced to
//! coordinates and handed to the least-squares adjustment as directions and distances. Plan units are the file's; angles are read
//! into radians. Formats: Carlson/SurvCE RW5 (`OC,…` lines), Leica GSI-8/16 (word blocks), Trimble JobXML (`<FieldBook>` records)
//! and a plain CSV. Every reader says what it did not understand (`problems`) instead of guessing.
//!
//! Where the JS leans on object semantics the same is done here: a point map lists its integer-like names first in numeric order
//! and the rest in the order they were added ([`PointMap::entries`]), and a missing name is the text `null` / `undefined` when it
//! becomes a key or goes through `Number()` (a missing `N`, `E`, `AR`, `HI` … field in an RW5 line reads as 0, as the JS does).
//!
//! Not copied: the JS's `points = {}` takes `__proto__` as a prototype assignment; here it is an ordinary name.

use crate::xml::{El, kid, parse_xml, text_of};
use cc_civil::js::{self, is_ws};
use serde_json::{Value, json};

const D2R: f64 = std::f64::consts::PI / 180.0;

/// A stored or reduced point: northing, easting, elevation (NaN when none) and a code.
#[derive(Clone, Debug)]
pub struct CPt {
    pub n: f64,
    pub e: f64,
    pub z: f64,
    pub code: Option<String>,
}
/// The backsight of a setup: a point name (None = `null`) and the circle reading in radians (None = `null`).
#[derive(Clone, Debug)]
pub struct Backsight {
    pub id: Option<String>,
    pub hz: Option<f64>,
}
/// One observation.
#[derive(Clone, Debug)]
pub struct CShot {
    pub id: Option<String>,
    pub hz: f64,
    pub vz: f64,
    pub sd: f64,
    pub hr: f64,
    pub code: String,
    /// `horizontal` is set by the GSI reader only (true: the distance is horizontal already)
    pub horizontal: Option<bool>,
}
/// One setup of the instrument.
#[derive(Clone, Debug)]
pub struct Setup {
    pub station: Option<String>,
    pub hi: f64,
    pub coords: Option<CPt>,
    pub backsight: Option<Backsight>,
    pub shots: Vec<CShot>,
}

/// A JS object keyed by point name.
#[derive(Clone, Debug, Default)]
pub struct PointMap {
    items: Vec<(String, CPt)>,
}
/// `ToUint32` index test: a canonical array index key (`0`, or no leading zero, at most 4294967294).
fn index_key(k: &str) -> Option<u32> {
    if k.is_empty() || k.len() > 10 || !k.bytes().all(|b| b.is_ascii_digit()) || (k.len() > 1 && k.starts_with('0')) {
        return None;
    }
    k.parse::<u64>().ok().filter(|v| *v <= 4_294_967_294).and_then(|v| u32::try_from(v).ok())
}
impl PointMap {
    pub fn get(&self, k: &str) -> Option<&CPt> {
        self.items.iter().find(|(a, _)| a == k).map(|(_, p)| p)
    }
    pub fn has(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    /// `points[k] = p`: a name already there keeps its place.
    pub fn set(&mut self, k: &str, p: CPt) {
        match self.items.iter_mut().find(|(a, _)| a == k) {
            Some(slot) => slot.1 = p,
            None => self.items.push((k.to_string(), p)),
        }
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    /// `Object.entries(points)`: integer-like names ascending, then the rest in insertion order.
    pub fn entries(&self) -> Vec<(&str, &CPt)> {
        let mut idx: Vec<(u32, &str, &CPt)> = self.items.iter().filter_map(|(k, p)| index_key(k).map(|i| (i, k.as_str(), p))).collect();
        idx.sort_by_key(|x| x.0);
        let mut out: Vec<(&str, &CPt)> = idx.into_iter().map(|(_, k, p)| (k, p)).collect();
        out.extend(self.items.iter().filter(|(k, _)| index_key(k).is_none()).map(|(k, p)| (k.as_str(), p)));
        out
    }
    pub fn to_value(&self) -> Value {
        let mut m = serde_json::Map::new();
        for (k, p) in self.entries() {
            m.insert(k.to_string(), pt_value(p));
        }
        Value::Object(m)
    }
}
fn pt_value(p: &CPt) -> Value {
    let mut v = json!({ "n": p.n, "e": p.e, "z": p.z });
    if let Some(c) = &p.code {
        v["code"] = json!(c);
    }
    v
}
fn key_of(id: &Option<String>) -> &str {
    id.as_deref().unwrap_or("null")
}

/// A read job: `{format, setups, points, problems, noTargetHeight?, shownUnits?}`.
#[derive(Clone, Debug)]
pub struct Job {
    pub format: String,
    pub setups: Vec<Setup>,
    pub points: PointMap,
    pub problems: Vec<Value>,
    pub no_target_height: Option<usize>,
    pub shown_units: Option<String>,
}
impl Job {
    /// The job as the JS object `JSON.stringify` writes (NaN as null).
    pub fn to_value(&self) -> Value {
        let setups: Vec<Value> = self
            .setups
            .iter()
            .map(|s| {
                json!({
                    "station": s.station, "hi": s.hi, "coords": s.coords.as_ref().map(pt_value),
                    "backsight": s.backsight.as_ref().map(|b| json!({ "id": b.id, "hz": b.hz })),
                    "shots": s.shots.iter().map(|k| { let mut v = json!({ "id": k.id, "hz": k.hz, "vz": k.vz, "sd": k.sd, "hr": k.hr, "code": k.code });
                        if let Some(h) = k.horizontal { v["horizontal"] = json!(h); } v }).collect::<Vec<_>>(),
                })
            })
            .collect();
        let mut o = json!({ "format": self.format, "setups": setups, "points": self.points.to_value(), "problems": self.problems });
        if let Some(n) = self.no_target_height {
            o["noTargetHeight"] = json!(n);
        }
        if let Some(u) = &self.shown_units {
            o["shownUnits"] = json!(u);
        }
        o
    }
}

/// `num(v)`: `Number(String(v).replace(/[^\d.+\-eE]/g, ''))`, NaN when not finite or when `String(v)` is blank. `text` is
/// `String(v)`: a missing value is `"null"` or `"undefined"`.
pub fn num(text: &str) -> f64 {
    let kept: String = text.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | 'e' | 'E')).collect();
    let x = js::str_to_number(&kept);
    if x.is_finite() && !js::trim(text).is_empty() { x } else { f64::NAN }
}
fn num_field(v: &Option<String>) -> f64 {
    num(v.as_deref().unwrap_or("null"))
}

/// `dmsDotted(v)`: DDD.MMSSss → radians (the dotted degrees-minutes-seconds many data collectors write).
pub fn dms_dotted(v: f64) -> f64 {
    let s = v.abs();
    let d = s.floor();
    let f = js::round((s - d) * 1e6) / 1e6;
    let m = (f * 100.0 + 1e-7).floor();
    let sec = (f * 100.0 - m) * 100.0;
    let sign = js::sign(if v == 0.0 || v.is_nan() { 1.0 } else { v });
    sign * (d + m / 60.0 + sec / 3600.0) * D2R
}
/// `toRad(v, kind)`: `dms`, `gon`, else degrees.
pub fn to_rad(v: f64, kind: &str) -> f64 {
    match kind {
        "dms" => dms_dotted(v),
        "gon" => v * std::f64::consts::PI / 200.0,
        _ => v * D2R,
    }
}

fn lines(text: &str) -> Vec<&str> {
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
}
fn field(parts: &[&str], key: &str) -> Option<String> {
    parts.iter().find(|x| x.starts_with(key)).map(|p| js::trim(p.get(key.len()..).unwrap_or("")).to_string())
}
fn code_of(parts: &[&str]) -> String {
    parts.iter().find(|x| x.starts_with("--")).map_or(String::new(), |p| p.get(2..).unwrap_or("").to_string())
}

/// `parseRW5(text, o)`: Carlson/SurvCE RW5. `angle` is the option `o.angle` (`deg`, `dms` or `gon`).
pub fn parse_rw5(text: &str, angle: Option<&str>) -> Job {
    let mut job = blank("rw5");
    let mut cur: Option<usize> = None;
    let (mut hi, mut hr) = (0.0f64, 0.0f64);
    let mut units = angle.filter(|a| !a.is_empty()).unwrap_or("deg").to_string();
    let coord = |parts: &[&str]| -> CPt {
        let n = num_field(&field(parts, "N ").or_else(|| field(parts, "N")));
        let e = num_field(&field(parts, "E ").or_else(|| field(parts, "E")));
        CPt { n, e, z: num(&field(parts, "EL").unwrap_or_else(|| "NaN".to_string())), code: None }
    };
    for (i, line) in lines(text).into_iter().enumerate() {
        let l = js::trim(line);
        if l.is_empty() || l.starts_with("--") {
            continue;
        }
        let parts: Vec<&str> = l.split(',').collect();
        let tag = js::upper(parts[0]);
        match tag.as_str() {
            "MO" => {
                if field(&parts, "AU").as_deref() == Some("1") {
                    units = "gon".into();
                } else if angle.is_none_or(str::is_empty) && field(&parts, "AD").as_deref() == Some("0") {
                    units = "dms".into();
                }
            }
            "SP" => {
                let mut c = coord(&parts);
                c.code = Some(code_of(&parts));
                if let Some(id) = field(&parts, "PN")
                    && c.n.is_finite()
                    && c.e.is_finite()
                {
                    job.points.set(&id, c);
                }
            }
            "OC" => {
                let id = field(&parts, "OP");
                let c = coord(&parts);
                let coords = if c.n.is_finite() { Some(c) } else { job.points.get(key_of(&id)).cloned() };
                if let (Some(cc), Some(idv)) = (&coords, id.as_deref().filter(|s| !s.is_empty()))
                    && !job.points.has(idv)
                {
                    job.points.set(idv, cc.clone());
                }
                job.setups.push(Setup { station: id, hi, coords, backsight: None, shots: Vec::new() });
                cur = Some(job.setups.len() - 1);
            }
            "BK" => match cur {
                None => job.problems.push(json!({ "code": "col.order", "line": i + 1 })),
                Some(k) => {
                    let a = num_field(&field(&parts, "BS"));
                    let hz = if a.is_finite() { to_rad(a, &units) } else { 0.0 };
                    job.setups[k].backsight = Some(Backsight { id: field(&parts, "BP"), hz: Some(hz) });
                }
            },
            "LS" => {
                let (h1, h2) = (num_field(&field(&parts, "HI")), num_field(&field(&parts, "HR")));
                if h1.is_finite() {
                    hi = h1;
                    if let Some(k) = cur {
                        job.setups[k].hi = h1;
                    }
                }
                if h2.is_finite() {
                    hr = h2;
                }
            }
            "SS" => {
                let Some(k) = cur else {
                    job.problems.push(json!({ "code": "col.order", "line": i + 1 }));
                    continue;
                };
                let (hz, vz, sd) = (num_field(&field(&parts, "AR")), num_field(&field(&parts, "ZE")), num_field(&field(&parts, "SD")));
                if ![hz, vz, sd].iter().all(|v| v.is_finite()) {
                    job.problems.push(json!({ "code": "col.shot", "line": i + 1 }));
                    continue;
                }
                job.setups[k].shots.push(CShot {
                    id: field(&parts, "FP"),
                    hz: to_rad(hz, &units),
                    vz: to_rad(vz, &units),
                    sd,
                    hr,
                    code: code_of(&parts),
                    horizontal: None,
                });
            }
            "JB" | "GPS" | "TR" | "TP" => {}
            _ => job.problems.push(json!({ "code": "col.unknown", "line": i + 1, "tag": tag })),
        }
    }
    job
}

fn blank(format: &str) -> Job {
    Job {
        format: format.to_string(),
        setups: Vec::new(),
        points: PointMap::default(),
        problems: Vec::new(),
        no_target_height: None,
        shown_units: None,
    }
}

/// `unit(info, raw)` of the GSI reader: the value and its kind (`len`, `ang`, `?`).
fn gsi_unit(info: &str, raw: &str) -> f64 {
    let sign = if raw.starts_with('-') { -1.0 } else { 1.0 };
    let digits = raw.strip_prefix(['+', '-']).unwrap_or(raw);
    let u = info.chars().last().unwrap_or(' ');
    let n = js::str_to_number(digits);
    let pi = std::f64::consts::PI;
    match u {
        '0' | '1' => sign * n / 1000.0,
        '2' => sign * n / 1e5 * pi / 200.0,
        '3' => sign * n / 1e5 * D2R,
        '4' => {
            let s = js::pad_start(&js::num_to_string(n.abs()), 9, '0');
            let part = |a: i64, b: Option<i64>| js::str_to_number(&js::slice16_range(&s, a, b));
            let (d, m) = (part(0, Some(-5)), part(-5, Some(-3)));
            let sc = part(-3, Some(-1)) + part(-1, None) / 10.0;
            sign * (d + m / 60.0 + sc / 3600.0) * D2R
        }
        '6' => sign * n / 1e4 * pi / 200.0,
        '7' => sign * n / 1e4,
        '8' => sign * n / 1e5,
        _ => f64::NAN,
    }
}

/// A GSI word `^(\d\d)(.{4})([+-][0-9A-Za-z]+)$`: (word number, info, sign and digits).
fn gsi_word(w: &str) -> Option<(String, String, String)> {
    let c: Vec<char> = w.chars().collect();
    if c.len() < 8 || !c[0].is_ascii_digit() || !c[1].is_ascii_digit() {
        return None;
    }
    if c[2..6].iter().any(|ch| matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}')) {
        return None;
    }
    if !matches!(c[6], '+' | '-') || !c[7..].iter().all(char::is_ascii_alphanumeric) {
        return None;
    }
    Some((c[..2].iter().collect(), c[2..6].iter().collect(), c[6..].iter().collect()))
}

/// `parseGSI(text)`: Leica GSI-8/16 word blocks.
pub fn parse_gsi(text: &str) -> Job {
    let mut job = blank("gsi");
    let mut cur: Option<usize> = None;
    for (i, line) in lines(text).into_iter().enumerate() {
        let t = js::trim(line);
        let l = t.strip_prefix('*').unwrap_or(t);
        if l.is_empty() {
            continue;
        }
        let mut w: Vec<(String, String, String)> = Vec::new();
        for word in l.split(is_ws).filter(|x| !x.is_empty()) {
            if let Some((k, info, raw)) = gsi_word(word) {
                match w.iter_mut().find(|(a, ..)| *a == k) {
                    Some(slot) => *slot = (k, info, raw),
                    None => w.push((k, info, raw)),
                }
            }
        }
        if w.is_empty() {
            job.problems.push(json!({ "code": "col.unknown", "line": i + 1 }));
            continue;
        }
        let g = |k: &str| w.iter().find(|(a, ..)| a == k);
        let uv = |k: &str| g(k).map_or(f64::NAN, |(_, info, raw)| gsi_unit(info, raw));
        let id: Option<String> = g("11").map(|(_, _, raw)| {
            let r = raw.strip_prefix(['+', '-']).unwrap_or(raw);
            r.trim_start_matches('0').to_string()
        });
        if g("81").is_some() && g("82").is_some() && g("21").is_none() {
            let (e, nn) = (uv("81"), uv("82"));
            let z = if g("83").is_some() { uv("83") } else { f64::NAN };
            if let Some(idv) = id.as_deref().filter(|s| !s.is_empty()) {
                job.points.set(idv, CPt { n: nn, e, z, code: Some(String::new()) });
            }
            continue;
        }
        if g("88").is_some() && g("21").is_none() {
            let coords = job.points.get(key_of(&id)).cloned();
            job.setups.push(Setup { station: id, hi: uv("88"), coords, backsight: None, shots: Vec::new() });
            cur = Some(job.setups.len() - 1);
            continue;
        }
        if g("21").is_some() && g("22").is_some() && (g("31").is_some() || g("32").is_some()) {
            let Some(k) = cur else {
                job.problems.push(json!({ "code": "col.order", "line": i + 1 }));
                continue;
            };
            let (hz, vz) = (uv("21"), uv("22"));
            let slope = g("31").is_some();
            let sd = uv(if slope { "31" } else { "32" });
            let hr = if g("87").is_some() { uv("87") } else { 0.0 };
            if job.setups[k].backsight.is_none() {
                job.setups[k].backsight = Some(Backsight { id, hz: Some(hz) });
                continue;
            }
            job.setups[k].shots.push(CShot { id, hz, vz, sd, hr, code: String::new(), horizontal: Some(!slope) });
            continue;
        }
        job.problems.push(json!({ "code": "col.unknown", "line": i + 1 }));
    }
    job
}

/// `parseJobXML(text)`: only the field book is read — stored coordinate records and total station observations; a record that
/// cannot be read is reported by point name and left out; records marked deleted are passed over.
pub fn parse_job_xml(text: &str) -> Job {
    let mut job = blank("jobxml");
    let root = match parse_xml(text, 256) {
        Ok(r) => r,
        Err(e) => {
            job.problems.push(json!({ "code": "col.xml", "message": js::slice16(&e.0, 120) }));
            return job;
        }
    };
    let mut no_target = 0usize;
    let fb: &El = kid(Some(&root), "FieldBook").unwrap_or(&root);
    let mut cur: Option<usize> = None;
    let value = |el: Option<&El>| -> f64 {
        let v = text_of(el);
        if v.is_empty() { f64::NAN } else { js::str_to_number(&v) }
    };
    let bad = |el: Option<&El>| !text_of(el).is_empty() && !value(el).is_finite();
    let mut targets: Vec<(String, Option<&El>)> = Vec::new();
    for r in &fb.children {
        if r.name == "TargetRecord"
            && let Some(id) = r.attr("ID")
        {
            match targets.iter_mut().find(|(k, _)| k == id) {
                Some(slot) => slot.1 = kid(Some(r), "TargetHeight"),
                None => targets.push((id.to_string(), kid(Some(r), "TargetHeight"))),
            }
        }
    }
    for r in &fb.children {
        if text_of(kid(Some(r), "Deleted")) == "true" {
            continue;
        }
        let r = Some(r);
        let name = r.map_or("", |e| e.name.as_str());
        if name == "StationRecord" {
            let id = text_of(kid(r, "StationName"));
            let hi = kid(r, "TheodoliteHeight");
            if bad(hi) {
                job.problems.push(json!({ "code": "col.hi", "id": id }));
            }
            let v = value(hi);
            let hiv = if bad(hi) {
                f64::NAN
            } else if v == 0.0 || v.is_nan() {
                0.0
            } else {
                v
            };
            let coords = job.points.get(&id).cloned();
            job.setups.push(Setup { station: Some(id), hi: hiv, coords, backsight: None, shots: Vec::new() });
            cur = Some(job.setups.len() - 1);
        } else if name == "BackBearingRecord" && cur.is_some() {
            let hz = ["Circle", "HorizontalCircle", "Face1HorizontalCircle"].iter().map(|k| value(kid(r, k))).find(|v| v.is_finite());
            let a = text_of(kid(r, "BackSight"));
            let b = if a.is_empty() { text_of(kid(r, "BackSightName")) } else { a };
            if let Some(k) = cur {
                job.setups[k].backsight = Some(Backsight { id: if b.is_empty() { None } else { Some(b) }, hz: hz.map(|h| h * D2R) });
            }
        } else if name == "PointRecord" {
            let id = text_of(kid(r, "Name"));
            let c = kid(r, "Circle").or_else(|| kid(r, "Observation"));
            let grid = kid(r, "Grid").or_else(|| kid(r, "ComputedGrid"));
            let code = text_of(kid(r, "Code"));
            let has_obs = c.is_some_and(|c| kid(Some(c), "HorizontalCircle").is_some() || kid(Some(c), "EDMDistance").is_some());
            if grid.is_some() && !has_obs {
                let (n, e, z) = (value(kid(grid, "North")), value(kid(grid, "East")), kid(grid, "Elevation"));
                if id.is_empty() || !n.is_finite() || !e.is_finite() || bad(z) {
                    job.problems.push(json!({ "code": "col.damaged", "id": id }));
                    continue;
                }
                job.points.set(&id, CPt { n, e, z: value(z), code: Some(code) });
            } else if let Some(c) = c {
                let Some(k) = cur else {
                    job.problems.push(json!({ "code": "col.order", "id": id }));
                    continue;
                };
                let (hz, vz, sd) =
                    (value(kid(Some(c), "HorizontalCircle")), value(kid(Some(c), "VerticalCircle")), value(kid(Some(c), "EDMDistance")));
                if ![hz, vz, sd].iter().all(|v| v.is_finite()) || sd <= 0.0 {
                    job.problems.push(json!({ "code": "col.shot", "id": id }));
                    continue;
                }
                let tid = text_of(kid(r, "TargetID"));
                let th = kid(r, "TargetHeight").or_else(|| targets.iter().find(|(k, _)| *k == tid).and_then(|(_, el)| *el));
                if bad(th) {
                    job.problems.push(json!({ "code": "col.shot", "id": id }));
                    continue;
                }
                if !value(th).is_finite() {
                    no_target += 1;
                }
                let h = value(th);
                job.setups[k].shots.push(CShot {
                    id: Some(id),
                    hz: hz * D2R,
                    vz: vz * D2R,
                    sd,
                    hr: if h == 0.0 || h.is_nan() { 0.0 } else { h },
                    code,
                    horizontal: None,
                });
            } else {
                job.problems.push(json!({ "code": "col.nocoords", "id": id }));
            }
        }
    }
    let points = job.points.clone();
    for s in &mut job.setups {
        if s.coords.is_none()
            && let Some(p) = points.get(key_of(&s.station))
        {
            s.coords = Some(p.clone());
        }
        if let Some(b) = &mut s.backsight
            && b.id.is_some()
            && b.hz.is_none()
        {
            b.hz = s.shots.iter().find(|k| k.id == b.id).map(|k| k.hz);
        }
    }
    let shown = text_of(kid(kid(kid(Some(&root), "Environment"), "DisplaySettings"), "DistanceUnits"));
    job.no_target_height = Some(no_target);
    job.shown_units = Some(js::slice16(&shown, 40));
    job
}

/// `parseCSV(text, o)`: `station, backsight, target, hz, vz, slope distance, target height, code`, plus `point,name,n,e,z,code` rows.
pub fn parse_csv(text: &str, angle: Option<&str>) -> Job {
    let mut job = blank("csv");
    let mut cur: Option<usize> = None;
    let kind = angle.filter(|a| !a.is_empty()).unwrap_or("deg");
    for (i, line) in lines(text).into_iter().enumerate() {
        let l = js::trim(line);
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let c: Vec<&str> = l.split(',').map(js::trim).collect();
        let lc = js::lower(c[0]);
        if lc == "station" || lc == "stn" {
            continue;
        }
        let at = |k: usize| -> &str { c.get(k).copied().unwrap_or("undefined") };
        if lc == "point" {
            let (n, e) = (num(at(2)), num(at(3)));
            if n.is_finite() && e.is_finite() {
                job.points.set(at(1), CPt { n, e, z: num(at(4)), code: Some(c.get(5).copied().unwrap_or("").to_string()) });
            }
            continue;
        }
        let stn = c[0];
        if cur.is_none_or(|k| job.setups[k].station.as_deref() != Some(stn)) {
            job.setups.push(Setup { station: Some(stn.to_string()), hi: 0.0, coords: None, backsight: None, shots: Vec::new() });
            cur = Some(job.setups.len() - 1);
        }
        let Some(k) = cur else { continue };
        let (a, v, d) = (num(at(3)), num(at(4)), num(at(5)));
        if ![a, v, d].iter().all(|x| x.is_finite()) {
            job.problems.push(json!({ "code": "col.shot", "line": i + 1 }));
            continue;
        }
        let (bs, tg) = (c.get(1).copied(), c.get(2).copied());
        if tg == bs && job.setups[k].backsight.is_none() {
            job.setups[k].backsight = Some(Backsight { id: bs.map(str::to_string), hz: Some(to_rad(a, kind)) });
            continue;
        }
        let h = num(at(6));
        job.setups[k].shots.push(CShot {
            id: tg.map(str::to_string),
            hz: to_rad(a, kind),
            vz: to_rad(v, kind),
            sd: d,
            hr: if h == 0.0 || h.is_nan() { 0.0 } else { h },
            code: c.get(7).copied().unwrap_or("").to_string(),
            horizontal: None,
        });
        if job.setups[k].backsight.is_none() && bs.is_some_and(|b| !b.is_empty()) {
            job.setups[k].backsight = Some(Backsight { id: bs.map(str::to_string), hz: None });
        }
    }
    let points = job.points.clone();
    for s in &mut job.setups {
        s.coords = points.get(key_of(&s.station)).cloned();
    }
    job
}

/// A match for `^\s*(pattern)` at the start of some line of `text` (the JS's `/m` flag).
fn at_line_start(text: &str, pat: &dyn Fn(&str) -> bool) -> bool {
    let is_term = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    for (q, _) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        let Some(rest) = text.get(q..) else { continue };
        if !pat(rest) {
            continue;
        }
        let before = text.get(..q).unwrap_or("");
        let kept = before.trim_end_matches(is_ws);
        let ws = before.get(kept.len()..).unwrap_or("");
        if kept.is_empty() || ws.chars().any(is_term) {
            return true;
        }
    }
    false
}

/// `sniff(text)`: `jobxml`, `gsi`, `rw5` or `csv` from the first 2000 characters.
pub fn sniff(text: &str) -> &'static str {
    let t = js::slice16(text, 2000);
    let lower = js::lower(&t);
    let jobxml = lower.match_indices('<').any(|(i, _)| {
        let rest = lower.get(i + 1..).unwrap_or("").trim_start_matches(is_ws);
        rest.starts_with("jobfile") || rest.starts_with("fieldbook")
    });
    if jobxml {
        return "jobxml";
    }
    let gsi = |rest: &str| {
        let r = rest.strip_prefix('*').unwrap_or(rest);
        let b: Vec<char> = r.chars().take(7).collect();
        b.len() == 7 && b[0] == '1' && b[1] == '1' && b[2..6].iter().all(char::is_ascii_digit) && matches!(b[6], '+' | '-')
    };
    if at_line_start(&t, &gsi) {
        return "gsi";
    }
    let rw5 = |rest: &str| ["JB,", "MO,", "OC,", "SP,", "BK,", "LS,", "SS,"].iter().any(|p| rest.starts_with(p));
    if at_line_start(&t, &rw5) {
        return "rw5";
    }
    "csv"
}

/// Options of [`read_collector`]: a format to force and the angle unit (`deg`, `dms`, `gon`).
#[derive(Clone, Debug, Default)]
pub struct ReadOpts {
    pub format: Option<String>,
    pub angle: Option<String>,
}

/// `readCollector(text, o)`.
pub fn read_collector(text: &str, o: &ReadOpts) -> Job {
    let format = match o.format.as_deref() {
        Some(f) if !f.is_empty() => f.to_string(),
        _ => sniff(&js::slice16(text, 2000)).to_string(),
    };
    let src = js::slice16(text, if format == "jobxml" { 200_000_000 } else { 20_000_000 });
    let angle = o.angle.as_deref();
    let mut job = match format.as_str() {
        "rw5" => parse_rw5(&src, angle),
        "gsi" => parse_gsi(&src),
        "jobxml" => parse_job_xml(&src),
        _ => parse_csv(&src, angle),
    };
    job.format = format;
    let shots: usize = job.setups.iter().map(|s| s.shots.len()).sum();
    if shots == 0 {
        job.problems.push(json!({ "code": "col.empty" }));
    }
    job
}

/// One reduced shot.
#[derive(Clone, Debug)]
pub struct Reduced {
    pub station: Option<String>,
    pub id: Option<String>,
    pub az: f64,
    pub hd: f64,
    pub p: CPt,
}
/// What [`reduce`] gives: the points by name, the shots and the problems.
#[derive(Clone, Debug, Default)]
pub struct Reduction {
    pub points: PointMap,
    pub shots: Vec<Reduced>,
    pub problems: Vec<Value>,
}

/// `reduce(job, {scale})`: polar reduction from each setup's station and backsight (azimuth clockwise from north).
pub fn reduce(setups: &[Setup], points: &PointMap, scale: f64) -> Reduction {
    let mut out = Reduction::default();
    for s in setups {
        let st = s.coords.clone().or_else(|| points.get(key_of(&s.station)).cloned());
        let Some(st) = st else {
            out.problems.push(json!({ "code": "col.nostation", "station": s.station }));
            continue;
        };
        let bs = s.backsight.as_ref().and_then(|b| points.get(key_of(&b.id)));
        let mut orient = 0.0;
        match (bs, s.backsight.as_ref().and_then(|b| b.hz)) {
            (Some(bs), Some(hz)) => orient = (bs.e - st.e).atan2(bs.n - st.n) - hz,
            _ => out.problems.push(json!({ "code": "col.nobacksight", "station": s.station })),
        }
        for k in &s.shots {
            let flat = k.horizontal == Some(true);
            let hd = (if flat { k.sd } else { k.sd * k.vz.sin() }) * scale;
            let az = orient + k.hz;
            let dz = if flat { 0.0 } else { k.sd * k.vz.cos() + s.hi - k.hr };
            let p = CPt {
                n: st.n + hd * az.cos(),
                e: st.e + hd * az.sin(),
                z: if st.z.is_finite() { st.z + dz } else { f64::NAN },
                code: Some(k.code.clone()),
            };
            out.shots.push(Reduced { station: s.station.clone(), id: k.id.clone(), az, hd, p: p.clone() });
            if let Some(id) = k.id.as_deref().filter(|s| !s.is_empty())
                && out.points.get(id).is_none()
            {
                out.points.set(id, p);
            }
        }
    }
    out
}

impl Reduction {
    /// The reduction as the JS object `JSON.stringify` writes.
    pub fn to_value(&self) -> Value {
        let shots: Vec<Value> = self
            .shots
            .iter()
            .map(|k| {
                let mut v = pt_value(&k.p);
                v["station"] = json!(k.station);
                v["id"] = json!(k.id);
                v["az"] = json!(k.az);
                v["hd"] = json!(k.hd);
                v
            })
            .collect();
        json!({ "points": self.points.to_value(), "shots": shots, "problems": self.problems })
    }
}

/// A survey point of [`job_points`].
#[derive(Clone, Debug)]
pub struct SurveyPoint {
    pub n: String,
    pub x: f64,
    pub y: f64,
    pub z: Option<f64>,
    pub d: String,
}
/// What [`job_points`] gives.
#[derive(Clone, Debug, Default)]
pub struct JobPoints {
    pub points: Vec<SurveyPoint>,
    pub stored: usize,
    pub reduced: usize,
    pub checks: usize,
    pub repeats: usize,
    pub unnamed: usize,
    pub problems: Vec<Value>,
}
impl JobPoints {
    pub fn to_value(&self) -> Value {
        json!({
            "points": self.points.iter().map(|p| json!({ "n": p.n, "x": p.x, "y": p.y, "z": p.z, "d": p.d })).collect::<Vec<_>>(),
            "stored": self.stored, "reduced": self.reduced, "checks": self.checks, "repeats": self.repeats, "unnamed": self.unnamed, "problems": self.problems,
        })
    }
}

/// `jobPoints(job)`: the stored coordinates, then the points reduced from shots, in the file's own length unit. A setup whose
/// station has no coordinates, or whose backsight gives no direction, is left out and reported.
pub fn job_points(job: &Job) -> JobPoints {
    let mut out =
        JobPoints { problems: job.problems.iter().filter(|p| p["code"] != json!("col.empty")).cloned().collect(), ..JobPoints::default() };
    let mut known = PointMap::default();
    let add = |out: &mut JobPoints, known: &mut PointMap, id: &str, p: &CPt| {
        known.set(id, p.clone());
        let d: String =
            p.code.as_deref().unwrap_or("").chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
        out.points.push(SurveyPoint {
            n: js::slice16(id, 60),
            x: p.e,
            y: p.n,
            z: p.z.is_finite().then_some(p.z),
            d: js::slice16(js::trim(&d), 200),
        });
    };
    for (id, p) in job.points.entries() {
        add(&mut out, &mut known, id, p);
        out.stored += 1;
    }
    for s in &job.setups {
        if s.shots.is_empty() {
            continue;
        }
        let st = known.get(key_of(&s.station)).cloned();
        let bs = match &s.backsight {
            Some(b) if b.id.is_some() => known.get(key_of(&b.id)).cloned(),
            _ => None,
        };
        let Some(st) = st else {
            out.problems.push(json!({ "code": "col.nostation", "station": s.station, "n": s.shots.len() }));
            continue;
        };
        let hz = s.backsight.as_ref().and_then(|b| b.hz);
        let ok = match (&bs, hz) {
            (Some(b), Some(h)) => h.is_finite() && (b.n - st.n).hypot(b.e - st.e) >= 1e-6,
            _ => false,
        };
        if !ok {
            out.problems.push(json!({ "code": "col.nobacksight", "station": s.station, "n": s.shots.len() }));
            continue;
        }
        let mut one = s.clone();
        one.coords = Some(st);
        for k in reduce(&[one], &known, 1.0).shots {
            match k.id.as_deref().filter(|s| !s.is_empty()) {
                None => out.unnamed += 1,
                Some(id) if job.points.has(id) => {
                    let _ = id;
                    out.checks += 1;
                }
                Some(id) if known.has(id) => out.repeats += 1,
                Some(id) => {
                    add(&mut out, &mut known, id, &k.p);
                    out.reduced += 1;
                }
            }
        }
    }
    out
}

/// Options of [`to_observations`] (defaults: 5″ in radians, 0.005, 0).
#[derive(Clone, Copy, Debug)]
pub struct ObsOpts {
    pub sd_dir: f64,
    pub sd_dist: f64,
    pub sd_ctrl: f64,
}
impl Default for ObsOpts {
    fn default() -> Self {
        ObsOpts { sd_dir: (5.0 / 3600.0) * D2R, sd_dist: 0.005, sd_ctrl: 0.0 }
    }
}

/// `toObservations(job, o)` → `{points, obs, free}` for the least-squares adjustment (x = easting, y = northing): stations with
/// coordinates and known backsights are control; every other shot target is free.
pub fn to_observations(job: &Job, o: &ObsOpts) -> Value {
    let red = reduce(&job.setups, &job.points, 1.0);
    let mut pts: Vec<(String, Value)> = Vec::new();
    let mut obs: Vec<Value> = Vec::new();
    let mut free: Vec<String> = Vec::new();
    for (id, p) in job.points.entries() {
        let mut v = json!({ "x": p.e, "y": p.n, "fixed": true });
        if o.sd_ctrl != 0.0 && !o.sd_ctrl.is_nan() {
            v["sx"] = json!(o.sd_ctrl);
            v["sy"] = json!(o.sd_ctrl);
        }
        pts.push((id.to_string(), v));
    }
    let has = |pts: &Vec<(String, Value)>, k: &str| pts.iter().any(|(a, _)| a == k);
    for (k, s) in job.setups.iter().enumerate() {
        if !has(&pts, key_of(&s.station)) {
            continue;
        }
        if let Some(b) = &s.backsight
            && let (Some(id), Some(hz)) = (b.id.as_deref().filter(|i| !i.is_empty()), b.hz)
            && has(&pts, id)
        {
            obs.push(json!({ "type": "dir", "at": s.station, "to": id, "value": hz, "sd": o.sd_dir, "set": k }));
        }
        for sh in &s.shots {
            let Some(shid) = sh.id.as_deref().filter(|i| !i.is_empty()) else { continue };
            let Some(r) = red.shots.iter().find(|q| q.station == s.station && q.id == sh.id) else { continue };
            if !has(&pts, shid) {
                pts.push((shid.to_string(), json!({ "x": r.p.e, "y": r.p.n })));
                if !free.iter().any(|f| f == shid) {
                    free.push(shid.to_string());
                }
            }
            obs.push(json!({ "type": "dir", "at": s.station, "to": shid, "value": sh.hz, "sd": o.sd_dir, "set": k }));
            obs.push(json!({ "type": "dist", "from": s.station, "to": shid, "value": r.hd, "sd": o.sd_dist }));
        }
    }
    let mut m = serde_json::Map::new();
    for (k, v) in pts {
        m.insert(k, v);
    }
    json!({ "points": Value::Object(m), "obs": obs, "free": free })
}
