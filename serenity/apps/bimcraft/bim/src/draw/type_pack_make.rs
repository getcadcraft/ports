//! type-pack.js 0.17.0, the half that works on a model (`w`): what can go into a pack (`wallTypeChoices`), the recipe of one type
//! (`packRecipe`), the type's IFC line (`typeLineId`), a pack made from the project (`makeTypePack`), a checked pack written into it
//! (`importTypesInto`, `importTypePack`) and the journal merge of the two undo steps (`mergeJ`). The format check is
//! `type_pack_read::read_type_pack`; the pack-only comparison is `type_pack::compare_type_packs`.
//!
//! `starter_lod` is `starterLod()` of model-walls.js, the LOD tag the project's Default Policies give starter types (`None` = no policy).

use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::classify_model::{classification_index, codes_of, read_project_classification, set_code};
use crate::draw::element_types::{ELEMENT_KINDS, Source, element_type, type_ifc};
use crate::draw::slabs::read_derived;
use crate::draw::type_pack::{TYPE_PACK_FORMAT, r3, text};
use crate::draw::type_pack_read::{SYSTEM_IDS, read_type_pack};
use crate::draw::type_values::{
    MAX_VALUES, TypeValue, list_type_values, read_type_values, same_value_name, type_value_id, write_type_values,
};
use crate::draw::wall_assemblies::{
    ASSEMBLY_KINDS, assembly_kind, normalize_layer, read_assemblies, read_materials, validate_assembly, validate_material, write_assembly,
    write_materials,
};
use crate::draw::wall_write::{WALL_TYPES, starter_type, type_name, type_thickness};
use crate::draw::walls::read_walls;
use crate::draw::writer::{Journal, W, key_err};
use crate::family_model::family_index;
use crate::family_ops::{family_file, import_families};
use crate::js::slice16;
use crate::jsv::truthy;
use crate::model_floors::read_drawn_floors;
use crate::wapi::P;
use cc_io_ifc::model::Id;

fn s_of(v: Option<&J>) -> String {
    match v {
        Some(J::String(s)) => s.clone(),
        _ => String::new(),
    }
}
fn lower(s: &str) -> String {
    s.to_lowercase()
}
fn layers_of(t: &J) -> Vec<J> {
    t.get("layers").and_then(J::as_array).cloned().unwrap_or_default()
}

/// The sound wall-type records of the project as the JavaScript objects (`readAssemblies(w)`).
fn custom_of(w: &mut W<'_>, kind: &str) -> R<Vec<J>> {
    Ok(read_assemblies(w, kind)?.iter().map(|r| r.to_json()).collect())
}

/// `wallTypeChoices(w)`: what can go into a pack: the project's own wall types, then the starters → `[{ key, name, custom, thickness }]`.
pub fn wall_type_choices(w: &mut W<'_>, starter_lod: Option<i64>) -> R<Vec<J>> {
    let custom = custom_of(w, "wall")?;
    let mut out: Vec<J> = custom
        .iter()
        .map(|x| json!({ "key": x.get("key").cloned().unwrap_or(J::Null), "name": type_name(x), "custom": true, "thickness": type_thickness(Some(x)) }))
        .collect();
    for (k, ..) in WALL_TYPES.iter() {
        if let Some(x) = starter_type(k, starter_lod) {
            out.push(json!({ "key": x.get("key").cloned().unwrap_or(J::Null), "name": type_name(&x), "custom": false, "thickness": type_thickness(Some(&x)) }));
        }
    }
    Ok(out)
}

/// `packRecipe(w, key, source)`: the wall type (custom or starter) as a recipe a pack carries: a starter becomes a copy under `wall-<key>`;
/// a floor, roof or ceiling type goes as it is. `source` = the project's wall types already read (`readAssemblies(w)`).
pub fn pack_recipe(w: &mut W<'_>, key: &str, source: &[J], starter_lod: Option<i64>) -> R<Option<J>> {
    let kind = assembly_kind(Some(&json!(key)));
    if let Some(kind) = kind.filter(|k| ELEMENT_KINDS.contains(k)) {
        // BK.24: a floor, roof or ceiling type (a starter goes in as it is: its key is already a type key)
        let Some(mut ty) = element_type(kind, key, Source::Writer(w))? else { return Ok(None) };
        if let Some(o) = ty.as_object_mut() {
            o.remove("starter");
        }
        return Ok(Some(validate_assembly(&ty)?));
    }
    let ty = match source.iter().find(|x| x.get("key").and_then(J::as_str) == Some(key)) {
        Some(c) => c.clone(),
        None => match starter_type(key, starter_lod) {
            Some(s) => s,
            None => return Ok(None),
        },
    };
    if truthy(ty.get("custom")) {
        return Ok(Some(validate_assembly(&ty)?));
    }
    let safe: String =
        slice16(&key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).collect::<String>(), 70);
    let layers: Vec<J> = layers_of(&ty)
        .iter()
        .map(|l| {
            let n = normalize_layer(l);
            let mut o = n.as_object().cloned().unwrap_or_default();
            let func = if truthy(n.get("function")) { n.get("function").cloned().unwrap_or(J::Null) } else { json!("finish") };
            o.insert("function".into(), func);
            o.insert("core".into(), J::Bool(n.get("core") == Some(&J::Bool(true))));
            J::Object(o)
        })
        .collect();
    Ok(Some(validate_assembly(&json!({
        "version": 1, "key": format!("wall-{safe}"), "name": type_name(&ty), "exterior": ty.get("exterior") == Some(&J::Bool(true)), "layers": layers
    }))?))
}

/// `typeLineId(w, key)`: the type line of a custom type, by its key (`None` when the type was never used and never saved: starters).
pub fn type_line_id(w: &mut W<'_>, key: &str) -> R<Option<Id>> {
    let kind = assembly_kind(Some(&json!(key))).unwrap_or("wall");
    let Some(k) = ASSEMBLY_KINDS.iter().find(|k| k.name == kind) else {
        return Err(JsErr("TypeError: Cannot read properties of undefined (reading 'cls')".into()));
    };
    for id in w.ids(k.cls) {
        let tl = w.must(id)?;
        for h in tl.a("HasPropertySets").hrefs() {
            let Some(ps) = w.line(h)? else { continue };
            if ps.a("Name").val_str().as_deref() != Some(k.pset) {
                continue;
            }
            for ph in ps.a("HasProperties").hrefs() {
                let Some(pl) = w.line(ph)? else { continue };
                if pl.a("Name").val_str().as_deref() == Some("Key") && matches!(pl.a("NominalValue").val(), P::Str(s) if s.lossy() == key) {
                    return Ok(Some(id));
                }
            }
        }
    }
    Ok(None)
}

/// Which families `makeTypePack` takes: every one the project holds that is not a starter, or these keys.
#[derive(Clone, Debug)]
pub enum FamilySel {
    All,
    Keys(Vec<String>),
}
/// Which other values `makeTypePack` takes: every list, or these `kind:key` ids (a wall type's values go with it).
#[derive(Clone, Debug)]
pub enum ValueSel {
    All,
    Ids(Vec<String>),
}
/// What `makeTypePack(w, { keys, families, values, name, now })` takes. `made` = `new Date(now).toISOString().slice(0, 10)`.
#[derive(Clone, Debug, Default)]
pub struct PackOpts {
    pub keys: Option<Vec<String>>,
    pub families: Option<FamilySel>,
    pub values: Option<ValueSel>,
    pub name: String,
    pub made: String,
}

/// `makeTypePack(w, opts)`: the project's types (and what they stand on) as one pack.
pub fn make_type_pack(w: &mut W<'_>, o: &PackOpts, starter_lod: Option<i64>) -> R<J> {
    let custom = custom_of(w, "wall")?;
    let want: Vec<String> = match &o.keys {
        Some(k) => {
            let mut out: Vec<String> = Vec::new();
            for x in k {
                if !out.contains(x) {
                    out.push(x.clone());
                }
            }
            out
        }
        None => custom.iter().map(|x| s_of(x.get("key"))).collect(),
    };
    let ix = classification_index(w);
    let mut types: Vec<J> = Vec::new();
    let mut layers: Vec<J> = Vec::new();
    let have = read_type_values(w);
    let mut type_values: Vec<J> = Vec::new();
    for key in &want {
        let Some(recipe) = pack_recipe(w, key, &custom, starter_lod)? else { return Err(key_err("typepack.err.notype")) };
        let tid = type_line_id(w, key)?;
        let own = tid.map(|t| codes_of(&ix, t).own).unwrap_or_default();
        let mut classification = Map::new();
        for s in SYSTEM_IDS {
            if let Some((_, c)) = own.iter().find(|(k, _)| k == s)
                && !c.code.is_empty()
            {
                classification.insert(s.to_string(), json!({ "code": c.code, "title": c.title }));
            }
        }
        let kind = assembly_kind(recipe.get("key")).unwrap_or("wall");
        let mut t = Map::new();
        t.insert("kind".into(), json!(kind));
        t.insert("ifc".into(), type_ifc(kind).map_or(J::Null, |(c, p)| json!({ "class": c, "predefined": p })));
        t.insert("recipe".into(), recipe.clone());
        t.insert("thickness".into(), crate::js::jn(r3(type_thickness(Some(&recipe)))));
        if !classification.is_empty() {
            t.insert("classification".into(), J::Object(classification));
        }
        types.push(J::Object(t));
        layers.extend(layers_of(&recipe));
        // MW.809: under the key the pack gives the type (a starter goes as a copy)
        if let Some(kept) = have.get(&type_value_id("wall", key)) {
            type_values.push(json!({ "kind": "wall", "key": recipe.get("key").cloned().unwrap_or(J::Null), "values": kept.iter().map(TypeValue::to_json).collect::<Vec<_>>() }));
        }
    }
    for v in list_type_values(&have) {
        let kind = s_of(v.get("kind"));
        if kind == "wall" {
            continue;
        }
        let id = type_value_id(&kind, &s_of(v.get("key")));
        let take = match &o.values {
            Some(ValueSel::All) => true,
            Some(ValueSel::Ids(l)) => l.contains(&id),
            None => false,
        };
        if take {
            type_values.push(v);
        }
    }
    let used: Vec<String> = layers
        .iter()
        .filter(|l| l.get("kind").and_then(J::as_str) == Some("material"))
        .map(|l| crate::jsv::sval(l.get("materialId")))
        .collect();
    let mut materials: Vec<J> = Vec::new();
    for m in read_materials(w, &layers)? {
        if used.contains(&crate::jsv::sval(m.get("id"))) {
            materials.push(validate_material(&m)?);
        }
    }
    let made: String = o.made.chars().take(10).collect();
    let mut pack = Map::new();
    pack.insert("format".into(), json!(TYPE_PACK_FORMAT));
    pack.insert("version".into(), json!(1));
    pack.insert("name".into(), json!(text(&o.name, 120)));
    pack.insert("made".into(), json!(made));
    pack.insert("unit".into(), json!("mm"));
    pack.insert("materials".into(), J::Array(materials));
    pack.insert("types".into(), J::Array(types));
    if let Some(sel) = &o.families {
        let idx = family_index(w)?;
        let keys: Vec<String> = match sel {
            FamilySel::All => {
                idx.groups.iter().filter(|(_, g)| g.fam.as_ref().is_some_and(|f| !f.starter)).map(|(k, _)| k.clone()).collect()
            }
            FamilySel::Keys(k) => k.clone(),
        };
        let mut list: Vec<J> = Vec::new();
        for k in &keys {
            match family_file(w, k)? {
                Some(f) => list.push(f),
                None => return Err(key_err("typepack.err.nofamily")),
            }
        }
        if !list.is_empty() {
            pack.insert("families".into(), J::Array(list));
        }
    }
    if !type_values.is_empty() {
        pack.insert("typeValues".into(), J::Array(type_values));
    }
    Ok(J::Object(pack))
}

fn push(summary: &mut J, field: &str, v: &str) {
    if let Some(a) = summary.get_mut(field).and_then(J::as_array_mut) {
        a.push(json!(v));
    }
}

/// `importTypesInto(w, pack, conflict, fixed)`: the types and materials of a checked pack written into the model (inside a writer's run) →
/// the summary. `fixed` keeps the new types' GlobalIds (one slot a pack type, empty = not yet made) for Redo.
pub fn import_types_into(w: &mut W<'_>, pack: &J, conflict: &str, fixed: &mut Vec<String>) -> R<J> {
    let mut summary = json!({ "added": [], "copied": [], "replaced": [], "skipped": [], "inUse": [], "kinds": {},
        "materials": { "added": [], "kept": [], "renamed": [] }, "families": [], "values": [], "valuesKept": [] });
    // materials: the project's own stay as they are; a new one whose name is taken gets " (pack)" after its name
    let mut mats = read_materials(w, &[])?;
    let has_name = |mats: &[J], n: &str| mats.iter().any(|x| lower(&s_of(x.get("name"))) == lower(n));
    for m in pack.get("materials").and_then(J::as_array).cloned().unwrap_or_default() {
        let mid = m.get("id").cloned().unwrap_or(J::Null);
        let mname = s_of(m.get("name"));
        if mats.iter().any(|x| x.get("id") == Some(&mid)) {
            if let Some(a) = summary["materials"]["kept"].as_array_mut() {
                a.push(json!(mname));
            }
            continue;
        }
        let mut name = mname.clone();
        if has_name(&mats, &name) {
            name = format!("{} (pack)", slice16(&mname, 92));
            let mut n = 2;
            while has_name(&mats, &name) {
                name = format!("{} (pack {})", slice16(&mname, 88), n);
                n += 1;
            }
            if let Some(a) = summary["materials"]["renamed"].as_array_mut() {
                a.push(json!(name));
            }
        } else if let Some(a) = summary["materials"]["added"].as_array_mut() {
            a.push(json!(name));
        }
        let mut with = m.clone();
        if let Some(o) = with.as_object_mut() {
            o.insert("name".into(), json!(name));
        }
        mats.push(validate_material(&with)?);
    }
    write_materials(w, &mats)?;
    let walls = read_walls(w, None)?;
    let mut have = custom_of(w, "wall")?;
    let mut ix = classification_index(w);
    // BK.24: each kind of type has its own list in the project; a floor, roof or ceiling type is in use when an element carries its key
    let mut used_keys: Option<Vec<String>> = None;
    let types = pack.get("types").and_then(J::as_array).cloned().unwrap_or_default();
    let mut new_key: Vec<(String, String)> = Vec::new();
    let mut left_out: Vec<String> = Vec::new();
    while fixed.len() < types.len() {
        fixed.push(String::new());
    }
    for (i, t) in types.iter().enumerate() {
        let mut recipe = t.get("recipe").cloned().unwrap_or(J::Null);
        let kind = s_of(t.get("kind"));
        if kind != "wall" {
            have = custom_of(w, &kind)?;
        }
        let rkey = s_of(recipe.get("key"));
        let orig_key = rkey.clone();
        let mine = have.iter().any(|x| s_of(x.get("key")) == rkey);
        let mut how = "added";
        let mut set = |recipe: &mut J, k: &str, v: String| {
            if let Some(o) = recipe.as_object_mut() {
                o.insert(k.into(), json!(v));
            }
        };
        if mine {
            let rname = s_of(recipe.get("name"));
            if conflict == "skip" {
                push(&mut summary, "skipped", &rname);
                left_out.push(orig_key);
                continue;
            }
            if conflict == "replace" {
                let in_use = if kind == "wall" {
                    walls.iter().any(|x| x.type_key == rkey)
                } else {
                    if used_keys.is_none() {
                        let d = read_derived(w)?;
                        let mut keys: Vec<String> =
                            d.floors.iter().map(|x| x.type_key.clone()).chain(d.ceilings.iter().map(|x| x.type_key.clone())).collect();
                        for r in &d.roofs {
                            if let Some(ps) = w.read_pset(r.id, "CadCraft_Roof")?
                                && let Some(p) = ps.get("TypeKey")
                                && p.truthy()
                            {
                                keys.push(p.string());
                            }
                        }
                        keys.extend(read_drawn_floors(w, None)?.iter().map(|x| x.type_key.clone()));
                        keys.retain(|k| !k.is_empty());
                        used_keys = Some(keys);
                    }
                    used_keys.as_ref().is_some_and(|u| u.contains(&rkey))
                };
                if in_use {
                    push(&mut summary, "inUse", &rname);
                    left_out.push(orig_key);
                    continue;
                }
                how = "replaced";
            } else {
                // copy: the pack's type under a key the project does not have
                let mut out = rkey.clone();
                let mut n = 2;
                while have.iter().any(|x| s_of(x.get("key")) == out) || WALL_TYPES.iter().any(|(k, ..)| *k == out) {
                    out = format!("{}-{}", slice16(&rkey, 74), n);
                    n += 1;
                }
                set(&mut recipe, "key", out);
                how = "copied";
            }
        }
        let free_name = |have: &[J], name: &str| -> String {
            let mut out = name.to_string();
            let mut n = 2;
            while have.iter().any(|x| lower(&s_of(x.get("name"))) == lower(&out)) {
                out = format!("{} ({})", slice16(name, 94), n);
                n += 1;
            }
            out
        };
        let name = s_of(recipe.get("name"));
        let key_now = s_of(recipe.get("key"));
        if how != "replaced" || have.iter().any(|x| s_of(x.get("key")) != key_now && lower(&s_of(x.get("name"))) == lower(&name)) {
            let n = free_name(&have, &name);
            set(&mut recipe, "name", n);
        }
        match new_key.iter_mut().find(|(k, _)| *k == orig_key) {
            Some(slot) => slot.1 = key_now.clone(),
            None => new_key.push((orig_key.clone(), key_now.clone())),
        }
        if fixed.get(i).is_none_or(String::is_empty) {
            let g = w.guid().val().string();
            if let Some(slot) = fixed.get_mut(i) {
                *slot = g;
            }
        }
        let guid = fixed.get(i).cloned().unwrap_or_default();
        let out = write_assembly(w, &recipe, Some(&guid))?;
        push(&mut summary, how, &s_of(recipe.get("name")));
        have = custom_of(w, "wall")?;
        if let Some(c) = summary["kinds"].as_object_mut() {
            let n = c.get(&kind).and_then(J::as_i64).unwrap_or(0);
            c.insert(kind.clone(), json!(n + 1));
        }
        for s in SYSTEM_IDS {
            let c = t.get("classification").and_then(|c| c.get(s));
            let code = s_of(c.and_then(|c| c.get("code")));
            let title = s_of(c.and_then(|c| c.get("title")));
            let edition = s_of(read_project_classification(w)?.get("editions").and_then(|e| e.get(s)));
            if set_code(w, out.id, s, &code, &title, false, Some(&ix), &edition)? {
                ix = classification_index(w);
            }
        }
    }
    // MW.809: the values types work out. A wall's go where its type went; a door's or window's are added by name: a value the project
    // already has under that name is kept unless "replace" was asked for
    if let Some(tv) = pack.get("typeValues").and_then(J::as_array) {
        let mut map = read_type_values(w);
        for v in tv {
            let kind = s_of(v.get("kind"));
            let vkey = s_of(v.get("key"));
            if kind == "wall" && left_out.contains(&vkey) {
                continue;
            }
            let target = if kind == "wall" {
                new_key.iter().find(|(k, _)| *k == vkey).map(|(_, n)| n.clone()).filter(|n| !n.is_empty()).unwrap_or(vkey.clone())
            } else {
                vkey.clone()
            };
            let id = type_value_id(&kind, &target);
            let mut list: Vec<TypeValue> = map.get(&id).cloned().unwrap_or_default();
            for x in v.get("values").and_then(J::as_array).cloned().unwrap_or_default() {
                let nv = TypeValue { name: s_of(x.get("name")), expr: s_of(x.get("expr")), unit: s_of(x.get("unit")) };
                let at = list.iter().position(|y| same_value_name(&y.name, &nv.name));
                match at {
                    None if list.len() < MAX_VALUES => {
                        push(&mut summary, "values", &nv.name);
                        list.push(nv);
                    }
                    Some(a) if conflict == "replace" => {
                        push(&mut summary, "values", &nv.name);
                        if let Some(slot) = list.get_mut(a) {
                            *slot = nv;
                        }
                    }
                    _ => push(&mut summary, "valuesKept", &nv.name),
                }
            }
            if !list.is_empty() {
                map.set(&id, list);
            }
        }
        if summary["values"].as_array().is_some_and(|a| !a.is_empty()) {
            write_type_values(w, &map)?;
        }
    }
    let nk: Map<String, J> = new_key.iter().map(|(k, n)| (k.clone(), json!(n))).collect();
    if let Some(o) = summary.as_object_mut() {
        // MW.813: where each wall-, floor- or ceiling-type key of the pack went
        o.insert("newKeys".into(), J::Object(nk));
    }
    Ok(summary)
}

/// The refusal `importTypePack` throws for a pack that does not pass the format check: the message is the key.
fn format_error(errors: &[String]) -> JsErr {
    let _ = errors;
    key_err("typepack.err.format")
}

/// The body of the first half of `importTypePack(input, { conflict })` (the pack's types, materials and values), for a caller already inside a
/// writer's run: the format check, then `import_types_into` → `{ id: null, ids: [], summary }`.
pub fn import_type_pack_in(w: &mut W<'_>, input: &J, conflict: &str, fixed: &mut Vec<String>) -> R<J> {
    let r = read_type_pack(input);
    let Some(pack) = r.pack.as_ref().filter(|_| r.ok) else { return Err(format_error(&r.errors)) };
    let summary = import_types_into(w, pack, conflict, fixed)?;
    Ok(json!({ "id": J::Null, "ids": [], "summary": summary }))
}

/// `mergeJ(a, b)`: two undo steps' journals as one (what the second first saw of a line the first already changed is dropped).
pub fn merge_j(a: Option<Journal>, b: Option<Journal>) -> Option<Journal> {
    match (a, b) {
        (None, b) => b,
        (a, None) => a,
        (Some(a), Some(b)) => Some(Journal::merge(a, b)),
    }
}

/// `importTypePack(input, { conflict })` as one call: the pack's types, then its families (one more undo step, `families` in the summary),
/// the two journals merged. A failure in the families leaves the first step written and says so in `partial`.
pub fn import_type_pack(
    w: &mut W<'_>,
    input: &J,
    conflict: &str,
    fixed: &mut Vec<String>,
    family_keys: &[String],
) -> R<(J, Option<Journal>)> {
    let r = read_type_pack(input);
    if !r.ok || r.pack.is_none() {
        return Err(format_error(&r.errors));
    }
    let (mut main, j1) = w.run(|w| import_type_pack_in(w, input, conflict, fixed))?;
    let pack = read_type_pack(input).pack.unwrap_or(J::Null);
    let fams: Vec<J> = pack.get("families").and_then(J::as_array).cloned().unwrap_or_default();
    if fams.is_empty() {
        return Ok((main, Some(j1)));
    }
    let (b, j2) = w.run(|w| import_families(w, &fams, family_keys))?;
    if let Some(s) = main.get_mut("summary").and_then(J::as_object_mut) {
        s.insert("families".into(), b.get("keys").cloned().unwrap_or_else(|| json!([])));
    }
    Ok((main, merge_j(Some(j1), Some(j2))))
}
