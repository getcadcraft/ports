//! compute/bench-make.js (0.17.0) — the render bench scenes (0.7 CU.8): our own scenes, every number ours, deterministic.
//! [`make_scenes`] gives `{ cornell, interior, exterior, product, anim, 'furnace-diffuse', 'furnace-glass' }` as plain JSON objects
//! (the format of `bench-scenes.js`). The JS's `Mesh` class and its helpers (`r6`, `I4`, `T`, `TRS`, `mat`, `scene`) are the structs and
//! functions here; the trigonometry is V8's ([`JsMath`]).

use crate::js::{hypot3, round};
use crate::jsmath::JsMath;
use serde_json::{Map, Value, json};
use std::f64::consts::PI;

/// `r6(x)`: rounded to 6 decimals.
pub fn r6(x: f64) -> f64 {
    round(x * 1e6) / 1e6
}
fn num(x: f64) -> Value {
    json!(x)
}
fn nums(xs: &[f64]) -> Value {
    Value::Array(xs.iter().map(|&x| num(x)).collect())
}
/// `I4`.
pub const I4: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// `T(x, y, z)`.
pub fn translation(x: f64, y: f64, z: f64) -> [f64; 16] {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
}
/// `TRS(x, y, z, rz, s)`.
pub fn trs(x: f64, y: f64, z: f64, rz: f64, s: f64) -> [f64; 16] {
    let (c, n) = (rz.jcos() * s, rz.jsin() * s);
    [c, n, 0.0, 0.0, -n, c, 0.0, 0.0, 0.0, 0.0, s, 0.0, x, y, z, 1.0].map(r6)
}

/// The JS's `Mesh`: positions and triangle indices.
pub struct Mesh {
    pub name: String,
    pub p: Vec<f64>,
    pub i: Vec<usize>,
}
impl Mesh {
    pub fn new(name: &str) -> Self {
        Mesh { name: name.to_string(), p: Vec::new(), i: Vec::new() }
    }
    fn count(&self) -> usize {
        self.p.len() / 3
    }
    /// `v(x, y, z)`: a vertex; its index.
    pub fn v(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.p.extend([r6(x), r6(y), r6(z)]);
        self.count().saturating_sub(1)
    }
    pub fn tri(&mut self, a: usize, b: usize, c: usize) {
        self.i.extend([a, b, c]);
    }
    pub fn quad(&mut self, a: usize, b: usize, c: usize, d: usize) {
        self.tri(a, b, c);
        self.tri(a, c, d);
    }
    /// A box min..max; normals out (inward with `flip`).
    pub fn boxed(&mut self, [x0, y0, z0, x1, y1, z1]: [f64; 6], flip: bool) -> &mut Self {
        let mut v = [0usize; 8];
        for (k, slot) in v.iter_mut().enumerate() {
            *slot = self.v(if k & 1 != 0 { x1 } else { x0 }, if k & 2 != 0 { y1 } else { y0 }, if k & 4 != 0 { z1 } else { z0 });
        }
        const FACES: [[usize; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        for f in FACES {
            let g = |k: usize| f.get(k).and_then(|&i| v.get(i)).copied().unwrap_or(0);
            if flip {
                self.quad(g(3), g(2), g(1), g(0));
            } else {
                self.quad(g(0), g(1), g(2), g(3));
            }
        }
        self
    }
    /// An axis-aligned rectangle facing `n` (±x, ±y or ±z).
    pub fn rect(&mut self, c: [f64; 3], size: [f64; 2], n: [f64; 3]) -> &mut Self {
        let (w, h) = (size[0] / 2.0, size[1] / 2.0);
        let ax = if n[0] != 0.0 {
            0
        } else if n[1] != 0.0 {
            1
        } else {
            2
        };
        let s_pos = n.get(ax).is_some_and(|&x| x > 0.0);
        let others: Vec<usize> = (0..3).filter(|&k| k != ax).collect();
        let p = |this: &mut Mesh, u: f64, v: f64| {
            let mut q = c;
            if let Some(a) = others.first().and_then(|&i| q.get_mut(i)) {
                *a += u;
            }
            if let Some(b) = others.get(1).and_then(|&j| q.get_mut(j)) {
                *b += v;
            }
            this.v(q[0], q[1], q[2])
        };
        let a = p(self, -w, -h);
        let b = p(self, w, -h);
        let cc = p(self, w, h);
        let d = p(self, -w, h);
        if s_pos == (ax != 1) {
            self.quad(a, b, cc, d);
        } else {
            self.quad(d, cc, b, a);
        }
        self
    }
    pub fn sphere(&mut self, cx: f64, cy: f64, cz: f64, r: f64, seg: usize, rings: usize) -> &mut Self {
        let base = self.count();
        let (sf, rf) = (seg as f64, rings as f64);
        for j in 0..=rings {
            for i in 0..=seg {
                let th = (j as f64 / rf) * PI;
                let ph = (i as f64 / sf) * 2.0 * PI;
                self.v(cx + r * th.jsin() * ph.jcos(), cy + r * th.jsin() * ph.jsin(), cz + r * th.jcos());
            }
        }
        for j in 0..rings {
            for i in 0..seg {
                let a = base + j * (seg + 1) + i;
                let b = a + seg + 1;
                if j > 0 {
                    self.tri(a, a + 1, b);
                }
                if j + 1 < rings {
                    self.tri(a + 1, b + 1, b);
                }
            }
        }
        self
    }
    /// A (p, q) torus knot tube: the product shot's object.
    pub fn knot(&mut self, big_r: f64, r: f64, p: f64, q: f64, seg: usize, side: usize) -> &mut Self {
        let base = self.count();
        let c_of = |t: f64| -> [f64; 3] {
            let ph = q * t;
            [
                (big_r + 0.25 * big_r * ph.jcos()) * (p * t).jcos(),
                (big_r + 0.25 * big_r * ph.jcos()) * (p * t).jsin(),
                0.25 * big_r * ph.jsin(),
            ]
        };
        let (sf, sidef) = (seg as f64, side as f64);
        for i in 0..seg {
            let t = (i as f64 / sf) * 2.0 * PI;
            let (c, c2) = (c_of(t), c_of(t + 1e-3));
            let mut tg = [c2[0] - c[0], c2[1] - c[1], c2[2] - c[2]];
            let l = hypot3(tg[0], tg[1], tg[2]);
            tg = tg.map(|x| x / l);
            let mut nx = [-tg[1], tg[0], 0.0];
            let nl0 = hypot3(nx[0], nx[1], nx[2]);
            let nl = if nl0 == 0.0 || nl0.is_nan() { 1.0 } else { nl0 };
            nx = nx.map(|x| x / nl);
            let bx = [tg[1] * nx[2] - tg[2] * nx[1], tg[2] * nx[0] - tg[0] * nx[2], tg[0] * nx[1] - tg[1] * nx[0]];
            for j in 0..side {
                let a = (j as f64 / sidef) * 2.0 * PI;
                let k = |k: usize| c[k] + r * (a.jcos() * nx[k] + a.jsin() * bx[k]);
                self.v(k(0), k(1), k(2));
            }
        }
        for i in 0..seg {
            for j in 0..side {
                let a = base + i * side + j;
                let b = base + ((i + 1) % seg) * side + j;
                let c = base + ((i + 1) % seg) * side + ((j + 1) % side);
                let d = base + i * side + ((j + 1) % side);
                self.quad(a, b, c, d);
            }
        }
        self
    }
    /// A small low plant: a trunk and three crossed leaf cards (about 18 triangles), base at the origin, about 1 m tall.
    pub fn plant(&mut self) -> &mut Self {
        self.boxed([-0.03, -0.03, 0.0, 0.03, 0.03, 0.5], false);
        for k in 0..3 {
            let a = (f64::from(k) / 3.0) * PI;
            let (c, s) = (a.jcos() * 0.35, a.jsin() * 0.35);
            let p0 = self.v(-c, -s, 0.35);
            let p1 = self.v(c, s, 0.35);
            let p2 = self.v(c, s, 1.0);
            let p3 = self.v(-c, -s, 1.0);
            self.quad(p0, p1, p2, p3);
        }
        self
    }
    /// `json()`.
    pub fn json(&self) -> Value {
        json!({ "name": self.name, "positions": nums(&self.p), "indices": self.i })
    }
}

fn merged(mut base: Map<String, Value>, o: Value) -> Value {
    if let Value::Object(m) = o {
        for (k, v) in m {
            base.insert(k, v);
        }
    }
    Value::Object(base)
}
/// `mat(name, o)`.
pub fn mat(name: &str, o: Value) -> Value {
    let Value::Object(base) = json!({
        "name": name, "base_color": "#cccccc", "base_weight": 1, "base_metalness": 0, "specular_weight": 1, "specular_roughness": 0.5,
        "specular_ior": 1.5, "transmission_weight": 0, "transmission_color": "#ffffff", "thin_walled": false, "emission_color": "#ffffff",
        "emission_luminance": 0
    }) else {
        return Value::Null;
    };
    merged(base, o)
}
/// `scene(name, o)`.
pub fn scene(name: &str, o: Value) -> Value {
    let Value::Object(base) = json!({
        "format": "cadcraft-render-bench", "version": 1, "name": name, "license": "CC0-1.0",
        "source": "made by CadCraft: tools/bench/render/make-scenes.mjs", "up": [0, 0, 1], "frames": null, "scatter": [], "lights": [], "sun": null
    }) else {
        return Value::Null;
    };
    merged(base, o)
}
fn day_sky() -> Value {
    json!({ "kind": "gradient", "zenith": "#6f9fd8", "horizon": "#dfe8f1", "ground": "#9a9488", "intensity": 1 })
}
fn inst(mesh: usize, material: usize, m: &[f64; 16]) -> Value {
    json!({ "mesh": mesh, "material": material, "m": nums(m) })
}

/// `makeScenes()`: the seven scenes, by name.
pub fn make_scenes() -> Map<String, Value> {
    let mut scenes = Map::new();

    // 1. Cornell-style box (our own numbers): 2 m cube room open at the front, red left, green right, two blocks, a ceiling panel.
    {
        let mut room = Mesh::new("room");
        room.rect([0.0, 1.0, 0.0], [2.0, 2.0], [0.0, 0.0, 1.0]).rect([0.0, 1.0, 2.0], [2.0, 2.0], [0.0, 0.0, -1.0]).rect(
            [0.0, 2.0, 1.0],
            [2.0, 2.0],
            [0.0, -1.0, 0.0],
        );
        let mut left = Mesh::new("left");
        left.rect([-1.0, 1.0, 1.0], [2.0, 2.0], [1.0, 0.0, 0.0]);
        let mut right = Mesh::new("right");
        right.rect([1.0, 1.0, 1.0], [2.0, 2.0], [-1.0, 0.0, 0.0]);
        let mut tall = Mesh::new("tall");
        tall.boxed([-0.3, -0.3, 0.0, 0.3, 0.3, 1.2], false);
        let mut short = Mesh::new("short");
        short.boxed([-0.3, -0.3, 0.0, 0.3, 0.3, 0.6], false);
        scenes.insert(
            "cornell".into(),
            scene(
                "Cornell-style box",
                json!({
                    "camera": { "eye": [0, -3.4, 1], "target": [0, 1, 1], "up": [0, 0, 1], "fovY": 39 }, "image": { "w": 512, "h": 512 },
                    "env": { "kind": "black" },
                    "materials": [
                        mat("white", json!({ "base_color": "#bababa", "specular_roughness": 1 })),
                        mat("red", json!({ "base_color": "#a8251c", "specular_roughness": 1 })),
                        mat("green", json!({ "base_color": "#2f7a2c", "specular_roughness": 1 }))
                    ],
                    "meshes": [room.json(), left.json(), right.json(), tall.json(), short.json()],
                    "instances": [inst(0, 0, &I4), inst(1, 1, &I4), inst(2, 2, &I4), inst(3, 0, &trs(-0.35, 1.25, 0.0, 0.3, 1.0)), inst(4, 0, &trs(0.38, 0.65, 0.0, -0.3, 1.0))],
                    "lights": [{ "kind": "area", "p": [0, 1, 1.995], "dir": [0, 0, -1], "size": [0.5, 0.4], "color": "#fff2e0", "lumens": 2400, "on": true }],
                }),
            ),
        );
    }

    // 2. Interior: a 6 x 4 x 3 m room, a window opening on the south wall, a glass sphere, a metal box, a table, and three lamps.
    {
        let mut walls = Mesh::new("walls");
        walls
            .rect([0.0, 0.0, 0.0], [6.0, 4.0], [0.0, 0.0, 1.0])
            .rect([0.0, 0.0, 3.0], [6.0, 4.0], [0.0, 0.0, -1.0])
            .rect([-3.0, 0.0, 1.5], [4.0, 3.0], [1.0, 0.0, 0.0])
            .rect([3.0, 0.0, 1.5], [4.0, 3.0], [-1.0, 0.0, 0.0])
            .rect([0.0, 2.0, 1.5], [6.0, 3.0], [0.0, -1.0, 0.0]);
        walls
            .rect([-2.0, -2.0, 1.5], [2.0, 3.0], [0.0, 1.0, 0.0])
            .rect([2.0, -2.0, 1.5], [2.0, 3.0], [0.0, 1.0, 0.0])
            .rect([0.0, -2.0, 0.4], [2.0, 0.8], [0.0, 1.0, 0.0])
            .rect([0.0, -2.0, 2.6], [2.0, 0.8], [0.0, 1.0, 0.0]);
        let mut table = Mesh::new("table");
        table
            .boxed([-0.8, -0.45, 0.72, 0.8, 0.45, 0.76], false)
            .boxed([-0.75, -0.4, 0.0, -0.7, -0.35, 0.72], false)
            .boxed([0.7, -0.4, 0.0, 0.75, -0.35, 0.72], false)
            .boxed([-0.75, 0.35, 0.0, -0.7, 0.4, 0.72], false)
            .boxed([0.7, 0.35, 0.0, 0.75, 0.4, 0.72], false);
        let mut ball = Mesh::new("ball");
        ball.sphere(0.0, 0.0, 0.2, 0.2, 32, 20);
        let mut cube = Mesh::new("cube");
        cube.boxed([-0.15, -0.15, 0.0, 0.15, 0.15, 0.3], false);
        scenes.insert(
            "interior".into(),
            scene(
                "Interior with glass and lamps",
                json!({
                    "camera": { "eye": [-2.4, -1.4, 1.6], "target": [0.5, 0.6, 0.9], "up": [0, 0, 1], "fovY": 60 }, "image": { "w": 960, "h": 540 },
                    "env": day_sky(), "sun": { "dir": [0.35, -0.75, 0.55], "irradiance": 1000, "tint": "#fff4e5" },
                    "materials": [
                        mat("plaster", json!({ "base_color": "#e8e2d6", "specular_roughness": 0.9 })),
                        mat("oak", json!({ "base_color": "#8a6a4a", "specular_roughness": 0.45 })),
                        mat("glass", json!({ "base_color": "#ffffff", "transmission_weight": 1, "specular_roughness": 0, "thin_walled": false })),
                        mat("steel", json!({ "base_color": "#c8c8c8", "base_metalness": 1, "specular_roughness": 0.25 }))
                    ],
                    "meshes": [walls.json(), table.json(), ball.json(), cube.json()],
                    "instances": [inst(0, 0, &I4), inst(1, 1, &translation(0.5, 0.6, 0.0)), inst(2, 2, &translation(0.2, 0.55, 0.76)), inst(3, 3, &trs(0.85, 0.7, 0.76, 0.5, 1.0))],
                    "lights": [
                        { "kind": "point", "p": [-1.5, 1.2, 2.4], "color": "#ffd8a8", "lumens": 800, "size": 0.08, "on": true },
                        { "kind": "spot", "p": [1.6, -0.5, 2.9], "dir": [-0.3, 0.6, -1], "color": "#fff0dd", "lumens": 600, "angle": 50, "size": 0.06, "on": true },
                        { "kind": "area", "p": [0.5, 0.6, 2.99], "dir": [0, 0, -1], "size": [1.2, 0.3], "color": "#ffffff", "lumens": 1500, "on": true }
                    ],
                }),
            ),
        );
    }

    // 3. Exterior: 200 x 200 m ground, a house, plants scattered (tiers cap the count), sun and sky.
    {
        let mut ground = Mesh::new("ground");
        ground.rect([0.0, 0.0, 0.0], [200.0, 200.0], [0.0, 0.0, 1.0]);
        let mut house = Mesh::new("house");
        house.boxed([-5.0, -4.0, 0.0, 5.0, 4.0, 3.0], false);
        let mut roof = Mesh::new("roof");
        {
            let a = roof.v(-5.4, -4.4, 3.0);
            let b = roof.v(5.4, -4.4, 3.0);
            let c = roof.v(5.4, 4.4, 3.0);
            let d = roof.v(-5.4, 4.4, 3.0);
            let e = roof.v(-5.4, 0.0, 5.2);
            let f = roof.v(5.4, 0.0, 5.2);
            roof.quad(a, b, f, e);
            roof.quad(c, d, e, f);
            roof.tri(b, c, f);
            roof.tri(d, a, e);
        }
        let mut plant = Mesh::new("plant");
        plant.plant();
        scenes.insert(
            "exterior".into(),
            scene(
                "Exterior with scattered plants",
                json!({
                    "camera": { "eye": [-24, -30, 9], "target": [0, 0, 2], "up": [0, 0, 1], "fovY": 45 }, "image": { "w": 1280, "h": 720 },
                    "env": day_sky(), "sun": { "dir": [-0.4, -0.55, 0.73], "irradiance": 1000, "tint": "#fff4e5" },
                    "materials": [
                        mat("grass", json!({ "base_color": "#5d7a3a", "specular_roughness": 0.95 })),
                        mat("render", json!({ "base_color": "#d8d0c0", "specular_roughness": 0.8 })),
                        mat("tiles", json!({ "base_color": "#8c3b2a", "specular_roughness": 0.6 })),
                        mat("leaves", json!({ "base_color": "#3f6b2a", "specular_roughness": 0.7 }))
                    ],
                    "meshes": [ground.json(), house.json(), roof.json(), plant.json()],
                    "instances": [inst(0, 0, &I4), inst(1, 1, &I4), inst(2, 2, &I4)],
                    "scatter": [{ "mesh": 3, "material": 3, "seed": 20_261_022, "area": [-95, -95, 95, 95], "avoid": [[-7, -6, 7, 6]], "scale": [0.6, 1.6],
                                  "count": { "cpu": 20000, "gpu-low": 100_000, "gpu-high": 1_000_000 } }],
                }),
            ),
        );
    }

    // 4. Product shot: a torus knot on a plinth in a white studio.
    {
        let mut knot = Mesh::new("knot");
        knot.knot(0.5, 0.12, 2.0, 3.0, 160, 12);
        let mut plinth = Mesh::new("plinth");
        plinth.boxed([-0.8, -0.8, -0.7, 0.8, 0.8, -0.6], false);
        scenes.insert(
            "product".into(),
            scene(
                "Product shot",
                json!({
                    "camera": { "eye": [1.6, -2.2, 0.9], "target": [0, 0, -0.1], "up": [0, 0, 1], "fovY": 35 }, "image": { "w": 800, "h": 800 },
                    "env": { "kind": "gradient", "zenith": "#ffffff", "horizon": "#f2f2f2", "ground": "#d9d9d9", "intensity": 1.2 },
                    "materials": [
                        mat("paint", json!({ "base_color": "#b0201c", "specular_roughness": 0.3, "coat_weight": 1, "coat_roughness": 0.05, "coat_ior": 1.5 })),
                        mat("plinth", json!({ "base_color": "#f0f0f0", "specular_roughness": 0.8 }))
                    ],
                    "meshes": [knot.json(), plinth.json()],
                    "instances": [inst(0, 0, &I4), inst(1, 1, &I4)],
                    "lights": [{ "kind": "area", "p": [-1.2, -1.2, 1.5], "dir": [0.5, 0.5, -0.7], "size": [1, 1], "color": "#ffffff", "lumens": 4000, "on": true }],
                }),
            ),
        );
    }

    // 5. Animated: nine boxes turning and rising over 24 frames.
    {
        let mut cube = Mesh::new("cube");
        cube.boxed([-0.25, -0.25, 0.0, 0.25, 0.25, 0.5], false);
        let mut floor = Mesh::new("floor");
        floor.rect([0.0, 0.0, 0.0], [8.0, 8.0], [0.0, 0.0, 1.0]);
        let mut insts = vec![inst(1, 1, &I4)];
        let mut keys: Vec<Value> = Vec::new();
        for k in 0..9u32 {
            let (x, y) = ((f64::from(k % 3) - 1.0) * 1.2, (f64::from(k / 3) - 1.0) * 1.2);
            insts.push(inst(0, 0, &trs(x, y, 0.0, 0.0, 1.0)));
            let ks: Vec<Value> = [0.0, 12.0, 23.0]
                .iter()
                .map(|&f| {
                    let turn = if k % 2 != 0 { 1.0 } else { -1.0 };
                    json!({ "frame": f, "m": nums(&trs(x, y, f / 23.0 * (0.3 + f64::from(k) * 0.1), f / 23.0 * PI * turn, 1.0)) })
                })
                .collect();
            keys.push(json!({ "instance": k + 1, "keys": ks }));
        }
        scenes.insert(
            "anim".into(),
            scene(
                "Animated boxes",
                json!({
                    "camera": { "eye": [4, -5, 3.5], "target": [0, 0, 0.4], "up": [0, 0, 1], "fovY": 40 }, "image": { "w": 640, "h": 360 },
                    "env": day_sky(), "sun": { "dir": [0.3, -0.5, 0.8], "irradiance": 1000, "tint": "#fff4e5" },
                    "materials": [
                        mat("blue", json!({ "base_color": "#3f6fb0", "specular_roughness": 0.35 })),
                        mat("floor", json!({ "base_color": "#bdb8ad", "specular_roughness": 0.9 }))
                    ],
                    "meshes": [cube.json(), floor.json()], "instances": insts, "frames": { "count": 24, "keys": keys },
                }),
            ),
        );
    }

    // 6. Furnaces (RENDER-SPEC section 9): a white Lambert sphere (albedo 1) and a smooth glass sphere in a uniform environment of
    //    radiance 1: every pixel converges to 1.
    {
        let mut s = Mesh::new("sphere");
        s.sphere(0.0, 0.0, 0.0, 1.0, 48, 32);
        let base = |materials: Value| {
            json!({
                "camera": { "eye": [0, -4, 0], "target": [0, 0, 0], "up": [0, 0, 1], "fovY": 40 }, "image": { "w": 64, "h": 64 },
                "env": { "kind": "uniform", "radiance": 1 }, "meshes": [s.json()], "instances": [inst(0, 0, &I4)], "materials": materials,
            })
        };
        scenes.insert(
            "furnace-diffuse".into(),
            scene(
                "Furnace: white diffuse sphere",
                base(json!([mat("white", json!({ "base_color": "#ffffff", "specular_weight": 0, "specular_roughness": 1 }))])),
            ),
        );
        scenes.insert(
            "furnace-glass".into(),
            scene(
                "Furnace: smooth glass sphere",
                base(json!([mat("glass", json!({ "base_color": "#ffffff", "transmission_weight": 1, "specular_roughness": 0 }))])),
            ),
        );
    }
    scenes
}
