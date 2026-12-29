//! pattern-extent.js (0.15 / 0.17.0): how far a linear pattern's copies run. Here: the kinds of extent and the tests of which
//! linear pattern needs them (`usesExtent`, `usesPatternExtent`), which a file's version asks.

use crate::i18n::{self, F};
use crate::vec::{self, M4, V3};
use crate::{js, jv};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;

/// `EXTENTS`.
pub const EXTENTS: [&str; 4] = ["spacing", "length", "face", "point"];

/// `isSecond(f)`: a second direction with more than one copy.
fn is_second(f: &Value) -> bool {
    jv::int(f.get("count2")).is_some_and(|c| c > 1.0)
}
/// `live(f, s)`: is the direction `s` ('' or '2') in use?
fn live(f: &Value, second: bool) -> bool {
    jv::is_str(f.get("type"), "lpattern") && (!second || is_second(f))
}
/// `extentOf(f, s)`: the extent of direction `s` ('spacing' unless a known one is set on a live direction).
pub fn extent_of(f: &Value, second: bool) -> &'static str {
    let key = if second { "extent2" } else { "extent" };
    let ext = f.get(key).and_then(Value::as_str);
    match ext {
        Some(e) if live(f, second) => EXTENTS.iter().find(|x| **x == e).copied().unwrap_or("spacing"),
        _ => "spacing",
    }
}
/// `usesExtent(f)`: does a linear pattern run both ways or to an extent other than the spacing?
pub fn uses_extent(f: &Value) -> bool {
    jv::is_str(f.get("type"), "lpattern")
        && [false, true]
            .iter()
            .any(|&s| (live(f, s) && jv::is_true(f.get(if s { "both2" } else { "both" }))) || extent_of(f, s) != "spacing")
}
/// `usesPatternExtent(part)`.
pub fn uses_pattern_extent(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(uses_extent)
}

// ---------------------------------------------------------------------------------------------------------------------
// The rest of pattern-extent.js (0.16 MW.1020 layers, MW.1107 rings, MW.1306 angle steps, MW.1319, MW.1575 the gap form)

/// A message the JS builds with `t(key, vars)`: kept as the key and its values (a value may be another message), turned into
/// words by [`Say::text`] with the Rust catalogs (a key no catalog holds comes back as the key; the gap-form keys fall back to
/// their English as `gt` does).
#[derive(Clone, Debug, PartialEq)]
pub struct Say {
    pub key: &'static str,
    pub vars: Vec<(&'static str, SayVar)>,
}
/// A value of a message.
#[derive(Clone, Debug, PartialEq)]
pub enum SayVar {
    N(f64),
    S(String),
    Say(Box<Say>),
}
impl Say {
    fn new(key: &'static str) -> Say {
        Say { key, vars: Vec::new() }
    }
    fn with(key: &'static str, vars: Vec<(&'static str, SayVar)>) -> Say {
        Say { key, vars }
    }
    /// The words: `t(key, vars)` (for the gap-form keys, `gt`).
    pub fn text(&self) -> String {
        let vars: Vec<(&str, F)> = self
            .vars
            .iter()
            .map(|(k, v)| {
                (
                    *k,
                    match v {
                        SayVar::N(x) => F::N(*x),
                        SayVar::S(s) => F::S(s.clone()),
                        SayVar::Say(m) => F::S(m.text()),
                    },
                )
            })
            .collect();
        let said = i18n::t(self.key, &vars);
        if said == self.key {
            if let Some(en) = gap_en(self.key) {
                let mut out = en.to_string();
                for (k, v) in &vars {
                    out = out.replace(&format!("{{{k}}}"), &v.text());
                }
                return out;
            }
        }
        said
    }
    /// The key with its values, names in order, nested messages inline: `key\u{1}a=1\u{1}b=2` (what the tests compare).
    pub fn keys(&self) -> String {
        let mut vs: Vec<(&str, String)> = self
            .vars
            .iter()
            .map(|(k, v)| {
                (
                    *k,
                    match v {
                        SayVar::N(x) => js::num_str(*x),
                        SayVar::S(s) => s.clone(),
                        SayVar::Say(m) => m.keys(),
                    },
                )
            })
            .collect();
        vs.sort_by(|a, b| a.0.cmp(b.0));
        let mut out = self.key.to_string();
        for (k, v) in vs {
            out.push('\u{1}');
            out.push_str(k);
            out.push('=');
            out.push_str(&v);
        }
        out
    }
}
/// `GAP_EN[key]` of pattern-gap-words.js.
fn gap_en(key: &str) -> Option<&'static str> {
    Some(match key {
        "pattern.gapform.err.size" => {
            "The size of what is repeated could not be worked out along this direction, so the gap cannot be used. Untick \"Spacing is the gap between the copies\"."
        }
        "pattern.gapform.err.length" => {
            "The copies would overlap: {len} mm from outer face to outer face is too short for copies that need {size} mm side by side."
        }
        _ => return None,
    })
}
/// `t('pattern.err.second', { text })`, the nested message kept whole.
fn second_nested(m: Say) -> Say {
    Say::with("pattern.err.second", vec![("text", SayVar::Say(Box::new(m)))])
}

/// `BACK_MAX`, `LAYER_PLACES_MAX`, `RINGS_MAX`, `GAP_MIN_DEG`, `STEP_REACH`.
pub const BACK_MAX: f64 = 999.0;
pub const LAYER_PLACES_MAX: f64 = 1000.0;
pub const RINGS_MAX: f64 = 20.0;
pub const GAP_MIN_DEG: f64 = 0.001;
pub const STEP_REACH: f64 = 1e6;

fn type_is(f: &Value, ty: &str) -> bool {
    jv::is_str(f.get("type"), ty)
}
fn key2(k: &str, second: bool) -> String {
    format!("{k}{}", if second { "2" } else { "" })
}
fn fnum(f: &Value, k: &str) -> f64 {
    jv::as_num(f.get(k)).unwrap_or(f64::NAN)
}
/// `countOf(f, s)`.
pub fn count_of(f: &Value, second: bool) -> f64 {
    if second { if is_second(f) { fnum(f, "count2") } else { 1.0 } } else { jv::finite(f.get("count")).unwrap_or(1.0) }
}
/// `backOf(f, s)`: copies the other way in a direction: 0 unless Both sides is on.
pub fn back_of(f: &Value, second: bool) -> f64 {
    if !live(f, second) || !jv::is_true(f.get(key2("both", second))) {
        return 0.0;
    }
    match jv::int(f.get(key2("countBack", second))) {
        Some(b) if b >= 0.0 => js::min(b, BACK_MAX),
        _ => js::max(0.0, count_of(f, second) - 1.0),
    }
}
/// `ringsOf(f)`: how many rings a circular pattern has (1 = none).
pub fn rings_of(f: &Value) -> f64 {
    match jv::int(f.get("rings")) {
        Some(r) if type_is(f, "cpattern") && r > 1.0 => js::min(r, RINGS_MAX),
        _ => 1.0,
    }
}
/// `ringMore(f)`.
pub fn ring_more(f: &Value) -> bool {
    rings_of(f) > 1.0 && jv::is_str(f.get("ringCount"), "more")
}
/// `usesPatternRings(part)`.
pub fn uses_pattern_rings(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| type_is(f, "cpattern") && f.get("rings").is_some())
}
/// `ringSig(f)`.
pub fn ring_sig(f: &Value) -> String {
    let g = |k: &str| f.get(k).cloned().unwrap_or(Value::Null);
    jv::stringify(&json!([g("id"), g("count"), g("angle"), g("rings"), g("ringSpacing"), g("ringCount")]))
}
/// What the last build of a circular pattern with rings left in `ringKnown`.
#[derive(Clone, Debug)]
pub struct RingKnown {
    pub sig: String,
    pub counts: Vec<usize>,
    pub on_axis: bool,
}
static RING_KNOWN: Mutex<Option<HashMap<String, RingKnown>>> = Mutex::new(None);
/// `ringKnown.get(id)`.
pub fn ring_known_get(id: &str) -> Option<RingKnown> {
    RING_KNOWN.lock().ok().and_then(|m| m.as_ref().and_then(|h| h.get(id).cloned()))
}
/// `ringKnown.set(id, ...)`.
pub fn ring_known_set(id: &str, k: RingKnown) {
    if let Ok(mut m) = RING_KNOWN.lock() {
        m.get_or_insert_with(HashMap::new).insert(id.to_string(), k);
    }
}
/// `ringKnown.clear()`.
pub fn ring_known_clear() {
    if let Ok(mut m) = RING_KNOWN.lock() {
        *m = None;
    }
}
/// `ringPlaces(f)`: places in one layer of a pattern with rings: from the last build, else the count x rings estimate.
pub fn ring_places(f: &Value) -> f64 {
    if let Some(k) = jv::as_str(f.get("id")).and_then(ring_known_get) {
        if k.sig == ring_sig(f) {
            return k.counts.iter().map(|c| *c as f64).sum();
        }
    }
    fnum(f, "count") * rings_of(f)
}
/// `layersOf(f)`: how many layers the pattern is stacked in (1 = none).
pub fn layers_of(f: &Value) -> f64 {
    match jv::int(f.get("layers")) {
        Some(l) if (type_is(f, "lpattern") || type_is(f, "cpattern")) && l > 1.0 => l,
        _ => 1.0,
    }
}
/// What `ringPlan` returns.
#[derive(Clone, Debug)]
pub struct RingPlan {
    pub counts: Vec<usize>,
    pub on_axis: bool,
    pub spacing: f64,
}
/// `ringPlan(f, geom)`: the places of a circular pattern's rings (`r0` = the seed's distance from the axis, `size` = its size).
pub fn ring_plan(f: &Value, r0: f64, size: f64) -> Result<RingPlan, Say> {
    let n = rings_of(f);
    let s = fnum(f, "ringSpacing");
    if !(s.is_finite() && s > 0.0) {
        return Err(Say::new("pattern.err.ring_spacing"));
    }
    let count = fnum(f, "count");
    let angle = fnum(f, "angle");
    let full = (angle - 360.0).abs() < 1e-9;
    let on_axis = !(r0 > 1e-6 * js::max(1.0, if size.is_nan() { 0.0 } else { size }));
    let more = jv::is_str(f.get("ringCount"), "more");
    let mut counts: Vec<usize> = Vec::new();
    let mut sum = 0.0;
    let total = if on_axis { n + 1.0 } else { n } as usize;
    for k in 0..total {
        let kf = k as f64;
        let c = if on_axis {
            if k == 0 {
                1.0
            } else if more {
                count * kf
            } else {
                count
            }
        } else if !more {
            count
        } else {
            let ratio = (r0 + kf * s) / r0;
            js::max(count, if full { js::round(count * ratio) } else { 1.0 + js::round((count - 1.0) * ratio) })
        };
        counts.push(c as usize);
        sum += c;
        if sum * layers_of(f) > LAYER_PLACES_MAX {
            return Err(Say::with(
                "pattern.err.ring_many",
                vec![("n", SayVar::N(sum * layers_of(f))), ("max", SayVar::N(LAYER_PLACES_MAX))],
            ));
        }
    }
    Ok(RingPlan { counts, on_axis, spacing: s })
}
/// `layerDirOf(f)`: the chosen layer direction (a DirRef) that acts, or `None` = worked out.
pub fn layer_dir_of(f: &Value) -> Option<&Value> {
    let d = f.get("layerDir").filter(|v| jv::truthy(Some(v)))?;
    if type_is(f, "lpattern") && layers_of(f) > 1.0 && (!is_second(f) || jv::is_true(f.get("layerDirOwn"))) { Some(d) } else { None }
}
/// `usesOwnLayerDir(part)`.
pub fn uses_own_layer_dir(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| is_second(f) && layer_dir_of(f).is_some())
}
/// `basePlaces(f)`: the places of one layer, the original included (a circular pattern: its count).
pub fn base_places(f: &Value) -> f64 {
    if rings_of(f) > 1.0 { ring_places(f) } else { (count_of(f, false) + back_of(f, false)) * (count_of(f, true) + back_of(f, true)) }
}
/// `places(f)`: how many places a pattern has in all, the original included.
pub fn places(f: &Value) -> f64 {
    base_places(f) * layers_of(f)
}
/// `layerCell(f, k)`: place k → [its number inside a layer, its layer].
pub fn layer_cell(f: &Value, k: f64) -> (f64, f64) {
    let n = base_places(f);
    (k % n, (k / n).floor())
}
/// `usesPatternLayers(part)`.
pub fn uses_pattern_layers(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| (type_is(f, "lpattern") || type_is(f, "cpattern")) && f.get("layers").is_some())
}
/// `squareAxis(d)`: the world axis most square to the unit direction `d` (ties: Z, then Y, then X).
pub fn square_axis(d: V3) -> char {
    let mut best = 'z';
    for (a, i) in [('y', 1usize), ('x', 0usize)] {
        let bi = match best {
            'x' => 0,
            'y' => 1,
            _ => 2,
        };
        if d[i].abs() < d[bi].abs() - 1e-9 {
            best = a;
        }
    }
    best
}
fn axis_vec(a: char) -> V3 {
    match a {
        'x' => [1.0, 0.0, 0.0],
        'y' => [0.0, 1.0, 0.0],
        _ => [0.0, 0.0, 1.0],
    }
}
/// `layerProblem(f)`: why the layers cannot be built, or `None`.
pub fn layer_problem(f: &Value) -> Option<Say> {
    if layers_of(f) == 1.0 {
        return None;
    }
    let ls = jv::finite(f.get("layerSpacing"));
    if !ls.is_some_and(|v| v != 0.0) {
        return Some(Say::new("pattern.err.layer_spacing"));
    }
    if rings_of(f) == 1.0 && places(f) > LAYER_PLACES_MAX {
        return Some(Say::with("pattern.err.layer_many", vec![("n", SayVar::N(places(f))), ("max", SayVar::N(LAYER_PLACES_MAX))]));
    }
    None
}
/// `angleStepOf(f)`: the angle step that acts (percent; 0 = none).
pub fn angle_step_of(f: &Value) -> f64 {
    if type_is(f, "cpattern") && jv::truthy(f.get("angleStep")) { fnum(f, "angleStep") } else { 0.0 }
}
/// `stepOfDir(f, s)`: the spacing step of a direction that acts (percent; 0 = none).
pub fn step_of_dir(f: &Value, second: bool) -> f64 {
    if live(f, second) && jv::truthy(f.get(key2("spacingStep", second))) { fnum(f, &key2("spacingStep", second)) } else { 0.0 }
}
/// `stepped(i, percent)`: how far i steps reach, in units of the first gap: i when there is no step; negative i mirrors.
pub fn stepped(i: f64, percent: f64) -> f64 {
    let a = i.abs();
    if percent == 0.0 || percent.is_nan() {
        return i;
    }
    let r = 1.0 + percent / 100.0;
    js::sign(i) * ((js::pow(r, a) - 1.0) / (r - 1.0))
}
/// What `ringAngles` returns: where the copies of one ring stand and the gaps between them (degrees).
#[derive(Clone, Debug)]
pub struct RingAngles {
    pub at: Vec<f64>,
    pub gaps: Vec<f64>,
}
/// `ringAngles(f, c)`: where the `c` copies of one ring of a circular pattern stand, degrees from the original, not yet turned by Reverse.
pub fn ring_angles(f: &Value, c: usize) -> Result<RingAngles, Say> {
    let angle = fnum(f, "angle");
    let full = (angle - 360.0).abs() < 1e-9;
    let p = angle_step_of(f);
    let cf = c as f64;
    let base = if full {
        360.0 / cf
    } else if c > 1 {
        angle / (cf - 1.0)
    } else {
        0.0
    };
    let n = if full { c as i64 } else { c as i64 - 1 };
    if p == 0.0 || c < 2 {
        let at: Vec<f64> = (0..c).map(|i| base * i as f64).collect();
        return Ok(RingAngles { at, gaps: vec![base; n.max(0) as usize] });
    }
    let unit = if full { 360.0 / stepped(cf, p) } else { base };
    let at: Vec<f64> = (0..c).map(|i| unit * stepped(i as f64, p)).collect();
    let gaps: Vec<f64> = (0..n.max(0)).map(|i| unit * js::pow(1.0 + p / 100.0, i as f64)).collect();
    if !full && !(at[c - 1] < 360.0 - 1e-9) {
        return Err(Say::new("pattern.angle_step.err.turn"));
    }
    if !(gaps.iter().fold(f64::INFINITY, |a, b| js::min(a, *b)) >= GAP_MIN_DEG) {
        return Err(Say::new("pattern.angle_step.err.tight"));
    }
    Ok(RingAngles { at, gaps })
}

/// A box `{ min, max }`.
#[derive(Clone, Copy, Debug)]
pub struct Bx {
    pub min: V3,
    pub max: V3,
}
/// The copies of a circular pattern, layers included (`ringCopies`'s answer): `at(k)` gives the 4x4 of place k.
pub struct RingCopies<'a> {
    pub total: f64,
    pub step: f64,
    /// Ring counts and whether the seed is on the axis (only with rings).
    pub rings: Option<(Vec<usize>, bool)>,
    f: &'a Value,
    o: V3,
    d: V3,
    up: V3,
    sgn: f64,
    spacing: f64,
    ring_geom: Option<(V3, f64, Vec<usize>, Vec<usize>, f64)>,
    cache: std::cell::RefCell<HashMap<usize, Result<RingAngles, Say>>>,
}
impl RingCopies<'_> {
    fn turn_of(&self, c: usize, i: usize) -> f64 {
        if angle_step_of(self.f) != 0.0 {
            let mut cache = self.cache.borrow_mut();
            let a = cache.entry(c).or_insert_with(|| ring_angles(self.f, c));
            a.as_ref().map_or(f64::NAN, |a| a.at.get(i).copied().unwrap_or(f64::NAN)) * self.sgn
        } else {
            self.step_of(c) * i as f64
        }
    }
    fn step_of(&self, c: usize) -> f64 {
        let angle = fnum(self.f, "angle");
        let full = (angle - 360.0).abs() < 1e-9;
        (if full {
            360.0 / c as f64
        } else if c > 1 {
            angle / (c as f64 - 1.0)
        } else {
            0.0
        }) * self.sgn
    }
    fn layer_shift(&self, mut m: M4, n: f64) -> M4 {
        if n != 0.0 {
            for c in 0..3 {
                m[12 + c] += self.up[c] * n * self.spacing;
            }
        }
        m
    }
    /// `ringOf(j)`: the ring a place of one layer is in.
    pub fn ring_of(&self, j: usize) -> usize {
        let Some((_, _, counts, starts, _)) = &self.ring_geom else { return 0 };
        let mut k = counts.len() - 1;
        while starts[k] > j {
            k -= 1;
        }
        k
    }
    /// `at(k)`: the column-major 4x4 for place k.
    pub fn at(&self, k: f64) -> M4 {
        match &self.ring_geom {
            None => {
                let (i, n) = layer_cell(self.f, k);
                let c = jv::finite(self.f.get("count")).unwrap_or(0.0) as usize;
                self.layer_shift(vec::rotation_about(self.o, self.d, self.turn_of(c, i as usize)), n)
            }
            Some((u, _, counts, starts, per)) => {
                let n = (k / per).floor();
                let j = (k % per) as usize;
                let kk = self.ring_of(j);
                let c = counts[kk];
                let dist = kk as f64 * self.spacing_ring();
                let t = vec::translation([u[0] * dist, u[1] * dist, u[2] * dist]);
                self.layer_shift(vec::mat_mul(&vec::rotation_about(self.o, self.d, self.turn_of(c, j - starts[kk])), &t), n)
            }
        }
    }
    fn spacing_ring(&self) -> f64 {
        self.ring_geom.as_ref().map_or(0.0, |g| g.1)
    }
}
/// `ringCopies(f, o, d, boxes)`: the copies of a circular pattern about the axis (o, d), layers included, the same for all three kernels.
pub fn ring_copies<'a>(f: &'a Value, o: V3, d: V3, boxes: Option<&dyn Fn() -> Vec<Bx>>) -> Result<RingCopies<'a>, Say> {
    if let Some(e) = layer_problem(f) {
        return Err(e);
    }
    let sgn = if jv::truthy(f.get("reverse")) { -1.0 } else { 1.0 };
    let up = vec::norm(d);
    let spacing = jv::as_num(f.get("layerSpacing")).unwrap_or(f64::NAN);
    let count = jv::finite(f.get("count")).unwrap_or(0.0) as usize;
    let mut rc = RingCopies {
        total: 0.0,
        step: 0.0,
        rings: None,
        f,
        o,
        d,
        up,
        sgn,
        spacing,
        ring_geom: None,
        cache: std::cell::RefCell::new(HashMap::new()),
    };
    let step_on = angle_step_of(f) != 0.0;
    let first_gap = |rc: &RingCopies, c: usize| -> f64 {
        if step_on && c > 1 {
            let mut cache = rc.cache.borrow_mut();
            let a = cache.entry(c).or_insert_with(|| ring_angles(f, c));
            a.as_ref().map_or(f64::NAN, |a| a.at.get(1).copied().unwrap_or(f64::NAN)) * sgn
        } else {
            rc.step_of(c)
        }
    };
    if rings_of(f) == 1.0 || boxes.is_none() {
        if step_on {
            if let Err(e) = ring_angles(f, count) {
                return Err(e);
            }
        }
        rc.total = places(f);
        rc.step = first_gap(&rc, count);
        return Ok(rc);
    }
    let bs = boxes.map(|b| b()).unwrap_or_default();
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for b in &bs {
        for c in 0..3 {
            min[c] = js::min(min[c], b.min[c]);
            max[c] = js::max(max[c], b.max[c]);
        }
    }
    let rf = [0, 1, 2].map(|c| (min[c] + max[c]) / 2.0);
    let size = js::hypot3(max[0] - min[0], max[1] - min[1], max[2] - min[2]);
    let rel = vec::sub(rf, o);
    let ax = vec::dot(rel, up);
    let perp = [rel[0] - up[0] * ax, rel[1] - up[1] * ax, rel[2] - up[2] * ax];
    let r0 = js::hypot3(perp[0], perp[1], perp[2]);
    let plan = ring_plan(f, r0, size)?;
    if step_on {
        for c in &plan.counts {
            ring_angles(f, *c)?;
        }
    }
    ring_known_set(&js::str_of(f.get("id")), RingKnown { sig: ring_sig(f), counts: plan.counts.clone(), on_axis: plan.on_axis });
    let u = if plan.on_axis {
        let mut w = [1.0, 0.0, 0.0];
        for b in [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            if vec::dot(b, up).abs() < vec::dot(w, up).abs() - 1e-9 {
                w = b;
            }
        }
        let q = vec::dot(w, up);
        vec::norm([w[0] - up[0] * q, w[1] - up[1] * q, w[2] - up[2] * q])
    } else {
        [perp[0] / r0, perp[1] / r0, perp[2] / r0]
    };
    let per: usize = plan.counts.iter().sum();
    let mut starts = Vec::new();
    let mut acc = 0;
    for c in &plan.counts {
        starts.push(acc);
        acc += c;
    }
    rc.total = per as f64 * layers_of(f);
    rc.step = first_gap(&rc, count);
    rc.rings = Some((plan.counts.clone(), plan.on_axis));
    rc.ring_geom = Some((u, 0.0, plan.counts, starts, per as f64));
    rc.spacing_ring_set(plan.spacing);
    Ok(rc)
}
impl RingCopies<'_> {
    fn spacing_ring_set(&mut self, s: f64) {
        // `ring_geom.1` holds the ring spacing
        if let Some(g) = self.ring_geom.as_mut() {
            g.1 = s;
        }
    }
}

/// `isGapSpacing(f)`: the typed spacings of this pattern are the free room between the copies (0.16 MW.1575).
pub fn is_gap_spacing(f: &Value) -> bool {
    type_is(f, "lpattern") && jv::is_str(f.get("spacingIs"), "gap")
}
/// `usesSpacingGap(part)`.
pub fn uses_spacing_gap(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(is_gap_spacing)
}
/// What a kernel gives `extentAlong` / `sizeAlong`: the points of the built geometry (flat x y z arrays) and, optionally, boxes.
pub struct Hold<'a> {
    pub points: &'a dyn Fn() -> Vec<Vec<f64>>,
    pub boxes: Option<&'a dyn Fn() -> Vec<Bx>>,
}
/// `extentAlong(h, dir)`: how far what is repeated reaches along the unit direction: `(lo, hi)` (mm, projected on it) or `None`.
pub fn extent_along(h: &Hold, dir: V3) -> Option<(f64, f64)> {
    let [x, y, z] = vec::norm(dir);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in (h.points)() {
        let mut i = 0;
        while i + 2 < p.len() {
            let v = p[i] * x + p[i + 1] * y + p[i + 2] * z;
            if v < lo {
                lo = v;
            }
            if v > hi {
                hi = v;
            }
            i += 3;
        }
    }
    if !(hi >= lo) {
        return None;
    }
    let c = [x, y, z];
    let axis = (0..3).find(|&i| c[i].abs() > 1.0 - 1e-12);
    if let (Some(axis), Some(boxes)) = (axis, h.boxes) {
        let bs = boxes();
        let sign = js::sign(c[axis]);
        let a = bs.iter().fold(f64::INFINITY, |m, b| js::min(m, b.min[axis]));
        let b = bs.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q.max[axis]));
        let blo = if sign > 0.0 { a } else { -b };
        let bhi = if sign > 0.0 { b } else { -a };
        if (blo - lo).abs() <= 0.02 && (bhi - hi).abs() <= 0.02 {
            return Some((blo, bhi));
        }
    }
    Some((lo, hi))
}
/// `sizeAlong(h, dir)`: `NaN` when it cannot be worked out.
pub fn size_along(h: &Hold, dir: V3) -> f64 {
    extent_along(h, dir).map_or(f64::NAN, |(lo, hi)| hi - lo)
}

fn file_err(key: &'static str, g: &Value) -> Say {
    Say::with(key, vec![("name", SayVar::S(js::str_of(g.get("name"))))])
}
/// `readPatternExtent(f, g, c)`: check a linear pattern's fields of this file's own and put them on the clean feature `g` (which already
/// has count, count2). A damaged value is refused, not dropped. `plane` and `point` read a PlaneRef and a PointRef.
pub fn read_pattern_extent(f: &Value, g: &mut Value, plane: &dyn Fn(&Value) -> Value, point: &dyn Fn(&Value) -> Value) -> Result<(), Say> {
    let num = |v: Option<&Value>, lo: f64, hi: f64| v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x >= lo && x <= hi);
    let sides: Vec<bool> = if is_second(g) { vec![false, true] } else { vec![false] };
    for s in sides {
        if !s && jv::is_str(f.get("spacingIs"), "gap") {
            jv::set(g, "spacingIs", "gap".into());
        }
        let both = f.get(key2("both", s));
        if !(both.is_none() || both.is_some_and(Value::is_boolean)) {
            return Err(file_err("pattern.err.file", g));
        }
        if jv::is_true(both) {
            jv::set(g, &key2("both", s), true.into());
            if let Some(back) = f.get(key2("countBack", s)) {
                if !(jv::int(Some(back)).is_some_and(|b| b >= 0.0 && b <= BACK_MAX)) {
                    return Err(file_err("pattern.err.file", g));
                }
                jv::set(g, &key2("countBack", s), back.clone());
            }
        }
        let ext = f.get(key2("extent", s));
        if ext.is_none() || jv::is_str(ext, "spacing") {
            continue;
        }
        let e = jv::as_str(ext).filter(|e| EXTENTS.contains(e));
        let Some(e) = e else { return Err(file_err("pattern.err.file", g)) };
        jv::set(g, &key2("extent", s), e.into());
        if e == "length" {
            let l = f.get(key2("length", s));
            if !num(l, 1e-6, 1e6) {
                return Err(file_err("pattern.err.file", g));
            }
            jv::set(g, &key2("length", s), l.cloned().unwrap_or(Value::Null));
            continue;
        }
        let key = key2(if e == "face" { "upto" } else { "vertex" }, s);
        if let Some(v) = f.get(&key).filter(|v| !v.is_null()) {
            jv::set(g, &key, if e == "face" { plane(v) } else { point(v) });
        }
        if let Some(gp) = f.get(key2("gap", s)) {
            if !num(Some(gp), 0.0, 1e6) {
                return Err(file_err("pattern.err.file", g));
            }
            jv::set(g, &key2("gap", s), gp.clone());
        }
    }
    if !(places(g) <= 100_000.0) {
        return Err(file_err("pattern.err.file", g));
    }
    Ok(())
}
/// `readPatternLayers(f, g, c)`: the layer fields of a linear or circular pattern (`dir` reads a DirRef).
pub fn read_pattern_layers(f: &Value, g: &mut Value, dir: &dyn Fn(&Value) -> Value) -> Result<(), Say> {
    let Some(layers) = f.get("layers") else { return Ok(()) };
    let l = jv::int(Some(layers)).filter(|l| *l >= 1.0 && *l <= LAYER_PLACES_MAX);
    let Some(l) = l else { return Err(file_err("pattern.err.file_layers", g)) };
    jv::set(g, "layers", layers.clone());
    if l > 1.0 || f.get("layerSpacing").is_some() {
        let s = f.get("layerSpacing");
        if !s.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x != 0.0 && x.abs() <= 1e6) {
            return Err(file_err("pattern.err.file_layer_spacing", g));
        }
        jv::set(g, "layerSpacing", s.cloned().unwrap_or(Value::Null));
    }
    if type_is(g, "lpattern") && (!is_second(g) || jv::is_true(f.get("layerDirOwn"))) {
        if let Some(ld) = f.get("layerDir").filter(|v| !v.is_null()) {
            jv::set(g, "layerDir", dir(ld));
            if is_second(g) {
                jv::set(g, "layerDirOwn", true.into());
            }
        }
    }
    if places(g) > 100_000.0 {
        return Err(file_err("pattern.err.file_layers", g));
    }
    Ok(())
}
/// `readPatternRings(f, g)`: the ring fields of a circular pattern (0.16 MW.1107).
pub fn read_pattern_rings(f: &Value, g: &mut Value) -> Result<(), Say> {
    let Some(rings) = f.get("rings") else { return Ok(()) };
    let r = jv::int(Some(rings)).filter(|r| *r >= 1.0 && *r <= RINGS_MAX);
    let Some(r) = r else { return Err(file_err("pattern.err.file_rings", g)) };
    jv::set(g, "rings", rings.clone());
    if r > 1.0 || f.get("ringSpacing").is_some() {
        let s = f.get("ringSpacing");
        if !s.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x > 0.0 && x <= 1e6) {
            return Err(file_err("pattern.err.file_ring_spacing", g));
        }
        jv::set(g, "ringSpacing", s.cloned().unwrap_or(Value::Null));
    }
    if let Some(rc) = f.get("ringCount") {
        if !(jv::is_str(Some(rc), "same") || jv::is_str(Some(rc), "more")) {
            return Err(file_err("pattern.err.file_rings", g));
        }
        jv::set(g, "ringCount", rc.clone());
    }
    Ok(())
}
/// `cellOf(f, k)`: the grid cell [i, j] of place k (negative = behind).
pub fn cell_of(f: &Value, k: f64) -> (f64, f64) {
    let (n1, n2, b1, b2) = (count_of(f, false), count_of(f, true), back_of(f, false), back_of(f, true));
    let mut k = k;
    if k < n1 * n2 {
        return (k % n1, (k / n1).floor());
    }
    k -= n1 * n2;
    if k < b1 * n2 {
        return (-(k % b1) - 1.0, (k / b1).floor());
    }
    k -= b1 * n2;
    let w = n1 + b1;
    let c = k % w;
    (if c < n1 { c } else { n1 - c - 1.0 }, if b2 != 0.0 { -(k / w).floor() - 1.0 } else { 0.0 })
}
/// `boxCenter(boxes)`: the centre of the box round the boxes.
pub fn box_center(boxes: &[Bx]) -> V3 {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for b in boxes {
        for k in 0..3 {
            min[k] = js::min(min[k], b.min[k]);
            max[k] = js::max(max[k], b.max[k]);
        }
    }
    [0, 1, 2].map(|k| (min[k] + max[k]) / 2.0)
}
/// A plane `{ o, n }`.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub o: V3,
    pub n: V3,
}
/// What `lpatternOffsets` takes: the unit directions (already reversed), the seeds' box centre and the faces and points the extents name,
/// the layer direction, and `measure(dir)` (how far the seeds reach along `dir` from the middle of their box: `(lo, hi)`).
#[derive(Default)]
pub struct Refs<'a> {
    pub dir: V3,
    pub dir2: Option<V3>,
    pub center: Option<V3>,
    pub face: Option<Plane>,
    pub point: Option<V3>,
    pub face2: Option<Plane>,
    pub point2: Option<V3>,
    pub layer_dir: Option<V3>,
    pub measure: Option<&'a dyn Fn(V3) -> Option<(f64, f64)>>,
}
fn spacing_of(f: &Value, second: bool, dir: V3, r: &Refs) -> Result<f64, Say> {
    let typed = fnum(f, &key2("spacing", second));
    let ext = extent_of(f, second);
    if ext == "spacing" {
        return Ok(typed);
    }
    let n = count_of(f, second);
    let sign = if typed < 0.0 { -1.0 } else { 1.0 };
    if n < 2.0 {
        return Err(Say::new("pattern.err.count"));
    }
    if ext == "length" {
        let l = fnum(f, &key2("length", second));
        return if l > 0.0 { Ok(sign * l / (n - 1.0)) } else { Err(Say::new("pattern.err.length")) };
    }
    let u = [dir[0] * sign, dir[1] * sign, dir[2] * sign];
    let c = r.center.unwrap_or([0.0; 3]);
    let gap = if jv::truthy(f.get(key2("gap", second))) { fnum(f, &key2("gap", second)) } else { 0.0 };
    let hyp = |v: V3| js::hypot3(v[0], v[1], v[2]);
    let (dist, scale);
    if ext == "face" {
        let Some(fr) = (if second { r.face2 } else { r.face }) else { return Err(Say::new("pattern.err.pick_face")) };
        let den = vec::dot(u, fr.n) / hyp(fr.n);
        if den.abs() < 1e-9 {
            return Err(Say::new("pattern.err.parallel"));
        }
        dist = vec::dot(vec::sub(fr.o, c), fr.n) / hyp(fr.n) / den;
        scale = js::max(js::max(1.0, hyp(c)), hyp(fr.o));
    } else {
        let Some(p) = (if second { r.point2 } else { r.point }) else { return Err(Say::new("pattern.err.pick_point")) };
        dist = vec::dot(vec::sub(p, c), u);
        scale = js::max(js::max(1.0, hyp(c)), hyp(p));
    }
    if !(dist > 1e-9 * scale) {
        return Err(Say::new("pattern.err.behind"));
    }
    if !(dist - gap > 1e-9 * scale) {
        return Err(Say::with(
            "pattern.err.gap",
            vec![("d", SayVar::N(js::fixed_num(dist, 4))), ("gap", SayVar::N(js::fixed_num(gap, 4)))],
        ));
    }
    Ok(sign * (dist - gap) / (n - 1.0))
}
/// The distance facts of the gap form (`between`): the size of one copy, the step from copy to copy and the free gap.
#[derive(Clone, Copy, Debug)]
pub struct Between {
    pub piece: f64,
    pub step: f64,
    pub gap: f64,
}
/// What `lpatternOffsets` returns.
#[derive(Clone, Debug)]
pub struct Offsets {
    pub total: f64,
    pub offsets: Vec<V3>,
    pub spacing: f64,
    pub dir: V3,
    pub spacing2: Option<f64>,
    pub dir2: Option<V3>,
    pub layer: Option<V3>,
    pub between: Option<(Option<Between>, Option<Between>, Option<Between>)>,
}
fn gt_size() -> Say {
    Say::new("pattern.gapform.err.size")
}
/// `lpatternOffsets(f, r)`: the offsets of a linear pattern by place number (0 = the original).
pub fn lpattern_offsets(f: &Value, r: &Refs) -> Result<Offsets, Say> {
    let mut a_sp = spacing_of(f, false, r.dir, r)?;
    let mut b_sp: Option<f64> = match r.dir2 {
        Some(d2) => Some(spacing_of(f, true, d2, r).map_err(second_nested)?),
        None => None,
    };
    let sides: Vec<bool> = if r.dir2.is_some() { vec![false, true] } else { vec![false] };
    for &s in &sides {
        if step_of_dir(f, s) == 0.0 {
            continue;
        }
        if extent_of(f, s) != "spacing" {
            let fail = Say::new("pattern.step.err.extent");
            return Err(if s { second_nested(fail) } else { fail });
        }
    }
    let d = r.dir;
    let d2 = r.dir2;
    let mut up: Option<V3> = None;
    if layers_of(f) > 1.0 {
        if let Some(bad) = layer_problem(f) {
            return Err(bad);
        }
        let plain = if jv::truthy(f.get("reverse")) { [-d[0], -d[1], -d[2]] } else { d };
        if let Some(ld) = r.layer_dir {
            up = Some(vec::norm(ld));
        } else if let Some(d2v) = d2 {
            let c = vec::cross(vec::norm(plain), vec::norm(d2v));
            if vec::len(c) < 1e-6 {
                return Err(Say::new("pattern.err.layer_parallel"));
            }
            up = Some(vec::norm(c));
        } else {
            up = Some(vec::norm(axis_vec(square_axis(plain))));
        }
    }
    let gap = is_gap_spacing(f);
    let q_of = |k: &str| 1.0 + jv::as_num(f.get(k)).filter(|v| *v != 0.0).unwrap_or(0.0) / 100.0;
    let grow = [q_of("sizeStep"), if d2.is_some() { q_of("sizeStep2") } else { 1.0 }];
    struct Row {
        sign: f64,
        lo: f64,
        hi: f64,
        free: f64,
        q: f64,
        pct: f64,
    }
    let mut rows: [Option<Row>; 2] = [None, None];
    let mut between: (Option<Between>, Option<Between>, Option<Between>) = (None, None, None);
    if gap {
        let list: Vec<(bool, V3)> = match d2 {
            Some(dd2) => vec![(false, d), (true, dd2)],
            None => vec![(false, d)],
        };
        for (s, dd) in list {
            let typed = fnum(f, &key2("spacing", s));
            let ext = extent_of(f, s);
            let xs = if s { b_sp.unwrap_or(f64::NAN) } else { a_sp };
            let sign = if (if ext == "spacing" { typed } else { xs }) < 0.0 { -1.0 } else { 1.0 };
            let Some(measure) = r.measure else { return Err(gt_size()) };
            let Some((lo, hi)) = measure([dd[0] * sign, dd[1] * sign, dd[2] * sign]) else { return Err(gt_size()) };
            let piece = hi - lo;
            let n = count_of(f, s);
            let q = grow[usize::from(s)];
            let mut free = typed.abs();
            if ext == "length" {
                let mut sizes = 0.0;
                let mut i = 0.0;
                while i < n {
                    sizes += piece * js::pow(q, i);
                    i += 1.0;
                }
                free = (fnum(f, &key2("length", s)) - sizes) / (n - 1.0);
                if free < -1e-9 * js::max(1.0, sizes) {
                    let why = Say::with(
                        "pattern.gapform.err.length",
                        vec![
                            ("len", SayVar::N(js::fixed_num(fnum(f, &key2("length", s)), 4))),
                            ("size", SayVar::N(js::fixed_num(sizes, 4))),
                        ],
                    );
                    return Err(if s { second_nested(why) } else { why });
                }
            } else if ext != "spacing" {
                free = xs.abs() - piece;
            }
            let ns = sign * (if ext == "face" || ext == "point" { xs.abs() } else { piece + free });
            if s {
                b_sp = Some(ns)
            } else {
                a_sp = ns
            }
            let bt = Between { piece, step: ns.abs(), gap: free };
            if s {
                between.1 = Some(bt)
            } else {
                between.0 = Some(bt)
            }
            rows[usize::from(s)] = Some(Row { sign, lo, hi, free, q, pct: step_of_dir(f, s) });
        }
    }
    let along = |row: &Row, i: f64, scale: f64| -> f64 {
        let mut v = 0.0;
        let mut k = 1.0;
        while k <= i.abs() {
            let near = js::pow(row.q, k - 1.0);
            let far = js::pow(row.q, k);
            v += row.free * js::pow(1.0 + row.pct / 100.0, k - 1.0)
                + scale * (if i > 0.0 { row.hi * near - row.lo * far } else { row.hi * far - row.lo * near });
            k += 1.0;
        }
        row.sign * js::sign(i) * v
    };
    let mut layer_e: Option<(f64, f64)> = None;
    if let (true, Some(u)) = (gap, up) {
        let ls = fnum(f, "layerSpacing");
        let sign = if ls < 0.0 { -1.0 } else { 1.0 };
        let Some(measure) = r.measure else { return Err(gt_size()) };
        let Some((lo, hi)) = measure([u[0] * sign, u[1] * sign, u[2] * sign]) else { return Err(gt_size()) };
        layer_e = Some((sign, hi - lo));
        between.2 = Some(Between { piece: hi - lo, step: hi - lo + ls.abs(), gap: ls.abs() });
    }
    let total = places(f);
    let mut offsets: Vec<V3> = Vec::new();
    let mut k = 0.0;
    while k < total {
        let (c, n) = layer_cell(f, k);
        let (i, j) = cell_of(f, c);
        let si = js::pow(grow[0], i.abs());
        let sj = js::pow(grow[1], j.abs());
        let u = if gap { rows[0].as_ref().map_or(f64::NAN, |row| along(row, i, sj)) } else { a_sp * stepped(i, step_of_dir(f, false)) };
        let w = if d2.is_none() {
            0.0
        } else if gap {
            rows[1].as_ref().map_or(f64::NAN, |row| along(row, j, si))
        } else {
            b_sp.unwrap_or(f64::NAN) * stepped(j, step_of_dir(f, true))
        };
        let lay = if n == 0.0 {
            0.0
        } else if let Some((sign, piece)) = layer_e {
            n * sign * (piece * si * sj + fnum(f, "layerSpacing").abs())
        } else {
            n * fnum(f, "layerSpacing")
        };
        if !(u.abs() <= STEP_REACH && w.abs() <= STEP_REACH) && (step_of_dir(f, false) != 0.0 || step_of_dir(f, true) != 0.0) {
            return Err(Say::with("pattern.step.err.far", vec![("n", SayVar::N(k))]));
        }
        let mut v = [d[0] * u, d[1] * u, d[2] * u];
        if let Some(d2v) = d2 {
            v = [v[0] + d2v[0] * w, v[1] + d2v[1] * w, v[2] + d2v[2] * w];
        }
        if n != 0.0 {
            if let Some(uu) = up {
                v = [v[0] + uu[0] * lay, v[1] + uu[1] * lay, v[2] + uu[2] * lay];
            }
        }
        offsets.push(v);
        k += 1.0;
    }
    Ok(Offsets {
        total,
        offsets,
        spacing: a_sp,
        dir: d,
        spacing2: if d2.is_some() { b_sp } else { None },
        dir2: d2,
        layer: up,
        between: if gap { Some(between) } else { None },
    })
}
/// What a kernel gives `patternPlaces`: the directions, the layer direction, how a PlaneRef and a PointRef become a plane and a point,
/// the boxes of the seeds and the points of the built seeds.
pub struct Helpers<'a> {
    pub dir: V3,
    pub dir2: Option<V3>,
    pub layer_dir: Option<V3>,
    pub plane: &'a dyn Fn(&Value) -> Plane,
    pub point: &'a dyn Fn(&Value) -> V3,
    pub boxes: &'a dyn Fn() -> Vec<Bx>,
    pub points: &'a dyn Fn() -> Vec<Vec<f64>>,
}
/// `patternPlaces(f, h)`: what a kernel calls: resolve the references this pattern needs, then list the offsets.
pub fn pattern_places(f: &Value, h: &Helpers) -> Result<Offsets, Say> {
    let mut r = Refs { dir: h.dir, dir2: h.dir2, layer_dir: h.layer_dir, ..Refs::default() };
    let sides: Vec<bool> = if h.dir2.is_some() { vec![false, true] } else { vec![false] };
    for s in sides {
        let ext = extent_of(f, s);
        if ext != "face" && ext != "point" {
            continue;
        }
        if r.center.is_none() {
            r.center = Some(box_center(&(h.boxes)()));
        }
        if ext == "face" {
            if let Some(u) = f.get(key2("upto", s)).filter(|v| jv::truthy(Some(v))) {
                let pl = (h.plane)(u);
                if s { r.face2 = Some(pl) } else { r.face = Some(pl) }
            }
        }
        if ext == "point" {
            if let Some(v) = f.get(key2("vertex", s)).filter(|v| jv::truthy(Some(v))) {
                let p = (h.point)(v);
                if s { r.point2 = Some(p) } else { r.point = Some(p) }
            }
        }
    }
    let measure = |dir: V3| -> Option<(f64, f64)> {
        let own = Hold { points: h.points, boxes: Some(h.boxes) };
        let (lo, hi) = extent_along(&own, dir)?;
        let u = vec::norm(dir);
        let mid = vec::dot(box_center(&(h.boxes)()), u);
        Some((lo - mid, hi - mid))
    };
    if is_gap_spacing(f) {
        r.measure = Some(&measure);
        return lpattern_offsets(f, &r);
    }
    lpattern_offsets(f, &r)
}
