//! thread-class.js (0.16 MW.1135): the limits of an ISO metric thread's tolerance class, worked out from the tolerance system's
//! own formulas (DOM-free), so a modeled thread can be made at the middle of its class instead of at the basic profile.
//!
//! Units: `p` and `d` in mm in, limits in mm out; the formulas themselves are in micrometers. A class is the pitch-diameter
//! grade and letter, then the crest grade and letter when it differs (`4g6g`; `6g` means both).

const UM: f64 = 1e-3;
const TAN30: f64 = 0.577_350_269_189_625_7;
/// The shaft classes the Thread panel offers (the first is the usual).
pub const SHAFT_CLASSES: [&str; 5] = ["6g", "6h", "4h", "6e", "8g"];
/// The bore classes the Thread panel offers.
pub const BORE_CLASSES: [&str; 4] = ["6H", "5H", "7H", "6G"];
const CREST_EXT: [u8; 3] = [4, 6, 8];
const CREST_INT: [u8; 5] = [4, 5, 6, 7, 8];

/// `classList()`: the classes written in words for a message.
pub fn class_list() -> String {
    format!("{} · {} (4g6g, 5H6H …)", SHAFT_CLASSES.join(", "), BORE_CLASSES.join(", "))
}

/// What [`parse_class`] reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    /// A shaft (lower-case letter) rather than a bore.
    pub external: bool,
    /// The pitch-diameter grade.
    pub pitch_grade: u8,
    /// The crest grade (the pitch grade when the text names one).
    pub crest_grade: u8,
    /// The deviation letter.
    pub letter: char,
    /// The class as written in full (`4g6g`, or `6g`).
    pub text: String,
}

/// The grade factor of grades 3 to 9 (`GRADE`).
fn grade(g: u8) -> Option<f64> {
    match g {
        3 => Some(0.5),
        4 => Some(0.63),
        5 => Some(0.8),
        6 => Some(1.0),
        7 => Some(1.25),
        8 => Some(1.6),
        9 => Some(2.0),
        _ => None,
    }
}
/// `ES[letter](p)` in micrometers: `None` for a letter the shaft table lacks.
fn es_um(letter: char, p: f64) -> Option<f64> {
    match letter {
        'h' => Some(0.0),
        'g' => Some(-(15.0 + 11.0 * p)),
        'f' => Some(-(30.0 + 11.0 * p)),
        'e' => Some(-(50.0 + 11.0 * p)),
        _ => None,
    }
}
/// `EI[letter](p)` in micrometers.
fn ei_um(letter: char, p: f64) -> Option<f64> {
    match letter {
        'H' => Some(0.0),
        'G' => Some(15.0 + 11.0 * p),
        _ => None,
    }
}

/// `parseClass(text)`: `"6g"`, `"4g6g"`, `"6H"` to the class, or `None` (not a class this table knows).
pub fn parse_class(text: &str) -> Option<Class> {
    let s: Vec<char> = text.trim().chars().collect();
    let digit = |c: char| c.is_ascii_digit() && c != '0' && c != '1' && c != '2';
    let (pg_c, l1, rest) = match s.as_slice() {
        [a, b, rest @ ..] if digit(*a) && b.is_ascii_alphabetic() => (*a, *b, rest),
        _ => return None,
    };
    let (cg_c, l2, two) = match rest {
        [] => (pg_c, l1, false),
        [c, l] if digit(*c) && l.is_ascii_alphabetic() => (*c, *l, true),
        _ => return None,
    };
    let pg = u8::try_from(pg_c.to_digit(10)?).ok()?;
    let cg = u8::try_from(cg_c.to_digit(10)?).ok()?;
    let external = es_um(l1, 0.0).is_some();
    let internal = ei_um(l1, 0.0).is_some();
    if !external && !internal {
        return None;
    }
    if l2 != l1 {
        return None;
    }
    let ok = if external {
        grade(pg).is_some() && CREST_EXT.contains(&cg)
    } else {
        (4..=8).contains(&pg) && CREST_INT.contains(&cg)
    };
    if !ok {
        return None;
    }
    let text = if two { format!("{pg}{l1}{cg}{l2}") } else { format!("{pg}{l1}") };
    Some(Class { external, pitch_grade: pg, crest_grade: cg, letter: l1, text })
}

/// `classFor(cls, external)`: the class a thread of the other kind takes (g to G, h to H, e and f to G, and back).
pub fn class_for(cls: &str, external: bool) -> Option<String> {
    let c = parse_class(cls)?;
    if c.external == external {
        return Some(c.text);
    }
    let letter = if external {
        c.letter.to_ascii_lowercase()
    } else if c.letter == 'h' {
        'H'
    } else {
        'G'
    };
    let (pg, cg) = (c.pitch_grade, c.crest_grade);
    Some(if cg == pg { format!("{pg}{letter}") } else { format!("{pg}{letter}{cg}{letter}") })
}

fn td(p: f64, g: u8) -> f64 {
    (180.0 * p.powf(2.0 / 3.0) - 3.15 / p.sqrt()) * grade(g).unwrap_or(f64::NAN) * UM
}
fn td2(p: f64, d: f64, g: u8) -> f64 {
    90.0 * p.powf(0.4) * d.powf(0.1) * grade(g).unwrap_or(f64::NAN) * UM
}
fn td1(p: f64, g: u8) -> f64 {
    (if p <= 0.8 { 433.0 * p - 190.0 * p.powf(1.22) } else { 230.0 * p.powf(0.7) }) * grade(g).unwrap_or(f64::NAN) * UM
}

/// The middles of the limits of a class (`mid`); `None` where a side has no such diameter.
#[derive(Debug, Clone, PartialEq)]
pub struct Mid {
    /// Major diameter middle (shaft).
    pub major: Option<f64>,
    /// Pitch diameter middle.
    pub pitch: f64,
    /// Minor diameter middle (bore).
    pub minor: Option<f64>,
}

/// What [`class_limits`] answers: each limit pair is `[max, min]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    /// The class as written in full.
    pub cls: String,
    /// A shaft.
    pub external: bool,
    /// The fundamental deviation (mm; es of a shaft, EI of a bore).
    pub dev: f64,
    /// The major diameter limits (shaft).
    pub major: Option<[f64; 2]>,
    /// The pitch diameter limits.
    pub pitch: [f64; 2],
    /// The minor diameter limits (bore).
    pub minor: Option<[f64; 2]>,
    /// The middle of each.
    pub mid: Mid,
}

fn mid2(a: [f64; 2]) -> f64 {
    (a[0] + a[1]) / 2.0
}

/// `classLimits(d, p, cls, external)`: the limits of class `cls` for a thread of major diameter `d` and pitch `p` (mm); `None` when the
/// class is not known for that side or `d` / `p` is not positive.
pub fn class_limits(d: f64, p: f64, cls: &str, external: bool) -> Option<Limits> {
    let c = parse_class(cls)?;
    if c.external != external || !(d > 0.0) || !(p > 0.0) {
        return None;
    }
    let d2 = d - 0.649519 * p;
    let d1 = d - 1.082532 * p;
    if external {
        let es = es_um(c.letter, p)? * UM;
        let major = [d + es, d + es - td(p, c.crest_grade)];
        let pitch = [d2 + es, d2 + es - td2(p, d, c.pitch_grade)];
        let mid = Mid { major: Some(mid2(major)), pitch: mid2(pitch), minor: None };
        return Some(Limits { cls: c.text, external, dev: es, major: Some(major), pitch, minor: None, mid });
    }
    let ei = ei_um(c.letter, p)? * UM;
    let pitch = [d2 + ei + 1.32 * td2(p, d, c.pitch_grade), d2 + ei];
    let minor = [d1 + ei + td1(p, c.crest_grade), d1 + ei];
    let mid = Mid { major: None, pitch: mid2(pitch), minor: Some(mid2(minor)) };
    Some(Limits { cls: c.text, external, dev: ei, major: None, pitch, minor: Some(minor), mid })
}

fn wrap(u: f64, p: f64) -> f64 {
    ((u % p) + p) % p
}

/// `classCorners(d, p, lim, shift)`: the ISO profile over one pitch made at the middle of its class, `[[u, r], ...]` with `u` in `[0, p]`,
/// crest first; `shift` is the print gap (a radial move of everything). `None` when a flat would vanish.
pub fn class_corners(d: f64, p: f64, lim: &Limits, shift: f64) -> Option<Vec<[f64; 2]>> {
    let d2 = d - 0.649519 * p;
    let r0 = d / 2.0;
    let rr0 = (d - 1.082532 * p) / 2.0;
    let mv = (lim.mid.pitch - d2) / 2.0;
    let rp = lim.mid.pitch / 2.0;
    let rc = if lim.external { lim.mid.major? / 2.0 } else { r0 + mv };
    let rr = if lim.external { rr0 + mv } else { lim.mid.minor? / 2.0 };
    let wc = p / 2.0 - 2.0 * (rc - rp) * TAN30;
    let wr = p / 2.0 - 2.0 * (rp - rr) * TAN30;
    let f = (rc - rr) * TAN30;
    if !(wc > 1e-6 * p && wr > 1e-6 * p) {
        return None;
    }
    let u1 = p / 16.0 - wc / 2.0;
    let base = [[0.0, rc], [wc, rc], [wc + f, rr], [wc + f + wr, rr], [p, rc]];
    let at = |u: f64| -> f64 {
        let w = wrap(u - u1, p);
        for k in 1..base.len() {
            let (Some(&[a, ra]), Some(&[b, rb])) = (base.get(k - 1), base.get(k)) else { continue };
            if w <= b + 1e-15 {
                return if b - a < 1e-15 { rb } else { ra + (rb - ra) * (w - a) / (b - a) };
            }
        }
        rc
    };
    let mut us: Vec<f64> = vec![0.0];
    for q in base.iter().take(4) {
        let w = wrap(q[0] + u1, p);
        if w > 1e-12 * p && p - w > 1e-12 * p && !us.contains(&w) {
            us.push(w);
        }
    }
    us.sort_by(f64::total_cmp);
    us.push(p);
    Some(us.into_iter().map(|u| [u, at(u) + shift]).collect())
}
