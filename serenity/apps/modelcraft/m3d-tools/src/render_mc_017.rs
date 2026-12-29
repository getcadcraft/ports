//! render-mc.js of 0.17.0: what a body needs for a material with an inside (`hasInside`, `bodyClosed`).

use cc_m3d::Def;
use cc_m3d::solids::solid_problems;

/// `hasInside(look)`: does this look's material need a closed body (light passes through it, fog) or take its thickness (glow)? `inside_of(id)` is
/// whether the material `id` has an `inside` (`material(id).inside`: a node material's tint, fog or glow, shading/inside.js).
pub fn has_inside(look: &str, inside_of: &dyn Fn(&str) -> bool) -> bool {
    look.strip_prefix("mat:").is_some_and(inside_of)
}

/// `bodyClosed(def)`: a body with no hole: an open one renders its material as without an inside (Entity info says so). A mesh definition is closed when
/// its mesh is (its modifiers, which `def.rendered` would apply first, are not evaluated here).
pub fn body_closed(def: &Def) -> bool {
    if let Some(m) = &def.mesh {
        return m.info().closed;
    }
    let p = solid_problems(def);
    p.holes.is_empty() && p.extra.is_empty()
}
