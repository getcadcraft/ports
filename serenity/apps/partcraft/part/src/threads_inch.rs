//! threads.js and design-features.js (0.17.0): the inch, pipe and taper thread tables, `inchFormOf`, `gaugeLength`,
//! `threadDims` for every table form, and `holeThread(size)`: a tapped hole's `[nominal d, pitch, bore diameter]` (metric or inch).

use crate::js;
use crate::readers::iso_coarse;
use crate::threads::Dims;

pub const INCH_FORMS: [&str; 9] = ["unc", "unf", "bsw", "g", "r", "rc", "rp", "npt", "acme"];
pub const TAPER_FORMS: [&str; 3] = ["r", "rc", "npt"];
const WHITWORTH_DEPTH: f64 = 0.640327;

fn numbered(n: f64) -> f64 {
    (60.0 + 13.0 * n) / 1000.0
}

/// `INCH_THREADS[form].rows`: (size, major diameter in inches, threads per inch).
fn inch_rows(form: &str) -> Vec<(String, f64, f64)> {
    let r = |s: &str, d: f64, t: f64| (s.to_string(), d, t);
    match form {
        "unc" => vec![
            r("#1", numbered(1.0), 64.0),
            r("#2", numbered(2.0), 56.0),
            r("#3", numbered(3.0), 48.0),
            r("#4", numbered(4.0), 40.0),
            r("#5", numbered(5.0), 40.0),
            r("#6", numbered(6.0), 32.0),
            r("#8", numbered(8.0), 32.0),
            r("#10", numbered(10.0), 24.0),
            r("#12", numbered(12.0), 24.0),
            r("1/4", 1.0 / 4.0, 20.0),
            r("5/16", 5.0 / 16.0, 18.0),
            r("3/8", 3.0 / 8.0, 16.0),
            r("7/16", 7.0 / 16.0, 14.0),
            r("1/2", 1.0 / 2.0, 13.0),
            r("9/16", 9.0 / 16.0, 12.0),
            r("5/8", 5.0 / 8.0, 11.0),
            r("3/4", 3.0 / 4.0, 10.0),
            r("7/8", 7.0 / 8.0, 9.0),
            r("1", 1.0, 8.0),
            r("1-1/8", 9.0 / 8.0, 7.0),
            r("1-1/4", 5.0 / 4.0, 7.0),
            r("1-3/8", 11.0 / 8.0, 6.0),
            r("1-1/2", 3.0 / 2.0, 6.0),
            r("1-3/4", 7.0 / 4.0, 5.0),
            r("2", 2.0, 4.5),
            r("2-1/4", 9.0 / 4.0, 4.5),
            r("2-1/2", 5.0 / 2.0, 4.0),
            r("2-3/4", 11.0 / 4.0, 4.0),
            r("3", 3.0, 4.0),
            r("3-1/4", 13.0 / 4.0, 4.0),
            r("3-1/2", 7.0 / 2.0, 4.0),
            r("3-3/4", 15.0 / 4.0, 4.0),
            r("4", 4.0, 4.0),
        ],
        "unf" => vec![
            r("#0", numbered(0.0), 80.0),
            r("#1", numbered(1.0), 72.0),
            r("#2", numbered(2.0), 64.0),
            r("#3", numbered(3.0), 56.0),
            r("#4", numbered(4.0), 48.0),
            r("#5", numbered(5.0), 44.0),
            r("#6", numbered(6.0), 40.0),
            r("#8", numbered(8.0), 36.0),
            r("#10", numbered(10.0), 32.0),
            r("#12", numbered(12.0), 28.0),
            r("1/4", 1.0 / 4.0, 28.0),
            r("5/16", 5.0 / 16.0, 24.0),
            r("3/8", 3.0 / 8.0, 24.0),
            r("7/16", 7.0 / 16.0, 20.0),
            r("1/2", 1.0 / 2.0, 20.0),
            r("9/16", 9.0 / 16.0, 18.0),
            r("5/8", 5.0 / 8.0, 18.0),
            r("3/4", 3.0 / 4.0, 16.0),
            r("7/8", 7.0 / 8.0, 14.0),
            r("1", 1.0, 12.0),
            r("1-1/8", 9.0 / 8.0, 12.0),
            r("1-1/4", 5.0 / 4.0, 12.0),
            r("1-3/8", 11.0 / 8.0, 12.0),
            r("1-1/2", 3.0 / 2.0, 12.0),
        ],
        "bsw" => vec![
            r("1/8", 1.0 / 8.0, 40.0),
            r("3/16", 3.0 / 16.0, 24.0),
            r("1/4", 1.0 / 4.0, 20.0),
            r("5/16", 5.0 / 16.0, 18.0),
            r("3/8", 3.0 / 8.0, 16.0),
            r("7/16", 7.0 / 16.0, 14.0),
            r("1/2", 1.0 / 2.0, 12.0),
            r("9/16", 9.0 / 16.0, 12.0),
            r("5/8", 5.0 / 8.0, 11.0),
            r("11/16", 11.0 / 16.0, 11.0),
            r("3/4", 3.0 / 4.0, 10.0),
            r("7/8", 7.0 / 8.0, 9.0),
            r("1", 1.0, 8.0),
            r("1-1/8", 9.0 / 8.0, 7.0),
            r("1-1/4", 5.0 / 4.0, 7.0),
            r("1-1/2", 3.0 / 2.0, 6.0),
            r("1-3/4", 7.0 / 4.0, 5.0),
            r("2", 2.0, 4.5),
            r("2-1/4", 9.0 / 4.0, 4.0),
            r("2-1/2", 5.0 / 2.0, 4.0),
            r("2-3/4", 11.0 / 4.0, 3.5),
            r("3", 3.0, 3.5),
            r("3-1/4", 13.0 / 4.0, 3.25),
            r("3-1/2", 7.0 / 2.0, 3.25),
            r("3-3/4", 15.0 / 4.0, 3.0),
            r("4", 4.0, 3.0),
        ],
        "acme" => vec![
            r("1/4", 1.0 / 4.0, 16.0),
            r("5/16", 5.0 / 16.0, 14.0),
            r("3/8", 3.0 / 8.0, 12.0),
            r("7/16", 7.0 / 16.0, 12.0),
            r("1/2", 1.0 / 2.0, 10.0),
            r("5/8", 5.0 / 8.0, 8.0),
            r("3/4", 3.0 / 4.0, 6.0),
            r("7/8", 7.0 / 8.0, 6.0),
            r("1", 1.0, 5.0),
            r("1-1/8", 9.0 / 8.0, 5.0),
            r("1-1/4", 5.0 / 4.0, 5.0),
            r("1-3/8", 11.0 / 8.0, 4.0),
            r("1-1/2", 3.0 / 2.0, 4.0),
            r("1-3/4", 7.0 / 4.0, 4.0),
            r("2", 2.0, 4.0),
            r("2-1/4", 9.0 / 4.0, 3.0),
            r("2-1/2", 5.0 / 2.0, 3.0),
            r("2-3/4", 11.0 / 4.0, 3.0),
            r("3", 3.0, 2.0),
            r("3-1/2", 7.0 / 2.0, 2.0),
            r("4", 4.0, 2.0),
            r("4-1/2", 9.0 / 2.0, 2.0),
            r("5", 5.0, 2.0),
        ],
        _ => Vec::new(),
    }
}

/// `PIPE_G_THREADS`: (size, major diameter in mm, threads per inch).
const PIPE_G: [(&str, f64, f64); 22] = [
    ("1/16", 7.723, 28.0),
    ("1/8", 9.728, 28.0),
    ("1/4", 13.157, 19.0),
    ("3/8", 16.662, 19.0),
    ("1/2", 20.955, 14.0),
    ("5/8", 22.911, 14.0),
    ("3/4", 26.441, 14.0),
    ("7/8", 30.201, 14.0),
    ("1", 33.249, 11.0),
    ("1 1/8", 37.897, 11.0),
    ("1 1/4", 41.91, 11.0),
    ("1 1/2", 47.803, 11.0),
    ("1 3/4", 53.746, 11.0),
    ("2", 59.614, 11.0),
    ("2 1/4", 65.71, 11.0),
    ("2 1/2", 75.184, 11.0),
    ("2 3/4", 81.534, 11.0),
    ("3", 87.884, 11.0),
    ("3 1/2", 100.33, 11.0),
    ("4", 113.03, 11.0),
    ("5", 138.43, 11.0),
    ("6", 163.83, 11.0),
];
/// `PIPE_R_THREADS`: (size, gauge length from the small end in mm).
const PIPE_R: [(&str, f64); 15] = [
    ("1/16", 4.0),
    ("1/8", 4.0),
    ("1/4", 6.0),
    ("3/8", 6.4),
    ("1/2", 8.2),
    ("3/4", 9.5),
    ("1", 10.4),
    ("1 1/4", 12.7),
    ("1 1/2", 12.7),
    ("2", 15.9),
    ("2 1/2", 17.5),
    ("3", 20.6),
    ("4", 25.4),
    ("5", 28.6),
    ("6", 28.6),
];
/// `PIPE_NPT_THREADS`: (size, pipe outside diameter in inches, threads per inch, hand-tight engagement L1 in inches).
const PIPE_NPT: [(&str, f64, f64, f64); 16] = [
    ("1/16", 0.3125, 27.0, 0.16),
    ("1/8", 0.405, 27.0, 0.1615),
    ("1/4", 0.54, 18.0, 0.2278),
    ("3/8", 0.675, 18.0, 0.24),
    ("1/2", 0.84, 14.0, 0.32),
    ("3/4", 1.05, 14.0, 0.339),
    ("1", 1.315, 11.5, 0.4),
    ("1 1/4", 1.66, 11.5, 0.42),
    ("1 1/2", 1.9, 11.5, 0.42),
    ("2", 2.375, 11.5, 0.436),
    ("2 1/2", 2.875, 8.0, 0.682),
    ("3", 3.5, 8.0, 0.766),
    ("3 1/2", 4.0, 8.0, 0.821),
    ("4", 4.5, 8.0, 0.844),
    ("5", 5.563, 8.0, 0.937),
    ("6", 6.625, 8.0, 0.958),
];

/// `nptE0(D, tpi)`: NPT's pitch diameter at the pipe end, inches.
pub fn npt_e0(d: f64, tpi: f64) -> f64 {
    d - (0.05 * d + 1.1) / tpi
}
fn npt_name(size: &str, tpi: f64) -> String {
    format!("{size}-{} NPT", js::num_str(tpi))
}
fn g_row(size: &str) -> Option<&'static (&'static str, f64, f64)> {
    PIPE_G.iter().find(|r| r.0 == size)
}

/// `THREAD_TABLES[form]` for the inch families: (name, d mm, pitch mm).
pub fn inch_table(form: &str) -> Vec<(String, f64, f64)> {
    match form {
        "unc" | "unf" | "acme" => inch_rows(form)
            .into_iter()
            .map(|(size, inch, tpi)| (format!("{size}-{} {}", js::num_str(tpi), form.to_uppercase()), inch * 25.4, 25.4 / tpi))
            .collect(),
        "bsw" => inch_rows(form).into_iter().map(|(size, inch, tpi)| (format!("{size} BSW"), inch * 25.4, 25.4 / tpi)).collect(),
        "g" => PIPE_G.iter().map(|(s, d, tpi)| (format!("G {s}"), *d, 25.4 / tpi)).collect(),
        "r" | "rc" | "rp" => {
            let word = match form {
                "r" => "R",
                "rc" => "Rc",
                _ => "Rp",
            };
            let sizes: Vec<&str> = if form == "rp" { PIPE_R.iter().map(|r| r.0).collect() } else { PIPE_R.iter().map(|r| r.0).collect() };
            sizes.into_iter().filter_map(|s| g_row(s).map(|g| (format!("{word} {s}"), g.1, 25.4 / g.2))).collect()
        }
        "npt" => PIPE_NPT.iter().map(|(s, dd, tpi, _)| (npt_name(s, *tpi), (npt_e0(*dd, *tpi) + 0.8 / tpi) * 25.4, 25.4 / tpi)).collect(),
        _ => Vec::new(),
    }
}

/// `inchFormOf(size)`: an inch size's family; None for any other text.
pub fn inch_form_of(size: &str) -> Option<&'static str> {
    INCH_FORMS.iter().copied().find(|f| inch_table(f).iter().any(|r| r.0 == size))
}

/// `THREAD_TABLES[form][size]` for an inch family → (d, p).
pub fn inch_row(form: &str, size: &str) -> Option<(f64, f64)> {
    inch_table(form).into_iter().find(|r| r.0 == size).map(|r| (r.1, r.2))
}

/// `gaugeLength(form, size)`.
pub fn gauge_length(form: &str, size: &str) -> Option<f64> {
    if form == "npt" {
        return PIPE_NPT.iter().find(|r| npt_name(r.0, r.2) == size).map(|r| r.3 * 25.4);
    }
    if form != "r" && form != "rc" {
        return None;
    }
    let word = if form == "r" { "R" } else { "Rc" };
    PIPE_R.iter().find(|r| size == format!("{word} {}", r.0)).map(|r| r.1)
}

/// `startOffset(form, size, external)` (external None = `undefined`).
fn start_offset(form: &str, size: &str, external: Option<bool>) -> f64 {
    let Some(ext) = external else { return 0.0 };
    if !TAPER_FORMS.contains(&form) {
        return 0.0;
    }
    if form == "r" && ext {
        return -gauge_length(form, size).unwrap_or(f64::NAN) / 16.0;
    }
    if form == "npt" && !ext {
        return gauge_length(form, size).unwrap_or(f64::NAN) / 16.0;
    }
    0.0
}

/// `tableDims(form, d, p)` for the inch and pipe families.
pub fn table_dims(form: &str, d: f64, p: f64) -> Dims {
    if form == "npt" {
        return Dims { d, p, d1: d - 1.6 * p, d2: d - 0.8 * p, depth: 0.8 * p };
    }
    let pipe = ["g", "r", "rc", "rp"].contains(&form);
    let flat = form == "tr" || form == "acme";
    let whitworth = form == "bsw" || pipe;
    let depth = if flat {
        p / 2.0
    } else if pipe {
        js::round(WHITWORTH_DEPTH * p * 1000.0) / 1000.0
    } else if whitworth {
        WHITWORTH_DEPTH * p
    } else {
        5.0 * js::sqrt(3.0) / 16.0 * p
    };
    Dims {
        d,
        p,
        d1: d - 2.0 * depth,
        d2: if flat {
            d - p / 2.0
        } else if whitworth {
            d - depth
        } else {
            d - 0.649519 * p
        },
        depth,
    }
}

/// `threadDims(form, size, external)` for the inch and pipe families (a size not in the table: None).
pub fn thread_dims_inch(form: &str, size: &str, external: Option<bool>) -> Option<Dims> {
    let (d, p) = inch_row(form, size)?;
    Some(table_dims(form, d + start_offset(form, size, external), p))
}

/// `holeThread(size)`: a tapped hole's thread, metric or inch: `[nominal d, pitch, bore diameter]` in mm, or None.
pub fn hole_thread(size: &str) -> Option<[f64; 3]> {
    if let Some(r) = iso_coarse(size) {
        return Some(r);
    }
    let form = inch_form_of(size)?;
    if form == "r" {
        return None;
    }
    if TAPER_FORMS.contains(&form) {
        let g = thread_dims_inch(form, size, Some(false))?;
        return Some([g.d, g.p, g.d1 - gauge_length(form, size).unwrap_or(f64::NAN) / 16.0]);
    }
    let (d, p) = inch_row(form, size)?;
    if form == "rp" {
        let dims = thread_dims_inch(form, size, Some(false))?;
        return Some([d, p, js::fixed_num(dims.d1, 3)]);
    }
    Some([d, p, d - p])
}
