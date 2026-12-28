//! assembly.js (0.17.0), the pure rows the 0.12-era `asm.rs` did not have: what a joint's values are by type and by Tangent pair,
//! which loops of joints close, a rotation as a vector, the signatures the incremental placing compares, the named motion studies,
//! and the "does this file use X" tests that set the file version. DOM-free; the values are JSON like the file's own.

use crate::js;
use crate::jv;
use crate::vec::M4;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// `TAN.TANGENT_DOF[pair]` (asm-tangent.js): the values of a Tangent joint by the pair of surfaces.
pub fn tangent_dof(pair: &str) -> &'static [&'static str] {
    match pair {
        "cp" => &["dx", "dy", "roll"],
        "sp" => &["dx", "dy", "angle", "tiltX", "tiltY"],
        "cc" => &["around", "along", "roll"],
        "sc" => &["around", "along", "angle", "tiltX", "tiltY"],
        "ss" => &["around", "rise", "angle", "tiltX", "tiltY"],
        _ => &[],
    }
}
/// `TAN.TANGENT_SETUP[pair]`.
pub fn tangent_setup(pair: &str) -> &'static [&'static str] {
    if pair == "cp" { &["swing"] } else { &[] }
}
/// `TAN.TANGENT_ALL`.
pub const TANGENT_ALL: [&str; 9] = ["dx", "dy", "roll", "around", "along", "rise", "angle", "tiltX", "tiltY"];

/// Own property of a JSON object that JS would read as `obj[key]` for a plain table: only the table's own keys.
fn has(v: Option<&Value>, k: &str) -> bool {
    jv::truthy(v.and_then(|x| x.get(k)))
}

/// `centeredFaces(j)`: a planar joint with a centered face end.
pub fn centered_faces(j: &Value) -> bool {
    jv::is_str(j.get("type"), "planar") && (has(j.get("a"), "center") || has(j.get("b"), "center"))
}

/// `dofOf(j)`: the joint's values by type (a Tangent joint's by pair; faces centered leave the angle alone).
pub fn dof_of(j: &Value) -> Vec<String> {
    let ty = js::str_of(j.get("type"));
    let list: Vec<&str> = if ty == "tangent" {
        tangent_dof(&js::str_of(j.get("pair"))).to_vec()
    } else if centered_faces(j) {
        vec!["angle"]
    } else if let Some(d) = crate::asm::joint_dof(&ty) {
        d.to_vec()
    } else {
        Vec::new()
    };
    list.into_iter().map(str::to_string).collect()
}

/// `setupOf(j)`: the values a joint holds as set-up (not driven).
pub fn setup_of(j: &Value) -> Vec<String> {
    let ty = js::str_of(j.get("type"));
    let list: &[&str] = match ty.as_str() {
        "tangent" => tangent_setup(&js::str_of(j.get("pair"))),
        "rigid" => &["angle", "offset"],
        "revolute" => &["offset"],
        "slider" => &["angle"],
        "pinslot" => &["slotDir"],
        _ => &[],
    };
    list.iter().map(|s| (*s).to_string()).collect()
}

const IDENT: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const FLIP: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// `flipOf(j)` (MW.1592): the turn between the two mate frames: B faces A, or (Faces level) both faces point the same way.
pub fn flip_of(j: &Value) -> M4 {
    if jv::truthy(j.get("level")) { IDENT } else { FLIP }
}

fn any(list: Option<&Value>, f: impl Fn(&Value) -> bool) -> bool {
    jv::arr(list).iter().any(f)
}
fn defined(v: Option<&Value>) -> bool {
    v.is_some()
}

/// `usesJointXY(asm)` (0.15 MW.743): a joint or a state with an X or Y offset.
pub fn uses_joint_xy(asm: &Value) -> bool {
    any(asm.get("joints"), |j| {
        jv::truthy(j.get("ox"))
            || jv::truthy(j.get("oy"))
            || defined(j.get("expr").and_then(|e| e.get("ox")))
            || defined(j.get("expr").and_then(|e| e.get("oy")))
    }) || any(asm.get("states"), |s| match s.get("joints") {
        Some(Value::Object(o)) => o.values().any(|v| jv::truthy(v.get("ox")) || jv::truthy(v.get("oy"))),
        _ => false,
    })
}

/// `usesFlushFaces(asm)` (MW.1592).
pub fn uses_flush_faces(asm: &Value) -> bool {
    any(asm.get("joints"), |j| jv::truthy(j.get("level")) || has(j.get("a"), "center") || has(j.get("b"), "center"))
}

/// `usesWeldFields(d)` (gdt.js): a weld symbol note that holds a dash, a size kind, a count or a pitch.
pub fn uses_weld_fields(d: Option<&Value>) -> bool {
    any(d.and_then(|x| x.get("notes")), |n| {
        jv::is_str(n.get("kind"), "weld")
            && (defined(n.get("dash"))
                || ["arrow", "other"].iter().any(|k| {
                    let v = n.get(k);
                    jv::truthy(v)
                        && (defined(v.and_then(|x| x.get("sizeKind")))
                            || defined(v.and_then(|x| x.get("count")))
                            || defined(v.and_then(|x| x.get("pitch"))))
                }))
    })
}

/// The drawings of an assembly: its own and those of its drawing set.
fn drawings(asm: &Value) -> Vec<Option<&Value>> {
    let mut v = vec![asm.get("drawing")];
    v.extend(jv::arr(asm.get("drawingSet").and_then(|s| s.get("list"))).iter().map(|e| e.get("drawing")));
    v
}

/// `usesWeldStandard(asm)` (MW.1605).
pub fn uses_weld_standard(asm: &Value) -> bool {
    jv::truthy(asm.get("weldStandard"))
        || uses_weld_fields(asm.get("drawing"))
        || any(asm.get("drawingSet").and_then(|s| s.get("list")), |e| uses_weld_fields(e.get("drawing")))
}

/// `usesDrawingEnds(d)` (drawing-ends.js, MW.1755): a drawing that chooses how lines end.
pub fn uses_drawing_ends(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|x| jv::truthy(Some(x))) else { return false };
    ["dimEnd", "leaderEnd", "s1DimEnd", "s1LeaderEnd"].iter().any(|k| jv::truthy(d.get(k)))
        || any(d.get("sheets"), |s| jv::truthy(s.get("dimEnd")) || jv::truthy(s.get("leaderEnd")))
        || any(d.get("dims"), |m| jv::truthy(m.get("end")) || jv::truthy(m.get("end1")) || jv::truthy(m.get("end2")))
        || any(d.get("items"), |q| {
            jv::is_str(q.get("kind"), "leader") && !["arrow", "dot", "none"].iter().any(|h| jv::is_str(q.get("head"), h))
        })
        || any(d.get("notes"), |n| defined(n.get("head")))
}

/// `usesDimExtras(d)` (drawing-dim-store.js, MW.1755): an extension line left off or a tolerance frame on a dimension.
pub fn uses_dim_extras(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|x| jv::truthy(Some(x))) else { return false };
    any(d.get("dims"), |m| jv::truthy(m.get("ext1")) || jv::truthy(m.get("ext2"))) || any(d.get("notes"), |n| defined(n.get("dim")))
}

/// `usesDrawingLines(asm)` (MW.1725, MW.1755).
pub fn uses_drawing_lines(asm: &Value) -> bool {
    drawings(asm).into_iter().any(|d| uses_drawing_ends(d) || uses_dim_extras(d))
}

/// `usesDrawingLines(d)` of drawing-lines.js (MW.1765): a drawing view with single lines hidden or colored.
pub fn drawing_has_line_choices(d: Option<&Value>) -> bool {
    match d.and_then(|x| x.get("layout")) {
        Some(l) if jv::truthy(Some(l)) => match l {
            Value::Object(o) => o.values().any(|e| match e.get("lines") {
                Some(Value::Array(a)) => !a.is_empty(),
                Some(Value::String(s)) => !s.is_empty(),
                _ => false,
            }),
            Value::Array(a) => a.iter().any(|e| match e.get("lines") {
                Some(Value::Array(x)) => !x.is_empty(),
                Some(Value::String(s)) => !s.is_empty(),
                _ => false,
            }),
            _ => false,
        },
        _ => false,
    }
}
/// `usesLineChoices(asm)` (MW.1765).
pub fn uses_line_choices(asm: &Value) -> bool {
    drawings(asm).into_iter().any(drawing_has_line_choices)
}

/// `hasTurns(stack)` (stackup.js, MW.1798).
pub fn has_turns(stack: &Value) -> bool {
    any(stack.get("links"), |l| jv::truthy(l.get("turn")))
}
/// `usesStackTurns(asm)` (MW.1798): a stack-up with a turn link.
pub fn uses_stack_turns(asm: &Value) -> bool {
    any(asm.get("stackups"), has_turns)
}

/// `readLimitsSafe(L, type)`: `readLimits` or null when it refuses.
pub fn read_limits_safe(l: &Value, ty: &str) -> Option<Value> {
    crate::asm::read_limits(l, ty).ok().flatten()
}

/// `rotVec(m)`: the rotation of a 3 x 3 (in a column-major 4 x 4) as a rotation vector (axis x angle in radians).
pub fn rot_vec(m: &M4) -> [f64; 3] {
    let c = js::max(-1.0, js::min(1.0, (m[0] + m[5] + m[10] - 1.0) / 2.0));
    let th = js::acos(c);
    let w = [m[6] - m[9], m[8] - m[2], m[1] - m[4]];
    if th < 1e-6 {
        return [w[0] / 2.0, w[1] / 2.0, w[2] / 2.0];
    }
    if std::f64::consts::PI - th < 1e-6 {
        let d = [m[0], m[5], m[10]].map(|x| js::max(0.0, (x + 1.0) / 2.0).sqrt());
        // `d.indexOf(Math.max(...d))`: the first one equal to the largest
        let top = d.iter().copied().fold(f64::NEG_INFINITY, js::max);
        let k = d.iter().position(|&x| x == top).unwrap_or(0);
        let mut ax = [0.0; 3];
        ax[k] = d[k];
        let off = [[0.0, m[4], m[8]], [m[1], 0.0, m[9]], [m[2], m[6], 0.0]];
        for q in 0..3 {
            if q != k {
                ax[q] = off[k][q] / (2.0 * d[k]);
            }
        }
        return ax.map(|x| x * th);
    }
    let d = 2.0 * js::sin(th);
    w.map(|x| (x * th) / d)
}

/// What `loopJoints` answers: the joints on a loop (in the order of the joints) and the loop group of each.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loops {
    pub on_loop: Vec<String>,
    pub group: Vec<(String, usize)>,
}

fn ends_of(j: &Value) -> (String, String) {
    (js::str_of(j.get("a").and_then(|e| e.get("inst"))), js::str_of(j.get("b").and_then(|e| e.get("inst"))))
}

/// `loopJoints(asm, joints)`: the joints that lie on a loop of the instance graph (the joints that are not bridges), and the loop
/// groups (2-edge-connected pieces) each belongs to. `joints` is the list to look at (`asm.joints` when None).
pub fn loop_joints(asm: &Value, joints: Option<&[Value]>) -> Loops {
    let own: Vec<Value> = jv::arr(asm.get("joints")).to_vec();
    let joints: &[Value] = joints.unwrap_or(&own);
    let mut keys: Vec<String> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut adj: Vec<Vec<(usize, String)>> = Vec::new();
    for i in jv::arr(asm.get("instances")) {
        let id = js::str_of(i.get("id"));
        match at.get(&id) {
            Some(&k) => adj[k].clear(),
            None => {
                at.insert(id.clone(), keys.len());
                keys.push(id);
                adj.push(Vec::new());
            }
        }
    }
    // (id, tie?, a, b)
    let mut edges: Vec<(String, bool, String, String)> = joints
        .iter()
        .map(|j| {
            let (a, b) = ends_of(j);
            (js::str_of(j.get("id")), false, a, b)
        })
        .collect();
    if asm.get("subs").is_some_and(|v| jv::truthy(Some(v))) || asm.get("groups").is_some_and(|v| jv::truthy(Some(v))) {
        for x in crate::asm_groups::held_ties(asm) {
            edges.push((js::str_of(x.get("id")), true, js::str_of(x.get("a")), js::str_of(x.get("b"))));
        }
    }
    for (id, _, a, b) in &edges {
        let (Some(&ia), Some(&ib)) = (at.get(a), at.get(b)) else { continue };
        adj[ia].push((ib, id.clone()));
        adj[ib].push((ia, id.clone()));
    }
    let n = keys.len();
    let mut disc: Vec<Option<usize>> = vec![None; n];
    let mut low: Vec<usize> = vec![0; n];
    let mut bridges: HashSet<String> = HashSet::new();
    let mut time = 0usize;
    for root in 0..n {
        if disc[root].is_some() {
            continue;
        }
        // (vertex, edge it was entered by, next neighbour)
        let mut stack: Vec<(usize, Option<String>, usize)> = vec![(root, None, 0)];
        disc[root] = Some(time);
        low[root] = time;
        time += 1;
        while let Some(top) = stack.last_mut() {
            let u = top.0;
            if top.2 < adj[u].len() {
                let (v, e) = adj[u][top.2].clone();
                top.2 += 1;
                if top.1.as_deref() == Some(e.as_str()) {
                    continue;
                }
                match disc[v] {
                    None => {
                        disc[v] = Some(time);
                        low[v] = time;
                        time += 1;
                        stack.push((v, Some(e), 0));
                    }
                    Some(dv) => low[u] = low[u].min(dv),
                }
            } else {
                let Some((u, pe, _)) = stack.pop() else { break };
                if let Some(p) = stack.last().map(|s| s.0) {
                    low[p] = low[p].min(low[u]);
                    if low[u] > disc[p].unwrap_or(0)
                        && let Some(pe) = pe
                    {
                        bridges.insert(pe);
                    }
                }
            }
        }
    }
    let looped: Vec<&(String, bool, String, String)> =
        edges.iter().filter(|(id, _, a, b)| at.contains_key(a) && at.contains_key(b) && a != b && !bridges.contains(id)).collect();
    let on_loop: Vec<String> = looped.iter().filter(|e| !e.1).map(|e| e.0.clone()).collect();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for e in &looped {
        let (Some(&ia), Some(&ib)) = (at.get(&e.2), at.get(&e.3)) else { continue };
        let (ra, rb) = (find(&mut parent, ia), find(&mut parent, ib));
        parent[ra] = rb;
    }
    let mut roots: HashMap<usize, usize> = HashMap::new();
    let mut group: Vec<(String, usize)> = Vec::new();
    for e in &looped {
        let Some(&ia) = at.get(&e.2) else { continue };
        let r = find(&mut parent, ia);
        let next = roots.len();
        let g = *roots.entry(r).or_insert(next);
        match group.iter_mut().find(|x| x.0 == e.0) {
            Some(x) => x.1 = g,
            None => group.push((e.0.clone(), g)),
        }
    }
    // a Set keeps one of each id
    let mut seen = HashSet::new();
    let on_loop = on_loop.into_iter().filter(|x| seen.insert(x.clone())).collect();
    Loops { on_loop, group }
}

/// `tangentOnLoop(asm, joints)` (MW.82): does any tangent joint lie on a loop of joints and group ties?
pub fn tangent_on_loop(asm: &Value, joints: Option<&[Value]>) -> bool {
    let own: Vec<Value> = jv::arr(asm.get("joints")).to_vec();
    let list: &[Value] = joints.unwrap_or(&own);
    if !list.iter().any(|j| jv::is_str(j.get("type"), "tangent")) {
        return false;
    }
    let l = loop_joints(asm, Some(list));
    list.iter().any(|j| jv::is_str(j.get("type"), "tangent") && l.on_loop.contains(&js::str_of(j.get("id"))))
}

/// The tree the placing walk made: instance -> (joint id, parent instance); the root has none.
pub type Up = HashMap<String, (String, Option<String>)>;

/// `loopPath(c, up)`: the joints of the loop a closing joint closes: the tree path between its two parts, and itself.
/// Err where the JS would read a part the tree does not hold.
pub fn loop_path(joint_id: &str, a_inst: &str, b_inst: &str, up: &Up) -> Result<Vec<String>, String> {
    let gone = || "Cannot read properties of undefined (reading 'joint')".to_string();
    let mut anc: HashSet<String> = HashSet::new();
    let mut i = Some(a_inst.to_string());
    let mut guard = 0;
    while let Some(x) = i {
        if guard >= 100_000 {
            break;
        }
        guard += 1;
        i = up.get(&x).and_then(|u| u.1.clone());
        anc.insert(x);
    }
    let mut path: Vec<String> = vec![joint_id.to_string()];
    let mut push = |p: &mut Vec<String>, id: &str| {
        if !p.iter().any(|x| x == id) {
            p.push(id.to_string());
        }
    };
    let mut meet = Some(b_inst.to_string());
    let mut guard = 0;
    while let Some(m) = meet.clone() {
        if anc.contains(&m) || guard >= 100_000 {
            break;
        }
        guard += 1;
        let u = up.get(&m).ok_or_else(gone)?;
        push(&mut path, &u.0);
        meet = u.1.clone();
    }
    let mut i = Some(a_inst.to_string());
    let mut guard = 0;
    while let Some(x) = i.clone() {
        if Some(&x) == meet.as_ref() || guard >= 100_000 {
            break;
        }
        guard += 1;
        let u = up.get(&x).ok_or_else(gone)?;
        push(&mut path, &u.0);
        i = u.1.clone();
    }
    Ok(path)
}

fn item(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::string_of(Some(x)),
    }
}

/// `endsSig(j)`: what a joint's frames are worked out from: its ends, and for a tangent joint Inside.
pub fn ends_sig(j: &Value) -> String {
    let nul = Value::Null;
    let g = |k: &str| j.get(k).cloned().unwrap_or(nul.clone());
    let list = if jv::is_str(j.get("type"), "tangent") {
        vec![g("a"), g("b"), Value::Bool(jv::truthy(j.get("inside"))), g("pair")]
    } else {
        vec![g("a"), g("b"), Value::Bool(jv::truthy(j.get("level")))]
    };
    jv::stringify(&Value::Array(list))
}
/// `unloadSig(asm)`: which instances are unloaded, and which are out.
pub fn unload_sig(asm: &Value) -> String {
    jv::arr(asm.get("instances"))
        .iter()
        .map(|i| (u8::from(jv::truthy(i.get("unloaded"))) + 2 * u8::from(jv::truthy(i.get("out")))).to_string())
        .collect()
}
/// `tieSig(asm)`: the group and sub-assembly ties.
pub fn tie_sig(asm: &Value) -> String {
    crate::asm_groups::held_ties(asm)
        .iter()
        .map(|x| {
            let rel: Vec<String> = jv::arr(x.get("rel")).iter().map(|v| item(Some(v))).collect();
            format!("{}={}", item(x.get("id")), rel.join(","))
        })
        .collect::<Vec<_>>()
        .join(";")
}
/// `valuesSig(j)`: a joint's values and limits as one text.
pub fn values_sig(j: &Value) -> String {
    let mut out: Vec<String> = [
        "type", "angle", "offset", "dx", "dy", "tiltX", "tiltY", "slide", "slotDir", "ox", "oy", "pair", "inside", "flip", "roll", "swing",
        "around", "along", "rise",
    ]
    .iter()
    .map(|k| item(j.get(k)))
    .collect();
    for k in ["limits", "rest"] {
        out.push(if jv::truthy(j.get(k)) { jv::stringify(j.get(k).unwrap_or(&Value::Null)) } else { String::new() });
    }
    out.join("|")
}

/// `MAX_STUDIES` (motion-studies.js).
pub const MAX_STUDIES: usize = 30;
const STUDY_NAME_MAX: usize = 60;
/// `cleanStudyName(v)` (motion-studies.js).
pub fn clean_study_name(v: Option<&Value>) -> String {
    let Some(Value::String(s)) = v else { return String::new() };
    let replaced: String = s.chars().map(|c| if matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}') { ' ' } else { c }).collect();
    js::slice16(js::trim(&replaced), STUDY_NAME_MAX)
}

/// `readMotionStudies(raw, at, instIds)` (0.17 ORS4.43): the named studies of a file. One whose joint is gone is KEPT.
pub fn read_motion_studies(raw: Option<&Value>, at: Option<&Value>, inst_ids: &[String]) -> Value {
    let mut list: Vec<Value> = Vec::new();
    let mut max_ref = 0.0_f64;
    for r in jv::arr(raw).iter().take(MAX_STUDIES) {
        let Some(joint) = r.get("joint").and_then(Value::as_str) else { continue };
        let b = joint.as_bytes();
        if !(b.len() >= 2 && b.len() <= 10 && b[0] == b'j' && b[1..].iter().all(u8::is_ascii_digit)) {
            continue;
        }
        let Some(mut spec) = crate::asm_motion::read_motion_spec(Some(r), inst_ids, &[joint.to_string()]) else { continue };
        max_ref = js::max(max_ref, joint[1..].parse::<f64>().unwrap_or(0.0));
        let name = clean_study_name(r.get("name"));
        let name = if name.is_empty() { (list.len() + 1).to_string() } else { name };
        jv::set(&mut spec, "name", Value::String(name));
        list.push(spec);
    }
    let at = match jv::int(at) {
        Some(a) if a >= 0.0 && a < list.len() as f64 => a,
        _ => 0.0,
    };
    jv::obj(vec![("list", Value::Array(list)), ("at", jv::num(at)), ("maxRef", jv::num(max_ref))])
}
