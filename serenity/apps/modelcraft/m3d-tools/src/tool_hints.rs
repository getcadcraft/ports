//! tools.js helpers that are plain logic (the tool classes themselves are the page's): `pieceOf` (0.9 FX.30: the faces
//! and edges of the piece a face is part of, joining pieces through the faces as well as the edges), `planeText`,
//! `stoppedWords`, `boxLines`, `previewHint` and `liveArrayTip` (the tips and status lines, in the page's language).

use std::collections::HashMap;

use cc_m3d::def::Def;
use cc_m3d::model::Model;
use cc_m3d::ops::Sel;
use cc_m3d::vec::{BBox, M4, apply};

use crate::i18n::{t, t0};

/// `pieceOf(def, fid)`: the faces then the edges of the piece the face `fid` is part of. A face id the definition does
/// not have is a JS `TypeError` (`None`).
pub fn piece_of(def: &Def, fid: f64) -> Option<Vec<Sel>> {
    let key = |x: f64| x.to_bits();
    let mut vf: HashMap<u64, Vec<f64>> = HashMap::new();
    let mut ve: HashMap<u64, Vec<f64>> = HashMap::new();
    for (id, f) in def.faces.iter() {
        for l in &f.loops {
            for v in l {
                let s = vf.entry(key(*v)).or_default();
                if !s.contains(&id) {
                    s.push(id);
                }
            }
        }
    }
    for (id, e) in def.edges.iter() {
        for v in [e.a, e.b] {
            let s = ve.entry(key(v)).or_default();
            if !s.contains(&id) {
                s.push(id);
            }
        }
    }
    let (mut fids, mut eids): (Vec<f64>, Vec<f64>) = (vec![fid], vec![]);
    let mut seen_v: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut stack: Vec<f64> = Vec::new();
    let take_face = |id: f64, seen: &mut std::collections::HashSet<u64>, stack: &mut Vec<f64>| -> Option<()> {
        for l in &def.faces.get(id)?.loops {
            for v in l {
                if seen.insert(key(*v)) {
                    stack.push(*v);
                }
            }
        }
        Some(())
    };
    take_face(fid, &mut seen_v, &mut stack)?;
    while let Some(v) = stack.pop() {
        for id in ve.get(&key(v)).cloned().unwrap_or_default() {
            if !eids.contains(&id) {
                eids.push(id);
            }
            let e = def.edges.get(id)?;
            for w in [e.a, e.b] {
                if seen_v.insert(key(w)) {
                    stack.push(w);
                }
            }
        }
        for id in vf.get(&key(v)).cloned().unwrap_or_default() {
            if !fids.contains(&id) {
                fids.push(id);
                take_face(id, &mut seen_v, &mut stack)?;
            }
        }
    }
    Some(fids.into_iter().map(|id| Sel { t: "f".into(), id }).chain(eids.into_iter().map(|id| Sel { t: "e".into(), id })).collect())
}

/// `planeText(T)`: what the status line says after an arrow key on Rectangle, Circle or Polygon (0.15 FX.1149); None =
/// say the generic lock line. `plane_sel` is the plane selection's kind; `lock` is `None` (no lock), or the lock's `shift` flag.
pub fn plane_text(plane_sel: Option<&str>, lock: Option<bool>, lock_truthy: bool) -> Option<String> {
    if let Some(kind) = plane_sel {
        let colour = match kind {
            "axis-x" => "red",
            "axis-y" => "green",
            "axis-z" => "blue",
            _ => "undefined",
        };
        return Some(t0(&format!("m3d.tool.plane_{colour}")));
    }
    if lock == Some(true) {
        return Some(t0("m3d.tool.rect_plane_kept"));
    }
    if lock_truthy { None } else { Some(t0("m3d.tool.plane_off")) }
}

/// A placement by path: `placementAt(path)` → the placement's name and definition id.
fn placement_at(model: &Model, path: &[f64]) -> Option<(Option<String>, String)> {
    let mut def = model.defs.get("root");
    let mut inst: Option<&cc_m3d::def::Inst> = None;
    for iid in path {
        inst = def?.insts.get(*iid);
        let i = inst?;
        def = model.defs.get(&i.def);
    }
    inst.map(|i| (i.name.clone(), i.def.clone()))
}

/// What a stopped push or move touches, as `stoppedWords` names it: the placement's own name, else its definition's,
/// else "an object" (a placement) or "loose geometry" (no path). `by` as in [`stopped_words`].
pub fn stopped_name(model: &Model, by: Option<&[f64]>) -> String {
    let nonempty = by.filter(|p| !p.is_empty());
    let name = nonempty
        .and_then(|p| placement_at(model, p))
        .map(|(n, d)| n.filter(|n| !n.is_empty()).or_else(|| model.defs.get(&d).map(|d| d.name.clone())).unwrap_or_default())
        .unwrap_or_default();
    if name.is_empty() { t0(if nonempty.is_some() { "m3d.tool.touch_object" } else { "m3d.tool.touch_loose" }) } else { name }
}

/// `stoppedWords(h, by, plain)` (0.9 FX.30): what a stopped push or move touches, in words. `by` is collide's
/// `clamp(...).by` path (None = nothing in the way: the `plain` key).
pub fn stopped_words(model: &Model, by: Option<Option<&[f64]>>, plain: &str) -> String {
    let Some(path) = by else { return t0(plain) };
    t("m3d.tool.stopped_touching", &[("name", &stopped_name(model, path))])
}

/// One dashed edge of `box_lines`.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxLine {
    pub a: [f64; 3],
    pub b: [f64; 3],
}
/// `boxLines(bb, m)`: the twelve dashed edges of box bb under matrix m (kind 'axis', dashed).
pub fn box_lines(bb: Option<&BBox>, m: &M4) -> Vec<BoxLine> {
    let Some(bb) = bb else { return vec![] };
    let corner = |i: usize| {
        apply(
            m,
            [
                if i & 1 != 0 { bb.max[0] } else { bb.min[0] },
                if i & 2 != 0 { bb.max[1] } else { bb.min[1] },
                if i & 4 != 0 { bb.max[2] } else { bb.min[2] },
            ],
        )
    };
    [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]]
        .iter()
        .map(|[a, b]| BoxLine { a: corner(*a), b: corner(*b) })
        .collect()
}

/// A tool's preview, as far as `previewHint` reads it.
#[derive(Clone, Debug, Default)]
pub struct Preview {
    pub mode: Option<String>,
    pub tri_count: f64,
    pub seg_count: f64,
}
/// `previewHint(text, pv)` (0.14 MW.211): the tip of a tool that carries a preview, saying first when it shows less
/// than the whole thing.
pub fn preview_hint(text: &str, pv: Option<&Preview>) -> String {
    let Some(pv) = pv else { return text.to_string() };
    let mode = pv.mode.as_deref();
    if mode != Some("full") && (mode == Some("edges") || cc_m3d::js::truthy(pv.tri_count) || cc_m3d::js::truthy(pv.seg_count)) {
        let key = if mode == Some("edges") { "m3d.tool.preview_edges_only" } else { "m3d.tool.preview_box_only" };
        return format!("{} {text}", t0(key));
    }
    text.to_string()
}

/// `liveArrayTip(h, src, text)` (0.14 MW.212): after a copy of ONE group or component, whether a typed count keeps a
/// live array. `live` = the host's `liveArrays()` answer (None: the host has none); `src` = the selection's kinds.
pub fn live_array_tip(live: Option<bool>, src: Option<&[&str]>, text: &str) -> String {
    let Some(live) = live else { return text.to_string() };
    match src {
        Some([k]) if *k == "i" => {
            if live {
                format!("{} {text}", t0("m3d.tool.live_array_on"))
            } else {
                format!("{text} {}", t0("m3d.tool.live_array_off"))
            }
        }
        _ => text.to_string(),
    }
}
