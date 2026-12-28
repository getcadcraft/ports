//! acis/messages.js — every sentence cc-acis says to a person, keys `ccacis.*` (docs/LANG.md § Shared libraries). Ported
//! from `modelcraft-0.17.0/app/acis/messages.js` (shipped unchanged by CadCraft, ModelCraft and PartCraft).
//!
//! The JS `msg(key, fill)` asks the page's catalog (`globalThis.ccI18n`) when it has the key, else uses the English table.
//! This crate loads no catalog: [`msg`] is the English table; [`msg_with`] takes the caller's catalog lookup first, as the
//! JS does. Fills are `{name}`; a fill that is not given leaves `{name}` as it is. `what` in a fill is always an ACIS record
//! name (`torus-surface`, `intcurve-curve` …): the same in every language.

/// `MESSAGES`: the English source of cc-acis' messages, in the JS's order.
pub const MESSAGES: &[(&str, &str)] = &[
    ("ccacis.why.no_data", "there is no ACIS data"),
    ("ccacis.why.not_acis", "it is not ACIS data"),
    ("ccacis.why.too_big", "it is larger than CadCraft reads (64 MB)"),
    ("ccacis.why.cut_off", "it is cut off"),
    ("ccacis.why.unknown_data", "it holds data CadCraft does not read"),
    ("ccacis.why.too_many_records", "it has more than 2 million records"),
    ("ccacis.why.too_many_fields", "one of its records is too long"),
    ("ccacis.why.too_deep", "its data is nested too deeply"),
    ("ccacis.not_drawn", "Not drawn yet (3D solids): {list}."),
    ("ccacis.nd.solid", "{n} solids whose ACIS data could not be read ({why})"),
    ("ccacis.nd.surface", "{n} faces on {what}, a surface not drawn yet"),
    ("ccacis.nd.curve", "{n} faces edged by {what}, a curve not drawn yet"),
    ("ccacis.nd.off_surface", "{n} faces on {what} whose edges are not on it"),
    ("ccacis.nd.off_curve", "{n} faces with an edge off its {what}"),
    ("ccacis.nd.layout", "{n} faces on {what} that could not be laid out"),
    ("ccacis.nd.loop_open", "{n} faces whose edges do not close"),
    ("ccacis.nd.cut_off", "{n} faces with a missing {what} (cut off or damaged data)"),
    ("ccacis.nd.too_many", "{n} faces past the limit of 2 million triangles"),
    ("ccacis.nd.wire_body", "{n} bodies with no faces"),
    ("ccacis.note.history", "{n} solids carry a history of earlier shapes; only the shape they have now is drawn."),
    ("ccacis.note.read", "{n} 3D solids drawn from their ACIS data ({faces} faces); they show as they are and cannot be edited."),
    (
        "ccacis.app.kept",
        "{n} 3D solids (ACIS) in this drawing: the 3D tab shows them as they are (they cannot be edited), and saving as DWG keeps them unchanged.",
    ),
    ("ccacis.app.blocks", "{n} of them are inside blocks: they are drawn wherever the block is placed."),
    (
        "ccacis.app.plan",
        "{n} 3D solids, surfaces and meshes are drawn in the plan view as a wireframe seen from above (not editable; saving as DWG keeps the solids and meshes as they are, surfaces are not saved).",
    ),
    ("ccacis.app.drawn", "3D solids: {solids} drawn, {faces} faces."),
    ("ccacis.app.left", "Limit reached: {n} copies of solids inside blocks are not drawn."),
    ("ccacis.app.dxf", "{n} 3D solids and meshes are not in this DXF: CadCraft writes them into DWG only. Save as DWG to keep them."),
    ("ccacis.app.import", "{n} 3D solids came in ({closed} closed, as solids)."),
    ("ccacis.q.h", "Curved faces of solids from other programs"),
    ("ccacis.q.coarse", "Coarse"),
    ("ccacis.q.normal", "Normal"),
    ("ccacis.q.fine", "Fine"),
    ("ccacis.q.custom", "Custom"),
    ("ccacis.q.angle", "Angle between facets (degrees)"),
    ("ccacis.q.sag", "Distance from the true face (file units, 0 = no limit)"),
    ("ccacis.q.edge", "Longest edge (file units, 0 = no limit)"),
    (
        "ccacis.q.note",
        "Finer curved faces look rounder but make more triangles: a heavier drawing, slower to open, draw and export. Used when a drawing with 3D solids from other programs opens, by Draw solids again, the plan lines, hidden-line views and STL, OBJ and GLB export. Kept in this app's settings, not written into the DWG.",
    ),
    ("ccacis.q.estimate", "About {n} triangles at this setting."),
    (
        "ccacis.q.limit",
        "Limit reached: {asked} would need more than {max} triangles, so the solids are drawn at {used}. No face is left out.",
    ),
    ("ccacis.q.limit.name", "{name}"),
    ("ccacis.q.limit.custom", "angle {angle}°, distance {sag}, longest edge {edge}"),
    ("ccacis.q.again", "Draw solids again"),
    ("ccacis.q.again.h", "How finely to draw the solids"),
    ("ccacis.q.again.apply", "Draw again"),
    ("ccacis.q.again.done", "Solids drawn again at {used}: {before} → {after} triangles."),
    ("ccacis.q.again.none", "This drawing has no 3D solids from other programs."),
    ("ccacis.q.import.h", "Curved faces of the 3D solids"),
    ("ccacis.q.import.text", "This file holds {n} 3D solids from other programs. How finely should their curved faces be drawn?"),
    ("ccacis.q.import.go", "Import"),
    ("ccacis.q.export", "Solids from other programs went into the file too: {n} triangles at the fineness chosen in Settings."),
    ("ccacis.q.open.go", "Open"),
    ("ccacis.q.used", "Curved faces drawn at {used}: {n} triangles."),
];

/// `MESSAGES[key]`
pub fn message(key: &str) -> Option<&'static str> {
    MESSAGES.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// `{name}` in `s` → its fill (`/\{(\w+)\}/g`); no fill: the text stays.
fn fill_in(s: &str, fill: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while let Some(&c0) = b.get(i) {
        if c0 == b'{' {
            let mut j = i + 1;
            while matches!(b.get(j), Some(c) if c.is_ascii_alphanumeric() || *c == b'_') {
                j += 1;
            }
            if j > i + 1 && b.get(j) == Some(&b'}') {
                let k = s.get(i + 1..j).unwrap_or("");
                match fill.iter().find(|(n, _)| *n == k) {
                    Some((_, v)) => out.push_str(v),
                    None => out.push_str(s.get(i..=j).unwrap_or("")),
                }
                i = j + 1;
                continue;
            }
        }
        // copy one character
        let ch = s.get(i..).and_then(|r| r.chars().next()).unwrap_or('\u{fffd}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `msg(key, fill)` with the English table: `msg("ccacis.nd.surface", &[("n", "2".into()), ("what", "torus-surface".into())])`
/// → "2 faces on torus-surface, a surface not drawn yet". A key not in the table comes back as the key.
pub fn msg(key: &str, fill: &[(&str, String)]) -> String {
    msg_with(key, fill, None)
}

/// `msg(key, fill)` where `catalog(key, fill)` is the page's own translation (None: it has no such key).
pub fn msg_with(key: &str, fill: &[(&str, String)], catalog: Option<&dyn Fn(&str, &[(&str, String)]) -> Option<String>>) -> String {
    if let Some(c) = catalog {
        if let Some(s) = c(key, fill) {
            return s;
        }
    }
    fill_in(message(key).unwrap_or(key), fill)
}
