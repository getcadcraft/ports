//! Small pure pieces of model.js (0.16): `rollId` (the next id number of a session tag), `copyInto` and the flat mesh of a
//! group made with it (`flatMesh`), `copyOwnGeometry`, and `clipDefs` (a clipboard's definitions as loose Defs for the
//! preview under the pointer).

use std::collections::HashMap;

use serde_json::Value;

use crate::def::{Def, e_add, f_add, v_add};
use crate::error::{Res, msg};
use crate::file::{Fail, def_from_json, def_value};
use crate::js;
use crate::mesh_def::{MeshFromGeometry, mesh_from_geometry, mesh_geometry};
use crate::model::Model;
use crate::omap::OMap;
use crate::vec::{M4, apply, det3, ident};

/// The span of one session tag (a multiple of 2^21 starts a new tag).
pub const TAG_SPAN: f64 = 2_097_152.0;

/// `rollId(n)` with the random tags taken from `tag` (called until it gives one that is allowed): `n` itself unless it is
/// the last number of a tag (a multiple of 2^21) or of 2^53, then the first number of a new random tag.
pub fn roll_id_with(n: f64, tag: &mut dyn FnMut() -> u32) -> f64 {
    let n = {
        let x = if n.is_nan() { 0.0 } else { n };
        if x == 0.0 { 1.0 } else { x }
    };
    let safe = |x: f64| x.abs() <= 9_007_199_254_740_991.0 && x.fract() == 0.0;
    if n < TAG_SPAN || (n % TAG_SPAN != 0.0 && safe(n + 1.0)) {
        return n;
    }
    let was = [(n / TAG_SPAN).floor(), ((n - 1.0) / TAG_SPAN).floor()];
    loop {
        let t = f64::from(tag());
        if (1.0..=4_294_967_294.0).contains(&t) && !was.contains(&t) {
            return t * TAG_SPAN + 1.0;
        }
    }
}

/// `rollId(n)`: the tag comes from the system's random source.
pub fn roll_id(n: f64) -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let mut rnd = || {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u8(1);
        (h.finish() >> 16) as u32
    };
    roll_id_with(n, &mut rnd)
}

/// The weld table of a destination definition (the JS keeps it on the definition as `_grid`).
#[derive(Default)]
pub struct CopyGrid(HashMap<[i64; 3], f64>);

/// `copyInto(dst, src, m, paint)`: add src's own faces and edges, moved by `m`, to dst (points welded at 0.01 µm; faces
/// without paint take `paint`).
pub fn copy_into(dst: &mut Def, grid: &mut CopyGrid, src: &Def, m: &M4, paint: Option<&str>) {
    let mut vmap: HashMap<u64, f64> = HashMap::new();
    let mirror = det3(m) < 0.0;
    let mut cv = |dst: &mut Def, v: f64| -> f64 {
        if let Some(id) = vmap.get(&v.to_bits()) {
            return *id;
        }
        let p = apply(m, src.v(v));
        // `Math.round(x * 1e8)` (a NaN or infinite coordinate is its own key in the JS text; here it keys as a number cast)
        let k = [0, 1, 2].map(|i| js::round(p[i] * 1e8) as i64);
        let id = match grid.0.get(&k) {
            Some(id) => *id,
            None => {
                let id = v_add(dst, p);
                grid.0.insert(k, id);
                id
            }
        };
        vmap.insert(v.to_bits(), id);
        id
    };
    for e in src.edges.values() {
        let (a, b) = (cv(dst, e.a), cv(dst, e.b));
        e_add(dst, a, b, e.soft, None, e.hidden);
    }
    for f in src.faces.values() {
        let mut loops: Vec<Vec<f64>> = f.loops.iter().map(|l| l.iter().map(|v| cv(dst, *v)).collect()).collect();
        if mirror {
            for l in &mut loops {
                l.reverse();
            }
        }
        let dup = loops.iter().any(|l| l.iter().map(|x| x.to_bits()).collect::<std::collections::HashSet<_>>().len() != l.len());
        if dup {
            continue;
        }
        let color = f.color.clone().filter(|c| !c.is_empty()).or_else(|| paint.filter(|p| !p.is_empty()).map(str::to_string));
        f_add(dst, loops, color, None, f.hidden);
    }
}

/// `flatMesh(src)`: a group or component with everything placed in it as one new mesh in its own space; the model is not
/// changed. A mesh definition is taken from its base mesh.
pub fn flat_mesh(model: &Model, src: &str) -> Res<MeshFromGeometry> {
    let mut all = Def::new("scratch", "group", "");
    let mut grid = CopyGrid::default();
    let mut failed = None;
    model.walk(src, &ident(), &mut |d: &Def, m: &M4, _path: &[f64], paint: Option<&str>| {
        if let Some(mesh) = &d.mesh {
            match mesh_geometry(mesh) {
                Ok(g) => copy_into(&mut all, &mut grid, &g, m, paint),
                Err(e) => failed = Some(e),
            }
        } else {
            copy_into(&mut all, &mut grid, d, m, paint);
        }
        true
    });
    if let Some(e) = failed {
        return Err(e);
    }
    mesh_from_geometry(&all, None)
}

/// `copyOwnGeometry(src, dst)`: a definition's own geometry (faces, edges, curves, colours; not what is placed in it) into
/// an empty one.
pub fn copy_own_geometry(src: &Def, dst: &mut Def) -> Res<()> {
    let mut v = def_value(src);
    if let Some(o) = v.as_object_mut() {
        o.insert("insts".into(), Value::Array(Vec::new()));
    }
    def_from_json(dst, &v, Fail::Plain)
}

/// `clipDefs(clip)`: a clipboard's definitions as loose Defs that belong to no model: (top, definitions by clip id). Checked
/// like a file; refused on a bad clip.
pub fn clip_defs(clip: &Value) -> Res<(Def, OMap<String, Def>)> {
    let ok = crate::json::truthy(Some(clip))
        && clip.get("format").and_then(Value::as_str) == Some("modelcraft-clip")
        && clip.get("version").and_then(Value::as_f64) == Some(1.0)
        && crate::json::truthy(clip.get("top"));
    let Some(list) = clip.get("defs").and_then(Value::as_array).filter(|_| ok) else {
        return Err(msg("m3d.model.the_clipboard_does_not_hold_a"));
    };
    if list.len() > 10000 {
        return Err(msg("m3d.model.the_copy_is_too_big"));
    }
    let mut defs: OMap<String, Def> = OMap::new();
    for dj in list {
        let Some(id) = dj.get("id").and_then(Value::as_str) else { return Err(msg("m3d.model.a_definition_id_is_wrong")) };
        if dj.get("kind").and_then(Value::as_str) == Some("mesh") {
            let mut d = Def::new(id, "mesh", "");
            match crate::mesh_ws::Mesh::from_json(&dj["mesh"], &crate::paint::is_paint) {
                Ok(m) => d.mesh = Some(m),
                Err(_) => return Err(msg("m3d.model.a_mesh_is_wrong")),
            }
            defs.set(id.to_string(), d);
            continue;
        }
        let mut d = Def::new(id, "group", "");
        def_from_json(&mut d, dj, Fail::Plain)?;
        defs.set(id.to_string(), d);
    }
    let mut top = Def::new("clip", "group", "");
    def_from_json(&mut top, &clip["top"], Fail::Plain)?;
    Ok((top, defs))
}
