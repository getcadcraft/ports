//! room-bounds.js (BimCraft 0.17.0), the reader of the room separators: `readBounds` and `separatorLines`. A room separator is an
//! IfcVirtualElement (ObjectType ROOMSEPARATOR) with the pset CadCraft_BoundaryLine: Kind room, AX AY BX BY. model-slabs.js
//! (`storeyLoops`) reads them through `separatorLines` so the rooms follow them.

use cc_io_ifc::model::Id;

use crate::api::R;
use crate::draw::m::V2;
use crate::draw::walls::{ps_num, ps_str};
use crate::draw::writer::W;

/// `clean(s, n)` of area-schemes.js: control characters to spaces, runs of white space to one, trimmed, cut to n UTF-16 units
fn clean(s: &str, n: usize) -> String {
    let a: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let joined = a.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::js::slice16(crate::js::trim(&joined), n)
}

pub const BOUND_PSET: &str = "CadCraft_BoundaryLine";

/// A boundary line as `readBounds` reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    pub id: Id,
    pub guid: String,
    pub storey: Option<Id>,
    /// "room" | "area"
    pub kind: String,
    pub scheme: String,
    pub a: V2,
    pub b: V2,
    pub wall: String,
    /// centre | left | right
    pub face: String,
}

/// `readBounds(w, storey)`: the boundary lines (of one level when `storey` is given)
pub fn read_bounds(w: &mut W<'_>, storey: Option<Id>) -> R<Vec<Bound>> {
    let list = w.api.ids("IFCVIRTUALELEMENT", false);
    if list.is_empty() {
        return Ok(Vec::new());
    }
    let so = w.storey_of()?;
    let um = w.unit_mm;
    let mut out = Vec::new();
    for id in list {
        let Some(ps) = w.read_pset(id, BOUND_PSET)? else { continue };
        let st = so.get(&cc_io_ifc::model::id_key(id)).copied();
        if let Some(s) = storey
            && st != Some(s)
        {
            continue;
        }
        let face = ps_str(&ps, "Face");
        out.push(Bound {
            id,
            guid: w.must(id)?.a("GlobalId").val_str().unwrap_or_default(),
            storey: st,
            kind: if ps_str(&ps, "Kind") == "area" { "area".into() } else { "room".into() },
            scheme: clean(&ps_str(&ps, "Scheme"), 40),
            a: [ps_num(&ps, "AX") * um, ps_num(&ps, "AY") * um],
            b: [ps_num(&ps, "BX") * um, ps_num(&ps, "BY") * um],
            wall: ps_str(&ps, "Wall"),
            face: if ["centre", "left", "right"].contains(&face.as_str()) { face } else { "centre".into() },
        });
    }
    Ok(out)
}

/// `separatorLines(w, storey)`: the room separators of a level as lines for `planLoops`
pub fn separator_lines(w: &mut W<'_>, storey: Id) -> R<Vec<[V2; 2]>> {
    Ok(read_bounds(w, Some(storey))?.into_iter().filter(|b| b.kind == "room").map(|b| [b.a, b.b]).collect())
}
