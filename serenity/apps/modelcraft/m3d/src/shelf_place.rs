//! shapes-shelf-place.js and shapes-shelf-touch.js (0.15 MW.608, 0.16 MW.1091) — what the 0.14 port
//! ([`crate::shapesplace`]) does not have: the size handles (`handleSizes`, `handlePoint`, `sizeFromDrag`,
//! `localDrag`), "From the middle" resizing (`meshMiddle`, `keepMiddle`, `middleRate`, the stored switch), the
//! recipe kept with a mesh (`meshSig`, `recipeOf`), and the press-and-hold-then-drag rule for a finger or a pen
//! (`touchDrag`).
//!
//! Handles are only given for recipes whose handle sits by the size's name (width, size, run: x across the middle;
//! depth, length: y across the middle; height, thickness: z; radius: outwards), which is every recipe of
//! [`crate::shapeshelf`]. The 0.16 recipes that place their own handles (the entry stair, the grated deck …) carry
//! an `at` function the JS reads; those are not in this table.

use std::collections::HashMap;

use crate::mesh_ws::{Bounds, Mesh};
use crate::shapeshelf::{clamp_sizes, make_shape, shape_sizes};
use crate::shapesextra::MineStorage;
use crate::vec::{M4, P3, mmul, translation};

pub const FROM_MIDDLE_KEY: &str = "cc-mc-size-from-middle";

/// `DIRS` and `withDir`: the direction a size named `k` can be dragged in, and whether it is measured across the
/// middle (`half`).
pub fn with_dir(k: &str) -> Option<(char, bool)> {
    match k {
        "width" | "size" | "run" => Some(('x', true)),
        "depth" | "length" => Some(('y', true)),
        "height" | "thickness" => Some(('z', false)),
        "radius" => Some(('r', false)),
        _ => None,
    }
}

/// One size with a direction (`handleSizes`).
#[derive(Clone, Debug, PartialEq)]
pub struct Handle {
    pub k: &'static str,
    pub dir: char,
    pub half: bool,
    pub min: f64,
    pub max: f64,
}

/// The sizes of recipe `id` that have a direction, in recipe order (the whole-number sizes stay in the panel).
pub fn handle_sizes(id: &str) -> Vec<Handle> {
    shape_sizes(id)
        .unwrap_or_default()
        .into_iter()
        .filter(|q| !q.int)
        .filter_map(|q| with_dir(q.k).map(|(dir, half)| Handle { k: q.k, dir, half, min: q.min, max: q.max }))
        .collect()
}

/// `meshSig`: counts and box of a mesh as a short text.
pub fn mesh_sig(vertex_count: usize, face_count: usize, bounds: Option<&Bounds>) -> String {
    let r = |x: f64| crate::js::num_str(crate::js::round(x * 1e6));
    let b = bounds.map_or(String::new(), |b| b.min.iter().chain(b.max.iter()).map(|x| r(*x)).collect::<Vec<_>>().join(","));
    format!("{vertex_count}:{face_count}:{b}")
}

/// `recipeOf(id, sizes, mesh)`: `(id, sizes, sig)`.
pub fn recipe_of(id: &str, sizes: &HashMap<String, f64>, sig: &str) -> (String, HashMap<String, f64>, String) {
    (id.to_string(), sizes.clone(), sig.to_string())
}

/// Where the handle of size `k` sits in the shape's own axes (`handlePoint`), or `None` for a size without one.
pub fn handle_point(id: &str, sizes: &HashMap<String, f64>, k: &str) -> Option<P3> {
    let h = handle_sizes(id).into_iter().find(|q| q.k == k)?;
    let v = sizes.get(k).copied().unwrap_or(f64::NAN);
    let f = if h.half { v / 2.0 } else { v };
    let up = match sizes.get("height") {
        Some(hh) if hh.is_finite() && h.dir != 'z' => hh / 2.0,
        _ => 0.0,
    };
    Some(match h.dir {
        'z' => [0.0, 0.0, f],
        'y' => [0.0, f, up],
        _ => [f, 0.0, up],
    })
}

/// A world vector in the axes of a placement matrix (`localDrag`; a scaled placement is allowed).
pub fn local_drag(drag: P3, m: &M4) -> P3 {
    let mut out = [0.0; 3];
    for (i, o) in out.iter_mut().enumerate() {
        let a = [m[i * 4], m[i * 4 + 1], m[i * 4 + 2]];
        let d = |x: P3, y: P3| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
        let l = d(a, a);
        let l = if l == 0.0 { 1.0 } else { l };
        *o = d(drag, a) / l;
    }
    out
}

/// The middle of a box (`meshMiddle` on its bounds): the origin for none.
pub fn middle_of_bounds(b: Option<&Bounds>) -> P3 {
    b.map_or([0.0; 3], |b| [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0])
}
/// `meshMiddle(mesh)`.
pub fn mesh_middle(mesh: &Mesh) -> P3 {
    middle_of_bounds(mesh.bounds().as_ref())
}
/// `keepMiddle(local, oldMesh, newMesh)`: the placement matrix that puts the new middle where the old one was.
pub fn keep_middle_of(local: &M4, old: P3, new: P3) -> M4 {
    mmul(local, &translation([old[0] - new[0], old[1] - new[1], old[2] - new[2]]))
}
pub fn keep_middle(local: &M4, old: &Mesh, new: &Mesh) -> M4 {
    keep_middle_of(local, mesh_middle(old), mesh_middle(new))
}

/// `middleRate(id, sizes, k)`: how far the handle of size `k` moves away from the middle per unit of that size.
pub fn middle_rate(id: &str, sizes: &HashMap<String, f64>, k: &str) -> Option<f64> {
    let h = handle_sizes(id).into_iter().find(|q| q.k == k)?;
    let i = match h.dir {
        'r' | 'x' => 0,
        'y' => 1,
        _ => 2,
    };
    let at = |v: f64| -> Option<(f64, f64)> {
        let mut raw = sizes.clone();
        raw.insert(k.to_string(), v);
        let s = clamp_sizes(id, Some(&raw))?;
        let solid = make_shape(id, Some(&s))?;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &solid.pts {
            lo = lo.min(p[i]);
            hi = hi.max(p[i]);
        }
        let off = handle_point(id, &s, k)?[i] - (lo + hi) / 2.0;
        Some((s.get(k).copied().unwrap_or(f64::NAN), off))
    };
    let v = sizes.get(k).copied().unwrap_or(f64::NAN);
    let step = (v.abs() * 0.01).max(1e-6);
    let a = at(v)?;
    let up = at(v + step);
    let b = match up {
        Some(u) if u.0 != v => u,
        _ => at(v - step)?,
    };
    if a.0 == b.0 {
        return None;
    }
    let rate = (b.1 - a.1) / (b.0 - a.0);
    if rate > 0.05 { Some(rate) } else { None }
}

/// The size `k` of recipe `id` after the handle is dragged by `drag` (a vector in the shape's own axes) from the
/// sizes `from`: `sizeFromDrag`. `None` for a size without a direction.
pub fn size_from_drag(id: &str, k: &str, from: &HashMap<String, f64>, drag: P3, step: f64, rate: Option<f64>) -> Option<f64> {
    let h = handle_sizes(id).into_iter().find(|q| q.k == k)?;
    let comp = match h.dir {
        'r' | 'x' => drag[0],
        'y' => drag[1],
        _ => drag[2],
    };
    let f = from.get(k).copied().unwrap_or(f64::NAN);
    let mul = match rate {
        Some(r) if r != 0.0 => 1.0 / r,
        _ => {
            if h.half {
                2.0
            } else {
                1.0
            }
        }
    };
    let mut v = f + comp * mul;
    if step > 0.0 {
        v = crate::js::round(v / step) * step;
    }
    Some(h.min.max(v.min(h.max)))
}

/// `loadFromMiddle(storage)`: the "From the middle" switch kept in this browser.
pub fn load_from_middle(st: &dyn MineStorage) -> bool {
    st.get_item(FROM_MIDDLE_KEY).as_deref() == Some("1")
}
/// `saveFromMiddle(storage, on)`: false when the store refuses.
pub fn save_from_middle(st: &mut dyn MineStorage, on: bool) -> bool {
    st.set_item(FROM_MIDDLE_KEY, if on { "1" } else { "0" })
}

/// What a press-and-hold-then-drag helper answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    Wait,
    Scroll,
    Drag,
    Drop,
    None,
}
impl Touch {
    pub fn word(self) -> &'static str {
        match self {
            Touch::Wait => "wait",
            Touch::Scroll => "scroll",
            Touch::Drag => "drag",
            Touch::Drop => "drop",
            Touch::None => "none",
        }
    }
}
/// The state of a [`TouchDrag`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchState {
    Idle,
    Holding,
    Armed,
    Done,
}

/// `touchDrag({holdMs, slop})` of shapes-shelf-touch.js: feed it down / move / up / cancel.
#[derive(Clone, Debug)]
pub struct TouchDrag {
    pub hold_ms: f64,
    pub slop: f64,
    pub state: TouchState,
    x0: f64,
    y0: f64,
    t0: f64,
}
impl Default for TouchDrag {
    fn default() -> Self {
        Self::new(250.0, 10.0)
    }
}
impl TouchDrag {
    pub fn new(hold_ms: f64, slop: f64) -> Self {
        Self { hold_ms, slop, state: TouchState::Idle, x0: 0.0, y0: 0.0, t0: 0.0 }
    }
    fn far(&self, x: f64, y: f64) -> bool {
        (x - self.x0).hypot(y - self.y0) > self.slop
    }
    pub fn down(&mut self, x: f64, y: f64, t: f64) -> Touch {
        self.state = TouchState::Holding;
        self.x0 = x;
        self.y0 = y;
        self.t0 = t;
        Touch::Wait
    }
    pub fn mv(&mut self, x: f64, y: f64, t: f64) -> Touch {
        match self.state {
            TouchState::Holding => {
                if t - self.t0 >= self.hold_ms {
                    self.state = TouchState::Armed;
                    return Touch::Drag;
                }
                if self.far(x, y) {
                    self.state = TouchState::Done;
                    return Touch::Scroll;
                }
                Touch::Wait
            }
            TouchState::Armed => Touch::Drag,
            _ => Touch::None,
        }
    }
    /// The hold time has passed with no move: arm it.
    pub fn arm(&mut self, t: f64) -> bool {
        if self.state == TouchState::Holding && t - self.t0 >= self.hold_ms {
            self.state = TouchState::Armed;
            return true;
        }
        false
    }
    pub fn up(&mut self, _x: f64, _y: f64, t: f64) -> Touch {
        let was = self.state;
        self.state = TouchState::Done;
        if was == TouchState::Armed {
            return Touch::Drop;
        }
        if was == TouchState::Holding && t - self.t0 >= self.hold_ms {
            return Touch::Drop;
        }
        Touch::None
    }
    pub fn cancel(&mut self) -> Touch {
        self.state = TouchState::Done;
        Touch::None
    }
}
