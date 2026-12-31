//! intersection-corridor.js (0.17.0, s-3311): what `installIntersections` adds to the Project — `lineRef` (an alignment, an offset
//! alignment or a curve return as one kind of thing), `curveReturn`, `placeOn`, `pointOn`, `crossingOn`, `refLine`,
//! `lineAsFeature`, `ixParts`, `ixDeps`, `syncRuled` — and `createRuledSync`. The outside of a figure (`outerLoop`) is in
//! [`crate::intersection_corridor`]; the curve itself in [`crate::curve_return`].
//!
//! The JS `project.on(f)` listeners are a queue here: the project keeps the kinds of change ([`Project::take_events`]) and
//! [`RuledSync::pump`] is the listener `createRuledSync().watch(project)` binds. The undo step needs no `joinStep`: a Rust step
//! holds the whole snapshot from before the edit, so what `syncRuled` changes afterwards is undone with it.

use crate::js::JsHypot;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::alignment::Alignment;
use crate::curve_return::{CurveReturn, Meet, build_curve_return, crossings, leg_of};
use crate::geo::P3;
use crate::i18n::{F, t17};
use crate::intersection_corridor::{Found, outer_loop};
use crate::js::{self, arr, jnum, string_of, to_fixed};
use crate::offset_alignment::{OffsetAlignment, build_offset_alignment};
use crate::profile::Profile;
use crate::project::{Project, js_stringify};

fn fin(v: Option<&Value>) -> Option<f64> {
    js::fin(v)
}
fn finite(v: f64) -> bool {
    v.is_finite()
}
/// `rec.id === id` for a record that may have no id.
fn has_id(rec: &Value, id: &str) -> bool {
    rec.get("id").and_then(Value::as_str) == Some(id)
}
/// `/^<prefix>\d/.test(id)`.
fn id_like(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).and_then(|r| r.chars().next()).is_some_and(|c| c.is_ascii_digit())
}
/// A place or id the JS reads with `typeof` checks: the string or nothing.
fn str_of(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}
/// `Math.min` / `Math.max` of two numbers, NaN-propagating as the JS.
fn jmin(a: f64, b: f64) -> f64 {
    js::min(a, b)
}
fn jmax(a: f64, b: f64) -> f64 {
    js::max(a, b)
}

/// What a [`LineRef`] stands on.
#[derive(Clone)]
pub enum RefKind {
    /// a bare alignment with no elevations (`crossingOn` on a parent's plan)
    Plain,
    /// an alignment and its design profile
    Align,
    /// a curve return
    Curve(Arc<CurveReturn>),
    /// an offset alignment (`oa`)
    Offset(Arc<OffsetAlignment>),
}

/// `lineRef(id, { full })`: an alignment, offset alignment or curve return as one kind of thing.
#[derive(Clone)]
pub struct LineRef {
    pub id: String,
    pub name: String,
    pub stroke: f64,
    pub ok: bool,
    pub errors: Vec<String>,
    /// the line as an alignment (`None` when it did not build)
    pub al: Option<Arc<Alignment>>,
    pub start: f64,
    pub end: f64,
    /// the alignment the stations run along (an offset alignment's parent)
    pub parent_al: Option<Arc<Alignment>>,
    pub kind: RefKind,
    /// the design profile (`None` = no elevations)
    pub profile: Option<Arc<Profile>>,
    /// a curve return's own PVI stations (empty for an automatic one)
    pub pvi_stas: Vec<f64>,
}
impl LineRef {
    /// `ref.z(sta)`.
    pub fn z(&self, s: f64) -> Option<f64> {
        match &self.kind {
            RefKind::Plain => None,
            RefKind::Align => self.profile.as_ref().filter(|p| p.ok()).and_then(|p| p.elevation_at(s)),
            RefKind::Curve(c) => c.z(s),
            RefKind::Offset(o) => o.elevation_at(s),
        }
    }
    /// `ref.toParent(sta)` (`None` = the JS's null: the offset alignment did not build).
    pub fn to_parent(&self, v: f64) -> Option<f64> {
        match &self.kind {
            RefKind::Offset(o) => o.parent_station_of(v),
            _ => Some(v),
        }
    }
    /// `ref.ofParent(psta)` (`None` = the JS's null).
    pub fn of_parent(&self, v: f64) -> Option<f64> {
        match &self.kind {
            RefKind::Offset(o) => o.station_of_parent(v),
            _ => Some(v),
        }
    }
    /// The offset alignment of an `oa` line.
    pub fn oa(&self) -> Option<&OffsetAlignment> {
        match &self.kind {
            RefKind::Offset(o) => Some(o),
            _ => None,
        }
    }
}

/// `crossings(legOf(a), legOf(b), ext)`.
fn crossings_of(a: &LineRef, b: &LineRef, ext: f64) -> Vec<Meet> {
    let (Some(aa), Some(ba)) = (a.al.as_deref(), b.al.as_deref()) else { return Vec::new() };
    let (za, zb) = (|s: f64| a.z(s), |s: f64| b.z(s));
    let (la, lb) = (leg_of(aa, &za, a.start, a.end, &a.name), leg_of(ba, &zb, b.start, b.end, &b.name));
    crossings(&la, &lb, ext)
}

/// What `refLine` gives.
#[derive(Clone, Debug)]
pub enum RefLine {
    /// the line cannot be made: the words say why
    Problem(String),
    /// `{ id, name, pts, eased }`
    Line { id: String, name: String, pts: Vec<P3>, eased: f64 },
}

/// The extra breaklines, edge and notes of one intersection corridor (`ixParts`).
#[derive(Clone, Debug, Default)]
pub struct IxParts {
    pub extra: Vec<Value>,
    pub lines: Vec<String>,
    pub edge: Option<String>,
    pub notes: Vec<String>,
    pub problems: Vec<String>,
}

fn pts_json(p: &[P3]) -> Value {
    Value::Array(p.iter().map(|q| json!({ "x": jnum(q.x), "y": jnum(q.y), "z": jnum(q.z) })).collect())
}
/// A feature's `pts` as points (a missing number is NaN, as the JS arithmetic reads it).
fn pts_of(v: Option<&Value>) -> Vec<P3> {
    arr(v).iter().map(|q| P3 { x: js::numf(q.get("x")), y: js::numf(q.get("y")), z: js::numf(q.get("z")) }).collect()
}
fn loop_area(r: &[P3]) -> f64 {
    let Some(r0) = r.first() else { return 0.0 };
    let mut s = 0.0;
    for (i, p) in r.iter().enumerate() {
        let q = &r[(i + 1) % r.len()];
        s += (p.x - r0.x) * (q.y - r0.y) - (q.x - r0.x) * (p.y - r0.y);
    }
    s.abs() / 2.0
}

impl Project {
    fn units_is_m(&self) -> bool {
        self.state.get("units").and_then(Value::as_str) == Some("m")
    }
    /// `offsetAlignment(rec)` (memoised on the record and what it takes of its parent).
    pub fn offset_alignment_built(&mut self, rec: &Value) -> Arc<OffsetAlignment> {
        let par = arr(self.state.get("alignments")).iter().find(|a| rec.get("parent").is_some_and(|p| a.get("id") == Some(p))).cloned();
        let deps = js_stringify(&json!([rec, par.as_ref().map(|p| json!([p.get("pis"), p.get("start"), p.get("pvis")]))]));
        self.memo(&format!("oa:{}", string_of(rec.get("id"))), deps, |p| {
            let al = par.as_ref().map(|a| p.alignment(a));
            let pr = par.as_ref().map(|a| p.design_profile(a));
            build_offset_alignment(rec, al.as_deref(), pr.as_deref())
        })
    }

    /// `p.lineRef(id, { full })`.
    pub fn line_ref(&mut self, id: &str, full: bool) -> Option<LineRef> {
        if id_like(id, "rt") {
            let rec = arr(self.state.get("curveReturns")).iter().find(|x| has_id(x, id)).cloned()?;
            let c = self.curve_return(&rec);
            let al = c.al.clone().map(Arc::new);
            return Some(LineRef {
                id: id.to_string(),
                name: string_of(rec.get("name")),
                stroke: js::number_or0(rec.get("stroke")),
                ok: c.ok,
                errors: c.errors.clone(),
                parent_al: al.clone(),
                al,
                start: c.start,
                end: c.end,
                profile: c.profile.clone().map(Arc::new),
                pvi_stas: if c.auto { Vec::new() } else { c.pvis.iter().map(|q| q.sta).collect() },
                kind: RefKind::Curve(c),
            });
        }
        if id_like(id, "oa") {
            let rec = arr(self.state.get("offsetAlignments")).iter().find(|x| has_id(x, id)).cloned()?;
            let par = arr(self.state.get("alignments")).iter().find(|a| rec.get("parent").is_some_and(|p| a.get("id") == Some(p))).cloned();
            let limited = ["from", "to", "start"].iter().any(|k| fin(rec.get(*k)).is_some());
            let oa = if full && limited {
                let mut open = rec.clone();
                if let Some(m) = open.as_object_mut() {
                    for k in ["from", "to", "start"] {
                        m.shift_remove(k);
                    }
                }
                let deps = js_stringify(&json!([open, par.as_ref().map(|p| json!([p.get("pis"), p.get("start"), p.get("pvis")]))]));
                self.memo(&format!("oafull:{id}"), deps, |p| {
                    let al = par.as_ref().map(|a| p.alignment(a));
                    let pr = par.as_ref().map(|a| p.design_profile(a));
                    build_offset_alignment(&open, al.as_deref(), pr.as_deref())
                })
            } else {
                self.offset_alignment_built(&rec)
            };
            let ok = oa.ok();
            return Some(LineRef {
                id: id.to_string(),
                name: string_of(rec.get("name")),
                stroke: js::number_or0(rec.get("stroke")),
                ok,
                errors: oa.errors.clone(),
                al: if ok { oa.to_alignment().map(Arc::new) } else { None },
                start: oa.start,
                end: oa.end,
                parent_al: par.as_ref().map(|_| Arc::new(oa.al.clone())),
                profile: if ok { oa.to_profile().map(Arc::new) } else { None },
                pvi_stas: Vec::new(),
                kind: RefKind::Offset(oa),
            });
        }
        let a = arr(self.state.get("alignments")).iter().find(|x| has_id(x, id)).cloned()?;
        let al = self.alignment(&a);
        let pr = self.design_profile(&a);
        Some(LineRef {
            id: id.to_string(),
            name: string_of(a.get("name")),
            stroke: 0.0,
            ok: al.ok(),
            errors: al.errors.clone(),
            start: al.start,
            end: al.end,
            parent_al: Some(al.clone()),
            al: Some(al),
            profile: pr.ok().then_some(pr),
            pvi_stas: Vec::new(),
            kind: RefKind::Align,
        })
    }

    /// The inputs every line reference depends on (the memo key's part).
    fn ix_inputs(&self) -> String {
        let als: Vec<Value> = arr(self.state.get("alignments"))
            .iter()
            .map(|a| json!([a.get("id"), a.get("name"), a.get("pis"), a.get("start"), a.get("pvis")]))
            .collect();
        js_stringify(&json!([als, self.state.get("offsetAlignments").cloned().unwrap_or(json!([])), self.state.get("units")]))
    }
    /// `p.curveReturn(rec)`: the curve between its two lines (memoised).
    pub fn curve_return(&mut self, rec: &Value) -> Arc<CurveReturn> {
        let deps = format!("{}{}", js_stringify(rec), self.ix_inputs());
        self.memo(&format!("rt:{}", string_of(rec.get("id"))), deps, |p| {
            let refs: Vec<Option<LineRef>> =
                ["a", "b"].iter().map(|k| str_of(rec.get(*k)).and_then(|id| p.line_ref(id, true)).filter(|r| r.ok)).collect();
            let legs: Vec<Option<(&LineRef, &Alignment)>> =
                refs.iter().map(|r| r.as_ref().and_then(|r| r.al.as_deref().map(|a| (r, a)))).collect();
            match legs.as_slice() {
                [Some((ra, aa)), Some((rb, ab))] => {
                    let (za, zb) = (|s: f64| ra.z(s), |s: f64| rb.z(s));
                    let (la, lb) = (leg_of(aa, &za, ra.start, ra.end, &ra.name), leg_of(ab, &zb, rb.start, rb.end, &rb.name));
                    build_curve_return(rec, Some(&la), Some(&lb))
                }
                [Some((ra, aa)), None] => {
                    let za = |s: f64| ra.z(s);
                    let la = leg_of(aa, &za, ra.start, ra.end, &ra.name);
                    build_curve_return(rec, Some(&la), None)
                }
                _ => build_curve_return(rec, None, None),
            }
        })
    }
    /// `p.curveReturns()`: `(rec, built)` for each curve return of the project.
    pub fn curve_returns(&mut self) -> Vec<(Value, Arc<CurveReturn>)> {
        let recs = arr(self.state.get("curveReturns")).to_vec();
        recs.into_iter()
            .map(|r| {
                let c = self.curve_return(&r);
                (r, c)
            })
            .collect()
    }
    /// `p.ixDeps()`.
    pub fn ix_deps(&self) -> String {
        format!("|ix{}{}", self.ix_inputs(), js_stringify(self.state.get("curveReturns").unwrap_or(&json!([]))))
    }

    /// `p.crossingOn(ref, otherId, near)`: where two lines cross: the station on `ref`, the crossing nearest `near`; `None` when they do not.
    pub fn crossing_on(&mut self, r: &LineRef, other: Option<&str>, near: Option<&Value>) -> Option<Meet> {
        let o = self.line_ref(other?, true)?;
        if !r.ok || !o.ok {
            return None;
        }
        let mut x = crossings_of(r, &o, 0.0);
        if x.is_empty() {
            x = crossings_of(r, &o, 60.0); // a side road that stops a little short
        }
        let first = *x.first()?;
        let Some(n) = near.filter(|n| js::truthy(Some(n))) else { return Some(first) };
        let (nx, ny) = (js::numf(n.get("x")), js::numf(n.get("y")));
        x.into_iter().reduce(|m, q| if (q.x - nx).hypot2(q.y - ny) < (m.x - nx).hypot2(m.y - ny) { q } else { m })
    }
    /// `p.placeOn(ref, place)`: the station on a line of a named place (`start`, `end`, `{ sta }`, `{ opp }`, `{ d, x }`, `{ x }`).
    pub fn place_on(&mut self, r: Option<&LineRef>, place: &Value) -> Option<f64> {
        let r = r.filter(|r| r.ok)?;
        let clamp = |v: f64| jmin(r.end, jmax(r.start, v));
        if place.as_str() == Some("start") {
            return Some(r.start);
        }
        if place.as_str() == Some("end") {
            return Some(r.end);
        }
        if !js::truthy(Some(place)) {
            return None;
        }
        if let Some(s) = fin(place.get("sta")) {
            return Some(clamp(s));
        }
        let parent = r.parent_al.clone()?;
        if let Some(opp) = place.get("opp").filter(|o| js::truthy(Some(o))) {
            let mut v: Vec<f64> = Vec::new();
            for pair in arr(Some(opp)) {
                let (id, e) = (str_of(pair.get(0)), str_of(pair.get(1)));
                let c = id.and_then(|id| self.line_ref(id, false)).filter(|c| c.ok)?;
                let ca = c.al.as_ref()?;
                let q = ca.point_at(if e == Some("start") { c.start } else { c.end })?;
                if let Some(k) = parent.station_offset(q.x, q.y) {
                    v.push(k.sta);
                }
            }
            if v.is_empty() {
                return None;
            }
            let pick = if place.get("pick").and_then(Value::as_str) == Some("max") {
                v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            } else {
                v.iter().copied().fold(f64::INFINITY, f64::min)
            };
            let d = fin(place.get("d")).unwrap_or(0.0);
            return Some(clamp(r.of_parent(pick + d).unwrap_or(0.0)));
        }
        if let Some(d) = fin(place.get("d")) {
            let pa = LineRef {
                id: String::new(),
                name: String::new(),
                stroke: 0.0,
                ok: true,
                errors: Vec::new(),
                al: Some(parent.clone()),
                start: parent.start,
                end: parent.end,
                parent_al: Some(parent.clone()),
                kind: RefKind::Plain,
                profile: None,
                pvi_stas: Vec::new(),
            };
            let k = self.crossing_on(&pa, str_of(place.get("x")), place.get("near"))?;
            return Some(clamp(r.of_parent(k.s + d).unwrap_or(0.0)));
        }
        let k = self.crossing_on(r, str_of(place.get("x")), place.get("near"))?;
        Some(clamp(k.s))
    }
    /// `p.pointOn(id, place)`: `{ x, y, z, sta }` of a place on a line (`z` is `None` without elevations).
    pub fn point_on(&mut self, id: &str, place: &Value) -> Option<(f64, f64, Option<f64>, f64)> {
        let rel = place.is_object() && fin(place.get("sta")).is_none();
        let r = self.line_ref(id, rel);
        let s = self.place_on(r.as_ref(), place)?;
        let r = r?;
        let q = r.al.as_ref()?.point_at(s)?;
        let z = r.z(s).filter(|z| finite(*z));
        Some((q.x, q.y, z, s))
    }

    /// `p.refLine(id, { from, to, meet, flat })`: the line as 3D points, `None` where its limits meet (nothing there).
    pub fn ref_line(&mut self, id: &str, from: Option<&Value>, to: Option<&Value>, meet: Option<&str>, flat: bool) -> Option<RefLine> {
        let from = from.filter(|v| js::truthy(Some(v)));
        let to = to.filter(|v| js::truthy(Some(v)));
        let meet = meet.filter(|m| !m.is_empty());
        let Some(r) = self.line_ref(id, from.is_some() || to.is_some()) else {
            return Some(RefLine::Problem(t17("ix.err.gone", &[("id", F::from(id))])));
        };
        if !r.ok {
            return Some(RefLine::Problem(format!("{}: {}", r.name, r.errors.first().cloned().unwrap_or_else(|| "undefined".into()))));
        }
        let rel_al = r.al.clone()?;
        let a0 = match from {
            Some(f) => self.place_on(Some(&r), f),
            None => Some(r.start),
        };
        let b0 = match to {
            Some(f) => self.place_on(Some(&r), f),
            None => Some(r.end),
        };
        let (Some(mut a), Some(mut b)) = (a0, b0) else {
            return Some(RefLine::Problem(t17("ix.err.limit", &[("name", F::from(r.name.as_str()))])));
        };
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        if b - a < 1e-6 {
            return None;
        }
        let step = if r.stroke != 0.0 && !r.stroke.is_nan() {
            r.stroke
        } else if self.units_is_m() {
            3.0
        } else {
            10.0
        };
        let mut st: Vec<f64> = vec![a, b];
        let span = |st: &mut Vec<f64>, s0: f64, s1: f64, d: f64| {
            let (lo, hi) = (jmax(a, s0), jmin(b, s1));
            if !(hi - lo > 1e-9) {
                return;
            }
            st.push(lo);
            st.push(hi);
            let n = jmin(4000.0, ((hi - lo) / d - 1e-9).ceil());
            let mut k = 1.0;
            while k < n {
                st.push(lo + ((hi - lo) * k) / n);
                k += 1.0;
            }
        };
        let stroked = r.stroke != 0.0 && !r.stroke.is_nan();
        for e in &rel_al.elements {
            let d = match e.r() {
                Some(rr) if e.is_arc() && !stroked => jmin(step, 2.0 * rr * jmax(0.0, 1.0 - 0.01 / rr).acos()),
                _ => step,
            };
            span(&mut st, e.sta(), e.sta() + e.len(), d);
        }
        if id.starts_with("rt") || id.starts_with('a') || r.oa().is_none() {
            if let Some(p) = &r.profile {
                for c in &p.curves {
                    span(&mut st, c.bvc, c.evc, step / 2.0);
                }
            }
        }
        // elevations of the line's own (grading): the surface takes every one of them
        let mut own: Vec<f64> = Vec::new();
        if let Some(oa) = r.oa() {
            own.extend(oa.zs_stations().into_iter().map(|q| r.of_parent(q).unwrap_or(0.0)));
        }
        own.extend(r.pvi_stas.iter().copied());
        for v in own {
            if v > a && v < b {
                st.push(v);
            }
        }
        let (mut ease, mut sx): (f64, Option<f64>) = (0.0, None);
        if let Some(m) = meet.filter(|_| !flat) {
            if let Some(k) = self.crossing_on(&r, Some(m), None) {
                let o = self.line_ref(m, true);
                if let Some(o) = o {
                    let z0 = r.z(jmin(r.end, jmax(r.start, k.s)));
                    let z1 = o.z(jmin(o.end, jmax(o.start, k.t)));
                    if let (Some(z0), Some(z1)) = (z0.filter(|z| finite(*z)), z1.filter(|z| finite(*z))) {
                        let s = jmin(b, jmax(a, k.s));
                        sx = Some(s);
                        ease = z1 - z0;
                        st.push(s);
                    }
                }
            }
        }
        js::sort_by(&mut st, |x, y| x - y);
        let s_list: Vec<f64> = st.iter().enumerate().filter(|(i, v)| *i == 0 || **v - st[i - 1] > 1e-7).map(|(_, v)| *v).collect();
        let mut pts: Vec<P3> = Vec::new();
        for s in s_list {
            let q = rel_al.point_at(s)?;
            let z = if flat { Some(0.0) } else { r.z(s) };
            let Some(z) = z.filter(|z| finite(*z)) else {
                return Some(RefLine::Problem(t17("ix.err.noz", &[("name", F::from(r.name.as_str()))])));
            };
            let w = match sx {
                None => 0.0,
                Some(sx) if s <= sx => {
                    if sx - a < 1e-6 {
                        1.0
                    } else {
                        (s - a) / (sx - a)
                    }
                }
                Some(sx) => {
                    if b - sx < 1e-6 {
                        1.0
                    } else {
                        (b - s) / (b - sx)
                    }
                }
            };
            pts.push(P3 { x: q.x, y: q.y, z: z + ease * w });
        }
        Some(RefLine::Line { id: id.to_string(), name: r.name.clone(), pts, eased: ease })
    }
    /// `p.lineAsFeature(id)`: the whole line as an open feature line `{ id, name, pts, closed, use, stroke }`.
    pub fn line_as_feature(&mut self, id: &str) -> Option<Value> {
        match self.ref_line(id, None, None, None, false)? {
            RefLine::Line { id, name, pts, .. } => {
                Some(json!({ "id": id, "name": name, "pts": pts_json(&pts), "closed": false, "use": "off", "stroke": 0 }))
            }
            RefLine::Problem(_) => None,
        }
    }

    /// `p.ixParts(g)`: the breaklines, edge and notes of one intersection corridor, as extra feature lines for the terrain.
    pub fn ix_parts(&mut self, g: &Value) -> IxParts {
        let mut out = IxParts::default();
        let features = arr(self.state.get("features")).to_vec();
        let holes: Vec<String> = arr(g.get("holes")).iter().filter_map(|h| h.as_str().map(str::to_string)).collect();
        let mut n: u64 = 910_000_000;
        let mut figure: Vec<Vec<P3>> = Vec::new();
        let mut members: Vec<Value> = arr(g.get("members")).to_vec();
        members.sort_by_key(|m| u8::from(!js::truthy(m.get("meet")))); // an eased line goes in first, so the line it meets governs
        let flat = g.get("plan") == Some(&Value::Bool(true));
        let units_m = self.units_is_m();
        let u = if units_m { "m" } else { "ft" };
        fn add(out: &mut IxParts, n: &mut u64, name: &str, pts: &[P3], closed: bool) -> String {
            let id = format!("f{n}");
            *n += 1;
            out.extra.push(json!({ "id": id, "name": name, "pts": pts_json(pts), "closed": closed, "use": "off", "stroke": 0 }));
            id
        }
        for m in &members {
            if js::truthy(m.get("plan")) {
                continue; // listed with it, not part of its surface
            }
            let kind = m.get("kind").and_then(Value::as_str);
            let mid = str_of(m.get("id")).unwrap_or("");
            if kind == Some("offset") || kind == Some("curve") {
                let Some(l) = self.ref_line(mid, m.get("from"), m.get("to"), str_of(m.get("meet")), flat) else { continue };
                match l {
                    RefLine::Problem(p) => out.problems.push(p),
                    RefLine::Line { name, pts, eased, .. } => {
                        if eased.abs() > 0.005 {
                            out.notes.push(t17(
                                "ix.note.eased",
                                &[("name", F::from(name.as_str())), ("d", F::from(to_fixed(eased.abs(), 2))), ("u", F::from(u))],
                            ));
                        }
                        let id = add(&mut out, &mut n, &name, &pts, false);
                        out.lines.push(id);
                        figure.push(pts);
                    }
                }
            } else if kind == Some("line") && !holes.iter().any(|h| h == mid) {
                let Some(f) = features.iter().find(|f| has_id(f, mid)) else { continue };
                if js::truthy(f.get("construction")) {
                    let mut c = f.clone();
                    if let Some(o) = c.as_object_mut() {
                        o.insert("construction".into(), Value::Bool(false));
                    }
                    out.extra.push(c); // same id: read in place of the stored one
                }
                out.lines.push(string_of(f.get("id")));
                let mut pts = pts_of(f.get("pts"));
                if js::truthy(f.get("closed")) {
                    if let Some(p0) = pts.first().copied() {
                        pts.push(p0);
                    }
                }
                figure.push(pts);
            }
        }
        if js::truthy(g.get("plan")) {
            out.problems.push(t17("ix.note.plan", &[]));
        }
        if !js::truthy(g.get("boundary")) && !figure.is_empty() {
            let join = if units_m { 1.0 } else { 3.0 };
            let mut found = Found::default();
            let mut r = outer_loop(&figure, 0.005, 0.0, None);
            let j = outer_loop(&figure, 0.005, join, Some(&mut found));
            if let Some(j) = j
                && !found.gaps.is_empty()
                && loop_area(&j) > r.as_deref().map_or(0.0, loop_area) * 1.001
            {
                let worst = found.gaps.iter().map(|q| q.2).fold(f64::NEG_INFINITY, f64::max);
                out.notes.push(t17(
                    "ix.note.joined",
                    &[("n", F::from(found.gaps.len())), ("d", F::from(to_fixed(worst, 2))), ("u", F::from(u))],
                ));
                r = Some(j);
            }
            let name = string_of(g.get("name"));
            match r.as_deref().filter(|r| r.len() >= 3) {
                Some(rr) => out.edge = Some(add(&mut out, &mut n, &name, rr, true)),
                None => {
                    if out.problems.is_empty() || flat_or_plan(g) {
                        out.notes.push(t17("ix.note.open", &[]));
                    }
                }
            }
            if r.is_none() {
                // say where: the two loose ends nearest each other
                let l: Vec<&(f64, f64)> = found.loose.iter().take(400).collect();
                let mut best: Option<(f64, f64, f64)> = None;
                for i in 0..l.len() {
                    for k in (i + 1)..l.len() {
                        let d = (l[i].0 - l[k].0).hypot2(l[i].1 - l[k].1);
                        if best.is_none_or(|b| d < b.0) {
                            best = Some((d, (l[i].0 + l[k].0) / 2.0, (l[i].1 + l[k].1) / 2.0));
                        }
                    }
                }
                if let Some((d, x, y)) = best {
                    out.notes.push(t17(
                        "ix.note.gapat",
                        &[
                            ("d", F::from(to_fixed(d, 2))),
                            ("u", F::from(u)),
                            ("x", F::from(to_fixed(x, 1))),
                            ("y", F::from(to_fixed(y, 1))),
                        ],
                    ));
                }
            }
        }
        out
    }

    /// `p.syncRuled()`: write ruled ends, ruled limits and tied tables again from the lines they are ruled to. Returns the ids that changed.
    pub fn sync_ruled(&mut self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let off = |x: Option<f64>, y: f64| x.is_none_or(|x| (x - y).abs() > 1e-7);
        let n_oa = arr(self.state.get("offsetAlignments")).len();
        for i in 0..n_oa {
            let Some(rec) = arr(self.state.get("offsetAlignments")).get(i).cloned() else { continue };
            let rid = string_of(rec.get("id"));
            if js::truthy(rec.get("tie")) {
                let tie = rec.get("tie").cloned().unwrap_or(Value::Null);
                let par = str_of(rec.get("parent")).and_then(|p| self.line_ref(p, false));
                let k = match &par {
                    Some(p) => self.crossing_on(p, str_of(tie.get("x")), tie.get("near")),
                    None => None,
                };
                let d = k.map_or(0.0, |k| k.s - js::numf(tie.get("sta")));
                if d.abs() > 1e-7
                    && let Some(k) = k
                    && let Some(r) = self.state.get_mut("offsetAlignments").and_then(Value::as_array_mut).and_then(|l| l.get_mut(i))
                {
                    if let Some(hz) = r.get("hz").and_then(Value::as_array).cloned() {
                        let moved: Vec<Value> = hz
                            .into_iter()
                            .map(|mut q| {
                                let s = js::numf(q.get("sta")) + d;
                                if let Some(o) = q.as_object_mut() {
                                    o.insert("sta".into(), jnum(s));
                                }
                                q
                            })
                            .collect();
                        r["hz"] = Value::Array(moved);
                    }
                    let mut t2 = tie.as_object().cloned().unwrap_or_default();
                    t2.insert("sta".into(), jnum(k.s));
                    t2.insert("near".into(), json!({ "x": jnum(k.x), "y": jnum(k.y) }));
                    r["tie"] = Value::Object(t2);
                    out.push(rid.clone());
                }
            }
            let Some(rec) = arr(self.state.get("offsetAlignments")).get(i).cloned() else { continue };
            let Some(lim) = rec.get("lim").filter(|l| js::truthy(Some(l))).cloned() else { continue };
            let Some(r) = self.line_ref(&rid, true).filter(|r| r.ok) else { continue };
            let mut a = lim.get("from").filter(|v| js::truthy(Some(v))).and_then(|p| self.place_on(Some(&r), p));
            let mut b = lim.get("to").filter(|v| js::truthy(Some(v))).and_then(|p| self.place_on(Some(&r), p));
            a = a.map(|v| r.to_parent(v).unwrap_or(0.0));
            b = b.map(|v| r.to_parent(v).unwrap_or(0.0));
            if let (Some(x), Some(y)) = (a, b) {
                let (x, mut y) = if x > y { (y, x) } else { (x, y) };
                if y - x < 1e-6 {
                    y = x + 0.01; // nothing of it is used: a stub, not the whole line
                }
                a = Some(x);
                b = Some(y);
            }
            let (rf, rt) = (fin(rec.get("from")), fin(rec.get("to")));
            if a.is_some_and(|a| off(rf, a)) || b.is_some_and(|b| off(rt, b)) {
                if let Some(rr) = self
                    .state
                    .get_mut("offsetAlignments")
                    .and_then(Value::as_array_mut)
                    .and_then(|l| l.get_mut(i))
                    .and_then(Value::as_object_mut)
                {
                    if let Some(a) = a {
                        rr.insert("from".into(), jnum(a));
                    }
                    if let Some(b) = b {
                        rr.insert("to".into(), jnum(b));
                    }
                }
                if !out.contains(&rid) {
                    out.push(rid);
                }
            }
        }
        let n_f = arr(self.state.get("features")).len();
        for i in 0..n_f {
            let Some(f) = arr(self.state.get("features")).get(i).cloned() else { continue };
            let Some(ruled) = f.get("ruled").filter(|r| js::truthy(Some(r))).cloned() else { continue };
            let mut pts: Vec<Value> = arr(f.get("pts")).to_vec();
            let mut hit = false;
            for (k, at) in [("a", 0usize), ("b", pts.len().saturating_sub(1))] {
                let Some(rk) = ruled.get(k).filter(|r| js::truthy(Some(r))) else { continue };
                let Some(id) = str_of(rk.get("on")) else { continue };
                let Some(at_place) = rk.get("at") else { continue };
                let Some((qx, qy, qz, _)) = self.point_on(id, at_place) else { continue };
                let Some(was) = pts.get(at).cloned() else { continue };
                let z = qz.or_else(|| fin(was.get("z")));
                let wz = fin(was.get("z"));
                let differs = off(fin(was.get("x")), qx)
                    || off(fin(was.get("y")), qy)
                    || wz.is_none()
                    || z.is_some_and(|z| (wz.unwrap_or(f64::NAN) - z).abs() > 1e-7);
                if differs {
                    hit = true;
                    if let Some(o) = pts[at].as_object_mut() {
                        o.insert("x".into(), jnum(qx));
                        o.insert("y".into(), jnum(qy));
                        if let Some(z) = z {
                            o.insert("z".into(), jnum(z));
                        }
                    }
                }
            }
            if hit {
                let mut nf: Map<String, Value> = f.as_object().cloned().unwrap_or_default();
                nf.insert("pts".into(), Value::Array(pts));
                if let Some(slot) = self.state.get_mut("features").and_then(Value::as_array_mut).and_then(|l| l.get_mut(i)) {
                    *slot = Value::Object(nf);
                }
                out.push(string_of(f.get("id")));
            }
        }
        out
    }
}

fn flat_or_plan(g: &Value) -> bool {
    js::truthy(g.get("plan"))
}

/// `createRuledSync()`: keeps ruled ends and ruled limits up to date inside the undo step that moved their lines. The host calls
/// [`RuledSync::pump`] after changes (the JS binds `project.on`).
#[derive(Debug, Default)]
pub struct RuledSync {
    busy: bool,
}
impl RuledSync {
    pub fn new() -> RuledSync {
        RuledSync { busy: false }
    }
    /// Handle the changes queued on the project since the last call; `after` is called with each kind once the lines are right
    /// (`api.civil.onChange`). Returns the ids `syncRuled` changed.
    pub fn pump(&mut self, project: &mut Project, mut after: Option<&mut dyn FnMut(&str)>) -> Vec<String> {
        let mut changed_all: Vec<String> = Vec::new();
        for kind in project.take_events() {
            if !self.busy {
                let still = kind == "undo" || kind == "redo" || kind == "display";
                let s = &project.state;
                let has = arr(s.get("features")).iter().any(|f| js::truthy(f.get("ruled")))
                    || arr(s.get("offsetAlignments")).iter().any(|o| js::truthy(o.get("lim")) || js::truthy(o.get("tie")));
                if !still && has {
                    self.busy = true;
                    let changed = project.sync_ruled();
                    if !changed.is_empty() {
                        project.touch_kind("links");
                        project.drop_last_event("links"); // this listener does not hear its own change
                        changed_all.extend(changed);
                    }
                    self.busy = false;
                }
            }
            if let Some(f) = after.as_mut() {
                f(&kind);
            }
        }
        changed_all
    }
}
