//! The helpers of drawings.js of 0.17.0 that read a part or a weld and draw nothing: a weld's size and words, what its symbol needs to know, where a hole is
//! in its section, a rolled part's band in a view. (The sheet builders of `drawings.rs` still draw as 0.16 did: its dimension tracker, side title block
//! and 3-D view are not in Rust.)

use crate::build::Part;
use crate::connections::Weld;
use crate::curve::{rolled_point, stations};
use crate::geom::V3;
use crate::i18n::{F, t};
use crate::js::{max_of, num_to_string};
use crate::profiles::{Profile, face_thickness};
use crate::sheet_units::{ftin, size_text, tenth_text};
use serde_json::Value;

/// `wsz(v)`: a weld's size as given in mm, or in inches.
pub fn wsz(v: f64) -> String {
    if ftin() { size_text(v, &num_to_string(v)) } else { num_to_string(v) }
}

/// What `weldLook(w)` gives: what the symbol of a weld needs to know about it.
#[derive(Clone, Debug, PartialEq)]
pub struct WeldLook {
    pub all_around: bool,
    pub both: bool,
    pub pending: bool,
    /// a complete-penetration groove (`{}` when the preparation is left to the shop)
    pub cjp: Option<Value>,
    /// a partial-penetration groove
    pub pjp: Option<Value>,
}
/// `weldLook(w)`.
pub fn weld_look(w: &Weld) -> WeldLook {
    let groove = w.groove.clone();
    WeldLook {
        all_around: w.all_round,
        both: w.both,
        pending: w.pending,
        cjp: if w.kind == "cjp" { Some(groove.clone().unwrap_or_else(|| Value::Object(Default::default()))) } else { None },
        pjp: if w.kind == "pjp" { groove } else { None },
    }
}

fn fmt(v: f64) -> String {
    num_to_string(crate::js::round(v))
}
fn field(g: &Value, k: &str) -> f64 {
    g.get(k).map_or(f64::NAN, crate::js::to_number)
}
/// `weldWords(w, marks)`: a weld in words for the notes; `mark_of(id)` is `marks.partMark.get(id)`.
pub fn weld_words(w: &Weld, mark_of: &dyn Fn(&str) -> Option<String>) -> String {
    let g = w.groove.as_ref();
    let join = format!(" {} ", t("sheet.weld.to", &[]));
    let between = w.between.iter().map(|id| mark_of(id).unwrap_or_default()).collect::<Vec<_>>().join(&join);
    let say = |extra: Vec<(&'static str, F)>| {
        let mut v = vec![("size", F::S(wsz(w.size))), ("where", F::S(w.r#where.to_lowercase())), ("between", F::S(between.clone()))];
        v.extend(extra);
        v
    };
    let is = |k: &str| g.and_then(|g| g.get(k)).is_some_and(|v| crate::js::truthy(Some(v)));
    if w.kind == "cjp" {
        let how = match g {
            None => t("sheet.weld.cjp.wps", &[]),
            Some(g) => {
                let k = if is("double") {
                    "double"
                } else if is("bar") {
                    "bar"
                } else {
                    "gouge"
                };
                t(&format!("sheet.weld.cjp.{k}"), &[("angle", F::S(fmt(field(g, "angle")))), ("root", F::S(tenth_text(field(g, "root"))))])
            }
        };
        return t("sheet.weld.cjp", &say(vec![("how", F::S(how))]));
    }
    if w.kind == "pjp" {
        let nil = Value::Null;
        let g = g.unwrap_or(&nil);
        let key = if w.pending {
            "sheet.weld.pjp.pending"
        } else if is("double") {
            "sheet.weld.pjp.double"
        } else {
            "sheet.weld.pjp"
        };
        let root = field(g, "root");
        let root_text = if root > 0.0 { t("sheet.weld.pjp.root", &[("root", F::S(tenth_text(root)))]) } else { String::new() };
        return t(
            key,
            &say(vec![
                ("s", F::S(tenth_text(field(g, "depth")))),
                ("e", F::S(tenth_text(field(g, "throat")))),
                ("angle", F::S(fmt(field(g, "angle")))),
                ("root", F::S(root_text)),
            ]),
        );
    }
    t(if w.pending { "sheet.weld.pending" } else { "sheet.weld" }, &say(vec![]))
}

/// What `holeSpot` finds: where a hole is in its section.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleSpot {
    pub u: f64,
    pub v: f64,
    /// the axis of the hole: `'u'` or `'v'`
    pub axis: char,
    /// from the first face to the last
    pub t: f64,
    /// the steel it goes through: both walls of a tube
    pub steel: f64,
}
/// `holeSpot(p, h)`: where a hole (`face`, `y`, `wall`) is in its section. A channel's web is at −u; an angle's leg along v too.
pub fn hole_spot(p: &Profile, face: &str, y: f64, wall: f64) -> HoleSpot {
    let nan = |o: Option<f64>| o.unwrap_or(f64::NAN);
    if face == "plate" {
        return HoleSpot { u: y, v: 0.0, axis: 'v', t: p.t(), steel: p.t() };
    }
    if face == "web" {
        if let Some((u, t)) = crate::slot::wall_of(p, wall) {
            return HoleSpot { u, v: y, axis: 'u', t, steel: t };
        }
        let u = match p.kind.as_str() {
            "C" => -p.bf() / 2.0 + p.tw() / 2.0,
            "L" => -p.b() / 2.0 + p.t() / 2.0,
            _ => 0.0,
        };
        let t = if p.kind == "CHS" { p.big_d() } else { nan(face_thickness(p, "web")) };
        let steel = if p.kind == "RHS" || p.kind == "CHS" { 2.0 * p.t() } else { t };
        return HoleSpot { u, v: y, axis: 'u', t, steel };
    }
    let t = if p.kind == "CHS" { p.t() } else { nan(face_thickness(p, face)) };
    HoleSpot { u: y, v: (if face == "top" { 1.0 } else { -1.0 }) * (p.depth / 2.0 - t / 2.0), axis: 'v', t, steel: t }
}

/// What `rolledBand` gives: a rolled part from x = a to b in a view.
#[derive(Clone, Debug)]
pub struct Band {
    /// its center line (view mm)
    pub center: Vec<[f64; 2]>,
    /// the outline of its outer edges
    pub loop_: Vec<[f64; 2]>,
    /// its widest width there
    pub width: f64,
    /// its corners in the world
    pub corners: Vec<V3>,
}
/// `rolledBand(part, a, b, P)`: a rolled part's band; `p` maps a world point into the view. None for a part that is not rolled.
pub fn rolled_band(part: &Part, a: f64, b: f64, p: &dyn Fn(V3) -> [f64; 2]) -> Option<Band> {
    let c = part.shaped.curve.as_ref()?;
    let (w, d) = (part.profile.width / 2.0, part.profile.depth / 2.0);
    let xs = stations(c, a, b);
    let end_x = |e: &str, u: f64, v: f64| part.end_x(e, u, v);
    let at = |x: f64, u: f64, v: f64| rolled_point(c, &part.frame, part.voff, &end_x, x, u, v);
    let center: Vec<[f64; 2]> = xs.iter().map(|&x| p(at(x, 0.0, 0.0))).collect();
    let (s, e) = (*center.first()?, *center.last()?);
    let l = {
        let h = crate::js::hypot(e[0] - s[0], e[1] - s[1]);
        if h == 0.0 || h.is_nan() { 1.0 } else { h }
    };
    let (nx, ny) = (-(e[1] - s[1]) / l, (e[0] - s[0]) / l);
    let (mut hi, mut lo, mut corners) = (Vec::new(), Vec::new(), Vec::new());
    let mut width = 0.0f64;
    for &x in &xs {
        let c4: Vec<V3> = [[-w, -d], [w, -d], [w, d], [-w, d]].iter().map(|&[u, v]| at(x, u, v)).collect();
        let q: Vec<[f64; 2]> = c4.iter().map(|&w| p(w)).collect();
        let k: Vec<f64> = q.iter().map(|&[qx, qy]| (qx - s[0]) * nx + (qy - s[1]) * ny).collect();
        let (kmax, kmin) = (max_of(k.iter().copied()), crate::js::min_of(k.iter().copied()));
        let first = |t: f64| k.iter().position(|&v| v == t).and_then(|i| q.get(i).copied());
        hi.extend(first(kmax));
        lo.extend(first(kmin));
        corners.extend(c4);
        width = width.max(kmax - kmin);
    }
    lo.reverse();
    hi.extend(lo);
    Some(Band { center, loop_: hi, width, corners })
}
