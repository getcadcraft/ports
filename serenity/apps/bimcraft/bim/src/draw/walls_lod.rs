//! walls/lod.js — the level of development (LOD) tag, host-free: `isLod`, `parseLod`, `lodLabel`, `lodBand`, `lodOf`, `lodChange`.

/// `[100, 200, 300, 350, 400, 500]`
pub const LOD_SCALE: [f64; 6] = [100.0, 200.0, 300.0, 350.0, 400.0, 500.0];
/// the plain property mirror of the tag
pub const LOD_PROPERTY: &str = "LOD";

/// `isLod(v)`: a number of the scale
pub fn is_lod(v: f64) -> bool {
    LOD_SCALE.contains(&v)
}
/// `parseLod(v)` for text: `'300'`, `'LOD 300'`, `'lod300'` → 300; anything else → None
pub fn parse_lod(v: &str) -> Option<f64> {
    let t = v.trim_matches(cc_cad::js::is_ws);
    let rest = match t.get(..3) {
        Some(p) if p.eq_ignore_ascii_case("lod") => t[3..].trim_start_matches(cc_cad::js::is_ws),
        _ => t,
    };
    if rest.len() == 3 && rest.bytes().all(|b| b.is_ascii_digit()) {
        let n = rest.parse::<f64>().ok()?;
        return is_lod(n).then_some(n);
    }
    None
}
/// `lodLabel(n)`: `'LOD 300'` (`''` when not set)
pub fn lod_label(n: Option<f64>) -> String {
    match n {
        Some(n) if is_lod(n) => format!("LOD {}", crate::js::num_str(n)),
        _ => String::new(),
    }
}
/// `lodBand(n)`: `'generic'` (100, 200) | `'specific'` (300 and up) | `''`
pub fn lod_band(n: Option<f64>) -> &'static str {
    match n {
        Some(n) if is_lod(n) => {
            if n < 300.0 {
                "generic"
            } else {
                "specific"
            }
        }
        _ => "",
    }
}
/// `lodOf(element, type)`: the element's own tag, else its type's, else None
pub fn lod_of(element: Option<f64>, ty: Option<f64>) -> Option<f64> {
    element.filter(|v| is_lod(*v)).or_else(|| ty.filter(|v| is_lod(*v)))
}
/// `lodChange(from, to)`: `'none' | 'same' | 'up' | 'down' | 'set' | 'cleared'`
pub fn lod_change(from: Option<f64>, to: Option<f64>) -> &'static str {
    let a = from.filter(|v| is_lod(*v));
    let b = to.filter(|v| is_lod(*v));
    match (a, b) {
        (None, None) => "none",
        (None, Some(_)) => "set",
        (Some(_), None) => "cleared",
        (Some(a), Some(b)) => {
            if a == b {
                "same"
            } else if b > a {
                "up"
            } else {
                "down"
            }
        }
    }
}
