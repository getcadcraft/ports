//! anno-symbols-ready.js (BimCraft 0.17.0): ready plan symbols for structural plans, drawn from general drafting practice. Each one becomes an
//! ordinary `annotation_symbol` family of the project. Sizes are PAPER millimetres round the origin. A symbol whose words differ from
//! placement to placement has the instance text parameter `Text` (`{Text}` in its text part): its default is here.
//!
//! `addReady(keys, t)` imports the chosen families through `op` (model-ops.js, `draw/wall_ops.rs`).

use std::collections::HashSet;

use serde_json::{Value as J, json};

use crate::anno_symbols::SYMBOL_TEXT;
use crate::api::R;
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::writer::W;
use crate::family_model::family_index;
use crate::family_ops::import_recipe_into;

fn line(id: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> J {
    json!({ "id": id, "kind": "line", "x0": num(x0), "y0": num(y0), "x1": num(x1), "y1": num(y1) })
}
fn num(v: f64) -> String {
    crate::js::num_str(v)
}
fn poly(id: &str, pts: &[[f64; 2]], closed: bool, fill: &str) -> J {
    json!({ "id": id, "kind": "poly", "pts": pts.iter().map(|p| json!([num(p[0]), num(p[1])])).collect::<Vec<_>>(), "closed": closed, "fill": fill })
}
fn circle(id: &str, cx: f64, cy: f64, r: f64, fill: &str) -> J {
    json!({ "id": id, "kind": "circle", "cx": num(cx), "cy": num(cy), "r": num(r), "fill": fill })
}
fn words(id: &str, x: f64, y: f64, h: f64) -> J {
    json!({ "id": id, "kind": "text", "x": num(x), "y": num(y), "h": num(h), "text": format!("{{{SYMBOL_TEXT}}}") })
}
/// A shaft along x with a filled half arrowhead at each end: up at the right, down at the left.
fn span_along_x() -> Vec<J> {
    vec![
        line("shaft", -12.0, 0.0, 12.0, 0.0),
        poly("head1", &[[12.0, 0.0], [8.5, 0.0], [8.5, 1.6]], true, "solid"),
        poly("head2", &[[-12.0, 0.0], [-8.5, 0.0], [-8.5, -1.6]], true, "solid"),
    ]
}
fn span_along_y() -> Vec<J> {
    vec![
        line("shaft2", 0.0, -12.0, 0.0, 12.0),
        poly("head3", &[[0.0, 12.0], [0.0, 8.5], [-1.6, 8.5]], true, "solid"),
        poly("head4", &[[0.0, -12.0], [0.0, -8.5], [1.6, -8.5]], true, "solid"),
    ]
}

/// One ready symbol: `{ key, nameKey, textKey, recipe }`.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadySymbol {
    pub key: String,
    pub name_key: String,
    pub text_key: Option<&'static str>,
    pub recipe: J,
}

fn symbol(id: &str, parts: Vec<J>, text_key: Option<&'static str>) -> ReadySymbol {
    let params =
        if text_key.is_some() { json!([{ "key": SYMBOL_TEXT, "kind": "text", "value": id, "instance": true }]) } else { json!([]) };
    ReadySymbol {
        key: format!("ready-str-{id}"),
        name_key: format!("annos.ready.{id}"),
        text_key,
        recipe: json!({ "format": "cadcraft-family", "version": 1, "key": format!("ready-str-{id}"), "name": id, "kind": "generic", "host": "none",
            "base": "", "category": "annotation_symbol", "params": params, "solids": [], "booleans": [], "symbol": { "mode": "symbol", "parts": parts } }),
    }
}

/// `READY_SETS`: `[(key, titleKey, symbols)]`.
pub fn ready_sets() -> Vec<(&'static str, &'static str, Vec<ReadySymbol>)> {
    let ax = || span_along_x();
    let ay = || span_along_y();
    let mut two = ax();
    two.extend(ay());
    let mut deck = ax();
    deck.push(words("words", 0.0, 4.0, 3.0));
    vec![(
        "structural",
        "annos.ready.set.structural",
        vec![
            symbol("one-way", ax(), None),
            symbol("two-way", two, None),
            symbol("deck-tag", deck, Some("annos.ready.text.deck")),
            symbol(
                "area-reinf",
                vec![
                    poly("bar", &[[-7.0, 2.5], [-10.0, 2.5], [-10.0, 0.0], [10.0, 0.0], [10.0, 2.5], [7.0, 2.5]], false, "none"),
                    line("extent", 0.0, -9.0, 0.0, 9.0),
                    circle("dot1", 0.0, 9.0, 0.9, "solid"),
                    circle("dot2", 0.0, -9.0, 0.9, "solid"),
                ],
                None,
            ),
            symbol(
                "bar-mark",
                vec![
                    circle("ring", 0.0, 0.0, 5.0, "none"),
                    words("words", 0.0, 0.0, 3.0),
                    poly("leader", &[[-3.54, -3.54], [-7.0, -7.0], [-12.0, -7.0]], false, "none"),
                ],
                Some("annos.ready.text.bar"),
            ),
            symbol(
                "top-layer",
                vec![poly("mark", &[[-3.0, -2.6], [3.0, -2.6], [0.0, 2.6]], true, "solid"), words("words", 6.0, 0.0, 3.5)],
                Some("annos.ready.text.top"),
            ),
            symbol(
                "bottom-layer",
                vec![poly("mark", &[[-3.0, 2.6], [3.0, 2.6], [0.0, -2.6]], true, "solid"), words("words", 6.0, 0.0, 3.5)],
                Some("annos.ready.text.bottom"),
            ),
        ],
    )]
}

/// `readyRecipe(sym, t)`: the family recipe with its name and default text in the person's language (`t` = key to words).
pub fn ready_recipe(sym: &ReadySymbol, t: &dyn Fn(&str) -> String) -> J {
    let mut r = sym.recipe.clone();
    if let Some(o) = r.as_object_mut() {
        o.insert("name".into(), J::String(t(&sym.name_key)));
    }
    if let Some(k) = sym.text_key
        && let Some(p) = r.get_mut("params").and_then(|p| p.get_mut(0)).and_then(J::as_object_mut)
    {
        p.insert("value".into(), J::String(t(k)));
    }
    r
}

/// `readyPresent(w)`: the family keys of the ready symbols that are in the project.
pub fn ready_present(w: &mut W) -> R<HashSet<String>> {
    let idx = family_index(w)?;
    let keys: HashSet<String> = ready_sets().into_iter().flat_map(|(_, _, s)| s).map(|s| s.key).collect();
    Ok(keys.into_iter().filter(|k| idx.groups.iter().any(|(g, _)| g == k)).collect())
}

/// `addReady(keys, t)`: the chosen ready symbols imported as families (the ones the project has already are left) → `{ id, ids, added }`.
pub fn add_ready(w: &mut W, ctx: &mut Ctx<'_>, keys: &[String], t: &dyn Fn(&str) -> String) -> R<J> {
    let chosen: Vec<ReadySymbol> = ready_sets().into_iter().flat_map(|(_, _, s)| s).filter(|s| keys.contains(&s.key)).collect();
    op(w, ctx, |w, _| {
        let mut added = 0;
        for s in &chosen {
            if family_index(w)?.groups.iter().any(|(g, _)| *g == s.key) {
                continue;
            }
            import_recipe_into(w, &ready_recipe(s, t))?;
            added += 1;
        }
        Ok(json!({ "id": null, "ids": [], "added": added }))
    })
}
