//! project.js (0.17.0): the corridors a project builds (`designItems`' corridor part, shared with `graded()`), and `standInCorridors()`: with no
//! existing ground a corridor is built on a flat stand-in ground and drawn as provisional (0.7.1 71.19).

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::alignment::Alignment;
use crate::corridor::{Assembly, corridor_patch};
use crate::js::{J, arr};
use crate::profile::{Profile, Pvi, build_profile};
use crate::project::{Project, resolve_corridor_target_lines};
use crate::tin::{ZPt, build_surface};
use crate::tr;

/// The point-control sources and target lines every corridor of a project is built against.
pub(crate) struct CtlParts {
    pub alignments: Vec<(String, String, Alignment, Option<Profile>)>,
    pub offsets: Vec<(String, String, String, crate::offset_alignment::OffsetAlignment)>,
    pub feature_lines: HashMap<String, Vec<Value>>,
    pub align_lines: HashMap<String, Vec<Value>>,
    pub offset_lines: HashMap<String, Vec<Value>>,
}

/// One corridor of the project as `designItems()` makes it.
pub(crate) struct CorrSpec {
    pub id: String,
    /// the alignment's id
    pub alignment: Option<String>,
    pub name: String,
    pub a: Value,
    pub cobj: Value,
    /// the corridor object as the assembly is read from it (templates, rail)
    pub cj: Value,
    pub al: Arc<Alignment>,
    pub prof: Arc<Profile>,
    pub asm: Assembly,
}

impl Project {
    /// The control sources of the corridors: every alignment with its design profile, the built offset alignments and the target lines.
    pub(crate) fn ctl_parts(&mut self, units: &str) -> CtlParts {
        let als: Vec<Value> = arr(self.state.get("alignments")).to_vec();
        // 0.13 WB.10: the point-control sources — every alignment with its design profile, and the built offset alignments
        let mut ctl_alignments: Vec<(String, String, crate::alignment::Alignment, Option<crate::profile::Profile>)> = Vec::new();
        for a in &als {
            let id = crate::js::string_of(a.get("id"));
            let name = crate::js::string_of(a.get("name"));
            let al = self.alignment(a);
            let prof = self.design_profile(a);
            ctl_alignments.push((id, name, al.as_ref().clone(), Some(prof.as_ref().clone())));
        }
        let raw_offsets: Vec<Value> = arr(self.state.get("offsetAlignments")).to_vec();
        let mut ctl_offsets: Vec<(String, String, String, crate::offset_alignment::OffsetAlignment)> = Vec::new();
        for rec in &raw_offsets {
            let Some(c) = crate::offset_alignment::clean_offset_alignment(Some(rec)) else { continue };
            let parent = c.get("parent").and_then(Value::as_str).unwrap_or("").to_string();
            let Some((_, _, al, prof)) = ctl_alignments.iter().find(|(id, _, _, _)| *id == parent) else { continue };
            let oa = crate::offset_alignment::build_offset_alignment(&c, Some(al), prof.as_ref());
            let id = c.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_default();
            let name = c.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            ctl_offsets.push((id, name, parent, oa));
        }
        // 0.13.2 #2598: the target lines — every feature line (flattened), alignment and offset alignment
        let feature_lines: HashMap<String, Vec<Value>> = {
            let fvs = arr(self.state.get("features")).to_vec();
            let fs = self.features();
            let mut m: HashMap<String, Vec<Value>> = HashMap::new();
            for (fv, f) in fvs.iter().zip(fs.iter()) {
                if let Some(id) = fv.get("id").and_then(Value::as_str) {
                    let pts: Vec<Value> = crate::featureline::flatten_feature(f)
                        .into_iter()
                        .map(|q| json!({ "x": crate::js::jnum(q.x), "y": crate::js::jnum(q.y), "z": crate::js::jnum(q.z) }))
                        .collect();
                    m.insert(id.to_string(), pts);
                }
            }
            m
        };
        let align_lines: HashMap<String, Vec<Value>> = ctl_alignments
            .iter()
            .filter_map(|(id, _, al, pr)| crate::target_lines::alignment_line(al, pr.as_ref(), units).map(|l| (id.clone(), l)))
            .collect();
        let offset_lines: HashMap<String, Vec<Value>> =
            ctl_offsets.iter().filter_map(|(id, _, _, oa)| crate::target_lines::offset_line(oa, units).map(|l| (id.clone(), l))).collect();
        CtlParts { alignments: ctl_alignments, offsets: ctl_offsets, feature_lines, align_lines, offset_lines }
    }

    /// Every corridor that is on, in alignment order (the alignment's own, then its others), with its assembly.
    pub(crate) fn corridor_specs(&mut self, units: &str, ctl: &CtlParts) -> Vec<CorrSpec> {
        let als: Vec<Value> = arr(self.state.get("alignments")).to_vec();
        let mut out: Vec<CorrSpec> = Vec::new();
        for a in &als {
            // 0.9 SU.1110: every corridor on, alignment order — the alignment's own (id = its id) then its others (cr<n>)
            let aid = crate::js::string_of(a.get("id"));
            let aname = crate::js::string_of(a.get("name"));
            let mut entries: Vec<(String, Value)> = Vec::new();
            if a.get("corridor").is_some_and(|c| crate::js::truthy(Some(c.get("on").unwrap_or(&Value::Null)))) {
                entries.push((aid.clone(), a.get("corridor").cloned().unwrap_or(Value::Null)));
            }
            for c in arr(a.get("corridors")) {
                if !crate::js::truthy(c.get("on")) {
                    continue;
                }
                let Some(cid) = c.get("id").and_then(Value::as_str) else { continue };
                entries.push((cid.to_string(), c.clone()));
            }
            if entries.is_empty() {
                continue;
            }
            let al = self.alignment(a);
            let prof = self.design_profile(a);
            for (cid, cobj) in entries {
                // the project's corridor templates (0.9 SU.1110): the corridor object names them by id
                let mut cj = cobj.clone();
                if !arr(self.state.get("templates")).is_empty()
                    && let Some(o) = cj.as_object_mut()
                {
                    o.insert("templates".into(), Value::Array(arr(self.state.get("templates")).to_vec()));
                }
                if let Some(r) = self.rail_asm(a).get("rail") {
                    // railAsm: 0.7.1 71.26 (a track's corridor is built as a track)
                    if let Some(o) = cj.as_object_mut() {
                        o.insert("rail".into(), r.clone());
                    }
                }
                let mut asm = crate::corridor::read_assembly(&cj, units);
                resolve_corridor_target_lines(&mut asm, &ctl.feature_lines, &ctl.align_lines, &ctl.offset_lines);
                asm.ctl_env = Some(std::sync::Arc::new(crate::corridor::CtlEnv {
                    alignment_id: cid.clone(),
                    alignments: ctl.alignments.clone(),
                    offsets: ctl.offsets.clone(),
                }));
                // JS: e.main ? (c.name ? c.name : t('project.corridor')) : t('tpl.corr.name', { name: a.name, corridor: c.name })
                let name = if cid == aid {
                    match cobj.get("name") {
                        Some(n) if crate::js::truthy(Some(n)) => crate::js::to_js_string(n),
                        _ => tr!("project.corridor", name = aname.as_str()),
                    }
                } else {
                    let cn = crate::js::string_of(cobj.get("name"));
                    tr!("tpl.corr.name", name = aname.as_str(), corridor = cn.as_str())
                };
                out.push(CorrSpec {
                    id: cid.clone(),
                    alignment: Some(aid.clone()),
                    name,
                    a: a.clone(),
                    cobj: cobj.clone(),
                    cj: cj.clone(),
                    al: al.clone(),
                    prof: prof.clone(),
                    asm,
                });
            }
        }
        out
    }

    /// `standInCorridors()` (0.7.1 71.19): with no existing ground a corridor cannot be graded in, so it is built on a FLAT STAND-IN ground and
    /// drawn as provisional. The stand-in's elevation is the mean of the design profile's PVIs; without a design profile the road is laid level
    /// at elevation 0 on ground at 0. Each result is `{ id, alignment?, kind: 'corridor', name, problems, ...info, standIn: { z, basis },
    /// warnings }`. (The JS memoises it; this builds it each time it is asked.)
    pub fn stand_in_corridors(&mut self) -> Vec<Value> {
        if self.eg().surface.is_some() {
            return Vec::new();
        }
        let units = self.units().to_string();
        let m = units == "m";
        let ctl = self.ctl_parts(&units);
        let specs = self.corridor_specs(&units, &ctl);
        let mut out = Vec::new();
        for cs in specs {
            let a = cs.a.clone();
            let al = self.alignment(&a);
            if !al.ok() {
                continue;
            }
            let mut prof = self.design_profile(&a);
            let pvis = arr(a.get("pvis")).to_vec();
            let zs_of = |v: &[Value]| -> Vec<f64> { v.iter().map(|q| crate::js::number(q.get("z"))).collect() };
            let (basis, z) = if prof.ok() && pvis.len() >= 2 {
                let sum = zs_of(&pvis).iter().fold(0.0, |s, x| s + x);
                ("profile", crate::js::round((sum / pvis.len() as f64) * 100.0) / 100.0)
            } else {
                prof = Arc::new(build_profile(&[
                    Pvi { sta: al.start, z: 0.0, l: None, k: None, r: 0.0 },
                    Pvi { sta: al.end, z: 0.0, l: None, k: None, r: 0.0 },
                ]));
                ("zero", 0.0)
            };
            // flat ground under the alignment, wide enough for its daylight (the profile's rise and fall at the flattest slope)
            let pl = al.polyline(crate::js::max(al.length / 200.0, 1.0), std::f64::consts::PI / 360.0);
            let zs = if basis == "profile" { zs_of(&pvis) } else { vec![0.0] };
            let dz = zs.iter().fold(f64::NEG_INFINITY, |s, x| crate::js::max(s, *x))
                - zs.iter().fold(f64::INFINITY, |s, x| crate::js::min(s, *x));
            let pad = (if m { 60.0 } else { 200.0 }) + 6.0 * dz;
            let ext = |f: &dyn Fn(&(f64, f64, f64)) -> f64, lo: bool| {
                pl.iter().map(f).fold(if lo { f64::INFINITY } else { f64::NEG_INFINITY }, |s, x| {
                    if lo { crate::js::min(s, x) } else { crate::js::max(s, x) }
                })
            };
            let x0 = ext(&|q| q.0, true) - pad;
            let x1 = ext(&|q| q.0, false) + pad;
            let y0 = ext(&|q| q.1, true) - pad;
            let y1 = ext(&|q| q.1, false) + pad;
            let mut pts: Vec<ZPt> = Vec::new();
            for x in [x0, (x0 + x1) / 2.0, x1] {
                for y in [y0, (y0 + y1) / 2.0, y1] {
                    pts.push(ZPt { x, y, z: Some(z) });
                }
            }
            let Some(flat) = build_surface(&pts, &[], None, 0.0).surface else { continue };
            let asm = if basis == "profile" { cs.asm.clone() } else { crate::corridor::read_assembly(&cs.cj, &units) };
            let cp = corridor_patch(&flat, Some(&al), Some(&prof), &asm);
            let zt = crate::js::to_fixed(z, 2);
            let unit = if m { "m" } else { "ft" };
            let text = if basis == "profile" {
                tr!("corr.standin", z = zt.as_str(), unit = unit)
            } else {
                tr!("corr.standin.zero", z = zt.as_str(), unit = unit)
            };
            let mut o = serde_json::Map::new();
            o.insert("id".into(), json!(cs.id));
            if let Some(al_id) = &cs.alignment {
                o.insert("alignment".into(), json!(al_id));
            }
            o.insert("kind".into(), json!("corridor"));
            o.insert("name".into(), json!(cs.name));
            o.insert("problems".into(), json!(cp.patch.problems));
            if let Some(info) = cp.info.j().as_object() {
                for (k, v) in info {
                    o.insert(k.clone(), v.clone());
                }
            }
            o.insert("sections3d".into(), Value::Array(cp.info.sections.iter().map(crate::corridor::Section::site_json).collect()));
            o.insert("standIn".into(), json!({ "z": crate::js::jnum(z), "basis": basis }));
            o.insert(
                "warnings".into(),
                json!([{ "code": "corridor.standin", "text": text, "hard": false, "ref": cs.id, "z": crate::js::jnum(z), "basis": basis }]),
            );
            out.push(Value::Object(o));
        }
        out
    }
}
