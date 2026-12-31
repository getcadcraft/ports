//! stackup.js — tolerance chains with turns (0.16 MW.1798): the chain as numbers (`chainModel`), walked exactly (`walk`), the
//! exact partial derivatives (`partials`), the guaranteed range by branch and bound over the angles (`maximize`,
//! `guaranteedRange`), the full analysis (`analyzeChain`, `turnResult`), `inputTable`, `unturn`, `chainEnd`, `chainInputs`,
//! `hasAngles`. A stack is the JSON the reader (`stackup::read_stackups`) makes. The JS's `Math.max` / `Math.min` with a NaN
//! keep their NaN here (`js::max`, `js::min`).

use crate::js;
use crate::jv;
use crate::stackup::{normal_tail, unit};
use crate::vec::V3;
use serde_json::Value;

pub const MARGIN_DEF: f64 = 1.0;
pub const MARGIN_MIN: f64 = 0.01;
pub const MARGIN_MAX: f64 = 50.0;
/// Cap on (boxes x chain steps) for one side of one output; the bound stays guaranteed when it is hit.
const WORK: f64 = 100_000.0;
const RAD: f64 = std::f64::consts::PI / 180.0;
const IDENT: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn nv(v: Option<&Value>) -> f64 {
    jv::as_num(v).unwrap_or(f64::NAN)
}
fn v3(v: Option<&Value>) -> V3 {
    let a = jv::arr(v);
    let g = |i: usize| nv(a.get(i));
    [g(0), g(1), g(2)]
}
fn mv(r: &[f64; 9], v: V3) -> V3 {
    [r[0] * v[0] + r[1] * v[1] + r[2] * v[2], r[3] * v[0] + r[4] * v[1] + r[5] * v[2], r[6] * v[0] + r[7] * v[1] + r[8] * v[2]]
}
fn mm(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut c = [0.0; 9];
    for i in 0..3 {
        for j in 0..3 {
            c[3 * i + j] = a[3 * i] * b[j] + a[3 * i + 1] * b[3 + j] + a[3 * i + 2] * b[6 + j];
        }
    }
    c
}
/// Rotation by q radians about the unit axis a.
fn rot(a: V3, q: f64) -> [f64; 9] {
    let (c, s) = (js::cos(q), js::sin(q));
    let k = 1.0 - c;
    let [x, y, z] = a;
    [
        c + x * x * k,
        x * y * k - z * s,
        x * z * k + y * s,
        y * x * k + z * s,
        c + y * y * k,
        y * z * k - x * s,
        z * x * k - y * s,
        z * y * k + x * s,
        c + z * z * k,
    ]
}

/// `hasAngles(stack)`: some link turns or swings.
pub fn has_angles(stack: &Value) -> bool {
    jv::arr(stack.get("links")).iter().any(|l| jv::truthy(l.get("turn")) || jv::truthy(l.get("ang")))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Len,
    Swing,
    Turn,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Len => "len",
            Kind::Swing => "swing",
            Kind::Turn => "turn",
        }
    }
}

/// One input that varies: a length (mm) or an angle (radians).
#[derive(Clone, Debug)]
pub struct Input {
    pub kind: Kind,
    pub link: Value,
    pub nom: f64,
    pub lo: f64,
    pub hi: f64,
}

#[derive(Clone, Debug)]
struct Step {
    turn: bool,
    axis: V3,
    u: V3,
    k: f64,
    nom: f64,
    j: i64,
    fixed: f64,
    sj: i64,
    sfixed: f64,
    swing: Option<V3>,
}

/// The chain as numbers: steps in order and the inputs that vary.
#[derive(Clone, Debug)]
pub struct Chain {
    steps: Vec<Step>,
    pub inputs: Vec<Input>,
}

fn add(inputs: &mut Vec<Input>, kind: Kind, link: &Value, nom: f64, lo: f64, hi: f64) -> i64 {
    if hi - lo <= 0.0 {
        return -1;
    }
    inputs.push(Input { kind, link: link.clone(), nom, lo, hi });
    i64::try_from(inputs.len()).unwrap_or(0) - 1
}

/// `chainModel(stack)`.
pub fn chain_model(stack: &Value) -> Chain {
    let (mut steps, mut inputs) = (Vec::new(), Vec::new());
    for l in jv::arr(stack.get("links")) {
        if jv::truthy(l.get("turn")) {
            let t = l.get("turn");
            let tn = |k: &str| nv(t.and_then(|t| t.get(k)));
            let q = tn("angle") * RAD;
            let lo = (tn("angle") + tn("lo")) * RAD;
            let hi = (tn("angle") + tn("up")) * RAD;
            let j = add(&mut inputs, Kind::Turn, l, q, lo, hi);
            steps.push(Step {
                turn: true,
                axis: unit(v3(t.and_then(|t| t.get("axis")))),
                u: [0.0; 3],
                k: 0.0,
                nom: q,
                j,
                fixed: lo,
                sj: -1,
                sfixed: 0.0,
                swing: None,
            });
            continue;
        }
        let sens = nv(l.get("sens"));
        let k = (if nv(l.get("sign")) < 0.0 { -1.0 } else { 1.0 }) * if sens.is_finite() { sens } else { 1.0 };
        let nominal = nv(l.get("nominal"));
        let (lo, hi) = (nominal + nv(l.get("lo")), nominal + nv(l.get("up")));
        let j = add(&mut inputs, Kind::Len, l, nominal, lo, hi);
        let mut st = Step {
            turn: false,
            axis: [0.0; 3],
            u: if jv::truthy(l.get("dir")) { unit(v3(l.get("dir"))) } else { [1.0, 0.0, 0.0] },
            k,
            nom: nominal,
            j,
            fixed: lo,
            sj: -1,
            sfixed: 0.0,
            swing: None,
        };
        if let Some(ang) = l.get("ang").filter(|a| jv::truthy(Some(a)))
            && (jv::truthy(ang.get("up")) || jv::truthy(ang.get("lo")))
        {
            let axis = if jv::truthy(ang.get("axis")) { v3(ang.get("axis")) } else { [0.0, 0.0, 1.0] };
            st.swing = Some(unit(axis));
            st.sj = add(&mut inputs, Kind::Swing, l, 0.0, nv(ang.get("lo")) * RAD, nv(ang.get("up")) * RAD);
            st.sfixed = nv(ang.get("lo")) * RAD;
        }
        steps.push(st);
    }
    Chain { steps, inputs }
}

struct WStep {
    turn: bool,
    si: usize,
    axis: V3,
    at: V3,
    w: V3,
    b: Option<V3>,
    len: f64,
}
struct Walk {
    end: V3,
    steps: Vec<WStep>,
}

fn pick(x: Option<&[f64]>, j: i64, nom: f64, fixed: f64) -> f64 {
    match x {
        None => nom,
        Some(x) => match usize::try_from(j) {
            Ok(j) => x.get(j).copied().unwrap_or(f64::NAN),
            Err(_) => fixed,
        },
    }
}

/// Walk the chain at the values x (one per input; None = nominal). Lengths are kept apart: w = the link's world vector per mm.
fn walk(m: &Chain, x: Option<&[f64]>) -> Walk {
    let mut r = IDENT;
    let mut end = [0.0; 3];
    let mut out = Vec::new();
    for (si, s) in m.steps.iter().enumerate() {
        if s.turn {
            let q = pick(x, s.j, s.nom, s.fixed);
            out.push(WStep { turn: true, si, axis: mv(&r, s.axis), at: end, w: [0.0; 3], b: None, len: 0.0 });
            r = mm(&r, &rot(s.axis, q));
            continue;
        }
        let len = pick(x, s.j, s.nom, s.fixed);
        let mut u = s.u;
        let mut b = None;
        if let Some(sw) = s.swing {
            let q = match x {
                None => 0.0,
                Some(_) => pick(x, s.sj, 0.0, s.sfixed),
            };
            u = mv(&rot(sw, q), u);
            b = Some(mv(&r, sw));
        }
        let v = mv(&r, u);
        let w = [v[0] * s.k, v[1] * s.k, v[2] * s.k];
        out.push(WStep { turn: false, si, axis: [0.0; 3], at: [0.0; 3], w, b, len });
        for k in 0..3 {
            end[k] += len * w[k];
        }
    }
    Walk { end, steps: out }
}

/// `chainEnd(stack, values)`: the exact end point of the chain for the given values (None: the nominal chain).
pub fn chain_end(stack: &Value, values: Option<&[f64]>) -> V3 {
    walk(&chain_model(stack), values).end
}

/// `chainInputs(stack)`: kind, link id, lo, hi, nom of every input.
pub fn chain_inputs(stack: &Value) -> Vec<Value> {
    chain_model(stack)
        .inputs
        .iter()
        .map(|i| {
            jv::obj(vec![
                ("kind", i.kind.name().into()),
                ("id", i.link.get("id").cloned().unwrap_or(Value::Null)),
                ("lo", jv::num(i.lo)),
                ("hi", jv::num(i.hi)),
                ("nom", jv::num(i.nom)),
            ])
        })
        .collect()
}

/// d(end)/d(input) for every input (exact): per mm for a length, per radian for an angle.
fn partials(m: &Chain, w: &Walk) -> Vec<V3> {
    let mut g = vec![[0.0; 3]; m.inputs.len()];
    for t in &w.steps {
        let s = &m.steps[t.si];
        if t.turn {
            if let Ok(j) = usize::try_from(s.j) {
                g[j] = cross(t.axis, [w.end[0] - t.at[0], w.end[1] - t.at[1], w.end[2] - t.at[2]]);
            }
            continue;
        }
        if let Ok(j) = usize::try_from(s.j) {
            g[j] = t.w;
        }
        if let Ok(sj) = usize::try_from(s.sj) {
            let c = cross(t.b.unwrap_or([f64::NAN; 3]), t.w);
            g[sj] = [c[0] * t.len, c[1] * t.len, c[2] * t.len];
        }
    }
    g
}

struct Boxed {
    u: f64,
    c: Vec<f64>,
    h: Vec<f64>,
    split: i64,
}

#[derive(Clone, Copy)]
struct Where {
    i: usize,
    turn: bool,
    len: f64,
}

/// What `maximize` returns: the value reached and the bound that cannot be passed.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    pub att: f64,
    pub bound: f64,
}

fn heap_push(heap: &mut Vec<Boxed>, b: Boxed) {
    heap.push(b);
    let mut i = heap.len() - 1;
    while i > 0 {
        let p = (i - 1) >> 1;
        if heap[p].u >= heap[i].u {
            break;
        }
        heap.swap(p, i);
        i = p;
    }
}
fn heap_pop(heap: &mut Vec<Boxed>) {
    let last = heap.pop();
    if let (false, Some(last)) = (heap.is_empty(), last) {
        heap[0] = last;
        let mut i = 0;
        loop {
            let mut m = i;
            let a = 2 * i + 1;
            let b = a + 1;
            if a < heap.len() && heap[a].u > heap[m].u {
                m = a;
            }
            if b < heap.len() && heap[b].u > heap[m].u {
                m = b;
            }
            if m == i {
                break;
            }
            heap.swap(i, m);
            i = m;
        }
    }
}

struct Maxer<'a> {
    m: &'a Chain,
    d: V3,
    angles: Vec<usize>,
    where_: Vec<Option<Where>>,
    after: Vec<f64>,
    reach: f64,
    x: Vec<f64>,
    att: f64,
    evals: usize,
}

impl Maxer<'_> {
    fn wh(&self, j: usize) -> Where {
        self.where_.get(j).copied().flatten().unwrap_or(Where { i: 0, turn: false, len: f64::NAN })
    }

    /// d . (the lengths each at their better end) over a walk.
    fn top_of(&self, w: &Walk) -> f64 {
        let mut v = 0.0;
        for t in &w.steps {
            if t.turn {
                continue;
            }
            let s = &self.m.steps[t.si];
            let c = dot(self.d, t.w);
            match usize::try_from(s.j) {
                Ok(j) => {
                    let i = &self.m.inputs[j];
                    v += js::max(i.lo * c, i.hi * c);
                }
                Err(_) => v += s.fixed * c,
            }
        }
        v
    }

    /// The value reached at the angles q, the lengths each at their better end.
    fn reached(&mut self, q: &[f64]) -> f64 {
        for (k, j) in self.angles.iter().enumerate() {
            self.x[*j] = q[k];
        }
        let w = walk(self.m, Some(&self.x));
        self.top_of(&w)
    }

    fn bound(&mut self, mut c: Vec<f64>, mut h: Vec<f64>) -> Boxed {
        let (m, d, n) = (self.m, self.d, self.m.steps.len());
        let mut pass = 0;
        loop {
            self.evals += 1;
            for (k, j) in self.angles.iter().enumerate() {
                self.x[*j] = c[k];
            }
            for (j, i) in m.inputs.iter().enumerate() {
                if i.kind == Kind::Len {
                    self.x[j] = (i.lo + i.hi) / 2.0;
                }
            }
            let w = walk(m, Some(&self.x));
            let p = partials(m, &w);
            let top = self.top_of(&w);
            // sum_j M_kj h_j for every angle k: turns share the links after the later of the two, a swing only its own link
            let mut h_turn = vec![0.0; n + 1];
            let mut swing_at = vec![0.0; n];
            for (k, j) in self.angles.iter().enumerate() {
                let wj = self.wh(*j);
                if wj.turn {
                    h_turn[wj.i] += h[k];
                } else if let Some(sa) = swing_at.get_mut(wj.i) {
                    *sa += h[k];
                }
            }
            let mut before = vec![0.0; n + 1]; // sum h of the turns before step i
            for i in 0..n {
                before[i + 1] = before[i] + h_turn[i];
            }
            let mut later = vec![0.0; n + 1]; // sum over the turns after step i of h x after, plus swings' own
            for i in (0..n).rev() {
                later[i] = later[i + 1]
                    + h_turn[i] * self.after[i + 1]
                    + swing_at[i] * if m.steps[i].turn { 0.0 } else { self.after[i] - self.after[i + 1] };
            }
            let second: Vec<f64> = self
                .angles
                .iter()
                .enumerate()
                .map(|(k, j)| {
                    let wj = self.wh(*j);
                    if wj.turn { before[wj.i + 1] * self.after[wj.i + 1] + later[wj.i + 1] } else { (before[wj.i] + h[k]) * wj.len }
                })
                .collect();
            let g: Vec<f64> = self.angles.iter().map(|j| dot(d, p[*j])).collect();
            // sum_i T_i |dc_i/dk| over the box: the value at the centre, plus what the angles can change it by (never above |k_i|)
            let axis_at: Vec<V3> = self
                .angles
                .iter()
                .map(|j| {
                    let wj = self.wh(*j);
                    match w.steps.get(wj.i) {
                        Some(t) if wj.turn => t.axis,
                        Some(t) => t.b.unwrap_or([f64::NAN; 3]),
                        None => [f64::NAN; 3],
                    }
                })
                .collect();
            let slack: Vec<f64> = self
                .angles
                .iter()
                .enumerate()
                .map(|(k, j)| {
                    let wj = self.wh(*j);
                    let mut sum = 0.0;
                    for i in wj.i..n {
                        let t = &w.steps[i];
                        let s = &m.steps[t.si];
                        let Ok(sj) = usize::try_from(s.j) else {
                            if !wj.turn {
                                break;
                            }
                            continue;
                        };
                        if t.turn {
                            if !wj.turn {
                                break;
                            }
                            continue;
                        }
                        let inp = &m.inputs[sj];
                        let half = (inp.hi - inp.lo) / 2.0;
                        let size = s.k.abs();
                        sum += half * js::min(size, dot(d, cross(axis_at[k], t.w)).abs() + size * (before[i] + swing_at[i]));
                        if !wj.turn {
                            break;
                        }
                    }
                    sum
                })
                .collect();
            let mut moved = false;
            if pass < 4 {
                for k in 0..self.angles.len() {
                    if h[k] > 0.0 && g[k].abs() - slack[k] - second[k] > 0.0 {
                        c[k] += if g[k] > 0.0 { h[k] } else { -h[k] };
                        h[k] = 0.0;
                        moved = true;
                    }
                }
            }
            if moved {
                pass += 1;
                continue;
            }
            let mut u = top;
            let (mut best, mut bw) = (-1i64, 0.0);
            let mut corner = c.clone();
            for k in 0..self.angles.len() {
                let part = h[k] * (g[k].abs() + slack[k]) + h[k] * second[k] / 2.0;
                u += part;
                if part > bw {
                    bw = part;
                    best = i64::try_from(k).unwrap_or(-1);
                }
                corner[k] += if g[k] >= 0.0 { h[k] } else { -h[k] };
            }
            let (r1, r2) = (self.reached(&c), self.reached(&corner));
            self.att = js::max(js::max(self.att, r1), r2);
            return Boxed { u: js::min(u, self.reach), c, h, split: best };
        }
    }
}

/// The largest value d.end can take, between a value that is reached (att) and a bound that cannot be passed (bound). A box is a
/// range per angle (centre c, half width h). The widest contributor is cut in two. `width()` is read at each step (it is the
/// JS's closure over the widest estimate).
fn maximize(m: &Chain, d: V3, mut angles: Vec<usize>, margin: f64, width: &dyn Fn() -> f64) -> Reach {
    let n = m.steps.len();
    let mut after = vec![0.0; n + 1];
    let mut reach = 0.0;
    for i in (0..n).rev() {
        let s = &m.steps[i];
        let mut a = 0.0;
        if !s.turn {
            let inp = usize::try_from(s.j).ok().and_then(|j| m.inputs.get(j));
            let (lo, hi) = inp.map_or((s.fixed, s.fixed), |i| (i.lo, i.hi));
            a = js::max(lo.abs(), hi.abs()) * s.k.abs();
            reach += a;
        }
        after[i] = after[i + 1] + a;
    }
    // rotations about d itself leave every d component alone (a planar chain judged out of its plane): no angle matters then
    let along = |v: V3| dot(d, v).abs() > 1.0 - 1e-12;
    if m.steps.iter().all(|q| if q.turn { (q.j < 0 && q.fixed == 0.0) || along(q.axis) } else { q.sj < 0 || q.swing.is_some_and(along) }) {
        angles.clear();
    }
    let mut where_: Vec<Option<Where>> = vec![None; m.inputs.len()];
    for (i, s) in m.steps.iter().enumerate() {
        if s.turn {
            if let Some(slot) = usize::try_from(s.j).ok().and_then(|j| where_.get_mut(j)) {
                *slot = Some(Where { i, turn: true, len: 0.0 });
            }
        } else if let Ok(sj) = usize::try_from(s.sj) {
            let inp = usize::try_from(s.j).ok().and_then(|j| m.inputs.get(j));
            let (lo, hi) = inp.map_or((s.fixed, s.fixed), |i| (i.lo, i.hi));
            if let Some(slot) = where_.get_mut(sj) {
                *slot = Some(Where { i, turn: false, len: js::max(lo.abs(), hi.abs()) * s.k.abs() });
            }
        }
    }
    let cap = js::min(8000.0, js::max(60.0, (WORK / js::max(1.0, n as f64)).floor())) as usize;
    let mut mx = Maxer { m, d, angles, where_, after, reach, x: m.inputs.iter().map(|i| i.lo).collect(), att: f64::NEG_INFINITY, evals: 0 };
    let mut heap: Vec<Boxed> = Vec::new();
    let (c0, h0): (Vec<f64>, Vec<f64>) = (
        mx.angles.iter().map(|j| (m.inputs[*j].lo + m.inputs[*j].hi) / 2.0).collect(),
        mx.angles.iter().map(|j| (m.inputs[*j].hi - m.inputs[*j].lo) / 2.0).collect(),
    );
    let first = mx.bound(c0, h0);
    heap_push(&mut heap, first);
    while mx.evals < cap {
        let (u, split) = (heap[0].u, heap[0].split);
        if split < 0 || u - mx.att <= margin * width() / 2.0 + 1e-9 * js::max(1.0, mx.att.abs()) {
            break;
        }
        let top_c = heap[0].c.clone();
        let top_h = heap[0].h.clone();
        heap_pop(&mut heap);
        let sp = usize::try_from(split).unwrap_or(0);
        for side in [-1.0, 1.0] {
            let (mut c, mut h) = (top_c.clone(), top_h.clone());
            h[sp] /= 2.0;
            c[sp] += side * h[sp];
            let b = mx.bound(c, h);
            heap_push(&mut heap, b);
        }
    }
    Reach { att: mx.att, bound: js::max(mx.att, heap[0].u) }
}

/// `guaranteedRange` result.
#[derive(Clone, Copy, Debug)]
pub struct Guaranteed {
    pub min: f64,
    pub max: f64,
    pub reached_min: f64,
    pub reached_max: f64,
    /// the slack reached, percent
    pub margin: f64,
    pub capped: bool,
}
impl Guaranteed {
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("min", jv::num(self.min)),
            ("max", jv::num(self.max)),
            ("reachedMin", jv::num(self.reached_min)),
            ("reachedMax", jv::num(self.reached_max)),
            ("margin", jv::num(self.margin)),
            ("capped", self.capped.into()),
        ])
    }
}

/// `guaranteedRange(stack, dir, marginPct)`: a guaranteed range of d.end. A margin that is not a finite number is the default
/// (1 percent); the margin is kept between 0.01 and 50.
pub fn guaranteed_range(stack: &Value, dir: V3, margin_pct: f64) -> Guaranteed {
    let m = chain_model(stack);
    let d = unit(dir);
    let angles: Vec<usize> = m.inputs.iter().enumerate().filter(|(_, i)| i.kind != Kind::Len).map(|(j, _)| j).collect();
    // a first estimate of the width, from the derivatives at the middle of every tolerance
    let mid: Vec<f64> = m.inputs.iter().map(|i| (i.lo + i.hi) / 2.0).collect();
    let mid_walk = walk(&m, Some(&mid));
    let p = partials(&m, &mid_walk);
    let est = 2.0 * m.inputs.iter().enumerate().fold(0.0, |a, (j, i)| a + dot(d, p[j]).abs() * (i.hi - i.lo) / 2.0);
    let margin = js::min(MARGIN_MAX, js::max(MARGIN_MIN, if margin_pct.is_finite() { margin_pct } else { MARGIN_DEF })) / 100.0;
    let widest = std::cell::Cell::new(est);
    let hi = maximize(&m, d, angles.clone(), margin, &|| widest.get());
    widest.set(js::max(est, 2.0 * (hi.att - dot(d, mid_walk.end))));
    let lo = maximize(&m, [-d[0], -d[1], -d[2]], angles, margin, &|| widest.get());
    let pad = 1e-12 * js::max(1.0, js::max(hi.bound.abs(), lo.bound.abs()));
    let (min, max, reached_min, reached_max) = (-lo.bound - pad, hi.bound + pad, -lo.att, hi.att);
    let slack = js::max(0.0, max - reached_max) + js::max(0.0, reached_min - min);
    let reached_pct = if max - min > 1e-9 * js::max(1.0, max.abs()) { slack / (max - min) * 100.0 } else { 0.0 };
    Guaranteed { min, max, reached_min, reached_max, margin: reached_pct, capped: reached_pct > margin * 100.0 + 1e-9 }
}

fn nums3(v: V3) -> Value {
    jv::nums(&v)
}
fn put(o: &mut Value, k: &str, v: Value) {
    jv::set(o, k, v);
}

/// `analyzeChain(stack)`: a chain walked exactly: the end, the mean end, the gap, the inputs and per output direction the
/// effects, shares, RSS, guaranteed range and (with a spec) the verdicts.
pub fn analyze_chain(stack: &Value) -> Value {
    let m = chain_model(stack);
    let nom_end = walk(&m, None).end;
    let mid: Vec<f64> = m.inputs.iter().map(|i| (i.lo + i.hi) / 2.0).collect();
    let w = walk(&m, Some(&mid));
    let p = partials(&m, &w);
    let mut outs: Vec<Value> = jv::arr(stack.get("outputs"))
        .iter()
        .filter(|o| !jv::is_str(o.get("id"), "gap"))
        .map(|o| {
            let mut o = o.clone();
            let d = nums3(unit(v3(o.get("dir"))));
            put(&mut o, "dir", d);
            o
        })
        .collect();
    for (k, dir) in [("x", [1.0, 0.0, 0.0]), ("y", [0.0, 1.0, 0.0]), ("z", [0.0, 0.0, 1.0])] {
        if !outs.iter().any(|o| dot(v3(o.get("dir")), dir) > 1.0 - 1e-12) {
            outs.push(jv::obj(vec![
                ("id", format!("e{k}").into()),
                ("name", k.to_uppercase().into()),
                ("dir", nums3(dir)),
                ("spec", Value::Null),
            ]));
        }
    }
    let l = js::hypot3(nom_end[0], nom_end[1], nom_end[2]);
    if l > 1e-9 {
        outs.push(jv::obj(vec![
            ("id", "gap".into()),
            ("name", "gap".into()),
            ("dir", nums3([nom_end[0] / l, nom_end[1] / l, nom_end[2] / l])),
            ("spec", Value::Null),
            ("resultant", true.into()),
        ]));
    }
    let ts: Vec<f64> = m.inputs.iter().map(|i| if i.kind == Kind::Len { (i.hi - i.lo) / 2.0 } else { (i.hi - i.lo) / 2.0 / RAD }).collect();
    let inputs: Vec<Value> = m
        .inputs
        .iter()
        .zip(&ts)
        .map(|(i, t)| jv::obj(vec![("kind", i.kind.name().into()), ("link", i.link.clone()), ("t", jv::num(*t))]))
        .collect();
    let outputs: Vec<Value> = outs
        .iter()
        .map(|o| {
            let dir = v3(o.get("dir"));
            let effects: Vec<f64> =
                m.inputs.iter().enumerate().map(|(j, i)| dot(dir, p[j]) * if i.kind == Kind::Len { 1.0 } else { RAD }).collect();
            let parts: Vec<f64> = effects.iter().zip(&ts).map(|(e, t)| (e * t) * (e * t)).collect();
            let ss = parts.iter().fold(0.0, |a, b| a + b);
            let lin = effects.iter().zip(&ts).fold(0.0, |a, (e, t)| a + e.abs() * t);
            let mean = dot(dir, w.end);
            let tol = js::sqrt(ss);
            let g = guaranteed_range(stack, dir, nv(stack.get("margin")));
            let mut res = jv::obj(vec![
                ("id", o.get("id").cloned().unwrap_or(Value::Null)),
                ("name", o.get("name").cloned().unwrap_or(Value::Null)),
                ("dir", nums3(dir)),
                ("nominal", jv::num(dot(dir, nom_end))),
                ("mean", jv::num(mean)),
                (
                    "rss",
                    jv::obj(vec![
                        ("tol", jv::num(tol)),
                        ("sigma", jv::num(tol / 3.0)),
                        ("min", jv::num(mean - tol)),
                        ("max", jv::num(mean + tol)),
                    ]),
                ),
                ("guaranteed", g.to_json()),
                ("effects", jv::nums(&effects)),
                ("shares", jv::nums(&parts.iter().map(|p| if ss > 1e-20 { p / ss } else { 0.0 }).collect::<Vec<_>>())),
                (
                    "linShares",
                    jv::nums(&effects.iter().zip(&ts).map(|(e, t)| if lin > 0.0 { e.abs() * t / lin } else { 0.0 }).collect::<Vec<_>>()),
                ),
            ]);
            if let Some(sp) = o.get("spec").filter(|s| jv::truthy(Some(s))) {
                let (smin, smax) = (jv::finite(sp.get("min")), jv::finite(sp.get("max")));
                if smin.is_some() || smax.is_some() {
                    let lo = smin.unwrap_or(f64::NEG_INFINITY);
                    let hi = smax.unwrap_or(f64::INFINITY);
                    let sigma = tol / 3.0;
                    let below = if lo.is_finite() {
                        if sigma > 0.0 {
                            normal_tail((mean - lo) / sigma)
                        } else if mean < lo {
                            1.0
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    let above = if hi.is_finite() {
                        if sigma > 0.0 {
                            normal_tail((hi - mean) / sigma)
                        } else if mean > hi {
                            1.0
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    let spec = jv::obj(vec![
                        ("min", jv::num(lo)),
                        ("max", jv::num(hi)),
                        ("wcOk", (g.min >= lo - 1e-9 && g.max <= hi + 1e-9).into()),
                        ("wcOut", (g.reached_min < lo - 1e-9 || g.reached_max > hi + 1e-9).into()),
                        ("rssOk", (mean - tol >= lo - 1e-12 && mean + tol <= hi + 1e-12).into()),
                        ("below", jv::num(below)),
                        ("above", jv::num(above)),
                        ("ppm", jv::num((below + above) * 1e6)),
                    ]);
                    put(&mut res, "spec", spec);
                }
            }
            res
        })
        .collect();
    jv::obj(vec![
        ("end", nums3(nom_end)),
        ("meanEnd", nums3(w.end)),
        ("gap", nums3(nom_end)),
        ("gapLength", jv::num(l)),
        ("inputs", Value::Array(inputs)),
        ("outputs", Value::Array(outputs)),
    ])
}

/// `turnResult(stack)`: analyzeVector's shape for a chain with turns: worst case = the guaranteed range, rows by input.
pub fn turn_result(stack: &Value) -> Value {
    let c = analyze_chain(stack);
    let inputs = jv::arr(c.get("inputs")).to_vec();
    let outputs: Vec<Value> = jv::arr(c.get("outputs"))
        .iter()
        .map(|o| {
            let (effects, shares, lin) = (jv::arr(o.get("effects")), jv::arr(o.get("shares")), jv::arr(o.get("linShares")));
            struct Row {
                v: Value,
                rss: f64,
                wc: f64,
            }
            let mut rows: Vec<Row> = Vec::new();
            for (j, i) in inputs.iter().enumerate() {
                let mut link = i.get("link").cloned().unwrap_or(Value::Null);
                if jv::is_str(i.get("kind"), "swing") {
                    let id = format!("{}a", js::str_of(link.get("id")));
                    put(&mut link, "id", id.into());
                }
                let (rss, wc) = (nv(shares.get(j)), nv(lin.get(j)));
                rows.push(Row {
                    v: jv::obj(vec![
                        ("link", link),
                        ("kind", i.get("kind").cloned().unwrap_or(Value::Null)),
                        ("a", effects.get(j).cloned().unwrap_or(Value::Null)),
                        ("t", i.get("t").cloned().unwrap_or(Value::Null)),
                        ("rssShare", shares.get(j).cloned().unwrap_or(Value::Null)),
                        ("wcShare", lin.get(j).cloned().unwrap_or(Value::Null)),
                    ]),
                    rss,
                    wc,
                });
            }
            // a stable sort by `y.rssShare - x.rssShare || y.wcShare - x.wcShare`
            let cmp = |x: &Row, y: &Row| {
                let a = y.rss - x.rss;
                if a != 0.0 && !a.is_nan() { a } else { y.wc - x.wc }
            };
            for i in 1..rows.len() {
                let mut j = i;
                while j > 0 && cmp(&rows[j - 1], &rows[j]) > 0.0 {
                    rows.swap(j - 1, j);
                    j -= 1;
                }
            }
            let rows: Vec<Value> = rows
                .into_iter()
                .enumerate()
                .map(|(i, mut r)| {
                    put(&mut r.v, "rank", jv::unum(i + 1));
                    r.v
                })
                .collect();
            let g = o.get("guaranteed");
            let (gmin, gmax) = (nv(g.and_then(|g| g.get("min"))), nv(g.and_then(|g| g.get("max"))));
            let mut out = o.clone();
            put(&mut out, "wc", jv::obj(vec![("tol", jv::num((gmax - gmin) / 2.0)), ("min", jv::num(gmin)), ("max", jv::num(gmax))]));
            put(&mut out, "rows", Value::Array(rows));
            out
        })
        .collect();
    jv::obj(vec![
        ("turns", true.into()),
        ("end", c.get("end").cloned().unwrap_or(Value::Null)),
        ("gap", c.get("gap").cloned().unwrap_or(Value::Null)),
        ("gapLength", c.get("gapLength").cloned().unwrap_or(Value::Null)),
        ("inputs", Value::Array(inputs)),
        ("outputs", Value::Array(outputs)),
    ])
}

/// `inputTable(stack, vres)`: every input of a vector result with its effect (mm per mm, or mm per degree) and share for every output.
pub fn input_table(stack: &Value, vres: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for l in jv::arr(stack.get("links")) {
        let swings = l.get("ang").is_some_and(|a| jv::truthy(Some(a)) && (jv::truthy(a.get("up")) || jv::truthy(a.get("lo"))));
        let kinds: Vec<&str> = if jv::truthy(l.get("turn")) {
            vec!["turn"]
        } else if swings {
            vec!["len", "swing"]
        } else {
            vec!["len"]
        };
        for kind in kinds {
            let id = if kind == "swing" { format!("{}a", js::str_of(l.get("id"))) } else { js::str_of(l.get("id")) };
            let per: Vec<Value> = jv::arr(vres.get("outputs"))
                .iter()
                .map(|o| {
                    let Some(r) = jv::arr(o.get("rows")).iter().find(|q| js::str_of(q.get("link").and_then(|k| k.get("id"))) == id) else {
                        return jv::obj(vec![("effect", Value::Null), ("share", 0.into())]);
                    };
                    let mut effect = nv(r.get("a"));
                    if !jv::truthy(vres.get("turns")) && kind == "swing" {
                        // the old swing link: its range in mm along d, per degree
                        let sg = if nv(l.get("sign")) < 0.0 { -1.0 } else { 1.0 };
                        let u0 = unit(if jv::truthy(l.get("dir")) { v3(l.get("dir")) } else { [1.0, 0.0, 0.0] });
                        let u = [u0[0] * sg, u0[1] * sg, u0[2] * sg];
                        let ax = l.get("ang").and_then(|a| a.get("axis"));
                        let w = cross(unit(if jv::truthy(ax) { v3(ax) } else { [0.0, 0.0, 1.0] }), u);
                        effect = nv(l.get("nominal")) * dot(w, v3(o.get("dir"))) * RAD;
                    }
                    jv::obj(vec![("effect", jv::num(effect)), ("share", r.get("rssShare").cloned().unwrap_or(Value::Null))])
                })
                .collect();
            let tt = |a: Option<&Value>, k1: &str, k2: &str| (nv(a.and_then(|a| a.get(k1))) - nv(a.and_then(|a| a.get(k2)))) / 2.0;
            let t = match kind {
                "turn" => tt(l.get("turn"), "up", "lo"),
                "swing" => tt(l.get("ang"), "up", "lo"),
                _ => tt(Some(l), "up", "lo"),
            };
            out.push(jv::obj(vec![
                ("link", l.clone()),
                ("kind", kind.into()),
                ("id", id.into()),
                ("t", jv::num(t)),
                ("per", Value::Array(per)),
            ]));
        }
    }
    out
}

/// `unturn(stack, linkId, v)`: the turns ahead of a link at their nominal angles, as a matrix: the card turns a picked normal back
/// into the link's own frame.
pub fn unturn(stack: &Value, link_id: &str, v: V3) -> V3 {
    let mut r = IDENT;
    for l in jv::arr(stack.get("links")) {
        if jv::is_str(l.get("id"), link_id) {
            break;
        }
        if let Some(t) = l.get("turn").filter(|t| jv::truthy(Some(t))) {
            r = mm(&r, &rot(unit(v3(t.get("axis"))), nv(t.get("angle")) * RAD));
        }
    }
    let q = [r[0] * v[0] + r[3] * v[1] + r[6] * v[2], r[1] * v[0] + r[4] * v[1] + r[7] * v[2], r[2] * v[0] + r[5] * v[1] + r[8] * v[2]];
    unit(q.map(|x| js::round(x * 1e12) / 1e12))
}
