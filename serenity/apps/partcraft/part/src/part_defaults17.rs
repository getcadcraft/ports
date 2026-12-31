//! `DEFAULTS[type]()` of the step types `defaults()` in part.rs did not have (the 0.17.0 JavaScript's starting values; the ones that take a kind or a mode come from the module of that step).

use serde_json::{Value, json};

/// The starting values of a step type the older table lacks, or `None`. `kind` is `props.kind ?? props.mode`.
pub fn defaults17(ty: &str, kind: Option<&str>) -> Option<Value> {
    Some(match ty {
        "pointpattern" => json!({"seeds": [], "sketch": null, "centers": false}),
        "addonfeature" => json!({"addon": "", "kind": "", "v": 1, "label": "", "addonName": "", "by": "0", "inputs": {}}),
        "reblend" => json!({"faces": [], "kind": "", "size": 0}),
        "braille" => {
            json!({"plane": {"kind": "base", "name": "top"}, "at": [0, 0], "angle": 0, "text": "abc", "dotDia": 1.5, "dotHeight": 0.5, "dotSpacing": 2.5, "cellSpacing": 6, "lineSpacing": 10, "plate": false, "margin": 3, "plateHeight": 0.6})
        }
        "outlines" => json!({"sketches": [], "op": "add"}),
        "pipe" => json!({"path": [], "op": "add", "d": 10, "wall": 0, "bend": 0, "capped": false}),
        "toolgroove" => json!({"tool": {"kind": "flat", "d": 10}, "path": [], "depth": 0, "shank": null, "op": "cut"}),
        "formfill" => {
            json!({"cage": {"format": "partcraft-form", "version": 1, "verts": [[-50, 0, -50], [0, 0, -50], [50, 0, -50], [-50, 0, 0], [0, 0, 0], [50, 0, 0], [-50, 0, 50], [0, 0, 50], [50, 0, 50]], "faces": [[0, 3, 4, 1], [1, 4, 5, 2], [3, 6, 7, 4], [4, 7, 8, 5]], "creases": [], "corners": [], "sym": null}, "hold": [], "sides": 4, "mode": "replace", "want": null, "level": null})
        }
        "split" => json!({"body": null, "tool": {"kind": "base", "name": "front"}, "keep": "both", "offset": 0}),
        "separate" => json!({"bodies": []}),
        "removebody" => json!({"bodies": []}),
        "offsetbody" => json!({"bodies": [], "d": 0.5}),
        "envelope" => json!({"bodies": [], "shape": "box", "axis": "z", "margin": 2, "sides": null}),
        "cells" => json!({"body": null, "planes": []}),
        "web" => json!({"sketch": null, "t": 3, "side": "mid", "join": true}),
        "panels" => json!({"body": null, "t": 18, "keepInside": false, "steps": []}),
        "weld" => {
            json!({"bodies": [], "off": [], "leg": 4, "width": 6, "height": 2, "tacks": false, "tackLength": 10, "pitch": 40, "gap": 0.5})
        }
        "slidepocket" => {
            json!({"target": null, "tools": [], "dir": {"kind": "world", "axis": "z"}, "flip": false, "gap": 0.2, "back": "flat"})
        }
        "boundaryfill" => json!({"bodies": [], "planes": [], "surfaces": [], "keep": []}),
        "sheetloft" => {
            json!({"a": null, "b": null, "tol": 0.5, "output": "bends", "reverse": false, "flipB": false, "t": 1, "r": 1, "k": 0.44, "reliefWidth": 2})
        }
        "sheetroll" => {
            json!({"sketch": null, "axis": null, "edge": null, "angle": 90, "reverse": false, "flip": false, "gap": 1, "radius": 20, "offsets": [0, 0], "relief": "rect", "reliefWidth": 2, "unroll": "middle", "unrollR": 50, "unrollL": 100})
        }
        "sheetgusset" => {
            json!({"bend": null, "style": "flat", "width": 6, "reach": 8, "count": 1, "from": 10, "spacing": "even", "flip": false})
        }
        "sheetflatcut" => json!({"sketch": null, "piece": null}),
        "sheetprojcut" => json!({"sketch": null, "through": "all", "flip": false, "tol": 0.005}),
        "plainthread" => json!({"side": "outside", "o": [0, 0, 0], "d": [0, 1, 0], "len": 1, "r": 1, "k": 0, "core": 0.5, "reach": 1.1}),
        "heal" => json!({"body": "_", "loose": 0.001, "sliver": 0.01, "flip": true, "close": true, "join": null}),
        "moveface" => json!({"faces": [], "dir": "normal", "distance": 5}),
        "splitface" => json!({"faces": [], "tool": {"kind": "base", "name": "right"}}),
        "offsetface" => json!({"faces": [], "distance": 5}),
        "mergefaces" => json!({"faces": [], "all": false}),
        "resizehole" => json!({"faces": [], "diameter": 0, "moveU": 0, "moveV": 0}),
        "tabslot" => json!({"faces": [], "layout": "count", "count": 3, "spacing": 30, "length": 0, "margin": 5, "gap": 0.1, "relief": 0}),
        "qrcode" => {
            json!({"plane": {"kind": "base", "name": "top"}, "at": [0, 0], "angle": 0, "text": "https://example.com", "ecc": "M", "size": 25, "depth": 0.6, "op": "add", "quiet": false, "nozzle": 0.4, "lines": 2})
        }
        "edgeprofile" => {
            json!({"edges": [], "bit": {"kind": "roundover", "name": "", "r": 6, "s": 0, "id": "std-ro6"}, "depth": 0, "flip": false})
        }
        "sketch3d" => json!({ "sketch3d": crate::sketch3d::new_sketch3d().to_json() }),
        "shape" => shape_defaults(kind.unwrap_or("box")),
        "hardware" => crate::hardware::hardware_defaults(kind.unwrap_or("standoff")).ok()?,
        "boxlid" => crate::boxlid::boxlid_defaults(kind.unwrap_or("sizes")),
        "cellgrid" => crate::cellgrid::cellgrid_defaults(),
        "member" => crate::weldment::weld_defaults_member(),
        "generated" => {
            json!({ "script": { "lang": "craft", "text": "" }, "inputs": {}, "op": "add", "up": "z", "gen": null, "mesh": null, "ran": "", "sheet": null })
        }
        _ => return None,
    })
}

/// `SHAPE_DEFAULTS.shape(kind)`.
pub fn shape_defaults(kind: &str) -> Value {
    let k = if crate::read_steps17::SHAPE_KINDS.contains(&kind) { kind } else { "box" };
    let mut o = json!({ "kind": k, "plane": { "kind": "base", "name": "top" }, "at": [0, 0], "angle": 0, "op": "add", "reverse": false });
    let extra = match k {
        "box" => json!({ "centred": true, "length": 40, "width": 30, "height": 20 }),
        "cylinder" => json!({ "diameter": 20, "height": 30 }),
        "cone" => json!({ "diameter": 20, "diameter2": 10, "height": 15 }),
        "sphere" => json!({ "diameter": 10 }),
        "torus" => json!({ "diameter": 30, "diameter2": 6 }),
        "tube" => json!({ "diameter": 20, "wall": 2, "height": 30 }),
        "pyramid" => json!({ "base": "polygon", "sides": 4, "diameter": 30, "length": 30, "width": 20, "height": 25, "top": 0 }),
        "wedge" => json!({ "length": 40, "width": 30, "height": 20, "topLength": 10, "topWidth": 30 }),
        "ellipsoid" => json!({ "diameter": 40, "diameter2": 20, "height": 10 }),
        _ => json!({ "form": "sphere", "diameter": 40, "height": 20 }),
    };
    if let (Some(a), Some(b)) = (o.as_object_mut(), extra.as_object()) {
        for (x, y) in b {
            a.insert(x.clone(), y.clone());
        }
    }
    o
}
