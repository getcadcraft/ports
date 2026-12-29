//! solids-words.js (MW.1658): the English words of the free Solid, used where the language files do not carry the key (a catalog string wins).
//! The table is sorted by key (generated from the JavaScript's `EN`); `solid.cut.takes` is the plural one (`Cuts {n} element, {v}` for one).

use crate::draw::tr;

/// `EN` of solids-words.js, sorted by key; for a plural key this is its `other` form.
pub const EN: &[(&str, &str)] = &[
    ("model.err.solid.angle", "The turn angle is between 0 and 360 degrees."),
    ("model.err.solid.axis", "The axis needs two different points."),
    ("model.err.solid.axisside", "The whole outline must be on one side of the axis (it may touch it)."),
    ("model.err.solid.cross", "The outline crosses itself."),
    ("model.err.solid.depth", "Give a depth on at least one side."),
    ("model.err.solid.face", "No flat face to measure to there."),
    ("model.err.solid.outline", "The outline needs at least three corners (or two arcs) and some area."),
    ("model.err.solid.taper", "That taper makes the outline cross itself. The largest that works here is {max}°."),
    ("model.solid.name", "Solid"),
    ("solid.angle", "Turn angle °"),
    ("solid.base", "Height above level"),
    ("solid.cat.beam", "Beam"),
    ("solid.cat.column", "Column"),
    ("solid.cat.footing", "Footing"),
    ("solid.cat.furniture", "Furniture"),
    ("solid.cat.generic", "Generic model"),
    ("solid.cat.member", "Member"),
    ("solid.cat.plate", "Plate"),
    ("solid.category", "Category"),
    ("solid.cut", "Cut"),
    ("solid.cut.curved", "A curved wall cannot be cut: the solid leaves it whole."),
    ("solid.cut.failed", "Something it meets could not be cut."),
    (
        "solid.cut.note",
        "A cut solid is shown see-through and removes its volume from walls, floors, roofs, ceilings, masses, beams, columns and other solids it meets. Curved walls cannot be cut.",
    ),
    ("solid.cut.takes", "Cuts {n} elements, {v}"),
    ("solid.d1", "Depth up or towards you"),
    ("solid.d2", "Depth down or away"),
    ("solid.draw", "Shape"),
    ("solid.draw.arc", "Arc"),
    ("solid.draw.circle", "Circle"),
    ("solid.draw.line", "Line"),
    ("solid.draw.polyline", "Polyline"),
    ("solid.draw.rect", "Rectangle"),
    ("solid.edit", "Edit the outline"),
    ("solid.edit.done", "Done editing"),
    ("solid.extrude", "Extrude"),
    ("solid.face", "Up to a face"),
    ("solid.face.again", "Pick another"),
    ("solid.face.off", "Remove the limit"),
    ("solid.face.pick", "Pick a face"),
    ("solid.face.taken", "Face taken."),
    ("solid.face.use3d", "Pick the face in the plan or the 3D view."),
    ("solid.hint.arc", "Arc: click the start, the end, then a point on the arc. The next arc starts where this one ended."),
    ("solid.hint.axis", "Turn: click the first point of the axis."),
    ("solid.hint.axis2", "Click the second point of the axis."),
    ("solid.hint.circle", "Click the centre, then a point on the circle."),
    ("solid.hint.closed", "Outline closed. Choose Extrude or Turn."),
    ("solid.hint.edit", "Click a corner to pick it up. Drawing a new closed outline replaces the old one."),
    ("solid.hint.edit2", "Click where the corner goes."),
    ("solid.hint.face", "Click a flat face in the 3D view, or an element or the solid itself in the plan."),
    ("solid.hint.line", "Click the start and end of each line; a click on the first point closes the outline."),
    ("solid.hint.polyline", "Click the corners; click the first point or press Enter to close. Backspace takes back."),
    ("solid.hint.rect", "Click two opposite corners."),
    ("solid.kind", "Made by"),
    ("solid.kind.extrude", "Extrude"),
    ("solid.kind.turn", "Turn about an axis"),
    ("solid.level", "Level"),
    ("solid.limit.behind", "The picked face is now on the other side of the outline. The last depth is kept."),
    ("solid.limit.flat", "The picked face now runs along the extrusion. The last depth is kept."),
    ("solid.limit.gone", "The picked face is gone or no longer flat. The last depth is kept."),
    ("solid.limit.on", "The depth follows the picked face."),
    ("solid.made", "Solid made: {v}"),
    ("solid.material", "Material"),
    ("solid.material.none", "None"),
    ("solid.name", "Solid"),
    ("solid.need.outline", "Draw a closed outline first."),
    ("solid.offset", "Distance behind the view plane"),
    ("solid.outline", "Outline"),
    ("solid.prop.name", "Name"),
    ("solid.sch.category", "Category"),
    ("solid.sch.cut", "Cut"),
    ("solid.sch.level", "Level"),
    ("solid.sch.material", "Material"),
    ("solid.sch.name", "Name"),
    ("solid.sch.title", "Solids"),
    ("solid.sch.volume", "Volume (m³)"),
    ("solid.sch.yes", "Yes"),
    ("solid.taper", "Taper °"),
    (
        "solid.tool.title",
        "Solid: draw an outline on a plan, work plane, section or elevation, then extrude it or turn it about an axis; it can also cut (command word SOLID)",
    ),
    ("solid.turn", "Turn"),
    ("solid.volume", "Volume"),
    ("solid.where", "Draw on"),
    ("solid.where.plan", "This plan"),
    ("solid.where.wp", "Work plane"),
];

/// `EN[key]` (the plural key's other form), or None.
pub fn en(key: &str) -> Option<&'static str> {
    EN.binary_search_by(|(k, _)| (*k).cmp(key)).ok().and_then(|i| EN.get(i)).map(|(_, v)| *v)
}
/// `t(key, vars)` after `solidWords()`: the catalog's text when it has the key, else the English word of the table.
pub fn solid_text(key: &str, vars: &[(&str, &str)]) -> String {
    let got = tr::t(key, vars);
    if got != key {
        return got;
    }
    let text = if key == "solid.cut.takes" && vars.iter().any(|(k, v)| *k == "n" && *v == "1") {
        "Cuts {n} element, {v}"
    } else {
        en(key).unwrap_or(key)
    };
    let mut out = text.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}
