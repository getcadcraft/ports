//! io/mesh-up.js: the Up axis of the mesh files ModelCraft saves (0.16 MW.1142).
//!
//! The model is Z up. The Up axis choice (`auto`, `y`, `z`) says which way the files stand: `auto` is each format as
//! it always was ([`UP_TABLE`]); `y` / `z` make OBJ, STL, PLY, VRML, AMF and Collada follow it.

use cc_m3d::vec::P3;

/// `UP_CHOICES`.
pub const UP_CHOICES: [&str; 3] = ["auto", "y", "z"];
/// `UP_TABLE`: the axis the format's file stands on today (VRML is written Z up with one Transform that stands it on Y).
pub const UP_TABLE: [(&str, &str); 6] = [("obj", "y"), ("stl", "z"), ("ply", "z"), ("wrl", "y"), ("amf", "z"), ("dae", "z")];

/// `cleanUp(v)`: a choice that is none of the three is `auto`.
pub fn clean_up(v: &str) -> &'static str {
    UP_CHOICES.iter().copied().find(|c| *c == v).unwrap_or("auto")
}

/// `upFor(kind, choice)` → `y` or `z`: the axis a file of that kind stands on.
pub fn up_for(kind: &str, choice: &str) -> &'static str {
    let c = clean_up(choice);
    if c != "auto" {
        return c;
    }
    UP_TABLE.iter().find(|(k, _)| *k == kind).map_or("z", |(_, v)| v)
}

/// `follows(kind)`: the kinds whose files change with the choice.
pub fn follows(kind: &str) -> bool {
    UP_TABLE.iter().any(|(k, _)| *k == kind)
}

/// `toY(kind, choice)`: the model's Z up numbers must be turned to Y up for this file (STL, PLY, AMF, Collada with Y up).
pub fn to_y(kind: &str, choice: &str) -> bool {
    follows(kind) && UP_TABLE.iter().any(|(k, v)| *k == kind && *v == "z") && up_for(kind, choice) == "y"
}

/// `zy(p)` → (x, z, −y): the turn from Z up to Y up (a rotation, never a mirror), for points and normals.
pub fn zy(p: P3) -> P3 {
    [p[0], p[2], -p[1]]
}

/// A corner of `worldFaces`: position, normal, colour (0–255 sRGB or none) and UV.
pub use crate::meshimp::Corner;

/// `turnCorners(each)`: the corners of a face turned to Y up (what a `worldFaces` callback is wrapped in).
pub fn turn_corners(corners: &[Corner]) -> Vec<Corner> {
    corners.iter().map(|c| Corner { pos: zy(c.pos), nor: zy(c.nor), col: c.col, uv: c.uv }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table() {
        assert_eq!(up_for("obj", "auto"), "y");
        assert_eq!(up_for("stl", "q"), "z");
        assert_eq!(up_for("fbx", "auto"), "z");
        assert!(to_y("stl", "y"));
        assert!(!to_y("obj", "y"));
        assert!(!to_y("fbx", "y"));
    }
}
