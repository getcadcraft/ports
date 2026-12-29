//! element-types.js (BimCraft 0.17.0): floor, roof and ceiling types with layers (0.10 booklet rows BK.24 and BK.15).
//!
//! There is ONE layered-type model: wall_assemblies.rs (validate_assembly, read_assemblies, write_assembly). A floor, roof or ceiling type is the
//! same record as a wall type under a key that starts with `floor-`, `roof-` or `ceiling-`. This file is what an ELEMENT needs to carry one: the
//! starter types, finding a type, and putting a type on a floor, a roof or a ceiling. Layers run from the TOP down. Types are the JSON records of
//! wall_assemblies.rs (`AsmRecord::to_json` for the project's, the validated recipe with `starter: true` for a starter).

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Value as J, json};

use crate::api::R;
use crate::draw::tr;
use crate::draw::wall_assemblies::{
    ASSEMBLY_KINDS, assembly_kind, kind_of, normalize_layer, read_assemblies, validate_assembly, write_assembly,
};
use crate::draw::writer::{W, key_err};
use crate::wapi::JV;

pub const ELEMENT_KINDS: [&str; 3] = ["floor", "roof", "ceiling"];

fn layer(mat: &str, t: f64, function: &str, core: bool, kind: Option<&str>) -> J {
    let mut o = json!({"mat": mat, "t": t, "function": function, "core": core});
    if let Some(k) = kind {
        o["kind"] = json!(k);
    }
    o
}
/// One starter: its key, LOD and layers
pub struct Starter {
    pub key: &'static str,
    pub lod: u32,
    pub layers: Vec<J>,
}
/// `ELEMENT_STARTERS[kind]`: the starter types, layers from the top down (names: lang `eltype.<key>`). Generic starting values: check them before use.
pub fn element_starters(kind: &str) -> Vec<Starter> {
    let l = |m, t, f, c| layer(m, t, f, c, None);
    match kind {
        "floor" => vec![
            Starter { key: "floor-generic", lod: 200, layers: vec![l("generic", 300.0, "structure", true)] },
            Starter {
                key: "floor-timber-joist",
                lod: 300,
                layers: vec![
                    l("flooring", 20.0, "finish", false),
                    l("plywood", 18.0, "substrate", false),
                    l("studs", 235.0, "structure", true),
                    l("gypsum", 12.5, "finish", false),
                ],
            },
            Starter {
                key: "floor-concrete-screed",
                lod: 300,
                layers: vec![
                    l("flooring", 15.0, "finish", false),
                    l("screed", 50.0, "substrate", false),
                    l("insulation", 50.0, "insulation", false),
                    l("concrete", 150.0, "structure", true),
                ],
            },
        ],
        "roof" => vec![
            Starter { key: "roof-generic", lod: 200, layers: vec![l("generic", 250.0, "structure", true)] },
            Starter {
                key: "roof-timber",
                lod: 300,
                layers: vec![
                    l("roofing", 20.0, "finish", false),
                    l("membrane", 0.0, "membrane", false),
                    l("osb", 18.0, "substrate", false),
                    l("studs", 200.0, "structure", true),
                    l("gypsum", 12.5, "finish", false),
                ],
            },
            Starter {
                key: "roof-concrete-flat",
                lod: 300,
                layers: vec![
                    l("membrane", 0.0, "membrane", false),
                    l("insulation", 120.0, "insulation", false),
                    l("concrete", 180.0, "structure", true),
                    l("plaster", 10.0, "finish", false),
                ],
            },
        ],
        "ceiling" => vec![
            Starter { key: "ceiling-generic", lod: 200, layers: vec![l("generic", 15.0, "structure", true)] },
            Starter { key: "ceiling-gypsum", lod: 300, layers: vec![l("gypsum", 12.5, "structure", true)] },
            Starter {
                key: "ceiling-suspended",
                lod: 300,
                layers: vec![layer("air", 150.0, "finish", false, Some("cavity")), l("ceilingtile", 15.0, "structure", true)],
            },
        ],
        _ => Vec::new(),
    }
}
/// `typeTotal(type)`: the sum of its layers, mm
pub fn type_total(ty: &J) -> f64 {
    ty.get("layers")
        .and_then(J::as_array)
        .map_or(0.0, |l| l.iter().fold(0.0, |s, x| s + x.get("t").and_then(J::as_f64).unwrap_or(f64::NAN)))
}
/// `starterRecipe(kind, key)`: a starter as a recipe (validateAssembly), `starter: true`; None when there is none
pub fn starter_recipe(kind: &str, key: &str) -> R<Option<J>> {
    let Some(base) = element_starters(kind).into_iter().find(|x| x.key == key) else { return Ok(None) };
    let layers: Vec<J> = base.layers.iter().map(normalize_layer).collect();
    let mut r = validate_assembly(
        &json!({"version": 1, "key": base.key, "name": tr::t(&format!("eltype.{}", base.key), &[]), "exterior": false, "layers": layers, "lod": base.lod}),
    )?;
    if let Some(o) = r.as_object_mut() {
        o.insert("starter".into(), json!(true));
    }
    Ok(Some(r))
}
/// Where `elementType` looks: nothing, a list already read, or a writer.
pub enum Source<'a, 'b> {
    None,
    List(&'a [J]),
    Writer(&'a mut W<'b>),
}
fn project_types(source: Source<'_, '_>, kind: &str) -> R<Vec<J>> {
    Ok(match source {
        Source::None => Vec::new(),
        Source::List(l) => l.to_vec(),
        Source::Writer(w) => read_assemblies(w, kind)?.iter().map(|r| r.to_json()).collect(),
    })
}
fn key_of(t: &J) -> Option<&str> {
    t.get("key").and_then(J::as_str)
}
/// `elementType(kind, key, source)`: the project's type of that key, else the starter
pub fn element_type(kind: &str, key: &str, source: Source<'_, '_>) -> R<Option<J>> {
    if !ELEMENT_KINDS.contains(&kind) || assembly_kind(Some(&json!(key))) != Some(kind_name(kind)) {
        return Ok(None);
    }
    if let Some(t) = project_types(source, kind)?.into_iter().find(|x| key_of(x) == Some(key)) {
        return Ok(Some(t));
    }
    starter_recipe(kind, key)
}
fn kind_name(kind: &str) -> &'static str {
    ASSEMBLY_KINDS.iter().find(|k| k.name == kind).map_or("", |k| k.name)
}
/// `elementTypes(w, kind)`: every type on offer: the project's, then the starters the project has not taken yet
pub fn element_types(w: &mut W<'_>, kind: &str) -> R<Vec<J>> {
    let mut own = project_types(Source::Writer(w), kind)?;
    let have: Vec<String> = own.iter().filter_map(|x| key_of(x).map(String::from)).collect();
    for s in element_starters(kind) {
        if !have.iter().any(|h| h == s.key)
            && let Some(r) = starter_recipe(kind, s.key)?
        {
            own.push(r);
        }
    }
    Ok(own)
}
/// What `ensureTypeLine` gives back.
#[derive(Clone, Debug)]
pub struct TypeLine {
    pub id: Id,
    pub set: Option<Id>,
    pub ty: J,
}
/// `ensureTypeLine(w, kind, key)`: the type's IFC line and material layer set; a starter is written into the project the first time it is used
pub fn ensure_type_line(w: &mut W<'_>, kind: &str, key: &str) -> R<TypeLine> {
    if !ELEMENT_KINDS.contains(&kind) || assembly_kind(Some(&json!(key))) != Some(kind_name(kind)) {
        return Err(key_err("model.err.eltype"));
    }
    if let Some(own) = read_assemblies(w, kind)?.into_iter().find(|x| x.key.string() == key && x.key.truthy()) {
        let set = w.material_rel(own.id)?.and_then(|r| r.1);
        return Ok(TypeLine { id: own.id, set, ty: own.to_json() });
    }
    let Some(mut st) = starter_recipe(kind, key)? else { return Err(key_err("model.err.eltype")) };
    if let Some(o) = st.as_object_mut() {
        o.remove("starter");
    }
    let wr = write_assembly(w, &st, None)?;
    Ok(TypeLine { id: wr.id, set: Some(wr.set), ty: wr.ty })
}
/// `leaveTypes(w, id, keep)`: out of every type relation but the one to `keep` (a relation left empty goes) → whether it is in `keep`'s
fn leave_types(w: &mut W<'_>, id: Id, keep: Option<Id>) -> R<bool> {
    let mut in_keep = false;
    for rid in w.ids("IFCRELDEFINESBYTYPE") {
        let r = w.must(rid)?;
        let related = r.a("RelatedObjects").hrefs();
        if !related.iter().any(|h| id_key(*h) == id_key(id)) {
            continue;
        }
        if let (Some(k), Some(t)) = (keep, r.a("RelatingType").href())
            && id_key(k) == id_key(t)
        {
            in_keep = true;
            continue;
        }
        let rest: Vec<JV> = related.iter().filter(|h| id_key(**h) != id_key(id)).map(|h| JV::H(*h)).collect();
        if rest.is_empty() {
            w.touch_only(rid)?;
            w.api.delete(rid);
        } else {
            let mut l = w.touch(rid)?;
            l.set("RelatedObjects", JV::L(rest));
            w.write(&mut l)?;
        }
    }
    Ok(in_keep)
}
/// `assignType(w, id, kind, key)`: the element is defined by the type (IfcRelDefinesByType) and takes its layer set as material → the type
pub fn assign_type(w: &mut W<'_>, id: Id, kind: &str, key: &str) -> R<J> {
    let t = ensure_type_line(w, kind, key)?;
    if !leave_types(w, id, Some(t.id))? {
        w.relate_type(id, t.id)?;
    }
    if let Some(set) = t.set {
        match w.material_rel(id)? {
            Some((rel, def)) => {
                if def.is_none_or(|d| id_key(d) != id_key(set)) {
                    let mut r = w.touch(rel)?;
                    r.set("RelatingMaterial", JV::H(set));
                    w.write(&mut r)?;
                }
            }
            None => {
                w.associate_material(id, set)?;
            }
        }
    }
    Ok(t.ty)
}
/// `releaseType(w, id)`: the element leaves its type (its material stays what it was)
pub fn release_type(w: &mut W<'_>, id: Id) -> R<()> {
    leave_types(w, id, None).map(|_| ())
}
/// `typeIfc(kind)`: what a schedule or a list calls a type: its IFC class and predefined type
pub fn type_ifc(kind: &str) -> Option<(&'static str, &'static str)> {
    let k = kind_of(kind)?;
    let class = match k.cls {
        "IFCWALLTYPE" => "IfcWallType",
        "IFCSLABTYPE" => "IfcSlabType",
        "IFCCOVERINGTYPE" => "IfcCoveringType",
        _ => return None,
    };
    Some((class, k.predefined))
}

/// mass-link.js `slabThickness(w, key)`: a typed slab's total, else a concrete floor's 6 in (`SLAB_T`)
pub fn slab_thickness(w: &mut W<'_>, key: Option<&str>) -> R<f64> {
    match key.filter(|k| !k.is_empty()) {
        None => Ok(6.0 * 25.4),
        Some(k) => Ok(element_type("floor", k, Source::Writer(w))?.map_or(0.0, |t| type_total(&t))),
    }
}
