//! vplayer-ovr.js (CadCraft 0.14.0, MW.198): a viewport's own colour, linetype, lineweight and transparency for some
//! layers. VPLAYER's Color, Linetype, LWeight and TRansparency options (cc-engine `cmd::layout`) are thin over this.
//!
//! The values are held on the viewport as `vp.lov = { layer name: { color, lt, lw, tr } }`, in the form the DWG reader
//! makes, so [`crate::walk`] draws them and the DWG writer writes them as they are:
//!
//! ```text
//! color  an index colour 1–255, or '#rrggbb'     lt  a linetype name
//! lw     millimetres, one of LINEWEIGHTS         tr  1–90 percent
//! ```
//!
//! Nothing here changes the viewport given to it: each call returns a new one. Ported function for function:
//! [`override_of`], [`overrides_of`], [`count_overrides`], [`set_override`], [`clear_overrides`], [`parse_override`];
//! and [`parse_color`], the reading of a typed colour from color-dialog.js that `parse_override` stands on.
//!
//! A record is a JSON object under a name that is not empty. (The reference also takes a list for one, which holds
//! none of the four values; here it is no record, as in [`crate::walk::frozen_set`], and a change leaves it out.)

use core::cmp::Ordering;

use cc_cad::entity::{Entity, Obj};
use cc_cad::{Doc, js, num};
use serde_json::Value;

use crate::geom::js_keys;
use crate::linetypes::{LINEWEIGHTS, linetype_names};

/// `OVERRIDE_KEYS`: the four values a viewport can give a layer.
pub const OVERRIDE_KEYS: [&str; 4] = ["color", "lt", "lw", "tr"];

/// Where a viewport keeps its overrides (`vp.lov`).
pub const LOV_KEY: &str = "lov";

/// `same(a, b)`: names compare without case.
fn same(a: &str, b: &str) -> bool {
    a.to_uppercase() == b.to_uppercase()
}

/// `records(vp)`: the layers that have a record, in the order a JS object lists its keys.
fn records(vp: &Entity) -> Vec<(String, Obj)> {
    match vp.extra.get(LOV_KEY) {
        Some(Value::Object(o)) => js_keys(o)
            .into_iter()
            .filter(|k| !k.is_empty())
            .filter_map(|k| o.get(k).and_then(Value::as_object).map(|v| (k.clone(), v.clone())))
            .collect(),
        _ => Vec::new(),
    }
}

/// `withLov(vp, entries)`: the viewport with these records, and with no `lov` at all when there are none.
fn with_lov(vp: &Entity, entries: Vec<(String, Obj)>) -> Entity {
    let mut out = vp.clone();
    if entries.is_empty() {
        out.extra.remove(LOV_KEY);
    } else {
        let mut lov = Obj::new();
        for (k, v) in entries {
            lov.insert(k, Value::Object(v));
        }
        out.extra.insert(LOV_KEY.into(), Value::Object(lov));
    }
    out
}

fn named(layers: &[String], n: &str) -> bool {
    layers.iter().any(|x| same(x, n))
}

/// `overrideOf(vp, layer)`: the layer's record, or None.
pub fn override_of(vp: &Entity, layer: &str) -> Option<Obj> {
    records(vp).into_iter().find(|(n, _)| same(n, layer)).map(|(_, v)| v)
}

/// One row of [`overrides_of`]: a layer and its record.
#[derive(Clone, Debug, PartialEq)]
pub struct OverrideRow {
    pub layer: String,
    pub rec: Obj,
}

/// `overridesOf(vp)`: the records by layer name. `by_name` is the order of names: the reference's is
/// `a.localeCompare(b, undefined, { numeric: true })`, which the caller has (cc-engine's `locale_cmp`).
pub fn overrides_of(vp: &Entity, by_name: &dyn Fn(&str, &str) -> Ordering) -> Vec<OverrideRow> {
    let mut rows: Vec<OverrideRow> = records(vp).into_iter().map(|(layer, rec)| OverrideRow { layer, rec }).collect();
    rows.sort_by(|a, b| by_name(&a.layer, &b.layer));
    rows
}

/// `countOverrides(vp, layers = null)`: how many values, on every layer or on the ones named.
pub fn count_overrides(vp: &Entity, layers: Option<&[String]>) -> usize {
    records(vp)
        .iter()
        .filter(|(n, _)| layers.is_none_or(|l| named(l, n)))
        .map(|(_, v)| OVERRIDE_KEYS.iter().filter(|k| v.get(**k).is_some_and(|x| !x.is_null())).count())
        .sum()
}

/// `setOverride(vp, layer, key, value)`: the viewport with that value for the layer; None (or null) takes the value
/// off, a record left empty goes, and the last record takes `lov` with it. The layer's record is found whatever the
/// case of its name and keeps the spelling it has. A key that is not one of [`OVERRIDE_KEYS`] changes nothing.
pub fn set_override(vp: &Entity, layer: &str, key: &str, value: Option<&Value>) -> Entity {
    if !OVERRIDE_KEYS.contains(&key) {
        return vp.clone();
    }
    let mut entries = records(vp);
    let at = entries.iter().position(|(n, _)| same(n, layer));
    let mut rec = at.and_then(|i| entries.get(i)).map(|(_, v)| v.clone()).unwrap_or_default();
    match value.filter(|v| !v.is_null()) {
        Some(v) => {
            rec.insert(key.to_string(), v.clone());
        }
        None => {
            rec.shift_remove(key);
        }
    }
    match (rec.is_empty(), at) {
        (true, Some(i)) => {
            entries.remove(i);
        }
        (true, None) => {}
        (false, Some(i)) => {
            if let Some(slot) = entries.get_mut(i) {
                slot.1 = rec;
            }
        }
        (false, None) => entries.push((layer.to_string(), rec)),
    }
    with_lov(vp, entries)
}

/// `clearOverrides(vp, layers | null)`: the viewport without the records of those layers (None: without any).
pub fn clear_overrides(vp: &Entity, layers: Option<&[String]>) -> Entity {
    let left = match layers {
        Some(l) => records(vp).into_iter().filter(|(n, _)| !named(l, n)).collect(),
        None => Vec::new(),
    };
    with_lov(vp, left)
}

/// What [`parse_color`] reads: the value an object carries for its colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorPick {
    /// `{ value: null }`
    ByLayer,
    /// `{ value: 0 }`
    ByBlock,
    /// an index colour, 1 to 255
    Index(u8),
    /// a true colour, `#rrggbb` in lower case
    True(String),
}

const EN_NAMES: [(&str, u8); 11] = [
    ("red", 1),
    ("yellow", 2),
    ("green", 3),
    ("cyan", 4),
    ("blue", 5),
    ("magenta", 6),
    ("white", 7),
    ("black", 7),
    ("ink", 7),
    ("gray", 8),
    ("grey", 8),
];

/// `/^\d{1,3}$/`: one to three digits → the number.
fn small_number(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 3 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// `/^(\d{1,3})\s*[, ]\s*(\d{1,3})\s*[, ]\s*(\d{1,3})$/`: three numbers with a comma or a space between (and any
/// other white space beside it).
fn three_numbers(s: &str) -> Option<[u32; 3]> {
    let mut out = [0u32; 3];
    let mut rest = s;
    for (i, slot) in out.iter_mut().enumerate() {
        if i > 0 {
            // the separator: white space with one comma in it, or white space with a plain space in it
            let end = rest.find(|c: char| c != ',' && !js::is_ws(c)).unwrap_or(rest.len());
            let (sep, after) = rest.split_at_checked(end)?;
            let commas = sep.matches(',').count();
            if !(commas == 1 || (commas == 0 && sep.contains(' '))) {
                return None;
            }
            rest = after;
        }
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let (digits, after) = rest.split_at_checked(end)?;
        *slot = small_number(digits)?;
        rest = after;
    }
    rest.is_empty().then_some(out)
}

/// `/^#[0-9a-f]{3}$|^#[0-9a-f]{6}$/` → `#rrggbb`.
fn hex_color(s: &str) -> Option<String> {
    let h = s.strip_prefix('#')?;
    if !h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    match h.len() {
        3 => Some(core::iter::once('#').chain(h.chars().flat_map(|c| [c, c])).collect()),
        6 => Some(format!("#{h}")),
        _ => None,
    }
}

/// color-dialog.js `parseColor(text, names)`: what a person typed for a colour, or None when it is not one. Takes
/// 1–255, an English name or a name from `names` (index → the name in the app's language), bylayer / byblock (also
/// "by layer"), `#rgb`, `#rrggbb` and `r,g,b`.
pub fn parse_color(text: &str, names: &[(u8, String)]) -> Option<ColorPick> {
    let s = js::trim(text).to_lowercase();
    if s.is_empty() {
        return None;
    }
    let by = |word: &str| s.strip_prefix("by").is_some_and(|r| js::trim_start(r) == word);
    if by("layer") {
        return Some(ColorPick::ByLayer);
    }
    if by("block") {
        return Some(ColorPick::ByBlock);
    }
    if s.len() <= 3 && s.bytes().all(|b| b.is_ascii_digit()) {
        return small_number(&s).and_then(|n| u8::try_from(n).ok()).filter(|n| *n >= 1).map(ColorPick::Index);
    }
    if let Some(h) = hex_color(&s) {
        return Some(ColorPick::True(h));
    }
    if let Some([r, g, b]) = three_numbers(&s) {
        return (r <= 255 && g <= 255 && b <= 255).then(|| ColorPick::True(format!("#{r:02x}{g:02x}{b:02x}")));
    }
    if let Some((_, n)) = EN_NAMES.iter().find(|(name, _)| *name == s) {
        return Some(ColorPick::Index(*n));
    }
    names.iter().find(|(k, n)| *k >= 1 && n.to_lowercase() == s).map(|(k, _)| ColorPick::Index(*k))
}

/// `s.replace(',', '.').replace(/\s*(mm|%)$/i, '')` → `Number(…)`: a typed lineweight or transparency.
fn typed_number(s: &str) -> f64 {
    let s = s.replacen(',', ".", 1);
    let cut = if s.ends_with('%') {
        s.len().checked_sub(1)
    } else if s.len() >= 2 && s.get(s.len().saturating_sub(2)..).is_some_and(|t| t.eq_ignore_ascii_case("mm")) {
        s.len().checked_sub(2)
    } else {
        None
    };
    js::str_to_number(cut.and_then(|i| s.get(..i)).unwrap_or(&s))
}

/// `parseOverride(doc, key, text, colorNames)`: what a person typed for one of the four values, in the stored form.
///
/// - `None`: it is not one (the reference's `null`).
/// - `Some(None)`: take the override off (`{ value: null }`): a transparency that rounds to 0, since a layer has none
///   of its own.
/// - `Some(Some(v))`: the value — a colour index or `#rrggbb` (ByLayer and ByBlock are not colours of a layer), a
///   loaded linetype's name as the drawing spells it, the standard lineweight nearest to what was typed (0 to 2.11
///   mm), a transparency 1 to 90.
pub fn parse_override(doc: &Doc, key: &str, text: &str, color_names: &[(u8, String)]) -> Option<Option<Value>> {
    let s = js::trim(text);
    if s.is_empty() {
        return None;
    }
    match key {
        "color" => match parse_color(s, color_names)? {
            ColorPick::Index(n) => Some(Some(num(f64::from(n)))),
            ColorPick::True(h) => Some(Some(Value::String(h))),
            ColorPick::ByLayer | ColorPick::ByBlock => None,
        },
        "lt" => linetype_names(doc).into_iter().find(|n| same(n, s)).map(|n| Some(Value::String(n))),
        "lw" | "tr" => {
            let n = typed_number(s);
            if !n.is_finite() || n < 0.0 {
                return None;
            }
            if key == "lw" {
                let (first, last) = (LINEWEIGHTS.first().copied()?, LINEWEIGHTS.last().copied()?);
                if n > last {
                    return None;
                }
                let best = LINEWEIGHTS.iter().fold(first, |b, w| if (w - n).abs() < (b - n).abs() { *w } else { b });
                return Some(Some(num(best)));
            }
            if n > 90.0 {
                return None;
            }
            let r = js::round(n);
            Some(if r == 0.0 { None } else { Some(num(r)) })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    //! The helper cases of the reference's `tests/tools/cadcraft-test/test-vplayer-ovr.mjs`, with its expected values;
    //! the cases it does not have (the colour forms, the edges of the numbers, a damaged `lov`) come from running
    //! 0.14.0's `vplayer-ovr.js` and `color-dialog.js` under node on the same input.
    use super::*;
    use serde_json::json;

    fn vp(v: Value) -> Entity {
        Entity::from_value(&v)
    }
    fn lov(e: &Entity) -> Option<Value> {
        e.extra.get("lov").cloned()
    }
    /// Names in code order: enough for the rows these tests sort.
    fn plain(a: &str, b: &str) -> Ordering {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
    fn names() -> Vec<(u8, String)> {
        ["Red", "Yellow", "Green", "Cyan", "Blue", "Magenta", "Black / white", "Gray", "Light gray"]
            .iter()
            .zip(1u8..)
            .map(|(n, i)| (i, n.to_string()))
            .collect()
    }

    #[test]
    fn set_count_list_and_clear() {
        let base = vp(json!({"id": 1, "type": "viewport", "x": 0, "y": 0, "w": 1, "h": 1, "cx": 0, "cy": 0, "s": 1, "frz": ["A"]}));
        let a = set_override(&base, "FURN", "color", Some(&json!(8)));
        assert_eq!(lov(&base), None, "the old one untouched");
        assert_eq!(lov(&a), Some(json!({"FURN": {"color": 8}})));
        assert_eq!(a.extra.get("frz"), base.extra.get("frz"));
        // four values on one record, the layer name found whatever its case
        let a = set_override(&a, "furn", "lt", Some(&json!("DASHED")));
        let a = set_override(&a, "FURN", "lw", Some(&json!(0.13)));
        let a = set_override(&a, "FURN", "tr", Some(&json!(50)));
        assert_eq!(lov(&a), Some(json!({"FURN": {"color": 8, "lt": "DASHED", "lw": 0.13, "tr": 50}})));
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            (
                count_overrides(&a, None),
                count_overrides(&a, Some(&l(&["furn"]))),
                count_overrides(&a, Some(&l(&["x"]))),
                count_overrides(&a, Some(&[]))
            ),
            (4, 4, 0, 0)
        );
        // rows sorted by layer name
        let rows = overrides_of(&set_override(&a, "B-2", "lw", Some(&json!(0.5))), &plain);
        assert_eq!(rows.iter().map(|r| r.layer.as_str()).collect::<Vec<_>>(), ["B-2", "FURN"]);
        assert_eq!(rows[0].rec, json!({"lw": 0.5}).as_object().cloned().expect("a record"));
        // null takes one value off; an empty record goes, and an empty lov with it
        assert_eq!(lov(&set_override(&a, "FURN", "tr", None)), Some(json!({"FURN": {"color": 8, "lt": "DASHED", "lw": 0.13}})));
        assert_eq!(
            lov(&set_override(&a, "FURN", "tr", Some(&Value::Null))),
            Some(json!({"FURN": {"color": 8, "lt": "DASHED", "lw": 0.13}}))
        );
        let f = set_override(&base, "F", "color", Some(&json!(1)));
        assert_eq!(set_override(&f, "F", "color", None), base);
        // an unknown key does nothing
        assert_eq!(set_override(&base, "F", "bogus", Some(&json!(1))), base);
        // clear some, clear all
        let two = set_override(&a, "B", "color", Some(&json!(1)));
        assert_eq!(lov(&clear_overrides(&two, Some(&l(&["furn"])))), Some(json!({"B": {"color": 1}})));
        assert_eq!(clear_overrides(&a, None), base);
        assert_eq!(clear_overrides(&a, Some(&[])), a, "no layer named: nothing cleared");
        assert_eq!(override_of(&a, "Furn").and_then(|r| r.get("color").cloned()), Some(json!(8)));
        assert_eq!(override_of(&a, "none"), None);
    }

    #[test]
    fn a_damaged_lov_is_read_for_its_records_only() {
        let dirty = vp(json!({"type": "viewport", "x": 0, "y": 0, "w": 1, "h": 1, "cx": 0, "cy": 0, "s": 1,
            "lov": {"": {"color": 1}, "X": 5, "Y": null, "Z": {"color": 2, "junk": 1, "lt": null}, "z": {"tr": 5}, "10": {"lw": 1}}}));
        // Z's colour, z's transparency, 10's lineweight (a null value and a key that is none of the four do not count)
        assert_eq!(count_overrides(&dirty, None), 3);
        // the first record under a name, whatever its case
        assert_eq!(override_of(&dirty, "z"), json!({"color": 2, "junk": 1, "lt": null}).as_object().cloned());
        // a change writes the records back, the number-like name first as a JS object lists it
        let set = set_override(&dirty, "q", "color", Some(&json!(3)));
        assert_eq!(
            serde_json::to_string(&lov(&set)).expect("json"),
            r#"{"10":{"lw":1},"Z":{"color":2,"junk":1,"lt":null},"z":{"tr":5},"q":{"color":3}}"#
        );
        assert_eq!(
            lov(&set_override(&dirty, "Z", "color", None)),
            Some(json!({"10": {"lw": 1}, "Z": {"junk": 1, "lt": null}, "z": {"tr": 5}}))
        );
        // a lov that is not an object holds nothing
        let odd = vp(json!({"type": "viewport", "x": 0, "y": 0, "w": 1, "h": 1, "cx": 0, "cy": 0, "s": 1, "lov": "x"}));
        assert_eq!(lov(&set_override(&odd, "A", "tr", Some(&json!(10)))), Some(json!({"A": {"tr": 10}})));
        assert_eq!(lov(&clear_overrides(&odd, None)), None);
        assert_eq!((count_overrides(&odd, None), overrides_of(&odd, &plain).len()), (0, 0));
    }

    #[test]
    fn a_typed_colour() {
        let n = names();
        let idx = |i: u8| Some(ColorPick::Index(i));
        let rgb = |s: &str| Some(ColorPick::True(s.to_string()));
        for (text, want) in [
            ("gray", idx(8)),
            ("Grey", idx(8)),
            ("#808080", rgb("#808080")),
            ("#ABC", rgb("#aabbcc")),
            ("128,128,128", rgb("#808080")),
            ("128 128 128", rgb("#808080")),
            ("1 , 2,3", rgb("#010203")),
            ("1  2  3", rgb("#010203")),
            ("1\t2\t3", None),
            ("1,,2,3", None),
            ("256,0,0", None),
            ("999,0,0", None),
            ("bylayer", Some(ColorPick::ByLayer)),
            ("By Layer", Some(ColorPick::ByLayer)),
            ("byblock", Some(ColorPick::ByBlock)),
            ("by  block", Some(ColorPick::ByBlock)),
            ("300", None),
            ("0", None),
            ("1", idx(1)),
            ("255", idx(255)),
            ("256", None),
            ("007", idx(7)),
            ("0007", None),
            ("light gray", idx(9)),
            ("LIGHT GRAY", idx(9)),
            ("black / white", idx(7)),
            ("ink", idx(7)),
            ("white", idx(7)),
            ("", None),
            ("  ", None),
            ("#12", None),
            ("#12345g", None),
            ("1,2", None),
            ("1,2,3,4", None),
            (" 5 ", idx(5)),
            ("-1", None),
            ("1.5", None),
            ("\u{661}", None),
            ("red ", idx(1)),
        ] {
            assert_eq!(parse_color(text, &n), want, "{text:?}");
        }
        // a name of the app's language is found only under an index 1 to 255
        assert_eq!(parse_color("zero", &[(0, "Zero".into())]), None);
    }

    #[test]
    fn a_typed_override() {
        let mut d = Doc::new();
        d.load(&json!({ "linetypes": [{ "name": "MyDash", "description": "", "pattern": [1, -1] }] }));
        assert_eq!(
            linetype_names(&d).iter().take(4).map(String::as_str).collect::<Vec<_>>(),
            ["Continuous", "MyDash", "DASHED", "DASHED2"]
        );
        assert_eq!(linetype_names(&d).len(), 26);
        let n = names();
        let p = |k: &str, s: &str| parse_override(&d, k, s, &n);
        let v = |x: Value| Some(Some(x));
        // colours: ByLayer and ByBlock are not colours of a layer
        for (s, want) in [
            ("gray", v(json!(8))),
            ("#808080", v(json!("#808080"))),
            ("128,128,128", v(json!("#808080"))),
            ("7", v(json!(7))),
            ("bylayer", None),
            ("byblock", None),
            ("300", None),
            ("0", None),
            ("", None),
            (" ", None),
        ] {
            assert_eq!(p("color", s), want, "color {s:?}");
        }
        // linetypes that are loaded only, in the drawing's spelling
        for (s, want) in [
            ("dashed", v(json!("DASHED"))),
            ("continuous", v(json!("Continuous"))),
            ("mydash", v(json!("MyDash"))),
            (" HIDDEN2 ", v(json!("HIDDEN2"))),
            ("dashedx2", v(json!("DASHEDX2"))),
            ("nosuch", None),
            ("ByLayer", None),
            ("?", None),
        ] {
            assert_eq!(p("lt", s), want, "lt {s:?}");
        }
        // lineweights snap to the standard ones
        for (s, want) in [
            ("0.13", v(json!(0.13))),
            ("0,13", v(json!(0.13))),
            ("0.5 mm", v(json!(0.5))),
            ("0.3MM", v(json!(0.3))),
            ("0.3 %", v(json!(0.3))),
            (".3", v(json!(0.3))),
            ("2.11", v(json!(2.11))),
            ("0", v(json!(0))),
            ("0.07", v(json!(0.09))),
            ("0.11", v(json!(0.09))),
            ("0.14", v(json!(0.15))),
            ("0.165", v(json!(0.18))),
            ("0.19", v(json!(0.18))),
            ("1e-1", v(json!(0.09))),
            ("1,000", v(json!(1))),
            ("0x1", v(json!(1))),
            ("mm", v(json!(0))),
            ("3", None),
            ("2.12", None),
            ("x", None),
            ("-0.1", None),
            ("Infinity", None),
        ] {
            assert_eq!(p("lw", s), want, "lw {s:?}");
        }
        // transparency 0 to 90, rounded; 0 takes it off
        for (s, want) in [
            ("50", v(json!(50))),
            ("90%", v(json!(90))),
            ("5 %", v(json!(5))),
            ("0.5", v(json!(1))),
            ("49.5", v(json!(50))),
            ("50.4", v(json!(50))),
            ("90", v(json!(90))),
            ("1e1", v(json!(10))),
            ("12mm", v(json!(12))),
            ("0", Some(None)),
            ("0.4", Some(None)),
            ("%", Some(None)),
            ("91", None),
            ("90.4", None),
            ("-1", None),
            ("abc", None),
        ] {
            assert_eq!(p("tr", s), want, "tr {s:?}");
        }
        assert_eq!(p("bogus", "5"), None);
    }

    /// The same `frozen_set(vp).ovr` as from a DWG, and a cache key of its own.
    #[test]
    fn the_walk_reads_them_as_it_reads_a_files() {
        use crate::walk::{frozen_key, frozen_set};
        let base = vp(json!({"type": "viewport", "x": 0, "y": 0, "w": 1, "h": 1, "cx": 0, "cy": 0, "s": 1, "frz": ["A"]}));
        let mut a = base.clone();
        for (k, v) in [("color", json!(8)), ("lt", json!("DASHED")), ("lw", json!(0.13)), ("tr", json!(50))] {
            a = set_override(&a, "FURN", k, Some(&v));
        }
        let reader = vp(json!({"type": "viewport", "x": 0, "y": 0, "w": 1, "h": 1, "cx": 0, "cy": 0, "s": 1, "frz": ["A"],
            "lov": {"FURN": {"color": 8, "lt": "DASHED", "lw": 0.13, "tr": 50}}}));
        assert_eq!(frozen_set(&a), frozen_set(&reader));
        assert_ne!(frozen_key(frozen_set(&a).as_ref()), frozen_key(frozen_set(&base).as_ref()));
    }
}
