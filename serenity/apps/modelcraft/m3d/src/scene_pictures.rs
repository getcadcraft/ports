//! scene-pictures.js (0.14 MW.267): the small picture each scene keeps, the DOM-free part: the picture ids and the
//! model's fingerprint (what a picture would show, apart from what a scene itself saves). A mesh definition is
//! fingerprinted by its base mesh (the page's modifier hooks have no counterpart here).

use std::collections::HashMap;

use crate::def::Def;
use crate::js::round;
use crate::model::Model;

pub const PIC_MAX_CHARS: f64 = 20000.0;
pub const PIC_WIDTH: f64 = 240.0;

/// `newPid()`: 'p' + the session's tag + a counter in base 36 (the session tag is random in the page: pass one).
pub struct Pids {
    session: String,
    n: u64,
}
impl Pids {
    /// `session` = `Math.floor(Math.random() * 36 ** 6).toString(36)`.
    pub fn new(session: u32) -> Pids {
        Pids { session: base36(u64::from(session)), n: 0 }
    }
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> String {
        self.n += 1;
        format!("p{}{}", self.session, base36(self.n))
    }
}
fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut d = Vec::new();
    while n > 0 {
        d.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    d.reverse();
    String::from_utf8(d).unwrap_or_default()
}

/// `x | 0`: ToInt32.
fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    x.trunc().rem_euclid(4294967296.0) as u32 as i32
}
fn mix(h: u32, x: i32) -> u32 {
    ((h as i32) ^ x).wrapping_mul(0x0100_0193_i32) as u32
}
fn num(h: u32, x: f64) -> u32 {
    mix(h, to_int32(round(x * 1e5)))
}
fn str_(mut h: u32, s: &str) -> u32 {
    for u in s.encode_utf16() {
        h = mix(h, i32::from(u));
    }
    h
}

const BASIS: u32 = 0x811c_9dc5;

fn of_def(model: &Model, def: &Def, depth: u32, memo: &mut HashMap<String, u32>) -> u32 {
    if let Some(h) = memo.get(&def.id) {
        return *h;
    }
    let mut h = BASIS;
    memo.insert(def.id.clone(), h);
    if let Some(s) = &def.mesh {
        for v in 0..s.nv {
            if !s.vert_dead(v as i32) {
                let p = s.pos(v as i32);
                h = num(num(num(h, p[0]), p[1]), p[2]);
            }
        }
        h = mix(h, to_int32(s.face_count() as f64));
    } else {
        let mut sum: u32 = 0;
        for p in def.verts.values() {
            sum = sum.wrapping_add(num(num(num(BASIS, p[0]), p[1]), p[2]));
        }
        h = mix(h, sum as i32);
        sum = 0;
        for f in def.faces.values() {
            let mut a = BASIS;
            for l in &f.loops {
                for id in l {
                    if let Some(p) = def.verts.get(*id) {
                        a = num(num(num(a, p[0]), p[1]), p[2]);
                    }
                }
            }
            // the other keys of a face, sorted: color, hidden
            if let Some(c) = f.color.as_deref().filter(|c| !c.is_empty()) {
                a = str_(str_(a, "color"), c);
            }
            if f.hidden {
                a = str_(str_(a, "hidden"), "true");
            }
            sum = sum.wrapping_add(a);
        }
        h = mix(mix(h, sum as i32), to_int32(def.edges.len() as f64));
    }
    let mut sum: u32 = 0;
    for inst in def.insts.values() {
        let mut a = match model.defs.get(&inst.def) {
            Some(d) if depth < 32 => of_def(model, d, depth + 1, memo),
            _ => 0,
        };
        for x in inst.m {
            a = num(a, x);
        }
        // val(a, inst.color): nothing → mix(a, 1), else the text
        let v = match inst.color.as_deref() {
            None => mix(a, 1),
            Some(c) => str_(a, c),
        };
        sum = sum.wrapping_add(v);
    }
    h = mix(h, sum as i32);
    memo.insert(def.id.clone(), h);
    h
}

/// `modelMark(model)`: a short hex fingerprint of what is placed from the top of the model.
pub fn model_mark(model: &Model) -> String {
    let mut memo: HashMap<String, u32> = HashMap::new();
    let Some(root) = model.root() else { return String::new() };
    let mut h = of_def(model, root, 0, &mut memo);
    for s in model.sections.values() {
        for x in s.p.iter().chain(s.n.iter()) {
            h = num(h, *x);
        }
    }
    format!("{h:08x}")
}
