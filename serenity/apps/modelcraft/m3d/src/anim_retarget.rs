//! anim/retarget.js — move an animation from one rig to another (MW.596): the names side. `bone_key` makes a bone's
//! name plain (case, `_ . - :` and spaces, camel case, a rig prefix, the side, common synonyms), `match_bones` pairs two
//! rigs' bones by it, `rigs_in_action` and `track_map` read an action's bone tracks. The sums that turn keys into
//! keys (`retargetProps`, `retargetAction`) stand on `render/anim.js` (`valueAt`, `putKeys`, `addClip`), which is not in
//! this tree, so they are not ported.
//!
//! Spec gap: the JS looks names up in plain objects, so a bone word that is an `Object.prototype` property
//! (`constructor`) would pick up a function there; such names are treated as ordinary words here.

use serde_json::{Map, Value};

use crate::anim_rig::Rig;

pub use crate::anim_physics::qmul as qm;

/// `qc(a)`: the conjugate quaternion.
pub fn qc(a: [f64; 4]) -> [f64; 4] {
    [-a[0], -a[1], -a[2], a[3]]
}

fn side_of(t: &str) -> Option<&'static str> {
    match t {
        "l" | "left" | "lft" => Some("l"),
        "r" | "right" | "rgt" => Some("r"),
        _ => None,
    }
}

fn syn(k: &str) -> Option<&'static str> {
    Some(match k {
        "pelvis" | "hip" | "hips" => "hips",
        "root" => "root",
        "spine" => "spine",
        "spine1" | "spine01" | "chest" => "spine1",
        "spine2" | "spine02" | "upperchest" | "upchest" => "spine2",
        "arm" | "uparm" | "upperarm" => "upperarm",
        "forearm" | "lowerarm" | "loarm" => "forearm",
        "hand" | "wrist" => "hand",
        "clavicle" | "collar" | "shoulder" => "shoulder",
        "thigh" | "upleg" | "upperleg" => "thigh",
        "calf" | "shin" | "lowerleg" | "loleg" => "calf",
        "foot" | "ankle" => "foot",
        "toe" | "toes" | "toebase" | "ball" => "toe",
        "head" => "head",
        "neck" => "neck",
        _ => return None,
    })
}

/// `PREFIX.test(token)`: /^(?:mixamorig|bip\d*|bone|def|deform|org|j|jnt|joint)(?=[^a-z]|$)/
fn has_prefix(t: &str) -> bool {
    let b = t.as_bytes();
    let ok_after = |i: usize| b.get(i).map_or(true, |c| !c.is_ascii_lowercase());
    for w in ["mixamorig", "bone", "def", "deform", "org", "j", "jnt", "joint"] {
        if t.starts_with(w) && ok_after(w.len()) {
            return true;
        }
    }
    if t.starts_with("bip") {
        let digits = b[3..].iter().take_while(|c| c.is_ascii_digit()).count();
        // `\d*` gives back digits until the next character is not a letter: any digit run does
        return digits > 0 || ok_after(3);
    }
    false
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

/// `s.replace(/^([a-z]+)0+(\d)/, '$1$2')` on one token.
fn drop_zeros(x: &str) -> String {
    let b = x.as_bytes();
    let letters = b.iter().take_while(|c| c.is_ascii_lowercase()).count();
    if letters == 0 {
        return x.to_string();
    }
    let digits = b[letters..].iter().take_while(|c| c.is_ascii_digit()).count();
    let zeros = b[letters..].iter().take_while(|c| **c == b'0').count();
    if zeros == 0 || digits < 2 {
        return x.to_string();
    }
    let removed = zeros.min(digits - 1);
    format!("{}{}", &x[..letters], &x[letters + removed..])
}

/// Plain form of a bone name → (key, side); side is "l", "r" or "".
pub fn bone_key(name: &str) -> (String, String) {
    // camel case: a lower-case letter followed by a capital gets a space
    let mut spaced = String::with_capacity(name.len() + 4);
    let mut prev_lower = false;
    for ch in name.chars() {
        if prev_lower && ch.is_ascii_uppercase() {
            spaced.push(' ');
        }
        prev_lower = ch.is_ascii_lowercase();
        spaced.push(ch);
    }
    let lower = spaced.to_lowercase();
    let mut plain = String::with_capacity(lower.len());
    let mut in_run = false;
    for ch in lower.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            plain.push(ch);
            in_run = false;
        } else if !in_run {
            plain.push(' ');
            in_run = true;
        }
    }
    let plain = plain.trim();
    let mut toks: Vec<String> = if plain.is_empty() { Vec::new() } else { plain.split(' ').map(String::from).collect() };
    while toks.len() > 1 && has_prefix(&toks[0]) && toks[0].chars().count() <= 9 {
        toks.remove(0);
    }
    let side_at = |toks: &mut Vec<String>, i: usize, side: &mut &'static str| -> bool {
        if let Some(s) = toks.get(i).and_then(|t| side_of(t)) {
            if toks.len() > 1 {
                *side = s;
                toks.remove(i);
                return true;
            }
        }
        false
    };
    let mut found: &'static str = "";
    if !side_at(&mut toks, 0, &mut found) {
        let last = toks.len().wrapping_sub(1);
        if !side_at(&mut toks, last, &mut found) {
            // `.L.001`: a side before a trailing number
            if let Some(i) = toks.iter().position(|x| side_of(x).is_some()) {
                if i > 0 && toks[i + 1..].iter().all(|x| all_digits(x)) {
                    side_at(&mut toks, i, &mut found);
                }
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    for x in &toks {
        if all_digits(x) && !out.is_empty() {
            if let Some(l) = out.last_mut() {
                l.push_str(&crate::js::num_str(crate::js::str_num(x)));
            }
        } else {
            out.push(drop_zeros(x));
        }
    }
    let key = out.concat();
    let key = syn(&key).map(String::from).unwrap_or(key);
    (key, found.to_string())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matched {
    /// (source bone id, target bone id)
    pub pairs: Vec<(String, String)>,
    pub unmatched_src: Vec<String>,
    pub unmatched_dst: Vec<String>,
}

/// Pair bones by plain name and side; each bone is used once.
pub fn match_bones(src_rig: Option<&Rig>, dst_rig: Option<&Rig>) -> Matched {
    let keyed = |r: Option<&Rig>| -> Vec<(String, String, String)> {
        r.map(|r| {
            r.bones
                .iter()
                .map(|b| {
                    let (k, s) = bone_key(if b.name.is_empty() { &b.id } else { &b.name });
                    (b.id.clone(), k, s)
                })
                .collect()
        })
        .unwrap_or_default()
    };
    let src = keyed(src_rig);
    let dst = keyed(dst_rig);
    let mut pairs = Vec::new();
    let mut used_ids: Vec<String> = Vec::new();
    let try_take = |s: &(String, String, String),
                    f: &dyn Fn(&(String, String, String)) -> bool,
                    used_ids: &mut Vec<String>,
                    pairs: &mut Vec<(String, String)>|
     -> bool {
        if let Some(d) = dst.iter().find(|x| !used_ids.contains(&x.0) && f(x)) {
            used_ids.push(d.0.clone());
            pairs.push((s.0.clone(), d.0.clone()));
            return true;
        }
        false
    };
    let mut left = Vec::new();
    for s in &src {
        if !try_take(s, &|d| d.1 == s.1 && d.2 == s.2, &mut used_ids, &mut pairs) {
            left.push(s);
        }
    }
    let mut still = Vec::new();
    for s in left {
        if !try_take(s, &|d| d.1 == s.1 && d.2.is_empty() && s.2.is_empty(), &mut used_ids, &mut pairs) {
            still.push(s);
        }
    }
    Matched {
        pairs,
        unmatched_src: still.iter().map(|s| s.0.clone()).collect(),
        unmatched_dst: dst.iter().filter(|d| !used_ids.contains(&d.0)).map(|d| d.0.clone()).collect(),
    }
}

/// `rigsInAction(anim, actionId)`: the ids of the rigs that have bone tracks in the action.
pub fn rigs_in_action(anim: &Value, action_id: &Value) -> Vec<String> {
    let empty = Vec::new();
    let actions = anim.get("actions").and_then(|a| a.as_array()).unwrap_or(&empty);
    let Some(act) = actions.iter().find(|x| x.get("id") == Some(action_id)) else { return Vec::new() };
    let rigs = anim.get("rigs").and_then(|a| a.as_array()).unwrap_or(&empty);
    let mut ids: Vec<String> = Vec::new();
    for p in act.get("props").and_then(|a| a.as_array()).unwrap_or(&empty) {
        let Some(t) = p.get("target").and_then(|t| t.as_str()) else { continue };
        let Some(rest) = t.strip_prefix("bone:") else { continue };
        let Some(slash) = rest.find('/') else { continue };
        let id = &rest[..slash];
        if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
            continue;
        }
        if rigs.iter().any(|r| r.get("id").and_then(|i| i.as_str()) == Some(id)) && !ids.iter().any(|x| x == id) {
            ids.push(id.to_string());
        }
    }
    ids
}

/// `trackMap(props, rigId)`: bone id → {prop → track} for the rig's tracks that have keys.
pub fn track_map(props: &[Value], rig_id: &str) -> Vec<(String, Map<String, Value>)> {
    let pre = format!("bone:{rig_id}/");
    let mut m: Vec<(String, Map<String, Value>)> = Vec::new();
    for p in props {
        let Some(t) = p.get("target").and_then(|t| t.as_str()) else { continue };
        let has_keys = match p.get("keys") {
            Some(Value::Array(a)) => !a.is_empty(),
            Some(Value::String(s)) => !s.is_empty(),
            _ => false,
        };
        if !t.starts_with(&pre) || !has_keys {
            continue;
        }
        let b = &t[pre.len()..];
        let prop = p.get("prop").and_then(|x| x.as_str()).unwrap_or("undefined").to_string();
        let idx = match m.iter().position(|(k, _)| k == b) {
            Some(i) => i,
            None => {
                m.push((b.to_string(), Map::new()));
                m.len() - 1
            }
        };
        m[idx].1.insert(prop, p.clone());
    }
    m
}
