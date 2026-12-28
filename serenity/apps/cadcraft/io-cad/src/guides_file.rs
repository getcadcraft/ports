//! guides-file.js (CadCraft 0.17.0): the guide lines (`doc.meta.guides`) a drawing file keeps. They travel in an unused block
//! CADCRAFT_GUIDES whose POINTs carry the text pieces of one JSON record as CADCRAFT xdata ("CCGUIDES:<n>:<piece>").
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::doc::Doc;
use cc_cad::guides::{GuideSet, from_chunks, to_chunks};
use serde_json::Value;

use crate::cc_chunks;

pub const GUIDES_BLOCK: &str = "CADCRAFT_GUIDES";

/// `isGuidesBlock(name)`
pub fn is_guides_block(name: &str) -> bool {
    name.to_uppercase() == GUIDES_BLOCK
}

/// `guidesPayload(doc)`: the POINT texts (one string each) that carry the guides, or None when there are none.
pub fn guides_payload(doc: &Doc) -> Option<Vec<Vec<String>>> {
    let ch = to_chunks(doc.meta.get("guides")?)?;
    Some(ch.iter().enumerate().map(|(i, c)| vec![format!("CCGUIDES:{}:{c}", i + 1)]).collect())
}

/// `guidesFromPayload(ents)`: the guides an entity list (POINTs with `cc` xdata strings) carries, or None.
pub fn guides_from_payload(ents: &[Value]) -> Option<GuideSet> {
    let parts = cc_chunks::parts(ents, "CCGUIDES:");
    if parts.is_empty() {
        return None;
    }
    from_chunks(&parts)
}
