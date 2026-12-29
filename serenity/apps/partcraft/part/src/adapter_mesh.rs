//! adapter-mesh.js (0.17.0): the adapter's solid for the mesh kernel (the outlines, rings and rules are in `adapter`). `adapter_solid(f, res, say)` → the
//! solid, its facts and its named faces in the hardware feature's own frame (z up from the plane). Faces: the flat ends and ledges; round ends on one axis
//! as true cylinders and cones; the sides of unturned rectangle or same-polygon pairs as planes; otherwise the collars (cylinders or flat sides) and one
//! face for the warped skin, which a STEP file holds as facets.

use crate::adapter::{AdapterBuild, Skins, adapter_build};
use crate::hw_lib::say_json;
use crate::js;
use crate::jv;
use crate::seatpad_mesh::Say;
use crate::vec::{V3, cross, norm, sub};
use cc_manifold::{Manifold, Mesh};
use serde_json::{Value, json};

/// A face of the piece that has an exact surface, in the feature's frame.
#[derive(Clone, Debug)]
pub enum Surf {
    Plane { name: String, n: V3, o: V3 },
    Cylinder { name: String, o: V3, d: V3, r: f64 },
    Cone { name: String, o: V3, d: V3, k: f64 },
    Other { name: String },
}

/// What `adapterSolid` returns.
pub struct Adapter {
    pub m: Manifold,
    pub info: Value,
    made: AdapterBuild,
    f: Value,
}

impl Adapter {
    /// `surfs(at, dir)`: the tool surfaces (JSON, as `meshfaces` builds them).
    pub fn surfs(&self, at: &dyn Fn(V3) -> V3, dir: &dyn Fn(V3) -> V3) -> Vec<Value> {
        let id = js::string_of(self.f.get("id"));
        let Some(shape) = &self.made.shape else { return Vec::new() };
        adapter_surfs(&self.f, shape)
            .into_iter()
            .map(|s| match s {
                Surf::Plane { name, n, o } => json!({"name": format!("{id}.{name}"), "type": "plane", "n": norm(dir(n)), "o": at(o)}),
                Surf::Cylinder { name, o, d, r } => {
                    json!({"name": format!("{id}.{name}"), "type": "cylinder", "axis": {"o": at(o), "d": norm(dir(d))}, "r": jv::num(r)})
                }
                Surf::Other { name } => json!({"name": format!("{id}.{name}"), "type": "other", "hold": true}),
                Surf::Cone { name, o, d, k } => {
                    json!({"name": format!("{id}.{name}"), "type": "cone", "axis": {"o": at(o), "d": norm(dir(d))}, "k": jv::num(k)})
                }
            })
            .collect()
    }
}

/// `adapterSolid(f, { M, T, res, fail })`.
pub fn adapter_solid(f: &Value, res: f64, say: Say) -> Result<Adapter, String> {
    let made = adapter_build(f, res);
    if let Some((key, vars)) = &made.problem {
        return Err(say_json(say, key, vars));
    }
    let mesh = Mesh {
        num_prop: 3,
        vert_properties: made.positions.iter().map(|x| *x as f32).collect(),
        tri_verts: made.indices.iter().map(|x| *x as u32).collect(),
        ..Mesh::default()
    };
    let m = match Manifold::from_mesh(&mesh) {
        Ok(m) if !m.is_empty() => m,
        _ => return Err(say("hardware.err.not_solid", &[])),
    };
    Ok(Adapter { m, info: made.facts.clone(), made, f: f.clone() })
}

/// `adapterSurfs(f, made)`: the faces of the piece that have an exact surface, in the feature's frame.
pub fn adapter_surfs(f: &Value, s: &Skins) -> Vec<Surf> {
    let mut out: Vec<Surf> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut plane = |out: &mut Vec<Surf>, name: String, n: V3, o: V3| {
        let u = norm(n);
        let key =
            format!("{}:{}", u.iter().map(|v| js::to_fixed(*v, 6)).collect::<Vec<_>>().join(","), js::to_fixed(crate::vec::dot(u, o), 5));
        if !seen.contains(&key) {
            seen.push(key);
            out.push(Surf::Plane { name, n: u, o });
        }
    };
    plane(&mut out, "end-a".into(), [0.0, 0.0, -1.0], [0.0, 0.0, 0.0]);
    plane(&mut out, "end-b".into(), [0.0, 0.0, 1.0], [0.0, 0.0, s.top]);
    plane(&mut out, "ledge-a".into(), [0.0, 0.0, 1.0], [0.0, 0.0, s.in_a]);
    plane(&mut out, "ledge-b".into(), [0.0, 0.0, 1.0], [0.0, 0.0, s.in_b]);
    let n = |k: &str| jv::n(f, k);
    let round = jv::s(f, "adA") == "circle"
        && jv::s(f, "adB") == "circle"
        && !jv::truthy(f.get("adOffX"))
        && !jv::truthy(f.get("adOffY"))
        && !jv::truthy(f.get("adTurn"));
    let pairs: [(&Vec<Vec<V3>>, &str); 2] =
        [(&s.typed, if s.inside { "bore" } else { "skin" }), (&s.other, if s.inside { "skin" } else { "bore" })];
    for (levels, side) in pairs {
        for b in 0..levels.len().saturating_sub(1) {
            let (p, q) = (&levels[b], &levels[b + 1]);
            let (Some(p0), Some(q0)) = (p.first(), q.first()) else { continue };
            let (z0, z1) = (p0[2], q0[2]);
            if z1 - z0 < 1e-9 {
                continue;
            }
            if round {
                let (r0, r1) = (js::hypot2(p0[0], p0[1]), js::hypot2(q0[0], q0[1]));
                if js::abs(r1 - r0) < 1e-9 {
                    out.push(Surf::Cylinder { name: format!("{side}{b}"), o: [0.0, 0.0, z0], d: [0.0, 0.0, 1.0], r: r0 });
                    continue;
                }
                let k = (r1 - r0) / (z1 - z0);
                let za = z0 - r0 / k;
                out.push(Surf::Cone {
                    name: format!("{side}{b}"),
                    o: [0.0, 0.0, za],
                    d: [0.0, 0.0, if k > 0.0 { 1.0 } else { -1.0 }],
                    k: js::abs(k),
                });
            } else if s.flat {
                for i in 0..s.n {
                    let (pi, pj, qi) = (p[i], p[(i + 1) % s.n], q[i]);
                    plane(&mut out, format!("{side}{b}-{i}"), cross(sub(pj, pi), sub(qi, pi)), pi);
                }
            } else if p.iter().zip(q.iter()).all(|(v, w)| js::hypot2(v[0] - w[0], v[1] - w[1]) < 1e-9) {
                let a_end = z1 <= s.z_a + 1e-9;
                let e = if a_end { 'A' } else { 'B' };
                let shape = jv::s(f, &format!("ad{e}"));
                let c = if a_end { [0.0, 0.0] } else { [n("adOffX"), n("adOffY")] };
                let el = e.to_ascii_lowercase();
                if shape == "circle" {
                    let mut r = 0.0;
                    for v in p {
                        r = js::max(r, js::hypot2(v[0] - c[0], v[1] - c[1]));
                    }
                    out.push(Surf::Cylinder { name: format!("{side}-collar-{el}{b}"), o: [c[0], c[1], z0], d: [0.0, 0.0, 1.0], r });
                    continue;
                }
                let a = (if e == 'B' { n("adTurn") } else { 0.0 }) * std::f64::consts::PI / 180.0;
                for i in 0..s.n {
                    let j = (i + 1) % s.n;
                    let nv = norm(cross(sub(p[j], p[i]), sub(q[i], p[i])));
                    if shape == "rounded"
                        && js::max(js::abs(nv[0] * js::cos(a) + nv[1] * js::sin(a)), js::abs(nv[1] * js::cos(a) - nv[0] * js::sin(a)))
                            < 1.0 - 1e-9
                    {
                        continue;
                    }
                    plane(&mut out, format!("{side}-collar-{el}{b}-{i}"), nv, p[i]);
                }
            }
        }
    }
    if !round && !s.flat {
        out.push(Surf::Other { name: "skin".into() });
    }
    out
}
