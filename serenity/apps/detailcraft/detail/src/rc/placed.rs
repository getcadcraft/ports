//! rc/placed.js — details placed on concrete members (MW.1506): a dapped (notched) end on a beam, a corbel on a column face. Pure
//! geometry. Nothing here is stored: the records carry `host`, the solids and bars are made from them each time.
//!
//!   dap record host:    { el: beam id, end: 'start' | 'end' }
//!   corbel record host: { el: column id, face: 0..3 (+x, +y, -x, -y of the column), z: height of the bearing surface }
//!   `hosted(rec, el, kind)`            -> the record with the sizes the member owns put in (kind "dap" | "corbel")
//!   `placed_body(el, placed, f)`       -> { profile?, solids: [...], issues } | None
//!   `placed_bars(el, placed, c, ctx, f)` adds the detail's bar groups to the member's collector
//!   `seat_of(beam, f, dap, column, g, corbel)`
//! placed = { daps: [{ end, rec }], corbels: [{ face, z, rec }] }, records already passed through `hosted`. Members and frames are the
//! JS objects as `serde_json::Value` (elements.rs: `beam_frame`, `column_frame`).

use super::bars::{bend, closed_tie, cut_length, hook_tail, out_dims};
use super::v3::{V3, add, dot, mul, sub};
use crate::js::{round, to_number};
use crate::rebar::Bar;
use serde_json::{Map, Value, json};

/// The bearing pad drawn as a thin plate (mm).
pub const PAD_T: f64 = 10.0;
/// Levels within this are one seat (mm).
pub const SEAT_Z: f64 = 5.0;

fn num(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, to_number)
}
fn fnum(v: &Value, k: &str) -> f64 {
    num(v.get(k))
}
fn p3(v: Option<&Value>) -> V3 {
    let g = |i: usize| v.and_then(|a| a.get(i)).map_or(f64::NAN, to_number);
    [g(0), g(1), g(2)]
}
fn truthy(v: Option<&Value>) -> bool {
    crate::js::truthy(v)
}
/// `Math.min(Math.max(v, lo), hi)`.
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    crate::js::min(crate::js::max(v, lo), hi)
}
fn j3(p: V3) -> Value {
    json!(p)
}

/// Where a member's builder puts the bars it makes: `add(role, bar, shape, pts, rc)` (a `Collector` groups them).
pub trait Sink {
    fn add(&mut self, role: &str, bar: &Bar, shape: &str, pts: &[V3], rc: f64);
}
impl Sink for Collector {
    fn add(&mut self, role: &str, bar: &Bar, shape: &str, pts: &[V3], rc: f64) {
        Collector::add(self, role, bar, shape, pts, rc, None);
    }
}
/// The groups of bars a member's builder collects: one group per role, bar, shape, outside dimensions and length (the 0.17 `collector`).
#[derive(Default)]
pub struct Collector {
    keys: Vec<String>,
    pub list: Vec<Value>,
}
impl Collector {
    pub fn new() -> Collector {
        Collector::default()
    }
    /// `add(role, barName, shape, pts, rc, meta)`.
    pub fn add(&mut self, role: &str, bar: &Bar, shape: &str, pts: &[V3], rc: f64, meta: Option<(&str, Value)>) {
        let dims = out_dims(shape, pts, bar, rc);
        let length = cut_length(shape, pts, bar, rc);
        let mut parts: Vec<String> = vec![role.to_string(), bar.name.clone(), shape.to_string()];
        for v in dims.as_object().into_iter().flat_map(Map::values) {
            parts.push(crate::js::num_to_string(round(num(Some(v)))));
        }
        parts.push(crate::js::num_to_string(round(length)));
        let key = parts.join("|");
        if let Some(i) = self.keys.iter().position(|k| *k == key) {
            if let Some(g) = self.list.get_mut(i).and_then(Value::as_object_mut) {
                if let Some(p) = g.get_mut("polys").and_then(Value::as_array_mut) {
                    p.push(json!(pts));
                }
                let c = g.get("count").and_then(Value::as_f64).unwrap_or(0.0) + 1.0;
                g.insert("count".into(), json!(c));
            }
            return;
        }
        let mut m = Map::new();
        m.insert("role".into(), json!(role));
        m.insert("bar".into(), json!(bar.name));
        m.insert("shape".into(), json!(shape));
        m.insert("dims".into(), dims);
        m.insert("length".into(), json!(length));
        m.insert("rc".into(), json!(rc));
        m.insert("polys".into(), json!([pts]));
        m.insert("count".into(), json!(1));
        if let Some((k, v)) = meta {
            m.insert(k.to_string(), v);
        }
        self.keys.push(key);
        self.list.push(Value::Object(m));
    }
}

/// `faceWidth(col, face)`.
pub fn face_width(col: &Value, face: f64) -> f64 {
    if face % 2.0 != 0.0 { fnum(col, "w") } else { fnum(col, "d") }
}
/// `faceDepth(col, face)`.
pub fn face_depth(col: &Value, face: f64) -> f64 {
    if face % 2.0 != 0.0 { fnum(col, "d") } else { fnum(col, "w") }
}
/// The frame of a column face: n out of the face, s across it, o = the column's axis at z = 0 of the model. g = `column_frame(col)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceFrame {
    pub n: V3,
    pub s: V3,
    pub o: V3,
    pub half: f64,
    pub width: f64,
}
/// `faceFrame(col, face, G)`.
pub fn face_frame(col: &Value, face: f64, g: &Value) -> FaceFrame {
    let ex = p3(g.get("ex"));
    let ey = p3(g.get("ey"));
    let n = match face {
        f if f == 0.0 => ex,
        f if f == 1.0 => ey,
        f if f == 2.0 => mul(ex, -1.0),
        f if f == 3.0 => mul(ey, -1.0),
        _ => ex,
    };
    FaceFrame {
        n,
        s: [-n[1], n[0], 0.0],
        o: [fnum(col, "x"), fnum(col, "y"), 0.0],
        half: face_depth(col, face) / 2.0,
        width: face_width(col, face),
    }
}
/// `hosted(rec, el, kind)`: the record with the sizes the member owns put in.
pub fn hosted(rec: &Value, el: &Value, kind: &str) -> Value {
    if !truthy(Some(rec)) || !truthy(Some(el)) {
        return rec.clone();
    }
    let mut m = rec.as_object().cloned().unwrap_or_default();
    if kind == "dap" {
        for (k, v) in [("bw", el.get("w")), ("h", el.get("h")), ("cover", el.get("cover"))] {
            match v {
                Some(v) if !v.is_null() => m.insert(k.into(), v.clone()),
                _ => m.remove(k),
            };
        }
    } else {
        let face = rec.get("host").and_then(|h| h.get("face")).filter(|f| truthy(Some(f))).map_or(0.0, to_number);
        let fw = face_width(el, face);
        let own = truthy(rec.get("bwOwn")) && fnum(rec, "bw") < fw;
        m.insert("bw".into(), if own { rec.get("bw").cloned().unwrap_or(Value::Null) } else { json!(fw) });
    }
    Value::Object(m)
}

/// The dap's sizes as they can be drawn on this beam, and what does not fit. l = the beam's length.
pub struct DapFit {
    pub dn: f64,
    pub ln: f64,
    pub issues: Vec<Value>,
}
/// `dapFit(el, rec, L, both)`.
pub fn dap_fit(el: &Value, rec: &Value, l: f64, both: bool) -> DapFit {
    let mut issues = Vec::new();
    let (h, rdn, rln) = (fnum(el, "h"), fnum(rec, "dn"), fnum(rec, "ln"));
    let dn = clamp(rdn, 25.0, h - 25.0);
    if rdn >= h - 1e-6 {
        issues.push(json!({ "code": "dap-deep", "vars": { "dn": round(rdn), "h": round(h) } }));
    }
    let most = l / (if both { 2.0 } else { 1.0 }) - 50.0;
    let ln = clamp(rln, 25.0, most);
    if rln > most + 1e-6 {
        issues.push(json!({ "code": "dap-long", "vars": { "ln": round(rln), "span": round(l) } }));
    }
    DapFit { dn, ln, issues }
}
/// Where a corbel's solid stands; issues when it leaves the column's height.
pub struct CorbelFit {
    pub zt: f64,
    pub h1: f64,
    pub issues: Vec<Value>,
}
/// `corbelFit(el, rec, z)`.
pub fn corbel_fit(el: &Value, rec: &Value, z: f64) -> CorbelFit {
    let zt = z - PAD_T;
    let mut issues = Vec::new();
    let (z0, z1, h) = (fnum(el, "z0"), fnum(el, "z1"), fnum(rec, "h"));
    if zt - h < z0 - 0.5 || z > z1 + 0.5 {
        issues.push(json!({ "code": "corbel-range", "vars": { "z": round(z), "zfrom": round(z0), "zto": round(z1) } }));
    }
    CorbelFit { zt, h1: crate::js::min(fnum(rec, "h1"), h), issues }
}

fn list<'a>(placed: &'a Value, k: &str) -> &'a [Value] {
    placed.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn pairs(pts: &[[f64; 2]]) -> Value {
    json!(pts)
}
/// `placedBody(el, placed, F)`: `{ profile?, solids, issues }`, None = nothing placed on this member.
pub fn placed_body(el: &Value, placed: &Value, f: &Value) -> Option<Value> {
    let kind = el.get("kind").and_then(Value::as_str);
    let mut issues: Vec<Value> = Vec::new();
    let mut solids: Vec<Value> = Vec::new();
    if kind == Some("beam") && !list(placed, "daps").is_empty() {
        let (ex, ey, ez, l) = (p3(f.get("ex")), p3(f.get("ey")), p3(f.get("ez")), fnum(f, "L"));
        let daps = list(placed, "daps");
        let both = daps.len() > 1;
        struct Fit {
            dn: f64,
            ln: f64,
            id: Value,
        }
        let (mut start, mut end): (Option<Fit>, Option<Fit>) = (None, None);
        for d in daps {
            let rec = d.get("rec").unwrap_or(&Value::Null);
            let ft = dap_fit(el, rec, l, both);
            issues.extend(ft.issues);
            let fit = Fit { dn: ft.dn, ln: ft.ln, id: rec.get("id").cloned().unwrap_or(Value::Null) };
            match d.get("end").and_then(Value::as_str) {
                Some("start") => start = Some(fit),
                Some("end") => end = Some(fit),
                _ => {}
            }
        }
        let h = fnum(el, "h");
        // the side profile, x along the beam from its start, y up from the top line (top 0, soffit -h); counter-clockwise
        let mut profile: Vec<[f64; 2]> = Vec::new();
        match &start {
            Some(s) => profile.extend([[0.0, 0.0], [0.0, -s.dn], [s.ln, -s.dn], [s.ln, -h]]),
            None => profile.extend([[0.0, 0.0], [0.0, -h]]),
        }
        match &end {
            Some(e) => profile.extend([[l - e.ln, -h], [l - e.ln, -e.dn], [l, -e.dn]]),
            None => profile.push([l, -h]),
        }
        profile.push([l, 0.0]);
        let x0 = start.as_ref().map_or(0.0, |s| s.ln);
        let x1 = end.as_ref().map_or(l, |e| l - e.ln);
        let a = p3(el.get("a"));
        let w = el.get("w").cloned().unwrap_or(Value::Null);
        let mut piece = |part: &str, a0: f64, b: f64, depth: f64, r: Option<Value>| {
            let mut m = Map::new();
            m.insert("part".into(), json!(part));
            if let Some(r) = r {
                m.insert("ref".into(), r);
            }
            m.insert("o".into(), j3(a));
            m.insert("u".into(), j3(ex));
            m.insert("v".into(), j3(ez));
            m.insert("w".into(), j3(ey));
            m.insert("width".into(), w.clone());
            m.insert("pts".into(), pairs(&[[a0, -depth], [b, -depth], [b, 0.0], [a0, 0.0]]));
            solids.push(Value::Object(m));
        };
        piece("member", x0, x1, h, None);
        if let Some(s) = &start {
            piece("nib", 0.0, s.ln, s.dn, Some(json!({ "tab": "dapped", "id": s.id })));
        }
        if let Some(e) = &end {
            piece("nib", l - e.ln, l, e.dn, Some(json!({ "tab": "dapped", "id": e.id })));
        }
        return Some(json!({ "profile": pairs(&profile), "solids": solids, "issues": issues }));
    }
    if kind == Some("column") && !list(placed, "corbels").is_empty() {
        for c in list(placed, "corbels") {
            let rec = c.get("rec").unwrap_or(&Value::Null);
            let cz = fnum(c, "z");
            let fit = corbel_fit(el, rec, cz);
            let face = fnum(c, "face");
            let ff = face_frame(el, face, f);
            issues.extend(fit.issues);
            let o = add(ff.o, mul(ff.n, ff.half));
            let rf = json!({ "tab": "corbel", "id": rec.get("id").cloned().unwrap_or(Value::Null) });
            let zt = fit.zt;
            let (h, proj) = (fnum(rec, "h"), fnum(rec, "proj"));
            let id = rec.get("id").cloned().unwrap_or(Value::Null);
            solids.push(json!({
                "part": "corbel", "ref": rf, "id": id, "face": c.get("face"), "o": o, "u": ff.n, "v": [0, 0, 1], "w": ff.s,
                "width": rec.get("bw"), "pts": pairs(&[[0.0, zt - h], [proj, zt - fit.h1], [proj, zt], [0.0, zt]])
            }));
            let (av, bl) = (fnum(rec, "av"), fnum(rec, "bl"));
            let p0 = crate::js::max(av - bl / 2.0, 0.0);
            let p1 = av + bl / 2.0;
            solids.push(json!({
                "part": "pad", "ref": rf, "id": id, "face": c.get("face"), "o": o, "u": ff.n, "v": [0, 0, 1], "w": ff.s,
                "width": rec.get("bb"), "pts": pairs(&[[p0, zt], [p1, zt], [p1, cz], [p0, cz]])
            }));
        }
        return Some(json!({ "solids": solids, "issues": issues }));
    }
    None
}

/// n positions evenly from a to b.
fn spread(a: f64, b: f64, n: f64) -> Vec<f64> {
    if n <= 1.0 {
        return vec![(a + b) / 2.0];
    }
    if n.is_nan() {
        return vec![];
    }
    let c = n.floor() as usize;
    (0..c).map(|i| a + (b - a) * (i as f64) / (n - 1.0)).collect()
}
/// The limits a beam's own steel keeps to where it has daps: where the bottom bars and stirrups may start and end (x along the beam).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DapLimit {
    pub x: f64,
    pub face: f64,
    pub dn: f64,
}
/// `dapLimits(el, placed, L, cover, dbStir)`: None for an end without a dap.
pub fn dap_limits(el: &Value, placed: &Value, l: f64, cover: f64, db_stir: f64) -> [Option<DapLimit>; 2] {
    let mut out = [None, None];
    let daps = placed.get("daps").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let both = daps.len() > 1;
    for d in daps {
        let ft = dap_fit(el, d.get("rec").unwrap_or(&Value::Null), l, both);
        let i = usize::from(d.get("end").and_then(Value::as_str) == Some("end"));
        let at = ft.ln + cover + db_stir;
        out[i] = Some(DapLimit { x: if i == 1 { l - at } else { at }, face: if i == 1 { l - ft.ln } else { ft.ln }, dn: ft.dn });
    }
    out
}

/// What the builder knows: the bars by name and the design settings (their `code`).
pub struct Ctx<'a> {
    pub bars: &'a dyn Fn(&str) -> Option<Bar>,
    pub settings: &'a Value,
}
fn tie_shape(bar: &Bar, hook: f64, code: &str) -> (f64, f64) {
    let rc = bend(bar, "tie").rc;
    (rc, hook_tail(bar, hook, code, "tie").value + rc * libm::tan(67.5 * std::f64::consts::PI / 180.0))
}
fn sget(v: &Value, k: &str) -> String {
    match v.get(k) {
        None | Some(Value::Null) => "undefined".to_string(),
        Some(x) => crate::js::to_js_string(x),
    }
}
fn bar_of(ctx: &Ctx, rec: &Value, k: &str) -> Result<Bar, String> {
    (ctx.bars)(&sget(rec, k)).ok_or_else(|| format!("no bar {}", sget(rec, k)))
}
/// `placedBars(el, placed, C, ctx, F)`: adds the detail's bar groups to the member's collector. A bar the context does not know is
/// where the JS throws: an Err names it.
pub fn placed_bars(el: &Value, placed: &Value, c: &mut dyn Sink, ctx: &Ctx, f: &Value) -> Result<(), String> {
    let code = ctx.settings.get("code").and_then(Value::as_str).unwrap_or("aci");
    let kind = el.get("kind").and_then(Value::as_str);
    if kind == Some("beam") {
        let (ex, ey, ez, l) = (p3(f.get("ex")), p3(f.get("ey")), p3(f.get("ez")), fnum(f, "L"));
        let cv = fnum(el, "cover");
        let st = bar_of(ctx, el.get("stir").unwrap_or(&Value::Null), "bar")?;
        let daps = list(placed, "daps");
        let both = daps.len() > 1;
        let ea = p3(el.get("a"));
        let ew = fnum(el, "w");
        let eh = fnum(el, "h");
        for d in daps {
            let r = d.get("rec").unwrap_or(&Value::Null);
            let ft = dap_fit(el, r, l, both);
            let (dn, ln) = (ft.dn, ft.ln);
            let at_end = d.get("end").and_then(Value::as_str) == Some("end");
            let xx = |x: f64| if at_end { l - x } else { x };
            let p = |x: f64, y: f64, z: f64| add(add(add(ea, mul(ex, xx(x))), mul(ey, y)), mul(ez, z));
            let nib = bar_of(ctx, r, "nibBar")?;
            let han = bar_of(ctx, r, "hanBar")?;
            let th = bar_of(ctx, r, "thBar")?;
            let tv = bar_of(ctx, r, "tvBar")?;
            let y_edge = |db: f64| crate::js::max(ew / 2.0 - cv - st.db - db / 2.0, 0.0);
            let d_eff = crate::js::max(dn - cv - nib.db / 2.0, nib.db);
            // nib bars: hooked up at the beam's end, running ext past the notch face
            let far = crate::js::min(ln + crate::js::max(fnum(r, "ext"), 0.0), l - cv);
            let hook_up = crate::js::min(12.0 * nib.db + bend(&nib, "main").rc, crate::js::max(d_eff - cv - nib.db, 0.0));
            let nib_n = fnum(r, "nibN");
            let ys = if truthy(r.get("nibN")) { spread(-y_edge(nib.db), y_edge(nib.db), nib_n) } else { vec![] };
            for y in ys {
                let x = cv + nib.db / 2.0;
                let pts: Vec<V3> = if hook_up > 0.0 {
                    vec![p(far, y, -d_eff), p(x, y, -d_eff), p(x, y, -d_eff + hook_up)]
                } else {
                    vec![p(x, y, -d_eff), p(far, y, -d_eff)]
                };
                c.add("dap-nib", &nib, if hook_up > 0.0 { "L" } else { "S" }, &pts, bend(&nib, "main").rc);
            }
            // hanger stirrups in the full depth, about their centroid and never in the nib
            if truthy(r.get("hanN")) {
                let han_n = fnum(r, "hanN");
                let pitch = crate::js::max(2.0 * han.db + 25.0, 45.0);
                let lo = ln + cv + han.db / 2.0;
                let first = crate::js::max(fnum(r, "xb") + fnum(r, "a") - pitch * (han_n - 1.0) / 2.0, lo);
                let (rc, tail) = tie_shape(&han, 135.0, code);
                let full = ew - 2.0 * cv - han.db;
                let hc = eh - 2.0 * cv - han.db;
                let legs = crate::js::max(fnum(r, "hanLegs"), 1.0);
                let mut i = 0.0;
                while i < han_n {
                    let x = first + i * pitch;
                    let mut k = 0.0;
                    while k < (legs / 2.0).floor() {
                        let pts = closed_tie(
                            p(x, 0.0, -eh / 2.0),
                            ex,
                            ey,
                            ez,
                            crate::js::max(full - k * 4.0 * han.db, 3.0 * han.db),
                            hc,
                            tail,
                            han.db,
                        );
                        c.add("dap-hanger", &han, "T", &pts, rc);
                        k += 1.0;
                    }
                    if legs % 2.0 != 0.0 {
                        c.add("dap-hanger", &han, "S", &[p(x, 0.0, -cv - han.db / 2.0), p(x, 0.0, -eh + cv + han.db / 2.0)], rc);
                    }
                    i += 1.0;
                }
            }
            // level ties: U-bars closed at the beam's end, above the nib bars
            let th_n = fnum(r, "thN");
            let mut i = 0.0;
            while i < th_n {
                let z = -d_eff + (i + 1.0) * (d_eff * 2.0 / 3.0) / th_n;
                let y = crate::js::max(y_edge(th.db) - th.db, th.db);
                let (x0, x1) = (cv + th.db / 2.0, crate::js::min(ln + d_eff, l - cv));
                c.add("dap-htie", &th, "U", &[p(x1, y, z), p(x0, y, z), p(x0, -y, z), p(x1, -y, z)], bend(&th, "main").rc);
                i += 1.0;
            }
            // upright ties in the nib
            if truthy(r.get("tvN")) {
                let (rc, tail) = tie_shape(&tv, 135.0, code);
                let x1 = crate::js::max(ln - cv - tv.db / 2.0, cv + tv.db);
                let x0 = cv + nib.db + tv.db;
                for x in spread(crate::js::min(x0, x1), x1, fnum(r, "tvN")) {
                    let pts = closed_tie(
                        p(x, 0.0, -dn / 2.0),
                        ex,
                        ey,
                        ez,
                        ew - 2.0 * cv - tv.db,
                        crate::js::max(dn - 2.0 * cv - tv.db, 3.0 * tv.db),
                        tail,
                        tv.db,
                    );
                    c.add("dap-vtie", &tv, "T", &pts, rc);
                }
            }
        }
    } else if kind == Some("column") {
        let c0 = fnum(el, "cover");
        let col_tie = bar_of(ctx, el.get("ties").unwrap_or(&Value::Null), "bar")?;
        let (z0, _z1) = (fnum(el, "z0"), fnum(el, "z1"));
        for cb in list(placed, "corbels") {
            let r = cb.get("rec").unwrap_or(&Value::Null);
            let cz = fnum(cb, "z");
            let ft = corbel_fit(el, r, cz);
            let (zt, h1) = (ft.zt, ft.h1);
            let fr = face_frame(el, fnum(cb, "face"), f);
            let main = bar_of(ctx, r, "mainBar")?;
            let tie = bar_of(ctx, r, "tieBar")?;
            let cc = fnum(r, "cover");
            let (proj, rh) = (fnum(r, "proj"), fnum(r, "h"));
            // u from the column face, outward; negative goes into the column
            let p = |u: f64, s: f64, z: f64| add(add(add(fr.o, mul(fr.n, fr.half + u)), mul(fr.s, s)), [0.0, 0.0, z]);
            let back = -(2.0 * fr.half - c0 - col_tie.db - main.db / 2.0);
            let front = crate::js::max(proj - cc - main.db / 2.0, 0.0);
            let zm = zt - cc - main.db / 2.0;
            let half =
                crate::js::max(crate::js::min(fnum(r, "bw"), fr.width - 2.0 * c0 - 2.0 * col_tie.db) / 2.0 - tie.db - main.db / 2.0, 0.0);
            let down = crate::js::min(12.0 * main.db + bend(&main, "main").rc, crate::js::max(zm - z0 - c0, 0.0));
            let ys = if truthy(r.get("mainN")) { spread(-half, half, fnum(r, "mainN")) } else { vec![] };
            for s in ys {
                let pts: Vec<V3> = if down > 0.0 {
                    vec![p(front, s, zm), p(back, s, zm), p(back, s, zm - down)]
                } else {
                    vec![p(front, s, zm), p(back, s, zm)]
                };
                c.add("cb-main", &main, if down > 0.0 { "L" } else { "S" }, &pts, bend(&main, "main").rc);
            }
            // the framing bar across the front, under the main bars
            if half > 0.0 {
                c.add(
                    "cb-frame",
                    &main,
                    "S",
                    &[p(front - main.db / 2.0, -half, zm - main.db), p(front - main.db / 2.0, half, zm - main.db)],
                    bend(&main, "main").rc,
                );
            }
            // closed ties over the upper two thirds of d below the main bars
            let d = rh - cc - main.db / 2.0;
            let (rc, tail) = tie_shape(&tie, 135.0, code);
            let tie_n = fnum(r, "tieN");
            let mut i = 0.0;
            while i < tie_n {
                let z = zm - (i + 1.0) * (d * 2.0 / 3.0) / crate::js::max(tie_n, 1.0);
                let below = zt - z;
                let lim = if below <= h1 || rh <= h1 { proj } else { proj * clamp((rh - below) / (rh - h1), 0.0, 1.0) };
                let uf = crate::js::max(lim - cc - tie.db / 2.0, 0.0);
                let ub = back - tie.db / 2.0 + main.db / 2.0;
                let across = crate::js::max(2.0 * half + main.db + tie.db, 3.0 * tie.db);
                let pts = closed_tie(p((uf + ub) / 2.0, 0.0, z), [0.0, 0.0, 1.0], fr.n, fr.s, uf - ub, across, tail, tie.db);
                c.add("cb-tie", &tie, "T", &pts, rc);
                i += 1.0;
            }
        }
    }
    Ok(())
}

/// What `seatOf` says about a dapped end on a corbel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub tied: bool,
    pub along: f64,
    pub across: f64,
    pub dz: f64,
    pub overhang: f64,
    pub narrow: bool,
    pub at: V3,
}
/// `seatOf(beam, F, dap, column, G, corbel)`: does this dapped end sit on this corbel? The nib's bearing (xb from the beam end, at
/// the underside of the nib) against the corbel's pad (av from the column face).
pub fn seat_of(beam: &Value, f: &Value, dap: &Value, column: &Value, g: &Value, corbel: &Value) -> Seat {
    let r = dap.get("rec").unwrap_or(&Value::Null);
    let q = corbel.get("rec").unwrap_or(&Value::Null);
    let at_end = dap.get("end").and_then(Value::as_str) == Some("end");
    let (ex, ez, l) = (p3(f.get("ex")), p3(f.get("ez")), fnum(f, "L"));
    let dn = dap_fit(beam, r, l, false).dn;
    let xb = fnum(r, "xb");
    let bearing = add(add(p3(beam.get("a")), mul(ex, if at_end { l - xb } else { xb })), mul(ez, -dn));
    let ff = face_frame(column, fnum(corbel, "face"), g);
    let rel = sub(bearing, add(ff.o, mul(ff.n, ff.half)));
    let u = dot(rel, ff.n);
    let across = dot(rel, ff.s);
    let dz = bearing[2] - fnum(corbel, "z");
    let along = u - fnum(q, "av");
    let (qbl, qbb) = (fnum(q, "bl"), fnum(q, "bb"));
    let tied = along.abs() <= qbl / 2.0 && across.abs() <= qbb / 2.0 && dz.abs() <= SEAT_Z;
    // the nib's plate runs xb ± bl/2 along the beam, which lies along the face's normal
    let overhang = crate::js::max(along.abs() + fnum(r, "bl") / 2.0 - qbl / 2.0, 0.0) * if dot(ex, ff.n).abs() > 0.7 { 1.0 } else { 0.0 };
    let narrow = fnum(beam, "w") > qbb + 0.5;
    Seat { tied, along, across, dz, overhang: if tied { overhang } else { 0.0 }, narrow: tied && narrow, at: bearing }
}
