//! reblend.js (0.16 MW.1353, 0.17.0): the data and checks of "Replace a round".
//!
//! `reblend { faces: [FaceRef] (round or chamfer faces; a side edge picked in the view is stored as the blend face it borders),
//! kind: 'fillet' | 'chamfer' | '' (as each is), size: mm (a fillet's radius, a chamfer's distance; 0 = as found) }`. Built by the mesh
//! kernel (reblend-mesh.js): each blend is closed to its sharp edge (defeature.js), then the new one is cut.
//!
//! Not here: `blendAt` and `blendBesideEdge` (they run `defeature` of defeature.js, which this tree does not have), the labels and the
//! `registerParamField` call (UI and registry).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::re;
use crate::readers::{self as rd, Ctx};
use serde_json::Value;

pub const MAX_REBLEND_FACES: usize = 64;
/// `REBLEND_BASE`: the base name of a new feature.
pub const REBLEND_BASE: &str = "Reblend";

/// `reblendProblem(f)`: the one thing wrong with the values, as a language key, or None.
pub fn reblend_problem(f: &Value) -> Option<&'static str> {
    if !matches!(f.get("kind").and_then(Value::as_str), Some("" | "fillet" | "chamfer")) {
        return Some("reblend.err.kind");
    }
    if !jv::finite(f.get("size")).is_some_and(|s| (0.0..=1e5).contains(&s)) {
        return Some("reblend.err.size");
    }
    None
}

/// What `isChamfer` is asked about a flat face: its normal and the two beside it, and the widths of the three.
#[derive(Clone, Copy, Debug)]
pub struct Probe {
    pub n: Option<[f64; 3]>,
    pub n_a: [f64; 3],
    pub n_b: [f64; 3],
    pub width: f64,
    pub width_a: f64,
    pub width_b: f64,
}

/// `isChamfer(probe, name)`: is a flat face that defeature could close really a chamfer? A built chamfer says so by its name; on an
/// opened file it must be narrower than both faces beside it and lean between them (else any wall of a block would pass).
pub fn is_chamfer(probe: &Probe, name: Option<&Value>) -> bool {
    let s = js::str_of(name);
    if s.match_indices(".bevel").any(|(i, m)| matches!(s.get(i + m.len()..).and_then(|r| r.chars().next()), None | Some(':'))) {
        return true;
    }
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let Some(n) = probe.n else { return false };
    probe.width < js::min(probe.width_a, probe.width_b) * (1.0 - 1e-6) && dot(n, probe.n_a) > 0.15 && dot(n, probe.n_b) > 0.15
}

/// `readReblend(f, g, c)`: read the file's step `f` into the feature `g` (changed in place), or the error text.
pub fn read_reblend(f: &Value, g: &mut Value, c: &Ctx) -> Result<(), String> {
    let gname = js::string_of(g.get("name"));
    let need = |ok: bool, key: &str| if ok { Ok(()) } else { Err(t(key, &[("name", F::S(gname.clone()))])) };
    need(jv::as_arr(f.get("faces")).is_some_and(|a| a.len() <= MAX_REBLEND_FACES), "model.file.bad.its_face_list")?;
    let mut faces = Vec::new();
    for r in jv::arr(f.get("faces")) {
        let ok =
            jv::truthy(Some(r)) && rd::good_name(r.get("name")) && re::name_features(jv::s(r, "name")).iter().all(|x| c.ids.contains(x));
        need(ok, "model.file.bad.a_face_reference")?;
        let at_ok = r.get("at").is_none()
            || jv::as_arr(r.get("at"))
                .is_some_and(|a| a.len() == 3 && a.iter().all(|x| jv::finite(Some(x)).is_some_and(|v| js::abs(v) <= 1e9)));
        need(at_ok, "model.file.bad.a_face_position")?;
        let mut o = jv::obj(vec![("name", r.get("name").cloned().unwrap_or(Value::Null))]);
        if jv::truthy(r.get("at")) {
            jv::set(&mut o, "at", Value::Array(jv::arr(r.get("at")).to_vec()));
        }
        faces.push(o);
    }
    jv::set(g, "faces", Value::Array(faces));
    jv::set(g, "kind", f.get("kind").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| json_str("")));
    jv::set(g, "size", f.get("size").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| jv::unum(0)));
    need(reblend_problem(g).is_none(), "reblend.file.bad.value")
}

fn json_str(s: &str) -> Value {
    Value::String(s.to_string())
}

/// `usesReblend(part)`: does the part have a Replace a round step?
pub fn uses_reblend(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "reblend"))
}
