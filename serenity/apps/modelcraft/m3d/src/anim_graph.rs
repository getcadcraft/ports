//! anim/graph.js — the graph editor's sums (0.7 AN.1): where a curve, a key and its handles are on the canvas. Only the
//! view maths and the track lookup are here; `dragKey` moves a key through `render/anim.js` (`moveKey`, `setPropKey`),
//! which is not in this tree.

use serde_json::Value;

/// The graph's window: seconds left → right, values bottom → top, the canvas size in CSS pixels, an optional padding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub t0: f64,
    pub t1: f64,
    pub v0: f64,
    pub v1: f64,
    pub w: f64,
    pub h: f64,
    /// `view.pad ?? 12`
    pub pad: Option<f64>,
}

impl View {
    fn pad(&self) -> f64 {
        self.pad.unwrap_or(12.0)
    }
}

/// `toPx(view, t, v)` → [x, y].
pub fn to_px(view: &View, t: f64, v: f64) -> [f64; 2] {
    let p = view.pad();
    [
        p + ((t - view.t0) / (view.t1 - view.t0)) * (view.w - 2.0 * p),
        view.h - p - ((v - view.v0) / (view.v1 - view.v0)) * (view.h - 2.0 * p),
    ]
}

/// `fromPx(view, x, y)` → [t, v].
pub fn from_px(view: &View, x: f64, y: f64) -> [f64; 2] {
    let p = view.pad();
    [
        view.t0 + ((x - p) / (view.w - 2.0 * p)) * (view.t1 - view.t0),
        view.v0 + ((view.h - p - y) / (view.h - 2.0 * p)) * (view.v1 - view.v0),
    ]
}

/// `trackOf(anim, track)`: the property track `p<i>` of the animation, or None.
pub fn track_of<'a>(anim: &'a Value, track: &str) -> Option<&'a Value> {
    let props = anim.get("props")?.as_array()?;
    // `+String(track).slice(1)`: everything after the first character, read as a number
    let rest: String = track.chars().skip(1).collect();
    let n = crate::js::str_num(&rest);
    if n.fract() != 0.0 || n < 0.0 || n >= props.len() as f64 {
        return None;
    }
    props.get(n as usize)
}
