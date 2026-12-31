//! `clash-results.js` (0.13 ORS5.3): clash groups and saved results. No DOM, no model code.
//!
//! A HIT is one clash between two elements, named by their GlobalIds so it can be found again after the model is
//! rebuilt; a RESULT is `{ v: 1, runAt, rules, tol, hits, resolved, groups }`; a GROUP is `{ id, name, status, how, ids }`.
//! All three are JSON values (they are saved as JSON text); the run's `idMap` travels beside the result.
//!
//! [`pair_id`], [`to_hits`], [`compare_runs`], [`carry_groups`], [`group_by`], [`hand_group`], [`rename_group`],
//! [`remove_group`], [`ungroup_hit`], [`set_group_status`], [`set_approved`], [`counts_of`], [`group_rows`],
//! [`found_line`], [`group_topics`], [`clean_hit`], [`clean_result`], [`pack_result`], [`unpack_result`].

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value as J, json};

use crate::clash_record::{Words, clean_record, run_line, utf16_cmp_str};
use crate::js::{hypot3, round, slice16};
use crate::jsv::{fin, get, jnum, jstr, sval, truthy};

pub const LIMIT_HITS: usize = 5000;
pub const LIMIT_GROUPS: usize = 2000;
pub const LIMIT_TEXT: usize = 300;
pub const LIMIT_NOTE: usize = 1000;
pub const LIMIT_PACK: usize = 900_000;
pub const STATUSES: [&str; 4] = ["open", "review", "approved", "resolved"];
pub const HOWS: [&str; 4] = ["element", "level", "near", "hand"];

fn str_of(v: Option<&J>, n: usize) -> String {
    match v {
        Some(J::String(s)) => slice16(s, n),
        _ => String::new(),
    }
}
fn num_of(v: Option<&J>) -> f64 {
    fin(v, 0.0)
}
fn s(v: Option<&J>) -> String {
    sval(v)
}
fn list(v: Option<&J>) -> Vec<&J> {
    match v {
        Some(J::Array(a)) => a.iter().collect(),
        _ => Vec::new(),
    }
}
fn strs(v: Option<&J>) -> Vec<String> {
    list(v).into_iter().filter_map(|x| x.as_str().map(str::to_string)).collect()
}
fn dist(p: &[f64], q: &[f64]) -> f64 {
    let g = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(f64::NAN);
    hypot3(g(p, 0) - g(q, 0), g(p, 1) - g(q, 1), g(p, 2) - g(q, 2))
}
fn pt_of(h: &J) -> Vec<f64> {
    list(get(h, "pt")).into_iter().map(|v| crate::jsv::num(Some(v))).collect()
}
fn obj(m: &mut J) -> &mut Map<String, J> {
    if !m.is_object() {
        *m = J::Object(Map::new());
    }
    match m {
        J::Object(o) => o,
        _ => unreachable_map(),
    }
}
#[allow(clippy::panic)]
fn unreachable_map() -> &'static mut Map<String, J> {
    // `obj` has just made `m` an object
    Box::leak(Box::new(Map::new()))
}
fn uniq_s(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|x| seen.insert(x.clone())).collect()
}

/// `pairId(ga, gb)`: the id of a pair (sorted, joined with `|`).
pub fn pair_id(ga: &str, gb: &str) -> String {
    if utf16_cmp_str(ga, gb).is_lt() { format!("{ga}|{gb}") } else { format!("{gb}|{ga}") }
}

/// What the viewer knows about an element: `info(key)`.
#[derive(Debug, Clone, Default)]
pub struct ElInfo {
    pub guid: Option<String>,
    pub name: String,
    pub cls: String,
    pub level: String,
}
/// A raw clash row `{ a, b, point, depth, kind?, touch? }` (viewer keys).
#[derive(Debug, Clone, Default)]
pub struct RawClash {
    pub a: i64,
    pub b: i64,
    pub point: [f64; 3],
    pub depth: f64,
    pub kind: Option<String>,
    pub touch: bool,
}

/// `toHits(raw, info, pt)`: raw clashes (viewer keys) → hits keyed by GlobalId (one per pair; the first wins).
pub fn to_hits(raw: &[RawClash], info: &dyn Fn(i64) -> Option<ElInfo>, pt: &dyn Fn([f64; 3]) -> Vec<f64>) -> Vec<J> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for c in raw {
        let a = info(c.a).unwrap_or_default();
        let b = info(c.b).unwrap_or_default();
        let ga = a.guid.clone().filter(|g| !g.is_empty()).unwrap_or_else(|| format!("k{}", c.a));
        let gb = b.guid.clone().filter(|g| !g.is_empty()).unwrap_or_else(|| format!("k{}", c.b));
        let id = pair_id(&ga, &gb);
        if !seen.insert(id.clone()) {
            continue;
        }
        let swap = utf16_cmp_str(&ga, &gb).is_gt();
        let (xa, xb) = if swap { (&b, &a) } else { (&a, &b) };
        let level = if a.level.is_empty() { &b.level } else { &a.level };
        let kind = if c.kind.as_deref() == Some("soft") {
            "soft"
        } else if c.kind.as_deref() == Some("touch") || c.touch {
            "touch"
        } else {
            "hard"
        };
        out.push(json!({
            "id": id, "ga": if swap { &gb } else { &ga }, "gb": if swap { &ga } else { &gb },
            "na": slice16(&xa.name, LIMIT_TEXT), "nb": slice16(&xb.name, LIMIT_TEXT), "ca": slice16(&xa.cls, 60), "cb": slice16(&xb.cls, 60),
            "level": slice16(level, 120), "pt": pt(c.point).iter().map(|v| jnum(num_of(Some(&jnum(*v))))).collect::<Vec<_>>(),
            "depth": jnum(num_of(Some(&jnum(c.depth)))), "kind": kind, "state": "new",
        }));
    }
    out
}

fn sorted_classes(h: &J) -> String {
    let mut v = [get(h, "ca").cloned(), get(h, "cb").cloned()];
    // Array.sort: undefined last, the rest by UTF-16 order; join turns undefined into ''
    v.sort_by(|x, y| match (x, y) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, _) => std::cmp::Ordering::Greater,
        (_, None) => std::cmp::Ordering::Less,
        (Some(x), Some(y)) => utf16_cmp_str(&s(Some(x)), &s(Some(y))),
    });
    v.iter().map(|x| s(x.as_ref())).collect::<Vec<_>>().join("|")
}

/// The result of comparing runs: the result JSON and the `idMap` (old hit id → new hit id) for the groups.
#[derive(Debug, Clone)]
pub struct Compared {
    pub result: J,
    pub id_map: HashMap<String, String>,
}

/// `compareRuns(prev, hits, { posTol, at, rules, tol })`: a new run against the last saved result. A hit is matched by
/// the pair of ids, else with the nearest hit of the same kind and class pair within `pos_tol` metres. Matched: 'active',
/// with approval, note and first-seen date carried over. Not matched: 'new'. A saved hit with no match: 'resolved'.
pub fn compare_runs(prev: Option<&J>, hits: &[J], pos_tol: f64, at: Option<&str>, rules: &str, tol: f64) -> Compared {
    let at = at.filter(|a| !a.is_empty());
    let old: Vec<&J> = list(prev.and_then(|p| get(p, "hits"))).into_iter().filter(|h| truthy(get(h, "id"))).collect();
    let mut by_id: HashMap<String, &J> = HashMap::new();
    for o in &old {
        by_id.insert(s(get(o, "id")), o);
    }
    let mut used: HashSet<String> = HashSet::new();
    let mut matched: HashMap<String, &J> = HashMap::new();
    for h in hits {
        let hid = s(get(h, "id"));
        if let Some(o) = by_id.get(&hid) {
            matched.insert(hid, o);
            used.insert(s(get(o, "id")));
        }
    }
    let mut cand: Vec<(f64, &J, &J)> = Vec::new();
    for h in hits {
        if matched.contains_key(&s(get(h, "id"))) {
            continue;
        }
        for o in &old {
            if used.contains(&s(get(o, "id"))) || get(o, "kind") != get(h, "kind") || sorted_classes(o) != sorted_classes(h) {
                continue;
            }
            let d = dist(&pt_of(o), &pt_of(h));
            if d <= pos_tol + 1e-12 {
                cand.push((d, h, o));
            }
        }
    }
    cand.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut id_map: HashMap<String, String> = HashMap::new();
    for (_, h, o) in &cand {
        let (hid, oid) = (s(get(h, "id")), s(get(o, "id")));
        if matched.contains_key(&hid) || used.contains(&oid) {
            continue;
        }
        matched.insert(hid, o);
        used.insert(oid);
    }
    let next: Vec<J> = hits
        .iter()
        .map(|h| {
            let mut k = h.as_object().cloned().unwrap_or_default();
            let Some(o) = matched.get(&s(get(h, "id"))) else {
                k.insert("state".into(), jstr("new"));
                if let Some(a) = at {
                    k.insert("since".into(), jstr(a));
                }
                return J::Object(k);
            };
            id_map.insert(s(get(o, "id")), s(get(h, "id")));
            k.insert("state".into(), jstr("active"));
            if truthy(get(o, "since")) {
                k.insert("since".into(), get(o, "since").cloned().unwrap_or(J::Null));
            }
            let touch_to_overlap = get(o, "kind") == Some(&jstr("touch")) && get(h, "kind") != Some(&jstr("touch"));
            if truthy(get(o, "approved")) && !touch_to_overlap {
                k.insert("approved".into(), J::Bool(true));
                for f in ["by", "note", "at"] {
                    if truthy(get(o, f)) {
                        k.insert(f.into(), get(o, f).cloned().unwrap_or(J::Null));
                    }
                }
            } else if truthy(get(o, "note")) {
                k.insert("note".into(), get(o, "note").cloned().unwrap_or(J::Null));
            }
            if get(o, "id") != get(h, "id") {
                k.insert("was".into(), get(o, "id").cloned().unwrap_or(J::Null));
            }
            J::Object(k)
        })
        .collect();
    let resolved: Vec<J> = old
        .iter()
        .filter(|o| !used.contains(&s(get(o, "id"))))
        .map(|o| {
            let mut k = o.as_object().cloned().unwrap_or_default();
            k.insert("state".into(), jstr("resolved"));
            if let Some(a) = at {
                k.insert("resolvedAt".into(), jstr(a));
            }
            J::Object(k)
        })
        .collect();
    let result = json!({"v": 1, "runAt": at.map_or(J::Null, jstr), "rules": slice16(rules, 120), "tol": jnum(num_of(Some(&jnum(tol)))), "hits": next, "resolved": resolved, "groups": []});
    Compared { result, id_map }
}

fn gid(groups: &[J], base: &str) -> String {
    let mut i = groups.len() + 1;
    loop {
        let id = format!("{base}{i}");
        i += 1;
        if !groups.iter().any(|g| get(g, "id").is_some_and(|x| x == &jstr(&id))) {
            return id;
        }
    }
}

fn groups_of(r: &J) -> Vec<J> {
    list(get(r, "groups")).into_iter().cloned().collect()
}
fn with_groups(r: &J, groups: Vec<J>) -> J {
    let mut r = r.clone();
    obj(&mut r).insert("groups".into(), J::Array(groups));
    r
}
fn hits_of(r: &J) -> Vec<J> {
    list(get(r, "hits")).into_iter().cloned().collect()
}

/// `carryGroups(prev, result)`: the groups of the last result moved onto this one (a group with no live hit left is resolved).
pub fn carry_groups(prev: Option<&J>, result: &J, id_map: &HashMap<String, String>) -> J {
    let live: HashSet<String> = list(get(result, "hits")).iter().map(|h| s(get(h, "id"))).collect();
    let groups: Vec<J> = list(prev.and_then(|p| get(p, "groups")))
        .into_iter()
        .map(|g| {
            let ids = uniq_s(
                list(get(g, "ids"))
                    .iter()
                    .filter_map(|i| {
                        let i = s(Some(i));
                        id_map.get(&i).cloned().or_else(|| if live.contains(&i) { Some(i) } else { None })
                    })
                    .filter(|i| !i.is_empty() && live.contains(i)),
            );
            let mut status = get(g, "status").cloned().unwrap_or(J::Null);
            if ids.is_empty() && status != jstr("approved") {
                status = jstr("resolved");
            } else if !ids.is_empty() && get(g, "status") == Some(&jstr("resolved")) {
                status = jstr("open");
            }
            let mut k = g.as_object().cloned().unwrap_or_default();
            k.insert("ids".into(), json!(ids));
            k.insert("status".into(), status);
            J::Object(k)
        })
        .collect();
    with_groups(result, groups)
}

/// `inHand(result)`: the hit ids in groups made by hand.
pub fn in_hand(r: &J) -> HashSet<String> {
    list(get(r, "groups")).into_iter().filter(|g| get(g, "how") == Some(&jstr("hand"))).flat_map(|g| strs_all(get(g, "ids"))).collect()
}
fn strs_all(v: Option<&J>) -> Vec<String> {
    list(v).into_iter().map(|x| s(Some(x))).collect()
}

/// `groupBy(result, how, { distance, nameOf })`: new groups from the hits not in a hand group; earlier automatic groups
/// are made again (one of the same kind with the same hits keeps its name and status). Err('clash.group.how') for an
/// unknown `how`.
pub fn group_by(result: &J, how: &str, distance: f64, name_of: Option<&dyn Fn(&str) -> Option<String>>) -> Result<J, &'static str> {
    if !["element", "level", "near"].contains(&how) {
        return Err("clash.group.how");
    }
    let all_groups = groups_of(result);
    let keep: Vec<J> = all_groups.iter().filter(|g| get(g, "how") == Some(&jstr("hand"))).cloned().collect();
    let before: Vec<&J> = all_groups.iter().filter(|g| get(g, "how") == Some(&jstr(how))).collect();
    let taken: HashSet<String> = keep.iter().flat_map(|g| strs_all(get(g, "ids"))).collect();
    let hits: Vec<J> = hits_of(result).into_iter().filter(|h| !taken.contains(&s(get(h, "id")))).collect();
    let mut made: Vec<J> = Vec::new();
    let mut add = |name: String, ids: Vec<String>, made: &mut Vec<J>| {
        if ids.len() < 2 {
            return;
        }
        let same = before.iter().find(|g| {
            let gi = strs_all(get(g, "ids"));
            gi.len() == ids.len() && ids.iter().all(|i| gi.contains(i))
        });
        let mut pool: Vec<J> = keep.clone();
        pool.extend(made.iter().cloned());
        pool.extend(all_groups.iter().cloned());
        let id = match same.and_then(|g| get(g, "id")).filter(|i| truthy(Some(i))) {
            Some(i) => i.clone(),
            None => jstr(&gid(&pool, "g")),
        };
        let gname = match same {
            Some(g) => get(g, "name").cloned().unwrap_or(J::Null),
            None => jstr(&slice16(&name, 160)),
        };
        let status = match same {
            Some(g) => get(g, "status").cloned().unwrap_or(J::Null),
            None => jstr("open"),
        };
        made.push(json!({"id": id, "name": gname, "status": status, "how": how, "ids": ids}));
    };
    if how == "element" {
        let mut count: Vec<(String, usize)> = Vec::new();
        let mut name_of_g: HashMap<String, String> = HashMap::new();
        for h in &hits {
            for (g, n) in [(s(get(h, "ga")), s(get(h, "na"))), (s(get(h, "gb")), s(get(h, "nb")))] {
                match count.iter_mut().find(|e| e.0 == g) {
                    Some(e) => e.1 += 1,
                    None => count.push((g.clone(), 1)),
                }
                if !n.is_empty() && !name_of_g.contains_key(&g) {
                    name_of_g.insert(g, n);
                }
            }
        }
        let mut left: HashSet<String> = hits.iter().map(|h| s(get(h, "id"))).collect();
        let mut by_el: Vec<(String, Vec<String>)> = Vec::new();
        count.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| utf16_cmp_str(&x.0, &y.0)));
        for (g, _) in &count {
            let mine: Vec<String> = hits
                .iter()
                .filter(|h| left.contains(&s(get(h, "id"))) && (&s(get(h, "ga")) == g || &s(get(h, "gb")) == g))
                .map(|h| s(get(h, "id")))
                .collect();
            if mine.len() < 2 {
                continue;
            }
            for i in &mine {
                left.remove(i);
            }
            by_el.push((g.clone(), mine));
        }
        for (g, ids) in by_el {
            let base =
                name_of.and_then(|f| f(&g)).filter(|n| !n.is_empty()).or_else(|| name_of_g.get(&g).cloned()).unwrap_or_else(|| g.clone());
            let n = ids.len();
            add(format!("{base} ({n})"), ids, &mut made);
        }
    } else if how == "level" {
        let mut by_l: Vec<(String, Vec<String>)> = Vec::new();
        for h in &hits {
            let k = get(h, "level").filter(|l| truthy(Some(l))).map(|l| s(Some(l))).unwrap_or_default();
            match by_l.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1.push(s(get(h, "id"))),
                None => by_l.push((k, vec![s(get(h, "id"))])),
            }
        }
        for (k, ids) in by_l {
            let n = ids.len();
            add(format!("{} ({n})", if k.is_empty() { "No level".to_string() } else { k }), ids, &mut made);
        }
    } else {
        let mut parent: Vec<usize> = (0..hits.len()).collect();
        fn find(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let cell = crate::js::max(distance, 1e-6);
        let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        let pts: Vec<Vec<f64>> = hits.iter().map(pt_of).collect();
        #[allow(clippy::cast_possible_truncation)]
        let key = |p: &[f64]| -> (i64, i64, i64) {
            let g = |i: usize| (p.get(i).copied().unwrap_or(f64::NAN) / cell).floor() as i64;
            (g(0), g(1), g(2))
        };
        for i in 0..hits.len() {
            let k = key(&pts[i]);
            for dx in -1..=1i64 {
                for dy in -1..=1i64 {
                    for dz in -1..=1i64 {
                        let nk = (k.0.saturating_add(dx), k.1.saturating_add(dy), k.2.saturating_add(dz));
                        let js: Vec<usize> = grid.get(&nk).cloned().unwrap_or_default();
                        for j in js {
                            if dist(&pts[i], &pts[j]) <= distance + 1e-12 {
                                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                                parent[ri] = rj;
                            }
                        }
                    }
                }
            }
            grid.entry(k).or_default().push(i);
        }
        let mut by: Vec<(usize, Vec<String>)> = Vec::new();
        for (i, h) in hits.iter().enumerate() {
            let r = find(&mut parent, i);
            match by.iter_mut().find(|e| e.0 == r) {
                Some(e) => e.1.push(s(get(h, "id"))),
                None => by.push((r, vec![s(get(h, "id"))])),
            }
        }
        let mut n = 0;
        for (_, ids) in by {
            if ids.len() >= 2 {
                n += 1;
                let c = ids.len();
                add(format!("Near {n} ({c})"), ids, &mut made);
            }
        }
    }
    let mut groups: Vec<J> = keep;
    groups.extend(made);
    groups.truncate(LIMIT_GROUPS);
    Ok(with_groups(result, groups))
}

/// `handGroup(result, ids, name)`: hits picked by hand become one group (they leave any other group).
pub fn hand_group(result: &J, ids: &[String], name: &str) -> J {
    let live: HashSet<String> = hits_of(result).iter().map(|h| s(get(h, "id"))).collect();
    let pick = uniq_s(ids.iter().cloned()).into_iter().filter(|i| live.contains(i)).collect::<Vec<_>>();
    if pick.is_empty() {
        return result.clone();
    }
    let mut groups: Vec<J> = groups_of(result)
        .into_iter()
        .map(|g| {
            let mut k = g.as_object().cloned().unwrap_or_default();
            let keep: Vec<String> = strs_all(get(&g, "ids")).into_iter().filter(|i| !pick.contains(i)).collect();
            k.insert("ids".into(), json!(keep));
            J::Object(k)
        })
        .filter(|g| !list(get(g, "ids")).is_empty() || get(g, "how") == Some(&jstr("hand")))
        .collect();
    let nm = slice16(name, 160);
    let nm = if nm.is_empty() { format!("Group {}", groups.len() + 1) } else { nm };
    let id = gid(&groups, "g");
    groups.push(json!({"id": id, "name": nm, "status": "open", "how": "hand", "ids": pick}));
    groups.truncate(LIMIT_GROUPS);
    with_groups(result, groups)
}
/// `renameGroup(r, id, name)`.
pub fn rename_group(r: &J, id: &str, name: &str) -> J {
    let groups = groups_of(r)
        .into_iter()
        .map(|g| {
            if get(&g, "id") == Some(&jstr(id)) {
                let n = slice16(name, 160);
                let mut k = g.as_object().cloned().unwrap_or_default();
                if !n.is_empty() {
                    k.insert("name".into(), jstr(&n));
                }
                J::Object(k)
            } else {
                g
            }
        })
        .collect();
    with_groups(r, groups)
}
/// `removeGroup(r, id)`.
pub fn remove_group(r: &J, id: &str) -> J {
    with_groups(r, groups_of(r).into_iter().filter(|g| get(g, "id") != Some(&jstr(id))).collect())
}
/// `ungroupHit(r, hitId)`.
pub fn ungroup_hit(r: &J, hit_id: &str) -> J {
    let groups = groups_of(r)
        .into_iter()
        .map(|g| {
            let mut k = g.as_object().cloned().unwrap_or_default();
            let ids: Vec<String> = strs_all(get(&g, "ids")).into_iter().filter(|i| i != hit_id).collect();
            k.insert("ids".into(), json!(ids));
            J::Object(k)
        })
        .filter(|g| !list(get(g, "ids")).is_empty() || get(g, "how") == Some(&jstr("hand")))
        .collect();
    with_groups(r, groups)
}

/// Who approved, and why.
#[derive(Debug, Clone, Default)]
pub struct Who {
    pub by: String,
    pub note: String,
    pub at: Option<String>,
}

/// `setGroupStatus(result, id, status, who)`: a group's status; approved also approves every hit in it.
pub fn set_group_status(result: &J, id: &str, status: &str, who: &Who) -> J {
    if !STATUSES.contains(&status) {
        return result.clone();
    }
    let groups = groups_of(result);
    let Some(g) = groups.iter().find(|x| get(x, "id") == Some(&jstr(id))) else { return result.clone() };
    let ids = strs_all(get(g, "ids"));
    let new_groups: Vec<J> = groups
        .iter()
        .map(|x| {
            if get(x, "id") == Some(&jstr(id)) {
                let mut k = x.as_object().cloned().unwrap_or_default();
                k.insert("status".into(), jstr(status));
                J::Object(k)
            } else {
                x.clone()
            }
        })
        .collect();
    let out = with_groups(result, new_groups);
    if status == "approved" { set_approved(&out, &ids, true, who) } else { out }
}

/// `setApproved(result, ids, on, { by, note, at })`: approved hits stay approved in the next run.
pub fn set_approved(result: &J, ids: &[String], on: bool, who: &Who) -> J {
    let want: HashSet<&String> = ids.iter().collect();
    let hits: Vec<J> = hits_of(result)
        .into_iter()
        .map(|h| {
            if !want.contains(&s(get(&h, "id"))) {
                return h;
            }
            let mut k = h.as_object().cloned().unwrap_or_default();
            if on {
                k.insert("approved".into(), J::Bool(true));
                if !who.by.is_empty() {
                    k.insert("by".into(), jstr(&slice16(&who.by, 120)));
                }
                if !who.note.is_empty() {
                    k.insert("note".into(), jstr(&slice16(&who.note, LIMIT_NOTE)));
                }
                if let Some(a) = who.at.as_ref().filter(|a| !a.is_empty()) {
                    k.insert("at".into(), jstr(a));
                }
            } else {
                k.shift_remove("approved");
                k.shift_remove("by");
                k.shift_remove("at");
            }
            J::Object(k)
        })
        .collect();
    let mut r = result.clone();
    obj(&mut r).insert("hits".into(), J::Array(hits));
    r
}

/// `countsOf(result)`: the numbers the panel shows.
pub fn counts_of(result: Option<&J>) -> J {
    let h: Vec<&J> = result.map(|r| list(get(r, "hits"))).unwrap_or_default();
    let c = |f: &dyn Fn(&&J) -> bool| h.iter().filter(|x| f(x)).count();
    json!({
        "total": h.len(), "touch": c(&|x| get(x, "kind") == Some(&jstr("touch"))), "new": c(&|x| get(x, "state") == Some(&jstr("new"))),
        "active": c(&|x| get(x, "state") == Some(&jstr("active"))), "approved": c(&|x| truthy(get(x, "approved"))),
        "open": c(&|x| !truthy(get(x, "approved"))), "resolved": result.map_or(0, |r| list(get(r, "resolved")).len()),
        "groups": result.map_or(0, |r| list(get(r, "groups")).len()),
    })
}

/// `groupRows(result)`: the group list the panel shows.
pub fn group_rows(result: &J) -> Vec<J> {
    let live: HashMap<String, J> = hits_of(result).into_iter().map(|h| (s(get(&h, "id")), h)).collect();
    groups_of(result)
        .iter()
        .map(|g| {
            let ids = strs_all(get(g, "ids"));
            json!({
                "id": get(g, "id").cloned().unwrap_or(J::Null), "name": get(g, "name").cloned().unwrap_or(J::Null),
                "status": get(g, "status").cloned().unwrap_or(J::Null), "how": get(g, "how").cloned().unwrap_or(J::Null),
                "count": ids.iter().filter(|i| live.contains_key(*i)).count(), "ids": ids,
                "open": ids.iter().filter(|i| live.get(*i).is_some_and(|h| !truthy(get(h, "approved")))).count(),
            })
        })
        .collect()
}

/// `foundLine(raw, t)`: the line after a run: the clashes, and the pairs that only touch counted apart.
pub fn found_line(raw: &[RawClash], t: Words<'_>) -> String {
    let w = raw.iter().filter(|c| c.kind.as_deref() == Some("touch") || c.touch).count();
    let n = |v: usize| vec![("n", v.to_string())];
    if w > 0 {
        format!("{} {}", t("clash.found", &n(raw.len() - w)), t("clash.found.touch", &n(w)))
    } else {
        t("clash.found", &n(raw.len()))
    }
}

fn bcf_status(status: &str) -> &'static str {
    match status {
        "open" => "Open",
        "review" => "Active",
        "approved" | "resolved" => "Closed",
        _ => "Open",
    }
}
fn r3(v: f64) -> String {
    crate::js::num_str(round(v * 1000.0) / 1000.0)
}
/// `hitLine(h)`: a hit as one line of BCF text.
pub fn hit_line(h: &J) -> String {
    let name = |n: &str, g: &str| {
        let v = s(get(h, n));
        if v.is_empty() { s(get(h, g)) } else { v }
    };
    let depth = crate::jsv::num(get(h, "depth"));
    let kind = match get(h, "kind") {
        Some(J::String(k)) if k == "touch" => " (touching)".to_string(),
        Some(J::String(k)) if k == "soft" => format!(" (clearance, {} m short)", r3(depth)),
        _ => format!(" (overlap {} m)", r3(depth)),
    };
    let level = if truthy(get(h, "level")) { format!(", {}", s(get(h, "level"))) } else { String::new() };
    format!("{} x {}{}{}", name("na", "ga"), name("nb", "gb"), kind, level)
}

fn is_guid22(g: &str) -> bool {
    g.len() == 22 && g.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
}

/// Options of `groupTopics`.
pub struct TopicOpts<'a> {
    pub author: String,
    pub now: String,
    pub include_approved: bool,
    /// `viewpoint(selection, hits)`; None gives the default viewpoint
    pub viewpoint: Option<&'a dyn Fn(&[String], &[J]) -> J>,
}

/// `groupTopics(result, { author, guid, now, includeApproved, viewpoint })`: BCF topics: one per group (its hits listed)
/// and one per hit outside a group. Approved hits are left out unless asked for. `guid` is called for the topic first,
/// then for its viewpoint, as the JavaScript does.
pub fn group_topics(result: &J, guid: &mut dyn FnMut() -> String, o: &TopicOpts<'_>) -> Vec<J> {
    let live: HashMap<String, J> = hits_of(result).into_iter().map(|h| (s(get(&h, "id")), h)).collect();
    let wanted = |h: &J| o.include_approved || !truthy(get(h, "approved"));
    let mut topics: Vec<J> = Vec::new();
    let mut grouped: HashSet<String> = HashSet::new();
    let mut make = |title: String, status: &str, hits: &[J], guid: &mut dyn FnMut() -> String| -> J {
        let sel: Vec<String> =
            uniq_s(hits.iter().flat_map(|h| [s(get(h, "ga")), s(get(h, "gb"))])).into_iter().filter(|g| is_guid22(g)).collect();
        let vp = match o.viewpoint {
            Some(f) => f(&sel, hits),
            None => {
                json!({"camera": null, "selection": sel, "visibility": {"defaultVisible": true, "exceptions": []}, "clipping": [], "snapshot": null})
            }
        };
        let tguid = guid();
        let vguid = guid();
        let mut vpm = Map::new();
        vpm.insert("guid".into(), jstr(&vguid));
        if let J::Object(m) = &vp {
            for (k, v) in m {
                vpm.insert(k.clone(), v.clone());
            }
        }
        let head = match get(result, "record").filter(|r| truthy(Some(r))) {
            Some(r) => format!("{}\n", run_line(Some(r))),
            None => String::new(),
        };
        let description = format!(
            "{head}{}{}:\n{}",
            hits.len(),
            if hits.len() == 1 { " hit" } else { " hits" },
            hits.iter().map(hit_line).collect::<Vec<_>>().join("\n")
        );
        let pairs: Vec<J> = hits
            .iter()
            .flat_map(|h| {
                if truthy(get(h, "was")) {
                    vec![get(h, "id").cloned().unwrap_or(J::Null), get(h, "was").cloned().unwrap_or(J::Null)]
                } else {
                    vec![get(h, "id").cloned().unwrap_or(J::Null)]
                }
            })
            .collect();
        json!({
            "guid": tguid, "title": title, "status": status, "type": "Clash", "author": o.author, "created": o.now, "modified": o.now,
            "description": description, "comments": [], "viewpoints": [J::Object(vpm)], "pairs": pairs,
        })
    };
    for g in list(get(result, "groups")) {
        let all: Vec<J> = list(get(g, "ids")).iter().filter_map(|i| live.get(&s(Some(i))).cloned()).collect();
        for h in &all {
            grouped.insert(s(get(h, "id")));
        }
        let hits: Vec<J> = all.into_iter().filter(|h| wanted(h)).collect();
        if hits.is_empty() {
            continue;
        }
        let st = bcf_status(&s(get(g, "status")));
        topics.push(make(format!("Clash group: {}", s(get(g, "name"))), st, &hits, guid));
    }
    for h in hits_of(result) {
        if !grouped.contains(&s(get(&h, "id"))) && wanted(&h) {
            let na = if truthy(get(&h, "na")) { s(get(&h, "na")) } else { s(get(&h, "ga")) };
            let nb = if truthy(get(&h, "nb")) { s(get(&h, "nb")) } else { s(get(&h, "gb")) };
            topics.push(make(format!("Clash: {na} x {nb}"), "Open", std::slice::from_ref(&h), guid));
        }
    }
    topics
}

/// `cleanHit(h)`: a hit from anything saved; None unless it has an id.
pub fn clean_hit(h: &J) -> Option<J> {
    let h = Some(h).filter(|v| v.is_object())?;
    if !matches!(get(h, "id"), Some(J::String(i)) if !i.is_empty()) {
        return None;
    }
    let pt = match get(h, "pt") {
        Some(J::Array(a)) if a.len() == 3 => a.iter().map(|v| jnum(num_of(Some(v)))).collect(),
        _ => vec![jnum(0.0); 3],
    };
    let kind = match get(h, "kind") {
        Some(J::String(k)) if k == "soft" || k == "touch" => k.clone(),
        _ => "hard".to_string(),
    };
    let state = match get(h, "state") {
        Some(J::String(k)) if ["new", "active", "resolved"].contains(&k.as_str()) => k.clone(),
        _ => "active".to_string(),
    };
    let st = |k: &str, n: usize| jstr(&str_of(get(h, k), n));
    let mut k = Map::new();
    k.insert("id".into(), st("id", 100));
    k.insert("ga".into(), st("ga", 60));
    k.insert("gb".into(), st("gb", 60));
    k.insert("na".into(), st("na", LIMIT_TEXT));
    k.insert("nb".into(), st("nb", LIMIT_TEXT));
    k.insert("ca".into(), st("ca", 60));
    k.insert("cb".into(), st("cb", 60));
    k.insert("level".into(), st("level", 120));
    k.insert("pt".into(), J::Array(pt));
    k.insert("depth".into(), jnum(num_of(get(h, "depth"))));
    k.insert("kind".into(), jstr(&kind));
    k.insert("state".into(), jstr(&state));
    if get(h, "approved") == Some(&J::Bool(true)) {
        k.insert("approved".into(), J::Bool(true));
    }
    for f in ["by", "at", "since", "was", "resolvedAt"] {
        if let Some(J::String(v)) = get(h, f) {
            if !v.is_empty() {
                k.insert(f.into(), jstr(&slice16(v, 120)));
            }
        }
    }
    if let Some(J::String(v)) = get(h, "note") {
        if !v.is_empty() {
            k.insert("note".into(), jstr(&slice16(v, LIMIT_NOTE)));
        }
    }
    Some(J::Object(k))
}

/// `cleanResult(x)`: a result from anything saved; None for a non-object (null included).
pub fn clean_result(x: &J) -> Option<J> {
    // any object, an array too (`typeof x === 'object'`): its fields are then simply missing
    let x = Some(x).filter(|v| matches!(v, J::Object(_) | J::Array(_)))?;
    let take = |k: &str| -> Vec<&J> { list(get(x, k)).into_iter().take(LIMIT_HITS).collect() };
    let hits: Vec<J> = take("hits").into_iter().filter_map(clean_hit).collect();
    let resolved: Vec<J> = take("resolved").into_iter().filter_map(clean_hit).collect();
    let groups: Vec<J> = list(get(x, "groups"))
        .into_iter()
        .take(LIMIT_GROUPS)
        .filter(|g| matches!(get(g, "id"), Some(J::String(_))))
        .map(|g| {
            let status = match get(g, "status") {
                Some(J::String(v)) if STATUSES.contains(&v.as_str()) => v.clone(),
                _ => "open".into(),
            };
            let how = match get(g, "how") {
                Some(J::String(v)) if HOWS.contains(&v.as_str()) => v.clone(),
                _ => "hand".into(),
            };
            let ids: Vec<String> = strs(get(g, "ids")).into_iter().take(LIMIT_HITS).map(|i| slice16(&i, 100)).collect();
            json!({"id": str_of(get(g, "id"), 40), "name": str_of(get(g, "name"), 160), "status": status, "how": how, "ids": ids})
        })
        .collect();
    let record = get(x, "record").and_then(clean_record);
    let mut out = Map::new();
    out.insert("v".into(), json!(1));
    out.insert(
        "runAt".into(),
        match get(x, "runAt") {
            Some(J::String(v)) => jstr(&slice16(v, 40)),
            _ => J::Null,
        },
    );
    out.insert("rules".into(), jstr(&str_of(get(x, "rules"), 120)));
    out.insert("tol".into(), jnum(num_of(get(x, "tol"))));
    out.insert("hits".into(), J::Array(hits));
    out.insert("resolved".into(), J::Array(resolved));
    out.insert("groups".into(), J::Array(groups));
    if let Some(r) = record {
        out.insert("record".into(), r);
    }
    Some(J::Object(out))
}

fn len16(t: &str) -> usize {
    t.encode_utf16().count()
}

/// `packResult(result)`: the text kept in the file; the id lists of the record go first when it is too big. Err
/// `clash.save.toobig` when it still is.
pub fn pack_result(result: &J) -> Result<String, &'static str> {
    let mut r = result.clone();
    if let J::Object(m) = &mut r {
        m.shift_remove("idMap");
    }
    let mut clean = clean_result(&r).unwrap_or(J::Null);
    let mut text = clean.to_string();
    if len16(&text) > LIMIT_PACK {
        if let Some(out) = clean.get_mut("record").and_then(|r| r.get_mut("out")).and_then(J::as_object_mut) {
            for k in crate::clash_record::REASONS {
                if let Some(e) = out.get_mut(k).and_then(J::as_object_mut) {
                    e.insert("ids".into(), json!([]));
                }
            }
            text = clean.to_string();
        }
    }
    if len16(&text) > LIMIT_PACK {
        return Err("clash.save.toobig");
    }
    Ok(text)
}

/// `unpackResult(text)`: the result kept in a file, or None.
pub fn unpack_result(text: &str) -> Option<J> {
    if text.is_empty() {
        return None;
    }
    serde_json::from_str::<J>(text).ok().and_then(|v| clean_result(&v))
}
