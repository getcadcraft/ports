//! assembly.js (0.17.0) `mateFrame` and `middleShift`: the mate frame (part coordinates) of a joint end, as 0.17 reads it: a part's
//! connector (MW.370), the center of a ring face (MW.1756), a face with a second face between (MW.395), the middle of the face as it
//! is now (MW.1592), a corner, an edge middle or a circle center (MW.1274), a chosen point (ORS4.16) or a feature axis. The 0.12-era
//! `asm::mate_frame` is the plane and axis part of this.

use crate::asm::{self, Build};
use crate::asm_connectors::connector_mate;
use crate::asm_face_middle::face_middle;
use crate::asm_origin::{origin_point, ring_at};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::vec::{self as v, M4, V3};
use serde_json::Value;

/// Faces count as parallel within this angle (degrees); the Center joint refuses two faces that are further apart in direction.
pub const PARALLEL_TOL_DEG: f64 = 0.5;

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}

/// vec.js `fixedFrame(ref)` (0.16): `frameFor`, or the frame kept with it (a linked sketch that stood on a face keeps that face's x and
/// origin).
pub fn fixed_frame(r: &Value) -> v::Frame {
    if !jv::truthy(r.get("x")) {
        return v::frame_for(p3(r.get("n")), p3(r.get("o")));
    }
    let n = v::norm(p3(r.get("n")));
    let x = v::norm(v::sub(p3(r.get("x")), v::mul(n, v::dot(p3(r.get("x")), n))));
    v::Frame { o: p3(r.get("o")), x, y: v::cross(n, x), n }
}

/// kernel.js `planeFrame(ref, regen, part)` as 0.17 has it: a reference plane (`refGeom`), the exact kernel's named flat faces
/// (`planes`), base planes and fixed planes. A round face (MW.1526: fitted from the faces on screen, sketch-round.js) and a face of
/// the old candidate-list kernel are not here: they answer None. `build` None is the JS reading a property of undefined.
pub fn plane_frame(r: &Value, build: Option<&Value>) -> Result<Option<v::Frame>, String> {
    let kind = jv::s(r, "kind");
    if kind == "round" {
        return Ok(None);
    }
    if kind == "ref" {
        let g = build.and_then(|b| b.get("refGeom")).and_then(|m| m.get(js::str_of(r.get("feature"))));
        return Ok(g.filter(|g| jv::is_str(g.get("kind"), "plane")).map(|g| v::Frame::from_json(g.get("frame").unwrap_or(&Value::Null))));
    }
    let Some(b) = build else { return Err("Cannot read properties of undefined (reading 'results')".into()) };
    if jv::truthy(b.get("exact")) {
        // the exact kernel lists every flat face of the body by name (brep.js)
        return Ok(match kind {
            "base" => v::base_plane(jv::s(r, "name")),
            "fixed" => Some(fixed_frame(r)),
            _ => {
                let name = crate::asm_origin::brep_ref_name(r).unwrap_or_else(|| "null".to_string());
                b.get("planes")
                    .and_then(|p| p.get(&name))
                    .filter(|p| jv::truthy(Some(p)))
                    .map(|p| v::frame_for(p3(p.get("n")), p3(p.get("o"))))
            }
        });
    }
    Ok(match kind {
        "base" => v::base_plane(jv::s(r, "name")),
        "fixed" => Some(fixed_frame(r)),
        _ => None,
    })
}

/// `middleShift(end, f, build, part)`: MW.395: half the distance from the first face to the second along the first's normal (Err when
/// a face is gone or they are not parallel).
fn middle_shift(end: &Value, f: &v::Frame, build: Option<&Value>, part: &Value) -> Result<f64, String> {
    let pname = js::string_of(part.get("name"));
    let Some(g) = plane_frame(end.get("plane2").unwrap_or(&Value::Null), build)? else {
        return Err(t("model.assembly.face2_gone", &[("part", F::S(pname))]));
    };
    if v::dot(f.n, g.n).abs() < js::cos(PARALLEL_TOL_DEG * core::f64::consts::PI / 180.0) {
        return Err(t("model.assembly.faces_not_parallel", &[]));
    }
    Ok(v::dot(v::sub(g.o, f.o), f.n) / 2.0)
}

/// `mateFrame(end, build, part)`: the mate frame (part coordinates) of a joint end, or Err in words. `build` is the kernel result of
/// the part as JSON (`results`, `candidates`, `axes`, `holeAxes`, `refGeom`, `exact`, `faces`, `edges`, `mesh`).
pub fn mate_frame(end: &Value, build: Option<&Value>, part: &Value) -> Result<M4, String> {
    let pname = js::string_of(part.get("name"));
    if jv::truthy(end.get("con")) {
        return connector_mate(end, build, part); // MW.370
    }
    let origin = end.get("origin").filter(|o| jv::truthy(Some(o)));
    if origin.is_some_and(|o| jv::is_str(o.get("at"), "torus")) {
        // MW.1756: a ring face: its center, z along its axis
        let Some(ring) = ring_at(build, origin) else {
            return Err(t("model.assembly.point_gone", &[("part", F::S(pname))]));
        };
        let g = v::frame_for(ring.d, ring.c);
        return Ok(v::basis_matrix(g.x, g.y, g.n, ring.c));
    }
    let b = build.map(Build::from_json);
    let Some(f) = plane_frame(end.get("plane").unwrap_or(&Value::Null), build)? else {
        return Err(t("model.assembly.face_gone", &[("part", F::S(pname))]));
    };
    let mut o = f.o;
    if jv::truthy(end.get("center")) {
        // MW.1592: the middle of the face as it is now
        let Some(c) = face_middle(build, end, &f) else {
            return Err(t("model.assembly.face_gone", &[("part", F::S(pname))]));
        };
        return Ok(v::basis_matrix(f.x, f.y, f.n, v::sub(c, v::mul(f.n, v::dot(v::sub(c, f.o), f.n)))));
    }
    if let Some(og) = origin {
        // MW.1274
        o = match origin_point(build, Some(og))? {
            Some(p) => p,
            None => return Err(t("model.assembly.point_gone", &[("part", F::S(pname))])),
        };
    } else if jv::truthy(end.get("at")) && !jv::truthy(end.get("axis")) {
        // ORS4.16: a chosen point of the face (no feature axis runs there)
        let at = p3(end.get("at"));
        o = v::sub(at, v::mul(f.n, v::dot(v::sub(at, f.o), f.n)));
    }
    if let Some(ax) = end.get("axis").filter(|x| jv::truthy(Some(x))) {
        let want_idx = jv::as_num(ax.get("index"));
        let found = asm::axes_of(b.as_ref(), part)
            .into_iter()
            .find(|a| jv::is_str(ax.get("feature"), &a.feature) && a.index.map(js::f) == want_idx);
        let Some(a) = found else { return Err(t("model.assembly.axis_gone", &[("part", F::S(pname))])) };
        let den = v::dot(a.d, f.n);
        if den.abs() < 1e-9 {
            return Err(t("model.assembly.axis_along_face", &[]));
        }
        o = v::add(a.o, v::mul(a.d, v::dot(v::sub(f.o, a.o), f.n) / den));
    }
    if jv::truthy(end.get("plane2")) {
        // MW.395: the middle plane between two parallel faces
        o = v::add(o, v::mul(f.n, middle_shift(end, &f, build, part)?));
    }
    Ok(v::basis_matrix(f.x, f.y, f.n, o))
}
