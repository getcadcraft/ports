//! stdlib.js, the Standard tab's cards and the 3D member: `FAMILIES`, `standardCards`, `cardDefaults`, `cardItem`,
//! `memberPolys`, `placeMember` and the card lines `secLine` / `partLine` (CadCraft 0.17.0).
//!
//! The section table is `cc_detail::section_rows` and the part tables are `cc_part::shapes_parts`; the items are `stdlib_items`.
//! Spec gap: the UK sections of the JavaScript's table (the Blue Book: UB, UC, PFC, EA, UEA, SHS, RHS, CHS and the cold-formed
//! ones) are another slice's rows and are not in `cc_detail`'s table yet, so their families list no cards and `find_section`
//! does not find them; the list of families is the JavaScript's, so they appear as soon as the rows do.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::stdlib_items::{local_item, member_loops, part_item, section_item, section_mass, source_title};
use cc_cad::js::{num_to_string, round};
use cc_detail::sections::{Shape, section_rows};
use cc_m3d::Model;
use cc_m3d::meshin::{PolyIn, mesh_def_in};
use cc_m3d::vec::{P3, translation};
use cc_part::shapes_parts::{PART_FAMILIES, find_family, make_part, part_options, part_sizes};
use serde_json::{Value, json};

/// The catalog's words with fills.
pub type Tv<'a> = &'a dyn Fn(&str, &[(&str, String)]) -> String;

/// Which tab group a family is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Sections,
    Parts,
}

/// One family of the Standard tab (`FAMILIES[i]`).
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    /// `sec:W` or `part:iso4017`
    pub key: String,
    pub group: Group,
    pub id: &'static str,
    /// the table's or standard's title
    pub source: String,
    pub options: Vec<&'static str>,
    pub units: Option<&'static str>,
}

impl Family {
    /// The family's name in the picker (`std.fam.<id>`: the section ids in lower case).
    pub fn label(&self, tv: Tv<'_>) -> String {
        let id = if self.group == Group::Sections { self.id.to_lowercase() } else { self.id.to_string() };
        tv(&format!("std.fam.{id}"), &[])
    }
}

/// `SEC_FAMILIES` in picker order: id and the table it comes from.
const SEC_FAMILIES: [(&str, &str); 21] = [
    ("W", "aisc"),
    ("S", "aisc"),
    ("C", "aisc"),
    ("L", "aisc"),
    ("HSS", "aisc"),
    ("Pipe", "aisc"),
    ("IPE", "en"),
    ("HEA", "en"),
    ("HEB", "en"),
    ("UPN", "en"),
    ("UB", "uk"),
    ("UC", "uk"),
    ("PFC", "uk"),
    ("EA", "uk"),
    ("UEA", "uk"),
    ("SHS", "uk"),
    ("RHS", "uk"),
    ("CHS", "uk"),
    ("CFSHS", "uk"),
    ("CFRHS", "uk"),
    ("CFCHS", "uk"),
];

/// `FAMILIES`: every section family, then every part family.
pub fn families() -> Vec<Family> {
    let mut out: Vec<Family> = SEC_FAMILIES
        .iter()
        .map(|(id, src)| Family {
            key: format!("sec:{id}"),
            group: Group::Sections,
            id,
            source: source_title(src).to_string(),
            options: vec!["view", "length"],
            units: None,
        })
        .collect();
    out.extend(PART_FAMILIES.iter().map(|f| Family {
        key: format!("part:{}", f.id),
        group: Group::Parts,
        id: f.id,
        source: f.standard.to_string(),
        options: f.options.iter().map(|o| o.key).collect(),
        units: Some(f.units),
    }));
    out
}

/// `familyOf(key)`.
pub fn family_of(key: &str) -> Option<Family> {
    families().into_iter().find(|f| f.key == key)
}

/// `r1`.
fn r1(v: f64) -> f64 {
    round(v * 10.0) / 10.0
}
fn s(x: f64) -> String {
    num_to_string(x)
}

/// `secLine(s)`: a section card's line.
pub fn sec_line(sec: &Shape, tv: Tv<'_>) -> String {
    let dims = match sec.kind.as_str() {
        "I" | "C" => format!("{} × {}", s(r1(sec.d())), s(r1(sec.bf()))),
        "L" => format!("{} × {} × {}", s(r1(sec.h.unwrap_or_else(|| sec.b()))), s(r1(sec.b())), s(r1(sec.t()))),
        "RHS" => format!("{} × {} × {}", s(r1(sec.h.unwrap_or(f64::NAN))), s(r1(sec.b())), s(r1(sec.t()))),
        "CHS" => format!("{} × {}", s(r1(sec.big_d())), s(r1(sec.t()))),
        _ => String::new(),
    };
    tv("std.card.section", &[("dims", dims), ("kg", s(round(section_mass(sec) * 100.0) / 100.0))])
}

/// `partLine(id, z)`: a part size's card line (mm): the dimensions that tell sizes apart.
pub fn part_line(z: &Value, tv: Tv<'_>) -> String {
    let r = |v: f64| s(round(v * 100.0) / 100.0);
    let get = |k: &str| z.get(k).and_then(Value::as_f64).filter(|v| *v != 0.0 && !v.is_nan());
    let txt = |k: &str| cc_part::js::str_of(z.get(k));
    if let (Some(sw), Some(k)) = (get("s"), get("k")) {
        return tv("std.card.bolt", &[("s", r(sw)), ("k", r(k))]);
    }
    if let (Some(sw), Some(m)) = (get("s"), get("m")) {
        return tv("std.card.nut", &[("s", r(sw)), ("m", r(m))]);
    }
    if get("d1").is_some() {
        return tv("std.card.washer", &[("d1", txt("d1")), ("d2", txt("d2")), ("h", txt("h"))]);
    }
    if get("D").is_some() {
        return tv("std.card.bearing", &[("d", txt("d")), ("D", txt("D")), ("B", txt("B"))]);
    }
    if let Some(sh) = z.get("shaft").and_then(Value::as_array) {
        let at = |i: usize| sh.get(i).and_then(Value::as_f64).map_or_else(|| "undefined".to_string(), s);
        return tv("std.card.key", &[("from", at(0)), ("to", at(1))]);
    }
    if let (Some(m), None) = (get("m"), get("d")) {
        return tv("std.card.gear", &[("m", s(m))]);
    }
    tv("std.card.pin", &[("d", txt("d"))])
}

/// One card.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub key: String,
    pub name: String,
    /// a short line
    pub model: String,
    pub source: String,
    pub size: String,
}

/// `Number(v)`.
fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        Value::String(t) => {
            let t = cc_cad::js::trim(t);
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        _ => f64::NAN,
    }
}

/// `byName`: the rows by upper-case name (a later row of the same name wins, as in the JavaScript's Map).
fn by_name(name: &str) -> Option<&'static Shape> {
    section_rows().iter().rev().find(|p| p.name.to_uppercase() == name)
}

/// `ukAlias(raw)`: the UK ways of writing a size ("305x165x40 UB", "L100x100x10", "SHS100x5", "HFRHS200x100x8").
fn uk_alias(raw: &str) -> Option<&'static Shape> {
    let mut k: String = raw.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '×' || c == '*' { 'X' } else { c }).collect();
    const KINDS: [&str; 11] = ["UB", "UC", "PFC", "UEA", "EA", "CFSHS", "CFRHS", "CFCHS", "SHS", "RHS", "CHS"];
    // `^(\d[\dX.]*)(UB|UC|…)$`
    let digits_end =
        k.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || (i > 0 && (c == 'X' || c == '.')))).map_or(k.len(), |(i, _)| i);
    if digits_end > 0 && k.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        let (head, tail) = k.split_at(digits_end);
        if let Some(kind) = KINDS.iter().find(|x| **x == tail) {
            k = format!("{kind}{head}");
        }
    }
    for p in ["SHS", "RHS", "CHS"] {
        if let Some(rest) = k.strip_prefix("HF").and_then(|r| r.strip_prefix(p)) {
            k = format!("{p}{rest}");
            break;
        }
    }
    // `^(CF)?SHS([\d.]+)X([\d.]+)$`
    let (cf, base) = k.strip_prefix("CF").map_or(("", k.as_str()), |r| ("CF", r));
    if let Some(rest) = base.strip_prefix("SHS")
        && let Some((a, b)) = rest.split_once('X')
        && !a.is_empty()
        && !b.is_empty()
        && a.chars().all(|c| c.is_ascii_digit() || c == '.')
        && b.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        k = format!("{cf}SHS{a}X{a}X{b}");
    }
    // `^L(\d+)X(\d+)X([\d.]+)$`
    if let Some(rest) = k.strip_prefix('L') {
        let parts: Vec<&str> = rest.split('X').collect();
        if let [a, b, c] = parts[..]
            && !a.is_empty()
            && !b.is_empty()
            && !c.is_empty()
            && a.chars().all(|c| c.is_ascii_digit())
            && b.chars().all(|c| c.is_ascii_digit())
            && c.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            k = format!("{}{}", if a == b { "EA" } else { "UEA" }, &k[1..]);
        }
    }
    let ok = KINDS.iter().any(|x| k.strip_prefix(x).is_some_and(|r| r.chars().next().is_some_and(|c| c.is_ascii_digit())));
    if !ok {
        return None;
    }
    // `.replace(/X(\d+)$/, 'X$1.0')`, `.replace(/\.0$/, '')`
    let with_dot0 = k.rfind('X').and_then(|i| {
        let tail = &k[i + 1..];
        (!tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit())).then(|| format!("{}.0", k))
    });
    by_name(&k).or_else(|| with_dot0.as_deref().and_then(by_name)).or_else(|| k.strip_suffix(".0").and_then(by_name))
}

/// `findSection(name)`: a section by name (any case; "W12X26" and "W12x26" both work, and the usual UK spellings).
pub fn find_section(name: &str) -> Option<&'static Shape> {
    let key = cc_cad::js::trim(name).to_uppercase();
    by_name(&key).or_else(|| uk_alias(&key))
}

/// `familyRows(id)`: the sections of one family, in table order.
pub fn family_rows(id: &str) -> Vec<&'static Shape> {
    section_rows().iter().filter(|p| p.family == id).collect()
}

/// `standardCards(key, q, limit)` → (the first `limit` cards that match, how many match).
pub fn standard_cards(key: &str, q: &str, limit: usize, tv: Tv<'_>) -> (Vec<Card>, usize) {
    let Some(fam) = family_of(key) else { return (Vec::new(), 0) };
    let strip = |t: &str| -> String { t.chars().filter(|c| !c.is_whitespace()).collect() };
    let needle = strip(&cc_cad::js::trim(q).to_uppercase());
    let cards: Vec<Card> = if fam.group == Group::Sections {
        family_rows(fam.id)
            .into_iter()
            .map(|sec| Card {
                key: key.to_string(),
                size: sec.name.clone(),
                name: sec.name.clone(),
                model: sec_line(sec, tv),
                source: fam.source.clone(),
            })
            .collect()
    } else {
        let name = find_family(fam.id).map_or("", |f| f.name);
        part_sizes(fam.id)
            .iter()
            .map(|z| Card {
                key: key.to_string(),
                size: cc_part::js::str_of(z.get("size")),
                name: format!("{name} {}", cc_part::js::str_of(z.get("label"))),
                model: part_line(z, tv),
                source: fam.source.clone(),
            })
            .collect()
    };
    let shown: Vec<Card> = if needle.is_empty() {
        cards
    } else {
        cards.into_iter().filter(|c| strip(&c.name.to_uppercase()).contains(&needle) || c.size.to_uppercase().contains(&needle)).collect()
    };
    let total = shown.len();
    (shown.into_iter().take(limit).collect(), total)
}

/// `cardDefaults(key, size)`: the default option values for a card (the panel's inputs start there).
pub fn card_defaults(key: &str, size: &str) -> Value {
    let Some(fam) = family_of(key) else { return json!({}) };
    if fam.group == Group::Sections {
        return json!({ "view": "section", "length": 3000 });
    }
    part_options(fam.id, size)
}

/// `cardItem(key, size, opts)`: the item for a card with the panel's options; `Err((message, field))` when an option is out
/// of range.
pub fn card_item(key: &str, size: &str, opts: &Value, tv: Tv<'_>) -> Result<Value, (String, Option<String>)> {
    let Some(fam) = family_of(key) else { return Err((tv("std.err.family", &[]), None)) };
    if fam.group == Group::Sections {
        let Some(sec) = find_section(size) else { return Err((tv("std.err.size", &[("name", size.to_string())]), None)) };
        let elevation = opts.get("view").and_then(Value::as_str) == Some("elevation");
        // `Number(opts.length ?? 3000)`
        let length = match opts.get("length") {
            None | Some(Value::Null) => 3000.0,
            Some(v) => js_number(v),
        };
        if elevation && !(length > 0.0 && length <= 100_000.0) {
            return Err((tv("std.err.length", &[]), Some("length".into())));
        }
        let it = section_item(sec, elevation, length).map_err(|e| (e, None))?;
        return Ok(local_item(&it));
    }
    let r = make_part(fam.id, &json!(size), opts);
    if r.get("ok").and_then(Value::as_bool) != Some(true) {
        let key = r.get("key").and_then(Value::as_str).map(str::to_string);
        let field = tv(&format!("std.opt.{}", key.as_deref().unwrap_or("size")), &[]);
        return Err((tv("std.err.option", &[("field", field)]), key));
    }
    Ok(local_item(&part_item(r.get("part").unwrap_or(&Value::Null))))
}

// ---- 3D member ----

/// One face of a member (`polys` entries: an outline, or `{ loops }`).
pub type Face = PolyIn;

/// `memberPolys(sec, a, b, z0, k)`: faces (meters, relative to the member's start) of a straight member along `a` → `b`
/// (drawing points; `k` meters per unit), its bottom on `z0`; `a` = `None` is a column standing on `b`, `z0` high (its
/// height). → (the faces, the member's length), or the message when it has no length.
pub fn member_polys(sec: &Shape, a: Option<[f64; 2]>, b: [f64; 2], z0: f64, k: f64, tv: Tv<'_>) -> Result<(Vec<Face>, f64), String> {
    let loops: Vec<Vec<[f64; 2]>> = member_loops(sec).iter().map(|l| l.iter().map(|&[u, v]| [u / 1000.0, v / 1000.0]).collect()).collect();
    let (ex, ey, ez, len): (P3, P3, P3, f64);
    if let Some(a) = a {
        let (dx, dy) = ((b[0] - a[0]) * k, (b[1] - a[1]) * k);
        len = cc_cad::js::hypot(dx, dy);
        if !(len > 1e-6) {
            return Err(tv("std.member.zero", &[]));
        }
        let dir = [dx / len, dy / len, 0.0];
        ex = [-dir[1], dir[0], 0.0];
        ey = [0.0, 0.0, 1.0];
        ez = dir;
    } else {
        len = z0 * k;
        if !(len > 1e-6) {
            return Err(tv("std.member.zero", &[]));
        }
        ex = [1.0, 0.0, 0.0];
        ey = [0.0, 1.0, 0.0];
        ez = [0.0, 0.0, 1.0];
    }
    let mut vmin = f64::INFINITY;
    for &[_, v] in loops.first().map_or(&[][..], Vec::as_slice) {
        vmin = cc_cad::js::min(vmin, v);
    }
    let lift = if a.is_some() { -vmin } else { 0.0 };
    let at = |u: f64, v: f64, sv: f64| -> P3 {
        [
            ex[0] * u + ey[0] * (v + lift) + ez[0] * sv,
            ex[1] * u + ey[1] * (v + lift) + ez[1] * sv,
            ex[2] * u + ey[2] * (v + lift) + ez[2] * sv,
        ]
    };
    let mut polys: Vec<Face> = Vec::new();
    for l in &loops {
        for (i, p) in l.iter().enumerate() {
            let q = l.get((i + 1) % l.len()).copied().unwrap_or(*p);
            polys.push(PolyIn::outline(vec![at(p[0], p[1], 0.0), at(q[0], q[1], 0.0), at(q[0], q[1], len), at(p[0], p[1], len)]));
        }
    }
    polys.push(PolyIn { loops: loops.iter().map(|l| l.iter().map(|&[u, v]| at(u, v, len)).collect()).collect(), color: None });
    polys.push(PolyIn { loops: loops.iter().map(|l| l.iter().rev().map(|&[u, v]| at(u, v, 0.0)).collect()).collect(), color: None });
    Ok((polys, len))
}

/// `placeMember(model, sec, a, b, z0, k)`: the member as a solid in the model (inside a model change) → the instance id.
pub fn place_member(model: &mut Model, sec: &Shape, a: Option<[f64; 2]>, b: [f64; 2], z0: f64, k: f64, tv: Tv<'_>) -> Result<f64, String> {
    let (polys, _) = member_polys(sec, a, b, z0, k, tv)?;
    let name = model.unique_name(&sec.name);
    let id = mesh_def_in(model, &polys, Some(&name), "group", &[]);
    let closed = model.defs.get(&id).is_some_and(|d| cc_m3d::def::with_plain_face_tris(|| cc_m3d::solids::solid_info(d)).closed);
    if !closed {
        model.defs.delete(&id);
        return Err(tv("std.member.open", &[]));
    }
    let o = match a {
        Some(a) => [a[0] * k, a[1] * k, 0.0],
        None => [b[0] * k, b[1] * k, 0.0],
    };
    let root = model.root_mut().ok_or_else(|| tv("std.member.open", &[]))?;
    Ok(cc_m3d::model::place(root, &id, &translation(o)))
}
