//! kind-template-store.js (MW.289), view templates for ceiling plans, elevations, sections and 3D views: what each kind carries and
//! how a followed template is laid over a view. No DOM, no model access (the JavaScript 0.17.0 `app/kind-template-store.js`).

use serde_json::Value as J;

use crate::jsv::{get, truthy};

pub const KIND_PSET: &str = "CadCraft_KindTemplates";
pub const REFS_PSET: &str = "CadCraft_ViewTemplateRefs";
pub const KINDS: [&str; 4] = ["rcp", "elevation", "section", "3d"];

/// `TEMPLATE_KEYS[kind]`: the view settings a template of each kind carries (None for a kind without a table).
pub fn template_keys(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "plan" => &["cut", "top", "bottom", "depth", "hidden", "scale", "detail", "stairs", "display", "turn", "phase", "hand"],
        "rcp" => &["cut", "top", "scale", "detail", "hidden", "display", "underlay", "turn", "hand", "look"],
        "elevation" => &["detail", "scale", "crop", "depthCue", "display", "designChoice", "phase", "hand", "look", "noSheetRef"],
        "section" => {
            &["detail", "scale", "crop", "cutPriority", "depthCue", "display", "designChoice", "phase", "hand", "look", "noSheetRef"]
        }
        "3d" => &["look", "phase", "explode", "designChoice", "crop"],
        _ => return None,
    })
}
/// `sets(template, key)`: does the template set this key for a follower? (A crop, line style or look it does not have stays the
/// view's own.)
pub fn sets(template: Option<&J>, key: &str) -> bool {
    let Some(t) = template.filter(|t| truthy(Some(t))) else { return false };
    let kind = get(t, "kind").and_then(J::as_str).unwrap_or("");
    if !template_keys(kind).is_some_and(|k| k.contains(&key)) {
        return false;
    }
    !(matches!(key, "crop" | "hand" | "look") && !truthy(get(t, "settings").and_then(|s| get(s, key))))
}
