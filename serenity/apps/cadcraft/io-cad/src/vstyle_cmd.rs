//! vstyle-cmd.js (0.17.0): the names VISUALSTYLES, -VISUALSTYLES and VSSAVE show for a style. The commands themselves
//! (`installVstyle`: prompts, the manager dialog, printing) are the command table's.

use cc_cad::i18n::Catalog;

/// `isUserKey(k)` (vstyles.js): a style of the drawing's own is `u:` and its name.
pub fn is_user_key(k: &str) -> bool {
    k.starts_with("u:") && k.len() > 2
}

/// `readyLabel(k)`: a ready style's name in the language of the catalog (the key when the catalog has none).
pub fn ready_label(cat: &Catalog, k: &str) -> String {
    cat.t(&format!("model3d.style.{k}"), &[])
}

/// `keyLabel(k)`: a style's name for a list or a message.
pub fn key_label(cat: &Catalog, k: &str) -> String {
    if is_user_key(k) { k.chars().skip(2).collect() } else { ready_label(cat, k) }
}

/// `shownKey(doc, host)`: the style shown now: the drawing's current one (`currentOf(doc)`, '' when there is none), else the
/// 3D tab's, else `edges`.
pub fn shown_key(current: &str, host_style_key: Option<&str>) -> String {
    if !current.is_empty() {
        return current.to_string();
    }
    match host_style_key {
        Some(k) if !k.is_empty() => k.to_string(),
        _ => "edges".to_string(),
    }
}
