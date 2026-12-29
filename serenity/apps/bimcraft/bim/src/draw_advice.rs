//! draw-advice.js (0.10 BK.73, the JavaScript 0.17.0 `app/draw-advice.js`): advice at the moment of drawing, "no roadblocks: checks
//! advise and never block". A size outside what is usual in practice (a stair 400 mm wide, a riser of 320 mm, a column 40 mm across)
//! is made as asked and noted here; only what cannot be built at all (under `FLOOR` mm, or no number) is refused. The advice is a
//! warning in the Problems panel (source "bimcraft.advice"), never an error. No DOM. The inputs are plain JSON read as the JavaScript
//! reads them (`s.width` is `Number`-coerced where it is compared); an advice is `(code, vars)`.
//!
//! The advice log of the JavaScript (`advise`, `advice`, `clearAdvice`, `onAdvice`) is a module-level list there: here it is an
//! [`AdviceLog`] value the caller holds.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Map, Value as J, json};

use crate::js;
use crate::jsv::{get, jnum, num, sval, truthy};

pub const FLOOR: f64 = 10.0;
pub const CEIL: f64 = 100000.0;
/// `USUAL`: the usual ranges by kind (the numbers; `across`, `tall`, `size`, `length`, `tread` and `width` are lower limits)
pub const USUAL_STAIR_WIDTH: [f64; 2] = [500.0, 5000.0];
pub const USUAL_STAIR_RISER: [f64; 2] = [100.0, 300.0];
pub const USUAL_STAIR_TREAD: [f64; 2] = [150.0, 600.0];
pub const USUAL_SPIRAL_POST: [f64; 2] = [40.0, 400.0];
pub const USUAL_SPIRAL_TREAD: f64 = 100.0;
pub const USUAL_COLUMN_ACROSS: f64 = 50.0;
pub const USUAL_COLUMN_TALL: f64 = 300.0;
pub const USUAL_RAMP_WIDTH: f64 = 300.0;
pub const USUAL_OPENING_SIZE: f64 = 100.0;
pub const USUAL_GRID_LENGTH: f64 = 100.0;
pub const USUAL_WALL_LENGTH: f64 = 50.0;
pub const USUAL_LEVEL_HEIGHT: [f64; 2] = [1000.0, 100000.0];
pub const USUAL_DORMER_WIDTH: [f64; 2] = [600.0, 12000.0];
pub const USUAL_DORMER_HEIGHT: [f64; 2] = [300.0, 4000.0];
pub const USUAL_DORMER_OVERHANG: [f64; 2] = [0.0, 1000.0];
pub const USUAL_DORMER_WALL: [f64; 2] = [50.0, 400.0];
pub const USUAL_PAD_SLOPE: [f64; 2] = [1.0, 10.0];
/// What is still refused for a building pad's side slope (run per rise)
pub const PAD_SLOPE: [f64; 2] = [0.1, 100.0];
/// A level's height: refused only under `FLOOR` or over 10 km
pub const LEVEL_MAX: f64 = 1e7;
/// The usual steepest accessible ramp, run per rise (a planning value)
pub const RAMP_PLANNING: f64 = 12.0;

/// One advice: its code suffix (`width`, `riser`, …) and the fills.
pub type Advice = Vec<(String, J)>;

fn mm(v: f64) -> f64 {
    js::round(v)
}
fn outside(v: f64, r: [f64; 2]) -> bool {
    !(v >= r[0] && v <= r[1])
}
fn item(what: &str, vars: J) -> (String, J) {
    (what.to_string(), vars)
}
fn n(v: &J, k: &str) -> f64 {
    num(get(v, k))
}

/// `stairAdvice(s)`
pub fn stair_advice(s: &J) -> Advice {
    let mut out = Vec::new();
    let (w, r, t) = (n(s, "width"), n(s, "riserMax"), n(s, "tread"));
    if outside(w, USUAL_STAIR_WIDTH) {
        out.push(item("width", json!({ "is": jnum(mm(w)), "lo": jnum(USUAL_STAIR_WIDTH[0]), "hi": jnum(USUAL_STAIR_WIDTH[1]) })));
    }
    if outside(r, USUAL_STAIR_RISER) {
        out.push(item("riser", json!({ "is": jnum(mm(r)), "lo": jnum(USUAL_STAIR_RISER[0]), "hi": jnum(USUAL_STAIR_RISER[1]) })));
    }
    if outside(t, USUAL_STAIR_TREAD) {
        out.push(item("tread", json!({ "is": jnum(mm(t)), "lo": jnum(USUAL_STAIR_TREAD[0]), "hi": jnum(USUAL_STAIR_TREAD[1]) })));
    }
    out
}
/// `columnAdvice(c, height)`: `height` is `None` where it is not a finite number
pub fn column_advice(c: &J, height: Option<f64>) -> Advice {
    let mut out = Vec::new();
    let across = if sval(get(c, "shape")) == "round" { n(c, "width") } else { js::min(n(c, "width"), n(c, "depth")) };
    if !(across >= USUAL_COLUMN_ACROSS) {
        out.push(item("across", json!({ "is": jnum(mm(across)), "lo": jnum(USUAL_COLUMN_ACROSS) })));
    }
    if let Some(h) = height.filter(|h| h.is_finite()) {
        if !(h >= USUAL_COLUMN_TALL) {
            out.push(item("tall", json!({ "is": jnum(mm(h)), "lo": jnum(USUAL_COLUMN_TALL) })));
        }
    }
    out
}
/// `rampSlopeText(k)`: "1:" and the run per rise to one decimal
pub fn ramp_slope_text(k: f64) -> String {
    format!("1:{}", js::num_str(js::round(k * 10.0) / 10.0))
}
/// `rampAdvice(r)`: a curved ramp's slope is the centre line's (`slope`, run per rise) and its inner edge is steeper (`innerSlope`):
/// both are compared with the planning value 1:12
pub fn ramp_advice(r: &J) -> Advice {
    let mut out = Vec::new();
    let w = n(r, "width");
    if !(w >= USUAL_RAMP_WIDTH) {
        out.push(item("width", json!({ "is": jnum(mm(w)), "lo": jnum(USUAL_RAMP_WIDTH) })));
    }
    if sval(get(r, "shape")) == "curved" {
        let (slope, inner) = (n(r, "slope"), n(r, "innerSlope"));
        if slope < RAMP_PLANNING - 1e-9 {
            out.push(item("steep", json!({ "is": ramp_slope_text(slope), "lo": ramp_slope_text(RAMP_PLANNING) })));
        }
        if inner > 0.0 && inner < RAMP_PLANNING - 1e-9 {
            out.push(item("inner", json!({ "is": ramp_slope_text(inner), "lo": ramp_slope_text(RAMP_PLANNING) })));
        }
    }
    out
}
/// `openingAdvice(op)`
pub fn opening_advice(op: &J) -> Advice {
    let (w, h) = (n(op, "width"), n(op, "height"));
    if !(w >= USUAL_OPENING_SIZE && h >= USUAL_OPENING_SIZE) {
        vec![item("size", json!({ "w": jnum(mm(w)), "h": jnum(mm(h)), "lo": jnum(USUAL_OPENING_SIZE) }))]
    } else {
        vec![]
    }
}
/// `gridAdvice(len)`
pub fn grid_advice(len: f64) -> Advice {
    if !(len >= USUAL_GRID_LENGTH) { vec![item("short", json!({ "is": jnum(mm(len)), "lo": jnum(USUAL_GRID_LENGTH) }))] } else { vec![] }
}
/// `wallAdvice(len)`
pub fn wall_advice(len: f64) -> Advice {
    if !(len >= USUAL_WALL_LENGTH) { vec![item("short", json!({ "is": jnum(mm(len)), "lo": jnum(USUAL_WALL_LENGTH) }))] } else { vec![] }
}
/// `levelAdvice(height)`: `height` is `None` where it is not a finite number
pub fn level_advice(height: Option<f64>) -> Advice {
    match height {
        Some(h) if h.is_finite() && h > 0.0 && outside(h, USUAL_LEVEL_HEIGHT) => {
            vec![item("height", json!({ "is": jnum(mm(h)), "lo": jnum(USUAL_LEVEL_HEIGHT[0]), "hi": jnum(USUAL_LEVEL_HEIGHT[1]) }))]
        }
        _ => vec![],
    }
}
/// `dormerAdvice(d)`
pub fn dormer_advice(d: &J) -> Advice {
    let off = outside(n(d, "width"), USUAL_DORMER_WIDTH)
        || outside(n(d, "height"), USUAL_DORMER_HEIGHT)
        || outside(n(d, "overhang"), USUAL_DORMER_OVERHANG)
        || outside(n(d, "wall"), USUAL_DORMER_WALL);
    if off {
        vec![item(
            "size",
            json!({ "w": jnum(mm(n(d, "width"))), "h": jnum(mm(n(d, "height"))), "o": jnum(mm(n(d, "overhang"))), "t": jnum(mm(n(d, "wall"))) }),
        )]
    } else {
        vec![]
    }
}
/// `spiralAdvice(s)`
pub fn spiral_advice(s: &J) -> Advice {
    let mut out = Vec::new();
    let (post, tread) = (n(s, "post"), n(s, "tread"));
    if outside(post, USUAL_SPIRAL_POST) {
        out.push(item("post", json!({ "is": jnum(mm(post)), "lo": jnum(USUAL_SPIRAL_POST[0]), "hi": jnum(USUAL_SPIRAL_POST[1]) })));
    }
    if !(tread >= USUAL_SPIRAL_TREAD) {
        out.push(item("tread", json!({ "is": jnum(mm(tread)), "lo": jnum(USUAL_SPIRAL_TREAD) })));
    }
    out
}
/// `padAdvice(p)`
pub fn pad_advice(p: &J) -> Advice {
    let s = n(p, "slope");
    if outside(s, USUAL_PAD_SLOPE) {
        vec![item(
            "slope",
            json!({ "is": jnum(js::round(s * 100.0) / 100.0), "lo": jnum(USUAL_PAD_SLOPE[0]), "hi": jnum(USUAL_PAD_SLOPE[1]) }),
        )]
    } else {
        vec![]
    }
}

/// A recorded advice of `model_advice`: `{ code, kind, vars, part, about }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub code: String,
    pub kind: String,
    pub vars: J,
    pub part: String,
    pub about: J,
}
impl Rec {
    pub fn to_json(&self) -> J {
        json!({ "code": self.code, "kind": self.kind, "vars": self.vars, "part": self.part, "about": self.about })
    }
}
fn strict_num(v: Option<&J>) -> Option<f64> {
    match v {
        Some(J::Number(x)) => x.as_f64(),
        _ => None,
    }
}
fn list_of<'a>(m: &'a J, k: &str) -> &'a [J] {
    get(m, k).and_then(J::as_array).map(Vec::as_slice).unwrap_or(&[])
}
/// `modelAdvice(m, cap)`: everything unusual in a model, from plain data: the same rules as at the moment of drawing, so the advice
/// is there again when a file is opened and gone when the thing is put right. At most `cap` of one kind.
pub fn model_advice(m: &J, cap: usize) -> Vec<Rec> {
    let mut out: Vec<Rec> = Vec::new();
    let mut per: Vec<(String, usize)> = Vec::new();
    let mut put = |kind: &str, items: Advice, id: Option<&J>, label: &str| {
        for (what, vars) in items {
            let slot = match per.iter().position(|(k, _)| k == kind) {
                Some(i) => i,
                None => {
                    per.push((kind.to_string(), 0));
                    per.len() - 1
                }
            };
            per[slot].1 += 1;
            if per[slot].1 > cap {
                return;
            }
            let has = truthy(id);
            let ids = if has { sval(id) } else { String::new() };
            out.push(Rec {
                code: format!("advice.{kind}.{what}"),
                kind: kind.to_string(),
                part: format!("{ids}|{}", crate::jsv::stringify(&vars)),
                vars,
                about: if has { json!([{ "kind": "element", "id": ids, "label": label }]) } else { json!([]) },
            });
        }
    };
    for s in list_of(m, "stairs") {
        let guid = get(s, "guid");
        if sval(get(s, "kind")) == "spiral" {
            let mut items: Advice = stair_advice(s).into_iter().filter(|(c, _)| c == "riser").collect();
            items.extend(spiral_advice(s));
            put("spiral", items, guid, "Stair");
        } else {
            put("stair", stair_advice(s), guid, "Stair");
        }
    }
    for s in list_of(m, "stairs") {
        let foot = sval(get(s, "footState"));
        if truthy(get(s, "groundFoot")) && (foot == "noground" || foot == "buried") {
            put("stair", vec![item(&foot, json!({}))], get(s, "guid"), "Stair");
        }
    }
    for f in list_of(m, "floors") {
        if get(f, "ground").and_then(|g| get(g, "state")).and_then(J::as_str) == Some("noground") {
            put("floor", vec![item("noground", json!({}))], get(f, "guid"), "Floor");
        }
    }
    for c in list_of(m, "columns") {
        put("column", column_advice(c, strict_num(get(c, "h"))), get(c, "guid"), "Column");
    }
    for r in list_of(m, "ramps") {
        put("ramp", ramp_advice(r), get(r, "guid"), "Ramp");
    }
    for o in list_of(m, "openings") {
        put("opening", opening_advice(o), get(o, "guid"), if sval(get(o, "kind")) == "window" { "Window" } else { "Door" });
    }
    for g in list_of(m, "grids") {
        for x in list_of(g, "axes") {
            let pt = |k: &str, i: usize| num(get(x, k).and_then(|p| p.get(i)));
            let len = (pt("b", 0) - pt("a", 0)).hypot(pt("b", 1) - pt("a", 1));
            let tag = if truthy(get(x, "tag")) { sval(get(x, "tag")) } else { String::new() };
            put("grid", grid_advice(len), get(g, "guid"), &format!("Grid {tag}"));
        }
    }
    for w in list_of(m, "walls") {
        put("wall", wall_advice(n(w, "len")), get(w, "guid"), "Wall");
    }
    for l in list_of(m, "levels") {
        let label = if truthy(get(l, "name")) { sval(get(l, "name")) } else { "Level".to_string() };
        put("level", level_advice(strict_num(get(l, "height"))), get(l, "guid"), &label);
    }
    for d in list_of(m, "dormers") {
        put("dormer", dormer_advice(d), get(d, "guid"), "Dormer");
    }
    for p in list_of(m, "pads") {
        put("pad", pad_advice(p), get(p, "guid"), "Building pad");
    }
    out
}

/// One recorded advice of the log: a [`Rec`] and its sequence number `n`.
#[derive(Clone, Debug, PartialEq)]
pub struct Logged {
    pub rec: Rec,
    pub n: u64,
}
impl Logged {
    pub fn to_json(&self) -> J {
        let mut o = self.rec.to_json();
        if let Some(m) = o.as_object_mut() {
            m.insert("n".into(), json!(self.n));
        }
        o
    }
}
type Listener = Box<dyn FnMut(&[Logged])>;
/// The module-level advice list of the JavaScript (`advise`, `advice`, `clearAdvice`, `onAdvice`).
#[derive(Default)]
pub struct AdviceLog {
    list: Vec<Logged>,
    seq: u64,
    subs: Vec<(usize, Listener)>,
    next_sub: usize,
}
impl AdviceLog {
    pub fn new() -> AdviceLog {
        AdviceLog::default()
    }
    fn tell(&mut self) {
        let snap = self.list.clone();
        for (_, f) in self.subs.iter_mut() {
            f(&snap);
        }
    }
    /// `advise(kind, items, about)`: record advice (`about` = `{ id, label }` of the element when it is known). The same advice
    /// about the same thing is kept once. → the advice records made
    pub fn advise(&mut self, kind: &str, items: &[(String, J)], about: Option<&J>) -> Vec<Logged> {
        let mut made = Vec::new();
        for (what, vars) in items {
            let code = format!("advice.{kind}.{what}");
            let id_text = about.and_then(|a| get(a, "id")).filter(|v| truthy(Some(v))).map(|v| sval(Some(v))).unwrap_or_default();
            let part = format!("{id_text}|{}", crate::jsv::stringify(vars));
            self.list.retain(|a| !(a.rec.code == code && a.rec.part == part));
            self.seq += 1;
            let about_list = match about {
                Some(a) => {
                    json!([{ "kind": "element", "id": sval(get(a, "id")), "label": if truthy(get(a, "label")) { sval(get(a, "label")) } else { String::new() } }])
                }
                None => json!([]),
            };
            let a = Logged { rec: Rec { code, kind: kind.to_string(), vars: vars.clone(), part, about: about_list }, n: self.seq };
            self.list.push(a.clone());
            made.push(a);
        }
        if self.list.len() > 60 {
            let cut = self.list.len() - 60;
            self.list.drain(..cut);
        }
        if !made.is_empty() {
            self.tell();
        }
        made
    }
    /// `advice()`
    pub fn advice(&self) -> Vec<Logged> {
        self.list.clone()
    }
    /// `clearAdvice()`
    pub fn clear_advice(&mut self) {
        if !self.list.is_empty() {
            self.list.clear();
            self.tell();
        }
    }
    /// `onAdvice(fn)` → the id `off_advice` takes
    pub fn on_advice(&mut self, f: Listener) -> usize {
        self.next_sub += 1;
        self.subs.push((self.next_sub, f));
        self.next_sub
    }
    /// the `off()` `onAdvice` returns
    pub fn off_advice(&mut self, id: usize) -> bool {
        let before = self.subs.len();
        self.subs.retain(|(i, _)| *i != id);
        self.subs.len() != before
    }
}
/// `adviceProblems(items, t)`: the Problems shape: severity "warning", code `advice.<kind>.<what>`; `t(code, vars)` is the translator
pub fn advice_problems(items: &[Rec], t: &dyn Fn(&str, &J) -> String) -> Vec<J> {
    items
        .iter()
        .map(|a| {
            let mut o = Map::new();
            o.insert("code".into(), json!(a.code));
            o.insert("severity".into(), json!("warning"));
            o.insert("part".into(), json!(a.part));
            o.insert("msg".into(), json!({ "key": a.code, "vars": a.vars }));
            o.insert("text".into(), json!(t(&a.code, &a.vars)));
            o.insert("about".into(), a.about.clone());
            o.insert("source".into(), json!({ "name": "bimcraft.advice" }));
            J::Object(o)
        })
        .collect()
}
