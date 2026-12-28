//! mtext-draw.js (0.17.0): the parts of the canvas drawing of formatted text that are pure: a run's colour and the underline's drop.
//! `fillPlainLine` / `fillRichLine` draw on a 2D canvas (not ported: they need `ctx`).

use crate::mtext::{MColor, MStyle};

/// A formatted text's underline (\L) as AutoCAD draws it: 0.3 of the text height under the baseline.
pub const UNDERLINE_DROP: f64 = 0.3;
/// The underline's thickness on paper, in the plot's units.
pub const UNDERLINE_HAIR: f64 = 0.05;
/// Canvas kerning is turned off (AutoCAD moves no pair together).
pub const NO_KERNING: &str = "none";

/// `runColor(st, base, ink)`: a run's colour: its own when it sets one, else the object's. Colour 7 (`\C7`) is the ink, not the
/// object's colour; `ink` is what 7 is drawn as.
pub fn run_color(st: Option<&MStyle>, base: &str, ink: &str) -> String {
    match st.and_then(|s| s.color.as_ref()) {
        None => base.to_string(),
        Some(MColor::Rgb(r)) if !r.is_empty() => r.clone(),
        Some(MColor::Rgb(_)) => base.to_string(),
        Some(MColor::Aci(0)) => ink.to_string(),
        Some(MColor::Aci(n)) => {
            let h = cc_cad::color::aci_hex(*n as f64);
            if h == "ink" { if *n == 7 { ink.to_string() } else { base.to_string() } } else { h }
        }
    }
}
