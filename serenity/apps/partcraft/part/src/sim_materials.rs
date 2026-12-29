//! materials.js — isotropic linear-elastic materials for Simulation (DOM-free). E and yield in MPa, density in kg/m³ (`tonnes_per_mm3`
//! converts for the solver, whose mass unit is the tonne so that N = t·mm/s²), ν Poisson's ratio; for thermal studies k W/(m·K),
//! cp J/(kg·K), alpha 1/K. Names come from the language catalog (`study.mat.<id>`), read where they are shown.

use crate::i18n::t;
use crate::{js, jv};
use serde_json::Value;

pub type FR<T> = Result<T, String>;

/// One library material.
pub struct Lib {
    pub id: &'static str,
    pub e: f64,
    pub nu: f64,
    pub density: f64,
    pub yield_: f64,
    pub k: f64,
    pub cp: f64,
    pub alpha: f64,
}
pub const MATERIALS: [Lib; 7] = [
    Lib { id: "steel", e: 200_000.0, nu: 0.26, density: 7850.0, yield_: 250.0, k: 51.9, cp: 486.0, alpha: 11.7e-6 },
    Lib { id: "ss304", e: 193_000.0, nu: 0.29, density: 8000.0, yield_: 215.0, k: 16.2, cp: 500.0, alpha: 17.3e-6 },
    Lib { id: "al6061", e: 68_900.0, nu: 0.33, density: 2700.0, yield_: 276.0, k: 167.0, cp: 896.0, alpha: 23.6e-6 },
    Lib { id: "ti64", e: 113_800.0, nu: 0.342, density: 4430.0, yield_: 880.0, k: 6.7, cp: 526.3, alpha: 8.6e-6 },
    Lib { id: "abs", e: 2300.0, nu: 0.35, density: 1050.0, yield_: 40.0, k: 0.17, cp: 1400.0, alpha: 90e-6 },
    Lib { id: "pla", e: 3600.0, nu: 0.36, density: 1240.0, yield_: 60.0, k: 0.13, cp: 1800.0, alpha: 68e-6 },
    Lib { id: "nylon", e: 2900.0, nu: 0.39, density: 1140.0, yield_: 70.0, k: 0.25, cp: 1670.0, alpha: 80e-6 },
];
/// Standard gravity, mm/s².
pub const G_MM: f64 = 9810.0;

/// `materialById(id)`.
pub fn material_by_id(id: &str) -> Option<&'static Lib> {
    MATERIALS.iter().find(|m| m.id == id)
}
/// `tonnesPerMm3(kgPerM3)`.
pub fn tonnes_per_mm3(kg_per_m3: f64) -> f64 {
    kg_per_m3 * 1e-12
}

/// A material as `readMaterial` returns it.
#[derive(Clone, Debug)]
pub struct SimMaterial {
    pub id: String,
    pub name: String,
    pub e: f64,
    pub nu: f64,
    pub density: f64,
    pub yield_: f64,
    pub k: Option<f64>,
    pub cp: Option<f64>,
    pub alpha: Option<f64>,
}
impl SimMaterial {
    fn of_lib(m: &Lib) -> SimMaterial {
        SimMaterial {
            id: m.id.to_string(),
            name: t(&format!("study.mat.{}", m.id), &[]),
            e: m.e,
            nu: m.nu,
            density: m.density,
            yield_: m.yield_,
            k: Some(m.k),
            cp: Some(m.cp),
            alpha: Some(m.alpha),
        }
    }
    /// The thermal view (what thermal.js reads).
    pub fn thermal(&self) -> crate::thermal::Material {
        crate::thermal::Material { density: self.density, k: self.k, cp: self.cp, alpha: self.alpha }
    }
}

fn num(v: Option<&Value>, lo: f64, hi: f64, what: &str) -> FR<f64> {
    match jv::as_num(v) {
        Some(x) if x.is_finite() && x >= lo && x <= hi => Ok(x),
        _ => Err(t(&format!("study.mat.range.{what}"), &[])),
    }
}
/// `readMaterial(m)`: a library id, or a custom material object, → the material or the error.
pub fn read_material(m: Option<&Value>) -> FR<SimMaterial> {
    if let Some(Value::String(id)) = m {
        return material_by_id(id).map(SimMaterial::of_lib).ok_or_else(|| t("study.mat.unknown", &[]));
    }
    let o = match m {
        Some(v) if v.is_object() => v,
        Some(v) if v.is_array() => &Value::Null,
        _ => return Err(t("study.mat.missing", &[])),
    };
    let g = |k: &str| if o.is_null() { None } else { o.get(k) };
    let name = match g("name") {
        Some(Value::String(s)) => js::slice16(s, 60),
        _ => t("study.mat.custom", &[]),
    };
    let mut out = SimMaterial {
        id: "custom".to_string(),
        name,
        e: num(g("E"), 1.0, 2e6, "e")?,
        nu: num(g("nu"), 0.0, 0.49, "nu")?,
        density: num(g("density"), 1.0, 30000.0, "density")?,
        yield_: num(g("yield"), 0.01, 1e5, "yield")?,
        k: None,
        cp: None,
        alpha: None,
    };
    if !jv::nullish(g("k")) {
        out.k = Some(num(g("k"), 1e-3, 5000.0, "k")?);
    }
    if !jv::nullish(g("cp")) {
        out.cp = Some(num(g("cp"), 1.0, 1e5, "cp")?);
    }
    if !jv::nullish(g("alpha")) {
        out.alpha = Some(num(g("alpha"), 0.0, 1e-3, "alpha")?);
    }
    if let Some(lib) = g("id").and_then(Value::as_str).and_then(material_by_id) {
        if lib.e == out.e && lib.nu == out.nu && lib.density == out.density && lib.yield_ == out.yield_ {
            let l = SimMaterial::of_lib(lib);
            out.id = l.id;
            out.name = l.name;
            out.k = out.k.or(l.k);
            out.cp = out.cp.or(l.cp);
            out.alpha = out.alpha.or(l.alpha);
        }
    }
    Ok(out)
}
