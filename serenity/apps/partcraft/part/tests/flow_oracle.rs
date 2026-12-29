//! flow.js (0.17.0) against the JS: `tests/flow_oracle.mjs` built lattices, states and runs and saved what they came to (long arrays as
//! digests: length, sums, ends, so an error in any entry shows).
//!   node tests/flow_oracle.mjs <app dir> tests/data/flow_oracle.json

mod fp19b;

use cc_part::flow as FL;
use cc_part::jv;
use fp19b::{arr2, replay};
use serde_json::Value;
use std::collections::HashMap;

const DATA: &str = include_str!("data/flow_oracle.json");

fn digest_f(a: &[f64]) -> Value {
    let keep = 10;
    let (mut s, mut w, mut q, mut nan) = (0.0f64, 0.0f64, 0.0f64, 0usize);
    for (i, x) in a.iter().enumerate() {
        if x.is_nan() {
            nan += 1;
            continue;
        }
        s += x;
        w += x * (1 + (i % 13)) as f64;
        q += x * x;
    }
    let head: Vec<Value> = a.iter().take(keep).map(|x| jv::num(*x)).collect();
    let tail: Vec<Value> = a[a.len().saturating_sub(keep)..].iter().map(|x| jv::num(*x)).collect();
    jv::obj(vec![
        ("n", jv::unum(a.len())),
        ("nan", jv::unum(nan)),
        ("sum", jv::num(s)),
        ("wsum", jv::num(w)),
        ("sq", jv::num(q)),
        ("head", Value::Array(head)),
        ("tail", Value::Array(tail)),
    ])
}
fn dig<T: Copy + Into<f64>>(a: &[T]) -> Value {
    digest_f(&a.iter().map(|x| (*x).into()).collect::<Vec<f64>>())
}
fn dig_o(a: &Option<Vec<f64>>) -> Value {
    a.as_ref().map_or(Value::Null, |v| digest_f(v))
}
fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn num_arr(a: &[f64]) -> Value {
    Value::Array(a.iter().map(|x| jv::num(*x)).collect())
}
fn opt_f(v: Option<&Value>) -> Option<f64> {
    v.and_then(|x| jv::as_num(Some(x)))
}

struct Dom {
    nx: usize,
    ny: usize,
    nz: usize,
    kind: Vec<i32>,
    periodic: [bool; 3],
    groups: Vec<Option<FL::Group>>,
    walls: HashMap<(usize, usize), FL::WallHit>,
    prof: HashMap<(usize, i64, i64, i64), [f64; 3]>,
    use_walls: bool,
}

fn group_of(v: &Value) -> Option<FL::Group> {
    if v.is_null() {
        return None;
    }
    let ty = match jv::s(v, "type") {
        "velocity" => FL::GroupType::Velocity,
        "pressure" => FL::GroupType::Pressure,
        "slip" => FL::GroupType::Slip,
        _ => FL::GroupType::Wall,
    };
    Some(FL::Group {
        ty,
        u: v.get("u").map(|u| {
            let a = nums(Some(u));
            [a[0], a[1], a[2]]
        }),
        rho: jv::n(v, "rho"),
        axis: opt_f(v.get("axis")).map(|x| x as usize),
        force: jv::truthy(v.get("force")),
    })
}

fn dom_of(d: &Value) -> Dom {
    let mut walls = HashMap::new();
    if let Some(Value::Object(m)) = d.get("walls") {
        for (k, h) in m {
            let Some((c, i)) = k.split_once(':') else { continue };
            let n = h.get("n").map(|n| nums(Some(n))).filter(|a| a.len() == 3).map(|a| [a[0], a[1], a[2]]);
            walls.insert(
                (c.parse().unwrap_or(0), i.parse().unwrap_or(0)),
                FL::WallHit { g: opt_f(h.get("g")), q: opt_f(h.get("q")), d: opt_f(h.get("d")), n },
            );
        }
    }
    let mut prof = HashMap::new();
    if let Some(Value::Object(m)) = d.get("prof") {
        for (k, u) in m {
            let p: Vec<i64> = k.split(':').map(|x| x.parse().unwrap_or(0)).collect();
            let a = nums(Some(u));
            prof.insert((p[0] as usize, p[1], p[2], p[3]), [a[0], a[1], a[2]]);
        }
    }
    let per = jv::arr(d.get("periodic"));
    Dom {
        nx: jv::n(d, "nx") as usize,
        ny: jv::n(d, "ny") as usize,
        nz: jv::n(d, "nz") as usize,
        kind: nums(d.get("kind")).iter().map(|x| *x as i32).collect(),
        periodic: [0, 1, 2].map(|i| per.get(i).and_then(Value::as_bool).unwrap_or(false)),
        groups: jv::arr(d.get("groups")).iter().map(group_of).collect(),
        use_walls: jv::truthy(d.get("useWalls")),
        walls,
        prof,
    }
}

fn lattice(d: &Dom, mass_fix: bool) -> Result<FL::Lattice, String> {
    let wf = |c: usize, i: usize| d.walls.get(&(c, i)).copied();
    let pf = |g: usize, x: i64, y: i64, z: i64| d.prof.get(&(g, x, y, z)).copied();
    let dom = FL::Domain {
        nx: d.nx,
        ny: d.ny,
        nz: d.nz,
        kind: d.kind.clone(),
        periodic: d.periodic,
        groups: d.groups.clone(),
        wall_group: if !d.walls.is_empty() || d.use_walls { Some(&wf) } else { None },
        profile: if d.prof.is_empty() { None } else { Some(&pf) },
    };
    let mut l = FL::build_lattice(&dom)?;
    l.mass_fix = mass_fix;
    Ok(l)
}

fn lat_out(l: &FL::Lattice) -> Value {
    let k = &l.links;
    jv::obj(vec![
        ("nx", jv::unum(l.nx)),
        ("ny", jv::unum(l.ny)),
        ("nz", jv::unum(l.nz)),
        ("nf", jv::unum(l.nf)),
        ("ncell", jv::unum(l.ncell)),
        ("cells", dig(&l.cells)),
        ("index", dig(&l.index)),
        ("nbo", dig(&l.nbo)),
        ("bulk", dig(&l.bulk)),
        ("periodic", Value::Array(l.periodic.iter().map(|b| Value::Bool(*b)).collect())),
        ("groups", jv::unum(l.groups)),
        (
            "links",
            jv::obj(vec![
                ("n", jv::unum(k.n)),
                ("kind", dig(&k.kind)),
                ("cell", dig(&k.cell)),
                ("dir", dig(&k.dir)),
                ("a", dig(&k.a)),
                ("src", dig(&k.src)),
                ("g", dig(&k.g)),
                ("force", dig(&k.force)),
                ("wd", dig(&k.wd)),
                ("wn", dig(&k.wn)),
            ]),
        ),
    ])
}

fn snap(s: &FL::State) -> Value {
    jv::obj(vec![
        ("step", jv::unum(s.step)),
        ("ux", dig(&s.ux)),
        ("uy", dig(&s.uy)),
        ("uz", dig(&s.uz)),
        ("rho", dig(&s.rho)),
        ("src", dig(&s.src)),
        ("corr", dig(&s.corr)),
        ("nueff", dig_o(&s.nueff)),
        ("wallStress", dig_o(&s.wall_stress)),
    ])
}

fn slab_out(s: &FL::Slab) -> Value {
    jv::obj(vec![
        ("n0", jv::unum(s.n0)),
        ("n1", jv::unum(s.n1)),
        ("l0", jv::unum(s.l0)),
        ("l1", jv::unum(s.l1)),
        ("b0", jv::unum(s.b0)),
        ("b1", jv::unum(s.b1)),
        ("p0", jv::unum(s.p0)),
        ("p1", jv::unum(s.p1)),
    ])
}

fn state_out(s: &FL::State) -> Value {
    jv::obj(vec![
        ("tau", jv::num(s.tau)),
        ("tauMinus", jv::num(s.tau_minus)),
        ("wp", jv::num(s.wp)),
        ("wm", jv::num(s.wm)),
        ("magic", jv::num(s.magic)),
        ("step", jv::unum(s.step)),
        ("whole", slab_out(&s.whole)),
        ("force", s.force.map_or(Value::Null, |f| num_arr(&f))),
        ("nut", dig_o(&s.nut)),
        ("bz", jv::obj(vec![("k", dig(&s.bz.k)), ("cell", dig(&s.bz.cell)), ("own", dig(&s.bz.own))])),
        ("prs", dig(&s.prs)),
        ("prsCell", dig(&s.prs_cell)),
        (
            "lin",
            jv::obj(vec![
                ("k", dig(&s.lin.k)),
                ("cell", dig(&s.lin.cell)),
                ("o1", dig(&s.lin.o1)),
                ("o2", dig(&s.lin.o2)),
                ("c1", dig(&s.lin.c1)),
                ("c2", dig(&s.lin.c2)),
                ("a", dig(&s.lin.a)),
            ]),
        ),
        ("ux", dig(&s.ux)),
        ("rho", dig(&s.rho)),
        ("src", dig(&s.src)),
    ])
}

fn stats_out(s: &FL::State) -> Value {
    let b = FL::boundary_stats(s);
    jv::obj(vec![
        ("mass", num_arr(&b.mass)),
        ("links", num_arr(&b.links.iter().map(|x| f64::from(*x)).collect::<Vec<_>>())),
        ("force", num_arr(&b.force)),
    ])
}

/// The state of a named case (`o`: tau, uInit, magic, eddy, force, smag, nut, wall).
fn state_of(d: &Dom, o: &Value) -> Result<FL::State, String> {
    let mass_fix = o.get("massFix").and_then(Value::as_bool) != Some(false);
    let lat = lattice(d, mass_fix)?;
    let v3 = |k: &str| o.get(k).filter(|v| !v.is_null()).map(|v| nums(Some(v))).map(|a| [a[0], a[1], a[2]]);
    let mut so = FL::StateOpts::new(jv::n(o, "tau"));
    so.u0 = v3("uInit").unwrap_or([0.0; 3]);
    so.magic = opt_f(o.get("magic")).unwrap_or(FL::MAGIC);
    so.eddy = jv::truthy(o.get("eddy"));
    so.force = v3("force");
    so.smagorinsky = jv::n(o, "smag");
    let mut s = FL::make_state(&lat, &so)?;
    if so.eddy {
        let nf = s.lat.nf;
        s.nut = Some(vec![jv::n(o, "nut"); nf]);
        s.nueff = Some(vec![0.0; nf]);
        if jv::truthy(o.get("wall")) {
            let mut slot = vec![-1i32; nf];
            let mut w = 0;
            for n in (0..nf).step_by(3) {
                slot[n] = w;
                w += 1;
            }
            s.wall_slot = Some(slot);
            s.wall_stress = Some(vec![0.0; 6 * w as usize]);
        }
    }
    Ok(s)
}

fn run_out(r: &FL::RunResult, state: Value) -> Value {
    jv::obj(vec![
        ("steps", jv::unum(r.steps)),
        ("converged", Value::Bool(r.converged)),
        ("res", jv::num(r.res)),
        ("history", Value::Array(r.history.iter().map(|(s, x)| jv::obj(vec![("step", jv::unum(*s)), ("res", jv::num(*x))])).collect())),
        ("blewUp", Value::Bool(r.blew_up)),
        ("state", state),
    ])
}

fn field_of(v: &Value) -> FL::Field {
    let o = nums(v.get("origin"));
    FL::Field {
        nx: jv::n(v, "nx") as usize,
        ny: jv::n(v, "ny") as usize,
        nz: jv::n(v, "nz") as usize,
        h: jv::n(v, "h"),
        origin: [o[0], o[1], o[2]],
        mask: nums(v.get("mask")).iter().map(|x| *x as u8).collect(),
        vx: nums(v.get("vx")),
        vy: nums(v.get("vy")),
        vz: nums(v.get("vz")),
    }
}

fn err(e: String) -> Value {
    jv::obj(vec![("error", e.into())])
}

fn run(f: &str, i: &Value, doms: &HashMap<String, Value>, field: &FL::Field) -> Option<Value> {
    let name = jv::s(i, "name");
    let dom = || doms.get(name).map(dom_of);
    let o = i.get("o").cloned().unwrap_or(Value::Null);
    Some(match f {
        "domain" | "fieldDef" => Value::Null,
        "buildLattice" => {
            let d = dom_of(i.get("d")?);
            match lattice(&d, i.get("massFix").and_then(Value::as_bool) != Some(false)) {
                Ok(l) => lat_out(&l),
                Err(e) => err(e),
            }
        }
        "makeState" => {
            if name == "tau" {
                let d = Dom {
                    nx: 3,
                    ny: 3,
                    nz: 3,
                    kind: vec![0; 27],
                    periodic: [false; 3],
                    groups: vec![None],
                    walls: HashMap::new(),
                    prof: HashMap::new(),
                    use_walls: false,
                };
                let l = lattice(&d, true).ok()?;
                return Some(match FL::make_state(&l, &FL::StateOpts::new(jv::n(&o, "tau"))) {
                    Ok(s) => state_out(&s),
                    Err(e) => err(e),
                });
            }
            match state_of(&dom()?, &o) {
                Ok(s) => state_out(&s),
                Err(e) => err(e),
            }
        }
        "steps" => {
            let mut s = state_of(&dom()?, &o).ok()?;
            let n = jv::n(&o, "steps") as usize;
            let mut snaps = Vec::new();
            for k in 0..n {
                FL::step(&mut s);
                if k == 0 || k == 4 || k == n - 1 {
                    snaps.push(snap(&s));
                }
            }
            jv::obj(vec![("snaps", Value::Array(snaps)), ("stats", stats_out(&s))])
        }
        "slabSteps" => {
            let mut s = state_of(&dom()?, &o).ok()?;
            let sl = FL::slabs(&s, 3);
            for _ in 0..4 {
                for x in &sl {
                    FL::step_slab(&mut s, x);
                }
                FL::end_step(&mut s);
            }
            jv::obj(vec![("slabs", Value::Array(sl.iter().map(slab_out).collect())), ("snaps", Value::Array(vec![snap(&s)]))])
        }
        "boundaryStats" => {
            let mut s = state_of(&dom()?, &o).ok()?;
            for _ in 0..3 {
                FL::step(&mut s);
            }
            stats_out(&s)
        }
        "slabs" => {
            let d = dom()?;
            let s = FL::make_state(&lattice(&d, true).ok()?, &FL::StateOpts::new(0.8)).ok()?;
            Value::Array(FL::slabs(&s, jv::n(i, "parts") as usize).iter().map(slab_out).collect())
        }
        "run" => {
            let d = dom()?;
            let mut ro = FL::RunOpts::default();
            if let Some(x) = opt_f(o.get("maxSteps")) {
                ro.max_steps = x as usize;
            }
            if let Some(x) = opt_f(o.get("tol")) {
                ro.tol = x;
            }
            if let Some(x) = opt_f(o.get("every")) {
                ro.every = x as usize;
            }
            if let Some(x) = opt_f(o.get("minSteps")) {
                ro.min_steps = x as usize;
            }
            if let Some(x) = opt_f(o.get("ramp")) {
                ro.ramp = x as usize;
            }
            let lat = lattice(&d, true).ok()?;
            let mut s;
            if jv::truthy(o.get("blow")) {
                let mut so = FL::StateOpts::new(0.5001);
                so.force = Some([5.0, 0.0, 0.0]);
                s = FL::make_state(&lat, &so).ok()?;
                ro.max_steps = 400;
                ro.every = 20;
                let r = FL::run(&mut s, ro);
                return Some(run_out(&r, jv::obj(vec![("step", jv::unum(s.step))])));
            }
            let mut so = FL::StateOpts::new(if name == "ch" { 0.9 } else { 0.7 });
            if name == "ch" {
                so.force = Some([3e-5, 0.0, 0.0]);
            }
            s = FL::make_state(&lat, &so).ok()?;
            let mut n = 0usize;
            let stop_after = opt_f(o.get("stopAfter")).map(|x| x as usize);
            let mut cb = |_: usize, _: f64| {
                n += 1;
                stop_after.is_some_and(|a| n >= a)
            };
            let never = || false;
            if stop_after.is_some() {
                ro.on_check = Some(&mut cb);
            }
            if jv::truthy(o.get("acceptNever")) {
                ro.accept = Some(&never);
            }
            let r = FL::run(&mut s, ro);
            run_out(&r, snap(&s))
        }
        "scaling" => {
            let mut si = FL::ScalingIn::new(jv::n(i, "dx"), jv::n(i, "U"), jv::n(i, "nu"));
            if let Some(x) = opt_f(i.get("Lc")) {
                si.lc = x;
            }
            if let Some(x) = opt_f(i.get("Dc")) {
                si.dc = x;
            }
            if let Some(x) = opt_f(i.get("uMax")) {
                si.u_max = x;
            }
            if let Some(x) = opt_f(i.get("nuMax")) {
                si.nu_max = x;
            }
            if let Some(x) = opt_f(i.get("drho")) {
                si.drho = x;
            }
            if let Some(b) = i.get("internal").and_then(Value::as_bool) {
                si.internal = b;
            }
            si.turbulent = jv::truthy(i.get("turbulent"));
            let r = FL::scaling(&si);
            jv::obj(vec![
                ("u", jv::num(r.u)),
                ("nu", jv::num(r.nu)),
                ("tau", jv::num(r.tau)),
                ("dt", jv::num(r.dt)),
                ("dx", jv::num(r.dx)),
                ("Reg", jv::num(r.reg)),
                ("Re", jv::num(r.re)),
                ("cu", jv::num(r.cu)),
                ("estDrho", jv::num(r.est_drho)),
                ("ok", Value::Bool(r.ok)),
                ("why", r.why.into()),
            ])
        }
        "sutherlandAir" => jv::num(FL::sutherland_air(jv::n(i, "T"))),
        "fluids" => Value::Array(
            FL::fluids()
                .iter()
                .map(|f| {
                    jv::obj(vec![
                        ("id", f.id.into()),
                        ("name", f.name().into()),
                        ("density", jv::num(f.density)),
                        ("viscosity", jv::num(f.viscosity)),
                    ])
                })
                .collect(),
        ),
        "fluidById" => FL::fluid_by_id(jv::s(i, "id")).map_or(Value::Null, |f| {
            jv::obj(vec![("id", f.id.into()), ("density", jv::num(f.density)), ("viscosity", jv::num(f.viscosity))])
        }),
        "findDir" => jv::num(f64::from(FL::find_dir(jv::n(i, "x") as i32, jv::n(i, "y") as i32, jv::n(i, "z") as i32))),
        "lowerBound" => {
            let a: Vec<i32> = nums(i.get("arr")).iter().map(|x| *x as i32).collect();
            jv::unum(FL::lower_bound(&a, jv::n(i, "v") as i64))
        }
        "sampleVelocity" => {
            let mut out = [9.0; 3];
            let w = FL::sample_velocity(field, jv::n(i, "x"), jv::n(i, "y"), jv::n(i, "z"), &mut out);
            jv::obj(vec![("w", jv::num(w)), ("out", num_arr(&out))])
        }
        "isFluidAt" => Value::Bool(FL::is_fluid_at(field, jv::n(i, "x"), jv::n(i, "y"), jv::n(i, "z"))),
        "streamlines" => {
            let seeds: Vec<[f64; 3]> = jv::arr(i.get("seeds")).iter().map(|s| arr3(s)).collect();
            let mut g = field.clone();
            if jv::truthy(o.get("zero")) {
                g.vx.fill(0.0);
                g.vy.fill(0.0);
                g.vz.fill(0.0);
            }
            let ds = opt_f(o.get("ds")).unwrap_or(0.4);
            let ms = opt_f(o.get("maxSteps")).map_or(3000, |x| x as usize);
            let r = FL::streamlines(&g, &seeds, ds, ms, jv::truthy(o.get("both")));
            Value::Array(
                r.iter()
                    .map(|s| {
                        jv::obj(vec![
                            ("points", Value::Array(s.points.iter().map(|x| jv::num(f64::from(*x))).collect())),
                            ("speed", Value::Array(s.speed.iter().map(|x| jv::num(f64::from(*x))).collect())),
                        ])
                    })
                    .collect(),
            )
        }
        "slice" => {
            let r = FL::slice(field, &field.vx, jv::n(i, "axis") as usize, jv::n(i, "at"));
            jv::obj(vec![
                ("w", jv::unum(r.w)),
                ("hgt", jv::unum(r.hgt)),
                ("values", Value::Array(r.values.iter().map(|x| jv::num(f64::from(*x))).collect())),
                ("axes", Value::Array(r.axes.iter().map(|x| jv::unum(*x)).collect())),
                ("layer", jv::unum(r.layer)),
                ("origin", num_arr(&r.origin)),
                ("h", jv::num(r.h)),
                ("at", jv::num(r.at)),
            ])
        }
        _ => return None,
    })
}

fn arr3(v: &Value) -> [f64; 3] {
    let a = nums(Some(v));
    [a[0], a[1], a[2]]
}

#[test]
fn flow_matches_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let mut doms: HashMap<String, Value> = HashMap::new();
    let mut field = FL::Field { nx: 0, ny: 0, nz: 0, h: 1.0, origin: [0.0; 3], mask: vec![], vx: vec![], vy: vec![], vz: vec![] };
    for c in &cases {
        let i = fp19b::dec(c.get("input").unwrap_or(&Value::Null));
        if let Some(d) = i.get("d") {
            doms.insert(jv::s(&i, "name").to_string(), d.clone());
        }
        if jv::s(c, "fn") == "fieldDef" {
            if let Some(f) = i.get("F") {
                field = field_of(f);
            }
        }
    }
    let _ = arr2(None);
    let (seen, bad) = replay(DATA, &|f, i| run(f, i, &doms, &field));
    assert!(bad.is_empty(), "{} of {seen} mismatches:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(seen > 160);
}
