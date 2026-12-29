//! trace-frames.js — Trace a moving picture (MW.1363), the model part. No DOM. Each frame of an animation is one group holding a nested group with the
//! picture (a rectangle painted with that frame's PNG) and, beside it, whatever the person draws while the frame is current. The list of tracings is kept in
//! the file's add-on data (id `trace`), outside undo: an entry whose groups are gone is simply not a tracing any more.
//!
//! Ported: the budget, the board's axes, a free name, finding a frame, cleaning the list, collecting, testing, copying and clearing a frame's drawing, the
//! video's frame rate and the onion opacity. Not ported: `buildTracing` (it files the frames in an outliner folder: `Model.addFolder` / `setFolder` are not in the
//! Rust `Model`; see the ledger).

use crate::def::{Def, e_add, f_add, find_vert_eps, nid, v_add};
use crate::file::to_number;
use crate::js;
use crate::model::{Model, place};
use crate::vec::{M4, P3, add, apply, cross, mmul, mul, norm, sub, translation};
use serde_json::Value;
use std::collections::HashSet;

pub const TRACE_ID: &str = "trace";
/// what `Model.setImages` keeps of a file's pictures
pub const BUDGET_CHARS: f64 = 96e6;
pub const BUDGET_COUNT: usize = 256;
/// `Model.addImage`
pub const ONE_PICTURE: f64 = 24e6;

/// `defaultWidth(px)`: the default board width in model units (metres): one pixel of the picture is 10 mm.
pub fn default_width(px: f64) -> f64 {
    px * 0.01
}

/// `overBudget(model, added)`: Base64 characters and pictures the model already keeps plus `added` new ones → None, or why not: 'count', 'size', 'one'.
pub fn over_budget(model: &Model, added: &[String]) -> Option<&'static str> {
    let have = model.images_json();
    let mut seen: HashSet<&str> = HashSet::new();
    let fresh: Vec<&str> =
        added.iter().map(String::as_str).filter(|d| seen.insert(d)).filter(|d| !have.iter().any(|(_, x)| x.data == *d)).collect();
    let len = |s: &str| s.encode_utf16().count() as f64;
    if fresh.iter().any(|d| len(d) > ONE_PICTURE) {
        return Some("one");
    }
    if have.len() + fresh.len() > BUDGET_COUNT {
        return Some("count");
    }
    let total = have.iter().map(|(_, x)| len(&x.data)).sum::<f64>() + fresh.iter().map(|d| len(d)).sum::<f64>();
    if total > BUDGET_CHARS { Some("size") } else { None }
}

/// The board's axes: u (right), v (up in the picture), n (toward the viewer).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axes {
    pub u: P3,
    pub v: P3,
    pub n: P3,
}
/// `boardAxes(kind, { eye, target, normal })`: 'ground' = level, facing up; 'camera' = upright, facing the viewer (eye − target, levelled); 'plane' with a
/// normal = a drawing plane's normal.
pub fn board_axes(kind: &str, eye: P3, target: P3, normal: Option<P3>) -> Axes {
    let n: P3;
    if kind == "camera" {
        let d = sub(eye, target);
        n = if js::hypot2(d[0], d[1]) < 1e-9 { [0.0, -1.0, 0.0] } else { norm([d[0], d[1], 0.0]) };
    } else if let (true, Some(nm)) = (kind == "plane", normal) {
        let mut m = norm(nm);
        let d = sub(eye, target);
        if d[0] * m[0] + d[1] * m[1] + d[2] * m[2] < 0.0 {
            m = mul(m, -1.0); // face the viewer
        }
        n = m;
    } else {
        n = [0.0, 0.0, 1.0];
    }
    if n[2].abs() > 0.999 {
        return if n[2] > 0.0 {
            Axes { u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] }
        } else {
            Axes { u: [1.0, 0.0, 0.0], v: [0.0, -1.0, 0.0], n: [0.0, 0.0, -1.0] }
        };
    }
    let u = norm(cross([0.0, 0.0, 1.0], n));
    Axes { u, v: norm(cross(n, u)), n }
}

/// `freeName(model, list, name)`: a tracing name no existing tracing or tag set starts with. `name` None / empty is 'GIF'.
pub fn free_name(model: &Model, list: &[String], name: Option<&str>) -> String {
    let squeezed = {
        let mut out = String::new();
        let mut in_ws = false;
        for c in name.unwrap_or("").chars() {
            if js::is_ws(c) {
                if !in_ws {
                    out.push(' ');
                }
                in_ws = true;
            } else {
                out.push(c);
                in_ws = false;
            }
        }
        out
    };
    let cut = js::slice16(js::trim(&squeezed), 40);
    let base = if cut.is_empty() { "GIF".to_string() } else { cut };
    let used = |nm: &str| {
        let l = nm.to_lowercase();
        list.iter().any(|x| x.to_lowercase() == l) || model.tags.iter().any(|g| g.name.to_lowercase().starts_with(&format!("{l}:")))
    };
    let mut nm = base.clone();
    let mut k = 2u64;
    while used(&nm) {
        nm = format!("{base} {k}");
        k += 1;
    }
    nm
}

/// A frame of a tracing: its tag, the picture's group and image, and its delay.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub tag: String,
    pub pic: String,
    pub image: String,
    pub delay_ms: f64,
}
/// A picture to make a board of: its image id, the image's average color, and its delay.
#[derive(Clone, Debug, PartialEq)]
pub struct NewFrame {
    pub image: String,
    pub avg: Option<String>,
    pub delay_ms: f64,
}
/// The default `words` of `buildTracing`: the kind and the frame number (nothing for a name: it is trimmed away).
pub fn default_words(kind: &str, fills: &[(&str, &str)]) -> String {
    let n = fills.iter().find(|(k, _)| *k == "n").map_or("", |(_, v)| *v);
    format!("{kind} {n}")
}
/// `buildTracing(m, { name, frames, w, h, width, axes, loop, words })` (call inside `Model::change`: one undo step): the boards. `frames`: the pictures,
/// `w` × `h` their pixels, `width` the board's width in model units. Frames after the first start hidden, so the model outside tracing shows one clean
/// picture. `words(kind, fills)` gives the folder, frame and picture names (`folder` {name}, `frame` {n}, `picture` {name}). → the record for the list.
#[allow(clippy::too_many_arguments)]
pub fn build_tracing(
    m: &mut Model,
    name: &str,
    frames: &[NewFrame],
    w: f64,
    h: f64,
    width: f64,
    axes: &Axes,
    loop_count: Option<f64>,
    words: &dyn Fn(&str, &[(&str, &str)]) -> String,
) -> crate::Res<Tracing> {
    let wd = width;
    let ht = (width * h) / w;
    let (u, v, n) = (axes.u, axes.v, axes.n);
    // a level board lies centered on the ground; an upright one stands on it
    let o = if n[2].abs() > 0.999 {
        add(mul(u, -wd / 2.0), mul(v, -ht / 2.0))
    } else {
        add(mul(u, -wd / 2.0), if v[2].abs() > 1e-9 { [0.0, 0.0, 0.0] } else { mul(v, -ht / 2.0) })
    };
    let fid = m.add_folder(&words("folder", &[("name", name)]), None)?;
    let digits = 2usize.max(frames.len().to_string().len());
    let mut out: Vec<Frame> = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        let no = format!("{:0>digits$}", i + 1);
        let tag = m.add_tag(&format!("{name}: {}", words("frame", &[("n", &no)])));
        let fd = m.new_def("group", Some(&tag));
        let pd = m.new_def("group", Some(&words("picture", &[("name", &tag)])));
        let pts = [o, add(o, mul(u, wd)), add(add(o, mul(u, wd)), mul(v, ht)), add(o, mul(v, ht))];
        let paint = crate::paint::image_paint_fit(&f.image, &pts, &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], n, f.avg.as_deref());
        {
            let d = m.defs.get_mut(&pd).ok_or_else(|| crate::error::msg("m3d.folder.gone"))?;
            let ids: Vec<f64> = pts.iter().map(|p| v_add(d, *p)).collect();
            f_add(d, vec![ids], paint, None, false);
        }
        let pic = {
            let d = m.defs.get_mut(&fd).ok_or_else(|| crate::error::msg("m3d.folder.gone"))?;
            place(d, &pd, &translation([0.0, 0.0, 0.0]))
        };
        m.set_folder(&fd, &[pic], Some(&fid))?;
        let iid = {
            let r = m.root_mut().ok_or_else(|| crate::error::msg("m3d.folder.gone"))?;
            place(r, &fd, &translation([0.0, 0.0, 0.0]))
        };
        if let Some(i) = m.root_mut().and_then(|r| r.insts.get_mut(iid)) {
            i.tag = Some(tag.clone());
        }
        if i > 0 {
            m.set_tag_hidden(&tag, true);
        }
        out.push(Frame { tag, pic: pd, image: f.image.clone(), delay_ms: f.delay_ms });
    }
    Ok(Tracing { name: name.to_string(), w, h, loop_count, folder: Some(fid), o, u, v, width: wd, height: ht, frames: out })
}

/// Where a frame is: the placement of its group at the top level, the group's definition, and the placement of the picture in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub iid: f64,
    pub def: String,
    pub pic_iid: f64,
}
/// `findFrame(model, frame)`: the frame group placed at the top level under `tag` that holds the picture `pic`.
pub fn find_frame(model: &Model, tag: &str, pic: &str) -> Option<Found> {
    let root = model.root()?;
    for (iid, inst) in root.insts.iter() {
        if inst.tag.as_deref() != Some(tag) {
            continue;
        }
        let Some(def) = model.def(&inst.def) else { continue };
        for (pic_iid, p) in def.insts.iter() {
            if p.def == pic {
                return Some(Found { iid, def: inst.def.clone(), pic_iid });
            }
        }
    }
    None
}

/// A tracing as the list keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tracing {
    pub name: String,
    pub w: f64,
    pub h: f64,
    /// None: the loop count was null (play for ever)
    pub loop_count: Option<f64>,
    pub folder: Option<String>,
    pub o: P3,
    pub u: P3,
    pub v: P3,
    pub width: f64,
    pub height: f64,
    pub frames: Vec<Frame>,
}
fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}
fn vec3(v: Option<&Value>) -> Option<P3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([num(&a[0])?, num(&a[1])?, num(&a[2])?])
}
/// `cleanTracings(raw, model)`: the list as kept in a file (untrusted) → the tracings whose shape is right and whose frames are all in the model.
pub fn clean_tracings(raw: &Value, model: &Model) -> Vec<Tracing> {
    let mut out = Vec::new();
    let Some(list) = raw.as_array() else { return out };
    for x in list.iter().take(32) {
        let Some(o) = x.as_object() else { continue };
        let Some(name) = o.get("name").and_then(Value::as_str) else { continue };
        let Some(fs) = o.get("frames").and_then(Value::as_array) else { continue };
        if fs.is_empty() || fs.len() > 1000 {
            continue;
        }
        let (Some(po), Some(pu), Some(pv)) = (vec3(o.get("o")), vec3(o.get("u")), vec3(o.get("v"))) else { continue };
        let (Some(width), Some(height), Some(w), Some(h)) =
            (o.get("width").and_then(num), o.get("height").and_then(num), o.get("w").and_then(num), o.get("h").and_then(num))
        else {
            continue;
        };
        if !(width > 0.0 && height > 0.0 && w >= 1.0 && h >= 1.0) {
            continue;
        }
        let mut frames = Vec::new();
        for f in fs {
            let (Some(tag), Some(pic), Some(image)) =
                (f.get("tag").and_then(Value::as_str), f.get("pic").and_then(Value::as_str), f.get("image").and_then(Value::as_str))
            else {
                break;
            };
            let d = to_number(f.get("delayMs"));
            let d = if d == 0.0 || d.is_nan() { 100.0 } else { d };
            let delay_ms = js::min(65535e1, js::max(10.0, js::round(d)));
            if model.tag(tag).is_none() || find_frame(model, tag, pic).is_none() {
                break;
            }
            frames.push(Frame { tag: tag.to_string(), pic: pic.to_string(), image: image.to_string(), delay_ms });
        }
        if frames.len() != fs.len() {
            continue;
        }
        let loop_count = match o.get("loop") {
            Some(Value::Null) => None,
            l => {
                let n = to_number(l);
                Some(js::max(0.0, js::round(if n == 0.0 || n.is_nan() { 0.0 } else { n })))
            }
        };
        out.push(Tracing {
            name: js::slice16(name, 80),
            w: js::round(w),
            h: js::round(h),
            loop_count,
            folder: o.get("folder").and_then(Value::as_str).map(str::to_string),
            o: po,
            u: pu,
            v: pv,
            width,
            height,
            frames,
        });
    }
    out
}

/// One face of a drawing: its loops of points, and its colour.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnFace {
    pub loops: Vec<Vec<P3>>,
    pub color: Option<String>,
}
/// The person's drawing in a frame group.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub segs: Vec<[P3; 2]>,
    pub faces: Vec<DrawnFace>,
}
/// `collectDrawing(model, def, pic)`: the person's drawing in a frame group (not the picture), in the group's coordinates.
pub fn collect_drawing(model: &Model, def_id: &str, pic: &str) -> Drawing {
    let mut out = Drawing::default();
    walk(model, Some(def_id), &translation([0.0, 0.0, 0.0]), 0, pic, &mut out);
    out
}
fn walk(model: &Model, id: Option<&str>, m: &M4, depth: u32, pic: &str, out: &mut Drawing) {
    let Some(d) = id.and_then(|i| model.def(i)) else { return };
    if depth > 16 {
        return;
    }
    let at = |v: f64| d.verts.get(v).map(|p| apply(m, *p));
    for e in d.edges.values() {
        if !e.hidden
            && !e.soft
            && let (Some(a), Some(b)) = (at(e.a), at(e.b))
        {
            out.segs.push([a, b]);
        }
    }
    for f in d.faces.values() {
        if !f.hidden {
            out.faces.push(DrawnFace {
                loops: f.loops.iter().map(|l| l.iter().filter_map(|&v| at(v)).collect()).collect(),
                color: f.color.clone(),
            });
        }
    }
    for i in d.insts.values() {
        if i.def != pic && !i.hidden {
            walk(model, Some(&i.def), &mmul(m, &i.m), depth + 1, pic, out);
        }
    }
}

/// `hasDrawing(def, pic)`: is there anything of the person's in this frame group?
pub fn has_drawing(def: &Def, pic: &str) -> bool {
    !def.edges.is_empty() || !def.faces.is_empty() || def.insts.values().any(|i| i.def != pic)
}

/// `copyDrawing(m, from, pic, to, depth)`: copy everything in `from` except the picture into `to`, replacing nothing. Both groups have the same
/// coordinates. An edge or face already there is not made twice. Nested groups get copies of their own.
pub fn copy_drawing(m: &mut Model, from_id: &str, pic: &str, to_id: &str, depth: u32) {
    let Some(from) = m.def(from_id).cloned() else { return };
    if m.def(to_id).is_none() {
        return;
    }
    let mut vmap: std::collections::HashMap<u64, f64> = std::collections::HashMap::new();
    let mut remap: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut spl: Vec<(String, crate::def::Spline)> = Vec::new();
    {
        let Some(to) = m.defs.get_mut(to_id) else { return };
        let mut cv = |to: &mut Def, v: f64| -> f64 {
            if let Some(x) = vmap.get(&v.to_bits()) {
                return *x;
            }
            let p = from.verts.get(v).copied().unwrap_or([0.0, 0.0, 0.0]);
            let id = find_vert_eps(to, p).unwrap_or_else(|| v_add(to, p));
            vmap.insert(v.to_bits(), id);
            id
        };
        for e in from.edges.values() {
            let before = to.edges.len();
            let nc: Option<String> = match &e.curve {
                Some(c) if !c.is_empty() => {
                    if !remap.contains_key(c) {
                        let id = nid(to);
                        remap.insert(c.clone(), format!("{}:{}", c.split(':').next().unwrap_or(""), js::num_str(id)));
                    }
                    remap.get(c).cloned()
                }
                other => other.clone(),
            };
            let a = cv(to, e.a);
            let b = cv(to, e.b);
            e_add(to, a, b, e.soft, nc.clone(), e.hidden);
            if to.edges.len() > before
                && let (Some(c), Some(n)) = (&e.curve, &nc)
                && !c.is_empty()
                && let Some(sp) = from.splines.get(c)
            {
                spl.push((n.clone(), sp.clone()));
            }
        }
        for (nc, sp) in spl {
            to.splines.set(nc, sp);
        }
        let key = |loops: &[Vec<f64>]| -> String {
            loops
                .iter()
                .map(|l| {
                    let mut s = l.clone();
                    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    s.iter().map(|x| js::num_str(*x)).collect::<Vec<_>>().join(",")
                })
                .collect::<Vec<_>>()
                .join("|")
        };
        let have: HashSet<String> = to.faces.values().map(|f| key(&f.loops)).collect();
        for f in from.faces.values() {
            let loops: Vec<Vec<f64>> = f.loops.iter().map(|l| l.iter().map(|&v| cv(to, v)).collect()).collect();
            if !have.contains(&key(&loops)) {
                f_add(to, loops, f.color.clone(), None, f.hidden);
            }
        }
    }
    if depth > 16 {
        return;
    }
    for inst in from.insts.values() {
        if inst.def == pic {
            continue;
        }
        let src = m.def(&inst.def).cloned();
        let plain = src.as_ref().is_none_or(|s| s.mesh.is_some());
        if plain {
            if let Some(to) = m.defs.get_mut(to_id) {
                let id = place(to, &inst.def, &inst.m);
                if let Some(slot) = to.insts.get_mut(id) {
                    *slot = inst.clone();
                }
            }
            continue;
        }
        let Some(src) = src else { continue };
        if src.kind == "component" {
            // a component stays the same component
            let same = m.def(to_id).is_some_and(|t| t.insts.values().any(|i| i.def == inst.def && i.m == inst.m));
            if !same && let Some(to) = m.defs.get_mut(to_id) {
                let id = place(to, &inst.def, &inst.m);
                if let Some(slot) = to.insts.get_mut(id) {
                    *slot = inst.clone();
                }
            }
            continue;
        }
        let nd = m.new_def("group", Some(&src.name));
        copy_drawing(m, &inst.def, pic, &nd, depth + 1);
        if let Some(to) = m.defs.get_mut(to_id) {
            let id = place(to, &nd, &inst.m);
            if let Some(slot) = to.insts.get_mut(id) {
                let mut i = inst.clone();
                i.def = nd.clone();
                *slot = i;
            }
        }
    }
}

/// `clearDrawing(m, def, pic)`: take the person's drawing out of a frame group; the picture stays.
pub fn clear_drawing(m: &mut Model, def_id: &str, pic: &str) {
    if let Some(d) = m.defs.get_mut(def_id) {
        d.faces.clear();
        d.edges.clear();
        d.verts.clear();
        d.splines.clear();
        d.ek = None;
        let gone: Vec<f64> = d.insts.iter().filter(|(_, i)| i.def != pic).map(|(k, _)| k).collect();
        for k in gone {
            d.insts.delete(k);
        }
    }
    m.purge();
}

/// What `videoPlan` gives: the frame rate, how many times each frame is shown, and the length in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoPlan {
    pub fps: f64,
    pub counts: Vec<f64>,
    pub seconds: f64,
}
/// `videoPlan(delays)`: constant frame rate for a video from delays that differ: the step is the largest that fits them all (not under 20 ms, 50 a
/// second), each frame repeated to its place in time.
pub fn video_plan(delays: &[f64]) -> VideoPlan {
    fn gcd(a: f64, b: f64) -> f64 {
        if b != 0.0 && !b.is_nan() { gcd(b, a % b) } else { a }
    }
    let g = delays.iter().fold(0.0, |a, d| gcd(a, js::round(d / 10.0) * 10.0));
    let step = js::max(20.0, if g != 0.0 && !g.is_nan() { g } else { 100.0 });
    let (mut t, mut done) = (0.0, 0.0);
    let counts: Vec<f64> = delays
        .iter()
        .map(|d| {
            t += d;
            let k = js::max(1.0, js::round(t / step) - done);
            done += k;
            k
        })
        .collect();
    VideoPlan { fps: 1000.0 / step, counts, seconds: (done * step) / 1000.0 }
}

/// `onionOpacity(strength, dist)`: onion opacity of a frame `dist` away (1 = next to the current one): the strength, falling with distance.
pub fn onion_opacity(strength: f64, dist: f64) -> f64 {
    js::max(0.04, strength / dist)
}
