//! dem-read.js — a classic USGS DEM (.dem, the 1990s "Digital Elevation Model" text format: one 1024-character Type A header, one Type B
//! record per profile (a column of elevations running south to north), an optional Type C accuracy record) read into a regular grid
//! (0.14 CVT.3 lane D). The header is read at its fixed columns; the profiles are read as numbers, not by block position, so files with
//! line ends, with the 1024 padding or without it, and with a profile cut short, all read. An error is its code (`dem.err.*`), as the
//! JavaScript throws it; the notes are catalog keys (`dem.note.*`).

use cc_civil::js::round;

pub const VOID: f64 = -32767.0;
pub const MAX_PROFILES: usize = 20000;
pub const MAX_CELLS: f64 = 40e6;

/// A USGS DEM as a grid: row 0 = north, NaN = void.
#[derive(Clone, Debug)]
pub struct Dem {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub dy: f64,
    pub z: Vec<f32>,
    pub nodata: f64,
    /// 'utm' | 'geographic' | 'stateplane' | 'other'
    pub system: &'static str,
    pub zone: f64,
    /// 'm' | 'ft' | 'arcsec' | 'rad'
    pub xy_unit: &'static str,
    pub z_unit: &'static str,
    pub epsg: Option<u32>,
    pub level: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub profiles: usize,
    pub sides: f64,
    pub notes: Vec<&'static str>,
    pub voids: usize,
    pub cells: usize,
    pub lo: f64,
    pub hi: f64,
}

fn is_js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{feff}' | '\u{2028}' | '\u{2029}')
        || (c.is_whitespace() && c != '\u{85}')
}
/// `parseInt(s, 10)`.
fn parse_int(s: &str) -> f64 {
    let t = s.trim_start_matches(is_js_space);
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v: f64 = digits.parse().unwrap_or(f64::NAN);
    if neg { -v } else { v }
}
/// `parseFloat(s)`: the longest decimal prefix after the leading white space.
fn parse_float(s: &str) -> f64 {
    let t = s.trim_start_matches(is_js_space);
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    if matches!(b.first(), Some('+' | '-')) {
        i += 1;
    }
    let rest: String = b[i..].iter().collect();
    if rest.starts_with("Infinity") {
        return if b.first() == Some(&'-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let (mut int_d, mut frac_d) = (0, 0);
    while b.get(i).is_some_and(char::is_ascii_digit) {
        i += 1;
        int_d += 1;
    }
    if b.get(i) == Some(&'.') {
        let mut j = i + 1;
        while b.get(j).is_some_and(char::is_ascii_digit) {
            j += 1;
            frac_d += 1;
        }
        if int_d > 0 || frac_d > 0 {
            i = j;
        }
    }
    if int_d == 0 && frac_d == 0 {
        return f64::NAN;
    }
    if matches!(b.get(i), Some('e' | 'E')) {
        let mut j = i + 1;
        if matches!(b.get(j), Some('+' | '-')) {
            j += 1;
        }
        let st = j;
        while b.get(j).is_some_and(char::is_ascii_digit) {
            j += 1;
        }
        if j > st {
            i = j;
        }
    }
    let text: String = b[..i].iter().collect();
    text.parse().unwrap_or(f64::NAN)
}
/// `D(s)`: `parseFloat(String(s).trim().replace(/[Dd]/, 'E'))`.
fn d(s: &str) -> f64 {
    let t: String = s.trim_matches(is_js_space).to_string();
    let t = match t.find(['D', 'd']) {
        Some(i) => format!("{}E{}", &t[..i], &t[i + 1..]),
        None => t,
    };
    parse_float(&t)
}

/// `text.match(NUMBER)` with `NUMBER = /[-+]?(?:\d+\.\d*|\.\d+)(?:[DdEe][-+]?\d+)?|[-+]?\d+/g`.
fn numbers(s: &str) -> Vec<String> {
    let b: Vec<char> = s.chars().collect();
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let exp = |i: usize| -> usize {
        if matches!(b.get(i), Some('D' | 'd' | 'E' | 'e')) {
            let mut j = i + 1;
            if matches!(b.get(j), Some('+' | '-')) {
                j += 1;
            }
            let e = digits(j);
            if e > j {
                return e;
            }
        }
        i
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let st = i;
        let s0 = if matches!(b.get(i), Some('+' | '-')) { i + 1 } else { i };
        let dend = digits(s0);
        // \d+\.\d*  |  \.\d+
        let first = if dend > s0 && b.get(dend) == Some(&'.') {
            Some(digits(dend + 1))
        } else if b.get(s0) == Some(&'.') && digits(s0 + 1) > s0 + 1 {
            Some(digits(s0 + 1))
        } else {
            None
        };
        let end = match first {
            Some(e) => Some(exp(e)),
            None if dend > s0 => Some(dend),
            None => None,
        };
        match end {
            Some(e) => {
                out.push(b[st..e].iter().collect());
                i = e;
            }
            None => i += 1,
        }
    }
    out
}
fn is_int(s: &str) -> bool {
    let plain = !s.contains(['.', 'D', 'd', 'E', 'e']);
    plain || {
        let t = s.strip_prefix(['+', '-']).unwrap_or(s);
        !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())
    }
}
/// `+token` for an integer token.
fn to_num(s: &str) -> f64 {
    s.parse().unwrap_or(f64::NAN)
}

struct Profile {
    nrows: usize,
    x0: f64,
    y0: f64,
    datum: f64,
    v: Vec<f64>,
}

/// `readUsgsDem(text)` → the grid, or the code of the refusal.
pub fn read_usgs_dem(text: &str) -> Result<Dem, &'static str> {
    let u: Vec<u16> = text.encode_utf16().collect();
    if u.len() < 900 {
        return Err("dem.err.short");
    }
    let sl = |a: usize, b: usize| String::from_utf16_lossy(&u[a.min(u.len())..b.min(u.len())]);
    let a_len = u.len().min(1024);
    let ia = |s: usize, e: usize| parse_int(&sl(s - 1, e.min(a_len)));
    let (level, pattern, system, zone) = (ia(145, 150), ia(151, 156), ia(157, 162), ia(163, 168));
    let (g_unit, z_unit_code, sides) = (ia(529, 534), ia(535, 540), ia(541, 546));
    if !(level >= 0.0 && level <= 4.0) || !(z_unit_code == 1.0 || z_unit_code == 2.0) || ![0.0, 1.0, 2.0, 3.0].contains(&g_unit) {
        return Err("dem.err.notdem");
    }
    let part = |s: usize, e: usize| sl(s.min(a_len), e.min(a_len));
    if !part(546, 738).contains(['D', 'd']) {
        return Err("dem.err.notdem");
    }
    let mut corners = Vec::new();
    for i in 0..8 {
        corners.push(d(&part(546 + i * 24, 570 + i * 24)));
    }
    let _ = corners;
    let (lo, hi) = (d(&part(738, 762)), d(&part(762, 786)));
    let mut notes: Vec<&'static str> = Vec::new();
    if pattern != 1.0 {
        notes.push("dem.note.pattern");
    }
    let (rx, ry, rz) = (d(&part(816, 828)), d(&part(828, 840)), d(&part(840, 852)));
    // where Type A ends: the first line end within the first 1100 characters if there is one, else column 1024
    let nl = u[..a_len].iter().position(|c| *c == 10);
    let p = match nl {
        Some(n) if n > 800 && n < 1000 => n + 1,
        _ => 1024,
    };
    let body = String::from_utf16_lossy(&u[p.min(u.len())..]);
    let tokens = numbers(&body);
    let mut prof: Vec<Profile> = Vec::new();
    let mut t = 0usize;
    while t + 9 <= tokens.len() {
        if !(is_int(&tokens[t]) && is_int(&tokens[t + 1]) && is_int(&tokens[t + 2]) && is_int(&tokens[t + 3])) {
            break;
        }
        let (_row, col, nrows, ncols) = (to_num(&tokens[t]), to_num(&tokens[t + 1]), to_num(&tokens[t + 2]), to_num(&tokens[t + 3]));
        if !(nrows >= 1.0 && nrows <= 100_000.0) || ncols != 1.0 || !(col >= 0.0) {
            break;
        }
        let (x0, y0, datum) = (d(&tokens[t + 4]), d(&tokens[t + 5]), d(&tokens[t + 6]));
        if ![x0, y0, datum].iter().all(|v| v.is_finite()) {
            break;
        }
        t += 9;
        let nrows = nrows as usize;
        let have = nrows.min(tokens.len() - t);
        let mut v = vec![f64::NAN; nrows];
        for i in 0..have {
            if !is_int(&tokens[t + i]) {
                notes.push("dem.note.cut");
                break;
            }
            v[i] = to_num(&tokens[t + i]);
        }
        t += have;
        let cut = have < nrows;
        prof.push(Profile { nrows, x0, y0, datum, v });
        if cut {
            notes.push("dem.note.cut");
            break;
        }
        if prof.len() > MAX_PROFILES {
            return Err("dem.err.big");
        }
    }
    if prof.is_empty() {
        return Err("dem.err.noprofiles");
    }
    let dz = if rz.is_finite() && rz > 0.0 { rz } else { 1.0 };
    let dxs = (rx.is_finite() && rx > 0.0).then_some(rx);
    let dys = (ry.is_finite() && ry > 0.0).then_some(ry);
    let cols = prof.len();
    let xs: Vec<f64> = prof.iter().map(|q| q.x0).collect();
    let dx = dxs.unwrap_or(if cols > 1 { (xs[1] - xs[0]).abs() } else { 1.0 });
    let dy = dys.unwrap_or(1.0);
    let (mut y_min, mut y_max) = (f64::INFINITY, f64::NEG_INFINITY);
    for q in &prof {
        y_min = y_min.min(q.y0);
        y_max = y_max.max(q.y0 + (q.nrows as f64 - 1.0) * dy);
    }
    let rows_f = round((y_max - y_min) / dy) + 1.0;
    if !(rows_f >= 1.0) || cols as f64 * rows_f > MAX_CELLS {
        return Err("dem.err.big");
    }
    let rows = rows_f as usize;
    let mut z = vec![f32::NAN; cols * rows];
    let (mut voids, mut cells) = (0usize, 0usize);
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for (c, q) in prof.iter().enumerate() {
        let r0 = round((q.y0 - y_min) / dy);
        for i in 0..q.nrows {
            let raw = q.v[i];
            let row = rows as f64 - 1.0 - (r0 + i as f64);
            if row < 0.0 || row >= rows as f64 {
                continue;
            }
            if raw.is_nan() {
                continue;
            }
            if raw == VOID || raw == -99999.0 {
                voids += 1;
                continue;
            }
            let e = q.datum + raw * dz;
            z[row as usize * cols + c] = e as f32;
            cells += 1;
            if e < min {
                min = e;
            }
            if e > max {
                max = e;
            }
        }
    }
    if cells == 0 {
        return Err("dem.err.novalues");
    }
    if voids > 0 {
        notes.push("dem.note.voids");
    }
    let xy_unit = if g_unit == 2.0 {
        "m"
    } else if g_unit == 1.0 {
        "ft"
    } else if g_unit == 3.0 {
        "arcsec"
    } else {
        "rad"
    };
    let sys = if system == 0.0 {
        "geographic"
    } else if system == 1.0 {
        "utm"
    } else if system == 2.0 {
        "stateplane"
    } else {
        "other"
    };
    let mut epsg = None;
    if sys == "utm" && zone >= 1.0 && zone <= 60.0 {
        epsg = Some(26900 + zone as u32); // NAD83 assumed: the file's datum field is not read
    }
    if sys == "geographic" {
        epsg = Some(4269);
    }
    let mut seen: Vec<&'static str> = Vec::new();
    for n in notes {
        if !seen.contains(&n) {
            seen.push(n);
        }
    }
    Ok(Dem {
        name: String::from_utf16_lossy(&u[..40.min(u.len())]).trim_matches(is_js_space).to_string(),
        width: cols,
        height: rows,
        x0: xs.iter().copied().fold(f64::INFINITY, f64::min),
        y0: y_max,
        dx,
        dy,
        z,
        nodata: VOID,
        system: sys,
        zone,
        xy_unit,
        z_unit: if z_unit_code == 1.0 { "ft" } else { "m" },
        epsg,
        level,
        min: Some(min),
        max: Some(max),
        profiles: cols,
        sides,
        notes: seen,
        voids,
        cells,
        lo,
        hi,
    })
}
