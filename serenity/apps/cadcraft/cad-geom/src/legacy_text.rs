//! legacy-text.js (0.17.0): text written with old 8-bit "font encodings" (ORS.21), the logic without the drawing walk.
//!
//! Some languages were once typed with fonts that drew other letters at the Latin-1 places: the file holds `ViÖt Nam`
//! and only the font says it is Vietnamese (`Việt Nam`). A [`Profile`] knows one such encoding (which font names use it,
//! how its characters read); [`Registry`] is the JS's profile map (`registerLegacyProfile`, `legacyProfiles`,
//! `profileOf`, `decodeLegacy`). Built in: TCVN3 (the ABC fonts) and VNI. Also here: `displayOf` ([`display_of`]) and the
//! text conversions ([`convert_text`], [`convert_mt`]) that `convertLegacy` applies to each object.
//!
//! Not here: `scanLegacy` / `convertLegacy` / `walk`, which walk a whole drawing (model and layout spaces, blocks'
//! attribute definitions, text styles) and write it back in one undo step: they stand on the CadCraft document model,
//! which this crate does not have; a caller applies [`convert_text`] to each object. A profile whose id is unknown is a
//! `None` where the JS would throw a TypeError.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::type_complexity)]

use crate::font::font_name;
use crate::mtext::{MSeg, Rich, TokKind, plain_of, rich_of, tokenize};
use cc_cad::js;

/// `byteOf(cp)`: the byte a character stood for in an 8-bit Western or Vietnamese Windows file, or -1.
pub fn byte_of(cp: u32) -> i32 {
    if cp < 0x100 {
        return cp as i32;
    }
    match cp {
        // Windows-1258 differences
        0x0102 => 0xC3,
        0x0300 => 0xCC,
        0x0110 => 0xD0,
        0x0309 => 0xD2,
        0x01A0 => 0xD5,
        0x01AF => 0xDD,
        0x0303 => 0xDE,
        0x0103 => 0xE3,
        0x0301 => 0xEC,
        0x0111 => 0xF0,
        0x0323 => 0xF2,
        0x01A1 => 0xF5,
        0x01B0 => 0xFD,
        0x20AB => 0xFE,
        // Windows-1252 high block
        0x20AC => 0x80,
        0x201A => 0x82,
        0x0192 => 0x83,
        0x201E => 0x84,
        0x2026 => 0x85,
        0x2020 => 0x86,
        0x2021 => 0x87,
        0x02C6 => 0x88,
        0x2030 => 0x89,
        0x0160 => 0x8A,
        0x2039 => 0x8B,
        0x0152 => 0x8C,
        0x017D => 0x8E,
        0x2018 => 0x91,
        0x2019 => 0x92,
        0x201C => 0x93,
        0x201D => 0x94,
        0x2022 => 0x95,
        0x2013 => 0x96,
        0x2014 => 0x97,
        0x02DC => 0x98,
        0x2122 => 0x99,
        0x0161 => 0x9A,
        0x203A => 0x9B,
        0x0153 => 0x9C,
        0x017E => 0x9E,
        0x0178 => 0x9F,
        _ => -1,
    }
}

/// `isByteText(s)`: can every character be a byte of such a file? (Other text is already Unicode: left alone.)
pub fn is_byte_text(s: &str) -> bool {
    s.chars().all(|c| byte_of(c as u32) >= 0)
}

// ---- TCVN3 (ABC): one byte per letter ----
const TCVN3_BYTES: [u8; 74] = [
    0xB5, 0xB8, 0xB6, 0xB7, 0xB9, 0xA8, 0xBB, 0xBE, 0xBC, 0xBD, 0xC6, 0xA9, 0xC7, 0xCA, 0xC8, 0xC9, 0xCB, 0xAE, 0xCC, 0xD0, 0xCE, 0xCF,
    0xD1, 0xAA, 0xD2, 0xD5, 0xD3, 0xD4, 0xD6, 0xD7, 0xDD, 0xD8, 0xDC, 0xDE, 0xDF, 0xE3, 0xE1, 0xE2, 0xE4, 0xAB, 0xE5, 0xE8, 0xE6, 0xE7,
    0xE9, 0xAC, 0xEA, 0xED, 0xEB, 0xEC, 0xEE, 0xEF, 0xF3, 0xF1, 0xF2, 0xF4, 0xAD, 0xF5, 0xF8, 0xF6, 0xF7, 0xF9, 0xFA, 0xFD, 0xFB, 0xFC,
    0xFE, 0xA1, 0xA2, 0xA7, 0xA3, 0xA4, 0xA5, 0xA6,
];
const TCVN3_CHARS: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵĂÂĐÊÔƠƯ";

/// `TCVN3_TABLE.get(byte)`.
pub fn tcvn3_get(b: i32) -> Option<char> {
    let i = TCVN3_BYTES.iter().position(|&x| i32::from(x) == b)?;
    TCVN3_CHARS.chars().nth(i)
}

/// `decodeTcvn3(s, { upper })`.
pub fn decode_tcvn3(s: &str, upper: bool) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let b = byte_of(ch as u32);
        match if b >= 0xA1 { tcvn3_get(b) } else { None } {
            Some(m) => out.push(m),
            None => out.push(ch),
        }
    }
    if upper { out.to_uppercase() } else { out }
}

// ---- VNI: base letter + one byte of diacritics ----
fn tone(b: i32) -> Option<&'static str> {
    Some(match b {
        0xF8 => "\u{300}",
        0xF9 => "\u{301}",
        0xFB => "\u{309}",
        0xF5 => "\u{303}",
        0xEF => "\u{323}",
        _ => return None,
    })
}
fn circ(b: i32) -> Option<&'static str> {
    Some(match b {
        0xE2 => "",
        0xE0 => "\u{300}",
        0xE1 => "\u{301}",
        0xE5 => "\u{309}",
        0xE3 => "\u{303}",
        0xE4 => "\u{323}",
        _ => return None,
    })
}
fn breve(b: i32) -> Option<&'static str> {
    Some(match b {
        0xEA => "",
        0xE8 => "\u{300}",
        0xE9 => "\u{301}",
        0xFA => "\u{309}",
        0xFC => "\u{303}",
        0xEB => "\u{323}",
        _ => return None,
    })
}
fn vni_single(b: i32) -> Option<char> {
    Some(match b {
        0xF1 => 'đ',
        0xD1 => 'Đ',
        0xEC => 'ì',
        0xED => 'í',
        0xE6 => 'ỉ',
        0xF3 => 'ĩ',
        0xF2 => 'ị',
        0xCC => 'Ì',
        0xCD => 'Í',
        0xC6 => 'Ỉ',
        0xD3 => 'Ĩ',
        0xD2 => 'Ị',
        0xEE => 'ỵ',
        0xCE => 'Ỵ',
        _ => return None,
    })
}
fn horn(b: i32) -> Option<char> {
    Some(match b {
        0xF4 => 'o',
        0xD4 => 'O',
        0xF6 => 'u',
        0xD6 => 'U',
        _ => return None,
    })
}
/// `lowerByte(b)`: the capital of a mark byte is the Latin-1 capital.
pub fn lower_byte(b: i32) -> i32 {
    if (0xC0..=0xDE).contains(&b) && b != 0xD7 { b + 0x20 } else { b }
}

/// `s.normalize('NFC')` for a Latin base letter (a e o u y) with the circumflex, breve or horn and one tone mark.
fn nfc_vn(s: &str) -> String {
    match NFC_VN.binary_search_by(|(k, _)| (*k).cmp(s)) {
        Ok(i) => NFC_VN.get(i).map_or_else(|| s.to_string(), |(_, v)| (*v).to_string()),
        Err(_) => s.to_string(),
    }
}

/// `decodeVni(s)`.
pub fn decode_vni(s: &str) -> String {
    let cps: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let byte_at = |i: usize| cps.get(i).map_or(-1, |c| byte_of(*c as u32));
    let mut i = 0;
    while i < cps.len() {
        let ch = cps[i];
        let b = byte_of(ch as u32);
        let next = lower_byte(byte_at(i + 1));
        if b < 0x80 && "aeouyAEOUY".contains(ch) {
            let low = ch.to_ascii_lowercase();
            let add: Option<String> = if let Some(t) = tone(next) {
                Some(t.to_string())
            } else if let (Some(c), true) = (circ(next), low != 'u' && low != 'y') {
                Some(format!("\u{302}{c}"))
            } else if let (Some(c), true) = (breve(next), low == 'a') {
                Some(format!("\u{306}{c}"))
            } else {
                None
            };
            if let Some(a) = add {
                out.push_str(&nfc_vn(&format!("{ch}{a}")));
                i += 2;
                continue;
            }
            out.push(ch);
            i += 1;
            continue;
        }
        if let Some(h) = horn(b) {
            let t = tone(next);
            out.push_str(&nfc_vn(&format!("{h}\u{31b}{}", t.unwrap_or(""))));
            i += if t.is_some() { 2 } else { 1 };
            continue;
        }
        if let Some(c) = vni_single(b) {
            out.push(c);
            i += 1;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

// ---- the profiles ----
/// `{ id, label, match, decode, unicodeFont }` of `registerLegacyProfile`.
#[derive(Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub label: String,
    /// `match(fontName)`: `None` for `false`, `Some(upper)` for `{ upper? }`
    pub matcher: fn(&str) -> Option<bool>,
    /// `decode(s, { upper })`
    pub decode: fn(&str, bool) -> String,
    /// `unicodeFont(fontName)`
    pub unicode_font: fn(&str) -> String,
}

/// `profileOf`'s `{ profile, upper }`: the profile's place in its registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub idx: usize,
    pub upper: bool,
}

fn is_line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `bare(name)`: a font name without its path, extension and the characters `"';{}|`.
pub fn bare(name: &str) -> String {
    let mut n = js::trim(name).to_string();
    let head_len = n.find(is_line_term).unwrap_or(n.len());
    if let Some(p) = n.get(..head_len).and_then(|h| h.rfind(['\\', '/'])) {
        n = n.get(p + 1..).unwrap_or("").to_string();
    }
    if n.len() >= 4
        && let Some(tail) = n.get(n.len() - 4..)
        && [".ttf", ".ttc", ".otf", ".shx"].iter().any(|e| tail.eq_ignore_ascii_case(e))
    {
        n.truncate(n.len() - 4);
    }
    let n: String = n.chars().filter(|c| !matches!(c, '"' | '\'' | ';' | '{' | '}' | '|')).collect();
    js::trim(&n).to_string()
}

/// `unicodeFace(n)`.
pub fn unicode_face(n: &str) -> String {
    let l = n.to_ascii_lowercase();
    if ["tim", "roman", "book", "centur", "serif", "souvenir", "palat"].iter().any(|k| l.contains(k)) {
        "Times New Roman".into()
    } else if l.contains("cour") || l.contains("mono") {
        "Courier New".into()
    } else {
        "Arial".into()
    }
}

const ABC_FILES: [&str; 33] = [
    "vntime",
    "vnarial",
    "vnavant",
    "vnblack",
    "vnbook",
    "vncentur",
    "vnclarendon",
    "vncommercial",
    "vncour",
    "vnexotic",
    "vnfree",
    "vngothic",
    "vnhelvet",
    "vnkoala",
    "vnlincoln",
    "vnlinus",
    "vnlucida",
    "vnmemorandum",
    "vnmonotype",
    "vnmystical",
    "vnpark",
    "vnpresent",
    "vnrevue",
    "vnshelley",
    "vnsouvenir",
    "vnsouthern",
    "vntifani",
    "vnuniclass",
    "vnuniversity",
    "vnvogue",
    "vnaristote",
    "vnbahamas",
    "vnbodoni",
];

fn tcvn3_match(name: &str) -> Option<bool> {
    let n = bare(name);
    let l = n.to_ascii_lowercase();
    if !l.starts_with(".vn") && !(ABC_FILES.iter().any(|p| l.starts_with(p)) || l.starts_with("vn3d")) {
        return None;
    }
    let core = l.strip_prefix('.').unwrap_or(&l);
    let special = ["vnpresent", "vnsouthern", "vnlinus"].contains(&core);
    Some(l.ends_with('h') && !special)
}
fn vni_match(name: &str) -> Option<bool> {
    let l = name.to_ascii_lowercase();
    let r = l.strip_prefix("vni")?;
    if r.is_empty() || r.starts_with(['-', '_', ' ']) { Some(false) } else { None }
}

/// The set of encodings (the JS's `PROFILES` map; insertion order kept).
#[derive(Clone, Debug)]
pub struct Registry {
    profiles: Vec<Profile>,
}
impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}
impl Registry {
    /// The built-in profiles: `tcvn3`, `vni`.
    pub fn new() -> Self {
        let mut r = Registry { profiles: Vec::new() };
        r.register(Profile {
            id: "tcvn3".into(),
            label: "TCVN3 (ABC)".into(),
            matcher: tcvn3_match,
            decode: decode_tcvn3,
            unicode_font: unicode_face,
        });
        r.register(Profile {
            id: "vni".into(),
            label: "VNI".into(),
            matcher: vni_match,
            decode: |s, _| decode_vni(s),
            unicode_font: unicode_face,
        });
        r
    }
    /// `registerLegacyProfile(p)`: replaces a profile of the same id (keeping its place) or appends. An empty id is refused
    /// (the JS throws `legacy profile: id, match and decode are needed`).
    pub fn register(&mut self, p: Profile) -> Option<String> {
        if p.id.is_empty() {
            return None;
        }
        let id = p.id.clone();
        match self.profiles.iter().position(|q| q.id == id) {
            Some(i) => {
                if let Some(slot) = self.profiles.get_mut(i) {
                    *slot = p;
                }
            }
            None => self.profiles.push(p),
        }
        Some(id)
    }
    /// `legacyProfiles()`.
    pub fn legacy_profiles(&self) -> &[Profile] {
        &self.profiles
    }
    /// The place of a profile by id (for [`Hit`] and the `force` of [`convert_text`]).
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.profiles.iter().position(|p| p.id == id)
    }
    fn profile(&self, h: Hit) -> Option<&Profile> {
        self.profiles.get(h.idx)
    }
    /// `profileOf(name)`.
    pub fn profile_of(&self, name: &str) -> Option<Hit> {
        if name.is_empty() {
            return None;
        }
        let n = bare(name);
        if n.is_empty() {
            return None;
        }
        self.profiles.iter().enumerate().find_map(|(idx, p)| (p.matcher)(&n).map(|upper| Hit { idx, upper }))
    }
    /// `decodeLegacy(s, id, { upper })`.
    pub fn decode_legacy(&self, s: &str, id: &str, upper: bool) -> String {
        let Some(p) = self.profiles.iter().find(|p| p.id == id) else { return s.to_string() };
        if (s.is_ascii() && !upper) || !is_byte_text(s) {
            return s.to_string();
        }
        (p.decode)(s, upper)
    }
    fn dec(&self, s: &str, hit: Option<Hit>) -> String {
        match hit.and_then(|h| self.profile(h).map(|p| (p, h))) {
            Some((p, h)) => self.decode_legacy(s, &p.id, h.upper),
            None => s.to_string(),
        }
    }
    fn id_of(&self, h: Hit) -> Option<String> {
        self.profile(h).map(|p| p.id.clone())
    }
    fn unicode_font_of(&self, h: Hit, name: &str) -> String {
        self.profile(h).map_or_else(String::new, |p| (p.unicode_font)(&bare(name)))
    }
}

/// The text object's fields these functions read and write.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LegacyText {
    pub s: String,
    pub mt: Option<String>,
    pub font: Option<String>,
}

fn base_of(reg: &Registry, e: &LegacyText, style_font: &str) -> Option<Hit> {
    e.font.as_deref().and_then(|f| reg.profile_of(f)).or_else(|| reg.profile_of(style_font))
}

/// `displayOf(doc, e, rich)`'s result: the text as it should be drawn.
#[derive(Clone, Debug)]
pub struct Display {
    pub s: String,
    pub rich: Option<Rich>,
}

/// `displayOf(doc, e, rich)`: `style_font` is the font of the text's style (`styleFontOf`); `rich` is `richOf(e)`.
pub fn display_of(reg: &Registry, e: &LegacyText, style_font: &str, rich: Option<&Rich>) -> Option<Display> {
    let base = base_of(reg, e, style_font);
    if let Some(r) = rich {
        let mut any = false;
        let segs: Vec<MSeg> = r
            .segs
            .iter()
            .map(|g| {
                if g.para || g.stack.is_some() {
                    return g.clone();
                }
                let hit = match g.st.font.as_deref() {
                    Some(f) if !f.is_empty() => reg.profile_of(f),
                    _ => base,
                };
                let text = reg.dec(&g.text, hit);
                if text == g.text {
                    return g.clone();
                }
                any = true;
                MSeg { text, ..g.clone() }
            })
            .collect();
        if !any {
            return None;
        }
        let plain: String = segs.iter().map(|g| g.text.as_str()).collect();
        return Some(Display { s: plain.clone(), rich: Some(Rich { segs, plain }) });
    }
    let base = base?;
    let s = reg.dec(&e.s, Some(base));
    if s == e.s { None } else { Some(Display { s, rich: None }) }
}

enum Item {
    Src(String),
    Run { toks: Vec<(String, String)>, hit: Option<Hit> },
}

fn esc(x: &str) -> String {
    x.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}

/// `convertMt(raw, base, force)`: an MTEXT string with its legacy runs decoded and its legacy font codes renamed ->
/// `(mt, changed, id of the first encoding met)`.
pub fn convert_mt(reg: &Registry, raw: &str, base: Option<Hit>, force: Option<Hit>) -> (String, bool, Option<String>) {
    let toks = tokenize(raw);
    let mut hit = force.or(base);
    let mut changed = false;
    let mut id: Option<String> = None;
    let mut stack: Vec<Option<Hit>> = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    let mut run: Option<(Vec<(String, String)>, Option<Hit>)> = None;
    fn end(run: &mut Option<(Vec<(String, String)>, Option<Hit>)>, items: &mut Vec<Item>) {
        if let Some((toks, hit)) = run.take() {
            items.push(Item::Run { toks, hit });
        }
    }
    for t in &toks {
        let is_um = t.kind == TokKind::Esc && {
            let mut c = t.src.chars();
            c.next() == Some('\\') && matches!(c.next(), Some('U' | 'M')) && c.next() == Some('+')
        };
        if t.kind == TokKind::Text || is_um {
            run.get_or_insert_with(|| (Vec::new(), hit)).0.push((t.src.clone(), t.plain.clone()));
            continue;
        }
        end(&mut run, &mut items);
        if t.kind == TokKind::Open {
            stack.push(hit);
            items.push(Item::Src(t.src.clone()));
            continue;
        }
        if t.kind == TokKind::Close {
            if let Some(h) = stack.pop() {
                hit = h;
            }
            items.push(Item::Src(t.src.clone()));
            continue;
        }
        let is_f = t.kind == TokKind::Code && t.src.starts_with(['\\']) && matches!(t.src.chars().nth(1), Some('f' | 'F'));
        if is_f && t.src.encode_utf16().count() > 2 {
            let inner: String = t.src.chars().skip(2).collect();
            let inner = inner.chars().take(inner.chars().count().saturating_sub(1)).collect::<String>();
            let mut parts: Vec<String> = inner.split('|').map(str::to_string).collect();
            let first = parts.first().cloned().unwrap_or_default();
            let h = reg.profile_of(&first);
            if force.is_none() {
                hit = if first.is_empty() { base } else { h };
            }
            if let Some(h) = h {
                if id.is_none() {
                    id = reg.id_of(h);
                }
                if let Some(p0) = parts.first_mut() {
                    *p0 = reg.unicode_font_of(h, &first);
                }
                let head: String = t.src.chars().take(2).collect();
                items.push(Item::Src(format!("{head}{};", parts.join("|"))));
                changed = true;
                continue;
            }
        }
        items.push(Item::Src(t.src.clone()));
    }
    end(&mut run, &mut items);
    let same_hit = |a: Option<Hit>, b: Option<Hit>| a.is_some() && a == b;
    let mut out = String::new();
    let mut eat = 0usize;
    for i in 0..items.len() {
        let (toks, ihit) = match &items[i] {
            Item::Src(s) => {
                out.push_str(s);
                continue;
            }
            Item::Run { toks, hit } => (toks, *hit),
        };
        let mut plain: String = toks.iter().map(|t| t.1.as_str()).collect();
        let src: String = toks.iter().map(|t| t.0.as_str()).collect();
        let ate = eat;
        if eat > 0 {
            plain = plain.chars().skip(eat).collect();
            eat = 0;
        }
        let Some(h) = ihit else {
            out.push_str(&if ate > 0 { esc(&plain) } else { src });
            continue;
        };
        let mut d = reg.dec(&plain, ihit);
        let mut j = i + 1;
        while j < items.len() && matches!(items[j], Item::Src(_)) {
            j += 1;
        }
        if let Some(Item::Run { toks: nt, hit: nh }) = items.get(j)
            && same_hit(*nh, ihit)
        {
            let joined_next: String = nt.iter().map(|t| t.1.as_str()).collect();
            if let Some(first) = joined_next.chars().next() {
                let first = first.to_string();
                let joined = reg.dec(&format!("{plain}{first}"), ihit);
                if joined != format!("{d}{}", reg.dec(&first, ihit)) && joined.chars().count() == d.chars().count() {
                    d = joined;
                    eat = 1;
                }
            }
        }
        if d != plain || ate > 0 {
            out.push_str(&esc(&d));
            changed = true;
            if id.is_none() {
                id = reg.id_of(h);
            }
        } else {
            out.push_str(&src);
        }
    }
    (out, changed, id)
}

/// `convertText(doc, e, force)`: one text object converted -> `(new object or None when nothing in it is legacy, id)`.
/// `style_font` is the font of the text's style. `force` applies a profile whatever the fonts say.
pub fn convert_text(reg: &Registry, e: &LegacyText, style_font: &str, force: Option<Hit>) -> (Option<LegacyText>, Option<String>) {
    let base = if force.is_some() { None } else { base_of(reg, e, style_font) };
    let own = e.font.as_deref().and_then(|f| reg.profile_of(f));
    let mut out: Option<LegacyText> = None;
    let mut id: Option<String> = force.and_then(|f| reg.id_of(f));
    if e.mt.as_deref().is_some_and(|m| !m.is_empty()) && rich_of(e.mt.as_deref(), &e.s).is_some() {
        let (mt, changed, rid) = convert_mt(reg, e.mt.as_deref().unwrap_or(""), base, force);
        if changed {
            out = Some(LegacyText { s: plain_of(&mt), mt: Some(mt), font: e.font.clone() });
            if id.is_none() {
                id = rid;
            }
        }
    } else if base.is_some() || force.is_some() {
        let s = match force {
            Some(f) => reg.profile(f).map_or_else(|| e.s.clone(), |p| reg.decode_legacy(&e.s, &p.id, f.upper)),
            None => reg.dec(&e.s, base),
        };
        if s != e.s {
            out = Some(LegacyText { s, mt: None, font: e.font.clone() });
            if id.is_none() {
                id = base.and_then(|b| reg.id_of(b));
            }
        }
    }
    if let (Some(o), None) = (own, force) {
        let mut x = out.unwrap_or_else(|| e.clone());
        x.font = e.font.as_deref().and_then(|f| font_name(&(reg.profile(o).map_or(String::new(), |p| (p.unicode_font)(&bare(f))))));
        out = Some(x);
        if id.is_none() {
            id = reg.id_of(o);
        }
    }
    (out, id)
}

// NFC of a base letter + marks, from `String.prototype.normalize('NFC')` under node.
const NFC_VN: &[(&str, &str)] = &[
    ("A\u{300}", "\u{c0}"),
    ("A\u{301}", "\u{c1}"),
    ("A\u{302}", "\u{c2}"),
    ("A\u{302}\u{300}", "\u{1ea6}"),
    ("A\u{302}\u{301}", "\u{1ea4}"),
    ("A\u{302}\u{303}", "\u{1eaa}"),
    ("A\u{302}\u{309}", "\u{1ea8}"),
    ("A\u{302}\u{323}", "\u{1eac}"),
    ("A\u{303}", "\u{c3}"),
    ("A\u{306}", "\u{102}"),
    ("A\u{306}\u{300}", "\u{1eb0}"),
    ("A\u{306}\u{301}", "\u{1eae}"),
    ("A\u{306}\u{303}", "\u{1eb4}"),
    ("A\u{306}\u{309}", "\u{1eb2}"),
    ("A\u{306}\u{323}", "\u{1eb6}"),
    ("A\u{309}", "\u{1ea2}"),
    ("A\u{31b}\u{300}", "\u{c0}\u{31b}"),
    ("A\u{31b}\u{301}", "\u{c1}\u{31b}"),
    ("A\u{31b}\u{303}", "\u{c3}\u{31b}"),
    ("A\u{31b}\u{309}", "\u{1ea2}\u{31b}"),
    ("A\u{31b}\u{323}", "\u{1ea0}\u{31b}"),
    ("A\u{323}", "\u{1ea0}"),
    ("E\u{300}", "\u{c8}"),
    ("E\u{301}", "\u{c9}"),
    ("E\u{302}", "\u{ca}"),
    ("E\u{302}\u{300}", "\u{1ec0}"),
    ("E\u{302}\u{301}", "\u{1ebe}"),
    ("E\u{302}\u{303}", "\u{1ec4}"),
    ("E\u{302}\u{309}", "\u{1ec2}"),
    ("E\u{302}\u{323}", "\u{1ec6}"),
    ("E\u{303}", "\u{1ebc}"),
    ("E\u{306}", "\u{114}"),
    ("E\u{306}\u{300}", "\u{114}\u{300}"),
    ("E\u{306}\u{301}", "\u{114}\u{301}"),
    ("E\u{306}\u{303}", "\u{114}\u{303}"),
    ("E\u{306}\u{309}", "\u{114}\u{309}"),
    ("E\u{306}\u{323}", "\u{1eb8}\u{306}"),
    ("E\u{309}", "\u{1eba}"),
    ("E\u{31b}\u{300}", "\u{c8}\u{31b}"),
    ("E\u{31b}\u{301}", "\u{c9}\u{31b}"),
    ("E\u{31b}\u{303}", "\u{1ebc}\u{31b}"),
    ("E\u{31b}\u{309}", "\u{1eba}\u{31b}"),
    ("E\u{31b}\u{323}", "\u{1eb8}\u{31b}"),
    ("E\u{323}", "\u{1eb8}"),
    ("O\u{300}", "\u{d2}"),
    ("O\u{301}", "\u{d3}"),
    ("O\u{302}", "\u{d4}"),
    ("O\u{302}\u{300}", "\u{1ed2}"),
    ("O\u{302}\u{301}", "\u{1ed0}"),
    ("O\u{302}\u{303}", "\u{1ed6}"),
    ("O\u{302}\u{309}", "\u{1ed4}"),
    ("O\u{302}\u{323}", "\u{1ed8}"),
    ("O\u{303}", "\u{d5}"),
    ("O\u{306}", "\u{14e}"),
    ("O\u{306}\u{300}", "\u{14e}\u{300}"),
    ("O\u{306}\u{301}", "\u{14e}\u{301}"),
    ("O\u{306}\u{303}", "\u{14e}\u{303}"),
    ("O\u{306}\u{309}", "\u{14e}\u{309}"),
    ("O\u{306}\u{323}", "\u{1ecc}\u{306}"),
    ("O\u{309}", "\u{1ece}"),
    ("O\u{31b}", "\u{1a0}"),
    ("O\u{31b}\u{300}", "\u{1edc}"),
    ("O\u{31b}\u{301}", "\u{1eda}"),
    ("O\u{31b}\u{303}", "\u{1ee0}"),
    ("O\u{31b}\u{309}", "\u{1ede}"),
    ("O\u{31b}\u{323}", "\u{1ee2}"),
    ("O\u{323}", "\u{1ecc}"),
    ("U\u{300}", "\u{d9}"),
    ("U\u{301}", "\u{da}"),
    ("U\u{302}", "\u{db}"),
    ("U\u{302}\u{300}", "\u{db}\u{300}"),
    ("U\u{302}\u{301}", "\u{db}\u{301}"),
    ("U\u{302}\u{303}", "\u{db}\u{303}"),
    ("U\u{302}\u{309}", "\u{db}\u{309}"),
    ("U\u{302}\u{323}", "\u{1ee4}\u{302}"),
    ("U\u{303}", "\u{168}"),
    ("U\u{306}", "\u{16c}"),
    ("U\u{306}\u{300}", "\u{16c}\u{300}"),
    ("U\u{306}\u{301}", "\u{16c}\u{301}"),
    ("U\u{306}\u{303}", "\u{16c}\u{303}"),
    ("U\u{306}\u{309}", "\u{16c}\u{309}"),
    ("U\u{306}\u{323}", "\u{1ee4}\u{306}"),
    ("U\u{309}", "\u{1ee6}"),
    ("U\u{31b}", "\u{1af}"),
    ("U\u{31b}\u{300}", "\u{1eea}"),
    ("U\u{31b}\u{301}", "\u{1ee8}"),
    ("U\u{31b}\u{303}", "\u{1eee}"),
    ("U\u{31b}\u{309}", "\u{1eec}"),
    ("U\u{31b}\u{323}", "\u{1ef0}"),
    ("U\u{323}", "\u{1ee4}"),
    ("Y\u{300}", "\u{1ef2}"),
    ("Y\u{301}", "\u{dd}"),
    ("Y\u{302}", "\u{176}"),
    ("Y\u{302}\u{300}", "\u{176}\u{300}"),
    ("Y\u{302}\u{301}", "\u{176}\u{301}"),
    ("Y\u{302}\u{303}", "\u{176}\u{303}"),
    ("Y\u{302}\u{309}", "\u{176}\u{309}"),
    ("Y\u{302}\u{323}", "\u{1ef4}\u{302}"),
    ("Y\u{303}", "\u{1ef8}"),
    ("Y\u{306}\u{323}", "\u{1ef4}\u{306}"),
    ("Y\u{309}", "\u{1ef6}"),
    ("Y\u{31b}\u{300}", "\u{1ef2}\u{31b}"),
    ("Y\u{31b}\u{301}", "\u{dd}\u{31b}"),
    ("Y\u{31b}\u{303}", "\u{1ef8}\u{31b}"),
    ("Y\u{31b}\u{309}", "\u{1ef6}\u{31b}"),
    ("Y\u{31b}\u{323}", "\u{1ef4}\u{31b}"),
    ("Y\u{323}", "\u{1ef4}"),
    ("a\u{300}", "\u{e0}"),
    ("a\u{301}", "\u{e1}"),
    ("a\u{302}", "\u{e2}"),
    ("a\u{302}\u{300}", "\u{1ea7}"),
    ("a\u{302}\u{301}", "\u{1ea5}"),
    ("a\u{302}\u{303}", "\u{1eab}"),
    ("a\u{302}\u{309}", "\u{1ea9}"),
    ("a\u{302}\u{323}", "\u{1ead}"),
    ("a\u{303}", "\u{e3}"),
    ("a\u{306}", "\u{103}"),
    ("a\u{306}\u{300}", "\u{1eb1}"),
    ("a\u{306}\u{301}", "\u{1eaf}"),
    ("a\u{306}\u{303}", "\u{1eb5}"),
    ("a\u{306}\u{309}", "\u{1eb3}"),
    ("a\u{306}\u{323}", "\u{1eb7}"),
    ("a\u{309}", "\u{1ea3}"),
    ("a\u{31b}\u{300}", "\u{e0}\u{31b}"),
    ("a\u{31b}\u{301}", "\u{e1}\u{31b}"),
    ("a\u{31b}\u{303}", "\u{e3}\u{31b}"),
    ("a\u{31b}\u{309}", "\u{1ea3}\u{31b}"),
    ("a\u{31b}\u{323}", "\u{1ea1}\u{31b}"),
    ("a\u{323}", "\u{1ea1}"),
    ("e\u{300}", "\u{e8}"),
    ("e\u{301}", "\u{e9}"),
    ("e\u{302}", "\u{ea}"),
    ("e\u{302}\u{300}", "\u{1ec1}"),
    ("e\u{302}\u{301}", "\u{1ebf}"),
    ("e\u{302}\u{303}", "\u{1ec5}"),
    ("e\u{302}\u{309}", "\u{1ec3}"),
    ("e\u{302}\u{323}", "\u{1ec7}"),
    ("e\u{303}", "\u{1ebd}"),
    ("e\u{306}", "\u{115}"),
    ("e\u{306}\u{300}", "\u{115}\u{300}"),
    ("e\u{306}\u{301}", "\u{115}\u{301}"),
    ("e\u{306}\u{303}", "\u{115}\u{303}"),
    ("e\u{306}\u{309}", "\u{115}\u{309}"),
    ("e\u{306}\u{323}", "\u{1eb9}\u{306}"),
    ("e\u{309}", "\u{1ebb}"),
    ("e\u{31b}\u{300}", "\u{e8}\u{31b}"),
    ("e\u{31b}\u{301}", "\u{e9}\u{31b}"),
    ("e\u{31b}\u{303}", "\u{1ebd}\u{31b}"),
    ("e\u{31b}\u{309}", "\u{1ebb}\u{31b}"),
    ("e\u{31b}\u{323}", "\u{1eb9}\u{31b}"),
    ("e\u{323}", "\u{1eb9}"),
    ("o\u{300}", "\u{f2}"),
    ("o\u{301}", "\u{f3}"),
    ("o\u{302}", "\u{f4}"),
    ("o\u{302}\u{300}", "\u{1ed3}"),
    ("o\u{302}\u{301}", "\u{1ed1}"),
    ("o\u{302}\u{303}", "\u{1ed7}"),
    ("o\u{302}\u{309}", "\u{1ed5}"),
    ("o\u{302}\u{323}", "\u{1ed9}"),
    ("o\u{303}", "\u{f5}"),
    ("o\u{306}", "\u{14f}"),
    ("o\u{306}\u{300}", "\u{14f}\u{300}"),
    ("o\u{306}\u{301}", "\u{14f}\u{301}"),
    ("o\u{306}\u{303}", "\u{14f}\u{303}"),
    ("o\u{306}\u{309}", "\u{14f}\u{309}"),
    ("o\u{306}\u{323}", "\u{1ecd}\u{306}"),
    ("o\u{309}", "\u{1ecf}"),
    ("o\u{31b}", "\u{1a1}"),
    ("o\u{31b}\u{300}", "\u{1edd}"),
    ("o\u{31b}\u{301}", "\u{1edb}"),
    ("o\u{31b}\u{303}", "\u{1ee1}"),
    ("o\u{31b}\u{309}", "\u{1edf}"),
    ("o\u{31b}\u{323}", "\u{1ee3}"),
    ("o\u{323}", "\u{1ecd}"),
    ("u\u{300}", "\u{f9}"),
    ("u\u{301}", "\u{fa}"),
    ("u\u{302}", "\u{fb}"),
    ("u\u{302}\u{300}", "\u{fb}\u{300}"),
    ("u\u{302}\u{301}", "\u{fb}\u{301}"),
    ("u\u{302}\u{303}", "\u{fb}\u{303}"),
    ("u\u{302}\u{309}", "\u{fb}\u{309}"),
    ("u\u{302}\u{323}", "\u{1ee5}\u{302}"),
    ("u\u{303}", "\u{169}"),
    ("u\u{306}", "\u{16d}"),
    ("u\u{306}\u{300}", "\u{16d}\u{300}"),
    ("u\u{306}\u{301}", "\u{16d}\u{301}"),
    ("u\u{306}\u{303}", "\u{16d}\u{303}"),
    ("u\u{306}\u{309}", "\u{16d}\u{309}"),
    ("u\u{306}\u{323}", "\u{1ee5}\u{306}"),
    ("u\u{309}", "\u{1ee7}"),
    ("u\u{31b}", "\u{1b0}"),
    ("u\u{31b}\u{300}", "\u{1eeb}"),
    ("u\u{31b}\u{301}", "\u{1ee9}"),
    ("u\u{31b}\u{303}", "\u{1eef}"),
    ("u\u{31b}\u{309}", "\u{1eed}"),
    ("u\u{31b}\u{323}", "\u{1ef1}"),
    ("u\u{323}", "\u{1ee5}"),
    ("y\u{300}", "\u{1ef3}"),
    ("y\u{301}", "\u{fd}"),
    ("y\u{302}", "\u{177}"),
    ("y\u{302}\u{300}", "\u{177}\u{300}"),
    ("y\u{302}\u{301}", "\u{177}\u{301}"),
    ("y\u{302}\u{303}", "\u{177}\u{303}"),
    ("y\u{302}\u{309}", "\u{177}\u{309}"),
    ("y\u{302}\u{323}", "\u{1ef5}\u{302}"),
    ("y\u{303}", "\u{1ef9}"),
    ("y\u{306}\u{323}", "\u{1ef5}\u{306}"),
    ("y\u{309}", "\u{1ef7}"),
    ("y\u{31b}\u{300}", "\u{1ef3}\u{31b}"),
    ("y\u{31b}\u{301}", "\u{fd}\u{31b}"),
    ("y\u{31b}\u{303}", "\u{1ef9}\u{31b}"),
    ("y\u{31b}\u{309}", "\u{1ef7}\u{31b}"),
    ("y\u{31b}\u{323}", "\u{1ef5}\u{31b}"),
    ("y\u{323}", "\u{1ef5}"),
];
