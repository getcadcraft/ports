//! civil-agent.js `landXmlOf(project, { date })`: the project as LandXML, as Export › LandXML writes it (civilcraft.js `exportLandXml`):
//! the points, the existing ground (with the sides of a read file's TIN that were marked, `<F b=…>`) and the graded surface, the alignments
//! with their ground and design profiles and, for a railway, the cant, the feature lines (not the construction ones) and the pipe network
//! with the rim and sump each structure shows.

use crate::landxml::{Marked, WAlignment, WCant, WNetwork, WStruct, WSurface, write_land_xml_marked};
use cc_civil::i18n::t;
use cc_civil::js::{arr, number, string_or_empty, truthy};
use cc_civil::project::Project;
use cc_civil::tr;
use serde_json::Value;

/// `landXmlOf(p, { date })`; `date_ms` is on the local wall clock (`Zone::local_ms`).
pub fn land_xml_of(p: &mut Project, date_ms: f64) -> String {
    let eg = p.eg();
    let surface_cfg = p.state.get("surface").cloned().unwrap_or(Value::Null);
    let eg_name = surface_cfg.get("name").filter(|n| truthy(Some(n))).map_or_else(|| t("surface.eg", &[]), string_or_empty_v);
    let graded = p.graded();
    let pads_n = arr(p.state.get("pads")).len();
    let breaklines = if eg.surface.is_some() { p.eg_breaklines() } else { Vec::new() };
    let mut surfaces: Vec<WSurface> = Vec::new();
    let mut marked: Vec<Option<Marked>> = Vec::new();
    if let Some(s) = eg.surface.as_ref() {
        surfaces.push(WSurface {
            name: eg_name.clone(),
            desc: t("surface.eg", &[]),
            surface: Some(s),
            breaklines,
            boundary: surface_cfg.get("boundary").filter(|b| b.is_array()).map(|b| cc_civil::geo::read_p2s(Some(b))),
        });
        marked.push(Marked::read(surface_cfg.get("tin")));
    }
    if let Some(g) = graded.surface.as_deref() {
        surfaces.push(WSurface {
            name: t("cv.lx.proposed", &[]),
            desc: tr!("cv.lx.proposed.desc", n = pads_n),
            surface: Some(g),
            breaklines: Vec::new(),
            boundary: None,
        });
        marked.push(None);
    }
    let als: Vec<Value> = arr(p.state.get("alignments")).to_vec();
    // the engine's pieces per alignment, held while the writer borrows them
    let built: Vec<_> = als
        .iter()
        .map(|a| {
            let al = p.alignment(a);
            let egp = if eg.surface.is_some() { Some(p.eg_profile(a)) } else { None };
            let pr = if arr(a.get("pvis")).len() >= 2 { Some(p.design_profile(a)) } else { None };
            let cant = if a.get("rail").and_then(|r| r.get("on")).is_some_and(|o| truthy(Some(o))) {
                let plan = p.rail_plan(a).unwrap_or(Value::Null);
                let speed = p.rail_asm(a).get("rail").and_then(|r| r.get("speed")).filter(|s| !s.is_null()).map(|s| number(Some(s)));
                Some(WCant { plan, rail: a.get("rail").cloned().unwrap_or(Value::Null), speed })
            } else {
                None
            };
            (al, egp, pr, cant)
        })
        .collect();
    let alignments: Vec<WAlignment> = als
        .iter()
        .zip(built.iter())
        .map(|(a, (al, egp, pr, cant))| {
            let name = string_or_empty(a.get("name"));
            WAlignment {
                eg: egp.as_ref().map(|e| (eg_name.clone(), e.as_ref().clone())),
                profile: pr.as_ref().map(|pp| (tr!("cv.lx.design", name = name.as_str()), pp.as_ref())),
                name,
                alignment: Some(al.as_ref()),
                cant: cant.clone(),
            }
        })
        .collect();
    // 0.13 FX.800: the construction lines are not written
    let features: Vec<cc_civil::featureline::Feature> = arr(p.state.get("features"))
        .iter()
        .filter(|f| !f.get("construction").is_some_and(|c| truthy(Some(c))))
        .map(cc_civil::featureline::read_feature)
        .collect();
    let network = p.state.get("network").filter(|n| truthy(Some(n))).cloned();
    let check = if network.is_some() { p.network_check() } else { None };
    let networks: Vec<WNetwork> = network
        .iter()
        .map(|n| {
            let net = cc_civil::pipes::read_network(n);
            let structures = arr(n.get("structures"))
                .iter()
                .map(|s| {
                    let id = string_or_empty(s.get("id"));
                    let info = check.as_ref().and_then(|c| c.structs.iter().find(|(k, _)| *k == id).map(|(_, i)| i));
                    WStruct {
                        name: string_or_empty(s.get("name")),
                        x: number(s.get("x")),
                        y: number(s.get("y")),
                        dia: number(s.get("dia")),
                        rim_shown: info.and_then(|i| i.rim),
                        sump: info.and_then(|i| i.sump),
                        id,
                    }
                })
                .collect();
            WNetwork { name: net.name, ty: net.ty, structures, pipes: net.pipes }
        })
        .collect();
    let units = string_or_empty(p.state.get("units"));
    let name = p.state.get("name").and_then(Value::as_str).unwrap_or("CivilCraft project").to_string();
    let crs = p.state.get("crs").filter(|c| !c.is_null());
    write_land_xml_marked(&name, &units, &p.points, &surfaces, &marked, &alignments, &networks, &features, date_ms, crs)
}

fn string_or_empty_v(v: &Value) -> String {
    string_or_empty(Some(v))
}
