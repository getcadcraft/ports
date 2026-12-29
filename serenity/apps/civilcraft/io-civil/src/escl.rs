//! scanstart/escl.js (0.17.0): cc-scanstart's scanner client, the pure parts. eSCL (AirScan / Mopria) is the protocol nearly every
//! networked scanner speaks; plain text in, plain text out. The page never reaches the network itself: a host carries the
//! requests, so what lives here is reading a scanner's capabilities, choosing settings it can do, writing the `ScanSettings`
//! document and checking a job's `Location`. (`scan()` itself drives the host's `request` function and is the host's.)

use cc_civil::js::{self, slice16_range, str_to_number};
use regex::Regex;

const COLORS: [&str; 3] = ["BlackAndWhite1", "Grayscale8", "RGB24"];
const SOURCES: [&str; 2] = ["Platen", "Feeder"];
const FORMATS: [&str; 4] = ["image/jpeg", "application/pdf", "image/png", "image/tiff"];

/// `EsclError(key, detail)`: busy, refused, nojob, nopage, cancelled, network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EsclError {
    pub key: &'static str,
    pub detail: String,
}
impl std::fmt::Display for EsclError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.detail.is_empty() { write!(f, "{}", self.key) } else { write!(f, "{}: {}", self.key, self.detail) }
    }
}

fn tag_re(tag: &str) -> Option<Regex> {
    Regex::new(&format!("<(?:[A-Za-z0-9]+:)?{tag}>([^<]*)</(?:[A-Za-z0-9]+:)?{tag}>")).ok()
}
/// `all(xml, tag)`: the trimmed text of every `<tag>text</tag>` (a namespace prefix allowed).
fn all(xml: &str, tag: &str) -> Vec<String> {
    match tag_re(tag) {
        Some(re) => re.captures_iter(xml).filter_map(|c| c.get(1)).map(|m| js::trim(m.as_str()).to_string()).collect(),
        None => vec![],
    }
}
fn one(xml: &str, tag: &str) -> String {
    all(xml, tag).into_iter().next().unwrap_or_default()
}
/// `block(xml, tag)`: what is inside the first `<tag>...</tag>` ("" when there is none).
fn block(xml: &str, tag: &str) -> String {
    let re = Regex::new(&format!("<(?:[A-Za-z0-9]+:)?{tag}>([\\s\\S]*?)</(?:[A-Za-z0-9]+:)?{tag}>")).ok();
    re.and_then(|re| re.captures(xml).and_then(|c| c.get(1).map(|m| m.as_str().to_string()))).unwrap_or_default()
}
fn uniq(v: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in v {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

/// What a scanner says it can do. `max_w` / `max_h` are in 1/300 in.
#[derive(Clone, Debug, PartialEq)]
pub struct Caps {
    pub model: String,
    pub sources: Vec<String>,
    pub resolutions: Vec<f64>,
    pub colors: Vec<String>,
    pub formats: Vec<String>,
    pub max_w: f64,
    pub max_h: f64,
}

/// `parseCapabilities(xml)`.
pub fn parse_capabilities(xml: Option<&str>) -> Caps {
    let s = slice16_range(xml.unwrap_or(""), 0, Some(2_000_000));
    let mut sources = Vec::new();
    let platen = block(&s, "Platen");
    let adf = block(&s, "Adf");
    if !platen.is_empty() {
        sources.push("Platen".to_string());
    }
    if !adf.is_empty() {
        sources.push("Feeder".to_string());
    }
    let inputs = if !platen.is_empty() {
        platen
    } else if !adf.is_empty() {
        adf
    } else {
        s.clone()
    };
    let mut nums: Vec<f64> = Vec::new();
    for t in all(&inputs, "XResolution") {
        let n = str_to_number(&t);
        if n.is_finite() && n > 0.0 && !nums.contains(&n) {
            nums.push(n);
        }
    }
    nums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let colors: Vec<String> = uniq(all(&inputs, "ColorMode")).into_iter().filter(|c| COLORS.contains(&c.as_str())).collect();
    let fmt_ok = Regex::new("(?i)^[a-z]+/[a-z0-9.+-]+$").ok();
    let mut cand = all(&inputs, "DocumentFormatExt");
    cand.extend(all(&inputs, "DocumentFormat"));
    let formats: Vec<String> = uniq(cand).into_iter().filter(|f| fmt_ok.as_ref().is_some_and(|r| r.is_match(f))).collect();
    let num_or = |tag: &str, d: f64| {
        let n = str_to_number(&one(&inputs, tag));
        if n.is_nan() || n == 0.0 { d } else { n }
    };
    Caps {
        model: slice16_range(&one(&s, "MakeAndModel"), 0, Some(120)),
        sources,
        resolutions: nums,
        colors,
        formats,
        max_w: num_or("MaxWidth", 2550.0),
        max_h: num_or("MaxHeight", 3508.0),
    }
}

/// What a person asks of a scan (every part optional).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    pub source: Option<String>,
    pub color: Option<String>,
    pub dpi: Option<f64>,
    pub format: Option<String>,
}
/// The settings of one scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub source: String,
    pub color: String,
    pub dpi: f64,
    pub format: String,
    pub w: f64,
    pub h: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { source: "Platen".into(), color: "Grayscale8".into(), dpi: 300.0, format: "image/jpeg".into(), w: 2550.0, h: 3508.0 }
    }
}

/// `pickSettings(caps, want)`: the settings this scanner can do nearest to `want`.
pub fn pick_settings(caps: &Caps, want: &Want) -> Settings {
    let has = |v: &[String], x: &str| v.iter().any(|s| s == x);
    let source = match &want.source {
        Some(s) if SOURCES.contains(&s.as_str()) && has(&caps.sources, s) => s.clone(),
        _ => caps.sources.first().cloned().unwrap_or_else(|| "Platen".into()),
    };
    let color = match &want.color {
        Some(c) if COLORS.contains(&c.as_str()) && has(&caps.colors, c) => c.clone(),
        _ => ["Grayscale8", "RGB24", "BlackAndWhite1"].iter().find(|c| has(&caps.colors, c)).map_or("Grayscale8", |c| *c).to_string(),
    };
    let target = match want.dpi {
        Some(d) if !d.is_nan() && d != 0.0 => d,
        _ => 300.0,
    };
    let rs: Vec<f64> = if caps.resolutions.is_empty() { vec![300.0] } else { caps.resolutions.clone() };
    let mut dpi = rs.first().copied().unwrap_or(300.0);
    for r in &rs {
        if (r - target).abs() < (dpi - target).abs() {
            dpi = *r;
        }
    }
    let format = match &want.format {
        Some(f) if FORMATS.contains(&f.as_str()) && has(&caps.formats, f) => f.clone(),
        _ if has(&caps.formats, "image/jpeg") => "image/jpeg".to_string(),
        _ => caps.formats.iter().find(|f| FORMATS.contains(&f.as_str())).cloned().unwrap_or_else(|| "image/jpeg".into()),
    };
    Settings { source, color, dpi, format, w: caps.max_w, h: caps.max_h }
}

/// `settingsXml({ source, color, dpi, format, w, h })`: the `ScanSettings` document (values from fixed lists only); `refused`
/// for a source, colour or format that is not on the lists.
pub fn settings_xml(s: &Settings) -> Result<String, EsclError> {
    if !SOURCES.contains(&s.source.as_str()) || !COLORS.contains(&s.color.as_str()) || !FORMATS.contains(&s.format.as_str()) {
        return Err(EsclError { key: "refused", detail: "settings".into() });
    }
    let n = |v: f64, lo: f64, hi: f64| {
        let v = if v.is_nan() || v == 0.0 { lo } else { v };
        js::max(lo, js::min(hi, js::round(v)))
    };
    let (w, h, dpi) = (n(s.w, 1.0, 30000.0), n(s.h, 1.0, 60000.0), n(s.dpi, 50.0, 2400.0));
    let f = js::num_to_string;
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<scan:ScanSettings xmlns:scan=\"http://schemas.hp.com/imaging/escl/2011/05/03\" xmlns:pwg=\"http://www.pwg.org/schemas/2010/12/sm\">\n\
\x20\x20<pwg:Version>2.0</pwg:Version>\n\
\x20\x20<pwg:ScanRegions><pwg:ScanRegion><pwg:ContentRegionUnits>escl:ThreeHundredthsOfInches</pwg:ContentRegionUnits><pwg:XOffset>0</pwg:XOffset><pwg:YOffset>0</pwg:YOffset><pwg:Width>{}</pwg:Width><pwg:Height>{}</pwg:Height></pwg:ScanRegion></pwg:ScanRegions>\n\
\x20\x20<pwg:InputSource>{}</pwg:InputSource>\n\
\x20\x20<scan:ColorMode>{}</scan:ColorMode>\n\
\x20\x20<scan:XResolution>{}</scan:XResolution><scan:YResolution>{}</scan:YResolution>\n\
\x20\x20<pwg:DocumentFormat>{}</pwg:DocumentFormat><scan:DocumentFormatExt>{}</scan:DocumentFormatExt>\n\
</scan:ScanSettings>\n",
        f(w),
        f(h),
        s.source,
        s.color,
        f(dpi),
        f(dpi),
        s.format,
        s.format
    ))
}

/// `jobPath(location, rs)`: a Location header (absolute or not) as its path, only when it stays under the eSCL root.
pub fn job_path(location: Option<&str>, rs: &str) -> Option<String> {
    let mut p = js::trim(location.unwrap_or("")).to_string();
    let lower = p.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        p = url::Url::parse(&p).ok()?.path().to_string();
    }
    let p = format!("/{}", p.trim_start_matches('/').trim_end_matches('/'));
    let root = format!("/{rs}/ScanJobs/");
    let chars_ok = Regex::new("^[A-Za-z0-9/_.-]+$").ok()?;
    (p.starts_with(&root) && !p.contains("..") && chars_ok.is_match(&p)).then_some(p)
}
