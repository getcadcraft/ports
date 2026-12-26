//! lessons-data.js — ModelCraft's guided lessons (EG.23; MW.223): the steps and the questions each step asks, and the
//! hole facts two of the steps read. The engine and the panel are the shell's. "Through" is read from the surface itself
//! (Euler–Poincaré): for a closed piece V − E + 2F − L = 2 − 2g, L counting every loop of every face, so a piece with
//! g ≥ 1 tunnels gives 0 or less. A pocket that stops inside the solid keeps 2.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::def::Def;
use crate::firstmodel::{Facts, Shell, VOL_EPS, shells};
use crate::model::Model;
use crate::vec::{M4, ident};

/// What one shell says about holes: a face with a hole in it (`inner`) and its Euler characteristic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PieceFacts {
    pub inner: bool,
    pub chi: f64,
}

/// `pieceFacts(def, piece)`.
pub fn piece_facts(def: &Def, piece: &Shell) -> PieceFacts {
    let mut verts: HashSet<u64> = HashSet::new();
    if let Some(m) = &def.mesh {
        // a mesh's faces have no inner loops: V − E + F, every edge of a closed piece shared by two corners
        let mut corners = 0.0;
        for f in &piece.faces {
            for h in m.face_corners(*f as i32) {
                verts.insert(f64::from(m.half_edge_vertex(h)).to_bits());
                corners += 1.0;
            }
        }
        return PieceFacts { inner: false, chi: verts.len() as f64 - corners / 2.0 + piece.faces.len() as f64 };
    }
    let mut edges: HashSet<(u64, u64)> = HashSet::new();
    let (mut loops, mut inner) = (0.0, false);
    for fid in &piece.faces {
        let Some(f) = def.faces.get(*fid) else { continue };
        if f.loops.len() > 1 {
            inner = true;
        }
        for l in &f.loops {
            loops += 1.0;
            for (i, a) in l.iter().enumerate() {
                let b = l[(i + 1) % l.len()];
                verts.insert(a.to_bits());
                let k = if *a < b { (a.to_bits(), b.to_bits()) } else { (b.to_bits(), a.to_bits()) };
                edges.insert(k);
            }
        }
    }
    PieceFacts { inner, chi: verts.len() as f64 - edges.len() as f64 + 2.0 * piece.faces.len() as f64 - loops }
}

/// What the model has: a shown solid with a face with a hole in it, and a tunnel right through one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoleFacts {
    pub inner: bool,
    pub through: bool,
}

/// `holeFacts(model)`.
pub fn hole_facts(model: &Model) -> HoleFacts {
    let (mut inner, mut through) = (false, false);
    let id: M4 = ident();
    model.walk_shown("root", &id, &mut |def: &Def, _m: &M4, _p: &[f64], _c: Option<&str>| {
        if inner && through {
            return true;
        }
        for p in shells(def) {
            if !p.closed || !p.volume.is_some_and(|v| v.abs() > VOL_EPS) {
                continue;
            }
            let f = piece_facts(def, &p);
            if f.inner {
                inner = true;
            }
            if f.chi <= 0.0 {
                through = true;
            }
        }
        true
    });
    HoleFacts { inner: inner || through, through }
}

/// `modelLessons(tr, mc)`: the lessons as data (`tr` = the app's `t`); a step is done by a probe or by an event the
/// page sends ('print.check', 'print.read', 'print.export').
pub fn model_lessons(tr: &dyn Fn(&str) -> String) -> Vec<Value> {
    let step = |lesson: &str, id: &str, done: Value| json!({"id": id, "text": tr(&format!("mc.lesson.{lesson}.{id}")), "hints": [tr(&format!("mc.lesson.{lesson}.{id}.h1"))], "done": done});
    let lesson = |id: &str, key: &str, steps: Vec<Value>| {
        json!({"id": format!("modelcraft.{id}"), "title": tr(&format!("mc.lesson.{key}.title")), "intro": tr(&format!("mc.lesson.{key}.intro")),
            "level": "beginner", "steps": steps, "badge": {"title": tr(&format!("mc.lesson.{key}.badge"))}})
    };
    let probe = |n: &str| json!({"probe": n});
    let event = |n: &str| json!({"event": n});
    vec![
        lesson(
            "first-model",
            "first",
            vec![
                step("first", "face", probe("mc-face")),
                step("first", "solid", probe("mc-solid")),
                step("first", "group", probe("mc-group")),
                step("first", "print", probe("mc-print")),
            ],
        ),
        lesson(
            "cut-a-hole",
            "hole",
            vec![
                step("hole", "solid", probe("mc-solid")),
                step("hole", "circle", probe("mc-outline")),
                step("hole", "through", probe("mc-through")),
            ],
        ),
        lesson(
            "ready-to-print",
            "print",
            vec![
                step("print", "solid", probe("mc-solid")),
                step("print", "check", event("print.check")),
                step("print", "read", event("print.read")),
                step("print", "export", event("print.export")),
            ],
        ),
    ]
}

/// The probes `modelLessons` returns, each safe to call by itself: a throwing probe is false. `facts` = what
/// `guideFacts()` answered (None: it threw).
pub fn lesson_probe(name: &str, facts: Option<&Facts>, hole: &dyn Fn() -> HoleFacts) -> bool {
    match name {
        "mc-face" => facts.is_some_and(|f| f.face),
        "mc-solid" => facts.is_some_and(|f| f.solid),
        "mc-group" => facts.is_some_and(|f| f.group),
        "mc-print" => facts.is_some_and(|f| f.print),
        "mc-outline" => hole().inner,
        "mc-through" => hole().through,
        _ => false,
    }
}
