//! shapes/sections.js (0.17.0) for PartCraft's Structural member: the section table (AISC, EN and UK rows, copied as written in
//! `weld_section_rows.rs`) turned into records in millimetres, `find_section` (with the UK spellings), `family_rows`, `FAMILIES`,
//! `outline`, `exact_area`, `bbox`, `shoelace`, `loop_length`, `display_name`. Same floating-point order as the JS.

use crate::js::{cos, hypot2, max, min, sin};
use crate::weld_section_rows as R;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::OnceLock;

pub const STEEL_DENSITY: f64 = 7850.0;
pub const IN: f64 = 25.4;
pub const LBFT: f64 = 1.48816394;

/// A section loop: points [u, v].
pub type Loop = Vec<[f64; 2]>;

/// A section record: the JS object's fields (absent = `None`).
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub name: String,
    pub family: String,
    pub kind: String,
    pub source: String,
    pub d: Option<f64>,
    pub bf: Option<f64>,
    pub tw: Option<f64>,
    pub tf: Option<f64>,
    pub r: Option<f64>,
    pub b: Option<f64>,
    pub t: Option<f64>,
    pub h: Option<f64>,
    pub ro: Option<f64>,
    pub ri: Option<f64>,
    /// `D` (round sections)
    pub dd: Option<f64>,
    pub t_nom: Option<f64>,
    pub area_pub: Option<f64>,
    pub mass_pub: Option<f64>,
    /// `pub`: the row as published (units + values in the table's order).
    pub pub_units: Option<&'static str>,
    pub pub_vals: Vec<(&'static str, f64)>,
}

fn g(v: Option<f64>) -> f64 {
    v.unwrap_or(f64::NAN)
}

impl Shape {
    pub fn d(&self) -> f64 {
        g(self.d)
    }
    pub fn bf(&self) -> f64 {
        g(self.bf)
    }
    pub fn tw(&self) -> f64 {
        g(self.tw)
    }
    pub fn tf(&self) -> f64 {
        g(self.tf)
    }
    pub fn r(&self) -> f64 {
        g(self.r)
    }
    pub fn b(&self) -> f64 {
        g(self.b)
    }
    pub fn t(&self) -> f64 {
        g(self.t)
    }
    pub fn ro(&self) -> f64 {
        g(self.ro)
    }
    pub fn ri(&self) -> f64 {
        g(self.ri)
    }
    pub fn big_d(&self) -> f64 {
        g(self.dd)
    }
}

/// A family of the picker: id, the table it comes from and the kind of outline.
#[derive(Clone, Copy, Debug)]
pub struct Family {
    pub id: &'static str,
    pub source: &'static str,
    pub kind: &'static str,
}
pub const FAMILIES: [Family; 21] = [
    Family { id: "W", source: "aisc", kind: "I" },
    Family { id: "S", source: "aisc", kind: "I" },
    Family { id: "C", source: "aisc", kind: "C" },
    Family { id: "L", source: "aisc", kind: "L" },
    Family { id: "HSS", source: "aisc", kind: "RHS" },
    Family { id: "Pipe", source: "aisc", kind: "CHS" },
    Family { id: "IPE", source: "en", kind: "I" },
    Family { id: "HEA", source: "en", kind: "I" },
    Family { id: "HEB", source: "en", kind: "I" },
    Family { id: "UPN", source: "en", kind: "C" },
    Family { id: "UB", source: "uk", kind: "I" },
    Family { id: "UC", source: "uk", kind: "I" },
    Family { id: "PFC", source: "uk", kind: "C" },
    Family { id: "EA", source: "uk", kind: "L" },
    Family { id: "UEA", source: "uk", kind: "L" },
    Family { id: "SHS", source: "uk", kind: "RHS" },
    Family { id: "RHS", source: "uk", kind: "RHS" },
    Family { id: "CHS", source: "uk", kind: "CHS" },
    Family { id: "CFSHS", source: "uk", kind: "RHS" },
    Family { id: "CFRHS", source: "uk", kind: "RHS" },
    Family { id: "CFCHS", source: "uk", kind: "CHS" },
];

/// `displayName(n)`: an X between a digit (or / .) and a digit prints lowercase.
pub fn display_name(n: &str) -> String {
    let cs: Vec<char> = n.chars().collect();
    let mut out = String::with_capacity(n.len());
    for (i, &c) in cs.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|j| cs.get(j)).copied();
        let next = cs.get(i.saturating_add(1)).copied();
        if c == 'X' && prev.is_some_and(|p| p.is_ascii_digit() || p == '/' || p == '.') && next.is_some_and(|x| x.is_ascii_digit()) {
            out.push('x');
        } else {
            out.push(c);
        }
    }
    out
}

fn rec(name: String, family: &str, kind: &str, source: &str) -> Shape {
    Shape { name, family: family.into(), kind: kind.into(), source: source.into(), ..Shape::default() }
}

fn at(row: &[f64], i: usize) -> f64 {
    row.get(i).copied().unwrap_or(f64::NAN)
}

fn mm_pub(p: &mut Shape, keys: &[&'static str], row: &[f64]) {
    p.pub_units = Some("mm");
    p.pub_vals = keys.iter().enumerate().map(|(i, k)| (*k, at(row, i))).collect();
}

fn build() -> Vec<Shape> {
    let mut out = Vec::with_capacity(2500);
    for (n, row) in R::AISC_W.iter().rev() {
        let (d, bf, tw, tf, k, a, w) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4), at(row, 5), at(row, 6));
        let mut p = rec(display_name(n), "W", "I", "aisc");
        (p.d, p.bf, p.tw, p.tf, p.r) = (Some(d * IN), Some(bf * IN), Some(tw * IN), Some(tf * IN), Some((k - tf) * IN));
        (p.area_pub, p.mass_pub) = (Some(a * IN * IN), Some(w * LBFT));
        p.pub_units = Some("in");
        p.pub_vals = vec![("d", d), ("bf", bf), ("tw", tw), ("tf", tf), ("kdes", k), ("A", a), ("W", w)];
        out.push(p);
    }
    for (n, row) in R::AISC_C.iter().rev() {
        let (d, bf, tw, tf, a, w) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4), at(row, 5));
        let mut p = rec(display_name(n), "C", "C", "aisc");
        (p.d, p.bf, p.tw, p.tf, p.r) = (Some(d * IN), Some(bf * IN), Some(tw * IN), Some(tf * IN), Some(0.0));
        (p.area_pub, p.mass_pub) = (Some(a * IN * IN), Some(w * LBFT));
        p.pub_units = Some("in");
        p.pub_vals = vec![("d", d), ("bf", bf), ("tw", tw), ("tf", tf), ("A", a), ("W", w)];
        out.push(p);
    }
    for (n, row) in R::AISC_L.iter().rev() {
        let (b, t, a, w) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3));
        let mut p = rec(display_name(n), "L", "L", "aisc");
        (p.b, p.t) = (Some(b * IN), Some(t * IN));
        (p.area_pub, p.mass_pub) = (Some(a * IN * IN), Some(w * LBFT));
        p.pub_units = Some("in");
        p.pub_vals = vec![("b", b), ("t", t), ("A", a), ("W", w)];
        out.push(p);
    }
    for (n, row) in R::AISC_RHS.iter().rev() {
        let (hh, bb, tn, t, a, w) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4), at(row, 5));
        let mut p = rec(display_name(n), "HSS", "RHS", "aisc");
        (p.h, p.b, p.t, p.t_nom, p.ro, p.ri) =
            (Some(hh * IN), Some(bb * IN), Some(t * IN), Some(tn * IN), Some(2.0 * t * IN), Some(t * IN));
        (p.area_pub, p.mass_pub) = (Some(a * IN * IN), Some(w * LBFT));
        p.pub_units = Some("in");
        p.pub_vals = vec![("H", hh), ("B", bb), ("tNom", tn), ("t", t), ("A", a), ("W", w)];
        out.push(p);
    }
    for (n, row) in R::AISC_CHS.iter().rev() {
        let (dd, tn, t, a, w) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4));
        let mut p = rec(display_name(n), "HSS", "CHS", "aisc");
        (p.dd, p.t, p.t_nom) = (Some(dd * IN), Some(t * IN), Some(tn * IN));
        (p.area_pub, p.mass_pub) = (Some(a * IN * IN), Some(w * LBFT));
        p.pub_units = Some("in");
        p.pub_vals = vec![("D", dd), ("tNom", tn), ("t", t), ("A", a), ("W", w)];
        out.push(p);
    }
    for (n, row) in R::EN_I {
        let (h, b, tw, tf, r, a, gg) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4), at(row, 5), at(row, 6));
        let fam: String = n.chars().take(3).collect();
        let mut p = rec((*n).to_string(), &fam, "I", "en");
        (p.d, p.bf, p.tw, p.tf, p.r) = (Some(h), Some(b), Some(tw), Some(tf), Some(r));
        (p.area_pub, p.mass_pub) = (Some(a * 100.0), Some(gg));
        mm_pub(&mut p, &["h", "b", "tw", "tf", "r", "A", "G"], row);
        out.push(p);
    }
    for (n, row) in R::AISC_S.iter().rev() {
        let (d, bf, tw, tf, k, a, w) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4), at(row, 5), at(row, 6));
        let mut p = rec(display_name(n), "S", "I", "aisc");
        (p.d, p.bf, p.tw, p.tf, p.r) = (Some(d * IN), Some(bf * IN), Some(tw * IN), Some(tf * IN), Some(0.0));
        (p.area_pub, p.mass_pub) = (Some(a * IN * IN), Some(w * LBFT));
        p.pub_units = Some("in");
        p.pub_vals = vec![("d", d), ("bf", bf), ("tw", tw), ("tf", tf), ("kdes", k), ("A", a), ("W", w)];
        out.push(p);
    }
    for (n, row) in R::AISC_L2.iter().rev() {
        let (long, short, t, a, w) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4));
        let mut p = rec(display_name(n), "L", "L", "aisc");
        (p.b, p.h, p.t) = (Some(short * IN), Some(long * IN), Some(t * IN));
        (p.area_pub, p.mass_pub) = (Some(a * IN * IN), Some(w * LBFT));
        p.pub_units = Some("in");
        p.pub_vals = vec![("long", long), ("short", short), ("t", t), ("A", a), ("W", w)];
        out.push(p);
    }
    // by OD, then wall (a stable sort, as V8's): `x[1] - y[1] || x[2] - y[2]`
    let mut pipes: Vec<&(&str, &[f64])> = R::AISC_PIPE.iter().collect();
    pipes.sort_by(|x, y| {
        let c = at(x.1, 0) - at(y.1, 0);
        let c = if c == 0.0 || c.is_nan() { at(x.1, 1) - at(y.1, 1) } else { c };
        if c < 0.0 {
            std::cmp::Ordering::Less
        } else if c > 0.0 {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    for (n, row) in pipes {
        let (dd, tn, t, a, w) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4));
        let mut p = rec((*n).to_string(), "Pipe", "CHS", "aisc");
        (p.dd, p.t, p.t_nom) = (Some(dd * IN), Some(t * IN), Some(tn * IN));
        (p.area_pub, p.mass_pub) = (Some(a * IN * IN), Some(w * LBFT));
        p.pub_units = Some("in");
        p.pub_vals = vec![("D", dd), ("tNom", tn), ("t", t), ("A", a), ("W", w)];
        out.push(p);
    }
    for (n, row) in R::EN_UPN {
        let (h, b, tw, tf, a, gg) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 6), at(row, 7));
        let mut p = rec((*n).to_string(), "UPN", "C", "en");
        (p.d, p.bf, p.tw, p.tf, p.r) = (Some(h), Some(b), Some(tw), Some(tf), Some(0.0));
        (p.area_pub, p.mass_pub) = (Some(a * 100.0), Some(gg));
        mm_pub(&mut p, &["h", "b", "tw", "tf", "r1", "r2", "A", "G"], row);
        out.push(p);
    }
    // the UK tables (the Blue Book lists the rolled shapes largest first)
    for (fam, table) in [("UB", R::UK_UB), ("UC", R::UK_UC)] {
        for (n, row) in table.iter().rev() {
            let (h, b, tw, tf, r, a, gg) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4), at(row, 5), at(row, 6));
            let mut p = rec((*n).to_string(), fam, "I", "uk");
            (p.d, p.bf, p.tw, p.tf, p.r) = (Some(h), Some(b), Some(tw), Some(tf), Some(r));
            (p.area_pub, p.mass_pub) = (Some(a * 100.0), Some(gg));
            mm_pub(&mut p, &["h", "b", "tw", "tf", "r", "A", "G"], row);
            out.push(p);
        }
    }
    for (n, row) in R::UK_PFC.iter().rev() {
        let (h, b, tw, tf, a, gg) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 5), at(row, 6));
        let mut p = rec((*n).to_string(), "PFC", "C", "uk");
        (p.d, p.bf, p.tw, p.tf, p.r) = (Some(h), Some(b), Some(tw), Some(tf), Some(0.0));
        (p.area_pub, p.mass_pub) = (Some(a * 100.0), Some(gg));
        mm_pub(&mut p, &["h", "b", "tw", "tf", "r", "A", "G"], row);
        out.push(p);
    }
    for (n, row) in R::UK_EA.iter().rev() {
        let (b, t, a, gg) = (at(row, 1), at(row, 2), at(row, 5), at(row, 6));
        let mut p = rec((*n).to_string(), "EA", "L", "uk");
        (p.b, p.t) = (Some(b), Some(t));
        (p.area_pub, p.mass_pub) = (Some(a * 100.0), Some(gg));
        mm_pub(&mut p, &["h", "b", "t", "r1", "r2", "A", "G"], row);
        out.push(p);
    }
    for (n, row) in R::UK_UEA.iter().rev() {
        let (h, b, t, a, gg) = (at(row, 0), at(row, 1), at(row, 2), at(row, 5), at(row, 6));
        let mut p = rec((*n).to_string(), "UEA", "L", "uk");
        (p.b, p.h, p.t) = (Some(b), Some(h), Some(t));
        (p.area_pub, p.mass_pub) = (Some(a * 100.0), Some(gg));
        mm_pub(&mut p, &["h", "b", "t", "r1", "r2", "A", "G"], row);
        out.push(p);
    }
    for (fam, table, cold) in
        [("SHS", R::UK_SHS, false), ("RHS", R::UK_RHS, false), ("CFSHS", R::UK_CFSHS, true), ("CFRHS", R::UK_CFRHS, true)]
    {
        for (n, row) in table {
            let (h, b, t, a, gg) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3), at(row, 4));
            let (ro, ri) = if !cold {
                (1.5 * t, t)
            } else if t <= 6.0 {
                (2.0 * t, t)
            } else if t <= 10.0 {
                (2.5 * t, 1.5 * t)
            } else {
                (3.0 * t, 2.0 * t)
            };
            let mut p = rec((*n).to_string(), fam, "RHS", "uk");
            (p.h, p.b, p.t, p.t_nom, p.ro, p.ri) = (Some(h), Some(b), Some(t), Some(t), Some(ro), Some(ri));
            (p.area_pub, p.mass_pub) = (Some(a * 100.0), Some(gg));
            mm_pub(&mut p, &["h", "b", "t", "A", "G"], row);
            out.push(p);
        }
    }
    for (fam, table) in [("CHS", R::UK_CHS), ("CFCHS", R::UK_CFCHS)] {
        for (n, row) in table {
            let (dd, t, a, gg) = (at(row, 0), at(row, 1), at(row, 2), at(row, 3));
            let mut p = rec((*n).to_string(), fam, "CHS", "uk");
            (p.dd, p.t, p.t_nom) = (Some(dd), Some(t), Some(t));
            (p.area_pub, p.mass_pub) = (Some(a * 100.0), Some(gg));
            mm_pub(&mut p, &["D", "t", "A", "G"], row);
            out.push(p);
        }
    }
    out
}

struct Table {
    rows: Vec<Shape>,
    by_name: HashMap<String, usize>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let rows = build();
        // `new Map(rows.map(...))`: a later row with the same key replaces the earlier one
        let by_name = rows.iter().enumerate().map(|(i, p)| (p.name.to_uppercase(), i)).collect();
        Table { rows, by_name }
    })
}

/// `sectionRows()`: every section, in the table's order (built once).
pub fn section_rows() -> &'static [Shape] {
    &table().rows
}

/// `familyRows(id)`: the sections of one family, in table order.
pub fn family_rows(id: &str) -> Vec<&'static Shape> {
    section_rows().iter().filter(|p| p.family == id).collect()
}

fn by_name(k: &str) -> Option<&'static Shape> {
    let t = table();
    t.by_name.get(k).and_then(|&i| t.rows.get(i))
}

const UK_SUFFIX: [&str; 11] = ["UB", "UC", "PFC", "UEA", "EA", "CFSHS", "CFRHS", "CFCHS", "SHS", "RHS", "CHS"];

fn all_in(s: &str, f: impl Fn(char) -> bool) -> bool {
    s.chars().all(f)
}

/// The UK ways of writing a size: "305x165x40 UB", "L100x100x10", "SHS100x5", "HFRHS200x100x8", with or without ".0" on the wall.
fn uk_alias(raw: &str) -> Option<&'static Shape> {
    let mut k: String = raw.chars().filter(|&c| !crate::js::is_ws(c)).map(|c| if c == '\u{d7}' || c == '*' { 'X' } else { c }).collect();
    // tail: /^(\d[\dX.]*)(UB|UC|PFC|UEA|EA|CFSHS|CFRHS|CFCHS|SHS|RHS|CHS)$/ -> suffix + digits
    for suf in UK_SUFFIX {
        if let Some(pre) = k.strip_suffix(suf) {
            if pre.chars().next().is_some_and(|c| c.is_ascii_digit()) && all_in(pre, |c| c.is_ascii_digit() || c == 'X' || c == '.') {
                k = format!("{suf}{pre}");
                break;
            }
        }
    }
    for s in ["SHS", "RHS", "CHS"] {
        if let Some(rest) = k.strip_prefix("HF").and_then(|r| r.strip_prefix(s)) {
            k = format!("{s}{rest}");
            break;
        }
    }
    // /^(CF)?SHS([\d.]+)X([\d.]+)$/
    {
        let (cf, rest) = match k.strip_prefix("CF") {
            Some(r) => ("CF", r),
            None => ("", k.as_str()),
        };
        if let Some(body) = rest.strip_prefix("SHS") {
            let parts: Vec<&str> = body.split('X').collect();
            let dd = |s: &str| !s.is_empty() && all_in(s, |c| c.is_ascii_digit() || c == '.');
            if parts.len() == 2 && dd(parts[0]) && dd(parts[1]) {
                k = format!("{cf}SHS{}X{}X{}", parts[0], parts[0], parts[1]);
            }
        }
    }
    // /^L(\d+)X(\d+)X([\d.]+)$/
    if let Some(body) = k.strip_prefix('L') {
        let parts: Vec<&str> = body.split('X').collect();
        let dg = |s: &str| !s.is_empty() && all_in(s, |c| c.is_ascii_digit());
        if parts.len() == 3 && dg(parts[0]) && dg(parts[1]) && !parts[2].is_empty() && all_in(parts[2], |c| c.is_ascii_digit() || c == '.')
        {
            let head = if parts[0] == parts[1] { "EA" } else { "UEA" };
            k = format!("{head}{}", body);
        }
    }
    // /^(UB|UC|PFC|UEA|EA|CFSHS|CFRHS|CFCHS|SHS|RHS|CHS)\d/
    let ok = UK_SUFFIX.iter().any(|s| k.strip_prefix(s).and_then(|r| r.chars().next()).is_some_and(|c| c.is_ascii_digit()));
    if !ok {
        return None;
    }
    if let Some(p) = by_name(&k) {
        return Some(p);
    }
    // k.replace(/X(\d+)$/, 'X$1.0')
    let with_point = {
        let cs: Vec<char> = k.chars().collect();
        let mut i = cs.len();
        while i > 0 && cs.get(i - 1).is_some_and(|c| c.is_ascii_digit()) {
            i -= 1;
        }
        if i > 0 && i < cs.len() && cs.get(i - 1) == Some(&'X') { format!("{}.0", k) } else { k.clone() }
    };
    if let Some(p) = by_name(&with_point) {
        return Some(p);
    }
    let without = k.strip_suffix(".0").unwrap_or(&k).to_string();
    by_name(&without)
}

/// `findSection(name)`: a section by name (any case; "W12X26" and "W12x26" both work, and the usual UK spellings of a UK size).
pub fn find_section(name: &str) -> Option<&'static Shape> {
    let key = crate::js::trim(name).to_uppercase();
    by_name(&key).or_else(|| uk_alias(&key))
}

/// `exactArea(p)` (mm², arcs exact).
pub fn exact_area(p: &Shape) -> f64 {
    match p.kind.as_str() {
        "I" => 2.0 * p.bf() * p.tf() + (p.d() - 2.0 * p.tf()) * p.tw() + (4.0 - PI) * p.r() * p.r(),
        "C" => 2.0 * p.bf() * p.tf() + (p.d() - 2.0 * p.tf()) * p.tw(),
        "L" => p.t() * (p.b() + p.h.unwrap_or(p.b()) - p.t()),
        "RHS" => 2.0 * p.t() * (g(p.h) + p.b() - 2.0 * p.t()) - (4.0 - PI) * (p.ro() * p.ro() - p.ri() * p.ri()),
        "CHS" => PI * (p.big_d() - p.t()) * p.t(),
        "PL" => p.t() * p.b(),
        _ => 0.0,
    }
}

fn arc(pts: &mut Loop, cx: f64, cy: f64, r: f64, a0: f64, a1: f64, n: usize) {
    for i in 1..n {
        let a = a0 + (a1 - a0) * i as f64 / n as f64;
        pts.push([cx + r * cos(a), cy + r * sin(a)]);
    }
}

/// `outline(p, seg)`: loops of [u, v], the first outer (CCW), the others holes (CW), centred on the bounding box.
pub fn outline(p: &Shape, seg: usize) -> Vec<Loop> {
    let hh = PI / 2.0;
    match p.kind.as_str() {
        "I" => {
            let (d, bf, tw, tf, r) = (p.d(), p.bf(), p.tw(), p.tf(), p.r());
            let (a, w, h) = (bf / 2.0, tw / 2.0, d / 2.0);
            let mut pts: Loop = vec![[-a, -h], [a, -h], [a, -h + tf]];
            if r > 0.0 {
                pts.push([w + r, -h + tf]);
                arc(&mut pts, w + r, -h + tf + r, r, -hh, -2.0 * hh, seg);
                pts.push([w, -h + tf + r]);
                pts.push([w, h - tf - r]);
                arc(&mut pts, w + r, h - tf - r, r, 2.0 * hh, hh, seg);
                pts.push([w + r, h - tf]);
            } else {
                pts.push([w, -h + tf]);
                pts.push([w, h - tf]);
            }
            pts.extend([[a, h - tf], [a, h], [-a, h], [-a, h - tf]]);
            if r > 0.0 {
                pts.push([-w - r, h - tf]);
                arc(&mut pts, -w - r, h - tf - r, r, hh, 0.0, seg);
                pts.push([-w, h - tf - r]);
                pts.push([-w, -h + tf + r]);
                arc(&mut pts, -w - r, -h + tf + r, r, 0.0, -hh, seg);
                pts.push([-w - r, -h + tf]);
            } else {
                pts.push([-w, h - tf]);
                pts.push([-w, -h + tf]);
            }
            pts.push([-a, -h + tf]);
            vec![pts]
        }
        "C" => {
            let (d, bf, tw, tf) = (p.d(), p.bf(), p.tw(), p.tf());
            let (a, h) = (bf / 2.0, d / 2.0);
            vec![vec![[-a, -h], [a, -h], [a, -h + tf], [-a + tw, -h + tf], [-a + tw, h - tf], [a, h - tf], [a, h], [-a, h]]]
        }
        "L" => {
            let (b, t) = (p.b(), p.t());
            let (a, c) = (b / 2.0, p.h.unwrap_or(b) / 2.0);
            vec![vec![[-a, -c], [a, -c], [a, -c + t], [-a + t, -c + t], [-a + t, c], [-a, c]]]
        }
        "RHS" => {
            let (h, b, t, ro, ri) = (g(p.h), p.b(), p.t(), p.ro(), p.ri());
            vec![rounded_rect(b, h, ro, seg, false), rounded_rect(b - 2.0 * t, h - 2.0 * t, ri, seg, true)]
        }
        "CHS" => {
            let n = seg.saturating_mul(8);
            let rr = p.big_d() / 2.0;
            let r = rr - p.t();
            let (mut o, mut i) = (Vec::with_capacity(n), Vec::with_capacity(n));
            for k in 0..n {
                let a = 2.0 * PI * k as f64 / n as f64;
                o.push([rr * cos(a), rr * sin(a)]);
                i.push([r * cos(-a), r * sin(-a)]);
            }
            vec![o, i]
        }
        "PL" => {
            let (a, c) = (p.b() / 2.0, p.t() / 2.0);
            vec![vec![[-a, -c], [a, -c], [a, c], [-a, c]]]
        }
        _ => vec![vec![]],
    }
}

fn rounded_rect(w: f64, h: f64, r: f64, seg: usize, cw: bool) -> Loop {
    let (a, b) = (w / 2.0, h / 2.0);
    let mut pts = Vec::with_capacity(seg.saturating_add(1).saturating_mul(4));
    let corners = [[a - r, -b + r, -PI / 2.0], [a - r, b - r, 0.0], [-a + r, b - r, PI / 2.0], [-a + r, -b + r, PI]];
    for [cx, cy, a0] in corners {
        for i in 0..=seg {
            let t = a0 + (PI / 2.0) * i as f64 / seg as f64;
            pts.push([cx + r * cos(t), cy + r * sin(t)]);
        }
    }
    if cw {
        pts.reverse();
    }
    pts
}

/// `bbox(loop)` → {x0, y0, x1, y1, w, h}.
#[derive(Clone, Copy, Debug)]
pub struct BBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub w: f64,
    pub h: f64,
}
pub fn bbox(lp: &[[f64; 2]]) -> BBox {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for &[x, y] in lp {
        x0 = min(x0, x);
        y0 = min(y0, y);
        x1 = max(x1, x);
        y1 = max(y1, y);
    }
    BBox { x0, y0, x1, y1, w: x1 - x0, h: y1 - y0 }
}
/// `shoelace(loop)` (signed area, CCW positive).
pub fn shoelace(lp: &[[f64; 2]]) -> f64 {
    let n = lp.len();
    let mut s = 0.0;
    for i in 0..n {
        let (Some(&[x1, y1]), Some(&[x2, y2])) = (lp.get(i), lp.get((i + 1) % n)) else { continue };
        s += x1 * y2 - x2 * y1;
    }
    s / 2.0
}
/// `loopLength(loop)` (perimeter, closed).
pub fn loop_length(lp: &[[f64; 2]]) -> f64 {
    let n = lp.len();
    let mut s = 0.0;
    for i in 0..n {
        let (Some(&[x1, y1]), Some(&[x2, y2])) = (lp.get(i), lp.get((i + 1) % n)) else { continue };
        s += hypot2(x2 - x1, y2 - y1);
    }
    s
}
