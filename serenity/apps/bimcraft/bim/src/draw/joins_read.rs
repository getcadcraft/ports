//! joins-model.js, the parts that read and write numbers in the file without any mesh: the one material of an element, whether the
//! project holds joins, whether cutting solids exist, an element's world frame, and the net quantities a joined loser is given and gives
//! back (`takeQuantities`, `restoreQuantities`). Cutting a loser (`cutLoser`, `joinCuts`, `syncJoins`) stands on the boolean engine of
//! ifc/geo-bool.js, which this crate does not hold (see the ledger).

use std::collections::HashSet;

use cc_io_ifc::model::{Id, id_key};

use crate::api::R;
use crate::draw::joins_model::{JOIN_DEDUCT_PSET, JOIN_PSET, JoinElement};
use crate::draw::writer::{QRow, W, round6, row, scale_t};
use crate::wapi::P;

fn qto_of(kind: &str) -> &'static str {
    match kind {
        "wall" => "Qto_WallBaseQuantities",
        "floor" => "Qto_SlabBaseQuantities",
        "column" => "Qto_ColumnBaseQuantities",
        _ => "Qto_BeamBaseQuantities",
    }
}
fn area_of(kind: &str) -> Option<&'static str> {
    match kind {
        "wall" => Some("NetSideArea"),
        "floor" => Some("NetArea"),
        _ => None,
    }
}
/// `materialKey(w, id)`: the one material an element is made of (lower case), empty when it has none or several
pub fn material_key(w: &mut W<'_>, id: Id) -> R<String> {
    fn walk(w: &mut W<'_>, r: Option<Id>, depth: u32, seen: &mut HashSet<u64>, names: &mut Vec<String>) -> R<()> {
        let Some(r) = r else { return Ok(()) };
        let Some(l) = w.line(r)? else { return Ok(()) };
        if depth > 6 || !seen.insert(id_key(r)) {
            return Ok(());
        }
        let up = |n: &str| l.a(n).href();
        for (k, many) in
            [("ForLayerSet", false), ("ForProfileSet", false), ("MaterialLayers", true), ("MaterialProfiles", true), ("Materials", true)]
        {
            if l.get(k).is_some_and(|v| !matches!(v, crate::wapi::JV::Null | crate::wapi::JV::Derived)) {
                if many {
                    for h in l.a(k).hrefs() {
                        walk(w, Some(h), depth + 1, seen, names)?;
                    }
                } else {
                    walk(w, up(k), depth + 1, seen, names)?;
                }
                return Ok(());
            }
        }
        if l.get("Material").is_some() {
            return walk(w, up("Material"), depth + 1, seen, names);
        }
        if l.a("Name").truthy() {
            let n = crate::js::lower(crate::js::trim(&l.a("Name").text_or_empty())).to_string();
            if !names.contains(&n) {
                names.push(n);
            }
        }
        Ok(())
    }
    let mut def = w.material_rel(id)?.and_then(|m| m.1);
    if def.is_none() {
        for rid in w.ids("IFCRELDEFINESBYTYPE") {
            let r = w.must(rid)?;
            if r.a("RelatedObjects").hrefs().iter().any(|h| id_key(*h) == id_key(id)) {
                def = match r.a("RelatingType").href() {
                    Some(t) => w.material_rel(t)?.and_then(|m| m.1),
                    None => None,
                };
                break;
            }
        }
    }
    let mut names = Vec::new();
    walk(w, def, 0, &mut HashSet::new(), &mut names)?;
    Ok(if names.len() == 1 { names.remove(0) } else { String::new() })
}
/// `anyJoin(w)`: the project holds a join list
pub fn any_join(w: &mut W<'_>) -> R<bool> {
    match w.ids("IFCPROJECT").first().copied() {
        Some(pj) => Ok(w.read_pset(pj, JOIN_PSET)?.is_some()),
        None => Ok(false),
    }
}
/// `hasCutters(w)`: at least one cutting solid
pub fn has_cutters(w: &mut W<'_>) -> R<bool> {
    for id in w.ids("IFCGROUP") {
        if w.read_pset(id, "CadCraft_Cutter")?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}
/// `frameOfElement(w, id)`: an element's placement in the world, mm
pub fn frame_of_element(w: &mut W<'_>, id: Id) -> R<[f64; 16]> {
    let lp = w.must(id)?.a("ObjectPlacement").href();
    match lp {
        Some(p) => Ok(scale_t(&w.api.world(p)?, w.unit_mm)),
        None => Err(crate::api::JsErr("Cannot read properties of undefined (reading 'value')".into())),
    }
}
/// `quantity(w, id, set, name)`: a quantity of the element's set, None when it has none
fn quantity(w: &mut W<'_>, id: Id, set: &str, name: &str) -> R<Option<f64>> {
    let Some((_, _, d)) = w.def_named(id, set)? else { return Ok(None) };
    for h in d.a("Quantities").hrefs() {
        let q = w.must(h)?;
        if q.a("Name").val_str().as_deref() == Some(name) {
            let v = if name == "NetVolume" { q.a("VolumeValue") } else { q.a("AreaValue") };
            return Ok(Some(v.val().number()));
        }
    }
    Ok(None)
}
fn text_of(ps: &std::collections::HashMap<String, P>, k: &str) -> Option<String> {
    ps.get(k).map(P::string).filter(|s| !s.is_empty())
}
/// `restoreQuantities(w, E)`: the losers get the numbers they had before their joins (unless something has written new ones since)
pub fn restore_quantities(w: &mut W<'_>, list: &[JoinElement]) -> R<()> {
    for e in list {
        let Some(rec) = w.read_pset(e.id, JOIN_DEDUCT_PSET)? else { continue };
        let Some(written) = text_of(&rec, "Written") else { continue };
        let set = qto_of(e.kind);
        if let Some(now) = quantity(w, e.id, set, "NetVolume")?
            && (now - crate::js::str_num(&written)).abs() < 1e-5
        {
            let base = rec.get("Base").map_or(f64::NAN, P::number);
            w.upsert_qto(e.id, set, &[("NetVolume".to_string(), "volume", base * 1e9)] as &[QRow])?;
        }
        if let (Some(aw), Some(name)) = (text_of(&rec, "AreaWritten"), area_of(e.kind))
            && let Some(a) = quantity(w, e.id, set, name)?
            && (a - crate::js::str_num(&aw)).abs() < 1e-5
        {
            let base = rec.get("AreaBase").map_or(f64::NAN, P::number);
            w.upsert_qto(e.id, set, &[(name.to_string(), "area", base * 1e6)] as &[QRow])?;
        }
        w.upsert_pset(e.id, JOIN_DEDUCT_PSET, &[row("Written", "IFCLABEL", P::s("")), row("AreaWritten", "IFCLABEL", P::s(""))])?;
    }
    Ok(())
}
/// `takeQuantities(w, e, volume, area)`: the loser's net numbers less what the join took out (the numbers before are kept to give back)
pub fn take_quantities(w: &mut W<'_>, e: &JoinElement, volume: f64, area: f64) -> R<()> {
    let set = qto_of(e.kind);
    let Some(base) = quantity(w, e.id, set, "NetVolume")? else { return Ok(()) };
    let net = round6(f64::max(0.0, base - volume));
    let mut props = vec![row("Base", "IFCVOLUMEMEASURE", P::Num(round6(base))), row("Written", "IFCVOLUMEMEASURE", P::Num(net))];
    w.upsert_qto(e.id, set, &[("NetVolume".to_string(), "volume", net * 1e9)] as &[QRow])?;
    let name = area_of(e.kind);
    let base_a = match name {
        Some(n) if area > 0.0 => quantity(w, e.id, set, n)?,
        _ => None,
    };
    match (name, base_a) {
        (Some(n), Some(ba)) => {
            let net_a = round6(f64::max(0.0, ba - area));
            w.upsert_qto(e.id, set, &[(n.to_string(), "area", net_a * 1e6)] as &[QRow])?;
            props.push(row("AreaBase", "IFCAREAMEASURE", P::Num(round6(ba))));
            props.push(row("AreaWritten", "IFCAREAMEASURE", P::Num(net_a)));
        }
        _ => props.push(row("AreaWritten", "IFCLABEL", P::s(""))),
    }
    w.upsert_pset(e.id, JOIN_DEDUCT_PSET, &props)?;
    Ok(())
}
/// `defaultWinner(w, x, y, pr)`: the one of the two the section priorities put first (their overrides included); equal = the first.
/// → true when it is `y`
pub fn default_winner(w: &mut W<'_>, x: &JoinElement, y: &JoinElement, pr: Option<&crate::draw::cut_priority::CutPriorities>) -> R<bool> {
    use std::collections::HashMap;

    use crate::draw::cut_priority::read_cut_priorities;
    use crate::draw::section_cut_priority::{Element, category_of_class, cut_priority};
    let own_pr;
    let pr = match pr {
        Some(p) => p,
        None => {
            own_pr = read_cut_priorities(w, 0.0)?;
            &own_pr
        }
    };
    let key = |k: f64| crate::js::num_str(k);
    let types: HashMap<String, f64> = pr.types.iter().map(|(k, v)| (key(*k), *v)).collect();
    let cats: HashMap<String, f64> = pr.cats.iter().map(|(k, v)| ((*k).to_string(), *v)).collect();
    let mut p = |w: &mut W<'_>, e: &JoinElement| -> R<f64> {
        let up = w.must(e.id)?.up.to_string();
        let cls = {
            let mut c = up.chars();
            let tail = up.get(3..).unwrap_or("");
            match (up.len() > 3 && up.to_ascii_uppercase().starts_with("IFC"), c.nth(3)) {
                (true, Some(a)) => format!("Ifc{}{}", a.to_ascii_uppercase(), tail.get(1..).unwrap_or("").to_ascii_lowercase()),
                _ => up.clone(),
            }
        };
        let el = Element {
            key: None,
            category: Some(category_of_class(&cls).to_string()),
            type_key: pr.type_of.iter().find(|(k, _)| *k == e.id).map(|(_, t)| key(*t)),
            priority: pr.own.iter().find(|(k, _)| *k == e.id).map(|(_, v)| *v),
        };
        Ok(cut_priority(Some(&el), Some(&types), Some(&cats)))
    };
    let (px, py) = (p(w, x)?, p(w, y)?);
    Ok(py > px)
}
