//! laywalk.js (CadCraft 0.14.0, MW.24): LAYWALK, step through the layers of a drawing one at a time. The model; the
//! window is the interface's, the commands are cc-engine's.
//!
//! ```text
//! layer_counts(doc)           → layer → { model, blocks, sheets } objects per layer; a layer used only inside block
//!                               definitions is counted in `blocks` (not "empty")
//! match_layers(names, pattern) → the names a filter matches: `*` and `?`, case-blind, several patterns split by comma;
//!                               "" = all
//! walk_set(shown)             → the upper-case names the view draws while walked
//! keep_plan(doc, shown)       → { on, off, current } the layer-table edit for "keep on close"
//! apply_keep(doc, shown)      → that edit as one undo step (`LAYWALK`)
//! purgeable(doc)              → the layers with no object anywhere, never 0, Defpoints, the current layer or a linked
//!                               drawing's
//! purge_layers(doc, names)    → delete the empty ones named, one undo step
//! ```
//!
//! The walk itself is a view override only: no change of the drawing, no undo step, plots and saved files never see it.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::doc::{Doc, DocError};
use crate::layertools::change_layers;
use crate::omap::OMap;

/// Objects on one layer: in the model, in block definitions, on the sheets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub model: usize,
    pub blocks: usize,
    pub sheets: usize,
}

impl Count {
    pub fn total(&self) -> usize {
        self.model.saturating_add(self.blocks).saturating_add(self.sheets)
    }
}

/// `layerCounts(doc)`: every layer of the table (in its order), then any layer only an object names. An object with
/// no layer counts on layer 0.
pub fn layer_counts(doc: &Doc) -> OMap<String, Count> {
    let mut m: OMap<String, Count> = OMap::new();
    for name in doc.layers.keys() {
        m.insert(name.clone(), Count::default());
    }
    fn bump(m: &mut OMap<String, Count>, layer: Option<&str>, f: impl FnOnce(&mut Count)) {
        let name = layer.unwrap_or("0");
        if !m.contains_key(name) {
            m.insert(name.to_string(), Count::default());
        }
        if let Some(c) = m.get_mut(name) {
            f(c);
        }
    }
    for e in doc.model() {
        bump(&mut m, e.layer.as_deref(), |c| c.model = c.model.saturating_add(1));
    }
    for l in &doc.layouts {
        for e in doc.space_entities(l.space) {
            bump(&mut m, e.layer.as_deref(), |c| c.sheets = c.sheets.saturating_add(1));
        }
    }
    for b in doc.blocks.values() {
        for e in b.entities.iter() {
            bump(&mut m, e.layer.as_deref(), |c| c.blocks = c.blocks.saturating_add(1));
        }
    }
    m
}

/// A UTF-16 unit as a case-blind regular expression compares it (the reference's patterns are `RegExp(…, 'i')`
/// without the `u` flag): its upper case when that is one unit, and never a letter outside ASCII for one inside.
fn canon(u: u16) -> u16 {
    let Some(c) = char::from_u32(u32::from(u)) else { return u };
    let mut up = c.to_uppercase();
    let (Some(first), None) = (up.next(), up.next()) else { return u };
    if !c.is_ascii() && first.is_ascii() {
        return u;
    }
    u16::try_from(u32::from(first)).unwrap_or(u)
}

/// What `.` of a regular expression does not match: the line ends.
fn line_end(u: u16) -> bool {
    matches!(u, 0x0a | 0x0d | 0x2028 | 0x2029)
}

/// One pattern against one name: `*` any run, `?` one unit, everything else itself (a dot is a dot), case-blind.
fn glob(pattern: &[u16], name: &[u16]) -> bool {
    const STAR: u16 = 0x2a;
    const ANY: u16 = 0x3f;
    let (mut pi, mut ni) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while let Some(n) = name.get(ni).copied() {
        match pattern.get(pi).copied() {
            Some(STAR) => {
                star = Some((pi, ni));
                pi = pi.saturating_add(1);
                continue;
            }
            Some(ANY) if !line_end(n) => {
                pi = pi.saturating_add(1);
                ni = ni.saturating_add(1);
                continue;
            }
            Some(c) if c != ANY && canon(c) == canon(n) => {
                pi = pi.saturating_add(1);
                ni = ni.saturating_add(1);
                continue;
            }
            _ => {}
        }
        // no match here: the last `*` takes one more unit (never a line end)
        let Some((sp, sn)) = star else { return false };
        if name.get(sn).copied().is_none_or(line_end) {
            return false;
        }
        pi = sp.saturating_add(1);
        ni = sn.saturating_add(1);
        star = Some((sp, ni));
    }
    while pattern.get(pi) == Some(&STAR) {
        pi = pi.saturating_add(1);
    }
    pi == pattern.len()
}

/// `matchLayers(names, pattern)`: the names any of the comma-separated patterns matches, in their order; an empty
/// pattern matches every name.
pub fn match_layers(names: &[String], pattern: &str) -> Vec<String> {
    let pats: Vec<Vec<u16>> =
        pattern.split(',').map(crate::js::trim).filter(|s| !s.is_empty()).map(|s| s.encode_utf16().collect()).collect();
    if pats.is_empty() {
        return names.to_vec();
    }
    names
        .iter()
        .filter(|n| {
            let units: Vec<u16> = n.encode_utf16().collect();
            pats.iter().any(|p| glob(p, &units))
        })
        .cloned()
        .collect()
}

/// `walkSet(shown)`: the upper-case names the view draws while the walk is on.
pub fn walk_set(shown: &[String]) -> BTreeSet<String> {
    shown.iter().map(|n| n.to_uppercase()).collect()
}

/// Which layers turn on and off when the walk is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeepPlan {
    pub on: Vec<String>,
    pub off: Vec<String>,
    /// the layer that becomes current (the first shown one) when the current layer is not shown
    pub current: Option<String>,
}

/// `keepPlan(doc, shown)`: the current layer is never turned off; the first shown layer becomes current instead.
pub fn keep_plan(doc: &Doc, shown: &[String]) -> KeepPlan {
    let keep: BTreeSet<&str> = shown.iter().map(String::as_str).collect();
    let (on, off): (Vec<String>, Vec<String>) = doc.layers.keys().cloned().partition(|n| keep.contains(n.as_str()));
    let current = if !keep.contains(doc.current.layer.as_str()) { on.first().cloned() } else { None };
    KeepPlan { on, off, current }
}

/// `applyKeep(doc, shown)`: the shown layers on, every other layer off, as one undo step (`LAYWALK`) → (changed, the
/// plan). Nothing shown: nothing changes. The reference also forgets the last LAYISO here (`doc.layIso = null`); that
/// memory is the session's, so the caller in cc-engine clears it.
pub fn apply_keep(doc: &mut Doc, shown: &[String]) -> Result<(bool, KeepPlan), DocError> {
    let plan = keep_plan(doc, shown);
    if plan.on.is_empty() {
        return Ok((false, plan));
    }
    let (changed, ()) = change_layers(doc, "LAYWALK", |s| {
        let cur = plan.current.clone().unwrap_or_else(|| s.current.clone());
        for l in &mut s.list {
            if plan.on.contains(&l.name) {
                l.on = true;
                if l.name == cur {
                    l.frozen = false;
                }
            } else {
                l.on = false;
            }
        }
        if let Some(c) = &plan.current {
            s.current = c.clone();
        }
    })?;
    Ok((changed, plan))
}

/// `ownedByLink(doc, name)`: a layer `Link|Layer` of a linked drawing that is attached.
fn owned_by_link(doc: &Doc, name: &str) -> bool {
    let Some((root, _)) = name.split_once('|') else { return false };
    if root.is_empty() {
        return false;
    }
    // xref.js `isXrefRoot`: a block that is a linked drawing itself (not one of its parts)
    let is_root = doc.blocks.get(root).and_then(|b| b.xref.as_ref()).is_some_and(|x| x.is_object() && x.get("of").is_none());
    is_root
        || doc.blocks.values().any(|b| {
            b.xref.as_ref().is_some_and(|x| x.is_object() && (x.get("of").and_then(Value::as_str) == Some(root) || b.name == root))
        })
}

/// `isPurgeable(doc, name, counts)`: nothing is on it anywhere, and it is not 0, Defpoints, the current layer or a
/// layer a linked drawing owns.
pub fn is_purgeable(doc: &Doc, name: &str, counts: &OMap<String, Count>) -> bool {
    if name == "0"
        || name.eq_ignore_ascii_case("defpoints")
        || name == doc.current.layer
        || !doc.layers.contains_key(name)
        || owned_by_link(doc, name)
    {
        return false;
    }
    counts.get(name).is_none_or(|c| c.total() == 0)
}

/// `purgeable(doc)`: the layers Purge may delete, in the table's order.
pub fn purgeable(doc: &Doc) -> Vec<String> {
    let counts = layer_counts(doc);
    doc.layers.keys().filter(|n| is_purgeable(doc, n, &counts)).cloned().collect()
}

/// What `purgeLayers` did: the layers deleted and the names it left (in use, fixed, current, unknown).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Purged {
    pub purged: Vec<String>,
    pub skipped: Vec<String>,
}

/// `purgeLayers(doc, names)`: delete the empty layers among `names` as one undo step (`LAYWALK`).
pub fn purge_layers(doc: &mut Doc, names: &[String]) -> Result<Purged, DocError> {
    let ok: BTreeSet<String> = purgeable(doc).into_iter().collect();
    let mut purged: Vec<String> = Vec::new();
    for n in names {
        if ok.contains(n) && !purged.contains(n) {
            purged.push(n.clone());
        }
    }
    let skipped: Vec<String> = names.iter().filter(|n| !ok.contains(*n)).cloned().collect();
    if purged.is_empty() {
        return Ok(Purged { purged, skipped });
    }
    let gone: BTreeSet<&str> = purged.iter().map(String::as_str).collect();
    doc.change("LAYWALK", |d| {
        let mut s = d.layer_state();
        s.list.retain(|l| !gone.contains(l.name.as_str()));
        d.set_layer_state(&s)
    })?;
    Ok(Purged { purged, skipped })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    /// The drawing the reference's test has when it reaches LAYWALK (test-cadcraft.mjs, "MW.24 LAYWALK"): a line on
    /// Walls, one on Doors and one on Notes, a block with a line on Walls and one with a line on Used, and the empty
    /// layers Empty1 and Used (Used only inside a block).
    fn sample() -> Doc {
        let mut d = Doc::new();
        d.load(&json!({
            "layers": [{"name": "Walls"}, {"name": "Doors"}, {"name": "Notes"}, {"name": "Empty1"}, {"name": "Used"}],
            "entities": [
                {"type": "line", "layer": "Walls", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
                {"type": "line", "layer": "Doors", "x1": 0, "y1": 5, "x2": 10, "y2": 5},
                {"type": "line", "layer": "Notes", "x1": 0, "y1": 9, "x2": 10, "y2": 9}
            ],
            "blocks": [
                {"name": "B", "base": {"x": 0, "y": 0}, "entities": [{"type": "line", "layer": "Walls", "x1": 0, "y1": 0, "x2": 1, "y2": 0}]},
                {"name": "B2", "base": {"x": 0, "y": 0}, "entities": [{"type": "line", "layer": "Used", "x1": 0, "y1": 0, "x2": 1, "y2": 0}]}
            ],
            "layouts": [{"name": "S", "paper": {"w": 420, "h": 297, "unit": "mm"}, "entities": [{"type": "line", "layer": "Notes", "x1": 0, "y1": 0, "x2": 5, "y2": 5}]}]
        }));
        d
    }

    /// test-cadcraft.mjs: "LAYWALK counts: objects per layer, blocks apart".
    #[test]
    fn objects_are_counted_per_layer_blocks_and_sheets_apart() {
        let d = sample();
        let c = layer_counts(&d);
        assert_eq!(c.get("Walls"), Some(&Count { model: 1, blocks: 1, sheets: 0 }));
        assert_eq!(c.get("Notes"), Some(&Count { model: 1, blocks: 0, sheets: 1 }));
        assert_eq!(c.get("0"), Some(&Count::default()));
        assert_eq!(c.get("Used"), Some(&Count { model: 0, blocks: 1, sheets: 0 }));
        let order: Vec<&String> = c.keys().collect();
        assert_eq!(order, ["0", "Walls", "Doors", "Notes", "Empty1", "Used"], "the table's order");
    }

    /// test-cadcraft.mjs: "matchLayers: * and ? wildcards, case-blind, a dot is a dot"; the last four were run under
    /// node (`matchLayers` of the 0.14.0 module).
    #[test]
    fn a_filter_is_wildcards_split_by_commas_and_case_blind() {
        assert_eq!(match_layers(&names(&["Walls", "Doors", "A-WALL", "a1"]), "a*"), names(&["A-WALL", "a1"]));
        assert_eq!(match_layers(&names(&["Walls", "Doors"]), "DOOR?"), names(&["Doors"]));
        assert_eq!(match_layers(&names(&["x.y", "xzy"]), "x.y"), names(&["x.y"]));
        assert_eq!(match_layers(&names(&["Walls", "Doors"]), "").len(), 2);
        assert_eq!(match_layers(&names(&["Walls", "Doors", "Notes"]), " w* , *es ,"), names(&["Walls", "Notes"]));
        assert_eq!(match_layers(&names(&["A(1)", "A[1]", "A+1", "a$1"]), "a(?),A[1],a+*,A$1"), names(&["A(1)", "A[1]", "A+1", "a$1"]));
        assert_eq!(match_layers(&names(&["\u{c9}cole", "\u{e9}cole", "ecole"]), "\u{e9}*"), names(&["\u{c9}cole", "\u{e9}cole"]));
        assert_eq!(match_layers(&names(&["abc", "abcabc", "ab"]), "*a*c"), names(&["abc", "abcabc"]));
    }

    #[test]
    fn the_walk_set_is_upper_case() {
        assert!(walk_set(&names(&["Walls"])).contains("WALLS"));
    }

    /// test-cadcraft.mjs: purgeable, keepPlan, applyKeep and purgeLayers, each with its undo.
    #[test]
    fn keeping_the_walk_and_purging_are_one_undo_step_each() {
        let mut d = sample();
        let pg = purgeable(&d);
        assert_eq!(pg, names(&["Empty1"]), "no object anywhere; a layer used only inside a block is not empty; never 0");
        let steps = d.undo_stack.len();
        let kp = keep_plan(&d, &names(&["Walls"]));
        assert_eq!(kp.on, names(&["Walls"]));
        assert_eq!(kp.current.as_deref(), Some("Walls"), "the first shown layer becomes current when the current one is not shown");
        assert!(kp.off.contains(&"Doors".to_string()));
        let (changed, plan) = apply_keep(&mut d, &names(&["Walls", "Doors"])).expect("kept");
        assert!(changed);
        assert_eq!(plan.current.as_deref(), Some("Walls"));
        let on: Vec<&str> = d.layers.values().filter(|l| l.on).map(|l| l.name.as_str()).collect();
        assert_eq!(on, ["Walls", "Doors"], "shown on, others off");
        assert_eq!((d.undo_stack.len(), d.current.layer.as_str()), (steps + 1, "Walls"));
        d.undo();
        assert!(d.layers.get("Notes").expect("Notes").on && d.undo_stack.len() == steps, "one undo brings the layers back");
        assert_eq!(d.current.layer, "0");
        // nothing shown: nothing changes
        let (changed, _) = apply_keep(&mut d, &[]).expect("nothing");
        assert!(!changed && d.undo_stack.len() == steps);

        let pr = purge_layers(&mut d, &names(&["Empty1", "0", "Used"])).expect("purged");
        assert_eq!(pr, Purged { purged: names(&["Empty1"]), skipped: names(&["0", "Used"]) });
        assert!(!d.layers.contains_key("Empty1") && d.layers.contains_key("Used"));
        assert_eq!(d.undo_stack.len(), steps + 1, "only the empty ones, one undo step");
        d.undo();
        assert!(d.layers.contains_key("Empty1"), "undo brings the purged layer back");
        // the current layer is never purged, though it is empty
        d.set_layer("Empty1", &crate::Obj::new(), true).expect("current");
        assert!(purgeable(&d).is_empty());
    }

    /// laywalk.js `applyKeep` read as source: the layer that is (or becomes) current is thawed, the others keep their
    /// freeze.
    #[test]
    fn keeping_thaws_the_current_layer_only() {
        let mut d = sample();
        let mut frozen = crate::Obj::new();
        frozen.insert("frozen".into(), Value::Bool(true));
        d.set_layer("Walls", &frozen, false).expect("frozen");
        d.set_layer("Doors", &frozen, false).expect("frozen");
        apply_keep(&mut d, &names(&["Walls", "Doors"])).expect("kept");
        assert!(!d.layers.get("Walls").expect("Walls").frozen, "Walls became current: thawed");
        assert!(d.layers.get("Doors").expect("Doors").frozen, "Doors is on but stays frozen");
    }

    /// laywalk.js `ownedByLink` read as source: `Plan|Walls` belongs to the linked drawing Plan while it is attached.
    #[test]
    fn a_linked_drawing_s_layers_are_not_purged() {
        let mut d = Doc::new();
        d.load(&json!({"layers": [{"name": "Plan|Walls"}, {"name": "Gone|Walls"}, {"name": "|odd"}]}));
        let mut plan = crate::Block::new("Plan", cc_geom::P2::new(0.0, 0.0), Vec::new());
        plan.xref = Some(json!({"path": "plan.dwg"}));
        d.change("T", |d| d.define_block(&plan).map(|_| ())).expect("linked");
        assert_eq!(purgeable(&d), names(&["Gone|Walls", "|odd"]));
    }
}
