//! struct-types.js, the parts the footings and piles stand on: the IfcMaterial name of a material key, a size for a type name in the
//! file's own units, the type of an occurrence (made once, found again by class and name) and the occurrence's definition by it and
//! its material. A type with a profile set (`spec`) stands on the section catalogue of shapes/sections.js, which this crate does not
//! hold (see the ledger), so only types without one are made here.

use crate::api::R;
use crate::draw::writer::{W, round_d};
use crate::wapi::JV;
use cc_io_ifc::model::{Id, id_key};

/// `materialName(key)`: the IfcMaterial name written in the file
pub fn material_name(key: &str) -> &'static str {
    match key {
        "steel" => "Steel",
        "timber" => "Timber",
        _ => "Concrete",
    }
}
/// `sizeText(w, mm)`: whole millimetres, or inches when the file is in feet or inches
pub fn size_text(w: &W<'_>, mm: f64) -> String {
    let imperial = (w.unit_mm - 304.8).abs() < 0.01 || (w.unit_mm - 25.4).abs() < 0.01;
    if imperial { format!("{}\"", crate::js::num_str(round_d(mm / 25.4, 2))) } else { crate::js::num_str(crate::js::round(mm)) }
}
/// `typeFor(w, { cls, predefined, name })` without a profile set: the type of that class and name, made when the file has none. None in IFC2X3 for the classes it lacks.
pub fn type_for(w: &mut W<'_>, cls: &str, predefined: &str, name: &str) -> R<Option<Id>> {
    if !w.v4 && matches!(cls, "IFCFOOTINGTYPE" | "IFCPILETYPE") {
        return Ok(None);
    }
    for t in w.ids(cls) {
        if w.must(t)?.a("Name").val_str().as_deref() == Some(name) {
            return Ok(Some(t));
        }
    }
    let (g, oh, n) = (w.guid(), w.owner_history(), w.l(name));
    let id = w.make(cls, vec![g, oh, n, JV::Null, JV::Null, JV::Null, JV::Null, JV::Null, JV::Null, JV::e(predefined)])?;
    Ok(Some(id))
}
/// `setTyping(w, id, { cls, predefined, name, material })` (no profile set): the occurrence defined by that type (moved off another one) and given its material
pub fn set_typing(w: &mut W<'_>, id: Id, cls: &str, predefined: &str, name: &str, material: &str) -> R<()> {
    let ty = type_for(w, cls, predefined, name)?;
    if let Some(tid) = ty {
        for rid in w.ids("IFCRELDEFINESBYTYPE") {
            let r = w.must(rid)?;
            let objs = r.a("RelatedObjects").hrefs();
            if r.a("RelatingType").href().is_some_and(|x| id_key(x) == id_key(tid)) || !objs.iter().any(|h| id_key(*h) == id_key(id)) {
                continue;
            }
            let keep: Vec<JV> = objs.into_iter().filter(|h| id_key(*h) != id_key(id)).map(JV::H).collect();
            let mut l = w.touch(rid)?;
            if keep.is_empty() {
                w.api.delete(rid);
            } else {
                l.set("RelatedObjects", JV::L(keep));
                w.write(&mut l)?;
            }
        }
        w.relate_type(id, tid)?;
    }
    let cur = w.material_rel(id)?;
    let cur_line = match cur.and_then(|c| c.1) {
        Some(d) => w.line(d)?,
        None => None,
    };
    let class = cur_line.as_ref().map(|l| l.class.to_ascii_uppercase()).unwrap_or_default();
    let is_usage = class.ends_with("USAGE");
    let mat = w.material(material_name(material))?;
    if let (Some((rel, def)), Some(cl)) = (cur, &cur_line) {
        let def_is_mat = def.is_some_and(|d| id_key(d) == id_key(mat));
        if !is_usage && class == "IFCMATERIAL" && !def_is_mat {
            let nm = cl.a("Name").val_str().unwrap_or_default();
            if !["concrete", "timber", "steel"].iter().any(|m| nm == material_name(m)) {
                return Ok(());
            }
        }
        if !is_usage && def_is_mat {
            return Ok(());
        }
        let mut l = w.touch(rel)?;
        l.set("RelatingMaterial", JV::H(mat));
        w.write(&mut l)?;
        if is_usage && let Some(d) = def {
            w.touch(d)?;
            w.api.delete(d);
        }
        return Ok(());
    }
    if let Some((rel, def)) = cur {
        // the definition is gone from the file: the relation still names it, so it is replaced the same way
        let mut l = w.touch(rel)?;
        l.set("RelatingMaterial", JV::H(mat));
        w.write(&mut l)?;
        let _ = def;
        return Ok(());
    }
    w.associate_material(id, mat)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The rest of struct-types.js (BimCraft 0.17.0, FX.478 / FX.479 / MW.624): the section catalogue, the member's spec, its IFC profile,
// the type with its material profile set, the occurrence's typing and its weight. The section catalogue is cc-detail's
// (`shapes/sections.js`); the drawn profiles are `arch_profiles.rs`.

use crate::arch_profiles::{Profile, clean_profiles, flatten_loop, profile_area, profile_bounds, profile_to_json, starting_profiles};
use crate::draw::writer::{key_err, round6};
use crate::wapi::P;
use cc_detail::sections::{Loop, Shape, display_name, exact_area, outline, section_rows};
use std::collections::HashMap;
use std::sync::OnceLock;

/// `MATERIALS`
pub const MATERIALS: [&str; 3] = ["concrete", "steel", "timber"];
/// `PROFILES_PSET`
pub const PROFILES_PSET: &str = "CadCraft_Profiles";
/// `FAMILIES`: id, the table it comes from
pub const FAMILIES: [(&str, &str); 21] = [
    ("W", "aisc"),
    ("S", "aisc"),
    ("C", "aisc"),
    ("L", "aisc"),
    ("HSS", "aisc"),
    ("Pipe", "aisc"),
    ("IPE", "en"),
    ("HEA", "en"),
    ("HEB", "en"),
    ("UPN", "en"),
    ("UB", "uk"),
    ("UC", "uk"),
    ("PFC", "uk"),
    ("EA", "uk"),
    ("UEA", "uk"),
    ("SHS", "uk"),
    ("RHS", "uk"),
    ("CHS", "uk"),
    ("CFSHS", "uk"),
    ("CFRHS", "uk"),
    ("CFCHS", "uk"),
];
/// `sectionFamilies()` → (id, source)
pub fn section_families() -> Vec<(&'static str, &'static str)> {
    FAMILIES.to_vec()
}
/// `sectionNames(family)`
pub fn section_names(family: &str) -> Vec<String> {
    section_rows().iter().filter(|p| p.family == family).map(|p| p.name.clone()).collect()
}
/// `sectionLabel(name)`
pub fn section_label(name: &str) -> String {
    display_name(name)
}
fn by_name() -> &'static HashMap<String, usize> {
    static M: OnceLock<HashMap<String, usize>> = OnceLock::new();
    M.get_or_init(|| section_rows().iter().enumerate().map(|(i, p)| (p.name.to_uppercase(), i)).collect())
}
const UK_FAMILIES: [&str; 11] = ["UB", "UC", "PFC", "UEA", "EA", "CFSHS", "CFRHS", "CFCHS", "SHS", "RHS", "CHS"];
fn uk_alias(raw: &str) -> Option<&'static Shape> {
    let rows = section_rows();
    let get = |k: &str| by_name().get(k).and_then(|i| rows.get(*i));
    let mut k: String = raw.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '×' || c == '*' { 'X' } else { c }).collect();
    // /^(\d[\dX.]*)(UB|UC|PFC|UEA|EA|CFSHS|CFRHS|CFCHS|SHS|RHS|CHS)$/ → suffix + digits
    let run = k.char_indices().find(|(_, c)| !(c.is_ascii_digit() || *c == 'X' || *c == '.')).map_or(k.len(), |(i, _)| i);
    if run > 0 && k.starts_with(|c: char| c.is_ascii_digit()) {
        let (head, tail) = k.split_at(run);
        if ["UB", "UC", "PFC", "UEA", "EA", "CFSHS", "CFRHS", "CFCHS", "SHS", "RHS", "CHS"].contains(&tail) {
            k = format!("{tail}{head}");
        }
    }
    for f in ["SHS", "RHS", "CHS"] {
        if let Some(rest) = k.strip_prefix("HF").and_then(|r| r.strip_prefix(f)) {
            k = format!("{f}{rest}");
            break;
        }
    }
    // /^(CF)?SHS([\d.]+)X([\d.]+)$/
    {
        let (cf, rest) = match k.strip_prefix("CF") {
            Some(r) => ("CF", r),
            None => ("", k.as_str()),
        };
        if let Some(r) = rest.strip_prefix("SHS")
            && let Some((a, b)) = r.split_once('X')
        {
            let num = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.');
            if num(a) && num(b) {
                k = format!("{cf}SHS{a}X{a}X{b}");
            }
        }
    }
    // /^L(\d+)X(\d+)X([\d.]+)$/ → EA | UEA + k.slice(1)
    if let Some(r) = k.strip_prefix('L') {
        let parts: Vec<&str> = r.split('X').collect();
        if parts.len() == 3
            && !parts[0].is_empty()
            && parts[0].chars().all(|c| c.is_ascii_digit())
            && !parts[1].is_empty()
            && parts[1].chars().all(|c| c.is_ascii_digit())
            && !parts[2].is_empty()
            && parts[2].chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            let fam = if parts[0] == parts[1] { "EA" } else { "UEA" };
            k = format!("{fam}{r}");
        }
    }
    // /^(UB|…|CHS)\d/
    if !UK_FAMILIES.iter().any(|f| k.strip_prefix(f).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))) {
        return None;
    }
    if let Some(s) = get(&k) {
        return Some(s);
    }
    // k.replace(/X(\d+)$/, 'X$1.0')
    if let Some(i) = k.rfind('X')
        && k.len() > i + 1
        && k[i + 1..].chars().all(|c| c.is_ascii_digit())
        && let Some(s) = get(&format!("{k}.0"))
    {
        return Some(s);
    }
    get(k.strip_suffix(".0").unwrap_or(&k))
}
/// `findSection(name)`: a section by name (any case, the usual UK spellings of a UK size), or None
pub fn find_section(name: &str) -> Option<&'static Shape> {
    let key = crate::js::trim(name).to_uppercase();
    by_name().get(&key).and_then(|i| section_rows().get(*i)).or_else(|| uk_alias(&key))
}
/// `sectionRecord(name)`
pub fn section_record(name: &str) -> Option<&'static Shape> {
    find_section(name)
}
fn or0(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 0.0 } else { x }
}
/// A steel section's box: (across, depth)
fn box_of(p: &Shape) -> (f64, f64) {
    match p.kind.as_str() {
        "I" | "C" => (p.bf(), p.d()),
        "L" => (p.b(), if p.h.is_some() { p.h.unwrap_or(f64::NAN) } else { p.b() }),
        "RHS" => (p.b(), p.h.unwrap_or(f64::NAN)),
        "CHS" => (p.big_d(), p.big_d()),
        _ => (or0(p.b()), or0(p.t())),
    }
}
/// `sizeText(w, mm)` with the file's unit (None = no file)
pub fn size_text_unit(unit_mm: Option<f64>, mm: f64) -> String {
    let imperial = unit_mm.is_some_and(|u| (u - 304.8).abs() < 0.01 || (u - 25.4).abs() < 0.01);
    if imperial { format!("{}\"", crate::js::num_str(round_d(mm / 25.4, 2))) } else { crate::js::num_str(crate::js::round(mm)) }
}
/// `memberProfiles(w)`: the project's drawn profiles (its own and the starters not taken)
pub fn member_profiles(w: &mut W<'_>) -> R<Vec<Profile>> {
    let mut own: Vec<Profile> = Vec::new();
    if let Some(pj) = w.ids("IFCPROJECT").first().copied()
        && let Some(ps) = w.read_pset(pj, PROFILES_PSET)?
        && let Some(P::Str(t)) = ps.get("Profiles")
        && let Ok(doc) = serde_json::from_str::<serde_json::Value>(&t.lossy())
    {
        own = clean_profiles(&doc).0.profiles;
    }
    let mut out: Vec<Profile> = starting_profiles().into_iter().filter(|p| !own.iter().any(|o| o.id == p.id)).collect();
    out.extend(own);
    Ok(out)
}
/// `profileKey(p)`: text that changes when the profile does
pub fn profile_key(p: &Profile) -> String {
    let j = profile_to_json(p);
    format!("{}|{}", crate::jsv::stringify(&j["loops"]), p.name)
}
/// What `memberSpec` takes of a column or beam record.
#[derive(Clone, Debug, Default)]
pub struct MemberIn {
    pub shape: String,
    pub width: f64,
    pub depth: f64,
    pub section: String,
    pub material: String,
    pub profile_id: String,
}
/// `memberSpec`'s result.
#[derive(Clone, Debug)]
pub struct MemberSpec {
    pub shape: String,
    pub width: f64,
    pub depth: f64,
    pub section: String,
    pub material: String,
    pub area: f64,
    pub mass: f64,
    pub name: String,
    pub rec: Option<&'static Shape>,
    pub profile: Option<Profile>,
    pub profile_id: String,
    pub ox: f64,
    pub oy: f64,
}
/// `memberSpec(s, w)`: the member's section; struct.err.section for a name the catalogue does not have, struct.err.profile for a profile the project lacks
pub fn member_spec(s: &MemberIn, w: Option<&mut W<'_>>) -> R<MemberSpec> {
    let material = if MATERIALS.contains(&s.material.as_str()) { s.material.clone() } else { "concrete".to_string() };
    let unit = w.as_ref().map(|w| w.unit_mm);
    if s.shape == "profile" {
        let p = match w {
            Some(w) => member_profiles(w)?.into_iter().find(|x| x.id == s.profile_id),
            None => None,
        };
        let Some(p) = p else { return Err(key_err("struct.err.profile")) };
        let b = profile_bounds(&p);
        return Ok(MemberSpec {
            shape: "profile".into(),
            width: b.x1 - b.x0,
            depth: b.y1 - b.y0,
            section: p.id.clone(),
            material: material.clone(),
            area: profile_area(&p),
            mass: 0.0,
            name: format!("{} {}", material_name(&material), p.name),
            rec: None,
            profile_id: p.id.clone(),
            ox: (b.x0 + b.x1) / 2.0,
            oy: (b.y0 + b.y1) / 2.0,
            profile: Some(p),
        });
    }
    if s.shape == "steel" {
        let Some(rec) = find_section(&s.section) else { return Err(key_err("struct.err.section")) };
        let (width, depth) = box_of(rec);
        return Ok(MemberSpec {
            shape: "steel".into(),
            width,
            depth,
            section: rec.name.clone(),
            material: "steel".into(),
            area: match rec.area_pub {
                Some(a) if a != 0.0 && !a.is_nan() => a,
                _ => exact_area(rec),
            },
            mass: or0(rec.mass_pub.unwrap_or(f64::NAN)),
            name: display_name(&rec.name),
            rec: Some(rec),
            profile: None,
            profile_id: String::new(),
            ox: 0.0,
            oy: 0.0,
        });
    }
    let mat = if material == "steel" { "concrete".to_string() } else { material };
    let m = material_name(&mat);
    if s.shape == "round" {
        let d = s.width;
        return Ok(MemberSpec {
            shape: "round".into(),
            width: d,
            depth: d,
            section: String::new(),
            material: mat,
            area: std::f64::consts::PI * (d / 2.0) * (d / 2.0),
            mass: 0.0,
            name: format!("{m} D{}", size_text_unit(unit, d)),
            rec: None,
            profile: None,
            profile_id: String::new(),
            ox: 0.0,
            oy: 0.0,
        });
    }
    let (wd, dp) = (s.width, s.depth);
    Ok(MemberSpec {
        shape: "rect".into(),
        width: wd,
        depth: dp,
        section: String::new(),
        material: mat,
        area: wd * dp,
        mass: 0.0,
        name: format!("{m} {} x {}", size_text_unit(unit, wd), size_text_unit(unit, dp)),
        rec: None,
        profile: None,
        profile_id: String::new(),
        ox: 0.0,
        oy: 0.0,
    })
}
/// `sectionLoops(spec)`: the outline for plan previews (outer first)
pub fn section_loops(spec: &MemberSpec) -> Vec<Loop> {
    if let Some(p) = &spec.profile {
        return p.loops.iter().map(|l| flatten_loop(l, 10.0).into_iter().map(|q| [q[0] - spec.ox, q[1] - spec.oy]).collect()).collect();
    }
    if let Some(rec) = spec.rec {
        return outline(rec, 4);
    }
    let (hw, hd) = (spec.width / 2.0, spec.depth / 2.0);
    if spec.shape == "round" {
        let pts: Vec<[f64; 2]> = (0..24)
            .map(|i| {
                let a = f64::from(i) / 24.0 * std::f64::consts::PI * 2.0;
                [hw * a.cos(), hw * a.sin()]
            })
            .collect();
        return vec![pts];
    }
    vec![vec![[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]]]
}
/// `profileDef(w, spec)`: a parametric IfcProfileDef (a NEW line), centred
pub fn profile_def(w: &mut W<'_>, spec: &MemberSpec) -> R<Id> {
    let u = |w: &W<'_>, mm: f64| round6(w.u(mm));
    let opt = |w: &W<'_>, mm: f64| if mm > 0.0 { JV::Num(round6(w.u(mm))) } else { JV::Null };
    let nm = w.l(&spec.name);
    if spec.profile.is_some() {
        let mut loops = section_loops(spec).into_iter();
        let outer = loops.next().unwrap_or_default();
        let holes: Vec<Vec<[f64; 2]>> = loops.collect();
        return w.profile_voids(&outer, &holes, Some(&spec.name));
    }
    let area = || JV::s("AREA");
    let pos = |w: &mut W<'_>| -> R<JV> {
        let o = w.point2(0.0, 0.0)?;
        let a = w.make("IFCAXIS2PLACEMENT2D", vec![JV::H(o), JV::Null])?;
        Ok(JV::H(a))
    };
    let Some(p) = spec.rec else {
        let pos = pos(w)?;
        if spec.shape == "round" {
            return w.make("IFCCIRCLEPROFILEDEF", vec![area(), nm, pos, JV::Num(u(w, spec.width / 2.0))]);
        }
        return w.make("IFCRECTANGLEPROFILEDEF", vec![area(), nm, pos, JV::Num(u(w, spec.width)), JV::Num(u(w, spec.depth))]);
    };
    let pos = pos(w)?;
    let v4 = w.v4;
    let n = |w: &W<'_>, v: f64| JV::Num(u(w, v));
    match p.kind.as_str() {
        "I" => {
            let mut a = vec![area(), nm, pos, n(w, p.bf()), n(w, p.d()), n(w, p.tw()), n(w, p.tf()), opt(w, p.r())];
            if v4 {
                a.extend([JV::Null, JV::Null]);
            }
            w.make("IFCISHAPEPROFILEDEF", a)
        }
        "C" => {
            let mut a = vec![area(), nm, pos, n(w, p.d()), n(w, p.bf()), n(w, p.tw()), n(w, p.tf()), opt(w, p.r()), JV::Null, JV::Null];
            if !v4 {
                a.push(JV::Null);
            }
            w.make("IFCUSHAPEPROFILEDEF", a)
        }
        "L" => {
            let h = if p.h.is_some() { p.h.unwrap_or(f64::NAN) } else { p.b() };
            let mut a = vec![area(), nm, pos, n(w, h), n(w, p.b()), n(w, p.t()), JV::Null, JV::Null, JV::Null];
            if !v4 {
                a.extend([JV::Null, JV::Null]);
            }
            w.make("IFCLSHAPEPROFILEDEF", a)
        }
        "RHS" => {
            let a = vec![area(), nm, pos, n(w, p.b()), n(w, p.h.unwrap_or(f64::NAN)), n(w, p.t()), opt(w, p.ri()), opt(w, p.ro())];
            w.make("IFCRECTANGLEHOLLOWPROFILEDEF", a)
        }
        "CHS" => {
            let a = vec![area(), nm, pos, n(w, p.big_d() / 2.0), n(w, p.t())];
            w.make("IFCCIRCLEHOLLOWPROFILEDEF", a)
        }
        _ => w.make("IFCRECTANGLEPROFILEDEF", vec![area(), nm, pos, n(w, spec.width), n(w, spec.depth)]),
    }
}
/// What `typeFor` answers: the type line and its material profile set (None for each when there is none).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TypeRef {
    pub id: Option<Id>,
    pub set: Option<Id>,
}
fn class_of(w: &W<'_>, id: Id) -> R<String> {
    Ok(w.line(id)?.map(|l| l.class.to_ascii_uppercase()).unwrap_or_default())
}
/// `typeFor(w, { cls, predefined, name, spec, material })`: the IfcColumnType / IfcBeamType / IfcFootingType / IfcPileType of that name (made once per
/// file); with a spec, IFC4 files give it an IfcMaterialProfileSet (one IfcMaterialProfile: the material and the profile).
pub fn type_for_spec(
    w: &mut W<'_>,
    cls: &str,
    predefined: &str,
    name: &str,
    spec: Option<&MemberSpec>,
    material: Option<&str>,
) -> R<TypeRef> {
    if !w.v4 && matches!(cls, "IFCFOOTINGTYPE" | "IFCPILETYPE") {
        return Ok(TypeRef::default());
    }
    let mut id = None;
    for t in w.ids(cls) {
        if w.must(t)?.a("Name").val_str().as_deref() == Some(name) {
            id = Some(t);
            break;
        }
    }
    let mut set = None;
    match id {
        None => {
            let (g, oh, n) = (w.guid(), w.owner_history(), w.l(name));
            let t = w.make(cls, vec![g, oh, n, JV::Null, JV::Null, JV::Null, JV::Null, JV::Null, JV::Null, JV::e(predefined)])?;
            id = Some(t);
            if let Some(spec) = spec
                && w.v4
            {
                let mat = w.material(material_name(material.unwrap_or(&spec.material)))?;
                let pd = profile_def(w, spec)?;
                let nl = w.l(name);
                let mp = w.make("IFCMATERIALPROFILE", vec![nl, JV::Null, JV::H(mat), JV::H(pd), JV::Null, JV::Null])?;
                let nl = w.l(name);
                let s = w.make("IFCMATERIALPROFILESET", vec![nl, JV::Null, JV::L(vec![JV::H(mp)]), JV::Null])?;
                w.associate_material(t, s)?;
                set = Some(s);
            }
        }
        Some(t) => {
            if spec.is_some()
                && w.v4
                && let Some((_, Some(def))) = w.material_rel(t)?
                && class_of(w, def)?.ends_with("PROFILESET")
            {
                set = Some(def);
            }
        }
    }
    Ok(TypeRef { id, set })
}
/// `setTyping(w, id, { cls, predefined, name, spec, material, cardinal })`: the occurrence defined by that type (moved off another one) and given its
/// material: an IfcMaterialProfileSetUsage of the type's set (IFC4, members), else the IfcMaterial.
pub fn set_typing_spec(
    w: &mut W<'_>,
    id: Id,
    cls: &str,
    predefined: &str,
    name: &str,
    spec: Option<&MemberSpec>,
    material: &str,
    cardinal: f64,
) -> R<TypeRef> {
    let ty = type_for_spec(w, cls, predefined, name, spec, Some(material))?;
    if let Some(tid) = ty.id {
        for rid in w.ids("IFCRELDEFINESBYTYPE") {
            let r = w.must(rid)?;
            let objs = r.a("RelatedObjects").hrefs();
            if r.a("RelatingType").href().is_some_and(|x| id_key(x) == id_key(tid)) || !objs.iter().any(|h| id_key(*h) == id_key(id)) {
                continue;
            }
            let keep: Vec<JV> = objs.into_iter().filter(|h| id_key(*h) != id_key(id)).map(JV::H).collect();
            let mut l = w.touch(rid)?;
            if keep.is_empty() {
                w.api.delete(rid);
            } else {
                l.set("RelatedObjects", JV::L(keep));
                w.write(&mut l)?;
            }
        }
        w.relate_type(id, tid)?;
    }
    let cur = w.material_rel(id)?;
    let cur_def = cur.and_then(|c| c.1);
    let cur_line = match cur_def {
        Some(d) => w.line(d)?,
        None => None,
    };
    let class = cur_line.as_ref().map(|l| l.class.to_ascii_uppercase()).unwrap_or_default();
    let is_usage = class.ends_with("USAGE");
    let mat = w.material(material_name(material))?;
    let def_is = |d: Option<Id>, m: Id| d.is_some_and(|x| id_key(x) == id_key(m));
    // MW.558: a material put on this element itself stays when the element is made again
    if let (Some(_), Some(cl)) = (cur, &cur_line)
        && !is_usage
        && class == "IFCMATERIAL"
        && !def_is(cur_def, mat)
    {
        let nm = cl.a("Name").val_str().unwrap_or_default();
        if ty.set.is_some() || !MATERIALS.iter().any(|m| nm == material_name(m)) {
            return Ok(ty);
        }
    }
    let replace = |w: &mut W<'_>, rel: Id, to: JV| -> R<()> {
        let mut l = w.touch(rel)?;
        l.set("RelatingMaterial", to);
        w.write(&mut l)?;
        if is_usage && let Some(d) = cur_def {
            w.touch(d)?;
            w.api.delete(d);
        }
        Ok(())
    };
    if let Some(set) = ty.set {
        if is_usage && cur_line.as_ref().and_then(|l| l.a("ForProfileSet").href()).is_some_and(|h| id_key(h) == id_key(set)) {
            return Ok(ty);
        }
        let usage = w.make("IFCMATERIALPROFILESETUSAGE", vec![JV::H(set), JV::Num(cardinal), JV::Null])?;
        match cur {
            Some((rel, _)) => replace(w, rel, JV::H(usage))?,
            None => {
                w.associate_material(id, usage)?;
            }
        }
        return Ok(ty);
    }
    if cur.is_some() && !is_usage && def_is(cur_def, mat) {
        return Ok(ty);
    }
    match cur {
        Some((rel, _)) => replace(w, rel, JV::H(mat))?,
        None => {
            w.associate_material(id, mat)?;
        }
    }
    Ok(ty)
}
/// `setWeight(w, id, qtoName, kg)`: an IfcQuantityWeight 'GrossWeight' in the element's quantity set
pub fn set_weight(w: &mut W<'_>, id: Id, qto: &str, kg: f64) -> R<()> {
    let Some((def, _, line)) = w.def_named(id, qto)? else { return Ok(()) };
    let v = round_d(kg, 3);
    for h in line.a("Quantities").hrefs() {
        if let Some(q) = w.line(h)?
            && q.a("Name").val_str().as_deref() == Some("GrossWeight")
        {
            let mut l = w.touch(h)?;
            l.set("WeightValue", JV::Num(v));
            w.write(&mut l)?;
            return Ok(());
        }
    }
    let n = w.t("IFCLABEL", P::s("GrossWeight"));
    let mut args = vec![n, JV::Null, JV::Null, JV::Num(v)];
    if w.v4 {
        args.push(JV::Null);
    }
    let q = w.make("IFCQUANTITYWEIGHT", args)?;
    let mut s = w.touch(def)?;
    let mut list = match s.a("Quantities") {
        JV::L(v) => v.clone(),
        _ => Vec::new(),
    };
    list.push(JV::H(q));
    s.set("Quantities", JV::L(list));
    w.write(&mut s)?;
    Ok(())
}
