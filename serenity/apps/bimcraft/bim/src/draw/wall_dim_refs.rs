//! wall-dim-refs.js — MW.542: what a reference dimension can measure to besides two wall faces, and where those points are. No model
//! access: the host gives the walls and a [`DimCtx`] (grid lines, columns, openings in the plan of the dimension's level).
//!
//! A reference is a JSON object as the stored dimension record keeps it:
//! `{ wall, reference, station }` a wall face or centre line; `{ wall, reference, station: 0|1, end: true }` one end of a wall;
//! `{ grid: tag, near: [x, y] }` a grid line; `{ column: guid }` the middle of a column; `{ opening: guid, at: 'a'|'c'|'b' }`.
//!
//! ref_kind, plain_pair, ref_key, valid_ref, ref_line, ref_point, pair_geom (and the helpers unit, foot, grid_ref).

use cc_io_ifc::model::Id;
use serde_json::Value as J;

use crate::api::R;
use crate::draw::m::{self, V2};
use crate::draw::wall_dimensions::reference_point;
use crate::draw::wall_model::ModelWall;
use crate::draw::writer::W;

/// A grid line in a level's plan (`{ tag, a, b, id }`).
#[derive(Clone, Debug, PartialEq)]
pub struct GridRef {
    pub tag: String,
    pub a: V2,
    pub b: V2,
    pub id: Option<Id>,
}
/// A column (`{ guid, at, id, ... }`).
#[derive(Clone, Debug, PartialEq)]
pub struct ColRef {
    pub guid: String,
    pub at: V2,
    pub id: Option<Id>,
}
/// A door or window as the dimension context reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenRef {
    pub guid: String,
    pub wall_guid: String,
    pub offset: f64,
    pub width: f64,
    pub id: Option<Id>,
    /// `door` | `window`
    pub kind: String,
}
/// `{ grids, columns, openings }`: what the points of a level's dimensions can sit on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DimCtx {
    pub grids: Vec<GridRef>,
    pub columns: Vec<ColRef>,
    pub openings: Vec<OpenRef>,
}

/// The columns of the model (model-columns.js `readColumns` / `remakeColumn`): not in the bim crate yet, so the host brings them.
pub trait ColumnHost {
    /// `readColumns(w, storey)`
    fn read_columns(&mut self, w: &mut W<'_>, storey: Id) -> R<Vec<ColRef>>;
    /// `remakeColumn(w, { ...c, at })`: the column made again at `at`
    fn remake_column(&mut self, w: &mut W<'_>, c: &ColRef, at: V2) -> R<()>;
}
/// A model without columns.
pub struct NoColumns;
impl ColumnHost for NoColumns {
    fn read_columns(&mut self, _w: &mut W<'_>, _storey: Id) -> R<Vec<ColRef>> {
        Ok(Vec::new())
    }
    fn remake_column(&mut self, _w: &mut W<'_>, _c: &ColRef, _at: V2) -> R<()> {
        Ok(())
    }
}

/// `r.<k> !== undefined`
fn has(r: &J, k: &str) -> bool {
    r.get(k).is_some()
}
fn truthy(v: Option<&J>) -> bool {
    v.is_some_and(crate::draw::walls_hold::truthy)
}
/// `String(v)` of a reference member
pub fn js_str(v: Option<&J>) -> String {
    match v {
        None => "undefined".into(),
        Some(J::String(s)) => s.clone(),
        Some(J::Number(n)) => crate::js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        Some(J::Null) => "null".into(),
        Some(J::Bool(b)) => b.to_string(),
        Some(other) => other.to_string(),
    }
}
/// `refKind(r)`: 'grid' | 'column' | 'opening' | 'end' | 'wall'
pub fn ref_kind(r: &J) -> &'static str {
    if has(r, "grid") {
        "grid"
    } else if has(r, "column") {
        "column"
    } else if has(r, "opening") {
        "opening"
    } else if truthy(r.get("end")) {
        "end"
    } else {
        "wall"
    }
}
/// `plainPair(refs)`: two plain wall references: the dimension as it has always been.
pub fn plain_pair(refs: &J) -> bool {
    match refs {
        J::Array(a) => a.iter().all(|r| ref_kind(r) == "wall"),
        _ => false,
    }
}
/// `refKey(r)`
pub fn ref_key(r: &J) -> String {
    match ref_kind(r) {
        "grid" => format!("g:{}", js_str(r.get("grid"))),
        "column" => format!("c:{}", js_str(r.get("column"))),
        "opening" => format!("o:{}", js_str(r.get("opening"))),
        _ => format!("w:{}", js_str(r.get("wall"))),
    }
}
fn is_id(v: Option<&J>) -> bool {
    matches!(v, Some(J::String(s)) if !s.is_empty())
}
fn finite(v: Option<&J>) -> bool {
    matches!(v, Some(J::Number(n)) if n.as_f64().is_some_and(f64::is_finite))
}
/// `validRef(r, references)`: `references` answers `includes` (a list, or any wall face).
pub fn valid_ref(r: &J, includes: &dyn Fn(&str) -> bool) -> bool {
    match ref_kind(r) {
        "grid" => is_id(r.get("grid")) && matches!(r.get("near"), Some(J::Array(a)) if a.len() == 2 && a.iter().all(|x| finite(Some(x)))),
        "column" => is_id(r.get("column")),
        "opening" => is_id(r.get("opening")) && matches!(r.get("at").and_then(|v| v.as_str()), Some("a" | "c" | "b")),
        _ => {
            r.is_object()
                && is_id(r.get("wall"))
                && r.get("reference").and_then(|v| v.as_str()).is_some_and(includes)
                && finite(r.get("station"))
                && r.get("station").and_then(|v| v.as_f64()).is_some_and(|s| (0.0..=1.0).contains(&s))
        }
    }
}

/// `{ p, u }`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefLine {
    pub p: V2,
    pub u: V2,
}
fn unit(v: V2) -> Option<V2> {
    let l = m::hypot(v[0], v[1]);
    if l > 1e-9 { Some([v[0] / l, v[1] / l]) } else { None }
}
fn foot(p: V2, l: &RefLine) -> V2 {
    let k = (p[0] - l.p[0]) * l.u[0] + (p[1] - l.p[1]) * l.u[1];
    [l.p[0] + l.u[0] * k, l.p[1] + l.u[1] * k]
}
fn near_of(r: &J) -> V2 {
    let g = |i: usize| r.get("near").and_then(|a| a.get(i)).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
/// `gridRef(r, ctx)`
pub fn grid_ref<'a>(r: &J, ctx: &'a DimCtx) -> Option<&'a GridRef> {
    let tag = r.get("grid").and_then(|v| v.as_str())?;
    ctx.grids.iter().find(|g| g.tag == tag)
}
fn with_station(r: &J, station: f64) -> J {
    let mut o = r.clone();
    if let Some(m) = o.as_object_mut() {
        m.insert("station".into(), crate::js::jn(station));
    }
    o
}
fn wall_of<'a>(walls: &'a [ModelWall], guid: Option<&J>) -> Option<&'a ModelWall> {
    let g = guid.and_then(|v| v.as_str())?;
    walls.iter().find(|w| w.base.guid == g)
}
/// `refLine(r, walls, ctx)`: the line a wall or grid reference lies on (a curved wall has none).
pub fn ref_line(r: &J, walls: &[ModelWall], ctx: &DimCtx) -> Option<RefLine> {
    if ref_kind(r) == "grid" {
        let g = grid_ref(r, ctx)?;
        let u = unit(m::sub(g.b, g.a))?;
        return Some(RefLine { p: g.a, u });
    }
    let wall = wall_of(walls, r.get("wall"))?;
    if wall.bulge != 0.0 && !wall.bulge.is_nan() {
        return None;
    }
    let one = std::slice::from_ref(wall);
    let a = reference_point(&with_station(r, 0.0), one, None)?;
    let b = reference_point(&with_station(r, 1.0), one, None)?;
    let u = unit(m::sub(b, a))?;
    Some(RefLine { p: a, u })
}
/// `refPoint(r, walls, ctx)`: the point of a column, opening or wall-end reference (of a wall face: its station).
pub fn ref_point(r: &J, walls: &[ModelWall], ctx: &DimCtx) -> Option<V2> {
    match ref_kind(r) {
        "column" => {
            let g = r.get("column").and_then(|v| v.as_str())?;
            ctx.columns.iter().find(|c| c.guid == g).map(|c| c.at)
        }
        "opening" => {
            let g = r.get("opening").and_then(|v| v.as_str())?;
            let o = ctx.openings.iter().find(|x| x.guid == g)?;
            let wall = walls.iter().find(|w| w.base.guid == o.wall_guid)?;
            if wall.bulge != 0.0 && !wall.bulge.is_nan() {
                return None;
            }
            let k = match r.get("at").and_then(|v| v.as_str()) {
                Some("a") => 0.0,
                Some("c") => 0.5,
                Some("b") => 1.0,
                _ => f64::NAN,
            };
            let s = (o.offset + k * o.width) / m::hypot(wall.base.b[0] - wall.base.a[0], wall.base.b[1] - wall.base.a[1]);
            let rr =
                serde_json::json!({ "wall": wall.base.guid, "reference": "center", "station": crate::js::jn(m::max(0.0, m::min(1.0, s))) });
            reference_point(&rr, std::slice::from_ref(wall), None)
        }
        "grid" => ref_line(r, walls, ctx).map(|l| foot(near_of(r), &l)),
        _ => reference_point(r, walls, None),
    }
}
/// The two points of a pair and the direction it measures in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairGeom {
    pub p: [V2; 2],
    pub dir: V2,
}
/// `pairGeom(refs, walls, ctx)`: None when something is gone or curved.
pub fn pair_geom(refs: &[J], walls: &[ModelWall], ctx: &DimCtx) -> Option<PairGeom> {
    if refs.len() != 2 {
        return None;
    }
    let kinds: Vec<&str> = refs.iter().map(ref_kind).collect();
    let line: Vec<bool> = kinds.iter().map(|k| *k == "wall" || *k == "grid").collect();
    let lines: Vec<Option<RefLine>> = refs.iter().enumerate().map(|(i, r)| if line[i] { ref_line(r, walls, ctx) } else { None }).collect();
    if (0..2).any(|i| line[i] && lines[i].is_none()) {
        return None;
    }
    let p: [Option<V2>; 2];
    if line[0] && line[1] {
        let (l0, l1) = (lines[0]?, lines[1]?);
        if kinds[0] == "grid" && kinds[1] == "grid" {
            let p0 = foot(near_of(&refs[0]), &l0);
            p = [Some(p0), Some(foot(p0, &l1))];
        } else if kinds[0] == "grid" {
            let q = reference_point(&refs[1], walls, None);
            p = [q.map(|q| foot(q, &l0)), q];
        } else {
            let q = reference_point(&refs[0], walls, None);
            let second = if kinds[1] == "grid" { q.map(|q| foot(q, &l1)) } else { reference_point(&refs[1], walls, None) };
            p = [q, if q.is_some() { second } else { None }];
        }
    } else if line[0] || line[1] {
        let i = if line[0] { 0 } else { 1 };
        let q = ref_point(&refs[1 - i], walls, ctx);
        let mut pp: [Option<V2>; 2] = [None, None];
        if let Some(q) = q {
            pp[1 - i] = Some(q);
            pp[i] = Some(foot(q, &lines[i]?));
        }
        p = pp;
    } else {
        p = [ref_point(&refs[0], walls, ctx), ref_point(&refs[1], walls, ctx)];
    }
    let (p0, p1) = (p[0]?, p[1]?);
    let li: i32 = if kinds[0] == "grid" {
        0
    } else if kinds[1] == "grid" {
        1
    } else if line[0] {
        0
    } else if line[1] {
        1
    } else {
        -1
    };
    let dir = if li >= 0 {
        let u = lines[li as usize]?.u;
        Some([-u[1], u[0]])
    } else {
        let host = refs.iter().find(|r| ref_kind(r) == "opening").and_then(|o| {
            let og = o.get("opening").and_then(|v| v.as_str())?;
            let wg = &ctx.openings.iter().find(|x| x.guid == og)?.wall_guid;
            walls.iter().find(|w| &w.base.guid == wg)
        });
        unit(match host {
            Some(h) => m::sub(h.base.b, h.base.a),
            None => m::sub(p1, p0),
        })
    };
    Some(PairGeom { p: [p0, p1], dir: dir? })
}
