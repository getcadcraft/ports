//! struct-types.js, the parts the footings and piles stand on: the IfcMaterial name of a material key, a size for a type name in the
//! file's own units, the type of an occurrence (made once, found again by class and name) and the occurrence's definition by it and
//! its material. A type with a profile set (`spec`) stands on the section catalogue of shapes/sections.js, which this crate does not
//! hold (see the ledger), so only types without one are made here.

use crate::api::R;
use crate::draw::writer::{W, round_d};
use crate::wapi::JV;
use cc_io_ifc::model::{Id, id_key};

/// `materialName(key)`: the IfcMaterial name written in the file
pub fn material_name(key: &str) -> &'static str {
    match key {
        "steel" => "Steel",
        "timber" => "Timber",
        _ => "Concrete",
    }
}
/// `sizeText(w, mm)`: whole millimetres, or inches when the file is in feet or inches
pub fn size_text(w: &W<'_>, mm: f64) -> String {
    let imperial = (w.unit_mm - 304.8).abs() < 0.01 || (w.unit_mm - 25.4).abs() < 0.01;
    if imperial { format!("{}\"", crate::js::num_str(round_d(mm / 25.4, 2))) } else { crate::js::num_str(crate::js::round(mm)) }
}
/// `typeFor(w, { cls, predefined, name })` without a profile set: the type of that class and name, made when the file has none. None in IFC2X3 for the classes it lacks.
pub fn type_for(w: &mut W<'_>, cls: &str, predefined: &str, name: &str) -> R<Option<Id>> {
    if !w.v4 && matches!(cls, "IFCFOOTINGTYPE" | "IFCPILETYPE") {
        return Ok(None);
    }
    for t in w.ids(cls) {
        if w.must(t)?.a("Name").val_str().as_deref() == Some(name) {
            return Ok(Some(t));
        }
    }
    let (g, oh, n) = (w.guid(), w.owner_history(), w.l(name));
    let id = w.make(cls, vec![g, oh, n, JV::Null, JV::Null, JV::Null, JV::Null, JV::Null, JV::Null, JV::e(predefined)])?;
    Ok(Some(id))
}
/// `setTyping(w, id, { cls, predefined, name, material })` (no profile set): the occurrence defined by that type (moved off another one) and given its material
pub fn set_typing(w: &mut W<'_>, id: Id, cls: &str, predefined: &str, name: &str, material: &str) -> R<()> {
    let ty = type_for(w, cls, predefined, name)?;
    if let Some(tid) = ty {
        for rid in w.ids("IFCRELDEFINESBYTYPE") {
            let r = w.must(rid)?;
            let objs = r.a("RelatedObjects").hrefs();
            if r.a("RelatingType").href().is_some_and(|x| id_key(x) == id_key(tid)) || !objs.iter().any(|h| id_key(*h) == id_key(id)) {
                continue;
            }
            let keep: Vec<JV> = objs.into_iter().filter(|h| id_key(*h) != id_key(id)).map(JV::H).collect();
            let mut l = w.touch(rid)?;
            if keep.is_empty() {
                w.api.delete(rid);
            } else {
                l.set("RelatedObjects", JV::L(keep));
                w.write(&mut l)?;
            }
        }
        w.relate_type(id, tid)?;
    }
    let cur = w.material_rel(id)?;
    let cur_line = match cur.and_then(|c| c.1) {
        Some(d) => w.line(d)?,
        None => None,
    };
    let class = cur_line.as_ref().map(|l| l.class.to_ascii_uppercase()).unwrap_or_default();
    let is_usage = class.ends_with("USAGE");
    let mat = w.material(material_name(material))?;
    if let (Some((rel, def)), Some(cl)) = (cur, &cur_line) {
        let def_is_mat = def.is_some_and(|d| id_key(d) == id_key(mat));
        if !is_usage && class == "IFCMATERIAL" && !def_is_mat {
            let nm = cl.a("Name").val_str().unwrap_or_default();
            if !["concrete", "timber", "steel"].iter().any(|m| nm == material_name(m)) {
                return Ok(());
            }
        }
        if !is_usage && def_is_mat {
            return Ok(());
        }
        let mut l = w.touch(rel)?;
        l.set("RelatingMaterial", JV::H(mat));
        w.write(&mut l)?;
        if is_usage && let Some(d) = def {
            w.touch(d)?;
            w.api.delete(d);
        }
        return Ok(());
    }
    if let Some((rel, def)) = cur {
        // the definition is gone from the file: the relation still names it, so it is replaced the same way
        let mut l = w.touch(rel)?;
        l.set("RelatingMaterial", JV::H(mat));
        w.write(&mut l)?;
        let _ = def;
        return Ok(());
    }
    w.associate_material(id, mat)?;
    Ok(())
}
