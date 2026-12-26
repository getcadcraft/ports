//! io/pbr.js: imported materials in OpenPBR terms (0.7 XF.1): glTF 2.0 materials and the KHR_materials_* extensions to
//! OpenPBR parameters and back, and an FBX material's Properties70. Colours are linear AP1 (render's working space).
//!
//! Parameters are a JSON object in the order the JavaScript sets them, so the result compares to the JS's JSON.

use cc_m3d::js;
use cc_m3d::pt_spec::{AP1_TO_REC709, mul3, rgb_to_ap1};
use serde_json::{Map, Value};

use crate::gltf_read::{Material, TexRef};
use crate::num::precision_num;

/// `ap1(rgb)`: the first three channels in linear AP1, none below zero.
pub fn ap1(rgb: [f64; 3]) -> [f64; 3] {
    rgb_to_ap1(rgb).map(|x| js::max(0.0, x))
}
/// `rec709(c)`: linear AP1 to linear Rec.709, none below zero.
pub fn rec709(c: [f64; 3]) -> [f64; 3] {
    mul3(AP1_TO_REC709, c).map(|x| js::max(0.0, x))
}
fn clamp01(x: f64) -> f64 {
    js::min(1.0, js::max(0.0, x))
}
/// `round(v)`: seven significant digits (`Number(v.toPrecision(7))`), through arrays.
pub fn round(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(round).collect()),
        Value::Number(n) => n.as_f64().map_or_else(|| v.clone(), |x| num(precision_num(x, 7))),
        other => other.clone(),
    }
}
fn num(x: f64) -> Value {
    Value::from(x)
}
fn arr(a: &[f64]) -> Value {
    Value::Array(a.iter().map(|x| num(*x)).collect())
}

/// What `gltfToOpenPBR` returns: the parameters, and which glTF textures feed which parameter.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenPbr {
    pub params: Map<String, Value>,
    pub textures: Vec<(&'static str, TexRef)>,
}

/// `gltfToOpenPBR(m)`: a glTF material to OpenPBR parameters (only the ones it sets) and the textures that feed them.
pub fn gltf_to_open_pbr(m: &Material) -> OpenPbr {
    let mut p = Map::new();
    let mut tex: Vec<(&'static str, TexRef)> = Vec::new();
    let mut put = |k: &str, v: Value| {
        p.insert(k.to_string(), v);
    };
    let bc = [m.base_color[0], m.base_color[1], m.base_color[2]];
    if m.unlit {
        put("base_weight", num(0.0));
        put("specular_weight", num(0.0));
        put("emission_color", arr(&ap1(bc)));
        put("emission_luminance", num(1.0));
        if let Some(t) = &m.base_color_tex {
            tex.push(("emission_color", t.clone()));
        }
        return OpenPbr { params: round_map(p), textures: tex };
    }
    put("base_color", arr(&ap1(bc)));
    put("base_metalness", num(clamp01(m.metallic)));
    put("specular_roughness", num(clamp01(m.roughness)));
    if let Some(t) = &m.base_color_tex {
        tex.push(("base_color", t.clone()));
    }
    if let Some(t) = &m.metallic_roughness_tex {
        tex.push(("base_metalness", t.clone()));
        tex.push(("specular_roughness", t.clone()));
    }
    if let Some(t) = &m.normal_tex {
        tex.push(("geometry_normal", t.clone()));
    }
    if let Some(t) = &m.occlusion_tex {
        tex.push(("occlusion", t.clone()));
    }
    if m.ior != 1.5 {
        put("specular_ior", num(m.ior));
    }
    if let Some(s) = &m.specular {
        put("specular_weight", num(js::max(0.0, s.factor)));
        put("specular_color", arr(&ap1(s.color)));
        if let Some(t) = &s.tex {
            tex.push(("specular_weight", t.clone()));
        }
        if let Some(t) = &s.color_tex {
            tex.push(("specular_color", t.clone()));
        }
    }
    if js::truthy(m.transmission) {
        put("transmission_weight", num(clamp01(m.transmission)));
        if let Some(t) = &m.transmission_tex {
            tex.push(("transmission_weight", t.clone()));
        }
    }
    if let Some(v) = &m.volume {
        if v.attenuation_distance.is_finite() && v.attenuation_distance > 0.0 {
            put("transmission_color", arr(&ap1(v.attenuation_color)));
            put("transmission_depth", num(v.attenuation_distance));
        }
        if !(v.thickness > 0.0) {
            put("geometry_thin_walled", Value::Bool(true));
        }
    } else if js::truthy(m.transmission) {
        // glTF: transmission without a volume is a thin surface
        put("geometry_thin_walled", Value::Bool(true));
    }
    if let Some(c) = m.clearcoat.as_ref().filter(|c| c.factor > 0.0) {
        put("coat_weight", num(clamp01(c.factor)));
        put("coat_roughness", num(clamp01(c.roughness)));
        put("coat_ior", num(1.5));
        if let Some(t) = &c.tex {
            tex.push(("coat_weight", t.clone()));
        }
        if let Some(t) = &c.roughness_tex {
            tex.push(("coat_roughness", t.clone()));
        }
        if let Some(t) = &c.normal_tex {
            tex.push(("geometry_coat_normal", t.clone()));
        }
    }
    if let Some(s) = m.sheen.as_ref().filter(|s| s.color.iter().any(|c| *c > 0.0)) {
        put("fuzz_weight", num(1.0));
        put("fuzz_color", arr(&ap1(s.color)));
        put("fuzz_roughness", num(clamp01(s.roughness)));
        if let Some(t) = &s.color_tex {
            tex.push(("fuzz_color", t.clone()));
        }
    }
    if let Some(i) = m.iridescence.as_ref().filter(|i| i.factor > 0.0) {
        put("thin_film_weight", num(clamp01(i.factor)));
        put("thin_film_thickness", num(i.thickness_max / 1000.0));
        put("thin_film_ior", num(i.ior));
    }
    if let Some(a) = m.anisotropy.as_ref().filter(|a| a.strength > 0.0) {
        put("specular_roughness_anisotropy", num(clamp01(a.strength)));
    }
    if m.dispersion > 0.0 {
        put("transmission_dispersion_scale", num(1.0));
        put("transmission_dispersion_abbe_number", num(20.0 / m.dispersion));
    }
    let strength = m.emissive_strength;
    if m.emissive.iter().any(|c| *c > 0.0) && strength > 0.0 {
        let peak = m.emissive.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b));
        put("emission_color", arr(&ap1(m.emissive.map(|c| c / peak))));
        put("emission_luminance", num(peak * strength));
        if let Some(t) = &m.emissive_tex {
            tex.push(("emission_color", t.clone()));
        }
    }
    if m.alpha_mode != "OPAQUE" {
        let o = if m.alpha_mode == "MASK" { if m.base_color[3] >= m.alpha_cutoff { 1.0 } else { 0.0 } } else { clamp01(m.base_color[3]) };
        put("geometry_opacity", num(o));
    }
    OpenPbr { params: round_map(p), textures: tex }
}

/// `round(p)` of the JavaScript is called on the parameters object, which is neither an array nor a number, so it hands the
/// object back as it is: the parameters keep every digit (only `openPBRToGltf` rounds, on its numbers and arrays).
fn round_map(p: Map<String, Value>) -> Map<String, Value> {
    p
}

fn pnum(p: &Map<String, Value>, k: &str) -> Option<f64> {
    p.get(k).and_then(Value::as_f64)
}
fn pgt0(p: &Map<String, Value>, k: &str) -> bool {
    pnum(p, k).is_some_and(|x| x > 0.0)
}
fn p3(p: &Map<String, Value>, k: &str, d: [f64; 3]) -> [f64; 3] {
    match p.get(k).and_then(Value::as_array) {
        Some(a) if a.len() >= 3 => [0, 1, 2].map(|i| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN)),
        _ => d,
    }
}

/// What `openPBRToGltf` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct GltfOut {
    pub material: Map<String, Value>,
    pub extensions_used: Vec<String>,
}

/// `openPBRToGltf(params)`: the other way, for glTF writers (KHR_materials_* where needed).
pub fn open_pbr_to_gltf(p: &Map<String, Value>) -> GltfOut {
    let mut used: Vec<String> = Vec::new();
    let mut out = Map::new();
    let mut pbr = Map::new();
    let mut ext = Map::new();
    let base = rec709(p3(p, "base_color", [0.8, 0.8, 0.8]));
    let opacity = pnum(p, "geometry_opacity").unwrap_or(1.0);
    pbr.insert("baseColorFactor".into(), round(&arr(&[base[0], base[1], base[2], opacity])));
    pbr.insert("metallicFactor".into(), round(&num(pnum(p, "base_metalness").unwrap_or(0.0))));
    pbr.insert("roughnessFactor".into(), round(&num(pnum(p, "specular_roughness").unwrap_or(0.3))));
    out.insert("pbrMetallicRoughness".into(), Value::Object(pbr));
    out.insert("extensions".into(), Value::Null);
    if opacity < 1.0 {
        out.insert("alphaMode".into(), Value::String("BLEND".into()));
    }
    let mut add = |name: &str, body: Map<String, Value>| {
        if !used.iter().any(|u| u == name) {
            used.push(name.to_string());
        }
        ext.insert(name.to_string(), Value::Object(body));
    };
    let obj = |kv: Vec<(&str, Value)>| kv.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<Map<String, Value>>();
    if let Some(ior) = pnum(p, "specular_ior").filter(|i| *i != 1.5) {
        add("KHR_materials_ior", obj(vec![("ior", round(&num(ior)))]));
    }
    if p.contains_key("specular_weight") || p.contains_key("specular_color") {
        let c = rec709(p3(p, "specular_color", [1.0, 1.0, 1.0]));
        add(
            "KHR_materials_specular",
            obj(vec![("specularFactor", round(&num(pnum(p, "specular_weight").unwrap_or(1.0)))), ("specularColorFactor", round(&arr(&c)))]),
        );
    }
    if pgt0(p, "transmission_weight") {
        add("KHR_materials_transmission", obj(vec![("transmissionFactor", round(&num(pnum(p, "transmission_weight").unwrap_or(0.0))))]));
        if !p.get("geometry_thin_walled").is_some_and(|v| v.as_bool() == Some(true)) {
            // glTF needs a thickness for a volume; ModelCraft geometry is real size
            let mut v = vec![("thicknessFactor", num(1.0))];
            if pgt0(p, "transmission_depth") {
                v.push(("attenuationDistance", round(&num(pnum(p, "transmission_depth").unwrap_or(0.0)))));
                v.push(("attenuationColor", round(&arr(&rec709(p3(p, "transmission_color", [1.0, 1.0, 1.0]))))));
            }
            add("KHR_materials_volume", obj(v));
        }
    }
    if pgt0(p, "coat_weight") {
        add(
            "KHR_materials_clearcoat",
            obj(vec![
                ("clearcoatFactor", round(&num(pnum(p, "coat_weight").unwrap_or(0.0)))),
                ("clearcoatRoughnessFactor", round(&num(pnum(p, "coat_roughness").unwrap_or(0.0)))),
            ]),
        );
    }
    if pgt0(p, "fuzz_weight") {
        let w = pnum(p, "fuzz_weight").unwrap_or(0.0);
        let c = rec709(p3(p, "fuzz_color", [1.0, 1.0, 1.0])).map(|c| c * w);
        add(
            "KHR_materials_sheen",
            obj(vec![
                ("sheenColorFactor", round(&arr(&c))),
                ("sheenRoughnessFactor", round(&num(pnum(p, "fuzz_roughness").unwrap_or(0.5)))),
            ]),
        );
    }
    if pgt0(p, "thin_film_weight") {
        let th = round(&num(pnum(p, "thin_film_thickness").unwrap_or(0.5) * 1000.0));
        add(
            "KHR_materials_iridescence",
            obj(vec![
                ("iridescenceFactor", round(&num(pnum(p, "thin_film_weight").unwrap_or(0.0)))),
                ("iridescenceIor", round(&num(pnum(p, "thin_film_ior").unwrap_or(1.4)))),
                ("iridescenceThicknessMinimum", th.clone()),
                ("iridescenceThicknessMaximum", th),
            ]),
        );
    }
    if pgt0(p, "specular_roughness_anisotropy") {
        add(
            "KHR_materials_anisotropy",
            obj(vec![("anisotropyStrength", round(&num(pnum(p, "specular_roughness_anisotropy").unwrap_or(0.0))))]),
        );
    }
    if pgt0(p, "transmission_dispersion_scale") {
        let d =
            20.0 / pnum(p, "transmission_dispersion_abbe_number").unwrap_or(20.0) * pnum(p, "transmission_dispersion_scale").unwrap_or(0.0);
        add("KHR_materials_dispersion", obj(vec![("dispersion", round(&num(d)))]));
    }
    let mut emissive: Option<Value> = None;
    let mut estrength: Option<f64> = None;
    if pgt0(p, "emission_luminance") {
        let e = rec709(p3(p, "emission_color", [1.0, 1.0, 1.0]));
        let peak = js::max(e.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b)), 1e-9);
        emissive = Some(round(&arr(&e.map(|c| c / peak))));
        let strength = pnum(p, "emission_luminance").unwrap_or(0.0) * peak;
        if (strength - 1.0).abs() > 1e-6 {
            estrength = Some(strength);
        }
    }
    if let Some(s) = estrength {
        add("KHR_materials_emissive_strength", obj(vec![("emissiveStrength", round(&num(s)))]));
    }
    if let Some(e) = emissive {
        out.insert("emissiveFactor".into(), e);
    }
    if ext.is_empty() {
        out.shift_remove("extensions");
    } else {
        out.insert("extensions".into(), Value::Object(ext));
    }
    GltfOut { material: out, extensions_used: used }
}

/// `fbxToOpenPBR(props)`: an FBX Material's Properties70 (lambert / phong / Maya Standard Surface / 3ds Max Physical
/// names) to OpenPBR parameters. `props` maps a property name to its array of values.
pub fn fbx_to_open_pbr(props: &Map<String, Value>) -> Map<String, Value> {
    let v3 = |k: &str| -> Option<[f64; 3]> {
        let a = props.get(k)?.as_array()?;
        if a.len() < 3 {
            return None;
        }
        let g = |i: usize| a.get(i).and_then(Value::as_f64).filter(|x| x.is_finite());
        Some([g(0)?, g(1)?, g(2)?])
    };
    let n = |k: &str| -> Option<f64> { props.get(k)?.as_array()?.first().and_then(Value::as_f64).filter(|x| x.is_finite()) };
    let mut p = Map::new();
    let mut put = |k: &str, v: Value| {
        p.insert(k.to_string(), v);
    };
    // Maya Standard Surface / Arnold names first, then 3ds Max Physical, then the classic lambert / phong ones
    let base = v3("Maya|baseColor").or_else(|| v3("3dsMax|Parameters|base_color")).or_else(|| v3("DiffuseColor")).or_else(|| v3("Diffuse"));
    if let Some(b) = base {
        let k = n("Maya|base").or_else(|| n("DiffuseFactor")).unwrap_or(1.0);
        put("base_color", arr(&ap1(b.map(|c| c * k))));
    }
    if let Some(m) = n("Maya|metalness").or_else(|| n("3dsMax|Parameters|metalness")) {
        put("base_metalness", num(clamp01(m)));
    }
    let rough = n("Maya|specularRoughness").or_else(|| n("3dsMax|Parameters|roughness"));
    if let Some(r) = rough {
        put("specular_roughness", num(clamp01(r)));
    } else if n("Shininess").is_some() || n("ShininessExponent").is_some() {
        // Blinn–Phong exponent → roughness (α² = 2 / (s + 2), roughness = √α), the usual published conversion
        let s = js::max(0.0, n("ShininessExponent").or_else(|| n("Shininess")).unwrap_or(0.0));
        put("specular_roughness", num(clamp01(libm::sqrt(libm::sqrt(2.0 / (s + 2.0))))));
    }
    if let Some(i) = n("Maya|specularIOR").or_else(|| n("3dsMax|Parameters|trans_ior")).filter(|i| *i > 1.0) {
        put("specular_ior", num(i));
    }
    if let Some(t) = n("Maya|transmission").or_else(|| n("3dsMax|Parameters|transparency")).filter(|t| *t > 0.0) {
        put("transmission_weight", num(clamp01(t)));
    }
    if let Some(c) = n("Maya|coat").or_else(|| n("3dsMax|Parameters|coating")).filter(|c| *c > 0.0) {
        put("coat_weight", num(clamp01(c)));
        let r = n("Maya|coatRoughness").or_else(|| n("3dsMax|Parameters|coat_roughness")).unwrap_or(0.0);
        put("coat_roughness", num(clamp01(r)));
    }
    let em = v3("Maya|emissionColor").or_else(|| v3("EmissiveColor")).or_else(|| v3("Emissive"));
    let emw = n("Maya|emission").or_else(|| n("EmissiveFactor")).unwrap_or(1.0);
    if let Some(e) = em.filter(|e| e.iter().any(|c| *c > 0.0) && emw > 0.0) {
        let peak = e.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b));
        put("emission_color", arr(&ap1(e.map(|c| c / peak))));
        put("emission_luminance", num(peak * emw));
    }
    let opacity = n("Opacity").or_else(|| match (n("TransparencyFactor"), v3("TransparentColor")) {
        (Some(f), Some(c)) => Some(1.0 - f * c.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b))),
        _ => None,
    });
    if let Some(o) = opacity.filter(|o| *o < 1.0) {
        put("geometry_opacity", num(clamp01(o)));
    }
    round_map(p)
}
