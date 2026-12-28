//! drawing-units.js (0.14 MW.256): the unit a drawing and Measure show lengths in. DOM-free. Everything stays
//! millimeters; only the words change (`display-units.js` `fmtShop`).
//!
//!   units = { unit: 'mm' | 'in' | 'ftin', style?: 'fraction', step?: 2..64, dual?: true }
//!
//! `drawing.units` is the choice for every sheet of a drawing (absent = millimeters); a dimension's own `units`
//! replaces it for that dimension. part.measureUnits / assembly.measureUnits is Measure's choice. `dual` adds the
//! other unit in square brackets (inches beside millimeters, millimeters beside inches).

use crate::display_units::{FRACTION_STEPS, INCH, fmt_shop, on_step};
use crate::js;
use crate::jv;
use serde_json::Value;

pub use crate::display_units::FRACTION_STEPS as STEPS;

/// The choices a person is offered (0.15 MW.745: a sheet takes decimal feet too, and a unit of one's own).
pub const CHOICES: [&str; 7] = ["mm", "cm", "m", "ft", "in", "infrac", "ftin"];
/// `MEASURE_CHOICES`.
pub const MEASURE_CHOICES: [&str; 7] = ["mm", "cm", "m", "ft", "in", "infrac", "ftin"];
/// `PICK_MM`: millimeters in one of the plain decimal units beside millimeters.
pub const PICK_MM: [(&str, f64); 3] = [("cm", 10.0), ("m", 1000.0), ("ft", 304.8)];
/// `OWN_MM`: the range of millimeters in one of a unit of one's own.
pub const OWN_MM: [f64; 2] = [0.001, 1e6];

/// A unit the person named: `{ name, mark, mm (millimeters in one) }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub name: String,
    pub mark: String,
    pub mm: f64,
}

/// A saved units object (checked and tidied by [`read_units`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Units {
    pub unit: String,
    pub style: Option<String>,
    pub step: Option<u32>,
    pub dual: bool,
    /// 0.15 MW.745: the named unit of `unit: 'own'`.
    pub own: Option<Own>,
    /// 0.15 MW.620: decimal places kept with the part's unit (only read for a part, `metric`).
    pub places: Option<u32>,
}

impl Units {
    /// Plain millimeters.
    pub fn mm() -> Units {
        Units { unit: "mm".into(), style: None, step: None, dual: false, own: None, places: None }
    }
    /// The object as the JS holds it: `{ unit, name?, mark?, mm?, style?, step?, dual?, places? }`.
    pub fn to_json(&self) -> Value {
        let mut o = jv::obj(vec![("unit", self.unit.as_str().into())]);
        if let Some(w) = &self.own {
            jv::set(&mut o, "name", w.name.as_str().into());
            jv::set(&mut o, "mark", w.mark.as_str().into());
            jv::set(&mut o, "mm", jv::num(w.mm));
        }
        if let Some(s) = &self.style {
            jv::set(&mut o, "style", s.as_str().into());
        }
        if let Some(s) = self.step {
            jv::set(&mut o, "step", Value::from(s));
        }
        if self.dual {
            jv::set(&mut o, "dual", true.into());
        }
        if let Some(p) = self.places {
            jv::set(&mut o, "places", Value::from(p));
        }
        o
    }
}

/// `perOf(u)`: millimeters in one of a plain decimal unit, else 0 (millimeters, inches, feet and inches).
pub fn per_of(u: Option<&Units>) -> f64 {
    match u {
        None => 0.0,
        Some(u) if u.unit == "own" => {
            let mm = u.own.as_ref().map_or(0.0, |o| o.mm);
            if mm.is_nan() { 0.0 } else { mm }
        }
        Some(u) => PICK_MM.iter().find(|(k, _)| *k == u.unit).map_or(0.0, |(_, v)| *v),
    }
}
/// `isMetricPick(u)`.
pub fn is_metric_pick(u: Option<&Units>) -> bool {
    per_of(u) > 0.0
}
/// `markFor(u)`: the unit's mark.
pub fn mark_for(u: Option<&Units>) -> String {
    match u {
        None => "mm".into(),
        Some(u) if u.unit == "own" => u.own.as_ref().map_or_else(String::new, |o| o.mark.clone()),
        Some(u) => u.unit.clone(),
    }
}

/// `readOwnUnit(v)`: a named unit checked and tidied → `{ name, mark, mm }`, or none.
pub fn read_own_unit(v: Option<&Value>) -> Option<Own> {
    let v = v.filter(|v| v.is_object())?;
    let clean = |x: Option<&Value>, n: usize| -> String {
        match x.and_then(Value::as_str) {
            Some(s) => {
                let t: String = s.chars().filter(|c| !(*c <= '\u{1f}' || *c == '<' || *c == '>')).collect();
                js::slice16(js::trim(&t), n)
            }
            None => String::new(),
        }
    };
    let name = clean(v.get("name"), 24);
    let mark = clean(v.get("mark"), 8);
    let mm = number_of(v.get("mm"));
    if !name.is_empty() && !mark.is_empty() && mm >= OWN_MM[0] && mm <= OWN_MM[1] { Some(Own { name, mark, mm }) } else { None }
}
/// JS `Number(x)` of a JSON value.
fn number_of(x: Option<&Value>) -> f64 {
    match x {
        None | Some(Value::Null) => {
            if x.is_none() {
                f64::NAN
            } else {
                0.0
            }
        }
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::String(s)) => js::str_num(s),
        Some(other) => jv::as_num(Some(other)).unwrap_or(f64::NAN),
    }
}

/// `readUnits(v)`: a saved units object checked and tidied → a new object, or none when it is not one.
pub fn read_units(v: Option<&Value>) -> Option<Units> {
    read_units_with(v, false)
}
/// `readUnits(v, metric)`: with `metric` the decimal places of the part's unit count too (never a drawing's).
pub fn read_units_with(v: Option<&Value>, metric: bool) -> Option<Units> {
    let v = v?;
    let o = v.as_object()?;
    let unit = o.get("unit").and_then(Value::as_str)?;
    if !matches!(unit, "mm" | "cm" | "m" | "ft" | "in" | "ftin" | "own") {
        return None;
    }
    if let Some(style) = o.get("style")
        && !matches!(style.as_str(), Some("decimal" | "fraction"))
    {
        return None;
    }
    let mut step_out: Option<u32> = None;
    if let Some(step) = o.get("step") {
        let n = step.as_f64()?;
        if !n.is_finite() || n.fract() != 0.0 {
            return None;
        }
        let n = js::idx(n)?;
        let n = u32::try_from(n).ok()?;
        if !FRACTION_STEPS.contains(&n) {
            return None;
        }
        step_out = Some(n);
    }
    let own = if unit == "own" { Some(read_own_unit(Some(v))?) } else { None };
    let mut out = Units { unit: unit.to_string(), style: None, step: None, dual: false, own, places: None };
    if (unit == "in" || unit == "ftin") && o.get("style").and_then(Value::as_str) == Some("fraction") {
        out.style = Some("fraction".into());
        out.step = Some(step_out.unwrap_or(16));
    }
    if o.get("dual") == Some(&Value::Bool(true)) {
        out.dual = true;
    }
    if metric && let Some(p) = jv::int(o.get("places")).filter(|p| *p >= 0.0 && *p <= 4.0) {
        out.places = Some(p as u32);
    }
    Some(out)
}

/// `isInch(u)`.
pub fn is_inch(u: Option<&Units>) -> bool {
    u.is_some_and(|u| u.unit == "in" || u.unit == "ftin")
}

fn is_fraction(u: Option<&Units>) -> bool {
    is_inch(u) && u.is_some_and(|u| u.style.as_deref() == Some("fraction"))
}

/// `choiceOf(u)`.
pub fn choice_of(u: Option<&Units>) -> &'static str {
    match u {
        None => "mm",
        Some(u) if u.unit == "mm" => "mm",
        Some(u) if per_of(Some(u)) != 0.0 || u.unit == "own" => match u.unit.as_str() {
            "cm" => "cm",
            "m" => "m",
            "ft" => "ft",
            _ => "own",
        },
        Some(u) if u.unit == "ftin" => "ftin",
        Some(u) if u.style.as_deref() == Some("fraction") => "infrac",
        Some(_) => "in",
    }
}

/// `unitsFor(choice, step, dual)`.
pub fn units_for(choice: &str, step: u32, dual: bool) -> Units {
    units_for_own(choice, step, dual, None)
}
/// `unitsFor(choice, step, dual, own)`: with a unit of one's own for the choice 'own'.
pub fn units_for_own(choice: &str, step: u32, dual: bool, own: Option<&Value>) -> Units {
    let mk = |unit: &str, style: Option<&str>, step: Option<u32>, own: Option<Own>| Units {
        unit: unit.into(),
        style: style.map(str::to_string),
        step,
        dual: false,
        own,
        places: None,
    };
    let mut u = if choice == "own" && read_own_unit(own).is_some() {
        mk("own", None, None, read_own_unit(own))
    } else if PICK_MM.iter().any(|(k, _)| *k == choice) {
        mk(choice, None, None, None)
    } else {
        match choice {
            "in" => mk("in", None, None, None),
            "infrac" => mk("in", Some("fraction"), Some(step), None),
            "ftin" => mk("ftin", Some("fraction"), Some(step), None),
            _ => Units::mm(),
        }
    };
    if dual {
        u.dual = true;
    }
    u
}

/// `plain(u)`: plain millimeters, as every drawing was before: none; else the units.
pub fn plain(u: Option<&Units>) -> Option<Units> {
    match u {
        Some(u) if u.unit != "mm" || u.dual => Some(u.clone()),
        _ => None,
    }
}

/// Is a raw units value something other than plain millimeters? (The JS `plain` on a stored object.)
fn plain_value(v: Option<&Value>) -> bool {
    let Some(Value::Object(o)) = v else { return false };
    let unit = o.get("unit").and_then(Value::as_str).unwrap_or("mm");
    unit != "mm" || o.get("dual") == Some(&Value::Bool(true))
}
fn unit_is(v: Option<&Value>, names: &[&str]) -> bool {
    v.and_then(|u| u.get("unit")).and_then(Value::as_str).is_some_and(|s| names.contains(&s))
}

/// `drawingUsesUnits(d)`: does this drawing show anything other than plain millimeters?
pub fn drawing_uses_units(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    if plain_value(d.get("units")) {
        return true;
    }
    jv::arr(d.get("dims")).iter().any(|m| plain_value(m.get("units")))
}
fn uses_pick(d: Option<&Value>, names: &[&str]) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    unit_is(d.get("units"), names)
        || jv::arr(d.get("dims")).iter().any(|m| unit_is(m.get("units"), names))
        || jv::arr(d.get("sheets"))
            .iter()
            .any(|s| unit_is(s.get("units"), names) || jv::arr(s.get("dims")).iter().any(|m| unit_is(m.get("units"), names)))
}
/// `drawingUsesMetric(d)`: centimeters or meters on a sheet or a dimension?
pub fn drawing_uses_metric(d: Option<&Value>) -> bool {
    uses_pick(d, &["cm", "m"])
}
/// `drawingUsesFeetOwn(d)`: decimal feet or a named unit on a sheet or a dimension?
pub fn drawing_uses_feet_own(d: Option<&Value>) -> bool {
    uses_pick(d, &["ft", "own"])
}

/// The result of [`units_of_dim`].
#[derive(Clone, Debug)]
pub struct DimUnits {
    /// The units to draw with; none = plain millimeters.
    pub units: Option<Units>,
    /// Its unit is not the sheet's family: say which.
    pub mark: bool,
}

/// `unitsOfDim(drawing, m)`: a dimension's units → { units (none = plain millimeters), mark }.
pub fn units_of_dim(drawing: Option<&Value>, m: Option<&Value>) -> DimUnits {
    let sheet = drawing.and_then(|d| read_units(d.get("units")));
    let own = m.and_then(|x| read_units(x.get("units")));
    let u = own.clone().or_else(|| sheet.clone());
    let family =
        |x: Option<&Units>| -> String { if is_inch(x) { "in".into() } else { x.map_or_else(|| "mm".to_string(), |u| u.unit.clone()) } };
    let mark = own.is_some() && family(own.as_ref()) != family(sheet.as_ref());
    if mark { DimUnits { units: u, mark: true } } else { DimUnits { units: plain(u.as_ref()), mark: false } }
}

fn mm_words(mm: f64, dec: Option<u32>) -> String {
    fmt_shop(mm, "mm", "decimal", None, dec)
}
fn in_words(mm: f64, u: &Units, dec: Option<u32>) -> String {
    fmt_shop(mm, &u.unit, u.style.as_deref().unwrap_or("decimal"), u.step, dec)
}

/// The options of [`figure`].
#[derive(Clone, Copy, Debug, Default)]
pub struct FigureOpts<'a> {
    /// The dimension's own decimals.
    pub dec: Option<u32>,
    /// A sign in front: 'R', 'Ø'.
    pub sym: &'a str,
    /// Say the unit of a bare number.
    pub mark: bool,
    /// A fraction may not round it (used under a tolerance).
    pub exact: bool,
}

/// `pickWords(mm, u, dec)`: a figure in cm, m, ft or a unit of one's own: the dimension's decimals, else trimmed.
pub fn pick_words(mm: f64, u: &Units, dec: Option<u32>) -> String {
    let v = mm / per_of(Some(u));
    let s = match dec {
        Some(d) => js::to_fixed(v, d as usize),
        None => {
            let dp = match u.unit.as_str() {
                "cm" => 3,
                "m" => 5,
                _ => 4,
            };
            js::num_str(js::fixed_num(v, dp))
        }
    };
    // /^-[0.]+$/
    if s.starts_with('-') && s.len() > 1 && s[1..].chars().all(|c| c == '0' || c == '.') { s[1..].to_string() } else { s }
}

/// `figure(mm, u, opts)`: one length as a figure, e.g. "Ø0.500 [Ø12.7]".
pub fn figure(mm: f64, u: Option<&Units>, o: FigureOpts) -> String {
    let sym = o.sym;
    if per_of(u) != 0.0
        && let Some(x) = u
    {
        let main = format!("{sym}{}{}", pick_words(mm, x, o.dec), if o.mark { format!(" {}", mark_for(u)) } else { String::new() });
        return if x.dual { format!("{main} [{sym}{}]", fmt_shop(mm, "in", "decimal", None, None)) } else { main };
    }
    if !is_inch(u) {
        let mut main = format!("{sym}{}", mm_words(mm, o.dec));
        if o.mark {
            main.push_str(" mm");
        }
        if u.is_some_and(|x| x.dual) {
            return format!("{main} [{sym}{}]", fmt_shop(mm, "in", "decimal", None, None));
        }
        return main;
    }
    let mut words = if is_fraction(u) && o.exact && !on_step(mm, u.and_then(|x| x.step).unwrap_or(16)) {
        let unit = u.map(|x| x.unit.as_str()).unwrap_or("in");
        format!("{}{}", fmt_shop(mm, unit, "decimal", None, Some(4)), if unit == "in" { "\"" } else { "" })
    } else if let Some(x) = u {
        in_words(mm, x, o.dec)
    } else {
        String::new()
    };
    if o.mark && !is_fraction(u) {
        words.push('"');
    }
    if u.is_some_and(|x| x.dual) { format!("{sym}{words} [{sym}{}]", mm_words(mm, None)) } else { format!("{sym}{words}") }
}

/// `noLeadZero(text)`: ASME writes an inch figure below one with no zero before the mark: "0.500" → ".500", "-0.25" → "-.25".
pub fn no_lead_zero(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    // /(^|[^0-9.])0\.(?=[0-9])/g
    while i < c.len() {
        let try_at = |p: usize| p + 2 < c.len() && c[p] == '0' && c[p + 1] == '.' && c[p + 2].is_ascii_digit();
        if i == 0 && try_at(0) {
            out.push('.');
            i += 2;
            continue;
        }
        if !(c[i].is_ascii_digit() || c[i] == '.') && i + 1 < c.len() && try_at(i + 1) {
            out.push(c[i]);
            out.push('.');
            i += 3;
            continue;
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// How a drawing writes its figures (MW.385).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Text level in a break of the line.
    pub level: bool,
    /// A comma for the decimal mark.
    pub comma: bool,
    /// No zeros after the mark.
    pub trim: bool,
    /// No zero before the mark in inches.
    pub asme: bool,
}

/// `dimRules(d, appLang)`: how a drawing writes its figures.
pub fn dim_rules(d: Option<&Value>, app_lang: &str) -> Rules {
    let d = d.filter(|d| jv::truthy(Some(d)));
    let get = |k: &str| d.and_then(|d| d.get(k));
    let asme = jv::is_str(get("standard"), "asme");
    let level = if jv::truthy(get("dimText")) { jv::is_str(get("dimText"), "level") } else { asme };
    let lang = if jv::truthy(get("language")) { js::string_of(get("language")) } else { app_lang.to_string() };
    Rules {
        level,
        comma: jv::is_str(get("decimal"), "comma") || (jv::is_str(get("decimal"), "lang") && comma_lang(&lang)),
        trim: jv::is_str(get("zeros"), "trim"),
        asme,
    }
}

/// `commaLang(code)`: does this language write a comma for the decimal mark? (ICU's number patterns for the language tags.)
pub fn comma_lang(code: &str) -> bool {
    if code.contains('_') {
        return false;
    }
    let tag = code.to_string();
    let mut parts = tag.split('-');
    let lang = parts.next().unwrap_or("").to_ascii_lowercase();
    let region = parts.find(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic())).map(str::to_ascii_uppercase);
    if lang.is_empty() || !lang.chars().all(|c| c.is_ascii_alphabetic()) || lang.len() < 2 || lang.len() > 3 {
        return false;
    }
    const COMMA: [&str; 50] = [
        "af", "az", "be", "bg", "bs", "ca", "cs", "da", "de", "el", "es", "et", "eu", "fi", "fo", "fr", "gl", "hr", "hu", "hy", "id", "is",
        "it", "ka", "kk", "kl", "lt", "lv", "mk", "nb", "nl", "nn", "no", "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv", "tr", "uk",
        "uz", "vi", "ky", "lo", "lb", "tk",
    ];
    // regions whose usage differs from the language's own
    const POINT_REGIONS: [(&str, &str); 7] =
        [("es", "MX"), ("es", "US"), ("es", "PR"), ("es", "DO"), ("es", "GT"), ("de", "CH"), ("it", "CH")];
    const COMMA_REGIONS: [(&str, &str); 1] = [("en", "ZA")];
    let base = COMMA.contains(&lang.as_str());
    match region.as_deref() {
        Some(r) if POINT_REGIONS.iter().any(|(l, rr)| *l == lang && *rr == r) => false,
        Some(r) if COMMA_REGIONS.iter().any(|(l, rr)| *l == lang && *rr == r) => true,
        _ => base,
    }
}

/// `styleFigure(text, rules, inch)`: a figure written by those rules. Only digits next to a point change.
pub fn style_figure(text: &str, rules: Option<&Rules>, inch: bool) -> String {
    let mut s = text.to_string();
    let Some(r) = rules else { return s };
    if r.trim {
        s = trim_zeros(&s);
    }
    if r.asme && inch {
        s = no_lead_zero(&s);
    }
    if r.comma {
        s = commas(&s);
    }
    s
}
fn trim_zeros(s: &str) -> String {
    // s.replace(/(\d*\.\d*?)0+(?![\d])/g, '$1').replace(/(\d)\.(?![\d])/g, '$1')
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j < n && c[j].is_ascii_digit() {
            j += 1;
        }
        let mut hit: Option<(usize, usize)> = None;
        if j < n && c[j] == '.' {
            let mut p = j + 1;
            loop {
                let mut z = p;
                while z < n && c[z] == '0' {
                    z += 1;
                }
                if z > p && !(z < n && c[z].is_ascii_digit()) {
                    hit = Some((p, z));
                    break;
                }
                if p < n && c[p].is_ascii_digit() {
                    p += 1;
                } else {
                    break;
                }
            }
        }
        match hit {
            Some((p, z)) => {
                out.extend(&c[i..p]);
                i = z;
            }
            None => {
                out.push(c[i]);
                i += 1;
            }
        }
    }
    let c: Vec<char> = out.chars().collect();
    let mut o2 = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() && i + 1 < c.len() && c[i + 1] == '.' && !(i + 2 < c.len() && c[i + 2].is_ascii_digit()) {
            o2.push(c[i]);
            i += 2;
        } else {
            o2.push(c[i]);
            i += 1;
        }
    }
    o2
}
fn commas(s: &str) -> String {
    // s.replace(/(\d)\.(?=\d)/g, '$1,').replace(/(^|[^\d.,])\.(?=\d)/g, '$1,')
    let c: Vec<char> = s.chars().collect();
    let mut a = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() && i + 2 < c.len() && c[i + 1] == '.' && c[i + 2].is_ascii_digit() {
            a.push(c[i]);
            a.push(',');
            i += 2;
        } else {
            a.push(c[i]);
            i += 1;
        }
    }
    let c: Vec<char> = a.chars().collect();
    let mut b = String::new();
    let mut i = 0;
    let dot_digit = |p: usize| p + 1 < c.len() && c[p] == '.' && c[p + 1].is_ascii_digit();
    while i < c.len() {
        if i == 0 && dot_digit(0) {
            b.push(',');
            i += 1;
            continue;
        }
        if !(c[i].is_ascii_digit() || c[i] == '.' || c[i] == ',') && dot_digit(i + 1) {
            b.push(c[i]);
            b.push(',');
            i += 2;
            continue;
        }
        b.push(c[i]);
        i += 1;
    }
    b
}

fn is_zero(s: &str) -> bool {
    !s.chars().any(|c| ('1'..='9').contains(&c))
}

/// `tolInch(mm)`: a tolerance or a limit in inches: four decimals, three when the fourth is a zero, more when it
/// would read zero.
fn tol_inch(mm: f64) -> String {
    let v = mm / INCH;
    let mut s = js::to_fixed(v, 4);
    if mm.abs() > 1e-9 && is_zero(&s) {
        s = js::to_fixed(v, 6);
    }
    // /\.\d{3}0$/
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    if n >= 5
        && chars.get(n.saturating_sub(5)) == Some(&'.')
        && chars.get(n.saturating_sub(1)) == Some(&'0')
        && chars.get(n.saturating_sub(2)).is_some_and(|c| c.is_ascii_digit())
        && chars.get(n.saturating_sub(3)).is_some_and(|c| c.is_ascii_digit())
        && chars.get(n.saturating_sub(4)).is_some_and(|c| c.is_ascii_digit())
    {
        s = chars.get(..n.saturating_sub(1)).unwrap_or(&[]).iter().collect();
    }
    s
}

fn trim4(v: f64) -> String {
    js::num_str(js::fixed_num(v, 4) + 0.0)
}

/// `tolWords(mm, u, { signed })`: a size tolerance (always decimal, also beside fractions) → [primary words, words
/// of the other unit or none].
pub fn tol_words(mm: f64, u: Option<&Units>, signed: bool) -> (String, Option<String>) {
    let sign = if signed && mm > 5e-7 { "+" } else { "" };
    let zero = mm.abs() < 5e-7;
    let inch = if zero { "0".to_string() } else { format!("{sign}{}{}", tol_inch(mm), if is_fraction(u) { "\"" } else { "" }) };
    let metric = if zero { "0".to_string() } else { format!("{sign}{}", trim4(if per_of(u) != 0.0 { mm / per_of(u) } else { mm })) };
    let dual = u.is_some_and(|x| x.dual);
    if is_inch(u) { (inch, if dual { Some(metric) } else { None }) } else { (metric, if dual { Some(inch) } else { None }) }
}

/// `limitWords(hi, lo, u, sym)`: the two limits of a toleranced size → [upper, lower], each with the other unit in
/// brackets when dual.
pub fn limit_words(hi: f64, lo: f64, u: Option<&Units>, sym: &str) -> Vec<String> {
    let mut a = tol_inch(hi);
    let mut b = tol_inch(lo);
    let decs = |s: &str| s.split_once('.').map(|(_, f)| f.chars().count()).unwrap_or(0);
    let n = decs(&a).max(decs(&b));
    a = format!("{}{}", js::to_fixed(hi / INCH, n), if is_fraction(u) { "\"" } else { "" });
    b = format!("{}{}", js::to_fixed(lo / INCH, n), if is_fraction(u) { "\"" } else { "" });
    let inch = [a, b];
    let per = if per_of(u) != 0.0 { per_of(u) } else { 1.0 };
    let metric = [trim4(hi / per), trim4(lo / per)];
    let (main, other) = if is_inch(u) { (inch, metric) } else { (metric, inch) };
    let dual = u.is_some_and(|x| x.dual);
    main.iter()
        .enumerate()
        .map(|(i, w)| {
            let o = other.get(i).map(String::as_str).unwrap_or("");
            if dual { format!("{sym}{w} [{sym}{o}]") } else { format!("{sym}{w}") }
        })
        .collect()
}

/// `roundedFrom(mm, u)`: what a fraction rounded away: the length in decimal inches and millimeters, or none when
/// the figure states it exactly.
pub fn rounded_from(mm: f64, u: Option<&Units>) -> Option<(String, String)> {
    if !is_fraction(u) || on_step(mm, u.and_then(|x| x.step).unwrap_or(16)) {
        return None;
    }
    Some((js::num_str(js::fixed_num(mm / INCH, 5)), js::num_str(js::fixed_num(mm, 4))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frac() -> Units {
        Units { unit: "in".into(), style: Some("fraction".into()), step: Some(16), dual: false, own: None, places: None }
    }
    fn dec() -> Units {
        Units { unit: "in".into(), style: None, step: None, dual: false, own: None, places: None }
    }

    #[test]
    fn reading_and_choices() {
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"in","style":"fraction","step":16}))), Some(frac()));
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"in"}))), Some(dec()));
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"in","style":"decimal"}))), Some(dec()));
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"ftin","style":"fraction"}))).and_then(|u| u.step), Some(16));
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"mm","style":"fraction","step":16}))), Some(Units::mm()));
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"mm","dual":true}))).map(|u| u.dual), Some(true));
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"zz"}))), None);
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"in","style":"weird"}))), None);
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"in","step":15}))), None);
        assert_eq!(read_units(Some(&serde_json::json!({"unit":"in","step":0}))), None);
        assert_eq!(read_units(None), None);
        assert_eq!(read_units(Some(&serde_json::json!("in"))), None);
        assert_eq!(choice_of(None), "mm");
        assert_eq!(choice_of(Some(&Units::mm())), "mm");
        assert_eq!(choice_of(Some(&dec())), "in");
        assert_eq!(choice_of(Some(&frac())), "infrac");
        assert_eq!(choice_of(Some(&units_for("ftin", 16, false))), "ftin");
        assert_eq!(units_for("mm", 16, false), Units::mm());
        assert!(units_for("in", 16, true).dual);
        assert!(plain(Some(&Units::mm())).is_none());
        assert!(plain(Some(&dec())).is_some());
        assert!(plain(Some(&units_for("mm", 16, true))).is_some());
        assert!(drawing_uses_units(Some(&serde_json::json!({"units":{"unit":"in"}}))));
        assert!(!drawing_uses_units(Some(&serde_json::json!({"units":{"unit":"mm"}}))));
        assert!(drawing_uses_units(Some(&serde_json::json!({"dims":[{"units":{"unit":"in"}}]}))));
        assert!(!drawing_uses_units(None));
        // a dimension's own units, and the mark when its family differs from the sheet's
        let d = serde_json::json!({"units":{"unit":"in"}});
        let m = serde_json::json!({"units":{"unit":"in","style":"fraction","step":16}});
        let r = units_of_dim(Some(&d), Some(&m));
        assert!(!r.mark);
        assert_eq!(r.units, Some(frac()));
        let m2 = serde_json::json!({"units":{"unit":"mm"}});
        let r = units_of_dim(Some(&d), Some(&m2));
        assert!(r.mark);
        assert_eq!(r.units, Some(Units::mm()));
        let r = units_of_dim(Some(&d), None);
        assert!(!r.mark);
        assert_eq!(r.units, Some(dec()));
    }

    #[test]
    fn figures_tolerances_and_rounding() {
        assert_eq!(figure(25.4, Some(&dec()), FigureOpts::default()), "1.000");
        assert_eq!(figure(25.4, None, FigureOpts::default()), "25.4");
        assert_eq!(figure(25.4, Some(&Units::mm()), FigureOpts { mark: true, ..FigureOpts::default() }), "25.4 mm");
        assert_eq!(figure(25.4, Some(&frac()), FigureOpts { sym: "Ø", ..FigureOpts::default() }), "Ø1\"");
        let dual = Units { unit: "in".into(), style: Some("fraction".into()), step: Some(16), dual: true, own: None, places: None };
        assert_eq!(figure(12.7, Some(&dual), FigureOpts::default()), "1/2\" [12.7]");
        assert_eq!(figure(10.0, Some(&frac()), FigureOpts::default()), "3/8\"");
        assert_eq!(figure(10.0, Some(&frac()), FigureOpts { exact: true, ..FigureOpts::default() }), "0.3937\"");
        assert_eq!(figure(10.0, Some(&dec()), FigureOpts { mark: true, ..FigureOpts::default() }), "0.394\"");
        let mm = Units::mm();
        assert_eq!(tol_words(0.05, Some(&dec()), false), ("0.002".into(), None));
        assert_eq!(tol_words(0.05, Some(&frac()), false), ("0.002\"".into(), None));
        assert_eq!(tol_words(0.0254, Some(&frac()), true), ("+0.001\"".into(), None));
        assert_eq!(tol_words(0.0, Some(&frac()), false), ("0".into(), None));
        assert_eq!(tol_words(0.05, Some(&mm), false), ("0.05".into(), None));
        let dualmm = Units { unit: "mm".into(), style: None, step: None, dual: true, own: None, places: None };
        assert_eq!(tol_words(0.05, Some(&dualmm), false), ("0.05".into(), Some("0.002".into())));
        assert_eq!(limit_words(25.4, 24.4, Some(&dec()), ""), ["1.0000", "0.9606"]);
        assert_eq!(limit_words(25.4, 24.4, Some(&dec()), "Ø"), ["Ø1.0000", "Ø0.9606"]);
        assert_eq!(limit_words(12.7, 12.5, Some(&frac()), ""), ["0.5000\"", "0.4921\""]);
        assert_eq!(rounded_from(10.0, Some(&frac())), Some(("0.3937".into(), "10".into())));
        assert_eq!(rounded_from(25.4, Some(&frac())), None);
        assert_eq!(rounded_from(10.0, Some(&dec())), None);
        assert_eq!(STEPS, FRACTION_STEPS);
        assert_eq!(CHOICES, ["mm", "cm", "m", "ft", "in", "infrac", "ftin"]);
    }
}
