//! landscape/plants-seed.json (0.17.0): CadCraft's own seed list of plant species (421 rows: typical trees, shrubs, hedges, grasses,
//! lawns, perennials, groundcovers and climbers, CC0 1.0), the list the Landscape workspace starts from and the one a host hands to
//! [`crate::site3d::site_input_with`] as the species index. The file is embedded as it ships.

use serde_json::Value;
use std::sync::OnceLock;

const SEED: &str = include_str!("../data/plants-seed.json");

fn file() -> &'static Value {
    static FILE: OnceLock<Value> = OnceLock::new();
    FILE.get_or_init(|| serde_json::from_str(SEED).unwrap_or(Value::Null))
}

/// The seed list's species rows (`seed.species`).
pub fn plants_seed() -> &'static [Value] {
    file().get("species").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// The index of the seed species by key with `palette` rows laid over it (`speciesIndex(seed, palette)`).
pub fn seed_index(palette: &[Value]) -> crate::landscape_planting::Index {
    crate::landscape_planting::species_index(plants_seed(), palette)
}
