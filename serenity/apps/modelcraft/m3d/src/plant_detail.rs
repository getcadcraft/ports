//! `detail.js` (0.17.0), the part that names things: the detailed plant kinds (`DETAIL_KINDS`), which kind an entourage item or a species of the plant list
//! is drawn as (`detailSlugFor`, `plantSlugFor`), a species' own leaf and flower colors (`plantLook`), and the two small helpers of `detail-swap.js` that
//! need nothing else (`colorsKey`, `fitMatrix`). The kinds and the species tables are data read from `plant_detail_data.json`, which is what the app's
//! file has (the table text as written there, parsed here the way the JS parses it).
//!
//! Not ported: the generators (`detailedPlant`, `lightPlant`: 2,700 lines of seeded geometry) and so `plantOf`, `detailParts` and `detailModel` of
//! `detail-swap.js`, which draw with them; they match a component's groups against the entourage items' parts, none of which exist in this crate.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

/// One kind of detailed plant: `[slug, cat, form, [w, d, h]]` of `KINDS`, and whether ModelCraft offers it as a starter item.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailKind {
    pub slug: String,
    pub cat: String,
    pub form: String,
    /// width, depth and height in millimeters
    pub size: [f64; 3],
    pub starter: bool,
}

/// A species' own look: its kind, leaf color and flower color ("-" = no flowers shown).
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub slug: String,
    pub leaf: String,
    pub flower: String,
}

struct Tables {
    kinds: Vec<DetailKind>,
    from_entourage: HashMap<String, String>,
    species: HashMap<String, Look>,
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let j: Value = serde_json::from_str(include_str!("plant_detail_data.json")).unwrap_or(Value::Null);
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let kinds = j["kinds"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|k| {
                let n = |i: usize| k[3][i].as_f64().unwrap_or(f64::NAN);
                DetailKind {
                    slug: s(&k[0]),
                    cat: s(&k[1]),
                    form: s(&k[2]),
                    size: [n(0), n(1), n(2)],
                    starter: k[4].as_bool() == Some(true),
                }
            })
            .collect();
        let from_entourage = j["fromEntourage"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), s(v))).collect();
        let color = |name: &str, k: &str| j[name].get(k).and_then(Value::as_str).map(str::to_string);
        let mut species = HashMap::new();
        let text = format!("{}{}", s(&j["table"]), s(&j["habitat"]));
        for e in text.split([';', '\n']) {
            // /^\s*([a-z ]+):([a-z-]*),([a-z]*),([a-z]*)\s*$/
            let e = e.trim();
            let Some((key, rest)) = e.split_once(':') else { continue };
            let parts: Vec<&str> = rest.split(',').collect();
            let [kind, leaf, flower] = parts.as_slice() else { continue };
            let ok = |x: &str, dash: bool| x.chars().all(|c| c.is_ascii_lowercase() || (dash && c == '-'));
            if key.is_empty()
                || !key.chars().all(|c| c.is_ascii_lowercase() || c == ' ')
                || !ok(kind, true)
                || !ok(leaf, false)
                || !ok(flower, false)
            {
                continue;
            }
            species.insert(
                key.to_string(),
                Look {
                    slug: (*kind).to_string(),
                    leaf: color("leaf", leaf).unwrap_or_default(),
                    flower: color("flower", flower).unwrap_or_else(|| "-".to_string()),
                },
            );
        }
        Tables { kinds, from_entourage, species }
    })
}

/// `DETAIL_KINDS`.
pub fn detail_kinds() -> &'static [DetailKind] {
    &tables().kinds
}

/// `names(botanical)`: "Prunus × carnea 'Italica'" → ["prunus carnea italica", "prunus carnea", "prunus"].
fn names(botanical: &str) -> Vec<String> {
    let low = botanical.to_lowercase().replace(['×', '\''], " ");
    let mut w: Vec<&str> = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in low.char_indices() {
        match (c.is_ascii_lowercase(), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                w.push(low.get(s..i).unwrap_or(""));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        w.push(low.get(s..).unwrap_or(""));
    }
    if w.first() == Some(&"x") {
        w.remove(0);
    }
    [4usize, 3, 2, 1].iter().map(|&n| w.iter().take(n).copied().collect::<Vec<_>>().join(" ")).filter(|x| !x.is_empty()).collect()
}

/// `plantLook({ botanical })`: the plant list's row for a species (by botanical name, then genus).
pub fn plant_look(botanical: &str) -> Option<Look> {
    names(botanical).iter().find_map(|n| tables().species.get(n).cloned())
}

/// `detailSlugFor(slug)`: the detailed kind an entourage item (or a kind itself) is drawn as.
pub fn detail_slug_for(slug: &str) -> Option<String> {
    let t = tables();
    t.from_entourage.get(slug).cloned().or_else(|| t.kinds.iter().any(|k| k.slug == slug).then(|| slug.to_string()))
}

/// What `plantSlugFor` is asked: a species of the plant list (`h` and `s` in meters; absent = 0).
#[derive(Clone, Debug, Default)]
pub struct PlantQuery<'a> {
    pub kind: Option<&'a str>,
    pub form: Option<&'a str>,
    pub foliage: Option<&'a str>,
    pub h: f64,
    pub s: f64,
    pub botanical: &'a str,
}

/// `plantSlugFor({ type, form, foliage, h, s, botanical })`: a species of the plant list → a detailed kind. The botanical name, when given, picks the
/// species' own shape; without it the type and form decide. None only for an unknown type.
pub fn plant_slug_for(q: &PlantQuery<'_>) -> Option<String> {
    if !q.botanical.is_empty()
        && let Some(own) = plant_look(q.botanical)
        && !own.slug.is_empty()
    {
        return Some(own.slug);
    }
    let (ty, form, h, s) = (q.kind, q.form, q.h, q.s);
    let evergreen = q.foliage == Some("evergreen");
    let slug = |x: &str| Some(x.to_string());
    if ty == Some("climber") || form == Some("vine") {
        return slug("climber-leaf");
    }
    if form == Some("turf") {
        return slug("turf-lawn");
    }
    if ty == Some("tree") {
        return match form {
            Some("palm") => slug("tree-palm"),
            Some("conifer") => slug(if h > 0.0 && s / h > 0.55 { "tree-pine" } else { "tree-spruce" }),
            Some("columnar") => slug("tree-columnar"),
            Some("weeping") => slug("tree-weeping"),
            Some("multistem") => slug("tree-multistem"),
            Some("spreading") => slug(if h > 0.0 && h <= 6.0 { "tree-multistem" } else { "tree-spreading" }),
            _ if h > 0.0 && h <= 6.0 => slug("tree-ornamental"),
            Some("upright") => slug("tree-upright"),
            _ => slug(if h > 0.0 && s / h > 0.9 { "tree-spreading" } else { "tree-round" }),
        };
    }
    if ty == Some("hedge") {
        return slug(if form == Some("conifer") { "shrub-hedge-conifer" } else { "shrub-hedge" });
    }
    if form == Some("palm") {
        return slug("shrub-fan-palm");
    }
    if form == Some("fern") {
        return slug("shrub-fern");
    }
    if ty == Some("groundcover") {
        return slug(match form {
            Some("succulent") => "cover-sedum",
            Some("clumping") => "cover-tuft",
            Some("spreading") => "shrub-spreading",
            Some("mounded") => "cover-rosette",
            _ => "cover-mat",
        });
    }
    if form == Some("mat") {
        return slug("cover-mat");
    }
    if form == Some("succulent") {
        return slug(if ty == Some("shrub") { "shrub-aloe" } else { "shrub-agave" });
    }
    if ty == Some("grass") {
        return slug(if form == Some("upright") { "shrub-grass-upright" } else { "shrub-grass-fountain" });
    }
    if ty == Some("perennial") {
        return slug(match form {
            Some("upright") => "per-spike",
            Some("clumping") => "per-lily",
            _ => "per-mound",
        });
    }
    match form {
        Some("clumping") => return slug("shrub-grass-fountain"),
        Some("conifer") => return slug(if h > 0.0 && s > h { "shrub-juniper" } else { "shrub-conifer-cone" }),
        Some("spreading") => return slug("shrub-spreading"),
        Some("multistem" | "upright") => return slug("shrub-upright"),
        Some("rounded") => {
            return slug(if evergreen { if h > 1.5 { "shrub-mounded" } else { "shrub-boxwood" } } else { "shrub-hydrangea" });
        }
        _ => {}
    }
    if ty == Some("shrub") { slug("shrub-mounded") } else { None }
}

/// What `plantOf` found for a component (the parts `colorsKey` and `fitMatrix` read): its leaf and flower colors by role, whether its leaves are gone
/// (winter), the species' look and the scale that takes the detailed plant to the component's size.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub bare: bool,
    pub bark: Option<String>,
    pub leaves: Option<String>,
    pub flowers: Option<String>,
    pub look: Option<Look>,
    pub fit: [f64; 3],
}

/// `colorsKey(found)`: what makes one plant's mesh differ from another's of the same kind.
pub fn colors_key(f: &Found) -> String {
    let e = |o: &Option<String>| o.clone().unwrap_or_default();
    let (leaf, flower) = f.look.as_ref().map_or((String::new(), String::new()), |l| (l.leaf.clone(), l.flower.clone()));
    [if f.bare { "bare".to_string() } else { String::new() }, e(&f.bark), e(&f.leaves), e(&f.flowers), leaf, flower].join(",")
}

/// `fitMatrix(found)`: the scale of the detailed plant to its component, as a column-major 4×4.
pub fn fit_matrix(f: &Found) -> [f64; 16] {
    let [x, y, z] = f.fit;
    [x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, 1.0]
}
