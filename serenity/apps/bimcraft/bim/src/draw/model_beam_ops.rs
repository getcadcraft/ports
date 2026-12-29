//! model-beams.js (BimCraft 0.17.0): beams drawn on the plan (0.12 FX.478), read and written. The pure parts (true length, arc points, the cut-piece
//! text, the project's cut switch) are `crate::model_beams`; this is the part that reads and writes the model.
//!
//! A beam is IfcBeam (IFC4 .BEAM.) contained in its level, placed at its start, its local X along the beam. Body = its cross-section (a rectangle,
//! a steel section's or a drawn profile) extruded along the beam; the top of the section is at the beam's top height. Axis = the line along the top
//! centre. Defined by an IfcBeamType (cardinal point 8, top centre); Pset_BeamCommon, Qto_BeamBaseQuantities and CadCraft_Beam. MW.271: cut back at
//! columns (CadCraft_BeamCuts on the project); MW.419: curved beams; MW.1083: sloped beams; MW.1227: blockouts (one IfcOpeningElement each);
//! MW.1794: a beam system's beams are parts of its assembly.
//!
//! The follow-up steps of model-ops.js `op()` (what runs after a change) are the host's: [`crate::draw::wall_ops::op`] and its `Follow` steps.

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::beam_blockouts::{
    BeamFrame, Blockout, ColumnBox, Sec, blockout_boxes, blockouts_from_text, blockouts_text, clean_blockouts, column_clear, removed_volume,
};
use crate::beam_cuts::{Column as CutColumn, beam_pieces};
use crate::draw::levels::{Level, read_levels};
use crate::draw::model_columns::{Column, read_columns};
use crate::draw::struct_types::{
    MATERIALS, MemberIn, MemberSpec, find_section, member_profiles, member_spec, profile_def, profile_key, section_loops, set_typing_spec,
    set_weight,
};
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::wall_outlines::{arc_length, arc_of};
use crate::draw::writer::{QRow, Row, W, key_err, round_d, round6, row};
use crate::model_beams::{beam_arc_points, beam_true_len, is_cut, pieces_text};
use crate::wapi::{JV, P};

pub const BEAM_PSET: &str = "CadCraft_Beam";
pub const SYSTEM_PSET: &str = "CadCraft_BeamSystem";
pub const MEMBER_PSET: &str = "CadCraft_BeamSystemMember";
pub const BLOCKOUT_PSET: &str = "CadCraft_BeamBlockout";
pub const KEPT_OPENING_PSET: &str = "CadCraft_KeptOpening";
pub const CUTS_PSET: &str = "CadCraft_BeamCuts";
pub const BEAM_SLOPE_MAX: f64 = 45.0;
type Pt = [f64; 2];

/// `BULGE_MAX` of model-arcs.js: tan(270° / 4)
pub fn bulge_max() -> f64 {
    (270.0 / 4.0 * std::f64::consts::PI / 180.0).tan()
}

/// A beam as `readBeams` returns it and `writeBeam` takes it (`BEAM_DEFAULTS` is [`Beam::default`])
#[derive(Clone, Debug, PartialEq)]
pub struct Beam {
    pub id: Option<Id>,
    pub guid: Option<String>,
    pub storey: Option<Id>,
    pub a: Pt,
    pub b: Pt,
    pub shape: String,
    pub profile_id: String,
    pub width: f64,
    pub depth: f64,
    pub section: String,
    pub material: String,
    pub top_level: String,
    pub top_offset: f64,
    pub height: f64,
    pub type_name: String,
    pub cut_a: String,
    pub cut_b: String,
    pub bulge: f64,
    pub blockouts: Vec<Blockout>,
    pub system_part: bool,
    pub chord: f64,
    pub len: f64,
    pub pieces: Vec<[f64; 2]>,
    pub net_len: f64,
    /// the top used (from the level)
    pub top: f64,
    pub end_rise: f64,
    pub top_b: f64,
    pub true_len: f64,
    /// a beam system's beam: not contained in the level (write only)
    pub part: bool,
}
impl Default for Beam {
    fn default() -> Self {
        Beam {
            id: None,
            guid: None,
            storey: None,
            a: [0.0, 0.0],
            b: [0.0, 0.0],
            shape: "rect".into(),
            profile_id: String::new(),
            width: 300.0,
            depth: 500.0,
            section: "W12X26".into(),
            material: "concrete".into(),
            top_level: String::new(),
            top_offset: 0.0,
            height: 3000.0,
            type_name: String::new(),
            cut_a: String::new(),
            cut_b: String::new(),
            bulge: 0.0,
            blockouts: Vec::new(),
            system_part: false,
            chord: 0.0,
            len: 0.0,
            pieces: Vec::new(),
            net_len: 0.0,
            top: 0.0,
            end_rise: 0.0,
            top_b: 0.0,
            true_len: 0.0,
            part: false,
        }
    }
}
/// What a change or a placement overrides (a key the caller left out stays)
#[derive(Clone, Debug, Default)]
pub struct BeamChange {
    pub a: Option<Pt>,
    pub b: Option<Pt>,
    pub shape: Option<String>,
    pub profile_id: Option<String>,
    pub width: Option<f64>,
    pub depth: Option<f64>,
    pub section: Option<String>,
    pub material: Option<String>,
    pub top_level: Option<String>,
    pub top_offset: Option<f64>,
    pub height: Option<f64>,
    pub bulge: Option<f64>,
    pub end_rise: Option<f64>,
    pub cut_a: Option<String>,
    pub cut_b: Option<String>,
    /// raw blockouts (changeBeam checks them)
    pub blockouts: Option<J>,
}
impl Beam {
    /// `{ ...b, ...ch }` (without the blockouts, which `changeBeam` cleans)
    pub fn with(&self, ch: &BeamChange) -> Beam {
        let mut c = self.clone();
        macro_rules! set {
            ($f:ident) => {
                if let Some(v) = &ch.$f {
                    c.$f = v.clone();
                }
            };
        }
        set!(a);
        set!(b);
        set!(shape);
        set!(profile_id);
        set!(width);
        set!(depth);
        set!(section);
        set!(material);
        set!(top_level);
        set!(top_offset);
        set!(height);
        set!(bulge);
        set!(end_rise);
        set!(cut_a);
        set!(cut_b);
        c
    }
}
fn end_of(v: Option<&P>) -> String {
    match v {
        Some(x @ P::Str(_)) if matches!(x.string().as_str(), "on" | "off") => x.string(),
        _ => String::new(),
    }
}
fn end_str(v: &str) -> &str {
    if v == "on" || v == "off" { v } else { "" }
}
fn is_true(p: Option<&P>) -> bool {
    match p {
        Some(P::Bool(b)) => *b,
        None | Some(P::Undef | P::Null) => false,
        Some(x) => matches!(crate::js::lower(&x.string()).as_str(), "t" | ".t" | "t." | ".t." | "true"),
    }
}
fn num0(p: Option<&P>) -> f64 {
    let n = p.map_or(f64::NAN, P::number);
    if n.is_nan() || n == 0.0 { 0.0 } else { n }
}
fn text_or(p: Option<&P>) -> String {
    match p {
        Some(x) if x.truthy() => x.string(),
        _ => String::new(),
    }
}
fn is_str(p: Option<&P>, s: &str) -> bool {
    p.is_some_and(|x| matches!(x, P::Str(_)) && x.string() == s)
}
fn project_id(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}
/// `readBeamCuts(w)` → (cut, gap)
pub fn read_beam_cuts_w(w: &mut W<'_>) -> R<(bool, f64)> {
    let ps = match project_id(w) {
        Some(p) => w.read_pset(p, CUTS_PSET)?,
        None => None,
    };
    Ok(match ps {
        None => (false, 0.0),
        Some(p) => (is_true(p.get("Cut")), crate::js::max(0.0, num0(p.get("Gap")) * w.unit_mm)),
    })
}
/// `setBeamCuts({ cut, gap })` inside an open writer
pub fn set_beam_cuts_in(w: &mut W<'_>, cut: Option<bool>, gap: Option<f64>) -> R<()> {
    let cur = read_beam_cuts_w(w)?;
    let next = (cut.unwrap_or(cur.0), gap.unwrap_or(cur.1));
    if !(next.1 >= 0.0 && next.1 <= 1000.0) {
        return Err(key_err("struct.err.beam.gap"));
    }
    let Some(p) = project_id(w) else { return Err(JsErr("TypeError: no project".into())) };
    let gap = round6(w.u(next.1));
    w.upsert_pset(p, CUTS_PSET, &[row("Cut", "IFCBOOLEAN", P::Bool(next.0)), row("Gap", "IFCLENGTHMEASURE", P::Num(gap))])?;
    Ok(())
}
/// `setBeamCuts` as an op
pub fn set_beam_cuts(w: &mut W<'_>, ctx: &mut Ctx<'_>, cut: Option<bool>, gap: Option<f64>) -> R<()> {
    op(w, ctx, |w, _| set_beam_cuts_in(w, cut, gap))
}
fn angle_k(w: &mut W<'_>) -> f64 {
    let mut k = 1.0;
    for id in w.ids("IFCCONVERSIONBASEDUNIT") {
        let Ok(Some(u)) = w.line(id) else { continue };
        if u.a("UnitType").val().string() == "PLANEANGLEUNIT" && crate::js::lower(&u.a("Name").val().string()).contains("deg") {
            k = 180.0 / std::f64::consts::PI;
        }
    }
    k
}
/// What `columnsAt` gives: a column as beam-cuts.js takes it, with its guid
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnAt {
    pub guid: Option<String>,
    pub at: Pt,
    pub angle: f64,
    pub round: bool,
    pub width: f64,
    pub depth: f64,
}
fn first_truthy(v: &[Option<f64>], last: f64) -> f64 {
    for x in v.iter().flatten() {
        if *x != 0.0 && !x.is_nan() {
            return *x;
        }
    }
    last
}
fn elev(levels: &[Level], id: Option<Id>) -> f64 {
    levels.iter().find(|l| id.is_some_and(|i| id_key(i) == id_key(l.id))).map_or(0.0, |l| l.elevation)
}
fn member_in(b: &Beam) -> MemberIn {
    MemberIn {
        shape: b.shape.clone(),
        width: b.width,
        depth: b.depth,
        section: b.section.clone(),
        material: b.material.clone(),
        profile_id: b.profile_id.clone(),
    }
}
/// `columnsAt(w, beam, columns, levels)`: the columns whose height overlaps the beam's depth, as beam-cuts.js takes them
pub fn columns_at(w: &mut W<'_>, beam: &Beam, columns: &[Column], levels: &[Level]) -> Vec<ColumnAt> {
    let top = elev(levels, beam.storey) + beam.top;
    let depth = member_spec(&member_in(beam), Some(w)).map_or(beam.depth, |s| s.depth);
    columns
        .iter()
        .filter(|c| {
            elev(levels, c.storey) + if c.base_offset == 0.0 || c.base_offset.is_nan() { 0.0 } else { c.base_offset } < top - 1.0
                && elev(levels, c.storey) + c.h > top - depth + 1.0
        })
        .map(|c| {
            let sec = if c.shape == "steel" { find_section(&c.section) } else { None };
            let (b, bf, dd, h, d) = sec.map_or((None, None, None, None, None), |s| (s.b, s.bf, s.dd, s.h, s.d));
            ColumnAt {
                guid: c.guid.clone(),
                at: c.at,
                angle: c.angle,
                round: c.shape == "round",
                width: first_truthy(&[b, bf, dd], c.width),
                depth: first_truthy(&[h, d, dd], c.depth),
            }
        })
        .collect()
}
/// `sectionOf(spec)`: the section as blockouts take it
pub fn section_of(spec: &MemberSpec) -> Sec {
    Sec { width: spec.width, depth: spec.depth, loops: section_loops(spec) }
}
fn depth_of(w: &mut W<'_>, b: &Beam) -> f64 {
    member_spec(&member_in(b), Some(w)).map_or(b.depth, |s| s.depth)
}
/// `blockoutVolume(w, b)`: mm³ the beam's blockouts take out of its stretches (0 when it has none)
pub fn blockout_volume(w: &mut W<'_>, b: &Beam) -> f64 {
    if b.blockouts.is_empty() {
        return 0.0;
    }
    let Ok(spec) = member_spec(&member_in(b), Some(w)) else { return 0.0 };
    let frame = BeamFrame { len: b.len, bulge: b.bulge, end_rise: b.end_rise };
    removed_volume(&frame, &b.blockouts, &section_of(&spec), Some(&b.pieces))
}
fn pieces_for(w: &mut W<'_>, b: &Beam, top: f64, cuts: (bool, f64), columns: &[Column], levels: &[Level]) -> Vec<[f64; 2]> {
    let probe = Beam { top, ..b.clone() };
    let depth = depth_of(w, b);
    let cols: Vec<CutColumn> = columns_at(w, &probe, columns, levels)
        .into_iter()
        .filter(|c| {
            b.blockouts.is_empty()
                || !column_clear(
                    b.a,
                    b.b,
                    &ColumnBox { round: c.round, at: c.at, width: c.width, depth: c.depth, angle: c.angle },
                    &b.blockouts,
                    depth,
                )
        })
        .map(|c| CutColumn {
            at: c.at,
            shape: if c.round { "round".into() } else { "rect".into() },
            width: c.width,
            depth: c.depth,
            angle: c.angle,
        })
        .collect();
    beam_pieces(b.a, b.b, &cols, cuts.0, cuts.1, end_str(&b.cut_a), end_str(&b.cut_b))
}
/// `topOf(levels, b)`: the beam's top above its own level: the level above (+ offset), else its fixed height
pub fn top_of(levels: &[Level], b: &Beam) -> f64 {
    let me = levels.iter().find(|l| b.storey.is_some_and(|s| id_key(s) == id_key(l.id)));
    let top = if b.top_level.is_empty() { None } else { levels.iter().find(|l| l.guid.as_deref() == Some(b.top_level.as_str())) };
    let off = if b.top_offset == 0.0 || b.top_offset.is_nan() { 0.0 } else { b.top_offset };
    if let (Some(me), Some(top)) = (me, top)
        && top.elevation > me.elevation
    {
        return top.elevation - me.elevation + off;
    }
    (if b.height.is_finite() { b.height } else { 3000.0 }) + if b.top_level.is_empty() { off } else { 0.0 }
}
fn blockouts_json(l: &[Blockout]) -> J {
    use crate::jsv::jnum;
    J::Array(l.iter().map(|b| json!({"along": jnum(b.along), "length": jnum(b.length), "width": jnum(b.width), "depth": jnum(b.depth), "across": jnum(b.across), "down": jnum(b.down)})).collect())
}
/// `readBeams(w, storey)`: the beams of the file (all, or one level's)
pub fn read_beams(w: &mut W<'_>, storey: Option<Id>) -> R<Vec<Beam>> {
    let mut out = Vec::new();
    let list = w.ids("IFCBEAM");
    let so = w.storey_of()?;
    let levels = read_levels(w)?;
    let mut parts: Option<std::collections::HashMap<u64, Id>> = None;
    let mm = w.unit_mm;
    for id in list {
        let Some(ps) = w.read_pset(id, BEAM_PSET)? else { continue };
        let mut st = so.get(&id_key(id)).copied();
        if st.is_none() && w.read_pset(id, MEMBER_PSET)?.is_some() {
            if parts.is_none() {
                let mut m = std::collections::HashMap::new();
                for rid in w.ids("IFCRELAGGREGATES") {
                    let r = w.must(rid)?;
                    let Some(s) = r.a("RelatingObject").href().and_then(|o| so.get(&id_key(o)).copied()) else { continue };
                    for h in r.a("RelatedObjects").hrefs() {
                        m.insert(id_key(h), s);
                    }
                }
                parts = Some(m);
            }
            st = parts.as_ref().and_then(|m| m.get(&id_key(id)).copied());
        }
        if let Some(want) = storey
            && st.is_none_or(|s| id_key(s) != id_key(want))
        {
            continue;
        }
        let u = |k: &str| num0(ps.get(k)) * mm;
        let line = w.must(id)?;
        let mut b = Beam {
            id: Some(id),
            guid: line.a("GlobalId").val_str(),
            storey: st,
            a: [u("AX"), u("AY")],
            b: [u("BX"), u("BY")],
            shape: if is_str(ps.get("Shape"), "steel") {
                "steel"
            } else if is_str(ps.get("Shape"), "profile") {
                "profile"
            } else {
                "rect"
            }
            .into(),
            profile_id: text_or(ps.get("ProfileId")),
            width: u("Width"),
            depth: u("Depth"),
            section: text_or(ps.get("Section")),
            material: match ps.get("Material") {
                Some(m @ P::Str(_)) if MATERIALS.contains(&m.string().as_str()) => m.string(),
                _ => "concrete".into(),
            },
            top_level: text_or(ps.get("TopLevel")),
            top_offset: u("TopOffset"),
            height: u("Height"),
            type_name: w.read_pset(id, "Pset_BeamCommon")?.map(|p| text_or(p.get("Reference"))).unwrap_or_default(),
            cut_a: end_of(ps.get("CutA")),
            cut_b: end_of(ps.get("CutB")),
            bulge: num0(ps.get("Bulge")),
            blockouts: blockouts_from_text(&text_or(ps.get("Blockouts")), mm),
            system_part: w.read_pset(id, MEMBER_PSET)?.is_some(),
            ..Beam::default()
        };
        b.chord = cc_io_ifc::jsmath::hypot2(b.b[0] - b.a[0], b.b[1] - b.a[1]);
        b.len = arc_length(b.a, b.b, b.bulge);
        let cut: Vec<[f64; 2]> = text_or(ps.get("CutPieces"))
            .split(';')
            .map(|p| p.split(':').map(|v| crate::js::str_num(v) * mm).collect::<Vec<_>>())
            .filter(|p| p.len() == 2 && p.iter().all(|v| v.is_finite()))
            .map(|p| [p[0], p[1]])
            .collect();
        b.pieces = if cut.is_empty() { vec![[0.0, b.len]] } else { cut };
        b.net_len = b.pieces.iter().fold(0.0, |s, p| s + p[1]);
        b.top = top_of(&levels, &b);
        b.end_rise = u("EndRise");
        b.top_b = b.top + b.end_rise;
        b.true_len = beam_true_len(b.len, b.end_rise);
        if b.end_rise != 0.0 && !b.end_rise.is_nan() {
            b.pieces = vec![[0.0, b.len]];
            b.net_len = b.true_len;
        }
        out.push(b);
    }
    Ok(out)
}
fn truthy_num(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}
/// `writeBeam(w, b)`: a beam's placement, shape, quantities and sets (a new one when b.id is None) → its id
pub fn write_beam(w: &mut W<'_>, b: &Beam) -> R<Id> {
    let spec = member_spec(&member_in(b), Some(w))?;
    if !(spec.width >= 10.0) || !(spec.depth >= 10.0) {
        return Err(key_err("struct.err.beam.size"));
    }
    let bulge = if b.bulge.is_nan() { 0.0 } else { b.bulge };
    if !bulge.is_finite() || bulge.abs() > bulge_max() + 1e-9 {
        return Err(key_err("struct.err.beam.arc"));
    }
    let arc = arc_of(b.a, b.b, bulge);
    let len = arc_length(b.a, b.b, bulge);
    if !(len >= 100.0) {
        return Err(key_err("struct.err.beam.short"));
    }
    if arc.as_ref().is_some_and(|k| k.r < spec.width / 2.0) {
        return Err(key_err("struct.err.beam.radius"));
    }
    let rise = if b.end_rise.is_nan() { 0.0 } else { b.end_rise };
    if !rise.is_finite() {
        return Err(key_err("struct.err.beam.slope"));
    }
    if truthy_num(rise) && arc.is_some() {
        return Err(key_err("struct.err.beam.slopearc"));
    }
    if truthy_num(rise) && rise.atan2(len).abs() * 180.0 / std::f64::consts::PI > BEAM_SLOPE_MAX + 1e-9 {
        return Err(key_err("struct.err.beam.slope"));
    }
    let tlen = beam_true_len(len, rise);
    let top = top_of(&read_levels(w)?, b);
    let frame = BeamFrame { len, bulge, end_rise: rise };
    let sec = section_of(&spec);
    let holes = clean_blockouts(Some(&blockouts_json(&b.blockouts)), &frame, &sec, Some(&[]))?;
    let ang = (b.b[1] - b.a[1]).atan2(b.b[0] - b.a[0]) * 180.0 / std::f64::consts::PI;
    let storey = b.storey.ok_or_else(|| JsErr("TypeError: Cannot read properties of undefined (reading 'ObjectPlacement')".into()))?;
    let st_place = w.must(storey)?.a("ObjectPlacement").href();
    let id = match b.id {
        None => {
            let guid = match b.guid.as_deref().filter(|g| !g.is_empty()) {
                Some(g) => JV::s(g),
                None => w.guid(),
            };
            let oh = w.owner_history();
            let name = w.l("Beam");
            let lp = w.place_at(st_place, b.a[0], b.a[1], 0.0, ang)?;
            let mut args = vec![guid, oh, name, JV::Null, JV::Null, JV::H(lp), JV::Null, JV::Null];
            if w.v4 {
                args.push(JV::e("BEAM"));
            }
            let id = w.make("IFCBEAM", args)?;
            if !b.part {
                w.contain(id, storey)?;
            }
            id
        }
        Some(id) => {
            if let Some(lp) = w.must(id)?.a("ObjectPlacement").href() {
                w.move_placement(lp, b.a[0], b.a[1], 0.0, ang)?;
            }
            id
        }
    };
    // the section stands in a frame whose Z runs along the beam: the profile's X is across it, its Y is up
    let pieces: Vec<[f64; 2]> = if arc.is_some() || truthy_num(rise) {
        vec![[0.0, len]]
    } else {
        let cuts = read_beam_cuts_w(w)?;
        let cols = read_columns(w, None)?;
        let lv = read_levels(w)?;
        pieces_for(w, b, top, cuts, &cols, &lv)
    };
    let net = if truthy_num(rise) { tlen } else { pieces.iter().fold(0.0, |s, p| s + p[1]) };
    let (c0, s0) = (ang.to_radians().cos(), ang.to_radians().sin());
    let loc = |p: Pt| -> Pt {
        let (dx, dy) = (p[0] - b.a[0], p[1] - b.a[1]);
        [dx * c0 + dy * s0, -dx * s0 + dy * c0]
    };
    let way: Vec<Pt> =
        if arc.is_some() { beam_arc_points(b.a, b.b, bulge).into_iter().map(loc).collect() } else { vec![[0.0, 0.0], [len, 0.0]] };
    let prof = profile_def(w, &spec)?;
    let mut body: Vec<Id> = Vec::new();
    if arc.is_some() {
        for i in 1..way.len() {
            let (p, q) = (way[i - 1], way[i]);
            let l = cc_io_ifc::jsmath::hypot2(q[0] - p[0], q[1] - p[1]);
            let fr = w.axis_frame(
                [p[0], p[1], top - spec.depth / 2.0],
                [(q[0] - p[0]) / l, (q[1] - p[1]) / l, 0.0],
                [-(q[1] - p[1]) / l, (q[0] - p[0]) / l, 0.0],
            )?;
            body.push(w.extrude_at(prof, fr, l, [0.0, 0.0, 1.0])?);
        }
    } else if truthy_num(rise) {
        let pd = profile_def(w, &spec)?;
        let o = [if tlen == 0.0 { 0.0 } else { (rise / tlen) * spec.depth / 2.0 }, 0.0, top - (len / tlen) * spec.depth / 2.0];
        let fr = w.axis_frame(o, [len / tlen, 0.0, rise / tlen], [0.0, 1.0, 0.0])?;
        body.push(w.extrude_at(pd, fr, tlen, [0.0, 0.0, 1.0])?);
    } else {
        for [from, l] in &pieces {
            let pd = profile_def(w, &spec)?;
            let fr = w.axis_frame([*from, 0.0, top - spec.depth / 2.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])?;
            body.push(w.extrude_at(pd, fr, *l, [0.0, 0.0, 1.0])?);
        }
    }
    let r_body = w.rep("body", "Body", "SweptSolid", &body)?;
    let axis_pts: Vec<[f64; 3]> =
        way.iter().enumerate().map(|(i, p)| [p[0], p[1], top + if truthy_num(rise) && i > 0 { rise } else { 0.0 }]).collect();
    let pl = w.polyline3(&axis_pts)?;
    let r_axis = w.rep("axis", "Axis", "Curve3D", &[pl])?;
    w.set_shape(id, &[r_body, r_axis])?;
    write_blockouts(w, id, b.id.is_some(), &frame, &holes, &spec, top)?;
    if b.id.is_some() {
        follow_kept_openings(w, id, top)?;
    }
    set_typing_spec(w, id, "IFCBEAMTYPE", "BEAM", &spec.name, Some(&spec), &spec.material, 8.0)?;
    let k = angle_k(w);
    let slope = if truthy_num(rise) { round_d(rise.atan2(len) * k, 9) } else { 0.0 };
    w.upsert_pset(
        id,
        "Pset_BeamCommon",
        &[
            row("Reference", "IFCIDENTIFIER", P::s(&spec.name)),
            row("Span", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(len)))),
            row("Slope", "IFCPLANEANGLEMEASURE", P::Num(slope)),
            row("IsExternal", "IFCBOOLEAN", P::Bool(false)),
            row("LoadBearing", "IFCBOOLEAN", P::Bool(true)),
        ],
    )?;
    let vol = spec.area * net - if holes.is_empty() { 0.0 } else { removed_volume(&frame, &holes, &sec, Some(&pieces)) };
    let q = |n: &str, k: &'static str, v: f64| -> QRow { (n.to_string(), k, v) };
    w.upsert_qto(
        id,
        "Qto_BeamBaseQuantities",
        &[q("Length", "length", net), q("CrossSectionArea", "area", spec.area), q("NetVolume", "volume", vol)],
    )?;
    if spec.mass > 0.0 {
        set_weight(w, id, "Qto_BeamBaseQuantities", spec.mass * (if holes.is_empty() { net } else { vol / spec.area }) / 1000.0)?;
    }
    let had = w.read_pset(id, BEAM_PSET)?;
    let had_has = |k: &str| had.as_ref().and_then(|p| p.get(k)).is_some_and(P::truthy);
    let uu = |w: &W<'_>, mm: f64| P::Num(round6(w.u(mm)));
    let mut rows: Vec<Row> = vec![row("Shape", "IFCLABEL", P::s(&spec.shape))];
    if let Some(p) = &spec.profile {
        rows.push(row("ProfileId", "IFCLABEL", P::s(&spec.profile_id)));
        rows.push(row("ProfileKey", "IFCTEXT", P::s(&profile_key(p))));
    }
    rows.push(row("Width", "IFCLENGTHMEASURE", uu(w, spec.width)));
    rows.push(row("Depth", "IFCLENGTHMEASURE", uu(w, spec.depth)));
    rows.push(row("Section", "IFCLABEL", P::s(&spec.section)));
    rows.push(row("Material", "IFCLABEL", P::s(&spec.material)));
    if truthy_num(rise) || had_has("EndRise") {
        rows.push(row("EndRise", "IFCLENGTHMEASURE", uu(w, rise)));
    }
    if truthy_num(bulge) || had_has("Bulge") {
        rows.push(row("Bulge", "IFCREAL", P::Num(round_d(bulge, 9))));
    }
    rows.push(row("AX", "IFCLENGTHMEASURE", uu(w, b.a[0])));
    rows.push(row("AY", "IFCLENGTHMEASURE", uu(w, b.a[1])));
    rows.push(row("BX", "IFCLENGTHMEASURE", uu(w, b.b[0])));
    rows.push(row("BY", "IFCLENGTHMEASURE", uu(w, b.b[1])));
    if !end_str(&b.cut_a).is_empty() || had_has("CutA") {
        rows.push(row("CutA", "IFCLABEL", P::s(end_str(&b.cut_a))));
    }
    if !end_str(&b.cut_b).is_empty() || had_has("CutB") {
        rows.push(row("CutB", "IFCLABEL", P::s(end_str(&b.cut_b))));
    }
    if is_cut(&pieces, len) || had_has("CutPieces") {
        let uf = |v: f64| w.u(v);
        rows.push(row("CutPieces", "IFCTEXT", P::s(&pieces_text(&uf, &pieces, len))));
    }
    if !holes.is_empty() || had_has("Blockouts") {
        let uf = |v: f64| round6(w.u(v));
        rows.push(row("Blockouts", "IFCTEXT", P::s(&blockouts_text(&holes, &uf))));
    }
    rows.push(row("TopLevel", "IFCLABEL", P::s(&b.top_level)));
    rows.push(row("TopOffset", "IFCLENGTHMEASURE", uu(w, if truthy_num(b.top_offset) { b.top_offset } else { 0.0 })));
    rows.push(row("Height", "IFCLENGTHMEASURE", uu(w, if b.height.is_finite() { b.height } else { top })));
    rows.push(row("UsedTop", "IFCLENGTHMEASURE", uu(w, top)));
    w.upsert_pset(id, BEAM_PSET, &rows)?;
    Ok(id)
}
/// `writeBlockouts(w, id, existed, beam, holes, spec, top)` (MW.1227): the beam's opening elements made again from its list (the old ones go first)
fn write_blockouts(w: &mut W<'_>, id: Id, existed: bool, beam: &BeamFrame, holes: &[Blockout], spec: &MemberSpec, top: f64) -> R<()> {
    if existed {
        let voids = w.host_index()?.voids.get(&id_key(id)).cloned().unwrap_or_default();
        let mut old = Vec::new();
        for o in voids {
            if w.read_pset(o, BLOCKOUT_PSET)?.is_some() {
                old.push(o);
            }
        }
        if !old.is_empty() {
            w.drop_product(&old)?;
        }
    }
    if holes.is_empty() {
        return Ok(());
    }
    let host = w.must(id)?.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: no placement".into()))?;
    for (i, bx) in blockout_boxes(beam, holes, &section_of(spec)).iter().enumerate() {
        let Some(bx) = bx else { continue };
        let fr = w.axis_frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])?;
        let lp = w.make("IFCLOCALPLACEMENT", vec![JV::H(host), JV::H(fr)])?;
        let guid = w.guid();
        let oh = w.owner_history();
        let name = w.l("Blockout");
        let mut args = vec![guid, oh, name, JV::Null, JV::Null, JV::H(lp), JV::Null, JV::Null];
        if w.v4 {
            args.push(JV::e("OPENING"));
        }
        let oid = w.make("IFCOPENINGELEMENT", args)?;
        let prof = w.profile(&[[bx.x[0], bx.y[0]], [bx.x[1], bx.y[0]], [bx.x[1], bx.y[1]], [bx.x[0], bx.y[1]]], None)?;
        let ex = w.extrude(prof, top + bx.z[0], bx.z[1] - bx.z[0])?;
        let rp = w.rep("body", "Body", "SweptSolid", &[ex])?;
        w.set_shape(oid, &[rp])?;
        let g2 = w.guid();
        let oh2 = w.owner_history();
        w.make("IFCRELVOIDSELEMENT", vec![g2, oh2, JV::Null, JV::Null, JV::H(id), JV::H(oid)])?;
        let width = round6(w.u(holes[i].width));
        w.upsert_pset(
            oid,
            BLOCKOUT_PSET,
            &[row("Index", "IFCINTEGER", P::Num(i as f64)), row("Width", "IFCLENGTHMEASURE", P::Num(width))],
        )?;
    }
    Ok(())
}
/// `followKeptOpenings(w, id, top)`: holes an imported beam kept when it was made editable move up and down with its top
fn follow_kept_openings(w: &mut W<'_>, id: Id, top: f64) -> R<()> {
    let voids = w.host_index()?.voids.get(&id_key(id)).cloned().unwrap_or_default();
    for oid in voids {
        let was = w.read_pset(oid, KEPT_OPENING_PSET)?.and_then(|p| p.get("Top").map(P::number)).unwrap_or(f64::NAN) * w.unit_mm;
        let dz = top - was;
        if !(dz.abs() > 0.01) {
            continue;
        }
        let Some(lpid) = w.must(oid)?.a("ObjectPlacement").href() else { return Err(JsErr("TypeError: no placement".into())) };
        let mut lp = w.touch(lpid)?;
        let Some(axid) = lp.a("RelativePlacement").href() else { return Err(JsErr("TypeError: no axis".into())) };
        let axis = w.must(axid)?;
        let loc = axis.a("Location").href().ok_or_else(|| JsErr("TypeError: no location".into()))?;
        let coords: Vec<f64> = match w.must(loc)?.a("Coordinates") {
            JV::L(v) => v.iter().map(|c| c.val().number()).collect(),
            _ => Vec::new(),
        };
        let (x, y, z) = (
            coords.first().copied().unwrap_or(f64::NAN),
            coords.get(1).copied().unwrap_or(f64::NAN),
            coords.get(2).copied().unwrap_or(f64::NAN),
        );
        let pt = w.point3(x, y, round6(z + w.u(dz)))?;
        let a_dir = axis.a("Axis").href().map_or(JV::Null, JV::H);
        let r_dir = axis.a("RefDirection").href().map_or(JV::Null, JV::H);
        let na = w.make("IFCAXIS2PLACEMENT3D", vec![JV::H(pt), a_dir, r_dir])?;
        lp.set("RelativePlacement", JV::H(na));
        w.write(&mut lp)?;
        let t = round6(w.u(top));
        w.upsert_pset(oid, KEPT_OPENING_PSET, &[row("Top", "IFCLENGTHMEASURE", P::Num(t))])?;
    }
    Ok(())
}
/// `remakeBeam(w, b)` (MW.244): a beam made again with other settings inside a writer
pub fn remake_beam(w: &mut W<'_>, b: &Beam) -> R<Id> {
    write_beam(w, b)
}
/// `writeBeamIn(w, b)` (FX.883): a new beam inside a writer; b.storey = the level's express id
pub fn write_beam_in(w: &mut W<'_>, b: &Beam) -> R<Id> {
    write_beam(w, &Beam { id: None, ..b.clone() })
}
/// One segment of `placeBeams`
#[derive(Clone, Debug, Default)]
pub struct BeamSeg {
    pub a: Pt,
    pub b: Pt,
    pub bulge: f64,
}
/// What `placeBeams` gives back
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    pub made: Vec<(String, Id)>,
}
/// `placeBeams({ storey, segs, ...spec })` inside an open writer (`guids`: the ones handed out before, kept across a redo)
pub fn place_beams_in(w: &mut W<'_>, storey: &str, spec: &BeamChange, segs: &[BeamSeg], guids: &mut Vec<String>) -> R<Placed> {
    let s = Beam::default().with(spec);
    let st = w.by_guid(storey)?.ok_or_else(|| key_err("model.err.nolevel"))?;
    let mut made = Vec::new();
    let mut out = Vec::new();
    for (i, g) in segs.iter().enumerate() {
        if guids.len() <= i {
            guids.push(w.guid().val_str().unwrap_or_default());
        }
        let guid = guids[i].clone();
        let mut b = s.clone();
        b.id = None;
        b.blockouts = Vec::new();
        b.guid = Some(guid.clone());
        b.storey = Some(st);
        b.a = g.a;
        b.b = g.b;
        b.bulge = if g.bulge.is_nan() { 0.0 } else { g.bulge };
        let id = write_beam(w, &b)?;
        made.push((guid, id));
        out.push(id);
    }
    Ok(Placed { id: out.first().copied(), ids: out, made })
}
/// `placeBeams` as an op
pub fn place_beams(w: &mut W<'_>, ctx: &mut Ctx<'_>, storey: &str, spec: &BeamChange, segs: &[BeamSeg]) -> R<Placed> {
    let mut guids = Vec::new();
    op(w, ctx, |w, _| place_beams_in(w, storey, spec, segs, &mut guids))
}
/// `changeBeam(guid, ch)` inside an open writer → the id
pub fn change_beam_in(w: &mut W<'_>, guid: &str, c: &BeamChange) -> R<Id> {
    let cur = read_beams(w, None)?.into_iter().find(|x| x.guid.as_deref() == Some(guid)).ok_or_else(|| key_err("model.err.gone"))?;
    let cur_id = cur.id.ok_or_else(|| JsErr("TypeError: no id".into()))?;
    if w.read_pset(cur_id, MEMBER_PSET)?.is_some() {
        return Err(key_err("struct.err.beamsystem.member"));
    }
    let mut props: Vec<&str> = Vec::new();
    if c.top_level.as_ref().is_some_and(|t| *t != cur.top_level) {
        props.push("topLevel");
    }
    if c.top_offset.is_some_and(|v| v.is_finite() && (v - cur.top_offset).abs() > 1e-6) {
        props.push("topOffset");
    }
    if c.height.is_some_and(|v| v.is_finite() && (v - cur.height).abs() > 1e-6) {
        props.push("height");
    }
    crate::pin_core::pin_guard_props(w, cur_id, &props)?;
    let mut next = cur.with(c);
    next.id = Some(cur_id);
    if let Some(raw) = &c.blockouts {
        // MW.1227: a new or changed blockout must cut something; the others stay as they are
        let k = |o: &J| crate::jsv::stringify(o);
        let had: Vec<String> = blockouts_json(&cur.blockouts).as_array().map(|a| a.iter().map(k).collect()).unwrap_or_default();
        let len = arc_length(next.a, next.b, if next.bulge.is_nan() { 0.0 } else { next.bulge });
        let check: Vec<usize> =
            raw.as_array().map_or(Vec::new(), |a| a.iter().enumerate().filter(|(_, o)| !had.contains(&k(o))).map(|(i, _)| i).collect());
        let frame = BeamFrame { len, bulge: next.bulge, end_rise: next.end_rise };
        let spec = member_spec(&member_in(&next), Some(w))?;
        next.blockouts = clean_blockouts(Some(raw), &frame, &section_of(&spec), Some(&check))?;
    }
    write_beam(w, &next)
}
/// `changeBeam` as an op
pub fn change_beam(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, c: &BeamChange) -> R<Id> {
    op(w, ctx, |w, _| change_beam_in(w, guid, c))
}
/// `removeBeams(guids)` inside an open writer
pub fn remove_beams_in(w: &mut W<'_>, guids: &[String]) -> R<()> {
    let list: Vec<Id> =
        read_beams(w, None)?.into_iter().filter(|x| x.guid.as_ref().is_some_and(|g| guids.contains(g))).filter_map(|x| x.id).collect();
    for id in &list {
        if w.read_pset(*id, MEMBER_PSET)?.is_some() {
            return Err(key_err("struct.err.beamsystem.member"));
        }
    }
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(())
}
/// `removeBeams` as an op
pub fn remove_beams(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<()> {
    op(w, ctx, |w, _| remove_beams_in(w, guids))
}
/// `syncBeams(w)`: beams whose top follows a level that moved are made again → how many
pub fn sync_beams(w: &mut W<'_>) -> R<usize> {
    let Ok(beams) = read_beams(w, None) else { return Ok(0) };
    let mut n = 0;
    let mut profiles = None;
    let mm = w.unit_mm;
    for b in &beams {
        let Some(id) = b.id else { continue };
        let ps = w.read_pset(id, BEAM_PSET)?;
        let used = ps.as_ref().and_then(|p| p.get("UsedTop")).map_or(f64::NAN, P::number) * mm;
        let mut changed = false;
        if b.shape == "profile" {
            if profiles.is_none() {
                profiles = Some(member_profiles(w)?);
            }
            let p = profiles.as_ref().and_then(|l: &Vec<crate::arch_profiles::Profile>| l.iter().find(|x| x.id == b.profile_id));
            changed = p.is_some_and(|p| profile_key(p) != text_or(ps.as_ref().and_then(|x| x.get("ProfileKey"))));
        }
        if changed || (used - b.top).abs() > 0.5 {
            write_beam(w, b)?;
            n += 1;
        }
    }
    Ok(n)
}
/// `syncBeamCuts(w)` (MW.271): beams whose cut no longer matches the columns and the project's setting are made again → how many
pub fn sync_beam_cuts(w: &mut W<'_>) -> R<usize> {
    let Ok(beams) = read_beams(w, None) else { return Ok(0) };
    if beams.is_empty() {
        return Ok(0);
    }
    let cuts = read_beam_cuts_w(w)?;
    let columns = read_columns(w, None)?;
    let levels = read_levels(w)?;
    let mut n = 0;
    for b in &beams {
        if truthy_num(b.bulge) || truthy_num(b.end_rise) {
            continue;
        }
        let want = pieces_for(w, b, b.top, cuts, &columns, &levels);
        let same =
            want.len() == b.pieces.len() && want.iter().zip(&b.pieces).all(|(p, q)| (p[0] - q[0]).abs() < 0.5 && (p[1] - q[1]).abs() < 0.5);
        if !same {
            write_beam(w, b)?;
            n += 1;
        }
    }
    Ok(n)
}
