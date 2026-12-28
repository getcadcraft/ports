//! drawing-dims.js (0.17.0): what a drawing dimension measures in a view and how it is drawn on the sheet: the references of a
//! dimension or mark as the part is now, the measuring of every type (`measureDim`), the part's own dimensions (`modelShape`),
//! the figure's words (`dimText`), the dimension on the sheet (`drawDim`), center marks and lines (`drawMark`), every dimension
//! and mark of a sheet (`sheetDims`) and the dimension's own unit (`inUnits`). The model-free rules (boxes, angles, text places)
//! are in `drawing_dims_rows`. A view is a [`ViewMap`]; a dimension, a mark, an anchor and the part are the JSON the file holds.
//! Not read: a sketch that holds a block copy (`byId` finds only stored entities) and the bodies list a balloon takes its
//! number from (see `dim_model`).

use crate::dim_figures;
use crate::drawing_anchors::{self as an, Basis, FlatParts, Index};
use crate::drawing_dim_store::{CENTER_PATTERN, TEXT_HEIGHT};
use crate::drawing_dims_rows as rows;
use crate::drawing_dims_rows::{BoxWords, Words};
use crate::drawing_ends as ends;
use crate::drawing_map::ViewMap;
use crate::drawing_units::{self as du, FigureOpts, Rules, Units};
use crate::js;
use crate::jv;
use crate::sketch;
use crate::sketch_dims as sd;
use crate::vec::{self as v, Frame, V3};
use serde_json::{Map, Value, json};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

type P2 = [f64; 2];
const TXT: f64 = TEXT_HEIGHT;
const NAN2: P2 = [f64::NAN, f64::NAN];

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add2(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul2(a: P2, k: f64) -> P2 {
    [a[0] * k, a[1] * k]
}
fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len2(a: P2) -> f64 {
    js::hypot2(a[0], a[1])
}
fn unit2(a: P2) -> P2 {
    let l = len2(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l]
}
fn mid2(a: P2, b: P2) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn n3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn n2(x: Option<&Value>) -> P2 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
/// A truthy array of numbers as a point (the JS reads `a.o`, `a.n` and so on when they are there).
fn p3(x: Option<&Value>) -> Option<V3> {
    if jv::truthy(x) { Some(n3(x)) } else { None }
}
fn kind(a: &Value) -> &str {
    jv::s(a, "k")
}
fn tr(a: &Value, k: &str) -> bool {
    jv::truthy(a.get(k))
}
/// A decimals count the way `toFixed` takes one.
fn dec_of(x: Option<&Value>) -> Option<usize> {
    let n = jv::as_num(x)?;
    if n.is_finite() && n >= 0.0 && n <= 100.0 { Some(n as usize) } else { None }
}
fn p2v(p: P2) -> Value {
    jv::pt2(p)
}
fn pts_v(p: &[P2]) -> Value {
    Value::Array(p.iter().map(|q| jv::pt2(*q)).collect())
}
fn seg_v(s: &[f64; 4]) -> Value {
    jv::nums(s)
}

// ---------------------------------------------------------------- what dimensions are worked out from

/// The segments of one view as the drawing composes it.
#[derive(Clone, Debug, Default)]
pub struct ViewSegs {
    pub visible: Vec<[f64; 4]>,
    pub hidden: Vec<[f64; 4]>,
    pub cut: Vec<[f64; 4]>,
}
/// The lines the views draw (`data` of drawing-dims.js): per view, the flat pattern's own segments and the flat pattern itself.
#[derive(Default)]
pub struct DimData {
    pub views: HashMap<String, ViewSegs>,
    pub flat_segs: Vec<[f64; 4]>,
    pub flat: Option<Value>,
    flat_parts: OnceCell<Option<FlatParts>>,
}
impl DimData {
    pub fn new(views: HashMap<String, ViewSegs>, flat_segs: Vec<[f64; 4]>, flat: Option<Value>) -> DimData {
        DimData { views, flat_segs, flat, flat_parts: OnceCell::new() }
    }
}

/// A hole of the part as dimensions see it (`partHoles`): `words(len)` writes the callout with its lengths by `len`.
#[derive(Clone)]
pub struct DimHole {
    pub o: V3,
    pub d: V3,
    pub dia: f64,
    pub callout: String,
    pub feature: String,
    pub words: Option<HoleWords>,
}
/// `words(len)` of a hole.
pub type HoleWords = Rc<dyn Fn(&dyn Fn(f64) -> String) -> String>;

/// What a hole callout dimension reads from the part: `holeInfo`.
#[derive(Clone)]
pub struct HoleInfo {
    pub callout: String,
    pub count: usize,
    pub feature: String,
    pub dia: f64,
    pub words: Option<HoleWords>,
}

/// `dimModel(part, regen, holes)`: the part as dimensions see it.
pub struct DimModel {
    pub part: Value,
    pub regen: Value,
    pub ix: Index,
    pub frames: HashMap<String, Frame>,
    pub holes: Vec<DimHole>,
    pub named: bool,
}
impl DimModel {
    fn regen_opt(&self) -> Option<&Value> {
        Some(&self.regen).filter(|r| !r.is_null())
    }
    /// `dimModel(...).bodies.numberOf(id)`: the item number of a body in the bodies list, or none.
    /// (`apart` = `referenceImports(part)`, see `body_export`.)
    pub fn body_number_of(&self, id: &str, apart: &[Value]) -> Option<f64> {
        crate::body_export::body_numbers(&self.part, self.regen_opt(), apart).into_iter().rev().find(|(k, _)| k == id).map(|(_, n)| n)
    }
    /// `dimModel(...).bodies.rows()`: the rows of the bodies list.
    pub fn body_rows(&self, apart: &[Value]) -> Vec<Vec<String>> {
        crate::body_export::body_list_rows(&self.part, self.regen_opt(), apart)
    }
}
/// `dimModel(part, regen, holes)`; `regen.frames` is an object feature id → frame.
pub fn dim_model(part: &Value, regen: Option<&Value>, holes: Vec<DimHole>) -> DimModel {
    let regen_v = regen.cloned().unwrap_or(Value::Null);
    let mut frames = HashMap::new();
    if let Some(Value::Object(o)) = regen.and_then(|r| r.get("frames")) {
        for (k, f) in o {
            frames.insert(k.clone(), Frame::from_json(f));
        }
    }
    DimModel {
        part: part.clone(),
        ix: an::anchor_index(regen),
        frames,
        holes,
        named: regen.is_some_and(|r| jv::truthy(r.get("edges")) && jv::truthy(r.get("faces"))),
        regen: regen_v,
    }
}
impl DimModel {
    fn items(&self) -> &[Value] {
        jv::arr(self.part.get("drawing").and_then(|d| d.get("items")))
    }
    fn features(&self) -> &[Value] {
        jv::arr(self.part.get("features"))
    }
}

/// `viewSegments(data, viewId, map)`: the segments a view draws (what a 'uv' anchor must still lie on).
pub fn view_segments(data: &DimData, view_id: &str, map: &ViewMap) -> Vec<[f64; 4]> {
    if map.kind == "flat" {
        return data.flat_segs.clone();
    }
    let key = if map.kind == "detail" { map.parent.clone().unwrap_or_default() } else { view_id.to_string() };
    match data.views.get(&key) {
        Some(vw) => vw.visible.iter().chain(vw.hidden.iter()).chain(vw.cut.iter()).copied().collect(),
        None => Vec::new(),
    }
}
/// `flatParts(data)`: the circles, arcs and straight bend lines of a flat pattern view.
pub fn flat_parts(data: &DimData) -> Option<&FlatParts> {
    data.flat_parts.get_or_init(|| data.flat.as_ref().filter(|f| jv::truthy(Some(f))).map(|f| an::flat_parts_of(Some(f)))).as_ref()
}

/// What `resolveRefs` answers: the refs as the part is now (none: gone) and the indexes of those that are gone.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub refs: Vec<Option<Value>>,
    pub lost: Vec<usize>,
}
/// `resolveRefs(item, model, map, data)`: the refs of a dimension or mark as the part is now.
pub fn resolve_refs(item: &Value, model: &DimModel, map: &ViewMap, data: &DimData) -> Resolved {
    let view = jv::s(item, "view");
    let mut segs: Option<Vec<[f64; 4]>> = None;
    let mut refs: Vec<Option<Value>> = Vec::new();
    for a in jv::arr(item.get("refs")) {
        let k = kind(a);
        let r = if k == "uv" {
            let s = segs.get_or_insert_with(|| view_segments(data, view, map));
            if an::uv_holds(s, n2(a.get("uv")), 0.05) { Some(a.clone()) } else { None }
        } else if k == "sk" {
            let q = model.items().iter().find(|x| jv::strict_eq(x.get("id"), a.get("item")) && jv::s(x, "view") == view);
            let i = jv::as_num(a.get("i")).and_then(js::idx);
            let pt = q.and_then(|q| i.and_then(|i| an::item_point(Some(q), i)));
            pt.map(|pt| {
                let mut o = a.clone();
                jv::set(&mut o, "uv", p2v(pt.uv));
                if let Some(r) = pt.r.filter(|r| *r != 0.0 && !r.is_nan()) {
                    jv::set(&mut o, "r", jv::num(r));
                }
                o
            })
        } else if k == "fc" || k == "fb" {
            if map.kind != "flat" {
                None
            } else {
                let parts = flat_parts(data);
                if k == "fc" {
                    parts.and_then(|p| an::fc_find(p, a)).map(|g| {
                        let mut o = a.clone();
                        jv::set(&mut o, "c", p2v(g.c));
                        jv::set(&mut o, "r", jv::num(g.r));
                        o
                    })
                } else {
                    parts.and_then(|p| an::fb_find(p, a)).map(|b| {
                        let mut o = a.clone();
                        jv::set(&mut o, "uv", Value::Array(vec![p2v(b.a), p2v(b.b)]));
                        if let Some(no) = b.no.as_ref().filter(|n| jv::truthy(Some(n))) {
                            jv::set(&mut o, "no", no.clone());
                        }
                        o
                    })
                }
            }
        } else if k == "il" {
            if tr(a, "item") {
                let q = model.items().iter().find(|q| jv::strict_eq(q.get("id"), a.get("item")) && jv::s(q, "view") == view);
                let side = jv::as_num(a.get("seg")).and_then(js::idx).and_then(|s| an::item_sides(q).get(s).copied());
                side.map(|s| {
                    let mut o = a.clone();
                    jv::set(&mut o, "uv", Value::Array(vec![p2v(s[0]), p2v(s[1])]));
                    o
                })
            } else {
                let s = segs.get_or_insert_with(|| view_segments(data, view, map));
                let (p, q) = (n2(jv::arr(a.get("uv")).first()), n2(jv::arr(a.get("uv")).get(1)));
                let mid = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                if [p, q, mid].iter().all(|x| an::uv_holds(s, *x, 0.05)) { Some(a.clone()) } else { None }
            }
        } else if !model.ix.edges.is_empty() {
            an::resolve_anchor(&model.ix, a, map.basis.map(|b| b.dir))
        } else {
            None
        };
        refs.push(r);
    }
    let lost = refs.iter().enumerate().filter(|(_, r)| r.is_none()).map(|(i, _)| i).collect();
    Resolved { refs, lost }
}

fn project(map: &ViewMap, p: V3) -> P2 {
    map.project(p).unwrap_or(NAN2)
}
/// `uvOfPoint(map, p)`: a model point seen in the view.
pub fn uv_of_point(map: &ViewMap, p: V3) -> Option<P2> {
    map.project(p)
}
fn view_dir(map: &ViewMap) -> Option<V3> {
    map.basis.map(|b| b.dir)
}

/// `anchorUv(map, a, was)`: an anchor's place in view coordinates (resolved, or from its stored numbers).
pub fn anchor_uv(map: &ViewMap, a: Option<&Value>, was: &Value) -> Option<P2> {
    let k = kind(was);
    if k == "uv" {
        return Some(n2(was.get("uv")));
    }
    let q = a.unwrap_or(was);
    if k == "sk" {
        return Some(n2(q.get("uv")));
    }
    if k == "fc" {
        return Some(n2(q.get("c")));
    }
    let p = match a {
        Some(a) => n3(a.get("pt")),
        None => an::stored_point(was, view_dir(map)),
    };
    map.basis.map(|_| project(map, p))
}
fn point3(map: &ViewMap, a: Option<&Value>, was: &Value) -> Option<V3> {
    let k = kind(was);
    if k == "uv" || k == "sk" || k == "fc" {
        return None;
    }
    Some(match a {
        Some(a) => n3(a.get("pt")),
        None => an::stored_point(was, view_dir(map)),
    })
}
fn is_ln(w: &Value) -> bool {
    matches!(kind(w), "l" | "il" | "fb")
}
/// `lineUv(map, a, was)`: an edge's two ends in view coordinates.
pub fn line_uv(map: &ViewMap, a: Option<&Value>, was: &Value) -> Option<[P2; 2]> {
    let q = a.unwrap_or(was);
    let k = kind(q);
    if k == "il" || k == "fb" {
        let u = jv::arr(q.get("uv"));
        return Some([n2(u.first()), n2(u.get(1))]);
    }
    if k == "axis" {
        let e = q.get("ends").filter(|e| jv::truthy(Some(e)))?;
        map.basis?;
        let e = jv::arr(Some(e));
        return Some([project(map, n3(e.first())), project(map, n3(e.get(1)))]);
    }
    Some([project(map, n3(q.get("a"))), project(map, n3(q.get("b")))])
}

/// `edgeDir(map, a, was, square)`: an edge anchor (resolved or not) → (u, e3); u is none when the view sees it end on.
pub fn edge_dir(map: &ViewMap, a: Option<&Value>, was: &Value, square: bool) -> (Option<P2>, Option<V3>) {
    if kind(was) == "l" && map.basis.is_none() {
        return (None, None);
    }
    let Some([p, q]) = line_uv(map, a, was) else { return (None, None) };
    let d = sub2(q, p);
    let l = len2(d);
    let e = a.unwrap_or(was);
    let e3 = if kind(was) == "l" { Some(v::norm(v::sub(n3(e.get("b")), n3(e.get("a"))))) } else { None };
    if !(l > 1e-6) {
        return (None, e3);
    }
    let mut u = mul2(d, 1.0 / l);
    if square {
        u = [-u[1], u[0]];
    }
    (Some(u), e3)
}
/// What `dirOfDim` answers.
#[derive(Clone, Debug)]
pub struct DirOfDim {
    pub u: Option<P2>,
    pub e3: Option<V3>,
    pub lost: bool,
}
/// `dirOfDim(m, model, map, data)`: the edge a dimension 'along' takes its direction from.
pub fn dir_of_dim(m: &Value, model: &DimModel, map: &ViewMap, data: &DimData) -> DirOfDim {
    let was = m.get("dir").and_then(|d| d.get("ref")).filter(|r| jv::truthy(Some(r)));
    let Some(was) = was else { return DirOfDim { u: None, e3: None, lost: true } };
    let res = resolve_refs(&json!({"view": m.get("view").cloned().unwrap_or(Value::Null), "refs": [was]}), model, map, data);
    let square = tr(m.get("dir").unwrap_or(&Value::Null), "square");
    let (u, e3) = edge_dir(map, res.refs.first().and_then(|x| x.as_ref()), was, square);
    DirOfDim { u, e3, lost: !res.lost.is_empty() }
}

/// `holeInfo(model, a, basis)`: the hole of the part a circle anchor is the rim of.
pub fn hole_info(model: &DimModel, a: &Value, basis: Option<&Basis>) -> Option<HoleInfo> {
    if model.holes.is_empty() {
        return None;
    }
    let (ao, an_) = (n3(a.get("o")), n3(a.get("n")));
    let off = |h: &DimHole| {
        let q = v::sub(ao, h.o);
        v::len(v::sub(q, v::mul(h.d, v::dot(q, h.d))))
    };
    let h = model.holes.iter().find(|x| v::dot(v::norm(an_), x.d).abs() > 1.0 - 1e-6 && off(x) < 1e-2)?;
    let alike = model
        .holes
        .iter()
        .filter(|x| {
            x.feature == h.feature
                && x.callout == h.callout
                && basis.is_none_or(|b| (v::dot(x.d, b.dir).abs() - v::dot(h.d, b.dir).abs()).abs() < 1e-6)
        })
        .count();
    Some(HoleInfo { callout: h.callout.clone(), count: alike, feature: h.feature.clone(), dia: h.dia, words: h.words.clone() })
}

// ---------------------------------------------------------------- what a dimension measures

/// What `measureDim` and `modelShape` answer: the shape of a dimension in view coordinates and the facts its figure needs.
#[derive(Clone, Default)]
pub struct Meas {
    /// 'linear' | 'angle' | 'radial' | 'leader'.
    pub shape: String,
    pub lost: bool,
    pub lost_refs: Vec<usize>,
    pub value: f64,
    pub a: P2,
    pub b: P2,
    /// A linear dimension of the part: 'h' | 'v' | 'aligned'.
    pub kind: Option<String>,
    /// The `along` key is there (its value may be none).
    pub has_along: bool,
    pub along: Option<P2>,
    pub dir_uv: Option<P2>,
    pub dia: Option<bool>,
    pub foreshortened: Option<bool>,
    pub ntl: bool,
    pub tangent: bool,
    pub lines: Vec<[P2; 2]>,
    pub c: P2,
    pub r: f64,
    pub mode: Option<String>,
    pub toward: Option<P2>,
    pub text: Option<String>,
    pub hole: Option<HoleInfo>,
    pub to: P2,
    /// The chamfer note of a leader: d, d2, angle.
    pub chamfer: Option<(f64, Option<f64>, f64)>,
    pub stale: bool,
    pub driven: Option<bool>,
    pub source: Option<String>,
    pub tol: Option<Value>,
    pub dec: Option<Value>,
    /// Set by `in_units`, `sheet_dims`.
    pub units: Option<Units>,
    pub mark: bool,
    pub rules: Option<Rules>,
    pub ntl_word: Option<String>,
}
impl Meas {
    fn base(lost: &[usize]) -> Meas {
        Meas { lost: !lost.is_empty(), lost_refs: lost.to_vec(), ..Meas::default() }
    }
    /// The object the JS returns.
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        let mut put = |k: &str, x: Value| {
            o.insert(k.into(), x);
        };
        put("lost", self.lost.into());
        put("lostRefs", Value::Array(self.lost_refs.iter().map(|i| jv::unum(*i)).collect()));
        put("shape", self.shape.as_str().into());
        match self.shape.as_str() {
            "linear" => {
                put("a", p2v(self.a));
                put("b", p2v(self.b));
                put("value", jv::num(self.value));
                if let Some(k) = &self.kind {
                    put("kind", k.as_str().into());
                }
                if self.has_along {
                    put("along", self.along.map_or(Value::Null, p2v));
                }
                if let Some(u) = self.dir_uv {
                    put("dirUv", p2v(u));
                }
                if let Some(d) = self.dia {
                    put("dia", d.into());
                }
                if let Some(d) = self.foreshortened {
                    put("foreshortened", d.into());
                }
                if self.ntl {
                    put("ntl", true.into());
                }
                if self.tangent {
                    put("tangent", true.into());
                }
            }
            "angle" => {
                put("lines", Value::Array(self.lines.iter().map(|l| Value::Array(vec![p2v(l[0]), p2v(l[1])])).collect()));
                if self.driven.is_some() {
                    put("value", jv::num(self.value));
                }
                if self.ntl {
                    put("ntl", true.into());
                    put("foreshortened", true.into());
                }
            }
            "radial" => {
                put("c", p2v(self.c));
                put("r", jv::num(self.r));
                put("value", jv::num(self.value));
                put("mode", self.mode.clone().map_or(Value::Null, Value::String));
                if let Some(t) = self.toward {
                    put("toward", p2v(t));
                }
                if let Some(t) = &self.text {
                    put("text", t.as_str().into());
                }
                if let Some(h) = &self.hole {
                    put("hole", json!({"callout": h.callout, "count": h.count, "feature": h.feature, "dia": jv::num(h.dia)}));
                } else if self.mode.as_deref() == Some("callout") {
                    put("hole", Value::Null);
                }
            }
            _ => {
                put("to", p2v(self.to));
                if let Some(t) = &self.text {
                    put("text", t.as_str().into());
                }
                put("value", jv::num(self.value));
                if let Some((d, d2, ang)) = self.chamfer {
                    put("chamfer", json!({"d": jv::num(d), "d2": d2.map_or(Value::Null, jv::num), "angle": jv::num(ang)}));
                }
                if self.stale {
                    put("stale", true.into());
                }
            }
        }
        if let Some(d) = self.driven {
            put("driven", d.into());
        }
        if let Some(u) = &self.units {
            put("units", u.to_json());
            put("mark", self.mark.into());
        }
        if let Some(w) = &self.ntl_word {
            put("ntlWord", w.as_str().into());
        }
        if let Some(s) = &self.source {
            put("source", s.as_str().into());
        }
        if let Some(t) = &self.tol {
            put("tol", t.clone());
        }
        if let Some(d) = &self.dec {
            put("dec", d.clone());
        }
        Value::Object(o)
    }
}

fn legs_ends(e: &Value) -> Option<[V3; 2]> {
    if kind(e) == "axis" {
        let l = e.get("ends").filter(|x| jv::truthy(Some(x)))?;
        let l = jv::arr(Some(l));
        return Some([n3(l.first()), n3(l.get(1))]);
    }
    if tr(e, "a") && tr(e, "b") { Some([n3(e.get("a")), n3(e.get("b"))]) } else { None }
}

/// `tangentSides(m, map, was, refs, a, b, along, [ia, ib])`: may this linear dimension go to a side of a circle? → (u, ra, rb).
#[allow(clippy::too_many_arguments)]
pub fn tangent_sides(
    m: &Value,
    map: &ViewMap,
    was: &[Value],
    refs: &[Option<Value>],
    a: P2,
    b: P2,
    along: Option<P2>,
    idx: [usize; 2],
) -> Option<(P2, f64, f64)> {
    let basis = map.basis.as_ref()?;
    if was.len() != 2 || map.kind == "iso" {
        return None;
    }
    let circle = |i: usize| kind(&was[i]) == "c";
    if !(circle(0) || circle(1)) || ![0, 1].iter().all(|i| circle(*i) || kind(&was[*i]) == "l") {
        return None;
    }
    let radius = |i: usize| -> Option<f64> {
        if !circle(i) {
            return Some(0.0);
        }
        let c = refs.get(i).and_then(|x| x.as_ref()).unwrap_or(&was[i]);
        let r = jv::n(c, "r");
        if tr(c, "n") && r > 0.0 && v::dot(v::norm(n3(c.get("n"))), basis.dir).abs() > 1.0 - 1e-6 { Some(r) } else { None }
    };
    let ra = radius(idx[0])?;
    let rb = radius(idx[1])?;
    let d = sub2(b, a);
    let ty = jv::s(m, "type");
    let u = if ty == "h" {
        [if d[0] < -1e-9 { -1.0 } else { 1.0 }, 0.0]
    } else if ty == "v" {
        [0.0, if d[1] < -1e-9 { -1.0 } else { 1.0 }]
    } else if len2(d) > 1e-9 {
        unit2(d)
    } else if let Some(al) = along {
        [-al[1], al[0]]
    } else {
        [1.0, 0.0]
    };
    if let Some(al) = along {
        if dot2(u, al).abs() > 1e-6 {
            return None;
        }
    }
    Some((u, ra, rb))
}

/// `measureDim(m, model, map, data, resolved)`: what a dimension measures, in view coordinates.
pub fn measure_dim(m: &Value, model: &DimModel, map: &ViewMap, data: &DimData, resolved: Option<Resolved>) -> Option<Meas> {
    let ty = jv::s(m, "type");
    if ty == "model" {
        return model_dim(m, model, map);
    }
    let Resolved { refs, lost } = resolved.unwrap_or_else(|| resolve_refs(m, model, map, data));
    let was: &[Value] = jv::arr(m.get("refs"));
    let q = |i: usize| refs.get(i).and_then(|x| x.as_ref());
    let base = Meas::base(&lost);
    let mdec = m.get("dec");
    if ty == "radius" || ty == "diameter" || ty == "callout" {
        let a = q(0).or(was.first())?;
        let radial =
            |c: P2, r: f64, value: f64, mode: &str| Meas { shape: "radial".into(), c, r, value, mode: Some(mode.into()), ..base.clone() };
        let rr = jv::n(a, "r");
        if kind(a) == "sk" {
            if !(rr > 0.0) || ty == "callout" {
                return None;
            }
            return Some(radial(n2(a.get("uv")), rr, if ty == "radius" { rr } else { 2.0 * rr }, ty));
        }
        if kind(a) == "fc" {
            if ty == "callout" || !(rr > 0.0) {
                return None;
            }
            return Some(radial(n2(a.get("c")), rr, if ty == "radius" { rr } else { 2.0 * rr }, ty));
        }
        let o = p3(a.get("o"))?;
        let basis = map.basis.as_ref()?;
        let c = project(map, o);
        if ty == "callout" {
            let info = if q(0).is_some() { hole_info(model, a, Some(basis)) } else { None };
            let text = match &info {
                Some(i) => format!("{}{}", if i.count > 1 { format!("{}× ", i.count) } else { String::new() }, i.callout),
                None => {
                    let last = m.get("last").and_then(|l| l.get("text")).filter(|t| jv::truthy(Some(t)));
                    match last {
                        Some(t) => js::string_of(Some(t)),
                        None => format!("Ø{}", dim_figures::fmt_num(2.0 * rr, dec_of(mdec))),
                    }
                }
            };
            let mut g = radial(c, rr, 2.0 * rr, "callout");
            g.text = Some(text);
            g.hole = info;
            return Some(g);
        }
        return Some(radial(c, rr, if ty == "radius" { rr } else { 2.0 * rr }, ty));
    }
    if ty == "angle" {
        let lines: Vec<[P2; 2]> = if was.len() == 3 {
            let mut p: Vec<P2> = Vec::new();
            for i in 0..3 {
                p.push(anchor_uv(map, q(i), &was[i])?);
            }
            vec![[p[0], p[1]], [p[0], p[2]]]
        } else {
            if was.len() != 2 {
                return None;
            }
            if was.iter().any(|w| !matches!(kind(w), "l" | "il" | "axis" | "fb"))
                || (map.basis.is_none() && was.iter().any(|w| matches!(kind(w), "l" | "axis")))
            {
                return None;
            }
            let mut l = Vec::new();
            for i in 0..2 {
                l.push(line_uv(map, q(i), &was[i])?);
            }
            if was.iter().enumerate().any(|(i, w)| kind(w) == "axis" && len2(sub2(l[i][1], l[i][0])) < 0.01) {
                return None;
            }
            l
        };
        let turned = map.basis.is_some() && map.turned;
        let ntl = turned
            && was.len() == 2
            && (0..2).all(|i| legs_ends(q(i).unwrap_or(&was[i])).is_some())
            && (0..2).any(|i| {
                legs_ends(q(i).unwrap_or(&was[i]))
                    .is_some_and(|g| map.basis.is_some_and(|b| v::dot(v::norm(v::sub(g[1], g[0])), b.dir).abs() > 1e-6))
            });
        return Some(Meas { shape: "angle".into(), lines, ntl, ..base });
    }
    // linear
    let (mut a, mut b): (P2, P2);
    let (mut a3, mut b3): (Option<V3>, Option<V3>) = (None, None);
    let mut along: Option<P2> = None;
    if was.len() == 1 {
        let w0 = &was[0];
        let ok = match kind(w0) {
            "l" => map.basis.is_some(),
            "il" => tr(w0, "item") || map.kind == "flat",
            "fb" => map.kind == "flat",
            _ => false,
        };
        if !ok {
            return None;
        }
        let l = line_uv(map, q(0), w0)?;
        a = l[0];
        b = l[1];
        if kind(w0) == "l" {
            let e = q(0).unwrap_or(w0);
            a3 = Some(n3(e.get("a")));
            b3 = Some(n3(e.get("b")));
        }
    } else if was.len() == 2 && (is_ln(&was[0]) || is_ln(&was[1])) {
        if map.basis.is_none() && (kind(&was[0]) == "l" || kind(&was[1]) == "l") {
            return None;
        }
        let li = if is_ln(&was[0]) { 0 } else { 1 };
        let line = line_uv(map, q(li), &was[li])?;
        let other = 1 - li;
        let p = if is_ln(&was[other]) {
            let l = line_uv(map, q(other), &was[other])?;
            mid2(l[0], l[1])
        } else {
            anchor_uv(map, q(other), &was[other])?
        };
        a = p;
        b = rows::foot_on(p, line);
        along = Some(unit2(sub2(line[1], line[0])));
    } else if was.len() == 2 {
        a = anchor_uv(map, q(0), &was[0])?;
        b = anchor_uv(map, q(1), &was[1])?;
        a3 = point3(map, q(0), &was[0]);
        b3 = point3(map, q(1), &was[1]);
    } else {
        return None;
    }
    let mut value = if ty == "h" {
        (b[0] - a[0]).abs()
    } else if ty == "v" {
        (b[1] - a[1]).abs()
    } else if let (true, Some(x), Some(y)) = (map.kind == "iso", a3, b3) {
        v::len(v::sub(y, x))
    } else {
        len2(sub2(b, a))
    };
    // the two ends of one circle seen edge-on: its diameter, marked as one
    let dia = was.len() == 2
        && was.iter().all(|w| kind(w) == "q")
        && faces_join(&was[0]) == faces_join(&was[1])
        && v::dot(n3(was[0].get("side")), n3(was[1].get("side"))) < 0.0;
    let basis_dir = map.basis.map(|b| b.dir);
    let mut foreshortened = map.kind != "iso"
        && a3.is_some()
        && b3.is_some()
        && was.len() == 1
        && match (a3, b3, basis_dir) {
            (Some(x), Some(y), Some(d)) => v::dot(v::norm(v::sub(y, x)), d).abs() > 1e-6,
            _ => false,
        };
    // MW.674: in a turned view a figure that is not the true length says so on the sheet
    let mut ntl = false;
    if let (true, Some(x), Some(y), false) = (map.basis.is_some() && map.turned, a3, b3, dia) {
        let real = v::len(v::sub(y, x));
        ntl = (value - real).abs() > 1e-6 * js::max(1.0, real);
        if ntl {
            foreshortened = true;
        }
    }
    let li = if was.len() == 2 { was.iter().position(|w| kind(w) == "l") } else { None };
    let tangent = if ty == "along" {
        None
    } else {
        tangent_sides(
            m,
            map,
            was,
            &refs,
            a,
            b,
            along,
            match li {
                None => [0, 1],
                Some(l) => [1 - l, l],
            },
        )
    };
    if ty == "along" {
        let d = dir_of_dim(m, model, map, data);
        let mut out = Meas::base(&lost);
        out.lost = out.lost || d.lost;
        if d.lost {
            out.lost_refs.push(was.len());
        }
        out.shape = "linear".into();
        out.a = a;
        out.b = b;
        out.has_along = true;
        out.along = None;
        if let Some(u) = d.u {
            value = dot2(sub2(b, a), u).abs();
            let mut off = false;
            if let (true, Some(x), Some(y), Some(e3)) = (map.basis.is_some() && map.turned, a3, b3, d.e3) {
                let d3 = v::sub(y, x);
                let t = v::dot(d3, e3);
                let real = if tr(m.get("dir").unwrap_or(&Value::Null), "square") { v::len(v::sub(d3, v::mul(e3, t))) } else { t.abs() };
                off = (value - real).abs() > 1e-6 * js::max(1.0, real);
            }
            out.value = value;
            out.dir_uv = Some(u);
            out.dia = Some(false);
            out.foreshortened = Some(off);
            out.ntl = off;
            return Some(out);
        }
        out.value = value;
        out.dia = Some(dia);
        out.foreshortened = Some(foreshortened);
        out.ntl = ntl;
        return Some(out);
    }
    let tan = m.get("tan").and_then(Value::as_str);
    if let (Some((u, ra, rb)), Some(t)) = (tangent, tan.filter(|t| !t.is_empty())) {
        let k = if t == "near" { 1.0 } else { -1.0 };
        a = [a[0] + u[0] * ra * k, a[1] + u[1] * ra * k];
        b = [b[0] - u[0] * rb * k, b[1] - u[1] * rb * k];
        value = if ty == "h" {
            (b[0] - a[0]).abs()
        } else if ty == "v" {
            (b[1] - a[1]).abs()
        } else {
            len2(sub2(b, a))
        };
    }
    let mut out = base;
    out.shape = "linear".into();
    out.a = a;
    out.b = b;
    out.value = value;
    out.has_along = true;
    out.along = along;
    out.dia = Some(dia);
    out.foreshortened = Some(foreshortened);
    out.ntl = ntl;
    out.tangent = tangent.is_some();
    Some(out)
}
fn faces_join(a: &Value) -> String {
    jv::arr(a.get("faces")).iter().map(|f| js::string_of(Some(f))).collect::<Vec<_>>().join(",")
}

// ---------------------------------------------------------------- the part's own dimensions

/// `modelShape(src, model, map)`: a model dimension in a view, or none when this view cannot show it.
pub fn model_shape(src: &Value, model: &DimModel, map: &ViewMap) -> Option<Meas> {
    let f = model.features().iter().find(|x| jv::strict_eq(x.get("id"), src.get("f")))?;
    if tr(f, "suppressed") {
        return None;
    }
    let basis = *map.basis.as_ref()?;
    let ftype = jv::s(f, "type");
    let fname = || f.get("name").map(|n| js::string_of(Some(n)));
    if src.get("k").is_some() {
        if ftype != "sketch" {
            return None;
        }
        let sk = f.get("sketch")?;
        let c = sketch::constraints(sk).iter().find(|k| jv::strict_eq(k.get("id"), src.get("k")))?;
        let frame = model.frames.get(jv::s(f, "id"))?;
        if !rows::faces_plane(Some(basis.dir), frame.n) {
            return None;
        }
        let cty = jv::s(c, "type");
        let crefs: Vec<String> = jv::arr(c.get("refs")).iter().map(|r| js::string_of(Some(r))).collect();
        let (sig, r) = sd::match_sig(sk, cty, &crefs)?;
        let uv = |p: P2| project(map, v::to_world(frame, p[0], p[1]));
        let pt = |id: &str| sketch::pxy(sk, id);
        let ent = |id: &str| sketch::by_id(sk, id);
        let line = |id: &str| -> Option<[P2; 2]> {
            let e = ent(id)?;
            Some([pt(e.str("p1")), pt(e.str("p2"))])
        };
        let cval = jv::n(c, "value");
        let mut out = Meas { value: cval, driven: Some(tr(c, "driven")), source: fname(), ..Meas::default() };
        out.tol = dim_figures::drawing_tol(Some(c), cval);
        out.dec = dim_figures::sketch_tol(Some(c)).get("dec").cloned();
        if cty == "radius" || cty == "diameter" {
            let e = ent(r.first()?)?;
            out.shape = "radial".into();
            out.c = uv(pt(e.str("c")));
            out.r = sketch::radius_of(sk, &e);
            out.mode = Some(cty.into());
            return Some(out);
        }
        if cty == "angle" {
            out.shape = "angle".into();
            let (l0, l1) = (line(r.first()?)?, line(r.get(1)?)?);
            out.lines = vec![[uv(l0[0]), uv(l0[1])], [uv(l1[0]), uv(l1[1])]];
            return Some(out);
        }
        if cty == "major" || cty == "minor" {
            let e = ent(r.first()?)?;
            let el = sd::ellipse_of(sk, &e);
            let major = cty == "major";
            let ang = el.phi + if major { 0.0 } else { std::f64::consts::FRAC_PI_2 };
            let l = if major { el.a } else { el.b };
            out.shape = "linear".into();
            out.a = uv(el.c);
            out.b = uv([el.c[0] + l * js::cos(ang), el.c[1] + l * js::sin(ang)]);
            out.kind = Some("aligned".into());
            return Some(out);
        }
        if matches!(cty, "distance" | "hdistance" | "vdistance") || (cty == "offset" && sig == "LL") {
            let (a, b): (P2, P2);
            if sd::is_edge_dim(cty, &sig) {
                let e = sd::edge_ends(sk, c)?;
                a = e[0];
                b = e[1];
            } else if sig == "L" {
                let l = line(r.first()?)?;
                a = l[0];
                b = l[1];
            } else if sig == "PP" {
                a = pt(r.first()?);
                b = pt(r.get(1)?);
            } else {
                let ln = if sig == "LL" { line(r.get(1)?)? } else { line(if sig == "PL" { r.get(1)? } else { r.first()? })? };
                a = if sig == "LL" {
                    let l = line(r.first()?)?;
                    mid2(l[0], l[1])
                } else if sig == "PL" {
                    pt(r.first()?)
                } else {
                    pt(ent(r.get(1)?)?.str("p1"))
                };
                b = rows::foot_on(a, ln);
            }
            let (ua, ub) = (uv(a), uv(b));
            out.shape = "linear".into();
            if cty == "distance" || cty == "offset" {
                out.a = ua;
                out.b = ub;
                out.kind = Some("aligned".into());
                return Some(out);
            }
            let axis = if cty == "hdistance" { frame.x } else { frame.y };
            let dir = unit2([v::dot(axis, basis.right), v::dot(axis, basis.up)]);
            let k = if dir[0].abs() > 1.0 - 1e-6 {
                "h"
            } else if dir[1].abs() > 1.0 - 1e-6 {
                "v"
            } else {
                "aligned"
            };
            out.a = ua;
            out.kind = Some(k.into());
            out.b = if k != "aligned" { ub } else { add2(ua, mul2(dir, dot2(sub2(ub, ua), dir))) };
            return Some(out);
        }
        return None;
    }
    let field = jv::s(src, "field");
    if field == "depth" {
        if ftype != "extrude" || tr(f, "two") {
            return None;
        }
        let span = rows::extrude_span(f)?;
        let frame = model.frames.get(jv::s(f, "sketch"))?;
        let sf = model.features().iter().find(|x| jv::strict_eq(x.get("id"), f.get("sketch")))?;
        if !rows::in_plane(Some(basis.dir), frame.n) {
            return None;
        }
        let side = v::norm(v::cross(basis.dir, frame.n));
        let pr = sketch::profile(sf.get("sketch")?, 48.0).ok()?;
        let pts: Vec<V3> = pr.loops.iter().flatten().map(|p| v::to_world(frame, p[0], p[1])).collect();
        let mut far = *pts.first()?;
        for p in &pts {
            if v::dot(*p, side) > v::dot(far, side) + 1e-9 {
                far = *p;
            }
        }
        let a = project(map, v::add(far, v::mul(frame.n, span[0])));
        let b = project(map, v::add(far, v::mul(frame.n, span[1])));
        let k = if (b[1] - a[1]).abs() < 1e-9 {
            "h"
        } else if (b[0] - a[0]).abs() < 1e-9 {
            "v"
        } else {
            "aligned"
        };
        return Some(Meas {
            shape: "linear".into(),
            a,
            b,
            kind: Some(k.into()),
            value: jv::n(f, "depth"),
            source: fname(),
            ..Meas::default()
        });
    }
    let tag = if field == "r" { "blend" } else { "bevel" };
    let by_width = jv::is_str(f.get("by"), "width");
    if (field == "r" && (ftype != "fillet" || by_width || f.get("full").is_some_and(Value::is_array)))
        || (field == "chamfer" && ftype != "chamfer")
    {
        return None;
    }
    let prefix = format!("{}.{}:", js::string_of(f.get("id")), tag);
    let mine = |name: &str| name.starts_with(&prefix);
    if field == "r" {
        let fr = jv::n(f, "r");
        for e in &model.ix.edges {
            let Some(c) = an::circ_of(e) else { continue };
            if !jv::arr(e.get("faces")).iter().any(|n| mine(&js::string_of(Some(n)))) {
                continue;
            }
            if !rows::faces_plane(Some(basis.dir), c.n) || (c.r - fr).abs() > 1e-2 * js::max(1.0, fr) {
                continue;
            }
            return Some(Meas {
                shape: "radial".into(),
                c: project(map, c.c),
                r: fr,
                mode: Some("radius".into()),
                value: fr,
                toward: Some(project(map, n3(e.get("at")))),
                source: fname(),
                ..Meas::default()
            });
        }
        return None;
    }
    for face in model.ix.faces.iter().filter(|x| jv::truthy(x.get("name")) && mine(&js::string_of(x.get("name")))) {
        let fname_ = js::string_of(face.get("name"));
        let ends_: Vec<&Value> = model
            .ix
            .edges
            .iter()
            .filter(|e| {
                jv::s(e, "type") == "line"
                    && jv::arr(e.get("faces")).iter().any(|n| js::string_of(Some(n)) == fname_)
                    && (v::dot(v::norm(v::sub(n3(e.get("b")), n3(e.get("a")))), basis.dir).abs() - 1.0).abs() < 1e-6
            })
            .collect();
        if ends_.len() < 2 {
            continue;
        }
        let to = mid2(project(map, n3(ends_[0].get("at"))), project(map, n3(ends_[1].get("at"))));
        let two = jv::is_str(f.get("mode"), "two");
        let angle_mode = jv::is_str(f.get("mode"), "angle");
        let fd = |k: &str| dim_figures::fmt_num(jv::n(f, k), None);
        let text = if two {
            format!("{} × {}", fd("d"), fd("d2"))
        } else {
            format!("{} × {}°", fd("d"), if angle_mode { fd("angle") } else { dim_figures::fmt_num(45.0, None) })
        };
        return Some(Meas {
            shape: "leader".into(),
            to,
            text: Some(text),
            value: jv::n(f, "d"),
            source: fname(),
            chamfer: Some((
                jv::n(f, "d"),
                if two { Some(jv::n(f, "d2")) } else { None },
                if angle_mode { jv::n(f, "angle") } else { 45.0 },
            )),
            ..Meas::default()
        });
    }
    None
}

/// `modelDim(m, model, map)`: a saved model dimension: from the part, or, when its source is gone, as it last was.
pub fn model_dim(m: &Value, model: &DimModel, map: &ViewMap) -> Option<Meas> {
    if let Some(mut g) = m.get("src").and_then(|s| model_shape(s, model, map)) {
        g.lost = false;
        g.lost_refs = Vec::new();
        return Some(g);
    }
    let last = m.get("last").filter(|l| jv::truthy(Some(l)))?;
    Some(Meas {
        shape: "leader".into(),
        to: n2(last.get("at")),
        text: last.get("text").and_then(Value::as_str).map(str::to_string),
        value: jv::n(last, "value"),
        lost: true,
        lost_refs: vec![0],
        stale: true,
        ..Meas::default()
    })
}

// ---------------------------------------------------------------- figures

fn tol_num(x: f64) -> String {
    rows::tol_num(x)
}
fn words_has(s: &str, p: &str) -> bool {
    s.starts_with(p)
}
fn char_slice_from(s: &str, i: usize) -> String {
    s.chars().skip(i).collect()
}
fn index_of(s: &str, pat: &str) -> Option<usize> {
    s.find(pat).map(|b| s[..b].chars().count())
}

/// `isBasic(m, g)` for a measured figure.
fn is_basic(m: &Value, g: &Meas) -> bool {
    tr(m, "basic") && !tr(m, "paren") && g.driven != Some(true) && g.mode.as_deref() != Some("callout")
}
/// `tolOfDim(m, g)`.
fn tol_of(m: &Value, g: &Meas) -> Option<Value> {
    if tr(m, "tol") {
        return m.get("tol").cloned();
    }
    if jv::s(m, "type") == "model" && !tr(m, "noTol") {
        return g.tol.clone().filter(|t| !t.is_null());
    }
    None
}

/// `dimText(m, g)`: the words of a figure → main, upper and lower (stacked, smaller) and the box of a basic figure.
pub fn dim_text(m: &Value, g: &Meas) -> Words {
    let angle = g.shape == "angle";
    let unit = if angle { "°" } else { "" };
    let mut main: String;
    let mut upper: Option<String> = None;
    let mut lower: Option<String> = None;
    let u: Option<&Units> = if angle { None } else { g.units.as_ref() };
    let tol = tol_of(m, g);
    let dec_v = if m.get("dec").is_some_and(|d| !d.is_null()) { m.get("dec") } else { g.dec.as_ref() };
    let dec = dec_of(dec_v);
    let ty_model = if jv::s(m, "type") == "model" {
        g.mode.clone().filter(|s| !s.is_empty()).or_else(|| g.kind.clone()).unwrap_or_default()
    } else {
        jv::s(m, "type").to_string()
    };
    let basic = is_basic(m, g);
    if g.shape == "radial" && g.mode.as_deref() == Some("callout") {
        main = g.text.clone().unwrap_or_default();
    } else if g.shape == "leader" {
        main = g.text.clone().unwrap_or_default();
    } else {
        let sym = if ty_model == "radius" {
            "R"
        } else if ty_model == "diameter" || g.dia == Some(true) {
            "Ø"
        } else {
            ""
        };
        main = if u.is_some() {
            du::figure(
                g.value,
                u,
                FigureOpts {
                    dec: dec.map(|d| d as u32),
                    sym,
                    mark: g.mark,
                    exact: tol.as_ref().is_some_and(|t| jv::truthy(Some(t))) || basic,
                },
            )
        } else {
            format!("{sym}{}{unit}", dim_figures::fmt_num(g.value, dec))
        };
    }
    let o = if basic { None } else { tol.as_ref().filter(|t| jv::truthy(Some(t))) };
    let okind = o.map(|t| jv::s(t, "kind")).unwrap_or("");
    let sym_of = |main: &str| {
        if words_has(main, "Ø") {
            "Ø"
        } else if words_has(main, "R") {
            "R"
        } else {
            ""
        }
    };
    if let (Some(o), true) = (o, g.shape != "leader" && g.mode.as_deref() != Some("callout") && u.is_some()) {
        let sym = sym_of(&main);
        let (plus, minus) = (jv::n(o, "plus"), jv::n(o, "minus"));
        if okind == "limits" {
            let l = du::limit_words(g.value + js::max(plus, minus), g.value + js::min(plus, minus), u, sym);
            upper = l.first().cloned();
            lower = l.get(1).cloned();
            main = String::new();
        } else if okind == "dev" {
            let w = |x: f64| {
                let (a, b) = du::tol_words(x, u, true);
                match b {
                    None => a,
                    Some(b) => format!("{a} [{b}]"),
                }
            };
            upper = Some(w(plus));
            lower = Some(w(minus));
        } else {
            let (a, b) = if okind == "sym" { du::tol_words(jv::n(o, "v"), u, false) } else { (js::string_of(o.get("code")), None) };
            let words = if okind == "sym" { format!(" ±{a}") } else { format!(" {a}") };
            match index_of(&main, " [") {
                None => main = format!("{main}{words}"),
                Some(i) => {
                    let chars: Vec<char> = main.chars().collect();
                    let head: String = chars[..i].iter().collect();
                    let mid: String = chars[i..chars.len().saturating_sub(1)].iter().collect();
                    main = format!("{head}{words}{mid}{}]", b.map_or(String::new(), |b| format!(" ±{b}")));
                }
            }
        }
    } else if let (Some(o), true) = (o, g.shape != "leader" && g.mode.as_deref() != Some("callout")) {
        if okind == "sym" {
            main = format!("{main} ±{}{unit}", tol_num(jv::n(o, "v")));
        } else if okind == "fit" {
            main = format!("{main} {}", js::string_of(o.get("code")));
        } else if okind == "dev" {
            upper = Some(format!("{}{unit}", rows::signed(jv::n(o, "plus"), None)));
            lower = Some(format!("{}{unit}", rows::signed(jv::n(o, "minus"), None)));
        } else {
            let sym = sym_of(&main);
            let (plus, minus) = (jv::n(o, "plus"), jv::n(o, "minus"));
            let mut places = dec.unwrap_or(0);
            for x in [plus, minus, g.value] {
                let t = tol_num(x);
                places = places.max(t.split('.').nth(1).map_or(0, |f| f.chars().count()));
            }
            upper = Some(format!("{sym}{}{unit}", js::to_fixed(g.value + js::max(plus, minus), places)));
            lower = Some(format!("{sym}{}{unit}", js::to_fixed(g.value + js::min(plus, minus), places)));
            main = String::new();
        }
    }
    if let Some(rules) = &g.rules {
        let inch = u.is_some_and(|x| du::is_inch(Some(x)) && x.style.as_deref() != Some("fraction"));
        let style = |s: &str| du::style_figure(s, Some(rules), inch);
        if !main.is_empty() {
            main = style(&main);
        }
        if let Some(up) = &upper {
            upper = Some(style(up));
            lower = lower.as_deref().map(style);
        }
    }
    if (g.driven == Some(true) || tr(m, "paren")) && !main.is_empty() {
        main = format!("({main})");
    }
    let post = if tr(m, "post") { Some(js::string_of(m.get("post"))) } else { None };
    let pre = if tr(m, "pre") { Some(js::string_of(m.get("pre"))) } else { None };
    if basic && !main.is_empty() {
        let (figure, rest) = match index_of(&main, " [") {
            None => (main.clone(), String::new()),
            Some(i) => (main.chars().take(i).collect::<String>(), char_slice_from(&main, i + 1)),
        };
        let after: Vec<String> = [Some(rest), post, g.ntl_word.clone(), if g.lost { Some("(?)".to_string()) } else { None }]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
        let after = after.join(" ");
        let before = pre.unwrap_or_default();
        let whole: Vec<&str> = [before.as_str(), figure.as_str(), after.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
        return Words { main: whole.join(" "), upper: None, lower: None, boxed: Some(BoxWords { before, figure, after }) };
    }
    if let Some(p) = pre.filter(|p| !p.is_empty()) {
        main = if main.is_empty() { p } else { format!("{p} {main}") };
    }
    let add = |word: &str, main: &mut String, upper: &mut Option<String>, lower: &mut Option<String>, to_lower: bool| {
        if to_lower {
            if upper.is_some() {
                if let Some(l) = lower {
                    l.push(' ');
                    l.push_str(word);
                }
            } else {
                main.push(' ');
                main.push_str(word);
            }
        } else if main.is_empty() && upper.is_some() {
            if let Some(u) = upper {
                u.push(' ');
                u.push_str(word);
            }
        } else {
            main.push(' ');
            main.push_str(word);
        }
    };
    if let Some(p) = post.filter(|p| !p.is_empty()) {
        add(&p, &mut main, &mut upper, &mut lower, true);
    }
    if let Some(w) = g.ntl_word.as_deref().filter(|w| !w.is_empty()) {
        add(w, &mut main, &mut upper, &mut lower, false);
    }
    if g.lost {
        add("(?)", &mut main, &mut upper, &mut lower, false);
    }
    Words { main, upper, lower, boxed: None }
}

// ---------------------------------------------------------------- the dimension on the sheet

fn put_end(fills: &mut Vec<Vec<P2>>, segs: &mut Vec<[f64; 4]>, kind: &str, at: P2, dir: P2, k: f64) {
    ends::put_end(fills, segs, kind, at, dir, 3.0 * k, 0.9 * k);
}
fn line(segs: &mut Vec<[f64; 4]>, a: P2, b: P2) {
    if js::hypot2(b[0] - a[0], b[1] - a[1]) > 1e-6 {
        segs.push([a[0], a[1], b[0], b[1]]);
    }
}
fn extension(segs: &mut Vec<[f64; 4]>, from: P2, to: P2, k: f64) {
    let d = sub2(to, from);
    let l = len2(d);
    if l < 1.2 * k {
        return;
    }
    let u = unit2(d);
    line(segs, add2(from, mul2(u, k)), add2(to, mul2(u, 1.5 * k)));
}
fn readable(deg: f64) -> f64 {
    if deg > 90.0 + 1e-6 {
        deg - 180.0
    } else if deg < -90.0 + 1e-6 {
        deg + 180.0
    } else {
        deg
    }
}

/// `refPoint(g, map)`: where a dimension's figure offset is measured from, on the sheet.
pub fn ref_point(g: &Meas, map: &ViewMap) -> P2 {
    match g.shape.as_str() {
        "linear" => {
            let (a, b) = (map.to_sheet(g.a[0], g.a[1]), map.to_sheet(g.b[0], g.b[1]));
            mid2(a, b)
        }
        "radial" => map.to_sheet(g.c[0], g.c[1]),
        "leader" => map.to_sheet(g.to[0], g.to[1]),
        _ => {
            let l: Vec<[P2; 2]> = g.lines.iter().map(|l| [map.to_sheet(l[0][0], l[0][1]), map.to_sheet(l[1][0], l[1][1])]).collect();
            match l.as_slice() {
                [x, y] => rows::vertex_of([*x, *y]).unwrap_or(x[0]),
                _ => NAN2,
            }
        }
    }
}

/// One dimension drawn on the sheet (`drawDim`'s answer).
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub segs: Vec<[f64; 4]>,
    pub fills: Vec<Vec<P2>>,
    pub texts: Vec<Value>,
    pub boxed: [f64; 4],
    pub ref_: P2,
    pub text: String,
    pub value: f64,
    pub shape: String,
    pub s: Option<[P2; 2]>,
    pub dir: Option<P2>,
    pub target: Option<P2>,
    pub w: f64,
    pub h: f64,
    pub rot: Option<f64>,
    pub level: Option<bool>,
}
impl Drawn {
    /// The object the JS returns.
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("segs".into(), Value::Array(self.segs.iter().map(seg_v).collect()));
        o.insert("fills".into(), Value::Array(self.fills.iter().map(|f| pts_v(f)).collect()));
        o.insert("texts".into(), Value::Array(self.texts.clone()));
        o.insert("box".into(), jv::nums(&self.boxed));
        o.insert("ref".into(), p2v(self.ref_));
        o.insert("text".into(), self.text.as_str().into());
        o.insert("value".into(), jv::num(self.value));
        o.insert("shape".into(), self.shape.as_str().into());
        if let Some(s) = self.s {
            o.insert("s".into(), Value::Array(vec![p2v(s[0]), p2v(s[1])]));
        }
        if let Some(d) = self.dir {
            o.insert("dir".into(), p2v(d));
        }
        if let Some(t) = self.target {
            o.insert("target".into(), p2v(t));
        }
        o.insert("w".into(), jv::num(self.w));
        o.insert("h".into(), jv::num(self.h));
        if let Some(r) = self.rot {
            o.insert("rot".into(), jv::num(r));
        }
        if let Some(l) = self.level {
            o.insert("level".into(), l.into());
        }
        Value::Object(o)
    }
}

/// `drawDim(m, g, map, height, sheet, drawing)`: one dimension drawn on the sheet, or none.
pub fn draw_dim(m: &Value, g: &Meas, map: &ViewMap, height: f64, sheet: Option<&Value>, drawing: Option<&Value>) -> Option<Drawn> {
    let k = height / TXT;
    let mut segs: Vec<[f64; 4]> = Vec::new();
    let mut fills: Vec<Vec<P2>> = Vec::new();
    let end1 = ends::resolve_end(m.get("end1"), Some(m), sheet, drawing);
    let end2 = ends::resolve_end(m.get("end2"), Some(m), sheet, drawing);
    let r = ref_point(g, map);
    let off = n2(m.get("off"));
    let l = add2(r, off);
    let ty = jv::s(m, "type");
    let rules_level = g.rules.is_some_and(|x| x.level);
    if g.shape == "linear" {
        let s1 = map.to_sheet(g.a[0], g.a[1]);
        let s2 = map.to_sheet(g.b[0], g.b[1]);
        let kd = if ty == "model" { g.kind.clone().unwrap_or_default() } else { ty.to_string() };
        let mut dir = if kd == "h" {
            [1.0, 0.0]
        } else if kd == "v" {
            [0.0, 1.0]
        } else if len2(sub2(s2, s1)) > 1e-6 {
            unit2(sub2(s2, s1))
        } else {
            [1.0, 0.0]
        };
        if let (true, Some(al)) = (kd == "aligned" && len2(sub2(s2, s1)) <= 1e-6, g.along) {
            dir = [-al[1], al[0]];
        }
        if let Some(du_) = g.dir_uv {
            let t = map.to_sheet(g.a[0] + du_[0] * 1e-3, g.a[1] + du_[1] * 1e-3);
            dir = unit2(sub2(t, s1));
        }
        if dir[0] < -1e-9 || (dir[0].abs() <= 1e-9 && dir[1] < 0.0) {
            dir = mul2(dir, -1.0);
        }
        let on_line = |p: P2| add2(l, mul2(dir, dot2(sub2(p, l), dir)));
        let (d1, d2) = (on_line(s1), on_line(s2));
        let text = dim_text(m, g);
        if jv::s(m, "ext1") != "hide" {
            extension(&mut segs, s1, d1, k);
        }
        if jv::s(m, "ext2") != "hide" {
            extension(&mut segs, s2, d2, k);
        }
        let span = len2(sub2(d2, d1));
        let u = if span > 1e-6 { unit2(sub2(d2, d1)) } else { dir };
        let level = rules_level;
        let lv = if level { Some(rows::place_level(&text, l, k)) } else { None };
        let room = match &lv {
            Some((_, gap)) => u[0].abs() * (gap[2] - gap[0]) + u[1].abs() * (gap[3] - gap[1]) + 6.0 * k,
            None => 0.0,
        };
        let inside = span >= js::max(8.0 * k, room);
        let dim_line = |segs: &mut Vec<[f64; 4]>, a: P2, b: P2| match &lv {
            Some((_, gap)) => {
                for [p, q] in rows::outside_box(a, b, *gap) {
                    line(segs, p, q);
                }
            }
            None => line(segs, a, b),
        };
        dim_line(&mut segs, d1, d2);
        if inside {
            put_end(&mut fills, &mut segs, end1, d1, mul2(u, -1.0), k);
            put_end(&mut fills, &mut segs, end2, d2, u, k);
        } else {
            put_end(&mut fills, &mut segs, end1, d1, u, k);
            put_end(&mut fills, &mut segs, end2, d2, mul2(u, -1.0), k);
            if ends::needs_tail(end1) {
                dim_line(&mut segs, d1, add2(d1, mul2(u, -4.5 * k)));
            }
            if ends::needs_tail(end2) {
                dim_line(&mut segs, d2, add2(d2, mul2(u, 4.5 * k)));
            }
        }
        let sz = rows::text_size(&text, k);
        let along = dot2(sub2(l, d1), u);
        if along < 0.0 {
            dim_line(&mut segs, d1, add2(l, mul2(u, if lv.is_some() { 0.0 } else { -sz.w / 2.0 })));
        } else if along > span {
            dim_line(&mut segs, d2, add2(l, mul2(u, if lv.is_some() { 0.0 } else { sz.w / 2.0 })));
        }
        let rot = readable(js::atan2(dir[1], dir[0]) * 180.0 / std::f64::consts::PI);
        let up = [-js::sin(rot * std::f64::consts::PI / 180.0), js::cos(rot * std::f64::consts::PI / 180.0)];
        let placed = match lv {
            Some((p, _)) => p,
            None => rows::place_text(&text, add2(l, mul2(up, 1.2 * k)), rot, k),
        };
        return Some(Drawn {
            segs,
            fills,
            texts: placed.texts,
            boxed: placed.boxed,
            ref_: r,
            text: rows::text_line(&text),
            value: g.value,
            shape: "linear".into(),
            s: Some([s1, s2]),
            dir: Some(dir),
            target: None,
            w: placed.w,
            h: placed.h,
            rot: Some(if level { 0.0 } else { rot }),
            level: Some(level),
        });
    }
    if g.shape == "angle" {
        let lines: Vec<[P2; 2]> = g.lines.iter().map(|q| [map.to_sheet(q[0][0], q[0][1]), map.to_sheet(q[1][0], q[1][1])]).collect();
        let pair: [[P2; 2]; 2] = [*lines.first()?, *lines.get(1)?];
        let a = rows::angle_of(pair, l)?;
        let rad = js::max(4.0 * k, len2(sub2(l, a.x)));
        let a1 = js::atan2(a.u1[1], a.u1[0]);
        let mut sweep = js::atan2(a.u2[1], a.u2[0]) - a1;
        while sweep > std::f64::consts::PI {
            sweep -= 2.0 * std::f64::consts::PI;
        }
        while sweep < -std::f64::consts::PI {
            sweep += 2.0 * std::f64::consts::PI;
        }
        let pt = |q: f64| [a.x[0] + rad * js::cos(q), a.x[1] + rad * js::sin(q)];
        let n = js::max(4.0, (sweep.abs() * 24.0).ceil()) as usize;
        let val = if ty == "model" { g.value } else { a.value };
        let mut g2 = g.clone();
        g2.value = val;
        let text = dim_text(m, &g2);
        let out = unit2(sub2(l, a.x));
        let lv = if rules_level { Some(rows::place_level(&text, add2(a.x, mul2(out, rad)), k)) } else { None };
        for i in 0..n {
            let (p0, p1) = (pt(a1 + sweep * i as f64 / n as f64), pt(a1 + sweep * (i + 1) as f64 / n as f64));
            match &lv {
                Some((_, gap)) => {
                    for [p, q] in rows::outside_box(p0, p1, *gap) {
                        line(&mut segs, p, q);
                    }
                }
                None => line(&mut segs, p0, p1),
            }
        }
        let sg = if sweep == 0.0 || sweep.is_nan() { 1.0 } else { js::sign(sweep) };
        put_end(&mut fills, &mut segs, end1, pt(a1), [js::sin(a1) * sg, -js::cos(a1) * sg], k);
        put_end(&mut fills, &mut segs, end2, pt(a1 + sweep), [-js::sin(a1 + sweep) * sg, js::cos(a1 + sweep) * sg], k);
        for (i, uu) in [(0usize, a.u1), (1, a.u2)] {
            let reach = js::max_of(lines[i].iter().map(|p| dot2(sub2(*p, a.x), uu)));
            let key = if i == 1 { "ext2" } else { "ext1" };
            if reach < rad && jv::s(m, key) != "hide" {
                extension(&mut segs, add2(a.x, mul2(uu, reach)), add2(a.x, mul2(uu, rad)), k);
            }
        }
        let placed = match lv {
            Some((p, _)) => p,
            None => rows::place_text(&text, add2(l, [out[0] * 2.0 * k, out[1] * 2.0 * k - k]), 0.0, k),
        };
        return Some(Drawn {
            segs,
            fills,
            texts: placed.texts,
            boxed: placed.boxed,
            ref_: r,
            text: rows::text_line(&text),
            value: val,
            shape: "angle".into(),
            w: placed.w,
            h: placed.h,
            ..Drawn::default()
        });
    }
    let text = dim_text(m, g);
    let sz = rows::text_size(&text, k);
    let target: P2;
    if g.shape == "radial" {
        let c = map.to_sheet(g.c[0], g.c[1]);
        let rr = g.r * map.s;
        let mut u = if len2(off) > 1e-6 { unit2(off) } else { [std::f64::consts::FRAC_1_SQRT_2; 2] };
        if let (Some(t), true) = (g.toward, len2(off) <= 1e-6) {
            u = unit2(sub2(map.to_sheet(t[0], t[1]), c));
        }
        target = add2(c, mul2(u, rr));
        let outside = len2(off) > rr + 0.5;
        if outside {
            line(&mut segs, l, target);
            put_end(&mut fills, &mut segs, end1, target, mul2(u, -1.0), k);
        } else {
            line(&mut segs, c, target);
            put_end(&mut fills, &mut segs, end1, target, u, k);
            line(&mut segs, l, add2(c, mul2(u, js::min(rr, len2(off)))));
        }
    } else {
        target = r;
        if len2(sub2(l, target)) > 1.0 {
            line(&mut segs, l, target);
            put_end(&mut fills, &mut segs, end1, target, unit2(sub2(target, l)), k);
        }
    }
    let side = if l[0] >= target[0] { 1.0 } else { -1.0 };
    let level = rules_level;
    line(&mut segs, l, [l[0] + side * if level { 3.0 * k } else { sz.w + 2.0 * k }, l[1]]);
    let placed = if level {
        rows::place_level(&text, [l[0] + side * (sz.w / 2.0 + 4.0 * k), l[1]], k).0
    } else {
        rows::place_text(&text, [l[0] + side * (sz.w / 2.0 + k), l[1] + if text.boxed.is_some() { 1.5 * k } else { k }], 0.0, k)
    };
    Some(Drawn {
        segs,
        fills,
        texts: placed.texts,
        boxed: placed.boxed,
        ref_: r,
        text: rows::text_line(&text),
        value: g.value,
        shape: g.shape.clone(),
        target: Some(target),
        w: placed.w,
        h: placed.h,
        ..Drawn::default()
    })
}

// ---------------------------------------------------------------- center marks

fn cross(segs: &mut Vec<[f64; 4]>, c: P2, m: f64, size: Option<f64>, gap: f64) {
    let arms = [[1.0, 0.0], [0.0, 1.0]];
    match size {
        Some(size) if m > size + gap + 0.2 => {
            for [x, y] in arms {
                segs.push([c[0] - x * size, c[1] - y * size, c[0] + x * size, c[1] + y * size]);
                for k in [-1.0, 1.0] {
                    segs.push([c[0] + x * k * (size + gap), c[1] + y * k * (size + gap), c[0] + x * k * m, c[1] + y * k * m]);
                }
            }
        }
        _ => {
            for [x, y] in arms {
                segs.push([c[0] - x * m, c[1] - y * m, c[0] + x * m, c[1] + y * m]);
            }
        }
    }
}
fn nullish_num(x: Option<&Value>) -> Option<f64> {
    if jv::nullish(x) { None } else { Some(jv::as_num(x).unwrap_or(f64::NAN)) }
}

/// `drawMark(mark, resolved, map, set, round)`: a center mark, a center line or a bolt circle → segments on the sheet. A bolt
/// circle's circle goes into `round` when given.
pub fn draw_mark(
    mark: &Value,
    resolved: &Resolved,
    map: &ViewMap,
    set: Option<&Value>,
    mut round: Option<&mut Vec<[f64; 4]>>,
) -> Vec<[f64; 4]> {
    let mut segs: Vec<[f64; 4]> = Vec::new();
    let was = jv::arr(mark.get("refs"));
    let q = |i: usize| resolved.refs.get(i).and_then(|x| x.as_ref()).or(was.get(i));
    let past = nullish_num(mark.get("past")).or_else(|| nullish_num(set.and_then(|s| s.get("past"))));
    let pattern: Vec<f64> = match set.and_then(|s| s.get("pattern")).filter(|p| jv::truthy(Some(p))) {
        Some(p) => jv::arr(Some(p)).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect(),
        None => CENTER_PATTERN.to_vec(),
    };
    let gap = pattern.get(1).copied().unwrap_or(f64::NAN);
    let sheet = |p: V3| {
        let uv = project(map, p);
        map.to_sheet(uv[0], uv[1])
    };
    let mk = mark.get("kind").and_then(Value::as_str).unwrap_or("");
    let cross_size = set.and_then(|s| s.get("cross")).and_then(|c| jv::as_num(Some(c)));
    if mk == "center" {
        let Some(a) = q(0) else { return segs };
        if !tr(a, "o") || map.basis.is_none() {
            return segs;
        }
        let c = sheet(n3(a.get("o")));
        let m = jv::n(a, "r") * map.s + past.unwrap_or(2.0);
        cross(&mut segs, c, m, cross_size, gap);
    } else if mk == "boltCircle" {
        let Some(a) = q(0) else { return segs };
        if !tr(a, "holes") || map.basis.is_none() {
            return segs;
        }
        let c = sheet(n3(a.get("o")));
        let rr = jv::n(a, "r") * map.s;
        let n = js::max(72.0, js::min(720.0, (2.0 * std::f64::consts::PI * rr / 1.5).ceil())) as usize;
        let nf = n as f64;
        let at = |i: usize| {
            let t = 2.0 * std::f64::consts::PI * ((i % n) as f64) / nf;
            [c[0] + rr * js::cos(t), c[1] + rr * js::sin(t)]
        };
        for i in 0..n {
            let (p, r) = (at(i), at(i + 1));
            let s = [p[0], p[1], r[0], r[1]];
            match round.as_deref_mut() {
                Some(rd) => rd.push(s),
                None => segs.push(s),
            }
        }
        for h in jv::arr(a.get("holes")) {
            let p = sheet(n3(h.get("o")));
            let u = unit2(sub2(p, c));
            let m = jv::n(h, "r") * map.s + past.unwrap_or(2.0);
            segs.push([p[0] - u[0] * m, p[1] - u[1] * m, p[0] + u[0] * m, p[1] + u[1] * m]);
        }
        let m = nullish_num(set.and_then(|s| s.get("cross"))).unwrap_or(3.0);
        cross(&mut segs, c, m, None, gap);
    } else if mk == "axis" {
        let Some(a) = q(0) else { return segs };
        if !tr(a, "ends") || map.basis.is_none() {
            return segs;
        }
        let e = jv::arr(a.get("ends"));
        let (p, r) = (sheet(n3(e.first())), sheet(n3(e.get(1))));
        let (u, k) = (unit2(sub2(r, p)), past.unwrap_or(3.0));
        if len2(sub2(r, p)) > 1e-6 {
            segs.push([p[0] - u[0] * k, p[1] - u[1] * k, r[0] + u[0] * k, r[1] + u[1] * k]);
        }
    } else {
        let mut pts: Vec<P2> = Vec::new();
        for i in 0..2 {
            match was.get(i).and_then(|w| anchor_uv(map, resolved.refs.get(i).and_then(|x| x.as_ref()), w)) {
                Some(p) => pts.push(p),
                None => return segs,
            }
        }
        let (p, r) = (map.to_sheet(pts[0][0], pts[0][1]), map.to_sheet(pts[1][0], pts[1][1]));
        let (u, k) = (unit2(sub2(r, p)), past.unwrap_or(3.0));
        if len2(sub2(r, p)) > 1e-6 {
            segs.push([p[0] - u[0] * k, p[1] - u[1] * k, r[0] + u[0] * k, r[1] + u[1] * k]);
        }
    }
    segs
}

// ---------------------------------------------------------------- the sheet

/// What `sheetDims` answers.
#[derive(Clone, Debug, Default)]
pub struct SheetDims {
    pub thin: Vec<[f64; 4]>,
    pub chain: Vec<[f64; 4]>,
    pub round: Vec<[f64; 4]>,
    pub fills: Vec<Value>,
    pub texts: Vec<Value>,
    pub items: Vec<Value>,
    pub marks: Vec<Value>,
    /// color ('' = the pen's own) → box segments, in the order the colors came.
    pub boxes: Vec<(String, Vec<[f64; 4]>)>,
    pub colored: Option<Vec<(String, Vec<[f64; 4]>)>>,
    pub body_hidden: Vec<Value>,
}
impl SheetDims {
    /// The object the JS returns (a Map as a list of [key, segs]).
    pub fn to_json(&self) -> Value {
        let segs = |s: &[[f64; 4]]| Value::Array(s.iter().map(seg_v).collect());
        let map = |m: &[(String, Vec<[f64; 4]>)]| Value::Array(m.iter().map(|(k, s)| json!([k, segs(s)])).collect());
        let mut o = Map::new();
        o.insert("thin".into(), segs(&self.thin));
        o.insert("chain".into(), segs(&self.chain));
        o.insert("round".into(), segs(&self.round));
        o.insert("fills".into(), Value::Array(self.fills.clone()));
        o.insert("texts".into(), Value::Array(self.texts.clone()));
        o.insert("items".into(), Value::Array(self.items.clone()));
        o.insert("marks".into(), Value::Array(self.marks.clone()));
        o.insert("boxes".into(), map(&self.boxes));
        o.insert("bodyHidden".into(), Value::Array(self.body_hidden.clone()));
        if let Some(c) = &self.colored {
            o.insert("colored".into(), map(c));
        }
        Value::Object(o)
    }
}

fn push_keyed(list: &mut Vec<(String, Vec<[f64; 4]>)>, key: &str, segs: &[[f64; 4]]) {
    match list.iter_mut().find(|(k, _)| k == key) {
        Some((_, v)) => v.extend_from_slice(segs),
        None => list.push((key.to_string(), segs.to_vec())),
    }
}

/// `inUnits(drawing, m, g)`: what `measureDim` gave, in the dimension's own unit.
pub fn in_units(drawing: Option<&Value>, m: &Value, g: Option<Meas>) -> Option<Meas> {
    let g = g?;
    let du_ = du::units_of_dim(drawing, Some(m));
    let Some(units) = du_.units else { return Some(g) };
    let mark = du_.mark;
    let mut out = g.clone();
    out.units = Some(units.clone());
    out.mark = mark;
    let dec = dec_of(m.get("dec")).map(|d| d as u32);
    let len = |x: f64, sym: &str| du::figure(x, Some(&units), FigureOpts { dec, sym, mark, exact: false });
    let hole_words = g.hole.as_ref().and_then(|h| h.words.clone().map(|w| (h.count, w)));
    if let Some((count, words)) = hole_words {
        let f = |x: f64| du::figure(x, Some(&units), FigureOpts { dec: None, sym: "", mark, exact: false });
        out.text = Some(format!("{}{}", if count > 1 { format!("{count}× ") } else { String::new() }, words(&f)));
    } else if g.mode.as_deref() == Some("callout") {
        out.text = Some(len(g.value, "Ø"));
    } else if let Some((d, d2, ang)) = g.chamfer {
        let tail = match d2 {
            Some(d2) => len(d2, ""),
            None => format!("{}°", dim_figures::fmt_num(ang, None)),
        };
        out.text = Some(format!("{} × {}", len(d, ""), tail));
    } else if g.stale {
        let t = g.text.clone().unwrap_or_default();
        let t2 = t.strip_prefix('(').unwrap_or(&t);
        let sym = match t2.chars().next() {
            Some('R') => "R",
            Some('Ø') => "Ø",
            _ => "",
        };
        out.text = Some(format!("{} (?)", len(g.value, sym)));
    }
    Some(out)
}

/// `sheetDims(drawing, maps, data, model0, marksWords, sheet)`: every dimension and mark of a drawing that belongs on the composed
/// sheet. `maps` = view id → map; `marks_words` = (length, angle) in the drawing's language; `app_lang` = the app's language.
#[allow(clippy::too_many_arguments)]
pub fn sheet_dims(
    drawing: &Value,
    maps: &HashMap<String, ViewMap>,
    data: &DimData,
    model0: &DimModel,
    marks_words: Option<(&str, &str)>,
    sheet: Option<&Value>,
    app_lang: &str,
) -> SheetDims {
    let same = model0.part.get("drawing") == Some(drawing);
    let mut sub;
    let model: &DimModel = if same {
        model0
    } else {
        let mut part = model0.part.clone();
        jv::set(&mut part, "drawing", drawing.clone());
        sub = dim_model(&part, Some(&model0.regen).filter(|r| !r.is_null()), model0.holes.clone());
        sub.frames = model0.frames.clone();
        &sub
    };
    let mut out = SheetDims::default();
    let rules = du::dim_rules(Some(drawing), app_lang);
    let hide_model = json!({"regen": model.regen.clone(), "part": model.part.clone()});
    let hid = crate::drawing_body_hide::body_hide_test(drawing, Some(&hide_model));
    for mark in jv::arr(drawing.get("marks")) {
        let view = jv::s(mark, "view");
        let Some(map) = maps.get(view) else { continue };
        if jv::arr(mark.get("refs")).iter().any(|a| hid.reference(view, Some(a))) {
            out.body_hidden.push(json!({"id": mark.get("id").cloned().unwrap_or(Value::Null), "view": view, "kind": "mark"}));
            continue;
        }
        let res = resolve_refs(mark, model, map, data);
        let mut round: Vec<[f64; 4]> = Vec::new();
        let segs = draw_mark(mark, &res, map, drawing.get("centers"), Some(&mut round));
        out.chain.extend_from_slice(&segs);
        out.round.extend_from_slice(&round);
        let mut all = round;
        all.extend_from_slice(&segs);
        out.marks.push(json!({
            "id": mark.get("id").cloned().unwrap_or(Value::Null), "view": view, "lost": !res.lost.is_empty(),
            "segs": all.iter().map(seg_v).collect::<Vec<_>>()
        }));
    }
    for m in jv::arr(drawing.get("dims")) {
        let view = jv::s(m, "view");
        let Some(map) = maps.get(view) else { continue };
        let mut g = in_units(Some(drawing), m, measure_dim(m, model, map, data, None));
        if let Some(g) = g.as_mut() {
            g.rules = Some(rules);
            if g.ntl {
                if let Some((len, ang)) = marks_words {
                    g.ntl_word = Some(if g.shape == "angle" { ang.to_string() } else { len.to_string() });
                }
            }
        }
        let height = {
            let th = m.get("th").filter(|t| jv::truthy(Some(t)));
            let td = drawing.get("textHeight").filter(|t| jv::truthy(Some(t)));
            jv::as_num(th.or(td)).unwrap_or(TXT)
        };
        let p = g.as_ref().and_then(|g| draw_dim(m, g, map, height, sheet, Some(drawing)));
        let id = m.get("id").cloned().unwrap_or(Value::Null);
        if hid.dim(m) {
            let text = match &p {
                Some(p) => p.text.clone(),
                None => m
                    .get("last")
                    .and_then(|l| l.get("text"))
                    .filter(|t| jv::truthy(Some(t)))
                    .map(|t| js::string_of(Some(t)))
                    .unwrap_or_default(),
            };
            out.body_hidden.push(json!({"id": id, "view": view, "kind": "dim", "text": text}));
            continue;
        }
        let (Some(p), Some(g)) = (p, g) else {
            let text = m
                .get("last")
                .and_then(|l| l.get("text"))
                .filter(|t| jv::truthy(Some(t)))
                .map(|t| js::string_of(Some(t)))
                .unwrap_or_default();
            out.items.push(json!({"id": id, "view": view, "missing": true, "lost": true, "lostRefs": [0], "text": text}));
            continue;
        };
        let color = m.get("color").filter(|c| jv::truthy(Some(c))).map(|c| js::string_of(Some(c)));
        match &color {
            Some(c) => push_keyed(out.colored.get_or_insert_with(Vec::new), c, &p.segs),
            None => out.thin.extend_from_slice(&p.segs),
        }
        let boxes = rows::frame_segs(&p.texts);
        if !boxes.is_empty() {
            push_keyed(&mut out.boxes, color.as_deref().unwrap_or(""), &boxes);
        }
        for f in &p.fills {
            match &color {
                Some(c) => {
                    let mut o = Map::new();
                    for (i, pt) in f.iter().enumerate() {
                        o.insert(i.to_string(), p2v(*pt));
                    }
                    o.insert("color".into(), c.as_str().into());
                    out.fills.push(Value::Object(o));
                }
                None => out.fills.push(pts_v(f)),
            }
        }
        for t in &p.texts {
            match &color {
                Some(c) => {
                    let mut t2 = t.clone();
                    jv::set(&mut t2, "color", c.as_str().into());
                    out.texts.push(t2);
                }
                None => out.texts.push(t.clone()),
            }
        }
        let mut it = Map::new();
        it.insert("id".into(), id);
        it.insert("view".into(), view.into());
        it.insert("box".into(), jv::nums(&p.boxed));
        it.insert("ref".into(), p2v(p.ref_));
        it.insert("text".into(), p.text.as_str().into());
        it.insert("value".into(), jv::num(p.value));
        it.insert("shape".into(), p.shape.as_str().into());
        if let Some(s) = p.s {
            it.insert("s".into(), Value::Array(vec![p2v(s[0]), p2v(s[1])]));
        }
        if let Some(d) = p.dir {
            it.insert("dir".into(), p2v(d));
        }
        if let Some(t) = p.target {
            it.insert("target".into(), p2v(t));
        }
        it.insert("w".into(), jv::num(p.w));
        it.insert("h".into(), jv::num(p.h));
        it.insert("rot".into(), jv::num(p.rot.filter(|r| *r != 0.0 && !r.is_nan()).unwrap_or(0.0)));
        it.insert("level".into(), p.level.unwrap_or(false).into());
        it.insert("lost".into(), g.lost.into());
        it.insert("lostRefs".into(), Value::Array(g.lost_refs.iter().map(|i| jv::unum(*i)).collect()));
        if g.tangent {
            it.insert("tangent".into(), true.into());
        }
        it.insert("foreshortened".into(), g.foreshortened.unwrap_or(false).into());
        if let Some(s) = &g.source {
            it.insert("source".into(), s.as_str().into());
        }
        if g.driven == Some(true) {
            it.insert("driven".into(), true.into());
        }
        if jv::s(m, "type") == "model" {
            if let Some(t) = g.tol.as_ref().filter(|t| jv::truthy(Some(t))) {
                it.insert("srcTol".into(), t.clone());
            }
        }
        if let Some(u) = &g.units {
            if g.shape != "angle" && g.chamfer.is_none() && g.mode.as_deref() != Some("callout") {
                it.insert("rounded".into(), du::rounded_from(g.value, Some(u)).map_or(Value::Null, |(a, b)| json!({"inch": a, "mm": b})));
            }
        }
        out.items.push(Value::Object(it));
    }
    out
}

/// `noteAt(note, model, map)`: a GD&T or finish symbol as the part is now → (at, lost).
pub fn note_at(note: &Value, model: Option<&DimModel>, map: &ViewMap) -> (P2, bool) {
    let at = n2(note.get("at"));
    let (Some(model), Some(basis)) = (model, map.basis.as_ref()) else { return (at, false) };
    if !tr(note, "ref") {
        return (at, false);
    }
    let r = if model.ix.edges.is_empty() {
        None
    } else {
        an::resolve_anchor(&model.ix, note.get("ref").unwrap_or(&Value::Null), Some(basis.dir))
    };
    match r {
        Some(r) => (project(map, n3(r.get("pt"))), false),
        None => (at, true),
    }
}
