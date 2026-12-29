//! view-display.js (MW.486) — per-view display of picked elements or a whole category: halftone (light grey) or
//! see-through (0 to 100). Clean settings and displays, `displayOf`, the element and category edits, counts, pruning,
//! the template's part, the text form, the ink and fill opacity, and the display laid over a plan scene, a section or
//! an elevation (`applyDisplayToScene`, `applyDisplayToView`, `paleItem`). No DOM (the JavaScript 0.17.0
//! `app/view-display.js`).

use std::collections::HashSet;

use serde_json::{Map, Value as J};

use crate::js;
use crate::jsv::{get, is_obj, jnum, js_keys, jstr, num, parse, stringify, to_int32, truthy};
use crate::model_links::FADE_GREY;

const MAX_ENTRIES: usize = 20000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    pub halftone: bool,
    pub see_through: f64,
}
impl Setting {
    pub fn json(&self) -> J {
        let mut m = Map::new();
        m.insert("halftone".into(), J::Bool(self.halftone));
        m.insert("seeThrough".into(), jnum(self.see_through));
        J::Object(m)
    }
}
/// A clean display: both maps keep the order JavaScript gives their keys.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Display {
    pub by_element: Vec<(String, Setting)>,
    pub by_category: Vec<(String, Setting)>,
}
impl Display {
    pub fn json(&self) -> J {
        let mk = |v: &Vec<(String, Setting)>| {
            let mut m = Map::new();
            for (k, s) in v {
                m.insert(k.clone(), s.json());
            }
            J::Object(m)
        };
        let mut m = Map::new();
        m.insert("byElement".into(), mk(&self.by_element));
        m.insert("byCategory".into(), mk(&self.by_category));
        J::Object(m)
    }
    pub fn of_element(&self, k: &str) -> Option<&Setting> {
        self.by_element.iter().find(|x| x.0 == k).map(|x| &x.1)
    }
}
fn ok(k: &str) -> bool {
    !k.is_empty() && js::len16(k) < 80 && k != "__proto__" && k != "constructor" && k != "prototype"
}
/// `cleanSetting(s)`: one setting as kept; None when it is not an object.
pub fn clean_setting(s: Option<&J>) -> Option<Setting> {
    let s = s?;
    if !matches!(s, J::Object(_) | J::Array(_)) {
        return None;
    }
    let halftone = get(s, "halftone") == Some(&J::Bool(true));
    let n = num(get(s, "seeThrough"));
    let see_through = if n.is_finite() { js::max(0.0, js::min(100.0, js::round(n))) } else { 0.0 };
    Some(Setting { halftone, see_through })
}
/// `isNormal(s)`.
pub fn is_normal(s: Option<&Setting>) -> bool {
    s.is_none_or(|s| !s.halftone && (s.see_through == 0.0 || s.see_through.is_nan()))
}
fn clean_map(m: Option<&J>, keep: Option<&dyn Fn(&str) -> bool>, keep_normal: bool) -> Vec<(String, Setting)> {
    let mut out: Vec<(String, Setting)> = Vec::new();
    let m: Map<String, J> = match m {
        Some(J::Object(m)) => m.clone(),
        Some(J::Array(a)) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        _ => return out,
    };
    let mut n = 0;
    for k in js_keys(&m) {
        if !ok(k) || keep.is_some_and(|f| !f(k)) {
            continue;
        }
        let Some(c) = clean_setting(m.get(k)) else { continue };
        if !keep_normal && is_normal(Some(&c)) {
            continue;
        }
        out.push((k.clone(), c));
        n += 1;
        if n >= MAX_ENTRIES {
            break;
        }
    }
    out
}
/// `cleanDisplay(x)`.
pub fn clean_display(x: Option<&J>) -> Display {
    Display {
        by_element: clean_map(x.and_then(|v| get(v, "byElement")), None, true),
        by_category: clean_map(x.and_then(|v| get(v, "byCategory")), None, false),
    }
}
/// `isEmptyDisplay(d)`.
pub fn is_empty_display(d: Option<&J>) -> bool {
    let n = |k: &str| match d.and_then(|v| get(v, k)) {
        Some(J::Object(m)) => m.len(),
        Some(J::Array(a)) => a.len(),
        Some(J::String(t)) => js::len16(t),
        _ => 0,
    };
    n("byElement") == 0 && n("byCategory") == 0
}
fn own<'a>(m: Option<&'a J>, k: &str) -> Option<&'a J> {
    m.and_then(|v| get(v, k))
}
fn setting_of(v: Option<&J>) -> Option<Setting> {
    // a stored setting read back as it is (not cleaned): halftone truthy, seeThrough as a number
    let v = v?;
    Some(Setting { halftone: truthy(get(v, "halftone")), see_through: num(get(v, "seeThrough")) })
}
/// `displayOf(d, guid, category)`: the element's own setting wins over its category's; None = draws normal.
pub fn display_of(d: Option<&J>, guid: &str, category: Option<&str>) -> Option<Setting> {
    let e = own(d.and_then(|v| get(v, "byElement")), guid);
    let s = match e {
        Some(x) if truthy(Some(x)) => Some(x),
        _ => match category {
            Some(c) if !c.is_empty() => own(d.and_then(|v| get(v, "byCategory")), c).filter(|x| !x.is_null()),
            _ => None,
        },
    };
    let st = setting_of(s)?;
    if is_normal(Some(&st)) { None } else { Some(Setting { halftone: st.halftone, see_through: f64::from(to_int32(st.see_through)) }) }
}
/// `setElements(d, guids, setting)`: null setting = Back to normal (draws full even under a see-through category).
pub fn set_elements(d: Option<&J>, guids: &[&str], setting: Option<&J>) -> Display {
    let mut out = clean_display(d);
    let c = clean_setting(setting).unwrap_or(Setting { halftone: false, see_through: 0.0 });
    for g in guids {
        if ok(g) {
            match out.by_element.iter_mut().find(|x| x.0 == *g) {
                Some(slot) => slot.1 = c,
                None => out.by_element.push((g.to_string(), c)),
            }
        }
    }
    out.by_element = reorder(out.by_element);
    out
}
fn reorder(v: Vec<(String, Setting)>) -> Vec<(String, Setting)> {
    let mut m = Map::new();
    for (k, s) in &v {
        m.insert(k.clone(), s.json());
    }
    js_keys(&m).into_iter().filter_map(|k| v.iter().find(|x| &x.0 == k).cloned()).collect()
}
/// `clearElements(d, guids)`: their own settings go; the category's applies again.
pub fn clear_elements(d: Option<&J>, guids: &[&str]) -> Display {
    let mut out = clean_display(d);
    out.by_element.retain(|x| !guids.contains(&x.0.as_str()));
    out
}
/// `clearAllElements(d)`.
pub fn clear_all_elements(d: Option<&J>) -> Display {
    Display { by_element: Vec::new(), by_category: clean_display(d).by_category }
}
/// `setCategory(d, category, setting)`.
pub fn set_category(d: Option<&J>, category: &str, setting: Option<&J>) -> Display {
    let mut out = clean_display(d);
    let c = clean_setting(setting);
    if !ok(category) {
        return out;
    }
    out.by_category.retain(|x| x.0 != category);
    if let Some(c) = c.filter(|c| !is_normal(Some(c))) {
        out.by_category.push((category.to_string(), c));
        out.by_category = reorder(out.by_category);
    }
    out
}
/// `countElements(d, live)`: how many elements have a setting (only those in `live`, when given).
pub fn count_elements(d: Option<&J>, live: Option<&HashSet<String>>) -> usize {
    let m: Map<String, J> = match d.and_then(|v| get(v, "byElement")) {
        Some(J::Object(m)) => m.clone(),
        Some(J::Array(a)) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        _ => return 0,
    };
    m.iter().filter(|(k, v)| live.is_none_or(|l| l.contains(k.as_str())) && !is_normal(setting_of(Some(v)).as_ref())).count()
}
/// `pruneDisplay(d, live)`: the display without elements that no longer exist.
pub fn prune_display(d: Option<&J>, live: Option<&HashSet<String>>) -> Display {
    let mut out = clean_display(d);
    out.by_element.retain(|x| live.is_none_or(|l| l.contains(&x.0)));
    out
}
/// `templateDisplay(d)`: the part a view template carries: categories only.
pub fn template_display(d: Option<&J>) -> Display {
    Display { by_element: Vec::new(), by_category: clean_map(d.and_then(|v| get(v, "byCategory")), None, false) }
}
/// `serializeDisplay(d)`: '' or the JSON text.
pub fn serialize_display(d: Option<&J>) -> String {
    let c = clean_display(d);
    if c.by_element.is_empty() && c.by_category.is_empty() { String::new() } else { stringify(&c.json()) }
}
/// `parseDisplay(text)`.
pub fn parse_display(text: Option<&str>) -> Display {
    let t = text.filter(|s| !s.is_empty()).unwrap_or("null");
    match parse(t) {
        Some(v) => clean_display(Some(&v)),
        None => clean_display(None),
    }
}
/// `halftoneColor(setting, base)`: the shared "Model faded" grey when halftone, else the base colour.
pub fn halftone_color<'a>(setting: Option<&Setting>, base: &'a str) -> &'a str {
    if setting.is_some_and(|s| s.halftone) { FADE_GREY } else { base }
}
/// `fillAlpha(setting)`: 0 to 1 opacity of a fill (see-through 30 = 0.7).
pub fn fill_alpha(setting: Option<&Setting>) -> f64 {
    match setting {
        Some(s) => 1.0 - f64::from(to_int32(s.see_through)) / 100.0,
        None => 1.0,
    }
}
/// `paleHex(hex, a)`: a '#rrggbb' mixed toward white by opacity a. Anything else is returned as it is.
pub fn pale_hex(hex: &J, a: f64) -> J {
    let s = match hex {
        J::String(s) => s.as_str(),
        _ => return hex.clone(),
    };
    let b = s.as_bytes();
    if !(b.len() == 7 && b[0] == b'#' && b[1..].iter().all(u8::is_ascii_hexdigit)) {
        return hex.clone();
    }
    let mut out = String::from("#");
    for i in [1usize, 3, 5] {
        let c = i64::from_str_radix(&s[i..i + 2], 16).unwrap_or(0) as f64;
        let v = js::round(255.0 - (255.0 - c) * a);
        let t = if v.is_nan() {
            "NaN".to_string()
        } else if v.is_infinite() {
            if v > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() }
        } else {
            let n = v as i64;
            if n < 0 { format!("-{:x}", -n) } else { format!("{n:x}") }
        };
        if t.len() < 2 {
            out.push('0');
        }
        out.push_str(&t);
    }
    jstr(&out)
}
/// `paleItem(it, ht, alpha)`: one drawing item of a cut face in a cut's halftone and see-through.
pub fn pale_item(it: &J, ht: bool, alpha: Option<f64>) -> J {
    let a = alpha.unwrap_or(1.0);
    let t = get(it, "t").and_then(J::as_str).unwrap_or("");
    if (!ht && a == 1.0) || (t != "fill" && t != "line") {
        return it.clone();
    }
    let color = get(it, "color");
    if !truthy(color) && get(it, "g").is_some_and(|g| g.as_f64() == Some(1.0)) {
        return it.clone();
    }
    let mut o: Map<String, J> = it.as_object().cloned().unwrap_or_default();
    let c = if ht { Some(jstr(FADE_GREY)) } else { color.filter(|c| truthy(Some(c))).cloned() };
    if let Some(c) = c {
        o.insert("color".into(), pale_hex(&c, a));
    } else {
        let g = match get(it, "g") {
            None | Some(J::Null) => 0.0,
            other => num(other),
        };
        o.insert("g".into(), jnum(1.0 - (1.0 - g) * a));
    }
    J::Object(o)
}

/// `applyDisplayToScene(scene, d, who)`: a NEW scene with the view's display applied. `who(item)` → (guid, category).
pub fn apply_display_to_scene(scene: &J, d: Option<&J>, who: &dyn Fn(&J) -> Option<(String, String)>) -> J {
    if !is_obj(Some(scene)) || is_empty_display(d) {
        return scene.clone();
    }
    let mark = |x: &J| -> J {
        if !is_obj(Some(x)) || truthy(get(x, "mark")) || truthy(get(x, "callout")) {
            return x.clone();
        }
        let s = who(x).and_then(|(g, c)| display_of(d, &g, Some(&c)));
        match s {
            Some(s) => {
                let mut o = x.as_object().cloned().unwrap_or_default();
                o.shift_remove("ht");
                o.shift_remove("seeAlpha");
                if s.halftone {
                    o.insert("ht".into(), J::Bool(true));
                }
                if s.see_through != 0.0 {
                    o.insert("seeAlpha".into(), jnum(fill_alpha(Some(&s))));
                }
                J::Object(o)
            }
            None => x.clone(),
        }
    };
    let mut out = scene.as_object().cloned().unwrap_or_default();
    for k in ["walls", "through", "cut", "below", "above", "symbols"] {
        if let Some(J::Array(a)) = get(scene, k) {
            out.insert(k.into(), J::Array(a.iter().map(&mark).collect()));
        }
    }
    J::Object(out)
}
/// `applyDisplayToView(view, d, who)`: a section or elevation with the display applied. `who(key)` → (guid, category).
pub fn apply_display_to_view(view: &J, d: Option<&J>, who: &dyn Fn(&J) -> Option<(String, String)>) -> J {
    if !is_obj(Some(view)) || is_empty_display(d) || !(truthy(get(view, "lines")) || truthy(get(view, "cuts"))) {
        return view.clone();
    }
    let of = |key: Option<&J>| -> Option<Setting> {
        match key {
            None | Some(J::Null) => None,
            Some(k) => who(k).and_then(|(g, c)| display_of(d, &g, Some(&c))),
        }
    };
    let (mut set, mut plain) = (Vec::new(), Vec::new());
    if let Some(J::Array(lines)) = get(view, "lines") {
        for l in lines {
            let g = |i: usize| match l {
                J::Array(a) => a.get(i).cloned(),
                _ => None,
            };
            let Some(s) = of(g(4).as_ref()) else {
                plain.push(l.clone());
                continue;
            };
            let a = fill_alpha(Some(&s));
            let shade = match g(5) {
                None | Some(J::Null) => 1.0,
                other => num(other.as_ref()),
            } * a;
            if !(shade > 0.0) {
                continue;
            }
            let mut v: Vec<J> = (0..5).map(|i| g(i).unwrap_or(J::Null)).collect();
            v.push(jnum(shade));
            if s.halftone {
                v.push(J::from(1));
            }
            set.push(J::Array(v));
        }
    }
    let cuts: Vec<J> = match get(view, "cuts") {
        Some(J::Array(cs)) => cs
            .iter()
            .map(|c| match of(get(c, "key")) {
                Some(s) => {
                    let mut o = c.as_object().cloned().unwrap_or_default();
                    o.shift_remove("ht");
                    o.shift_remove("seeAlpha");
                    if s.halftone {
                        o.insert("ht".into(), J::Bool(true));
                    }
                    if s.see_through != 0.0 {
                        o.insert("seeAlpha".into(), jnum(fill_alpha(Some(&s))));
                    }
                    J::Object(o)
                }
                None => c.clone(),
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut out = view.as_object().cloned().unwrap_or_default();
    set.extend(plain);
    out.insert("lines".into(), J::Array(set));
    out.insert("cuts".into(), J::Array(cuts));
    if let Some(J::Array(f)) = get(view, "faces") {
        out.insert("faces".into(), J::Array(f.iter().filter(|x| of(get(x, "key")).is_none()).cloned().collect()));
    }
    J::Object(out)
}
