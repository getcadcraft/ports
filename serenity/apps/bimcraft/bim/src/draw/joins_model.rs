//! joins-model.js, the part that is the record and the rules (no meshes): the list of joined pairs kept in the project (`readJoins`,
//! `writeJoins`, `removeJoins`, `switchJoins`), what can be joined (`joinElements`, `allowed`) and who wins (`loserOf`).
//!
//! Not here: everything that measures a body (`meet`, `touchingPairs`, `addJoins`, `joinOpenings`, `syncJoins`, `unsyncJoins`,
//! `followJoins`, `withJoinCuts`, `joinCuts`, `materialKey` with `layerShares`): they stand on cutters-model.js `worldTris`
//! (the world triangles of an element), geo-bool.js `boolean` and geo-mesh.js `Mesh`, none of which is in the tree.

use cc_io_ifc::model::Id;

use crate::api::{JsErr, R};
use crate::draw::writer::{W, row};
use crate::wapi::P;

pub const JOIN_PSET: &str = "CadCraft_Joins";
pub const JOIN_OPEN_PSET: &str = "CadCraft_JoinOpening";
pub const JOIN_DEDUCT_PSET: &str = "CadCraft_JoinDeduct";
pub const JOIN_TYPE: &str = "CadCraft.Join";

const CLASSES: [(&str, &str); 8] = [
    ("IFCWALL", "wall"),
    ("IFCWALLSTANDARDCASE", "wall"),
    ("IFCSLAB", "floor"),
    ("IFCSLABSTANDARDCASE", "floor"),
    ("IFCCOLUMN", "column"),
    ("IFCCOLUMNSTANDARDCASE", "column"),
    ("IFCBEAM", "beam"),
    ("IFCBEAMSTANDARDCASE", "beam"),
];

fn refuse<T>(key: &str) -> R<T> {
    Err(JsErr(key.to_string()))
}

/// One joined pair: the winner cuts the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub a: String,
    pub b: String,
    pub wins: String,
}

fn project(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}

/// `readJoins(w)`
pub fn read_joins(w: &mut W<'_>) -> R<Vec<Join>> {
    let text = match project(w) {
        None => String::new(),
        Some(pj) => match w.read_pset(pj, JOIN_PSET)? {
            Some(ps) => match ps.get("List") {
                Some(v) if v.truthy() => v.string(),
                _ => String::new(),
            },
            None => String::new(),
        },
    };
    Ok(text
        .split(';')
        .map(|x| x.split(',').collect::<Vec<_>>())
        .filter(|x| x.len() == 3)
        .map(|x| Join { a: x[0].to_string(), b: x[1].to_string(), wins: x[2].to_string() })
        .collect())
}
/// `writeJoins(w, list)`
pub fn write_joins(w: &mut W<'_>, list: &[Join]) -> R<()> {
    let Some(pj) = project(w) else { return Err(JsErr("Cannot read properties of undefined".into())) };
    let text = list.iter().map(|j| format!("{},{},{}", j.a, j.b, j.wins)).collect::<Vec<_>>().join(";");
    w.upsert_pset(pj, JOIN_PSET, &[row("List", "IFCTEXT", P::s(&text))])?;
    Ok(())
}
/// `loserOf(j)`
pub fn loser_of(j: &Join) -> &str {
    if j.wins == j.a { &j.b } else { &j.a }
}
/// `samePair(j, a, b)`
pub fn same_pair(j: &Join, a: &str, b: &str) -> bool {
    (j.a == a && j.b == b) || (j.a == b && j.b == a)
}

/// An element that can be joined.
#[derive(Clone, Debug, PartialEq)]
pub struct JoinElement {
    pub id: Id,
    pub guid: String,
    pub kind: &'static str,
    pub name: String,
}

/// `joinElements(w)`: everything that can be joined (a slab that is part of a roof, stair or ramp is not), in the order of the file
pub fn join_elements(w: &mut W<'_>) -> R<Vec<JoinElement>> {
    let mut parent: Vec<(u64, Option<Id>)> = Vec::new();
    for rid in w.ids("IFCRELAGGREGATES") {
        let r = w.must(rid)?;
        let up = r.a("RelatingObject").href();
        for h in r.a("RelatedObjects").hrefs() {
            let k = cc_io_ifc::model::id_key(h);
            match parent.iter_mut().find(|(p, _)| *p == k) {
                Some(slot) => slot.1 = up,
                None => parent.push((k, up)),
            }
        }
    }
    let mut not: Vec<u64> = Vec::new();
    for c in ["IFCROOF", "IFCSTAIR", "IFCSTAIRFLIGHT", "IFCRAMP", "IFCRAMPFLIGHT"] {
        not.extend(w.ids(c).into_iter().map(cc_io_ifc::model::id_key));
    }
    let mut out: Vec<JoinElement> = Vec::new();
    for (cls, kind) in CLASSES {
        for id in w.ids(cls) {
            let Some(l) = w.line(id)? else { continue };
            if !l.a("Representation").truthy() || !l.a("ObjectPlacement").truthy() {
                continue;
            }
            let up = parent.iter().find(|(p, _)| *p == cc_io_ifc::model::id_key(id)).and_then(|(_, u)| *u);
            if up.is_some_and(|u| not.contains(&cc_io_ifc::model::id_key(u))) {
                continue;
            }
            let el = JoinElement { id, guid: l.a("GlobalId").text_or_empty(), kind, name: l.a("Name").text_or_empty() };
            match out.iter_mut().find(|e| e.guid == el.guid) {
                Some(slot) => *slot = el,
                None => out.push(el),
            }
        }
    }
    Ok(out)
}

/// `allowed(x, y)`: may these two be joined at all? The reason (a catalog key) when not.
pub fn allowed(x: Option<&JoinElement>, y: Option<&JoinElement>) -> Result<(), &'static str> {
    let (Some(x), Some(y)) = (x, y) else { return Err("joins.err.kind") };
    if x.guid == y.guid {
        return Err("joins.err.same");
    }
    if x.kind == "wall" && y.kind == "wall" {
        return Err("joins.err.walls");
    }
    if (x.kind == "beam" && y.kind == "column") || (x.kind == "column" && y.kind == "beam") {
        return Err("joins.err.beamcolumn");
    }
    Ok(())
}

/// `removeJoins(w, pairs)`: how many were taken out
pub fn remove_joins(w: &mut W<'_>, pairs: &[(String, String)]) -> R<usize> {
    let list = read_joins(w)?;
    let left: Vec<Join> = list.iter().filter(|j| !pairs.iter().any(|(a, b)| same_pair(j, a, b))).cloned().collect();
    if left.len() == list.len() {
        return refuse("joins.err.none");
    }
    write_joins(w, &left)?;
    Ok(list.len() - left.len())
}
/// `switchJoins(w, pairs)`: how many now have the other element winning
pub fn switch_joins(w: &mut W<'_>, pairs: &[(String, String)]) -> R<usize> {
    let mut list = read_joins(w)?;
    let mut n = 0;
    for j in &mut list {
        if pairs.iter().any(|(a, b)| same_pair(j, a, b)) {
            j.wins = loser_of(j).to_string();
            n += 1;
        }
    }
    if n == 0 {
        return refuse("joins.err.none");
    }
    write_joins(w, &list)?;
    Ok(n)
}
