//! pens.js (BimCraft 0.17.0), the pens kept in the file: the text of a view's pens (`penText`), reading a view's pens and line style from the
//! project's `CadCraft_ViewPens` property set (`readViewPens`, `readView`, `readViewHands`), and the property-set rows the writers make
//! (`setViewPens`, `setViewHand`, `setPensIn`, `setHandIn`, `copyViewPensIn`). The set is given as the JSON object `readPset` returns (name
//! to text); the writing of the rows into the model needs the ModelWriter and is not here.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use serde_json::{Map, Value as J, json};

use crate::hand_lines::norm_hand;
use crate::jsv::{jstr, sval, truthy};
use crate::pens::{clean_override, is_pen_view_key};

/// `penText(list, hand)`: the JSON text kept for a view.
pub fn pen_text(list: &[J], hand: Option<&J>) -> String {
    let h = norm_hand(hand);
    let pens: Vec<J> = list
        .iter()
        .map(|o| {
            let g = |k: &str| o.get(k).cloned().unwrap_or(J::Null);
            json!({ "id": g("id"), "scope": g("scope"), "weight": g("weight"), "dash": g("dash"), "color": g("color") })
        })
        .collect();
    let mut m = Map::new();
    m.insert("format".into(), jstr("cadcraft-viewpens"));
    m.insert("version".into(), json!(1));
    m.insert("pens".into(), J::Array(pens));
    if let Some(h) = h {
        m.insert("hand".into(), h);
    }
    J::Object(m).to_string()
}

fn parse_text(v: &J) -> Option<J> {
    if !truthy(Some(v)) {
        return None;
    }
    serde_json::from_str::<J>(&sval(Some(v))).ok().filter(|o| !o.is_null())
}
/// `readViewPens(w)`: view key to its cleaned overrides, in the order of the set.
pub fn read_view_pens(ps: Option<&J>) -> Vec<(String, Vec<J>)> {
    let mut out = vec![];
    for (k, v) in ps.and_then(J::as_object).into_iter().flatten() {
        if !is_pen_view_key(Some(&jstr(k))) || !truthy(Some(v)) {
            continue;
        }
        let Some(o) = parse_text(v) else { continue };
        if o.get("format").and_then(J::as_str) != Some("cadcraft-viewpens") {
            continue;
        }
        let Some(pens) = o.get("pens").and_then(J::as_array) else { continue };
        let list: Vec<J> = pens.iter().take(500).filter_map(|p| clean_override(Some(p))).collect();
        if !list.is_empty() {
            out.push((k.clone(), list));
        }
    }
    out
}
/// `readView(w, key)`: the stored object of a view, or None.
pub fn read_view(ps: Option<&J>, key: &str) -> Option<J> {
    let v = ps.and_then(|p| p.get(key))?;
    let o = parse_text(v)?;
    (o.get("format").and_then(J::as_str) == Some("cadcraft-viewpens")).then_some(o)
}
/// `readViewHands(w)`: view key to `{ hand, strength }` for the views drawn by hand.
pub fn read_view_hands(ps: Option<&J>) -> Vec<(String, J)> {
    let mut out = vec![];
    for k in ps.and_then(J::as_object).into_iter().flat_map(Map::keys) {
        if !is_pen_view_key(Some(&jstr(k))) {
            continue;
        }
        if let Some(h) = norm_hand(read_view(ps, k).as_ref().and_then(|o| o.get("hand"))) {
            out.push((k.clone(), h));
        }
    }
    out
}
fn cleaned(list: &[J]) -> Vec<J> {
    list.iter().filter_map(|o| clean_override(Some(o))).collect()
}
fn row(key: &str, l: &[J], h: Option<&J>) -> J {
    json!([[key, "IFCTEXT", if !l.is_empty() || h.is_some() { pen_text(l, h) } else { String::new() }]])
}
/// `setViewPens(key, list)`: the rows it writes. Err is the error key.
pub fn set_view_pens_rows(ps: Option<&J>, key: &str, list: &[J]) -> Result<J, String> {
    if !is_pen_view_key(Some(&jstr(key))) {
        return Err("model.err.pens.view".into());
    }
    Ok(set_pens_in_rows(ps, key, list))
}
/// `setPensIn(w, key, list)`: the rows.
pub fn set_pens_in_rows(ps: Option<&J>, key: &str, list: &[J]) -> J {
    let l = cleaned(list);
    let h = read_view_hands(ps).into_iter().find(|(k, _)| k == key).map(|x| x.1);
    row(key, &l, h.as_ref())
}
/// `setViewHand(key, hand)`: the rows; Err is the error key.
pub fn set_view_hand_rows(ps: Option<&J>, key: &str, hand: Option<&J>) -> Result<J, String> {
    if !is_pen_view_key(Some(&jstr(key))) {
        return Err("model.err.pens.view".into());
    }
    Ok(set_hand_in_rows(ps, key, hand))
}
/// `setHandIn(w, key, hand)`: the rows.
pub fn set_hand_in_rows(ps: Option<&J>, key: &str, hand: Option<&J>) -> J {
    let l = read_view_pens(ps).into_iter().find(|(k, _)| k == key).map(|x| x.1).unwrap_or_default();
    let h = norm_hand(hand);
    row(key, &l, h.as_ref())
}
/// `copyViewPensIn(w, from, to, inherited)`: `(rows, count)` or None when there is nothing to copy.
pub fn copy_view_pens_rows(ps: Option<&J>, from: &str, to: &str, inherited: Option<&J>) -> Option<(J, usize)> {
    let list = read_view_pens(ps).into_iter().find(|(k, _)| k == from).map(|x| x.1).unwrap_or_default();
    let h = read_view_hands(ps).into_iter().find(|(k, _)| k == from).map(|x| x.1).or_else(|| norm_hand(inherited));
    if (list.is_empty() && h.is_none()) || !is_pen_view_key(Some(&jstr(to))) {
        return None;
    }
    let n = if list.is_empty() { 1 } else { list.len() };
    Some((json!([[to, "IFCTEXT", pen_text(&list, h.as_ref())]]), n))
}
