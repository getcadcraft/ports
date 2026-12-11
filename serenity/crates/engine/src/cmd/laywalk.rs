//! LAYWALK and LAYWALKSEL (laywalk.js `installLayerWalk`, CadCraft 0.14.0 MW.24): step through the layers of a drawing.
//! The walk itself is the window's (a view override); where the host has no window LAYWALK lists every layer with its
//! object counts and says which are empty. The rules are `cc_cad::laywalk`.

use cc_cad::laywalk::{layer_counts, purgeable};

use crate::engine::{Ctx, R};

/// LAYWALK: the host's Layer walk window, or the layers and what is on them. Nothing is changed.
pub async fn laywalk(c: Ctx) -> R {
    if c.sh().host.borrow_mut().layer_walk() {
        return Ok(());
    }
    let (counts, empty) = {
        let d = c.doc();
        (layer_counts(&d), purgeable(&d))
    };
    for (name, r) in counts.iter() {
        let vars = [("n", r.model.to_string()), ("blocks", r.blocks.to_string()), ("sheets", r.sheets.to_string())];
        let mut line = format!("  {name}  {}", c.tv("laywalk.count", &vars));
        if empty.contains(name) {
            line.push_str("  ");
            line.push_str(&c.t("laywalk.empty"));
        }
        c.print(&line);
    }
    Ok(())
}

/// LAYWALKSEL, the window's "Select objects" button: pick objects, and the window marks their layers (the walk shows
/// them).
pub async fn laywalksel(c: Ctx) -> R {
    let ids = c.select(Some(c.t("laywalk.select.prompt")), false).await?;
    if ids.is_empty() {
        return Ok(());
    }
    let mut layers: Vec<String> = Vec::new();
    {
        let d = c.doc();
        for id in &ids.0 {
            if let Some(n) = d.get(*id).and_then(|e| e.layer.clone())
                && !layers.contains(&n)
            {
                layers.push(n);
            }
        }
    }
    c.sh().host.borrow_mut().layer_walk_mark(&layers);
    c.print(&c.tv("laywalk.select.done", &[("n", layers.len().to_string())]));
    Ok(())
}
