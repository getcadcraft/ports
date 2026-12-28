//! sheet-mesh.js — `FEATURES.sheetloft` (0.16 MW.1431): a sheet lofted between two sketches, the wall as one closed mesh.
//! The geometry (`loftProfile`, `buildLoft`) is [`crate::sheet_loft`]; here are the sheet state, the bends' allowances and
//! the solid made from the mesh (every triangle names its surface by its face id).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, Ctx, FR, Out, Tool};
use crate::sheet_loft::{LoftOpts, Seam, build_loft, loft_profile};
use crate::sheet_mesh::{RMIN, allowance, edit, join_warnings, new_state, seg_count};
use cc_manifold::{Manifold, Mesh, Status};
use serde_json::Value;
use std::cell::RefCell;

/// `FEATURES.sheetloft`.
pub fn sheet_loft(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let (_, sk1, fr1) = kernel::sketch_of(ctx, jv::s(f, "a"))?;
    let (_, sk2, fr2) = kernel::sketch_of(ctx, jv::s(f, "b"))?;
    let warnings: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let res = ctx.resolution_or64();
    let st0 = new_state(f, "bent", f);
    let mut ed = edit(&st0, f);
    let tol = jv::n(f, "tol");
    let fail = |e: crate::sheet_loft::LoftErr| {
        let vars: Vec<(&str, F)> = e.params.iter().map(|(k, x)| (k.as_str(), F::N(*x))).collect();
        t(&format!("sheet.loft.err.{}", e.code), &vars)
    };
    let pa = loft_profile(&sk1, &fr1, tol).map_err(fail)?;
    let pb = loft_profile(&sk2, &fr2, tol).map_err(fail)?;
    let (th, r) = (jv::n(f, "t"), jv::n(f, "r"));
    let opt = |k: &str| f.get(k).and_then(|x| jv::as_num(Some(x)));
    let seam = f.get("seam").filter(|s| jv::truthy(Some(s))).map(|s| Seam { at: jv::n(s, "at"), gap: jv::n(s, "gap") });
    let allow = |theta: f64| allowance(&st0, theta, r, &mut warnings.borrow_mut(), None);
    let segs = |theta: f64| seg_count(theta, res);
    let opts = LoftOpts {
        id: jv::s(f, "id").to_string(),
        tol,
        t: th,
        r: js::max(r, RMIN * th),
        reverse: jv::truthy(f.get("reverse")),
        formed: jv::is_str(f.get("output"), "formed"),
        seam,
        start_a: opt("startA"),
        start_b: opt("startB"),
        flip_b: jv::truthy(f.get("flipB")),
        relief: jv::n(f, "reliefWidth"),
        allow: &allow,
        seg_count: &segs,
    };
    let built = build_loft(&pa, &pb, &opts).map_err(fail)?;
    let mut parent: Option<String> = None;
    for (i, p) in built.panels.iter().enumerate() {
        let mut pc = jv::obj(vec![("k", "panel".into()), ("parent", parent.clone().map_or(Value::Null, Value::from))]);
        if let Value::Object(m) = p {
            for (k, v) in m {
                jv::set(&mut pc, k, v.clone());
            }
        }
        jv::set(&mut pc, "aUp", true.into());
        let added = ed.add(&pc);
        parent = Some(js::str_of(added.get("id")));
        let Some(b) = built.bends.iter().position(|x| jv::n(x, "facet") == js::f(i)) else { continue };
        let src = &built.bends[b];
        let al = src.get("al").cloned().unwrap_or(Value::Null);
        let mut bend = jv::obj(vec![
            ("k", "bend".into()),
            ("parent", parent.clone().map_or(Value::Null, Value::from)),
            ("j", src.get("j").cloned().unwrap_or(Value::Null)),
        ]);
        if let Value::Object(m) = src {
            for (k, v) in m {
                if !matches!(k.as_str(), "facet" | "al" | "j") {
                    jv::set(&mut bend, k, v.clone());
                }
            }
        }
        jv::set(&mut bend, "r", f.get("r").cloned().unwrap_or(Value::Null));
        jv::set(&mut bend, "deduction", al.get("deduction").cloned().unwrap_or(Value::Null));
        jv::set(&mut bend, "from", al.get("from").cloned().unwrap_or(Value::Null));
        jv::set(&mut bend, "up", src.get("aIsV").cloned().unwrap_or(Value::Null));
        jv::set(&mut bend, "bendName", format!("{} {}", js::str_of(f.get("name")), b + 1).into());
        jv::set(&mut bend, "fid", f.get("id").cloned().unwrap_or(Value::Null));
        let added = ed.add(&bend);
        parent = Some(js::str_of(added.get("id")));
    }
    if jv::is_str(f.get("output"), "formed") {
        ed.note("formed");
    }
    // the wall as one closed mesh: every triangle names its surface (manifold's faceID), as a body made from a mesh does
    let not_solid = || t("sheet.loft.err.not_solid", &[]);
    let verts: Vec<f32> = built.verts.iter().flat_map(|p| p.iter().map(|x| *x as f32)).collect();
    let tris: Vec<u32> = built.tris.iter().flat_map(|q| q.iter().map(|x| *x as u32)).collect();
    let mut mesh = Mesh::new(3, verts, tris);
    mesh.face_id = built.face_id.iter().map(|x| *x as u32).collect();
    let m = Manifold::from_mesh(&mesh).map_err(|_| not_solid())?;
    if m.status() != Status::NoError || m.is_empty() || !(m.volume() > 0.0) {
        return Err(not_solid());
    }
    let m = ctx.t(m);
    let ws = warnings.into_inner();
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    let info = jv::obj(vec![
        (
            "loft",
            jv::obj(vec![
                ("bends", jv::unum(built.bends.len())),
                ("chords", jv::unum(built.chords)),
                ("fans", jv::unum(built.fans)),
                ("reliefs", jv::unum(built.reliefs)),
                ("closed", built.closed.into()),
            ]),
        ),
        ("sheet", jv::obj(vec![("t", f.get("t").cloned().unwrap_or(Value::Null))])),
    ]);
    Ok(Out {
        tools: Some(vec![Tool { m, op: "add".into(), surfs: Some(Value::Array(built.surfs.clone())) }]),
        warning: join_warnings(&ws),
        info: Some(info),
        face_hint: Some(built.surfs.len()),
        ..Out::default()
    })
}
