//! landscape/paving-patterns.js (0.17.0): more paving patterns for the Landscape workspace. Each one writes the joint lines of
//! a unit layout over a box in the paving's own frame (x along the courses, y across them). All are the same every time (the
//! random ones use a seeded generator keyed to the course).

use crate::geo::P2;
use crate::js::{self, int32};

pub const NEW_KINDS: [&str; 6] = ["bond3", "basketweave", "ashlar", "flagstone", "setts", "hexagon"];

fn imul(a: u32, b: u32) -> u32 {
    a.wrapping_mul(b)
}
/// `seeded(seed)`: the generator the ashlar course lengths come from.
pub struct Seeded {
    s: u32,
}
impl Seeded {
    pub fn new(seed: f64) -> Seeded {
        Seeded { s: int32(seed) as i32 as u32 }
    }
    pub fn next_f64(&mut self) -> f64 {
        self.s = self.s.wrapping_add(0x6D2B_79F5);
        let mut t = self.s;
        t = imul(t ^ (t >> 15), t | 1);
        t ^= t.wrapping_add(imul(t ^ (t >> 7), t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}
/// `hash2(i, j)`: a number in [0, 1) from two whole numbers.
pub fn hash2(i: f64, j: f64) -> f64 {
    let mut h = imul(int32(i) as i32 as u32, 374_761_393).wrapping_add(imul(int32(j) as i32 as u32, 668_265_263));
    h = imul(h ^ (h >> 13), 1_274_126_177);
    f64::from(h ^ (h >> 16)) / 4_294_967_296.0
}

fn pt(x: f64, y: f64) -> P2 {
    P2 { x, y }
}

/// `pavingSegments(kind, { x0, y0, x1, y1, w, l, joint }, add)`: false when `add` said the cap is reached.
#[allow(clippy::too_many_arguments)]
pub fn paving_segments(
    kind: &str,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    w: f64,
    l: f64,
    joint: f64,
    add: &mut dyn FnMut(P2, P2) -> bool,
) -> bool {
    let ww = w + joint;
    let lg = l + joint;
    let eps = 1e-9 * js::max(js::max(1.0, x1 - x0), y1 - y0);
    let mut line = |x1_: f64, y1_: f64, x2: f64, y2: f64| add(pt(x1_, y1_), pt(x2, y2));
    match kind {
        "bond3" => {
            let mut k = 1.0;
            while y0 + k * ww < y1 - eps {
                if !line(x0, y0 + k * ww, x1, y0 + k * ww) {
                    return false;
                }
                k += 1.0;
            }
            let mut row = 0.0;
            while y0 + row * ww < y1 - eps {
                let y = y0 + row * ww;
                let shift = (row % 3.0) * lg / 3.0;
                let mut k = 0.0;
                while x0 + shift + k * lg < x1 - eps {
                    let x = x0 + shift + k * lg;
                    if x > x0 + eps && !line(x, y, x, y + ww) {
                        return false;
                    }
                    k += 1.0;
                }
                row += 1.0;
            }
            true
        }
        "basketweave" => {
            let s = lg;
            let mut k = 1.0;
            while y0 + k * s < y1 - eps {
                if !line(x0, y0 + k * s, x1, y0 + k * s) {
                    return false;
                }
                k += 1.0;
            }
            let mut k = 1.0;
            while x0 + k * s < x1 - eps {
                if !line(x0 + k * s, y0, x0 + k * s, y1) {
                    return false;
                }
                k += 1.0;
            }
            let mut j = 0.0;
            while y0 + j * s < y1 - eps {
                let mut i = 0.0;
                while x0 + i * s < x1 - eps {
                    let (bx, by) = (x0 + i * s, y0 + j * s);
                    let ok = if (i + j) % 2.0 == 0.0 {
                        line(bx, by + s / 2.0, bx + s, by + s / 2.0)
                    } else {
                        line(bx + s / 2.0, by, bx + s / 2.0, by + s)
                    };
                    if !ok {
                        return false;
                    }
                    i += 1.0;
                }
                j += 1.0;
            }
            true
        }
        "ashlar" => {
            let heights = [ww, ww * 1.5, ww * 2.0];
            let mut y = y0;
            let mut row = 0.0;
            while y < y1 - eps {
                let h = heights[(row % 3.0) as usize];
                if row > 0.0 && !line(x0, y, x1, y) {
                    return false;
                }
                let mut rnd = Seeded::new(row * 7919.0 + 11.0);
                let lens: Vec<f64> = (0..7).map(|_| lg * (0.6 + rnd.next_f64() * 0.9)).collect();
                let period: f64 = lens.iter().fold(0.0, |a, b| a + b);
                let mut x = ((x0 / period).floor() - 1.0) * period;
                let mut k = 0usize;
                while x < x1 + period {
                    x += lens[k % 7];
                    if x > x0 + eps && x < x1 - eps && !line(x, y, x, js::min(y + h, y1)) {
                        return false;
                    }
                    k += 1;
                }
                y += h;
                row += 1.0;
            }
            true
        }
        "setts" => {
            let s = js::max(w, joint * 2.0);
            let step = s + joint;
            let mut row = (y0 / step).floor() - 1.0;
            while row * step < y1 {
                let off = if row % 2.0 != 0.0 { step / 2.0 } else { 0.0 };
                let mut col = ((x0 - off) / step).floor() - 1.0;
                while col * step + off < x1 {
                    let (x, y) = (col * step + off, row * step);
                    if !(x + s < x0 || x > x1 || y + s < y0 || y > y1) {
                        let c = [pt(x, y), pt(x + s, y), pt(x + s, y + s), pt(x, y + s)];
                        for e in 0..4 {
                            if !add(c[e], c[(e + 1) % 4]) {
                                return false;
                            }
                        }
                    }
                    col += 1.0;
                }
                row += 1.0;
            }
            true
        }
        "hexagon" => {
            let r = lg / 2.0;
            let hh = 3.0_f64.sqrt() / 2.0 * r;
            let mut i = ((x0 - r * 2.0) / (1.5 * r)).floor();
            while i * 1.5 * r < x1 + r {
                let mut j = ((y0 - 2.0 * hh) / (2.0 * hh)).floor() - 1.0;
                while j * 2.0 * hh < y1 + hh {
                    let cx = i * 1.5 * r;
                    let cy = (j + (((i % 2.0) + 2.0) % 2.0) * 0.5) * 2.0 * hh;
                    let v = [
                        pt(cx + r, cy),
                        pt(cx + r / 2.0, cy + hh),
                        pt(cx - r / 2.0, cy + hh),
                        pt(cx - r, cy),
                        pt(cx - r / 2.0, cy - hh),
                        pt(cx + r / 2.0, cy - hh),
                    ];
                    if !(cx + r < x0 || cx - r > x1 || cy + hh < y0 || cy - hh > y1) {
                        for e in [[1usize, 2usize], [2, 3], [3, 4]] {
                            if !add(v[e[0]], v[e[1]]) {
                                return false;
                            }
                        }
                    }
                    j += 1.0;
                }
                i += 1.0;
            }
            true
        }
        "flagstone" => {
            let s = lg * 1.2;
            let jj = 0.32 * s;
            let p = |i: f64, j: f64| pt(i * s + (hash2(i, j) - 0.5) * 2.0 * jj, j * s + (hash2(j + 977.0, i - 313.0) - 0.5) * 2.0 * jj);
            let mut j = (y0 / s).floor() - 1.0;
            while j * s < y1 + s {
                let mut i = (x0 / s).floor() - 1.0;
                while i * s < x1 + s {
                    let a = p(i, j);
                    if !(a.x < x0 - s || a.x > x1 + s || a.y < y0 - s || a.y > y1 + s) {
                        if !add(a, p(i + 1.0, j)) {
                            return false;
                        }
                        if !add(a, p(i, j + 1.0)) {
                            return false;
                        }
                    }
                    i += 1.0;
                }
                j += 1.0;
            }
            true
        }
        _ => true,
    }
}
