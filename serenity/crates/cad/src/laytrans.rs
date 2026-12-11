//! laytrans.js (CadCraft 0.14.0, MW.371): LAYTRANS, bring a drawing that came with someone else's layer names to your
//! own. The layers of the drawing are paired, by hand or by equal names, with the layers of a standard; translating
//! moves every object (model, sheets, blocks, the layers frozen in a viewport) to its new layer, takes the emptied
//! layers away and gives the new layers the colour, linetype and lineweight of the standard. One undo step.
//!
//! ```text
//! MAP_FORMAT · clean_map(v) → { pairs: [{ from, to }], standard: [{ name, color, linetype, lineweight }] } | None
//!                                                            the map file (untrusted)
//! map_file(pairs, standard) → the JSON text of a map file (our own format; a map of another program is not read)
//! auto_pair(from, to, taken) → [{ from, to }]                equal names (any case) pair by themselves
//! standard_of(layers) → [{ name, color, linetype, lineweight }]   from layer records (a drawing or a template)
//! count_by_layer(doc) → name → objects                       objects in the model, on the sheets and in the blocks
//! translate(doc, pairs, standard) → { moved, layers, created, skipped: [{ from, why }] } | an error
//! ```

use std::collections::HashMap;

use serde_json::Value;

use crate::doc::{Doc, DocError, Layer};
use crate::entity::{Color, Geo, Obj, num};
use crate::js;
use crate::layertools::{MergeError, merge_layers};
use crate::omap::OMap;

/// The `format` of a map file.
pub const MAP_FORMAT: &str = "cadcraft-laytrans";
/// The reference's cap: pairs read from a map file, layers taken from a standard.
pub const MAX: usize = 5000;

/// One pair: a layer of the drawing and the layer of the standard it becomes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub from: String,
    pub to: String,
}

/// One layer of a standard: what a layer made from it takes.
#[derive(Clone, Debug, PartialEq)]
pub struct StdLayer {
    pub name: String,
    /// an ACI number 1..=255 or `#rrggbb` (lower case)
    pub color: Color,
    pub linetype: String,
    /// mm, -3 (the default) to 2.11
    pub lineweight: f64,
}

impl StdLayer {
    pub fn to_value(&self) -> Value {
        let mut m = Obj::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("color".into(), self.color.to_value());
        m.insert("linetype".into(), Value::String(self.linetype.clone()));
        m.insert("lineweight".into(), num(self.lineweight));
        Value::Object(m)
    }
}

/// A map file's contents, cleaned.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerMap {
    pub pairs: Vec<Pair>,
    pub standard: Vec<StdLayer>,
}

fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `nm(s)`: a string without control characters (U+0000..U+001F, U+007F), trimmed; anything else is "".
fn nm_str(s: &str) -> String {
    let t: String = s.chars().filter(|c| !matches!(*c, '\u{0}'..='\u{1f}' | '\u{7f}')).collect();
    js::trim(&t).to_string()
}
fn nm(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).map(nm_str).unwrap_or_default()
}
/// `goodName(s)`: not empty, 255 UTF-16 units at most, none of `< > / \ " : ; ? * | = \``.
fn good_name(s: &str) -> bool {
    !s.is_empty() && len16(s) <= 255 && !s.contains(['<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', '=', '`'])
}
fn low(s: &str) -> String {
    s.to_lowercase()
}
fn is_hex6(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b.first() == Some(&b'#') && b.iter().skip(1).all(u8::is_ascii_hexdigit)
}
fn is_fixed(name: &str) -> bool {
    name == "0" || low(name) == "defpoints"
}

/// `cleanLayer(l)`: one layer record made safe, or None when its name cannot be a layer name.
fn clean_layer(l: &Value) -> Option<StdLayer> {
    let name = nm(l.get("name"));
    if !good_name(&name) {
        return None;
    }
    let color = match l.get("color") {
        Some(Value::Number(n)) => match n.as_f64() {
            Some(c) if c.fract() == 0.0 && (1.0..=255.0).contains(&c) => Color::Num(c),
            _ => Color::Num(7.0),
        },
        Some(Value::String(s)) if is_hex6(s) => Color::Str(s.to_lowercase()),
        _ => Color::Num(7.0),
    };
    let lt = nm(l.get("linetype"));
    let linetype = if !lt.is_empty() && len16(&lt) <= 255 { lt } else { "Continuous".to_string() };
    let lineweight = match l.get("lineweight") {
        Some(Value::Number(n)) => n.as_f64().filter(|w| w.is_finite() && *w >= -3.0 && *w <= 2.11).unwrap_or(-3.0),
        _ => -3.0,
    };
    Some(StdLayer { name, color, linetype, lineweight })
}

/// `standardOf(layers)`: layer records (a map file's `standard`, a drawing's layer table as JSON) made safe; 5000 at most.
pub fn standard_of(layers: &Value) -> Vec<StdLayer> {
    layers.as_array().map(|a| a.iter().take(MAX).filter_map(clean_layer).collect()).unwrap_or_default()
}

/// `standardOf([...doc.layers.values()])`: the standard a drawing's own layers make.
pub fn standard_of_layers<'a>(layers: impl IntoIterator<Item = &'a Layer>) -> Vec<StdLayer> {
    layers.into_iter().take(MAX).filter_map(|l| clean_layer(&l.to_value())).collect()
}

/// A standard given as records goes through the same cleaning again (the reference cleans at every door).
fn reclean(standard: &[StdLayer]) -> Vec<StdLayer> {
    standard.iter().take(MAX).filter_map(|l| clean_layer(&l.to_value())).collect()
}

/// `cleanMap(v)`: a parsed map file made safe, or None when it is not one (another format or version).
pub fn clean_map(v: &Value) -> Option<LayerMap> {
    let o = v.as_object()?;
    if o.get("format").and_then(Value::as_str) != Some(MAP_FORMAT) || o.get("version").and_then(Value::as_f64) != Some(1.0) {
        return None;
    }
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut pairs = Vec::new();
    for p in o.get("pairs").and_then(Value::as_array).map(|a| a.iter().take(MAX)).into_iter().flatten() {
        let from = nm(p.get("from"));
        let to = nm(p.get("to"));
        if !good_name(&from) || !good_name(&to) || !seen.insert(low(&from)) {
            continue;
        }
        pairs.push(Pair { from, to });
    }
    Some(LayerMap { pairs, standard: standard_of(o.get("standard").unwrap_or(&Value::Null)) })
}

/// A JSON string the way `JSON.stringify` writes one.
fn json_str(s: &str) -> String {
    serde_json::to_string(&Value::String(s.to_string())).unwrap_or_else(|_| "\"\"".to_string())
}

/// `mapFile(pairs, standard)`: the text of a map file (`JSON.stringify(…, null, 1)`: one space a level).
pub fn map_file(pairs: &[Pair], standard: &[StdLayer]) -> String {
    let mut out = String::from("{\n \"format\": ");
    out.push_str(&json_str(MAP_FORMAT));
    out.push_str(",\n \"version\": 1,\n \"pairs\": [");
    for (i, p) in pairs.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        out.push_str("  {\n   \"from\": ");
        out.push_str(&json_str(&p.from));
        out.push_str(",\n   \"to\": ");
        out.push_str(&json_str(&p.to));
        out.push_str("\n  }");
    }
    out.push_str(if pairs.is_empty() { "]" } else { "\n ]" });
    out.push_str(",\n \"standard\": [");
    let std = reclean(standard);
    for (i, l) in std.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        out.push_str("  {\n   \"name\": ");
        out.push_str(&json_str(&l.name));
        out.push_str(",\n   \"color\": ");
        match &l.color {
            Color::Str(s) => out.push_str(&json_str(s)),
            Color::Num(n) => js::push_num(&mut out, *n),
            Color::Null => out.push_str("null"),
        }
        out.push_str(",\n   \"linetype\": ");
        out.push_str(&json_str(&l.linetype));
        out.push_str(",\n   \"lineweight\": ");
        js::push_num(&mut out, l.lineweight);
        out.push_str("\n  }");
    }
    out.push_str(if std.is_empty() { "]" } else { "\n ]" });
    out.push_str("\n}");
    out
}

/// `autoPair(fromNames, toNames, taken)`: the drawing's layers whose name the standard has in any case; layer 0,
/// Defpoints and the layers already paired (`taken`) are left alone. When the standard has a name twice in different
/// capitals the last one is taken.
pub fn auto_pair(from_names: &[String], to_names: &[String], taken: &[String]) -> Vec<Pair> {
    let mut by_low: HashMap<String, &String> = HashMap::new();
    for n in to_names {
        by_low.insert(low(n), n);
    }
    let taken: std::collections::HashSet<&str> = taken.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for f in from_names {
        if taken.contains(f.as_str()) || is_fixed(f) {
            continue;
        }
        if let Some(to) = by_low.get(&low(f)) {
            out.push(Pair { from: f.clone(), to: (*to).clone() });
        }
    }
    out
}

/// `countByLayer(doc)`: how many objects each layer holds: the model, the sheets and the block definitions together.
pub fn count_by_layer(doc: &Doc) -> OMap<String, usize> {
    let mut out: OMap<String, usize> = OMap::new();
    let blocks = doc.blocks.values().flat_map(|b| b.entities.iter());
    for e in doc.every_entity().chain(blocks) {
        let Some(layer) = e.layer.as_deref() else { continue };
        match out.get_mut(layer) {
            Some(n) => *n = n.saturating_add(1),
            None => out.insert(layer.to_string(), 1),
        }
    }
    out
}

/// Why a pair was left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// the drawing has no such layer
    Missing,
    /// the layer was paired already
    Twice,
    /// layer 0 and Defpoints are never translated
    Fixed,
    /// the new name cannot be a layer name
    Name,
    /// the layer is paired with its own name
    Same,
}

impl Why {
    /// The reference's word for it (`skipped[].why`).
    pub fn code(self) -> &'static str {
        match self {
            Why::Missing => "missing",
            Why::Twice => "twice",
            Why::Fixed => "fixed",
            Why::Name => "name",
            Why::Same => "same",
        }
    }
}

/// A pair that was left out, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub from: String,
    pub why: Why,
}

/// What `translate` did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translated {
    /// objects moved to another layer
    pub moved: usize,
    /// layers translated (merged away or renamed)
    pub layers: usize,
    /// layers made from the standard
    pub created: usize,
    pub skipped: Vec<Skipped>,
}

/// Why a translation that had started was taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Merge(MergeError),
    Doc(DocError),
}

/// Why nothing was translated (`{ ok: false, error }`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranslateError {
    /// `chain`: a layer is the target of one pair and is translated by another
    Chain { layer: String },
    /// `nothing`: no pair is left to translate
    Nothing { skipped: Vec<Skipped> },
    /// `failed`: the step was taken back whole
    Failed(Failure),
}

struct Target {
    /// the drawing's own spelling when the layer exists
    to: String,
    from: Vec<String>,
    std: Option<StdLayer>,
    exists: bool,
}

struct Plan {
    targets: Vec<Target>,
    skipped: Vec<Skipped>,
    renames: Vec<Pair>,
}

/// Pairs → one target each, the layers that only change capitals (they take the standard's spelling), and what is skipped.
fn plan(doc: &Doc, pairs: &[Pair], standard: &[StdLayer]) -> Plan {
    let mut std: HashMap<String, StdLayer> = HashMap::new();
    for l in reclean(standard) {
        std.insert(low(&l.name), l);
    }
    let mut have: HashMap<String, String> = HashMap::new();
    for n in doc.layers.keys() {
        have.insert(low(n), n.clone());
    }
    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut skipped = Vec::new();
    let mut targets: Vec<Target> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut renames = Vec::new();
    for p in pairs {
        let to = nm_str(&p.to);
        let Some(from) = have.get(&low(&p.from)).cloned() else {
            skipped.push(Skipped { from: p.from.clone(), why: Why::Missing });
            continue;
        };
        if used.contains(&from) {
            skipped.push(Skipped { from, why: Why::Twice });
            continue;
        }
        if is_fixed(&from) {
            skipped.push(Skipped { from, why: Why::Fixed });
            continue;
        }
        if !good_name(&to) {
            skipped.push(Skipped { from, why: Why::Name });
            continue;
        }
        used.insert(from.clone());
        let key = low(&to);
        let own = have.get(&key).cloned();
        if own.as_deref() == Some(from.as_str()) {
            // the same layer in other capitals: it takes the standard's spelling
            if to == from {
                skipped.push(Skipped { from, why: Why::Same });
            } else {
                renames.push(Pair { from, to });
            }
            continue;
        }
        let i = match at.get(&key) {
            Some(i) => *i,
            None => {
                let i = targets.len();
                targets.push(Target { exists: own.is_some(), to: own.unwrap_or(to), from: Vec::new(), std: std.get(&key).cloned() });
                at.insert(key, i);
                i
            }
        };
        if let Some(t) = targets.get_mut(i) {
            t.from.push(from);
        }
    }
    Plan { targets, skipped, renames }
}

/// A viewport's `frz` with the translated names, each once (`[...new Set(frz.map(…))]`).
fn map_frz(frz: &[Value], map: &HashMap<String, String>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for n in frz {
        let next = match n.as_str().and_then(|s| map.get(s)) {
            Some(to) => Value::String(to.clone()),
            None => n.clone(),
        };
        // a Set keeps strings, numbers and the like once; two objects are never the same member
        if matches!(next, Value::Array(_) | Value::Object(_)) || !out.contains(&next) {
            out.push(next);
        }
    }
    out
}

/// A viewport's `lov` (its layer overrides) under the translated names; of two that land on one name the first that
/// holds anything stays.
fn map_lov(lov: &Obj, map: &HashMap<String, String>) -> Obj {
    let mut out = Obj::new();
    for (k, v) in lov {
        let key = map.get(k).unwrap_or(k);
        if !js::truthy(out.get(key)) {
            out.insert(key.clone(), v.clone());
        }
    }
    out
}

/// `translate(doc, pairs, standard)`: move the objects of every paired layer to its new layer, as one undo step
/// (`LAYTRANS`). A new layer takes the standard's colour, linetype and lineweight, or its first source layer's when
/// the standard does not list it; a target the drawing already has (in any capitals) is used as it is.
pub fn translate(doc: &mut Doc, pairs: &[Pair], standard: &[StdLayer]) -> Result<Translated, TranslateError> {
    let Plan { targets, skipped, renames } = plan(doc, pairs, standard);
    // a layer that is a target and also a source (A -> B and B -> C) would lose objects: refused
    let keys: std::collections::HashSet<String> = targets.iter().map(|t| low(&t.to)).collect();
    if let Some(chain) = targets.iter().find(|t| t.from.iter().any(|f| keys.contains(&low(f)))) {
        return Err(TranslateError::Chain { layer: chain.to.clone() });
    }
    if targets.is_empty() && renames.is_empty() {
        return Err(TranslateError::Nothing { skipped });
    }
    let before = count_by_layer(doc);
    let (mut moved, mut layers, mut created) = (0usize, 0usize, 0usize);
    let mut refused: Option<MergeError> = None;
    let done = doc.change("LAYTRANS", |d| {
        let mut s = d.layer_state();
        for t in targets.iter().filter(|t| !t.exists) {
            let src = t.from.first().and_then(|f| d.layers.get(f.as_str()));
            let (color, linetype, lineweight) = match &t.std {
                Some(l) => (l.color.clone(), l.linetype.clone(), l.lineweight),
                None => (
                    match src.map(|l| &l.color) {
                        Some(Color::Null) | None => Color::Num(7.0),
                        Some(c) => c.clone(),
                    },
                    src.and_then(|l| l.linetype.clone()).filter(|x| !x.is_empty()).unwrap_or_else(|| "Continuous".to_string()),
                    src.and_then(|l| l.lineweight).unwrap_or(-3.0),
                ),
            };
            s.list.push(Layer {
                name: t.to.clone(),
                color,
                on: true,
                frozen: false,
                locked: false,
                plot: true,
                linetype: Some(linetype),
                lineweight: Some(lineweight),
                new_vp_frozen: None,
                extra: Obj::new(),
            });
            created = created.saturating_add(1);
        }
        if created > 0 {
            d.set_layer_state(&s)?;
        }
        for r in &renames {
            let mut patch = Obj::new();
            patch.insert("name".into(), Value::String(r.to.clone()));
            d.set_layer(&r.from, &patch, false)?;
            layers = layers.saturating_add(1);
        }
        let mut map: HashMap<String, String> = HashMap::new();
        for t in &targets {
            match merge_layers(d, &t.from, &t.to)? {
                Ok(r) => layers = layers.saturating_add(r.layers),
                Err(e) => {
                    let msg = format!("{e:?}");
                    refused = Some(e);
                    return Err(DocError::Failed(msg));
                }
            }
            for f in &t.from {
                moved = moved.saturating_add(before.get(f.as_str()).copied().unwrap_or(0));
                map.insert(f.clone(), t.to.clone());
            }
        }
        // the layers frozen in a viewport, and its layer overrides, follow the names
        let spaces: Vec<_> = d.layouts.iter().map(|l| l.space).collect();
        for space in spaces {
            let mut edits = Vec::new();
            for e in d.space_entities(space) {
                let (frz, lov) = (e.extra.get("frz"), e.extra.get("lov"));
                if !matches!(e.geo, Geo::Viewport(_)) || !(js::truthy(frz) || js::truthy(lov)) {
                    continue;
                }
                let next_frz = frz.and_then(Value::as_array).map(|a| Value::Array(map_frz(a, &map)));
                let next_lov = lov.and_then(Value::as_object).map(|o| Value::Object(map_lov(o, &map)));
                // compared as the reference compares them: as text, so the order of the keys counts
                let differs = |next: &Option<Value>, was: Option<&Value>| {
                    next.as_ref().is_some_and(|n| serde_json::to_string(n).ok() != was.and_then(|w| serde_json::to_string(w).ok()))
                };
                if !(differs(&next_frz, frz) || differs(&next_lov, lov)) {
                    continue;
                }
                let Some(id) = e.id else { continue };
                let mut n = e.clone();
                if let Some(f) = next_frz {
                    n.extra.insert("frz".into(), f);
                }
                if let Some(l) = next_lov {
                    n.extra.insert("lov".into(), l);
                }
                edits.push((id, n));
            }
            for (id, n) in edits {
                d.replace_in(id, n, space)?;
            }
        }
        Ok(())
    });
    match done {
        Ok(()) => Ok(Translated { moved, layers, created, skipped }),
        // the whole step was taken back
        Err(e) => Err(TranslateError::Failed(match refused {
            Some(m) => Failure::Merge(m),
            None => Failure::Doc(e),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::MODEL;
    use serde_json::json;

    fn pair(from: &str, to: &str) -> Pair {
        Pair { from: from.into(), to: to.into() }
    }
    fn pairs(list: &[(&str, &str)]) -> Vec<Pair> {
        list.iter().map(|(f, t)| pair(f, t)).collect()
    }
    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    /// The drawing of the reference's own test (`tests/tools/cadcraft-test/laytrans.mjs`, `sample()`): five layers, a
    /// line on each and on layer 0, a block with a line on WALLS and one on 0, a reference to it on FURN, and a sheet
    /// with a line on DIMS and a viewport that freezes WALLS and KEEP and overrides WALLS and FURN. The ids are the
    /// ones `load` gives: model 1..=7 (w s d f k z, the insert), sheet 8 (the line) and 9 (the viewport).
    fn sample() -> Doc {
        let line = |layer: &str, y: i32| json!({"type": "line", "layer": layer, "x1": 0, "y1": y, "x2": 10, "y2": y});
        let mut d = Doc::new();
        d.load(&json!({
            "layers": [
                {"name": "WALLS", "color": 1, "linetype": "Continuous"},
                {"name": "S-WALL", "color": 2, "linetype": "Continuous"},
                {"name": "DIMS", "color": 3, "linetype": "DASHED"},
                {"name": "FURN", "color": 4, "linetype": "Continuous"},
                {"name": "KEEP", "color": 5, "linetype": "Continuous"}
            ],
            "entities": [
                line("WALLS", 0), line("S-WALL", 1), line("DIMS", 2), line("FURN", 3), line("KEEP", 4), line("0", 5),
                {"type": "insert", "layer": "FURN", "block": "B", "x": 0, "y": 0, "sx": 1, "sy": 1, "rot": 0}
            ],
            "blocks": [{"name": "B", "base": {"x": 0, "y": 0}, "entities": [line("WALLS", 0), line("0", 1)]}],
            "layouts": [{"name": "A-1", "paper": {"w": 420, "h": 297, "unit": "mm", "x0": 0, "y0": 0}, "entities": [
                line("DIMS", 9),
                {"type": "viewport", "layer": "0", "x": 100, "y": 100, "w": 100, "h": 100, "cx": 0, "cy": 0, "s": 1,
                 "frz": ["WALLS", "KEEP"], "lov": {"WALLS": {"color": 2}, "FURN": {"color": 3}}}
            ]}]
        }));
        d
    }
    fn std() -> Vec<StdLayer> {
        standard_of(&json!([
            {"name": "A-WALL", "color": 30, "linetype": "DASHED", "lineweight": 0.35},
            {"name": "A-ANNO-DIMS", "color": "#00ff00", "linetype": "Continuous", "lineweight": 0.18},
            {"name": "A-FURN", "color": 8, "linetype": "Continuous", "lineweight": -3}
        ]))
    }
    fn layer_of(d: &Doc, id: u64) -> String {
        d.space_map(MODEL).and_then(|m| m.get(&id)).and_then(|e| e.layer.clone()).unwrap_or_default()
    }
    fn sheet_ent(d: &Doc, id: u64) -> crate::Entity {
        d.space_map(d.layouts[0].space).and_then(|m| m.get(&id)).cloned().expect("on the sheet")
    }

    /// laytrans.mjs "pairing".
    #[test]
    fn equal_names_pair_in_any_case_and_layer_0_and_defpoints_never() {
        let p = auto_pair(&names(&["wall", "Dims", "x", "0", "Defpoints", "FURN"]), &names(&["WALL", "DIMS", "A-FURN", "furn"]), &[]);
        assert_eq!(p, pairs(&[("wall", "WALL"), ("Dims", "DIMS"), ("FURN", "furn")]));
        // layers already paired are left alone
        assert_eq!(auto_pair(&names(&["A", "B"]), &names(&["a", "b"]), &names(&["A"])), pairs(&[("B", "b")]));
        // (run under node) a standard with the name twice: the last spelling is taken
        assert_eq!(auto_pair(&names(&["A"]), &names(&["a", "A"]), &[]), pairs(&[("A", "A")]));
    }

    /// laytrans.mjs "translate: objects, blocks, sheets, viewports, new layers from the standard".
    #[test]
    fn translating_moves_objects_blocks_sheets_and_viewports_in_one_undo_step() {
        let mut d = sample();
        let (u0, cur0) = (d.undo_stack.len(), d.current.layer.clone());
        let r =
            translate(&mut d, &pairs(&[("WALLS", "A-WALL"), ("S-WALL", "A-WALL"), ("DIMS", "A-ANNO-DIMS")]), &std()).expect("translated");
        assert_eq!((r.layers, r.created, r.moved), (3, 2, 5), "three layers translated, two new layers made, five objects moved");
        assert_eq!(d.undo_stack.len(), u0 + 1, "one undo step");
        assert_eq!(d.undo_stack.last().map(|s| s.label.as_str()), Some("LAYTRANS"));
        assert_eq!((layer_of(&d, 1), layer_of(&d, 2), layer_of(&d, 3)), ("A-WALL".into(), "A-WALL".into(), "A-ANNO-DIMS".into()));
        assert_eq!(sheet_ent(&d, 8).layer.as_deref(), Some("A-ANNO-DIMS"), "objects on a sheet moved too");
        let b = d.blocks.get("B").expect("the block");
        assert_eq!((b.entities[0].layer.as_deref(), b.entities[1].layer.as_deref()), (Some("A-WALL"), Some("0")));
        assert!(!d.layers.contains_key("WALLS") && !d.layers.contains_key("S-WALL") && !d.layers.contains_key("DIMS"));
        assert!(d.layers.contains_key("KEEP") && d.layers.contains_key("FURN") && layer_of(&d, 5) == "KEEP");
        let a = d.layers.get("A-WALL").expect("made");
        assert_eq!((a.color.clone(), a.linetype.as_deref(), a.lineweight), (Color::Num(30.0), Some("DASHED"), Some(0.35)));
        let b = d.layers.get("A-ANNO-DIMS").expect("made");
        assert_eq!((b.color.clone(), b.lineweight), (Color::Str("#00ff00".into()), Some(0.18)), "also a true colour and a lineweight");
        let vp = sheet_ent(&d, 9);
        assert_eq!(vp.extra.get("frz"), Some(&json!(["A-WALL", "KEEP"])));
        let lov: Vec<&String> = vp.extra.get("lov").and_then(Value::as_object).expect("overrides").keys().collect();
        assert_eq!(lov, ["A-WALL", "FURN"], "the layers frozen in a viewport and its overrides follow the names");
        d.undo();
        assert!(d.layers.contains_key("WALLS") && d.layers.contains_key("DIMS") && !d.layers.contains_key("A-WALL"));
        assert_eq!(layer_of(&d, 1), "WALLS");
        assert_eq!(d.blocks.get("B").expect("the block").entities[0].layer.as_deref(), Some("WALLS"));
        assert_eq!(sheet_ent(&d, 8).layer.as_deref(), Some("DIMS"), "one undo puts every layer and object back");
        assert_eq!(sheet_ent(&d, 9).extra.get("frz"), Some(&json!(["WALLS", "KEEP"])));
        assert_eq!(d.current.layer, cur0, "and the viewport and the current layer");
        d.redo();
        assert!(d.layers.contains_key("A-WALL") && !d.layers.contains_key("WALLS"), "redo translates again");
    }

    /// laytrans.mjs: the current layer, an existing target in other capitals, a name the standard does not list, and
    /// a layer paired with its own name in other capitals.
    #[test]
    fn the_current_layer_existing_targets_typed_names_and_new_capitals() {
        let mut d = sample();
        d.set_layer("WALLS", &Obj::new(), true).expect("current");
        translate(&mut d, &pairs(&[("WALLS", "A-WALL")]), &std()).expect("translated");
        assert_eq!(d.current.layer, "A-WALL", "the current layer was translated: the new layer is current");

        let mut d = sample();
        d.add_layer(&json!({"name": "A-Wall", "color": 99}));
        let r = translate(&mut d, &pairs(&[("WALLS", "A-WALL")]), &std()).expect("translated");
        assert_eq!(r.created, 0, "an existing target (any case) is used as it is; nothing new is made");
        assert_eq!(layer_of(&d, 1), "A-Wall");
        assert_eq!(d.layers.get("A-Wall").expect("kept").color, Color::Num(99.0));

        let mut d = sample();
        translate(&mut d, &pairs(&[("DIMS", "NEW-ONE")]), &[]).expect("translated");
        let n = d.layers.get("NEW-ONE").expect("made");
        assert_eq!((n.color.clone(), n.linetype.as_deref()), (Color::Num(3.0), Some("DASHED")), "the source layer's look");

        let mut d = sample();
        let u0 = d.undo_stack.len();
        let r = translate(&mut d, &pairs(&[("FURN", "Furn")]), &std()).expect("renamed");
        assert_eq!((r.layers, r.created, r.moved), (1, 0, 0));
        assert!(d.layers.contains_key("Furn") && !d.layers.contains_key("FURN"));
        assert_eq!(d.undo_stack.len(), u0 + 1);
        assert_eq!(layer_of(&d, 4), "Furn", "objects follow the standard's spelling");
        // doc.js `setLayer` (0.14.0): a renamed layer's overrides in a viewport follow the name, in their place
        let lov: Vec<String> = sheet_ent(&d, 9).extra.get("lov").and_then(Value::as_object).expect("overrides").keys().cloned().collect();
        assert_eq!(lov, ["WALLS", "Furn"]);
    }

    /// laytrans.mjs "what is refused or skipped".
    #[test]
    fn what_is_refused_or_skipped() {
        let mut d = sample();
        let r = translate(
            &mut d,
            &pairs(&[("0", "A-WALL"), ("NOPE", "A-WALL"), ("FURN", "FURN"), ("KEEP", "A-KEEP"), ("KEEP", "A-OTHER"), ("DIMS", "a/b")]),
            &std(),
        )
        .expect("one pair is good");
        assert_eq!(r.layers, 1);
        // (the order is the pairs' own: run under node)
        let why: Vec<(&str, &str)> = r.skipped.iter().map(|s| (s.from.as_str(), s.why.code())).collect();
        assert_eq!(why, [("0", "fixed"), ("NOPE", "missing"), ("FURN", "same"), ("KEEP", "twice"), ("DIMS", "name")]);
        assert!(d.layers.contains_key("A-KEEP") && !d.layers.contains_key("KEEP"), "the one good pair was translated");
        assert!(layer_of(&d, 6) == "0" && d.layers.contains_key("0"), "layer 0 is untouched");

        let mut d = sample();
        let u0 = d.undo_stack.len();
        let r = translate(&mut d, &pairs(&[("WALLS", "S-WALL"), ("S-WALL", "FURN")]), &std());
        // (run under node: the layer named is the target whose source is itself a target)
        assert_eq!(r, Err(TranslateError::Chain { layer: "FURN".into() }), "a target that is also translated is refused");
        assert!(d.layers.contains_key("WALLS") && d.undo_stack.len() == u0, "and nothing changes");
        // (run under node) names meet in any case, and a typed name is trimmed before it is looked up
        let r = translate(&mut d, &pairs(&[("walls", "New"), ("FURN", "New"), ("keep", "Walls ")]), &std());
        assert_eq!(r, Err(TranslateError::Chain { layer: "New".into() }));

        let mut d = sample();
        assert_eq!(translate(&mut d, &[], &std()), Err(TranslateError::Nothing { skipped: Vec::new() }));
    }

    /// laytrans.mjs "the map file"; the two texts are what the reference's `mapFile` wrote under node.
    #[test]
    fn a_map_file_reads_back_and_untrusted_data_is_cleaned() {
        let text = map_file(&pairs(&[("WALLS", "A-WALL"), ("DIMS", "A-ANNO-DIMS")]), &std());
        assert_eq!(
            text,
            "{\n \"format\": \"cadcraft-laytrans\",\n \"version\": 1,\n \"pairs\": [\n  {\n   \"from\": \"WALLS\",\n   \"to\": \"A-WALL\"\n  },\n  {\n   \"from\": \"DIMS\",\n   \"to\": \"A-ANNO-DIMS\"\n  }\n ],\n \"standard\": [\n  {\n   \"name\": \"A-WALL\",\n   \"color\": 30,\n   \"linetype\": \"DASHED\",\n   \"lineweight\": 0.35\n  },\n  {\n   \"name\": \"A-ANNO-DIMS\",\n   \"color\": \"#00ff00\",\n   \"linetype\": \"Continuous\",\n   \"lineweight\": 0.18\n  },\n  {\n   \"name\": \"A-FURN\",\n   \"color\": 8,\n   \"linetype\": \"Continuous\",\n   \"lineweight\": -3\n  }\n ]\n}"
        );
        assert_eq!(map_file(&[], &[]), "{\n \"format\": \"cadcraft-laytrans\",\n \"version\": 1,\n \"pairs\": [],\n \"standard\": []\n}");
        let m = clean_map(&serde_json::from_str(&text).expect("JSON")).expect("a map");
        assert_eq!(m.pairs.len(), 2);
        assert_eq!(m.standard.len(), 3);
        assert_eq!(m.standard[1].color, Color::Str("#00ff00".into()));
        assert_eq!(clean_map(&json!({"format": "other", "version": 1, "pairs": []})), None);
        assert_eq!(clean_map(&Value::Null), None);
        assert_eq!(clean_map(&json!({"format": MAP_FORMAT, "version": 2})), None, "another version is not read");
        let bad = clean_map(&json!({"format": MAP_FORMAT, "version": 1,
            "pairs": [{"from": "A", "to": "B"}, {"from": "a", "to": "C"}, {"from": "x/y", "to": "Z"}, {"from": 3, "to": "Q"}, null, {"from": "G", "to": ""}],
            "standard": [{"name": "S", "color": 999, "lineweight": 99, "linetype": 5}, {"name": ""}, "junk"]}))
        .expect("a map");
        assert_eq!(bad.pairs, pairs(&[("A", "B")]), "repeats, bad names and numbers are dropped");
        assert_eq!(
            bad.standard,
            vec![StdLayer { name: "S".into(), color: Color::Num(7.0), linetype: "Continuous".into(), lineweight: -3.0 }]
        );
        // (run under node) a quote and a tab in a pair are escaped as JSON escapes them; a standard's odd values fall
        // back: colour 256 and 1.5 → 7, a blank linetype → Continuous, a lineweight under -3 → -3, a 7-digit colour → 7
        let odd = vec![
            StdLayer { name: "Q".into(), color: Color::Num(256.0), linetype: "  ".into(), lineweight: 2.11 },
            StdLayer { name: "R".into(), color: Color::Num(1.5), linetype: "Continuous".into(), lineweight: -3.5 },
            StdLayer { name: " S\u{1} ".into(), color: Color::Str("#abcdef0".into()), linetype: "Continuous".into(), lineweight: -3.0 },
        ];
        assert_eq!(
            map_file(&[pair("a\"b\u{e9}", "x\ty")], &odd),
            "{\n \"format\": \"cadcraft-laytrans\",\n \"version\": 1,\n \"pairs\": [\n  {\n   \"from\": \"a\\\"b\u{e9}\",\n   \"to\": \"x\\ty\"\n  }\n ],\n \"standard\": [\n  {\n   \"name\": \"Q\",\n   \"color\": 7,\n   \"linetype\": \"Continuous\",\n   \"lineweight\": 2.11\n  },\n  {\n   \"name\": \"R\",\n   \"color\": 7,\n   \"linetype\": \"Continuous\",\n   \"lineweight\": -3\n  },\n  {\n   \"name\": \"S\",\n   \"color\": 7,\n   \"linetype\": \"Continuous\",\n   \"lineweight\": -3\n  }\n ]\n}"
        );
    }

    /// A map file is outside input: the reference reads 5000 pairs and 5000 standard layers at most.
    #[test]
    fn a_map_file_is_read_up_to_the_reference_limits() {
        let many: Vec<Value> = (0..MAX + 50).map(|i| json!({"from": format!("F{i}"), "to": format!("T{i}")})).collect();
        let layers: Vec<Value> = (0..MAX + 50).map(|i| json!({"name": format!("L{i}")})).collect();
        let m = clean_map(&json!({"format": MAP_FORMAT, "version": 1, "pairs": many, "standard": layers})).expect("a map");
        assert_eq!((m.pairs.len(), m.standard.len()), (MAX, MAX));
        let long = "n".repeat(256);
        assert_eq!(standard_of(&json!([{"name": long}])).len(), 0, "a name over 255 characters is no layer name");
    }

    /// laytrans.mjs "a drawing with thousands of layers": 3000 layers into 30.
    #[test]
    fn three_thousand_layers_translate_into_thirty() {
        let n = 3000usize;
        let mut d = Doc::new();
        let layers: Vec<Value> = (0..n).map(|i| json!({"name": format!("OLD-{i}"), "color": (i % 250) + 1})).collect();
        let ents: Vec<Value> =
            (0..n).map(|i| json!({"type": "line", "layer": format!("OLD-{i}"), "x1": 0, "y1": i, "x2": 10, "y2": i})).collect();
        d.load(&json!({"layers": layers, "entities": ents}));
        let p: Vec<Pair> = (0..n).map(|i| pair(&format!("OLD-{i}"), &format!("NEW-{}", i % 30))).collect();
        let r = translate(&mut d, &p, &[]).expect("translated");
        assert_eq!((r.layers, r.moved, d.layers.len()), (n, n, 31));
    }

    #[test]
    fn objects_are_counted_in_the_model_on_the_sheets_and_in_the_blocks() {
        let d = sample();
        let c = count_by_layer(&d);
        // WALLS: one in the model, one in block B; DIMS: the model and the sheet; 0: the model, the block, the viewport
        assert_eq!(
            (c.get("WALLS").copied(), c.get("DIMS").copied(), c.get("FURN").copied(), c.get("0").copied()),
            (Some(2), Some(2), Some(2), Some(3))
        );
        assert_eq!(c.get("NOPE"), None);
    }
}
