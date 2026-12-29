//! adjust.js (0.17.0): least-squares adjustment of survey networks (0.8 EG.11): distances, directions (an unknown
//! orientation per set), angles, azimuths and GNSS vectors in plan; height differences in levelling. Parametric
//! adjustment by Gauss-Newton, weighted by each observation's standard deviation; adjusted coordinates, residuals,
//! standardised residuals (Baarda's w-test), redundancy numbers, the a posteriori variance factor with its chi-square test
//! and error ellipses; the compass-rule traverse; minimal constraints for a free network; the adjusted CSV.
//! Published maths only (Ghilani and Wolf, Adjustment Computations; Baarda 1968), as the JavaScript says.

use crate::js::{JsMath, hypot, jnum, max, num_to_string, round};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::f64::consts::PI;

const TAU: f64 = PI * 2.0;

/// `wrap(a)`: an angle in (-pi, pi].
pub fn wrap(a: f64) -> f64 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    }
    if a <= -PI {
        a += TAU;
    }
    a
}

fn truthy(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}

/// `invert(M)`: the inverse by Gauss-Jordan with partial pivoting, None when a pivot is under 1e-14.
pub fn invert(m: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = m.len();
    let mut a: Vec<Vec<f64>> = m
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut row = r.clone();
            row.extend((0..n).map(|j| if i == j { 1.0 } else { 0.0 }));
            row
        })
        .collect();
    for c in 0..n {
        let mut p = c;
        for r in (c + 1)..n {
            if a[r][c].abs() > a[p][c].abs() {
                p = r;
            }
        }
        if a[p][c].abs() < 1e-14 || a[p][c].is_nan() {
            return None;
        }
        a.swap(c, p);
        let d = a[c][c];
        for j in 0..2 * n {
            a[c][j] /= d;
        }
        for r in 0..n {
            if r != c {
                let f = a[r][c];
                if truthy(f) {
                    for j in 0..2 * n {
                        let v = a[c][j];
                        a[r][j] -= f * v;
                    }
                }
            }
        }
    }
    Some(a.into_iter().map(|r| r[n..].to_vec()).collect())
}

/// `chi2Quantile(p, k)`: Wilson-Hilferty above two degrees of freedom; one degree from an exact table (only p 0.025 and 0.975).
pub fn chi2_quantile(p: f64, k: f64) -> f64 {
    if k == 1.0 {
        return if p == 0.025 {
            0.000982
        } else if p == 0.975 {
            5.0239
        } else {
            f64::NAN
        };
    }
    if k == 2.0 {
        return -2.0 * libm::log(1.0 - p);
    }
    let z = if p == 0.975 {
        1.959964
    } else if p == 0.025 {
        -1.959964
    } else {
        0.0
    };
    let t = 1.0 - 2.0 / (9.0 * k) + z * (2.0 / (9.0 * k)).sqrt();
    k * t * t * t
}

/// `zCrit(alpha)`: the two-sided standard-normal critical value (Abramowitz and Stegun 26.2.23).
pub fn z_crit(alpha: f64) -> f64 {
    let p = alpha / 2.0;
    let t = (-2.0 * libm::log(p)).sqrt();
    t - (2.515517 + 0.802853 * t + 0.010328 * t * t) / (1.0 + 1.432788 * t + 0.189269 * t * t + 0.001308 * t * t * t)
}

/// A network point `{ x, y, fixed?, sx?, sy? }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
    pub fixed: Option<bool>,
    pub sx: Option<f64>,
    pub sy: Option<f64>,
}
impl Pt {
    pub fn new(x: f64, y: f64) -> Pt {
        Pt { x, y, fixed: None, sx: None, sy: None }
    }
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("x".into(), jnum(self.x));
        o.insert("y".into(), jnum(self.y));
        if let Some(f) = self.fixed {
            o.insert("fixed".into(), json!(f));
        }
        if let Some(v) = self.sx {
            o.insert("sx".into(), jnum(v));
        }
        if let Some(v) = self.sy {
            o.insert("sy".into(), jnum(v));
        }
        Value::Object(o)
    }
    pub fn from_json(v: &Value) -> Pt {
        let f = |k: &str| v.get(k).and_then(Value::as_f64).or_else(|| v.get(k).and_then(Value::as_str).map(|_| crate::js::numf(v.get(k))));
        Pt {
            x: crate::js::numf(v.get("x")),
            y: crate::js::numf(v.get("y")),
            fixed: v.get("fixed").and_then(Value::as_bool),
            sx: f("sx"),
            sy: f("sy"),
        }
    }
    fn is_fixed(&self) -> bool {
        self.fixed == Some(true)
    }
}

/// An observation. `typ` is 'dist', 'dir', 'angle', 'az', 'vec' (or 'ctrl', added for weighted control); fields a type
/// does not use stay None (NaN in arithmetic, as `undefined` is in the JavaScript).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Obs {
    pub typ: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub at: Option<String>,
    pub back: Option<String>,
    pub fore: Option<String>,
    pub value: Option<f64>,
    pub sd: Option<f64>,
    pub dx: Option<f64>,
    pub dy: Option<f64>,
    pub sdx: Option<f64>,
    pub sdy: Option<f64>,
    pub x0: Option<f64>,
    pub y0: Option<f64>,
    pub sx: Option<f64>,
    pub sy: Option<f64>,
    /// the direction set (any JS value); None = 0
    pub set: Option<Value>,
}
impl Obs {
    pub fn from_json(v: &Value) -> Obs {
        let s = |k: &str| v.get(k).filter(|x| !x.is_null()).map(|x| crate::js::to_js_string(x));
        let f = |k: &str| match v.get(k) {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(t)) if t.starts_with('$') => Some(crate::js::numf(v.get(k))),
            _ => None,
        };
        Obs {
            typ: crate::js::string_or_empty(v.get("type")),
            from: s("from"),
            to: s("to"),
            at: s("at"),
            back: s("back"),
            fore: s("fore"),
            value: f("value"),
            sd: f("sd"),
            dx: f("dx"),
            dy: f("dy"),
            sdx: f("sdx"),
            sdy: f("sdy"),
            x0: f("x0"),
            y0: f("y0"),
            sx: f("sx"),
            sy: f("sy"),
            set: v.get("set").filter(|x| !x.is_null()).cloned(),
        }
    }
    fn n(v: Option<f64>) -> f64 {
        v.unwrap_or(f64::NAN)
    }
    fn to_json(&self, set_idx: Option<usize>) -> Map<String, Value> {
        let mut o = Map::new();
        o.insert("type".into(), json!(self.typ));
        for (k, v) in [("from", &self.from), ("to", &self.to), ("at", &self.at), ("back", &self.back), ("fore", &self.fore)] {
            if let Some(v) = v {
                o.insert(k.into(), json!(v));
            }
        }
        for (k, v) in [
            ("value", self.value),
            ("sd", self.sd),
            ("dx", self.dx),
            ("dy", self.dy),
            ("sdx", self.sdx),
            ("sdy", self.sdy),
            ("x0", self.x0),
            ("y0", self.y0),
            ("sx", self.sx),
            ("sy", self.sy),
        ] {
            if let Some(v) = v {
                o.insert(k.into(), jnum(v));
            }
        }
        if let Some(v) = &self.set {
            o.insert("set".into(), v.clone());
        }
        if let Some(i) = set_idx {
            o.insert("_set".into(), json!(i));
        }
        o
    }
}

/// An error ellipse of an adjusted point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    pub semi_major: f64,
    pub semi_minor: f64,
    pub azimuth: f64,
    pub sx: f64,
    pub sy: f64,
}

/// The adjustment result (as far as the run got: an early stop leaves the later fields at their defaults).
#[derive(Clone, Debug)]
pub struct Adjusted {
    pub points: Vec<(String, Pt)>,
    /// the observations, as JSON objects with `v`, `w`, `r`, `flag` where they have residuals (and `_set` for directions)
    pub obs: Vec<Value>,
    pub sigma0: Option<f64>,
    pub dof: f64,
    /// `{ value, lo, hi, pass }`
    pub chi2: Option<Value>,
    pub ellipses: Vec<(String, Ellipse)>,
    pub iterations: Option<usize>,
    pub converged: bool,
    pub flagged: Option<Vec<(usize, f64)>>,
    pub problems: Vec<Value>,
    pub orientations: Option<Vec<(String, f64)>>,
}
impl Adjusted {
    /// The JSON form of the JavaScript result.
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        let mut pm = Map::new();
        for (id, p) in &self.points {
            pm.insert(id.clone(), p.to_json());
        }
        o.insert("points".into(), Value::Object(pm));
        o.insert("obs".into(), Value::Array(self.obs.clone()));
        if let Some(s) = self.sigma0 {
            o.insert("sigma0".into(), jnum(s));
        }
        o.insert("dof".into(), jnum(self.dof));
        if let Some(c) = &self.chi2 {
            o.insert("chi2".into(), c.clone());
        }
        if self.iterations.is_some() {
            let mut em = Map::new();
            for (id, e) in &self.ellipses {
                em.insert(id.clone(), json!({"semiMajor": jnum(e.semi_major), "semiMinor": jnum(e.semi_minor), "azimuth": jnum(e.azimuth), "sx": jnum(e.sx), "sy": jnum(e.sy)}));
            }
            o.insert("ellipses".into(), Value::Object(em));
        }
        if let Some(i) = self.iterations {
            o.insert("iterations".into(), json!(i));
        }
        o.insert("converged".into(), json!(self.converged));
        if let Some(f) = &self.flagged {
            o.insert("flagged".into(), Value::Array(f.iter().map(|(k, w)| json!({"k": k, "w": jnum(*w)})).collect()));
        }
        o.insert("problems".into(), Value::Array(self.problems.clone()));
        if let Some(or) = &self.orientations {
            o.insert("orientations".into(), Value::Array(or.iter().map(|(at, z)| json!({"at": at, "z": jnum(*z)})).collect()));
        }
        Value::Object(o)
    }
}

/// The options of `adjustNetwork`.
#[derive(Clone, Copy, Debug)]
pub struct AdjustOpts {
    pub iterations: usize,
    pub tol: f64,
    pub alpha: f64,
    pub confidence: f64,
}
impl Default for AdjustOpts {
    fn default() -> Self {
        AdjustOpts { iterations: 20, tol: 1e-9, alpha: 0.001, confidence: 0.95 }
    }
}

struct Eq {
    l: f64,
    rows: Vec<(usize, f64)>,
    sd: f64,
    k: usize,
    w: f64,
}
struct OrSet {
    at: String,
    z: f64,
    n: f64,
    sum: f64,
    s: f64,
}

/// `adjustNetwork(points, obs, { iterations, tol, alpha, confidence })`.
pub fn adjust_network(points0: &[(String, Pt)], obs0: &[Obs], opts: AdjustOpts) -> Adjusted {
    let mut problems: Vec<Value> = Vec::new();
    let mut pts: Vec<(String, Pt)> = points0.to_vec();
    let mut idx: HashMap<String, usize> = HashMap::new();
    for (i, (id, _)) in pts.iter().enumerate() {
        idx.insert(id.clone(), i);
    }
    let mut free: Vec<usize> = (0..pts.len()).filter(|&i| !pts[i].1.is_fixed()).collect();
    let mut obs: Vec<Obs> = obs0.to_vec();
    for i in 0..pts.len() {
        let p = pts[i].1.clone();
        if !(truthy(p.sx.unwrap_or(0.0)) || truthy(p.sy.unwrap_or(0.0))) {
            continue;
        }
        if p.is_fixed() {
            pts[i].1.fixed = Some(false);
            free.push(i);
        }
        let pick = |v: Option<f64>| if truthy(v.unwrap_or(0.0)) { v } else { Some(1e-6) };
        obs.push(Obs {
            typ: "ctrl".into(),
            at: Some(pts[i].0.clone()),
            x0: Some(p.x),
            y0: Some(p.y),
            sx: pick(p.sx),
            sy: pick(p.sy),
            ..Obs::default()
        });
    }
    for o in &obs {
        for k in [&o.from, &o.to, &o.at, &o.back, &o.fore] {
            if let Some(name) = k {
                if !idx.contains_key(name) {
                    problems.push(json!({"code": "adj.nopoint", "point": name}));
                }
            }
        }
    }
    let early = |pts: &[(String, Pt)], obs: &[Obs], problems: Vec<Value>| Adjusted {
        points: pts.to_vec(),
        obs: obs.iter().map(|o| Value::Object(o.to_json(None))).collect(),
        sigma0: None,
        dof: 0.0,
        chi2: None,
        ellipses: Vec::new(),
        iterations: None,
        converged: false,
        flagged: None,
        problems,
        orientations: None,
    };
    if !problems.is_empty() {
        return early(&pts, &obs, problems);
    }
    // orientation unknowns: one per (station, set)
    let mut sets: Vec<OrSet> = Vec::new();
    let mut set_idx: HashMap<String, usize> = HashMap::new();
    let mut obs_set: Vec<Option<usize>> = vec![None; obs.len()];
    for (k, o) in obs.iter().enumerate() {
        if o.typ == "dir" {
            let at = o.at.clone().unwrap_or_default();
            let key = format!("{}|{}", at, o.set.as_ref().map_or_else(|| "0".to_string(), crate::js::to_js_string));
            let si = *set_idx.entry(key).or_insert_with(|| {
                sets.push(OrSet { at, z: 0.0, n: 0.0, sum: 0.0, s: 0.0 });
                sets.len() - 1
            });
            obs_set[k] = Some(si);
        }
    }
    let mut col: HashMap<usize, usize> = HashMap::new();
    for (i, &id) in free.iter().enumerate() {
        col.insert(id, 2 * i);
    }
    let n_p = 2 * free.len();
    let nu = n_p + sets.len();
    let ix = |id: &Option<String>| -> usize { id.as_ref().and_then(|n| idx.get(n)).copied().unwrap_or(usize::MAX) };
    let get = |pts: &[(String, Pt)], i: usize| -> (f64, f64) { pts.get(i).map_or((f64::NAN, f64::NAN), |p| (p.1.x, p.1.y)) };
    let az = |pts: &[(String, Pt)], a: usize, b: usize| -> f64 {
        let (pa, pb) = (get(pts, a), get(pts, b));
        (pb.0 - pa.0).jatan2(pb.1 - pa.1)
    };
    let dist = |pts: &[(String, Pt)], a: usize, b: usize| -> f64 {
        let (pa, pb) = (get(pts, a), get(pts, b));
        hypot(pb.0 - pa.0, pb.1 - pa.1)
    };
    // initial orientations
    for (k, o) in obs.iter().enumerate() {
        if o.typ == "dir" {
            if let Some(si) = obs_set[k] {
                let d = wrap(az(&pts, ix(&o.at), ix(&o.to)) - Obs::n(o.value));
                sets[si].sum += d.jcos();
                sets[si].n += 1.0;
                sets[si].s += d.jsin();
            }
        }
    }
    for s in sets.iter_mut() {
        s.z = s.s.jatan2(if truthy(s.sum) { s.sum } else { 1.0 });
    }
    let part = |rows: &mut Vec<(usize, f64)>, id: usize, dx: f64, dy: f64| {
        if let Some(&c) = col.get(&id) {
            rows.push((c, dx));
            rows.push((c + 1, dy));
        }
    };
    // one observation's equations (None for a type the adjustment does not know)
    let eq = |pts: &[(String, Pt)], sets: &[OrSet], o: &Obs, set: Option<usize>| -> Option<Vec<(f64, Vec<(usize, f64)>, f64)>> {
        let mut rows: Vec<(usize, f64)> = Vec::new();
        let (from, to, at, back, fore) = (ix(&o.from), ix(&o.to), ix(&o.at), ix(&o.back), ix(&o.fore));
        let a_of = |pts: &[(String, Pt)], a: usize, b: usize| {
            let d = dist(pts, a, b);
            let (pa, pb) = (get(pts, a), get(pts, b));
            let (dx, dy) = (pb.0 - pa.0, pb.1 - pa.1);
            (dy / (d * d), -dx / (d * d))
        };
        match o.typ.as_str() {
            "dist" => {
                let d = dist(pts, from, to);
                let (pa, pb) = (get(pts, from), get(pts, to));
                let (ux, uy) = ((pb.0 - pa.0) / d, (pb.1 - pa.1) / d);
                part(&mut rows, from, -ux, -uy);
                part(&mut rows, to, ux, uy);
                Some(vec![(Obs::n(o.value) - d, rows, Obs::n(o.sd))])
            }
            "az" | "dir" | "angle" => {
                let mut add_az = |rows: &mut Vec<(usize, f64)>, a: usize, b: usize, sgn: f64| {
                    let (ex, ey) = a_of(pts, a, b);
                    part(rows, b, sgn * ex, sgn * ey);
                    part(rows, a, -sgn * ex, -sgn * ey);
                };
                if o.typ == "az" {
                    add_az(&mut rows, from, to, 1.0);
                    return Some(vec![(wrap(Obs::n(o.value) - az(pts, from, to)), rows, Obs::n(o.sd))]);
                }
                if o.typ == "dir" {
                    add_az(&mut rows, at, to, 1.0);
                    let si = set.unwrap_or(0);
                    rows.push((n_p + si, -1.0));
                    let z = sets.get(si).map_or(f64::NAN, |s| s.z);
                    return Some(vec![(wrap(Obs::n(o.value) - (az(pts, at, to) - z)), rows, Obs::n(o.sd))]);
                }
                add_az(&mut rows, at, fore, 1.0);
                add_az(&mut rows, at, back, -1.0);
                Some(vec![(wrap(Obs::n(o.value) - wrap(az(pts, at, fore) - az(pts, at, back))), rows, Obs::n(o.sd))])
            }
            "vec" => {
                let (mut rx, mut ry) = (Vec::new(), Vec::new());
                part(&mut rx, from, -1.0, 0.0);
                part(&mut rx, to, 1.0, 0.0);
                part(&mut ry, from, 0.0, -1.0);
                part(&mut ry, to, 0.0, 1.0);
                let (pa, pb) = (get(pts, from), get(pts, to));
                Some(vec![(Obs::n(o.dx) - (pb.0 - pa.0), rx, Obs::n(o.sdx)), (Obs::n(o.dy) - (pb.1 - pa.1), ry, Obs::n(o.sdy))])
            }
            "ctrl" => {
                let c = col.get(&at).copied().unwrap_or(0);
                let p = get(pts, at);
                let mut out = Vec::new();
                if Obs::n(o.sx).is_finite() {
                    out.push((Obs::n(o.x0) - p.0, vec![(c, 1.0)], Obs::n(o.sx)));
                }
                if Obs::n(o.sy).is_finite() {
                    out.push((Obs::n(o.y0) - p.1, vec![(c + 1, 1.0)], Obs::n(o.sy)));
                }
                Some(out)
            }
            _ => None,
        }
    };
    let build = |pts: &[(String, Pt)], sets: &[OrSet], problems: &mut Vec<Value>| -> Vec<Eq> {
        let mut e = Vec::new();
        for (k, o) in obs.iter().enumerate() {
            match eq(pts, sets, o, obs_set[k]) {
                None => problems.push(json!({"code": "adj.type", "type": o.typ})),
                Some(list) => {
                    for (l, rows, sd) in list {
                        e.push(Eq { l, rows, sd, k, w: 1.0 / (sd * sd) });
                    }
                }
            }
        }
        e
    };
    let (mut converged, mut it) = (false, 0usize);
    let mut e: Vec<Eq> = Vec::new();
    let mut ninv: Option<Vec<Vec<f64>>> = None;
    while it < opts.iterations {
        e = build(&pts, &sets, &mut problems);
        if e.len() < nu {
            problems.push(json!({"code": "adj.underdetermined", "observations": e.len(), "unknowns": nu}));
            break;
        }
        let mut n = vec![vec![0.0; nu]; nu];
        let mut u = vec![0.0; nu];
        for q in &e {
            for &(i, a) in &q.rows {
                u[i] += a * q.w * q.l;
                for &(j, b) in &q.rows {
                    n[i][j] += a * q.w * b;
                }
            }
        }
        ninv = invert(&n);
        let Some(ni) = &ninv else {
            problems.push(json!({"code": "adj.singular"}));
            break;
        };
        let dx: Vec<f64> = ni.iter().map(|row| row.iter().enumerate().fold(0.0, |s, (j, v)| s + v * u[j])).collect();
        for (i, &id) in free.iter().enumerate() {
            pts[id].1.x += dx[2 * i];
            pts[id].1.y += dx[2 * i + 1];
        }
        for (i, s) in sets.iter_mut().enumerate() {
            s.z = wrap(s.z + dx[n_p + i]);
        }
        let mx = dx.iter().fold(f64::NEG_INFINITY, |m, v| max(m, v.abs()));
        if mx < opts.tol {
            converged = true;
            it += 1;
            break;
        }
        it += 1;
    }
    let obs_json = |res: &[(usize, f64, f64, f64, f64)], crit: f64| -> Vec<Value> {
        obs.iter()
            .enumerate()
            .map(|(k, o)| {
                let base = o.to_json(obs_set[k]);
                let rs: Vec<&(usize, f64, f64, f64, f64)> = res.iter().filter(|x| x.0 == k).collect();
                if rs.is_empty() {
                    return Value::Object(base);
                }
                let mut worst = rs[0];
                for b in &rs[1..] {
                    if b.4.abs() > worst.4.abs() {
                        worst = b;
                    }
                }
                let mut m = base;
                m.insert("v".into(), if rs.len() > 1 { Value::Array(rs.iter().map(|x| jnum(x.3)).collect()) } else { jnum(rs[0].3) });
                m.insert("w".into(), jnum(worst.4));
                m.insert("r".into(), jnum(rs.iter().fold(0.0, |s, x| s + x.2) / rs.len() as f64));
                m.insert("flag".into(), json!(worst.4.abs() > crit && worst.2 > 0.05));
                Value::Object(m)
            })
            .collect()
    };
    let Some(ninv) = ninv else {
        return early(&pts, &obs, problems);
    };
    e = build(&pts, &sets, &mut problems);
    let dof = e.len() as f64 - nu as f64;
    let vtpv = e.iter().fold(0.0, |s, q| s + q.w * q.l * q.l);
    let sigma0 = if dof > 0.0 { (vtpv / dof).sqrt() } else { f64::NAN };
    // (k, sd, r, v, w)
    let res: Vec<(usize, f64, f64, f64, f64)> = e
        .iter()
        .map(|q| {
            let mut qq = 0.0;
            for &(i, a) in &q.rows {
                for &(j, b) in &q.rows {
                    qq += a * ninv[i][j] * b;
                }
            }
            let r = 1.0 - q.w * qq;
            let v = -q.l;
            (q.k, q.sd, r, v, if r > 1e-6 { v / (q.sd * r.sqrt()) } else { 0.0 })
        })
        .collect();
    let crit = z_crit(opts.alpha);
    let flagged: Vec<(usize, f64)> = res.iter().filter(|x| x.4.abs() > crit && x.2 > 0.05).map(|x| (x.0, x.4)).collect();
    let out_obs = obs_json(&res, crit);
    let k95 = (-2.0 * libm::log(1.0 - opts.confidence)).sqrt();
    let mut ellipses = Vec::new();
    for (i, &id) in free.iter().enumerate() {
        let (qxx, qyy, qxy) = (ninv[2 * i][2 * i], ninv[2 * i + 1][2 * i + 1], ninv[2 * i][2 * i + 1]);
        let s0 = if sigma0.is_finite() && dof > 0.0 { sigma0 } else { 1.0 };
        let t = ((qxx - qyy).powi(2) + 4.0 * qxy * qxy).sqrt();
        let (l1, l2) = ((qxx + qyy + t) / 2.0, (qxx + qyy - t) / 2.0);
        let th = 0.5 * (2.0 * qxy).jatan2(qxx - qyy);
        ellipses.push((
            pts[id].0.clone(),
            Ellipse {
                semi_major: k95 * s0 * max(l1, 0.0).sqrt(),
                semi_minor: k95 * s0 * max(l2, 0.0).sqrt(),
                azimuth: wrap(PI / 2.0 - th),
                sx: s0 * qxx.sqrt(),
                sy: s0 * qyy.sqrt(),
            },
        ));
    }
    let lo = if dof > 0.0 { chi2_quantile(0.025, dof) } else { f64::NAN };
    let hi = if dof > 0.0 { chi2_quantile(0.975, dof) } else { f64::NAN };
    let pass = if dof > 0.0 { json!(vtpv >= lo && vtpv <= hi) } else { Value::Null };
    let chi2 = json!({"value": jnum(vtpv), "lo": jnum(lo), "hi": jnum(hi), "pass": pass});
    if !converged && problems.is_empty() {
        problems.push(json!({"code": "adj.noconverge"}));
    }
    if pass == json!(false) {
        problems.push(json!({"code": "adj.chi2", "value": jnum(vtpv), "lo": jnum(lo), "hi": jnum(hi), "dof": jnum(dof)}));
    }
    for (k, w) in &flagged {
        problems.push(json!({"code": "adj.blunder", "obs": k, "w": jnum(*w)}));
    }
    Adjusted {
        points: pts,
        obs: out_obs,
        sigma0: Some(sigma0),
        dof,
        chi2: Some(chi2),
        ellipses,
        iterations: Some(it),
        converged,
        flagged: Some(flagged),
        problems,
        orientations: Some(sets.iter().map(|s| (s.at.clone(), s.z)).collect()),
    }
}

/// A levelling point `{ h, fixed? }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Height {
    pub h: f64,
    pub fixed: bool,
}
/// A height difference `{ from, to, dh, length?, sd? }` (dh = h_to - h_from).
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub from: String,
    pub to: String,
    pub dh: f64,
    pub length: Option<f64>,
    pub sd: Option<f64>,
}
/// The result of `adjustLevels`.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelResult {
    pub heights: Vec<(String, Height)>,
    pub residuals: Vec<f64>,
    pub dof: f64,
    pub sigma0: f64,
    pub sd: Vec<(String, f64)>,
}

/// `adjustLevels(heights, obs)`: the heights of the free points from height differences, weights 1/length (or 1/sd squared).
/// Err(`adj.singular`) when the network cannot be solved; None when an observation names a point that is not given (the
/// JavaScript throws there).
pub fn adjust_levels(heights0: &[(String, Height)], obs: &[Level]) -> Option<Result<LevelResult, &'static str>> {
    let ids: Vec<&String> = heights0.iter().map(|h| &h.0).collect();
    let free: Vec<&String> = heights0.iter().filter(|h| !h.1.fixed).map(|h| &h.0).collect();
    let fidx: HashMap<&String, usize> = free.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let hmap: HashMap<&String, &Height> = heights0.iter().map(|h| (&h.0, &h.1)).collect();
    let n = free.len();
    let mut nn = vec![vec![0.0; n]; n];
    let mut u = vec![0.0; n];
    // (weight, l, rows)
    let mut rows: Vec<(f64, f64, Vec<(usize, f64)>)> = Vec::new();
    for o in obs {
        let w = match o.sd {
            Some(sd) if truthy(sd) => 1.0 / (sd * sd),
            _ => 1.0 / o.length.filter(|l| truthy(*l)).unwrap_or(1.0),
        };
        let (a, b) = (fidx.get(&o.from).copied(), fidx.get(&o.to).copied());
        let mut l = o.dh;
        if a.is_none() {
            l += hmap.get(&o.from)?.h;
        }
        if b.is_none() {
            l -= hmap.get(&o.to)?.h;
        }
        let mut r: Vec<(usize, f64)> = Vec::new();
        if let Some(b) = b {
            r.push((b, 1.0));
        }
        if let Some(a) = a {
            r.push((a, -1.0));
        }
        for &(i, x) in &r {
            u[i] += x * w * l;
            for &(j, y) in &r {
                nn[i][j] += x * w * y;
            }
        }
        rows.push((w, l, r));
    }
    let Some(q) = invert(&nn) else { return Some(Err("adj.singular")) };
    let h: Vec<f64> = q.iter().map(|row| row.iter().enumerate().fold(0.0, |s, (j, v)| s + v * u[j])).collect();
    let out: Vec<(String, Height)> = ids
        .iter()
        .map(|id| {
            let base = hmap[id].clone();
            (
                (*id).clone(),
                match fidx.get(id) {
                    Some(&i) => Height { h: h[i], fixed: base.fixed },
                    None => base.clone(),
                },
            )
        })
        .collect();
    let vv: Vec<f64> = rows
        .iter()
        .map(|(_, l, r)| {
            let plus = r.iter().find(|q| q.1 == 1.0).map_or(0.0, |q| h[q.0]);
            let minus = r.iter().find(|q| q.1 == -1.0).map_or(0.0, |q| h[q.0]);
            plus - minus - l
        })
        .collect();
    let dof = obs.len() as f64 - n as f64;
    let vtpv = rows.iter().enumerate().fold(0.0, |s, (i, x)| s + x.0 * vv[i] * vv[i]);
    let sigma0 = if dof > 0.0 { (vtpv / dof).sqrt() } else { f64::NAN };
    let sd = free
        .iter()
        .enumerate()
        .map(|(i, id)| ((*id).clone(), q[i][i].sqrt() * if dof > 0.0 { (vtpv / dof).sqrt() } else { 1.0 }))
        .collect();
    Some(Ok(LevelResult { heights: out, residuals: vv, dof, sigma0, sd }))
}

/// `minimalConstraints(points, obs)`: a FREE network's datum held by the least that fixes it (see the JavaScript's header).
pub fn minimal_constraints(points0: &[(String, Pt)], obs: &[Obs]) -> Vec<(String, Pt)> {
    let mut pts: Vec<(String, Pt)> = points0.to_vec();
    if pts.is_empty() {
        return pts;
    }
    let scale = obs.iter().any(|o| o.typ == "dist" || o.typ == "vec");
    let a = pts[0].1.clone();
    let (mut b, mut best): (Option<usize>, f64) = (None, -1.0);
    for (i, p) in pts.iter().enumerate().skip(1) {
        let d = hypot(p.1.x - a.x, p.1.y - a.y);
        if d > best {
            best = d;
            b = Some(i);
        }
    }
    pts[0].1.fixed = Some(true);
    if let Some(b) = b {
        let across_y = (pts[b].1.x - a.x).abs() >= (pts[b].1.y - a.y).abs();
        if scale {
            if across_y {
                pts[b].1.sx = Some(f64::INFINITY);
                pts[b].1.sy = Some(1e-6);
            } else {
                pts[b].1.sx = Some(1e-6);
                pts[b].1.sy = Some(f64::INFINITY);
            }
        } else {
            pts[b].1.fixed = Some(true);
        }
    }
    pts
}

/// One traverse leg `{ dist, az }` (az in radians from north, clockwise).
#[derive(Clone, Copy, Debug)]
pub struct Leg {
    pub dist: f64,
    pub az: f64,
}
/// The result of `bowditch`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bowditch {
    pub points: Vec<(f64, f64)>,
    pub raw: Vec<(f64, f64)>,
    pub misclosure: (f64, f64, f64),
    pub perimeter: f64,
    pub precision: f64,
}
/// `bowditch(start, legs, { end })`: a traverse by the compass rule; `end` is the known last point, else a loop back to `start`.
pub fn bowditch(start: (f64, f64), legs: &[Leg], end: Option<(f64, f64)>) -> Bowditch {
    let mut raw = vec![start];
    let mut perimeter = 0.0;
    for l in legs {
        let p = raw[raw.len() - 1];
        raw.push((p.0 + l.dist * l.az.jsin(), p.1 + l.dist * l.az.jcos()));
        perimeter += l.dist;
    }
    let last = raw[raw.len() - 1];
    let target = end.unwrap_or(start);
    let (dx, dy) = (target.0 - last.0, target.1 - last.1);
    let len = hypot(dx, dy);
    let mut acc = 0.0;
    let points = raw
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i > 0 {
                acc += legs[i - 1].dist;
            }
            let f = if perimeter > 0.0 { acc / perimeter } else { 0.0 };
            (p.0 + dx * f, p.1 + dy * f)
        })
        .collect();
    Bowditch { points, raw, misclosure: (-dx, -dy, len), perimeter, precision: if len > 0.0 { perimeter / len } else { f64::INFINITY } }
}

/// `adjustedCsv(result)`: `id,x,y,semi-major,semi-minor,azimuth`, one adjusted point a line.
pub fn adjusted_csv(r: &Adjusted) -> String {
    let f = |v: Option<f64>| match v {
        Some(v) if v.is_finite() => num_to_string(round(v * 1e4) / 1e4),
        _ => String::new(),
    };
    let mut rows = vec!["id,x,y,semi-major,semi-minor,azimuth".to_string()];
    for (id, p) in &r.points {
        let e = r.ellipses.iter().find(|(k, _)| k == id).map(|x| x.1);
        let clean: String = id.chars().map(|c| if c == '"' || c == ',' || c == '\n' { ' ' } else { c }).collect();
        rows.push(
            [clean, f(Some(p.x)), f(Some(p.y)), f(e.map(|e| e.semi_major)), f(e.map(|e| e.semi_minor)), f(e.map(|e| e.azimuth))].join(","),
        );
    }
    rows.join("\n") + "\n"
}
