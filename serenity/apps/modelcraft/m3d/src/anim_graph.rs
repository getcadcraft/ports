//! anim/graph.js — the graph editor's sums (0.7 AN.1): where a curve, a key and its handles are on the canvas. Only the
//! view maths and the track lookup, and what a drag on the canvas does to the animation (`dragKey`, `dragHandle`, through
//! `anim_doc`'s `moveKey`, `setPropKey` and `setHandle`).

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

fn nums(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn jn(x: f64) -> Value {
    crate::anim_doc::jn(x)
}

/// `dragKey(anim, p, t, v)`: a key dragged to (t, v): its time moves (onto another key's time it replaces it) and that number
/// of its value changes. `track` is `p.track` ("p<i>"), `i` the key's index, `comp` the number of its value.
pub fn drag_key(anim: &Value, track: &str, i: usize, comp: usize, t: f64, v: f64) -> Value {
    let Some(tr) = track_of(anim, track) else { return anim.clone() };
    let Some(k) = tr.get("keys").and_then(Value::as_array).and_then(|k| k.get(i)) else { return anim.clone() };
    let kt = k.get("t").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let to = crate::js::max(0.0, crate::js::round(t * 1000.0) / 1000.0);
    let tv = Value::String(track.to_string());
    let a = if (to - kt).abs() > 1e-9 { crate::anim_doc::move_key(anim, &tv, kt, to) } else { anim.clone() };
    let Some(tr2) = track_of(&a, track) else { return a };
    let Some(k2) =
        tr2.get("keys").and_then(Value::as_array).and_then(|ks| ks.iter().find(|x| x.get("t").and_then(Value::as_f64) == Some(to)))
    else {
        return a;
    };
    let mut val = nums(k2.get("v"));
    // `val[comp] = v` on a shorter list grows it (holes read as undefined)
    while val.len() <= comp {
        val.push(f64::NAN);
    }
    val[comp] = v;
    let ease = k2.get("ease").cloned().unwrap_or(Value::Null);
    crate::anim_doc::set_prop_key(
        &a,
        tr2.get("target").unwrap_or(&Value::Null),
        tr2.get("prop").unwrap_or(&Value::Null),
        to,
        &Value::Array(val.into_iter().map(jn).collect()),
        &ease,
        &Value::Null,
        &Value::Null,
    )
}

/// `dragHandle(anim, p, side, t, v)`: a handle dragged to (t, v): the other numbers of its key keep their handle values.
/// `side` is "l" or "r".
pub fn drag_handle(anim: &Value, track: &str, i: usize, comp: usize, side: &str, t: f64, v: f64) -> Value {
    let Some(tr) = track_of(anim, track) else { return anim.clone() };
    let Some(k) = tr.get("keys").and_then(Value::as_array).and_then(|k| k.get(i)) else { return anim.clone() };
    let kt = k.get("t").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let kv = nums(k.get("v"));
    let Some(h) = crate::anim_doc::handle_points(tr, i) else { return anim.clone() };
    let h = if side == "l" { h.l } else { h.r };
    let mut dt = t - kt;
    dt = if side == "l" { crate::js::min(0.0, dt) } else { crate::js::max(0.0, dt) };
    let mut dv: Vec<f64> = h.1.iter().enumerate().map(|(j, x)| x - kv.get(j).copied().unwrap_or(f64::NAN)).collect();
    if comp < dv.len() {
        dv[comp] = v - kv.get(comp).copied().unwrap_or(f64::NAN);
    }
    let mut hv = vec![jn(dt)];
    hv.extend(dv.into_iter().map(jn));
    crate::anim_doc::set_handle(anim, &Value::String(track.to_string()), kt, &Value::String(side.to_string()), &Value::Array(hv))
}
