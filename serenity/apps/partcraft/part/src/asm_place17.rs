//! assembly.js (0.17.0), the placing stack: a joint's values by type, the frames of its ends, the tree walk that places the parts,
//! the loop solver (damped Newton over the free values of the joints on loops), the incremental placing and `placeAll`. DOM-free.
//! An assembly is JSON like the file's own (`asm`), the builds a JSON object part id -> build (the JS `Map`), the world a `World`.

use crate::asm_couple as ac;
use crate::asm_frames as af;
use crate::asm_from as afr;
use crate::asm_groups as ag;
use crate::asm_mate as am;
use crate::asm_out as ao;
use crate::asm_params_read as apr;
use crate::asm_rows as ar;
use crate::asm_tangent as tan;
use crate::asm_unload as au;
use crate::asm_world::{OMap, World};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::vec::{self as v, M4};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const LOOP_MAX_ITER: usize = 60;
pub const LOOP_FIRST_TRY: usize = 12;
pub const IDENT: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// 180 degrees about X: B faces A.
pub const FLIP: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// Values by joint id and key (the JS `Map(id -> { key: value })`), sorted by id.
pub type Vals = BTreeMap<String, BTreeMap<String, f64>>;

fn or0(x: Option<&Value>) -> f64 {
    afr::or0(x)
}

/// `flipOf(j)`: the turn between the two mate frames.
pub fn flip_of(j: &Value) -> M4 {
    if jv::truthy(j.get("level")) { IDENT } else { FLIP }
}

fn unit_is_deg(k: &str) -> bool {
    matches!(k, "angle" | "tiltX" | "tiltY" | "slotDir" | "roll" | "swing" | "around" | "rise")
}

/// `limitOf(j, key)`: the limits on one of the joint's values (min, max) or None; the one-value shape applies to the first.
pub fn limit_of(j: &Value, key: Option<&str>) -> Option<(f64, f64)> {
    let dof = ar::dof_of(j);
    let key = match key {
        Some(k) => k.to_string(),
        None => dof.first()?.clone(),
    };
    let l = j.get("limits").filter(|l| jv::truthy(Some(l)))?;
    if !dof.contains(&key) {
        return None;
    }
    if l.get("min").is_some_and(Value::is_number) {
        return if dof.first() == Some(&key) {
            Some((jv::as_num(l.get("min"))?, jv::as_num(l.get("max")).unwrap_or(f64::NAN)))
        } else {
            None
        };
    }
    let lk = l.get(&key).filter(|x| jv::truthy(Some(x)) && x.get("min").is_some_and(Value::is_number))?;
    Some((jv::as_num(lk.get("min"))?, jv::as_num(lk.get("max")).unwrap_or(f64::NAN)))
}

/// `jointValue(j, key)`: a joint's value, held inside its limits when it is one the joint lets move (default: the first).
pub fn joint_value(j: &Value, key: Option<&str>) -> f64 {
    let first = ar::dof_of(j).first().cloned();
    let key = key.map(str::to_string).or(first).unwrap_or_else(|| "angle".to_string());
    let val = or0(j.get(&key));
    match limit_of(j, Some(&key)) {
        Some((lo, hi)) => js::max(lo, js::min(hi, val)),
        None => val,
    }
}

/// `jointMotion(j)`: the motion of B's frame in A's (after the flip), from the joint's values.
pub fn joint_motion(j: &Value) -> M4 {
    let dof = ar::dof_of(j);
    let val = |k: &str| if dof.iter().any(|d| d == k) { joint_value(j, Some(k)) } else { or0(j.get(k)) };
    let rz = |deg: f64| v::rotation_about([0.0; 3], [0.0, 0.0, 1.0], deg);
    match jv::s(j, "type") {
        "planar" => {
            let t3 = if ar::centered_faces(j) { [0.0; 3] } else { [val("dx"), val("dy"), 0.0] };
            v::mat_mul(&v::translation(t3), &rz(val("angle")))
        }
        "ball" => v::mat_mul(
            &v::rotation_about([0.0; 3], [1.0, 0.0, 0.0], val("tiltX")),
            &v::mat_mul(&v::rotation_about([0.0; 3], [0.0, 1.0, 0.0], val("tiltY")), &rz(val("angle"))),
        ),
        "pinslot" => {
            let d = or0(j.get("slotDir")) * core::f64::consts::PI / 180.0;
            let s = val("slide");
            v::mat_mul(&v::translation([s * js::cos(d), s * js::sin(d), 0.0]), &rz(val("angle")))
        }
        _ => v::mat_mul(&v::translation([or0(j.get("ox")), or0(j.get("oy")), val("offset")]), &rz(val("angle"))),
    }
}

fn m4_of(x: Option<&Value>) -> M4 {
    let mut m = [0.0; 16];
    for (k, e) in jv::arr(x).iter().enumerate().take(16) {
        m[k] = jv::as_num(Some(e)).unwrap_or(f64::NAN);
    }
    m
}
fn place_of(i: &Value) -> M4 {
    m4_of(i.get("place"))
}
fn place_key(i: &Value) -> String {
    jv::arr(i.get("place"))
        .iter()
        .map(|x| jv::as_num(Some(x)).map_or_else(|| js::string_of(Some(x)), js::num_str))
        .collect::<Vec<_>>()
        .join(",")
}

/// `instanceOf(asm, id)`: the instance with the id (of two alike, the later one: the JS keeps a `Map`).
pub fn instance_of<'a>(asm: &'a Value, id: &str) -> Option<&'a Value> {
    jv::arr(asm.get("instances")).iter().rev().find(|i| jv::is_str(i.get("id"), id))
}

/// `endFrame(asm, builds, end)`: the mate frame of one end of a joint in its part's coordinates. Err in words.
pub fn end_frame(asm: &Value, builds: &Value, end: &Value) -> Result<M4, String> {
    let inst = instance_of(asm, &js::string_of(end.get("inst")));
    let p = inst.and_then(|i| asm.get("parts").and_then(|ps| ps.get(js::str_of(i.get("part"))))).filter(|p| jv::truthy(Some(p)));
    let (Some(inst), Some(p)) = (inst, p) else { return Err(t("model.assembly.joint_part_gone", &[])) };
    am::mate_frame(end, builds.get(js::str_of(inst.get("part"))).filter(|b| jv::truthy(Some(b))), p.get("part").unwrap_or(&Value::Null))
}

/// What a joint's end frames are: two mate frames (`fa`, and `k` = FLIP . FB^-1), or the surfaces of a Tangent joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameSet {
    Pair { fa: M4, k: M4 },
    Tangent(tan::Geo),
}

/// `tangentGeometry(asm, builds, j)`: the two surfaces of a tangent joint, read from the built parts now.
pub fn tangent_geometry(asm: &Value, builds: &Value, j: &Value) -> Result<tan::Geo, String> {
    let mut ends: Vec<(Value, Value)> = Vec::new();
    for key in ["a", "b"] {
        let end = j.get(key).unwrap_or(&Value::Null);
        let inst = instance_of(asm, &js::string_of(end.get("inst")));
        let p = inst.and_then(|i| asm.get("parts").and_then(|ps| ps.get(js::str_of(i.get("part"))))).filter(|p| jv::truthy(Some(p)));
        let (Some(inst), Some(p)) = (inst, p) else { return Err(t("model.assembly.joint_part_gone", &[])) };
        let Some(build) = builds.get(js::str_of(inst.get("part"))).filter(|b| jv::truthy(Some(b))) else {
            return Err(t("asm.tangent.err.face_gone", &[]));
        };
        ends.push((build.clone(), p.get("part").cloned().unwrap_or(Value::Null)));
    }
    let round = j.get("b").and_then(|b| b.get("plane")).is_some_and(|p| jv::is_str(p.get("kind"), "round"));
    let plane = if round { None } else { Some(am::mate_frame(j.get("b").unwrap_or(&Value::Null), Some(&ends[1].0), &ends[1].1)?) };
    tan::geometry(j, Some(&ends[0].0), Some(&ends[1].0), plane.as_ref())
}

fn tangent_pose(g: &tan::Geo, j: &Value) -> M4 {
    let dof = ar::dof_of(j);
    tan::pose(g, j, &|k| if dof.iter().any(|d| d == k) { joint_value(j, Some(k)) } else { or0(j.get(k)) })
}

fn with_over(j: &Value, over: Option<&BTreeMap<String, f64>>) -> Value {
    let mut o = j.clone();
    if let Some(over) = over {
        for (k, x) in over {
            jv::set(&mut o, k, jv::num(*x));
        }
    }
    o
}

/// `chainOf(j, FA, K, over)`: B's world transform from A's through a joint (values from `over` when given).
pub fn chain_of(j: &Value, fr: &FrameSet, over: Option<&BTreeMap<String, f64>>) -> M4 {
    let jj = with_over(j, over);
    match fr {
        FrameSet::Tangent(g) => crate::asm::rigid_inverse(&tangent_pose(g, &jj)),
        FrameSet::Pair { fa, k } => v::mat_mul(fa, &v::mat_mul(&joint_motion(&jj), k)),
    }
}

/// `jointChain(asm, builds, j)` (MW.854): B's place in A's coordinates through one joint, as a function of its values. Err when a
/// face is gone.
pub fn joint_chain(asm: &Value, builds: &Value, j: &Value) -> Result<FrameSet, String> {
    if jv::is_str(j.get("type"), "tangent") {
        return Ok(FrameSet::Tangent(tangent_geometry(asm, builds, j)?));
    }
    let fa = end_frame(asm, builds, j.get("a").unwrap_or(&Value::Null))?;
    let fb = end_frame(asm, builds, j.get("b").unwrap_or(&Value::Null))?;
    Ok(FrameSet::Pair { fa, k: v::mat_mul(&flip_of(j), &crate::asm::rigid_inverse(&fb)) })
}

/// `tangentStart(asm, builds, world, a, b, { inside })` (MW.82): what a new tangent joint of end a (round) on end b starts with.
pub fn tangent_start(asm: &Value, builds: &Value, world: &World, a: &Value, b: &Value, inside: bool) -> Result<Value, String> {
    if !a.get("plane").is_some_and(|p| jv::is_str(p.get("kind"), "round")) {
        return Err(t("asm.tangent.err.round_first", &[]));
    }
    if jv::strict_eq(a.get("inst"), b.get("inst")) {
        return Err(t("model.assembly.joint_two_parts", &[]));
    }
    let probe = jv::obj(vec![("a", a.clone()), ("b", b.clone()), ("inside", inside.into())]);
    let g = tangent_geometry(asm, builds, &probe)?;
    let at = |end: &Value| -> M4 {
        let id = js::string_of(end.get("inst"));
        world.get(&id).copied().unwrap_or_else(|| instance_of(asm, &id).map(place_of).unwrap_or([f64::NAN; 16]))
    };
    let near = tan::nearest(&g, &v::mat_mul(&crate::asm::rigid_inverse(&at(b)), &at(a)));
    let mut out = near;
    jv::set(&mut out, "pair", g.pair.into());
    jv::set(&mut out, "inside", g.inside.into());
    Ok(out)
}

// ---------------------------------------------------------------- the walk

/// One entry of the tree the walk made: how a part was placed.
#[derive(Clone, Debug, PartialEq)]
pub struct UpE {
    pub joint: String,
    pub parent: String,
    /// A sub-assembly's rigid tie: the placement of the child in the parent's coordinates.
    pub rel: Option<M4>,
}

/// A loop-closing joint of a walk: where the loop puts its B end and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Closing {
    pub joint: Value,
    pub want: M4,
    pub have: M4,
    pub off: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Walked {
    pub world: World,
    pub closing: Vec<Closing>,
    pub up: OMap<UpE>,
    pub adrift: HashSet<String>,
}

fn vals_value(vals: &Vals) -> Value {
    let mut o = jv::obj(vec![]);
    for (id, m) in vals {
        let mut inner = jv::obj(vec![]);
        for (k, x) in m {
            jv::set(&mut inner, k, jv::num(*x));
        }
        jv::set(&mut o, id, inner);
    }
    o
}
fn value_vals(x: &Value) -> Vals {
    let mut out = Vals::new();
    if let Some(o) = x.as_object() {
        for (id, inner) in o {
            let mut m = BTreeMap::new();
            if let Some(i) = inner.as_object() {
                for (k, n) in i {
                    m.insert(k.clone(), jv::as_num(Some(n)).unwrap_or(f64::NAN));
                }
            }
            out.insert(id.clone(), m);
        }
    }
    out
}

fn measure_off(want: &M4, have: &M4) -> f64 {
    let mut off = 0.0;
    for k in 0..15 {
        if k % 4 != 3 {
            off = js::max(off, (want[k] - have[k]).abs() * if k >= 12 { 1.0 } else { 100.0 });
        }
    }
    off
}

struct WalkState<'a> {
    asm: &'a Value,
    joints: &'a [Value],
    frames: &'a HashMap<String, FrameSet>,
    ties: Vec<Value>,
    vals: Option<Vals>,
    measure: bool,
    world: World,
    up: OMap<UpE>,
    done: HashSet<String>,
    closing: Vec<Closing>,
    adrift: HashSet<String>,
    seeded: bool,
}

impl WalkState<'_> {
    fn spread(&mut self) {
        let mut grew = true;
        while grew {
            grew = false;
            for j in self.joints {
                let id = js::string_of(j.get("id"));
                if self.done.contains(&id) || (self.seeded && !jv::truthy(j.get("sub"))) {
                    continue;
                }
                let (ia, ib) =
                    (js::string_of(j.get("a").and_then(|e| e.get("inst"))), js::string_of(j.get("b").and_then(|e| e.get("inst"))));
                let (ha, hb) = (self.world.has(&ia), self.world.has(&ib));
                if !ha && !hb {
                    continue;
                }
                self.done.insert(id.clone());
                let Some(fr) = self.frames.get(&id) else { continue };
                let chain = chain_of(j, fr, self.vals.as_ref().and_then(|v| v.get(&id)));
                let inv = |m: &M4| crate::asm::rigid_inverse(m);
                if ha && !hb {
                    let m = v::mat_mul(self.world.get(&ia).unwrap_or(&IDENT), &chain);
                    self.world.set(&ib, m);
                    self.up.set(&ib, UpE { joint: id.clone(), parent: ia.clone(), rel: None });
                    if self.seeded {
                        self.adrift.insert(ib.clone());
                    }
                    grew = true;
                } else if hb && !ha {
                    let m = v::mat_mul(self.world.get(&ib).unwrap_or(&IDENT), &inv(&chain));
                    self.world.set(&ia, m);
                    self.up.set(&ia, UpE { joint: id.clone(), parent: ib.clone(), rel: None });
                    if self.seeded {
                        self.adrift.insert(ia.clone());
                    }
                    grew = true;
                } else {
                    let want = v::mat_mul(self.world.get(&ia).unwrap_or(&IDENT), &chain);
                    let have = self.world.get(&ib).copied().unwrap_or(IDENT);
                    let off = self.measure.then(|| measure_off(&want, &have));
                    self.closing.push(Closing { joint: j.clone(), want, have, off });
                }
            }
            for x in &self.ties {
                let xid = js::string_of(x.get("id"));
                if self.done.contains(&xid) {
                    continue;
                }
                let (xa, xb) = (js::string_of(x.get("a")), js::string_of(x.get("b")));
                let (ha, hb) = (self.world.has(&xa), self.world.has(&xb));
                if !ha && !hb {
                    continue;
                }
                self.done.insert(xid.clone());
                let rel = m4_of(x.get("rel"));
                if ha && hb {
                    let want = v::mat_mul(self.world.get(&xa).unwrap_or(&IDENT), &rel);
                    let have = self.world.get(&xb).copied().unwrap_or(IDENT);
                    let name = match x.get("name") {
                        Some(n) if !n.is_null() => n.clone(),
                        _ => crate::asm_sub::sub_by_id(self.asm, &js::string_of(x.get("sub")))
                            .and_then(|s| s.get("name"))
                            .cloned()
                            .unwrap_or(Value::Null),
                    };
                    let joint = jv::obj(vec![
                        ("id", xid.as_str().into()),
                        ("name", name),
                        ("a", jv::obj(vec![("inst", xa.as_str().into())])),
                        ("b", jv::obj(vec![("inst", xb.as_str().into())])),
                    ]);
                    let off = self.measure.then(|| measure_off(&want, &have));
                    self.closing.push(Closing { joint, want, have, off });
                    continue;
                }
                let (parent, child, r) = if ha { (xa, xb, rel) } else { (xb, xa, crate::asm::rigid_inverse(&rel)) };
                let m = v::mat_mul(self.world.get(&parent).unwrap_or(&IDENT), &r);
                self.world.set(&child, m);
                self.up.set(&child, UpE { joint: xid.clone(), parent, rel: Some(r) });
                if self.seeded {
                    self.adrift.insert(child);
                }
                grew = true;
            }
        }
    }
}

/// `walk(asm, joints, frames, vals, measure)`: every joint in order places the end not yet placed from the one that is; a joint whose
/// ends are both placed closes a loop (measured when `measure`). A sub-assembly's rigid ties place like joints without values, and
/// coupled values follow their drivers. A sub-assembly nothing joins to the grounded part is then walked from its own first part.
pub fn walk(asm: &Value, joints: &[Value], frames: &HashMap<String, FrameSet>, vals: Option<&Vals>, measure: bool) -> Walked {
    let mut vals = vals.cloned();
    let ground = jv::arr(asm.get("instances")).first();
    let mut world = World::new();
    if let Some(g) = ground {
        world.set(&js::string_of(g.get("id")), place_of(g));
    }
    if !jv::arr(asm.get("couplings")).is_empty() {
        let cv = ac::coupled_values(asm, vals.as_ref().map(vals_value).as_ref());
        let cv = value_vals(&cv);
        if !cv.is_empty() {
            let mut nv = vals.take().unwrap_or_default();
            for (id, o) in cv {
                let e = nv.entry(id).or_default();
                for (k, x) in o {
                    e.insert(k, x);
                }
            }
            vals = Some(nv);
        }
    }
    let mut st = WalkState {
        asm,
        joints,
        frames,
        ties: ag::held_ties(asm),
        vals,
        measure,
        world,
        up: OMap::new(),
        done: HashSet::new(),
        closing: Vec::new(),
        adrift: HashSet::new(),
        seeded: false,
    };
    st.spread();
    for g in jv::arr(asm.get("subs")) {
        let root = js::string_of(g.get("root"));
        if jv::truthy(g.get("parent")) || st.world.has(&root) {
            continue;
        }
        let Some(r) = instance_of(asm, &root) else { continue };
        st.seeded = true;
        st.world.set(&root, place_of(r));
        st.adrift.insert(root);
        st.spread();
    }
    Walked { world: st.world, closing: st.closing, up: st.up, adrift: st.adrift }
}

fn up_map(up: &OMap<UpE>) -> ar::Up {
    up.iter().map(|(k, u)| (k.clone(), (u.joint.clone(), Some(u.parent.clone())))).collect()
}

// ---------------------------------------------------------------- the loop solver

/// What `solveLoops` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Loops17 {
    pub status: &'static str,
    pub closed: bool,
    pub mobility: usize,
    pub redundant: usize,
    pub conflicts: Vec<String>,
    pub joints: OMap<&'static str>,
    pub values: Vals,
    pub unknowns: usize,
    pub equations: usize,
    pub iterations: usize,
}

struct Var {
    ji: usize,
    id: String,
    k: String,
    sc: f64,
    lo: f64,
    hi: f64,
}

struct Ctx<'a> {
    asm: &'a Value,
    joints: &'a [Value],
    frames: &'a HashMap<String, FrameSet>,
    vars: Vec<Var>,
    fixed: Vals,
    l: f64,
}

struct Resid {
    r: Vec<f64>,
    closing: Vec<Closing>,
}

impl Ctx<'_> {
    fn vals_of(&self, xx: &[f64]) -> Vals {
        let mut m = self.fixed.clone();
        for (i, v) in self.vars.iter().enumerate() {
            if let Some(o) = m.get_mut(&v.id) {
                o.insert(v.k.clone(), xx[i] / v.sc);
            }
        }
        m
    }
    fn resid(&self, xx: &[f64], k: usize) -> Resid {
        let w = walk(self.asm, self.joints, self.frames, Some(&self.vals_of(xx)), false);
        let mut r = Vec::new();
        for c in w.closing.iter().take(k) {
            let d = v::mat_mul(&crate::asm::rigid_inverse(&c.have), &c.want);
            let w3 = ar::rot_vec(&d);
            r.extend([d[12], d[13], d[14], w3[0] * self.l, w3[1] * self.l, w3[2] * self.l]);
        }
        Resid { r, closing: w.closing }
    }
    fn clamp(&self, xx: &mut [f64]) {
        for (i, v) in self.vars.iter().enumerate() {
            xx[i] = js::max(v.lo * v.sc, js::min(v.hi * v.sc, xx[i]));
        }
    }
    /// Central differences over the unknowns `cols` (one column per entry).
    fn jac(&self, xx: &[f64], r0: &[f64], k: usize, cols: &[usize]) -> Vec<Vec<f64>> {
        let h = 1e-6 * js::max(1.0, self.l);
        let mut jm: Vec<Vec<f64>> = r0.iter().map(|_| vec![0.0; cols.len()]).collect();
        for (c, &i) in cols.iter().enumerate() {
            let (mut xp, mut xm) = (xx.to_vec(), xx.to_vec());
            xp[i] += h;
            xm[i] -= h;
            let rp = self.resid(&xp, k).r;
            let rm = self.resid(&xm, k).r;
            for q in 0..r0.len() {
                jm[q][c] = (rp.get(q).copied().unwrap_or(f64::NAN) - rm.get(q).copied().unwrap_or(f64::NAN)) / (2.0 * h);
            }
        }
        jm
    }
    fn newton(&self, x0: &[f64], k: usize, cap: usize, cols: &[usize], tol: f64) -> (Vec<f64>, Resid, usize) {
        let mut xs = x0.to_vec();
        let mut cur = self.resid(&xs, k);
        let mut it = 0usize;
        let mut mu = 1e-9;
        let n = cols.len();
        while it < cap && n > 0 && worst(&cur.r) > tol {
            it += 1;
            let jm = self.jac(&xs, &cur.r, k, cols);
            let m = cur.r.len();
            let wide = m > n;
            let sz = if wide { n } else { m };
            let mut a = vec![vec![0.0f64; sz]; sz];
            for p in 0..sz {
                for q in 0..=p {
                    let mut s2 = 0.0;
                    if wide {
                        for row in jm.iter().take(m) {
                            s2 += row[p] * row[q];
                        }
                    } else {
                        for c in 0..n {
                            s2 += jm[p][c] * jm[q][c];
                        }
                    }
                    a[p][q] = s2;
                    a[q][p] = s2;
                }
            }
            let g: Vec<f64> = if wide {
                (0..n)
                    .map(|c| {
                        let mut s2 = 0.0;
                        for q in 0..m {
                            s2 -= jm[q][c] * cur.r[q];
                        }
                        s2
                    })
                    .collect()
            } else {
                cur.r.iter().map(|x| -x).collect()
            };
            let mut peak = 0.0;
            for (p, row) in a.iter().enumerate() {
                peak = js::max(peak, row[p]);
            }
            let mut improved = false;
            let mut tries = 0;
            while tries < 12 && !improved {
                tries += 1;
                let am_: Vec<Vec<f64>> = (0..sz)
                    .map(|p| (0..sz).map(|q| a[p][q] + if p == q { mu * (a[p][p] + 1e-9 * peak) + 1e-15 } else { 0.0 }).collect())
                    .collect();
                let y = v::solve_dense(&am_, &g);
                let Some(y) = y.filter(|y| y.iter().all(|x| x.is_finite())) else {
                    mu = js::max(mu * 100.0, 1e-9);
                    continue;
                };
                let dx = if wide {
                    y
                } else {
                    let mut d = vec![0.0; n];
                    for (c, slot) in d.iter_mut().enumerate() {
                        let mut s2 = 0.0;
                        for (p, yy) in y.iter().enumerate().take(m) {
                            s2 += jm[p][c] * yy;
                        }
                        *slot = s2;
                    }
                    d
                };
                let mut alpha = 1.0;
                for _ in 0..16 {
                    let mut xn = xs.clone();
                    for (c, &i) in cols.iter().enumerate() {
                        xn[i] += alpha * dx[c];
                    }
                    self.clamp(&mut xn);
                    let rn = self.resid(&xn, k);
                    if norm2(&rn.r) < norm2(&cur.r) {
                        for &i in cols {
                            xs[i] = xn[i];
                        }
                        cur = rn;
                        improved = true;
                        break;
                    }
                    alpha /= 2.0;
                }
                if improved {
                    mu = js::max(mu / 10.0, 1e-12);
                } else {
                    mu = js::max(mu * 100.0, 1e-9);
                }
            }
            if !improved {
                break;
            }
        }
        (xs, cur, it)
    }
}

fn norm2(r: &[f64]) -> f64 {
    r.iter().fold(0.0, |s, v| s + v * v)
}
fn worst(r: &[f64]) -> f64 {
    r.iter().fold(0.0, |s, v| js::max(s, v.abs()))
}

/// `withCoupled(asm, values)`: a solve's values with the coupled ones worked out from them.
pub fn with_coupled(asm: &Value, values: &mut Vals) {
    if !jv::arr(asm.get("couplings")).is_empty() {
        let cv = value_vals(&ac::coupled_values(asm, Some(&vals_value(values))));
        for (id, o) in cv {
            if let Some(e) = values.get_mut(&id) {
                for (k, x) in o {
                    e.insert(k, x);
                }
            }
        }
    }
}

/// `solveLoops(asm, builds, joints, frames, { hold, start })`: close every loop. The free values of the joints on loops are the
/// unknowns (less those in `hold`), each loop-closing joint gives six equations; damped Newton with the least-norm step; values stay
/// inside their limits. Analysis at the answer: rank, mobility, each unknown determined or free; a loop that does not close is a
/// conflict. Err where the JS reads a part the tree does not hold.
pub fn solve_loops(
    asm: &Value,
    builds: &Value,
    joints: &[Value],
    frames: &HashMap<String, FrameSet>,
    hold: Option<&[String]>,
    start: Option<&Vals>,
) -> Result<Loops17, String> {
    let lj = ar::loop_joints(asm, Some(joints));
    let on_loop: HashSet<&String> = lj.on_loop.iter().collect();
    let group: HashMap<&String, usize> = lj.group.iter().map(|(k, g)| (k, *g)).collect();
    let empty = Loops17 {
        status: "none",
        closed: true,
        mobility: 0,
        redundant: 0,
        conflicts: vec![],
        joints: OMap::new(),
        values: Vals::new(),
        unknowns: 0,
        equations: 0,
        iterations: 0,
    };
    if on_loop.is_empty() {
        return Ok(empty);
    }
    // a length the size of the assembly: radians x L weigh like millimetres
    let mut size = 10.0;
    for i in jv::arr(asm.get("instances")) {
        let b =
            builds.get(js::str_of(i.get("part"))).and_then(|b| b.get("stats")).and_then(|s| s.get("bbox")).filter(|b| jv::truthy(Some(b)));
        if let Some(b) = b {
            let (mx, mn) = (jv::arr(b.get("max")), jv::arr(b.get("min")));
            for (k, m) in mx.iter().enumerate() {
                size = js::max(size, jv::as_num(Some(m)).unwrap_or(f64::NAN) - jv::as_num(mn.get(k)).unwrap_or(f64::NAN));
            }
        }
    }
    let l = size / 2.0;
    let held = |id: &str, k: &str| hold.is_some_and(|h| h.iter().any(|x| *x == format!("{id}.{k}")));
    let mut vars: Vec<Var> = Vec::new();
    let mut fixed = Vals::new();
    for (ji, j) in joints.iter().enumerate() {
        let id = js::string_of(j.get("id"));
        if !on_loop.contains(&id) {
            continue;
        }
        let dof = ar::dof_of(j);
        let mut base = BTreeMap::new();
        for k in &dof {
            let x = if held(&id, k) {
                joint_value(j, Some(k))
            } else {
                start.and_then(|s| s.get(&id)).and_then(|o| o.get(k)).copied().unwrap_or_else(|| joint_value(j, Some(k)))
            };
            base.insert(k.clone(), x);
        }
        fixed.insert(id.clone(), base);
        for k in &dof {
            if held(&id, k) || ac::coupling_driving(asm, &id, k).is_some() {
                continue;
            }
            let lim = limit_of(j, Some(k));
            let sc = if unit_is_deg(k) { (core::f64::consts::PI / 180.0) * l } else { 1.0 };
            vars.push(Var {
                ji,
                id: id.clone(),
                k: k.clone(),
                sc,
                lo: lim.map_or(f64::NEG_INFINITY, |l| l.0),
                hi: lim.map_or(f64::INFINITY, |l| l.1),
            });
        }
    }
    let ctx = Ctx { asm, joints, frames, vars, fixed, l };
    let mut x: Vec<f64> =
        ctx.vars.iter().map(|v| ctx.fixed.get(&v.id).and_then(|o| o.get(&v.k)).copied().unwrap_or(f64::NAN) * v.sc).collect();
    let tol = 1e-9 * js::max(1.0, l);
    let n = ctx.vars.len();
    let all: Vec<usize> = (0..n).collect();
    let (mut bx, mut bcur, mut bit) = ctx.newton(&x, usize::MAX, LOOP_FIRST_TRY, &all, tol);
    if worst(&bcur.r) > tol && bcur.closing.len() > 1 {
        let w = walk(asm, joints, frames, Some(&ctx.vals_of(&x)), false);
        let mut seen: HashSet<String> = HashSet::new();
        let mut xi = x.clone();
        let mut its = bit;
        let upm = up_map(&w.up);
        for (q, c) in w.closing.iter().enumerate() {
            let ia = js::string_of(c.joint.get("a").and_then(|e| e.get("inst")));
            let ib = js::string_of(c.joint.get("b").and_then(|e| e.get("inst")));
            let path: HashSet<String> = ar::loop_path(&js::string_of(c.joint.get("id")), &ia, &ib, &upm)?.into_iter().collect();
            let cols: Vec<usize> =
                all.iter().copied().filter(|&i| path.contains(&ctx.vars[i].id) && !seen.contains(&ctx.vars[i].id)).collect();
            for id in &path {
                seen.insert(id.clone());
            }
            if cols.is_empty() {
                continue;
            }
            let (x1, _, it1) = ctx.newton(&xi, q + 1, LOOP_MAX_ITER, &cols, tol);
            xi = x1;
            its += it1;
        }
        let (ax, acur, ait) = ctx.newton(&xi, usize::MAX, LOOP_MAX_ITER, &all, tol);
        let ait = ait + its;
        if norm2(&acur.r) < norm2(&bcur.r) {
            bx = ax;
            bcur = acur;
            bit = ait;
        }
    }
    // an angle comes back on the turn nearest where it started, inside its limits
    for (c, v) in ctx.vars.iter().enumerate() {
        let mut a = bx[c];
        if unit_is_deg(&v.k) {
            let s0 = x[c] / v.sc;
            let val = a / v.sc;
            let mut w = s0 + ((((val - s0 + 180.0) % 360.0) + 360.0) % 360.0) - 180.0;
            if w < v.lo || w > v.hi {
                let (up, dn) = (w + 360.0, w - 360.0);
                w = if up >= v.lo && up <= v.hi {
                    up
                } else if dn >= v.lo && dn <= v.hi {
                    dn
                } else {
                    val
                };
            }
            a = w * v.sc;
        }
        x[c] = a;
    }
    let cur = bcur;
    let r = &cur.r;
    let m = r.len();
    let jm = if n > 0 { ctx.jac(&x, r, usize::MAX, &all) } else { Vec::new() };
    let mut q_rows: Vec<Vec<f64>> = Vec::new();
    let mut redundant = 0usize;
    for a in 0..m {
        let mut vv: Vec<f64> = jm.get(a).cloned().unwrap_or_default();
        let vn = js::hypot(&vv);
        if !(vn > 1e-9) {
            redundant += 1;
            continue;
        }
        for e in vv.iter_mut().take(n) {
            *e /= vn;
        }
        for _pass in 0..2 {
            for b in &q_rows {
                let mut d = 0.0;
                for k in 0..n {
                    d += b[k] * vv[k];
                }
                if d != 0.0 {
                    for k in 0..n {
                        vv[k] -= d * b[k];
                    }
                }
            }
        }
        let wn = js::hypot(&vv);
        if wn < 1e-6 {
            redundant += 1;
            continue;
        }
        for e in vv.iter_mut().take(n) {
            *e /= wn;
        }
        q_rows.push(vv);
    }
    let mut det = vec![0.0f64; n];
    for b in &q_rows {
        for k in 0..n {
            det[k] += b[k] * b[k];
        }
    }
    let mut conflicts: Vec<String> = Vec::new();
    for (i, c) in cur.closing.iter().enumerate() {
        let worst6 = r.iter().skip(i * 6).take(6).fold(f64::NEG_INFINITY, |s, v| js::max(s, v.abs()));
        if worst6 > js::max(tol * 1e3, 1e-6) {
            conflicts.push(js::string_of(c.joint.get("id")));
        }
    }
    let bad_groups: HashSet<Option<usize>> = conflicts.iter().map(|id| group.get(id).copied()).collect();
    let mut states: OMap<&'static str> = OMap::new();
    for (ji, j) in joints.iter().enumerate() {
        let id = js::string_of(j.get("id"));
        if !on_loop.contains(&id) {
            continue;
        }
        if bad_groups.contains(&group.get(&id).copied()) {
            states.set(&id, "over");
            continue;
        }
        let free = ctx.vars.iter().enumerate().any(|(i, v)| v.ji == ji && det[i] < 1.0 - 1e-6);
        states.set(&id, if free { "under" } else { "full" });
    }
    let mobility = n - q_rows.len();
    let mut values = ctx.vals_of(&x);
    with_coupled(asm, &mut values);
    Ok(Loops17 {
        status: if !conflicts.is_empty() {
            "over"
        } else if mobility > 0 {
            "under"
        } else {
            "full"
        },
        closed: conflicts.is_empty(),
        mobility,
        redundant,
        conflicts,
        joints: states,
        values,
        unknowns: n,
        equations: m,
        iterations: bit,
    })
}

/// `applySolved(asm, loops)`: write a solve's values into the joints (rounded to 1e-9), then the couplings.
pub fn apply_solved(asm: &mut Value, loops: Option<&Loops17>) {
    let Some(l) = loops else { return };
    for (id, o) in &l.values {
        let Some(j) = asm.get_mut("joints").and_then(Value::as_array_mut).and_then(|a| a.iter_mut().find(|j| jv::is_str(j.get("id"), id)))
        else {
            continue;
        };
        for (k, x) in o {
            jv::set(j, k, jv::num(js::round(x * 1e9) / 1e9));
        }
    }
    ac::apply_couplings(asm);
}

// ---------------------------------------------------------------- placing

/// What `placeIncremental` needs from a full placement (a tree, no loops).
#[derive(Clone, Debug)]
pub struct Inc {
    pub depth: HashMap<String, usize>,
    pub ties: String,
    pub builds: Value,
    pub frames: HashMap<String, FrameSet>,
    pub ends: HashMap<String, String>,
    pub vals: HashMap<String, String>,
    pub up: OMap<UpE>,
    pub kids: HashMap<String, Vec<String>>,
    pub child_of_joint: HashMap<String, String>,
    pub unl: String,
    pub ids: Vec<String>,
    pub parts: Vec<String>,
    pub ground: String,
    pub places: HashMap<String, String>,
    pub world: World,
    pub joint_ids: Vec<String>,
}

/// What `placeAll` answers.
#[derive(Clone, Debug, Default)]
pub struct Placed {
    pub world: World,
    pub problems: Vec<Value>,
    pub loops: Option<Loops17>,
    pub coupled: Option<Value>,
    pub inc: Option<Inc>,
    pub moved: Option<usize>,
}

/// The options of `placeAll`.
#[derive(Clone, Debug)]
pub struct PlaceOpts<'a> {
    pub solve: bool,
    pub hold: Option<Vec<String>>,
    pub start: Option<Vals>,
    pub prev: Option<&'a Placed>,
}
impl Default for PlaceOpts<'_> {
    fn default() -> Self {
        PlaceOpts { solve: true, hold: None, start: None, prev: None }
    }
}

fn problem(pairs: Vec<(&str, Value)>) -> Value {
    jv::obj(pairs)
}

fn inc_state(asm: &Value, builds: &Value, joints: &[Value], frames: &HashMap<String, FrameSet>, up: &OMap<UpE>, world: &World) -> Inc {
    let mut ends = HashMap::new();
    let mut vals = HashMap::new();
    for j in joints {
        let id = js::string_of(j.get("id"));
        ends.insert(id.clone(), ar::ends_sig(j));
        vals.insert(id, ar::values_sig(j));
    }
    let mut kids: HashMap<String, Vec<String>> = HashMap::new();
    let mut child_of_joint = HashMap::new();
    for (child, u) in up.iter() {
        kids.entry(u.parent.clone()).or_default().push(child.clone());
        child_of_joint.insert(u.joint.clone(), child.clone());
    }
    let insts = jv::arr(asm.get("instances"));
    let ground_id = insts.first().map(|g| js::string_of(g.get("id"))).unwrap_or_default();
    let mut depth: HashMap<String, usize> = HashMap::new();
    depth.insert(ground_id.clone(), 0);
    let mut queue = vec![ground_id];
    while let Some(p) = queue.pop() {
        let dp = depth.get(&p).copied().unwrap_or(0);
        for c in kids.get(&p).cloned().unwrap_or_default() {
            depth.insert(c.clone(), dp + 1);
            queue.push(c);
        }
    }
    let places =
        insts.iter().filter(|i| !up.has(&js::string_of(i.get("id")))).map(|i| (js::string_of(i.get("id")), place_key(i))).collect();
    Inc {
        depth,
        ties: ar::tie_sig(asm),
        builds: builds.clone(),
        frames: frames.clone(),
        ends,
        vals,
        up: up.clone(),
        kids,
        child_of_joint,
        unl: ar::unload_sig(asm),
        ids: insts.iter().map(|i| js::string_of(i.get("id"))).collect(),
        parts: insts.iter().map(|i| js::string_of(i.get("part"))).collect(),
        ground: insts.first().map(place_key).unwrap_or_default(),
        places,
        world: world.clone(),
        joint_ids: joints.iter().map(|j| js::string_of(j.get("id"))).collect(),
    }
}

/// `placeIncremental(asm, builds, prev)`: re-place only the parts behind the joints whose values changed since `prev`; None when
/// anything else changed (the caller places everything).
pub fn place_incremental(asm: &Value, builds: &Value, prev: &Placed) -> Option<Placed> {
    let inc = prev.inc.as_ref()?;
    let insts = jv::arr(asm.get("instances"));
    let joints = jv::arr(asm.get("joints"));
    if insts.len() != inc.ids.len() || joints.len() != inc.joint_ids.len() {
        return None;
    }
    if !jv::arr(asm.get("couplings")).is_empty() || ar::tie_sig(asm) != inc.ties {
        return None;
    }
    if ar::unload_sig(asm) != inc.unl {
        return None;
    }
    for (k, i) in insts.iter().enumerate() {
        if js::string_of(i.get("id")) != inc.ids[k] || js::string_of(i.get("part")) != inc.parts[k] {
            return None;
        }
    }
    let bm = builds.as_object();
    let im = inc.builds.as_object();
    if let Some(bm) = bm {
        for (pid, b) in bm {
            if im.and_then(|m| m.get(pid)) != Some(b) {
                return None;
            }
        }
    }
    if bm.map_or(0, |m| m.len()) != im.map_or(0, |m| m.len()) {
        return None;
    }
    if insts.first().map(place_key).unwrap_or_default() != inc.ground {
        return None;
    }
    for i in insts {
        if let Some(was) = inc.places.get(&js::string_of(i.get("id")))
            && *was != place_key(i)
        {
            return None;
        }
    }
    let mut changed: Vec<&Value> = Vec::new();
    for (k, j) in joints.iter().enumerate() {
        let id = js::string_of(j.get("id"));
        if id != inc.joint_ids[k] || inc.ends.get(&id) != Some(&ar::ends_sig(j)) {
            return None;
        }
        if inc.vals.get(&id) != Some(&ar::values_sig(j)) {
            changed.push(j);
        }
    }
    let mut world = inc.world.clone();
    let mut vals = inc.vals.clone();
    let mut todo: Vec<String> = Vec::new();
    for j in &changed {
        let id = js::string_of(j.get("id"));
        vals.insert(id.clone(), ar::values_sig(j));
        todo.push(inc.child_of_joint.get(&id)?.clone());
    }
    let mut seen: Vec<String> = Vec::new();
    let mut seen_set: HashSet<String> = HashSet::new();
    for c in &todo {
        if seen_set.contains(c) {
            continue;
        }
        let mut stack = vec![c.clone()];
        while let Some(x) = stack.pop() {
            if seen_set.contains(&x) {
                continue;
            }
            seen_set.insert(x.clone());
            seen.push(x.clone());
            for k in inc.kids.get(&x).cloned().unwrap_or_default() {
                stack.push(k);
            }
        }
    }
    let mut order = seen.clone();
    order.sort_by_key(|id| inc.depth.get(id).copied().unwrap_or(0));
    for child in &order {
        let u = inc.up.get(child)?;
        let pw = *world.get(&u.parent)?;
        if let Some(rel) = &u.rel {
            world.set(child, v::mat_mul(&pw, rel));
            continue;
        }
        let j = joints.iter().find(|j| jv::is_str(j.get("id"), &u.joint))?;
        let fr = inc.frames.get(&u.joint)?;
        let chain = chain_of(j, fr, None);
        let a_is_parent = jv::is_str(j.get("a").and_then(|e| e.get("inst")), &u.parent);
        world.set(child, if a_is_parent { v::mat_mul(&pw, &chain) } else { v::mat_mul(&pw, &crate::asm::rigid_inverse(&chain)) });
    }
    let mut problems: Vec<Value> = prev.problems.iter().filter(|p| !jv::truthy(p.get("rest"))).cloned().collect();
    problems.extend(crate::asm_rest::rest_problems(asm));
    let mut ninc = inc.clone();
    ninc.vals = vals;
    ninc.world = world.clone();
    Some(Placed { world, problems, loops: prev.loops.clone(), coupled: None, inc: Some(ninc), moved: Some(seen.len()) })
}

fn frame_problem(j: &Value, e: &str) -> Value {
    problem(vec![
        ("joint", j.get("id").cloned().unwrap_or(Value::Null)),
        (
            "message",
            t("model.assembly.joint_problem", &[("name", F::S(js::string_of(j.get("name")))), ("message", F::S(e.to_string()))]).into(),
        ),
    ])
}

/// `placeJoints(asm, builds, { solve, hold, start, prev })`: the world transform of every instance and what is wrong. Err where the JS
/// throws (a part the tree does not hold).
pub fn place_joints(asm: &mut Value, builds: &Value, opts: &PlaceOpts) -> Result<Placed, String> {
    let mut world = World::new();
    let mut problems: Vec<Value> = Vec::new();
    if jv::arr(asm.get("instances")).is_empty() {
        return Ok(Placed { world, problems, loops: None, coupled: None, inc: None, moved: None });
    }
    let derived = ["patterns", "mirrors", "holeSets", "framePlaces"].iter().any(|k| !jv::arr(asm.get(k)).is_empty());
    if opts.solve
        && !derived
        && let Some(prev) = opts.prev
        && prev.inc.is_some()
        && let Some(r) = place_incremental(asm, builds, prev)
    {
        return Ok(r);
    }
    let mut frames: HashMap<String, FrameSet> = HashMap::new();
    let mut waiting = 0usize;
    let mut held_off = 0usize;
    let out_now = ao::out_set(asm);
    let all_joints: Vec<Value> = jv::arr(asm.get("joints")).to_vec();
    for j in &all_joints {
        if !out_now.is_empty() && ao::joint_out(&out_now, j) {
            held_off += 1;
            continue;
        }
        if au::joint_waits(asm, j) {
            waiting += 1;
            continue;
        }
        let id = js::string_of(j.get("id"));
        match joint_chain(asm, builds, j) {
            Ok(f) => {
                frames.insert(id, f);
            }
            Err(e) => problems.push(frame_problem(j, &e)),
        }
    }
    let held = ag::held_joint_ids(asm);
    let mut live: Vec<Value> = all_joints
        .iter()
        .filter(|j| frames.contains_key(&js::string_of(j.get("id"))) && !held.contains(&js::string_of(j.get("id"))))
        .cloned()
        .collect();
    if live.iter().any(|j| jv::is_str(j.get("type"), "tangent")) {
        let lj = ar::loop_joints(asm, Some(&live));
        live.retain(|j| {
            if !jv::is_str(j.get("type"), "tangent") || !lj.on_loop.contains(&js::string_of(j.get("id"))) {
                return true;
            }
            problems.push(frame_problem(j, &t("asm.tangent.err.loop", &[])));
            false
        });
    }
    let hold = apr::formula_hold(asm, opts.hold.as_deref());
    let loops = if opts.solve { Some(solve_loops(asm, builds, &live, &frames, hold.as_deref(), opts.start.as_ref())?) } else { None };
    let w = walk(asm, &live, &frames, loops.as_ref().map(|l| &l.values), true);
    for (k, m) in w.world.iter() {
        world.set(k, *m);
    }
    let coupled = ac::coupled_values(asm, loops.as_ref().map(|l| vals_value(&l.values)).as_ref());
    let coupled_n = coupled.as_object().map_or(0, |o| o.len());
    for b in ac::coupling_limit_breaks(asm, Some(&coupled)) {
        problems.push(problem(vec![
            ("joint", b.coupling.get("driven").and_then(|d| d.get("joint")).cloned().unwrap_or(Value::Null)),
            ("coupling", b.coupling.get("id").cloned().unwrap_or(Value::Null)),
            (
                "message",
                t(
                    "asm.couple.past_limit",
                    &[
                        ("name", F::S(js::string_of(b.coupling.get("name")))),
                        ("value", F::N(js::round(b.value * 1000.0) / 1000.0)),
                        ("min", F::N(b.min)),
                        ("max", F::N(b.max)),
                    ],
                )
                .into(),
            ),
        ]));
    }
    problems.extend(crate::asm_rest::rest_problems(asm));
    if waiting > 0 {
        problems.push(problem(vec![
            ("waiting", jv::unum(waiting)),
            ("free", true.into()),
            ("message", t("mw575.joints_wait", &[("n", F::N(js::f(waiting)))]).into()),
        ]));
    }
    if held_off > 0 {
        problems.push(problem(vec![
            ("heldOff", jv::unum(held_off)),
            ("free", true.into()),
            ("message", t("mw493.joints_held", &[("n", F::N(js::f(held_off)))]).into()),
        ]));
    }
    for c in &w.closing {
        if let Some(off) = c.off
            && off > 1e-6
        {
            problems.push(problem(vec![
                ("joint", c.joint.get("id").cloned().unwrap_or(Value::Null)),
                (
                    "message",
                    t(
                        "model.assembly.loop_off",
                        &[("name", F::S(js::string_of(c.joint.get("name")))), ("off", F::S(js::to_fixed(off, 3)))],
                    )
                    .into(),
                ),
            ]));
        }
    }
    let placed = af::placed_ids(asm);
    let insts: Vec<Value> = jv::arr(asm.get("instances")).to_vec();
    for (k, i) in insts.iter().enumerate() {
        if jv::truthy(i.get("pat")) || jv::truthy(i.get("mir")) || jv::truthy(i.get("hs")) {
            continue;
        }
        let id = js::string_of(i.get("id"));
        if !world.has(&id) {
            world.set(&id, place_of(i));
        } else if !w.adrift.contains(&id) {
            continue;
        }
        if k != 0 && !placed.contains(&id) {
            problems.push(problem(vec![
                ("inst", id.as_str().into()),
                ("message", t("model.assembly.not_joined", &[("name", F::S(js::string_of(i.get("name"))))]).into()),
                ("free", true.into()),
            ]));
        }
    }
    let by_joint: HashSet<String> = w.up.keys().cloned().collect();
    let waits: HashSet<String> = insts
        .iter()
        .filter(|i| jv::truthy(i.get("unloaded")) || out_now.contains(&js::string_of(i.get("id"))))
        .map(|i| js::string_of(i.get("id")))
        .collect();
    af::place_frames(asm, &mut world, builds, &mut problems, &by_joint, &waits);
    let mut pairs = world.to_pairs();
    crate::asm_pattern::place_patterns(asm, &mut pairs, Some(builds));
    crate::asm_mirror::place_mirrors(asm, &mut pairs, builds, Some(&mut problems));
    crate::asm_holeset::place_hole_sets(asm, &mut pairs);
    let world = World::from_pairs(&pairs);
    let loops_none = loops.as_ref().is_none_or(|l| l.status == "none");
    let inc = if opts.solve
        && !derived
        && loops_none
        && jv::arr(asm.get("couplings")).is_empty()
        && w.closing.is_empty()
        && live.len() == all_joints.len()
    {
        Some(inc_state(asm, builds, &live, &frames, &w.up, &world))
    } else {
        None
    };
    Ok(Placed { world, problems, loops, coupled: (coupled_n > 0).then_some(coupled), inc, moved: None })
}

/// `placeAll(asm, builds, opts)`: the offsets measured from a face are worked out first (what was lost is said with the joint, which
/// keeps its place), then the joints place the parts. Err where the JS throws.
pub fn place_all(asm: &mut Value, builds: &Value, opts: &PlaceOpts) -> Result<Placed, String> {
    let lost = afr::update_from(asm, builds, &|e, b, p| am::mate_frame(e, b, p));
    let mut out = place_joints(asm, builds, opts)?;
    if !lost.is_empty() || out.problems.iter().any(|p| jv::truthy(p.get("lostFrom"))) {
        let mut kept: Vec<Value> = out.problems.iter().filter(|p| !jv::truthy(p.get("lostFrom"))).cloned().collect();
        for l in &lost {
            let key = if l.why == "gone" { "mw1483.lost" } else { "mw1483.not_square_now" };
            let value = t(&format!("asm.joint.value.{}", js::lower(&l.key)), &[]);
            kept.push(problem(vec![
                ("joint", l.joint.as_str().into()),
                ("lostFrom", l.key.as_str().into()),
                (
                    "message",
                    t(
                        key,
                        &[
                            ("joint", F::S(js::string_of(Some(&l.joint_name)))),
                            ("value", F::S(value)),
                            ("name", F::S(js::string_of(Some(&l.name)))),
                        ],
                    )
                    .into(),
                ),
            ]));
        }
        out.problems = kept;
    }
    Ok(out)
}
