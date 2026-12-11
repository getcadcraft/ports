//! kind-layers.js (CadCraft 0.14.0, MW.71): a layer for each kind of new object. A drawing keeps a small table
//! `doc.meta.kindLayers` (`{ kind: { layer, color?, lt?, plot? } }`): a new dimension, hatch, table, … goes on the layer
//! the table names for its kind, whatever layer is current, and the layer is made the first time it is needed. A kind
//! with no entry takes the current layer (as before). Copy, paste, mirror, array and objects made with a layer named are
//! not touched: only the code that makes a NEW object asks ([`layer_for_new`]).
//!
//! Kept in the file in an unused block `CADCRAFT_KINDLAYERS` whose POINTs carry one JSON text as CADCRAFT xdata
//! (`CCKINDLAYERS:<n>:<230 characters>`), in DWG and DXF; other programs open it unchanged.
//!
//! ```text
//! KINDS, layer_for_new(doc, kind, fallback), ensure_layer(doc, name, look), set_kind_layer(meta, kind, layer, look)
//! clean_kind_layers(obj), kind_layers_payload(doc), kind_layers_from_payload(texts), is_kind_layers_block(name)
//! with_kind(table, kind, name, not_printed), set_kind_table(doc, kind, name, not_printed)   (kind-layers-ui.js)
//! ```

use serde_json::Value;

use crate::doc::{Doc, DocError, Layer};
use crate::entity::Obj;
use crate::js;

/// The block the table rides a file in.
pub const KIND_LAYERS_BLOCK: &str = "CADCRAFT_KINDLAYERS";
/// What every piece of the payload starts with.
pub const PREFIX: &str = "CCKINDLAYERS:";
const PAYLOAD: &str = "cadcraft-kindlayers";
const CHUNK: usize = 230;
/// The longest payload read back (UTF-16 units, as the reference counts).
pub const MAX_TEXT: usize = 200_000;

/// `isKindLayersBlock(name)`
pub fn is_kind_layers_block(name: &str) -> bool {
    name.to_uppercase() == KIND_LAYERS_BLOCK
}

/// The kinds the app really makes (CENTERMARK and CENTERLINE make plain lines, so the command, not the type, tells
/// them apart).
pub const KINDS: [&str; 11] =
    ["dimension", "leader", "text", "table", "hatch", "cloud", "viewport", "centermark", "centerline", "picture", "xref"];

fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}
/// `bad(s)`: a character a layer name cannot hold.
fn bad(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | '=' | '`' | '\u{0}'..='\u{1f}'))
}
/// `cleanName(s)`: a layer name, trimmed, or None when it cannot be one.
fn clean_name(v: Option<&Value>) -> Option<String> {
    let t = js::trim(v?.as_str()?);
    (!t.is_empty() && len16(t) <= 255 && !bad(t)).then(|| t.to_string())
}

/// `cleanKindLayers(obj)`: the table worth keeping (the file is untrusted): known kinds in their own order, valid layer
/// names, plain look values; None when nothing is left.
pub fn clean_kind_layers(obj: &Value) -> Option<Obj> {
    let o = obj.as_object()?;
    let mut out = Obj::new();
    for k in KINDS {
        let Some(v) = o.get(k) else { continue };
        let Some(layer) = clean_name(if v.is_string() { Some(v) } else { v.get("layer") }) else { continue };
        let mut e = Obj::new();
        e.insert("layer".into(), Value::String(layer));
        if let Some(look) = v.as_object() {
            if let Some(c) = look.get("color").and_then(Value::as_f64).filter(|c| c.fract() == 0.0 && (0.0..=257.0).contains(c)) {
                e.insert("color".into(), crate::entity::num(c));
            }
            if let Some(lt) = look.get("lt").and_then(Value::as_str).filter(|lt| !lt.is_empty() && len16(lt) <= 255 && !bad(lt)) {
                e.insert("lt".into(), Value::String(lt.to_string()));
            }
            if look.get("plot") == Some(&Value::Bool(false)) {
                e.insert("plot".into(), Value::Bool(false));
            }
        }
        out.insert(k.to_string(), Value::Object(e));
    }
    (!out.is_empty()).then_some(out)
}

/// `lookFor(doc, kind)`: the table's entry for a kind (its layer and the look a layer made for it takes).
pub fn look_for<'a>(doc: &'a Doc, kind: &str) -> Option<&'a Value> {
    doc.meta.get("kindLayers")?.as_object()?.get(kind)
}

/// `layerForNew(doc, kind, fallback)`: the layer a new object of this kind goes on: the table's entry, else `fallback`
/// (a kind's own old default), else the current layer.
pub fn layer_for_new(doc: &Doc, kind: Option<&str>, fallback: Option<&str>) -> String {
    let named = kind.and_then(|k| look_for(doc, k)).and_then(|e| e.get("layer")).and_then(Value::as_str).filter(|l| !l.is_empty());
    match (named, fallback) {
        (Some(l), _) => l.to_string(),
        (None, Some(f)) => f.to_string(),
        (None, None) => doc.current.layer.clone(),
    }
}

/// `lookForLayer(doc, name)`: the look the table holds for a layer name (the first kind that names it).
pub fn look_for_layer<'a>(doc: &'a Doc, name: &str) -> Option<&'a Value> {
    let t = doc.meta.get("kindLayers")?.as_object()?;
    KINDS.iter().filter_map(|k| t.get(*k)).find(|e| e.get("layer").and_then(Value::as_str) == Some(name))
}

/// The layer record `ensureLayer` hands to `addLayer`: the name, and from the look its colour, linetype and "not
/// printed".
fn layer_record(name: &str, look: Option<&Value>) -> Value {
    let mut l = Obj::new();
    l.insert("name".into(), Value::String(name.to_string()));
    if let Some(look) = look {
        if let Some(c) = look.get("color").filter(|c| !c.is_null()) {
            l.insert("color".into(), c.clone());
        }
        if let Some(lt) = look.get("lt").filter(|lt| js::truthy(Some(lt))) {
            l.insert("linetype".into(), lt.clone());
        }
        if look.get("plot") == Some(&Value::Bool(false)) {
            l.insert("plot".into(), Value::Bool(false));
        }
    }
    Value::Object(l)
}

/// `ensureLayer(doc, name, look)`: make the layer when it is missing, with the given look, or the look the table holds
/// for it (colour, linetype, plot), or a new layer's defaults. As in the reference the layer is not part of the undo
/// step that needed it: undo takes the object back and the layer stays.
pub fn ensure_layer(doc: &mut Doc, name: &str, look: Option<&Value>) -> Layer {
    if let Some(have) = doc.layers.get(name) {
        return have.clone();
    }
    let record = match look {
        Some(l) => layer_record(name, Some(l)),
        None => layer_record(name, look_for_layer(doc, name)),
    };
    doc.add_layer(&record)
}

/// `setKindLayer(meta, kind, layer, look)`: set (or with no layer clear) one kind in a meta object → the cleaned table.
/// An unknown kind changes nothing.
pub fn set_kind_layer(meta: &mut Obj, kind: &str, layer: Option<&str>, look: Option<&Obj>) -> Option<Obj> {
    let mut t = meta.get("kindLayers").and_then(Value::as_object).cloned().unwrap_or_default();
    if !KINDS.contains(&kind) {
        return meta.get("kindLayers").and_then(Value::as_object).cloned();
    }
    match layer.filter(|l| !l.is_empty()) {
        None => {
            t.shift_remove(kind);
        }
        Some(l) => {
            let mut e = Obj::new();
            e.insert("layer".into(), Value::String(l.to_string()));
            for (k, v) in look.into_iter().flatten() {
                e.insert(k.clone(), v.clone());
            }
            t.insert(kind.to_string(), Value::Object(e));
        }
    }
    let c = clean_kind_layers(&Value::Object(t));
    match &c {
        Some(c) => {
            meta.insert("kindLayers".into(), Value::Object(c.clone()));
        }
        None => {
            meta.shift_remove("kindLayers");
        }
    }
    c
}

/// `kindLayersPayload(doc)`: the pieces the block's POINTs carry, numbered from 1, or None when the drawing has no
/// table. The text is JSON with every character outside printable ASCII written `\uXXXX`.
///
/// One difference from the reference, on purpose: a space is written ` ` too. A DXF reader trims the strings of
/// group 1000, so a piece that began or ended with a space would lose it; the reference's reader takes the escape as
/// the same character.
pub fn kind_layers_payload(doc: &Doc) -> Option<Vec<String>> {
    let t = clean_kind_layers(doc.meta.get("kindLayers")?)?;
    let mut o = Obj::new();
    o.insert("format".into(), Value::String(PAYLOAD.into()));
    o.insert("version".into(), Value::from(1));
    o.insert("kinds".into(), Value::Object(t));
    let json = serde_json::to_string(&Value::Object(o)).ok()?;
    let mut text = String::with_capacity(json.len());
    let mut units = [0u16; 2];
    for c in json.chars() {
        if matches!(c, '\u{21}'..='\u{7e}') {
            text.push(c);
        } else {
            for u in c.encode_utf16(&mut units) {
                text.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    // ASCII from here on: a piece is 230 characters
    let mut points = Vec::new();
    for piece in text.as_bytes().chunks(CHUNK) {
        let n = points.len().saturating_add(1);
        points.push(format!("{PREFIX}{n}:{}", String::from_utf8_lossy(piece)));
    }
    Some(points)
}

/// `kindLayersFromPayload(ents)`: the table from the block's texts (each POINT's first CADCRAFT string), in any order;
/// None when there is no piece, the text is over 200,000 characters, it is not our JSON, or nothing in it is worth
/// keeping.
pub fn kind_layers_from_payload<'a>(texts: impl IntoIterator<Item = &'a str>) -> Option<Obj> {
    let mut parts: Vec<(u32, &str)> = Vec::new();
    for s in texts {
        let Some(rest) = s.strip_prefix(PREFIX) else { continue };
        let Some((n, piece)) = rest.split_once(':') else { continue };
        if n.is_empty() || n.len() > 7 || !n.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(n) = n.parse::<u32>() {
            parts.push((n, piece));
        }
    }
    if parts.is_empty() {
        return None;
    }
    parts.sort_by_key(|p| p.0);
    let mut text = String::new();
    let mut units = 0usize;
    for (_, piece) in parts {
        units = units.saturating_add(len16(piece));
        if units > MAX_TEXT {
            return None;
        }
        text.push_str(piece);
    }
    from_text(&text)
}

/// The table from the payload's joined text (untrusted).
pub fn from_text(text: &str) -> Option<Obj> {
    if len16(text) > MAX_TEXT {
        return None;
    }
    from_value(&serde_json::from_str::<Value>(text).ok()?)
}

/// The table from the payload's parsed JSON: `{ format: "cadcraft-kindlayers", version: 1, kinds }`.
pub fn from_value(o: &Value) -> Option<Obj> {
    if o.get("format").and_then(Value::as_str) != Some(PAYLOAD) || o.get("version").and_then(Value::as_f64) != Some(1.0) {
        return None;
    }
    clean_kind_layers(o.get("kinds")?)
}

/// kind-layers-ui.js `withKind(table, kind, name, notPrinted)`: the table after one kind's layer is set (an empty
/// name: back to the current layer), cleaned.
pub fn with_kind(table: Option<&Value>, kind: &str, name: &str, not_printed: bool) -> Option<Obj> {
    let mut t = table.and_then(Value::as_object).cloned().unwrap_or_default();
    let n = js::trim(name);
    if n.is_empty() {
        t.shift_remove(kind);
    } else {
        let mut e = Obj::new();
        e.insert("layer".into(), Value::String(n.to_string()));
        if not_printed {
            e.insert("plot".into(), Value::Bool(false));
        }
        t.insert(kind.to_string(), Value::Object(e));
    }
    clean_kind_layers(&Value::Object(t))
}

/// kind-layers-ui.js `setKindTable(doc, kind, name, notPrinted)`: set one kind's layer as one undo step
/// (`KINDLAYERS`) → false, and nothing changed, when the name is one a file would refuse.
pub fn set_kind_table(doc: &mut Doc, kind: &str, name: &str, not_printed: bool) -> Result<bool, DocError> {
    let next = with_kind(doc.meta.get("kindLayers"), kind, name, not_printed);
    if !js::trim(name).is_empty() && !next.as_ref().is_some_and(|t| t.contains_key(kind)) {
        return Ok(false);
    }
    let mut patch = Obj::new();
    patch.insert("kindLayers".into(), next.map_or(Value::Null, Value::Object));
    doc.change("KINDLAYERS", |d| d.set_meta(&patch))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::Color;
    use serde_json::json;

    fn with_table(t: Value) -> Doc {
        let mut d = Doc::new();
        let mut patch = Obj::new();
        patch.insert("kindLayers".into(), t);
        d.change("t", |d| d.set_meta(&patch)).expect("set");
        d
    }

    /// test-cadcraft.mjs "A layer for each kind of new object": the cleaning of an untrusted table. The second and
    /// third values were run under node (`cleanKindLayers` of the 0.14.0 module).
    #[test]
    fn a_table_is_cleaned_to_known_kinds_and_valid_names() {
        let c = clean_kind_layers(
            &json!({"dimension": {"layer": "a/b"}, "bogus": {"layer": "X"}, "hatch": "H1", "text": {"layer": "T", "color": 999}}),
        )
        .expect("two kinds stay");
        assert_eq!(c.keys().collect::<Vec<_>>(), ["text", "hatch"], "a bad layer name and an unknown kind are dropped");
        assert_eq!(Value::Object(c), json!({"text": {"layer": "T"}, "hatch": {"layer": "H1"}}));
        assert_eq!(clean_kind_layers(&Value::Null), None);
        assert_eq!(clean_kind_layers(&json!([])), None);
        assert_eq!(clean_kind_layers(&json!({})), None, "empty or odd input: no table");
        let c = clean_kind_layers(&json!({
            "xref": {"layer": "  XR  ", "color": 257, "lt": "DASHED", "plot": false, "more": 1},
            "viewport": {"layer": "V", "color": 2.5, "lt": "a|b", "plot": 0},
            "cloud": {"layer": "x".repeat(256)},
            "leader": ["L"],
            "table": {"layer": 7}
        }))
        .expect("two kinds stay");
        assert_eq!(
            Value::Object(c),
            json!({"viewport": {"layer": "V"}, "xref": {"layer": "XR", "color": 257, "lt": "DASHED", "plot": false}})
        );
    }

    /// test-cadcraft.mjs: "no table: layerForNew gives the current layer, or the kind's old default" and "viewport
    /// kind: the table wins over the old default".
    #[test]
    fn a_new_object_takes_the_table_s_layer_then_the_kind_s_default_then_the_current_layer() {
        let d = Doc::new();
        assert_eq!(layer_for_new(&d, Some("dimension"), None), "0");
        assert_eq!(layer_for_new(&d, Some("viewport"), Some("Viewports")), "Viewports");
        let d = with_table(json!({"viewport": {"layer": "VP-NOPRINT", "plot": false}, "dimension": {"layer": "A-DIMS", "color": 3}}));
        assert_eq!(layer_for_new(&d, Some("viewport"), Some("Viewports")), "VP-NOPRINT");
        assert_eq!(layer_for_new(&d, Some("dimension"), None), "A-DIMS");
        assert_eq!(layer_for_new(&d, Some("hatch"), None), "0", "a kind with no entry: the current layer");
        assert_eq!(layer_for_new(&d, None, None), "0", "an object of no kind: the current layer");
    }

    /// test-cadcraft.mjs: "the table alone does not make the layer", "layer made with the table's colour", "the layer
    /// made for viewports does not print", "undo removes the dimension; the layer made for it stays".
    #[test]
    fn the_layer_is_made_when_an_object_first_needs_it_with_the_table_s_look() {
        let mut d = with_table(
            json!({"dimension": {"layer": "A-DIMS", "color": 3, "lt": "DASHED"}, "viewport": {"layer": "VP-NOPRINT", "plot": false}}),
        );
        assert!(!d.layers.contains_key("A-DIMS"), "the table alone does not make the layer");
        let n0 = d.count();
        let line = |layer: &str| crate::Entity::from_value(&json!({"type": "line", "layer": layer, "x1": 0, "y1": 0, "x2": 1, "y2": 0}));
        d.change("add", |d| d.add(line("A-DIMS")).map(|_| ())).expect("added");
        let l = d.layers.get("A-DIMS").expect("made");
        assert_eq!((l.color.clone(), l.linetype.as_deref(), l.plot), (Color::Num(3.0), Some("DASHED"), true));
        d.change("add", |d| d.add(line("VP-NOPRINT")).map(|_| ())).expect("added");
        assert!(!d.layers.get("VP-NOPRINT").expect("made").plot, "the layer made for viewports does not print");
        d.change("add", |d| d.add(line("Plain")).map(|_| ())).expect("added");
        let p = d.layers.get("Plain").expect("made");
        assert_eq!(
            (p.color.clone(), p.linetype.as_deref(), p.plot),
            (Color::Num(7.0), Some("Continuous"), true),
            "no entry: a new layer's defaults"
        );
        d.undo();
        d.undo();
        d.undo();
        assert!(d.count() == n0 && d.layers.contains_key("A-DIMS"), "undo removes the object; the layer made for it stays");
        // a look handed over wins over the table's
        let made = ensure_layer(&mut d, "Other", Some(&json!({"color": 5})));
        assert_eq!(made.color, Color::Num(5.0));
        assert_eq!(
            ensure_layer(&mut d, "A-DIMS", Some(&json!({"color": 1}))).color,
            Color::Num(3.0),
            "a layer that exists is left as it is"
        );
    }

    /// kind-layers.js `setKindLayer` and kind-layers-ui.js `withKind` / `setKindTable` (test-cadcraft.mjs: "settings
    /// rows: set with Not printed, empty puts it back to Current layer").
    #[test]
    fn one_kind_is_set_and_cleared_and_a_bad_name_is_refused() {
        assert_eq!(with_kind(None, "dimension", "X", true).map(Value::Object), Some(json!({"dimension": {"layer": "X", "plot": false}})));
        assert_eq!(with_kind(Some(&json!({"dimension": {"layer": "X"}})), "dimension", "", false), None);
        let mut d = Doc::new();
        let steps = d.undo_stack.len();
        assert!(set_kind_table(&mut d, "hatch", " A-HATCH ", false).expect("set"));
        assert_eq!(d.meta.get("kindLayers"), Some(&json!({"hatch": {"layer": "A-HATCH"}})));
        assert_eq!(d.undo_stack.len(), steps + 1, "one undo step");
        assert_eq!(d.undo_stack.last().map(|s| s.label.as_str()), Some("KINDLAYERS"));
        assert!(!set_kind_table(&mut d, "text", "a/b", false).expect("refused"), "a name a file would refuse");
        assert!(!set_kind_table(&mut d, "bogus", "X", false).expect("refused"), "an unknown kind");
        assert_eq!(d.undo_stack.len(), steps + 1, "a refusal changes nothing");
        assert!(set_kind_table(&mut d, "hatch", "", false).expect("cleared"));
        assert_eq!(layer_for_new(&d, Some("hatch"), None), "0", "back to the current layer");
        d.undo();
        assert_eq!(layer_for_new(&d, Some("hatch"), None), "A-HATCH");

        let mut meta = Obj::new();
        let look = json!({"color": 3, "plot": false});
        let c = set_kind_layer(&mut meta, "dimension", Some("A-DIMS"), look.as_object()).expect("set");
        assert_eq!(Value::Object(c), json!({"dimension": {"layer": "A-DIMS", "color": 3, "plot": false}}));
        assert_eq!(
            set_kind_layer(&mut meta, "nope", Some("X"), None).map(Value::Object),
            Some(json!({"dimension": {"layer": "A-DIMS", "color": 3, "plot": false}}))
        );
        assert_eq!(set_kind_layer(&mut meta, "dimension", None, None), None);
        assert!(!meta.contains_key("kindLayers"), "the last kind cleared: no table");
    }

    /// The payload a file carries. For a table with no space in it the pieces are exactly what `kindLayersPayload` of
    /// the 0.14.0 module wrote under node. With a space they differ in that one character (` `, see
    /// [`kind_layers_payload`]); the reference's `kindLayersFromPayload` read those pieces back to the same table, in
    /// either order (run under node).
    #[test]
    fn the_table_rides_a_file_as_numbered_pieces_of_ascii_json() {
        let table = |vp: &str| {
            json!({
                "dimension": {"layer": "A-DIMS", "color": 3, "lt": "DASHED"}, "hatch": {"layer": "A-HATCH"},
                "viewport": {"layer": vp, "plot": false}, "xref": {"layer": "XR"}, "picture": {"layer": "IMG"},
                "centermark": {"layer": "CM"}
            })
        };
        let pts = kind_layers_payload(&with_table(table("Vp-\u{fc}n\u{ef}"))).expect("a table");
        assert_eq!(
            pts,
            [
                "CCKINDLAYERS:1:{\"format\":\"cadcraft-kindlayers\",\"version\":1,\"kinds\":{\"dimension\":{\"layer\":\"A-DIMS\",\"color\":3,\"lt\":\"DASHED\"},\"hatch\":{\"layer\":\"A-HATCH\"},\"viewport\":{\"layer\":\"Vp-\\u00fcn\\u00ef\",\"plot\":false},\"centermark\":{\"layer\":\"CM\"},\"picture\":{\"l",
                "CCKINDLAYERS:2:ayer\":\"IMG\"},\"xref\":{\"layer\":\"XR\"}}}",
            ]
        );
        let spaced = table("Vp \u{fc}n\u{ef}");
        let pts = kind_layers_payload(&with_table(spaced.clone())).expect("a table");
        assert_eq!(
            pts,
            [
                "CCKINDLAYERS:1:{\"format\":\"cadcraft-kindlayers\",\"version\":1,\"kinds\":{\"dimension\":{\"layer\":\"A-DIMS\",\"color\":3,\"lt\":\"DASHED\"},\"hatch\":{\"layer\":\"A-HATCH\"},\"viewport\":{\"layer\":\"Vp\\u0020\\u00fcn\\u00ef\",\"plot\":false},\"centermark\":{\"layer\":\"CM\"},\"picture",
                "CCKINDLAYERS:2:\":{\"layer\":\"IMG\"},\"xref\":{\"layer\":\"XR\"}}}",
            ]
        );
        assert!(pts.iter().all(|p| p.len() <= PREFIX.len() + 2 + CHUNK && p.is_ascii()));
        let want = clean_kind_layers(&spaced);
        // read back in any order, with strings of other records between
        let back = kind_layers_from_payload([pts[1].as_str(), "CCLAYERSTATES:0:[]", pts[0].as_str()]);
        assert_eq!(back, want);
        assert_eq!(kind_layers_payload(&Doc::new()), None, "a drawing with no table writes no record");
        // untrusted: no piece, not JSON, another format or version, nothing worth keeping, a text over the cap
        assert_eq!(kind_layers_from_payload(["CCKINDLAYERS:x:{}", "other"]), None);
        assert_eq!(kind_layers_from_payload(["CCKINDLAYERS:1:{not json"]), None);
        assert_eq!(kind_layers_from_payload(["CCKINDLAYERS:1:{\"format\":\"other\",\"version\":1,\"kinds\":{\"hatch\":\"H\"}}"]), None);
        assert_eq!(
            kind_layers_from_payload(["CCKINDLAYERS:1:{\"format\":\"cadcraft-kindlayers\",\"version\":2,\"kinds\":{\"hatch\":\"H\"}}"]),
            None
        );
        assert_eq!(
            kind_layers_from_payload(["CCKINDLAYERS:1:{\"format\":\"cadcraft-kindlayers\",\"version\":1,\"kinds\":{\"nope\":\"H\"}}"]),
            None
        );
        assert_eq!(
            kind_layers_from_payload(["CCKINDLAYERS:1:{\"format\":\"cadcraft-kindlayers\",\"version\":1,\"kinds\":{\"hatch\":\"H\"}}"])
                .map(Value::Object),
            Some(json!({"hatch": {"layer": "H"}}))
        );
        let big = format!(
            "CCKINDLAYERS:1:{{\"format\":\"cadcraft-kindlayers\",\"version\":1,\"kinds\":{{\"hatch\":\"H\"}},\"pad\":\"{}\"}}",
            "x".repeat(MAX_TEXT)
        );
        assert_eq!(kind_layers_from_payload([big.as_str()]), None, "a payload over 200,000 characters is not read");
        assert!(is_kind_layers_block("cadcraft_kindlayers") && !is_kind_layers_block("CADCRAFT_LAYERSTATES"));
    }
}
