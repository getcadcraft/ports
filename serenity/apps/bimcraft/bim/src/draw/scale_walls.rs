//! scale-extra.js `scaleSizesIn`, the whole of it ("Scale sizes too", MW.612, MW.1083, MW.1227): a wall with two thicknesses keeps both,
//! scaled; any other wall takes a wall type whose layers are k times these (made once, used again by name); a plain column or beam section grows
//! with the model, a steel or drawn-profile one is kept as it is and counted. The columns and beams half is [`crate::draw::scale_members`].

use serde_json::{Value as J, json};

use crate::api::R;
use crate::draw::scale_members::scale_member_sizes_in;
use crate::draw::wall_assemblies::{read_assemblies, write_assembly};
use crate::draw::wall_model::read_model_walls;
use crate::draw::wall_taper::RawNum;
use crate::draw::wall_write::{TaperChange, UpdateOpts, WallChanges, type_name, update_wall, wall_type};
use crate::draw::writer::W;
use crate::wapi::P;

fn t1(v: f64) -> f64 {
    crate::js::round(v * 10.0) / 10.0
}
/// `scaledType(w, key, k, made)`: the wall type whose layers are k times these: made once in the project, used again by name
pub fn scaled_type(w: &mut W<'_>, key: &str, k: f64, made: &mut Vec<(String, String)>, starter_lod: Option<i64>) -> R<Option<String>> {
    if let Some((_, v)) = made.iter().find(|(a, _)| a == key) {
        return Ok(Some(v.clone()));
    }
    let Some(base) = wall_type(w, key, starter_lod)? else { return Ok(None) };
    let word = crate::js::num_str(crate::js::round(k * 1000.0) / 1000.0);
    let stem_key: String = {
        let k0 = key.strip_prefix("wall-").unwrap_or(key);
        let s: String = k0.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).collect();
        crate::js::slice16(&format!("wall-{s}"), 66)
    };
    let nk = format!("{stem_key}-x{}", crate::js::slice16(&word.replacen('.', "_", 1), 10));
    let have = read_assemblies(w, "wall")?;
    if !have.iter().any(|x| matches!(&x.key, P::Str(_)) && x.key.string() == nk) {
        let layers: Vec<J> = base
            .get("layers")
            .and_then(J::as_array)
            .map(|a| {
                a.iter()
                    .map(|l| {
                        let mut o = l.as_object().cloned().unwrap_or_default();
                        let t = l.get("t").and_then(J::as_f64).unwrap_or(f64::NAN);
                        o.insert("t".into(), crate::jsv::jnum(t1(t * k)));
                        J::Object(o)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let stem = crate::js::slice16(&format!("{} ×{word}", type_name(&base)), 94);
        let taken: Vec<String> = have
            .iter()
            .map(|x| x.recipe.as_ref().and_then(|r| r.get("name")).and_then(J::as_str).unwrap_or_default().to_lowercase())
            .collect();
        let mut name = stem.clone();
        let mut i = 2;
        while taken.contains(&name.to_lowercase()) {
            name = format!("{stem} {i}");
            i += 1;
        }
        let mut input = base.as_object().cloned().unwrap_or_default();
        input.insert("key".into(), J::from(nk.clone()));
        input.insert("name".into(), J::from(name));
        input.insert("layers".into(), J::Array(layers));
        input.insert("custom".into(), J::Bool(true));
        write_assembly(w, &J::Object(input), None)?;
    }
    made.push((key.to_string(), nk.clone()));
    Ok(Some(nk))
}
/// `scaleSizesIn(w, targets, k, report)` → how many were kept (`report.kept`). `starter_lod` = the LOD tag the project's Default Policies give starter types.
pub fn scale_sizes_in(w: &mut W<'_>, targets: &[String], k: f64, starter_lod: Option<i64>) -> R<usize> {
    let mut made: Vec<(String, String)> = Vec::new();
    let walls: Vec<_> = read_model_walls(w, None)?.into_iter().filter(|x| targets.contains(&x.base.guid)).collect();
    let opts = UpdateOpts { carry_joined: false, previous_type: None };
    for x in walls {
        let guid = x.base.guid.clone();
        let ts = x.ts.filter(|v| *v != 0.0 && !v.is_nan());
        if let Some(ts) = ts {
            let raw = |v: f64| RawNum { nullish: false, n: t1(v * k) };
            let te = x.te.unwrap_or(f64::NAN);
            let ch = WallChanges {
                taper: TaperChange::Set { ts: raw(ts), te: raw(te), fix: x.fix.map(str::to_string) },
                ..WallChanges::default()
            };
            update_wall(w, &guid, &ch, &opts, starter_lod)?;
        } else if let Some(key) = scaled_type(w, &x.base.type_key, k, &mut made, starter_lod)? {
            let ch = WallChanges { type_key: Some(key), ..WallChanges::default() };
            update_wall(w, &guid, &ch, &opts, starter_lod)?;
        }
    }
    scale_member_sizes_in(w, targets, k)
}
/// The result as the oracle records it
pub fn report_json(kept: usize) -> J {
    json!({"kept": kept})
}
